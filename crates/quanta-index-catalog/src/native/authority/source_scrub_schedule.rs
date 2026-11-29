//! Durable cursor and cadence for one Native Source scrub cycle.

use super::*;
use quanta_index_core::index::{MemoryLifetime, WorkUsage};
use rusqlite::{OptionalExtension as _, params};

pub(super) const DOMAIN: &[u8] = b"qidx.native.source-scrub-schedule.v1";
pub(super) const MAX_PAYLOAD_BYTES: i64 = 2048;
pub(super) const ROW_BYTES: u64 = 4096;

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS native_source_scrub_schedule_v1 (
    id INTEGER PRIMARY KEY NOT NULL CHECK(id=1),
    payload BLOB NOT NULL CHECK(typeof(payload)='blob' AND length(payload) BETWEEN 1 AND 2048),
    row_digest BLOB NOT NULL CHECK(typeof(row_digest)='blob' AND length(row_digest)=32)
) WITHOUT ROWID;
";
pub(super) const OBJECTS: &[(&str, &str, &str)] = &[(
    "table",
    "native_source_scrub_schedule_v1",
    "native Source scrub schedule",
)];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeSourceScrubSchedulePosition {
    Waiting {
        due_unix_ms: u64,
    },
    Scanning {
        scope: Option<(WorkspaceKey, u64, u64)>,
        after_sequence: Option<u64>,
        active: Option<(ViewRef, u64)>,
    },
}
quanta_index_contract::native_serde_enum!([serde_identifier] NativeSourceScrubSchedulePosition {
    units {}
    newtypes {}
    records {
        Waiting = 0 { due_unix_ms: u64 },
        Scanning = 1 {
            scope: Option<(WorkspaceKey, u64, u64)>,
            after_sequence: Option<u64>,
            active: Option<(ViewRef, u64)>,
        }
    }
});

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeSourceScrubSchedule {
    pub completed_cycles: u64,
    pub unresolved_views: u64,
    pub last_cycle_unresolved_views: u64,
    pub position: NativeSourceScrubSchedulePosition,
}
quanta_index_contract::native_serde_struct!([serde_identifier] NativeSourceScrubSchedule {
    completed_cycles: u64,
    unresolved_views: u64,
    last_cycle_unresolved_views: u64,
    position: NativeSourceScrubSchedulePosition,
});

impl NativeSourceScrubSchedule {
    pub(super) fn validate(self) -> Result<(), IndexError> {
        let _cycles = int(self.completed_cycles)?;
        let _unresolved = int(self.unresolved_views)?;
        let _last_unresolved = int(self.last_cycle_unresolved_views)?;
        match self.position {
            NativeSourceScrubSchedulePosition::Waiting { due_unix_ms } => {
                let _due = int(due_unix_ms)?;
                if self.unresolved_views != 0 {
                    return Err(IndexError::InvalidInput(
                        "Source scrub waiting state retains unresolved current-cycle views".into(),
                    ));
                }
            }
            NativeSourceScrubSchedulePosition::Scanning {
                scope,
                after_sequence,
                active,
            } => {
                if scope.is_none() && (after_sequence.is_some() || active.is_some()) {
                    return Err(IndexError::InvalidInput(
                        "Source scrub cursor needs a scope".into(),
                    ));
                }
                if let Some((workspace, epoch, upper_sequence)) = scope {
                    let _workspace = workspace_key(workspace)?;
                    let _epoch = int(epoch)?;
                    let _upper = int(upper_sequence)?;
                    if let Some(sequence) = after_sequence {
                        let _after = int(sequence)?;
                        if sequence > upper_sequence {
                            return Err(IndexError::InvalidInput(
                                "Source scrub cursor exceeds frozen scope upper sequence".into(),
                            ));
                        }
                    }
                    if let Some((view, generation)) = active {
                        let _view = int(view.sequence)?;
                        let _generation = int(generation)?;
                        if view.workspace != workspace
                            || view.epoch != epoch
                            || view.sequence > upper_sequence
                            || after_sequence.is_some_and(|after| after >= view.sequence)
                        {
                            return Err(IndexError::InvalidInput(
                                "Source scrub active view differs from cursor scope/order".into(),
                            ));
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

pub(super) fn is_schema_object(kind: &str, name: &str) -> bool {
    OBJECTS
        .iter()
        .any(|(expected_kind, expected_name, _)| *expected_kind == kind && *expected_name == name)
}

pub(super) fn verify_schema_with_refusal(
    connection: &Connection,
    path: &Path,
    refusal: impl Fn(&str) -> CoreError,
) -> Result<(), CoreError> {
    crate::connection::verify_installed_schema_objects_with_refusal(
        connection, path, SCHEMA, OBJECTS, refusal,
    )
}

fn installed(connection: &Connection, budget: &mut WorkBudget) -> Result<bool, IndexError> {
    budget.charge(WorkUsage {
        reads: 1,
        ..WorkUsage::default()
    })?;
    let row: Option<(String, Option<i64>)> = connection
        .query_row(
            "SELECT type, CASE WHEN typeof(sql)='text' THEN length(CAST(sql AS BLOB)) END
             FROM sqlite_master WHERE name='native_source_scrub_schedule_v1'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|error| sql(&error))?;
    let Some((kind, sql_bytes)) = row else {
        return Ok(false);
    };
    let maximum = i64::try_from(SCHEMA.len()).map_err(|_| IndexError::ResourceLimited)?;
    if kind != "table" || !matches!(sql_bytes, Some(bytes) if bytes >= 0 && bytes <= maximum) {
        return Err(IndexError::Storage(
            "Source scrub schedule schema shape mismatch".into(),
        ));
    }
    verify_schema_with_refusal(
        connection,
        Path::new("native Source scrub schedule"),
        |label| CoreError::Storage(format!("{label} schema differs")),
    )
    .map_err(|error| IndexError::Storage(error.to_string()))?;
    Ok(true)
}

pub(super) fn read(
    connection: &Connection,
    budget: &mut WorkBudget,
) -> Result<Option<(NativeSourceScrubSchedule, [u8; 32])>, IndexError> {
    if !installed(connection, budget)? {
        return Ok(None);
    }
    budget.charge(WorkUsage {
        reads: 1,
        bytes: ROW_BYTES,
        ..WorkUsage::default()
    })?;
    let _memory = budget.reserve_memory(ROW_BYTES, MemoryLifetime::Temporary)?;
    let row: Option<(Option<Vec<u8>>, Option<Vec<u8>>)> = connection
        .query_row(
            "SELECT CASE WHEN typeof(payload)='blob' AND length(payload) BETWEEN 1 AND ?1 THEN payload END,
                    CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
             FROM native_source_scrub_schedule_v1 WHERE id=1",
            params![MAX_PAYLOAD_BYTES],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|error| sql(&error))?;
    let (payload, row_digest) = match row {
        None => {
            return Err(IndexError::Storage(
                "Source scrub schedule singleton is missing".into(),
            ));
        }
        Some((Some(payload), Some(row_digest))) => (payload, row_digest),
        Some(_) => {
            return Err(IndexError::Storage(
                "Source scrub schedule row shape mismatch".into(),
            ));
        }
    };
    check_digest(DOMAIN, &payload, &row_digest)?;
    let schedule: NativeSourceScrubSchedule = decode(&payload)?;
    schedule
        .validate()
        .map_err(|error| IndexError::Storage(error.to_string()))?;
    if encode(&schedule)? != payload {
        return Err(IndexError::Storage(
            "Source scrub schedule is not canonical".into(),
        ));
    }
    let digest: [u8; 32] = row_digest.try_into().map_err(|_error| {
        IndexError::Storage("Source scrub schedule digest width mismatch".into())
    })?;
    Ok(Some((schedule, digest)))
}

#[cfg(test)]
mod wire_tests {
    use super::*;

    #[test]
    fn source_scrub_schedule_json_matches_persisted_wire() {
        let cases = [
            (
                NativeSourceScrubSchedule {
                    completed_cycles: 3,
                    unresolved_views: 0,
                    last_cycle_unresolved_views: 2,
                    position: NativeSourceScrubSchedulePosition::Waiting { due_unix_ms: 17 },
                },
                r#"{"completed_cycles":3,"unresolved_views":0,"last_cycle_unresolved_views":2,"position":{"Waiting":{"due_unix_ms":17}}}"#,
            ),
            (
                NativeSourceScrubSchedule {
                    completed_cycles: 3,
                    unresolved_views: 1,
                    last_cycle_unresolved_views: 2,
                    position: NativeSourceScrubSchedulePosition::Scanning {
                        scope: None,
                        after_sequence: None,
                        active: None,
                    },
                },
                r#"{"completed_cycles":3,"unresolved_views":1,"last_cycle_unresolved_views":2,"position":{"Scanning":{"scope":null,"after_sequence":null,"active":null}}}"#,
            ),
        ];
        for (schedule, expected_json) in cases {
            assert_eq!(serde_json::to_string(&schedule).unwrap(), expected_json);
            assert_eq!(
                serde_json::from_str::<NativeSourceScrubSchedule>(expected_json).unwrap(),
                schedule
            );
        }
    }
}
