//! Native text matches end to end: SDK, UDS, read sessions and the reader.
//!
//! Every golden below is the output of `rg --json --no-config --sort path`
//! (ripgrep 15.1.0) over a directory holding exactly `CORPUS`, reduced to
//! `(path, absolute_offset + submatch.start, absolute_offset + submatch.end)`.
//! The flags per golden are `-F -s`, `-F -i` or `-s`, as named. Each row
//! was then checked by hand against the byte layout noted on `CORPUS`.

use super::*;
use quanta_index_contract::index::ViewRef;
use quanta_index_contract::native_protocol::{
    NativeIndexRequestEnvelope, NativeIndexResponseEnvelope, NativeReadSessionRequest,
    NativeReadSessionStatus, NativeTextMatchCase, NativeTextMatchCompletion, NativeTextMatchPage,
    NativeTextMatchPattern, NativeTextMatchQuery, NativeTextMatchesRequest,
};
use quanta_index_contract::{ContinuationTokenV2, NativeSourceIdentity};
use quanta_index_core::index::WorkUsage;
use quanta_index_sdk::{ConnectOptions, NativeTextMatchesResponse, QuantaIndex};
use quanta_index_searchd_runtime::native::NativeRetainedReadWork;
use std::sync::Mutex;

/// The fixed fixture and its byte layout.
///
/// `a.rs`: line 1 is bytes 0..19 (`needle` at 0, 7 and the adjacent 13),
/// line 2 starts at 20 (`NEEDLE` at 24, `needle` at 31).
/// `crlf.txt`: line 1 is `needle\r` at 0..7, line 2 `xneedle\r` at 8..16.
/// `utf8.md`: `é` and `É` are two bytes each; line 1 is 0..20 (`café` at 0,
/// `CAFÉ` at 6, `café` at 12), line 2 starts at 21 (`néedle`, then `needle`
/// at 29).
const CORPUS: [(&str, &str); 3] = [
    ("a.rs", "needle needleneedle\nfoo NEEDLE needle\n"),
    ("crlf.txt", "needle\r\nxneedle\r\n"),
    (
        "utf8.md",
        "caf\u{e9} CAF\u{c9} caf\u{e9}ine\nn\u{e9}edle needle\n",
    ),
];

type Golden = &'static [(&'static str, u64, u64)];

/// `rg -F -s needle`.
const NEEDLE_SENSITIVE: Golden = &[
    ("a.rs", 0, 6),
    ("a.rs", 7, 13),
    ("a.rs", 13, 19),
    ("a.rs", 31, 37),
    ("crlf.txt", 0, 6),
    ("crlf.txt", 9, 15),
    ("utf8.md", 29, 35),
];
/// `rg -F -i needle`.
const NEEDLE_INSENSITIVE: Golden = &[
    ("a.rs", 0, 6),
    ("a.rs", 7, 13),
    ("a.rs", 13, 19),
    ("a.rs", 24, 30),
    ("a.rs", 31, 37),
    ("crlf.txt", 0, 6),
    ("crlf.txt", 9, 15),
    ("utf8.md", 29, 35),
];
/// `rg -s 'needle.$'`: the `\r` before `\n` belongs to the line.
const CRLF_LINE_END: Golden = &[("crlf.txt", 0, 7), ("crlf.txt", 9, 16)];
/// `rg -F -s café`.
const CAFE_SENSITIVE: Golden = &[("utf8.md", 0, 5), ("utf8.md", 12, 17)];
/// `rg -F -i café`: simple case folding pairs `É` with `é`.
const CAFE_INSENSITIVE: Golden = &[("utf8.md", 0, 5), ("utf8.md", 6, 11), ("utf8.md", 12, 17)];

fn query(pattern: NativeTextMatchPattern, case: NativeTextMatchCase) -> NativeTextMatchQuery {
    NativeTextMatchQuery {
        pattern,
        case,
        constraints: QueryConstraintSetV1::unconstrained(),
    }
}

fn literal(text: &str, case: NativeTextMatchCase) -> NativeTextMatchQuery {
    query(NativeTextMatchPattern::Literal(text.into()), case)
}

/// Publish `CORPUS` as owners 1, 2 and 3 in one Source advance.
fn publish_corpus<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
) -> TestResult<(ViewRef, Vec<NativeSourceIdentity>)> {
    publish_text_corpus(client, &CORPUS)
}

fn publish_text_corpus<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    corpus: &[(&str, &str)],
) -> TestResult<(ViewRef, Vec<NativeSourceIdentity>)> {
    let configured = create_text_workspace(client)?;
    let ingress = client.begin_input(operation(2), &budget())?;
    let mut mutations = Vec::new();
    let mut sources = Vec::new();
    for (stable_id, &(path, text)) in (1_u8..).zip(corpus) {
        let source = stage_text_source_in_ingress(client, ingress, path, text, None)?;
        let owner = OwnerKey {
            producer: ingress.operation.producer,
            stable_id: StableOwnerId([stable_id; 16]),
        };
        mutations.push(OwnerMutation {
            owner,
            expected: None,
            next: Some(source),
        });
        sources.push(NativeSourceIdentity { owner, source });
    }
    let request = prepare_text_mutations_in_ingress(client, configured, ingress, mutations)?;
    Ok((published(&client.submit(request, &budget())?)?, sources))
}

fn sdk(socket: &std::path::Path) -> TestResult<QuantaIndex> {
    Ok(QuantaIndex::connect(ConnectOptions::from_native_socket(
        socket.to_path_buf(),
        ViewSelection::Latest {
            workspace: workspace(),
            epoch: 1,
        },
    ))?)
}

/// The `(path, start, end)` rows of one page; every row is unscoped and
/// carries the published Source identity of its path.
fn rows(
    matches: &[quanta_index_contract::native_protocol::NativeTextMatch],
    sources: &[(&str, NativeSourceIdentity)],
) -> TestResult<Vec<(String, u64, u64)>> {
    let mut rows = Vec::new();
    for row in matches {
        if row.repository.is_some() {
            return Err(format!("unscoped corpus returned a repository: {row:?}").into());
        }
        let expected = sources
            .iter()
            .find(|(path, _)| *path == row.path)
            .map(|(_, source)| *source)
            .ok_or_else(|| format!("unknown path {}", row.path))?;
        if row.native_source != expected {
            return Err(format!("{} carries another Source identity", row.path).into());
        }
        rows.push((row.path.clone(), row.range.start, row.range.end));
    }
    Ok(rows)
}

fn golden(rows: Golden) -> Vec<(String, u64, u64)> {
    rows.iter()
        .map(|(path, start, end)| ((*path).to_owned(), *start, *end))
        .collect()
}

/// Read every page of `query` through the SDK; each page must read `view`.
fn all_pages(
    client: &QuantaIndex,
    query: &NativeTextMatchQuery,
    limit: u32,
    view: ViewRef,
) -> TestResult<Vec<NativeTextMatchesResponse>> {
    let mut pages = Vec::new();
    let mut after: Option<ContinuationTokenV2> = None;
    loop {
        let page = client
            .lexical()
            .matches(query.clone(), limit, after.as_ref())?;
        assert_eq!(page.view, view);
        after.clone_from(&page.next_cursor);
        pages.push(page);
        if after.is_none() {
            return Ok(pages);
        }
    }
}

fn named<'a>(
    paths: impl IntoIterator<Item = &'a str>,
    sources: &[NativeSourceIdentity],
) -> Vec<(&'a str, NativeSourceIdentity)> {
    paths.into_iter().zip(sources.iter().copied()).collect()
}

type ObservedMatchPage = (NativeTextMatchPage, WorkUsage);

fn watch_match_work(
    service: &NativeIndexService,
) -> TestResult<Arc<Mutex<Vec<NativeRetainedReadWork>>>> {
    let observed = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&observed);
    service.observe_retained_read_work(Arc::new(move |work| {
        if let Ok(mut observations) = sink.lock() {
            observations.push(work);
        }
    }))?;
    Ok(observed)
}

fn with_match_order_share<T>(
    share: u64,
    corpus: &[(&str, &str)],
    run: impl FnOnce(
        &NativeUdsClient<std::path::PathBuf>,
        ViewRef,
        &[NativeSourceIdentity],
        &Mutex<Vec<NativeRetainedReadWork>>,
    ) -> TestResult<T>,
) -> TestResult<T> {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let service = read_session_service_with_config(
        root.path(),
        &socket,
        Duration::from_secs(60),
        NativeReadSessionConfig {
            text_match_order_memory: share,
            ..NativeReadSessionConfig::default()
        },
    )?;
    let observed = watch_match_work(&service)?;
    let running = NativeServiceGuard::start(service);
    let primary = (|| {
        let client = NativeUdsClient::new(socket);
        let (view, sources) = publish_text_corpus(&client, corpus)?;
        run(&client, view, &sources, observed.as_ref())
    })();
    let stopped = running.stop();
    let result = primary?;
    stopped?;
    Ok(result)
}

fn match_request(view: ViewRef) -> NativeTextMatchesRequest {
    NativeTextMatchesRequest {
        protected_scope: None,
        selection: ViewSelection::Exact(view),
        instance: native_text_spec().instance,
        query: literal("needle", NativeTextMatchCase::Sensitive),
        after: None,
        limit: 2,
    }
}

fn observe_match_page(
    client: &NativeUdsClient<std::path::PathBuf>,
    session: &NativeReadSessionStatus,
    request: &NativeTextMatchesRequest,
    observed: &Mutex<Vec<NativeRetainedReadWork>>,
) -> TestResult<ObservedMatchPage> {
    let page = client.search_text_matches_in_read_session(session, request, &budget())?;
    let work = take_match_work(session, observed)?;
    assert!(work.succeeded);
    Ok((page, work.query))
}

fn take_match_work(
    session: &NativeReadSessionStatus,
    observed: &Mutex<Vec<NativeRetainedReadWork>>,
) -> TestResult<NativeRetainedReadWork> {
    let work = observed
        .lock()
        .map_err(|_poison| "matches work observer poisoned")?
        .pop()
        .ok_or("matches page did not report its work")?;
    assert_eq!(work.session, session.session);
    Ok(work)
}

fn observed_match_pages(share: u64) -> TestResult<Vec<ObservedMatchPage>> {
    with_match_order_share(share, &CORPUS, |client, view, _sources, observed| {
        let session = client.open_read_session(ViewSelection::Exact(view), [63; 32], &budget())?;
        let mut request = match_request(view);
        let mut pages = Vec::new();
        for _page in 0..4 {
            let (page, work) = observe_match_page(client, &session, &request, observed)?;
            request.after.clone_from(&page.next);
            pages.push((page, work));
        }
        assert!(request.after.is_none());

        // Offset 8 points inside the second occurrence, whose real start is 7.
        let mut forged = pages
            .first()
            .and_then(|(page, _reads)| page.next.clone())
            .ok_or("first page did not produce a cursor")?;
        assert_eq!(forged.start, 7);
        forged.start = 8;
        request.after = Some(forged);
        let refusal = client.search_text_matches_in_read_session(&session, &request, &budget());
        assert!(
            matches!(&refusal, Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::Conflict),
            "session did not reject a forged match anchor: {refusal:?}"
        );
        let _released = client.release_read_session(&session, &budget())?;
        Ok(pages)
    })
}

#[test]
fn match_order_reuse_reduces_reads_and_preserves_refusals() -> TestResult {
    let uncached = observed_match_pages(0)?;
    let denied = observed_match_pages(1)?;
    let cached = observed_match_pages(16 * 1024)?;
    assert_eq!(uncached, denied);
    for (page_index, ((cold_page, cold_work), (warm_page, warm_work))) in
        uncached.iter().zip(&cached).enumerate()
    {
        assert_eq!(cold_page, warm_page);
        if page_index == 0 {
            assert_eq!(cold_work.reads, warm_work.reads);
        } else {
            assert!(
                warm_work.reads < cold_work.reads,
                "page {page_index} repeated candidate reads"
            );
        }
    }

    // The only extra byte work of the first page is the funded order copy.
    // Re-run with exactly one order's share, so a second session can capture
    // only after the first session releases its slot.
    let cold_first = uncached.first().ok_or("no uncached first page")?.1;
    let cached_first = cached.first().ok_or("no cached first page")?.1;
    let one_order = cached_first
        .bytes
        .checked_sub(cold_first.bytes)
        .filter(|bytes| *bytes > 0)
        .ok_or("first page did not charge its order copy")?;
    with_match_order_share(one_order, &CORPUS, |client, view, _sources, observed| {
        let first = client.open_read_session(ViewSelection::Exact(view), [64; 32], &budget())?;
        let second = client.open_read_session(ViewSelection::Exact(view), [65; 32], &budget())?;
        let request = match_request(view);
        let (_, funded) = observe_match_page(client, &first, &request, observed)?;
        let (cold_page, blocked) = observe_match_page(client, &second, &request, observed)?;
        assert_eq!(funded.bytes, cached_first.bytes);
        assert_eq!(blocked.bytes, cold_first.bytes);
        let mut continuation = request.clone();
        continuation.after.clone_from(&cold_page.next);
        let (cold_suffix, cold_work) =
            observe_match_page(client, &second, &continuation, observed)?;

        let (released, _) = client.release_read_session(&first, &budget())?;
        assert_eq!(released.state, NativeReadSessionState::Released);
        let (warm_page, refunded) = observe_match_page(client, &second, &request, observed)?;
        assert_eq!(cold_page, warm_page);
        assert_eq!(refunded.bytes, cached_first.bytes);
        let mut foreign = request.clone();
        foreign.instance = quanta_index_contract::index::IndexInstanceId([0xff; 16]);
        let refusal = client.search_text_matches_in_read_session(&second, &foreign, &budget());
        assert!(matches!(refusal, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable));
        let refused = take_match_work(&second, observed)?;
        assert!(!refused.succeeded);
        let (warm_suffix, warm_work) =
            observe_match_page(client, &second, &continuation, observed)?;
        assert_eq!(cold_suffix, warm_suffix);
        assert!(warm_work.reads < cold_work.reads);
        let _released = client.release_read_session(&second, &budget())?;
        Ok(())
    })
}

#[test]
fn emitted_regex_cursor_reuses_the_same_line_search_anchor() -> TestResult {
    with_match_order_share(16 * 1024, &CORPUS, |client, view, _sources, observed| {
        let session = client.open_read_session(ViewSelection::Exact(view), [66; 32], &budget())?;
        let mut request = match_request(view);
        request.query = query(
            NativeTextMatchPattern::Regex("needle".into()),
            NativeTextMatchCase::Sensitive,
        );
        let (first, _) = observe_match_page(client, &session, &request, observed)?;
        let anchor = first.next.ok_or("first regex page has no cursor")?;
        assert_eq!(anchor.start, 7);
        request.after = Some(anchor);

        let (resumed, resumed_work) = observe_match_page(client, &session, &request, observed)?;
        assert_ne!(
            resumed.next.as_ref(),
            request.after.as_ref(),
            "second page must replace the previously emitted anchor"
        );
        let (replayed, replayed_work) = observe_match_page(client, &session, &request, observed)?;
        // The old cursor still uses the retained order and opens the same
        // objects. Only its same-line regex prefix must be replayed.
        assert_eq!(replayed, resumed);
        assert_eq!(replayed_work.reads, resumed_work.reads);
        assert!(
            resumed_work.bytes < replayed_work.bytes,
            "emitted cursor did not skip prior regex work: {resumed_work:?} vs {replayed_work:?}"
        );
        let _released = client.release_read_session(&session, &budget())?;
        Ok(())
    })
}

#[test]
fn multiline_continuation_pays_body_and_utf8_but_skips_paid_prefix_scan() -> TestResult {
    const PATH: &str = "utf8.txt";
    const PAGE_COUNT: usize = 16;
    let body = "é prefix that is not a match\r\n\r\né needle\r\n".repeat(241);
    let body_len = u64::try_from(body.len())?;
    let needle = b"needle";
    let expected = body
        .as_bytes()
        .windows(needle.len())
        .enumerate()
        .filter(|(_, bytes)| *bytes == needle)
        .map(|(start, _)| {
            Ok((
                PATH.to_owned(),
                u64::try_from(start)?,
                u64::try_from(start + needle.len())?,
            ))
        })
        .collect::<TestResult<Vec<_>>>()?;
    assert_eq!(expected.len(), 241);

    let late_page_bytes = |share| {
        with_match_order_share(
            share,
            &[(PATH, &body)],
            |client, view, sources, observed| {
                let session =
                    client.open_read_session(ViewSelection::Exact(view), [67; 32], &budget())?;
                let mut request = match_request(view);
                request.limit = 16;
                request.query = query(
                    NativeTextMatchPattern::Regex("needle".into()),
                    NativeTextMatchCase::Sensitive,
                );
                let source_paths = named([PATH], sources);
                let mut actual = Vec::new();
                let mut bytes = 0;
                for page_index in 0..PAGE_COUNT {
                    let page = client.search_text_matches_in_read_session(
                        &session,
                        &request,
                        &budget(),
                    )?;
                    let work = take_match_work(&session, observed)?;
                    let visits = work
                        .query_visits
                        .ok_or("matches page did not report query visits")?;
                    assert!(work.succeeded);
                    assert!(!visits.overflowed);
                    assert_eq!(visits.body_fetches, 1, "share {share}, page {page_index}");
                    assert!(
                        work.query.bytes >= 2 * body_len,
                        "share {share}, page {page_index}: {work:?}"
                    );
                    actual.extend(rows(&page.matches, &source_paths)?);
                    request.after = page.next;
                    if page_index + 1 == PAGE_COUNT {
                        assert_eq!(page.completion, NativeTextMatchCompletion::Exhausted);
                        assert!(request.after.is_none());
                    } else {
                        assert_eq!(page.completion, NativeTextMatchCompletion::More);
                        assert!(request.after.is_some());
                    }
                    bytes = work.query.bytes;
                }
                assert_eq!(actual, expected);
                let (released, _) = client.release_read_session(&session, &budget())?;
                assert_eq!(released.state, NativeReadSessionState::Released);
                Ok(bytes)
            },
        )
    };
    let cold = late_page_bytes(0)?;
    let cached = late_page_bytes(16 * 1024)?;
    assert!(cold > cached + body_len / 2, "cold {cold}, cached {cached}");
    Ok(())
}

#[test]
fn text_matches_equal_ripgrep_in_both_case_modes_and_across_pages() -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let running = NativeServiceGuard::start(read_session_service(
        root.path(),
        &socket,
        Duration::from_secs(30),
    )?);
    let primary = (|| -> TestResult {
        let raw = NativeUdsClient::new(socket.clone());
        let (view, sources) = publish_corpus(&raw)?;
        let sources = named(CORPUS.map(|(path, _)| path), &sources);
        let client = sdk(&socket)?;
        let cases = [
            (
                literal("needle", NativeTextMatchCase::Sensitive),
                NEEDLE_SENSITIVE,
            ),
            (
                literal("needle", NativeTextMatchCase::Insensitive),
                NEEDLE_INSENSITIVE,
            ),
            (
                query(
                    NativeTextMatchPattern::Regex("needle.$".into()),
                    NativeTextMatchCase::Sensitive,
                ),
                CRLF_LINE_END,
            ),
            (
                literal("caf\u{e9}", NativeTextMatchCase::Sensitive),
                CAFE_SENSITIVE,
            ),
            (
                literal("caf\u{e9}", NativeTextMatchCase::Insensitive),
                CAFE_INSENSITIVE,
            ),
        ];
        for (query, expected) in &cases {
            let pages = all_pages(&client, query, 1024, view)?;
            assert_eq!(pages.len(), 1, "{query:?}");
            let page = pages.first().ok_or("no page")?;
            assert_eq!(
                rows(&page.matches, &sources)?,
                golden(expected),
                "{query:?}"
            );
            // The stateless request over the same view answers identically.
            let stateless = raw.search_text_matches(
                &NativeTextMatchesRequest {
                    protected_scope: None,
                    selection: ViewSelection::Latest {
                        workspace: workspace(),
                        epoch: 1,
                    },
                    instance: native_text_spec().instance,
                    query: query.clone(),
                    after: None,
                    limit: 1024,
                },
                &budget(),
            )?;
            assert_eq!(stateless.view, view);
            assert_eq!(stateless.matches, page.matches, "{query:?}");
        }

        // Two rows per page: the first boundary falls between the adjacent
        // matches at 7..13 and 13..19, and the cursor resumes exactly there.
        let needle = literal("needle", NativeTextMatchCase::Sensitive);
        let pages = all_pages(&client, &needle, 2, view)?;
        assert_eq!(
            pages
                .iter()
                .map(|page| page.matches.len())
                .collect::<Vec<_>>(),
            [2, 2, 2, 1]
        );
        let mut joined = Vec::new();
        for page in &pages {
            joined.extend(rows(&page.matches, &sources)?);
        }
        assert_eq!(joined, golden(NEEDLE_SENSITIVE));
        // Exactly `limit` remaining rows still end with an exhausted page.
        let pages = all_pages(&client, &needle, 7, view)?;
        assert_eq!(pages.len(), 1);

        // `searchctl matches` pages through the same golden.
        let socket_text = socket.to_str().ok_or("socket path is not UTF-8")?;
        let key = workspace();
        let mut workspace_hex = String::new();
        for byte in key
            .tenant
            .0
            .iter()
            .chain(&key.collection.0)
            .chain(&key.worktree.0)
            .chain(&key.slot.0)
        {
            write!(workspace_hex, "{byte:02x}")?;
        }
        let mut cli_rows = Vec::new();
        let mut after: Option<String> = None;
        loop {
            let mut args = vec![
                "matches",
                "--socket",
                socket_text,
                "--workspace",
                &workspace_hex,
                "--epoch",
                "1",
                "--literal",
                "needle",
                "--limit",
                "3",
                "--output",
                "json",
            ];
            if let Some(token) = &after {
                args.extend(["--after", token.as_str()]);
            }
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let exit = quanta_index_searchctl::run(args, &mut stdout, &mut stderr);
            if exit != std::process::ExitCode::SUCCESS {
                return Err(String::from_utf8(stderr)?.into());
            }
            let page: serde_json::Value = serde_json::from_slice(&stdout)?;
            let field =
                |value: &serde_json::Value, pointer: &str| -> TestResult<serde_json::Value> {
                    Ok(value
                        .pointer(pointer)
                        .cloned()
                        .ok_or_else(|| format!("CLI page lacks {pointer}"))?)
                };
            for row in field(&page, "/matches")?
                .as_array()
                .ok_or("CLI matches are not a list")?
            {
                cli_rows.push((
                    field(row, "/path")?
                        .as_str()
                        .ok_or("CLI row path is not text")?
                        .to_owned(),
                    field(row, "/range/start")?
                        .as_u64()
                        .ok_or("CLI row start is not a number")?,
                    field(row, "/range/end")?
                        .as_u64()
                        .ok_or("CLI row end is not a number")?,
                ));
            }
            after = field(&page, "/next_cursor")?.as_str().map(str::to_owned);
            if after.is_none() {
                break;
            }
        }
        assert_eq!(cli_rows, golden(NEEDLE_SENSITIVE));
        Ok(())
    })();
    let stopped = running.stop();
    primary?;
    stopped
}

#[test]
fn held_match_cursor_survives_publication_and_rebound_cursors_conflict() -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    // The raw session is never renewed: its lease must outlast the test
    // under any machine load, so only its release ends it.
    let service = read_session_service(root.path(), &socket, Duration::from_secs(300))?;
    let retention = service.retention_observation();
    let running = NativeServiceGuard::start(service);
    let primary = (|| -> TestResult {
        let raw = NativeUdsClient::new(socket.clone());
        let (first_view, sources) = publish_corpus(&raw)?;
        let named_sources = named(CORPUS.map(|(path, _)| path), &sources);
        let needle = literal("needle", NativeTextMatchCase::Sensitive);
        let instance = native_text_spec().instance;

        // A raw page on an explicit session yields a cursor on `a.rs`.
        let session =
            raw.open_read_session(ViewSelection::Exact(first_view), [61; 32], &budget())?;
        let raw_first = raw.search_text_matches_in_read_session(
            &session,
            &NativeTextMatchesRequest {
                protected_scope: None,
                selection: ViewSelection::Exact(first_view),
                instance,
                query: needle.clone(),
                after: None,
                limit: 2,
            },
            &budget(),
        )?;
        let cursor = raw_first.next.ok_or("first raw page has no cursor")?;
        assert_eq!((cursor.path.as_str(), cursor.start), ("a.rs", 7));

        let client = sdk(&socket)?;
        let first = client.lexical().matches(needle.clone(), 2, None)?;
        assert_eq!(first.view, first_view);
        assert_eq!(
            rows(&first.matches, &named_sources)?,
            golden(NEEDLE_SENSITIVE.get(..2).ok_or("golden prefix")?)
        );

        // Replace `a.rs` with another owner and text in the next view.
        let [a_source, ..] = sources.as_slice() else {
            return Err("corpus has no a.rs source".into());
        };
        let ingress = raw.begin_input(operation(3), &budget())?;
        let replacement = stage_text_source_in_ingress(&raw, ingress, "a.rs", "needle\n", None)?;
        let replaced = OwnerKey {
            producer: ingress.operation.producer,
            stable_id: StableOwnerId([4; 16]),
        };
        let request = prepare_text_mutations_in_ingress(
            &raw,
            first_view,
            ingress,
            [
                OwnerMutation {
                    owner: a_source.owner,
                    expected: Some(a_source.source),
                    next: None,
                },
                OwnerMutation {
                    owner: replaced,
                    expected: None,
                    next: Some(replacement),
                },
            ],
        )?;
        let second_view = published(&raw.submit(request, &budget())?)?;
        assert_ne!(second_view, first_view);

        // The held session keeps the first view: the continuation finishes
        // the original golden, not the replaced file.
        let mut after = first.next_cursor;
        let mut rest = Vec::new();
        while let Some(token) = after {
            let page = client.lexical().matches(needle.clone(), 2, Some(&token))?;
            assert_eq!(page.view, first_view);
            rest.extend(rows(&page.matches, &named_sources)?);
            after = page.next_cursor;
        }
        assert_eq!(
            rest,
            golden(NEEDLE_SENSITIVE.get(2..).ok_or("golden suffix")?)
        );

        // A new sequence reads the newest view.
        let fresh = client.lexical().matches(needle.clone(), 1024, None)?;
        assert_eq!(fresh.view, second_view);
        let second_sources = [
            (
                "a.rs",
                NativeSourceIdentity {
                    owner: replaced,
                    source: replacement,
                },
            ),
            ("crlf.txt", *sources.get(1).ok_or("crlf source")?),
            ("utf8.md", *sources.get(2).ok_or("utf8 source")?),
        ];
        assert_eq!(
            rows(&fresh.matches, &second_sources)?,
            golden(&[
                ("a.rs", 0, 6),
                ("crlf.txt", 0, 6),
                ("crlf.txt", 9, 15),
                ("utf8.md", 29, 35)
            ])
        );

        // A cursor rebound to the new view names a file whose owner changed.
        let mut rebound = cursor.clone();
        rebound.view = second_view;
        let conflict = raw.search_text_matches(
            &NativeTextMatchesRequest {
                protected_scope: None,
                selection: ViewSelection::Exact(second_view),
                instance,
                query: needle.clone(),
                after: Some(rebound),
                limit: 2,
            },
            &budget(),
        );
        assert!(
            matches!(&conflict, Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::Conflict),
            "{conflict:?}"
        );

        // Edit in place: `crlf.txt` keeps its owner but gets another Source.
        let [_, crlf_source, ..] = sources.as_slice() else {
            return Err("corpus has no crlf.txt source".into());
        };
        let ingress = raw.begin_input(operation(4), &budget())?;
        let edited =
            stage_text_source_in_ingress(&raw, ingress, "crlf.txt", "xx needle\r\n", None)?;
        let request = prepare_text_mutations_in_ingress(
            &raw,
            second_view,
            ingress,
            [OwnerMutation {
                owner: crlf_source.owner,
                expected: Some(crlf_source.source),
                next: Some(edited),
            }],
        )?;
        let third_view = published(&raw.submit(request, &budget())?)?;
        // A first-view cursor on `crlf.txt`, the fifth golden row.
        let held_page = raw.search_text_matches_in_read_session(
            &session,
            &NativeTextMatchesRequest {
                protected_scope: None,
                selection: ViewSelection::Exact(first_view),
                instance,
                query: needle.clone(),
                after: None,
                limit: 5,
            },
            &budget(),
        )?;
        let mut same_owner = held_page.next.ok_or("held page has no cursor")?;
        assert_eq!(
            (same_owner.path.as_str(), same_owner.start),
            ("crlf.txt", 0)
        );
        // Rebound to the edited view, the file keeps its owner but its
        // Source changed, so continuing would mix offsets of two texts.
        same_owner.view = third_view;
        let edited_conflict = raw.search_text_matches(
            &NativeTextMatchesRequest {
                protected_scope: None,
                selection: ViewSelection::Exact(third_view),
                instance,
                query: needle.clone(),
                after: Some(same_owner),
                limit: 2,
            },
            &budget(),
        );
        assert!(
            matches!(&edited_conflict, Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::Conflict),
            "{edited_conflict:?}"
        );

        // A valid first-view continuation must not run under a lease for the
        // current view. Send it directly so the daemon owns the refusal.
        let foreign_session =
            raw.open_read_session(ViewSelection::Exact(third_view), [70; 32], &budget())?;
        let foreign = raw.request(
            NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchTextMatches {
                session: foreign_session.session,
                request: NativeTextMatchesRequest {
                    protected_scope: None,
                    selection: ViewSelection::Exact(first_view),
                    instance,
                    query: needle.clone(),
                    after: Some(cursor),
                    limit: 2,
                },
            }),
            &budget(),
        );
        assert!(
            matches!(&foreign, Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::InvalidInput),
            "{foreign:?}"
        );
        let (released, _) = raw.release_read_session(&foreign_session, &budget())?;
        assert_eq!(released.state, NativeReadSessionState::Released);

        // Without any lease, retention reclaims the first view, so only the
        // held sessions kept the continuation readable. A read of the newest
        // view retires the client's idle first-view lease before it returns;
        // the raw session is released explicitly.
        let newest = client.lexical().matches(needle.clone(), 2, None)?;
        assert_eq!(newest.view, third_view);
        let (released, _) = raw.release_read_session(&session, &budget())?;
        assert_eq!(released.state, NativeReadSessionState::Released);
        // Both releases are committed: the next retention rounds reconsider
        // the first view.
        retention.wait_released_after(retention.mark())?;
        let reclaimed = raw.search_text_matches(
            &NativeTextMatchesRequest {
                protected_scope: None,
                selection: ViewSelection::Exact(first_view),
                instance,
                query: needle,
                after: None,
                limit: 2,
            },
            &budget(),
        );
        assert!(
            matches!(&reclaimed, Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::SnapshotUnavailable),
            "retention did not reclaim the first view: {reclaimed:?}"
        );
        Ok(())
    })();
    let stopped = running.stop();
    primary?;
    stopped
}

#[test]
fn exhausted_budget_and_cancellation_refuse_the_whole_match_page() -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let running = NativeServiceGuard::start(read_session_service(
        root.path(),
        &socket,
        Duration::from_secs(30),
    )?);
    let published_view = (|| -> TestResult<ViewRef> {
        let raw = NativeUdsClient::new(socket.clone());
        let (view, _) = publish_corpus(&raw)?;
        let session = raw.open_read_session(ViewSelection::Exact(view), [62; 32], &budget())?;
        let request = NativeTextMatchesRequest {
            protected_scope: None,
            selection: ViewSelection::Exact(view),
            instance: native_text_spec().instance,
            query: literal("needle", NativeTextMatchCase::Sensitive),
            after: None,
            limit: 2,
        };
        // The same request answers under an open budget.
        let answered = raw.search_text_matches_in_read_session(&session, &request, &budget())?;
        assert_eq!(answered.matches.len(), 2);
        let cancelled = budget();
        cancelled.cancel_handle().cancel();
        let refused = raw.search_text_matches_in_read_session(&session, &request, &cancelled);
        assert!(refused.is_err(), "{refused:?}");
        let _released = raw.release_read_session(&session, &budget())?;
        Ok(view)
    })();
    let stopped = running.stop();
    let view = published_view?;
    stopped?;

    // One read cannot reach the selected member, let alone a Source body.
    let reopened = NativeServiceGuard::start(read_session_service_with_retention_and_work_limits(
        root.path(),
        &socket,
        Duration::from_secs(30),
        None,
        WorkLimits {
            reads: 1,
            ..work_limits()
        },
    )?);
    let refused = NativeUdsClient::new(socket).search_text_matches(
        &NativeTextMatchesRequest {
            protected_scope: None,
            selection: ViewSelection::Exact(view),
            instance: native_text_spec().instance,
            query: literal("needle", NativeTextMatchCase::Sensitive),
            after: None,
            limit: 2,
        },
        &budget(),
    );
    let stopped = reopened.stop();
    assert!(
        matches!(&refused, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::ResourceLimited),
        "{refused:?}"
    );
    stopped
}

#[test]
fn one_byte_short_match_page_returns_only_refusal_and_releases_resources() -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let bind = |limits| {
        read_session_service_with_retention_and_work_limits(
            root.path(),
            &socket,
            Duration::from_secs(30),
            None,
            limits,
        )
    };
    let service = bind(work_limits())?;
    let observed = watch_match_work(&service)?;
    let running = NativeServiceGuard::start(service);
    let measured = (|| -> TestResult<_> {
        let client = NativeUdsClient::new(socket.clone());
        // The second body is reached after staging the first row and makes
        // query work strictly larger than the session custody budget.
        let body = format!("{} needle\r\n", "z".repeat(64 * 1024));
        let (view, sources) =
            publish_text_corpus(&client, &[("a.rs", "needle\n"), ("b.rs", &body)])?;
        let session = client.open_read_session(ViewSelection::Exact(view), [68; 32], &budget())?;
        let mut request = match_request(view);
        request.query = query(
            NativeTextMatchPattern::Regex("needle".into()),
            NativeTextMatchCase::Sensitive,
        );
        let page = client.search_text_matches_in_read_session(&session, &request, &budget())?;
        assert_eq!(page.completion, NativeTextMatchCompletion::Exhausted);
        assert!(page.next.is_none());
        assert_eq!(
            rows(&page.matches, &named(["a.rs", "b.rs"], &sources))?,
            [
                ("a.rs".to_owned(), 0, 6),
                ("b.rs".to_owned(), 65_537, 65_543),
            ]
        );
        let work = take_match_work(&session, &observed)?;
        assert!(work.succeeded);
        assert_eq!(
            work.query_visits
                .ok_or("no control query visits")?
                .body_fetches,
            2
        );
        let (released, _) = client.release_read_session(&session, &budget())?;
        assert_eq!(released.state, NativeReadSessionState::Released);
        let tight = work
            .query
            .bytes
            .checked_sub(1)
            .ok_or("query did not charge bytes")?;
        assert!(work.custody.bytes < tight);
        Ok((view, request, tight))
    })();
    let stopped = running.stop();
    let (view, request, tight) = measured?;
    stopped?;

    let service = bind(WorkLimits {
        bytes: tight,
        ..work_limits()
    })?;
    let observed = watch_match_work(&service)?;
    let resources = service.resource_observation();
    let transport = service.transport_observation();
    let resources_after_response_drain = || -> TestResult<_> {
        // The reply can reach the client before the service releases its backing memory.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let connections = transport.snapshot().connections_live;
            let state = resources.observe()?;
            if connections == 0
                && state.reserved == ResourceNeed::default()
                && state.pending_escape_bytes == 0
            {
                return Ok(state);
            }
            assert!(
                Instant::now() < deadline,
                "match fixture did not drain: {connections} connections, resources {state:?}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let running = NativeServiceGuard::start(service);
    let checked = (|| -> TestResult {
        let client = NativeUdsClient::new(socket.clone());
        let session = client.open_read_session(ViewSelection::Exact(view), [69; 32], &budget())?;
        // The first retained read initializes process-lifetime Catalog observations.
        drop(client.read_session_profile(&session, &budget())?);
        assert!(take_match_work(&session, &observed)?.succeeded);
        let baseline = resources_after_response_drain()?;

        let envelope = NativeIndexRequestEnvelope {
            request_id: 1,
            payload: NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchTextMatches {
                session: session.session,
                request,
            }),
        };
        // Inspect the wire envelope, not an SDK error synthesised after a
        // DATA frame. SearchTextMatches is a single-reply operation.
        let reply: NativeIndexResponseEnvelope =
            quanta_index_ipc::send_request_with_budget(&socket, &envelope, &budget())?;
        assert_eq!(reply.request_id, envelope.request_id);
        assert!(
            matches!(reply.payload, NativeIndexResponse::Error(ref error)
            if error.code == NativeIndexErrorCode::ResourceLimited),
            "{reply:?}"
        );
        let work = take_match_work(&session, &observed)?;
        assert!(!work.succeeded);
        assert_eq!(
            work.query_visits
                .ok_or("no refused query visits")?
                .body_fetches,
            2
        );
        // A denied charge is atomic and need not consume the final byte.
        assert!(work.query.bytes <= tight);
        assert_eq!(
            resources_after_response_drain()?,
            baseline,
            "refused match page left admission resources"
        );

        // Release has its own custody transition and acknowledgement.
        let (released, _) = client.release_read_session(&session, &budget())?;
        assert_eq!(released.state, NativeReadSessionState::Released);
        Ok(())
    })();
    let stopped = running.stop();
    checked?;
    stopped
}
