//! Restart-safe, invalidated cursor for bounded roster completion checks.

use super::*;
use quanta_index_core::index::{MemoryLifetime, WorkUsage};
use rusqlite::{OptionalExtension as _, params};
use sha2::{Digest as _, Sha256};

const DOMAIN: &[u8] = b"qidx.native.source-scrub-roster-verification.v1";
const MAX_PAYLOAD_BYTES: i64 = 2048;
const ROW_BYTES: u64 = 4096;

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS native_source_scrub_roster_verification_v1 (
    singleton INTEGER PRIMARY KEY NOT NULL CHECK(singleton=1),
    cycle INTEGER NOT NULL CHECK(typeof(cycle)='integer' AND cycle>=0),
    payload BLOB NOT NULL CHECK(typeof(payload)='blob' AND length(payload) BETWEEN 1 AND 2048),
    row_digest BLOB NOT NULL CHECK(typeof(row_digest)='blob' AND length(row_digest)=32)
) WITHOUT ROWID;
CREATE TRIGGER IF NOT EXISTS native_source_scrub_roster_verification_insert_v1
AFTER INSERT ON native_source_scrub_roster_entry_v1
BEGIN
    DELETE FROM native_source_scrub_roster_verification_v1 WHERE cycle=NEW.cycle;
END;
CREATE TRIGGER IF NOT EXISTS native_source_scrub_roster_verification_update_v1
AFTER UPDATE ON native_source_scrub_roster_entry_v1
BEGIN
    DELETE FROM native_source_scrub_roster_verification_v1
     WHERE cycle=OLD.cycle OR cycle=NEW.cycle;
END;
CREATE TRIGGER IF NOT EXISTS native_source_scrub_roster_verification_delete_v1
AFTER DELETE ON native_source_scrub_roster_entry_v1
BEGIN
    DELETE FROM native_source_scrub_roster_verification_v1 WHERE cycle=OLD.cycle;
END;
";

pub(super) const OBJECTS: &[(&str, &str, &str)] = &[(
    "table",
    "native_source_scrub_roster_verification_v1",
    "native Source scrub roster verification",
)];
pub(super) const TRIGGERS: &[&str] = &[
    "native_source_scrub_roster_verification_insert_v1",
    "native_source_scrub_roster_verification_update_v1",
    "native_source_scrub_roster_verification_delete_v1",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Cursor {
    pub cycle: u64,
    pub expected_schedule_digest: [u8; 32],
    pub total: u64,
    pub seen: u64,
    pub after: Option<(WorkspaceKey, u64, u64)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct VerificationWitness {
    pub cursor: Cursor,
    pub reusable: bool,
}
quanta_index_contract::native_serde_struct!([serde_identifier] Cursor {
    cycle: u64,
    expected_schedule_digest: [u8; 32],
    total: u64,
    seen: u64,
    after: Option<(WorkspaceKey, u64, u64)>,
});

impl Cursor {
    fn validate(self) -> Result<(), IndexError> {
        let _cycle = int(self.cycle)?;
        let _total = int(self.total)?;
        let _seen = int(self.seen)?;
        if self.seen > self.total || (self.seen == 0) != self.after.is_none() {
            return Err(IndexError::Storage(
                "Source scrub roster verification cursor shape mismatch".into(),
            ));
        }
        if let Some((workspace, epoch, sequence)) = self.after {
            let _workspace = workspace_key(workspace)?;
            let _epoch = int(epoch)?;
            let _sequence = int(sequence)?;
        }
        Ok(())
    }
}

fn cursor_digest(cycle: u64, payload: &[u8]) -> Result<[u8; 32], IndexError> {
    let mut hash = Sha256::new();
    hash.update(DOMAIN);
    serde_json::to_writer(&mut hash, &(cycle, payload)).map_err(|error| {
        IndexError::Storage(format!(
            "encode Source scrub roster verification digest: {error}"
        ))
    })?;
    Ok(hash.finalize().into())
}

fn schema_version(connection: &Connection) -> Result<i32, IndexError> {
    connection
        .pragma_query_value(None, "schema_version", |row| row.get(0))
        .map_err(|error| sql(&error))
}

pub(super) fn is_schema_object(kind: &str, name: &str) -> bool {
    OBJECTS
        .iter()
        .any(|(expected_kind, expected_name, _)| *expected_kind == kind && *expected_name == name)
        || kind == "trigger" && TRIGGERS.contains(&name)
}

pub(super) const fn schema_object_count() -> usize {
    OBJECTS.len() + TRIGGERS.len()
}

pub(super) fn verify_schema_with_refusal(
    connection: &Connection,
    path: &Path,
    refusal: impl Fn(&str) -> CoreError,
) -> Result<(), CoreError> {
    crate::connection::verify_installed_schema_objects_with_refusal(
        connection,
        path,
        SCHEMA,
        OBJECTS,
        |label| refusal(label),
    )?;
    verify_trigger_definitions(connection, path, SCHEMA, TRIGGERS, || {
        refusal("native Source scrub roster verification trigger")
    })
}

pub(super) fn verify_trigger_definitions(
    connection: &Connection,
    path: &Path,
    schema: &str,
    triggers: &[&str],
    refusal: impl Fn() -> CoreError,
) -> Result<(), CoreError> {
    let compact = |sql: &str| sql.split_whitespace().collect::<String>();
    for name in triggers {
        let prefix = format!("CREATE TRIGGER IF NOT EXISTS {name}");
        let start = schema.find(&prefix).ok_or_else(|| {
            CoreError::Storage(format!(
                "canonical Source scrub roster verification schema lacks {name}"
            ))
        })?;
        let tail = &schema[start..];
        let end = tail.find("END;").ok_or_else(|| {
            CoreError::Storage(format!(
                "canonical Source scrub roster verification trigger {name} is incomplete"
            ))
        })?;
        let expected =
            tail[..end + 3].replacen("CREATE TRIGGER IF NOT EXISTS", "CREATE TRIGGER", 1);
        let installed: String = connection
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='trigger' AND name=?1",
                params![*name],
                |row| row.get(0),
            )
            .map_err(|error| {
                engine_error(
                    "read Source scrub roster verification trigger",
                    path,
                    &error,
                )
            })?;
        if compact(&installed) != compact(&expected) {
            return Err(refusal());
        }
    }
    Ok(())
}

/// The optional extension is either absent or complete and canonical.
pub(super) fn read(
    connection: &Connection,
    budget: &mut WorkBudget,
) -> Result<(bool, Option<VerificationWitness>), IndexError> {
    budget.charge(WorkUsage {
        reads: 1,
        ..WorkUsage::default()
    })?;
    let maximum_sql = i64::try_from(SCHEMA.len()).map_err(|_| IndexError::ResourceLimited)?;
    let (count, malformed): (i64, i64) = connection
        .query_row(
            "SELECT count(*),COALESCE(sum(CASE WHEN
                ((name='native_source_scrub_roster_verification_v1' AND type='table')
                 OR (name IN ('native_source_scrub_roster_verification_insert_v1','native_source_scrub_roster_verification_update_v1','native_source_scrub_roster_verification_delete_v1') AND type='trigger'))
                AND typeof(sql)='text' AND octet_length(sql) BETWEEN 1 AND ?1
                THEN 0 ELSE 1 END),0)
             FROM sqlite_master WHERE name COLLATE NOCASE IN ('native_source_scrub_roster_verification_v1','native_source_scrub_roster_verification_insert_v1','native_source_scrub_roster_verification_update_v1','native_source_scrub_roster_verification_delete_v1')",
            params![maximum_sql],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|error| sql(&error))?;
    if count == 0 {
        return Ok((false, None));
    }
    if count != i64::try_from(schema_object_count()).map_err(|_| IndexError::ResourceLimited)?
        || malformed != 0
    {
        return Err(IndexError::Storage(
            "partial Source scrub roster verification schema".into(),
        ));
    }
    verify_schema_with_refusal(
        connection,
        Path::new("native Source scrub roster verification"),
        |label| CoreError::Storage(format!("{label} schema differs")),
    )
    .map_err(|error| IndexError::Storage(error.to_string()))?;
    budget.charge(WorkUsage {
        reads: 1,
        ..WorkUsage::default()
    })?;
    let base_count: i64 = connection
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE name IN ('native_source_scrub_roster_cycle_v1','native_source_scrub_roster_entry_v1','native_source_scrub_roster_pending_v1')",
            [],
            |row| row.get(0),
        )
        .map_err(|error| sql(&error))?;
    if base_count != 3 {
        return Err(IndexError::Storage(
            "Source scrub roster verification lacks a complete roster schema".into(),
        ));
    }
    budget.charge(WorkUsage {
        reads: 1,
        bytes: ROW_BYTES,
        ..WorkUsage::default()
    })?;
    let _memory = budget.reserve_memory(ROW_BYTES, MemoryLifetime::Temporary)?;
    let row: Option<(i64, Option<Vec<u8>>, Option<Vec<u8>>)> = connection
        .query_row(
            "SELECT cycle,CASE WHEN typeof(payload)='blob' AND length(payload) BETWEEN 1 AND ?1 THEN payload END,CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END FROM native_source_scrub_roster_verification_v1 WHERE singleton=1",
            params![MAX_PAYLOAD_BYTES],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|error| sql(&error))?;
    let (cycle, payload, row_digest) = match row {
        None => return Ok((true, None)),
        Some((cycle, Some(payload), Some(row_digest))) => (cycle, payload, row_digest),
        Some(_) => {
            return Err(IndexError::Storage(
                "Source scrub roster verification row shape mismatch".into(),
            ));
        }
    };
    let cycle = uint(cycle)?;
    if cursor_digest(cycle, &payload)?.as_slice() != row_digest {
        return Err(IndexError::Storage(
            "Source scrub roster verification row digest mismatch".into(),
        ));
    }
    let (cursor, reusable) = match payload.first() {
        Some(b'[') => {
            let (saved_version, cursor): (i32, Cursor) = decode(&payload)?;
            if encode(&(saved_version, cursor))? != payload {
                return Err(IndexError::Storage(
                    "Source scrub roster verification cursor is not canonical".into(),
                ));
            }
            budget.charge(WorkUsage {
                reads: 1,
                ..WorkUsage::default()
            })?;
            (cursor, saved_version == schema_version(connection)?)
        }
        Some(b'{') => {
            // The original map payload has no schema cookie. Authenticate its
            // identity, then force a fresh scan before reusing any prefix.
            let cursor: Cursor = decode(&payload)?;
            if encode(&cursor)? != payload {
                return Err(IndexError::Storage(
                    "Source scrub roster verification cursor is not canonical".into(),
                ));
            }
            (cursor, false)
        }
        _ => {
            return Err(IndexError::Storage(
                "Source scrub roster verification cursor shape mismatch".into(),
            ));
        }
    };
    cursor.validate().map_err(|error| {
        IndexError::Storage(format!(
            "Source scrub roster verification cursor is invalid: {error}"
        ))
    })?;
    if cursor.cycle != cycle {
        return Err(IndexError::Storage(
            "Source scrub roster verification cursor is not canonical".into(),
        ));
    }
    Ok((true, Some(VerificationWitness { cursor, reusable })))
}

pub(super) fn save_usage(installed: bool) -> Result<WorkUsage, IndexError> {
    let ddl_bytes = if installed {
        0
    } else {
        u64::try_from(SCHEMA.len()).map_err(|_| IndexError::ResourceLimited)?
    };
    let writes = if installed { 1 } else { 2 };
    Ok(WorkUsage {
        reads: 1,
        writes,
        mutations: writes,
        bytes: ROW_BYTES
            .checked_add(ddl_bytes)
            .ok_or(IndexError::ResourceLimited)?,
        ..WorkUsage::default()
    })
}

/// Caller holds the same writer transaction used to inspect the roster page.
pub(super) fn save(
    connection: &Connection,
    installed: bool,
    cursor: Cursor,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    cursor.validate()?;
    let _memory = budget.reserve_memory(ROW_BYTES, MemoryLifetime::Temporary)?;
    budget.charge(save_usage(installed)?)?;
    if !installed {
        connection
            .execute_batch(SCHEMA)
            .map_err(|error| sql(&error))?;
    }
    // The initial save creates four schema objects. Bind the resulting cookie.
    let payload = encode(&(schema_version(connection)?, cursor))?;
    if i64::try_from(payload.len()).map_err(|_| IndexError::ResourceLimited)? > MAX_PAYLOAD_BYTES {
        return Err(IndexError::ResourceLimited);
    }
    let checksum = cursor_digest(cursor.cycle, &payload)?;
    exactly_one(
        connection
            .execute(
                "INSERT INTO native_source_scrub_roster_verification_v1(singleton,cycle,payload,row_digest) VALUES (1,?1,?2,?3) ON CONFLICT(singleton) DO UPDATE SET cycle=excluded.cycle,payload=excluded.payload,row_digest=excluded.row_digest",
                params![int(cursor.cycle)?, payload, checksum.as_slice()],
            )
            .map_err(|error| sql(&error))?,
        "save Source scrub roster verification cursor",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use quanta_index_core::index::WorkLimits;
    use std::time::Duration;

    fn budget() -> WorkBudget {
        WorkBudget::with_request(
            WorkLimits {
                reads: 100,
                writes: 100,
                bytes: 1_048_576,
                mutations: 100,
            },
            quanta_index_core::RequestBudgetV1::for_duration(Duration::from_secs(30)),
        )
    }

    #[test]
    fn entry_sql_mutations_invalidate_the_saved_cursor() -> Result<(), IndexError> {
        let connection = Connection::open_in_memory().map_err(|error| sql(&error))?;
        connection
            .execute_batch(super::super::source_scrub_roster::SCHEMA)
            .map_err(|error| sql(&error))?;
        let seeded = connection
            .execute(
                "INSERT INTO native_source_scrub_roster_cycle_v1(cycle,state,total,settled,row_digest) VALUES (0,0,1,0,zeroblob(32)),(1,0,1,0,zeroblob(32))",
                [],
            )
            .map_err(|error| sql(&error))?;
        assert_eq!(seeded, 2);
        let cursor = Cursor {
            cycle: 0,
            expected_schedule_digest: [0x5a; 32],
            total: 0,
            seen: 0,
            after: None,
        };
        let payload = b"canonical-payload";
        assert_eq!(
            cursor_digest(0, payload)?.to_vec(),
            fields_digest(DOMAIN, &(0_u64, payload.as_slice()))?
        );
        save(&connection, false, cursor, &mut budget())?;
        assert_eq!(
            read(&connection, &mut budget())?,
            (
                true,
                Some(VerificationWitness {
                    cursor,
                    reusable: true,
                })
            )
        );

        let inserted = connection
            .execute(
                "INSERT INTO native_source_scrub_roster_entry_v1(cycle,workspace,epoch,sequence,identity_digest,outcome,terminal_unix_ms,row_digest) VALUES (0,x'01',0,0,zeroblob(32),0,NULL,zeroblob(32))",
                [],
            )
            .map_err(|error| sql(&error))?;
        assert_eq!(inserted, 1);
        assert_eq!(read(&connection, &mut budget())?, (true, None));

        save(&connection, true, cursor, &mut budget())?;
        let moved = connection
            .execute(
                "UPDATE native_source_scrub_roster_entry_v1 SET cycle=1 WHERE cycle=0",
                [],
            )
            .map_err(|error| sql(&error))?;
        assert_eq!(moved, 1);
        assert_eq!(read(&connection, &mut budget())?, (true, None));

        save(
            &connection,
            true,
            Cursor { cycle: 1, ..cursor },
            &mut budget(),
        )?;
        let updated = connection
            .execute(
                "UPDATE native_source_scrub_roster_entry_v1 SET outcome=1,terminal_unix_ms=7 WHERE cycle=1",
                [],
            )
            .map_err(|error| sql(&error))?;
        assert_eq!(updated, 1);
        assert_eq!(read(&connection, &mut budget())?, (true, None));

        save(
            &connection,
            true,
            Cursor { cycle: 1, ..cursor },
            &mut budget(),
        )?;
        let deleted = connection
            .execute(
                "DELETE FROM native_source_scrub_roster_entry_v1 WHERE cycle=1",
                [],
            )
            .map_err(|error| sql(&error))?;
        assert_eq!(deleted, 1);
        assert_eq!(read(&connection, &mut budget())?, (true, None));
        Ok(())
    }

    #[test]
    fn old_map_payload_is_authenticated_but_never_reused() -> Result<(), IndexError> {
        let connection = Connection::open_in_memory().map_err(|error| sql(&error))?;
        connection
            .execute_batch(super::super::source_scrub_roster::SCHEMA)
            .map_err(|error| sql(&error))?;
        let cursor = Cursor {
            cycle: 0,
            expected_schedule_digest: [0x5a; 32],
            total: 0,
            seen: 0,
            after: None,
        };
        save(&connection, false, cursor, &mut budget())?;
        let old_payload = encode(&cursor)?;
        let old_digest = cursor_digest(cursor.cycle, &old_payload)?;
        let changed = connection
            .execute(
                "UPDATE native_source_scrub_roster_verification_v1 SET payload=?1,row_digest=?2 WHERE singleton=1",
                params![old_payload, old_digest.as_slice()],
            )
            .map_err(|error| sql(&error))?;
        assert_eq!(changed, 1);
        assert_eq!(
            read(&connection, &mut budget())?,
            (
                true,
                Some(VerificationWitness {
                    cursor,
                    reusable: false,
                })
            )
        );
        Ok(())
    }
}
