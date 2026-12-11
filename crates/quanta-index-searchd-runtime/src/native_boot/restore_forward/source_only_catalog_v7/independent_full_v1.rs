//! D02 verification and publication with an independently issued Source FULL.

use super::super::{
    preserved_native_v1::verify_source_files_v1, verify_preserved_native_history_v7,
};
use super::*;
use crate::native_product::boot::source_body_recovery_v1::VerifiedCandidateRecoveryBodyV1;
use crate::native_recovery::{InstalledIndependentFullV1, require_source_only_host_preflight_v7};
use quanta_index_contract::{
    native_independent_source_recovery_v1::{
        IndependentNativeFullBindingV1, IndependentRecoveryPublicationV1,
        IndependentRecoverySourceCustodyV1, NativeCutoverIndependentFullEvidenceV1,
    },
    source_observation_manifest_v1::VerifiedSourceObservationManifestV1,
};

#[derive(Clone, Copy)]
enum IndependentFullProducerV1<'a> {
    Installed(&'a NativeCutoverIndependentFullEvidenceV1),
    #[cfg(test)]
    Fixture(IndependentRecoverySourceCustodyV1),
}

pub(crate) fn publish_installed_independent_full_v1(
    locked: &mut LockedDeploymentSelectionV1,
    installed: &InstalledIndependentFullV1<'_>,
    history: RestoreForwardHistoryV1<'_>,
    budget: &mut WorkBudget,
    checkpoint: &mut impl FnMut(&mut WorkBudget) -> Result<()>,
) -> std::result::Result<DeploymentSelectionPublishedV1, DeploymentSelectionErrorV1> {
    let evidence = installed.evidence_v1();
    publish_with_producer_v1(
        locked,
        &evidence.binding,
        IndependentFullProducerV1::Installed(evidence),
        installed.manifest_v1(),
        history,
        budget,
        checkpoint,
    )
}

#[cfg(test)]
pub(in crate::native_product::boot) fn publish_independent_full_v1(
    locked: &mut LockedDeploymentSelectionV1,
    binding: &IndependentNativeFullBindingV1,
    source_custody: IndependentRecoverySourceCustodyV1,
    manifest: &VerifiedSourceObservationManifestV1,
    history: RestoreForwardHistoryV1<'_>,
    budget: &mut WorkBudget,
    checkpoint: &mut impl FnMut(&mut WorkBudget) -> Result<()>,
) -> std::result::Result<DeploymentSelectionPublishedV1, DeploymentSelectionErrorV1> {
    publish_with_producer_v1(
        locked,
        binding,
        IndependentFullProducerV1::Fixture(source_custody),
        manifest,
        history,
        budget,
        checkpoint,
    )
}

fn publish_with_producer_v1(
    locked: &mut LockedDeploymentSelectionV1,
    binding: &IndependentNativeFullBindingV1,
    producer: IndependentFullProducerV1<'_>,
    manifest: &VerifiedSourceObservationManifestV1,
    history: RestoreForwardHistoryV1<'_>,
    budget: &mut WorkBudget,
    checkpoint: &mut impl FnMut(&mut WorkBudget) -> Result<()>,
) -> std::result::Result<DeploymentSelectionPublishedV1, DeploymentSelectionErrorV1> {
    let before = DeploymentSelectionErrorV1::RefusedBeforeRename;
    let installed_evidence = match producer {
        IndependentFullProducerV1::Installed(evidence) => Some(evidence),
        #[cfg(test)]
        IndependentFullProducerV1::Fixture(_) => None,
    };
    let (candidate, body, installed, root_inode) = (|| -> Result<_> {
        if locked.current_v1().fingerprint_v1() != binding.previous.selection_sha256
            || locked.candidate_v1().fingerprint_v1() != binding.candidate.selection_sha256
        {
            return Err(IndexError::DigestConflict.into());
        }
        checkpoint(budget)?;
        let candidate = HeldPreviousNativeV1::acquire_v1(locked.candidate_v1(), budget)?;
        let observed = candidate.observed_v1();
        let selected = observed
            .snapshot
            .selected
            .as_ref()
            .ok_or(IndexError::SnapshotUnavailable)?;
        if selected.publication != observed.current_head
            || selected.retired_projection_policy.is_some()
            || candidate
                .selected_config_v1()
                .legacy_repomap_selection
                .is_some()
        {
            return Err(IndexError::DigestConflict.into());
        }
        let actual = IndependentRecoveryPublicationV1 {
            selection_sha256: candidate.selection_sha256_v1(),
            root_nonce: Digest(observed.snapshot.root_nonce),
            operation: selected.operation,
            view: selected.publication.identity,
            source_cut: selected.publication.source.input_context_digest()?,
        };
        let body = candidate.with_protected_routes_v1(budget, |routes, reader, budget| {
            let [head] = routes.heads.as_slice() else {
                return Err(IndexError::DigestConflict.into());
            };
            if routes.native_origin.is_some()
                || !routes.repomap_heads.is_empty()
                || head.repo_id != binding.repo_id
                || head.revision_id != binding.revision_id
                || head.source_operation != selected.operation
                || head.source_publication != selected.publication
            {
                return Err(IndexError::DigestConflict.into());
            }
            let (source_custody, request) = match producer {
                IndependentFullProducerV1::Installed(evidence) => (
                    require_initial_full_seal_v1(&candidate, routes, reader, evidence, budget)?,
                    Some(&evidence.physical.initial_full.request),
                ),
                #[cfg(test)]
                IndependentFullProducerV1::Fixture(custody) => (custody, None),
            };
            let matched = binding.require_candidate_v1(actual, source_custody, manifest)?;
            Ok(VerifiedCandidateRecoveryBodyV1::verify_v1(
                matched,
                request,
                reader,
                &selected.publication.source,
                budget,
            )?)
        })?;
        let install_catalog_digest = locked
            .candidate_v1()
            .native_command_v1()
            .and_then(|command| command.install_catalog_digest)
            .ok_or(IndexError::SnapshotUnavailable)?;
        if locked.requires_candidate_install_attestation_v1()
            && candidate.install_catalog_digest_v1(budget)? != install_catalog_digest
        {
            return Err(IndexError::DigestConflict.into());
        }
        let installed = SourceOnlyRecoveryIdentityV2 {
            boot_root_nonce: actual.root_nonce,
            boot_operation: actual.operation.key,
            install_catalog_digest,
            source_operation: actual.operation.key,
            source_request: actual.operation.request,
            source_view: actual.view,
            source_cut: selected.publication.source,
        };
        let root_inode = candidate.current_root_inode_v1()?;
        Ok((candidate, body, installed, root_inode))
    })()
    .map_err(before)?;

    // Release the candidate namespace reader before entering the old root.
    // The candidate root lease and funded body survive both publisher checks.
    let proof = body.for_previous_v1();
    let verified = (|| -> Result<_> {
        checkpoint(budget)?;
        let previous = HeldPreviousNativeV1::acquire_retained_source_v1(
            locked.current_v1(),
            Some(&proof),
            budget,
        )?;
        let old = &previous.observed_v1().current_head;
        let new = &candidate.observed_v1().current_head;
        // The first independent FULL covers one direct Source-only route.
        // Projection retirement and RepoMap transfers require their own proof.
        if previous
            .selected_config_v1()
            .legacy_repomap_selection
            .is_some()
            || previous
                .observed_v1()
                .snapshot
                .selected
                .as_ref()
                .is_none_or(|selected| {
                    selected.retired_projection_policy.is_some() || selected.publication != *old
                })
            || old.profile != new.profile
            || [old.projections, new.projections, old.coverage, new.coverage]
                .into_iter()
                .any(|root| root.0.is_some())
        {
            return Err(IndexError::DigestConflict.into());
        }
        let reconstruction = previous.reconstructed_source_v1()?;
        candidate.with_current_source_reader_v1(budget, |new, new_reader, budget| {
            previous.with_protected_routes_v1(budget, |routes, old_reader, budget| {
                if let Some(evidence) = installed_evidence {
                    let [head] = routes.heads.as_slice() else {
                        return Err(IndexError::DigestConflict.into());
                    };
                    let prior = evidence.physical.previous_native.as_ref()
                        .ok_or(IndexError::SnapshotUnavailable)?;
                    if prior.coverage.previous_source_operation != head.source_operation.key
                        || matches!(&prior.publication,
                            NativeCutoverPreviousPublicationV6::SourceOnlyV7(lineage)
                            if lineage.current_publication_v7().request_ref != head.source_operation.request
                        )
                    {
                        return Err(IndexError::DigestConflict.into());
                    }
                }
                let _files = verify_source_files_v1(
                    old_reader,
                    new_reader,
                    &old.source,
                    &new.source,
                    reconstruction.as_ref(),
                    None,
                    budget,
                )?;
                Ok(())
            })
        })?;
        if let Some(evidence) = installed_evidence {
            verify_independent_full_host_v1(
                locked.current_v1(),
                &previous,
                installed.boot_root_nonce,
                &evidence.physical,
                budget,
            )?;
        }
        verify_preserved_native_history_v7(&previous, &candidate, budget)?;
        let history = candidate.measure_boot_installed_history_v7(budget)?;
        let verified = VerifiedSourceOnlyRecoveryV7 {
            before: binding.previous.selection_sha256,
            after: binding.candidate.selection_sha256,
            candidate,
            previous: SourceOnlyPredecessorV7::Native {
                held: previous,
                repomap: None,
            },
            installed,
            root_inode,
            history,
        };
        verified.require_current_v7(budget)?;
        Ok(verified)
    })()
    .map_err(before)?;
    verified.publish_v7(locked, history, budget, checkpoint)
}

fn verify_independent_full_host_v1(
    document: &DeploymentSelectionDocumentV1,
    held: &HeldPreviousNativeV1<'_>,
    candidate_nonce: Digest,
    evidence: &NativeCutoverSourceOnlyEvidenceV6,
    budget: &mut WorkBudget,
) -> Result<()> {
    let previous = evidence
        .previous_native
        .as_ref()
        .ok_or(IndexError::SnapshotUnavailable)?;
    let (mut watches, _watch_memory) = allocate_catalog_watches_v7(evidence, budget)?;
    match &previous.publication {
        NativeCutoverPreviousPublicationV6::HistoricalV5(artifact) => {
            verify_historical_publication_v7(
                held,
                previous,
                artifact,
                evidence,
                &mut watches,
                budget,
            )?;
        }
        NativeCutoverPreviousPublicationV6::SourceOnlyV7(lineage) => {
            let _previous_publication = verify_held_publications_v7(
                document,
                held,
                &lineage.initial_full,
                &lineage.successors,
                HeldSourceLineageCustodyV7::IndependentFullPredecessor,
                budget,
            )?;
        }
    }
    // The candidate's InitialFull seal and the previous lineage have already
    // been matched to their own Catalogs. Use those lineages to join Host rows.
    let (mut rows, _row_memory) = allocate_source_fact_rows_v7(evidence, budget)?;
    append_source_only_watches_v7(evidence, candidate_nonce, &mut watches, &mut rows, budget)?;
    require_source_only_host_preflight_v7(evidence, &mut watches, budget)
}

fn require_initial_full_seal_v1(
    candidate: &HeldPreviousNativeV1<'_>,
    routes: &quanta_index_contract::index::NativeProtectedSourceRoutesV1,
    reader: &FileObjectReader,
    evidence: &NativeCutoverIndependentFullEvidenceV1,
    budget: &mut WorkBudget,
) -> Result<IndependentRecoverySourceCustodyV1> {
    let expected = evidence.binding.private_source_custody;
    let selected = candidate.observed_v1();
    let source = &evidence.physical.initial_full;
    let mut found = false;
    let observed = verify_native_source_root_publications_with_routes_v1(
        candidate.selected_config_v1().state_root.as_path(),
        candidate.catalog_io_v1(),
        expected.operation.key.workspace,
        routes,
        budget,
        |snapshot, catalog, head, operation, publication, budget| {
            if operation.source_mode == quanta_index_contract::index::SourceOperationMode::Unchanged
            {
                return Ok(());
            }
            if found || *operation != expected.operation || publication != head {
                return Err(IndexError::DigestConflict);
            }
            snapshot.require_source_seal_coverage_v1(true)?;
            let (committed, product_root) = catalog.require_independent_full_product_custody_v1(
                &expected,
                evidence.prepared_claim,
                budget,
            )?;
            if committed.prior_source != source.target.expected_source
                || !evidence.matches_candidate_source_seal_v1(
                    committed.seal.target_snapshot,
                    committed.seal.storage_root,
                    committed.seal.transition,
                )
            {
                return Err(IndexError::DigestConflict);
            }
            candidate.verify_product_root_closure_v1(reader, product_root, budget)?;
            found = true;
            Ok(())
        },
    )?;
    if !found
        || observed.snapshot.root_nonce != selected.snapshot.root_nonce
        || observed.snapshot.selected != selected.snapshot.selected
        || observed.snapshot.namespace != selected.snapshot.namespace
        || observed.current_head != selected.current_head
    {
        return Err(IndexError::DigestConflict.into());
    }
    Ok(expected)
}
