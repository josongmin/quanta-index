//! Compile-gated process-test observations at owner execution boundaries.
//!
//! The hook has no wire, environment or product configuration entry point.
//! Only a runtime test explicitly installing a gate can make it wait.

use std::num::NonZeroU64;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use quanta_index_contract::GenerationPin;
use quanta_index_core::{CoreError, RequestBudgetV1};

type LexicalGate = dyn Fn(&GenerationPin) -> Result<(), CoreError> + Send + Sync + 'static;

static LEXICAL_ACTIVE_BEFORE_VIEW: Mutex<Option<Arc<LexicalGate>>> = Mutex::new(None);
static LEXICAL_VIEW_ACQUIRE_ATTEMPTS: AtomicU64 = AtomicU64::new(0);

/// Keep this guard for the test child's lifetime. Dropping it removes the
/// installed callback so another test in the process cannot inherit it.
pub struct LexicalActiveBeforeViewGuard;

impl Drop for LexicalActiveBeforeViewGuard {
    fn drop(&mut self) {
        if let Ok(mut gate) = LEXICAL_ACTIVE_BEFORE_VIEW.lock() {
            *gate = None;
        }
    }
}

pub fn install_lexical_active_before_view(
    gate: impl Fn(&GenerationPin) -> Result<(), CoreError> + Send + Sync + 'static,
) -> Result<LexicalActiveBeforeViewGuard, CoreError> {
    let mut installed = LEXICAL_ACTIVE_BEFORE_VIEW
        .lock()
        .map_err(|error| CoreError::Storage(format!("lexical test gate poisoned: {error}")))?;
    if installed.is_some() {
        return Err(CoreError::InvalidContract(
            "lexical test gate already installed".into(),
        ));
    }
    *installed = Some(Arc::new(gate));
    drop(installed);
    Ok(LexicalActiveBeforeViewGuard)
}

#[cfg(feature = "test-runtime-barriers")]
pub(crate) fn lexical_active_selected_before_view(pin: &GenerationPin) -> Result<(), CoreError> {
    let gate = LEXICAL_ACTIVE_BEFORE_VIEW
        .lock()
        .map_err(|error| CoreError::Storage(format!("lexical test gate poisoned: {error}")))?
        .clone();
    if let Some(gate) = gate {
        gate(pin)?;
    }
    Ok(())
}

#[cfg(feature = "test-runtime-barriers")]
pub(crate) fn record_lexical_view_acquire_attempt() {
    let _previous = LEXICAL_VIEW_ACQUIRE_ATTEMPTS.fetch_add(1, Ordering::SeqCst);
}

pub fn lexical_view_acquire_attempts() -> u64 {
    LEXICAL_VIEW_ACQUIRE_ATTEMPTS.load(Ordering::SeqCst)
}

type StructuralCountGate =
    dyn Fn(&RequestBudgetV1) -> Result<(), CoreError> + Send + Sync + 'static;

static STRUCTURAL_COUNT_GATE: Mutex<Option<(NonZeroU64, Arc<StructuralCountGate>)>> =
    Mutex::new(None);

pub struct StructuralCountGateGuard;

impl Drop for StructuralCountGateGuard {
    fn drop(&mut self) {
        if let Ok(mut installed) = STRUCTURAL_COUNT_GATE.lock() {
            *installed = None;
        }
    }
}

/// Observe counting after the collector has seen a candidate on the given
/// wire request. Other queries, including its retry, run independently.
pub fn install_structural_count_gate(
    request_id: NonZeroU64,
    gate: impl Fn(&RequestBudgetV1) -> Result<(), CoreError> + Send + Sync + 'static,
) -> Result<StructuralCountGateGuard, CoreError> {
    let mut installed = STRUCTURAL_COUNT_GATE
        .lock()
        .map_err(|error| CoreError::Storage(format!("Structural test gate poisoned: {error}")))?;
    if installed.is_some() {
        return Err(CoreError::InvalidContract(
            "Structural test gate already installed".into(),
        ));
    }
    *installed = Some((request_id, Arc::new(gate)));
    drop(installed);
    Ok(StructuralCountGateGuard)
}

pub(crate) fn structural_candidate_counted(budget: &RequestBudgetV1) -> Result<(), CoreError> {
    let gate = STRUCTURAL_COUNT_GATE
        .lock()
        .map_err(|error| CoreError::Storage(format!("Structural test gate poisoned: {error}")))?
        .as_ref()
        .filter(|(request_id, _gate)| request_id.get() == budget.response_request_id())
        .map(|(_request_id, gate)| Arc::clone(gate));
    gate.map_or(Ok(()), |gate| gate(budget))
}

#[cfg(test)]
thread_local! {
    static STRUCTURAL_UNIVERSE_GATE: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

// The first admitted chunk has already entered the pure-NOT universe.
#[cfg(test)]
pub(crate) fn cancel_structural_during_universe<T>(
    request_id: NonZeroU64,
    run: impl FnOnce() -> T,
) -> T {
    struct ClearGate;
    impl Drop for ClearGate {
        fn drop(&mut self) {
            STRUCTURAL_UNIVERSE_GATE.set(None);
        }
    }
    let _clear = ClearGate;
    STRUCTURAL_UNIVERSE_GATE.set(Some(request_id.get()));
    run()
}

#[cfg(test)]
pub(crate) fn structural_universe_candidate_collected(budget: &RequestBudgetV1) {
    if STRUCTURAL_UNIVERSE_GATE.get() == Some(budget.response_request_id()) {
        budget.cancel_handle().cancel();
    }
}
