//! Borrow the exact settled Catalog ledger of selected protected Native heads.
//! The held root and physical object closure are authenticated by the caller.

use super::super::{
    check_digest, decode_stored_operation,
    json_size::{charged_json_len, charged_json_sha256},
    protected_native_import::{canonical_row_v1, operation_scratch_v1, validate_claims_v1},
    workspace_integrity::require_attached_event_claims_v1,
};
use super::*;
use quanta_index_contract::index::{
    MAX_NATIVE_PROTECTED_SNAPSHOT_BYTES_V1, MAX_NATIVE_PROTECTED_SNAPSHOT_ROWS_V1,
    NativeProtectedFrontierV1, NativeProtectedNativeOriginV1, NativeProtectedNativeSnapshotV1,
    NativeProtectedSnapshotPlanV1, NativeProtectedSourceAuthorityV1, ObjectRef,
};
use sha2::{Digest as _, Sha256};
use std::mem::size_of;

fn bounded_blob<'a>(
    row: &'a rusqlite::Row<'_>,
    column: usize,
    maximum: usize,
) -> Result<&'a [u8], IndexError> {
    let ValueRef::Blob(bytes) = row.get_ref(column).map_err(|error| sql(&error))? else {
        return Err(IndexError::DigestConflict);
    };
    if bytes.is_empty() || bytes.len() > maximum {
        return Err(IndexError::DigestConflict);
    }
    Ok(bytes)
}

fn charge_snapshot_row_bytes(sizes: &[usize], budget: &mut WorkBudget) -> Result<(), IndexError> {
    let bytes = sizes
        .iter()
        .copied()
        .try_fold(0_usize, usize::checked_add)
        .and_then(|bytes| u64::try_from(bytes).ok())
        .ok_or(IndexError::ResourceLimited)?;
    budget.charge(WorkUsage {
        bytes,
        ..WorkUsage::default()
    })
}

fn allocate_snapshot_rows<T>(capacity: usize) -> Result<Vec<T>, IndexError> {
    let mut rows = Vec::new();
    rows.try_reserve_exact(capacity)
        .map_err(|_error| IndexError::ResourceLimited)?;
    if rows.capacity() > capacity {
        return Err(IndexError::ResourceLimited);
    }
    Ok(rows)
}

fn copy_snapshot_bytes(bytes: &[u8]) -> Result<Vec<u8>, IndexError> {
    let mut copy = allocate_snapshot_rows(bytes.len())?;
    copy.extend_from_slice(bytes);
    Ok(copy)
}

fn sort_and_dedup_snapshot_keys<T: Ord>(
    values: &mut Vec<T>,
    comparison_bytes: u64,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    super::super::fallible_sort::sort_by(values, |left, right| {
        budget.charge(WorkUsage {
            bytes: comparison_bytes,
            ..WorkUsage::default()
        })?;
        Ok(left.cmp(right))
    })?;
    if values.is_empty() {
        return Ok(());
    }
    let mut unique = 1_usize;
    for next in 1..values.len() {
        budget.charge(WorkUsage {
            bytes: comparison_bytes,
            ..WorkUsage::default()
        })?;
        let last = unique.checked_sub(1).ok_or(IndexError::DigestConflict)?;
        let previous = values.get(last).ok_or(IndexError::DigestConflict)?;
        let candidate = values.get(next).ok_or(IndexError::DigestConflict)?;
        if previous != candidate {
            values.swap(unique, next);
            unique = unique.checked_add(1).ok_or(IndexError::ResourceLimited)?;
        }
    }
    values.truncate(unique);
    Ok(())
}

/// Visit the funded snapshot after the admitted SQLite connection has closed
/// and its input identities have been rechecked. The caller retains the old
/// root lease while consuming the snapshot and its physical object closure.
pub fn visit_native_protected_snapshot_rows_v1<T>(
    state_root: &Path,
    io: &dyn CatalogReadOnlyIoAdmission,
    manifest: &NativeBootManifest,
    routes: &NativeProtectedSourceRoutesV1,
    budget: &mut WorkBudget,
    visit: impl FnOnce(&NativeProtectedNativeSnapshotV1, &mut WorkBudget) -> Result<T, IndexError>,
) -> Result<T, IndexError> {
    visit_funded_snapshot(
        state_root,
        io,
        manifest,
        routes,
        budget,
        |snapshot, budget| visit(&snapshot.rows, budget),
    )
}

/// Visit the funded rows and their physical plan after the Catalog read closes.
/// The plan is hashed under the same budget that counted the canonical payload.
pub fn visit_native_protected_snapshot_with_plan_v1<T>(
    state_root: &Path,
    io: &dyn CatalogReadOnlyIoAdmission,
    manifest: &NativeBootManifest,
    routes: &NativeProtectedSourceRoutesV1,
    budget: &mut WorkBudget,
    visit: impl FnOnce(
        &NativeProtectedNativeSnapshotV1,
        &NativeProtectedSnapshotPlanV1,
        &mut WorkBudget,
    ) -> Result<T, IndexError>,
) -> Result<T, IndexError> {
    visit_funded_snapshot(
        state_root,
        io,
        manifest,
        routes,
        budget,
        |snapshot, budget| {
            let plan = plan_snapshot(&snapshot.rows, snapshot.payload_len, budget)?;
            visit(&snapshot.rows, &plan, budget)
        },
    )
}

fn visit_funded_snapshot<T>(
    state_root: &Path,
    io: &dyn CatalogReadOnlyIoAdmission,
    manifest: &NativeBootManifest,
    routes: &NativeProtectedSourceRoutesV1,
    budget: &mut WorkBudget,
    visit: impl FnOnce(&FundedSnapshot, &mut WorkBudget) -> Result<T, IndexError>,
) -> Result<T, IndexError> {
    let snapshot = with_admitted_connection(
        state_root,
        io,
        budget,
        32_768,
        |error| error,
        |connection, path, budget, allocation| {
            let (observed, _, _, _) = inspect(
                connection,
                path,
                None,
                RollbackCheck::None,
                None,
                None,
                budget,
                allocation,
            )?;
            if observed.selected.as_ref() != Some(manifest) {
                return Err(IndexError::DigestConflict);
            }
            read_native_protected_snapshot_connection_v1(
                connection,
                observed.root_nonce,
                manifest,
                routes,
                budget,
            )
        },
    )?;
    budget.checkpoint()?;
    let value = visit(&snapshot, budget)?;
    budget.checkpoint()?;
    Ok(value)
}

#[cfg(test)]
pub(crate) fn visit_native_protected_snapshot_connection_v1<T>(
    connection: &Connection,
    root_nonce: [u8; 32],
    manifest: &NativeBootManifest,
    routes: &NativeProtectedSourceRoutesV1,
    budget: &mut WorkBudget,
    visit: impl FnOnce(&NativeProtectedNativeSnapshotV1, &mut WorkBudget) -> Result<T, IndexError>,
) -> Result<T, IndexError> {
    let snapshot = read_native_protected_snapshot_connection_v1(
        connection, root_nonce, manifest, routes, budget,
    )?;
    let value = visit(&snapshot.rows, budget)?;
    budget.checkpoint()?;
    Ok(value)
}

struct FundedSnapshot {
    rows: NativeProtectedNativeSnapshotV1,
    payload_len: usize,
    _memory: MemoryLease,
}

fn plan_snapshot(
    snapshot: &NativeProtectedNativeSnapshotV1,
    payload_len: usize,
    budget: &mut WorkBudget,
) -> Result<NativeProtectedSnapshotPlanV1, IndexError> {
    charge_snapshot_row_bytes(&[payload_len], budget)?;
    snapshot
        .physical_plan_with_payload_len_and_work_v1(payload_len, &mut || budget.checkpoint())
        .map_err(|cause| cause.into_error(|_| IndexError::DigestConflict))
}

fn read_native_protected_snapshot_connection_v1(
    connection: &Connection,
    root_nonce: [u8; 32],
    manifest: &NativeBootManifest,
    routes: &NativeProtectedSourceRoutesV1,
    budget: &mut WorkBudget,
) -> Result<FundedSnapshot, IndexError> {
    let census = prepare_snapshot_census(connection, manifest, routes, budget)?;
    let SnapshotRowCounts {
        counts:
            [
                operation_count,
                claim_count,
                frontier_count,
                authority_count,
            ],
        genesis_count,
        raw_bytes,
        keys,
    } = measure_snapshot_rows(connection, routes, &census.workspaces, budget)?;
    // Count every root before deduplication. The settled SQL transaction
    // fixes the row counts and the raw sizes through the scans below.
    let root_capacity = routes
        .heads
        .len()
        .checked_mul(10)
        .and_then(|heads| {
            routes
                .repomap_heads
                .len()
                .checked_mul(11)
                .and_then(|maps| heads.checked_add(maps))
        })
        .and_then(|roots| roots.checked_add(1))
        .ok_or(IndexError::ResourceLimited)?;
    let backing = [
        (operation_count, size_of::<Vec<u8>>()),
        (claim_count, size_of::<Vec<u8>>()),
        (frontier_count, size_of::<NativeProtectedFrontierV1>()),
        (
            authority_count,
            size_of::<NativeProtectedSourceAuthorityV1>(),
        ),
        (genesis_count, size_of::<CatalogView>()),
        (root_capacity, size_of::<ObjectRef>()),
    ]
    .into_iter()
    .try_fold(raw_bytes, |total, (count, size)| {
        let bytes = u64::try_from(count.checked_mul(size)?).ok()?;
        total.checked_add(bytes)
    })
    .ok_or(IndexError::ResourceLimited)?;
    let snapshot_memory = budget
        .reserve_memory(backing, MemoryLifetime::Temporary)?
        .ok_or(IndexError::ResourceLimited)?;
    let mut result = NativeProtectedNativeSnapshotV1 {
        wire_version: NativeProtectedNativeSnapshotV1::WIRE_VERSION,
        source_root_nonce: Digest(root_nonce),
        source_routes: census.route,
        operation_rows: allocate_snapshot_rows(operation_count)?,
        genesis_views: allocate_snapshot_rows(genesis_count)?,
        frontiers: allocate_snapshot_rows(frontier_count)?,
        source_authorities: allocate_snapshot_rows(authority_count)?,
        event_claims: allocate_snapshot_rows(claim_count)?,
        roots: allocate_snapshot_rows(root_capacity)?,
    };
    result.roots.push(census.route);
    scan_snapshot_rows(
        connection,
        routes,
        &census.workspaces,
        keys,
        budget,
        |row, _budget| {
            match row {
                SnapshotRow::Operation(payload) => {
                    result.operation_rows.push(copy_snapshot_bytes(payload)?);
                }
                SnapshotRow::Claim(payload) => {
                    result.event_claims.push(copy_snapshot_bytes(payload)?);
                }
                SnapshotRow::Frontier(frontier) => result.frontiers.push(frontier),
                SnapshotRow::Authority(authority) => result.source_authorities.push(authority),
                SnapshotRow::Genesis(genesis) => result.genesis_views.push(genesis.clone()),
            }
            Ok(())
        },
    )?;
    for head in &routes.heads {
        result.roots.extend([
            head.operation.request,
            head.source_operation.request,
            head.publication.profile,
            head.source_publication.profile,
        ]);
        result.roots.extend(
            [
                head.publication.source.owners.0,
                head.publication.source.paths.0,
                head.publication.source.frontiers.0,
                head.publication.projections.0,
                head.publication.members.0,
                head.publication.coverage.0,
            ]
            .into_iter()
            .flatten(),
        );
    }
    for head in &routes.repomap_heads {
        result.roots.push(head.operation.request);
        result.roots.push(head.publication.profile);
        result.roots.push(head.source_publication.profile);
        if let Some(source) = head.source_operation.as_ref() {
            result.roots.push(source.request);
        }
        result.roots.extend(
            [
                head.publication.source.owners.0,
                head.publication.source.paths.0,
                head.publication.source.frontiers.0,
                head.publication.projections.0,
                head.publication.members.0,
                head.publication.coverage.0,
            ]
            .into_iter()
            .flatten(),
        );
        result.roots.push(head.member_binding);
    }
    let root_comparison_bytes = size_of::<ObjectRef>()
        .checked_mul(2)
        .and_then(|bytes| u64::try_from(bytes).ok())
        .ok_or(IndexError::ResourceLimited)?;
    sort_and_dedup_snapshot_keys(&mut result.roots, root_comparison_bytes, budget)?;
    validate_snapshot_claims(&result, budget)?;
    result
        .validate_shape_v1()
        .map_err(|_| IndexError::ResourceLimited)?;
    let payload_len = charged_json_len(
        &result,
        MAX_NATIVE_PROTECTED_SNAPSHOT_BYTES_V1,
        budget,
        |_| IndexError::ResourceLimited,
    )?;
    Ok(FundedSnapshot {
        rows: result,
        payload_len,
        _memory: snapshot_memory,
    })
}

/// Compact result of an authenticated predecessor census. It retains no
/// decoded snapshot rows or physical payload backing.
pub struct NativeProtectedSnapshotWitnessV1 {
    origin: NativeProtectedNativeOriginV1,
    pages: [Option<ObjectRef>; 2],
    counts: [usize; 5],
    digests: [[u8; 32]; 5],
}

impl NativeProtectedSnapshotWitnessV1 {
    pub fn origin_v1(&self) -> &NativeProtectedNativeOriginV1 {
        &self.origin
    }

    pub fn object_references_v1(&self) -> impl Iterator<Item = ObjectRef> {
        std::iter::once(self.origin.snapshot).chain(self.pages.into_iter().flatten())
    }

    fn from_snapshot(
        snapshot: &NativeProtectedNativeSnapshotV1,
        plan: &NativeProtectedSnapshotPlanV1,
        budget: &mut WorkBudget,
    ) -> Result<Self, IndexError> {
        let pages = if let Some((_, _, children)) = plan.manifest_v1() {
            let [first, second] = children else {
                return Err(IndexError::DigestConflict);
            };
            [Some(*first), Some(*second)]
        } else {
            [None, None]
        };
        let mut digests = SnapshotRowDigests::new(budget)?;
        for row in snapshot
            .operation_rows
            .iter()
            .map(|row| SnapshotRow::Operation(row))
            .chain(
                snapshot
                    .event_claims
                    .iter()
                    .map(|row| SnapshotRow::Claim(row)),
            )
            .chain(
                snapshot
                    .frontiers
                    .iter()
                    .cloned()
                    .map(SnapshotRow::Frontier),
            )
            .chain(
                snapshot
                    .source_authorities
                    .iter()
                    .cloned()
                    .map(SnapshotRow::Authority),
            )
            .chain(snapshot.genesis_views.iter().map(SnapshotRow::Genesis))
        {
            digests.record(row, budget)?;
        }
        Ok(Self {
            origin: NativeProtectedNativeOriginV1 {
                source_root_nonce: snapshot.source_root_nonce,
                source_routes: snapshot.source_routes,
                snapshot: plan.reference_v1(),
            },
            pages,
            counts: [
                snapshot.operation_rows.len(),
                snapshot.event_claims.len(),
                snapshot.frontiers.len(),
                snapshot.source_authorities.len(),
                snapshot.genesis_views.len(),
            ],
            digests: digests.finish(),
        })
    }
}

/// Read and validate every predecessor row before producing a fixed-width
/// witness for the later destination comparison.
pub fn read_native_protected_snapshot_witness_v1(
    state_root: &Path,
    io: &dyn CatalogReadOnlyIoAdmission,
    manifest: &NativeBootManifest,
    routes: &NativeProtectedSourceRoutesV1,
    budget: &mut WorkBudget,
) -> Result<NativeProtectedSnapshotWitnessV1, IndexError> {
    visit_native_protected_snapshot_with_plan_v1(
        state_root,
        io,
        manifest,
        routes,
        budget,
        NativeProtectedSnapshotWitnessV1::from_snapshot,
    )
}

struct SnapshotRowDigests([Sha256; 5]);

impl SnapshotRowDigests {
    fn new(budget: &mut WorkBudget) -> Result<Self, IndexError> {
        const DOMAIN: &[u8] = b"qidx.native.protected-snapshot.census.v1\0";
        let seed_bytes = DOMAIN
            .len()
            .checked_add(1)
            .and_then(|bytes| bytes.checked_mul(5))
            .ok_or(IndexError::ResourceLimited)?;
        charge_snapshot_row_bytes(&[seed_bytes], budget)?;
        Ok(Self(std::array::from_fn(|family| {
            let mut digest = Sha256::new();
            digest.update(DOMAIN);
            digest.update([family as u8]);
            digest
        })))
    }

    fn record(&mut self, row: SnapshotRow<'_>, budget: &mut WorkBudget) -> Result<(), IndexError> {
        // Each family is its own ordered sequence of fixed-width row hashes.
        // Individual payload lengths cannot alias row boundaries.
        let (family, hash) = match row {
            SnapshotRow::Operation(bytes) => (0, hash_snapshot_bytes(bytes, budget)?),
            SnapshotRow::Claim(bytes) => (1, hash_snapshot_bytes(bytes, budget)?),
            SnapshotRow::Frontier(frontier) => (2, hash_snapshot_row(&frontier, budget)?),
            SnapshotRow::Authority(authority) => (3, hash_snapshot_row(&authority, budget)?),
            SnapshotRow::Genesis(genesis) => (4, hash_snapshot_row(genesis, budget)?),
        };
        charge_snapshot_row_bytes(&[hash.len()], budget)?;
        self.0[family].update(hash);
        Ok(())
    }

    fn finish(self) -> [[u8; 32]; 5] {
        self.0.map(|digest| digest.finalize().into())
    }
}

fn hash_snapshot_bytes(bytes: &[u8], budget: &mut WorkBudget) -> Result<[u8; 32], IndexError> {
    let mut digest = Sha256::new();
    for chunk in bytes.chunks(65_536) {
        charge_snapshot_row_bytes(&[chunk.len()], budget)?;
        digest.update(chunk);
    }
    Ok(digest.finalize().into())
}

fn hash_snapshot_row(
    row: &impl serde::Serialize,
    budget: &mut WorkBudget,
) -> Result<[u8; 32], IndexError> {
    charged_json_sha256(
        row,
        MAX_NATIVE_PROTECTED_SNAPSHOT_BYTES_V1,
        budget,
        |error| IndexError::Storage(error.to_string()),
    )
}

/// Compare every destination row against the authenticated predecessor.
/// The caller binds the origin and verifies the destination Exact views.
pub(in crate::native::authority) fn compare_native_protected_snapshot_witness_connection_v1(
    connection: &Connection,
    manifest: &NativeBootManifest,
    routes: &NativeProtectedSourceRoutesV1,
    original: &NativeProtectedSnapshotWitnessV1,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    let census = prepare_snapshot_census(connection, manifest, routes, budget)?;
    let measured = measure_snapshot_rows(connection, routes, &census.workspaces, budget)?;
    let [operations, claims, frontiers, authorities] = measured.counts;
    if [
        operations,
        claims,
        frontiers,
        authorities,
        measured.genesis_count,
    ] != original.counts
    {
        return Err(IndexError::DigestConflict);
    }
    let mut digests = SnapshotRowDigests::new(budget)?;
    scan_snapshot_rows(
        connection,
        routes,
        &census.workspaces,
        measured.keys,
        budget,
        |row, budget| digests.record(row, budget),
    )?;
    if digests.finish() != original.digests {
        return Err(IndexError::DigestConflict);
    }
    budget.checkpoint()
}

#[cfg(test)]
pub(in crate::native::authority) fn compare_native_protected_snapshot_connection_v1(
    connection: &Connection,
    manifest: &NativeBootManifest,
    routes: &NativeProtectedSourceRoutesV1,
    original: &NativeProtectedNativeSnapshotV1,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    let payload_len = charged_json_len(
        original,
        MAX_NATIVE_PROTECTED_SNAPSHOT_BYTES_V1,
        budget,
        |_| IndexError::DigestConflict,
    )?;
    let plan = plan_snapshot(original, payload_len, budget)?;
    let original = NativeProtectedSnapshotWitnessV1::from_snapshot(original, &plan, budget)?;
    compare_native_protected_snapshot_witness_connection_v1(
        connection, manifest, routes, &original, budget,
    )
}

fn validate_snapshot_claims(
    snapshot: &NativeProtectedNativeSnapshotV1,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    // Use the restore validator to check the exact owner of each claim and
    // coverage of every Published event.
    let (_claim_memory, _claims) = validate_claims_v1(snapshot, budget).map_err(|error| {
        if error == IndexError::DigestConflict {
            IndexError::Conflict
        } else {
            error
        }
    })?;
    budget.checkpoint()
}

struct SnapshotCensus {
    route: ObjectRef,
    workspaces: Vec<WorkspaceKey>,
    _memory: MemoryLease,
}

fn prepare_snapshot_census(
    connection: &Connection,
    manifest: &NativeBootManifest,
    routes: &NativeProtectedSourceRoutesV1,
    budget: &mut WorkBudget,
) -> Result<SnapshotCensus, IndexError> {
    if boot_record::read_stored(connection)?.as_ref() != Some(manifest) {
        return Err(IndexError::DigestConflict);
    }
    boot_record::validate_custody(connection, manifest, budget)?;
    let route = manifest
        .protected_source_routes
        .ok_or(IndexError::SnapshotUnavailable)?;
    if usize::try_from(route.count).ok() != Some(routes.heads.len()) {
        return Err(IndexError::DigestConflict);
    }
    let _binding = boot_manifest::validate_protected_routes(
        connection,
        manifest.operation.key,
        route.object,
        routes,
        true,
        None,
        budget,
    )?;

    require_attached_event_claims_v1(connection, budget)?;

    let capacity = routes
        .heads
        .len()
        .checked_add(routes.repomap_heads.len())
        .ok_or(IndexError::ResourceLimited)?;
    let workspace_backing = u64::try_from(capacity)
        .map_err(|_| IndexError::ResourceLimited)?
        .checked_mul(
            u64::try_from(std::mem::size_of::<WorkspaceKey>())
                .map_err(|_| IndexError::ResourceLimited)?,
        )
        .and_then(|bytes| bytes.checked_add(65_536))
        .ok_or(IndexError::ResourceLimited)?;
    let workspace_memory = budget
        .reserve_memory(workspace_backing, MemoryLifetime::Temporary)?
        .ok_or(IndexError::ResourceLimited)?;
    let mut workspaces = allocate_snapshot_rows(capacity)?;
    workspaces.extend(routes.heads.iter().map(|head| head.operation.key.workspace));
    workspaces.extend(
        routes
            .repomap_heads
            .iter()
            .map(|head| head.operation.key.workspace),
    );
    let workspace_comparison_bytes = size_of::<WorkspaceKey>()
        .checked_mul(2)
        .and_then(|bytes| u64::try_from(bytes).ok())
        .ok_or(IndexError::ResourceLimited)?;
    sort_and_dedup_snapshot_keys(&mut workspaces, workspace_comparison_bytes, budget)?;
    Ok(SnapshotCensus {
        route: route.object,
        workspaces,
        _memory: workspace_memory,
    })
}

enum SnapshotRow<'a> {
    Operation(&'a [u8]),
    Claim(&'a [u8]),
    Frontier(NativeProtectedFrontierV1),
    Authority(NativeProtectedSourceAuthorityV1),
    Genesis(&'a CatalogView),
}

struct SnapshotSqlKey {
    bytes: Vec<u8>,
    payload_bytes: i64,
}

const CLAIM_KEYS_SQL: &str = "SELECT CASE WHEN c.identity IS NULL THEN 0 ELSE 1 END,
                    CASE WHEN c.identity IS NOT NULL AND typeof(c.identity)='blob' AND length(c.identity) BETWEEN 1 AND 4096 THEN c.identity END,
                    CASE WHEN c.identity IS NOT NULL AND typeof(c.payload)='blob' AND length(c.payload) BETWEEN 1 AND 4096 THEN length(c.payload) END
               FROM native_operation_v1 AS o INDEXED BY native_operation_workspace_idx_v1
               LEFT JOIN native_event_claim_v1 AS c INDEXED BY native_event_claim_operation_idx_v1
                 ON c.operation=o.operation
              WHERE o.workspace=?1";

fn charge_snapshot_key_comparison(width: usize, budget: &mut WorkBudget) -> Result<(), IndexError> {
    let bytes = width
        .checked_mul(2)
        .and_then(|bytes| bytes.checked_add(2 * size_of::<SnapshotSqlKey>()))
        .and_then(|bytes| u64::try_from(bytes).ok())
        .ok_or(IndexError::ResourceLimited)?;
    budget.charge(WorkUsage {
        bytes,
        ..WorkUsage::default()
    })
}

fn shared_snapshot_key_prefix(
    keys: &[SnapshotSqlKey],
    budget: &mut WorkBudget,
) -> Result<usize, IndexError> {
    let Some((first, rest)) = keys.split_first() else {
        return Ok(0);
    };
    let mut prefix = first.bytes.len();
    for key in rest {
        let width = prefix.min(key.bytes.len());
        charge_snapshot_key_comparison(width, budget)?;
        prefix = first
            .bytes
            .iter()
            .zip(&key.bytes)
            .take(width)
            .position(|(left, right)| left != right)
            .unwrap_or(width);
        if prefix == 0 {
            break;
        }
    }
    Ok(prefix)
}

fn collect_sorted_keys(
    connection: &Connection,
    sql_query: &str,
    bindings: impl rusqlite::Params,
    allow_claimless_owner: bool,
    mut remaining_bytes: u64,
    keys: &mut Vec<SnapshotSqlKey>,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    let mut statement = connection
        .prepare_cached(sql_query)
        .map_err(|error| sql(&error))?;
    let mut rows = statement.query(bindings).map_err(|error| sql(&error))?;
    loop {
        budget.charge(WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        })?;
        let Some(row) = rows.next().map_err(|error| sql(&error))? else {
            break;
        };
        let present: i64 = row.get(0).map_err(|error| sql(&error))?;
        if present == 0 && allow_claimless_owner {
            continue;
        }
        if present != 1 {
            return Err(IndexError::DigestConflict);
        }
        let key = bounded_blob(row, 1, 4096)?;
        let payload_bytes = row
            .get::<_, Option<i64>>(2)
            .map_err(|error| sql(&error))?
            .ok_or(IndexError::DigestConflict)?;
        let _payload_bytes = uint(payload_bytes)?;
        budget.charge(WorkUsage {
            bytes: u64::try_from(
                key.len()
                    .checked_add(size_of::<i64>())
                    .ok_or(IndexError::ResourceLimited)?,
            )
            .map_err(|_| IndexError::ResourceLimited)?,
            ..WorkUsage::default()
        })?;
        remaining_bytes = remaining_bytes
            .checked_sub(u64::try_from(key.len()).map_err(|_| IndexError::ResourceLimited)?)
            .ok_or(IndexError::ResourceLimited)?;
        if keys.len() == keys.capacity() {
            return Err(IndexError::ResourceLimited);
        }
        keys.push(SnapshotSqlKey {
            bytes: copy_snapshot_bytes(key)?,
            payload_bytes,
        });
    }
    // Prove the shared prefix once. The suffixes then determine the V1 BLOB
    // order for this workspace.
    let prefix = shared_snapshot_key_prefix(keys, budget)?;
    super::super::fallible_sort::sort_by(keys, |left, right| {
        let left = left.bytes.get(prefix..).ok_or(IndexError::DigestConflict)?;
        let right = right
            .bytes
            .get(prefix..)
            .ok_or(IndexError::DigestConflict)?;
        charge_snapshot_key_comparison(left.len().min(right.len()), budget)?;
        Ok(left.cmp(right))
    })
}

fn scan_snapshot_rows(
    connection: &Connection,
    routes: &NativeProtectedSourceRoutesV1,
    workspaces: &[WorkspaceKey],
    key_backing: SnapshotKeyBacking,
    budget: &mut WorkBudget,
    mut visit: impl FnMut(SnapshotRow<'_>, &mut WorkBudget) -> Result<(), IndexError>,
) -> Result<(), IndexError> {
    let key_bytes = key_backing
        .count
        .checked_mul(size_of::<SnapshotSqlKey>())
        .and_then(|bytes| u64::try_from(bytes).ok())
        .and_then(|bytes| bytes.checked_add(key_backing.bytes))
        .ok_or(IndexError::ResourceLimited)?;
    let _key_memory = budget
        .reserve_memory(key_bytes, MemoryLifetime::Temporary)?
        .ok_or(IndexError::ResourceLimited)?;
    let mut keys = allocate_snapshot_rows(key_backing.count)?;
    let mut operation_row = connection
        .prepare(
            "SELECT epoch,
                    CASE WHEN typeof(payload)='blob' AND length(payload)=?3 THEN payload END,
                    CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
               FROM native_operation_v1 WHERE operation=?1 AND workspace=?2",
        )
        .map_err(|error| sql(&error))?;
    let mut claim_row = connection
        .prepare(
            "SELECT CASE WHEN typeof(operation)='blob' AND length(operation) BETWEEN 1 AND 4096 THEN operation END,
                    CASE WHEN typeof(payload)='blob' AND length(payload)=?2 THEN payload END,
                    CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
               FROM native_event_claim_v1 WHERE identity=?1",
        )
        .map_err(|error| sql(&error))?;
    let max_operation_bytes = i64::try_from(MAX_NATIVE_PROTECTED_SNAPSHOT_BYTES_V1)
        .map_err(|_| IndexError::ResourceLimited)?;
    for &workspace in workspaces {
        let scope = workspace_key(workspace)?;
        collect_sorted_keys(
            connection,
            "SELECT 1,
                    CASE WHEN typeof(operation)='blob' AND length(operation) BETWEEN 1 AND 4096 THEN operation END,
                    CASE WHEN typeof(payload)='blob' AND length(payload) BETWEEN 1 AND ?2 THEN length(payload) END
               FROM native_operation_v1 INDEXED BY native_operation_workspace_idx_v1 WHERE workspace=?1",
            params![&scope, max_operation_bytes],
            false,
            key_backing.bytes,
            &mut keys,
            budget,
        )?;
        for SnapshotSqlKey {
            bytes: key_bytes,
            payload_bytes,
        } in keys.drain(..)
        {
            let _payload_memory = budget
                .reserve_memory(uint(payload_bytes)?, MemoryLifetime::Temporary)?
                .ok_or(IndexError::ResourceLimited)?;
            let mut rows = operation_row
                .query(params![&key_bytes, &scope, payload_bytes])
                .map_err(|error| sql(&error))?;
            budget.charge(WorkUsage {
                reads: 1,
                ..WorkUsage::default()
            })?;
            let row = rows
                .next()
                .map_err(|error| sql(&error))?
                .ok_or(IndexError::SnapshotUnavailable)?;
            let epoch: i64 = row.get(0).map_err(|error| sql(&error))?;
            let payload = bounded_blob(row, 1, MAX_NATIVE_PROTECTED_SNAPSHOT_BYTES_V1)?;
            let digest = bounded_blob(row, 2, 32)?;
            charge_snapshot_row_bytes(
                &[
                    key_bytes.len(),
                    payload.len(),
                    digest.len(),
                    size_of::<i64>(),
                ],
                budget,
            )?;
            let key: OperationKey = decode(&key_bytes)?;
            if key.workspace != workspace || operation_key(key)? != key_bytes {
                return Err(IndexError::DigestConflict);
            }
            let _row_memory = operation_scratch_v1(payload, budget)?;
            let original =
                decode_stored_operation(connection, key, &scope, epoch, payload, digest, None)?;
            if !canonical_row_v1(payload, &original)? {
                return Err(IndexError::DigestConflict);
            }
            if !matches!(
                original.status,
                OperationStatus::Published(_) | OperationStatus::Refused(_)
            ) {
                return Err(IndexError::Conflict);
            }
            visit(SnapshotRow::Operation(payload), budget)?;
        }
        collect_sorted_keys(
            connection,
            CLAIM_KEYS_SQL,
            params![&scope],
            true,
            key_backing.bytes,
            &mut keys,
            budget,
        )?;
        for SnapshotSqlKey {
            bytes: identity,
            payload_bytes,
        } in keys.drain(..)
        {
            let _payload_memory = budget
                .reserve_memory(uint(payload_bytes)?, MemoryLifetime::Temporary)?
                .ok_or(IndexError::ResourceLimited)?;
            let mut rows = claim_row
                .query(params![&identity, payload_bytes])
                .map_err(|error| sql(&error))?;
            budget.charge(WorkUsage {
                reads: 1,
                ..WorkUsage::default()
            })?;
            let row = rows
                .next()
                .map_err(|error| sql(&error))?
                .ok_or(IndexError::SnapshotUnavailable)?;
            let owner = bounded_blob(row, 0, 4096)?;
            let payload = bounded_blob(row, 1, 4096)?;
            let digest = bounded_blob(row, 2, 32)?;
            charge_snapshot_row_bytes(
                &[identity.len(), owner.len(), payload.len(), digest.len()],
                budget,
            )?;
            check_digest(b"qidx.native.eventclaim.v1", payload, digest)?;
            let claim: super::super::EventClaim = decode(payload)?;
            if super::super::event_identity(claim.operation, claim.event)? != identity
                || operation_key(claim.operation)?.as_slice() != owner
                || claim.operation.workspace != workspace
                || !canonical_row_v1(payload, &claim)?
            {
                return Err(IndexError::DigestConflict);
            }
            visit(SnapshotRow::Claim(payload), budget)?;
        }

        let mut statement = connection.prepare(
                    "SELECT CASE WHEN typeof(producer)='blob' AND length(producer)=16 THEN producer END,
                            CASE WHEN typeof(stream)='blob' AND length(stream)=16 THEN stream END,
                            stream_epoch,sequence,
                            CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
                       FROM native_frontier_v1 WHERE workspace=?1 ORDER BY producer,stream"
                ).map_err(|error| sql(&error))?;
        let mut rows = statement
            .query(params![&scope])
            .map_err(|error| sql(&error))?;
        loop {
            budget.charge(WorkUsage {
                reads: 1,
                ..WorkUsage::default()
            })?;
            let Some(row) = rows.next().map_err(|error| sql(&error))? else {
                break;
            };
            budget.charge(WorkUsage {
                bytes: 256,
                ..WorkUsage::default()
            })?;
            let producer: [u8; 16] = bounded_blob(row, 0, 16)?
                .try_into()
                .map_err(|_| IndexError::DigestConflict)?;
            let stream: [u8; 16] = bounded_blob(row, 1, 16)?
                .try_into()
                .map_err(|_| IndexError::DigestConflict)?;
            let epoch: i64 = row.get(2).map_err(|error| sql(&error))?;
            let sequence: i64 = row.get(3).map_err(|error| sql(&error))?;
            let actual = bounded_blob(row, 4, 32)?;
            let expected = super::super::fields_digest(
                b"qidx.native.frontier.v1",
                &(&scope, producer.to_vec(), stream.to_vec(), epoch, sequence),
            )?;
            if actual != expected.as_slice() {
                return Err(IndexError::DigestConflict);
            }
            visit(
                SnapshotRow::Frontier(NativeProtectedFrontierV1 {
                    workspace,
                    producer: quanta_index_core::index::ProducerId(producer),
                    stream: quanta_index_core::index::StreamId(stream),
                    stream_epoch: uint(epoch)?,
                    sequence: uint(sequence)?,
                }),
                budget,
            )?;
        }
        drop(rows);
        drop(statement);

        let mut statement = connection.prepare(
                    "SELECT workspace_epoch,
                            CASE WHEN typeof(producer)='blob' AND length(producer)=16 THEN producer END,
                            source_epoch,
                            CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
                       FROM native_source_authority_v1 WHERE workspace=?1 ORDER BY workspace_epoch,producer"
                ).map_err(|error| sql(&error))?;
        let mut rows = statement
            .query(params![&scope])
            .map_err(|error| sql(&error))?;
        loop {
            budget.charge(WorkUsage {
                reads: 1,
                ..WorkUsage::default()
            })?;
            let Some(row) = rows.next().map_err(|error| sql(&error))? else {
                break;
            };
            budget.charge(WorkUsage {
                bytes: 256,
                ..WorkUsage::default()
            })?;
            let epoch: i64 = row.get(0).map_err(|error| sql(&error))?;
            let producer: [u8; 16] = bounded_blob(row, 1, 16)?
                .try_into()
                .map_err(|_| IndexError::DigestConflict)?;
            let source_epoch: i64 = row.get(2).map_err(|error| sql(&error))?;
            let actual = bounded_blob(row, 3, 32)?;
            let expected = super::super::fields_digest(
                b"qidx.native.sourceauthority.v1",
                &(&scope, epoch, producer.to_vec(), source_epoch),
            )?;
            if actual != expected.as_slice() {
                return Err(IndexError::DigestConflict);
            }
            visit(
                SnapshotRow::Authority(NativeProtectedSourceAuthorityV1 {
                    workspace,
                    workspace_epoch: uint(epoch)?,
                    producer: quanta_index_core::index::ProducerId(producer),
                    source_epoch: uint(source_epoch)?,
                }),
                budget,
            )?;
        }
        drop(rows);
        drop(statement);
    }
    for head in &routes.repomap_heads {
        if head.source_operation.is_none() {
            let genesis = boot_record::load_publication(
                connection,
                head.source_publication.identity,
                budget,
            )?;
            if genesis != head.source_publication || genesis.identity.sequence != 0 {
                return Err(IndexError::DigestConflict);
            }
            visit(SnapshotRow::Genesis(&genesis), budget)?;
        }
    }
    Ok(())
}

struct SnapshotRowCounts {
    counts: [usize; 4],
    genesis_count: usize,
    raw_bytes: u64,
    keys: SnapshotKeyBacking,
}

#[derive(Clone, Copy, Default)]
struct SnapshotKeyBacking {
    count: usize,
    bytes: u64,
}

fn measure_snapshot_rows(
    connection: &Connection,
    routes: &NativeProtectedSourceRoutesV1,
    workspaces: &[WorkspaceKey],
    budget: &mut WorkBudget,
) -> Result<SnapshotRowCounts, IndexError> {
    let genesis_count = routes
        .repomap_heads
        .iter()
        .filter(|head| head.source_operation.is_none())
        .count();
    let mut remaining_rows = MAX_NATIVE_PROTECTED_SNAPSHOT_ROWS_V1
        .checked_sub(genesis_count)
        .ok_or(IndexError::ResourceLimited)?;
    let mut counts = [0usize; 4];
    let mut raw_bytes = 0_u64;
    let mut keys = SnapshotKeyBacking::default();
    let maximum_bytes = u64::try_from(MAX_NATIVE_PROTECTED_SNAPSHOT_BYTES_V1)
        .map_err(|_| IndexError::ResourceLimited)?;
    let queries = [
        (
            "SELECT 1,
                    CASE WHEN typeof(payload)='blob' THEN octet_length(payload) END,
                    CASE WHEN typeof(operation)='blob' AND length(operation) BETWEEN 1 AND 4096
                         THEN length(operation) END
               FROM native_operation_v1 INDEXED BY native_operation_workspace_idx_v1
              WHERE workspace=?1 LIMIT ?2",
            true,
        ),
        (
            "SELECT CASE WHEN c.identity IS NULL THEN 0 ELSE 1 END,
                    CASE WHEN c.identity IS NOT NULL AND typeof(c.payload)='blob'
                         THEN octet_length(c.payload) END,
                    CASE WHEN c.identity IS NOT NULL AND typeof(c.identity)='blob'
                               AND length(c.identity) BETWEEN 1 AND 4096
                         THEN length(c.identity) END
               FROM native_operation_v1 AS o INDEXED BY native_operation_workspace_idx_v1
               LEFT JOIN native_event_claim_v1 AS c INDEXED BY native_event_claim_operation_idx_v1
                 ON c.operation=o.operation
              WHERE o.workspace=?1 LIMIT ?2",
            true,
        ),
        (
            "SELECT 1,0,0 FROM native_frontier_v1 WHERE workspace=?1 LIMIT ?2",
            false,
        ),
        (
            "SELECT 1,0,0 FROM native_source_authority_v1 WHERE workspace=?1 LIMIT ?2",
            false,
        ),
    ];
    for workspace in workspaces {
        let workspace = workspace_key(*workspace)?;
        let mut operation_rows = 0_usize;
        for (kind, (total, (query, sorts_keys))) in counts.iter_mut().zip(queries).enumerate() {
            // A left join emits one row for every owner even when it has no
            // claim. The owner count was measured by the preceding query.
            let limit = remaining_rows
                .checked_add(1)
                .and_then(|limit| {
                    if kind == 1 {
                        limit.checked_add(operation_rows)
                    } else {
                        Some(limit)
                    }
                })
                .and_then(|limit| i64::try_from(limit).ok())
                .ok_or(IndexError::ResourceLimited)?;
            let mut statement = connection.prepare(query).map_err(|error| sql(&error))?;
            let mut rows = statement
                .query(params![&workspace, limit])
                .map_err(|error| sql(&error))?;
            let mut count = 0_usize;
            let mut key_bytes = 0_u64;
            loop {
                budget.charge(WorkUsage {
                    reads: 1,
                    ..WorkUsage::default()
                })?;
                let Some(row) = rows.next().map_err(|error| sql(&error))? else {
                    break;
                };
                let present: i64 = row.get(0).map_err(|error| sql(&error))?;
                if kind == 1 && present == 0 {
                    continue;
                }
                if present != 1 {
                    return Err(IndexError::DigestConflict);
                }
                count = count.checked_add(1).ok_or(IndexError::ResourceLimited)?;
                if count > remaining_rows {
                    return Err(IndexError::ResourceLimited);
                }
                let payload_bytes: Option<i64> = row.get(1).map_err(|error| sql(&error))?;
                let payload_bytes = payload_bytes.ok_or(IndexError::DigestConflict)?;
                raw_bytes = raw_bytes
                    .checked_add(uint(payload_bytes)?)
                    .filter(|bytes| *bytes <= maximum_bytes)
                    .ok_or(IndexError::ResourceLimited)?;
                if sorts_keys {
                    let key_length: Option<i64> = row.get(2).map_err(|error| sql(&error))?;
                    key_bytes = key_bytes
                        .checked_add(uint(key_length.ok_or(IndexError::DigestConflict)?)?)
                        .ok_or(IndexError::ResourceLimited)?;
                }
            }
            if kind == 0 {
                operation_rows = count;
            }
            remaining_rows = remaining_rows
                .checked_sub(count)
                .ok_or(IndexError::ResourceLimited)?;
            *total = total
                .checked_add(count)
                .ok_or(IndexError::ResourceLimited)?;
            if sorts_keys {
                keys.count = keys.count.max(count);
                keys.bytes = keys.bytes.max(key_bytes);
            }
        }
    }
    if matches!(counts, [0, ..]) {
        return Err(IndexError::SnapshotUnavailable);
    }
    Ok(SnapshotRowCounts {
        counts,
        genesis_count,
        raw_bytes,
        keys,
    })
}

#[cfg(test)]
mod census_tests {
    use super::*;
    use quanta_index_contract::index::{CollectionId, SlotId, TenantId, WorktreeId};
    use quanta_index_core::index::WorkLimits;
    use quanta_index_core::index::{ProducerId, StreamId};
    use std::time::Duration;

    fn budget(reads: u64) -> WorkBudget {
        budget_with_bytes(reads, 1_048_576)
    }

    fn budget_with_bytes(reads: u64, bytes: u64) -> WorkBudget {
        WorkBudget::with_request(
            WorkLimits {
                reads,
                writes: 1,
                bytes,
                mutations: 1,
            },
            quanta_index_core::RequestBudgetV1::for_duration(Duration::from_secs(30)),
        )
    }

    #[test]
    fn census_charges_claimless_owner_probes_and_each_row() -> Result<(), IndexError> {
        let connection = Connection::open_in_memory().map_err(|error| sql(&error))?;
        connection
            .execute_batch(
                "CREATE TABLE native_operation_v1(workspace BLOB,operation BLOB,payload BLOB);
                 CREATE INDEX native_operation_workspace_idx_v1 ON native_operation_v1(workspace,operation);
                 CREATE TABLE native_event_claim_v1(identity BLOB,operation BLOB,payload BLOB);
                 CREATE INDEX native_event_claim_operation_idx_v1 ON native_event_claim_v1(operation);
                 CREATE TABLE native_frontier_v1(workspace BLOB);
                 CREATE TABLE native_source_authority_v1(workspace BLOB);",
            )
            .map_err(|error| sql(&error))?;
        let workspace = WorkspaceKey {
            tenant: TenantId([1; 16]),
            collection: CollectionId([2; 16]),
            worktree: WorktreeId([3; 16]),
            slot: SlotId([4; 16]),
        };
        let key = workspace_key(workspace)?;
        for operation in [1_u8, 2] {
            assert_eq!(
                connection.execute(
                    "INSERT INTO native_operation_v1(workspace,operation,payload) VALUES (?1,?2,x'0102')",
                    params![&key, [operation].as_slice()],
                ).map_err(|error| sql(&error))?,
                1
            );
        }
        for identity in [3_u8, 1, 2] {
            assert_eq!(
                connection.execute(
                    "INSERT INTO native_event_claim_v1(identity,operation,payload) VALUES (?1,x'01',x'03')",
                    params![[identity].as_slice()],
                ).map_err(|error| sql(&error))?,
                1
            );
        }
        let routes = NativeProtectedSourceRoutesV1 {
            wire_version: 0,
            native_origin: None,
            heads: Vec::new(),
            repomap_heads: Vec::new(),
        };
        assert!(matches!(
            measure_snapshot_rows(&connection, &routes, &[workspace], &mut budget(9)),
            Err(IndexError::ResourceLimited)
        ));
        let census = measure_snapshot_rows(&connection, &routes, &[workspace], &mut budget(10))?;
        assert_eq!(census.counts, [2, 3, 0, 0]);
        assert_eq!(census.raw_bytes, 7);
        assert_eq!(census.keys.count, 3);
        assert_eq!(census.keys.bytes, 3);

        let mut keys = Vec::with_capacity(3);
        assert!(matches!(
            collect_sorted_keys(
                &connection,
                CLAIM_KEYS_SQL,
                params![&key],
                true,
                3,
                &mut keys,
                &mut budget(4),
            ),
            Err(IndexError::ResourceLimited)
        ));
        let mut keys = Vec::with_capacity(3);
        assert!(matches!(
            collect_sorted_keys(
                &connection,
                CLAIM_KEYS_SQL,
                params![&key],
                true,
                3,
                &mut keys,
                &mut budget_with_bytes(5, 27),
            ),
            Err(IndexError::ResourceLimited)
        ));
        let mut keys = Vec::with_capacity(3);
        collect_sorted_keys(
            &connection,
            CLAIM_KEYS_SQL,
            params![&key],
            true,
            3,
            &mut keys,
            &mut budget(5),
        )?;
        assert_eq!(
            keys.iter()
                .map(|entry| entry.bytes.as_slice())
                .collect::<Vec<_>>(),
            [&[1][..], &[2][..], &[3][..]]
        );
        Ok(())
    }

    #[test]
    fn witness_digest_charges_raw_and_structured_rows_before_hash() -> Result<(), IndexError> {
        const DOMAIN: &[u8] = b"qidx.native.protected-snapshot.census.v1\0";
        let seed =
            u64::try_from((DOMAIN.len() + 1) * 5).map_err(|_| IndexError::ResourceLimited)?;
        let payload = b"abc";
        let mut short = budget_with_bytes(0, seed + 2);
        let mut digests = SnapshotRowDigests::new(&mut short)?;
        assert_eq!(
            digests.record(SnapshotRow::Operation(payload), &mut short),
            Err(IndexError::ResourceLimited)
        );

        let mut funded = budget_with_bytes(0, seed + 3 + 32);
        let mut digests = SnapshotRowDigests::new(&mut funded)?;
        digests.record(SnapshotRow::Operation(payload), &mut funded)?;
        let mut expected = Sha256::new();
        expected.update(DOMAIN);
        expected.update([0]);
        expected.update(Sha256::digest(payload));
        assert_eq!(digests.finish()[0], <[u8; 32]>::from(expected.finalize()));
        assert_eq!(funded.usage().bytes, seed + 3 + 32);

        let workspace = WorkspaceKey {
            tenant: TenantId([1; 16]),
            collection: CollectionId([2; 16]),
            worktree: WorktreeId([3; 16]),
            slot: SlotId([4; 16]),
        };
        let frontier = NativeProtectedFrontierV1 {
            workspace,
            producer: ProducerId([5; 16]),
            stream: StreamId([6; 16]),
            stream_epoch: 7,
            sequence: 8,
        };
        let encoded = serde_json::to_vec(&frontier)
            .map_err(|error| IndexError::Storage(error.to_string()))?;
        let length = u64::try_from(encoded.len()).map_err(|_| IndexError::ResourceLimited)?;
        let mut short = budget_with_bytes(0, seed + length - 1);
        let mut digests = SnapshotRowDigests::new(&mut short)?;
        assert_eq!(
            digests.record(SnapshotRow::Frontier(frontier.clone()), &mut short),
            Err(IndexError::ResourceLimited)
        );
        let mut funded = budget_with_bytes(0, seed + length + 32);
        let mut digests = SnapshotRowDigests::new(&mut funded)?;
        digests.record(SnapshotRow::Frontier(frontier), &mut funded)?;
        let mut expected = Sha256::new();
        expected.update(DOMAIN);
        expected.update([2]);
        expected.update(Sha256::digest(&encoded));
        assert_eq!(digests.finish()[2], <[u8; 32]>::from(expected.finalize()));
        assert_eq!(funded.usage().bytes, seed + length + 32);
        Ok(())
    }
}
