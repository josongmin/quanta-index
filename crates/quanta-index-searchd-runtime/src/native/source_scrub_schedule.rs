use std::time::{Duration, SystemTime, UNIX_EPOCH};

use quanta_index_catalog::{
    NativeSourceScrubRosterOutcome, NativeSourceScrubRosterStateV1, NativeSourceScrubSchedule,
    NativeSourceScrubSchedulePosition,
};
use quanta_index_contract::index::ViewRef;
use quanta_index_core::index::{IndexError, WorkBudget, WorkLimits, effort::ReservationGuard};

use super::NativeIndexMaintenance;

#[derive(Clone, Copy, Debug)]
pub(crate) struct NativeSourceScrubConfig {
    pub round_interval: Duration,
    pub rescan_interval: Duration,
    pub round_timeout: Duration,
    pub work_limits: WorkLimits,
    pub page_limit: u32,
}

impl NativeSourceScrubConfig {
    pub(crate) fn validate(&self) -> Result<(), IndexError> {
        if !(Duration::from_millis(10)..=Duration::from_secs(60)).contains(&self.round_interval)
            || !(self.round_interval..=Duration::from_secs(365 * 24 * 60 * 60))
                .contains(&self.rescan_interval)
            || !(Duration::from_millis(100)..=Duration::from_secs(120))
                .contains(&self.round_timeout)
            || !(1..=128).contains(&self.page_limit)
        {
            return Err(IndexError::InvalidInput(
                "invalid native Source scrub cadence, timeout or page limit".into(),
            ));
        }
        Ok(())
    }
}

enum ScheduledScrubView {
    Pending,
    Terminal(NativeSourceScrubRosterOutcome),
}

impl NativeIndexMaintenance {
    /// One bounded turn of the retained-view audit. The persisted roster
    /// fixes cycle membership across publications and daemon restarts.
    pub(crate) fn run_source_scrub_turn(
        &self,
        config: NativeSourceScrubConfig,
        inspection_prepared: &mut bool,
        pending_work_limit: &mut Option<u64>,
        prune_limit: &mut Option<(u64, u32)>,
        budget: &mut WorkBudget,
    ) -> Result<Option<Duration>, IndexError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| IndexError::Storage(format!("Source scrub clock: {error}")))?;
        let now_ms = u64::try_from(now.as_millis()).map_err(|_| IndexError::ResourceLimited)?;
        budget.checkpoint()?;
        let reservation = ReservationGuard::try_acquire(
            std::sync::Arc::clone(&self.maintenance_scheduler),
            self.maintenance_need,
        )
        .ok_or_else(|| self.maintenance_scheduler.denial())?;
        budget.bind_memory_scope(reservation.memory_scope());
        let _physical = self.io.enter_maintenance_scope()?;
        self.source_scrub_turn_admitted(
            config,
            now_ms,
            inspection_prepared,
            pending_work_limit,
            prune_limit,
            budget,
        )
    }

    fn source_scrub_turn_admitted(
        &self,
        config: NativeSourceScrubConfig,
        now_ms: u64,
        inspection_prepared: &mut bool,
        pending_work_limit: &mut Option<u64>,
        prune_limit: &mut Option<(u64, u32)>,
        budget: &mut WorkBudget,
    ) -> Result<Option<Duration>, IndexError> {
        use NativeSourceScrubSchedulePosition::{Scanning, Waiting};

        let expected = self.catalog.source_scrub_schedule(budget)?;
        if !*inspection_prepared {
            if let Some(schedule) = expected {
                *inspection_prepared = self.catalog.prepare_source_scrub_inspection_page(
                    schedule,
                    config.page_limit,
                    budget,
                )?;
                // Keep the upgrade work and the audit turn on separate budgets.
                return Ok(None);
            }
            *inspection_prepared = true;
        }
        let mut next = expected.unwrap_or(NativeSourceScrubSchedule {
            completed_cycles: 0,
            unresolved_views: 0,
            last_cycle_unresolved_views: 0,
            position: Waiting {
                due_unix_ms: now_ms,
            },
        });

        let cycle = next.completed_cycles;
        let before_first_scope = matches!(
            next.position,
            Scanning {
                scope: None,
                after_sequence: None,
                active: None,
            }
        );
        // Cycles zero and one have no predecessors outside the retained pair.
        if before_first_scope && cycle > 1 {
            let limit = prune_limit
                .filter(|(attempt_cycle, _)| *attempt_cycle == cycle)
                .map_or(config.page_limit, |(_, limit)| limit);
            if limit != 0 {
                match self
                    .catalog
                    .prepare_source_scrub_roster_page(next, limit, budget)
                {
                    Ok(true) => return Ok(None),
                    Ok(false) => {
                        // No superseded roster remains. The schedule cannot
                        // create an older cycle while this one stays active.
                        // Resume capture or traversal on a fresh budget.
                        *prune_limit = Some((cycle, 0));
                        return Ok(None);
                    }
                    Err(IndexError::ResourceLimited) => {
                        // A one-row refusal never certifies an empty history.
                        // Retry it instead of silently skipping old rosters.
                        *prune_limit = Some((cycle, (limit / 2).max(1)));
                        return Err(IndexError::ResourceLimited);
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        let roster_cycle = if matches!(next.position, Scanning { .. }) {
            match self.catalog.source_scrub_roster_state(cycle, budget)? {
                Some(state) => (state == NativeSourceScrubRosterStateV1::Frozen).then_some(cycle),
                None if before_first_scope => {
                    if *pending_work_limit == Some(cycle) {
                        // A separate turn has enough work left to record the
                        // failed capture before resuming the ordinary scrub.
                        self.catalog
                            .mark_source_scrub_roster_work_limited(next, budget)?;
                        *pending_work_limit = None;
                    } else {
                        let capture = self.catalog.ensure_source_scrub_roster(next, budget);
                        if matches!(capture, Err(IndexError::ResourceLimited)) {
                            *pending_work_limit = Some(cycle);
                        }
                        capture?;
                    }
                    return Ok(None);
                }
                // A walk already in flight when upgrading may have no roster.
                None => None,
            }
        } else {
            None
        };
        let mut outcome = None;
        next.position = match next.position {
            Waiting { due_unix_ms } if due_unix_ms > now_ms => {
                return Ok(Some(Duration::from_millis(due_unix_ms - now_ms)));
            }
            Waiting { .. } => Scanning {
                scope: None,
                after_sequence: None,
                active: None,
            },
            Scanning {
                scope: Some((workspace, epoch, upper_sequence)),
                after_sequence,
                active: None,
            } => {
                let target = match roster_cycle {
                    Some(cycle) => self.catalog.next_source_scrub_roster_target(
                        cycle,
                        (workspace, epoch),
                        after_sequence,
                        budget,
                    )?,
                    None => self.catalog.next_retained_source_scrub_target_through(
                        workspace,
                        epoch,
                        after_sequence,
                        Some(upper_sequence),
                        budget,
                    )?,
                };
                match target {
                    Some(view) => Scanning {
                        scope: Some((workspace, epoch, upper_sequence)),
                        after_sequence,
                        active: Some((view, self.scheduled_scrub_generation(view, budget)?)),
                    },
                    None => self.source_scrub_next_scope(
                        &mut next,
                        roster_cycle,
                        Some((workspace, epoch)),
                        config,
                        now_ms,
                        budget,
                    )?,
                }
            }
            Scanning {
                scope,
                active: Some((view, generation)),
                ..
            } => {
                let ScheduledScrubView::Terminal(terminal) =
                    self.run_scheduled_scrub_view(view, generation, config.page_limit, budget)?
                else {
                    return Ok(None);
                };
                if terminal == NativeSourceScrubRosterOutcome::Unresolved {
                    next.unresolved_views = next
                        .unresolved_views
                        .checked_add(1)
                        .ok_or(IndexError::ResourceLimited)?;
                }
                outcome = Some(terminal);
                Scanning {
                    scope,
                    after_sequence: Some(view.sequence),
                    active: None,
                }
            }
            Scanning { scope: None, .. } => {
                self.source_scrub_next_scope(&mut next, roster_cycle, None, config, now_ms, budget)?
            }
        };
        if roster_cycle.is_some() && matches!(next.position, Waiting { .. }) {
            let expected = expected.ok_or_else(|| {
                IndexError::BackendViolation("frozen Source scrub roster lost its schedule".into())
            })?;
            // A full Frozen roster can exceed a later turn's read allowance.
            // Each bounded validation page commits its own durable cursor;
            // only the final page commits the transition to Waiting.
            let _completed = self
                .catalog
                .compare_exchange_source_scrub_schedule_after_roster_page(
                    expected,
                    next,
                    config.page_limit,
                    budget,
                )?;
            return Ok(None);
        }
        match (roster_cycle, outcome) {
            (Some(_), Some(outcome)) => self
                .catalog
                .compare_exchange_source_scrub_schedule_with_outcome(
                    expected, next, outcome, now_ms, budget,
                )?,
            _ => self
                .catalog
                .compare_exchange_source_scrub_schedule(expected, next, budget)?,
        }
        Ok(None)
    }

    fn source_scrub_next_scope(
        &self,
        schedule: &mut NativeSourceScrubSchedule,
        roster_cycle: Option<u64>,
        after: Option<(quanta_index_contract::index::WorkspaceKey, u64)>,
        config: NativeSourceScrubConfig,
        now_ms: u64,
        budget: &mut WorkBudget,
    ) -> Result<NativeSourceScrubSchedulePosition, IndexError> {
        let scope = match roster_cycle {
            Some(cycle) => self
                .catalog
                .next_source_scrub_roster_scope(cycle, after, budget)?,
            None => self
                .catalog
                .next_retained_source_scrub_scope_with_upper(after, budget)?,
        };
        if let Some(scope) = scope {
            return Ok(NativeSourceScrubSchedulePosition::Scanning {
                scope: Some(scope),
                after_sequence: None,
                active: None,
            });
        }
        schedule.completed_cycles = schedule
            .completed_cycles
            .checked_add(1)
            .ok_or(IndexError::ResourceLimited)?;
        schedule.last_cycle_unresolved_views = std::mem::take(&mut schedule.unresolved_views);
        let interval_ms = u64::try_from(config.rescan_interval.as_millis())
            .map_err(|_| IndexError::ResourceLimited)?;
        let due_unix_ms = now_ms
            .checked_add(interval_ms)
            .ok_or(IndexError::ResourceLimited)?;
        Ok(NativeSourceScrubSchedulePosition::Waiting { due_unix_ms })
    }

    fn scheduled_scrub_generation(
        &self,
        view: ViewRef,
        budget: &mut WorkBudget,
    ) -> Result<u64, IndexError> {
        match self.catalog.source_body_scrub_progress_state(view, budget) {
            Ok(None) => Ok(0),
            Ok(Some((generation, false))) => Ok(generation),
            Ok(Some((generation, true))) => {
                generation.checked_add(1).ok_or(IndexError::ResourceLimited)
            }
            Err(IndexError::SnapshotUnavailable)
                if self.catalog.source_scrub_view_is_retired(view, budget)? =>
            {
                // No generation is needed for an authenticated retirement.
                Ok(0)
            }
            Err(error) => Err(error),
        }
    }

    // Hold the selected generation across the work. Persisting this intent
    // before start/reset prevents starting a second audit after a crash.
    fn run_scheduled_scrub_view(
        &self,
        view: ViewRef,
        expected: u64,
        limit: u32,
        budget: &mut WorkBudget,
    ) -> Result<ScheduledScrubView, IndexError> {
        let result = match self.catalog.source_body_scrub_progress_state(view, budget) {
            Ok(state) => self.act_on_scrub_state(view, expected, state, limit, budget),
            Err(error) => Err(error),
        };
        match result {
            Err(IndexError::SnapshotUnavailable)
                if self.catalog.source_scrub_view_is_retired(view, budget)? =>
            {
                Ok(ScheduledScrubView::Terminal(
                    NativeSourceScrubRosterOutcome::Retired,
                ))
            }
            result => result,
        }
    }

    fn act_on_scrub_state(
        &self,
        view: ViewRef,
        expected: u64,
        state: Option<(u64, bool)>,
        limit: u32,
        budget: &mut WorkBudget,
    ) -> Result<ScheduledScrubView, IndexError> {
        match state {
            None if expected == 0 => {
                self.catalog
                    .start_source_body_scrub_progress(view, budget)?;
            }
            // A later authenticated generation can exist only after the
            // selected generation completed.
            Some((current, complete))
                if current > expected || (current == expected && complete) =>
            {
                return Ok(ScheduledScrubView::Terminal(
                    NativeSourceScrubRosterOutcome::Audited,
                ));
            }
            Some((current, true)) if current.checked_add(1) == Some(expected) => {
                let _generation = self
                    .catalog
                    .restart_completed_source_body_scrub_progress(view, current, budget)?;
            }
            Some((current, false)) if current == expected => {
                let mut fenced_owner_map = false;
                let page = self.scrub_source_body_progress_page_admitted(
                    view,
                    Some(expected),
                    limit,
                    &mut fenced_owner_map,
                    budget,
                );
                return match page {
                    Err(IndexError::CorruptObject(_)) if fenced_owner_map => Ok(
                        ScheduledScrubView::Terminal(NativeSourceScrubRosterOutcome::Unresolved),
                    ),
                    Ok(page) if page.is_none_or(|page| page.next.is_none()) => Ok(
                        ScheduledScrubView::Terminal(NativeSourceScrubRosterOutcome::Audited),
                    ),
                    Ok(_) => Ok(ScheduledScrubView::Pending),
                    Err(error) => Err(error),
                };
            }
            _ => return Err(IndexError::Conflict),
        }
        Ok(ScheduledScrubView::Pending)
    }
}
