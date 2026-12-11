//! Structural query route entry: lowering, pinning the read, seeding,
//! evaluation, page selection, projection.
//!
//! A page is cut from one epoch-named structural snapshot (QI-BB-020 W2),
//! the structural domain of the request's read view (`read_view.rs`): a
//! fresh walk pins the current epoch, a continuation the epoch its cursor
//! names, and every leaf of the query — the pinned universe, each
//! parse-tree match the producer executes, each symbol projection — reads
//! that one snapshot. A tree with lexical leaves declares the lexical
//! track too, so the view holds the one lexical handle every leaf runs
//! on. A cursor whose epoch is no longer retained is refused typed; it is
//! never served from a newer snapshot.
//!
//! Evaluation materializes the whole match set on purpose: a boolean tree
//! of `match { ... }` leaves is decided by set algebra over every leaf's
//! matches, so no leaf can be cut at the page. The page is then selected
//! after the cursor with the bounded keyset collector (QI-BB-025 W4), so
//! the window's count is exact and only the page's rows are projected.

use std::sync::Arc;

use quanta_index_contract::{
    AuxEpochV1, CursorAuxEpochKindV2, CursorAuxEpochV2, CursorRouteV2, LqQuery,
    QueryResultWindowV1, SearchPlaneStructuralQueryResponse, StructuralCursorV1,
    StructuralQueryRequest,
};
use quanta_index_core::{
    CoreError, QueryRouteV1, RequestBudgetV1, StructuralMatchCandidate, StructuralService,
    domains::structural::{StructuralExecutableFilter, StructuralProducerPort},
    validate_query_top_k,
};

use crate::lowering::admit_structural_where_regex_cardinality;
use crate::query_dispatcher::continuation::{CursorRequestContextV2, require_token_pin};
use crate::query_dispatcher::dispatcher::SearchPlaneDispatcher;
use crate::query_dispatcher::errors::structural_invalid_request;
use crate::query_dispatcher::keyset_page::{KeysetPageCollector, StreamEnd};
use crate::query_dispatcher::read_view::{AuxEpochPinsV1, QueryReadViewV2, ReadViewRequestV1};
use crate::query_dispatcher::routes::structural::buckets::StructuralCandidateBuckets;
use crate::query_dispatcher::routes::structural::eval::{
    StructuralEvalContext, evaluate_structural_expr, extract_structural_requested_lang,
    structural_expr_has_non_structural_leaf, structural_expr_has_structural_leaf,
    structural_expr_is_pure_negative_root,
};
use crate::query_dispatcher::routes::structural::lexical_leaves::LexicalSubexprEvaluator;
use crate::query_dispatcher::routes::structural::lowering::{
    extract_structural_filters, lower_structural_query_request, lower_structural_text_query,
};
use crate::query_dispatcher::routes::structural::projection::{
    project_native_structural_page, project_structural_contract_page, project_structural_page,
};
use crate::query_dispatcher::routes::structural::read::StructuralRead;
use crate::query_dispatcher::routes::structural::universe::build_pinned_structural_universe;
use crate::query_dispatcher::window::pageable_window_v2;

impl SearchPlaneDispatcher {
    pub(crate) fn structural(
        &self,
        request: &StructuralQueryRequest,
        budget: &RequestBudgetV1,
    ) -> Result<SearchPlaneStructuralQueryResponse, CoreError> {
        budget.require_structural_admission_v1()?;
        budget.checkpoint("structural:entry")?;
        let _accepted_top_k = validate_query_top_k(request.text_query.top_k)?;
        let query_bytes = request.text_query.query_text.len();
        budget.charge_structural_work_v1(
            u64::try_from(query_bytes).unwrap_or(u64::MAX),
            "structural:query-lowering",
        )?;
        budget.reserve_structural_memory_v1(
            query_bytes
                .checked_mul(64)
                .and_then(|bytes| bytes.checked_add(4096)),
            "structural:query-lowering",
        )?;
        let opened = request
            .cursor
            .as_ref()
            .map(|token| self.cursors()?.open::<StructuralCursorV1>(token))
            .transpose()?;
        if let Some(opened) = &opened {
            require_token_pin(
                request.text_query.generation.as_ref(),
                request.text_query.generation_selector.as_ref(),
                &opened.binding().pin,
            )?;
        }
        let pinned_request = StructuralQueryRequest {
            text_query: quanta_index_contract::TextQueryRequest {
                generation: opened
                    .as_ref()
                    .map(|cursor| cursor.binding().pin.clone())
                    .or_else(|| request.text_query.generation.clone()),
                generation_selector: opened
                    .as_ref()
                    .map_or_else(|| request.text_query.generation_selector.clone(), |_| None),
                cursor: None,
                ..request.text_query.clone()
            },
            cursor: None,
        };
        let (pin, lowered) =
            lower_structural_query_request(self.activation_catalog.as_ref(), &pinned_request)?;
        let plan = StructuralQueryPlan::prepare(lowered, true)?;
        let cursor_context = CursorRequestContextV2 {
            route: CursorRouteV2::Structural,
            pin: &pin,
            query: &plan.lowered,
            constraints: &request.text_query.constraints,
            order: "candidate_id_asc_v1",
            cap: request.text_query.top_k,
        };
        if let Some(opened) = &opened {
            self.cursors()?.require_context(
                opened,
                &cursor_context,
                vec![CursorAuxEpochV2 {
                    kind: CursorAuxEpochKindV2::Structural,
                    epoch: opened.boundary.aux_epoch.get(),
                }],
            )?;
        }
        let boundary = opened.as_ref().map(|cursor| &cursor.boundary);
        // The whole query — the pinned universe, every parse-tree leaf the
        // producer executes, every symbol projection — reads one structural
        // snapshot, the view's (QI-BB-020 W2): the cursor's epoch for a
        // continuation, the current one for a fresh walk.
        let view = self.acquire_read_view(
            &ReadViewRequestV1::declare(
                "structural",
                QueryRouteV1::Structural,
                Some(&plan.lowered),
                &pin,
            )
            .with_epochs(AuxEpochPinsV1 {
                history: None,
                runtime: None,
                structural: boundary.map(|cursor| cursor.aux_epoch),
            }),
            budget,
        )?;
        let structural = view.structural()?;
        let read = StructuralRead {
            pin: &pin,
            epoch: structural.epoch,
            state: structural.state.as_ref(),
            constraints: (!request.text_query.constraints.is_unconstrained())
                .then_some(&request.text_query.constraints),
        };
        let page = self.execute_structural_page(
            &view,
            read,
            &plan,
            request.text_query.top_k,
            boundary,
            budget,
        )?;
        let window = pageable_window_v2(page.window, "structural")?;
        let results = project_structural_contract_page(page.results, budget)?;
        let next_cursor = page
            .next_cursor
            .as_ref()
            .map(|cursor| {
                budget.reserve_structural_memory_v1(
                    cursor
                        .candidate_id
                        .len()
                        .checked_mul(4)
                        .and_then(|bytes| bytes.checked_add(4096)),
                    "structural:cursor-token",
                )?;
                self.cursors()?.mint(
                    cursor,
                    &cursor_context,
                    vec![CursorAuxEpochV2 {
                        kind: CursorAuxEpochKindV2::Structural,
                        epoch: structural.epoch.get(),
                    }],
                )
            })
            .transpose()?;
        Ok(SearchPlaneStructuralQueryResponse {
            generation: pin,
            results,
            window,
            read_epoch: structural.epoch,
            examined: page.examined,
            next_cursor,
        })
    }

    /// Evaluate the structural expression against the pinned read and
    /// select the page after `cursor`.
    fn execute_structural_page(
        &self,
        view: &QueryReadViewV2,
        read: StructuralRead<'_>,
        plan: &StructuralQueryPlan,
        top_k: u32,
        cursor: Option<&StructuralCursorV1>,
        budget: &RequestBudgetV1,
    ) -> Result<StructuralPage, CoreError> {
        execute_structural_authority_page(
            Some(view),
            Arc::clone(&self.structural_producer),
            read,
            plan,
            top_k,
            cursor,
            budget,
        )
    }
}

struct StructuralQueryPlan {
    lowered: LqQuery,
    requested_lang: Option<String>,
    filters: Vec<StructuralExecutableFilter>,
    has_lexical: bool,
}

impl StructuralQueryPlan {
    fn prepare(lowered: LqQuery, permits_lexical: bool) -> Result<Self, CoreError> {
        if !structural_expr_has_structural_leaf(&lowered.expr) {
            return Err(structural_invalid_request(
                "query must include at least one structural `match { ... }` leaf",
            ));
        }
        admit_structural_where_regex_cardinality(&lowered.expr)?;
        let has_lexical = structural_expr_has_non_structural_leaf(&lowered.expr);
        if has_lexical && !permits_lexical {
            return Err(structural_invalid_request(
                "retained Native Structural requires a tree expression",
            ));
        }
        let requested_lang = extract_structural_requested_lang(&lowered.expr, has_lexical)?;
        let (requested_lang, filters) =
            extract_structural_filters(&lowered, requested_lang.as_deref())?;
        Ok(Self {
            lowered,
            requested_lang,
            filters,
            has_lexical,
        })
    }
}

pub struct PreparedNativeStructuralQueryV1<'a> {
    plan: StructuralQueryPlan,
    top_k: u32,
    after: Option<StructuralCursorV1>,
    budget: &'a RequestBudgetV1,
}

pub fn prepare_native_structural_v1<'a>(
    query: &quanta_index_contract::native_protocol::NativeDslQueryV1,
    budget: &'a RequestBudgetV1,
) -> Result<PreparedNativeStructuralQueryV1<'a>, CoreError> {
    budget.require_structural_admission_v1()?;
    if let Some(cursor) = &query.after {
        // The Native boundary is copied into the shared page cursor below.
        // The page heap separately funds its own copy of that boundary.
        budget.reserve_structural_memory_v1(
            Some(cursor.candidate_id.len()),
            "structural:native-cursor-boundary",
        )?;
    }
    let query_bytes = query.text.query_text.len();
    budget.charge_structural_work_v1(
        u64::try_from(query_bytes).unwrap_or(u64::MAX),
        "structural:query-lowering",
    )?;
    // The bounded query AST and its per-leaf clones use this scratch quote.
    budget.reserve_structural_memory_v1(
        query_bytes
            .checked_mul(64)
            .and_then(|bytes| bytes.checked_add(4096)),
        "structural:query-lowering",
    )?;
    let plan = StructuralQueryPlan::prepare(lower_structural_text_query(&query.text)?, false)?;
    let after = query.after.as_ref().map(|cursor| StructuralCursorV1 {
        candidate_id: cursor.candidate_id.clone(),
        // The Native view and projection bind the external cursor.
        aux_epoch: AuxEpochV1::GENESIS,
    });
    Ok(PreparedNativeStructuralQueryV1 {
        plan,
        top_k: query.text.top_k,
        after,
        budget,
    })
}

pub fn execute_native_structural_v1(
    producer: Arc<dyn StructuralProducerPort + Send + Sync>,
    state: &crate::readiness::StructuralAuthorityState,
    pin: &quanta_index_contract::GenerationPin,
    prepared: &PreparedNativeStructuralQueryV1<'_>,
) -> Result<
    (
        Vec<quanta_index_contract::native_protocol::NativeDslStructuralHitV1>,
        QueryResultWindowV1,
    ),
    CoreError,
> {
    let budget = prepared.budget;
    budget.require_structural_admission_v1()?;
    let read = StructuralRead {
        pin,
        epoch: AuxEpochV1::GENESIS,
        state,
        constraints: None,
    };
    let page = execute_structural_authority_page(
        None,
        producer,
        read,
        &prepared.plan,
        prepared.top_k,
        prepared.after.as_ref(),
        budget,
    )?;
    let hits = project_native_structural_page(page.results, state, pin, budget)?;
    Ok((hits, page.window))
}

fn execute_structural_authority_page(
    view: Option<&QueryReadViewV2>,
    producer: Arc<dyn StructuralProducerPort + Send + Sync>,
    read: StructuralRead<'_>,
    plan: &StructuralQueryPlan,
    top_k: u32,
    cursor: Option<&StructuralCursorV1>,
    budget: &RequestBudgetV1,
) -> Result<StructuralPage, CoreError> {
    let lowered = &plan.lowered;
    let requested_lang = plan.requested_lang.as_deref();
    let seed = if read.constraints.is_some() || structural_expr_is_pure_negative_root(&lowered.expr)
    {
        Some(build_pinned_structural_universe(
            read.pin,
            read.state,
            requested_lang,
            &plan.filters,
            read.constraints,
            budget,
        )?)
    } else {
        None
    };
    let service = StructuralService::new(producer);
    let mut ctx = StructuralEvalContext::default();
    let lexical_eval = if plan.has_lexical {
        Some(LexicalSubexprEvaluator {
            searcher: view
                .ok_or_else(|| {
                    structural_invalid_request(
                        "retained Native Structural requires a tree expression",
                    )
                })?
                .lexical()?
                .as_ref(),
            read,
            query: lowered,
            budget,
        })
    } else {
        None
    };
    budget.checkpoint("structural:execute")?;
    let candidates = evaluate_structural_expr(
        &mut ctx,
        &service,
        read,
        &lowered.expr,
        requested_lang,
        &plan.filters,
        &lowered.options,
        seed.as_ref(),
        budget,
        lexical_eval.as_ref(),
    )?;
    // Mixed lexical leaves may return candidates outside the producer's seed.
    // Only the pinned scope may affect the count, page, or continuation.
    let selected_scope = read.constraints.and(seed.as_ref());
    select_structural_page(
        candidates,
        read.epoch,
        top_k,
        cursor,
        selected_scope,
        budget,
    )
}

/// One page of structural results in candidate-id order.
#[derive(Debug)]
struct StructuralPage {
    results: Vec<StructuralMatchCandidate>,
    window: QueryResultWindowV1,
    examined: u64,
    next_cursor: Option<StructuralCursorV1>,
}

/// Cut the page of `top_k` matched candidates after `cursor` from the
/// evaluated match set (QI-BB-025 W4).
///
/// Every matched candidate is walked so the window's count is exact; only
/// the page's buckets are projected into rows, so the response is
/// proportional to the page. `epoch` is the snapshot the match set was
/// evaluated against; the page's continuation names it.
fn select_structural_page(
    mut candidates: StructuralCandidateBuckets,
    epoch: AuxEpochV1,
    top_k: u32,
    cursor: Option<&StructuralCursorV1>,
    selected_scope: Option<&StructuralCandidateBuckets>,
    budget: &RequestBudgetV1,
) -> Result<StructuralPage, CoreError> {
    budget.checkpoint("structural:page-start")?;
    let accepted = quanta_index_core::validate_query_top_k(top_k)?;
    let slots = usize::try_from(accepted)
        .unwrap_or(usize::MAX)
        .saturating_add(1);
    budget.reserve_structural_rows_v1::<String>(
        slots,
        Some(cursor.map_or(0, |cursor| cursor.candidate_id.len())),
        "structural:page-heap",
    )?;
    let mut collector =
        KeysetPageCollector::new(top_k, cursor.map(|cursor| cursor.candidate_id.clone()))?;
    for candidate_id in candidates.keys() {
        budget.checkpoint("structural:page-candidate")?;
        if selected_scope.is_some_and(|scope| !scope.contains_key(candidate_id)) {
            continue;
        }
        if !collector.is_full() && cursor.is_none_or(|cursor| candidate_id > &cursor.candidate_id) {
            budget.reserve_structural_memory_v1(
                candidate_id.len().checked_mul(2),
                "structural:page-key",
            )?;
        }
        collector.examined_one();
        collector.offer(candidate_id);
        #[cfg(any(test, feature = "test-runtime-barriers"))]
        crate::test_runtime_barriers::structural_candidate_counted(budget)?;
    }
    budget.checkpoint("structural:page-project")?;
    let page = collector.finish(StreamEnd::Exhausted)?;
    let results = project_structural_page(&mut candidates, &page.keys, budget)?;
    budget.checkpoint("structural:page-complete")?;
    let next_cursor = page.next_key.map(|candidate_id| StructuralCursorV1 {
        candidate_id,
        aux_epoch: epoch,
    });
    Ok(StructuralPage {
        results,
        window: page.window,
        examined: page.examined,
        next_cursor,
    })
}

#[cfg(test)]
mod budget_tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use quanta_index_contract::{AuxEpochV1, CandidateCountV1, SearchPlaneErrorCodeV2};
    use quanta_index_core::index::{
        IndexError, MemoryLease, MemoryLeaseOwner, MemoryLifetime, MemoryScope, MemoryScopePort,
    };
    use quanta_index_core::request_budget::StructuralRequestAdmissionV1;
    use quanta_index_core::{
        BudgetInterruptionV1, CoreError, RequestBudgetV1, RequestExecutionObserverV1,
        StructuralMatchCandidate,
    };

    use super::{StructuralCandidateBuckets, select_structural_page};

    fn candidates() -> StructuralCandidateBuckets {
        ["a", "b", "c"]
            .into_iter()
            .map(|id| {
                (
                    id.to_owned(),
                    vec![StructuralMatchCandidate {
                        candidate_id: id.to_owned(),
                        pattern_start_byte: 0,
                        pattern_end_byte: 1,
                        bindings: Vec::new(),
                    }],
                )
            })
            .collect()
    }

    #[derive(Debug)]
    struct CancelOnFourthCheckpoint(AtomicUsize);

    impl RequestExecutionObserverV1 for CancelOnFourthCheckpoint {
        fn interruption(&self) -> Option<BudgetInterruptionV1> {
            (self.0.fetch_add(1, Ordering::SeqCst) >= 3).then_some(BudgetInterruptionV1::Cancelled)
        }
    }

    #[derive(Debug)]
    struct TestMemory;

    impl MemoryLeaseOwner for TestMemory {
        fn release(&self, _bytes: u64) {}
    }

    impl MemoryScopePort for TestMemory {
        fn reserve(
            &self,
            bytes: u64,
            _lifetime: MemoryLifetime,
        ) -> Result<MemoryLease, IndexError> {
            Ok(MemoryLease::new(bytes, Arc::new(Self)))
        }
    }

    #[test]
    fn page_counts_exact_candidates_after_each_cursor() {
        let budget = RequestBudgetV1::unbounded();
        let admission =
            StructuralRequestAdmissionV1::direct(&budget, 4096, 1 << 20).expect("page admission");
        let page = select_structural_page(
            candidates(),
            AuxEpochV1::new(1),
            1,
            None,
            None,
            admission.request(),
        )
        .expect("first page");
        assert_eq!(page.window.candidate_count(), CandidateCountV1::Exact(3));
        assert_eq!(page.examined, 3);
        assert_eq!(page.results[0].candidate_id, "a");
        assert!(page.window.has_more());
        let next = select_structural_page(
            candidates(),
            AuxEpochV1::new(1),
            1,
            page.next_cursor.as_ref(),
            None,
            admission.request(),
        )
        .expect("second page");
        assert_eq!(next.window.candidate_count(), CandidateCountV1::Exact(2));
        assert_eq!(next.examined, 3);
        assert_eq!(next.results[0].candidate_id, "b");
        assert!(next.window.has_more());
        let last = select_structural_page(
            candidates(),
            AuxEpochV1::new(1),
            1,
            next.next_cursor.as_ref(),
            None,
            admission.request(),
        )
        .expect("last page");
        assert_eq!(last.window.candidate_count(), CandidateCountV1::Exact(1));
        assert_eq!(last.examined, 3);
        assert_eq!(last.results[0].candidate_id, "c");
        assert!(!last.window.has_more());
        assert!(last.next_cursor.is_none());
    }

    #[test]
    fn cancelled_page_cannot_return_partial_denominator() {
        let budget = RequestBudgetV1::unbounded();
        budget.cancel_handle().cancel();
        assert!(matches!(
            select_structural_page(candidates(), AuxEpochV1::new(1), 1, None, None, &budget),
            Err(CoreError::Typed {
                code: SearchPlaneErrorCodeV2::RequestCancelled,
                ..
            })
        ));
    }

    #[test]
    fn cancellation_during_exact_count_refuses_partial_page() {
        let observer = Arc::new(CancelOnFourthCheckpoint(AtomicUsize::new(0)));
        let memory = MemoryScope::new(Arc::new(TestMemory));
        let budget = RequestBudgetV1::observing_execution_admitted(observer.clone(), &memory)
            .expect("admitted request budget");
        let admission =
            StructuralRequestAdmissionV1::direct(&budget, 4096, 1 << 20).expect("page admission");
        // Admission probes the observer once; start counting at the page boundary.
        observer.0.store(0, Ordering::SeqCst);
        assert!(matches!(
            select_structural_page(candidates(), AuxEpochV1::new(1), 1, None, None, admission.request()),
            Err(CoreError::Typed {
                code: SearchPlaneErrorCodeV2::RequestCancelled,
                message,
            }) if message.contains("structural:page-candidate")
        ));
        assert_eq!(observer.0.load(Ordering::SeqCst), 4);
    }
}
