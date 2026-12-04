use quanta_index_core::index::{IndexError, MemoryLease, MemoryLifetime, WorkBudget, WorkUsage};
use regex_automata::nfa::thompson::{self, NFA, State, WhichCaptures};
use regex_automata::util::primitives::StateID;
use regex_automata::{Input, Match, meta};
use regex_syntax::hir::Hir;

pub(super) enum MatchEngine {
    Literal(Box<LiteralSearch>),
    Regex(RegexSearch),
}

impl MatchEngine {
    pub(super) fn compile(
        hir: &Hir,
        literal: bool,
        budget: &WorkBudget,
    ) -> Result<(Self, Option<MemoryLease>), IndexError> {
        if literal {
            let width = hir.properties().maximum_len().ok_or_else(|| {
                IndexError::BackendViolation(
                    "escaped text match literal has no finite width".into(),
                )
            })?;
            let regex = meta::Regex::builder()
                .configure(quanta_index_lq_regex::engine_config().utf8_empty(true))
                .build_from_hir(hir)
                .map_err(|error| compile_error(error.size_limit().is_some(), &error))?;
            let bytes = quanta_index_lq_regex::engine_retained_bytes(regex.memory_usage())
                .and_then(|bytes| bytes.checked_add(size_of::<LiteralSearch>()))
                .ok_or(IndexError::ResourceLimited)?;
            let memory = reserve(bytes, budget)?;
            let cache = regex.create_cache();
            Ok((
                Self::Literal(Box::new(LiteralSearch {
                    regex,
                    cache,
                    width,
                })),
                memory,
            ))
        } else {
            let nfa = NFA::compiler()
                .configure(
                    thompson::Config::new()
                        .which_captures(WhichCaptures::None)
                        .nfa_size_limit(Some(quanta_index_lq_regex::ENGINE_NFA_SIZE_LIMIT_BYTES)),
                )
                .build_from_hir(hir)
                .map_err(|error| compile_error(error.size_limit().is_some(), &error))?;
            let (search, memory) = RegexSearch::new(nfa, budget)?;
            Ok((Self::Regex(search), memory))
        }
    }

    pub(super) fn find(
        &mut self,
        input: &Input<'_>,
        budget: &mut WorkBudget,
    ) -> Result<Option<Match>, IndexError> {
        budget.checkpoint()?;
        if input.is_done() {
            return Ok(None);
        }
        match self {
            Self::Literal(search) => search.find(input, budget),
            Self::Regex(search) => search.find(input, budget),
        }
    }

    #[cfg(test)]
    pub(super) fn heap_for_test(&self) -> (usize, usize) {
        match self {
            Self::Literal(search) => (
                search
                    .regex
                    .memory_usage()
                    .saturating_add(size_of::<LiteralSearch>()),
                search.cache.memory_usage(),
            ),
            Self::Regex(search) => (search.nfa.memory_usage(), search.scratch_bytes()),
        }
    }
}

fn compile_error(size_limited: bool, error: &impl std::fmt::Display) -> IndexError {
    if size_limited {
        IndexError::ResourceLimited
    } else {
        IndexError::InvalidInput(format!("native text match regex: {error}"))
    }
}

fn reserve(bytes: usize, budget: &WorkBudget) -> Result<Option<MemoryLease>, IndexError> {
    budget.reserve_memory(
        u64::try_from(bytes).map_err(|_width| IndexError::ResourceLimited)?,
        MemoryLifetime::Temporary,
    )
}

pub(super) struct LiteralSearch {
    regex: meta::Regex,
    cache: meta::Cache,
    width: usize,
}

impl LiteralSearch {
    fn find(
        &mut self,
        input: &Input<'_>,
        budget: &WorkBudget,
    ) -> Result<Option<Match>, IndexError> {
        const WINDOW_BYTES: usize = 16 * 1024;
        let mut start = input.start();
        while start < input.end() {
            budget.checkpoint()?;
            let next = start.saturating_add(WINDOW_BYTES).min(input.end());
            // Only emit starts before `next`. The compiled maximum match width
            // covers every such match, even one that straddles the window.
            let end = next
                .saturating_add(self.width.saturating_sub(1))
                .min(input.end());
            let span = input.clone().span(start..end);
            let found = self.regex.search_with(&mut self.cache, &span);
            budget.checkpoint()?;
            if found.is_some_and(|hit| hit.start() < next) {
                return Ok(found);
            }
            start = next;
        }
        Ok(None)
    }
}

#[derive(Clone, Copy)]
struct Active {
    state: StateID,
    start: usize,
}

/// Prioritized Thompson search over the engine's compiled graph. At each
/// offset the first thread to reach a state has the highest match priority.
/// A hit prunes only lower-priority threads; earlier threads can extend it.
pub(super) struct RegexSearch {
    nfa: NFA,
    current: Vec<Active>,
    next: Vec<Active>,
    pending: Vec<StateID>,
    visited: Vec<usize>,
    epoch: usize,
}

impl RegexSearch {
    fn new(nfa: NFA, budget: &WorkBudget) -> Result<(Self, Option<MemoryLease>), IndexError> {
        const BYTES_PER_STATE: usize = 2 * size_of::<Active>() + size_of::<usize>();
        let states = nfa.states().len();
        // Each visited state enqueues its outgoing epsilon edges at most
        // once per offset. At most one seed is on the stack at entry.
        let stack = nfa.states().iter().try_fold(1_usize, |edges, state| {
            budget.checkpoint()?;
            edges
                .checked_add(match state {
                    State::Union { alternates } => alternates.len(),
                    State::BinaryUnion { .. } => 2,
                    State::Look { .. } | State::Capture { .. } => 1,
                    State::ByteRange { .. }
                    | State::Sparse(_)
                    | State::Dense(_)
                    | State::Match { .. }
                    | State::Fail => 0,
                })
                .ok_or(IndexError::ResourceLimited)
        })?;
        let bytes = states
            .checked_mul(BYTES_PER_STATE)
            .and_then(|bytes| bytes.checked_add(stack.checked_mul(size_of::<StateID>())?))
            .and_then(|bytes| bytes.checked_add(nfa.memory_usage()))
            .ok_or(IndexError::ResourceLimited)?;
        let memory = reserve(bytes, budget)?;
        let mut visited = reserved_vec(states)?;
        visited.resize(states, 0);
        Ok((
            Self {
                nfa,
                current: reserved_vec(states)?,
                next: reserved_vec(states)?,
                pending: reserved_vec(stack)?,
                visited,
                epoch: 0,
            },
            memory,
        ))
    }

    fn find(
        &mut self,
        input: &Input<'_>,
        budget: &mut WorkBudget,
    ) -> Result<Option<Match>, IndexError> {
        let anchored = self.nfa.is_always_start_anchored();
        if anchored && input.start() != 0 {
            return Ok(None);
        }
        self.current.clear();
        self.next.clear();
        self.pending.clear();
        let mut matched = None;
        for at in input.start()..=input.end() {
            pay_step(budget)?;
            self.epoch = self
                .epoch
                .checked_add(1)
                .ok_or(IndexError::ResourceLimited)?;
            for index in 0..self.current.len() {
                let seed = *self.current.get(index).ok_or(IndexError::ResourceLimited)?;
                if let Some(hit) = self.advance(seed, input, at, budget)? {
                    matched = Some(hit);
                    break;
                }
            }
            if matched.is_none() && (!anchored || at == 0) && input.is_char_boundary(at) {
                matched = self.advance(
                    Active {
                        state: self.nfa.start_anchored(),
                        start: at,
                    },
                    input,
                    at,
                    budget,
                )?;
            }
            if self.next.is_empty() && (anchored || matched.is_some()) {
                break;
            }
            std::mem::swap(&mut self.current, &mut self.next);
            self.next.clear();
        }
        budget.checkpoint()?;
        Ok(matched)
    }

    fn advance(
        &mut self,
        seed: Active,
        input: &Input<'_>,
        at: usize,
        budget: &mut WorkBudget,
    ) -> Result<Option<Match>, IndexError> {
        self.pending.clear();
        self.pending.push(seed.state);
        let byte = if at < input.end() {
            input.haystack().get(at).copied()
        } else {
            None
        };
        while let Some(state) = self.pending.pop() {
            pay_step(budget)?;
            let visited = self.visited.get_mut(state.as_usize()).ok_or_else(|| {
                IndexError::BackendViolation(
                    "text match compiler returned an invalid state ID".into(),
                )
            })?;
            if *visited == self.epoch {
                continue;
            }
            *visited = self.epoch;
            let following = match self.nfa.state(state) {
                State::Match { pattern_id } if input.is_char_boundary(at) => {
                    return Ok(Some(Match::new(*pattern_id, seed.start..at)));
                }
                State::Look { look, next }
                    if self.nfa.look_matcher().matches(*look, input.haystack(), at) =>
                {
                    self.pending.push(*next);
                    None
                }
                State::Capture { next, .. } => {
                    self.pending.push(*next);
                    None
                }
                State::Union { alternates } => {
                    for &alternate in alternates.iter().rev() {
                        pay_step(budget)?;
                        self.pending.push(alternate);
                    }
                    None
                }
                State::BinaryUnion { alt1, alt2 } => {
                    self.pending.push(*alt2);
                    self.pending.push(*alt1);
                    None
                }
                State::ByteRange { trans } => byte
                    .filter(|byte| trans.matches_byte(*byte))
                    .map(|_| trans.next),
                State::Sparse(transitions) => byte.and_then(|byte| transitions.matches_byte(byte)),
                State::Dense(transitions) => byte.and_then(|byte| transitions.matches_byte(byte)),
                State::Fail | State::Look { .. } | State::Match { .. } => None,
            };
            if let Some(state) = following {
                self.next.push(Active {
                    state,
                    start: seed.start,
                });
            }
        }
        Ok(None)
    }

    #[cfg(test)]
    fn scratch_bytes(&self) -> usize {
        self.current
            .capacity()
            .saturating_add(self.next.capacity())
            .saturating_mul(size_of::<Active>())
            .saturating_add(self.pending.capacity().saturating_mul(size_of::<StateID>()))
            .saturating_add(self.visited.capacity().saturating_mul(size_of::<usize>()))
    }
}

fn reserved_vec<T>(capacity: usize) -> Result<Vec<T>, IndexError> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(capacity)
        .map_err(|_error| IndexError::ResourceLimited)?;
    if values.capacity() > capacity {
        return Err(IndexError::ResourceLimited);
    }
    Ok(values)
}

#[inline]
fn pay_step(budget: &mut WorkBudget) -> Result<(), IndexError> {
    budget.charge(WorkUsage {
        bytes: 1,
        ..WorkUsage::default()
    })
}
