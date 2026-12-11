//! Atomic Catalog import of authenticated protected Native heads.
//!
//! The held previous root supplies exact operation and ledger rows. A route
//! object alone describes expected heads but cannot recreate source events.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use quanta_index_contract::index::{
    MAX_NATIVE_PROTECTED_SNAPSHOT_BYTES_V1, NativeProtectedNativeSnapshotV1,
    NativeProtectedSourceRoutesV1,
};
use quanta_index_core::index::{
    CatalogView, ImmutableOperation, IndexError, IngressRef, MemoryLease, MemoryLifetime,
    OperationKey, OperationStatus, ProducerId, StreamId, ViewRef, WorkBudget, WorkUsage,
    WorkspaceKey,
};
use rusqlite::{Connection, OptionalExtension as _, params};

use super::{
    ClaimIdentity, EventClaim, EventClaimState, OperationRow, SqliteCatalog, begin, check_digest,
    claim_identity, confirmed_ingress_object, decode, digest, encode, ensure_roots, event_identity,
    exactly_one, fields_digest, int,
    json_size::charged_json_len,
    operation_key, publication_result, source_seal, sql,
    workspace_integrity::{require_attached_event_claims_v1, require_registered_workspace_rows_v1},
    workspace_key, write_event_claim, write_operation_payload, write_view,
};

struct ExpectedProtectedRowsV1<'a> {
    operations: BTreeMap<OperationKey, (ImmutableOperation, &'a CatalogView)>,
    views: BTreeMap<ViewRef, &'a CatalogView>,
    current: BTreeMap<WorkspaceKey, CurrentProtectedV1<'a>>,
    genesis: BTreeMap<ViewRef, &'a CatalogView>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct CurrentProtectedV1<'a> {
    view: &'a CatalogView,
    effective: OperationKey,
    source: Option<OperationKey>,
}

impl<'a> ExpectedProtectedRowsV1<'a> {
    fn from_routes(
        primary: OperationKey,
        routes: &'a NativeProtectedSourceRoutesV1,
    ) -> Result<Self, IndexError> {
        routes.validate().map_err(|_| IndexError::DigestConflict)?;
        let mut expected = Self {
            operations: BTreeMap::new(),
            views: BTreeMap::new(),
            current: BTreeMap::new(),
            genesis: BTreeMap::new(),
        };
        for head in &routes.heads {
            expected.add_operation(head.source_operation, &head.source_publication)?;
            expected.add_operation(head.operation, &head.publication)?;
            expected.add_current(
                primary,
                &head.publication,
                head.operation.key,
                Some(head.source_operation.key),
            )?;
        }
        for head in &routes.repomap_heads {
            match head.source_operation {
                Some(operation) => {
                    expected.add_operation(operation, &head.source_publication)?;
                }
                None => {
                    expected.add_view(primary, &head.source_publication)?;
                    let _prior = expected
                        .genesis
                        .insert(head.source_publication.identity, &head.source_publication);
                }
            }
            expected.add_operation(head.operation, &head.publication)?;
            expected.add_current(
                primary,
                &head.publication,
                head.operation.key,
                head.source_operation.map(|operation| operation.key),
            )?;
        }
        if expected.current.is_empty() {
            return Err(IndexError::DigestConflict);
        }
        Ok(expected)
    }

    fn add_operation(
        &mut self,
        operation: ImmutableOperation,
        view: &'a CatalogView,
    ) -> Result<(), IndexError> {
        if operation.key.workspace != view.identity.workspace
            || operation.key.epoch != view.identity.epoch
        {
            return Err(IndexError::DigestConflict);
        }
        if self
            .operations
            .insert(operation.key, (operation, view))
            .is_some_and(|prior| prior != (operation, view))
        {
            return Err(IndexError::DigestConflict);
        }
        Ok(())
    }

    fn add_view(&mut self, primary: OperationKey, view: &'a CatalogView) -> Result<(), IndexError> {
        if view.identity.workspace == primary.workspace
            || view.identity.digest
                != view
                    .identity_digest()
                    .map_err(|_| IndexError::DigestConflict)?
        {
            return Err(IndexError::DigestConflict);
        }
        if self
            .views
            .insert(view.identity, view)
            .is_some_and(|prior| prior != view)
        {
            return Err(IndexError::DigestConflict);
        }
        Ok(())
    }

    fn add_current(
        &mut self,
        primary: OperationKey,
        view: &'a CatalogView,
        effective: OperationKey,
        source: Option<OperationKey>,
    ) -> Result<(), IndexError> {
        self.add_view(primary, view)?;
        let current = CurrentProtectedV1 {
            view,
            effective,
            source,
        };
        if self
            .current
            .insert(view.identity.workspace, current)
            .is_some_and(|prior| prior != current)
        {
            return Err(IndexError::DigestConflict);
        }
        Ok(())
    }
}

struct OperationInput<'a> {
    key: OperationKey,
    payload: &'a [u8],
    expected_matches: bool,
}

pub(super) fn canonical_row_v1(
    payload: &[u8],
    row: &impl serde::Serialize,
) -> Result<bool, IndexError> {
    struct Compare<'a> {
        remaining: &'a [u8],
        matches: bool,
    }
    impl io::Write for Compare<'_> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.matches {
                if let Some(remaining) = self.remaining.strip_prefix(bytes) {
                    self.remaining = remaining;
                } else {
                    self.matches = false;
                }
            }
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut comparison = Compare {
        remaining: payload,
        matches: true,
    };
    serde_json::to_writer(&mut comparison, row)
        .map_err(|cause| IndexError::Storage(format!("encode native catalog row: {cause}")))?;
    Ok(comparison.matches && comparison.remaining.is_empty())
}

pub(super) fn operation_scratch_v1(
    payload: &[u8],
    budget: &mut WorkBudget,
) -> Result<MemoryLease, IndexError> {
    let bytes = u64::try_from(payload.len()).map_err(|_| IndexError::ResourceLimited)?;
    budget.charge(WorkUsage {
        bytes: bytes.checked_mul(3).ok_or(IndexError::ResourceLimited)?,
        ..WorkUsage::default()
    })?;
    // The snapshot already pays for the input. The publication metadata
    // reader admits four lengths including its owned input; here the
    // remaining three cover one decoded row and encode/growth scratch.
    let backing = bytes
        .checked_mul(3)
        .and_then(|bytes| bytes.checked_add(8192))
        .ok_or(IndexError::ResourceLimited)?;
    budget
        .reserve_memory(backing, MemoryLifetime::Temporary)?
        .ok_or(IndexError::ResourceLimited)
}

fn validate_operation_rows_v1<'a>(
    snapshot: &'a NativeProtectedNativeSnapshotV1,
    expected: &ExpectedProtectedRowsV1<'_>,
    budget: &mut WorkBudget,
) -> Result<Vec<OperationInput<'a>>, IndexError> {
    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    rows.try_reserve_exact(snapshot.operation_rows.len())
        .map_err(|_| IndexError::ResourceLimited)?;
    if rows.capacity() > snapshot.operation_rows.len() {
        return Err(IndexError::ResourceLimited);
    }
    for bytes in &snapshot.operation_rows {
        let _row_memory = operation_scratch_v1(bytes, budget)?;
        let row: OperationRow = decode(bytes)?;
        if !canonical_row_v1(bytes, &row)?
            || !expected.current.contains_key(&row.immutable.key.workspace)
            || row.fence == 0
            || !matches!(
                &row.status,
                OperationStatus::Published(_) | OperationStatus::Refused(_)
            )
        {
            return Err(IndexError::DigestConflict);
        }
        publication_result::validate_operation_result(&row)?;
        if !seen.insert(row.immutable.key) {
            return Err(IndexError::DigestConflict);
        }
        let expected_matches =
            expected
                .operations
                .get(&row.immutable.key)
                .is_some_and(|(operation, view)| {
                    row.immutable == *operation
                        && row.status == OperationStatus::Published(view.identity)
                        && row.published_view.as_ref() == Some(*view)
                });
        rows.push(OperationInput {
            key: row.immutable.key,
            payload: bytes,
            expected_matches,
        });
    }
    rows.sort_unstable_by_key(|row| row.key);
    for key in expected.operations.keys() {
        let index = rows
            .binary_search_by_key(key, |row| row.key)
            .map_err(|_| IndexError::DigestConflict)?;
        if !rows.get(index).is_some_and(|row| row.expected_matches) {
            return Err(IndexError::DigestConflict);
        }
    }
    Ok(rows)
}

pub(super) fn validate_claims_v1(
    snapshot: &NativeProtectedNativeSnapshotV1,
    budget: &mut WorkBudget,
) -> Result<(MemoryLease, Vec<EventClaim>), IndexError> {
    type ClaimIndex = (ClaimIdentity, usize, bool);
    let count = snapshot.event_claims.len();
    let reserve_entries = |entry_size: usize| {
        let bytes = count
            .checked_mul(entry_size)
            .and_then(|bytes| bytes.checked_add(4096))
            .and_then(|bytes| u64::try_from(bytes).ok())
            .ok_or(IndexError::ResourceLimited)?;
        budget
            .reserve_memory(bytes, MemoryLifetime::Temporary)?
            .ok_or(IndexError::ResourceLimited)
    };
    let claim_memory = reserve_entries(core::mem::size_of::<EventClaim>())?;
    let _index_memory = reserve_entries(core::mem::size_of::<ClaimIndex>())?;
    let mut claims = Vec::new();
    let mut index: Vec<ClaimIndex> = Vec::new();
    claims
        .try_reserve_exact(count)
        .map_err(|_| IndexError::ResourceLimited)?;
    index
        .try_reserve_exact(count)
        .map_err(|_| IndexError::ResourceLimited)?;
    if claims.capacity() > count || index.capacity() > count {
        return Err(IndexError::ResourceLimited);
    }
    for bytes in &snapshot.event_claims {
        budget.checkpoint()?;
        let claim: EventClaim = decode(bytes)?;
        if !canonical_row_v1(bytes, &claim)? {
            return Err(IndexError::DigestConflict);
        }
        index.push((
            claim_identity(claim.operation, claim.event),
            claims.len(),
            false,
        ));
        claims.push(claim);
    }
    index.sort_unstable_by_key(|entry| entry.0);
    if index.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return Err(IndexError::DigestConflict);
    }
    for payload in &snapshot.operation_rows {
        let _row_memory = operation_scratch_v1(payload, budget)?;
        let row: OperationRow = decode(payload)?;
        let key = row.immutable.key;
        let published = matches!(row.status, OperationStatus::Published(_));
        for (ordinal, event) in row.events.iter().copied().enumerate() {
            if ordinal % 256 == 0 {
                budget.checkpoint()?;
            }
            let found = index
                .binary_search_by_key(&claim_identity(key, event), |entry| entry.0)
                .ok()
                .and_then(|found| index.get_mut(found));
            let matched = if let Some((_, position, matched)) = found {
                let claim = claims.get(*position).ok_or(IndexError::DigestConflict)?;
                if claim.operation == key && claim.event == event {
                    let valid_state = if published {
                        claim.state == EventClaimState::Committed
                    } else {
                        claim.state == EventClaimState::Refused
                    };
                    if !valid_state {
                        return Err(IndexError::DigestConflict);
                    }
                    *matched = true;
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if published && !matched {
                return Err(IndexError::DigestConflict);
            }
        }
    }
    if index.iter().any(|entry| !entry.2) {
        return Err(IndexError::DigestConflict);
    }
    Ok((claim_memory, claims))
}

enum WorkspaceRowsV1 {
    View,
    Operation,
    EventClaim { operations: u64 },
    Frontier,
    SourceAuthority,
}

fn workspace_count_matches_v1(
    tx: &Connection,
    family: WorkspaceRowsV1,
    workspace: WorkspaceKey,
    expected: u64,
    budget: &mut WorkBudget,
) -> Result<bool, IndexError> {
    let (query, owner_probes) = match family {
        WorkspaceRowsV1::View => (
            "SELECT 1 FROM native_view_v1 WHERE workspace=?1 LIMIT ?2",
            0,
        ),
        WorkspaceRowsV1::Operation => (
            "SELECT 1 FROM native_operation_v1 INDEXED BY native_operation_workspace_idx_v1 WHERE workspace=?1 LIMIT ?2",
            0,
        ),
        WorkspaceRowsV1::Frontier => (
            "SELECT 1 FROM native_frontier_v1 WHERE workspace=?1 LIMIT ?2",
            0,
        ),
        WorkspaceRowsV1::SourceAuthority => (
            "SELECT 1 FROM native_source_authority_v1 WHERE workspace=?1 LIMIT ?2",
            0,
        ),
        // Every claimless operation contributes one LEFT JOIN row. The
        // operation family was checked before claims.
        WorkspaceRowsV1::EventClaim { operations } => (
            "SELECT CASE WHEN c.identity IS NULL THEN 0 ELSE 1 END
               FROM native_operation_v1 AS o INDEXED BY native_operation_workspace_idx_v1
               LEFT JOIN native_event_claim_v1 AS c INDEXED BY native_event_claim_operation_idx_v1
                 ON c.operation=o.operation
              WHERE o.workspace=?1 LIMIT ?2",
            operations,
        ),
    };
    let limit = expected
        .checked_add(owner_probes)
        .and_then(|count| count.checked_add(1))
        .and_then(|count| i64::try_from(count).ok())
        .ok_or(IndexError::ResourceLimited)?;
    let key = workspace_key(workspace)?;
    let mut statement = tx.prepare(query).map_err(|error| sql(&error))?;
    let mut rows = statement
        .query(params![&key, limit])
        .map_err(|error| sql(&error))?;
    let mut count = 0_u64;
    loop {
        budget.charge(WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        })?;
        let Some(row) = rows.next().map_err(|error| sql(&error))? else {
            budget.checkpoint()?;
            return Ok(count == expected);
        };
        if row.get(0).map_err(|error| sql(&error))? {
            count = count.checked_add(1).ok_or(IndexError::ResourceLimited)?;
            if count > expected {
                return Ok(false);
            }
        }
    }
}

#[cfg(test)]
mod workspace_count_tests {
    use super::*;
    use quanta_index_contract::index::{CollectionId, SlotId, TenantId, WorktreeId};
    use quanta_index_core::{RequestBudgetV1, index::WorkLimits};
    use std::time::Duration;

    fn budget(reads: u64) -> WorkBudget {
        WorkBudget::with_request(
            WorkLimits {
                reads,
                writes: 0,
                bytes: 0,
                mutations: 0,
            },
            RequestBudgetV1::for_duration(Duration::from_secs(30)),
        )
    }

    #[test]
    fn workspace_count_charges_claimless_owner_and_eof() -> Result<(), IndexError> {
        let connection = Connection::open_in_memory().map_err(|error| sql(&error))?;
        connection
            .execute_batch(
                "CREATE TABLE native_view_v1(workspace BLOB);
                 CREATE TABLE native_operation_v1(operation BLOB PRIMARY KEY,workspace BLOB) WITHOUT ROWID;
                 CREATE INDEX native_operation_workspace_idx_v1 ON native_operation_v1(workspace);
                 CREATE TABLE native_event_claim_v1(identity BLOB PRIMARY KEY,operation BLOB NOT NULL) WITHOUT ROWID;
                 CREATE INDEX native_event_claim_operation_idx_v1 ON native_event_claim_v1(operation);",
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
                connection
                    .execute(
                        "INSERT INTO native_operation_v1(operation,workspace) VALUES (?1,?2)",
                        params![[operation].as_slice(), &key],
                    )
                    .map_err(|error| sql(&error))?,
                1
            );
        }
        for identity in [1_u8, 2, 3] {
            assert_eq!(
                connection
                    .execute(
                        "INSERT INTO native_event_claim_v1(identity,operation) VALUES (?1,x'01')",
                        params![[identity].as_slice()],
                    )
                    .map_err(|error| sql(&error))?,
                1
            );
        }
        assert_eq!(
            workspace_count_matches_v1(
                &connection,
                WorkspaceRowsV1::EventClaim { operations: 2 },
                workspace,
                3,
                &mut budget(4),
            ),
            Err(IndexError::ResourceLimited)
        );
        assert!(workspace_count_matches_v1(
            &connection,
            WorkspaceRowsV1::EventClaim { operations: 2 },
            workspace,
            3,
            &mut budget(5),
        )?);
        for (expected, limit) in [(1, 2), (3, 3)] {
            assert!(!workspace_count_matches_v1(
                &connection,
                WorkspaceRowsV1::Operation,
                workspace,
                expected,
                &mut budget(limit),
            )?);
        }
        assert!(workspace_count_matches_v1(
            &connection,
            WorkspaceRowsV1::View,
            workspace,
            0,
            &mut budget(1),
        )?);
        Ok(())
    }
}

#[derive(Default)]
struct WorkspaceRowCounts {
    views: u64,
    operations: u64,
    claims: u64,
    frontiers: u64,
    authorities: u64,
}

fn expected_workspace_counts(
    expected: &ExpectedProtectedRowsV1<'_>,
    operations: &[OperationInput<'_>],
    claims: &[EventClaim],
    snapshot: &NativeProtectedNativeSnapshotV1,
) -> BTreeMap<WorkspaceKey, WorkspaceRowCounts> {
    let mut counts = BTreeMap::<WorkspaceKey, WorkspaceRowCounts>::new();
    for view in expected.views.values() {
        counts.entry(view.identity.workspace).or_default().views += 1;
    }
    for operation in operations {
        counts
            .entry(operation.key.workspace)
            .or_default()
            .operations += 1;
    }
    for claim in claims {
        counts.entry(claim.operation.workspace).or_default().claims += 1;
    }
    for row in &snapshot.frontiers {
        counts.entry(row.workspace).or_default().frontiers += 1;
    }
    for row in &snapshot.source_authorities {
        counts.entry(row.workspace).or_default().authorities += 1;
    }
    counts
}

fn load_existing<T>(
    tx: &Connection,
    query: &str,
    args: impl rusqlite::Params,
    visit: impl FnOnce(&rusqlite::Row<'_>) -> Result<T, IndexError>,
) -> Result<Option<T>, IndexError> {
    tx.query_row(query, args, |row| Ok(visit(row)))
        .optional()
        .map_err(|error| sql(&error))?
        .transpose()
}

fn blob<'a>(row: &'a rusqlite::Row<'_>, index: usize) -> Result<&'a [u8], IndexError> {
    row.get_ref(index)
        .map_err(|error| sql(&error))?
        .as_blob()
        .map_err(|_| IndexError::Storage("native catalog row column must be a BLOB".into()))
}

fn existing_payload_matches(
    row: &rusqlite::Row<'_>,
    expected: &[u8],
    domain: &[u8],
    budget: &mut WorkBudget,
) -> Result<bool, IndexError> {
    // All three exact-read queries bound payload and digest inside SQLite
    // before placing them last, after two fixed binding columns.
    let payload = blob(row, 2)?;
    let row_digest = blob(row, 3)?;
    let bytes = payload
        .len()
        .checked_add(row_digest.len())
        .and_then(|len| u64::try_from(len).ok())
        .ok_or(IndexError::ResourceLimited)?;
    budget.charge(WorkUsage {
        reads: 1,
        bytes,
        ..WorkUsage::default()
    })?;
    check_digest(domain, payload, row_digest)?;
    Ok(payload == expected)
}

fn compare_existing_operation(
    tx: &Connection,
    operation: &OperationInput<'_>,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    let workspace = workspace_key(operation.key.workspace)?;
    let epoch = int(operation.key.epoch)?;
    let payload_bytes =
        u64::try_from(operation.payload.len()).map_err(|_| IndexError::ResourceLimited)?;
    let _stored_payload = budget
        .reserve_memory(payload_bytes, MemoryLifetime::Temporary)?
        .ok_or(IndexError::ResourceLimited)?;
    let actual = load_existing(
        tx,
        "SELECT CASE WHEN typeof(workspace)!='blob' THEN 0
                     WHEN length(workspace) != ?3 THEN X'' ELSE workspace END,
                epoch,
                CASE WHEN typeof(payload)!='blob' THEN 0
                     WHEN length(payload) != ?2 THEN X'' ELSE payload END,
                CASE WHEN typeof(row_digest)!='blob' THEN 0
                     WHEN length(row_digest) != 32 THEN X'' ELSE row_digest END
         FROM native_operation_v1 WHERE operation=?1",
        params![
            operation_key(operation.key)?,
            i64::try_from(payload_bytes).map_err(|_| IndexError::ResourceLimited)?,
            i64::try_from(workspace.len()).map_err(|_| IndexError::ResourceLimited)?,
        ],
        |row| {
            let matches = existing_payload_matches(
                row,
                operation.payload,
                b"qidx.native.operation.v1",
                budget,
            )?;
            Ok(matches
                && blob(row, 0)? == workspace.as_slice()
                && row.get::<_, i64>(1).map_err(|error| sql(&error))? == epoch)
        },
    )?;
    if actual != Some(true) {
        return Err(IndexError::DigestConflict);
    }
    Ok(())
}

fn validate_existing_v1(
    tx: &Connection,
    expected: &ExpectedProtectedRowsV1<'_>,
    operations: &[OperationInput<'_>],
    claims: &[EventClaim],
    snapshot: &NativeProtectedNativeSnapshotV1,
    budget: &mut WorkBudget,
) -> Result<bool, IndexError> {
    let mut existing = 0;
    for workspace in expected.current.keys() {
        let present: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM native_workspace_v1 WHERE workspace=?1)",
                params![workspace_key(*workspace)?],
                |row| row.get(0),
            )
            .map_err(|error| sql(&error))?;
        if present {
            existing += 1;
        }
    }
    if existing == 0 {
        for workspace in expected.current.keys() {
            for family in [
                WorkspaceRowsV1::View,
                WorkspaceRowsV1::Operation,
                WorkspaceRowsV1::Frontier,
                WorkspaceRowsV1::SourceAuthority,
            ] {
                if !workspace_count_matches_v1(tx, family, *workspace, 0, budget)? {
                    return Err(IndexError::Conflict);
                }
            }
        }
        return Ok(false);
    }
    if existing != expected.current.len() {
        return Err(IndexError::Conflict);
    }
    let counts = expected_workspace_counts(expected, operations, claims, snapshot);
    for (workspace, terminal) in &expected.current {
        let terminal = terminal.view;
        let expected_bytes = encode(terminal)?;
        let epoch = int(terminal.identity.epoch)?;
        let sequence = int(terminal.identity.sequence)?;
        let actual = load_existing(
            tx,
            "SELECT epoch,sequence,
                    CASE WHEN typeof(payload)!='blob' THEN 0
                         WHEN length(payload) != ?2 THEN X'' ELSE payload END,
                    CASE WHEN typeof(row_digest)!='blob' THEN 0
                         WHEN length(row_digest) != 32 THEN X'' ELSE row_digest END
             FROM native_workspace_v1 WHERE workspace=?1",
            params![
                workspace_key(*workspace)?,
                i64::try_from(expected_bytes.len()).map_err(|_| IndexError::ResourceLimited)?
            ],
            |row| {
                let matches =
                    existing_payload_matches(row, &expected_bytes, b"qidx.native.view.v1", budget)?;
                Ok(matches
                    && row.get::<_, i64>(0).map_err(|error| sql(&error))? == epoch
                    && row.get::<_, i64>(1).map_err(|error| sql(&error))? == sequence)
            },
        )?;
        if actual != Some(true) {
            return Err(IndexError::Conflict);
        }
        let count = counts.get(workspace).ok_or(IndexError::DigestConflict)?;
        for (family, expected) in [
            (WorkspaceRowsV1::View, count.views),
            (WorkspaceRowsV1::Operation, count.operations),
            (
                WorkspaceRowsV1::EventClaim {
                    operations: count.operations,
                },
                count.claims,
            ),
            (WorkspaceRowsV1::Frontier, count.frontiers),
            (WorkspaceRowsV1::SourceAuthority, count.authorities),
        ] {
            if !workspace_count_matches_v1(tx, family, *workspace, expected, budget)? {
                return Err(IndexError::Conflict);
            }
        }
    }
    for (identity, view) in &expected.views {
        if &super::boot_record::load_publication(tx, *identity, budget)? != *view {
            return Err(IndexError::DigestConflict);
        }
    }
    for operation in operations {
        compare_existing_operation(tx, operation, budget)?;
    }
    for claim in claims {
        let owner = operation_key(claim.operation)?;
        let identity = event_identity(claim.operation, claim.event)?;
        let payload = encode(claim)?;
        let actual = load_existing(
            tx,
            "SELECT CASE WHEN typeof(operation)!='blob' THEN 0
                         WHEN length(operation) != ?3 THEN X'' ELSE operation END,
                    identity,
                    CASE WHEN typeof(payload)!='blob' THEN 0
                         WHEN length(payload) != ?2 THEN X'' ELSE payload END,
                    CASE WHEN typeof(row_digest)!='blob' THEN 0
                         WHEN length(row_digest) != 32 THEN X'' ELSE row_digest END
             FROM native_event_claim_v1 WHERE identity=?1",
            params![
                &identity,
                i64::try_from(payload.len()).map_err(|_| IndexError::ResourceLimited)?,
                i64::try_from(owner.len()).map_err(|_| IndexError::ResourceLimited)?,
            ],
            |row| {
                let matches =
                    existing_payload_matches(row, &payload, b"qidx.native.eventclaim.v1", budget)?;
                Ok(matches
                    && blob(row, 0)? == owner.as_slice()
                    && blob(row, 1)? == identity.as_slice())
            },
        )?;
        if actual != Some(true) {
            return Err(IndexError::DigestConflict);
        }
    }
    for row in &snapshot.frontiers {
        let workspace = workspace_key(row.workspace)?;
        let producer = row.producer.0.to_vec();
        let stream = row.stream.0.to_vec();
        let epoch = int(row.stream_epoch)?;
        let sequence = int(row.sequence)?;
        let expected_digest = fields_digest(
            b"qidx.native.frontier.v1",
            &(&workspace, &producer, &stream, epoch, sequence),
        )?;
        let actual = load_existing(
            tx,
            "SELECT stream_epoch,sequence,
                    CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32
                         THEN row_digest ELSE X'' END
             FROM native_frontier_v1 WHERE workspace=?1 AND producer=?2 AND stream=?3",
            params![&workspace, &producer, &stream],
            |record| {
                Ok(
                    record.get::<_, i64>(0).map_err(|error| sql(&error))? == epoch
                        && record.get::<_, i64>(1).map_err(|error| sql(&error))? == sequence
                        && blob(record, 2)? == expected_digest.as_slice(),
                )
            },
        )?;
        if actual != Some(true) {
            return Err(IndexError::DigestConflict);
        }
    }
    for row in &snapshot.source_authorities {
        let workspace = workspace_key(row.workspace)?;
        let producer = row.producer.0.to_vec();
        let workspace_epoch = int(row.workspace_epoch)?;
        let source_epoch = int(row.source_epoch)?;
        let expected_digest = fields_digest(
            b"qidx.native.sourceauthority.v1",
            &(&workspace, workspace_epoch, &producer, source_epoch),
        )?;
        let actual = load_existing(
            tx,
            "SELECT source_epoch,
                    CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32
                         THEN row_digest ELSE X'' END
             FROM native_source_authority_v1 WHERE workspace=?1 AND workspace_epoch=?2 AND producer=?3",
            params![&workspace, workspace_epoch, &producer],
            |record| {
                Ok(record.get::<_, i64>(0).map_err(|error| sql(&error))? == source_epoch
                    && blob(record, 1)? == expected_digest.as_slice())
            },
        )?;
        if actual != Some(true) {
            return Err(IndexError::DigestConflict);
        }
    }
    Ok(true)
}

fn index_backing_v1(
    snapshot: &NativeProtectedNativeSnapshotV1,
    routes: &NativeProtectedSourceRoutesV1,
) -> Option<u64> {
    fn slots<T>(count: usize) -> Option<usize> {
        count.checked_mul(core::mem::size_of::<T>())
    }

    fn tree<T>(count: usize) -> Option<usize> {
        // Account for vacant tree slots, internal child links, and small
        // roots. The row payloads are not stored in these nodes.
        let entry = core::mem::size_of::<T>().checked_add(3 * core::mem::size_of::<usize>())?;
        count.checked_mul(entry)?.checked_mul(3)?.checked_add(4096)
    }

    let heads = routes.heads.len().checked_add(routes.repomap_heads.len())?;
    let operations = heads.checked_mul(2)?;
    let views = heads.checked_mul(2)?;
    let roots = views.checked_mul(7)?.checked_add(operations)?;
    let bytes = [
        slots::<OperationInput<'_>>(snapshot.operation_rows.len())?,
        tree::<OperationKey>(snapshot.operation_rows.len())?,
        tree::<(OperationKey, ImmutableOperation, &CatalogView)>(operations)?,
        tree::<(ViewRef, &CatalogView)>(views)?,
        tree::<(WorkspaceKey, CurrentProtectedV1<'_>)>(heads)?,
        tree::<(WorkspaceKey, WorkspaceRowCounts)>(heads)?,
        tree::<(ViewRef, &CatalogView)>(snapshot.genesis_views.len().checked_mul(2)?)?,
        tree::<(WorkspaceKey, ProducerId, StreamId)>(snapshot.frontiers.len())?,
        tree::<(WorkspaceKey, u64, ProducerId)>(snapshot.source_authorities.len())?,
        tree::<quanta_index_core::index::ObjectRef>(roots)?,
        routes.children_backing_bytes().ok()?,
        // Fixed SQLite keys, bound view reads, and event claim encodes.
        65_536,
    ]
    .into_iter()
    .try_fold(0usize, usize::checked_add)?;
    u64::try_from(bytes).ok()
}

impl SqliteCatalog {
    /// Import exact Catalog history from a separately authenticated held Native root.
    /// This transaction does not issue a Source ACK or consume the staging ingress.
    pub fn restore_protected_native_heads_v1(
        &self,
        primary: OperationKey,
        ingress: IngressRef,
        snapshot: &NativeProtectedNativeSnapshotV1,
        source_routes: &NativeProtectedSourceRoutesV1,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        snapshot
            .validate_shape_v1()
            .map_err(|_| IndexError::DigestConflict)?;
        let payload_len = charged_json_len(
            snapshot,
            MAX_NATIVE_PROTECTED_SNAPSHOT_BYTES_V1,
            budget,
            |_| IndexError::ResourceLimited,
        )?;
        let row_count = snapshot
            .operation_rows
            .len()
            .checked_add(snapshot.genesis_views.len())
            .and_then(|count| count.checked_add(snapshot.frontiers.len()))
            .and_then(|count| count.checked_add(snapshot.source_authorities.len()))
            .and_then(|count| count.checked_add(snapshot.event_claims.len()))
            .and_then(|count| count.checked_add(snapshot.roots.len()))
            .ok_or(IndexError::ResourceLimited)?;
        let row_count = u64::try_from(row_count).map_err(|_| IndexError::ResourceLimited)?;
        budget.charge(WorkUsage {
            reads: row_count
                .checked_mul(8)
                .and_then(|value| value.checked_add(64))
                .ok_or(IndexError::ResourceLimited)?,
            writes: row_count
                .checked_mul(4)
                .and_then(|value| value.checked_add(64))
                .ok_or(IndexError::ResourceLimited)?,
            mutations: row_count
                .checked_mul(4)
                .and_then(|value| value.checked_add(64))
                .ok_or(IndexError::ResourceLimited)?,
            ..WorkUsage::default()
        })?;
        let origin = source_routes
            .native_origin
            .as_ref()
            .ok_or(IndexError::DigestConflict)?;
        if origin.source_root_nonce != snapshot.source_root_nonce
            || origin.source_routes != snapshot.source_routes
            || ingress.operation.workspace != primary.workspace
            || ingress.operation.epoch != primary.epoch
            || ingress.operation == primary
        {
            return Err(IndexError::DigestConflict);
        }
        budget.charge(WorkUsage {
            bytes: u64::try_from(payload_len).map_err(|_| IndexError::ResourceLimited)?,
            ..WorkUsage::default()
        })?;
        let plan = snapshot
            .physical_plan_with_payload_len_and_work_v1(payload_len, &mut || budget.checkpoint())
            .map_err(|cause| cause.into_error(|_| IndexError::DigestConflict))?;
        if origin.snapshot != plan.reference_v1() {
            return Err(IndexError::DigestConflict);
        }
        let indices_memory = budget
            .reserve_memory(
                index_backing_v1(snapshot, source_routes).ok_or(IndexError::ResourceLimited)?,
                MemoryLifetime::Temporary,
            )?
            .ok_or(IndexError::ResourceLimited)?;
        let expected = ExpectedProtectedRowsV1::from_routes(primary, source_routes)?;
        let operations = validate_operation_rows_v1(snapshot, &expected, budget)?;
        let (claim_memory, claims) = validate_claims_v1(snapshot, budget)?;
        let mut frontier_keys = BTreeSet::new();
        for row in &snapshot.frontiers {
            if !expected.current.contains_key(&row.workspace)
                || !frontier_keys.insert((row.workspace, row.producer, row.stream))
            {
                return Err(IndexError::DigestConflict);
            }
        }
        let mut authority_keys = BTreeSet::new();
        for row in &snapshot.source_authorities {
            if !expected.current.contains_key(&row.workspace)
                || !authority_keys.insert((row.workspace, row.workspace_epoch, row.producer))
            {
                return Err(IndexError::DigestConflict);
            }
        }
        let genesis = snapshot
            .genesis_views
            .iter()
            .map(|view| (view.identity, view))
            .collect::<BTreeMap<_, _>>();
        if genesis != expected.genesis || snapshot.genesis_views.len() != genesis.len() {
            return Err(IndexError::DigestConflict);
        }
        drop(genesis);
        drop(authority_keys);
        drop(frontier_keys);
        let mut guard = self.lock_native_budget(budget)?;
        // SQLite requires callbacks to be installed before the transaction borrows
        // the connection. Enable cancellation only during the two integrity scans.
        let scan_active = Arc::new(AtomicBool::new(false));
        let scan_callback = Arc::clone(&scan_active);
        let request = budget.request().clone();
        guard
            .progress_handler(
                1024,
                Some(move || {
                    scan_callback.load(Ordering::Relaxed)
                        && request
                            .checkpoint("restore protected Native heads")
                            .is_err()
                }),
            )
            .map_err(|error| sql(&error))?;
        let imported: Result<(), IndexError> = (|| {
            let tx = begin(&mut guard)?;
            super::boot_manifest::require_open_protected_route_ingress(&tx, ingress, budget)?;
            if super::boot_manifest::protected_route_operation_exists(
                &tx,
                ingress.operation,
                budget,
            )? {
                return Err(IndexError::Conflict);
            }
            super::boot_record::with_protected_operation(&tx, primary, budget, |row, _budget| {
                if !matches!(&row.status, OperationStatus::Published(_)) {
                    return Err(IndexError::Conflict);
                }
                Ok(())
            })?;
            {
                let mut statement = tx
                    .prepare(
                        "SELECT CASE WHEN typeof(workspace)!='blob' THEN 0
                                     WHEN length(workspace) > 4096 THEN X'' ELSE workspace END,
                                CASE WHEN typeof(workspace)='blob' THEN length(workspace) END
                         FROM native_workspace_v1 ORDER BY workspace",
                    )
                    .map_err(|error| sql(&error))?;
                let mut workspaces = statement.query([]).map_err(|error| sql(&error))?;
                loop {
                    budget.charge(WorkUsage {
                        reads: 1,
                        ..WorkUsage::default()
                    })?;
                    let Some(row) = workspaces.next().map_err(|error| sql(&error))? else {
                        break;
                    };
                    let encoded = blob(row, 0)?;
                    let stored_bytes: i64 = row.get(1).map_err(|error| sql(&error))?;
                    if stored_bytes > 4096 {
                        return Err(IndexError::Conflict);
                    }
                    budget.charge(WorkUsage {
                        bytes: u64::try_from(stored_bytes)
                            .map_err(|_| IndexError::DigestConflict)?,
                        ..WorkUsage::default()
                    })?;
                    let workspace: WorkspaceKey = decode(encoded)?;
                    if encoded != workspace_key(workspace)?.as_slice()
                        || (workspace != primary.workspace
                            && !expected.current.contains_key(&workspace))
                    {
                        return Err(IndexError::Conflict);
                    }
                }
            }
            let new_route = super::boot_manifest::prepare_protected_routes(source_routes, budget)?;
            let mut required_roots = BTreeSet::new();
            for view in expected.views.values() {
                required_roots.extend(super::distinct_roots(view));
            }
            required_roots.extend(
                expected
                    .operations
                    .values()
                    .map(|(operation, _)| operation.request),
            );
            for root in required_roots {
                if !confirmed_ingress_object(&tx, ingress.operation, root)? {
                    return Err(IndexError::DigestConflict);
                }
            }
            if !confirmed_ingress_object(&tx, ingress.operation, origin.snapshot)?
                || !confirmed_ingress_object(&tx, ingress.operation, new_route.reference())?
            {
                return Err(IndexError::DigestConflict);
            }
            for root in &snapshot.roots {
                if !confirmed_ingress_object(&tx, ingress.operation, *root)? {
                    return Err(IndexError::DigestConflict);
                }
            }
            // The import may be an exact retry or a first import into a file with
            // leftover rows. Scan before either path can return success or mutate.
            scan_active.store(true, Ordering::Relaxed);
            let attached = require_attached_event_claims_v1(&tx, budget)
                .and_then(|()| require_registered_workspace_rows_v1(&tx, budget));
            scan_active.store(false, Ordering::Relaxed);
            attached?;
            let already =
                validate_existing_v1(&tx, &expected, &operations, &claims, snapshot, budget)?;
            if !already {
                for view in expected.views.values() {
                    ensure_roots(&tx, view)?;
                    write_view(&tx, view)?;
                }
                for (workspace, terminal) in &expected.current {
                    let terminal = terminal.view;
                    let payload = encode(terminal)?;
                    exactly_one(
                        tx.execute(
                            "INSERT INTO native_workspace_v1(workspace,epoch,sequence,payload,row_digest) VALUES (?1,?2,?3,?4,?5)",
                            params![workspace_key(*workspace)?, int(terminal.identity.epoch)?, int(terminal.identity.sequence)?, &payload, digest(b"qidx.native.view.v1", &payload).to_vec()],
                        ).map_err(|error| sql(&error))?,
                        "import protected workspace",
                    )?;
                }
                for input in &operations {
                    // SQLite owns the bound BLOB and can copy it again when
                    // building the record. The validated input remains borrowed.
                    let backing = u64::try_from(input.payload.len())
                        .ok()
                        .and_then(|bytes| bytes.checked_mul(2))
                        .and_then(|bytes| bytes.checked_add(8192))
                        .ok_or(IndexError::ResourceLimited)?;
                    let _sqlite_row = budget
                        .reserve_memory(backing, MemoryLifetime::Temporary)?
                        .ok_or(IndexError::ResourceLimited)?;
                    write_operation_payload(&tx, input.key, input.payload, true, true)?;
                }
                for claim in &claims {
                    write_event_claim(&tx, *claim, true)?;
                }
                for row in &snapshot.frontiers {
                    let workspace = workspace_key(row.workspace)?;
                    let epoch = int(row.stream_epoch)?;
                    let sequence = int(row.sequence)?;
                    let producer = row.producer.0.to_vec();
                    let stream = row.stream.0.to_vec();
                    exactly_one(tx.execute(
                        "INSERT INTO native_frontier_v1(workspace,producer,stream,stream_epoch,sequence,row_digest) VALUES (?1,?2,?3,?4,?5,?6)",
                        params![&workspace, &producer, &stream, epoch, sequence,
                            fields_digest(b"qidx.native.frontier.v1", &(&workspace, &producer, &stream, epoch, sequence))?],
                    ).map_err(|error| sql(&error))?, "import protected frontier")?;
                }
                for row in &snapshot.source_authorities {
                    let workspace = workspace_key(row.workspace)?;
                    let workspace_epoch = int(row.workspace_epoch)?;
                    let source_epoch = int(row.source_epoch)?;
                    let producer = row.producer.0.to_vec();
                    exactly_one(tx.execute(
                        "INSERT INTO native_source_authority_v1(workspace,workspace_epoch,producer,source_epoch,row_digest) VALUES (?1,?2,?3,?4,?5)",
                        params![&workspace, workspace_epoch, &producer, source_epoch,
                            fields_digest(b"qidx.native.sourceauthority.v1", &(&workspace, workspace_epoch, &producer, source_epoch))?],
                    ).map_err(|error| sql(&error))?, "import protected source authority")?;
                }
            }
            for current in expected.current.values() {
                super::publication_request_custody::install_imported_current_v1(
                    &tx,
                    current.view,
                    current.effective,
                    current.source,
                    already,
                    budget,
                )?;
            }
            drop(claims);
            drop(claim_memory);
            drop(operations);
            drop(expected);
            drop(indices_memory);
            let _verified_route = super::boot_manifest::validate_prepared_protected_routes(
                &tx,
                primary,
                new_route,
                true,
                Some(ingress),
                budget,
                |_, _, _| Ok(()),
            )?;
            for head in &source_routes.heads {
                let view = head.publication.identity;
                source_seal::retain_scope_fence(
                    &tx,
                    &workspace_key(view.workspace)?,
                    int(view.epoch)?,
                    budget,
                )?;
            }
            budget.checkpoint()?;
            tx.commit().map_err(|error| sql(&error))?;
            Ok(())
        })();
        let cleared = guard
            .progress_handler(0, None::<fn() -> bool>)
            .map_err(|error| sql(&error));
        imported?;
        cleared
    }
}
