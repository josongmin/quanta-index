//! Exact retained-view roster captured in one bounded Catalog write transaction.

use super::*;
use quanta_index_core::index::{MemoryLease, MemoryLifetime, WorkUsage};
use rusqlite::{OptionalExtension as _, params};

const HEADER_DOMAIN: &[u8] = b"qidx.native.source-scrub-roster-header.v1";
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

pub(super) fn is_schema_object(kind: &str, name: &str) -> bool {
    OBJECTS
        .iter()
        .any(|(expected_kind, expected_name, _)| *expected_kind == kind && *expected_name == name)
}

pub(super) fn verify_schema_with_refusal(
    connection: &Connection,
    path: &Path,
    refusal: impl Fn(&str) -> CoreError,
) -> Result<(), CoreError> {
    crate::connection::verify_installed_schema_objects_with_refusal(
        connection, path, SCHEMA, OBJECTS, refusal,
    )
}

fn installed(connection: &Connection, budget: &mut WorkBudget) -> Result<bool, IndexError> {
    budget.charge(WorkUsage {
        reads: 1,
        ..WorkUsage::default()
    })?;
    let count: i64 = connection.query_row(
        "SELECT count(*) FROM sqlite_master WHERE name IN ('native_source_scrub_roster_cycle_v1','native_source_scrub_roster_entry_v1')",
        [], |row| row.get(0),
    ).map_err(|error| sql(&error))?;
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
}

fn header(
    connection: &Connection,
    cycle: u64,
    budget: &mut WorkBudget,
) -> Result<Option<Header>, IndexError> {
    if !installed(connection, budget)? {
        return Ok(None);
    }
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
        Some((state, total, settled, Some(checksum))) => (state, total, settled, checksum),
        Some(_) => {
            return Err(IndexError::Storage(
                "Source scrub roster header shape mismatch".into(),
            ));
        }
    };
    if fields_digest(HEADER_DOMAIN, &(cycle, state, total, settled))? != checksum {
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
    if settled > total {
        return Err(IndexError::Storage(
            "Source scrub roster settled count exceeds total".into(),
        ));
    }
    Ok(Some(Header {
        state,
        total,
        settled,
    }))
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
    fields_digest(
        ENTRY_DOMAIN,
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
    let row: (Option<Vec<u8>>, i64, Option<i64>, Option<Vec<u8>>) = connection.query_row(
        "SELECT CASE WHEN typeof(identity_digest)='blob' AND length(identity_digest)=32 THEN identity_digest END, outcome, terminal_unix_ms, CASE WHEN typeof(row_digest)='blob' AND length(row_digest)=32 THEN row_digest END FROM native_source_scrub_roster_entry_v1 WHERE cycle=?1 AND workspace=?2 AND epoch=?3 AND sequence=?4",
        params![int(cycle)?, workspace, int(epoch)?, int(sequence)?],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    ).map_err(|error| sql(&error))?;
    let (Some(identity), outcome, terminal_unix_ms, Some(checksum)) = row else {
        return Err(IndexError::Storage(
            "Source scrub roster entry shape mismatch".into(),
        ));
    };
    if entry_digest(
        cycle,
        workspace,
        epoch,
        sequence,
        &identity,
        outcome,
        terminal_unix_ms,
    )? != checksum
    {
        return Err(IndexError::Storage(
            "Source scrub roster entry digest mismatch".into(),
        ));
    }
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
        HEADER_DOMAIN,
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
    let Some(head) = header(connection, expected.completed_cycles, budget)? else {
        return Ok(());
    };
    if head.state == NativeSourceScrubRosterStateV1::WorkLimited {
        return Ok(());
    }
    if head.settled != head.total {
        return Err(IndexError::Conflict);
    }
    budget.charge(WorkUsage {
        reads: 1,
        ..WorkUsage::default()
    })?;
    let pending: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM native_source_scrub_roster_entry_v1 WHERE cycle=?1 AND outcome=0 LIMIT 1)",
        params![int(expected.completed_cycles)?], |row| row.get(0),
    ).map_err(|error| sql(&error))?;
    if pending {
        Err(IndexError::Conflict)
    } else {
        Ok(())
    }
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
    let schedule =
        super::source_scrub_schedule::read(connection, budget)?.map(|(schedule, _)| schedule);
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
    let Some(head) = header(connection, cycle, budget)? else {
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
            Some((workspace_key(workspace)?, int(epoch)?, int(sequence)?))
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
    if after.is_none() && (returned > head.total || has_more != (returned < head.total)) {
        return Err(IndexError::Storage(
            "Source scrub roster page differs from its recorded total".into(),
        ));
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

fn prune_superseded(
    connection: &Connection,
    before: u64,
    limit: u32,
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
        if header(connection, uint(old_cycle)?, budget)?.is_none() {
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
        "SELECT c.cycle FROM native_source_scrub_roster_cycle_v1 AS c WHERE c.cycle<?1 AND NOT EXISTS (SELECT 1 FROM native_source_scrub_roster_entry_v1 AS e WHERE e.cycle=c.cycle LIMIT 1) ORDER BY c.cycle LIMIT 1",
        params![int(before)?], |row| row.get(0),
    ).optional().map_err(|error| sql(&error))?;
    let Some(old_cycle) = old_cycle else {
        return Ok(false);
    };
    if header(connection, uint(old_cycle)?, budget)?.is_none() {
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
        if header(&tx, cycle, budget)?.is_none() {
            return Err(IndexError::SnapshotUnavailable);
        }
        let removed = prune_superseded(&tx, cycle.saturating_sub(1), limit, budget)?;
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
        if super::source_scrub_schedule::read(&tx, budget)?.map(|(state, _)| state)
            != Some(expected)
        {
            return Err(IndexError::Conflict);
        }
        if let Some(existing) = header(&tx, cycle, budget)? {
            if existing.state != NativeSourceScrubRosterStateV1::Frozen {
                return Err(IndexError::Conflict);
            }
            budget.checkpoint()?;
            tx.commit().map_err(|error| sql(&error))?;
            return Ok(());
        }
        budget.charge(WorkUsage {
            writes: 2,
            mutations: 2,
            bytes: u64::try_from(SCHEMA.len()).map_err(|_| IndexError::ResourceLimited)?,
            ..WorkUsage::default()
        })?;
        tx.execute_batch(SCHEMA).map_err(|error| sql(&error))?;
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
            exactly_one(tx.execute(
                "INSERT INTO native_source_scrub_roster_entry_v1(cycle,workspace,epoch,sequence,identity_digest,outcome,terminal_unix_ms,row_digest) VALUES (?1,?2,?3,?4,?5,0,NULL,?6)",
                params![cycle_integer, &workspace_blob, epoch_integer, sequence_integer, identity.as_slice(), checksum],
            ).map_err(|error| sql(&error))?, "capture Source scrub roster entry")?;
            total = total.checked_add(1).ok_or(IndexError::ResourceLimited)?;
            cursor = Some((workspace_blob, epoch_integer, sequence_integer));
        }
        let total_integer = int(total)?;
        let checksum = fields_digest(HEADER_DOMAIN, &(cycle, 0_i64, total_integer, 0_i64))?;
        budget.charge(WorkUsage {
            writes: 1,
            mutations: 1,
            bytes: 64,
            ..WorkUsage::default()
        })?;
        exactly_one(tx.execute(
            "UPDATE native_source_scrub_roster_cycle_v1 SET total=?1,row_digest=?2 WHERE cycle=?3",
            params![total_integer, checksum, cycle_integer],
        ).map_err(|error| sql(&error))?, "finish Source scrub roster")?;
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
        let state = header(&tx, cycle, budget)?.map(|header| header.state);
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
        if super::source_scrub_schedule::read(&tx, budget)?.map(|(schedule, _)| schedule)
            != Some(expected)
        {
            return Err(IndexError::Conflict);
        }
        match header(&tx, expected.completed_cycles, budget)? {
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
        budget.charge(WorkUsage {
            writes: 2,
            mutations: 2,
            bytes: u64::try_from(SCHEMA.len()).map_err(|_| IndexError::ResourceLimited)? + 64,
            ..WorkUsage::default()
        })?;
        tx.execute_batch(SCHEMA).map_err(|error| sql(&error))?;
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
