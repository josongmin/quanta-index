//! Catalog-written membership evidence for bounded read-only roster EOF.

use super::super::source_scrub_roster_verification as verification;
use super::*;

const DOMAIN: &[u8] = b"qidx.native.source-scrub-roster-membership.v1";
const WITNESS_BYTES: u64 = 128;
pub(super) const ARM_WORK: WorkUsage = WorkUsage {
    reads: 4,
    writes: 1,
    mutations: 1,
    bytes: WITNESS_BYTES,
};
// Create the witness table last. It keeps a live schema rowid above all
// three triggers, so a recreated trigger cannot reuse its former rowid.
pub(super) const SCHEMA: &str = "
CREATE TRIGGER IF NOT EXISTS native_source_scrub_roster_membership_insert_v1
AFTER INSERT ON native_source_scrub_roster_entry_v1
BEGIN
    DELETE FROM native_source_scrub_roster_membership_v1 WHERE cycle=NEW.cycle;
END;
CREATE TRIGGER IF NOT EXISTS native_source_scrub_roster_membership_update_v1
AFTER UPDATE OF cycle,workspace,epoch,sequence,identity_digest ON native_source_scrub_roster_entry_v1
BEGIN
    DELETE FROM native_source_scrub_roster_membership_v1 WHERE cycle IN (OLD.cycle,NEW.cycle);
END;
CREATE TRIGGER IF NOT EXISTS native_source_scrub_roster_membership_delete_v1
AFTER DELETE ON native_source_scrub_roster_entry_v1
BEGIN
    DELETE FROM native_source_scrub_roster_membership_v1 WHERE cycle=OLD.cycle;
END;
CREATE TABLE IF NOT EXISTS native_source_scrub_roster_membership_v1 (
    cycle INTEGER PRIMARY KEY NOT NULL CHECK(cycle>=0),
    total INTEGER NOT NULL CHECK(typeof(total)='integer' AND total>0),
    row_digest BLOB NOT NULL CHECK(typeof(row_digest)='blob' AND length(row_digest)=32),
    FOREIGN KEY(cycle) REFERENCES native_source_scrub_roster_cycle_v1(cycle)
) WITHOUT ROWID;
";
pub(super) const TABLE: &str = "native_source_scrub_roster_membership_v1";
const OBJECTS: &[(&str, &str, &str)] = &[("table", TABLE, "native Source scrub roster membership")];
pub(super) const TRIGGERS: &[&str] = &[
    "native_source_scrub_roster_membership_insert_v1",
    "native_source_scrub_roster_membership_update_v1",
    "native_source_scrub_roster_membership_delete_v1",
];

pub(super) const fn object_count() -> usize {
    OBJECTS.len() + TRIGGERS.len()
}

pub(super) fn is_schema_object(kind: &str, name: &str) -> bool {
    (kind == "table" && name == TABLE) || (kind == "trigger" && TRIGGERS.contains(&name))
}

pub(super) fn verify_schema_with_refusal(
    connection: &Connection,
    path: &Path,
    refusal: impl Fn(&str) -> CoreError,
) -> Result<(), CoreError> {
    crate::connection::verify_installed_schema_objects_with_refusal(
        connection, path, SCHEMA, OBJECTS, &refusal,
    )?;
    verification::verify_trigger_definitions(connection, path, SCHEMA, TRIGGERS, || {
        refusal("native Source scrub roster membership trigger")
    })
}

pub(super) fn install(connection: &Connection, budget: &mut WorkBudget) -> Result<(), IndexError> {
    budget.charge(WorkUsage {
        writes: 1,
        mutations: 1,
        bytes: u64::try_from(SCHEMA.len()).map_err(|_| IndexError::ResourceLimited)?,
        ..WorkUsage::default()
    })?;
    connection
        .execute_batch(SCHEMA)
        .map_err(|error| sql(&error))
}

fn trigger_lineage(connection: &Connection) -> Result<[i64; 4], IndexError> {
    let (table, insert, update, delete): (Option<i64>, Option<i64>, Option<i64>, Option<i64>) =
        connection
            .query_row(
                "SELECT (SELECT rowid FROM sqlite_master WHERE type='table' AND name=?1),
                        (SELECT rowid FROM sqlite_master WHERE type='trigger' AND name=?2),
                        (SELECT rowid FROM sqlite_master WHERE type='trigger' AND name=?3),
                        (SELECT rowid FROM sqlite_master WHERE type='trigger' AND name=?4)",
                params![TABLE, TRIGGERS[0], TRIGGERS[1], TRIGGERS[2]],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .map_err(|error| sql(&error))?;
    let (Some(table), Some(insert), Some(update), Some(delete)) = (table, insert, update, delete)
    else {
        return Err(IndexError::Storage(
            "incomplete Source scrub roster membership lineage".into(),
        ));
    };
    if !(0 < insert && insert < update && update < delete && delete < table) {
        return Err(IndexError::Storage(
            "Source scrub roster membership trigger lineage differs".into(),
        ));
    }
    Ok([table, insert, update, delete])
}

pub(super) fn arm(
    connection: &Connection,
    cycle: u64,
    total: u64,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    budget.charge(ARM_WORK)?;
    let lineage = trigger_lineage(connection)?;
    let checksum = fields_digest(DOMAIN, &(cycle, total, lineage))?;
    exactly_one(
        connection
            .execute(
                "INSERT INTO native_source_scrub_roster_membership_v1(cycle,total,row_digest)
                 VALUES (?1,?2,?3)",
                params![int(cycle)?, int(total)?, checksum],
            )
            .map_err(|error| sql(&error))?,
        "arm Source scrub roster membership",
    )
}

pub(super) fn require_absent(
    connection: &Connection,
    cycle: u64,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    budget.charge(WorkUsage {
        reads: 1,
        ..WorkUsage::default()
    })?;
    let exists: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM native_source_scrub_roster_membership_v1 WHERE cycle=?1)",
            params![int(cycle)?],
            |row| row.get(0),
        )
        .map_err(|error| sql(&error))?;
    if exists {
        return Err(IndexError::Storage(
            "Source scrub roster membership lacks its header".into(),
        ));
    }
    Ok(())
}

pub(super) fn require_current(
    connection: &Connection,
    cycle: u64,
    total: u64,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    budget.charge(WorkUsage {
        reads: 5,
        bytes: WITNESS_BYTES,
        ..WorkUsage::default()
    })?;
    let row: Option<(i64, Option<Vec<u8>>)> = connection
        .query_row(
            "SELECT total,
                    CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
             FROM native_source_scrub_roster_membership_v1 WHERE cycle=?1",
            params![int(cycle)?],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|error| sql(&error))?;
    let Some((observed, Some(checksum))) = row else {
        return Err(IndexError::Storage(
            "Source scrub roster membership witness is missing".into(),
        ));
    };
    let lineage = trigger_lineage(connection)?;
    if uint(observed)? != total || fields_digest(DOMAIN, &(cycle, total, lineage))? != checksum {
        return Err(IndexError::Storage(
            "Source scrub roster membership witness differs".into(),
        ));
    }
    Ok(())
}

pub(super) fn charge_invalidation(
    budget: &mut WorkBudget,
    may_delete: bool,
) -> Result<(), IndexError> {
    let writes = u64::from(may_delete);
    budget.charge(WorkUsage {
        reads: 1,
        writes,
        mutations: writes,
        bytes: WITNESS_BYTES,
    })
}
