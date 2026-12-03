//! Durable cursor and cadence for one Native Source scrub cycle.

use super::*;
use quanta_index_core::index::{MemoryLifetime, WorkUsage};
use rusqlite::{OptionalExtension as _, params};

pub(super) const DOMAIN: &[u8] = b"qidx.native.source-scrub-schedule.v1";
// A distinct digest domain over the ordinary row digest records a Frozen
// roster. The schedule JSON remains the original public and persisted shape.
pub(super) const FROZEN_DOMAIN: &[u8] = b"qidx.native.source-scrub-schedule.frozen-v1";

/// Infallible by construction because SHA-256 hashes a fixed domain and a
/// 32-byte input without serialization or I/O.
pub(super) fn frozen_digest(ordinary_digest: [u8; 32]) -> [u8; 32] {
    digest(FROZEN_DOMAIN, &ordinary_digest)
}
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
pub(super) enum RosterMode {
    Legacy,
    Frozen,
}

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
    let row: Option<Option<i64>> = connection
        .query_row(
            "SELECT CASE WHEN type='table' AND typeof(sql)='text' THEN length(CAST(sql AS BLOB)) END
             FROM sqlite_master WHERE name='native_source_scrub_schedule_v1'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| sql(&error))?;
    let Some(sql_bytes) = row else {
        return Ok(false);
    };
    verify_observed_schema(connection, sql_bytes)?;
    Ok(true)
}

pub(super) fn verify_observed_schema(
    connection: &Connection,
    sql_bytes: Option<i64>,
) -> Result<(), IndexError> {
    let maximum = i64::try_from(SCHEMA.len()).map_err(|_| IndexError::ResourceLimited)?;
    if !matches!(sql_bytes, Some(bytes) if bytes > 0 && bytes <= maximum) {
        return Err(IndexError::Storage(
            "Source scrub schedule schema shape mismatch".into(),
        ));
    }
    verify_schema_with_refusal(
        connection,
        Path::new("native Source scrub schedule"),
        |label| CoreError::Storage(format!("{label} schema differs")),
    )
    .map_err(|error| IndexError::Storage(error.to_string()))
}

pub(super) fn read_with_mode(
    connection: &Connection,
    budget: &mut WorkBudget,
) -> Result<Option<(NativeSourceScrubSchedule, [u8; 32], RosterMode)>, IndexError> {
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
    decode_authenticated_row(&payload, &row_digest).map(Some)
}

pub(super) fn decode_authenticated_row(
    payload: &[u8],
    row_digest: &[u8],
) -> Result<(NativeSourceScrubSchedule, [u8; 32], RosterMode), IndexError> {
    let ordinary_digest = digest(DOMAIN, payload);
    let mode = if ordinary_digest.as_slice() == row_digest {
        RosterMode::Legacy
    } else if frozen_digest(ordinary_digest).as_slice() == row_digest {
        RosterMode::Frozen
    } else {
        return Err(IndexError::Storage(
            "native catalog row digest mismatch".into(),
        ));
    };
    let schedule: NativeSourceScrubSchedule = decode(payload)?;
    schedule
        .validate()
        .map_err(|error| IndexError::Storage(error.to_string()))?;
    if mode == RosterMode::Frozen
        && !matches!(
            schedule.position,
            NativeSourceScrubSchedulePosition::Scanning { .. }
        )
    {
        return Err(IndexError::Storage(
            "Frozen Source scrub roster marker needs a scanning schedule".into(),
        ));
    }
    if encode(&schedule)? != payload {
        return Err(IndexError::Storage(
            "Source scrub schedule is not canonical".into(),
        ));
    }
    let digest: [u8; 32] = row_digest.try_into().map_err(|_error| {
        IndexError::Storage("Source scrub schedule digest width mismatch".into())
    })?;
    Ok((schedule, digest, mode))
}

pub(super) fn read(
    connection: &Connection,
    budget: &mut WorkBudget,
) -> Result<Option<(NativeSourceScrubSchedule, [u8; 32])>, IndexError> {
    Ok(read_with_mode(connection, budget)?.map(|(schedule, digest, _mode)| (schedule, digest)))
}

/// The caller owns the writer transaction that also freezes the roster.
pub(super) fn mark_frozen_in_tx(
    connection: &Connection,
    schedule: NativeSourceScrubSchedule,
    expected_digest: [u8; 32],
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    if !matches!(
        schedule.position,
        NativeSourceScrubSchedulePosition::Scanning { .. }
    ) {
        return Err(IndexError::InvalidInput(
            "Frozen Source scrub marker needs a scanning schedule".into(),
        ));
    }
    budget.charge(WorkUsage {
        writes: 1,
        mutations: 1,
        bytes: 32,
        ..WorkUsage::default()
    })?;
    let next_digest = frozen_digest(expected_digest);
    exactly_one(
        connection
            .execute(
                "UPDATE native_source_scrub_schedule_v1 SET row_digest=?1 WHERE id=1 AND row_digest=?2",
                params![next_digest.as_slice(), expected_digest.as_slice()],
            )
            .map_err(|error| sql(&error))?,
        "mark Frozen Source scrub roster in schedule",
    )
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

    #[test]
    fn source_scrub_schedule_accepts_persisted_digest_domains() {
        let payload = br#"{"completed_cycles":3,"unresolved_views":1,"last_cycle_unresolved_views":2,"position":{"Scanning":{"scope":null,"after_sequence":null,"active":null}}}"#;
        let schedule = NativeSourceScrubSchedule {
            completed_cycles: 3,
            unresolved_views: 1,
            last_cycle_unresolved_views: 2,
            position: NativeSourceScrubSchedulePosition::Scanning {
                scope: None,
                after_sequence: None,
                active: None,
            },
        };
        let legacy = [
            0x68, 0x92, 0x63, 0x31, 0xa2, 0x42, 0x88, 0x68, 0x63, 0x0d, 0x9f, 0x5f, 0x66, 0x81,
            0x10, 0x4d, 0xdc, 0xb2, 0x97, 0x1e, 0xf4, 0xd2, 0xb9, 0x3b, 0xfc, 0x38, 0xbc, 0x66,
            0xb3, 0x81, 0x13, 0x15,
        ];
        let frozen = [
            0x16, 0x9a, 0x24, 0x9c, 0x3f, 0x44, 0xbd, 0x5a, 0x08, 0x65, 0x39, 0xfb, 0x8b, 0x9b,
            0x93, 0x18, 0x80, 0x18, 0x37, 0x63, 0x8b, 0x4f, 0x4a, 0x14, 0xc7, 0x36, 0xca, 0x24,
            0xaa, 0x2d, 0x9b, 0xf0,
        ];
        assert_eq!(frozen_digest(legacy), frozen);
        for (digest, mode) in [(legacy, RosterMode::Legacy), (frozen, RosterMode::Frozen)] {
            assert_eq!(
                decode_authenticated_row(payload, &digest).unwrap(),
                (schedule, digest, mode),
            );
        }

        let mut corrupted_digest = frozen;
        corrupted_digest[0] ^= 1;
        assert!(matches!(
            decode_authenticated_row(payload, &corrupted_digest),
            Err(IndexError::Storage(message)) if message == "native catalog row digest mismatch"
        ));
    }
}
