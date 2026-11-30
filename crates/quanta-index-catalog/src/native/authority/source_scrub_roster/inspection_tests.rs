use super::*;
use quanta_index_core::index::{CollectionId, SlotId, TenantId, WorkLimits, WorktreeId};
use std::time::Duration;

fn budget() -> WorkBudget {
    WorkBudget::with_request(
        WorkLimits {
            reads: 1_000,
            writes: 1_000,
            bytes: 1_048_576,
            mutations: 1_000,
        },
        quanta_index_core::RequestBudgetV1::for_duration(Duration::from_secs(30)),
    )
}

#[test]
fn inspection_requires_an_actual_anchor_and_ends_on_an_exact_page_boundary()
-> Result<(), IndexError> {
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
    let workspace_blob = workspace_key(workspace)?;
    let header_digest = fields_digest(HEADER_DOMAIN, &(0_u64, 0_i64, 4_i64, 0_i64))?;
    let inserted = connection
        .execute(
            "INSERT INTO native_source_scrub_roster_cycle_v1(cycle,state,total,settled,row_digest) VALUES (0,0,4,0,?1)",
            params![header_digest.as_slice()],
        )
        .map_err(|error| sql(&error))?;
    assert_eq!(inserted, 1);
    let identity = [0x5a; 32];
    for sequence in [0_u64, 2, 4, 6] {
        let row_digest = entry_digest(0, &workspace_blob, 7, sequence, &identity, 0, None)?;
        let inserted = connection
            .execute(
                "INSERT INTO native_source_scrub_roster_entry_v1(cycle,workspace,epoch,sequence,identity_digest,outcome,terminal_unix_ms,row_digest) VALUES (0,?1,7,?2,?3,0,NULL,?4)",
                params![&workspace_blob, int(sequence)?, identity.as_slice(), row_digest.as_slice()],
            )
            .map_err(|error| sql(&error))?;
        assert_eq!(inserted, 1);
    }

    let first = inspect_page(&connection, None, 2, &mut budget(), None)?
        .roster
        .ok_or_else(|| IndexError::Storage("missing first roster page".into()))?;
    assert_eq!(first.entries.len(), 2);
    assert_eq!(first.next_after, Some((0, workspace, 7, 2)));
    let last = inspect_page(&connection, first.next_after, 2, &mut budget(), None)?
        .roster
        .ok_or_else(|| IndexError::Storage("missing last roster page".into()))?;
    assert_eq!(last.entries.len(), 2);
    assert_eq!(last.entries[0].view.sequence, 4);
    assert_eq!(last.entries[1].view.sequence, 6);
    assert_eq!(last.next_after, None);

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
    let changed = connection
        .execute(
            "UPDATE native_source_scrub_roster_entry_v1 SET row_digest=zeroblob(32) WHERE cycle=0 AND workspace=?1 AND epoch=7 AND sequence=2",
            params![workspace_blob],
        )
        .map_err(|error| sql(&error))?;
    assert_eq!(changed, 1);
    assert!(matches!(
        inspect_page(&connection, first.next_after, 2, &mut budget(), None),
        Err(IndexError::Storage(_))
    ));
    Ok(())
}
