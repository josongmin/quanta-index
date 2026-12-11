//! Independent FULL comparison for the bounded Small Off fixture.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, ensure};
use quanta_index_contract::index::{
    Digest, OwnerMutation, SourceTextAdmission, ViewRef, ViewSelection,
};
use quanta_index_contract::native_protocol::NativeTextHit;
use quanta_index_contract::{QueryConstraintSetV1, TextQueryRequest, TextQuerySyntax};
use quanta_index_sdk::native_uds::{BorrowedSourceInput, NativeUdsClient};
use serde_json::{Value, json};

use super::{
    DELTA_TOKEN, NativeCorpusTextLayout, NativeDaemon, NativeDelta, NativeExecutable,
    NativeForegroundWorkload, ProductXfsProfile, PublicationAudit, PublicationLabel,
    advance_staged, budget, configure_text_index_with_layout, create_workspace, hex_sha256,
    native_config, operation, owner, text_spec,
};
use crate::source_fixture::file_query_token;
use crate::source_fixture::{SCALE_QUERY_TOKEN, ScopedFile, repo_query_token};

pub(super) struct RankedQueries {
    view: ViewRef,
    rows: Vec<(String, Vec<NativeTextHit>)>,
}

/// Read the two exact DELTA views after both measured daemons have drained.
/// This process never runs in the timed lifecycle or its sampler windows.
pub(super) fn collect_after_measurement(
    executable: &NativeExecutable,
    config: &Path,
    socket: &Path,
    (edited, reopened): (ViewRef, ViewRef),
    file_count: usize,
    delta: NativeDelta,
) -> Result<(RankedQueries, RankedQueries, Duration)> {
    let stderr = config.with_file_name("full-parity-readback.stderr");
    let daemon = NativeDaemon::start(executable, config, socket, None, 0, &stderr)?;
    let client = NativeUdsClient::new(socket.to_path_buf());
    let ranks = (|| {
        let observed = client.read_view(
            ViewSelection::Latest {
                workspace: reopened.workspace,
                epoch: reopened.epoch,
            },
            &budget(),
        )?;
        ensure!(
            observed.identity == reopened,
            "independent FULL readback found a different reopened head"
        );
        let started = Instant::now();
        let edited = collect(&client, edited, file_count, delta, false)?;
        let reopened = collect(&client, reopened, file_count, delta, true)?;
        Ok((edited, reopened, started.elapsed()))
    })();
    finish_daemon(daemon, ranks, &stderr)
}

fn collect(
    client: &NativeUdsClient,
    view: ViewRef,
    file_count: usize,
    delta: NativeDelta,
    deleted_first: bool,
) -> Result<RankedQueries> {
    let first = if deleted_first { 1 } else { 0 };
    let survivors = file_count
        .checked_sub(first)
        .context("Small FULL oracle corpus is empty")?;
    let mut queries = vec![
        (SCALE_QUERY_TOKEN.into(), survivors),
        (repo_query_token(0), survivors),
        (
            DELTA_TOKEN.into(),
            if delta.rename { 0 } else { delta.files - first },
        ),
    ];
    for index in 0..file_count {
        queries.push((
            file_query_token(0, u32::try_from(index)?),
            if index < first { 0 } else { 1 },
        ));
    }
    let rows = queries
        .into_iter()
        .map(|(query, count)| {
            let hits = ranked(client, view, &query, count)?;
            Ok((query, hits))
        })
        .collect::<Result<_>>()?;
    Ok(RankedQueries { view, rows })
}

pub(super) fn verify(
    executable: &NativeExecutable,
    updated: RankedQueries,
    corpus: &[ScopedFile],
    workload: NativeForegroundWorkload,
    writer: (NativeCorpusTextLayout, &ProductXfsProfile),
    deleted_first: bool,
) -> Result<Value> {
    let start = Instant::now();
    let RankedQueries { view, rows } = updated;
    let first = if deleted_first { 1 } else { 0 };
    let survivors = corpus
        .get(first..)
        .context("Small FULL oracle corpus is empty")?;
    let (layout, xfs) = writer;
    let temp = xfs.tempdir()?;
    let state = temp.path().join("state");
    let socket = ProductXfsProfile::service_socket(temp.path(), "oracle")?;
    let config_path = temp.path().join("native.json");
    let mut config = native_config(&state, &socket, workload);
    layout.configure(&mut config);
    xfs.configure(&mut config)?;
    let sqlite_temp = xfs.prepare_root(&state, &socket)?;
    fs::write(&config_path, serde_json::to_vec(&config)?)?;
    fs::set_permissions(&config_path, fs::Permissions::from_mode(0o600))?;
    ProductXfsProfile::preflight(executable.path(), &config_path, &sqlite_temp)?;
    let stderr = temp.path().join("daemon.stderr");
    let daemon = NativeDaemon::start(executable, &config_path, &socket, None, 0, &stderr)?;
    let full_client = NativeUdsClient::new(socket);
    let results = (|| -> Result<_> {
        let genesis = create_workspace(&full_client)?;
        let mut publications = PublicationAudit::default();
        let configured =
            configure_text_index_with_layout(&full_client, genesis, &mut publications, layout)?;
        let build_started = Instant::now();
        let ingress = full_client.begin_input(operation(2), &budget())?;
        let paths: Vec<_> = survivors
            .iter()
            .map(|file| format!("{}/{}", file.source_repo_id, file.repo_relative_path))
            .collect();
        let inputs: Vec<_> = survivors
            .iter()
            .zip(&paths)
            .map(|(file, path)| BorrowedSourceInput {
                path,
                bytes: file.content.as_bytes(),
                text: SourceTextAdmission::Utf8 {
                    policy: Digest([31; 32]),
                },
                language: None,
            })
            .collect();
        let refs = full_client.stage_sources_borrowed(ingress, &inputs, &budget())?;
        ensure!(
            refs.len() == survivors.len(),
            "independent FULL omitted staged sources"
        );
        let mutations = refs
            .iter()
            .enumerate()
            .map(|(index, reference)| {
                Ok(OwnerMutation {
                    owner: owner(index + first)?,
                    expected: None,
                    next: Some(*reference),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let full = advance_staged(
            &full_client,
            ingress,
            configured,
            mutations,
            1,
            PublicationLabel {
                phase: "independent_full",
                cycle: None,
            },
            &mut publications,
        )?;
        let build_elapsed = build_started.elapsed();

        let mut evidence = Vec::with_capacity(rows.len());
        let mut query_elapsed = Duration::ZERO;
        for (query, actual) in rows {
            let count = actual.len();
            let query_started = Instant::now();
            let expected = ranked(&full_client, full, &query, count)?;
            query_elapsed += query_started.elapsed();
            if count == paths.len() {
                ensure!(
                    expected
                        .iter()
                        .map(|hit| &hit.path)
                        .collect::<BTreeSet<_>>()
                        == paths.iter().collect(),
                    "independent FULL paths differ from the final corpus for {query}"
                );
            }
            for (delta, full) in actual.iter().zip(&expected) {
                ensure!(
                    delta.path == full.path
                        && delta.owner == full.owner
                        && delta.source == full.source
                        && delta.score.get().to_bits() == full.score.get().to_bits(),
                    "DELTA/reopen differs from independent FULL for {query}: DELTA={delta:?}, FULL={full:?}"
                );
            }
            evidence.push(json!({
                "query": query,
                "matched": count,
                "delta_ranked": rank_evidence(&actual)?,
                "full_ranked": rank_evidence(&expected)?,
            }));
        }
        Ok((evidence, build_elapsed, query_elapsed))
    })();
    let (results, build_elapsed, query_elapsed) = finish_daemon(daemon, results, &stderr)?;
    Ok(json!({
        "status": "VERIFIED",
        "scope": if deleted_first { "reopened_after_delete" } else { "published_delta" },
        "observed_view": view,
        "file_count": survivors.len(),
        "wall_ms": start.elapsed().as_secs_f64() * 1000.0,
        "build_ms": build_elapsed.as_secs_f64() * 1000.0,
        "query_ms": query_elapsed.as_secs_f64() * 1000.0,
        "queries": results,
    }))
}

fn finish_daemon<T>(daemon: NativeDaemon, result: Result<T>, stderr: &Path) -> Result<T> {
    match (result, daemon.stop(&mut None)) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(error), Ok(())) | (Ok(_), Err(error)) => {
            Err(super::daemon_diagnostic::attach(error, stderr))
        }
        (Err(error), Err(stop_error)) => Err(error.context(format!(
            "independent FULL drain also failed: {stop_error:#}"
        ))),
    }
}

fn rank_evidence(hits: &[NativeTextHit]) -> Result<Vec<Value>> {
    hits.iter()
        .map(|hit| {
            let identity = serde_json::to_vec(&(hit.owner, hit.source))?;
            Ok(json!({
                "path": hit.path,
                "score_bits": format!("{:016x}", hit.score.get().to_bits()),
                "owner_source_sha256": hex_sha256(&identity),
            }))
        })
        .collect()
}

fn ranked(
    client: &NativeUdsClient,
    view: ViewRef,
    query: &str,
    count: usize,
) -> Result<Vec<NativeTextHit>> {
    let result = client.search_text(
        ViewSelection::Exact(view),
        text_spec().instance,
        TextQueryRequest {
            syntax: TextQuerySyntax::Native,
            query_text: query.into(),
            constraints: QueryConstraintSetV1::unconstrained(),
            generation: None,
            generation_selector: None,
            top_k: 32,
            cursor: None,
        },
        &budget(),
    )?;
    ensure!(
        result.view == view
            && result.exhaustive
            && result.matched == u64::try_from(count)?
            && result.hits.len() == count,
        "expected {count} exhaustive matches at the requested view for {query}, got {result:?}"
    );
    Ok(result.hits)
}
