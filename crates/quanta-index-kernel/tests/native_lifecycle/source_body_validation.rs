//! Source body validation is shared by SourceApply and Native Text execution.

use super::*;
use quanta_index_core::index::{
    MemoryLease, MemoryLeaseOwner, MemoryLifetime, MemoryScope, MemoryScopePort,
    SourceTextAdmission,
    ports::{CatalogCustodyMaintenancePort, OperationInspectAccess},
};
use quanta_index_kernel::{
    SourcePrecommitCandidateV1, SourcePrecommitLeaseV1, SourcePrecommitPortV1,
};
use quanta_index_lexical::native::{NativeTextIndex, TextRecipe};
use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicU64, Ordering},
};

const MEMORY_CAP: u64 = 64 * 1024 * 1024;

struct MemoryLedger(AtomicU64);

impl MemoryLeaseOwner for MemoryLedger {
    fn release(&self, bytes: u64) {
        let _previous = self.0.fetch_sub(bytes, Ordering::SeqCst);
    }
}

struct MemoryReservation(Arc<MemoryLedger>);

impl MemoryScopePort for MemoryReservation {
    fn reserve(&self, bytes: u64, _lifetime: MemoryLifetime) -> Result<MemoryLease, IndexError> {
        let _previous = self
            .0
            .0
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |live| {
                live.checked_add(bytes).filter(|next| *next <= MEMORY_CAP)
            })
            .map_err(|_live| IndexError::ResourceLimited)?;
        Ok(MemoryLease::new(bytes, self.0.clone()))
    }
}

pub(super) fn scoped_budget() -> WorkBudget {
    let mut work = budget();
    work.bind_memory_scope(Some(MemoryScope::new(Arc::new(MemoryReservation(
        Arc::new(MemoryLedger(AtomicU64::new(0))),
    )))));
    work
}

fn observed_kernel(
    root: &std::path::Path,
    text: bool,
) -> TestResult<(
    Kernel<SqliteCatalog>,
    Arc<FileObjectStore>,
    Arc<SqliteCatalog>,
    Arc<UpdateCostSpy>,
    InstanceSpec,
)> {
    observed_kernel_with_precommit(root, text, None)
}

fn observed_kernel_with_precommit(
    root: &std::path::Path,
    text: bool,
    precommit: Option<Arc<dyn SourcePrecommitPortV1>>,
) -> TestResult<(
    Kernel<SqliteCatalog>,
    Arc<FileObjectStore>,
    Arc<SqliteCatalog>,
    Arc<UpdateCostSpy>,
    InstanceSpec,
)> {
    let scratch = Arc::new(quanta_index_storage::FileScratchSpace::open_standalone(
        root.join("scratch"),
        16 * 1024 * 1024 * 1024,
    )?);
    let objects = Arc::new(FileObjectStore::open_with_scratch(
        root.join("native-objects"),
        scratch.clone(),
    )?);
    let spy = Arc::new(UpdateCostSpy::new_observing_reads(
        Arc::clone(&objects),
        true,
    ));
    let catalog = Arc::new(SqliteCatalog::open(root, Duration::from_millis(100))?);
    let recipe = TextRecipe::new(Digest([31; 32]));
    let text_spec = InstanceSpec {
        kind: IndexKind([28; 16]),
        policy: recipe.output_policy(),
        ..spec()
    };
    let mut registry = AdapterRegistry::new();
    if text {
        registry.register(
            AdapterDescriptor {
                kind: text_spec.kind,
                schema: text_spec.schema,
                format: text_spec.format,
            },
            NativeTextIndex::new(recipe),
            |delta| Ok(delta.clone()),
        )?;
    }
    let services = KernelServices::new(
        spy.clone(),
        spy.clone(),
        catalog.clone(),
        scratch,
        Duration::from_secs(30),
    )?;
    let services = match precommit {
        Some(port) => services.with_source_precommit_port(port),
        None => services,
    };
    Ok((
        Kernel::new(services, registry),
        objects,
        catalog,
        spy,
        text_spec,
    ))
}

#[test]
fn cold_native_text_bodies_are_authenticated_once_during_execute() -> TestResult {
    let directory = tempfile::tempdir()?;
    let (engine, objects, catalog, spy, text_spec) = observed_kernel(directory.path(), true)?;
    let genesis = engine.create_workspace(workspace(), 1, &mut budget())?;
    let configure = operation(1);
    let profile = engine.stage_profile(
        engine.begin_input(configure)?,
        &IndexProfile {
            instances: vec![text_spec],
        },
        &mut budget(),
    )?;
    let configured = published(block_on(engine.submit(
        UpdateRequest {
            operation: configure,
            expected_view: genesis,
            kind: UpdateKind::Reconfigure { profile },
        },
        &mut budget(),
    ))?)?;
    let ingress = engine.begin_input(operation(2))?;
    let admitted = SourceTextAdmission::Utf8 {
        policy: Digest([31; 32]),
    };
    let records = engine.stage_sources(
        ingress,
        vec![
            SourceInput {
                path: "alpha.rs".into(),
                bytes: b"alpha shared".to_vec(),
                text: admitted,
                language: None,
            },
            SourceInput {
                path: "beta.rs".into(),
                bytes: b"beta shared".to_vec(),
                text: admitted,
                language: None,
            },
        ],
        &mut budget(),
    )?;
    let bodies: Vec<_> = records
        .iter()
        .map(|reference| {
            let stored = objects.get(*reference, &mut budget())?;
            let record: SourceRecord = serde_json::from_slice(&stored.payload)?;
            Ok(record.bytes)
        })
        .collect::<TestResult<_>>()?;
    assert_ne!(bodies[0], bodies[1]);
    let update = request(
        &engine,
        &catalog,
        &objects,
        configured,
        source(&engine, configured)?,
        2,
        1,
        [owner(1), owner(2)]
            .into_iter()
            .zip(records)
            .map(|(owner, next)| OwnerMutation {
                owner,
                expected: None,
                next: Some(next),
            })
            .collect(),
    )?;
    spy.arm(source(&engine, configured)?.owners, Default::default())?;
    let published_view = published(block_on(engine.submit(update, &mut scoped_budget()))?)?;
    let _observation = spy.disarm()?;
    let state = spy
        .state
        .lock()
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    for body in bodies {
        let physical = state.physical_reads.get(&body).copied().unwrap_or(0);
        let retained = state.retained_reads.get(&body).copied().unwrap_or(0);
        assert_eq!(
            physical + retained,
            1,
            "body {body:?} was authenticated more than once"
        );
    }
    drop(state);
    assert_eq!(
        native_text_test_df(&engine, &objects, published_view, "shared")?,
        2
    );
    Ok(())
}

#[test]
fn no_text_member_still_validates_deferred_utf8_claim_before_publication() -> TestResult {
    for (body, claimed_length, invalid_utf8) in
        [(vec![0xff], 1_u64, true), (b"valid".to_vec(), 6_u64, false)]
    {
        let directory = tempfile::tempdir()?;
        let (engine, objects, catalog, spy, _text_spec) = observed_kernel(directory.path(), false)?;
        let genesis = engine.create_workspace(workspace(), 1, &mut budget())?;
        let original = source(&engine, genesis)?;
        let body_ref = objects.put(&body, &[], &mut budget())?.reference;
        let record = SourceRecord {
            path: "unindexed.rs".into(),
            bytes: body_ref,
            byte_len: claimed_length,
            text: SourceTextAdmission::Utf8 {
                policy: Digest([31; 32]),
            },
            source_repo_id: None,
            language: None,
        };
        let record_ref = objects
            .put(&serde_json::to_vec(&record)?, &[body_ref], &mut budget())?
            .reference;
        let update = request(
            &engine,
            &catalog,
            &objects,
            genesis,
            original,
            2,
            1,
            vec![OwnerMutation {
                owner: owner(1),
                expected: None,
                next: Some(record_ref),
            }],
        )?;
        spy.arm(original.owners, Default::default())?;
        let operation = update.operation;
        let result = block_on(engine.submit(update, &mut scoped_budget()))?;
        let _observation = spy.disarm()?;
        if invalid_utf8 {
            assert_eq!(
                result,
                SubmitOutcome::Terminal(OperationStatus::Refused(Refusal::InvalidInput))
            );
        } else {
            assert_eq!(result, SubmitOutcome::Unknown(operation));
        }
        let state = spy
            .state
            .lock()
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        assert!(
            state.physical_reads.get(&record_ref).copied().unwrap_or(0) > 0,
            "source apply was not reached"
        );
        assert!(
            state.single_map_stream.calls + state.multi_map_stream.calls > 0,
            "the attempt did not reach deferred validation after map construction"
        );
        drop(state);
        assert_eq!(source(&engine, genesis)?, original);
        assert_eq!(
            engine
                .pin_view(
                    ViewSelection::Latest {
                        workspace: workspace(),
                        epoch: 1,
                    },
                    &budget(),
                )?
                .view()
                .identity,
            genesis
        );
        if invalid_utf8 {
            let released = catalog.release_terminal_custody(operation, 256, &mut budget())?;
            assert!(released.released > 0);
            assert!(!released.has_more);
            let replay = catalog.release_terminal_custody(operation, 256, &mut budget())?;
            assert_eq!(replay.released, 0);
            assert!(!replay.has_more);
        }
    }
    Ok(())
}

#[test]
fn cancelled_deferred_body_validation_recovers_the_original_operation() -> TestResult {
    let directory = tempfile::tempdir()?;
    let (engine, objects, catalog, spy, _text_spec) = observed_kernel(directory.path(), false)?;
    let genesis = engine.create_workspace(workspace(), 1, &mut budget())?;
    let original = source(&engine, genesis)?;
    let mut sources = Vec::new();
    for (id, path, body) in [
        (1_u8, "first.rs", &b"first source body"[..]),
        (2_u8, "second.rs", &b"second source body"[..]),
    ] {
        let body_ref = objects.put(body, &[], &mut budget())?.reference;
        let record = SourceRecord {
            path: path.into(),
            bytes: body_ref,
            byte_len: u64::try_from(body.len())?,
            text: SourceTextAdmission::Utf8 {
                policy: Digest([31; 32]),
            },
            source_repo_id: None,
            language: None,
        };
        let record_ref = objects
            .put(&serde_json::to_vec(&record)?, &[body_ref], &mut budget())?
            .reference;
        sources.push((owner(id), body_ref, record_ref));
    }
    let update = request(
        &engine,
        &catalog,
        &objects,
        genesis,
        original,
        2,
        1,
        sources
            .iter()
            .map(|(owner, _, record)| OwnerMutation {
                owner: *owner,
                expected: None,
                next: Some(*record),
            })
            .collect(),
    )?;
    let operation = update.operation;
    let mut sorted_bodies = sources.iter().map(|(_, body, _)| *body).collect::<Vec<_>>();
    sorted_bodies.sort_unstable();
    assert_ne!(sorted_bodies[0], sorted_bodies[1]);

    spy.arm(original.owners, Default::default())?;
    spy.cancel_after_get(sorted_bodies[1])?;
    assert_eq!(
        block_on(engine.submit(update, &mut scoped_budget()))?,
        SubmitOutcome::Unknown(operation)
    );
    let _first_observation = spy.disarm()?;
    {
        let state = spy
            .state
            .lock()
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        assert!(state.single_map_stream.calls + state.multi_map_stream.calls > 0);
        for body in &sorted_bodies {
            assert!(
                state.physical_reads.get(body).copied().unwrap_or(0) > 0,
                "deferred validation did not read body {body:?}"
            );
        }
    }
    assert!(matches!(
        engine.status(
            operation,
            quanta_index_core::index::ports::OperationInspectAccess::Request(&budget())
        )?,
        OperationStatus::Pending(_)
    ));
    assert_eq!(source(&engine, genesis)?, original);
    assert_eq!(
        engine
            .pin_view(
                ViewSelection::Latest {
                    workspace: workspace(),
                    epoch: 1,
                },
                &budget(),
            )?
            .view()
            .identity,
        genesis
    );

    spy.arm(original.owners, Default::default())?;
    let published_view = published(block_on(engine.resume(operation, &mut scoped_budget()))?)?;
    let _second_observation = spy.disarm()?;
    {
        let state = spy
            .state
            .lock()
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        for body in &sorted_bodies {
            assert!(
                state.physical_reads.get(body).copied().unwrap_or(0) > 0,
                "recovery reused an earlier attempt's body proof for {body:?}"
            );
        }
    }
    let published_source = source(&engine, published_view)?;
    for (owner, _, record) in &sources {
        assert_eq!(
            objects.lookup_object(
                published_source.owners,
                &owner_map_key(*owner),
                &mut budget()
            )?,
            Some(*record)
        );
    }
    let released = catalog.release_terminal_custody(operation, 256, &mut budget())?;
    assert!(released.released > 0);
    assert!(!released.has_more);
    let replay = catalog.release_terminal_custody(operation, 256, &mut budget())?;
    assert_eq!(replay.released, 0);
    assert!(!replay.has_more);
    assert_eq!(
        block_on(engine.resume(operation, &mut budget()))?,
        SubmitOutcome::Terminal(OperationStatus::Published(published_view))
    );
    Ok(())
}

struct RejectSourcePrecommit {
    retain_pending_attempt: bool,
    candidates: Mutex<Vec<SourcePrecommitCandidateV1>>,
    acquires: AtomicU64,
    rechecks: Arc<AtomicU64>,
    released: Arc<AtomicU64>,
}

struct RejectSourceLease {
    rechecks: Arc<AtomicU64>,
    released: Arc<AtomicU64>,
}

impl Drop for RejectSourceLease {
    fn drop(&mut self) {
        let _previous = self.released.fetch_add(1, Ordering::SeqCst);
    }
}

impl SourcePrecommitLeaseV1 for RejectSourceLease {
    fn recheck(
        &self,
        candidate: &SourcePrecommitCandidateV1,
        request: &UpdateRequest,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        budget.checkpoint()?;
        let _previous = self.rechecks.fetch_add(1, Ordering::SeqCst);
        if candidate.attempt.operation != request.operation
            || candidate.prior_view != request.expected_view
            || candidate.input_context_digest
                != candidate
                    .next_source
                    .input_context_digest()
                    .map_err(|_| IndexError::DigestConflict)?
        {
            return Err(IndexError::DigestConflict);
        }
        Err(IndexError::SnapshotUnavailable)
    }
}

impl SourcePrecommitPortV1 for RejectSourcePrecommit {
    fn retain_pending_attempt_on_resume(&self) -> bool {
        self.retain_pending_attempt
    }

    fn acquire(
        &self,
        candidate: &SourcePrecommitCandidateV1,
        request: &UpdateRequest,
        budget: &mut WorkBudget,
    ) -> Result<Box<dyn SourcePrecommitLeaseV1>, IndexError> {
        budget.checkpoint()?;
        if candidate.attempt.operation != request.operation
            || candidate.prior_view != request.expected_view
        {
            return Err(IndexError::DigestConflict);
        }
        self.candidates
            .lock()
            .map_err(|_| IndexError::BackendViolation("precommit test lock poisoned".into()))?
            .push(*candidate);
        if self.acquires.fetch_add(1, Ordering::SeqCst) == 0 {
            return Err(IndexError::SnapshotUnavailable);
        }
        Ok(Box::new(RejectSourceLease {
            rechecks: Arc::clone(&self.rechecks),
            released: Arc::clone(&self.released),
        }))
    }
}

fn precommit_source_request(
    engine: &Kernel<SqliteCatalog>,
    objects: &FileObjectStore,
    catalog: &SqliteCatalog,
    genesis: ViewRef,
    prior_source: SourceCut,
) -> TestResult<UpdateRequest> {
    let body = b"precommit source body";
    let body_ref = objects.put(body, &[], &mut budget())?.reference;
    let record = SourceRecord {
        path: "precommit.rs".into(),
        bytes: body_ref,
        byte_len: u64::try_from(body.len())?,
        text: SourceTextAdmission::Utf8 {
            policy: Digest([31; 32]),
        },
        source_repo_id: None,
        language: None,
    };
    let record_ref = objects
        .put(&serde_json::to_vec(&record)?, &[body_ref], &mut budget())?
        .reference;
    request(
        engine,
        catalog,
        objects,
        genesis,
        prior_source,
        2,
        1,
        vec![OwnerMutation {
            owner: owner(1),
            expected: None,
            next: Some(record_ref),
        }],
    )
}

#[test]
fn unavailable_source_precommit_keeps_submit_and_resume_private() -> TestResult {
    let directory = tempfile::tempdir()?;
    let guard = Arc::new(RejectSourcePrecommit {
        retain_pending_attempt: false,
        candidates: Mutex::new(Vec::new()),
        acquires: AtomicU64::new(0),
        rechecks: Arc::new(AtomicU64::new(0)),
        released: Arc::new(AtomicU64::new(0)),
    });
    let port: Arc<dyn SourcePrecommitPortV1> = guard.clone();
    let (engine, objects, catalog, _spy, _text_spec) =
        observed_kernel_with_precommit(directory.path(), false, Some(port))?;
    let genesis = engine.create_workspace(workspace(), 1, &mut budget())?;
    let prior_source = source(&engine, genesis)?;
    let update = precommit_source_request(&engine, &objects, &catalog, genesis, prior_source)?;
    let operation = update.operation;
    let SubmitOutcome::Accepted(admitted) = block_on(engine.submit(update, &mut scoped_budget()))?
    else {
        return Err("protected Submit should admit without driving Source".into());
    };
    assert_eq!(admitted.operation, operation);
    assert_eq!(
        engine.status(operation, OperationInspectAccess::Request(&budget()))?,
        OperationStatus::Pending(admitted)
    );
    assert_eq!(guard.acquires.load(Ordering::SeqCst), 0);
    assert_eq!(
        block_on(engine.resume(operation, &mut scoped_budget()))?,
        SubmitOutcome::Unknown(operation)
    );
    assert_eq!(
        block_on(engine.resume(operation, &mut scoped_budget()))?,
        SubmitOutcome::Unknown(operation)
    );
    assert!(matches!(
        engine.status(operation, OperationInspectAccess::Request(&budget()))?,
        OperationStatus::Pending(_)
    ));
    let latest = engine
        .pin_view(
            ViewSelection::Latest {
                workspace: workspace(),
                epoch: 1,
            },
            &budget(),
        )?
        .view()
        .clone();
    assert_eq!(latest.identity, genesis);
    assert_eq!(latest.source, prior_source);
    assert_eq!(guard.acquires.load(Ordering::SeqCst), 2);
    assert_eq!(guard.rechecks.load(Ordering::SeqCst), 1);
    assert_eq!(guard.released.load(Ordering::SeqCst), 1);
    let candidates = guard
        .candidates
        .lock()
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    let [first, second] = candidates.as_slice() else {
        return Err("precommit candidate count differs from the two resumes".into());
    };
    assert_eq!(first.immutable_request, second.immutable_request);
    assert_eq!(first.attempt.operation, operation);
    assert_eq!(second.attempt.operation, operation);
    assert_ne!(first.attempt, admitted);
    assert_ne!(first.attempt, second.attempt);
    assert_eq!(first.declared_prior_source, prior_source);
    assert_eq!(second.pinned_prior_source, prior_source);
    assert_eq!(first.next_source, second.next_source);
    Ok(())
}

#[test]
fn protected_pending_source_cut_rejects_a_bootstrap_without_its_history_instance() -> TestResult {
    use quanta_index_contract::{AuxEpochV1, ManifestGeneration, RepoId, RevisionId};
    use quanta_index_core::index::{
        AuxiliaryGenerationKeyV1, HistorySourceCutV1, HistoryTransition, SourceHistoryBootstrapV1,
    };

    let directory = tempfile::tempdir()?;
    let guard = Arc::new(RejectSourcePrecommit {
        retain_pending_attempt: true,
        candidates: Mutex::new(Vec::new()),
        acquires: AtomicU64::new(0),
        rechecks: Arc::new(AtomicU64::new(0)),
        released: Arc::new(AtomicU64::new(0)),
    });
    let (engine, objects, catalog, _spy, _text_spec) =
        observed_kernel_with_precommit(directory.path(), false, Some(guard.clone()))?;
    let genesis = engine.create_workspace(workspace(), 1, &mut budget())?;
    let prior = engine.pin_view(ViewSelection::Exact(genesis), &budget())?;
    let prior_source = prior.view().source;
    let profile_without_history = prior.view().profile;
    drop(prior);
    let mut request = precommit_source_request(&engine, &objects, &catalog, genesis, prior_source)?;
    let UpdateKind::SourceAdvance(source) = request.kind else {
        return Err("expected a Source advance fixture".into());
    };
    request.kind = UpdateKind::SourceHistoryBootstrap(Box::new(SourceHistoryBootstrapV1 {
        source,
        history: HistoryTransition {
            instance: IndexInstanceId([9; 16]),
            expected: None,
            next: HistorySourceCutV1 {
                generation: AuxiliaryGenerationKeyV1 {
                    repo_id: RepoId::new("history-repo")?,
                    revision_id: RevisionId::new("history-revision")?,
                    generation: ManifestGeneration::new(1),
                },
                durable_epoch: AuxEpochV1::new(1),
                snapshot_digest: Digest([10; 32]),
                replay_start: Digest([11; 32]),
            },
            // Refusal must happen before the History input can be interpreted.
            input: profile_without_history,
            profile: profile_without_history,
        },
    }));
    let operation = request.operation;
    let SubmitOutcome::Accepted(attempt) = block_on(engine.submit(request, &mut scoped_budget()))?
    else {
        return Err("protected Submit did not leave the request Pending".into());
    };
    let immutable_request = engine
        .operation_request_identity_v1(operation, &mut scoped_budget())?
        .request;
    assert!(matches!(
        engine.prepare_pending_source_cut_v1(
            attempt,
            immutable_request,
            genesis,
            prior_source,
            &mut scoped_budget(),
        ),
        Err(IndexError::InvalidInput(detail))
            if detail == "History transition instance is absent from target profile"
    ));
    assert_eq!(
        engine.status(operation, OperationInspectAccess::Request(&budget()))?,
        OperationStatus::Pending(attempt)
    );
    assert_eq!(guard.acquires.load(Ordering::SeqCst), 0);
    Ok(())
}

#[test]
fn protected_source_resume_reuses_admitted_attempt_after_unavailable_precommit() -> TestResult {
    use quanta_index_contract::native_protocol::{
        NATIVE_DSL_POLICY_V1, NATIVE_DSL_PRODUCER_V1, NATIVE_DSL_SCHEMA_V1,
        NativePrivateSourceProjectionStageV1,
    };
    use quanta_index_core::index::{
        ProjectionCertificate, ProjectionId, decode_projection_binding,
    };

    let directory = tempfile::tempdir()?;
    let guard = Arc::new(RejectSourcePrecommit {
        retain_pending_attempt: true,
        candidates: Mutex::new(Vec::new()),
        acquires: AtomicU64::new(0),
        rechecks: Arc::new(AtomicU64::new(0)),
        released: Arc::new(AtomicU64::new(0)),
    });
    let port: Arc<dyn SourcePrecommitPortV1> = guard.clone();
    let (engine, objects, catalog, _spy, _text_spec) =
        observed_kernel_with_precommit(directory.path(), false, Some(port))?;
    catalog.activate_private_product_observation_schema_v1(&mut scoped_budget())?;
    let genesis = engine.create_workspace(workspace(), 1, &mut budget())?;
    let prior_source = source(&engine, genesis)?;
    let update = precommit_source_request(&engine, &objects, &catalog, genesis, prior_source)?;
    let operation = update.operation;
    let SubmitOutcome::Accepted(first) = block_on(engine.submit(update, &mut scoped_budget()))?
    else {
        return Err("protected Submit did not retain its first attempt".into());
    };
    let immutable_request = engine
        .operation_request_identity_v1(operation, &mut scoped_budget())?
        .request;
    assert!(matches!(
        engine.prepare_pending_source_cut_v1(
            first,
            ObjectRef(Digest([0; 32])),
            genesis,
            prior_source,
            &mut scoped_budget(),
        ),
        Err(IndexError::FenceLost)
    ));
    let prepared = engine.prepare_pending_source_cut_v1(
        first,
        immutable_request,
        genesis,
        prior_source,
        &mut scoped_budget(),
    )?;
    assert_ne!(prepared, prior_source);
    assert_eq!(guard.acquires.load(Ordering::SeqCst), 0);
    for _retry in 0..2 {
        assert_eq!(
            block_on(engine.resume(operation, &mut scoped_budget()))?,
            SubmitOutcome::Unknown(operation)
        );
        assert_eq!(
            engine.status(operation, OperationInspectAccess::Request(&budget()))?,
            OperationStatus::Pending(first)
        );
    }
    let candidates = guard
        .candidates
        .lock()
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    let [candidate, retried] = candidates.as_slice() else {
        return Err("precommit candidate count differs from the two resumes".into());
    };
    assert_eq!(candidate.attempt, first);
    assert_eq!(retried.attempt, first);
    assert_eq!(candidate.next_source, prepared);
    assert_eq!(retried.next_source, prepared);
    assert_eq!(guard.acquires.load(Ordering::SeqCst), 2);
    let candidate = *candidate;
    drop(candidates);
    assert_ne!(candidate.next_source, prior_source);
    let mut work = scoped_budget();
    let scratch = engine.begin_input(super::operation(3))?;
    let certificate = ProjectionCertificate {
        projection: ProjectionId([7; 16]),
        producer: NATIVE_DSL_PRODUCER_V1,
        prior: None,
        target_source: candidate.next_source,
        schema: NATIVE_DSL_SCHEMA_V1,
        producer_policy: NATIVE_DSL_POLICY_V1,
        dependency_context: Digest([8; 32]),
        affected: engine.seal_mutations(scratch, MapRoot(None), 0, &mut work)?,
    };
    let stage = NativePrivateSourceProjectionStageV1::Certificate {
        certificate: certificate.clone(),
    };
    assert!(matches!(
        engine.stage_private_source_projection_v1(
            first,
            ObjectRef(Digest([0; 32])),
            &stage,
            &mut work
        ),
        Err(IndexError::FenceLost)
    ));
    let certificate_ref = engine.stage_private_source_projection_v1(
        first,
        candidate.immutable_request,
        &stage,
        &mut work,
    )?;
    let binding_ref = engine.stage_private_source_projection_v1(
        first,
        candidate.immutable_request,
        &NativePrivateSourceProjectionStageV1::Binding { certificate },
        &mut work,
    )?;
    engine.discard_input(scratch, &mut work)?;
    let stored_binding = objects.get(binding_ref, &mut work)?;
    let binding = decode_projection_binding(&stored_binding.payload, &mut work)?;
    assert_eq!(binding.certificate, certificate_ref);
    assert_eq!(binding.source, candidate.next_source);
    let latest = engine.pin_view(
        ViewSelection::Latest {
            workspace: workspace(),
            epoch: 1,
        },
        &work,
    )?;
    assert_eq!(latest.view().identity, genesis);
    assert_eq!(latest.view().source, prior_source);
    assert_eq!(
        engine.status(operation, OperationInspectAccess::Request(&work))?,
        OperationStatus::Pending(first)
    );
    Ok(())
}

struct RotatePrecommitAttempt {
    catalog: OnceLock<Arc<SqliteCatalog>>,
    rechecks: Arc<AtomicU64>,
    released: Arc<AtomicU64>,
}

impl SourcePrecommitPortV1 for RotatePrecommitAttempt {
    fn acquire(
        &self,
        candidate: &SourcePrecommitCandidateV1,
        _request: &UpdateRequest,
        budget: &mut WorkBudget,
    ) -> Result<Box<dyn SourcePrecommitLeaseV1>, IndexError> {
        let catalog = self.catalog.get().ok_or_else(|| {
            IndexError::BackendViolation("missing fixture Catalog for precommit".into())
        })?;
        let recovered = catalog.claim_recovery(candidate.attempt.operation, budget)?;
        if recovered == candidate.attempt {
            return Err(IndexError::BackendViolation(
                "recovery did not replace the precommit attempt".into(),
            ));
        }
        Ok(Box::new(RejectSourceLease {
            rechecks: Arc::clone(&self.rechecks),
            released: Arc::clone(&self.released),
        }))
    }
}

#[test]
fn source_precommit_releases_superseded_attempt_before_recheck() -> TestResult {
    let directory = tempfile::tempdir()?;
    let guard = Arc::new(RotatePrecommitAttempt {
        catalog: OnceLock::new(),
        rechecks: Arc::new(AtomicU64::new(0)),
        released: Arc::new(AtomicU64::new(0)),
    });
    let port: Arc<dyn SourcePrecommitPortV1> = guard.clone();
    let (engine, objects, catalog, _spy, _text_spec) =
        observed_kernel_with_precommit(directory.path(), false, Some(port))?;
    guard
        .catalog
        .set(Arc::clone(&catalog))
        .map_err(|_| "precommit fixture Catalog set twice")?;
    let genesis = engine.create_workspace(workspace(), 1, &mut budget())?;
    let prior_source = source(&engine, genesis)?;
    let update = precommit_source_request(&engine, &objects, &catalog, genesis, prior_source)?;
    let operation = update.operation;

    assert!(matches!(
        block_on(engine.submit(update, &mut scoped_budget()))?,
        SubmitOutcome::Accepted(attempt) if attempt.operation == operation
    ));
    assert_eq!(guard.released.load(Ordering::SeqCst), 0);
    assert_eq!(
        block_on(engine.resume(operation, &mut scoped_budget()))?,
        SubmitOutcome::Unknown(operation)
    );
    assert_eq!(guard.rechecks.load(Ordering::SeqCst), 0);
    assert_eq!(guard.released.load(Ordering::SeqCst), 1);
    assert!(matches!(
        engine.status(operation, OperationInspectAccess::Request(&budget()))?,
        OperationStatus::Pending(pending) if pending.operation == operation
    ));
    let latest = engine.pin_view(
        ViewSelection::Latest {
            workspace: workspace(),
            epoch: genesis.epoch,
        },
        &budget(),
    )?;
    assert_eq!(latest.view().identity, genesis);
    assert_eq!(latest.view().source, prior_source);
    Ok(())
}
