//! Text match pages over a read session's retained view.

use std::sync::Arc;

use quanta_index_contract::{
    index::ViewSelection,
    native_protocol::{NativeReadSessionId, NativeTextMatchesRequest},
};
use quanta_index_core::index::{
    IndexError, MemoryLease, MemoryLifetime, WorkBudget, effort::ReservationGuard,
};
use quanta_index_lexical::native::{
    NativeTextMatchOrder, NativeTextMatchResult, PlannedTextMatches, TextMatchOrderLookup,
};

use crate::native::NativeDispatcher;
use crate::native_read_sessions::{NativeReadSessions, TextMatchOrderKey};
use crate::native_resources::NativeClassScheduler;
use crate::native_text_match_transport::checked_match_page;
use crate::native_work_diagnostic::{ReadFailureStage, RetainedSearchTimer};

use super::PendingTextOrder;

struct SessionMatchOrder {
    sessions: Arc<NativeReadSessions>,
    uid: u32,
    session: NativeReadSessionId,
    key: TextMatchOrderKey,
    _memory: MemoryLease,
}

impl TextMatchOrderLookup for SessionMatchOrder {
    fn lookup(&self, budget: &WorkBudget) -> Result<Option<Arc<NativeTextMatchOrder>>, IndexError> {
        self.sessions
            .cached_text_match_order(self.uid, self.session, self.key, budget)
    }
}

/// The request must select the session's view exactly; the session, not the
/// request, decides which view is read.
pub(super) fn search(
    dispatcher: &NativeDispatcher,
    sessions: &Arc<NativeReadSessions>,
    uid: u32,
    session: NativeReadSessionId,
    ticket: &quanta_index_kernel::ReadTicket,
    attempt: &mut quanta_index_kernel::TicketReadAttempt<'_>,
    request: NativeTextMatchesRequest,
    work: &mut WorkBudget,
    timer: &RetainedSearchTimer,
    control: ReservationGuard<NativeClassScheduler>,
) -> Result<(NativeTextMatchResult, Option<PendingTextOrder>), IndexError> {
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
    if let (Some(authority), Some(cursor)) = (protected, request.after.as_ref())
        && authority.observation().find_included(&cursor.path, work)?.is_none()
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
        let bytes = u64::try_from(std::mem::size_of::<SessionMatchOrder>())
            .map_err(|_width| IndexError::ResourceLimited)?;
        if let Some(memory) = work.try_reserve_spare_memory(bytes, MemoryLifetime::Retained)? {
            planned = planned.with_session_order(
                Box::new(SessionMatchOrder {
                    sessions: Arc::clone(sessions),
                    uid,
                    session,
                    key,
                    _memory: memory,
                }),
                first_page.then(|| sessions.text_match_order_capture_port()),
            );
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
    let order = key.zip(page.take_order()).map(PendingTextOrder::Matches);
    Ok((page, order))
}
