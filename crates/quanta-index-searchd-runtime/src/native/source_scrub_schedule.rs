use std::time::{Duration, SystemTime, UNIX_EPOCH};

use quanta_index_catalog::{NativeSourceScrubSchedule, NativeSourceScrubSchedulePosition};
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
    Finished,
    Unresolved,
}

impl NativeIndexMaintenance {
    /// One bounded turn of the live retained-view walk. The durable cursor
    /// resumes across daemon restarts and records traversal of the live
    /// keyspace. Publications behind that cursor enter the next walk.
    pub(crate) fn run_source_scrub_turn(
        &self,
        config: NativeSourceScrubConfig,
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
        self.source_scrub_turn_admitted(config, now_ms, budget)
    }

    fn source_scrub_turn_admitted(
        &self,
        config: NativeSourceScrubConfig,
        now_ms: u64,
        budget: &mut WorkBudget,
    ) -> Result<Option<Duration>, IndexError> {
        use NativeSourceScrubSchedulePosition::{Scanning, Waiting};

        let expected = self.catalog.source_scrub_schedule(budget)?;
        let mut next = expected.unwrap_or(NativeSourceScrubSchedule {
            completed_cycles: 0,
            unresolved_views: 0,
            last_cycle_unresolved_views: 0,
            position: Waiting {
                due_unix_ms: now_ms,
            },
        });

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
            } => match self.catalog.next_retained_source_scrub_target_through(
                workspace,
                epoch,
                after_sequence,
                Some(upper_sequence),
                budget,
            )? {
                Some(view) => {
                    let generation = match self
                        .catalog
                        .source_body_scrub_progress_state(view, budget)?
                    {
                        None => 0,
                        Some((generation, false)) => generation,
                        Some((generation, true)) => generation
                            .checked_add(1)
                            .ok_or(IndexError::ResourceLimited)?,
                    };
                    Scanning {
                        scope: Some((workspace, epoch, upper_sequence)),
                        after_sequence,
                        active: Some((view, generation)),
                    }
                }
                None => self.source_scrub_next_scope(
                    &mut next,
                    Some((workspace, epoch)),
                    config,
                    now_ms,
                    budget,
                )?,
            },
            Scanning {
                scope,
                active: Some((view, generation)),
                ..
            } => {
                match self.run_scheduled_scrub_view(view, generation, config.page_limit, budget)? {
                    ScheduledScrubView::Pending => return Ok(None),
                    ScheduledScrubView::Finished => {}
                    ScheduledScrubView::Unresolved => {
                        next.unresolved_views = next
                            .unresolved_views
                            .checked_add(1)
                            .ok_or(IndexError::ResourceLimited)?;
                    }
                }
                Scanning {
                    scope,
                    after_sequence: Some(view.sequence),
                    active: None,
                }
            }
            Scanning { scope: None, .. } => {
                self.source_scrub_next_scope(&mut next, None, config, now_ms, budget)?
            }
        };
        self.catalog
            .compare_exchange_source_scrub_schedule(expected, next, budget)?;
        Ok(None)
    }

    fn source_scrub_next_scope(
        &self,
        schedule: &mut NativeSourceScrubSchedule,
        after: Option<(quanta_index_contract::index::WorkspaceKey, u64)>,
        config: NativeSourceScrubConfig,
        now_ms: u64,
        budget: &mut WorkBudget,
    ) -> Result<NativeSourceScrubSchedulePosition, IndexError> {
        if let Some(scope) = self
            .catalog
            .next_retained_source_scrub_scope_with_upper(after, budget)?
        {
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
                Ok(ScheduledScrubView::Finished)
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
                return Ok(ScheduledScrubView::Finished);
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
                    Err(IndexError::CorruptObject(_)) if fenced_owner_map => {
                        Ok(ScheduledScrubView::Unresolved)
                    }
                    Ok(page) if page.is_none_or(|page| page.next.is_none()) => {
                        Ok(ScheduledScrubView::Finished)
                    }
                    Ok(_) => Ok(ScheduledScrubView::Pending),
                    Err(error) => Err(error),
                };
            }
            _ => return Err(IndexError::Conflict),
        }
        Ok(ScheduledScrubView::Pending)
    }
}
