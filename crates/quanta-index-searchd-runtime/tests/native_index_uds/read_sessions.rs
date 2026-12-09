//! Product read-session custody through the real SDK, UDS, Catalog, and pump.

use super::*;
use quanta_index_contract::native_protocol::{NativeReadSessionState, NativeReadSettlementState};
use quanta_index_searchd_runtime::native::{
    NativeReadSessionConfig, NativeRetentionConfig, NativeRetentionScope,
};

#[path = "read_sessions/dsl.rs"]
mod dsl;
#[path = "read_sessions/excluded_text.rs"]
mod excluded_text;
#[path = "read_sessions/file_body_quarantine.rs"]
mod file_body_quarantine;
#[path = "read_sessions/long_state_root.rs"]
mod long_state_root;
#[path = "read_sessions/member_artifact_quarantine.rs"]
mod member_artifact_quarantine;
#[path = "read_sessions/query.rs"]
mod query;

fn read_session_resources(lease: Duration) -> NativeServiceResources {
    let mut resources = test_resources();
    resources.read_ticket_lease = lease;
    resources.execution.capacity.cpu_units = 5;
    resources.execution.capacity.io_bytes = 320 * 1024 * 1024;
    resources.execution.capacity.memory_bytes = (5 + 1) * 64 * 1024 * 1024;
    resources
}

pub(super) fn read_session_service(
    root: &std::path::Path,
    socket: &std::path::Path,
    lease: Duration,
) -> TestResult<NativeIndexService> {
    let retention = NativeRetentionConfig {
        scopes: vec![NativeRetentionScope {
            workspace: workspace(),
            epoch: 1,
        }],
        sequence_window: 1,
        page_limit: 8,
        custody_page_limit: 8,
        interval: Duration::from_millis(20),
        round_timeout: Duration::from_secs(2),
        work_limits: work_limits(),
        head_probe_every: 2,
    };
    read_session_service_with_retention(root, socket, lease, Some(retention))
}

fn read_session_service_with_retention(
    root: &std::path::Path,
    socket: &std::path::Path,
    lease: Duration,
    retention: Option<NativeRetentionConfig>,
) -> TestResult<NativeIndexService> {
    read_session_service_with_retention_and_work_limits(
        root,
        socket,
        lease,
        retention,
        work_limits(),
    )
}

fn read_session_service_with_retention_and_work_limits(
    root: &std::path::Path,
    socket: &std::path::Path,
    lease: Duration,
    retention: Option<NativeRetentionConfig>,
    limits: WorkLimits,
) -> TestResult<NativeIndexService> {
    let reclaim = if retention.is_some() {
        release_bounded_reclaim_config()
    } else {
        test_reclaim_config()
    };
    read_session_service_with_reclaim(root, socket, lease, retention, limits, reclaim)
}

fn read_session_service_with_reclaim(
    root: &std::path::Path,
    socket: &std::path::Path,
    lease: Duration,
    retention: Option<NativeRetentionConfig>,
    limits: WorkLimits,
    reclaim: NativeReclaimConfig,
) -> TestResult<NativeIndexService> {
    read_session_service_with_text_port(root, socket, lease, retention, limits, reclaim, |reader| {
        reader
    })
}

/// The read-session service with its Text reader wrapped by `text_port`.
fn read_session_service_with_text_port<A>(
    root: &std::path::Path,
    socket: &std::path::Path,
    lease: Duration,
    retention: Option<NativeRetentionConfig>,
    limits: WorkLimits,
    reclaim: NativeReclaimConfig,
    text_port: impl FnOnce(NativeTextReader) -> A,
) -> TestResult<NativeIndexService>
where
    A: IndexQueryPort<PlannedTextRead, TextReadResult> + 'static,
{
    read_session_service_configured(
        root,
        socket,
        lease,
        retention,
        limits,
        reclaim,
        NativeReadSessionConfig::default(),
        text_port,
    )
}

/// [`read_session_service`] with an explicit read-session configuration.
pub(super) fn read_session_service_with_config(
    root: &std::path::Path,
    socket: &std::path::Path,
    lease: Duration,
    config: NativeReadSessionConfig,
) -> TestResult<NativeIndexService> {
    let retention = NativeRetentionConfig {
        scopes: vec![NativeRetentionScope {
            workspace: workspace(),
            epoch: 1,
        }],
        sequence_window: 1,
        page_limit: 8,
        custody_page_limit: 8,
        interval: Duration::from_millis(20),
        round_timeout: Duration::from_secs(2),
        work_limits: work_limits(),
        head_probe_every: 2,
    };
    read_session_service_configured(
        root,
        socket,
        lease,
        Some(retention),
        work_limits(),
        release_bounded_reclaim_config(),
        config,
        |reader| reader,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "test fixture threading every service knob"
)]
fn read_session_service_configured<A>(
    root: &std::path::Path,
    socket: &std::path::Path,
    lease: Duration,
    retention: Option<NativeRetentionConfig>,
    limits: WorkLimits,
    reclaim: NativeReclaimConfig,
    config: NativeReadSessionConfig,
    text_port: impl FnOnce(NativeTextReader) -> A,
) -> TestResult<NativeIndexService>
where
    A: IndexQueryPort<PlannedTextRead, TextReadResult> + 'static,
{
    read_session_service_with_recipe(
        root,
        socket,
        lease,
        retention,
        limits,
        reclaim,
        config,
        (TextRecipe::new(Digest([31; 32])), native_text_spec().format),
        text_port,
    )
}

#[cfg(feature = "native-test-fixtures")]
fn read_session_service_for_structural_overlap(
    root: &std::path::Path,
    socket: &std::path::Path,
) -> TestResult<NativeIndexService> {
    let mut resources = read_session_resources(Duration::from_secs(120));
    // The original plan has one Interactive envelope after accounting for
    // the maintenance floor. Keep that floor and add one test-only envelope.
    let interactive = resources.execution.interactive;
    resources.execution.capacity.cpu_units += interactive.cpu_units;
    resources.execution.capacity.io_bytes += interactive.io_bytes;
    resources.execution.capacity.memory_bytes += interactive.memory_bytes;
    bind_read_session_service_with_recipe(
        root,
        socket,
        &resources,
        None,
        work_limits(),
        test_reclaim_config(),
        NativeReadSessionConfig::default(),
        (TextRecipe::new(Digest([31; 32])), native_text_spec().format),
        |reader| reader,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "layout fixtures share the retained read service configuration"
)]
fn read_session_service_with_recipe<A>(
    root: &std::path::Path,
    socket: &std::path::Path,
    lease: Duration,
    retention: Option<NativeRetentionConfig>,
    limits: WorkLimits,
    reclaim: NativeReclaimConfig,
    config: NativeReadSessionConfig,
    format_recipe: (TextRecipe, StorageFormatId),
    text_port: impl FnOnce(NativeTextReader) -> A,
) -> TestResult<NativeIndexService>
where
    A: IndexQueryPort<PlannedTextRead, TextReadResult> + 'static,
{
    bind_read_session_service_with_recipe(
        root,
        socket,
        &read_session_resources(lease),
        retention,
        limits,
        reclaim,
        config,
        format_recipe,
        text_port,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "layout fixtures share the retained read service configuration"
)]
fn bind_read_session_service_with_recipe<A>(
    root: &std::path::Path,
    socket: &std::path::Path,
    resources: &NativeServiceResources,
    retention: Option<NativeRetentionConfig>,
    limits: WorkLimits,
    reclaim: NativeReclaimConfig,
    config: NativeReadSessionConfig,
    (recipe, format): (TextRecipe, StorageFormatId),
    text_port: impl FnOnce(NativeTextReader) -> A,
) -> TestResult<NativeIndexService>
where
    A: IndexQueryPort<PlannedTextRead, TextReadResult> + 'static,
{
    let mut spec = native_text_spec();
    spec.policy = recipe.output_policy();
    spec.format = format;
    let descriptor = AdapterDescriptor {
        kind: spec.kind,
        schema: spec.schema,
        format: spec.format,
    };
    let mut capabilities = reclaim_capabilities(None)?;
    capabilities
        .builders
        .register(descriptor, NativeTextIndex::new(recipe), |delta| {
            Ok(delta.clone())
        })?;
    let read_need = ResourceNeed {
        provider_units: 0,
        ..resources.execution.interactive
    };
    let reader = NativeTextReader::new(recipe, Bm25Policy { k1: 1.2, b: 0.75 }, read_need)?;
    capabilities
        .text_matches
        .register(descriptor, read_need, reader.match_reader())?;
    capabilities
        .text
        .register(descriptor, read_need, text_port(reader))?;
    let service = NativeIndexService::bind_with_retention(
        root,
        socket,
        limits,
        capabilities,
        resources,
        Some(reclaim),
        retention,
    )?;
    service.configure_read_sessions(config)?;
    Ok(service)
}

fn create_text_workspace<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
) -> TestResult<quanta_index_contract::index::ViewRef> {
    create_text_workspace_with_profile(
        client,
        IndexProfile {
            instances: vec![native_text_spec()],
        },
    )
}

fn create_text_workspace_with_profile<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    profile: IndexProfile,
) -> TestResult<quanta_index_contract::index::ViewRef> {
    let NativeIndexResponse::Created(genesis) = client.request(
        NativeIndexRequest::CreateWorkspace {
            workspace: workspace(),
            epoch: 1,
        },
        &budget(),
    )?
    else {
        return Err("read-session genesis reply differs".into());
    };
    let ingress = client.begin_input(operation(1), &budget())?;
    let profile = client.stage_profile(ingress, profile, &budget())?;
    published(&client.submit(
        UpdateRequest {
            operation: operation(1),
            expected_view: genesis,
            kind: UpdateKind::Reconfigure { profile },
        },
        &budget(),
    )?)
}

fn publish_text_owner<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    expected: quanta_index_contract::index::ViewRef,
    sequence: u64,
    stable_id: u8,
    path: &str,
    text: &str,
) -> TestResult<(
    quanta_index_contract::index::ViewRef,
    quanta_index_contract::index::ObjectRef,
)> {
    let (request, source) = prepare_text_owner(client, expected, sequence, stable_id, path, text)?;
    Ok((published(&client.submit(request, &budget())?)?, source))
}

// Keep staging separate from publication so a test can hold the one funded
// Interactive query slot while publishing an already staged update on Core.
fn prepare_text_owner<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    expected: quanta_index_contract::index::ViewRef,
    sequence: u64,
    stable_id: u8,
    path: &str,
    text: &str,
) -> TestResult<(UpdateRequest, quanta_index_contract::index::ObjectRef)> {
    let ingress = client.begin_input(operation(sequence), &budget())?;
    prepare_text_owner_in_ingress(client, expected, ingress, stable_id, path, text)
}

fn prepare_text_owner_in_ingress<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    expected: quanta_index_contract::index::ViewRef,
    ingress: quanta_index_contract::index::IngressRef,
    stable_id: u8,
    path: &str,
    text: &str,
) -> TestResult<(UpdateRequest, quanta_index_contract::index::ObjectRef)> {
    prepare_text_owner_in_repository(client, expected, ingress, stable_id, path, text, None)
}

fn prepare_text_owner_in_repository<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    expected: quanta_index_contract::index::ViewRef,
    ingress: quanta_index_contract::index::IngressRef,
    stable_id: u8,
    path: &str,
    text: &str,
    repository: Option<quanta_index_contract::RepoId>,
) -> TestResult<(UpdateRequest, quanta_index_contract::index::ObjectRef)> {
    let source = stage_text_source_in_ingress(client, ingress, path, text, repository)?;
    let request = prepare_text_owner_mutation_in_ingress(
        client,
        expected,
        ingress,
        stable_id,
        None,
        Some(source),
    )?;
    Ok((request, source))
}

fn stage_text_source_in_ingress<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    ingress: quanta_index_contract::index::IngressRef,
    path: &str,
    text: &str,
    repository: Option<quanta_index_contract::RepoId>,
) -> TestResult<ObjectRef> {
    let inputs = vec![SourceInput {
        path: path.into(),
        bytes: text.as_bytes().to_vec(),
        text: SourceTextAdmission::Utf8 {
            policy: Digest([31; 32]),
        },
        language: None,
    }];
    let staged = if let Some(repository) = repository {
        let NativeIndexResponse::StagedSources(staged) = client.request(
            NativeIndexRequest::StageRepositorySources {
                ingress,
                repository,
                inputs,
            },
            &budget(),
        )?
        else {
            return Err("read-session repository fixture did not stage sources".into());
        };
        staged
    } else {
        client.stage_sources(ingress, inputs, &budget())?
    };
    let [source] = staged.as_slice() else {
        return Err("read-session source fixture did not stage one source".into());
    };
    Ok(*source)
}

fn prepare_text_owner_mutation_in_ingress<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    expected: quanta_index_contract::index::ViewRef,
    ingress: quanta_index_contract::index::IngressRef,
    stable_id: u8,
    expected_source: Option<ObjectRef>,
    next_source: Option<ObjectRef>,
) -> TestResult<UpdateRequest> {
    prepare_text_mutations_in_ingress(
        client,
        expected,
        ingress,
        [OwnerMutation {
            owner: OwnerKey {
                producer: ingress.operation.producer,
                stable_id: StableOwnerId([stable_id; 16]),
            },
            expected: expected_source,
            next: next_source,
        }],
    )
}

fn prepare_text_mutations_in_ingress<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    expected: quanta_index_contract::index::ViewRef,
    ingress: IngressRef,
    mutations: impl IntoIterator<Item = OwnerMutation>,
) -> TestResult<UpdateRequest> {
    prepare_text_mutations_in_ingress_with_budget(client, expected, ingress, mutations, &budget())
}

fn prepare_text_mutations_in_ingress_with_budget<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    expected: quanta_index_contract::index::ViewRef,
    ingress: IngressRef,
    mutations: impl IntoIterator<Item = OwnerMutation>,
    mutation_budget: &RequestBudgetV1,
) -> TestResult<UpdateRequest> {
    let sequence = ingress.operation.sequence;
    let prior = client.read_view(ViewSelection::Exact(expected), &budget())?;
    let owners = client.stage_mutations(ingress, mutations, mutation_budget)?;
    let event_sequence = sequence
        .checked_sub(1)
        .ok_or("read-session event sequence underflow")?;
    let mut transition = SourceTransition {
        expected_source: prior.source,
        owners,
        events: Vec::new(),
    };
    transition.events.push(SourceEvent {
        producer: ingress.operation.producer,
        stream: ingress.operation.stream,
        stream_epoch: ingress.operation.stream_epoch,
        predecessor: event_sequence
            .checked_sub(1)
            .ok_or("read-session event predecessor underflow")?,
        sequence: event_sequence,
        payload: transition.owner_digest()?,
    });
    Ok(UpdateRequest {
        operation: ingress.operation,
        expected_view: expected,
        kind: UpdateKind::SourceAdvance(transition),
    })
}

fn view_pin_count(root: &std::path::Path, sequence: u64) -> TestResult<i64> {
    let connection = rusqlite::Connection::open_with_flags(
        root.join("catalog/catalog-v1.sqlite"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let sequence = i64::try_from(sequence)?;
    Ok(connection.query_row(
        "SELECT COUNT(*) FROM native_pin_v1 WHERE epoch=1 AND sequence=?1",
        [sequence],
        |row| row.get(0),
    )?)
}

#[test]
fn retained_text_session_survives_floor_and_releases_original_catalog_pin() -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let running = NativeServiceGuard::start(read_session_service(
        root.path(),
        &socket,
        Duration::from_secs(30),
    )?);
    let primary = (|| -> TestResult<quanta_index_contract::index::ViewRef> {
        let client = NativeUdsClient::new(socket);
        let configured = create_text_workspace(&client)?;
        let (held_view, held_source) =
            publish_text_owner(&client, configured, 2, 1, "held.rs", "alpha alpha")?;
        let opened =
            client.open_read_session(ViewSelection::Exact(held_view), [9; 32], &budget())?;
        assert_eq!(opened.view, held_view);
        assert_eq!(opened.state, NativeReadSessionState::Active);
        assert_eq!(opened.revision, 1);
        assert_eq!(
            client.open_read_session(ViewSelection::Exact(held_view), [9; 32], &budget())?,
            opened
        );
        let renewed = client.renew_read_session(&opened, &budget())?;
        assert_eq!(renewed.revision, 2);
        assert_eq!(client.renew_read_session(&opened, &budget())?, renewed);
        assert_eq!(client.read_session_status(&opened, &budget())?, renewed);
        assert_eq!(
            client.open_read_session(ViewSelection::Exact(held_view), [9; 32], &budget())?,
            renewed
        );
        let other =
            client.open_read_session(ViewSelection::Exact(held_view), [10; 32], &budget())?;

        let prior = client.search_text(
            ViewSelection::Exact(held_view),
            native_text_spec().instance,
            native_text_request("alpha", 2),
            &budget(),
        )?;
        assert_eq!(prior.view, held_view);
        assert_eq!(prior.matched, 1);
        let [prior_hit] = prior.hits.as_slice() else {
            return Err("pre-retention text query did not return one fixed hit".into());
        };
        assert_eq!(prior_hit.owner.stable_id, StableOwnerId([1; 16]));
        assert_eq!(prior_hit.source, held_source);
        assert_eq!(prior_hit.path, "held.rs");

        let (current, _next_source) =
            publish_text_owner(&client, held_view, 3, 2, "new.rs", "beta")?;
        assert_ne!(current, held_view);
        let deadline = Instant::now()
            .checked_add(Duration::from_secs(10))
            .ok_or("read-session floor deadline overflow")?;
        loop {
            if Instant::now() >= deadline {
                return Err(format!(
                    "retention did not make the unpinned Exact view unavailable: held={}, current={}",
                    held_view.sequence, current.sequence,
                )
                .into());
            }
            let outcome = client.search_text(
                ViewSelection::Exact(held_view),
                native_text_spec().instance,
                native_text_request("alpha", 2),
                &RequestBudgetV1::until(deadline),
            );
            if Instant::now() >= deadline {
                return Err("retention Exact refusal arrived after the original deadline".into());
            }
            match outcome {
                Err(NativeUdsError::Refused(error))
                    if error.code == NativeIndexErrorCode::SnapshotUnavailable =>
                {
                    break;
                }
                Ok(result) => {
                    assert_eq!(result.view, held_view);
                    assert_eq!(result.matched, 1);
                    let [hit] = result.hits.as_slice() else {
                        return Err("pre-retention text query lost its fixed hit".into());
                    };
                    assert_eq!(hit.owner.stable_id, StableOwnerId([1; 16]));
                    assert_eq!(hit.source, held_source);
                    assert_eq!(hit.path, "held.rs");
                }
                Err(error) => return Err(error.into()),
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let held = client.search_text_in_read_session(
            &renewed,
            native_text_spec().instance,
            native_text_request("alpha", 2),
            &budget(),
        )?;
        assert_eq!(held.view, held_view);
        assert_eq!(held.matched, 1);
        let [hit] = held.hits.as_slice() else {
            return Err("retained text query did not return exactly one fixed hit".into());
        };
        assert_eq!(hit.owner.stable_id, StableOwnerId([1; 16]));
        assert_eq!(hit.source, held_source);
        assert_eq!(hit.path, "held.rs");

        let (released, remaining) = client.release_read_session(&renewed, &budget())?;
        assert_eq!(released.state, NativeReadSessionState::Released);
        assert!(remaining);
        assert_eq!(
            client.open_read_session(ViewSelection::Exact(held_view), [9; 32], &budget())?,
            released
        );
        let waiting = client.read_session_settlement(&released, &budget())?;
        assert_eq!(waiting.state, NativeReadSettlementState::Pending);
        assert!(waiting.has_remaining_target_pins);
        let settlement_deadline = Instant::now()
            .checked_add(Duration::from_secs(10))
            .ok_or("read-session settlement deadline overflow")?;
        let (last_released, last_remaining) = client.release_read_session(&other, &budget())?;
        assert_eq!(last_released.state, NativeReadSessionState::Released);
        assert!(!last_remaining);
        // Release replay retains its committed observation; settlement below
        // observes the later Catalog snapshot after the other pin was removed.
        assert_eq!(
            client.release_read_session(&renewed, &budget())?,
            (released, true)
        );
        let after_release = client.search_text_in_read_session(
            &renewed,
            native_text_spec().instance,
            native_text_request("alpha", 2),
            &budget(),
        );
        match after_release {
            Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::SnapshotUnavailable => {}
            Err(error) => return Err(error.into()),
            Ok(result) => {
                return Err(format!("released read session query succeeded: {result:?}").into());
            }
        }
        loop {
            let observed = client
                .read_session_settlement(&released, &RequestBudgetV1::until(settlement_deadline))?;
            assert_eq!(observed.session, released.session);
            assert_eq!(observed.view, held_view);
            assert_eq!(observed.head, current);
            assert!(observed.exact_floor > held_view.sequence);
            assert!(!observed.has_remaining_target_pins);
            if Instant::now() >= settlement_deadline {
                return Err(format!(
                    "real retention/reclaim did not settle after the last pin: {:?}",
                    observed.state
                )
                .into());
            }
            if observed.state == NativeReadSettlementState::SettledAtSnapshot {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(held_view)
    })();
    let terminal = running.stop();
    match (primary, terminal) {
        (Ok(held_view), Ok(())) => {
            assert_eq!(view_pin_count(root.path(), held_view.sequence)?, 0);
            Ok(())
        }
        (Err(error), Ok(())) => Err(error),
        (Ok(_held_view), Err(error)) => Err(error),
        (Err(primary), Err(terminal)) => Err(format!(
            "read-session primary failure: {primary}; service stop failure: {terminal}"
        )
        .into()),
    }
}

#[test]
fn expired_and_shutdown_read_sessions_release_real_pins() -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let running = NativeServiceGuard::start(read_session_service(
        root.path(),
        &socket,
        Duration::from_secs(1),
    )?);
    let primary = (|| -> TestResult<quanta_index_contract::index::ViewRef> {
        let client = NativeUdsClient::new(socket);
        let configured = create_text_workspace(&client)?;
        let expired =
            client.open_read_session(ViewSelection::Exact(configured), [1; 32], &budget())?;
        assert_eq!(expired.state, NativeReadSessionState::Active);
        let deadline = Instant::now()
            .checked_add(Duration::from_secs(8))
            .ok_or("read-session expiry deadline overflow")?;
        let swept = loop {
            let status = client.read_session_status(&expired, &RequestBudgetV1::until(deadline))?;
            if Instant::now() >= deadline {
                return Err(format!("expired read session was not swept: {status:?}").into());
            }
            if status.state == NativeReadSessionState::Released {
                break status;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(
            client.open_read_session(ViewSelection::Exact(configured), [1; 32], &budget())?,
            swept
        );
        // Expiry cleanup removed the pin, but it did not commit this client's
        // Release. Neither an ACK replay nor settlement may invent that event.
        match client.release_read_session(&expired, &budget()) {
            Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::SnapshotUnavailable => {}
            Err(error) => return Err(error.into()),
            Ok(reply) => {
                return Err(
                    format!("expiry cleanup became a public Release ACK: {reply:?}").into(),
                );
            }
        }
        match client.read_session_settlement(&swept, &budget()) {
            Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::SnapshotUnavailable => {}
            Err(error) => return Err(error.into()),
            Ok(reply) => {
                return Err(format!("expiry cleanup became public settlement: {reply:?}").into());
            }
        }
        let after_expiry = client.search_text_in_read_session(
            &expired,
            native_text_spec().instance,
            native_text_request("alpha", 2),
            &budget(),
        );
        match after_expiry {
            Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::SnapshotUnavailable => {}
            Err(error) => return Err(error.into()),
            Ok(result) => {
                return Err(format!("expired read session query succeeded: {result:?}").into());
            }
        }
        let probe =
            client.open_read_session(ViewSelection::Exact(configured), [2; 32], &budget())?;
        assert_eq!(probe.state, NativeReadSessionState::Active);
        let (probe_released, probe_remaining) = client.release_read_session(&probe, &budget())?;
        assert_eq!(probe_released.state, NativeReadSessionState::Released);
        assert!(!probe_remaining);
        let active =
            client.open_read_session(ViewSelection::Exact(configured), [3; 32], &budget())?;
        assert_eq!(active.state, NativeReadSessionState::Active);
        Ok(configured)
    })();
    let terminal = running.stop();
    match (primary, terminal) {
        (Ok(configured), Ok(())) => {
            assert_eq!(view_pin_count(root.path(), configured.sequence)?, 0);
            Ok(())
        }
        (Err(error), Ok(())) => Err(error),
        (Ok(_configured), Err(error)) => Err(error),
        (Err(primary), Err(terminal)) => Err(format!(
            "read-session primary failure: {primary}; service stop failure: {terminal}"
        )
        .into()),
    }
}

#[test]
fn retained_search_refusal_reuses_one_pin_and_shutdown_reopens_searchable_view() -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let running = NativeServiceGuard::start(read_session_service(
        root.path(),
        &socket,
        Duration::from_secs(30),
    )?);
    let primary = (|| -> TestResult<_> {
        let client = NativeUdsClient::new(socket.clone());
        let configured = create_text_workspace(&client)?;
        let (view, source) =
            publish_text_owner(&client, configured, 2, 1, "retained.rs", "alpha alpha")?;
        let opened = client.open_read_session(ViewSelection::Exact(view), [41; 32], &budget())?;
        assert_eq!(view_pin_count(root.path(), view.sequence)?, 1);

        // A missing selected member is a query refusal, not loss of the pin.
        match client.search_text_in_read_session(
            &opened,
            IndexInstanceId([255; 16]),
            native_text_request("alpha", 2),
            &budget(),
        ) {
            Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::SnapshotUnavailable => {}
            other => return Err(format!("missing member returned {other:?}").into()),
        }
        assert_eq!(client.read_session_status(&opened, &budget())?, opened);
        let renewed = client.renew_read_session(&opened, &budget())?;
        assert_eq!(renewed.revision.checked_sub(opened.revision), Some(1));
        for _ in 0..2 {
            let result = client.search_text_in_read_session(
                &renewed,
                native_text_spec().instance,
                native_text_request("alpha", 2),
                &budget(),
            )?;
            assert_eq!(result.view, view);
            assert_eq!(result.matched, 1);
            let [hit] = result.hits.as_slice() else {
                return Err("reused retained search lost its fixed hit".into());
            };
            assert_eq!(hit.source, source);
            assert_eq!(hit.path, "retained.rs");
            assert_eq!(hit.owner.stable_id, StableOwnerId([1; 16]));
            assert_eq!(view_pin_count(root.path(), view.sequence)?, 1);
        }
        // Leave the pin active: service drain must release the original pin.
        Ok((view, source))
    })();
    let terminal = running.stop();
    let (view, source) = match (primary, terminal) {
        (Ok(value), Ok(())) => value,
        (Err(error), Ok(())) | (Ok(_), Err(error)) => return Err(error),
        (Err(primary), Err(terminal)) => {
            return Err(
                format!("search failed: {primary}; service stop failed: {terminal}").into(),
            );
        }
    };
    assert_eq!(view_pin_count(root.path(), view.sequence)?, 0);

    let reopened = NativeServiceGuard::start(read_session_service(
        root.path(),
        &socket,
        Duration::from_secs(30),
    )?);
    let result = (|| -> TestResult {
        let client = NativeUdsClient::new(socket);
        let result = client.search_text(
            ViewSelection::Exact(view),
            native_text_spec().instance,
            native_text_request("alpha", 2),
            &budget(),
        )?;
        assert_eq!(result.view, view);
        assert_eq!(result.matched, 1);
        let [hit] = result.hits.as_slice() else {
            return Err("reopened search lost its fixed hit".into());
        };
        assert_eq!(hit.source, source);
        assert_eq!(hit.path, "retained.rs");
        Ok(())
    })();
    let terminal = reopened.stop();
    match (result, terminal) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
        (Err(primary), Err(terminal)) => {
            Err(format!("reopened search failed: {primary}; stop failed: {terminal}").into())
        }
    }
}
