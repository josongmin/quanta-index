//! Candidate-bucket algebra (union / intersect / subtract) and canonical
//! ordering for structural match candidates.

use std::collections::BTreeMap;

use quanta_index_core::{
    CoreError, RequestBudgetV1, StructuralMatchBinding, StructuralMatchCandidate,
};

pub(super) type StructuralCandidateBuckets = BTreeMap<String, Vec<StructuralMatchCandidate>>;

pub(super) fn reserve_structural_bucket(
    budget: &RequestBudgetV1,
    copied_key_bytes: usize,
) -> Result<(), CoreError> {
    // Cover a node split and both key/value carriers before a new entry.
    budget.reserve_structural_memory_v1(
        copied_key_bytes.checked_add(2048),
        "structural:bucket-entry",
    )
}

fn reserve_bindings_copy(
    budget: &RequestBudgetV1,
    bindings: &[StructuralMatchBinding],
    other_bytes: usize,
) -> Result<(), CoreError> {
    budget.charge_structural_work_v1(
        u64::try_from(bindings.len()).unwrap_or(u64::MAX),
        "structural:copy-bindings",
    )?;
    let bytes = bindings.iter().try_fold(other_bytes, |total, binding| {
        total.checked_add(binding.metavariable.len())
    });
    budget.reserve_structural_rows_v1::<StructuralMatchBinding>(
        bindings.len(),
        bytes,
        "structural:copy-bindings",
    )
}

fn sort_work(count: usize) -> u64 {
    let passes = u64::from(usize::BITS.saturating_sub(count.leading_zeros()));
    let rows = u64::try_from(count).unwrap_or(u64::MAX);
    rows.saturating_mul(passes).saturating_mul(4)
}

pub(super) fn structural_candidate_scope_ids(
    candidates: &StructuralCandidateBuckets,
    budget: &RequestBudgetV1,
) -> Result<Vec<String>, CoreError> {
    budget.checkpoint("structural:scope-start")?;
    candidates
        .keys()
        .map(|candidate_id| {
            budget.checkpoint("structural:scope-candidate")?;
            budget.reserve_structural_rows_v1::<String>(
                1,
                Some(candidate_id.len()),
                "structural:scope-candidate",
            )?;
            Ok(candidate_id.clone())
        })
        .collect()
}

pub(super) fn clone_structural_buckets(
    candidates: &StructuralCandidateBuckets,
    budget: &RequestBudgetV1,
) -> Result<StructuralCandidateBuckets, CoreError> {
    budget.checkpoint("structural:clone-start")?;
    let mut cloned = StructuralCandidateBuckets::new();
    for (candidate_id, matches) in candidates {
        budget.checkpoint("structural:clone-candidate")?;
        reserve_structural_bucket(budget, candidate_id.len())?;
        budget.reserve_structural_rows_v1::<StructuralMatchCandidate>(
            matches.len(),
            Some(0),
            "structural:clone-matches",
        )?;
        let mut copied = Vec::with_capacity(matches.len());
        for candidate in matches {
            budget.checkpoint("structural:clone-match")?;
            reserve_bindings_copy(budget, &candidate.bindings, candidate.candidate_id.len())?;
            copied.push(candidate.clone());
        }
        let _prior = cloned.insert(candidate_id.clone(), copied);
    }
    Ok(cloned)
}

pub(super) fn bucket_structural_matches(
    candidates: Vec<StructuralMatchCandidate>,
    budget: &RequestBudgetV1,
) -> Result<StructuralCandidateBuckets, CoreError> {
    budget.checkpoint("structural:bucket-start")?;
    let mut buckets = StructuralCandidateBuckets::new();
    for candidate in candidates {
        budget.checkpoint("structural:bucket-candidate")?;
        if !buckets.contains_key(&candidate.candidate_id) {
            reserve_structural_bucket(budget, 0)?;
        }
        budget.reserve_structural_rows_v1::<StructuralMatchCandidate>(
            1,
            Some(candidate.candidate_id.len()),
            "structural:bucket-candidate",
        )?;
        buckets
            .entry(candidate.candidate_id.clone())
            .or_default()
            .push(candidate);
    }
    for bucket in buckets.values_mut() {
        normalize_structural_match_bucket_budgeted(bucket, budget)?;
    }
    Ok(buckets)
}

pub(super) fn union_structural_buckets(
    mut left: StructuralCandidateBuckets,
    right: StructuralCandidateBuckets,
    budget: &RequestBudgetV1,
) -> Result<StructuralCandidateBuckets, CoreError> {
    budget.checkpoint("structural:union-start")?;
    for (candidate_id, mut matches) in right {
        budget.checkpoint("structural:union-candidate")?;
        if let Some(bucket) = left.get_mut(&candidate_id) {
            budget.reserve_structural_rows_v1::<StructuralMatchCandidate>(
                matches.len(),
                Some(0),
                "structural:union-candidate",
            )?;
            bucket.append(&mut matches);
        } else {
            reserve_structural_bucket(budget, 0)?;
            let _prior = left.insert(candidate_id, matches);
        }
    }
    for bucket in left.values_mut() {
        normalize_structural_match_bucket_budgeted(bucket, budget)?;
    }
    Ok(left)
}

pub(super) fn intersect_structural_buckets(
    left: &StructuralCandidateBuckets,
    right: &StructuralCandidateBuckets,
    budget: &RequestBudgetV1,
) -> Result<StructuralCandidateBuckets, CoreError> {
    budget.checkpoint("structural:intersect-start")?;
    let mut merged = StructuralCandidateBuckets::new();
    for (candidate_id, left_matches) in left {
        budget.checkpoint("structural:intersect-candidate")?;
        let Some(right_matches) = right.get(candidate_id) else {
            continue;
        };
        let mut left_is_identity = true;
        for candidate in left_matches {
            budget.checkpoint("structural:intersect-match")?;
            if !candidate.bindings.is_empty() {
                left_is_identity = false;
                break;
            }
        }
        let combined = if left_is_identity {
            budget.reserve_structural_rows_v1::<StructuralMatchCandidate>(
                1,
                Some(0),
                "structural:identity-output",
            )?;
            vec![merge_structural_identity_matches(
                candidate_id,
                right_matches,
                budget,
            )?]
        } else {
            merge_structural_match_sets(candidate_id, left_matches, right_matches, budget)?
        };
        if !combined.is_empty() {
            reserve_structural_bucket(budget, candidate_id.len())?;
            let _prior = merged.insert(candidate_id.clone(), combined);
        }
    }
    Ok(merged)
}

pub(super) fn subtract_structural_buckets(
    base: &StructuralCandidateBuckets,
    blocked: &StructuralCandidateBuckets,
    budget: &RequestBudgetV1,
) -> Result<StructuralCandidateBuckets, CoreError> {
    budget.checkpoint("structural:subtract-start")?;
    let mut remaining = StructuralCandidateBuckets::new();
    for (candidate_id, base_matches) in base {
        budget.checkpoint("structural:subtract-candidate")?;
        let mut next_matches = Vec::new();
        for candidate in base_matches {
            budget.checkpoint("structural:subtract-match")?;
            let mut excluded = false;
            if let Some(blocked_matches) = blocked.get(candidate_id) {
                for blocked_candidate in blocked_matches {
                    budget.checkpoint("structural:subtract-comparison")?;
                    if structural_match_candidates_consistent(candidate, blocked_candidate, budget)?
                    {
                        excluded = true;
                        break;
                    }
                }
            }
            if !excluded {
                reserve_bindings_copy(budget, &candidate.bindings, candidate.candidate_id.len())?;
                budget.reserve_structural_rows_v1::<StructuralMatchCandidate>(
                    1,
                    Some(0),
                    "structural:subtract-output",
                )?;
                next_matches.push(candidate.clone());
            }
        }
        if !next_matches.is_empty() {
            reserve_structural_bucket(budget, candidate_id.len())?;
            let _prior = remaining.insert(candidate_id.clone(), next_matches);
        }
    }
    Ok(remaining)
}

fn merge_structural_identity_matches(
    candidate_id: &str,
    matches: &[StructuralMatchCandidate],
    budget: &RequestBudgetV1,
) -> Result<StructuralMatchCandidate, CoreError> {
    let mut bindings = Vec::new();
    let mut pattern_start_byte = matches
        .first()
        .map_or(0, |candidate| candidate.pattern_start_byte);
    let mut pattern_end_byte = matches
        .first()
        .map_or(0, |candidate| candidate.pattern_end_byte);
    for candidate in matches {
        budget.checkpoint("structural:identity-match")?;
        pattern_start_byte = pattern_start_byte.min(candidate.pattern_start_byte);
        pattern_end_byte = pattern_end_byte.min(candidate.pattern_end_byte);
        for binding in &candidate.bindings {
            budget.checkpoint("structural:identity-binding")?;
            budget.charge_structural_work_v1(
                u64::try_from(bindings.len()).unwrap_or(u64::MAX),
                "structural:identity-binding-dedup",
            )?;
            if !bindings.iter().any(|existing| existing == binding) {
                reserve_bindings_copy(budget, std::slice::from_ref(binding), 0)?;
                bindings.push(binding.clone());
            }
        }
    }
    budget.charge_structural_work_v1(sort_work(bindings.len()), "structural:identity-sort")?;
    bindings.sort_unstable_by(compare_structural_bindings);
    budget.reserve_structural_memory_v1(Some(candidate_id.len()), "structural:identity-key")?;
    Ok(StructuralMatchCandidate {
        candidate_id: candidate_id.to_string(),
        pattern_start_byte,
        pattern_end_byte,
        bindings,
    })
}

fn merge_structural_match_sets(
    candidate_id: &str,
    left: &[StructuralMatchCandidate],
    right: &[StructuralMatchCandidate],
    budget: &RequestBudgetV1,
) -> Result<Vec<StructuralMatchCandidate>, CoreError> {
    let mut merged = Vec::new();
    for left_candidate in left {
        budget.checkpoint("structural:merge-left")?;
        for right_candidate in right {
            budget.checkpoint("structural:merge-pair")?;
            if !structural_match_candidates_consistent(left_candidate, right_candidate, budget)? {
                continue;
            }
            reserve_bindings_copy(budget, &left_candidate.bindings, 0)?;
            let mut bindings = left_candidate.bindings.clone();
            for binding in &right_candidate.bindings {
                budget.checkpoint("structural:merge-binding")?;
                budget.charge_structural_work_v1(
                    u64::try_from(bindings.len()).unwrap_or(u64::MAX),
                    "structural:merge-binding-dedup",
                )?;
                if !bindings.iter().any(|existing| existing == binding) {
                    reserve_bindings_copy(budget, std::slice::from_ref(binding), 0)?;
                    bindings.push(binding.clone());
                }
            }
            budget.charge_structural_work_v1(
                sort_work(bindings.len()),
                "structural:merge-binding-sort",
            )?;
            bindings.sort_unstable_by(compare_structural_bindings);
            let (pattern_start_byte, pattern_end_byte) = std::cmp::min(
                (
                    left_candidate.pattern_start_byte,
                    left_candidate.pattern_end_byte,
                ),
                (
                    right_candidate.pattern_start_byte,
                    right_candidate.pattern_end_byte,
                ),
            );
            budget.reserve_structural_rows_v1::<StructuralMatchCandidate>(
                1,
                Some(candidate_id.len()),
                "structural:merge-output",
            )?;
            merged.push(StructuralMatchCandidate {
                candidate_id: candidate_id.to_string(),
                pattern_start_byte,
                pattern_end_byte,
                bindings,
            });
        }
    }
    normalize_structural_match_bucket_budgeted(&mut merged, budget)?;
    Ok(merged)
}

fn structural_match_candidates_consistent(
    left: &StructuralMatchCandidate,
    right: &StructuralMatchCandidate,
    budget: &RequestBudgetV1,
) -> Result<bool, CoreError> {
    for left_binding in &left.bindings {
        for right_binding in &right.bindings {
            budget.checkpoint("structural:binding-comparison")?;
            if left_binding.metavariable == right_binding.metavariable
                && !compare_structural_bindings(left_binding, right_binding).is_eq()
            {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

pub(super) fn normalize_structural_match_bucket_budgeted(
    bucket: &mut Vec<StructuralMatchCandidate>,
    budget: &RequestBudgetV1,
) -> Result<(), CoreError> {
    let mut widest_binding_list = 0usize;
    for candidate in bucket.iter_mut() {
        budget.checkpoint("structural:normalize-match")?;
        let bindings = candidate.bindings.len();
        widest_binding_list = widest_binding_list.max(bindings);
        budget.charge_structural_work_v1(sort_work(bindings), "structural:normalize-bindings")?;
        normalize_structural_match_candidate(candidate);
    }
    budget.checkpoint("structural:normalize-sort")?;
    let comparison_work = u64::try_from(widest_binding_list)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    budget.charge_structural_work_v1(
        sort_work(bucket.len()).saturating_mul(comparison_work),
        "structural:normalize-sort",
    )?;
    sort_and_deduplicate_structural_matches(bucket);
    budget.checkpoint("structural:normalize-complete")
}

fn sort_and_deduplicate_structural_matches(bucket: &mut Vec<StructuralMatchCandidate>) {
    bucket.sort_unstable_by(compare_structural_match_candidates);
    bucket.dedup_by(|left, right| {
        left.candidate_id == right.candidate_id
            && left.pattern_start_byte == right.pattern_start_byte
            && left.pattern_end_byte == right.pattern_end_byte
            && left.bindings == right.bindings
    });
}

fn normalize_structural_match_candidate(candidate: &mut StructuralMatchCandidate) {
    candidate
        .bindings
        .sort_unstable_by(compare_structural_bindings);
    candidate.bindings.dedup_by(|left, right| left == right);
}

pub(super) fn compare_structural_match_candidates(
    left: &StructuralMatchCandidate,
    right: &StructuralMatchCandidate,
) -> std::cmp::Ordering {
    left.pattern_start_byte
        .cmp(&right.pattern_start_byte)
        .then_with(|| left.pattern_end_byte.cmp(&right.pattern_end_byte))
        .then_with(|| compare_structural_binding_lists(&left.bindings, &right.bindings))
        .then_with(|| left.candidate_id.as_str().cmp(right.candidate_id.as_str()))
}

fn compare_structural_binding_lists(
    left: &[StructuralMatchBinding],
    right: &[StructuralMatchBinding],
) -> std::cmp::Ordering {
    for (left_binding, right_binding) in left.iter().zip(right.iter()) {
        let ordering = compare_structural_bindings(left_binding, right_binding);
        if !ordering.is_eq() {
            return ordering;
        }
    }
    left.len().cmp(&right.len())
}

fn compare_structural_bindings(
    left: &StructuralMatchBinding,
    right: &StructuralMatchBinding,
) -> std::cmp::Ordering {
    left.metavariable
        .as_str()
        .cmp(right.metavariable.as_str())
        .then_with(|| left.start_byte.cmp(&right.start_byte))
        .then_with(|| left.end_byte.cmp(&right.end_byte))
        .then_with(|| left.start_line.cmp(&right.start_line))
        .then_with(|| left.end_line.cmp(&right.end_line))
}

#[cfg(test)]
mod tests {
    use quanta_index_contract::SearchPlaneErrorCodeV2;
    use quanta_index_core::{
        CoreError, RequestBudgetV1, StructuralMatchCandidate, StructuralRequestAdmissionV1,
    };

    use super::{bucket_structural_matches, subtract_structural_buckets, union_structural_buckets};

    fn candidate(id: &str, start: u32) -> StructuralMatchCandidate {
        StructuralMatchCandidate {
            candidate_id: id.to_owned(),
            pattern_start_byte: start,
            pattern_end_byte: start + 1,
            bindings: Vec::new(),
        }
    }

    #[test]
    fn budgeted_bucket_algebra_preserves_ids_and_match_order() {
        let bare = RequestBudgetV1::unbounded();
        let admission = StructuralRequestAdmissionV1::direct(&bare, 4096, 1 << 20)
            .expect("structural fixture admission");
        let budget = admission.request();
        let left = bucket_structural_matches(
            vec![candidate("b", 3), candidate("a", 2), candidate("a", 1)],
            budget,
        )
        .expect("bucket left");
        let right =
            bucket_structural_matches(vec![candidate("a", 1)], budget).expect("bucket right");
        let merged = union_structural_buckets(left, right.clone(), budget).expect("union");
        assert_eq!(
            merged.keys().map(String::as_str).collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert_eq!(
            merged["a"]
                .iter()
                .map(|hit| hit.pattern_start_byte)
                .collect::<Vec<_>>(),
            [1, 2]
        );
        let remaining = subtract_structural_buckets(&merged, &right, budget).expect("subtract");
        assert_eq!(
            remaining.keys().map(String::as_str).collect::<Vec<_>>(),
            ["b"]
        );
    }

    #[test]
    fn cancelled_bucket_algebra_returns_request_cancelled() {
        let budget = RequestBudgetV1::unbounded();
        budget.cancel_handle().cancel();
        assert!(matches!(
            bucket_structural_matches(vec![candidate("a", 1)], &budget),
            Err(CoreError::Typed {
                code: SearchPlaneErrorCodeV2::RequestCancelled,
                ..
            })
        ));
    }
}
