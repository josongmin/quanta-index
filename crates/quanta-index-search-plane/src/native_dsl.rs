//! Evaluation over the Native producer's authenticated, retained chunk universe.

use quanta_index_contract::{
    AuxEpochV1, ChunkRecord, GenerationPin, LqFileScope, ManifestGeneration,
    PrivateProductCatalogRowsV1, QueryConstraintSetV1, QueryResultWindowV1, RepoId, RevisionId,
    RuntimeMetadataCursorV1,
    native_protocol::{
        NativeDslFileV1, NativeDslQueryV1, NativeDslRuntimeCatalogV1, NativeDslRuntimeHitV1,
    },
};
use quanta_index_core::{CoreError, RequestBudgetV1, STRUCTURAL_RESOURCE_LIMIT_CODE};

use crate::{
    auxiliary_authority::runtime_catalog_transition,
    query_dispatcher::routes::runtime_metadata::{
        RuntimeMetadataEpochs, ensure_runtime_snapshot_names_known, execute_runtime_metadata_query,
        validate_runtime_metadata_query,
    },
    readiness::{
        DirtyDocState, RuntimeMetadataState, StructuralAuthorityState,
        validate_product_catalog_keys_with_checkpoint,
        validate_runtime_catalog_keys_with_checkpoint,
    },
};

pub use crate::query_dispatcher::routes::structural::execute_native_structural_v1;
pub use crate::readiness::{
    enforce_runtime_catalog_epoch_v1, runtime_catalog_chunk_ids_v1,
    validate_runtime_catalog_keys_v1,
};

/// Reuse the regex owner's canonical plan, builder quote and retained heap
/// accounting. Syntax failures and request resource refusals stay distinct.
pub fn compile_structural_regex_admitted_v1(
    pattern: &str,
    budget: &RequestBudgetV1,
) -> Result<
    Result<quanta_index_lq_regex::RegexExecutor, quanta_index_lq_regex::RegexError>,
    CoreError,
> {
    use quanta_index_lq_regex::{
        MAX_NFA_STATES, RegexExecutor, engine_config, engine_construction_bytes,
    };

    if let Err(error) = RegexExecutor::validate_pattern_size(pattern) {
        return Ok(Err(error));
    }
    let parse_bytes = pattern
        .len()
        .checked_mul(8)
        .and_then(|bytes| bytes.checked_add(4))
        .and_then(|bytes| {
            bytes.checked_add(usize::try_from(MAX_NFA_STATES).ok()?.checked_mul(32)?)
        });
    let _parse = budget.lend_structural_scratch_v1(parse_bytes, "structural:regex-parse")?;
    budget.charge_structural_work_v1(
        u64::try_from(pattern.len()).unwrap_or(u64::MAX),
        "structural:regex-parse",
    )?;
    let plan = match RegexExecutor::prepare(pattern) {
        Ok(plan) => plan,
        Err(error) => return Ok(Err(error)),
    };
    budget.charge_structural_work_v1(plan.estimated_states(), "structural:regex-build")?;
    let _construction = budget.lend_structural_scratch_v1(
        engine_construction_bytes(&engine_config()),
        "structural:regex-build",
    )?;
    let executor = match RegexExecutor::compile_prepared(plan) {
        Ok(executor) => executor,
        Err(error) => return Ok(Err(error)),
    };
    budget.reserve_structural_memory_v1(
        executor
            .retained_bytes()
            .checked_add(size_of::<RegexExecutor>()),
        "structural:regex-retain",
    )?;
    Ok(Ok(executor))
}

/// Charge each actual regex call before invoking the shared executor.
pub fn verify_structural_regex_v1(
    executor: &quanta_index_lq_regex::RegexExecutor,
    text: &str,
    budget: &RequestBudgetV1,
) -> Result<bool, CoreError> {
    let units = u64::try_from(text.len().div_ceil(1024))
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    budget.charge_structural_work_v1(units, "structural:filter-regex")?;
    Ok(executor.verify(text.as_bytes()))
}

/// File filters match the requested path or file name using the same rules
/// in candidate-universe selection and the Structural producer.
pub fn verify_structural_path_regex_v1(
    scope: LqFileScope,
    executor: &quanta_index_lq_regex::RegexExecutor,
    path: &str,
    budget: &RequestBudgetV1,
) -> Result<bool, CoreError> {
    if scope != LqFileScope::NameOnly {
        let matched = verify_structural_regex_v1(executor, path, budget)?;
        if matched || scope == LqFileScope::PathOnly {
            return Ok(matched);
        }
    }
    let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
    verify_structural_regex_v1(executor, name, budget)
}

/// The Native loader checks file custody and the source bytes before calling
/// this method. Continue to use the Structural owner's tree/chunk validator.
pub fn add_native_dsl_file_v1(
    state: &mut StructuralAuthorityState,
    file: NativeDslFileV1,
    budget: &RequestBudgetV1,
) -> Result<(), CoreError> {
    charge_native_corpus_work(budget, "native-dsl:corpus-file")?;
    let mut authoritative_chunks = std::collections::BTreeMap::new();
    for chunk in &file.chunks {
        charge_native_corpus_work(budget, "native-dsl:corpus-chunk")?;
        let _previous = authoritative_chunks.insert(&chunk.chunk_id, &chunk.language);
    }
    for tree in &file.trees {
        charge_native_corpus_work(budget, "native-dsl:corpus-tree")?;
        if !authoritative_chunks
            .get(&tree.chunk_id)
            .is_some_and(|lang| *lang == &tree.record.lang)
        {
            return Err(CoreError::InvalidContract(
                "Native DSL parse tree belongs to another file or language".into(),
            ));
        }
    }
    drop(authoritative_chunks);
    for chunk in file.chunks {
        charge_native_corpus_work(budget, "native-dsl:corpus-chunk")?;
        let id = chunk.chunk_id.clone();
        if id.as_str().is_empty() || state.chunks().contains_key(&id) {
            return Err(CoreError::InvalidContract(
                "Native DSL chunk identity is empty or duplicated".into(),
            ));
        }
        state.restore_chunk(id, chunk);
    }
    for tree in file.trees {
        charge_native_corpus_work(budget, "native-dsl:corpus-tree")?;
        if state.parse_trees().contains_key(&tree.chunk_id) {
            return Err(CoreError::InvalidContract(
                "duplicate Native DSL parse tree".into(),
            ));
        }
        state.upsert_parse_tree(tree.chunk_id, tree.record)?;
    }
    Ok(())
}

fn charge_native_corpus_work(
    budget: &RequestBudgetV1,
    stage: &'static str,
) -> Result<(), CoreError> {
    if budget.has_structural_admission_v1() {
        budget.charge_structural_work_v1(1, stage)
    } else {
        budget.checkpoint(stage)
    }
}

pub fn restrict_native_structural_v1(
    state: &mut StructuralAuthorityState,
    constraints: &QueryConstraintSetV1,
    budget: &RequestBudgetV1,
) -> Result<(), CoreError> {
    if constraints.is_unconstrained() {
        return Ok(());
    }
    budget.checkpoint("native-dsl:structural-constraints")?;
    // Count without allocating or changing the cached candidate state. The
    // exclusion list borrows a temporary scratch grant only while it exists.
    let mut excluded_count = 0usize;
    let mut copied_bytes = 0usize;
    for (id, chunk) in state.chunks().iter() {
        charge_native_corpus_work(budget, "native-dsl:scope-scan")?;
        if !structural_constraints_admit_chunk(constraints, chunk) {
            excluded_count = excluded_count
                .checked_add(1)
                .ok_or_else(|| structural_scope_limit("native-dsl:scope-excluded-scratch"))?;
            copied_bytes = copied_bytes
                .checked_add(id.as_str().len())
                .ok_or_else(|| structural_scope_limit("native-dsl:scope-excluded-scratch"))?;
        }
    }
    if excluded_count == 0 {
        return Ok(());
    }
    let scratch_bytes = excluded_count
        .checked_mul(size_of::<quanta_index_contract::ChunkId>())
        .and_then(|bytes| bytes.checked_mul(4))
        .and_then(|bytes| bytes.checked_add(copied_bytes))
        .ok_or_else(|| structural_scope_limit("native-dsl:scope-excluded-scratch"))?;
    let _scratch =
        if budget.has_structural_admission_v1() {
            Some(budget.lend_structural_scratch_v1(
                Some(scratch_bytes),
                "native-dsl:scope-excluded-scratch",
            )?)
        } else {
            None
        };
    let mut excluded = Vec::new();
    excluded
        .try_reserve_exact(excluded_count)
        .map_err(|_error| structural_scope_limit("native-dsl:scope-excluded-scratch"))?;
    for (id, chunk) in state.chunks().iter() {
        charge_native_corpus_work(budget, "native-dsl:scope-collect")?;
        if !structural_constraints_admit_chunk(constraints, chunk) {
            excluded.push(id.clone());
        }
    }
    if budget.has_structural_admission_v1() {
        budget.charge_structural_work_v1(
            u64::try_from(excluded_count).unwrap_or(u64::MAX),
            "native-dsl:scope-remove",
        )?;
    }
    for id in excluded {
        budget.checkpoint("native-dsl:scope-remove")?;
        state.remove_parse_tree(&id);
        state.remove_chunk(&id);
    }
    Ok(())
}

fn structural_scope_limit(stage: &'static str) -> CoreError {
    CoreError::Typed {
        code: STRUCTURAL_RESOURCE_LIMIT_CODE,
        message: format!("structural: allocation unavailable at {stage}"),
    }
}

pub(crate) fn structural_constraints_admit_chunk(
    constraints: &QueryConstraintSetV1,
    chunk: &ChunkRecord,
) -> bool {
    (constraints.language_any_of.is_empty()
        || constraints.language_any_of.contains(&chunk.language))
        && constraints
            .repo_relative_path_exact
            .as_ref()
            .is_none_or(|path| path.as_str() == chunk.repo_relative_path.as_str())
}

pub fn validate_native_runtime_catalog_pin_v1(
    input: &NativeDslRuntimeCatalogV1,
    pin: &GenerationPin,
) -> Result<(), CoreError> {
    require_runtime_catalog_pin(
        &input.catalog.repo_id,
        &input.catalog.revision_id,
        input.catalog.generation,
        pin,
    )
}

pub fn validate_native_prepared_product_catalog_v1(
    rows: &PrivateProductCatalogRowsV1,
    pin: &GenerationPin,
    budget: &RequestBudgetV1,
) -> Result<(), CoreError> {
    require_runtime_catalog_pin(&rows.repo_id, &rows.revision_id, rows.generation, pin)?;
    let mut checkpoint = || budget.checkpoint("native-runtime-metadata:catalog");
    checkpoint()?;
    validate_product_catalog_keys_with_checkpoint(
        &rows.facet_entries,
        &rows.snapshot_entries,
        &rows.affected_entries,
        &rows.invalidated_by_entries,
        &mut checkpoint,
    )
}

fn require_runtime_catalog_pin(
    repository: &RepoId,
    revision: &RevisionId,
    generation: ManifestGeneration,
    pin: &GenerationPin,
) -> Result<(), CoreError> {
    if repository != &pin.repo_id
        || revision != &pin.revision_id
        || generation != pin.manifest_generation
    {
        return Err(CoreError::InvalidContract(
            "Native RuntimeMetadata catalog and chunk publication differ".into(),
        ));
    }
    Ok(())
}

/// Validate catalog keys under the Native request's publication budget.
pub fn validate_native_runtime_catalog_keys_v1(
    batch: &quanta_index_contract::RuntimeCatalogIngestBatch,
    budget: &RequestBudgetV1,
) -> Result<(), CoreError> {
    validate_runtime_catalog_keys_with_checkpoint(batch, || {
        budget.checkpoint("native-runtime-metadata:catalog")
    })
}

/// Resolve the catalog and dirty records against the authenticated chunk
/// generation. Publication and retained reads share these membership checks.
pub fn prepare_native_runtime_metadata_v1(
    state: &StructuralAuthorityState,
    input: &NativeDslRuntimeCatalogV1,
    pin: &GenerationPin,
    budget: &RequestBudgetV1,
) -> Result<RuntimeMetadataState, CoreError> {
    budget.checkpoint("native-runtime-metadata:prepare")?;
    validate_native_runtime_catalog_pin_v1(input, pin)?;
    // The Native read ticket owns the real cursor authority.
    let epoch = AuxEpochV1::GENESIS;
    let mut runtime = RuntimeMetadataState::default();
    for record in &input.dirty {
        budget.checkpoint("native-runtime-metadata:dirty")?;
        if record.wire_version != 1
            || !state.chunks().contains_key(&record.doc_id)
            || runtime.dirty_docs().contains_key(&record.doc_id)
        {
            return Err(CoreError::InvalidContract(
                "Native RuntimeMetadata dirty doc is foreign or duplicated".into(),
            ));
        }
        runtime.restore_dirty_doc(
            record.doc_id.clone(),
            DirtyDocState::new(record.applied_at_ms, record.payload_hash),
        );
    }
    let catalog = runtime_catalog_transition(Some(state), None, epoch, &input.catalog, || {
        budget.checkpoint("native-runtime-metadata:catalog")
    })?;
    runtime.apply_catalog_delta(&catalog);
    budget.checkpoint("native-runtime-metadata:catalog")?;
    Ok(runtime)
}

pub fn validate_native_runtime_dirty_v1(
    input: &NativeDslRuntimeCatalogV1,
    budget: &RequestBudgetV1,
) -> Result<(), CoreError> {
    let mut seen = std::collections::BTreeSet::new();
    for record in &input.dirty {
        budget.checkpoint("native-runtime-metadata:dirty")?;
        if record.wire_version != 1 || !seen.insert(&record.doc_id) {
            return Err(CoreError::InvalidContract(
                "Native RuntimeMetadata dirty doc is foreign or duplicated".into(),
            ));
        }
    }
    Ok(())
}

pub fn execute_native_runtime_metadata_v1(
    state: &StructuralAuthorityState,
    runtime: &RuntimeMetadataState,
    pin: &GenerationPin,
    query: &NativeDslQueryV1,
    budget: &RequestBudgetV1,
) -> Result<(Vec<NativeDslRuntimeHitV1>, QueryResultWindowV1), CoreError> {
    budget.checkpoint("native-runtime-metadata:prepare")?;
    let lowered = crate::lower_lexical_text_query(&query.text)?;
    validate_runtime_metadata_query(&lowered)?;
    ensure_runtime_snapshot_names_known(&lowered, runtime)?;
    let epoch = AuxEpochV1::GENESIS;
    let after = query.after.as_ref().map(|cursor| RuntimeMetadataCursorV1 {
        candidate_id: cursor.candidate_id.clone(),
        aux_epoch: epoch,
        universe_epoch: epoch,
    });
    let page = execute_runtime_metadata_query(
        pin,
        &lowered,
        runtime,
        state,
        RuntimeMetadataEpochs {
            runtime: epoch,
            universe: epoch,
        },
        query.text.top_k,
        after.as_ref(),
        |chunk| {
            budget.checkpoint("native-runtime-metadata:chunk")?;
            Ok(structural_constraints_admit_chunk(
                &query.text.constraints,
                chunk,
            ))
        },
    )?;
    let rows = page
        .results
        .into_iter()
        .map(|row| {
            // Runtime metadata rows are projected chunks, which always carry
            // their lines and text.
            let lines = row.lines.ok_or_else(|| {
                CoreError::InvalidContract(
                    "runtime metadata row carries no chunk lines".to_string(),
                )
            })?;
            let excerpt = row.excerpt.ok_or_else(|| {
                CoreError::InvalidContract(
                    "runtime metadata row carries no chunk excerpt".to_string(),
                )
            })?;
            Ok(NativeDslRuntimeHitV1 {
                candidate_id: row.candidate_id,
                source_repo_id: row.source_repo_id,
                path: row.repo_relative_path,
                start_line: lines.start_line,
                end_line: lines.end_line,
                snippet: excerpt.snippet,
            })
        })
        .collect::<Result<_, CoreError>>()?;
    Ok((rows, page.window))
}

#[cfg(test)]
mod structural_scope_budget_tests {
    use quanta_index_contract::{
        ChunkId, ChunkRecord, ExactRepoRelativePathV1, QueryConstraintSetV1, RepoRelativePath,
        lex::LanguageCode,
    };
    use quanta_index_core::{
        CoreError, RequestBudgetV1, STRUCTURAL_RESOURCE_LIMIT_CODE, StructuralRequestAdmissionV1,
    };

    use crate::readiness::StructuralAuthorityState;

    use super::restrict_native_structural_v1;

    fn excluded_scope_fixture(
        chunk_id: ChunkId,
    ) -> (StructuralAuthorityState, QueryConstraintSetV1) {
        let mut state = StructuralAuthorityState::default();
        let chunk = ChunkRecord {
            chunk_id,
            repo_relative_path: RepoRelativePath::new("src/excluded.rs"),
            language: LanguageCode::from_code_str("rust").expect("canonical language"),
            start_byte: 0,
            end_byte: 1,
            start_line: 1,
            end_line: 1,
            text: "x".into(),
            structural: None,
            parent_chunk_id: None,
            source_repo_id: None,
        };
        state.restore_chunk(chunk.chunk_id.clone(), chunk);
        let constraints = QueryConstraintSetV1::from_exact_repo_relative_path(
            ExactRepoRelativePathV1::new("src/other.rs").expect("canonical query path"),
        );
        (state, constraints)
    }

    #[test]
    fn scope_exclusion_consumes_work_before_removing_a_chunk() {
        let (mut state, constraints) = excluded_scope_fixture(ChunkId::new("excluded-chunk"));
        let bare = RequestBudgetV1::unbounded();
        let limited = StructuralRequestAdmissionV1::direct(&bare, 1, 1 << 20)
            .expect("bounded Structural admission");
        assert!(matches!(
            restrict_native_structural_v1(&mut state, &constraints, limited.request()),
            Err(CoreError::Typed {
                code: STRUCTURAL_RESOURCE_LIMIT_CODE,
                message,
            }) if message.contains("native-dsl:scope-collect")
        ));
        assert_eq!(state.chunks().len(), 1);

        let permitted =
            StructuralRequestAdmissionV1::direct(&RequestBudgetV1::unbounded(), 3, 1 << 20)
                .expect("sufficient Structural admission");
        restrict_native_structural_v1(&mut state, &constraints, permitted.request())
            .expect("bounded exclusion");
        assert!(state.chunks().is_empty());
    }

    #[test]
    fn scope_exclusion_refuses_unfunded_ids_before_removing_a_chunk() {
        let chunk_id = ChunkId::new("x".repeat(8 * 1024));
        let (mut state, constraints) = excluded_scope_fixture(chunk_id.clone());
        let bare = RequestBudgetV1::unbounded();
        let limited = StructuralRequestAdmissionV1::direct(&bare, 3, 4 * 1024)
            .expect("budget for the admission but not the exclusion list");
        assert!(matches!(
            restrict_native_structural_v1(&mut state, &constraints, limited.request()),
            Err(CoreError::Typed {
                code: STRUCTURAL_RESOURCE_LIMIT_CODE,
                message,
            }) if message.contains("native-dsl:scope-excluded-scratch")
        ));
        assert!(state.chunks().contains_key(&chunk_id));

        drop(limited);
        let permitted = StructuralRequestAdmissionV1::direct(&bare, 3, 64 * 1024)
            .expect("the refusal releases the original admission");
        restrict_native_structural_v1(&mut state, &constraints, permitted.request())
            .expect("funded exclusion");
        assert!(state.chunks().is_empty());
    }
}
