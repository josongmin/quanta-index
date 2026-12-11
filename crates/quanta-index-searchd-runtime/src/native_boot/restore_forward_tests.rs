//! Q component proof using actual UDS FULL publications and Catalog BOOT.
//! Deployment selection tests use temporary files and unsigned local inputs.
use super::*;
use quanta_index_searchd::cli::NativeBootIdentityV1;

#[test]
fn restore_forward_retained_terminal_binds_history_presence_and_cut() {
    use quanta_index_contract::index::{AuxiliaryGenerationKeyV1, HistorySourceCutV1};
    use quanta_index_contract::native_cutover_evidence_v1::{
        NativeCutoverControlTerminalV1 as Terminal, NativeCutoverInstalledHistoryV1,
    };
    use quanta_index_contract::{AuxEpochV1, ManifestGeneration, RepoId, RevisionId};

    let history = NativeCutoverInstalledHistoryV1 {
        operation: operation(3),
        view: ViewRef {
            workspace: workspace(),
            epoch: 1,
            sequence: 6,
            digest: Digest([10; 32]),
        },
        instance: IndexInstanceId([11; 16]),
        member: ObjectRef(Digest([12; 32])),
        source_input: ObjectRef(Digest([13; 32])),
        cut: HistorySourceCutV1 {
            generation: AuxiliaryGenerationKeyV1 {
                repo_id: RepoId::new("repo").expect("fixture repository"),
                revision_id: RevisionId::new("revision").expect("fixture revision"),
                generation: ManifestGeneration::new(1),
            },
            durable_epoch: AuxEpochV1::new(2),
            snapshot_digest: Digest([14; 32]),
            replay_start: Digest([15; 32]),
        },
    };
    let before_sha256 = Digest([2; 32]);
    let after_sha256 = Digest([3; 32]);
    let applied = Terminal::Applied {
        operation_id: "restore-forward".to_owned(),
        nonce: Digest([1; 32]),
        before_sha256,
        after_sha256,
    };
    let reconciled = Terminal::ReconciledHistory {
        operation_id: "restore-forward".to_owned(),
        nonce: Digest([4; 32]),
        before_sha256,
        after_sha256,
        history: history.clone(),
    };
    let matches = |retained_terminal, observed| {
        boot::RestoreForwardHistoryV1 {
            retained_terminal,
            selected: &mut None,
        }
        .matches_retained_v1(observed)
    };
    assert!(matches(None, Some(&history)));
    assert!(matches(Some(&applied), None));
    assert!(!matches(Some(&applied), Some(&history)));
    assert!(matches(Some(&reconciled), Some(&history)));
    assert!(!matches(Some(&reconciled), None));

    let mut changed_cut = history.clone();
    changed_cut.cut.replay_start = Digest([16; 32]);
    assert!(!matches(Some(&reconciled), Some(&changed_cut)));
}

fn target(fixture: &PreparedNativeFixture) -> NativeCutoverEvidenceTargetV1 {
    NativeCutoverEvidenceTargetV1 {
        operation: fixture.captured.operation,
        expected_view: fixture.configured,
        expected_source: fixture.prior.source,
        expected_profile: fixture.profile,
        source_mode: SourceOperationMode::Advance,
        event_predecessor: 0,
        event_sequence: 1,
        text_admission: SourceTextAdmission::Utf8 {
            policy: Digest([31; 32]),
        },
        owner_identity_policy_digest: Digest([0; 32]),
        canonical_target_digest: Digest([0; 32]),
    }
}

#[test]
#[cfg(target_os = "linux")]
fn recovery_native_root_inventory_spends_original_control_budget() -> TestResult {
    let mut fixture = prepare_native_fixture()?;
    fixture.running.stop()?;
    boot::with_admitted_control_budget(&fixture.config, request(), false, |budget, cache| {
        anyhow::ensure!(cache.is_none(), "recovery reserved a writer cache");
        let before = budget.usage();
        boot::with_recovery_boot_authority(&fixture.config, budget, |authority, budget| {
            let after = budget.usage();
            anyhow::ensure!(
                after.reads > before.reads && after.bytes.saturating_sub(before.bytes) >= 65_536,
                "Native recovery inventory did not charge a directory buffer to Original"
            );
            let snapshot = quanta_index_catalog::verify_native_boot_catalog(
                &fixture.root,
                authority.io.as_ref(),
                budget,
            )?;
            anyhow::ensure!(
                snapshot.selected.is_none(),
                "fixture unexpectedly selected BOOT"
            );
            drop(snapshot);
            boot::require_retired(&authority)?;
            Ok(())
        })
    })?;
    Ok(())
}

#[test]
fn fresh_restore_candidate_requires_exact_boot_and_root_scoped_source() -> TestResult {
    let mut old = prepare_native_fixture()?;
    let old_live = old
        .client
        .observe_root_view(ViewSelection::Exact(old.native_view), &request())?;
    old.running.stop()?;
    let mut fresh = prepare_native_fixture()?;
    let fresh_live = fresh
        .client
        .observe_root_view(ViewSelection::Exact(fresh.native_view), &request())?;
    fresh.running.stop()?;
    require(
        old_live.root_nonce != fresh_live.root_nonce,
        "fixture roots alias",
    )?;
    require(
        old_live.view.source == fresh_live.view.source
            && old_live.view.profile == fresh_live.view.profile,
        "fixture must isolate incarnation from logical Source",
    )?;
    let registry = compose_boot_registry(&fresh.config)?;
    let select = NativeStateCommandV1 {
        mode: NativeCommandModeV1::Select,
        config_path: fresh.config_path.clone(),
        identity: None,
        config_digest: Some(fresh.config_digest),
        install_catalog_digest: None,
        select_operation: Some(fresh.captured.operation),
        receipt_path: Some(fresh.receipt_path.clone()),
    };
    require(
        boot::execute(&select, &fresh.config, &registry, request())
            .map_err(|error| error.context(boot_fixture_failure_context(&fresh.root)))?
            .is_none(),
        "offline Select returned live authority",
    )?;
    let target = target(&fresh);
    boot::with_admitted_control_budget(&fresh.config, request(), false, |budget, _cache| {
        boot::with_boot_authority(&fresh.config, budget, |authority, budget| {
            let snapshot = quanta_index_catalog::verify_native_boot_catalog(
                &fresh.root,
                authority.io.as_ref(),
                budget,
            )?;
            let selected = snapshot
                .selected
                .as_ref()
                .ok_or(IndexError::SnapshotUnavailable)?;
            let identity = boot::identity(snapshot.root_nonce, selected)?;
            drop(snapshot);
            let command = NativeStateCommandV1 {
                mode: NativeCommandModeV1::Verify,
                identity: Some(identity),
                select_operation: None,
                receipt_path: None,
                ..select
            };
            let source = || boot::RecoverySourceInputs {
                target: &target,
                baseline_candidate_root_nonce: Some(fresh_live.root_nonce),
                request: &fresh.captured,
                current_target: &target,
                current_request: &fresh.captured,
                legacy_publication: None,
                joined_source: None,
                ast_work: None,
            };
            let maximum = fresh.config.resources.physical.inventory.max_entries;
            let full = boot::verify_recovery_candidate_with_source_capture_v1(
                &authority,
                &command,
                &registry,
                &source(),
                maximum,
                budget,
            )?;
            anyhow::ensure!(
                full.publication() == fresh_live.view.identity,
                "wrong verified FULL"
            );
            drop(full);
            let foreign = boot::RecoverySourceInputs {
                baseline_candidate_root_nonce: Some(old_live.root_nonce),
                ..source()
            };
            let wrong_profile = NativeCutoverEvidenceTargetV1 {
                expected_profile: ObjectRef(Digest([0xff; 32])),
                ..target
            };
            let wrong_current = boot::RecoverySourceInputs {
                baseline_candidate_root_nonce: Some(fresh_live.root_nonce),
                current_target: &wrong_profile,
                ..source()
            };
            let wrong_boot = NativeStateCommandV1 {
                identity: Some(NativeBootIdentityV1 {
                    root_nonce: old_live.root_nonce.0,
                    ..identity
                }),
                ..command.clone()
            };
            let correct = source();
            for (candidate, projection) in [
                (&command, &foreign),
                (&command, &wrong_current),
                (&wrong_boot, &correct),
            ] {
                let observed = boot::verify_recovery_candidate_with_source_capture_v1(
                    &authority, candidate, &registry, projection, maximum, budget,
                );
                anyhow::ensure!(
                    matches!(observed, Err(error) if error.downcast_ref::<IndexError>() == Some(&IndexError::DigestConflict)),
                    "candidate mismatch did not reach the typed Q identity check",
                );
                boot::require_retired(&authority)?;
            }
            Ok(())
        })
    })?;
    Ok(())
}

pub(super) fn selected_native_wire_v1(fixture: &PreparedNativeFixture) -> TestResult<Vec<u8>> {
    let receipt: serde_json::Value = serde_json::from_slice(&fs::read(&fixture.receipt_path)?)?;
    let mut bytes = serde_json::to_vec(&serde_json::json!({
        "schema_version": 2,
        "mode": "native",
        "binary": fixture.binary,
        "binary_sha256": hex(fixture.binary_digest),
        "state_root": fixture.root,
        "environment": {},
        "native_config": fixture.config_path,
        "native_config_sha256": hex(fixture.config_digest),
        "native_boot_receipt": receipt,
    }))?;
    bytes.push(b'\n');
    Ok(bytes)
}

#[test]
fn history_only_boot_uses_last_source_from_real_catalog_v7() -> TestResult {
    use boot::restore_forward::VerifiedSourceAtBootV7;
    use quanta_index_catalog::verify_native_source_root_publications_v1;

    let mut fixture = prepare_native_fixture()?;
    let (updated, record) = super::capture_tests::advance_source(&fixture)?;
    let history_operation = OperationKey {
        stream: StreamId([70; 16]),
        ..operation(4)
    };
    let published_history = publish_history_only_for_boot_v7(&fixture, updated, history_operation)?;
    let history = published_history.view;
    fixture.running.stop()?;

    let select = NativeStateCommandV1 {
        mode: NativeCommandModeV1::Select,
        config_path: fixture.config_path.clone(),
        identity: None,
        config_digest: Some(fixture.config_digest),
        install_catalog_digest: None,
        select_operation: Some(history_operation),
        receipt_path: Some(fixture.receipt_path.clone()),
    };
    let registry = compose_boot_registry(&fixture.config)?;
    require(
        boot::execute(&select, &fixture.config, &registry, request())?.is_none(),
        "History Select must leave the root offline",
    )?;
    let serve = NativeStateCommandV1 {
        mode: NativeCommandModeV1::Serve,
        identity: Some(selected_boot_identity(&fixture)?),
        select_operation: None,
        receipt_path: None,
        ..select
    };
    let authority = boot::execute(&serve, &fixture.config, &registry, request())?
        .ok_or("selected History BOOT did not reopen")?;
    let service = bind(
        &fixture.config,
        fixture.config_digest,
        compose(&fixture.config)?,
        authority,
        &request(),
        false,
        None,
    )?;
    let running = RunningFixture {
        shutdown: service.shutdown_handle(),
        thread: Some(thread::spawn(move || {
            service.run(Duration::from_millis(10))
        })),
    };
    let later_operation = operation(5);
    let (later, _, _) = super::capture_tests::advance_source_from_v1(
        &fixture,
        history,
        record,
        later_operation,
        2,
        b"actual Source after History BOOT",
    )?;
    let cut = |view| -> TestResult<_> {
        Ok(fixture
            .client
            .read_view(ViewSelection::Exact(view), &request())?
            .source)
    };
    let (initial_cut, updated_cut, later_cut) =
        (cut(fixture.native_view)?, cut(updated)?, cut(later)?);
    assert_ne!(initial_cut, updated_cut);
    assert_ne!(later_cut, updated_cut);
    assert!(updated.sequence < history.sequence && history.sequence < later.sequence);
    running.finish()?;

    let at_boot =
        boot::with_admitted_control_budget(&fixture.config, request(), false, |budget, _| {
            boot::with_boot_authority(&fixture.config, budget, |authority, budget| {
                let mut at_boot = VerifiedSourceAtBootV7::new(history);
                let mut source_rows = Vec::new();
                let observed = verify_native_source_root_publications_v1(
                    &fixture.root,
                    authority.io.as_ref(),
                    workspace(),
                    budget,
                    |_, _, _, operation, view, _| {
                        if operation.source_mode == SourceOperationMode::Advance {
                            source_rows.push((operation.key, view.identity, view.source));
                            at_boot.observe(view.identity, view.source);
                        }
                        Ok(())
                    },
                )?;
                source_rows.sort_unstable_by_key(|(operation, _, _)| *operation);
                assert_eq!(
                    source_rows,
                    [
                        (fixture.captured.operation, fixture.native_view, initial_cut),
                        (operation(3), updated, updated_cut),
                        (later_operation, later, later_cut),
                    ]
                );
                let selected = observed
                    .snapshot
                    .selected
                    .ok_or(IndexError::SnapshotUnavailable)?;
                assert_eq!(selected.operation.key, history_operation);
                assert_eq!(
                    selected.operation.source_mode,
                    SourceOperationMode::Unchanged
                );
                assert_eq!(selected.publication.identity, history);
                assert_eq!(selected.publication.source, updated_cut);
                assert_eq!(observed.current_head.identity, later);
                at_boot.require(selected.publication.source)?;
                boot::require_retired(&authority)?;
                Ok(at_boot)
            })
        })?;
    assert_history_boot_selection_v7(
        &fixture,
        &at_boot,
        [initial_cut, later_cut],
        (later_operation, later, later_cut),
        &published_history,
        updated_cut,
    )?;
    Ok(())
}

fn assert_history_boot_selection_v7(
    fixture: &PreparedNativeFixture,
    at_boot: &boot::restore_forward::VerifiedSourceAtBootV7,
    incorrect: [quanta_index_contract::index::SourceCut; 2],
    (source_operation, source_view, source_cut): (
        OperationKey,
        ViewRef,
        quanta_index_contract::index::SourceCut,
    ),
    published_history: &PublishedHistoryFixtureV7,
    boot_source_cut: quanta_index_contract::index::SourceCut,
) -> TestResult {
    use crate::deployment_selection::{
        DeploymentSelectionBeforeDocumentV1, DeploymentSelectionResolutionV1,
        PublishedRecoveryDispositionV1, SourceOnlyRecoveryIdentityV2,
        with_locked_deployment_selection_reconciliation_v1, with_locked_published_recovery_v1,
    };
    use quanta_index_contract::native_cutover_evidence_v1::{
        NativeCutoverControlBeginV1, NativeCutoverEvidenceBeforeSelectionV1,
        NativeCutoverRecoveryModeV1,
    };
    use quanta_index_core::publication_capacity::InodeKey;

    fs::create_dir(&fixture.legacy)?;
    fs::set_permissions(&fixture.legacy, fs::Permissions::from_mode(0o700))?;
    let selection = fixture.base.join("history-boot-selection.json");
    let candidate = fixture.base.join("history-boot-candidate.json");
    let mut previous = serde_json::to_vec(&serde_json::json!({
        "schema_version": 2, "mode": "legacy", "binary": fixture.binary,
        "binary_sha256": hex(fixture.binary_digest), "state_root": fixture.legacy,
        "environment": {},
    }))?;
    previous.push(b'\n');
    let proposed = selected_native_wire_v1(fixture)?;
    for (path, bytes) in [(&selection, &previous), (&candidate, &proposed)] {
        fs::write(path, bytes)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    let before = fs::metadata(&selection)?;
    let selection_request = DeploymentSelectionRequestV1 {
        selection_path_v1: &selection,
        expected_current_sha256_v1: Digest(Sha256::digest(&previous).into()),
        candidate_path_v1: &candidate,
        expected_candidate_sha256_v1: Digest(Sha256::digest(&proposed).into()),
        mode_v1: DeploymentRecoveryModeV1::RestoreForward,
    };
    for cut in incorrect {
        let mut reached_publication = false;
        let outcome =
            boot::with_admitted_control_budget(&fixture.config, request(), false, |budget, _| {
                Ok(with_locked_deployment_selection_v1(
                    &selection_request,
                    budget,
                    |locked, budget| {
                        at_boot.require(cut).map_err(|cause| {
                            DeploymentSelectionErrorV1::RefusedBeforeRename(cause.into())
                        })?;
                        reached_publication = true;
                        locked
                            .publish_with_custody_v1(budget, &mut |budget| Ok(budget.checkpoint()?))
                    },
                ))
            })?;
        assert!(
            matches!(outcome, Err(DeploymentSelectionErrorV1::RefusedBeforeRename(cause))
            if cause.downcast_ref::<IndexError>() == Some(&IndexError::DigestConflict))
        );
        assert!(!reached_publication);
        let after = fs::metadata(&selection)?;
        assert_eq!((after.dev(), after.ino()), (before.dev(), before.ino()));
        assert_eq!(fs::read(&selection)?, previous);
    }
    // Each case writes its own witness and selection inode. The published-only
    // reader gets the exact persisted bytes through the production lock.
    for (case, different_cut, provide_history) in [
        ("history-boot-wrong-source-cut", Some(boot_source_cut), true),
        ("history-boot-missing-history", None, false),
        ("history-boot-exact-witness", None, true),
    ] {
        let selection = fixture.base.join(format!("{case}.json"));
        fs::write(&selection, &previous)?;
        fs::set_permissions(&selection, fs::Permissions::from_mode(0o600))?;
        let selection_request = DeploymentSelectionRequestV1 {
            selection_path_v1: &selection,
            ..selection_request
        };
        let witness_cut = different_cut.unwrap_or(source_cut);
        let before = fs::metadata(&selection)?;
        let before_selection = DeploymentSelectionBeforeDocumentV1 {
            operation_id_v1: case,
            bytes_v1: &previous,
            raw_sha256_v1: selection_request.expected_current_sha256_v1,
            file_version_v1: Some(NativeCutoverEvidenceBeforeSelectionV1::file_version_v1(
                &before,
            )),
            retained_terminal_v1: None,
        };
        let begin = NativeCutoverControlBeginV1 {
            format_version: 1,
            operation_id: before_selection.operation_id_v1.to_owned(),
            mode: NativeCutoverRecoveryModeV1::RestoreForward,
            current_selection_sha256: selection_request.expected_current_sha256_v1,
            candidate_selection_sha256: selection_request.expected_candidate_sha256_v1,
            deadline_ns: 1,
            evidence_length: 1,
            evidence_sha256: Digest([9; 32]),
            nonce: Digest([10; 32]),
        };
        let metadata = fs::metadata(&fixture.root)?;
        let root = InodeKey {
            device: metadata.dev(),
            inode: metadata.ino(),
        };
        // Stage the retained witness from the local BOOT and Source rows under a
        // test Control request.
        let (applied, expected_history) =
            boot::with_admitted_control_budget(&fixture.config, request(), false, |budget, _| {
                let mut expected_history = None;
                let applied = with_locked_deployment_selection_reconciliation_v1(
                    &selection_request,
                    &before_selection,
                    budget,
                    |locked, budget| {
                        let stage = (|| -> anyhow::Result<_> {
                            let selected = locked.candidate_v1();
                            let command = selected
                                .native_command_v1()
                                .ok_or(IndexError::SnapshotUnavailable)?;
                            let identity =
                                command.identity.ok_or(IndexError::SnapshotUnavailable)?;
                            let held = boot::restore_forward::HeldPreviousNativeV1::acquire_v1(
                                selected, budget,
                            )?;
                            let published =
                                quanta_index_catalog::verify_native_published_operation(
                                    &fixture.root,
                                    held.catalog_io_v1(),
                                    source_operation,
                                    budget,
                                )?;
                            assert_eq!(published.publication(), source_view);
                            assert_eq!(published.publication_metadata().source, source_cut);
                            let history = held
                                .measure_boot_installed_history_v7(budget)?
                                .ok_or(IndexError::SnapshotUnavailable)?;
                            assert_eq!(history.value.view, published_history.view);
                            assert_eq!(history.value.instance, published_history.instance);
                            assert_eq!(history.value.source_input, published_history.input);
                            assert_eq!(history.value.cut, published_history.cut);
                            let installed = SourceOnlyRecoveryIdentityV2 {
                                boot_root_nonce: Digest(identity.root_nonce),
                                boot_operation: identity.manifest_operation,
                                install_catalog_digest: command
                                    .install_catalog_digest
                                    .ok_or(IndexError::SnapshotUnavailable)?,
                                source_operation,
                                source_request: published.operation().request,
                                source_view,
                                source_cut: witness_cut,
                            };
                            Ok((held, installed, history))
                        })();
                        let (held, installed, history) =
                            stage.map_err(DeploymentSelectionErrorV1::RefusedBeforeRename)?;
                        locked
                            .bind_recovery_witness_v1(
                                &begin,
                                fixture.config_digest,
                                fixture.binary_digest,
                            )
                            .and_then(|()| {
                                locked.prepare_source_only_recovery_witness_v2(
                                    root,
                                    installed,
                                    provide_history.then_some(&history.value),
                                    budget,
                                )
                            })
                            .map_err(DeploymentSelectionErrorV1::RefusedBeforeRename)?;
                        expected_history = Some(history.value);
                        locked.publish_with_custody_v1(budget, &mut |budget| {
                            held.require_current_and_retired_v1(budget)
                        })
                    },
                )?;
                Ok((
                    applied,
                    expected_history.ok_or(IndexError::SnapshotUnavailable)?,
                ))
            })?;
        assert_eq!(
            applied.resolution_v1(),
            DeploymentSelectionResolutionV1::Published
        );
        let installed_inode = fs::metadata(&selection)?;
        assert_ne!(installed_inode.ino(), before.ino());

        let mut sync_entered = false;
        let result =
            boot::with_admitted_control_budget(&fixture.config, request(), false, |budget, _| {
                Ok(with_locked_published_recovery_v1(
                    &selection_request,
                    &before_selection,
                    fixture.config_digest,
                    budget,
                    |locked, _, witness, budget, sync| {
                        assert!(matches!(
                            &witness.disposition,
                            PublishedRecoveryDispositionV1::SourceOnlyV2(installed)
                                if installed.source_cut == witness_cut
                        ));
                        assert_eq!(witness.history.is_some(), provide_history);
                        boot::with_verified_settlement_root_v1(
                            locked,
                            &fixture.config,
                            witness,
                            budget,
                            |budget| {
                                sync_entered = true;
                                sync(budget, &mut |budget| Ok(budget.checkpoint()?))
                            },
                        )
                    },
                ))
            })?;
        if different_cut.is_none() && provide_history {
            let settled = result?;
            assert_eq!(
                settled.publication.resolution_v1(),
                DeploymentSelectionResolutionV1::Reconciled
            );
            assert_eq!(settled.history.as_ref(), Some(&expected_history));
            assert!(sync_entered);
        } else {
            assert!(
                matches!(result, Err(DeploymentSelectionErrorV1::PersistenceUncertain(cause))
                if cause.downcast_ref::<IndexError>() == Some(&IndexError::DigestConflict))
            );
            assert!(!sync_entered);
        }
        let after = fs::metadata(&selection)?;
        assert_eq!(
            (after.dev(), after.ino()),
            (installed_inode.dev(), installed_inode.ino())
        );
        assert_eq!(fs::read(&selection)?, proposed);
    }
    Ok(())
}

struct PublishedHistoryFixtureV7 {
    view: ViewRef,
    instance: IndexInstanceId,
    input: ObjectRef,
    cut: quanta_index_contract::index::HistorySourceCutV1,
}

fn publish_history_only_for_boot_v7(
    fixture: &PreparedNativeFixture,
    expected_view: ViewRef,
    operation: OperationKey,
) -> TestResult<PublishedHistoryFixtureV7> {
    use quanta_index_contract::index::{
        AuxiliaryGenerationKeyV1, HistoryReplayFenceV1, HistoryReplayPublicationV1,
        HistorySourceInputV1, HistoryTransition,
    };
    use quanta_index_contract::lex::{CommitRecord, CommitSha};
    use quanta_index_contract::{
        BatchPublishReceipt, HistoryIngestBatch, ManifestGeneration, RepoId, RevisionId,
    };
    use quanta_index_ipc::{history_replay_advance_with_progress_v1, stamp_batch_digest_v1};
    use quanta_index_search_plane::{
        HistorySourceReplayV1,
        native_history::{
            NATIVE_HISTORY_FORMAT_V1, NATIVE_HISTORY_KIND_V1, NATIVE_HISTORY_SCHEMA_V1,
            native_history_policy_v1,
        },
    };

    let mut batch = HistoryIngestBatch {
        repo_id: RepoId::new("boot-history-repo")?,
        revision_id: RevisionId::new("boot-history-revision")?,
        generation: ManifestGeneration::new(1),
        manifest_digest: None,
        batch_digest: String::new(),
        commits: vec![CommitRecord {
            wire_version: 1,
            sha: CommitSha::from_bytes([22; 20]),
            parents: Vec::new(),
            author_time_ms: 1,
            committer_time_ms: 2,
            applied_at_ms: 3,
            author: "author".into(),
            author_name: None,
            author_email: None,
            committer: "committer".into(),
            committer_name: None,
            committer_email: None,
            message: "History-only BOOT".into(),
            is_merge: false,
            tags: Vec::new(),
        }],
        refs: Vec::new(),
        tags: Vec::new(),
        diff_hunks: Vec::new(),
    };
    stamp_batch_digest_v1(&mut batch)?;
    let mut ack =
        BatchPublishReceipt::empty_for(batch.generation, None, batch.batch_digest.clone());
    ack.durable_sequence = 1;
    ack.accept_replace_scope();
    let before = Digest([23; 32]);
    let after = history_replay_advance_with_progress_v1(before, 1, &batch, &ack, &mut |_| {
        Ok::<_, std::convert::Infallible>(())
    })?;
    let fence = HistoryReplayFenceV1 {
        generation: AuxiliaryGenerationKeyV1 {
            repo_id: batch.repo_id.clone(),
            revision_id: batch.revision_id.clone(),
            generation: batch.generation,
        },
        manifest_digest: None,
        publication_count: 1,
        first_replay: before,
        final_replay: after,
        final_durable_sequence: 1,
    };
    let next =
        boot::with_admitted_control_budget(&fixture.config, request(), false, |budget, _| {
            Ok(HistorySourceReplayV1::new(fence.clone())?
                .apply(1, before, after, &batch, &ack, budget)?
                .finish(budget)?
                .cut()
                .clone())
        })?;
    let payload = HistorySourceInputV1 {
        wire_version: 1,
        fence,
        publications: vec![HistoryReplayPublicationV1 {
            ordinal: 1,
            before,
            after,
            batch,
            ack,
        }],
    };
    let instance = IndexInstanceId([81; 16]);
    let ingress = fixture.client.begin_input(operation, &request())?;
    let profile = fixture.client.stage_profile(
        ingress,
        IndexProfile {
            instances: vec![
                literal_spec(),
                text_spec(),
                InstanceSpec {
                    instance,
                    kind: NATIVE_HISTORY_KIND_V1,
                    group: PublicationGroupId([82; 16]),
                    activation: GroupActivation::CoreRequired,
                    input_domain: InputDomain::History,
                    schema: NATIVE_HISTORY_SCHEMA_V1,
                    policy: native_history_policy_v1(),
                    format: NATIVE_HISTORY_FORMAT_V1,
                },
            ],
        },
        &request(),
    )?;
    let input = fixture.client.stage_projection_output(
        ingress,
        &serde_json::to_vec(&payload)?,
        &request(),
    )?;
    let view = published(fixture.client.submit(
        UpdateRequest {
            operation,
            expected_view,
            kind: UpdateKind::HistoryAdvance(HistoryTransition {
                instance,
                expected: None,
                next: next.clone(),
                input,
                profile,
            }),
        },
        &request(),
    )?)?;
    Ok(PublishedHistoryFixtureV7 {
        view,
        instance,
        input,
        cut: next,
    })
}

#[cfg(target_os = "linux")]
fn select_native_fixture_v1(fixture: &PreparedNativeFixture) -> TestResult {
    select_native_fixture_with_registry_v1(fixture, compose_boot_registry(&fixture.config)?)
}

#[cfg(target_os = "linux")]
fn select_native_fixture_with_registry_v1(
    fixture: &PreparedNativeFixture,
    registry: AdapterRegistry,
) -> TestResult {
    let command = NativeStateCommandV1 {
        mode: NativeCommandModeV1::Select,
        config_path: fixture.config_path.clone(),
        identity: None,
        config_digest: Some(fixture.config_digest),
        install_catalog_digest: None,
        select_operation: Some(fixture.captured.operation),
        receipt_path: Some(fixture.receipt_path.clone()),
    };
    require(
        boot::execute(&command, &fixture.config, &registry, request())?.is_none(),
        "offline Select unexpectedly returned a live authority",
    )
}

#[cfg(target_os = "linux")]
fn probe_previous_native_v1(
    current_base: &Path,
    candidate_config: &ValidatedConfig,
    candidate_wire: &[u8],
    current_wire: &[u8],
    check: impl FnOnce(
        &crate::deployment_selection::DeploymentSelectionDocumentV1,
        &mut quanta_index_core::index::WorkBudget,
    ) -> TestResult,
) -> TestResult {
    let selection = current_base.join("previous-native-selection.json");
    let next = current_base.join("fresh-native-candidate.json");
    for (path, wire) in [(&selection, current_wire), (&next, candidate_wire)] {
        fs::write(path, wire)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    let before = fs::metadata(&selection)?;
    let request_v1 = DeploymentSelectionRequestV1 {
        selection_path_v1: &selection,
        expected_current_sha256_v1: Digest(Sha256::digest(current_wire).into()),
        candidate_path_v1: &next,
        expected_candidate_sha256_v1: Digest(Sha256::digest(candidate_wire).into()),
        mode_v1: DeploymentRecoveryModeV1::RestoreForward,
    };
    let mut observed = None;
    let attempt =
        boot::with_admitted_control_budget(candidate_config, request(), false, |budget, _| {
            Ok(with_locked_deployment_selection_v1(
                &request_v1,
                budget,
                |locked, budget| {
                    observed = Some(check(locked.current_v1(), budget));
                    Err(DeploymentSelectionErrorV1::RefusedBeforeRename(anyhow!(
                        "observation-only previous Native fixture"
                    )))
                },
            ))
        })?;
    require(
        matches!(
            attempt,
            Err(DeploymentSelectionErrorV1::RefusedBeforeRename(_))
        ),
        "observation-only fixture reached publication",
    )?;
    observed.ok_or("previous Native observation was not entered")??;
    let after = fs::metadata(&selection)?;
    require(
        fs::read(&selection)? == current_wire
            && (before.dev(), before.ino()) == (after.dev(), after.ino()),
        "previous Native observation changed selected bytes or inode",
    )
}

#[test]
#[cfg(target_os = "linux")]
fn previous_native_missing_source_body_refuses_before_selection_change() -> TestResult {
    use crate::native_object_read_io::NativeObjectReadIo;
    use quanta_index_core::index::{MemoryLifetime, ObjectReadIoPort, SourceRecordOwner};
    use quanta_index_storage::FileObjectReader;

    let mut old = prepare_native_fixture()?;
    let mut fresh = prepare_native_fixture()?;
    old.running.stop()?;
    fresh.running.stop()?;
    select_native_fixture_v1(&old)?;
    select_native_fixture_v1(&fresh)?;
    let old_wire = selected_native_wire_v1(&old)?;
    let fresh_wire = selected_native_wire_v1(&fresh)?;

    let store_root = old.root.join("native-objects");
    let body = boot::with_admitted_control_budget(&old.config, request(), false, |budget, _| {
        boot::with_recovery_boot_authority(&old.config, budget, |authority, budget| {
            let objects = authority
                .lease
                .state_root_identity_v1()
                .join("native-objects");
            let io = Arc::new(NativeObjectReadIo::new(Arc::clone(&authority.physical)));
            let lock = io.open(&objects.join(".object-namespace.lease"), budget)?;
            let reader = FileObjectReader::open_existing(&objects, lock, io, budget)?;
            let stored = reader.get(old.record, budget)?;
            let record =
                SourceRecordOwner::decode_json(&stored.payload, budget, MemoryLifetime::Temporary)?;
            anyhow::ensure!(
                stored.registration.children.as_slice() == [record.bytes],
                "published Source record does not own its body leaf"
            );
            anyhow::ensure!(
                reader.get(record.bytes, budget)?.payload == b"actual Q source needle",
                "published Source body differs from the UDS fixture"
            );
            Ok(record.bytes)
        })
    })?;
    let body_path = native_object_files::object_file(&store_root, body)?;
    let held_body_path = old.base.join("held-source-body");
    let selection = old.base.join("previous-native-selection.json");
    probe_previous_native_v1(
        &old.base,
        &fresh.config,
        &fresh_wire,
        &old_wire,
        |selected, budget| {
            let selected_before = fs::metadata(&selection)?;
            let healthy = boot::restore_forward::HeldPreviousNativeV1::acquire_retained_source_v1(
                selected, None, budget,
            )?;
            let nonce = healthy.observed_v1().snapshot.root_nonce;
            healthy.require_current_and_retired_v1(budget)?;
            drop(healthy);

            fs::rename(&body_path, &held_body_path)?;
            require(
                native_object_files::absent_nofollow(&body_path)?,
                "renamed Source body is still present at its original path",
            )?;
            let refused = boot::restore_forward::HeldPreviousNativeV1::acquire_retained_source_v1(
                selected, None, budget,
            )
            .err()
            .ok_or("missing Source body passed previous Native BOOT")?;
            let missing_body = matches!(
                refused.downcast_ref::<IndexError>(),
                Some(IndexError::CorruptObject(message)) if message == "referenced object is absent"
            );
            let selected_during = fs::metadata(&selection)?;
            let unchanged_during = fs::read(&selection)? == old_wire
                && (selected_before.dev(), selected_before.ino())
                    == (selected_during.dev(), selected_during.ino());
            fs::rename(&held_body_path, &body_path)?;
            require(
                missing_body,
                &format!("missing Source body refused with wrong cause: {refused:#}"),
            )?;
            require(
                unchanged_during,
                "missing Source body changed selected bytes or inode",
            )?;

            let restored = boot::restore_forward::HeldPreviousNativeV1::acquire_retained_source_v1(
                selected, None, budget,
            )?;
            require(
                restored.observed_v1().snapshot.root_nonce == nonce,
                "restored previous Native BOOT changed root incarnation",
            )?;
            restored.require_current_and_retired_v1(budget)?;
            Ok(())
        },
    )
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires an enforced Linux XFS project and its privileged verifier socket"]
fn stock_held_previous_native_reads_selected_boot_and_refuses_stale_identity_v1() -> TestResult {
    let project = PathBuf::from(
        std::env::var_os("QIDX_NATIVE_XFS_TEST_PARENT").ok_or("XFS project parent absent")?,
    )
    .canonicalize()?;
    if let Some(phase) = std::env::var_os(STOCK_REEXEC_PHASE) {
        let parent = PathBuf::from(
            std::env::var_os(STOCK_REEXEC_PARENT).ok_or("stock phase parent absent")?,
        )
        .canonicalize()?;
        require(
            parent.starts_with(&project),
            "stock phase parent escaped the XFS project",
        )?;
        return stock_previous_native_phase(&parent, phase.to_str().ok_or("phase is not UTF-8")?);
    }
    let parent = tempfile::Builder::new()
        .prefix("qrf-stock-previous-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(&project)?;
    for phase in [
        "prepare-old",
        "prepare-fresh",
        "probe-before",
        "pending-old",
        "probe-after",
    ] {
        stock_previous_native_child(parent.path(), phase)?;
    }
    Ok(())
}

#[cfg(target_os = "linux")]
const STOCK_REEXEC_PHASE: &str = "QIDX_STOCK_PREVIOUS_REEXEC_PHASE";
#[cfg(target_os = "linux")]
const STOCK_REEXEC_PARENT: &str = "QIDX_STOCK_PREVIOUS_REEXEC_PARENT";
#[cfg(target_os = "linux")]
const STOCK_PREVIOUS_EXACT: &str = "native_product::boot::legacy_candidate_tests::restore_forward_tests::stock_held_previous_native_reads_selected_boot_and_refuses_stale_identity_v1";

#[cfg(target_os = "linux")]
fn stock_previous_native_child(parent: &Path, phase: &str) -> TestResult {
    let label = if phase == "prepare-fresh" {
        "fresh"
    } else {
        "old"
    };
    let sqlite_temp = parent
        .join(label)
        .join("native")
        .join(quanta_index_searchd::app::state_root_quota::STOCK_SQLITE_TEMP_DIR_NAME);
    let output = std::process::Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            STOCK_PREVIOUS_EXACT,
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(STOCK_REEXEC_PHASE, phase)
        .env(STOCK_REEXEC_PARENT, parent)
        .env("SQLITE_TMPDIR", sqlite_temp)
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success()
        || !stdout.contains("running 1 test")
        || !stdout.contains("test result: ok. 1 passed; 0 failed;")
    {
        return Err(format!(
            "stock previous Native phase={phase} failed: status={}; stdout={stdout}; stderr={}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn stock_previous_native_prepare(parent: &Path, label: &str) -> TestResult {
    let verifier_socket = PathBuf::from(
        std::env::var_os("QIDX_NATIVE_XFS_VERIFIER_SOCKET").ok_or("XFS verifier socket absent")?,
    );
    let quota = serde_json::json!({
        "verifier_socket": verifier_socket,
        "project_id": std::env::var("QIDX_NATIVE_XFS_PROJECT_ID")?.parse::<u32>()?,
        "hard_bytes": std::env::var("QIDX_NATIVE_XFS_HARD_BYTES")?.parse::<u64>()?,
        "hard_inodes": std::env::var("QIDX_NATIVE_XFS_HARD_INODES")?.parse::<u64>()?,
    });
    let temp = tempfile::Builder::new()
        .prefix(label)
        .rand_bytes(0)
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(parent)?;
    let mut fixture = prepare_native_fixture_in(temp, |root, configuration| {
        fs::create_dir(root)?;
        fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
        // Stock admission opens the installer-provisioned lock.
        drop(StateRootLease::acquire(root)?);
        let sqlite_temp =
            root.join(quanta_index_searchd::app::state_root_quota::STOCK_SQLITE_TEMP_DIR_NAME);
        fs::create_dir(&sqlite_temp)?;
        fs::set_permissions(&sqlite_temp, fs::Permissions::from_mode(0o700))?;
        require(
            std::env::var_os("SQLITE_TMPDIR").as_deref() == Some(sqlite_temp.as_os_str()),
            "child SQLITE_TMPDIR differs from its stock quota root",
        )?;
        configuration["resources"]["scratch_reserved_bytes"] = serde_json::json!(1_u64 << 30);
        configuration["state_root_quota"] = quota;
        configuration["stock_sqlite_max_process_fds"] = serde_json::json!(4096);
        Ok(())
    })?;
    require(
        fixture.config.uses_stock_sqlite(),
        "fixture did not select stock SQLite",
    )?;
    let live = fixture
        .client
        .observe_root_view(ViewSelection::Exact(fixture.native_view), &request())?;
    fixture.running.stop()?;
    select_native_fixture_v1(&fixture)?;
    fs::write(
        fixture.base.join("selected-wire.json"),
        selected_native_wire_v1(&fixture)?,
    )?;
    fs::write(
        fixture.base.join("live-view.json"),
        serde_json::to_vec(&serde_json::json!({
            "root_nonce": hex(live.root_nonce),
            "view": stock_previous_view_wire(&live.view),
        }))?,
    )?;
    // The outer exact test owns this private project subtree and removes it
    // after all child phases. Preserve the selected roots across reexec.
    let _persisted = fixture._temp.keep();
    Ok(())
}

#[cfg(target_os = "linux")]
fn stock_previous_view_wire(view: &quanta_index_contract::index::CatalogView) -> serde_json::Value {
    serde_json::json!({
        "identity": view.identity,
        "profile": view.profile,
        "source": view.source,
        "projections": view.projections,
        "members": view.members,
        "coverage": view.coverage,
    })
}

#[cfg(target_os = "linux")]
fn stock_previous_native_phase(parent: &Path, phase: &str) -> TestResult {
    match phase {
        "prepare-old" => stock_previous_native_prepare(parent, "old"),
        "prepare-fresh" => stock_previous_native_prepare(parent, "fresh"),
        "probe-before" => stock_previous_native_probe(parent, false),
        "probe-after" => stock_previous_native_probe(parent, true),
        "pending-old" => {
            let old = parent.join("old");
            let config_path = old.join("native.json");
            let config_bytes = fs::read(&config_path)?;
            let config_digest = Digest(Sha256::digest(&config_bytes).into());
            let config = read_config_checked(&config_path, Some(config_digest))?;
            let authority = prepare_unselected_authority(&config, &request())?;
            boot::refuse_plain_serve_on_selected_boot_v2(&authority, &config, &request())?;
            let service = bind(
                &config,
                config_digest,
                compose(&config)?,
                authority,
                &request(),
                false,
                None,
            )?;
            let shutdown = service.shutdown_handle();
            let running = thread::Builder::new()
                .name("previous-native-pending".into())
                .spawn(move || service.run(Duration::from_millis(10)))?;
            let client = NativeUdsClient::new(old.join("native.sock"));
            let _pending = client.begin_input(operation(3), &request())?;
            shutdown.trigger();
            running
                .join()
                .map_err(|_| "pending Native service panicked")??;
            Ok(())
        }
        _ => Err("unexpected stock previous Native child phase".into()),
    }
}

#[cfg(target_os = "linux")]
fn stock_previous_native_probe(parent: &Path, after_pending: bool) -> TestResult {
    let old = parent.join("old");
    let fresh = parent.join("fresh");
    let correct = fs::read(old.join("selected-wire.json"))?;
    let candidate_wire = fs::read(fresh.join("selected-wire.json"))?;
    let config_path = fresh.join("native.json");
    let config_bytes = fs::read(&config_path)?;
    let candidate_config = read_config_checked(
        &config_path,
        Some(Digest(Sha256::digest(&config_bytes).into())),
    )?;
    if after_pending {
        return probe_previous_native_v1(
            &old,
            &candidate_config,
            &candidate_wire,
            &correct,
            |selected, budget| {
                require(
                    boot::restore_forward::HeldPreviousNativeV1::acquire_v1(selected, budget)
                        .is_err(),
                    "unsettled previous Native ingress passed held-root quiescence",
                )
            },
        );
    }
    let old_live: serde_json::Value =
        serde_json::from_slice(&fs::read(old.join("live-view.json"))?)?;
    probe_previous_native_v1(
        &old,
        &candidate_config,
        &candidate_wire,
        &correct,
        |selected, budget| {
            let held = boot::restore_forward::HeldPreviousNativeV1::acquire_v1(selected, budget)?;
            let observed_nonce = hex(Digest(held.observed_v1().snapshot.root_nonce));
            let observed_view = stock_previous_view_wire(&held.observed_v1().current_head);
            require(
                old_live
                    .get("root_nonce")
                    .and_then(serde_json::Value::as_str)
                    == Some(observed_nonce.as_str())
                    && old_live.get("view") == Some(&observed_view),
                "previous Native nonce or actual Catalog head differs from live Q",
            )?;
            let mut unexpected_history = false;
            let count = held
                .visit_history_members_v1(None, budget, |_, _, _, _| {
                    unexpected_history = true;
                    Ok(())
                })
                .map_err(|cause| {
                    anyhow!("stock previous Native History visit: {cause}; {budget:?}")
                })?;
            require(
                count == 0 && !unexpected_history,
                "Source-only previous Native root exposed a History member",
            )?;
            held.require_current_and_retired_v1(budget)?;
            let old_config_path = old.join("native.json");
            let config_bytes = fs::read(&old_config_path)?;
            fs::write(&old_config_path, [config_bytes.as_slice(), b" "].concat())?;
            let stale = held.require_current_and_retired_v1(budget);
            fs::write(&old_config_path, config_bytes)?;
            require(
                stale.is_err(),
                "changed selected config passed pinned digest",
            )?;
            let old_root = old.join("native");
            let moved = old_root.with_extension("held-original");
            fs::rename(&old_root, &moved)?;
            fs::create_dir(&old_root)?;
            fs::set_permissions(&old_root, fs::Permissions::from_mode(0o700))?;
            let replaced = held.require_current_and_retired_v1(budget);
            fs::remove_dir(&old_root)?;
            fs::rename(&moved, &old_root)?;
            require(replaced.is_err(), "replaced named root passed held lease")
        },
    )?;
    let mut wrong: serde_json::Value = serde_json::from_slice(&correct)?;
    let mut nonce = wrong["native_boot_receipt"]["root_nonce_hex"]
        .as_str()
        .ok_or("selected BOOT nonce absent")?
        .as_bytes()
        .to_vec();
    nonce[0] = if nonce[0] == b'0' { b'1' } else { b'0' };
    wrong["native_boot_receipt"]["root_nonce_hex"] = serde_json::json!(String::from_utf8(nonce)?);
    let mut wrong = serde_json::to_vec(&wrong)?;
    wrong.push(b'\n');
    probe_previous_native_v1(
        &old,
        &candidate_config,
        &candidate_wire,
        &wrong,
        |selected, budget| {
            require(
                boot::restore_forward::HeldPreviousNativeV1::acquire_v1(selected, budget).is_err(),
                "foreign selected BOOT nonce authenticated actual root",
            )
        },
    )
}

#[test]
#[cfg(target_os = "linux")]
fn retained_v20_tree_boot_supports_selected_serve_but_not_a_current_candidate() -> TestResult {
    let mut old = prepare_native_fixture_with_tree(true, true)?;
    let mut fresh = prepare_native_fixture_with_tree(false, true)?;
    old.running.stop()?;
    fresh.running.stop()?;
    select_native_fixture_with_registry_v1(&old, retained_tree_v20_registry(&old.config)?)?;
    select_native_fixture_v1(&fresh)?;
    let old_wire = selected_native_wire_v1(&old)?;
    let fresh_wire = selected_native_wire_v1(&fresh)?;
    probe_previous_native_v1(
        &old.base,
        &fresh.config,
        &fresh_wire,
        &old_wire,
        |selected, budget| {
            require(
                boot::restore_forward::HeldPreviousNativeV1::acquire_v1(selected, budget).is_err(),
                "historical Tree passed strict candidate-style BOOT",
            )?;
            let held = boot::restore_forward::HeldPreviousNativeV1::acquire_retained_source_v1(
                selected, None, budget,
            )?;
            held.require_current_and_retired_v1(budget)?;
            Ok(())
        },
    )?;
    let current_registry = compose_boot_registry(&old.config)?;
    boot::with_admitted_control_budget(&old.config, request(), false, |budget, _| {
        boot::with_boot_authority(&old.config, budget, |authority, budget| {
            let snapshot = quanta_index_catalog::verify_native_boot_catalog(
                &old.root,
                authority.io.as_ref(),
                budget,
            )?;
            let selected = snapshot
                .selected
                .as_ref()
                .ok_or(IndexError::SnapshotUnavailable)?;
            for candidate in [false, true] {
                let strict = boot::authenticate(
                    &authority,
                    &snapshot,
                    selected,
                    &current_registry,
                    old.config.resources.physical.inventory.max_entries,
                    None,
                    false,
                    candidate,
                    budget,
                );
                anyhow::ensure!(strict.is_err(), "old Tree policy passed current BOOT");
            }
            let previous = old
                .config
                .text_recipe
                .retained_source_tree_policy_v20()
                .ok_or(IndexError::SnapshotUnavailable)?;
            let _live = boot::authenticate_with_legacy_history_v1(
                &authority,
                &snapshot,
                selected,
                &current_registry,
                old.config.resources.physical.inventory.max_entries,
                None,
                None,
                None,
                boot::ProtectedRouteCheckV1::Retained(None),
                true,
                Some(quanta_index_kernel::RetainedSourceTextPolicyV20 {
                    descriptor: old.config.text,
                    previous,
                    current: old.config.text_recipe.output_policy(),
                }),
                budget,
            )?;
            let wrong_history = boot::authenticate_retained_source_v20(
                &authority,
                &snapshot,
                selected,
                &current_registry,
                old.config.resources.physical.inventory.max_entries,
                quanta_index_kernel::RetainedSourceTextPolicyV20 {
                    descriptor: old.config.text,
                    previous: Digest([0; 32]),
                    current: old.config.text_recipe.output_policy(),
                },
                None,
                budget,
            );
            anyhow::ensure!(
                wrong_history.is_err(),
                "foreign Tree recipe passed retained BOOT"
            );
            Ok(())
        })
    })?;
    Ok(())
}

fn selected_boot_identity(fixture: &PreparedNativeFixture) -> anyhow::Result<NativeBootIdentityV1> {
    boot::with_admitted_control_budget(&fixture.config, request(), false, |budget, _| {
        boot::with_boot_authority(&fixture.config, budget, |authority, budget| {
            let snapshot = quanta_index_catalog::verify_native_boot_catalog(
                &fixture.root,
                authority.io.as_ref(),
                budget,
            )?;
            let selected = snapshot
                .selected
                .as_ref()
                .ok_or(IndexError::SnapshotUnavailable)?;
            boot::identity(snapshot.root_nonce, selected)
        })
    })
}

#[test]
#[cfg(target_os = "linux")]
fn retained_v20_tree_refuses_corrupt_marker_without_changing_selection() -> TestResult {
    use crate::native::NATIVE_MARKER_NAME;

    let mut old = prepare_native_fixture_with_tree(true, true)?;
    let mut fresh = prepare_native_fixture_with_tree(false, true)?;
    old.running.stop()?;
    fresh.running.stop()?;
    select_native_fixture_with_registry_v1(&old, retained_tree_v20_registry(&old.config)?)?;
    select_native_fixture_v1(&fresh)?;
    let old_wire = selected_native_wire_v1(&old)?;
    let fresh_wire = selected_native_wire_v1(&fresh)?;

    let marker = old.root.join(NATIVE_MARKER_NAME);
    let catalog =
        quanta_index_catalog::catalog_dir(&old.root).join(quanta_index_catalog::CATALOG_FILE_NAME);
    let original_marker = fs::read(&marker)?;
    let original_catalog = fs::read(&catalog)?;
    let mut corrupt_marker = original_marker.clone();
    let first = corrupt_marker
        .first_mut()
        .ok_or("empty Native state marker")?;
    *first ^= 1;
    fs::write(&marker, &corrupt_marker)?;

    probe_previous_native_v1(
        &old.base,
        &fresh.config,
        &fresh_wire,
        &old_wire,
        |selected, budget| {
            let refusal = boot::restore_forward::HeldPreviousNativeV1::acquire_retained_source_v1(
                selected, None, budget,
            )
            .err()
            .ok_or("corrupt marker passed retained Native BOOT")?;
            require(
                refusal.downcast_ref::<IndexError>() == Some(&IndexError::RebuildRequired),
                &format!("retained BOOT refused with the wrong cause: {refusal:#}"),
            )?;
            require(
                fs::read(&marker)? == corrupt_marker,
                "refusal changed the marker",
            )?;
            require(
                fs::read(&catalog)? == original_catalog,
                "refusal changed the Catalog",
            )?;

            fs::write(&marker, &original_marker)?;
            let restored = boot::restore_forward::HeldPreviousNativeV1::acquire_retained_source_v1(
                selected, None, budget,
            )?;
            require(
                restored.observed_v1().current_head.identity == old.native_view,
                "restored retained Native BOOT returned a different view",
            )?;
            restored.require_current_and_retired_v1(budget)?;
            Ok(())
        },
    )
}

#[test]
#[cfg(target_os = "linux")]
fn retained_v20_tree_selected_serve_answers_text_and_match_queries() -> TestResult {
    use quanta_index_contract::native_protocol::{
        NativeTextMatchCase, NativeTextMatchCompletion, NativeTextMatchPattern,
        NativeTextMatchQuery, NativeTextMatchesRequest,
    };
    use quanta_index_contract::{QueryConstraintSetV1, TextQueryRequest, TextQuerySyntax};

    // The historical writer produces a truthful empty v20 Tree over an
    // excluded Source. The query replies must still pass the old-policy
    // reader dispatch and bind to the selected view.
    let mut fixture = prepare_native_fixture_with_tree(true, true)?;
    fixture.running.stop()?;
    select_native_fixture_with_registry_v1(&fixture, retained_tree_v20_registry(&fixture.config)?)?;
    let command = NativeStateCommandV1 {
        mode: NativeCommandModeV1::Serve,
        config_path: fixture.config_path.clone(),
        identity: Some(selected_boot_identity(&fixture)?),
        config_digest: Some(fixture.config_digest),
        install_catalog_digest: None,
        select_operation: None,
        receipt_path: None,
    };
    let registry = compose_boot_registry(&fixture.config)?;
    let authority = boot::execute(&command, &fixture.config, &registry, request())?
        .ok_or("selected Serve did not return its authenticated authority")?;
    let service = bind(
        &fixture.config,
        fixture.config_digest,
        compose(&fixture.config)?,
        authority,
        &request(),
        false,
        None,
    )?;
    let shutdown = service.shutdown_handle();
    let running = RunningFixture {
        shutdown,
        thread: Some(
            thread::Builder::new()
                .name("retained-tree-selected-serve".into())
                .spawn(move || service.run(Duration::from_millis(10)))?,
        ),
    };
    let client = NativeUdsClient::new(fixture.config.socket_path.clone());
    let checked = (|| -> TestResult {
        let selected = client.read_view(ViewSelection::Exact(fixture.native_view), &request())?;
        require(
            selected.identity == fixture.native_view && selected.profile == fixture.profile,
            "selected Serve did not expose the authenticated v20 Tree view",
        )?;
        let instance = text_spec().instance;
        let ranked = client.search_text(
            ViewSelection::Exact(fixture.native_view),
            instance,
            TextQueryRequest {
                syntax: TextQuerySyntax::Native,
                query_text: "needle".into(),
                constraints: QueryConstraintSetV1::unconstrained(),
                generation: None,
                generation_selector: None,
                top_k: 1,
                cursor: None,
            },
            &request(),
        )?;
        require(
            ranked.view == fixture.native_view
                && ranked.instance == instance
                && ranked.matched == 0
                && ranked.hits.is_empty()
                && ranked.exhaustive,
            "retained v20 Tree ranked reply differs from the excluded Source",
        )?;
        let matches = client.search_text_matches(
            &NativeTextMatchesRequest {
                protected_scope: None,
                selection: ViewSelection::Exact(fixture.native_view),
                instance,
                query: NativeTextMatchQuery {
                    pattern: NativeTextMatchPattern::Literal("needle".into()),
                    case: NativeTextMatchCase::Sensitive,
                    constraints: QueryConstraintSetV1::unconstrained(),
                },
                after: None,
                limit: 1,
            },
            &request(),
        )?;
        require(
            matches.view == fixture.native_view
                && matches.instance == instance
                && matches.matches.is_empty()
                && matches.completion == NativeTextMatchCompletion::Exhausted
                && matches.next.is_none(),
            "retained v20 Tree match reply differs from the excluded Source",
        )
    })();
    let stopped = running.finish();
    checked?;
    stopped
}

#[test]
#[cfg(target_os = "linux")]
fn retained_current_text_without_literal_uses_real_builder_as_previous_source_only() -> TestResult {
    let missing_companion = IndexError::InvalidInput(
        "profile lacks the unique source-local companion its index requires".into(),
    );
    for layout in [
        FixtureTextLayout::Tree,
        FixtureTextLayout::SegmentedFull,
        FixtureTextLayout::SegmentedLayered,
    ] {
        let mut old = prepare_native_fixture_current_text_only(layout)?;
        let mut fresh = prepare_native_fixture_with_tree(false, false)?;
        let old_view = old
            .client
            .read_view(ViewSelection::Exact(old.native_view), &request())?;
        require(
            old_view.source.owners.0.is_some(),
            "current Text-only fixture did not publish eligible Source",
        )?;
        old.running.stop()?;
        fresh.running.stop()?;
        select_native_fixture_with_registry_v1(&old, current_text_only_registry(&old.config)?)?;
        select_native_fixture_v1(&fresh)?;
        let old_wire = selected_native_wire_v1(&old)?;
        let fresh_wire = selected_native_wire_v1(&fresh)?;
        probe_previous_native_v1(
            &old.base,
            &fresh.config,
            &fresh_wire,
            &old_wire,
            |selected, budget| {
                let refused =
                    boot::restore_forward::HeldPreviousNativeV1::acquire_v1(selected, budget)
                        .err()
                        .ok_or("strict BOOT accepted a Text-only profile")?;
                if refused.downcast_ref::<IndexError>() != Some(&missing_companion) {
                    return Err(refused
                        .context("strict BOOT refused for an unexpected reason")
                        .into());
                }
                let held = boot::restore_forward::HeldPreviousNativeV1::acquire_retained_source_v1(
                    selected, None, budget,
                )?;
                held.require_current_and_retired_v1(budget)?;
                Ok(())
            },
        )?;
        let current_registry = compose_boot_registry(&old.config)?;
        let command = NativeStateCommandV1 {
            mode: NativeCommandModeV1::Serve,
            config_path: old.config_path.clone(),
            identity: Some(selected_boot_identity(&old)?),
            config_digest: Some(old.config_digest),
            install_catalog_digest: None,
            select_operation: None,
            receipt_path: None,
        };
        let refused = boot::execute(&command, &old.config, &current_registry, request())
            .err()
            .ok_or("selected Serve accepted a Text-only profile")?;
        if refused.downcast_ref::<IndexError>() != Some(&missing_companion) {
            return Err(refused
                .context("selected Serve refused for an unexpected reason")
                .into());
        }
    }
    Ok(())
}

#[test]
#[cfg(target_os = "linux")]
fn cold_settlement_rechecks_not_applicable_on_the_original_legacy_scope() -> TestResult {
    use crate::deployment_selection::{
        DeploymentSelectionBeforeDocumentV1, LegacyPublishedRecoveryWitnessV1,
        PublishedRecoveryRootWitnessV1, with_locked_deployment_selection_reconciliation_v1,
        with_locked_published_recovery_v1,
    };
    use quanta_index_contract::{
        FileId, ManifestGeneration, RepoId, RepoMapActivateGenerationRequestV2,
        RepoMapExactnessSummary, RepoMapFileNode, RepoMapGraphCoverage, RepoMapGraphCoverageClass,
        RepoMapItemIndexAvailability, RepoMapNode, RepoMapPublishBundleRequestV2,
        RepoMapRedactionState, RepoMapSourceBundle, RepoRelativePath, RevisionId,
        native_cutover_evidence_v1::{
            NativeCutoverControlBeginV1, NativeCutoverDigest64V1,
            NativeCutoverEvidenceLegacyRepoMapV1, NativeCutoverRecoveryModeV1,
        },
    };
    use quanta_index_core::publication_capacity::InodeKey;
    use quanta_index_searchd_harness::legacy_reference::{
        LegacySearchdBinary, publish_legacy_source,
    };
    use std::{collections::BTreeMap, sync::Arc};

    for add_active_repomap_after_publication in [false, true] {
        let mut native = prepare_native_fixture()?;
        native.running.stop()?;
        select_native_fixture_v1(&native)?;

        let old_root = native.base.join("original-legacy");
        let old_binary = LegacySearchdBinary::from_environment()?;
        let old_process = old_binary.start(&old_root, 8)?;
        let old_client = old_process.connect()?;
        let repo = RepoId::new("original-repo")?;
        let revision = RevisionId::new("original-revision")?;
        let (head, source_receipt) = publish_legacy_source(
            &old_client,
            &repo,
            &revision,
            1,
            None,
            &[("src/original.rs", "fn original() {}", 1)],
            None,
        )?;
        drop(old_client);
        old_process.stop()?;
        old_binary.verify()?;

        let installed_old_binary = old_binary.installer_binary()?;
        let old_binary_path = installed_old_binary.path().to_path_buf();
        installed_old_binary.verify()?;
        let old_binary_sha256 = hex(sha_file(&old_binary_path)?);
        let environment =
            legacy_physical_fixture::legacy_physical_env().collect::<BTreeMap<_, _>>();
        let mut old_selection = serde_json::json!({
            "schema_version": 2,
            "mode": "legacy",
            "binary": old_binary_path,
            "binary_sha256": old_binary_sha256,
            "state_root": old_root,
            "environment": environment,
        });
        old_selection.sort_all_objects();
        let mut before_bytes = serde_json::to_vec(&old_selection)?;
        before_bytes.push(b'\n');
        let after_bytes = selected_native_wire_v1(&native)?;
        let selection = native.base.join("cold-selection.json");
        let candidate = native.base.join("cold-candidate.json");
        for (path, bytes) in [
            (&selection, before_bytes.as_slice()),
            (&candidate, after_bytes.as_slice()),
        ] {
            fs::write(path, bytes)?;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        }
        let before_inode = fs::metadata(&selection)?;
        let before_sha256 = Digest(Sha256::digest(&before_bytes).into());
        let after_sha256 = Digest(Sha256::digest(&after_bytes).into());
        let request_v1 = DeploymentSelectionRequestV1 {
            selection_path_v1: &selection,
            expected_current_sha256_v1: before_sha256,
            candidate_path_v1: &candidate,
            expected_candidate_sha256_v1: after_sha256,
            mode_v1: DeploymentRecoveryModeV1::RestoreForward,
        };
        let before = DeploymentSelectionBeforeDocumentV1 {
            operation_id_v1: "original-not-applicable-cold-settlement",
            bytes_v1: &before_bytes,
            raw_sha256_v1: before_sha256,
            file_version_v1: Some(
                quanta_index_contract::native_cutover_evidence_v1::NativeCutoverEvidenceBeforeSelectionV1::file_version_v1(&before_inode),
            ),
            retained_terminal_v1: None,
        };
        let begin = NativeCutoverControlBeginV1 {
            format_version: 1,
            operation_id: before.operation_id_v1.to_owned(),
            mode: NativeCutoverRecoveryModeV1::RestoreForward,
            current_selection_sha256: before_sha256,
            candidate_selection_sha256: after_sha256,
            deadline_ns: 1,
            evidence_length: 1,
            evidence_sha256: Digest([9; 32]),
            nonce: Digest([10; 32]),
        };
        let disposition = NativeCutoverEvidenceLegacyRepoMapV1::NotApplicable {
            reason_code: "no-repomap".into(),
            policy_digest: NativeCutoverDigest64V1([b'a'; 64]),
            product_scope_digest: NativeCutoverDigest64V1([b'b'; 64]),
        };
        let root_metadata = fs::metadata(&native.root)?;
        let native_root = InodeKey {
            device: root_metadata.dev(),
            inode: root_metadata.ino(),
        };
        let published =
            boot::with_admitted_control_budget(&native.config, request(), false, |budget, _| {
                Ok(with_locked_deployment_selection_reconciliation_v1(
                    &request_v1,
                    &before,
                    budget,
                    |locked, budget| {
                        let legacy = LegacyPublishedRecoveryWitnessV1 {
                            repo_id: &repo,
                            revision_id: &revision,
                            durable_sequence: source_receipt.durable_sequence,
                            activation:
                                crate::deployment_selection::legacy_recovery_activation_digest_v1(
                                    &head, budget,
                                )
                                .map_err(DeploymentSelectionErrorV1::RefusedBeforeRename)?,
                        };
                        locked
                            .bind_recovery_witness_v1(
                                &begin,
                                native.config_digest,
                                native.binary_digest,
                            )
                            .and_then(|()| {
                                locked.prepare_recovery_witness_v1(
                                    None,
                                    native_root,
                                    Some(legacy),
                                    &disposition,
                                    budget,
                                )
                            })
                            .map_err(DeploymentSelectionErrorV1::RefusedBeforeRename)?;
                        locked.publish_with_custody_v1(budget, &mut |_| Ok(()))
                    },
                ))
            })??;
        require(
            published.after_sha256_v1() == after_sha256,
            "fixture did not publish the selected Native root",
        )?;
        let selected_inode = fs::metadata(&selection)?;
        require(
            fs::read(&selection)? == after_bytes && selected_inode.ino() != before_inode.ino(),
            "fixture did not retain the actual Native selection inode",
        )?;

        if add_active_repomap_after_publication {
            let catalog = Arc::new(quanta_index_catalog::SqliteCatalog::open(
                &old_root,
                Duration::ZERO,
            )?);
            let store = quanta_index_repomap::RepoMapGenerationStore::open(
                old_root.join("repo-map"),
                catalog,
            )?
            .store;
            let bundle = RepoMapSourceBundle::new(
                repo.clone(),
                revision.clone(),
                ManifestGeneration::new(2),
                "a".repeat(64),
                "original-snapshot",
                1,
                "b".repeat(64),
                RepoMapGraphCoverage {
                    item_index_availability: RepoMapItemIndexAvailability::Available,
                    graph_coverage_class: RepoMapGraphCoverageClass::Complete,
                },
                RepoMapExactnessSummary::Exact,
                RepoMapRedactionState::Unredacted,
            )
            .with_node(RepoMapNode::File(RepoMapFileNode {
                file_id: FileId::new("file://src/original.rs"),
                repo_relative_path: RepoRelativePath::new("src/original.rs"),
                line_count: 1,
            }));
            let _publish =
                store.ingest_bundle_v2(&RepoMapPublishBundleRequestV2::new(bundle.clone())?)?;
            let _activate = store.activate_generation_v2(
                &RepoMapActivateGenerationRequestV2::for_bundle(&bundle)?,
            )?;
        }

        let mut sync_entered = false;
        let outcome =
            boot::with_admitted_control_budget(&native.config, request(), false, |budget, _| {
                Ok(with_locked_published_recovery_v1(
                    &request_v1,
                    &before,
                    native.config_digest,
                    budget,
                    |locked, _, witness: PublishedRecoveryRootWitnessV1<'_>, budget, sync| {
                        boot::with_verified_settlement_root_v1(
                            locked,
                            &native.config,
                            witness,
                            budget,
                            |budget| {
                                sync_entered = true;
                                sync(budget, &mut |_| Ok(()))
                            },
                        )
                    },
                ))
            })?;
        if add_active_repomap_after_publication {
            require(
                matches!(outcome, Err(DeploymentSelectionErrorV1::PersistenceUncertain(error))
                    if error.downcast_ref::<IndexError>() == Some(&IndexError::DigestConflict))
                    && !sync_entered,
                "cold NotApplicable settlement accepted the original scope's active RepoMap",
            )?;
        } else {
            require(
                outcome?.publication.resolution_v1()
                    == crate::deployment_selection::DeploymentSelectionResolutionV1::Reconciled
                    && sync_entered,
                "cold NotApplicable settlement did not reconcile an empty RepoMap scope",
            )?;
        }
        let after_settlement = fs::metadata(&selection)?;
        require(
            fs::read(&selection)? == after_bytes
                && (after_settlement.dev(), after_settlement.ino())
                    == (selected_inode.dev(), selected_inode.ino()),
            "cold settlement changed the selected Native bytes or inode",
        )?;
    }
    Ok(())
}
