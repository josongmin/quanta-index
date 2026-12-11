//! Private Product materialization evidence. This row is never a published view.
//! The caller supplies the original Prepared claim, Product input references,
//! and materialized rows. The Catalog fences the attempt and issues the first
//! Q time and sequence.

pub use quanta_index_contract::PrivateProductCatalogRowsV1;
use quanta_index_contract::native_protocol::NATIVE_DSL_RUNTIME_CATALOG_MAX_BYTES_V1;
use quanta_index_core::index::{
    AttemptRef, Digest, IndexError, MemoryLease, MemoryLifetime, ObjectRef, OperationKey,
    OperationStatus, ViewRef, WorkBudget, WorkUsage,
};
use rusqlite::{Connection, OptionalExtension as _, Transaction, TransactionBehavior, params};

use super::{
    ObjectReadBudget, SqliteCatalog, attempt_ref, begin, cached_execute, capture_format,
    catalog_now_ms, check_attempt, digest, exactly_one, fields_digest, int, json_size,
    managed_install::PROTECT_ATTEMPT_OBJECT_SQL, object_key, operation_key, read_operation,
    reclaim, require_object, require_object_with_budget, sql, uint, workspace_key,
};

#[cfg(target_os = "linux")]
mod approval_input;
#[cfg(target_os = "linux")]
pub use approval_input::{PreparedProductApprovalOriginV1, PreparedProductApprovalOutboxV1};

const ROW_DOMAIN: &[u8] = b"qidx.native.private-product-observation.v1";
const PAYLOAD_DOMAIN: &[u8] = b"qidx.native.private-product-observation-payload.v1";
const COUNTER_DOMAIN: &[u8] = b"qidx.native.counter.v1";
const COUNTER: &str = "product_publisher_sequence";
const MAX_PAYLOAD_BYTES: i64 = NATIVE_DSL_RUNTIME_CATALOG_MAX_BYTES_V1 as i64;

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS native_private_product_observation_v1 (
    operation BLOB PRIMARY KEY NOT NULL,
    claim BLOB NOT NULL UNIQUE CHECK(typeof(claim)='blob' AND length(claim)=32),
    publisher_sequence INTEGER NOT NULL UNIQUE CHECK(publisher_sequence>0),
    payload BLOB NOT NULL CHECK(typeof(payload)='blob' AND length(payload)>0),
    row_digest BLOB NOT NULL CHECK(typeof(row_digest)='blob' AND length(row_digest)=32),
    FOREIGN KEY(operation) REFERENCES native_operation_v1(operation)
) WITHOUT ROWID;
";
pub(super) const SCHEMA_OBJECTS: &[(&str, &str, &str)] = &[(
    "table",
    "native_private_product_observation_v1",
    "native private Product observation",
)];

const VIEW_CUSTODY_DOMAIN: &[u8] = b"qidx.native.private-product.view-custody.v1";
pub(super) const VIEW_CUSTODY_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS native_private_product_view_root_v1 (
    workspace BLOB NOT NULL,
    epoch INTEGER NOT NULL CHECK(epoch>=0),
    sequence INTEGER NOT NULL CHECK(sequence>0),
    operation BLOB NOT NULL UNIQUE,
    object BLOB NOT NULL CHECK(typeof(object)='blob' AND length(object)=32),
    row_digest BLOB NOT NULL CHECK(typeof(row_digest)='blob' AND length(row_digest)=32),
    PRIMARY KEY(workspace,epoch,sequence),
    FOREIGN KEY(workspace,epoch,sequence) REFERENCES native_view_v1(workspace,epoch,sequence) ON DELETE CASCADE,
    FOREIGN KEY(operation) REFERENCES native_private_product_observation_v1(operation)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS native_private_product_view_root_by_object_v1
    ON native_private_product_view_root_v1(object);
";
pub(super) const VIEW_CUSTODY_OBJECTS: &[(&str, &str, &str)] = &[
    (
        "table",
        "native_private_product_view_root_v1",
        "native private Product view custody",
    ),
    (
        "index",
        "native_private_product_view_root_by_object_v1",
        "native private Product view root index",
    ),
];

pub(super) fn view_custody_schema_installed(connection: &Connection) -> Result<bool, IndexError> {
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
            params![VIEW_CUSTODY_OBJECTS[0].1],
            |row| row.get(0),
        )
        .map_err(|error| sql(&error))
}

pub(super) fn has_view_root_reference(
    connection: &Connection,
    object: ObjectRef,
    budget: &mut WorkBudget,
) -> Result<bool, IndexError> {
    budget.charge(WorkUsage {
        reads: 1,
        ..WorkUsage::default()
    })?;
    if !view_custody_schema_installed(connection)? {
        return Ok(false);
    }
    budget.charge(WorkUsage {
        reads: 1,
        bytes: 32,
        ..WorkUsage::default()
    })?;
    let object = object_key(object);
    super::cached_query_row(
        connection,
        "SELECT EXISTS(SELECT 1 FROM native_private_product_view_root_v1 WHERE object=?1)",
        params![&object],
        |row| row.get(0),
    )
    .map_err(|error| sql(&error))
}

pub(super) fn attach_view_root(
    connection: &Connection,
    view: ViewRef,
    operation: OperationKey,
    root: ObjectRef,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    if operation.workspace != view.workspace || operation.epoch != view.epoch {
        return Err(IndexError::DigestConflict);
    }
    let workspace = workspace_key(view.workspace)?;
    let operation = operation_key(operation)?;
    let object = object_key(root);
    let row_digest = fields_digest(VIEW_CUSTODY_DOMAIN, &(view, &operation, &object))?;
    budget.charge(WorkUsage {
        writes: 1,
        mutations: 1,
        bytes: u64::try_from(workspace.len() + operation.len() + object.len() + row_digest.len())
            .map_err(|_| IndexError::ResourceLimited)?,
        ..WorkUsage::default()
    })?;
    exactly_one(
        connection.execute(
            "INSERT INTO native_private_product_view_root_v1(workspace,epoch,sequence,operation,object,row_digest)
             VALUES (?1,?2,?3,?4,?5,?6)",
            params![&workspace, int(view.epoch)?, int(view.sequence)?, &operation, &object, &row_digest],
        ).map_err(|error| sql(&error))?,
        "attach private Product root to its published view",
    )
}

pub(super) fn retained_view_root(
    connection: &Connection,
    view: ViewRef,
    budget: &mut WorkBudget,
) -> Result<Option<ObjectRef>, IndexError> {
    read_retained_view_root(connection, view, budget).map(|retained| retained.map(|(_, root)| root))
}

pub(super) fn require_retained_view_root(
    connection: &Connection,
    view: ViewRef,
    operation: OperationKey,
    expected: ObjectRef,
    budget: &mut WorkBudget,
) -> Result<ObjectRef, IndexError> {
    match read_retained_view_root(connection, view, budget)? {
        Some((owner, root)) if owner == operation && root == expected => Ok(root),
        Some(_) => Err(IndexError::DigestConflict),
        None => Err(IndexError::SnapshotUnavailable),
    }
}

fn read_retained_view_root(
    connection: &Connection,
    view: ViewRef,
    budget: &mut WorkBudget,
) -> Result<Option<(OperationKey, ObjectRef)>, IndexError> {
    budget.charge(WorkUsage {
        reads: 1,
        ..WorkUsage::default()
    })?;
    if !view_custody_schema_installed(connection)? {
        return Ok(None);
    }
    let workspace = workspace_key(view.workspace)?;
    let max_key_bytes = super::max_operation_key_bytes()?;
    let max_row_bytes = workspace
        .len()
        .checked_add(max_key_bytes)
        .and_then(|length| length.checked_add(64))
        .ok_or(IndexError::ResourceLimited)?;
    budget.charge(WorkUsage {
        reads: 1,
        bytes: u64::try_from(max_row_bytes).map_err(|_| IndexError::ResourceLimited)?,
        ..WorkUsage::default()
    })?;
    let stored: Option<(Vec<u8>, [u8; 32], [u8; 32])> = connection
        .query_row(
            "SELECT CASE WHEN typeof(operation)='blob' AND length(operation) BETWEEN 1 AND ?4 THEN operation END,
                    CASE WHEN typeof(object)='blob' AND length(object)=32 THEN object END,
                    CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
             FROM native_private_product_view_root_v1
             WHERE workspace=?1 AND epoch=?2 AND sequence=?3",
            params![&workspace, int(view.epoch)?, int(view.sequence)?, i64::try_from(max_key_bytes).map_err(|_| IndexError::ResourceLimited)?],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|error| sql(&error))?;
    stored
        .map(|(operation, object, checksum)| {
            if checksum.as_slice()
                != fields_digest(VIEW_CUSTODY_DOMAIN, &(view, &operation, object.as_slice()))?
            {
                return Err(IndexError::DigestConflict);
            }
            let key = super::boot_record::decode_scanned_operation_key(&operation)?;
            if key.workspace != view.workspace || key.epoch != view.epoch {
                return Err(IndexError::DigestConflict);
            }
            Ok((key, ObjectRef(Digest(object))))
        })
        .transpose()
}

pub(super) fn schema_installed(connection: &Connection) -> Result<bool, IndexError> {
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
            params![SCHEMA_OBJECTS[0].1],
            |row| row.get(0),
        )
        .map_err(|error| sql(&error))
}

/// The caller's Product materializer has finished its four row families and
/// confirmed its private Structural root under this attempt's object custody.
/// The composition owner authenticates the Prepared claim before admission.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrivateProductObservationCandidateV1 {
    pub attempt: AttemptRef,
    pub immutable_request: ObjectRef,
    pub prepared_claim_digest: Digest,
    pub structural_input: ObjectRef,
    pub runtime_metadata_input: ObjectRef,
    pub structural_root: ObjectRef,
    pub rows: PrivateProductCatalogRowsV1,
}

/// Exact private row returned by first write and every matching reopen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrivateProductObservationV1 {
    pub attempt: AttemptRef,
    pub immutable_request: ObjectRef,
    pub prepared_claim_digest: Digest,
    /// Original Structural and RuntimeMetadata references, in that order.
    /// Pre-binding Published evidence has no such references.
    pub prepared_inputs: Option<(ObjectRef, ObjectRef)>,
    pub structural_root: ObjectRef,
    pub first_materialized_at_ms: u64,
    pub first_publisher_sequence: u64,
    pub rows: PrivateProductCatalogRowsV1,
}

impl PrivateProductObservationV1 {
    fn payload(&self) -> Result<impl serde::Serialize + '_, IndexError> {
        let (structural_input, runtime_metadata_input) =
            self.prepared_inputs.ok_or(IndexError::DigestConflict)?;
        Ok((
            self.attempt,
            self.immutable_request,
            self.prepared_claim_digest,
            structural_input,
            runtime_metadata_input,
            self.structural_root,
            self.first_materialized_at_ms,
            self.first_publisher_sequence,
            &self.rows,
        ))
    }

    fn from_payload(payload: &[u8], read: ObservationReadV1) -> Result<Self, IndexError> {
        let bound: Result<
            (
                AttemptRef,
                ObjectRef,
                Digest,
                ObjectRef,
                ObjectRef,
                ObjectRef,
                u64,
                u64,
                PrivateProductCatalogRowsV1,
            ),
            _,
        > = serde_json::from_slice(payload);
        let (
            attempt,
            immutable_request,
            prepared_claim_digest,
            prepared_inputs,
            structural_root,
            first_materialized_at_ms,
            first_publisher_sequence,
            rows,
        ) = match bound {
            Ok((attempt, request, claim, structural, metadata, root, time, sequence, rows))
                if valid_input_refs(structural, metadata) =>
            {
                (
                    attempt,
                    request,
                    claim,
                    Some((structural, metadata)),
                    root,
                    time,
                    sequence,
                    rows,
                )
            }
            Err(_) if matches!(read, ObservationReadV1::PublishedEvidence) => {
                let (attempt, request, claim, root, time, sequence, rows) =
                    serde_json::from_slice(payload).map_err(|_| IndexError::DigestConflict)?;
                (attempt, request, claim, None, root, time, sequence, rows)
            }
            _ => return Err(IndexError::DigestConflict),
        };
        Ok(Self {
            attempt,
            immutable_request,
            prepared_claim_digest,
            prepared_inputs,
            structural_root,
            first_materialized_at_ms,
            first_publisher_sequence,
            rows,
        })
    }

    fn matches_candidate(&self, candidate: &PrivateProductObservationCandidateV1) -> bool {
        self.attempt == candidate.attempt
            && self.immutable_request == candidate.immutable_request
            && self.prepared_claim_digest == candidate.prepared_claim_digest
            && self.prepared_inputs
                == Some((candidate.structural_input, candidate.runtime_metadata_input))
            && self.structural_root == candidate.structural_root
            && self.rows == candidate.rows
    }
}

fn valid_input_refs(structural: ObjectRef, runtime_metadata: ObjectRef) -> bool {
    let absent = ObjectRef(Digest([0; 32]));
    structural != absent && runtime_metadata != absent && structural != runtime_metadata
}

fn row_checksum(
    operation: &[u8],
    claim: &[u8],
    sequence: i64,
    payload: &[u8],
) -> Result<Vec<u8>, IndexError> {
    fields_digest(
        ROW_DOMAIN,
        &(operation, claim, sequence, digest(PAYLOAD_DOMAIN, payload)),
    )
}

#[cfg(test)]
pub(super) fn replace_fixture_payload_v1(
    connection: &Connection,
    observation: &PrivateProductObservationV1,
    read: ObservationReadV1,
) -> Result<(), IndexError> {
    let payload = match read {
        ObservationReadV1::Prepared => serde_json::to_vec(&observation.payload()?),
        ObservationReadV1::PublishedEvidence => serde_json::to_vec(&(
            observation.attempt,
            observation.immutable_request,
            observation.prepared_claim_digest,
            observation.structural_root,
            observation.first_materialized_at_ms,
            observation.first_publisher_sequence,
            &observation.rows,
        )),
    }
    .map_err(|error| IndexError::Storage(error.to_string()))?;
    let operation = operation_key(observation.attempt.operation)?;
    let sequence = int(observation.first_publisher_sequence)?;
    let row_digest = row_checksum(
        &operation,
        &observation.prepared_claim_digest.0,
        sequence,
        &payload,
    )?;
    exactly_one(
        connection.execute(
            "UPDATE native_private_product_observation_v1 SET payload=?1,row_digest=?2 WHERE operation=?3",
            params![payload, row_digest, operation],
        ).map_err(|error| sql(&error))?,
        "replace Product observation fixture payload",
    )
}

pub(super) enum ObservationReadV1 {
    Prepared,
    // The caller validates Published status before returning this evidence.
    PublishedEvidence,
}

struct AccountedProductObservationV1 {
    row: PrivateProductObservationV1,
    // Carry the decoder's payload-sized charge alongside the owned row.
    _memory: Option<MemoryLease>,
}

pub(super) fn read_row(
    connection: &Connection,
    operation: OperationKey,
    read: ObservationReadV1,
    budget: &mut WorkBudget,
) -> Result<Option<PrivateProductObservationV1>, IndexError> {
    read_row_accounted(connection, operation, read, budget)
        .map(|observed| observed.map(|accounted| accounted.row))
}

fn read_row_accounted(
    connection: &Connection,
    operation: OperationKey,
    read: ObservationReadV1,
    budget: &mut WorkBudget,
) -> Result<Option<AccountedProductObservationV1>, IndexError> {
    budget.charge(WorkUsage {
        reads: 1,
        ..WorkUsage::default()
    })?;
    let size: Option<Option<i64>> = connection
        .query_row(
            "SELECT CASE WHEN typeof(payload)='blob' THEN length(payload) END
         FROM native_private_product_observation_v1 WHERE operation=?1",
            params![operation_key(operation)?],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| sql(&error))?;
    let size = match size {
        None => return Ok(None),
        Some(Some(size)) => size,
        Some(None) => return Err(IndexError::DigestConflict),
    };
    if !(1..=MAX_PAYLOAD_BYTES).contains(&size) {
        return Err(IndexError::DigestConflict);
    }
    let size = uint(size)?;
    let memory = budget.reserve_memory(size, MemoryLifetime::Temporary)?;
    budget.charge(WorkUsage {
        reads: 1,
        bytes: size,
        ..WorkUsage::default()
    })?;
    let row: Option<(Option<Vec<u8>>, Option<i64>, Option<Vec<u8>>, Option<Vec<u8>>)> = connection
        .query_row(
            "SELECT CASE WHEN typeof(claim)='blob' AND length(claim)=32 THEN claim END,
                    CASE WHEN typeof(publisher_sequence)='integer' THEN publisher_sequence END,
                    CASE WHEN typeof(payload)='blob' THEN payload END,
                    CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
             FROM native_private_product_observation_v1 WHERE operation=?1",
            params![operation_key(operation)?],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .map_err(|error| sql(&error))?;
    let (claim, sequence, payload, row_digest) = match row {
        None => return Ok(None),
        Some((Some(claim), Some(sequence), Some(payload), Some(row_digest))) => {
            (claim, sequence, payload, row_digest)
        }
        Some(_) => return Err(IndexError::DigestConflict),
    };
    if payload.len() != usize::try_from(size).map_err(|_| IndexError::ResourceLimited)? {
        return Err(IndexError::DigestConflict);
    }
    if row_digest != row_checksum(&operation_key(operation)?, &claim, sequence, &payload)? {
        return Err(IndexError::DigestConflict);
    }
    let observed = PrivateProductObservationV1::from_payload(&payload, read)?;
    if observed.attempt.operation != operation
        || observed.prepared_claim_digest.0.as_slice() != claim
        || int(observed.first_publisher_sequence)? != sequence
        || observed.first_materialized_at_ms == 0
    {
        return Err(IndexError::DigestConflict);
    }
    Ok(Some(AccountedProductObservationV1 {
        row: observed,
        _memory: memory,
    }))
}

fn allocate_sequence(connection: &Connection) -> Result<u64, IndexError> {
    let seed = fields_digest(COUNTER_DOMAIN, &(COUNTER, 1_i64))?;
    let inserted = connection
        .execute(
            "INSERT OR IGNORE INTO native_counter_v1(name,next,row_digest) VALUES (?1,1,?2)",
            params![COUNTER, &seed],
        )
        .map_err(|error| sql(&error))?;
    if inserted > 1 {
        return Err(IndexError::DigestConflict);
    }
    let (next, digest): (i64, Option<Vec<u8>>) = connection
        .query_row(
            "SELECT CASE WHEN typeof(next)='integer' THEN next END,
                CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
         FROM native_counter_v1 WHERE name=?1",
            params![COUNTER],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|error| sql(&error))?;
    if next <= 0
        || digest.as_deref() != Some(fields_digest(COUNTER_DOMAIN, &(COUNTER, next))?.as_slice())
    {
        return Err(IndexError::DigestConflict);
    }
    let successor = next.checked_add(1).ok_or(IndexError::ResourceLimited)?;
    exactly_one(connection.execute(
        "UPDATE native_counter_v1 SET next=?1,row_digest=?2 WHERE name=?3 AND next=?4 AND row_digest=?5",
        params![successor, fields_digest(COUNTER_DOMAIN, &(COUNTER, successor))?, COUNTER, next, digest],
    ).map_err(|error| sql(&error))?, "advance Product publisher sequence")?;
    uint(next)
}

/// A first observation and its counter commit in the same transaction. A
/// missing or rewound allocator may never silently issue an earlier sequence.
pub(super) fn verify_sequence_watermark(connection: &Connection) -> Result<(), IndexError> {
    let installed = schema_installed(connection)?;
    if !installed {
        let issued: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM native_counter_v1 WHERE name=?1)",
                params![COUNTER],
                |row| row.get(0),
            )
            .map_err(|error| sql(&error))?;
        return if issued {
            Err(IndexError::DigestConflict)
        } else {
            Ok(())
        };
    }
    let maximum: Option<i64> = connection
        .query_row(
            "SELECT MAX(publisher_sequence) FROM native_private_product_observation_v1",
            [],
            |row| row.get(0),
        )
        .map_err(|error| sql(&error))?;
    let counter: Option<(Option<i64>, Option<Vec<u8>>)> = connection
        .query_row(
            "SELECT CASE WHEN typeof(next)='integer' THEN next END,
                    CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
             FROM native_counter_v1 WHERE name=?1",
            params![COUNTER],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|error| sql(&error))?;
    match (maximum, counter) {
        (None, None) => Ok(()),
        (Some(maximum), Some((Some(next), Some(digest))))
            if maximum > 0
                && maximum.checked_add(1) == Some(next)
                && digest == fields_digest(COUNTER_DOMAIN, &(COUNTER, next))? =>
        {
            Ok(())
        }
        _ => Err(IndexError::DigestConflict),
    }
}

fn has_attempt_root(
    connection: &Connection,
    attempt: AttemptRef,
    root: ObjectRef,
) -> Result<bool, IndexError> {
    let operation = operation_key(attempt.operation)?;
    let fence = int(attempt.fence)?;
    let object = object_key(root);
    let checksum: Option<Option<Vec<u8>>> = connection
        .query_row(
            "SELECT CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
             FROM native_attempt_object_v1
             WHERE operation_id=(SELECT operation_id FROM native_operation_v1 WHERE operation=?1)
               AND fence=?2 AND object=?3",
            params![&operation, fence, &object],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| sql(&error))?;
    match checksum {
        None => Ok(false),
        Some(Some(checksum))
            if checksum
                == fields_digest(
                    b"qidx.native.attemptobject.v1",
                    &(&operation, fence, &object),
                )? =>
        {
            Ok(true)
        }
        Some(_) => Err(IndexError::DigestConflict),
    }
}

fn require_attempt_root(
    connection: &Connection,
    attempt: AttemptRef,
    root: ObjectRef,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    budget.charge(WorkUsage {
        reads: 3,
        ..WorkUsage::default()
    })?;
    if !has_attempt_root(connection, attempt, root)? {
        return Err(IndexError::DigestConflict);
    }
    require_object_with_budget(
        connection,
        root,
        Some(ObjectReadBudget::WorkAndMemory(budget)),
    )
}

/// A first observation owns both immutable input graphs until the same attempt
/// is terminal. The enclosing write transaction rolls back the pair together.
fn retain_prepared_inputs(
    transaction: &Transaction<'_>,
    attempt: AttemptRef,
    (structural, runtime_metadata): (ObjectRef, ObjectRef),
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    for reference in [structural, runtime_metadata] {
        budget.checkpoint()?;
        budget.charge(WorkUsage {
            reads: 3,
            ..WorkUsage::default()
        })?;
        let pinned = has_attempt_root(transaction, attempt, reference)?;
        require_object_with_budget(
            transaction,
            reference,
            Some(ObjectReadBudget::WorkAndMemory(budget)),
        )?;
        if pinned {
            continue;
        }
        // Use the same confirmed-only reclaim adoption as ingress. Account
        // for the worst-case retiring-object cancellation and the new pin.
        budget.charge(WorkUsage {
            reads: 17,
            writes: 4,
            bytes: 2048,
            mutations: 4,
        })?;
        let operation = operation_key(attempt.operation)?;
        let fence = int(attempt.fence)?;
        let object = object_key(reference);
        let provisional: bool = transaction
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM native_object_install_v1 WHERE object=?1)",
                params![&object],
                |row| row.get(0),
            )
            .map_err(|error| sql(&error))?;
        if provisional {
            return Err(IndexError::SnapshotUnavailable);
        }
        reclaim::adopt(transaction, reference)?;
        let checksum = fields_digest(
            b"qidx.native.attemptobject.v1",
            &(&operation, fence, &object),
        )?;
        exactly_one(
            cached_execute(
                transaction,
                PROTECT_ATTEMPT_OBJECT_SQL,
                params![&operation, fence, &object, checksum],
            )
            .map_err(|error| sql(&error))?,
            "protect Prepared Product input",
        )?;
    }
    Ok(())
}

fn require_prepared_input_roots(
    connection: &Connection,
    observation: &PrivateProductObservationV1,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    let (structural, runtime_metadata) = observation
        .prepared_inputs
        .ok_or(IndexError::DigestConflict)?;
    require_attempt_root(connection, observation.attempt, structural, budget)?;
    require_attempt_root(connection, observation.attempt, runtime_metadata, budget)
}

/// The selected protected Source transition may only consume the first
/// materialization from its own live attempt and immutable request. The
/// Prepared claim is authenticated by the product's inherited lease before
/// this Catalog call; this check does not grant that approval itself.
pub(super) fn require_source_transition_observation_if_selected(
    catalog: &SqliteCatalog,
    connection: &Connection,
    attempt: AttemptRef,
    immutable_request: ObjectRef,
    approved: Option<&super::ApprovedPreparedSourceSealV1>,
    budget: &mut WorkBudget,
) -> Result<(Option<ObjectRef>, bool), IndexError> {
    budget.charge(WorkUsage {
        reads: 13,
        ..WorkUsage::default()
    })?;
    let (selected, view_custody, source_seals) =
        capture_format::source_publication_format(connection, &catalog.path)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
    if selected != schema_installed(connection)? {
        return Err(IndexError::DigestConflict);
    }
    if !selected {
        verify_sequence_watermark(connection)?;
        if approved.is_some() {
            return Err(IndexError::SnapshotUnavailable);
        }
        return Ok((None, false));
    }
    if !view_custody || !view_custody_schema_installed(connection)? {
        return Err(IndexError::SnapshotUnavailable);
    }
    if source_seals && approved.is_none() {
        return Err(IndexError::SnapshotUnavailable);
    }
    verify_sequence_watermark(connection)?;
    let observation = read_row(
        connection,
        attempt.operation,
        ObservationReadV1::Prepared,
        budget,
    )?
    .ok_or(IndexError::SnapshotUnavailable)?;
    if observation.attempt != attempt || observation.immutable_request != immutable_request {
        return Err(IndexError::DigestConflict);
    }
    if let Some(seal) = approved {
        seal.require_observation(&observation)?;
    }
    require_attempt_root(connection, attempt, observation.structural_root, budget)?;
    require_prepared_input_roots(connection, &observation, budget)?;
    Ok((Some(observation.structural_root), source_seals))
}

impl SqliteCatalog {
    /// Observe the durable Product selection on the already opened writer.
    /// Native startup uses this before admitting an unprotected listener.
    pub fn private_product_selected_v1(&self, budget: &mut WorkBudget) -> Result<bool, IndexError> {
        budget.charge(WorkUsage {
            reads: 2,
            ..WorkUsage::default()
        })?;
        let guard = self.lock_native_budget(budget)?;
        let selected = capture_format::private_product_enabled(&guard, &self.path)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
        if selected != schema_installed(&guard)? {
            return Err(IndexError::DigestConflict);
        }
        budget.checkpoint()?;
        Ok(selected)
    }

    /// Install the private Product format after protected Native startup has
    /// selected its provider and checked the Catalog Source policy. The caller
    /// holds the startup lease, maintenance funding and control grant.
    pub fn activate_private_product_observation_schema_v1(
        &self,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        self.activate_private_product_observation_schema_impl_v1(false, budget)
    }

    /// Commit the private Product schema and sealed Source writer selection in
    /// one Catalog transaction. A crash before the root marker cannot restart
    /// this Catalog with a Prepared-only writer.
    pub fn activate_private_product_observation_schema_with_source_seals_v1(
        &self,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        self.activate_private_product_observation_schema_impl_v1(true, budget)
    }

    fn activate_private_product_observation_schema_impl_v1(
        &self,
        seal_writer: bool,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        budget.charge(WorkUsage {
            reads: 22,
            writes: 4,
            bytes: u64::try_from(SCHEMA.len() + VIEW_CUSTODY_SCHEMA.len())
                .map_err(|_| IndexError::ResourceLimited)?,
            mutations: 4,
        })?;
        let mut guard = self.lock_native_budget(budget)?;
        let tx = begin(&mut guard)?;
        let (selected, view_selected, seals_selected) =
            capture_format::source_publication_format(&tx, &self.path)
                .map_err(|error| IndexError::Storage(error.to_string()))?;
        if seals_selected && !seal_writer {
            return Err(IndexError::SnapshotUnavailable);
        }
        let installed = schema_installed(&tx)?;
        if selected != installed {
            return Err(IndexError::DigestConflict);
        }
        if !installed {
            verify_sequence_watermark(&tx)?;
            tx.execute_batch(SCHEMA).map_err(|error| sql(&error))?;
        }
        crate::connection::verify_installed_schema_objects(&tx, &self.path, SCHEMA, SCHEMA_OBJECTS)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
        if view_selected != view_custody_schema_installed(&tx)? {
            return Err(IndexError::DigestConflict);
        }
        if !view_selected {
            // Observation-only roots cannot establish published view custody:
            // older releases could already have released the attempt's roots.
            // Keep the old format readable and require a fresh protected root
            // rather than deriving private custody from a legacy row.
            budget.charge(WorkUsage {
                reads: 1,
                ..WorkUsage::default()
            })?;
            let observed_before_custody: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM native_private_product_observation_v1)",
                    [],
                    |row| row.get(0),
                )
                .map_err(|error| sql(&error))?;
            if observed_before_custody {
                return Err(IndexError::Storage(
                    "private Product view custody cannot be inferred from an existing Observation-only root".into(),
                ));
            }
            tx.execute_batch(VIEW_CUSTODY_SCHEMA)
                .map_err(|error| sql(&error))?;
            capture_format::enable_private_product_view_custody(&tx, &self.path)
                .map_err(|error| IndexError::Storage(error.to_string()))?;
        }
        crate::connection::verify_installed_schema_objects(
            &tx,
            &self.path,
            VIEW_CUSTODY_SCHEMA,
            VIEW_CUSTODY_OBJECTS,
        )
        .map_err(|error| IndexError::Storage(error.to_string()))?;
        if seal_writer && !seals_selected {
            // The seal selector requires the Product custody stamp written
            // above. Recheck Source lineages under the same transaction so both
            // selections commit together, even when upgrading an empty root.
            super::source_seal::require_initial_source_lineages(&tx, budget)?;
            budget.charge(WorkUsage {
                writes: 3,
                mutations: 3,
                bytes: u64::try_from(
                    super::source_seal::SCHEMA.len() + super::source_seal::SCOPE_SCHEMA.len(),
                )
                .map_err(|_error| IndexError::ResourceLimited)?,
                ..WorkUsage::default()
            })?;
            capture_format::enable_published_source_seals(&tx, &self.path)
                .map_err(|error| IndexError::Storage(error.to_string()))?;
        } else if seal_writer {
            budget.charge(WorkUsage {
                reads: 1,
                ..WorkUsage::default()
            })?;
            if !super::source_seal::scope_schema_installed(&tx)? {
                capture_format::upgrade_published_source_scopes(&tx, &self.path, budget)?;
            }
        }
        verify_sequence_watermark(&tx)?;
        if !capture_format::private_product_enabled(&tx, &self.path)
            .map_err(|error| IndexError::Storage(error.to_string()))?
        {
            return Err(IndexError::DigestConflict);
        }
        budget.checkpoint()?;
        tx.commit().map_err(|error| sql(&error))?;
        Ok(())
    }

    /// Commit the first observation and both confirmed input roots together
    /// under the original attempt. An exact retry retains its time and sequence.
    pub fn record_private_product_observation_v1(
        &self,
        candidate: PrivateProductObservationCandidateV1,
        budget: &mut WorkBudget,
    ) -> Result<PrivateProductObservationV1, IndexError> {
        if candidate.prepared_claim_digest == Digest([0; 32])
            || candidate.structural_root == ObjectRef(Digest([0; 32]))
            || !valid_input_refs(candidate.structural_input, candidate.runtime_metadata_input)
        {
            return Err(IndexError::InvalidInput(
                "invalid private Product observation candidate".into(),
            ));
        }
        let mut guard = self.lock_native_budget(budget)?;
        let tx = begin(&mut guard)?;
        let operation = candidate.attempt.operation;
        let row = check_attempt(&tx, candidate.attempt)?;
        if row.immutable.request != candidate.immutable_request {
            return Err(IndexError::DigestConflict);
        }
        budget.charge(WorkUsage {
            reads: 6,
            ..WorkUsage::default()
        })?;
        let installed = schema_installed(&tx)?;
        let selected = capture_format::private_product_enabled(&tx, &self.path)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
        if installed != selected {
            return Err(IndexError::DigestConflict);
        }
        if !installed {
            verify_sequence_watermark(&tx)?;
            return Err(IndexError::Storage(
                "private Product observation schema has not been selected".into(),
            ));
        }
        let inputs = (candidate.structural_input, candidate.runtime_metadata_input);
        if let Some(first) = read_row(&tx, operation, ObservationReadV1::Prepared, budget)? {
            if !first.matches_candidate(&candidate) {
                return Err(IndexError::DigestConflict);
            }
            require_attempt_root(&tx, candidate.attempt, first.structural_root, budget)?;
            retain_prepared_inputs(&tx, candidate.attempt, inputs, budget)?;
            budget.checkpoint()?;
            tx.commit().map_err(|error| sql(&error))?;
            return Ok(first);
        }
        require_attempt_root(&tx, candidate.attempt, candidate.structural_root, budget)?;
        retain_prepared_inputs(&tx, candidate.attempt, inputs, budget)?;
        budget.charge(WorkUsage {
            writes: 4,
            mutations: 4,
            ..WorkUsage::default()
        })?;
        let materialized_at_ms = catalog_now_ms(&tx, self.clock.now_unix_ms())?;
        if materialized_at_ms == 0 {
            return Err(IndexError::DigestConflict);
        }
        let sequence = allocate_sequence(&tx)?;
        let observed = PrivateProductObservationV1 {
            attempt: candidate.attempt,
            immutable_request: candidate.immutable_request,
            prepared_claim_digest: candidate.prepared_claim_digest,
            prepared_inputs: Some(inputs),
            structural_root: candidate.structural_root,
            first_materialized_at_ms: materialized_at_ms,
            first_publisher_sequence: sequence,
            rows: candidate.rows,
        };
        let payload_value = observed.payload()?;
        let format_error =
            |error| IndexError::Storage(format!("encode private Product row: {error}"));
        let length = json_size::charged_json_len(
            &payload_value,
            usize::try_from(MAX_PAYLOAD_BYTES).map_err(|_| IndexError::ResourceLimited)?,
            budget,
            format_error,
        )?;
        let bytes = u64::try_from(length).map_err(|_| IndexError::ResourceLimited)?;
        let _memory = budget.reserve_memory(bytes, MemoryLifetime::Temporary)?;
        budget.charge(WorkUsage {
            bytes: bytes.checked_mul(2).ok_or(IndexError::ResourceLimited)?,
            ..WorkUsage::default()
        })?;
        let mut payload = Vec::new();
        payload
            .try_reserve_exact(length)
            .map_err(|_| IndexError::ResourceLimited)?;
        serde_json::to_writer(&mut payload, &payload_value).map_err(format_error)?;
        drop(payload_value);
        let operation_key = operation_key(operation)?;
        let claim = observed.prepared_claim_digest.0;
        exactly_one(tx.execute(
            "INSERT INTO native_private_product_observation_v1(operation,claim,publisher_sequence,payload,row_digest)
             VALUES (?1,?2,?3,?4,?5)",
            params![&operation_key, claim.as_slice(), int(sequence)?, &payload,
                row_checksum(&operation_key, claim.as_slice(), int(sequence)?, &payload)?],
        ).map_err(|error| sql(&error))?, "record private Product observation")?;
        budget.checkpoint()?;
        tx.commit().map_err(|error| sql(&error))?;
        Ok(observed)
    }

    /// Reopen the original evidence without granting publication authority.
    /// Pending evidence requires the Structural seal and both original input
    /// roots under the live attempt.
    pub fn read_private_product_observation_v1(
        &self,
        operation: OperationKey,
        immutable_request: ObjectRef,
        prepared_claim_digest: Digest,
        budget: &mut WorkBudget,
    ) -> Result<Option<PrivateProductObservationV1>, IndexError> {
        self.with_product_observation_v1(
            operation,
            ObservationReadV1::PublishedEvidence,
            TransactionBehavior::Deferred,
            budget,
            |connection, observed, budget| {
                let Some(row) = observed else {
                    return Ok(());
                };
                let operation_row =
                    read_operation(connection, operation)?.ok_or(IndexError::DigestConflict)?;
                if operation_row.immutable.request != immutable_request
                    || row.immutable_request != immutable_request
                    || row.prepared_claim_digest != prepared_claim_digest
                    || (row.prepared_inputs.is_none()
                        && !matches!(&operation_row.status, OperationStatus::Published(_)))
                {
                    return Err(IndexError::DigestConflict);
                }
                if let OperationStatus::Pending(attempt) = operation_row.status {
                    if row.attempt != attempt
                        || attempt != attempt_ref(operation, operation_row.fence)?
                    {
                        return Err(IndexError::DigestConflict);
                    }
                    require_attempt_root(connection, attempt, row.structural_root, budget)?;
                    require_prepared_input_roots(connection, row, budget)?;
                } else if let OperationStatus::Published(view) = operation_row.status {
                    if row.attempt != attempt_ref(operation, operation_row.fence)? {
                        return Err(IndexError::DigestConflict);
                    }
                    budget.charge(WorkUsage {
                        reads: 3,
                        ..WorkUsage::default()
                    })?;
                    if capture_format::private_product_view_custody_enabled(connection, &self.path)
                        .map_err(|error| IndexError::Storage(error.to_string()))?
                    {
                        match retained_view_root(connection, view, budget)? {
                            Some(root) if root == row.structural_root => {
                                budget.charge(WorkUsage {
                                    reads: 1,
                                    ..WorkUsage::default()
                                })?;
                                require_object(connection, root)?;
                            }
                            Some(_) => return Err(IndexError::DigestConflict),
                            None => return Err(IndexError::SnapshotUnavailable),
                        }
                    }
                }
                Ok(())
            },
        )
        .map(|observed| observed.map(|accounted| accounted.row))
    }

    /// Read the first Product row and require all three roots under the live
    /// attempt before seeking approval.
    pub fn read_pending_private_product_observation_v1(
        &self,
        attempt: AttemptRef,
        immutable_request: ObjectRef,
        prepared_claim_digest: Digest,
        prepared_inputs: (ObjectRef, ObjectRef),
        budget: &mut WorkBudget,
    ) -> Result<Option<PrivateProductObservationV1>, IndexError> {
        self.pending_product_observation_v1(
            attempt,
            immutable_request,
            prepared_claim_digest,
            prepared_inputs,
            PendingInputCustody::Verify,
            budget,
        )
        .map(|observed| observed.map(|accounted| accounted.row))
    }

    /// The live lease supplies both exact refs. Restore missing attempt pins
    /// only for an existing first row with exactly those original refs.
    pub fn reopen_pending_private_product_observation_v1(
        &self,
        attempt: AttemptRef,
        immutable_request: ObjectRef,
        prepared_claim_digest: Digest,
        prepared_inputs: (ObjectRef, ObjectRef),
        budget: &mut WorkBudget,
    ) -> Result<Option<PrivateProductObservationV1>, IndexError> {
        self.pending_product_observation_v1(
            attempt,
            immutable_request,
            prepared_claim_digest,
            prepared_inputs,
            PendingInputCustody::Restore,
            budget,
        )
        .map(|observed| observed.map(|accounted| accounted.row))
    }

    fn pending_product_observation_v1(
        &self,
        attempt: AttemptRef,
        immutable_request: ObjectRef,
        prepared_claim_digest: Digest,
        prepared_inputs: (ObjectRef, ObjectRef),
        custody: PendingInputCustody,
        budget: &mut WorkBudget,
    ) -> Result<Option<AccountedProductObservationV1>, IndexError> {
        let behavior = match custody {
            PendingInputCustody::Verify => TransactionBehavior::Deferred,
            PendingInputCustody::Restore => TransactionBehavior::Immediate,
        };
        self.with_product_observation_v1(
            attempt.operation,
            ObservationReadV1::Prepared,
            behavior,
            budget,
            |connection, observed, budget| {
                let operation = check_attempt(connection, attempt)?;
                if operation.immutable.request != immutable_request {
                    return Err(IndexError::FenceLost);
                }
                if let Some(row) = observed {
                    if row.attempt != attempt
                        || row.immutable_request != immutable_request
                        || row.prepared_claim_digest != prepared_claim_digest
                        || row.prepared_inputs != Some(prepared_inputs)
                    {
                        return Err(IndexError::FenceLost);
                    }
                    require_attempt_root(connection, attempt, row.structural_root, budget)?;
                    match custody {
                        PendingInputCustody::Verify => {
                            require_prepared_input_roots(connection, row, budget)?
                        }
                        PendingInputCustody::Restore => {
                            retain_prepared_inputs(connection, attempt, prepared_inputs, budget)?
                        }
                    }
                }
                Ok(())
            },
        )
    }

    fn with_product_observation_v1(
        &self,
        operation: OperationKey,
        read: ObservationReadV1,
        behavior: TransactionBehavior,
        budget: &mut WorkBudget,
        verify: impl FnOnce(
            &Transaction<'_>,
            Option<&PrivateProductObservationV1>,
            &mut WorkBudget,
        ) -> Result<(), IndexError>,
    ) -> Result<Option<AccountedProductObservationV1>, IndexError> {
        let mut guard = self.lock_native_budget(budget)?;
        let tx = guard
            .transaction_with_behavior(behavior)
            .map_err(|error| sql(&error))?;
        budget.charge(WorkUsage {
            reads: 6,
            ..WorkUsage::default()
        })?;
        let installed = schema_installed(&tx)?;
        let selected = capture_format::private_product_enabled(&tx, &self.path)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
        if installed != selected {
            return Err(IndexError::DigestConflict);
        }
        let observed = if installed {
            read_row_accounted(&tx, operation, read, budget)?
        } else {
            verify_sequence_watermark(&tx)?;
            None
        };
        verify(
            &tx,
            observed.as_ref().map(|accounted| &accounted.row),
            budget,
        )?;
        budget.checkpoint()?;
        tx.commit().map_err(|error| sql(&error))?;
        Ok(observed)
    }
}

#[derive(Clone, Copy)]
enum PendingInputCustody {
    Verify,
    Restore,
}

#[cfg(test)]
mod tests {
    use quanta_index_contract::{ManifestGeneration, RepoId, RevisionId};
    use std::{
        error::Error,
        time::{Duration, Instant},
    };

    use quanta_index_core::index::ports::{ObjectCustodyPort, OperationJournalPort};
    use quanta_index_core::index::{
        AttemptId, CollectionId, ProducerId, Refusal, RegisteredObject, SlotId, StreamId, TenantId,
        WorkLimits, WorkspaceKey, WorktreeId,
    };

    use super::*;

    fn operation() -> OperationKey {
        OperationKey {
            workspace: WorkspaceKey {
                tenant: TenantId([1; 16]),
                collection: CollectionId([2; 16]),
                worktree: WorktreeId([3; 16]),
                slot: SlotId([4; 16]),
            },
            epoch: 7,
            producer: ProducerId([5; 16]),
            stream: StreamId([6; 16]),
            stream_epoch: 1,
            sequence: 9,
        }
    }

    fn budget() -> WorkBudget {
        WorkBudget::new(
            WorkLimits {
                reads: 20,
                writes: 20,
                bytes: 1024 * 1024,
                mutations: 20,
            },
            Instant::now() + Duration::from_secs(10),
        )
    }

    fn product_rows() -> Result<PrivateProductCatalogRowsV1, Box<dyn Error>> {
        Ok(PrivateProductCatalogRowsV1 {
            repo_id: RepoId::new("repo-a")?,
            revision_id: RevisionId::new("rev-a")?,
            generation: ManifestGeneration::new(1),
            overlay_epoch_ms: 10,
            facet_entries: Vec::new(),
            snapshot_entries: Vec::new(),
            affected_entries: Vec::new(),
            invalidated_by_entries: Vec::new(),
        })
    }

    #[test]
    fn private_product_rows_require_each_family_and_refuse_extra_or_duplicate_fields()
    -> Result<(), Box<dyn Error>> {
        let rows = product_rows()?;
        let wire = serde_json::to_string(&rows)?;
        assert_eq!(
            serde_json::from_str::<PrivateProductCatalogRowsV1>(&wire)?,
            rows
        );
        let mut value: serde_json::Value = serde_json::from_str(&wire)?;
        let object = value
            .as_object_mut()
            .ok_or("private Product rows must be a map")?;
        let expected_fields = [
            "repo_id",
            "revision_id",
            "generation",
            "overlay_epoch_ms",
            "facet_entries",
            "snapshot_entries",
            "affected_entries",
            "invalidated_by_entries",
        ];
        assert_eq!(object.len(), expected_fields.len());
        for field in expected_fields {
            assert!(
                object.contains_key(field),
                "private Product rows omitted {field}"
            );
        }
        drop(object.insert("foreign".into(), serde_json::Value::Null));
        assert!(serde_json::from_value::<PrivateProductCatalogRowsV1>(value).is_err());
        let mut without_family: serde_json::Value = serde_json::from_str(&wire)?;
        let object = without_family
            .as_object_mut()
            .ok_or("private Product rows must be a map")?;
        assert!(object.remove("affected_entries").is_some());
        assert!(serde_json::from_value::<PrivateProductCatalogRowsV1>(without_family).is_err());
        let duplicate = wire.replacen(
            "\"overlay_epoch_ms\":10",
            "\"overlay_epoch_ms\":10,\"overlay_epoch_ms\":10",
            1,
        );
        assert_ne!(duplicate, wire);
        assert!(serde_json::from_str::<PrivateProductCatalogRowsV1>(&duplicate).is_err());
        Ok(())
    }

    #[test]
    fn ordinary_reopen_preserves_unselected_product_schema_and_capture_stamp()
    -> Result<(), Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        let first = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
        let direct = Connection::open(first.path())?;
        let stamp: Vec<u8> = direct.query_row(
            "SELECT row_digest FROM native_capture_format_v1 WHERE singleton=1",
            [],
            |row| row.get(0),
        )?;
        assert!(!schema_installed(&direct)?);
        drop(direct);
        drop(first);
        let reopened = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
        let direct = Connection::open(reopened.path())?;
        assert!(!schema_installed(&direct)?);
        assert_eq!(
            direct.query_row(
                "SELECT row_digest FROM native_capture_format_v1 WHERE singleton=1",
                [],
                |row| row.get::<_, Vec<u8>>(0),
            )?,
            stamp
        );
        Ok(())
    }

    #[test]
    fn selected_product_stamp_survives_reopen_without_root_sidecar() -> Result<(), Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        let catalog = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
        assert!(!catalog.private_product_selected_v1(&mut budget())?);
        catalog.activate_private_product_observation_schema_v1(
            &mut super::super::tests::admission_budget(),
        )?;
        assert!(catalog.private_product_selected_v1(&mut budget())?);
        drop(catalog);
        assert!(
            !root
                .path()
                .join(".native-source-precommit-required-v1")
                .exists()
        );
        let reopened = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
        assert!(reopened.private_product_selected_v1(&mut budget())?);
        let direct = Connection::open(reopened.path())?;
        direct.execute_batch("DROP INDEX native_private_product_view_root_by_object_v1")?;
        drop(reopened);
        let error = SqliteCatalog::open(root.path(), Duration::from_secs(1))
            .err()
            .ok_or("missing Product view root index was accepted")?;
        assert!(
            error
                .to_string()
                .contains("private Product view schema and capture commitment differ")
        );
        Ok(())
    }

    #[test]
    fn open_refuses_product_schema_without_selection_or_selection_without_schema()
    -> Result<(), Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        let catalog = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
        let direct = Connection::open(catalog.path())?;
        direct.execute_batch(SCHEMA)?;
        assert_eq!(
            catalog.activate_private_product_observation_schema_v1(
                &mut super::super::tests::admission_budget(),
            ),
            Err(IndexError::DigestConflict)
        );
        drop(catalog);
        let error = SqliteCatalog::open(root.path(), Duration::from_secs(1))
            .err()
            .ok_or("unselected private Product table was accepted")?;
        assert!(
            error
                .to_string()
                .contains("private Product schema and capture commitment differ")
        );
        direct.execute_batch("DROP TABLE native_private_product_observation_v1")?;
        let catalog = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
        catalog.activate_private_product_observation_schema_v1(
            &mut super::super::tests::admission_budget(),
        )?;
        drop(catalog);
        direct.execute_batch("DROP TABLE native_private_product_observation_v1")?;
        let error = SqliteCatalog::open(root.path(), Duration::from_secs(1))
            .err()
            .ok_or("selected private Product table loss was accepted")?;
        assert!(
            error
                .to_string()
                .contains("private Product schema and capture commitment differ")
        );
        Ok(())
    }

    #[test]
    fn quarantine_phase_changes_preserve_private_product_selection() -> Result<(), Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        let catalog = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
        catalog.activate_private_product_observation_schema_v1(
            &mut super::super::tests::admission_budget(),
        )?;
        let mut direct = Connection::open(catalog.path())?;
        let tx = direct.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        assert_eq!(
            capture_format::ensure_current_quarantine_schema(&tx, catalog.path())?,
            capture_format::QUARANTINE_SCHEMA_CURRENT
        );
        assert!(capture_format::private_product_enabled(
            &tx,
            catalog.path()
        )?);
        let _ = capture_format::mark_quarantine_fanout_pending(&tx, catalog.path())?;
        let pending = capture_format::pending_quarantine_fanout(&tx, catalog.path())?
            .ok_or("quarantine fanout did not enter pending phase")?;
        capture_format::stamp_quarantine_fanout(&tx, catalog.path(), &pending)?;
        assert!(capture_format::private_product_enabled(
            &tx,
            catalog.path()
        )?);
        tx.commit()?;
        drop(direct);
        drop(catalog);
        let reopened = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
        let direct = Connection::open(reopened.path())?;
        assert!(capture_format::private_product_enabled(
            &direct,
            reopened.path()
        )?);
        Ok(())
    }

    #[test]
    fn first_sequence_is_durable_and_row_reopens_exact_or_refuses_damage()
    -> Result<(), Box<dyn Error>> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            "PRAGMA foreign_keys=ON;
            CREATE TABLE native_operation_v1(operation BLOB UNIQUE NOT NULL);
            CREATE TABLE native_counter_v1(name TEXT PRIMARY KEY, next INTEGER, row_digest BLOB);",
        )?;
        db.execute_batch(SCHEMA)?;
        let operation = operation();
        let key = operation_key(operation)?;
        let _ = db.execute(
            "INSERT INTO native_operation_v1(operation) VALUES (?1)",
            params![&key],
        )?;
        let sequence = allocate_sequence(&db)?;
        assert_eq!(sequence, 1);
        let observed = PrivateProductObservationV1 {
            attempt: AttemptRef {
                operation,
                attempt: AttemptId([7; 16]),
                fence: 8,
            },
            immutable_request: ObjectRef(Digest([9; 32])),
            prepared_claim_digest: Digest([10; 32]),
            prepared_inputs: Some((ObjectRef(Digest([14; 32])), ObjectRef(Digest([15; 32])))),
            structural_root: ObjectRef(Digest([11; 32])),
            first_materialized_at_ms: 40,
            first_publisher_sequence: sequence,
            rows: product_rows()?,
        };
        let payload = serde_json::to_vec(&observed.payload()?)?;
        let claim = observed.prepared_claim_digest.0;
        let _ = db.execute(
            "INSERT INTO native_private_product_observation_v1(operation,claim,publisher_sequence,payload,row_digest)
             VALUES (?1,?2,?3,?4,?5)",
            params![&key, claim.as_slice(), int(sequence)?, &payload,
                row_checksum(&key, claim.as_slice(), int(sequence)?, &payload)?],
        )?;
        assert_eq!(
            read_row(&db, operation, ObservationReadV1::Prepared, &mut budget())?,
            Some(observed.clone())
        );
        let candidate = PrivateProductObservationCandidateV1 {
            attempt: observed.attempt,
            immutable_request: observed.immutable_request,
            prepared_claim_digest: observed.prepared_claim_digest,
            structural_input: ObjectRef(Digest([14; 32])),
            runtime_metadata_input: ObjectRef(Digest([15; 32])),
            structural_root: observed.structural_root,
            rows: product_rows()?,
        };
        assert!(observed.matches_candidate(&candidate));
        let mut foreign = candidate;
        foreign.prepared_claim_digest = Digest([12; 32]);
        assert!(!observed.matches_candidate(&foreign));
        foreign.prepared_claim_digest = observed.prepared_claim_digest;
        foreign.structural_root = ObjectRef(Digest([13; 32]));
        assert!(!observed.matches_candidate(&foreign));
        assert_eq!(allocate_sequence(&db)?, 2);
        let _ = db.execute(
            "UPDATE native_private_product_observation_v1 SET payload=zeroblob(length(payload))",
            [],
        )?;
        assert_eq!(
            read_row(
                &db,
                operation,
                ObservationReadV1::PublishedEvidence,
                &mut budget()
            ),
            Err(IndexError::DigestConflict)
        );
        replace_fixture_payload_v1(&db, &observed, ObservationReadV1::PublishedEvidence)?;
        assert_eq!(
            read_row(&db, operation, ObservationReadV1::Prepared, &mut budget()),
            Err(IndexError::DigestConflict)
        );
        assert_eq!(
            read_row(
                &db,
                operation,
                ObservationReadV1::PublishedEvidence,
                &mut budget()
            )?,
            Some(PrivateProductObservationV1 {
                prepared_inputs: None,
                ..observed
            })
        );
        db.execute_batch("DROP TABLE native_private_product_observation_v1")?;
        assert_eq!(
            verify_sequence_watermark(&db),
            Err(IndexError::DigestConflict)
        );
        Ok(())
    }

    #[test]
    fn populated_observation_only_root_stays_readable_without_inferred_view_custody()
    -> Result<(), Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        let (catalog, _) = super::super::tests::setup(root.path())?;
        let immutable = super::super::tests::operation(91, 92);
        let attempt = super::super::tests::admit_new(&catalog, immutable)?;
        let objects = [93, 95, 96]
            .map(|id| RegisteredObject::unscoped(ObjectRef(Digest([id; 32])), 1, Vec::new()));
        catalog.reserve_objects(attempt, &objects)?;
        catalog.register_objects(attempt, &objects)?;
        let [structural, structural_input, runtime_metadata_input] = objects;
        catalog.activate_private_product_observation_schema_v1(
            &mut super::super::tests::admission_budget(),
        )?;
        let observed = catalog.record_private_product_observation_v1(
            PrivateProductObservationCandidateV1 {
                attempt,
                immutable_request: immutable.request,
                prepared_claim_digest: Digest([94; 32]),
                structural_input: structural_input.reference,
                runtime_metadata_input: runtime_metadata_input.reference,
                structural_root: structural.reference,
                rows: product_rows()?,
            },
            &mut super::super::tests::admission_budget(),
        )?;
        let mut direct = Connection::open(catalog.path())?;
        let fixture = direct.transaction()?;
        fixture.execute_batch("DROP TABLE native_private_product_view_root_v1")?;
        capture_format::restore_observation_only_format_for_test(&fixture, catalog.path())?;
        fixture.commit()?;
        drop(catalog);

        let catalog = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
        assert!(matches!(
            catalog.activate_private_product_observation_schema_v1(
                &mut super::super::tests::admission_budget(),
            ),
            Err(IndexError::Storage(message)) if message.contains("cannot be inferred")
        ));
        assert!(!view_custody_schema_installed(&direct)?);
        assert_eq!(
            catalog.read_private_product_observation_v1(
                immutable.key,
                immutable.request,
                observed.prepared_claim_digest,
                &mut super::super::tests::admission_budget(),
            )?,
            Some(observed)
        );
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn prepared_approval_outbox_retains_first_observation_from_live_attempt()
    -> Result<(), Box<dyn Error>> {
        use std::{fs, os::unix::fs::PermissionsExt as _};

        let root = tempfile::tempdir()?;
        let outbox_path = root.path().canonicalize()?.join("approval-outbox");
        fs::create_dir(&outbox_path)?;
        fs::set_permissions(&outbox_path, fs::Permissions::from_mode(0o700))?;
        let scope = Digest([93; 32]);
        let outbox = PreparedProductApprovalOutboxV1::open_selected_directory_v1(
            outbox_path.clone(),
            scope,
            rustix::process::geteuid().as_raw(),
        )?;
        let (catalog, _) = super::super::tests::setup(root.path())?;
        let immutable = super::super::tests::operation(89, 90);
        let attempt = super::super::tests::admit_new(&catalog, immutable)?;
        let objects = [91, 95, 96]
            .map(|id| RegisteredObject::unscoped(ObjectRef(Digest([id; 32])), 1, Vec::new()));
        catalog.reserve_objects(attempt, &objects)?;
        catalog.register_objects(attempt, &objects)?;
        let [structural_root, structural_input, runtime_metadata] =
            objects.map(|object| object.reference);
        let prepared_claim_digest = Digest([92; 32]);
        let mut budget = super::super::tests::admission_budget();
        catalog.activate_private_product_observation_schema_v1(&mut budget)?;
        let first = catalog.record_private_product_observation_v1(
            PrivateProductObservationCandidateV1 {
                attempt,
                immutable_request: immutable.request,
                prepared_claim_digest,
                structural_input,
                runtime_metadata_input: runtime_metadata,
                structural_root,
                rows: product_rows()?,
            },
            &mut budget,
        )?;
        let reservation = serde_json::json!({
            "source_operation": attempt.operation,
            "repo_id": "repo-a",
            "revision_id": "rev-a",
            "generation": 1,
            "source_intent_digest": "3a".repeat(32),
            "predecessor_digest": "3b".repeat(32),
            "product_claim_digest": "5c".repeat(32),
        });
        let reservation_wire = serde_json::to_string(&reservation)?;
        let approvals = std::cell::Cell::new(0);
        let retain = |catalog: &SqliteCatalog, install_scope, runtime_metadata| {
            catalog.with_retained_prepared_product_approval_input_v1(
                &outbox,
                PreparedProductApprovalOriginV1 {
                    attempt,
                    immutable_request: immutable.request,
                    prepared_claim_digest,
                    prepared_inputs: (structural_input, runtime_metadata),
                    install_scope,
                    reservation: &reservation_wire,
                },
                &mut super::super::tests::admission_budget(),
                |observation, product_file, _budget| {
                    assert_eq!(observation, &first);
                    assert_eq!(
                        rustix::fs::fcntl_getfl(product_file)
                            .map_err(|error| IndexError::Storage(error.to_string()))?
                            .intersection(rustix::fs::OFlags::ACCMODE),
                        rustix::fs::OFlags::RDONLY,
                    );
                    approvals.set(approvals.get() + 1);
                    Ok(())
                },
            )
        };
        assert_eq!(
            retain(&catalog, Digest([94; 32]), runtime_metadata),
            Err(IndexError::FenceLost)
        );
        assert_eq!(
            retain(&catalog, scope, structural_root),
            Err(IndexError::FenceLost)
        );
        assert!(fs::read_dir(&outbox_path)?.next().is_none());
        retain(&catalog, scope, runtime_metadata)?;
        let files = fs::read_dir(outbox_path)?.collect::<Result<Vec<_>, _>>()?;
        assert_eq!(files.len(), 1);
        let path = files[0].path();
        let original = fs::read(&path)?;
        let event: serde_json::Value = serde_json::from_slice(&original)?;
        assert_eq!(
            event,
            serde_json::json!({
                "kind": "runtime-catalog-generation-materialized-v1",
                "install_scope": "5d".repeat(32),
                "reservation": reservation,
                "sequence": first.first_publisher_sequence,
                "materialized_at_ms": first.first_materialized_at_ms,
                "overlay_epoch_ms": first.rows.overlay_epoch_ms,
                "facet_entries": [],
                "snapshot_entries": [],
                "affected_entries": [],
                "invalidated_by_entries": [],
                "prepared_product_observation": {
                    "attempt": attempt,
                    "immutable_request": immutable.request,
                    "structural_root": structural_root,
                    "first_materialized_at_ms": first.first_materialized_at_ms,
                    "first_publisher_sequence": first.first_publisher_sequence,
                },
            })
        );
        drop(catalog);
        let reopened = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
        retain(&reopened, scope, runtime_metadata)?;
        let _terminal = reopened.refuse(attempt, Refusal::InvalidInput)?;
        assert_eq!(
            retain(&reopened, scope, runtime_metadata),
            Err(IndexError::FenceLost)
        );
        assert_eq!(fs::read(path)?, original);
        assert_eq!(approvals.get(), 2);
        Ok(())
    }

    #[test]
    fn stale_and_terminal_attempts_cannot_reissue_first_observation() -> Result<(), Box<dyn Error>>
    {
        let root = tempfile::tempdir()?;
        let (catalog, _) = super::super::tests::setup(root.path())?;
        let immutable = super::super::tests::operation(83, 84);
        let attempt = super::super::tests::admit_new(&catalog, immutable)?;
        let objects = [85, 87, 88]
            .map(|id| RegisteredObject::unscoped(ObjectRef(Digest([id; 32])), 1, Vec::new()));
        catalog.reserve_objects(attempt, &objects)?;
        catalog.register_objects(attempt, &objects)?;
        let [structural, structural_input, runtime_metadata_input] = objects;
        let candidate = PrivateProductObservationCandidateV1 {
            attempt,
            immutable_request: immutable.request,
            prepared_claim_digest: Digest([86; 32]),
            structural_input: structural_input.reference,
            runtime_metadata_input: runtime_metadata_input.reference,
            structural_root: structural.reference,
            rows: product_rows()?,
        };
        let direct = Connection::open(catalog.path())?;
        let before_stamp: Vec<u8> = direct.query_row(
            "SELECT row_digest FROM native_capture_format_v1 WHERE singleton=1",
            [],
            |row| row.get(0),
        )?;
        assert!(!schema_installed(&direct)?);
        assert_eq!(
            catalog.read_private_product_observation_v1(
                immutable.key,
                immutable.request,
                candidate.prepared_claim_digest,
                &mut super::super::tests::admission_budget(),
            )?,
            None
        );
        assert_eq!(
            catalog.record_private_product_observation_v1(
                candidate.clone(),
                &mut super::super::tests::admission_budget(),
            ),
            Err(IndexError::Storage(
                "private Product observation schema has not been selected".into()
            )),
        );
        assert!(!schema_installed(&direct)?);
        assert_eq!(
            direct.query_row(
                "SELECT row_digest FROM native_capture_format_v1 WHERE singleton=1",
                [],
                |row| row.get::<_, Vec<u8>>(0),
            )?,
            before_stamp
        );
        catalog.activate_private_product_observation_schema_v1(
            &mut super::super::tests::admission_budget(),
        )?;
        assert!(schema_installed(&direct)?);
        assert!(capture_format::private_product_enabled(
            &direct,
            catalog.path()
        )?);
        assert_ne!(
            direct.query_row(
                "SELECT row_digest FROM native_capture_format_v1 WHERE singleton=1",
                [],
                |row| row.get::<_, Vec<u8>>(0),
            )?,
            before_stamp
        );
        catalog.activate_private_product_observation_schema_v1(
            &mut super::super::tests::admission_budget(),
        )?;
        let first = catalog.record_private_product_observation_v1(
            candidate.clone(),
            &mut super::super::tests::admission_budget(),
        )?;
        assert_eq!(
            catalog.record_private_product_observation_v1(
                candidate.clone(),
                &mut super::super::tests::admission_budget(),
            )?,
            first
        );
        assert_eq!(
            catalog.claim_recovery(immutable.key, &super::super::tests::admission_budget()),
            Err(IndexError::Conflict)
        );
        assert_eq!(
            catalog.record_private_product_observation_v1(
                candidate.clone(),
                &mut super::super::tests::admission_budget(),
            ),
            Ok(first.clone()),
        );
        assert_eq!(
            catalog.read_private_product_observation_v1(
                immutable.key,
                immutable.request,
                first.prepared_claim_digest,
                &mut super::super::tests::admission_budget(),
            )?,
            Some(first.clone())
        );
        let _ = catalog.refuse(candidate.attempt, Refusal::InvalidInput)?;
        assert_eq!(
            catalog.record_private_product_observation_v1(
                candidate,
                &mut super::super::tests::admission_budget(),
            ),
            Err(IndexError::FenceLost),
        );
        assert_eq!(
            catalog.read_private_product_observation_v1(
                immutable.key,
                immutable.request,
                first.prepared_claim_digest,
                &mut super::super::tests::admission_budget(),
            )?,
            Some(first.clone())
        );
        drop(catalog);
        let reopened = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
        assert_eq!(
            reopened.read_private_product_observation_v1(
                immutable.key,
                immutable.request,
                first.prepared_claim_digest,
                &mut super::super::tests::admission_budget(),
            )?,
            Some(first)
        );
        Ok(())
    }
}
