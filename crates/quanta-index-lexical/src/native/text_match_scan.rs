//! Native text match enumeration under the `NativeTextMatchesRequest`
//! contract (ticket 10.1b engine core).
//!
//! Each admitted Source of the selected view is split into lines at `\n`
//! (the terminator is not part of a line; `\r` stays in it, as in ripgrep).
//! Every line uses the iteration of `regex::Regex::find_iter`: matches are
//! leftmost-first and non-overlapping, and empty matches are dropped. Regex
//! search charges NFA work before each state visit. Fixed-width literals
//! use bounded windows of the configured document engine.
//! Lines are valid UTF-8 and patterns that could match invalid UTF-8 are
//! refused, so this equals the contract's `regex::bytes` formulation and
//! every range is UTF-8 aligned. A literal is the regex of its escaped text.
//! Patterns that need a literal `\n` are refused.
//!
//! Candidate files are admitted before any body is read. A query whose
//! required literals anchor on the pinned Literal sibling reads only the
//! anchored owners: a literal needle is required as written, byte-exactly or
//! under simple case folding, and a regex requires the prefix or suffix
//! literals extracted from its HIR (see `text_required_literals`). Matching
//! per line only removes matches, so a body-level anchor stays a superset.
//! Every other query uses the bounded member census. Either source holds at most
//! `MAX_UNANCHORED_DOCS` files, otherwise the request is refused with
//! `ResourceLimited` and no body is read. Every body read is charged, and a
//! budget or cancellation refusal refuses the whole page.

use super::text::{
    BoundTextMember, NativeTextIndex, SelectedTextRoot, TextReadContext, TextRecipe,
    selected_universe_owner_in_repository,
};
#[cfg(test)]
use super::text_filter::OwnerSelection;
use super::text_filter::{protected_path_owner, resolve_for_surface};
use super::text_literal_anchor::pinned_literal_sibling;
use super::text_match_reader::ProtectedMatchRepository;
use super::text_memory::PreparedRows;
use super::text_path::repository_owners::RepositoryPostingScope;
#[cfg(test)]
use super::text_path::repository_owners::visit_repository_owners;
use super::text_rank_order::TextRankMemoryPort;
use super::text_regex::{admit_parse, document_construction_bytes};
use super::text_required_literals::{RequiredAnchor, RequiredLiterals, anchor_required};
use super::text_universe::{CandidateUniverse, MAX_UNANCHORED_DOCS};
use quanta_index_contract::native_protocol::{
    NativeTextMatch, NativeTextMatchCase, NativeTextMatchCompletion, NativeTextMatchCursor,
    NativeTextMatchPage, NativeTextMatchPattern, NativeTextMatchQuery, NativeTextMatchesRequest,
};
use quanta_index_contract::{NativeSourceIdentity, PreviewByteRange, RepoId, index::ViewSelection};
use quanta_index_core::index::ports::paid_utf8_text;
use quanta_index_core::index::{
    Digest, IndexError, MAX_SOURCE_PATH_BYTES, MemberBinding, MemoryLease, MemoryLifetime,
    ObjectRef, OwnerKey, SourceCut, SourceRecordOwner, StorageFormatId, ViewRef, WorkBudget,
    WorkUsage,
};
use regex_automata::util::iter::Searcher;
use regex_automata::{Input, Match, MatchError};
use regex_syntax::hir::{Class, Hir, HirKind};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::sync::{Arc, Mutex};

mod search;
use search::MatchEngine;

/// One compiled match query.
pub(super) struct MatchPattern {
    engine: MatchEngine,
    /// Independently sound required-literal sets, tried in order.
    required: PreparedRows<RequiredLiterals>,
    // The engine and its cache die before the grant for their retained heap.
    _memory: Option<MemoryLease>,
}

/// Compile one query under the contract's semantics, or refuse it.
pub(super) fn compile_match_pattern(
    query: &NativeTextMatchQuery,
    budget: &mut WorkBudget,
) -> Result<MatchPattern, IndexError> {
    query
        .validate()
        .map_err(|message| IndexError::InvalidInput(message.into()))?;
    let (pattern_len, literal) = match &query.pattern {
        NativeTextMatchPattern::Literal(text) => {
            if text.contains('\n') {
                return Err(IndexError::InvalidInput(
                    "native text match literal needs a line terminator".into(),
                ));
            }
            budget.charge(WorkUsage {
                bytes: u64::try_from(text.len()).map_err(|_width| IndexError::ResourceLimited)?,
                ..WorkUsage::default()
            })?;
            let escaped_len = text.chars().try_fold(text.len(), |len, character| {
                len.checked_add(usize::from(regex_syntax::is_meta_character(character)))
                    .ok_or(IndexError::ResourceLimited)
            })?;
            (escaped_len, Some(text.as_str()))
        }
        NativeTextMatchPattern::Regex(text) => (text.len(), None),
    };
    let insensitive = query.case == NativeTextMatchCase::Insensitive;
    // Admit the escaped buffer and parser/HIR before building the buffer.
    let (_pattern_bytes, parse_memory) = admit_parse(pattern_len, budget)?;
    let pattern: Cow<'_, str> = match &query.pattern {
        NativeTextMatchPattern::Literal(text) => {
            let mut escaped = String::new();
            escaped
                .try_reserve_exact(pattern_len)
                .map_err(|_error| IndexError::ResourceLimited)?;
            if escaped.capacity() > pattern_len {
                return Err(IndexError::ResourceLimited);
            }
            regex_syntax::escape_into(text, &mut escaped);
            if escaped.len() != pattern_len {
                return Err(IndexError::BackendViolation(
                    "native text match literal escape length changed".into(),
                ));
            }
            Cow::Owned(escaped)
        }
        NativeTextMatchPattern::Regex(text) => Cow::Borrowed(text),
    };
    budget.charge(WorkUsage {
        bytes: u64::try_from(pattern_len)
            .map_err(|_width| IndexError::ResourceLimited)?
            .checked_mul(8)
            .ok_or(IndexError::ResourceLimited)?,
        ..WorkUsage::default()
    })?;
    // UTF-8 mode refuses every construct that could match a partial scalar.
    let hir = regex_syntax::ParserBuilder::new()
        .case_insensitive(insensitive)
        .utf8(true)
        .unicode(true)
        .build()
        .parse(&pattern)
        .map_err(|error| IndexError::InvalidInput(format!("native text match regex: {error}")))?;
    if requires_line_terminator(&hir, budget)? {
        return Err(IndexError::InvalidInput(
            "native text match pattern needs a line terminator".into(),
        ));
    }
    // Admit the vendor compiler's graph construction before entering it.
    let construction = document_construction_bytes()?;
    let construction_memory = budget.reserve_memory(construction, MemoryLifetime::Temporary)?;
    budget.checkpoint()?;
    let (engine, memory) = MatchEngine::compile(&hir, literal.is_some(), budget)?;
    drop(construction_memory);
    // Every match of an escaped literal is one raw expansion of the needle:
    // each character matches itself, or its simple case folding class. A
    // regex is anchored by the literals its compiled HIR requires.
    let required = match literal {
        Some(text) => {
            let mut sets = PreparedRows::new(1)?;
            sets.push(
                RequiredLiterals::literal(text, insensitive, budget)?,
                budget,
            )?;
            sets
        }
        None => RequiredLiterals::of_regex(&hir, insensitive, budget)?,
    };
    drop(hir);
    drop(pattern);
    drop(parse_memory);
    Ok(MatchPattern {
        engine,
        required,
        _memory: memory,
    })
}

impl MatchPattern {
    /// The next leftmost-first match of a line searcher, empty or not. This
    /// is the iteration of `regex::Regex::find_iter`: an empty match never
    /// overlaps the previous match and never splits a UTF-8 scalar.
    pub(super) fn next_match(
        &mut self,
        searcher: &mut Searcher<'_>,
        budget: &mut WorkBudget,
    ) -> Result<Option<Match>, IndexError> {
        let mut refusal = None;
        let found = searcher.try_advance(|input| match self.engine.find(input, budget) {
            Ok(found) => Ok(found),
            Err(error) => {
                refusal = Some(error);
                Err(MatchError::gave_up(input.start()))
            }
        });
        if let Some(error) = refusal {
            return Err(error);
        }
        budget.checkpoint()?;
        found.map_err(|error| {
            IndexError::BackendViolation(format!("native text match search: {error}"))
        })
    }
}

/// Re-consume the emitted nonempty anchor on the original full line. This
/// restores Searcher's private last-match-end state without changing ^, $ or
/// word-boundary context as slicing the line would.
/// The prefix decision comes from the canonical scan that emitted this anchor.
fn resume_after_anchor<'line>(
    line: &'line str,
    line_offset: u64,
    line_end: u64,
    anchor: Option<ResumeAnchor>,
    pattern: &mut MatchPattern,
    budget: &mut WorkBudget,
) -> Result<Option<Searcher<'line>>, IndexError> {
    let Some(anchor) = anchor else {
        return Ok(None);
    };
    if anchor.line_start != line_offset
        || anchor.start < line_offset
        || anchor.start >= anchor.end
        || anchor.end > line_end
    {
        return Ok(None);
    }
    let start = usize::try_from(
        anchor
            .start
            .checked_sub(line_offset)
            .ok_or(IndexError::ResourceLimited)?,
    )
    .map_err(|_width| IndexError::ResourceLimited)?;
    let end = usize::try_from(
        anchor
            .end
            .checked_sub(line_offset)
            .ok_or(IndexError::ResourceLimited)?,
    )
    .map_err(|_width| IndexError::ResourceLimited)?;
    if !line.is_char_boundary(start) || !line.is_char_boundary(end) {
        return Ok(None);
    }
    let mut searcher = Searcher::new(Input::new(line).span(start..line.len()));
    match pattern.next_match(&mut searcher, budget)? {
        Some(found) if found.start() == start && found.end() == end => Ok(Some(searcher)),
        _ => Ok(None),
    }
}

#[cfg(test)]
impl MatchPattern {
    /// The engine's reported heap, its search cache's heap, and the bytes of
    /// the grant this pattern holds.
    #[expect(
        clippy::used_underscore_binding,
        reason = "the grant is held only for its drop outside tests"
    )]
    pub(super) fn heap_for_test(&self) -> (usize, usize, u64) {
        let (engine, scratch) = self.engine.heap_for_test();
        (
            engine,
            scratch,
            self._memory.as_ref().map_or(0, MemoryLease::bytes),
        )
    }

    /// Every match of one line, empty ones included, as the scan finds them.
    pub(super) fn line_matches_for_test(
        &mut self,
        line: &str,
        budget: &mut WorkBudget,
    ) -> Result<Vec<(usize, usize)>, IndexError> {
        let mut searcher = Searcher::new(Input::new(line));
        let mut found = Vec::new();
        while let Some(next) = self.next_match(&mut searcher, budget)? {
            found.push((next.start(), next.end()));
        }
        Ok(found)
    }
}

/// Whether every nonempty match needs a line terminator, which no line
/// contains. An optional or alternative newline must not hide a valid match.
fn requires_line_terminator(hir: &Hir, budget: &WorkBudget) -> Result<bool, IndexError> {
    #[derive(Clone, Copy)]
    struct LineFree {
        empty: bool,
        nonempty: bool,
        has_newline: bool,
    }

    fn inspect(node: &Hir, budget: &WorkBudget) -> Result<LineFree, IndexError> {
        budget.checkpoint()?;
        let result = match node.kind() {
            HirKind::Empty | HirKind::Look(_) => LineFree {
                empty: true,
                nonempty: false,
                has_newline: false,
            },
            HirKind::Literal(literal) => {
                let newline = literal.0.contains(&b'\n');
                LineFree {
                    empty: literal.0.is_empty(),
                    nonempty: !newline && !literal.0.is_empty(),
                    has_newline: newline,
                }
            }
            HirKind::Class(Class::Unicode(class)) => {
                let mut nonempty = false;
                let mut has_newline = false;
                for range in class.ranges() {
                    let newline = range.start() <= '\n' && '\n' <= range.end();
                    has_newline |= newline;
                    nonempty |= !newline || range.start() != range.end();
                }
                LineFree {
                    empty: false,
                    nonempty,
                    has_newline,
                }
            }
            HirKind::Class(Class::Bytes(class)) => {
                let mut nonempty = false;
                let mut has_newline = false;
                for range in class.ranges() {
                    let newline = range.start() <= b'\n' && b'\n' <= range.end();
                    has_newline |= newline;
                    nonempty |= !newline || range.start() != range.end();
                }
                LineFree {
                    empty: false,
                    nonempty,
                    has_newline,
                }
            }
            HirKind::Repetition(repetition) => {
                let sub = inspect(&repetition.sub, budget)?;
                if repetition.min == 0 {
                    LineFree {
                        empty: true,
                        nonempty: repetition.max != Some(0) && sub.nonempty,
                        has_newline: repetition.max != Some(0) && sub.has_newline,
                    }
                } else {
                    sub
                }
            }
            HirKind::Capture(capture) => inspect(&capture.sub, budget)?,
            HirKind::Alternation(children) => {
                let mut result = LineFree {
                    empty: false,
                    nonempty: false,
                    has_newline: false,
                };
                for child in children {
                    let next = inspect(child, budget)?;
                    result.empty |= next.empty;
                    result.nonempty |= next.nonempty;
                    result.has_newline |= next.has_newline;
                }
                result
            }
            HirKind::Concat(children) => {
                let mut result = LineFree {
                    empty: true,
                    nonempty: false,
                    has_newline: false,
                };
                for child in children {
                    let next = inspect(child, budget)?;
                    result.nonempty = (result.nonempty && (next.empty || next.nonempty))
                        || (result.empty && next.nonempty);
                    result.empty &= next.empty;
                    result.has_newline |= next.has_newline;
                }
                result
            }
        };
        Ok(result)
    }

    let result = inspect(hir, budget)?;
    Ok(result.has_newline && !result.nonempty)
}

/// One admitted candidate file of the selected view.
pub(super) struct MatchFile {
    repository: Option<RepoId>,
    path: String,
    owner: OwnerKey,
    source: ObjectRef,
    body: ObjectRef,
    byte_len: u64,
    // The cloned path and repository die before their grant.
    _memory: Option<MemoryLease>,
}

/// The exact authority for one captured candidate order.
#[derive(Eq, PartialEq)]
struct MatchCandidateKey {
    view: ViewRef,
    source: SourceCut,
    member: MemberBinding,
    query: Digest,
    observation: Option<Digest>,
    recipe: TextRecipe,
    literal_sibling: Option<StorageFormatId>,
}

/// One Source-authenticated candidate order, funded only by a caller-supplied
/// startup share. The selected ticket and member are reauthenticated on use.
pub struct NativeTextMatchOrder {
    key: MatchCandidateKey,
    files: Vec<MatchFile>,
    // One successfully emitted continuation anchor. Concurrent pages may
    // replace it; a miss only returns to the stateless validation path.
    resume: Mutex<Option<ResumeAnchor>>,
    // Files and their strings die before the share grant.
    _memory: MemoryLease,
}

#[derive(Clone, Copy)]
struct ResumeAnchor {
    file_index: usize,
    start: u64,
    end: u64,
    line_start: u64,
}

/// Optional session-share ceiling for one full candidate order. The fixed
/// allowance covers the Arc and lease headers above bounded rows and strings.
#[expect(
    clippy::as_conversions,
    reason = "usize widths fit u64 on supported targets"
)]
pub const MAX_TEXT_MATCH_ORDER_BYTES: u64 = MAX_UNANCHORED_DOCS
    * (std::mem::size_of::<MatchFile>() + MAX_SOURCE_PATH_BYTES + RepoId::MAX_UTF8_BYTES_V1) as u64
    + 512;

impl NativeTextMatchOrder {
    fn resume_for(&self, file_index: usize, start: u64) -> Option<ResumeAnchor> {
        let anchor = *self.resume.lock().ok()?;
        anchor.filter(|anchor| anchor.file_index == file_index && anchor.start == start)
    }

    fn remember(&self, anchor: ResumeAnchor) {
        if let Ok(mut resume) = self.resume.lock() {
            *resume = Some(anchor);
        }
    }

    #[cfg(test)]
    pub(super) fn remember_invalid_hint_for_test(&self, start: u64, end: u64, line_start: u64) {
        self.remember(ResumeAnchor {
            file_index: 0,
            start,
            end,
            line_start,
        });
    }

    /// Capture is optional: a full share or allocator refusal keeps the page
    /// valid and later pages run the original census.
    fn capture(
        key: MatchCandidateKey,
        files: &[MatchFile],
        memory: &Arc<dyn TextRankMemoryPort>,
        budget: &mut WorkBudget,
    ) -> Result<Option<Arc<Self>>, IndexError> {
        let arc_bytes =
            MemoryLease::shared_allocation_backing_layout(std::alloc::Layout::new::<Self>())?
                .size();
        let vector_bytes = files
            .len()
            .checked_mul(std::mem::size_of::<MatchFile>())
            .ok_or(IndexError::ResourceLimited)?;
        let lease_bytes = MemoryLease::allocation_backing_layout()?.size();
        let bytes = files.iter().try_fold(
            arc_bytes
                .checked_add(vector_bytes)
                .and_then(|value| value.checked_add(lease_bytes))
                .ok_or(IndexError::ResourceLimited)?,
            |bytes, file| {
                bytes
                    .checked_add(file.path.len())
                    .and_then(|value| {
                        value.checked_add(
                            file.repository.as_ref().map_or(0, RepoId::backing_capacity),
                        )
                    })
                    .ok_or(IndexError::ResourceLimited)
            },
        )?;
        let copy_work = WorkUsage {
            bytes: u64::try_from(bytes).map_err(|_width| IndexError::ResourceLimited)?,
            ..WorkUsage::default()
        };
        if copy_work.bytes > MAX_TEXT_MATCH_ORDER_BYTES || !budget.can_charge(copy_work) {
            return Ok(None);
        }
        budget.checkpoint()?;
        let Some(grant) = Arc::clone(memory).try_reserve(copy_work.bytes)? else {
            return Ok(None);
        };
        if grant.bytes() != copy_work.bytes {
            return Err(IndexError::BackendViolation(
                "text match order share granted another byte count".into(),
            ));
        }
        budget.charge(copy_work)?;
        let mut copied = Vec::new();
        if copied.try_reserve_exact(files.len()).is_err() || copied.capacity() > files.len() {
            return Ok(None);
        }
        for file in files {
            budget.checkpoint()?;
            let copy = MatchFile {
                repository: file.repository.clone(),
                path: file.path.clone(),
                owner: file.owner,
                source: file.source,
                body: file.body,
                byte_len: file.byte_len,
                _memory: None,
            };
            if copy.path.capacity() > file.path.len()
                || copy.repository.as_ref().map_or(0, RepoId::backing_capacity)
                    > file.repository.as_ref().map_or(0, RepoId::backing_capacity)
            {
                return Ok(None);
            }
            copied.push(copy);
        }
        budget.checkpoint()?;
        Ok(Some(Arc::new(Self {
            key,
            files: copied,
            resume: Mutex::new(None),
            _memory: grant,
        })))
    }
}

/// A match page with the retained grants of its owned rows.
pub(super) struct ScannedTextMatches {
    pub(super) page: NativeTextMatchPage,
    // Rows die before the grants that admitted their allocations.
    _memory: Vec<MemoryLease>,
    _lease_table_memory: Option<MemoryLease>,
    _cursor_memory: Option<MemoryLease>,
    pub(super) order: Option<Arc<NativeTextMatchOrder>>,
    pending_resume: Option<ResumeAnchor>,
}

impl ScannedTextMatches {
    /// Publish the hint only after the caller has accepted the page. A failed
    /// page must not replace the session's last resumable cursor.
    pub(super) fn commit_anchor(&self, cached: Option<&NativeTextMatchOrder>) {
        if let Some(anchor) = self.pending_resume {
            if let Some(order) = self.order.as_deref().or(cached) {
                order.remember(anchor);
            }
        }
    }
}

/// Enumerate one page of matches of `request` in the selected view.
pub(super) fn scan_text_matches(
    index: &NativeTextIndex,
    bound: &BoundTextMember,
    request: &NativeTextMatchesRequest,
    context: &mut TextReadContext<'_>,
    cached: Option<&NativeTextMatchOrder>,
    capture: Option<&Arc<dyn TextRankMemoryPort>>,
    protected: Option<&ProtectedMatchRepository>,
) -> Result<ScannedTextMatches, IndexError> {
    request.validate().map_err(IndexError::InvalidInput)?;
    let view = context.ticket.view.identity;
    let selected = match request.selection {
        ViewSelection::Exact(requested) => requested == view,
        ViewSelection::Latest { workspace, epoch } => {
            workspace == view.workspace && epoch == view.epoch
        }
    };
    if !selected || bound.member().instance != request.instance {
        return Err(IndexError::Conflict);
    }
    let query = request
        .query_digest()
        .map_err(IndexError::BackendViolation)?;
    let mut pattern = compile_match_pattern(&request.query, context.budget)?;
    let key = MatchCandidateKey {
        view,
        source: context.ticket.view.source,
        member: bound.member().clone(),
        query,
        observation: protected.map(|scope| scope.observation.digest()),
        recipe: index.recipe(),
        literal_sibling: index.literal_sibling(),
    };
    if cached.is_some_and(|order| order.key != key) {
        return Err(IndexError::Conflict);
    }
    if cached.is_some() {
        // The current ticket still has to authenticate the Text root.
        let _root = bound.root(index, context)?;
    }
    let fresh = if cached.is_none() {
        Some(candidate_files(
            index, bound, &pattern, request, context, protected,
        )?)
    } else {
        None
    };
    let files = if let Some(order) = cached {
        order.files.as_slice()
    } else {
        fresh
            .as_ref()
            .ok_or_else(|| IndexError::BackendViolation("native match census absent".into()))?
            .as_slice()
    };
    let after = request.after.as_ref();
    let first_file = match after {
        Some(cursor) => find_cursor_file(files, cursor, context.budget)?,
        None => 0,
    };
    let limit = usize::try_from(request.limit).map_err(|_width| IndexError::ResourceLimited)?;
    let lease_capacity = limit.checked_add(1).ok_or(IndexError::ResourceLimited)?;
    let lease_table_bytes = lease_capacity
        .checked_mul(std::mem::size_of::<MemoryLease>())
        .ok_or(IndexError::ResourceLimited)?;
    let lease_table_memory = context.budget.reserve_memory(
        u64::try_from(lease_table_bytes).map_err(|_width| IndexError::ResourceLimited)?,
        MemoryLifetime::Retained,
    )?;
    let mut memory = Vec::new();
    memory
        .try_reserve_exact(lease_capacity)
        .map_err(|_error| IndexError::ResourceLimited)?;
    if memory.capacity() > lease_capacity {
        return Err(IndexError::ResourceLimited);
    }
    let rows_bytes = limit
        .checked_mul(std::mem::size_of::<NativeTextMatch>())
        .ok_or(IndexError::ResourceLimited)?;
    if let Some(lease) = context.budget.reserve_memory(
        u64::try_from(rows_bytes).map_err(|_width| IndexError::ResourceLimited)?,
        MemoryLifetime::Retained,
    )? {
        memory.push(lease);
    }
    let mut rows: Vec<NativeTextMatch> = Vec::new();
    rows.try_reserve_exact(limit)
        .map_err(|_error| IndexError::ResourceLimited)?;
    if rows.capacity() > limit {
        return Err(IndexError::ResourceLimited);
    }
    let mut anchor_matched = after.is_none();
    let mut more = false;
    let mut last_row_file_index = None;
    let mut last_row_line_start = None;
    'files: for (relative_index, file) in files.iter().skip(first_file).enumerate() {
        let file_index = first_file
            .checked_add(relative_index)
            .ok_or(IndexError::ResourceLimited)?;
        let skip_through = if let Some(cursor) = after.filter(|_| relative_index == 0) {
            // The cursor's file key was checked above. It must still be the
            // same Source record, owner and Source both, in this view.
            if cursor.native_source
                != (NativeSourceIdentity {
                    owner: file.owner,
                    source: file.source,
                })
                || cursor.start >= file.byte_len
            {
                return Err(IndexError::Conflict);
            }
            Some(cursor.start)
        } else {
            if !anchor_matched {
                return Err(IndexError::Conflict);
            }
            None
        };
        let resume_anchor = match (cached, skip_through) {
            (Some(order), Some(start)) => order.resume_for(file_index, start),
            _ => None,
        };
        // The authenticated record names the logical read cost. Refuse an
        // unfunded fetch even if the object port can return retained DATA.
        context.budget.charge(WorkUsage {
            reads: 1,
            bytes: file.byte_len,
            ..WorkUsage::default()
        })?;
        let body = context.objects.get(file.body, context.budget)?;
        context.budget.record_query_body_fetch();
        if body.registration.reference != file.body
            || !body.registration.children.is_empty()
            || u64::try_from(body.payload.len()).map_err(|_width| IndexError::ResourceLimited)?
                != file.byte_len
        {
            return Err(IndexError::CorruptObject(
                "native text match source bytes differ from the admitted leaf".into(),
            ));
        }
        if let Some(scope) = protected {
            scope.observation.verify_body(&file.path, &body.payload, context.budget)?;
        }
        let text = paid_utf8_text(&body.payload, context.budget, || {
            IndexError::CorruptObject("native text match admitted source is not UTF-8".into())
        })?;
        if let Some(start) = skip_through {
            let start = usize::try_from(start).map_err(|_width| IndexError::ResourceLimited)?;
            if !text.is_char_boundary(start) || text.as_bytes().get(start) == Some(&b'\n') {
                return Err(IndexError::Conflict);
            }
        }
        // The private hint belongs to the authenticated Source and the
        // accepted cursor. Reject an invalid line boundary and replay from
        // zero; a forged cursor still has to pass the match-anchor check.
        let (resume_anchor, line_scan_start) = resume_anchor
            .and_then(|anchor| {
                let line_start = usize::try_from(anchor.line_start).ok()?;
                let start = usize::try_from(anchor.start).ok()?;
                let end = usize::try_from(anchor.end).ok()?;
                let _line = text.get(line_start..end)?;
                (anchor.line_start <= anchor.start
                    && anchor.start < anchor.end
                    && (line_start == 0 || body.payload.get(line_start - 1) == Some(&b'\n'))
                    && text.is_char_boundary(start))
                .then_some((Some(anchor), line_start))
            })
            .unwrap_or((None, 0));
        // Escaped literals have a fixed number of scalars, including under
        // simple folding. Their non-overlapping successful searches consume
        // their matched spans. Fund the authenticated suffix line scan before
        // enumerating matches; the full body fetch and UTF-8 check stay paid.
        context.budget.charge(WorkUsage {
            bytes: file
                .byte_len
                .checked_sub(
                    u64::try_from(line_scan_start).map_err(|_width| IndexError::ResourceLimited)?,
                )
                .ok_or(IndexError::ResourceLimited)?,
            ..WorkUsage::default()
        })?;
        let mut offset =
            u64::try_from(line_scan_start).map_err(|_width| IndexError::ResourceLimited)?;
        for line in text
            .get(line_scan_start..)
            .ok_or(IndexError::ResourceLimited)?
            .split('\n')
        {
            context.budget.checkpoint()?;
            let line_end = offset
                .checked_add(
                    u64::try_from(line.len()).map_err(|_width| IndexError::ResourceLimited)?,
                )
                .ok_or(IndexError::ResourceLimited)?;
            // No nonempty match can start in a line ending at or before the
            // cursor's start. Keep the cursor's own line intact for replay.
            if skip_through.is_some_and(|start| line_end <= start) {
                offset = line_end.checked_add(1).ok_or(IndexError::ResourceLimited)?;
                continue;
            }
            let resumed = resume_after_anchor(
                line,
                offset,
                line_end,
                resume_anchor,
                &mut pattern,
                context.budget,
            )?;
            if resumed.is_some() {
                anchor_matched = true;
            }
            let mut searcher = resumed.unwrap_or_else(|| Searcher::new(Input::new(line)));
            while let Some(found) = pattern.next_match(&mut searcher, context.budget)? {
                if found.start() == found.end() {
                    continue;
                }
                let start = offset
                    .checked_add(
                        u64::try_from(found.start())
                            .map_err(|_width| IndexError::ResourceLimited)?,
                    )
                    .ok_or(IndexError::ResourceLimited)?;
                let end = offset
                    .checked_add(
                        u64::try_from(found.end()).map_err(|_width| IndexError::ResourceLimited)?,
                    )
                    .ok_or(IndexError::ResourceLimited)?;
                if let Some(through) = skip_through {
                    if start <= through {
                        if start < through && through < end {
                            return Err(IndexError::Conflict);
                        }
                        anchor_matched |= start == through;
                        continue;
                    }
                    if !anchor_matched {
                        return Err(IndexError::Conflict);
                    }
                }
                if rows.len() == limit {
                    more = true;
                    break 'files;
                }
                let bytes = file
                    .path
                    .len()
                    .checked_add(file.repository.as_ref().map_or(0, RepoId::backing_capacity))
                    .ok_or(IndexError::ResourceLimited)?;
                if let Some(lease) = context.budget.reserve_memory(
                    u64::try_from(bytes).map_err(|_width| IndexError::ResourceLimited)?,
                    MemoryLifetime::Retained,
                )? {
                    memory.push(lease);
                }
                let row = NativeTextMatch {
                    repository: file.repository.clone(),
                    path: file.path.clone(),
                    native_source: NativeSourceIdentity {
                        owner: file.owner,
                        source: file.source,
                    },
                    range: PreviewByteRange { start, end },
                };
                let actual_bytes = row
                    .path
                    .capacity()
                    .checked_add(row.repository.as_ref().map_or(0, RepoId::backing_capacity))
                    .ok_or(IndexError::ResourceLimited)?;
                if actual_bytes > bytes {
                    return Err(IndexError::ResourceLimited);
                }
                rows.push(row);
                last_row_file_index = Some(file_index);
                last_row_line_start = Some(offset);
            }
            // Once the cursor's line was searched, later lines cannot prove
            // that it was a nonempty canonical match. Don't scan or stage DATA
            // for the suffix of a page whose cursor is already invalid.
            if skip_through.is_some() && !anchor_matched {
                return Err(IndexError::Conflict);
            }
            offset = offset
                .checked_add(
                    u64::try_from(line.len()).map_err(|_width| IndexError::ResourceLimited)?,
                )
                .and_then(|value| value.checked_add(1))
                .ok_or(IndexError::ResourceLimited)?;
        }
    }
    if !anchor_matched {
        return Err(IndexError::Conflict);
    }
    let (completion, next, cursor_memory) = if more {
        let last = rows.last().ok_or_else(|| {
            IndexError::BackendViolation("native text match continuation has no row".into())
        })?;
        let cursor_bytes = last
            .path
            .len()
            .checked_add(last.repository.as_ref().map_or(0, RepoId::backing_capacity))
            .ok_or(IndexError::ResourceLimited)?;
        let cursor_memory = context.budget.reserve_memory(
            u64::try_from(cursor_bytes).map_err(|_width| IndexError::ResourceLimited)?,
            MemoryLifetime::Retained,
        )?;
        let cursor = NativeTextMatchCursor {
            view,
            instance: request.instance,
            query,
            repository: last.repository.clone(),
            path: last.path.clone(),
            native_source: last.native_source,
            start: last.range.start,
        };
        let actual_bytes = cursor
            .path
            .capacity()
            .checked_add(
                cursor
                    .repository
                    .as_ref()
                    .map_or(0, RepoId::backing_capacity),
            )
            .ok_or(IndexError::ResourceLimited)?;
        if actual_bytes > cursor_bytes {
            return Err(IndexError::ResourceLimited);
        }
        (NativeTextMatchCompletion::More, Some(cursor), cursor_memory)
    } else {
        (NativeTextMatchCompletion::Exhausted, None, None)
    };
    let page = NativeTextMatchPage {
        view,
        instance: request.instance,
        query,
        matches: rows,
        completion,
        next,
    };
    page.validate_for(request).map_err(|message| {
        IndexError::BackendViolation(format!("native text match page: {message}"))
    })?;
    context.budget.checkpoint()?;
    let order = if more {
        match (capture, fresh.as_ref()) {
            (Some(port), Some(fresh)) => {
                NativeTextMatchOrder::capture(key, fresh.as_slice(), port, context.budget)?
            }
            _ => None,
        }
    } else {
        None
    };
    let pending_resume = if more {
        let last = page.matches.last().ok_or_else(|| {
            IndexError::BackendViolation("native text match anchor has no row".into())
        })?;
        Some(ResumeAnchor {
            file_index: last_row_file_index.ok_or_else(|| {
                IndexError::BackendViolation("native text match anchor has no file".into())
            })?,
            start: last.range.start,
            end: last.range.end,
            line_start: last_row_line_start.ok_or_else(|| {
                IndexError::BackendViolation("native text match anchor has no line".into())
            })?,
        })
    } else {
        None
    };
    Ok(ScannedTextMatches {
        page,
        _memory: memory,
        _lease_table_memory: lease_table_memory,
        _cursor_memory: cursor_memory,
        order,
        pending_resume,
    })
}

/// Admit every candidate file and read its Source record, never its body.
/// The result is ordered by `(repository, path)` and holds one file per key.
fn candidate_files(
    index: &NativeTextIndex,
    bound: &BoundTextMember,
    pattern: &MatchPattern,
    request: &NativeTextMatchesRequest,
    context: &mut TextReadContext<'_>,
    protected: Option<&ProtectedMatchRepository>,
) -> Result<PreparedRows<MatchFile>, IndexError> {
    if let Some(scope) = protected {
        let root = bound.root(index, context)?;
        return protected_candidate_files(index, root, request, scope, context);
    }
    let selection = resolve_for_surface(
        index,
        &request.query.constraints,
        None,
        false,
        context,
    )?;
    let root = bound.root(index, context)?;
    let recipe = index.recipe();
    let mut anchor: Option<RequiredAnchor> = None;
    if let (None, false, Some(format)) = (
        selection.selected_len(),
        pattern.required.len() == 0,
        index.literal_sibling(),
    ) && let Some(grams) = pinned_literal_sibling(format, bound.member(), context)?
    {
        for required in pattern.required.as_slice() {
            anchor = anchor_required(grams, required, context)?;
            if anchor.is_some() {
                break;
            }
        }
    }
    let mut universe = match (&anchor, selection.selected_len()) {
        (Some(anchor), None) => CandidateUniverse::anchored(
            root,
            recipe,
            std::iter::once(anchor.owners()),
            context.budget,
        )?,
        // A path selection is bounded by its own certified length; the full
        // census refuses more than `MAX_UNANCHORED_DOCS` admitted documents.
        (_, Some(_)) => CandidateUniverse::new(root, recipe, &selection, true)?,
        (None, None) => CandidateUniverse::new(root, recipe, &selection, false)?,
    };
    let maximum =
        usize::try_from(MAX_UNANCHORED_DOCS).map_err(|_width| IndexError::ResourceLimited)?;
    let mut files = PreparedRows::new(maximum)?;
    while let Some(mut candidate) = universe.next_with_source(context)? {
        let admitted = u64::try_from(files.len()).map_err(|_width| IndexError::ResourceLimited)?;
        if admitted >= MAX_UNANCHORED_DOCS {
            return Err(IndexError::ResourceLimited);
        }
        let record = candidate.record.take().ok_or_else(|| {
            IndexError::BackendViolation("text match universe lost validated source".into())
        })?;
        let file = admitted_file(
            index,
            candidate.owner,
            candidate.source_record,
            record,
            context,
        )?;
        files.push(file, context.budget)?;
    }
    drop(anchor);
    sort_unique_candidates(files.as_mut_slice(), context.budget)?;
    Ok(files)
}

fn protected_candidate_files(
    index: &NativeTextIndex,
    root: SelectedTextRoot,
    request: &NativeTextMatchesRequest,
    protected: &ProtectedMatchRepository,
    context: &mut TextReadContext<'_>,
) -> Result<PreparedRows<MatchFile>, IndexError> {
    let constraints = &request.query.constraints;
    if !constraints.language_any_of.is_empty() {
        return Err(IndexError::InvalidInput(
            "native text language constraint requires producer language metadata".into(),
        ));
    }
    let rows = if let Some(path) = &constraints.repo_relative_path_exact {
        protected.observation
            .find_included(path.as_str(), context.budget)?
            .map_or(&[][..], std::slice::from_ref)
    } else {
        protected.observation.included()
    };
    let (directory, _, value) = root.path_field()?;
    let scope = RepositoryPostingScope::new(&protected.repository, directory, value);
    let maximum =
        usize::try_from(MAX_UNANCHORED_DOCS).map_err(|_width| IndexError::ResourceLimited)?;
    let mut files = PreparedRows::new(maximum)?;
    for row in rows {
        context.budget.checkpoint()?;
        let (owner, source) =
            protected_path_owner(index, &row.path, &protected.repository, context)?;
        let Some(candidate) = selected_universe_owner_in_repository(
            root, index.recipe(), owner, source, context, Some(&scope),
        )? else {
            // Included Original files can still be excluded by Text admission.
            continue;
        };
        let record = candidate.record.ok_or(IndexError::DigestConflict)?;
        if record.byte_len != row.byte_len {
            return Err(IndexError::DigestConflict);
        }
        let file = admitted_file(index, owner, source, record, context)?;
        files.push(file, context.budget)?;
    }
    Ok(files)
}

#[cfg(test)]
pub(super) fn repository_candidate_files(
    index: &NativeTextIndex,
    root: SelectedTextRoot,
    repository: &RepoId,
    selection: &OwnerSelection,
    context: &mut TextReadContext<'_>,
) -> Result<PreparedRows<MatchFile>, IndexError> {
    let (directory, _, value) = root.path_field()?;
    let scope = RepositoryPostingScope::new(repository, directory, value);
    let maximum =
        usize::try_from(MAX_UNANCHORED_DOCS).map_err(|_width| IndexError::ResourceLimited)?;
    let mut files = PreparedRows::new(maximum)?;
    let ticket = context.ticket;
    let objects = context.objects;
    let maps = context.maps;
    let selected_len = selection.selected_len();
    let mut admit = |owner, source, budget: &mut WorkBudget| {
        let mut context = TextReadContext {
            ticket,
            objects,
            maps,
            budget,
        };
        let Some(candidate) = selected_universe_owner_in_repository(
            root,
            index.recipe(),
            owner,
            source,
            &mut context,
            Some(&scope),
        )?
        else {
            return if selected_len.is_some() {
                Err(IndexError::CorruptObject(
                    "selected match source is absent from the repository text member".into(),
                ))
            } else {
                Ok(())
            };
        };
        let record = candidate.record.ok_or_else(|| {
            IndexError::CorruptObject(
                "protected match census has a foreign repository owner".into(),
            )
        })?;
        let file = admitted_file(index, owner, source, record, &mut context)?;
        files.push(file, context.budget)
    };
    if let Some(count) = selected_len {
        // The exact path already selected all possible owners from this SourceCut.
        for offset in 0..count {
            let (owner, source) = selection.selected_at(offset).ok_or_else(|| {
                IndexError::BackendViolation("selected match path census lost an owner".into())
            })?;
            admit(owner, source, context.budget)?;
        }
    } else {
        visit_repository_owners(
            directory,
            Some(repository),
            value,
            maps,
            context.budget,
            admit,
        )?;
    }
    sort_unique_candidates(files.as_mut_slice(), context.budget)?;
    Ok(files)
}

type FileKey<'a> = (Option<&'a RepoId>, &'a str);

fn key(file: &MatchFile) -> FileKey<'_> {
    (file.repository.as_ref(), file.path.as_str())
}

fn find_cursor_file(
    files: &[MatchFile],
    cursor: &NativeTextMatchCursor,
    budget: &mut WorkBudget,
) -> Result<usize, IndexError> {
    let target = (cursor.repository.as_ref(), cursor.path.as_str());
    let mut low = 0;
    let mut high = files.len();
    while low < high {
        let middle = usize::midpoint(low, high);
        let candidate = files.get(middle).ok_or(IndexError::ResourceLimited)?;
        match compare(key(candidate), target, budget)? {
            Ordering::Less => low = middle.checked_add(1).ok_or(IndexError::ResourceLimited)?,
            Ordering::Equal => return Ok(middle),
            Ordering::Greater => high = middle,
        }
    }
    Err(IndexError::Conflict)
}

/// Order the private census in place. A refusal can leave its unpublished
/// backing partially sorted. Reject ambiguous keys before reading any bodies.
fn sort_unique_candidates(
    files: &mut [MatchFile],
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    budget.checkpoint()?;
    for root in (0..(files.len() >> 1)).rev() {
        sift_down(files, root, budget)?;
    }
    for end in (1..files.len()).rev() {
        budget.checkpoint()?;
        files.swap(0, end);
        sift_down(
            files.get_mut(..end).ok_or(IndexError::ResourceLimited)?,
            0,
            budget,
        )?;
    }
    for (left, right) in files.iter().zip(files.iter().skip(1)) {
        if compare(key(left), key(right), budget)? == Ordering::Equal {
            return Err(IndexError::CorruptObject(
                "two selected owners claim one repository path".into(),
            ));
        }
    }
    Ok(())
}

fn sift_down(
    files: &mut [MatchFile],
    mut root: usize,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    loop {
        let left = root
            .checked_mul(2)
            .and_then(|index| index.checked_add(1))
            .ok_or(IndexError::ResourceLimited)?;
        let Some(left_file) = files.get(left) else {
            return Ok(());
        };
        let right = left.checked_add(1).ok_or(IndexError::ResourceLimited)?;
        let (child, child_file) = if let Some(right_file) = files.get(right)
            && compare(key(left_file), key(right_file), budget)? == Ordering::Less
        {
            (right, right_file)
        } else {
            (left, left_file)
        };
        let root_file = files.get(root).ok_or(IndexError::ResourceLimited)?;
        if compare(key(root_file), key(child_file), budget)? != Ordering::Less {
            return Ok(());
        }
        files.swap(root, child);
        root = child;
    }
}

fn compare(
    left: FileKey<'_>,
    right: FileKey<'_>,
    budget: &mut WorkBudget,
) -> Result<Ordering, IndexError> {
    if left.0.is_some() || right.0.is_some() {
        let repo_len = |repo: Option<&RepoId>| repo.map_or(0, |repo| repo.as_str().len());
        charge_key_comparison(repo_len(left.0).min(repo_len(right.0)), budget)?;
        let repositories = left.0.cmp(&right.0);
        if repositories != Ordering::Equal {
            return Ok(repositories);
        }
    }
    charge_key_comparison(left.1.len().min(right.1.len()), budget)?;
    Ok(left.1.cmp(right.1))
}

fn charge_key_comparison(prefix_bound: usize, budget: &mut WorkBudget) -> Result<(), IndexError> {
    // A comparison can inspect a shared prefix as long as the shorter key.
    let compared = prefix_bound
        .checked_add(1)
        .ok_or(IndexError::ResourceLimited)?;
    budget.charge(WorkUsage {
        bytes: u64::try_from(compared).map_err(|_width| IndexError::ResourceLimited)?,
        ..WorkUsage::default()
    })
}

/// The authenticated Source record of one admitted candidate owner.
fn admitted_file(
    index: &NativeTextIndex,
    owner: OwnerKey,
    source: ObjectRef,
    record: SourceRecordOwner,
    context: &mut TextReadContext<'_>,
) -> Result<MatchFile, IndexError> {
    context.budget.checkpoint()?;
    // CandidateUniverse already checked the owner-map edge, Source object
    // registration/child and admission policy while this decoded guard lived.
    if !index.validate_selected_source(&record)?
        || !quanta_index_contract::index::is_canonical_source_path(&record.path)
    {
        return Err(IndexError::CorruptObject(
            "native text match candidate differs from its admitted source".into(),
        ));
    }
    let bytes = record
        .path
        .len()
        .checked_add(
            record
                .source_repo_id
                .as_ref()
                .map_or(0, RepoId::backing_capacity),
        )
        .ok_or(IndexError::ResourceLimited)?;
    let memory = context.budget.reserve_memory(
        u64::try_from(bytes).map_err(|_width| IndexError::ResourceLimited)?,
        MemoryLifetime::Temporary,
    )?;
    let file = MatchFile {
        repository: record.source_repo_id.clone(),
        path: record.path.clone(),
        owner,
        source,
        body: record.bytes,
        byte_len: record.byte_len,
        _memory: memory,
    };
    let actual_bytes = file
        .path
        .capacity()
        .checked_add(file.repository.as_ref().map_or(0, RepoId::backing_capacity))
        .ok_or(IndexError::ResourceLimited)?;
    if actual_bytes > bytes {
        return Err(IndexError::ResourceLimited);
    }
    Ok(file)
}

#[cfg(test)]
mod order_tests {
    use std::time::{Duration, Instant};

    use quanta_index_core::index::{ProducerId, StableOwnerId, WorkBudgetDenial, WorkLimits};

    use super::*;

    fn repository(name: &str) -> Result<RepoId, IndexError> {
        RepoId::new(name).map_err(|error| IndexError::InvalidInput(error.to_string()))
    }

    #[test]
    fn shared_prefix_order_charges_comparisons_and_rejects_duplicate_keys() -> Result<(), IndexError>
    {
        let file = |name: char| MatchFile {
            repository: None,
            path: format!("{}{name}", "p".repeat(4_000)),
            owner: OwnerKey {
                producer: ProducerId([1; 16]),
                stable_id: StableOwnerId([1; 16]),
            },
            source: ObjectRef(Digest([2; 32])),
            body: ObjectRef(Digest([3; 32])),
            byte_len: 1,
            _memory: None,
        };
        let deadline = Instant::now()
            .checked_add(Duration::from_secs(60))
            .ok_or(IndexError::ResourceLimited)?;
        let work = |bytes| {
            WorkBudget::new(
                WorkLimits {
                    reads: 0,
                    writes: 0,
                    bytes,
                    mutations: 0,
                },
                deadline,
            )
        };
        let mut short = work(4_001);
        let mut files = ['c', 'a', 'b'].map(file);
        if !matches!(
            sort_unique_candidates(&mut files, &mut short),
            Err(IndexError::ResourceLimited)
        ) || short.first_denial() != Some(WorkBudgetDenial::Bytes)
        {
            return Err(IndexError::BackendViolation(
                "candidate comparison exceeded its budget".into(),
            ));
        }
        let mut paid = work(50_000);
        sort_unique_candidates(&mut files, &mut paid)?;
        if files
            .each_ref()
            .map(|file| file.path.as_bytes().last().copied())
            != [Some(b'a'), Some(b'b'), Some(b'c')]
            || paid.usage().bytes < 8_004
        {
            return Err(IndexError::BackendViolation(
                "candidate order or charged work differs".into(),
            ));
        }
        let mut duplicates = ['a', 'a'].map(file);
        if !matches!(
            sort_unique_candidates(&mut duplicates, &mut paid),
            Err(IndexError::CorruptObject(_))
        ) {
            return Err(IndexError::BackendViolation(
                "duplicate candidate key was accepted".into(),
            ));
        }

        // Repository order decides this comparison and leaves both long path
        // keys untouched, even though their order would go the other way.
        let mut repositories = ['a', 'z'].map(file);
        let [first, second] = &mut repositories;
        first.repository = Some(repository("corp-b")?);
        second.repository = Some(repository("corp-a")?);
        let mut repo_only = work(32);
        sort_unique_candidates(&mut repositories, &mut repo_only)?;
        if repositories
            .each_ref()
            .map(|file| file.repository.as_ref().map(RepoId::as_str))
            != [Some("corp-a"), Some("corp-b")]
            || repo_only.usage().bytes != 14
        {
            return Err(IndexError::BackendViolation(
                "repository comparison charged unrelated paths or changed order".into(),
            ));
        }
        Ok(())
    }
}
