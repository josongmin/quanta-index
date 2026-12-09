//! In-process admission of a Q Source candidate against the durable S/16 Prepared authority.
//! This module neither persists a receipt nor grants filesystem Source authority.

use std::sync::Arc;

use quanta_index_core::index::{Digest, IndexError, UpdateRequest, WorkBudget};
use quanta_index_kernel::{
    SourcePrecommitCandidateV1, SourcePrecommitLeaseV1, SourcePrecommitPortV1,
};

/// An exact identity read from the held, authenticated Prepared reservation.
/// The three digests identify evidence; their nonzero value is not proof of
/// physical custody. The authority must verify that custody before returning.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativePreparedSourceIdentityV1 {
    pub candidate: SourcePrecommitCandidateV1,
    pub claim: Digest,
    pub writer_pointer: Digest,
    pub staged_snapshot: Digest,
}

/// Keeps the S snapshot and writer fence held until Q's Catalog CAS returns.
pub trait NativePreparedSourceLeaseV1: Send {
    fn binding(&self) -> NativePreparedSourceIdentityV1;

    /// Reopen the same durable Prepared reservation under the held authority.
    /// A process-local cache, caller receipt or checksum alone is insufficient.
    /// Revocation or a changed physical snapshot must return an error.
    fn reopen(&self, budget: &mut WorkBudget)
    -> Result<NativePreparedSourceIdentityV1, IndexError>;
}

/// Trusted product provider for the existing S/16 Prepared reservation.
/// Acquire must authenticate its operation, attempt, immutable request, prior
/// view, claim and staged S snapshot, and hold the source writer fence. Resume
/// must reacquire the durable reservation for its newly claimed Q attempt.
/// Missing or revoked authority is reported as SnapshotUnavailable or FenceLost.
pub trait NativePreparedSourceAuthorityV1: Send + Sync {
    fn acquire(
        &self,
        candidate: &SourcePrecommitCandidateV1,
        request: &UpdateRequest,
        budget: &mut WorkBudget,
    ) -> Result<Box<dyn NativePreparedSourceLeaseV1>, IndexError>;
}

pub(super) struct NativeSourcePrecommitAdmissionV1 {
    authority: Arc<dyn NativePreparedSourceAuthorityV1>,
}

impl NativeSourcePrecommitAdmissionV1 {
    pub(super) fn new(authority: Arc<dyn NativePreparedSourceAuthorityV1>) -> Self {
        Self { authority }
    }
}

struct HeldPreparedSourceV1 {
    initial: NativePreparedSourceIdentityV1,
    lease: Box<dyn NativePreparedSourceLeaseV1>,
}

fn check_candidate(
    candidate: &SourcePrecommitCandidateV1,
    request: &UpdateRequest,
) -> Result<(), IndexError> {
    let transition = request
        .kind
        .source_transition_v1()
        .ok_or(IndexError::FenceLost)?;
    let next_sequence = candidate
        .prior_view
        .sequence
        .checked_add(1)
        .ok_or(IndexError::FenceLost)?;
    if candidate.attempt.operation != request.operation
        || candidate.prior_view != request.expected_view
        || candidate.prior_view.workspace != request.operation.workspace
        || candidate.prior_view.epoch != request.operation.epoch
        || candidate.declared_prior_source != transition.expected_source
        || candidate.pinned_prior_source != transition.expected_source
        || candidate.next_view.workspace != candidate.prior_view.workspace
        || candidate.next_view.epoch != candidate.prior_view.epoch
        || candidate.next_view.sequence != next_sequence
        || candidate.immutable_request.0.0 == [0; 32]
        || candidate.input_context_digest.0 == [0; 32]
        || candidate
            .next_source
            .input_context_digest()
            .map_err(|_| IndexError::FenceLost)?
            != candidate.input_context_digest
    {
        return Err(IndexError::FenceLost);
    }
    Ok(())
}

fn check_binding(
    candidate: &SourcePrecommitCandidateV1,
    binding: &NativePreparedSourceIdentityV1,
) -> Result<(), IndexError> {
    if binding.claim.0 == [0; 32]
        || binding.writer_pointer.0 == [0; 32]
        || binding.staged_snapshot.0 == [0; 32]
    {
        return Err(IndexError::SnapshotUnavailable);
    }
    if binding.candidate != *candidate {
        return Err(IndexError::FenceLost);
    }
    Ok(())
}

impl SourcePrecommitPortV1 for NativeSourcePrecommitAdmissionV1 {
    fn acquire(
        &self,
        candidate: &SourcePrecommitCandidateV1,
        request: &UpdateRequest,
        budget: &mut WorkBudget,
    ) -> Result<Box<dyn SourcePrecommitLeaseV1>, IndexError> {
        budget.checkpoint()?;
        check_candidate(candidate, request)?;
        let lease = self.authority.acquire(candidate, request, budget)?;
        let initial = lease.binding();
        check_binding(candidate, &initial)?;
        budget.checkpoint()?;
        Ok(Box::new(HeldPreparedSourceV1 { initial, lease }))
    }
}

impl SourcePrecommitLeaseV1 for HeldPreparedSourceV1 {
    fn recheck(
        &self,
        candidate: &SourcePrecommitCandidateV1,
        request: &UpdateRequest,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        budget.checkpoint()?;
        if *candidate != self.initial.candidate {
            return Err(IndexError::FenceLost);
        }
        check_candidate(candidate, request)?;
        let reopened = self.lease.reopen(budget)?;
        check_binding(candidate, &reopened)?;
        if reopened != self.initial {
            return Err(IndexError::FenceLost);
        }
        budget.checkpoint()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        time::{Duration, Instant},
    };

    use quanta_index_core::index::{
        AttemptId, AttemptRef, CollectionId, MapRoot, ObjectRef, OperationKey, OwnerMutationSet,
        ProducerId, SlotId, SourceCut, SourceTransition, StreamId, TenantId, UpdateKind, ViewRef,
        WorkLimits, WorkspaceKey, WorktreeId,
    };

    struct FakeAuthority {
        initial: NativePreparedSourceIdentityV1,
        reopened: Result<NativePreparedSourceIdentityV1, IndexError>,
        drops: Arc<AtomicUsize>,
    }

    struct FakeLease {
        initial: NativePreparedSourceIdentityV1,
        reopened: Result<NativePreparedSourceIdentityV1, IndexError>,
        drops: Arc<AtomicUsize>,
    }

    impl Drop for FakeLease {
        fn drop(&mut self) {
            let _previous = self.drops.fetch_add(1, Ordering::SeqCst);
        }
    }

    impl NativePreparedSourceLeaseV1 for FakeLease {
        fn binding(&self) -> NativePreparedSourceIdentityV1 {
            self.initial
        }

        fn reopen(
            &self,
            budget: &mut WorkBudget,
        ) -> Result<NativePreparedSourceIdentityV1, IndexError> {
            budget.checkpoint()?;
            self.reopened.clone()
        }
    }

    impl NativePreparedSourceAuthorityV1 for FakeAuthority {
        fn acquire(
            &self,
            _candidate: &SourcePrecommitCandidateV1,
            _request: &UpdateRequest,
            budget: &mut WorkBudget,
        ) -> Result<Box<dyn NativePreparedSourceLeaseV1>, IndexError> {
            budget.checkpoint()?;
            Ok(Box::new(FakeLease {
                initial: self.initial,
                reopened: self.reopened.clone(),
                drops: Arc::clone(&self.drops),
            }))
        }
    }

    fn fixture() -> Result<(SourcePrecommitCandidateV1, UpdateRequest), IndexError> {
        let workspace = WorkspaceKey {
            tenant: TenantId([1; 16]),
            collection: CollectionId([2; 16]),
            worktree: WorktreeId([3; 16]),
            slot: SlotId([4; 16]),
        };
        let operation = OperationKey {
            workspace,
            epoch: 1,
            producer: ProducerId([5; 16]),
            stream: StreamId([6; 16]),
            stream_epoch: 1,
            sequence: 1,
        };
        let prior_view = ViewRef {
            workspace,
            epoch: 1,
            sequence: 0,
            digest: Digest([7; 32]),
        };
        let prior_source = SourceCut {
            owners: MapRoot(None),
            paths: MapRoot(None),
            frontiers: MapRoot(None),
        };
        let next_source = SourceCut {
            owners: MapRoot(Some(ObjectRef(Digest([8; 32])))),
            ..prior_source
        };
        let candidate = SourcePrecommitCandidateV1 {
            attempt: AttemptRef {
                operation,
                attempt: AttemptId([9; 16]),
                fence: 1,
            },
            immutable_request: ObjectRef(Digest([10; 32])),
            prior_view,
            next_view: ViewRef {
                sequence: 1,
                digest: Digest([11; 32]),
                ..prior_view
            },
            declared_prior_source: prior_source,
            pinned_prior_source: prior_source,
            next_source,
            input_context_digest: next_source
                .input_context_digest()
                .map_err(|_| IndexError::FenceLost)?,
        };
        let request = UpdateRequest {
            operation,
            expected_view: prior_view,
            kind: UpdateKind::SourceAdvance(SourceTransition {
                expected_source: prior_source,
                owners: OwnerMutationSet {
                    root: MapRoot(None),
                    count: 0,
                    digest: Digest([12; 32]),
                },
                events: Vec::new(),
            }),
        };
        Ok((candidate, request))
    }

    fn budget() -> WorkBudget {
        WorkBudget::new(
            WorkLimits {
                reads: 100,
                writes: 100,
                bytes: 1024 * 1024,
                mutations: 100,
            },
            Instant::now() + Duration::from_secs(10),
        )
    }

    fn identity(candidate: SourcePrecommitCandidateV1) -> NativePreparedSourceIdentityV1 {
        NativePreparedSourceIdentityV1 {
            candidate,
            claim: Digest([13; 32]),
            writer_pointer: Digest([14; 32]),
            staged_snapshot: Digest([15; 32]),
        }
    }

    #[test]
    fn foreign_reopen_refuses_and_releases_the_held_lease() -> Result<(), IndexError> {
        let (candidate, request) = fixture()?;
        let initial = identity(candidate);
        let foreign_records = [
            NativePreparedSourceIdentityV1 {
                staged_snapshot: Digest([16; 32]),
                ..initial
            },
            NativePreparedSourceIdentityV1 {
                claim: Digest([17; 32]),
                ..initial
            },
            NativePreparedSourceIdentityV1 {
                writer_pointer: Digest([18; 32]),
                ..initial
            },
            identity(SourcePrecommitCandidateV1 {
                attempt: AttemptRef {
                    fence: 2,
                    ..candidate.attempt
                },
                ..candidate
            }),
            identity(SourcePrecommitCandidateV1 {
                pinned_prior_source: candidate.next_source,
                ..candidate
            }),
            identity(SourcePrecommitCandidateV1 {
                next_source: candidate.pinned_prior_source,
                ..candidate
            }),
            identity(SourcePrecommitCandidateV1 {
                input_context_digest: Digest([19; 32]),
                ..candidate
            }),
        ];
        for foreign in foreign_records {
            let drops = Arc::new(AtomicUsize::new(0));
            let adapter = NativeSourcePrecommitAdmissionV1::new(Arc::new(FakeAuthority {
                initial,
                reopened: Ok(foreign),
                drops: Arc::clone(&drops),
            }));
            let lease = adapter.acquire(&candidate, &request, &mut budget())?;
            assert_eq!(
                lease.recheck(&candidate, &request, &mut budget()),
                Err(IndexError::FenceLost)
            );
            drop(lease);
            assert_eq!(drops.load(Ordering::SeqCst), 1);
        }
        Ok(())
    }

    #[test]
    fn matching_readback_keeps_the_lease_until_the_kernel_releases_it() -> Result<(), IndexError> {
        let (candidate, request) = fixture()?;
        let initial = identity(candidate);
        let drops = Arc::new(AtomicUsize::new(0));
        let adapter = NativeSourcePrecommitAdmissionV1::new(Arc::new(FakeAuthority {
            initial,
            reopened: Ok(initial),
            drops: Arc::clone(&drops),
        }));
        let lease = adapter.acquire(&candidate, &request, &mut budget())?;
        lease.recheck(&candidate, &request, &mut budget())?;
        assert_eq!(drops.load(Ordering::SeqCst), 0);
        drop(lease);
        assert_eq!(drops.load(Ordering::SeqCst), 1);
        Ok(())
    }

    #[test]
    fn missing_claim_refuses_before_recheck_and_drops_the_lease() -> Result<(), IndexError> {
        let (candidate, request) = fixture()?;
        let mut initial = identity(candidate);
        initial.claim = Digest([0; 32]);
        let drops = Arc::new(AtomicUsize::new(0));
        let adapter = NativeSourcePrecommitAdmissionV1::new(Arc::new(FakeAuthority {
            initial,
            reopened: Ok(initial),
            drops: Arc::clone(&drops),
        }));
        assert!(matches!(
            adapter.acquire(&candidate, &request, &mut budget()),
            Err(IndexError::SnapshotUnavailable)
        ));
        assert_eq!(drops.load(Ordering::SeqCst), 1);
        Ok(())
    }

    #[test]
    fn reopen_preserves_authority_error_and_releases_the_lease() -> Result<(), IndexError> {
        let (candidate, request) = fixture()?;
        let initial = identity(candidate);
        for rejection in [
            IndexError::FenceLost,
            IndexError::SnapshotUnavailable,
            IndexError::DigestConflict,
        ] {
            let drops = Arc::new(AtomicUsize::new(0));
            let adapter = NativeSourcePrecommitAdmissionV1::new(Arc::new(FakeAuthority {
                initial,
                reopened: Err(rejection.clone()),
                drops: Arc::clone(&drops),
            }));
            let lease = adapter.acquire(&candidate, &request, &mut budget())?;
            assert_eq!(
                lease.recheck(&candidate, &request, &mut budget()),
                Err(rejection)
            );
            drop(lease);
            assert_eq!(drops.load(Ordering::SeqCst), 1);
        }
        Ok(())
    }
}
