//! Verify the Native socket's real observer credentials against retained view admission.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use quanta_index_contract::native_protocol::NativeSourceOwnerKeys;

use super::*;

const OBSERVER_UID: u32 = 65_534;
const INPUT: &str = "QUANTA_NATIVE_METADATA_OBSERVER_INPUT";
const CHILD_EXACT: &str =
    "read_sessions::query::code_search_frontdoor::metadata_observer::native_metadata_observer_child";

#[derive(serde::Serialize, serde::Deserialize)]
struct ObserverInput {
    socket: PathBuf,
    state: PathBuf,
    ordinary: ViewRef,
    protected: ViewRef,
}

#[test]
#[ignore = "requires Linux root with SETUID, SETGID and setpriv"]
fn native_metadata_protects_views_from_a_distinct_control_uid() -> TestResult {
    if rustix::process::geteuid().as_raw() != 0 {
        return Err("Native metadata observer fixture requires Linux root".into());
    }
    let state = tempfile::tempdir_in("/tmp")?;
    std::fs::set_permissions(state.path(), std::fs::Permissions::from_mode(0o700))?;
    let setup_socket = state.path().join("setup.sock");
    let (protected, _) = seal_protected_head_with_mixed_sources(state.path(), &setup_socket, true, false)?;
    let shared = tempfile::tempdir_in("/tmp")?;
    std::fs::set_permissions(shared.path(), std::fs::Permissions::from_mode(0o711))?;
    let socket = shared.path().join("observe.sock");
    let resources = super::super::super::read_session_resources(Duration::from_secs(60));
    let service = NativeIndexService::bind_with_observer_uid_for_fixture(
        state.path(),
        &socket,
        work_limits(),
        reclaim_capabilities(None)?,
        &resources,
        OBSERVER_UID,
    )?;
    let running = NativeServiceGuard::start(service);
    let checked = (|| -> TestResult {
        let owner = NativeUdsClient::new(&socket);
        let ordinary = owner
            .read_view(
                ViewSelection::Latest { workspace: workspace(), epoch: 1 },
                &budget(),
            )?
            .identity;
        assert_ne!(ordinary.workspace, protected.workspace);
        assert_eq!(
            owner.read_view(ViewSelection::Exact(protected), &budget())?.identity,
            protected
        );
        assert_eq!(
            owner.published_view_metadata(in_source_scope(2), &budget())?.identity,
            protected
        );
        let input = ObserverInput { socket, state: state.path().to_path_buf(), ordinary, protected };
        run_observer(shared.path(), &input)
    })();
    let stopped = running.stop();
    checked?;
    stopped
}

fn run_observer(directory: &std::path::Path, input: &ObserverInput) -> TestResult {
    // An observer may traverse the socket directory, but not the owner-only
    // Cargo checkout or the private index state.
    let executable = directory.join("observer");
    let _copied = std::fs::copy(std::env::current_exe()?, &executable)?;
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755))?;
    let stdout_path = directory.join("observer.out");
    let stderr_path = directory.join("observer.err");
    let stdout = std::fs::File::create(&stdout_path)?;
    let stderr = std::fs::File::create(&stderr_path)?;
    let mut child = Command::new("setpriv")
        .arg(format!("--reuid={OBSERVER_UID}"))
        .arg(format!("--regid={OBSERVER_UID}"))
        .arg("--clear-groups")
        .arg("--")
        .arg(executable)
        .args(["--ignored", "--exact", CHILD_EXACT])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env(INPUT, serde_json::to_string(input)?)
        .current_dir("/")
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()?;
    let status = wait_for_observer(&mut child)?;
    let stdout = std::fs::read_to_string(stdout_path)?;
    let stderr = std::fs::read_to_string(stderr_path)?;
    assert!(
        status.success() && stdout.contains("running 1 test") && stdout.contains("1 passed"),
        "Native observer did not pass exactly one test: {status}\n{stdout}\n{stderr}"
    );
    Ok(())
}

fn wait_for_observer(child: &mut Child) -> TestResult<std::process::ExitStatus> {
    let deadline = Instant::now() + Duration::from_secs(60);
    let observed = loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => break "observer exceeded 60 seconds".to_owned(),
            Err(error) => break format!("could not observe observer child: {error}"),
        }
    };
    let _killed = child.kill();
    let reaped = child.wait();
    Err(format!("{observed}. Child reap: {reaped:?}").into())
}

#[test]
#[ignore = "only the Native metadata observer parent starts this under setpriv"]
fn native_metadata_observer_child() -> TestResult {
    assert_eq!(rustix::process::geteuid().as_raw(), OBSERVER_UID);
    assert_eq!(rustix::process::getegid().as_raw(), OBSERVER_UID);
    let input: ObserverInput = serde_json::from_str(&std::env::var(INPUT)?)?;
    assert!(matches!(
        std::fs::read_dir(&input.state),
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied
    ));

    let client = NativeUdsClient::new(&input.socket);
    let ordinary = ViewSelection::Exact(input.ordinary);
    assert_eq!(client.read_view(ordinary, &budget())?.identity, input.ordinary);
    assert_eq!(client.published_view_metadata(operation(2), &budget())?.identity, input.ordinary);
    for request in view_metadata_requests(ordinary)? {
        let response = client.request(request.clone(), &budget())?;
        let observed = match (&request, response) {
            (NativeIndexRequest::ReadView(_), NativeIndexResponse::View(view)) => view.identity,
            (NativeIndexRequest::ObserveRootView(_), NativeIndexResponse::RootScopedView(root)) => {
                root.view.identity
            }
            (NativeIndexRequest::ReadProjection { .. }, NativeIndexResponse::Projection(page)) => {
                page.view
            }
            (
                NativeIndexRequest::LookupSourceOwners { .. },
                NativeIndexResponse::SourceOwners(page),
            ) => page.view,
            (
                NativeIndexRequest::LookupProjectionOwners { .. },
                NativeIndexResponse::ProjectionOwners(page),
            ) => page.view,
            (
                NativeIndexRequest::ListProducerSourceOwners { .. },
                NativeIndexResponse::ProducerSourceOwners(page),
            ) => page.view,
            (
                NativeIndexRequest::DiffProjectionSourceOwners { .. },
                NativeIndexResponse::ProjectionSourceDiff(page),
            ) => page.view,
            (_, response) => {
                return Err(
                    format!("{request:?} returned unexpected metadata: {response:?}").into(),
                );
            }
        };
        assert_eq!(observed, input.ordinary, "{request:?}");
    }

    for selection in [
        ViewSelection::Exact(input.protected),
        ViewSelection::Latest {
            workspace: input.protected.workspace,
            epoch: input.protected.epoch,
        },
    ] {
        for request in view_metadata_requests(selection)? {
            expect_refused(
                &client,
                request,
                NativeIndexErrorCode::SnapshotUnavailable,
            );
        }
    }
    expect_refused(
        &client,
        NativeIndexRequest::PublishedViewMetadata(in_source_scope(2)),
        NativeIndexErrorCode::SnapshotUnavailable,
    );
    expect_refused(
        &client,
        NativeIndexRequest::CreateWorkspace {
            workspace: input.ordinary.workspace,
            epoch: input.ordinary.epoch,
        },
        NativeIndexErrorCode::Denied,
    );
    Ok(())
}

fn view_metadata_requests(selection: ViewSelection) -> TestResult<[NativeIndexRequest; 7]> {
    let producer = in_source_scope(2).producer;
    let owners = NativeSourceOwnerKeys::new(vec![OwnerKey {
        producer,
        stable_id: StableOwnerId([1; 16]),
    }])?;
    let projection = ProjectionId([92; 16]);
    Ok([
        NativeIndexRequest::ReadView(selection),
        NativeIndexRequest::ObserveRootView(selection),
        NativeIndexRequest::ReadProjection { selection, projection },
        NativeIndexRequest::LookupSourceOwners { selection, owners: owners.clone() },
        NativeIndexRequest::LookupProjectionOwners { selection, projection, owners },
        NativeIndexRequest::ListProducerSourceOwners { selection, producer, after: None, limit: 1 },
        NativeIndexRequest::DiffProjectionSourceOwners {
            selection,
            projection,
            producer,
            after: None,
            limit: 1,
        },
    ])
}

fn expect_refused(
    client: &NativeUdsClient<&PathBuf>,
    request: NativeIndexRequest,
    code: NativeIndexErrorCode,
) {
    let response = client.request(request.clone(), &budget());
    assert!(
        matches!(&response, Err(NativeUdsError::Refused(error)) if error.code == code),
        "{request:?} expected {code:?}, got {response:?}"
    );
}
