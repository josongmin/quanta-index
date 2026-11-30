//! Atomic schedule transitions and settlement of frozen roster entries.

use super::source_scrub_schedule::{
    DOMAIN, MAX_PAYLOAD_BYTES, ROW_BYTES, RosterMode, SCHEMA, frozen_digest, read, read_with_mode,
};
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
        self.compare_exchange_source_scrub_schedule_inner(expected, next, None, None, budget)
            .map(|_committed| ())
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
            None,
            budget,
        )
        .map(|_committed| ())
    }

    /// Validate one bounded page of a completed Frozen roster. `false` means
    /// the verification cursor advanced and the schedule remains scanning.
    /// `true` means the final check and Waiting transition committed together.
    pub fn compare_exchange_source_scrub_schedule_after_roster_page(
        &self,
        expected: NativeSourceScrubSchedule,
        next: NativeSourceScrubSchedule,
        limit: u32,
        budget: &mut WorkBudget,
    ) -> Result<bool, IndexError> {
        if !(1..=128).contains(&limit)
            || !matches!(
                expected.position,
                NativeSourceScrubSchedulePosition::Scanning { active: None, .. }
            )
            || !matches!(
                next.position,
                NativeSourceScrubSchedulePosition::Waiting { .. }
            )
        {
            return Err(IndexError::InvalidInput(
                "Source scrub roster completion needs an inactive scan, Waiting successor, and page limit 1..=128".into(),
            ));
        }
        self.compare_exchange_source_scrub_schedule_inner(
            Some(expected),
            next,
            None,
            Some(limit),
            budget,
        )
    }

    fn compare_exchange_source_scrub_schedule_inner(
        &self,
        expected: Option<NativeSourceScrubSchedule>,
        next: NativeSourceScrubSchedule,
        outcome: Option<(super::NativeSourceScrubRosterOutcome, u64)>,
        completion_limit: Option<u32>,
        budget: &mut WorkBudget,
    ) -> Result<bool, IndexError> {
        next.validate()?;
        if let Some(expected) = expected {
            expected.validate()?;
        }
        validate_transition(expected, next)?;
        budget.checkpoint()?;
        let mut connection = self.lock_native_budget(budget)?;
        let tx = begin(&mut connection)?;
        let current = read_with_mode(&tx, budget)?;
        if current.as_ref().map(|(schedule, _digest, _mode)| *schedule) != expected {
            return Err(IndexError::Conflict);
        }
        if current.is_none() && super::source_scrub_roster::installed(&tx, budget)? {
            return Err(IndexError::Storage(
                "Source scrub roster lacks its schedule".into(),
            ));
        }
        let mode = match current.as_ref() {
            Some((schedule, _digest, RosterMode::Frozen)) => {
                // Completion validates the header in its existing page scan.
                // Other transitions must check it before advancing the cursor.
                if matches!(
                    next.position,
                    NativeSourceScrubSchedulePosition::Scanning { .. }
                ) {
                    super::source_scrub_roster::require_frozen_header(
                        &tx,
                        schedule.completed_cycles,
                        budget,
                    )?;
                }
                RosterMode::Frozen
            }
            Some((schedule, _digest, RosterMode::Legacy))
                if matches!(
                    schedule.position,
                    NativeSourceScrubSchedulePosition::Scanning { .. }
                ) && matches!(
                    next.position,
                    NativeSourceScrubSchedulePosition::Scanning { .. }
                ) && super::source_scrub_roster::frozen_header_if_present(
                    &tx,
                    schedule.completed_cycles,
                    budget,
                )? =>
            {
                // Upgrade an already-running pre-marker Frozen roster on its
                // next writer transition. A missing old header is unknowable.
                RosterMode::Frozen
            }
            _ => RosterMode::Legacy,
        };
        let bytes = ROW_BYTES
            .checked_add(u64::try_from(SCHEMA.len()).map_err(|_error| IndexError::ResourceLimited)?)
            .ok_or(IndexError::ResourceLimited)?;
        let persist_work = WorkUsage {
            writes: 2,
            mutations: 2,
            bytes,
            ..WorkUsage::default()
        };
        if let Some(limit) = completion_limit {
            let (state, current_digest, _mode) = current.as_ref().ok_or(IndexError::Conflict)?;
            let current_digest = current_digest
                .as_slice()
                .try_into()
                .map_err(|_error| IndexError::DigestConflict)?;
            if !super::source_scrub_roster::verify_completion_page(
                &tx,
                state.completed_cycles,
                current_digest,
                limit,
                persist_work,
                mode == RosterMode::Frozen,
                budget,
            )? {
                budget.checkpoint()?;
                tx.commit().map_err(|error| sql(&error))?;
                return Ok(false);
            }
        } else if let Some(expected) = expected {
            super::source_scrub_roster::record_outcome(self, &tx, expected, next, outcome, budget)?;
            super::source_scrub_roster::require_complete_before_waiting(
                &tx,
                expected,
                next,
                mode == RosterMode::Frozen,
                budget,
            )?;
        } else if outcome.is_some() {
            return Err(IndexError::InvalidInput(
                "Source scrub roster outcome needs an active schedule".into(),
            ));
        }
        budget.charge(persist_work)?;
        let _memory = budget.reserve_memory(ROW_BYTES, MemoryLifetime::Temporary)?;
        let payload = encode(&next)?;
        if payload.is_empty()
            || payload.len()
                > usize::try_from(MAX_PAYLOAD_BYTES).map_err(|_| IndexError::ResourceLimited)?
        {
            return Err(IndexError::ResourceLimited);
        }
        let ordinary_digest = digest(DOMAIN, &payload);
        let next_digest = if mode == RosterMode::Frozen
            && matches!(
                next.position,
                NativeSourceScrubSchedulePosition::Scanning { .. }
            ) {
            frozen_digest(ordinary_digest)
        } else {
            ordinary_digest
        };
        let next_digest = next_digest.to_vec();
        if current.is_none() {
            tx.execute_batch(SCHEMA).map_err(|error| sql(&error))?;
            let changed = tx.execute(
                "INSERT INTO native_source_scrub_schedule_v1(id,payload,row_digest) VALUES (1,?1,?2)",
                params![payload, next_digest],
            ).map_err(|error| sql(&error))?;
            exactly_one(changed, "start Source scrub schedule")?;
        } else {
            let old_digest = current
                .map(|(_schedule, digest, _mode)| digest)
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
        tx.commit().map_err(|error| sql(&error))?;
        Ok(true)
    }
}
