//! Ticket-bound query adapter for native text matches.
//!
//! A caller may supply a previously captured candidate order or an already
//! admitted session memory share for optional capture. Raw calls use `new`
//! alone and retain the original stateless census and cursor validation.

use std::ops::Deref;
use std::sync::Arc;

use super::text::{BoundTextMember, TextReadContext, TextReadIndexes};
use super::text_match_scan::{NativeTextMatchOrder, ScannedTextMatches, scan_text_matches};
use super::text_rank_order::TextRankMemoryPort;
use quanta_index_contract::{
    RepoId,
    native_protocol::{NativeTextMatchCompletion, NativeTextMatchPage, NativeTextMatchesRequest},
};
use quanta_index_core::index::{
    Digest, IndexError, IndexQueryPort, InstanceSpec, MemoryLease, MemoryLifetime, QueryOutcome,
    QueryReadContext, WorkBudget, effort::ResourceNeed,
};

/// A match request with a caller-owned, optional candidate-order mode.
pub struct PlannedTextMatches {
    request: NativeTextMatchesRequest,
    order: MatchOrderMode,
    protected: Option<ProtectedMatchRepository>,
}

pub(super) struct ProtectedMatchRepository {
    pub(super) repository: RepoId,
    pub(super) observation: Digest,
    _memory: Option<MemoryLease>,
}

enum MatchOrderMode {
    Scan,
    Cached(Arc<NativeTextMatchOrder>),
    Capture(Arc<dyn TextRankMemoryPort>),
}

impl PlannedTextMatches {
    #[must_use]
    pub fn new(request: NativeTextMatchesRequest) -> Self {
        Self {
            request,
            order: MatchOrderMode::Scan,
            protected: None,
        }
    }

    #[must_use]
    pub fn with_cached_order(mut self, order: Arc<NativeTextMatchOrder>) -> Self {
        self.order = MatchOrderMode::Cached(order);
        self
    }

    #[must_use]
    pub fn with_order_capture(mut self, memory: Arc<dyn TextRankMemoryPort>) -> Self {
        self.order = MatchOrderMode::Capture(memory);
        self
    }

    #[must_use]
    pub const fn request(&self) -> &NativeTextMatchesRequest {
        &self.request
    }

    /// Receive the server's authenticated repository and Original observation.
    pub fn with_protected_repository(
        mut self,
        repository: &RepoId,
        observation: Digest,
        budget: &WorkBudget,
    ) -> Result<Self, IndexError> {
        let bytes = u64::try_from(repository.backing_capacity())
            .map_err(|_width| IndexError::ResourceLimited)?;
        let memory = budget.reserve_memory(bytes, MemoryLifetime::Retained)?;
        self.protected = Some(ProtectedMatchRepository {
            repository: repository.clone(),
            observation,
            _memory: memory,
        });
        Ok(self)
    }
}

/// One match page, its row grants and an optional captured candidate order.
pub struct NativeTextMatchResult(ScannedTextMatches, Option<Arc<NativeTextMatchOrder>>);

impl NativeTextMatchResult {
    pub fn take_order(&mut self) -> Option<Arc<NativeTextMatchOrder>> {
        let order = self.0.order.take();
        if let Some(order) = order.as_ref() {
            self.1 = Some(Arc::clone(order));
        }
        order
    }

    /// Commit only a page that passed the caller's final validation and
    /// checkpoint. A failed response leaves the prior session anchor intact.
    pub fn commit_anchor(&mut self) {
        self.0.commit_anchor(self.1.as_deref());
        let _released = self.1.take();
    }
}

impl Deref for NativeTextMatchResult {
    type Target = NativeTextMatchPage;

    fn deref(&self) -> &Self::Target {
        &self.0.page
    }
}

/// Serves [`PlannedTextMatches`] over the selected native text member.
/// Clients cannot choose the recipe or the reservation.
pub struct NativeTextMatchReader {
    indexes: TextReadIndexes,
    need: ResourceNeed,
}

impl NativeTextMatchReader {
    pub(super) const fn new(indexes: TextReadIndexes, need: ResourceNeed) -> Self {
        Self { indexes, need }
    }
}

impl IndexQueryPort<PlannedTextMatches, NativeTextMatchResult> for NativeTextMatchReader {
    fn validate_instance(&self, instance: &InstanceSpec) -> Result<(), IndexError> {
        self.indexes.for_instance(instance).map(|_index| ())
    }

    fn reservation(&self, planned: &PlannedTextMatches) -> Result<ResourceNeed, IndexError> {
        planned
            .request
            .validate()
            .map_err(IndexError::InvalidInput)?;
        if planned.request.protected_scope.is_some() != planned.protected.is_some() {
            return Err(IndexError::SnapshotUnavailable);
        }
        if matches!(planned.order, MatchOrderMode::Capture(_)) && planned.request.after.is_some() {
            return Err(IndexError::InvalidInput(
                "native text match order capture requires a first page".into(),
            ));
        }
        Ok(self.need)
    }

    fn query(
        &self,
        planned: &PlannedTextMatches,
        context: &mut QueryReadContext<'_>,
    ) -> Result<QueryOutcome<NativeTextMatchResult>, IndexError> {
        let index = self.indexes.for_instance(context.instance)?;
        let _need = self.reservation(planned)?;
        let bound = BoundTextMember::from_context(context)?;
        let (cached, capture, cached_order) = match &planned.order {
            MatchOrderMode::Scan => (None, None, None),
            MatchOrderMode::Cached(order) => (Some(order.as_ref()), None, Some(Arc::clone(order))),
            MatchOrderMode::Capture(memory) => (None, Some(memory), None),
        };
        let scanned = scan_text_matches(
            &index,
            &bound,
            &planned.request,
            &mut TextReadContext {
                ticket: context.ticket,
                objects: context.objects,
                maps: context.maps,
                budget: &mut *context.budget,
            },
            cached,
            capture,
            planned.protected.as_ref(),
        )?;
        let exhaustive = scanned.page.completion == NativeTextMatchCompletion::Exhausted;
        QueryOutcome::core_scanned(
            context.ticket,
            context.instance,
            exhaustive,
            NativeTextMatchResult(scanned, cached_order),
        )
    }
}
