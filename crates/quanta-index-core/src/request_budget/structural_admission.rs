//! Native Structural keeps work and allocation admission on one request.

use std::alloc::Layout;
use std::mem::size_of;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use quanta_index_contract::{SearchPlaneErrorCodeV2, lex::LexicalErrorCode};

use crate::index::{
    IndexError, MemoryLease, MemoryLeaseOwner, MemoryLifetime, MemoryScope, MemoryScopePort,
};
use crate::{CoreError, REQUEST_CANCELLED_CODE};

use super::{CancelSharedV1, RequestBudgetV1};

/// Structural resource exhaustion uses the existing structural-limit code.
pub const STRUCTURAL_RESOURCE_LIMIT_CODE: SearchPlaneErrorCodeV2 =
    SearchPlaneErrorCodeV2::Lexical(LexicalErrorCode::LimitExceededStructural);

/// Both public Structural ingress paths use the same logical work allowance.
pub const STRUCTURAL_REQUEST_WORK_UNITS_V1: u64 = 4 * 1024 * 1024;

/// The legacy Query IPC has a dispatch slot and cancellation authority, but
/// no Native execution scope. Bound its scratch independently per slot.
pub const STRUCTURAL_DIRECT_SCRATCH_BYTES_V1: u64 = 32 * 1024 * 1024;

struct DirectStructuralMemoryOwner {
    live: AtomicU64,
    ceiling: u64,
    lease_backing_bytes: u64,
}

impl MemoryLeaseOwner for DirectStructuralMemoryOwner {
    fn release(&self, bytes: u64) {
        let charge = bytes.saturating_add(self.lease_backing_bytes);
        let prior = self.live.fetch_sub(charge, Ordering::AcqRel);
        debug_assert!(
            prior >= charge,
            "Structural scratch lease accounting underflow"
        );
    }
}

struct DirectStructuralMemoryScope(Arc<DirectStructuralMemoryOwner>);

impl MemoryScopePort for DirectStructuralMemoryScope {
    fn reserve(&self, bytes: u64, _lifetime: MemoryLifetime) -> Result<MemoryLease, IndexError> {
        let charge = bytes
            .checked_add(self.0.lease_backing_bytes)
            .ok_or(IndexError::ResourceLimited)?;
        let _prior_live = self
            .0
            .live
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |live| {
                live.checked_add(charge)
                    .filter(|next| *next <= self.0.ceiling)
            })
            .map_err(|_prior| IndexError::ResourceLimited)?;
        Ok(MemoryLease::new(bytes, self.0.clone()))
    }
}

fn direct_admission_error(error: IndexError) -> CoreError {
    match error {
        IndexError::ResourceLimited => Refusal {
            stage: "structural:direct-admission",
            reason: "request scratch allowance exhausted",
        }
        .error(),
        IndexError::Cancelled => CoreError::Typed {
            code: REQUEST_CANCELLED_CODE,
            message: "structural: direct admission cancelled".into(),
        },
        IndexError::InvalidInput(message) => CoreError::InvalidContract(message),
        error => CoreError::Storage(format!("Structural direct admission failed: {error}")),
    }
}

/// One admission may spend work for an exact request scope. Its claims are
/// independent of other requests even while both execution owners are live.
#[derive(Debug)]
struct StructuralClaim(Weak<CancelSharedV1>);

impl StructuralClaim {
    fn acquire(request: &RequestBudgetV1) -> Result<Self, IndexError> {
        let root = request.structural_request_root();
        let _prior_claim = root
            .structural_claim
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| {
                IndexError::InvalidInput("Structural request already has a live admission".into())
            })?;
        Ok(Self(Arc::downgrade(root)))
    }
}

impl Drop for StructuralClaim {
    fn drop(&mut self) {
        if let Some(shared) = self.0.upgrade() {
            shared.structural_claim.store(false, Ordering::Release);
        }
    }
}

/// Retains query scratch until the caller either drops all DATA or funds the
/// final response. A copied request cannot prolong the reservation.
#[derive(Debug)]
pub struct StructuralRequestAdmissionV1 {
    request: RequestBudgetV1,
    state: Arc<StructuralAdmissionState>,
}

impl StructuralRequestAdmissionV1 {
    /// Admit a direct Search Plane request without borrowing Native execution
    /// capacity. The IPC dispatch slot bounds concurrent local scratch owners.
    pub fn direct(
        request: &RequestBudgetV1,
        max_work: u64,
        scratch_bytes: u64,
    ) -> Result<Self, CoreError> {
        request.checkpoint("structural:direct-admission")?;
        if max_work == 0 || scratch_bytes == 0 || request.structural_admission.is_some() {
            return Err(CoreError::InvalidContract(
                "Structural direct admission requires one positive, unadmitted request".into(),
            ));
        }
        let owner = Arc::new(DirectStructuralMemoryOwner {
            live: AtomicU64::new(0),
            ceiling: scratch_bytes,
            lease_backing_bytes: u64::try_from(
                MemoryLease::allocation_backing_layout()
                    .map_err(direct_admission_error)?
                    .size(),
            )
            .map_err(|_error| direct_admission_error(IndexError::ResourceLimited))?,
        });
        let memory = MemoryScope::new(Arc::new(DirectStructuralMemoryScope(owner)));
        let backing = memory
            .reserve(
                Self::backing_bytes().map_err(direct_admission_error)?,
                MemoryLifetime::Temporary,
            )
            .map_err(direct_admission_error)?;
        Self::new(request, memory, backing, max_work).map_err(direct_admission_error)
    }

    pub(crate) fn backing_bytes() -> Result<u64, IndexError> {
        let layout = MemoryLease::shared_allocation_backing_layout(Layout::new::<
            StructuralAdmissionState,
        >())?;
        u64::try_from(layout.size()).map_err(|_error| IndexError::ResourceLimited)
    }

    pub(crate) fn new(
        request: &RequestBudgetV1,
        memory: MemoryScope,
        backing: MemoryLease,
        max_work: u64,
    ) -> Result<Self, IndexError> {
        if max_work == 0 || request.structural_admission.is_some() {
            return Err(IndexError::InvalidInput(
                "Structural admission must have one positive work limit".into(),
            ));
        }
        let claim = StructuralClaim::acquire(request)?;
        let state = Arc::new(StructuralAdmissionState {
            memory,
            ledger: Mutex::new(Ledger {
                work_left: max_work,
                loans: Vec::new(),
                refusal: None,
            }),
            _backing: backing,
            _claim: claim,
        });
        let mut request = request.clone();
        request.structural_admission = Some(Arc::downgrade(&state));
        Ok(Self { request, state })
    }

    #[must_use]
    pub const fn request(&self) -> &RequestBudgetV1 {
        &self.request
    }

    /// Move the direct query's scratch backing to its IPC request. The
    /// transport drops the decoded payload before releasing this backing.
    pub fn retain_for_direct_ipc(self) -> Result<(), CoreError> {
        let mut output = self.request.structural_ipc_output()?;
        if output.is_some() {
            return Err(CoreError::InvalidContract(
                "Structural IPC response already has scratch backing".into(),
            ));
        }
        *output = Some(self.state);
        Ok(())
    }
}

#[derive(Debug)]
pub(super) struct StructuralAdmissionState {
    memory: MemoryScope,
    ledger: Mutex<Ledger>,
    _backing: MemoryLease,
    _claim: StructuralClaim,
}

#[derive(Debug)]
struct Ledger {
    work_left: u64,
    // A request-level scratch charge is conservative across stage handoffs.
    // Keeping each grant here prevents a copy or cache from outliving it.
    loans: Vec<MemoryLease>,
    refusal: Option<Refusal>,
}

#[derive(Clone, Copy, Debug)]
struct Refusal {
    stage: &'static str,
    reason: &'static str,
}

impl Refusal {
    fn error(self) -> CoreError {
        CoreError::Typed {
            code: STRUCTURAL_RESOURCE_LIMIT_CODE,
            message: format!("structural: {} at {}", self.reason, self.stage),
        }
    }
}

impl Ledger {
    fn refuse(&mut self, stage: &'static str, reason: &'static str) -> CoreError {
        self.refusal
            .get_or_insert(Refusal { stage, reason })
            .error()
    }
}

impl StructuralAdmissionState {
    fn checked_ledger(&self) -> Result<MutexGuard<'_, Ledger>, CoreError> {
        let ledger = self.ledger.lock().map_err(|_error| {
            CoreError::Storage("Structural request resource ledger poisoned".into())
        })?;
        if let Some(refusal) = ledger.refusal {
            return Err(refusal.error());
        }
        Ok(ledger)
    }

    fn consume_work(&self, units: u64, stage: &'static str) -> Result<(), CoreError> {
        let mut ledger = self.checked_ledger()?;
        ledger.work_left = ledger
            .work_left
            .checked_sub(units)
            .ok_or_else(|| ledger.refuse(stage, "CPU work allowance exhausted"))?;
        Ok(())
    }

    fn reserve_memory(&self, bytes: Option<usize>, stage: &'static str) -> Result<(), CoreError> {
        let mut ledger = self.checked_ledger()?;
        if bytes == Some(0) {
            return Ok(());
        }
        // Fund the retention vector as well as the allocation being admitted.
        let bytes = bytes.and_then(|bytes| bytes.checked_add(4 * size_of::<MemoryLease>()));
        let lease = self.loan_memory(bytes, stage, &mut ledger)?;
        ledger
            .loans
            .try_reserve(1)
            .map_err(|_error| ledger.refuse(stage, "scratch lease backing unavailable"))?;
        ledger.loans.push(lease);
        Ok(())
    }

    fn loan_memory(
        &self,
        bytes: Option<usize>,
        stage: &'static str,
        ledger: &mut Ledger,
    ) -> Result<MemoryLease, CoreError> {
        let bytes = bytes
            .and_then(|bytes| u64::try_from(bytes).ok())
            .ok_or_else(|| ledger.refuse(stage, "scratch size overflow"))?;
        match self.memory.reserve(bytes, MemoryLifetime::Temporary) {
            Ok(lease) => Ok(lease),
            Err(IndexError::ResourceLimited) => {
                Err(ledger.refuse(stage, "interactive scratch allowance exhausted"))
            }
            Err(IndexError::Cancelled) => Err(CoreError::Typed {
                code: REQUEST_CANCELLED_CODE,
                message: format!("structural: scratch reservation cancelled at {stage}"),
            }),
            Err(error) => Err(CoreError::Storage(format!(
                "Structural scratch admission failed: {error}"
            ))),
        }
    }
}

impl RequestBudgetV1 {
    fn structural_ipc_output(
        &self,
    ) -> Result<MutexGuard<'_, Option<Arc<StructuralAdmissionState>>>, CoreError> {
        self.structural_request_root()
            .structural_ipc_output
            .lock()
            .map_err(|_error| CoreError::Storage("Structural IPC response owner poisoned".into()))
    }

    /// The transport preserves its dispatch slot while this response has
    /// decoded or encoded data in flight.
    pub fn owns_structural_ipc_response_v1(&self) -> Result<bool, CoreError> {
        if !self
            .structural_request_root()
            .structural_claim
            .load(Ordering::Acquire)
        {
            return Ok(false);
        }
        Ok(self.structural_ipc_output()?.is_some())
    }

    /// The original direct Structural scope pays for the encoded frame too.
    /// Other response types retain their composition's existing contract.
    pub fn reserve_structural_ipc_frame_v1(
        &self,
        bytes: u64,
    ) -> Result<Option<MemoryLease>, CoreError> {
        if !self
            .structural_request_root()
            .structural_claim
            .load(Ordering::Acquire)
        {
            return Ok(None);
        }
        let Some(state) = self.structural_ipc_output()?.clone() else {
            return Ok(None);
        };
        let stage = "structural:ipc-encode";
        self.interrupted_at(stage).map_or(Ok(()), Err)?;
        let mut ledger = state.checked_ledger()?;
        state
            .loan_memory(usize::try_from(bytes).ok(), stage, &mut ledger)
            .map(Some)
    }

    /// Called after the last use of the decoded response payload. An encoded
    /// frame holds its own lease until its last byte leaves the transport.
    pub fn release_structural_ipc_response_v1(&self) -> Result<(), CoreError> {
        let output = self.structural_ipc_output()?.take();
        drop(output);
        Ok(())
    }

    /// A weak admission marker also detects a stale clone whose owner ended.
    #[must_use]
    pub fn has_structural_admission_v1(&self) -> bool {
        self.structural_admission.is_some()
    }

    pub fn require_structural_admission_v1(&self) -> Result<(), CoreError> {
        self.require_structural_state("structural:admission")
            .map(|_state| ())
    }

    fn require_structural_state(
        &self,
        stage: &'static str,
    ) -> Result<Arc<StructuralAdmissionState>, CoreError> {
        self.structural_state(stage)?.ok_or_else(|| {
            CoreError::InvalidContract(
                "Structural request has no work and scratch admission".into(),
            )
        })
    }

    fn structural_state(
        &self,
        stage: &'static str,
    ) -> Result<Option<Arc<StructuralAdmissionState>>, CoreError> {
        self.structural_admission
            .as_ref()
            .map(|admission| {
                Weak::upgrade(admission).ok_or_else(|| {
                    Refusal {
                        stage,
                        reason: "request admission ended",
                    }
                    .error()
                })
            })
            .transpose()
    }

    pub(super) fn consume_structural_work(
        &self,
        units: u64,
        stage: &'static str,
    ) -> Result<(), CoreError> {
        self.structural_state(stage)?
            .map_or(Ok(()), |state| state.consume_work(units, stage))
    }

    /// Charge additional work at the boundary of an admitted Structural request.
    pub fn charge_structural_work_v1(
        &self,
        units: u64,
        stage: &'static str,
    ) -> Result<(), CoreError> {
        self.interrupted_at(stage).map_or(Ok(()), Err)?;
        self.require_structural_state(stage)?
            .consume_work(units, stage)
    }

    /// Reserve on the existing execution before copying or growing scratch.
    /// None represents overflow when computing the allocation bound.
    pub fn reserve_structural_memory_v1(
        &self,
        bytes: Option<usize>,
        stage: &'static str,
    ) -> Result<(), CoreError> {
        self.interrupted_at(stage).map_or(Ok(()), Err)?;
        self.require_structural_state(stage)?
            .reserve_memory(bytes, stage)
    }

    /// Quote vector growth, including old and new backing during a move, and
    /// the byte lengths of any strings copied into its rows.
    pub fn reserve_structural_rows_v1<T>(
        &self,
        rows: usize,
        copied_bytes: Option<usize>,
        stage: &'static str,
    ) -> Result<(), CoreError> {
        let bytes = copied_bytes.and_then(|copied_bytes| {
            rows.checked_mul(size_of::<T>())?
                .checked_mul(4)?
                .checked_add(copied_bytes)
        });
        self.reserve_structural_memory_v1(bytes, stage)
    }

    /// Borrow short-lived builder scratch from the active execution. The
    /// builder owns its lease until its last temporary allocation is dropped.
    pub fn lend_structural_scratch_v1(
        &self,
        bytes: Option<usize>,
        stage: &'static str,
    ) -> Result<MemoryLease, CoreError> {
        self.interrupted_at(stage).map_or(Ok(()), Err)?;
        let state = self.require_structural_state(stage)?;
        let mut ledger = state.checked_ledger()?;
        state.loan_memory(bytes, stage, &mut ledger)
    }
}

#[cfg(test)]
#[expect(
    clippy::panic_in_result_fn,
    reason = "test assertions compare admission and lease state after fallible setup"
)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use crate::index::{MemoryLeaseOwner, MemoryScopePort, WorkBudget, WorkLimits, WorkUsage};

    use super::*;

    #[derive(Debug, Default)]
    struct TestMemory {
        live: Arc<AtomicU64>,
        limit: u64,
    }

    impl MemoryScopePort for TestMemory {
        fn reserve(
            &self,
            bytes: u64,
            _lifetime: MemoryLifetime,
        ) -> Result<MemoryLease, IndexError> {
            if self
                .live
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
                    used.checked_add(bytes).filter(|next| *next <= self.limit)
                })
                .is_err()
            {
                return Err(IndexError::ResourceLimited);
            }
            Ok(MemoryLease::new(
                bytes,
                Arc::new(TestLease(self.live.clone())),
            ))
        }
    }

    struct TestLease(Arc<AtomicU64>);

    impl MemoryLeaseOwner for TestLease {
        fn release(&self, bytes: u64) {
            let _previous = self.0.fetch_sub(bytes, Ordering::Relaxed);
        }
    }

    fn work(memory: &Arc<TestMemory>) -> WorkBudget {
        let mut work = WorkBudget::with_request(
            WorkLimits {
                reads: 3,
                writes: 0,
                bytes: 0,
                mutations: 0,
            },
            RequestBudgetV1::unbounded(),
        );
        work.bind_memory_scope(Some(MemoryScope::new(memory.clone())));
        work
    }

    #[test]
    fn structural_work_is_shared_and_scratch_releases_after_first_refusal()
    -> Result<(), Box<dyn std::error::Error>> {
        let memory = Arc::new(TestMemory {
            live: Arc::new(AtomicU64::new(0)),
            limit: 8192,
        });
        let work = work(&memory);
        let admission = work.admit_structural_request_v1(2)?;
        let request = admission.request().clone();
        assert!(request.same_request_as(work.request()));
        let before = memory.live.load(Ordering::Relaxed);
        request.reserve_structural_memory_v1(Some(1000), "fixture-scratch")?;
        assert!(memory.live.load(Ordering::Relaxed) > before);
        request.checkpoint("fixture-enter")?;
        request.child().checkpoint("fixture-child")?;
        assert!(matches!(
            request.checkpoint("fixture-cpu-limit"),
            Err(CoreError::Typed { code: STRUCTURAL_RESOURCE_LIMIT_CODE, message })
                if message.contains("fixture-cpu-limit")
        ));
        assert!(matches!(
            request.reserve_structural_memory_v1(Some(100), "fixture-later"),
            Err(CoreError::Typed { code: STRUCTURAL_RESOURCE_LIMIT_CODE, message })
                if message.contains("fixture-cpu-limit")
        ));
        assert_eq!(work.usage(), WorkUsage::default());
        drop(admission);
        assert_eq!(memory.live.load(Ordering::Relaxed), 0);
        assert!(request.checkpoint("fixture-expired").is_err());
        Ok(())
    }

    #[test]
    fn structural_scratch_exhaustion_keeps_the_execution_memory_owner()
    -> Result<(), Box<dyn std::error::Error>> {
        let memory = Arc::new(TestMemory {
            live: Arc::new(AtomicU64::new(0)),
            limit: 8192,
        });
        let work = work(&memory);
        let admission = work.admit_structural_request_v1(20)?;
        let before = memory.live.load(Ordering::Relaxed);
        let builder = admission
            .request()
            .lend_structural_scratch_v1(Some(1024), "fixture-builder")?;
        assert_eq!(
            memory.live.load(Ordering::Relaxed),
            before.saturating_add(1024)
        );
        drop(builder);
        assert_eq!(memory.live.load(Ordering::Relaxed), before);
        assert!(matches!(
            admission.request().reserve_structural_memory_v1(Some(8192), "fixture-memo"),
            Err(CoreError::Typed { code: STRUCTURAL_RESOURCE_LIMIT_CODE, message })
                if message.contains("fixture-memo") && message.contains("scratch allowance")
        ));
        assert_eq!(memory.live.load(Ordering::Relaxed), before);
        drop(admission);
        assert_eq!(memory.live.load(Ordering::Relaxed), 0);
        Ok(())
    }

    #[test]
    fn bare_structural_charges_refuse_and_direct_admission_has_one_owner()
    -> Result<(), Box<dyn std::error::Error>> {
        let bare = RequestBudgetV1::unbounded();
        assert!(matches!(
            bare.reserve_structural_memory_v1(Some(1), "fixture-bare"),
            Err(CoreError::InvalidContract(_))
        ));
        assert!(matches!(
            bare.charge_structural_work_v1(1, "fixture-bare"),
            Err(CoreError::InvalidContract(_))
        ));
        let admission = StructuralRequestAdmissionV1::direct(&bare, 2, 4096)?;
        let request = admission.request().clone();
        assert!(request.same_request_as(&bare));
        assert!(request.has_structural_admission_v1());
        request.checkpoint("fixture-first")?;
        request.child().checkpoint("fixture-second")?;
        assert!(matches!(
            request.checkpoint("fixture-third"),
            Err(CoreError::Typed { code: STRUCTURAL_RESOURCE_LIMIT_CODE, message })
                if message.contains("fixture-third")
        ));
        drop(admission);
        assert!(request.require_structural_admission_v1().is_err());
        Ok(())
    }

    #[test]
    fn two_live_requests_keep_independent_allowances_and_refuse_duplicate_admission()
    -> Result<(), Box<dyn std::error::Error>> {
        let origin = RequestBudgetV1::unbounded();
        let prepared = origin.child();
        let unrelated = RequestBudgetV1::unbounded();
        let first = StructuralRequestAdmissionV1::direct(&origin, 1, 4096)?;
        let second = StructuralRequestAdmissionV1::direct(&unrelated, 1, 4096)?;
        assert!(StructuralRequestAdmissionV1::direct(&origin.clone(), 1, 4096).is_err());
        assert!(StructuralRequestAdmissionV1::direct(&prepared, 1, 4096).is_err());
        first
            .request()
            .charge_structural_work_v1(1, "fixture-first")?;
        assert!(first.request().checkpoint("fixture-first-refusal").is_err());
        second
            .request()
            .charge_structural_work_v1(1, "fixture-second")?;
        drop(first);
        let retry = StructuralRequestAdmissionV1::direct(&prepared, 1, 4096)?;
        assert!(StructuralRequestAdmissionV1::direct(&origin, 1, 4096).is_err());
        retry.request().checkpoint("fixture-retry")?;
        assert!(
            second
                .request()
                .checkpoint("fixture-second-refusal")
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn direct_structural_scratch_refuses_before_allocation()
    -> Result<(), Box<dyn std::error::Error>> {
        let bare = RequestBudgetV1::unbounded();
        let admission = StructuralRequestAdmissionV1::direct(&bare, 16, 1024)?;
        assert!(matches!(
            admission.request().reserve_structural_memory_v1(Some(1024), "fixture-direct-scratch"),
            Err(CoreError::Typed { code: STRUCTURAL_RESOURCE_LIMIT_CODE, message })
                if message.contains("fixture-direct-scratch")
        ));
        Ok(())
    }
}
