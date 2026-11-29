//! Cross-version Structural response admission over an actual Q UDS service.

use super::*;
use ciborium::value::Value;
use std::io::{Read as _, Seek as _};

const PEER: &str = "QUANTA_INDEX_STRUCTURAL_WIRE_PEER_BIN";
const PEER_SHA256: &str = "QUANTA_INDEX_STRUCTURAL_WIRE_PEER_SHA256";
const CHILD_SOCKET: &str = "QUANTA_INDEX_STRUCTURAL_WIRE_CHILD_SOCKET";
const CHILD_VIEW: &str = "QUANTA_INDEX_STRUCTURAL_WIRE_CHILD_VIEW";
const SELECTOR: &str =
    "read_sessions::dsl::structural_wire_pair::retained_structural_mixed_wire_refuses_after_open";
const MAX_PEER_OUTPUT_BYTES: u64 = 64 * 1024;

fn peer_reports_one_test(stdout: &str) -> bool {
    let running = stdout
        .lines()
        .filter(|line| *line == "running 1 test")
        .count();
    let passed = format!("test {SELECTOR} ... ok");
    let matching_tests = stdout.lines().filter(|line| *line == passed).count();
    let mut summaries = stdout
        .lines()
        .filter(|line| line.starts_with("test result: "));
    running == 1
        && matching_tests == 1
        && summaries.next().is_some_and(|line| {
            line.starts_with("test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; ")
        })
        && summaries.next().is_none()
}

fn read_capture(file: &mut std::fs::File) -> TestResult<Vec<u8>> {
    let _position = file.seek(std::io::SeekFrom::Start(0))?;
    let mut bytes = Vec::new();
    let _length = file
        .take(MAX_PEER_OUTPUT_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len())? > MAX_PEER_OUTPUT_BYTES {
        return Err("Structural wire peer output exceeds 64 KiB".into());
    }
    Ok(bytes)
}

fn run_bounded_peer(
    mut command: std::process::Command,
    timeout: Duration,
    capture_dir: &Path,
) -> TestResult<std::process::Output> {
    let mut stdout = tempfile::tempfile_in(capture_dir)?;
    let mut stderr = tempfile::tempfile_in(capture_dir)?;
    let _stdio = command
        .stdout(stdout.try_clone()?)
        .stderr(stderr.try_clone()?);
    let deadline = Instant::now()
        .checked_add(timeout)
        .ok_or("Structural wire peer deadline overflow")?;
    let mut child = command.spawn()?;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if Instant::now() < deadline => {
                return Ok(std::process::Output {
                    status,
                    stdout: read_capture(&mut stdout)?,
                    stderr: read_capture(&mut stderr)?,
                });
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(Some(_)) => return Err("Structural wire peer exceeded its deadline".into()),
            Ok(None) => {
                let _kill = child.kill();
                let _wait = child.wait();
                return Err("Structural wire peer exceeded its deadline".into());
            }
            Err(error) => {
                let _kill = child.kill();
                let _wait = child.wait();
                return Err(error.into());
            }
        }
    }
}

#[test]
fn exact_peer_summary_rejects_zero_with_spoofed_phrase() {
    assert!(!peer_reports_one_test(
        "running 0 tests\nmessage: 1 passed; 0 failed\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.00s\n"
    ));
}

#[test]
fn exact_peer_summary_rejects_duplicate_summary() {
    let summary = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n";
    assert!(!peer_reports_one_test(&format!(
        "running 1 test\ntest {SELECTOR} ... ok\n{summary}{summary}"
    )));
}

#[test]
fn exact_peer_summary_accepts_one_valid_test() {
    let summary = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 153 filtered out; finished in 0.01s";
    assert!(peer_reports_one_test(&format!(
        "running 1 test\ntest {SELECTOR} ... ok\n{summary}\n"
    )));
    assert!(!peer_reports_one_test(&format!(
        "running 1 test\ntest wrong_selector ... ok\n{summary}\n"
    )));
}

#[test]
fn bounded_peer_child_times_out() -> TestResult {
    let capture_dir = tempfile::tempdir()?;
    let mut command = std::process::Command::new("/bin/sleep");
    let _argument = command.arg("2");
    let result = run_bounded_peer(command, Duration::from_millis(50), capture_dir.path());
    let Err(error) = result else {
        return Err("Structural wire peer exceeded deadline but was accepted".into());
    };
    assert_eq!(
        error.to_string(),
        "Structural wire peer exceeded its deadline"
    );
    Ok(())
}

fn observe_peer_read(socket: &Path, view: ViewRef) -> TestResult {
    let client = NativeUdsClient::new(socket);
    let session = client.open_read_session(ViewSelection::Exact(view), [42; 32], &budget())?;
    assert_eq!(session.state, NativeReadSessionState::Active);
    assert_eq!(session.view, view);
    let active = Arc::new(AtomicU64::new(0));
    let memory = MemoryScope::new(Arc::new(CountedNativeTestMemory(Arc::clone(&active))));
    let read = client.read_session_structural_chunks_admitted_v1(
        &session,
        NativeDslScopeV1::for_pin(&pin()?),
        None,
        &budget(),
        &memory,
    );
    let (released, _) = client.release_read_session(&session, &budget())?;
    assert_eq!(released.state, NativeReadSessionState::Released);
    let reason = match read {
        Err(NativeUdsError::Protocol(reason)) => reason,
        Err(error) => return Err(format!("mixed Structural read returned {error:?}").into()),
        Ok(reply) => {
            return Err(format!("mixed Structural read returned {:?}", reply.response()).into());
        }
    };
    assert_eq!(reason, "unknown Native publication CBOR identifier");
    assert_eq!(active.load(Ordering::SeqCst), 0);
    eprintln!("Structural response refused with Protocol: {reason}");
    Ok(())
}

#[test]
#[ignore = "requires the SHA-pinned counterpart native_index_uds executable"]
fn retained_structural_mixed_wire_refuses_after_open() -> TestResult {
    if let Some(socket) = std::env::var_os(CHILD_SOCKET) {
        let view = serde_json::from_str(&std::env::var(CHILD_VIEW)?)?;
        return observe_peer_read(Path::new(&socket), view);
    }

    let peer = PathBuf::from(std::env::var_os(PEER).ok_or("missing Structural wire peer binary")?);
    if !peer.is_absolute() {
        return Err("Structural wire peer binary path must be absolute".into());
    }
    if !std::fs::metadata(&peer)?.is_file() {
        return Err("Structural wire peer binary must be a regular file".into());
    }
    let peer_sha256 = std::env::var(PEER_SHA256)?;
    verify_cli_digest(&peer, &peer_sha256)?;
    let peer_dir = tempfile::tempdir()?;
    let pinned_peer = peer_dir.path().join("native_index_uds-peer");
    let _copied_bytes = std::fs::copy(&peer, &pinned_peer)?;
    verify_cli_digest(&pinned_peer, &peer_sha256)?;

    let root = private_root()?;
    let inputs = private_root()?;
    let socket = root.path().join("native.sock");
    let service =
        read_session_service_with_retention(root.path(), &socket, Duration::from_secs(30), None)?;
    let transport = service.transport_observation();
    let running = NativeServiceGuard::start(service);
    let local = NativeUdsClient::new(socket.as_path());
    let (scope, _, ready) = setup(
        &local,
        &socket,
        inputs.path(),
        FixtureKind::RuntimeCatalog,
        &DslCli::Library,
        &[],
    )?;
    let active = Arc::new(AtomicU64::new(0));
    let memory = MemoryScope::new(Arc::new(CountedNativeTestMemory(Arc::clone(&active))));
    let session = local.open_read_session(ViewSelection::Exact(ready), [41; 32], &budget())?;
    let local_read = local.read_session_structural_chunks_admitted_v1(
        &session,
        scope,
        None,
        &budget(),
        &memory,
    )?;
    let NativeIndexResponse::DslStructuralChunksPageV1(page) = local_read.response() else {
        return Err("same-pair Structural fixture did not serve the page".into());
    };
    assert_eq!(page.view, ready);
    assert_eq!(page.session, session.session);
    let Value::Map(fields) = Value::serialized(page)? else {
        return Err("Structural roster is missing its record shape".into());
    };
    let (roster_key, rows) = fields
        .iter()
        .filter_map(|(key, rows)| Some((key.as_text()?, rows.as_array()?)))
        .find(|(key, _)| matches!(*key, "chunk_ids" | "chunks"))
        .ok_or("Structural roster array is missing")?;
    assert!(!rows.is_empty());
    assert_eq!(rows.len(), RUNTIME_CATALOG_FILES.len());
    assert!(page.after.is_none());
    eprintln!("Structural daemon emitted {roster_key} ({})", rows.len());
    drop(local_read);
    let (released, _) = local.release_read_session(&session, &budget())?;
    assert_eq!(released.state, NativeReadSessionState::Released);
    assert_eq!(active.load(Ordering::SeqCst), 0);

    let selection = || ViewSelection::Latest {
        workspace: ready.workspace,
        epoch: ready.epoch,
    };
    let before = local.read_view(selection(), &budget())?;
    assert_eq!(before.identity, ready);
    let _ = retained_bytes_after_response_drain(&running, &transport)?;
    let counters = transport.snapshot();
    let mut command = std::process::Command::new(&pinned_peer);
    let _arguments = command
        .args(["--ignored", "--exact", SELECTOR, "--nocapture"])
        .env_remove(PEER)
        .env_remove(PEER_SHA256)
        .env(CHILD_SOCKET, &socket)
        .env(CHILD_VIEW, serde_json::to_string(&ready)?);
    let output = run_bounded_peer(command, Duration::from_secs(120), peer_dir.path())?;
    assert!(
        output.status.success(),
        "{pinned_peer:?}: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    let child_stdout = String::from_utf8_lossy(&output.stdout);
    assert!(peer_reports_one_test(&child_stdout), "{child_stdout}");
    let _ = retained_bytes_after_response_drain(&running, &transport)?;
    let after = transport.snapshot();
    assert_eq!(
        after
            .requests_dispatched
            .checked_sub(counters.requests_dispatched),
        Some(3),
        "expected only Open, Structural read and Release",
    );
    assert_eq!(
        after.request_decode_failures,
        counters.request_decode_failures
    );
    assert_eq!(local.read_view(selection(), &budget())?, before);
    verify_cli_digest(&pinned_peer, &peer_sha256)?;
    eprint!("{child_stdout}{}", String::from_utf8_lossy(&output.stderr));
    running.stop()?;
    Ok(())
}
