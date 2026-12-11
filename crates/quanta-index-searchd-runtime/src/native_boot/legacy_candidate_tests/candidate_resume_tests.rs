//! A sealed candidate may reopen only while its exact protected BOOT is current.

use super::*;
use crate::native::prepare_native_boot_authority;
use quanta_index_catalog::SqliteCatalog;
use quanta_index_contract::index::{
    NativeProtectedSourceHeadV1, NativeProtectedSourceRoutesV1,
    native_protected_source_route_seal_key_v1, native_protected_view_marker_bytes_v1,
    native_protected_view_marker_ref_v1,
};
use quanta_index_contract::native_independent_source_recovery_v1::{
    IndependentNativeFullBindingV1, IndependentNativeFullMismatchV1,
    IndependentRecoveryPublicationV1, IndependentRecoverySourceCustodyV1,
};
use quanta_index_contract::native_protocol::{
    NativeImmutableObjectChildrenV1, NativeImmutableObjectPayloadV1,
};
use quanta_index_contract::{RepoId, RevisionId};
use quanta_index_core::index::{
    WorkBudget,
    ports::{CatalogCustodyMaintenancePort, CatalogExactHistoryPort, CatalogReadPort},
};
use quanta_index_searchd::app::runtime::StateRootLease;

fn candidate_guard(fixture: &PreparedNativeFixture) -> Result<()> {
    let lease = Arc::new(StateRootLease::acquire_existing(&fixture.root)?);
    let request = request();
    fixture.config.admit_state_root_quota(&lease, &request)?;
    let authority = prepare_native_boot_authority(
        lease,
        &fixture.config.socket_path,
        &fixture.config.resources,
        &request,
    )?;
    let registry = compose_boot_registry(&fixture.config)?;
    boot::require_candidate_start_v1(&authority, &fixture.config, &registry, &request)?;
    boot::require_retired(&authority)
}

fn start_candidate(fixture: &mut PreparedNativeFixture, name: &str) -> TestResult {
    let authority = prepare_unselected_authority(&fixture.config, &request())?;
    let service = bind(
        &fixture.config,
        fixture.config_digest,
        compose(&fixture.config)?,
        authority,
        &request(),
        true,
        None,
    )?;
    let shutdown = service.shutdown_handle();
    fixture.running = RunningFixture {
        shutdown,
        thread: Some(
            thread::Builder::new()
                .name(name.into())
                .spawn(move || service.run(Duration::from_millis(10)))?,
        ),
    };
    Ok(())
}

fn route_seal_key(fixture: &PreparedNativeFixture) -> TestResult<OperationKey> {
    let NativeIndexResponse::RootScopedView(root) = fixture.client.request(
        NativeIndexRequest::ObserveRootView(ViewSelection::Exact(fixture.native_view)),
        &request(),
    )?
    else {
        return Err("candidate root identity was not observed".into());
    };
    Ok(native_protected_source_route_seal_key_v1(
        fixture.captured.operation,
        root.root_nonce,
    )?)
}

fn stage_immutable(
    client: &NativeUdsClient,
    ingress: quanta_index_contract::index::IngressRef,
    bytes: Vec<u8>,
    children: Vec<quanta_index_contract::index::ObjectRef>,
) -> TestResult<quanta_index_contract::index::ObjectRef> {
    let NativeIndexResponse::Staged(reference) = client.request(
        NativeIndexRequest::StageImmutableObject {
            ingress,
            bytes: NativeImmutableObjectPayloadV1::new(bytes)?,
            children: NativeImmutableObjectChildrenV1::new(children)?,
        },
        &request(),
    )?
    else {
        return Err("candidate immutable object was not staged".into());
    };
    Ok(reference)
}

fn sealed_candidate_fixture() -> TestResult<(
    PreparedNativeFixture,
    quanta_index_contract::index::ObjectRef,
)> {
    let mut fixture = prepare_native_fixture()?;
    let route = seal_fixture(&mut fixture)?;
    Ok((fixture, route))
}

fn seal_fixture(
    fixture: &mut PreparedNativeFixture,
) -> TestResult<quanta_index_contract::index::ObjectRef> {
    fixture.running.stop()?;
    let primary = fixture.captured.operation;
    let published =
        boot::with_admitted_control_budget(&fixture.config, request(), false, |budget, _| {
            boot::with_boot_authority(&fixture.config, budget, |authority, budget| {
                let result = quanta_index_catalog::verify_native_published_operation(
                    &fixture.root,
                    authority.io.as_ref(),
                    primary,
                    budget,
                )?;
                let published = (
                    result.operation().clone(),
                    result.publication_metadata().clone(),
                );
                boot::require_retired(&authority)?;
                Ok(published)
            })
        })?;
    start_candidate(fixture, "candidate-resume-seal")?;
    let route = NativeProtectedSourceRoutesV1 {
        wire_version: NativeProtectedSourceRoutesV1::WIRE_VERSION,
        native_origin: None,
        heads: vec![NativeProtectedSourceHeadV1 {
            repo_id: RepoId::new("candidate-resume")?,
            revision_id: RevisionId::new("revision-resume")?,
            source_operation: published.0,
            source_publication: published.1.clone(),
            operation: published.0,
            publication: published.1,
        }],
        repomap_heads: Vec::new(),
    };
    route.validate()?;
    let ingress = fixture
        .client
        .begin_input(route_seal_key(fixture)?, &request())?;
    let marker = stage_immutable(
        &fixture.client,
        ingress,
        native_protected_view_marker_bytes_v1(fixture.native_view)?,
        Vec::new(),
    )?;
    require(
        marker == native_protected_view_marker_ref_v1(fixture.native_view)?,
        "candidate marker differs from exact view",
    )?;
    let route_ref = stage_immutable(
        &fixture.client,
        ingress,
        serde_json::to_vec(&route)?,
        route.children()?,
    )?;
    require(
        route_ref == route.object_ref()?,
        "candidate route identity differs",
    )?;
    let NativeIndexResponse::RootScopedView(sealed) = fixture.client.request(
        NativeIndexRequest::SealCandidateWithSourceRoutes {
            primary,
            ingress,
            routes: route_ref,
        },
        &request(),
    )?
    else {
        return Err("candidate protected BOOT was not sealed".into());
    };
    require(
        sealed.view.identity == fixture.native_view,
        "candidate BOOT changed head",
    )?;
    fixture.running.stop()?;
    Ok(route_ref)
}

const RECOVERED_SOURCE_BYTES: &[u8] = b"actual Q source needle";

fn recovered_source_body_path(fixture: &PreparedNativeFixture) -> TestResult<std::path::PathBuf> {
    let reference =
        quanta_index_contract::index::native_immutable_object_ref_v1(RECOVERED_SOURCE_BYTES, &[])
            .ok_or("fixture body identity")?;
    let hex = super::hex(reference.0);
    Ok(fixture
        .root
        .join("native-objects/objects")
        .join(&hex[..2])
        .join(&hex))
}

fn verify_reconstructed_source(
    fixture: &PreparedNativeFixture,
    repository: &RepoId,
    revision: &RevisionId,
) -> Result<()> {
    use boot::source_body_recovery_v1::ReconstructedOldSourceV1;
    use quanta_index_storage::SourceBodyRecoveryTargetV1;

    boot::with_admitted_control_budget(&fixture.config, request(), false, |budget, _| {
        boot::with_boot_authority(&fixture.config, budget, |authority, budget| {
            let observed = quanta_index_catalog::verify_native_boot_catalog(
                &fixture.root,
                authority.io.as_ref(),
                budget,
            )?;
            let selected = observed
                .selected
                .as_ref()
                .ok_or(IndexError::SnapshotUnavailable)?;
            let registry = compose_boot_registry(&fixture.config)?;
            let reconstructed = ReconstructedOldSourceV1 {
                cut: &selected.publication.source,
                revision,
                body: SourceBodyRecoveryTargetV1 {
                    repository,
                    path: "legacy-negative.rs",
                    candidate_bytes: RECOVERED_SOURCE_BYTES,
                },
                separately_protected_roots: &[],
            };
            let _history = boot::authenticate_with_legacy_history_v1(
                &authority,
                &observed,
                selected,
                &registry,
                fixture.config.resources.physical.inventory.max_entries,
                None,
                None,
                None,
                boot::ProtectedRouteCheckV1::Retained(Some(&reconstructed)),
                false,
                fixture.config.retained_text(),
                budget,
            )?;
            boot::require_retired(&authority)
        })
    })
}

fn prepare_held_recovery_selection(
    fixture: &PreparedNativeFixture,
) -> TestResult<(std::path::PathBuf, IndependentRecoveryPublicationV1)> {
    use std::os::unix::fs::OpenOptionsExt as _;

    let (identity, operation, view, source_cut) =
        boot::with_admitted_control_budget(&fixture.config, request(), false, |budget, _| {
            boot::with_boot_authority(&fixture.config, budget, |authority, budget| {
                let observed = quanta_index_catalog::verify_native_boot_catalog(
                    &fixture.root,
                    authority.io.as_ref(),
                    budget,
                )?;
                let selected = observed
                    .selected
                    .as_ref()
                    .ok_or(IndexError::SnapshotUnavailable)?;
                Ok((
                    boot::identity(observed.root_nonce, selected)?,
                    selected.operation,
                    selected.publication.identity,
                    selected.publication.source.input_context_digest()?,
                ))
            })
        })?;
    let command = NativeStateCommandV1 {
        mode: NativeCommandModeV1::SelectCandidate {
            root_nonce: identity.root_nonce,
            source_cut_digest: identity.source_cut_digest,
            protected_source_routes: identity.protected_source_routes,
            retired_projection_policy: identity.retired_projection_policy,
        },
        config_path: fixture.config_path.clone(),
        identity: None,
        config_digest: Some(fixture.config_digest),
        install_catalog_digest: None,
        select_operation: Some(fixture.captured.operation),
        receipt_path: Some(fixture.receipt_path.clone()),
    };
    let registry = compose_boot_registry(&fixture.config)?;
    require(
        boot::execute(&command, &fixture.config, &registry, request())?.is_none(),
        "presealed recovery fixture SELECT returned a live authority",
    )?;
    let wire = super::restore_forward_tests::selected_native_wire_v1(fixture)?;
    let path = fixture.base.join("d02-held-selection.json");
    fs::write(&path, &wire)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    let _lock = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(fixture.base.join(".quanta-index-deployment.lock"))?;
    Ok((
        path,
        IndependentRecoveryPublicationV1 {
            selection_sha256: Digest(Sha256::digest(&wire).into()),
            root_nonce: Digest(identity.root_nonce),
            operation,
            view,
            source_cut,
        },
    ))
}

fn publish_independent_fixture_full(
    candidate: &mut PreparedNativeFixture,
    previous_selection: &std::path::Path,
    previous: IndependentRecoveryPublicationV1,
    repository: &RepoId,
    revision: &RevisionId,
) -> TestResult {
    use crate::deployment_selection::{
        DeploymentSelectionBeforeDocumentV1, DeploymentSelectionErrorV1,
        DeploymentSelectionResolutionV1, with_locked_deployment_selection_reconciliation_v1,
        with_locked_published_recovery_v1,
    };
    use quanta_index_contract::{
        index::{
            AttemptId, AttemptRef, ImmutableOperation, ObjectRef, ViewRef,
            native_update_request_object_ref_with_work_v1,
        },
        native_cutover_evidence_v1::{
            NativeCutoverControlBeginV1, NativeCutoverEvidenceBeforeSelectionV1,
            NativeCutoverRecoveryModeV1,
        },
        query::ExactRepoRelativePathV1,
        source_observation_manifest_v1::{
            SourceObservationBindingV1, SourceObservationIncludedV1, SourceObservationManifestV1,
        },
    };

    let NativeIndexResponse::RootScopedView(live) = candidate.client.request(
        NativeIndexRequest::ObserveRootView(ViewSelection::Exact(candidate.native_view)),
        &request(),
    )?
    else {
        return Err("candidate fixture live publication missing".into());
    };
    let cut = live.view.source.input_context_digest()?;
    let policy = [42; 32];
    // The fixture's S01 authority enumerates one file independently of Q.
    let manifest = SourceObservationManifestV1::seal_v1(
        SourceObservationBindingV1 {
            repository: repository.as_str().to_owned(),
            revision: revision.as_str().to_owned(),
            source_cut: cut.0,
            git_head: None,
            git_index: None,
            policy,
            applied_ignore: [41; 32],
        },
        vec![SourceObservationIncludedV1 {
            path: "legacy-negative.rs".into(),
            language: "rust".into(),
            byte_len: u64::try_from(RECOVERED_SOURCE_BYTES.len())?,
            sha256: Sha256::digest(RECOVERED_SOURCE_BYTES).into(),
        }],
        vec![],
    )?;
    let operation = ImmutableOperation {
        key: candidate.captured.operation,
        request: native_update_request_object_ref_with_work_v1(&candidate.captured, &mut || {
            Ok::<(), std::convert::Infallible>(())
        })
        .map_err(|_| "could not encode fixture request reference")?
        .ok_or("fixture request reference missing")?,
        source_mode: candidate.captured.kind.source_mode(),
    };
    let _route = seal_fixture(candidate)?;
    let (selection, seal) = prepare_held_recovery_selection(candidate)?;
    // This fixture supplies the two values a real independent producer must
    // authenticate from its staged snapshot and held Q precommit reservation.
    let private_source_custody = IndependentRecoverySourceCustodyV1 {
        operation,
        attempt: AttemptRef {
            operation: operation.key,
            attempt: AttemptId([11; 16]),
            fence: 11,
        },
        prior_view: candidate.captured.expected_view,
        target_view: live.view.identity,
        staged_source_sha256: Digest([43; 32]),
        target_source_cut: cut,
    };
    let binding = IndependentNativeFullBindingV1 {
        previous,
        candidate: IndependentRecoveryPublicationV1 {
            selection_sha256: seal.selection_sha256,
            root_nonce: live.root_nonce,
            operation,
            view: live.view.identity,
            source_cut: cut,
        },
        private_source_custody,
        manifest_sha256: Digest(manifest.digest_v1()),
        manifest_policy: Digest(policy),
        repo_id: repository.clone(),
        revision_id: revision.clone(),
        target_path: ExactRepoRelativePathV1::new("legacy-negative.rs")?,
    };
    let reopened = SourceObservationManifestV1::reopen_v1(
        &manifest.encode_v1()?,
        binding.manifest_expectation_v1()?,
    )?;
    for foreign in [
        IndependentRecoveryPublicationV1 {
            source_cut: previous.source_cut,
            ..binding.candidate
        },
        IndependentRecoveryPublicationV1 {
            operation: ImmutableOperation {
                request: ObjectRef(Digest([44; 32])),
                ..operation
            },
            ..binding.candidate
        },
    ] {
        require(
            matches!(
                binding.require_candidate_v1(foreign, private_source_custody, &reopened),
                Err(IndependentNativeFullMismatchV1::Candidate)
            ),
            "the independent FULL accepted a foreign candidate cut or request",
        )?;
    }
    let other_attempt = IndependentRecoverySourceCustodyV1 {
        attempt: AttemptRef {
            fence: 12,
            ..private_source_custody.attempt
        },
        ..private_source_custody
    };
    require(
        matches!(
            binding.require_candidate_v1(binding.candidate, other_attempt, &reopened),
            Err(IndependentNativeFullMismatchV1::SourceCustody)
        ),
        "the independent FULL accepted another private attempt",
    )?;

    let original_bytes = fs::read(previous_selection)?;
    let original_version =
        NativeCutoverEvidenceBeforeSelectionV1::file_version_v1(&fs::metadata(previous_selection)?);
    let request_selection = DeploymentSelectionRequestV1 {
        selection_path_v1: previous_selection,
        expected_current_sha256_v1: previous.selection_sha256,
        candidate_path_v1: &selection,
        expected_candidate_sha256_v1: seal.selection_sha256,
        mode_v1: DeploymentRecoveryModeV1::RestoreForward,
    };
    let journal = DeploymentSelectionBeforeDocumentV1 {
        operation_id_v1: "d02-independent-full",
        bytes_v1: &original_bytes,
        raw_sha256_v1: Digest(Sha256::digest(&original_bytes).into()),
        file_version_v1: Some(original_version),
        retained_terminal_v1: None,
    };
    // The fixture exercises the real selection witness and publisher. The
    // independently injected evidence is not an installed FD6 producer.
    let begin = NativeCutoverControlBeginV1 {
        format_version: 1,
        operation_id: journal.operation_id_v1.to_owned(),
        mode: NativeCutoverRecoveryModeV1::RestoreForward,
        current_selection_sha256: previous.selection_sha256,
        candidate_selection_sha256: seal.selection_sha256,
        deadline_ns: 1,
        evidence_length: 1,
        evidence_sha256: Digest([9; 32]),
        nonce: Digest([10; 32]),
    };
    let wrong_prior = IndependentRecoverySourceCustodyV1 {
        prior_view: ViewRef {
            digest: Digest([46; 32]),
            ..private_source_custody.prior_view
        },
        ..private_source_custody
    };
    let wrong_old = IndependentRecoveryPublicationV1 {
        operation: ImmutableOperation {
            request: ObjectRef(Digest([47; 32])),
            ..previous.operation
        },
        ..previous
    };
    let candidate_bytes = fs::read(&selection)?;
    for (claim, custody, expected_error, expected_checks, before_rename) in [
        (
            IndependentNativeFullBindingV1 {
                private_source_custody: wrong_prior,
                ..binding.clone()
            },
            wrong_prior,
            IndexError::DigestConflict,
            1,
            true,
        ),
        (
            IndependentNativeFullBindingV1 {
                previous: wrong_old,
                ..binding.clone()
            },
            private_source_custody,
            IndexError::DigestConflict,
            2,
            true,
        ),
        (
            binding.clone(),
            private_source_custody,
            IndexError::Cancelled,
            3,
            true,
        ),
        (
            binding,
            private_source_custody,
            IndexError::Cancelled,
            4,
            false,
        ),
    ] {
        let mut checks = 0_u8;
        let mut history = None;
        let outcome = boot::with_admitted_control_budget(
            &candidate.config,
            request(),
            false,
            |budget, _| {
                Ok(with_locked_deployment_selection_reconciliation_v1(
                    &request_selection,
                    &journal,
                    budget,
                    |locked, budget| {
                        locked
                            .bind_recovery_witness_v1(
                                &begin,
                                candidate.config_digest,
                                candidate.binary_digest,
                            )
                            .map_err(DeploymentSelectionErrorV1::RefusedBeforeRename)?;
                        boot::restore_forward::publish_independent_full_v1(
                            locked,
                            &claim,
                            custody,
                            &reopened,
                            boot::RestoreForwardHistoryV1 {
                                retained_terminal: None,
                                selected: &mut history,
                            },
                            budget,
                            &mut |budget| {
                                checks =
                                    checks.checked_add(1).ok_or(IndexError::ResourceLimited)?;
                                // The third check is the first publisher callback,
                                // after the witness is staged and before rename.
                                if expected_error == IndexError::Cancelled
                                    && ((before_rename && checks == 3)
                                        || (!before_rename
                                            && fs::read(previous_selection)? == candidate_bytes))
                                {
                                    return Err(IndexError::Cancelled.into());
                                }
                                Ok(budget.checkpoint()?)
                            },
                        )
                    },
                ))
            },
        )?;
        require(
            checks == expected_checks,
            "recovery checked roots out of order",
        )?;
        let error = outcome.expect_err("a fault-injected recovery returned success");
        if before_rename {
            require(
                matches!(
                    error,
                    DeploymentSelectionErrorV1::RefusedBeforeRename(ref cause)
                        if cause.downcast_ref::<IndexError>() == Some(&expected_error)
                ) && history.is_none()
                    && fs::read(previous_selection)? == original_bytes
                    && NativeCutoverEvidenceBeforeSelectionV1::file_version_v1(&fs::metadata(
                        previous_selection,
                    )?) == original_version,
                "refused recovery changed the selected data or inode",
            )?;
        } else {
            require(
                matches!(error, DeploymentSelectionErrorV1::PersistenceUncertain(ref cause)
                    if cause.downcast_ref::<IndexError>() == Some(&IndexError::Cancelled))
                    && history.is_none()
                    && fs::read(previous_selection)? == candidate_bytes
                    && NativeCutoverEvidenceBeforeSelectionV1::file_version_v1(&fs::metadata(
                        previous_selection,
                    )?) != original_version,
                "post-rename cancellation must leave the new selection without a terminal",
            )?;
        }
    }
    // No terminal was retained by the caller. The published-only path must
    // reconcile the exact installed selection while the old body is still absent.
    let published_bytes = fs::read(previous_selection)?;
    let published_version =
        NativeCutoverEvidenceBeforeSelectionV1::file_version_v1(&fs::metadata(previous_selection)?);
    let settle = |journal: &DeploymentSelectionBeforeDocumentV1<'_>, config, synced: &mut u32| {
        boot::with_admitted_control_budget(&candidate.config, request(), false, |budget, _| {
            Ok(with_locked_published_recovery_v1(
                &request_selection,
                journal,
                config,
                budget,
                |locked, _, witness, budget, sync| {
                    boot::with_verified_settlement_root_v1(
                        locked,
                        &candidate.config,
                        witness,
                        budget,
                        |budget| {
                            *synced += 1;
                            sync(budget, &mut |budget| Ok(budget.checkpoint()?))
                        },
                    )
                },
            ))
        })
    };
    let require_unchanged = || {
        require(
            fs::read(previous_selection)? == published_bytes
                && NativeCutoverEvidenceBeforeSelectionV1::file_version_v1(&fs::metadata(
                    previous_selection,
                )?) == published_version,
            "published-only retry rewrote the selected bytes or inode",
        )
    };
    let foreign_operation = DeploymentSelectionBeforeDocumentV1 {
        operation_id_v1: "foreign-d02",
        ..journal
    };
    let foreign_version = DeploymentSelectionBeforeDocumentV1 {
        file_version_v1: Some(Digest([48; 32])),
        ..journal
    };
    for (journal, config) in [
        (&foreign_operation, candidate.config_digest),
        (&foreign_version, candidate.config_digest),
        (&journal, Digest([49; 32])),
    ] {
        let mut synced = 0;
        require(
            matches!(
                settle(journal, config, &mut synced)?,
                Err(DeploymentSelectionErrorV1::PersistenceUncertain(_))
            ) && synced == 0,
            "a foreign operation, original inode, or configuration reached settlement",
        )?;
        require_unchanged()?;
    }

    let body = recovered_source_body_path(candidate)?;
    let held_body = candidate.base.join("withheld-selected-source-body");
    fs::rename(&body, &held_body)?;
    let mut synced = 0;
    let unavailable = settle(&journal, candidate.config_digest, &mut synced);
    fs::rename(held_body, body)?;
    require(
        matches!(
            unavailable?,
            Err(DeploymentSelectionErrorV1::PersistenceUncertain(_))
        ) && synced == 0,
        "published-only recovery tried to settle without the selected Source object",
    )?;
    require_unchanged()?;

    for _ in 0..2 {
        let mut synced = 0;
        let settled = settle(&journal, candidate.config_digest, &mut synced)??;
        require(
            synced == 1
                && settled.publication.resolution_v1()
                    == DeploymentSelectionResolutionV1::Reconciled
                && settled.publication.before_sha256_v1() == previous.selection_sha256
                && settled.publication.after_sha256_v1() == seal.selection_sha256
                && settled.history.is_none(),
            "cold D02 settlement did not recover the exact outcome once",
        )?;
        require_unchanged()?;
    }
    Ok(())
}

fn settle_fixture_custody(
    catalog: &SqliteCatalog,
    operations: &[OperationKey],
    budget: &mut WorkBudget,
) -> Result<()> {
    for operation in operations {
        if catalog
            .release_terminal_custody(*operation, 256, budget)?
            .has_more
        {
            anyhow::bail!("fixture operation still has terminal custody");
        }
    }
    Ok(())
}

#[test]
fn reconstructed_old_source_refuses_body_shared_by_the_selected_request() -> TestResult {
    let (fixture, _) = sealed_candidate_fixture()?;
    candidate_guard(&fixture)?;
    boot::with_admitted_control_budget(&fixture.config, request(), false, |budget, _| {
        let catalog = SqliteCatalog::open(&fixture.root, Duration::from_secs(1))?;
        settle_fixture_custody(&catalog, &[operation(1), operation(2)], budget)
    })?;
    let repository = RepoId::new("candidate-resume")?;
    let revision = RevisionId::new("revision-resume")?;
    let body_path = recovered_source_body_path(&fixture)?;

    // Operation 2 writes this file, so its mutation map reaches the target
    // body independently. The same refusal must occur before any missing-read
    // diagnostic, irrespective of the physical body being present.
    for remove in [false, true] {
        if remove {
            fs::remove_file(&body_path)?;
        }
        let error = verify_reconstructed_source(&fixture, &repository, &revision)
            .expect_err("a protected request reached the recovered body");
        require(
            error.downcast_ref::<IndexError>() == Some(&IndexError::DigestConflict),
            "the independently protected body did not cause DigestConflict",
        )?;
    }
    Ok(())
}

#[test]
fn reconstructed_old_source_preserves_a_healthy_pin_and_refuses_a_shared_pin() -> TestResult {
    let mut fixture = prepare_native_fixture_in_with_profile(
        tempfile::tempdir()?,
        |_, _| Ok(()),
        FixtureTextProfile::SourceOnly("candidate-resume"),
        true,
    )?;
    let write_operation = fixture.captured.operation;
    let prior = fixture
        .client
        .read_view(ViewSelection::Exact(fixture.native_view), &request())?;
    let primary = operation(3);
    let ingress = fixture.client.begin_input(primary, &request())?;
    let empty = fixture.client.stage_mutations(ingress, [], &request())?;
    require(
        empty.root.0.is_none() && empty.count == 0,
        "the recovery fixture must select a request without owner mutations",
    )?;
    let mut source = SourceTransition {
        expected_source: prior.source,
        owners: empty,
        events: Vec::new(),
    };
    source.events.push(SourceEvent {
        producer: primary.producer,
        stream: primary.stream,
        stream_epoch: primary.stream_epoch,
        predecessor: 1,
        sequence: 2,
        payload: source.owner_digest()?,
    });
    fixture.captured = UpdateRequest {
        operation: primary,
        expected_view: prior.identity,
        kind: UpdateKind::SourceAdvance(source),
    };
    fixture.native_view = published(
        fixture
            .client
            .submit(fixture.captured.clone(), &request())?,
    )?;
    let advanced = fixture
        .client
        .read_view(ViewSelection::Exact(fixture.native_view), &request())?;
    require(
        advanced.source.owners == prior.source.owners
            && advanced.source.paths == prior.source.paths
            && advanced.source.frontiers != prior.source.frontiers
            && advanced.members.0.is_none()
            && advanced.projections.0.is_none()
            && advanced.coverage.0.is_none(),
        "the recovery fixture must advance only the Source frontier",
    )?;
    let _sealed_route = seal_fixture(&mut fixture)?;
    candidate_guard(&fixture)?;

    // Open through the independent Catalog issuer. Normal UDS shutdown
    // releases the tickets owned by the service and cannot seed this case.
    let (session, healthy) =
        boot::with_admitted_control_budget(&fixture.config, request(), false, |budget, _| {
            let catalog = SqliteCatalog::open(&fixture.root, Duration::from_secs(1))?;
            let session = catalog.open_read_session()?;
            let healthy = catalog.acquire_ticket(
                session.as_ref(),
                ViewSelection::Exact(fixture.configured),
                Duration::from_secs(300),
                budget,
            )?;
            if healthy.view.identity != fixture.configured
                || healthy.view.source.owners.0.is_some()
                || healthy.view.source.paths.0.is_some()
            {
                return Err(anyhow::anyhow!(
                    "the healthy pin must predate the file write"
                ));
            }
            settle_fixture_custody(&catalog, &[operation(1), write_operation, primary], budget)?;
            Ok((session, healthy))
        })?;

    let repository = RepoId::new("candidate-resume")?;
    let revision = RevisionId::new("revision-resume")?;
    let historical = verify_reconstructed_source(&fixture, &repository, &revision)
        .expect_err("a retained unpinned view on the damaged cut was ignored");
    require(
        historical.downcast_ref::<IndexError>() == Some(&IndexError::DigestConflict),
        "the prior retained exact view must independently protect the body",
    )?;
    let shared =
        boot::with_admitted_control_budget(&fixture.config, request(), false, |budget, _| {
            let catalog = SqliteCatalog::open(&fixture.root, Duration::from_secs(1))?;
            let floor = catalog.advance_exact_history_floor(
                primary.workspace,
                primary.epoch,
                fixture.native_view.sequence,
                budget,
            )?;
            if floor != fixture.native_view.sequence {
                return Err(anyhow::anyhow!(
                    "the test did not advance the old exact-view floor"
                ));
            }
            let retired = catalog.retire_exact_history_page_through(
                primary.workspace,
                primary.epoch,
                prior.identity.sequence.checked_sub(1),
                prior.identity.sequence,
                1,
                budget,
            )?;
            if (
                retired.after,
                retired.examined,
                retired.retired,
                retired.has_more,
            ) != (Some(prior.identity.sequence), 1, 1, false)
            {
                return Err(anyhow::anyhow!(
                    "the previous write view was not retired: {retired:?}"
                ));
            }
            let shared = catalog.acquire_ticket(
                session.as_ref(),
                ViewSelection::Exact(fixture.native_view),
                Duration::from_secs(300),
                budget,
            )?;
            Ok(shared)
        })?;

    let (selection, previous) = prepare_held_recovery_selection(&fixture)?;
    let body_path = recovered_source_body_path(&fixture)?;
    let retained_body_path = fixture.base.join("held-source-body");
    fs::rename(&body_path, &retained_body_path)?;
    require(
        candidate_guard(&fixture).is_err(),
        "strict BOOT opened the missing Source body",
    )?;
    let refusal = verify_reconstructed_source(&fixture, &repository, &revision)
        .expect_err("a separate pin on the damaged cut was ignored");
    require(
        refusal.downcast_ref::<IndexError>() == Some(&IndexError::DigestConflict),
        "the same body in the independently pinned view must cause DigestConflict",
    )?;

    {
        let catalog = SqliteCatalog::open(&fixture.root, Duration::from_secs(1))?;
        catalog.release_ticket(session.as_ref(), shared.lease)?;
        catalog.validate_ticket(session.as_ref(), healthy.lease)?;
    }
    verify_reconstructed_source(&fixture, &repository, &revision)?;
    let mut replacement = prepare_native_fixture_in_with_profile(
        tempfile::tempdir()?,
        |_, _| Ok(()),
        FixtureTextProfile::SourceOnly("candidate-resume"),
        true,
    )?;
    publish_independent_fixture_full(
        &mut replacement,
        &selection,
        previous,
        &repository,
        &revision,
    )?;
    candidate_guard(&replacement)?;
    require(
        fs::symlink_metadata(&body_path)
            .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound),
        "old BOOT recovery verification changed the damaged root",
    )?;
    fs::rename(retained_body_path, body_path)?;
    candidate_guard(&fixture)?;
    let catalog = SqliteCatalog::open(&fixture.root, Duration::from_secs(1))?;
    catalog.validate_ticket(session.as_ref(), healthy.lease)?;
    catalog.release_ticket(session.as_ref(), healthy.lease)?;
    Ok(())
}

#[test]
fn sealed_candidate_reopens_only_while_its_route_is_current() -> TestResult {
    let (mut fixture, _route_ref) = sealed_candidate_fixture()?;
    candidate_guard(&fixture)?;
    start_candidate(&mut fixture, "candidate-resume-stale")?;
    let (_later, _record) = super::capture_tests::advance_source(&fixture)?;
    fixture.running.stop()?;
    let stale = candidate_guard(&fixture).expect_err("stale protected route reopened");
    require(
        matches!(
            stale.downcast_ref::<IndexError>(),
            Some(IndexError::Conflict)
        ),
        "stale protected route did not refuse with Conflict",
    )?;
    Ok(())
}

#[test]
fn sealed_candidate_resumes_only_its_interrupted_route_ingress() -> TestResult {
    let (mut fixture, _route_ref) = sealed_candidate_fixture()?;
    start_candidate(&mut fixture, "candidate-resume-first-retry")?;
    let seal_key = route_seal_key(&fixture)?;
    let interrupted = fixture.client.begin_input(seal_key, &request())?;
    let _staged = stage_immutable(
        &fixture.client,
        interrupted,
        native_protected_view_marker_bytes_v1(fixture.native_view)?,
        Vec::new(),
    )?;
    fixture.running.stop()?;

    start_candidate(&mut fixture, "candidate-resume-second-retry")?;
    let reopened = fixture.client.begin_input(seal_key, &request())?;
    require(
        reopened.fence != interrupted.fence,
        "retry reused the interrupted fence",
    )?;
    let _pending = fixture.client.begin_input(operation(60), &request())?;
    fixture.running.stop()?;
    let pending = candidate_guard(&fixture).expect_err("unrelated pending work was accepted");
    require(
        matches!(
            pending.downcast_ref::<IndexError>(),
            Some(IndexError::Conflict)
        ),
        "pending work did not refuse with Conflict",
    )?;
    Ok(())
}

#[test]
fn missing_selected_route_object_refuses_candidate_resume() -> TestResult {
    let (fixture, route_ref) = sealed_candidate_fixture()?;
    let bytes = (route_ref.0).0;
    let name = bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let path = fixture
        .root
        .join("native-objects")
        .join("objects")
        .join(format!("{:02x}", bytes[0]))
        .join(name);
    fs::remove_file(path)?;
    require(
        candidate_guard(&fixture).is_err(),
        "missing selected route reopened",
    )?;
    Ok(())
}

#[test]
fn routeless_selected_boot_is_not_a_candidate_resume() -> TestResult {
    let mut fixture = prepare_native_fixture()?;
    fixture.running.stop()?;
    let registry = compose_boot_registry(&fixture.config)?;
    let select = NativeStateCommandV1 {
        mode: NativeCommandModeV1::Select,
        config_path: fixture.config_path.clone(),
        identity: None,
        config_digest: Some(fixture.config_digest),
        install_catalog_digest: None,
        select_operation: Some(operation(2)),
        receipt_path: Some(fixture.receipt_path.clone()),
    };
    require(
        boot::execute(&select, &fixture.config, &registry, request())?.is_none(),
        "routeless BOOT returned a service authority",
    )?;
    let routeless = candidate_guard(&fixture).expect_err("routeless BOOT reopened as candidate");
    require(
        matches!(
            routeless.downcast_ref::<IndexError>(),
            Some(IndexError::Conflict)
        ),
        "routeless BOOT did not refuse with Conflict",
    )?;
    Ok(())
}
