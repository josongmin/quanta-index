//! Exact Native `select:path` ranking over authenticated, unique Source paths.
//! The mandatory page keeps only its best K rows. A discardable sidecar keeps
//! ordering keys while a session's optional full-order cache is viable.

use quanta_index_contract::{RepoId, native_protocol::compare_native_text_path_rank_v1};

use super::text_code_search_rank::CodeSearchMatch;
use super::text_rank_order::{RankOrderCapture, TextRankEntry, TextRankOrder};
use quanta_index_core::index::{
    FiniteScore, IndexError, MAX_SOURCE_PATH_BYTES, MemoryLease, MemoryLifetime, ObjectRef,
    OwnerKey, SourceRecordOwner, WorkBudget, WorkUsage,
};
use std::{cmp::Ordering, mem::size_of};

struct Group<T> {
    score: FiniteScore,
    repository: RepoId,
    path: String,
    payload: T,
    // The Source fields die before the retained grant.
    _source_memory: Option<MemoryLease>,
}

struct CaptureKey {
    score: FiniteScore,
    repository: RepoId,
    path: String,
    entry: TextRankEntry,
    // The copied key dies before its optional grant.
    _key_memory: Option<MemoryLease>,
}

/// Optional rank entries and path keys share WorkBudget's discardable slot.
/// A mandatory reservation may reclaim both at any point during the scan.
pub(super) struct PathCaptureScratch {
    data: Option<CaptureData>,
    _box_memory: Option<MemoryLease>,
}

struct CaptureData {
    capture: RankOrderCapture,
    keys: Vec<CaptureKey>,
    _vector_memory: Vec<MemoryLease>,
    lifetime: MemoryLifetime,
}

impl PathCaptureScratch {
    pub(super) fn try_new(
        budget: &mut WorkBudget,
        capture: RankOrderCapture,
    ) -> Result<Option<Box<Self>>, IndexError> {
        Self::try_new_with_lifetime(budget, capture, MemoryLifetime::Temporary)
    }

    /// A path capture returned past Kernel execution must own retained grants
    /// for its box and every copied key backing until the final page finishes.
    pub(super) fn try_new_retained(
        budget: &mut WorkBudget,
        capture: RankOrderCapture,
    ) -> Result<Option<Box<Self>>, IndexError> {
        Self::try_new_with_lifetime(budget, capture, MemoryLifetime::Retained)
    }

    fn try_new_with_lifetime(
        budget: &mut WorkBudget,
        capture: RankOrderCapture,
        lifetime: MemoryLifetime,
    ) -> Result<Option<Box<Self>>, IndexError> {
        let Some(memory) =
            budget.try_optional_read(|work| work.reserve_memory(bytes::<Self>(1)?, lifetime))?
        else {
            return Ok(None);
        };
        Ok(Some(Box::new(Self {
            data: Some(CaptureData {
                capture,
                keys: Vec::new(),
                _vector_memory: Vec::new(),
                lifetime,
            }),
            _box_memory: memory,
        })))
    }

    fn take(budget: &mut WorkBudget) -> Option<Box<Self>> {
        if budget
            .with_discardable_memory_mut::<Self, _>(|_| ())
            .is_some()
        {
            budget.take_discardable_memory::<Self>()
        } else {
            None
        }
    }

    /// Called only after all mandatory page projection work has completed.
    /// The caller owns this optional backing outside the WorkBudget slot only
    /// after there are no further mandatory reservations.
    pub(super) fn finish_order(
        mut self: Box<Self>,
        budget: &mut WorkBudget,
        artifact: ObjectRef,
        matched: u64,
    ) -> Result<Option<TextRankOrder>, IndexError> {
        let Some(mut data) = self.data.take() else {
            return Ok(None);
        };
        if width(data.keys.len())? != matched {
            return Ok(None);
        }
        if !data.sort(budget)? {
            return Ok(None);
        }
        data.capture
            .replace_entries_in_order(data.keys.iter().map(|key| key.entry))?;
        Ok(data.capture.finish(artifact, true))
    }
}

impl CaptureData {
    fn sort(&mut self, budget: &mut WorkBudget) -> Result<bool, IndexError> {
        // Account for the optional copies made while the mandatory query was
        // still running, then compare on the actual remaining request budget.
        // A local work refusal only loses the cache after the page is settled.
        let used = budget.try_optional_read(|work| {
            let entry_bytes = bytes::<TextRankEntry>(1)?;
            let copied = self.keys.iter().try_fold(0u64, |total, row| {
                work.checkpoint()?;
                let key_bytes = row
                    .repository
                    .as_str()
                    .len()
                    .checked_add(row.path.len())
                    .ok_or(IndexError::ResourceLimited)
                    .and_then(width)?;
                total
                    .checked_add(key_bytes)
                    .and_then(|total| total.checked_add(entry_bytes))
                    .ok_or(IndexError::ResourceLimited)
            })?;
            work.charge(WorkUsage {
                bytes: copied,
                ..WorkUsage::default()
            })?;
            sort_in_place(&mut self.keys, false, capture_key, work)
        })?;
        Ok(used.is_some())
    }
}

pub(super) struct PathGroupRow<T> {
    pub payload: T,
}

pub(super) struct PathGroupRanking<T> {
    pub matched: u64,
    pub remaining: u64,
    pub rows: Vec<PathGroupRow<T>>,
    // The row vector dies before its retained capacity grant.
    _rows_memory: Option<MemoryLease>,
}

pub(super) struct PathGroupAccumulator<'a, T> {
    // Max-heap: the worst retained row is at index zero.
    heap: Vec<Group<T>>,
    _heap_memory: Vec<MemoryLease>,
    matched: u64,
    remaining: u64,
    maximum: u64,
    top_k: usize,
    after: Option<(FiniteScore, &'a RepoId, &'a str)>,
    anchor_found: bool,
    last_owner: Option<OwnerKey>,
    capture_active: bool,
    rank: fn(&T) -> (OwnerKey, f64),
    code_search: fn(&T) -> Option<CodeSearchMatch>,
}

fn width(value: usize) -> Result<u64, IndexError> {
    u64::try_from(value).map_err(|_error| IndexError::ResourceLimited)
}

fn bytes<T>(count: usize) -> Result<u64, IndexError> {
    width(
        count
            .checked_mul(size_of::<T>())
            .ok_or(IndexError::ResourceLimited)?,
    )
}

fn compare(
    left: (FiniteScore, &RepoId, &str),
    right: (FiniteScore, &RepoId, &str),
    budget: &mut WorkBudget,
) -> Result<Ordering, IndexError> {
    let compared = left
        .1
        .as_str()
        .len()
        .checked_add(right.1.as_str().len())
        .and_then(|value| value.checked_add(left.2.len()))
        .and_then(|value| value.checked_add(right.2.len()))
        .and_then(|value| value.checked_add(32))
        .ok_or(IndexError::ResourceLimited)?;
    budget.charge(WorkUsage {
        bytes: width(compared)?,
        ..WorkUsage::default()
    })?;
    Ok(compare_native_text_path_rank_v1(left, right))
}

fn group_key<T>(row: &Group<T>) -> (FiniteScore, &RepoId, &str) {
    (row.score, &row.repository, &row.path)
}

fn capture_key(row: &CaptureKey) -> (FiniteScore, &RepoId, &str) {
    (row.score, &row.repository, &row.path)
}

type KeyOf<T> = for<'r> fn(&'r T) -> (FiniteScore, &'r RepoId, &'r str);

fn key_at<'r, T>(
    rows: &'r [T],
    index: usize,
    key: KeyOf<T>,
) -> Result<(FiniteScore, &'r RepoId, &'r str), IndexError> {
    rows.get(index).map(key).ok_or(IndexError::ResourceLimited)
}

fn sift_down<T>(
    rows: &mut [T],
    mut root: usize,
    key: KeyOf<T>,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    loop {
        let left = root
            .checked_mul(2)
            .and_then(|value| value.checked_add(1))
            .ok_or(IndexError::ResourceLimited)?;
        if left >= rows.len() {
            return Ok(());
        }
        let right = left.checked_add(1).ok_or(IndexError::ResourceLimited)?;
        let child = if right < rows.len()
            && compare(key_at(rows, left, key)?, key_at(rows, right, key)?, budget)?
                == Ordering::Less
        {
            right
        } else {
            left
        };
        if compare(key_at(rows, child, key)?, key_at(rows, root, key)?, budget)?
            != Ordering::Greater
        {
            return Ok(());
        }
        rows.swap(root, child);
        root = child;
    }
}

fn sort_in_place<T>(
    rows: &mut [T],
    already_heap: bool,
    key: KeyOf<T>,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    if !already_heap {
        for root in (0..(rows.len() >> 1)).rev() {
            budget.checkpoint()?;
            sift_down(rows, root, key, budget)?;
        }
    }
    // Extract the worst row to the end. The result is best-first.
    for end in (1..rows.len()).rev() {
        budget.checkpoint()?;
        rows.swap(0, end);
        sift_down(
            rows.get_mut(..end).ok_or(IndexError::ResourceLimited)?,
            0,
            key,
            budget,
        )?;
    }
    Ok(())
}

impl<'a, T> PathGroupAccumulator<'a, T> {
    pub(super) fn new(
        maximum: u64,
        top_k: usize,
        after: Option<(FiniteScore, &'a RepoId, &'a str)>,
        rank: fn(&T) -> (OwnerKey, f64),
        code_search: fn(&T) -> Option<CodeSearchMatch>,
        budget: &WorkBudget,
    ) -> Result<Self, IndexError> {
        Ok(Self {
            heap: Vec::new(),
            _heap_memory: Vec::new(),
            matched: 0,
            remaining: 0,
            maximum,
            top_k,
            after,
            anchor_found: after.is_none(),
            last_owner: None,
            capture_active: budget
                .with_discardable_memory_mut::<PathCaptureScratch, _>(|scratch| {
                    scratch.data.is_some()
                })
                .unwrap_or(false),
            rank,
            code_search,
        })
    }

    fn capture_candidate(
        entry: TextRankEntry,
        repository: &RepoId,
        path: &str,
        budget: &mut WorkBudget,
    ) -> Result<bool, IndexError> {
        // Detach only optional state. Until it is put back, every budgeted
        // operation below is optional, so no mandatory reserve can be denied
        // by backing that the WorkBudget slot could otherwise reclaim.
        let Some(mut data) = budget
            .with_discardable_memory_mut::<PathCaptureScratch, _>(|scratch| scratch.data.take())
            .flatten()
        else {
            return Ok(false);
        };
        data.capture.push(entry, budget)?;
        if data.capture.is_abandoned() {
            drop(data);
            drop(PathCaptureScratch::take(budget));
            return Ok(false);
        }
        let len = data.keys.len();
        let capacity = data.keys.capacity();
        if len == capacity {
            let next = capacity
                .max(1)
                .checked_mul(2)
                .ok_or(IndexError::ResourceLimited)?
                .min(
                    usize::try_from(super::text_rank_order::MAX_TEXT_RANK_ORDER)
                        .map_err(|_error| IndexError::ResourceLimited)?,
                );
            if next <= capacity {
                drop(data);
                drop(PathCaptureScratch::take(budget));
                return Ok(false);
            }
            let additional = next
                .checked_sub(capacity)
                .ok_or(IndexError::ResourceLimited)?;
            let Some(grant) = budget.try_optional_read(|work| {
                work.reserve_memory(bytes::<CaptureKey>(additional)?, data.lifetime)
            })?
            else {
                drop(data);
                drop(PathCaptureScratch::take(budget));
                return Ok(false);
            };
            data._vector_memory.extend(grant);
            if data.keys.try_reserve_exact(additional).is_err() || data.keys.capacity() > next {
                drop(data);
                drop(PathCaptureScratch::take(budget));
                return Ok(false);
            }
        }
        let key_bytes = repository
            .as_str()
            .len()
            .checked_add(path.len())
            .ok_or(IndexError::ResourceLimited)?;
        let Some(key_memory) = budget
            .try_optional_read(|work| work.reserve_memory(width(key_bytes)?, data.lifetime))?
        else {
            drop(data);
            drop(PathCaptureScratch::take(budget));
            return Ok(false);
        };
        let key = CaptureKey {
            score: entry.score,
            repository: repository.clone(),
            path: path.to_owned(),
            entry,
            _key_memory: key_memory,
        };
        data.keys.push(key);
        // If another optional operation discarded the empty slot, dropping
        // this detached data releases both rank entries and path keys.
        let installed = budget.with_discardable_memory_mut::<PathCaptureScratch, _>(|scratch| {
            scratch.data = Some(data);
        });
        Ok(installed.is_some())
    }

    fn reserve_heap_slot(&mut self, budget: &mut WorkBudget) -> Result<(), IndexError> {
        if self.heap.len() < self.heap.capacity() {
            return Ok(());
        }
        let current = self.heap.capacity();
        let next = current
            .max(1)
            .checked_mul(2)
            .ok_or(IndexError::ResourceLimited)?
            .min(self.top_k);
        if next <= current {
            return Err(IndexError::ResourceLimited);
        }
        let additional = next
            .checked_sub(current)
            .ok_or(IndexError::ResourceLimited)?;
        let grant =
            budget.reserve_memory(bytes::<Group<T>>(additional)?, MemoryLifetime::Retained)?;
        self.heap
            .try_reserve_exact(additional)
            .map_err(|_error| IndexError::ResourceLimited)?;
        if self.heap.capacity() > next {
            return Err(IndexError::ResourceLimited);
        }
        self._heap_memory.extend(grant);
        Ok(())
    }

    fn retained_group(
        payload: T,
        score: FiniteScore,
        source: SourceRecordOwner,
        budget: &mut WorkBudget,
    ) -> Result<Group<T>, IndexError> {
        let (mut record, memory) = source.into_retained_parts(budget)?;
        let repository = record
            .source_repo_id
            .take()
            .ok_or(IndexError::SnapshotUnavailable)?;
        Ok(Group {
            score,
            repository,
            path: record.path,
            payload,
            _source_memory: memory,
        })
    }

    /// The caller has authenticated the selected owner and its reverse path
    /// binding against one pinned SourceCut. A distinct owner cannot claim the
    /// same canonical `(repository,path)` in that cut.
    #[cfg(test)]
    pub(super) fn consider(
        &mut self,
        payload: T,
        source: SourceRecordOwner,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        self.consider_with(payload, source, budget, |_, _| Ok(()))
    }

    pub(super) fn consider_with(
        &mut self,
        mut payload: T,
        source: SourceRecordOwner,
        budget: &mut WorkBudget,
        project: impl FnOnce(&mut T, &mut WorkBudget) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        let path = &source.path;
        if path.is_empty()
            || path.len() > MAX_SOURCE_PATH_BYTES
            || path.starts_with('/')
            || path.contains('\0')
            || path
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..")
        {
            return Err(IndexError::CorruptObject(
                "native text path group has invalid source path".into(),
            ));
        }
        let repository = source
            .source_repo_id
            .as_ref()
            .ok_or(IndexError::SnapshotUnavailable)?;
        let (owner, raw_score) = (self.rank)(&payload);
        let score = FiniteScore::new(raw_score).map_err(|_error| {
            IndexError::CorruptObject("native path group has nonfinite score".into())
        })?;
        if self.last_owner.is_some_and(|prior| owner <= prior) {
            return Err(IndexError::CorruptObject(
                "native path groups repeat or reverse an owner".into(),
            ));
        }
        let matched = self
            .matched
            .checked_add(1)
            .ok_or(IndexError::ResourceLimited)?;
        if matched > self.maximum {
            return Err(IndexError::ResourceLimited);
        }
        self.last_owner = Some(owner);
        self.matched = matched;
        if self.capture_active {
            let entry = TextRankEntry {
                score,
                owner,
                code_search: (self.code_search)(&payload),
            };
            self.capture_active = Self::capture_candidate(entry, repository, path, budget)?;
        }
        let eligible = if let Some(after) = self.after {
            let order = compare((score, repository, path), after, budget)?;
            if order == Ordering::Equal {
                self.anchor_found = true;
            }
            order == Ordering::Greater
        } else {
            true
        };
        if !eligible {
            return Ok(());
        }
        self.remaining = self
            .remaining
            .checked_add(1)
            .ok_or(IndexError::ResourceLimited)?;
        if self.top_k == 0 {
            return Ok(());
        }
        if self.heap.len() < self.top_k {
            self.reserve_heap_slot(budget)?;
            project(&mut payload, budget)?;
            let group = Self::retained_group(payload, score, source, budget)?;
            self.heap.push(group);
            let mut child = self.heap.len().saturating_sub(1);
            while child != 0 {
                let parent = child.saturating_sub(1) >> 1;
                if compare(
                    key_at(&self.heap, child, group_key::<T>)?,
                    key_at(&self.heap, parent, group_key::<T>)?,
                    budget,
                )? != Ordering::Greater
                {
                    break;
                }
                self.heap.swap(child, parent);
                child = parent;
            }
        } else if compare(
            (score, repository, path),
            key_at(&self.heap, 0, group_key::<T>)?,
            budget,
        )? == Ordering::Less
        {
            // The current root cannot be returned after this comparison.
            // Release its key before asking for the replacement's grant.
            let tail = self.heap.len().saturating_sub(1);
            self.heap.swap(0, tail);
            drop(self.heap.pop());
            project(&mut payload, budget)?;
            let group = Self::retained_group(payload, score, source, budget)?;
            self.heap.push(group);
            self.heap.swap(0, tail);
            sift_down(&mut self.heap, 0, group_key::<T>, budget)?;
        }
        Ok(())
    }

    pub(super) fn finish(
        mut self,
        budget: &mut WorkBudget,
    ) -> Result<PathGroupRanking<T>, IndexError> {
        budget.checkpoint()?;
        if !self.anchor_found {
            return Err(IndexError::InvalidInput(
                "native path rank-after anchor is absent from eligible groups".into(),
            ));
        }
        // Settle the required page while optional rank state remains
        // reclaimable by each mandatory reservation below.
        sort_in_place(&mut self.heap, true, group_key::<T>, budget)?;
        let count = self.heap.len();
        let row_bytes = bytes::<PathGroupRow<T>>(count)?;
        let rows_memory = if row_bytes == 0 {
            None
        } else {
            budget.reserve_memory(row_bytes, MemoryLifetime::Retained)?
        };
        let mut rows = Vec::new();
        rows.try_reserve_exact(count)
            .map_err(|_error| IndexError::ResourceLimited)?;
        if rows.capacity() > count {
            return Err(IndexError::ResourceLimited);
        }
        budget.charge(WorkUsage {
            bytes: row_bytes,
            ..WorkUsage::default()
        })?;
        let heap = std::mem::take(&mut self.heap);
        rows.extend(heap.into_iter().map(|group| PathGroupRow {
            payload: group.payload,
        }));
        self._heap_memory.clear();
        Ok(PathGroupRanking {
            matched: self.matched,
            remaining: self.remaining,
            rows,
            _rows_memory: rows_memory,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::text_query::NativeTextRankedHit;
    use quanta_index_core::index::{
        Digest, MemoryLeaseOwner, MemoryScope, MemoryScopePort, NativeTextHitSource, ObjectRef,
        ProducerId, SourceRecord, SourceTextAdmission, StableOwnerId, WorkLimits,
    };
    use std::{
        sync::{
            Arc,
            atomic::{AtomicU64, Ordering as AtomicOrdering},
        },
        time::{Duration, Instant},
    };

    struct TestMemory;

    impl MemoryScopePort for TestMemory {
        fn reserve(&self, bytes: u64, _: MemoryLifetime) -> Result<MemoryLease, IndexError> {
            Ok(MemoryLease::new(bytes, Arc::new(Self)))
        }
    }

    impl MemoryLeaseOwner for TestMemory {
        fn release(&self, _: u64) {}
    }

    fn budget() -> Result<WorkBudget, IndexError> {
        let deadline = Instant::now()
            .checked_add(Duration::from_secs(30))
            .ok_or(IndexError::ResourceLimited)?;
        let mut budget = WorkBudget::new(
            WorkLimits {
                reads: 0,
                writes: 0,
                bytes: 10_000_000,
                mutations: 0,
            },
            deadline,
        );
        budget.bind_memory_scope(Some(MemoryScope::new(Arc::new(TestMemory))));
        Ok(budget)
    }

    struct PressureMemory {
        used: Arc<AtomicU64>,
        limit: u64,
    }
    impl MemoryScopePort for PressureMemory {
        fn reserve(&self, bytes: u64, _: MemoryLifetime) -> Result<MemoryLease, IndexError> {
            let _prior = self
                .used
                .fetch_update(AtomicOrdering::SeqCst, AtomicOrdering::SeqCst, |used| {
                    used.checked_add(bytes).filter(|next| *next <= self.limit)
                })
                .map_err(|_prior| IndexError::ResourceLimited)?;
            Ok(MemoryLease::new(
                bytes,
                Arc::new(Self {
                    used: Arc::clone(&self.used),
                    limit: self.limit,
                }),
            ))
        }
    }
    impl MemoryLeaseOwner for PressureMemory {
        fn release(&self, bytes: u64) {
            let _prior = self.used.fetch_sub(bytes, AtomicOrdering::SeqCst);
        }
    }

    fn pressure_budget(limit: u64) -> Result<(WorkBudget, Arc<AtomicU64>), IndexError> {
        let used = Arc::new(AtomicU64::new(0));
        let mut work = budget()?;
        work.bind_memory_scope(Some(MemoryScope::new(Arc::new(PressureMemory {
            used: Arc::clone(&used),
            limit,
        }))));
        Ok((work, used))
    }

    fn owner(number: u16) -> OwnerKey {
        let mut stable = [0; 16];
        stable[..2].copy_from_slice(&number.to_be_bytes());
        OwnerKey {
            producer: ProducerId([1; 16]),
            stable_id: StableOwnerId(stable),
        }
    }

    fn hit(number: u16, score: f64) -> NativeTextRankedHit {
        NativeTextRankedHit {
            owner: owner(number),
            source: NativeTextHitSource::Durable(ObjectRef(Digest([1; 32]))),
            score,
            code_search: None,
        }
    }

    fn source(repo: &str, path: &str) -> Result<SourceRecordOwner, IndexError> {
        Ok(SourceRecordOwner::new_unscoped(SourceRecord {
            path: path.to_owned(),
            bytes: ObjectRef(Digest([2; 32])),
            byte_len: 0,
            text: SourceTextAdmission::Excluded,
            source_repo_id: Some(
                RepoId::new(repo).map_err(|error| IndexError::InvalidInput(error.to_string()))?,
            ),
            language: None,
        }))
    }

    fn rank(hit: &NativeTextRankedHit) -> (OwnerKey, f64) {
        (hit.owner, hit.score)
    }

    fn code_search(hit: &NativeTextRankedHit) -> Option<CodeSearchMatch> {
        hit.code_search
    }

    #[test]
    fn tied_scores_sort_by_repository_then_path_across_unique_owners() -> Result<(), IndexError> {
        let mut work = budget()?;
        let mut groups = PathGroupAccumulator::new(4, 2, None, rank, code_search, &work)?;
        groups.consider(hit(1, 0.7), source("repo-b", "same.rs")?, &mut work)?;
        groups.consider(hit(2, 0.7), source("repo-a", "same.rs")?, &mut work)?;
        groups.consider(hit(3, 0.7), source("repo-a", "a.rs")?, &mut work)?;
        groups.consider(hit(4, 0.7), source("repo-b", "other.rs")?, &mut work)?;
        let result = groups.finish(&mut work)?;
        assert_eq!((result.matched, result.remaining), (4, 4));
        assert_eq!(
            result
                .rows
                .iter()
                .map(|row| row.payload.owner)
                .collect::<Vec<_>>(),
            vec![owner(3), owner(2)]
        );
        Ok(())
    }

    #[test]
    fn exact_anchor_counts_suffix_and_rejects_absence() -> Result<(), IndexError> {
        let mut work = budget()?;
        let repo_a =
            RepoId::new("repo-a").map_err(|error| IndexError::InvalidInput(error.to_string()))?;
        let score =
            FiniteScore::new(0.7).map_err(|error| IndexError::InvalidInput(error.to_string()))?;
        let mut groups = PathGroupAccumulator::new(
            4,
            1,
            Some((score, &repo_a, "a.rs")),
            rank,
            code_search,
            &work,
        )?;
        groups.consider(hit(1, 0.7), source("repo-b", "a.rs")?, &mut work)?;
        groups.consider(hit(2, 0.7), source("repo-a", "b.rs")?, &mut work)?;
        groups.consider(hit(3, 0.7), source("repo-a", "a.rs")?, &mut work)?;
        let result = groups.finish(&mut work)?;
        assert_eq!((result.matched, result.remaining), (3, 2));
        assert_eq!(
            result.rows.first().map(|row| row.payload.owner),
            Some(owner(2))
        );

        let mut absent = PathGroupAccumulator::new(
            1,
            1,
            Some((score, &repo_a, "missing.rs")),
            rank,
            code_search,
            &work,
        )?;
        absent.consider(hit(4, 0.7), source("repo-a", "a.rs")?, &mut work)?;
        assert!(matches!(
            absent.finish(&mut work),
            Err(IndexError::InvalidInput(_))
        ));
        Ok(())
    }

    #[test]
    fn owner_order_and_declared_document_bound_are_enforced() -> Result<(), IndexError> {
        let mut work = budget()?;
        let mut groups = PathGroupAccumulator::new(1, 1, None, rank, code_search, &work)?;
        groups.consider(hit(2, 0.1), source("repo", "a.rs")?, &mut work)?;
        assert!(matches!(
            groups.consider(hit(1, 0.2), source("repo", "b.rs")?, &mut work),
            Err(IndexError::CorruptObject(_))
        ));
        assert!(matches!(
            groups.consider(hit(3, 0.2), source("repo", "b.rs")?, &mut work),
            Err(IndexError::ResourceLimited)
        ));
        Ok(())
    }

    #[test]
    fn viable_capture_orders_every_group_without_changing_the_bounded_page()
    -> Result<(), IndexError> {
        let mut work = budget()?;
        let scratch = PathCaptureScratch::try_new(&mut work, RankOrderCapture::for_path(None))?
            .ok_or(IndexError::ResourceLimited)?;
        let (result, scratch) = work.with_discardable_memory(scratch, |work| {
            let mut groups = PathGroupAccumulator::new(3, 1, None, rank, code_search, work)?;
            groups.consider(hit(1, 0.7), source("repo", "b.rs")?, work)?;
            groups.consider(hit(2, 0.7), source("repo", "a.rs")?, work)?;
            groups.consider(hit(3, 0.7), source("repo", "c.rs")?, work)?;
            let ranked = groups.finish(work)?;
            assert_eq!(
                ranked.rows.first().map(|row| row.payload.owner),
                Some(owner(2))
            );
            Ok::<_, IndexError>(ranked.matched)
        });
        let matched = result?;
        let order = scratch
            .ok_or(IndexError::ResourceLimited)?
            .finish_order(&mut work, ObjectRef(Digest([3; 32])), matched)?
            .ok_or(IndexError::ResourceLimited)?;
        assert_eq!(
            order
                .entries()
                .iter()
                .map(|entry| entry.owner)
                .collect::<Vec<_>>(),
            vec![owner(2), owner(1), owner(3)]
        );
        Ok(())
    }

    #[test]
    fn abandoned_full_order_releases_optional_keys_and_keeps_bounded_page() -> Result<(), IndexError>
    {
        let mut work = budget()?;
        let scratch = PathCaptureScratch::try_new(&mut work, RankOrderCapture::for_path(None))?
            .ok_or(IndexError::ResourceLimited)?;
        let (result, remaining_scratch) = work.with_discardable_memory(scratch, |work| {
            let mut groups = PathGroupAccumulator::new(4_097, 1, None, rank, code_search, work)?;
            for number in 1..=4_097u16 {
                groups.consider(
                    hit(number, 0.7),
                    source("repo", &format!("f/{number:04}.rs"))?,
                    work,
                )?;
            }
            if work
                .with_discardable_memory_mut::<PathCaptureScratch, _>(|_| ())
                .is_some()
            {
                return Err(IndexError::BackendViolation(
                    "oversized path capture kept its optional state".into(),
                ));
            }
            let ranked = groups.finish(work)?;
            assert_eq!(
                (ranked.matched, ranked.remaining, ranked.rows.len()),
                (4_097, 4_097, 1)
            );
            assert_eq!(
                ranked.rows.first().map(|row| row.payload.owner),
                Some(owner(1))
            );
            Ok::<_, IndexError>(())
        });
        result?;
        assert!(remaining_scratch.is_none());
        Ok(())
    }

    #[test]
    fn replacing_heap_root_only_needs_the_winners_retained_keys() -> Result<(), IndexError> {
        let component = "a".repeat(128);
        let make_source = |number| {
            source(
                "repo",
                &format!("{component}/{component}/{component}/{component}/{number:04}.rs"),
            )
        };
        let key = make_source(1)?;
        let repo = key
            .source_repo_id
            .as_ref()
            .ok_or(IndexError::ResourceLimited)?;
        let key_bytes = width(key.path.capacity())?
            .checked_add(width(repo.backing_capacity())?)
            .ok_or(IndexError::ResourceLimited)?;
        let result_bytes = bytes::<PathGroupRow<NativeTextRankedHit>>(2)?;
        let heap_bytes = bytes::<Group<NativeTextRankedHit>>(2)?;
        assert!(result_bytes < key_bytes);
        let limit = key_bytes
            .checked_mul(2)
            .and_then(|keys| keys.checked_add(result_bytes))
            .and_then(|total| total.checked_add(heap_bytes))
            .ok_or(IndexError::ResourceLimited)?;
        let (mut work, used) = pressure_budget(limit)?;
        let mut groups = PathGroupAccumulator::new(4, 2, None, rank, code_search, &work)?;
        for (number, score) in [(1, 0.1), (2, 0.3), (3, 0.8), (4, 0.7)] {
            groups.consider(hit(number, score), make_source(number)?, &mut work)?;
        }
        let result = groups.finish(&mut work)?;
        assert_eq!((result.matched, result.remaining), (4, 4));
        assert_eq!(
            result
                .rows
                .iter()
                .map(|row| row.payload.owner)
                .collect::<Vec<_>>(),
            [owner(3), owner(4)]
        );
        assert_eq!(work.first_denial(), None);
        drop(result);
        assert_eq!(used.load(AtomicOrdering::SeqCst), 0);
        Ok(())
    }

    #[test]
    fn mandatory_reservation_reclaims_rank_entries_with_path_keys() -> Result<(), IndexError> {
        const LIMIT: u64 = 100_000;
        let (mut work, used) = pressure_budget(LIMIT)?;
        let scratch = PathCaptureScratch::try_new(&mut work, RankOrderCapture::for_path(None))?
            .ok_or(IndexError::ResourceLimited)?;
        let (result, remaining_scratch) = work.with_discardable_memory(scratch, |work| {
            let mut groups = PathGroupAccumulator::new(1, 0, None, rank, code_search, work)?;
            groups.consider(hit(1, 0.7), source("repo", "a.rs")?, work)?;
            let ranked = groups.finish(work)?;
            assert_eq!(
                (ranked.matched, ranked.remaining, ranked.rows.len()),
                (1, 1, 0)
            );
            assert!(used.load(AtomicOrdering::SeqCst) >= bytes::<TextRankEntry>(256)?);
            let mandatory = work
                .reserve_memory(LIMIT, MemoryLifetime::Temporary)?
                .ok_or(IndexError::ResourceLimited)?;
            assert_eq!(used.load(AtomicOrdering::SeqCst), LIMIT);
            assert_eq!(work.first_denial(), None);
            drop(mandatory);
            Ok::<_, IndexError>(())
        });
        result?;
        assert!(remaining_scratch.is_none());
        assert_eq!(used.load(AtomicOrdering::SeqCst), 0);
        Ok(())
    }

    #[test]
    fn optional_sort_work_refusal_keeps_the_settled_page() -> Result<(), IndexError> {
        let copy_bytes = bytes::<TextRankEntry>(3)?
            .checked_add(24)
            .ok_or(IndexError::ResourceLimited)?;
        let deadline = Instant::now()
            .checked_add(Duration::from_secs(30))
            .ok_or(IndexError::ResourceLimited)?;
        let mut work = WorkBudget::new(
            WorkLimits {
                reads: 0,
                writes: 0,
                bytes: copy_bytes
                    .checked_add(1)
                    .ok_or(IndexError::ResourceLimited)?,
                mutations: 0,
            },
            deadline,
        );
        work.bind_memory_scope(Some(MemoryScope::new(Arc::new(TestMemory))));
        let scratch = PathCaptureScratch::try_new(&mut work, RankOrderCapture::for_path(None))?
            .ok_or(IndexError::ResourceLimited)?;
        let (result, scratch) = work.with_discardable_memory(scratch, |work| {
            let mut groups = PathGroupAccumulator::new(3, 0, None, rank, code_search, work)?;
            for (number, path) in [(1, "a.rs"), (2, "b.rs"), (3, "c.rs")] {
                groups.consider(hit(number, 0.7), source("repo", path)?, work)?;
            }
            let ranked = groups.finish(work)?;
            assert_eq!(
                (ranked.matched, ranked.remaining, ranked.rows.len()),
                (3, 3, 0)
            );
            Ok::<_, IndexError>(ranked.matched)
        });
        let matched = result?;
        let order = scratch.ok_or(IndexError::ResourceLimited)?.finish_order(
            &mut work,
            ObjectRef(Digest([3; 32])),
            matched,
        )?;
        assert!(order.is_none());
        assert_eq!(work.usage().bytes, copy_bytes);
        assert_eq!(work.first_denial(), None);
        Ok(())
    }

    #[test]
    fn retained_path_capture_funds_every_key_across_execution() -> Result<(), IndexError> {
        struct RetainedOnly;
        impl MemoryScopePort for RetainedOnly {
            fn reserve(
                &self,
                bytes: u64,
                lifetime: MemoryLifetime,
            ) -> Result<MemoryLease, IndexError> {
                if lifetime != MemoryLifetime::Retained {
                    return Err(IndexError::ResourceLimited);
                }
                Ok(MemoryLease::new(bytes, Arc::new(Self)))
            }
        }
        impl MemoryLeaseOwner for RetainedOnly {
            fn release(&self, _bytes: u64) {}
        }
        let deadline = Instant::now()
            .checked_add(Duration::from_secs(30))
            .ok_or(IndexError::ResourceLimited)?;
        let mut work = WorkBudget::new(
            WorkLimits {
                reads: 0,
                writes: 0,
                bytes: 1_000_000,
                mutations: 0,
            },
            deadline,
        );
        work.bind_memory_scope(Some(MemoryScope::new(Arc::new(RetainedOnly))));
        assert!(
            PathCaptureScratch::try_new(&mut work, RankOrderCapture::for_path(None))?.is_none()
        );
        let scratch =
            PathCaptureScratch::try_new_retained(&mut work, RankOrderCapture::for_path(None))?
                .ok_or(IndexError::ResourceLimited)?;
        let (result, scratch) = work.with_discardable_memory(scratch, |work| {
            let mut groups = PathGroupAccumulator::new(2, 0, None, rank, code_search, work)?;
            groups.consider(hit(1, 0.7), source("repo", "b.rs")?, work)?;
            groups.consider(hit(2, 0.7), source("repo", "a.rs")?, work)?;
            let ranked = groups.finish(work)?;
            Ok::<_, IndexError>(ranked.matched)
        });
        let matched = result?;
        let order = scratch
            .ok_or(IndexError::ResourceLimited)?
            .finish_order(&mut work, ObjectRef(Digest([3; 32])), matched)?
            .ok_or(IndexError::ResourceLimited)?;
        assert_eq!(
            order
                .entries()
                .iter()
                .map(|entry| entry.owner)
                .collect::<Vec<_>>(),
            vec![owner(2), owner(1)]
        );
        Ok(())
    }
}
