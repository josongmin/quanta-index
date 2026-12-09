//! In-process admission of a Q Source candidate against the durable S/16 Prepared authority.
//! The Product observation uses separately admitted Catalog storage.

use std::sync::{Arc, OnceLock};

use quanta_index_catalog::{
    PrivateProductObservationCandidateV1, PrivateProductObservationV1, SqliteCatalog,
};
use quanta_index_core::index::{
    AttemptContext, Digest, IndexError, ObjectRef, OperationStatus, UpdateRequest, WorkBudget,
    ports::{OperationInspectAccess, OperationJournalPort},
};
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

/// The immutable, unsealed Q projection inputs read from one Prepared reservation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativePreparedSourceProductInputsV1 {
    pub source: NativePreparedSourceIdentityV1,
    pub structural: ObjectRef,
    pub runtime_metadata: ObjectRef,
}

/// The trusted S peer's readback of an original, durable operational approval.
/// The artifact identifier and digest name the S record that the peer verified;
/// matching Q coordinates alone cannot authorize publication.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativePreparedSourcePublicationApprovalV1 {
    pub source: NativePreparedSourceIdentityV1,
    pub attempt: quanta_index_core::index::AttemptRef,
    pub immutable_request: ObjectRef,
    pub prepared_claim_digest: Digest,
    pub structural_root: ObjectRef,
    pub first_materialized_at_ms: u64,
    pub first_publisher_sequence: u64,
    pub original_approval_artifact: String,
    pub original_approval_digest: Digest,
}

/// Keeps the S snapshot and writer fence held until Q's Catalog CAS returns.
pub trait NativePreparedSourceLeaseV1: Send {
    fn binding(&self) -> NativePreparedSourceIdentityV1;

    /// Reopen the same durable Prepared reservation under the held authority.
    /// A process-local cache, caller receipt or checksum alone is insufficient.
    /// Revocation or a changed physical snapshot must return an error.
    fn reopen(&self, budget: &mut WorkBudget)
    -> Result<NativePreparedSourceIdentityV1, IndexError>;

    /// Reopen the Source identity and both input refs from the same authenticated
    /// durable reservation. The prepared issuer must bind the refs before
    /// returning them. A Source-only provider has no Product inputs.
    fn reopen_product_inputs(
        &self,
        _budget: &mut WorkBudget,
    ) -> Result<NativePreparedSourceProductInputsV1, IndexError> {
        Err(IndexError::SnapshotUnavailable)
    }

    /// Authenticate the original S approval artifact for this exact Q row
    /// while the Prepared writer fence is still held.
    fn approve_product_observation(
        &self,
        _observation: &PrivateProductObservationV1,
        _budget: &mut WorkBudget,
    ) -> Result<NativePreparedSourcePublicationApprovalV1, IndexError> {
        Err(IndexError::SnapshotUnavailable)
    }
}

/// Trusted product provider for the existing S/16 Prepared reservation.
/// Acquire must authenticate its operation, attempt, immutable request, prior
/// view, claim and staged S snapshot, and hold the source writer fence. Resume
/// must reacquire the durable reservation for the same original Q attempt.
/// Missing or revoked authority is reported as SnapshotUnavailable or FenceLost.
pub trait NativePreparedSourceAuthorityV1: Send + Sync {
    fn acquire(
        &self,
        candidate: &SourcePrecommitCandidateV1,
        request: &UpdateRequest,
        budget: &mut WorkBudget,
    ) -> Result<Box<dyn NativePreparedSourceLeaseV1>, IndexError>;
}

pub(crate) struct NativeSourcePrecommitAdmissionV1 {
    authority: Arc<dyn NativePreparedSourceAuthorityV1>,
    catalog: Option<Arc<SqliteCatalog>>,
}

impl NativeSourcePrecommitAdmissionV1 {
    #[cfg(test)]
    pub(super) fn new(authority: Arc<dyn NativePreparedSourceAuthorityV1>) -> Self {
        Self {
            authority,
            catalog: None,
        }
    }

    pub(crate) fn with_catalog(
        authority: Arc<dyn NativePreparedSourceAuthorityV1>,
        catalog: Arc<SqliteCatalog>,
    ) -> Self {
        Self {
            authority,
            catalog: Some(catalog),
        }
    }
}

struct HeldPreparedSourceV1 {
    initial: NativePreparedSourceIdentityV1,
    lease: Box<dyn NativePreparedSourceLeaseV1>,
    catalog: Option<Arc<SqliteCatalog>>,
    prepared_inputs: OnceLock<NativePreparedSourceProductInputsV1>,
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

fn check_product_inputs(
    expected: NativePreparedSourceIdentityV1,
    inputs: NativePreparedSourceProductInputsV1,
) -> Result<(), IndexError> {
    if inputs.source != expected
        || inputs.structural.0.0 == [0; 32]
        || inputs.runtime_metadata.0.0 == [0; 32]
        || inputs.structural == inputs.runtime_metadata
    {
        return Err(IndexError::FenceLost);
    }
    Ok(())
}

fn require_same_product_inputs(
    expected: NativePreparedSourceProductInputsV1,
    reopened: NativePreparedSourceProductInputsV1,
) -> Result<(), IndexError> {
    if expected != reopened {
        return Err(IndexError::FenceLost);
    }
    Ok(())
}

fn check_product_approval(
    source: NativePreparedSourceIdentityV1,
    observation: &PrivateProductObservationV1,
    approval: &NativePreparedSourcePublicationApprovalV1,
) -> Result<(), IndexError> {
    if approval.source != source
        || approval.attempt != observation.attempt
        || approval.immutable_request != observation.immutable_request
        || approval.prepared_claim_digest != observation.prepared_claim_digest
        || approval.structural_root != observation.structural_root
        || approval.first_materialized_at_ms != observation.first_materialized_at_ms
        || approval.first_publisher_sequence != observation.first_publisher_sequence
        || approval.original_approval_artifact.trim().is_empty()
        || approval.original_approval_artifact.len() > 256
        || approval.original_approval_digest.0 == [0; 32]
    {
        return Err(IndexError::FenceLost);
    }
    Ok(())
}

/// Run Q's actual DSL seal and store its first private observation using an
/// already held Prepared lease and the original live Source attempt. The
/// caller retains the lease until the Source CAS returns.
pub fn prepare_native_source_product_observation_v1(
    catalog: &SqliteCatalog,
    candidate: &SourcePrecommitCandidateV1,
    request: &UpdateRequest,
    lease: &dyn NativePreparedSourceLeaseV1,
    context: &mut AttemptContext<'_>,
) -> Result<PrivateProductObservationV1, IndexError> {
    prepare_product_observation(catalog, candidate, request, lease, context)
        .map(|(observation, _inputs)| observation)
}

fn prepare_product_observation(
    catalog: &SqliteCatalog,
    candidate: &SourcePrecommitCandidateV1,
    request: &UpdateRequest,
    lease: &dyn NativePreparedSourceLeaseV1,
    context: &mut AttemptContext<'_>,
) -> Result<
    (
        PrivateProductObservationV1,
        NativePreparedSourceProductInputsV1,
    ),
    IndexError,
> {
    context.budget.checkpoint()?;
    check_candidate(candidate, request)?;
    if context.attempt != candidate.attempt {
        return Err(IndexError::FenceLost);
    }
    let initial = lease.binding();
    check_binding(candidate, &initial)?;
    let inputs = lease.reopen_product_inputs(context.budget)?;
    check_product_inputs(initial, inputs)?;
    require_pending_product_attempt(catalog, context)?;
    if catalog
        .read_private_product_observation_v1(
            candidate.attempt.operation,
            candidate.immutable_request,
            initial.claim,
            context.budget,
        )?
        .is_some_and(|first| first.attempt != candidate.attempt)
    {
        return Err(IndexError::FenceLost);
    }
    let (structural_root, rows, _rows_memory) =
        crate::native_read_session_transport::seal_prepared_source_product(
            candidate.next_source,
            inputs.structural,
            inputs.runtime_metadata,
            context,
        )?;
    require_same_product_inputs(inputs, lease.reopen_product_inputs(context.budget)?)?;
    let observed = catalog.record_private_product_observation_v1(
        PrivateProductObservationCandidateV1 {
            attempt: candidate.attempt,
            immutable_request: candidate.immutable_request,
            prepared_claim_digest: initial.claim,
            structural_root,
            rows,
        },
        context.budget,
    )?;
    let reopened = catalog
        .read_private_product_observation_v1(
            candidate.attempt.operation,
            candidate.immutable_request,
            initial.claim,
            context.budget,
        )?
        .ok_or(IndexError::FenceLost)?;
    if observed != reopened {
        return Err(IndexError::FenceLost);
    }
    require_pending_product_attempt(catalog, context)?;
    context.budget.checkpoint()?;
    Ok((reopened, inputs))
}

fn require_pending_product_attempt(
    catalog: &SqliteCatalog,
    context: &AttemptContext<'_>,
) -> Result<(), IndexError> {
    let status = catalog.inspect(
        context.attempt.operation,
        OperationInspectAccess::Request(&*context.budget),
    )?;
    if status != OperationStatus::Pending(context.attempt) {
        return Err(IndexError::FenceLost);
    }
    Ok(())
}

impl SourcePrecommitPortV1 for NativeSourcePrecommitAdmissionV1 {
    fn retain_pending_attempt_on_resume(&self) -> bool {
        self.catalog.is_some()
    }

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
        Ok(Box::new(HeldPreparedSourceV1 {
            initial,
            lease,
            catalog: self.catalog.clone(),
            prepared_inputs: OnceLock::new(),
        }))
    }
}

impl SourcePrecommitLeaseV1 for HeldPreparedSourceV1 {
    fn prepare(
        &self,
        candidate: &SourcePrecommitCandidateV1,
        request: &UpdateRequest,
        context: &mut AttemptContext<'_>,
    ) -> Result<(), IndexError> {
        let catalog = self
            .catalog
            .as_ref()
            .ok_or(IndexError::SnapshotUnavailable)?;
        let (_observation, inputs) =
            prepare_product_observation(catalog, candidate, request, self.lease.as_ref(), context)?;
        require_same_product_inputs(*self.prepared_inputs.get_or_init(|| inputs), inputs)
    }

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

    fn authorize(
        &self,
        candidate: &SourcePrecommitCandidateV1,
        request: &UpdateRequest,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        check_candidate(candidate, request)?;
        if *candidate != self.initial.candidate {
            return Err(IndexError::FenceLost);
        }
        let catalog = self
            .catalog
            .as_ref()
            .ok_or(IndexError::SnapshotUnavailable)?;
        let observed = catalog
            .read_private_product_observation_v1(
                candidate.attempt.operation,
                candidate.immutable_request,
                self.initial.claim,
                budget,
            )?
            .ok_or(IndexError::SnapshotUnavailable)?;
        if observed.attempt != candidate.attempt
            || observed.immutable_request != candidate.immutable_request
            || observed.prepared_claim_digest != self.initial.claim
        {
            return Err(IndexError::FenceLost);
        }
        authorize_prepared_product(
            self.initial,
            self.prepared_inputs
                .get()
                .copied()
                .ok_or(IndexError::SnapshotUnavailable)?,
            &observed,
            self.lease.as_ref(),
            budget,
        )
    }
}

fn authorize_prepared_product(
    source: NativePreparedSourceIdentityV1,
    prepared_inputs: NativePreparedSourceProductInputsV1,
    observation: &PrivateProductObservationV1,
    lease: &dyn NativePreparedSourceLeaseV1,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    require_same_product_inputs(prepared_inputs, lease.reopen_product_inputs(budget)?)?;
    let approval = lease.approve_product_observation(observation, budget)?;
    check_product_approval(source, observation, &approval)?;
    // The S approval exchange can overlap a Prepared rebind. Recheck both
    // input roots along with the Source binding before letting Q enter CAS.
    require_same_product_inputs(prepared_inputs, lease.reopen_product_inputs(budget)?)?;
    if lease.reopen(budget)? != source {
        return Err(IndexError::FenceLost);
    }
    budget.checkpoint()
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
    fn product_inputs_refuse_foreign_claim_attempt_or_aliased_roots() -> Result<(), IndexError> {
        let (candidate, _) = fixture()?;
        let expected = identity(candidate);
        let inputs = NativePreparedSourceProductInputsV1 {
            source: expected,
            structural: ObjectRef(Digest([51; 32])),
            runtime_metadata: ObjectRef(Digest([52; 32])),
        };
        check_product_inputs(expected, inputs)?;
        let mut later_attempt = candidate;
        later_attempt.attempt.fence += 1;
        for foreign in [
            NativePreparedSourceProductInputsV1 {
                source: identity(later_attempt),
                ..inputs
            },
            NativePreparedSourceProductInputsV1 {
                source: NativePreparedSourceIdentityV1 {
                    claim: Digest([53; 32]),
                    ..expected
                },
                ..inputs
            },
            NativePreparedSourceProductInputsV1 {
                runtime_metadata: inputs.structural,
                ..inputs
            },
        ] {
            assert!(matches!(
                check_product_inputs(expected, foreign),
                Err(IndexError::FenceLost)
            ));
        }
        Ok(())
    }

    fn product_approval_fixture() -> Result<
        (
            NativePreparedSourceIdentityV1,
            PrivateProductObservationV1,
            NativePreparedSourcePublicationApprovalV1,
        ),
        Box<dyn std::error::Error>,
    > {
        use quanta_index_catalog::PrivateProductCatalogRowsV1;
        use quanta_index_contract::{ManifestGeneration, RepoId, RevisionId};

        let (candidate, _) = fixture()?;
        let source = identity(candidate);
        let observation = PrivateProductObservationV1 {
            attempt: candidate.attempt,
            immutable_request: candidate.immutable_request,
            prepared_claim_digest: source.claim,
            structural_root: ObjectRef(Digest([51; 32])),
            first_materialized_at_ms: 42,
            first_publisher_sequence: 7,
            rows: PrivateProductCatalogRowsV1 {
                repo_id: RepoId::new("repo-a")?,
                revision_id: RevisionId::new("rev-a")?,
                generation: ManifestGeneration::new(1),
                overlay_epoch_ms: 1,
                facet_entries: Vec::new(),
                snapshot_entries: Vec::new(),
                affected_entries: Vec::new(),
                invalidated_by_entries: Vec::new(),
            },
        };
        let approval = NativePreparedSourcePublicationApprovalV1 {
            source,
            attempt: observation.attempt,
            immutable_request: observation.immutable_request,
            prepared_claim_digest: observation.prepared_claim_digest,
            structural_root: observation.structural_root,
            first_materialized_at_ms: observation.first_materialized_at_ms,
            first_publisher_sequence: observation.first_publisher_sequence,
            original_approval_artifact: "S16-original-approval".into(),
            original_approval_digest: Digest([52; 32]),
        };
        Ok((source, observation, approval))
    }

    #[test]
    fn approval_requires_original_attempt_claim_root_and_first_sequence()
    -> Result<(), Box<dyn std::error::Error>> {
        let (source, observation, approval) = product_approval_fixture()?;
        check_product_approval(source, &observation, &approval)?;
        let mut changed = approval.clone();
        changed.attempt.fence += 1;
        assert_eq!(
            check_product_approval(source, &observation, &changed),
            Err(IndexError::FenceLost)
        );
        changed = approval.clone();
        changed.prepared_claim_digest = Digest([53; 32]);
        assert_eq!(
            check_product_approval(source, &observation, &changed),
            Err(IndexError::FenceLost)
        );
        changed = approval.clone();
        changed.structural_root = ObjectRef(Digest([54; 32]));
        assert_eq!(
            check_product_approval(source, &observation, &changed),
            Err(IndexError::FenceLost)
        );
        changed = approval.clone();
        changed.first_publisher_sequence += 1;
        assert_eq!(
            check_product_approval(source, &observation, &changed),
            Err(IndexError::FenceLost)
        );
        changed = approval;
        changed.original_approval_digest = Digest([0; 32]);
        assert_eq!(
            check_product_approval(source, &observation, &changed),
            Err(IndexError::FenceLost)
        );
        Ok(())
    }

    #[test]
    fn approval_rechecks_both_product_inputs_before_source_cas()
    -> Result<(), Box<dyn std::error::Error>> {
        struct ApprovalLease {
            reads: std::cell::RefCell<std::array::IntoIter<NativePreparedSourceProductInputsV1, 2>>,
            approval: NativePreparedSourcePublicationApprovalV1,
            approvals: std::cell::Cell<usize>,
            custody_live: bool,
        }

        impl NativePreparedSourceLeaseV1 for ApprovalLease {
            fn binding(&self) -> NativePreparedSourceIdentityV1 {
                self.approval.source
            }

            fn reopen(
                &self,
                _budget: &mut WorkBudget,
            ) -> Result<NativePreparedSourceIdentityV1, IndexError> {
                if !self.custody_live {
                    return Err(IndexError::FenceLost);
                }
                Ok(self.binding())
            }

            fn reopen_product_inputs(
                &self,
                _budget: &mut WorkBudget,
            ) -> Result<NativePreparedSourceProductInputsV1, IndexError> {
                self.reads
                    .borrow_mut()
                    .next()
                    .ok_or(IndexError::SnapshotUnavailable)
            }

            fn approve_product_observation(
                &self,
                _observation: &PrivateProductObservationV1,
                _budget: &mut WorkBudget,
            ) -> Result<NativePreparedSourcePublicationApprovalV1, IndexError> {
                self.approvals.set(self.approvals.get() + 1);
                Ok(self.approval.clone())
            }
        }

        let (source, observation, approval) = product_approval_fixture()?;
        let inputs = NativePreparedSourceProductInputsV1 {
            source,
            structural: ObjectRef(Digest([71; 32])),
            runtime_metadata: ObjectRef(Digest([72; 32])),
        };
        let changed_structural = NativePreparedSourceProductInputsV1 {
            structural: ObjectRef(Digest([73; 32])),
            ..inputs
        };
        let changed_metadata = NativePreparedSourceProductInputsV1 {
            runtime_metadata: ObjectRef(Digest([74; 32])),
            ..inputs
        };
        for (reopens, custody_live, expected_approval_calls, expected) in [
            ([inputs, inputs], true, 1, Ok(())),
            (
                [changed_structural, inputs],
                true,
                0,
                Err(IndexError::FenceLost),
            ),
            (
                [inputs, changed_structural],
                true,
                1,
                Err(IndexError::FenceLost),
            ),
            (
                [inputs, changed_metadata],
                true,
                1,
                Err(IndexError::FenceLost),
            ),
            ([inputs, inputs], false, 1, Err(IndexError::FenceLost)),
        ] {
            let lease = ApprovalLease {
                reads: std::cell::RefCell::new(reopens.into_iter()),
                approval: approval.clone(),
                approvals: std::cell::Cell::new(0),
                custody_live,
            };
            assert_eq!(
                authorize_prepared_product(source, inputs, &observation, &lease, &mut budget()),
                expected
            );
            assert_eq!(lease.approvals.get(), expected_approval_calls);
        }
        Ok(())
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
