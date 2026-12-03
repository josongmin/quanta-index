use super::*;
use quanta_index_core::index::{CollectionId, SlotId, TenantId, WorkLimits, WorktreeId};
use std::time::Duration;

fn budget() -> WorkBudget {
    budget_with_reads(1_000)
}

fn budget_with_reads(reads: u64) -> WorkBudget {
    budget_with_limits(reads, 1_048_576)
}

fn budget_with_limits(reads: u64, bytes: u64) -> WorkBudget {
    WorkBudget::with_request(
        WorkLimits {
            reads,
            writes: 1_000,
            bytes,
            mutations: 1_000,
        },
        quanta_index_core::RequestBudgetV1::for_duration(Duration::from_secs(30)),
    )
}

fn four_entry_roster() -> Result<(Connection, WorkspaceKey), IndexError> {
    roster([0, 2, 4, 6].into_iter())
}

fn roster(
    sequences: impl ExactSizeIterator<Item = u64>,
) -> Result<(Connection, WorkspaceKey), IndexError> {
    let connection = Connection::open_in_memory().map_err(|error| sql(&error))?;
    connection
        .execute_batch(super::super::source_scrub_schedule::SCHEMA)
        .map_err(|error| sql(&error))?;
    connection
        .execute_batch(SCHEMA)
        .map_err(|error| sql(&error))?;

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
    let payload = encode(&schedule)?;
    let checksum = digest(super::super::source_scrub_schedule::DOMAIN, &payload);
    let inserted = connection
        .execute(
            "INSERT INTO native_source_scrub_schedule_v1(id,payload,row_digest) VALUES (1,?1,?2)",
            params![payload, checksum.as_slice()],
        )
        .map_err(|error| sql(&error))?;
    assert_eq!(inserted, 1);

    let workspace = WorkspaceKey {
        tenant: TenantId([1; 16]),
        collection: CollectionId([2; 16]),
        worktree: WorktreeId([3; 16]),
        slot: SlotId([4; 16]),
    };
    let total = i64::try_from(sequences.len()).map_err(|_| IndexError::ResourceLimited)?;
    let header_digest = fields_digest(HEADER_DOMAIN, &(0_u64, 0_i64, total, 0_i64))?;
    let inserted = connection
        .execute(
            "INSERT INTO native_source_scrub_roster_cycle_v1(cycle,state,total,settled,row_digest) VALUES (0,0,?1,0,?2)",
            params![total, header_digest.as_slice()],
        )
        .map_err(|error| sql(&error))?;
    assert_eq!(inserted, 1);
    for sequence in sequences {
        insert_entry(&connection, workspace, sequence)?;
    }
    Ok((connection, workspace))
}

fn insert_entry(
    connection: &Connection,
    workspace: WorkspaceKey,
    sequence: u64,
) -> Result<(), IndexError> {
    let workspace_blob = workspace_key(workspace)?;
    let identity = [0x5a; 32];
    let row_digest = entry_digest(0, &workspace_blob, 7, sequence, &identity, 0, None)?;
    let inserted = connection
        .execute(
            "INSERT INTO native_source_scrub_roster_entry_v1(cycle,workspace,epoch,sequence,identity_digest,outcome,terminal_unix_ms,row_digest) VALUES (0,?1,7,?2,?3,0,NULL,?4)",
            params![&workspace_blob, int(sequence)?, identity.as_slice(), row_digest.as_slice()],
        )
        .map_err(|error| sql(&error))?;
    assert_eq!(inserted, 1);
    Ok(())
}

fn first_anchor(
    connection: &Connection,
    workspace: WorkspaceKey,
) -> Result<Option<(u64, WorkspaceKey, u64, u64)>, IndexError> {
    let page = inspect_page(connection, None, 2, &mut budget(), None)?
        .roster
        .ok_or_else(|| IndexError::Storage("missing first roster page".into()))?;
    assert_eq!(page.total, 4);
    assert_eq!(page.entries.len(), 2);
    assert_eq!(page.entries[0].view.sequence, 0);
    assert_eq!(page.entries[1].view.sequence, 2);
    assert_eq!(page.next_after, Some((0, workspace, 7, 2)));
    Ok(page.next_after)
}

fn arm_membership(connection: &Connection, total: u64) -> Result<(), IndexError> {
    let mut work = budget();
    membership::install(connection, &mut work)?;
    membership::arm(connection, 0, total, &mut work)?;
    let checksum = fields_digest(WITNESSED_HEADER_DOMAIN, &(0_u64, 0_i64, int(total)?, 0_i64))?;
    let changed = connection
        .execute(
            "UPDATE native_source_scrub_roster_cycle_v1 SET row_digest=?1 WHERE cycle=0",
            params![checksum.as_slice()],
        )
        .map_err(|error| sql(&error))?;
    assert_eq!(changed, 1);
    Ok(())
}

#[test]
fn inspection_witness_bounds_eof_even_after_a_large_prefix() -> Result<(), IndexError> {
    let (connection, workspace) = roster((0..257_u32).map(|index| u64::from(index) * 2))?;
    arm_membership(&connection, 257)?;
    let first = inspect_page(&connection, None, 128, &mut budget(), None)?
        .roster
        .ok_or(IndexError::SnapshotUnavailable)?;
    let next = inspect_page(&connection, first.next_after, 128, &mut budget(), None)?
        .roster
        .ok_or(IndexError::SnapshotUnavailable)?;
    assert_eq!(next.next_after, Some((0, workspace, 7, 510)));
    // An unrelated lazy Catalog schema may appear after the roster freezes.
    connection
        .execute_batch(super::super::source_scrub_roster_verification::SCHEMA)
        .map_err(|error| sql(&error))?;
    // The supported Catalog backup copies pages. The same logical roster
    // remains usable when the proof is read from the copied database.
    let mut backup = Connection::open_in_memory().map_err(|error| sql(&error))?;
    rusqlite::backup::Backup::new(&connection, &mut backup)
        .map_err(|error| sql(&error))?
        .run_to_completion(256, Duration::ZERO, None)
        .map_err(|error| sql(&error))?;
    for limit in [1, 128] {
        let mut low = budget_with_limits(14, 5_312);
        let tail = inspect_page(&connection, next.next_after, limit, &mut low, None)?
            .roster
            .ok_or(IndexError::SnapshotUnavailable)?;
        assert_eq!(tail.total, 257);
        assert_eq!(tail.entries.len(), 1);
        assert_eq!(tail.entries[0].view.sequence, 512);
        assert_eq!(tail.next_after, None);
        assert_eq!(low.usage().reads, 14);
        assert_eq!(low.usage().bytes, 5_312);
    }
    let backed_up = inspect_page(
        &backup,
        next.next_after,
        1,
        &mut budget_with_reads(14),
        None,
    )?
    .roster
    .ok_or(IndexError::SnapshotUnavailable)?;
    assert_eq!(backed_up.entries[0].view.sequence, 512);
    assert!(backed_up.next_after.is_none());
    for mut low in [budget_with_reads(13), budget_with_limits(14, 5_311)] {
        assert!(matches!(
            inspect_page(&connection, next.next_after, 1, &mut low, None),
            Err(IndexError::ResourceLimited)
        ));
    }
    Ok(())
}

#[test]
fn inspection_witness_rejects_key_changes_on_both_sides_of_an_anchor() -> Result<(), IndexError> {
    for (removed, inserted) in [
        (Some(0), None),
        (Some(6), None),
        (None, Some(1)),
        (None, Some(5)),
        (Some(0), Some(1)),
    ] {
        let (connection, workspace) = four_entry_roster()?;
        arm_membership(&connection, 4)?;
        let after = first_anchor(&connection, workspace)?;
        if let Some(sequence) = removed {
            let changed = connection
                .execute(
                    "DELETE FROM native_source_scrub_roster_entry_v1 WHERE cycle=0 AND sequence=?1",
                    [sequence],
                )
                .map_err(|error| sql(&error))?;
            assert_eq!(changed, 1);
        }
        if let Some(sequence) = inserted {
            insert_entry(&connection, workspace, sequence)?;
        }
        let after = if inserted == Some(5) {
            let page = inspect_page(&connection, after, 2, &mut budget(), None)?
                .roster
                .ok_or(IndexError::SnapshotUnavailable)?;
            assert_eq!(page.next_after, Some((0, workspace, 7, 5)));
            page.next_after
        } else {
            after
        };
        assert!(
            matches!(
                inspect_page(&connection, after, 2, &mut budget(), None),
                Err(IndexError::Storage(_))
            ),
            "inspection accepted key changes {removed:?}, {inserted:?}"
        );
    }
    Ok(())
}

#[test]
fn inspection_witness_refuses_a_recreated_trigger_even_at_the_same_total() -> Result<(), IndexError>
{
    let (connection, workspace) = four_entry_roster()?;
    arm_membership(&connection, 4)?;
    let after = first_anchor(&connection, workspace)?;
    connection
        .execute_batch(
            "DROP TRIGGER native_source_scrub_roster_membership_delete_v1;
             DROP TRIGGER native_source_scrub_roster_membership_insert_v1;
             DELETE FROM native_source_scrub_roster_entry_v1 WHERE cycle=0 AND sequence=0;",
        )
        .map_err(|error| sql(&error))?;
    insert_entry(&connection, workspace, 1)?;
    connection
        .execute_batch(membership::SCHEMA)
        .map_err(|error| sql(&error))?;
    assert!(matches!(
        inspect_page(&connection, after, 2, &mut budget(), None),
        Err(IndexError::Storage(_))
    ));
    Ok(())
}

#[test]
fn inspection_requires_an_actual_anchor_and_ends_on_an_exact_page_boundary()
-> Result<(), IndexError> {
    let (connection, workspace) = four_entry_roster()?;
    let after = first_anchor(&connection, workspace)?;
    let last = inspect_page(&connection, after, 2, &mut budget(), None)?
        .roster
        .ok_or_else(|| IndexError::Storage("missing last roster page".into()))?;
    assert_eq!(last.entries.len(), 2);
    assert_eq!(last.entries[0].view.sequence, 4);
    assert_eq!(last.entries[1].view.sequence, 6);
    assert_eq!(last.next_after, None);

    let middle = inspect_page(&connection, after, 1, &mut budget(), None)?
        .roster
        .ok_or_else(|| IndexError::Storage("missing middle roster page".into()))?;
    assert_eq!(middle.entries.len(), 1);
    assert_eq!(middle.entries[0].view.sequence, 4);
    assert_eq!(middle.next_after, Some((0, workspace, 7, 4)));

    assert!(matches!(
        inspect_page(
            &connection,
            Some((0, workspace, 7, 3)),
            2,
            &mut budget(),
            None
        ),
        Err(IndexError::Conflict)
    ));
    let foreign = WorkspaceKey {
        slot: SlotId([9; 16]),
        ..workspace
    };
    assert!(matches!(
        inspect_page(
            &connection,
            Some((0, foreign, 7, 2)),
            2,
            &mut budget(),
            None
        ),
        Err(IndexError::Conflict)
    ));
    let workspace_blob = workspace_key(workspace)?;
    let changed = connection
        .execute(
            "UPDATE native_source_scrub_roster_entry_v1 SET row_digest=zeroblob(32) WHERE cycle=0 AND workspace=?1 AND epoch=7 AND sequence=2",
            params![workspace_blob],
        )
        .map_err(|error| sql(&error))?;
    assert_eq!(changed, 1);
    assert!(matches!(
        inspect_page(&connection, after, 2, &mut budget(), None),
        Err(IndexError::Storage(_))
    ));
    Ok(())
}

#[test]
fn inspection_refuses_missing_rows_on_either_side_of_a_resume_anchor() -> Result<(), IndexError> {
    for missing in [0, 6] {
        let (connection, workspace) = four_entry_roster()?;
        let after = first_anchor(&connection, workspace)?;
        let removed = connection
            .execute(
                "DELETE FROM native_source_scrub_roster_entry_v1 WHERE cycle=0 AND workspace=?1 AND epoch=7 AND sequence=?2",
                params![workspace_key(workspace)?, missing],
            )
            .map_err(|error| sql(&error))?;
        assert_eq!(removed, 1);
        assert!(
            matches!(
                inspect_page(&connection, after, 2, &mut budget(), None),
                Err(IndexError::Storage(_))
            ),
            "inspection accepted missing sequence {missing}"
        );
    }
    Ok(())
}

#[test]
fn inspection_refuses_extra_rows_on_either_side_of_a_resume_anchor() -> Result<(), IndexError> {
    for extra in [1, 5] {
        let (connection, workspace) = four_entry_roster()?;
        let after = first_anchor(&connection, workspace)?;
        insert_entry(&connection, workspace, extra)?;
        let after = if extra == 5 {
            let middle = inspect_page(&connection, after, 2, &mut budget(), None)?
                .roster
                .ok_or_else(|| IndexError::Storage("missing middle roster page".into()))?;
            assert_eq!(
                middle
                    .entries
                    .iter()
                    .map(|row| row.view.sequence)
                    .collect::<Vec<_>>(),
                [4, 5]
            );
            assert_eq!(middle.next_after, Some((0, workspace, 7, 5)));
            middle.next_after
        } else {
            after
        };
        assert!(
            matches!(
                inspect_page(&connection, after, 2, &mut budget(), None),
                Err(IndexError::Storage(_))
            ),
            "inspection accepted extra sequence {extra}"
        );
    }
    Ok(())
}

#[test]
fn inspection_refuses_eof_without_budget_to_count_its_prefix() -> Result<(), IndexError> {
    let (connection, workspace) = four_entry_roster()?;
    let after = first_anchor(&connection, workspace)?;
    // Two old page rows and their anchor cost 11 reads and 3 entry charges.
    // The terminal proof needs three more steps, including the prefix EOF.
    let mut funded = budget();
    let page = inspect_page(&connection, after, 2, &mut funded, None)?
        .roster
        .ok_or_else(|| IndexError::Storage("missing retried roster page".into()))?;
    assert_eq!(page.entries.len(), 2);
    assert_eq!(page.next_after, None);
    let work = funded.usage();
    assert_eq!(work.reads, 14);
    assert_eq!(work.bytes, 7_232);
    for mut low in [budget_with_reads(13), budget_with_limits(14, 7_231)] {
        assert!(matches!(
            inspect_page(&connection, after, 2, &mut low, None),
            Err(IndexError::ResourceLimited)
        ));
    }
    Ok(())
}

#[test]
fn inspection_walk_charges_the_prefix_once_at_both_page_size_extremes() -> Result<(), IndexError> {
    const TOTAL: u64 = 257;
    let expected: Vec<_> = (0..TOTAL).map(|index| index * 2).collect();
    let (connection, workspace) = roster(expected.iter().copied())?;

    for (limit, expected_reads, expected_bytes) in [(1, 2_568, 1_463_360), (128, 790, 276_672)] {
        let mut after = None;
        let mut reads = 0;
        let mut bytes = 0;
        for (index, slice) in expected.chunks(limit).enumerate() {
            let end = (index + 1) * limit >= expected.len();
            // Five metadata/lookahead reads, two per entry, and two more
            // for a resume anchor. Only the terminal page funds a prefix.
            let page_reads = 5 + 2 * (slice.len() as u64 + u64::from(after.is_some()));
            let terminal_steps = if end {
                TOTAL - slice.len() as u64 + 1
            } else {
                0
            };
            let mut turn = budget_with_reads(page_reads + terminal_steps);
            let page = inspect_page(&connection, after, limit as u32, &mut turn, None)?
                .roster
                .ok_or_else(|| IndexError::Storage("missing roster walk page".into()))?;
            assert_eq!(page.total, TOTAL);
            assert_eq!(
                page.entries
                    .iter()
                    .map(|row| row.view.sequence)
                    .collect::<Vec<_>>(),
                slice
            );
            assert_eq!(
                page.next_after,
                (!end).then(|| (0, workspace, 7, slice[slice.len() - 1]))
            );
            assert_eq!(turn.usage().reads, page_reads + terminal_steps);
            reads += turn.usage().reads;
            bytes += turn.usage().bytes;
            after = page.next_after;
        }
        assert_eq!(reads, expected_reads);
        assert_eq!(bytes, expected_bytes);
    }
    Ok(())
}
