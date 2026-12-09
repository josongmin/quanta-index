//! Recovery must preserve each exact pinned view independently of BOOT.

use super::*;

#[test]
fn source_recovery_visits_expired_pins_and_refuses_corrupt_pin_custody() -> TestResult {
    let root = tempfile::tempdir()?;
    let clock = Arc::new(ManualClock::new(1_000));
    let (catalog, genesis) = setup_with_clock(root.path(), clock.clone())?;
    let session = catalog.open_read_session()?;
    let lease = Duration::from_secs(30);
    let expired = acquire_ticket_with_test_budget(
        &catalog,
        session.as_ref(),
        ViewSelection::Exact(genesis.identity),
        lease,
    )?;
    let current = publish_plain_next(&catalog, &genesis, 1, 119)?;
    clock.set(expired.lease.expires_at_ms + 1);
    let live = acquire_ticket_with_test_budget(
        &catalog,
        session.as_ref(),
        ViewSelection::Exact(current.identity),
        lease,
    )?;
    let connection = catalog.lock()?;
    let check = |seen: &mut Vec<CatalogView>| {
        let (mut budget, _counters) = scratch_refusal_after(u64::MAX);
        lifetime::visit_pinned_views_for_source_recovery_v1(&connection, &mut budget, |view, _| {
            seen.push(view.clone());
            Ok(())
        })
    };
    let mut seen = Vec::new();
    check(&mut seen)?;
    check_eq!(seen, [genesis.clone(), current]);

    let modified = connection.execute(
        "UPDATE native_pin_v1 SET row_digest=zeroblob(32) WHERE ticket=?1",
        [ticket_to_integer(live.lease.id)?],
    )?;
    check_eq!(modified, 1);

    let mut seen = Vec::new();
    check_eq!(
        check(&mut seen),
        Err(IndexError::Storage("native pin digest mismatch".into()))
    );
    check_eq!(seen, [genesis]);
    Ok(())
}
