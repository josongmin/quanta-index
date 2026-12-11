//! Native text match pages, stateless or on a retained read session.
//!
//! Every page is checked against the request it answers before it is
//! returned, so a caller never sees rows of another view, query or order.

use super::{
    NativeIndexRequest, NativeIndexResponse, NativeReadSessionRequest, NativeReadSessionState,
    NativeReadSessionStatus, NativeUdsClient, NativeUdsError, Path, RequestBudgetV1, ViewSelection,
};
use quanta_index_contract::native_protocol::{
    NativeProtectedTextReadScopeV1, NativeTextMatchPage, NativeTextMatchesRequest,
};

impl<P: AsRef<Path>> NativeUdsClient<P> {
    /// One match page over `request.selection`. A continuation reads its
    /// cursor's exact view, which must still be retained by the daemon.
    pub fn search_text_matches(
        &self,
        request: &NativeTextMatchesRequest,
        budget: &RequestBudgetV1,
    ) -> Result<NativeTextMatchPage, NativeUdsError> {
        if request.protected_scope.is_some() {
            return Err(NativeUdsError::Protocol(
                "protected text matches require an active scoped read session".into(),
            ));
        }
        request.validate().map_err(NativeUdsError::Protocol)?;
        let NativeIndexResponse::TextMatchPage(page) =
            self.request(NativeIndexRequest::TextMatches(request.clone()), budget)?
        else {
            return Err(NativeUdsError::Protocol(
                "unexpected text match page reply".into(),
            ));
        };
        page.validate_for(request)
            .map_err(NativeUdsError::Protocol)?;
        Ok(page)
    }

    /// One unprotected match page over the view `expected` retains.
    /// Protected callers supply their Original scope through
    /// `search_protected_text_matches_in_read_session_v1`.
    pub fn search_text_matches_in_read_session(
        &self,
        expected: &NativeReadSessionStatus,
        request: &NativeTextMatchesRequest,
        budget: &RequestBudgetV1,
    ) -> Result<NativeTextMatchPage, NativeUdsError> {
        if request.protected_scope.is_some() {
            return Err(NativeUdsError::Protocol(
                "protected text matches require the scoped read-session API".into(),
            ));
        }
        self.search_retained_text_matches(expected, request, budget)
    }

    /// Read one match page under the exact Original scope used to open the
    /// protected session. Validate the request and returned repository locally.
    pub fn search_protected_text_matches_in_read_session_v1(
        &self,
        expected: &NativeReadSessionStatus,
        scope: &NativeProtectedTextReadScopeV1,
        request: &NativeTextMatchesRequest,
        budget: &RequestBudgetV1,
    ) -> Result<NativeTextMatchPage, NativeUdsError> {
        let digest = scope
            .repository_revision_digest()
            .map_err(|error| NativeUdsError::Protocol(error.to_string()))?;
        if expected.view != scope.view
            || request.protected_scope != Some(digest)
            || request
                .after
                .as_ref()
                .is_some_and(|cursor| cursor.repository.as_ref() != Some(&scope.repository))
        {
            return Err(NativeUdsError::Protocol(
                "protected text match request differs from its read scope".into(),
            ));
        }
        let page = self.search_retained_text_matches(expected, request, budget)?;
        page.validate_repository(&scope.repository)
            .map_err(|message| NativeUdsError::Protocol(message.into()))?;
        Ok(page)
    }

    fn search_retained_text_matches(
        &self,
        expected: &NativeReadSessionStatus,
        request: &NativeTextMatchesRequest,
        budget: &RequestBudgetV1,
    ) -> Result<NativeTextMatchPage, NativeUdsError> {
        request.validate().map_err(NativeUdsError::Protocol)?;
        if expected.state != NativeReadSessionState::Active
            || request.selection != ViewSelection::Exact(expected.view)
        {
            return Err(NativeUdsError::Protocol(
                "text match request must select its active session's view".into(),
            ));
        }
        let NativeIndexResponse::TextMatchPage(page) = self.request(
            NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchTextMatches {
                session: expected.session,
                request: request.clone(),
            }),
            budget,
        )?
        else {
            return Err(NativeUdsError::Protocol(
                "unexpected retained text match page reply".into(),
            ));
        };
        page.validate_for(request)
            .map_err(NativeUdsError::Protocol)?;
        Ok(page)
    }
}
