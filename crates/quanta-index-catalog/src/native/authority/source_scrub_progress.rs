//! Restart-safe progress for an explicitly selected exact Source-body scrub.

use quanta_index_contract::index::{MapRoot, OwnerKey};
use quanta_index_core::index::{MemoryLifetime, WorkUsage, owner_from_map_key, owner_map_key};
use rusqlite::{OptionalExtension as _, params};

use super::*;

const DOMAIN: &[u8] = b"qidx.native.source-scrub-progress.v1";
const ATTEMPT_DOMAIN: &[u8] = b"qidx.native.source-scrub-attempt.v1";
const PROGRESS_V2_DOMAIN: &[u8] = b"qidx.native.source-scrub-progress.v2";
const ROW_MEMORY_BYTES: u64 = 4096;

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS native_source_scrub_progress_v1 (
    workspace BLOB NOT NULL,
    epoch INTEGER NOT NULL CHECK(typeof(epoch)='integer' AND epoch>=0),
    sequence INTEGER NOT NULL CHECK(typeof(sequence)='integer' AND sequence>=0),
    view_digest BLOB NOT NULL CHECK(typeof(view_digest)='blob' AND length(view_digest)=32),
    owners_root BLOB CHECK(owners_root IS NULL OR (typeof(owners_root)='blob' AND length(owners_root)=32)),
    after_key BLOB CHECK(after_key IS NULL OR (typeof(after_key)='blob' AND length(after_key)=38)),
    complete INTEGER NOT NULL CHECK(typeof(complete)='integer' AND complete IN (0,1)),
    row_digest BLOB NOT NULL CHECK(typeof(row_digest)='blob' AND length(row_digest)=32),
    PRIMARY KEY(workspace,epoch,sequence),
    FOREIGN KEY(workspace,epoch,sequence) REFERENCES native_view_v1(workspace,epoch,sequence) ON DELETE CASCADE
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS native_source_scrub_attempt_v1 (
    workspace BLOB NOT NULL,
    epoch INTEGER NOT NULL CHECK(typeof(epoch)='integer' AND epoch>=0),
    sequence INTEGER NOT NULL CHECK(typeof(sequence)='integer' AND sequence>=0),
    generation INTEGER NOT NULL CHECK(typeof(generation)='integer' AND generation>0),
    row_digest BLOB NOT NULL CHECK(typeof(row_digest)='blob' AND length(row_digest)=32),
    PRIMARY KEY(workspace,epoch,sequence),
    FOREIGN KEY(workspace,epoch,sequence) REFERENCES native_source_scrub_progress_v1(workspace,epoch,sequence) ON DELETE CASCADE
) WITHOUT ROWID;
";

pub(super) const OBJECTS: &[(&str, &str, &str)] = &[(
    "table",
    "native_source_scrub_progress_v1",
    "native Source scrub progress",
)];
pub(super) const ATTEMPT_OBJECTS: &[(&str, &str, &str)] = &[(
    "table",
    "native_source_scrub_attempt_v1",
    "native Source scrub attempt",
)];

fn schema_table_installed(connection: &Connection, name: &str) -> Result<bool, IndexError> {
    let installed: Option<(String, Option<i64>)> = connection
        .query_row(
            "SELECT type, CASE WHEN typeof(sql)='text' THEN length(CAST(sql AS BLOB)) END
             FROM sqlite_master WHERE name=?1",
            params![name],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|error| sql(&error))?;
    let Some((kind, sql_bytes)) = installed else {
        return Ok(false);
    };
    let maximum = i64::try_from(SCHEMA.len()).map_err(|_| IndexError::ResourceLimited)?;
    if kind != "table" || !matches!(sql_bytes, Some(bytes) if bytes >= 0 && bytes <= maximum) {
        return Err(IndexError::Storage(format!(
            "native Source scrub {name} schema differs"
        )));
    }
    Ok(true)
}

fn attempt_table_installed(connection: &Connection) -> Result<bool, IndexError> {
    schema_table_installed(connection, "native_source_scrub_attempt_v1")
}

pub(super) fn is_schema_object(kind: &str, name: &str) -> bool {
    OBJECTS
        .iter()
        .chain(ATTEMPT_OBJECTS)
        .any(|(expected_kind, expected_name, _)| *expected_kind == kind && *expected_name == name)
}

pub(super) fn verify_schema_with_refusal(
    connection: &Connection,
    path: &Path,
    refusal: impl Fn(&str) -> CoreError,
) -> Result<(), CoreError> {
    crate::connection::verify_installed_schema_objects_with_refusal(
        connection, path, SCHEMA, OBJECTS, &refusal,
    )?;
    if attempt_table_installed(connection).map_err(|error| CoreError::Storage(error.to_string()))? {
        crate::connection::verify_installed_schema_objects_with_refusal(
            connection,
            path,
            SCHEMA,
            ATTEMPT_OBJECTS,
            refusal,
        )?;
    }
    Ok(())
}

fn ensure_schema(
    connection: &Connection,
    path: &Path,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    budget.charge(WorkUsage {
        writes: 2,
        mutations: 2,
        bytes: u64::try_from(SCHEMA.len()).map_err(|_| IndexError::ResourceLimited)?,
        ..WorkUsage::default()
    })?;
    connection
        .execute_batch(SCHEMA)
        .map_err(|error| sql(&error))?;
    require_schema(connection, path, budget)
}

fn require_schema(
    connection: &Connection,
    path: &Path,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    budget.charge(WorkUsage {
        reads: 1,
        ..WorkUsage::default()
    })?;
    let sql_bytes: Option<i64> = connection
        .query_row(
            "SELECT CASE WHEN typeof(sql)='text' THEN length(CAST(sql AS BLOB)) END
             FROM sqlite_master WHERE type='table' AND name='native_source_scrub_progress_v1'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| sql(&error))?
        .ok_or(IndexError::SnapshotUnavailable)?;
    let max_sql_bytes = i64::try_from(SCHEMA.len()).map_err(|_| IndexError::ResourceLimited)?;
    if !matches!(sql_bytes, Some(bytes) if bytes >= 0 && bytes <= max_sql_bytes) {
        return Err(IndexError::Storage(
            "native Source scrub progress schema differs".into(),
        ));
    }
    verify_schema_with_refusal(connection, path, |label| {
        CoreError::Storage(format!("native Source scrub {label} schema differs"))
    })
    .map_err(|error| IndexError::Storage(error.to_string()))
}

#[derive(Clone, Copy)]
struct Progress {
    view: ViewRef,
    owners: MapRoot,
    after: Option<OwnerKey>,
    complete: bool,
    generation: u64,
    row_digest: [u8; 32],
}

fn digest_for(
    view: ViewRef,
    owners: MapRoot,
    after: Option<OwnerKey>,
    complete: bool,
    generation: u64,
) -> Result<Vec<u8>, IndexError> {
    let fields = (
        workspace_key(view.workspace)?,
        int(view.epoch)?,
        int(view.sequence)?,
        view.digest.0,
        owners.0.map(|object| object.0.0),
        after.map(owner_map_key).map(|key| key.to_vec()),
        i64::from(complete),
    );
    if generation == 0 {
        fields_digest(DOMAIN, &fields)
    } else {
        fields_digest(PROGRESS_V2_DOMAIN, &(fields, int(generation)?))
    }
}

fn attempt_for(
    connection: &Connection,
    view: ViewRef,
    budget: &mut WorkBudget,
) -> Result<u64, IndexError> {
    budget.charge(WorkUsage {
        reads: 2,
        bytes: 64,
        ..WorkUsage::default()
    })?;
    if !attempt_table_installed(connection)? {
        return Ok(0);
    }
    let row: Option<(Option<i64>, Option<Vec<u8>>)> = connection
        .query_row(
            "SELECT CASE WHEN typeof(generation)='integer' AND generation>0 THEN generation END,
                    CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
             FROM native_source_scrub_attempt_v1 WHERE workspace=?1 AND epoch=?2 AND sequence=?3",
            params![workspace_key(view.workspace)?, int(view.epoch)?, int(view.sequence)?],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|error| sql(&error))?;
    let Some((generation, row_digest)) = row else {
        return Ok(0);
    };
    let generation = generation
        .ok_or_else(|| IndexError::Storage("Source scrub attempt generation mismatch".into()))?;
    let row_digest = row_digest
        .ok_or_else(|| IndexError::Storage("Source scrub attempt digest mismatch".into()))?;
    let expected = fields_digest(
        ATTEMPT_DOMAIN,
        &(
            workspace_key(view.workspace)?,
            int(view.epoch)?,
            int(view.sequence)?,
            generation,
        ),
    )?;
    if row_digest != expected {
        return Err(IndexError::Storage(
            "Source scrub attempt digest mismatch".into(),
        ));
    }
    uint(generation)
}

fn authenticated_view(
    connection: &Connection,
    view: ViewRef,
    budget: &mut WorkBudget,
) -> Result<MapRoot, IndexError> {
    budget.charge(WorkUsage {
        reads: 2,
        bytes: 32,
        ..WorkUsage::default()
    })?;
    let workspace = workspace_key(view.workspace)?;
    let floor = retention::exact_floor_for_epoch_by_key(connection, &workspace, view.epoch)?;
    if view.sequence < floor {
        return Err(IndexError::SnapshotUnavailable);
    }
    let selected = retention::charged_exact_view(connection, view, budget)?;
    ensure_roots_with_budget(connection, &selected, Some(budget))?;
    Ok(selected.source.owners)
}

fn read_progress(
    connection: &Connection,
    view: ViewRef,
    owners: MapRoot,
    budget: &mut WorkBudget,
) -> Result<Option<Progress>, IndexError> {
    budget.charge(WorkUsage {
        reads: 1,
        bytes: ROW_MEMORY_BYTES,
        ..WorkUsage::default()
    })?;
    let _memory = budget.reserve_memory(ROW_MEMORY_BYTES, MemoryLifetime::Temporary)?;
    let row: Option<(Option<Vec<u8>>, Option<Vec<u8>>, Option<Vec<u8>>, Option<i64>, Option<Vec<u8>>)> = connection
        .query_row(
            "SELECT
             CASE WHEN typeof(view_digest)='blob' AND length(view_digest)=32 THEN view_digest END,
             CASE WHEN owners_root IS NULL THEN NULL WHEN typeof(owners_root)='blob' AND length(owners_root)=32 THEN owners_root ELSE x'00' END,
             CASE WHEN after_key IS NULL THEN NULL WHEN typeof(after_key)='blob' AND length(after_key)=38 THEN after_key ELSE x'00' END,
             CASE WHEN typeof(complete)='integer' AND complete IN (0,1) THEN complete END,
             CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
             FROM native_source_scrub_progress_v1 WHERE workspace=?1 AND epoch=?2 AND sequence=?3",
            params![workspace_key(view.workspace)?, int(view.epoch)?, int(view.sequence)?],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        )
        .optional()
        .map_err(|error| sql(&error))?;
    let Some((identity, root, after, complete, digest)) = row else {
        return Ok(None);
    };
    let malformed = || IndexError::Storage("native Source scrub progress row mismatch".into());
    let identity: [u8; 32] = identity
        .ok_or_else(malformed)?
        .try_into()
        .map_err(|_| malformed())?;
    let root = match root {
        Some(bytes) => Some(ObjectRef(Digest(
            bytes.try_into().map_err(|_| malformed())?,
        ))),
        None => None,
    };
    let after = after
        .map(|key| owner_from_map_key(&key).map_err(|_| malformed()))
        .transpose()?;
    let complete = match complete {
        Some(0) => false,
        Some(1) => true,
        _ => return Err(malformed()),
    };
    let digest: [u8; 32] = digest
        .ok_or_else(malformed)?
        .try_into()
        .map_err(|_| malformed())?;
    let generation = attempt_for(connection, view, budget)?;
    if identity != view.digest.0
        || MapRoot(root) != owners
        || digest_for(view, owners, after, complete, generation)?.as_slice() != digest.as_slice()
    {
        return Err(malformed());
    }
    Ok(Some(Progress {
        view,
        owners,
        after,
        complete,
        generation,
        row_digest: digest,
    }))
}

/// Authenticate a completed exact-view attempt in the caller's transaction.
/// A newer but still incomplete attempt cannot settle an older roster entry.
pub(super) fn completed_at_or_after_generation(
    connection: &Connection,
    view: ViewRef,
    generation: u64,
    budget: &mut WorkBudget,
) -> Result<bool, IndexError> {
    let owners = authenticated_view(connection, view, budget)?;
    budget.charge(WorkUsage {
        reads: 2,
        ..WorkUsage::default()
    })?;
    if !schema_table_installed(connection, "native_source_scrub_progress_v1")? {
        if attempt_table_installed(connection)? {
            return Err(IndexError::Storage(
                "Source scrub attempt lacks progress table".into(),
            ));
        }
        return Ok(false);
    }
    require_schema(
        connection,
        Path::new("native Source scrub progress"),
        budget,
    )?;
    let progress = read_progress(connection, view, owners, budget)?;
    if progress.is_none() && attempt_for(connection, view, budget)? != 0 {
        return Err(IndexError::Storage(
            "Source scrub attempt lacks progress row".into(),
        ));
    }
    Ok(progress.is_some_and(|progress| {
        progress.generation > generation || (progress.generation == generation && progress.complete)
    }))
}

impl SqliteCatalog {
    /// Confirm that the authenticated history floor excludes a selected view.
    pub fn source_scrub_view_is_retired(
        &self,
        view: ViewRef,
        budget: &mut WorkBudget,
    ) -> Result<bool, IndexError> {
        budget.checkpoint()?;
        budget.charge(WorkUsage {
            reads: 2,
            bytes: 32,
            ..WorkUsage::default()
        })?;
        let mut connection = self.lock_native_budget(budget)?;
        let tx = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Deferred)
            .map_err(|error| sql(&error))?;
        let floor = retention::exact_floor_for_epoch(&tx, view.workspace, view.epoch)?;
        budget.checkpoint()?;
        tx.commit().map_err(|error| sql(&error))?;
        Ok(view.sequence < floor)
    }

    /// Observe one exact view's durable attempt, without claiming all views
    /// have been audited. A legacy progress row has generation zero.
    pub fn source_body_scrub_progress_state(
        &self,
        view: ViewRef,
        budget: &mut WorkBudget,
    ) -> Result<Option<(u64, bool)>, IndexError> {
        budget.checkpoint()?;
        let mut connection = self.lock_native_budget(budget)?;
        let read = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Deferred)
            .map_err(|error| sql(&error))?;
        let owners = authenticated_view(&read, view, budget)?;
        budget.charge(WorkUsage {
            reads: 2,
            ..WorkUsage::default()
        })?;
        if !schema_table_installed(&read, "native_source_scrub_progress_v1")? {
            if attempt_table_installed(&read)? {
                return Err(IndexError::Storage(
                    "Source scrub attempt lacks progress table".into(),
                ));
            }
            budget.checkpoint()?;
            read.commit().map_err(|error| sql(&error))?;
            return Ok(None);
        }
        require_schema(&read, self.path(), budget)?;
        let progress = read_progress(&read, view, owners, budget)?;
        if progress.is_none() && attempt_for(&read, view, budget)? != 0 {
            return Err(IndexError::Storage(
                "Source scrub attempt lacks progress row".into(),
            ));
        }
        let state = progress.map(|progress| (progress.generation, progress.complete));
        budget.checkpoint()?;
        read.commit().map_err(|error| sql(&error))?;
        Ok(state)
    }

    /// Start a fresh audit only from the observed completed generation. The
    /// generation and reset progress digest commit together, so an old page
    /// cannot advance a new audit even when the cursor returns to None.
    pub fn restart_completed_source_body_scrub_progress(
        &self,
        view: ViewRef,
        expected_generation: u64,
        budget: &mut WorkBudget,
    ) -> Result<u64, IndexError> {
        let _expected = int(expected_generation)?;
        budget.checkpoint()?;
        let mut connection = self.lock_native_budget(budget)?;
        let tx = begin(&mut connection)?;
        let owners = authenticated_view(&tx, view, budget)?;
        ensure_schema(&tx, self.path(), budget)?;
        let current =
            read_progress(&tx, view, owners, budget)?.ok_or(IndexError::SnapshotUnavailable)?;
        if !current.complete || current.generation != expected_generation {
            return Err(IndexError::Conflict);
        }
        let generation = current
            .generation
            .checked_add(1)
            .ok_or(IndexError::ResourceLimited)?;
        let generation_integer = int(generation)?;
        budget.charge(WorkUsage {
            writes: 2,
            mutations: 2,
            bytes: ROW_MEMORY_BYTES * 2,
            ..WorkUsage::default()
        })?;
        let _memory = budget.reserve_memory(ROW_MEMORY_BYTES, MemoryLifetime::Temporary)?;
        let workspace = workspace_key(view.workspace)?;
        let epoch = int(view.epoch)?;
        let sequence = int(view.sequence)?;
        let attempt_digest = fields_digest(
            ATTEMPT_DOMAIN,
            &(&workspace, epoch, sequence, generation_integer),
        )?;
        let attempt_changed = if current.generation == 0 {
            tx.execute(
                "INSERT INTO native_source_scrub_attempt_v1
                 (workspace,epoch,sequence,generation,row_digest) VALUES (?1,?2,?3,?4,?5)",
                params![
                    &workspace,
                    epoch,
                    sequence,
                    generation_integer,
                    attempt_digest
                ],
            )
        } else {
            let prior_digest = fields_digest(
                ATTEMPT_DOMAIN,
                &(&workspace, epoch, sequence, int(current.generation)?),
            )?;
            tx.execute(
                "UPDATE native_source_scrub_attempt_v1 SET generation=?4,row_digest=?5
                 WHERE workspace=?1 AND epoch=?2 AND sequence=?3 AND row_digest=?6",
                params![
                    &workspace,
                    epoch,
                    sequence,
                    generation_integer,
                    attempt_digest,
                    prior_digest
                ],
            )
        }
        .map_err(|error| sql(&error))?;
        exactly_one(attempt_changed, "restart Source scrub attempt")?;
        let progress_digest = digest_for(view, owners, None, false, generation)?;
        let progress_changed = tx
            .execute(
                "UPDATE native_source_scrub_progress_v1 SET after_key=NULL,complete=0,row_digest=?4
                 WHERE workspace=?1 AND epoch=?2 AND sequence=?3 AND row_digest=?5 AND complete=1",
                params![
                    &workspace,
                    epoch,
                    sequence,
                    progress_digest,
                    current.row_digest.as_slice()
                ],
            )
            .map_err(|error| sql(&error))?;
        exactly_one(progress_changed, "restart Source scrub progress")?;
        budget.checkpoint()?;
        tx.commit().map_err(|error| sql(&error))?;
        Ok(generation)
    }

    /// Start one explicit exact-view scrub. An existing or completed request
    /// cannot be reset by this method; resume uses the page method instead.
    pub fn start_source_body_scrub_progress(
        &self,
        view: ViewRef,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        budget.checkpoint()?;
        let mut connection = self.lock_native_budget(budget)?;
        let tx = begin(&mut connection)?;
        let owners = authenticated_view(&tx, view, budget)?;
        ensure_schema(&tx, self.path(), budget)?;
        if read_progress(&tx, view, owners, budget)?.is_some() {
            return Err(IndexError::Conflict);
        }
        budget.charge(WorkUsage {
            writes: 1,
            mutations: 1,
            bytes: ROW_MEMORY_BYTES,
            ..WorkUsage::default()
        })?;
        let _memory = budget.reserve_memory(ROW_MEMORY_BYTES, MemoryLifetime::Temporary)?;
        let digest = digest_for(view, owners, None, false, 0)?;
        let changed = tx
            .execute(
                "INSERT INTO native_source_scrub_progress_v1
                 (workspace,epoch,sequence,view_digest,owners_root,after_key,complete,row_digest)
                 VALUES (?1,?2,?3,?4,?5,NULL,0,?6)",
                params![
                    workspace_key(view.workspace)?,
                    int(view.epoch)?,
                    int(view.sequence)?,
                    view.digest.0.as_slice(),
                    owners.0.map(|object| object.0.0.to_vec()),
                    digest,
                ],
            )
            .map_err(|error| sql(&error))?;
        exactly_one(changed, "start Source scrub progress")?;
        budget.checkpoint()?;
        tx.commit().map_err(|error| sql(&error))
    }

    /// Execute one page without holding the Catalog transaction across object
    /// reads. The callback is trusted maintenance code: it must return `next`
    /// only from the authenticated scan, and `None` only after observed EOF.
    /// A crash before the final CAS repeats that page; a committed CAS proves
    /// the callback completed before progress advanced.
    pub fn with_source_body_scrub_progress_page<T>(
        &self,
        view: ViewRef,
        budget: &mut WorkBudget,
        run_page: impl FnOnce(
            MapRoot,
            Option<OwnerKey>,
            &mut WorkBudget,
        ) -> Result<(T, Option<OwnerKey>), IndexError>,
    ) -> Result<Option<T>, IndexError> {
        self.with_source_body_scrub_progress_page_at_generation(view, None, budget, run_page)
    }

    /// Execute one page only under the caller's already selected audit attempt.
    pub fn with_source_body_scrub_progress_page_at_generation<T>(
        &self,
        view: ViewRef,
        generation: Option<u64>,
        budget: &mut WorkBudget,
        run_page: impl FnOnce(
            MapRoot,
            Option<OwnerKey>,
            &mut WorkBudget,
        ) -> Result<(T, Option<OwnerKey>), IndexError>,
    ) -> Result<Option<T>, IndexError> {
        budget.checkpoint()?;
        let progress = {
            let connection = self.lock_native_budget(budget)?;
            require_schema(&connection, self.path(), budget)?;
            let owners = authenticated_view(&connection, view, budget)?;
            read_progress(&connection, view, owners, budget)?
                .ok_or(IndexError::SnapshotUnavailable)?
        };
        if generation.is_some_and(|expected| expected != progress.generation) {
            return Err(IndexError::Conflict);
        }
        if progress.complete {
            return Ok(None);
        }
        let (page, next) = run_page(progress.owners, progress.after, budget)?;
        self.advance_source_body_scrub_progress(progress, next, budget)?;
        Ok(Some(page))
    }

    fn advance_source_body_scrub_progress(
        &self,
        expected: Progress,
        next: Option<OwnerKey>,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        if next.is_some_and(|next| {
            expected
                .after
                .is_some_and(|prior| owner_map_key(next) <= owner_map_key(prior))
        }) {
            return Err(IndexError::BackendViolation(
                "Source scrub cursor did not advance".into(),
            ));
        }
        budget.checkpoint()?;
        let mut connection = self.lock_native_budget(budget)?;
        let tx = begin(&mut connection)?;
        let owners = authenticated_view(&tx, expected.view, budget)?;
        if owners != expected.owners {
            return Err(IndexError::SnapshotUnavailable);
        }
        let current = read_progress(&tx, expected.view, owners, budget)?
            .ok_or(IndexError::SnapshotUnavailable)?;
        if current.row_digest != expected.row_digest
            || current.generation != expected.generation
            || current.complete
        {
            return Err(IndexError::Conflict);
        }
        let complete = next.is_none();
        let after = next.or(expected.after);
        budget.charge(WorkUsage {
            writes: 1,
            mutations: 1,
            bytes: ROW_MEMORY_BYTES,
            ..WorkUsage::default()
        })?;
        let _memory = budget.reserve_memory(ROW_MEMORY_BYTES, MemoryLifetime::Temporary)?;
        let digest = digest_for(expected.view, owners, after, complete, expected.generation)?;
        let changed = tx
            .execute(
                "UPDATE native_source_scrub_progress_v1 SET after_key=?4,complete=?5,row_digest=?6
                 WHERE workspace=?1 AND epoch=?2 AND sequence=?3 AND row_digest=?7",
                params![
                    workspace_key(expected.view.workspace)?,
                    int(expected.view.epoch)?,
                    int(expected.view.sequence)?,
                    after.map(owner_map_key).map(|key| key.to_vec()),
                    i64::from(complete),
                    digest,
                    expected.row_digest.as_slice(),
                ],
            )
            .map_err(|error| sql(&error))?;
        if changed != 1 {
            return Err(IndexError::Conflict);
        }
        budget.checkpoint()?;
        tx.commit().map_err(|error| sql(&error))
    }
}
