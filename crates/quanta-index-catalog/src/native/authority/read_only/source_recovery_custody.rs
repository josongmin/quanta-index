//! Independent Catalog protection under the admitted old-BOOT transaction.

use super::super::{
    attempt_ref, boot_record, decode, distinct_roots, fields_digest, lifetime,
    max_operation_key_bytes, operation_key, private_product_observation, source_seal, uint,
    view_blob, workspace_key,
};
use super::{Connection, IndexError, NativeBootManifest, WorkBudget, WorkUsage, params, sql};
use quanta_index_core::index::{
    Digest, MemoryLifetime, ObjectRef, OperationKey, OperationStatus, SourceOperationMode, ViewRef,
};

/// The caller authenticates the selected route and BOOT roles separately.
/// Every historical view and durable operation/work root keeps its own role
/// even when its object identity is equal to an exempted BOOT reference.
pub(super) fn visit_roots_v1(
    connection: &Connection,
    manifest: &NativeBootManifest,
    budget: &mut WorkBudget,
    mut visit: impl FnMut(&[ObjectRef], &mut WorkBudget) -> Result<(), IndexError>,
) -> Result<(), IndexError> {
    budget.charge(WorkUsage {
        reads: 10,
        ..WorkUsage::default()
    })?;
    let unsettled: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM native_ingress_v1)
                 OR EXISTS(SELECT 1 FROM native_ingress_intent_v1)
                 OR EXISTS(SELECT 1 FROM native_ingress_object_v1)
                 OR EXISTS(SELECT 1 FROM native_attempt_object_v1)
                 OR EXISTS(SELECT 1 FROM native_object_intent_v1)
                 OR EXISTS(SELECT 1 FROM native_bootstrap_v1)
                 OR EXISTS(SELECT 1 FROM native_bootstrap_object_v1)
                 OR EXISTS(SELECT 1 FROM native_object_install_v1)
                 OR EXISTS(SELECT 1 FROM native_object_install_edge_v1)
                 OR EXISTS(SELECT 1 FROM native_read_session_open_v1)",
            [],
            |row| row.get(0),
        )
        .map_err(|error| sql(&error))?;
    if unsettled {
        return Err(IndexError::Conflict);
    }
    verify_retained_product_roots_v1(connection, budget)?;
    let selected_view = manifest.publication.identity;
    lifetime::visit_pinned_views_for_source_recovery_v1(connection, budget, |view, budget| {
        // The retained-view scan below strictly walks every other pinned view.
        // Only a separate pin on the selected view needs a second physical role.
        if view.identity == selected_view {
            visit(&distinct_roots(view), budget)?;
        }
        Ok(())
    })?;
    visit_view_roots_v1(connection, selected_view, budget, &mut visit)?;
    visit_operation_objects(connection, manifest, budget, &mut visit)?;
    visit_work_objects(connection, budget, &mut visit)
}

/// The view-root index is used for the physical walk. Independently enumerate
/// Published Product observations so a missing or rebound index row cannot
/// remove a protected role from that walk.
pub(in crate::native::authority) fn verify_retained_product_roots_v1(
    connection: &Connection,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    budget.charge(WorkUsage {
        reads: 3,
        ..WorkUsage::default()
    })?;
    if !private_product_observation::view_custody_schema_installed(connection)? {
        return Ok(());
    }
    let has_source_seals = source_seal::schema_installed(connection)?;
    if has_source_seals {
        let mut statement = connection
            .prepare(
                "SELECT observation.operation IS NOT NULL
                 FROM native_published_source_seal_v1 AS seal
                 LEFT JOIN native_private_product_observation_v1 AS observation
                   ON observation.operation=seal.operation",
            )
            .map_err(|error| sql(&error))?;
        let mut rows = statement.query([]).map_err(|error| sql(&error))?;
        while let Some(row) = rows.next().map_err(|error| sql(&error))? {
            budget.charge(WorkUsage {
                reads: 2,
                ..WorkUsage::default()
            })?;
            if !row.get::<_, bool>(0).map_err(|error| sql(&error))? {
                return Err(IndexError::DigestConflict);
            }
        }
    }
    let max_key = max_operation_key_bytes()?;
    let key_bytes = u64::try_from(max_key).map_err(|_| IndexError::ResourceLimited)?;
    let key_limit = i64::try_from(max_key).map_err(|_| IndexError::ResourceLimited)?;
    let _scratch = budget
        .reserve_memory(boot_record::SCRATCH_BYTES, MemoryLifetime::Temporary)?
        .ok_or(IndexError::ResourceLimited)?;
    let mut statement = connection
        .prepare(
            "SELECT CASE WHEN typeof(operation)='blob' AND length(operation) BETWEEN 1 AND ?1
                         THEN operation END
             FROM native_private_product_observation_v1 ORDER BY operation",
        )
        .map_err(|error| sql(&error))?;
    let mut rows = statement
        .query(params![key_limit])
        .map_err(|error| sql(&error))?;
    while let Some(row) = rows.next().map_err(|error| sql(&error))? {
        budget.charge(WorkUsage {
            reads: 1,
            bytes: key_bytes,
            ..WorkUsage::default()
        })?;
        let key = view_blob(row, 0, 1, max_key, "Product observation operation shape")?;
        let operation = boot_record::decode_scanned_operation_key(key)?;
        boot_record::with_protected_operation(connection, operation, budget, |row, budget| {
            let OperationStatus::Published(view) = row.status else {
                return Ok(());
            };
            if row.immutable.source_mode == SourceOperationMode::Unchanged {
                return Ok(());
            }
            let retained = match boot_record::load_publication(connection, view, budget) {
                Ok(retained) => retained,
                Err(IndexError::SnapshotUnavailable) => return Ok(()),
                Err(error) => return Err(error),
            };
            if row.published_view.as_ref() != Some(&retained) {
                return Err(IndexError::DigestConflict);
            }
            if has_source_seals {
                match source_seal::read_published(connection, row, row.immutable.request, budget) {
                    Ok(sealed) => {
                        return sealed
                            .require_retained_product_root_v1(connection, budget)
                            .map(|_| ());
                    }
                    // Earlier Product-only publications may have a retained
                    // root in a Catalog that later selected Source seals.
                    Err(IndexError::SnapshotUnavailable) => {}
                    Err(error) => return Err(error),
                }
            }
            let observed = private_product_observation::read_row(
                connection,
                operation,
                private_product_observation::ObservationReadV1::PublishedEvidence,
                budget,
            )?
            .ok_or(IndexError::DigestConflict)?;
            if observed.attempt != attempt_ref(operation, row.fence)?
                || observed.immutable_request != row.immutable.request
            {
                return Err(IndexError::DigestConflict);
            }
            private_product_observation::require_retained_view_root(
                connection,
                view,
                operation,
                observed.structural_root,
                budget,
            )
            .map(|_| ())
        })?;
    }
    Ok(())
}

pub(in crate::native::authority) fn visit_view_roots_v1(
    connection: &Connection,
    selected: ViewRef,
    budget: &mut WorkBudget,
    visit: &mut impl FnMut(&[ObjectRef], &mut WorkBudget) -> Result<(), IndexError>,
) -> Result<(), IndexError> {
    let max_workspace_bytes = lifetime::max_workspace_key_bytes()?;
    let mut statement = connection
        .prepare(
            "SELECT CASE WHEN typeof(workspace)='blob' AND length(workspace) BETWEEN 1 AND ?1
                         THEN workspace END, epoch, sequence,
                    CASE WHEN typeof(identity_digest)='blob' AND length(identity_digest)=32
                         THEN identity_digest END
             FROM native_view_v1 ORDER BY workspace,epoch,sequence",
        )
        .map_err(|error| sql(&error))?;
    let mut rows = statement
        .query(params![max_workspace_bytes])
        .map_err(|error| sql(&error))?;
    let _scratch = budget
        .reserve_memory(boot_record::SCRATCH_BYTES, MemoryLifetime::Temporary)?
        .ok_or(IndexError::ResourceLimited)?;
    while let Some(row) = rows.next().map_err(|error| sql(&error))? {
        budget.charge(WorkUsage {
            reads: 1,
            bytes: uint(max_workspace_bytes)?
                .checked_add(48)
                .ok_or(IndexError::ResourceLimited)?,
            ..WorkUsage::default()
        })?;
        let key = view_blob(
            row,
            0,
            1,
            usize::try_from(max_workspace_bytes).map_err(|_| IndexError::ResourceLimited)?,
            "retained view workspace shape",
        )?;
        let workspace = decode(key)?;
        if workspace_key(workspace)? != key {
            return Err(IndexError::DigestConflict);
        }
        let view = ViewRef {
            workspace,
            epoch: uint(row.get(1).map_err(|error| sql(&error))?)?,
            sequence: uint(row.get(2).map_err(|error| sql(&error))?)?,
            digest: reference(row, 3, "retained view identity shape")?.0,
        };
        if view != selected {
            let old = boot_record::load_publication(connection, view, budget)?;
            visit(&distinct_roots(&old), budget)?;
        }
        // This separately retained root can reach the same Source record
        // through a Structural contribution, including for the selected view.
        if let Some(root) =
            private_product_observation::retained_view_root(connection, view, budget)?
        {
            visit(&[root], budget)?;
        }
    }
    Ok(())
}

fn visit_operation_objects(
    connection: &Connection,
    manifest: &NativeBootManifest,
    budget: &mut WorkBudget,
    visit: &mut impl FnMut(&[ObjectRef], &mut WorkBudget) -> Result<(), IndexError>,
) -> Result<(), IndexError> {
    let max_key = max_operation_key_bytes()?;
    let mut statement = connection
        .prepare(
            "SELECT CASE WHEN typeof(owner.operation)='blob'
                               AND length(owner.operation) BETWEEN 1 AND ?1 THEN owner.operation END,
                    CASE WHEN typeof(edge.object)='blob' AND length(edge.object)=32 THEN edge.object END,
                    CASE WHEN typeof(edge.row_digest)='blob' AND length(edge.row_digest)=32
                         THEN edge.row_digest END
             FROM native_operation_object_v1 AS edge LEFT JOIN native_operation_v1 AS owner
               ON owner.operation_id=edge.operation_id
             ORDER BY edge.operation_id,edge.object",
        )
        .map_err(|error| sql(&error))?;
    let mut rows = statement
        .query(params![
            i64::try_from(max_key).map_err(|_| IndexError::ResourceLimited)?
        ])
        .map_err(|error| sql(&error))?;
    let _scratch = budget
        .reserve_memory(boot_record::SCRATCH_BYTES, MemoryLifetime::Temporary)?
        .ok_or(IndexError::ResourceLimited)?;
    let owners = manifest.publication.source.owners.0;
    let route = manifest
        .protected_source_routes
        .ok_or(IndexError::SnapshotUnavailable)?
        .object;
    let bytes = u64::try_from(max_key)
        .ok()
        .and_then(|bytes| bytes.checked_add(64))
        .ok_or(IndexError::ResourceLimited)?;
    while let Some(row) = rows.next().map_err(|error| sql(&error))? {
        budget.charge(WorkUsage {
            reads: 1,
            bytes,
            ..WorkUsage::default()
        })?;
        let key = view_blob(row, 0, 1, max_key, "operation custody key shape")?;
        let operation: OperationKey = decode(key)?;
        let object = reference(row, 1, "operation custody object shape")?;
        if operation_key(operation)? != key
            || reference(row, 2, "operation custody digest shape")?
                .0
                .0
                .as_slice()
                != fields_digest(b"qidx.native.opobject.v1", &(key, object.0.0.as_slice()))?
                    .as_slice()
        {
            return Err(IndexError::DigestConflict);
        }
        if operation == manifest.operation.key && (Some(object) == owners || object == route) {
            // Only the primary operation's selected BOOT edges are exempted.
            // Its request and every other op-object edge remain strict roots.
            continue;
        }
        visit(&[object], budget)?;
    }
    Ok(())
}

fn visit_work_objects(
    connection: &Connection,
    budget: &mut WorkBudget,
    visit: &mut impl FnMut(&[ObjectRef], &mut WorkBudget) -> Result<(), IndexError>,
) -> Result<(), IndexError> {
    let mut statement = connection
        .prepare(
            "SELECT CASE WHEN typeof(owner.work)='blob' AND length(owner.work)=32 THEN owner.work END,
                    CASE WHEN typeof(edge.object)='blob' AND length(edge.object)=32 THEN edge.object END,
                    CASE WHEN typeof(edge.row_digest)='blob' AND length(edge.row_digest)=32
                         THEN edge.row_digest END
             FROM native_work_object_v1 AS edge LEFT JOIN native_work_v1 AS owner
               ON owner.work=edge.work
             ORDER BY edge.work,edge.object",
        )
        .map_err(|error| sql(&error))?;
    let mut rows = statement.query([]).map_err(|error| sql(&error))?;
    let _scratch = budget
        .reserve_memory(boot_record::SCRATCH_BYTES, MemoryLifetime::Temporary)?
        .ok_or(IndexError::ResourceLimited)?;
    while let Some(row) = rows.next().map_err(|error| sql(&error))? {
        budget.charge(WorkUsage {
            reads: 1,
            bytes: 96,
            ..WorkUsage::default()
        })?;
        let key = view_blob(row, 0, 32, 32, "work custody key shape")?;
        let object = reference(row, 1, "work custody object shape")?;
        if reference(row, 2, "work custody digest shape")?
            .0
            .0
            .as_slice()
            != fields_digest(b"qidx.native.workobject.v1", &(key, object.0.0.as_slice()))?
                .as_slice()
        {
            return Err(IndexError::DigestConflict);
        }
        visit(&[object], budget)?;
    }
    Ok(())
}

fn reference(
    row: &rusqlite::Row<'_>,
    index: usize,
    error: &'static str,
) -> Result<ObjectRef, IndexError> {
    let bytes = view_blob(row, index, 32, 32, error)?
        .try_into()
        .map_err(|_| IndexError::DigestConflict)?;
    Ok(ObjectRef(Digest(bytes)))
}
