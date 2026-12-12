use super::offline_protected_native_snapshot::{SnapshotReadIo, checkpoint_private_catalog};
use super::offline_protected_routes::protected_budget_v1;
use super::*;
use crate::{NativePreparedSourceSealRoleV1, NativePreparedSourceSealV1};
use quanta_index_contract::native_independent_source_recovery_v1::IndependentRecoverySourceCustodyV1;
use quanta_index_contract::native_protocol::NativePublishedSourceSealV1;

fn prepare_source(
    catalog: &SqliteCatalog,
    prior: &CatalogView,
    ordinal: u8,
    role: NativePreparedSourceSealRoleV1,
) -> Result<(PreparedPublication, ApprovedPreparedSourceSealV1), Box<dyn Error>> {
    let sequence = u64::from(ordinal);
    let immutable = ImmutableOperation {
        source_mode: SourceOperationMode::Advance,
        ..operation(620 + sequence, 120 + ordinal)
    };
    let event = SourceEvent {
        producer: immutable.key.producer,
        stream: immutable.key.stream,
        stream_epoch: immutable.key.stream_epoch,
        predecessor: sequence - 1,
        sequence,
        payload: digest_id(130 + ordinal),
    };
    let attempt = admit_new_events(catalog, immutable, &[event])?;
    let source_root = object(140 + ordinal, vec![]);
    let structural = object(150 + ordinal, vec![]);
    let structural_input = object(170 + ordinal, vec![]);
    let runtime_metadata_input = object(180 + ordinal, vec![]);
    reserve_confirm(
        catalog,
        attempt,
        &[
            source_root.clone(),
            structural.clone(),
            structural_input.clone(),
            runtime_metadata_input.clone(),
        ],
    )?;
    let mut next = view(prior.identity.sequence + 1, prior.profile, None);
    next.source.frontiers = MapRoot(Some(source_root.reference));
    next.identity.digest = next.identity_digest()?;
    let observation = catalog.record_private_product_observation_v1(
        PrivateProductObservationCandidateV1 {
            attempt,
            immutable_request: immutable.request,
            prepared_claim_digest: digest_id(160 + ordinal),
            structural_input: structural_input.reference,
            runtime_metadata_input: runtime_metadata_input.reference,
            structural_root: structural.reference,
            rows: PrivateProductCatalogRowsV1 {
                repo_id: quanta_index_contract::RepoId::new("repo-a")?,
                revision_id: quanta_index_contract::RevisionId::new("rev-a")?,
                generation: quanta_index_contract::ManifestGeneration::new(sequence),
                overlay_epoch_ms: 1,
                facet_entries: Vec::new(),
                snapshot_entries: Vec::new(),
                affected_entries: Vec::new(),
                invalidated_by_entries: Vec::new(),
            },
        },
        &mut admission_budget(),
    )?;
    let approved = ApprovedPreparedSourceSealV1 {
        binding: NativeSourceSealCommitBindingV1 {
            attempt,
            immutable_request: immutable.request,
            prepared_claim_digest: observation.prepared_claim_digest,
            prior_view: prior.identity,
            prior_source: prior.source,
            published_view: next.identity,
            published_source: next.source,
            seal: NativePreparedSourceSealV1 {
                role,
                target_snapshot: 701 + sequence,
                storage_root: digest_id(170 + ordinal),
                transition: digest_id(180 + ordinal),
            },
        },
        input_context_digest: next.source.input_context_digest()?,
        writer_pointer: digest_id(190 + ordinal),
        staged_snapshot: digest_id(200 + ordinal),
        structural_root: observation.structural_root,
        first_materialized_at_ms: observation.first_materialized_at_ms,
        first_publisher_sequence: observation.first_publisher_sequence,
        original_approval_artifact: format!("source-approval-{ordinal}"),
        original_approval_digest: digest_id(210 + ordinal),
        history: None,
    };
    Ok((
        PreparedPublication {
            attempt,
            source_mode: immutable.source_mode,
            expected: prior.identity,
            next,
            work_actions: WorkActionSet::empty(),
            complete_work: None,
            source_events: vec![event],
            projection_events: Vec::new(),
            expected_source: Some(prior.source),
        },
        approved,
    ))
}

struct NoReplayActions;

impl WorkActionCursor for NoReplayActions {
    fn next_action(&mut self, _: &mut WorkBudget) -> Result<Option<WorkAction>, IndexError> {
        Err(IndexError::BackendViolation(
            "terminal retry drove the work cursor".into(),
        ))
    }
}

#[test]
fn sealed_catalog_activation_refuses_prepared_restart_before_root_marker() -> TestResult {
    let root = tempfile::tempdir()?;
    let (catalog, genesis) = setup(root.path())?;
    catalog.require_source_seal_startup_v1(true, &mut admission_budget())?;
    catalog
        .activate_private_product_observation_schema_with_source_seals_v1(&mut admission_budget())?;
    check!(
        !root
            .path()
            .join(".native-source-precommit-seal-required-v1")
            .exists()
    );
    drop(catalog);

    let reopened = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
    check!(matches!(
        reopened.require_source_seal_startup_v1(false, &mut admission_budget()),
        Err(IndexError::SnapshotUnavailable)
    ));
    reopened.require_source_seal_startup_v1(true, &mut admission_budget())?;
    check!(matches!(
        reopened.activate_private_product_observation_schema_v1(&mut admission_budget()),
        Err(IndexError::SnapshotUnavailable)
    ));
    check!(reopened.private_product_selected_v1(&mut admission_budget())?);

    let (publication, original) = prepare_source(
        &reopened,
        &genesis,
        1,
        NativePreparedSourceSealRoleV1::InitialFull,
    )?;
    check_eq!(
        reopened
            .commit_prepared_source_with_seal_v1(
                publication.clone(),
                &original,
                &mut VecActions(VecDeque::new()),
                &mut admission_budget(),
            )?
            .require_exact_v1(&reopened, original.binding)?,
        publication.next.identity
    );
    Ok(())
}

#[test]
fn sealed_source_cas_refuses_foreign_claim_and_returns_only_the_durable_original() -> TestResult {
    let root = tempfile::tempdir()?;
    let (catalog, genesis) = setup(root.path())?;
    catalog.activate_private_product_observation_schema_v1(&mut admission_budget())?;
    catalog.require_source_seal_startup_v1(false, &mut admission_budget())?;
    catalog.require_source_seal_startup_v1(true, &mut admission_budget())?;
    let (publication, original) = prepare_source(
        &catalog,
        &genesis,
        1,
        NativePreparedSourceSealRoleV1::InitialFull,
    )?;
    let commit = |approved: &ApprovedPreparedSourceSealV1| {
        catalog.commit_prepared_source_with_seal_v1(
            publication.clone(),
            approved,
            &mut VecActions(VecDeque::new()),
            &mut admission_budget(),
        )
    };

    let mut foreign = original.clone();
    foreign.binding.prepared_claim_digest = digest_id(231);
    check!(matches!(commit(&foreign), Err(IndexError::FenceLost)));
    foreign = original.clone();
    foreign.first_publisher_sequence += 1;
    check!(matches!(commit(&foreign), Err(IndexError::FenceLost)));
    foreign = original.clone();
    foreign.binding.immutable_request = ObjectRef(digest_id(232));
    check!(matches!(commit(&foreign), Err(IndexError::FenceLost)));
    foreign = original.clone();
    foreign.binding.seal.role = NativePreparedSourceSealRoleV1::Changed;
    check!(matches!(commit(&foreign), Err(IndexError::FenceLost)));
    let mut stale = publication.clone();
    stale.attempt.fence += 1;
    let mut stale_approval = original.clone();
    stale_approval.binding.attempt = stale.attempt;
    check!(matches!(
        catalog.commit_prepared_source_with_seal_v1(
            stale,
            &stale_approval,
            &mut NoReplayActions,
            &mut admission_budget(),
        ),
        Err(IndexError::FenceLost)
    ));
    check_eq!(fixture_current_view(&catalog)?, genesis);
    check_eq!(
        inspect_with_test_budget(&catalog, publication.attempt.operation)?,
        OperationStatus::Pending(publication.attempt)
    );
    {
        let guard = catalog.lock()?;
        check!(!source_seal::schema_installed(&guard)?);
    }
    check_eq!(
        commit(&original)?.require_exact_v1(&catalog, original.binding)?,
        publication.next.identity
    );
    check_eq!(
        catalog
            .commit_prepared_source_with_seal_v1(
                publication.clone(),
                &original,
                &mut NoReplayActions,
                &mut admission_budget(),
            )?
            .require_exact_v1(&catalog, original.binding)?,
        publication.next.identity
    );
    let mut conflict = original.clone();
    conflict.binding.seal.transition = digest_id(233);
    check!(matches!(commit(&conflict), Err(IndexError::DigestConflict)));
    let mut conflict = publication.clone();
    conflict.work_actions.digest = digest_id(234);
    check!(matches!(
        catalog.commit_prepared_source_with_seal_v1(
            conflict,
            &original,
            &mut NoReplayActions,
            &mut admission_budget(),
        ),
        Err(IndexError::DigestConflict)
    ));
    check_eq!(fixture_current_view(&catalog)?, publication.next);
    drop(catalog);
    let reopened = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
    reopened.require_source_seal_startup_v1(true, &mut admission_budget())?;
    check!(matches!(
        reopened.require_source_seal_startup_v1(false, &mut admission_budget()),
        Err(IndexError::SnapshotUnavailable)
    ));
    Ok(())
}

#[test]
fn opaque_source_seal_cannot_adopt_a_legacy_published_source_predecessor() -> TestResult {
    let root = tempfile::tempdir()?;
    let (catalog, genesis) = setup(root.path())?;
    catalog.activate_private_product_observation_schema_v1(&mut admission_budget())?;
    let (original, _) = prepare_source(
        &catalog,
        &genesis,
        1,
        NativePreparedSourceSealRoleV1::InitialFull,
    )?;
    let legacy = original.next.clone();
    check_eq!(
        commit_empty(&catalog, original)?,
        OperationStatus::Published(legacy.identity)
    );
    catalog.require_source_seal_startup_v1(false, &mut admission_budget())?;
    check!(matches!(
        catalog.require_source_seal_startup_v1(true, &mut admission_budget()),
        Err(IndexError::RebuildRequired)
    ));
    let (successor, seal) = prepare_source(
        &catalog,
        &legacy,
        2,
        NativePreparedSourceSealRoleV1::Changed,
    )?;
    check!(matches!(
        catalog.commit_prepared_source_with_seal_v1(
            successor.clone(),
            &seal,
            &mut NoReplayActions,
            &mut admission_budget(),
        ),
        Err(IndexError::RebuildRequired)
    ));
    check_eq!(fixture_current_view(&catalog)?, legacy);
    check_eq!(
        inspect_with_test_budget(&catalog, successor.attempt.operation)?,
        OperationStatus::Pending(successor.attempt)
    );
    let guard = catalog.lock()?;
    check!(!source_seal::schema_installed(&guard)?);
    Ok(())
}

#[test]
fn public_reads_refuse_sealed_source_after_preboot_view_retirement() -> TestResult {
    let root = tempfile::tempdir()?;
    let (catalog, genesis) = setup(root.path())?;
    let profile = object(31, vec![]);
    let mut unsealed = genesis.clone();
    unsealed.identity.workspace = widest_operation_key().workspace;
    unsealed.profile = profile.reference;
    unsealed.identity.digest = unsealed.identity_digest()?;
    let bootstrap = catalog.begin_bootstrap(
        unsealed.identity.workspace,
        unsealed.identity.epoch,
        &GenesisIdentity(profile.clone()),
        &mut admission_budget(),
    )?;
    catalog.reserve_bootstrap(bootstrap, &profile)?;
    catalog.confirm_bootstrap(bootstrap, &profile)?;
    check_eq!(
        catalog.publish_bootstrap(bootstrap, unsealed.clone(), &mut admission_budget())?,
        unsealed.identity
    );
    // A publication that leaves Source unchanged must stay public after backfill.
    let mut public_operation = operation(623, 123);
    public_operation.key.workspace = unsealed.identity.workspace;
    public_operation.key.epoch = unsealed.identity.epoch;
    let public_attempt = admit_new(&catalog, public_operation)?;
    let mut public_view = unsealed.clone();
    public_view.identity.sequence += 1;
    public_view.identity.digest = public_view.identity_digest()?;
    check_eq!(
        publish(&catalog, public_attempt, &unsealed, public_view.clone())?,
        OperationStatus::Published(public_view.identity)
    );
    let unsealed = public_view;
    let legacy_session = catalog.open_read_session()?;
    let legacy_ticket = catalog.acquire_public_unscoped_ticket(
        legacy_session.as_ref(),
        ViewSelection::Exact(genesis.identity),
        Duration::from_secs(30),
        &admission_budget(),
    )?;
    catalog.release_ticket(legacy_session.as_ref(), legacy_ticket.lease)?;
    drop(legacy_session);
    catalog.activate_private_product_observation_schema_v1(&mut admission_budget())?;
    let (full, seal) = prepare_source(
        &catalog,
        &genesis,
        1,
        NativePreparedSourceSealRoleV1::InitialFull,
    )?;
    let full_view = full.next.clone();
    let published = catalog
        .commit_prepared_source_with_seal_v1(
            full,
            &seal,
            &mut VecActions(VecDeque::new()),
            &mut admission_budget(),
        )?
        .require_exact_v1(&catalog, seal.binding)?;
    check_eq!(published, full_view.identity);

    let successor = operation(622, 122);
    let attempt = admit_new(&catalog, successor)?;
    let mut next = view(full_view.identity.sequence + 1, full_view.profile, None);
    next.source = full_view.source;
    next.identity.digest = next.identity_digest()?;
    check_eq!(
        publish(&catalog, attempt, &full_view, next.clone())?,
        OperationStatus::Published(next.identity)
    );
    let custody = catalog.release_terminal_custody(
        seal.binding.attempt.operation,
        256,
        &mut admission_budget(),
    )?;
    check!(!custody.has_more);
    let view = next.identity;
    check_eq!(
        catalog.advance_exact_history_floor(
            view.workspace,
            view.epoch,
            view.sequence,
            &mut admission_budget(),
        )?,
        view.sequence
    );
    let retired = catalog.retire_exact_history_page(
        view.workspace,
        view.epoch,
        None,
        8,
        &mut admission_budget(),
    )?;
    check!(retired.retired > 0);
    {
        let guard = catalog.lock()?;
        check_eq!(
            boot_record::load_publication(&guard, full_view.identity, &mut admission_budget()),
            Err(IndexError::SnapshotUnavailable)
        );
        let old_bindings: i64 = guard.query_row(
            "SELECT (SELECT count(*) FROM native_private_product_view_root_v1)
                  + (SELECT count(*) FROM native_protected_source_view_v1)",
            [],
            |row| row.get(0),
        )?;
        check_eq!(old_bindings, 0);
    }
    let require_refused = |catalog: &SqliteCatalog, expected: IndexError| -> TestResult {
        check_eq!(fixture_current_view(catalog)?, next);
        let session = catalog.open_read_session()?;
        let duration = Duration::from_secs(30);
        let budget = admission_budget();
        let pin = catalog.acquire_ticket(
            session.as_ref(),
            ViewSelection::Exact(view),
            duration,
            &budget,
        )?;
        for selection in [
            ViewSelection::Exact(view),
            ViewSelection::Latest {
                workspace: view.workspace,
                epoch: view.epoch,
            },
        ] {
            check!(matches!(
                catalog.acquire_public_unscoped_ticket(
                    session.as_ref(),
                    selection,
                    duration,
                    &budget,
                ),
                Err(ref error) if *error == expected
            ));
        }
        check_eq!(
            catalog.validate_public_unscoped_ticket(session.as_ref(), pin.lease, Some(&budget)),
            Err(expected.clone())
        );
        check_eq!(
            catalog
                .begin_public_unscoped_read_attempt(session.as_ref(), pin.lease, &budget)
                .map(|_| ()),
            Err(expected.clone())
        );
        check_eq!(
            catalog.public_published_view_metadata(successor.key, &mut admission_budget()),
            Err(expected)
        );
        catalog.release_ticket(session.as_ref(), pin.lease)?;
        Ok(())
    };
    require_refused(&catalog, IndexError::SnapshotUnavailable)?;
    {
        let mut guard = catalog.lock()?;
        let tx = begin(&mut guard)?;
        capture_format::restore_legacy_source_scope_format_for_test(&tx, catalog.path(), false)?;
        tx.commit()?;
    }
    // Keep the handle that admitted the unsealed view alive across reopen.
    let reopened = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
    require_refused(&reopened, IndexError::SnapshotUnavailable)?;
    let sealed_operation = operation_key(seal.binding.attempt.operation)?;
    let (seal_payload, seal_digest): (Vec<u8>, [u8; 32]) = {
        let mut guard = reopened.lock()?;
        let tx = begin(&mut guard)?;
        let persisted = tx.query_row(
            "SELECT payload,row_digest FROM native_published_source_seal_v1 WHERE operation=?1",
            params![&sealed_operation],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        tx.execute_batch(source_seal::SCOPE_SCHEMA)?;
        check_eq!(
            tx.execute(
                "DELETE FROM native_published_source_seal_v1 WHERE operation=?1",
                params![&sealed_operation],
            )?,
            1
        );
        tx.commit()?;
        persisted
    };
    // The old stamp still governs the live Catalog despite the new table.
    require_refused(&reopened, IndexError::SnapshotUnavailable)?;
    {
        let mut guard = reopened.lock()?;
        let tx = begin(&mut guard)?;
        tx.execute_batch("DROP TABLE native_published_source_scope_v1")?;
        check_eq!(
            tx.execute(
                "INSERT INTO native_published_source_seal_v1(operation,payload,row_digest)
                 VALUES (?1,?2,?3)",
                params![&sealed_operation, seal_payload, seal_digest.as_slice()],
            )?,
            1
        );
        tx.commit()?;
    }
    let scope = workspace_key(view.workspace)?;
    check!(!reopened.advance_published_source_scope_migration_v1(&mut admission_budget())?);
    check!(matches!(
        reopened.activate_private_product_observation_schema_with_source_seals_v1(
            &mut admission_budget()
        ),
        Err(IndexError::SnapshotUnavailable)
    ));
    let pending_session = reopened.open_read_session()?;
    check!(matches!(
        reopened.acquire_public_unscoped_ticket(
            pending_session.as_ref(),
            ViewSelection::Exact(unsealed.identity),
            Duration::from_secs(30),
            &admission_budget(),
        ),
        Err(IndexError::SnapshotUnavailable)
    ));
    drop(pending_session);
    check!(!reopened.advance_published_source_scope_migration_v1(&mut admission_budget())?);
    {
        let guard = reopened.lock()?;
        check!(source_seal::retained_sealed_scope(
            &guard,
            &scope,
            int(view.epoch)?
        )?);
        let cursor: Vec<u8> = guard.query_row(
            "SELECT last_operation FROM native_published_source_scope_migration_v1",
            [],
            |row| row.get(0),
        )?;
        check_eq!(cursor, sealed_operation);
        check!(!source_seal::has_scope_fence(
            &guard,
            &scope,
            int(view.epoch)?
        )?);
    }
    check!(!reopened.advance_published_source_scope_migration_v1(&mut admission_budget())?);
    check!(!reopened.advance_published_source_scope_migration_v1(&mut admission_budget())?);
    let scope_cursor: Vec<u8> = {
        let guard = reopened.lock()?;
        check!(source_seal::has_scope_fence(
            &guard,
            &scope,
            int(view.epoch)?
        )?);
        guard.execute_batch(
            "CREATE TEMP TRIGGER refuse_scope_stamp BEFORE UPDATE ON native_capture_format_v1
             BEGIN SELECT RAISE(ABORT, 'scope stamp test refusal'); END;",
        )?;
        guard.query_row(
            "SELECT last_operation FROM native_published_source_scope_migration_v1",
            [],
            |row| row.get(0),
        )?
    };
    check!(matches!(
        reopened.advance_published_source_scope_migration_v1(&mut admission_budget()),
        Err(IndexError::Storage(ref reason)) if reason.contains("scope stamp test refusal")
    ));
    drop(reopened);
    let reopened = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
    {
        let guard = reopened.lock()?;
        let cursor: Vec<u8> = guard.query_row(
            "SELECT last_operation FROM native_published_source_scope_migration_v1",
            [],
            |row| row.get(0),
        )?;
        check_eq!(cursor, scope_cursor);
    }
    require_refused(&reopened, IndexError::SnapshotUnavailable)?;
    let finish_migration = |catalog: &SqliteCatalog| -> TestResult {
        for _ in 0..16 {
            if catalog.advance_published_source_scope_migration_v1(&mut admission_budget())? {
                return Ok(());
            }
        }
        Err("fixture Source scope migration did not complete".into())
    };
    finish_migration(&reopened)?;
    // A previously scoped Catalog can retain only the scope after losing its seal.
    {
        let mut guard = reopened.lock()?;
        let tx = begin(&mut guard)?;
        capture_format::restore_legacy_source_scope_format_for_test(&tx, reopened.path(), true)?;
        check_eq!(
            tx.execute(
                "DELETE FROM native_published_source_seal_v1 WHERE operation=?1",
                params![&sealed_operation],
            )?,
            1
        );
        tx.commit()?;
    }
    for _ in 0..3 {
        check!(!reopened.advance_published_source_scope_migration_v1(&mut admission_budget())?);
    }
    finish_migration(&reopened)?;
    {
        let guard = reopened.lock()?;
        check!(source_seal::has_scope_fence(
            &guard,
            &scope,
            int(view.epoch)?
        )?);
        check_eq!(
            guard.execute(
                "INSERT INTO native_published_source_seal_v1(operation,payload,row_digest)
                 VALUES (?1,?2,?3)",
                params![&sealed_operation, &seal_payload, seal_digest.as_slice()],
            )?,
            1
        );
    }
    let unsealed_session = reopened.open_read_session()?;
    for _ in 0..2 {
        let ticket = reopened.acquire_public_unscoped_ticket(
            unsealed_session.as_ref(),
            ViewSelection::Exact(unsealed.identity),
            Duration::from_secs(30),
            &admission_budget(),
        )?;
        reopened.release_ticket(unsealed_session.as_ref(), ticket.lease)?;
    }
    drop(unsealed_session);
    for substitute in [None, Some(operation_key(successor.key)?)] {
        {
            let guard = reopened.lock()?;
            check_eq!(
                guard.execute(
                    "UPDATE native_publication_request_custody_v1
                     SET source_operation=?2 WHERE workspace=?1",
                    params![&scope, substitute],
                )?,
                1
            );
        }
        require_refused(&reopened, IndexError::DigestConflict)?;
    }
    {
        let guard = reopened.lock()?;
        check_eq!(
            guard.execute(
                "UPDATE native_publication_request_custody_v1
                 SET source_operation=?2 WHERE workspace=?1",
                params![&scope, operation_key(seal.binding.attempt.operation)?],
            )?,
            1
        );
        check_eq!(
            guard.execute(
                "UPDATE native_publication_request_custody_latch_v1
                 SET row_digest=zeroblob(32) WHERE workspace=?1",
                params![&scope],
            )?,
            1
        );
    }
    require_refused(&reopened, IndexError::DigestConflict)?;
    {
        let guard = reopened.lock()?;
        let epoch = int(view.epoch)?;
        check!(source_seal::has_sealed_scope(&guard, &scope, epoch)?);
        let prefixed_epoch = epoch.checked_mul(10).ok_or(IndexError::ResourceLimited)?;
        check!(!source_seal::has_sealed_scope(
            &guard,
            &scope,
            prefixed_epoch
        )?);
        let largest_workspace = workspace_key(widest_operation_key().workspace)?;
        check!(!source_seal::has_sealed_scope(
            &guard,
            &largest_workspace,
            epoch
        )?);
        check!(!source_seal::has_sealed_scope(
            &guard,
            &largest_workspace,
            i64::MAX
        )?);
        check_eq!(
            guard.execute(
                "DELETE FROM native_publication_request_custody_v1 WHERE workspace=?1",
                params![&scope],
            )?,
            1
        );
        check_eq!(
            guard.execute(
                "DELETE FROM native_publication_request_custody_latch_v1 WHERE workspace=?1",
                params![&scope],
            )?,
            1
        );
        check_eq!(
            guard.execute(
                "DELETE FROM native_published_source_seal_v1 WHERE operation=?1",
                params![operation_key(seal.binding.attempt.operation)?],
            )?,
            1
        );
        check_eq!(
            guard.execute(
                "DELETE FROM native_published_source_scope_v1 WHERE workspace=?1 AND epoch=?2",
                params![&scope, epoch],
            )?,
            1
        );
        check!(source_seal::has_scope_fence(&guard, &scope, epoch)?);
        check!(!source_seal::has_scope_fence(
            &guard,
            &scope,
            prefixed_epoch
        )?);
    }
    require_refused(&reopened, IndexError::SnapshotUnavailable)?;
    let _path = checkpoint_private_catalog(reopened)?;
    let after_loss = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
    require_refused(&after_loss, IndexError::SnapshotUnavailable)?;
    {
        let mut guard = after_loss.lock()?;
        let tx = begin(&mut guard)?;
        // Both forms of scope evidence were already gone in this old format.
        capture_format::restore_legacy_source_scope_format_for_test(&tx, after_loss.path(), true)?;
        tx.commit()?;
    }
    require_refused(&after_loss, IndexError::SnapshotUnavailable)?;
    finish_migration(&after_loss)?;
    require_refused(&after_loss, IndexError::SnapshotUnavailable)?;
    {
        let guard = after_loss.lock()?;
        check!(source_seal::has_scope_fence(
            &guard,
            &scope,
            int(view.epoch)?
        )?);
    }
    // The already-open Catalog must still enforce its committed seal format.
    let writer = Connection::open(after_loss.path())?;
    writer.execute_batch("DROP TABLE native_published_source_seal_v1")?;
    drop(writer);
    require_refused(&catalog, IndexError::SnapshotUnavailable)?;
    drop(catalog);
    drop(after_loss);
    check!(matches!(
        SqliteCatalog::open(root.path(), Duration::from_secs(1)),
        Err(CoreError::Typed {
            code: quanta_index_contract::SearchPlaneErrorCodeV2::StateRootFormatUnsupported,
            ..
        })
    ));
    Ok(())
}

#[cfg(unix)]
#[test]
fn locked_boot_reader_reopens_full_and_changed_seals_and_refuses_legacy_missing_seal() -> TestResult
{
    use quanta_index_contract::{
        AuxEpochV1, ManifestGeneration, RepoId, RevisionId,
        index::{HistoryGenerationInputV1, HistorySourceCutV1},
        native_protocol::NativeSourceHistoryMemberV1,
    };

    let root = tempfile::tempdir()?;
    let (catalog, genesis) = setup(root.path())?;
    let legacy = operation(610, 110);
    let legacy_attempt = admit_new(&catalog, legacy)?;
    let legacy_view = view(1, genesis.profile, None);
    check_eq!(
        publish(&catalog, legacy_attempt, &genesis, legacy_view.clone())?,
        OperationStatus::Published(legacy_view.identity)
    );
    let legacy_custody =
        catalog.release_terminal_custody(legacy.key, 256, &mut admission_budget())?;
    check!(!legacy_custody.has_more);
    catalog.activate_private_product_observation_schema_v1(&mut admission_budget())?;
    check_eq!(
        catalog.public_published_view_metadata(legacy.key, &mut admission_budget())?,
        legacy_view
    );
    let public_session = catalog.open_read_session()?;
    let public_pin = catalog.acquire_public_unscoped_ticket(
        public_session.as_ref(),
        ViewSelection::Exact(legacy_view.identity),
        Duration::from_secs(30),
        &admission_budget(),
    )?;
    let (full, mut full_seal) = prepare_source(
        &catalog,
        &legacy_view,
        1,
        NativePreparedSourceSealRoleV1::InitialFull,
    )?;
    let full_view = full.next.clone();
    let history_member = |generation: u64,
                          marker: u8|
     -> Result<NativeSourceHistoryMemberV1, Box<dyn std::error::Error>> {
        Ok(NativeSourceHistoryMemberV1 {
            instance: IndexInstanceId(id(marker)),
            member: ObjectRef(digest_id(marker)),
            source_input: ObjectRef(digest_id(marker + 1)),
            cut: HistorySourceCutV1 {
                generation: quanta_index_core::AuxiliaryGenerationKeyV1 {
                    repo_id: RepoId::new("repo-a")?,
                    revision_id: RevisionId::new(format!("rev-{generation}"))?,
                    generation: ManifestGeneration::new(generation),
                },
                durable_epoch: AuxEpochV1::new(1),
                snapshot_digest: digest_id(marker + 2),
                replay_start: digest_id(marker + 3),
            },
        })
    };
    let original_history = history_member(1, 25)?;
    full_seal.history = Some(NativeSourceHistoryEvidenceV1 {
        prior_profile: legacy_view.profile,
        published_profile: full_view.profile,
        predecessor: None,
        published: original_history.clone(),
        generation_inputs: None,
    });
    check!(matches!(
        catalog.read_published_source_history_v1(
            full_seal.binding.attempt.operation,
            full_seal.binding.immutable_request,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::Conflict)
    ));
    let mut actions = VecActions(VecDeque::new());
    let full_published = catalog
        .commit_prepared_source_with_seal_v1(
            full.clone(),
            &full_seal,
            &mut actions,
            &mut admission_budget(),
        )?
        .require_exact_v1(&catalog, full_seal.binding)?;
    check_eq!(full_published, full_view.identity);
    for operation in [legacy.key, full_seal.binding.attempt.operation] {
        check!(matches!(
            catalog.public_published_view_metadata(operation, &mut admission_budget()),
            Err(IndexError::SnapshotUnavailable)
        ));
    }
    check_eq!(
        catalog.published_view_metadata(
            full_seal.binding.attempt.operation,
            &mut admission_budget()
        )?,
        full_view
    );
    check!(matches!(
        catalog.acquire_public_unscoped_ticket(
            public_session.as_ref(),
            ViewSelection::Exact(full_published),
            Duration::from_secs(30),
            &admission_budget(),
        ),
        Err(IndexError::SnapshotUnavailable)
    ));
    check!(matches!(
        catalog.begin_public_unscoped_read_attempt(
            public_session.as_ref(),
            public_pin.lease,
            &admission_budget(),
        ),
        Err(IndexError::SnapshotUnavailable)
    ));
    catalog.release_ticket(public_session.as_ref(), public_pin.lease)?;
    drop(public_session);
    let _recovered = catalog.recover_read_sessions(None, 16, &mut admission_budget())?;
    let full_custody = catalog.release_terminal_custody(
        full_seal.binding.attempt.operation,
        256,
        &mut admission_budget(),
    )?;
    check!(!full_custody.has_more);

    let full_observation = catalog
        .read_private_product_observation_v1(
            full_seal.binding.attempt.operation,
            full_seal.binding.immutable_request,
            full_seal.binding.prepared_claim_digest,
            &mut admission_budget(),
        )?
        .ok_or(IndexError::DigestConflict)?;
    {
        let guard = catalog.lock()?;
        private_product_observation::replace_fixture_payload_v1(
            &guard,
            &full_observation,
            private_product_observation::ObservationReadV1::PublishedEvidence,
        )?;
    }
    let full_readback = catalog.read_private_product_observation_v1(
        full_seal.binding.attempt.operation,
        full_seal.binding.immutable_request,
        full_seal.binding.prepared_claim_digest,
        &mut admission_budget(),
    )?;
    check_eq!(
        full_readback,
        Some(PrivateProductObservationV1 {
            prepared_inputs: None,
            ..full_observation
        })
    );
    check_eq!(
        catalog
            .commit_prepared_source_with_seal_v1(
                full,
                &full_seal,
                &mut actions,
                &mut admission_budget(),
            )?
            .require_exact_v1(&catalog, full_seal.binding)?,
        full_view.identity
    );

    let (changed, mut changed_seal) = prepare_source(
        &catalog,
        &full_view,
        2,
        NativePreparedSourceSealRoleV1::Changed,
    )?;
    changed_seal.history = Some(NativeSourceHistoryEvidenceV1 {
        prior_profile: full_view.profile,
        published_profile: changed.next.profile,
        predecessor: Some(original_history),
        published: history_member(2, 30)?,
        generation_inputs: Some(HistoryGenerationInputV1 {
            original: ObjectRef(digest_id(35)),
            repo_commit_recency: None,
            file_contributor: None,
        }),
    });
    let mut foreign_history = changed_seal.clone();
    if let Some(history) = &mut foreign_history.history {
        history.prior_profile = ObjectRef(digest_id(240));
    }
    check!(matches!(
        catalog.commit_prepared_source_with_seal_v1(
            changed.clone(),
            &foreign_history,
            &mut actions,
            &mut admission_budget(),
        ),
        Err(IndexError::DigestConflict)
    ));
    let mut wrong_role = changed_seal.clone();
    wrong_role.binding.seal.role = NativePreparedSourceSealRoleV1::InitialFull;
    check!(matches!(
        catalog.commit_prepared_source_with_seal_v1(
            changed.clone(),
            &wrong_role,
            &mut actions,
            &mut admission_budget(),
        ),
        Err(IndexError::FenceLost)
    ));
    check_eq!(fixture_current_view(&catalog)?, full_view);
    check_eq!(
        inspect_with_test_budget(&catalog, changed.attempt.operation)?,
        OperationStatus::Pending(changed.attempt)
    );
    check_eq!(
        catalog.read_published_source_seal_v1(
            changed.attempt.operation,
            changed_seal.binding.immutable_request,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::Conflict)
    );
    check_eq!(
        commit_empty(&catalog, changed.clone()),
        Err(IndexError::SnapshotUnavailable)
    );
    let pending_observation = catalog
        .read_private_product_observation_v1(
            changed.attempt.operation,
            changed_seal.binding.immutable_request,
            changed_seal.binding.prepared_claim_digest,
            &mut admission_budget(),
        )?
        .ok_or(IndexError::DigestConflict)?;
    {
        let guard = catalog.lock()?;
        private_product_observation::replace_fixture_payload_v1(
            &guard,
            &pending_observation,
            private_product_observation::ObservationReadV1::PublishedEvidence,
        )?;
    }
    check_eq!(
        catalog.read_private_product_observation_v1(
            changed.attempt.operation,
            changed_seal.binding.immutable_request,
            changed_seal.binding.prepared_claim_digest,
            &mut admission_budget(),
        ),
        Err(IndexError::DigestConflict)
    );
    check!(matches!(
        catalog.commit_prepared_source_with_seal_v1(
            changed.clone(),
            &changed_seal,
            &mut actions,
            &mut admission_budget(),
        ),
        Err(IndexError::DigestConflict)
    ));
    check_eq!(fixture_current_view(&catalog)?, full_view);
    check_eq!(
        inspect_with_test_budget(&catalog, changed.attempt.operation)?,
        OperationStatus::Pending(changed.attempt)
    );
    {
        let guard = catalog.lock()?;
        private_product_observation::replace_fixture_payload_v1(
            &guard,
            &pending_observation,
            private_product_observation::ObservationReadV1::Prepared,
        )?;
    }
    catalog.lock()?.execute_batch(
        "CREATE TEMP TRIGGER refuse_seal_insert BEFORE INSERT ON native_published_source_seal_v1
         BEGIN SELECT RAISE(ABORT, 'source seal test refusal'); END;",
    )?;
    check!(matches!(
        catalog.commit_prepared_source_with_seal_v1(
            changed.clone(),
            &changed_seal,
            &mut actions,
            &mut admission_budget(),
        ),
        Err(IndexError::Storage(message)) if message.contains("source seal test refusal")
    ));
    check_eq!(fixture_current_view(&catalog)?, full_view);
    check_eq!(
        inspect_with_test_budget(&catalog, changed.attempt.operation)?,
        OperationStatus::Pending(changed.attempt)
    );
    {
        let guard = catalog.lock()?;
        let stored: i64 = guard.query_row(
            "SELECT count(*) FROM native_published_source_seal_v1",
            [],
            |row| row.get(0),
        )?;
        check_eq!(stored, 1);
        guard.execute_batch("DROP TRIGGER temp.refuse_seal_insert")?;
    }
    let changed_view = changed.next.identity;
    let changed_published = catalog
        .commit_prepared_source_with_seal_v1(
            changed,
            &changed_seal,
            &mut actions,
            &mut admission_budget(),
        )?
        .require_exact_v1(&catalog, changed_seal.binding)?;
    check_eq!(changed_published, changed_view);
    let changed_custody = catalog.release_terminal_custody(
        changed_seal.binding.attempt.operation,
        256,
        &mut admission_budget(),
    )?;
    check!(!changed_custody.has_more);
    let selected_manifest = catalog.select_native_boot_manifest(
        changed_seal.binding.attempt.operation,
        &mut protected_budget_v1(),
    )?;
    check_eq!(
        selected_manifest.operation.key,
        changed_seal.binding.attempt.operation
    );
    check_eq!(selected_manifest.publication.identity, changed_view);
    let path = checkpoint_private_catalog(catalog)?;

    let check_terminal = |catalog: &SqliteCatalog| -> TestResult {
        for approved in [&full_seal, &changed_seal] {
            let binding = approved.binding;
            let operation = binding.attempt.operation;
            check_eq!(
                catalog.read_published_source_seal_v1(
                    operation,
                    binding.immutable_request,
                    &mut protected_budget_v1(),
                )?,
                NativePublishedSourceSealV1 {
                    binding,
                    input_context_digest: approved.input_context_digest,
                    staged_snapshot: approved.staged_snapshot,
                }
            );
            check_eq!(
                catalog.read_published_source_seal_v1(
                    operation,
                    ObjectRef(digest_id(240)),
                    &mut protected_budget_v1(),
                ),
                Err(IndexError::DigestConflict)
            );
            let (readback, memory) = catalog.read_published_source_history_v1(
                operation,
                binding.immutable_request,
                &mut protected_budget_v1(),
            )?;
            check_eq!(readback.binding, binding);
            check_eq!(Some(&readback.history), approved.history.as_ref());
            let full_identity_bytes = "repo-a".len() + "rev-1".len();
            let expected_identity_bytes = match binding.seal.role {
                NativePreparedSourceSealRoleV1::InitialFull => full_identity_bytes,
                NativePreparedSourceSealRoleV1::Changed => {
                    full_identity_bytes + "repo-a".len() + "rev-2".len()
                }
            };
            check_eq!(
                memory.as_ref().map(|lease| lease.bytes()),
                Some(expected_identity_bytes as u64)
            );
            check!(matches!(
                catalog.read_published_source_history_v1(
                    operation,
                    ObjectRef(digest_id(240)),
                    &mut protected_budget_v1(),
                ),
                Err(IndexError::DigestConflict)
            ));
        }
        check_eq!(
            catalog.read_published_source_seal_v1(
                legacy.key,
                legacy.request,
                &mut protected_budget_v1(),
            ),
            Err(IndexError::SnapshotUnavailable)
        );
        check!(matches!(
            catalog.read_published_source_history_v1(
                legacy.key,
                legacy.request,
                &mut protected_budget_v1(),
            ),
            Err(IndexError::SnapshotUnavailable)
        ));
        Ok(())
    };

    let mut read_count = 0;
    let mut legacy_seen = false;
    let catalog_readback = verify_native_source_root_publications_v1(
        root.path(),
        &SnapshotReadIo::default(),
        workspace(),
        &mut protected_budget_v1(),
        |snapshot, reader, head, operation, _, budget| {
            if head.identity != changed_view {
                return Err(IndexError::DigestConflict);
            }
            for (seal, result) in [
                (
                    &full_seal,
                    Ok((full_seal.binding, full_seal.structural_root)),
                ),
                (&changed_seal, Err(IndexError::DigestConflict)),
            ] {
                let binding = seal.binding;
                if binding.attempt.operation != operation.key {
                    continue;
                }
                let expected = IndependentRecoverySourceCustodyV1 {
                    operation: *operation,
                    attempt: binding.attempt,
                    prior_view: binding.prior_view,
                    target_view: binding.published_view,
                    staged_source_sha256: seal.staged_snapshot,
                    target_source_cut: seal.input_context_digest,
                };
                let claim = binding.prepared_claim_digest;
                if reader.require_independent_full_product_custody_v1(&expected, claim, budget)
                    != result
                {
                    return Err(IndexError::DigestConflict);
                }
                if result.is_ok() {
                    if reader
                        .require_independent_full_source_custody_v1(&expected, claim, budget)?
                        != binding
                    {
                        return Err(IndexError::DigestConflict);
                    }
                    for (candidate, claim) in [
                        (expected, digest_id(240)),
                        (
                            IndependentRecoverySourceCustodyV1 {
                                staged_source_sha256: digest_id(241),
                                ..expected
                            },
                            claim,
                        ),
                        (
                            IndependentRecoverySourceCustodyV1 {
                                target_source_cut: digest_id(242),
                                ..expected
                            },
                            claim,
                        ),
                        (
                            IndependentRecoverySourceCustodyV1 {
                                attempt: AttemptRef {
                                    fence: binding.attempt.fence + 1,
                                    ..binding.attempt
                                },
                                ..expected
                            },
                            claim,
                        ),
                    ] {
                        if reader
                            .require_independent_full_source_custody_v1(&candidate, claim, budget)
                            .err()
                            != Some(IndexError::DigestConflict)
                        {
                            return Err(IndexError::DigestConflict);
                        }
                    }
                }
            }
            for expected in [full_seal.binding, changed_seal.binding] {
                if expected.attempt.operation == operation.key {
                    if !matches!(
                        snapshot.require_source_seal_coverage_v1(false),
                        Err(IndexError::SnapshotUnavailable)
                    ) {
                        return Err(IndexError::DigestConflict);
                    }
                    snapshot.require_source_seal_coverage_v1(true)?;
                    let actual = reader.published_source_seal_v1(
                        operation.key,
                        operation.request,
                        budget,
                    )?;
                    if actual != expected {
                        return Err(IndexError::DigestConflict);
                    }
                    reader.require_original_source_seal_v1(&expected, budget)?;
                    let mut stale_attempt = expected;
                    stale_attempt.attempt.attempt.0[0] ^= 1;
                    let mut stale_fence = expected;
                    stale_fence.attempt.fence += 1;
                    let mut foreign_claim = expected;
                    foreign_claim.prepared_claim_digest.0[0] ^= 1;
                    let mut foreign_request = expected;
                    foreign_request.immutable_request.0.0[0] ^= 1;
                    let mut foreign_prior_view = expected;
                    foreign_prior_view.prior_view.digest.0[0] ^= 1;
                    let mut foreign_published_view = expected;
                    foreign_published_view.published_view.digest.0[0] ^= 1;
                    let mut foreign_prior_cut = expected;
                    foreign_prior_cut.prior_source = expected.published_source;
                    let mut foreign_published_cut = expected;
                    foreign_published_cut.published_source = expected.prior_source;
                    let mut stale_snapshot = expected;
                    stale_snapshot.seal.target_snapshot += 1;
                    let mut foreign_storage_root = expected;
                    foreign_storage_root.seal.storage_root.0[0] ^= 1;
                    let mut foreign_transition = expected;
                    foreign_transition.seal.transition.0[0] ^= 1;
                    let mut foreign_role = expected;
                    foreign_role.seal.role = match expected.seal.role {
                        NativePreparedSourceSealRoleV1::InitialFull => {
                            NativePreparedSourceSealRoleV1::Changed
                        }
                        NativePreparedSourceSealRoleV1::Changed => {
                            NativePreparedSourceSealRoleV1::InitialFull
                        }
                    };
                    assert_ne!(expected.prior_source, expected.published_source);
                    for (axis, foreign) in [
                        ("attempt", stale_attempt),
                        ("fence", stale_fence),
                        ("Prepared claim", foreign_claim),
                        ("request", foreign_request),
                        ("prior view", foreign_prior_view),
                        ("published view", foreign_published_view),
                        ("prior cut", foreign_prior_cut),
                        ("published cut", foreign_published_cut),
                        ("snapshot", stale_snapshot),
                        ("storage root", foreign_storage_root),
                        ("transition", foreign_transition),
                        ("role", foreign_role),
                    ] {
                        assert_eq!(
                            reader.require_original_source_seal_v1(&foreign, budget),
                            Err(IndexError::DigestConflict),
                            "{axis}"
                        );
                    }
                    if !matches!(
                        reader.published_source_seal_v1(
                            operation.key,
                            ObjectRef(digest_id(240)),
                            budget,
                        ),
                        Err(IndexError::DigestConflict)
                    ) {
                        return Err(IndexError::DigestConflict);
                    }
                    read_count += 1;
                }
            }
            if operation.key == legacy.key {
                legacy_seen = true;
                if !matches!(
                    reader.published_source_seal_v1(operation.key, operation.request, budget),
                    Err(IndexError::SnapshotUnavailable)
                ) {
                    return Err(IndexError::DigestConflict);
                }
            }
            Ok(())
        },
    )?;
    check_eq!(catalog_readback.current_head.identity, changed_view);
    drop(catalog_readback);
    check_eq!(read_count, 2);
    check!(legacy_seen);
    let last = changed_seal.binding;
    let product_root = |view| {
        verify_native_published_source_product_root_v1(
            root.path(),
            &SnapshotReadIo::default(),
            (last.attempt.operation, last.immutable_request, view),
            None,
            &mut protected_budget_v1(),
        )
    };
    check_eq!(product_root(changed_view)?, changed_seal.structural_root);
    check_eq!(
        product_root(full_view.identity),
        Err(IndexError::DigestConflict)
    );
    let recovery_roots = || {
        let db = Connection::open(&path).map_err(|error| sql(&error))?;
        read_only::verify_retained_product_roots_v1(&db, &mut protected_budget_v1())
    };
    recovery_roots()?;
    let replace_retained_root = |view: ViewRef, replacement, expected_deleted| -> TestResult {
        let db = Connection::open(&path)?;
        let deleted = db.execute(
            "DELETE FROM native_private_product_view_root_v1
             WHERE workspace=?1 AND epoch=?2 AND sequence=?3",
            params![
                workspace_key(view.workspace)?,
                int(view.epoch)?,
                int(view.sequence)?,
            ],
        )?;
        check_eq!(deleted, expected_deleted);
        if let Some((operation, root)) = replacement {
            private_product_observation::attach_view_root(
                &db,
                view,
                operation,
                root,
                &mut admission_budget(),
            )?;
        }
        db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
        Ok(())
    };
    let changed_root = (last.attempt.operation, changed_seal.structural_root);
    let full_root = (
        full_seal.binding.attempt.operation,
        full_seal.structural_root,
    );
    replace_retained_root(changed_view, None, 1)?;
    check_eq!(
        product_root(changed_view),
        Err(IndexError::SnapshotUnavailable)
    );
    check_eq!(recovery_roots(), Err(IndexError::SnapshotUnavailable));
    let mut reopened = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
    check_terminal(&reopened)?;
    reopened.close_checked()?;
    // A valid custody checksum for this view cannot authorize another seal's root.
    replace_retained_root(changed_view, Some((changed_root.0, full_root.1)), 0)?;
    check_eq!(product_root(changed_view), Err(IndexError::DigestConflict));
    check_eq!(recovery_roots(), Err(IndexError::DigestConflict));
    replace_retained_root(changed_view, Some(changed_root), 1)?;
    check_eq!(product_root(changed_view)?, changed_seal.structural_root);
    // A missing older view's Product row cannot hide an independent role.
    replace_retained_root(full_view.identity, None, 1)?;
    check_eq!(recovery_roots(), Err(IndexError::SnapshotUnavailable));
    // Two valid checksums with exchanged operation owners must fail even with exact objects.
    replace_retained_root(changed_view, Some((full_root.0, changed_root.1)), 1)?;
    replace_retained_root(full_view.identity, Some((changed_root.0, full_root.1)), 0)?;
    check_eq!(product_root(changed_view), Err(IndexError::DigestConflict));
    check_eq!(recovery_roots(), Err(IndexError::DigestConflict));
    replace_retained_root(full_view.identity, None, 1)?;
    replace_retained_root(changed_view, Some(changed_root), 1)?;
    replace_retained_root(full_view.identity, Some(full_root), 0)?;
    recovery_roots()?;
    // A matching observation and index row still have to match the Source seal.
    let db = Connection::open(&path)?;
    let original = private_product_observation::read_row(
        &db,
        full_root.0,
        private_product_observation::ObservationReadV1::PublishedEvidence,
        &mut protected_budget_v1(),
    )?
    .ok_or(IndexError::SnapshotUnavailable)?;
    let rebound = PrivateProductObservationV1 {
        structural_root: changed_root.1,
        ..original.clone()
    };
    private_product_observation::replace_fixture_payload_v1(
        &db,
        &rebound,
        private_product_observation::ObservationReadV1::PublishedEvidence,
    )?;
    replace_retained_root(full_view.identity, Some((full_root.0, changed_root.1)), 1)?;
    check_eq!(recovery_roots(), Err(IndexError::DigestConflict));
    private_product_observation::replace_fixture_payload_v1(
        &db,
        &original,
        private_product_observation::ObservationReadV1::PublishedEvidence,
    )?;
    replace_retained_root(full_view.identity, Some(full_root), 1)?;
    recovery_roots()?;
    drop(db);
    let catalog = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
    let view = full_view.identity;
    check_eq!(
        catalog.advance_exact_history_floor(
            view.workspace,
            view.epoch,
            changed_view.sequence,
            &mut admission_budget(),
        )?,
        changed_view.sequence
    );
    let retired = catalog.retire_exact_history_page(
        view.workspace,
        view.epoch,
        None,
        8,
        &mut admission_budget(),
    )?;
    check!(retired.retired > 0);
    {
        let guard = catalog.lock()?;
        check_eq!(
            boot_record::load_publication(&guard, view, &mut admission_budget()),
            Err(IndexError::SnapshotUnavailable)
        );
    }
    let path = checkpoint_private_catalog(catalog)?;
    let mut reopened = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
    check_terminal(&reopened)?;
    let changed_metadata = reopened.published_view_metadata(
        changed_seal.binding.attempt.operation,
        &mut protected_budget_v1(),
    )?;
    let (later, later_seal) = prepare_source(
        &reopened,
        &changed_metadata,
        3,
        NativePreparedSourceSealRoleV1::Changed,
    )?;
    let later_sequence = later.next.identity.sequence;
    reopened.commit_prepared_source_with_seal_v1(
        later,
        &later_seal,
        &mut actions,
        &mut admission_budget(),
    )?;
    reopened.advance_exact_history_floor(
        changed_view.workspace,
        changed_view.epoch,
        later_sequence,
        &mut admission_budget(),
    )?;
    reopened.retire_exact_history_page(
        changed_view.workspace,
        changed_view.epoch,
        None,
        8,
        &mut admission_budget(),
    )?;
    {
        let guard = reopened.lock()?;
        check_eq!(
            boot_record::load_publication(&guard, changed_view, &mut admission_budget()),
            Err(IndexError::SnapshotUnavailable)
        );
    }
    reopened.close_checked()?;
    let mut reopened = SqliteCatalog::open(root.path(), Duration::from_secs(1))?;
    check_terminal(&reopened)?;
    check!(matches!(
        reopened.read_published_source_history_v1(
            later_seal.binding.attempt.operation,
            later_seal.binding.immutable_request,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::SnapshotUnavailable)
    ));
    reopened.close_checked()?;
    // An older reader may see the original legacy publications, but a sealed
    // root with its new table missing must never be opened as an old root.
    let db = Connection::open(&path)?;
    db.execute_batch("DROP TABLE native_published_source_seal_v1")?;
    drop(db);
    let result = SqliteCatalog::open(root.path(), Duration::from_secs(1));
    check!(matches!(
        result,
        Err(CoreError::Typed {
            code: quanta_index_contract::SearchPlaneErrorCodeV2::StateRootFormatUnsupported,
            ..
        })
    ));
    Ok(())
}
