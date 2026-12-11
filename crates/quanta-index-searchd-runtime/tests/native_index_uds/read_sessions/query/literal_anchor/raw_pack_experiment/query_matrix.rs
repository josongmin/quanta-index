use std::{fs, sync::Arc};

use quanta_index_contract::{RevisionId, TextQueryResponse};
use quanta_index_lexical::native::TextRankEntry;
use quanta_index_sdk::{ConnectOptions, QuantaIndex};

use super::super::{RARE_ORDINAL, body_for_count, native_object_file};
use super::{
    AnchoredTextLayout, Experiment, Fixture, NativeIndexService, NativeReadSessionConfig,
    NativeServiceGuard, NativeTextPathPageV1, NativeUdsClient, REVISION, RepoId, TestResult,
    ViewRef, ViewSelection, anchored_service_with_session_config, assert_rank, budget, choose_rows,
    cli_result, latest, native_text_request, view_pin_count,
};

const COMMON: &str = "let select:path";
const PHRASE: &str = "\"rare common\" select:path";
const REGEX: &str = "rare AND common AND /::needle/ select:path";
const LITERAL: &str = "content:rare content:common content:\"::needle\"";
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
    count: usize,
    first_ordinal: usize,
) -> TestResult {
    assert!(page.ranked.ranking.exhaustive);
    assert_eq!(page.ranked.ranking.matched, u64::try_from(count)?);
    let remaining = count
        .checked_sub(first_ordinal)
        .ok_or("invalid page offset")?;
    assert_eq!(page.remaining, u64::try_from(remaining)?);
    assert!(page.after.is_some());
    let length = usize::try_from(PAGE_SIZE)?;
    let end = first_ordinal
        .checked_add(length)
        .ok_or("invalid page end")?;
    let expected: Vec<_> = (first_ordinal..end)
        .map(|ordinal| format!("src/f{ordinal:05}.rs"))
        .collect();
    let actual: Vec<_> = page
        .ranked
        .ranking
        .hits
        .iter()
        .map(|hit| &hit.path)
        .collect();
    assert_eq!(actual, expected.iter().collect::<Vec<_>>());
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
) -> TestResult<TextQueryResponse> {
    let product = QuantaIndex::connect(
        ConnectOptions::from_native_socket(fixture.socket.clone(), ViewSelection::Exact(view))
            .with_native_text_instance(layout.text_spec().instance),
    )?;
    let result = product
        .lexical()
        .query()
        .text(LITERAL)
        .active(
            RepoId::new(REVISION.repo)?,
            RevisionId::new(REVISION.revision)?,
        )
        .top_k(PAGE_SIZE)
        .execute()?;
    let [hit] = result.results.as_slice() else {
        return Err("the Literal conjunction must select one fixture path".into());
    };
    assert_eq!(hit.repo_relative_path.as_str(), "src/f00011.rs");
    let excerpt = hit
        .excerpt
        .as_ref()
        .ok_or("CodeSearch content excerpt is absent")?;
    assert_eq!(
        excerpt.snippet,
        body_for_count(RARE_ORDINAL, fixture.sources.len())
    );
    assert!(!excerpt.highlights.is_empty());
    assert!(result.window.outcome().is_exhausted());
    assert!(result.next_cursor.is_none());
    Ok(result)
}

struct ArmResult {
    view: ViewRef,
    pages: [NativeTextPathPageV1; 4],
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
    let guard = NativeServiceGuard::start(service);
    let captured = (|| -> TestResult<_> {
        let client = NativeUdsClient::new(fixture.socket.as_path());
        let view = latest(fixture, &client)?.identity;
        let pins = view_pin_count(fixture.root.path(), view.sequence)?;
        let mut session =
            client.open_read_session(ViewSelection::Exact(view), [84; 32], &budget())?;
        let pages = (|| -> TestResult<_> {
            let instance = layout.text_spec().instance;
            let first = client.search_text_path_page_in_read_session(
                &session,
                instance,
                native_text_request(COMMON, PAGE_SIZE),
                None,
                &budget(),
            )?;
            assert_common_paths(&first, fixture.sources.len(), 0)?;
            assert_eq!(
                rank_share.observe().ok_or("missing rank-order share")?.used,
                expected_order_bytes,
            );
            session = client.renew_read_session(&session, &budget())?;
            let repeated = client.search_text_path_page_in_read_session(
                &session,
                instance,
                native_text_request(COMMON, PAGE_SIZE),
                None,
                &budget(),
            )?;
            assert_eq!(first, repeated);
            session = client.renew_read_session(&session, &budget())?;
            let next = client.search_text_path_page_in_read_session(
                &session,
                instance,
                native_text_request(COMMON, PAGE_SIZE),
                first.after.clone(),
                &budget(),
            )?;
            assert_common_paths(&next, fixture.sources.len(), usize::try_from(PAGE_SIZE)?)?;
            assert_eq!(
                rank_share.observe().ok_or("missing rank-order share")?.used,
                expected_order_bytes,
            );
            let mut collect_predicate = |query| -> TestResult<_> {
                session = client.renew_read_session(&session, &budget())?;
                let page = client.search_text_path_page_in_read_session(
                    &session,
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
            Ok([
                first,
                next,
                collect_predicate(PHRASE)?,
                collect_predicate(REGEX)?,
            ])
        })();
        let release = client.release_read_session(&session, &budget());
        let pages = pages?;
        let _released = release?;
        assert_eq!(view_pin_count(fixture.root.path(), view.sequence)?, pins);
        assert_eq!(
            rank_share.observe().ok_or("missing rank-order share")?.used,
            0
        );
        let [first, _, phrase, regex] = &pages;
        for (query, page) in [(COMMON, first), (PHRASE, phrase), (REGEX, regex)] {
            assert_eq!(cli_result(fixture, layout, query)?.ranked, page.ranked);
        }
        // Only the selected SourceRecord is hidden. Its body remains admitted,
        // so the public excerpt must use the Source already verified by ranking.
        let literal = if pack_only_excerpt_source {
            let reference = *fixture
                .sources
                .get(RARE_ORDINAL)
                .ok_or("missing rare Source")?;
            let loose = native_object_file(fixture.root.path(), reference)?;
            let held = fixture.root.path().join("held-code-search-source");
            fs::rename(&loose, &held)?;
            let result = code_search(fixture, view, layout);
            fs::rename(held, loose)?;
            result?
        } else {
            code_search(fixture, view, layout)?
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
