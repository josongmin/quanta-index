//! Exact current publication request custody. The role row names operations;
//! `native_operation_object_v1` remains the physical reference authority.

use quanta_index_core::index::{
    CatalogView, IndexError, ObjectRef, OperationKey, OperationStatus, SourceOperationMode,
    WorkBudget, WorkUsage,
};
use rusqlite::{Connection, OptionalExtension as _, params, types::ValueRef};
use sha2::{Digest as _, Sha256};

use super::{
    OperationRow, boot_record, decode, enqueue_terminal_custody, exactly_one, fields_digest,
    has_operation_object_custody, int, max_operation_key_bytes, object_key, operation_key,
    retention, sql, uint, workspace_key,
};

const DOMAIN: &[u8] = b"qidx.native.publication-request-custody.v1";

pub(super) const SCHEMA_OBJECTS: &[(&str, &str, &str)] = &[(
    "table",
    "native_publication_request_custody_v1",
    "native publication request roles",
)];
pub(super) const LATCH_OBJECTS: &[(&str, &str, &str)] = &[(
    "table",
    "native_publication_request_custody_latch_v1",
    "native publication request role qualification",
)];
pub(super) const LATCH_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS native_publication_request_custody_latch_v1 (
    workspace BLOB PRIMARY KEY NOT NULL,
    epoch INTEGER NOT NULL CHECK(epoch >= 0),
    sequence INTEGER NOT NULL CHECK(sequence > 0),
    role_digest BLOB NOT NULL CHECK(typeof(role_digest)='blob' AND length(role_digest)=32),
    row_digest BLOB NOT NULL CHECK(typeof(row_digest)='blob' AND length(row_digest)=32),
    FOREIGN KEY(workspace) REFERENCES native_workspace_v1(workspace) ON DELETE CASCADE
) WITHOUT ROWID;
";
const LATCH_DOMAIN: &[u8] = b"qidx.native.publication-request-custody-latch.v1";
pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS native_publication_request_custody_v1 (
    workspace BLOB PRIMARY KEY NOT NULL,
    epoch INTEGER NOT NULL CHECK(epoch >= 0),
    sequence INTEGER NOT NULL CHECK(sequence > 0),
    effective_operation BLOB,
    source_operation BLOB,
    source_certified INTEGER NOT NULL CHECK(source_certified IN (0,1)),
    row_digest BLOB NOT NULL CHECK(typeof(row_digest)='blob' AND length(row_digest)=32),
    FOREIGN KEY(workspace) REFERENCES native_workspace_v1(workspace) ON DELETE CASCADE
) WITHOUT ROWID;
";

#[derive(Clone, Copy, Eq, PartialEq)]
struct Roles {
    effective: Option<OperationKey>,
    source: Option<OperationKey>,
    source_certified: bool,
}

fn authenticate_row(
    row: &OperationRow,
    key: OperationKey,
    view: &CatalogView,
    source_role: bool,
) -> Result<ObjectRef, IndexError> {
    let published = row
        .published_view
        .as_ref()
        .ok_or(IndexError::DigestConflict)?;
    if row.immutable.key != key
        || row.status != OperationStatus::Published(published.identity)
        || published.identity.workspace != view.identity.workspace
        || published.identity.epoch != view.identity.epoch
        || (source_role
            && (matches!(row.immutable.source_mode, SourceOperationMode::Unchanged)
                || row.events.is_empty()
                || published.identity.sequence > view.identity.sequence
                || published.source != view.source))
        || (!source_role && published != view)
    {
        return Err(IndexError::DigestConflict);
    }
    Ok(row.immutable.request)
}

fn authenticate_operation(
    connection: &Connection,
    key: OperationKey,
    view: &CatalogView,
    source_role: bool,
    budget: &mut WorkBudget,
) -> Result<ObjectRef, IndexError> {
    boot_record::with_publication_custody_operation(connection, key, budget, |row, _budget| {
        authenticate_row(row, key, view, source_role)
    })
}

fn authenticate_role(
    connection: &Connection,
    key: OperationKey,
    view: &CatalogView,
    source_role: bool,
    known: Option<&OperationRow>,
    budget: &mut WorkBudget,
) -> Result<ObjectRef, IndexError> {
    if let Some(row) = known.filter(|row| row.immutable.key == key) {
        authenticate_row(row, key, view, source_role)
    } else {
        authenticate_operation(connection, key, view, source_role, budget)
    }
}

/// Backfill only extant rows from a previous build. The open transaction owns
/// schema installation, qualification, and the root format commitment together.
/// This streams one row at a time and never invents a missing role.
pub(super) fn qualify_existing_roles(connection: &Connection) -> Result<(), IndexError> {
    let mut statement = connection
        .prepare("SELECT
            CASE WHEN typeof(workspace)='blob' AND length(workspace) BETWEEN 1 AND 4096 THEN workspace END,
            epoch,sequence,
            CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
            FROM native_publication_request_custody_v1 ORDER BY workspace")
        .map_err(|error| sql(&error))?;
    let mut rows = statement.query([]).map_err(|error| sql(&error))?;
    while let Some(row) = rows.next().map_err(|error| sql(&error))? {
        let workspace: Vec<u8> = row
            .get::<_, Option<Vec<u8>>>(0)
            .map_err(|error| sql(&error))?
            .ok_or(IndexError::DigestConflict)?;
        let epoch: i64 = row.get(1).map_err(|error| sql(&error))?;
        let sequence: i64 = row.get(2).map_err(|error| sql(&error))?;
        let role_digest: Vec<u8> = row
            .get::<_, Option<Vec<u8>>>(3)
            .map_err(|error| sql(&error))?
            .ok_or(IndexError::DigestConflict)?;
        if workspace.is_empty()
            || workspace.len() > 4096
            || epoch < 0
            || sequence <= 0
            || role_digest.len() != 32
        {
            return Err(IndexError::DigestConflict);
        }
        let row_digest =
            role_fields_digest(LATCH_DOMAIN, &(&workspace, epoch, sequence, &role_digest))?;
        exactly_one(connection.execute(
            "INSERT INTO native_publication_request_custody_latch_v1(workspace,epoch,sequence,role_digest,row_digest) VALUES (?1,?2,?3,?4,?5)",
            params![&workspace, epoch, sequence, &role_digest, row_digest.as_slice()],
        ).map_err(|error| sql(&error))?, "qualify existing publication roles")?;
    }
    Ok(())
}

fn role_fields_digest(
    domain: &[u8],
    fields: &impl serde::Serialize,
) -> Result<[u8; 32], IndexError> {
    let mut hash = Sha256::new();
    hash.update(domain);
    serde_json::to_writer(&mut hash, fields)
        .map_err(|error| IndexError::Storage(format!("encode native catalog row: {error}")))?;
    Ok(hash.finalize().into())
}

fn role_blob(value: ValueRef<'_>, maximum: usize) -> Result<Option<&[u8]>, IndexError> {
    match value {
        ValueRef::Null => Ok(None),
        ValueRef::Blob(bytes) if !bytes.is_empty() && bytes.len() <= maximum => Ok(Some(bytes)),
        _ => Err(IndexError::DigestConflict),
    }
}

/// An absent row is legacy only when this workspace has never qualified roles.
/// Read both keys from one bounded workspace lookup and authenticate the raw
/// bytes before handing them to the caller. The read admission path can check
/// the current view position without allocating a decoded operation or view.
fn with_role_keys<T>(
    connection: &Connection,
    workspace: &[u8],
    maximum: usize,
    visit: impl FnOnce((i64, i64), Option<&[u8]>, Option<&[u8]>, bool) -> Result<T, IndexError>,
) -> Result<Option<T>, IndexError> {
    let mut statement = connection.prepare_cached(
        "SELECT role.epoch, role.sequence,
                CASE WHEN role.effective_operation IS NULL THEN NULL
                     WHEN typeof(role.effective_operation)='blob' AND length(role.effective_operation) BETWEEN 1 AND ?2 THEN role.effective_operation ELSE 0 END,
                CASE WHEN role.source_operation IS NULL THEN NULL
                     WHEN typeof(role.source_operation)='blob' AND length(role.source_operation) BETWEEN 1 AND ?2 THEN role.source_operation ELSE 0 END,
                role.source_certified,
                CASE WHEN typeof(role.row_digest)='blob' AND length(role.row_digest)=32 THEN role.row_digest END,
                latch.epoch, latch.sequence,
                CASE WHEN typeof(latch.role_digest)='blob' AND length(latch.role_digest)=32 THEN latch.role_digest END,
                CASE WHEN typeof(latch.row_digest)='blob' AND length(latch.row_digest)=32 THEN latch.row_digest END
         FROM (SELECT ?1 AS workspace) AS scope
         LEFT JOIN native_publication_request_custody_v1 AS role ON role.workspace=scope.workspace
         LEFT JOIN native_publication_request_custody_latch_v1 AS latch ON latch.workspace=scope.workspace",
    ).map_err(|error| sql(&error))?;
    let maximum_sql = i64::try_from(maximum).map_err(|_| IndexError::ResourceLimited)?;
    let mut rows = statement
        .query(params![workspace, maximum_sql])
        .map_err(|error| sql(&error))?;
    let row = rows
        .next()
        .map_err(|error| sql(&error))?
        .ok_or(IndexError::DigestConflict)?;
    let get = |slot: usize| row.get_ref(slot).map_err(|error| sql(&error));
    let (epoch, latched_epoch) = match (get(0)?, get(6)?) {
        (ValueRef::Null, ValueRef::Null) => return Ok(None),
        (ValueRef::Integer(epoch), ValueRef::Integer(latched_epoch)) => (epoch, latched_epoch),
        _ => return Err(IndexError::DigestConflict),
    };
    let (
        ValueRef::Integer(sequence),
        ValueRef::Integer(certified),
        ValueRef::Blob(digest),
        ValueRef::Integer(latched_sequence),
        ValueRef::Blob(latched_digest),
        ValueRef::Blob(latch_digest),
    ) = (get(1)?, get(4)?, get(5)?, get(7)?, get(8)?, get(9)?)
    else {
        return Err(IndexError::DigestConflict);
    };
    let effective = role_blob(get(2)?, maximum)?;
    let source = role_blob(get(3)?, maximum)?;
    if epoch < 0
        || sequence <= 0
        || (latched_epoch, latched_sequence) != (epoch, sequence)
        || latched_digest != digest
        || !matches!(certified, 0 | 1)
        || (effective.is_none() && source.is_none())
        || digest
            != role_fields_digest(
                DOMAIN,
                &(workspace, epoch, sequence, effective, source, certified),
            )?
            .as_slice()
        || latch_digest
            != role_fields_digest(LATCH_DOMAIN, &(workspace, epoch, sequence, digest))?.as_slice()
    {
        return Err(IndexError::DigestConflict);
    }
    visit((epoch, sequence), effective, source, certified == 1).map(Some)
}

/// A missing seal can authorize public admission only after authenticating
/// the custody keys and confirming that they still describe the current view.
pub(super) fn has_current_source_seal(
    connection: &Connection,
    workspace: &[u8],
    requested_epoch: i64,
) -> Result<bool, IndexError> {
    let sealed = with_role_keys(
        connection,
        workspace,
        max_operation_key_bytes()?,
        |(epoch, sequence), _, source, _| {
            let current: bool = connection
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM native_workspace_v1
             WHERE workspace=?1 AND epoch=?2 AND sequence=?3)",
                    params![workspace, epoch, sequence],
                    |row| row.get(0),
                )
                .map_err(|error| sql(&error))?;
            if !current {
                return Err(IndexError::DigestConflict);
            }
            let Some(source) = source.filter(|_| epoch == requested_epoch) else {
                return Ok(false);
            };
            connection
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM native_published_source_seal_v1
                     WHERE operation=?1)",
                    params![source],
                    |row| row.get(0),
                )
                .map_err(|error| sql(&error))
        },
    )?;
    Ok(sealed.unwrap_or(false))
}

fn read_roles(
    connection: &Connection,
    view: &CatalogView,
    known: Option<&OperationRow>,
    budget: &mut WorkBudget,
) -> Result<Option<Roles>, IndexError> {
    let workspace = workspace_key(view.identity.workspace)?;
    let maximum = max_operation_key_bytes()?;
    // Both keys and the existing per-workspace role and latch bounds.
    let bytes = u64::try_from(workspace.len())
        .map_err(|_| IndexError::ResourceLimited)?
        .checked_add(u64::try_from(maximum).map_err(|_| IndexError::ResourceLimited)?)
        .and_then(|bytes| bytes.checked_mul(2))
        .and_then(|bytes| bytes.checked_add(128))
        .ok_or(IndexError::ResourceLimited)?;
    budget.charge(WorkUsage {
        reads: 2,
        bytes,
        ..WorkUsage::default()
    })?;
    let decode_key = |bytes: &[u8]| -> Result<OperationKey, IndexError> {
        let key = decode(bytes)?;
        if operation_key(key)? != bytes {
            return Err(IndexError::DigestConflict);
        }
        Ok(key)
    };
    let Some(roles) = with_role_keys(
        connection,
        &workspace,
        maximum,
        |(epoch, sequence), effective, source, source_certified| {
            if uint(epoch)? != view.identity.epoch || uint(sequence)? != view.identity.sequence {
                return Err(IndexError::DigestConflict);
            }
            Ok(Roles {
                effective: effective.map(decode_key).transpose()?,
                source: source.map(decode_key).transpose()?,
                source_certified,
            })
        },
    )?
    else {
        return Ok(None);
    };
    let Roles {
        effective: effective_key,
        source: source_key,
        ..
    } = roles;
    if let Some(effective_key) = effective_key {
        let effective_request =
            authenticate_role(connection, effective_key, view, false, known, budget)?;
        budget.charge(WorkUsage {
            reads: 1,
            bytes: 32,
            ..WorkUsage::default()
        })?;
        if !has_operation_object_custody(
            connection,
            &operation_key(effective_key)?,
            &object_key(effective_request),
        )? {
            return Err(IndexError::SnapshotUnavailable);
        }
    }
    if let Some(source_key) = source_key {
        let source_request = authenticate_role(connection, source_key, view, true, known, budget)?;
        budget.charge(WorkUsage {
            reads: 1,
            bytes: 32,
            ..WorkUsage::default()
        })?;
        if !has_operation_object_custody(
            connection,
            &operation_key(source_key)?,
            &object_key(source_request),
        )? {
            return Err(IndexError::SnapshotUnavailable);
        }
    }
    Ok(Some(roles))
}

fn write_roles(
    connection: &Connection,
    view: &CatalogView,
    roles: Roles,
    known: Option<&OperationRow>,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    if retention::charged_current_view(connection, view.identity.workspace, budget)?.as_ref()
        != Some(view)
    {
        return Err(IndexError::Conflict);
    }
    if roles.effective.is_none() && roles.source.is_none() {
        return Err(IndexError::DigestConflict);
    }
    if let Some(effective) = roles.effective {
        let _effective = authenticate_role(connection, effective, view, false, known, budget)?;
    }
    if let Some(source) = roles.source {
        let _source = authenticate_role(connection, source, view, true, known, budget)?;
    }
    let workspace = workspace_key(view.identity.workspace)?;
    let epoch = int(view.identity.epoch)?;
    let sequence = int(view.identity.sequence)?;
    let effective = roles.effective.map(operation_key).transpose()?;
    let source = roles.source.map(operation_key).transpose()?;
    let certified = i64::from(roles.source_certified);
    let digest = role_fields_digest(
        DOMAIN,
        &(&workspace, epoch, sequence, &effective, &source, certified),
    )?;
    budget.charge(WorkUsage {
        writes: 1,
        mutations: 1,
        bytes: 1024,
        ..WorkUsage::default()
    })?;
    let changed = connection
        .execute(
            "INSERT INTO native_publication_request_custody_v1
               (workspace,epoch,sequence,effective_operation,source_operation,source_certified,row_digest)
             VALUES (?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(workspace) DO UPDATE SET
               epoch=excluded.epoch,sequence=excluded.sequence,
               effective_operation=excluded.effective_operation,
               source_operation=excluded.source_operation,
               source_certified=excluded.source_certified,row_digest=excluded.row_digest",
            params![&workspace, epoch, sequence, effective, source, certified, digest.as_slice()],
        )
        .map_err(|error| sql(&error))?;
    exactly_one(changed, "write current publication request roles")?;
    let latch_digest = role_fields_digest(
        LATCH_DOMAIN,
        &(&workspace, epoch, sequence, digest.as_slice()),
    )?;
    budget.charge(WorkUsage {
        writes: 1,
        mutations: 1,
        bytes: 1024,
        ..WorkUsage::default()
    })?;
    let changed = connection.execute(
        "INSERT INTO native_publication_request_custody_latch_v1(workspace,epoch,sequence,role_digest,row_digest) VALUES (?1,?2,?3,?4,?5)
         ON CONFLICT(workspace) DO UPDATE SET epoch=excluded.epoch,sequence=excluded.sequence,role_digest=excluded.role_digest,row_digest=excluded.row_digest",
        params![&workspace, epoch, sequence, digest.as_slice(), latch_digest.as_slice()],
    ).map_err(|error| sql(&error))?;
    exactly_one(changed, "write publication request role qualification")
}

/// Resolve the authenticated Source role before publishing a protected
/// successor. Unqualified legacy roles cannot establish an empty lineage.
pub(super) fn certified_source_predecessor(
    connection: &Connection,
    prior: &CatalogView,
    budget: &mut WorkBudget,
) -> Result<Option<OperationKey>, IndexError> {
    match read_roles(connection, prior, None, budget)? {
        Some(roles) if roles.source_certified => Ok(roles.source),
        None if prior.identity.sequence == 0 => Ok(None),
        _ => Err(IndexError::RebuildRequired),
    }
}

/// The caller has authenticated the exact imported ledger and confirmed the
/// open ingress. Give the two current roles their own durable custody before
/// retiring ingress. A pre-role import can be completed on exact retry only
/// when both role rows and all corresponding operation edges are absent.
pub(super) fn install_imported_current_v1(
    connection: &Connection,
    view: &CatalogView,
    effective: OperationKey,
    source: Option<OperationKey>,
    already: bool,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    let roles = Roles {
        effective: Some(effective),
        source,
        source_certified: true,
    };
    let previous = read_roles(connection, view, None, budget)?;
    if already && previous == Some(roles) {
        return Ok(());
    }
    if previous.is_some() {
        return Err(IndexError::DigestConflict);
    }
    for (ordinal, key) in [Some(effective), source].into_iter().enumerate() {
        let Some(key) = key else { continue };
        if ordinal == 1 && key == effective {
            continue;
        }
        let request = authenticate_operation(connection, key, view, key != effective, budget)?;
        let operation = operation_key(key)?;
        let object = object_key(request);
        if already && has_operation_object_custody(connection, &operation, &object)? {
            return Err(IndexError::DigestConflict);
        }
        let digest = fields_digest(b"qidx.native.opobject.v1", &(&operation, &object))?;
        budget.charge(WorkUsage {
            reads: 1,
            writes: 1,
            mutations: 1,
            bytes: 192,
        })?;
        let inserted = connection
            .execute(
                "INSERT INTO native_operation_object_v1(operation_id,object,row_digest)
                 VALUES ((SELECT operation_id FROM native_operation_v1 WHERE operation=?1),?2,?3)
                 ON CONFLICT(operation_id,object) DO NOTHING",
                params![&operation, &object, &digest],
            )
            .map_err(|error| sql(&error))?;
        if inserted != 1 || !has_operation_object_custody(connection, &operation, &object)? {
            return Err(IndexError::DigestConflict);
        }
        super::reclaim::adopt_if_known(connection, request)?;
    }
    write_roles(connection, view, roles, None, budget)
}

/// Requeue a departed publication without rewriting its immutable receipt.
fn enqueue_terminal_if_absent(
    connection: &Connection,
    key: OperationKey,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    let operation = operation_key(key)?;
    let workspace = workspace_key(key.workspace)?;
    let epoch = int(key.epoch)?;
    boot_record::with_publication_custody_operation(connection, key, budget, |row, _budget| {
        if !matches!(row.status, OperationStatus::Published(_)) {
            return Err(IndexError::DigestConflict);
        }
        Ok(())
    })?;
    budget.charge(WorkUsage {
        reads: 1,
        bytes: 4096 + 32 + 8,
        ..WorkUsage::default()
    })?;
    let existing: Option<(i64, Option<Vec<u8>>, Option<Vec<u8>>, i64)> = connection
        .query_row(
            "SELECT ready_sequence,
                CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END,
                CASE WHEN typeof(workspace)='blob' AND length(workspace) BETWEEN 1 AND 4096 THEN workspace END,
                epoch FROM native_terminal_custody_v1 WHERE operation=?1",
            params![&operation],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .map_err(|error| sql(&error))?;
    if let Some((ready_sequence, digest, ready_workspace, ready_epoch)) = existing {
        if ready_sequence <= 0
            || ready_workspace.as_deref() != Some(workspace.as_slice())
            || ready_epoch != epoch
            || digest
                != Some(fields_digest(
                    DOMAIN_READY,
                    &(ready_sequence, &operation, &workspace, epoch),
                )?)
        {
            return Err(IndexError::DigestConflict);
        }
        return Ok(());
    }
    budget.charge(WorkUsage {
        reads: 3,
        writes: 2,
        mutations: 2,
        bytes: 512,
    })?;
    enqueue_terminal_custody(connection, key)
}

const DOMAIN_READY: &[u8] = b"qidx.native.terminal-custody.v1";

fn requeue_departed(
    connection: &Connection,
    previous: Roles,
    next: Roles,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    for (index, maybe_key) in [previous.effective, previous.source]
        .into_iter()
        .enumerate()
    {
        let Some(key) = maybe_key else { continue };
        if index == 1 && previous.source == previous.effective {
            continue;
        }
        if next.effective == Some(key) || next.source == Some(key) {
            continue;
        }
        enqueue_terminal_if_absent(connection, key, budget)?;
    }
    Ok(())
}

/// Call after the new current view and published operation row are installed,
/// but before committing their shared writer transaction.
pub(super) fn advance_v1(
    connection: &Connection,
    prior: &CatalogView,
    next: &CatalogView,
    published: &OperationRow,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    let publishing = published.immutable.key;
    if prior.identity.workspace != next.identity.workspace
        || prior.identity.epoch != next.identity.epoch
        || next.identity.sequence
            != prior
                .identity
                .sequence
                .checked_add(1)
                .ok_or(IndexError::ResourceLimited)?
    {
        return Err(IndexError::Conflict);
    }
    if published.status != OperationStatus::Published(next.identity)
        || published.published_view.as_ref() != Some(next)
    {
        return Err(IndexError::DigestConflict);
    }
    let source_producing = !matches!(
        published.immutable.source_mode,
        SourceOperationMode::Unchanged
    );
    let previous = read_roles(connection, prior, None, budget)?;
    let roles = Roles {
        effective: Some(publishing),
        source: if source_producing {
            Some(publishing)
        } else {
            previous.and_then(|roles| roles.source)
        },
        source_certified: source_producing
            || previous.is_some_and(|roles| roles.source_certified)
            || (previous.is_none() && prior.identity.sequence == 0),
    };
    if let Some(previous) = previous {
        requeue_departed(connection, previous, roles, budget)?;
    }
    write_roles(connection, next, roles, Some(published), budget)
}

/// Called with the terminal receipt already authenticated by the release
/// owner. A legacy ready row can establish only a role backed by its actual
/// operation-object custody; missing custody never becomes a root claim.
pub(super) fn protected_request_v1(
    connection: &Connection,
    candidate: &OperationRow,
    budget: &mut WorkBudget,
) -> Result<Option<ObjectRef>, IndexError> {
    let key = candidate.immutable.key;
    let current = retention::charged_current_view(connection, key.workspace, budget)?
        .ok_or(IndexError::SnapshotUnavailable)?;
    if current.identity.epoch != key.epoch {
        return Ok(None);
    }
    if matches!(candidate.status, OperationStatus::Refused(_)) {
        return Ok(None);
    }
    let published = candidate
        .published_view
        .as_ref()
        .ok_or(IndexError::DigestConflict)?;
    if candidate.status != OperationStatus::Published(published.identity) {
        return Err(IndexError::DigestConflict);
    }
    let exact_effective = published == &current;
    let source_candidate = !matches!(
        candidate.immutable.source_mode,
        SourceOperationMode::Unchanged
    ) && !candidate.events.is_empty()
        && published.identity.sequence <= current.identity.sequence
        && published.source == current.source;
    let previous = read_roles(connection, &current, Some(candidate), budget)?;
    if previous.is_some_and(|roles| roles.effective == Some(key) || roles.source == Some(key)) {
        let source_role = previous.is_some_and(|roles| roles.source == Some(key));
        return authenticate_row(candidate, key, &current, source_role).map(Some);
    }
    if !exact_effective && !source_candidate {
        return Ok(None);
    }
    budget.charge(WorkUsage {
        reads: 1,
        bytes: 32,
        ..WorkUsage::default()
    })?;
    if !has_operation_object_custody(
        connection,
        &operation_key(key)?,
        &object_key(candidate.immutable.request),
    )? {
        return if exact_effective {
            Err(IndexError::SnapshotUnavailable)
        } else {
            Ok(None)
        };
    }
    let mut roles = previous.unwrap_or(Roles {
        effective: None,
        source: None,
        source_certified: false,
    });
    if exact_effective {
        if roles.effective.is_some() && roles.effective != Some(key) {
            return Err(IndexError::DigestConflict);
        }
        roles.effective = Some(key);
        if source_candidate {
            roles.source = Some(key);
            roles.source_certified = true;
        }
    } else if source_candidate && !roles.source_certified {
        let prior_sequence = roles
            .source
            .map(|prior| {
                boot_record::with_publication_custody_operation(
                    connection,
                    prior,
                    budget,
                    |row, _budget| {
                        let view = row
                            .published_view
                            .as_ref()
                            .ok_or(IndexError::DigestConflict)?;
                        Ok(view.identity.sequence)
                    },
                )
            })
            .transpose()?;
        if prior_sequence.is_none_or(|sequence| published.identity.sequence > sequence) {
            roles.source = Some(key);
        }
    }
    if roles.effective != Some(key) && roles.source != Some(key) {
        return Ok(None);
    }
    if let Some(previous) = previous {
        requeue_departed(connection, previous, roles, budget)?;
    }
    write_roles(connection, &current, roles, Some(candidate), budget)?;
    Ok(Some(candidate.immutable.request))
}
