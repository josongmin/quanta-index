//! Component proof for exact protected Native Source heads through UDS import,
//! candidate seal, and daemon restart. Installed source authority is separate.

use super::*;
use quanta_index_contract::index::{
    HistorySnapshotExportFrameV1, NativeProtectedNativeOriginV1, NativeProtectedNativeSnapshotV1,
    NativeProtectedSourceHeadV1, NativeProtectedSourceRoutesV1,
    native_protected_view_marker_bytes_v1,
};
use quanta_index_contract::native_protocol::{
    NativeImmutableObjectChildrenV1, NativeImmutableObjectPayloadV1,
};
use quanta_index_contract::{RepoId, RevisionId};
use rusqlite::params;

#[derive(Debug)]
struct SdkPhaseError {
    phase: String,
    source: Box<dyn std::error::Error>,
}

impl std::fmt::Display for SdkPhaseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "protected Source SDK phase {}: {}",
            self.phase, self.source
        )
    }
}

impl std::error::Error for SdkPhaseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.source.as_ref())
    }
}

fn sdk_phase<T, E>(phase: impl Into<String>, result: Result<T, E>) -> TestResult<T>
where
    E: Into<Box<dyn std::error::Error>>,
{
    result.map_err(|source| {
        Box::new(SdkPhaseError {
            phase: phase.into(),
            source: source.into(),
        }) as Box<dyn std::error::Error>
    })
}

fn sibling(slot: u8) -> WorkspaceKey {
    WorkspaceKey {
        slot: SlotId([slot; 16]),
        ..workspace()
    }
}

fn in_workspace(mut key: OperationKey, scope: WorkspaceKey) -> OperationKey {
    key.workspace = scope;
    key
}

fn protected_source_profile() -> IndexProfile {
    IndexProfile {
        instances: vec![literal_spec(), native_text_spec()],
    }
}

fn publish_sibling<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    scope: WorkspaceKey,
    id: u8,
    repo: &str,
) -> TestResult<(OperationKey, ViewRef, UpdateRequest)> {
    let NativeIndexResponse::Created(genesis) = sdk_phase(
        "sibling create workspace",
        client.request(
            NativeIndexRequest::CreateWorkspace {
                workspace: scope,
                epoch: 1,
            },
            &budget(),
        ),
    )?
    else {
        return Err("protected Source genesis was not created".into());
    };
    let profile_key = in_workspace(operation(1), scope);
    let profile_ingress = sdk_phase(
        "sibling begin profile input",
        client.begin_input(profile_key, &budget()),
    )?;
    let profile = sdk_phase(
        "sibling stage profile",
        client.stage_profile(profile_ingress, protected_source_profile(), &budget()),
    )?;
    let configured = published(&sdk_phase(
        "sibling submit profile",
        client.submit(
            UpdateRequest {
                operation: profile_key,
                expected_view: genesis,
                kind: UpdateKind::Reconfigure { profile },
            },
            &budget(),
        ),
    )?)?;
    let source_key = in_workspace(operation(2), scope);
    let source_ingress = sdk_phase(
        "sibling begin Source input",
        client.begin_input(source_key, &budget()),
    )?;
    let (request, _) = sdk_phase(
        "sibling prepare Source input",
        prepare_text_owner_in_repository(
            client,
            configured,
            source_ingress,
            id,
            &format!("protected/{id}.rs"),
            &format!("protected source {id}"),
            Some(RepoId::new(repo)?),
        ),
    )?;
    let view = published(&sdk_phase(
        "sibling submit Source",
        client.submit(request.clone(), &budget()),
    )?)?;
    Ok((source_key, view, request))
}

fn stage_object<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    ingress: IngressRef,
    bytes: Vec<u8>,
    children: Vec<ObjectRef>,
) -> TestResult<ObjectRef> {
    let phase = format!(
        "stage protected immutable object (payload {} bytes, {} children)",
        bytes.len(),
        children.len()
    );
    let NativeIndexResponse::Staged(reference) = sdk_phase(
        phase,
        client.request(
            NativeIndexRequest::StageImmutableObject {
                ingress,
                bytes: NativeImmutableObjectPayloadV1::new(bytes)?,
                children: NativeImmutableObjectChildrenV1::new(children)?,
            },
            &budget(),
        ),
    )?
    else {
        return Err("protected immutable object was not staged".into());
    };
    Ok(reference)
}

fn publish_initial_sibling_history(
    client: &NativeUdsClient<&std::path::Path>,
    source: ViewRef,
) -> TestResult<(OperationKey, ViewRef, HistorySourceCutV1, ObjectRef)> {
    let operation = in_workspace(operation(3), source.workspace);
    let ingress = client.begin_input(operation, &budget())?;
    let history = history_spec();
    let mut profile = protected_source_profile();
    profile.instances.push(history.clone());
    let profile = client.stage_profile(ingress, profile, &budget())?;
    let mut original = HistoryIngestBatch {
        repo_id: RepoId::new("repo-a")?,
        revision_id: RevisionId::new("rev-a")?,
        generation: ManifestGeneration::new(1),
        manifest_digest: Some("protected-native-history".into()),
        batch_digest: String::new(),
        commits: vec![commit(1, 1000, "protected initial History", "alice")],
        refs: Vec::new(),
        tags: Vec::new(),
        diff_hunks: Vec::new(),
    };
    stamp_batch_digest_v1(&mut original)?;
    let mut recency = RepoCommitRecencyIngestBatch {
        repo_id: original.repo_id.clone(),
        revision_id: original.revision_id.clone(),
        generation: original.generation,
        batch_digest: String::new(),
        entries: vec![RepoCommitRecencyEntry {
            source_repo_id: original.repo_id.clone(),
            latest_committer_time_ms: original.commits[0].committer_time_ms,
        }],
    };
    stamp_batch_digest_v1(&mut recency)?;
    let original = stage_object(client, ingress, serde_json::to_vec(&original)?, Vec::new())?;
    let recency = stage_object(client, ingress, serde_json::to_vec(&recency)?, Vec::new())?;
    let initial = NativeHistoryInitialInputV1 {
        wire_version: NativeHistoryInitialInputV1::WIRE_VERSION,
        original,
        repo_commit_recency: Some(recency),
        file_contributor: None,
    };
    let mut children = vec![original, recency];
    children.sort_unstable();
    let input = stage_object(client, ingress, serde_json::to_vec(&initial)?, children)?;
    let NativeIndexResponse::InitialHistoryCutV2(preview) = client.request(
        NativeIndexRequest::PreviewInitialHistoryCutV2 {
            ingress,
            expected_view: source,
            input,
            profile,
        },
        &budget(),
    )?
    else {
        return Err("protected sibling did not preview its initial Native History cut".into());
    };
    assert_eq!(preview.instance, history.instance);
    let view = published(&client.submit(
        UpdateRequest {
            operation,
            expected_view: source,
            kind: UpdateKind::HistoryAdvance(HistoryTransition {
                instance: history.instance,
                expected: None,
                next: preview.cut.clone(),
                input,
                profile,
            }),
        },
        &budget(),
    )?)?;
    Ok((operation, view, preview.cut, profile))
}

struct ProtectedSnapshotReadIo;

impl quanta_index_catalog::CatalogReadOnlyIoAdmission for ProtectedSnapshotReadIo {
    fn with_protected_catalog_directory_v1(
        &self,
        directory: &std::path::Path,
        _: &RequestBudgetV1,
        _: bool,
        visit: &mut dyn FnMut(&std::fs::File),
    ) -> Result<bool, IndexError> {
        let directory = std::fs::File::open(directory)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
        visit(&directory);
        Ok(true)
    }
}

fn read_protected_snapshot(
    root: &std::path::Path,
    routes: &NativeProtectedSourceRoutesV1,
) -> TestResult<(
    NativeProtectedNativeSnapshotV1,
    quanta_index_catalog::NativeProtectedSnapshotWitnessV1,
)> {
    let manifest = read_protected_manifest(root)?;
    let mut work = protected_manifest_budget_v1();
    let snapshot = quanta_index_catalog::visit_native_protected_snapshot_rows_v1(
        root,
        &ProtectedSnapshotReadIo,
        &manifest,
        routes,
        &mut work,
        |snapshot, _| Ok(snapshot.clone()),
    )?;
    let witness = quanta_index_catalog::read_native_protected_snapshot_witness_v1(
        root,
        &ProtectedSnapshotReadIo,
        &manifest,
        routes,
        &mut work,
    )?;
    Ok((snapshot, witness))
}

fn read_protected_manifest(
    root: &std::path::Path,
) -> TestResult<quanta_index_catalog::NativeBootManifest> {
    use std::os::unix::fs::PermissionsExt;

    let mut work = protected_manifest_budget_v1();
    let mut catalog = SqliteCatalog::open(root, Duration::from_secs(2))?;
    let manifest = catalog
        .native_boot_manifest(&mut work)?
        .ok_or("selected protected manifest is absent")?;
    catalog.close_checked()?;
    let name = quanta_index_catalog::CATALOG_FILE_NAME;
    let directory = quanta_index_catalog::catalog_dir(root);
    let path = directory.join(name);
    let wal = directory.join(format!("{name}-wal"));
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    if wal.try_exists()? {
        std::fs::set_permissions(wal, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(manifest)
}

fn protected_manifest_budget_v1() -> WorkBudget {
    let mut work = WorkBudget::with_request(work_limits(), budget());
    let active = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    work.bind_memory_scope(Some(quanta_index_core::index::MemoryScope::new(
        std::sync::Arc::new(crate::CountedNativeTestMemory(active)),
    )));
    work
}

struct SelectedNativeProcessExport {
    controls: tempfile::TempDir,
    binary: &'static std::path::Path,
    config: std::path::PathBuf,
    config_sha256: String,
    selection: std::path::PathBuf,
    selection_sha256: String,
}

impl SelectedNativeProcessExport {
    fn run(&self, command: &[&str], selection_sha: &str) -> TestResult<std::process::Output> {
        Ok(std::process::Command::new(self.binary)
            .args(command)
            .arg("--selection-path")
            .arg(&self.selection)
            .args(["--expected-current-sha256", selection_sha])
            .arg("--config")
            .arg(&self.config)
            .args(["--config-digest", &self.config_sha256])
            .output()?)
    }
}

fn selected_native_process_export(
    root: &std::path::Path,
    socket: &std::path::Path,
    route_ref: ObjectRef,
    selected: &quanta_index_contract::native_protocol::NativeRootScopedViewV1,
) -> TestResult<SelectedNativeProcessExport> {
    use quanta_index_searchd_harness::native_index::native_dsl_history_config;
    use sha2::{Digest as _, Sha256};
    use std::{
        os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _},
        process::Command,
    };

    // The stopped in-process writer did not run the daemon's umask setup.
    let catalog_name = quanta_index_catalog::CATALOG_FILE_NAME;
    let catalog = quanta_index_catalog::catalog_dir(root).join(catalog_name);
    let wal = catalog.with_file_name(format!("{catalog_name}-wal"));
    std::fs::set_permissions(catalog, std::fs::Permissions::from_mode(0o600))?;
    if wal.try_exists()? {
        std::fs::set_permissions(wal, std::fs::Permissions::from_mode(0o600))?;
    }

    let controls = private_root()?;
    let binary = std::path::Path::new(env!("CARGO_BIN_EXE_quanta-index-searchd-fixture"));
    let config = controls.path().join("old-native-config.json");
    let receipt = controls.path().join("old-native-receipt.json");
    let selection = controls.path().join("old-native-selection.json");
    let config_bytes = serde_json::to_vec(&native_dsl_history_config(root, socket)?)?;
    std::fs::write(&config, &config_bytes)?;
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o600))?;
    let config_sha256 = format!("{:x}", Sha256::digest(&config_bytes));
    let manifest_operation = serde_json::to_string(&operation(2))?;
    let common_arguments = [
        "--config",
        config.to_str().ok_or("Native config path is not UTF-8")?,
        "--config-digest",
        &config_sha256,
        "--manifest-operation",
        &manifest_operation,
        "--receipt",
        receipt.to_str().ok_or("Native receipt path is not UTF-8")?,
    ];
    let before_refusal = native_regular_files(root)?;
    let refused = Command::new(binary)
        .arg("select-native-state")
        .args(common_arguments)
        .output()?;
    assert!(
        !refused.status.success(),
        "mutable Select accepted a presealed route"
    );
    assert!(
        String::from_utf8_lossy(&refused.stderr)
            .contains("operation digest conflicts with retained admission"),
        "mutable Select did not reach the retained route guard: {}",
        String::from_utf8_lossy(&refused.stderr)
    );
    assert!(!receipt.try_exists()?, "refused Select published a receipt");
    assert_eq!(
        native_regular_files(root)?,
        before_refusal,
        "refused Select changed the protected root"
    );

    let hex = |bytes: [u8; 32]| {
        bytes
            .into_iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    let source_cut =
        quanta_index_contract::native_boot_source_cut_digest_v1(&selected.view.source)?;
    let selected_output = Command::new(binary)
        .arg("select-native-candidate")
        .args(common_arguments)
        .args([
            "--root-nonce",
            &hex(selected.root_nonce.0),
            "--source-cut-digest",
            &hex(source_cut.0),
            "--protected-source-routes",
            &hex(route_ref.0.0),
        ])
        .output()?;
    assert!(
        selected_output.status.success(),
        "protected Native Select: {}",
        String::from_utf8_lossy(&selected_output.stderr)
    );
    let receipt_json: serde_json::Value = serde_json::from_slice(&std::fs::read(&receipt)?)?;
    let mut binary_file = std::fs::File::open(binary)?;
    let mut binary_hash = Sha256::new();
    let copied_bytes = std::io::copy(&mut binary_file, &mut binary_hash)?;
    assert!(copied_bytes > 0, "Native binary is empty");
    let binary_sha256 = format!("{:x}", binary_hash.finalize());
    let mut selected_bytes = serde_json::to_vec(&serde_json::json!({
        "schema_version": 2,
        "mode": "native",
        "binary": binary.to_str().ok_or("Native binary path is not UTF-8")?,
        "binary_sha256": binary_sha256,
        "state_root": root.to_str().ok_or("Native root path is not UTF-8")?,
        "environment": {},
        "native_config": config.to_str().ok_or("Native config path is not UTF-8")?,
        "native_config_sha256": config_sha256,
        "native_boot_receipt": receipt_json,
    }))?;
    selected_bytes.push(b'\n');
    std::fs::write(&selection, &selected_bytes)?;
    std::fs::set_permissions(&selection, std::fs::Permissions::from_mode(0o600))?;
    // Export opens the lock created when a deployment selection is published.
    drop(
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(controls.path().join(".quanta-index-deployment.lock"))?,
    );
    let selection_sha256 = format!("{:x}", Sha256::digest(&selected_bytes));
    Ok(SelectedNativeProcessExport {
        controls,
        binary,
        config,
        config_sha256,
        selection,
        selection_sha256,
    })
}

struct ExportedProtectedObject {
    reference: ObjectRef,
    payload: Vec<u8>,
    children: Vec<ObjectRef>,
}

fn read_history_export_frame(input: &mut &[u8]) -> TestResult<HistorySnapshotExportFrameV1> {
    let (prefix, rest) = input
        .split_at_checked(4)
        .ok_or("truncated History frame length")?;
    let length = usize::try_from(u32::from_le_bytes(prefix.try_into()?))?;
    if length == 0
        || length > quanta_index_contract::index::MAX_HISTORY_SNAPSHOT_PAGE_BYTES_V1 + 4096
    {
        return Err("History frame length exceeds bound".into());
    }
    let (body, rest) = rest
        .split_at_checked(length)
        .ok_or("truncated History frame body")?;
    *input = rest;
    Ok(HistorySnapshotExportFrameV1::decode_json_v1(body)?)
}

fn collect_protected_history_objects(
    mut input: &[u8],
    expected: &NativeProtectedNativeOriginV1,
) -> TestResult<Vec<ExportedProtectedObject>> {
    use HistorySnapshotExportFrameV1 as Frame;
    let mut objects = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    loop {
        let (reference, payload_bytes, children) = match read_history_export_frame(&mut input)? {
            Frame::NativeObjectBegin {
                reference,
                payload_bytes,
                children,
            } => (reference, usize::try_from(payload_bytes)?, children),
            Frame::NativeProtectedComplete {
                source_root_nonce,
                source_routes,
                snapshot,
            } => {
                assert_eq!(source_root_nonce, expected.source_root_nonce);
                assert_eq!(source_routes, expected.source_routes);
                assert_eq!(snapshot, Some(expected.snapshot));
                assert!(seen.contains(&expected.snapshot) && input.is_empty());
                return Ok(objects);
            }
            frame => return Err(format!("unexpected protected History frame {frame:?}").into()),
        };
        assert!(payload_bytes <= usize::try_from(quanta_index_contract::native_protocol::MAX_NATIVE_IMMUTABLE_OBJECT_WIRE_BYTES_V1)?);
        assert!(
            children.iter().all(|child| seen.contains(child)),
            "protected closure must emit children first"
        );
        let mut payload = Vec::new();
        loop {
            match read_history_export_frame(&mut input)? {
                Frame::NativeObjectChunk { offset, bytes }
                    if usize::try_from(offset)? == payload.len()
                        && bytes.len() <= payload_bytes.saturating_sub(payload.len()) =>
                {
                    payload.extend_from_slice(&bytes);
                }
                Frame::NativeObjectEnd { reference: end }
                    if end == reference && payload.len() == payload_bytes =>
                {
                    break;
                }
                frame => {
                    return Err(
                        format!("unexpected protected History object frame {frame:?}").into(),
                    );
                }
            }
        }
        assert_eq!(
            quanta_index_contract::index::native_immutable_object_ref_v1(&payload, &children),
            Some(reference)
        );
        assert!(seen.insert(reference));
        objects.push(ExportedProtectedObject {
            reference,
            payload,
            children,
        });
    }
}

fn export_protected_history(
    process: &SelectedNativeProcessExport,
    old_root: &std::path::Path,
    source_request: ObjectRef,
    expected: &NativeProtectedNativeOriginV1,
) -> TestResult<Vec<ExportedProtectedObject>> {
    let command = [
        "export-native-history-checkpoint",
        "--protected-native-heads",
        "true",
    ];
    let request_path = crate::native_object_file(old_root, source_request)?;
    let withheld = process.controls.path().join("withheld-source-request");
    std::fs::rename(&request_path, &withheld)?;
    let refused = process.run(&command, &process.selection_sha256);
    std::fs::rename(&withheld, &request_path)?;
    let refused = refused?;
    assert_eq!(refused.status.code(), Some(70));
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("referenced object is absent"),
        "protected History export did not refuse missing Source request: {}",
        String::from_utf8_lossy(&refused.stderr)
    );
    let mut partial = refused.stdout.as_slice();
    while !partial.is_empty() {
        assert!(!matches!(
            read_history_export_frame(&mut partial)?,
            HistorySnapshotExportFrameV1::NativeProtectedComplete { .. }
        ));
    }

    let output = process.run(&command, &process.selection_sha256)?;
    assert!(
        output.status.success(),
        "protected Native History export: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let objects = collect_protected_history_objects(&output.stdout, expected)?;
    assert!(
        objects
            .iter()
            .any(|object| object.reference == source_request)
    );
    Ok(objects)
}

#[cfg(target_os = "linux")]
fn assert_selected_native_source_export_v1(
    root: &std::path::Path,
    routes: &NativeProtectedSourceRoutesV1,
    route_ref: ObjectRef,
    selected: &quanta_index_contract::native_protocol::NativeRootScopedViewV1,
    process: &SelectedNativeProcessExport,
) -> TestResult {
    use quanta_index_contract::index::NativeSourceSnapshotExportFrameV1 as Frame;
    use sha2::{Digest as _, Sha256};

    let before = native_regular_files(root)?;
    let selected_bytes = std::fs::read(&process.selection)?;
    let export = |selected_sha| {
        process.run(
            &["export-native-source-snapshot", "--source-only-native"],
            selected_sha,
        )
    };
    let output = export(&process.selection_sha256)?;
    assert!(
        output.status.success(),
        "protected Native Source export: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut bytes = output.stdout.as_slice();
    let mut frames = Vec::new();
    while !bytes.is_empty() {
        assert!(bytes.len() >= 4, "truncated protected Source frame length");
        let length = usize::try_from(u32::from_le_bytes(bytes[..4].try_into()?))?;
        assert!(
            length > 0
                && length
                    <= quanta_index_contract::index::MAX_HISTORY_SNAPSHOT_PAGE_BYTES_V1 + 4096
                && bytes.len() >= length + 4,
            "protected Source frame exceeds bound"
        );
        frames.push(Frame::decode_json_v1(&bytes[4..4 + length])?);
        bytes = &bytes[4 + length..];
    }
    assert_eq!(
        frames.len(),
        11,
        "two protected heads emit two exact file sequences and completion"
    );
    for (index, id) in [31_u8, 32].into_iter().enumerate() {
        let head = &routes.heads[index];
        let base = index * 5;
        let Frame::HeadBegin {
            source_root_nonce,
            source_routes,
            repo_id,
            revision_id,
            source_head,
            file_count,
        } = &frames[base]
        else {
            return Err("protected Source head begin absent".into());
        };
        assert_eq!(*source_root_nonce, selected.root_nonce);
        assert_eq!(*source_routes, route_ref);
        assert_eq!(repo_id, &head.repo_id);
        assert_eq!(revision_id, &head.revision_id);
        assert_eq!(source_head, head);
        assert_eq!(*file_count, 1);
        let Frame::FileBegin {
            source,
            text_admitted,
            source_bytes,
            language,
        } = &frames[base + 1]
        else {
            return Err("protected Source file begin absent".into());
        };
        let body = format!("protected source {id}");
        assert_eq!(source.file.source_repo_id, head.repo_id);
        assert_eq!(
            source.file.repo_relative_path.as_str(),
            format!("protected/{id}.rs")
        );
        let expected_sha256: [u8; 32] = Sha256::digest(body.as_bytes()).into();
        assert_eq!(source.source_sha256, expected_sha256);
        assert!(*text_admitted && language.is_none());
        assert_eq!(*source_bytes, body.len() as u64);
        let Frame::FileChunk { offset, bytes } = &frames[base + 2] else {
            return Err("protected Source file chunk absent".into());
        };
        assert_eq!(*offset, 0);
        assert_eq!(bytes.as_slice(), body.as_bytes());
        let Frame::FileEnd { source: end } = &frames[base + 3] else {
            return Err("protected Source file end absent".into());
        };
        assert_eq!(end, source);
        let Frame::HeadComplete {
            repo_id,
            revision_id,
            file_count,
            ..
        } = &frames[base + 4]
        else {
            return Err("protected Source head complete absent".into());
        };
        assert_eq!((repo_id, revision_id), (&head.repo_id, &head.revision_id));
        assert_eq!(*file_count, 1);
    }
    let Frame::InventoryComplete {
        source_root_nonce,
        source_routes,
        head_count,
        route_head_count,
        retired_identity_count,
        transcript_sha256,
        file_census_sha256,
    } = &frames[10]
    else {
        return Err("protected Source inventory completion absent".into());
    };
    assert_eq!(
        (*source_root_nonce, *source_routes),
        (selected.root_nonce, route_ref)
    );
    assert_eq!(
        (*head_count, *route_head_count, *retired_identity_count),
        (2, 2, 0)
    );
    assert_ne!(transcript_sha256.0, [0; 32]);
    assert_ne!(file_census_sha256.0, [0; 32]);

    if let Some(origin) = &routes.native_origin {
        assert_ne!(origin.source_root_nonce, selected.root_nonce);
        let snapshot = crate::native_object_file(root, origin.snapshot)?;
        let withheld_snapshot = process.controls.path().join("withheld-origin-snapshot");
        std::fs::rename(&snapshot, &withheld_snapshot)?;
        let refused = export(&process.selection_sha256);
        std::fs::rename(&withheld_snapshot, &snapshot)?;
        let refused = refused?;
        assert!(!refused.status.success() && refused.stdout.is_empty());
        assert!(
            String::from_utf8_lossy(&refused.stderr).contains("referenced object is absent"),
            "Source export did not reject the missing imported snapshot: {}",
            String::from_utf8_lossy(&refused.stderr)
        );
    }

    let mut stale = process.selection_sha256.as_bytes().to_vec();
    stale[0] = if stale[0] == b'0' { b'1' } else { b'0' };
    let stale = String::from_utf8(stale)?;
    let refused = export(&stale)?;
    assert!(!refused.status.success() && refused.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("active selection fingerprint changed")
    );
    assert_eq!(std::fs::read(&process.selection)?, selected_bytes);
    assert_eq!(
        native_regular_files(root)?,
        before,
        "Source exporter changed old protected root"
    );
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn native_policy_only_boot_refuses_mutable_same_operation_select() -> TestResult {
    use quanta_index_contract::index::{
        RetiredProjectionPolicyHeaderV1, RetiredProjectionPolicyRefV1,
        encode_retired_projection_policy_v1,
    };
    use quanta_index_searchd_harness::native_index::native_dsl_history_config;
    use sha2::{Digest as _, Sha256};
    use std::{os::unix::fs::PermissionsExt as _, process::Command};

    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let controls = private_root()?;
    let config = controls.path().join("native-config.json");
    let receipt = controls.path().join("native-receipt.json");
    let config_bytes = serde_json::to_vec(&native_dsl_history_config(root.path(), &socket)?)?;
    std::fs::write(&config, &config_bytes)?;
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o600))?;
    let config_hash = Sha256::digest(&config_bytes);
    let config_sha256 = format!("{config_hash:x}");
    let config_digest = Digest(config_hash.into());

    let running = NativeServiceGuard::start(read_session_service_with_retention(
        root.path(),
        &socket,
        Duration::from_secs(30),
        None,
    )?);
    let client = NativeUdsClient::new(&socket);
    let configured = sdk_phase("policy-only configure", create_text_workspace(&client))?;
    let (published, _) = sdk_phase(
        "policy-only publish primary",
        publish_text_owner(&client, configured, 2, 1, "primary.rs", "policy-only"),
    )?;
    let NativeIndexResponse::RootScopedView(observed) = sdk_phase(
        "policy-only observe root",
        client.request(
            NativeIndexRequest::ObserveRootView(ViewSelection::Exact(published)),
            &budget(),
        ),
    )?
    else {
        return Err("policy-only root observation absent".into());
    };
    // The old-root fields are installation data; this seal authenticates the
    // candidate fields and the immutable policy body.
    let header = RetiredProjectionPolicyHeaderV1 {
        format_version: RetiredProjectionPolicyHeaderV1::FORMAT_VERSION_V1,
        old_selection_sha256: Digest([1; 32]),
        old_root_nonce: Digest([2; 32]),
        old_routes_ref: None,
        old_source_head_count: 0,
        candidate_root_nonce: observed.root_nonce,
        candidate_config_sha256: config_digest,
        candidate_profile_ref: observed.view.profile,
    };
    let mut bytes = Vec::new();
    let digest = encode_retired_projection_policy_v1(
        header,
        &[],
        &mut [],
        &mut || Ok::<(), std::io::Error>(()),
        &mut bytes,
    )?;
    let ingress = sdk_phase(
        "policy-only begin input",
        client.begin_input(operation(50), &budget()),
    )?;
    let object = stage_object(&client, ingress, bytes, Vec::new())?;
    let policy = RetiredProjectionPolicyRefV1 {
        object,
        sha256: digest,
        identity_count: 0,
    };
    let NativeIndexResponse::RootScopedView(selected) = sdk_phase(
        "policy-only seal BOOT",
        client.request(
            NativeIndexRequest::SealCandidateWithRetiredPolicyOnlyV1 {
                primary: operation(2),
                ingress,
                retired_policy: policy,
            },
            &budget(),
        ),
    )?
    else {
        return Err("policy-only BOOT was not sealed".into());
    };
    assert_eq!(selected.view, observed.view);
    running.stop()?;

    // The in-process service did not run the product daemon's umask setup.
    let catalog_name = quanta_index_catalog::CATALOG_FILE_NAME;
    let catalog = quanta_index_catalog::catalog_dir(root.path()).join(catalog_name);
    let wal = catalog.with_file_name(format!("{catalog_name}-wal"));
    std::fs::set_permissions(catalog, std::fs::Permissions::from_mode(0o600))?;
    if wal.try_exists()? {
        std::fs::set_permissions(wal, std::fs::Permissions::from_mode(0o600))?;
    }
    let before = native_regular_files(root.path())?;
    let result = Command::new(env!("CARGO_BIN_EXE_quanta-index-searchd-fixture"))
        .args([
            "select-native-state",
            "--config",
            config.to_str().ok_or("Native config path is not UTF-8")?,
            "--config-digest",
            &config_sha256,
            "--manifest-operation",
            &serde_json::to_string(&operation(2))?,
            "--receipt",
            receipt.to_str().ok_or("Native receipt path is not UTF-8")?,
        ])
        .output()?;
    assert!(
        !result.status.success(),
        "mutable Select accepted a retired policy"
    );
    assert!(
        String::from_utf8_lossy(&result.stderr)
            .contains("operation digest conflicts with retained admission"),
        "mutable Select failed before its retired policy guard: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(!receipt.try_exists()?, "refused Select published a receipt");
    assert_eq!(
        native_regular_files(root.path())?,
        before,
        "refused Select changed the policy-only root"
    );
    let mut catalog = SqliteCatalog::open(root.path(), Duration::from_secs(2))?;
    let mut work = protected_manifest_budget_v1();
    let manifest = sdk_phase(
        "read policy-only BOOT after refused Select",
        catalog.native_boot_manifest(&mut work),
    )?
    .ok_or("refused Select discarded the BOOT manifest")?;
    assert_eq!(manifest.operation.key, operation(2));
    assert_eq!(manifest.publication, selected.view);
    assert_eq!(manifest.protected_source_routes, None);
    assert_eq!(manifest.retired_projection_policy, Some(policy));
    catalog.close_checked()?;
    Ok(())
}

#[test]
fn native_protected_two_source_heads_import_seal_and_reopen() -> TestResult {
    use quanta_index_core::index::ports::{CatalogCustodyMaintenancePort, CatalogExactHistoryPort};
    use std::io::Write as _;
    use std::net::Shutdown;
    use std::os::unix::net::UnixStream;
    let old_root = private_root()?;
    let old_socket = old_root.path().join("native.sock");
    // Match the product candidate lifecycle: the original immutable requests
    // must keep their custody until BOOT adopts them. Normal retention starts
    // only after selection, as in the reopened service below.
    let old_running = NativeServiceGuard::start(history_service_with_retention(
        old_root.path(),
        &old_socket,
        None,
    )?);
    let old_client = NativeUdsClient::new(&old_socket);
    let old_primary = sdk_phase(
        "old root create primary",
        create_text_workspace_with_profile(&old_client, protected_source_profile()),
    )?;
    let (old_primary, _) = sdk_phase(
        "old root publish primary",
        publish_text_owner(&old_client, old_primary, 2, 1, "primary.rs", "old primary"),
    )?;
    let first = sdk_phase(
        "old root publish sibling 31",
        publish_sibling(&old_client, sibling(31), 31, "repo-a"),
    )?;
    let second = sdk_phase(
        "old root publish sibling 32",
        publish_sibling(&old_client, sibling(32), 32, "repo-b"),
    )?;
    let (history_key, history_view, history_cut, history_profile) = sdk_phase(
        "publish initial Native History into old sibling",
        publish_initial_sibling_history(&NativeUdsClient::new(old_socket.as_path()), first.1),
    )?;
    old_running.stop()?;

    let catalog = SqliteCatalog::open(old_root.path(), Duration::from_secs(2))?;
    let mut work = WorkBudget::with_request(work_limits(), budget());
    // Restore and seal must accept a legitimate persisted primary floor even
    // when candidate assembly does not run the background retention pump.
    assert_eq!(
        catalog.advance_exact_history_floor(
            old_primary.workspace,
            old_primary.epoch,
            old_primary.sequence,
            &mut work,
        )?,
        old_primary.sequence
    );
    let routes = NativeProtectedSourceRoutesV1 {
        wire_version: NativeProtectedSourceRoutesV1::WIRE_VERSION,
        native_origin: None,
        heads: [
            ("repo-a", "rev-a", first.0, history_key),
            ("repo-b", "rev-b", second.0, second.0),
        ]
        .into_iter()
        .map(
            |(repo, revision, source_key, effective_key)| -> TestResult<_> {
                Ok(NativeProtectedSourceHeadV1 {
                    repo_id: RepoId::new(repo)?,
                    revision_id: RevisionId::new(revision)?,
                    source_operation: catalog.operation(source_key)?,
                    source_publication: catalog.published_view_metadata(source_key, &mut work)?,
                    operation: catalog.operation(effective_key)?,
                    publication: catalog.published_view_metadata(effective_key, &mut work)?,
                })
            },
        )
        .collect::<TestResult<Vec<_>>>()?,
        repomap_heads: Vec::new(),
    };
    routes.validate()?;
    let primary_request = catalog.operation(operation(2))?.request;
    drop(catalog);

    let old_running = NativeServiceGuard::start(read_session_service_with_retention(
        old_root.path(),
        &old_socket,
        Duration::from_secs(30),
        None,
    )?);
    let old_client = NativeUdsClient::new(&old_socket);
    let old_ingress = sdk_phase(
        "old root begin route input",
        old_client.begin_input(operation(50), &budget()),
    )?;
    for head in &routes.heads {
        let marker = native_protected_view_marker_bytes_v1(head.publication.identity)?;
        let reference = sdk_phase(
            format!("old root stage view marker {:?}", head.publication.identity),
            stage_object(&old_client, old_ingress, marker, Vec::new()),
        )?;
        assert_eq!(
            reference,
            quanta_index_contract::index::native_protected_view_marker_ref_v1(
                head.publication.identity
            )?
        );
    }
    let old_route_ref = sdk_phase(
        "old root stage routes",
        stage_object(
            &old_client,
            old_ingress,
            serde_json::to_vec(&routes)?,
            routes.children()?,
        ),
    )?;
    assert_eq!(old_route_ref, routes.object_ref()?);
    let seal = old_client.request(
        NativeIndexRequest::SealCandidateWithSourceRoutes {
            primary: operation(2),
            ingress: old_ingress,
            routes: old_route_ref,
        },
        &budget(),
    );
    let stopped = old_running.stop();
    let reply = seal.map_err(|error| {
        // The normal retention pump may retire terminal request custody.
        // Inspect the failed root before TempDir removes it, preserving the
        // actual refusal as the source of the phase error.
        let registered = rusqlite::Connection::open_with_flags(
            old_root.path().join("catalog/catalog-v1.sqlite"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .and_then(|db| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM native_object_v1 WHERE object=?1)",
                params![primary_request.0.0.as_slice()],
                |row| row.get::<_, bool>(0),
            )
        });
        SdkPhaseError {
            phase: format!(
                "old root seal protected routes (primary request registered: {registered:?})",
            ),
            source: Box::new(error),
        }
    })?;
    stopped?;
    let NativeIndexResponse::RootScopedView(old_selected) = reply else {
        return Err("old protected route was not sealed".into());
    };
    let process =
        selected_native_process_export(old_root.path(), &old_socket, old_route_ref, &old_selected)?;
    #[cfg(target_os = "linux")]
    assert_selected_native_source_export_v1(
        old_root.path(),
        &routes,
        old_route_ref,
        &old_selected,
        &process,
    )?;
    let (snapshot, witness) = sdk_phase(
        "read the old Catalog's export snapshot",
        read_protected_snapshot(old_root.path(), &routes),
    )?;
    assert_eq!(snapshot.source_routes, old_route_ref);
    assert_eq!(snapshot.source_root_nonce, old_selected.root_nonce);
    assert_ne!(
        routes.heads[0].source_publication.members,
        routes.heads[0].publication.members
    );
    assert_eq!(snapshot.operation_rows.len(), 5);
    assert_eq!(snapshot.event_claims.len(), 2);
    assert_eq!(snapshot.frontiers.len(), 2);
    assert_eq!(snapshot.source_authorities.len(), 2);
    let source_request_ref = routes.heads[0].source_operation.request;
    let exported = export_protected_history(
        &process,
        old_root.path(),
        source_request_ref,
        witness.origin_v1(),
    )?;
    let old_objects = FileObjectStore::open(old_root.path().join("native-objects"))?;
    let source_request = sdk_phase(
        "read original Source request from old object store",
        old_objects.get(source_request_ref, &mut work),
    )?;
    assert_eq!(
        serde_json::from_slice::<UpdateRequest>(&source_request.payload)?,
        first.2
    );

    let new_root = private_root()?;
    let new_socket = new_root.path().join("native.sock");
    let new_running = NativeServiceGuard::start(read_session_service_with_retention(
        new_root.path(),
        &new_socket,
        Duration::from_secs(30),
        None,
    )?);
    let new_client = NativeUdsClient::new(new_socket.as_path());
    let new_primary = sdk_phase(
        "new root create primary",
        create_text_workspace_with_profile(&new_client, protected_source_profile()),
    )?;
    let (new_primary, _) = sdk_phase(
        "new root publish primary",
        publish_text_owner(
            &new_client,
            new_primary,
            2,
            8,
            "new-primary.rs",
            "new primary",
        ),
    )?;
    assert_ne!(
        old_selected.view.source,
        sdk_phase(
            "new root read primary",
            new_client.read_view(ViewSelection::Exact(new_primary), &budget())
        )?
        .source
    );
    let snapshot_ref = snapshot.object_ref_v1()?;
    assert_eq!(snapshot_ref, witness.origin_v1().snapshot);
    let mut imported_routes = routes.clone();
    imported_routes.native_origin = Some(witness.origin_v1().clone());
    let imported_ref = imported_routes.object_ref()?;
    let stage_import_v1 = |phase: &'static str,
                           client: &NativeUdsClient<&std::path::Path>,
                           ingress|
     -> TestResult<()> {
        for object in &exported {
            assert_eq!(
                sdk_phase(
                    format!("{phase} stage exported object {:?}", object.reference),
                    stage_object(
                        client,
                        ingress,
                        object.payload.clone(),
                        object.children.clone()
                    ),
                )?,
                object.reference,
            );
        }
        assert_eq!(
            sdk_phase(
                format!("{phase} stage imported routes"),
                stage_object(
                    client,
                    ingress,
                    serde_json::to_vec(&imported_routes)?,
                    imported_routes.children()?
                )
            )?,
            imported_ref
        );
        Ok(())
    };
    let ingress = sdk_phase(
        "new root begin import input",
        new_client.begin_input(operation(50), &budget()),
    )?;
    stage_import_v1("new root", &new_client, ingress)?;
    // A physically absent, previously staged marker must refuse before the
    // provisional Native heads are written. Restoring the same immutable file
    // then retries the exact ingress and route below.
    let marker_ref =
        quanta_index_contract::index::native_protected_view_marker_ref_v1(history_view)?;
    let marker_path = crate::native_object_file(new_root.path(), marker_ref)?;
    let withheld_marker = new_root.path().join("withheld-protected-view-marker");
    std::fs::rename(&marker_path, &withheld_marker)?;
    assert!(matches!(
        new_client.request(
            NativeIndexRequest::SealCandidateWithSourceRoutes {
                primary: operation(2),
                ingress,
                routes: imported_ref,
            },
            &budget(),
        ),
        Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::CorruptObject
    ));
    let db = rusqlite::Connection::open_with_flags(
        quanta_index_catalog::catalog_dir(new_root.path())
            .join(quanta_index_catalog::CATALOG_FILE_NAME),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let first_workspace = serde_json::to_vec(&first.0.workspace)?;
    let second_workspace = serde_json::to_vec(&second.0.workspace)?;
    for table in [
        "native_workspace_v1",
        "native_view_v1",
        "native_publication_request_custody_v1",
        "native_publication_request_custody_latch_v1",
    ] {
        let count: i64 = db.query_row(
            &format!("SELECT count(*) FROM {table} WHERE workspace IN (?1,?2)"),
            params![&first_workspace, &second_workspace],
            |row| row.get(0),
        )?;
        assert_eq!(count, 0, "marker refusal imported {table} rows");
    }
    for head in &imported_routes.heads {
        for operation in [head.operation, head.source_operation] {
            let count: i64 = db.query_row(
                "SELECT count(*) FROM native_operation_object_v1
                 WHERE operation_id=(SELECT operation_id FROM native_operation_v1 WHERE operation=?1)",
                params![serde_json::to_vec(&operation.key)?],
                |row| row.get(0),
            )?;
            assert_eq!(count, 0, "marker refusal imported request custody");
        }
    }
    let stored_fence: i64 = db.query_row(
        "SELECT fence FROM native_ingress_v1 WHERE operation=?1",
        params![serde_json::to_vec(&ingress.operation)?],
        |row| row.get(0),
    )?;
    assert_eq!(stored_fence, i64::try_from(ingress.fence)?);
    drop(db);
    std::fs::rename(&withheld_marker, &marker_path)?;
    // Send the actual admitted UDS request, then discard only its reply.
    // The route resolver below independently observes whether Q committed it.
    let mut lost_ack = UnixStream::connect(&new_socket)?;
    lost_ack.set_write_timeout(Some(Duration::from_secs(2)))?;
    lost_ack.write_all(&quanta_index_ipc::encode_request(
        &quanta_index_contract::native_protocol::NativeIndexRequestEnvelope {
            request_id: 70_001,
            payload: NativeIndexRequest::SealCandidateWithSourceRoutes {
                primary: operation(2),
                ingress,
                routes: imported_ref,
            },
        },
    )?)?;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match new_client.request(
            NativeIndexRequest::ResolveProtectedSourceHead {
                repo_id: RepoId::new("repo-a")?,
                revision_id: RevisionId::new("rev-a")?,
            },
            &budget(),
        ) {
            Ok(NativeIndexResponse::RootScopedView(found))
                if found.view.identity == history_view =>
            {
                break;
            }
            Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::SnapshotUnavailable
                    && Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            other => {
                return Err(format!("lost-ACK Seal did not commit exact route: {other:?}").into());
            }
        }
    }
    // Keep the request peer live until Q has committed. Closing it earlier
    // would cancel the server's dispatch budget, testing cancellation instead
    // of a reply that the caller never adopted.
    lost_ack.shutdown(Shutdown::Both)?;
    drop(lost_ack);
    new_running.stop()?;
    let db = rusqlite::Connection::open_with_flags(
        quanta_index_catalog::catalog_dir(new_root.path())
            .join(quanta_index_catalog::CATALOG_FILE_NAME),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    for head in &imported_routes.heads {
        let roles: (Vec<u8>, Vec<u8>, i64) = db.query_row(
            "SELECT effective_operation,source_operation,source_certified
             FROM native_publication_request_custody_v1 WHERE workspace=?1",
            params![serde_json::to_vec(&head.operation.key.workspace)?],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        assert_eq!(roles.0, serde_json::to_vec(&head.operation.key)?);
        assert_eq!(roles.1, serde_json::to_vec(&head.source_operation.key)?);
        assert_eq!(roles.2, 1);
        for operation in [head.operation, head.source_operation] {
            let held: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM native_operation_object_v1
                 WHERE operation_id=(SELECT operation_id FROM native_operation_v1 WHERE operation=?1)
                   AND object=?2)",
                params![serde_json::to_vec(&operation.key)?, operation.request.0.0.as_slice()],
                |row| row.get(0),
            )?;
            assert!(held, "imported current request has no operation custody");
        }
    }
    drop(db);
    let retry_running = NativeServiceGuard::start(read_session_service_with_retention(
        new_root.path(),
        &new_socket,
        Duration::from_secs(30),
        None,
    )?);
    let retry_client = NativeUdsClient::new(new_socket.as_path());
    let retry_ingress = sdk_phase(
        "retry root begin import input",
        retry_client.begin_input(operation(50), &budget()),
    )?;
    assert_ne!(retry_ingress.fence, ingress.fence);
    stage_import_v1("retry root", &retry_client, retry_ingress)?;
    let NativeIndexResponse::RootScopedView(selected) = sdk_phase(
        "retry root seal protected routes",
        retry_client.request(
            NativeIndexRequest::SealCandidateWithSourceRoutes {
                primary: operation(2),
                ingress: retry_ingress,
                routes: imported_ref,
            },
            &budget(),
        ),
    )?
    else {
        return Err("lost-ACK protected route retry was not sealed".into());
    };
    assert_eq!(selected.view.identity, new_primary);
    retry_running.stop()?;
    sdk_phase(
        "verify destination installation against the original Catalog witness",
        quanta_index_catalog::verify_native_protected_snapshot_install_v1(
            new_root.path(),
            &ProtectedSnapshotReadIo,
            &read_protected_manifest(new_root.path())?,
            &imported_routes,
            &witness,
            &mut protected_manifest_budget_v1(),
        ),
    )?;
    #[cfg(target_os = "linux")]
    {
        let process =
            selected_native_process_export(new_root.path(), &new_socket, imported_ref, &selected)?;
        assert_selected_native_source_export_v1(
            new_root.path(),
            &imported_routes,
            imported_ref,
            &selected,
            &process,
        )?;
    }
    drop(old_objects);
    drop(old_root);

    let reopened = NativeServiceGuard::start(read_session_service(
        new_root.path(),
        &new_socket,
        Duration::from_secs(30),
    )?);
    let client = NativeUdsClient::new(&new_socket);
    assert!(matches!(
        client.read_view(ViewSelection::Exact(first.1), &budget()),
        Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable
    ));
    for (repo, revision, owner, expected, (_, source_view, request)) in [
        ("repo-a", "rev-a", 31, history_view, &first),
        ("repo-b", "rev-b", 32, second.1, &second),
    ] {
        let NativeIndexResponse::RootScopedView(actual) = sdk_phase(
            format!("reopen resolve {repo}/{revision}"),
            client.request(
                NativeIndexRequest::ResolveProtectedSourceHead {
                    repo_id: RepoId::new(repo)?,
                    revision_id: RevisionId::new(revision)?,
                },
                &budget(),
            ),
        )?
        else {
            return Err("protected Source head was not resolved".into());
        };
        assert_eq!(actual.view.identity, expected);
        assert_eq!(actual.root_nonce, selected.root_nonce);
        let session = sdk_phase(
            format!("reopen open read session {repo}/{revision}"),
            client.open_read_session(ViewSelection::Exact(expected), [owner; 32], &budget()),
        )?;
        let page = sdk_phase(
            format!("reopen search Text page {repo}/{revision}"),
            client.search_text_page_in_read_session(
                &session,
                native_text_spec().instance,
                native_text_request("protected", 4),
                None,
                &budget(),
            ),
        )?;
        assert_eq!(page.view, expected);
        assert_eq!(page.hits.len(), 1);
        assert_eq!(page.hits[0].owner.stable_id, StableOwnerId([owner; 16]));
        let _released = sdk_phase(
            format!("reopen release read session {repo}/{revision}"),
            client.release_read_session(&session, &budget()),
        )?;
        assert_eq!(
            sdk_phase(
                format!("reopen repeat Source submit {repo}/{revision}"),
                client.submit(request.clone(), &budget())
            )?,
            SubmitOutcome::Terminal(OperationStatus::Published(*source_view))
        );
    }
    assert!(matches!(
        client.request(
            NativeIndexRequest::ResolveProtectedSourceHead {
                repo_id: RepoId::new("repo-c")?,
                revision_id: RevisionId::new("rev-c")?,
            },
            &budget(),
        ),
        Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable
    ));
    reopened.stop()?;

    let appending = NativeServiceGuard::start(sdk_phase(
        "reopen for Native History append",
        history_service_with_retention(new_root.path(), &new_socket, None),
    )?);
    let append_key = in_workspace(operation(4), first.0.workspace);
    let append_ingress = client.begin_input(append_key, &budget())?;
    let mut original = HistoryIngestBatch {
        repo_id: history_cut.generation.repo_id.clone(),
        revision_id: history_cut.generation.revision_id.clone(),
        generation: history_cut.generation.generation,
        manifest_digest: Some("protected-native-history".into()),
        batch_digest: String::new(),
        commits: vec![commit(2, 2000, "protected appended History", "alice")],
        refs: Vec::new(),
        tags: Vec::new(),
        diff_hunks: Vec::new(),
    };
    stamp_batch_digest_v1(&mut original)?;
    let input = stage_object(
        &client,
        append_ingress,
        serde_json::to_vec(&original)?,
        Vec::new(),
    )?;
    let appended = published(&sdk_phase(
        "imported sibling append History",
        client.submit(
            UpdateRequest {
                operation: append_key,
                expected_view: history_view,
                kind: UpdateKind::HistoryAppend(HistoryAppendV1 {
                    instance: history_spec().instance,
                    expected: history_cut.clone(),
                    input,
                    profile: history_profile,
                }),
            },
            &budget(),
        ),
    )?)?;
    assert_eq!(appended.sequence, history_view.sequence + 1);
    let mut successor = imported_routes;
    successor.native_origin = None;
    {
        let catalog = SqliteCatalog::open(new_root.path(), Duration::from_secs(2))?;
        let mut work = WorkBudget::with_request(work_limits(), budget());
        let head = &mut successor.heads[0];
        head.operation = catalog.operation(append_key)?;
        head.publication = sdk_phase(
            "read appended History publication metadata",
            catalog.published_view_metadata(append_key, &mut work),
        )?;
        assert_eq!(head.publication.source, head.source_publication.source);
        assert_eq!(head.source_operation.request, source_request_ref);
    }
    let route_ingress = client.begin_input(operation(51), &budget())?;
    for head in &successor.heads {
        let marker = stage_object(
            &client,
            route_ingress,
            native_protected_view_marker_bytes_v1(head.publication.identity)?,
            Vec::new(),
        )?;
        assert_eq!(
            marker,
            quanta_index_contract::index::native_protected_view_marker_ref_v1(
                head.publication.identity
            )?
        );
    }
    let successor_ref = stage_object(
        &client,
        route_ingress,
        serde_json::to_vec(&successor)?,
        successor.children()?,
    )?;
    assert_ne!(successor_ref, imported_ref);
    let NativeIndexResponse::RootScopedView(resealed) = sdk_phase(
        "select route with appended History",
        client.request(
            NativeIndexRequest::SealCandidateWithSourceRoutes {
                primary: operation(2),
                ingress: route_ingress,
                routes: successor_ref,
            },
            &budget(),
        ),
    )?
    else {
        return Err("protected appended History route was not sealed".into());
    };
    assert_eq!(resealed, selected);
    appending.stop()?;

    let retaining = sdk_phase(
        "bind normal retention for primary and imported sibling",
        read_session_service_with_retention(
            new_root.path(),
            &new_socket,
            Duration::from_secs(30),
            Some(NativeRetentionConfig {
                scopes: [new_primary, appended]
                    .into_iter()
                    .map(|view| NativeRetentionScope {
                        workspace: view.workspace,
                        epoch: view.epoch,
                    })
                    .collect(),
                sequence_window: 1,
                page_limit: 8,
                custody_page_limit: 8,
                interval: Duration::from_millis(20),
                round_timeout: Duration::from_secs(2),
                work_limits: work_limits(),
                head_probe_every: 2,
            }),
        ),
    )?;
    let retention = retaining.retention_observation();
    let reclaim = retaining.reclaim_observation();
    let retaining = NativeServiceGuard::start(retaining);
    {
        let catalog = SqliteCatalog::open(new_root.path(), Duration::from_secs(2))?;
        let mut work = WorkBudget::with_request(work_limits(), budget());
        let mut settled = false;
        for _ in 0..16 {
            sdk_phase(
                "observe ordinary retention",
                retention.wait_completed_after(retention.mark()),
            )?;
            let ready = |view: ViewRef, work: &mut WorkBudget| {
                catalog.next_terminal_custody(view.workspace, view.epoch, None, None, work)
            };
            let primary_ready = sdk_phase(
                "check primary terminal custody",
                ready(new_primary, &mut work),
            )?;
            let sibling_ready = sdk_phase(
                "check imported sibling terminal custody",
                ready(appended, &mut work),
            )?;
            if primary_ready.is_none()
                && sibling_ready.is_none()
                && catalog.exact_history_floor(appended.workspace, appended.epoch)?
                    == appended.sequence
            {
                settled = true;
                break;
            }
        }
        assert!(
            settled,
            "normal retention did not drain the prior BOOT and advance the imported sibling floor"
        );
    }
    sdk_phase(
        "observe physical reclaim",
        reclaim.wait_drained_after(reclaim.mark()),
    )?;
    retaining.stop()?;
    assert!(crate::native_objects_absent_nofollow(
        new_root.path(),
        &[imported_ref, snapshot_ref],
    )?);

    let cold = NativeServiceGuard::start(sdk_phase(
        "cold reopen after automatic reclaim",
        history_service_with_retention(new_root.path(), &new_socket, None),
    )?);
    let exact = client.resolve_protected_source_head_v1(
        RepoId::new("repo-a")?,
        RevisionId::new("rev-a")?,
        &budget(),
    )?;
    assert_eq!(exact.view.identity, appended);
    let session = client.open_read_session(ViewSelection::Exact(appended), [61; 32], &budget())?;
    let after =
        client.read_history_cut_in_read_session(&session, history_spec().instance, &budget())?;
    assert_eq!(after.cut.generation, history_cut.generation);
    assert_eq!(
        after.cut.durable_epoch.get(),
        history_cut.durable_epoch.get() + 1
    );
    assert_ne!(after.cut.snapshot_digest, history_cut.snapshot_digest);
    let page = client.search_history_in_read_session(
        &session,
        history_spec().instance,
        query("type:commit protected", HistoryOrderV1::Recency, 4),
        None,
        &budget(),
    )?;
    assert_ids(&page, &[2, 1]);
    let _released = client.release_read_session(&session, &budget())?;
    // The live daemon holds exclusive authority over the object namespace.
    cold.stop()?;
    let installed = sdk_phase(
        "open the drained destination object store",
        FileObjectStore::open(new_root.path().join("native-objects")),
    )?;
    let retained_request = sdk_phase(
        "read original Source request after cold reopen",
        installed.get(
            source_request_ref,
            &mut WorkBudget::with_request(work_limits(), budget()),
        ),
    )?;
    assert_eq!(retained_request.registration.reference, source_request_ref);
    assert_eq!(retained_request.payload, source_request.payload);
    Ok(())
}
