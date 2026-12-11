use super::*;
use quanta_index_contract::index::{
    NativeProtectedRepoMapHeadV1, NativeProtectedSourceHeadV1, NativeProtectedSourceRoutesV1,
    native_protected_view_marker_bytes_v1, native_protected_view_marker_ref_v1,
};

std::thread_local! {
    static ATTACHED_VIEW_ROOT_SCANS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn count_attached_view_root_scan(event: rusqlite::trace::TraceEvent<'_>) {
    if let rusqlite::trace::TraceEvent::Stmt(_, sql) = event {
        if sql.contains("FROM native_view_root_v1 AS root") {
            ATTACHED_VIEW_ROOT_SCANS.with(|count| count.set(count.get() + 1));
        }
    }
}

#[derive(Clone, Default)]
struct ProtectedTestMemoryV1 {
    live: std::sync::Arc<std::sync::atomic::AtomicU64>,
    deny_bytes: Option<u64>,
    limit_bytes: Option<u64>,
}

impl quanta_index_core::index::MemoryLeaseOwner for ProtectedTestMemoryV1 {
    fn release(&self, bytes: u64) {
        assert!(
            self.live
                .fetch_update(
                    std::sync::atomic::Ordering::AcqRel,
                    std::sync::atomic::Ordering::Acquire,
                    |live| live.checked_sub(bytes),
                )
                .is_ok(),
            "protected test memory released more than reserved",
        );
    }
}

impl quanta_index_core::index::MemoryScopePort for ProtectedTestMemoryV1 {
    fn reserve(
        &self,
        bytes: u64,
        _lifetime: quanta_index_core::index::MemoryLifetime,
    ) -> Result<quanta_index_core::index::MemoryLease, IndexError> {
        const DEFAULT_LIMIT: u64 = 64 * 1024 * 1024;
        if self.deny_bytes == Some(bytes) {
            return Err(IndexError::ResourceLimited);
        }
        let _previous_live = self
            .live
            .fetch_update(
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
                |live| {
                    live.checked_add(bytes)
                        .filter(|next| *next <= self.limit_bytes.unwrap_or(DEFAULT_LIMIT))
                },
            )
            .map_err(|_| IndexError::ResourceLimited)?;
        Ok(quanta_index_core::index::MemoryLease::new(
            bytes,
            std::sync::Arc::new(self.clone()),
        ))
    }
}

pub(super) fn protected_budget_v1() -> WorkBudget {
    let mut budget = admission_budget();
    budget.bind_memory_scope(Some(quanta_index_core::index::MemoryScope::new(
        std::sync::Arc::new(ProtectedTestMemoryV1::default()),
    )));
    budget
}

pub(super) fn second_workspace() -> WorkspaceKey {
    WorkspaceKey {
        slot: SlotId(id(236)),
        ..workspace()
    }
}

fn third_workspace() -> WorkspaceKey {
    WorkspaceKey {
        slot: SlotId(id(237)),
        ..workspace()
    }
}

fn insert_orphan_workspace_row_v1(connection: &Connection, family: &str, key: &[u8]) -> TestResult {
    let query = match family {
        "native_view_v1" => {
            "INSERT INTO native_view_v1(workspace,epoch,sequence,identity_digest,payload,row_digest)
             VALUES (?1,7,99,zeroblob(32),x'01',zeroblob(32))"
        }
        "native_frontier_v1" => {
            "INSERT INTO native_frontier_v1(workspace,producer,stream,stream_epoch,sequence,row_digest)
             VALUES (?1,zeroblob(32),zeroblob(32),1,1,zeroblob(32))"
        }
        "native_source_authority_v1" => {
            "INSERT INTO native_source_authority_v1(workspace,workspace_epoch,producer,source_epoch,row_digest)
             VALUES (?1,7,zeroblob(32),1,zeroblob(32))"
        }
        _ => return Err("unknown orphan family".into()),
    };
    check_eq!(connection.execute(query, params![key])?, 1);
    Ok(())
}

fn remove_orphan_workspace_row_v1(connection: &Connection, family: &str, key: &[u8]) -> TestResult {
    let query = match family {
        "native_view_v1" => "DELETE FROM native_view_v1 WHERE workspace=?1",
        "native_frontier_v1" => "DELETE FROM native_frontier_v1 WHERE workspace=?1",
        "native_source_authority_v1" => "DELETE FROM native_source_authority_v1 WHERE workspace=?1",
        _ => return Err("unknown orphan family".into()),
    };
    check_eq!(connection.execute(query, params![key])?, 1);
    Ok(())
}

fn insert_orphan_view_root_v1(
    connection: &Connection,
    workspace: WorkspaceKey,
    object: ObjectRef,
) -> TestResult {
    let workspace = workspace_key(workspace)?;
    let object = object_key(object);
    let digest = fields_digest(
        b"qidx.native.viewroot.v1",
        &(&workspace, 7_i64, 99_i64, &object),
    )?;
    let foreign_keys: bool =
        connection.pragma_query_value(None, "foreign_keys", |row| row.get(0))?;
    connection.pragma_update(None, "foreign_keys", false)?;
    let inserted = connection.execute(
        "INSERT INTO native_view_root_v1(workspace,epoch,sequence,object,row_digest)
         VALUES (?1,7,99,?2,?3)",
        params![&workspace, &object, &digest],
    );
    connection.pragma_update(None, "foreign_keys", foreign_keys)?;
    check_eq!(inserted?, 1);
    Ok(())
}

fn remove_orphan_view_root_v1(connection: &Connection, workspace: WorkspaceKey) -> TestResult {
    check_eq!(
        connection.execute(
            "DELETE FROM native_view_root_v1 WHERE workspace=?1 AND epoch=7 AND sequence=99",
            params![workspace_key(workspace)?],
        )?,
        1
    );
    Ok(())
}

pub(super) fn in_second_workspace(mut publication: CatalogView) -> CatalogView {
    publication.identity.workspace = second_workspace();
    publication.identity.digest = publication.identity_digest().expect("second view digest");
    publication
}

pub(super) fn two_published_heads(
    root: &Path,
) -> Result<
    (
        SqliteCatalog,
        ImmutableOperation,
        CatalogView,
        ImmutableOperation,
        CatalogView,
    ),
    Box<dyn Error>,
> {
    let (catalog, first_genesis) = setup(root)?;
    let profile = object(30, vec![]);
    let bootstrap = catalog.begin_bootstrap(
        second_workspace(),
        7,
        &GenesisIdentity(profile.clone()),
        &mut admission_budget(),
    )?;
    catalog.reserve_bootstrap(bootstrap, &profile)?;
    catalog.confirm_bootstrap(bootstrap, &profile)?;
    let second_genesis = in_second_workspace(view(0, profile.reference, None));
    check_eq!(
        catalog.publish_bootstrap(bootstrap, second_genesis.clone(), &mut admission_budget(),)?,
        second_genesis.identity
    );

    let first_operation = operation(20_001, 201);
    let first_attempt = admit_new(&catalog, first_operation)?;
    let first = view(1, first_genesis.profile, None);
    check_eq!(
        publish(&catalog, first_attempt, &first_genesis, first.clone())?,
        OperationStatus::Published(first.identity)
    );

    let mut second_operation = operation(20_002, 202);
    second_operation.key.workspace = second_workspace();
    let second_attempt = admit_new(&catalog, second_operation)?;
    let second = in_second_workspace(view(1, second_genesis.profile, None));
    check_eq!(
        publish(&catalog, second_attempt, &second_genesis, second.clone())?,
        OperationStatus::Published(second.identity)
    );
    Ok((catalog, first_operation, first, second_operation, second))
}

pub(super) fn route_set(
    first_operation: ImmutableOperation,
    first: CatalogView,
    second_operation: ImmutableOperation,
    second: CatalogView,
) -> Result<NativeProtectedSourceRoutesV1, Box<dyn Error>> {
    let heads = [
        ("repo-a", "rev-a", first_operation, first),
        ("repo-b", "rev-b", second_operation, second),
    ]
    .into_iter()
    .map(
        |(repo, revision, operation, publication)| NativeProtectedSourceHeadV1 {
            repo_id: quanta_index_contract::RepoId::new(repo).expect("repo"),
            revision_id: quanta_index_contract::RevisionId::new(revision).expect("revision"),
            source_operation: operation.clone(),
            source_publication: publication.clone(),
            operation,
            publication,
        },
    )
    .collect();
    let routes = NativeProtectedSourceRoutesV1 {
        native_origin: None,
        wire_version: NativeProtectedSourceRoutesV1::WIRE_VERSION,
        heads,
        repomap_heads: Vec::new(),
    };
    routes.validate()?;
    Ok(routes)
}

pub(super) fn stage_routes(
    catalog: &SqliteCatalog,
    routes: &NativeProtectedSourceRoutesV1,
    seal_key: OperationKey,
) -> Result<(IngressRef, ObjectRef), Box<dyn Error>> {
    let ingress = catalog.open_ingress(seal_key)?;
    let mut markers = Vec::new();
    for head in &routes.heads {
        let payload = native_protected_view_marker_bytes_v1(head.publication.identity)?;
        let reference = native_protected_view_marker_ref_v1(head.publication.identity)?;
        markers.push(RegisteredObject::unscoped(
            reference,
            u64::try_from(payload.len() + 16)?,
            Vec::new(),
        ));
    }
    for head in &routes.repomap_heads {
        let payload = native_protected_view_marker_bytes_v1(head.publication.identity)?;
        let reference = native_protected_view_marker_ref_v1(head.publication.identity)?;
        markers.push(RegisteredObject::unscoped(
            reference,
            u64::try_from(payload.len() + 16)?,
            Vec::new(),
        ));
        if head.source_operation.is_none() {
            let payload = native_protected_view_marker_bytes_v1(head.source_publication.identity)?;
            let reference = native_protected_view_marker_ref_v1(head.source_publication.identity)?;
            markers.push(RegisteredObject::unscoped(
                reference,
                u64::try_from(payload.len() + 16)?,
                Vec::new(),
            ));
        }
    }
    markers.sort_unstable_by_key(|marker| marker.reference);
    markers.dedup_by_key(|marker| marker.reference);
    catalog.reserve_inputs(ingress, &markers)?;
    catalog.confirm_inputs(ingress, &markers)?;
    let route_ref = routes.object_ref()?;
    let payload = serde_json::to_vec(routes)?;
    let children = routes.children()?;
    let route = RegisteredObject::unscoped(
        route_ref,
        u64::try_from(payload.len() + 16 + children.len() * 32)?,
        children,
    );
    catalog.reserve_inputs(ingress, std::slice::from_ref(&route))?;
    catalog.confirm_inputs(ingress, std::slice::from_ref(&route))?;
    Ok((ingress, route_ref))
}

#[test]
fn protected_route_identity_admits_count_and_hash_as_separate_passes() -> TestResult {
    use quanta_index_contract::index::native_immutable_object_ref_v1;
    use quanta_index_core::index::{MemoryScope, WorkBudgetDenial};
    use std::sync::{Arc, atomic::Ordering};

    let root = tempfile::tempdir()?;
    let (_catalog, primary_operation, primary, source_operation, source) =
        two_published_heads(root.path())?;
    let routes = route_set(primary_operation, primary, source_operation, source)?;
    let payload = serde_json::to_vec(&routes)?;
    let bytes = u64::try_from(payload.len())?;
    let hash = native_immutable_object_ref_v1(&payload, &routes.children()?)
        .ok_or("materialized route has no object identity")?;
    let limits = |bytes| WorkLimits {
        reads: 0,
        writes: 0,
        bytes,
        mutations: 0,
    };
    let request = || quanta_index_core::RequestBudgetV1::for_duration(Duration::from_secs(5));
    let memory = Arc::new(ProtectedTestMemoryV1::default());
    let scope = MemoryScope::new(memory.clone());

    for limit in [bytes - 1, bytes] {
        let mut budget = WorkBudget::with_request(limits(limit), request());
        budget.bind_memory_scope(Some(scope.clone()));
        check!(matches!(
            boot_manifest::prepare_protected_routes(&routes, &mut budget),
            Err(IndexError::ResourceLimited)
        ));
        check_eq!(budget.first_denial(), Some(WorkBudgetDenial::Bytes));
        if limit == bytes {
            check_eq!(budget.usage().bytes, bytes);
        } else {
            check!(budget.usage().bytes < bytes);
        }
        check_eq!(memory.live.load(Ordering::Acquire), 0);
    }

    let mut budget = WorkBudget::with_request(limits(bytes * 2), request());
    budget.bind_memory_scope(Some(scope));
    let prepared = boot_manifest::prepare_protected_routes(&routes, &mut budget)?;
    check_eq!(prepared.reference(), hash);
    check_eq!(budget.usage().bytes, bytes * 2);
    check!(memory.live.load(Ordering::Acquire) > 0);
    drop(prepared);
    check_eq!(memory.live.load(Ordering::Acquire), 0);
    Ok(())
}

#[test]
fn protected_route_workspace_lookup_charges_each_comparison_and_prefers_source() -> TestResult {
    let root = tempfile::tempdir()?;
    let (_catalog, first_operation, first, second_operation, second) =
        two_published_heads(root.path())?;
    let mut routes = route_set(
        first_operation,
        first.clone(),
        second_operation.clone(),
        second.clone(),
    )?;
    let comparison_bytes = u64::try_from(std::mem::size_of::<WorkspaceKey>())?;
    let limited = |bytes| {
        WorkBudget::with_request(
            WorkLimits {
                reads: 1,
                writes: 1,
                bytes,
                mutations: 1,
            },
            quanta_index_core::RequestBudgetV1::for_duration(Duration::from_secs(30)),
        )
    };
    check_eq!(
        read_only::route_head_for_workspace(
            first.identity.workspace,
            second.identity.workspace,
            Some(&routes),
            &mut limited(comparison_bytes),
        ),
        Err(IndexError::ResourceLimited)
    );
    routes.repomap_heads.push(NativeProtectedRepoMapHeadV1 {
        repo_id: quanta_index_contract::RepoId::new("repo-b")?,
        revision_id: quanta_index_contract::RevisionId::new("rev-b")?,
        active: quanta_index_contract::RepoMapExpectedActiveV2::new(
            std::num::NonZeroU64::MIN,
            quanta_index_contract::CandidateCommitmentV1::from_bytes([53; 32]),
        ),
        source_operation: Some(second_operation.clone()),
        source_publication: second.clone(),
        operation: second_operation,
        publication: second.clone(),
        instance: IndexInstanceId(id(40)),
        member_binding: ObjectRef(digest_id(52)),
    });
    let source_head = routes.heads.get(1).ok_or("missing Source route")?;
    let (admitted, head) = read_only::route_head_for_workspace(
        first.identity.workspace,
        second.identity.workspace,
        Some(&routes),
        &mut limited(
            comparison_bytes
                .checked_mul(2)
                .ok_or(IndexError::ResourceLimited)?,
        ),
    )?;
    check!(admitted && head.is_some_and(|head| std::ptr::eq(head, &source_head.publication)));
    routes.heads.clear();
    let (admitted, head) = read_only::route_head_for_workspace(
        first.identity.workspace,
        second.identity.workspace,
        Some(&routes),
        &mut limited(comparison_bytes),
    )?;
    check!(admitted && head == Some(&second));
    check_eq!(
        read_only::route_head_for_workspace(
            first.identity.workspace,
            first.identity.workspace,
            None,
            &mut limited(1),
        )?,
        (true, None)
    );
    check_eq!(
        read_only::route_head_for_workspace(
            first.identity.workspace,
            third_workspace(),
            Some(&routes),
            &mut limited(comparison_bytes),
        )?,
        (false, None)
    );
    Ok(())
}

#[test]
fn validated_route_ceiling_reuses_source_priority_and_reclaims_to_linear_lookup() -> TestResult {
    let root = tempfile::tempdir()?;
    let (catalog, first_operation, first, _old_second_operation, old_second) =
        two_published_heads(root.path())?;
    let mut second_operation = operation(20_030, 230);
    second_operation.key.workspace = second_workspace();
    let attempt = admit_new(&catalog, second_operation)?;
    let member = object(52, vec![]);
    reserve_confirm(&catalog, attempt, std::slice::from_ref(&member))?;
    let second = in_second_workspace(view(2, old_second.profile, Some(member.reference)));
    check_eq!(
        publish(&catalog, attempt, &old_second, second.clone())?,
        OperationStatus::Published(second.identity)
    );
    let mut routes = route_set(
        first_operation,
        first.clone(),
        second_operation,
        second.clone(),
    )?;
    routes.repomap_heads.push(NativeProtectedRepoMapHeadV1 {
        repo_id: quanta_index_contract::RepoId::new("repo-b")?,
        revision_id: quanta_index_contract::RevisionId::new("rev-b")?,
        active: quanta_index_contract::RepoMapExpectedActiveV2::new(
            std::num::NonZeroU64::MIN,
            quanta_index_contract::CandidateCommitmentV1::from_bytes([53; 32]),
        ),
        source_operation: Some(second_operation),
        source_publication: second.clone(),
        operation: second_operation,
        publication: second.clone(),
        instance: IndexInstanceId(id(40)),
        member_binding: member.reference,
    });
    routes.validate()?;
    let memory = ProtectedTestMemoryV1::default();
    let mut validation = admission_budget();
    validation.bind_memory_scope(Some(quanta_index_core::index::MemoryScope::new(
        std::sync::Arc::new(memory.clone()),
    )));
    let validate = |budget: &mut WorkBudget| -> Result<
        boot_quiescence::ProtectedRouteWorkspaceIndexV1,
        Box<dyn Error>,
    > {
        let guard = catalog.lock()?;
        Ok(boot_quiescence::check_quiescent_protected_routes_with_publications_and_index(
            &guard,
            first.identity,
            &routes,
            None,
            budget,
            |_, _, _| Ok(()),
        )?)
    };
    let index = validate(&mut validation)?;
    check!(memory.live.load(std::sync::atomic::Ordering::Acquire) > 0);
    check_eq!(
        index.find(&routes, second.identity.workspace),
        Some((Some(1), 3))
    );
    let source_head = routes.heads.get(1).ok_or("missing Source route")?;
    let mut lookup = protected_budget_v1();
    read_only::with_test_protected_route_index_v1(index, &mut lookup, |budget| -> TestResult {
        let (admitted, head) = read_only::route_head_for_workspace(
            first.identity.workspace,
            second.identity.workspace,
            Some(&routes),
            budget,
        )?;
        check!(admitted && head.is_some_and(|head| std::ptr::eq(head, &source_head.publication)));
        check_eq!(
            read_only::route_head_for_workspace(
                first.identity.workspace,
                third_workspace(),
                Some(&routes),
                budget,
            )?,
            (false, None)
        );
        Ok(())
    })??;
    check_eq!(memory.live.load(std::sync::atomic::Ordering::Acquire), 0);

    let index = validate(&mut validation)?;
    let discard_memory = ProtectedTestMemoryV1 {
        limit_bytes: Some(1_000),
        ..Default::default()
    };
    let mut discard = admission_budget();
    discard.bind_memory_scope(Some(quanta_index_core::index::MemoryScope::new(
        std::sync::Arc::new(discard_memory.clone()),
    )));
    read_only::with_test_protected_route_index_v1(index, &mut discard, |budget| -> TestResult {
        let _mandatory = budget
            .reserve_memory(1_000, quanta_index_core::index::MemoryLifetime::Temporary)?
            .ok_or("missing mandatory memory scope")?;
        let (admitted, head) = read_only::route_head_for_workspace(
            first.identity.workspace,
            second.identity.workspace,
            Some(&routes),
            budget,
        )?;
        check!(admitted && head.is_some_and(|head| std::ptr::eq(head, &source_head.publication)));
        Ok(())
    })??;
    check_eq!(memory.live.load(std::sync::atomic::Ordering::Acquire), 0);
    check_eq!(
        discard_memory
            .live
            .load(std::sync::atomic::Ordering::Acquire),
        0
    );
    Ok(())
}

#[test]
fn protected_route_ceiling_sort_and_lookup_charge_each_comparison() -> TestResult {
    let root = tempfile::tempdir()?;
    let (_catalog, first_operation, first, second_operation, second) =
        two_published_heads(root.path())?;
    let routes = route_set(
        first_operation,
        first.clone(),
        second_operation,
        second.clone(),
    )?;
    let comparison = boot_quiescence::ProtectedRouteWorkspaceIndexV1::comparison_bytes()?;
    let limited = |bytes| {
        WorkBudget::with_request(
            WorkLimits {
                reads: 1,
                writes: 1,
                bytes,
                mutations: 1,
            },
            quanta_index_core::RequestBudgetV1::for_duration(Duration::from_secs(30)),
        )
    };
    let (reverse, expected, high_workspace, high_view) =
        if first.identity.workspace < second.identity.workspace {
            (
                vec![1, 0],
                vec![0, 1],
                second.identity.workspace,
                second.identity,
            )
        } else {
            (
                vec![0, 1],
                vec![1, 0],
                first.identity.workspace,
                first.identity,
            )
        };
    let mut refused = reverse.clone();
    check_eq!(
        boot_quiescence::ProtectedRouteWorkspaceIndexV1::sort(
            &mut refused,
            &routes,
            &mut limited(comparison - 1),
        ),
        Err(IndexError::ResourceLimited)
    );
    let mut sorted = reverse;
    boot_quiescence::ProtectedRouteWorkspaceIndexV1::sort(
        &mut sorted,
        &routes,
        &mut limited(comparison),
    )?;
    check_eq!(sorted, expected);
    let lookup_bytes = comparison
        .checked_mul(3)
        .ok_or(IndexError::ResourceLimited)?;
    check_eq!(
        boot_quiescence::ProtectedRouteWorkspaceIndexV1::ceiling_charged(
            &sorted,
            &routes,
            high_workspace,
            &mut limited(lookup_bytes - 1),
        ),
        Err(IndexError::ResourceLimited)
    );
    check_eq!(
        boot_quiescence::ProtectedRouteWorkspaceIndexV1::ceiling_charged(
            &sorted,
            &routes,
            high_workspace,
            &mut limited(lookup_bytes),
        )?,
        Some(high_view)
    );
    Ok(())
}

#[test]
fn protected_route_accepts_selected_workspace_floors_and_refuses_foreign_or_corrupt_floor()
-> TestResult {
    let root = tempfile::tempdir()?;
    let (catalog, first_operation, first, second_operation, second) =
        two_published_heads(root.path())?;
    let routes = route_set(
        first_operation,
        first.clone(),
        second_operation,
        second.clone(),
    )?;
    check_eq!(
        catalog.advance_exact_history_floor(
            first.identity.workspace,
            first.identity.epoch,
            1,
            &mut admission_budget(),
        )?,
        1
    );
    check_eq!(
        catalog.advance_exact_history_floor(
            second.identity.workspace,
            second.identity.epoch,
            1,
            &mut admission_budget(),
        )?,
        1
    );
    let (ingress, route_ref) = stage_routes(&catalog, &routes, operation(20_008, 208).key)?;
    let selected = catalog.select_native_boot_manifest_with_protected_routes_if_current(
        first_operation.key,
        route_ref,
        &routes,
        ingress,
        &mut protected_budget_v1(),
    )?;
    check_eq!(
        selected.protected_source_routes.map(|route| route.object),
        Some(route_ref)
    );

    let guard = catalog.lock()?;
    boot_quiescence::check_quiescent_protected_routes(
        &guard,
        first.identity,
        &routes,
        None,
        &mut protected_budget_v1(),
    )?;
    let foreign = workspace_key(third_workspace())?;
    let digest = fields_digest(b"qidx.native.exactfloor.v1", &(&foreign, 7_i64, 1_i64))?;
    let foreign_keys: bool = guard.pragma_query_value(None, "foreign_keys", |row| row.get(0))?;
    guard.pragma_update(None, "foreign_keys", false)?;
    let inserted = guard.execute(
        "INSERT INTO native_exact_history_floor_v1
         (workspace,epoch,retain_from_sequence,row_digest) VALUES (?1,?2,?3,?4)",
        params![&foreign, 7_i64, 1_i64, digest],
    );
    guard.pragma_update(None, "foreign_keys", foreign_keys)?;
    check_eq!(inserted?, 1);
    check!(matches!(
        boot_quiescence::check_quiescent_protected_routes(
            &guard,
            first.identity,
            &routes,
            None,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::Conflict)
    ));
    check_eq!(
        guard.execute(
            "DELETE FROM native_exact_history_floor_v1 WHERE workspace=?1 AND epoch=7",
            params![&foreign],
        )?,
        1
    );
    check_eq!(
        guard.execute(
            "UPDATE native_exact_history_floor_v1 SET row_digest=zeroblob(32)
             WHERE workspace=?1 AND epoch=7",
            params![workspace_key(second.identity.workspace)?],
        )?,
        1
    );
    check!(matches!(
        boot_quiescence::check_quiescent_protected_routes(
            &guard,
            first.identity,
            &routes,
            None,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::Storage(_))
    ));
    Ok(())
}

#[test]
fn protected_route_refuses_corrupt_registered_edge_before_visiting_publications() -> TestResult {
    let root = tempfile::tempdir()?;
    let (catalog, first_operation, first, second_operation, second) =
        two_published_heads(root.path())?;
    let marker = native_protected_view_marker_ref_v1(first.identity)?;
    let routes = route_set(first_operation, first, second_operation, second)?;
    let (ingress, route_ref) = stage_routes(&catalog, &routes, operation(20_009, 209).key)?;
    let selected = catalog.select_native_boot_manifest_with_protected_routes_if_current(
        first_operation.key,
        route_ref,
        &routes,
        ingress,
        &mut protected_budget_v1(),
    )?;
    check_eq!(
        selected.protected_source_routes.map(|route| route.object),
        Some(route_ref)
    );

    let mut guard = catalog.lock()?;
    let mut healthy_visits = 0_usize;
    let _verified = boot_manifest::validate_protected_routes_with_publications(
        &guard,
        first_operation.key,
        route_ref,
        &routes,
        true,
        None,
        &mut protected_budget_v1(),
        |_, _, _| {
            healthy_visits += 1;
            Ok(())
        },
    )?;
    check_eq!(healthy_visits, 2);

    ATTACHED_VIEW_ROOT_SCANS.with(|count| count.set(0));
    guard.trace_v2(
        rusqlite::trace::TraceEventCodes::SQLITE_TRACE_STMT,
        Some(count_attached_view_root_scan),
    )?;
    let mut rollback_visits = 0_usize;
    let rollback = read_only::check_rollback_with_publications(
        &guard,
        &selected,
        Some(&routes),
        &mut protected_budget_v1(),
        |_, _, _| {
            rollback_visits += 1;
            Ok(())
        },
    );
    guard.trace_v2(
        rusqlite::trace::TraceEventCodes::empty(),
        None::<fn(rusqlite::trace::TraceEvent<'_>)>,
    )?;
    rollback?;
    check_eq!(rollback_visits, 2);
    check_eq!(ATTACHED_VIEW_ROOT_SCANS.with(std::cell::Cell::get), 1);

    check_eq!(
        guard.execute(
            "UPDATE native_object_edge_v1 SET row_digest=zeroblob(32) WHERE parent=?1 AND child=?2",
            params![object_key(route_ref), object_key(marker)],
        )?,
        1
    );
    let mut refused_visits = 0_usize;
    check_eq!(
        boot_manifest::validate_protected_routes_with_publications(
            &guard,
            first_operation.key,
            route_ref,
            &routes,
            true,
            None,
            &mut protected_budget_v1(),
            |_, _, _| {
                refused_visits += 1;
                Ok(())
            },
        ),
        Err(IndexError::CorruptObject(
            "object edge digest mismatch".into()
        ))
    );
    check_eq!(refused_visits, 0);
    Ok(())
}

#[test]
fn selected_two_workspace_route_survives_exact_retirement_and_reopen() -> TestResult {
    use rusqlite::limits::Limit;

    let root = tempfile::tempdir()?;
    let (catalog, first_operation, first, second_operation, second) =
        two_published_heads(root.path())?;
    let routes = route_set(
        first_operation,
        first.clone(),
        second_operation,
        second.clone(),
    )?;
    let seal_key = operation(20_003, 203).key;
    let (ingress, route_ref) = stage_routes(&catalog, &routes, seal_key)?;
    assert_canonical_route_readback(&routes, route_ref)?;
    let wrong_fence = IngressRef {
        fence: ingress.fence + 1,
        ..ingress
    };
    check!(matches!(
        catalog.select_native_boot_manifest_with_protected_routes_if_current(
            first_operation.key,
            route_ref,
            &routes,
            wrong_fence,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::FenceLost)
    ));
    check_eq!(catalog.native_boot_manifest(&mut admission_budget())?, None);
    check!(
        catalog
            .select_native_boot_manifest_with_protected_routes_if_current(
                first_operation.key,
                ObjectRef(digest_id(254)),
                &routes,
                ingress,
                &mut protected_budget_v1(),
            )
            .is_err()
    );
    check_eq!(catalog.native_boot_manifest(&mut admission_budget())?, None);

    let seal_operation = operation_key(seal_key)?;
    let original_ingress_payload: Vec<u8> = {
        let guard = catalog.lock()?;
        let original = guard.query_row(
            "SELECT payload FROM native_ingress_v1 WHERE operation=?1",
            params![&seal_operation],
            |row| row.get(0),
        )?;
        check_eq!(
            guard.execute(
                "UPDATE native_ingress_v1 SET payload=zeroblob(2097152) WHERE operation=?1",
                params![&seal_operation],
            )?,
            1
        );
        original
    };
    let previous_length_limit = catalog
        .lock()?
        .set_limit(Limit::SQLITE_LIMIT_LENGTH, 1_048_576)?;
    let oversized_ingress = catalog.select_native_boot_manifest_with_protected_routes_if_current(
        first_operation.key,
        route_ref,
        &routes,
        ingress,
        &mut protected_budget_v1(),
    );
    {
        let guard = catalog.lock()?;
        let _limited = guard.set_limit(Limit::SQLITE_LIMIT_LENGTH, previous_length_limit)?;
        let length: i64 = guard.query_row(
            "SELECT length(payload) FROM native_ingress_v1 WHERE operation=?1",
            params![&seal_operation],
            |row| row.get(0),
        )?;
        check_eq!(length, 2_097_152);
        check_eq!(
            guard.execute(
                "UPDATE native_ingress_v1 SET payload=?2 WHERE operation=?1",
                params![&seal_operation, &original_ingress_payload],
            )?,
            1
        );
    }
    check_eq!(oversized_ingress, Err(IndexError::DigestConflict));
    check_eq!(catalog.native_boot_manifest(&mut admission_budget())?, None);
    check_eq!(
        fixture_read_ingress(&catalog, seal_key)?.map(|row| row.stage),
        Some(ingress)
    );

    {
        let guard = catalog.lock()?;
        check_eq!(
            guard.execute(
                "INSERT INTO native_operation_v1(operation,workspace,epoch,payload,row_digest)
                 VALUES (?1,?2,?3,zeroblob(2097152),zeroblob(32))",
                params![
                    &seal_operation,
                    workspace_key(seal_key.workspace)?,
                    i64::try_from(seal_key.epoch)?,
                ],
            )?,
            1
        );
    }
    let previous_length_limit = catalog
        .lock()?
        .set_limit(Limit::SQLITE_LIMIT_LENGTH, 1_048_576)?;
    let oversized_operation = catalog.select_native_boot_manifest_with_protected_routes_if_current(
        first_operation.key,
        route_ref,
        &routes,
        ingress,
        &mut protected_budget_v1(),
    );
    {
        let guard = catalog.lock()?;
        let _limited = guard.set_limit(Limit::SQLITE_LIMIT_LENGTH, previous_length_limit)?;
        let length: i64 = guard.query_row(
            "SELECT length(payload) FROM native_operation_v1 WHERE operation=?1",
            params![&seal_operation],
            |row| row.get(0),
        )?;
        check_eq!(length, 2_097_152);
        check_eq!(
            guard.execute(
                "DELETE FROM native_operation_v1 WHERE operation=?1",
                params![&seal_operation],
            )?,
            1
        );
    }
    check_eq!(oversized_operation, Err(IndexError::Conflict));
    check_eq!(catalog.native_boot_manifest(&mut admission_budget())?, None);
    check_eq!(
        fixture_read_ingress(&catalog, seal_key)?.map(|row| row.stage),
        Some(ingress)
    );

    let selected = catalog.select_native_boot_manifest_with_protected_routes_if_current(
        first_operation.key,
        route_ref,
        &routes,
        ingress,
        &mut protected_budget_v1(),
    )?;
    check_eq!(
        selected.protected_source_routes,
        Some(boot_record::NativeBootSourceRouteRefV1 {
            object: route_ref,
            count: 2,
            marker_anchor: None,
        })
    );
    check_eq!(fixture_read_ingress(&catalog, seal_key)?, None);

    let guard = catalog.lock()?;
    boot_quiescence::check_quiescent_protected_routes(
        &guard,
        first.identity,
        &routes,
        None,
        &mut protected_budget_v1(),
    )?;
    let mut published = Vec::new();
    read_only::visit_quiescent_published_rows_with_routes_v1(
        &guard,
        first.identity.workspace,
        Some(&routes),
        &mut protected_budget_v1(),
        |operation, view, _| {
            published.push((operation.key, view.identity));
            Ok(())
        },
    )?;
    check_eq!(published.len(), 2);
    check!(published.contains(&(first_operation.key, first.identity)));
    check!(published.contains(&(second_operation.key, second.identity)));
    drop(guard);

    let mut successor = operation(20_004, 204);
    successor.key.workspace = second_workspace();
    let successor_attempt = admit_new(&catalog, successor)?;
    let next = in_second_workspace(view(2, second.profile, None));
    check_eq!(
        publish(&catalog, successor_attempt, &second, next.clone())?,
        OperationStatus::Published(next.identity)
    );
    check_eq!(
        catalog.advance_exact_history_floor(second_workspace(), 7, 2, &mut admission_budget(),)?,
        2
    );
    let retired = catalog.retire_exact_history_page(
        second_workspace(),
        7,
        None,
        8,
        &mut protected_budget_v1(),
    )?;
    check_eq!(retired.retired, 1);
    check_eq!(retired.blocked, 1);
    let row_count: i64 = catalog.lock()?.query_row(
        "SELECT count(*) FROM native_view_v1 WHERE workspace=?1 AND epoch=7 AND sequence=1",
        params![workspace_key(second_workspace())?],
        |row| row.get(0),
    )?;
    check_eq!(row_count, 1);
    drop(catalog);
    let catalog = open(root.path())?;
    check_eq!(
        catalog.native_boot_manifest(&mut protected_budget_v1())?,
        Some(selected.clone())
    );
    let guard = catalog.lock()?;
    check!(matches!(
        boot_manifest::validate_protected_routes(
            &guard,
            first_operation.key,
            route_ref,
            &routes,
            true,
            None,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::Conflict)
    ));
    check_eq!(
        boot_manifest::validate_protected_routes(
            &guard,
            first_operation.key,
            route_ref,
            &routes,
            false,
            None,
            &mut protected_budget_v1(),
        )?
        .count,
        2
    );
    Ok(())
}

fn assert_canonical_route_readback(
    routes: &NativeProtectedSourceRoutesV1,
    route_ref: ObjectRef,
) -> TestResult {
    use quanta_index_core::index::{
        StoredObject, native_immutable_object_ref_v1, with_native_protected_source_routes_v1,
    };

    let bytes = serde_json::to_vec(routes)?;
    let children = routes.children()?;
    let stored = |reference, payload: Vec<u8>, children: Vec<ObjectRef>| {
        let wire_bytes = payload
            .len()
            .saturating_add(16)
            .saturating_add(children.len().saturating_mul(32));
        Ok::<_, std::num::TryFromIntError>(StoredObject::new(
            RegisteredObject::unscoped(reference, u64::try_from(wire_bytes)?, children),
            payload,
            None,
        ))
    };
    let canonical = stored(route_ref, bytes.clone(), children.clone())?;
    with_native_protected_source_routes_v1(
        route_ref,
        Some(2),
        canonical,
        &mut protected_budget_v1(),
        |actual, _budget| {
            assert_eq!(actual, routes);
            Ok(())
        },
    )?;

    let mut noncanonical = bytes.clone();
    noncanonical.push(b' ');
    let raw_ref =
        native_immutable_object_ref_v1(&noncanonical, &children).ok_or("route reference")?;
    check!(raw_ref != route_ref);
    for reference in [route_ref, raw_ref] {
        let stored = stored(reference, noncanonical.clone(), children.clone())?;
        check!(matches!(
            with_native_protected_source_routes_v1::<()>(
                reference,
                Some(2),
                stored,
                &mut protected_budget_v1(),
                |_, _| panic!("noncanonical route reached the visitor"),
            ),
            Err(IndexError::DigestConflict)
        ));
    }
    let mut wrong_children = children;
    let _removed = wrong_children.pop().ok_or("route child missing")?;
    let wrong_ref =
        native_immutable_object_ref_v1(&bytes, &wrong_children).ok_or("wrong route reference")?;
    let wrong = stored(wrong_ref, bytes, wrong_children)?;
    check!(matches!(
        with_native_protected_source_routes_v1::<()>(
            wrong_ref,
            Some(2),
            wrong,
            &mut protected_budget_v1(),
            |_, _| panic!("route with wrong children reached the visitor"),
        ),
        Err(IndexError::DigestConflict)
    ));
    Ok(())
}

#[test]
fn large_protected_route_decodes_inside_the_control_memory_envelope() -> TestResult {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    use quanta_index_core::index::{
        MemoryLease, MemoryLeaseOwner, MemoryLifetime, StoredObject,
        with_native_protected_source_routes_v1,
    };

    struct ObservedStorage {
        released: Arc<AtomicBool>,
        _funding: MemoryLease,
    }

    impl MemoryLeaseOwner for ObservedStorage {
        fn release(&self, _bytes: u64) {
            self.released.store(true, Ordering::Release);
        }
    }

    const HEADS: u16 = 1536;
    let member_binding = ObjectRef(digest_id(53));
    let profile = ObjectRef(digest_id(54));
    let revision = quanta_index_contract::RevisionId::new("r".repeat(512))?;
    let mut heads = Vec::new();
    for index in 0..HEADS {
        let workspace = WorkspaceKey {
            slot: SlotId(u128::from(index).saturating_add(1).to_be_bytes()),
            ..workspace()
        };
        let mut operation = operation(1, 55);
        operation.key.workspace = workspace;
        let mut publication = view(1, profile, Some(member_binding));
        publication.identity.workspace = workspace;
        publication.identity.digest = publication.identity_digest()?;
        heads.push(NativeProtectedRepoMapHeadV1 {
            repo_id: quanta_index_contract::RepoId::new(format!("{index:04}-{}", "r".repeat(507)))?,
            revision_id: revision.clone(),
            active: quanta_index_contract::RepoMapExpectedActiveV2::new(
                std::num::NonZeroU64::MIN,
                quanta_index_contract::CandidateCommitmentV1::from_bytes([56; 32]),
            ),
            source_operation: Some(operation),
            source_publication: publication.clone(),
            operation,
            publication,
            instance: IndexInstanceId(id(40)),
            member_binding,
        });
    }
    let routes = NativeProtectedSourceRoutesV1 {
        native_origin: None,
        wire_version: NativeProtectedSourceRoutesV1::WIRE_VERSION,
        heads: Vec::new(),
        repomap_heads: heads,
    };
    let payload = serde_json::to_vec(&routes)?;
    check!(payload.len().saturating_mul(32).saturating_add(65_536) > 64 * 1024 * 1024);
    let reference = routes.object_ref()?;
    let children = routes.children()?;
    let wire_bytes = u64::try_from(
        payload
            .len()
            .saturating_add(16)
            .saturating_add(children.len().saturating_mul(32)),
    )?;
    let memory = ProtectedTestMemoryV1::default();
    let mut budget = admission_budget();
    budget.bind_memory_scope(Some(quanta_index_core::index::MemoryScope::new(
        std::sync::Arc::new(memory.clone()),
    )));
    let storage_bytes = StoredObject::allocation_bytes(payload.len(), children.len())?;
    let storage = budget
        .reserve_memory(storage_bytes, MemoryLifetime::Retained)?
        .ok_or("raw route storage has no grant")?;
    let raw_released = Arc::new(AtomicBool::new(false));
    let storage = MemoryLease::new(
        storage_bytes,
        Arc::new(ObservedStorage {
            released: Arc::clone(&raw_released),
            _funding: storage,
        }),
    );
    let stored = StoredObject::new(
        RegisteredObject::unscoped(reference, wire_bytes, children),
        payload,
        Some(storage),
    );
    with_native_protected_source_routes_v1(
        reference,
        Some(0),
        stored,
        &mut budget,
        |actual, _| {
            assert_eq!(actual, &routes);
            assert!(raw_released.load(Ordering::Acquire));
            assert!(memory.live.load(Ordering::Acquire) > 0);
            Ok(())
        },
    )?;
    check_eq!(memory.live.load(Ordering::Acquire), 0);
    Ok(())
}

#[test]
fn selected_primary_can_be_outside_complete_preserved_legacy_heads() -> TestResult {
    let root = tempfile::tempdir()?;
    let (catalog, primary_operation, _primary, old_operation, old_view) =
        two_published_heads(root.path())?;
    let mut routes = route_set(primary_operation, _primary, old_operation, old_view)?;
    let _removed = routes.heads.remove(0);
    routes.validate()?;
    let ingress_key = operation(20_005, 205).key;
    let (ingress, route_ref) = stage_routes(&catalog, &routes, ingress_key)?;
    let selected = catalog.select_native_boot_manifest_with_protected_routes_if_current(
        primary_operation.key,
        route_ref,
        &routes,
        ingress,
        &mut protected_budget_v1(),
    )?;
    check_eq!(
        selected.protected_source_routes,
        Some(boot_record::NativeBootSourceRouteRefV1 {
            object: route_ref,
            count: 1,
            marker_anchor: None,
        })
    );
    let guard = catalog.lock()?;
    check_eq!(
        boot_manifest::validate_protected_routes(
            &guard,
            primary_operation.key,
            route_ref,
            &routes,
            true,
            None,
            &mut protected_budget_v1(),
        )?
        .count,
        1
    );
    Ok(())
}

#[test]
fn selected_repomap_only_workspace_is_protected_without_source_route() -> TestResult {
    let root = tempfile::tempdir()?;
    let (catalog, primary_operation, primary_view, old_source_operation, old_source_view) =
        two_published_heads(root.path())?;
    let mut imported_operation = operation(20_006, 206);
    imported_operation.key.workspace = second_workspace();
    let attempt = admit_new(&catalog, imported_operation)?;
    let member = object(52, vec![]);
    reserve_confirm(&catalog, attempt, std::slice::from_ref(&member))?;
    let imported_view =
        in_second_workspace(view(2, old_source_view.profile, Some(member.reference)));
    check_eq!(
        publish(&catalog, attempt, &old_source_view, imported_view.clone())?,
        OperationStatus::Published(imported_view.identity)
    );
    let routes = NativeProtectedSourceRoutesV1 {
        native_origin: None,
        wire_version: NativeProtectedSourceRoutesV1::WIRE_VERSION,
        heads: Vec::new(),
        repomap_heads: vec![NativeProtectedRepoMapHeadV1 {
            repo_id: quanta_index_contract::RepoId::new("repo-b")?,
            revision_id: quanta_index_contract::RevisionId::new("rev-b")?,
            active: quanta_index_contract::RepoMapExpectedActiveV2::new(
                std::num::NonZeroU64::new(1).ok_or("epoch absent")?,
                quanta_index_contract::CandidateCommitmentV1::from_bytes([53; 32]),
            ),
            source_operation: None,
            source_publication: in_second_workspace(view(0, old_source_view.profile, None)),
            operation: imported_operation,
            publication: imported_view.clone(),
            instance: IndexInstanceId(id(40)),
            member_binding: member.reference,
        }],
    };
    routes.validate()?;
    let mut false_genesis = routes.clone();
    false_genesis.repomap_heads[0].source_publication = old_source_view.clone();
    check!(false_genesis.validate().is_err());
    let (ingress, route_ref) = stage_routes(&catalog, &routes, operation(20_007, 207).key)?;
    let memory = ProtectedTestMemoryV1 {
        // One route object, its RepoMap view marker and its genesis marker.
        deny_bytes: Some(3 * 32),
        ..Default::default()
    };
    let mut denied = admission_budget();
    denied.bind_memory_scope(Some(quanta_index_core::index::MemoryScope::new(
        std::sync::Arc::new(memory.clone()),
    )));
    check!(matches!(
        catalog.select_native_boot_manifest_with_protected_routes_if_current(
            primary_operation.key,
            route_ref,
            &routes,
            ingress,
            &mut denied,
        ),
        Err(IndexError::ResourceLimited)
    ));
    check_eq!(memory.live.load(std::sync::atomic::Ordering::Acquire), 0);
    check_eq!(catalog.native_boot_manifest(&mut admission_budget())?, None);
    let selected = catalog.select_native_boot_manifest_with_protected_routes_if_current(
        primary_operation.key,
        route_ref,
        &routes,
        ingress,
        &mut protected_budget_v1(),
    )?;
    check_eq!(
        selected.protected_source_routes,
        Some(boot_record::NativeBootSourceRouteRefV1 {
            object: route_ref,
            count: 0,
            marker_anchor: None,
        })
    );
    let guard = catalog.lock()?;
    check_eq!(
        boot_manifest::validate_protected_routes(
            &guard,
            primary_operation.key,
            route_ref,
            &routes,
            true,
            None,
            &mut protected_budget_v1(),
        )?
        .count,
        0
    );
    boot_quiescence::check_quiescent_protected_routes(
        &guard,
        selected.publication.identity,
        &routes,
        None,
        &mut protected_budget_v1(),
    )?;
    let mut empty = routes.clone();
    empty.repomap_heads.clear();
    check_eq!(
        boot_quiescence::check_quiescent_protected_routes(
            &guard,
            selected.publication.identity,
            &empty,
            None,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::DigestConflict)
    );
    let mut source_only = route_set(
        primary_operation.clone(),
        primary_view,
        old_source_operation,
        old_source_view,
    )?;
    source_only
        .heads
        .retain(|head| head.publication.identity.workspace == primary_operation.key.workspace);
    source_only.validate()?;
    check_eq!(
        boot_quiescence::check_quiescent_protected_routes(
            &guard,
            selected.publication.identity,
            &source_only,
            None,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::Conflict)
    );
    drop(guard);
    check_eq!(
        catalog.advance_exact_history_floor(second_workspace(), 7, 2, &mut admission_budget(),)?,
        2
    );
    let retired = catalog.retire_exact_history_page(
        second_workspace(),
        7,
        None,
        8,
        &mut protected_budget_v1(),
    )?;
    check_eq!(retired.retired, 1);
    check_eq!(retired.blocked, 1);
    let repo = quanta_index_contract::RepoId::new("repo-b")?;
    let revision = quanta_index_contract::RevisionId::new("rev-b")?;
    check_eq!(
        catalog.resolve_selected_native_protected_repomap_head_v1(
            &selected,
            &routes,
            &repo,
            &revision,
            &mut protected_budget_v1(),
        )?,
        imported_view
    );
    let foreign = quanta_index_contract::RepoId::new("foreign")?;
    check!(matches!(
        catalog.resolve_selected_native_protected_repomap_head_v1(
            &selected,
            &routes,
            &foreign,
            &revision,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::SnapshotUnavailable)
    ));
    Ok(())
}

#[test]
fn selected_routes_refuse_pending_or_unknown_workspace() -> TestResult {
    for unknown_workspace in [false, true] {
        let root = tempfile::tempdir()?;
        let (catalog, first_operation, first, second_operation, second) =
            two_published_heads(root.path())?;
        let routes = route_set(first_operation, first.clone(), second_operation, second)?;
        let (ingress, route_ref) = stage_routes(&catalog, &routes, operation(20_008, 208).key)?;
        let _selected = catalog.select_native_boot_manifest_with_protected_routes_if_current(
            first_operation.key,
            route_ref,
            &routes,
            ingress,
            &mut protected_budget_v1(),
        )?;
        if unknown_workspace {
            let profile = object(31, vec![]);
            let stage = catalog.begin_bootstrap(
                third_workspace(),
                7,
                &GenesisIdentity(profile.clone()),
                &mut admission_budget(),
            )?;
            catalog.reserve_bootstrap(stage, &profile)?;
            catalog.confirm_bootstrap(stage, &profile)?;
            let mut genesis = view(0, profile.reference, None);
            genesis.identity.workspace = third_workspace();
            genesis.identity.digest = genesis.identity_digest()?;
            let _published = catalog.publish_bootstrap(stage, genesis, &mut admission_budget())?;
        } else {
            let mut pending = operation(20_009, 209);
            pending.key.workspace = second_workspace();
            let _pending = admit_new(&catalog, pending)?;
        }
        let guard = catalog.lock()?;
        check!(matches!(
            boot_quiescence::check_quiescent_protected_routes(
                &guard,
                first.identity,
                &routes,
                None,
                &mut protected_budget_v1(),
            ),
            Err(IndexError::Conflict)
        ));
    }
    Ok(())
}

#[test]
fn orphan_protected_workspace_rows_refuse_routes_and_bootstrap() -> TestResult {
    let root = tempfile::tempdir()?;
    let (catalog, first_operation, first, second_operation, second) =
        two_published_heads(root.path())?;
    let routes = route_set(first_operation, first.clone(), second_operation, second)?;
    let foreign = workspace_key(third_workspace())?;
    for family in [
        "native_view_v1",
        "native_frontier_v1",
        "native_source_authority_v1",
    ] {
        {
            let guard = catalog.lock()?;
            insert_orphan_workspace_row_v1(&guard, family, &foreign)?;
            check_eq!(
                workspace_integrity::require_registered_workspace_rows_v1(
                    &guard,
                    &mut protected_budget_v1(),
                ),
                Err(IndexError::DigestConflict)
            );
            check_eq!(
                boot_quiescence::check_quiescent_protected_routes(
                    &guard,
                    first.identity,
                    &routes,
                    None,
                    &mut protected_budget_v1(),
                ),
                Err(IndexError::DigestConflict)
            );
        }
        let profile = object(31, vec![]);
        check_eq!(
            catalog.begin_bootstrap(
                third_workspace(),
                7,
                &GenesisIdentity(profile),
                &mut protected_budget_v1(),
            ),
            Err(IndexError::Conflict)
        );
        let guard = catalog.lock()?;
        remove_orphan_workspace_row_v1(&guard, family, &foreign)?;
    }
    {
        let guard = catalog.lock()?;
        workspace_integrity::require_registered_workspace_rows_v1(
            &guard,
            &mut protected_budget_v1(),
        )?;
    }
    let profile = object(31, vec![]);
    let stage = catalog.begin_bootstrap(
        third_workspace(),
        7,
        &GenesisIdentity(profile.clone()),
        &mut protected_budget_v1(),
    )?;
    catalog.reserve_bootstrap(stage, &profile)?;
    catalog.confirm_bootstrap(stage, &profile)?;
    {
        let guard = catalog.lock()?;
        insert_orphan_workspace_row_v1(&guard, "native_frontier_v1", &foreign)?;
    }
    let mut genesis = view(0, profile.reference, None);
    genesis.identity.workspace = third_workspace();
    genesis.identity.digest = genesis.identity_digest()?;
    check_eq!(
        catalog.publish_bootstrap(stage, genesis.clone(), &mut protected_budget_v1()),
        Err(IndexError::Conflict)
    );
    {
        let guard = catalog.lock()?;
        remove_orphan_workspace_row_v1(&guard, "native_frontier_v1", &foreign)?;
    }
    let expected = genesis.identity;
    check_eq!(
        catalog.publish_bootstrap(stage, genesis, &mut protected_budget_v1())?,
        expected
    );
    Ok(())
}

#[test]
fn orphan_view_root_with_registered_workspace_refuses_current_and_retained_routes() -> TestResult {
    let root = tempfile::tempdir()?;
    let (catalog, first_operation, first, second_operation, second) =
        two_published_heads(root.path())?;
    let routes = route_set(first_operation, first.clone(), second_operation, second)?;
    let (ingress, route_ref) = stage_routes(&catalog, &routes, operation(20_026, 226).key)?;
    {
        let guard = catalog.lock()?;
        // The workspace and object are valid; only the composite parent view
        // (workspace, epoch, sequence) is absent.
        insert_orphan_view_root_v1(&guard, first.identity.workspace, first.profile)?;
        check!(matches!(
            boot_manifest::validate_protected_routes(
                &guard,
                first_operation.key,
                route_ref,
                &routes,
                false,
                Some(ingress),
                &mut protected_budget_v1(),
            ),
            Err(IndexError::DigestConflict)
        ));
    }
    check!(matches!(
        catalog.select_native_boot_manifest_with_protected_routes_if_current(
            first_operation.key,
            route_ref,
            &routes,
            ingress,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::DigestConflict)
    ));
    {
        let guard = catalog.lock()?;
        remove_orphan_view_root_v1(&guard, first.identity.workspace)?;
        let retained = boot_manifest::validate_protected_routes(
            &guard,
            first_operation.key,
            route_ref,
            &routes,
            false,
            Some(ingress),
            &mut protected_budget_v1(),
        )?;
        check_eq!(retained.object, route_ref);
    }
    let selected = catalog.select_native_boot_manifest_with_protected_routes_if_current(
        first_operation.key,
        route_ref,
        &routes,
        ingress,
        &mut protected_budget_v1(),
    )?;
    check_eq!(
        selected.protected_source_routes.map(|route| route.object),
        Some(route_ref)
    );
    Ok(())
}

#[test]
fn protected_native_import_is_atomic_exact_and_retryable() -> TestResult {
    use quanta_index_contract::index::NativeProtectedNativeOriginV1;

    let old_root = tempfile::tempdir()?;
    let (old, primary, first, _previous_operation, previous_view) =
        two_published_heads(old_root.path())?;
    let mut source_operation = operation(20_019, 219);
    source_operation.key.workspace = second_workspace();
    source_operation.source_mode = SourceOperationMode::Advance;
    let events = (0_u16..512)
        .map(|ordinal| {
            let mut stream = id(20);
            stream[..2].copy_from_slice(&ordinal.to_be_bytes());
            SourceEvent {
                producer: source_operation.key.producer,
                stream: StreamId(stream),
                stream_epoch: 1,
                predecessor: 0,
                sequence: 1,
                payload: digest_id(54),
            }
        })
        .collect::<Vec<_>>();
    let source_attempt = admit_new_events(&old, source_operation, &events)
        .map_err(|error| format!("admit predecessor Source events: {error}"))?;
    let frontier = object(54, vec![]);
    reserve_confirm(&old, source_attempt, std::slice::from_ref(&frontier))?;
    let mut source_view = in_second_workspace(view(2, previous_view.profile, None));
    source_view.source.frontiers = MapRoot(Some(frontier.reference));
    source_view.identity.digest = source_view.identity_digest()?;
    // Fund the 512-event setup separately from the bounded snapshot export.
    let mut publication_budget = protected_budget_v1();
    check_eq!(
        old.commit_transition(
            PreparedPublication {
                attempt: source_attempt,
                expected: previous_view.identity,
                next: source_view.clone(),
                work_actions: WorkActionSet::empty(),
                complete_work: None,
                source_events: events.clone(),
                projection_events: Vec::new(),
                expected_source: Some(previous_view.source),
                source_mode: SourceOperationMode::Advance,
            },
            &mut VecActions(VecDeque::new()),
            &mut publication_budget,
        )
        .map_err(|error| {
            format!("publish predecessor Source events: {error:?}, {publication_budget:?}")
        })?,
        OperationStatus::Published(source_view.identity)
    );
    let map_workspace = third_workspace();
    let profile = object(30, vec![]);
    let stage = old.begin_bootstrap(
        map_workspace,
        7,
        &GenesisIdentity(profile.clone()),
        &mut protected_budget_v1(),
    )?;
    old.reserve_bootstrap(stage, &profile)?;
    old.confirm_bootstrap(stage, &profile)?;
    let mut map_genesis = view(0, profile.reference, None);
    map_genesis.identity.workspace = map_workspace;
    map_genesis.identity.digest = map_genesis.identity_digest()?;
    check_eq!(
        old.publish_bootstrap(stage, map_genesis.clone(), &mut protected_budget_v1())?,
        map_genesis.identity
    );
    let mut map_operation = operation(20_020, 220);
    map_operation.key.workspace = map_workspace;
    let attempt = admit_new(&old, map_operation)?;
    let member = object(52, vec![]);
    reserve_confirm(&old, attempt, std::slice::from_ref(&member))?;
    let mut map_view = view(1, profile.reference, Some(member.reference));
    map_view.identity.workspace = map_workspace;
    map_view.identity.digest = map_view.identity_digest()?;
    check_eq!(
        publish(&old, attempt, &map_genesis, map_view.clone())?,
        OperationStatus::Published(map_view.identity)
    );
    let mut old_routes = route_set(primary, first, source_operation, source_view.clone())?;
    let _removed_primary = old_routes.heads.remove(0);
    old_routes.repomap_heads.push(NativeProtectedRepoMapHeadV1 {
        repo_id: quanta_index_contract::RepoId::new("repo-map")?,
        revision_id: quanta_index_contract::RevisionId::new("rev-map")?,
        active: quanta_index_contract::RepoMapExpectedActiveV2::new(
            std::num::NonZeroU64::new(1).ok_or("map epoch absent")?,
            quanta_index_contract::CandidateCommitmentV1::from_bytes([53; 32]),
        ),
        source_operation: None,
        source_publication: map_genesis.clone(),
        operation: map_operation,
        publication: map_view.clone(),
        instance: IndexInstanceId(id(40)),
        member_binding: member.reference,
    });
    old_routes.validate()?;
    let (old_ingress, old_route_ref) = stage_routes(&old, &old_routes, operation(20_021, 221).key)?;
    let mut selection_budget = protected_budget_v1();
    let old_selected = old
        .select_native_boot_manifest_with_protected_routes_if_current(
            primary.key,
            old_route_ref,
            &old_routes,
            old_ingress,
            &mut selection_budget,
        )
        .map_err(|error| format!("select predecessor BOOT: {error:?}, {selection_budget:?}"))?;
    const EXPORT_WORK_BYTES: u64 = 8 * 1024 * 1024;
    let mut export_budget = WorkBudget::with_request(
        WorkLimits {
            reads: 100_000,
            writes: 100_000,
            bytes: EXPORT_WORK_BYTES,
            mutations: 100_000,
        },
        quanta_index_core::RequestBudgetV1::for_duration(Duration::from_secs(30)),
    );
    export_budget.bind_memory_scope(Some(quanta_index_core::index::MemoryScope::new(
        std::sync::Arc::new(ProtectedTestMemoryV1::default()),
    )));
    let snapshot = {
        let guard = old.lock()?;
        let nonce = capture_format::verify_stamp(&*guard, old_root.path())?;
        read_only::visit_native_protected_snapshot_connection_v1(
            &guard,
            nonce,
            &old_selected,
            &old_routes,
            &mut export_budget,
            |snapshot, _budget| Ok(snapshot.clone()),
        )
        .map_err(|error| format!("export predecessor snapshot: {error:?}, {export_budget:?}"))?
    };
    let largest_operation = snapshot
        .operation_rows
        .iter()
        .map(Vec::len)
        .max()
        .unwrap_or(0);
    check!(largest_operation > 4096);
    // The former scan reread this same operation for every committed claim.
    check!(u64::try_from(largest_operation * events.len())? > EXPORT_WORK_BYTES);
    check_eq!(snapshot.event_claims.len(), events.len());
    let nonce = snapshot.source_root_nonce;
    snapshot.validate_shape_v1()?;
    let snapshot_ref = snapshot.object_ref_v1()?;
    let mut routes = old_routes.clone();
    routes.native_origin = Some(NativeProtectedNativeOriginV1 {
        source_root_nonce: nonce,
        source_routes: old_route_ref,
        snapshot: snapshot_ref,
    });
    routes.validate()?;

    let destination = tempfile::tempdir()?;
    let new = open(destination.path())?;
    let primary_workspace = WorkspaceKey {
        slot: SlotId(id(238)),
        ..workspace()
    };
    let primary_profile = object(30, vec![]);
    let stage = new.begin_bootstrap(
        primary_workspace,
        7,
        &GenesisIdentity(primary_profile.clone()),
        &mut protected_budget_v1(),
    )?;
    new.reserve_bootstrap(stage, &primary_profile)?;
    new.confirm_bootstrap(stage, &primary_profile)?;
    let mut primary_genesis = view(0, primary_profile.reference, None);
    primary_genesis.identity.workspace = primary_workspace;
    primary_genesis.identity.digest = primary_genesis.identity_digest()?;
    check_eq!(
        new.publish_bootstrap(stage, primary_genesis.clone(), &mut protected_budget_v1())?,
        primary_genesis.identity
    );
    let mut new_primary = operation(20_022, 222);
    new_primary.key.workspace = primary_workspace;
    let attempt = admit_new(&new, new_primary)?;
    let mut primary_view = view(1, primary_profile.reference, None);
    primary_view.identity.workspace = primary_workspace;
    primary_view.identity.digest = primary_view.identity_digest()?;
    check_eq!(
        publish(&new, attempt, &primary_genesis, primary_view.clone())?,
        OperationStatus::Published(primary_view.identity)
    );
    let ingress_key = OperationKey {
        workspace: primary_workspace,
        ..operation(20_023, 223).key
    };
    let ingress = new.open_ingress(ingress_key)?;
    let route_ref = routes.object_ref()?;
    let mut childless = old_routes
        .children()?
        .into_iter()
        .map(|reference| RegisteredObject::unscoped(reference, 1, Vec::new()))
        .collect::<Vec<_>>();
    childless.push(RegisteredObject::unscoped(
        primary_profile.reference,
        1,
        Vec::new(),
    ));
    childless.sort_unstable_by_key(|object| object.reference);
    childless.dedup_by_key(|object| object.reference);
    new.reserve_inputs(ingress, &childless)?;
    new.confirm_inputs(ingress, &childless)?;
    let old_route = RegisteredObject::unscoped(old_route_ref, 1, old_routes.children()?);
    new.reserve_inputs(ingress, std::slice::from_ref(&old_route))?;
    new.confirm_inputs(ingress, std::slice::from_ref(&old_route))?;
    let snapshot_object = RegisteredObject::unscoped(snapshot_ref, 1, snapshot.roots.clone());
    new.reserve_inputs(ingress, std::slice::from_ref(&snapshot_object))?;
    new.confirm_inputs(ingress, std::slice::from_ref(&snapshot_object))?;
    let route_object = RegisteredObject::unscoped(route_ref, 1, routes.children()?);
    new.reserve_inputs(ingress, std::slice::from_ref(&route_object))?;
    new.confirm_inputs(ingress, std::slice::from_ref(&route_object))?;

    let payload_len = u64::try_from(serde_json::to_vec(&snapshot)?.len())?;
    let mut hash_denied = WorkBudget::with_request(
        WorkLimits {
            reads: 100_000,
            writes: 100_000,
            bytes: payload_len,
            mutations: 100_000,
        },
        quanta_index_core::RequestBudgetV1::for_duration(Duration::from_secs(30)),
    );
    check_eq!(
        new.restore_protected_native_heads_v1(
            new_primary.key,
            ingress,
            &snapshot,
            &routes,
            &mut hash_denied,
        ),
        Err(IndexError::ResourceLimited)
    );
    check_eq!(
        hash_denied.first_denial(),
        Some(quanta_index_core::index::WorkBudgetDenial::Bytes)
    );
    check_eq!(hash_denied.usage().bytes, payload_len);

    check_eq!(
        new.restore_protected_native_heads_v1(
            new_primary.key,
            ingress,
            &snapshot,
            &routes,
            &mut admission_budget(),
        ),
        Err(IndexError::ResourceLimited)
    );
    let mut bad = snapshot.clone();
    check!(bad.operation_rows.pop().is_some());
    let bad_snapshot_ref = bad.object_ref_v1()?;
    let mut bad_routes = routes.clone();
    bad_routes
        .native_origin
        .as_mut()
        .ok_or("Native origin absent")?
        .snapshot = bad_snapshot_ref;
    // Bind and confirm this closure so the refusal exercises the missing
    // operation row instead of a mismatched snapshot reference.
    let bad_snapshot = RegisteredObject::unscoped(bad_snapshot_ref, 1, bad.roots.clone());
    new.reserve_inputs(ingress, std::slice::from_ref(&bad_snapshot))?;
    new.confirm_inputs(ingress, std::slice::from_ref(&bad_snapshot))?;
    let bad_route = RegisteredObject::unscoped(bad_routes.object_ref()?, 1, bad_routes.children()?);
    new.reserve_inputs(ingress, std::slice::from_ref(&bad_route))?;
    new.confirm_inputs(ingress, std::slice::from_ref(&bad_route))?;
    let assert_import_conflict = |snapshot: &_, routes: &_, case: &str| -> TestResult {
        let mut budget = protected_budget_v1();
        let observed = new.restore_protected_native_heads_v1(
            new_primary.key,
            ingress,
            snapshot,
            routes,
            &mut budget,
        );
        check_eq!(
            observed,
            Err(IndexError::DigestConflict),
            "{case}: {budget:?}"
        );
        Ok(())
    };
    assert_import_conflict(&bad, &bad_routes, "missing operation row")?;
    {
        let guard = new.lock()?;
        check_eq!(current_view(&*guard, second_workspace())?, None);
        check_eq!(current_view(&*guard, map_workspace)?, None);
        check!(!source_seal::has_scope_fence(
            &guard,
            &workspace_key(source_view.identity.workspace)?,
            int(source_view.identity.epoch)?,
        )?);
    }
    let foreign_workspace = WorkspaceKey {
        slot: SlotId(id(239)),
        ..workspace()
    };
    let foreign_key = workspace_key(foreign_workspace)?;
    let assert_orphan_children_refuse_import = || -> TestResult {
        for family in [
            "native_view_v1",
            "native_frontier_v1",
            "native_source_authority_v1",
        ] {
            {
                let guard = new.lock()?;
                insert_orphan_workspace_row_v1(&guard, family, &foreign_key)?;
            }
            assert_import_conflict(&snapshot, &routes, family)?;
            {
                let guard = new.lock()?;
                remove_orphan_workspace_row_v1(&guard, family, &foreign_key)?;
            }
        }
        Ok(())
    };
    assert_orphan_children_refuse_import()?;
    let assert_orphan_view_root_refuses_import = || -> TestResult {
        let before = {
            let guard = new.lock()?;
            let views = (
                current_view(&guard, second_workspace())?,
                current_view(&guard, map_workspace)?,
            );
            insert_orphan_view_root_v1(&guard, primary_workspace, primary_profile.reference)?;
            views
        };
        assert_import_conflict(&snapshot, &routes, "orphan view root")?;
        {
            let guard = new.lock()?;
            check_eq!(
                (
                    current_view(&guard, second_workspace())?,
                    current_view(&guard, map_workspace)?,
                ),
                before
            );
            remove_orphan_view_root_v1(&guard, primary_workspace)?;
        }
        Ok(())
    };
    assert_orphan_view_root_refuses_import()?;
    // A file captured with foreign keys disabled may contain a claim whose
    // operation vanished. Neither first import nor exact retry may silently
    // omit it through the workspace-scoped claim join.
    let missing_operation = OperationKey {
        workspace: second_workspace(),
        ..operation(20_025, 225).key
    };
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
    let orphan_operation = operation_key(missing_operation)?;
    let orphan_payload = encode(&orphan)?;
    let orphan_digest = digest(b"qidx.native.eventclaim.v1", &orphan_payload).to_vec();
    let insert_orphan = || -> TestResult {
        let guard = new.lock()?;
        let foreign_keys: bool =
            guard.pragma_query_value(None, "foreign_keys", |row| row.get(0))?;
        guard.pragma_update(None, "foreign_keys", false)?;
        let inserted = guard.execute(
            "INSERT INTO native_event_claim_v1(identity,operation,payload,row_digest)
             VALUES (?1,?2,?3,?4)",
            params![
                &orphan_identity,
                &orphan_operation,
                &orphan_payload,
                &orphan_digest,
            ],
        );
        guard.pragma_update(None, "foreign_keys", foreign_keys)?;
        check_eq!(inserted?, 1);
        Ok(())
    };
    let remove_orphan = || -> TestResult {
        let guard = new.lock()?;
        check_eq!(
            guard.execute(
                "DELETE FROM native_event_claim_v1 WHERE identity=?1",
                params![&orphan_identity],
            )?,
            1
        );
        Ok(())
    };
    insert_orphan()?;
    assert_import_conflict(&snapshot, &routes, "first import with an orphan claim")?;
    {
        let guard = new.lock()?;
        check_eq!(current_view(&*guard, second_workspace())?, None);
        check_eq!(current_view(&*guard, map_workspace)?, None);
    }
    let restore_clean = |stage| {
        let mut budget = protected_budget_v1();
        new.restore_protected_native_heads_v1(
            new_primary.key,
            ingress,
            &snapshot,
            &routes,
            &mut budget,
        )
        .map_err(|error| format!("{stage}: {error:?}, {budget:?}"))
    };
    remove_orphan()?;
    restore_clean("first protected import")?;
    check!(
        new.native_boot_manifest(&mut protected_budget_v1())?
            .is_none()
    );
    {
        let guard = new.lock()?;
        check!(!source_seal::schema_installed(&guard)?);
    }
    let session = new.open_read_session()?;
    let imported = ViewSelection::Exact(source_view.identity);
    let duration = Duration::from_secs(30);
    check_eq!(
        new.acquire_public_unscoped_ticket(
            session.as_ref(),
            imported,
            duration,
            &admission_budget(),
        ),
        Err(IndexError::SnapshotUnavailable)
    );
    check_eq!(
        new.public_published_view_metadata(source_operation.key, &mut admission_budget()),
        Err(IndexError::SnapshotUnavailable)
    );
    let held = new.acquire_ticket(session.as_ref(), imported, duration, &admission_budget())?;
    new.release_ticket(session.as_ref(), held.lease)?;
    let public = new.acquire_public_unscoped_ticket(
        session.as_ref(),
        ViewSelection::Exact(primary_view.identity),
        duration,
        &admission_budget(),
    )?;
    new.release_ticket(session.as_ref(), public.lease)?;
    drop(session);
    assert_orphan_children_refuse_import()?;
    assert_orphan_view_root_refuses_import()?;
    insert_orphan()?;
    assert_import_conflict(&snapshot, &routes, "exact retry with an orphan claim")?;
    remove_orphan()?;
    restore_clean("exact protected import retry")?;

    let imported = [
        (source_operation, Some(source_operation.key)),
        (map_operation, None),
    ];
    {
        // Recreate a pre-seal import landed by the older writer. Its exact
        // ledger and open confirmed ingress survive, without role custody.
        let mut guard = new.lock()?;
        let legacy = begin(&mut guard)?;
        for (operation, _) in imported {
            let workspace = workspace_key(operation.key.workspace)?;
            check_eq!(
                legacy.execute(
                    "DELETE FROM native_publication_request_custody_v1 WHERE workspace=?1",
                    params![&workspace],
                )?,
                1
            );
            check_eq!(
                legacy.execute(
                    "DELETE FROM native_publication_request_custody_latch_v1 WHERE workspace=?1",
                    params![&workspace],
                )?,
                1
            );
            check_eq!(
                legacy.execute(
                    "DELETE FROM native_operation_object_v1
                     WHERE operation_id=(SELECT operation_id FROM native_operation_v1 WHERE operation=?1)
                       AND object=?2",
                    params![operation_key(operation.key)?, object_key(operation.request)],
                )?,
                1
            );
            check!(confirmed_ingress_object(
                &legacy,
                ingress.operation,
                operation.request
            )?);
        }
        legacy.commit()?;
    }
    restore_clean("resume pre-role protected import")?;
    restore_clean("retry resumed protected import")?;
    {
        let guard = new.lock()?;
        for (operation, source) in imported {
            let effective = operation_key(operation.key)?;
            let roles: (Vec<u8>, Option<Vec<u8>>, i64) = guard.query_row(
                "SELECT effective_operation,source_operation,source_certified
                 FROM native_publication_request_custody_v1 WHERE workspace=?1",
                params![workspace_key(operation.key.workspace)?],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
            check_eq!(
                roles,
                (effective.clone(), source.map(operation_key).transpose()?, 1)
            );
            check!(has_operation_object_custody(
                &guard,
                &effective,
                &object_key(operation.request)
            )?);
        }
    }
    let exact_memory = ProtectedTestMemoryV1 {
        // Two imported workspaces must fit the verifier's fixed scratch.
        limit_bytes: Some(18 * 1024),
        ..Default::default()
    };
    let mut exact_budget = admission_budget();
    exact_budget.bind_memory_scope(Some(quanta_index_core::index::MemoryScope::new(
        std::sync::Arc::new(exact_memory.clone()),
    )));
    {
        let guard = new.lock()?;
        read_only::verify_imported_exact_views_v1(&*guard, &routes, &mut exact_budget).map_err(
            |error| format!("verify installed Exact views: {error:?}, {exact_budget:?}"),
        )?;
    }
    check_eq!(
        exact_memory.live.load(std::sync::atomic::Ordering::Acquire),
        0
    );
    let source_key = operation_key(source_operation.key)?;
    let source_payload: Vec<u8> = {
        let guard = new.lock()?;
        let original = guard.query_row(
            "SELECT payload FROM native_operation_v1 WHERE operation=?1",
            params![&source_key],
            |row| row.get(0),
        )?;
        check_eq!(
            guard.execute(
                "UPDATE native_operation_v1 SET payload=x'00' WHERE operation=?1",
                params![&source_key],
            )?,
            1
        );
        original
    };
    check_eq!(
        new.restore_protected_native_heads_v1(
            new_primary.key,
            ingress,
            &snapshot,
            &routes,
            &mut protected_budget_v1(),
        ),
        Err(IndexError::Storage(
            "native catalog row digest mismatch".into()
        ))
    );
    // The existing retry row is larger than this connection's SQLite result
    // limit. The guarded projection must reject it without returning the BLOB.
    let previous_length_limit = {
        use rusqlite::limits::Limit;
        let guard = new.lock()?;
        check_eq!(
            guard.execute(
                "UPDATE native_operation_v1 SET payload=zeroblob(2097152) WHERE operation=?1",
                params![&source_key],
            )?,
            1
        );
        guard.set_limit(Limit::SQLITE_LIMIT_LENGTH, 1_048_576)?
    };
    let oversized_retry = new.restore_protected_native_heads_v1(
        new_primary.key,
        ingress,
        &snapshot,
        &routes,
        &mut protected_budget_v1(),
    );
    {
        use rusqlite::limits::Limit;
        let guard = new.lock()?;
        let _tight_limit = guard.set_limit(Limit::SQLITE_LIMIT_LENGTH, previous_length_limit)?;
        check_eq!(
            guard.execute(
                "UPDATE native_operation_v1 SET payload=?2 WHERE operation=?1",
                params![&source_key, &source_payload],
            )?,
            1
        );
        check_eq!(
            current_view(&*guard, second_workspace())?,
            Some(source_view)
        );
        check_eq!(
            current_view(&*guard, map_workspace)?,
            Some(map_view.clone())
        );
    }
    check_eq!(
        oversized_retry,
        Err(IndexError::Storage(
            "native catalog row digest mismatch".into()
        ))
    );
    {
        let guard = new.lock()?;
        let read_request = |budget: &mut WorkBudget| {
            boot_record::with_publication_custody_operation(
                &guard,
                source_operation.key,
                budget,
                |row, _budget| Ok(row.immutable.request),
            )
        };
        check_eq!(
            read_request(&mut admission_budget())?,
            source_operation.request
        );
        let denied_memory = ProtectedTestMemoryV1 {
            limit_bytes: Some(16 * 1024),
            ..Default::default()
        };
        let mut denied_budget = admission_budget();
        denied_budget.bind_memory_scope(Some(quanta_index_core::index::MemoryScope::new(
            std::sync::Arc::new(denied_memory.clone()),
        )));
        check_eq!(
            read_request(&mut denied_budget),
            Err(IndexError::ResourceLimited)
        );
        check_eq!(
            denied_memory
                .live
                .load(std::sync::atomic::Ordering::Acquire),
            0
        );
        check_eq!(
            guard.execute(
                "UPDATE native_operation_v1 SET payload=x'' WHERE operation=?1",
                params![&source_key],
            )?,
            1
        );
        check_eq!(
            read_request(&mut admission_budget()),
            Err(IndexError::ResourceLimited)
        );
        check_eq!(
            guard.execute(
                "UPDATE native_operation_v1 SET payload=?2 WHERE operation=?1",
                params![&source_key, &source_payload],
            )?,
            1
        );
    }
    // A malformed fixed-width digest must be rejected by the SQL projection
    // before SQLite materializes it as a Rust Vec during an exact retry.
    let frontier_row = snapshot.frontiers.first().ok_or("frontier absent")?;
    let frontier_workspace = workspace_key(frontier_row.workspace)?;
    let frontier_producer = frontier_row.producer.0.to_vec();
    let frontier_stream = frontier_row.stream.0.to_vec();
    let (frontier_digest, frontier_length_limit) = {
        use rusqlite::limits::Limit;
        let guard = new.lock()?;
        let digest: Vec<u8> = guard.query_row(
            "SELECT row_digest FROM native_frontier_v1 WHERE workspace=?1 AND producer=?2 AND stream=?3",
            params![&frontier_workspace, &frontier_producer, &frontier_stream],
            |row| row.get(0),
        )?;
        check_eq!(
            guard.execute(
                "UPDATE native_frontier_v1 SET row_digest=zeroblob(2097152) WHERE workspace=?1 AND producer=?2 AND stream=?3",
                params![&frontier_workspace, &frontier_producer, &frontier_stream],
            )?,
            1
        );
        (
            digest,
            guard.set_limit(Limit::SQLITE_LIMIT_LENGTH, 1_048_576)?,
        )
    };
    let oversized_frontier = new.restore_protected_native_heads_v1(
        new_primary.key,
        ingress,
        &snapshot,
        &routes,
        &mut protected_budget_v1(),
    );
    {
        use rusqlite::limits::Limit;
        let guard = new.lock()?;
        let _tight_limit = guard.set_limit(Limit::SQLITE_LIMIT_LENGTH, frontier_length_limit)?;
        check_eq!(
            guard.execute(
                "UPDATE native_frontier_v1 SET row_digest=?4 WHERE workspace=?1 AND producer=?2 AND stream=?3",
                params![&frontier_workspace, &frontier_producer, &frontier_stream, &frontier_digest],
            )?,
            1
        );
    }
    check_eq!(oversized_frontier, Err(IndexError::DigestConflict));

    let authority_row = snapshot
        .source_authorities
        .first()
        .ok_or("source authority absent")?;
    let authority_workspace = workspace_key(authority_row.workspace)?;
    let authority_workspace_epoch = int(authority_row.workspace_epoch)?;
    let authority_producer = authority_row.producer.0.to_vec();
    let (authority_digest, authority_length_limit) = {
        use rusqlite::limits::Limit;
        let guard = new.lock()?;
        let digest: Vec<u8> = guard.query_row(
            "SELECT row_digest FROM native_source_authority_v1 WHERE workspace=?1 AND workspace_epoch=?2 AND producer=?3",
            params![&authority_workspace, authority_workspace_epoch, &authority_producer],
            |row| row.get(0),
        )?;
        check_eq!(
            guard.execute(
                "UPDATE native_source_authority_v1 SET row_digest=zeroblob(2097152) WHERE workspace=?1 AND workspace_epoch=?2 AND producer=?3",
                params![&authority_workspace, authority_workspace_epoch, &authority_producer],
            )?,
            1
        );
        (
            digest,
            guard.set_limit(Limit::SQLITE_LIMIT_LENGTH, 1_048_576)?,
        )
    };
    let oversized_authority = new.restore_protected_native_heads_v1(
        new_primary.key,
        ingress,
        &snapshot,
        &routes,
        &mut protected_budget_v1(),
    );
    {
        use rusqlite::limits::Limit;
        let guard = new.lock()?;
        let _tight_limit = guard.set_limit(Limit::SQLITE_LIMIT_LENGTH, authority_length_limit)?;
        check_eq!(
            guard.execute(
                "UPDATE native_source_authority_v1 SET row_digest=?4 WHERE workspace=?1 AND workspace_epoch=?2 AND producer=?3",
                params![&authority_workspace, authority_workspace_epoch, &authority_producer, &authority_digest],
            )?,
            1
        );
    }
    check_eq!(oversized_authority, Err(IndexError::DigestConflict));

    let conflicting = OperationKey {
        workspace: map_workspace,
        ..operation(20_024, 224).key
    };
    let _unexpected = admit_new(
        &new,
        ImmutableOperation {
            key: conflicting,
            request: ObjectRef(digest_id(224)),
            source_mode: SourceOperationMode::Unchanged,
        },
    )?;
    check!(
        new.restore_protected_native_heads_v1(
            new_primary.key,
            ingress,
            &snapshot,
            &routes,
            &mut protected_budget_v1(),
        )
        .is_err()
    );
    // An imported workspace must not expose an undeclared Exact view even
    // when every declared route and the terminal journal still match.
    let mut orphan = map_view.clone();
    orphan.identity.sequence = orphan
        .identity
        .sequence
        .checked_add(1)
        .ok_or("view sequence")?;
    orphan.identity.digest = orphan.identity_digest()?;
    {
        let guard = new.lock()?;
        write_view(&*guard, &orphan)?;
        check_eq!(
            read_only::verify_imported_exact_views_v1(&*guard, &routes, &mut protected_budget_v1()),
            Err(IndexError::DigestConflict)
        );
    }
    Ok(())
}
