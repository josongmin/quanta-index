//! SDK validation for the repository/path projection of Native text reads.

use super::{
    IndexInstanceId, MemoryScope, NativeUdsError, TextQueryRequest, ViewSelection,
    is_canonical_source_path, native_text_result_limit_checked, selection_matches, temporary_rows,
};
use quanta_index_contract::native_protocol::NativeTextPathRankingV1;
use quanta_index_contract::{LqFilter, LqSelect};

pub(super) fn query_mode(query: &TextQueryRequest) -> Result<(u32, bool), NativeUdsError> {
    let mut path = false;
    let limit = native_text_result_limit_checked(query, |parsed| {
        path = parsed.filters.iter().any(|filter| {
            matches!(
                filter,
                LqFilter::Select {
                    dim: LqSelect::Path
                }
            )
        });
        Ok(())
    })?;
    Ok((limit, path))
}

pub(super) fn validate_ranking(
    selection: ViewSelection,
    instance: IndexInstanceId,
    limit: u32,
    expected_count: u64,
    constraints: &quanta_index_contract::QueryConstraintSetV1,
    ranked: &NativeTextPathRankingV1,
    memory: Option<&MemoryScope>,
) -> Result<(), NativeUdsError> {
    let result = &ranked.ranking;
    let count = u64::try_from(result.hits.len())
        .map_err(|error| NativeUdsError::Protocol(error.to_string()))?;
    if !selection_matches(selection, result.view)
        || result.instance != instance
        || !result.exhaustive
        || ranked.repositories.len() != result.hits.len()
        || count != expected_count
        || count > u64::from(limit)
        || result.matched < count
    {
        return Err(NativeUdsError::Protocol(
            "text path identity or cardinality differs".into(),
        ));
    }
    let _scratch = temporary_rows::<usize>(memory, result.hits.len())?;
    let mut positions = Vec::new();
    positions
        .try_reserve_exact(result.hits.len())
        .map_err(|error| NativeUdsError::Transport(error.to_string()))?;
    if positions.capacity() != result.hits.len() {
        return Err(NativeUdsError::Protocol(
            "text path validation scratch exceeds its reservation".into(),
        ));
    }
    for (index, (hit, repository)) in result.hits.iter().zip(&ranked.repositories).enumerate() {
        if !is_canonical_source_path(&hit.path)
            || constraints
                .repo_relative_path_exact
                .as_ref()
                .is_some_and(|expected| expected.as_str() != hit.path)
            || hit.score.get() < 0.0
            || repository.as_str().is_empty()
        {
            return Err(NativeUdsError::Protocol("text path row invalid".into()));
        }
        positions.push(index);
    }
    for (hits, repositories) in result.hits.windows(2).zip(ranked.repositories.windows(2)) {
        let ([prior, next], [prior_repository, next_repository]) = (hits, repositories) else {
            return Err(NativeUdsError::Protocol(
                "text path ranking pair is incomplete".into(),
            ));
        };
        if quanta_index_contract::native_protocol::compare_native_text_path_rank_v1(
            (prior.score, prior_repository, &prior.path),
            (next.score, next_repository, &next.path),
        ) != std::cmp::Ordering::Less
        {
            return Err(NativeUdsError::Protocol(
                "text path rank order differs".into(),
            ));
        }
    }
    let path_key = |index: usize| {
        ranked
            .repositories
            .get(index)
            .zip(result.hits.get(index))
            .map(|(repository, hit)| (repository.as_str(), hit.path.as_str()))
    };
    positions.sort_unstable_by(|left, right| path_key(*left).cmp(&path_key(*right)));
    if positions
        .windows(2)
        .any(|pair| matches!(pair, [left, right] if path_key(*left) == path_key(*right)))
    {
        return Err(NativeUdsError::Protocol("duplicate text path group".into()));
    }
    let owner_key = |index: usize| result.hits.get(index).map(|hit| hit.owner);
    positions.sort_unstable_by_key(|index| owner_key(*index));
    if positions
        .windows(2)
        .any(|pair| matches!(pair, [left, right] if owner_key(*left) == owner_key(*right)))
    {
        return Err(NativeUdsError::Protocol("duplicate text path owner".into()));
    }
    Ok(())
}
