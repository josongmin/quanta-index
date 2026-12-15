//! Retained read replies keep their original raw and decoded grants through
//! every borrow. The funded caller owns request DTO backing before entry.

use super::super::{AdmittedNativePublicationReply, MemoryScope, validate_text_result_with_memory};
use super::*;
use quanta_index_contract::{
    RepoId, SemanticQueryRequest,
    native_protocol::{NativeTextCursor, NativeTextPathCursorV1},
};

impl<P: AsRef<Path>> NativeUdsClient<P> {
    /// Return the validated lease acknowledgement for explicit release.
    pub fn open_read_session_admitted(
        &self,
        selection: ViewSelection,
        open_key: [u8; 32],
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<AdmittedNativePublicationReply, NativeUdsError> {
        self.open_read_session_request_admitted(
            selection,
            NativeReadSessionRequest::Open {
                selection,
                open_key,
            },
            budget,
            memory,
        )
    }

    /// Retain the protected Open acknowledgment under the caller's memory grant.
    pub fn open_protected_text_read_session_admitted_v1(
        &self,
        scope: NativeProtectedTextReadScopeV1,
        open_key: [u8; 32],
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<AdmittedNativePublicationReply, NativeUdsError> {
        self.open_read_session_request_admitted(
            ViewSelection::Exact(scope.view),
            NativeReadSessionRequest::OpenProtectedTextV1 { scope, open_key },
            budget,
            memory,
        )
    }

    /// Retain the acknowledgement for an Original-authorized Structural Open.
    pub fn open_protected_structural_read_session_admitted_v1(
        &self,
        scope: quanta_index_contract::native_protocol::NativeProtectedStructuralReadScopeV1,
        open_key: [u8; 32],
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<AdmittedNativePublicationReply, NativeUdsError> {
        let selection = scope
            .selection_v1()
            .map_err(|reason| NativeUdsError::Protocol(reason.to_owned()))?;
        self.open_read_session_request_admitted(
            selection,
            NativeReadSessionRequest::OpenProtectedStructuralV1 { scope, open_key },
            budget,
            memory,
        )
    }

    fn open_read_session_request_admitted(
        &self,
        selection: ViewSelection,
        request: NativeReadSessionRequest,
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<AdmittedNativePublicationReply, NativeUdsError> {
        admitted_budget_checkpoint(budget)?;
        let request = NativeIndexRequest::ReadSession(request);
        let reply = self.request_publication_admitted_ref(&request, budget, memory)?;
        match reply.response() {
            NativeIndexResponse::ReadSession(NativeReadSessionReply::Status(status)) => {
                validate_open(selection, status)?
            }
            NativeIndexResponse::Error(_) => {}
            _ => {
                return Err(NativeUdsError::Protocol(
                    "unexpected read session open reply".into(),
                ));
            }
        }
        Ok(reply)
    }

    pub fn read_session_profile_admitted(
        &self,
        expected: &NativeReadSessionStatus,
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<AdmittedNativePublicationReply, NativeUdsError> {
        admitted_budget_checkpoint(budget)?;
        profile::validate_profile_request(expected)?;
        let request = NativeIndexRequest::ReadSession(NativeReadSessionRequest::ReadProfile {
            session: expected.session,
        });
        let reply = self.request_publication_admitted_ref(&request, budget, memory)?;
        match reply.response() {
            NativeIndexResponse::ReadSessionProfile(result) => {
                profile::validate_profile_with_memory(expected, result, Some(memory))?
            }
            NativeIndexResponse::Error(_) => {}
            _ => {
                return Err(NativeUdsError::Protocol(
                    "unexpected retained profile reply".into(),
                ));
            }
        }
        admitted_budget_checkpoint(budget)?;
        Ok(reply)
    }

    pub fn search_text_in_read_session_admitted(
        &self,
        expected: &NativeReadSessionStatus,
        instance: IndexInstanceId,
        query: TextQueryRequest,
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<AdmittedNativePublicationReply, NativeUdsError> {
        admitted_budget_checkpoint(budget)?;
        let (limit, path_projection) = prepare_text(expected, &query, Some(memory))?;
        let request = NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchText {
            session: expected.session,
            instance,
            query,
        });
        let reply = self.request_publication_admitted_ref(&request, budget, memory)?;
        let NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchText { query, .. }) =
            &request
        else {
            unreachable!()
        };
        match reply.response() {
            NativeIndexResponse::TextRanked(result) if !path_projection => {
                validate_text_result_with_memory(
                    ViewSelection::Exact(expected.view),
                    instance,
                    limit,
                    &query.constraints,
                    result,
                    Some(memory),
                )?
            }
            NativeIndexResponse::TextPathRankedV1(result) if path_projection => {
                if result.previews.is_some() {
                    return Err(NativeUdsError::Protocol(
                        "unexpected retained text path previews".into(),
                    ));
                }
                super::super::path_output_v1::validate_ranking(
                    ViewSelection::Exact(expected.view),
                    instance,
                    limit,
                    result.ranked.ranking.matched.min(u64::from(limit)),
                    &query.constraints,
                    &result.ranked,
                    Some(memory),
                )?;
            }
            NativeIndexResponse::Error(_) => {}
            _ => {
                return Err(NativeUdsError::Protocol(
                    "unexpected retained text reply".into(),
                ));
            }
        }
        admitted_budget_checkpoint(budget)?;
        Ok(reply)
    }

    pub fn search_text_page_in_read_session_admitted(
        &self,
        expected: &NativeReadSessionStatus,
        instance: IndexInstanceId,
        query: TextQueryRequest,
        after: Option<NativeTextCursor>,
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<AdmittedNativePublicationReply, NativeUdsError> {
        admitted_budget_checkpoint(budget)?;
        let digest = page::prepare_page(expected, instance, &query, after, Some(memory))?;
        let request = NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchTextPage {
            session: expected.session,
            instance,
            query,
            after,
        });
        let reply = self.request_publication_admitted_ref(&request, budget, memory)?;
        let NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchTextPage {
            query, ..
        }) = &request
        else {
            unreachable!()
        };
        match reply.response() {
            NativeIndexResponse::TextRankedPage(result) => page::validate_page_with_memory(
                expected,
                instance,
                query.top_k,
                digest,
                after,
                &query.constraints,
                result,
                Some(memory),
            )?,
            NativeIndexResponse::Error(_) => {}
            _ => {
                return Err(NativeUdsError::Protocol(
                    "unexpected retained text page reply".into(),
                ));
            }
        }
        admitted_budget_checkpoint(budget)?;
        Ok(reply)
    }

    pub fn search_text_path_page_in_read_session_admitted(
        &self,
        expected: &NativeReadSessionStatus,
        instance: IndexInstanceId,
        query: TextQueryRequest,
        after: Option<NativeTextPathCursorV1>,
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<AdmittedNativePublicationReply, NativeUdsError> {
        self.search_text_path_page_in_read_session_scoped_admitted(
            expected, instance, query, after, None, budget, memory,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the repository is part of the retained path query binding"
    )]
    pub(crate) fn search_text_path_page_in_read_session_scoped_admitted(
        &self,
        expected: &NativeReadSessionStatus,
        instance: IndexInstanceId,
        query: TextQueryRequest,
        after: Option<NativeTextPathCursorV1>,
        repository: Option<RepoId>,
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<AdmittedNativePublicationReply, NativeUdsError> {
        self.search_text_path_page_with_scope_admitted(
            expected,
            instance,
            query,
            after,
            path_page_v1::PathPageScope::Repository(repository),
            budget,
            memory,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "protected path page and its caller-owned grant"
    )]
    pub fn search_protected_text_path_page_admitted_v1(
        &self,
        expected: &NativeReadSessionStatus,
        scope: &NativeProtectedTextReadScopeV1,
        instance: IndexInstanceId,
        query: TextQueryRequest,
        after: Option<NativeTextPathCursorV1>,
        options: quanta_index_contract::native_protocol::NativeProtectedTextPathOptionsV1,
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<AdmittedNativePublicationReply, NativeUdsError> {
        self.search_text_path_page_with_scope_admitted(
            expected,
            instance,
            query,
            after,
            path_page_v1::PathPageScope::Protected(scope, options),
            budget,
            memory,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "shared path page and its caller-owned grant"
    )]
    fn search_text_path_page_with_scope_admitted(
        &self,
        expected: &NativeReadSessionStatus,
        instance: IndexInstanceId,
        query: TextQueryRequest,
        after: Option<NativeTextPathCursorV1>,
        scope: path_page_v1::PathPageScope<'_>,
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<AdmittedNativePublicationReply, NativeUdsError> {
        admitted_budget_checkpoint(budget)?;
        let protected = scope.protected();
        let order = scope.order();
        let (request, digest) =
            path_page_v1::path_page_request(expected, instance, query, after, scope, Some(memory))?;
        let reply = self.request_publication_admitted_ref(&request, budget, memory)?;
        let NativeIndexRequest::ReadSession(
            NativeReadSessionRequest::SearchTextPathPageV1 { query, after, .. }
            | NativeReadSessionRequest::SearchProtectedTextPathPageV1 { query, after, .. },
        ) = &request
        else {
            unreachable!()
        };
        match reply.response() {
            NativeIndexResponse::TextPathPageV1(page) => {
                path_page_v1::validate_path_page(
                    expected,
                    instance,
                    query.top_k,
                    digest,
                    after.as_ref(),
                    &query.constraints,
                    page,
                    Some(memory),
                )?;
                path_page_v1::validate_protected_path_page(protected, order, page)?;
            }
            NativeIndexResponse::Error(_) => {}
            _ => {
                return Err(NativeUdsError::Protocol(
                    "unexpected retained text path page reply".into(),
                ));
            }
        }
        admitted_budget_checkpoint(budget)?;
        Ok(reply)
    }

    pub fn search_hybrid_file_in_read_session_admitted(
        &self,
        expected: &NativeReadSessionStatus,
        text_instance: IndexInstanceId,
        semantic_instance: IndexInstanceId,
        text_query: TextQueryRequest,
        semantic_query: SemanticQueryRequest,
        file_top_k: u32,
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<AdmittedNativePublicationReply, NativeUdsError> {
        admitted_budget_checkpoint(budget)?;
        let lexical_limit = hybrid::prepare_hybrid(
            expected,
            &text_query,
            &semantic_query,
            file_top_k,
            Some(memory),
        )?;
        let request = NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchHybridFile {
            session: expected.session,
            text_instance,
            semantic_instance,
            text_query,
            semantic_query,
            file_top_k,
        });
        let reply = self.request_publication_admitted_ref(&request, budget, memory)?;
        let NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchHybridFile {
            text_query,
            semantic_query,
            ..
        }) = &request
        else {
            unreachable!()
        };
        match reply.response() {
            NativeIndexResponse::HybridFileRanked(result) => {
                hybrid::validate_hybrid_reply_with_memory(
                    expected,
                    text_instance,
                    semantic_instance,
                    lexical_limit,
                    semantic_query.top_k,
                    file_top_k,
                    &text_query.constraints,
                    result,
                    Some(memory),
                )?
            }
            NativeIndexResponse::Error(_) => {}
            _ => {
                return Err(NativeUdsError::Protocol(
                    "unexpected retained Hybrid file reply".into(),
                ));
            }
        }
        admitted_budget_checkpoint(budget)?;
        Ok(reply)
    }

    /// Release the original acknowledged session; no Drop I/O or reopened Latest.
    pub fn release_read_session_admitted(
        &self,
        expected: &NativeReadSessionStatus,
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<AdmittedNativePublicationReply, NativeUdsError> {
        admitted_budget_checkpoint(budget)?;
        let request =
            NativeIndexRequest::ReadSession(NativeReadSessionRequest::Release(expected.session));
        let reply = self.request_publication_admitted_ref(&request, budget, memory)?;
        match reply.response() {
            NativeIndexResponse::ReadSession(NativeReadSessionReply::Released {
                status, ..
            }) => validate_release(expected, status)?,
            NativeIndexResponse::Error(_) => {}
            _ => {
                return Err(NativeUdsError::Protocol(
                    "unexpected read session release reply".into(),
                ));
            }
        }
        Ok(reply)
    }
}

#[cfg(test)]
mod tests;
