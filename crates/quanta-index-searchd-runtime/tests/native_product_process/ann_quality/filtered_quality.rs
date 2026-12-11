//! Public Native lexical-scope ranking over sealed ANN views.
//!
//! A lexical scope takes the authenticated finite exact path in `ann_query.rs`;
//! this checks filtered selected-set quality, not graph-level filtered recall.

use super::*;
use quanta_index_contract::{TextQueryRequest, TextQuerySyntax};
use std::collections::BTreeSet;

const FILTERED_WATCHDOG: Duration = Duration::from_secs(300);
const WIDE: &str = "eligiblewide";
const NARROW: &str = "eligiblenarrow";
const EMPTY: &str = "eligibleempty";

pub(crate) fn source_text(seed: u64) -> String {
    if seed.is_multiple_of(16) {
        format!("row-{seed} {WIDE} {NARROW}")
    } else {
        format!("row-{seed} {WIDE}")
    }
}

struct FilterCase {
    query: &'static str,
    expected_count: usize,
    includes: fn(usize) -> bool,
}

impl FilterCase {
    fn text_query(&self) -> TestResult<TextQueryRequest> {
        Ok(TextQueryRequest {
            syntax: TextQuerySyntax::Native,
            query_text: self.query.to_owned(),
            constraints: QueryConstraintSetV1::unconstrained(),
            generation: None,
            generation_selector: None,
            top_k: u32::try_from(self.expected_count + 1)?,
            cursor: None,
        })
    }
}

fn verify_scope(
    client: &NativeUdsClient,
    full: &QualitySelection<'_>,
    sources: &[(OwnerKey, ObjectRef)],
    case: &FilterCase,
    deadline: Instant,
) -> TestResult {
    let (selected, instance, config) = (full.view, full.instance, full.config);
    let mut eligible = Vec::new();
    let mut expected_owners = BTreeSet::new();
    for (seed, row) in full.rows.iter().enumerate() {
        if (case.includes)(seed) {
            require_equal(
                &row.0,
                &format!("row-{seed}"),
                "fixed lexical source identity",
            )?;
            eligible.push(row.clone());
            let _inserted = expected_owners.insert(quality_owner(u64::try_from(seed)?, config)?);
        }
    }
    require_equal(
        &eligible.len(),
        &case.expected_count,
        "fixed lexical membership count",
    )?;
    let scope = case.text_query()?;
    let lexical = client.search_text(
        ViewSelection::Exact(selected),
        text_spec().instance,
        scope.clone(),
        &budget().capped_at(deadline),
    )?;
    require_equal(&lexical.view, &selected, "selected lexical view")?;
    require_equal(
        &lexical.instance,
        &text_spec().instance,
        "selected lexical instance",
    )?;
    require(
        lexical.exhaustive,
        "selected lexical scope is not exhaustive",
    )?;
    require_equal(
        &usize::try_from(lexical.matched)?,
        &eligible.len(),
        "selected lexical matched count",
    )?;
    require_equal(
        &lexical.hits.len(),
        &eligible.len(),
        "selected lexical hit count",
    )?;
    let observed_owners: BTreeSet<_> = lexical.hits.iter().map(|hit| hit.owner).collect();
    require_equal(
        &observed_owners,
        &expected_owners,
        "selected lexical token owners",
    )?;
    for hit in &lexical.hits {
        let expected_source = sources
            .iter()
            .find(|(owner, _source)| *owner == hit.owner)
            .map(|(_owner, source)| source)
            .ok_or("lexical hit has no staged source")?;
        require_equal(&hit.source, expected_source, "selected lexical source")?;
    }
    let selection = QualitySelection {
        view: selected,
        source_owners: full.source_owners,
        instance,
        config,
        rows: &eligible,
    };
    let queries = if eligible.is_empty() {
        1
    } else {
        config.queries
    };
    let expected_hits = config.k.min(eligible.len());
    let mut total_overlap = 0_usize;
    for seed in 0..queries {
        require(
            Instant::now() < deadline,
            "filtered quality watchdog expired",
        )?;
        let mut query = quality_query(seed, config)?;
        query.lexical_scope = Some(scope.clone());
        let result = client.search_semantic(
            ViewSelection::Exact(selected),
            instance,
            query,
            &budget().capped_at(deadline),
        )?;
        require_equal(&result.view, &selected, "filtered selected view")?;
        require_equal(&result.instance, &instance, "filtered selected instance")?;
        check_complete_ann_coverage(&result.coverage, instance, selection.source_owners)?;
        require_equal(
            &result.traversal,
            &NativeSemanticTraversal::ExactExhausted,
            "finite lexical traversal",
        )?;
        require(result.exhaustive, "finite lexical scope is not exhaustive")?;
        require_equal(&result.skipped_stale, &0, "filtered stale owners")?;
        require_equal(
            &usize::try_from(result.scanned_owners)?,
            &eligible.len(),
            "filtered scanned owners",
        )?;
        require_equal(
            &result.hits.len(),
            &expected_hits,
            "filtered top-k after selection",
        )?;
        let direction = query_direction(seed, config)?;
        let expected = exact_top_k(&eligible, &direction, expected_hits);
        require_equal(
            &expected.len(),
            &expected_hits,
            "independent filtered golden length",
        )?;
        let mut seen = BTreeSet::new();
        let mut actual = Vec::new();
        for hit in &result.hits {
            require_equal(
                &hit.vector_id.as_slice(),
                &b"whole-file".as_slice(),
                "filtered vector ID",
            )?;
            actual.push(check_quality_hit(
                hit.owner,
                hit.score.get(),
                &selection,
                &direction,
                &mut seen,
            )?);
        }
        total_overlap = total_overlap
            .checked_add(actual.iter().filter(|id| expected.contains(id)).count())
            .ok_or("filtered recall overlap overflow")?;
        require_equal(&actual, &expected, "filtered exact cosine top-k")?;
    }
    let possible = usize::try_from(queries)?
        .checked_mul(expected_hits)
        .ok_or("filtered recall denominator overflow")?;
    if possible > 0 {
        let recall = f64::from(u32::try_from(total_overlap)?) / f64::from(u32::try_from(possible)?);
        require(
            recall >= config.recall_floor,
            format!(
                "filtered recall@{} {recall} below {}",
                config.k, config.recall_floor
            ),
        )?;
        eprintln!(
            "Native ANN scope {:?} eligible={} recall@{}={recall:.6} ({total_overlap}/{possible})",
            case.query,
            eligible.len(),
            config.k
        );
    } else {
        eprintln!("Native ANN scope {:?} eligible=0 hits=0", case.query);
    }
    require(
        Instant::now() < deadline,
        "filtered quality watchdog expired after queries",
    )
}

pub(super) fn verify_4k_scopes(
    client: &NativeUdsClient,
    full: &QualitySelection<'_>,
    sources: &[(OwnerKey, ObjectRef)],
    deadline: Instant,
) -> TestResult {
    // Select groups by authenticated path while keeping the 4K corpus and
    // provider inputs fixed. The oracle enumerates the original seed roster.
    for case in [
        FilterCase {
            query: "file.contains('row-') AND path.regex('^src/00[0-3][0-9][.]rs$')",
            expected_count: 40,
            includes: |seed| seed < 40,
        },
        FilterCase {
            query: "file.contains('row-') AND path.regex('^src/0[01][0-9][0-9][.]rs$')",
            expected_count: 200,
            includes: |seed| seed < 200,
        },
        FilterCase {
            query: "file.contains('row-') AND path.regex('^src/0[0-5][0-9][0-9][.]rs$')",
            expected_count: 600,
            includes: |seed| seed < 600,
        },
        FilterCase {
            query: "file.contains('row-') AND path.regex('^src/9[0-9][0-9][0-9][.]rs$')",
            expected_count: 0,
            includes: |_| false,
        },
    ] {
        verify_scope(client, full, sources, &case, deadline)
            .map_err(|error| format!("4K lexical scope {:?}: {error:#}", case.query))?;
    }
    Ok(())
}

#[test]
fn product_native_ann_selected_lexical_scopes_match_independent_filtered_gold() -> TestResult {
    let config = FILTERED_CONFIG;
    let mut process = AnnQualityDaemon::new("native-ann-filtered.json")?;
    let stub = EmbeddingStub::start_ann_filtered()?;
    let base_url = stub.base_url();
    let mut configuration = config_with_openai_semantic_dimension(
        &process.root,
        &process.socket,
        u32::try_from(config.width)?,
    )?;
    set_fixture_json(
        &mut configuration,
        "/semantic/read/max_owners",
        serde_json::json!(QUALITY_MAX_OWNERS),
    )?;
    configure_semantic_endpoint(&mut configuration, &base_url)?;
    configure_owned_semantic(&mut configuration)?;
    process.configure(configuration)?;
    let semantic = openai_semantic_spec_dimension(&base_url, u32::try_from(config.width)?)?;
    let mut daemon = process.start(None, None)?;
    let executable = process.executable(&daemon)?;
    let client = NativeUdsClient::new(process.socket.clone());
    let NativeIndexResponse::Created(genesis) = client.request(
        NativeIndexRequest::CreateWorkspace {
            workspace: workspace(),
            epoch: 1,
        },
        &budget(),
    )?
    else {
        return Err("filtered ANN workspace creation failed".into());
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
    let deadline = Instant::now()
        .checked_add(FILTERED_WATCHDOG)
        .ok_or("filtered quality watchdog overflow")?;
    let staged = stage_quality_sources(&client, configured, &config, deadline, source_text)?;
    let selected = wait_for_complete(
        &client,
        &mut daemon,
        staged.view,
        work_status::CompletionProgress::new(&staged.sources, staged.view, &semantic)?,
        &config,
        Some(config.rows),
        deadline,
    )?;
    verify_selected_sources(&client, selected, &staged.sources, deadline)?;
    let rows = corpus(&config);
    // The unscoped query confirms this selected view uses a sealed Native ANN
    // directory. Lexical-scope queries below deliberately take its exact path.
    let unscoped = client.search_semantic(
        ViewSelection::Exact(selected),
        semantic.instance,
        quality_query(0, &config)?,
        &budget().capped_at(deadline),
    )?;
    require(
        matches!(
            unscoped.traversal,
            NativeSemanticTraversal::Approximate { .. }
        ) && unscoped.coverage.status == CoverageStatus::Complete,
        "filtered fixture did not reach sealed Native ANN coverage",
    )?;
    let view = client.read_view(
        ViewSelection::Exact(selected),
        &budget().capped_at(deadline),
    )?;
    let full = QualitySelection {
        view: selected,
        source_owners: view.source.owners,
        instance: semantic.instance,
        config: &config,
        rows: &rows,
    };
    // Query 2's global winner is outside the twelve narrow lexical members.
    let global_first = exact_top_k(&rows, &query_direction(2, &config)?, 1);
    require_equal(
        &global_first.first().map(String::as_str),
        &Some("row-122"),
        "independent unfiltered top-1 for the narrow query",
    )?;
    for case in [
        FilterCase {
            query: WIDE,
            expected_count: 192,
            includes: |_| true,
        },
        FilterCase {
            query: NARROW,
            expected_count: 12,
            includes: |seed| seed.is_multiple_of(16),
        },
        FilterCase {
            query: EMPTY,
            expected_count: 0,
            includes: |_| false,
        },
    ] {
        verify_scope(&client, &full, &staged.sources, &case, deadline)
            .map_err(|error| format!("lexical scope {:?}: {error:#}", case.query))?;
    }
    quality_stop("filtered selected daemon shutdown", daemon)?;
    stub.finish()?;
    read_view_daemon_witness::write(
        [executable],
        "native-ann-filtered.json",
        &nextest_test_event(
            module_path!(),
            "product_native_ann_selected_lexical_scopes_match_independent_filtered_gold",
        ),
        None,
    )
}
