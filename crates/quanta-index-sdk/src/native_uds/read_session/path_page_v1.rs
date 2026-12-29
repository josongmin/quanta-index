//! Retained `select:path` paging uses a repository/path group cursor.

use super::*;
use quanta_index_contract::native_protocol::{
    NativeProtectedTextPathOptionsV1, NativeProtectedTextReadScopeV1, NativeTextPathCursorV1,
    NativeTextPathOrderV1, NativeTextPathPageV1,
    compare_native_text_path_rank_v1, native_protected_text_path_query_digest_v1,
    native_text_path_query_digest_v1,
};
use quanta_index_contract::{LqFilter, LqSelect};
use quanta_index_contract::{RepoId, index::Digest};

impl<P: AsRef<Path>> NativeUdsClient<P> {
    /// Read the first or next ranked page with the same protected Text scope
    /// supplied to Open. The daemon owns the actual repository filter.
    pub fn search_protected_text_path_page_v1(
        &self,
        expected: &NativeReadSessionStatus,
        scope: &NativeProtectedTextReadScopeV1,
        instance: IndexInstanceId,
        query: TextQueryRequest,
        after: Option<NativeTextPathCursorV1>,
        budget: &RequestBudgetV1,
    ) -> Result<NativeTextPathPageV1, NativeUdsError> {
        self.search_protected_text_path_page_observed(
            expected, scope, instance, query, after, budget, None,
        )
    }

    #[expect(clippy::too_many_arguments, reason = "observed protected path page")]
    pub(crate) fn search_protected_text_path_page_observed(
        &self,
        expected: &NativeReadSessionStatus,
        scope: &NativeProtectedTextReadScopeV1,
        instance: IndexInstanceId,
        query: TextQueryRequest,
        after: Option<NativeTextPathCursorV1>,
        budget: &RequestBudgetV1,
        observation: Option<&mut ClientLexicalQueryObservationV1>,
    ) -> Result<NativeTextPathPageV1, NativeUdsError> {
        self.search_text_path_page_with_scope(
            expected,
            instance,
            query,
            after,
            PathPageScope::Protected(scope, NativeProtectedTextPathOptionsV1::default()),
            budget,
            observation,
        )
    }

    pub fn search_text_path_page_in_read_session(
        &self,
        expected: &NativeReadSessionStatus,
        instance: IndexInstanceId,
        query: TextQueryRequest,
        after: Option<NativeTextPathCursorV1>,
        budget: &RequestBudgetV1,
    ) -> Result<NativeTextPathPageV1, NativeUdsError> {
        self.search_text_path_page_with_observation(
            expected, instance, query, after, None, budget, None,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one retained path page and its budget"
    )]
    pub(crate) fn search_text_path_page_with_observation(
        &self,
        expected: &NativeReadSessionStatus,
        instance: IndexInstanceId,
        query: TextQueryRequest,
        after: Option<NativeTextPathCursorV1>,
        repository: Option<RepoId>,
        budget: &RequestBudgetV1,
        observation: Option<&mut ClientLexicalQueryObservationV1>,
    ) -> Result<NativeTextPathPageV1, NativeUdsError> {
        self.search_text_path_page_with_scope(
            expected,
            instance,
            query,
            after,
            PathPageScope::Repository(repository),
            budget,
            observation,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "shared retained path page transport"
    )]
    fn search_text_path_page_with_scope(
        &self,
        expected: &NativeReadSessionStatus,
        instance: IndexInstanceId,
        query: TextQueryRequest,
        after: Option<NativeTextPathCursorV1>,
        scope: PathPageScope<'_>,
        budget: &RequestBudgetV1,
        observation: Option<&mut ClientLexicalQueryObservationV1>,
    ) -> Result<NativeTextPathPageV1, NativeUdsError> {
        let limit = query.top_k;
        let constraints = query.constraints.clone();
        let protected = scope.protected();
        let order = scope.order();
        let (request, digest) =
            path_page_request(expected, instance, query, after.clone(), scope, None)?;
        let NativeIndexResponse::TextPathPageV1(page) =
            self.request_lexical(request, budget, observation)?
        else {
            return Err(NativeUdsError::Protocol(
                "unexpected retained text path page reply".into(),
            ));
        };
        validate_path_page(
            expected,
            instance,
            limit,
            digest,
            after.as_ref(),
            &constraints,
            &page,
            None,
        )?;
        validate_protected_path_page(protected, order, &page)?;
        Ok(page)
    }
}

pub(super) enum PathPageScope<'a> {
    Repository(Option<RepoId>),
    Protected(&'a NativeProtectedTextReadScopeV1, NativeProtectedTextPathOptionsV1),
}

impl<'a> PathPageScope<'a> {
    pub(super) fn protected(&self) -> Option<&'a NativeProtectedTextReadScopeV1> {
        match self {
            Self::Protected(scope, _) => Some(*scope),
            Self::Repository(_) => None,
        }
    }

    pub(super) fn order(&self) -> NativeTextPathOrderV1 {
        match self {
            Self::Protected(_, options) => options.order,
            Self::Repository(_) => NativeTextPathOrderV1::Score,
        }
    }
}

pub(super) fn repositories_match(expected: Option<&RepoId>, page: &NativeTextPathPageV1) -> bool {
    expected.is_none_or(|expected| page.ranked.repositories.iter().all(|repo| repo == expected))
}

pub(super) fn validate_protected_path_page(
    protected: Option<&NativeProtectedTextReadScopeV1>,
    order: NativeTextPathOrderV1,
    page: &NativeTextPathPageV1,
) -> Result<(), NativeUdsError> {
    if !repositories_match(protected.map(|scope| &scope.repository), page) {
        return Err(NativeUdsError::Protocol(
            "protected Text path page contains another repository".into(),
        ));
    }
    if order == NativeTextPathOrderV1::Path
        && page
            .ranked
            .ranking
            .hits
            .iter()
            .any(|hit| !order.accepts_score_v1(hit.score))
    {
        return Err(NativeUdsError::Protocol(
            "protected Text path page contains a score inconsistent with its order".into(),
        ));
    }
    Ok(())
}

pub(super) fn path_page_request(
    expected: &NativeReadSessionStatus,
    instance: IndexInstanceId,
    query: TextQueryRequest,
    after: Option<NativeTextPathCursorV1>,
    scope: PathPageScope<'_>,
    memory: Option<&super::super::MemoryScope>,
) -> Result<(NativeIndexRequest, Digest), NativeUdsError> {
    let session = expected.session;
    let (request, digest) = match scope {
        PathPageScope::Repository(repository) => {
            let digest = prepare_path_page(
                expected,
                instance,
                &query,
                after.as_ref(),
                repository.as_ref(),
                None,
                memory,
            )?;
            (
                NativeReadSessionRequest::SearchTextPathPageV1 {
                    session,
                    instance,
                    query,
                    after,
                    repository,
                },
                digest,
            )
        }
        PathPageScope::Protected(scope, options) => {
            if expected.view != scope.view {
                return Err(NativeUdsError::Protocol(
                    "protected Text path page names another view".into(),
                ));
            }
            let scope_digest = scope
                .repository_revision_digest()
                .map_err(|error| NativeUdsError::Protocol(error.to_string()))?;
            let digest = prepare_path_page(
                expected,
                instance,
                &query,
                after.as_ref(),
                Some(&scope.repository),
                Some((scope_digest, &options)),
                memory,
            )?;
            (
                NativeReadSessionRequest::SearchProtectedTextPathPageV1 {
                    session,
                    instance,
                    query,
                    after,
                    scope: scope_digest,
                    options,
                },
                digest,
            )
        }
    };
    Ok((NativeIndexRequest::ReadSession(request), digest))
}

pub(super) fn prepare_path_page(
    expected: &NativeReadSessionStatus,
    instance: IndexInstanceId,
    query: &TextQueryRequest,
    after: Option<&NativeTextPathCursorV1>,
    repository: Option<&RepoId>,
    protected: Option<(Digest, &NativeProtectedTextPathOptionsV1)>,
    memory: Option<&super::super::MemoryScope>,
) -> Result<quanta_index_contract::index::Digest, NativeUdsError> {
    if expected.state != NativeReadSessionState::Active
        || !(1..=MAX_NATIVE_TEXT_TOP_K).contains(&query.top_k)
        || query.generation.is_some()
        || query.generation_selector.is_some()
        || query.cursor.is_some()
    {
        return Err(NativeUdsError::Protocol(
            "text path page request is not an active Native query".into(),
        ));
    }
    let _page_limit =
        super::super::native_text_result_limit_checked_with_memory(query, memory, |parsed| {
            if parsed.options.count.is_some() {
                return Err(NativeUdsError::Protocol(
                    "text path pages do not support count".into(),
                ));
            }
            if !parsed.filters.iter().any(|filter| {
                matches!(
                    filter,
                    LqFilter::Select {
                        dim: LqSelect::Path
                    }
                )
            }) {
                return Err(NativeUdsError::Protocol(
                    "text path page requires path projection".into(),
                ));
            }
            Ok(())
        })?;
    let order = protected
        .as_ref()
        .map_or(NativeTextPathOrderV1::Score, |(_, options)| options.order);
    let digest = match protected {
        Some((scope, options)) => {
            quanta_index_contract::native_protocol::NativeSourcePathScopeV1::validate_patterns(&options.scope)
                .map_err(|cause| NativeUdsError::Protocol(cause.into()))?;
            native_protected_text_path_query_digest_v1(instance, query, scope, options)
        }
        None => native_text_path_query_digest_v1(instance, query, repository),
    }
    .map_err(NativeUdsError::Protocol)?;
    if after.is_some_and(|cursor| {
        cursor.view != expected.view
            || cursor.instance != instance
            || cursor.query != digest
            || !order.accepts_score_v1(cursor.score)
            || repository.is_some_and(|expected| expected != &cursor.repository)
            || !super::super::is_canonical_source_path(&cursor.path)
            || query
                .constraints
                .repo_relative_path_exact
                .as_ref()
                .is_some_and(|path| path.as_str() != cursor.path)
    }) {
        return Err(NativeUdsError::Protocol(
            "text path page cursor binding differs".into(),
        ));
    }
    Ok(digest)
}

pub(super) fn validate_path_page(
    expected: &NativeReadSessionStatus,
    instance: IndexInstanceId,
    limit: u32,
    digest: quanta_index_contract::index::Digest,
    after: Option<&NativeTextPathCursorV1>,
    constraints: &quanta_index_contract::QueryConstraintSetV1,
    page: &NativeTextPathPageV1,
    memory: Option<&super::super::MemoryScope>,
) -> Result<(), NativeUdsError> {
    let result = &page.ranked.ranking;
    let count = u64::try_from(result.hits.len())
        .map_err(|error| NativeUdsError::Protocol(error.to_string()))?;
    page.validate_code_search()
        .map_err(|message| NativeUdsError::Protocol(message.into()))?;
    // A continuation excludes at least the group that supplied its input cursor.
    if page.session != expected.session
        || page.remaining > result.matched
        || (after.is_none() != (page.remaining == result.matched))
        || after.is_some_and(|cursor| cursor.artifact != result.artifact)
        || page.after.is_some() != (page.remaining > count)
    {
        return Err(NativeUdsError::Protocol(
            "text path page identity, cardinality or continuation differs".into(),
        ));
    }
    super::super::path_output_v1::validate_ranking(
        ViewSelection::Exact(expected.view),
        instance,
        limit,
        page.remaining.min(u64::from(limit)),
        constraints,
        &page.ranked,
        memory,
    )?;
    if let Some(cursor) = after {
        for (hit, repository) in result.hits.iter().zip(&page.ranked.repositories) {
            if repository == &cursor.repository && hit.path == cursor.path {
                return Err(NativeUdsError::Protocol(
                    "text path page repeats cursor group".into(),
                ));
            }
            if compare_native_text_path_rank_v1(
                (cursor.score, &cursor.repository, &cursor.path),
                (hit.score, repository, &hit.path),
            ) != std::cmp::Ordering::Less
            {
                return Err(NativeUdsError::Protocol(
                    "text path page precedes cursor".into(),
                ));
            }
        }
    }
    if let Some(cursor) = &page.after {
        let last = result.hits.last().ok_or_else(|| {
            NativeUdsError::Protocol("empty text path page has continuation".into())
        })?;
        let repository = page.ranked.repositories.last().ok_or_else(|| {
            NativeUdsError::Protocol("text path continuation has no repository".into())
        })?;
        if cursor.view != expected.view
            || cursor.instance != instance
            || cursor.query != digest
            || cursor.artifact != result.artifact
            || cursor.score != last.score
            || cursor.repository != *repository
            || cursor.path != last.path
        {
            return Err(NativeUdsError::Protocol(
                "text path continuation is not its last group".into(),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use quanta_index_contract::native_protocol::{
        NativeTextCoverage, NativeTextHit, NativeTextPathRankingV1, NativeTextResult,
    };
    use quanta_index_contract::{FiniteScore, QueryConstraintSetV1, RepoId, TextQuerySyntax};

    #[test]
    fn path_page_requires_projection_and_rejects_repeated_anchor_group()
    -> Result<(), Box<dyn std::error::Error>> {
        let (status, original, instance, digest) = super::super::page::tests::fixture()?;
        let query = TextQueryRequest {
            syntax: TextQuerySyntax::Native,
            query_text: "select:path needle".into(),
            constraints: QueryConstraintSetV1::unconstrained(),
            generation: None,
            generation_selector: None,
            top_k: 1,
            cursor: None,
        };
        let actual_digest = prepare_path_page(&status, instance, &query, None, None, None, None)?;
        assert_ne!(actual_digest, digest);
        let repository = RepoId::new("repo-sdk-path")?;
        let hit = original.hits[0].clone();
        let ranked = NativeTextPathRankingV1 {
            ranking: NativeTextResult {
                view: status.view,
                instance,
                coverage: NativeTextCoverage::CoreRequired,
                artifact: original.artifact,
                matched: 2,
                exhaustive: true,
                hits: vec![hit.clone()],
            },
            repositories: vec![repository.clone()],
        };
        let anchor = NativeTextPathCursorV1 {
            view: status.view,
            instance,
            query: actual_digest,
            artifact: original.artifact,
            score: hit.score,
            repository: repository.clone(),
            path: hit.path.clone(),
        };
        let page = NativeTextPathPageV1 {
            session: status.session,
            ranked,
            remaining: 2,
            after: Some(anchor.clone()),
            code_search: Vec::new(),
        };
        validate_path_page(
            &status,
            instance,
            1,
            actual_digest,
            None,
            &query.constraints,
            &page,
            None,
        )?;
        let envelope = quanta_index_contract::native_protocol::NativeIndexResponseEnvelope {
            request_id: 1,
            payload: NativeIndexResponse::TextPathPageV1(page.clone()),
        };
        let mut wire = Vec::new();
        ciborium::ser::into_writer(&envelope, &mut wire)?;
        let decoded = super::super::super::admitted_reply_v1::prepare(
            &wire,
            super::super::super::admitted_reply_v1::ReplyMode::ReadSession,
        )?
        .decode()?;
        assert_eq!(decoded, envelope);
        let mut repeated = page.clone();
        repeated.remaining = 1;
        repeated.after = None;
        let mut earlier = anchor.clone();
        earlier.score = FiniteScore::new(hit.score.get() + 1.0)?;
        assert!(
            validate_path_page(
                &status,
                instance,
                1,
                actual_digest,
                Some(&earlier),
                &query.constraints,
                &repeated,
                None
            )
            .is_err()
        );
        earlier.path = "src/prior.rs".into();
        validate_path_page(
            &status,
            instance,
            1,
            actual_digest,
            Some(&earlier),
            &query.constraints,
            &repeated,
            None,
        )?;
        assert!(
            matches!(
                validate_path_page(
                    &status,
                    instance,
                    1,
                    actual_digest,
                    Some(&earlier),
                    &query.constraints,
                    &page,
                    None,
                ),
                Err(NativeUdsError::Protocol(message))
                    if message == "text path page identity, cardinality or continuation differs"
            ),
            "a continuation must not report its full count as remaining"
        );
        let mut wrong_repository = page.clone();
        wrong_repository.ranked.repositories.clear();
        assert!(
            validate_path_page(
                &status,
                instance,
                1,
                actual_digest,
                None,
                &query.constraints,
                &wrong_repository,
                None
            )
            .is_err()
        );
        let mut ordinary = query;
        ordinary.query_text = "needle".into();
        assert!(prepare_path_page(&status, instance, &ordinary, None, None, None, None).is_err());
        Ok(())
    }

    #[test]
    fn path_page_tied_groups_continue_across_repositories_and_paths()
    -> Result<(), Box<dyn std::error::Error>> {
        let (status, original, instance, _) = super::super::page::tests::fixture()?;
        let query = TextQueryRequest {
            syntax: TextQuerySyntax::Native,
            query_text: "select:path needle".into(),
            constraints: QueryConstraintSetV1::unconstrained(),
            generation: None,
            generation_selector: None,
            top_k: 2,
            cursor: None,
        };
        let digest = prepare_path_page(&status, instance, &query, None, None, None, None)?;
        let repo_a = RepoId::new("repo-a")?;
        let repo_b = RepoId::new("repo-b")?;
        let repo_c = RepoId::new("repo-c")?;
        let mut hits = Vec::new();
        for (stable_id, path) in [
            (1, "src/a.rs"),
            (2, "src/a.rs"),
            (3, "src/b.rs"),
            (4, "src/a.rs"),
        ] {
            let mut hit = original.hits[0].clone();
            hit.owner.stable_id.0 = [stable_id; 16];
            hit.path = path.into();
            hits.push(hit);
        }
        let ranking = |hits: Vec<NativeTextHit>| NativeTextResult {
            view: status.view,
            instance,
            coverage: NativeTextCoverage::CoreRequired,
            artifact: original.artifact,
            matched: 4,
            exhaustive: true,
            hits,
        };
        let anchor = NativeTextPathCursorV1 {
            view: status.view,
            instance,
            query: digest,
            artifact: original.artifact,
            score: hits[1].score,
            repository: repo_b.clone(),
            path: hits[1].path.clone(),
        };
        let first = NativeTextPathPageV1 {
            session: status.session,
            ranked: NativeTextPathRankingV1 {
                ranking: ranking(hits[..2].to_vec()),
                repositories: vec![repo_a, repo_b.clone()],
            },
            remaining: 4,
            after: Some(anchor.clone()),
            code_search: Vec::new(),
        };
        validate_path_page(
            &status,
            instance,
            2,
            digest,
            None,
            &query.constraints,
            &first,
            None,
        )?;
        assert_eq!(
            prepare_path_page(&status, instance, &query, Some(&anchor), None, None, None)?,
            digest
        );
        let second = NativeTextPathPageV1 {
            session: status.session,
            ranked: NativeTextPathRankingV1 {
                ranking: ranking(hits[2..].to_vec()),
                repositories: vec![repo_b, repo_c],
            },
            remaining: 2,
            after: None,
            code_search: Vec::new(),
        };
        validate_path_page(
            &status,
            instance,
            2,
            digest,
            Some(&anchor),
            &query.constraints,
            &second,
            None,
        )?;
        let mut later_anchor = anchor.clone();
        later_anchor.path = "src/z.rs".into();
        assert!(matches!(
            validate_path_page(
                &status,
                instance,
                2,
                digest,
                Some(&later_anchor),
                &query.constraints,
                &second,
                None,
            ),
            Err(NativeUdsError::Protocol(message)) if message == "text path page precedes cursor"
        ));
        let mut reversed = second;
        reversed.ranked.ranking.hits.reverse();
        reversed.ranked.repositories.reverse();
        assert!(matches!(
            validate_path_page(
                &status,
                instance,
                2,
                digest,
                Some(&anchor),
                &query.constraints,
                &reversed,
                None,
            ),
            Err(NativeUdsError::Protocol(_))
        ));
        Ok(())
    }
}
