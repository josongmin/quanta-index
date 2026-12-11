//! Repository file predicate through the published Native source cut and SDK.

use super::*;
use quanta_index_contract::{
    RepoId,
    native_protocol::{
        NativeReadSessionRequest, NativeReadSessionStatus, NativeTextPage, NativeTextPathCursorV1,
    },
};
use quanta_index_core::index::SourceRecordOwner;
use quanta_index_searchd_runtime::native::NativeRetainedReadWork;

// A repository identity is attached by StageRepositorySources, not inferred
// from the relative path or from the source body at query time.
fn publish_repository_sources<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    expected: quanta_index_contract::index::ViewRef,
    sequence: u64,
    sources: &[(&RepoId, u8, &str, &str, Option<&str>)],
) -> TestResult<quanta_index_contract::index::ViewRef> {
    let operation = operation(sequence);
    let ingress = client.begin_input(operation, &budget())?;
    let mut mutations = Vec::with_capacity(sources.len());
    for (repository, stable_id, path, body, language) in sources {
        let response = client.request(
            NativeIndexRequest::StageRepositorySources {
                ingress,
                repository: (*repository).clone(),
                inputs: vec![SourceInput {
                    path: (*path).into(),
                    bytes: body.as_bytes().to_vec(),
                    text: SourceTextAdmission::Utf8 {
                        policy: Digest([31; 32]),
                    },
                    language: language
                        .map(quanta_index_contract::lex::LanguageCode::new)
                        .transpose()?,
                }],
            },
            &budget(),
        )?;
        let NativeIndexResponse::StagedSources(records) = response else {
            return Err(format!("repository source staging differs: {response:?}").into());
        };
        let [source] = records.as_slice() else {
            return Err("repository source staging returned unexpected count".into());
        };
        mutations.push(OwnerMutation {
            owner: OwnerKey {
                producer: operation.producer,
                stable_id: StableOwnerId([*stable_id; 16]),
            },
            expected: None,
            next: Some(*source),
        });
    }
    let prior = client.read_view(ViewSelection::Exact(expected), &budget())?;
    let owners = client.stage_mutations(ingress, mutations, &budget())?;
    let event_sequence = sequence
        .checked_sub(1)
        .ok_or("repository source event sequence underflow")?;
    let mut transition = SourceTransition {
        expected_source: prior.source,
        owners,
        events: Vec::new(),
    };
    transition.events.push(SourceEvent {
        producer: operation.producer,
        stream: operation.stream,
        stream_epoch: 1,
        predecessor: event_sequence
            .checked_sub(1)
            .ok_or("repository source event predecessor underflow")?,
        sequence: event_sequence,
        payload: transition.owner_digest()?,
    });
    published(&client.submit(
        UpdateRequest {
            operation,
            expected_view: expected,
            kind: UpdateKind::SourceAdvance(transition),
        },
        &budget(),
    )?)
}

fn page<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    session: &NativeReadSessionStatus,
    query: &str,
    top_k: u32,
) -> TestResult<NativeTextPage> {
    let result = client
        .search_text_page_in_read_session(
            session,
            native_text_spec().instance,
            native_text_request(query, top_k),
            None,
            &budget(),
        )
        .map_err(|error| {
            format!(
                "repository predicate {query:?} on {:?} with lease expiry {}: {error}",
                session.view, session.expires_at_ms,
            )
        })?;
    assert_eq!(result.view, session.view);
    Ok(result)
}

fn owners(page: &NativeTextPage) -> Vec<StableOwnerId> {
    page.hits.iter().map(|hit| hit.owner.stable_id).collect()
}

#[test]
fn tree_keyword_scope_survives_missing_foreign_source() -> TestResult {
    keyword_scope_survives_missing_foreign_source(
        TextRecipe::new(Digest([31; 32])),
        native_text_spec().format,
    )
}

#[test]
fn segment_v1_keyword_scope_survives_missing_foreign_source() -> TestResult {
    keyword_scope_survives_missing_foreign_source(
        TextRecipe::segmented_full(Digest([31; 32])),
        StorageFormatId([76; 16]),
    )
}

#[test]
fn layered_keyword_scope_survives_missing_foreign_source() -> TestResult {
    keyword_scope_survives_missing_foreign_source(
        TextRecipe::segmented_layered(Digest([31; 32])),
        StorageFormatId([77; 16]),
    )
}

fn keyword_scope_survives_missing_foreign_source(
    recipe: TextRecipe,
    format: StorageFormatId,
) -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let service = super::super::read_session_service_with_recipe(
        root.path(),
        &socket,
        Duration::from_secs(120),
        None,
        work_limits(),
        test_reclaim_config(),
        NativeReadSessionConfig::default(),
        (recipe, format),
        |reader| reader,
    )?;
    let observed = Arc::new(Mutex::new(Vec::<NativeRetainedReadWork>::new()));
    let sink = Arc::clone(&observed);
    service.observe_retained_read_work(Arc::new(move |work| {
        if let Ok(mut rows) = sink.lock() {
            rows.push(work);
        }
    }))?;
    let running = NativeServiceGuard::start(service);
    let client = NativeUdsClient::new(&socket);
    let mut spec = native_text_spec();
    spec.policy = recipe.output_policy();
    spec.format = format;
    let instance = spec.instance;
    let configured = create_text_workspace_with_profile(
        &client,
        IndexProfile {
            instances: vec![spec],
        },
    )?;
    let repo_a = RepoId::new("corp-a")?;
    let repo_b = RepoId::new("corp-b")?;
    let shared = "src/needle.rs";
    // V1 also uses this path: one FULL publication from an empty Source cut.
    let view = publish_repository_sources(
        &client,
        configured,
        2,
        &[
            (&repo_a, 1, shared, "needle marker alpha", Some("rust")),
            (
                &repo_a,
                2,
                "src/clean.rs",
                "neutral second document",
                Some("rust"),
            ),
            (
                &repo_b,
                3,
                shared,
                "needle marker needle outsider",
                Some("rust"),
            ),
        ],
    )?;
    let exact_path = quanta_index_contract::ExactRepoRelativePathV1::new(shared)?;
    let query_page = |session, expression: &str, exact: bool, repository| {
        let mut query = native_text_request(expression, 10);
        if exact {
            query.constraints.repo_relative_path_exact = Some(exact_path.clone());
        }
        client.request(
            NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchTextPathPageV1 {
                session,
                instance,
                query,
                after: None,
                repository,
            }),
            &budget(),
        )
    };
    let cases: [(&str, bool, &[u8]); 10] = [
        ("select:path needle", false, &[1]),
        ("select:path needle", true, &[1]),
        // Both terms exist only in bodies. This reaches the Layered owner
        // merge under a repository scope, without a path or overlay witness.
        ("select:path marker AND alpha", false, &[1]),
        ("select:path marker AND outsider", false, &[]),
        ("select:path marker AND alpha lang:rust", false, &[1]),
        ("select:path marker AND alpha lang:python", false, &[]),
        (
            "select:path needle AND path.regex('src/needle[.]rs')",
            false,
            &[1],
        ),
        ("select:path needle OR NOT marker", false, &[1, 2]),
        ("select:path \"needle marker\"", false, &[1]),
        ("select:path outsider", false, &[]),
    ];
    let healthy = client.open_read_session(ViewSelection::Exact(view), [90; 32], &budget())?;
    let mut baseline = Vec::new();
    for (expression, exact, expected) in cases {
        let NativeIndexResponse::TextPathPageV1(page) =
            query_page(healthy.session, expression, exact, Some(repo_a.clone()))?
        else {
            return Err("healthy scoped keyword did not return a path page".into());
        };
        assert_eq!(page.ranked.ranking.matched, u64::try_from(expected.len())?);
        assert_eq!(
            page.ranked.repositories,
            vec![repo_a.clone(); expected.len()]
        );
        let mut actual: Vec<_> = page
            .ranked
            .ranking
            .hits
            .iter()
            .map(|hit| hit.owner.stable_id)
            .collect();
        actual.sort_unstable();
        let owners: Vec<_> = expected.iter().map(|id| StableOwnerId([*id; 16])).collect();
        assert_eq!(actual, owners, "{expression}");
        baseline.push(page);
    }
    let _released = client.release_read_session(&healthy, &budget())?;
    let source_file = |stable_id| -> TestResult<_> {
        let owner = OwnerKey {
            producer: operation(2).producer,
            stable_id: StableOwnerId([stable_id; 16]),
        };
        let lookup =
            client.lookup_source_owners(ViewSelection::Exact(view), vec![owner], &budget())?;
        let source = lookup
            .rows
            .as_slice()
            .first()
            .and_then(|row| row.source)
            .ok_or("missing Source fixture")?;
        native_object_file(root.path(), source)
    };
    let withhold = |stable_id, read: &mut dyn FnMut() -> TestResult| -> TestResult {
        let file = source_file(stable_id)?;
        let hidden = root.path().join("withheld-keyword-source");
        std::fs::rename(&file, &hidden)?;
        let result = read();
        std::fs::rename(&hidden, &file)?;
        result
    };
    let cold = client.open_read_session(ViewSelection::Exact(view), [91; 32], &budget())?;
    withhold(3, &mut || {
        for ((expression, exact, _), expected) in cases.into_iter().zip(&baseline) {
            let NativeIndexResponse::TextPathPageV1(page) =
                query_page(cold.session, expression, exact, Some(repo_a.clone()))?
            else {
                return Err("cold scoped keyword did not return a path page".into());
            };
            assert_eq!(page.ranked, expected.ranked, "{expression}");
            assert_eq!(page.remaining, expected.remaining, "{expression}");
            assert_eq!(page.after, expected.after, "{expression}");
            assert_eq!(page.code_search, expected.code_search, "{expression}");
        }
        assert!(
            matches!(query_page(cold.session, "select:path needle", false, None),
            Err(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::CorruptObject)
        );
        assert!(
            matches!(query_page(cold.session, "select:path marker AND outsider", false, None),
            Err(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::CorruptObject)
        );
        Ok(())
    })?;
    {
        let work = observed.lock().map_err(|_| "work observer poisoned")?;
        let last = cases.len().checked_sub(1).ok_or("no query cases")?;
        for (ordinal, posting_hits) in [(0, 4), (last, 1)] {
            let cold_ordinal = cases
                .len()
                .checked_add(ordinal)
                .ok_or("query ordinal overflow")?;
            for index in [ordinal, cold_ordinal] {
                let row = work.get(index).ok_or("missing keyword work observation")?;
                assert!(row.succeeded);
                let visits = row.query_visits.ok_or("missing query visits")?;
                assert!(!visits.overflowed);
                assert_eq!(visits.posting_hits, posting_hits);
            }
        }
    }
    let _released = client.release_read_session(&cold, &budget())?;
    let selected = client.open_read_session(ViewSelection::Exact(view), [92; 32], &budget())?;
    withhold(1, &mut || {
        assert!(matches!(
            query_page(selected.session, "select:path needle", false, Some(repo_a.clone())),
            Err(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::CorruptObject
        ));
        assert!(matches!(
            query_page(
                selected.session,
                "select:path marker AND alpha",
                false,
                Some(repo_a.clone())
            ),
            Err(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::CorruptObject
        ));
        Ok(())
    })?;
    let _released = client.release_read_session(&selected, &budget())?;
    running.stop()?;
    Ok(())
}

#[cfg(feature = "raw-source-pack-experiment")]
#[test]
fn layered_raw_pack_scoped_query_ignores_corrupt_foreign_source() -> TestResult {
    use std::{
        fs::{self, DirBuilder, OpenOptions},
        os::unix::fs::{DirBuilderExt as _, FileExt as _},
    };

    use quanta_index_storage::{RawSourcePack, RawSourcePackSet};

    use super::literal_anchor::raw_pack_experiment::Experiment;

    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let recipe = TextRecipe::segmented_layered(Digest([31; 32]));
    let format = StorageFormatId([77; 16]);
    let loose_service = super::super::read_session_service_with_recipe(
        root.path(),
        &socket,
        Duration::from_secs(120),
        None,
        work_limits(),
        test_reclaim_config(),
        NativeReadSessionConfig::default(),
        (recipe, format),
        |reader| reader,
    )?;
    let running = NativeServiceGuard::start(loose_service);
    let client = NativeUdsClient::new(&socket);
    let mut spec = native_text_spec();
    spec.policy = recipe.output_policy();
    spec.format = format;
    let instance = spec.instance;
    let configured = create_text_workspace_with_profile(
        &client,
        IndexProfile {
            instances: vec![spec],
        },
    )?;
    let repo_a = RepoId::new("corp-a")?;
    let repo_b = RepoId::new("corp-b")?;
    let view = publish_repository_sources(
        &client,
        configured,
        2,
        &[
            (
                &repo_a,
                1,
                "src/shared.rs",
                "needle marker alpha",
                Some("rust"),
            ),
            (
                &repo_b,
                2,
                "src/shared.rs",
                "needle marker outsider",
                Some("rust"),
            ),
        ],
    )?;
    let latest = client.read_view(ViewSelection::Exact(view), &budget())?;
    let source = |stable_id| -> TestResult<ObjectRef> {
        let owner = OwnerKey {
            producer: operation(2).producer,
            stable_id: StableOwnerId([stable_id; 16]),
        };
        let lookup =
            client.lookup_source_owners(ViewSelection::Exact(view), vec![owner], &budget())?;
        lookup
            .rows
            .as_slice()
            .first()
            .and_then(|row| row.source)
            .ok_or_else(|| "missing pinned SourceRecord".into())
    };
    let source_a = source(1)?;
    let source_b = source(2)?;
    let query = |session, repository: Option<RepoId>| {
        client.request(
            NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchTextPathPageV1 {
                session,
                instance,
                query: native_text_request("select:path needle", 10),
                after: None,
                repository,
            }),
            &budget(),
        )
    };
    let loose_session =
        client.open_read_session(ViewSelection::Exact(view), [81; 32], &budget())?;
    let NativeIndexResponse::TextPathPageV1(loose_a) =
        query(loose_session.session, Some(repo_a.clone()))?
    else {
        return Err("loose scoped query returned no page".into());
    };
    assert_eq!(loose_a.ranked.ranking.matched, 1);
    let [hit] = loose_a.ranked.ranking.hits.as_slice() else {
        return Err("loose scoped query returned an unexpected hit count".into());
    };
    assert_eq!(hit.owner.stable_id, StableOwnerId([1; 16]));
    let _released = client.release_read_session(&loose_session, &budget())?;
    running.stop()?;

    let store_root = root.path().canonicalize()?.join("native-objects");
    let directory = store_root.join("w0-source-packs");
    DirBuilder::new().mode(0o700).create(&directory)?;
    let store = FileObjectStore::open(&store_root)?;
    let mut work = WorkBudget::with_request(work_limits(), budget());
    let foreign_path = directory.join("foreign.pack");
    let packs = RawSourcePackSet::new(
        vec![
            RawSourcePack::prepare(
                &store,
                &directory.join("selected.pack"),
                &[source_a],
                1024 * 1024,
                &mut work,
            )?,
            RawSourcePack::prepare(&store, &foreign_path, &[source_b], 1024 * 1024, &mut work)?,
        ],
        &work,
    )?;
    drop(store);
    let foreign = OpenOptions::new().write(true).open(&foreign_path)?;
    let last_byte = fs::metadata(&foreign_path)?
        .len()
        .checked_sub(1)
        .ok_or("empty foreign Source pack")?;
    foreign.write_all_at(b"X", last_byte)?;
    foreign.sync_all()?;
    drop(foreign);

    let experiment = Experiment::new(packs, latest.identity, latest.source);
    let packed_service = super::super::read_session_service_with_recipe(
        root.path(),
        &socket,
        Duration::from_secs(120),
        None,
        work_limits(),
        test_reclaim_config(),
        NativeReadSessionConfig::default(),
        (recipe, format),
        |reader| experiment.wrap(reader),
    )?;
    experiment.bind_io(&packed_service)?;
    let packed = NativeServiceGuard::start(packed_service);
    let packed_client = NativeUdsClient::new(&socket);
    let loose_pins = view_pin_count(root.path(), view.sequence)?;
    let session =
        packed_client.open_read_session(ViewSelection::Exact(view), [82; 32], &budget())?;
    assert!(view_pin_count(root.path(), view.sequence)? > loose_pins);
    let packed_query = |repository| {
        packed_client.request(
            NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchTextPathPageV1 {
                session: session.session,
                instance,
                query: native_text_request("select:path needle", 10),
                after: None,
                repository,
            }),
            &budget(),
        )
    };
    let NativeIndexResponse::TextPathPageV1(scoped_a) = packed_query(Some(repo_a.clone()))? else {
        return Err("packed scoped query returned no page".into());
    };
    assert_eq!(scoped_a.ranked, loose_a.ranked);
    assert_eq!(scoped_a.remaining, loose_a.remaining);
    assert_eq!(scoped_a.after, loose_a.after);
    for repository in [Some(repo_b), None] {
        assert!(matches!(
            packed_query(repository),
            Err(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::CorruptObject
        ));
        assert_eq!(experiment.live_pack_fds()?, 0);
    }
    let _released = packed_client.release_read_session(&session, &budget())?;
    assert_eq!(view_pin_count(root.path(), view.sequence)?, loose_pins);
    packed.stop()?;
    assert_eq!(experiment.live_pack_fds()?, 0);
    Ok(())
}

#[test]
fn protected_repository_path_cursor_rejects_foreign_artifact_before_witness_reads() -> TestResult {
    for share in [0, NativeReadSessionConfig::default().text_order_memory] {
        check_protected_repository_path_cursor_artifact(share)?;
    }
    Ok(())
}

fn check_protected_repository_path_cursor_artifact(text_order_memory: u64) -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let recipe = TextRecipe::new(Digest([31; 32]));
    let service = super::super::read_session_service_with_recipe(
        root.path(),
        &socket,
        Duration::from_secs(120),
        None,
        work_limits(),
        test_reclaim_config(),
        NativeReadSessionConfig {
            text_order_memory,
            ..NativeReadSessionConfig::default()
        },
        (recipe, native_text_spec().format),
        |reader| reader,
    )?;
    let observed = Arc::new(Mutex::new(Vec::<NativeRetainedReadWork>::new()));
    let sink = Arc::clone(&observed);
    service.observe_retained_read_work(Arc::new(move |work| {
        if let Ok(mut rows) = sink.lock() {
            rows.push(work);
        }
    }))?;
    let running = NativeServiceGuard::start(service);
    let checked = (|| -> TestResult {
        let client = NativeUdsClient::new(&socket);
        let configured = create_text_workspace(&client)?;
        let repo_a = RepoId::new("corp-a")?;
        let repo_b = RepoId::new("corp-b")?;
        let view = publish_repository_sources(
            &client,
            configured,
            2,
            &[
                (&repo_a, 1, "body/first.rs", "two in A", Some("rust")),
                (&repo_a, 2, "body/second.rs", "two again in A", Some("rust")),
                (&repo_a, 3, "witness/same.rs", "needle in A", Some("rust")),
                (&repo_b, 4, "body/first.rs", "two two in B", Some("rust")),
                (&repo_b, 5, "witness/same.rs", "needle in B", Some("rust")),
            ],
        )?;
        let held = client.open_read_session(ViewSelection::Exact(view), [85; 32], &budget())?;
        let instance = native_text_spec().instance;
        let query = native_text_request(
            "select:path two AND repo:has.file(path:witness/same.rs, content:needle)",
            1,
        );
        let path_page = |after: Option<NativeTextPathCursorV1>| {
            client.request(
                NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchTextPathPageV1 {
                    session: held.session,
                    instance,
                    query: query.clone(),
                    after,
                    repository: Some(repo_a.clone()),
                }),
                &budget(),
            )
        };

        let NativeIndexResponse::TextPathPageV1(first) = path_page(None)? else {
            return Err("first scoped witness page returned no path page".into());
        };
        assert_eq!(first.ranked.ranking.matched, 2);
        assert_eq!(first.remaining, 2);
        assert_eq!(first.ranked.repositories, [repo_a.clone()]);
        let [first_hit] = first.ranked.ranking.hits.as_slice() else {
            return Err("first scoped witness page did not contain one hit".into());
        };
        let cursor = first
            .after
            .ok_or("first scoped witness page has no cursor")?;
        assert_eq!(cursor.artifact, first.ranked.ranking.artifact);
        let mut foreign = cursor.clone();
        foreign.artifact = ObjectRef(Digest([255; 32]));
        assert_ne!(foreign.artifact, cursor.artifact);
        let refused = path_page(Some(foreign));
        assert!(
            matches!(&refused, Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::InvalidInput),
            "foreign artifact returned a path page: {refused:?}"
        );

        let NativeIndexResponse::TextPathPageV1(second) = path_page(Some(cursor))? else {
            return Err("original cursor did not return a continuation page".into());
        };
        assert_eq!(second.ranked.ranking.matched, 2);
        assert_eq!(second.remaining, 1);
        assert_eq!(second.ranked.repositories, [repo_a.clone()]);
        assert!(second.after.is_none());
        let [second_hit] = second.ranked.ranking.hits.as_slice() else {
            return Err("continuation did not contain one hit".into());
        };
        let mut actual = [first_hit.owner.stable_id, second_hit.owner.stable_id];
        actual.sort_unstable();
        assert_eq!(actual, [StableOwnerId([1; 16]), StableOwnerId([2; 16])]);

        let work = observed.lock().map_err(|_| "work observer poisoned")?;
        let [initial, invalid, continued] = work.as_slice() else {
            return Err(format!("expected three scoped path-page observations: {work:?}").into());
        };
        for sample in [initial, invalid, continued] {
            assert_eq!(sample.session, held.session);
            assert_eq!(sample.rank_share.capacity, text_order_memory);
            assert_eq!(sample.rank_share.used, initial.rank_share.used);
            assert!(
                !sample
                    .query_visits
                    .ok_or("missing query visits")?
                    .overflowed
            );
        }
        assert!(initial.succeeded && !invalid.succeeded && continued.succeeded);
        assert_eq!(initial.rank_share.used > 0, text_order_memory > 0);
        assert!(
            initial
                .query_visits
                .ok_or("missing first-page visits")?
                .body_fetches
                > 0
        );
        assert_eq!(
            invalid
                .query_visits
                .ok_or("missing refused-page visits")?
                .body_fetches,
            0,
            "foreign artifact fetched a repository witness before refusal"
        );
        if text_order_memory == 0 {
            assert!(
                continued
                    .query_visits
                    .ok_or("missing continuation visits")?
                    .body_fetches
                    > 0,
                "original cursor did not re-read its content witness on the cold path"
            );
        }
        drop(work);
        let _released = client.release_read_session(&held, &budget())?;
        Ok(())
    })();
    let stopped = running.stop();
    checked?;
    stopped
}

#[test]
fn text_cursor_rejects_foreign_artifact_before_witness_reads() -> TestResult {
    for share in [0, NativeReadSessionConfig::default().text_order_memory] {
        check_text_cursor_artifact(share)?;
    }
    Ok(())
}

fn check_text_cursor_artifact(text_order_memory: u64) -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let service = super::super::read_session_service_with_recipe(
        root.path(),
        &socket,
        Duration::from_secs(120),
        None,
        work_limits(),
        test_reclaim_config(),
        NativeReadSessionConfig {
            text_order_memory,
            ..NativeReadSessionConfig::default()
        },
        (TextRecipe::new(Digest([31; 32])), native_text_spec().format),
        |reader| reader,
    )?;
    let observed = Arc::new(Mutex::new(Vec::<NativeRetainedReadWork>::new()));
    let sink = Arc::clone(&observed);
    service.observe_retained_read_work(Arc::new(move |work| {
        if let Ok(mut rows) = sink.lock() {
            rows.push(work);
        }
    }))?;
    let running = NativeServiceGuard::start(service);
    let checked = (|| -> TestResult {
        let client = NativeUdsClient::new(&socket);
        let configured = create_text_workspace(&client)?;
        let repo = RepoId::new("corp-a")?;
        let view = publish_repository_sources(
            &client,
            configured,
            2,
            &[
                (&repo, 1, "body/first.rs", "two in A", Some("rust")),
                (&repo, 2, "body/second.rs", "two again in A", Some("rust")),
                (&repo, 3, "witness/same.rs", "needle in A", Some("rust")),
            ],
        )?;
        let held = client.open_read_session(ViewSelection::Exact(view), [86; 32], &budget())?;
        let instance = native_text_spec().instance;
        let query = native_text_request(
            "two AND repo:has.file(path:witness/same.rs, content:needle)",
            1,
        );
        let first = client.search_text_page_in_read_session(
            &held,
            instance,
            query.clone(),
            None,
            &budget(),
        )?;
        let cursor = first.after.ok_or("first owner page has no cursor")?;
        assert_eq!((first.matched, first.remaining), (2, 2));
        let mut foreign = cursor;
        foreign.artifact = ObjectRef(Digest([255; 32]));
        assert_ne!(foreign.artifact, cursor.artifact);
        let refused = client.request(
            NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchTextPage {
                session: held.session,
                instance,
                query: query.clone(),
                after: Some(foreign),
            }),
            &budget(),
        );
        assert!(
            matches!(&refused, Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::InvalidInput),
            "foreign artifact did not return InvalidInput: {refused:?}"
        );
        let continued = client.search_text_page_in_read_session(
            &held,
            instance,
            query,
            Some(cursor),
            &budget(),
        )?;
        assert_eq!((continued.matched, continued.remaining), (2, 1));
        assert!(continued.after.is_none());
        let [first_hit] = first.hits.as_slice() else {
            return Err("first owner page must contain one hit".into());
        };
        let [next_hit] = continued.hits.as_slice() else {
            return Err("owner continuation must contain one hit".into());
        };
        let mut owners = [first_hit.owner.stable_id, next_hit.owner.stable_id];
        owners.sort_unstable();
        assert_eq!(owners, [StableOwnerId([1; 16]), StableOwnerId([2; 16])]);

        let work = observed.lock().map_err(|_| "work observer poisoned")?;
        let [initial, invalid, next] = work.as_slice() else {
            return Err(format!("expected three owner-page observations: {work:?}").into());
        };
        assert!(initial.succeeded && !invalid.succeeded && next.succeeded);
        assert_eq!(initial.rank_share.used > 0, text_order_memory > 0);
        for sample in [initial, invalid, next] {
            let visits = sample.query_visits.ok_or("missing query visits")?;
            assert_eq!(sample.session, held.session);
            assert_eq!(sample.rank_share.capacity, text_order_memory);
            assert_eq!(sample.rank_share.used, initial.rank_share.used);
            assert!(!visits.overflowed);
        }
        assert!(
            initial
                .query_visits
                .ok_or("missing first-page visits")?
                .body_fetches
                > 0
        );
        assert_eq!(
            invalid
                .query_visits
                .ok_or("missing refused-page visits")?
                .body_fetches,
            0
        );
        if text_order_memory == 0 {
            assert!(
                next.query_visits
                    .ok_or("missing continuation visits")?
                    .body_fetches
                    > 0
            );
        }
        drop(work);
        let _released = client.release_read_session(&held, &budget())?;
        Ok(())
    })();
    let stopped = running.stop();
    checked?;
    stopped
}

#[test]
fn protected_repository_path_page_does_not_read_outside_witness_bodies() -> TestResult {
    const B_WITNESS_BODY: &str = "needle outsidermarker in B";
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let service =
        read_session_service_with_retention(root.path(), &socket, Duration::from_secs(120), None)?;
    let observed = Arc::new(Mutex::new(Vec::<NativeRetainedReadWork>::new()));
    let sink = Arc::clone(&observed);
    service.observe_retained_read_work(Arc::new(move |work| {
        if let Ok(mut rows) = sink.lock() {
            rows.push(work);
        }
    }))?;
    let running = NativeServiceGuard::start(service);
    let client = NativeUdsClient::new(&socket);
    let configured = create_text_workspace(&client)?;
    let repo_a = RepoId::new("corp-a")?;
    let repo_b = RepoId::new("corp-b")?;
    let a_only = publish_repository_sources(
        &client,
        configured,
        2,
        &[
            (&repo_a, 1, "body/pick.rs", "two in A", Some("rust")),
            (&repo_a, 2, "witness/same.rs", "needle in A", Some("rust")),
        ],
    )?;
    let page = |view, key| -> TestResult<_> {
        let session = client.open_read_session(ViewSelection::Exact(view), [key; 32], &budget())?;
        let response = client.request(
            NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchTextPathPageV1 {
                session: session.session,
                instance: native_text_spec().instance,
                query: native_text_request(
                    "select:path two AND repo:has.file(path:witness/.*, content:needle)",
                    1,
                ),
                after: None,
                repository: Some(repo_a.clone()),
            }),
            &budget(),
        )?;
        let _released = client.release_read_session(&session, &budget())?;
        let NativeIndexResponse::TextPathPageV1(page) = response else {
            return Err("protected repository witness query returned no path page".into());
        };
        assert_eq!(page.ranked.ranking.matched, 1);
        assert_eq!(page.ranked.repositories, [repo_a.clone()]);
        let [hit] = page.ranked.ranking.hits.as_slice() else {
            return Err("protected repository witness query returned no unique hit".into());
        };
        assert_eq!(hit.owner.stable_id, StableOwnerId([1; 16]));
        assert_eq!(hit.path.as_str(), "body/pick.rs");
        Ok(())
    };
    page(a_only, 81)?;
    let mixed = publish_repository_sources(
        &client,
        a_only,
        3,
        &[
            (&repo_b, 3, "witness/same.rs", B_WITNESS_BODY, Some("rust")),
            (&repo_b, 4, "witness/second.rs", "needle two", Some("rust")),
            (&repo_b, 5, "witness/third.rs", "needle three", Some("rust")),
        ],
    )?;
    page(mixed, 82)?;
    // Grow only B past a witness scan page, with bodies that would satisfy
    // the A query's witness predicate if admitted.
    let foreign: Vec<_> = (6_u8..=134)
        .map(|id| {
            (
                id,
                format!("witness/foreign-{id:03}.rs"),
                format!("needle in foreign source {id}"),
            )
        })
        .collect();
    let foreign_sources: Vec<_> = foreign
        .iter()
        .map(|(id, path, body)| (&repo_b, *id, path.as_str(), body.as_str(), Some("rust")))
        .collect();
    let grown = publish_repository_sources(&client, mixed, 4, &foreign_sources)?;
    page(grown, 84)?;
    {
        let work = observed.lock().map_err(|_| "work observer poisoned")?;
        let [a_only, mixed, grown] = work.as_slice() else {
            return Err(format!("expected exactly three path-page observations: {work:?}").into());
        };
        let a_only_visits = a_only.query_visits.ok_or("missing A-only query visits")?;
        assert!(
            a_only_visits.body_fetches > 0,
            "the selected query must read its A witness"
        );
        for sample in [a_only, mixed, grown] {
            let visits = sample
                .query_visits
                .ok_or("missing path-page query visits")?;
            assert!(sample.succeeded && !visits.overflowed);
            assert_eq!(
                visits.body_fetches, a_only_visits.body_fetches,
                "B witness bodies were charged to A"
            );
        }
    }

    let held = client.open_read_session(ViewSelection::Exact(grown), [83; 32], &budget())?;
    let path_page = |query: &str, repository: Option<RepoId>| {
        client.request(
            NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchTextPathPageV1 {
                session: held.session,
                instance: native_text_spec().instance,
                query: native_text_request(query, 1),
                after: None,
                repository,
            }),
            &budget(),
        )
    };
    let positive =
        "select:path two AND repo:has.file(path:witness/same.rs, content:outsidermarker)";
    let negative =
        "select:path two AND NOT repo:has.file(path:witness/same.rs, content:outsidermarker)";
    let NativeIndexResponse::TextPathPageV1(scoped_positive) =
        path_page(positive, Some(repo_a.clone()))?
    else {
        return Err("scoped positive witness returned no path page".into());
    };
    assert_eq!(scoped_positive.ranked.ranking.matched, 0);
    assert!(scoped_positive.ranked.ranking.hits.is_empty());
    let NativeIndexResponse::TextPathPageV1(scoped_negative) =
        path_page(negative, Some(repo_a.clone()))?
    else {
        return Err("scoped negative witness returned no path page".into());
    };
    assert_eq!(scoped_negative.ranked.ranking.matched, 1);
    assert_eq!(scoped_negative.ranked.repositories, [repo_a.clone()]);
    assert_eq!(
        scoped_negative.ranked.ranking.hits[0].owner.stable_id,
        StableOwnerId([1; 16])
    );
    let NativeIndexResponse::TextPathPageV1(unscoped_positive) = path_page(positive, None)? else {
        return Err("unscoped positive witness returned no path page".into());
    };
    assert_eq!(unscoped_positive.ranked.ranking.matched, 1);
    assert_eq!(unscoped_positive.ranked.repositories, [repo_b.clone()]);
    assert_eq!(
        unscoped_positive.ranked.ranking.hits[0].owner.stable_id,
        StableOwnerId([4; 16])
    );

    let witness = OwnerKey {
        producer: operation(3).producer,
        stable_id: StableOwnerId([3; 16]),
    };
    let lookup =
        client.lookup_source_owners(ViewSelection::Exact(grown), vec![witness], &budget())?;
    let source = lookup
        .rows
        .as_slice()
        .first()
        .and_then(|row| row.source)
        .ok_or("B witness source is absent")?;
    let body_ref = quanta_index_contract::index::native_immutable_object_ref_v1(
        B_WITNESS_BODY.as_bytes(),
        &[],
    )
    .ok_or("B witness body has no immutable reference")?;
    let body_file = native_object_file(root.path(), body_ref)?;
    let withheld = root.path().join("withheld-b-witness-body");
    std::fs::rename(&body_file, &withheld)?;
    let withheld_result = (|| -> TestResult {
        assert!(native_object_absent_nofollow(&body_file)?);
        let NativeIndexResponse::TextPathPageV1(scoped_positive) =
            path_page(positive, Some(repo_a.clone()))?
        else {
            return Err(
                "scoped positive witness returned no path page with B body withheld".into(),
            );
        };
        assert_eq!(scoped_positive.ranked.ranking.matched, 0);
        let NativeIndexResponse::TextPathPageV1(scoped_negative) =
            path_page(negative, Some(repo_a.clone()))?
        else {
            return Err(
                "scoped negative witness returned no path page with B body withheld".into(),
            );
        };
        assert_eq!(scoped_negative.ranked.ranking.matched, 1);
        assert_eq!(scoped_negative.ranked.repositories, [repo_a.clone()]);
        assert!(matches!(
            path_page(positive, None),
            Err(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::CorruptObject
        ));
        Ok(())
    })();
    let restore_result = std::fs::rename(&withheld, &body_file);
    restore_result?;
    withheld_result?;
    // An exact path in A must resolve only A's Source record. Withholding
    // B's same-path record exposes an eager cross-repository read.
    let exact_path = quanta_index_contract::ExactRepoRelativePathV1::new("witness/same.rs")?;
    let foreign_record_file = native_object_file(root.path(), source)?;
    let withheld_record = root.path().join("withheld-b-source-record");
    std::fs::rename(&foreign_record_file, &withheld_record)?;
    let exact_result = (|| -> TestResult {
        let exact_page = |expression: &str, repository: Option<RepoId>| {
            let mut query = native_text_request(expression, 1);
            query.constraints.repo_relative_path_exact = Some(exact_path.clone());
            client.request(
                NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchTextPathPageV1 {
                    session: held.session,
                    instance: native_text_spec().instance,
                    query,
                    after: None,
                    repository,
                }),
                &budget(),
            )
        };
        // The source predicate evaluates the exact path candidates. A bare
        // term would also open a view-wide posting cursor that validates DF.
        let expression = concat!(
            "select:path file.contains('needle') AND ",
            "repo:has.file(path:witness/same.rs, content:needle)"
        );
        let NativeIndexResponse::TextPathPageV1(scoped) =
            exact_page(expression, Some(repo_a.clone())).map_err(|error| {
                format!("scoped exact path with foreign Source withheld: {error}")
            })?
        else {
            return Err("scoped exact path returned no page".into());
        };
        assert_eq!(scoped.ranked.ranking.matched, 1);
        assert_eq!(scoped.ranked.repositories, [repo_a.clone()]);
        assert_eq!(
            scoped.ranked.ranking.hits[0].owner.stable_id,
            StableOwnerId([2; 16])
        );
        assert!(matches!(
            exact_page(expression, None),
            Err(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::CorruptObject
        ));
        Ok(())
    })();
    let restore_record = std::fs::rename(&withheld_record, &foreign_record_file);
    restore_record?;
    exact_result?;
    let _released = client.release_read_session(&held, &budget())?;
    running.stop()?;
    let store = FileObjectStore::open(root.path().join("native-objects"))?;
    let mut work = WorkBudget::with_request(work_limits(), budget());
    let stored = store.get(source, &mut work)?;
    let record =
        SourceRecordOwner::decode_json(&stored.payload, &mut work, MemoryLifetime::Retained)?;
    assert_eq!(record.source_repo_id.as_ref(), Some(&repo_b));
    assert_eq!(record.path, "witness/same.rs");
    assert_eq!(record.bytes, body_ref);
    assert_eq!(
        store.get(body_ref, &mut work)?.payload.as_slice(),
        B_WITNESS_BODY.as_bytes()
    );
    Ok(())
}

#[test]
fn repository_file_gate_uses_same_cut_witness_before_ranking_and_keeps_held_view() -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let running = NativeServiceGuard::start(read_session_service(
        root.path(),
        &socket,
        // The test checks retention during publication while the lease is
        // live. Request deadlines and expiry behavior are tested separately.
        Duration::from_secs(120),
    )?);
    let primary = (|| -> TestResult {
        let client = NativeUdsClient::new(socket);
        let configured = create_text_workspace(&client)?;
        let corp_a = RepoId::try_from("corp-a")?;
        let corp_b = RepoId::try_from("corp-b")?;
        let held_view = publish_repository_sources(
            &client,
            configured,
            2,
            &[
                (&corp_a, 1, "body/shared.rs", "two", Some("rust")),
                (
                    &corp_b,
                    2,
                    "body/shared.rs",
                    "two two two two",
                    Some("rust"),
                ),
                (&corp_a, 3, "src/lib.rs", "needle", Some("python")),
                (&corp_b, 4, "src/lib.rs", "other", Some("rust")),
                (&corp_a, 5, "src/split.rs", "other", Some("rust")),
                (&corp_a, 6, "src/other.rs", "needle", Some("rust")),
            ],
        )?;
        let held =
            client.open_read_session(ViewSelection::Exact(held_view), [73; 32], &budget())?;

        let baseline = page(&client, &held, "two", 1)?;
        assert_eq!(baseline.matched, 2);
        assert_eq!(owners(&baseline), [StableOwnerId([2; 16])]);

        let gated = page(
            &client,
            &held,
            "two AND repo:has.file(path:src/lib.rs, content:needle)",
            1,
        )?;
        assert_eq!(gated.matched, 1);
        assert_eq!(owners(&gated), [StableOwnerId([1; 16])]);
        assert_eq!(gated.remaining, 1);

        let language_query = "two AND repo:has.file(path:src/lib.rs, lang:PyThOn, content:needle)";
        let by_language = page(&client, &held, language_query, 1)?;
        assert_eq!(by_language.matched, 1);
        assert_eq!(owners(&by_language), [StableOwnerId([1; 16])]);
        assert_eq!(
            page(
                &client,
                &held,
                "two AND repo:has.file(path:src/lib.rs, lang:rust, content:needle)",
                1
            )?
            .matched,
            0
        );

        let mut sourcegraph = native_text_request("repo:has.file(path:src/lib.rs) needle", 10);
        sourcegraph.syntax = quanta_index_contract::TextQuerySyntax::Sourcegraph;
        let sourcegraph = client.search_text_page_in_read_session(
            &held,
            native_text_spec().instance,
            sourcegraph,
            None,
            &budget(),
        )?;
        assert_eq!(sourcegraph.view, held_view);
        assert_eq!(sourcegraph.matched, 2);
        let mut sourcegraph_owners = owners(&sourcegraph);
        sourcegraph_owners.sort_unstable_by_key(|owner| owner.0);
        assert_eq!(
            sourcegraph_owners,
            [StableOwnerId([3; 16]), StableOwnerId([6; 16])]
        );

        let split = page(
            &client,
            &held,
            "two AND repo:has.file(path:src/split.rs, content:needle)",
            1,
        )?;
        assert_eq!(split.matched, 0);
        assert!(split.hits.is_empty());

        let regex = page(
            &client,
            &held,
            r"two AND repo:has.file(path:src/.*, name:lib\.rs, content:needle)",
            1,
        )?;
        assert_eq!(regex.matched, 1);
        assert_eq!(owners(&regex), [StableOwnerId([1; 16])]);

        let complement = page(
            &client,
            &held,
            "two AND NOT repo:has.file(path:src/lib.rs, content:needle)",
            1,
        )?;
        assert_eq!(complement.matched, 1);
        assert_eq!(owners(&complement), [StableOwnerId([2; 16])]);

        let disjunction = page(
            &client,
            &held,
            "two OR repo:has.file(path:src/lib.rs, content:needle)",
            10,
        )?;
        assert_eq!(disjunction.matched, 5);
        let mut actual = owners(&disjunction);
        actual.sort_unstable_by_key(|owner| owner.0);
        assert_eq!(actual, [1_u8, 2, 3, 5, 6].map(|id| StableOwnerId([id; 16])));

        // The newly published witness changes the latest cut only. The held
        // read session continues to query its original source view.
        let latest = publish_repository_sources(
            &client,
            held_view,
            3,
            &[(&corp_b, 7, "src/new.rs", "needle", None)],
        )?;
        assert_ne!(latest, held_view);
        let held_again = page(&client, &held, "two AND repo:has.file(content:needle)", 2)?;
        assert_eq!(held_again.matched, 1);
        assert_eq!(owners(&held_again), [StableOwnerId([1; 16])]);
        let current =
            client.open_read_session(ViewSelection::Exact(latest), [74; 32], &budget())?;
        let current_page = page(
            &client,
            &current,
            "two AND repo:has.file(content:needle)",
            2,
        )?;
        assert_eq!(current_page.matched, 2);
        let mut current_owners = owners(&current_page);
        current_owners.sort_unstable_by_key(|owner| owner.0);
        assert_eq!(
            current_owners,
            [StableOwnerId([1; 16]), StableOwnerId([2; 16])]
        );

        // Removing the sole authenticated language witness affects only the
        // successor cut; a held session retains the earlier published record.
        let witness = OwnerKey {
            producer: operation(2).producer,
            stable_id: StableOwnerId([3; 16]),
        };
        let lookup =
            client.lookup_source_owners(ViewSelection::Exact(latest), vec![witness], &budget())?;
        let witness_ref = lookup
            .rows
            .as_slice()
            .first()
            .and_then(|row| row.source)
            .ok_or("language witness is absent")?;
        let delete_operation = operation(4);
        let ingress = client.begin_input(delete_operation, &budget())?;
        let changes = client.stage_mutations(
            ingress,
            [OwnerMutation {
                owner: witness,
                expected: Some(witness_ref),
                next: None,
            }],
            &budget(),
        )?;
        let mut transition = SourceTransition {
            expected_source: lookup.source,
            owners: changes,
            events: Vec::new(),
        };
        transition.events.push(SourceEvent {
            producer: delete_operation.producer,
            stream: delete_operation.stream,
            stream_epoch: 1,
            predecessor: 2,
            sequence: 3,
            payload: transition.owner_digest()?,
        });
        let without_witness = published(&client.submit(
            UpdateRequest {
                operation: delete_operation,
                expected_view: latest,
                kind: UpdateKind::SourceAdvance(transition),
            },
            &budget(),
        )?)?;
        let deleted =
            client.open_read_session(ViewSelection::Exact(without_witness), [76; 32], &budget())?;
        assert_eq!(page(&client, &deleted, language_query, 1)?.matched, 0);
        assert_eq!(page(&client, &held, language_query, 1)?.matched, 1);
        let (released, _) = client.release_read_session(&deleted, &budget())?;
        assert_eq!(released.state, NativeReadSessionState::Released);

        let (released, _) = client.release_read_session(&held, &budget())?;
        assert_eq!(released.state, NativeReadSessionState::Released);
        let (released, _) = client.release_read_session(&current, &budget())?;
        assert_eq!(released.state, NativeReadSessionState::Released);
        Ok(())
    })();
    let stopped = running.stop();
    primary?;
    stopped?;
    Ok(())
}

#[test]
fn repository_language_gate_refuses_missing_metadata_over_uds() -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let running = NativeServiceGuard::start(read_session_service(
        root.path(),
        &socket,
        Duration::from_secs(30),
    )?);
    let primary = (|| -> TestResult {
        let client = NativeUdsClient::new(socket);
        let configured = create_text_workspace(&client)?;
        let repository = RepoId::try_from("corp-a")?;
        let view = publish_repository_sources(
            &client,
            configured,
            2,
            &[(&repository, 1, "body/old.rs", "two", None)],
        )?;
        let session = client.open_read_session(ViewSelection::Exact(view), [77; 32], &budget())?;
        for query in [
            "two AND repo:has.file(lang:rust)",
            "two OR repo:has.file(lang:rust)",
        ] {
            assert!(matches!(client.search_text_page_in_read_session(
                &session, native_text_spec().instance, native_text_request(query, 1), None, &budget(),
            ), Err(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::InvalidInput));
        }
        assert_eq!(
            page(
                &client,
                &session,
                "two AND repo:has.file(path:body/old.rs)",
                1
            )?
            .matched,
            1
        );
        let (released, _) = client.release_read_session(&session, &budget())?;
        assert_eq!(released.state, NativeReadSessionState::Released);
        Ok(())
    })();
    let stopped = running.stop();
    primary?;
    stopped?;
    Ok(())
}

#[test]
fn repository_file_gate_refuses_old_cut_without_repository_identity() -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let running = NativeServiceGuard::start(read_session_service(
        root.path(),
        &socket,
        Duration::from_secs(30),
    )?);
    let primary = (|| -> TestResult {
        let client = NativeUdsClient::new(socket);
        let configured = create_text_workspace(&client)?;
        let (view, _) = publish_text_owner(&client, configured, 2, 11, "body/old.rs", "two")?;
        let session = client.open_read_session(ViewSelection::Exact(view), [75; 32], &budget())?;
        let refusal = client.search_text_page_in_read_session(
            &session,
            native_text_spec().instance,
            native_text_request("two AND repo:has.file(path:body/old.rs)", 1),
            None,
            &budget(),
        );
        assert!(matches!(
            refusal,
            Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::InvalidInput
        ));
        let (released, _) = client.release_read_session(&session, &budget())?;
        assert_eq!(released.state, NativeReadSessionState::Released);
        Ok(())
    })();
    let stopped = running.stop();
    primary?;
    stopped?;
    Ok(())
}
