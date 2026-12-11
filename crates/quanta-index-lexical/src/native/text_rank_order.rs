//! The full ranked order of one exhaustive Text query, kept for later pages.
//!
//! A first page already traverses every candidate to report its exact
//! `matched`; capturing the eligible rows in rank order on the way lets a
//! caller answer later pages of the same view, member and query by a cursor
//! search and the projection of their own rows only. Each row keeps its
//! score, owner and representative `CodeSearch` match, never a projection.

use std::sync::Arc;

use quanta_index_core::index::{
    FiniteScore, IndexError, MemoryLease, MemoryLifetime, ObjectRef, OwnerKey, WorkBudget,
    WorkUsage,
};

use super::{text_code_search_rank::CodeSearchMatch, text_query::compare_rank};

/// Admission from the session's separately reserved rank-order share.
/// Capacity refusal disables only this optional cache; ledger failure is hard.
pub trait TextRankMemoryPort: std::fmt::Debug + Send + Sync {
    fn try_reserve(self: Arc<Self>, bytes: u64) -> Result<Option<MemoryLease>, IndexError>;

    fn try_reserve_for_request(
        self: Arc<Self>,
        bytes: u64,
        _budget: &WorkBudget,
    ) -> Result<Option<MemoryLease>, IndexError> {
        self.try_reserve(bytes)
    }
}

/// A continuation can consult its session order after the reader has
/// authenticated the cursor against the selected member.
pub trait TextRankOrderLookup: std::fmt::Debug + Send + Sync {
    fn lookup(&self, budget: &WorkBudget) -> Result<Option<Arc<TextRankOrder>>, IndexError>;
}

/// Maximum rows in an optional complete rank order. Candidate admission has
/// its own bound and can admit an exact query with more results.
pub const MAX_TEXT_RANK_ORDER: u64 = 4_096;

#[expect(
    clippy::as_conversions,
    reason = "a type's size fits u64 on every supported target; usize::try_from is not const"
)]
const ENTRY_BYTES: u64 = std::mem::size_of::<TextRankEntry>() as u64;

/// The heap bytes of the largest order a capture keeps.
pub const MAX_TEXT_RANK_ORDER_BYTES: u64 = MAX_TEXT_RANK_ORDER * ENTRY_BYTES;

/// Rows are reserved in chunks of this many as the capture grows.
const CAPTURE_CHUNK: u64 = 256;

/// One ranked row: what a page cursor and a projection need.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextRankEntry {
    pub score: FiniteScore,
    pub owner: OwnerKey,
    pub code_search: Option<CodeSearchMatch>,
}

/// Every eligible row of one query in page order: score descending, then
/// owner ascending (owner pages) or repository and path ascending (path
/// pages, one row per group, keyed by its representative owner).
#[derive(Debug)]
pub struct TextRankOrder {
    entries: Vec<TextRankEntry>,
    artifact: ObjectRef,
    path: bool,
    // The rows die before their allocation grants.
    memory: Vec<MemoryLease>,
}

impl TextRankOrder {
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[must_use]
    pub fn entries(&self) -> &[TextRankEntry] {
        &self.entries
    }

    /// The selected member artifact the order was ranked from.
    #[must_use]
    pub const fn artifact(&self) -> ObjectRef {
        self.artifact
    }

    /// Whether the rows are `select:path` groups.
    #[must_use]
    pub const fn is_path(&self) -> bool {
        self.path
    }

    /// The heap bytes the rows retain.
    pub fn retained_bytes(&self) -> Result<u64, IndexError> {
        u64::try_from(self.entries.capacity())
            .map_err(|_width| IndexError::ResourceLimited)?
            .checked_mul(ENTRY_BYTES)
            .ok_or(IndexError::ResourceLimited)
    }

    /// Move the rows' custody to `memory`, which must cover them, releasing
    /// the grants they were captured under.
    pub fn with_memory(mut self, memory: MemoryLease) -> Result<Self, IndexError> {
        if memory.bytes() < self.retained_bytes()? {
            return Err(IndexError::ResourceLimited);
        }
        self.memory = vec![memory];
        Ok(self)
    }

    pub fn retained_lease_bytes(&self) -> Result<u64, IndexError> {
        self.memory.iter().try_fold(0u64, |bytes, lease| {
            bytes
                .checked_add(lease.bytes())
                .ok_or(IndexError::ResourceLimited)
        })
    }

    /// Reuse the predecessor's cache grants after exclusive ownership of its
    /// rows has returned. Scratch grants fund this order until the move.
    pub fn with_replacement_memory(
        mut self,
        previous: Self,
        extra: Option<MemoryLease>,
    ) -> Result<Self, IndexError> {
        let required = self.retained_bytes()?;
        let mut funded = previous
            .retained_lease_bytes()?
            .checked_add(extra.as_ref().map_or(0, MemoryLease::bytes))
            .ok_or(IndexError::ResourceLimited)?;
        if funded < required {
            return Err(IndexError::ResourceLimited);
        }
        let Self { entries, mut memory, .. } = previous;
        drop(entries);
        memory.extend(extra);
        while let Some(last) = memory.last() {
            if funded - last.bytes() < required {
                break;
            }
            funded -= last.bytes();
            let _returned = memory.pop();
        }
        self.memory = memory;
        Ok(self)
    }
}

/// A soft capture: above [`MAX_TEXT_RANK_ORDER`] rows, or when its memory is
/// refused, it is abandoned and the query is answered without an order.
pub(super) struct RankOrderCapture {
    entries: Vec<TextRankEntry>,
    memory: Vec<MemoryLease>,
    session_memory: Option<Arc<dyn TextRankMemoryPort>>,
    charge_entry_bytes: bool,
    abandoned: bool,
}

/// Owns an optional owner-page order until mandatory projection finishes.
pub(super) struct OwnerRankCapture {
    capture: Option<RankOrderCapture>,
    _memory: Option<MemoryLease>,
}

impl OwnerRankCapture {
    pub(super) fn try_new(
        memory: Arc<dyn TextRankMemoryPort>,
        budget: &mut WorkBudget,
    ) -> Result<Option<Box<Self>>, IndexError> {
        let bytes = u64::try_from(std::mem::size_of::<Self>())
            .map_err(|_width| IndexError::ResourceLimited)?;
        let Some(backing) = budget.try_optional_read(|work| {
            work.reserve_memory(bytes, MemoryLifetime::Retained)
        })? else {
            return Ok(None);
        };
        Ok(Some(Box::new(Self {
            capture: Some(RankOrderCapture::new(Some(memory))),
            _memory: backing,
        })))
    }

    pub(super) fn push(entry: TextRankEntry, budget: &mut WorkBudget) -> Result<bool, IndexError> {
        let Some(mut capture) = budget
            .with_discardable_memory_mut::<Self, _>(|scratch| scratch.capture.take())
            .flatten()
        else {
            return Ok(false);
        };
        capture.push(entry, budget)?;
        if capture.is_abandoned() {
            drop(budget.take_discardable_memory::<Self>());
            return Ok(false);
        }
        Ok(budget
            .with_discardable_memory_mut::<Self, _>(|scratch| scratch.capture = Some(capture))
            .is_some())
    }

    pub(super) fn finish(mut self, artifact: ObjectRef, matched: u64) -> Option<TextRankOrder> {
        let mut capture = self.capture.take()?;
        if u64::try_from(capture.entries.len()).ok() != Some(matched) {
            return None;
        }
        capture.sort_by(|left, right| {
            compare_rank(left.score.get(), left.owner, right.score.get(), right.owner)
        });
        capture.finish(artifact, false)
    }
}

impl RankOrderCapture {
    pub(super) fn new(session_memory: Option<Arc<dyn TextRankMemoryPort>>) -> Self {
        Self {
            entries: Vec::new(),
            memory: Vec::new(),
            session_memory,
            charge_entry_bytes: true,
            abandoned: false,
        }
    }

    pub(super) fn for_path(session_memory: Option<Arc<dyn TextRankMemoryPort>>) -> Self {
        // Path capture shares the reclaimable key backing and has its own
        // bounded sort work. Its optional rows cannot consume page work.
        Self {
            charge_entry_bytes: false,
            ..Self::new(session_memory)
        }
    }

    pub(super) const fn is_abandoned(&self) -> bool {
        self.abandoned
    }

    pub(super) fn abandon(&mut self) {
        self.abandoned = true;
        self.entries = Vec::new();
        self.memory = Vec::new();
    }

    /// Rewrite the already-funded rows using the verified path order.
    pub(super) fn replace_entries_in_order(
        &mut self,
        mut entries: impl Iterator<Item = TextRankEntry>,
    ) -> Result<(), IndexError> {
        let mismatch =
            || IndexError::BackendViolation("path order and capture cardinality differ".into());
        for row in &mut self.entries {
            *row = entries.next().ok_or_else(mismatch)?;
        }
        if entries.next().is_some() {
            return Err(mismatch());
        }
        Ok(())
    }

    pub(super) fn push(
        &mut self,
        entry: TextRankEntry,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        if self.abandoned {
            return Ok(());
        }
        if self.entries.len() == self.entries.capacity() {
            let capacity = u64::try_from(self.entries.capacity())
                .map_err(|_width| IndexError::ResourceLimited)?;
            let grown = capacity
                .saturating_add(CAPTURE_CHUNK)
                .min(MAX_TEXT_RANK_ORDER);
            let added = grown.saturating_sub(capacity);
            if added == 0 {
                self.abandon();
                return Ok(());
            }
            let bytes = added
                .checked_mul(ENTRY_BYTES)
                .ok_or(IndexError::ResourceLimited)?;
            let added = usize::try_from(added).map_err(|_width| IndexError::ResourceLimited)?;
            // The session controls cache and optional staging admission.
            // Direct lexical requests retain the original budgeted path.
            let lease = if let Some(port) = &self.session_memory {
                budget.checkpoint()?;
                Arc::clone(port).try_reserve_for_request(bytes, budget)?
            } else {
                let lease = budget.try_optional_read(|optional| {
                    if self.charge_entry_bytes {
                        optional.charge(WorkUsage {
                            bytes,
                            ..WorkUsage::default()
                        })?;
                    }
                    optional.reserve_memory(bytes, MemoryLifetime::Retained)
                })?;
                let Some(lease) = lease else {
                    self.abandon();
                    return Ok(());
                };
                lease
            };
            if self.session_memory.is_some() && lease.is_none() {
                self.abandon();
                return Ok(());
            }
            self.memory.extend(lease);
            if self.entries.try_reserve_exact(added).is_err() {
                self.abandon();
                return Ok(());
            }
            if u64::try_from(self.entries.capacity())
                .map_err(|_width| IndexError::ResourceLimited)?
                > grown
            {
                // An allocator may reserve beyond `try_reserve_exact`'s
                // request. Do not retain capacity the share did not fund.
                self.abandon();
                return Ok(());
            }
        }
        self.entries.push(entry);
        Ok(())
    }

    /// The captured rows, already in page order.
    pub(super) fn finish(self, artifact: ObjectRef, path: bool) -> Option<TextRankOrder> {
        (!self.abandoned).then_some(TextRankOrder {
            entries: self.entries,
            artifact,
            path,
            memory: self.memory,
        })
    }

    /// Sort owner-ranked rows into page order.
    pub(super) fn sort_by(
        &mut self,
        compare: impl FnMut(&TextRankEntry, &TextRankEntry) -> std::cmp::Ordering,
    ) {
        self.entries.sort_unstable_by(compare);
    }
}
