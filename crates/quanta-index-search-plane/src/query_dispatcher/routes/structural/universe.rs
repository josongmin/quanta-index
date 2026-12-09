//! Pinned structural candidate universe for bounded negation.

use quanta_index_contract::{
    ChunkRecord, GenerationPin, LqFileScope, QueryConstraintSetV1, SearchPlaneErrorCodeV2,
};
use quanta_index_core::domains::structural::StructuralExecutableFilter;
use quanta_index_core::{CoreError, RequestBudgetV1, StructuralMatchCandidate};
use quanta_index_lq_regex::{RegexErrorCode, RegexExecutor};

use crate::native_dsl::{
    structural_constraints_admit_chunk, verify_structural_path_regex_v1, verify_structural_regex_v1,
};
use crate::query_dispatcher::errors::structural_invalid_request;
use crate::query_dispatcher::routes::structural::buckets::{
    StructuralCandidateBuckets, normalize_structural_match_bucket_budgeted,
    reserve_structural_bucket,
};
use crate::readiness::StructuralAuthorityState;

pub(super) fn compile_structural_filter_regex(
    filter_name: &str,
    pattern: &str,
    budget: &RequestBudgetV1,
) -> Result<RegexExecutor, CoreError> {
    crate::native_dsl::compile_structural_regex_admitted_v1(pattern, budget)?.map_err(|err| {
        let detail = format!("{filter_name} filter pattern failed to compile as regex: {err}");
        match err.code {
            RegexErrorCode::ParseFail | RegexErrorCode::ForbiddenSyntax => {
                structural_invalid_request(detail)
            }
            RegexErrorCode::PlanLimitExceeded => CoreError::Typed {
                code: SearchPlaneErrorCodeV2::LexRegexPlanLimitExceeded,
                message: format!("structural: {detail}"),
            },
            RegexErrorCode::RegexPrefilterUnusable => CoreError::Typed {
                code: SearchPlaneErrorCodeV2::LexRegexRegexPrefilterUnusable,
                message: format!("structural: {detail}"),
            },
            RegexErrorCode::QueryTimeout => CoreError::Typed {
                code: SearchPlaneErrorCodeV2::LexRegexQueryTimeout,
                message: format!("structural: {detail}"),
            },
            RegexErrorCode::Interrupted => CoreError::Typed {
                code: SearchPlaneErrorCodeV2::LexRegexInterrupted,
                message: format!("structural: {detail}"),
            },
            RegexErrorCode::ExecutionInternal => CoreError::Typed {
                code: SearchPlaneErrorCodeV2::LexRegexExecutionInternal,
                message: format!("structural: {detail}"),
            },
        }
    })
}

struct CompiledFileFilter {
    scope: LqFileScope,
    executor: RegexExecutor,
}

fn compile_file_filters(
    filters: &[StructuralExecutableFilter],
    budget: &RequestBudgetV1,
) -> Result<Vec<CompiledFileFilter>, CoreError> {
    filters
        .iter()
        .filter_map(|filter| match filter {
            StructuralExecutableFilter::FileRegex { pattern, scope } => Some((pattern, scope)),
            StructuralExecutableFilter::RepoRegexNoRev { .. } => None,
        })
        .map(|(pattern, scope)| {
            Ok(CompiledFileFilter {
                scope: *scope,
                executor: compile_structural_filter_regex("file", pattern, budget)?,
            })
        })
        .collect()
}

fn compile_repo_filters(
    filters: &[StructuralExecutableFilter],
    budget: &RequestBudgetV1,
) -> Result<Vec<RegexExecutor>, CoreError> {
    filters
        .iter()
        .filter_map(|filter| match filter {
            StructuralExecutableFilter::RepoRegexNoRev { pattern } => Some(pattern),
            StructuralExecutableFilter::FileRegex { .. } => None,
        })
        .map(|pattern| compile_structural_filter_regex("repo", pattern, budget))
        .collect()
}

fn chunk_matches_structural_filters(
    chunk: &ChunkRecord,
    filters: &[CompiledFileFilter],
    budget: &RequestBudgetV1,
) -> Result<bool, CoreError> {
    for filter in filters {
        budget.checkpoint("structural:universe-filter")?;
        let matched = verify_structural_path_regex_v1(
            filter.scope,
            &filter.executor,
            chunk.repo_relative_path.as_str(),
            budget,
        )?;
        budget.checkpoint("structural:universe-filter-complete")?;
        if !matched {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(super) fn build_pinned_structural_universe(
    pin: &GenerationPin,
    structural_state: &StructuralAuthorityState,
    requested_lang: Option<&str>,
    filters: &[StructuralExecutableFilter],
    constraints: Option<&QueryConstraintSetV1>,
    budget: &RequestBudgetV1,
) -> Result<StructuralCandidateBuckets, CoreError> {
    // Validate all filters before any repo mismatch or empty candidate set can
    // short circuit and turn an invalid request into a successful empty result.
    let repo_filters = compile_repo_filters(filters, budget)?;
    let file_filters = compile_file_filters(filters, budget)?;
    budget.checkpoint("structural:universe-start")?;
    for executor in &repo_filters {
        budget.checkpoint("structural:universe-repo-filter")?;
        let matched = verify_structural_regex_v1(executor, pin.repo_id.as_str(), budget)?;
        budget.checkpoint("structural:universe-repo-filter-complete")?;
        if !matched {
            return Ok(StructuralCandidateBuckets::new());
        }
    }
    // Every eligible chunk verifies against the same executor and its byte-match semantics.
    let mut buckets = StructuralCandidateBuckets::new();
    for (chunk_id, chunk) in structural_state.chunks() {
        budget.checkpoint("structural:universe-candidate")?;
        if let Some(lang) = requested_lang
            && chunk.language.as_str() != lang
        {
            continue;
        }
        if constraints
            .is_some_and(|constraints| !structural_constraints_admit_chunk(constraints, chunk))
            || !chunk_matches_structural_filters(chunk, &file_filters, budget)?
        {
            continue;
        }
        reserve_structural_bucket(budget, chunk_id.as_str().len())?;
        budget.reserve_structural_rows_v1::<StructuralMatchCandidate>(
            1,
            Some(chunk_id.as_str().len()),
            "structural:universe-candidate",
        )?;
        let candidate_id = chunk_id.as_str().to_string();
        buckets
            .entry(candidate_id.clone())
            .or_default()
            .push(StructuralMatchCandidate {
                candidate_id,
                pattern_start_byte: 0,
                pattern_end_byte: chunk.end_byte.checked_sub(chunk.start_byte).ok_or_else(
                    || {
                        CoreError::InvalidContract(
                            "Structural universe chunk carries a reversed byte span".into(),
                        )
                    },
                )?,
                bindings: Vec::new(),
            });
        #[cfg(test)]
        crate::test_runtime_barriers::structural_universe_candidate_collected(budget);
    }
    for bucket in buckets.values_mut() {
        budget.checkpoint("structural:universe-normalize")?;
        normalize_structural_match_bucket_budgeted(bucket, budget)?;
    }
    budget.checkpoint("structural:universe-complete")?;
    Ok(buckets)
}

#[cfg(test)]
mod tests {
    use crate::readiness::StructuralAuthorityState;
    use quanta_index_contract::{
        GenerationPin, LqFileScope, ManifestGeneration, RepoId, RevisionId, SearchPlaneErrorCodeV2,
    };
    use quanta_index_core::{
        CoreError, RequestBudgetV1, StructuralRequestAdmissionV1,
        domains::structural::StructuralExecutableFilter,
    };

    use super::{build_pinned_structural_universe, compile_structural_filter_regex};

    #[test]
    fn structural_filter_regex_preserves_resource_vs_syntax_errors() {
        let huge = r"[\x{80}-\x{10FFFF}]{20000}";
        let bare = RequestBudgetV1::unbounded();
        let admission = StructuralRequestAdmissionV1::direct(&bare, 4 << 20, 32 << 20)
            .expect("structural fixture admission");
        for name in ["repo", "file"] {
            let resource = compile_structural_filter_regex(name, huge, admission.request());
            assert!(matches!(
                resource,
                Err(CoreError::Typed {
                    code: SearchPlaneErrorCodeV2::LexRegexPlanLimitExceeded,
                    ..
                })
            ));
            let syntax = compile_structural_filter_regex(name, "[", admission.request());
            assert!(matches!(
                syntax,
                Err(CoreError::Typed {
                    code: SearchPlaneErrorCodeV2::StrInvalidRequest,
                    ..
                })
            ));
        }
    }

    #[test]
    fn invalid_file_filter_is_rejected_even_when_repo_misses_empty_universe() {
        let pin = GenerationPin::new(
            RepoId::new("repo".to_owned()).expect("static repo ID"),
            RevisionId::new("rev".to_owned()).expect("static revision ID"),
            ManifestGeneration::new(1),
        );
        let state = StructuralAuthorityState::default();
        for (pattern, expected) in [
            ("[".to_owned(), SearchPlaneErrorCodeV2::StrInvalidRequest),
            (
                "x".repeat(65_537),
                SearchPlaneErrorCodeV2::LexRegexPlanLimitExceeded,
            ),
        ] {
            let filters = [
                StructuralExecutableFilter::RepoRegexNoRev {
                    pattern: "^another-repo$".to_owned(),
                },
                StructuralExecutableFilter::FileRegex {
                    pattern,
                    scope: LqFileScope::PathOnly,
                },
            ];
            let bare = RequestBudgetV1::unbounded();
            let admission = StructuralRequestAdmissionV1::direct(&bare, 4 << 20, 32 << 20)
                .expect("structural fixture admission");
            assert!(matches!(
                build_pinned_structural_universe(&pin, &state, None, &filters, None, admission.request()),
                Err(CoreError::Typed { code, .. }) if code == expected
            ));
        }
    }

    #[test]
    fn cancelled_universe_returns_typed_interruption_for_empty_state() {
        let pin = GenerationPin::new(
            RepoId::new("repo".to_owned()).expect("static repo ID"),
            RevisionId::new("rev".to_owned()).expect("static revision ID"),
            ManifestGeneration::new(1),
        );
        let budget = RequestBudgetV1::unbounded();
        budget.cancel_handle().cancel();
        assert!(matches!(
            build_pinned_structural_universe(
                &pin,
                &StructuralAuthorityState::default(),
                None,
                &[],
                None,
                &budget,
            ),
            Err(CoreError::Typed {
                code: SearchPlaneErrorCodeV2::RequestCancelled,
                ..
            })
        ));
    }
}
