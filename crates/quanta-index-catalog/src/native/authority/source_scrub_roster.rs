//! Exact retained-view roster captured in one bounded Catalog write transaction.

use super::*;
use quanta_index_core::index::{MemoryLease, MemoryLifetime, WorkUsage};
use rusqlite::{OptionalExtension as _, params, types::ValueRef};
use sha2::{Digest as _, Sha256};

#[path = "source_scrub_roster/membership.rs"]
mod membership;

const HEADER_DOMAIN: &[u8] = b"qidx.native.source-scrub-roster-header.v1";
const WITNESSED_HEADER_DOMAIN: &[u8] = b"qidx.native.source-scrub-roster-header-membership.v1";
const INSPECTION_QUALIFICATION_DOMAIN: &[u8] =
    b"qidx.native.source-scrub-roster-inspection-upgrade.v1";
const ENTRY_DOMAIN: &[u8] = b"qidx.native.source-scrub-roster-entry.v1";
const ROW_BYTES: u64 = 512;

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS native_source_scrub_roster_cycle_v1 (
    cycle INTEGER PRIMARY KEY NOT NULL CHECK(cycle>=0),
    state INTEGER NOT NULL CHECK(state IN (0,1)),
    total INTEGER NOT NULL CHECK(total>=0),
    settled INTEGER NOT NULL CHECK(settled>=0 AND settled<=total),
    row_digest BLOB NOT NULL CHECK(typeof(row_digest)='blob' AND length(row_digest)=32)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS native_source_scrub_roster_entry_v1 (
    cycle INTEGER NOT NULL CHECK(cycle>=0),
    workspace BLOB NOT NULL,
    epoch INTEGER NOT NULL CHECK(epoch>=0),
    sequence INTEGER NOT NULL CHECK(sequence>=0),
    identity_digest BLOB NOT NULL CHECK(typeof(identity_digest)='blob' AND length(identity_digest)=32),
    outcome INTEGER NOT NULL CHECK(outcome BETWEEN 0 AND 4),
    terminal_unix_ms INTEGER CHECK(terminal_unix_ms>=0),
    row_digest BLOB NOT NULL CHECK(typeof(row_digest)='blob' AND length(row_digest)=32),
    CHECK((outcome=0 AND terminal_unix_ms IS NULL) OR (outcome!=0 AND terminal_unix_ms IS NOT NULL)),
    PRIMARY KEY(cycle,workspace,epoch,sequence),
    FOREIGN KEY(cycle) REFERENCES native_source_scrub_roster_cycle_v1(cycle)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS native_source_scrub_roster_pending_v1
ON native_source_scrub_roster_entry_v1(cycle,outcome,workspace,epoch,sequence);
";
pub(super) const OBJECTS: &[(&str, &str, &str)] = &[
    (
        "table",
        "native_source_scrub_roster_cycle_v1",
        "native Source scrub roster cycle",
    ),
    (
        "table",
        "native_source_scrub_roster_entry_v1",
        "native Source scrub roster entry",
    ),
    (
        "index",
        "native_source_scrub_roster_pending_v1",
        "native Source scrub roster pending index",
    ),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeSourceScrubRosterOutcome {
    Audited,
    Quarantined,
    Unresolved,
    Retired,
}

impl serde::Serialize for NativeSourceScrubRosterOutcome {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(match self {
            Self::Audited => "audited",
            Self::Quarantined => "quarantined",
            Self::Unresolved => "unresolved",
            Self::Retired => "retired",
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeSourceScrubRosterStateV1 {
    Frozen,
    WorkLimited,
}

impl NativeSourceScrubRosterStateV1 {
    fn integer(self) -> i64 {
        match self {
            Self::Frozen => 0,
            Self::WorkLimited => 1,
        }
    }
}

impl NativeSourceScrubRosterOutcome {
    fn integer(self) -> i64 {
        match self {
            Self::Audited => 1,
            Self::Quarantined => 4,
            Self::Unresolved => 2,
            Self::Retired => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeSourceScrubRosterEntryV1 {
    pub view: ViewRef,
    pub outcome: Option<NativeSourceScrubRosterOutcome>,
    pub terminal_unix_ms: Option<u64>,
}

impl serde::Serialize for NativeSourceScrubRosterEntryV1 {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct as _;

        let mut state = serializer.serialize_struct("NativeSourceScrubRosterEntryV1", 3)?;
        state.serialize_field("view", &self.view)?;
        state.serialize_field("outcome", &self.outcome)?;
        state.serialize_field("terminal_unix_ms", &self.terminal_unix_ms)?;
        state.end()
    }
}

pub struct NativeSourceScrubRosterPageV1 {
    pub cycle: u64,
    pub total: u64,
    pub entries: Vec<NativeSourceScrubRosterEntryV1>,
    pub next_after: Option<(u64, WorkspaceKey, u64, u64)>,
    _allocation: Option<MemoryLease>,
}

impl serde::Serialize for NativeSourceScrubRosterPageV1 {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct as _;

        let mut state = serializer.serialize_struct("NativeSourceScrubRosterPageV1", 4)?;
        state.serialize_field("cycle", &self.cycle)?;
        state.serialize_field("total", &self.total)?;
        state.serialize_field("entries", &self.entries)?;
        state.serialize_field("next_after", &self.next_after)?;
        state.end()
    }
}

pub struct NativeSourceScrubInspectionV1 {
    pub schedule: Option<NativeSourceScrubSchedule>,
    pub roster: Option<NativeSourceScrubRosterPageV1>,
    pub roster_work_limited: bool,
}

#[cfg(test)]
#[path = "source_scrub_roster/inspection_tests.rs"]
mod inspection_tests;

pub(super) fn is_schema_object(kind: &str, name: &str) -> bool {
    OBJECTS
        .iter()
        .any(|(expected_kind, expected_name, _)| *expected_kind == kind && *expected_name == name)
        || membership::is_schema_object(kind, name)
}

pub(super) const fn supports_schema_object_count(count: usize) -> bool {
    count == OBJECTS.len() || count == OBJECTS.len() + membership::object_count()
}

pub(super) const fn membership_schema_bytes() -> usize {
    membership::SCHEMA.len()
}

pub(super) fn verify_capture_schema_with_refusal(
    connection: &Connection,
    path: &Path,
    count: usize,
    refusal: impl Fn(&str) -> CoreError,
) -> Result<(), CoreError> {
    verify_schema_with_refusal(connection, path, &refusal)?;
    if count != OBJECTS.len() {
        membership::verify_schema_with_refusal(connection, path, refusal)?;
    }
    Ok(())
}

fn verify_schema_with_refusal(
    connection: &Connection,
    path: &Path,
    refusal: impl Fn(&str) -> CoreError,
) -> Result<(), CoreError> {
    crate::connection::verify_installed_schema_objects_with_refusal(
        connection, path, SCHEMA, OBJECTS, refusal,
    )
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum RosterSchema {
    Legacy,
    Membership,
}

pub(super) fn installed(
    connection: &Connection,
    budget: &mut WorkBudget,
) -> Result<bool, IndexError> {
    Ok(installed_schema(connection, budget)?.is_some())
}

fn installed_schema(
    connection: &Connection,
    budget: &mut WorkBudget,
) -> Result<Option<RosterSchema>, IndexError> {
    budget.charge(WorkUsage {
        reads: 1,
        ..WorkUsage::default()
    })?;
    let (base, witness): (i64, i64) = connection.query_row(
        "SELECT COALESCE(sum(name IN ('native_source_scrub_roster_cycle_v1','native_source_scrub_roster_entry_v1')),0),
                COALESCE(sum(name COLLATE NOCASE IN (?1,?2,?3,?4)),0)
         FROM sqlite_master WHERE name COLLATE NOCASE IN
          ('native_source_scrub_roster_cycle_v1','native_source_scrub_roster_entry_v1',?1,?2,?3,?4)",
        params![membership::TABLE, membership::TRIGGERS[0], membership::TRIGGERS[1], membership::TRIGGERS[2]],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ).map_err(|error| sql(&error))?;
    let base = validate_installed_roster(connection, base)?;
    if witness == 0 {
        return Ok(base.then_some(RosterSchema::Legacy));
    }
    if !base || usize::try_from(witness).ok() != Some(membership::object_count()) {
        return Err(IndexError::Storage(
            "partial Source scrub roster membership schema".into(),
        ));
    }
    membership::verify_schema_with_refusal(
        connection,
        Path::new("native Source scrub roster membership"),
        |label| CoreError::Storage(format!("{label} schema differs")),
    )
    .map_err(|error| IndexError::Storage(error.to_string()))?;
    Ok(Some(RosterSchema::Membership))
}

fn validate_installed_roster(connection: &Connection, count: i64) -> Result<bool, IndexError> {
    if count == 0 {
        return Ok(false);
    }
    if count != 2 {
        return Err(IndexError::Storage(
            "partial Source scrub roster schema".into(),
        ));
    }
    verify_schema_with_refusal(
        connection,
        Path::new("native Source scrub roster"),
        |label| CoreError::Storage(format!("{label} schema differs")),
    )
    .map_err(|error| IndexError::Storage(error.to_string()))?;
    Ok(true)
}

#[derive(Clone, Copy)]
struct Header {
    state: NativeSourceScrubRosterStateV1,
    total: u64,
    settled: u64,
    witnessed: bool,
}

fn verify_header(
    cycle: u64,
    state: i64,
    total: i64,
    settled: i64,
    checksum: Option<Vec<u8>>,
) -> Result<Header, IndexError> {
    let checksum = checksum
        .ok_or_else(|| IndexError::Storage("Source scrub roster header shape mismatch".into()))?;
    let fields = (cycle, state, total, settled);
    let witnessed = fields_digest(HEADER_DOMAIN, &fields)? != checksum;
    if witnessed && fields_digest(WITNESSED_HEADER_DOMAIN, &fields)? != checksum {
        return Err(IndexError::Storage(
            "Source scrub roster header digest mismatch".into(),
        ));
    }
    let (total, settled) = (uint(total)?, uint(settled)?);
    let state = match state {
        0 => NativeSourceScrubRosterStateV1::Frozen,
        1 if total == 0 && settled == 0 => NativeSourceScrubRosterStateV1::WorkLimited,
        _ => {
            return Err(IndexError::Storage(
                "Source scrub roster state shape mismatch".into(),
            ));
        }
    };
    if witnessed && (state != NativeSourceScrubRosterStateV1::Frozen || total == 0) {
        return Err(IndexError::Storage(
            "Source scrub membership header shape mismatch".into(),
        ));
    }
    if settled > total {
        return Err(IndexError::Storage(
            "Source scrub roster settled count exceeds total".into(),
        ));
    }
    Ok(Header {
        state,
        total,
        settled,
        witnessed,
    })
}

fn header(
    connection: &Connection,
    cycle: u64,
    budget: &mut WorkBudget,
) -> Result<Option<Header>, IndexError> {
    if !installed(connection, budget)? {
        return Ok(None);
    }
    read_header(connection, cycle, budget)
}

pub(super) fn frozen_header_if_present(
    connection: &Connection,
    cycle: u64,
    budget: &mut WorkBudget,
) -> Result<bool, IndexError> {
    Ok(header(connection, cycle, budget)?
        .is_some_and(|head| head.state == NativeSourceScrubRosterStateV1::Frozen))
}

pub(super) fn require_frozen_header(
    connection: &Connection,
    cycle: u64,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    if frozen_header_if_present(connection, cycle, budget)? {
        Ok(())
    } else {
        Err(IndexError::Conflict)
    }
}

fn read_header(
    connection: &Connection,
    cycle: u64,
    budget: &mut WorkBudget,
) -> Result<Option<Header>, IndexError> {
    budget.charge(WorkUsage {
        reads: 1,
        bytes: 64,
        ..WorkUsage::default()
    })?;
    let row: Option<(i64, i64, i64, Option<Vec<u8>>)> = connection.query_row(
        "SELECT state, total, settled, CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END FROM native_source_scrub_roster_cycle_v1 WHERE cycle=?1",
        params![int(cycle)?], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    ).optional().map_err(|error| sql(&error))?;
    let (state, total, settled, checksum) = match row {
        None => return Ok(None),
        Some(row) => row,
    };
    verify_header(cycle, state, total, settled, checksum).map(Some)
}

fn completion_header(
    connection: &Connection,
    cycle: u64,
    budget: &mut WorkBudget,
) -> Result<Option<Header>, IndexError> {
    budget.charge(WorkUsage {
        reads: 1,
        ..WorkUsage::default()
    })?;
    let (count, verification_kind): (i64, Option<String>) = connection.query_row(
        "SELECT (SELECT count(*) FROM sqlite_master WHERE name IN ('native_source_scrub_roster_cycle_v1','native_source_scrub_roster_entry_v1')),
                (SELECT type FROM sqlite_master WHERE name='native_source_scrub_roster_verification_v1' COLLATE NOCASE)",
        [], |row| Ok((row.get(0)?, row.get(1)?)),
    ).map_err(|error| sql(&error))?;
    let installed = validate_installed_roster(connection, count)?;
    if verification_kind.is_none() {
        return if installed {
            read_header(connection, cycle, budget)
        } else {
            Ok(None)
        };
    }
    if !installed || verification_kind.as_deref() != Some("table") {
        return Err(IndexError::Storage(
            "Source scrub verification schema has no canonical roster lineage".into(),
        ));
    }

    // Probe both current records while holding the same schedule CAS. This
    // costs the same metadata read as the ordinary header lookup.
    budget.charge(WorkUsage {
        reads: 1,
        bytes: 64,
        ..WorkUsage::default()
    })?;
    let (state, total, settled, checksum, has_cursor): (
        Option<i64>, Option<i64>, Option<i64>, Option<Vec<u8>>, bool,
    ) = connection.query_row(
        "SELECT h.state,h.total,h.settled,
                CASE WHEN typeof(h.row_digest)='blob' AND length(h.row_digest)=32 THEN h.row_digest END,
                EXISTS(SELECT 1 FROM native_source_scrub_roster_verification_v1 AS v WHERE v.singleton=1 AND v.cycle=?1)
         FROM (SELECT 1) AS boundary
         LEFT JOIN native_source_scrub_roster_cycle_v1 AS h ON h.cycle=?1",
        params![int(cycle)?],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
    ).map_err(|error| sql(&error))?;
    let head = match (state, total, settled) {
        (Some(state), Some(total), Some(settled)) => {
            Some(verify_header(cycle, state, total, settled, checksum)?)
        }
        (None, None, None) if checksum.is_none() => None,
        _ => {
            return Err(IndexError::Storage(
                "Source scrub roster header shape mismatch".into(),
            ));
        }
    };
    if has_cursor
        && head.is_none_or(|head| {
            head.state != NativeSourceScrubRosterStateV1::Frozen || head.total == 0
        })
    {
        return Err(IndexError::Conflict);
    }
    Ok(head)
}

type SupersededHeaderRow = (i64, i64, i64, i64, Option<Vec<u8>>, Option<bool>);

fn prune_old_zero_entry_header(
    connection: &Connection,
    before: u64,
    state: NativeSourceScrubRosterStateV1,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    let before = int(before)?;
    let mut lower = i64::MIN;
    // Seek one header by primary key and charge each cursor advance.
    let mut statement = connection.prepare_cached(
        "SELECT c.cycle,c.state,c.total,c.settled,
                CASE WHEN typeof(c.row_digest)='blob' AND length(c.row_digest)=32 THEN c.row_digest END,
                CASE WHEN c.state=?3 AND (c.state=1 OR c.total=0)
                     THEN EXISTS(SELECT 1 FROM native_source_scrub_roster_entry_v1 AS e WHERE e.cycle=c.cycle LIMIT 1)
                END
         FROM native_source_scrub_roster_cycle_v1 AS c
         WHERE c.cycle>=?1 AND c.cycle<?2 ORDER BY c.cycle LIMIT 1",
    ).map_err(|error| sql(&error))?;
    loop {
        budget.charge(WorkUsage {
            reads: 1,
            bytes: 64,
            ..WorkUsage::default()
        })?;
        let candidate: Option<SupersededHeaderRow> = statement
            .query_row(params![lower, before, state.integer()], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            })
            .optional()
            .map_err(|error| sql(&error))?;
        let Some((cycle, old_state, total, settled, checksum, has_entries)) = candidate else {
            return Ok(());
        };
        let cycle_number = uint(cycle)?;
        let Some(has_entries) = has_entries else {
            lower = cycle.checked_add(1).ok_or(IndexError::ResourceLimited)?;
            continue;
        };
        let old_header = verify_header(cycle_number, old_state, total, settled, checksum)?;
        if old_header.state != state
            || old_header.total != 0
            || old_header.settled != 0
            || has_entries
        {
            return Err(IndexError::Storage(
                "superseded zero-entry Source scrub roster has entries".into(),
            ));
        }
        budget.charge(WorkUsage {
            writes: 1,
            mutations: 1,
            bytes: 64,
            ..WorkUsage::default()
        })?;
        return exactly_one(connection.execute(
            "DELETE FROM native_source_scrub_roster_cycle_v1 WHERE cycle=?1 AND state=?2 AND total=0 AND settled=0 AND NOT EXISTS (SELECT 1 FROM native_source_scrub_roster_entry_v1 WHERE cycle=?1 LIMIT 1)",
            params![cycle, state.integer()],
        ).map_err(|error| sql(&error))?, "retire superseded zero-entry Source scrub roster");
    }
}

fn entry_digest(
    cycle: u64,
    workspace: &[u8],
    epoch: u64,
    sequence: u64,
    identity: &[u8],
    outcome: i64,
    terminal_unix_ms: Option<i64>,
) -> Result<Vec<u8>, IndexError> {
    let mut hash = Sha256::new();
    hash.update(ENTRY_DOMAIN);
    serde_json::to_writer(
        &mut hash,
        &(
            cycle,
            workspace,
            epoch,
            sequence,
            identity,
            outcome,
            terminal_unix_ms,
        ),
    )
    .map_err(|error| IndexError::Storage(format!("encode Source scrub roster entry: {error}")))?;
    Ok(hash.finalize().to_vec())
}

fn blob_or_none<'a>(value: ValueRef<'a>) -> Option<&'a [u8]> {
    match value {
        ValueRef::Blob(bytes) => Some(bytes),
        _ => None,
    }
}

fn read_entry(
    connection: &Connection,
    cycle: u64,
    workspace: &[u8],
    epoch: u64,
    sequence: u64,
    budget: &mut WorkBudget,
) -> Result<NativeSourceScrubRosterEntryV1, IndexError> {
    budget.charge(WorkUsage {
        reads: 1,
        bytes: ROW_BYTES,
        ..WorkUsage::default()
    })?;
    let mut statement = connection.prepare_cached(
        "SELECT CASE WHEN typeof(identity_digest)='blob' AND length(identity_digest)=32 THEN identity_digest END, outcome, terminal_unix_ms, CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END FROM native_source_scrub_roster_entry_v1 WHERE cycle=?1 AND workspace=?2 AND epoch=?3 AND sequence=?4",
    ).map_err(|error| sql(&error))?;
    let mut rows = statement
        .query(params![int(cycle)?, workspace, int(epoch)?, int(sequence)?])
        .map_err(|error| sql(&error))?;
    let row = rows
        .next()
        .map_err(|error| sql(&error))?
        .ok_or_else(|| IndexError::Storage("Source scrub roster entry is missing".into()))?;
    validate_entry(
        cycle,
        workspace,
        epoch,
        sequence,
        (
            blob_or_none(row.get_ref(0).map_err(|error| sql(&error))?),
            row.get(1).map_err(|error| sql(&error))?,
            row.get(2).map_err(|error| sql(&error))?,
            blob_or_none(row.get_ref(3).map_err(|error| sql(&error))?),
        ),
    )
}

fn validate_entry(
    cycle: u64,
    workspace: &[u8],
    epoch: u64,
    sequence: u64,
    row: (Option<&[u8]>, i64, Option<i64>, Option<&[u8]>),
) -> Result<NativeSourceScrubRosterEntryV1, IndexError> {
    let (Some(identity), outcome, terminal_unix_ms, Some(checksum)) = row else {
        return Err(IndexError::Storage(
            "Source scrub roster entry shape mismatch".into(),
        ));
    };
    let digest: [u8; 32] = identity
        .try_into()
        .map_err(|_error| IndexError::Storage("Source scrub roster identity width".into()))?;
    let workspace_blob = workspace;
    let workspace: WorkspaceKey = decode(workspace_blob)?;
    if workspace_key(workspace)?.as_slice() != workspace_blob {
        return Err(IndexError::Storage(
            "Source scrub roster workspace encoding mismatch".into(),
        ));
    }
    if entry_digest(
        cycle,
        workspace_blob,
        epoch,
        sequence,
        identity,
        outcome,
        terminal_unix_ms,
    )? != checksum
    {
        return Err(IndexError::Storage(
            "Source scrub roster entry digest mismatch".into(),
        ));
    }
    let outcome = match outcome {
        0 => None,
        1 => Some(NativeSourceScrubRosterOutcome::Audited),
        4 => Some(NativeSourceScrubRosterOutcome::Quarantined),
        2 => Some(NativeSourceScrubRosterOutcome::Unresolved),
        3 => Some(NativeSourceScrubRosterOutcome::Retired),
        _ => {
            return Err(IndexError::Storage(
                "Source scrub roster outcome shape mismatch".into(),
            ));
        }
    };
    if outcome.is_some() != terminal_unix_ms.is_some() {
        return Err(IndexError::Storage(
            "Source scrub roster terminal time mismatch".into(),
        ));
    }
    Ok(NativeSourceScrubRosterEntryV1 {
        view: ViewRef {
            workspace,
            epoch,
            sequence,
            digest: Digest(digest),
        },
        outcome,
        terminal_unix_ms: terminal_unix_ms.map(uint).transpose()?,
    })
}

pub(super) fn record_outcome(
    catalog: &SqliteCatalog,
    connection: &Connection,
    expected: NativeSourceScrubSchedule,
    next: NativeSourceScrubSchedule,
    outcome: Option<(NativeSourceScrubRosterOutcome, u64)>,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    use NativeSourceScrubSchedulePosition::Scanning;
    let (
        Scanning {
            active: Some((view, generation)),
            ..
        },
        Scanning {
            scope: Some((workspace, epoch, _)),
            after_sequence: Some(after),
            active: None,
        },
    ) = (expected.position, next.position)
    else {
        if outcome.is_some() {
            return Err(IndexError::InvalidInput(
                "Source scrub roster outcome requires a consumed active view".into(),
            ));
        }
        return Ok(());
    };
    if view.workspace != workspace || view.epoch != epoch || view.sequence != after {
        return Err(IndexError::InvalidInput(
            "Source scrub roster outcome differs from consumed view".into(),
        ));
    }
    let Some(head) = header(connection, expected.completed_cycles, budget)? else {
        if outcome.is_some() {
            return Err(IndexError::SnapshotUnavailable);
        }
        return Ok(());
    };
    if head.state == NativeSourceScrubRosterStateV1::WorkLimited {
        return if outcome.is_some() {
            Err(IndexError::SnapshotUnavailable)
        } else {
            Ok(())
        };
    }
    let (mut outcome, terminal_unix_ms) = outcome
        .ok_or_else(|| IndexError::InvalidInput("Source scrub roster outcome is missing".into()))?;
    if outcome == NativeSourceScrubRosterOutcome::Quarantined {
        return Err(IndexError::InvalidInput(
            "Source scrub quarantined outcome is derived from durable receipt".into(),
        ));
    }
    let expected_unresolved = if outcome == NativeSourceScrubRosterOutcome::Unresolved {
        expected
            .unresolved_views
            .checked_add(1)
            .ok_or(IndexError::ResourceLimited)?
    } else {
        expected.unresolved_views
    };
    if next.unresolved_views != expected_unresolved {
        return Err(IndexError::InvalidInput(
            "Source scrub unresolved count differs from outcome".into(),
        ));
    }
    let terminal_integer = int(terminal_unix_ms)?;
    if outcome == NativeSourceScrubRosterOutcome::Retired {
        budget.charge(WorkUsage {
            reads: 2,
            bytes: 32,
            ..WorkUsage::default()
        })?;
        if view.sequence
            >= super::retention::exact_floor_for_epoch(connection, view.workspace, view.epoch)?
        {
            return Err(IndexError::Conflict);
        }
    }
    if outcome == NativeSourceScrubRosterOutcome::Audited
        && !super::source_scrub_progress::completed_at_or_after_generation(
            connection, view, generation, budget,
        )?
    {
        return Err(IndexError::Conflict);
    }
    if outcome == NativeSourceScrubRosterOutcome::Unresolved
        && !super::view_quarantine::durable_receipt_matches_view(catalog, connection, view, budget)?
    {
        return Err(IndexError::Conflict);
    }
    if outcome == NativeSourceScrubRosterOutcome::Audited
        && super::view_quarantine::durable_receipt_matches_view(catalog, connection, view, budget)?
    {
        outcome = NativeSourceScrubRosterOutcome::Quarantined;
    }
    let workspace = workspace_key(view.workspace)?;
    let current = read_entry(
        connection,
        expected.completed_cycles,
        &workspace,
        view.epoch,
        view.sequence,
        budget,
    )?;
    if current.view != view || current.outcome.is_some() {
        return Err(IndexError::Conflict);
    }
    let value = outcome.integer();
    let digest = entry_digest(
        expected.completed_cycles,
        &workspace,
        view.epoch,
        view.sequence,
        &view.digest.0,
        value,
        Some(terminal_integer),
    )?;
    budget.charge(WorkUsage {
        writes: 1,
        mutations: 1,
        bytes: ROW_BYTES,
        ..WorkUsage::default()
    })?;
    let changed = connection.execute(
        "UPDATE native_source_scrub_roster_entry_v1 SET outcome=?1,terminal_unix_ms=?2,row_digest=?3 WHERE cycle=?4 AND workspace=?5 AND epoch=?6 AND sequence=?7 AND outcome=0",
        params![value, terminal_integer, digest, int(expected.completed_cycles)?, workspace, int(view.epoch)?, int(view.sequence)?],
    ).map_err(|error| sql(&error))?;
    exactly_one(changed, "record Source scrub roster outcome")?;
    let settled = head
        .settled
        .checked_add(1)
        .ok_or(IndexError::ResourceLimited)?;
    if settled > head.total {
        return Err(IndexError::Storage(
            "Source scrub roster settled count exceeds total".into(),
        ));
    }
    let digest = fields_digest(
        if head.witnessed {
            WITNESSED_HEADER_DOMAIN
        } else {
            HEADER_DOMAIN
        },
        &(
            expected.completed_cycles,
            head.state.integer(),
            int(head.total)?,
            int(settled)?,
        ),
    )?;
    budget.charge(WorkUsage {
        writes: 1,
        mutations: 1,
        bytes: 64,
        ..WorkUsage::default()
    })?;
    exactly_one(connection.execute(
        "UPDATE native_source_scrub_roster_cycle_v1 SET settled=?1,row_digest=?2 WHERE cycle=?3 AND settled=?4",
        params![int(settled)?, digest, int(expected.completed_cycles)?, int(head.settled)?],
    ).map_err(|error| sql(&error))?, "settle Source scrub roster header")
}

pub(super) fn require_complete_before_waiting(
    connection: &Connection,
    expected: NativeSourceScrubSchedule,
    next: NativeSourceScrubSchedule,
    required_frozen: bool,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    if !matches!(
        expected.position,
        NativeSourceScrubSchedulePosition::Scanning { .. }
    ) || !matches!(
        next.position,
        NativeSourceScrubSchedulePosition::Waiting { .. }
    ) {
        return Ok(());
    }
    let Some(head) = completion_header(connection, expected.completed_cycles, budget)? else {
        return if required_frozen {
            Err(IndexError::Conflict)
        } else {
            Ok(())
        };
    };
    if head.state == NativeSourceScrubRosterStateV1::WorkLimited {
        return if required_frozen {
            Err(IndexError::Conflict)
        } else {
            Ok(())
        };
    }
    if head.settled != head.total {
        return Err(IndexError::Conflict);
    }
    let maximum = head
        .total
        .checked_add(1)
        .ok_or(IndexError::ResourceLimited)?;
    let maximum_workspace = super::lifetime::max_workspace_key_bytes()?;
    let _row_memory = budget.reserve_memory(ROW_BYTES, MemoryLifetime::Temporary)?;
    let mut statement = connection
        .prepare_cached(COMPLETION_FIRST_SQL)
        .map_err(|error| sql(&error))?;
    let mut rows = statement
        .query(params![
            int(expected.completed_cycles)?,
            int(maximum)?,
            maximum_workspace
        ])
        .map_err(|error| sql(&error))?;
    let mut seen = 0_u64;
    let mut pending = false;
    loop {
        budget.charge(WorkUsage {
            reads: 1,
            bytes: ROW_BYTES,
            ..WorkUsage::default()
        })?;
        let Some(row) = rows.next().map_err(|error| sql(&error))? else {
            break;
        };
        seen = seen.checked_add(1).ok_or(IndexError::ResourceLimited)?;
        if seen > head.total {
            return Err(IndexError::Conflict);
        }
        let entry = completion_entry(row, expected.completed_cycles)?;
        pending |= entry.outcome.is_none();
    }
    if seen != head.total || pending {
        return Err(IndexError::Conflict);
    }
    Ok(())
}

const COMPLETION_FIRST_SQL: &str =
    "SELECT CASE WHEN typeof(workspace)='blob' AND length(workspace) BETWEEN 1 AND ?3 THEN workspace END,
            epoch,sequence,
            CASE WHEN typeof(identity_digest)='blob' AND length(identity_digest)=32 THEN identity_digest END,
            outcome,terminal_unix_ms,
            CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
     FROM native_source_scrub_roster_entry_v1 WHERE cycle=?1
     ORDER BY workspace,epoch,sequence LIMIT ?2";

const COMPLETION_AFTER_SQL: &str =
    "SELECT CASE WHEN typeof(workspace)='blob' AND length(workspace) BETWEEN 1 AND ?3 THEN workspace END,
            epoch,sequence,
            CASE WHEN typeof(identity_digest)='blob' AND length(identity_digest)=32 THEN identity_digest END,
            outcome,terminal_unix_ms,
            CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
     FROM native_source_scrub_roster_entry_v1 WHERE cycle=?1 AND (workspace,epoch,sequence)>(?4,?5,?6)
     ORDER BY workspace,epoch,sequence LIMIT ?2";

fn completion_entry(
    row: &rusqlite::Row<'_>,
    cycle: u64,
) -> Result<NativeSourceScrubRosterEntryV1, IndexError> {
    let workspace =
        blob_or_none(row.get_ref(0).map_err(|error| sql(&error))?).ok_or_else(|| {
            IndexError::Storage("Source scrub roster workspace shape mismatch".into())
        })?;
    let epoch = uint(row.get(1).map_err(|error| sql(&error))?)?;
    let sequence = uint(row.get(2).map_err(|error| sql(&error))?)?;
    validate_entry(
        cycle,
        workspace,
        epoch,
        sequence,
        (
            blob_or_none(row.get_ref(3).map_err(|error| sql(&error))?),
            row.get(4).map_err(|error| sql(&error))?,
            row.get(5).map_err(|error| sql(&error))?,
            blob_or_none(row.get_ref(6).map_err(|error| sql(&error))?),
        ),
    )
}

/// Check a key-ordered page inside the schedule CAS transaction. Entry
/// mutations invalidate persisted progress through the verification schema.
/// The final page proves EOF and row count before that transaction can wait.
pub(super) fn verify_completion_page(
    connection: &Connection,
    cycle: u64,
    expected_schedule_digest: [u8; 32],
    limit: u32,
    waiting_work: WorkUsage,
    required_frozen: bool,
    budget: &mut WorkBudget,
) -> Result<bool, IndexError> {
    use super::source_scrub_roster_verification::Cursor;

    let Some(head) = completion_header(connection, cycle, budget)? else {
        return if required_frozen {
            Err(IndexError::Conflict)
        } else {
            Ok(true)
        };
    };
    if head.state == NativeSourceScrubRosterStateV1::WorkLimited {
        return if required_frozen {
            Err(IndexError::Conflict)
        } else {
            Ok(true)
        };
    }
    if head.settled != head.total {
        return Err(IndexError::Conflict);
    }
    verify_roster_entries_page(
        connection,
        Cursor {
            cycle,
            expected_schedule_digest,
            total: head.total,
            seen: 0,
            after: None,
        },
        limit,
        waiting_work,
        true,
        budget,
    )
}

fn verify_roster_entries_page(
    connection: &Connection,
    start: super::source_scrub_roster_verification::Cursor,
    limit: u32,
    finish_work: WorkUsage,
    require_settled: bool,
    budget: &mut WorkBudget,
) -> Result<bool, IndexError> {
    use super::source_scrub_roster_verification as verification;
    let (installed, previous) = if start.total == 0 {
        (false, None)
    } else {
        verification::read(connection, budget)?
    };
    let previous = previous.filter(|witness| {
        witness.cursor.cycle == start.cycle
            && witness.cursor.expected_schedule_digest == start.expected_schedule_digest
    });
    if previous
        .as_ref()
        .is_some_and(|witness| witness.cursor.total != start.total)
    {
        return Err(IndexError::Conflict);
    }
    let mut cursor = previous
        .filter(|witness| witness.reusable)
        .map(|witness| witness.cursor)
        .unwrap_or(start);

    let _row_memory = budget.reserve_memory(ROW_BYTES * 2, MemoryLifetime::Temporary)?;
    let cycle = int(start.cycle)?;
    let maximum_workspace = super::lifetime::max_workspace_key_bytes()?;
    let mut statement = connection
        .prepare_cached(if cursor.after.is_some() {
            COMPLETION_AFTER_SQL
        } else {
            COMPLETION_FIRST_SQL
        })
        .map_err(|error| sql(&error))?;
    let mut rows = match cursor.after {
        Some((workspace, epoch, sequence)) => statement.query(params![
            cycle,
            limit,
            maximum_workspace,
            workspace_key(workspace)?,
            int(epoch)?,
            int(sequence)?
        ]),
        None => statement.query(params![cycle, limit, maximum_workspace]),
    }
    .map_err(|error| sql(&error))?;
    let row_work = WorkUsage {
        reads: 1,
        bytes: ROW_BYTES,
        ..WorkUsage::default()
    };
    let save_work = verification::save_usage(installed)?;
    let row_and_save = WorkUsage {
        reads: save_work
            .reads
            .checked_add(row_work.reads)
            .ok_or(IndexError::ResourceLimited)?,
        bytes: save_work
            .bytes
            .checked_add(row_work.bytes)
            .ok_or(IndexError::ResourceLimited)?,
        ..save_work
    };
    for advanced in 0..limit {
        // Keep enough work to commit this page rather than roll it back at a
        // fixed read limit. A resumed page must check at least its first row.
        if advanced != 0 && !budget.can_charge(row_and_save) {
            break;
        }
        budget.charge(row_work)?;
        let Some(row) = rows.next().map_err(|error| sql(&error))? else {
            if cursor.seen != start.total {
                return Err(IndexError::Conflict);
            }
            if advanced == 0 || budget.can_charge(finish_work) {
                return Ok(true);
            }
            // Persist the completed prefix if this turn cannot also fund
            // Waiting. The next turn only needs the EOF seek and the CAS.
            break;
        };
        cursor.seen = cursor
            .seen
            .checked_add(1)
            .ok_or(IndexError::ResourceLimited)?;
        if cursor.seen > start.total {
            return Err(IndexError::Conflict);
        }
        let entry = completion_entry(row, cursor.cycle)?;
        if require_settled && entry.outcome.is_none() {
            return Err(IndexError::Conflict);
        }
        cursor.after = Some((entry.view.workspace, entry.view.epoch, entry.view.sequence));
    }
    // Saving may install the cursor schema, so release the active statement
    // before executing DDL on the same SQLite connection.
    drop(rows);
    drop(statement);
    verification::save(connection, installed, cursor, budget)?;
    Ok(false)
}

pub(super) fn inspect_page(
    connection: &Connection,
    after: Option<(u64, WorkspaceKey, u64, u64)>,
    limit: u32,
    budget: &mut WorkBudget,
    allocation: Option<MemoryLease>,
) -> Result<NativeSourceScrubInspectionV1, IndexError> {
    if !(1..=128).contains(&limit) {
        return Err(IndexError::InvalidInput(
            "Source scrub roster page limit must be 1..=128".into(),
        ));
    }
    let observed = super::source_scrub_schedule::read_with_mode(connection, budget)?;
    let schedule = observed.map(|(schedule, _, _)| schedule);
    let marked_frozen = observed
        .is_some_and(|(_, _, mode)| mode == super::source_scrub_schedule::RosterMode::Frozen);
    let cycle = match schedule.map(|schedule| schedule.position) {
        Some(NativeSourceScrubSchedulePosition::Scanning { .. }) => {
            schedule.map(|schedule| schedule.completed_cycles)
        }
        Some(NativeSourceScrubSchedulePosition::Waiting { .. }) => {
            schedule.and_then(|schedule| schedule.completed_cycles.checked_sub(1))
        }
        None => None,
    };
    if after.is_some_and(|(requested, _, _, _)| Some(requested) != cycle) {
        return Err(IndexError::Conflict);
    }
    let Some(cycle) = cycle else {
        return Ok(NativeSourceScrubInspectionV1 {
            schedule,
            roster: None,
            roster_work_limited: false,
        });
    };
    let head = header(connection, cycle, budget)?;
    if marked_frozen && head.is_none_or(|head| head.state != NativeSourceScrubRosterStateV1::Frozen)
    {
        return Err(IndexError::Conflict);
    }
    let Some(head) = head else {
        if after.is_some() {
            return Err(IndexError::Conflict);
        }
        return Ok(NativeSourceScrubInspectionV1 {
            schedule,
            roster: None,
            roster_work_limited: false,
        });
    };
    if head.state == NativeSourceScrubRosterStateV1::WorkLimited {
        if after.is_some() {
            return Err(IndexError::Conflict);
        }
        return Ok(NativeSourceScrubInspectionV1 {
            schedule,
            roster: None,
            roster_work_limited: true,
        });
    }
    let mut entries =
        Vec::with_capacity(usize::try_from(limit).map_err(|_| IndexError::ResourceLimited)?);
    let mut cursor = match after {
        Some((_, workspace, epoch, sequence)) => {
            let key = workspace_key(workspace)?;
            let epoch_integer = int(epoch)?;
            let sequence_integer = int(sequence)?;
            budget.charge(WorkUsage {
                reads: 1,
                ..WorkUsage::default()
            })?;
            let present: bool = connection
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM native_source_scrub_roster_entry_v1 WHERE cycle=?1 AND workspace=?2 AND epoch=?3 AND sequence=?4)",
                    params![int(cycle)?, &key, epoch_integer, sequence_integer],
                    |row| row.get(0),
                )
                .map_err(|error| sql(&error))?;
            if !present {
                return Err(IndexError::Conflict);
            }
            // The input must name an authenticated row of this roster, not
            // merely an arbitrary seek key that can silently omit entries.
            let _anchor = read_entry(connection, cycle, &key, epoch, sequence, budget)?;
            Some((key, epoch_integer, sequence_integer))
        }
        None => None,
    };
    let maximum = super::lifetime::max_workspace_key_bytes()?;
    let mut has_more = false;
    for index in 0..=limit {
        budget.charge(WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        })?;
        let row: Option<(Option<Vec<u8>>, i64, i64)> = match &cursor {
            Some((workspace, epoch, sequence)) => connection.query_row(
                "SELECT CASE WHEN typeof(workspace)='blob' AND length(workspace) BETWEEN 1 AND ?5 THEN workspace END,epoch,sequence FROM native_source_scrub_roster_entry_v1 WHERE cycle=?1 AND (workspace,epoch,sequence)>(?2,?3,?4) ORDER BY workspace,epoch,sequence LIMIT 1",
                params![int(cycle)?, workspace, epoch, sequence, maximum],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            ).optional().map_err(|error| sql(&error))?,
            None => connection.query_row(
                "SELECT CASE WHEN typeof(workspace)='blob' AND length(workspace) BETWEEN 1 AND ?2 THEN workspace END,epoch,sequence FROM native_source_scrub_roster_entry_v1 WHERE cycle=?1 ORDER BY workspace,epoch,sequence LIMIT 1",
                params![int(cycle)?, maximum],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            ).optional().map_err(|error| sql(&error))?,
        };
        let (workspace, epoch, sequence) = match row {
            None => break,
            Some((Some(workspace), epoch, sequence)) => (workspace, epoch, sequence),
            Some(_) => {
                return Err(IndexError::Storage(
                    "Source scrub roster key shape mismatch".into(),
                ));
            }
        };
        if index == limit {
            has_more = true;
            break;
        }
        let entry = read_entry(
            connection,
            cycle,
            &workspace,
            uint(epoch)?,
            uint(sequence)?,
            budget,
        )?;
        entries.push(entry);
        cursor = Some((workspace, epoch, sequence));
    }
    let returned = u64::try_from(entries.len()).map_err(|_| IndexError::ResourceLimited)?;
    let total_mismatch =
        || IndexError::Storage("Source scrub roster page differs from its recorded total".into());
    let remaining = head
        .total
        .checked_sub(returned)
        .ok_or_else(total_mismatch)?;
    let prefix = match after {
        Some(_) if !has_more && head.witnessed => {
            // A live witness proves the entire frozen membership in this
            // snapshot. At EOF the authenticated anchor belongs to its prefix.
            membership::require_current(connection, cycle, head.total, budget)?;
            remaining.max(1)
        }
        Some((_, workspace, epoch, sequence)) if !has_more => inspect_prefix_count(
            connection,
            cycle,
            (workspace, epoch, sequence),
            remaining,
            budget,
        )?,
        Some(_) => 1,
        None => 0,
    };
    if prefix > remaining || has_more != (prefix < remaining) {
        return Err(total_mismatch());
    }
    let next_after = entries.last().filter(|_| has_more).map(|entry| {
        (
            cycle,
            entry.view.workspace,
            entry.view.epoch,
            entry.view.sequence,
        )
    });
    Ok(NativeSourceScrubInspectionV1 {
        schedule,
        roster: Some(NativeSourceScrubRosterPageV1 {
            cycle,
            total: head.total,
            entries,
            next_after,
            _allocation: allocation,
        }),
        roster_work_limited: false,
    })
}

fn inspect_prefix_count(
    connection: &Connection,
    cycle: u64,
    through: (WorkspaceKey, u64, u64),
    maximum: u64,
    budget: &mut WorkBudget,
) -> Result<u64, IndexError> {
    // The cursor has no ordinal. Stream the inclusive primary-key prefix in
    // the page's snapshot, charging before each step instead of aggregating
    // hidden reads. One row over the remaining total disproves the page.
    let (workspace, epoch, sequence) = through;
    let mut statement = connection
        .prepare_cached(
            "SELECT 1 FROM native_source_scrub_roster_entry_v1
             WHERE cycle=?1 AND (workspace,epoch,sequence)<=(?2,?3,?4)
             ORDER BY workspace,epoch,sequence",
        )
        .map_err(|error| sql(&error))?;
    let mut rows = statement
        .query(params![
            int(cycle)?,
            workspace_key(workspace)?,
            int(epoch)?,
            int(sequence)?,
        ])
        .map_err(|error| sql(&error))?;
    let mut count = 0_u64;
    loop {
        budget.charge(WorkUsage {
            reads: 1,
            bytes: ROW_BYTES,
            ..WorkUsage::default()
        })?;
        if rows.next().map_err(|error| sql(&error))?.is_none() {
            return Ok(count);
        }
        count = count.checked_add(1).ok_or(IndexError::ResourceLimited)?;
        if count > maximum {
            return Ok(count);
        }
    }
}

fn seal_frozen_membership(
    connection: &Connection,
    cycle: u64,
    total: u64,
    settled: u64,
    schema: Option<RosterSchema>,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    if schema != Some(RosterSchema::Membership) {
        membership::install(connection, budget)?;
    }
    membership::arm(connection, cycle, total, budget)?;
    let (total, settled) = (int(total)?, int(settled)?);
    let checksum = fields_digest(WITNESSED_HEADER_DOMAIN, &(cycle, 0_i64, total, settled))?;
    budget.charge(WorkUsage {
        writes: 1,
        mutations: 1,
        bytes: 64,
        ..WorkUsage::default()
    })?;
    exactly_one(
        connection
            .execute(
                "UPDATE native_source_scrub_roster_cycle_v1 SET total=?1,row_digest=?2 WHERE cycle=?3 AND settled=?4",
                params![total, checksum, int(cycle)?, settled],
            )
            .map_err(|error| sql(&error))?,
        "seal Source scrub roster membership",
    )
}

fn prune_superseded(
    connection: &Connection,
    before: u64,
    limit: u32,
    schema: RosterSchema,
    budget: &mut WorkBudget,
) -> Result<bool, IndexError> {
    let maximum = super::lifetime::max_workspace_key_bytes()?;
    let mut removed = false;
    for _ in 0..limit {
        budget.charge(WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        })?;
        let row: Option<(i64, Option<Vec<u8>>, i64, i64)> = connection.query_row(
            "SELECT cycle,CASE WHEN typeof(workspace)='blob' AND length(workspace) BETWEEN 1 AND ?2 THEN workspace END,epoch,sequence FROM native_source_scrub_roster_entry_v1 WHERE cycle<?1 ORDER BY cycle,workspace,epoch,sequence LIMIT 1",
            params![int(before)?, maximum], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).optional().map_err(|error| sql(&error))?;
        let (old_cycle, workspace, epoch, sequence) = match row {
            None => break,
            Some((old_cycle, Some(workspace), epoch, sequence)) => {
                (old_cycle, workspace, epoch, sequence)
            }
            Some(_) => {
                return Err(IndexError::Storage(
                    "superseded Source scrub roster key shape mismatch".into(),
                ));
            }
        };
        if read_header(connection, uint(old_cycle)?, budget)?.is_none() {
            return Err(IndexError::Storage(
                "superseded Source scrub roster header is missing".into(),
            ));
        }
        let _entry = read_entry(
            connection,
            uint(old_cycle)?,
            &workspace,
            uint(epoch)?,
            uint(sequence)?,
            budget,
        )?;
        budget.charge(WorkUsage {
            writes: 1,
            mutations: 1,
            bytes: ROW_BYTES,
            ..WorkUsage::default()
        })?;
        if schema == RosterSchema::Membership {
            membership::charge_invalidation(budget, true)?;
        }
        exactly_one(connection.execute(
            "DELETE FROM native_source_scrub_roster_entry_v1 WHERE cycle=?1 AND workspace=?2 AND epoch=?3 AND sequence=?4",
            params![old_cycle, workspace, epoch, sequence],
        ).map_err(|error| sql(&error))?, "prune Source scrub roster entry")?;
        removed = true;
    }
    if removed {
        return Ok(true);
    }
    budget.charge(WorkUsage {
        reads: 1,
        ..WorkUsage::default()
    })?;
    let old_cycle: Option<i64> = connection.query_row(
        "SELECT cycle FROM native_source_scrub_roster_cycle_v1 WHERE cycle<?1 ORDER BY cycle LIMIT 1",
        params![int(before)?], |row| row.get(0),
    ).optional().map_err(|error| sql(&error))?;
    let Some(old_cycle) = old_cycle else {
        return Ok(false);
    };
    if read_header(connection, uint(old_cycle)?, budget)?.is_none() {
        return Err(IndexError::Storage(
            "superseded Source scrub roster header is missing".into(),
        ));
    }
    budget.charge(WorkUsage {
        writes: 1,
        mutations: 1,
        bytes: 64,
        ..WorkUsage::default()
    })?;
    exactly_one(
        connection
            .execute(
                "DELETE FROM native_source_scrub_roster_cycle_v1 WHERE cycle=?1",
                params![old_cycle],
            )
            .map_err(|error| sql(&error))?,
        "prune Source scrub roster cycle",
    )?;
    Ok(true)
}

impl SqliteCatalog {
    /// Qualify the visible legacy roster in bounded writer turns. Legacy
    /// headers never claim membership until their rows have been checked.
    /// A pending upgrade commits its own cursor with a separate digest domain.
    pub fn prepare_source_scrub_inspection_page(
        &self,
        expected: NativeSourceScrubSchedule,
        limit: u32,
        budget: &mut WorkBudget,
    ) -> Result<bool, IndexError> {
        if !(1..=128).contains(&limit) {
            return Err(IndexError::InvalidInput(
                "Source scrub roster page limit must be 1..=128".into(),
            ));
        }
        let cycle = match expected.position {
            NativeSourceScrubSchedulePosition::Scanning { .. } => expected.completed_cycles,
            NativeSourceScrubSchedulePosition::Waiting { .. } => {
                let Some(cycle) = expected.completed_cycles.checked_sub(1) else {
                    return Ok(true);
                };
                cycle
            }
        };
        budget.checkpoint()?;
        let mut connection = self.lock_native_budget(budget)?;
        let tx = begin(&mut connection)?;
        let (current, schedule_digest, _) =
            super::source_scrub_schedule::read_with_mode(&tx, budget)?
                .ok_or(IndexError::Conflict)?;
        if current != expected {
            return Err(IndexError::Conflict);
        }
        let Some(schema) = installed_schema(&tx, budget)? else {
            return Ok(true);
        };
        let Some(head) = read_header(&tx, cycle, budget)? else {
            return Ok(true);
        };
        if head.witnessed || head.total == 0 {
            return Ok(true);
        }
        let install = schema != RosterSchema::Membership;
        let mut finish_work = membership::ARM_WORK;
        finish_work.writes += 1 + u64::from(install);
        finish_work.mutations += 1 + u64::from(install);
        finish_work.bytes += 64;
        if install {
            finish_work.bytes +=
                u64::try_from(membership::SCHEMA.len()).map_err(|_| IndexError::ResourceLimited)?;
        }
        let complete = verify_roster_entries_page(
            &tx,
            super::source_scrub_roster_verification::Cursor {
                cycle,
                expected_schedule_digest: digest(INSPECTION_QUALIFICATION_DOMAIN, &schedule_digest),
                total: head.total,
                seen: 0,
                after: None,
            },
            limit,
            finish_work,
            false,
            budget,
        )?;
        if complete {
            seal_frozen_membership(&tx, cycle, head.total, head.settled, Some(schema), budget)?;
        }
        budget.checkpoint()?;
        tx.commit().map_err(|error| sql(&error))?;
        Ok(complete)
    }

    /// Inspect the current roster and retire one bounded page before the
    /// first scope. A missing current roster still permits old roster cleanup.
    /// `false` proves no superseded rows remain in this transaction.
    pub fn prepare_source_scrub_roster_page(
        &self,
        expected: NativeSourceScrubSchedule,
        limit: u32,
        budget: &mut WorkBudget,
    ) -> Result<bool, IndexError> {
        if !(1..=128).contains(&limit)
            || !matches!(
                expected.position,
                NativeSourceScrubSchedulePosition::Scanning {
                    scope: None,
                    after_sequence: None,
                    active: None,
                }
            )
        {
            return Err(IndexError::InvalidInput(
                "Source scrub roster preparation needs an empty scanning cursor and limit 1..=128"
                    .into(),
            ));
        }
        budget.checkpoint()?;
        let mut connection = self.lock_native_budget(budget)?;
        let tx = begin(&mut connection)?;
        let Some(schema) = installed_schema(&tx, budget)? else {
            budget.checkpoint()?;
            tx.commit().map_err(|error| sql(&error))?;
            return Ok(false);
        };
        let _current = read_header(&tx, expected.completed_cycles, budget)?;
        let schedule =
            super::source_scrub_schedule::read(&tx, budget)?.map(|(schedule, _)| schedule);
        if schedule != Some(expected) {
            return Err(IndexError::Conflict);
        }
        let removed = prune_superseded(
            &tx,
            expected.completed_cycles.saturating_sub(1),
            limit,
            schema,
            budget,
        )?;
        budget.checkpoint()?;
        tx.commit().map_err(|error| sql(&error))?;
        Ok(removed)
    }

    /// Prune at most one funded page of rosters older than the previous
    /// cycle. The scheduler calls this in a separate maintenance turn.
    pub fn prune_source_scrub_roster_page(
        &self,
        cycle: u64,
        limit: u32,
        budget: &mut WorkBudget,
    ) -> Result<bool, IndexError> {
        if !(1..=128).contains(&limit) {
            return Err(IndexError::InvalidInput(
                "Source scrub roster prune limit must be 1..=128".into(),
            ));
        }
        budget.checkpoint()?;
        let mut connection = self.lock_native_budget(budget)?;
        let tx = begin(&mut connection)?;
        let schedule =
            super::source_scrub_schedule::read(&tx, budget)?.map(|(schedule, _)| schedule);
        if !schedule.is_some_and(|schedule| {
            schedule.completed_cycles == cycle
                && matches!(
                    schedule.position,
                    NativeSourceScrubSchedulePosition::Scanning {
                        scope: None,
                        after_sequence: None,
                        active: None,
                    }
                )
        }) {
            return Err(IndexError::Conflict);
        }
        let schema = installed_schema(&tx, budget)?.ok_or(IndexError::SnapshotUnavailable)?;
        if read_header(&tx, cycle, budget)?.is_none() {
            return Err(IndexError::SnapshotUnavailable);
        }
        let removed = prune_superseded(&tx, cycle.saturating_sub(1), limit, schema, budget)?;
        budget.checkpoint()?;
        tx.commit().map_err(|error| sql(&error))?;
        Ok(removed)
    }

    /// Freeze every retained exact view under one writer transaction. An
    /// exhausted budget aborts the entire roster, including its header.
    pub fn ensure_source_scrub_roster(
        &self,
        expected: NativeSourceScrubSchedule,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        if !matches!(
            expected.position,
            NativeSourceScrubSchedulePosition::Scanning {
                scope: None,
                after_sequence: None,
                active: None,
            }
        ) {
            return Err(IndexError::InvalidInput(
                "Source scrub roster freeze needs an empty scanning cursor".into(),
            ));
        }
        let cycle = expected.completed_cycles;
        let cycle_integer = int(cycle)?;
        budget.checkpoint()?;
        let _scratch = budget.reserve_memory(8 * 1024, MemoryLifetime::Temporary)?;
        let mut connection = self.lock_native_budget(budget)?;
        let tx = begin(&mut connection)?;
        let (current, schedule_digest, mode) =
            super::source_scrub_schedule::read_with_mode(&tx, budget)?
                .ok_or(IndexError::Conflict)?;
        if current != expected {
            return Err(IndexError::Conflict);
        }
        let schema = installed_schema(&tx, budget)?;
        let schema_installed = schema.is_some();
        let existing = if schema_installed {
            read_header(&tx, cycle, budget)?
        } else {
            None
        };
        if mode == super::source_scrub_schedule::RosterMode::Frozen && existing.is_none() {
            return Err(IndexError::Conflict);
        }
        if let Some(existing) = existing {
            if existing.state != NativeSourceScrubRosterStateV1::Frozen {
                return Err(IndexError::Conflict);
            }
            if mode == super::source_scrub_schedule::RosterMode::Legacy {
                super::source_scrub_schedule::mark_frozen_in_tx(
                    &tx,
                    expected,
                    schedule_digest,
                    budget,
                )?;
            }
            budget.checkpoint()?;
            tx.commit().map_err(|error| sql(&error))?;
            return Ok(());
        }
        // Installed schema was verified above. Charge its new header without
        // executing redundant DDL; a fresh schema also needs its creation.
        // A nonempty roster needs one later write for its final total.
        let initial_writes = if schema_installed { 1 } else { 2 };
        budget.charge(WorkUsage {
            writes: initial_writes,
            mutations: initial_writes,
            bytes: if schema_installed {
                64
            } else {
                u64::try_from(SCHEMA.len()).map_err(|_| IndexError::ResourceLimited)?
            },
            ..WorkUsage::default()
        })?;
        if !schema_installed {
            tx.execute_batch(SCHEMA).map_err(|error| sql(&error))?;
        }
        if schema == Some(RosterSchema::Membership) {
            membership::require_absent(&tx, cycle, budget)?;
        }
        let initial_digest = fields_digest(HEADER_DOMAIN, &(cycle, 0_i64, 0_i64, 0_i64))?;
        exactly_one(tx.execute(
            "INSERT INTO native_source_scrub_roster_cycle_v1(cycle,state,total,settled,row_digest) VALUES (?1,0,0,0,?2)",
            params![cycle_integer, initial_digest],
        ).map_err(|error| sql(&error))?, "start Source scrub roster")?;

        let max_workspace_bytes = super::lifetime::max_workspace_key_bytes()?;
        let mut cursor: Option<(Vec<u8>, i64, i64)> = None;
        let mut floor_scope: Option<(Vec<u8>, i64, u64)> = None;
        let mut total = 0_u64;
        loop {
            budget.charge(WorkUsage {
                reads: 1,
                ..WorkUsage::default()
            })?;
            let candidate: Option<(Option<Vec<u8>>, i64, i64, Option<Vec<u8>>)> = match &cursor {
                Some((workspace, epoch, sequence)) => tx.query_row(
                    "SELECT CASE WHEN typeof(workspace)='blob' AND length(workspace) BETWEEN 1 AND ?4 THEN workspace END,epoch,sequence,CASE WHEN typeof(identity_digest)='blob' AND length(identity_digest)=32 THEN identity_digest END FROM native_view_v1 WHERE (workspace,epoch,sequence)>(?1,?2,?3) ORDER BY workspace,epoch,sequence LIMIT 1",
                    params![workspace, epoch, sequence, max_workspace_bytes],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                ).optional().map_err(|error| sql(&error))?,
                None => tx.query_row(
                    "SELECT CASE WHEN typeof(workspace)='blob' AND length(workspace) BETWEEN 1 AND ?1 THEN workspace END,epoch,sequence,CASE WHEN typeof(identity_digest)='blob' AND length(identity_digest)=32 THEN identity_digest END FROM native_view_v1 ORDER BY workspace,epoch,sequence LIMIT 1",
                    params![max_workspace_bytes],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                ).optional().map_err(|error| sql(&error))?,
            };
            let (workspace_blob, epoch_integer, sequence_integer, identity) = match candidate {
                None => break,
                Some((Some(workspace), epoch, sequence, identity)) => {
                    (workspace, epoch, sequence, identity)
                }
                Some(_) => {
                    return Err(IndexError::Storage(
                        "Source scrub roster view key shape mismatch".into(),
                    ));
                }
            };
            budget.charge(WorkUsage {
                bytes: u64::try_from(workspace_blob.len())
                    .map_err(|_| IndexError::ResourceLimited)?,
                ..WorkUsage::default()
            })?;
            let workspace: WorkspaceKey = decode(&workspace_blob)?;
            if workspace_key(workspace)? != workspace_blob {
                return Err(IndexError::Storage(
                    "Source scrub roster workspace encoding mismatch".into(),
                ));
            }
            let epoch = uint(epoch_integer)?;
            let sequence = uint(sequence_integer)?;
            if !floor_scope.as_ref().is_some_and(|(key, prior_epoch, _)| {
                *key == workspace_blob && *prior_epoch == epoch_integer
            }) {
                budget.charge(WorkUsage {
                    reads: 2,
                    bytes: 32,
                    ..WorkUsage::default()
                })?;
                let floor = super::retention::exact_floor_for_epoch(&tx, workspace, epoch)?;
                floor_scope = Some((workspace_blob.clone(), epoch_integer, floor));
            }
            let floor = floor_scope
                .as_ref()
                .ok_or_else(|| IndexError::Storage("Source scrub roster floor missing".into()))?
                .2;
            if sequence < floor {
                cursor = Some((workspace_blob, epoch_integer, int(floor - 1)?));
                continue;
            }
            let identity: [u8; 32] = identity
                .and_then(|identity| identity.try_into().ok())
                .ok_or_else(|| IndexError::Storage("Source scrub roster identity width".into()))?;
            let _exact = super::retention::charged_exact_view(
                &tx,
                ViewRef {
                    workspace,
                    epoch,
                    sequence,
                    digest: Digest(identity),
                },
                budget,
            )?;
            let checksum =
                entry_digest(cycle, &workspace_blob, epoch, sequence, &identity, 0, None)?;
            budget.charge(WorkUsage {
                writes: 1,
                mutations: 1,
                bytes: ROW_BYTES,
                ..WorkUsage::default()
            })?;
            if schema == Some(RosterSchema::Membership) {
                membership::charge_invalidation(budget, false)?;
            }
            exactly_one(tx.execute(
                "INSERT INTO native_source_scrub_roster_entry_v1(cycle,workspace,epoch,sequence,identity_digest,outcome,terminal_unix_ms,row_digest) VALUES (?1,?2,?3,?4,?5,0,NULL,?6)",
                params![cycle_integer, &workspace_blob, epoch_integer, sequence_integer, identity.as_slice(), checksum],
            ).map_err(|error| sql(&error))?, "capture Source scrub roster entry")?;
            total = total.checked_add(1).ok_or(IndexError::ResourceLimited)?;
            cursor = Some((workspace_blob, epoch_integer, sequence_integer));
        }
        if total == 0 && schema_installed {
            prune_old_zero_entry_header(
                &tx,
                cycle.saturating_sub(1),
                NativeSourceScrubRosterStateV1::Frozen,
                budget,
            )?;
        }
        if total != 0 {
            seal_frozen_membership(&tx, cycle, total, 0, schema, budget)?;
        }
        super::source_scrub_schedule::mark_frozen_in_tx(&tx, expected, schedule_digest, budget)?;
        budget.checkpoint()?;
        tx.commit().map_err(|error| sql(&error))
    }

    pub fn has_source_scrub_roster(
        &self,
        cycle: u64,
        budget: &mut WorkBudget,
    ) -> Result<bool, IndexError> {
        Ok(self.source_scrub_roster_state(cycle, budget)?
            == Some(NativeSourceScrubRosterStateV1::Frozen))
    }

    pub fn source_scrub_roster_state(
        &self,
        cycle: u64,
        budget: &mut WorkBudget,
    ) -> Result<Option<NativeSourceScrubRosterStateV1>, IndexError> {
        let _cycle = int(cycle)?;
        budget.checkpoint()?;
        let mut connection = self.lock_native_budget(budget)?;
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Deferred)
            .map_err(|error| sql(&error))?;
        // Include the schedule marker in the existing header lookup's two
        // charged reads. A separate schedule read would make previously
        // progressing low-budget maintenance turns unable to observe state.
        budget.charge(WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        })?;
        let (roster_objects, schedule_installed, schedule_sql_bytes): (i64, bool, Option<i64>) = tx
            .query_row(
                "SELECT COALESCE(sum(CASE WHEN name IN ('native_source_scrub_roster_cycle_v1','native_source_scrub_roster_entry_v1') THEN 1 ELSE 0 END),0),
                        COALESCE(max(name='native_source_scrub_schedule_v1' COLLATE NOCASE),0),
                        max(CASE WHEN name='native_source_scrub_schedule_v1' COLLATE NOCASE
                                 AND type='table' AND typeof(sql)='text' THEN length(CAST(sql AS BLOB)) END)
                 FROM sqlite_master WHERE name COLLATE NOCASE IN ('native_source_scrub_roster_cycle_v1','native_source_scrub_roster_entry_v1','native_source_scrub_schedule_v1')",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(|error| sql(&error))?;
        let roster_installed = validate_installed_roster(&tx, roster_objects)?;
        if roster_installed && !schedule_installed {
            return Err(IndexError::Storage(
                "Source scrub roster lacks its schedule".into(),
            ));
        }
        if schedule_installed {
            super::source_scrub_schedule::verify_observed_schema(&tx, schedule_sql_bytes)?;
        }
        let (state, marked_current) = if schedule_installed {
            budget.charge(WorkUsage {
                reads: 1,
                bytes: super::source_scrub_schedule::ROW_BYTES + 64,
                ..WorkUsage::default()
            })?;
            let _memory = budget.reserve_memory(
                super::source_scrub_schedule::ROW_BYTES + 64,
                MemoryLifetime::Temporary,
            )?;
            let (state, total, settled, header_digest, payload, schedule_digest): (
                Option<i64>,
                Option<i64>,
                Option<i64>,
                Option<Vec<u8>>,
                Option<Vec<u8>>,
                Option<Vec<u8>>,
            ) = if roster_installed {
                tx.query_row(
                    "SELECT h.state,h.total,h.settled,
                            CASE WHEN typeof(h.row_digest)='blob' AND length(h.row_digest)=32 THEN h.row_digest END,
                            CASE WHEN typeof(s.payload)='blob' AND length(s.payload) BETWEEN 1 AND ?2 THEN s.payload END,
                            CASE WHEN typeof(s.row_digest)='blob' AND length(s.row_digest)=32 THEN s.row_digest END
                     FROM (SELECT 1) AS boundary
                     LEFT JOIN native_source_scrub_roster_cycle_v1 AS h ON h.cycle=?1
                     LEFT JOIN native_source_scrub_schedule_v1 AS s ON s.id=1",
                    params![int(cycle)?, super::source_scrub_schedule::MAX_PAYLOAD_BYTES],
                    |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get(5)?)),
                )
            } else {
                tx.query_row(
                    "SELECT NULL,NULL,NULL,NULL,
                            CASE WHEN typeof(payload)='blob' AND length(payload) BETWEEN 1 AND ?1 THEN payload END,
                            CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END
                     FROM native_source_scrub_schedule_v1 WHERE id=1",
                    params![super::source_scrub_schedule::MAX_PAYLOAD_BYTES],
                    |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get(5)?)),
                )
            }
            .map_err(|error| sql(&error))?;
            let state = match (state, total, settled) {
                (Some(state), Some(total), Some(settled)) => {
                    Some(verify_header(cycle, state, total, settled, header_digest)?.state)
                }
                (None, None, None) if header_digest.is_none() => None,
                _ => {
                    return Err(IndexError::Storage(
                        "Source scrub roster header shape mismatch".into(),
                    ));
                }
            };
            let (payload, schedule_digest) = match (payload, schedule_digest) {
                (Some(payload), Some(digest)) => (payload, digest),
                _ => {
                    return Err(IndexError::Storage(
                        "Source scrub schedule row shape mismatch".into(),
                    ));
                }
            };
            let (schedule, _digest, mode) =
                super::source_scrub_schedule::decode_authenticated_row(&payload, &schedule_digest)?;
            (
                state,
                mode == super::source_scrub_schedule::RosterMode::Frozen
                    && schedule.completed_cycles == cycle,
            )
        } else if roster_installed {
            (
                read_header(&tx, cycle, budget)?.map(|head| head.state),
                false,
            )
        } else {
            (None, false)
        };
        if marked_current && state != Some(NativeSourceScrubRosterStateV1::Frozen) {
            return Err(IndexError::Conflict);
        }
        budget.checkpoint()?;
        tx.commit().map_err(|error| sql(&error))?;
        Ok(state)
    }

    /// Record that this cycle cannot afford one atomic full-corpus freeze.
    /// The caller uses a fresh admitted turn after the failed freeze rolled back.
    pub fn mark_source_scrub_roster_work_limited(
        &self,
        expected: NativeSourceScrubSchedule,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        if !matches!(
            expected.position,
            NativeSourceScrubSchedulePosition::Scanning {
                scope: None,
                after_sequence: None,
                active: None,
            }
        ) {
            return Err(IndexError::InvalidInput(
                "Source scrub work limit marker needs an empty scanning cursor".into(),
            ));
        }
        budget.checkpoint()?;
        let mut connection = self.lock_native_budget(budget)?;
        let tx = begin(&mut connection)?;
        let (schedule, _digest, mode) = super::source_scrub_schedule::read_with_mode(&tx, budget)?
            .ok_or(IndexError::Conflict)?;
        if schedule != expected {
            return Err(IndexError::Conflict);
        }
        if mode == super::source_scrub_schedule::RosterMode::Frozen {
            return Err(IndexError::Conflict);
        }
        let schema_installed = installed(&tx, budget)?;
        if schema_installed {
            match read_header(&tx, expected.completed_cycles, budget)? {
                Some(Header {
                    state: NativeSourceScrubRosterStateV1::WorkLimited,
                    ..
                }) => {
                    budget.checkpoint()?;
                    tx.commit().map_err(|error| sql(&error))?;
                    return Ok(());
                }
                Some(_) => return Err(IndexError::Conflict),
                None => {}
            }
        }
        let writes = if schema_installed { 1 } else { 2 };
        let bytes = if schema_installed {
            64
        } else {
            u64::try_from(SCHEMA.len())
                .map_err(|_error| IndexError::ResourceLimited)?
                .checked_add(64)
                .ok_or(IndexError::ResourceLimited)?
        };
        budget.charge(WorkUsage {
            writes,
            mutations: writes,
            bytes,
            ..WorkUsage::default()
        })?;
        if schema_installed {
            prune_old_zero_entry_header(
                &tx,
                expected.completed_cycles.saturating_sub(1),
                NativeSourceScrubRosterStateV1::WorkLimited,
                budget,
            )?;
        } else {
            tx.execute_batch(SCHEMA).map_err(|error| sql(&error))?;
        }
        let checksum = fields_digest(
            HEADER_DOMAIN,
            &(expected.completed_cycles, 1_i64, 0_i64, 0_i64),
        )?;
        exactly_one(tx.execute(
            "INSERT INTO native_source_scrub_roster_cycle_v1(cycle,state,total,settled,row_digest) VALUES (?1,1,0,0,?2)",
            params![int(expected.completed_cycles)?, checksum],
        ).map_err(|error| sql(&error))?, "mark Source scrub roster work limited")?;
        budget.checkpoint()?;
        tx.commit().map_err(|error| sql(&error))
    }

    pub fn next_source_scrub_roster_scope(
        &self,
        cycle: u64,
        after: Option<(WorkspaceKey, u64)>,
        budget: &mut WorkBudget,
    ) -> Result<Option<(WorkspaceKey, u64, u64)>, IndexError> {
        let _cycle = int(cycle)?;
        let cursor = after
            .map(|(workspace, epoch)| Ok((workspace_key(workspace)?, int(epoch)?)))
            .transpose()?;
        budget.checkpoint()?;
        let mut connection = self.lock_native_budget(budget)?;
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Deferred)
            .map_err(|error| sql(&error))?;
        if header(&tx, cycle, budget)?.map(|head| head.state)
            != Some(NativeSourceScrubRosterStateV1::Frozen)
        {
            return Err(IndexError::SnapshotUnavailable);
        }
        budget.charge(WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        })?;
        let maximum = super::lifetime::max_workspace_key_bytes()?;
        let row: Option<(Option<Vec<u8>>, i64, i64)> = match cursor {
            Some((workspace, epoch)) => tx.query_row(
                "SELECT CASE WHEN typeof(workspace)='blob' AND length(workspace) BETWEEN 1 AND ?4 THEN workspace END,epoch,sequence FROM native_source_scrub_roster_entry_v1 WHERE cycle=?1 AND (workspace,epoch)>(?2,?3) ORDER BY workspace,epoch,sequence LIMIT 1",
                params![int(cycle)?, workspace, epoch, maximum], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?)),
            ).optional().map_err(|error| sql(&error))?,
            None => tx.query_row(
                "SELECT CASE WHEN typeof(workspace)='blob' AND length(workspace) BETWEEN 1 AND ?2 THEN workspace END,epoch,sequence FROM native_source_scrub_roster_entry_v1 WHERE cycle=?1 ORDER BY workspace,epoch,sequence LIMIT 1",
                params![int(cycle)?, maximum], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?)),
            ).optional().map_err(|error| sql(&error))?,
        };
        let result = match row {
            None => None,
            Some((Some(workspace_blob), epoch_integer, sequence_integer)) => {
                let first = read_entry(
                    &tx,
                    cycle,
                    &workspace_blob,
                    uint(epoch_integer)?,
                    uint(sequence_integer)?,
                    budget,
                )?;
                if workspace_key(first.view.workspace)? != workspace_blob {
                    return Err(IndexError::Storage(
                        "Source scrub roster workspace encoding mismatch".into(),
                    ));
                }
                budget.charge(WorkUsage {
                    reads: 1,
                    ..WorkUsage::default()
                })?;
                let upper: i64 = tx.query_row(
                    "SELECT sequence FROM native_source_scrub_roster_entry_v1 WHERE cycle=?1 AND workspace=?2 AND epoch=?3 ORDER BY sequence DESC LIMIT 1",
                    params![int(cycle)?, &workspace_blob, epoch_integer], |row| row.get(0),
                ).map_err(|error| sql(&error))?;
                let last = read_entry(
                    &tx,
                    cycle,
                    &workspace_blob,
                    uint(epoch_integer)?,
                    uint(upper)?,
                    budget,
                )?;
                if last.view.workspace != first.view.workspace {
                    return Err(IndexError::Storage(
                        "Source scrub roster scope identity mismatch".into(),
                    ));
                }
                Some((first.view.workspace, first.view.epoch, last.view.sequence))
            }
            Some(_) => {
                return Err(IndexError::Storage(
                    "Source scrub roster scope shape mismatch".into(),
                ));
            }
        };
        budget.checkpoint()?;
        tx.commit().map_err(|error| sql(&error))?;
        Ok(result)
    }

    pub fn next_source_scrub_roster_target(
        &self,
        cycle: u64,
        scope: (WorkspaceKey, u64),
        after: Option<u64>,
        budget: &mut WorkBudget,
    ) -> Result<Option<ViewRef>, IndexError> {
        let workspace = workspace_key(scope.0)?;
        let after = after.map(int).transpose()?.unwrap_or(-1);
        budget.checkpoint()?;
        let mut connection = self.lock_native_budget(budget)?;
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Deferred)
            .map_err(|error| sql(&error))?;
        if header(&tx, cycle, budget)?.map(|head| head.state)
            != Some(NativeSourceScrubRosterStateV1::Frozen)
        {
            return Err(IndexError::SnapshotUnavailable);
        }
        budget.charge(WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        })?;
        let sequence: Option<i64> = tx.query_row(
            "SELECT sequence FROM native_source_scrub_roster_entry_v1 WHERE cycle=?1 AND workspace=?2 AND epoch=?3 AND sequence>?4 ORDER BY sequence LIMIT 1",
            params![int(cycle)?, &workspace, int(scope.1)?, after], |row| row.get(0),
        ).optional().map_err(|error| sql(&error))?;
        let result = sequence
            .map(|sequence| {
                read_entry(&tx, cycle, &workspace, scope.1, uint(sequence)?, budget)
                    .map(|entry| entry.view)
            })
            .transpose()?;
        budget.checkpoint()?;
        tx.commit().map_err(|error| sql(&error))?;
        Ok(result)
    }
}

#[cfg(test)]
mod wire_tests {
    use super::*;

    #[test]
    fn streamed_entry_digest_matches_existing_json_digest() -> Result<(), IndexError> {
        let workspace = b"canonical-workspace";
        let identity = [0xa5; 32];
        for (outcome, terminal) in [(0, None), (1, Some(123)), (4, Some(i64::MAX))] {
            let expected = fields_digest(
                ENTRY_DOMAIN,
                &(
                    7_u64,
                    workspace.as_slice(),
                    8_u64,
                    9_u64,
                    identity.as_slice(),
                    outcome,
                    terminal,
                ),
            )?;
            assert_eq!(
                entry_digest(7, workspace, 8, 9, &identity, outcome, terminal)?,
                expected
            );
        }
        Ok(())
    }
}
