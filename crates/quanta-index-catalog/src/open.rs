//! Opening the catalog: the connection with its pragmas, then every
//! table's schema, so a catalog is whole from its first open.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use quanta_index_core::{CoreError, index::MemoryLease};
use rusqlite::{Connection, TransactionBehavior, limits::Limit};

use crate::connection::{
    CatalogClockPort, SqliteCatalog, SystemCatalogClock, configure_connection, engine_error,
    open_connection,
};
use crate::io_admission::{CatalogConnectionOwner, CatalogIoAdmission, ScopeLease};
use crate::writer_cache::{CatalogWriterCacheObservation, CatalogWriterCachePolicy};

impl SqliteCatalog {
    /// Open (creating if needed) the catalog under `state_root/catalog/`.
    ///
    /// `busy_timeout` is how long a write waits on a held lock before it is
    /// answered typed; the caller maps it from its own deadline. Lease
    /// decisions read the wall clock.
    pub fn open(state_root: &Path, busy_timeout: Duration) -> Result<Self, CoreError> {
        Self::open_with_clock(state_root, busy_timeout, Arc::new(SystemCatalogClock))
    }

    /// Open with an explicit lease-decision clock (TOPT-01 / PO-3):
    /// production passes [`SystemCatalogClock`], tests a scripted clock.
    pub fn open_with_clock(
        state_root: &Path,
        busy_timeout: Duration,
        clock: Arc<dyn CatalogClockPort>,
    ) -> Result<Self, CoreError> {
        Self::open_with_clock_and_admission(state_root, busy_timeout, clock, None, None, false)
    }

    /// Select an already registered VFS and retain its I/O custody through
    /// initialization, every Catalog operation, and native connection close.
    /// No registration or open failure falls back to the default VFS.
    pub fn open_with_io_admission(
        state_root: &Path,
        busy_timeout: Duration,
        admission: Arc<dyn CatalogIoAdmission>,
    ) -> Result<Self, CoreError> {
        Self::open_with_clock_and_admission(
            state_root,
            busy_timeout,
            Arc::new(SystemCatalogClock),
            Some(admission),
            None,
            false,
        )
    }

    /// Open with the stock SQLite VFS while retaining the supplied admission
    /// owner and entering its operation and checked-close scopes. Regular
    /// read-session lock files still use that owner. The caller must first
    /// establish kernel-enforced quota for the whole mutable StateRoot: stock
    /// SQLite does not invoke native per-file capacity callbacks.
    pub fn open_with_stock_vfs_and_io_admission(
        state_root: &Path,
        busy_timeout: Duration,
        admission: Arc<dyn CatalogIoAdmission>,
    ) -> Result<Self, CoreError> {
        Self::open_with_clock_and_admission(
            state_root,
            busy_timeout,
            Arc::new(SystemCatalogClock),
            Some(admission),
            None,
            true,
        )
    }

    /// Open with an explicitly funded writer page-cache target. The retained
    /// lease belongs to this exact native connection until checked close.
    pub fn open_with_io_admission_and_writer_cache(
        state_root: &Path,
        busy_timeout: Duration,
        admission: Arc<dyn CatalogIoAdmission>,
        policy: CatalogWriterCachePolicy,
        memory: MemoryLease,
    ) -> Result<Self, CoreError> {
        Self::open_with_clock_and_admission(
            state_root,
            busy_timeout,
            Arc::new(SystemCatalogClock),
            Some(admission),
            Some((policy, memory)),
            false,
        )
    }

    /// Stock-VFS variant of the funded writer-cache open. The admission and
    /// cache leases retain their original lifetime and close semantics.
    pub fn open_with_stock_vfs_and_io_admission_and_writer_cache(
        state_root: &Path,
        busy_timeout: Duration,
        admission: Arc<dyn CatalogIoAdmission>,
        policy: CatalogWriterCachePolicy,
        memory: MemoryLease,
    ) -> Result<Self, CoreError> {
        Self::open_with_clock_and_admission(
            state_root,
            busy_timeout,
            Arc::new(SystemCatalogClock),
            Some(admission),
            Some((policy, memory)),
            true,
        )
    }

    fn open_with_clock_and_admission(
        state_root: &Path,
        busy_timeout: Duration,
        clock: Arc<dyn CatalogClockPort>,
        admission: Option<Arc<dyn CatalogIoAdmission>>,
        cache: Option<(CatalogWriterCachePolicy, MemoryLease)>,
        stock_vfs: bool,
    ) -> Result<Self, CoreError> {
        if cache.is_some() && admission.is_none() {
            return Err(CoreError::InvalidContract(
                "funded catalog writer cache requires I/O admission".into(),
            ));
        }
        let policy = cache.as_ref().map(|(policy, _memory)| *policy);
        if let Some((policy, memory)) = cache.as_ref() {
            policy.validate()?;
            if memory.bytes() != policy.reservation_bytes()? {
                return Err(CoreError::InvalidContract(
                    "catalog writer cache lease differs from requested bytes".into(),
                ));
            }
        }
        let _scope = ScopeLease::enter(admission.as_ref(), None);
        let vfs_name = if stock_vfs {
            None
        } else {
            admission.as_ref().map(|owner| owner.vfs_name())
        };
        let (connection, path) = open_connection(state_root, vfs_name, stock_vfs)?;
        let mut owner = match (admission, cache) {
            (Some(admission), Some((_policy, memory))) => {
                CatalogConnectionOwner::new_with_cache(connection, admission, memory)
            }
            (admission, None) => CatalogConnectionOwner::new(connection, admission),
            (None, Some(_)) => {
                return Err(CoreError::InvalidContract(
                    "funded catalog writer cache requires I/O admission".into(),
                ));
            }
        };
        let (writer_cache, pin_data_version, native_extensions) = {
            let connection = owner.initialization_connection()?;
            if stock_vfs {
                configure_stock_writer(connection, &path)?;
            }
            configure_connection(connection, &path, busy_timeout)?;
            let writer_cache: Option<CatalogWriterCacheObservation> = policy
                .map(|policy| crate::writer_cache::apply(connection, &path, policy))
                .transpose()?;
            // Lock before classifying the root. Two concurrent first opens must
            // not both observe an empty catalog and independently decide to seed
            // its first fence row.
            let initialization = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| engine_error("begin catalog initialization", &path, &error))?;
            // Reject an older native source-capture meaning before any DDL, seed,
            // or recovery can rewrite its claims. A marker-validated runtime is
            // not the only consumer of this Catalog constructor.
            let native_first_birth =
                crate::native::preflight_capture_format(&initialization, &path)?;
            let legacy_tables: i64 = initialization
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN
                 ('idempotency_v1', 'catalog_sequence_v1')",
                    [],
                    |row| row.get(0),
                )
                .map_err(|error| engine_error("inspect legacy catalog tables", &path, &error))?;
            if legacy_tables != 0 {
                return Err(CoreError::Storage(format!(
                    "catalog: {} contains unsupported legacy catalog tables; this build has no migration reader",
                    path.display()
                )));
            }
            // Any pre-existing table means this is not a pristine catalog.
            // An allowlist of today's journal tables would misclassify a retained
            // auxiliary-only (or future-domain) root and silently reuse fences.
            let existing_tables: i64 = initialization
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table'",
                    [],
                    |row| row.get(0),
                )
                .map_err(|error| engine_error("inspect existing catalog tables", &path, &error))?;
            let fresh_root = existing_tables == 0;
            // DDL and allocator seeding are one durable decision. In particular,
            // interruption before the first fence row must not strand a new root
            // with only some current tables, which would look like an older root
            // and (correctly) refuse implicit fence re-seeding on the next open.
            initialization
                .execute_batch(crate::idempotency::SCHEMA)
                .map_err(|error| engine_error("create idempotency schema", &path, &error))?;
            crate::idempotency::verify_installed_schema(&initialization, &path)?;
            initialization
                .execute_batch(crate::sequence::SCHEMA)
                .map_err(|error| engine_error("create sequence schema", &path, &error))?;
            crate::sequence::verify_installed_schema(&initialization, &path)?;
            initialization
                .execute_batch(crate::auxiliary::SCHEMA)
                .map_err(|error| engine_error("create auxiliary schema", &path, &error))?;
            crate::auxiliary::verify_installed_schema(&initialization, &path)?;
            initialization
                .execute_batch(crate::candidate::SCHEMA)
                .map_err(|error| engine_error("create repomap candidate schema", &path, &error))?;
            crate::candidate::verify_installed_schema(&initialization, &path)?;
            let native_extensions =
                crate::native::initialize(&initialization, &path, native_first_birth)?;
            crate::idempotency::seed_fence_allocator(&initialization, &path, fresh_root)?;
            // A missing or recast GC floor must refuse before recovery mutates
            // journal rows or clears old mutation leases.
            crate::sequence::verify_gc_floor_domain_integrity(&initialization, &path)?;
            // Reconcile the sequence allocator before recovery allocates abort
            // events. Recovery, lease cleanup, and the final integrity pass all
            // share this transaction: a failed open must not publish a partial
            // recovery or a partially initialized schema.
            crate::sequence::seed_allocator(&initialization, &path)?;
            crate::sequence::reconcile(&initialization, &path)?;
            // Crash recovery (S21-04): the state root admits one writer at a
            // time, so any unfinished journal row found here belongs to a dead
            // process and is aborted before the catalog answers anything.
            let _recovered = crate::idempotency::recover_unfinished_rows(&initialization, &path)?;
            let _leases =
                crate::idempotency::release_stale_mutation_leases(&initialization, &path)?;
            crate::integrity::verify_integrity(&initialization, &path)?;
            let pin_data_version = crate::native::certify_open_pin_rows(&initialization, &path)?;
            initialization
                .commit()
                .map_err(|error| engine_error("commit catalog initialization", &path, &error))?;
            (writer_cache, pin_data_version, native_extensions)
        };
        Ok(Self {
            connection: owner,
            path,
            clock,
            writer_cache,
            pin_data_version: std::sync::atomic::AtomicI64::new(pin_data_version),
            native_quarantine_schema: std::sync::atomic::AtomicU8::new(native_extensions.0),
            native_source_stage_schema: std::sync::atomic::AtomicBool::new(native_extensions.1),
            unsealed_source_capture: std::sync::Mutex::new(None),
            transient_source_body_quarantines: std::sync::RwLock::new(
                std::collections::BTreeMap::new(),
            ),
            abandoned_read_pins: std::sync::Mutex::new(Vec::new()),
            maintenance_demand: std::sync::Mutex::new(
                crate::native::MaintenanceDemandState::default(),
            ),
        })
    }
}

fn configure_stock_writer(connection: &Connection, path: &Path) -> Result<(), CoreError> {
    // Catalog operates on its main database and a TEMP schema. Keep the TEMP
    // database in memory and prevent ATTACH from adding another database path.
    let forces_file_temp: bool = connection
        .query_row(
            "SELECT sqlite_compileoption_used('TEMP_STORE=0')",
            [],
            |row| row.get(0),
        )
        .map_err(|error| engine_error("inspect SQLite temp storage build policy", path, &error))?;
    if forces_file_temp {
        return Err(CoreError::Storage(format!(
            "catalog: {} SQLite build forces file-backed temporary storage",
            path.display()
        )));
    }
    let _previous_attached_limit = connection
        .set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)
        .map_err(|error| engine_error("disable attached databases", path, &error))?;
    connection
        .pragma_update(None, "temp_store", "MEMORY")
        .map_err(|error| engine_error("set temp_store", path, &error))?;

    let attached_limit = connection
        .limit(Limit::SQLITE_LIMIT_ATTACHED)
        .map_err(|error| engine_error("read attached database limit", path, &error))?;
    let temp_store: i64 = connection
        .pragma_query_value(None, "temp_store", |row| row.get(0))
        .map_err(|error| engine_error("read temp_store", path, &error))?;
    if attached_limit != 0 || temp_store != 2 {
        return Err(CoreError::Storage(format!(
            "catalog: {} stock writer requires no attached databases and temp_store=MEMORY",
            path.display()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::time::Duration;

    use quanta_index_core::CoreError;

    use super::SqliteCatalog;
    use crate::connection::{CATALOG_FILE_NAME, catalog_dir};

    #[cfg(unix)]
    #[test]
    fn stock_driver_creates_private_database_and_rejects_hardlinks() -> Result<(), Box<dyn Error>> {
        use std::os::unix::fs::MetadataExt as _;

        let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?;
        let directory = catalog_dir(root.path());
        let (writer, path) = crate::connection::open_connection(root.path(), None, true)?;
        writer.execute_batch(
            "PRAGMA journal_mode=WAL; CREATE TABLE fixture(value); INSERT INTO fixture VALUES (37)",
        )?;
        assert_eq!(std::fs::metadata(&directory)?.mode() & 0o777, 0o700);
        for name in [
            CATALOG_FILE_NAME,
            "catalog-v1.sqlite-wal",
            "catalog-v1.sqlite-shm",
        ] {
            let metadata = std::fs::metadata(directory.join(name))?;
            assert_eq!(metadata.mode() & 0o777, 0o600, "{name}");
            assert_eq!(metadata.nlink(), 1, "{name}");
        }
        writer.close().map_err(|(_connection, error)| error)?;
        let (reopened, _) = crate::connection::open_connection(root.path(), None, true)?;
        let value: i64 = reopened.query_row("SELECT value FROM fixture", [], |row| row.get(0))?;
        assert_eq!(value, 37);
        reopened.close().map_err(|(_connection, error)| error)?;

        std::fs::hard_link(&path, directory.join("outside-catalog-role.sqlite"))?;
        assert!(matches!(
            crate::connection::open_connection(root.path(), None, true),
            Err(CoreError::Storage(message)) if message.contains("single-link")
        ));
        Ok(())
    }

    #[test]
    fn stock_driver_refuses_symlinked_catalog_database() -> Result<(), Box<dyn Error>> {
        use std::os::unix::fs::PermissionsExt as _;

        let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?;
        let directory = catalog_dir(root.path());
        std::fs::create_dir_all(&directory)?;
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700))?;
        let real = directory.join("actual.sqlite");
        rusqlite::Connection::open(&real)?.execute_batch("CREATE TABLE fixture(value INTEGER)")?;
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600))?;
        let link = directory.join(CATALOG_FILE_NAME);
        std::os::unix::fs::symlink(&real, &link)?;
        assert!(matches!(
            crate::connection::open_connection(root.path(), None, true),
            Err(CoreError::Storage(_))
        ));
        for driver in [None, Some("unix")] {
            if !matches!(
                crate::connection::open_connection(root.path(), driver, false),
                Err(CoreError::Storage(_))
            ) {
                return Err("symlinked catalog database was opened".into());
            }
        }
        std::fs::remove_file(&link)?;
        std::fs::rename(&real, &link)?;
        let (stock, _) = crate::connection::open_connection(root.path(), None, true)?;
        assert_eq!(
            stock.query_row("SELECT count(*) FROM fixture", [], |row| row
                .get::<_, i64>(0))?,
            0
        );
        stock.close().map_err(|(_connection, error)| error)?;
        for driver in [None, Some("unix")] {
            let (connection, _) = crate::connection::open_connection(root.path(), driver, false)?;
            let count: i64 =
                connection.query_row("SELECT count(*) FROM fixture", [], |row| row.get(0))?;
            if count != 0 {
                return Err("regular catalog database changed".into());
            }
        }
        Ok(())
    }

    #[test]
    fn auxiliary_only_existing_catalog_must_not_seed_a_new_fence() -> Result<(), Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        let directory = catalog_dir(root.path());
        std::fs::create_dir_all(&directory)?;
        let path = directory.join(CATALOG_FILE_NAME);
        let connection = rusqlite::Connection::open(&path)?;
        connection.execute_batch(crate::auxiliary::SCHEMA)?;
        drop(connection);

        if !matches!(
            SqliteCatalog::open(root.path(), Duration::from_millis(100)),
            Err(CoreError::Storage(message)) if message.contains("no durable fence allocator row")
        ) {
            return Err("existing auxiliary-only catalog was classified as fresh".into());
        }
        let connection = rusqlite::Connection::open(path)?;
        let created_journal: i64 = connection.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'idempotency_v2'",
            [],
            |row| row.get(0),
        )?;
        if created_journal != 0 {
            return Err("failed open must roll back current journal creation".into());
        }
        Ok(())
    }

    #[test]
    fn malformed_auxiliary_table_or_index_must_refuse_open() -> Result<(), Box<dyn Error>> {
        for mutation in ["rows", "tracks", "index"] {
            let root = tempfile::tempdir()?;
            let catalog = SqliteCatalog::open(root.path(), Duration::from_millis(100))?;
            drop(catalog);
            let path = catalog_dir(root.path()).join(CATALOG_FILE_NAME);
            let connection = rusqlite::Connection::open(path)?;
            let mutation_sql = match mutation {
                "rows" => {
                    "DROP TABLE auxiliary_rows_v1;
                     CREATE TABLE auxiliary_rows_v1 (
                       domain TEXT NOT NULL, repo_id TEXT NOT NULL,
                       revision_id TEXT NOT NULL, generation INTEGER NOT NULL,
                       family TEXT NOT NULL, row_key BLOB NOT NULL,
                       value BLOB NOT NULL, row_sha256 BLOB NOT NULL);"
                }
                "tracks" => {
                    "DROP TABLE auxiliary_tracks_v1;
                     CREATE TABLE auxiliary_tracks_v1 (
                       repo_id TEXT NOT NULL, revision_id TEXT NOT NULL,
                       track TEXT NOT NULL, value BLOB NOT NULL,
                       row_sha256 BLOB NOT NULL);"
                }
                "index" => {
                    "DROP INDEX auxiliary_rows_v1_by_generation;
                     CREATE INDEX auxiliary_rows_v1_by_generation
                       ON auxiliary_rows_v1 (domain);"
                }
                _ => return Err("unknown auxiliary fixture".into()),
            };
            connection.execute_batch(mutation_sql)?;
            drop(connection);
            if !matches!(
                SqliteCatalog::open(root.path(), Duration::from_millis(100)),
                Err(CoreError::Storage(message)) if message.contains("unsupported auxiliary")
            ) {
                return Err(format!("malformed auxiliary {mutation} schema was accepted").into());
            }
        }
        Ok(())
    }

    #[test]
    fn malformed_journal_or_sequence_schema_must_refuse_open() -> Result<(), Box<dyn Error>> {
        for (mutation, mutation_sql) in [
            (
                "lease",
                "DROP TABLE mutation_lease_v1;
                 CREATE TABLE mutation_lease_v1 (
                   scope TEXT NOT NULL, owner TEXT NOT NULL,
                   fence_token INTEGER NOT NULL, deadline_ms INTEGER NOT NULL,
                   row_sha256 BLOB NOT NULL CHECK (length(row_sha256) = 32));",
            ),
            (
                "sequence allocator",
                "DROP TABLE catalog_sequence_v2;
                 CREATE TABLE catalog_sequence_v2 (
                   id INTEGER PRIMARY KEY CHECK (id = 1), next INTEGER,
                   exhausted INTEGER NOT NULL,
                   row_sha256 BLOB NOT NULL CHECK (length(row_sha256) = 32));",
            ),
            (
                "event index",
                "DROP INDEX catalog_sequence_event_v2_identity_sequence;
                 CREATE INDEX catalog_sequence_event_v2_identity_sequence
                   ON catalog_sequence_event_v2 (identity_digest);",
            ),
        ] {
            let root = tempfile::tempdir()?;
            let catalog = SqliteCatalog::open(root.path(), Duration::from_millis(100))?;
            drop(catalog);
            let path = catalog_dir(root.path()).join(CATALOG_FILE_NAME);
            let connection = rusqlite::Connection::open(path)?;
            connection.execute_batch(mutation_sql)?;
            drop(connection);
            if !matches!(
                SqliteCatalog::open(root.path(), Duration::from_millis(100)),
                Err(CoreError::Storage(message)) if message.contains("unsupported")
            ) {
                return Err(format!("malformed {mutation} schema was accepted").into());
            }
        }
        Ok(())
    }
}
