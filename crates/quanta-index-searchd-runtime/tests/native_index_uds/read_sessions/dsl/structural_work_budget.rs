use std::{
    io::{Read, Write},
    net::Shutdown,
    num::NonZeroU64,
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

use quanta_index_contract::{
    CandidateCountV1, ChunkId, ChunkRecord, ExactRepoRelativePathV1, QueryConstraintSetV1, RepoId,
    RepoRelativePath, RuntimeCatalogIngestBatch, StructuralTreeRecord, TextQuerySyntax,
    index::{
        Digest, IndexProfile, OperationKey, UpdateKind, UpdateRequest, ViewRef, ViewSelection,
    },
    lex::LanguageCode,
    native_protocol::{
        NATIVE_DSL_PRODUCER_V1, NativeDslCorpusV1, NativeDslFileV1, NativeDslKindV1,
        NativeDslQueryV1, NativeDslRowsV1, NativeDslRuntimeCatalogV1, NativeDslScopeV1,
        NativeIndexErrorCode, NativeIndexRequest, NativeIndexRequestEnvelope, NativeIndexResponse,
        NativeIndexResponseEnvelope, NativeProtectedStructuralReadScopeV1, NativeReadSessionRequest, NativeReadSessionState,
        NativeReadSessionStatus,
    },
};
use quanta_index_core::{
    CoreError, REQUEST_CANCELLED_CODE, REQUEST_DEADLINE_EXCEEDED_CODE,
    STRUCTURAL_RESOURCE_LIMIT_CODE,
};
use quanta_index_ipc::{IpcServerCounters, RequestEventStageV1, decode_response, encode_request};
use quanta_index_sdk::native_uds::{
    NativeDslChangesV1, NativeDslFileChangeV1, NativeUdsClient, NativeUdsError,
};
use quanta_index_search_plane::test_runtime_barriers::install_structural_count_gate;
use quanta_index_searchd_harness::{
    STRUCTURAL_TREE_CONTENT, STRUCTURAL_TREE_IDENTIFIER, STRUCTURAL_TREE_PATH,
    structural_function_tree_record,
};
use quanta_index_searchd_runtime::native::{
    NativeStructuralDslTestLimit, NativeStructuralDslTestProbe,
};
use sha2::Digest as _;

use super::{
    NativeServiceGuard, TestResult, budget, create_text_workspace, native_text_spec, operation,
    owner, pin, private_root, publish, publish_text_owner, published, query,
    read_session_service_for_structural_overlap, read_session_service_with_retention,
    resource_snapshot_after_response_drain,
};

const ROWS: u32 = 129;
const PAGE_ROWS: u32 = 128;
const OTHER_SCOPE_PATH: &str = "src/structural-budget-other.py";
const QUERY_TEXT: &str = "match { function_item { { identifier :[name] } } }";
const SOCKET_TIMEOUT: Duration = Duration::from_secs(10);
const OVERLAP_GATE_TIMEOUT: Duration = Duration::from_secs(20);

#[test]
fn native_dsl_structural_cpu_refusal_releases_request_before_retry_v1() -> TestResult {
    let limit = NativeStructuralDslTestLimit::WorkUnits(NonZeroU64::try_from(256_u64)?);
    assert_budget_refusal(NonZeroU64::try_from(70_018_u64)?, limit)
}

#[test]
fn native_dsl_structural_scratch_refusal_releases_request_before_retry_v1() -> TestResult {
    let limit = NativeStructuralDslTestLimit::ScratchHeadroom(NonZeroU64::try_from(48 * 1024_u64)?);
    assert_budget_refusal(NonZeroU64::try_from(70_019_u64)?, limit)
}

fn assert_budget_refusal(
    request_id: NonZeroU64,
    limit: NativeStructuralDslTestLimit,
) -> TestResult {
    let probe = Arc::new(NativeStructuralDslTestProbe::new(request_id, limit));
    let fixture = StructuralFixture::start(Arc::clone(&probe))?;
    fixture.assert_exact_pages()?;
    let baseline = fixture.drained_retained_bytes()?;

    let mut peer = fixture.start_request(request_id)?;
    let response: NativeIndexResponseEnvelope = decode_response(&mut peer)?;
    assert_eq!(response.request_id, request_id.get());
    let NativeIndexResponse::Error(error) = response.payload else {
        return Err("Structural refusal sent a successful page".into());
    };
    assert_eq!(error.code, NativeIndexErrorCode::ResourceLimited);
    peer.shutdown(Shutdown::Write)?;
    assert_eq!(peer.read(&mut [0])?, 0, "unexpected frame after refusal");
    drop(peer);

    assert_eq!(fixture.drained_retained_bytes()?, baseline);
    let Some(CoreError::Typed {
        code: STRUCTURAL_RESOURCE_LIMIT_CODE,
        message,
    }) = probe.first_error()
    else {
        return Err(format!(
            "expected typed Structural budget refusal: {:?}",
            probe.first_error()
        )
        .into());
    };
    assert_eq!(probe.diagnostic_refusal(), Some(message.as_str()));
    match limit {
        NativeStructuralDslTestLimit::WorkUnits(_) => {
            assert!(
                message.contains("CPU work allowance exhausted"),
                "{message}"
            );
        }
        NativeStructuralDslTestLimit::ScratchHeadroom(_) => {
            assert!(
                message.contains("interactive scratch allowance exhausted"),
                "{message}"
            );
            assert!(
                [
                    "structural:matcher-scratch",
                    "structural:producer-rows",
                    "structural:producer-bindings"
                ]
                .into_iter()
                .any(|stage| message.contains(stage)),
                "scratch refusal must occur while collecting candidates: {message}"
            );
        }
        NativeStructuralDslTestLimit::Unchanged => {
            return Err("budget refusal test requires a constrained request".into());
        }
    }
    fixture.assert_exact_pages()?;
    assert_eq!(fixture.drained_retained_bytes()?, baseline);
    fixture.release_and_stop()
}

#[test]
fn native_dsl_structural_exact_count_peer_cancel_returns_no_page_v1() -> TestResult {
    let request_id = NonZeroU64::try_from(70_020_u64)?;
    let probe = Arc::new(NativeStructuralDslTestProbe::new(
        request_id,
        NativeStructuralDslTestLimit::Unchanged,
    ));
    let fixture = StructuralFixture::start(Arc::clone(&probe))?;
    fixture.assert_exact_pages()?;
    let baseline = fixture.drained_retained_bytes()?;
    let bytes_before = fixture.transport.snapshot().response_bytes;

    let (entered_send, entered_recv) = mpsc::sync_channel(1);
    let gate = install_structural_count_gate(request_id, move |budget| {
        let (cancelled_send, cancelled_recv) = mpsc::sync_channel(1);
        let _waiter = budget.cancel_waiter(Arc::new(move || {
            let _notified = cancelled_send.try_send(());
        }));
        entered_send.try_send(()).map_err(|error| {
            CoreError::Storage(format!("could not signal Structural count gate: {error}"))
        })?;
        if !budget.is_cancelled() {
            cancelled_recv
                .recv_timeout(SOCKET_TIMEOUT)
                .map_err(|error| {
                    CoreError::Storage(format!("peer did not cancel Structural count: {error}"))
                })?;
        }
        Ok(())
    })?;

    let peer = fixture.start_request(request_id)?;
    entered_recv.recv_timeout(SOCKET_TIMEOUT)?;
    peer.shutdown(Shutdown::Both)?;
    drop(peer);

    assert_eq!(fixture.drained_retained_bytes()?, baseline);
    assert_eq!(fixture.transport.snapshot().response_bytes, bytes_before);
    let events = fixture.transport.recent_request_events_v1()?;
    let stages: Vec<_> = events
        .iter()
        .filter(|event| event.request_id == request_id)
        .map(|event| event.stage)
        .collect();
    assert!(stages.contains(&RequestEventStageV1::DispatchReturned));
    assert!(stages.contains(&RequestEventStageV1::PeerCancelled));
    assert!(!stages.contains(&RequestEventStageV1::ResponseWritten));
    let Some(CoreError::Typed {
        code: REQUEST_CANCELLED_CODE,
        message,
    }) = probe.first_error()
    else {
        return Err(format!(
            "expected cancellation in the evaluator: {:?}",
            probe.first_error()
        )
        .into());
    };
    assert!(message.contains("structural:page-candidate"), "{message}");
    assert!(probe.diagnostic_refusal().is_none());
    drop(gate);

    fixture.assert_exact_pages()?;
    assert_eq!(fixture.drained_retained_bytes()?, baseline);
    fixture.release_and_stop()
}

#[test]
fn native_dsl_structural_cold_corpus_uses_request_admission_and_scope_cache_v1() -> TestResult {
    let request_id = NonZeroU64::try_from(70_023_u64)?;
    // Admit query identity, lowering and the first corpus charge, then refuse
    // on the header.
    let cold_limit = NonZeroU64::try_from(u64::try_from(QUERY_TEXT.len())?.saturating_add(2))?;
    let probe = Arc::new(NativeStructuralDslTestProbe::new(
        request_id,
        NativeStructuralDslTestLimit::WorkUnits(cold_limit),
    ));
    let fixture = StructuralFixture::start_scope_cache(Arc::clone(&probe))?;
    let client = NativeUdsClient::new(fixture.socket.as_path());
    let protected_open = client.request(
        NativeIndexRequest::ReadSession(NativeReadSessionRequest::OpenProtectedStructuralV1 {
            scope: NativeProtectedStructuralReadScopeV1 {
                scope: fixture.query.scope.clone(),
                source_view: fixture.session.view,
                continuation: None,
            },
            open_key: [19; 32],
        }),
        &budget(),
    );
    assert!(matches!(protected_open, Err(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::SnapshotUnavailable));
    // A shape-valid continuation must reach the Original-authority refusal
    // through an exact SDK capability. A locator alone never grants access.
    {
        let sdk = quanta_index_sdk::QuantaIndex::connect_query_only(
            quanta_index_sdk::ConnectOptions::from_native_socket(
                fixture.socket.as_path(),
                ViewSelection::Exact(fixture.session.view),
            ),
        )?;
        let reader = sdk.reader().native()?;
        let memory = quanta_index_ipc::MemoryScope::new(Arc::new(
            super::CountedNativeTestMemory(Arc::new(std::sync::atomic::AtomicU64::new(0))),
        ));
        let projection = quanta_index_contract::index::ObjectRef(Digest([23; 32]));
        let continuation = NativeProtectedStructuralReadScopeV1 {
            scope: fixture.query.scope.clone(),
            source_view: fixture.session.view,
            continuation: Some((fixture.session.view, projection)),
        };
        let refused = reader.open_protected_structural_admitted_v1(
            continuation.clone(), [20; 32], &budget(), &memory,
        )?;
        assert!(matches!(refused.response(), NativeIndexResponse::Error(error)
            if error.code == NativeIndexErrorCode::SnapshotUnavailable));
        let mut foreign = continuation.clone();
        foreign.continuation = Some((ViewRef {
            epoch: fixture.session.view.epoch + 1,
            ..fixture.session.view
        }, projection));
        let mut zero = continuation;
        zero.continuation = Some((fixture.session.view,
            quanta_index_contract::index::ObjectRef(Digest([0; 32]))));
        for invalid in [foreign, zero] {
            assert!(matches!(reader.open_protected_structural_admitted_v1(
                invalid, [21; 32], &budget(), &memory,
            ), Err(quanta_index_sdk::NativeQueryError::ProfileBindingMismatch)));
        }
    }
    // Fund the session's lazy Catalog observation group without warming the
    // Structural corpus. The baseline must compare request-owned memory.
    let _profile = client.read_session_profile(&fixture.session, &budget())?;
    let before = fixture.drained_retained_bytes()?;
    let runtime_query = query(
        &fixture.query.scope,
        NativeDslKindV1::RuntimeMetadata,
        TextQuerySyntax::Sourcegraph,
        "changed:since=1970-01-01T00:00:00.010Z",
    );
    for query in [fixture.query.clone(), runtime_query.clone()] {
        assert!(matches!(
            tracked_search(&fixture, request_id, query)?,
            NativeIndexResponse::Error(error) if error.code == NativeIndexErrorCode::ResourceLimited
        ));
        assert_eq!(fixture.drained_retained_bytes()?, before);
    }
    let reason = probe
        .diagnostic_refusal()
        .ok_or("missing cold Structural refusal")?;
    assert!(reason.contains("structural:cold-header-owner"), "{reason}");
    // The query identity must be refused before any projection lookup. The
    // deliberately absent scope would otherwise fail with SnapshotUnavailable.
    let mut unfunded_identity = fixture.query.clone();
    unfunded_identity.scope.repository = RepoId::new("foreign-repo".to_owned())?;
    assert!(
        unfunded_identity
            .text
            .constraints
            .language_any_of
            .insert(LanguageCode::new("x".repeat(64 * 1024))?)
    );
    assert!(matches!(
        tracked_search(&fixture, request_id, unfunded_identity)?,
        NativeIndexResponse::Error(error) if error.code == NativeIndexErrorCode::ResourceLimited
    ));
    assert_eq!(fixture.drained_retained_bytes()?, before);
    assert!(probe.encode_scratch_live().is_none());
    assert_eq!(probe.corpus_loads().0, 0);
    fixture.release_and_stop()?;

    let probe = Arc::new(NativeStructuralDslTestProbe::new(
        request_id,
        NativeStructuralDslTestLimit::Unchanged,
    ));
    let fixture = StructuralFixture::start_scope_cache(Arc::clone(&probe))?;
    let client = NativeUdsClient::new(fixture.socket.as_path());
    let _profile = client.read_session_profile(&fixture.session, &budget())?;
    let before = fixture.drained_retained_bytes()?;

    let mut scoped = fixture.query.clone();
    scoped.text.constraints = QueryConstraintSetV1::from_exact_repo_relative_path(
        ExactRepoRelativePathV1::new(STRUCTURAL_TREE_PATH)?,
    );
    let mut invalid = scoped.clone();
    invalid.text.query_text = "needle".into();
    assert!(matches!(
        tracked_search(&fixture, request_id, invalid.clone())?,
        NativeIndexResponse::Error(error) if error.code == NativeIndexErrorCode::InvalidInput
    ));
    assert_eq!(fixture.drained_retained_bytes()?, before);
    assert_eq!(probe.corpus_loads(), (0, 0));

    // A bad producer regex passes the shape check, then must drop the
    // materialized scope without publishing it.
    invalid.text.query_text = "match { :[name] where :[name] == /[/ }".into();
    assert!(matches!(
        tracked_search(&fixture, request_id, invalid)?,
        NativeIndexResponse::Error(error) if error.code == NativeIndexErrorCode::InvalidInput
    ));
    assert_eq!(fixture.drained_retained_bytes()?, before);
    assert_eq!(probe.corpus_loads(), (0, 1));

    // Cancellation after the private page is ready still has to pass through
    // the Catalog's final observation. It must leave the scoped cache cold.
    probe.cancel_next_before_ticket_finalization();
    assert!(matches!(
        tracked_search(&fixture, request_id, scoped.clone())?,
        NativeIndexResponse::Error(error) if error.code == NativeIndexErrorCode::Cancelled
    ));
    assert_eq!(fixture.drained_retained_bytes()?, before);
    assert_eq!(probe.corpus_loads(), (0, 2));
    assert!(probe.encode_scratch_live().is_none());

    let NativeIndexResponse::DslPageV1(first) =
        tracked_search(&fixture, request_id, scoped.clone())?
    else {
        return Err("expected only the selected Structural scope".into());
    };
    assert_eq!(
        first.window.candidate_count(),
        CandidateCountV1::Exact(u64::from(ROWS))
    );
    let mut previous_digest = sha2::Sha256::new();
    previous_digest.update(b"quanta-native-dsl-query-v1\0");
    previous_digest.update(serde_json::to_vec(&(
        &scoped.scope,
        scoped.kind,
        &scoped.text,
    ))?);
    assert_eq!(first.query, Digest(previous_digest.finalize().into()));
    let cached = fixture.drained_retained_bytes()?;
    assert!(cached > before);
    assert_eq!(probe.corpus_loads(), (0, 3));
    scoped.text.top_k = 1;
    let NativeIndexResponse::DslPageV1(second) =
        tracked_search(&fixture, request_id, scoped.clone())?
    else {
        return Err("expected the warm Structural scope".into());
    };
    assert_ne!(second.query, first.query);
    assert_eq!(
        second.window.candidate_count(),
        CandidateCountV1::Exact(u64::from(ROWS))
    );
    assert_eq!(second.window.returned(), 1);
    assert_eq!(fixture.drained_retained_bytes()?, cached);
    assert_eq!(probe.corpus_loads(), (1, 3));

    scoped.text.constraints = QueryConstraintSetV1::from_exact_repo_relative_path(
        ExactRepoRelativePathV1::new("src/foreign-scope.rs")?,
    );
    let NativeIndexResponse::DslPageV1(foreign) =
        tracked_search(&fixture, request_id, scoped.clone())?
    else {
        return Err("expected an empty page for a missing path".into());
    };
    assert_eq!(foreign.window.candidate_count(), CandidateCountV1::Exact(0));
    assert!(foreign.after.is_none());
    assert_eq!(probe.corpus_loads(), (1, 3));
    let empty = fixture.drained_retained_bytes()?;
    assert!(empty >= cached && empty.saturating_sub(cached) < cached.saturating_sub(before));

    scoped.text.constraints = QueryConstraintSetV1::from_exact_repo_relative_path(
        ExactRepoRelativePathV1::new(OTHER_SCOPE_PATH)?,
    );
    let inserted = scoped
        .text
        .constraints
        .language_any_of
        .insert(LanguageCode::new("python")?);
    assert!(inserted);
    scoped.text.query_text = "NOT match { struct_item }".into();
    let NativeIndexResponse::DslPageV1(other) = tracked_search(&fixture, request_id, scoped)?
    else {
        return Err("expected the separate Python scope".into());
    };
    assert_eq!(
        other.rows.candidate_ids().collect::<Vec<_>>(),
        ["structural-budget-other"]
    );
    assert_eq!(probe.corpus_loads(), (1, 4));

    let before_runtime = fixture.drained_retained_bytes()?;
    probe.cancel_next_before_ticket_finalization();
    assert!(matches!(
        tracked_search(&fixture, request_id, runtime_query.clone())?,
        NativeIndexResponse::Error(error) if error.code == NativeIndexErrorCode::Cancelled
    ));
    assert_eq!(fixture.drained_retained_bytes()?, before_runtime);
    assert_eq!(probe.corpus_loads(), (1, 6));

    // RuntimeMetadata may fund the shared unfiltered corpus. Structural should
    // reuse that entry while still holding its own evaluator admission.
    let NativeIndexResponse::DslPageV1(runtime) =
        tracked_search(&fixture, request_id, runtime_query)?
    else {
        return Err("expected the RuntimeMetadata page".into());
    };
    assert!(matches!(runtime.rows, NativeDslRowsV1::RuntimeMetadata(_)));
    assert_eq!(probe.corpus_loads(), (1, 8));
    let NativeIndexResponse::DslPageV1(structural) =
        tracked_search(&fixture, request_id, fixture.query.clone())?
    else {
        return Err("expected the shared warm Structural corpus".into());
    };
    assert_eq!(
        structural.window.candidate_count(),
        CandidateCountV1::Exact(u64::from(ROWS))
    );
    assert_eq!(probe.corpus_loads(), (2, 8));
    assert_eq!(probe.encode_scratch_live(), Some(true));
    fixture.release_and_stop()
}

fn tracked_search(
    fixture: &StructuralFixture,
    request_id: NonZeroU64,
    query: NativeDslQueryV1,
) -> TestResult<NativeIndexResponse> {
    let mut peer = fixture.start_query(request_id, query, None)?;
    let response: NativeIndexResponseEnvelope = decode_response(&mut peer)?;
    assert_eq!(response.request_id, request_id.get());
    peer.shutdown(Shutdown::Write)?;
    assert_eq!(peer.read(&mut [0])?, 0);
    Ok(response.payload)
}

#[test]
fn native_dsl_structural_cursor_boundary_refuses_before_clone_v1() -> TestResult {
    const HEADROOM: u64 = 48 * 1024;
    const CURSOR_BYTES: usize = 64 * 1024;
    let request_id = NonZeroU64::try_from(70_025_u64)?;
    let probe = Arc::new(NativeStructuralDslTestProbe::new(
        request_id,
        NativeStructuralDslTestLimit::ScratchHeadroom(NonZeroU64::try_from(HEADROOM)?),
    ));
    let fixture = StructuralFixture::start(Arc::clone(&probe))?;
    let client = NativeUdsClient::new(fixture.socket.as_path());
    let first =
        client.search_dsl_in_read_session_v1(&fixture.session, fixture.query.clone(), &budget())?;
    assert_eq!(first.view, fixture.session.view);
    assert_eq!(first.window.returned(), PAGE_ROWS);
    let cursor = first.after.ok_or("expected an issued Structural cursor")?;
    let baseline = fixture.drained_retained_bytes()?;

    // Preserve the server-issued view, projection and query. Only the
    // candidate ID grows beyond the original request's scratch headroom.
    let mut query = fixture.query.clone();
    let mut oversized = cursor.clone();
    oversized.candidate_id = "x".repeat(CURSOR_BYTES);
    query.after = Some(oversized);
    let mut peer = fixture.start_query(request_id, query, None)?;
    let response: NativeIndexResponseEnvelope = decode_response(&mut peer)?;
    assert_eq!(response.request_id, request_id.get());
    assert!(matches!(
        response.payload,
        NativeIndexResponse::Error(error) if error.code == NativeIndexErrorCode::ResourceLimited
    ));
    peer.shutdown(Shutdown::Write)?;
    assert_eq!(peer.read(&mut [0])?, 0, "unexpected frame after refusal");
    drop(peer);
    assert_eq!(fixture.drained_retained_bytes()?, baseline);
    let reason = probe
        .diagnostic_refusal()
        .ok_or("missing Structural cursor scratch refusal")?;
    assert!(
        reason.contains("structural:native-cursor-boundary"),
        "{reason}"
    );
    assert!(probe.encode_scratch_live().is_none());

    let mut continuation = fixture.query.clone();
    continuation.after = Some(cursor);
    let tail = client.search_dsl_in_read_session_v1(&fixture.session, continuation, &budget())?;
    assert_eq!(tail.window.candidate_count(), CandidateCountV1::Exact(1));
    assert_eq!(
        tail.rows.candidate_ids().collect::<Vec<_>>(),
        ["structural-budget-129"]
    );
    assert!(tail.after.is_none());
    assert_eq!(fixture.drained_retained_bytes()?, baseline);
    fixture.release_and_stop()
}

#[test]
fn native_dsl_structural_cursor_refuses_foreign_view_with_same_projection_v1() -> TestResult {
    let probe = Arc::new(NativeStructuralDslTestProbe::new(
        NonZeroU64::try_from(70_024_u64)?,
        NativeStructuralDslTestLimit::Unchanged,
    ));
    let fixture = StructuralFixture::start(probe)?;
    let client = NativeUdsClient::new(fixture.socket.as_path());
    let first =
        client.search_dsl_in_read_session_v1(&fixture.session, fixture.query.clone(), &budget())?;
    let operation = OperationKey {
        producer: NATIVE_DSL_PRODUCER_V1,
        stream: fixture.query.scope.stream(NativeDslKindV1::RuntimeMetadata),
        ..operation(1)
    };
    let ingress = client.begin_input(operation, &budget())?;
    let profile = client.stage_profile(
        ingress,
        IndexProfile {
            instances: vec![native_text_spec()],
        },
        &budget(),
    )?;
    let newer = published(&client.submit(
        UpdateRequest {
            operation,
            expected_view: fixture.session.view,
            kind: UpdateKind::Reconfigure { profile },
        },
        &budget(),
    )?)?;
    assert_ne!(newer, fixture.session.view);
    let second = client.open_read_session(ViewSelection::Exact(newer), [19; 32], &budget())?;
    let fresh = client.search_dsl_in_read_session_v1(&second, fixture.query.clone(), &budget())?;
    assert_eq!(fresh.view, newer);
    assert_eq!(fresh.projection, first.projection);
    assert_eq!(fresh.rows, first.rows);
    let mut continued = fixture.query.clone();
    continued.after = Some(
        first
            .after
            .ok_or("missing original Structural continuation")?,
    );
    let foreign = client.request(
        NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchDslV1 {
            session: second.session,
            query: continued.clone(),
        }),
        &budget(),
    );
    assert!(matches!(
        foreign,
        Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::InvalidInput
                && error.message.contains("cursor binding differs")
    ));
    let tail = client.search_dsl_in_read_session_v1(&fixture.session, continued, &budget())?;
    assert_eq!(tail.view, fixture.session.view);
    assert_eq!(tail.window.candidate_count(), CandidateCountV1::Exact(1));
    assert_eq!(
        tail.rows.candidate_ids().collect::<Vec<_>>(),
        ["structural-budget-129"]
    );
    let (released, _) = client.release_read_session(&second, &budget())?;
    assert_eq!(released.state, NativeReadSessionState::Released);
    fixture.release_and_stop()
}

#[test]
fn native_dsl_structural_pure_not_projects_nonzero_source_span_v1() -> TestResult {
    let probe = Arc::new(NativeStructuralDslTestProbe::new(
        NonZeroU64::try_from(70_025_u64)?,
        NativeStructuralDslTestLimit::Unchanged,
    ));
    let fixture = StructuralFixture::start(probe)?;
    let client = NativeUdsClient::new(fixture.socket.as_path());
    let mut query = fixture.query.clone();
    query.text.top_k = 2;
    query.text.query_text = "match { struct_item }".into();
    let positive =
        client.search_dsl_in_read_session_v1(&fixture.session, query.clone(), &budget())?;
    assert_eq!(
        positive.window.candidate_count(),
        CandidateCountV1::Exact(0)
    );
    query.text.query_text = "NOT match { struct_item }".into();
    let negative = client.search_dsl_in_read_session_v1(&fixture.session, query, &budget())?;
    let NativeDslRowsV1::Structural(rows) = negative.rows else {
        return Err("pure NOT must return Structural rows".into());
    };
    assert_eq!(
        negative.window.candidate_count(),
        CandidateCountV1::Exact(u64::from(ROWS))
    );
    let row = rows.get(1).ok_or("missing second Structural chunk")?;
    let source_len = u32::try_from(STRUCTURAL_TREE_CONTENT.len())?;
    assert_eq!(row.candidate.candidate_id, "structural-budget-002");
    assert_eq!(row.match_range.byte_start, source_len + 1);
    assert_eq!(row.match_range.byte_end, source_len * 2 + 1);
    assert_eq!(
        (row.match_range.line_start, row.match_range.line_end),
        (2, 2)
    );
    assert!(row.candidate.bindings.is_empty());
    fixture.release_and_stop()
}

#[test]
fn native_dsl_structural_original_deadline_crosses_during_exact_count_v1() -> TestResult {
    let request_id = NonZeroU64::try_from(70_022_u64)?;
    let probe = Arc::new(NativeStructuralDslTestProbe::new(
        request_id,
        NativeStructuralDslTestLimit::Unchanged,
    ));
    let fixture = StructuralFixture::start(Arc::clone(&probe))?;
    fixture.assert_exact_pages()?;
    let baseline = fixture.drained_retained_bytes()?;

    let (deadline_send, deadline_recv) = mpsc::sync_channel(1);
    let _gate = install_structural_count_gate(request_id, move |budget| {
        deadline_send
            .try_send(budget.deadline())
            .map_err(|error| CoreError::Storage(error.to_string()))?;
        while Instant::now() <= budget.deadline() {
            std::thread::sleep(budget.remaining().max(Duration::from_millis(1)));
        }
        Ok(())
    })?;
    let allowance = Duration::from_secs(2);
    let before_preface = Instant::now();
    let mut peer = fixture.start_request_with_deadline(request_id, Some(allowance))?;
    let after_request = Instant::now();
    let deadline = deadline_recv.recv_timeout(SOCKET_TIMEOUT)?;
    assert!(((before_preface + allowance)..=(after_request + allowance)).contains(&deadline));
    let response: NativeIndexResponseEnvelope = decode_response(&mut peer)?;
    assert_eq!(response.request_id, request_id.get());
    let NativeIndexResponse::Error(error) = response.payload else {
        return Err("Structural deadline returned DATA".into());
    };
    assert_eq!(error.code, NativeIndexErrorCode::ResourceLimited);
    let Some(CoreError::Typed {
        code: REQUEST_DEADLINE_EXCEEDED_CODE,
        message,
    }) = probe.first_error()
    else {
        return Err(format!(
            "expected Structural count deadline: {:?}",
            probe.first_error()
        )
        .into());
    };
    assert!(message.contains("structural:page-candidate"), "{message}");
    assert!(probe.encode_scratch_live().is_none());
    peer.shutdown(Shutdown::Write)?;
    assert_eq!(peer.read(&mut [0])?, 0, "unexpected page after deadline");
    drop(peer);
    assert_eq!(fixture.drained_retained_bytes()?, baseline);
    fixture.assert_exact_pages()?;
    fixture.release_and_stop()
}

#[test]
fn native_dsl_structural_scratch_survives_data_encode_and_drains_v1() -> TestResult {
    let request_id = NonZeroU64::try_from(70_021_u64)?;
    let probe = Arc::new(NativeStructuralDslTestProbe::new(
        request_id,
        NativeStructuralDslTestLimit::Unchanged,
    ));
    let fixture = StructuralFixture::start_with_service(
        Arc::clone(&probe),
        read_session_service_for_structural_overlap,
    )?;
    fixture.assert_exact_pages()?;
    let baseline = fixture.drained_retained_bytes()?;
    let (entered_send, entered_recv) = mpsc::sync_channel(1);
    let (release_send, release_recv) = mpsc::sync_channel(1);
    let first_count = Mutex::new(Some(release_recv));
    let gate = install_structural_count_gate(request_id, move |_budget| {
        let waiter = first_count
            .lock()
            .map_err(|error| CoreError::Storage(error.to_string()))?
            .take();
        if let Some(waiter) = waiter {
            entered_send
                .try_send(())
                .map_err(|error| CoreError::Storage(error.to_string()))?;
            waiter.recv_timeout(OVERLAP_GATE_TIMEOUT).map_err(|error| {
                CoreError::Storage(format!("Structural overlap count gate: {error}"))
            })?;
        }
        Ok(())
    })?;
    let mut peer = fixture.start_request(request_id)?;
    entered_recv.recv_timeout(SOCKET_TIMEOUT)?;
    assert_eq!(fixture.running.resources.observe()?.interactive.active, 1);
    // A different public request can evaluate and encode while the first
    // still owns scratch and has counted only its first candidate.
    let second_id = NonZeroU64::try_from(70_026_u64)?;
    let mut second_peer = fixture.start_request(second_id)?;
    let second: NativeIndexResponseEnvelope = decode_response(&mut second_peer)?;
    assert_eq!(second.request_id, second_id.get());
    let NativeIndexResponse::DslPageV1(second) = second.payload else {
        return Err("expected the overlapping Structural request to finish first".into());
    };
    assert_eq!(
        second.window.candidate_count(),
        CandidateCountV1::Exact(u64::from(ROWS))
    );
    assert_eq!(
        fixture.running.resources.observe()?.interactive.active,
        1,
        "the first request must remain at count until the second has finished: {:?}",
        probe.first_error(),
    );
    drop(second_peer);
    release_send.send(())?;
    let response: NativeIndexResponseEnvelope = decode_response(&mut peer)?;
    assert_eq!(response.request_id, request_id.get());
    let NativeIndexResponse::DslPageV1(page) = response.payload else {
        return Err("expected encoded Structural DATA".into());
    };
    assert_eq!(
        page.window.candidate_count(),
        CandidateCountV1::Exact(u64::from(ROWS))
    );
    assert_eq!(probe.encode_scratch_live(), Some(true));
    assert!(probe.first_error().is_none());
    drop(peer);
    drop(gate);
    assert_eq!(fixture.drained_retained_bytes()?, baseline);
    fixture.release_and_stop()
}

struct StructuralFixture {
    running: NativeServiceGuard,
    transport: Arc<IpcServerCounters>,
    socket: PathBuf,
    session: NativeReadSessionStatus,
    query: NativeDslQueryV1,
    _root: tempfile::TempDir,
}

impl StructuralFixture {
    fn start(probe: Arc<NativeStructuralDslTestProbe>) -> TestResult<Self> {
        Self::start_with_service(probe, |root, socket| {
            read_session_service_with_retention(root, socket, Duration::from_secs(120), None)
        })
    }

    fn start_scope_cache(probe: Arc<NativeStructuralDslTestProbe>) -> TestResult<Self> {
        Self::start_with_roster(
            probe,
            |root, socket| {
                read_session_service_with_retention(root, socket, Duration::from_secs(120), None)
            },
            |client| publish_roster(client, true),
        )
    }

    fn start_with_service(
        probe: Arc<NativeStructuralDslTestProbe>,
        bind: impl FnOnce(
            &std::path::Path,
            &std::path::Path,
        )
            -> TestResult<quanta_index_searchd_runtime::native::NativeIndexService>,
    ) -> TestResult<Self> {
        Self::start_with_roster(probe, bind, |client| publish_roster(client, false))
    }

    fn start_with_roster(
        probe: Arc<NativeStructuralDslTestProbe>,
        bind: impl FnOnce(
            &std::path::Path,
            &std::path::Path,
        )
            -> TestResult<quanta_index_searchd_runtime::native::NativeIndexService>,
        publish: impl FnOnce(&NativeUdsClient<&std::path::Path>) -> TestResult<ViewRef>,
    ) -> TestResult<Self> {
        let root = private_root()?;
        let socket = root.path().join("native.sock");
        let service = bind(root.path(), &socket)?;
        service.configure_structural_dsl_test_probe(probe)?;
        let transport = service.transport_observation();
        let running = NativeServiceGuard::start(service);
        let client = NativeUdsClient::new(socket.as_path());
        let view = publish(&client)?;
        let session = client.open_read_session(ViewSelection::Exact(view), [18; 32], &budget())?;
        let mut query = query(
            &NativeDslScopeV1::for_pin(&pin()?),
            NativeDslKindV1::Structural,
            TextQuerySyntax::Native,
            QUERY_TEXT,
        );
        query.text.top_k = PAGE_ROWS;
        Ok(Self {
            running,
            transport,
            socket,
            session,
            query,
            _root: root,
        })
    }

    fn start_request(&self, request_id: NonZeroU64) -> TestResult<UnixStream> {
        self.start_request_with_deadline(request_id, None)
    }

    fn start_request_with_deadline(
        &self,
        request_id: NonZeroU64,
        remaining: Option<Duration>,
    ) -> TestResult<UnixStream> {
        self.start_query(request_id, self.query.clone(), remaining)
    }

    fn start_query(
        &self,
        request_id: NonZeroU64,
        query: NativeDslQueryV1,
        remaining: Option<Duration>,
    ) -> TestResult<UnixStream> {
        let mut peer = UnixStream::connect(&self.socket)?;
        peer.set_read_timeout(Some(SOCKET_TIMEOUT))?;
        peer.set_write_timeout(Some(SOCKET_TIMEOUT))?;
        if let Some(remaining) = remaining {
            // Use the raw public deadline handshake so the fixture can read
            // the daemon's typed terminal result after the execution deadline.
            peer.write_all(b"QDL1")?;
            let mut ack = [0; 4];
            peer.read_exact(&mut ack)?;
            assert_eq!(&ack, b"QDA1");
            peer.write_all(&u64::try_from(remaining.as_nanos())?.to_be_bytes())?;
        }
        let request = NativeIndexRequestEnvelope {
            request_id: request_id.get(),
            payload: NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchDslV1 {
                session: self.session.session,
                query,
            }),
        };
        peer.write_all(&encode_request(&request)?)?;
        Ok(peer)
    }

    fn assert_exact_pages(&self) -> TestResult {
        let client = NativeUdsClient::new(self.socket.as_path());
        let first =
            client.search_dsl_in_read_session_v1(&self.session, self.query.clone(), &budget())?;
        assert_eq!(first.view, self.session.view);
        assert_eq!(
            first.window.candidate_count(),
            CandidateCountV1::Exact(u64::from(ROWS))
        );
        assert_eq!(first.window.returned(), PAGE_ROWS);
        let expected: Vec<_> = (1..=PAGE_ROWS)
            .map(|row| format!("structural-budget-{row:03}"))
            .collect();
        assert_eq!(
            first.rows.candidate_ids().collect::<Vec<_>>(),
            expected.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        let cursor = first
            .after
            .ok_or("missing continuation after 128 Structural matches")?;
        assert_eq!(cursor.candidate_id, "structural-budget-128");
        let mut tail_query = self.query.clone();
        tail_query.after = Some(cursor);
        let tail = client.search_dsl_in_read_session_v1(&self.session, tail_query, &budget())?;
        assert_eq!(tail.view, first.view);
        assert_eq!(tail.window.candidate_count(), CandidateCountV1::Exact(1));
        assert_eq!(
            tail.rows.candidate_ids().collect::<Vec<_>>(),
            ["structural-budget-129"]
        );
        assert!(tail.after.is_none());
        Ok(())
    }

    fn drained_retained_bytes(&self) -> TestResult<u64> {
        let state = resource_snapshot_after_response_drain(&self.running, &self.transport)?;
        assert_eq!(state.live_memory_bytes, state.retained_memory_bytes);
        Ok(state.retained_memory_bytes)
    }

    fn release_and_stop(self) -> TestResult {
        let client = NativeUdsClient::new(self.socket.as_path());
        let (released, has_pins) = client.release_read_session(&self.session, &budget())?;
        assert_eq!(released.state, NativeReadSessionState::Released);
        assert!(!has_pins);
        assert_eq!(
            client.release_read_session(&self.session, &budget())?,
            (released, false),
        );
        self.running.stop()
    }
}

fn publish_roster(
    client: &NativeUdsClient<&std::path::Path>,
    with_scope_sibling: bool,
) -> TestResult<ViewRef> {
    let configured = create_text_workspace(client)?;
    let mut text = String::new();
    let mut chunks = Vec::new();
    let mut trees = Vec::new();
    let language = LanguageCode::new("rust")?;
    let tree = structural_function_tree_record(
        STRUCTURAL_TREE_PATH,
        STRUCTURAL_TREE_CONTENT,
        STRUCTURAL_TREE_IDENTIFIER,
    )?;
    for row in 1..=ROWS {
        let start_byte = u32::try_from(text.len())?;
        text.push_str(STRUCTURAL_TREE_CONTENT);
        let end_byte = u32::try_from(text.len())?;
        text.push('\n');
        let chunk_id = ChunkId::new(format!("structural-budget-{row:03}"));
        trees.push(StructuralTreeRecord {
            chunk_id: chunk_id.clone(),
            record: tree.clone(),
        });
        chunks.push(ChunkRecord {
            chunk_id,
            repo_relative_path: RepoRelativePath::new(STRUCTURAL_TREE_PATH),
            language: language.clone(),
            start_byte,
            end_byte,
            start_line: row,
            end_line: row,
            text: STRUCTURAL_TREE_CONTENT.into(),
            structural: None,
            parent_chunk_id: None,
            source_repo_id: None,
        });
    }
    let (mut source, _) =
        publish_text_owner(client, configured, 2, 1, STRUCTURAL_TREE_PATH, &text)?;
    let mut files = vec![NativeDslFileChangeV1 {
        source_owner: owner(1),
        next: Some(NativeDslFileV1 { chunks, trees }),
    }];
    if with_scope_sibling {
        let other = "pass";
        (source, _) = publish_text_owner(client, source, 3, 2, OTHER_SCOPE_PATH, other)?;
        files.push(NativeDslFileChangeV1 {
            source_owner: owner(2),
            next: Some(NativeDslFileV1 {
                chunks: vec![ChunkRecord {
                    chunk_id: ChunkId::new("structural-budget-other"),
                    repo_relative_path: RepoRelativePath::new(OTHER_SCOPE_PATH),
                    language: LanguageCode::new("python")?,
                    start_byte: 0,
                    end_byte: u32::try_from(other.len())?,
                    start_line: 1,
                    end_line: 1,
                    text: other.into(),
                    structural: None,
                    parent_chunk_id: None,
                    source_repo_id: None,
                }],
                trees: Vec::new(),
            }),
        });
    }
    let generation = pin()?;
    let scope = NativeDslScopeV1::for_pin(&generation);
    let corpus = publish(
        client,
        source,
        &scope,
        NativeDslKindV1::Structural,
        0,
        NativeDslChangesV1::Corpus {
            header: NativeDslCorpusV1 {
                pin: generation.clone(),
                source_producer: operation(1).producer,
                structural_ready: true,
            },
            files,
        },
    )?;
    if !with_scope_sibling {
        return Ok(corpus);
    }
    let corpus_certificate = client
        .read_projection_binding(
            ViewSelection::Exact(corpus),
            scope.projection(NativeDslKindV1::Structural),
            &budget(),
        )?
        .binding
        .ok_or("missing published Structural scope corpus")?
        .certificate;
    let mut catalog = RuntimeCatalogIngestBatch {
        repo_id: generation.repo_id,
        revision_id: generation.revision_id,
        generation: generation.manifest_generation,
        overlay_epoch_ms: 20,
        batch_digest: String::new(),
        producer_head_applied_at_ms: 20,
        generation_materialized_at_ms: 20,
        changed_entries: Vec::new(),
        facet_entries: Vec::new(),
        snapshot_entries: Vec::new(),
        affected_entries: Vec::new(),
        invalidated_by_entries: Vec::new(),
    };
    quanta_index_ipc::stamp_batch_digest_v1(&mut catalog)?;
    publish(
        client,
        corpus,
        &scope,
        NativeDslKindV1::RuntimeMetadata,
        0,
        NativeDslChangesV1::RuntimeMetadata(NativeDslRuntimeCatalogV1 {
            corpus_certificate,
            dirty: Vec::new(),
            catalog,
        }),
    )
}
