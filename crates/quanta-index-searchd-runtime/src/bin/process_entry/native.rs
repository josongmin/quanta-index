//! Shared daemon process entry and exit policy.
//!
//! Exit codes are fixed policy: `0` clean operator shutdown; `70`
//! required-child death, startup rollback, or hard-deadline escalation;
//! `128 + signum` for the signal that latched an immediate abort. Boot
//! failures (config, lease, adapter construction) are startup failures
//! and exit `70` too.
//!
//! Native recovery and export commands are served by the same entry. Retired
//! `backup-state`, `restore-state`, `verify-state` and `serve` commands exit 70.

use std::process::ExitCode;

use quanta_index_searchd::{DiagnosticCaptureLeaseV1, SearchdCommand, cli::NativeStateCommandV1};

type NativeRunner = fn(&NativeStateCommandV1) -> anyhow::Result<u8>;
type CapturedNativeRunner =
    fn(&NativeStateCommandV1, DiagnosticCaptureLeaseV1) -> anyhow::Result<u8>;

/// One operator-facing boot/exit notice, on stderr: the process entry
/// is the one place these are written; the runtime keeps them as data.
#[expect(
    clippy::print_stderr,
    reason = "the process entry is the one place operator-facing boot and exit notices are written"
)]
fn log(line: &str) {
    eprintln!("searchd: {line}");
}

fn run_native(
    command: &quanta_index_searchd::cli::NativeStateCommandV1,
    trace_path: Option<&std::path::Path>,
    trace_limits: quanta_index_searchd::DiagnosticCaptureLimitsV1,
    run: NativeRunner,
    run_with_capture: CapturedNativeRunner,
) -> anyhow::Result<u8> {
    let Some(path) = trace_path else {
        return run(command);
    };
    let _inherited_umask = quanta_index_searchd::app::harden_umask();
    let mut capture =
        quanta_index_searchd::DiagnosticCaptureV1::start(path.to_path_buf(), trace_limits)?;
    let lease = capture
        .lease()
        .ok_or_else(|| anyhow::anyhow!("Native capture refused producer lease"))?;
    let result = run_with_capture(command, lease);
    let closed = capture.close(quanta_index_searchd::HARD_DRAIN_DEADLINE);
    match (result, closed) {
        (result, Ok(_closed)) => result,
        (Ok(0), Err(error)) => Err(anyhow::anyhow!("Native capture close failed: {error}")),
        (Ok(code), Err(error)) => {
            log(&format!(
                "Native capture incomplete after exit {code}: {error}"
            ));
            Ok(code)
        }
        (Err(primary), Err(error)) => {
            Err(primary.context(format!("Native capture close also failed: {error}")))
        }
    }
}

pub(crate) fn run_native_process(
    run: NativeRunner,
    run_with_capture: CapturedNativeRunner,
) -> ExitCode {
    #[cfg(target_os = "linux")]
    {
        use quanta_index_contract::native_cutover_evidence_v1::{
            NATIVE_CUTOVER_ORIGINAL_ACK8_PROBE_REPLY_V1, NATIVE_CUTOVER_ORIGINAL_ACK8_PROBE_V1,
        };
        use std::io::Write as _;
        let mut arguments = std::env::args_os().skip(1);
        if arguments.next().as_deref() == Some(std::ffi::OsStr::new(NATIVE_CUTOVER_ORIGINAL_ACK8_PROBE_V1)) {
            return if arguments.next().is_none()
                && std::io::stdout().lock().write_all(NATIVE_CUTOVER_ORIGINAL_ACK8_PROBE_REPLY_V1).is_ok()
            {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(70)
            };
        }
    }
    let command = match SearchdCommand::from_env() {
        Ok(command) => command,
        Err(error) => {
            log(&format!("boot failed: {error}"));
            return ExitCode::from(70);
        }
    };
    #[cfg(unix)]
    if let Some(export) = command.history_export_command() {
        let request =
            quanta_index_core::RequestBudgetV1::for_duration(std::time::Duration::from_secs(600));
        return match quanta_index_searchd_runtime::native_product::history_checkpoint_export::run(
            export, request,
        ) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                log(&format!("History checkpoint export failed: {error}"));
                ExitCode::from(70)
            }
        };
    }
    #[cfg(unix)]
    if let Some(export) = command.source_export_command() {
        let request =
            quanta_index_core::RequestBudgetV1::for_duration(std::time::Duration::from_secs(600));
        return match quanta_index_searchd_runtime::native_product::history_checkpoint_export::run_source_v1(
            export, request,
        ) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                log(&format!("Source snapshot export failed: {error:#}"));
                ExitCode::from(70)
            }
        };
    }
    #[cfg(unix)]
    if let Some(recovery) = command.recovery_command() {
        let request =
            quanta_index_core::RequestBudgetV1::for_duration(std::time::Duration::from_secs(60));
        return match quanta_index_searchd_runtime::native_recovery::run(recovery, request) {
            Ok(code) => ExitCode::from(code),
            Err(error) => {
                log(&format!("native recovery failed: {error:#}"));
                ExitCode::from(70)
            }
        };
    }
    if command.offline_operation().is_some() {
        log("legacy state command unavailable in Native-only build");
        return ExitCode::from(70);
    }
    if let Some(native) = command.native_command() {
        log("native_boot_stage=config_preflight");
        return match run_native(
            native,
            command
                .diagnostic_trace_path()
                .map(std::path::PathBuf::as_path),
            command.diagnostic_trace_limits(),
            run,
            run_with_capture,
        ) {
            Ok(code) => ExitCode::from(code),
            Err(error) => {
                log(&format!("native boot or service failed: {error:#}"));
                ExitCode::from(70)
            }
        };
    }
    log("legacy serve unavailable in Native-only build");
    ExitCode::from(70)
}
