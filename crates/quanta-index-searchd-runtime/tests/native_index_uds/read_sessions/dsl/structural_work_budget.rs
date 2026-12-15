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
        CatalogView, Digest, IndexProfile, IngressRef, NativeProtectedSourceHeadV1,
        NativeProtectedSourceRoutesV1, ObjectRef, OperationKey, UpdateKind, UpdateRequest, ViewRef,
        ViewSelection, native_protected_view_marker_bytes_v1,
    },
    lex::LanguageCode,
    native_protocol::{
        NATIVE_DSL_PRODUCER_V1, NativeDslCorpusV1, NativeDslFileV1, NativeDslKindV1,
        NativeDslQueryV1, NativeDslRowsV1, NativeDslRuntimeCatalogV1, NativeDslScopeV1,
        NativeImmutableObjectChildrenV1, NativeImmutableObjectPayloadV1, NativeIndexErrorCode,
        NativeIndexRequest, NativeIndexRequestEnvelope, NativeIndexResponse,
        NativeIndexResponseEnvelope, NativeProtectedStructuralReadScopeV1,
        NativeProtectedTextReadScopeV1, NativeReadSessionReply, NativeReadSessionRequest,
        NativeReadSessionState, NativeReadSessionStatus,
    },
    source_observation_manifest_v1::{
        SourceObservationBindingV1, SourceObservationExpectedV1, SourceObservationIncludedV1,
        SourceObservationManifestV1, VerifiedSourceObservationManifestV1,
    },
};
use quanta_index_core::{
    CoreError, REQUEST_CANCELLED_CODE, REQUEST_DEADLINE_EXCEEDED_CODE,
    STRUCTURAL_RESOURCE_LIMIT_CODE,
    index::{IndexError, MemoryLease, MemoryLifetime, WorkBudget, ports::OperationJournalPort},
};
use quanta_index_ipc::{
    IpcServerCounters, MemoryScope, RequestEventStageV1, decode_response, encode_request,
};
use quanta_index_sdk::native_uds::{
    NativeDslChangesV1, NativeDslFileChangeV1, NativeUdsClient, NativeUdsError,
};
use quanta_index_search_plane::test_runtime_barriers::install_structural_count_gate;
use quanta_index_searchd_harness::{
    STRUCTURAL_TREE_CONTENT, STRUCTURAL_TREE_IDENTIFIER, STRUCTURAL_TREE_PATH,
    structural_function_tree_record,
};
use quanta_index_searchd_runtime::native::{
    NativeProtectedTextAuthorityV1, NativeStructuralDslTestLimit, NativeStructuralDslTestProbe,
};
use sha2::Digest as _;

use super::{
    CountedNativeTestMemory, NativeServiceGuard, SqliteCatalog, TestResult, budget,
    create_text_workspace, native_text_spec, operation, owner, pin, private_root, publish,
    publish_text_owner, published, query, read_session_service_for_structural_overlap,
    read_session_service_with_retention, resource_snapshot_after_response_drain, work_limits,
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
    let authority = Arc::new(StructuralObservationFixture(Mutex::new(StructuralRoster::Complete)));
    let fixture = StructuralFixture::start_with_service(probe, |root, socket| {
        let service =
            read_session_service_with_retention(root, socket, Duration::from_secs(120), None)?;
        service.configure_protected_text_authority(authority.clone())?;
        Ok(service)
    })?;
    let client = NativeUdsClient::new(fixture.socket.as_path());
    let first =
        client.search_dsl_in_read_session_v1(&fixture.session, fixture.query.clone(), &budget())?;
    let (publication, newer) =
        advance_structural_view(&client, &fixture.query.scope, fixture.session.view, 1)?;
    let ordinary_cursor =
        serde_json::to_value(first.after.as_ref().ok_or("missing ordinary cursor")?)?;
    assert!(ordinary_cursor.get("observation").is_none());
    assert_ne!(newer, fixture.session.view);
    let sdk = quanta_index_sdk::QuantaIndex::connect_query_only(
        quanta_index_sdk::ConnectOptions::from_native_socket(
            fixture.socket.as_path(),
            ViewSelection::Latest {
                workspace: newer.workspace,
                epoch: newer.epoch,
            },
        ),
    )?;
    let reader = sdk.reader().native()?;
    let memory = MemoryScope::new(Arc::new(CountedNativeTestMemory(Arc::new(
        std::sync::atomic::AtomicU64::new(0),
    ))));
    let open_key = [19; 32];
    let acknowledged =
        reader.open_exact_admitted_in_scope_v1(newer, open_key, &budget(), &memory)?;
    let NativeIndexResponse::ReadSession(NativeReadSessionReply::Status(second)) =
        acknowledged.response()
    else {
        return Err("missing Exact Open status from Latest reader".into());
    };
    let second = *second;
    drop(acknowledged);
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
    // Reconcile by the exact Open identity, without relying on the ACK handle.
    let release =
        reader.release_exact_open_admitted_in_scope_v1(newer, open_key, &budget(), &memory)?;
    let NativeIndexResponse::ReadSession(NativeReadSessionReply::Released { status, .. }) =
        release.response()
    else {
        return Err("Exact Open cleanup through Latest reader was not acknowledged".into());
    };
    assert_eq!(status.session, second.session);
    assert_eq!(status.view, newer);
    assert_eq!(status.state, NativeReadSessionState::Released);
    drop(release);
    assert_protected_structural_cursor(&fixture, &client, publication, newer, &authority)?;
    fixture.release_and_stop()
}

fn advance_structural_view(
    client: &NativeUdsClient<&std::path::Path>,
    scope: &NativeDslScopeV1,
    expected_view: ViewRef,
    sequence: u64,
) -> TestResult<(OperationKey, ViewRef)> {
    let operation = OperationKey {
        producer: NATIVE_DSL_PRODUCER_V1,
        stream: scope.stream(NativeDslKindV1::RuntimeMetadata),
        ..operation(sequence)
    };
    let ingress = client.begin_input(operation, &budget())?;
    let profile = client.stage_profile(
        ingress,
        IndexProfile {
            instances: vec![native_text_spec()],
        },
        &budget(),
    )?;
    let view = published(&client.submit(
        UpdateRequest {
            operation,
            expected_view,
            kind: UpdateKind::Reconfigure { profile },
        },
        &budget(),
    )?)?;
    Ok((operation, view))
}

fn stage_protected_fixture_object(
    client: &NativeUdsClient<&std::path::Path>,
    ingress: IngressRef,
    bytes: Vec<u8>,
    children: Vec<ObjectRef>,
) -> TestResult<ObjectRef> {
    let NativeIndexResponse::Staged(reference) = client.request(
        NativeIndexRequest::StageImmutableObject {
            ingress,
            bytes: NativeImmutableObjectPayloadV1::new(bytes)?,
            children: NativeImmutableObjectChildrenV1::new(children)?,
        },
        &budget(),
    )?
    else {
        return Err("protected Structural fixture object was not staged".into());
    };
    Ok(reference)
}

fn seal_structural_fixture_head(
    root: &std::path::Path,
    client: &NativeUdsClient<&std::path::Path>,
    scope: &NativeDslScopeV1,
    publication: OperationKey,
    seal_sequence: u64,
) -> TestResult<CatalogView> {
    let catalog = SqliteCatalog::open(root, Duration::from_secs(2))?;
    let mut work = WorkBudget::with_request(work_limits(), budget());
    let head = catalog.published_view_metadata(publication, &mut work)?;
    let source = operation(2);
    let routes = NativeProtectedSourceRoutesV1 {
        wire_version: NativeProtectedSourceRoutesV1::WIRE_VERSION,
        native_origin: None,
        heads: vec![NativeProtectedSourceHeadV1 {
            repo_id: scope.repository.clone(),
            revision_id: scope.revision.clone(),
            source_operation: catalog.operation(source)?,
            source_publication: catalog.published_view_metadata(source, &mut work)?,
            operation: catalog.operation(publication)?,
            publication: head.clone(),
        }],
        repomap_heads: Vec::new(),
    };
    drop(catalog);
    let ingress = client.begin_input(operation(seal_sequence), &budget())?;
    let _ = stage_protected_fixture_object(
        client,
        ingress,
        native_protected_view_marker_bytes_v1(head.identity)?,
        Vec::new(),
    )?;
    let routes = stage_protected_fixture_object(
        client,
        ingress,
        serde_json::to_vec(&routes)?,
        routes.children()?,
    )?;
    assert!(matches!(
        client.request(
            NativeIndexRequest::SealCandidateWithSourceRoutes {
                primary: publication,
                ingress,
                routes
            },
            &budget(),
        )?,
        NativeIndexResponse::RootScopedView(selected) if selected.view == head
    ));
    Ok(head)
}

fn assert_protected_structural_cursor(
    fixture: &StructuralFixture,
    client: &NativeUdsClient<&std::path::Path>,
    publication: OperationKey,
    source_anchor: ViewRef,
    authority: &StructuralObservationFixture,
) -> TestResult {
    let repo_scope = &fixture.query.scope;
    let root = fixture.root.path();
    let head = seal_structural_fixture_head(root, client, repo_scope, publication, 50)?;
    assert_eq!(head.identity, source_anchor);
    let memory = MemoryScope::new(Arc::new(CountedNativeTestMemory(Arc::new(
        std::sync::atomic::AtomicU64::new(0),
    ))));
    let initial = NativeProtectedStructuralReadScopeV1 {
        scope: repo_scope.clone(),
        source_view: source_anchor,
        continuation: None,
    };
    let open = |scope, key| -> TestResult<NativeReadSessionStatus> {
        let reply = client.open_protected_structural_read_session_admitted_v1(
            scope,
            [key; 32],
            &budget(),
            &memory,
        )?;
        let NativeIndexResponse::ReadSession(NativeReadSessionReply::Status(status)) =
            reply.response()
        else {
            return Err(
                format!("protected Structural Open refused: {:?}", reply.response()).into(),
            );
        };
        Ok(*status)
    };
    let first_session = open(initial.clone(), 31)?;
    let page =
        client.search_dsl_in_read_session_v1(&first_session, fixture.query.clone(), &budget())?;
    assert_eq!(page.view, source_anchor);
    assert_eq!(page.window.returned(), PAGE_ROWS);
    let cursor = page.after.ok_or("missing protected Structural cursor")?;
    assert!(cursor.observation.is_some());
    let (new_publication, newer) = advance_structural_view(client, repo_scope, source_anchor, 2)?;
    let new_head = seal_structural_fixture_head(root, client, repo_scope, new_publication, 51)?;
    assert_ne!(newer, source_anchor);
    assert_eq!(new_head.identity, newer);
    assert_eq!(new_head.source, head.source);
    assert_eq!(new_head.profile, head.profile);

    let latest_session = open(initial.clone(), 32)?;
    assert_eq!(latest_session.view, newer);
    let mut continued = fixture.query.clone();
    continued.after = Some(cursor.clone());
    let foreign = client.request(
        NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchDslV1 {
            session: latest_session.session,
            query: continued.clone(),
        }),
        &budget(),
    );
    assert!(matches!(
        foreign,
        Err(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::InvalidInput
            && error.message.contains("cursor binding differs")
    ));
    let foreign_projection = client.open_protected_structural_read_session_admitted_v1(
        NativeProtectedStructuralReadScopeV1 {
            continuation: Some((cursor.view, ObjectRef(Digest([0xf5; 32])))),
            ..initial.clone()
        },
        [33; 32],
        &budget(),
        &memory,
    )?;
    assert!(matches!(
        foreign_projection.response(),
        NativeIndexResponse::Error(error) if error.code == NativeIndexErrorCode::SnapshotUnavailable
    ));
    drop(foreign_projection);
    let resumed = open(
        NativeProtectedStructuralReadScopeV1 {
            continuation: Some((cursor.view, cursor.projection)),
            ..initial.clone()
        },
        34,
    )?;
    assert_eq!(resumed.view, source_anchor);
    assert_ne!(resumed.session, first_session.session);
    let tail = client.search_dsl_in_read_session_v1(&resumed, continued, &budget())?;
    assert_eq!(tail.view, source_anchor);
    assert_eq!(tail.projection, cursor.projection);
    assert_eq!(
        tail.rows.candidate_ids().collect::<Vec<_>>(),
        ["structural-budget-129"]
    );
    assert!(tail.after.is_none());

    let renewed = client.renew_read_session(&latest_session, &budget())?;
    *authority.0.lock().unwrap() = StructuralRoster::Revoked;
    assert_eq!(
        client.renew_read_session(&latest_session, &budget())?,
        renewed
    );
    assert!(matches!(
        client.renew_read_session(&renewed, &budget()),
        Err(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::SnapshotUnavailable
    ));

    // The same projection and query warmed a corpus under the complete roster.
    // A second approval for that SourceCut must get its own cache entry.
    *authority.0.lock().unwrap() = StructuralRoster::Empty;
    assert!(matches!(
        client.renew_read_session(&renewed, &budget()),
        Err(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::SnapshotUnavailable
    ));
    assert_eq!(client.read_session_status(&renewed, &budget())?, renewed);
    let empty_session = open(
        NativeProtectedStructuralReadScopeV1 {
            continuation: Some((cursor.view, cursor.projection)),
            ..initial.clone()
        },
        35,
    )?;
    assert_eq!(empty_session.view, cursor.view);
    let mut stale = fixture.query.clone();
    stale.after = Some(cursor.clone());
    assert!(matches!(
        client.search_dsl_in_read_session_v1(&empty_session, stale, &budget()),
        Err(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::InvalidInput
            && error.message.contains("cursor binding differs")
    ));
    let empty =
        client.search_dsl_in_read_session_v1(&empty_session, fixture.query.clone(), &budget())?;
    assert_eq!(empty.projection, cursor.projection);
    assert_eq!(empty.window.candidate_count(), CandidateCountV1::Exact(0));
    assert!(empty.rows.candidate_ids().next().is_none());

    *authority.0.lock().unwrap() = StructuralRoster::ForeignBody;
    let foreign_session = open(initial, 36)?;
    assert!(matches!(
        client.search_dsl_in_read_session_v1(&foreign_session, fixture.query.clone(), &budget()),
        Err(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::DigestConflict
    ));
    for session in [
        first_session,
        resumed,
        renewed,
        empty_session,
        foreign_session,
    ] {
        assert_eq!(
            client.release_read_session(&session, &budget())?.0.state,
            NativeReadSessionState::Released
        );
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum StructuralRoster {
    Complete,
    Revoked,
    Empty,
    ForeignBody,
}

struct StructuralObservationFixture(Mutex<StructuralRoster>);

impl NativeProtectedTextAuthorityV1 for StructuralObservationFixture {
    fn authorize(
        &self,
        _uid: u32,
        _scope: &NativeProtectedTextReadScopeV1,
        _selected: &CatalogView,
        _budget: &mut WorkBudget,
    ) -> Result<(VerifiedSourceObservationManifestV1, MemoryLease), IndexError> {
        Err(IndexError::SnapshotUnavailable)
    }

    fn authorize_structural(
        &self,
        uid: u32,
        scope: &NativeProtectedStructuralReadScopeV1,
        selected: &CatalogView,
        budget: &mut WorkBudget,
    ) -> Result<(VerifiedSourceObservationManifestV1, MemoryLease), IndexError> {
        if uid != rustix::process::geteuid().as_raw() {
            return Err(IndexError::SnapshotUnavailable);
        }
        let source_cut = selected
            .source
            .input_context_digest()
            .map_err(|_| IndexError::DigestConflict)?
            .0;
        let repository = scope.scope.repository.as_str();
        let revision = scope.scope.revision.as_str();
        let rows = usize::try_from(ROWS).map_err(|_| IndexError::ResourceLimited)?;
        let contents = format!("{STRUCTURAL_TREE_CONTENT}\n").repeat(rows);
        let policy = [31; 32];
        let included = match *self.0.lock().map_err(|_| IndexError::FenceLost)? {
            StructuralRoster::Revoked => return Err(IndexError::SnapshotUnavailable),
            StructuralRoster::Empty => Vec::new(),
            mode => vec![SourceObservationIncludedV1 {
                path: STRUCTURAL_TREE_PATH.to_owned(),
                language: "rust".to_owned(),
                byte_len: u64::try_from(contents.len()).map_err(|_| IndexError::ResourceLimited)?,
                sha256: match mode {
                    StructuralRoster::ForeignBody => [0xff; 32],
                    _ => sha2::Sha256::digest(contents).into(),
                },
            }],
        };
        let observation = SourceObservationManifestV1::seal_v1(
            SourceObservationBindingV1 {
                repository: repository.to_owned(),
                revision: revision.to_owned(),
                source_cut,
                git_head: None,
                git_index: None,
                policy,
                applied_ignore: [32; 32],
            },
            included,
            Vec::new(),
        )
        .map_err(|_| IndexError::DigestConflict)?;
        let wire = observation
            .encode_v1()
            .map_err(|_| IndexError::DigestConflict)?;
        let verified = SourceObservationManifestV1::reopen_v1(
            &wire,
            SourceObservationExpectedV1 {
                digest: observation.digest_v1(),
                repository,
                revision,
                source_cut,
                policy,
            },
        )
        .map_err(|_| IndexError::DigestConflict)?;
        let backing = verified
            .retained_backing_bytes_v1()
            .ok_or(IndexError::ResourceLimited)?;
        let backing = u64::try_from(backing).map_err(|_| IndexError::ResourceLimited)?;
        let memory = budget
            .reserve_memory(backing, MemoryLifetime::Temporary)?
            .ok_or(IndexError::ResourceLimited)?;
        Ok((verified, memory))
    }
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
    root: tempfile::TempDir,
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
            root,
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
