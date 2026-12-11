//! Original-budget catalog side of a paired managed object installation.
use super::{
    ManagedRegistrationBits, SqliteCatalog, at_most_one, begin, bootstrap, cached_execute,
    canonical_object, check_attempt, confirmed_ingress_object, fields_digest, ingress_intent,
    object_install, object_key, operation_key, reclaim, register_confirmed_preflighted_children,
    registration_codec, require_intent_with_attempt_key, require_open_ingress,
    require_registered_edges, require_reserved_ingress_intent, require_reserved_intent, sql,
    try_insert_ingress_intent, try_insert_object_intent,
};
use quanta_index_core::diagnostic_trace::DiagnosticManagedInstallCensusKindV1;
use quanta_index_core::index::{
    AttemptRef, Digest, IndexError, MAX_RECLAIM_CHILDREN, ObjectInstallScope, ObjectRef,
    RegisteredObject, WorkBudget, WorkUsage,
};
use quanta_index_core::{
    DiagnosticHealthCodeV1, DiagnosticLaneV1, DiagnosticStageV1, DiagnosticTerminalV1,
    DiagnosticTraceErrorV1,
};
use rusqlite::{Connection, OptionalExtension as _, Transaction, params};

pub(super) const MAX_OBJECTS: usize = quanta_index_core::index::ports::MAX_OBJECT_INSTALL_BATCH;
pub(super) const PROTECT_ATTEMPT_OBJECT_SQL: &str = "INSERT OR IGNORE INTO native_attempt_object_v1(operation_id,fence,object,row_digest) VALUES ((SELECT operation_id FROM native_operation_v1 WHERE operation=?1),?2,?3,?4)";

// Retain the original conservative JSON work fee independently of the private
// registration storage codec, without allocating a throwaway JSON payload.
#[derive(Default)]
struct EncodedLength {
    bytes: u64,
    overflowed: bool,
}

impl std::io::Write for EncodedLength {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let length = u64::try_from(bytes.len()).map_err(|_error| {
            self.overflowed = true;
            std::io::Error::other("native catalog row length overflow")
        })?;
        self.bytes = self.bytes.checked_add(length).ok_or_else(|| {
            self.overflowed = true;
            std::io::Error::other("native catalog row length overflow")
        })?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn encoded_object_len(object: &RegisteredObject) -> Result<u64, IndexError> {
    let mut length = EncodedLength::default();
    if let Err(error) = serde_json::to_writer(&mut length, object) {
        return if length.overflowed {
            Err(IndexError::ResourceLimited)
        } else {
            Err(IndexError::Storage(format!(
                "encode native catalog row: {error}"
            )))
        };
    }
    Ok(length.bytes)
}

fn charge_object(
    budget: &mut WorkBudget,
    object: &RegisteredObject,
    confirming: bool,
    unique_registration: bool,
    scope: &ObjectInstallScope,
    omitted_reserved_adoptions: u64,
) -> Result<(), IndexError> {
    let payload_bytes = encoded_object_len(object)?;
    let edges =
        u64::try_from(object.children.len()).map_err(|_error| IndexError::ResourceLimited)?;
    // A unique managed confirmation consumes its exact current-transaction
    // registration proof. It removes one full metadata/edge recheck and the
    // provisional-existence probe, on both initial confirmation and replay.
    let (base_reads, edge_reads): (u64, u64) =
        if unique_registration && matches!(scope, ObjectInstallScope::Ingress(_)) {
            // The scoped receipt still checks its own checksum. Its registration
            // is bound by the same proof, removing another full row/edge recheck.
            // Retain the edge allowance conservatively for the remaining preflight.
            (16, 1)
        } else if unique_registration {
            (20, 1)
        } else {
            (32, 4)
        };
    // Its one metadata shape probe was fused with the guarded body read.
    // Unique confirmation consumes one authenticated fixed-field lifecycle row
    // through its combined confirm/queue transition. Generic confirmation and
    // child allowances retain their conservative envelopes.
    // Reservation saves both enqueue lifecycle SELECTs and the fresh
    // provisional/intent absence lookups. An existing slot pays its full validation and the extra
    // failed insertion probe before those reads (two units per collision).
    // Attempt counter reads are charged by their transaction-bound sequence;
    // Live rows restore the old allowance, so only omitted reads receive credit.
    let base_reads = if !confirming && !matches!(scope, ObjectInstallScope::Bootstrap(_)) {
        base_reads
            .checked_sub(if matches!(scope, ObjectInstallScope::Attempt(_)) {
                5
            } else {
                4
            })
            .ok_or(IndexError::ResourceLimited)?
    } else {
        base_reads
    };
    budget.charge(WorkUsage {
        reads: edges
            .checked_mul(edge_reads)
            .and_then(|v| v.checked_add(base_reads))
            .and_then(|v| {
                omitted_reserved_adoptions
                    .checked_mul(4)
                    .and_then(|c| v.checked_sub(c))
            })
            .ok_or(IndexError::ResourceLimited)?,
        writes: edges
            .checked_mul(2)
            .and_then(|v| v.checked_add(if confirming { 8 } else { 6 }))
            .ok_or(IndexError::ResourceLimited)?,
        bytes: payload_bytes
            .checked_mul(4)
            .and_then(|v| edges.checked_mul(256).and_then(|e| v.checked_add(e)))
            .ok_or(IndexError::ResourceLimited)?,
        mutations: edges
            .checked_mul(2)
            .and_then(|v| v.checked_add(if confirming { 8 } else { 6 }))
            .ok_or(IndexError::ResourceLimited)?,
    })
}

fn require_child_charged(
    connection: &Connection,
    reference: ObjectRef,
    budget: &mut WorkBudget,
    managed_bound: bool,
) -> Result<RegisteredObject, IndexError> {
    budget.charge(WorkUsage {
        reads: 1,
        ..WorkUsage::default()
    })?;
    let mut metadata_bytes = 0;
    let registration = object_install::read_metadata(
        connection,
        reference,
        object_install::MetadataLedger::Registered,
        || IndexError::CorruptObject("registered child metadata shape mismatch".into()),
        |bytes| {
            // The shape and body now share one row. Bill its bytes before
            // decoding, without a second SELECT or an intermediate Vec copy.
            budget.charge(WorkUsage {
                bytes,
                ..WorkUsage::default()
            })?;
            metadata_bytes = bytes;
            Ok(())
        },
    )?
    .ok_or_else(|| IndexError::CorruptObject("referenced child is not registered".into()))?;
    if registration.reference != reference
        || registration.children.len() > object_install::MAX_CHILDREN
    {
        return Err(IndexError::CorruptObject(
            "registered child metadata identity or bound mismatch".into(),
        ));
    }
    let edges =
        u64::try_from(registration.children.len()).map_err(|_error| IndexError::ResourceLimited)?;
    // Charge the complete edge validation and the child's reclaim adoption.
    // A managed bound proof pays the namespace read only if its watermark
    // changed; that final read is charged at the actual adoption boundary.
    // Namespace cardinality and binding authentication now share one read.
    // Attempt intent insertion does not revalidate the child's metadata.
    budget.charge(WorkUsage {
        reads: edges
            .checked_add(if managed_bound { 3 } else { 4 })
            .ok_or(IndexError::ResourceLimited)?,
        bytes: metadata_bytes
            .checked_add(edges.checked_mul(128).ok_or(IndexError::ResourceLimited)?)
            .ok_or(IndexError::ResourceLimited)?,
        ..WorkUsage::default()
    })?;
    require_registered_edges(connection, reference, &registration)?;
    Ok(registration)
}

/// An exact transaction-local data window, not registration authority. The
/// billing plan and completed preflight use separate instances and grants.
#[derive(Clone, Copy)]
struct ChildWindowCapacity {
    slots: usize,
    limit: usize,
}

enum ChildSlot {
    Present,
    Vacant(usize),
    Full,
}

struct ChildWindow {
    references: Vec<Option<ObjectRef>>,
    stored: usize,
    limit: usize,
    // The table dies before its original temporary reservation.
    _memory: Option<quanta_index_core::index::MemoryLease>,
}
impl ChildWindow {
    fn capacity(objects: &[RegisteredObject]) -> Result<ChildWindowCapacity, IndexError> {
        let total = objects.iter().try_fold(0_usize, |total, object| {
            total
                .checked_add(object.children.len())
                .ok_or(IndexError::ResourceLimited)
        })?;
        Self::capacity_for_children(total)
    }

    fn capacity_for_children(total: usize) -> Result<ChildWindowCapacity, IndexError> {
        if total <= 64 {
            return Ok(ChildWindowCapacity {
                slots: 64,
                limit: 64,
            });
        }
        let limit = total.clamp(64, MAX_RECLAIM_CHILDREN);
        let slots = limit
            .checked_mul(2)
            .and_then(usize::checked_next_power_of_two)
            .ok_or(IndexError::ResourceLimited)?;
        Ok(ChildWindowCapacity { slots, limit })
    }

    fn new(capacity: ChildWindowCapacity, budget: &WorkBudget) -> Result<Self, IndexError> {
        let bytes = capacity
            .slots
            .checked_mul(std::mem::size_of::<Option<ObjectRef>>())
            .ok_or(IndexError::ResourceLimited)?;
        let memory = budget.reserve_memory(
            u64::try_from(bytes).map_err(|_error| IndexError::ResourceLimited)?,
            quanta_index_core::index::MemoryLifetime::Temporary,
        )?;
        let mut references = Vec::new();
        references
            .try_reserve_exact(capacity.slots)
            .map_err(|_error| IndexError::ResourceLimited)?;
        references.resize(capacity.slots, None);
        Ok(Self {
            references,
            stored: 0,
            limit: capacity.limit,
            _memory: memory,
        })
    }

    fn start(&self, reference: ObjectRef) -> Result<usize, IndexError> {
        let bytes = &reference.0.0;
        let first: [u8; 8] = bytes
            .get(..8)
            .ok_or(IndexError::ResourceLimited)?
            .try_into()
            .map_err(|_error| IndexError::ResourceLimited)?;
        let last: [u8; 8] = bytes
            .get(24..32)
            .ok_or(IndexError::ResourceLimited)?
            .try_into()
            .map_err(|_error| IndexError::ResourceLimited)?;
        let hash = u64::from_be_bytes(first) ^ u64::from_be_bytes(last).rotate_left(17);
        let slots =
            u64::try_from(self.references.len()).map_err(|_error| IndexError::ResourceLimited)?;
        usize::try_from(hash.checked_rem(slots).ok_or(IndexError::ResourceLimited)?)
            .map_err(|_error| IndexError::ResourceLimited)
    }

    fn locate(&self, reference: ObjectRef) -> Result<ChildSlot, IndexError> {
        let start = self.start(reference)?;
        for probe in 0..self.references.len() {
            let slot = start
                .wrapping_add(probe)
                .checked_rem(self.references.len())
                .ok_or(IndexError::ResourceLimited)?;
            match self
                .references
                .get(slot)
                .ok_or(IndexError::ResourceLimited)?
            {
                Some(stored) if *stored == reference => return Ok(ChildSlot::Present),
                None => return Ok(ChildSlot::Vacant(slot)),
                Some(_) => {}
            }
        }
        Ok(ChildSlot::Full)
    }

    fn contains(&self, reference: ObjectRef) -> Result<bool, IndexError> {
        Ok(matches!(self.locate(reference)?, ChildSlot::Present))
    }

    fn remember(&mut self, reference: ObjectRef) -> Result<(), IndexError> {
        match self.locate(reference)? {
            ChildSlot::Present => return Ok(()),
            ChildSlot::Vacant(_) | ChildSlot::Full if self.stored == self.limit => {
                // Never evict a completed proof. A miss after saturation takes
                // the original full authentication path on every occurrence.
                return Ok(());
            }
            ChildSlot::Vacant(slot) => {
                *self
                    .references
                    .get_mut(slot)
                    .ok_or(IndexError::ResourceLimited)? = Some(reference);
                self.stored = self
                    .stored
                    .checked_add(1)
                    .ok_or(IndexError::ResourceLimited)?;
            }
            ChildSlot::Full => {
                return Err(IndexError::BackendViolation(
                    "child proof table filled early".into(),
                ));
            }
        }
        Ok(())
    }
}

fn protection_row_memory_bytes(count: usize) -> Result<u64, IndexError> {
    let row_bytes = std::mem::size_of::<(Vec<u8>, Vec<u8>)>()
        .checked_add(64)
        .ok_or(IndexError::ResourceLimited)?;
    let bytes = count
        .min(64)
        .checked_mul(row_bytes)
        .ok_or(IndexError::ResourceLimited)?;
    u64::try_from(bytes).map_err(|_error| IndexError::ResourceLimited)
}

/// Conservative peak of the two tracked temporary buffers in reserve,
/// confirmation, or a confirmed-to-next transaction. `SQLite` pager memory is
/// outside this `WorkBudget` contract.
pub(super) fn memory_bound(
    shape: quanta_index_core::index::ports::ObjectInstallMemoryShape,
) -> Result<quanta_index_core::index::MemoryCreditLimits, IndexError> {
    shape.validate()?;
    let capacity = ChildWindow::capacity_for_children(shape.maximum_total_children)?;
    let child_bytes = capacity
        .slots
        .checked_mul(std::mem::size_of::<Option<ObjectRef>>())
        .ok_or(IndexError::ResourceLimited)?;
    let child_bytes = u64::try_from(child_bytes).map_err(|_error| IndexError::ResourceLimited)?;
    let rows = protection_row_memory_bytes(shape.maximum_inputs)?;
    let total = child_bytes
        .checked_add(rows)
        .ok_or(IndexError::ResourceLimited)?;
    Ok(quanta_index_core::index::MemoryCreditLimits {
        temporary_data_bytes: total,
        retained_data_bytes: 0,
        max_live_temporary_leases: 2,
        max_live_retained_leases: 0,
    })
}

/// Completed metadata, complete edge-ledger and GC adoption checks borrowed
/// from one actual locked transaction.
///
/// Collisions probe by full reference; saturation repeats the original checks.
/// Nothing can serialize or carry this authority into another transaction.
struct AdoptedChildrenInTransaction<'tx, 'conn> {
    transaction: &'tx Transaction<'conn>,
    completed: Option<ChildWindow>,
    capacity: ChildWindowCapacity,
}
impl<'tx, 'conn> AdoptedChildrenInTransaction<'tx, 'conn> {
    fn new(
        transaction: &'tx Transaction<'conn>,
        capacity: ChildWindowCapacity,
    ) -> Result<Self, IndexError> {
        if transaction.is_autocommit() {
            return Err(IndexError::BackendViolation(
                "child preflight requires a transaction".into(),
            ));
        }
        Ok(Self {
            transaction,
            completed: None,
            capacity,
        })
    }
    fn require(
        &mut self,
        child: ObjectRef,
        budget: &mut WorkBudget,
        bound: Option<&mut reclaim::ManagedBoundNamespace<'_, '_>>,
    ) -> Result<(), IndexError> {
        budget.checkpoint()?;
        if let Some(completed) = self.completed.as_ref()
            && completed.contains(child)?
        {
            return Ok(());
        }
        if self.completed.is_none() {
            self.completed = Some(ChildWindow::new(self.capacity, budget)?);
        }
        let _registered = require_child_charged(self.transaction, child, budget, bound.is_some())?;
        if let Some(bound) = bound {
            bound.adopt_charged(child, budget)?;
        } else {
            reclaim::adopt(self.transaction, child)?;
        }
        // Failed, provisional, frozen or corrupt children never enter the window.
        self.completed
            .as_mut()
            .ok_or(IndexError::ResourceLimited)?
            .remember(child)?;
        budget.checkpoint()
    }
}

pub(super) struct PreflightedRegistrationChildren<'tx, 'conn> {
    transaction: &'tx Transaction<'conn>,
    objects: &'tx [RegisteredObject],
    unique: bool,
}

impl<'tx, 'conn> PreflightedRegistrationChildren<'tx, 'conn> {
    pub(super) fn is_unique(&self) -> bool {
        self.unique
    }

    pub(super) fn into_parts(self) -> (&'tx Transaction<'conn>, &'tx [RegisteredObject]) {
        (self.transaction, self.objects)
    }
}

/// Exact packet-prefix membership without heap allocation. This remains a
/// data hint; canonical and transaction-bound child checks retain authority.
struct InputPrefix {
    sorted: [ObjectRef; MAX_OBJECTS],
    len: usize,
}

impl InputPrefix {
    fn new() -> Self {
        Self {
            sorted: [ObjectRef(Digest([0; 32])); MAX_OBJECTS],
            len: 0,
        }
    }

    fn contains(&self, reference: ObjectRef) -> Result<bool, IndexError> {
        Ok(self
            .sorted
            .get(..self.len)
            .ok_or(IndexError::ResourceLimited)?
            .binary_search(&reference)
            .is_ok())
    }

    fn insert(&mut self, reference: ObjectRef) -> Result<bool, IndexError> {
        let position = match self
            .sorted
            .get(..self.len)
            .ok_or(IndexError::ResourceLimited)?
            .binary_search(&reference)
        {
            Ok(_prior) => return Ok(false),
            Err(position) => position,
        };
        let next = self.len.checked_add(1).ok_or(IndexError::ResourceLimited)?;
        let sorted = self
            .sorted
            .get_mut(..next)
            .ok_or(IndexError::ResourceLimited)?;
        sorted.copy_within(
            position..self.len,
            position.checked_add(1).ok_or(IndexError::ResourceLimited)?,
        );
        *sorted
            .get_mut(position)
            .ok_or(IndexError::ResourceLimited)? = reference;
        self.len = next;
        Ok(true)
    }
}

/// Exact inputs that completed registration and protection during this advance.
struct ProtectedAttemptInputs<'tx, 'conn> {
    transaction: &'tx Transaction<'conn>,
    attempt: AttemptRef,
    references: InputPrefix,
}

fn is_known_reservation_child(
    earlier: &InputPrefix,
    protected: Option<&InputPrefix>,
    child: ObjectRef,
) -> Result<bool, IndexError> {
    if earlier.contains(child)? {
        return Ok(true);
    }
    protected.map_or(Ok(false), |references| references.contains(child))
}

fn preflight_registration_children<'tx, 'conn>(
    transaction: &'tx Transaction<'conn>,
    objects: &'tx [RegisteredObject],
    capacity: ChildWindowCapacity,
    budget: &mut WorkBudget,
    mut bound: Option<&mut reclaim::ManagedBoundNamespace<'_, '_>>,
) -> Result<PreflightedRegistrationChildren<'tx, 'conn>, IndexError> {
    if transaction.is_autocommit() {
        return Err(IndexError::BackendViolation(
            "object confirmation requires a transaction".into(),
        ));
    }
    let mut adopted = AdoptedChildrenInTransaction::new(transaction, capacity)?;
    let mut earlier = InputPrefix::new();
    let mut unique = true;
    for object in objects {
        for child in &object.children {
            // Earlier input registrations are authenticated by the complete
            // same-transaction confirmation preflight. There is no SQL metadata
            // read or JSON decode here to bill a second time. Keep any existing
            // queue row through preflight; protected confirmation removes it.
            if earlier.contains(*child)? {
                reclaim::adopt_confirming_input(transaction, *child)?;
            } else {
                adopted.require(*child, budget, bound.as_deref_mut())?;
            }
        }
        unique &= earlier.insert(object.reference)?;
    }
    Ok(PreflightedRegistrationChildren {
        transaction,
        objects,
        unique,
    })
}

/// Attach an already confirmed exact registration to an open ingress.
/// No provisional intent, physical write, or new registration is permitted.
pub(super) fn adopt_registered_inputs(
    catalog: &SqliteCatalog,
    stage: quanta_index_core::index::IngressRef,
    objects: &[RegisteredObject],
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    if objects.len() > MAX_OBJECTS {
        return Err(IndexError::ResourceLimited);
    }
    budget.checkpoint()?;
    let mut guard = catalog.lock_native_budget(budget)?;
    let tx = begin(&mut guard)?;
    let operation = operation_key(stage.operation)?;
    budget.charge(WorkUsage {
        reads: 1,
        ..WorkUsage::default()
    })?;
    let ingress_size: Option<(i64, i64)> = tx
        .query_row(
            "SELECT length(payload),length(row_digest) FROM native_ingress_v1 WHERE operation=?1",
            params![&operation],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|error| sql(&error))?;
    if let Some((payload_size, digest_size)) = ingress_size {
        if !(1..=4096).contains(&payload_size) || digest_size != 32 {
            return Err(IndexError::Storage("ingress shape invalid".into()));
        }
        budget.charge(WorkUsage {
            reads: 1,
            bytes: u64::try_from(payload_size)
                .map_err(|_error| IndexError::ResourceLimited)?
                .checked_add(32)
                .ok_or(IndexError::ResourceLimited)?,
            ..WorkUsage::default()
        })?;
    }
    require_open_ingress(&tx, stage)?;
    let mut seen = InputPrefix::new();
    for object in objects {
        budget.checkpoint()?;
        if object.bytes == 0
            || object.bytes > object_install::MAX_OBJECT_BYTES
            || object.children.len() > object_install::MAX_CHILDREN
        {
            return Err(IndexError::ResourceLimited);
        }
        if object.children.contains(&object.reference) || !seen.insert(object.reference)? {
            return Err(IndexError::InvalidInput(
                "duplicate or self-referencing ingress adoption".into(),
            ));
        }
        let registered = require_child_charged(&tx, object.reference, budget, false)?;
        if registered != *object {
            return Err(IndexError::CorruptObject(
                "ingress adoption differs from confirmed registration".into(),
            ));
        }
        budget.charge(WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        })?;
        let provisional: i64 = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM native_object_install_v1 WHERE object=?1)",
                params![object_key(object.reference)],
                |row| row.get(0),
            )
            .map_err(|error| sql(&error))?;
        if provisional != 0 {
            return Err(IndexError::BackendViolation(
                "ingress adoption requires confirmed registration".into(),
            ));
        }
        // Charge the worst local Retiring cancellation (counter + row + dequeue)
        // and exact ingress-row insertion before mutating either table.
        budget.charge(WorkUsage {
            reads: 16,
            writes: 4,
            bytes: 2048,
            mutations: 4,
        })?;
        reclaim::adopt(&tx, object.reference)?;
        let key = object_key(object.reference);
        let expected = fields_digest(b"qidx.native.ingressobject.v1", &(&operation, &key))?;
        at_most_one(
            tx.execute(
                "INSERT OR IGNORE INTO native_ingress_object_v1(operation,object,row_digest) VALUES (?1,?2,?3)",
                params![&operation, &key, &expected],
            )
            .map_err(|error| sql(&error))?,
            "adopt confirmed ingress object",
        )?;
        let stored: Vec<u8> = tx
            .query_row(
                "SELECT row_digest FROM native_ingress_object_v1 WHERE operation=?1 AND object=?2",
                params![&operation, &key],
                |row| row.get(0),
            )
            .map_err(|error| sql(&error))?;
        if stored != expected {
            return Err(IndexError::Storage(
                "adopted ingress object digest mismatch".into(),
            ));
        }
    }
    budget.checkpoint()?;
    tx.commit().map_err(|error| sql(&error))?;
    drop(guard);
    Ok(())
}

/// Bound to the actual locked transaction and exact canonical input. No
/// reservation result or validation cache escapes to another transaction.
struct ReservedInTransaction<'tx, 'conn, 'input> {
    transaction: &'tx Transaction<'conn>,
    object: &'input RegisteredObject,
    payload: Vec<u8>,
}

fn reserve_charged<'tx, 'conn, 'input>(
    transaction: &'tx Transaction<'conn>,
    object: &'input RegisteredObject,
    budget: &mut WorkBudget,
) -> Result<ReservedInTransaction<'tx, 'conn, 'input>, IndexError> {
    let (write, payload) = object_install::try_reserve_new(transaction, object)?;
    if matches!(write, object_install::ReservationWrite::Existing) {
        budget.charge(WorkUsage {
            reads: 2,
            ..WorkUsage::default()
        })?;
        object_install::require_reserved(transaction, object)?;
    }
    Ok(ReservedInTransaction {
        transaction,
        object,
        payload,
    })
}

impl ReservedInTransaction<'_, '_, '_> {
    fn bind_attempt(
        self,
        attempt: quanta_index_core::index::AttemptRef,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        if !try_insert_object_intent(self.transaction, attempt, self.object, &self.payload)? {
            budget.charge(WorkUsage {
                reads: 2,
                ..WorkUsage::default()
            })?;
            require_reserved_intent(self.transaction, attempt, self.object, &self.payload)?;
        }
        Ok(())
    }

    fn bind_ingress(
        self,
        stage: quanta_index_core::index::IngressRef,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        if !try_insert_ingress_intent(
            self.transaction,
            stage.operation,
            self.object,
            &self.payload,
        )? {
            budget.charge(WorkUsage {
                reads: 2,
                ..WorkUsage::default()
            })?;
            require_reserved_ingress_intent(
                self.transaction,
                stage.operation,
                self.object,
                &self.payload,
            )?;
        }
        Ok(())
    }
}

fn reserve_ingress(
    connection: &Transaction<'_>,
    stage: quanta_index_core::index::IngressRef,
    objects: &[RegisteredObject],
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    require_open_ingress(connection, stage)?;
    let mut earlier = InputPrefix::new();
    for object in objects {
        budget.checkpoint()?;
        let canonical = object_install::checked_object(object)?;
        if !earlier.insert(canonical.reference)? {
            return Err(IndexError::InvalidInput(
                "duplicate ingress reservation".into(),
            ));
        }
        for child in &canonical.children {
            // An earlier input has durable ingress intent in this transaction.
            // No other writer can change its lifecycle here; external children
            // still need full adoption.
            if !earlier.contains(*child)? {
                let _registered = require_child_charged(connection, *child, budget, false)?;
                reclaim::adopt(connection, *child)?;
            }
        }
        reserve_charged(connection, &canonical, budget)?.bind_ingress(stage, budget)?;
        reclaim::reserve_protected(connection, canonical.reference)?;
    }
    Ok(())
}

fn confirm_ingress(
    connection: &Transaction<'_>,
    stage: quanta_index_core::index::IngressRef,
    objects: &[RegisteredObject],
    capacity: ChildWindowCapacity,
    budget: &mut WorkBudget,
) -> Result<ManagedRegistrationBits, IndexError> {
    require_open_ingress(connection, stage)?;
    let mut seen = InputPrefix::new();
    for object in objects {
        budget.checkpoint()?;
        if !seen.insert(object.reference)? {
            return Err(IndexError::InvalidInput(
                "duplicate ingress confirmation".into(),
            ));
        }
        if ingress_intent(connection, stage.operation, object)?
            != Some(registration_codec::encode(
                &object_install::checked_object(object)?,
            )?)
        {
            return Err(IndexError::BackendViolation(
                "ingress confirmation lacks matching allocation intent".into(),
            ));
        }
    }
    let proof = preflight_registration_children(connection, objects, capacity, budget, None)?;
    let (registered, newly_registered) = register_confirmed_preflighted_children(proof)?;
    let operation = operation_key(stage.operation)?;
    for object in objects {
        let key = object_key(object.reference);
        let changed = cached_execute(connection,
            "INSERT OR IGNORE INTO native_ingress_object_v1(operation,object,row_digest) VALUES (?1,?2,?3)",
            params![&operation,&key,fields_digest(b"qidx.native.ingressobject.v1", &(&operation,&key))?],
        ).map_err(|error| sql(&error))?;
        at_most_one(changed, "confirm managed ingress object")?;
        let confirmed = match registered.as_ref() {
            Some(proof) => proof.confirmed_ingress(stage.operation, object)?,
            None => confirmed_ingress_object(connection, stage.operation, object.reference)?,
        };
        if !confirmed {
            return Err(IndexError::Storage(
                "confirmed ingress object missing".into(),
            ));
        }
        reclaim::confirm_protected(connection, object.reference)?;
    }
    Ok(newly_registered)
}

fn reserve_attempt(
    connection: &Transaction<'_>,
    attempt: quanta_index_core::index::AttemptRef,
    objects: &[RegisteredObject],
    capacity: ChildWindowCapacity,
    protected: Option<&InputPrefix>,
    budget: &mut WorkBudget,
    bound: &mut reclaim::ManagedBoundNamespace<'_, '_>,
) -> Result<(), IndexError> {
    bound.require_transaction(connection)?;
    let (_operation, _adopted) = observe_sqlite(budget, 4, |budget| {
        let operation = check_attempt(connection, attempt)?;
        let mut adopted = AdoptedChildrenInTransaction::new(connection, capacity)?;
        // Complete child-first authentication before writing any input intent.
        let mut earlier = InputPrefix::new();
        for object in objects {
            budget.checkpoint()?;
            let canonical = object_install::checked_object(object)?;
            if !earlier.insert(canonical.reference)? {
                return Err(IndexError::InvalidInput(
                    "duplicate managed attempt reservation".into(),
                ));
            }
            for child in &canonical.children {
                if !is_known_reservation_child(&earlier, protected, *child)? {
                    adopted.require(*child, budget, Some(&mut *bound))?;
                }
            }
        }
        // Preserve the completed child proof through reservation writes.
        Ok((operation, adopted))
    })?;
    observe_sqlite(budget, 5, |budget| {
        // The locked transaction and exact input remain unchanged across spans.
        super::fence_counter::ReservationSequence::run(
            connection,
            objects.len(),
            budget,
            |fences, budget| {
                for object in objects {
                    let canonical = canonical_object(object)?;
                    reserve_charged(connection, &canonical, budget)?
                        .bind_attempt(attempt, budget)?;
                    reclaim::reserve_protected_sequenced(canonical.reference, fences, budget)?;
                }
                Ok(())
            },
        )
    })
}

fn confirm_attempt(
    connection: &Transaction<'_>,
    attempt: quanta_index_core::index::AttemptRef,
    objects: &[RegisteredObject],
    capacity: ChildWindowCapacity,
    budget: &mut WorkBudget,
    bound: &mut reclaim::ManagedBoundNamespace<'_, '_>,
) -> Result<ManagedRegistrationBits, IndexError> {
    bound.require_transaction(connection)?;
    let (attempt_key, proof) = observe_sqlite(budget, 6, |budget| {
        let _operation = check_attempt(connection, attempt)?;
        let mut attempt_key = None;
        for object in objects {
            budget.checkpoint()?;
            require_intent_with_attempt_key(connection, attempt, object, &mut attempt_key)?;
        }
        let proof =
            preflight_registration_children(connection, objects, capacity, budget, Some(bound))?;
        let attempt_key = attempt_key.ok_or_else(|| {
            IndexError::BackendViolation("managed confirmation attempt key missing".into())
        })?;
        Ok((attempt_key, proof))
    })?;
    let (_registered, newly_registered) = observe_sqlite(budget, 7, |_budget| {
        register_confirmed_preflighted_children(proof)
    })?;
    observe_sqlite(budget, 8, |budget| {
        let (operation, fence) = attempt_key;
        // Complete every protection write in a packet before its reclaim
        // transitions. The static statement is cached across all rows; the
        // surrounding transaction retains the original all-or-nothing outcome.
        for packet in objects.chunks(64) {
            budget.checkpoint()?;
            // Retain the original packet-wide key/digest preparation order:
            // all preparation checkpoints and digests precede the first SQL write.
            let _memory = budget.reserve_memory(
                protection_row_memory_bytes(packet.len())?,
                quanta_index_core::index::MemoryLifetime::Temporary,
            )?;
            let mut rows = Vec::new();
            rows.try_reserve_exact(packet.len())
                .map_err(|_error| IndexError::ResourceLimited)?;
            for object in packet {
                budget.checkpoint()?;
                let key = object_key(object.reference);
                let checksum =
                    fields_digest(b"qidx.native.attemptobject.v1", &(&operation, fence, &key))?;
                rows.push((key, checksum));
            }
            for (key, checksum) in &rows {
                let inserted = cached_execute(
                    connection,
                    PROTECT_ATTEMPT_OBJECT_SQL,
                    params![&operation, fence, key, checksum],
                )
                .map_err(|error| sql(&error))?;
                at_most_one(inserted, "protect attempt object")?;
            }
            for object in packet {
                budget.checkpoint()?;
                reclaim::confirm_protected(connection, object.reference)?;
            }
        }
        Ok(())
    })?;
    Ok(newly_registered)
}

/// Observe existing transaction work, never grant authority or change its result.
///
/// `SqliteWork` lanes:3 COMMIT,4 reservation preflight,5 reservation mutation,
/// 6 confirmation preflight,7 registration/transfer,8 protection/lifecycle.
/// Lane 9 observes the existing budgeted catalog lock; lane 10 observes `BEGIN`.
/// These are disjoint regions within one managed call, not additive with its
/// enclosing reserve/confirm span. Off does not start a diagnostic clock.
fn observe_sqlite<T>(
    budget: &mut WorkBudget,
    lane: u16,
    work: impl FnOnce(&mut WorkBudget) -> Result<T, IndexError>,
) -> Result<T, IndexError> {
    let span = budget.request().diagnostic_context().and_then(|context| {
        context
            .enter(DiagnosticStageV1::SqliteWork, DiagnosticLaneV1(lane))
            .map_or_else(
                |error| {
                    context.health(match error {
                        DiagnosticTraceErrorV1::SpanIdentityExhausted => {
                            DiagnosticHealthCodeV1::CounterOverflow
                        }
                        DiagnosticTraceErrorV1::ClockRegressed => {
                            DiagnosticHealthCodeV1::ClockRegressed
                        }
                        DiagnosticTraceErrorV1::ForeignCaptureSpan => {
                            DiagnosticHealthCodeV1::ForeignCaptureSpan
                        }
                        DiagnosticTraceErrorV1::MissingParentSpan => {
                            DiagnosticHealthCodeV1::MissingParentSpan
                        }
                    });
                    None
                },
                Some,
            )
    });
    let result = work(budget);
    if let Some(span) = span {
        let _finished = span.finish(DiagnosticTerminalV1::from_result(&result));
    }
    result
}

/// Report newly registered parents after commit. Child observations follow the
/// original input order; the diagnostic consumer deduplicates physical edges.
/// The selected request's managed confirm/advance span remains live here.
fn emit_catalog_census(
    budget: &WorkBudget,
    objects: &[RegisteredObject],
    newly_registered: &ManagedRegistrationBits,
) {
    let Some(context) = budget.request().diagnostic_context() else {
        return;
    };
    let mut registrations = 0_u64;
    let mut edges = 0_u64;
    for (index, object) in objects.iter().enumerate() {
        if newly_registered[index / 64] & (1_u64 << (index % 64)) == 0 {
            continue;
        }
        let Some(next_registrations) = registrations.checked_add(1) else {
            context.health(DiagnosticHealthCodeV1::CounterOverflow);
            return;
        };
        let Ok(children) = u64::try_from(object.children.len()) else {
            context.health(DiagnosticHealthCodeV1::CounterOverflow);
            return;
        };
        let Some(next_edges) = edges.checked_add(children) else {
            context.health(DiagnosticHealthCodeV1::CounterOverflow);
            return;
        };
        registrations = next_registrations;
        edges = next_edges;
    }
    context.managed_install_census_batch(
        DiagnosticManagedInstallCensusKindV1::CatalogRegistration,
        registrations,
    );
    context.managed_install_census_batch(DiagnosticManagedInstallCensusKindV1::CatalogEdge, edges);
    for (index, object) in objects.iter().enumerate() {
        if newly_registered[index / 64] & (1_u64 << (index % 64)) == 0 {
            continue;
        }
        context.managed_install_census_entry(
            DiagnosticManagedInstallCensusKindV1::CatalogRegistration,
            object.reference,
            None,
        );
        for child in &object.children {
            context.managed_install_census_entry(
                DiagnosticManagedInstallCensusKindV1::CatalogEdge,
                object.reference,
                Some(*child),
            );
        }
    }
}

pub(super) fn install(
    catalog: &SqliteCatalog,
    scope: ObjectInstallScope,
    objects: &[RegisteredObject],
    budget: &mut WorkBudget,
    confirming: bool,
) -> Result<(), IndexError> {
    if objects.is_empty() || objects.len() > MAX_OBJECTS {
        return Err(IndexError::ResourceLimited);
    }
    budget.checkpoint()?;
    let mut guard = observe_sqlite(budget, 9, |budget| catalog.lock_native_budget(budget))?;
    let tx = observe_sqlite(budget, 10, |_budget| begin(&mut guard))?;
    let newly_registered = install_in_transaction(&tx, scope, objects, budget, confirming, None)?;
    budget.checkpoint()?;
    // Retain the existing COMMIT-only scope and lane identity.
    observe_sqlite(budget, 3, |_budget| {
        tx.commit().map_err(|error| sql(&error))
    })?;
    drop(guard);
    if let Some(newly_registered) = newly_registered.as_ref() {
        emit_catalog_census(budget, objects, newly_registered);
    }
    Ok(())
}

/// Keep each original bounded phase and its fees, with one durable transition
/// between consecutive physical groups. Each `SQLite` transaction covers Catalog work.
pub(super) fn advance_attempt(
    catalog: &SqliteCatalog,
    attempt: AttemptRef,
    confirmed: &[RegisteredObject],
    next: &[RegisteredObject],
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    if confirmed.is_empty()
        || confirmed.len() > MAX_OBJECTS
        || next.is_empty()
        || next.len() > MAX_OBJECTS
    {
        return Err(IndexError::ResourceLimited);
    }
    budget.checkpoint()?;
    let mut guard = observe_sqlite(budget, 9, |budget| catalog.lock_native_budget(budget))?;
    let tx = observe_sqlite(budget, 10, |_budget| begin(&mut guard))?;
    let scope = ObjectInstallScope::Attempt(attempt);
    let newly_registered = install_in_transaction(&tx, scope, confirmed, budget, true, None)?;
    budget.checkpoint()?;
    let mut references = InputPrefix::new();
    for object in confirmed {
        budget.checkpoint()?;
        let _inserted = references.insert(object.reference)?;
    }
    // Successful confirmation authenticated each registration and its edges,
    // then protected its LIVE lifecycle and removed any reclaim queue row.
    let protected = ProtectedAttemptInputs {
        transaction: &tx,
        attempt,
        references,
    };
    let _reserved = install_in_transaction(&tx, scope, next, budget, false, Some(&protected))?;
    budget.checkpoint()?;
    observe_sqlite(budget, 3, |_budget| {
        tx.commit().map_err(|error| sql(&error))
    })?;
    drop(guard);
    if let Some(newly_registered) = newly_registered.as_ref() {
        emit_catalog_census(budget, confirmed, newly_registered);
    }
    Ok(())
}

fn install_in_transaction(
    tx: &Transaction<'_>,
    scope: ObjectInstallScope,
    objects: &[RegisteredObject],
    budget: &mut WorkBudget,
    confirming: bool,
    protected: Option<&ProtectedAttemptInputs<'_, '_>>,
) -> Result<Option<ManagedRegistrationBits>, IndexError> {
    if objects.is_empty() || objects.len() > MAX_OBJECTS {
        return Err(IndexError::ResourceLimited);
    }
    let protected = if let Some(proof) = protected {
        if confirming
            || !matches!(scope, ObjectInstallScope::Attempt(attempt) if proof.attempt == attempt)
            || !std::ptr::eq(proof.transaction, tx)
        {
            return Err(IndexError::BackendViolation(
                "protected inputs do not belong to this attempt reservation".into(),
            ));
        }
        Some(&proof.references)
    } else {
        None
    };
    budget.charge(WorkUsage {
        reads: 2,
        bytes: 256,
        ..WorkUsage::default()
    })?;
    let mut managed_bound = if matches!(scope, ObjectInstallScope::Attempt(_)) {
        Some(reclaim::ManagedBoundNamespace::new(tx)?)
    } else {
        reclaim::require_bound(tx)?;
        None
    };
    // Planning and actual child preflight must use one deterministic capacity
    // policy, or omitted-adoption work credits could exceed executed savings.
    let child_capacity = ChildWindow::capacity(objects)?;
    // This bounded, allocation-free check selects the same unique-input proof
    // path as the child preflight. Duplicate and bootstrap paths retain their
    // original confirmation checks and conservative admission.
    let unique_registration = confirming
        && !matches!(scope, ObjectInstallScope::Bootstrap(_))
        && objects.iter().enumerate().all(|(ordinal, object)| {
            objects
                .iter()
                .take(ordinal)
                .all(|prior| prior.reference != object.reference)
        });
    let attempt_reservation = !confirming && matches!(scope, ObjectInstallScope::Attempt(_));
    // Predict only actually omitted reservation adoptions. This data window is
    // destroyed before preflight; it is never a completed authentication proof.
    let mut planned: Option<ChildWindow> = None;
    let mut earlier_reserved = InputPrefix::new();
    for object in objects {
        // Only Attempt reservation queues every input after the full preflight.
        // Ingress queues incrementally and retains its original child adoption.
        let omitted_reserved_adoptions = if attempt_reservation {
            let mut count = 0_u64;
            for child in &object.children {
                budget.checkpoint()?;
                if is_known_reservation_child(&earlier_reserved, protected, *child)? {
                    count = count.checked_add(1).ok_or(IndexError::ResourceLimited)?;
                } else {
                    if planned.is_none() {
                        planned = Some(ChildWindow::new(child_capacity, budget)?);
                    }
                    let window = planned.as_mut().ok_or(IndexError::ResourceLimited)?;
                    if window.contains(*child)? {
                        count = count.checked_add(1).ok_or(IndexError::ResourceLimited)?;
                    } else {
                        window.remember(*child)?;
                    }
                }
            }
            let _new = earlier_reserved.insert(object.reference)?;
            count
        } else {
            0
        };
        charge_object(
            budget,
            object,
            confirming,
            unique_registration,
            &scope,
            omitted_reserved_adoptions,
        )?;
    }
    drop(planned);
    let newly_registered = match (scope, confirming) {
        (ObjectInstallScope::Ingress(stage), false) => {
            reserve_ingress(tx, stage, objects, budget)?;
            None
        }
        (ObjectInstallScope::Ingress(stage), true) => {
            Some(confirm_ingress(tx, stage, objects, child_capacity, budget)?)
        }
        (ObjectInstallScope::Attempt(attempt), false) => {
            reserve_attempt(
                tx,
                attempt,
                objects,
                child_capacity,
                protected,
                budget,
                managed_bound.as_mut().ok_or_else(|| {
                    IndexError::BackendViolation("managed namespace proof absent".into())
                })?,
            )?;
            None
        }
        (ObjectInstallScope::Attempt(attempt), true) => Some(confirm_attempt(
            tx,
            attempt,
            objects,
            child_capacity,
            budget,
            managed_bound.as_mut().ok_or_else(|| {
                IndexError::BackendViolation("managed namespace proof absent".into())
            })?,
        )?),
        (ObjectInstallScope::Bootstrap(stage), false) => {
            let [object] = objects else {
                return Err(IndexError::InvalidInput(
                    "bootstrap object batch must contain one profile".into(),
                ));
            };
            bootstrap::reserve_bootstrap_tx(tx, stage, object)?;
            reclaim::reserve_object(tx, object.reference)?;
            let _queued = reclaim::enqueue(tx, object.reference)?;
            None
        }
        (ObjectInstallScope::Bootstrap(stage), true) => {
            let [object] = objects else {
                return Err(IndexError::InvalidInput(
                    "bootstrap object batch must contain one profile".into(),
                ));
            };
            bootstrap::confirm_bootstrap_tx(tx, stage, object)?;
            reclaim::confirm_object(tx, object.reference)?;
            let _queued = reclaim::enqueue(tx, object.reference)?;
            None
        }
    };
    Ok(newly_registered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use quanta_index_core::RequestBudgetV1;
    use quanta_index_core::index::{
        BootstrapRef, CollectionId, Digest, SlotId, TenantId, WorkLimits, WorkspaceKey, WorktreeId,
    };
    use std::time::Duration;

    #[test]
    fn managed_install_bound_covers_actual_child_and_row_grants() -> Result<(), IndexError> {
        for (count, children) in [(1, 0), (64, 64), (65, 4096), (256, 8192)] {
            let shape = quanta_index_core::index::ports::ObjectInstallMemoryShape {
                maximum_inputs: count,
                maximum_total_payload_bytes: count,
                maximum_payload_bytes: 1,
                maximum_total_children: children,
            };
            let bound = memory_bound(shape)?;
            let capacity = ChildWindow::capacity_for_children(children)?;
            let child_bytes = capacity
                .slots
                .checked_mul(std::mem::size_of::<Option<ObjectRef>>())
                .ok_or(IndexError::ResourceLimited)?;
            let actual = u64::try_from(child_bytes)
                .map_err(|_error| IndexError::ResourceLimited)?
                .checked_add(protection_row_memory_bytes(count)?)
                .ok_or(IndexError::ResourceLimited)?;
            if bound.temporary_data_bytes < actual || bound.max_live_temporary_leases != 2 {
                return Err(IndexError::BackendViolation(
                    "managed install memory bound omits the actual temporary grants".into(),
                ));
            }
        }
        Ok(())
    }

    fn budget(bytes: u64) -> WorkBudget {
        WorkBudget::with_request(
            WorkLimits {
                reads: u64::MAX,
                writes: u64::MAX,
                bytes,
                mutations: u64::MAX,
            },
            RequestBudgetV1::for_duration(Duration::from_secs(30)),
        )
    }

    fn object(children: usize, bytes: u64) -> Result<RegisteredObject, IndexError> {
        let children = (0..children)
            .map(|index| {
                let mut digest = [0_u8; 32];
                digest
                    .get_mut(..8)
                    .ok_or(IndexError::ResourceLimited)?
                    .copy_from_slice(
                        &u64::try_from(index)
                            .map_err(|_error| IndexError::ResourceLimited)?
                            .to_be_bytes(),
                    );
                Ok(ObjectRef(Digest(digest)))
            })
            .collect::<Result<Vec<_>, IndexError>>()?;
        Ok(RegisteredObject::unscoped(
            ObjectRef(Digest([255; 32])),
            bytes,
            children,
        ))
    }

    fn check_window(condition: bool, reason: &str) -> Result<(), IndexError> {
        if condition {
            Ok(())
        } else {
            Err(IndexError::BackendViolation(reason.into()))
        }
    }

    #[test]
    fn exact_child_window_retains_full_proofs_and_rechecks_after_saturation()
    -> Result<(), IndexError> {
        // Each input respects the 4096-child immutable wire bound. Their
        // combined 4097 occurrences exercise the transaction-window cap.
        let parent = object(4096, 131_089)?;
        let first = *parent.children.first().ok_or(IndexError::ResourceLimited)?;
        let mut collision = first;
        *collision
            .0
            .0
            .get_mut(8)
            .ok_or(IndexError::ResourceLimited)? = 1;
        let second = RegisteredObject::unscoped(ObjectRef(Digest([254; 32])), 49, vec![collision]);
        let capacity = ChildWindow::capacity(&[parent.clone(), second])?;
        check_window(
            capacity.slots == 8192,
            "large child table slot bound differs",
        )?;
        check_window(capacity.limit == 4096, "large child proof bound differs")?;
        let mut window = ChildWindow::new(capacity, &budget(u64::MAX))?;
        for reference in parent.children.iter().take(4095) {
            window.remember(*reference)?;
        }
        // Same hash start, different full identity: both must remain present.
        window.remember(collision)?;
        check_window(window.stored == 4096, "large child table was not full")?;
        check_window(window.contains(first)?, "collision displaced first proof")?;
        check_window(
            window.contains(collision)?,
            "collision proof was not retained",
        )?;
        let extra = *parent.children.last().ok_or(IndexError::ResourceLimited)?;
        check_window(
            !window.contains(extra)?,
            "unstored child appeared before insert",
        )?;
        window.remember(extra)?;
        check_window(
            !window.contains(extra)?,
            "full table retained an extra child",
        )?;
        for reference in parent.children.iter().take(4095) {
            check_window(window.contains(*reference)?, "full table lost an old proof")?;
        }
        check_window(
            window.contains(collision)?,
            "full table lost collision proof",
        )?;

        let small = object(64, 2065)?;
        let capacity = ChildWindow::capacity(std::slice::from_ref(&small))?;
        check_window(capacity.slots == 64, "small child table slot bound differs")?;
        check_window(capacity.limit == 64, "small child proof bound differs")?;
        let mut window = ChildWindow::new(capacity, &budget(u64::MAX))?;
        for reference in &small.children {
            window.remember(*reference)?;
        }
        let extra = ObjectRef(Digest([238; 32]));
        check_window(
            !window.contains(extra)?,
            "small table contains foreign child",
        )?;
        window.remember(extra)?;
        check_window(
            !window.contains(extra)?,
            "small full table retained extra child",
        )?;
        check_window(
            window.contains(*small.children.first().ok_or(IndexError::ResourceLimited)?)?,
            "small full table lost first proof",
        )?;
        check_window(
            window.contains(*small.children.last().ok_or(IndexError::ResourceLimited)?)?,
            "small full table lost last proof",
        )?;
        Ok(())
    }

    fn scope(reference: ObjectRef) -> ObjectInstallScope {
        ObjectInstallScope::Bootstrap(BootstrapRef {
            workspace: WorkspaceKey {
                tenant: TenantId([1; 16]),
                collection: CollectionId([2; 16]),
                worktree: WorktreeId([3; 16]),
                slot: SlotId([4; 16]),
            },
            epoch: 1,
            fence: 1,
            profile: reference,
        })
    }

    #[test]
    fn charged_json_census_matches_canonical_bytes_and_original_fee() -> Result<(), IndexError> {
        for children in [0_usize, 1, 64, 4096] {
            for bytes in [0_u64, u64::MAX] {
                let object = object(children, bytes)?;
                let canonical = super::super::encode(&object)?;
                let length =
                    u64::try_from(canonical.len()).map_err(|_error| IndexError::ResourceLimited)?;
                if encoded_object_len(&object)? != length {
                    return Err(IndexError::BackendViolation(
                        "managed object JSON census differs from canonical bytes".into(),
                    ));
                }
                let edges =
                    u64::try_from(children).map_err(|_error| IndexError::ResourceLimited)?;
                for confirming in [false, true] {
                    let mut funded = budget(u64::MAX);
                    charge_object(
                        &mut funded,
                        &object,
                        confirming,
                        false,
                        &scope(object.reference),
                        0,
                    )?;
                    let expected = WorkUsage {
                        reads: edges
                            .checked_mul(4)
                            .and_then(|value| value.checked_add(32))
                            .ok_or(IndexError::ResourceLimited)?,
                        writes: edges
                            .checked_mul(2)
                            .and_then(|value| value.checked_add(if confirming { 8 } else { 6 }))
                            .ok_or(IndexError::ResourceLimited)?,
                        bytes: length
                            .checked_mul(4)
                            .and_then(|value| {
                                edges
                                    .checked_mul(256)
                                    .and_then(|edges| value.checked_add(edges))
                            })
                            .ok_or(IndexError::ResourceLimited)?,
                        mutations: edges
                            .checked_mul(2)
                            .and_then(|value| value.checked_add(if confirming { 8 } else { 6 }))
                            .ok_or(IndexError::ResourceLimited)?,
                    };
                    if funded.usage() != expected {
                        return Err(IndexError::BackendViolation(
                            "managed object fee differs from original formula".into(),
                        ));
                    }
                    let mut denied = budget(
                        expected
                            .bytes
                            .checked_sub(1)
                            .ok_or(IndexError::ResourceLimited)?,
                    );
                    if charge_object(
                        &mut denied,
                        &object,
                        confirming,
                        false,
                        &scope(object.reference),
                        0,
                    ) != Err(IndexError::ResourceLimited)
                        || denied.usage() != WorkUsage::default()
                    {
                        return Err(IndexError::BackendViolation(
                            "managed object denied fee changed usage".into(),
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn counting_writer_rejects_overflow_without_wrapping() -> Result<(), IndexError> {
        let mut length = EncodedLength {
            bytes: u64::MAX,
            overflowed: false,
        };
        if std::io::Write::write(&mut length, b"x").is_ok()
            || !length.overflowed
            || length.bytes != u64::MAX
        {
            return Err(IndexError::BackendViolation(
                "managed object JSON census wrapped".into(),
            ));
        }
        Ok(())
    }
}
