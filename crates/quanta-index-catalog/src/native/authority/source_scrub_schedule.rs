//! Durable cursor and cadence for one Native Source scrub cycle.

use super::*;
use quanta_index_core::index::{MemoryLifetime, WorkUsage};
use rusqlite::{OptionalExtension as _, TransactionBehavior, params};

const DOMAIN: &[u8] = b"qidx.native.source-scrub-schedule.v1";
const MAX_PAYLOAD_BYTES: i64 = 2048;
const ROW_BYTES: u64 = 4096;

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

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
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

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NativeSourceScrubSchedule {
    pub completed_cycles: u64,
    pub unresolved_views: u64,
    pub last_cycle_unresolved_views: u64,
    pub position: NativeSourceScrubSchedulePosition,
}

impl NativeSourceScrubSchedule {
    fn validate(self) -> Result<(), IndexError> {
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

fn validate_transition(
    expected: Option<NativeSourceScrubSchedule>,
    next: NativeSourceScrubSchedule,
) -> Result<(), IndexError> {
    use NativeSourceScrubSchedulePosition::{Scanning, Waiting};
    let valid = match expected {
        None => {
            matches!(
                next.position,
                Scanning {
                    scope: None,
                    after_sequence: None,
                    active: None,
                }
            ) && next.completed_cycles == 0
                && next.unresolved_views == 0
                && next.last_cycle_unresolved_views == 0
        }
        Some(prior) if prior == next => false,
        Some(prior) => match (prior.position, next.position) {
            (Waiting { .. }, Waiting { .. }) => {
                next.completed_cycles == prior.completed_cycles
                    && next.unresolved_views == 0
                    && next.last_cycle_unresolved_views == prior.last_cycle_unresolved_views
            }
            (
                Waiting { .. },
                Scanning {
                    scope: None,
                    after_sequence: None,
                    active: None,
                },
            ) => {
                next.completed_cycles == prior.completed_cycles
                    && next.unresolved_views == 0
                    && next.last_cycle_unresolved_views == prior.last_cycle_unresolved_views
            }
            (
                Scanning {
                    scope: prior_scope,
                    after_sequence: prior_after,
                    active: prior_active,
                },
                Scanning {
                    scope: next_scope,
                    after_sequence: next_after,
                    active: next_active,
                },
            ) => {
                let valid_cursor = match (prior_scope, prior_active, next_scope, next_active) {
                    (Some(prior), Some((view, _)), Some(next), None) => {
                        prior == next && next_after == Some(view.sequence)
                    }
                    (Some(prior), None, Some(next), Some(_)) => {
                        prior == next && prior_after == next_after
                    }
                    (None, None, Some(_), None) => next_after.is_none(),
                    (
                        Some((prior_workspace, prior_epoch, _)),
                        None,
                        Some((next_workspace, next_epoch, _)),
                        None,
                    ) => {
                        // Match the Catalog scan's SQLite (workspace BLOB, epoch) order.
                        next_after.is_none()
                            && (workspace_key(next_workspace)?, next_epoch)
                                > (workspace_key(prior_workspace)?, prior_epoch)
                    }
                    _ => false,
                };
                let incremented =
                    prior.unresolved_views.checked_add(1) == Some(next.unresolved_views);
                valid_cursor
                    && next.completed_cycles == prior.completed_cycles
                    && next.last_cycle_unresolved_views == prior.last_cycle_unresolved_views
                    && (next.unresolved_views == prior.unresolved_views
                        || (incremented && prior_active.is_some()))
            }
            (Scanning { active: None, .. }, Waiting { .. }) => {
                prior
                    .completed_cycles
                    .checked_add(1)
                    .is_some_and(|cycle| next.completed_cycles == cycle)
                    && next.unresolved_views == 0
                    && next.last_cycle_unresolved_views == prior.unresolved_views
            }
            _ => false,
        },
    };
    if valid {
        Ok(())
    } else {
        Err(IndexError::InvalidInput(
            "Source scrub schedule transition is not monotonic".into(),
        ))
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

impl SqliteCatalog {
    pub fn source_scrub_schedule(
        &self,
        budget: &mut WorkBudget,
    ) -> Result<Option<NativeSourceScrubSchedule>, IndexError> {
        budget.checkpoint()?;
        let mut connection = self.lock_native_budget(budget)?;
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Deferred)
            .map_err(|error| sql(&error))?;
        let schedule = read(&tx, budget)?.map(|(schedule, _digest)| schedule);
        budget.checkpoint()?;
        tx.commit().map_err(|error| sql(&error))?;
        Ok(schedule)
    }

    /// Persist one ordered schedule step. The caller selects views from the retained Source scan.
    pub fn compare_exchange_source_scrub_schedule(
        &self,
        expected: Option<NativeSourceScrubSchedule>,
        next: NativeSourceScrubSchedule,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        next.validate()?;
        if let Some(expected) = expected {
            expected.validate()?;
        }
        validate_transition(expected, next)?;
        budget.checkpoint()?;
        let mut connection = self.lock_native_budget(budget)?;
        let tx = begin(&mut connection)?;
        let current = read(&tx, budget)?;
        if current.as_ref().map(|(schedule, _digest)| *schedule) != expected {
            return Err(IndexError::Conflict);
        }
        let payload = encode(&next)?;
        if payload.is_empty()
            || payload.len()
                > usize::try_from(MAX_PAYLOAD_BYTES).map_err(|_| IndexError::ResourceLimited)?
        {
            return Err(IndexError::ResourceLimited);
        }
        budget.charge(WorkUsage {
            writes: 2,
            mutations: 2,
            bytes: ROW_BYTES
                + u64::try_from(SCHEMA.len()).map_err(|_| IndexError::ResourceLimited)?,
            ..WorkUsage::default()
        })?;
        let _memory = budget.reserve_memory(ROW_BYTES, MemoryLifetime::Temporary)?;
        let next_digest = digest(DOMAIN, &payload).to_vec();
        if current.is_none() {
            tx.execute_batch(SCHEMA).map_err(|error| sql(&error))?;
            let changed = tx.execute(
                "INSERT INTO native_source_scrub_schedule_v1(id,payload,row_digest) VALUES (1,?1,?2)",
                params![payload, next_digest],
            ).map_err(|error| sql(&error))?;
            exactly_one(changed, "start Source scrub schedule")?;
        } else {
            let old_digest = current
                .map(|(_schedule, digest)| digest)
                .ok_or(IndexError::Conflict)?;
            let changed = tx.execute(
                "UPDATE native_source_scrub_schedule_v1 SET payload=?1,row_digest=?2 WHERE id=1 AND row_digest=?3",
                params![payload, next_digest, old_digest.as_slice()],
            ).map_err(|error| sql(&error))?;
            if changed != 1 {
                return Err(IndexError::Conflict);
            }
        }
        budget.checkpoint()?;
        tx.commit().map_err(|error| sql(&error))
    }
}
