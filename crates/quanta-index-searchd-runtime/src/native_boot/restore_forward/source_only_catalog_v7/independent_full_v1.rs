//! D02 verification and publication with an independently issued Source FULL.

use super::super::{
    preserved_native_v1::verify_source_files_v1, verify_preserved_native_history_v7,
};
use super::*;
use crate::native_product::boot::source_body_recovery_v1::VerifiedCandidateRecoveryBodyV1;
use quanta_index_contract::{
    native_independent_source_recovery_v1::{
        IndependentNativeFullBindingV1, IndependentRecoveryPublicationV1,
        IndependentRecoverySourceCustodyV1,
    },
    source_observation_manifest_v1::VerifiedSourceObservationManifestV1,
};

// A typed producer input is supplied explicitly by the D02 fixture until the
// installed FD6 reader authenticates it. Existing V7 evidence cannot enter here.
pub(in crate::native_product::boot) fn publish_independent_full_v1(
    locked: &mut LockedDeploymentSelectionV1,
    binding: &IndependentNativeFullBindingV1,
    source_custody: IndependentRecoverySourceCustodyV1,
    manifest: &VerifiedSourceObservationManifestV1,
    history: RestoreForwardHistoryV1<'_>,
    budget: &mut WorkBudget,
    checkpoint: &mut impl FnMut(&mut WorkBudget) -> Result<()>,
) -> std::result::Result<DeploymentSelectionPublishedV1, DeploymentSelectionErrorV1> {
    let before = DeploymentSelectionErrorV1::RefusedBeforeRename;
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
        let matched = binding.require_candidate_v1(actual, source_custody, manifest)?;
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
            // Compare the producer's prior view with the original request
            // authenticated by the held candidate, under the same reader.
            let prior_view = {
                let request = reader.get(selected.operation.request, budget)?;
                quanta_index_kernel::with_decoded_update_request_v1(
                    &request.payload,
                    budget,
                    |request, _| request.expected_view,
                )?
            };
            if prior_view != source_custody.prior_view {
                return Err(IndexError::DigestConflict.into());
            }
            Ok(VerifiedCandidateRecoveryBodyV1::verify_v1(
                matched,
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
            previous.with_current_source_reader_v1(budget, |old, old_reader, budget| {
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
