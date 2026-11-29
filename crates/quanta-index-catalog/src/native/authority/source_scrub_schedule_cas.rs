//! Atomic schedule transitions and settlement of frozen roster entries.

use super::source_scrub_schedule::{DOMAIN, MAX_PAYLOAD_BYTES, ROW_BYTES, SCHEMA, read};
use super::*;
use quanta_index_core::index::{MemoryLifetime, WorkUsage};
use rusqlite::{TransactionBehavior, params};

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
        self.compare_exchange_source_scrub_schedule_inner(expected, next, None, budget)
    }

    pub fn compare_exchange_source_scrub_schedule_with_outcome(
        &self,
        expected: Option<NativeSourceScrubSchedule>,
        next: NativeSourceScrubSchedule,
        outcome: super::NativeSourceScrubRosterOutcome,
        terminal_unix_ms: u64,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        self.compare_exchange_source_scrub_schedule_inner(
            expected,
            next,
            Some((outcome, terminal_unix_ms)),
            budget,
        )
    }

    fn compare_exchange_source_scrub_schedule_inner(
        &self,
        expected: Option<NativeSourceScrubSchedule>,
        next: NativeSourceScrubSchedule,
        outcome: Option<(super::NativeSourceScrubRosterOutcome, u64)>,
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
        if let Some(expected) = expected {
            super::source_scrub_roster::record_outcome(self, &tx, expected, next, outcome, budget)?;
            super::source_scrub_roster::require_complete_before_waiting(
                &tx, expected, next, budget,
            )?;
        } else if outcome.is_some() {
            return Err(IndexError::InvalidInput(
                "Source scrub roster outcome needs an active schedule".into(),
            ));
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
