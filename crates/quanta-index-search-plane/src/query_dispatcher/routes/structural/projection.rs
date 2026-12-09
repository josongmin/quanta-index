//! Projection of the selected structural match buckets into contract
//! candidates.

use quanta_index_core::request_budget::STRUCTURAL_RESOURCE_LIMIT_CODE;
use quanta_index_core::{
    CoreError, RequestBudgetV1, StructuralMatchBinding, StructuralMatchCandidate,
};

use crate::query_dispatcher::routes::structural::buckets::{
    StructuralCandidateBuckets, compare_structural_match_candidates,
};

fn preallocate_structural_rows<T>(
    budget: &RequestBudgetV1,
    count: usize,
    stage: &'static str,
) -> Result<Vec<T>, CoreError> {
    budget.reserve_structural_rows_v1::<T>(count, Some(0), stage)?;
    let mut rows = Vec::new();
    rows.try_reserve_exact(count)
        .map_err(|_error| CoreError::Typed {
            code: STRUCTURAL_RESOURCE_LIMIT_CODE,
            message: format!("structural: allocation unavailable at {stage}"),
        })?;
    let quoted_capacity = count.checked_mul(4).ok_or_else(|| CoreError::Typed {
        code: STRUCTURAL_RESOURCE_LIMIT_CODE,
        message: format!("structural: allocation quote overflow at {stage}"),
    })?;
    if rows.capacity() < count || rows.capacity() > quoted_capacity {
        return Err(CoreError::Typed {
            code: STRUCTURAL_RESOURCE_LIMIT_CODE,
            message: format!("structural: allocation exceeds reserved capacity at {stage}"),
        });
    }
    Ok(rows)
}

/// Project the buckets of `keys` — the page, in order — into rows,
/// taking each bucket out of the match set; one row per candidate, its
/// canonical (smallest) match.
///
/// A key without a bucket cannot come from the page selection over this
/// match set and is refused rather than skipped.
pub(super) fn project_structural_page(
    candidates: &mut StructuralCandidateBuckets,
    keys: &[String],
    budget: &RequestBudgetV1,
) -> Result<Vec<StructuralMatchCandidate>, CoreError> {
    let mut results = preallocate_structural_rows::<StructuralMatchCandidate>(
        budget,
        keys.len(),
        "structural:page-matches",
    )?;
    for candidate_id in keys {
        budget.checkpoint("structural:project-candidate")?;
        let missing = || {
            CoreError::Storage(format!(
                "structural: selected candidate `{candidate_id}` vanished from the match set"
            ))
        };
        let mut matches = candidates
            .remove(candidate_id)
            .ok_or_else(&missing)?
            .into_iter();
        let mut best = matches.next().ok_or_else(missing)?;
        for candidate in matches {
            budget.checkpoint("structural:project-match")?;
            budget.charge_structural_work_v1(
                u64::try_from(candidate.bindings.len().min(best.bindings.len()))
                    .unwrap_or(u64::MAX),
                "structural:project-binding-comparison",
            )?;
            if compare_structural_match_candidates(&candidate, &best).is_lt() {
                best = candidate;
            }
        }
        results.push(best);
    }
    Ok(results)
}

pub(super) fn project_structural_query_candidate(
    candidate: StructuralMatchCandidate,
    budget: &RequestBudgetV1,
    stage: &'static str,
) -> Result<quanta_index_contract::StructuralCandidate, CoreError> {
    let mut bindings = preallocate_structural_rows::<quanta_index_contract::StructuralBinding>(
        budget,
        candidate.bindings.len(),
        stage,
    )?;
    for binding in candidate.bindings {
        budget.checkpoint(stage)?;
        bindings.push(project_structural_query_binding(binding));
    }
    Ok(quanta_index_contract::StructuralCandidate {
        candidate_id: candidate.candidate_id,
        bindings,
    })
}

/// Fund the final contract vectors before a response can carry Exact or a
/// continuation. Native projection reserves its separate wire row shape.
pub(super) fn project_structural_contract_page(
    candidates: Vec<StructuralMatchCandidate>,
    budget: &RequestBudgetV1,
) -> Result<Vec<quanta_index_contract::StructuralCandidate>, CoreError> {
    let mut results = preallocate_structural_rows::<quanta_index_contract::StructuralCandidate>(
        budget,
        candidates.len(),
        "structural:contract-results",
    )?;
    for candidate in candidates {
        budget.checkpoint("structural:contract-candidate")?;
        results.push(project_structural_query_candidate(
            candidate,
            budget,
            "structural:contract-bindings",
        )?);
    }
    budget.checkpoint("structural:contract-complete")?;
    Ok(results)
}

fn project_structural_query_binding(
    binding: StructuralMatchBinding,
) -> quanta_index_contract::StructuralBinding {
    quanta_index_contract::StructuralBinding {
        metavariable: binding.metavariable,
        start_byte: binding.start_byte,
        end_byte: binding.end_byte,
        start_line: binding.start_line,
        end_line: binding.end_line,
    }
}

#[cfg(test)]
mod contract_budget_tests {
    use quanta_index_core::request_budget::{
        STRUCTURAL_RESOURCE_LIMIT_CODE, StructuralRequestAdmissionV1,
    };
    use quanta_index_core::{
        CoreError, RequestBudgetV1, StructuralMatchBinding, StructuralMatchCandidate,
    };

    use super::project_structural_contract_page;

    #[test]
    fn contract_binding_allocation_refuses_before_exact_response() {
        let bare = RequestBudgetV1::unbounded();
        let admission =
            StructuralRequestAdmissionV1::direct(&bare, 1024, 1024).expect("direct admission");
        let candidate = StructuralMatchCandidate {
            candidate_id: "candidate".into(),
            pattern_start_byte: 0,
            pattern_end_byte: 1,
            bindings: (0..16)
                .map(|_| StructuralMatchBinding {
                    metavariable: "x".into(),
                    start_byte: 0,
                    end_byte: 1,
                    start_line: 1,
                    end_line: 1,
                })
                .collect(),
        };
        assert!(matches!(
            project_structural_contract_page(vec![candidate], admission.request()),
            Err(CoreError::Typed { code: STRUCTURAL_RESOURCE_LIMIT_CODE, message })
                if message.contains("structural:contract-bindings")
        ));
    }
}

pub(super) fn project_native_structural_page(
    candidates: Vec<StructuralMatchCandidate>,
    state: &crate::readiness::StructuralAuthorityState,
    pin: &quanta_index_contract::GenerationPin,
    budget: &RequestBudgetV1,
) -> Result<Vec<quanta_index_contract::native_protocol::NativeDslStructuralHitV1>, CoreError> {
    let mut results =
        preallocate_structural_rows(budget, candidates.len(), "structural:native-results")?;
    for candidate in candidates {
        budget.checkpoint("structural:native-candidate")?;
        results.push(project_native_structural_hit(
            candidate, state, pin, budget,
        )?);
    }
    budget.checkpoint("structural:native-projection-complete")?;
    Ok(results)
}

/// Preserve the match extent even when the pattern has no capture. Both the
/// public match extent and its capture offsets refer to the authenticated file.
fn project_native_structural_hit(
    mut candidate: StructuralMatchCandidate,
    state: &crate::readiness::StructuralAuthorityState,
    pin: &quanta_index_contract::GenerationPin,
    budget: &RequestBudgetV1,
) -> Result<quanta_index_contract::native_protocol::NativeDslStructuralHitV1, CoreError> {
    use quanta_index_contract::native_protocol::{NativeDslMatchRangeV1, NativeDslStructuralHitV1};
    let chunk = state
        .chunks()
        .get(candidate.candidate_id.as_str())
        .ok_or_else(|| {
            CoreError::Storage("Native Structural match lost its Source chunk".into())
        })?;
    let source_repo = chunk.searchable_repo_id(&pin.repo_id);
    let metadata = chunk.structural.as_ref();
    budget.reserve_structural_memory_v1(
        chunk
            .repo_relative_path
            .as_str()
            .len()
            .checked_add(source_repo.as_str().len())
            .and_then(|bytes| {
                bytes.checked_add(metadata.map_or(0, |data| data.structural_pattern_kind.len()))
            })
            .and_then(|bytes| {
                bytes.checked_add(metadata.map_or(0, |data| data.structural_matched_node.len()))
            }),
        "structural:native-hit",
    )?;
    let invalid = || CoreError::Storage("Native Structural span exceeds its Source chunk".into());
    let absolute = |offset: u32| {
        chunk
            .start_byte
            .checked_add(offset)
            .filter(|value| *value <= chunk.end_byte)
            .ok_or_else(invalid)
    };
    let line_at = |offset: u32| {
        budget.charge_structural_work_v1(
            u64::from(offset.div_ceil(1024)),
            "structural:native-line-scan",
        )?;
        let prefix = chunk
            .text
            .as_bytes()
            .get(..offset as usize)
            .ok_or_else(invalid)?;
        let breaks = u32::try_from(prefix.iter().filter(|&&byte| byte == b'\n').count())
            .map_err(|_| invalid())?;
        chunk.start_line.checked_add(breaks).ok_or_else(invalid)
    };
    let match_range = NativeDslMatchRangeV1 {
        byte_start: absolute(candidate.pattern_start_byte)?,
        byte_end: absolute(candidate.pattern_end_byte)?,
        line_start: line_at(candidate.pattern_start_byte)?,
        line_end: line_at(candidate.pattern_end_byte.saturating_sub(1))?,
    };
    for binding in &mut candidate.bindings {
        budget.checkpoint("structural:native-binding")?;
        binding.start_byte = absolute(binding.start_byte)?;
        binding.end_byte = absolute(binding.end_byte)?;
    }
    Ok(NativeDslStructuralHitV1 {
        candidate: project_structural_query_candidate(
            candidate,
            budget,
            "structural:native-bindings",
        )?,
        match_range,
        source_repo_id: source_repo.clone(),
        path: chunk.repo_relative_path.clone(),
        pattern_kind: chunk
            .structural
            .as_ref()
            .map(|data| data.structural_pattern_kind.to_string()),
        matched_node: chunk
            .structural
            .as_ref()
            .map(|data| data.structural_matched_node.to_string()),
    })
}
