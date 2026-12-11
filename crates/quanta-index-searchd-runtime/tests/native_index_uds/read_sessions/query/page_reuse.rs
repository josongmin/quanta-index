//! 09.4b: retained text pages reuse the session's cached rank order.
//!
//! The first page of a `(view, instance, query)` computes the full ranked
//! order once and caches it in the session; later pages binary-search their
//! cursor in that order and project only their own rows. The oracle is the
//! same daemon with the cache disabled, which re-scans on every page: every
//! page must be byte-identical. Work is read from the per-request telemetry
//! and checked against the algorithm, with its constants counted from the
//! sequences themselves rather than guessed:
//!
//! - a re-scanned page costs the whole-union scan `S` plus the projection of
//!   its own rows; a cached owner page costs only that same projection. So
//!   `re-scanned - cached` is one constant `D` (the scan) on every later
//!   page, whatever rows or map-node alignment the page has, and `D` grows
//!   with `N` while the cached page does not pay it;
//! - a cached path page also binary-searches its cursor: at most
//!   `ceil(log2(groups + 1))` probes, each one record read, no more than one
//!   row's projection, so its difference varies by at most that much;
//! - the first page is the re-scan's first page plus the capture, which reads
//!   nothing: reading to the end costs one scan plus the row projections.
//!
//! Path pages compare their per-row `CodeSearch` witnesses and excerpts too:
//! a cached row restores the witness captured with the order.

use super::*;
use quanta_index_contract::RepoId;
use quanta_index_contract::native_protocol::{
    NativeCodeSearchMatch, NativeReadSessionId, NativeReadSessionStatus, NativeTextPage,
    NativeTextPathCursorV1, NativeTextPathPageV1,
};
use quanta_index_sdk::native_uds::native_code_search_request;
use quanta_index_searchd_runtime::native::NativeRetainedReadWork;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

const REPOSITORY: &str = "repo-pages";
const PAGE: u32 = 4;
const RANK_BOUNDARY_PAGE: u32 = 16;
const RANK_BOUNDARY_PUBLICATION: u64 = 256;

/// Body `i`: `alpha` one to three times and `beta` zero to four times, so
/// BM25 and the Legacy `CodeSearch` score both vary and tie.
fn body(ordinal: u64) -> String {
    let alpha = ["alpha ", "alpha alpha ", "alpha alpha alpha "];
    let beta = [
        "",
        "beta ",
        "beta beta ",
        "beta beta beta ",
        "beta beta beta beta ",
    ];
    let pick = |table: &[&'static str], modulus: u64| -> &'static str {
        ordinal
            .checked_rem(modulus)
            .and_then(|index| table.get(usize::try_from(index).map_or(usize::MAX, |index| index)))
            .copied()
            .map_or("", |piece| piece)
    };
    format!("{}{}\n", pick(&alpha, 3), pick(&beta, 5))
}

/// Publish `count` repository Sources `doc-<i>.rs`.
fn publish<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    count: u64,
) -> TestResult<quanta_index_contract::index::ViewRef> {
    let configured = create_text_workspace(client)?;
    let ingress = client.begin_input(operation(2), &budget())?;
    let mut mutations = Vec::new();
    let mut ordinal = 0_u64;
    while ordinal < count {
        let mut inputs = Vec::new();
        let mut owners = Vec::new();
        while ordinal < count && inputs.len() < 64 {
            ordinal = ordinal.checked_add(1).ok_or("ordinal overflow")?;
            inputs.push(SourceInput {
                path: format!("doc-{ordinal:04}.rs"),
                bytes: body(ordinal).into_bytes(),
                text: SourceTextAdmission::Utf8 {
                    policy: Digest([31; 32]),
                },
                language: None,
            });
            let mut stable = [0_u8; 16];
            let (prefix, _) = stable.split_at_mut(8);
            prefix.copy_from_slice(&ordinal.to_be_bytes());
            owners.push(OwnerKey {
                producer: ingress.operation.producer,
                stable_id: StableOwnerId(stable),
            });
        }
        let NativeIndexResponse::StagedSources(staged) = client.request(
            NativeIndexRequest::StageRepositorySources {
                ingress,
                repository: RepoId::new(REPOSITORY)?,
                inputs,
            },
            &budget(),
        )?
        else {
            return Err("sources were not staged".into());
        };
        if staged.len() != owners.len() {
            return Err("one input must stage one Source".into());
        }
        for (owner, source) in owners.into_iter().zip(staged) {
            mutations.push(OwnerMutation {
                owner,
                expected: None,
                next: Some(source),
            });
        }
    }
    let request = prepare_text_mutations_in_ingress(client, configured, ingress, mutations)?;
    // A loaded host may outlast one protocol step; settle the outcome.
    crate::publication_settle::submit_and_settle(client, &request, || {
        RequestBudgetV1::for_duration(Duration::from_secs(600))
    })
}

/// Publish a large uniform rank corpus in bounded Source advances. Each
/// operation has its own staging and settlement deadline.
fn publish_rank_boundary<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    count: u64,
) -> TestResult<quanta_index_contract::index::ViewRef> {
    let mut view = create_text_workspace(client)?;
    for start in (0..count).step_by(usize::try_from(RANK_BOUNDARY_PUBLICATION)?) {
        let end = start.saturating_add(RANK_BOUNDARY_PUBLICATION).min(count);
        let sequence = start
            .checked_div(RANK_BOUNDARY_PUBLICATION)
            .and_then(|page| page.checked_add(2))
            .ok_or("rank boundary publication sequence overflow")?;
        let ingress = client.begin_input(operation(sequence), &budget())?;
        let mut mutations = Vec::new();
        for first in (start..end).step_by(64) {
            let last = first.saturating_add(64).min(end);
            let inputs = (first..last)
                .map(|index| {
                    let ordinal = index.checked_add(1).ok_or("source ordinal overflow")?;
                    Ok(SourceInput {
                        path: format!("doc-{ordinal:04}.rs"),
                        bytes: b"alpha\n".to_vec(),
                        text: SourceTextAdmission::Utf8 {
                            policy: Digest([31; 32]),
                        },
                        language: None,
                    })
                })
                .collect::<TestResult<Vec<_>>>()?;
            let NativeIndexResponse::StagedSources(staged) = client.request(
                NativeIndexRequest::StageRepositorySources {
                    ingress,
                    repository: RepoId::new(REPOSITORY)?,
                    inputs,
                },
                &budget(),
            )?
            else {
                return Err("rank boundary Sources were not staged".into());
            };
            let batch_len = usize::try_from(last.checked_sub(first).ok_or("batch underflow")?)?;
            if staged.len() != batch_len {
                return Err("rank boundary staging lost a Source".into());
            }
            for (index, source) in (first..last).zip(staged) {
                let ordinal = index.checked_add(1).ok_or("source ordinal overflow")?;
                let mut stable = [0_u8; 16];
                let (prefix, _) = stable.split_at_mut(8);
                prefix.copy_from_slice(&ordinal.to_be_bytes());
                mutations.push(OwnerMutation {
                    owner: OwnerKey {
                        producer: ingress.operation.producer,
                        stable_id: StableOwnerId(stable),
                    },
                    expected: None,
                    next: Some(source),
                });
            }
        }
        let staging = RequestBudgetV1::for_duration(Duration::from_secs(120));
        let request = prepare_text_mutations_in_ingress_with_budget(
            client, view, ingress, mutations, &staging,
        )?;
        view = crate::publication_settle::submit_and_settle(client, &request, || {
            RequestBudgetV1::for_duration(Duration::from_secs(300))
        })?;
    }
    Ok(view)
}

#[derive(Debug)]
struct RankBoundaryObservation {
    bytes: Vec<u8>,
    reads: u64,
    posting_calls: u64,
    rank_used: u64,
}

fn rank_boundary_page(
    client: &NativeUdsClient<std::path::PathBuf>,
    session: &NativeReadSessionStatus,
    count: u64,
    after: Option<NativeTextPathCursorV1>,
    observed: &Mutex<Vec<NativeRetainedReadWork>>,
) -> TestResult<(NativeTextPathPageV1, RankBoundaryObservation)> {
    let before = observed_len(observed)?;
    let page = client.search_text_path_page_in_read_session(
        session,
        native_text_spec().instance,
        native_text_request("alpha select:path", RANK_BOUNDARY_PAGE),
        after.clone(),
        &RequestBudgetV1::for_duration(Duration::from_secs(120)),
    )?;
    let reported = observed
        .lock()
        .map_err(|_poison| "rank boundary observer poisoned")?
        .get(before..)
        .map(<[NativeRetainedReadWork]>::to_vec)
        .ok_or("rank boundary observation lost")?;
    let [work] = reported.as_slice() else {
        return Err("one rank boundary page must report one observation".into());
    };
    assert!(work.succeeded);
    assert_eq!(work.session, session.session);
    assert_eq!(page.session, session.session);
    assert_eq!(page.ranked.ranking.view, session.view);
    assert_eq!(page.ranked.ranking.matched, count);
    let expected_remaining = if after.is_some() {
        count
            .checked_sub(u64::from(RANK_BOUNDARY_PAGE))
            .ok_or("page exceeds corpus")?
    } else {
        count
    };
    assert_eq!(page.remaining, expected_remaining);
    assert_eq!(
        page.ranked.ranking.hits.len(),
        usize::try_from(RANK_BOUNDARY_PAGE)?
    );
    assert_eq!(
        page.ranked.repositories.len(),
        page.ranked.ranking.hits.len()
    );
    assert!(page.ranked.ranking.exhaustive);
    let cursor = page.after.as_ref().ok_or("rank boundary cursor missing")?;
    // All documents have identical content and one repository. The public
    // tie-break therefore makes the first two pages a fixed path sequence.
    let page_size = u64::from(RANK_BOUNDARY_PAGE);
    let first_ordinal = if after.is_some() {
        page_size.saturating_add(1)
    } else {
        1
    };
    let end = first_ordinal.saturating_add(page_size);
    for ((hit, repository), ordinal) in page
        .ranked
        .ranking
        .hits
        .iter()
        .zip(&page.ranked.repositories)
        .zip(first_ordinal..end)
    {
        assert_eq!(repository.as_str(), REPOSITORY);
        assert_eq!(hit.path, format!("doc-{ordinal:04}.rs"));
    }
    assert_eq!(cursor.repository.as_str(), REPOSITORY);
    assert_eq!(cursor.path, format!("doc-{:04}.rs", end.saturating_sub(1)));
    let visits = work
        .query_visits
        .ok_or("rank boundary visit counters missing")?;
    assert!(!visits.overflowed);
    let mut canonical = page.clone();
    canonical.session = NativeReadSessionId([0; 32]);
    let sample = RankBoundaryObservation {
        bytes: serde_json::to_vec(&canonical)?,
        reads: work.query.reads,
        posting_calls: visits.posting_calls,
        rank_used: work.rank_share.used,
    };
    Ok((page, sample))
}

/// First page, identical first-page replay and the next page of one pinned
/// Native `select:path` query. No full 4,097-row pagination is needed.
fn rank_boundary_mode(
    root: &std::path::Path,
    socket: &std::path::Path,
    published: Option<quanta_index_contract::index::ViewRef>,
    count: u64,
    share: u64,
) -> TestResult<(
    quanta_index_contract::index::ViewRef,
    [RankBoundaryObservation; 3],
)> {
    let observed = Arc::new(Mutex::new(Vec::new()));
    let service = read_session_service_with_config(
        root,
        socket,
        Duration::from_secs(180),
        NativeReadSessionConfig {
            text_order_memory: share,
            ..NativeReadSessionConfig::default()
        },
    )?;
    let rank_share = service.rank_share_observation();
    let sink = Arc::clone(&observed);
    service.observe_retained_read_work(Arc::new(move |work| {
        if let Ok(mut log) = sink.lock() {
            log.push(work);
        }
    }))?;
    let running = NativeServiceGuard::start(service);
    let primary = (|| -> TestResult<_> {
        let client = NativeUdsClient::new(socket.to_path_buf());
        let view = match published {
            Some(view) => view,
            None => publish_rank_boundary(&client, count)?,
        };
        let mut session =
            client.open_read_session(ViewSelection::Exact(view), [91; 32], &budget())?;
        session = client.renew_read_session(&session, &budget())?;
        let (first, first_observation) =
            rank_boundary_page(&client, &session, count, None, &observed)?;
        session = client.renew_read_session(&session, &budget())?;
        let (repeat, repeat_observation) =
            rank_boundary_page(&client, &session, count, None, &observed)?;
        assert_eq!(first, repeat, "first page replay changed its result");
        session = client.renew_read_session(&session, &budget())?;
        let (next, next_observation) =
            rank_boundary_page(&client, &session, count, first.after.clone(), &observed)?;
        assert_ne!(first, next, "next page repeated the first page");
        assert_ne!(first.after, next.after);
        for hit in &next.ranked.ranking.hits {
            assert!(
                first
                    .ranked
                    .ranking
                    .hits
                    .iter()
                    .all(|earlier| earlier.path != hit.path),
                "next page repeated a path"
            );
        }
        let _released = client.release_read_session(&session, &budget())?;
        assert_eq!(
            rank_share.observe().ok_or("rank share unavailable")?.used,
            0,
            "Release retained a rank order"
        );
        Ok((
            view,
            [first_observation, repeat_observation, next_observation],
        ))
    })();
    let stopped = running.stop();
    let pages = primary?;
    stopped?;
    Ok(pages)
}

/// The Source-predicate candidate bound is not the size of a ranked result.
/// A plain Native term may match 4,097 paths; the current optional full-order
/// cache retains 4,096 rows and abandons the next row without changing pages.
#[test]
#[ignore = "heavy: two retained 4,096/4,097-Source revisions; run with `just rust-test-native-path-rank-boundary`"]
fn retained_path_rank_order_boundary_4096_4097_keeps_exact_pages() -> TestResult {
    let share = u64::try_from(std::mem::size_of::<
        quanta_index_lexical::native::TextRankEntry,
    >())?
    .checked_mul(4_096)
    .ok_or("rank boundary share overflow")?;
    for count in [4_096_u64, 4_097] {
        let root = private_root()?;
        let socket = root.path().join("native.sock");
        // Restart on the same published Source cut: the cache setting is the
        // only input changed between these two public SDK paths.
        let (view, scanned) = rank_boundary_mode(root.path(), &socket, None, count, 0)?;
        let (cached_view, funded) =
            rank_boundary_mode(root.path(), &socket, Some(view), count, share)?;
        assert_eq!(cached_view, view);
        for (index, (without, with)) in scanned.iter().zip(&funded).enumerate() {
            assert_eq!(with.bytes, without.bytes, "{count} page {index} changed");
            assert_eq!(without.rank_used, 0, "disabled cache held an order");
            assert!(
                without.posting_calls > 0,
                "{count} page {index} did not scan"
            );
        }
        let [scanned_first, scanned_repeat, _] = &scanned;
        let [funded_first, funded_repeat, _] = &funded;
        assert_eq!(scanned_first.bytes, scanned_repeat.bytes);
        assert_eq!(funded_first.bytes, funded_repeat.bytes);
        assert_eq!(
            funded_first.reads, scanned_first.reads,
            "capture added reads"
        );
        assert!(
            funded_first.posting_calls > 0,
            "initial page skipped its scan"
        );
        if count == 4_096 {
            for (index, page) in funded.iter().enumerate() {
                assert_eq!(page.rank_used, share, "page {index} lost its full order");
            }
            for (index, (with, without)) in funded.iter().zip(&scanned).enumerate().skip(1) {
                assert_eq!(with.posting_calls, 0, "page {index} re-scanned");
                assert!(
                    with.reads < without.reads,
                    "page {index} did not save reads"
                );
            }
        } else {
            for (index, (with, without)) in funded.iter().zip(&scanned).enumerate() {
                assert_eq!(with.rank_used, 0, "page {index} held a partial order");
                assert!(with.posting_calls > 0, "page {index} skipped validation");
                assert_eq!(with.reads, without.reads, "page {index} did not re-scan");
            }
        }
    }
    Ok(())
}

fn code_search_first_page_at_work_limit(
    root: &std::path::Path,
    published: Option<quanta_index_contract::index::ViewRef>,
    limits: WorkLimits,
    text_order_memory: u64,
) -> TestResult<(
    quanta_index_contract::index::ViewRef,
    NativeTextPathPageV1,
    NativeRetainedReadWork,
)> {
    let socket = root.join("native.sock");
    let observed = Arc::new(Mutex::new(Vec::new()));
    let service = read_session_service_configured(
        root,
        &socket,
        Duration::from_secs(60),
        None,
        limits,
        test_reclaim_config(),
        NativeReadSessionConfig {
            text_order_memory,
            ..NativeReadSessionConfig::default()
        },
        |reader| reader,
    )?;
    let sink = Arc::clone(&observed);
    service.observe_retained_read_work(Arc::new(move |work| {
        if let Ok(mut rows) = sink.lock() {
            rows.push(work);
        }
    }))?;
    let running = NativeServiceGuard::start(service);
    let result = (|| -> TestResult<_> {
        let client = NativeUdsClient::new(socket);
        let view = match published {
            Some(view) => view,
            None => publish(&client, 22)?,
        };
        let session = client.open_read_session(ViewSelection::Exact(view), [92; 32], &budget())?;
        let mut page = client.search_text_path_page_in_read_session(
            &session,
            native_text_spec().instance,
            native_code_search_request("alpha", PAGE),
            None,
            &budget(),
        )?;
        page.validate_code_search()?;
        assert_eq!(page.ranked.ranking.hits.len(), usize::try_from(PAGE)?);
        assert_eq!(page.code_search.len(), usize::try_from(PAGE)?);
        assert!(page.code_search.iter().all(|matched| matches!(
            matched,
            Some(NativeCodeSearchMatch::Content {
                excerpt: Some(_),
                ..
            })
        )));
        let work = {
            let rows = observed
                .lock()
                .map_err(|_poison| "work observer poisoned")?;
            let [work] = rows.as_slice() else {
                return Err("expected one CodeSearch page observation".into());
            };
            *work
        };
        assert!(work.succeeded);
        assert_eq!(work.session, session.session);
        let _released = client.release_read_session(&session, &budget())?;
        page.session = NativeReadSessionId([0; 32]);
        Ok((view, page, work))
    })();
    let stopped = running.stop();
    let result = result?;
    stopped?;
    Ok(result)
}

#[test]
fn optional_path_order_cannot_spend_code_search_excerpt_budget() -> TestResult {
    let root = private_root()?;
    let limits = work_limits();
    let share = NativeReadSessionConfig::default().text_order_memory;
    let (view, scanned, scan_work) =
        code_search_first_page_at_work_limit(root.path(), None, limits, 0)?;
    let (_, cached, cache_work) =
        code_search_first_page_at_work_limit(root.path(), Some(view), limits, share)?;
    assert_eq!(cached, scanned);
    assert!(cache_work.rank_share.used > 0);
    assert!(cache_work.query.bytes > scan_work.query.bytes);
    assert_eq!(cache_work.query.reads, scan_work.query.reads);

    // The same view and query can afford exactly the scan and mandatory
    // response. A pre-excerpt sort would spend some of these paid bytes.
    let exact_work = WorkLimits {
        bytes: scan_work.query.bytes,
        ..limits
    };
    let (_, tight, tight_work) =
        code_search_first_page_at_work_limit(root.path(), Some(view), exact_work, share)?;
    assert_eq!(tight, scanned);
    assert_eq!(tight_work.rank_share.used, 0);
    assert_eq!(tight_work.query, scan_work.query);
    Ok(())
}

/// One page's canonical bytes with the session handle normalized, and the
/// query reads it charged.
type Paged = (Vec<u8>, u64);

fn query_reads(
    observed: &Mutex<Vec<NativeRetainedReadWork>>,
    before: usize,
    session: NativeReadSessionId,
) -> TestResult<u64> {
    let reported = observed
        .lock()
        .map_err(|_poison| "observer poisoned")?
        .get(before..)
        .map(<[NativeRetainedReadWork]>::to_vec)
        .ok_or("observation lost")?;
    let [work] = reported.as_slice() else {
        return Err("one page must report one observation".into());
    };
    assert!(work.succeeded);
    assert_eq!(work.session, session);
    Ok(work.query.reads)
}

fn query_bytes(observed: &Mutex<Vec<NativeRetainedReadWork>>, before: usize) -> TestResult<u64> {
    Ok(observed
        .lock()
        .map_err(|_poison| "observer poisoned")?
        .get(before)
        .ok_or("observation lost")?
        .query
        .bytes)
}

fn observed_len(observed: &Mutex<Vec<NativeRetainedReadWork>>) -> TestResult<usize> {
    Ok(observed
        .lock()
        .map_err(|_poison| "observer poisoned")?
        .len())
}

/// Read every owner-ranked page of `alpha`, then every `CodeSearch` file page.
fn read_all(
    client: &NativeUdsClient<std::path::PathBuf>,
    view: quanta_index_contract::index::ViewRef,
    observed: &Mutex<Vec<NativeRetainedReadWork>>,
) -> TestResult<(Vec<Paged>, Vec<Paged>)> {
    let mut session = client.open_read_session(ViewSelection::Exact(view), [81; 32], &budget())?;
    let instance = native_text_spec().instance;
    let mut owner_pages = Vec::new();
    let mut after = None;
    loop {
        // The caller owns its lease on a loaded host; renewal is not a query.
        session = client.renew_read_session(&session, &budget())?;
        let before = observed_len(observed)?;
        let mut page: NativeTextPage = client.search_text_page_in_read_session(
            &session,
            instance,
            native_text_request("alpha", PAGE),
            after,
            &budget(),
        )?;
        let reads = query_reads(observed, before, session.session)?;
        after = page.after;
        page.session = NativeReadSessionId([0; 32]);
        owner_pages.push((serde_json::to_vec(&page)?, reads));
        if after.is_none() {
            break;
        }
    }
    let mut path_pages = Vec::new();
    let mut after = None;
    loop {
        session = client.renew_read_session(&session, &budget())?;
        let before = observed_len(observed)?;
        let mut page: NativeTextPathPageV1 = client.search_text_path_page_in_read_session(
            &session,
            instance,
            native_code_search_request("alpha", PAGE),
            after.clone(),
            &budget(),
        )?;
        let reads = query_reads(observed, before, session.session)?;
        page.validate_code_search()?;
        // Every row's body holds `alpha` on its single line, so each row
        // carries a five-byte line-1 content witness with its excerpt: the
        // byte comparison covers the witness and the excerpt of every row.
        assert_eq!(page.code_search.len(), page.ranked.ranking.hits.len());
        for matched in &page.code_search {
            let Some(NativeCodeSearchMatch::Content {
                start,
                end,
                start_line: 1,
                end_line: 1,
                excerpt: Some(_),
            }) = matched
            else {
                return Err(format!("row witness differs: {matched:?}").into());
            };
            assert_eq!(end.checked_sub(*start), Some(5));
        }
        after.clone_from(&page.after);
        page.session = NativeReadSessionId([0; 32]);
        path_pages.push((serde_json::to_vec(&page)?, reads));
        if after.is_none() {
            break;
        }
    }
    let _released = client.release_read_session(&session, &budget())?;
    Ok((owner_pages, path_pages))
}

/// Publish `count` Sources and read all pages with `text_order_memory`
/// declared for cached orders (`0`: no cache).
fn run(count: u64, text_order_memory: u64) -> TestResult<(Vec<Paged>, Vec<Paged>)> {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let observed = Arc::new(Mutex::new(Vec::new()));
    let service = read_session_service_with_config(
        root.path(),
        &socket,
        Duration::from_secs(60),
        NativeReadSessionConfig {
            text_order_memory,
            ..NativeReadSessionConfig::default()
        },
    )?;
    let sink = Arc::clone(&observed);
    service.observe_retained_read_work(Arc::new(move |work| {
        if let Ok(mut observed) = sink.lock() {
            observed.push(work);
        }
    }))?;
    let running = NativeServiceGuard::start(service);
    let primary = (|| -> TestResult<_> {
        let client = NativeUdsClient::new(socket.clone());
        let view = publish(&client, count)?;
        read_all(&client, view, &observed)
    })();
    let stopped = running.stop();
    let pages = primary?;
    stopped?;
    Ok(pages)
}

struct CancelCompletedTextQuery {
    reader: NativeTextReader,
    cancel: Arc<AtomicBool>,
}

impl IndexQueryPort<PlannedTextRead, TextReadResult> for CancelCompletedTextQuery {
    fn validate_instance(&self, instance: &InstanceSpec) -> Result<(), IndexError> {
        self.reader.validate_instance(instance)
    }

    fn validate_searchable(
        &self,
        owner: OwnerKey,
        source: Option<ObjectRef>,
        context: &mut QueryReadContext<'_>,
    ) -> Result<(), IndexError> {
        self.reader.validate_searchable(owner, source, context)
    }

    fn reservation(&self, request: &PlannedTextRead) -> Result<ResourceNeed, IndexError> {
        self.reader.reservation(request)
    }

    fn query(
        &self,
        request: &PlannedTextRead,
        context: &mut QueryReadContext<'_>,
    ) -> Result<QueryOutcome<TextReadResult>, IndexError> {
        let outcome = self.reader.query(request, context)?;
        if self.cancel.swap(false, Ordering::AcqRel) {
            assert_eq!(outcome.result().matched, 1_024);
            context.budget.request().cancel_handle().cancel();
        }
        Ok(outcome)
    }
}

/// Two distinct queries share one session and a share large enough for one
/// order, but not both. Each query's second page must use its own capture.
fn run_replacement(text_order_memory: u64) -> TestResult<([Vec<Paged>; 2], Paged, [u64; 2])> {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let observed = Arc::new(Mutex::new(Vec::new()));
    let cancel = Arc::new(AtomicBool::new(false));
    let service = super::super::read_session_service_configured(
        root.path(),
        &socket,
        Duration::from_secs(60),
        None,
        work_limits(),
        test_reclaim_config(),
        NativeReadSessionConfig {
            text_order_memory,
            ..NativeReadSessionConfig::default()
        },
        |reader| CancelCompletedTextQuery {
            reader,
            cancel: Arc::clone(&cancel),
        },
    )?;
    let sink = Arc::clone(&observed);
    service.observe_retained_read_work(Arc::new(move |work| {
        if let Ok(mut observed) = sink.lock() {
            observed.push(work);
        }
    }))?;
    let running = NativeServiceGuard::start(service);
    let primary = (|| -> TestResult<_> {
        let client = NativeUdsClient::new(socket.clone());
        let view = publish(&client, 1_280)?;
        let mut session =
            client.open_read_session(ViewSelection::Exact(view), [82; 32], &budget())?;
        let instance = native_text_spec().instance;
        assert_ne!(
            quanta_index_contract::native_protocol::native_text_query_digest(
                instance,
                &native_text_request("alpha", PAGE)
            )
            .map_err(std::io::Error::other)?,
            quanta_index_contract::native_protocol::native_text_query_digest(
                instance,
                &native_text_request("beta", PAGE)
            )
            .map_err(std::io::Error::other)?
        );
        let mut pages = [Vec::new(), Vec::new()];
        let mut first_page_bytes = [0; 2];
        let mut alpha_after = None;
        let mut mismatched_alpha = None;
        for (term_index, (term, term_pages)) in
            ["alpha", "beta"].into_iter().zip(&mut pages).enumerate()
        {
            let mut after = None;
            for page_index in 0..2 {
                session = client.renew_read_session(&session, &budget())?;
                let before = observed_len(&observed)?;
                let mut page: NativeTextPage = client.search_text_page_in_read_session(
                    &session,
                    instance,
                    native_text_request(term, PAGE),
                    after,
                    &budget(),
                )?;
                let reads = query_reads(&observed, before, session.session)?;
                if page_index == 0 {
                    first_page_bytes[term_index] = query_bytes(&observed, before)?;
                }
                after = page.after;
                page.session = NativeReadSessionId([0; 32]);
                term_pages.push((serde_json::to_vec(&page)?, reads));
                assert!(after.is_some(), "{term} must have a second page");
                if term_index == 0 && page_index == 0 {
                    // An unadmitted first page must leave the existing order warm.
                    let refused = client.search_text_page_in_read_session(
                        &session,
                        quanta_index_contract::index::IndexInstanceId([0xff; 16]),
                        native_text_request("alpha", PAGE),
                        None,
                        &budget(),
                    );
                    assert!(matches!(refused, Err(NativeUdsError::Refused(error))
                        if error.code == NativeIndexErrorCode::SnapshotUnavailable));
                    cancel.store(true, Ordering::Release);
                    let cancelled = client.search_text_page_in_read_session(
                        &session,
                        instance,
                        native_text_request("beta", PAGE),
                        None,
                        &budget(),
                    );
                    assert!(matches!(cancelled, Err(NativeUdsError::Refused(error))
                        if error.code == NativeIndexErrorCode::Cancelled));
                    assert!(!cancel.load(Ordering::Acquire));
                }
                if term_index == 0 && page_index == 1 {
                    alpha_after = after;
                }
                if term_index == 1 && page_index == 0 {
                    // A mismatched continuation cannot evict the new B order.
                    session = client.renew_read_session(&session, &budget())?;
                    let before = observed_len(&observed)?;
                    let mut old: NativeTextPage = client.search_text_page_in_read_session(
                        &session,
                        instance,
                        native_text_request("alpha", PAGE),
                        alpha_after,
                        &budget(),
                    )?;
                    let reads = query_reads(&observed, before, session.session)?;
                    old.session = NativeReadSessionId([0; 32]);
                    mismatched_alpha = Some((serde_json::to_vec(&old)?, reads));
                }
            }
        }
        let _released = client.release_read_session(&session, &budget())?;
        Ok((
            pages,
            mismatched_alpha.ok_or("mismatched continuation absent")?,
            first_page_bytes,
        ))
    })();
    let stopped = running.stop();
    let pages = primary?;
    stopped?;
    Ok(pages)
}

fn bytes(pages: &[Paged]) -> Vec<&[u8]> {
    pages.iter().map(|(page, _)| page.as_slice()).collect()
}

fn ceil_log2(value: u64) -> u64 {
    u64::from(u64::BITS.saturating_sub(value.saturating_sub(1).leading_zeros()))
}

/// `re-scanned - cached` reads of every later page.
fn differences(scanned: &[Paged], cached: &[Paged]) -> Vec<i128> {
    scanned
        .iter()
        .zip(cached)
        .skip(1)
        .map(|((_, scanned), (_, cached))| i128::from(*scanned).saturating_sub(i128::from(*cached)))
        .collect()
}

#[test]
fn cached_pages_equal_rescanned_pages_and_cost_only_their_rows() -> TestResult {
    let mut scans = Vec::new();
    for count in [22_u64, 86] {
        let (cached_owner, cached_path) =
            run(count, NativeReadSessionConfig::default().text_order_memory)?;
        let (scanned_owner, scanned_path) = run(count, 0)?;
        let reads = |pages: &[Paged]| pages.iter().map(|(_, reads)| *reads).collect::<Vec<_>>();
        let context = format!(
            "N={count} cached owner {:?} scanned owner {:?} cached path {:?} scanned path {:?}",
            reads(&cached_owner),
            reads(&scanned_owner),
            reads(&cached_path),
            reads(&scanned_path),
        );
        #[expect(
            clippy::print_stdout,
            reason = "the measured reads are this test's report"
        )]
        {
            println!("{context}");
        }
        // Byte-identical pages, cursors and exact counts, page by page.
        assert_eq!(bytes(&cached_owner), bytes(&scanned_owner), "{context}");
        assert_eq!(bytes(&cached_path), bytes(&scanned_path), "{context}");
        let pages = usize::try_from(count.div_ceil(u64::from(PAGE)))?;
        assert_eq!(cached_owner.len(), pages, "{context}");
        assert_eq!(cached_path.len(), pages, "{context}");
        // The first page is the same scan; capturing reads nothing more.
        assert_eq!(
            cached_owner.first().map(|page| page.1),
            scanned_owner.first().map(|page| page.1),
            "{context}"
        );
        assert_eq!(
            cached_path.first().map(|page| page.1),
            scanned_path.first().map(|page| page.1),
            "{context}"
        );
        // Every later cached owner page skips exactly the scan `D`.
        let owner = differences(&scanned_owner, &cached_owner);
        let scan = *owner.first().ok_or("no later page")?;
        assert!(scan > 0, "{context}");
        assert!(
            owner.iter().all(|difference| *difference == scan),
            "{context}"
        );
        scans.push(scan);
        // A cached path page skips its scan, less at most its cursor search:
        // `ceil(log2(groups + 1))` probes, each no dearer than one projected
        // row, which costs at most a later owner page divided by its rows.
        let path = differences(&scanned_path, &cached_path);
        assert!(path.iter().all(|difference| *difference > 0), "{context}");
        let row = i128::from(
            cached_owner
                .iter()
                .skip(1)
                .map(|(_, reads)| *reads)
                .max()
                .ok_or("no later page")?
                .div_ceil(u64::from(PAGE)),
        );
        let spread = path
            .iter()
            .max()
            .ok_or("no later page")?
            .saturating_sub(*path.iter().min().ok_or("no later page")?);
        assert!(
            spread <= i128::from(ceil_log2(count.saturating_add(1))).saturating_mul(row),
            "{context}"
        );
    }
    // The skipped scan grows with the corpus; the cached page does not pay it.
    assert!(
        scans.is_sorted_by(|smaller, larger| smaller < larger),
        "{scans:?}"
    );
    Ok(())
}

#[test]
fn first_page_replaces_a_different_cached_order_with_one_order_share() -> TestResult {
    let share = u64::try_from(std::mem::size_of::<
        quanta_index_lexical::native::TextRankEntry,
    >())?
    .checked_mul(1_280)
    .ok_or("rank order share overflow")?;
    let ([cached_alpha, cached_beta], cached_mismatch, cached_first_bytes) =
        run_replacement(share)?;
    let ([scanned_alpha, scanned_beta], scanned_mismatch, scanned_first_bytes) =
        run_replacement(0)?;
    assert_eq!(cached_first_bytes, scanned_first_bytes);
    assert_eq!(bytes(&cached_alpha), bytes(&scanned_alpha));
    assert_eq!(bytes(&cached_beta), bytes(&scanned_beta));
    assert_eq!(cached_alpha[0].1, scanned_alpha[0].1);
    assert!(cached_alpha[1].1 < scanned_alpha[1].1);
    assert_eq!(cached_beta[0].1, scanned_beta[0].1);
    assert!(cached_beta[1].1 < scanned_beta[1].1);
    assert_eq!(cached_mismatch, scanned_mismatch);
    Ok(())
}

#[test]
fn released_and_expired_sessions_return_rank_share_once() -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    // Give each RPC the fixture's normal budget. The pin's own lease is
    // exercised separately when the second session stops renewing it.
    let lease = Duration::from_secs(30);
    // One rank capture allocates its first 256-row chunk, even for a small
    // corpus. The two sessions below must contend for exactly one capture.
    let share = u64::try_from(std::mem::size_of::<
        quanta_index_lexical::native::TextRankEntry,
    >())?
    .checked_mul(256)
    .ok_or("rank order share overflow")?;
    let observed = Arc::new(Mutex::new(Vec::new()));
    let service = read_session_service_with_config(
        root.path(),
        &socket,
        lease,
        NativeReadSessionConfig {
            text_order_memory: share,
            ..NativeReadSessionConfig::default()
        },
    )?;
    let rank_share = service.rank_share_observation();
    assert_eq!(
        rank_share.observe(),
        Some(
            quanta_index_searchd_runtime::native::NativeTextOrderShareUsage {
                capacity: share,
                used: 0,
                invalid: false,
            }
        )
    );
    let sink = Arc::clone(&observed);
    service.observe_retained_read_work(Arc::new(move |work| {
        if let Ok(mut log) = sink.lock() {
            log.push(work);
        }
    }))?;
    let running = NativeServiceGuard::start(service);
    let primary = (|| -> TestResult {
        let client = NativeUdsClient::new(socket);
        let view = publish(&client, 22)?;
        let open = |key| client.open_read_session(ViewSelection::Exact(view), [key; 32], &budget());
        let pages = |session: &NativeReadSessionStatus| -> TestResult<[Paged; 2]> {
            let read = |after| -> TestResult<_> {
                let before = observed_len(&observed)?;
                let mut page = client.search_text_page_in_read_session(
                    session,
                    native_text_spec().instance,
                    native_text_request("alpha", PAGE),
                    after,
                    &budget(),
                )?;
                let reads = query_reads(&observed, before, session.session)?;
                page.session = NativeReadSessionId([0; 32]);
                Ok((page, reads))
            };
            let (first, first_reads) = read(None)?;
            let after = first.after.ok_or("first page did not return a cursor")?;
            let (second, second_reads) = read(Some(after))?;
            Ok([
                (serde_json::to_vec(&first)?, first_reads),
                (serde_json::to_vec(&second)?, second_reads),
            ])
        };

        let observed_rank_share = || -> TestResult<_> {
            observed
                .lock()
                .map_err(|_poison| "observer poisoned".into())
                .and_then(|log| {
                    log.last()
                        .map(|work| work.rank_share)
                        .ok_or_else(|| "missing retained query observation".into())
                })
        };

        let first = open(83)?;
        let cached = pages(&first)?;
        assert_eq!(observed_rank_share()?.used, share);
        {
            let log = observed.lock().map_err(|_poison| "observer poisoned")?;
            let pages = log
                .get(log.len().checked_sub(2).ok_or("missing pages")?..)
                .ok_or("missing cached page observations")?;
            let first = pages[0].query_visits.ok_or("missing first-page visits")?;
            let cached = pages[1].query_visits.ok_or("missing cached-page visits")?;
            assert!(first.posting_calls > 0);
            assert_eq!(cached.posting_calls, 0);
            assert_eq!(first.body_fetches, 0);
            assert_eq!(cached.body_fetches, 0);
            assert!(!first.overflowed && !cached.overflowed);
        }
        assert_eq!(
            rank_share
                .observe()
                .ok_or("rank share not configured")?
                .used,
            share
        );
        let second = open(84)?;
        let contended = pages(&second)?;
        assert_eq!(observed_rank_share()?.used, share);
        {
            let log = observed.lock().map_err(|_poison| "observer poisoned")?;
            let pages = log
                .get(log.len().checked_sub(2).ok_or("missing pages")?..)
                .ok_or("missing contended page observations")?;
            for page in pages {
                let visits = page.query_visits.ok_or("missing contended-page visits")?;
                assert!(visits.posting_calls > 0);
                assert_eq!(visits.body_fetches, 0);
                assert!(!visits.overflowed);
            }
        }
        assert_eq!(
            rank_share
                .observe()
                .ok_or("rank share not configured")?
                .used,
            share
        );
        assert_eq!(bytes(&cached), bytes(&contended));
        assert_eq!(cached[0].1, contended[0].1);
        assert!(cached[1].1 < contended[1].1);

        let ack = client.release_read_session(&first, &budget())?;
        assert_eq!(ack.0.state, NativeReadSessionState::Released);
        assert_eq!(
            rank_share
                .observe()
                .ok_or("rank share not configured")?
                .used,
            0
        );
        let second = client.renew_read_session(&second, &budget())?;
        assert_eq!(pages(&second)?, cached, "Release withheld the rank share");
        assert_eq!(
            rank_share
                .observe()
                .ok_or("rank share not configured")?
                .used,
            share
        );
        assert_eq!(client.release_read_session(&first, &budget())?, ack);
        let third = open(85)?;
        assert_eq!(
            pages(&third)?,
            contended,
            "Release replay returned the second session's charge"
        );
        let _released = client.release_read_session(&third, &budget())?;
        assert_eq!(
            rank_share
                .observe()
                .ok_or("rank share not configured")?
                .used,
            share,
            "second session lost its charge before the expiry check"
        );

        let deadline = Instant::now()
            .checked_add(lease + Duration::from_secs(8))
            .ok_or("read-session expiry deadline overflow")?;
        loop {
            assert!(Instant::now() < deadline, "expiry did not settle");
            let status = client.read_session_status(&second, &RequestBudgetV1::until(deadline))?;
            if status.state == NativeReadSessionState::Released {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            rank_share
                .observe()
                .ok_or("rank share not configured")?
                .used,
            0
        );
        assert!(matches!(
            client.release_read_session(&second, &budget()),
            Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::SnapshotUnavailable
        ));
        let successor = open(86)?;
        assert_eq!(pages(&successor)?, cached, "expiry withheld the rank share");
        assert_eq!(
            rank_share
                .observe()
                .ok_or("rank share not configured")?
                .used,
            share
        );
        let (_released, remaining) = client.release_read_session(&successor, &budget())?;
        assert!(!remaining);
        assert_eq!(
            rank_share
                .observe()
                .ok_or("rank share not configured")?
                .used,
            0
        );
        Ok(())
    })();
    let stopped = running.stop();
    primary?;
    stopped
}

/// An order its declared share cannot fund is dropped, never a refusal.
///
/// A share of one byte funds no order, so every page re-ranks exactly as
/// with no cache, page for page in bytes and in reads.
#[test]
fn an_unfunded_order_re_ranks_every_page_with_identical_results() -> TestResult {
    let (unfunded_owner, unfunded_path) = run(22, 1)?;
    let (scanned_owner, scanned_path) = run(22, 0)?;
    let reads = |pages: &[Paged]| pages.iter().map(|(_, reads)| *reads).collect::<Vec<_>>();
    assert_eq!(bytes(&unfunded_owner), bytes(&scanned_owner));
    assert_eq!(bytes(&unfunded_path), bytes(&scanned_path));
    assert_eq!(reads(&unfunded_owner), reads(&scanned_owner));
    assert_eq!(reads(&unfunded_path), reads(&scanned_path));
    Ok(())
}

/// A share the Interactive plan cannot hold refuses the configuration.
///
/// The order share is part of the registry's one Interactive grant, so the
/// refusal comes before any session exists; the same registry without the
/// share is admitted.
#[test]
fn an_order_share_beyond_the_interactive_plan_is_refused_at_configuration() -> TestResult {
    let root = private_root()?;
    let sessions = NativeReadSessionConfig {
        global_limit: 256,
        ..NativeReadSessionConfig::default()
    };
    let share = NativeReadSessionConfig::full_text_order_memory(sessions.global_limit)?;
    // The read-session test plan gives the Interactive class 64 MiB.
    assert!(share > 67_108_864, "{share}");
    let refused = read_session_service_with_config(
        root.path(),
        &root.path().join("refused.sock"),
        Duration::from_secs(60),
        NativeReadSessionConfig {
            text_order_memory: share,
            ..sessions
        },
    );
    assert!(
        matches!(
            refused
                .as_ref()
                .map_err(|error| error.downcast_ref::<IndexError>()),
            Err(Some(IndexError::ResourceLimited))
        ),
        "{:?}",
        refused.err()
    );
    let admitted = read_session_service_with_config(
        root.path(),
        &root.path().join("admitted.sock"),
        Duration::from_secs(60),
        NativeReadSessionConfig {
            text_order_memory: 0,
            ..sessions
        },
    )?;
    drop(admitted);
    Ok(())
}
