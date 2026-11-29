use std::path::PathBuf;

use anyhow::{Context as _, Result};

use super::native::{NativeCommandInput, NativeCommandModeV1, NativeStateCommandV1};
use super::recovery::{
    NativeHistoryExportCommandV1, NativeRecoveryCommandV1, NativeRecoveryInput,
    NativeSourceExportCommandV1,
};
use crate::DiagnosticCaptureLimitsV1;
use crate::app::config::SearchdConfig;
use crate::app::state_migration::{OfflineStateCommandV1, OfflineStateOperationV1};

/// CLI subcommand surface: `serve [--state-root PATH]` plus the offline
/// state commands `backup-state`, `restore-state` and
/// `verify-state` (SEP-21 P10 / S21-11).
///
/// `--state-root` replaces only how the state root is resolved; every
/// policy family still comes from env through the one config chain
/// ([`SearchdConfig::from_env_with_state_root`]), so an explicit root never
/// silently drops a socket-access, envelope or admission knob (QI-BB-014,
/// QI-BB-016).
///
/// The offline commands are parsed here and executed by the composition root.
/// They are **not** a second daemon mode: an invocation that names one has no
/// serve config, so [`SearchdCommand::into_config`] refuses it rather than
/// booting a daemon that would ignore the request.
#[derive(Clone, Debug)]
pub struct SearchdCommand {
    state_root_override: Option<PathBuf>,
    diagnostic_trace_path: Option<PathBuf>,
    diagnostic_trace_max_output_bytes: Option<u64>,
    native_command: Option<NativeStateCommandV1>,
    recovery_command: Option<NativeRecoveryCommandV1>,
    history_export_command: Option<NativeHistoryExportCommandV1>,
    source_export_command: Option<NativeSourceExportCommandV1>,
    offline: Option<OfflineStateCommandV1>,
}

impl SearchdCommand {
    pub fn from_env() -> Result<Self> {
        Self::from_args(std::env::args().skip(1))
    }

    /// Parse explicit CLI tokens without reading the process environment or filesystem.
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Result<Self> {
        let mut state_root_override: Option<PathBuf> = None;
        let mut diagnostic_trace_path: Option<PathBuf> = None;
        let mut diagnostic_trace_max_output_bytes: Option<u64> = None;
        let mut native_input = NativeCommandInput::default();
        let mut recovery_input = NativeRecoveryInput::default();
        let mut history_generation_json: Option<String> = None;
        let mut history_inventory_repo_id: Option<String> = None;
        let mut all_history_inventory: Option<String> = None;
        let mut all_history_checkpoint_json: Option<String> = None;
        let mut all_native_history_inventory: Option<String> = None;
        let mut protected_native_heads: Option<String> = None;
        let mut source_only_native = false;
        let mut scrub_after = None;
        let mut scrub_limit = None;
        let mut native_mode: Option<NativeCommandModeV1> = None;
        let mut legacy_serve = false;
        let mut source_root: Option<PathBuf> = None;
        let mut destination_root: Option<PathBuf> = None;
        let mut operation: Option<OfflineStateOperationV1> = None;
        let mut selected_command = None;
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "serve" => {
                    select_command(&mut selected_command, "serve")?;
                    legacy_serve = true;
                }
                "recover-native" => {
                    select_command(&mut selected_command, "recover-native")?;
                }
                "export-native-history-checkpoint" => {
                    select_command(&mut selected_command, "export-native-history-checkpoint")?;
                }
                "export-native-source-snapshot" => {
                    select_command(&mut selected_command, "export-native-source-snapshot")?;
                }
                "--source-only-native" => {
                    if source_only_native {
                        return Err(anyhow::anyhow!(
                            "--source-only-native may be specified only once"
                        ));
                    }
                    source_only_native = true;
                }
                "--generation-json" => {
                    set_once(&mut history_generation_json, &mut args, "--generation-json")?;
                }
                "--protected-native-heads" => {
                    set_once(
                        &mut protected_native_heads,
                        &mut args,
                        "--protected-native-heads",
                    )?;
                }
                "--inventory-repo-id" => {
                    set_once(
                        &mut history_inventory_repo_id,
                        &mut args,
                        "--inventory-repo-id",
                    )?;
                }
                "--all-history-inventory" => {
                    set_once(
                        &mut all_history_inventory,
                        &mut args,
                        "--all-history-inventory",
                    )?;
                }
                "--all-history-checkpoint-json" => {
                    set_once(
                        &mut all_history_checkpoint_json,
                        &mut args,
                        "--all-history-checkpoint-json",
                    )?;
                }
                "--all-native-history-inventory" => {
                    set_once(
                        &mut all_native_history_inventory,
                        &mut args,
                        "--all-native-history-inventory",
                    )?;
                }
                "serve-native" => {
                    select_command(&mut selected_command, "serve-native")?;
                    native_mode = Some(NativeCommandModeV1::Serve);
                }
                "preflight-native-writer" => {
                    select_command(&mut selected_command, "preflight-native-writer")?;
                    native_mode = Some(NativeCommandModeV1::PreflightWriter);
                }
                "inspect-native-source-scrub" => {
                    select_command(&mut selected_command, "inspect-native-source-scrub")?;
                }
                "--scrub-after" => set_once(&mut scrub_after, &mut args, "--scrub-after")?,
                "--scrub-limit" => set_once(&mut scrub_limit, &mut args, "--scrub-limit")?,
                "serve-native-candidate" => {
                    select_command(&mut selected_command, "serve-native-candidate")?;
                    native_mode = Some(NativeCommandModeV1::ServeCandidate);
                }
                "verify-native-state" => {
                    select_command(&mut selected_command, "verify-native-state")?;
                    native_mode = Some(NativeCommandModeV1::Verify);
                }
                "verify-native-candidate" => {
                    select_command(&mut selected_command, "verify-native-candidate")?;
                    native_mode = Some(NativeCommandModeV1::VerifyCandidate);
                }
                "select-native-state" => {
                    select_command(&mut selected_command, "select-native-state")?;
                    native_mode = Some(NativeCommandModeV1::Select);
                }
                "select-native-candidate" => {
                    select_command(&mut selected_command, "select-native-candidate")?;
                    native_mode = Some(NativeCommandModeV1::Select);
                }
                "--config" => {
                    let next = args
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("--config requires a path"))?;
                    if native_input
                        .config_path
                        .replace(PathBuf::from(next))
                        .is_some()
                    {
                        return Err(anyhow::anyhow!("--config may be specified only once"));
                    }
                }
                "--root-nonce" => {
                    set_once(&mut native_input.root_nonce, &mut args, "--root-nonce")?;
                }
                "--manifest-operation" => set_once(
                    &mut native_input.manifest_operation,
                    &mut args,
                    "--manifest-operation",
                )?,
                "--manifest-object" => set_once(
                    &mut native_input.manifest_object,
                    &mut args,
                    "--manifest-object",
                )?,
                "--source-cut-digest" => set_once(
                    &mut native_input.source_cut_digest,
                    &mut args,
                    "--source-cut-digest",
                )?,
                "--protected-source-routes" => set_once(
                    &mut native_input.protected_source_routes,
                    &mut args,
                    "--protected-source-routes",
                )?,
                "--retired-policy-object" => set_once(
                    &mut native_input.retired_policy_object,
                    &mut args,
                    "--retired-policy-object",
                )?,
                "--retired-policy-sha256" => set_once(
                    &mut native_input.retired_policy_sha256,
                    &mut args,
                    "--retired-policy-sha256",
                )?,
                "--retired-policy-identity-count" => set_once(
                    &mut native_input.retired_policy_identity_count,
                    &mut args,
                    "--retired-policy-identity-count",
                )?,
                "--config-digest" => set_once(
                    &mut native_input.config_digest,
                    &mut args,
                    "--config-digest",
                )?,
                "--catalog-content-digest" => set_once(
                    &mut native_input.install_catalog_digest,
                    &mut args,
                    "--catalog-content-digest",
                )?,
                "--receipt" => {
                    let next = args
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("--receipt requires a path"))?;
                    if native_input
                        .receipt_path
                        .replace(PathBuf::from(next))
                        .is_some()
                    {
                        return Err(anyhow::anyhow!("--receipt may be specified only once"));
                    }
                }
                "backup-state" => {
                    select_command(&mut selected_command, "backup-state")?;
                    operation = Some(OfflineStateOperationV1::Backup);
                }
                "restore-state" => {
                    select_command(&mut selected_command, "restore-state")?;
                    operation = Some(OfflineStateOperationV1::Restore);
                }
                "verify-state" => {
                    select_command(&mut selected_command, "verify-state")?;
                    operation = Some(OfflineStateOperationV1::Verify);
                }
                "--state-root" => {
                    let next = args
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("--state-root requires a path"))?;
                    if state_root_override.replace(PathBuf::from(next)).is_some() {
                        return Err(anyhow::anyhow!("--state-root may be specified only once"));
                    }
                }
                "--diagnostic-trace" => {
                    let next = args
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("--diagnostic-trace requires a path"))?;
                    if diagnostic_trace_path.replace(PathBuf::from(next)).is_some() {
                        return Err(anyhow::anyhow!(
                            "--diagnostic-trace may be specified only once"
                        ));
                    }
                }
                "--trace-max-output-bytes" => {
                    let raw = args.next().ok_or_else(|| {
                        anyhow::anyhow!("--trace-max-output-bytes requires a value")
                    })?;
                    let bytes = raw
                        .parse::<u64>()
                        .context("--trace-max-output-bytes must be a positive u64")?;
                    let _validated_limits = DiagnosticCaptureLimitsV1::default()
                        .with_max_output_bytes(bytes)
                        .context("--trace-max-output-bytes is outside capture limits")?;
                    if diagnostic_trace_max_output_bytes.replace(bytes).is_some() {
                        return Err(anyhow::anyhow!(
                            "--trace-max-output-bytes may be specified only once"
                        ));
                    }
                }
                "--source" => {
                    let next = args
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("--source requires a path"))?;
                    if source_root.replace(PathBuf::from(next)).is_some() {
                        return Err(anyhow::anyhow!("--source may be specified only once"));
                    }
                }
                "--destination" => {
                    let next = args
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("--destination requires a path"))?;
                    if destination_root.replace(PathBuf::from(next)).is_some() {
                        return Err(anyhow::anyhow!("--destination may be specified only once"));
                    }
                }
                other => {
                    if !recovery_input.parse_flag(other, &mut args)? {
                        return Err(anyhow::anyhow!("unknown argument: {other}"));
                    }
                }
            }
        }
        if selected_command.is_none() {
            return Err(anyhow::anyhow!("searchd requires an explicit subcommand"));
        }
        if selected_command == Some("inspect-native-source-scrub") {
            let after = scrub_after
                .as_deref()
                .map(serde_json::from_str)
                .transpose()
                .context("--scrub-after requires roster.next_after JSON")?;
            let limit = scrub_limit
                .as_deref()
                .map(str::parse::<u32>)
                .transpose()
                .context("--scrub-limit must be in 1..=128")?
                .unwrap_or(64);
            native_mode = Some(NativeCommandModeV1::InspectSourceScrub { after, limit });
        } else if scrub_after.is_some() || scrub_limit.is_some() {
            return Err(anyhow::anyhow!(
                "scrub paging flags require inspect-native-source-scrub"
            ));
        }
        if diagnostic_trace_max_output_bytes.is_some() && diagnostic_trace_path.is_none() {
            return Err(anyhow::anyhow!(
                "--trace-max-output-bytes requires --diagnostic-trace"
            ));
        }
        if (history_generation_json.is_some()
            || history_inventory_repo_id.is_some()
            || all_history_inventory.is_some()
            || all_history_checkpoint_json.is_some()
            || all_native_history_inventory.is_some()
            || protected_native_heads.is_some())
            && selected_command != Some("export-native-history-checkpoint")
        {
            return Err(anyhow::anyhow!(
                "History export scope requires export-native-history-checkpoint"
            ));
        }
        let history_export_command = if selected_command == Some("export-native-history-checkpoint")
        {
            if native_mode.is_some()
                || legacy_serve
                || operation.is_some()
                || source_root.is_some()
                || destination_root.is_some()
                || state_root_override.is_some()
                || diagnostic_trace_path.is_some()
            {
                return Err(anyhow::anyhow!(
                    "History exporter cannot be mixed with service, offline or diagnostic flags"
                ));
            }
            let config_path = native_input.config_path.take();
            let config_digest = native_input.config_digest.take();
            if native_input.has_any() {
                return Err(anyhow::anyhow!(
                    "History exporter accepts config binding without Native state command flags"
                ));
            }
            Some(recovery_input.clone().finish_history_export(
                history_generation_json.take(),
                history_inventory_repo_id.take(),
                protected_native_heads.take(),
                all_history_inventory.take(),
                all_history_checkpoint_json.take(),
                all_native_history_inventory.take(),
                config_path,
                config_digest,
            )?)
        } else {
            None
        };
        let source_export_command = if selected_command == Some("export-native-source-snapshot") {
            if native_mode.is_some()
                || legacy_serve
                || operation.is_some()
                || source_root.is_some()
                || destination_root.is_some()
                || state_root_override.is_some()
                || diagnostic_trace_path.is_some()
            {
                return Err(anyhow::anyhow!(
                    "Source exporter cannot be mixed with service, offline or diagnostic flags"
                ));
            }
            let config_path = native_input.config_path.take();
            let config_digest = native_input.config_digest.take();
            if native_input.has_any() {
                return Err(anyhow::anyhow!(
                    "Source exporter accepts config binding without Native state command flags"
                ));
            }
            Some(recovery_input.clone().finish_source_export(
                source_only_native,
                config_path,
                config_digest,
            )?)
        } else {
            if source_only_native {
                return Err(anyhow::anyhow!(
                    "--source-only-native requires export-native-source-snapshot"
                ));
            }
            None
        };
        let recovery_command = if selected_command == Some("recover-native") {
            if native_mode.is_some()
                || legacy_serve
                || operation.is_some()
                || source_root.is_some()
                || destination_root.is_some()
                || state_root_override.is_some()
                || diagnostic_trace_path.is_some()
            {
                return Err(anyhow::anyhow!(
                    "recover-native cannot be mixed with service, offline or diagnostic flags"
                ));
            }
            let config_path = native_input.config_path.take();
            let config_digest = native_input.config_digest.take();
            if native_input.has_any() {
                return Err(anyhow::anyhow!(
                    "recover-native accepts config binding without Native state command flags"
                ));
            }
            Some(recovery_input.finish(config_path, config_digest)?)
        } else if recovery_input.has_any()
            && history_export_command.is_none()
            && source_export_command.is_none()
        {
            return Err(anyhow::anyhow!("recovery flags require recover-native"));
        } else {
            None
        };
        let offline = match operation {
            None => {
                if source_root.is_some() || destination_root.is_some() {
                    return Err(anyhow::anyhow!(
                        "--source/--destination require one of: backup-state, restore-state, verify-state"
                    ));
                }
                None
            }
            Some(operation) => {
                if diagnostic_trace_path.is_some() {
                    return Err(anyhow::anyhow!(
                        "--diagnostic-trace is only valid for serve"
                    ));
                }
                if state_root_override.is_some() {
                    return Err(anyhow::anyhow!(
                        "--state-root configures `serve`; an offline state command names its roots with --source/--destination"
                    ));
                }
                let source_root = source_root.ok_or_else(|| {
                    anyhow::anyhow!("{} requires --source PATH", operation.command_name())
                })?;
                if operation == OfflineStateOperationV1::Verify {
                    if destination_root.is_some() {
                        return Err(anyhow::anyhow!(
                            "verify-state names one root; it takes --source only"
                        ));
                    }
                } else if destination_root.is_none() {
                    return Err(anyhow::anyhow!(
                        "{} requires --destination PATH",
                        operation.command_name()
                    ));
                }
                Some(OfflineStateCommandV1 {
                    operation,
                    source_root,
                    destination_root,
                })
            }
        };
        let native_command = if let Some(mode) = native_mode {
            if legacy_serve || offline.is_some() || state_root_override.is_some() {
                return Err(anyhow::anyhow!(
                    "native command cannot be mixed with serve, offline or --state-root"
                ));
            }
            if diagnostic_trace_path.is_some() && mode != NativeCommandModeV1::Serve {
                return Err(anyhow::anyhow!(
                    "--diagnostic-trace requires serve or serve-native"
                ));
            }
            Some(if selected_command == Some("select-native-candidate") {
                native_input.finish_candidate()?
            } else {
                native_input.finish(mode)?
            })
        } else if native_input.has_any() {
            return Err(anyhow::anyhow!("native flags require a native command"));
        } else {
            None
        };
        Ok(Self {
            state_root_override,
            diagnostic_trace_path,
            diagnostic_trace_max_output_bytes,
            native_command,
            recovery_command,
            history_export_command,
            source_export_command,
            offline,
        })
    }

    /// The offline state command this invocation names, if any.
    #[must_use]
    pub fn offline_operation(&self) -> Option<&OfflineStateCommandV1> {
        self.offline.as_ref()
    }

    #[must_use]
    pub fn diagnostic_trace_path(&self) -> Option<&PathBuf> {
        self.diagnostic_trace_path.as_ref()
    }

    #[must_use]
    pub fn diagnostic_trace_limits(&self) -> DiagnosticCaptureLimitsV1 {
        DiagnosticCaptureLimitsV1 {
            max_output_bytes: self
                .diagnostic_trace_max_output_bytes
                .unwrap_or_else(|| DiagnosticCaptureLimitsV1::default().max_output_bytes),
            ..DiagnosticCaptureLimitsV1::default()
        }
    }

    /// An explicit native product process uses this deployment-owned config.
    #[must_use]
    pub fn native_config_path(&self) -> Option<&PathBuf> {
        self.native_command.as_ref().and_then(|command| {
            matches!(
                command.mode,
                NativeCommandModeV1::Serve | NativeCommandModeV1::ServeCandidate
            )
            .then_some(&command.config_path)
        })
    }

    #[must_use]
    pub fn native_command(&self) -> Option<&NativeStateCommandV1> {
        self.native_command.as_ref()
    }

    #[must_use]
    pub fn recovery_command(&self) -> Option<&NativeRecoveryCommandV1> {
        self.recovery_command.as_ref()
    }

    #[must_use]
    pub fn history_export_command(&self) -> Option<&NativeHistoryExportCommandV1> {
        self.history_export_command.as_ref()
    }

    #[must_use]
    pub fn source_export_command(&self) -> Option<&NativeSourceExportCommandV1> {
        self.source_export_command.as_ref()
    }

    pub fn into_config(self) -> Result<SearchdConfig> {
        if self.recovery_command.is_some()
            || self.history_export_command.is_some()
            || self.source_export_command.is_some()
        {
            return Err(anyhow::anyhow!(
                "recovery command has no legacy serve config"
            ));
        }
        if self.native_command.is_some() {
            return Err(anyhow::anyhow!("native command has no legacy serve config"));
        }
        if let Some(offline) = &self.offline {
            return Err(anyhow::anyhow!(
                "this invocation names `{}`; it is an offline state command and has no serve config",
                offline.operation.command_name()
            ));
        }
        self.state_root_override.map_or_else(
            SearchdConfig::from_env,
            SearchdConfig::from_env_with_state_root,
        )
    }
}

fn set_once(
    target: &mut Option<String>,
    args: &mut impl Iterator<Item = String>,
    flag: &str,
) -> Result<()> {
    let next = args
        .next()
        .ok_or_else(|| anyhow::anyhow!("{flag} requires a value"))?;
    if target.replace(next).is_some() {
        return Err(anyhow::anyhow!("{flag} may be specified only once"));
    }
    Ok(())
}

fn select_command(selected: &mut Option<&'static str>, command: &'static str) -> Result<()> {
    if let Some(previous) = selected {
        return Err(anyhow::anyhow!(
            "only one subcommand may be specified: {previous}, {command}"
        ));
    }
    *selected = Some(command);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::ensure;
    use quanta_index_contract::index::{
        CollectionId, OperationKey, ProducerId, SlotId, StreamId, TenantId, WorkspaceKey,
        WorktreeId,
    };

    fn parse(args: &[&str]) -> Result<SearchdCommand> {
        SearchdCommand::from_args(args.iter().map(|arg| (*arg).to_owned()))
    }

    #[test]
    fn native_source_scrub_inspection_validates_pinned_config_and_paging() -> Result<()> {
        let digest = "11".repeat(32);
        let args = [
            "inspect-native-source-scrub",
            "--config",
            "/tmp/native.json",
            "--config-digest",
            digest.as_str(),
        ];
        let inspected = parse(&args)?;
        let command = inspected
            .native_command()
            .ok_or_else(|| anyhow::anyhow!("Source scrub inspection command missing"))?;
        assert_eq!(
            command.mode,
            NativeCommandModeV1::InspectSourceScrub {
                after: None,
                limit: 64,
            }
        );
        command.validate()?;
        assert!(parse(&args[..3]).is_err());
        for (flag, value) in [
            ("--root-nonce", digest.as_str()),
            ("--catalog-content-digest", digest.as_str()),
            ("--receipt", "/tmp/boot.json"),
            ("--diagnostic-trace", "/tmp/trace.json"),
            ("--scrub-limit", "0"),
            ("--scrub-limit", "129"),
            ("--scrub-after", "null"),
        ] {
            let mut mixed = args.to_vec();
            mixed.extend([flag, value]);
            assert!(parse(&mixed).is_err(), "inspection accepted {flag}");
        }
        let operation: OperationKey = serde_json::from_str(&operation_json()?)?;
        let after = (4_u64, operation.workspace, 10_u64, 12_u64);
        let cursor = serde_json::to_string(&after)?;
        let mut paged = args.to_vec();
        paged.extend(["--scrub-limit", "1", "--scrub-after", &cursor]);
        assert_eq!(
            parse(&paged)?.native_command().map(|command| command.mode),
            Some(NativeCommandModeV1::InspectSourceScrub {
                after: Some(after),
                limit: 1,
            })
        );
        paged[0] = "preflight-native-writer";
        assert!(parse(&paged).is_err());
        Ok(())
    }

    #[test]
    fn native_writer_preflight_requires_only_pinned_config() -> Result<()> {
        let digest = "11".repeat(32);
        let operation = operation_json()?;
        let args = [
            "preflight-native-writer",
            "--config",
            "/tmp/native.json",
            "--config-digest",
            digest.as_str(),
        ];
        let command = parse(&args)?
            .native_command()
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("native writer preflight command missing"))?;
        assert_eq!(command.mode, NativeCommandModeV1::PreflightWriter);
        assert_eq!(command.config_path, PathBuf::from("/tmp/native.json"));
        assert_eq!(
            command.config_digest,
            Some(quanta_index_contract::index::Digest([0x11; 32]))
        );
        command.validate()?;
        assert!(parse(&args[..3]).is_err());
        for (flag, value) in [
            ("--root-nonce", digest.as_str()),
            ("--manifest-operation", operation.as_str()),
            ("--manifest-object", digest.as_str()),
            ("--source-cut-digest", digest.as_str()),
            ("--protected-source-routes", digest.as_str()),
            ("--retired-policy-object", digest.as_str()),
            ("--retired-policy-sha256", digest.as_str()),
            ("--retired-policy-identity-count", "1"),
            ("--catalog-content-digest", digest.as_str()),
            ("--receipt", "/tmp/boot.json"),
            ("--diagnostic-trace", "/tmp/trace.json"),
            ("--state-root", "/tmp/state"),
            ("--selection-path", "/tmp/selection.json"),
            ("--config", "/tmp/other.json"),
            ("--config-digest", digest.as_str()),
        ] {
            let mut mixed = args.to_vec();
            mixed.extend([flag, value]);
            assert!(parse(&mixed).is_err(), "preflight accepted {flag}");
        }
        for subcommand in ["serve-native", "select-native-state", "verify-native-state"] {
            let mut mixed = args.to_vec();
            mixed.push(subcommand);
            assert!(parse(&mixed).is_err(), "preflight accepted {subcommand}");
        }
        for path in ["", "native.json"] {
            let mut invalid = args;
            invalid[2] = path;
            assert!(parse(&invalid).is_err(), "preflight accepted path {path:?}");
        }
        let non_hex_digest = "zz".repeat(32);
        for invalid_digest in ["", "11", non_hex_digest.as_str()] {
            let mut invalid = args;
            invalid[4] = invalid_digest;
            assert!(
                parse(&invalid).is_err(),
                "preflight accepted invalid digest shape"
            );
        }
        Ok(())
    }

    #[test]
    fn history_export_requires_exact_private_binding() -> Result<()> {
        use quanta_index_contract::index::AuxiliaryGenerationKeyV1;
        use quanta_index_contract::{ManifestGeneration, RepoId, RevisionId};
        let generation = AuxiliaryGenerationKeyV1 {
            repo_id: RepoId::new("repo")?,
            revision_id: RevisionId::new("rev")?,
            generation: ManifestGeneration::new(1),
        };
        let generation_json = serde_json::to_string(&generation)?;
        let digest = "11".repeat(32);
        let args = [
            "export-native-history-checkpoint",
            "--selection-path",
            "/tmp/active.json",
            "--expected-current-sha256",
            &digest,
            "--generation-json",
            &generation_json,
            "--config",
            "/tmp/native.json",
            "--config-digest",
            &digest,
        ];
        let parsed = parse(&args)?;
        let export = parsed
            .history_export_command()
            .ok_or_else(|| anyhow::anyhow!("export command absent"))?;
        ensure!(matches!(
            &export.scope,
            super::super::NativeHistoryExportScopeV1::Checkpoint(actual) if actual == &generation
        ));
        ensure!(parsed.into_config().is_err());
        for index in (1..args.len()).step_by(2) {
            let mut missing = args.to_vec();
            drop(missing.drain(index..index + 2));
            ensure!(parse(&missing).is_err());
        }
        let mut mixed = args.to_vec();
        mixed.extend(["--candidate-path", "/tmp/candidate.json"]);
        ensure!(parse(&mixed).is_err());
        let mut mixed_scope = args.to_vec();
        mixed_scope.extend(["--inventory-repo-id", "repo"]);
        ensure!(parse(&mixed_scope).is_err());
        Ok(())
    }

    #[test]
    fn history_export_inventory_requires_exact_private_binding() -> Result<()> {
        use quanta_index_contract::RepoId;
        let digest = "11".repeat(32);
        let args = [
            "export-native-history-checkpoint",
            "--selection-path",
            "/tmp/active.json",
            "--expected-current-sha256",
            &digest,
            "--inventory-repo-id",
            "repo",
            "--config",
            "/tmp/native.json",
            "--config-digest",
            &digest,
        ];
        let parsed = parse(&args)?;
        let export = parsed
            .history_export_command()
            .ok_or_else(|| anyhow::anyhow!("inventory export command absent"))?;
        ensure!(matches!(
            &export.scope,
            super::super::NativeHistoryExportScopeV1::Inventory(actual)
                if actual == &RepoId::new("repo")?
        ));
        ensure!(parsed.into_config().is_err());
        for index in (1..args.len()).step_by(2) {
            let mut missing = args.to_vec();
            drop(missing.drain(index..index + 2));
            ensure!(parse(&missing).is_err());
        }
        ensure!(
            parse(&["--inventory-repo-id", "repo"])
                .unwrap_err()
                .to_string()
                .contains("requires an explicit subcommand")
        );
        ensure!(
            parse(&["serve", "--inventory-repo-id", "repo"])
                .unwrap_err()
                .to_string()
                .contains("requires export-native-history-checkpoint")
        );
        let mut duplicate = args.to_vec();
        duplicate.extend(["--inventory-repo-id", "repo"]);
        ensure!(parse(&duplicate).is_err());
        Ok(())
    }

    #[test]
    fn all_history_export_scopes_are_private_and_exclusive() -> Result<()> {
        let digest = "11".repeat(32);
        let base = [
            "export-native-history-checkpoint",
            "--selection-path",
            "/tmp/active.json",
            "--expected-current-sha256",
            &digest,
            "--config",
            "/tmp/native.json",
            "--config-digest",
            &digest,
        ];
        let mut inventory = base.to_vec();
        inventory.extend(["--all-history-inventory", "true"]);
        ensure!(matches!(
            parse(&inventory)?
                .history_export_command()
                .map(|command| &command.scope),
            Some(super::super::NativeHistoryExportScopeV1::InventoryAll)
        ));
        let mut checkpoint = base.to_vec();
        let generation = quanta_index_contract::index::AuxiliaryGenerationKeyV1 {
            repo_id: quanta_index_contract::RepoId::new("history-only")?,
            revision_id: quanta_index_contract::RevisionId::new("revision")?,
            generation: quanta_index_contract::ManifestGeneration::new(1),
        };
        let generation_json = serde_json::to_string(&generation)?;
        checkpoint.extend(["--all-history-checkpoint-json", &generation_json]);
        ensure!(matches!(
            parse(&checkpoint)?.history_export_command().map(|command| &command.scope),
            Some(super::super::NativeHistoryExportScopeV1::CheckpointAll(actual))
                if actual == &generation
        ));
        let mut mixed = inventory.clone();
        mixed.extend(["--inventory-repo-id", "history-only"]);
        ensure!(parse(&mixed).is_err());
        let mut false_inventory = base.to_vec();
        false_inventory.extend(["--all-history-inventory", "false"]);
        ensure!(parse(&false_inventory).is_err());
        ensure!(parse(&["--all-history-inventory", "true"]).is_err());
        Ok(())
    }

    #[test]
    fn all_native_history_inventory_requires_one_exact_private_scope() -> Result<()> {
        let digest = "11".repeat(32);
        let base = [
            "export-native-history-checkpoint",
            "--selection-path",
            "/tmp/active.json",
            "--expected-current-sha256",
            &digest,
            "--config",
            "/tmp/native.json",
            "--config-digest",
            &digest,
        ];
        let mut args = base.to_vec();
        args.extend(["--all-native-history-inventory", "true"]);
        ensure!(matches!(
            parse(&args)?
                .history_export_command()
                .map(|command| &command.scope),
            Some(super::super::NativeHistoryExportScopeV1::NativeInventoryAll)
        ));
        let mut mixed = args.clone();
        mixed.extend(["--inventory-repo-id", "repo"]);
        ensure!(parse(&mixed).is_err());
        let mut false_inventory = base.to_vec();
        false_inventory.extend(["--all-native-history-inventory", "false"]);
        ensure!(parse(&false_inventory).is_err());
        ensure!(parse(&["--all-native-history-inventory", "true"]).is_err());
        Ok(())
    }

    #[test]
    fn protected_native_export_requires_one_exact_scope() -> Result<()> {
        let digest = "11".repeat(32);
        let args = [
            "export-native-history-checkpoint",
            "--selection-path",
            "/tmp/active.json",
            "--expected-current-sha256",
            &digest,
            "--protected-native-heads",
            "true",
            "--config",
            "/tmp/native.json",
            "--config-digest",
            &digest,
        ];
        let parsed = parse(&args)?;
        ensure!(matches!(
            parsed.history_export_command().map(|export| &export.scope),
            Some(super::super::NativeHistoryExportScopeV1::Protected)
        ));
        for index in (1..args.len()).step_by(2) {
            let mut missing = args.to_vec();
            drop(missing.drain(index..index + 2));
            ensure!(parse(&missing).is_err());
        }
        for conflicting in ["--inventory-repo-id", "--generation-json"] {
            let mut mixed = args.to_vec();
            mixed.extend([conflicting, "repo"]);
            ensure!(parse(&mixed).is_err());
        }
        let mut invalid = args.to_vec();
        invalid[6] = "false";
        ensure!(parse(&invalid).is_err());
        ensure!(parse(&["--protected-native-heads", "true"]).is_err());
        Ok(())
    }

    #[test]
    fn source_export_requires_exact_private_binding() -> Result<()> {
        let digest = "11".repeat(32);
        let args = [
            "export-native-source-snapshot",
            "--selection-path",
            "/tmp/active.json",
            "--expected-current-sha256",
            &digest,
            "--config",
            "/tmp/native.json",
            "--config-digest",
            &digest,
        ];
        let parsed = parse(&args)?;
        let export = parsed
            .source_export_command()
            .ok_or_else(|| anyhow::anyhow!("source export command absent"))?;
        ensure!(export.selection_path == std::path::Path::new("/tmp/active.json"));
        ensure!(!export.source_only_native);
        let mut native = args.to_vec();
        native.push("--source-only-native");
        ensure!(
            parse(&native)?
                .source_export_command()
                .is_some_and(|export| export.source_only_native)
        );
        native.push("--source-only-native");
        ensure!(parse(&native).is_err());
        ensure!(parsed.into_config().is_err());
        for index in (1..args.len()).step_by(2) {
            let mut missing = args.to_vec();
            drop(missing.drain(index..index + 2));
            ensure!(parse(&missing).is_err());
        }
        let mut mixed = args.to_vec();
        mixed.extend(["--candidate-path", "/tmp/candidate.json"]);
        ensure!(parse(&mixed).is_err());
        let mut history_scope = args.to_vec();
        history_scope.extend(["--inventory-repo-id", "repo"]);
        ensure!(parse(&history_scope).is_err());
        Ok(())
    }

    #[test]
    fn recover_native_accepts_one_complete_bound_invocation() -> Result<()> {
        let digest = "11".repeat(32);
        for mode in ["rollback-legacy", "restore-forward"] {
            let result = parse(&[
                "recover-native",
                "--selection-path",
                "/tmp/selection.json",
                "--expected-current-sha256",
                &digest,
                "--candidate-path",
                "/tmp/candidate.json",
                "--expected-candidate-sha256",
                &digest,
                "--mode",
                mode,
                "--config",
                "/tmp/native.json",
                "--config-digest",
                &digest,
                "--parent-executable",
                "/tmp/producer",
                "--parent-executable-sha256",
                &digest,
            ]);
            ensure!(
                result.is_ok(),
                "complete recovery invocation refused: {result:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn recover_native_refuses_missing_duplicate_mixed_and_invalid_bindings() -> Result<()> {
        let digest = "11".repeat(32);
        let args: Vec<String> = [
            "recover-native",
            "--selection-path",
            "/tmp/selection.json",
            "--expected-current-sha256",
            &digest,
            "--candidate-path",
            "/tmp/candidate.json",
            "--expected-candidate-sha256",
            &digest,
            "--mode",
            "rollback-legacy",
            "--config",
            "/tmp/native.json",
            "--config-digest",
            &digest,
            "--parent-executable",
            "/tmp/producer",
            "--parent-executable-sha256",
            &digest,
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let parsed = SearchdCommand::from_args(args.clone())?;
        let recovery = parsed
            .recovery_command()
            .ok_or_else(|| anyhow::anyhow!("lost recovery command"))?;
        ensure!(recovery.selection_path == PathBuf::from("/tmp/selection.json"));
        ensure!(recovery.config_path == PathBuf::from("/tmp/native.json"));
        ensure!(!recovery.settle_published_only);
        ensure!(parsed.native_command().is_none() && parsed.offline_operation().is_none());
        ensure!(parsed.into_config().is_err());
        for index in (1..args.len()).step_by(2) {
            let mut missing = args.clone();
            drop(missing.drain(index..index + 2));
            ensure!(SearchdCommand::from_args(missing).is_err());
            let mut duplicate = args.clone();
            duplicate.extend_from_slice(&args[index..index + 2]);
            ensure!(SearchdCommand::from_args(duplicate).is_err());
            let mut invalid = args.clone();
            invalid[index + 1] = "invalid".into();
            ensure!(SearchdCommand::from_args(invalid).is_err());
        }
        for extra in [
            vec!["serve"],
            vec!["serve-native"],
            vec!["--state-root", "/tmp/state"],
            vec!["--diagnostic-trace", "/tmp/trace"],
            vec!["--receipt", "/tmp/receipt"],
            vec!["--unknown", "1"],
        ] {
            let mut mixed = args.clone();
            mixed.extend(extra.into_iter().map(str::to_owned));
            ensure!(SearchdCommand::from_args(mixed).is_err());
        }
        ensure!(SearchdCommand::from_args(args.into_iter().skip(1)).is_err());
        Ok(())
    }

    #[test]
    fn recover_native_settlement_flag_requires_one_recovery_command() -> Result<()> {
        let digest = "11".repeat(32);
        let mut args: Vec<String> = [
            "recover-native",
            "--selection-path",
            "/tmp/selection.json",
            "--expected-current-sha256",
            &digest,
            "--candidate-path",
            "/tmp/candidate.json",
            "--expected-candidate-sha256",
            &digest,
            "--mode",
            "restore-forward",
            "--config",
            "/tmp/native.json",
            "--config-digest",
            &digest,
            "--parent-executable",
            "/tmp/producer",
            "--parent-executable-sha256",
            &digest,
            "--settle-published-only",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let parsed = SearchdCommand::from_args(args.clone())?;
        ensure!(
            parsed
                .recovery_command()
                .is_some_and(|command| command.settle_published_only)
        );

        let mut duplicate = args.clone();
        duplicate.push("--settle-published-only".into());
        ensure!(SearchdCommand::from_args(duplicate).is_err());
        args.push("true".into());
        ensure!(SearchdCommand::from_args(args).is_err());
        ensure!(
            SearchdCommand::from_args(["serve", "--settle-published-only"].map(str::to_owned))
                .is_err()
        );
        ensure!(
            SearchdCommand::from_args(
                ["export-native-source-snapshot", "--settle-published-only"].map(str::to_owned)
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn native_capture_is_explicit_and_only_allowed_for_service() -> Result<()> {
        let command = parse(&[
            "serve-native",
            "--config",
            "/tmp/native.json",
            "--diagnostic-trace",
            "/tmp/native.jsonl",
        ])?;
        ensure!(command.native_command().is_some());
        ensure!(command.diagnostic_trace_path().is_some());
        let offline = parse(&[
            "verify-native-state",
            "--config",
            "/tmp/native.json",
            "--diagnostic-trace",
            "/tmp/native.jsonl",
        ]);
        ensure!(offline.is_err_and(|error| error.to_string().contains("requires serve")));
        ensure!(parse(&["serve", "serve-native", "--config", "/tmp/native.json"]).is_err());
        Ok(())
    }

    #[test]
    fn trace_output_limit_requires_capture_and_preserves_default() -> Result<()> {
        let default = parse(&[
            "serve-native",
            "--config",
            "/tmp/native.json",
            "--diagnostic-trace",
            "/tmp/native.jsonl",
        ])?;
        ensure!(default.diagnostic_trace_limits().max_output_bytes == 67_108_864);
        let selected = parse(&[
            "serve-native",
            "--config",
            "/tmp/native.json",
            "--diagnostic-trace",
            "/tmp/native.jsonl",
            "--trace-max-output-bytes",
            "1073741824",
        ])?;
        ensure!(selected.diagnostic_trace_limits().max_output_bytes == 1_073_741_824);
        for value in [
            "0",
            "6143",
            "1073741825",
            "-1",
            "true",
            "18446744073709551616",
        ] {
            ensure!(
                parse(&[
                    "serve-native",
                    "--config",
                    "/tmp/native.json",
                    "--diagnostic-trace",
                    "/tmp/native.jsonl",
                    "--trace-max-output-bytes",
                    value,
                ])
                .is_err()
            );
        }
        ensure!(parse(&["serve", "--trace-max-output-bytes", "1073741824"]).is_err());
        ensure!(
            parse(&[
                "serve-native",
                "--config",
                "/tmp/native.json",
                "--diagnostic-trace",
                "/tmp/native.jsonl",
                "--trace-max-output-bytes",
                "6144",
                "--trace-max-output-bytes",
                "6144",
            ])
            .is_err()
        );
        ensure!(
            parse(&[
                "verify-native-state",
                "--config",
                "/tmp/native.json",
                "--diagnostic-trace",
                "/tmp/native.jsonl",
                "--trace-max-output-bytes",
                "6144",
            ])
            .is_err()
        );
        Ok(())
    }

    fn operation_json() -> Result<String> {
        let operation = OperationKey {
            workspace: WorkspaceKey {
                tenant: TenantId([1; 16]),
                collection: CollectionId([2; 16]),
                worktree: WorktreeId([3; 16]),
                slot: SlotId([4; 16]),
            },
            epoch: 5,
            producer: ProducerId([6; 16]),
            stream: StreamId([7; 16]),
            stream_epoch: 8,
            sequence: 9,
        };
        serde_json::to_string(&operation).map_err(Into::into)
    }

    fn identity_args(command: &str) -> Result<Vec<String>> {
        Ok(vec![
            command.into(),
            "--config".into(),
            "/tmp/native.json".into(),
            "--root-nonce".into(),
            "11".repeat(32),
            "--manifest-operation".into(),
            operation_json()?,
            "--manifest-object".into(),
            "22".repeat(32),
            "--source-cut-digest".into(),
            "33".repeat(32),
            "--config-digest".into(),
            "44".repeat(32),
        ])
    }

    fn identity_fixture_arg(args: &[String], index: usize) -> Result<&str> {
        args.get(index)
            .map(String::as_str)
            .ok_or_else(|| anyhow::anyhow!("native identity fixture missing argument {index}"))
    }

    fn identity_fixture_arg_mut(args: &mut [String], index: usize) -> Result<&mut String> {
        args.get_mut(index)
            .ok_or_else(|| anyhow::anyhow!("native identity fixture missing argument {index}"))
    }

    #[test]
    fn single_serve_modes_keep_their_config_boundary() -> Result<()> {
        let legacy = parse(&["serve", "--state-root", "/tmp/state"])?;
        ensure!(legacy.state_root_override == Some(PathBuf::from("/tmp/state")));
        ensure!(legacy.offline_operation().is_none());
        let flags_first = parse(&["--state-root", "/tmp/state", "serve"])?;
        ensure!(flags_first.state_root_override == legacy.state_root_override);
        let native = parse(&["serve-native", "--config", "/tmp/native.json"])?;
        ensure!(native.native_config_path() == Some(&PathBuf::from("/tmp/native.json")));
        ensure!(native.offline_operation().is_none());
        ensure!(native.into_config().is_err());
        Ok(())
    }

    #[test]
    fn missing_subcommand_never_selects_legacy_serve() {
        for args in [
            Vec::<&str>::new(),
            vec!["--state-root", "/tmp/state"],
            vec!["--diagnostic-trace", "/tmp/trace.jsonl"],
        ] {
            let error = parse(&args).expect_err("an explicit subcommand is required");
            assert!(
                error
                    .to_string()
                    .contains("requires an explicit subcommand"),
                "{args:?}: {error}"
            );
        }
    }

    #[test]
    fn single_offline_commands_preserve_operation_and_paths() -> Result<()> {
        for (command, expected) in [
            ("backup-state", OfflineStateOperationV1::Backup),
            ("restore-state", OfflineStateOperationV1::Restore),
        ] {
            let parsed = parse(&[
                command,
                "--source",
                "/tmp/source",
                "--destination",
                "/tmp/dest",
            ])?;
            let offline = parsed
                .offline_operation()
                .ok_or_else(|| anyhow::anyhow!("offline command absent"))?;
            ensure!(offline.operation == expected);
            ensure!(offline.source_root == PathBuf::from("/tmp/source"));
            ensure!(offline.destination_root == Some(PathBuf::from("/tmp/dest")));
        }
        let verified = parse(&["verify-state", "--source", "/tmp/source"])?;
        ensure!(
            verified
                .offline_operation()
                .is_some_and(
                    |command| command.operation == OfflineStateOperationV1::Verify
                        && command.destination_root.is_none()
                )
        );
        Ok(())
    }

    #[test]
    fn duplicate_or_mixed_commands_refuse_before_dispatch() -> Result<()> {
        for args in [
            vec![
                "backup-state",
                "restore-state",
                "--source",
                "/tmp/source",
                "--destination",
                "/tmp/dest",
            ],
            vec![
                "restore-state",
                "backup-state",
                "--source",
                "/tmp/source",
                "--destination",
                "/tmp/dest",
            ],
            vec!["verify-state", "verify-state", "--source", "/tmp/source"],
            vec![
                "serve",
                "backup-state",
                "--source",
                "/tmp/source",
                "--destination",
                "/tmp/dest",
            ],
            vec![
                "backup-state",
                "serve",
                "--source",
                "/tmp/source",
                "--destination",
                "/tmp/dest",
            ],
            vec!["serve", "serve"],
            vec![
                "serve-native",
                "serve-native",
                "--config",
                "/tmp/native.json",
            ],
            vec!["serve", "serve-native", "--config", "/tmp/native.json"],
        ] {
            ensure!(
                parse(&args).is_err(),
                "ambiguous command accepted: {args:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn duplicate_route_paths_refuse_instead_of_overwriting() -> Result<()> {
        for args in [
            vec!["serve", "--state-root", "/tmp/a", "--state-root", "/tmp/b"],
            vec![
                "serve",
                "--diagnostic-trace",
                "/tmp/a",
                "--diagnostic-trace",
                "/tmp/b",
            ],
            vec!["verify-state", "--source", "/tmp/a", "--source", "/tmp/b"],
            vec![
                "backup-state",
                "--source",
                "/tmp/source",
                "--destination",
                "/tmp/a",
                "--destination",
                "/tmp/b",
            ],
            vec!["serve-native", "--config", "/tmp/a", "--config", "/tmp/b"],
        ] {
            ensure!(parse(&args).is_err(), "duplicate route accepted: {args:?}");
        }
        Ok(())
    }

    #[test]
    fn selected_native_launch_and_verification_keep_typed_identity() -> Result<()> {
        let serve_args = identity_args("serve-native")?;
        let serve = SearchdCommand::from_args(serve_args)?;
        let command = serve
            .native_command()
            .ok_or_else(|| anyhow::anyhow!("native command absent"))?;
        ensure!(command.mode == NativeCommandModeV1::Serve);
        ensure!(command.identity.is_some());
        ensure!(command.config_digest.is_some());
        ensure!(command.install_catalog_digest.is_none());
        ensure!(command.select_operation.is_none());

        let mut verify_args = identity_args("verify-native-state")?;
        verify_args.extend(["--catalog-content-digest".into(), "55".repeat(32)]);
        let verify = SearchdCommand::from_args(verify_args)?;
        let verified = verify
            .native_command()
            .ok_or_else(|| anyhow::anyhow!("verification command absent"))?;
        ensure!(verified.mode == NativeCommandModeV1::Verify);
        ensure!(verified.identity == command.identity);
        ensure!(
            verified.install_catalog_digest
                == Some(quanta_index_contract::index::Digest([0x55; 32]))
        );
        ensure!(verified.config_digest == command.config_digest);
        ensure!(verify.native_config_path().is_none());
        ensure!(verify.into_config().is_err());
        Ok(())
    }

    #[test]
    fn unselected_native_serve_can_pin_its_config() -> Result<()> {
        let serve = SearchdCommand::from_args(vec![
            "serve-native-candidate".into(),
            "--config".into(),
            "/tmp/native.json".into(),
            "--config-digest".into(),
            "44".repeat(32),
        ])?;
        let command = serve
            .native_command()
            .ok_or_else(|| anyhow::anyhow!("native command absent"))?;
        ensure!(command.mode == NativeCommandModeV1::ServeCandidate);
        ensure!(command.identity.is_none());
        ensure!(command.config_digest == Some(quanta_index_contract::index::Digest([0x44; 32])));
        Ok(())
    }

    #[test]
    fn native_selection_has_only_its_bounded_inputs() -> Result<()> {
        let operation = operation_json()?;
        let args = vec![
            "select-native-state".into(),
            "--config".into(),
            "/tmp/native.json".into(),
            "--manifest-operation".into(),
            operation,
            "--receipt".into(),
            "/tmp/receipt.json".into(),
            "--config-digest".into(),
            "44".repeat(32),
        ];
        let selected = SearchdCommand::from_args(args)?;
        let command = selected
            .native_command()
            .ok_or_else(|| anyhow::anyhow!("selection command absent"))?;
        ensure!(command.mode == NativeCommandModeV1::Select);
        ensure!(command.identity.is_none());
        ensure!(command.select_operation.is_some());
        ensure!(command.receipt_path.as_ref() == Some(&PathBuf::from("/tmp/receipt.json")));
        ensure!(command.config_digest.is_some());
        ensure!(selected.native_config_path().is_none());
        Ok(())
    }

    #[test]
    fn candidate_native_selection_requires_a_pinned_config() -> Result<()> {
        let mut args = vec![
            "select-native-candidate".into(),
            "--config".into(),
            "/tmp/native.json".into(),
            "--manifest-operation".into(),
            operation_json()?,
            "--receipt".into(),
            "/tmp/receipt.json".into(),
        ];
        ensure!(SearchdCommand::from_args(args.clone()).is_err());
        args.extend(["--config-digest".into(), "44".repeat(32)]);
        ensure!(SearchdCommand::from_args(args.clone()).is_err());
        args.extend([
            "--root-nonce".into(),
            "11".repeat(32),
            "--source-cut-digest".into(),
            "22".repeat(32),
        ]);
        let selected = SearchdCommand::from_args(args.clone())?;
        let command = selected
            .native_command()
            .ok_or_else(|| anyhow::anyhow!("candidate selection command absent"))?;
        ensure!(
            command.mode
                == NativeCommandModeV1::SelectCandidate {
                    root_nonce: [0x11; 32],
                    source_cut_digest: quanta_index_contract::index::Digest([0x22; 32]),
                    protected_source_routes: None,
                    retired_projection_policy: None,
                }
        );
        ensure!(command.config_digest == Some(quanta_index_contract::index::Digest([0x44; 32])));
        args.extend(["--protected-source-routes".into(), "33".repeat(32)]);
        let routed = SearchdCommand::from_args(args)?;
        ensure!(routed.native_command().is_some_and(|command| command.mode
            == NativeCommandModeV1::SelectCandidate {
                root_nonce: [0x11; 32],
                source_cut_digest: quanta_index_contract::index::Digest([0x22; 32]),
                protected_source_routes: Some(quanta_index_contract::index::ObjectRef(
                    quanta_index_contract::index::Digest([0x33; 32])
                )),
                retired_projection_policy: None,
            }));
        Ok(())
    }

    #[test]
    fn public_native_command_fields_cannot_bypass_mode_contract() -> Result<()> {
        let selected_serve = SearchdCommand::from_args(identity_args("serve-native")?)?
            .native_command()
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("selected Serve fixture missing"))?;
        let mut verify_args = identity_args("verify-native-state")?;
        verify_args.extend(["--catalog-content-digest".into(), "55".repeat(32)]);
        let verify = SearchdCommand::from_args(verify_args)?
            .native_command()
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("Verify fixture missing"))?;
        let select = SearchdCommand::from_args(vec![
            "select-native-state".into(),
            "--config".into(),
            "/tmp/native.json".into(),
            "--manifest-operation".into(),
            operation_json()?,
            "--receipt".into(),
            "/tmp/receipt.json".into(),
        ])?
        .native_command()
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("Select fixture missing"))?;
        selected_serve.validate()?;
        verify.validate()?;
        select.validate()?;

        let mut invalid = Vec::new();
        let mut command = selected_serve.clone();
        command.identity = None;
        invalid.push(command);
        let mut command = selected_serve.clone();
        command.config_digest = None;
        invalid.push(command);
        let mut command = selected_serve.clone();
        command.install_catalog_digest = verify.install_catalog_digest;
        invalid.push(command);
        let mut command = selected_serve.clone();
        command.receipt_path = select.receipt_path.clone();
        invalid.push(command);
        let mut command = selected_serve.clone();
        command.select_operation = select.select_operation;
        invalid.push(command);
        let mut command = selected_serve.clone();
        command
            .identity
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("identity missing"))?
            .root_nonce = [0; 32];
        invalid.push(command);
        let mut command = selected_serve.clone();
        command.config_path = PathBuf::from("relative.json");
        invalid.push(command);

        let mut command = verify.clone();
        command.identity = None;
        invalid.push(command);
        let mut command = verify.clone();
        command.config_digest = None;
        invalid.push(command);
        let mut command = verify.clone();
        command.install_catalog_digest = None;
        invalid.push(command);
        let mut command = verify.clone();
        command.receipt_path = select.receipt_path.clone();
        invalid.push(command);
        let mut command = verify;
        command.select_operation = select.select_operation;
        invalid.push(command);

        let mut command = select.clone();
        command.select_operation = None;
        invalid.push(command);
        let mut command = select.clone();
        command.receipt_path = None;
        invalid.push(command);
        let mut command = select.clone();
        command.receipt_path = Some(PathBuf::from("relative.json"));
        invalid.push(command);
        let mut command = select.clone();
        command.identity = selected_serve.identity;
        invalid.push(command);
        let mut command = select;
        command.install_catalog_digest = selected_serve.config_digest;
        invalid.push(command);

        let mut plain = selected_serve;
        plain.identity = None;
        plain.config_digest = None;
        plain.validate()?;
        plain.config_digest = Some(quanta_index_contract::index::Digest([4; 32]));
        invalid.push(plain);
        for command in invalid {
            ensure!(
                command.validate().is_err(),
                "invalid public Native command accepted: {command:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn incomplete_duplicate_or_mixed_native_inputs_refuse_before_root_access() -> Result<()> {
        let complete = identity_args("serve-native")?;
        let mut invalid = Vec::new();
        for missing in [4, 6, 8, 10, 12] {
            let mut args = complete.clone();
            drop(args.drain(missing - 1..=missing));
            invalid.push(args);
        }
        let mut args = complete.clone();
        args.extend(["--config-digest".into(), "44".repeat(32)]);
        invalid.push(args);
        let mut args = complete.clone();
        args.extend(["--catalog-content-digest".into(), "55".repeat(32)]);
        invalid.push(args);
        let mut args = complete.clone();
        args.extend(["--state-root".into(), "/tmp/root".into()]);
        invalid.push(args);
        let mut args = complete.clone();
        args.extend(["verify-state".into(), "--source".into(), "/tmp/root".into()]);
        invalid.push(args);
        let mut args = complete.clone();
        *identity_fixture_arg_mut(&mut args, 4)? = "00".repeat(32);
        invalid.push(args);
        let mut args = complete.clone();
        *identity_fixture_arg_mut(&mut args, 8)? = "a".repeat(63);
        invalid.push(args);
        let mut args = complete.clone();
        *identity_fixture_arg_mut(&mut args, 12)? = "A".repeat(64);
        invalid.push(args);
        let mut args = complete.clone();
        *identity_fixture_arg_mut(&mut args, 6)? = r#"{"workspace":{},"epoch":5}"#.into();
        invalid.push(args);
        let mut args = complete.clone();
        *identity_fixture_arg_mut(&mut args, 6)? = identity_fixture_arg(&complete, 6)?.replacen(
            "\"epoch\":5",
            "\"epoch\":5,\"epoch\":5",
            1,
        );
        invalid.push(args);
        let mut args = complete.clone();
        *identity_fixture_arg_mut(&mut args, 6)? = identity_fixture_arg(&complete, 6)?.replacen(
            "\"epoch\":5",
            "\"epoch\":5,\"extra\":0",
            1,
        );
        invalid.push(args);
        invalid.push(vec![
            "serve-native".into(),
            "--config".into(),
            "relative.json".into(),
        ]);
        invalid.push(vec![
            "serve-native".into(),
            "--config".into(),
            "/tmp/native.json".into(),
            "--config-digest".into(),
            "44".repeat(32),
        ]);
        invalid.push(vec![
            "verify-native-state".into(),
            "--config".into(),
            "/tmp/native.json".into(),
        ]);
        invalid.push(vec![
            "select-native-state".into(),
            "--config".into(),
            "/tmp/native.json".into(),
            "--manifest-operation".into(),
            operation_json()?,
            "--receipt".into(),
            "relative.json".into(),
        ]);
        invalid.push(vec![
            "select-native-state".into(),
            "--config".into(),
            "/tmp/native.json".into(),
            "--manifest-operation".into(),
            operation_json()?,
            "--receipt".into(),
            "/tmp/receipt.json".into(),
            "--root-nonce".into(),
            "11".repeat(32),
        ]);
        for args in invalid {
            ensure!(
                SearchdCommand::from_args(args.clone()).is_err(),
                "invalid native input accepted: {args:?}"
            );
        }
        Ok(())
    }
}
