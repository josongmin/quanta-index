//! Maintenance that a committed Catalog change makes due.
//!
//! Releasing a pin, transferring an abandoned pin, or retiring views does not
//! itself run any maintenance. The runtime pump runs bounded rounds on fixed
//! intervals, and its sweeps otherwise revisit blocked views, abandoned pins
//! and the reclaim queue head only on periodic head probes. This
//! process-local record directs the pump to prioritize those revisits. It is
//! written only after the owning transaction commits and grants no authority.
//! The Catalog remains the durable owner of pins, sessions and the reclaim
//! queue. The periodic sweeps still cover omitted or lost hints.

use std::collections::{BTreeMap, BTreeSet};

use quanta_index_core::index::{IndexError, WorkspaceKey};

use super::{SqliteCatalog, decode, uint};

/// Accumulated, not yet consumed, maintenance demand.
#[derive(Debug, Default)]
pub(crate) struct MaintenanceDemandState {
    released: BTreeMap<(Vec<u8>, i64), ReleasedScopeDemand>,
    read_recovery: bool,
    reclaim: bool,
}

#[derive(Debug, Default)]
struct ReleasedScopeDemand {
    exact: BTreeSet<i64>,
    omitted: Option<(i64, i64)>,
}

impl ReleasedScopeDemand {
    fn record_omitted(&mut self, sequence: i64) {
        self.omitted = Some(match self.omitted {
            Some((first, last)) => (first.min(sequence), last.max(sequence)),
            None => (sequence, sequence),
        });
    }
}

// Match the largest read-session recovery pin page. Retain older exact hints
// first so a new high release cannot displace a lower view that the forward
// cursor passed. A bounded per-scope rescan covers every omitted high release.
const MAX_RELEASED_SEQUENCES_PER_SCOPE: usize = 256;

/// Inclusive bounds of released views in one retention scope. Exact ranges are
/// consecutive; rescan ranges may conservatively include unreleased gaps.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReleasedViewRange {
    pub workspace: WorkspaceKey,
    pub epoch: u64,
    pub first_sequence: u64,
    pub last_sequence: u64,
}

/// Maintenance that the pump's next due rounds must perform.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MaintenanceDemand {
    /// Disjoint release ranges to revisit, sorted by scope and sequence.
    pub released_views: Vec<ReleasedViewRange>,
    /// One conservative inclusive range per scope covering omitted exact hints.
    pub released_view_rescans: Vec<ReleasedViewRange>,
    /// Abandoned pins await settlement: run read-session recovery.
    pub read_recovery: bool,
    /// Retired views queued reclaim work: probe the reclaim queue head.
    pub reclaim: bool,
}

impl MaintenanceDemandState {
    fn try_take(&mut self) -> Result<MaintenanceDemand, IndexError> {
        let mut released_views = Vec::new();
        let mut released_view_rescans = Vec::new();
        let capacity = self.released.values().try_fold(0usize, |total, scope| {
            total
                .checked_add(scope.exact.len())
                .ok_or(IndexError::ResourceLimited)
        })?;
        released_views
            .try_reserve_exact(capacity)
            .map_err(|_allocation_error| IndexError::ResourceLimited)?;
        let rescan_capacity = self
            .released
            .values()
            .filter(|scope| scope.omitted.is_some())
            .count();
        released_view_rescans
            .try_reserve_exact(rescan_capacity)
            .map_err(|_allocation_error| IndexError::ResourceLimited)?;
        for ((workspace, epoch), scope) in &self.released {
            let workspace = decode::<WorkspaceKey>(workspace)?;
            let epoch = uint(*epoch)?;
            let mut range: Option<(u64, u64)> = None;
            for sequence in &scope.exact {
                let sequence = uint(*sequence)?;
                match range {
                    Some((first, last)) if last.checked_add(1) == Some(sequence) => {
                        range = Some((first, sequence));
                    }
                    Some((first, last)) => {
                        released_views.push(ReleasedViewRange {
                            workspace,
                            epoch,
                            first_sequence: first,
                            last_sequence: last,
                        });
                        range = Some((sequence, sequence));
                    }
                    None => range = Some((sequence, sequence)),
                }
            }
            if let Some((first_sequence, last_sequence)) = range {
                released_views.push(ReleasedViewRange {
                    workspace,
                    epoch,
                    first_sequence,
                    last_sequence,
                });
            }
            if let Some((first, last)) = scope.omitted {
                released_view_rescans.push(ReleasedViewRange {
                    workspace,
                    epoch,
                    first_sequence: uint(first)?,
                    last_sequence: uint(last)?,
                });
            }
        }
        let demand = MaintenanceDemand {
            released_views,
            released_view_rescans,
            read_recovery: self.read_recovery,
            reclaim: self.reclaim,
        };
        *self = Self::default();
        Ok(demand)
    }
}

impl SqliteCatalog {
    fn demand(&self) -> std::sync::MutexGuard<'_, MaintenanceDemandState> {
        // The state contains ranges and flags. Its entries remain valid
        // when a panic elsewhere poisons the mutex.
        match self.maintenance_demand.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// Record the exact view sequence of a committed pin deletion.
    pub(crate) fn record_released_pin(&self, workspace: &[u8], epoch: i64, sequence: i64) {
        let mut demand = self.demand();
        let scope = demand
            .released
            .entry((workspace.to_vec(), epoch))
            .or_default();
        if scope.exact.contains(&sequence) {
            return;
        }
        if scope.exact.len() == MAX_RELEASED_SEQUENCES_PER_SCOPE {
            let Some(&latest) = scope.exact.last() else {
                return;
            };
            if sequence >= latest {
                scope.record_omitted(sequence);
                return;
            }
            let _removed = scope.exact.remove(&latest);
            scope.record_omitted(latest);
        }
        let _inserted = scope.exact.insert(sequence);
    }

    /// Record that abandoned pins await settlement by read recovery.
    pub(crate) fn record_read_recovery_demand(&self) {
        self.demand().read_recovery = true;
    }

    /// Record that committed view retirement queued reclaim work.
    pub(crate) fn record_reclaim_demand(&self) {
        self.demand().reclaim = true;
    }

    /// Take and clear the maintenance made due since the previous call.
    pub fn take_maintenance_demand(&self) -> Result<MaintenanceDemand, IndexError> {
        self.demand().try_take()
    }
}

#[cfg(test)]
mod tests {
    use quanta_index_core::index::{CollectionId, SlotId, TenantId, WorktreeId};

    use super::{super::workspace_key, *};

    #[test]
    fn failed_take_preserves_released_views_and_flags() -> Result<(), Box<dyn std::error::Error>> {
        let workspace = WorkspaceKey {
            tenant: TenantId([1; 16]),
            collection: CollectionId([2; 16]),
            worktree: WorktreeId([3; 16]),
            slot: SlotId([4; 16]),
        };
        // The bad row sorts after the valid one, so conversion fails only
        // after the output vector has already received both valid ranges.
        let invalid_scope = (workspace_key(workspace)?, 9);
        let mut state = MaintenanceDemandState {
            released: BTreeMap::from([
                (
                    (workspace_key(workspace)?, 7),
                    ReleasedScopeDemand {
                        exact: BTreeSet::from([3, 4, 9]),
                        omitted: Some((20, 30)),
                    },
                ),
                (
                    invalid_scope.clone(),
                    ReleasedScopeDemand {
                        exact: BTreeSet::from([-1]),
                        omitted: None,
                    },
                ),
            ]),
            read_recovery: true,
            reclaim: true,
        };

        if !matches!(state.try_take(), Err(IndexError::Storage(_))) {
            return Err("invalid view sequence did not fail the demand drain".into());
        }
        if state.released.remove(&invalid_scope).is_none() {
            return Err("failed drain consumed queued views".into());
        }
        let expected = MaintenanceDemand {
            released_views: vec![
                ReleasedViewRange {
                    workspace,
                    epoch: 7,
                    first_sequence: 3,
                    last_sequence: 4,
                },
                ReleasedViewRange {
                    workspace,
                    epoch: 7,
                    first_sequence: 9,
                    last_sequence: 9,
                },
            ],
            released_view_rescans: vec![ReleasedViewRange {
                workspace,
                epoch: 7,
                first_sequence: 20,
                last_sequence: 30,
            }],
            read_recovery: true,
            reclaim: true,
        };
        if state.try_take()? != expected || state.try_take()? != MaintenanceDemand::default() {
            return Err("retry did not deliver the remaining demand exactly once".into());
        }
        Ok(())
    }
}
