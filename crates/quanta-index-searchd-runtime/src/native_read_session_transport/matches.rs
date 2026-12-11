//! Text match pages over a read session's retained view.

use quanta_index_contract::{
    index::ViewSelection,
    native_protocol::{NativeReadSessionId, NativeTextMatchesRequest},
};
use quanta_index_core::index::{IndexError, WorkBudget, effort::ReservationGuard};
use quanta_index_lexical::native::{NativeTextMatchResult, PlannedTextMatches};

use crate::native::NativeDispatcher;
use crate::native_read_sessions::{NativeReadSessions, TextMatchOrderKey};
use crate::native_resources::NativeClassScheduler;
use crate::native_text_match_transport::checked_match_page;
use crate::native_work_diagnostic::{ReadFailureStage, RetainedSearchTimer};

/// The request must select the session's view exactly; the session, not the
/// request, decides which view is read.
pub(super) fn search(
    dispatcher: &NativeDispatcher,
    sessions: &NativeReadSessions,
    uid: u32,
    session: NativeReadSessionId,
    ticket: &quanta_index_kernel::ReadTicket,
    attempt: &mut quanta_index_kernel::TicketReadAttempt<'_>,
    request: NativeTextMatchesRequest,
    work: &mut WorkBudget,
    timer: &RetainedSearchTimer,
    control: ReservationGuard<NativeClassScheduler>,
) -> Result<NativeTextMatchResult, IndexError> {
    work.bind_memory_scope(control.memory_scope());
    timer.mark(ReadFailureStage::QueryPreparation);
    request.validate().map_err(IndexError::InvalidInput)?;
    if request.selection != ViewSelection::Exact(ticket.view().identity) {
        return Err(IndexError::InvalidInput(
            "text match request must select its read session's view".into(),
        ));
    }
    let protected = ticket.protected_text_v1();
    if request.protected_scope != protected.map(|authority| authority.scope())
        || protected.is_some_and(|authority| {
            request
                .after
                .as_ref()
                .is_some_and(|cursor| cursor.repository.as_ref() != Some(authority.repository()))
        })
    {
        return Err(IndexError::SnapshotUnavailable);
    }
    let first_page = request.after.is_none();
    let key = sessions
        .text_match_order_cache_enabled()
        .then(|| {
            Ok(TextMatchOrderKey {
                view: ticket.view().identity,
                instance: request.instance,
                query: request.query_digest().map_err(IndexError::InvalidInput)?,
            })
        })
        .transpose()?;
    let mut planned = PlannedTextMatches::new(request);
    if let Some(authority) = protected {
        planned = planned.with_protected_repository(
            authority.repository(),
            authority.observation(),
            work,
        )?;
    }
    if let Some(key) = key {
        if let Some(order) =
            sessions.cached_text_match_order(uid, session, key, first_page, work)?
        {
            planned = planned.with_cached_order(order);
        } else if first_page {
            planned = planned.with_order_capture(sessions.text_match_order_capture_port());
        }
    }
    let instance = planned.request().instance;
    let outcome = dispatcher.kernel.with_prepared_stage_for_read_attempt(
        &dispatcher.text_match_queries,
        ticket,
        attempt,
        instance,
        planned,
        work,
        |prepared| {
            let need = prepared.required_resources();
            drop(control);
            timer.mark(ReadFailureStage::InteractiveAdmission);
            let reservation = match dispatcher
                .interactive_scheduler
                .acquire_interactive_for_request(need, prepared.admission_budget())
            {
                Ok(reservation) => reservation,
                Err(error) => {
                    prepared.abort();
                    return Err(error);
                }
            };
            timer.mark(ReadFailureStage::QueryExecution);
            prepared.execute(&reservation)
        },
    )?;
    timer.mark(ReadFailureStage::ResultConversion);
    let mut page = checked_match_page(outcome)?;
    timer.mark(ReadFailureStage::Checkpoint);
    work.checkpoint()?;
    if let (Some(key), Some(order)) = (key, page.take_order()) {
        sessions.retain_text_match_order(uid, session, key, order, work)?;
    }
    page.commit_anchor();
    Ok(page)
}
