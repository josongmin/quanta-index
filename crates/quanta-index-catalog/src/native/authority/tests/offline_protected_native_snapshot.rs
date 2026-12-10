use super::offline_protected_routes::{
    in_second_workspace, protected_budget_v1, route_set, second_workspace, stage_routes,
    two_published_heads,
};
use super::*;
use crate::io_admission::{CatalogIoScope, CatalogReadOnlyIoAdmission};
use quanta_index_core::index::{
    MemoryLease, MemoryLeaseOwner, MemoryLifetime, MemoryScope, MemoryScopePort,
};
use std::sync::{
    Arc,
    atomic::{AtomicU64, AtomicUsize, Ordering},
};

#[derive(Clone, Default)]
struct SnapshotMemory(Arc<AtomicU64>);

impl MemoryLeaseOwner for SnapshotMemory {
    fn release(&self, bytes: u64) {
        assert!(
            self.0
                .fetch_update(Ordering::AcqRel, Ordering::Acquire, |live| live
                    .checked_sub(bytes))
                .is_ok()
        );
    }
}

impl MemoryScopePort for SnapshotMemory {
    fn reserve(&self, bytes: u64, _: MemoryLifetime) -> Result<MemoryLease, IndexError> {
        let _previous_live = self.0.fetch_add(bytes, Ordering::AcqRel);
        Ok(MemoryLease::new(bytes, Arc::new(self.clone())))
    }
}

#[derive(Default)]
pub(super) struct SnapshotReadIo {
    entered: Arc<AtomicUsize>,
    active: Arc<AtomicUsize>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fd_directory: Option<std::path::PathBuf>,
}

struct SnapshotReadScope(Arc<AtomicUsize>);

impl Drop for SnapshotReadScope {
    fn drop(&mut self) {
        assert_eq!(self.0.fetch_sub(1, Ordering::AcqRel), 1);
    }
}

impl CatalogIoScope for SnapshotReadScope {
    fn is_capacity_refusal(&self, _: &rusqlite::Error) -> bool {
        false
    }
}

impl CatalogReadOnlyIoAdmission for SnapshotReadIo {
    fn enter_named_read_only_scope(
        &self,
        _: &quanta_index_core::RequestBudgetV1,
        _: u64,
        _: u64,
    ) -> Option<(&str, Box<dyn CatalogIoScope>)> {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if self.fd_directory.is_some() {
            return None;
        }
        let _previous_entries = self.entered.fetch_add(1, Ordering::AcqRel);
        assert_eq!(self.active.fetch_add(1, Ordering::AcqRel), 0);
        Some((
            "unix",
            Box::new(SnapshotReadScope(Arc::clone(&self.active))),
        ))
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn with_protected_catalog_directory_v1(
        &self,
        directory: &std::path::Path,
        _: &quanta_index_core::RequestBudgetV1,
        needs_wal: bool,
        visit: &mut dyn FnMut(&std::fs::File),
    ) -> Result<bool, IndexError> {
        let Some(expected) = self.fd_directory.as_deref() else {
            return Ok(false);
        };
        assert_eq!(directory, expected);
        assert_eq!(
            needs_wal,
            expected
                .join(format!("{}-wal", crate::CATALOG_FILE_NAME))
                .exists()
        );
        let fd = std::fs::File::open(expected)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
        let _prior = self.entered.fetch_add(1, Ordering::AcqRel);
        assert_eq!(self.active.fetch_add(1, Ordering::AcqRel), 0);
        let _scope = SnapshotReadScope(Arc::clone(&self.active));
        visit(&fd);
        Ok(true)
    }
}

#[test]
fn offline_source_scrub_schedule_observes_absence_and_refuses_forgery() -> TestResult {
    let root = tempfile::tempdir()?;
    let (catalog, _primary_operation, _primary, _source_operation, _source) =
        two_published_heads(root.path())?;
    let path = checkpoint_private_catalog(catalog)?;
    let io = SnapshotReadIo::default();
    check_eq!(
        read_only::inspect_native_source_scrub_schedule_v1(
            root.path(),
            &io,
            &mut protected_budget_v1(),
        )?,
        None
    );
    let schedule = NativeSourceScrubSchedule {
        completed_cycles: 0,
        unresolved_views: 0,
        last_cycle_unresolved_views: 0,
        position: NativeSourceScrubSchedulePosition::Scanning {
            scope: None,
            after_sequence: None,
            active: None,
        },
    };
    let catalog = open(root.path())?;
    catalog.compare_exchange_source_scrub_schedule(None, schedule, &mut protected_budget_v1())?;
    check_eq!(checkpoint_private_catalog(catalog)?, path);
    check_eq!(
        read_only::inspect_native_source_scrub_schedule_v1(
            root.path(),
            &io,
            &mut protected_budget_v1(),
        )?,
        Some(schedule)
    );
    let connection = rusqlite::Connection::open(&path)?;
    check_eq!(
        connection.execute(
            "UPDATE native_source_scrub_schedule_v1 SET payload=x'7b7d' WHERE id=1",
            [],
        )?,
        1
    );
    drop(connection);
    check!(matches!(
        read_only::inspect_native_source_scrub_schedule_v1(
            root.path(),
            &io,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::Storage(_))
    ));
    let connection = rusqlite::Connection::open(&path)?;
    check_eq!(
        connection.execute("DELETE FROM native_source_scrub_schedule_v1 WHERE id=1", [])?,
        1
    );
    drop(connection);
    let catalog = open(root.path())?;
    check!(matches!(
        catalog.source_scrub_schedule(&mut protected_budget_v1()),
        Err(IndexError::Storage(_))
    ));
    check_eq!(checkpoint_private_catalog(catalog)?, path);
    check!(matches!(
        read_only::inspect_native_source_scrub_schedule_v1(
            root.path(),
            &io,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::Storage(_))
    ));
    Ok(())
}

#[test]
fn published_catalog_rejects_unknown_state_version_on_writer_and_offline_replay() -> TestResult {
    use quanta_index_contract::index::NATIVE_INDEX_STATE_VERSION;

    let root = tempfile::tempdir()?;
    let (catalog, operation, publication, _, _) = two_published_heads(root.path())?;
    let path = checkpoint_private_catalog(catalog)?;
    let io = SnapshotReadIo::default();
    let replay = || {
        read_only::verify_native_published_operation(
            root.path(),
            &io,
            operation.key,
            &mut protected_budget_v1(),
        )
    };
    let state_version = i64::from(NATIVE_INDEX_STATE_VERSION);
    let future_version = state_version + 1;

    // SQLite's application version is not the Native format authority.
    let db = rusqlite::Connection::open(&path)?;
    db.pragma_update(None, "user_version", future_version)?;
    drop(db);
    check_eq!(checkpoint_private_catalog(open(root.path())?)?, path);
    let baseline = replay()?;
    check_eq!(baseline.operation(), &operation);
    check_eq!(baseline.publication(), publication.identity);
    drop(baseline);

    let db = rusqlite::Connection::open(&path)?;
    db.pragma_update(None, "user_version", state_version)?;
    // Leave the real current digest and nonce in place. The reader must
    // reject the version field even if the current digest still verifies.
    check_eq!(
        db.execute(
            "UPDATE native_capture_format_v1 SET state_version=?1 WHERE singleton=1",
            [future_version],
        )?,
        1
    );
    drop(db);
    let before = std::fs::read(&path)?;

    check!(matches!(replay(), Err(IndexError::RebuildRequired)));
    check!(matches!(
        open(root.path()),
        Err(CoreError::Typed {
            code: quanta_index_contract::SearchPlaneErrorCodeV2::StateRootFormatUnsupported,
            ..
        })
    ));
    check_eq!(std::fs::read(&path)?, before);
    let db = rusqlite::Connection::open(&path)?;
    check_eq!(
        db.query_row(
            "SELECT state_version FROM native_capture_format_v1 WHERE singleton=1",
            [],
            |row| row.get::<_, i64>(0),
        )?,
        future_version
    );
    check_eq!(io.active.load(Ordering::Acquire), 0);

    check_eq!(
        db.execute(
            "UPDATE native_capture_format_v1 SET state_version=?1 WHERE singleton=1",
            [state_version],
        )?,
        1
    );
    drop(db);
    let restored = replay()?;
    check_eq!(restored.operation(), &operation);
    check_eq!(restored.publication(), publication.identity);
    Ok(())
}

#[test]
fn public_snapshot_visitor_runs_after_catalog_scope_and_keeps_rows_funded() -> TestResult {
    check_public_snapshot_visitor(|_| SnapshotReadIo::default())
}

#[cfg(target_os = "linux")]
#[test]
fn protected_fd_snapshot_visitor_runs_after_catalog_scope_and_keeps_rows_funded() -> TestResult {
    check_public_snapshot_visitor(|directory| SnapshotReadIo {
        fd_directory: Some(directory.to_path_buf()),
        ..SnapshotReadIo::default()
    })
}

#[cfg(target_os = "macos")]
#[test]
fn portable_snapshot_visitor_runs_after_catalog_scope_and_keeps_rows_funded() -> TestResult {
    check_public_snapshot_visitor(|directory| SnapshotReadIo {
        fd_directory: Some(directory.to_path_buf()),
        ..SnapshotReadIo::default()
    })
}

#[test]
fn selected_scope_read_distinguishes_head_states_and_tolerates_pending_ingress() -> TestResult {
    let root = tempfile::tempdir()?;
    let (catalog, primary_operation, primary, source_operation, source) =
        two_published_heads(root.path())?;
    let mut routes = route_set(primary_operation, primary.clone(), source_operation, source)?;
    let _primary_outside_protected_set = routes.heads.remove(0);
    routes.validate()?;
    let (ingress, route_ref) = stage_routes(&catalog, &routes, operation(20_013, 215).key)?;
    let selected = catalog.select_native_boot_manifest_with_protected_routes_if_current(
        primary_operation.key,
        route_ref,
        &routes,
        ingress,
        &mut protected_budget_v1(),
    )?;
    let _path = checkpoint_private_catalog(catalog)?;

    let io = SnapshotReadIo::default();
    let mut budget = protected_budget_v1();
    check!(read_only::verify_native_boot_scope_selected_view_v1(
        root.path(),
        &io,
        &selected,
        primary.identity.workspace,
        primary.identity.epoch,
        Some(&primary),
        &mut budget,
    )?);
    let mut absent = primary.identity.workspace;
    absent.slot = SlotId(id(250));
    check!(!read_only::verify_native_boot_scope_selected_view_v1(
        root.path(),
        &io,
        &selected,
        absent,
        primary.identity.epoch,
        None,
        &mut budget,
    )?);
    let inactive_epoch = primary
        .identity
        .epoch
        .checked_add(1)
        .ok_or("epoch overflow")?;
    check!(!read_only::verify_native_boot_scope_selected_view_v1(
        root.path(),
        &io,
        &selected,
        primary.identity.workspace,
        inactive_epoch,
        None,
        &mut budget,
    )?);
    check!(matches!(
        read_only::verify_native_boot_scope_selected_view_v1(
            root.path(),
            &io,
            &selected,
            primary.identity.workspace,
            primary.identity.epoch,
            None,
            &mut budget,
        ),
        Err(IndexError::Conflict)
    ));
    check_eq!(io.active.load(Ordering::Acquire), 0);

    let pending_catalog = SqliteCatalog::open(root.path(), std::time::Duration::from_secs(1))?;
    let _pending = pending_catalog.open_ingress(operation(20_014, 216).key)?;
    let _path = checkpoint_private_catalog(pending_catalog)?;
    let entered_before = io.entered.load(Ordering::Acquire);
    let mut pending_budget = protected_budget_v1();
    let current = read_only::visit_native_boot_scope_current_view_v1(
        root.path(),
        &io,
        &selected,
        primary.identity.workspace,
        &mut pending_budget,
        |head, budget| {
            budget.checkpoint()?;
            Ok(head.map(|view| view.identity))
        },
    )?;
    check_eq!(current, Some(primary.identity));
    check_eq!(io.entered.load(Ordering::Acquire), entered_before + 1);
    check_eq!(io.active.load(Ordering::Acquire), 0);
    Ok(())
}

pub(super) fn checkpoint_private_catalog(
    mut catalog: SqliteCatalog,
) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt;

    let path = catalog.path().to_path_buf();
    catalog
        .lock()?
        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
    catalog.close_checked()?;
    let wal_path = path.with_file_name(format!(
        "{}-wal",
        path.file_name().ok_or("catalog name")?.to_string_lossy()
    ));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    if wal_path.try_exists()? {
        check_eq!(std::fs::metadata(&wal_path)?.len(), 0);
        std::fs::set_permissions(&wal_path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(path)
}

fn check_public_snapshot_visitor(
    io: impl FnOnce(&std::path::Path) -> SnapshotReadIo,
) -> TestResult {
    let root = tempfile::tempdir()?;
    let (catalog, primary_operation, primary, source_operation, source) =
        two_published_heads(root.path())?;
    let mut routes = route_set(primary_operation, primary, source_operation, source)?;
    let _primary_outside_protected_set = routes.heads.remove(0);
    routes.validate()?;
    let (ingress, route_ref) = stage_routes(&catalog, &routes, operation(20_013, 215).key)?;
    let selected = catalog.select_native_boot_manifest_with_protected_routes_if_current(
        primary_operation.key,
        route_ref,
        &routes,
        ingress,
        &mut protected_budget_v1(),
    )?;
    let path = checkpoint_private_catalog(catalog)?;
    let io = io(path.parent().ok_or("catalog directory")?);
    let memory = SnapshotMemory::default();
    let mut budget = admission_budget();
    budget.bind_memory_scope(Some(MemoryScope::new(Arc::new(memory.clone()))));
    let expected_snapshot = read_only::visit_native_protected_snapshot_rows_v1(
        root.path(),
        &io,
        &selected,
        &routes,
        &mut budget,
        |snapshot, _budget| {
            assert_eq!(io.entered.load(Ordering::Acquire), 1);
            assert_eq!(io.active.load(Ordering::Acquire), 0);
            // The fixture's row backing is small. A live connection alone
            // would retain at least the fixed 2 MiB verification reservation.
            let live = memory.0.load(Ordering::Acquire);
            assert!((1..2 * 1024 * 1024).contains(&live));
            assert_eq!(snapshot.source_routes, route_ref);
            let payload = serde_json::to_vec(snapshot)
                .map_err(|error| IndexError::Storage(error.to_string()))?;
            quanta_index_contract::index::native_immutable_object_ref_v1(&payload, &snapshot.roots)
                .ok_or(IndexError::DigestConflict)
        },
    )?;
    check_eq!(io.active.load(Ordering::Acquire), 0);
    check_eq!(memory.0.load(Ordering::Acquire), 0);
    read_only::visit_native_protected_snapshot_with_plan_v1(
        root.path(),
        &io,
        &selected,
        &routes,
        &mut budget,
        |snapshot, plan, _budget| {
            assert_eq!(io.entered.load(Ordering::Acquire), 2);
            assert_eq!(io.active.load(Ordering::Acquire), 0);
            assert!(memory.0.load(Ordering::Acquire) > 0);
            assert_eq!(snapshot.source_routes, route_ref);
            assert_eq!(plan.reference_v1(), expected_snapshot);
            Ok(())
        },
    )?;
    let witness = read_only::read_native_protected_snapshot_witness_v1(
        root.path(),
        &io,
        &selected,
        &routes,
        &mut budget,
    )?;
    check_eq!(witness.origin_v1().snapshot, expected_snapshot);
    check_eq!(
        witness.object_references_v1().collect::<Vec<_>>(),
        [expected_snapshot]
    );
    check_eq!(io.entered.load(Ordering::Acquire), 3);
    check_eq!(io.active.load(Ordering::Acquire), 0);
    check_eq!(memory.0.load(Ordering::Acquire), 0);
    Ok(())
}

#[test]
fn selected_native_snapshot_omits_obsolete_source_member_but_keeps_source_metadata() -> TestResult {
    let root = tempfile::tempdir()?;
    let (catalog, primary_operation, primary, _previous_operation, previous) =
        two_published_heads(root.path())?;

    let mut source_operation = operation(20_010, 210);
    source_operation.key.workspace = second_workspace();
    source_operation.source_mode = SourceOperationMode::Advance;
    let event = SourceEvent {
        producer: source_operation.key.producer,
        stream: source_operation.key.stream,
        stream_epoch: source_operation.key.stream_epoch,
        predecessor: 0,
        sequence: 1,
        payload: digest_id(211),
    };
    let source_attempt = admit_new_events(&catalog, source_operation, &[event])?;
    let frontier = object(212, vec![]);
    let source_member = object(213, vec![]);
    reserve_confirm(
        &catalog,
        source_attempt,
        &[frontier.clone(), source_member.clone()],
    )?;
    let mut source_view =
        in_second_workspace(view(2, previous.profile, Some(source_member.reference)));
    source_view.source.frontiers = MapRoot(Some(frontier.reference));
    source_view.identity.digest = source_view.identity_digest()?;
    check_eq!(
        commit_empty(
            &catalog,
            PreparedPublication {
                attempt: source_attempt,
                expected: previous.identity,
                next: source_view.clone(),
                work_actions: WorkActionSet::empty(),
                complete_work: None,
                source_events: vec![event],
                projection_events: vec![],
                expected_source: Some(previous.source),
                source_mode: SourceOperationMode::Advance,
            },
        )?,
        OperationStatus::Published(source_view.identity)
    );

    let mut effective_operation = operation(20_011, 214);
    effective_operation.key.workspace = second_workspace();
    let effective_attempt = admit_new(&catalog, effective_operation)?;
    let effective_member = object(215, vec![]);
    reserve_confirm(
        &catalog,
        effective_attempt,
        std::slice::from_ref(&effective_member),
    )?;
    let mut effective_view = in_second_workspace(view(
        3,
        source_view.profile,
        Some(effective_member.reference),
    ));
    effective_view.source = source_view.source;
    effective_view.identity.digest = effective_view.identity_digest()?;
    check_eq!(
        publish(
            &catalog,
            effective_attempt,
            &source_view,
            effective_view.clone(),
        )?,
        OperationStatus::Published(effective_view.identity)
    );

    let mut routes = route_set(primary_operation, primary, source_operation, source_view)?;
    let _primary_outside_protected_set = routes.heads.remove(0);
    routes.heads[0].operation = effective_operation;
    routes.heads[0].publication = effective_view;
    routes.validate()?;
    check!(!routes.children()?.contains(&source_member.reference));
    check!(routes.children()?.contains(&effective_member.reference));
    let (ingress, route_ref) = stage_routes(&catalog, &routes, operation(20_012, 216).key)?;
    let selected = catalog.select_native_boot_manifest_with_protected_routes_if_current(
        primary_operation.key,
        route_ref,
        &routes,
        ingress,
        &mut protected_budget_v1(),
    )?;
    let root_nonce = catalog.native_root_nonce(&mut protected_budget_v1())?;
    let guard = catalog.lock()?;
    read_only::visit_native_protected_snapshot_connection_v1(
        &guard,
        root_nonce,
        &selected,
        &routes,
        &mut protected_budget_v1(),
        |snapshot, _budget| {
            if snapshot.roots.contains(&source_member.reference)
                || !snapshot.roots.contains(&effective_member.reference)
                || !snapshot.roots.contains(&source_operation.request)
                || !snapshot
                    .roots
                    .contains(&routes.heads[0].source_publication.profile)
                || !snapshot.roots.contains(&frontier.reference)
            {
                return Err(IndexError::DigestConflict);
            }
            let mut source_row_preserved = false;
            for payload in &snapshot.operation_rows {
                let row: OperationRow = decode(payload)?;
                if row.immutable.key == source_operation.key {
                    source_row_preserved = row.immutable == source_operation
                        && row.status
                            == OperationStatus::Published(
                                routes.heads[0].source_publication.identity,
                            )
                        && row.published_view.as_ref() == Some(&routes.heads[0].source_publication);
                }
            }
            if !source_row_preserved {
                return Err(IndexError::DigestConflict);
            }
            Ok(())
        },
    )?;
    Ok(())
}

#[test]
fn selected_native_snapshot_exports_terminal_ledger_and_survives_retired_request() -> TestResult {
    let root = tempfile::tempdir()?;
    let (catalog, primary_operation, primary, prior_source_operation, prior_source) =
        two_published_heads(root.path())?;

    let mut source_operation = operation(20_010, 210);
    source_operation.key.workspace = second_workspace();
    source_operation.source_mode = SourceOperationMode::Advance;
    let event = SourceEvent {
        producer: source_operation.key.producer,
        stream: source_operation.key.stream,
        stream_epoch: source_operation.key.stream_epoch,
        predecessor: 0,
        sequence: 1,
        payload: digest_id(211),
    };
    let attempt = admit_new_events(&catalog, source_operation, &[event])?;
    let frontier = object(212, vec![]);
    reserve_confirm(&catalog, attempt, std::slice::from_ref(&frontier))?;
    let mut current = in_second_workspace(view(2, prior_source.profile, None));
    current.source.frontiers = MapRoot(Some(frontier.reference));
    current.identity.digest = current.identity_digest()?;
    check_eq!(
        commit_empty(
            &catalog,
            PreparedPublication {
                attempt,
                expected: prior_source.identity,
                next: current.clone(),
                work_actions: WorkActionSet::empty(),
                complete_work: None,
                source_events: vec![event],
                projection_events: vec![],
                expected_source: Some(prior_source.source),
                source_mode: SourceOperationMode::Advance,
            },
        )?,
        OperationStatus::Published(current.identity)
    );
    let mut refused = operation(20_011, 213);
    refused.key.workspace = second_workspace();
    refused.source_mode = SourceOperationMode::Advance;
    let refused_events = (20_u8..70)
        .map(|stream| SourceEvent {
            producer: refused.key.producer,
            stream: StreamId(id(stream)),
            stream_epoch: refused.key.stream_epoch,
            predecessor: 0,
            sequence: 1,
            payload: digest_id(stream),
        })
        .collect::<Vec<_>>();
    let refused_attempt = admit_new_events(&catalog, refused, &refused_events)?;
    check_eq!(
        catalog.refuse(refused_attempt, Refusal::InvalidInput)?,
        OperationStatus::Refused(Refusal::InvalidInput)
    );
    let direct = Connection::open(catalog.path())?;
    let retained_row_bytes: i64 = direct.query_row(
        "SELECT length(payload) FROM native_operation_v1 WHERE operation=?1",
        params![operation_key(refused.key)?],
        |row| row.get(0),
    )?;
    check!(retained_row_bytes > 4096);
    check_eq!(
        direct.execute(
            "DELETE FROM native_operation_object_v1 WHERE operation_id=(SELECT operation_id FROM native_operation_v1 WHERE operation=?1) AND object=?2",
            params![operation_key(refused.key)?, object_key(refused.request)],
        )?,
        1
    );
    check_eq!(
        direct.execute(
            "DELETE FROM native_object_v1 WHERE object=?1",
            params![object_key(refused.request)],
        )?,
        1
    );
    drop(direct);

    let mut routes = route_set(
        primary_operation,
        primary.clone(),
        source_operation,
        current,
    )?;
    let _primary_outside_protected_set = routes.heads.remove(0);
    routes.validate()?;
    let (ingress, route_ref) = stage_routes(&catalog, &routes, operation(20_012, 214).key)?;
    let selected = catalog.select_native_boot_manifest_with_protected_routes_if_current(
        primary_operation.key,
        route_ref,
        &routes,
        ingress,
        &mut protected_budget_v1(),
    )?;
    let root_nonce = catalog.native_root_nonce(&mut protected_budget_v1())?;
    let guard = catalog.lock()?;
    check_eq!(
        read_only::verify_native_published_view_connection_v1(
            &guard,
            prior_source.identity,
            Some(&routes),
            &mut protected_budget_v1(),
        )?,
        prior_source
    );
    check!(
        read_only::verify_native_published_view_connection_v1(
            &guard,
            prior_source.identity,
            None,
            &mut protected_budget_v1(),
        )
        .is_err()
    );
    check!(matches!(
        read_only::visit_native_protected_snapshot_connection_v1(
            &guard,
            root_nonce,
            &selected,
            &routes,
            &mut admission_budget(),
            |_, _| Ok(()),
        ),
        Err(IndexError::ResourceLimited)
    ));
    let snapshot = read_only::visit_native_protected_snapshot_connection_v1(
        &guard,
        root_nonce,
        &selected,
        &routes,
        &mut protected_budget_v1(),
        |snapshot, budget| {
            budget.checkpoint()?;
            if snapshot.source_root_nonce != Digest(root_nonce)
                || snapshot.source_routes != route_ref
                || snapshot.operation_rows.len() != 3
                || snapshot.event_claims.len() != 51
                || snapshot.frontiers.len() != 1
                || snapshot.source_authorities.len() != 1
                || !snapshot.roots.contains(&route_ref)
                || snapshot.roots.contains(&refused.request)
            {
                return Err(IndexError::DigestConflict);
            }
            let keys = snapshot
                .operation_rows
                .iter()
                .map(|bytes| decode::<OperationRow>(bytes).map(|row| row.immutable.key))
                .collect::<Result<Vec<_>, _>>()?;
            if !keys.contains(&prior_source_operation.key)
                || !keys.contains(&source_operation.key)
                || !keys.contains(&refused.key)
            {
                return Err(IndexError::DigestConflict);
            }
            // The fixture owns this copy after the funded visitor returns.
            Ok(snapshot.clone())
        },
    )?;
    // Independent V1 order oracle: read the held SQL rows with the original
    // payload-bearing ORDER BY queries, not the key-only snapshot scanner.
    let scope = workspace_key(second_workspace())?;
    let ordered_operations = {
        let mut statement = guard.prepare(
            "SELECT payload FROM native_operation_v1 WHERE workspace=?1 ORDER BY operation",
        )?;
        let rows = statement.query_map(params![&scope], |row| row.get::<_, Vec<u8>>(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let ordered_claims = {
        let mut statement = guard.prepare(
            "SELECT c.payload FROM native_event_claim_v1 c \
             JOIN native_operation_v1 o ON c.operation=o.operation \
             WHERE o.workspace=?1 ORDER BY c.identity",
        )?;
        let rows = statement.query_map(params![&scope], |row| row.get::<_, Vec<u8>>(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    check_eq!(snapshot.operation_rows, ordered_operations);
    check_eq!(snapshot.event_claims, ordered_claims);
    check_eq!(
        read_only::compare_native_protected_snapshot_connection_v1(
            &guard,
            &selected,
            &routes,
            &snapshot,
            &mut protected_budget_v1(),
        ),
        Ok(())
    );
    let mut missing_operation = operation(20_014, 216).key;
    missing_operation.workspace = second_workspace();
    let orphan_event = SourceEvent {
        producer: missing_operation.producer,
        stream: StreamId(id(250)),
        stream_epoch: missing_operation.stream_epoch,
        predecessor: 0,
        sequence: 1,
        payload: digest_id(217),
    };
    let orphan = EventClaim {
        operation: missing_operation,
        event: orphan_event,
        state: EventClaimState::Pending,
    };
    let orphan_identity = event_identity(missing_operation, orphan_event)?;
    let orphan_payload = encode(&orphan)?;
    let foreign_keys: bool = guard.pragma_query_value(None, "foreign_keys", |row| row.get(0))?;
    guard.pragma_update(None, "foreign_keys", false)?;
    check_eq!(
        guard.execute(
            "INSERT INTO native_event_claim_v1(identity,operation,payload,row_digest)
             VALUES (?1,?2,?3,?4)",
            params![
                &orphan_identity,
                operation_key(missing_operation)?,
                &orphan_payload,
                digest(b"qidx.native.eventclaim.v1", &orphan_payload).to_vec(),
            ],
        )?,
        1
    );
    guard.pragma_update(None, "foreign_keys", foreign_keys)?;
    check_eq!(
        read_only::compare_native_protected_snapshot_connection_v1(
            &guard,
            &selected,
            &routes,
            &snapshot,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::DigestConflict)
    );
    check_eq!(
        guard.execute(
            "DELETE FROM native_event_claim_v1 WHERE identity=?1",
            params![&orphan_identity],
        )?,
        1
    );
    let mut changed_frontier = snapshot.clone();
    let first_frontier = changed_frontier
        .frontiers
        .first_mut()
        .ok_or("missing fixture frontier")?;
    first_frontier.sequence += 1;
    check_eq!(
        read_only::compare_native_protected_snapshot_connection_v1(
            &guard,
            &selected,
            &routes,
            &changed_frontier,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::DigestConflict)
    );
    let mut reordered = snapshot.clone();
    reordered.operation_rows.swap(0, 1);
    check_eq!(
        read_only::compare_native_protected_snapshot_connection_v1(
            &guard,
            &selected,
            &routes,
            &reordered,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::DigestConflict)
    );
    let mut missing = snapshot.clone();
    check!(missing.operation_rows.pop().is_some());
    check_eq!(
        read_only::compare_native_protected_snapshot_connection_v1(
            &guard,
            &selected,
            &routes,
            &missing,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::DigestConflict)
    );
    let mut extra = snapshot.clone();
    let first_operation = snapshot
        .operation_rows
        .first()
        .ok_or("expected carried operation")?;
    extra.operation_rows.push(first_operation.clone());
    check_eq!(
        read_only::compare_native_protected_snapshot_connection_v1(
            &guard,
            &selected,
            &routes,
            &extra,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::DigestConflict)
    );
    drop(guard);

    let guard = catalog.lock()?;
    let original_frontier_digest: Vec<u8> = guard.query_row(
        "SELECT row_digest FROM native_frontier_v1 WHERE workspace=?1",
        params![&scope],
        |row| row.get(0),
    )?;
    let _changed = guard.execute(
        "UPDATE native_frontier_v1 SET row_digest=zeroblob(32) WHERE workspace=?1",
        params![workspace_key(second_workspace())?],
    )?;
    check!(matches!(
        read_only::visit_native_protected_snapshot_connection_v1(
            &guard,
            root_nonce,
            &selected,
            &routes,
            &mut protected_budget_v1(),
            |_, _| Ok(()),
        ),
        Err(IndexError::DigestConflict)
    ));
    check!(matches!(
        read_only::compare_native_protected_snapshot_connection_v1(
            &guard,
            &selected,
            &routes,
            &snapshot,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::DigestConflict)
    ));
    check_eq!(
        guard.execute(
            "UPDATE native_frontier_v1 SET row_digest=?2 WHERE workspace=?1",
            params![&scope, original_frontier_digest],
        )?,
        1
    );
    let visit_rows = || {
        read_only::visit_native_protected_snapshot_connection_v1(
            &guard,
            root_nonce,
            &selected,
            &routes,
            &mut protected_budget_v1(),
            |_, _| Ok(()),
        )
    };
    let limit = rusqlite::limits::Limit::SQLITE_LIMIT_LENGTH;
    let previous_limit = guard.set_limit(limit, 128 * 1024)?;
    check_eq!(visit_rows(), Ok(()));
    let _tight_limit = guard.set_limit(limit, previous_limit)?;
    for table in ["native_frontier_v1", "native_source_authority_v1"] {
        let original_digest: Vec<u8> = guard.query_row(
            &format!("SELECT row_digest FROM {table} WHERE workspace=?1"),
            params![&scope],
            |row| row.get(0),
        )?;
        check_eq!(
            guard.execute(
                &format!("UPDATE {table} SET row_digest=zeroblob(256 * 1024) WHERE workspace=?1"),
                params![&scope],
            )?,
            1
        );
        // A direct projection exceeds SQLite's length limit before the Rust
        // decoder runs. A bounded SQL projection yields the typed refusal.
        let _previous_limit = guard.set_limit(limit, 128 * 1024)?;
        let observed = visit_rows();
        let _tight_limit = guard.set_limit(limit, previous_limit)?;
        check_eq!(observed, Err(IndexError::DigestConflict));
        check_eq!(
            guard.execute(
                &format!("UPDATE {table} SET row_digest=?2 WHERE workspace=?1"),
                params![&scope, original_digest],
            )?,
            1
        );
    }
    Ok(())
}
