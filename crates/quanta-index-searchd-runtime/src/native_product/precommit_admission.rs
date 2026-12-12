//! In-process admission of a Q Source candidate against the durable S/16 Prepared authority.
//! The Product observation uses separately admitted Catalog storage.

use std::{
    fs::File,
    sync::{Arc, Mutex, OnceLock},
};

use quanta_index_catalog::{
    ApprovedPreparedSourceSealV1, CommittedNativeSourceSealV1, NativeSourceSealCommitBindingV1,
    PrivateProductObservationCandidateV1, PrivateProductObservationV1, SqliteCatalog,
};
pub use quanta_index_catalog::{NativePreparedSourceSealRoleV1, NativePreparedSourceSealV1};
use quanta_index_contract::native_protocol::NativeSourceHistoryEvidenceV1;
use quanta_index_core::index::{
    AttemptContext, AttemptRef, CatalogView, Digest, IndexError, IndexInstanceId, IndexProfile,
    InstanceSpec, MemoryLease, ObjectRef, OperationStatus, PreparedPublication, UpdateRequest,
    WorkBudget,
    ports::{
        CatalogPublicationPort, OperationInspectAccess, OperationJournalPort, WorkActionCursor,
    },
};
use quanta_index_kernel::{
    SourcePrecommitCandidateV1, SourcePrecommitLeaseV1, SourcePrecommitPortV1,
};

use super::precommit_custody::NativePreparedSourceCustodyV1;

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

/// Original reservation bytes authenticated by the held S source owner.
pub struct NativePreparedApprovalReservationV1 {
    pub scope: Digest,
    pub reservation: String,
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

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativePreparedSourceApprovedSealV1 {
    pub approval: NativePreparedSourcePublicationApprovalV1,
    pub seal: NativePreparedSourceSealV1,
}

/// Catalog writer for an installation that requires Source seals. It must
/// recheck Pending, the immutable request and Prepared claim against the
/// observed row and commit the seal with the Published transition in its sole
/// Catalog transaction. It must not publish if any part of that binding differs.
///
/// A writer that checks inputs and reports `Published` without an actual
/// Catalog receipt cannot implement this boundary.
///
/// ```compile_fail
/// use quanta_index_catalog::{CommittedNativeSourceSealV1, SqliteCatalog};
/// use quanta_index_core::index::{IndexError, OperationStatus, PreparedPublication, WorkBudget};
/// use quanta_index_core::index::ports::WorkActionCursor;
/// use quanta_index_searchd_runtime::native_product::{
///     NativePreparedSourceApprovedSealV1, NativePreparedSourceSealCatalogV1,
/// };
///
/// struct ValidationOnlyWriter;
/// impl NativePreparedSourceSealCatalogV1 for ValidationOnlyWriter {
///     fn commit_source_with_seal_v1<'a>(
///         &self,
///         _catalog: &'a SqliteCatalog,
///         publication: PreparedPublication,
///         _approved: &NativePreparedSourceApprovedSealV1,
///         _history: Option<quanta_index_contract::native_protocol::NativeSourceHistoryEvidenceV1>,
///         _actions: &mut dyn WorkActionCursor,
///         _budget: &mut WorkBudget,
///     ) -> Result<CommittedNativeSourceSealV1<'a>, IndexError> {
///         Ok(OperationStatus::Published(publication.next.identity))
///     }
/// }
/// ```
pub trait NativePreparedSourceSealCatalogV1: Send + Sync {
    fn commit_source_with_seal_v1<'a>(
        &self,
        catalog: &'a SqliteCatalog,
        publication: PreparedPublication,
        approved: &NativePreparedSourceApprovedSealV1,
        history: Option<NativeSourceHistoryEvidenceV1>,
        actions: &mut dyn WorkActionCursor,
        budget: &mut WorkBudget,
    ) -> Result<CommittedNativeSourceSealV1<'a>, IndexError>;
}

pub(super) struct SqlitePreparedSourceSealCatalogV1;

impl NativePreparedSourceSealCatalogV1 for SqlitePreparedSourceSealCatalogV1 {
    fn commit_source_with_seal_v1<'a>(
        &self,
        catalog: &'a SqliteCatalog,
        publication: PreparedPublication,
        approved: &NativePreparedSourceApprovedSealV1,
        history: Option<NativeSourceHistoryEvidenceV1>,
        actions: &mut dyn WorkActionCursor,
        budget: &mut WorkBudget,
    ) -> Result<CommittedNativeSourceSealV1<'a>, IndexError> {
        let approval = &approved.approval;
        let source = approval.source;
        let candidate = source.candidate;
        let approved = ApprovedPreparedSourceSealV1 {
            binding: NativeSourceSealCommitBindingV1 {
                attempt: approval.attempt,
                immutable_request: approval.immutable_request,
                prepared_claim_digest: approval.prepared_claim_digest,
                prior_view: candidate.prior_view,
                prior_source: candidate.pinned_prior_source,
                published_view: candidate.next_view,
                published_source: candidate.next_source,
                seal: approved.seal,
            },
            input_context_digest: candidate.input_context_digest,
            writer_pointer: source.writer_pointer,
            staged_snapshot: source.staged_snapshot,
            structural_root: approval.structural_root,
            first_materialized_at_ms: approval.first_materialized_at_ms,
            first_publisher_sequence: approval.first_publisher_sequence,
            original_approval_artifact: approval.original_approval_artifact.clone(),
            original_approval_digest: approval.original_approval_digest,
            history,
        };
        catalog.commit_prepared_source_with_seal_v1(publication, &approved, actions, budget)
    }
}

/// Keeps the S snapshot and writer fence held until Q's Catalog CAS returns.
pub trait NativePreparedSourceLeaseV1: Send {
    fn binding(&self) -> NativePreparedSourceIdentityV1;

    /// Transfer the four independently authenticated Source lock descriptions
    /// from the same original reservation. Sealed publication requires them
    /// before preparing any private Product observation.
    fn take_publication_custody_v1(
        &self,
        _budget: &mut WorkBudget,
    ) -> Result<NativePreparedSourceCustodyV1, IndexError> {
        Err(IndexError::SnapshotUnavailable)
    }

    /// Check the original custody at the Catalog boundary without needing
    /// another reply from the S responder.
    fn recheck_publication_custody_v1(
        &self,
        custody: &NativePreparedSourceCustodyV1,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        custody.require_binding_v1(self.binding())?;
        custody.require_live_v1(budget)
    }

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

    fn reopen_product_approval_reservation(
        &self,
        _budget: &mut WorkBudget,
    ) -> Result<NativePreparedApprovalReservationV1, IndexError> {
        Err(IndexError::SnapshotUnavailable)
    }

    /// Authenticate the original S approval artifact for this exact Q row
    /// while the Prepared writer fence is still held.
    /// An installed outbox lends its original read-only observation file.
    fn approve_product_observation(
        &self,
        _observation: &PrivateProductObservationV1,
        _product_file: Option<&File>,
        _budget: &mut WorkBudget,
    ) -> Result<NativePreparedSourcePublicationApprovalV1, IndexError> {
        Err(IndexError::SnapshotUnavailable)
    }

    /// The installed S owner must authenticate the original approval and
    /// the original FULL or Changed seal under the same Prepared lease.
    fn approve_product_with_source_seal(
        &self,
        _observation: &PrivateProductObservationV1,
        _product_file: Option<&File>,
        _budget: &mut WorkBudget,
    ) -> Result<NativePreparedSourceApprovedSealV1, IndexError> {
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

pub(crate) struct NativeSourcePrecommitInstallV1 {
    pub(crate) authority: Arc<dyn NativePreparedSourceAuthorityV1>,
    pub(crate) seal_catalog: Option<Arc<dyn NativePreparedSourceSealCatalogV1>>,
    pub(crate) protected_text_authority:
        Option<Arc<dyn crate::native::NativeProtectedTextAuthorityV1>>,
    #[cfg(target_os = "linux")]
    pub(crate) approval_outbox: Option<Arc<quanta_index_catalog::PreparedProductApprovalOutboxV1>>,
}

pub(crate) struct NativeSourcePrecommitAdmissionV1 {
    authority: Arc<dyn NativePreparedSourceAuthorityV1>,
    catalog: Option<Arc<SqliteCatalog>>,
    seal_catalog: Option<Arc<dyn NativePreparedSourceSealCatalogV1>>,
    #[cfg(target_os = "linux")]
    approval_outbox: Option<Arc<quanta_index_catalog::PreparedProductApprovalOutboxV1>>,
}

impl NativeSourcePrecommitAdmissionV1 {
    #[cfg(test)]
    pub(super) fn new(authority: Arc<dyn NativePreparedSourceAuthorityV1>) -> Self {
        Self {
            authority,
            catalog: None,
            seal_catalog: None,
            #[cfg(target_os = "linux")]
            approval_outbox: None,
        }
    }

    pub(crate) fn with_catalog(
        install: NativeSourcePrecommitInstallV1,
        catalog: Arc<SqliteCatalog>,
    ) -> Self {
        Self {
            authority: install.authority,
            catalog: Some(catalog),
            seal_catalog: install.seal_catalog,
            #[cfg(target_os = "linux")]
            approval_outbox: install.approval_outbox,
        }
    }
}

struct HeldPreparedSourceV1 {
    initial: NativePreparedSourceIdentityV1,
    lease: Box<dyn NativePreparedSourceLeaseV1>,
    catalog: Option<Arc<SqliteCatalog>>,
    sealed: Option<HeldPreparedSourceSealV1>,
    #[cfg(target_os = "linux")]
    approval_outbox: Option<Arc<quanta_index_catalog::PreparedProductApprovalOutboxV1>>,
    prepared_inputs: OnceLock<NativePreparedSourceProductInputsV1>,
}

struct HeldPreparedSourceSealV1 {
    catalog: Arc<dyn NativePreparedSourceSealCatalogV1>,
    custody: NativePreparedSourceCustodyV1,
    approval: OnceLock<NativePreparedSourceApprovedSealV1>,
    history: Mutex<Option<PreparedSourceHistoryV1>>,
}

struct PreparedSourceHistoryV1 {
    evidence: Option<NativeSourceHistoryEvidenceV1>,
    cut_memory: [Option<MemoryLease>; 2],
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

fn require_observed_product_inputs(
    inputs: NativePreparedSourceProductInputsV1,
    observation: &PrivateProductObservationV1,
) -> Result<(), IndexError> {
    let source = inputs.source;
    if observation.attempt != source.candidate.attempt
        || observation.immutable_request != source.candidate.immutable_request
        || observation.prepared_claim_digest != source.claim
        || observation.prepared_inputs != Some((inputs.structural, inputs.runtime_metadata))
    {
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
    let expected_inputs = (inputs.structural, inputs.runtime_metadata);
    if let Some(first) = catalog.reopen_pending_private_product_observation_v1(
        candidate.attempt,
        candidate.immutable_request,
        initial.claim,
        expected_inputs,
        context.budget,
    )? {
        crate::native_read_session_transport::reopen_prepared_source_product(
            candidate.next_source,
            inputs.structural,
            inputs.runtime_metadata,
            first.structural_root,
            context,
        )?;
        require_same_product_inputs(inputs, lease.reopen_product_inputs(context.budget)?)?;
        require_pending_product_attempt(catalog, context.attempt, context.budget)?;
        context.budget.checkpoint()?;
        return Ok((first, inputs));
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
            structural_input: inputs.structural,
            runtime_metadata_input: inputs.runtime_metadata,
            structural_root,
            rows,
        },
        context.budget,
    )?;
    let reopened = catalog
        .read_pending_private_product_observation_v1(
            candidate.attempt,
            candidate.immutable_request,
            initial.claim,
            expected_inputs,
            context.budget,
        )?
        .ok_or(IndexError::FenceLost)?;
    if observed != reopened {
        return Err(IndexError::FenceLost);
    }
    context.budget.checkpoint()?;
    Ok((reopened, inputs))
}

fn require_pending_product_attempt(
    catalog: &SqliteCatalog,
    attempt: AttemptRef,
    budget: &WorkBudget,
) -> Result<(), IndexError> {
    let status = catalog.inspect(attempt.operation, OperationInspectAccess::Request(budget))?;
    require_original_pending(attempt, status)
}

fn require_original_pending(
    attempt: AttemptRef,
    status: OperationStatus,
) -> Result<(), IndexError> {
    if status != OperationStatus::Pending(attempt) {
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
        let sealed = if let Some(catalog) = &self.seal_catalog {
            let custody = lease.take_publication_custody_v1(budget)?;
            custody.require_binding_v1(initial)?;
            Some(HeldPreparedSourceSealV1 {
                catalog: Arc::clone(catalog),
                custody,
                approval: OnceLock::new(),
                history: Mutex::new(None),
            })
        } else {
            None
        };
        budget.checkpoint()?;
        Ok(Box::new(HeldPreparedSourceV1 {
            initial,
            lease,
            catalog: self.catalog.clone(),
            sealed,
            #[cfg(target_os = "linux")]
            approval_outbox: self.approval_outbox.clone(),
            prepared_inputs: OnceLock::new(),
        }))
    }
}

impl HeldPreparedSourceV1 {
    fn with_observation_for_approval(
        &self,
        catalog: &SqliteCatalog,
        inputs: NativePreparedSourceProductInputsV1,
        budget: &mut WorkBudget,
        approve: impl FnOnce(
            &PrivateProductObservationV1,
            Option<&File>,
            &mut WorkBudget,
        ) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        let candidate = self.initial.candidate;
        let prepared_inputs = (inputs.structural, inputs.runtime_metadata);
        #[cfg(target_os = "linux")]
        if let Some(outbox) = &self.approval_outbox {
            let original = self.lease.reopen_product_approval_reservation(budget)?;
            require_same_product_inputs(inputs, self.lease.reopen_product_inputs(budget)?)?;
            if self.lease.reopen(budget)? != self.initial {
                return Err(IndexError::FenceLost);
            }
            return catalog.with_retained_prepared_product_approval_input_v1(
                outbox,
                quanta_index_catalog::PreparedProductApprovalOriginV1 {
                    attempt: candidate.attempt,
                    immutable_request: candidate.immutable_request,
                    prepared_claim_digest: self.initial.claim,
                    prepared_inputs,
                    install_scope: original.scope,
                    reservation: &original.reservation,
                },
                budget,
                |observation, file, budget| approve(observation, Some(file), budget),
            );
        }
        let observed = catalog
            .read_pending_private_product_observation_v1(
                candidate.attempt,
                candidate.immutable_request,
                self.initial.claim,
                prepared_inputs,
                budget,
            )?
            .ok_or(IndexError::SnapshotUnavailable)?;
        approve(&observed, None, budget)
    }
}

impl SourcePrecommitLeaseV1 for HeldPreparedSourceV1 {
    fn prepare(
        &self,
        candidate: &SourcePrecommitCandidateV1,
        request: &UpdateRequest,
        prior: (&CatalogView, &IndexProfile),
        published: (&CatalogView, &IndexProfile),
        context: &mut AttemptContext<'_>,
    ) -> Result<(), IndexError> {
        let catalog = self
            .catalog
            .as_ref()
            .ok_or(IndexError::SnapshotUnavailable)?;
        if let Some(sealed) = &self.sealed {
            if prior.0.identity != candidate.prior_view
                || published.0.identity != candidate.next_view
                || context.attempt != candidate.attempt
            {
                return Err(IndexError::FenceLost);
            }
            let history = prepare_source_history(request, prior, published, context)?;
            *sealed.history.lock().map_err(|_| IndexError::FenceLost)? = Some(history);
        }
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
        let inputs = *self
            .prepared_inputs
            .get()
            .ok_or(IndexError::SnapshotUnavailable)?;
        self.with_observation_for_approval(
            catalog,
            inputs,
            budget,
            |observed, product_file, budget| {
                if let Some(sealed) = &self.sealed {
                    let approved = read_approved_native_source_seal(
                        inputs,
                        observed,
                        product_file,
                        self.lease.as_ref(),
                        budget,
                        |attempt, budget| {
                            catalog
                                .inspect(attempt.operation, OperationInspectAccess::Request(budget))
                        },
                    )?;
                    return sealed
                        .approval
                        .set(approved)
                        .map_err(|_| IndexError::FenceLost);
                }
                authorize_prepared_product(
                    self.initial,
                    inputs,
                    observed,
                    product_file,
                    self.lease.as_ref(),
                    budget,
                )
            },
        )
    }

    fn commit_transition(
        &self,
        catalog: &dyn CatalogPublicationPort,
        publication: PreparedPublication,
        actions: &mut dyn WorkActionCursor,
        budget: &mut WorkBudget,
    ) -> Result<OperationStatus, IndexError> {
        let Some(sealed) = &self.sealed else {
            return catalog.commit_transition(publication, actions, budget);
        };
        let catalog = self
            .catalog
            .as_deref()
            .ok_or(IndexError::SnapshotUnavailable)?;
        let approved = sealed
            .approval
            .get()
            .ok_or(IndexError::SnapshotUnavailable)?;
        let bound = self.initial.candidate;
        if publication.attempt != bound.attempt
            || publication.expected != bound.prior_view
            || publication.expected_source != Some(bound.pinned_prior_source)
            || publication.next.identity != bound.next_view
            || publication.next.source != bound.next_source
        {
            return Err(IndexError::FenceLost);
        }
        let expected = NativeSourceSealCommitBindingV1 {
            attempt: bound.attempt,
            immutable_request: bound.immutable_request,
            prepared_claim_digest: self.initial.claim,
            prior_view: bound.prior_view,
            prior_source: bound.pinned_prior_source,
            published_view: bound.next_view,
            published_source: bound.next_source,
            seal: approved.seal,
        };
        self.lease
            .recheck_publication_custody_v1(&sealed.custody, budget)?;
        let PreparedSourceHistoryV1 {
            evidence: history,
            cut_memory: _cut_memory,
        } = sealed
            .history
            .lock()
            .map_err(|_| IndexError::FenceLost)?
            .take()
            .ok_or(IndexError::FenceLost)?;
        let committed = sealed.catalog.commit_source_with_seal_v1(
            catalog,
            publication,
            approved,
            history,
            actions,
            budget,
        )?;
        let published = committed.require_exact_v1(catalog, expected)?;
        Ok(OperationStatus::Published(published))
    }
}

fn selected_history_instance(
    profile: &IndexProfile,
    instance: IndexInstanceId,
) -> Result<&InstanceSpec, IndexError> {
    profile
        .instances
        .iter()
        .find(|spec| spec.instance == instance)
        .ok_or(IndexError::DigestConflict)
}

fn prepare_source_history(
    request: &UpdateRequest,
    prior: (&CatalogView, &IndexProfile),
    published: (&CatalogView, &IndexProfile),
    context: &mut AttemptContext<'_>,
) -> Result<PreparedSourceHistoryV1, IndexError> {
    use quanta_index_search_plane::native_history::read_native_source_history_member_v1;

    let bootstrap = request.kind.source_history_bootstrap_v1();
    let advance = request.kind.history_generation_advance_v1();
    let (instance, input, profile) = match (bootstrap, advance) {
        (Some(history), None) => (history.instance, history.input, history.profile),
        (None, Some(history)) => (history.instance, history.input, history.profile),
        (None, None) => {
            return Ok(PreparedSourceHistoryV1 {
                evidence: None,
                cut_memory: [None, None],
            });
        }
        (Some(_), Some(_)) => return Err(IndexError::DigestConflict),
    };
    if published.0.profile != profile {
        return Err(IndexError::DigestConflict);
    }
    let (predecessor, prior_memory) = if let Some(advance) = advance {
        let prior_spec = selected_history_instance(prior.1, advance.prior_instance)?;
        let (prior_member, _, memory) = read_native_source_history_member_v1(
            prior.0.members,
            prior_spec,
            None,
            context.objects,
            context.maps,
            context.budget,
        )?;
        if prior_member.cut != advance.expected {
            return Err(IndexError::DigestConflict);
        }
        (Some(prior_member), memory)
    } else {
        (None, None)
    };
    let published_spec = selected_history_instance(published.1, instance)?;
    let (published_member, generation_inputs, published_memory) =
        read_native_source_history_member_v1(
            published.0.members,
            published_spec,
            predecessor.as_ref().map(|prior| &prior.cut),
            context.objects,
            context.maps,
            context.budget,
        )?;
    if published_member.source_input != input
        || bootstrap.is_some_and(|history| history.next != published_member.cut)
    {
        return Err(IndexError::DigestConflict);
    }
    context.budget.checkpoint()?;
    Ok(PreparedSourceHistoryV1 {
        evidence: Some(NativeSourceHistoryEvidenceV1 {
            prior_profile: prior.0.profile,
            published_profile: published.0.profile,
            predecessor,
            published: published_member,
            generation_inputs,
        }),
        cut_memory: [prior_memory, published_memory],
    })
}

fn authorize_prepared_product(
    source: NativePreparedSourceIdentityV1,
    prepared_inputs: NativePreparedSourceProductInputsV1,
    observation: &PrivateProductObservationV1,
    product_file: Option<&File>,
    lease: &dyn NativePreparedSourceLeaseV1,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    with_rechecked_prepared_approval(
        source,
        prepared_inputs,
        observation,
        lease,
        budget,
        |budget| {
            let approval = lease.approve_product_observation(observation, product_file, budget)?;
            check_product_approval(source, observation, &approval)
        },
    )
}

fn read_approved_native_source_seal(
    prepared_inputs: NativePreparedSourceProductInputsV1,
    observation: &PrivateProductObservationV1,
    product_file: Option<&File>,
    lease: &dyn NativePreparedSourceLeaseV1,
    budget: &mut WorkBudget,
    read_pending: impl FnOnce(AttemptRef, &WorkBudget) -> Result<OperationStatus, IndexError>,
) -> Result<NativePreparedSourceApprovedSealV1, IndexError> {
    let source = lease.binding();
    check_binding(&prepared_inputs.source.candidate, &source)?;
    let approved = with_rechecked_prepared_approval(
        source,
        prepared_inputs,
        observation,
        lease,
        budget,
        |budget| {
            let approved =
                lease.approve_product_with_source_seal(observation, product_file, budget)?;
            check_product_approval(source, observation, &approved.approval)?;
            if !approved.seal.is_valid() {
                return Err(IndexError::FenceLost);
            }
            Ok(approved)
        },
    )?;
    let attempt = source.candidate.attempt;
    require_original_pending(attempt, read_pending(attempt, budget)?)?;
    Ok(approved)
}

fn with_rechecked_prepared_approval<T>(
    source: NativePreparedSourceIdentityV1,
    prepared_inputs: NativePreparedSourceProductInputsV1,
    observation: &PrivateProductObservationV1,
    lease: &dyn NativePreparedSourceLeaseV1,
    budget: &mut WorkBudget,
    approve: impl FnOnce(&mut WorkBudget) -> Result<T, IndexError>,
) -> Result<T, IndexError> {
    check_product_inputs(source, prepared_inputs)?;
    require_observed_product_inputs(prepared_inputs, observation)?;
    require_same_product_inputs(prepared_inputs, lease.reopen_product_inputs(budget)?)?;
    let approved = approve(budget)?;
    // The S approval exchange can overlap a Prepared rebind. Recheck both
    // input roots along with the Source binding before letting Q enter CAS.
    require_same_product_inputs(prepared_inputs, lease.reopen_product_inputs(budget)?)?;
    if lease.reopen(budget)? != source {
        return Err(IndexError::FenceLost);
    }
    budget.checkpoint()?;
    Ok(approved)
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
    fn sealed_source_refuses_provider_without_owned_custody() -> Result<(), IndexError> {
        let (candidate, request) = fixture()?;
        let initial = identity(candidate);
        let drops = Arc::new(AtomicUsize::new(0));
        let mut admission = NativeSourcePrecommitAdmissionV1::new(Arc::new(FakeAuthority {
            initial,
            reopened: Ok(initial),
            drops: Arc::clone(&drops),
        }));
        admission.seal_catalog = Some(Arc::new(SqlitePreparedSourceSealCatalogV1));
        assert!(matches!(
            admission.acquire(&candidate, &request, &mut budget()),
            Err(IndexError::SnapshotUnavailable)
        ));
        assert_eq!(drops.load(Ordering::SeqCst), 1);

        admission.seal_catalog = None;
        let ordinary = admission.acquire(&candidate, &request, &mut budget())?;
        assert_eq!(drops.load(Ordering::SeqCst), 1);
        drop(ordinary);
        assert_eq!(drops.load(Ordering::SeqCst), 2);
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn prepared_custody_refuses_swapped_roles_and_holds_all_locks_after_sender_close()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::native_product::{
            NativePreparedSourceCustodyFileIdentityV1, NativePreparedSourceCustodyFilesV1,
        };
        use rustix::fs::{FlockOperation, flock};
        use std::os::unix::fs::MetadataExt as _;

        let (candidate, _) = fixture()?;
        let initial = identity(candidate);
        let directory = tempfile::tempdir()?;
        let paths =
            ["lifecycle", "current", "snapshot", "objects"].map(|name| directory.path().join(name));
        for path in &paths[..2] {
            drop(File::create(path)?);
        }
        for path in &paths[2..] {
            std::fs::create_dir(path)?;
        }
        // Resolve the expected roles independently, before opening the sender locks.
        let expected = |index: usize| -> std::io::Result<_> {
            let metadata = paths[index].metadata()?;
            Ok(NativePreparedSourceCustodyFileIdentityV1 {
                device: metadata.dev(),
                inode: metadata.ino(),
                owner_uid: metadata.uid(),
            })
        };
        let identities = || -> std::io::Result<_> {
            Ok(NativePreparedSourceCustodyFilesV1 {
                lifecycle: expected(0)?,
                current: expected(1)?,
                btrfs_snapshot: expected(2)?,
                source_cas_objects: expected(3)?,
            })
        };
        let sender = [
            File::open(&paths[0])?,
            File::open(&paths[1])?,
            File::open(&paths[2])?,
            File::open(&paths[3])?,
        ];
        for file in &sender {
            flock(file, FlockOperation::NonBlockingLockShared)?;
        }
        let descriptors = |snapshot, objects| -> std::io::Result<_> {
            let descriptor =
                |index: usize| sender[index].try_clone().map(std::os::fd::OwnedFd::from);
            Ok(NativePreparedSourceCustodyFilesV1 {
                lifecycle: descriptor(0)?,
                current: descriptor(1)?,
                btrfs_snapshot: descriptor(snapshot)?,
                source_cas_objects: descriptor(objects)?,
            })
        };
        assert!(matches!(
            NativePreparedSourceCustodyV1::accept_v1(
                initial,
                identities()?,
                descriptors(3, 2)?,
                &mut budget()
            ),
            Err(IndexError::FenceLost)
        ));
        let reopened_snapshot = NativePreparedSourceCustodyFilesV1 {
            btrfs_snapshot: File::open(&paths[2])?.into(),
            ..descriptors(2, 3)?
        };
        assert!(matches!(
            NativePreparedSourceCustodyV1::accept_v1(
                initial,
                identities()?,
                reopened_snapshot,
                &mut budget()
            ),
            Err(IndexError::FenceLost)
        ));
        let custody = NativePreparedSourceCustodyV1::accept_v1(
            initial,
            identities()?,
            descriptors(2, 3)?,
            &mut budget(),
        )?;
        let mut replaced = initial;
        replaced.candidate.attempt.fence += 1;
        assert!(matches!(
            custody.require_binding_v1(replaced),
            Err(IndexError::FenceLost)
        ));
        flock(&sender[0], FlockOperation::Unlock)?;
        assert!(matches!(
            custody.require_live_v1(&mut budget()),
            Err(IndexError::FenceLost)
        ));
        flock(&sender[0], FlockOperation::NonBlockingLockShared)?;

        drop(sender);
        custody.require_live_v1(&mut budget())?;
        let probes = [
            File::open(&paths[0])?,
            File::open(&paths[1])?,
            File::open(&paths[2])?,
            File::open(&paths[3])?,
        ];
        for probe in &probes {
            assert_eq!(
                flock(probe, FlockOperation::NonBlockingLockExclusive),
                Err(rustix::io::Errno::WOULDBLOCK)
            );
        }
        drop(custody);
        for probe in &probes {
            flock(probe, FlockOperation::NonBlockingLockExclusive)?;
        }
        Ok(())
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
            prepared_inputs: Some((ObjectRef(Digest([71; 32])), ObjectRef(Digest([72; 32])))),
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
            seal_approvals: std::cell::Cell<usize>,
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
                _product_file: Option<&File>,
                _budget: &mut WorkBudget,
            ) -> Result<NativePreparedSourcePublicationApprovalV1, IndexError> {
                self.approvals.set(self.approvals.get() + 1);
                Ok(self.approval.clone())
            }

            fn approve_product_with_source_seal(
                &self,
                _observation: &PrivateProductObservationV1,
                _product_file: Option<&File>,
                _budget: &mut WorkBudget,
            ) -> Result<NativePreparedSourceApprovedSealV1, IndexError> {
                self.seal_approvals.set(self.seal_approvals.get() + 1);
                Ok(NativePreparedSourceApprovedSealV1 {
                    approval: self.approval.clone(),
                    seal: NativePreparedSourceSealV1 {
                        role: NativePreparedSourceSealRoleV1::Changed,
                        target_snapshot: 42,
                        storage_root: Digest([75; 32]),
                        transition: Digest([76; 32]),
                    },
                })
            }
        }

        let (source, observation, approval) = product_approval_fixture()?;
        let (structural, runtime_metadata) = observation
            .prepared_inputs
            .ok_or(IndexError::SnapshotUnavailable)?;
        let inputs = NativePreparedSourceProductInputsV1 {
            source,
            structural,
            runtime_metadata,
        };
        let changed_structural = NativePreparedSourceProductInputsV1 {
            structural: ObjectRef(Digest([73; 32])),
            ..inputs
        };
        let changed_metadata = NativePreparedSourceProductInputsV1 {
            runtime_metadata: ObjectRef(Digest([74; 32])),
            ..inputs
        };
        let make_lease =
            |reopens: [NativePreparedSourceProductInputsV1; 2], custody_live| ApprovalLease {
                reads: std::cell::RefCell::new(reopens.into_iter()),
                approval: approval.clone(),
                approvals: std::cell::Cell::new(0),
                seal_approvals: std::cell::Cell::new(0),
                custody_live,
            };
        for (presented, reopens, custody_live, expected_approval_calls, expected) in [
            (inputs, [inputs, inputs], true, 1, Ok(())),
            (
                changed_structural,
                [changed_structural, changed_structural],
                true,
                0,
                Err(IndexError::FenceLost),
            ),
            (
                changed_metadata,
                [changed_metadata, changed_metadata],
                true,
                0,
                Err(IndexError::FenceLost),
            ),
            (
                inputs,
                [changed_structural, inputs],
                true,
                0,
                Err(IndexError::FenceLost),
            ),
            (
                inputs,
                [inputs, changed_structural],
                true,
                1,
                Err(IndexError::FenceLost),
            ),
            (
                inputs,
                [inputs, changed_metadata],
                true,
                1,
                Err(IndexError::FenceLost),
            ),
            (
                inputs,
                [inputs, inputs],
                false,
                1,
                Err(IndexError::FenceLost),
            ),
        ] {
            let lease = make_lease(reopens, custody_live);
            assert_eq!(
                authorize_prepared_product(
                    source,
                    presented,
                    &observation,
                    None,
                    &lease,
                    &mut budget()
                ),
                expected
            );
            assert_eq!(lease.approvals.get(), expected_approval_calls);
            assert_eq!(lease.seal_approvals.get(), 0);

            for rotated in [false, true] {
                let lease = make_lease(reopens, custody_live);
                let mut checked_pending = false;
                let result = read_approved_native_source_seal(
                    presented,
                    &observation,
                    None,
                    &lease,
                    &mut budget(),
                    |attempt, _budget| {
                        assert_eq!(attempt, source.candidate.attempt);
                        checked_pending = true;
                        let observed = if rotated {
                            AttemptRef {
                                attempt: AttemptId([79; 16]),
                                fence: attempt.fence + 1,
                                ..attempt
                            }
                        } else {
                            attempt
                        };
                        Ok(OperationStatus::Pending(observed))
                    },
                );
                assert_eq!(checked_pending, expected.is_ok());
                if let Ok(approved) = &result {
                    assert_eq!(approved.approval, approval);
                    assert_eq!(approved.seal.target_snapshot, 42);
                }
                let expected_seal = if rotated && expected.is_ok() {
                    Err(IndexError::FenceLost)
                } else {
                    expected.clone()
                };
                assert_eq!(result.map(|_| ()), expected_seal);
                assert_eq!(lease.approvals.get(), 0);
                assert_eq!(lease.seal_approvals.get(), expected_approval_calls);
            }
        }
        let evidence = PrivateProductObservationV1 {
            prepared_inputs: None,
            ..observation
        };
        let lease = make_lease([inputs, inputs], true);
        assert_eq!(
            authorize_prepared_product(source, inputs, &evidence, None, &lease, &mut budget()),
            Err(IndexError::FenceLost)
        );
        assert_eq!(
            read_approved_native_source_seal(
                inputs,
                &evidence,
                None,
                &lease,
                &mut budget(),
                |_, _| { Ok(OperationStatus::Pending(source.candidate.attempt)) }
            ),
            Err(IndexError::FenceLost)
        );
        assert_eq!(lease.approvals.get(), 0);
        assert_eq!(lease.seal_approvals.get(), 0);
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
