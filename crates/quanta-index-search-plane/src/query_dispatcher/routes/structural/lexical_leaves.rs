//! Lexical sub-expression evaluation inside mixed structural boolean trees.

use quanta_index_contract::{
    ChunkRecord, GenerationPin, LQ_VERSION_TAG, LqExpr, LqLeaf, LqPatternType, LqQuery,
    SymbolCandidate,
};
use quanta_index_core::{
    CoreError, LexicalPolicy, LexicalSearcher, RequestBudgetV1, StructuralMatchCandidate,
};

use crate::query_dispatcher::routes::structural::buckets::{
    StructuralCandidateBuckets, bucket_structural_matches,
    normalize_structural_match_bucket_budgeted, reserve_structural_bucket,
};
use crate::query_dispatcher::routes::structural::read::StructuralRead;
use crate::readiness::StructuralAuthorityState;

/// Evaluates the lexical leaves of a mixed structural tree on the lexical
/// handle the query's read view pinned.
///
/// Symbol projections read the same structural snapshot as the rest of
/// the query (QI-BB-020 W2).
pub(super) struct LexicalSubexprEvaluator<'a> {
    pub(super) searcher: &'a dyn LexicalSearcher,
    pub(super) read: StructuralRead<'a>,
    pub(super) query: &'a LqQuery,
    pub(super) budget: &'a RequestBudgetV1,
}

impl LexicalSubexprEvaluator<'_> {
    pub(super) fn evaluate(&self, expr: &LqExpr) -> Result<StructuralCandidateBuckets, CoreError> {
        let mut options = self.query.options.clone();
        if options.pattern_type == LqPatternType::Structural {
            options.pattern_type = LqPatternType::Standard;
        }
        let subquery = LqQuery {
            lq_version: LQ_VERSION_TAG,
            expr: expr.clone(),
            filters: self.query.filters.clone(),
            directives: self.query.directives.clone(),
            options,
            source_span: self.query.source_span,
        };
        LexicalPolicy::validate_query(&subquery)?;
        // Every lexical leaf of a structural expression is its own native
        // search; a boolean tree can hold many, so each one is a checkpoint.
        self.budget.checkpoint("structural:lexical-leaf")?;
        if symbol_name_predicate_leaf(expr) {
            let results = self.searcher.search_symbols_all(&subquery, self.budget)?;
            return symbol_hits_to_structural_buckets(
                results,
                self.read.pin,
                self.read.state,
                self.budget,
            );
        }
        let results = self.searcher.search_all(&subquery, self.budget)?;
        let mut candidates = Vec::new();
        self.budget
            .reserve_structural_rows_v1::<StructuralMatchCandidate>(
                results.len(),
                Some(0),
                "structural:lexical-rows",
            )?;
        for hit in results {
            self.budget.checkpoint("structural:lexical-hit")?;
            candidates.push(StructuralMatchCandidate {
                candidate_id: hit.candidate_id,
                pattern_start_byte: 0,
                pattern_end_byte: 0,
                bindings: Vec::new(),
            });
        }
        bucket_structural_matches(candidates, self.budget)
    }
}

fn symbol_name_predicate_leaf(expr: &LqExpr) -> bool {
    matches!(
        expr,
        LqExpr::Leaf(LqLeaf::Predicate { name, .. }) if name == "symbol.has.name"
    )
}

pub(crate) fn symbol_hits_to_structural_buckets(
    results: Vec<SymbolCandidate>,
    pin: &GenerationPin,
    structural_state: &StructuralAuthorityState,
    budget: &RequestBudgetV1,
) -> Result<StructuralCandidateBuckets, CoreError> {
    let mut buckets = StructuralCandidateBuckets::new();
    let comparisons_per_hit = u64::try_from(structural_state.chunks().len()).unwrap_or(u64::MAX);
    for hit in results {
        budget.checkpoint("structural:symbol-hit")?;
        if hit.repo_id != pin.repo_id
            || hit.revision_id != pin.revision_id
            || hit.manifest_generation != pin.manifest_generation
        {
            continue;
        }
        // Charge this hit's entire scan once, before a comparison or allocation.
        budget.charge_structural_work_v1(comparisons_per_hit, "structural:symbol-chunk-pairs")?;
        for (chunk_id, chunk) in structural_state.chunks() {
            if let Some(error) = budget.interrupted_at("structural:symbol-chunk-pair") {
                return Err(error);
            }
            if chunk.searchable_repo_id(&pin.repo_id) != &hit.source_repo_id
                || chunk.repo_relative_path != hit.repo_relative_path
                || !symbol_span_overlaps_chunk_lines(&hit, chunk)
            {
                continue;
            }
            let id = chunk_id.as_str();
            if !buckets.contains_key(id) {
                reserve_structural_bucket(budget, id.len())?;
            }
            budget.reserve_structural_rows_v1::<StructuralMatchCandidate>(
                1,
                Some(id.len()),
                "structural:symbol-match",
            )?;
            let candidate = StructuralMatchCandidate {
                candidate_id: id.to_owned(),
                pattern_start_byte: 0,
                pattern_end_byte: chunk.end_byte.checked_sub(chunk.start_byte).ok_or_else(
                    || {
                        CoreError::InvalidContract(
                            "Structural symbol chunk carries a reversed byte span".into(),
                        )
                    },
                )?,
                bindings: Vec::new(),
            };
            if let Some(bucket) = buckets.get_mut(id) {
                bucket.push(candidate);
            } else {
                let _prior = buckets.insert(id.to_owned(), vec![candidate]);
            }
        }
    }
    for bucket in buckets.values_mut() {
        normalize_structural_match_bucket_budgeted(bucket, budget)?;
    }
    budget.checkpoint("structural:symbol-projection-complete")?;
    Ok(buckets)
}

fn symbol_span_overlaps_chunk_lines(hit: &SymbolCandidate, chunk: &ChunkRecord) -> bool {
    let hit_start = hit.start_line.max(1);
    let hit_end = hit.end_line.max(hit_start);
    let chunk_start = chunk.start_line.max(1);
    let chunk_end = chunk.end_line.max(chunk_start);
    hit_start <= chunk_end && hit_end >= chunk_start
}
