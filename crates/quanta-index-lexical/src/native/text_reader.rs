//! Ticket-bound query adapter for the native text member. The planner IR and
//! BM25 execution remain owned by their existing lexical modules.

use std::{borrow::Cow, sync::Arc};

use super::text::{BoundTextMember, TextReadIndexes, authenticated_text_source, valid_path};
use super::text_memory::PreparedRows;
use super::text_path_group::PathCaptureScratch;
use super::text_rank_order::{OwnerRankCapture, RankOrderCapture};
use super::{
    Bm25Policy, CodeSearchMatch, NativeTextIndex, OwnedCodeSearchExcerpt, TextRankEntry,
    TextRankOrder, TextRankOrderLookup, TextReadContext, TextRecipe,
};
use super::{
    text_overlay::{
        MAX_TEXT_OVERLAY_DOCUMENT_BYTES, MAX_TEXT_OVERLAY_DOCUMENTS, MAX_TEXT_OVERLAY_TOTAL_BYTES,
        TextOverlayInput,
    },
    text_query::{
        NativeTextHitSource, PreviewSelection, PreviewSource, PreviewVisitor, ProtectedContentQuery, TextContentExecution,
        TextOverlaySource,
    },
};
use crate::plan::LexicalPlan;
use crate::symbol::ResultSurface;
use quanta_index_contract::lex::LanguageCode;
use quanta_index_contract::{
    PreviewUnavailableReason, RepoId,
    native_protocol::{MAX_NATIVE_TEXT_TOP_K, NativeTextPreview, NativeTextPreviewEvidence},
};
use quanta_index_core::index::{
    FiniteScore, IndexError, IndexQueryPort, MemoryLease, MemoryLifetime, ObjectRef, OwnerKey,
    ProtectedTextObservation, QueryOutcome, QueryReadContext, SourcePathOwners, SourceRecord,
    SourceRecordOwner, WorkBudget, WorkUsage, effort::ResourceNeed, owner_map_key,
    visit_repository_path_sources,
};

/// A planned request retains the canonical lexical plan and a bounded result cap.
/// Lowering from the public text-query request belongs to the calling runtime.
#[derive(Debug)]
pub struct PlannedTextRead {
    pub plan: LexicalPlan,
    pub top_k: u32,
    rank_after: Option<(ObjectRef, FiniteScore, OwnerKey)>,
    path_rank_after: Option<(ObjectRef, FiniteScore, RepoId, String)>,
    // The owned path/repository anchor dies before its retained grant.
    _path_rank_after_memory: Option<MemoryLease>,
    repository_scope: Option<RepoId>,
    protected_observation: Option<Arc<ProtectedTextObservation>>,
    protected_path_scope: Option<quanta_index_contract::native_protocol::NativeSourcePathScopeV1>,
    protected_path_order: quanta_index_contract::native_protocol::NativeTextPathOrderV1,
    _protected_path_scope_memory: Option<MemoryLease>,
    project_protected_excerpts: bool,
    // The owned repository identity dies before its retained grant.
    _repository_scope_memory: Option<MemoryLease>,
    constraints: quanta_index_contract::QueryConstraintSetV1,
    // Owned path backing drops before its retained grant. Deep Clone is unavailable.
    _constraint_memory: Option<MemoryLease>,
    plan_memory: [Option<MemoryLease>; 3],
    preview: bool,
    overlay: Vec<TextOverlayReadDocument>,
    // The caller funds the owned row container before constructing it.
    overlay_memory: Option<MemoryLease>,
    // Set by `with_overlay`, including for an empty captured corpus.
    overlay_read: bool,
    order: OrderMode,
}

/// How a page uses a full ranked order.
#[derive(Debug, Default)]
enum OrderMode {
    /// Rank and project as usual.
    #[default]
    Scan,
    /// Rank, project the first page and also capture the full order.
    Capture(Option<Arc<dyn super::text_rank_order::TextRankMemoryPort>>),
    /// Answer from a cached order of the same view, member and query:
    /// search the cursor in it and project only the page's own rows.
    Cached(Arc<TextRankOrder>),
    /// Resolve the retained order only after checking a continuation's artifact.
    Continuation(Box<dyn TextRankOrderLookup>),
}

/// One captured overlay row. `None` text masks the selected durable owner;
/// a present empty string is an indexed empty document.
///
/// Overlay file identity is `(repository, path)`: duplicate detection and
/// durable-owner resolution never compare a relative path alone, because one
/// selected view may hold the same relative path in several repositories.
/// The repository is never taken from a caller-supplied name:
///
/// - An owner with a durable record in the selected view keeps that
///   authenticated record's `source_repo_id`, including when `path` renames
///   it. Such a row must not name a `repository_witness`.
/// - An owner without a durable record (an unsaved new file) must carry an
///   explicit `path` and a `repository_witness`: another owner with a durable
///   record in the same selected view. The witness record's authenticated
///   `source_repo_id` (the unscoped slot when absent) is the new file's
///   repository. A witness outside the selected view is refused, so a new
///   file can only join a repository that is a member of that view.
/// - A deletion row (`text=None`) carries neither a path nor a witness.
#[derive(Debug)]
pub struct TextOverlayReadDocument {
    pub owner: OwnerKey,
    pub revision: u64,
    pub text: Option<Arc<str>>,
    pub path: Option<Arc<str>>,
    pub repository_witness: Option<OwnerKey>,
}

impl PlannedTextRead {
    /// Materialize display context from admitted bytes on a protected path page.
    #[must_use]
    pub fn with_protected_code_search_excerpts(mut self) -> Self {
        self.project_protected_excerpts = true;
        self
    }

    pub fn with_protected_source(
        self,
        repository: &RepoId,
        observation: &Arc<ProtectedTextObservation>,
        reserve: impl Fn(u64, MemoryLifetime) -> Result<Option<MemoryLease>, IndexError>,
    ) -> Result<Self, IndexError> {
        let mut planned = self.with_repository_scope(repository, reserve)?;
        planned.protected_observation = Some(Arc::clone(observation));
        Ok(planned)
    }

    /// Restrict the already authenticated protected path read before ranking.
    pub fn with_protected_path_options(
        mut self,
        options: &quanta_index_contract::native_protocol::NativeProtectedTextPathOptionsV1,
        budget: &WorkBudget,
    ) -> Result<Self, IndexError> {
        use quanta_index_contract::native_protocol::NativeSourcePathScopeV1;
        if self.protected_observation.is_none() || self.plan.filters.surface != ResultSurface::Path {
            return Err(IndexError::SnapshotUnavailable);
        }
        self.protected_path_scope = None;
        self._protected_path_scope_memory = None;
        if !options.scope.is_empty() {
            let bytes = NativeSourcePathScopeV1::backing_bytes(&options.scope)
                .map_err(|cause| IndexError::InvalidInput(cause.into()))?;
            let bytes = u64::try_from(bytes).map_err(|_width| IndexError::ResourceLimited)?;
            let memory = budget.reserve_memory(bytes, MemoryLifetime::Retained)?;
            let scope = NativeSourcePathScopeV1::compile(&options.scope)
                .map_err(|cause| IndexError::InvalidInput(cause.into()))?;
            self.protected_path_scope = Some(scope);
            self._protected_path_scope_memory = memory;
        }
        self.protected_path_order = options.order;
        Ok(self)
    }

    /// Restrict ranking to authenticated Source records in this repository.
    /// The scope is internal to the planned read, not part of the query syntax.
    pub fn with_repository_scope(
        mut self,
        repository: &RepoId,
        reserve: impl Fn(u64, MemoryLifetime) -> Result<Option<MemoryLease>, IndexError>,
    ) -> Result<Self, IndexError> {
        if self.protected_observation.is_some() {
            return Err(IndexError::Conflict);
        }
        let bytes = u64::try_from(repository.as_str().len())
            .map_err(|_error| IndexError::ResourceLimited)?;
        let memory = reserve(bytes, MemoryLifetime::Retained)?;
        let owned = repository.clone();
        if u64::try_from(owned.backing_capacity()).map_err(|_error| IndexError::ResourceLimited)?
            > bytes
        {
            return Err(IndexError::ResourceLimited);
        }
        let old_scope = std::mem::replace(&mut self.repository_scope, Some(owned));
        let old_memory = std::mem::replace(&mut self._repository_scope_memory, memory);
        drop(old_scope);
        drop(old_memory);
        Ok(self)
    }

    /// Attach selected-source preview evidence to the first ranked result.
    #[must_use]
    pub fn with_preview(mut self) -> Self {
        self.preview = true;
        self
    }

    /// Continue the selected ranking after an authenticated same-view anchor.
    /// The query owner validates score and query binding before execution.
    #[must_use]
    pub fn with_rank_after(
        mut self,
        rank_after: Option<(ObjectRef, FiniteScore, OwnerKey)>,
    ) -> Self {
        self.rank_after = rank_after;
        self
    }

    /// Continue a Path projection in the artifact that issued the anchor.
    #[must_use]
    pub fn with_path_rank_after_v1(
        mut self,
        artifact: ObjectRef,
        (score, repository, path): (FiniteScore, RepoId, String),
        memory: Option<MemoryLease>,
    ) -> Self {
        let old_anchor = self
            .path_rank_after
            .replace((artifact, score, repository, path));
        let old_memory = std::mem::replace(&mut self._path_rank_after_memory, memory);
        drop(old_anchor);
        drop(old_memory);
        self
    }

    /// Also capture the full ranked order of this first page; see
    /// [`TextReadResult::take_order`].
    #[must_use]
    pub fn with_order_capture(mut self) -> Self {
        self.order = OrderMode::Capture(None);
        self
    }

    /// Capture with a session-owned, separately admitted memory share.
    #[must_use]
    pub fn with_session_order_capture(
        mut self,
        memory: Arc<dyn super::text_rank_order::TextRankMemoryPort>,
    ) -> Self {
        self.order = OrderMode::Capture(Some(memory));
        self
    }

    /// An owner-page replacement keeps its order reclaimable through response
    /// projection. Only a complete capture is returned to the session.
    pub fn project_with_session_owner_order<T, G>(
        mut self,
        budget: &mut WorkBudget,
        admit_sort: impl FnOnce() -> Result<Option<G>, IndexError>,
        project: impl FnOnce(Self, &mut WorkBudget) -> Result<(T, ObjectRef, u64), IndexError>,
    ) -> Result<(T, Option<TextRankOrder>), IndexError> {
        if let OrderMode::Capture(Some(memory)) = &self.order {
            if !self.can_capture_order() || self.plan.filters.surface == ResultSurface::Path {
                return Err(IndexError::InvalidInput(
                    "native text rank order requires a durable owner page".into(),
                ));
            }
            let scratch = OwnerRankCapture::try_new(Arc::clone(memory), budget)?;
            self.order = OrderMode::Scan;
            if let Some(scratch) = scratch {
                let (result, scratch) =
                    budget.with_discardable_memory(scratch, |work| project(self, work));
                let (value, artifact, matched) = result?;
                let order = if let Some(scratch) = scratch {
                    budget.checkpoint()?;
                    if let Some(_sort_permit) = admit_sort()? {
                        scratch.finish(artifact, matched)
                    } else {
                        None
                    }
                } else {
                    None
                };
                return Ok((value, order));
            }
        }
        project(self, budget).map(|(value, _, _)| (value, None))
    }

    /// Project a path page through the caller's final response boundary.
    /// A first-page session capture remains reclaimable through `project`,
    /// including conversion and mandatory excerpt work. It is only sorted
    /// and returned for session retention after that callback succeeds and
    /// `admit_sort` provides a guard for the optional work.
    pub fn project_with_session_path_order<T, G>(
        mut self,
        budget: &mut WorkBudget,
        admit_sort: impl FnOnce() -> Result<Option<G>, IndexError>,
        project: impl FnOnce(Self, &mut WorkBudget) -> Result<(T, ObjectRef, u64), IndexError>,
    ) -> Result<(T, Option<TextRankOrder>), IndexError> {
        if self.plan.filters.surface != ResultSurface::Path {
            return Err(IndexError::InvalidInput(
                "native path page requires path projection".into(),
            ));
        }
        if let OrderMode::Capture(Some(memory)) = &self.order {
            if !self.can_capture_order() {
                return Err(IndexError::InvalidInput(
                    "native text rank order requires a durable page of its own projection".into(),
                ));
            }
            let scratch = PathCaptureScratch::try_new_retained(
                budget,
                RankOrderCapture::for_path(Some(Arc::clone(memory))),
            )?;
            // The outer slot supplies capture to the evaluator. Do not open a
            // second owner over it inside the lexical reader.
            self.order = OrderMode::Scan;
            if let Some(scratch) = scratch {
                let (result, scratch) =
                    budget.with_discardable_memory(scratch, |work| project(self, work));
                let (value, artifact, matched) = result?;
                let order = if let Some(scratch) = scratch {
                    budget.checkpoint()?;
                    if let Some(_sort_permit) = admit_sort()? {
                        scratch.finish_order(budget, artifact, matched)?
                    } else {
                        None
                    }
                } else {
                    None
                };
                return Ok((value, order));
            }
        }
        project(self, budget).map(|(value, _, _)| (value, None))
    }

    fn can_capture_order(&self) -> bool {
        self.rank_after.is_none()
            && self.path_rank_after.is_none()
            && !self.overlay_read
            && !self.preview
    }

    /// Answer from `order`, captured by an earlier page of the same view,
    /// member and query, instead of ranking again. The caller binds the
    /// order to the view and query; the reader checks the member artifact.
    #[must_use]
    pub fn with_cached_order(mut self, order: Arc<TextRankOrder>) -> Self {
        self.order = OrderMode::Cached(order);
        self
    }

    #[must_use]
    pub fn with_continuation_order_lookup(mut self, lookup: Box<dyn TextRankOrderLookup>) -> Self {
        self.order = OrderMode::Continuation(lookup);
        self
    }

    /// Keep the caller's before-planning reservation until the owned plan dies.
    #[must_use]
    pub fn with_plan_memory(mut self, memory: [Option<MemoryLease>; 3]) -> Self {
        self.plan_memory = memory;
        self
    }

    /// Adopt the caller's atomically captured rows and their preallocation
    /// grant. Snapshot and Arc backing remain owned by the request.
    ///
    /// This makes the request an overlay read even when `documents` is empty:
    /// every hit then carries its authenticated repository, while Path
    /// grouping and previews remain durable-only and are refused.
    #[must_use]
    pub fn with_overlay(
        mut self,
        documents: Vec<TextOverlayReadDocument>,
        memory: Option<MemoryLease>,
    ) -> Self {
        let old_documents = std::mem::replace(&mut self.overlay, documents);
        let old_memory = std::mem::replace(&mut self.overlay_memory, memory);
        drop(old_documents);
        drop(old_memory);
        self.overlay_read = true;
        self
    }

    pub fn result_limit(&self) -> Result<u32, IndexError> {
        match self.plan.options.count {
            None => Ok(self.top_k),
            Some(quanta_index_contract::LqCountBound::Bounded(count)) if count > 0 => {
                Ok(self.top_k.min(count))
            }
            Some(_) => Err(IndexError::InvalidInput(
                "native BM25 requires a bounded positive count".into(),
            )),
        }
    }

    fn require_cached_source_scope(
        &self,
        record: &SourceRecord,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        let repository = self.repository_scope.as_ref();
        let path = self.constraints.repo_relative_path_exact.as_ref();
        let bytes = repository
            .map_or(0, |repo| repo.as_str().len())
            .checked_add(path.map_or(0, |path| path.as_str().len()))
            .ok_or(IndexError::ResourceLimited)?;
        if bytes != 0 {
            budget.charge(WorkUsage {
                bytes: u64::try_from(bytes).map_err(|_width| IndexError::ResourceLimited)?,
                ..WorkUsage::default()
            })?;
        }
        if repository.is_some_and(|expected| record.source_repo_id.as_ref() != Some(expected))
            || path.is_some_and(|expected| record.path != expected.as_str())
        {
            return Err(IndexError::InvalidInput(
                "cached text order source differs from the requested repository or path".into(),
            ));
        }
        if let Some(observation) = &self.protected_observation {
            let row = observation
                .find_included(&record.path, budget)?
                .ok_or(IndexError::SnapshotUnavailable)?;
            if row.byte_len != record.byte_len {
                return Err(IndexError::DigestConflict);
            }
        }
        Ok(())
    }

    /// Copy the canonical constraints only after their retained backing is funded.
    /// Language selection remains unavailable without producer language metadata.
    pub fn new(
        plan: LexicalPlan,
        top_k: u32,
        constraints: &quanta_index_contract::QueryConstraintSetV1,
        reserve: impl Fn(u64, MemoryLifetime) -> Result<Option<MemoryLease>, IndexError>,
    ) -> Result<Self, IndexError> {
        if !constraints.language_any_of.is_empty() {
            return Err(IndexError::InvalidInput(
                "native text language metadata is unavailable".into(),
            ));
        }
        let bytes = constraints
            .repo_relative_path_exact
            .as_ref()
            .map_or(0, |path| path.as_str().len());
        let memory = if bytes == 0 {
            None
        } else {
            reserve(
                u64::try_from(bytes).map_err(|_error| IndexError::ResourceLimited)?,
                MemoryLifetime::Retained,
            )?
        };
        Ok(Self {
            plan,
            top_k,
            rank_after: None,
            path_rank_after: None,
            _path_rank_after_memory: None,
            repository_scope: None,
            protected_observation: None,
            protected_path_scope: None,
            protected_path_order: Default::default(),
            _protected_path_scope_memory: None,
            project_protected_excerpts: false,
            _repository_scope_memory: None,
            constraints: constraints.clone(),
            _constraint_memory: memory,
            plan_memory: [None, None, None],
            preview: false,
            overlay: Vec::new(),
            overlay_memory: None,
            overlay_read: false,
            order: OrderMode::Scan,
        })
    }
}

#[derive(Debug)]
pub struct TextReadHit {
    pub owner: OwnerKey,
    pub source: NativeTextHitSource,
    pub path: String,
    pub score: FiniteScore,
    /// The representative verified match of a CodeSearch-shaped file result:
    /// Source body bytes and lines, or path bytes. `None` for other queries.
    pub code_search: Option<CodeSearchMatch>,
    // The exact child of the SourceRecord authenticated for this returned hit.
    code_search_body: Option<(ObjectRef, u64)>,
    code_search_excerpt: Option<OwnedCodeSearchExcerpt>,
    // The path dies before its exact retained allocation charge.
    path_memory: Option<MemoryLease>,
    // A path projection transfers authenticated source-repository custody.
    path_group_repository: Option<(RepoId, Option<MemoryLease>)>,
    // An overlay read transfers each hit's authenticated repository.
    overlay_repository: Option<OverlayHitRepository>,
}

/// The authenticated repository of one overlay-read hit. `repository=None`
/// is the unscoped repository slot, not an unknown repository.
#[derive(Debug)]
struct OverlayHitRepository {
    repository: Option<RepoId>,
    // The owned repository dies before its retained allocation grant.
    memory: Option<MemoryLease>,
}

impl PartialEq for TextReadHit {
    fn eq(&self, other: &Self) -> bool {
        self.owner == other.owner
            && self.source == other.source
            && self.path == other.path
            && self.score == other.score
            && self.code_search == other.code_search
            && self.code_search_body == other.code_search_body
            && self.code_search_excerpt == other.code_search_excerpt
            && self.path_group_repository.as_ref().map(|(repo, _)| repo)
                == other.path_group_repository.as_ref().map(|(repo, _)| repo)
            && self
                .overlay_repository
                .as_ref()
                .map(|value| &value.repository)
                == other
                    .overlay_repository
                    .as_ref()
                    .map(|value| &value.repository)
    }
}

impl TextReadHit {
    /// Body reference and exact width for a verified durable content match.
    #[must_use]
    pub fn code_search_body(&self) -> Option<(ObjectRef, u64)> {
        self.code_search_body
    }

    /// Move a protected excerpt and its retained allocation grant together.
    #[must_use]
    pub fn take_code_search_excerpt(&mut self) -> Option<OwnedCodeSearchExcerpt> {
        self.code_search_excerpt.take()
    }

    #[must_use]
    pub fn path_group_repository_v1(&self) -> Option<&RepoId> {
        self.path_group_repository.as_ref().map(|(repo, _)| repo)
    }

    /// Move repository identity and its retained allocation grant together.
    #[must_use]
    pub fn take_path_group_repository_v1(&mut self) -> Option<(RepoId, Option<MemoryLease>)> {
        self.path_group_repository.take()
    }

    /// Move an overlay read's authenticated repository and its retained grant.
    ///
    /// `None` means the read did not project repositories; `Some((None, _))`
    /// is the unscoped repository slot.
    #[must_use]
    pub fn take_overlay_repository(&mut self) -> Option<(Option<RepoId>, Option<MemoryLease>)> {
        self.overlay_repository
            .take()
            .map(|value| (value.repository, value.memory))
    }

    /// Move the canonical hit and its path custody to the result mapper.
    #[must_use]
    pub fn into_parts(
        self,
    ) -> (
        OwnerKey,
        NativeTextHitSource,
        String,
        FiniteScore,
        Option<MemoryLease>,
    ) {
        let Self {
            owner,
            source,
            path,
            score,
            code_search: _,
            code_search_body: _,
            code_search_excerpt: _,
            path_memory,
            path_group_repository,
            overlay_repository,
        } = self;
        drop(overlay_repository);
        // A caller using the ordinary hit mapper must still retain the grant
        // that covers the path, even if it does not consume Path grouping.
        let path_memory =
            path_memory.or_else(|| path_group_repository.and_then(|(_, grant)| grant));
        (owner, source, path, score, path_memory)
    }
}

#[derive(Debug)]
pub struct TextReadResult {
    pub artifact: ObjectRef,
    pub matched: u64,
    /// Eligible matches strictly after the anchor, before the bounded page heap.
    pub remaining: u64,
    pub hits: Vec<TextReadHit>,
    previews: Option<OwnedTextPreviews>,
    // The hit container dies before this retained capacity charge.
    hit_memory: Option<MemoryLease>,
    order: Option<TextRankOrder>,
}

impl PartialEq for TextReadResult {
    fn eq(&self, other: &Self) -> bool {
        self.artifact == other.artifact
            && self.matched == other.matched
            && self.remaining == other.remaining
            && self.hits == other.hits
            && self.previews.as_ref().map(|preview| &preview.rows)
                == other.previews.as_ref().map(|preview| &preview.rows)
    }
}

impl TextReadResult {
    /// Transfer the full ranked order a capturing first page produced. `None`
    /// when the page was not capturing or the order exceeded its bound.
    #[must_use]
    pub fn take_order(&mut self) -> Option<TextRankOrder> {
        self.order.take()
    }

    /// Transfer selected-source previews and their output allocation custody.
    #[must_use]
    pub fn take_previews(&mut self) -> Option<(Vec<NativeTextPreview>, Vec<MemoryLease>)> {
        self.previews
            .take()
            .map(|preview| (preview.rows, preview.memory))
    }

    /// Data and custody move together; mapping must retain both until conversion.
    #[must_use]
    pub fn into_parts(self) -> (ObjectRef, u64, Vec<TextReadHit>, Option<MemoryLease>) {
        (self.artifact, self.matched, self.hits, self.hit_memory)
    }
}

#[derive(Debug, Default)]
struct OwnedTextPreviews {
    rows: Vec<NativeTextPreview>,
    memory: Vec<MemoryLease>,
}

#[derive(Default)]
struct PreviewRead {
    hits: Vec<TextReadHit>,
    previews: OwnedTextPreviews,
    hit_memory: Option<MemoryLease>,
}

struct PreviewSourceCache {
    rows: PreparedRows<PreviewSource>,
    _box_memory: Option<MemoryLease>,
}

impl PreviewSourceCache {
    fn new(count: usize, budget: &WorkBudget) -> Result<Box<Self>, IndexError> {
        let bytes = u64::try_from(std::mem::size_of::<Self>())
            .map_err(|_width| IndexError::ResourceLimited)?;
        let box_memory = budget.reserve_memory(bytes, MemoryLifetime::Temporary)?;
        let rows = PreparedRows::with_capacity(count, budget)?;
        Ok(Box::new(Self {
            rows,
            _box_memory: box_memory,
        }))
    }

    fn join<T>(
        count: usize,
        budget: &mut WorkBudget,
        join: impl FnOnce(&mut WorkBudget) -> Result<T, IndexError>,
    ) -> Result<(T, Option<Box<Self>>), IndexError> {
        let sources = budget.try_optional_read(|budget| Self::new(count, budget))?;
        if let Some(sources) = sources {
            let (result, remaining) = budget.with_discardable_memory(sources, join);
            Ok((result?, remaining))
        } else {
            Ok((join(budget)?, None))
        }
    }
}

impl PreviewRead {
    fn new(capacity: usize, budget: &mut WorkBudget) -> Result<Self, IndexError> {
        let lease_capacity = capacity.checked_add(1).ok_or(IndexError::ResourceLimited)?;
        let hit_bytes = capacity
            .checked_mul(std::mem::size_of::<TextReadHit>())
            .ok_or(IndexError::ResourceLimited)?;
        let lease_bytes = lease_capacity
            .checked_mul(std::mem::size_of::<MemoryLease>())
            .ok_or(IndexError::ResourceLimited)?;
        let preview_bytes = capacity
            .checked_mul(std::mem::size_of::<NativeTextPreview>())
            .and_then(|bytes| bytes.checked_add(lease_bytes))
            .ok_or(IndexError::ResourceLimited)?;
        let hit_bytes = u64::try_from(hit_bytes).map_err(|_width| IndexError::ResourceLimited)?;
        let preview_bytes =
            u64::try_from(preview_bytes).map_err(|_width| IndexError::ResourceLimited)?;
        budget.charge(WorkUsage {
            bytes: hit_bytes
                .checked_add(preview_bytes)
                .ok_or(IndexError::ResourceLimited)?,
            ..WorkUsage::default()
        })?;
        let hit_memory = budget.reserve_memory(hit_bytes, MemoryLifetime::Retained)?;
        let preview_memory = budget.reserve_memory(preview_bytes, MemoryLifetime::Retained)?;
        let mut hits = Vec::new();
        let mut rows = Vec::new();
        let mut memory = Vec::new();
        hits.try_reserve_exact(capacity)
            .map_err(|_error| IndexError::ResourceLimited)?;
        rows.try_reserve_exact(capacity)
            .map_err(|_error| IndexError::ResourceLimited)?;
        memory
            .try_reserve_exact(lease_capacity)
            .map_err(|_error| IndexError::ResourceLimited)?;
        if hits.capacity() > capacity
            || rows.capacity() > capacity
            || memory.capacity() > lease_capacity
        {
            return Err(IndexError::ResourceLimited);
        }
        memory.extend(preview_memory);
        Ok(Self {
            hits,
            previews: OwnedTextPreviews { rows, memory },
            hit_memory,
        })
    }
}

/// The service owns ranking policy and a declared scheduler reservation.
/// Clients cannot switch models or request unbounded results through this port.
pub struct NativeTextReader {
    indexes: TextReadIndexes,
    policy: Bm25Policy,
    need: ResourceNeed,
}

/// The `(repository, path)` identity of one present overlay row.
///
/// Both parts come from the selected view: the repository from the owner's
/// own durable record or from its repository witness, never a caller string.
struct OverlayPath<'a> {
    path: Cow<'a, str>,
    repository: Option<RepoId>,
    /// The durable owner's own record language; `None` for a new file, which
    /// never inherits its repository witness's language.
    language: Option<LanguageCode>,
    // Selected durable path and repository are retained for the query stage.
    _memory: Option<MemoryLease>,
}

fn retain_hit_source(
    record: SourceRecordOwner,
    path_projection: bool,
    budget: &WorkBudget,
) -> Result<
    (
        String,
        Option<MemoryLease>,
        Option<(RepoId, Option<MemoryLease>)>,
    ),
    IndexError,
> {
    if !path_projection {
        let (path, path_memory) = record.into_retained_path(budget)?;
        return Ok((path, path_memory, None));
    }
    if record.source_repo_id.is_none() {
        return Err(IndexError::CorruptObject(
            "native path hit lacks authenticated source repository".into(),
        ));
    }
    let (record, memory) = record.into_retained_parts(budget)?;
    let repository = record.source_repo_id.ok_or_else(|| {
        IndexError::BackendViolation("native path hit repository disappeared".into())
    })?;
    Ok((record.path, None, Some((repository, memory))))
}

fn code_search_body(
    matched: Option<CodeSearchMatch>,
    record: &SourceRecord,
) -> Option<(ObjectRef, u64)> {
    matches!(matched, Some(CodeSearchMatch::Content { .. }))
        .then_some((record.bytes, record.byte_len))
}

fn reserve_rows<T>(
    count: usize,
    context: &mut QueryReadContext<'_>,
) -> Result<Option<MemoryLease>, IndexError> {
    let bytes = count
        .checked_mul(std::mem::size_of::<T>())
        .ok_or(IndexError::ResourceLimited)?;
    let bytes = u64::try_from(bytes).map_err(|_overflow| IndexError::ResourceLimited)?;
    if bytes == 0 {
        return Ok(None);
    }
    context.budget.charge(WorkUsage {
        bytes,
        ..WorkUsage::default()
    })?;
    context
        .budget
        .reserve_memory(bytes, MemoryLifetime::Temporary)
}

impl NativeTextReader {
    pub fn new(
        recipe: TextRecipe,
        policy: Bm25Policy,
        need: ResourceNeed,
    ) -> Result<Self, IndexError> {
        policy.validate()?;
        if need.cpu_units == 0
            || need.io_bytes == 0
            || need.memory_bytes == 0
            || need.provider_units != 0
        {
            return Err(IndexError::InvalidInput(
                "native text read reservation is invalid".into(),
            ));
        }
        Ok(Self {
            indexes: TextReadIndexes {
                current: NativeTextIndex::new(recipe),
                previous_tree: None,
            },
            policy,
            need,
        })
    }

    /// Anchors `file.contains` on the pinned Literal sibling of this storage
    /// format; see [`NativeTextIndex::with_literal_sibling`].
    #[must_use]
    pub const fn with_literal_sibling(
        mut self,
        format: quanta_index_core::index::StorageFormatId,
    ) -> Self {
        self.indexes.current = self.indexes.current.with_literal_sibling(format);
        self
    }

    /// Admit the exact prior Tree recipe for retained, ticket-bound reads.
    /// The selected instance and member must still carry that policy.
    #[must_use]
    pub fn with_previous_tree(mut self) -> Self {
        let current = self.indexes.current.recipe();
        if current.retained_source_tree_policy_v20().is_some() {
            self.indexes.previous_tree = Some(NativeTextIndex::new(TextRecipe::previous_tree(
                current.admission_policy,
            )));
        }
        self
    }

    /// Establish one present overlay row's `(repository, path)` identity.
    ///
    /// The rule is documented on [`TextOverlayReadDocument`].
    fn overlay_identity<'a>(
        index: &NativeTextIndex,
        document: &'a TextOverlayReadDocument,
        context: &mut QueryReadContext<'_>,
    ) -> Result<OverlayPath<'a>, IndexError> {
        let durable = context.maps.lookup_object(
            context.ticket.view.source.owners,
            &owner_map_key(document.owner),
            context.budget,
        )?;
        let (anchor, source) = match (durable, document.repository_witness) {
            (Some(source), None) => (document.owner, source),
            (Some(_), Some(_)) => {
                return Err(IndexError::InvalidInput(
                    "durable native text overlay owner keeps its own repository".into(),
                ));
            }
            (None, Some(witness)) if document.path.is_some() => {
                let source = context
                    .maps
                    .lookup_object(
                        context.ticket.view.source.owners,
                        &owner_map_key(witness),
                        context.budget,
                    )?
                    .ok_or_else(|| {
                        IndexError::InvalidInput(
                            "native text overlay repository witness is outside the selected view"
                                .into(),
                        )
                    })?;
                (witness, source)
            }
            (None, _) => {
                return Err(IndexError::InvalidInput(
                    "new native text overlay owner requires a path and repository witness".into(),
                ));
            }
        };
        let record = authenticated_text_source(
            index,
            anchor,
            Some(source),
            true,
            &mut TextReadContext {
                ticket: context.ticket,
                objects: context.objects,
                maps: context.maps,
                budget: &mut *context.budget,
            },
        )?;
        let (record, memory) = record.into_retained_parts(context.budget)?;
        let SourceRecord {
            path: durable_path,
            source_repo_id,
            language,
            ..
        } = record;
        // A witness lends its repository only; its language is another file's.
        let language = language.filter(|_language| anchor == document.owner);
        let path = document
            .path
            .as_deref()
            .map_or_else(|| Cow::Owned(durable_path), Cow::Borrowed);
        Ok(OverlayPath {
            path,
            repository: source_repo_id,
            language,
            _memory: memory,
        })
    }

    fn source_hit(
        index: &NativeTextIndex,
        owner: OwnerKey,
        source: ObjectRef,
        path_projection: bool,
        context: &mut QueryReadContext<'_>,
    ) -> Result<SourceRecordOwner, IndexError> {
        authenticated_text_source(
            index,
            owner,
            Some(source),
            path_projection,
            &mut TextReadContext {
                ticket: context.ticket,
                objects: context.objects,
                maps: context.maps,
                budget: &mut *context.budget,
            },
        )
    }

    /// Resolve a durable overlay-read hit to its path and authenticated
    /// repository under one retained grant.
    fn source_hit_with_repository(
        index: &NativeTextIndex,
        owner: OwnerKey,
        source: ObjectRef,
        context: &mut QueryReadContext<'_>,
    ) -> Result<(String, Option<MemoryLease>, OverlayHitRepository), IndexError> {
        let record = Self::source_hit(index, owner, source, false, context)?;
        let (record, memory) = record.into_retained_parts(context.budget)?;
        let SourceRecord {
            path,
            source_repo_id,
            ..
        } = record;
        Ok((
            path,
            memory,
            OverlayHitRepository {
                repository: source_repo_id,
                memory: None,
            },
        ))
    }

    /// Copy an overlay row's authenticated repository into its ranked hit.
    fn copy_overlay_repository(
        repository: Option<&RepoId>,
        context: &mut QueryReadContext<'_>,
    ) -> Result<OverlayHitRepository, IndexError> {
        let Some(repository) = repository else {
            return Ok(OverlayHitRepository {
                repository: None,
                memory: None,
            });
        };
        let bytes = u64::try_from(repository.as_str().len())
            .map_err(|_error| IndexError::ResourceLimited)?;
        context.budget.charge(WorkUsage {
            bytes,
            ..WorkUsage::default()
        })?;
        let memory = context
            .budget
            .reserve_memory(bytes, MemoryLifetime::Retained)?;
        Ok(OverlayHitRepository {
            repository: Some(repository.clone()),
            memory,
        })
    }

    /// Answer a page from a cached full order: find the cursor by binary
    /// search, then project only this page's rows. Owner pages compare
    /// `(score, owner)` directly; path pages read the representative record
    /// of each probed group, so the search costs `O(log N)` record reads.
    fn query_cached_order(
        index: &NativeTextIndex,
        request: &PlannedTextRead,
        order: &TextRankOrder,
        artifact: ObjectRef,
        context: &mut QueryReadContext<'_>,
    ) -> Result<QueryOutcome<TextReadResult>, IndexError> {
        if order.artifact() != artifact {
            return Err(IndexError::InvalidInput(
                "cached text order differs from the selected member".into(),
            ));
        }
        let path_projection = request.plan.filters.surface == ResultSurface::Path;
        if order.is_path() != path_projection {
            return Err(IndexError::BackendViolation(
                "retained text order has the wrong projection".into(),
            ));
        }
        let entries = order.entries();
        let start = if let Some((_, score, repository, path)) = request.path_rank_after.as_ref() {
            let (mut low, mut high) = (0_usize, entries.len());
            let mut found = None;
            while low < high {
                context.budget.checkpoint()?;
                let middle = low.midpoint(high);
                let entry = entries.get(middle).ok_or(IndexError::ResourceLimited)?;
                let record = authenticated_text_source(
                    index,
                    entry.owner,
                    None,
                    true,
                    &mut TextReadContext {
                        ticket: context.ticket,
                        objects: context.objects,
                        maps: context.maps,
                        budget: &mut *context.budget,
                    },
                )?;
                request.require_cached_source_scope(&record, context.budget)?;
                let probe_repository = record.source_repo_id.as_ref().ok_or_else(|| {
                    IndexError::CorruptObject(
                        "native path hit lacks authenticated source repository".into(),
                    )
                })?;
                match quanta_index_contract::native_protocol::compare_native_text_path_rank_v1(
                    (entry.score, probe_repository, &record.path),
                    (*score, repository, path),
                ) {
                    std::cmp::Ordering::Less => {
                        low = middle.checked_add(1).ok_or(IndexError::ResourceLimited)?;
                    }
                    std::cmp::Ordering::Greater => high = middle,
                    std::cmp::Ordering::Equal => {
                        found = Some(middle);
                        break;
                    }
                }
            }
            found
                .ok_or_else(|| {
                    IndexError::InvalidInput(
                        "native path rank-after anchor is absent from eligible groups".into(),
                    )
                })?
                .checked_add(1)
                .ok_or(IndexError::ResourceLimited)?
        } else if let Some((_, score, owner)) = request.rank_after {
            let rank = |entry: &TextRankEntry| {
                score
                    .get()
                    .total_cmp(&entry.score.get())
                    .then(entry.owner.cmp(&owner))
            };
            entries
                .binary_search_by(rank)
                .map_err(|_absent| {
                    IndexError::InvalidInput(
                        "native BM25 rank-after anchor is absent from eligible matches".into(),
                    )
                })?
                .checked_add(1)
                .ok_or(IndexError::ResourceLimited)?
        } else {
            0
        };
        let rest = entries.get(start..).ok_or(IndexError::ResourceLimited)?;
        let count = rest
            .len()
            .min(usize::try_from(request.top_k).map_err(|_error| IndexError::ResourceLimited)?);
        let hit_bytes = u64::try_from(
            count
                .checked_mul(std::mem::size_of::<TextReadHit>())
                .ok_or(IndexError::ResourceLimited)?,
        )
        .map_err(|_error| IndexError::ResourceLimited)?;
        let hit_memory = if hit_bytes == 0 {
            None
        } else {
            context
                .budget
                .reserve_memory(hit_bytes, MemoryLifetime::Retained)?
        };
        let mut hits = Vec::new();
        hits.try_reserve_exact(count)
            .map_err(|_error| IndexError::ResourceLimited)?;
        for entry in rest.iter().take(count) {
            context.budget.checkpoint()?;
            // One authenticated record read per row, as on a ranked page.
            let (record, source) = super::text::authenticated_text_source_with_ref(
                index,
                entry.owner,
                None,
                path_projection,
                &mut TextReadContext {
                    ticket: context.ticket,
                    objects: context.objects,
                    maps: context.maps,
                    budget: &mut *context.budget,
                },
            )?;
            request.require_cached_source_scope(&record, context.budget)?;
            let code_search_excerpt = if let Some(observation) = &request.protected_observation {
                let body = super::text_filter::read_protected_body(
                    observation,
                    &record,
                    &mut TextReadContext {
                        ticket: context.ticket,
                        objects: context.objects,
                        maps: context.maps,
                        budget: &mut *context.budget,
                    },
                )?;
                if request.project_protected_excerpts {
                    OwnedCodeSearchExcerpt::for_verified_body(
                        entry.code_search,
                        &body.payload,
                        context.budget,
                    )?
                } else {
                    None
                }
            } else {
                None
            };
            let code_search_body = code_search_body(entry.code_search, &record);
            let (path, path_memory, path_group_repository) =
                retain_hit_source(record, path_projection, context.budget)?;
            hits.push(TextReadHit {
                owner: entry.owner,
                source: NativeTextHitSource::Durable(source),
                path,
                score: entry.score,
                code_search: entry.code_search,
                code_search_body,
                code_search_excerpt,
                path_memory,
                path_group_repository,
                overlay_repository: None,
            });
        }
        let result = TextReadResult {
            artifact,
            matched: u64::try_from(entries.len()).map_err(|_error| IndexError::ResourceLimited)?,
            remaining: u64::try_from(rest.len()).map_err(|_error| IndexError::ResourceLimited)?,
            hits,
            previews: None,
            hit_memory,
            order: None,
        };
        context.budget.checkpoint()?;
        QueryOutcome::core_scanned(context.ticket, context.instance, true, result)
    }

    fn project_previews(
        index: &NativeTextIndex,
        selection: &PreviewSelection<'_>,
        path_projection: bool,
        context: &mut TextReadContext<'_>,
    ) -> Result<PreviewRead, IndexError> {
        let hits = selection.ranked();
        let count = hits.len();
        if count == 0 {
            return Ok(PreviewRead::default());
        }
        let mut selected = PreviewRead::new(count, context.budget)?;
        // Finish the same mandatory joins as ordinary Text before spending
        // any remaining Work on preview bodies.
        let ticket = context.ticket;
        let objects = context.objects;
        let maps = context.maps;
        let join =
            |budget: &mut WorkBudget| -> Result<(), IndexError> {
                let mut joined = TextReadContext {
                    ticket,
                    objects,
                    maps,
                    budget,
                };
                for (hit, prepared) in hits.zip(selection.prepared()) {
                    let NativeTextHitSource::Durable(source) = hit.source else {
                        return Err(IndexError::BackendViolation(
                            "native preview selected an overlay source".into(),
                        ));
                    };
                    let score = hit_score(hit.score)?;
                    let record = authenticated_text_source(
                        index,
                        hit.owner,
                        Some(source),
                        path_projection,
                        &mut joined,
                    )?;
                    let locator = PreviewSource::from_record(&record);
                    let code_search_body = code_search_body(hit.code_search, &record);
                    let (path, path_memory, path_group_repository) =
                        retain_hit_source(record, path_projection, joined.budget)?;
                    if let Some(result) = joined.budget.with_discardable_memory_mut(
                        |cache: &mut PreviewSourceCache| cache.rows.push_preallocated(locator),
                    ) {
                        result?;
                    }
                    selected.hits.push(TextReadHit {
                        owner: hit.owner,
                        source: hit.source,
                        path,
                        score,
                        code_search: hit.code_search,
                        code_search_body,
                        code_search_excerpt: None,
                        path_memory,
                        path_group_repository,
                        overlay_repository: None,
                    });
                    selected.previews.rows.push(NativeTextPreview {
                        owner: hit.owner,
                        source,
                        evidence: if prepared.is_path_only() {
                            NativeTextPreviewEvidence::Path
                        } else {
                            NativeTextPreviewEvidence::Unavailable(
                                PreviewUnavailableReason::WorkBudget,
                            )
                        },
                    });
                }
                Ok(())
            };
        if selection.prepared().all(|prepared| prepared.is_path_only()) {
            join(context.budget)?;
            return Ok(selected);
        }
        let ((), sources) = PreviewSourceCache::join(count, context.budget, join)?;
        if let Some(sources) = sources {
            if sources.rows.len() != count {
                return Err(IndexError::BackendViolation(
                    "native preview source cache differs from selected hits".into(),
                ));
            }
            let objects = context.objects;
            for ((prepared, &source), row) in selection
                .prepared()
                .zip(sources.rows.as_slice())
                .zip(&mut selected.previews.rows)
            {
                if prepared.is_path_only() {
                    continue;
                }
                if let Some((evidence, memory)) = context
                    .budget
                    .try_optional_read(|budget| prepared.render(source, objects, budget))?
                {
                    row.evidence = evidence;
                    selected.previews.memory.extend(memory);
                }
            }
        }
        Ok(selected)
    }

    fn copy_overlay_path(
        path: &str,
        context: &mut QueryReadContext<'_>,
    ) -> Result<(String, Option<MemoryLease>), IndexError> {
        if !valid_path(path) {
            return Err(IndexError::InvalidInput(
                "native text overlay path is invalid".into(),
            ));
        }
        let bytes = u64::try_from(path.len()).map_err(|_error| IndexError::ResourceLimited)?;
        context.budget.charge(WorkUsage {
            bytes,
            ..WorkUsage::default()
        })?;
        let memory = context
            .budget
            .reserve_memory(bytes, MemoryLifetime::Retained)?;
        let mut owned = String::new();
        owned
            .try_reserve_exact(path.len())
            .map_err(|_error| IndexError::ResourceLimited)?;
        owned.push_str(path);
        Ok((owned, memory))
    }

    /// Validate all selected path owners while respecting repository/path identity.
    fn validate_overlay_path_claim(
        repository: Option<&RepoId>,
        path: &str,
        overlay_owner: OwnerKey,
        overlay: &[TextOverlayReadDocument],
        context: &mut QueryReadContext<'_>,
    ) -> Result<(), IndexError> {
        let check_owner = |owner| {
            if owner != overlay_owner
                && overlay
                    .binary_search_by_key(&owner, |row| row.owner)
                    .is_err()
            {
                return Err(IndexError::Conflict);
            }
            Ok(())
        };
        let key_bytes = path
            .len()
            .checked_add(5)
            .ok_or(IndexError::ResourceLimited)?;
        let key_bytes_u64 =
            u64::try_from(key_bytes).map_err(|_error| IndexError::ResourceLimited)?;
        context.budget.charge(WorkUsage {
            bytes: key_bytes_u64,
            ..WorkUsage::default()
        })?;
        let _key_memory = context
            .budget
            .reserve_memory(key_bytes_u64, MemoryLifetime::Temporary)?;
        let mut key = Vec::new();
        key.try_reserve_exact(key_bytes)
            .map_err(|_error| IndexError::ResourceLimited)?;
        key.extend_from_slice(b"path\0");
        key.extend_from_slice(path.as_bytes());
        let Some(marker_ref) =
            context
                .maps
                .lookup(context.ticket.view.source.paths, &key, context.budget)?
        else {
            return Ok(());
        };
        let owner = match SourcePathOwners::decode(marker_ref, context.budget)? {
            SourcePathOwners::LegacyOwner(owner) => owner,
            SourcePathOwners::Repositories(root) => {
                return visit_repository_path_sources(
                    root,
                    path,
                    context.ticket.view.source.owners,
                    context.maps,
                    context.objects,
                    context.budget,
                    &mut |owner, _source, record, _budget| {
                        if record.source_repo_id.as_ref() == repository {
                            check_owner(owner)?;
                        }
                        Ok(())
                    },
                );
            }
        };
        let source = context
            .maps
            .lookup_object(
                context.ticket.view.source.owners,
                &owner_map_key(owner),
                context.budget,
            )?
            .ok_or_else(|| {
                IndexError::CorruptObject("native text overlay path marker lacks owner".into())
            })?;
        let stored = context.objects.get(source, context.budget)?;
        let record = SourceRecordOwner::decode_json(
            &stored.payload,
            context.budget,
            MemoryLifetime::Temporary,
        )?;
        if stored.registration.reference != source
            || stored.registration.children.as_slice() != [record.bytes]
            || !valid_path(&record.path)
            || record.path != path
        {
            return Err(IndexError::CorruptObject(
                "native text overlay reverse path differs from selected source".into(),
            ));
        }
        if record.source_repo_id.as_ref() == repository {
            check_owner(owner)
        } else {
            Ok(())
        }
    }
}

impl NativeTextReader {
    /// The text-match reader over this reader's index and reservation.
    #[must_use]
    pub const fn match_reader(&self) -> super::NativeTextMatchReader {
        super::NativeTextMatchReader::new(self.indexes, self.need)
    }
}

impl IndexQueryPort<PlannedTextRead, TextReadResult> for NativeTextReader {
    fn validate_searchable(
        &self,
        owner: OwnerKey,
        source: Option<ObjectRef>,
        context: &mut QueryReadContext<'_>,
    ) -> Result<(), IndexError> {
        let index = self.indexes.for_instance(context.instance)?;
        let member = context.source_member_binding()?;
        index.validate_searchable_owner(
            &member,
            owner,
            source,
            TextReadContext {
                ticket: context.ticket,
                objects: context.objects,
                maps: context.maps,
                budget: &mut *context.budget,
            },
        )?;
        context.budget.checkpoint()
    }

    fn validate_instance(
        &self,
        instance: &quanta_index_core::index::InstanceSpec,
    ) -> Result<(), IndexError> {
        self.indexes.for_instance(instance).map(|_index| ())
    }

    fn reservation(&self, request: &PlannedTextRead) -> Result<ResourceNeed, IndexError> {
        if request.top_k == 0 || request.top_k > MAX_NATIVE_TEXT_TOP_K {
            return Err(IndexError::InvalidInput(
                "native text top_k must be 1..=1024".into(),
            ));
        }
        let path_projection = request.plan.filters.surface == ResultSurface::Path;
        if request.project_protected_excerpts
            && (!path_projection || request.protected_observation.is_none() || request.preview)
        {
            return Err(IndexError::InvalidInput(
                "protected CodeSearch excerpts require a protected path page".into(),
            ));
        }
        if request.overlay_read && request.repository_scope.is_some() {
            return Err(IndexError::InvalidInput(
                "native overlay does not admit an exact repository scope".into(),
            ));
        }
        if request.overlay_read && (path_projection || request.preview) {
            return Err(IndexError::InvalidInput(
                "native overlay reads return repository-bound file hits; Path grouping and \
                 previews are durable-only"
                    .into(),
            ));
        }
        if path_projection && (request.rank_after.is_some() || !request.overlay.is_empty()) {
            return Err(IndexError::InvalidInput(
                "native path projection requires durable path ranking".into(),
            ));
        }
        if request.path_rank_after.is_some()
            && (!path_projection
                || request
                    .path_rank_after
                    .as_ref()
                    .is_some_and(|(_, _, _, path)| !valid_path(path)))
        {
            return Err(IndexError::InvalidInput(
                "native path ranking anchor is invalid".into(),
            ));
        }
        if request.preview
            && (request.rank_after.is_some()
                || request.path_rank_after.is_some()
                || !request.overlay.is_empty())
        {
            return Err(IndexError::InvalidInput(
                "native text preview requires a durable first-page query".into(),
            ));
        }
        match &request.order {
            OrderMode::Scan => {}
            OrderMode::Capture(_) if request.can_capture_order() => {}
            OrderMode::Cached(order)
                if order.is_path() == path_projection
                    && !request.overlay_read
                    && !request.preview => {}
            OrderMode::Continuation(_)
                if !request.overlay_read
                    && !request.preview
                    && (request.rank_after.is_some() || request.path_rank_after.is_some()) => {}
            OrderMode::Capture(_) | OrderMode::Cached(_) | OrderMode::Continuation(_) => {
                return Err(IndexError::InvalidInput(
                    "native text rank order requires a durable page of its own projection".into(),
                ));
            }
        }
        Ok(self.need)
    }

    fn query(
        &self,
        request: &PlannedTextRead,
        context: &mut QueryReadContext<'_>,
    ) -> Result<QueryOutcome<TextReadResult>, IndexError> {
        let index = self.indexes.for_instance(context.instance)?;
        let _need = self.reservation(request)?;
        let bound = BoundTextMember::from_context(context)?;
        let member = bound.member();
        if request
            .rank_after
            .is_some_and(|(artifact, _, _)| artifact != member.artifact)
        {
            return Err(IndexError::InvalidInput(
                "text page cursor artifact differs".into(),
            ));
        }
        if request
            .path_rank_after
            .as_ref()
            .is_some_and(|(artifact, _, _, _)| *artifact != member.artifact)
        {
            return Err(IndexError::InvalidInput(
                "path page artifact differs".into(),
            ));
        }
        if let OrderMode::Cached(order) = &request.order {
            return Self::query_cached_order(&index, request, order, member.artifact, context);
        }
        if let OrderMode::Continuation(lookup) = &request.order
            && let Some(order) = lookup.lookup(context.budget)?
        {
            return Self::query_cached_order(&index, request, &order, member.artifact, context);
        }
        let mut overlay_input_memory = None;
        let mut overlay_path_memory = None;
        let mut overlay_source_memory = None;
        let mut overlay_inputs = Vec::new();
        let mut overlay_paths = Vec::new();
        let mut overlay_sources = Vec::new();
        let overlay_corpus = if request.overlay.is_empty() {
            None
        } else {
            if request.overlay.len() > MAX_TEXT_OVERLAY_DOCUMENTS {
                return Err(IndexError::ResourceLimited);
            }
            let mut previous = None;
            let mut total_bytes = 0usize;
            let mut present = 0usize;
            for document in &request.overlay {
                context.budget.checkpoint()?;
                if previous.is_some_and(|owner| owner >= document.owner) {
                    return Err(IndexError::InvalidInput(
                        "native text overlay owners must be sorted and unique".into(),
                    ));
                }
                previous = Some(document.owner);
                if let Some(path) = document.path.as_deref()
                    && !valid_path(path)
                {
                    return Err(IndexError::InvalidInput(
                        "native text overlay path is invalid".into(),
                    ));
                }
                if document.text.is_none() && document.repository_witness.is_some() {
                    return Err(IndexError::InvalidInput(
                        "native text overlay deletion names no repository witness".into(),
                    ));
                }
                if let Some(body) = document.text.as_deref() {
                    if body.len() > MAX_TEXT_OVERLAY_DOCUMENT_BYTES {
                        return Err(IndexError::ResourceLimited);
                    }
                    total_bytes = total_bytes
                        .checked_add(body.len())
                        .filter(|bytes| *bytes <= MAX_TEXT_OVERLAY_TOTAL_BYTES)
                        .ok_or(IndexError::ResourceLimited)?;
                    present = present.checked_add(1).ok_or(IndexError::ResourceLimited)?;
                }
            }
            overlay_input_memory =
                reserve_rows::<TextOverlayInput<'_>>(request.overlay.len(), context)?;
            overlay_path_memory = reserve_rows::<OverlayPath<'_>>(present, context)?;
            overlay_source_memory = reserve_rows::<TextOverlaySource<'_>>(present, context)?;
            overlay_inputs
                .try_reserve_exact(request.overlay.len())
                .map_err(|_error| IndexError::ResourceLimited)?;
            overlay_paths
                .try_reserve_exact(present)
                .map_err(|_error| IndexError::ResourceLimited)?;
            overlay_sources
                .try_reserve_exact(present)
                .map_err(|_error| IndexError::ResourceLimited)?;
            for document in &request.overlay {
                overlay_inputs.push(TextOverlayInput {
                    owner: document.owner,
                    revision: document.revision,
                    text: document.text.as_deref(),
                });
                if document.text.is_some() {
                    overlay_paths.push(Self::overlay_identity(&index, document, context)?);
                }
            }
            for (document, path) in request
                .overlay
                .iter()
                .filter(|document| document.text.is_some())
                .zip(&overlay_paths)
            {
                let body = document.text.as_deref().ok_or_else(|| {
                    IndexError::BackendViolation("overlay text disappeared".into())
                })?;
                overlay_sources.push(TextOverlaySource {
                    owner: document.owner,
                    revision: document.revision,
                    path: path.path.as_ref(),
                    body,
                    repository: path.repository.as_ref(),
                    language: path.language.as_ref(),
                });
            }
            // Overlay identity is (repository, path): the same relative path in
            // two repositories of one view names two distinct files.
            for (position, (source, identity)) in
                overlay_sources.iter().zip(&overlay_paths).enumerate()
            {
                for (prior, prior_identity) in
                    overlay_sources.iter().zip(&overlay_paths).take(position)
                {
                    let compared = source
                        .path
                        .len()
                        .max(prior.path.len())
                        .checked_add(
                            identity
                                .repository
                                .as_ref()
                                .map_or(0, |repo| repo.as_str().len()),
                        )
                        .ok_or(IndexError::ResourceLimited)?;
                    context.budget.charge(WorkUsage {
                        bytes: u64::try_from(compared)
                            .map_err(|_error| IndexError::ResourceLimited)?,
                        ..WorkUsage::default()
                    })?;
                    if source.path == prior.path && identity.repository == prior_identity.repository
                    {
                        return Err(IndexError::Conflict);
                    }
                }
                Self::validate_overlay_path_claim(
                    identity.repository.as_ref(),
                    source.path,
                    source.owner,
                    &request.overlay,
                    context,
                )?;
            }
            Some(index.prepare_overlay_corpus(
                member,
                &overlay_inputs,
                &mut TextReadContext {
                    ticket: context.ticket,
                    objects: context.objects,
                    maps: context.maps,
                    budget: &mut *context.budget,
                },
            )?)
        };
        let path_capture = match &request.order {
            OrderMode::Capture(memory) if request.plan.filters.surface == ResultSurface::Path => {
                PathCaptureScratch::try_new(
                    context.budget,
                    RankOrderCapture::for_path(memory.clone()),
                )?
            }
            _ => None,
        };
        let (ticket, instance, objects, maps) = (
            context.ticket,
            context.instance,
            context.objects,
            context.maps,
        );
        let rank_and_project = |budget: &mut WorkBudget| -> Result<TextReadResult, IndexError> {
            let context = &mut QueryReadContext {
                ticket,
                instance,
                objects,
                maps,
                budget,
            };
            let mut preview_read = None;
            let mut visit_preview = |selection: &PreviewSelection<'_>,
                                     ctx: &mut TextReadContext<'_>| {
                preview_read = Some(Self::project_previews(
                    &index,
                    selection,
                    request.plan.filters.surface == ResultSurface::Path,
                    ctx,
                )?);
                Ok(())
            };
            let preview_visitor: Option<&mut PreviewVisitor<'_>> = if request.preview {
                Some(&mut visit_preview)
            } else {
                None
            };
            let mut ranked = index.search_content_with_bound_member(
                &bound,
                &request.plan,
                &request.constraints,
                request.repository_scope.as_ref(),
                request
                    .protected_observation
                    .as_deref()
                    .map(|observation| ProtectedContentQuery {
                        observation,
                        excerpts: request.project_protected_excerpts,
                        path_scope: request.protected_path_scope.as_ref(),
                        path_order: request.protected_path_order,
                    }),
                TextContentExecution {
                    top_k: request.top_k,
                    policy: self.policy,
                    rank_after: request.rank_after.map(|(_, score, owner)| (score, owner)),
                },
                request
                    .path_rank_after
                    .as_ref()
                    .map(|(_, score, repo, path)| (*score, repo, path.as_str())),
                matches!(&request.order, OrderMode::Capture(_)),
                match &request.order {
                    OrderMode::Capture(memory) => memory.clone(),
                    OrderMode::Scan | OrderMode::Cached(_) | OrderMode::Continuation(_) => None,
                },
                overlay_corpus
                    .as_ref()
                    .map(|corpus| (corpus, overlay_sources.as_slice())),
                preview_visitor,
                TextReadContext {
                    ticket: context.ticket,
                    objects: context.objects,
                    maps: context.maps,
                    budget: &mut *context.budget,
                },
            )?;
            if ranked.view != context.ticket.view.identity || ranked.artifact != member.artifact {
                return Err(IndexError::BackendViolation(
                    "native text ranking differs from selected member".into(),
                ));
            }
            if let Some(selected) = preview_read {
                if selected.hits.len() != ranked.hits.len()
                    || selected.previews.rows.len() != ranked.hits.len()
                {
                    return Err(IndexError::BackendViolation(
                        "native preview result differs from selected ranking".into(),
                    ));
                }
                let result = TextReadResult {
                    artifact: ranked.artifact,
                    matched: ranked.matched,
                    remaining: ranked.remaining,
                    hits: selected.hits,
                    previews: Some(selected.previews),
                    hit_memory: selected.hit_memory,
                    order: None,
                };
                drop(ranked);
                context.budget.checkpoint()?;
                return Ok(result);
            }
            let hit_bytes = ranked
                .hits
                .len()
                .checked_mul(std::mem::size_of::<TextReadHit>())
                .ok_or(IndexError::ResourceLimited)?;
            let hit_memory = if hit_bytes == 0 {
                None
            } else {
                context.budget.reserve_memory(
                    u64::try_from(hit_bytes).map_err(|_error| IndexError::ResourceLimited)?,
                    MemoryLifetime::Retained,
                )?
            };
            let mut result = TextReadResult {
                artifact: ranked.artifact,
                matched: ranked.matched,
                remaining: ranked.remaining,
                hits: Vec::new(),
                previews: None,
                hit_memory,
                order: ranked.order.take(),
            };
            result
                .hits
                .try_reserve_exact(ranked.hits.len())
                .map_err(|_error| IndexError::ResourceLimited)?;
            let mut excerpts = ranked.excerpts.take();
            if excerpts
                .as_ref()
                .is_some_and(|excerpts| excerpts.rows.len() != ranked.hits.len())
            {
                return Err(IndexError::BackendViolation(
                    "protected CodeSearch excerpts differ from ranked hits".into(),
                ));
            }
            for (position, hit) in ranked.hits.drain(..).enumerate() {
                let score = hit_score(hit.score)?;
                let mut excerpt_body = None;
                let (path, path_memory, path_group_repository, overlay_repository) = match hit
                    .source
                {
                    NativeTextHitSource::Durable(source) if request.overlay_read => {
                        let (path, memory, repository) =
                            Self::source_hit_with_repository(&index, hit.owner, source, context)?;
                        (path, memory, None, Some(repository))
                    }
                    NativeTextHitSource::Durable(source) => {
                        let path_projection = request.plan.filters.surface == ResultSurface::Path;
                        let record =
                            Self::source_hit(&index, hit.owner, source, path_projection, context)?;
                        excerpt_body = code_search_body(hit.code_search, &record);
                        let (path, memory, repository) =
                            retain_hit_source(record, path_projection, context.budget)?;
                        (path, memory, repository, None)
                    }
                    NativeTextHitSource::Overlay { revision } => {
                        let index = overlay_sources
                            .binary_search_by_key(&hit.owner, |row| row.owner)
                            .map_err(|_error| {
                                IndexError::BackendViolation(
                                    "ranked overlay owner lacks captured source".into(),
                                )
                            })?;
                        let source = overlay_sources
                            .get(index)
                            .ok_or(IndexError::ResourceLimited)?;
                        if source.revision != revision {
                            return Err(IndexError::Conflict);
                        }
                        let identity = overlay_paths.get(index).ok_or_else(|| {
                            IndexError::BackendViolation(
                                "ranked overlay owner lacks its repository identity".into(),
                            )
                        })?;
                        let (path, path_memory) = Self::copy_overlay_path(source.path, context)?;
                        let repository =
                            Self::copy_overlay_repository(identity.repository.as_ref(), context)?;
                        (path, path_memory, None, Some(repository))
                    }
                };
                result.hits.push(TextReadHit {
                    owner: hit.owner,
                    source: hit.source,
                    path,
                    score,
                    code_search: hit.code_search,
                    code_search_body: excerpt_body,
                    code_search_excerpt: excerpts.as_mut().and_then(|excerpts| {
                        excerpts.rows.get_mut(position).and_then(Option::take)
                    }),
                    path_memory,
                    path_group_repository,
                    overlay_repository,
                });
            }

            // The drained ranking owns its backing and grant even on mapping failure.
            drop(ranked);
            Ok(result)
        };
        let result = if let Some(scratch) = path_capture {
            // The page owns admission. Keep the optimization reclaimable
            // through Source projection, then spend only the remaining work.
            let (result, scratch) = context
                .budget
                .with_discardable_memory(scratch, rank_and_project);
            let mut result = result?;
            if let Some(scratch) = scratch {
                result.order =
                    scratch.finish_order(context.budget, result.artifact, result.matched)?;
            }
            result
        } else {
            rank_and_project(context.budget)?
        };
        context.budget.checkpoint()?;
        let outcome = QueryOutcome::core_scanned(context.ticket, context.instance, true, result);
        drop(overlay_corpus);
        drop(overlay_sources);
        drop(overlay_paths);
        drop(overlay_inputs);
        drop(overlay_source_memory);
        drop(overlay_path_memory);
        drop(overlay_input_memory);
        outcome
    }
}

fn hit_score(score: f64) -> Result<FiniteScore, IndexError> {
    FiniteScore::new(score).map_err(|_error| {
        IndexError::CorruptObject("native text ranking contains nonfinite score".into())
    })
}

#[cfg(test)]
mod tests {
    use super::{
        NativeTextReader, PlannedTextRead, PreviewSourceCache, TextReadHit, TextReadResult,
    };
    use crate::{native::TextRecipe, planner::LexicalPlanner};
    use quanta_index_contract::{LqExpr, LqFilter, LqLeaf, LqQuery, LqSelect, LqSpan, RepoId};
    use quanta_index_core::index::{
        Digest, FiniteScore, GroupActivation, IndexError, IndexInstanceId, IndexKind,
        IndexQueryPort, InputDomain, InstanceSpec, MemoryLease, MemoryLeaseOwner, MemoryLifetime,
        MemoryScope, MemoryScopePort, ObjectRef, OwnerKey, ProducerId, PublicationGroupId,
        SchemaId, StableOwnerId, StorageFormatId, WorkBudget, WorkLimits, effort::ResourceNeed,
        ports::IndexBuildPort,
    };
    use std::{
        sync::{
            Arc,
            atomic::{AtomicU64, Ordering},
        },
        time::{Duration, Instant},
    };

    struct PreviewMemory {
        used: Arc<AtomicU64>,
        limit: u64,
    }

    struct PreviewRelease(Arc<AtomicU64>);

    impl MemoryLeaseOwner for PreviewRelease {
        fn release(&self, bytes: u64) {
            let _previous = self.0.fetch_sub(bytes, Ordering::SeqCst);
        }
    }

    impl MemoryScopePort for PreviewMemory {
        fn reserve(
            &self,
            bytes: u64,
            _lifetime: MemoryLifetime,
        ) -> Result<MemoryLease, IndexError> {
            let _previous = self
                .used
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |used| {
                    used.checked_add(bytes).filter(|next| *next <= self.limit)
                })
                .map_err(|_used| IndexError::ResourceLimited)?;
            Ok(MemoryLease::new(
                bytes,
                Arc::new(PreviewRelease(Arc::clone(&self.used))),
            ))
        }
    }

    #[test]
    fn preview_source_cache_releases_funded_backing_for_mandatory_join() -> Result<(), IndexError> {
        let cache_bytes = u64::try_from(
            std::mem::size_of::<PreviewSourceCache>()
                .checked_add(std::mem::size_of::<super::PreviewSource>())
                .ok_or(IndexError::ResourceLimited)?,
        )
        .map_err(|_width| IndexError::ResourceLimited)?;
        let mandatory_bytes = 64_u64;
        let limit = cache_bytes.max(mandatory_bytes);
        let used = Arc::new(AtomicU64::new(0));
        let mut budget = WorkBudget::new(
            WorkLimits {
                reads: 1,
                writes: 0,
                bytes: 1,
                mutations: 0,
            },
            Instant::now()
                .checked_add(Duration::from_secs(30))
                .ok_or(IndexError::ResourceLimited)?,
        );
        budget.bind_memory_scope(Some(MemoryScope::new(Arc::new(PreviewMemory {
            used: Arc::clone(&used),
            limit,
        }))));
        let (mandatory, cache) = PreviewSourceCache::join(1, &mut budget, |budget| {
            assert_eq!(used.load(Ordering::SeqCst), cache_bytes);
            budget.reserve_memory(mandatory_bytes, MemoryLifetime::Retained)
        })?;
        assert!(cache.is_none());
        let mandatory = mandatory.ok_or(IndexError::ResourceLimited)?;
        assert_eq!(used.load(Ordering::SeqCst), mandatory_bytes);
        assert_eq!(budget.first_denial(), None);
        drop(mandatory);
        assert_eq!(used.load(Ordering::SeqCst), 0);
        Ok(())
    }

    fn need() -> ResourceNeed {
        ResourceNeed {
            cpu_units: 1,
            io_bytes: 64 * 1024,
            memory_bytes: 4 * 1024 * 1024,
            provider_units: 0,
        }
    }

    fn recipe() -> TextRecipe {
        TextRecipe::new(Digest([31; 32]))
    }

    fn spec(recipe: TextRecipe) -> InstanceSpec {
        InstanceSpec {
            instance: IndexInstanceId([1; 16]),
            kind: IndexKind([2; 16]),
            group: PublicationGroupId([3; 16]),
            activation: GroupActivation::CoreRequired,
            input_domain: InputDomain::SourceLocal,
            schema: SchemaId([4; 16]),
            policy: recipe.output_policy(),
            format: StorageFormatId([5; 16]),
        }
    }

    fn planned(top_k: u32) -> Result<PlannedTextRead, Box<dyn std::error::Error>> {
        let mut query = LqQuery::empty(LqSpan::synthetic(0));
        query.expr = LqExpr::Leaf(LqLeaf::Keyword("one".into()));
        Ok(PlannedTextRead::new(
            LexicalPlanner::plan(&query)?,
            top_k,
            &quanta_index_contract::QueryConstraintSetV1::unconstrained(),
            |_bytes, _lifetime| Ok(None),
        )?)
    }

    fn planned_path() -> Result<PlannedTextRead, Box<dyn std::error::Error>> {
        let mut query = LqQuery::empty(LqSpan::synthetic(0));
        query.expr = LqExpr::Leaf(LqLeaf::Keyword("one".into()));
        query.filters.push(LqFilter::Select {
            dim: LqSelect::Path,
        });
        Ok(PlannedTextRead::new(
            LexicalPlanner::plan(&query)?,
            10,
            &quanta_index_contract::QueryConstraintSetV1::unconstrained(),
            |_bytes, _lifetime| Ok(None),
        )?)
    }

    #[test]
    fn path_rank_anchor_requires_path_projection_and_canonical_path()
    -> Result<(), Box<dyn std::error::Error>> {
        let reader = NativeTextReader::new(
            recipe(),
            super::super::Bm25Policy { k1: 1.2, b: 0.75 },
            need(),
        )?;
        let artifact = ObjectRef(Digest([3; 32]));
        let anchor = || {
            (
                FiniteScore::new(1.0).expect("finite static score"),
                RepoId::new("repo").expect("canonical static repository"),
                "src/lib.rs".to_owned(),
            )
        };
        assert!(
            reader
                .reservation(&planned_path()?.with_path_rank_after_v1(artifact, anchor(), None))
                .is_ok()
        );
        assert!(
            reader
                .reservation(&planned(10)?.with_path_rank_after_v1(artifact, anchor(), None))
                .is_err()
        );
        assert!(
            reader
                .reservation(&planned_path()?.with_path_rank_after_v1(
                    artifact,
                    (
                        FiniteScore::new(1.0)?,
                        RepoId::new("repo")?,
                        "../escape".to_owned(),
                    ),
                    None,
                ))
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn overlay_refuses_exact_repository_scope_before_admission()
    -> Result<(), Box<dyn std::error::Error>> {
        let reader = NativeTextReader::new(
            recipe(),
            super::super::Bm25Policy { k1: 1.2, b: 0.75 },
            need(),
        )?;
        let repository = RepoId::new("corp-a")?;
        let scoped = planned(10)?.with_repository_scope(&repository, |_, _| Ok(None))?;
        assert_eq!(reader.reservation(&scoped)?, need());

        let overlay = planned(10)?.with_overlay(Vec::new(), None);
        assert_eq!(reader.reservation(&overlay)?, need());

        let scoped_overlay = scoped.with_overlay(Vec::new(), None);
        assert!(matches!(
            reader.reservation(&scoped_overlay),
            Err(IndexError::InvalidInput(message))
                if message == "native overlay does not admit an exact repository scope"
        ));
        Ok(())
    }

    #[test]
    fn path_hit_repository_and_path_grant_transfer_together() {
        let used = Arc::new(AtomicU64::new(17));
        let repository = RepoId::new("repo").expect("canonical static repository");
        let owner = OwnerKey {
            producer: ProducerId([1; 16]),
            stable_id: StableOwnerId([2; 16]),
        };
        let hit = |repository: RepoId| TextReadHit {
            owner,
            source: super::NativeTextHitSource::Durable(ObjectRef(Digest([3; 32]))),
            path: "src/lib.rs".to_owned(),
            score: FiniteScore::new(1.0).expect("finite static score"),
            code_search: None,
            code_search_body: None,
            code_search_excerpt: None,
            path_memory: None,
            path_group_repository: Some((
                repository,
                Some(MemoryLease::new(
                    17,
                    Arc::new(PreviewRelease(Arc::clone(&used))),
                )),
            )),
            overlay_repository: None,
        };
        let mut first = hit(repository.clone());
        assert_eq!(first.path_group_repository_v1(), Some(&repository));
        let (moved, grant) = first
            .take_path_group_repository_v1()
            .expect("path repository");
        assert_eq!(moved, repository);
        assert!(first.path_group_repository_v1().is_none());
        assert!(first.into_parts().4.is_none());
        assert_eq!(used.load(Ordering::SeqCst), 17);
        drop(grant);
        assert_eq!(used.load(Ordering::SeqCst), 0);

        used.store(17, Ordering::SeqCst);
        let (_owner, _source, path, _score, path_grant) = hit(repository).into_parts();
        assert_eq!(path, "src/lib.rs");
        assert_eq!(used.load(Ordering::SeqCst), 17);
        drop(path);
        drop(path_grant);
        assert_eq!(used.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn server_registered_ranking_and_reservation_refuse_invalid_policy_or_capacity()
    -> Result<(), Box<dyn std::error::Error>> {
        macro_rules! check {
            ($condition:expr $(,)?) => {{
                if !$condition { return Err(IndexError::BackendViolation(format!("test oracle failed at {}:{}: {}", file!(), line!(), stringify!($condition))).into()); }
            }};
            ($condition:expr, $($message:tt)+) => {{
                if !$condition { return Err(IndexError::BackendViolation(format!($($message)+)).into()); }
            }};
        }
        macro_rules! check_eq {
            ($actual:expr, $expected:expr $(,)?) => {{
                let (left, right) = (&$actual, &$expected);
                if *left != *right { return Err(IndexError::BackendViolation(format!("test oracle failed at {}:{}: actual={left:?}, expected={right:?}", file!(), line!())).into()); }
            }};
            ($actual:expr, $expected:expr, $($message:tt)+) => {{
                let (left, right) = (&$actual, &$expected);
                if *left != *right { return Err(IndexError::BackendViolation(format!("{}; actual={left:?}, expected={right:?}", format!($($message)+))).into()); }
            }};
        }

        let ranking = super::super::Bm25Policy { k1: 1.2, b: 0.75 };
        let reader = NativeTextReader::new(recipe(), ranking, need())?;
        let port: &dyn IndexQueryPort<PlannedTextRead, TextReadResult> = &reader;
        check_eq!(port.reservation(&planned(1)?)?, need());
        check_eq!(port.reservation(&planned(1024)?)?, need());
        check!(port.reservation(&planned(0)?).is_err());
        check!(port.reservation(&planned(1025)?).is_err());
        check!(
            NativeTextReader::new(
                recipe(),
                super::super::Bm25Policy {
                    k1: f64::NAN,
                    b: 0.75
                },
                need(),
            )
            .is_err()
        );
        check!(
            NativeTextReader::new(
                recipe(),
                ranking,
                ResourceNeed {
                    provider_units: 1,
                    ..need()
                },
            )
            .is_err()
        );
        check!(
            NativeTextReader::new(
                recipe(),
                ranking,
                ResourceNeed {
                    memory_bytes: 0,
                    ..need()
                },
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn read_capability_admits_only_its_frozen_text_instance()
    -> Result<(), Box<dyn std::error::Error>> {
        macro_rules! check {
            ($condition:expr $(,)?) => {{
                if !$condition { return Err(IndexError::BackendViolation(format!("test oracle failed at {}:{}: {}", file!(), line!(), stringify!($condition))).into()); }
            }};
            ($condition:expr, $($message:tt)+) => {{
                if !$condition { return Err(IndexError::BackendViolation(format!($($message)+)).into()); }
            }};
        }

        let recipe = recipe();
        let reader = NativeTextReader::new(
            recipe,
            super::super::Bm25Policy { k1: 1.2, b: 0.75 },
            need(),
        )?;
        let port: &dyn IndexQueryPort<PlannedTextRead, TextReadResult> = &reader;
        let valid = spec(recipe);
        // Independently computed SHA-256 of the documented recipe bytes binds
        // the directory inventory, inline contribution, occurrence, Small v2,
        // full-key term dictionary and path postings layouts.
        check!(
            recipe.output_policy()
                == Digest([
                    206, 198, 42, 189, 225, 13, 22, 255, 108, 112, 49, 163, 97, 16, 35, 142, 207,
                    184, 153, 109, 28, 15, 145, 204, 31, 64, 195, 27, 26, 80, 171, 176
                ])
        );
        let prior_without_path_postings = InstanceSpec {
            policy: Digest([
                125, 28, 0, 251, 234, 97, 215, 237, 2, 80, 243, 225, 226, 211, 160, 117, 109, 118,
                37, 204, 15, 8, 18, 58, 3, 51, 82, 181, 106, 183, 21, 151,
            ]),
            ..valid
        };
        check!(matches!(
            port.validate_instance(&prior_without_path_postings),
            Err(IndexError::InvalidInput(_))
        ));
        check!(matches!(
            crate::native::NativeTextIndex::new(recipe)
                .validate_instance(&prior_without_path_postings),
            Err(IndexError::InvalidInput(_))
        ));
        let prior_fixed_row_dictionary = InstanceSpec {
            policy: Digest([
                230, 168, 119, 63, 246, 62, 197, 108, 3, 56, 58, 227, 193, 52, 34, 50, 176, 61,
                213, 195, 212, 46, 184, 103, 196, 104, 112, 148, 181, 98, 108, 155,
            ]),
            ..valid
        };
        check!(matches!(
            port.validate_instance(&prior_fixed_row_dictionary),
            Err(IndexError::InvalidInput(_))
        ));
        let prior_term_map_layout = InstanceSpec {
            policy: Digest([
                11, 34, 232, 218, 194, 139, 191, 146, 78, 100, 117, 64, 140, 141, 169, 115, 202,
                243, 45, 220, 179, 43, 208, 223, 133, 230, 168, 17, 185, 192, 175, 197,
            ]),
            ..valid
        };
        check!(matches!(
            port.validate_instance(&prior_term_map_layout),
            Err(IndexError::InvalidInput(_))
        ));
        check!(recipe.retained_source_tree_policy_v20() == Some(prior_term_map_layout.policy));
        let retained = NativeTextReader::new(
            recipe,
            super::super::Bm25Policy { k1: 1.2, b: 0.75 },
            need(),
        )?
        .with_previous_tree();
        check!(retained.validate_instance(&prior_term_map_layout).is_ok());
        check!(
            retained
                .match_reader()
                .validate_instance(&prior_term_map_layout)
                .is_ok()
        );
        let literal_format = StorageFormatId([19; 16]);
        let configured = retained.with_literal_sibling(literal_format);
        check!(
            configured
                .indexes
                .for_instance(&prior_term_map_layout)?
                .literal_sibling()
                == Some(literal_format)
        );
        check!(matches!(
            crate::native::NativeTextIndex::new(recipe).validate_instance(&prior_term_map_layout),
            Err(IndexError::InvalidInput(_))
        ));
        let prior_small_layout = InstanceSpec {
            policy: Digest([
                136, 124, 165, 228, 60, 19, 159, 52, 121, 219, 144, 171, 182, 45, 138, 119, 129,
                73, 194, 24, 244, 60, 76, 177, 237, 183, 112, 209, 38, 113, 45, 158,
            ]),
            ..valid
        };
        let prior_directory_layout = InstanceSpec {
            policy: Digest([
                106, 9, 87, 172, 113, 228, 220, 33, 99, 101, 112, 241, 85, 191, 130, 177, 167, 55,
                147, 210, 87, 35, 8, 11, 237, 108, 190, 209, 71, 42, 254, 218,
            ]),
            ..valid
        };
        let prior_posting_reference_layout = InstanceSpec {
            policy: Digest([
                20, 198, 213, 49, 209, 48, 78, 164, 215, 224, 199, 81, 144, 50, 36, 228, 164, 219,
                14, 248, 153, 29, 246, 190, 197, 45, 183, 66, 30, 76, 192, 168,
            ]),
            ..valid
        };
        let prior_inventory_layout = InstanceSpec {
            policy: Digest([
                178, 193, 223, 24, 180, 82, 72, 93, 105, 239, 78, 104, 123, 122, 53, 25, 240, 124,
                255, 247, 111, 226, 95, 10, 102, 93, 135, 6, 37, 141, 125, 149,
            ]),
            ..valid
        };
        let prior_block_layout = InstanceSpec {
            policy: Digest([
                238, 241, 88, 98, 162, 10, 241, 27, 249, 231, 23, 55, 71, 223, 46, 21, 88, 151,
                215, 89, 19, 71, 91, 197, 235, 74, 46, 232, 86, 189, 243, 62,
            ]),
            ..valid
        };
        let prior_leaf_layout = InstanceSpec {
            policy: Digest([
                85, 158, 4, 130, 19, 223, 227, 249, 120, 224, 253, 10, 163, 37, 82, 213, 222, 248,
                87, 48, 64, 55, 234, 104, 102, 169, 87, 75, 225, 178, 194, 198,
            ]),
            ..valid
        };
        check!(matches!(
            port.validate_instance(&prior_small_layout),
            Err(IndexError::InvalidInput(_))
        ));
        check!(matches!(
            crate::native::NativeTextIndex::new(recipe).validate_instance(&prior_small_layout),
            Err(IndexError::InvalidInput(_))
        ));
        check!(matches!(
            port.validate_instance(&prior_directory_layout),
            Err(IndexError::InvalidInput(_))
        ));
        check!(matches!(
            crate::native::NativeTextIndex::new(recipe).validate_instance(&prior_directory_layout),
            Err(IndexError::InvalidInput(_))
        ));
        check!(matches!(
            port.validate_instance(&prior_posting_reference_layout),
            Err(IndexError::InvalidInput(_))
        ));
        check!(matches!(
            crate::native::NativeTextIndex::new(recipe)
                .validate_instance(&prior_posting_reference_layout),
            Err(IndexError::InvalidInput(_))
        ));
        check!(matches!(
            port.validate_instance(&prior_inventory_layout),
            Err(IndexError::InvalidInput(_))
        ));
        check!(matches!(
            crate::native::NativeTextIndex::new(recipe).validate_instance(&prior_inventory_layout),
            Err(IndexError::InvalidInput(_))
        ));
        check!(matches!(
            port.validate_instance(&prior_block_layout),
            Err(IndexError::InvalidInput(_))
        ));
        check!(matches!(
            crate::native::NativeTextIndex::new(recipe).validate_instance(&prior_block_layout),
            Err(IndexError::InvalidInput(_))
        ));
        check!(matches!(
            port.validate_instance(&prior_leaf_layout),
            Err(IndexError::InvalidInput(_))
        ));
        check!(matches!(
            crate::native::NativeTextIndex::new(recipe).validate_instance(&prior_leaf_layout),
            Err(IndexError::InvalidInput(_))
        ));
        port.validate_instance(&valid)?;
        check!(
            crate::native::NativeTextIndex::new(recipe)
                .validate_instance(&valid)
                .is_ok()
        );
        check!(
            port.validate_instance(&InstanceSpec {
                policy: Digest([99; 32]),
                ..valid
            })
            .is_err()
        );
        check!(
            port.validate_instance(&InstanceSpec {
                activation: GroupActivation::AsyncCoverage,
                ..valid
            })
            .is_err()
        );
        check!(
            port.validate_instance(&InstanceSpec {
                input_domain: InputDomain::Projection {
                    projection: quanta_index_core::index::ProjectionId([7; 16]),
                    producer: quanta_index_core::index::ProducerId([8; 16]),
                },
                ..valid
            })
            .is_err()
        );
        Ok(())
    }
}
