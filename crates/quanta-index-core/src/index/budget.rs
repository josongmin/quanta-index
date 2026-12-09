use self::scoped_memory::ScopedMemoryBudget;
use super::IndexError;
use crate::BudgetInterruptionV1;
use std::{
    any::Any,
    fmt,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU8, Ordering},
    },
    time::Instant,
};

pub(super) mod scoped_memory;

const DENIAL_NONE: u8 = 0;
const DENIAL_CANCELLED: u8 = 1;
const DENIAL_DEADLINE: u8 = 2;
const DENIAL_READS: u8 = 3;
const DENIAL_WRITES: u8 = 4;
const DENIAL_BYTES: u8 = 5;
const DENIAL_MUTATIONS: u8 = 6;
const DENIAL_MEMORY: u8 = 7;
const MAX_EXTERNAL_REASON_BYTES: usize = 256;

/// The first refusal produced by this local work budget. This is not the
/// terminal cause of an enclosing operation or permission to retry its work.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorkBudgetDenial {
    Cancelled,
    Deadline,
    Reads,
    Writes,
    Bytes,
    Mutations,
    Memory,
    Unknown,
}

fn denial_name(denial: u8) -> &'static str {
    match denial {
        DENIAL_NONE => "none",
        DENIAL_CANCELLED => "cancelled",
        DENIAL_DEADLINE => "deadline",
        DENIAL_READS => "reads",
        DENIAL_WRITES => "writes",
        DENIAL_BYTES => "bytes",
        DENIAL_MUTATIONS => "mutations",
        DENIAL_MEMORY => "memory",
        _ => "unknown",
    }
}

struct DeniedCharge {
    axis: &'static str,
    used: u64,
    attempted: u64,
    limit: u64,
    overflow: bool,
    caller: &'static std::panic::Location<'static>,
}

impl fmt::Debug for DeniedCharge {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DeniedCharge")
            .field("axis", &self.axis)
            .field("used", &self.used)
            .field("attempted", &self.attempted)
            .field("limit", &self.limit)
            .field("overflow", &self.overflow)
            .field("caller", &self.caller)
            .finish()
    }
}

struct DeniedMemory {
    attempted: u64,
    lifetime: super::MemoryLifetime,
    caller: &'static std::panic::Location<'static>,
}

impl fmt::Debug for DeniedMemory {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DeniedMemory")
            .field("attempted", &self.attempted)
            .field("lifetime", &self.lifetime)
            .field("caller", &self.caller)
            .finish()
    }
}

struct ExternalResourceRefusal {
    boundary: &'static str,
    reason: [u8; MAX_EXTERNAL_REASON_BYTES],
    length: usize,
    truncated: bool,
    caller: &'static std::panic::Location<'static>,
}

impl ExternalResourceRefusal {
    fn new(
        boundary: &'static str,
        reason: &str,
        caller: &'static std::panic::Location<'static>,
    ) -> Self {
        let mut length = reason.len().min(MAX_EXTERNAL_REASON_BYTES);
        while !reason.is_char_boundary(length) {
            length = length.saturating_sub(1);
        }
        let mut bounded = [0; MAX_EXTERNAL_REASON_BYTES];
        for (destination, byte) in bounded.iter_mut().zip(reason.as_bytes()).take(length) {
            *destination = *byte;
        }
        Self {
            boundary,
            reason: bounded,
            length,
            truncated: length < reason.len(),
            caller,
        }
    }

    fn reason(&self) -> Result<&str, IndexError> {
        let bytes = self.reason.get(..self.length).ok_or_else(|| {
            IndexError::BackendViolation("external refusal length invariant".into())
        })?;
        std::str::from_utf8(bytes).map_err(|_error| {
            IndexError::BackendViolation("external refusal UTF-8 invariant".into())
        })
    }
}

impl fmt::Debug for ExternalResourceRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ExternalResourceRefusal")
            .field("boundary", &self.boundary)
            .field("reason", &self.reason().map_err(|_error| fmt::Error)?)
            .field("length", &self.length)
            .field("truncated", &self.truncated)
            .field("caller", &self.caller)
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorkLimits {
    pub reads: u64,
    pub writes: u64,
    pub bytes: u64,
    pub mutations: u64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct WorkUsage {
    pub reads: u64,
    pub writes: u64,
    pub bytes: u64,
    pub mutations: u64,
}

/// Query visits at their producing boundaries. This is advisory telemetry;
/// WorkUsage remains the admission authority. A body fetch is counted only
/// after the body object read succeeds, never for a Source record lookup.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct QueryVisitUsage {
    pub posting_calls: u64,
    pub posting_hits: u64,
    pub body_fetches: u64,
    pub overflowed: bool,
}

impl QueryVisitUsage {
    fn increment(value: &mut u64, overflowed: &mut bool) {
        if let Some(next) = value.checked_add(1) {
            *value = next;
        } else {
            *overflowed = true;
        }
    }
}

pub struct WorkBudget {
    limits: WorkLimits,
    usage: WorkUsage,
    request: crate::RequestBudgetV1,
    query_visits: Option<QueryVisitUsage>,
    memory: Option<super::MemoryScope>,
    // During scoped credit, optional allocations use only the original
    // authority's unreserved capacity, never the mandatory child credit.
    optional_memory: Option<super::MemoryScope>,
    // An optional read records a memory refusal locally until its caller
    // decides whether that refusal is a soft miss or a hard failure.
    optional_read: bool,
    // One revocable, privately owned optimization. It never owns work usage.
    discardable_memory: Mutex<Option<Box<dyn Any + Send>>>,
    // This is a bounded diagnostic for the first local refusal, not a claim
    // about the terminal cause of the enclosing operation.
    first_denial: AtomicU8,
    denied_checkpoint: OnceLock<&'static std::panic::Location<'static>>,
    denied_charge: OnceLock<DeniedCharge>,
    denied_memory: OnceLock<DeniedMemory>,
    external_resource_refusal: OnceLock<ExternalResourceRefusal>,
    failed_stage: OnceLock<crate::DiagnosticStageV1>,
}

impl fmt::Debug for WorkBudget {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WorkBudget")
            .field("limits", &self.limits)
            .field("usage", &self.usage)
            .field(
                "first_denial",
                &denial_name(self.first_denial.load(Ordering::Acquire)),
            )
            .field("denied_checkpoint", &self.denied_checkpoint.get())
            .field("denied_charge", &self.denied_charge.get())
            .field("denied_memory", &self.denied_memory.get())
            .field(
                "external_resource_refusal",
                &self.external_resource_refusal.get(),
            )
            .field("failed_stage", &self.failed_stage.get())
            .finish_non_exhaustive()
    }
}

impl WorkBudget {
    #[must_use]
    pub fn new(limits: WorkLimits, deadline: Instant) -> Self {
        Self::with_request(limits, crate::RequestBudgetV1::until(deadline))
    }

    #[must_use]
    pub fn with_request(limits: WorkLimits, request: crate::RequestBudgetV1) -> Self {
        Self {
            limits,
            usage: WorkUsage::default(),
            request,
            query_visits: None,
            memory: None,
            optional_memory: None,
            optional_read: false,
            discardable_memory: Mutex::new(None),
            first_denial: AtomicU8::new(DENIAL_NONE),
            denied_checkpoint: OnceLock::new(),
            denied_charge: OnceLock::new(),
            denied_memory: OnceLock::new(),
            external_resource_refusal: OnceLock::new(),
            failed_stage: OnceLock::new(),
        }
    }

    /// Enable request-local visit telemetry without reserving request memory.
    pub fn enable_query_visits(&mut self) {
        let _visits = self
            .query_visits
            .get_or_insert_with(QueryVisitUsage::default);
    }

    /// Return the observed counters. None means telemetry was disabled.
    #[must_use]
    pub const fn query_visit_usage(&self) -> Option<QueryVisitUsage> {
        self.query_visits
    }

    /// Count a posting cursor advance and whether it returned a hit. A failed
    /// advance still counts as a call; it cannot count as a hit.
    pub fn record_query_posting(&mut self, hit: bool) {
        if let Some(visits) = &mut self.query_visits {
            QueryVisitUsage::increment(&mut visits.posting_calls, &mut visits.overflowed);
            if hit {
                QueryVisitUsage::increment(&mut visits.posting_hits, &mut visits.overflowed);
            }
        }
    }

    /// Count one successfully fetched immutable body object.
    pub fn record_query_body_fetch(&mut self) {
        if let Some(visits) = &mut self.query_visits {
            QueryVisitUsage::increment(&mut visits.body_fetches, &mut visits.overflowed);
        }
    }

    /// Record the first enclosing stage to observe an unsuccessful result.
    /// This diagnostic neither changes admission nor identifies the dominant
    /// elapsed-time contributor. It allocates no backing and reads no clock.
    pub fn record_failed_stage(&self, stage: crate::DiagnosticStageV1) {
        let _recorded = self.failed_stage.set(stage);
    }

    /// Record the first refusal from an external resource authority. This is
    /// diagnostic data only; it never changes this budget's local denial or
    /// authorizes additional work. The message is copied into fixed storage.
    #[track_caller]
    pub fn record_external_resource_refusal(&self, boundary: &'static str, reason: &str) {
        let caller = std::panic::Location::caller();
        let _recorded = self
            .external_resource_refusal
            .get_or_init(|| ExternalResourceRefusal::new(boundary, reason, caller));
    }

    /// Read the bounded first external refusal when it came from this boundary.
    pub fn external_resource_refusal_at(&self, boundary: &str) -> Result<Option<&str>, IndexError> {
        self.external_resource_refusal
            .get()
            .filter(|refusal| refusal.boundary == boundary)
            .map(ExternalResourceRefusal::reason)
            .transpose()
    }

    /// Inspect the original local refusal immediately after a failing budgeted
    /// call. A later clock observation cannot identify that call's cause.
    #[must_use]
    pub fn first_denial(&self) -> Option<WorkBudgetDenial> {
        match self.first_denial.load(Ordering::Acquire) {
            DENIAL_NONE => None,
            DENIAL_CANCELLED => Some(WorkBudgetDenial::Cancelled),
            DENIAL_DEADLINE => Some(WorkBudgetDenial::Deadline),
            DENIAL_READS => Some(WorkBudgetDenial::Reads),
            DENIAL_WRITES => Some(WorkBudgetDenial::Writes),
            DENIAL_BYTES => Some(WorkBudgetDenial::Bytes),
            DENIAL_MUTATIONS => Some(WorkBudgetDenial::Mutations),
            DENIAL_MEMORY => Some(WorkBudgetDenial::Memory),
            _ => Some(WorkBudgetDenial::Unknown),
        }
    }

    fn record_denial(&self, denial: u8) -> bool {
        self.first_denial
            .compare_exchange(DENIAL_NONE, denial, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    #[track_caller]
    fn charge_axis(
        &self,
        denial: u8,
        axis: &'static str,
        used: u64,
        attempted: u64,
        limit: u64,
    ) -> Result<u64, IndexError> {
        let next = used.checked_add(attempted);
        if let Some(next) = next.filter(|next| *next <= limit) {
            return Ok(next);
        }
        if self.record_denial(denial) {
            let _recorded = self.denied_charge.set(DeniedCharge {
                axis,
                used,
                attempted,
                limit,
                overflow: next.is_none(),
                caller: std::panic::Location::caller(),
            });
        }
        Err(IndexError::ResourceLimited)
    }

    #[track_caller]
    pub fn checkpoint(&self) -> Result<(), IndexError> {
        let (denial, error) = match self.request.interruption() {
            None => return Ok(()),
            Some(BudgetInterruptionV1::Cancelled) => (DENIAL_CANCELLED, IndexError::Cancelled),
            Some(BudgetInterruptionV1::DeadlineExceeded { .. }) => {
                (DENIAL_DEADLINE, IndexError::ResourceLimited)
            }
        };
        if self.record_denial(denial) {
            let _recorded = self.denied_checkpoint.set(std::panic::Location::caller());
        }
        Err(error)
    }

    #[track_caller]
    pub fn charge(&mut self, delta: WorkUsage) -> Result<(), IndexError> {
        self.checkpoint()?;
        let next = WorkUsage {
            reads: self.charge_axis(
                DENIAL_READS,
                "reads",
                self.usage.reads,
                delta.reads,
                self.limits.reads,
            )?,
            writes: self.charge_axis(
                DENIAL_WRITES,
                "writes",
                self.usage.writes,
                delta.writes,
                self.limits.writes,
            )?,
            bytes: self.charge_axis(
                DENIAL_BYTES,
                "bytes",
                self.usage.bytes,
                delta.bytes,
                self.limits.bytes,
            )?,
            mutations: self.charge_axis(
                DENIAL_MUTATIONS,
                "mutations",
                self.usage.mutations,
                delta.mutations,
                self.limits.mutations,
            )?,
        };
        self.usage = next;
        Ok(())
    }

    /// Run an optional read after all mandatory work for its result is done.
    /// Accepted work remains charged to the original global limits even when
    /// the read misses. Only a local read, byte or memory refusal is optional;
    /// writes, mutations, cancellation and backend failures remain hard.
    /// The callback must return a failed budgeted read immediately.
    pub fn try_optional_read<T>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<T, IndexError>,
    ) -> Result<Option<T>, IndexError> {
        struct Scope<'a> {
            parent: &'a mut WorkBudget,
            child: WorkBudget,
            hard: bool,
        }
        impl Drop for Scope<'_> {
            fn drop(&mut self) {
                self.parent.usage = self.child.usage;
                self.parent.query_visits = self.child.query_visits;
                if let Some(external) = self.child.external_resource_refusal.take() {
                    let _recorded = self.parent.external_resource_refusal.set(external);
                }
                if !self.hard {
                    return;
                }
                let denial = self.child.first_denial.load(Ordering::Acquire);
                if denial != DENIAL_NONE && self.parent.record_denial(denial) {
                    if let Some(checkpoint) = self.child.denied_checkpoint.take() {
                        let _recorded = self.parent.denied_checkpoint.set(checkpoint);
                    }
                    if let Some(charge) = self.child.denied_charge.take() {
                        let _recorded = self.parent.denied_charge.set(charge);
                    }
                    if let Some(memory) = self.child.denied_memory.take() {
                        if let Some(scope) = &self.child.memory
                            && !self.parent.optional_read
                        {
                            scope.observe_refusal(memory.attempted, memory.lifetime);
                        }
                        let _recorded = self.parent.denied_memory.set(memory);
                    }
                }
                if let Some(stage) = self.child.failed_stage.take() {
                    let _recorded = self.parent.failed_stage.set(stage);
                }
            }
        }
        self.checkpoint()?;
        let mut child = Self::with_request(
            WorkLimits {
                reads: self.limits.reads,
                writes: self.usage.writes,
                bytes: self.limits.bytes,
                mutations: self.usage.mutations,
            },
            self.request.clone(),
        );
        child.usage = self.usage;
        child.query_visits = self.query_visits;
        child.memory = self
            .optional_memory
            .as_ref()
            .or(self.memory.as_ref())
            .cloned();
        child.optional_read = true;
        let mut scope = Scope {
            parent: self,
            child,
            hard: false,
        };
        let result = read(&mut scope.child);
        let checkpoint = if matches!(&result, Ok(_) | Err(IndexError::ResourceLimited)) {
            // The original request owns terminal interruption diagnostics.
            // Check it before a child's earlier optional axis refusal can be
            // propagated as the parent's first denial.
            scope.parent.checkpoint()
        } else {
            Ok(())
        };
        let request_interrupted = checkpoint.is_err();
        let result = checkpoint.and(result);
        let denial = scope.child.first_denial();
        let result = match (result, denial) {
            (Ok(_), Some(WorkBudgetDenial::Cancelled)) => Err(IndexError::Cancelled),
            (Ok(_), Some(WorkBudgetDenial::Deadline)) => Err(IndexError::ResourceLimited),
            (result, _) => result,
        };
        let hard_write = matches!(
            denial,
            Some(WorkBudgetDenial::Writes | WorkBudgetDenial::Mutations)
        );
        let soft = !request_interrupted
            && matches!(&result, Err(IndexError::ResourceLimited))
            && matches!(
                denial,
                Some(WorkBudgetDenial::Reads | WorkBudgetDenial::Bytes | WorkBudgetDenial::Memory)
            )
            && scope.child.external_resource_refusal.get().is_none();
        scope.hard = !soft && (result.is_err() || hard_write);
        if soft {
            Ok(None)
        } else if hard_write && result.is_ok() {
            Err(IndexError::ResourceLimited)
        } else {
            result.map(Some)
        }
    }

    /// Bind the actual current stage without replacing the original work
    /// usage/deadline. None is the explicit standalone allocation contract.
    pub fn bind_memory_scope(&mut self, memory: Option<super::MemoryScope>) {
        self.memory = memory;
    }

    /// Lend the active execution's memory authority to one Structural request.
    pub fn admit_structural_request_v1(
        &self,
        max_work: u64,
    ) -> Result<crate::StructuralRequestAdmissionV1, IndexError> {
        let memory = self.memory.as_ref().ok_or_else(|| {
            IndexError::BackendViolation(
                "Structural request has no interactive memory admission".into(),
            )
        })?;
        let bytes = crate::StructuralRequestAdmissionV1::backing_bytes()?;
        let backing = self
            .reserve_memory(bytes, super::MemoryLifetime::Temporary)?
            .ok_or_else(|| {
                IndexError::BackendViolation("Structural admission lost its memory scope".into())
            })?;
        crate::StructuralRequestAdmissionV1::new(self.request(), memory.clone(), backing, max_work)
    }

    /// Lend one owned, funded optimization to synchronous work. A memory
    /// refusal may discard it before the original allocation is refused.
    /// The owner must keep any borrowed callback data outside this state.
    /// Nesting discards the outer optimization; it cannot be resurrected.
    /// The state is also discarded if `run` unwinds.
    pub fn with_discardable_memory<T: Any + Send, R>(
        &mut self,
        state: Box<T>,
        run: impl FnOnce(&mut Self) -> R,
    ) -> (R, Option<Box<T>>) {
        struct Clear<'a>(&'a mut WorkBudget);
        impl Drop for Clear<'_> {
            fn drop(&mut self) {
                let state = self
                    .0
                    .discardable_memory
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .take();
                drop(state);
            }
        }

        let guard = Clear(self);
        let prior = guard
            .0
            .discardable_memory
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .replace(state);
        drop(prior);
        let result = run(&mut *guard.0);
        let state = guard
            .0
            .discardable_memory
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take();
        let state = state.map(|state| {
            state.downcast::<T>().unwrap_or_else(|_other| {
                unreachable!("discardable memory type changed inside its scope")
            })
        });
        (result, state)
    }

    /// Transfer the currently guarded optimization to its caller. This is
    /// useful when a read callback needs the cache after the guarded read
    /// completes. The caller owns its real leases and may drop them before
    /// subsequent mandatory allocation; the enclosing guard then returns
    /// `None`. A wrong type is the same internal invariant failure as the
    /// guard's final downcast, and its state is dropped outside the mutex.
    pub fn take_discardable_memory<T: Any + Send>(&mut self) -> Option<Box<T>> {
        let state = self
            .discardable_memory
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take();
        state.map(|state| {
            state.downcast::<T>().unwrap_or_else(|_other| {
                unreachable!("discardable memory type changed inside its scope")
            })
        })
    }

    /// Use the current optimization without transferring its ownership.
    /// The callback runs under the slot lock and must not call budget APIs
    /// that reserve, replace, or access discardable memory.
    pub fn with_discardable_memory_mut<T: Any + Send, R>(
        &self,
        access: impl FnOnce(&mut T) -> R,
    ) -> Option<R> {
        let mut slot = self
            .discardable_memory
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        slot.as_deref_mut()?.downcast_mut::<T>().map(access)
    }

    fn discard_optional_memory(&self) -> bool {
        let state = self
            .discardable_memory
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take();
        let discarded = state.is_some();
        drop(state);
        discarded
    }

    /// Reserve before allocation. A retained lease owns data until its last
    /// shared owner; a temporary lease must end before its execution guard.
    #[track_caller]
    pub fn reserve_memory(
        &self,
        bytes: u64,
        lifetime: super::MemoryLifetime,
    ) -> Result<Option<super::MemoryLease>, IndexError> {
        self.checkpoint()?;
        let mut result = self
            .memory
            .as_ref()
            .map(|scope| scope.reserve(bytes, lifetime))
            .transpose();
        if matches!(&result, Err(IndexError::ResourceLimited)) && self.discard_optional_memory() {
            self.checkpoint()?;
            result = self
                .memory
                .as_ref()
                .map(|scope| scope.reserve(bytes, lifetime))
                .transpose();
        }
        let lease = match result {
            Ok(lease) => lease,
            Err(error) => {
                if error == IndexError::ResourceLimited && self.record_denial(DENIAL_MEMORY) {
                    let _recorded = self.denied_memory.set(DeniedMemory {
                        attempted: bytes,
                        lifetime,
                        caller: std::panic::Location::caller(),
                    });
                    if let Some(scope) = &self.memory
                        && !self.optional_read
                    {
                        scope.observe_refusal(bytes, lifetime);
                    }
                }
                return Err(error);
            }
        };
        self.checkpoint()?;
        Ok(lease)
    }

    /// Fund an optional faster implementation before it starts any effects.
    ///
    /// Missing or insufficient live memory selects the original implementation
    /// without recording a terminal memory denial. That implementation must
    /// fund all of its own allocations. Cancellation and hard scope errors
    /// still refuse the original request. An active scoped credit protects
    /// mandatory work; optional work uses the original parent's spare capacity.
    #[track_caller]
    pub fn try_reserve_memory_for_optimization(
        &self,
        bytes: u64,
        lifetime: super::MemoryLifetime,
    ) -> Result<Option<super::MemoryLease>, IndexError> {
        self.try_reserve_optional_memory(bytes, lifetime, true)
    }

    /// Reserve spare capacity for an optimization that has a smaller
    /// mandatory fallback. An optional miss preserves the discardable cache.
    pub fn try_reserve_spare_memory(
        &self,
        bytes: u64,
        lifetime: super::MemoryLifetime,
    ) -> Result<Option<super::MemoryLease>, IndexError> {
        self.try_reserve_optional_memory(bytes, lifetime, false)
    }

    fn try_reserve_optional_memory(
        &self,
        bytes: u64,
        lifetime: super::MemoryLifetime,
        reclaim_discardable: bool,
    ) -> Result<Option<super::MemoryLease>, IndexError> {
        self.checkpoint()?;
        let scope = self.optional_memory.as_ref().or(self.memory.as_ref());
        let mut result = scope
            .map(|scope| scope.reserve(bytes, lifetime))
            .transpose();
        if reclaim_discardable
            && matches!(&result, Err(IndexError::ResourceLimited))
            && self.discard_optional_memory()
        {
            self.checkpoint()?;
            result = scope
                .map(|scope| scope.reserve(bytes, lifetime))
                .transpose();
        }
        let lease = match result {
            Ok(lease) => lease,
            Err(IndexError::ResourceLimited) => None,
            Err(error) => return Err(error),
        };
        self.checkpoint()?;
        Ok(lease)
    }

    /// Temporarily route canonical allocations through a pre-funded child
    /// scope. Optional resource refusal leaves the original budget untouched.
    pub fn try_scoped_memory_credit(
        &mut self,
        limits: super::MemoryCreditLimits,
    ) -> Result<Option<ScopedMemoryBudget<'_>>, IndexError> {
        self.checkpoint()?;
        limits.validate()?;
        let Some(parent) = self.memory.as_ref() else {
            return Ok(None);
        };
        let mut result = parent.try_reserve_credit(limits);
        if matches!(&result, Ok(None) | Err(IndexError::ResourceLimited))
            && self.discard_optional_memory()
        {
            self.checkpoint()?;
            result = parent.try_reserve_credit(limits);
        }
        let credit = match result {
            Ok(Some(credit)) => credit,
            Ok(None) | Err(IndexError::ResourceLimited) => return Ok(None),
            Err(error) => return Err(error),
        };
        self.checkpoint()?;
        let child = credit.scope();
        let previous = self.memory.replace(child);
        let previous_optional = self.optional_memory.take();
        self.optional_memory = previous_optional.clone().or_else(|| previous.clone());
        Ok(Some(ScopedMemoryBudget {
            budget: self,
            previous,
            previous_optional,
            _credit: credit,
        }))
    }

    fn restore_scoped_memory_credit(
        &mut self,
        mandatory: Option<super::MemoryScope>,
        optional: Option<super::MemoryScope>,
    ) {
        self.memory = mandatory;
        self.optional_memory = optional;
    }

    #[must_use]
    pub const fn usage(&self) -> WorkUsage {
        self.usage
    }

    /// Whether a known future charge fits the unspent request work limits.
    /// This preview does not reserve work or replace a charge or checkpoint.
    #[must_use]
    pub const fn can_charge(&self, delta: WorkUsage) -> bool {
        delta.reads <= self.limits.reads.saturating_sub(self.usage.reads)
            && delta.writes <= self.limits.writes.saturating_sub(self.usage.writes)
            && delta.bytes <= self.limits.bytes.saturating_sub(self.usage.bytes)
            && delta.mutations <= self.limits.mutations.saturating_sub(self.usage.mutations)
    }

    /// Record accepted logical work since an observed synchronous boundary.
    ///
    /// Deltas include nested work, not rejected charges or physical I/O. Call
    /// before closing the owning span, while its diagnostic context is scoped.
    /// This does not checkpoint, charge, allocate, or change execution authority.
    pub fn record_diagnostic_usage_delta(
        &self,
        before: WorkUsage,
        span: &crate::DiagnosticSpanGuardV1,
    ) {
        let Some(context) = self.request.diagnostic_context() else {
            return;
        };
        let (Some(reads), Some(writes), Some(bytes), Some(mutations)) = (
            self.usage.reads.checked_sub(before.reads),
            self.usage.writes.checked_sub(before.writes),
            self.usage.bytes.checked_sub(before.bytes),
            self.usage.mutations.checked_sub(before.mutations),
        ) else {
            context.health(crate::DiagnosticHealthCodeV1::CounterOverflow);
            return;
        };
        for (key, value) in [
            (crate::DiagnosticCounterV1::WorkReads, reads),
            (crate::DiagnosticCounterV1::WorkWrites, writes),
            (crate::DiagnosticCounterV1::WorkBytes, bytes),
            (crate::DiagnosticCounterV1::WorkMutations, mutations),
        ] {
            context.counter(span, key, value);
        }
    }

    /// The provider receives the same deadline and cancellation authority as
    /// admission. It must not create a fresh timeout when execution resumes.
    #[must_use]
    pub const fn request(&self) -> &crate::RequestBudgetV1 {
        &self.request
    }

    /// Tighten the original request deadline without resetting work, backing,
    /// cancellation, or diagnostics. A later cap cannot extend an earlier one.
    pub fn cap_deadline(&mut self, deadline: Instant) {
        self.request = self.request.capped_at(deadline);
    }

    fn scoped_request(
        &mut self,
        replacement: Option<crate::RequestBudgetV1>,
    ) -> impl std::ops::DerefMut<Target = Self> + '_ {
        struct Restore<'a> {
            budget: &'a mut WorkBudget,
            original: Option<crate::RequestBudgetV1>,
        }

        impl std::ops::Deref for Restore<'_> {
            type Target = WorkBudget;

            fn deref(&self) -> &Self::Target {
                self.budget
            }
        }

        impl std::ops::DerefMut for Restore<'_> {
            fn deref_mut(&mut self) -> &mut Self::Target {
                self.budget
            }
        }

        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                if let Some(original) = self.original.take() {
                    self.budget.request = original;
                }
            }
        }

        let original = replacement.map(|scoped| std::mem::replace(&mut self.request, scoped));
        Restore {
            budget: self,
            original,
        }
    }

    /// Temporarily parent diagnostic work to an already opened phase span.
    ///
    /// `None` inherits the existing context. The request's deadline,
    /// cancellation, ledgers and provider grant are preserved and the original
    /// request is restored on return or unwind. Off does not clone the request.
    pub fn scoped_diagnostic_context(
        &mut self,
        context: Option<crate::DiagnosticContextV1>,
    ) -> impl std::ops::DerefMut<Target = Self> + '_ {
        let replacement =
            context.map(|context| self.request.clone().with_diagnostic_context(context));
        self.scoped_request(replacement)
    }

    /// Override the diagnostic context for one work scope.
    ///
    /// `Some` replaces it; `None` explicitly masks an inherited context.
    /// An already unobserved request is borrowed directly, without a clone
    /// or diagnostic clock read. The original request is restored on return
    /// or unwind.
    pub fn scoped_diagnostic_override(
        &mut self,
        context: Option<crate::DiagnosticContextV1>,
    ) -> impl std::ops::DerefMut<Target = Self> + '_ {
        let replacement = match context {
            Some(context) => Some(self.request.clone().with_diagnostic_context(context)),
            None => self
                .request
                .diagnostic_context()
                .map(|_| self.request.clone().without_diagnostic_context()),
        };
        self.scoped_request(replacement)
    }

    /// Bind a newly admitted execution stage before asynchronous work starts.
    ///
    /// The request retains its original deadline, cancellation and usage.
    pub fn bind_provider_attempt_custody(
        &mut self,
        custody: &std::sync::Arc<dyn crate::ProviderAttemptCustodyPortV1>,
    ) -> Result<(), IndexError> {
        self.request
            .bind_provider_attempt_custody_v1(custody)
            .map_err(|error| IndexError::BackendViolation(error.to_string()))
    }

    /// A synchronous read stage gets a distinct weak provider authority.
    ///
    /// Old request clones cannot spend a later stage's grant. The original
    /// request is restored on success, error and unwind without resetting usage.
    pub fn with_provider_attempt_custody<T>(
        &mut self,
        custody: &std::sync::Arc<dyn crate::ProviderAttemptCustodyPortV1>,
        execute: impl FnOnce(&mut Self) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        struct Restore<'a> {
            budget: &'a mut WorkBudget,
            original: Option<crate::RequestBudgetV1>,
        }
        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                if let Some(original) = self.original.take() {
                    self.budget.request = original;
                }
            }
        }
        let mut stage_request = self.request.clone();
        stage_request
            .bind_provider_attempt_custody_v1(custody)
            .map_err(|error| IndexError::BackendViolation(error.to_string()))?;
        let original = std::mem::replace(&mut self.request, stage_request);
        let restore = Restore {
            budget: self,
            original: Some(original),
        };
        execute(&mut *restore.budget)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Arc, Mutex,
            atomic::{AtomicU64, Ordering},
        },
        time::Duration,
    };

    use super::*;

    // Preserve single evaluation and borrowed operands while reporting test failures as errors.
    macro_rules! check {
        ($condition:expr $(,)?) => {{
            if !$condition {
                return Err(IndexError::BackendViolation(format!(
                    "assertion failed: {}",
                    stringify!($condition)
                )));
            }
        }};
    }
    macro_rules! check_eq {
        ($left:expr, $right:expr $(,)?) => {{
            match (&$left, &$right) {
                (left, right) => {
                    if left != right {
                        return Err(IndexError::BackendViolation(format!(
                            "assertion failed: {} == {}; left: {left:?}, right: {right:?}",
                            stringify!($left),
                            stringify!($right)
                        )));
                    }
                }
            }
        }};
    }

    mod diagnostic_tests;

    fn limits() -> WorkLimits {
        WorkLimits {
            reads: 3,
            writes: 2,
            bytes: 10,
            mutations: 4,
        }
    }

    #[test]
    fn query_visit_collector_survives_scopes_and_soft_optional_refusal() -> Result<(), IndexError> {
        let mut budget = WorkBudget::with_request(
            limits(),
            crate::RequestBudgetV1::for_duration(Duration::from_secs(30)),
        );
        budget.record_query_body_fetch();
        check_eq!(budget.query_visit_usage(), None);
        budget.enable_query_visits();
        budget.record_query_posting(false);
        {
            let mut scoped = budget.scoped_diagnostic_context(None);
            scoped.record_query_posting(true);
            scoped.record_query_body_fetch();
        }
        check_eq!(
            budget.try_optional_read(|child| {
                child.record_query_body_fetch();
                child.charge(WorkUsage {
                    reads: 4,
                    ..WorkUsage::default()
                })?;
                Ok(())
            })?,
            None
        );
        check_eq!(
            budget.query_visit_usage(),
            Some(QueryVisitUsage {
                posting_calls: 2,
                posting_hits: 1,
                body_fetches: 2,
                overflowed: false,
            })
        );
        check_eq!(budget.usage(), WorkUsage::default());
        Ok(())
    }

    #[test]
    fn external_resource_refusal_records_first_boundary_without_changing_local_budget()
    -> Result<(), IndexError> {
        let mut budget = WorkBudget::new(
            limits(),
            Instant::now()
                .checked_add(Duration::from_secs(30))
                .ok_or(IndexError::ResourceLimited)?,
        );
        check!(budget.external_resource_refusal.get().is_none());
        budget.charge(WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        })?;
        let accepted = budget.usage();
        let before_call = line!();
        budget.record_external_resource_refusal("file_capacity", "unique-file limit");
        let after_call = line!();
        budget.record_external_resource_refusal("other", "later refusal");
        check_eq!(
            budget.external_resource_refusal_at("file_capacity")?,
            Some("unique-file limit")
        );
        check_eq!(budget.external_resource_refusal_at("other")?, None);
        let first = budget.external_resource_refusal.get().ok_or_else(|| {
            IndexError::BackendViolation("external refusal diagnostic absent".into())
        })?;
        check_eq!(first.boundary, "file_capacity");
        check_eq!(first.reason()?, "unique-file limit");
        check!(!first.truncated);
        check_eq!(first.caller.file(), file!());
        check!(first.caller.line() > before_call && first.caller.line() < after_call);
        check_eq!(budget.usage(), accepted);
        check_eq!(budget.first_denial(), None);
        check!(format!("{budget:?}").contains("external_resource_refusal"));

        check!(matches!(
            budget.charge(WorkUsage {
                reads: 3,
                ..WorkUsage::default()
            }),
            Err(IndexError::ResourceLimited)
        ));
        check_eq!(budget.first_denial(), Some(WorkBudgetDenial::Reads));
        check_eq!(budget.usage(), accepted);
        check_eq!(
            budget
                .external_resource_refusal
                .get()
                .map(ExternalResourceRefusal::reason)
                .transpose()?,
            Some("unique-file limit")
        );
        Ok(())
    }

    #[test]
    fn external_resource_reason_truncates_at_utf8_boundary() -> Result<(), IndexError> {
        let budget = WorkBudget::new(
            limits(),
            Instant::now()
                .checked_add(Duration::from_secs(30))
                .ok_or(IndexError::ResourceLimited)?,
        );
        let prefix = "a".repeat(255);
        let reason = format!("{prefix}🦀suffix");
        budget.record_external_resource_refusal("file_capacity", &reason);
        let first = budget.external_resource_refusal.get().ok_or_else(|| {
            IndexError::BackendViolation("external refusal diagnostic absent".into())
        })?;
        check_eq!(first.reason()?, prefix.as_str());
        check_eq!(first.length, 255);
        check!(first.truncated);
        check_eq!(budget.first_denial(), None);
        check_eq!(budget.usage(), WorkUsage::default());
        Ok(())
    }

    #[test]
    fn first_denial_records_exact_axis_and_preserves_composite_usage() -> Result<(), IndexError> {
        let accepted = WorkUsage {
            reads: 1,
            writes: 1,
            bytes: 4,
            mutations: 1,
        };
        let cases = [
            (
                WorkUsage {
                    reads: 3,
                    ..WorkUsage::default()
                },
                DENIAL_READS,
                "reads",
                1,
                3,
                3,
            ),
            (
                WorkUsage {
                    reads: 1,
                    writes: 2,
                    ..WorkUsage::default()
                },
                DENIAL_WRITES,
                "writes",
                1,
                2,
                2,
            ),
            (
                WorkUsage {
                    reads: 1,
                    writes: 1,
                    bytes: 7,
                    ..WorkUsage::default()
                },
                DENIAL_BYTES,
                "bytes",
                4,
                7,
                10,
            ),
            (
                WorkUsage {
                    reads: 1,
                    writes: 1,
                    bytes: 1,
                    mutations: 4,
                },
                DENIAL_MUTATIONS,
                "mutations",
                1,
                4,
                4,
            ),
        ];
        for (delta, code, axis, used, attempted, limit) in cases {
            let mut budget = WorkBudget::new(
                limits(),
                Instant::now()
                    .checked_add(Duration::from_secs(30))
                    .ok_or(IndexError::ResourceLimited)?,
            );
            budget.charge(accepted)?;
            let denied_line = line!() + 1;
            let refusal = budget.charge(delta);
            check_eq!(refusal, Err(IndexError::ResourceLimited));
            check_eq!(budget.usage(), accepted);
            check_eq!(budget.first_denial.load(Ordering::Acquire), code);
            let denied = budget.denied_charge.get().ok_or_else(|| {
                IndexError::BackendViolation("missing first denied charge".into())
            })?;
            check_eq!(denied.axis, axis);
            check_eq!(denied.used, used);
            check_eq!(denied.attempted, attempted);
            check_eq!(denied.limit, limit);
            check!(!denied.overflow);
            check_eq!(denied.caller.file(), file!());
            check_eq!(denied.caller.line(), denied_line);
            let debug = format!("{budget:?}");
            check!(debug.contains(&format!("first_denial: \"{axis}\"")));
            check!(!debug.contains(", request:"));
            check!(!debug.contains(", memory:"));
            check!(debug.contains("denied_memory: None"));
            check!(budget.denied_memory.get().is_none());
        }
        Ok(())
    }

    #[test]
    fn first_denial_records_arithmetic_overflow_without_changing_usage() -> Result<(), IndexError> {
        let mut budget = WorkBudget::new(
            WorkLimits {
                reads: u64::MAX,
                ..limits()
            },
            Instant::now()
                .checked_add(Duration::from_secs(30))
                .ok_or(IndexError::ResourceLimited)?,
        );
        budget.charge(WorkUsage {
            reads: u64::MAX,
            ..WorkUsage::default()
        })?;
        check_eq!(
            budget.charge(WorkUsage {
                reads: 1,
                ..WorkUsage::default()
            }),
            Err(IndexError::ResourceLimited)
        );
        check_eq!(budget.usage().reads, u64::MAX);
        check_eq!(budget.first_denial.load(Ordering::Acquire), DENIAL_READS);
        let denied = budget
            .denied_charge
            .get()
            .ok_or_else(|| IndexError::BackendViolation("missing overflow diagnostic".into()))?;
        check_eq!(denied.used, u64::MAX);
        check_eq!(denied.attempted, 1);
        check_eq!(denied.limit, u64::MAX);
        check!(denied.overflow);
        Ok(())
    }

    #[test]
    fn first_denial_is_monotonic_across_later_refusals() -> Result<(), IndexError> {
        let request = crate::RequestBudgetV1::for_duration(Duration::from_secs(30));
        let mut budget = WorkBudget::with_request(limits(), request.clone());
        check_eq!(budget.first_denial(), None);
        check_eq!(
            budget.charge(WorkUsage {
                bytes: 11,
                ..WorkUsage::default()
            }),
            Err(IndexError::ResourceLimited)
        );
        let original_debug = format!("{budget:?}");
        check_eq!(
            budget.charge(WorkUsage {
                reads: 4,
                ..WorkUsage::default()
            }),
            Err(IndexError::ResourceLimited)
        );
        request.cancel_handle().cancel();
        check_eq!(budget.checkpoint(), Err(IndexError::Cancelled));
        check_eq!(budget.first_denial.load(Ordering::Acquire), DENIAL_BYTES);
        check_eq!(budget.first_denial(), Some(WorkBudgetDenial::Bytes));
        check!(budget.denied_checkpoint.get().is_none());
        check_eq!(format!("{budget:?}"), original_debug);
        check_eq!(budget.usage(), WorkUsage::default());
        Ok(())
    }

    #[test]
    fn checkpoint_refusals_record_cancel_and_deadline_separately() -> Result<(), IndexError> {
        let request = crate::RequestBudgetV1::for_duration(Duration::from_secs(30));
        let cancelled = WorkBudget::with_request(limits(), request.clone());
        request.cancel_handle().cancel();
        let cancelled_line = line!() + 1;
        check_eq!(cancelled.checkpoint(), Err(IndexError::Cancelled));
        check_eq!(
            cancelled.first_denial.load(Ordering::Acquire),
            DENIAL_CANCELLED
        );
        let cancelled_caller = cancelled.denied_checkpoint.get().ok_or_else(|| {
            IndexError::BackendViolation("missing cancelled checkpoint caller".into())
        })?;
        check_eq!(cancelled_caller.file(), file!());
        check_eq!(cancelled_caller.line(), cancelled_line);
        check!(cancelled.denied_charge.get().is_none());

        let past = Instant::now()
            .checked_sub(Duration::from_secs(1))
            .ok_or(IndexError::ResourceLimited)?;
        let expired = WorkBudget::new(limits(), past);
        let expired_line = line!() + 1;
        check_eq!(expired.checkpoint(), Err(IndexError::ResourceLimited));
        check_eq!(
            expired.first_denial.load(Ordering::Acquire),
            DENIAL_DEADLINE
        );
        let expired_caller = expired.denied_checkpoint.get().ok_or_else(|| {
            IndexError::BackendViolation("missing expired checkpoint caller".into())
        })?;
        check_eq!(expired_caller.file(), file!());
        check_eq!(expired_caller.line(), expired_line);
        check!(expired.denied_charge.get().is_none());
        check_eq!(cancelled.usage(), WorkUsage::default());
        check_eq!(expired.usage(), WorkUsage::default());
        check_eq!(cancelled.first_denial(), Some(WorkBudgetDenial::Cancelled));
        check_eq!(expired.first_denial(), Some(WorkBudgetDenial::Deadline));
        Ok(())
    }

    #[test]
    fn charge_forwards_first_checkpoint_caller_without_overwriting_it() -> Result<(), IndexError> {
        let past = Instant::now()
            .checked_sub(Duration::from_secs(1))
            .ok_or(IndexError::ResourceLimited)?;
        let mut expired = WorkBudget::new(limits(), past);
        let first_line = line!() + 1;
        let first = expired.charge(WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        });
        check_eq!(first, Err(IndexError::ResourceLimited));
        check_eq!(
            expired.first_denial.load(Ordering::Acquire),
            DENIAL_DEADLINE
        );
        let caller = expired.denied_checkpoint.get().ok_or_else(|| {
            IndexError::BackendViolation("missing forwarded checkpoint caller".into())
        })?;
        check_eq!(caller.file(), file!());
        check_eq!(caller.line(), first_line);
        check!(format!("{expired:?}").contains("denied_checkpoint: Some("));
        let second = expired.charge(WorkUsage {
            reads: 2,
            ..WorkUsage::default()
        });
        check_eq!(second, Err(IndexError::ResourceLimited));
        check_eq!(
            expired.denied_checkpoint.get().map(|site| site.line()),
            Some(first_line)
        );
        check!(expired.denied_charge.get().is_none());
        check_eq!(expired.usage(), WorkUsage::default());
        Ok(())
    }

    #[test]
    fn rejected_composite_charge_preserves_all_usage_fields() -> Result<(), IndexError> {
        let deadline = Instant::now()
            .checked_add(Duration::from_secs(30))
            .ok_or(IndexError::ResourceLimited)?;
        let mut budget = WorkBudget::new(limits(), deadline);
        let accepted = WorkUsage {
            reads: 1,
            writes: 1,
            bytes: 4,
            mutations: 1,
        };
        budget.charge(accepted)?;
        check_eq!(
            budget.charge(WorkUsage {
                reads: 1,
                writes: 1,
                bytes: 7,
                mutations: 1,
            }),
            Err(IndexError::ResourceLimited)
        );
        check_eq!(budget.usage(), accepted);
        budget.charge(WorkUsage {
            reads: 2,
            writes: 1,
            bytes: 6,
            mutations: 3,
        })?;
        check_eq!(
            budget.usage(),
            WorkUsage {
                reads: 3,
                writes: 2,
                bytes: 10,
                mutations: 4,
            }
        );
        Ok(())
    }

    #[test]
    fn expired_budget_rejects_before_accounting() {
        let mut budget = WorkBudget::new(limits(), Instant::now());
        assert_eq!(
            budget.charge(WorkUsage {
                reads: 1,
                ..WorkUsage::default()
            }),
            Err(IndexError::ResourceLimited)
        );
        assert_eq!(budget.usage(), WorkUsage::default());
    }

    #[test]
    fn provider_request_keeps_original_cancellation_authority() -> Result<(), IndexError> {
        let deadline = Instant::now()
            .checked_add(Duration::from_secs(30))
            .ok_or(IndexError::ResourceLimited)?;
        let request = crate::RequestBudgetV1::until(deadline);
        let mut budget = WorkBudget::with_request(limits(), request.clone());
        check_eq!(budget.request().deadline(), deadline);
        request.cancel_handle().cancel();
        check!(budget.request().is_cancelled());
        check_eq!(
            budget.charge(WorkUsage {
                writes: 1,
                ..WorkUsage::default()
            }),
            Err(IndexError::Cancelled)
        );
        check_eq!(budget.usage(), WorkUsage::default());
        Ok(())
    }

    #[test]
    fn deadline_cap_preserves_usage_cancellation_and_original_upper_bound() -> Result<(), IndexError>
    {
        let now = Instant::now();
        let original_deadline = now
            .checked_add(Duration::from_secs(60))
            .ok_or(IndexError::ResourceLimited)?;
        let earlier = now
            .checked_add(Duration::from_secs(30))
            .ok_or(IndexError::ResourceLimited)?;
        let original = crate::RequestBudgetV1::until(original_deadline);
        let mut budget = WorkBudget::with_request(limits(), original.clone());
        budget.charge(WorkUsage {
            reads: 1,
            bytes: 3,
            ..WorkUsage::default()
        })?;
        let accepted = budget.usage();
        budget.cap_deadline(earlier);
        budget.cap_deadline(original_deadline);
        check_eq!(budget.request().deadline(), earlier);
        check_eq!(budget.usage(), accepted);
        check_eq!(original.deadline(), original_deadline);
        original.cancel_handle().cancel();
        check_eq!(budget.checkpoint(), Err(IndexError::Cancelled));
        check_eq!(budget.usage(), accepted);
        Ok(())
    }

    #[derive(Debug)]
    struct ProviderPortProbe;

    struct ProviderLeaseProbe;

    impl crate::ProviderAttemptLeaseV1 for ProviderLeaseProbe {}

    impl crate::ProviderAttemptCustodyPortV1 for ProviderPortProbe {
        fn begin_attempt_v1(
            &self,
        ) -> Result<Box<dyn crate::ProviderAttemptLeaseV1>, crate::CoreError> {
            Ok(Box::new(ProviderLeaseProbe))
        }
    }

    fn provider_port() -> Arc<dyn crate::ProviderAttemptCustodyPortV1> {
        Arc::new(ProviderPortProbe)
    }

    #[derive(Debug, Default)]
    struct DiagnosticClockProbe(AtomicU64);

    impl crate::DiagnosticClockV1 for DiagnosticClockProbe {
        fn now_ns(&self) -> u64 {
            self.0.fetch_add(1, Ordering::Relaxed)
        }
    }

    #[derive(Debug)]
    struct DiscardDiagnosticEvents;

    impl crate::DiagnosticEventSinkV1 for DiscardDiagnosticEvents {
        fn try_emit(&self, _event: crate::DiagnosticEmitV1) -> bool {
            true
        }
    }

    #[test]
    fn scoped_diagnostic_context_preserves_request_grant_usage_and_nested_restore()
    -> Result<(), IndexError> {
        let clock = Arc::new(DiagnosticClockProbe::default());
        let trace = crate::DiagnosticContextV1::new(
            crate::DiagnosticCaptureIdV1([71; 16]),
            clock,
            Arc::new(DiscardDiagnosticEvents),
        );
        let authority = provider_port();
        let mut budget = WorkBudget::with_request(
            limits(),
            crate::RequestBudgetV1::for_duration(Duration::from_secs(30)),
        );
        budget.bind_provider_attempt_custody(&authority)?;
        let original = budget.request().clone();
        let deadline = original.deadline();
        let first = WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        };
        budget.charge(first)?;
        {
            let mut outer = budget.scoped_diagnostic_context(Some(trace.clone()));
            check!(outer.request().diagnostic_context().is_some());
            check!(outer.request().same_request_as(&original));
            check_eq!(outer.request().deadline(), deadline);
            check!(matches!(
                outer.request().begin_provider_attempt_v1(),
                Ok(Some(_))
            ));
            outer.charge(WorkUsage {
                writes: 1,
                ..WorkUsage::default()
            })?;
            {
                let inner = outer.scoped_diagnostic_context(None);
                check!(inner.request().diagnostic_context().is_some());
                check!(inner.request().same_request_as(&original));
            }
            {
                let mut masked = outer.scoped_diagnostic_override(None);
                check!(masked.request().diagnostic_context().is_none());
                check!(masked.request().same_request_as(&original));
                check_eq!(masked.request().deadline(), deadline);
                check!(matches!(
                    masked.request().begin_provider_attempt_v1(),
                    Ok(Some(_))
                ));
                masked.charge(WorkUsage {
                    mutations: 1,
                    ..WorkUsage::default()
                })?;
                {
                    let nested = masked.scoped_diagnostic_override(Some(trace.clone()));
                    check!(nested.request().diagnostic_context().is_some());
                    check!(nested.request().same_request_as(&original));
                }
                check!(masked.request().diagnostic_context().is_none());
            }
            {
                let inner = outer.scoped_diagnostic_context(Some(trace));
                check!(inner.request().diagnostic_context().is_some());
                check!(inner.request().same_request_as(&original));
                check!(matches!(
                    inner.request().begin_provider_attempt_v1(),
                    Ok(Some(_))
                ));
            }
            check!(outer.request().diagnostic_context().is_some());
        }
        check!(budget.request().diagnostic_context().is_none());
        check!(budget.request().same_request_as(&original));
        check_eq!(budget.request().deadline(), deadline);
        check_eq!(budget.usage().reads, 1);
        check_eq!(budget.usage().writes, 1);
        check_eq!(budget.usage().mutations, 1);
        check!(matches!(
            budget.request().begin_provider_attempt_v1(),
            Ok(Some(_))
        ));
        Ok(())
    }

    #[test]
    fn scoped_diagnostic_context_restores_on_error_unwind_and_off_without_clock()
    -> Result<(), IndexError> {
        let clock = Arc::new(DiagnosticClockProbe::default());
        let trace = crate::DiagnosticContextV1::new(
            crate::DiagnosticCaptureIdV1([72; 16]),
            clock.clone(),
            Arc::new(DiscardDiagnosticEvents),
        );
        let original = crate::RequestBudgetV1::for_duration(Duration::from_secs(30));
        let mut budget = WorkBudget::with_request(limits(), original.clone());
        let before = clock.0.load(Ordering::Relaxed);
        {
            let mut off = budget.scoped_diagnostic_context(None);
            check!(off.request().diagnostic_context().is_none());
            check_eq!(off.checkpoint(), Ok(()));
            off.charge(WorkUsage {
                reads: 1,
                ..WorkUsage::default()
            })?;
        }
        {
            let off = budget.scoped_diagnostic_override(None);
            check!(off.request().diagnostic_context().is_none());
            check!(off.request().same_request_as(&original));
        }
        check_eq!(clock.0.load(Ordering::Relaxed), before);
        let error = {
            let mut scoped = budget.scoped_diagnostic_context(Some(trace.clone()));
            scoped.charge(WorkUsage {
                reads: u64::MAX,
                ..WorkUsage::default()
            })
        };
        check_eq!(error, Err(IndexError::ResourceLimited));
        check_eq!(budget.first_denial(), Some(WorkBudgetDenial::Reads));
        check_eq!(budget.usage().reads, 1);
        check!(budget.request().diagnostic_context().is_none());
        check!(budget.request().same_request_as(&original));
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut scoped = budget.scoped_diagnostic_context(Some(trace.clone()));
            let _charged = scoped.charge(WorkUsage {
                writes: 1,
                ..WorkUsage::default()
            });
            std::panic::resume_unwind(Box::new("diagnostic phase unwind"));
        }));
        check!(panicked.is_err());
        check!(budget.request().diagnostic_context().is_none());
        check!(budget.request().same_request_as(&original));
        check_eq!(budget.usage().writes, 1);
        check_eq!(budget.first_denial(), Some(WorkBudgetDenial::Reads));
        let mut traced_budget =
            WorkBudget::with_request(limits(), original.clone().with_diagnostic_context(trace));
        let masked_unwind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            || -> Result<(), IndexError> {
                let masked = traced_budget.scoped_diagnostic_override(None);
                check!(masked.request().diagnostic_context().is_none());
                std::panic::resume_unwind(Box::new("masked diagnostic phase unwind"));
            },
        ));
        check!(masked_unwind.is_err());
        check!(traced_budget.request().diagnostic_context().is_some());
        check!(traced_budget.request().same_request_as(&original));
        {
            let masked = traced_budget.scoped_diagnostic_override(None);
            original.cancel_handle().cancel();
            check_eq!(masked.checkpoint(), Err(IndexError::Cancelled));
        }
        check!(traced_budget.request().diagnostic_context().is_some());
        check_eq!(budget.checkpoint(), Err(IndexError::Cancelled));
        Ok(())
    }

    #[test]
    fn scoped_provider_stage_restores_request_and_keeps_usage_after_error() -> Result<(), IndexError>
    {
        let original = crate::RequestBudgetV1::for_duration(Duration::from_secs(30));
        let deadline = original.deadline();
        let mut budget = WorkBudget::with_request(limits(), original.clone());
        let initial = WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        };
        budget.charge(initial)?;
        let first = provider_port();
        let mut escaped = None;
        let result = budget.with_provider_attempt_custody(&first, |stage| {
            check_eq!(stage.request().deadline(), deadline);
            check!(stage.request().same_request_as(&original));
            check!(matches!(
                stage.request().begin_provider_attempt_v1(),
                Ok(Some(_))
            ));
            escaped = Some(stage.request().clone());
            stage.charge(WorkUsage {
                writes: 1,
                ..WorkUsage::default()
            })?;
            Err::<(), IndexError>(IndexError::ResourceLimited)
        });
        check_eq!(result, Err(IndexError::ResourceLimited));
        check_eq!(
            budget.usage(),
            WorkUsage {
                reads: 1,
                writes: 1,
                ..WorkUsage::default()
            }
        );
        check_eq!(budget.request().deadline(), deadline);
        check!(budget.request().same_request_as(&original));
        check!(matches!(
            budget.request().begin_provider_attempt_v1(),
            Ok(None)
        ));
        drop(first);

        let second = provider_port();
        budget.with_provider_attempt_custody(&second, |stage| {
            check!(matches!(
                stage.request().begin_provider_attempt_v1(),
                Ok(Some(_))
            ));
            Ok(())
        })?;
        let escaped = escaped.ok_or_else(|| {
            IndexError::BackendViolation("first provider stage did not retain a clone".into())
        })?;
        check!(matches!(
            escaped.begin_provider_attempt_v1(),
            Err(crate::CoreError::Typed {
                code: quanta_index_contract::SearchPlaneErrorCodeV2::ServerOverloaded,
                ..
            })
        ));
        check!(matches!(
            budget.request().begin_provider_attempt_v1(),
            Ok(None)
        ));
        Ok(())
    }

    #[test]
    fn scoped_provider_stage_restores_request_on_unwind_and_preserves_cancellation() {
        let original = crate::RequestBudgetV1::for_duration(Duration::from_secs(30));
        let deadline = original.deadline();
        let mut budget = WorkBudget::with_request(limits(), original.clone());
        let authority = provider_port();
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _outcome: Result<(), IndexError> =
                budget.with_provider_attempt_custody(&authority, |stage| {
                    assert!(matches!(
                        stage.request().begin_provider_attempt_v1(),
                        Ok(Some(_))
                    ));
                    assert!(
                        stage
                            .charge(WorkUsage {
                                reads: 1,
                                ..WorkUsage::default()
                            })
                            .is_ok()
                    );
                    original.cancel_handle().cancel();
                    std::panic::resume_unwind(Box::new("stage reader panic"));
                });
        }));
        assert!(panicked.is_err());
        assert_eq!(budget.request().deadline(), deadline);
        assert!(budget.request().same_request_as(&original));
        assert!(matches!(
            budget.request().begin_provider_attempt_v1(),
            Err(crate::CoreError::Typed {
                code: crate::REQUEST_CANCELLED_CODE,
                ..
            })
        ));
        assert_eq!(budget.usage().reads, 1);
        assert_eq!(budget.checkpoint(), Err(IndexError::Cancelled));
    }

    struct CancellingMemoryScope {
        request: crate::RequestBudgetV1,
        calls: Arc<AtomicU64>,
        released: Arc<AtomicU64>,
    }

    struct ReleasedBytes(Arc<AtomicU64>);

    impl super::super::MemoryLeaseOwner for ReleasedBytes {
        fn release(&self, bytes: u64) {
            let _previous = self.0.fetch_add(bytes, Ordering::SeqCst);
        }
    }

    impl super::super::MemoryScopePort for CancellingMemoryScope {
        fn reserve(
            &self,
            bytes: u64,
            _lifetime: super::super::MemoryLifetime,
        ) -> Result<super::super::MemoryLease, IndexError> {
            let _previous = self.calls.fetch_add(1, Ordering::SeqCst);
            self.request.cancel_handle().cancel();
            Ok(super::super::MemoryLease::new(
                bytes,
                Arc::new(ReleasedBytes(Arc::clone(&self.released))),
            ))
        }
    }

    struct RefusingMemoryScope;

    impl super::super::MemoryScopePort for RefusingMemoryScope {
        fn reserve(
            &self,
            _bytes: u64,
            _lifetime: super::super::MemoryLifetime,
        ) -> Result<super::super::MemoryLease, IndexError> {
            Err(IndexError::ResourceLimited)
        }
    }

    struct PressureMemoryScope {
        used: Arc<AtomicU64>,
        calls: Arc<AtomicU64>,
        limit: u64,
    }

    struct PressureRelease(Arc<AtomicU64>);

    impl super::super::MemoryLeaseOwner for PressureRelease {
        fn release(&self, bytes: u64) {
            let _previous = self.0.fetch_sub(bytes, Ordering::SeqCst);
        }
    }

    impl super::super::MemoryScopePort for PressureMemoryScope {
        fn reserve(
            &self,
            bytes: u64,
            _lifetime: super::super::MemoryLifetime,
        ) -> Result<super::super::MemoryLease, IndexError> {
            let _previous = self.calls.fetch_add(1, Ordering::SeqCst);
            let _previous = self
                .used
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |used| {
                    used.checked_add(bytes).filter(|next| *next <= self.limit)
                })
                .map_err(|_used| IndexError::ResourceLimited)?;
            Ok(super::super::MemoryLease::new(
                bytes,
                Arc::new(PressureRelease(Arc::clone(&self.used))),
            ))
        }
    }

    #[test]
    fn discardable_memory_retries_only_the_unfunded_allocation_without_work_or_denial()
    -> Result<(), IndexError> {
        let used = Arc::new(AtomicU64::new(0));
        let calls = Arc::new(AtomicU64::new(0));
        let mut budget = WorkBudget::new(
            limits(),
            Instant::now()
                .checked_add(Duration::from_secs(30))
                .ok_or(IndexError::ResourceLimited)?,
        );
        budget.bind_memory_scope(Some(super::super::MemoryScope::new(Arc::new(
            PressureMemoryScope {
                used: Arc::clone(&used),
                calls: Arc::clone(&calls),
                limit: 10,
            },
        ))));
        budget.charge(WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        })?;
        let cache = budget
            .reserve_memory(7, super::super::MemoryLifetime::Temporary)?
            .ok_or(IndexError::ResourceLimited)?;
        let (result, cache) = budget.with_discardable_memory(Box::new(cache), |budget| {
            budget.reserve_memory(4, super::super::MemoryLifetime::Temporary)
        });
        check!(cache.is_none());
        let mandatory = result?.ok_or(IndexError::ResourceLimited)?;
        check_eq!(used.load(Ordering::SeqCst), 4);
        check_eq!(calls.load(Ordering::SeqCst), 3);
        check_eq!(budget.usage().reads, 1);
        check_eq!(budget.first_denial(), None);
        drop(mandatory);
        check_eq!(used.load(Ordering::SeqCst), 0);
        Ok(())
    }

    #[test]
    fn discardable_memory_handoff_releases_cache_before_mandatory_reservation()
    -> Result<(), IndexError> {
        let used = Arc::new(AtomicU64::new(0));
        let calls = Arc::new(AtomicU64::new(0));
        let mut budget = WorkBudget::new(
            limits(),
            Instant::now()
                .checked_add(Duration::from_secs(30))
                .ok_or(IndexError::ResourceLimited)?,
        );
        budget.bind_memory_scope(Some(super::super::MemoryScope::new(Arc::new(
            PressureMemoryScope {
                used: Arc::clone(&used),
                calls: Arc::clone(&calls),
                limit: 10,
            },
        ))));
        budget.charge(WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        })?;
        let cache = budget
            .reserve_memory(7, super::super::MemoryLifetime::Temporary)?
            .ok_or(IndexError::ResourceLimited)?;
        let (result, remaining) = budget.with_discardable_memory(Box::new(cache), |budget| {
            let transferred = budget
                .take_discardable_memory::<super::super::MemoryLease>()
                .ok_or(IndexError::ResourceLimited)?;
            check_eq!(used.load(Ordering::SeqCst), 7);
            drop(transferred);
            budget.reserve_memory(4, super::super::MemoryLifetime::Temporary)
        });
        check!(remaining.is_none());
        let mandatory = result?.ok_or(IndexError::ResourceLimited)?;
        check_eq!(used.load(Ordering::SeqCst), 4);
        check_eq!(calls.load(Ordering::SeqCst), 2);
        check_eq!(budget.usage().reads, 1);
        check_eq!(budget.first_denial(), None);
        drop(mandatory);
        check_eq!(used.load(Ordering::SeqCst), 0);
        Ok(())
    }

    #[test]
    fn discardable_memory_handoff_obeys_nested_and_wrong_type_invariants() -> Result<(), IndexError>
    {
        let used = Arc::new(AtomicU64::new(0));
        let calls = Arc::new(AtomicU64::new(0));
        let mut budget = WorkBudget::new(
            limits(),
            Instant::now()
                .checked_add(Duration::from_secs(30))
                .ok_or(IndexError::ResourceLimited)?,
        );
        budget.bind_memory_scope(Some(super::super::MemoryScope::new(Arc::new(
            PressureMemoryScope {
                used: Arc::clone(&used),
                calls,
                limit: 10,
            },
        ))));
        let outer = budget
            .reserve_memory(7, super::super::MemoryLifetime::Temporary)?
            .ok_or(IndexError::ResourceLimited)?;
        let ((), outer) = budget.with_discardable_memory(Box::new(outer), |budget| {
            let inner = budget
                .reserve_memory(2, super::super::MemoryLifetime::Temporary)
                .expect("nested memory fits")
                .expect("scope is bound");
            let ((), remaining) = budget.with_discardable_memory(Box::new(inner), |budget| {
                let transferred = budget
                    .take_discardable_memory::<super::super::MemoryLease>()
                    .expect("inner state is present");
                drop(transferred);
            });
            assert!(remaining.is_none());
        });
        check!(outer.is_none());
        check_eq!(used.load(Ordering::SeqCst), 0);
        let wrong = budget
            .reserve_memory(7, super::super::MemoryLifetime::Temporary)?
            .ok_or(IndexError::ResourceLimited)?;
        let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            drop(budget.with_discardable_memory(Box::new(wrong), |budget| {
                drop(budget.take_discardable_memory::<u64>());
            }));
        }));
        check!(unwound.is_err());
        check_eq!(used.load(Ordering::SeqCst), 0);
        check_eq!(budget.first_denial(), None);
        Ok(())
    }

    #[test]
    fn discardable_memory_preserves_genuine_refusal_and_optional_miss_semantics()
    -> Result<(), IndexError> {
        let used = Arc::new(AtomicU64::new(0));
        let calls = Arc::new(AtomicU64::new(0));
        let mut budget = WorkBudget::new(
            limits(),
            Instant::now()
                .checked_add(Duration::from_secs(30))
                .ok_or(IndexError::ResourceLimited)?,
        );
        budget.bind_memory_scope(Some(super::super::MemoryScope::new(Arc::new(
            PressureMemoryScope {
                used: Arc::clone(&used),
                calls: Arc::clone(&calls),
                limit: 10,
            },
        ))));
        let cache = budget
            .reserve_memory(7, super::super::MemoryLifetime::Temporary)?
            .ok_or(IndexError::ResourceLimited)?;
        let (optional, remaining) = budget.with_discardable_memory(Box::new(cache), |budget| {
            budget.try_reserve_memory_for_optimization(11, super::super::MemoryLifetime::Temporary)
        });
        check!(optional?.is_none());
        check!(remaining.is_none());
        check_eq!(budget.first_denial(), None);
        check_eq!(used.load(Ordering::SeqCst), 0);
        let cache = budget
            .reserve_memory(7, super::super::MemoryLifetime::Temporary)?
            .ok_or(IndexError::ResourceLimited)?;
        let (mandatory, remaining) = budget.with_discardable_memory(Box::new(cache), |budget| {
            budget.reserve_memory(11, super::super::MemoryLifetime::Retained)
        });
        check!(matches!(mandatory, Err(IndexError::ResourceLimited)));
        check!(remaining.is_none());
        check_eq!(used.load(Ordering::SeqCst), 0);
        check_eq!(budget.first_denial(), Some(WorkBudgetDenial::Memory));
        check_eq!(calls.load(Ordering::SeqCst), 6);
        check_eq!(budget.usage(), WorkUsage::default());
        Ok(())
    }

    #[test]
    fn discardable_memory_nested_and_unwind_release_owned_state() -> Result<(), IndexError> {
        let used = Arc::new(AtomicU64::new(0));
        let calls = Arc::new(AtomicU64::new(0));
        let mut budget = WorkBudget::new(
            limits(),
            Instant::now()
                .checked_add(Duration::from_secs(30))
                .ok_or(IndexError::ResourceLimited)?,
        );
        budget.bind_memory_scope(Some(super::super::MemoryScope::new(Arc::new(
            PressureMemoryScope {
                used: Arc::clone(&used),
                calls,
                limit: 10,
            },
        ))));
        let outer = budget
            .reserve_memory(7, super::super::MemoryLifetime::Temporary)?
            .ok_or(IndexError::ResourceLimited)?;
        let ((), outer) = budget.with_discardable_memory(Box::new(outer), |budget| {
            let inner = budget
                .reserve_memory(2, super::super::MemoryLifetime::Temporary)
                .expect("inner state fits alongside the outer state")
                .expect("test scope is bound");
            let ((), inner) = budget.with_discardable_memory(Box::new(inner), |_budget| ());
            drop(inner);
        });
        check!(outer.is_none());
        check_eq!(used.load(Ordering::SeqCst), 0);
        let cache = budget
            .reserve_memory(7, super::super::MemoryLifetime::Temporary)?
            .ok_or(IndexError::ResourceLimited)?;
        let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            drop(
                budget.with_discardable_memory(Box::new(cache), |_budget| -> () {
                    panic!("discardable owner unwind")
                }),
            );
        }));
        check!(unwound.is_err());
        check_eq!(used.load(Ordering::SeqCst), 0);
        check_eq!(budget.first_denial(), None);
        Ok(())
    }

    #[test]
    fn discardable_memory_keeps_cancellation_typed_and_returns_unspent_cache()
    -> Result<(), IndexError> {
        let request = crate::RequestBudgetV1::for_duration(Duration::from_secs(30));
        let used = Arc::new(AtomicU64::new(0));
        let mut budget = WorkBudget::with_request(limits(), request.clone());
        budget.bind_memory_scope(Some(super::super::MemoryScope::new(Arc::new(
            PressureMemoryScope {
                used: Arc::clone(&used),
                calls: Arc::new(AtomicU64::new(0)),
                limit: 10,
            },
        ))));
        let cache = budget
            .reserve_memory(7, super::super::MemoryLifetime::Temporary)?
            .ok_or(IndexError::ResourceLimited)?;
        let (result, cache) = budget.with_discardable_memory(Box::new(cache), |budget| {
            request.cancel_handle().cancel();
            budget.reserve_memory(4, super::super::MemoryLifetime::Temporary)
        });
        check!(matches!(result, Err(IndexError::Cancelled)));
        check!(cache.is_some());
        check_eq!(used.load(Ordering::SeqCst), 7);
        check_eq!(budget.first_denial(), Some(WorkBudgetDenial::Cancelled));
        drop(cache);
        check_eq!(used.load(Ordering::SeqCst), 0);
        Ok(())
    }

    struct ObservedRefusalScope(Arc<AtomicU64>);

    impl super::super::MemoryScopePort for ObservedRefusalScope {
        fn reserve(
            &self,
            _bytes: u64,
            _lifetime: super::super::MemoryLifetime,
        ) -> Result<super::super::MemoryLease, IndexError> {
            Err(IndexError::ResourceLimited)
        }

        fn observe_refusal(&self, _bytes: u64, _lifetime: super::super::MemoryLifetime) {
            let _previous = self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn memory_refusal_observer_excludes_optional_misses_repeats_and_cancellation()
    -> Result<(), IndexError> {
        let observed = Arc::new(AtomicU64::new(0));
        let scope =
            super::super::MemoryScope::new(Arc::new(ObservedRefusalScope(Arc::clone(&observed))));
        let mut work = WorkBudget::with_request(
            limits(),
            crate::RequestBudgetV1::for_duration(Duration::from_secs(30)),
        );
        work.bind_memory_scope(Some(scope.clone()));
        check!(
            work.try_reserve_memory_for_optimization(88, super::super::MemoryLifetime::Retained)?
                .is_none()
        );
        check_eq!(observed.load(Ordering::SeqCst), 0);
        for _ in 0..2 {
            check!(matches!(
                work.reserve_memory(88, super::super::MemoryLifetime::Retained),
                Err(IndexError::ResourceLimited)
            ));
        }
        check_eq!(observed.load(Ordering::SeqCst), 1);
        let mut cancelled = WorkBudget::with_request(
            limits(),
            crate::RequestBudgetV1::for_duration(Duration::from_secs(30)),
        );
        cancelled.bind_memory_scope(Some(scope));
        cancelled.request().cancel_handle().cancel();
        check!(matches!(
            cancelled.reserve_memory(88, super::super::MemoryLifetime::Retained),
            Err(IndexError::Cancelled)
        ));
        check_eq!(observed.load(Ordering::SeqCst), 1);
        Ok(())
    }

    struct CreditRouteScope {
        depth: u8,
        observed: Arc<Mutex<Vec<u8>>>,
        released: Arc<AtomicU64>,
    }

    struct NoopCreditClose;

    impl super::super::MemoryCreditClosePort for NoopCreditClose {
        fn close(&self) {}
    }

    impl super::super::MemoryScopePort for CreditRouteScope {
        fn reserve(
            &self,
            bytes: u64,
            _lifetime: super::super::MemoryLifetime,
        ) -> Result<super::super::MemoryLease, IndexError> {
            self.observed
                .lock()
                .map_err(|_poison| IndexError::BackendViolation("credit route lock".into()))?
                .push(self.depth);
            Ok(super::super::MemoryLease::new(
                bytes,
                Arc::new(ReleasedBytes(Arc::clone(&self.released))),
            ))
        }

        fn try_reserve_credit(
            &self,
            _limits: super::super::MemoryCreditLimits,
        ) -> Result<Option<super::super::MemoryCredit>, IndexError> {
            let depth = self
                .depth
                .checked_add(1)
                .ok_or(IndexError::ResourceLimited)?;
            Ok(Some(super::super::MemoryCredit::new(
                super::super::MemoryScope::new(Arc::new(Self {
                    depth,
                    observed: Arc::clone(&self.observed),
                    released: Arc::clone(&self.released),
                })),
                Arc::new(NoopCreditClose),
            )))
        }
    }

    #[test]
    fn nested_credit_routes_optional_to_original_scope_and_restores_both_scopes()
    -> Result<(), IndexError> {
        let observed = Arc::new(Mutex::new(Vec::new()));
        let released = Arc::new(AtomicU64::new(0));
        let mut budget = WorkBudget::new(
            limits(),
            Instant::now()
                .checked_add(Duration::from_secs(30))
                .ok_or(IndexError::ResourceLimited)?,
        );
        budget.bind_memory_scope(Some(super::super::MemoryScope::new(Arc::new(
            CreditRouteScope {
                depth: 0,
                observed: Arc::clone(&observed),
                released,
            },
        ))));
        let limit = super::super::MemoryCreditLimits {
            temporary_data_bytes: 1,
            retained_data_bytes: 0,
            max_live_temporary_leases: 1,
            max_live_retained_leases: 0,
        };
        let mut outer = budget
            .try_scoped_memory_credit(limit)?
            .ok_or(IndexError::ResourceLimited)?;
        {
            let inner = outer
                .try_scoped_memory_credit(limit)?
                .ok_or(IndexError::ResourceLimited)?;
            drop(
                inner.try_reserve_memory_for_optimization(
                    1,
                    super::super::MemoryLifetime::Temporary,
                )?,
            );
            drop(inner.reserve_memory(1, super::super::MemoryLifetime::Temporary)?);
        }
        drop(outer.reserve_memory(1, super::super::MemoryLifetime::Temporary)?);
        drop(
            outer
                .try_reserve_memory_for_optimization(1, super::super::MemoryLifetime::Temporary)?,
        );
        drop(outer);
        drop(budget.reserve_memory(1, super::super::MemoryLifetime::Temporary)?);
        check_eq!(
            *observed
                .lock()
                .map_err(|_poison| IndexError::BackendViolation("credit route lock".into()))?,
            [0, 2, 1, 0, 0]
        );
        check_eq!(budget.first_denial(), None);
        Ok(())
    }

    #[test]
    fn memory_refusal_records_first_denial_without_charging_work() -> Result<(), IndexError> {
        let mut budget = WorkBudget::new(
            limits(),
            Instant::now()
                .checked_add(Duration::from_secs(30))
                .ok_or(IndexError::ResourceLimited)?,
        );
        budget.bind_memory_scope(Some(super::super::MemoryScope::new(Arc::new(
            RefusingMemoryScope,
        ))));
        check!(
            budget
                .try_scoped_memory_credit(super::super::MemoryCreditLimits {
                    temporary_data_bytes: 7,
                    retained_data_bytes: 0,
                    max_live_temporary_leases: 1,
                    max_live_retained_leases: 0,
                })?
                .is_none()
        );
        check!(
            budget
                .try_reserve_memory_for_optimization(7, super::super::MemoryLifetime::Temporary)?
                .is_none()
        );
        check!(budget.first_denial().is_none());
        let before_call = line!();
        let result = budget.reserve_memory(7, super::super::MemoryLifetime::Temporary);
        let after_call = line!();
        check!(matches!(result, Err(IndexError::ResourceLimited)));
        check_eq!(budget.first_denial.load(Ordering::Acquire), DENIAL_MEMORY);
        check!(budget.denied_charge.get().is_none());
        check!(matches!(
            budget.reserve_memory(11, super::super::MemoryLifetime::Retained),
            Err(IndexError::ResourceLimited)
        ));
        let denied = budget.denied_memory.get().ok_or_else(|| {
            IndexError::BackendViolation("memory refusal lost its first allocation".into())
        })?;
        check_eq!(denied.attempted, 7);
        check_eq!(denied.lifetime, super::super::MemoryLifetime::Temporary);
        check_eq!(denied.caller.file(), file!());
        check!(denied.caller.line() > before_call && denied.caller.line() < after_call);
        check_eq!(budget.usage(), WorkUsage::default());
        Ok(())
    }

    #[test]
    fn memory_reservation_rechecks_original_cancellation_and_releases_refused_lease()
    -> Result<(), IndexError> {
        let deadline = Instant::now()
            .checked_add(Duration::from_secs(30))
            .ok_or(IndexError::ResourceLimited)?;
        let request = crate::RequestBudgetV1::until(deadline);
        let calls = Arc::new(AtomicU64::new(0));
        let released = Arc::new(AtomicU64::new(0));
        let mut budget = WorkBudget::with_request(limits(), request.clone());
        let usage = WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        };
        budget.charge(usage)?;
        budget.bind_memory_scope(Some(super::super::MemoryScope::new(Arc::new(
            CancellingMemoryScope {
                request,
                calls: Arc::clone(&calls),
                released: Arc::clone(&released),
            },
        ))));
        check!(matches!(
            budget.reserve_memory(7, super::super::MemoryLifetime::Retained),
            Err(IndexError::Cancelled)
        ));
        check_eq!(calls.load(Ordering::SeqCst), 1);
        check_eq!(released.load(Ordering::SeqCst), 7);
        check_eq!(budget.request().deadline(), deadline);
        check_eq!(budget.usage(), usage);
        check!(matches!(
            budget.reserve_memory(7, super::super::MemoryLifetime::Retained),
            Err(IndexError::Cancelled)
        ));
        check_eq!(calls.load(Ordering::SeqCst), 1);
        budget.bind_memory_scope(None);
        check_eq!(budget.checkpoint(), Err(IndexError::Cancelled));
        Ok(())
    }

    #[test]
    fn optional_read_keeps_accepted_prefix_and_soft_refusal_off_parent() -> Result<(), IndexError> {
        let request = crate::RequestBudgetV1::for_duration(Duration::from_secs(30));
        let mut budget = WorkBudget::with_request(limits(), request.clone());
        budget.charge(WorkUsage {
            reads: 1,
            bytes: 2,
            ..WorkUsage::default()
        })?;
        let result = budget.try_optional_read(|child| {
            check!(child.request().same_request_as(&request));
            check_eq!(child.request().deadline(), request.deadline());
            child.charge(WorkUsage {
                reads: 1,
                bytes: 3,
                ..WorkUsage::default()
            })?;
            child.charge(WorkUsage {
                reads: 2,
                ..WorkUsage::default()
            })?;
            Ok(7_u8)
        })?;
        check_eq!(result, None);
        check_eq!(
            budget.usage(),
            WorkUsage {
                reads: 2,
                bytes: 5,
                ..WorkUsage::default()
            }
        );
        check_eq!(budget.first_denial(), None);
        check!(budget.denied_charge.get().is_none());
        check_eq!(
            budget.try_optional_read(|child| {
                child.charge(WorkUsage {
                    bytes: 5,
                    ..WorkUsage::default()
                })?;
                Ok(9_u8)
            })?,
            Some(9)
        );
        check_eq!(budget.usage().bytes, 10);
        check_eq!(
            budget.try_optional_read(|child| {
                child.charge(WorkUsage {
                    bytes: 1,
                    ..WorkUsage::default()
                })?;
                Ok(11_u8)
            })?,
            None
        );
        check_eq!(budget.first_denial(), None);
        check_eq!(budget.usage().bytes, 10);
        Ok(())
    }

    #[test]
    fn optional_read_memory_miss_and_write_mutation_refusals() -> Result<(), IndexError> {
        let observed = Arc::new(AtomicU64::new(0));
        let mut budget = WorkBudget::with_request(
            limits(),
            crate::RequestBudgetV1::for_duration(Duration::from_secs(30)),
        );
        budget.bind_memory_scope(Some(super::super::MemoryScope::new(Arc::new(
            ObservedRefusalScope(Arc::clone(&observed)),
        ))));
        check_eq!(
            budget.try_optional_read(|child| {
                child.charge(WorkUsage {
                    reads: 1,
                    ..WorkUsage::default()
                })?;
                let _lease = child.reserve_memory(1, super::super::MemoryLifetime::Temporary)?;
                Ok(1_u8)
            })?,
            None
        );
        check_eq!(budget.usage().reads, 1);
        check_eq!(budget.first_denial(), None);
        check!(budget.denied_memory.get().is_none());
        check_eq!(observed.load(Ordering::SeqCst), 0);
        check_eq!(
            budget.try_optional_read(|child| {
                child.charge(WorkUsage {
                    writes: 1,
                    ..WorkUsage::default()
                })?;
                Ok(2_u8)
            }),
            Err(IndexError::ResourceLimited)
        );
        check_eq!(budget.first_denial(), Some(WorkBudgetDenial::Writes));
        check_eq!(budget.usage().writes, 0);
        let mut mutations = WorkBudget::with_request(
            limits(),
            crate::RequestBudgetV1::for_duration(Duration::from_secs(30)),
        );
        check_eq!(
            mutations.try_optional_read(|child| {
                child.charge(WorkUsage {
                    mutations: 1,
                    ..WorkUsage::default()
                })?;
                Ok(3_u8)
            }),
            Err(IndexError::ResourceLimited)
        );
        check_eq!(mutations.first_denial(), Some(WorkBudgetDenial::Mutations));
        check_eq!(mutations.usage().mutations, 0);
        Ok(())
    }

    #[test]
    fn optional_read_uses_original_spare_memory_outside_mandatory_credit() -> Result<(), IndexError>
    {
        let observed = Arc::new(Mutex::new(Vec::new()));
        let released = Arc::new(AtomicU64::new(0));
        let mut budget = WorkBudget::with_request(
            limits(),
            crate::RequestBudgetV1::for_duration(Duration::from_secs(30)),
        );
        budget.bind_memory_scope(Some(super::super::MemoryScope::new(Arc::new(
            CreditRouteScope {
                depth: 0,
                observed: Arc::clone(&observed),
                released: Arc::clone(&released),
            },
        ))));
        let mut mandatory = budget
            .try_scoped_memory_credit(super::super::MemoryCreditLimits {
                temporary_data_bytes: 1,
                retained_data_bytes: 0,
                max_live_temporary_leases: 1,
                max_live_retained_leases: 0,
            })?
            .ok_or(IndexError::ResourceLimited)?;
        check_eq!(
            mandatory.try_optional_read(|child| {
                drop(child.reserve_memory(1, super::super::MemoryLifetime::Temporary)?);
                Ok(())
            })?,
            Some(())
        );
        drop(mandatory);
        check_eq!(
            *observed
                .lock()
                .map_err(|_poison| IndexError::BackendViolation("credit route lock".into()))?,
            [0]
        );
        check_eq!(released.load(Ordering::SeqCst), 1);
        check_eq!(budget.first_denial(), None);
        Ok(())
    }

    #[test]
    fn optional_read_keeps_raw_integrity_external_and_interruption_hard() -> Result<(), IndexError>
    {
        let mut budget = WorkBudget::with_request(
            limits(),
            crate::RequestBudgetV1::for_duration(Duration::from_secs(30)),
        );
        check_eq!(
            budget.try_optional_read(|child| {
                child.charge(WorkUsage {
                    reads: 1,
                    ..WorkUsage::default()
                })?;
                Err::<(), IndexError>(IndexError::ResourceLimited)
            }),
            Err(IndexError::ResourceLimited)
        );
        check_eq!(budget.usage().reads, 1);
        check_eq!(budget.first_denial(), None);
        let integrity = IndexError::CorruptObject("selected leaf differs".into());
        check_eq!(
            budget.try_optional_read(|child| {
                child.charge(WorkUsage {
                    bytes: 2,
                    ..WorkUsage::default()
                })?;
                Err::<(), IndexError>(integrity.clone())
            }),
            Err(integrity)
        );
        check_eq!(budget.usage().bytes, 2);
        check_eq!(
            budget.try_optional_read(|child| {
                child.record_external_resource_refusal("object_io", "read admission");
                child.charge(WorkUsage {
                    reads: 3,
                    ..WorkUsage::default()
                })?;
                Err::<(), IndexError>(IndexError::ResourceLimited)
            }),
            Err(IndexError::ResourceLimited)
        );
        check_eq!(
            budget
                .external_resource_refusal
                .get()
                .map(|item| item.boundary),
            Some("object_io")
        );
        check_eq!(budget.first_denial(), Some(WorkBudgetDenial::Reads));
        let request = crate::RequestBudgetV1::for_duration(Duration::from_secs(30));
        let mut cancelled = WorkBudget::with_request(limits(), request.clone());
        check_eq!(
            cancelled.try_optional_read(|child| {
                child.charge(WorkUsage {
                    reads: 1,
                    ..WorkUsage::default()
                })?;
                request.cancel_handle().cancel();
                child.checkpoint()?;
                Ok(())
            }),
            Err(IndexError::Cancelled)
        );
        check_eq!(cancelled.usage().reads, 1);
        check_eq!(cancelled.first_denial(), Some(WorkBudgetDenial::Cancelled));
        let interrupted_request = crate::RequestBudgetV1::for_duration(Duration::from_secs(30));
        let mut after_local_miss = WorkBudget::with_request(limits(), interrupted_request.clone());
        check_eq!(
            after_local_miss.try_optional_read(|child| {
                check_eq!(
                    child.charge(WorkUsage {
                        reads: 4,
                        ..WorkUsage::default()
                    }),
                    Err(IndexError::ResourceLimited)
                );
                interrupted_request.cancel_handle().cancel();
                Err::<(), IndexError>(IndexError::ResourceLimited)
            }),
            Err(IndexError::Cancelled)
        );
        check_eq!(
            after_local_miss.first_denial(),
            Some(WorkBudgetDenial::Cancelled)
        );
        check!(after_local_miss.denied_charge.get().is_none());
        let mut expired = WorkBudget::new(limits(), Instant::now());
        check_eq!(
            expired.try_optional_read(|_child| Ok(())),
            Err(IndexError::ResourceLimited)
        );
        check_eq!(expired.first_denial(), Some(WorkBudgetDenial::Deadline));
        Ok(())
    }
}

quanta_index_contract::native_serde_struct!(WorkLimits {
    reads: u64,
    writes: u64,
    bytes: u64,
    mutations: u64,
});
