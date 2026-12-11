//! The product daemon entry must serve a configured native profile over its real UDS.
//! A listener alone is insufficient: this test publishes and queries one file.
#[path = "native_product_process/ann_quality.rs"]
mod ann_quality;
#[path = "native_product_process/ann_regions.rs"]
mod ann_regions;
#[path = "common/interaction_lease.rs"]
mod interaction_lease;
#[path = "native_product_process/large_restart.rs"]
mod large_restart;
#[path = "common/legacy_searchd_binary.rs"]
mod legacy_searchd_binary;
#[path = "native_product_process/native_boot.rs"]
mod native_boot;
#[path = "native_product_process/native_lifecycle.rs"]
mod native_lifecycle;
#[path = "common/native_physical_profile.rs"]
mod native_physical_profile;
#[path = "native_product_process/native_release.rs"]
mod native_release;
#[path = "native_product_process/native_snippet.rs"]
mod native_snippet;
#[path = "common/publication_settle.rs"]
mod publication_settle;
#[path = "support/read_view_daemon_witness.rs"]
mod read_view_daemon_witness;
#[path = "native_product_process/read_view_lifetime.rs"]
mod read_view_lifetime;
#[path = "native_product_process/retired_repomap_wire.rs"]
mod retired_repomap_wire;
#[path = "native_product_process/segmented_layered.rs"]
mod segmented_layered;
#[path = "native_product_process/text_shard_contract.rs"]
mod text_shard_contract;
#[path = "native_product_process/uds_query_trace.rs"]
mod uds_query_trace;

use std::{
    error::Error,
    fmt::Debug,
    fs,
    io::{Read as _, Write as _},
    net::{Shutdown, SocketAddr, TcpListener, TcpStream},
    os::unix::{
        fs::{MetadataExt as _, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Arc, Condvar, Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

use interaction_lease::LivePublisher;
use quanta_index_contract::{
    QueryConstraintSetV1, SemanticQueryRequest, TextQueryRequest, TextQuerySyntax,
    index::{
        CollectionId, CoverageStatus, Digest, GroupActivation, IndexInstanceId, IndexKind,
        IndexProfile, InputDomain, InstanceSpec, OperationKey, OperationStatus, OwnerKey,
        OwnerMutation, ProducerId, PublicationGroupId, Refusal, SchemaId, SlotId, SourceEvent,
        SourceInput, SourceTextAdmission, SourceTransition, StableOwnerId, StorageFormatId,
        StreamId, SubmitOutcome, TenantId, UpdateKind, UpdateRequest, ViewSelection, WorkspaceKey,
        WorktreeId,
    },
    native_protocol::{
        NativeEffortPreference, NativeIndexErrorCode, NativeIndexRequest, NativeIndexResponse,
        NativeTextResult,
    },
};
use quanta_index_core::{
    L2UnitEmbeddingProvider, RequestBudgetV1,
    index::{ObjectRef, WorkBudget, WorkLimits, ports::ImmutableObjectPort},
};
use quanta_index_embed::{OpenAiEmbeddingProvider, OpenAiProviderConfig};
use quanta_index_lexical::native::TextRecipe;
use quanta_index_sdk::native_uds::{
    NativeEffortStreamQuery, NativeEffortStreamStage, NativeUdsClient, NativeUdsError,
};
use quanta_index_searchd_harness::source_fixture as scale_source_fixture;
use quanta_index_semantic::native::TextEmbeddingBridge;
use quanta_index_storage::FileObjectStore;
use sha2::{Digest as _, Sha256};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const CARGOW_AUTO_SEARCHD_PIN: &str = "QIDX_CARGOW_AUTO_SEARCHD_PIN";

struct SelectedTestDaemonBinary {
    path: std::path::PathBuf,
    product: bool,
}

#[cfg(target_os = "linux")]
fn pinned_product_xfs_command(
    image: &quanta_explicit_fd_process::PinnedExecutableV1,
    sqlite_temp: &Path,
) -> TestResult<Command> {
    let mut command = quanta_index_searchd_harness::product_xfs::ProductXfsProfile::command(
        Path::new("/proc/self/fd/0"),
        sqlite_temp,
    );
    let _image = command.stdin(Stdio::from(image.try_open_linux_sealed_image_v1()?));
    Ok(command)
}

fn product_test_intent(supplied: bool, witness: bool, auto_pin: bool) -> Option<bool> {
    if witness && (!supplied || auto_pin) {
        return None;
    }
    Some(supplied && !auto_pin)
}

fn require_product_writer_role(candidate: &Path) -> TestResult {
    let diagnostic = if cfg!(target_os = "linux") {
        "Native SQLite writer requires state_root_quota"
    } else {
        "Native SQLite writer requires Linux XFS StateRoot quota"
    };
    require_writer_preflight_refusal(candidate, diagnostic)
}

fn require_writer_preflight_refusal(candidate: &Path, expected: &str) -> TestResult {
    require(
        fs::metadata(candidate)?.is_file(),
        "writer preflight executable must be a regular file",
    )?;
    let absent = |path: &Path| -> TestResult<bool> {
        match fs::symlink_metadata(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
            Ok(_) => Ok(false),
            Err(error) => Err(error.into()),
        }
    };
    let control = quanta_index_searchd_harness::private_tempdir()?;
    let root = control.path().join("role-probe-state");
    let socket = control.path().join("role-probe.sock");
    let pinned_config = control.path().join("role-probe.json");
    let bytes = serde_json::to_vec(&config(&root, &socket))?;
    fs::write(&pinned_config, &bytes)?;
    let mut stderr = tempfile::tempfile_in(control.path())?;
    let mut child = Command::new(candidate)
        .arg("preflight-native-writer")
        .arg("--config")
        .arg(&pinned_config)
        .arg("--config-digest")
        .arg(format!("{:x}", Sha256::digest(&bytes)))
        .stdout(Stdio::null())
        .stderr(Stdio::from(stderr.try_clone()?))
        .spawn()?;
    let deadline = daemon_phase_deadline(NATIVE_STARTUP_LIMIT, None)?;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _killed = child.kill();
                let _reaped = child.wait();
                return Err("writer preflight refusal probe exceeded its process deadline".into());
            }
            Err(error) => {
                let _killed = child.kill();
                let _reaped = child.wait();
                return Err(error.into());
            }
        }
    };
    let _rewound = std::io::Seek::seek(&mut stderr, std::io::SeekFrom::Start(0))?;
    let mut diagnostic = Vec::new();
    let _read = stderr
        .take(STDERR_OBSERVATION_BYTES)
        .read_to_end(&mut diagnostic)?;
    require(
        absent(&root)? && absent(&socket)?,
        "product writer role probe created a StateRoot or service socket",
    )?;
    require(
        !status.success() && String::from_utf8_lossy(&diagnostic).contains(expected),
        format!(
            "writer preflight did not refuse with {expected:?} (exit {status}): {}",
            String::from_utf8_lossy(&diagnostic)
        ),
    )
}

fn selected_test_daemon_binary(
    missing_witness_binary: &'static str,
    invalid_path: &'static str,
) -> TestResult<SelectedTestDaemonBinary> {
    let supplied = std::env::var_os("QUANTA_INDEX_SEARCHD_BIN");
    let witness = std::env::var_os("QUANTA_PROOF_DAEMON_WITNESS_DIR").is_some();
    let auto_pin = match std::env::var_os(CARGOW_AUTO_SEARCHD_PIN) {
        None => false,
        Some(value) if value.as_os_str() == std::ffi::OsStr::new("1") => true,
        Some(_) => return Err("invalid QIDX_CARGOW_AUTO_SEARCHD_PIN marker".into()),
    };
    let product =
        product_test_intent(supplied.is_some(), witness, auto_pin).ok_or(missing_witness_binary)?;
    let path = if product {
        std::path::PathBuf::from(supplied.ok_or(missing_witness_binary)?)
    } else {
        std::path::PathBuf::from(env!("CARGO_BIN_EXE_quanta-index-searchd-fixture"))
    };
    require(path.is_absolute(), invalid_path)?;
    Ok(SelectedTestDaemonBinary { path, product })
}

#[test]
fn native_test_binary_selection_preserves_release_intent_and_ordinary_auto_pin() {
    assert_eq!(product_test_intent(false, false, false), Some(false));
    assert_eq!(product_test_intent(true, false, true), Some(false));
    assert_eq!(product_test_intent(true, false, false), Some(true));
    assert_eq!(product_test_intent(true, true, false), Some(true));
    assert_eq!(product_test_intent(false, true, false), None);
    assert_eq!(product_test_intent(true, true, true), None);
}

#[test]
fn copied_fixture_cannot_run_product_writer_preflight() -> TestResult {
    let temp = tempfile::tempdir()?;
    let copied_fixture = temp.path().join("renamed-product");
    let _copied = fs::copy(
        env!("CARGO_BIN_EXE_quanta-index-searchd-fixture"),
        &copied_fixture,
    )?;
    fs::set_permissions(&copied_fixture, fs::Permissions::from_mode(0o700))?;
    require_writer_preflight_refusal(
        &copied_fixture,
        "Native writer preflight requires the product daemon",
    )?;
    require(
        require_product_writer_role(&copied_fixture).is_err(),
        "copied fixture passed the product writer role probe",
    )
}
// A functional process watchdog includes platform executable assessment. The
// config-preflight refusal deadline below measures only the entered phase.
const NATIVE_STARTUP_LIMIT: Duration = Duration::from_secs(30);
const NATIVE_SHUTDOWN_LIMIT: Duration = Duration::from_secs(5);
const NATIVE_LIFECYCLE_POLL: Duration = Duration::from_millis(10);
const NATIVE_CONFIG_PREFLIGHT_STAGE: &str = "searchd: native_boot_stage=config_preflight";
const STDERR_OBSERVATION_BYTES: u64 = 16_384;

fn stderr_prefix(path: &Path) -> TestResult<Vec<u8>> {
    let mut bytes = Vec::new();
    let _read_bytes = fs::File::open(path)?
        .take(STDERR_OBSERVATION_BYTES)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn require(condition: bool, message: impl Into<String>) -> TestResult {
    if condition {
        Ok(())
    } else {
        Err(message.into().into())
    }
}

fn require_equal<T: Debug + PartialEq>(actual: &T, expected: &T, label: &str) -> TestResult {
    require(
        actual == expected,
        format!("{label}: expected {expected:?}, got {actual:?}"),
    )
}

fn set_fixture_json(
    value: &mut serde_json::Value,
    pointer: &str,
    replacement: serde_json::Value,
) -> TestResult {
    let target = value
        .pointer_mut(pointer)
        .ok_or_else(|| format!("missing config fixture field {pointer}"))?;
    *target = replacement;
    Ok(())
}

/// Size automatic reclaim so one round reaches every root a retired view
/// queues (seven steps and their round allowance), as product validation
/// requires whenever retention is configured.
fn release_bounded_maintenance(value: &mut serde_json::Value) -> TestResult {
    set_fixture_json(
        value,
        "/maintenance/max_steps_per_round",
        serde_json::json!(7),
    )?;
    set_fixture_json(
        value,
        "/maintenance/work_limits/bytes",
        serde_json::json!(939_524_096_u64),
    )
}

fn parse_native_trace_max_output_bytes(raw: Option<&std::ffi::OsStr>) -> TestResult<Option<u64>> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let value = raw
        .to_str()
        .ok_or("QIDX_NATIVE_TRACE_MAX_OUTPUT_BYTES must be UTF-8")?;
    let bytes = value
        .parse::<u64>()
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidInput, error))?;
    let _validated_limits =
        quanta_index_searchd::DiagnosticCaptureLimitsV1::default().with_max_output_bytes(bytes)?;
    Ok(Some(bytes))
}

#[test]
fn native_trace_output_limit_env_is_explicit_and_bounded() -> TestResult {
    use std::os::unix::ffi::OsStringExt as _;

    require_equal(
        &parse_native_trace_max_output_bytes(None)?,
        &None,
        "absent cap",
    )?;
    require_equal(
        &parse_native_trace_max_output_bytes(Some(std::ffi::OsStr::new("1073741824")))?,
        &Some(1_073_741_824),
        "maximum cap",
    )?;
    for invalid in [
        "0",
        "6143",
        "1073741825",
        "-1",
        "true",
        "18446744073709551616",
    ] {
        require(
            parse_native_trace_max_output_bytes(Some(std::ffi::OsStr::new(invalid))).is_err(),
            format!("invalid cap accepted: {invalid}"),
        )?;
    }
    let invalid_unicode = std::ffi::OsString::from_vec(vec![0xff]);
    require(
        parse_native_trace_max_output_bytes(Some(invalid_unicode.as_os_str())).is_err(),
        "non-UTF-8 cap accepted",
    )
}

struct Daemon(Child, Option<tempfile::NamedTempFile>);

fn daemon_phase_deadline(limit: Duration, watchdog: Option<Instant>) -> TestResult<Instant> {
    let deadline = Instant::now()
        .checked_add(limit)
        .ok_or("native daemon lifecycle deadline overflow")?;
    Ok(watchdog.map_or(deadline, |watchdog| watchdog.min(deadline)))
}

fn daemon_socket_ready(address: &rustix::net::SocketAddrUnix) -> TestResult<bool> {
    use rustix::{io, net};

    #[cfg(target_os = "linux")]
    let socket = net::socket_with(
        net::AddressFamily::UNIX,
        net::SocketType::STREAM,
        net::SocketFlags::CLOEXEC | net::SocketFlags::NONBLOCK,
        None,
    )?;
    #[cfg(not(target_os = "linux"))]
    let socket = {
        let socket = net::socket(net::AddressFamily::UNIX, net::SocketType::STREAM, None)?;
        io::fcntl_setfd(&socket, io::FdFlags::CLOEXEC)?;
        io::ioctl_fionbio(&socket, true)?;
        socket
    };
    match net::connect(&socket, address) {
        Ok(()) => Ok(true),
        Err(
            io::Errno::NOENT
            | io::Errno::CONNREFUSED
            | io::Errno::INPROGRESS
            | io::Errno::WOULDBLOCK
            | io::Errno::INTR,
        ) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

impl Daemon {
    fn start(config: &Path, socket: &Path) -> TestResult<Self> {
        Self::start_with_api_key(config, socket, None)
    }

    fn start_with_api_key(config: &Path, socket: &Path, api_key: Option<&str>) -> TestResult<Self> {
        Self::start_with_api_key_and_trace(config, socket, api_key, None)
    }

    fn start_with_api_key_and_trace(
        config: &Path,
        socket: &Path,
        api_key: Option<&str>,
        trace: Option<&Path>,
    ) -> TestResult<Self> {
        Self::start_with_api_key_and_trace_before(config, socket, api_key, trace, None)
    }

    fn start_with_api_key_and_trace_before(
        config: &Path,
        socket: &Path,
        api_key: Option<&str>,
        trace: Option<&Path>,
        watchdog: Option<Instant>,
    ) -> TestResult<Self> {
        Self::start_binary_before(
            Path::new(env!("CARGO_BIN_EXE_quanta-index-searchd-fixture")),
            config,
            socket,
            api_key,
            trace,
            watchdog,
        )
    }

    fn start_binary(
        binary: &Path,
        config: &Path,
        socket: &Path,
        api_key: Option<&str>,
        trace: Option<&Path>,
    ) -> TestResult<Self> {
        Self::start_binary_before(binary, config, socket, api_key, trace, None)
    }

    fn start_binary_before(
        binary: &Path,
        config: &Path,
        socket: &Path,
        api_key: Option<&str>,
        trace: Option<&Path>,
        watchdog: Option<Instant>,
    ) -> TestResult<Self> {
        Self::start_command_before(
            Command::new(binary),
            config,
            socket,
            api_key,
            trace,
            watchdog,
        )
    }

    fn start_command_before(
        mut command: Command,
        config: &Path,
        socket: &Path,
        api_key: Option<&str>,
        trace: Option<&Path>,
        watchdog: Option<Instant>,
    ) -> TestResult<Self> {
        let deadline = daemon_phase_deadline(NATIVE_STARTUP_LIMIT, watchdog)?;
        let startup_timeout = if watchdog == Some(deadline) {
            "ANN quality watchdog expired during native daemon startup"
        } else {
            "native daemon did not bind UDS within thirty seconds"
        };
        require(Instant::now() < deadline, startup_timeout)?;
        let address = rustix::net::SocketAddrUnix::new(socket)?;
        let trace_max_output_bytes = if trace.is_some() {
            parse_native_trace_max_output_bytes(
                std::env::var_os("QIDX_NATIVE_TRACE_MAX_OUTPUT_BYTES").as_deref(),
            )?
        } else {
            None
        };
        let stderr_log = tempfile::NamedTempFile::new_in(
            config
                .parent()
                .ok_or("native config has no parent directory")?,
        )?;
        let _args = command
            .arg("serve-native")
            .arg("--config")
            .arg(config)
            // Failure-only bounded diagnostics are identical in Off/Record.
            .env("QUANTA_INDEX_NATIVE_WORK_DIAGNOSTICS_V1", "1")
            .env_remove("QUANTA_PROOF_DAEMON_WITNESS_DIR")
            .env_remove("QUANTA_PROOF_DAEMON_WITNESS_NONCE")
            .stdout(Stdio::null())
            .stderr(Stdio::from(stderr_log.reopen()?));
        if let Some(api_key) = api_key {
            let _environment = command.env("QIDX_NATIVE_TEST_API_KEY", api_key);
        }
        if let Some(trace) = trace {
            let _trace = command.arg("--diagnostic-trace").arg(trace);
            if let Some(bytes) = trace_max_output_bytes {
                let _limit = command
                    .arg("--trace-max-output-bytes")
                    .arg(bytes.to_string());
            }
        }
        require(Instant::now() < deadline, startup_timeout)?;
        let executable = command.get_program().to_string_lossy().into_owned();
        let child = command.spawn()?;
        let mut daemon = Self(child, Some(stderr_log));
        loop {
            if let Some(status) = daemon.0.try_wait()? {
                let mut stderr = String::new();
                let _stderr_bytes = daemon
                    .stderr_reader()?
                    .take(64 * 1024)
                    .read_to_string(&mut stderr)?;
                return Err(format!("native daemon exited {status}: {stderr}").into());
            }
            if Instant::now() >= deadline {
                let mut stderr = Vec::new();
                let _stderr_bytes = daemon
                    .stderr_reader()?
                    .take(64 * 1024)
                    .read_to_end(&mut stderr)?;
                let process_status = Command::new("/bin/ps")
                    .args([
                        "-p",
                        &daemon.0.id().to_string(),
                        "-o",
                        "stat=,etime=,command=",
                    ])
                    .output()
                    .ok()
                    .map(|output| {
                        String::from_utf8_lossy(&output.stdout[..output.stdout.len().min(4096)])
                            .into_owned()
                    })
                    .unwrap_or_default();
                return Err(format!(
                    "{startup_timeout}; executable={executable}; live pid={}, socket path={} ({} bytes, exists={}); config exists={}; process: {}; stderr: {}",
                    daemon.0.id(),
                    socket.display(),
                    socket.as_os_str().as_encoded_bytes().len(),
                    socket.symlink_metadata().is_ok(),
                    config.is_file(),
                    process_status.trim(),
                    String::from_utf8_lossy(&stderr),
                )
                .into());
            }
            if daemon_socket_ready(&address)? {
                require(Instant::now() < deadline, startup_timeout)?;
                return Ok(daemon);
            }
            thread::sleep(
                NATIVE_LIFECYCLE_POLL.min(deadline.saturating_duration_since(Instant::now())),
            );
        }
    }

    fn stderr_reader(&self) -> TestResult<fs::File> {
        Ok(self
            .1
            .as_ref()
            .ok_or("native daemon stderr log is absent")?
            .reopen()?)
    }

    fn stop(mut self) -> TestResult {
        self.stop_in_place()
    }

    fn stop_in_place(&mut self) -> TestResult {
        self.stop_in_place_before(None)
    }

    fn stop_in_place_before(&mut self, watchdog: Option<Instant>) -> TestResult {
        self.stop_after_signal(rustix::process::Signal::TERM, watchdog)
    }

    fn stop_after_signal(
        &mut self,
        signal: rustix::process::Signal,
        watchdog: Option<Instant>,
    ) -> TestResult {
        let deadline = daemon_phase_deadline(NATIVE_SHUTDOWN_LIMIT, watchdog)?;
        let shutdown_timeout = if watchdog == Some(deadline) {
            "ANN quality watchdog expired during native daemon shutdown"
        } else {
            "native daemon did not drain after shutdown signal"
        };
        require(Instant::now() < deadline, shutdown_timeout)?;
        if let Some(status) = self.0.try_wait()? {
            return Err(format!("native daemon exited before shutdown: {status}").into());
        }
        let pid = rustix::process::Pid::from_raw(i32::try_from(self.0.id())?)
            .ok_or("native daemon has no process identifier")?;
        require(Instant::now() < deadline, shutdown_timeout)?;
        rustix::process::kill_process(pid, signal)
            .map_err(|error| format!("failed to signal native daemon: {error}"))?;
        loop {
            require(Instant::now() < deadline, shutdown_timeout)?;
            if let Some(status) = self.0.try_wait()? {
                if !status.success() {
                    return Err(format!("native daemon did not drain cleanly: {status}").into());
                }
                require(Instant::now() < deadline, shutdown_timeout)?;
                return Ok(());
            }
            thread::sleep(
                NATIVE_LIFECYCLE_POLL.min(deadline.saturating_duration_since(Instant::now())),
            );
        }
    }
}

#[test]
fn daemon_lifecycle_refuses_expired_watchdog_before_spawn_or_signal() -> TestResult {
    let deadline = Instant::now();
    let absent = Path::new("/native-product-deadline-test-no-daemon");
    let startup = Daemon::start_binary_before(absent, absent, absent, None, None, Some(deadline));
    let startup_error = startup.err().ok_or("expired watchdog started a daemon")?;
    require_equal(
        &startup_error.to_string().as_str(),
        &"ANN quality watchdog expired during native daemon startup",
        "expired startup watchdog",
    )?;

    let child = Command::new("/bin/cat")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()?;
    let mut daemon = Daemon(child, None);
    let shutdown_error = daemon
        .stop_in_place_before(Some(deadline))
        .err()
        .ok_or("expired watchdog signalled a daemon")?;
    require_equal(
        &shutdown_error.to_string().as_str(),
        &"ANN quality watchdog expired during native daemon shutdown",
        "expired shutdown watchdog",
    )?;
    require(
        daemon.0.try_wait()?.is_none(),
        "expired daemon shutdown signalled its child",
    )
}

#[test]
fn daemon_lifecycle_caps_both_phase_deadlines_at_original_watchdog() -> TestResult {
    let watchdog = Instant::now()
        .checked_add(Duration::from_secs(1))
        .ok_or("lifecycle fixture deadline overflow")?;
    for limit in [NATIVE_STARTUP_LIMIT, NATIVE_SHUTDOWN_LIMIT] {
        require_equal(
            &daemon_phase_deadline(limit, Some(watchdog))?,
            &watchdog,
            "daemon lifecycle watchdog cap",
        )?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum EmbeddingFixture {
    Fixed8,
    HoldCancelledQuery,
    AnnQuality,
    AnnFiltered,
}

impl EmbeddingFixture {
    fn dimension(self) -> usize {
        match self {
            Self::Fixed8 | Self::HoldCancelledQuery => 8,
            Self::AnnQuality | Self::AnnFiltered => {
                quanta_index_searchd_harness::ann::AnnRailConfig::DEFAULT.width
            }
        }
    }

    fn vector(self, input: &str) -> TestResult<Vec<f32>> {
        use quanta_index_searchd_harness::ann::{AnnRailConfig, query_direction, unit_direction};

        match self {
            Self::Fixed8 | Self::HoldCancelledQuery => {
                Ok(vec![1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])
            }
            Self::AnnQuality | Self::AnnFiltered => {
                let filtered = matches!(self, Self::AnnFiltered);
                let config = if filtered {
                    ann_quality::FILTERED_CONFIG
                } else {
                    AnnRailConfig::DEFAULT
                };
                if let Some(input_row) = input.strip_prefix("row-") {
                    let row_text = if filtered {
                        input_row
                            .split_once(' ')
                            .map(|(row, _suffix)| row)
                            .ok_or("filtered ANN row lacks fixed lexical markers")?
                    } else {
                        input_row
                    };
                    let row = row_text.parse::<u64>()?;
                    let expected = if filtered {
                        ann_quality::filtered_quality::source_text(row)
                    } else {
                        format!("row-{row}")
                    };
                    require(
                        row < config.rows && input == expected,
                        "ANN provider received an invalid corpus row",
                    )?;
                    Ok(unit_direction(row, config.width))
                } else if let Some(query) = input.strip_prefix("query-") {
                    let query = query.parse::<u64>()?;
                    require(
                        query < config.queries && input == format!("query-{query}"),
                        "ANN provider received an invalid query",
                    )?;
                    Ok(query_direction(query, &config)?)
                } else {
                    Err("ANN provider received an unknown input".into())
                }
            }
        }
    }
}

struct EmbeddingStubState {
    // Acceptance and active-socket registration share the finish boundary.
    quiescing: bool,
    active: Option<TcpStream>,
}

struct EmbeddingStub {
    address: SocketAddr,
    stop: Arc<OnceLock<Instant>>,
    active: Arc<(Mutex<EmbeddingStubState>, Condvar)>,
    inputs: Arc<Mutex<Vec<String>>>,
    errors: Arc<Mutex<Vec<String>>>,
    join: Option<thread::JoinHandle<()>>,
}

impl EmbeddingStub {
    fn start() -> TestResult<Self> {
        Self::start_fixture(EmbeddingFixture::Fixed8)
    }

    fn start_ann_quality() -> TestResult<Self> {
        Self::start_fixture(EmbeddingFixture::AnnQuality)
    }

    fn start_ann_filtered() -> TestResult<Self> {
        Self::start_fixture(EmbeddingFixture::AnnFiltered)
    }

    fn start_fixture(fixture: EmbeddingFixture) -> TestResult<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let stop = Arc::new(OnceLock::new());
        let active = Arc::new((
            Mutex::new(EmbeddingStubState {
                quiescing: false,
                active: None,
            }),
            Condvar::new(),
        ));
        let inputs = Arc::new(Mutex::new(Vec::new()));
        let errors = Arc::new(Mutex::new(Vec::new()));
        let thread_stop = Arc::clone(&stop);
        let thread_active = Arc::clone(&active);
        let thread_inputs = Arc::clone(&inputs);
        let thread_errors = Arc::clone(&errors);
        let join = thread::Builder::new()
            .name("native-semantic-http-stub".into())
            .spawn(move || {
                loop {
                    let accepted = (|| -> TestResult<Option<(TcpStream, Instant)>> {
                        let mut state = thread_active
                            .0
                            .lock()
                            .map_err(|error| format!("stub active socket poisoned: {error}"))?;
                        if state.quiescing {
                            return Ok(None);
                        }
                        let (stream, _) = listener.accept()?;
                        let deadline = Instant::now()
                            .checked_add(Duration::from_secs(3))
                            .ok_or("HTTP embedding exchange deadline overflow")?;
                        state.active = Some(stream.try_clone()?);
                        thread_active.1.notify_all();
                        Ok(Some((stream, deadline)))
                    })();
                    match accepted {
                        Ok(Some((stream, deadline))) => {
                            let result = (|| -> TestResult {
                                let result = serve_embedding_request(
                                    stream,
                                    &thread_inputs,
                                    fixture,
                                    deadline,
                                    &thread_stop,
                                );
                                thread_active
                                    .0
                                    .lock()
                                    .map_err(|error| {
                                        format!("stub active socket poisoned: {error}")
                                    })?
                                    .active = None;
                                thread_active.1.notify_all();
                                result
                            })();
                            if let Err(error) = result
                                && !embedding_exchange_cancelled(error.as_ref())
                                && let Ok(mut errors) = thread_errors.lock()
                            {
                                errors.push(error.to_string());
                            }
                        }
                        Ok(None) => break,
                        Err(error)
                            if error
                                .downcast_ref::<std::io::Error>()
                                .is_some_and(|io| io.kind() == std::io::ErrorKind::WouldBlock) =>
                        {
                            thread::sleep(Duration::from_millis(10));
                        }
                        Err(error) => {
                            if let Ok(mut errors) = thread_errors.lock() {
                                errors.push(error.to_string());
                            }
                            break;
                        }
                    }
                }
            })?;
        Ok(Self {
            address,
            stop,
            active,
            inputs,
            errors,
            join: Some(join),
        })
    }

    fn base_url(&self) -> String {
        format!("http://{}", self.address)
    }

    fn observed_inputs(&self) -> TestResult<Vec<String>> {
        let errors = self
            .errors
            .lock()
            .map_err(|error| format!("stub error log poisoned: {error}"))?;
        let healthy = require(errors.is_empty(), format!("HTTP stub failures: {errors:?}"));
        drop(errors);
        healthy?;
        Ok(self
            .inputs
            .lock()
            .map_err(|error| format!("stub inputs poisoned: {error}"))?
            .clone())
    }

    fn finish(self) -> TestResult {
        self.finish_with_inputs().map(|_| ())
    }

    fn finish_with_inputs(mut self) -> TestResult<Vec<String>> {
        {
            let mut state = self
                .active
                .0
                .lock()
                .map_err(|error| format!("stub active socket poisoned: {error}"))?;
            state.quiescing = true;
            self.active.1.notify_all();
        }
        if let Some(join) = self.join.take() {
            join.join().map_err(|_panic| "HTTP stub worker panicked")?;
        }
        self.observed_inputs()
    }

    fn wait_for_active(&self) -> TestResult {
        let state = self
            .active
            .0
            .lock()
            .map_err(|error| format!("stub active socket poisoned: {error}"))?;
        let (state, _wait) = self
            .active
            .1
            .wait_timeout_while(state, Duration::from_secs(2), |state| {
                state.active.is_none()
            })
            .map_err(|error| format!("stub active socket poisoned: {error}"))?;
        require(state.active.is_some(), "HTTP stub did not accept request")
    }

    fn wait_until_idle(&self) -> TestResult {
        let state = self
            .active
            .0
            .lock()
            .map_err(|error| format!("stub active socket poisoned: {error}"))?;
        let (state, _wait) = self
            .active
            .1
            .wait_timeout_while(state, Duration::from_secs(3), |state| {
                state.active.is_some()
            })
            .map_err(|error| format!("stub active socket poisoned: {error}"))?;
        require(
            state.active.is_none(),
            "cancelled provider connection stayed open",
        )
    }

    fn stop_worker(&self) {
        if let Ok(mut state) = self.active.0.lock() {
            state.quiescing = true;
            let _stopped_at = self.stop.get_or_init(Instant::now);
            if let Some(socket) = state.active.as_ref() {
                let _shutdown = socket.shutdown(Shutdown::Both);
            }
        } else {
            let _stopped_at = self.stop.get_or_init(Instant::now);
        }
    }
}

impl Drop for EmbeddingStub {
    fn drop(&mut self) {
        self.stop_worker();
        if let Some(join) = self.join.take() {
            let joined = join.join();
            assert!(
                joined.is_ok() || thread::panicking(),
                "HTTP embedding stub worker panicked"
            );
        }
    }
}

#[derive(Debug)]
struct EmbeddingExchangeCancelled;

impl std::fmt::Display for EmbeddingExchangeCancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HTTP embedding exchange stopped by fixture shutdown")
    }
}

impl Error for EmbeddingExchangeCancelled {}

fn embedding_exchange_cancelled(error: &(dyn Error + 'static)) -> bool {
    error.downcast_ref::<std::io::Error>().is_some_and(|io| {
        io.get_ref()
            .is_some_and(|cause| cause.is::<EmbeddingExchangeCancelled>())
    })
}

struct EmbeddingExchange<'a> {
    stream: TcpStream,
    deadline: Instant,
    stop: &'a OnceLock<Instant>,
}

impl<'a> EmbeddingExchange<'a> {
    fn new(
        stream: TcpStream,
        deadline: Instant,
        stop: &'a OnceLock<Instant>,
    ) -> std::io::Result<Self> {
        let exchange = Self {
            stream,
            deadline,
            stop,
        };
        let blocking = exchange.stream.set_nonblocking(false);
        let _remaining = exchange.remaining()?;
        blocking?;
        Ok(exchange)
    }

    fn remaining(&self) -> std::io::Result<Duration> {
        // Decide by event order even when the worker observes both after I/O.
        if self
            .stop
            .get()
            .is_some_and(|stopped| *stopped < self.deadline)
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::ConnectionAborted,
                EmbeddingExchangeCancelled,
            ));
        }
        self.deadline
            .checked_duration_since(Instant::now())
            .filter(|remaining| !remaining.is_zero())
            .ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "HTTP embedding exchange deadline elapsed",
                )
            })
    }
}

impl std::io::Read for EmbeddingExchange<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let timeout = self.stream.set_read_timeout(Some(self.remaining()?));
        let _remaining = self.remaining()?;
        timeout?;
        let result = self.stream.read(buffer);
        let _remaining = self.remaining()?;
        result
    }
}

impl std::io::Write for EmbeddingExchange<'_> {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        let timeout = self.stream.set_write_timeout(Some(self.remaining()?));
        let _remaining = self.remaining()?;
        timeout?;
        let result = self.stream.write(buffer);
        let _remaining = self.remaining()?;
        result
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let _before = self.remaining()?;
        let result = self.stream.flush();
        let _after = self.remaining()?;
        result
    }
}

fn serve_embedding_request(
    stream: TcpStream,
    inputs: &Arc<Mutex<Vec<String>>>,
    fixture: EmbeddingFixture,
    deadline: Instant,
    stop: &OnceLock<Instant>,
) -> TestResult {
    let mut stream = EmbeddingExchange::new(stream, deadline, stop)?;
    let mut bytes = Vec::new();
    let header_end = loop {
        let mut next = [0_u8; 4096];
        let count = stream.read(&mut next)?;
        if count == 0 || bytes.len().saturating_add(count) > 65_536 {
            return Err("HTTP embedding request was truncated or oversized".into());
        }
        bytes.extend_from_slice(
            next.get(..count)
                .ok_or("HTTP header chunk exceeds buffer")?,
        );
        if let Some(position) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break position.checked_add(4).ok_or("HTTP header size overflow")?;
        }
    };
    let headers = std::str::from_utf8(bytes.get(..header_end).ok_or("HTTP header missing")?)?;
    require(
        headers.starts_with("POST /v1/embeddings "),
        "embedding request route differs",
    )?;
    let length = headers
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case("content-length")
                .then(|| value.trim())
        })
        .ok_or("embedding request has no Content-Length")?
        .parse::<usize>()?;
    let body_end = header_end
        .checked_add(length)
        .ok_or("HTTP embedding body size overflow")?;
    require(body_end <= 65_536, "HTTP embedding body exceeds limit")?;
    while bytes
        .len()
        .checked_sub(header_end)
        .ok_or("HTTP header exceeds request")?
        < length
    {
        let mut next = [0_u8; 4096];
        let count = stream.read(&mut next)?;
        if count == 0 || bytes.len().saturating_add(count) > 65_536 {
            return Err("HTTP embedding body was truncated or oversized".into());
        }
        bytes.extend_from_slice(next.get(..count).ok_or("HTTP body chunk exceeds buffer")?);
    }
    let body = bytes
        .get(header_end..body_end)
        .ok_or("HTTP embedding body missing")?;
    let body: serde_json::Value = serde_json::from_slice(body)?;
    require_equal(
        &body.get("model").and_then(serde_json::Value::as_str),
        &Some("test-model"),
        "embedding fixture model",
    )?;
    require_equal(
        &body.get("dimensions").and_then(serde_json::Value::as_u64),
        &Some(u64::try_from(fixture.dimension())?),
        "embedding fixture dimension",
    )?;
    let [input] = body
        .get("input")
        .and_then(serde_json::Value::as_array)
        .ok_or("embedding input was absent")?
        .as_slice()
    else {
        return Err("native Semantic must send one input per owner or query".into());
    };
    let input = input.as_str().ok_or("embedding input was not UTF-8 text")?;
    inputs
        .lock()
        .map_err(|error| format!("stub inputs poisoned: {error}"))?
        .push(input.to_owned());
    if matches!(fixture, EmbeddingFixture::HoldCancelledQuery) && input == "cancelledneedle" {
        return require(
            match stream.read(&mut [0_u8; 1]) {
                Ok(0) => true,
                Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => true,
                _ => false,
            },
            "cancelled provider attempt must close its HTTP connection",
        );
    }
    let response = serde_json::to_vec(&serde_json::json!({
        "data": [{"embedding": fixture.vector(input)?, "index": 0}]
    }))?;
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        response.len()
    )?;
    stream.write_all(&response)?;
    stream.flush()?;
    Ok(())
}

#[test]
fn embedding_exchange_uses_one_deadline_across_reads_and_writes() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let mut sender = TcpStream::connect(listener.local_addr()?)?;
    let (receiver, _) = listener.accept()?;
    let deadline = Instant::now()
        .checked_add(Duration::from_secs(3))
        .ok_or("exchange fixture deadline overflow")?;
    let stop = OnceLock::new();
    let mut exchange = EmbeddingExchange::new(receiver, deadline, &stop)?;
    let mut byte = [0_u8; 1];

    sender.write_all(b"abc")?;
    for expected in [b'a', b'b'] {
        exchange.read_exact(&mut byte)?;
        require_equal(&byte, &[expected], "fragmented exchange byte")?;
        require_equal(&exchange.deadline, &deadline, "exchange read deadline")?;
    }
    exchange.write_all(b"partial response")?;
    require_equal(&exchange.deadline, &deadline, "exchange write deadline")?;
    exchange.deadline = Instant::now();
    let error = exchange
        .read(&mut byte)
        .err()
        .ok_or("exchange read delivered a buffered byte after deadline")?;
    require_equal(&error.kind(), &std::io::ErrorKind::TimedOut, "expired read")?;
    let error = exchange
        .write(b"response")
        .err()
        .ok_or("exchange write accepted bytes after deadline")?;
    require_equal(
        &error.kind(),
        &std::io::ErrorKind::TimedOut,
        "exchange write after deadline",
    )?;
    Ok(())
}

#[test]
fn embedding_exchange_resolves_shutdown_and_timeout_in_event_order() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let _sender = TcpStream::connect(listener.local_addr()?)?;
    let (receiver, _) = listener.accept()?;
    let now = Instant::now();
    let deadline = now
        .checked_sub(Duration::from_secs(1))
        .ok_or("expired exchange deadline overflow")?;
    let before_deadline = deadline
        .checked_sub(Duration::from_secs(1))
        .ok_or("earlier exchange shutdown overflow")?;
    for (stopped_at, kind, cancelled) in [
        (before_deadline, std::io::ErrorKind::ConnectionAborted, true),
        (deadline, std::io::ErrorKind::TimedOut, false),
        (now, std::io::ErrorKind::TimedOut, false),
    ] {
        let stop = OnceLock::from(stopped_at);
        let exchange = EmbeddingExchange::new(receiver.try_clone()?, deadline, &stop);
        let error = exchange.err().ok_or("expired exchange admitted I/O")?;
        require_equal(&error.kind(), &kind, "exchange first terminal event")?;
        require_equal(
            &embedding_exchange_cancelled(&error),
            &cancelled,
            "only shutdown before the deadline can suppress this error",
        )?;
    }
    Ok(())
}

#[test]
fn embedding_exchange_caps_the_socket_timeout_during_stalled_read() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let _sender = TcpStream::connect(listener.local_addr()?)?;
    let (receiver, _) = listener.accept()?;
    let budget = Duration::from_secs(1);
    // Let the kernel account for timer rounding. The longer fallback keeps
    // the regression bounded even if the exchange leaves this option alone.
    receiver.set_read_timeout(Some(budget))?;
    let timeout_ceiling = receiver
        .read_timeout()?
        .ok_or("platform did not install the reference socket timeout")?;
    receiver.set_read_timeout(Some(Duration::from_secs(3)))?;
    let deadline = Instant::now()
        .checked_add(budget)
        .ok_or("short exchange fixture deadline overflow")?;
    let stop = OnceLock::new();
    let mut exchange = EmbeddingExchange::new(receiver, deadline, &stop)?;
    let error = exchange
        .read(&mut [0_u8; 1])
        .err()
        .ok_or("stalled exchange returned bytes or EOF")?;
    require(
        matches!(
            error.kind(),
            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
        ),
        format!("stalled exchange failed for another reason: {error}"),
    )?;
    let timeout = exchange
        .stream
        .read_timeout()?
        .ok_or("stalled read had no socket timeout")?;
    require(
        timeout <= timeout_ceiling,
        format!("socket timeout exceeded the exchange budget: {timeout:?}"),
    )
}

#[test]
fn embedding_stub_finish_reports_partial_http_request() -> TestResult {
    let stub = EmbeddingStub::start_ann_quality()?;
    let mut client = TcpStream::connect(stub.address)?;
    client.write_all(b"POST /v1/embeddings HTTP/1.1\r\n")?;
    stub.wait_for_active()?;
    let error = stub
        .finish()
        .err()
        .ok_or("healthy finish accepted an incomplete HTTP exchange")?;
    require(
        error.to_string().contains("HTTP stub failures"),
        format!("healthy finish lost the exchange failure: {error}"),
    )
}

#[test]
fn embedding_stub_finish_drains_accepted_complete_http_request() -> TestResult {
    let stub = EmbeddingStub::start()?;
    let mut client = TcpStream::connect(stub.address)?;
    client.write_all(b"POST /v1/embeddings HTTP/1.1\r\n")?;
    stub.wait_for_active()?;
    require(
        stub.observed_inputs()?.is_empty(),
        "partial request was recorded before healthy finish",
    )?;
    let active = Arc::clone(&stub.active);
    let finisher =
        thread::spawn(move || stub.finish_with_inputs().map_err(|error| error.to_string()));
    let client_result = (|| -> TestResult {
        let state = active
            .0
            .lock()
            .map_err(|error| format!("stub active socket poisoned: {error}"))?;
        let (state, _wait) = active
            .1
            .wait_timeout_while(state, Duration::from_secs(2), |state| !state.quiescing)
            .map_err(|error| format!("stub active socket poisoned: {error}"))?;
        require(state.quiescing, "HTTP stub did not enter healthy finish")?;
        drop(state);
        let body = br#"{"model":"test-model","dimensions":8,"input":["sample"]}"#;
        write!(client, "Content-Length: {}\r\n\r\n", body.len())?;
        client.write_all(body)?;
        client.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut response = String::new();
        let _read_bytes = client.read_to_string(&mut response)?;
        require(
            response.starts_with("HTTP/1.1 200 OK"),
            format!("accepted HTTP exchange did not complete: {response}"),
        )
    })();
    let finish_result = finisher
        .join()
        .map_err(|_panic| "HTTP stub finisher panicked")?;
    client_result?;
    require_equal(
        &finish_result?,
        &vec!["sample".to_owned()],
        "healthy finish inputs include the drained HTTP request",
    )
}

#[test]
fn embedding_stub_drop_interrupts_partial_http_request() -> TestResult {
    let stub = EmbeddingStub::start_ann_quality()?;
    let mut client = TcpStream::connect(stub.address)?;
    client.write_all(b"POST /v1/embeddings HTTP/1.1\r\n")?;
    stub.wait_for_active()?;
    let shutdown_started = Instant::now();
    drop(stub);
    require(
        shutdown_started.elapsed() < Duration::from_secs(1),
        "HTTP stub Drop waited for the exchange timeout",
    )?;
    Ok(())
}

impl Drop for Daemon {
    fn drop(&mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

fn workspace() -> WorkspaceKey {
    WorkspaceKey {
        tenant: TenantId([1; 16]),
        collection: CollectionId([2; 16]),
        worktree: WorktreeId([3; 16]),
        slot: SlotId([4; 16]),
    }
}

fn operation(sequence: u64) -> OperationKey {
    OperationKey {
        workspace: workspace(),
        epoch: 1,
        producer: ProducerId([5; 16]),
        stream: StreamId([6; 16]),
        stream_epoch: 1,
        sequence,
    }
}

/// Matches the `literal` descriptor of the serve config; the product
/// requires it beside every Text instance.
fn literal_spec() -> InstanceSpec {
    InstanceSpec {
        instance: IndexInstanceId([7; 16]),
        kind: IndexKind([8; 16]),
        group: PublicationGroupId([9; 16]),
        activation: GroupActivation::CoreRequired,
        input_domain: InputDomain::SourceLocal,
        schema: SchemaId([10; 16]),
        policy: Digest([11; 32]),
        format: StorageFormatId([12; 16]),
    }
}

fn file_spec() -> InstanceSpec {
    InstanceSpec {
        instance: IndexInstanceId([17; 16]),
        kind: IndexKind([18; 16]),
        group: PublicationGroupId([9; 16]),
        activation: GroupActivation::CoreRequired,
        input_domain: InputDomain::SourceLocal,
        schema: SchemaId([10; 16]),
        policy: Digest([21; 32]),
        format: StorageFormatId([19; 16]),
    }
}

fn text_spec() -> InstanceSpec {
    InstanceSpec {
        instance: IndexInstanceId([71; 16]),
        kind: IndexKind([72; 16]),
        group: PublicationGroupId([73; 16]),
        activation: GroupActivation::CoreRequired,
        input_domain: InputDomain::SourceLocal,
        schema: SchemaId([74; 16]),
        policy: TextRecipe::new(Digest([31; 32])).output_policy(),
        format: StorageFormatId([75; 16]),
    }
}

fn budget() -> RequestBudgetV1 {
    RequestBudgetV1::for_duration(Duration::from_secs(30))
}

fn native_cli(args: Vec<String>) -> TestResult<Vec<u8>> {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let exit = quanta_index_searchctl::run(args, &mut stdout, &mut stderr);
    if exit != std::process::ExitCode::SUCCESS {
        return Err(format!(
            "native CLI exited {exit:?}: {}",
            String::from_utf8_lossy(&stderr)
        )
        .into());
    }
    Ok(stdout)
}

fn published(outcome: &SubmitOutcome) -> TestResult<quanta_index_contract::index::ViewRef> {
    let SubmitOutcome::Terminal(OperationStatus::Published(view)) = outcome else {
        return Err(format!("expected published view, got {outcome:?}").into());
    };
    Ok(*view)
}

/// Settle one publish through the shared operation-protocol helper.
fn submit_and_settle(
    client: &NativeUdsClient,
    request: &UpdateRequest,
) -> TestResult<quanta_index_contract::index::ViewRef> {
    publication_settle::submit_and_settle(client, request, budget)
}

fn config(root: &Path, socket: &Path) -> serde_json::Value {
    let unit = serde_json::json!({
        "cpu_units": 1,
        "io_bytes": 67_108_864,
        "memory_bytes": 67_108_864,
        "provider_units": 0
    });
    let physical = native_physical_profile::profile();
    serde_json::json!({
        "version": 1,
        "state_root": root.to_string_lossy(),
        "socket_path": socket.to_string_lossy(),
        "work_limits": {"reads": 1_000_000, "writes": 1_000_000, "bytes": 536_870_912, "mutations": 1_000_000},
        "resources": {
            "catalog_writer_cache_kib": 8192,
            "process_rss_ceiling_bytes": null,
            "physical": {
                "inventory": {
                    "max_bytes": physical.inventory.max_bytes,
                    "max_files": physical.inventory.max_files,
                    "max_pending": physical.inventory.max_pending,
                    "max_entries": physical.inventory.max_entries,
                    "max_depth": physical.inventory.max_depth,
                    "max_pending_frames": physical.inventory.max_pending_frames
                },
                "max_reader_handles": physical.max_reader_handles,
                "max_tracked_entries": physical.max_tracked_entries,
                "max_process_roots": physical.max_process_roots,
                "global_max_sqlite_handles": physical.global_max_sqlite_handles,
                "maintenance_reserved_bytes": physical.maintenance_reserved_bytes,
                "maintenance_reserved_files": physical.maintenance_reserved_files
            },
            "scratch_reserved_bytes": 17_179_869_184_u64,
            "read_ticket_lease_ms": 30000,
            "execution": {
                "capacity": {"cpu_units": 4, "io_bytes": 268_435_456, "memory_bytes": 335_544_320, "provider_units": 0},
                "control": unit,
                "interactive": unit,
                "core": unit,
                "enrichment": unit
            }
        },
        "literal": {"kind": vec![8_u8; 16], "schema": vec![10_u8; 16], "format": vec![12_u8; 16]},
        "file_map": {"kind": vec![18_u8; 16], "schema": vec![10_u8; 16], "format": vec![19_u8; 16]},
        "text": {
            "descriptor": {"kind": vec![72_u8; 16], "schema": vec![74_u8; 16], "format": vec![75_u8; 16]},
            "admission_policy": vec![31_u8; 32],
            "bm25": {"k1": 1.2, "b": 0.75},
            "read_need": unit
        }
    })
}

fn config_with_reclaim(root: &Path, socket: &Path) -> TestResult<serde_json::Value> {
    let mut value = config(root, socket);
    for resource in ["cpu_units", "io_bytes", "memory_bytes"] {
        let capacity = value
            .pointer_mut(&format!("/resources/execution/capacity/{resource}"))
            .ok_or("missing capacity in native config fixture")?;
        *capacity = match resource {
            "cpu_units" => serde_json::json!(5),
            "memory_bytes" => serde_json::json!(402_653_184_u64),
            _ => serde_json::json!(335_544_320_u64),
        };
    }
    let object = value
        .as_object_mut()
        .ok_or("native config fixture object")?;
    let old = object.insert("maintenance".into(), serde_json::json!({
        "interval_ms": 20,
        "max_steps_per_round": 1,
        "wal_reclaim": {"trigger_bytes": 8_388_608, "min_interval_ms": 1_000},
        "child_limit": 32,
        "work_limits": {"reads": 1_000_000, "writes": 1_000_000, "bytes": 536_870_912, "mutations": 1_000_000},
        "round_timeout_ms": 2_000,
        "head_probe_every": 4
    }));
    require(old.is_none(), "maintenance fixture field already exists")?;
    Ok(value)
}

fn config_with_openai_semantic(root: &Path, socket: &Path) -> TestResult<serde_json::Value> {
    config_with_openai_semantic_dimension(root, socket, 8)
}

fn config_with_openai_semantic_dimension(
    root: &Path,
    socket: &Path,
    dimension: u32,
) -> TestResult<serde_json::Value> {
    let mut value = config(root, socket);
    set_fixture_json(
        &mut value,
        "/resources/execution/capacity/memory_bytes",
        serde_json::json!(335_544_320_u64),
    )?;
    set_fixture_json(
        &mut value,
        "/resources/execution/capacity/provider_units",
        serde_json::json!(2),
    )?;
    for class in ["interactive", "enrichment"] {
        set_fixture_json(
            &mut value,
            &format!("/resources/execution/{class}/provider_units"),
            serde_json::json!(1),
        )?;
    }
    let semantic = serde_json::json!({
        "scopes": [{"workspace": workspace(), "epoch": 1}],
        "descriptor": {"kind": vec![81_u8; 16], "schema": vec![82_u8; 16], "format": vec![83_u8; 16]},
        "provider": {
            "kind": "open_ai", "model": "test-model", "model_revision": "immutable-v1",
            "dimension": dimension, "api_key_env": "QIDX_NATIVE_TEST_API_KEY",
            "base_url": "https://api.openai.com", "max_batch": 8,
            "max_estimated_tokens_per_request": 1024, "max_retries": 0,
            "timeout_ms": 1000, "concurrency": 1, "max_response_bytes": 65_536,
            "egress": {
                "tenant_id": workspace().tenant, "endpoint": "https://api.openai.com/v1/embeddings",
                "region": "test-region", "retention": "test-retention", "profile": "native-semantic-test",
                "source_content_consent": true
            }
        },
        "max_source_bytes": 4096,
        "read": {"page_size": 8, "max_owners": 8, "max_query_bytes": 1024,
                 "need": {"cpu_units": 1, "io_bytes": 67_108_864,
                          "memory_bytes": 67_108_864, "provider_units": 1}}
    });
    let old = value
        .as_object_mut()
        .ok_or("native config fixture object")?
        .insert("semantic".into(), semantic);
    require(old.is_none(), "semantic fixture field already exists")?;
    Ok(value)
}

fn configure_semantic_endpoint(value: &mut serde_json::Value, base_url: &str) -> TestResult {
    set_fixture_json(
        value,
        "/semantic/provider/base_url",
        serde_json::json!(base_url),
    )?;
    set_fixture_json(
        value,
        "/semantic/provider/egress/endpoint",
        serde_json::json!(format!("{base_url}/v1/embeddings")),
    )
}

fn configure_openai_fixture_budget(
    value: &mut serde_json::Value,
    total_cost_micros_ceiling: u64,
) -> TestResult {
    let provider = value
        .pointer_mut("/semantic/provider")
        .and_then(serde_json::Value::as_object_mut)
        .ok_or("native OpenAI provider fixture must be an object")?;
    let _previous = provider.insert(
        "work_budget".into(),
        serde_json::json!({
            "inflight_requests_cap": 1,
            "inflight_bytes_cap": 65_536,
            "total_cost_micros_ceiling": total_cost_micros_ceiling,
            "retry_attempts_cap": 0,
            "openai_max_request_cost_micros": 1,
        }),
    );
    Ok(())
}

fn configure_owned_semantic(value: &mut serde_json::Value) -> TestResult {
    for (resource, capacity) in [
        ("cpu_units", 5_u64),
        ("io_bytes", 335_544_320),
        ("memory_bytes", 402_653_184),
    ] {
        set_fixture_json(
            value,
            &format!("/resources/execution/capacity/{resource}"),
            serde_json::json!(capacity),
        )?;
    }
    let owned_work = serde_json::json!({
        "scopes": [{"workspace": workspace(), "epoch": 1}],
        "batch_limit": 1, "max_in_flight": 1, "poll_interval_ms": 20,
        "dispatch_limits": {"reads": 1_000_000, "writes": 1_000_000,
                            "bytes": 536_870_912, "mutations": 1_000_000},
        "max_dispatches": 2, "total_timeout_ms": 10_000,
        "lease_ms": 2_000, "retry_backoff_ms": 100
    });
    let old = value
        .as_object_mut()
        .ok_or("native config fixture object")?
        .insert("owned_work".into(), owned_work);
    require(old.is_none(), "owned work fixture field already exists")
}

fn configure_effort(value: &mut serde_json::Value) -> TestResult {
    let effort = serde_json::json!({
        "thresholds": {
            "interactive_low_bps": 1000, "interactive_high_bps": 8000,
            "backlog_low": 1, "backlog_high": 100,
            "lag_low_ms": 10, "lag_high_ms": 1000,
            "memory_high_pressure_bytes": 1024,
            "memory_clear_bytes": 1_048_576
        },
        "stable_idle_ms": 1, "clear_dwell_ms": 1, "minimum_residence_ms": 0,
        "worker_lag_max_age_ms": 1000, "sample_ttl_ms": 1000,
        "interaction_source": "registered_foreground_publisher"
    });
    let old = value
        .as_object_mut()
        .ok_or("native config fixture object")?
        .insert("effort".into(), effort);
    require(old.is_none(), "effort fixture field already exists")
}

fn openai_semantic_spec(base_url: &str) -> TestResult<InstanceSpec> {
    openai_semantic_spec_dimension(base_url, 8)
}

fn openai_semantic_spec_dimension(base_url: &str, dimension: u32) -> TestResult<InstanceSpec> {
    let provider = OpenAiEmbeddingProvider::with_reqwest(
        OpenAiProviderConfig::new(
            "test-key".into(),
            "test-model".into(),
            "immutable-v1".into(),
            usize::try_from(dimension)?,
        )
        .with_base_url(base_url.into())
        .with_max_batch(8)
        .with_max_estimated_tokens_per_request(1024)
        .with_max_retries(0)
        .with_timeout(Duration::from_secs(1))
        .with_concurrency(1),
    )?;
    let bridge = TextEmbeddingBridge::new(L2UnitEmbeddingProvider::new(provider)?)?;
    let recipe = bridge.recipe(4096)?;
    Ok(semantic_fixture_spec(recipe.fingerprint()))
}

fn semantic_fixture_spec(policy: Digest) -> InstanceSpec {
    InstanceSpec {
        instance: IndexInstanceId([80; 16]),
        kind: IndexKind([81; 16]),
        group: PublicationGroupId([84; 16]),
        activation: GroupActivation::AsyncCoverage,
        input_domain: InputDomain::SourceLocal,
        schema: SchemaId([82; 16]),
        policy,
        format: StorageFormatId([83; 16]),
    }
}

fn expect_native_config_refusal(
    root: &Path,
    socket: &Path,
    path: &Path,
    expected: &str,
) -> TestResult {
    expect_native_config_refusal_with_binary(
        env!("CARGO_BIN_EXE_quanta-index-searchd-fixture"),
        root,
        socket,
        path,
        expected,
    )
}

fn expect_native_config_refusal_with_binary(
    binary: &str,
    root: &Path,
    socket: &Path,
    path: &Path,
    expected: &str,
) -> TestResult {
    let stderr_path = path.with_extension("stderr");
    let stderr_file = fs::File::create(&stderr_path)?;
    let mut daemon = Daemon(
        Command::new(binary)
            .arg("serve-native")
            .arg("--config")
            .arg(path)
            .env_remove("QIDX_NATIVE_INTENTIONALLY_MISSING_API_KEY_70491")
            .stdout(Stdio::null())
            .stderr(Stdio::from(stderr_file))
            .spawn()?,
        None,
    );
    let deadline = Instant::now()
        .checked_add(NATIVE_STARTUP_LIMIT)
        .ok_or("native config refusal deadline overflow")?;
    let status = loop {
        if let Some(status) = daemon.0.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            return Err(format!("invalid native config did not refuse: {expected}").into());
        }
        thread::sleep(Duration::from_millis(10));
    };
    require(!status.success(), "invalid native config was accepted")?;
    let stderr = String::from_utf8(stderr_prefix(&stderr_path)?)?;
    require(
        stderr.contains(expected),
        format!("native config refused for wrong reason: expected {expected:?}, got {stderr}"),
    )?;
    require(
        !root.exists() && !socket.exists(),
        "invalid native config created a state root or socket",
    )
}

fn native_object_file(root: &Path, reference: ObjectRef) -> TestResult<std::path::PathBuf> {
    let bytes = (reference.0).0;
    let mut name = String::with_capacity(64);
    for byte in bytes {
        std::fmt::Write::write_fmt(&mut name, format_args!("{byte:02x}"))?;
    }
    Ok(root
        .join("native-objects")
        .join("objects")
        .join(format!(
            "{:02x}",
            bytes.first().copied().unwrap_or_default()
        ))
        .join(name))
}

fn nextest_test_event(module_path: &str, case: &str) -> String {
    let package = env!("CARGO_PKG_NAME");
    match module_path.split_once("::") {
        Some((target, module)) => format!("{package}::{target}${module}::{case}"),
        None => format!("{package}::{module_path}${case}"),
    }
}

#[test]
fn product_daemon_serves_native_publish_query_and_reopen() -> TestResult {
    read_view_lifetime::check_product_daemon_publish_query_and_reopen(
        false,
        "p04-native-read-view.json",
        &nextest_test_event(
            module_path!(),
            "product_daemon_serves_native_publish_query_and_reopen",
        ),
    )
}

#[test]
fn product_daemon_applies_retention_config_preserves_current_query_and_reopens() -> TestResult {
    read_view_lifetime::check_product_daemon_publish_query_and_reopen(
        true,
        "p04-native-read-view-retention.json",
        &nextest_test_event(
            module_path!(),
            "product_daemon_applies_retention_config_preserves_current_query_and_reopens",
        ),
    )
}

fn inspect_native_source_scrub(
    config_path: &Path,
    paging: &[&str],
) -> TestResult<std::process::Output> {
    let digest = format!("{:x}", Sha256::digest(fs::read(config_path)?));
    Ok(Command::new(env!("CARGO_BIN_EXE_quanta-index-searchd"))
        .arg("inspect-native-source-scrub")
        .arg("--config")
        .arg(config_path)
        .arg("--config-digest")
        .arg(digest)
        .args(paging)
        .output()?)
}

#[test]
fn native_source_scrub_inspection_refuses_missing_or_leased_root_and_reports_no_schedule()
-> TestResult {
    let temp = tempfile::tempdir()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    let root = temp.path().join("state");
    let socket = temp.path().join("native.sock");
    let config_path = temp.path().join("native-inspect.json");
    let configuration = serde_json::to_vec(&config(&root, &socket))?;
    fs::write(&config_path, &configuration)?;

    let missing = inspect_native_source_scrub(&config_path, &[])?;
    assert_eq!(missing.status.code(), Some(70));
    assert!(missing.stdout.is_empty());
    assert!(!root.exists());

    let daemon = Daemon::start(&config_path, &socket)?;
    let leased = inspect_native_source_scrub(&config_path, &[])?;
    assert_eq!(leased.status.code(), Some(70));
    assert!(leased.stdout.is_empty());
    daemon.stop()?;

    let catalog = quanta_index_catalog::catalog_dir(&root);
    let catalog_files = || -> TestResult<std::collections::BTreeMap<_, _>> {
        fs::read_dir(&catalog)?
            .map(|entry| {
                let entry = entry?;
                let bytes = entry
                    .file_type()?
                    .is_file()
                    .then(|| fs::read(entry.path()))
                    .transpose()?;
                Ok((entry.file_name(), bytes))
            })
            .collect()
    };
    let before = catalog_files()?;
    assert!(
        before
            .get(std::ffi::OsStr::new(
                quanta_index_catalog::CATALOG_FILE_NAME
            ))
            .is_some_and(Option::is_some)
    );
    let offline = inspect_native_source_scrub(&config_path, &[])?;
    require(
        offline.status.success(),
        String::from_utf8_lossy(&offline.stderr).into_owned(),
    )?;
    let expected_hash = Digest(Sha256::digest(&configuration).into());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&offline.stdout)?,
        serde_json::json!({
            "version": 1,
            "config_sha256": expected_hash,
            "configured": false,
            "schedule": null,
            "roster": null,
            "roster_work_limited": false
        })
    );
    assert_eq!(catalog_files()?, before);
    Ok(())
}

#[test]
fn native_source_scrub_continues_when_roster_capture_exceeds_work_limits() -> TestResult {
    use rusqlite::{Connection, OpenFlags};

    let temp = tempfile::tempdir()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    let root = temp.path().join("state");
    let socket = temp.path().join("native.sock");
    let config_path = temp.path().join("native-source-scrub-budget.json");
    let mut configuration = config_with_reclaim(&root, &socket)?;
    fs::write(&config_path, serde_json::to_vec(&configuration)?)?;
    let daemon = Daemon::start(&config_path, &socket)?;
    let client = NativeUdsClient::new(socket.clone());
    for slot in 20..32 {
        let response = client.request(
            NativeIndexRequest::CreateWorkspace {
                workspace: WorkspaceKey {
                    slot: SlotId([slot; 16]),
                    ..workspace()
                },
                epoch: 1,
            },
            &budget(),
        )?;
        assert!(matches!(response, NativeIndexResponse::Created(_)));
    }
    daemon.stop()?;

    configuration["source_scrub"] = serde_json::json!({
        "round_interval_ms": 20,
        "rescan_interval_ms": 2500,
        "round_timeout_ms": 2000,
        "work_limits": configuration["work_limits"],
        "page_limit": 32
    });
    let db = quanta_index_catalog::catalog_dir(&root).join(quanta_index_catalog::CATALOG_FILE_NAME);
    let wait_for_completed = |daemon: &mut Daemon, cycles: u64| -> TestResult {
        let reader = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        reader.busy_timeout(Duration::from_millis(100))?;
        let deadline = daemon_phase_deadline(NATIVE_STARTUP_LIMIT, None)?;
        loop {
            let installed: bool = reader.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='native_source_scrub_progress_v1')",
                [],
                |row| row.get(0),
            )?;
            if installed {
                let (payload, complete): (Vec<u8>, u32) = reader.query_row(
                    "SELECT s.payload, (SELECT COUNT(*) FROM native_source_scrub_progress_v1 WHERE complete=1)
                     FROM native_source_scrub_schedule_v1 s WHERE s.id=1",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )?;
                let schedule: quanta_index_catalog::NativeSourceScrubSchedule =
                    serde_json::from_slice(&payload)?;
                if schedule.completed_cycles >= cycles
                    && complete == 12
                    && matches!(
                        schedule.position,
                        quanta_index_catalog::NativeSourceScrubSchedulePosition::Waiting { .. }
                    )
                {
                    return Ok(());
                }
            }
            if Instant::now() >= deadline || daemon.0.try_wait()?.is_some() {
                return Err(format!("Source scrub did not finish cycle {cycles}").into());
            }
            thread::sleep(Duration::from_millis(10));
        }
    };
    let inspect = || -> TestResult<serde_json::Value> {
        let output = inspect_native_source_scrub(&config_path, &[])?;
        require(
            output.status.success(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )?;
        Ok(serde_json::from_slice(&output.stdout)?)
    };

    fs::write(&config_path, serde_json::to_vec(&configuration)?)?;
    let mut funded = Daemon::start(&config_path, &socket)?;
    wait_for_completed(&mut funded, 1)?;
    funded.stop()?;
    assert_eq!(inspect()?["roster"]["total"], 12);

    // Eight writes fund the normal per-view audit, but neither the frozen
    // capture nor pruning the previous 12-entry roster in one transaction.
    configuration["source_scrub"]["work_limits"]["writes"] = serde_json::json!(8);
    fs::write(&config_path, serde_json::to_vec(&configuration)?)?;
    let mut limited = Daemon::start(&config_path, &socket)?;
    wait_for_completed(&mut limited, 3)?;
    limited.stop()?;
    let observed = inspect()?;
    assert!(observed["roster"].is_null());
    assert_eq!(observed["roster_work_limited"], true);
    let reader = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let old_roster: bool = reader.query_row(
        "SELECT EXISTS(SELECT 1 FROM native_source_scrub_roster_cycle_v1 WHERE cycle=0)",
        [],
        |row| row.get(0),
    )?;
    assert!(!old_roster);
    Ok(())
}

fn inspect_frozen_roster_with_small_read_budget(
    config_path: &Path,
    mut configuration: serde_json::Value,
) -> TestResult {
    let high = inspect_native_source_scrub(config_path, &["--scrub-limit", "95"])?;
    require(
        high.status.success(),
        String::from_utf8_lossy(&high.stderr).into_owned(),
    )?;
    let high: serde_json::Value = serde_json::from_slice(&high.stdout)?;
    assert_eq!(high["roster"]["total"], 96);
    assert_eq!(high["roster"]["entries"].as_array().map(Vec::len), Some(95));
    let after = serde_json::to_string(&high["roster"]["next_after"])?;
    assert_ne!(after, "null");

    // StateRoot admission has platform-dependent reads. Choose a budget that
    // funds the admitted first page plus bounded page work, below a full prefix.
    let mut upper = configuration["work_limits"]["reads"]
        .as_u64()
        .ok_or("missing read budget")?;
    let mut lower = 1;
    while lower < upper {
        let probe = lower + (upper - lower) / 2;
        configuration["work_limits"]["reads"] = serde_json::json!(probe);
        fs::write(config_path, serde_json::to_vec(&configuration)?)?;
        if inspect_native_source_scrub(config_path, &["--scrub-limit", "1"])?
            .status
            .success()
        {
            upper = probe;
        } else {
            lower = probe + 1;
        }
    }
    let reads = lower + 48;
    configuration["work_limits"]["reads"] = serde_json::json!(reads);
    fs::write(config_path, serde_json::to_vec(&configuration)?)?;
    let first = inspect_native_source_scrub(config_path, &["--scrub-limit", "1"])?;
    require(
        first.status.success(),
        format!(
            "first page at {reads} reads: {}",
            String::from_utf8_lossy(&first.stderr)
        ),
    )?;
    let first: serde_json::Value = serde_json::from_slice(&first.stdout)?;
    let middle_after = serde_json::to_string(&first["roster"]["next_after"])?;
    let middle = inspect_native_source_scrub(
        config_path,
        &["--scrub-limit", "1", "--scrub-after", &middle_after],
    )?;
    require(
        middle.status.success(),
        format!(
            "middle page at {reads} reads: {}",
            String::from_utf8_lossy(&middle.stderr)
        ),
    )?;
    let middle: serde_json::Value = serde_json::from_slice(&middle.stdout)?;
    assert!(!middle["roster"]["next_after"].is_null());

    // The penultimate anchor leaves one row at EOF for every legal page size.
    let mut expected = high["roster"]["entries"]
        .as_array()
        .ok_or("missing high-budget roster entries")?
        .clone();
    for limit in ["1", "128", "1"] {
        let last = inspect_native_source_scrub(
            config_path,
            &["--scrub-limit", limit, "--scrub-after", &after],
        )?;
        require(
            last.status.success(),
            format!(
                "EOF at {reads} reads with limit {limit}: {}",
                String::from_utf8_lossy(&last.stderr)
            ),
        )?;
        let last: serde_json::Value = serde_json::from_slice(&last.stdout)?;
        assert_eq!(last["roster"]["total"], 96);
        assert_eq!(last["roster"]["entries"].as_array().map(Vec::len), Some(1));
        assert!(last["roster"]["next_after"].is_null());
        if expected.len() == 95 {
            expected.push(last["roster"]["entries"][0].clone());
        }
        assert_eq!(last["roster"]["entries"][0], expected[95]);
    }
    let mut cursor = None::<String>;
    let mut observed = Vec::new();
    for _ in 0..6 {
        let mut flags = vec!["--scrub-limit", "16"];
        if let Some(after) = cursor.as_deref() {
            flags.extend(["--scrub-after", after]);
        }
        let page = inspect_native_source_scrub(config_path, &flags)?;
        require(
            page.status.success(),
            String::from_utf8_lossy(&page.stderr).into_owned(),
        )?;
        let page: serde_json::Value = serde_json::from_slice(&page.stdout)?;
        let entries = page["roster"]["entries"]
            .as_array()
            .ok_or("missing roster page")?;
        assert_eq!(entries.len(), 16);
        observed.extend(entries.iter().cloned());
        cursor = (!page["roster"]["next_after"].is_null())
            .then(|| serde_json::to_string(&page["roster"]["next_after"]))
            .transpose()?;
    }
    assert!(cursor.is_none());
    assert_eq!(observed, expected);
    Ok(())
}

fn restore_legacy_roster_fixture(db: &Path) -> TestResult {
    let mut connection = rusqlite::Connection::open(db)?;
    assert!(connection.set_db_config(
        rusqlite::config::DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE,
        true,
    )?);
    let tx = connection.transaction()?;
    let (total, settled): (i64, i64) = tx.query_row(
        "SELECT total,settled FROM native_source_scrub_roster_cycle_v1 WHERE cycle=0",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let mut hasher = Sha256::new();
    hasher.update(b"qidx.native.source-scrub-roster-header.v1");
    hasher.update(serde_json::to_vec(&(0_u64, 0_i64, total, settled))?);
    let checksum = hasher.finalize();
    assert_eq!(
        tx.execute(
            "UPDATE native_source_scrub_roster_cycle_v1 SET row_digest=?1 WHERE cycle=0",
            [checksum.as_slice()],
        )?,
        1
    );
    tx.execute_batch(
        "DROP TRIGGER native_source_scrub_roster_membership_insert_v1;
         DROP TRIGGER native_source_scrub_roster_membership_update_v1;
         DROP TRIGGER native_source_scrub_roster_membership_delete_v1;
         DROP TABLE native_source_scrub_roster_membership_v1;",
    )?;
    tx.commit()?;
    Ok(())
}

fn qualify_legacy_roster_on_daemon_restart(
    db: &Path,
    config_path: &Path,
    socket: &Path,
    expected_completed: u64,
) -> TestResult {
    let mut daemon = Daemon::start(config_path, socket).map_err(|error| -> Box<dyn Error> {
        format!("legacy roster startup after {expected_completed} completed cycles: {error}").into()
    })?;
    let reader =
        rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    reader.busy_timeout(Duration::from_millis(100))?;
    let deadline = daemon_phase_deadline(NATIVE_STARTUP_LIMIT, None)?;
    loop {
        let installed: bool = reader.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='native_source_scrub_roster_membership_v1' AND type='table')",
            [],
            |row| row.get(0),
        )?;
        if installed {
            let total: i64 = reader.query_row(
                "SELECT total FROM native_source_scrub_roster_membership_v1 WHERE cycle=0",
                [],
                |row| row.get(0),
            )?;
            assert_eq!(total, 96);
            break;
        }
        if Instant::now() >= deadline || daemon.0.try_wait()?.is_some() {
            return Err(format!("legacy roster qualification did not reach EOF after {expected_completed} completed cycles").into());
        }
        thread::sleep(Duration::from_millis(5));
    }
    daemon.stop()?;
    let payload: Vec<u8> = reader.query_row(
        "SELECT payload FROM native_source_scrub_schedule_v1 WHERE id=1",
        [],
        |row| row.get(0),
    )?;
    let schedule: quanta_index_catalog::NativeSourceScrubSchedule =
        serde_json::from_slice(&payload)?;
    assert_eq!(schedule.completed_cycles, expected_completed);
    Ok(())
}

#[test]
fn native_source_scrub_finishes_frozen_roster_under_lower_read_budget_after_restart() -> TestResult
{
    use quanta_index_catalog::{
        NativeSourceScrubRosterStateV1, NativeSourceScrubSchedule,
        NativeSourceScrubSchedulePosition, SqliteCatalog,
    };
    use rusqlite::{Connection, OpenFlags};

    const VIEWS: u64 = 96;
    const TURN_READS: u64 = 64;
    const FULL_ROSTER_AUDIT_LIMIT: Duration = Duration::from_secs(120);
    let temp = tempfile::tempdir()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    let root = temp.path().join("state");
    let socket = temp.path().join("native.sock");
    let config_path = temp.path().join("native-source-scrub-frozen-budget.json");
    let mut configuration = config_with_reclaim(&root, &socket)?;
    fs::write(&config_path, serde_json::to_vec(&configuration)?)?;
    let daemon = Daemon::start(&config_path, &socket)
        .map_err(|error| -> Box<dyn Error> { format!("seed daemon startup: {error}").into() })?;
    let client = NativeUdsClient::new(socket.clone());
    for slot in 20_u8..116 {
        let response = client.request(
            NativeIndexRequest::CreateWorkspace {
                workspace: WorkspaceKey {
                    slot: SlotId([slot; 16]),
                    ..workspace()
                },
                epoch: 1,
            },
            &budget(),
        )?;
        assert!(matches!(response, NativeIndexResponse::Created(_)));
    }
    daemon.stop()?;

    let db = quanta_index_catalog::catalog_dir(&root).join(quanta_index_catalog::CATALOG_FILE_NAME);
    let frozen = NativeSourceScrubSchedule {
        completed_cycles: 0,
        unresolved_views: 0,
        last_cycle_unresolved_views: 0,
        position: NativeSourceScrubSchedulePosition::Scanning {
            scope: None,
            after_sequence: None,
            active: None,
        },
    };
    {
        let catalog = SqliteCatalog::open(&root, Duration::from_millis(100))?;
        let limits = WorkLimits {
            reads: 1_000_000,
            writes: 1_000_000,
            bytes: 536_870_912,
            mutations: 1_000_000,
        };
        let mut work = WorkBudget::with_request(limits, budget());
        catalog.compare_exchange_source_scrub_schedule(None, frozen, &mut work)?;
        let mut work = WorkBudget::with_request(limits, budget());
        catalog.ensure_source_scrub_roster(frozen, &mut work)?;
        assert_eq!(
            catalog.source_scrub_roster_state(0, &mut work)?,
            Some(NativeSourceScrubRosterStateV1::Frozen)
        );
    }
    let reader = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    reader.busy_timeout(Duration::from_millis(100))?;
    let total: i64 = reader.query_row(
        "SELECT total FROM native_source_scrub_roster_cycle_v1 WHERE cycle=0",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(u64::try_from(total)?, VIEWS);
    drop(reader);
    inspect_frozen_roster_with_small_read_budget(&config_path, configuration.clone())?;
    configuration["source_scrub"] = serde_json::json!({
        "round_interval_ms": 20,
        "rescan_interval_ms": 60_000,
        "round_timeout_ms": 2_000,
        "work_limits": {
            "reads": TURN_READS,
            "writes": 1_000_000,
            "bytes": 536_870_912,
            "mutations": 1_000_000
        },
        "page_limit": 1
    });
    fs::write(&config_path, serde_json::to_vec(&configuration)?)?;
    restore_legacy_roster_fixture(&db)?;
    qualify_legacy_roster_on_daemon_restart(&db, &config_path, &socket, 0)?;
    inspect_frozen_roster_with_small_read_budget(&config_path, configuration.clone())?;
    fs::write(&config_path, serde_json::to_vec(&configuration)?)?;
    let mut limited = Daemon::start(&config_path, &socket).map_err(|error| -> Box<dyn Error> {
        format!("lowered-read daemon startup: {error}").into()
    })?;
    let reader = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    reader.busy_timeout(Duration::from_millis(100))?;
    let has_partial_verification = || -> rusqlite::Result<bool> {
        let cursor_schema: bool = reader.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='native_source_scrub_roster_verification_v1')",
            [],
            |row| row.get(0),
        )?;
        if cursor_schema {
            reader.query_row(
                "SELECT EXISTS(SELECT 1 FROM native_source_scrub_roster_verification_v1 WHERE singleton=1 AND cycle=0)",
                [],
                |row| row.get(0),
            )
        } else {
            Ok(false)
        }
    };
    // The daemon must audit and settle every view before it can validate the
    // roster. Give the traversal its own bound and then measure cursor creation.
    let audit_deadline = daemon_phase_deadline(FULL_ROSTER_AUDIT_LIMIT, None)?;
    let mut verification_deadline = None;
    loop {
        let (total, settled): (i64, i64) = reader.query_row(
            "SELECT total, settled FROM native_source_scrub_roster_cycle_v1 WHERE cycle=0",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        assert_eq!(u64::try_from(total)?, VIEWS);
        if has_partial_verification()? {
            break;
        }
        if settled == total && verification_deadline.is_none() {
            verification_deadline = Some(daemon_phase_deadline(NATIVE_STARTUP_LIMIT, None)?);
        }
        let status = limited.0.try_wait()?;
        if status.is_some() || Instant::now() >= verification_deadline.unwrap_or(audit_deadline) {
            let payload: Vec<u8> = reader.query_row(
                "SELECT payload FROM native_source_scrub_schedule_v1 WHERE id=1",
                [],
                |row| row.get(0),
            )?;
            let schedule: NativeSourceScrubSchedule = serde_json::from_slice(&payload)?;
            let mut stderr = String::new();
            let _stderr_bytes = limited
                .stderr_reader()?
                .take(8192)
                .read_to_string(&mut stderr)?;
            return Err(format!(
                "Source scrub did not persist a partial Frozen-roster validation page \
                 (settled {settled}/{total}, daemon {status:?}, schedule {schedule:?}): {stderr}"
            )
            .into());
        }
        thread::sleep(Duration::from_millis(5));
    }
    limited.stop()?;
    assert!(
        has_partial_verification()?,
        "verification cursor lost before restart"
    );
    drop(reader);
    let catalog = SqliteCatalog::open(&root, Duration::from_millis(100))?;
    let mut work = WorkBudget::with_request(
        WorkLimits {
            reads: 1_000_000,
            writes: 1_000_000,
            bytes: 536_870_912,
            mutations: 1_000_000,
        },
        budget(),
    );
    let persisted = catalog
        .source_scrub_schedule(&mut work)?
        .ok_or("missing Source scrub schedule")?;
    assert_eq!(persisted.completed_cycles, 0);
    assert!(matches!(
        persisted.position,
        NativeSourceScrubSchedulePosition::Scanning { .. }
    ));
    drop(catalog);

    let mut resumed = Daemon::start(&config_path, &socket)
        .map_err(|error| -> Box<dyn Error> { format!("resumed daemon startup: {error}").into() })?;
    let reader = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    reader.busy_timeout(Duration::from_millis(100))?;
    let deadline = daemon_phase_deadline(NATIVE_STARTUP_LIMIT, None)?;
    loop {
        let payload: Vec<u8> = reader.query_row(
            "SELECT payload FROM native_source_scrub_schedule_v1 WHERE id=1",
            [],
            |row| row.get(0),
        )?;
        let state: NativeSourceScrubSchedule = serde_json::from_slice(&payload)?;
        if state.completed_cycles >= 1
            && state.last_cycle_unresolved_views == 0
            && matches!(
                state.position,
                NativeSourceScrubSchedulePosition::Waiting { .. }
            )
        {
            break;
        }
        if Instant::now() >= deadline || resumed.0.try_wait()?.is_some() {
            return Err(
                format!("Source scrub did not finish paged Frozen roster: {state:?}").into(),
            );
        }
        thread::sleep(Duration::from_millis(10));
    }
    resumed.stop()?;
    drop(reader);
    restore_legacy_roster_fixture(&db)?;
    qualify_legacy_roster_on_daemon_restart(&db, &config_path, &socket, 1)?;
    inspect_frozen_roster_with_small_read_budget(&config_path, configuration)?;
    Ok(())
}

#[test]
fn native_daemon_resumes_scheduled_source_scrub_after_restart() -> TestResult {
    use quanta_index_catalog::SqliteCatalog;
    use rusqlite::{Connection, OpenFlags};

    let temp = tempfile::tempdir()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    let root = temp.path().join("state");
    let socket = temp.path().join("native.sock");
    let config_path = temp.path().join("native-source-scrub.json");
    let mut configuration = config_with_reclaim(&root, &socket)?;
    configuration["source_scrub"] = serde_json::json!({
        "round_interval_ms": 20,
        "rescan_interval_ms": 1500,
        "round_timeout_ms": 2000,
        "work_limits": configuration["work_limits"],
        "page_limit": 1
    });
    fs::write(&config_path, serde_json::to_vec(&configuration)?)?;
    let mut daemon = Daemon::start(&config_path, &socket)?;
    let client = NativeUdsClient::new(socket.clone());
    let create = |workspace| -> TestResult<_> {
        let NativeIndexResponse::Created(view) = client.request(
            NativeIndexRequest::CreateWorkspace {
                workspace,
                epoch: 1,
            },
            &budget(),
        )?
        else {
            return Err("expected Source scrub test workspace".into());
        };
        Ok(view)
    };
    let first = create(workspace())?;
    let second = create(WorkspaceKey {
        // The canonical Catalog key sorts this scope after the damaged one.
        slot: SlotId([5; 16]),
        ..workspace()
    })?;

    let ingress = client.begin_input(operation(1), &budget())?;
    let profile = client.stage_profile(
        ingress,
        IndexProfile {
            instances: vec![literal_spec(), text_spec()],
        },
        &budget(),
    )?;
    let configured = submit_and_settle(
        &client,
        &UpdateRequest {
            operation: operation(1),
            expected_view: first,
            kind: UpdateKind::Reconfigure { profile },
        },
    )?;
    let (damaged, _) =
        read_view_lifetime::publish_text(&client, configured, 1, 1, None, "one.rs", "first")?;
    let (head, _) =
        read_view_lifetime::publish_text(&client, damaged, 2, 2, None, "two.rs", "second")?;
    let selected_root = client
        .read_view(ViewSelection::Exact(damaged), &budget())?
        .source
        .owners
        .0
        .ok_or("missing Source owner map")?;
    let object = native_object_file(&root, selected_root)?;

    let db = root
        .join("catalog")
        .join(quanta_index_catalog::CATALOG_FILE_NAME);
    let wait_for_cycle = |daemon: &mut Daemon,
                          minimum_cycles: u64,
                          expected_count: u32,
                          unresolved_views: u64|
     -> TestResult {
        let reader = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        reader.busy_timeout(Duration::from_millis(100))?;
        let deadline = daemon_phase_deadline(NATIVE_STARTUP_LIMIT, None)?;
        loop {
            let installed: bool = reader.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='native_source_scrub_attempt_v1')",
                [],
                |row| row.get(0),
            )?;
            let mut observed = String::from("per-view progress schema is absent");
            if installed {
                // Observe a complete cycle and the durable per-view receipts
                // from the same SQLite snapshot.
                let (payload, complete): (Vec<u8>, u32) = reader.query_row(
                    "SELECT s.payload,
                        (SELECT COUNT(*) FROM native_source_scrub_attempt_v1 a
                         JOIN native_source_scrub_progress_v1 p USING(workspace,epoch,sequence)
                         WHERE p.complete=1)
                     FROM native_source_scrub_schedule_v1 s WHERE s.id=1",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )?;
                let schedule: quanta_index_catalog::NativeSourceScrubSchedule =
                    serde_json::from_slice(&payload)?;
                if complete == expected_count
                    && schedule.completed_cycles >= minimum_cycles
                    && schedule.last_cycle_unresolved_views == unresolved_views
                    && matches!(
                        schedule.position,
                        quanta_index_catalog::NativeSourceScrubSchedulePosition::Waiting { .. }
                    )
                {
                    return Ok(());
                }
                observed = format!("completed={complete}; schedule={schedule:?}");
            }
            let terminal = daemon.0.try_wait()?;
            if Instant::now() >= deadline || terminal.is_some() {
                let mut stderr = String::new();
                let _read = daemon
                    .stderr_reader()?
                    .take(8192)
                    .read_to_string(&mut stderr)?;
                return Err(format!(
                    "scheduled scrub did not complete cycle {minimum_cycles} with {expected_count} audited and {unresolved_views} unresolved views; {observed}; exit={terminal:?}; stderr={stderr}"
                ).into());
            }
            thread::sleep(Duration::from_millis(10));
        }
    };
    let read_state = || -> TestResult<_> {
        let catalog = SqliteCatalog::open(&root, Duration::from_millis(100))?;
        let limits = WorkLimits {
            reads: 1_000_000,
            writes: 1_000_000,
            bytes: 512 * 1024 * 1024,
            mutations: 1_000_000,
        };
        let mut work = WorkBudget::with_request(limits, budget());
        let state = catalog
            .source_scrub_schedule(&mut work)?
            .ok_or("missing durable Source scrub schedule")?;
        let state_for = |view, work: &mut WorkBudget| -> TestResult<_> {
            let (generation, _) = catalog
                .source_body_scrub_progress_state(view, work)?
                .ok_or("missing durable view progress")?;
            Ok(generation)
        };
        Ok((
            state,
            [
                state_for(first, &mut work)?,
                state_for(configured, &mut work)?,
                state_for(head, &mut work)?,
                state_for(second, &mut work)?,
            ],
        ))
    };

    wait_for_cycle(&mut daemon, 2, 5, 0)?;
    daemon.stop()?;
    let (before, generation) = read_state()?;
    require(
        before.completed_cycles > 0,
        "scheduled Source scrub finished no cycle",
    )?;

    let mut corrupt = fs::read(&object)?;
    *corrupt.last_mut().ok_or("empty stored Source owner map")? ^= 1;
    let permissions = fs::metadata(&object)?.permissions();
    let mut replacement =
        tempfile::NamedTempFile::new_in(object.parent().ok_or("no object directory")?)?;
    replacement.write_all(&corrupt)?;
    replacement.as_file().set_permissions(permissions)?;
    let _installed = replacement.persist(&object)?;

    let mut restarted = Daemon::start(&config_path, &socket)?;
    // The daemon can stop on either side of the next cycle's opening.
    // Two completions guarantee a full post-restart round for every view.
    let expected_cycle = before
        .completed_cycles
        .checked_add(2)
        .ok_or("Source scrub cycle overflow")?;
    wait_for_cycle(&mut restarted, expected_cycle, 4, 1)?;
    restarted.stop()?;
    let (after, newer) = read_state()?;
    require(
        after.completed_cycles >= expected_cycle
            && after.last_cycle_unresolved_views == 1
            && newer
                .into_iter()
                .zip(generation)
                .all(|(new, old)| new > old),
        "scheduled Source scrub lost its durable cycle or selected generation",
    )?;
    let read_page = |flags: &[&str]| -> TestResult<serde_json::Value> {
        let inspection = inspect_native_source_scrub(&config_path, flags)?;
        require(
            inspection.status.success(),
            String::from_utf8_lossy(&inspection.stderr).into_owned(),
        )?;
        let observed: serde_json::Value = serde_json::from_slice(&inspection.stdout)?;
        assert_eq!(observed["configured"], true);
        assert_eq!(observed["schedule"], serde_json::to_value(after)?);
        assert_eq!(observed["roster_work_limited"], false);
        assert_eq!(observed["roster"]["cycle"], after.completed_cycles - 1);
        assert_eq!(observed["roster"]["total"], 5);
        Ok(observed["roster"].clone())
    };
    let first_page = read_page(&["--scrub-limit", "2"])?;
    let cursor = first_page["next_after"].to_string();
    let last_page = read_page(&["--scrub-after", &cursor])?;
    let first_entries = first_page["entries"]
        .as_array()
        .ok_or("missing first page")?;
    let last_entries = last_page["entries"].as_array().ok_or("missing last page")?;
    assert_eq!(first_entries.len(), 2);
    assert_eq!(last_entries.len(), 3);
    for (entry, (view, outcome)) in first_entries.iter().chain(last_entries).zip([
        (first, "audited"),
        (configured, "audited"),
        (damaged, "unresolved"),
        (head, "audited"),
        (second, "audited"),
    ]) {
        assert_eq!(entry["view"], serde_json::to_value(view)?);
        assert_eq!(entry["outcome"], outcome);
        assert!(
            entry["terminal_unix_ms"]
                .as_u64()
                .is_some_and(|time| time > 0)
        );
    }
    assert!(last_page["next_after"].is_null());
    let stale = serde_json::to_string(&(
        after.completed_cycles,
        configured.workspace,
        configured.epoch,
        configured.sequence,
    ))?;
    let refused = inspect_native_source_scrub(&config_path, &["--scrub-after", &stale])?;
    assert_eq!(refused.status.code(), Some(70));
    assert!(refused.stdout.is_empty());
    Ok(())
}

#[test]
fn product_native_process_rss_ceiling_refuses_before_input_creation() -> TestResult {
    let temp = tempfile::tempdir()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    let root = temp.path().join("state");
    let socket = temp.path().join("native.sock");
    let config_path = temp.path().join("native-rss-ceiling.json");
    let mut configuration = config(&root, &socket);
    set_fixture_json(
        &mut configuration,
        "/resources/process_rss_ceiling_bytes",
        serde_json::json!(1),
    )?;
    fs::write(&config_path, serde_json::to_vec(&configuration)?)?;

    let daemon = Daemon::start(&config_path, &socket)?;
    let client = NativeUdsClient::new(&socket);
    let created = client.request(
        NativeIndexRequest::CreateWorkspace {
            workspace: workspace(),
            epoch: 1,
        },
        &budget(),
    )?;
    require(
        matches!(created, NativeIndexResponse::Created(_)),
        "product RSS fixture did not create its workspace",
    )?;
    let publication = operation(91);
    let refused = client.begin_input(publication, &budget());
    require(
        matches!(&refused, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::ProcessRssCeilingExceeded
                && error.message.contains("PROCESS_RSS_CEILING_EXCEEDED")),
        format!("product RSS ceiling did not return its typed refusal: {refused:?}"),
    )?;
    require_equal(
        &client.status(publication, &budget())?,
        &OperationStatus::Unknown,
        "product RSS refusal must not create an input",
    )?;
    daemon.stop()
}

#[test]
fn product_native_process_rss_ceiling_refuses_zero_before_state_creation() -> TestResult {
    let temp = tempfile::tempdir()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    let root = temp.path().join("state");
    let socket = temp.path().join("native.sock");
    let config_path = temp.path().join("native-zero-rss-ceiling.json");
    let mut configuration = config(&root, &socket);
    set_fixture_json(
        &mut configuration,
        "/resources/process_rss_ceiling_bytes",
        serde_json::json!(0),
    )?;
    fs::write(&config_path, serde_json::to_vec(&configuration)?)?;
    expect_native_config_refusal(
        &root,
        &socket,
        &config_path,
        "native process RSS ceiling must be positive when configured",
    )
}

#[test]
fn product_native_shared_socket_preserves_private_state_and_kernel_peer_admission() -> TestResult {
    let state = tempfile::tempdir()?;
    fs::set_permissions(state.path(), fs::Permissions::from_mode(0o700))?;
    let peers = tempfile::tempdir()?;
    fs::set_permissions(peers.path(), fs::Permissions::from_mode(0o711))?;
    let root = state.path().join("state");
    let socket = peers.path().join("native.sock");
    let config_path = state.path().join("native-shared.json");
    let mut configuration = config(&root, &socket);
    let observer_uid = if fs::metadata(state.path())?.uid() == 65534 {
        65533
    } else {
        65534
    };
    configuration["socket_access"] = serde_json::json!(format!("shared:uid={observer_uid}"));
    fs::write(&config_path, serde_json::to_vec(&configuration)?)?;
    let daemon = Daemon::start(&config_path, &socket)?;
    require_equal(
        &(fs::metadata(&socket)?.mode() & 0o777),
        &0o666,
        "explicit shared socket mode",
    )?;
    require_equal(
        &(fs::metadata(&root)?.mode() & 0o777),
        &0o700,
        "shared endpoint must preserve private state root",
    )?;
    // The owner is admitted using actual kernel peer credentials even though
    // only the additional observer UID appears in the configured allow-list.
    // Acceptance by that different UID requires its own OS process proof.
    let client = NativeUdsClient::new(socket.clone());
    let NativeIndexResponse::Created(view) = client.request(
        NativeIndexRequest::CreateWorkspace {
            workspace: workspace(),
            epoch: 1,
        },
        &budget(),
    )?
    else {
        return Err("shared Native endpoint did not admit its actual owner".into());
    };
    require_equal(
        &client
            .read_view(ViewSelection::Exact(view), &budget())?
            .identity,
        &view,
        "shared endpoint selected view",
    )?;
    daemon.stop()?;
    require(!socket.exists(), "shared endpoint remained after drain")?;
    let daemon = Daemon::start(&config_path, &socket)?;
    require_equal(
        &client
            .read_view(ViewSelection::Exact(view), &budget())?
            .identity,
        &view,
        "shared endpoint exact view after process reopen",
    )?;
    daemon.stop()
}

#[test]
fn product_daemon_refuses_ambiguous_commands_before_state_access() -> TestResult {
    let temp = tempfile::tempdir()?;
    let source = temp.path().join("uncreated-source");
    let destination = temp.path().join("uncreated-destination");
    for commands in [
        ["backup-state", "restore-state"],
        ["restore-state", "backup-state"],
        ["serve", "backup-state"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_quanta-index-searchd"))
            .args(commands)
            .arg("--source")
            .arg(&source)
            .arg("--destination")
            .arg(&destination)
            .output()?;
        require_equal(&output.status.code(), &Some(70), "ambiguous command exit")?;
        let stderr = String::from_utf8(output.stderr)?;
        require(
            stderr.contains("only one subcommand may be specified"),
            format!("wrong refusal phase: {stderr}"),
        )?;
        require(
            output.stdout.is_empty(),
            "ambiguous command emitted an offline receipt",
        )?;
        require(
            !source.exists() && !destination.exists(),
            "ambiguous command accessed state paths",
        )?;
    }
    Ok(())
}

#[test]
fn native_only_daemon_refuses_legacy_offline_commands_without_mutating_roots() -> TestResult {
    native_boot::require_native_only_legacy_offline_refusal(Path::new(env!(
        "CARGO_BIN_EXE_quanta-index-searchd"
    )))
}

#[test]
fn product_daemon_owns_openai_semantic_materialization_query_scope_and_reopen() -> TestResult {
    let temp = tempfile::tempdir()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    let root = temp.path().join("state");
    let socket = temp.path().join("native.sock");
    let config_path = temp.path().join("native-semantic.json");
    let stub = EmbeddingStub::start()?;
    let base_url = stub.base_url();
    let mut configuration = config_with_openai_semantic(&root, &socket)?;
    configure_semantic_endpoint(&mut configuration, &base_url)?;
    configure_owned_semantic(&mut configuration)?;
    configure_effort(&mut configuration)?;
    // Clear dwell outlives any single signal sample; short repeated queries
    // must accumulate only contiguous observations from the service clock.
    set_fixture_json(
        &mut configuration,
        "/effort/clear_dwell_ms",
        serde_json::json!(1200),
    )?;
    set_fixture_json(
        &mut configuration,
        "/effort/minimum_residence_ms",
        serde_json::json!(1200),
    )?;
    fs::write(&config_path, serde_json::to_vec(&configuration)?)?;
    let semantic = openai_semantic_spec(&base_url)?;
    let daemon = Daemon::start_with_api_key(&config_path, &socket, Some("test-key"))?;
    let client = NativeUdsClient::new(socket.clone());
    let NativeIndexResponse::Created(genesis) = client.request(
        NativeIndexRequest::CreateWorkspace {
            workspace: workspace(),
            epoch: 1,
        },
        &budget(),
    )?
    else {
        return Err("native Semantic workspace creation failed".into());
    };
    let ingress = client.begin_input(operation(1), &budget())?;
    let profile = client.stage_profile(
        ingress,
        IndexProfile {
            instances: vec![literal_spec(), text_spec(), semantic.clone()],
        },
        &budget(),
    )?;
    let configured = published(&client.submit(
        UpdateRequest {
            operation: operation(1),
            expected_view: genesis,
            kind: UpdateKind::Reconfigure { profile },
        },
        &budget(),
    )?)?;
    let key = operation(2);
    let ingress = client.begin_input(key, &budget())?;
    let sources = client.stage_sources(
        ingress,
        vec![
            SourceInput {
                path: "semantic.rs".into(),
                bytes: b"needle needle".to_vec(),
                text: SourceTextAdmission::Utf8 {
                    policy: Digest([31; 32]),
                },
                language: None,
            },
            SourceInput {
                path: "semantic-second.rs".into(),
                bytes: b"needle needle".to_vec(),
                text: SourceTextAdmission::Utf8 {
                    policy: Digest([31; 32]),
                },
                language: None,
            },
        ],
        &budget(),
    )?;
    let [source, second_source] = sources.as_slice() else {
        return Err("native Semantic source staging failed".into());
    };
    let before = client.read_view(ViewSelection::Exact(configured), &budget())?;
    let owner = OwnerKey {
        producer: key.producer,
        stable_id: StableOwnerId([1; 16]),
    };
    let second_owner = OwnerKey {
        producer: key.producer,
        stable_id: StableOwnerId([2; 16]),
    };
    let owners = client.stage_mutations(
        ingress,
        [
            OwnerMutation {
                owner,
                expected: None,
                next: Some(*source),
            },
            OwnerMutation {
                owner: second_owner,
                expected: None,
                next: Some(*second_source),
            },
        ],
        &budget(),
    )?;
    let mut transition = SourceTransition {
        expected_source: before.source,
        owners,
        events: Vec::new(),
    };
    transition.events.push(SourceEvent {
        producer: key.producer,
        stream: key.stream,
        stream_epoch: key.stream_epoch,
        predecessor: 0,
        sequence: 1,
        payload: transition.owner_digest()?,
    });
    let source_view = published(&client.submit(
        UpdateRequest {
            operation: key,
            expected_view: configured,
            kind: UpdateKind::SourceAdvance(transition),
        },
        &budget(),
    )?)?;
    let query = SemanticQueryRequest {
        query_text: "needle".into(),
        constraints: QueryConstraintSetV1::unconstrained(),
        generation: None,
        generation_selector: None,
        lexical_scope: None,
        top_k: 1,
    };
    let deadline = Instant::now()
        .checked_add(Duration::from_secs(15))
        .ok_or("native Semantic materialization deadline overflow")?;
    let mut last_pending = String::from("no post-source view observed");
    let (materialized, ranked) = loop {
        let latest = client.read_view(
            ViewSelection::Latest {
                workspace: workspace(),
                epoch: 1,
            },
            &budget(),
        )?;
        if latest.identity.sequence > source_view.sequence {
            match client.search_semantic(
                ViewSelection::Exact(latest.identity),
                semantic.instance,
                query.clone(),
                &budget(),
            ) {
                Ok(ranked)
                    if ranked.coverage.status == CoverageStatus::Complete
                        && ranked.hits.len() == 1 =>
                {
                    break (latest.identity, ranked);
                }
                Ok(ranked) => {
                    last_pending = format!(
                        "view={:?} coverage={:?} hits={} scanned={}",
                        latest.identity,
                        ranked.coverage.status,
                        ranked.hits.len(),
                        ranked.scanned_owners
                    );
                }
                Err(error) => {
                    return Err(format!(
                        "native Semantic query failed during materialization: {error:?}; last={last_pending}"
                    )
                    .into());
                }
            }
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "product owned pump did not materialize Semantic result: {last_pending}"
            )
            .into());
        }
        thread::sleep(Duration::from_millis(20));
    };
    require_equal(&ranked.view, &materialized, "materialized Semantic view")?;
    require_equal(&ranked.instance, &semantic.instance, "Semantic instance")?;
    let hit = ranked.hits.first().ok_or("Semantic hit missing")?;
    require_equal(&hit.owner, &owner, "Semantic owner identity")?;
    require_equal(
        &hit.vector_id,
        &b"whole-file".to_vec(),
        "Semantic vector identity",
    )?;
    require_equal(&hit.score.get(), &1.0, "Semantic cosine")?;
    require_equal(&ranked.scanned_owners, &2, "Semantic scanned owners")?;
    require_equal(&ranked.skipped_stale, &0, "Semantic stale owners")?;
    require(
        ranked.exhaustive,
        "Semantic fixture must have exhaustive recall",
    )?;
    let calls = stub.observed_inputs()?;
    require(
        calls.iter().any(|input| input == "needle needle")
            && calls.iter().any(|input| input == "needle"),
        format!("source/query did not use the configured provider: {calls:?}"),
    )?;
    let calls_before_tokenless = calls.len();
    let mut tokenless = query.clone();
    tokenless.query_text = "...".into();
    require(
        matches!(
            client.search_semantic(
                ViewSelection::Exact(materialized),
                semantic.instance,
                tokenless,
                &budget(),
            ),
            Err(NativeUdsError::Refused(_))
        ),
        "tokenless Semantic query reached a successful provider result",
    )?;
    require_equal(
        &stub.observed_inputs()?.len(),
        &calls_before_tokenless,
        "tokenless Semantic query provider calls",
    )?;

    let text_query = TextQueryRequest {
        syntax: TextQuerySyntax::Native,
        query_text: "needle".into(),
        constraints: QueryConstraintSetV1::unconstrained(),
        generation: None,
        generation_selector: None,
        top_k: 1,
        cursor: None,
    };
    let mut scoped_query = query.clone();
    scoped_query.lexical_scope = Some(text_query.clone());
    let scoped = client
        .search_semantic(
            ViewSelection::Exact(materialized),
            semantic.instance,
            scoped_query.clone(),
            &budget(),
        )
        .map_err(|error| format!("lexical-scoped Semantic query: {error:?}"))?;
    require_equal(&scoped.view, &materialized, "lexical scope selected view")?;
    require_equal(&scoped.hits.len(), &1, "lexical scope hit count")?;
    require_equal(
        &scoped.hits.first().ok_or("scoped hit")?.owner,
        &owner,
        "lexical scope owner",
    )?;
    require(
        scoped.exhaustive,
        "finite lexical universe was not exhausted",
    )?;
    // `count:1` caps returned Text rows, while both durable owners remain
    // matches. Semantic must validate against the planned result limit.
    let mut bounded_text = text_query.clone();
    bounded_text.query_text = "needle count:1".into();
    bounded_text.top_k = 2;
    let bounded_fast = client.search_text(
        ViewSelection::Exact(materialized),
        text_spec().instance,
        bounded_text.clone(),
        &budget(),
    )?;
    require_equal(&bounded_fast.matched, &2, "bounded Text match universe")?;
    require_equal(&bounded_fast.hits.len(), &1, "bounded Text returned rows")?;
    let mut bounded_semantic = query.clone();
    bounded_semantic.top_k = 2;
    bounded_semantic.lexical_scope = Some(bounded_text);
    let bounded = client.search_semantic(
        ViewSelection::Exact(materialized),
        semantic.instance,
        bounded_semantic,
        &budget(),
    )?;
    require_equal(&bounded.hits.len(), &1, "bounded Semantic hit count")?;
    require_equal(
        &bounded.scanned_owners,
        &1,
        "bounded Semantic scanned owners",
    )?;
    require_equal(
        &bounded.hits.first().ok_or("bounded scoped hit")?.owner,
        &owner,
        "bounded Semantic owner",
    )?;
    require(
        bounded.exhaustive,
        "bounded lexical universe was not exhausted",
    )?;
    let calls_before_empty_scope = stub.observed_inputs()?.len();
    let mut empty_scope = scoped_query.clone();
    empty_scope
        .lexical_scope
        .as_mut()
        .ok_or("scope missing")?
        .query_text = "absentscope".into();
    let empty = client.search_semantic(
        ViewSelection::Exact(materialized),
        semantic.instance,
        empty_scope,
        &budget(),
    )?;
    require(
        empty.hits.is_empty() && empty.exhaustive,
        "empty lexical universe widened",
    )?;
    require_equal(
        &stub.observed_inputs()?.len(),
        &calls_before_empty_scope,
        "empty scope provider calls",
    )?;
    let mut tokenless_scope = scoped_query.clone();
    tokenless_scope.query_text = "...".into();
    tokenless_scope
        .lexical_scope
        .as_mut()
        .ok_or("scope missing")?
        .query_text = "absentscope".into();
    require(
        matches!(
            client.search_semantic(
                ViewSelection::Exact(materialized),
                semantic.instance,
                tokenless_scope,
                &budget(),
            ),
            Err(NativeUdsError::Refused(_))
        ),
        "empty scope bypassed semantic input admission",
    )?;
    require_equal(
        &stub.observed_inputs()?.len(),
        &calls_before_empty_scope,
        "tokenless empty scope provider calls",
    )?;
    let mut mismatched_scope = scoped_query.clone();
    mismatched_scope.constraints.repo_relative_path_exact = Some(
        quanta_index_contract::ExactRepoRelativePathV1::new("different.rs")?,
    );
    require(
        matches!(
            client.search_semantic(
                ViewSelection::Exact(materialized),
                semantic.instance,
                mismatched_scope,
                &budget(),
            ),
            Err(NativeUdsError::Refused(_))
        ),
        "mismatched lexical constraints succeeded",
    )?;
    require_equal(
        &stub.observed_inputs()?.len(),
        &calls_before_empty_scope,
        "mismatched scope provider calls",
    )?;
    let mut stages = Vec::new();
    let deep_done = client
        .query_effort_stream(
            NativeEffortStreamQuery {
                selection: ViewSelection::Exact(materialized),
                text_instance: text_spec().instance,
                semantic_instance: semantic.instance,
                text_query: text_query.clone(),
                semantic_query: query.clone(),
                preference: NativeEffortPreference::Deep,
                overlay: None,
            },
            &budget(),
            &mut |stage| {
                stages.push(match stage {
                    NativeEffortStreamStage::Fast(_) => 1_u8,
                    NativeEffortStreamStage::Deep(_) => 2_u8,
                    NativeEffortStreamStage::OverlayFast(_)
                    | NativeEffortStreamStage::OverlayDeep(_) => {
                        return Err(NativeUdsError::Protocol(
                            "durable product query returned overlay stage".into(),
                        ));
                    }
                });
                Ok(())
            },
        )
        .map_err(|error| format!("explicit Deep query: {error:?}"))?;
    require_equal(&stages, &vec![1, 2], "product explicit Deep stream stages")?;
    require(
        deep_done.deep_delivered,
        "product explicit Deep was not delivered",
    )?;

    let calls_before_auto = stub.observed_inputs()?.len();
    stages.clear();
    let auto_done = client.query_effort_stream(
        NativeEffortStreamQuery {
            selection: ViewSelection::Exact(materialized),
            text_instance: text_spec().instance,
            semantic_instance: semantic.instance,
            text_query: text_query.clone(),
            semantic_query: query.clone(),
            preference: NativeEffortPreference::Auto,
            overlay: None,
        },
        &budget(),
        &mut |stage| {
            stages.push(match stage {
                NativeEffortStreamStage::Fast(_) => 1_u8,
                NativeEffortStreamStage::Deep(_) => 2_u8,
                NativeEffortStreamStage::OverlayFast(_)
                | NativeEffortStreamStage::OverlayDeep(_) => {
                    return Err(NativeUdsError::Protocol(
                        "durable product query returned overlay stage".into(),
                    ));
                }
            });
            Ok(())
        },
    )?;
    require_equal(&stages, &vec![1], "product Auto without IDE activity")?;
    require(
        !auto_done.deep_delivered,
        "Auto inferred idle time without an activity source",
    )?;
    require_equal(
        &stub.observed_inputs()?.len(),
        &calls_before_auto,
        "Auto without IDE activity provider calls",
    )?;
    let live = LivePublisher::begin(&client, Duration::from_secs(10))?;
    let publisher = live.id();
    // A second publisher is refused while the first is live (it renews after).
    live.refused(
        client.begin_interaction_publisher(Duration::from_secs(10), &budget()),
        NativeIndexErrorCode::Conflict,
    )
    .map_err(|cause| format!("a second foreground publisher replaced the live session: {cause}"))?;
    live.activity()?;
    // Sequence 1 is already consumed by the renewal above: a replay, not a lapse.
    live.refused(
        client.report_interaction_activity(publisher, 1, &budget()),
        NativeIndexErrorCode::Conflict,
    )
    .map_err(|cause| format!("replayed activity sequence was accepted: {cause}"))?;
    require_equal(
        &stub.observed_inputs()?.len(),
        &calls_before_auto,
        "foreground telemetry performed provider IO",
    )?;
    let auto_deadline = Instant::now()
        .checked_add(Duration::from_secs(8))
        .ok_or("product Auto refinement deadline overflow")?;
    loop {
        live.renew()?;
        stages.clear();
        let completed = client.query_effort_stream(
            NativeEffortStreamQuery {
                selection: ViewSelection::Exact(materialized),
                text_instance: text_spec().instance,
                semantic_instance: semantic.instance,
                text_query: text_query.clone(),
                semantic_query: query.clone(),
                preference: NativeEffortPreference::Auto,
                overlay: None,
            },
            &budget(),
            &mut |stage| {
                stages.push(match stage {
                    NativeEffortStreamStage::Fast(_) => 1_u8,
                    NativeEffortStreamStage::Deep(_) => 2_u8,
                    NativeEffortStreamStage::OverlayFast(_)
                    | NativeEffortStreamStage::OverlayDeep(_) => {
                        return Err(NativeUdsError::Protocol(
                            "durable product query returned overlay stage".into(),
                        ));
                    }
                });
                Ok(())
            },
        )?;
        require_equal(&completed.view, &materialized, "product Auto pinned view")?;
        if completed.deep_delivered {
            require_equal(&stages, &vec![1, 2], "product Auto Fast then Deep")?;
            break;
        }
        require_equal(&stages, &vec![1], "product Auto before clear dwell")?;
        if Instant::now() >= auto_deadline {
            return Err(format!(
                "product Auto never refined across short requests: {:?}",
                completed.reason
            )
            .into());
        }
        thread::sleep(Duration::from_millis(30));
    }
    let expected_auto_calls = calls_before_auto
        .checked_add(1)
        .ok_or("product Auto call counter overflow")?;
    require_equal(
        &stub.observed_inputs()?.len(),
        &expected_auto_calls,
        "product Auto performed exactly one optional provider request",
    )?;
    let calls_after_auto = stub.observed_inputs()?.len();
    live.end()?;
    stages.clear();
    let ended = client.query_effort_stream(
        NativeEffortStreamQuery {
            selection: ViewSelection::Exact(materialized),
            text_instance: text_spec().instance,
            semantic_instance: semantic.instance,
            text_query,
            semantic_query: query.clone(),
            preference: NativeEffortPreference::Auto,
            overlay: None,
        },
        &budget(),
        &mut |stage| {
            stages.push(match stage {
                NativeEffortStreamStage::Fast(_) => 1_u8,
                NativeEffortStreamStage::Deep(_) => 2_u8,
                NativeEffortStreamStage::OverlayFast(_)
                | NativeEffortStreamStage::OverlayDeep(_) => {
                    return Err(NativeUdsError::Protocol(
                        "durable product query returned overlay stage".into(),
                    ));
                }
            });
            Ok(())
        },
    )?;
    require(
        !ended.deep_delivered,
        "ended foreground session retained Auto Deep",
    )?;
    require_equal(&stages, &vec![1], "product Auto after foreground End")?;
    require_equal(
        &stub.observed_inputs()?.len(),
        &calls_after_auto,
        "ended Auto provider calls",
    )?;
    // A fresh sequence after End is refused because of that End event.
    require(
        live.activity().is_err_and(|cause| {
            matches!(cause.downcast_ref::<NativeUdsError>(),
                Some(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::Conflict)
        }),
        "ended publisher activity revived the session",
    )?;
    let expiring = client.begin_interaction_publisher(Duration::from_millis(20), &budget())?;
    require(
        expiring != publisher,
        "server reused a foreground publisher identity",
    )?;
    thread::sleep(Duration::from_millis(100));
    require(
        matches!(client.renew_interaction_publisher(expiring, 1, &budget()),
            Err(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::Conflict),
        "expired foreground publisher renewed its idle observation",
    )?;
    require_equal(
        &stub.observed_inputs()?.len(),
        &calls_after_auto,
        "foreground telemetry performed provider IO",
    )?;

    let outside = WorkspaceKey {
        slot: SlotId([9; 16]),
        ..workspace()
    };
    let NativeIndexResponse::Created(outside_genesis) = client.request(
        NativeIndexRequest::CreateWorkspace {
            workspace: outside,
            epoch: 1,
        },
        &budget(),
    )?
    else {
        return Err("outside workspace creation failed".into());
    };
    let outside_operation = OperationKey {
        workspace: outside,
        ..operation(10)
    };
    let outside_ingress = client.begin_input(outside_operation, &budget())?;
    let outside_profile = client.stage_profile(
        outside_ingress,
        IndexProfile {
            instances: vec![literal_spec(), text_spec(), semantic.clone()],
        },
        &budget(),
    )?;
    let calls_before = stub.observed_inputs()?.len();
    let outside_outcome = client.submit(
        UpdateRequest {
            operation: outside_operation,
            expected_view: outside_genesis,
            kind: UpdateKind::Reconfigure {
                profile: outside_profile,
            },
        },
        &budget(),
    )?;
    require(
        matches!(
            outside_outcome,
            SubmitOutcome::Terminal(OperationStatus::Refused(Refusal::InvalidInput))
        ),
        "unauthorized Semantic scope was published",
    )?;
    let outside_latest = client.read_view(
        ViewSelection::Latest {
            workspace: outside,
            epoch: 1,
        },
        &budget(),
    )?;
    require_equal(
        &outside_latest.identity,
        &outside_genesis,
        "unauthorized Semantic configuration changed the published view",
    )?;
    require_equal(
        &stub.observed_inputs()?.len(),
        &calls_before,
        "unauthorized scope provider calls",
    )?;
    daemon.stop()?;

    let reopened = Daemon::start_with_api_key(&config_path, &socket, Some("test-key"))?;
    let restored = NativeUdsClient::new(socket);
    require(
        matches!(restored.report_interaction_activity(publisher, 5, &budget()),
            Err(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::Conflict),
        "reopened process accepted an old foreground session",
    )?;
    let after = restored.search_semantic(
        ViewSelection::Exact(materialized),
        semantic.instance,
        query,
        &budget(),
    )?;
    require_equal(&after.hits.len(), &1, "reopened Semantic hits")?;
    let reopened_hit = after.hits.first().ok_or("reopened Semantic hit missing")?;
    require_equal(&reopened_hit.owner, &owner, "reopened Semantic owner")?;
    require_equal(
        &reopened_hit.vector_id,
        &b"whole-file".to_vec(),
        "reopened Semantic vector identity",
    )?;
    let scoped_after = restored.search_semantic(
        ViewSelection::Exact(materialized),
        semantic.instance,
        scoped_query,
        &budget(),
    )?;
    require_equal(
        &scoped_after.view,
        &materialized,
        "reopened lexical scope view",
    )?;
    require_equal(&scoped_after.hits.len(), &1, "reopened lexical scope count")?;
    require_equal(
        &scoped_after
            .hits
            .first()
            .ok_or("reopened scoped hit")?
            .owner,
        &owner,
        "reopened lexical scope owner",
    )?;
    require(
        scoped_after.exhaustive,
        "reopened lexical universe not exhausted",
    )?;
    reopened.stop()?;
    stub.finish()?;
    Ok(())
}

#[test]
fn product_daemon_automatically_reclaims_discarded_input_and_recovers_retained_ingress()
-> TestResult {
    let temp = tempfile::tempdir()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    let root = temp.path().join("state");
    let socket = temp.path().join("native.sock");
    let config_path = temp.path().join("native-reclaim.json");
    fs::write(
        &config_path,
        serde_json::to_vec(&config_with_reclaim(&root, &socket)?)?,
    )?;
    let daemon = Daemon::start(&config_path, &socket)?;
    let client = NativeUdsClient::new(socket.clone());
    let created = client.request(
        NativeIndexRequest::CreateWorkspace {
            workspace: workspace(),
            epoch: 1,
        },
        &budget(),
    )?;
    require(
        matches!(created, NativeIndexResponse::Created(_)),
        "native genesis failed",
    )?;
    let removed_body = b"process discarded source";
    let removed_ingress = client.begin_input(operation(801), &budget())?;
    let removed_record = client.stage_source(
        removed_ingress,
        "removed.rs".into(),
        removed_body,
        SourceTextAdmission::Excluded,
        &budget(),
    )?;
    let kept_body = b"process retained source";
    let kept_ingress = client.begin_input(operation(802), &budget())?;
    let kept_record = client.stage_source(
        kept_ingress,
        "kept.rs".into(),
        kept_body,
        SourceTextAdmission::Excluded,
        &budget(),
    )?;
    let identity = FileObjectStore::open(temp.path().join("identity-objects"))?;
    let limits = WorkLimits {
        reads: 1_000_000,
        writes: 1_000_000,
        bytes: 536_870_912,
        mutations: 1_000_000,
    };
    let removed_content = identity
        .identify(
            removed_body,
            &[],
            &mut WorkBudget::with_request(limits, budget()),
        )?
        .reference;
    let kept_content = identity
        .identify(
            kept_body,
            &[],
            &mut WorkBudget::with_request(limits, budget()),
        )?
        .reference;
    let removed_record_file = native_object_file(&root, removed_record)?;
    let removed_content_file = native_object_file(&root, removed_content)?;
    let kept_record_file = native_object_file(&root, kept_record)?;
    let kept_content_file = native_object_file(&root, kept_content)?;
    for path in [
        &removed_record_file,
        &removed_content_file,
        &kept_record_file,
        &kept_content_file,
    ] {
        require(
            path.is_file(),
            format!("staged object absent: {}", path.display()),
        )?;
    }
    client.discard_input(removed_ingress, &budget())?;
    let deadline = Instant::now()
        .checked_add(Duration::from_secs(8))
        .ok_or("deadline overflow")?;
    while (removed_record_file.exists() || removed_content_file.exists())
        && Instant::now() < deadline
    {
        thread::sleep(Duration::from_millis(20));
    }
    require(
        !removed_record_file.exists(),
        "process GC retained discarded record",
    )?;
    require(
        !removed_content_file.exists(),
        "process GC retained discarded body",
    )?;
    require(
        kept_record_file.is_file(),
        "process GC deleted retained record",
    )?;
    require(
        kept_content_file.is_file(),
        "process GC deleted retained body",
    )?;
    daemon.stop()?;

    let reopened = Daemon::start(&config_path, &socket)?;
    let restored = NativeUdsClient::new(socket);
    require(kept_record_file.is_file(), "reopen lost retained record")?;
    require(kept_content_file.is_file(), "reopen lost retained body")?;
    restored.discard_input(kept_ingress, &budget())?;
    let deadline = Instant::now()
        .checked_add(Duration::from_secs(8))
        .ok_or("deadline overflow")?;
    while (kept_record_file.exists() || kept_content_file.exists()) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
    }
    require(
        !kept_record_file.exists(),
        "reopen GC retained discarded record",
    )?;
    require(
        !kept_content_file.exists(),
        "reopen GC retained discarded body",
    )?;
    reopened.stop()
}

#[test]
fn native_reclaim_config_refuses_invalid_policy_and_capacity_before_state_creation() -> TestResult {
    let temp = tempfile::tempdir()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    for case in [
        "zero_interval",
        "too_many_steps",
        "low_work",
        "missing_control_floor",
        "zero_wal_trigger",
        "zero_wal_interval",
        "unfunded_wal_trigger",
    ] {
        let root = temp.path().join(format!("state-{case}"));
        let socket = temp.path().join(format!("socket-{case}.sock"));
        let mut value = config_with_reclaim(&root, &socket)?;
        match case {
            "zero_interval" => {
                set_fixture_json(&mut value, "/maintenance/interval_ms", serde_json::json!(0))?;
            }
            "too_many_steps" => set_fixture_json(
                &mut value,
                "/maintenance/max_steps_per_round",
                serde_json::json!(9),
            )?,
            "low_work" => set_fixture_json(
                &mut value,
                "/maintenance/work_limits/bytes",
                serde_json::json!(1),
            )?,
            "zero_wal_trigger" => set_fixture_json(
                &mut value,
                "/maintenance/wal_reclaim/trigger_bytes",
                serde_json::json!(0),
            )?,
            "zero_wal_interval" => set_fixture_json(
                &mut value,
                "/maintenance/wal_reclaim/min_interval_ms",
                serde_json::json!(0),
            )?,
            "unfunded_wal_trigger" => set_fixture_json(
                &mut value,
                "/maintenance/wal_reclaim/trigger_bytes",
                serde_json::json!(16_777_217),
            )?,
            "missing_control_floor" => {
                set_fixture_json(
                    &mut value,
                    "/resources/execution/capacity/cpu_units",
                    serde_json::json!(4),
                )?;
                set_fixture_json(
                    &mut value,
                    "/resources/execution/capacity/io_bytes",
                    serde_json::json!(268_435_456_u64),
                )?;
                set_fixture_json(
                    &mut value,
                    "/resources/execution/capacity/memory_bytes",
                    serde_json::json!(268_435_456_u64),
                )?;
            }
            _ => return Err("unknown maintenance config refusal case".into()),
        }
        let path = temp.path().join(format!("config-{case}.json"));
        fs::write(&path, serde_json::to_vec(&value)?)?;
        let stderr_path = temp.path().join(format!("stderr-{case}.log"));
        let stderr_file = fs::File::create(&stderr_path)?;
        let mut daemon = Daemon(
            Command::new(env!("CARGO_BIN_EXE_quanta-index-searchd-fixture"))
                .arg("serve-native")
                .arg("--config")
                .arg(&path)
                .stdout(Stdio::null())
                .stderr(Stdio::from(stderr_file))
                .spawn()?,
            None,
        );
        let deadline = Instant::now()
            .checked_add(NATIVE_STARTUP_LIMIT)
            .ok_or("native maintenance refusal deadline overflow")?;
        let status = loop {
            if let Some(status) = daemon.0.try_wait()? {
                break status;
            }
            if Instant::now() >= deadline {
                let stderr_bytes = stderr_prefix(&stderr_path)?;
                return Err(format!(
                    "{case} did not refuse native maintenance config within thirty seconds: {}",
                    String::from_utf8_lossy(&stderr_bytes)
                )
                .into());
            }
            thread::sleep(Duration::from_millis(10));
        };
        require(!status.success(), format!("{case} accepted"))?;
        let expected = match case {
            "zero_interval" => "native reclaim interval must be 10ms..=60s",
            "too_many_steps" => "native reclaim round must contain 1..=8 steps",
            "low_work" => "native reclaim WorkLimits are below the bounded round allowance",
            "missing_control_floor" => "native protected floors exceed service capacity",
            "zero_wal_trigger" | "unfunded_wal_trigger" => {
                "native WAL reclaim trigger must be positive and fit the existing IO allowance"
            }
            "zero_wal_interval" => "native WAL reclaim interval must be positive",
            _ => return Err("unknown maintenance config refusal case".into()),
        };
        let stderr_bytes = stderr_prefix(&stderr_path)?;
        let stderr = String::from_utf8_lossy(&stderr_bytes);
        require(
            stderr.contains(expected),
            format!("{case} failed for the wrong reason: {stderr}"),
        )?;
        require(!root.exists(), format!("{case} created state root"))?;
        require(!socket.exists(), format!("{case} created socket"))?;
    }
    Ok(())
}

#[test]
fn native_config_refuses_semantic_without_a_configured_provider() -> TestResult {
    let temp = tempfile::tempdir()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    let root = temp.path().join("state");
    let socket = temp.path().join("native.sock");
    let mut value = config_with_openai_semantic(&root, &socket)?;
    let semantic = value
        .pointer_mut("/semantic")
        .and_then(serde_json::Value::as_object_mut)
        .ok_or("native Semantic fixture must be a JSON object")?;
    let _removed = semantic
        .remove("provider")
        .ok_or("native Semantic provider fixture is absent")?;
    let config_path = temp.path().join("missing-semantic-provider.json");
    fs::write(&config_path, serde_json::to_vec(&value)?)?;
    expect_native_config_refusal(&root, &socket, &config_path, "missing field `provider`")
}

#[test]
fn native_config_refuses_a_text_member_outside_the_product_text_kind() -> TestResult {
    let temp = tempfile::tempdir()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    let root = temp.path().join("state");
    let socket = temp.path().join("native.sock");
    let mut value = config(&root, &socket);
    *value
        .pointer_mut("/text/descriptor/kind")
        .ok_or("native Text descriptor fixture is absent")? = serde_json::json!(vec![73_u8; 16]);
    let config_path = temp.path().join("foreign-text-kind.json");
    fs::write(&config_path, serde_json::to_vec(&value)?)?;
    expect_native_config_refusal(
        &root,
        &socket,
        &config_path,
        "native Text kind must be NATIVE_TEXT_KIND",
    )
}

#[test]
fn native_read_session_rank_share_obeys_interactive_memory_at_boot() -> TestResult {
    let temp = tempfile::tempdir()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    let root = temp.path().join("state");
    let socket = temp.path().join("native.sock");
    let mut value = config_with_reclaim(&root, &socket)?;
    let interactive_bytes = value
        .pointer("/resources/execution/interactive/memory_bytes")
        .and_then(serde_json::Value::as_u64)
        .ok_or("native fixture Interactive memory is missing")?;
    // Leave enough total headroom. The rank share fits the Interactive cap
    // alone, but its required read-session registry makes the sum too large.
    set_fixture_json(
        &mut value,
        "/resources/execution/capacity/memory_bytes",
        serde_json::json!(536_870_912_u64),
    )?;
    let _previous = value
        .as_object_mut()
        .ok_or("native config fixture is not an object")?
        .insert(
            "read_sessions".into(),
            serde_json::json!({
                "global_limit": 1024,
                "per_uid_limit": 1,
                "terminal_ttl_millis": 60_000,
                "sweep_limit": 1,
                "text_order_memory_bytes": interactive_bytes
            }),
        );
    let path = temp.path().join("read-session-rank-share.json");
    fs::write(&path, serde_json::to_vec(&value)?)?;
    expect_native_config_refusal(
        &root,
        &socket,
        &path,
        "native read-session retained buffers exceed Interactive memory envelope",
    )?;

    let rank_bytes = quanta_index_lexical::native::MAX_TEXT_RANK_ORDER_BYTES;
    set_fixture_json(
        &mut value,
        "/read_sessions/text_order_memory_bytes",
        serde_json::json!(rank_bytes),
    )?;
    let match_bytes = interactive_bytes
        .checked_sub(rank_bytes)
        .ok_or("native fixture rank share exceeds the Interactive cap")?;
    let _previous = value
        .pointer_mut("/read_sessions")
        .and_then(serde_json::Value::as_object_mut)
        .ok_or("native read-session config fixture is not an object")?
        .insert(
            "text_match_order_memory_bytes".into(),
            serde_json::json!(match_bytes),
        );
    fs::write(&path, serde_json::to_vec(&value)?)?;
    expect_native_config_refusal(
        &root,
        &socket,
        &path,
        "native read-session retained buffers exceed Interactive memory envelope",
    )?;

    set_fixture_json(
        &mut value,
        "/read_sessions/text_match_order_memory_bytes",
        serde_json::json!(4_194_304_u64),
    )?;
    fs::write(&path, serde_json::to_vec(&value)?)?;
    let daemon = Daemon::start(&path, &socket)?;
    let created = NativeUdsClient::new(&socket).request(
        NativeIndexRequest::CreateWorkspace {
            workspace: workspace(),
            epoch: 1,
        },
        &budget(),
    )?;
    require(
        matches!(created, NativeIndexResponse::Created(_)),
        "daemon with funded read-session order shares did not create a workspace",
    )?;
    daemon.stop()
}

#[test]
fn native_catalog_writer_cache_config_refuses_before_state_creation() -> TestResult {
    for case in [
        "missing",
        "zero",
        "outside_u32",
        "above_sqlite_signed",
        "cache_headroom_shortfall",
    ] {
        let temp = tempfile::tempdir()?;
        fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
        let root = temp.path().join("state");
        let socket = temp.path().join("native.sock");
        let mut value = config(&root, &socket);
        let expected = match case {
            "missing" => {
                let resources = value
                    .pointer_mut("/resources")
                    .and_then(serde_json::Value::as_object_mut)
                    .ok_or("native resources fixture is missing")?;
                let _removed = resources
                    .remove("catalog_writer_cache_kib")
                    .ok_or("native Catalog cache fixture is missing")?;
                "missing field `catalog_writer_cache_kib`"
            }
            "zero" => {
                set_fixture_json(
                    &mut value,
                    "/resources/catalog_writer_cache_kib",
                    serde_json::json!(0),
                )?;
                "catalog writer cache KiB must be positive"
            }
            "outside_u32" => {
                set_fixture_json(
                    &mut value,
                    "/resources/catalog_writer_cache_kib",
                    serde_json::json!(4_294_967_296_u64),
                )?;
                "expected u32"
            }
            "above_sqlite_signed" => {
                set_fixture_json(
                    &mut value,
                    "/resources/catalog_writer_cache_kib",
                    serde_json::json!(2_147_483_648_u64),
                )?;
                "fit SQLite's signed pragma"
            }
            "cache_headroom_shortfall" => {
                // Preserve all four 64 MiB execution floors; leave one byte
                // less than the configured 8 MiB retained Catalog charge.
                set_fixture_json(
                    &mut value,
                    "/resources/execution/capacity/memory_bytes",
                    serde_json::json!(276_824_063_u64),
                )?;
                "Catalog writer-cache retained buffers require headroom beyond protected execution floors"
            }
            _ => return Err("unknown Catalog cache config refusal case".into()),
        };
        let path = temp.path().join(format!("native-cache-{case}.json"));
        fs::write(&path, serde_json::to_vec(&value)?)?;
        expect_native_config_refusal(&root, &socket, &path, expected)?;
    }
    Ok(())
}

#[test]
fn native_semantic_provider_contract_refuses_before_state_creation() -> TestResult {
    for case in [
        "source_consent_missing",
        "endpoint_mismatch",
        "spoofed_loopback_host",
        "reader_without_provider_reservation",
        "unfunded_provider_fanout",
        "unfunded_response_bound",
        "unfunded_maximum_input",
        "missing_retained_headroom",
        "invalid_api_key_variable",
        "missing_https_budget",
        "cost_ceiling_cannot_fund_attempt",
        "missing_api_key_variable",
        "unadmitted_local_model",
        "empty_authorized_scopes",
        "duplicate_authorized_scope",
        "cross_tenant_egress_scope",
        "mismatched_egress_tenant",
        "owned_scope_outside_egress_grant",
    ] {
        let temp = tempfile::tempdir()?;
        fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
        let root = temp.path().join("state");
        let socket = temp.path().join("native.sock");
        let mut value = config_with_openai_semantic(&root, &socket)?;
        if case != "missing_https_budget" {
            configure_openai_fixture_budget(&mut value, 8)?;
        }
        let expected = match case {
            "source_consent_missing" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/provider/egress/source_content_consent",
                    serde_json::json!(false),
                )?;
                "source content consent was not granted"
            }
            "endpoint_mismatch" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/provider/egress/endpoint",
                    serde_json::json!("https://other.invalid/v1/embeddings"),
                )?;
                "egress endpoint must match provider URL"
            }
            "spoofed_loopback_host" => {
                configure_semantic_endpoint(&mut value, "http://127.0.0.1:80@outside.invalid")?;
                "endpoint must be an HTTPS origin or explicit loopback HTTP origin"
            }
            "reader_without_provider_reservation" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/read/need/provider_units",
                    serde_json::json!(0),
                )?;
                "native semantic read policy exceeds bounded service limits"
            }
            "unfunded_provider_fanout" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/provider/concurrency",
                    serde_json::json!(2),
                )?;
                "owner execution requires one funded attempt slot"
            }
            "unfunded_response_bound" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/provider/max_response_bytes",
                    serde_json::json!(67_108_865_u64),
                )?;
                "response bound exceeds reader or Enrichment memory reservation"
            }
            "unfunded_maximum_input" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/max_source_bytes",
                    serde_json::json!(16_777_216_u64),
                )?;
                "maximum input envelope exceeds reader or Enrichment memory reservation"
            }
            "missing_retained_headroom" => {
                set_fixture_json(
                    &mut value,
                    "/resources/execution/capacity/memory_bytes",
                    serde_json::json!(268_435_456_u64),
                )?;
                "provider, read-session, and Catalog writer-cache retained buffers require headroom beyond protected execution floors"
            }
            "invalid_api_key_variable" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/provider/api_key_env",
                    serde_json::json!("bad-key-env"),
                )?;
                "invalid native OpenAI provider configuration"
            }
            "missing_https_budget" => {
                "native OpenAI HTTPS egress requires an explicit provider work budget"
            }
            "cost_ceiling_cannot_fund_attempt" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/provider/work_budget/openai_max_request_cost_micros",
                    serde_json::json!(9),
                )?;
                "native OpenAI cost ceiling must fund one HTTP attempt"
            }
            "missing_api_key_variable" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/provider/api_key_env",
                    serde_json::json!("QIDX_NATIVE_INTENTIONALLY_MISSING_API_KEY_70491"),
                )?;
                "API key environment variable is missing"
            }
            "unadmitted_local_model" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/provider/kind",
                    serde_json::json!("potion_code"),
                )?;
                "unknown variant"
            }
            "empty_authorized_scopes" => {
                set_fixture_json(&mut value, "/semantic/scopes", serde_json::json!([]))?;
                "native Semantic needs 1..=1024 explicit scopes"
            }
            "duplicate_authorized_scope" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/scopes",
                    serde_json::json!([
                        {"workspace": workspace(), "epoch": 1},
                        {"workspace": workspace(), "epoch": 1}
                    ]),
                )?;
                "native Semantic scope is duplicated"
            }
            "cross_tenant_egress_scope" => {
                let outside = WorkspaceKey {
                    tenant: TenantId([9; 16]),
                    ..workspace()
                };
                set_fixture_json(
                    &mut value,
                    "/semantic/scopes",
                    serde_json::json!([
                        {"workspace": workspace(), "epoch": 1},
                        {"workspace": outside, "epoch": 1}
                    ]),
                )?;
                "egress grant cannot span workspace tenants"
            }
            "mismatched_egress_tenant" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/provider/egress/tenant_id",
                    serde_json::json!(TenantId([9; 16])),
                )?;
                "native Semantic egress tenant differs from authorized scopes"
            }
            "owned_scope_outside_egress_grant" => {
                let outside = WorkspaceKey {
                    slot: SlotId([9; 16]),
                    ..workspace()
                };
                let owned_work = serde_json::json!({
                    "scopes": [{"workspace": outside, "epoch": 1}],
                    "batch_limit": 1, "max_in_flight": 1, "poll_interval_ms": 20,
                    "dispatch_limits": {"reads": 1_000_000, "writes": 1_000_000,
                                        "bytes": 536_870_912, "mutations": 1_000_000},
                    "max_dispatches": 2, "total_timeout_ms": 2000,
                    "lease_ms": 1000, "retry_backoff_ms": 20
                });
                let old = value
                    .as_object_mut()
                    .ok_or("native config fixture object")?
                    .insert("owned_work".into(), owned_work);
                require(old.is_none(), "owned work fixture field already exists")?;
                "owned work scope exceeds configured Semantic authorization"
            }
            _ => return Err("unknown native semantic refusal case".into()),
        };
        let path = temp.path().join(format!("native-{case}.json"));
        fs::write(&path, serde_json::to_vec(&value)?)?;
        expect_native_config_refusal(&root, &socket, &path, expected)?;
    }
    Ok(())
}

#[test]
fn native_local_code_config_and_binding_refuse_without_state_creation() -> TestResult {
    for case in [
        "wrong_origin",
        "wrong_manifest_hash",
        "source_consent_missing",
        "endpoint_mismatch",
        "missing_provider_units",
        "invalid_tuning",
        "model_override",
        "missing_manifest",
    ] {
        let temp = tempfile::tempdir()?;
        fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
        let root = temp.path().join("state");
        let socket = temp.path().join("native.sock");
        let mut value = config_with_openai_semantic(&root, &socket)?;
        let provider = serde_json::json!({
            "kind": "local_code",
            "origin": "http://127.0.0.1:12345",
            "manifest_path": temp.path().join("absent-manifest.json"),
            "manifest_sha256": "0".repeat(64),
            "max_estimated_tokens_per_request": 1024,
            "max_retries": 0,
            "timeout_ms": 1000,
            "max_response_bytes": 65_536,
            "egress": {
                "tenant_id": workspace().tenant,
                "endpoint": "http://127.0.0.1:12345/v1/embeddings",
                "region": "test-region",
                "retention": "test-retention",
                "profile": "native-local-code-test",
                "source_content_consent": true
            }
        });
        set_fixture_json(&mut value, "/semantic/provider", provider)?;
        let expected = match case {
            "wrong_origin" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/provider/origin",
                    serde_json::json!("http://localhost:12345"),
                )?;
                "local code origin must be an explicit 127.0.0.1 HTTP origin"
            }
            "wrong_manifest_hash" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/provider/manifest_sha256",
                    serde_json::json!("ABC"),
                )?;
                "local code manifest SHA256 must be lowercase hex"
            }
            "source_consent_missing" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/provider/egress/source_content_consent",
                    serde_json::json!(false),
                )?;
                "source content consent was not granted"
            }
            "endpoint_mismatch" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/provider/egress/endpoint",
                    serde_json::json!("http://127.0.0.1:9999/v1/embeddings"),
                )?;
                "native Local Code egress endpoint must match provider URL"
            }
            "missing_provider_units" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/read/need/provider_units",
                    serde_json::json!(0),
                )?;
                "native semantic read policy exceeds bounded service limits"
            }
            "invalid_tuning" => {
                set_fixture_json(
                    &mut value,
                    "/semantic/provider/timeout_ms",
                    serde_json::json!(0),
                )?;
                "invalid native Local Code provider configuration"
            }
            "model_override" => {
                let _previous_model = value
                    .pointer_mut("/semantic/provider")
                    .and_then(serde_json::Value::as_object_mut)
                    .ok_or("local provider fixture is not an object")?
                    .insert("model".into(), serde_json::json!("other-model"));
                "unknown field"
            }
            "missing_manifest" => "local code manifest metadata",
            _ => return Err("unknown Local Code refusal case".into()),
        };
        let path = temp.path().join(format!("native-local-code-{case}.json"));
        fs::write(&path, serde_json::to_vec(&value)?)?;
        expect_native_config_refusal(&root, &socket, &path, expected)?;
    }
    Ok(())
}

#[test]
fn native_effort_policy_and_signal_ttl_refuse_before_state_creation() -> TestResult {
    for case in [
        "inverted_pressure",
        "zero_idle",
        "zero_sample_ttl",
        "stale_worker_age",
    ] {
        let temp = tempfile::tempdir()?;
        fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
        let root = temp.path().join("state");
        let socket = temp.path().join("native.sock");
        let mut value = config(&root, &socket);
        configure_effort(&mut value)?;
        let expected = match case {
            "inverted_pressure" => {
                set_fixture_json(
                    &mut value,
                    "/effort/thresholds/interactive_low_bps",
                    serde_json::json!(9000),
                )?;
                "invalid effort configuration"
            }
            "zero_idle" => {
                set_fixture_json(&mut value, "/effort/stable_idle_ms", serde_json::json!(0))?;
                "invalid effort configuration"
            }
            "zero_sample_ttl" => {
                set_fixture_json(&mut value, "/effort/sample_ttl_ms", serde_json::json!(0))?;
                "Auto signal age and TTL must be 1..=60000 ms"
            }
            "stale_worker_age" => {
                set_fixture_json(
                    &mut value,
                    "/effort/worker_lag_max_age_ms",
                    serde_json::json!(60_001),
                )?;
                "Auto signal age and TTL must be 1..=60000 ms"
            }
            _ => return Err("unknown native effort refusal case".into()),
        };
        let path = temp.path().join(format!("native-effort-{case}.json"));
        fs::write(&path, serde_json::to_vec(&value)?)?;
        expect_native_config_refusal(&root, &socket, &path, expected)?;
    }
    Ok(())
}

#[test]
fn native_retention_and_owned_work_config_refuse_before_creating_state() -> TestResult {
    for case in [
        "missing_reclaim",
        "zero_window",
        "duplicate_scope",
        "insufficient_retention_budget",
        "owned_work_without_semantic",
        "release_cadence_exceeds_deadline",
        "reclaim_round_below_view_roots",
    ] {
        let temp = tempfile::tempdir()?;
        fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
        let root = temp.path().join("state");
        let socket = temp.path().join("native.sock");
        let mut value = if case == "missing_reclaim" || case == "owned_work_without_semantic" {
            config(&root, &socket)
        } else {
            config_with_reclaim(&root, &socket)?
        };
        let scope = serde_json::json!({ "workspace": workspace(), "epoch": 1 });
        let mut retention = serde_json::json!({
            "scopes": [scope.clone()], "sequence_window": 2, "page_limit": 1,
            "interval_ms": 20, "round_timeout_ms": 2000, "head_probe_every": 2,
            "work_limits": { "reads": 1_000_000, "writes": 1_000_000, "bytes": 536_870_912, "mutations": 1_000_000 }
        });
        if case == "zero_window" {
            *retention
                .get_mut("sequence_window")
                .ok_or("missing retention window fixture")? = serde_json::json!(0);
        }
        if case == "duplicate_scope" {
            *retention
                .get_mut("scopes")
                .ok_or("missing retention scopes fixture")? =
                serde_json::json!([scope.clone(), scope.clone()]);
        }
        if case == "insufficient_retention_budget" {
            *retention
                .pointer_mut("/work_limits/bytes")
                .ok_or("missing retention byte allowance fixture")? = serde_json::json!(1);
        }
        let object = value.as_object_mut().ok_or("invalid config fixture")?;
        if case == "owned_work_without_semantic" {
            let _previous = object.insert("owned_work".into(), serde_json::json!({
                "scopes": [scope], "batch_limit": 1, "max_in_flight": 1, "poll_interval_ms": 20,
                "dispatch_limits": { "reads": 1_000_000, "writes": 1_000_000, "bytes": 536_870_912, "mutations": 1_000_000 },
                "max_dispatches": 2, "total_timeout_ms": 2000, "lease_ms": 1000, "retry_backoff_ms": 20
            }));
        } else {
            let _previous = object.insert("retention".into(), retention);
        }
        if case == "release_cadence_exceeds_deadline" {
            // 2 * 20 ms retention + 2 * 30 s reclaim exceeds the 60 s deadline.
            release_bounded_maintenance(&mut value)?;
            set_fixture_json(
                &mut value,
                "/maintenance/interval_ms",
                serde_json::json!(30_000),
            )?;
        }
        if case == "reclaim_round_below_view_roots" {
            set_fixture_json(
                &mut value,
                "/maintenance/max_steps_per_round",
                serde_json::json!(6),
            )?;
            set_fixture_json(
                &mut value,
                "/maintenance/work_limits/bytes",
                serde_json::json!(805_306_368_u64),
            )?;
        }
        let path = temp.path().join("refused-native-config.json");
        fs::write(&path, serde_json::to_vec(&value)?)?;
        let stderr_path = temp.path().join("refused-native.stderr");
        let stderr_file = fs::File::create(&stderr_path)?;
        let mut daemon = Daemon(
            Command::new(env!("CARGO_BIN_EXE_quanta-index-searchd-fixture"))
                .arg("serve-native")
                .arg("--config")
                .arg(path)
                .stdout(Stdio::null())
                .stderr(Stdio::from(stderr_file))
                .spawn()?,
            None,
        );
        let deadline = Instant::now()
            .checked_add(NATIVE_STARTUP_LIMIT)
            .ok_or("retention config refusal deadline overflow")?;
        let status = loop {
            if let Some(status) = daemon.0.try_wait()? {
                break status;
            }
            if Instant::now() >= deadline {
                return Err(format!("{case} did not refuse before the startup deadline").into());
            }
            thread::sleep(Duration::from_millis(10));
        };
        require(!status.success(), format!("{case} accepted"))?;
        let expected = match case {
            "missing_reclaim" => "requires automatic reclaim",
            "zero_window" => "invalid native retention envelope",
            "duplicate_scope" => "duplicate native retention scope",
            "insufficient_retention_budget" => "below the bounded round allowance",
            "owned_work_without_semantic" => {
                "owned work requires a configured Semantic owner adapter"
            }
            "release_cadence_exceeds_deadline" => "release reclaim cadence exceeds the deadline",
            "reclaim_round_below_view_roots" => "cannot reach a retired view's roots",
            _ => return Err("unknown native policy refusal case".into()),
        };
        let stderr = String::from_utf8(stderr_prefix(&stderr_path)?)?;
        require(
            stderr.contains(expected),
            format!("{case} failed for wrong reason: {stderr}"),
        )?;
        require(
            !root.exists() && !socket.exists(),
            format!("{case} created state or socket"),
        )?;
    }
    Ok(())
}

#[test]
fn invalid_native_config_has_no_state_root_or_socket_side_effects() -> TestResult {
    let temp = tempfile::tempdir()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    for case in [
        "version",
        "relative_root",
        "duplicate_kind",
        "bm25",
        "unknown_field",
    ] {
        let root = temp.path().join(format!("state-{case}"));
        let socket = temp.path().join(format!("socket-{case}.sock"));
        let mut value = config(&root, &socket);
        match case {
            "version" => set_fixture_json(&mut value, "/version", serde_json::json!(2))?,
            "relative_root" => {
                set_fixture_json(
                    &mut value,
                    "/state_root",
                    serde_json::json!("relative-state"),
                )?;
            }
            "duplicate_kind" => {
                let kind = value
                    .pointer("/literal/kind")
                    .ok_or("missing literal kind in native config fixture")?
                    .clone();
                set_fixture_json(&mut value, "/file_map/kind", kind)?;
            }
            "bm25" => set_fixture_json(&mut value, "/text/bm25/k1", serde_json::json!(0.0))?,
            "unknown_field" => {
                let object = value
                    .as_object_mut()
                    .ok_or("native config fixture must be a JSON object")?;
                let previous =
                    object.insert("ignored_provider".into(), serde_json::json!("fallback"));
                require(
                    previous.is_none(),
                    "unknown field already exists in fixture",
                )?;
            }
            _ => return Err("unhandled native config case".into()),
        }
        let path = temp.path().join(format!("config-{case}.json"));
        fs::write(&path, serde_json::to_vec(&value)?)?;
        let output = Command::new(env!("CARGO_BIN_EXE_quanta-index-searchd-fixture"))
            .arg("serve-native")
            .arg("--config")
            .arg(&path)
            .output()?;
        require(!output.status.success(), format!("{case} accepted"))?;
        require(!root.exists(), format!("{case} created state root"))?;
        require(!socket.exists(), format!("{case} created socket"))?;
    }
    Ok(())
}

#[test]
fn fifo_native_config_is_refused_without_blocking_or_creating_state() -> TestResult {
    let temp = tempfile::tempdir()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    let config_path = temp.path().join("config.fifo");
    let made = Command::new("mkfifo").arg(&config_path).status()?;
    if !made.success() {
        return Err("mkfifo fixture setup failed".into());
    }
    let root = temp.path().join("state");
    let socket = temp.path().join("native.sock");
    let stderr_path = temp.path().join("daemon.stderr");
    let stderr_file = fs::File::create(&stderr_path)?;
    let launch_started = Instant::now();
    let mut daemon = Daemon(
        Command::new(env!("CARGO_BIN_EXE_quanta-index-searchd-fixture"))
            .arg("serve-native")
            .arg("--config")
            .arg(&config_path)
            .stdout(Stdio::null())
            .stderr(Stdio::from(stderr_file))
            .spawn()?,
        None,
    );
    let startup_deadline = launch_started
        .checked_add(NATIVE_STARTUP_LIMIT)
        .ok_or("FIFO startup deadline overflow")?;
    let mut preflight_deadline = None;
    loop {
        let now = Instant::now();
        let stderr_bytes = stderr_prefix(&stderr_path)?;
        let stderr = String::from_utf8_lossy(&stderr_bytes);
        if preflight_deadline.is_none() && now >= startup_deadline {
            let child_pid = daemon.0.id();
            let preview_len = stderr_bytes.len().min(512);
            let preview = String::from_utf8_lossy(
                stderr_bytes
                    .get(..preview_len)
                    .ok_or("stderr preview bounds changed")?,
            );
            return Err(format!(
                "FIFO config daemon did not reach config preflight within thirty seconds: binary={}, pid={child_pid}, stderr_bytes={}, stderr_preview={preview:?}",
                env!("CARGO_BIN_EXE_quanta-index-searchd-fixture"),
                stderr_bytes.len()
            )
            .into());
        }
        if preflight_deadline.is_none() && stderr.contains(NATIVE_CONFIG_PREFLIGHT_STAGE) {
            preflight_deadline = Some(
                now.checked_add(Duration::from_secs(3))
                    .ok_or("FIFO refusal deadline overflow")?,
            );
        }
        if let Some(status) = daemon.0.try_wait()? {
            require(!status.success(), "FIFO config unexpectedly accepted")?;
            require(
                preflight_deadline.is_some(),
                format!("FIFO refusal lacked config-preflight stage: {stderr}"),
            )?;
            require(
                stderr.contains("regular file"),
                format!("FIFO refusal lacked regular-file diagnosis: {stderr}"),
            )?;
            require(!root.exists(), "FIFO config created a state root")?;
            require(!socket.exists(), "FIFO config created a socket")?;
            return Ok(());
        }
        if preflight_deadline.is_some_and(|deadline| now >= deadline) {
            let child_pid = daemon.0.id();
            let preview_len = stderr_bytes.len().min(512);
            let preview = String::from_utf8_lossy(
                stderr_bytes
                    .get(..preview_len)
                    .ok_or("stderr preview bounds changed")?,
            );
            return Err(format!(
                "FIFO config blocked after config preflight for three seconds: binary={}, pid={child_pid}, stderr_bytes={}, stderr_preview={preview:?}",
                env!("CARGO_BIN_EXE_quanta-index-searchd-fixture"),
                stderr_bytes.len()
            )
            .into());
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn occupied_native_socket_is_preserved_and_initialized_root_reopens() -> TestResult {
    let temp = tempfile::tempdir()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    let root = temp.path().join("state");
    fs::create_dir(&root)?;
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
    let socket = temp.path().join("native.sock");
    let foreign = UnixListener::bind(&socket)?;
    let foreign_inode = fs::metadata(&socket)?.ino();
    let config_path = temp.path().join("native-config.json");
    fs::write(&config_path, serde_json::to_vec(&config(&root, &socket))?)?;
    let refused = Command::new(env!("CARGO_BIN_EXE_quanta-index-searchd-fixture"))
        .arg("serve-native")
        .arg("--config")
        .arg(&config_path)
        .output()?;
    require(!refused.status.success(), "occupied socket was accepted")?;
    let stderr = String::from_utf8(refused.stderr)?;
    require(
        stderr.contains("SOCKET_IN_USE"),
        format!("occupied socket refusal lacked code: {stderr}"),
    )?;
    require_equal(
        &fs::metadata(&socket)?.ino(),
        &foreign_inode,
        "foreign socket inode",
    )?;
    let foreign_connection = UnixStream::connect(&socket)?;
    drop(foreign_connection);
    require(
        fs::read(root.join(".native-index-v20"))? == b"quanta-index-native-state-v20\n",
        "bind failure did not leave the current initialized format",
    )?;
    drop(foreign);

    let reopened = Daemon::start(&config_path, &socket)?;
    reopened.stop()?;
    Ok(())
}
