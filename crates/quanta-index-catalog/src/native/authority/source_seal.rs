//! Original Source seal custody bound to a Published operation.

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};
use std::sync::OnceLock;

use quanta_index_contract::{
    index::MAX_NATIVE_PROTECTED_SNAPSHOT_BYTES_V1,
    native_protocol::{
        NATIVE_DSL_RUNTIME_CATALOG_MAX_BYTES_V1, NativePublishedSourceHistoryV1,
        NativePublishedSourceSealV1, NativeSourceHistoryEvidenceV1,
    },
};
use quanta_index_core::index::{
    CatalogView, Digest, IndexError, MemoryLease, MemoryLifetime, ObjectRef, OperationKey,
    OperationStatus, PreparedPublication, SourceOperationMode, WorkActionSet, WorkBudget,
    WorkUsage,
};
use rusqlite::{Connection, OptionalExtension as _, Transaction, TransactionBehavior, params};

use crate::{NativePreparedSourceSealRoleV1, NativeSourceSealCommitBindingV1, SqliteCatalog};

use super::{
    OperationRow, attempt_ref, cached_query_row,
    capture_format::{self, SourceSealFormat},
    decode, digest, encode, exactly_one, fields_digest, int, operation_key,
    private_product_observation::{self, PrivateProductObservationV1},
    read_operation_with_budget, sql, uint, widest_operation_key, workspace_key,
};

const ROW_DOMAIN: &[u8] = b"qidx.native.published-source-seal.v1";
const SCOPE_FENCE_DOMAIN: &[u8] = b"qidx.native.published-source-scope-fence.v1";
const SCOPE_FENCE_NEXT: i64 = 2;
const MAX_PAYLOAD: i64 = 16_384;
// Four fixed-width Workspace IDs and the outer workspace and epoch fields.
const MAX_SCOPE_PREFIX_BYTES: usize = 512;
pub(super) const MAX_SCOPE_FENCE_CURSOR_BYTES: usize = MAX_SCOPE_PREFIX_BYTES + 8;
pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS native_published_source_seal_v1 (
    operation BLOB PRIMARY KEY NOT NULL,
    payload BLOB NOT NULL CHECK(typeof(payload)='blob' AND length(payload) BETWEEN 1 AND 16384),
    row_digest BLOB NOT NULL CHECK(typeof(row_digest)='blob' AND length(row_digest)=32),
    FOREIGN KEY(operation) REFERENCES native_private_product_observation_v1(operation)
) WITHOUT ROWID;
";
pub(super) const OBJECTS: &[(&str, &str, &str)] = &[(
    "table",
    "native_published_source_seal_v1",
    "native published Source seal",
)];

pub(super) const SCOPE_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS native_published_source_scope_v1 (
    workspace BLOB NOT NULL CHECK(typeof(workspace)='blob' AND length(workspace) BETWEEN 1 AND 4096),
    epoch INTEGER NOT NULL CHECK(typeof(epoch)='integer' AND epoch>=0),
    PRIMARY KEY(workspace,epoch)
) WITHOUT ROWID;
";
pub(super) const SCOPE_OBJECTS: &[(&str, &str, &str)] = &[(
    "table",
    "native_published_source_scope_v1",
    "native Published Source scope",
)];

impl super::SqliteCatalog {
    /// Admit the configured writer against the authenticated Catalog format.
    /// Before choosing seals for the first time, verify every current Source
    /// lineage can begin with an InitialFull.
    pub fn require_source_seal_startup_v1(
        &self,
        seal_writer: bool,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        budget.charge(WorkUsage {
            reads: 5,
            ..WorkUsage::default()
        })?;
        let guard = self.lock_native_budget(budget)?;
        let (_, _, selected) = capture_format::source_publication_format(&guard, &self.path)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
        match (selected != SourceSealFormat::Absent, seal_writer) {
            (true, false) => return Err(IndexError::SnapshotUnavailable),
            (false, true) => require_initial_source_lineages(&guard, budget)?,
            _ => {}
        }
        budget.checkpoint()
    }
}

pub(super) fn require_initial_source_lineages(
    connection: &Connection,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    let mut statement = connection
        .prepare(
            "SELECT CASE WHEN typeof(workspace)='blob' AND length(workspace) BETWEEN 1 AND 4096
                         THEN workspace END FROM native_workspace_v1 ORDER BY workspace",
        )
        .map_err(|error| sql(&error))?;
    let mut rows = statement.query([]).map_err(|error| sql(&error))?;
    while let Some(row) = rows.next().map_err(|error| sql(&error))? {
        budget.charge(WorkUsage {
            reads: 3,
            bytes: 4096 + 2 * super::MAX_VIEW_PAYLOAD_BYTES as u64,
            ..WorkUsage::default()
        })?;
        let key = super::view_blob(row, 0, 1, 4096, "invalid Source startup workspace key")?;
        let workspace = decode(key)?;
        if super::workspace_key(workspace)?.as_slice() != key {
            return Err(IndexError::DigestConflict);
        }
        let view = super::current_view_by_key(connection, workspace, key)?
            .ok_or(IndexError::DigestConflict)?;
        let predecessor = super::publication_request_custody::certified_source_predecessor(
            connection, &view, budget,
        )?;
        if predecessor.is_some() {
            return Err(IndexError::RebuildRequired);
        }
        require_empty_source_predecessor(&view)?;
    }
    Ok(())
}

/// The original approval and Source seal from the installed Prepared owner.
/// The caller must authenticate both under the held lease before passing this
/// value to the Catalog. The Catalog independently checks the Q reservation
/// and first Product observation in its publication transaction.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApprovedPreparedSourceSealV1 {
    pub binding: NativeSourceSealCommitBindingV1,
    pub input_context_digest: Digest,
    pub writer_pointer: Digest,
    pub staged_snapshot: Digest,
    pub structural_root: ObjectRef,
    pub first_materialized_at_ms: u64,
    pub first_publisher_sequence: u64,
    pub original_approval_artifact: String,
    pub original_approval_digest: Digest,
    pub history: Option<NativeSourceHistoryEvidenceV1>,
}
quanta_index_contract::native_serde_struct!(ApprovedPreparedSourceSealV1 {
    binding: NativeSourceSealCommitBindingV1,
    input_context_digest: Digest,
    writer_pointer: Digest,
    staged_snapshot: Digest,
    structural_root: ObjectRef,
    first_materialized_at_ms: u64,
    first_publisher_sequence: u64,
    original_approval_artifact: String,
    original_approval_digest: Digest,
    history: Option<NativeSourceHistoryEvidenceV1> = optional_tail
});

impl ApprovedPreparedSourceSealV1 {
    fn require_shape(&self) -> Result<(), IndexError> {
        let binding = self.binding;
        if !(NativePublishedSourceSealV1 {
            binding,
            input_context_digest: self.input_context_digest,
            staged_snapshot: self.staged_snapshot,
        })
        .matches_request_v1(binding.attempt.operation, binding.immutable_request)
            || self.first_materialized_at_ms == 0
            || self.first_publisher_sequence == 0
            || self.original_approval_artifact.trim().is_empty()
            || self.original_approval_artifact.len() > 256
            || [
                self.writer_pointer,
                self.structural_root.0,
                self.original_approval_digest,
            ]
            .contains(&Digest([0; 32]))
        {
            return Err(IndexError::FenceLost);
        }
        if self
            .history
            .as_ref()
            .is_some_and(|history| !history.is_valid_v1())
        {
            return Err(IndexError::FenceLost);
        }
        Ok(())
    }

    pub(super) fn require_publication(
        &self,
        publication: &PreparedPublication,
    ) -> Result<(), IndexError> {
        self.require_shape()?;
        let binding = self.binding;
        if publication.attempt != binding.attempt
            || publication.expected != binding.prior_view
            || publication.expected_source != Some(binding.prior_source)
            || publication.next.identity != binding.published_view
            || publication.next.source != binding.published_source
            || matches!(publication.source_mode, SourceOperationMode::Unchanged)
            || publication.complete_work.is_some()
            || publication.source_events.is_empty()
            || !publication.projection_events.is_empty()
        {
            return Err(IndexError::FenceLost);
        }
        Ok(())
    }

    pub(super) fn require_observation(
        &self,
        observed: &PrivateProductObservationV1,
    ) -> Result<(), IndexError> {
        let binding = self.binding;
        if binding.attempt != observed.attempt
            || binding.immutable_request != observed.immutable_request
            || binding.prepared_claim_digest != observed.prepared_claim_digest
            || self.structural_root != observed.structural_root
            || self.first_materialized_at_ms != observed.first_materialized_at_ms
            || self.first_publisher_sequence != observed.first_publisher_sequence
        {
            return Err(IndexError::FenceLost);
        }
        Ok(())
    }
}

struct StoredSeal {
    approved: ApprovedPreparedSourceSealV1,
    work_actions: WorkActionSet,
    _decoded_memory: Option<MemoryLease>,
}

pub(super) fn schema_installed(connection: &Connection) -> Result<bool, IndexError> {
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
            params![OBJECTS[0].1],
            |row| row.get(0),
        )
        .map_err(|error| sql(&error))
}

pub(super) fn scope_schema_installed(connection: &Connection) -> Result<bool, IndexError> {
    cached_query_row(
        connection,
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
        params![SCOPE_OBJECTS[0].1],
        |row| row.get(0),
    )
    .map_err(|error| sql(&error))
}

fn retain_scope(
    connection: &Connection,
    key: OperationKey,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    let workspace = workspace_key(key.workspace)?;
    budget.charge(WorkUsage {
        writes: 1,
        mutations: 1,
        bytes: u64::try_from(workspace.len()).map_err(|_error| IndexError::ResourceLimited)?,
        ..WorkUsage::default()
    })?;
    let epoch = int(key.epoch)?;
    let _inserted = connection
        .execute(
            "INSERT INTO native_published_source_scope_v1(workspace,epoch) VALUES (?1,?2)
         ON CONFLICT(workspace,epoch) DO NOTHING",
            params![&workspace, epoch],
        )
        .map_err(|error| sql(&error))?;
    Ok(())
}

fn scope_fence_name(workspace: &[u8], epoch: i64) -> Result<String, IndexError> {
    let mut key = [0; MAX_SCOPE_PREFIX_BYTES];
    let length = write_scope_prefix(&mut key, workspace, epoch)?;
    let prefix = "published_source_scope_fence_v1/";
    let mut name = String::with_capacity(prefix.len() + 64);
    name.push_str(prefix);
    for byte in digest(SCOPE_FENCE_DOMAIN, &key[..length]) {
        write!(&mut name, "{byte:02x}").map_err(|_error| IndexError::DigestConflict)?;
    }
    Ok(name)
}

pub(super) fn retain_scope_fence(
    connection: &Connection,
    workspace: &[u8],
    epoch: i64,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    budget.charge(WorkUsage {
        reads: 1,
        writes: 1,
        mutations: 1,
        bytes: 512,
    })?;
    let name = scope_fence_name(workspace, epoch)?;
    // Advancing the fence from 1 to 2 records a protected publication scope.
    // It belongs to the Catalog counter ledger and outlives view and seal rows.
    let checksum = fields_digest(b"qidx.native.counter.v1", &(&name, SCOPE_FENCE_NEXT))?;
    let inserted = connection
        .execute(
            "INSERT INTO native_counter_v1(name,next,row_digest) VALUES (?1,?2,?3)
             ON CONFLICT(name) DO NOTHING",
            params![&name, SCOPE_FENCE_NEXT, &checksum],
        )
        .map_err(|error| sql(&error))?;
    if inserted == 0 && !scope_fence_exists(connection, &name)? {
        return Err(IndexError::DigestConflict);
    }
    Ok(())
}

fn scope_fence_exists(connection: &Connection, name: &str) -> Result<bool, IndexError> {
    let row: Option<(i64, [u8; 32])> = cached_query_row(
        connection,
        "SELECT CASE WHEN typeof(next)='integer' THEN next END,
                CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32
                     THEN row_digest END
         FROM native_counter_v1 WHERE name=?1",
        params![name],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
    .map_err(|error| sql(&error))?;
    let Some((next, checksum)) = row else {
        return Ok(false);
    };
    let expected = fields_digest(b"qidx.native.counter.v1", &(name, next))?;
    if next != SCOPE_FENCE_NEXT || checksum.as_slice() != expected.as_slice() {
        return Err(IndexError::DigestConflict);
    }
    Ok(true)
}

pub(super) fn has_scope_fence(
    connection: &Connection,
    workspace: &[u8],
    epoch: i64,
) -> Result<bool, IndexError> {
    scope_fence_exists(connection, &scope_fence_name(workspace, epoch)?)
}

#[derive(Clone, Copy)]
pub(super) enum SourceScopeOperationEvidence {
    Seals,
    History,
}

pub(super) fn populate_scope_operation_page(
    connection: &Connection,
    cursor: &[u8],
    evidence: SourceScopeOperationEvidence,
    budget: &mut WorkBudget,
) -> Result<Option<Vec<u8>>, IndexError> {
    const PAGE_ROWS: i64 = 64;
    let maximum = super::max_operation_key_bytes()?;
    let maximum_sql = i64::try_from(maximum).map_err(|_error| IndexError::ResourceLimited)?;
    let key_bytes = u64::try_from(maximum).map_err(|_error| IndexError::ResourceLimited)?;
    // Include the operation, seal, Product observation, and both workspace keys.
    let next_row = WorkUsage {
        reads: 8,
        writes: 1,
        mutations: 1,
        bytes: key_bytes
            + MAX_NATIVE_PROTECTED_SNAPSHOT_BYTES_V1 as u64
            + MAX_PAYLOAD as u64
            + u64::from(NATIVE_DSL_RUNTIME_CATALOG_MAX_BYTES_V1)
            + 2 * 4096
            + 64
            + 512,
    };
    // The initial page includes malformed keys that sort before every BLOB.
    let table = match evidence {
        SourceScopeOperationEvidence::Seals => "native_published_source_seal_v1",
        SourceScopeOperationEvidence::History => "native_operation_v1",
    };
    let after_cursor = if cursor.is_empty() {
        ""
    } else {
        "WHERE operation>?3"
    };
    let mut statement = connection
        .prepare(&format!(
            "SELECT CASE WHEN typeof(operation)='blob' AND length(operation) BETWEEN 1 AND ?1
                     THEN operation END
             FROM {table} {after_cursor} ORDER BY operation LIMIT ?2"
        ))
        .map_err(|error| sql(&error))?;
    let mut rows = if cursor.is_empty() {
        statement.query(params![maximum_sql, PAGE_ROWS])
    } else {
        statement.query(params![maximum_sql, PAGE_ROWS, cursor])
    }
    .map_err(|error| sql(&error))?;
    let mut prior_scope = None;
    let mut last = Vec::new();
    // Always try the first row with measured charges. After progress, stop
    // before another row could exhaust the request and roll the page back.
    while last.is_empty() || budget.can_charge(next_row) {
        let Some(row) = rows.next().map_err(|error| sql(&error))? else {
            break;
        };
        budget.charge(WorkUsage {
            reads: 1,
            bytes: key_bytes,
            ..WorkUsage::default()
        })?;
        let encoded = super::view_blob(row, 0, 1, maximum, "invalid seal operation key")?;
        let key: OperationKey = decode(encoded)?;
        if operation_key(key)? != encoded {
            return Err(IndexError::DigestConflict);
        }
        let scope = (key.workspace, key.epoch);
        let protects_scope = super::boot_record::with_publication_custody_operation(
            connection,
            key,
            budget,
            |row, budget| match evidence {
                SourceScopeOperationEvidence::Seals => {
                    let seal = read(connection, row, budget)?;
                    verify_product_readback(connection, &seal, budget)?;
                    Ok(true)
                }
                SourceScopeOperationEvidence::History => {
                    Ok(matches!(row.status, OperationStatus::Published(_))
                        && row.immutable.source_mode != SourceOperationMode::Unchanged)
                }
            },
        )?;
        if protects_scope && prior_scope != Some(scope) {
            match evidence {
                SourceScopeOperationEvidence::Seals => retain_scope(connection, key, budget)?,
                // The old format cannot distinguish every lost seal from an
                // imported Source publication. Neither may establish public admission.
                SourceScopeOperationEvidence::History => {
                    retain_scope_fence(
                        connection,
                        &workspace_key(key.workspace)?,
                        int(key.epoch)?,
                        budget,
                    )?;
                }
            }
            prior_scope = Some(scope);
        }
        last.clear();
        last.extend_from_slice(encoded);
    }
    Ok((!last.is_empty()).then_some(last))
}

pub(super) fn populate_scope_fence_page(
    connection: &Connection,
    cursor: &[u8],
    budget: &mut WorkBudget,
) -> Result<Option<Vec<u8>>, IndexError> {
    const PAGE_ROWS: i64 = 64;
    let key_limit =
        i64::try_from(MAX_SCOPE_PREFIX_BYTES).map_err(|_error| IndexError::ResourceLimited)?;
    let mut statement = connection
        .prepare(if cursor.is_empty() {
            "SELECT CASE WHEN typeof(workspace)='blob' AND length(workspace) BETWEEN 1 AND ?1
                     THEN workspace END, epoch
         FROM native_published_source_scope_v1 ORDER BY workspace,epoch LIMIT ?2"
        } else {
            "SELECT CASE WHEN typeof(workspace)='blob' AND length(workspace) BETWEEN 1 AND ?1
                     THEN workspace END, epoch
         FROM native_published_source_scope_v1 WHERE (workspace,epoch)>(?3,?4)
         ORDER BY workspace,epoch LIMIT ?2"
        })
        .map_err(|error| sql(&error))?;
    let mut rows = if cursor.is_empty() {
        statement.query(params![key_limit, PAGE_ROWS])
    } else {
        let key_len = cursor
            .len()
            .checked_sub(8)
            .filter(|length| *length > 0)
            .ok_or(IndexError::DigestConflict)?;
        let (workspace, epoch) = cursor.split_at(key_len);
        let epoch = i64::from_be_bytes(
            epoch
                .try_into()
                .map_err(|_error| IndexError::DigestConflict)?,
        );
        statement.query(params![key_limit, PAGE_ROWS, workspace, epoch])
    }
    .map_err(|error| sql(&error))?;
    let mut last = Vec::new();
    let next_row = WorkUsage {
        reads: 2,
        writes: 1,
        mutations: 1,
        bytes: 1024,
    };
    while last.is_empty() || budget.can_charge(next_row) {
        let Some(row) = rows.next().map_err(|error| sql(&error))? else {
            break;
        };
        budget.charge(WorkUsage {
            reads: 1,
            bytes: 512,
            ..WorkUsage::default()
        })?;
        let workspace = super::view_blob(
            row,
            0,
            1,
            MAX_SCOPE_PREFIX_BYTES,
            "invalid seal workspace key",
        )?;
        let epoch: i64 = row.get(1).map_err(|error| sql(&error))?;
        if workspace_key(decode(workspace)?)?.as_slice() != workspace {
            return Err(IndexError::DigestConflict);
        }
        retain_scope_fence(connection, workspace, epoch, budget)?;
        last.clear();
        last.extend_from_slice(workspace);
        last.extend_from_slice(&epoch.to_be_bytes());
    }
    Ok((!last.is_empty()).then_some(last))
}

pub(super) fn retained_sealed_scope(
    connection: &Connection,
    workspace: &[u8],
    epoch: i64,
) -> Result<bool, IndexError> {
    cached_query_row(
        connection,
        "SELECT EXISTS(SELECT 1 FROM native_published_source_scope_v1
         WHERE workspace=?1 AND epoch=?2)",
        params![workspace, epoch],
        |row| row.get(0),
    )
    .map_err(|error| sql(&error))
}

fn write_scope_prefix(
    output: &mut [u8],
    workspace: &[u8],
    epoch: i64,
) -> Result<usize, IndexError> {
    if epoch < 0 {
        return Err(IndexError::DigestConflict);
    }
    // operation_key encodes a JSON struct in field order. The trailing comma
    // ends the decimal epoch so that, for example, 7 never matches 70.
    let mut prefix = Cursor::new(output);
    prefix
        .write_all(b"{\"workspace\":")
        .and_then(|()| prefix.write_all(workspace))
        .and_then(|()| write!(&mut prefix, ",\"epoch\":{epoch},"))
        .map_err(|_output_too_short| IndexError::DigestConflict)?;
    usize::try_from(prefix.position()).map_err(|_position_too_large| IndexError::DigestConflict)
}

fn require_operation_scope(key: OperationKey, operation: &[u8]) -> Result<(), IndexError> {
    let workspace = workspace_key(key.workspace)?;
    let mut prefix = [0; MAX_SCOPE_PREFIX_BYTES];
    let length = write_scope_prefix(&mut prefix, &workspace, int(key.epoch)?)?;
    let prefix = prefix.get(..length).ok_or(IndexError::DigestConflict)?;
    if !operation.starts_with(prefix) {
        return Err(IndexError::DigestConflict);
    }
    Ok(())
}

/// Look up the durable seal itself after transient view and role rows retire.
/// The BLOB primary-key interval includes only this workspace and epoch.
pub(super) fn has_sealed_scope(
    connection: &Connection,
    workspace: &[u8],
    epoch: i64,
) -> Result<bool, IndexError> {
    // Verify the running encoder once, including a reopen that has never
    // written a seal with this binary.
    static ENCODING: OnceLock<Result<(), IndexError>> = OnceLock::new();
    ENCODING
        .get_or_init(|| {
            let key = OperationKey {
                epoch: uint(i64::MAX)?,
                ..widest_operation_key()
            };
            require_operation_scope(key, &operation_key(key)?)
        })
        .clone()?;
    let mut start = [0; MAX_SCOPE_PREFIX_BYTES];
    let length = write_scope_prefix(&mut start, workspace, epoch)?;
    let mut end = start;
    let start = start.get(..length).ok_or(IndexError::DigestConflict)?;
    let end = end.get_mut(..length).ok_or(IndexError::DigestConflict)?;
    // Increment the final comma to form the exclusive upper bound.
    *end.last_mut().ok_or(IndexError::DigestConflict)? = b'-';
    let end: &[u8] = end;
    cached_query_row(
        connection,
        "SELECT EXISTS(SELECT 1 FROM native_published_source_seal_v1
         WHERE operation>=?1 AND operation<?2)",
        params![start, end],
        |row| row.get(0),
    )
    .map_err(|error| sql(&error))
}

pub(super) fn require_source_predecessor(
    tx: &Transaction<'_>,
    prior: &CatalogView,
    approved: &ApprovedPreparedSourceSealV1,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    let source_key =
        super::publication_request_custody::certified_source_predecessor(tx, prior, budget)?;
    let Some(key) = source_key else {
        require_empty_source_predecessor(prior)?;
        if approved.binding.seal.role != NativePreparedSourceSealRoleV1::InitialFull {
            return Err(IndexError::FenceLost);
        }
        return Ok(());
    };
    let predecessor =
        super::boot_record::with_quiescent_operation_v1(tx, key, None, budget, |row, budget| {
            read(tx, row, budget)
        })
        .map_err(|error| match error {
            IndexError::SnapshotUnavailable => IndexError::RebuildRequired,
            other => other,
        })?;
    if predecessor.approved.binding.published_source != prior.source {
        return Err(IndexError::DigestConflict);
    }
    if approved.binding.seal.role != NativePreparedSourceSealRoleV1::Changed {
        return Err(IndexError::FenceLost);
    }
    Ok(())
}

fn require_empty_source_predecessor(view: &CatalogView) -> Result<(), IndexError> {
    if view.source.owners.0.is_some()
        || view.source.paths.0.is_some()
        || view.source.frontiers.0.is_some()
    {
        return Err(IndexError::RebuildRequired);
    }
    Ok(())
}

pub(super) fn store(
    tx: &Transaction<'_>,
    catalog: &super::SqliteCatalog,
    enabled: bool,
    approved: &ApprovedPreparedSourceSealV1,
    work_actions: WorkActionSet,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    if !enabled {
        budget.charge(WorkUsage {
            writes: 3,
            mutations: 3,
            ..WorkUsage::default()
        })?;
        capture_format::enable_published_source_seals(tx, &catalog.path)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
    }
    let _memory = budget.reserve_memory(MAX_PAYLOAD as u64, MemoryLifetime::Temporary)?;
    let payload = encode(&(approved, work_actions))?;
    if payload.len() > MAX_PAYLOAD as usize {
        return Err(IndexError::ResourceLimited);
    }
    let key = approved.binding.attempt.operation;
    let operation = operation_key(key)?;
    require_operation_scope(key, &operation)?;
    let checksum = digest(ROW_DOMAIN, &payload);
    budget.charge(WorkUsage {
        writes: 1,
        mutations: 1,
        bytes: (operation.len() + payload.len() + checksum.len()) as u64,
        ..WorkUsage::default()
    })?;
    exactly_one(
        tx.execute(
            "INSERT INTO native_published_source_seal_v1(operation,payload,row_digest)
             VALUES (?1,?2,?3)",
            params![operation, payload, checksum.as_slice()],
        )
        .map_err(|error| sql(&error))?,
        "retain the original Published Source seal",
    )?;
    retain_scope(tx, key, budget)?;
    retain_scope_fence(tx, &workspace_key(key.workspace)?, int(key.epoch)?, budget)
}

fn read(
    connection: &Connection,
    row: &OperationRow,
    budget: &mut WorkBudget,
) -> Result<StoredSeal, IndexError> {
    let OperationStatus::Published(view) = &row.status else {
        return Err(IndexError::Conflict);
    };
    let key = row.immutable.key;
    budget.charge(WorkUsage {
        reads: 2,
        ..WorkUsage::default()
    })?;
    if !schema_installed(connection)? {
        return Err(IndexError::SnapshotUnavailable);
    }
    let _encoded_memory = budget.reserve_memory(MAX_PAYLOAD as u64, MemoryLifetime::Temporary)?;
    let stored: Option<(Option<Vec<u8>>, Option<[u8; 32]>)> = connection
        .query_row(
            "SELECT CASE WHEN typeof(payload)='blob' AND length(payload) BETWEEN 1 AND ?2
                        THEN payload END,
                    CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32
                        THEN row_digest END
             FROM native_published_source_seal_v1 WHERE operation=?1",
            params![operation_key(key)?, MAX_PAYLOAD],
            |cell| Ok((cell.get(0)?, cell.get(1)?)),
        )
        .optional()
        .map_err(|error| sql(&error))?;
    let Some(stored) = stored else {
        return Err(IndexError::SnapshotUnavailable);
    };
    let (Some(payload), Some(checksum)) = stored else {
        return Err(IndexError::DigestConflict);
    };
    budget.charge(WorkUsage {
        bytes: (payload.len() + checksum.len()) as u64,
        ..WorkUsage::default()
    })?;
    if checksum != digest(ROW_DOMAIN, &payload) {
        return Err(IndexError::DigestConflict);
    }
    // Decoding can own strings while serde's scratch and the SQLite copy are
    // both live. Keep the decoded grant with the row until its last consumer.
    let decoded_memory =
        budget.reserve_memory(2 * payload.len() as u64, MemoryLifetime::Temporary)?;
    let (approved, work_actions): (ApprovedPreparedSourceSealV1, WorkActionSet) = decode(&payload)?;
    approved
        .require_shape()
        .map_err(|_| IndexError::DigestConflict)?;
    let published = row
        .published_view
        .as_ref()
        .ok_or(IndexError::DigestConflict)?;
    let binding = approved.binding;
    if binding.attempt != attempt_ref(key, row.fence)?
        || binding.immutable_request != row.immutable.request
        || binding.published_view != *view
        || binding.published_view != published.identity
        || binding.published_source != published.source
        || approved
            .history
            .as_ref()
            .is_some_and(|history| history.published_profile != published.profile)
        || matches!(row.immutable.source_mode, SourceOperationMode::Unchanged)
    {
        return Err(IndexError::DigestConflict);
    }
    Ok(StoredSeal {
        approved,
        work_actions,
        _decoded_memory: decoded_memory,
    })
}

fn verify_product_readback(
    connection: &Connection,
    stored: &StoredSeal,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    let approved = &stored.approved;
    let observation = private_product_observation::read_row(
        connection,
        approved.binding.attempt.operation,
        private_product_observation::ObservationReadV1::PublishedEvidence,
        budget,
    )?
    .ok_or(IndexError::DigestConflict)?;
    approved
        .require_observation(&observation)
        .map_err(|_| IndexError::DigestConflict)
}

pub(super) struct PublishedSourceSealReadback {
    pub(super) binding: NativeSourceSealCommitBindingV1,
    pub(super) staged_snapshot: Digest,
    pub(super) source_cut: Digest,
    structural_root: ObjectRef,
}

impl PublishedSourceSealReadback {
    pub(super) fn require_retained_product_root_v1(
        &self,
        connection: &Connection,
        budget: &mut WorkBudget,
    ) -> Result<ObjectRef, IndexError> {
        private_product_observation::require_retained_view_root(
            connection,
            self.binding.published_view,
            self.binding.attempt.operation,
            self.structural_root,
            budget,
        )
    }
}

pub(super) fn read_published(
    connection: &Connection,
    row: &OperationRow,
    expected_request: ObjectRef,
    budget: &mut WorkBudget,
) -> Result<PublishedSourceSealReadback, IndexError> {
    let stored = read_published_evidence(connection, row, expected_request, budget)?;
    Ok(PublishedSourceSealReadback {
        binding: stored.approved.binding,
        staged_snapshot: stored.approved.staged_snapshot,
        source_cut: stored.approved.input_context_digest,
        structural_root: stored.approved.structural_root,
    })
}

fn read_published_evidence(
    connection: &Connection,
    row: &OperationRow,
    expected_request: ObjectRef,
    budget: &mut WorkBudget,
) -> Result<StoredSeal, IndexError> {
    if row.immutable.request != expected_request {
        return Err(IndexError::DigestConflict);
    }
    let stored = read(connection, row, budget)?;
    verify_product_readback(connection, &stored, budget)?;
    Ok(stored)
}

impl SqliteCatalog {
    /// Reopen the exact operation's durable seal on one read transaction.
    /// The retained evidence can outlive its query view and Product objects.
    pub fn read_published_source_seal_v1(
        &self,
        operation: OperationKey,
        immutable_request: ObjectRef,
        budget: &mut WorkBudget,
    ) -> Result<NativePublishedSourceSealV1, IndexError> {
        let stored = self.published_source_evidence(operation, immutable_request, budget)?;
        Ok(NativePublishedSourceSealV1 {
            binding: stored.approved.binding,
            input_context_digest: stored.approved.input_context_digest,
            staged_snapshot: stored.approved.staged_snapshot,
        })
    }

    /// Read retained History from the exact Source publication. The read owns
    /// neither a query-view pin nor a reference to the original member roots.
    pub fn read_published_source_history_v1(
        &self,
        operation: OperationKey,
        immutable_request: ObjectRef,
        budget: &mut WorkBudget,
    ) -> Result<(NativePublishedSourceHistoryV1, Option<MemoryLease>), IndexError> {
        let stored = self.published_source_evidence(operation, immutable_request, budget)?;
        let history = stored
            .approved
            .history
            .ok_or(IndexError::SnapshotUnavailable)?;
        let identity_bytes = history
            .predecessor
            .iter()
            .chain(std::iter::once(&history.published))
            .map(|member| {
                let generation = &member.cut.generation;
                generation.repo_id.as_str().len() + generation.revision_id.as_str().len()
            })
            .sum::<usize>();
        let retained = budget.reserve_memory(identity_bytes as u64, MemoryLifetime::Retained)?;
        Ok((
            NativePublishedSourceHistoryV1 {
                binding: stored.approved.binding,
                history,
            },
            retained,
        ))
    }

    fn published_source_evidence(
        &self,
        operation: OperationKey,
        immutable_request: ObjectRef,
        budget: &mut WorkBudget,
    ) -> Result<StoredSeal, IndexError> {
        budget.checkpoint()?;
        let mut guard = self.lock_native_budget(budget)?;
        let transaction = guard
            .transaction_with_behavior(TransactionBehavior::Deferred)
            .map_err(|error| sql(&error))?;
        let observed = super::boot_record::with_protected_operation(
            &transaction,
            operation,
            budget,
            |row, budget| read_published_evidence(&transaction, row, immutable_request, budget),
        )?;
        transaction.commit().map_err(|error| sql(&error))?;
        drop(guard);
        budget.checkpoint()?;
        Ok(observed)
    }
}

pub(super) fn confirm_published(
    tx: &Transaction<'_>,
    catalog: &super::SqliteCatalog,
    publication: &PreparedPublication,
    approved: &ApprovedPreparedSourceSealV1,
    reopening: bool,
    budget: &mut WorkBudget,
) -> Result<NativeSourceSealCommitBindingV1, IndexError> {
    budget.charge(WorkUsage {
        reads: 1,
        ..WorkUsage::default()
    })?;
    let row = read_operation_with_budget(tx, publication.attempt.operation, Some(budget))?
        .ok_or(IndexError::FenceLost)?;
    if !matches!(row.status, OperationStatus::Published(_))
        || attempt_ref(publication.attempt.operation, row.fence)? != publication.attempt
    {
        return Err(IndexError::FenceLost);
    }
    if reopening {
        budget.charge(WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        })?;
        let (_, _, enabled) = capture_format::source_publication_format(tx, &catalog.path)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
        if enabled == SourceSealFormat::Absent {
            return Err(IndexError::SnapshotUnavailable);
        }
    }
    let stored = read(tx, &row, budget)?;
    if stored.approved != *approved
        || stored.work_actions != publication.work_actions
        || row.immutable.source_mode != publication.source_mode
        || row.events != publication.source_events
        || row.published_view.as_ref() != Some(&publication.next)
    {
        return Err(IndexError::DigestConflict);
    }
    if reopening {
        verify_product_readback(tx, &stored, budget)?;
    }
    budget.checkpoint()?;
    Ok(stored.approved.binding)
}
