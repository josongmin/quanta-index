//! Request-scoped controls for the retained Structural UDS fixture.

use std::{
    num::NonZeroU64,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use quanta_index_core::{
    CoreError,
    index::{IndexError, MemoryLease, MemoryLifetime, WorkBudget},
};

#[derive(Clone, Copy)]
pub enum NativeStructuralDslTestLimit {
    Unchanged,
    WorkUnits(NonZeroU64),
    ScratchHeadroom(NonZeroU64),
}

/// Only the given admitted wire request uses this fixture. It still runs the
/// normal evaluator and reports its first error before wire error mapping.
pub struct NativeStructuralDslTestProbe {
    request_id: NonZeroU64,
    limit: NativeStructuralDslTestLimit,
    first_error: OnceLock<CoreError>,
    diagnostic_refusal: OnceLock<String>,
    encode_scratch_live: OnceLock<bool>,
    cancel_before_finalization: AtomicBool,
    corpus_cache_hits: AtomicUsize,
    corpus_file_decodes: AtomicUsize,
}

impl NativeStructuralDslTestProbe {
    #[must_use]
    pub const fn new(request_id: NonZeroU64, limit: NativeStructuralDslTestLimit) -> Self {
        Self {
            request_id,
            limit,
            first_error: OnceLock::new(),
            diagnostic_refusal: OnceLock::new(),
            encode_scratch_live: OnceLock::new(),
            cancel_before_finalization: AtomicBool::new(false),
            corpus_cache_hits: AtomicUsize::new(0),
            corpus_file_decodes: AtomicUsize::new(0),
        }
    }

    #[must_use]
    pub fn first_error(&self) -> Option<&CoreError> {
        self.first_error.get()
    }

    #[must_use]
    pub fn diagnostic_refusal(&self) -> Option<&str> {
        self.diagnostic_refusal.get().map(String::as_str)
    }

    #[must_use]
    pub fn encode_scratch_live(&self) -> Option<bool> {
        self.encode_scratch_live.get().copied()
    }

    #[must_use]
    pub fn corpus_loads(&self) -> (usize, usize) {
        (
            self.corpus_cache_hits.load(Ordering::Relaxed),
            self.corpus_file_decodes.load(Ordering::Relaxed),
        )
    }

    pub fn cancel_next_before_ticket_finalization(&self) {
        self.cancel_before_finalization
            .store(true, Ordering::Release);
    }

    pub(super) fn before_ticket_finalization(&self, work: &WorkBudget) {
        if self
            .cancel_before_finalization
            .swap(false, Ordering::AcqRel)
        {
            work.request().cancel_handle().cancel();
        }
    }

    pub(super) fn record_corpus_cache_hit(&self) {
        let _previous = self.corpus_cache_hits.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) fn record_corpus_file_decode(&self) {
        let _previous = self.corpus_file_decodes.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) fn record_encode_scratch(&self, live: bool) {
        let _recorded = self.encode_scratch_live.set(live);
    }

    pub(in crate::native_read_session_transport) fn applies_to(&self, work: &WorkBudget) -> bool {
        self.request_id.get() == work.request().response_request_id()
    }

    pub(in crate::native_read_session_transport) fn record_diagnostic_refusal(&self, reason: &str) {
        let _recorded = self.diagnostic_refusal.set(reason.to_owned());
    }

    pub(super) const fn work_units(&self, default: u64) -> u64 {
        match self.limit {
            NativeStructuralDslTestLimit::WorkUnits(limit) => limit.get(),
            NativeStructuralDslTestLimit::Unchanged
            | NativeStructuralDslTestLimit::ScratchHeadroom(_) => default,
        }
    }

    pub(super) fn occupy_scratch(
        &self,
        work: &WorkBudget,
        capacity: u64,
    ) -> Result<Option<MemoryLease>, IndexError> {
        let NativeStructuralDslTestLimit::ScratchHeadroom(headroom) = self.limit else {
            return Ok(None);
        };
        let bytes = capacity
            .checked_sub(headroom.get())
            .filter(|bytes| *bytes != 0)
            .ok_or_else(|| {
                IndexError::InvalidInput("invalid Structural fixture headroom".into())
            })?;
        // Use the live Interactive reservation. The production scratch
        // allocation is what must refuse when it exhausts the remaining bytes.
        let backing = work
            .reserve_memory(bytes, MemoryLifetime::Temporary)?
            .ok_or_else(|| {
                IndexError::BackendViolation("Structural fixture has no execution scope".into())
            })?;
        Ok(Some(backing))
    }

    pub(super) fn record_error(&self, error: &CoreError) {
        let _recorded = self.first_error.set(error.clone());
    }
}
