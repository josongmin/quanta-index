use std::{
    collections::BTreeSet,
    fs,
    sync::{Arc, Mutex},
};

use quanta_index_contract::{NativeSourceIdentity, RevisionId, TextQueryResponse};
use quanta_index_lexical::native::TextRankEntry;
use quanta_index_sdk::{ConnectOptions, QuantaIndex};
use quanta_index_searchd_runtime::native::NativeRetainedReadWork;

use super::super::{
    NEEDLE_FILES, RARE_ORDINAL, body_for_count, expected_owner, native_object_file, path_with_width,
};
use super::{
    AnchoredTextLayout, Experiment, Fixture, NativeIndexService, NativeReadSessionConfig,
    NativeServiceGuard, NativeTextPathPageV1, NativeUdsClient, PACK_CODE_SEARCH_QUERY, REVISION,
    RepoId, TestResult, ViewRef, ViewSelection, anchored_service_with_session_config, assert_rank,
    budget, choose_rows, cli_result, latest, native_text_request, view_pin_count,
};

const COMMON: &str = "let select:path";
const PHRASE: &str = "\"rare common\" select:path";
const REGEX: &str = "rare AND common AND /::needle/ select:path";
const PAGE_SIZE: u32 = 4;

fn corpus_size() -> TestResult<usize> {
    use std::env::VarError;
    let count = match std::env::var("QIDX_DEC9_03_MATRIX_SOURCES") {
        Ok(value) => value.parse::<usize>()?,
        Err(VarError::NotPresent) => 4_097,
        Err(error) => return Err(error.into()),
    };
    if !matches!(count, 4_096 | 4_097 | 8_194 | 16_388) {
        return Err("W0 query matrix requires 4096, 4097, 8194 or 16388 Sources".into());
    }
    Ok(count)
}

fn assert_common_paths(
    page: &NativeTextPathPageV1,
    fixture: &Fixture,
    offset: usize,
) -> TestResult {
    let ranking = &page.ranked.ranking;
    let count = fixture.sources.len();
    assert!(ranking.exhaustive);
    assert_eq!(ranking.matched, u64::try_from(count)?);
    let remaining = count.checked_sub(offset).ok_or("invalid page offset")?;
    assert_eq!(page.remaining, u64::try_from(remaining)?);
    assert!(page.after.is_some());
    let length = usize::try_from(PAGE_SIZE)?;
    assert_eq!(ranking.hits.len(), length);
    let repository = RepoId::new(REVISION.repo)?;
    assert_eq!(page.ranked.repositories, vec![repository; length]);
    // Every body contributes one `let`. Only the needle bodies have four
    // tokens, so the three-token bodies rank first and tie by path.
    let expected = (0..count)
        .filter(|ordinal| !NEEDLE_FILES.contains(ordinal))
        .skip(offset)
        .take(length);
    for (hit, ordinal) in ranking.hits.iter().zip(expected) {
        assert_eq!(hit.path, path_with_width(ordinal, 5));
        assert_eq!(hit.owner, expected_owner(ordinal)?);
        assert_eq!(Some(&hit.source), fixture.sources.get(ordinal));
    }
    Ok(())
}

fn same_page(a: &NativeTextPathPageV1, b: &NativeTextPathPageV1) {
    assert_eq!(a.ranked, b.ranked);
    for (left, right) in a.ranked.ranking.hits.iter().zip(&b.ranked.ranking.hits) {
        assert_eq!(left.score.get().to_bits(), right.score.get().to_bits());
    }
    assert_eq!(a.remaining, b.remaining);
    assert_eq!(a.after, b.after);
    assert_eq!(a.code_search, b.code_search);
}

fn code_search(
    fixture: &Fixture,
    view: ViewRef,
    layout: AnchoredTextLayout,
    cached_work: Option<&Mutex<Vec<NativeRetainedReadWork>>>,
) -> TestResult<TextQueryResponse> {
    let product = QuantaIndex::connect_protected_text(
        ConnectOptions::from_native_socket(fixture.socket.clone(), ViewSelection::Exact(view))
            .with_native_text_instance(layout.text_spec().instance),
        REVISION.ranked_scope(view)?,
    )?;
    let result = product
        .lexical()
        .query()
        .text(PACK_CODE_SEARCH_QUERY)
        .active(
            RepoId::new(REVISION.repo)?,
            RevisionId::new(REVISION.revision)?,
        )
        .top_k(PAGE_SIZE)
        .execute()?;
    check_code_search_excerpt(&result, fixture, &mut BTreeSet::from([RARE_ORDINAL]))?;
    assert!(result.window.outcome().is_exhausted());
    assert!(result.next_cursor.is_none());
    if let Some(work) = cached_work {
        assert_cached_code_search_excerpts(&product, fixture, work)?;
    }
    let cli = cli_result(fixture, layout, PAGE_SIZE)?;
    assert_eq!(cli.generation, result.generation);
    assert_eq!(cli.results, result.results);
    assert_eq!(cli.window, result.window);
    assert!(cli.next_cursor.is_none());
    Ok(result)
}

fn assert_cached_code_search_excerpts(
    product: &QuantaIndex,
    fixture: &Fixture,
    work: &Mutex<Vec<NativeRetainedReadWork>>,
) -> TestResult {
    work.lock()
        .map_err(|_| "CodeSearch work observer poisoned")?
        .clear();
    let mut page = product
        .lexical()
        .query()
        .text("content:needle")
        .active(
            RepoId::new(REVISION.repo)?,
            RevisionId::new(REVISION.revision)?,
        )
        .top_k(1)
        .execute()?;
    let mut remaining = BTreeSet::from(NEEDLE_FILES);
    while let Some(cursor) = page.next_cursor.clone() {
        check_code_search_excerpt(&page, fixture, &mut remaining)?;
        page = product
            .lexical()
            .query()
            .text("content:needle")
            .pinned(page.generation.clone())
            .top_k(1)
            .after(cursor)
            .execute()?;
    }
    check_code_search_excerpt(&page, fixture, &mut remaining)?;
    assert!(remaining.is_empty(), "missing CodeSearch content matches");

    let work = work
        .lock()
        .map_err(|_| "CodeSearch work observer poisoned")?;
    let pages: Vec<_> = work
        .iter()
        // Exclude SDK profile reads, which neither advance postings nor fetch bodies.
        .filter_map(|work| {
            let visits = work.query_visits?;
            (visits.posting_calls != 0 || visits.body_fetches != 0).then_some((work, visits))
        })
        .collect();
    let [(first, first_visits), rest @ ..] = pages.as_slice() else {
        return Err("CodeSearch page work was not observed".into());
    };
    assert_eq!(rest.len(), NEEDLE_FILES.len() - 1);
    assert!(first.succeeded && first.rank_share.used > 0);
    assert!(!first_visits.overflowed && first_visits.body_fetches > 1);
    for (page, visits) in rest {
        assert_eq!(page.session, first.session);
        assert!(page.succeeded && !visits.overflowed);
        assert_eq!(
            visits.posting_calls, 0,
            "cached pages must reuse the ranking"
        );
        assert_eq!(
            visits.body_fetches, 1,
            "cached pages verify and project the excerpt from one returned body read"
        );
    }
    Ok(())
}

fn check_code_search_excerpt(
    page: &TextQueryResponse,
    fixture: &Fixture,
    remaining: &mut BTreeSet<usize>,
) -> TestResult {
    let [hit] = page.results.as_slice() else {
        return Err("CodeSearch must return exactly one file per page".into());
    };
    let path = hit.repo_relative_path.as_str();
    let ordinal = remaining
        .iter()
        .copied()
        .find(|ordinal| path == format!("src/f{ordinal:05}.rs"))
        .ok_or("CodeSearch returned an unexpected or repeated Source")?;
    let source = *fixture
        .sources
        .get(ordinal)
        .ok_or("missing published CodeSearch Source")?;
    assert_eq!(
        hit.native_source,
        Some(NativeSourceIdentity {
            owner: expected_owner(ordinal)?,
            source,
        }),
        "CodeSearch Source identity differs from the published file {path}"
    );
    let excerpt = hit
        .excerpt
        .as_ref()
        .ok_or("CodeSearch content excerpt is absent")?;
    assert_eq!(
        excerpt.snippet,
        body_for_count(ordinal, fixture.sources.len())
    );
    assert!(!excerpt.highlights.is_empty());
    assert!(remaining.remove(&ordinal));
    Ok(())
}

struct ArmResult {
    view: ViewRef,
    pages: [NativeTextPathPageV1; 5],
    literal: TextQueryResponse,
}

fn same_arm(a: &ArmResult, b: &ArmResult) {
    assert_eq!(a.view, b.view);
    for (left, right) in a.pages.iter().zip(&b.pages) {
        same_page(left, right);
    }
    assert_eq!(a.literal.generation, b.literal.generation);
    assert_eq!(
        a.literal.selected_active_head,
        b.literal.selected_active_head
    );
    assert_eq!(a.literal.rank_unit, b.literal.rank_unit);
    assert_eq!(a.literal.results, b.literal.results);
    assert_eq!(a.literal.window, b.literal.window);
}

fn run_arm(
    service: NativeIndexService,
    fixture: &Fixture,
    layout: AnchoredTextLayout,
    expected_order_bytes: u64,
    pack_only_excerpt_source: bool,
) -> TestResult<ArmResult> {
    let rank_share = service.rank_share_observation();
    let cached_work = if pack_only_excerpt_source && expected_order_bytes != 0 {
        let observed = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&observed);
        service.observe_retained_read_work(Arc::new(move |work| {
            if let Ok(mut trace) = sink.lock() {
                trace.push(work);
            }
        }))?;
        Some(observed)
    } else {
        None
    };
    let guard = NativeServiceGuard::start(service);
    let captured = (|| -> TestResult<_> {
        let client = NativeUdsClient::new(fixture.socket.as_path());
        let view = latest(fixture, &client)?.identity;
        let pins = view_pin_count(fixture.root.path(), view)?;
        let scope = REVISION.ranked_scope(view)?;
        let mut session =
            client.open_protected_text_read_session_v1(scope.clone(), [84; 32], &budget())?;
        let pages = (|| -> TestResult<_> {
            assert_eq!(
                view_pin_count(fixture.root.path(), view)?,
                pins + 1,
                "protected matrix session must pin its exact Catalog view on open"
            );
            let instance = layout.text_spec().instance;
            let page_size = usize::try_from(PAGE_SIZE)?;
            let first = client.search_protected_text_path_page_v1(
                &session,
                &scope,
                instance,
                native_text_request(COMMON, PAGE_SIZE),
                None,
                &budget(),
            )?;
            assert_common_paths(&first, fixture, 0)?;
            assert_eq!(
                rank_share.observe().ok_or("missing rank-order share")?.used,
                expected_order_bytes,
            );
            session = client.renew_read_session(&session, &budget())?;
            let repeated = client.search_protected_text_path_page_v1(
                &session,
                &scope,
                instance,
                native_text_request(COMMON, PAGE_SIZE),
                None,
                &budget(),
            )?;
            assert_eq!(first, repeated);
            session = client.renew_read_session(&session, &budget())?;
            let next = client.search_protected_text_path_page_v1(
                &session,
                &scope,
                instance,
                native_text_request(COMMON, PAGE_SIZE),
                first.after.clone(),
                &budget(),
            )?;
            assert_common_paths(&next, fixture, page_size)?;
            session = client.renew_read_session(&session, &budget())?;
            let across_needle = client.search_protected_text_path_page_v1(
                &session,
                &scope,
                instance,
                native_text_request(COMMON, PAGE_SIZE),
                next.after.clone(),
                &budget(),
            )?;
            assert_common_paths(&across_needle, fixture, page_size * 2)?;
            assert_eq!(
                rank_share.observe().ok_or("missing rank-order share")?.used,
                expected_order_bytes,
            );
            let mut collect_predicate = |query| -> TestResult<_> {
                session = client.renew_read_session(&session, &budget())?;
                let page = client.search_protected_text_path_page_v1(
                    &session,
                    &scope,
                    instance,
                    native_text_request(query, PAGE_SIZE),
                    None,
                    &budget(),
                )?;
                assert_rank(&page.ranked)?;
                assert_eq!(page.remaining, 1);
                assert!(page.after.is_none());
                Ok(page)
            };
            let pages = [
                first,
                next,
                across_needle,
                collect_predicate(PHRASE)?,
                collect_predicate(REGEX)?,
            ];
            assert_eq!(
                view_pin_count(fixture.root.path(), view)?,
                pins + 1,
                "renewals must keep one pin on the exact Catalog view"
            );
            Ok(pages)
        })();
        let release = client.release_read_session(&session, &budget());
        let pages = pages?;
        let _released = release?;
        for page in &pages {
            assert_eq!(page.ranked.ranking.view, view);
        }
        assert_eq!(view_pin_count(fixture.root.path(), view)?, pins);
        assert_eq!(
            rank_share.observe().ok_or("missing rank-order share")?.used,
            0
        );
        // Hide the SourceRecords while keeping their bodies admitted. Excerpts
        // must use the Source already verified by the scan or retained order.
        let literal = if pack_only_excerpt_source {
            let ordinals: &[usize] = if cached_work.is_some() {
                &NEEDLE_FILES
            } else {
                &[RARE_ORDINAL]
            };
            let locations = ordinals
                .iter()
                .map(|&ordinal| -> TestResult<_> {
                    let reference = *fixture
                        .sources
                        .get(ordinal)
                        .ok_or("missing needle Source")?;
                    let loose = native_object_file(fixture.root.path(), reference)?;
                    let held = fixture
                        .root
                        .path()
                        .join(format!("held-code-search-source-{ordinal}"));
                    Ok((loose, held))
                })
                .collect::<TestResult<Vec<_>>>()?;
            for (loose, held) in &locations {
                fs::rename(loose, held)?;
            }
            let result = code_search(fixture, view, layout, cached_work.as_deref());
            for (loose, held) in locations {
                fs::rename(held, loose)?;
            }
            result?
        } else {
            code_search(fixture, view, layout, None)?
        };
        Ok(ArmResult {
            view,
            pages,
            literal,
        })
    })();
    let stopped = guard.stop();
    let captured = captured?;
    stopped?;
    Ok(captured)
}

#[test]
#[ignore = "W0 public Native phrase/regex, rank pagination and CodeSearch on one selected Source cut"]
fn layered_public_raw_source_pack_query_matrix() -> TestResult {
    let count = corpus_size()?;
    let fixture = Fixture::prepare_corpus(count, false)?;
    let layout = AnchoredTextLayout::SegmentedLayeredV2;
    let rows = choose_rows()?;
    let (packs, _) = fixture.pack(rows)?;
    let packs = Arc::new(packs);
    let funded_bytes = u64::try_from(size_of::<TextRankEntry>())?
        .checked_mul(4_096)
        .ok_or("rank order share overflow")?;
    let mut without_order = None;
    for share in [0, funded_bytes] {
        let config = NativeReadSessionConfig {
            text_order_memory: share,
            ..NativeReadSessionConfig::default()
        };
        let expected_bytes = if count == 4_096 { share } else { 0 };
        let loose_service = anchored_service_with_session_config(
            fixture.root.path(),
            &fixture.socket,
            layout,
            config,
            |reader| reader,
        )?;
        let loose = run_arm(loose_service, &fixture, layout, expected_bytes, false)?;
        let experiment =
            Experiment::with_pack_set(Arc::clone(&packs), loose.view, fixture.cut, true);
        let raw = run_arm(
            experiment.start_with_config(&fixture, layout, config)?,
            &fixture,
            layout,
            expected_bytes,
            true,
        )?;
        same_arm(&loose, &raw);
        if let Some(reference) = &without_order {
            same_arm(reference, &raw);
        } else {
            without_order = Some(raw);
        }
        let observed = experiment
            .observed
            .lock()
            .map_err(|_| "pack observations poisoned")?;
        assert!(
            observed
                .first()
                .is_some_and(|query| query.authenticated > 0),
            "the first Native page must use the raw Source reader",
        );
        assert_eq!(experiment.live_pack_fds()?, 0);
    }
    Ok(())
}
