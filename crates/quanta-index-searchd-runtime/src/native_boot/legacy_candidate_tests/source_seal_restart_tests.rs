//! Product startup admission after the loss of both Source policy markers.

use std::os::unix::{
    fs::{FileTypeExt as _, PermissionsExt as _},
    net::{UnixListener, UnixStream},
};

use super::*;
use crate::native_product::{
    precommit_admission::SqlitePreparedSourceSealCatalogV1,
    precommit_inherited::InheritedPreparedSourceAuthorityV1,
};
use quanta_index_catalog::{
    ApprovedPreparedSourceSealV1, NativePreparedSourceSealRoleV1, NativePreparedSourceSealV1,
    NativeSourceSealCommitBindingV1, PrivateProductCatalogRowsV1,
    PrivateProductObservationCandidateV1, SqliteCatalog,
};
use quanta_index_contract::{ManifestGeneration, RepoId, RevisionId};
use quanta_index_core::index::{
    AdmissionOutcome, CatalogView, MapRoot, ObjectRef, PreparedPublication, RegisteredObject,
    WorkAction, WorkActionSet, WorkBudget,
    ports::{InputStagingPort, ObjectCustodyPort, OperationJournalPort, WorkActionCursor},
};

use sha2::Digest as _;

fn digest(byte: u8) -> Digest {
    Digest([byte; 32])
}

fn budget() -> WorkBudget {
    WorkBudget::with_request(
        WorkLimits {
            reads: 100_000,
            writes: 100_000,
            bytes: 32 * 1024 * 1024,
            mutations: 100_000,
        },
        request(),
    )
}

struct NoWorkActions;

impl WorkActionCursor for NoWorkActions {
    fn next_action(&mut self, budget: &mut WorkBudget) -> Result<Option<WorkAction>, IndexError> {
        budget.checkpoint()?;
        Ok(None)
    }
}

// Produce the authenticated format stamp through the normal Catalog CAS.
// Registered bodies are fixture metadata because the oracle is startup admission.
fn publish_initial_sealed_source(
    catalog: &SqliteCatalog,
    prior: CatalogView,
) -> TestResult<ViewRef> {
    let operation = operation(1);
    let request = ObjectRef(digest(220));
    catalog.require_source_seal_startup_v1(true, &mut budget())?;

    let immutable = quanta_index_core::index::ImmutableOperation {
        key: operation,
        request,
        source_mode: SourceOperationMode::Advance,
    };
    let event = SourceEvent {
        producer: operation.producer,
        stream: operation.stream,
        stream_epoch: operation.stream_epoch,
        predecessor: 0,
        sequence: 1,
        payload: digest(221),
    };
    let ingress = catalog.open_ingress(operation)?;
    let request_object = RegisteredObject::unscoped(request, 1, Vec::new());
    catalog.reserve_inputs(ingress, std::slice::from_ref(&request_object))?;
    catalog.confirm_inputs(ingress, std::slice::from_ref(&request_object))?;
    catalog.seal_inputs(ingress, request)?;
    let attempt = match catalog.admit(immutable, ingress, &[event], &mut budget())? {
        AdmissionOutcome::New(attempt) => attempt,
        other => return Err(format!("seal fixture expected new attempt: {other:?}").into()),
    };
    let source_root = RegisteredObject::unscoped(ObjectRef(digest(222)), 1, Vec::new());
    let structural = RegisteredObject::unscoped(ObjectRef(digest(223)), 1, Vec::new());
    let structural_input = RegisteredObject::unscoped(ObjectRef(digest(230)), 1, Vec::new());
    let runtime_metadata_input = RegisteredObject::unscoped(ObjectRef(digest(231)), 1, Vec::new());
    for object in [
        &source_root,
        &structural,
        &structural_input,
        &runtime_metadata_input,
    ] {
        catalog.reserve_objects(attempt, std::slice::from_ref(object))?;
        catalog.register_objects(attempt, std::slice::from_ref(object))?;
    }
    let mut next = prior.clone();
    next.identity.sequence = prior
        .identity
        .sequence
        .checked_add(1)
        .ok_or("view sequence overflow")?;
    next.source.frontiers = MapRoot(Some(source_root.reference));
    next.identity.digest = next.identity_digest()?;
    let observation = catalog.record_private_product_observation_v1(
        PrivateProductObservationCandidateV1 {
            attempt,
            immutable_request: request,
            prepared_claim_digest: digest(224),
            structural_input: structural_input.reference,
            runtime_metadata_input: runtime_metadata_input.reference,
            structural_root: structural.reference,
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
        },
        &mut budget(),
    )?;
    let seal = ApprovedPreparedSourceSealV1 {
        binding: NativeSourceSealCommitBindingV1 {
            attempt,
            immutable_request: request,
            prepared_claim_digest: observation.prepared_claim_digest,
            prior_view: prior.identity,
            prior_source: prior.source,
            published_view: next.identity,
            published_source: next.source,
            seal: NativePreparedSourceSealV1 {
                role: NativePreparedSourceSealRoleV1::InitialFull,
                target_snapshot: 701,
                storage_root: digest(225),
                transition: digest(226),
            },
        },
        input_context_digest: next.source.input_context_digest()?,
        writer_pointer: digest(227),
        staged_snapshot: digest(228),
        structural_root: observation.structural_root,
        first_materialized_at_ms: observation.first_materialized_at_ms,
        first_publisher_sequence: observation.first_publisher_sequence,
        original_approval_artifact: "source-approval-fixture".into(),
        original_approval_digest: digest(229),
        history: None,
    };
    let status = catalog
        .commit_prepared_source_with_seal_v1(
            PreparedPublication {
                attempt,
                source_mode: immutable.source_mode,
                expected: prior.identity,
                next: next.clone(),
                work_actions: WorkActionSet::empty(),
                complete_work: None,
                source_events: vec![event],
                projection_events: Vec::new(),
                expected_source: Some(prior.source),
            },
            &seal,
            &mut NoWorkActions,
            &mut budget(),
        )?
        .require_exact_v1(catalog, seal.binding)?;
    assert_eq!(status, next.identity);
    Ok(status)
}

#[test]
fn sealed_catalog_refuses_op6_restart_after_both_policy_markers_are_lost() -> TestResult {
    let _inherited_umask = quanta_index_searchd::app::harden_umask();
    let parent = quanta_index_searchd_harness::private_tempdir()?;
    let root = parent.path().join("native");
    let socket = parent.path().join("native.sock");
    let config_path = parent.path().join("native.json");

    // Supply the same connected provider type that production imports from the launcher.
    let bind_product = |sealed: bool| -> Result<(NativeIndexService, UnixStream)> {
        let mut configuration = config(&root, &socket);
        configuration["source_precommit_required"] = true.into();
        configuration["source_precommit_seal_required"] = sealed.into();
        let bytes = serde_json::to_vec(&configuration)?;
        fs::write(&config_path, &bytes)?;
        fs::set_permissions(&config_path, fs::Permissions::from_mode(0o600))?;
        let digest = Digest(Sha256::digest(&bytes).into());
        let config = read_config_checked(&config_path, Some(digest))?;
        let request = request();
        let (transport, peer) = UnixStream::pair()?;
        let service = bind(
            &config,
            digest,
            compose(&config)?,
            prepare_unselected_authority(&config, &request)?,
            &request,
            false,
            Some(NativeSourcePrecommitInstallV1 {
                authority: Arc::new(InheritedPreparedSourceAuthorityV1::new(transport)?),
                protected_text_authority: None,
                seal_catalog: sealed.then(|| {
                    Arc::new(SqlitePreparedSourceSealCatalogV1)
                        as Arc<dyn NativePreparedSourceSealCatalogV1>
                }),
                #[cfg(target_os = "linux")]
                approval_outbox: None,
            }),
        )?;
        Ok((service, peer))
    };

    // The old provider is eligible on this exact root before it selects seals.
    let (service, _op6_peer) = bind_product(false)?;
    assert!(fs::symlink_metadata(&socket)?.file_type().is_socket());
    let running = RunningFixture {
        shutdown: service.shutdown_handle(),
        thread: Some(
            thread::Builder::new()
                .name("op6-startup-fixture".into())
                .spawn(move || service.run(Duration::from_millis(10)))?,
        ),
    };
    let client = NativeUdsClient::new(&socket);
    let NativeIndexResponse::Created(genesis) = client.request(
        NativeIndexRequest::CreateWorkspace {
            workspace: workspace(),
            epoch: 1,
        },
        &request(),
    )?
    else {
        return Err("fixture workspace was not created".into());
    };
    let prior = client.read_view(ViewSelection::Exact(genesis), &request())?;
    running.finish()?;

    // Record both markers using the same product startup path as normal.
    let (service, _op7_peer) = bind_product(true)?;
    assert!(fs::symlink_metadata(&socket)?.file_type().is_socket());
    drop(service);
    let prepared_marker = root.join(".native-source-precommit-required-v1");
    let seal_marker = root.join(".native-source-precommit-seal-required-v1");
    let published = {
        let _lease = StateRootLease::acquire_existing(&root)?;
        let catalog = SqliteCatalog::open(&root, Duration::from_secs(1))?;
        let published = publish_initial_sealed_source(&catalog, prior)?;
        fs::remove_file(&prepared_marker)?;
        fs::remove_file(&seal_marker)?;
        fs::File::open(&root)?.sync_all()?;
        published
    };

    let require_seal_refusal = || -> TestResult {
        let Err(refusal) = bind_product(false) else {
            return Err("op6 started after marker loss on a sealed Catalog".into());
        };
        assert_eq!(
            refusal.downcast_ref::<IndexError>(),
            Some(&IndexError::SnapshotUnavailable)
        );
        assert!(
            refusal.chain().any(|cause| {
                cause.to_string() == "admit the selected Native Source seal policy"
            }),
            "{refusal:#}"
        );
        Ok(())
    };

    assert!(!socket.try_exists()?);
    require_seal_refusal()?;
    assert!(!socket.try_exists()?);

    // A guard moved after listener creation would see this address in use
    // before reaching the Catalog refusal, even if it later cleaned up.
    let occupied_address = UnixListener::bind(&socket)?;
    require_seal_refusal()?;
    drop(occupied_address);
    fs::remove_file(&socket)?;
    assert!(!prepared_marker.try_exists()?);
    assert!(!seal_marker.try_exists()?);
    let _lease = StateRootLease::acquire_existing(&root)?;
    let catalog = SqliteCatalog::open(&root, Duration::from_secs(1))?;
    assert_eq!(
        catalog.native_current_view_for_startup(workspace(), &mut budget())?,
        Some(published)
    );
    Ok(())
}

#[test]
fn incompatible_seal_writer_leaves_inherited_op6_stream_available() -> TestResult {
    use std::{ffi::OsStr, os::fd::AsRawFd as _};

    use quanta_index_searchd::cli::NativeBootIdentityV1;
    use rustix::io::{FdFlags, fcntl_getfd, fcntl_setfd};

    let parent = quanta_index_searchd_harness::private_tempdir()?;
    let root = parent.path().join("native");
    let socket = parent.path().join("native.sock");
    let config_path = parent.path().join("native.json");
    let mut configuration = config(&root, &socket);
    configuration["source_precommit_required"] = true.into();
    let bytes = serde_json::to_vec(&configuration)?;
    fs::write(&config_path, &bytes)?;
    fs::set_permissions(&config_path, fs::Permissions::from_mode(0o600))?;
    let config_digest = Digest(Sha256::digest(&bytes).into());
    let config = read_config_checked(&config_path, Some(config_digest))?;
    let command = NativeStateCommandV1 {
        mode: NativeCommandModeV1::Serve,
        config_path,
        identity: Some(NativeBootIdentityV1 {
            root_nonce: [1; 32],
            manifest_operation: operation(1),
            manifest_object: ObjectRef(digest(2)),
            source_cut_digest: digest(3),
            protected_source_routes: None,
            retired_projection_policy: None,
        }),
        config_digest: Some(config_digest),
        install_catalog_digest: None,
        select_operation: None,
        receipt_path: None,
    };
    command.validate()?;

    let (mut stream, mut peer) = UnixStream::pair()?;
    fcntl_setfd(&stream, FdFlags::empty())?;
    let fd = stream.as_raw_fd().to_string();
    let Err(refusal) = admit_native_source_precommit(
        &command,
        &config,
        Some(OsStr::new(&fd)),
        None,
        None,
        Some(Arc::new(SqlitePreparedSourceSealCatalogV1)),
    ) else {
        return Err("seal writer admitted under the op6 config".into());
    };
    assert!(
        refusal
            .to_string()
            .contains("Source seal writer requires the selected seal policy")
    );
    assert!(!fcntl_getfd(&stream)?.contains(FdFlags::CLOEXEC));

    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    std::io::Write::write_all(&mut peer, b"P")?;
    let mut probe = [0];
    std::io::Read::read_exact(&mut stream, &mut probe)?;
    assert_eq!(probe, *b"P");

    let install =
        admit_native_source_precommit(&command, &config, Some(OsStr::new(&fd)), None, None, None)?
            .ok_or("original op6 configuration refused its provider")?;
    assert!(install.seal_catalog.is_none());
    assert!(fcntl_getfd(&stream)?.contains(FdFlags::CLOEXEC));
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn sealed_v2_requires_installation_grant_before_opening_outbox() -> TestResult {
    use std::{ffi::OsStr, os::fd::AsRawFd as _};

    use crate::native_product::{
        NativePreparedSourceCustodyAuthorityV2, NativePreparedSourceCustodyFileIdentityV1,
        NativePreparedSourceCustodyFilesV1, NativePreparedSourceIdentityV1,
    };
    use quanta_index_searchd::cli::NativeBootIdentityV1;

    struct RefusingInstallation {
        config_digest: Digest,
        scope: Digest,
    }

    impl NativePreparedSourceCustodyAuthorityV2 for RefusingInstallation {
        fn require_selected_installation_peer_v2(
            &self,
            selected_config_digest: Digest,
            installation_scope: Digest,
        ) -> Result<quanta_index_ipc::KernelConnectedPeerProcessLeaseV1, IndexError> {
            assert_eq!(selected_config_digest, self.config_digest);
            assert_eq!(installation_scope, self.scope);
            Err(IndexError::FenceLost)
        }

        fn expected_source_locks_v2(
            &self,
            _scope: Digest,
            _binding: &NativePreparedSourceIdentityV1,
            _budget: &mut WorkBudget,
        ) -> Result<
            NativePreparedSourceCustodyFilesV1<NativePreparedSourceCustodyFileIdentityV1>,
            IndexError,
        > {
            panic!("an unapproved installation cannot read a Source reservation")
        }

        fn expected_product_approval_reservation_sha256_v2(
            &self,
            _scope: Digest,
            _binding: &NativePreparedSourceIdentityV1,
            _budget: &mut WorkBudget,
        ) -> Result<Digest, IndexError> {
            panic!("an unapproved installation cannot read a Product approval reservation")
        }
    }

    let parent = quanta_index_searchd_harness::private_tempdir()?;
    let root = parent.path().join("native");
    let config_path = parent.path().join("native.json");
    let mut configuration = config(&root, &parent.path().join("native.sock"));
    configuration["source_precommit_required"] = true.into();
    configuration["source_precommit_seal_required"] = true.into();
    configuration["prepared_product_approval_outbox"] = serde_json::json!({
        "directory": root.join("outbox"),
        "materialization_owner_uid": rustix::process::geteuid().as_raw(),
    });
    let bytes = serde_json::to_vec(&configuration)?;
    fs::write(&config_path, &bytes)?;
    fs::set_permissions(&config_path, fs::Permissions::from_mode(0o600))?;
    let config_digest = Digest(Sha256::digest(&bytes).into());
    let command = NativeStateCommandV1 {
        mode: NativeCommandModeV1::Serve,
        config_path,
        identity: Some(NativeBootIdentityV1 {
            root_nonce: [1; 32],
            manifest_operation: operation(1),
            manifest_object: ObjectRef(digest(2)),
            source_cut_digest: digest(3),
            protected_source_routes: None,
            retired_projection_policy: None,
        }),
        config_digest: Some(config_digest),
        install_catalog_digest: None,
        select_operation: None,
        receipt_path: None,
    };
    let scope = digest(4);
    let (stream, _peer) = UnixStream::pair()?;
    let Err(refusal) = run_command_with_sealed_prepared_stream_v2(
        &command,
        stream,
        scope,
        Arc::new(RefusingInstallation {
            config_digest,
            scope,
        }),
    ) else {
        return Err("unapproved sealed stream was admitted".into());
    };
    assert_eq!(
        refusal.downcast_ref::<IndexError>(),
        Some(&IndexError::FenceLost)
    );
    let config = read_config_checked(&command.config_path, Some(config_digest))?;
    let (inherited_v1, _peer) = UnixStream::pair()?;
    let inherited_fd = inherited_v1.as_raw_fd().to_string();
    let inherited_scope = serde_json::to_string(&scope)?;
    let Err(refusal) = admit_native_source_precommit(
        &command,
        &config,
        Some(OsStr::new(&inherited_fd)),
        Some(OsStr::new(&inherited_scope)),
        None,
        None,
    ) else {
        return Err("inherited V1 stream was admitted under the seal policy".into());
    };
    assert_eq!(
        refusal.downcast_ref::<IndexError>(),
        Some(&IndexError::SnapshotUnavailable)
    );
    assert_eq!(
        refusal.to_string(),
        "sealed Native Source requires an installed Prepared V2 stream"
    );
    assert!(!root.try_exists()?);
    Ok(())
}
