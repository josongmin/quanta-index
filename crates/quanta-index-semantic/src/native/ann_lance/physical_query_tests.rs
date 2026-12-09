//! Selected Lance read interruption through the admitted private object store.

use std::{
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use quanta_index_core::RequestBudgetV1;
use quanta_index_core::index::{
    IndexError, MemoryLease, MemoryLeaseOwner, MemoryLifetime, MemoryScope, MemoryScopePort,
    ObjectRef, WorkBudget, WorkLimits,
};

use super::*;
use crate::native::{
    ann_session::AnnLanceSession,
    ann_store::{AnnStoreLimits, TestIoGate},
};

#[derive(Default)]
struct LiveMemory(AtomicU64);

impl MemoryLeaseOwner for LiveMemory {
    fn release(&self, bytes: u64) {
        let previous = self.0.fetch_sub(bytes, Ordering::SeqCst);
        assert!(previous >= bytes);
    }
}

struct CountedMemory(Arc<LiveMemory>);

impl MemoryScopePort for CountedMemory {
    fn reserve(&self, bytes: u64, _lifetime: MemoryLifetime) -> Result<MemoryLease, IndexError> {
        let _previous = self
            .0
            .0
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |live| {
                live.checked_add(bytes)
            })
            .map_err(|_live| IndexError::ResourceLimited)?;
        Ok(MemoryLease::new(bytes, self.0.clone()))
    }
}

fn vector(ordinal: u16) -> [f32; 8] {
    let theta = f32::from(ordinal) * std::f32::consts::TAU / 256.0;
    [
        theta.cos(),
        theta.sin(),
        (3.0 * theta).cos() * 0.25,
        (3.0 * theta).sin() * 0.25,
        0.0,
        0.0,
        0.0,
        0.0,
    ]
}

#[derive(Clone, Copy)]
enum Interruption {
    Cancel,
    ExternalCancel,
    Deadline,
}

struct PhysicalFixture {
    work: WorkBudget,
    memory: Arc<LiveMemory>,
    session: AnnLanceSession,
    region: OpenRegion,
    vectors: Vec<[f32; 8]>,
    baseline: u64,
}

fn fixture_rows<'a>(
    ids: &'a [[u8; 2]],
    vectors: &'a [[f32; 8]],
    recipe: Digest,
) -> Vec<RegionRow<'a>> {
    ids.iter()
        .zip(vectors)
        .map(|(vector_id, vector)| RegionRow {
            owner: OwnerKey {
                producer: ProducerId([1; 16]),
                stable_id: StableOwnerId([2; 16]),
            },
            member: Digest([7; 32]),
            vector_id,
            input: OwnerInputBinding {
                source: Some(ObjectRef(Digest([3; 32]))),
                projection: None,
                producer_context: Digest([4; 32]),
                derivation_policy: recipe,
            },
            vector,
        })
        .collect()
}

fn counted_work(
    external_cancel: Option<Arc<AtomicBool>>,
) -> Result<(WorkBudget, Arc<LiveMemory>), IndexError> {
    let deadline = Instant::now()
        .checked_add(Duration::from_secs(180))
        .ok_or(IndexError::ResourceLimited)?;
    let limits = WorkLimits {
        reads: 100_000,
        writes: 100_000,
        bytes: 256 * 1024 * 1024,
        mutations: 100_000,
    };
    let request = match external_cancel {
        Some(flag) => RequestBudgetV1::until_with_external_cancellation(deadline, flag),
        None => RequestBudgetV1::until(deadline),
    };
    let mut work = WorkBudget::with_request(limits, request);
    let memory = Arc::new(LiveMemory::default());
    work.bind_memory_scope(Some(MemoryScope::new(Arc::new(CountedMemory(Arc::clone(
        &memory,
    ))))));
    Ok((work, memory))
}

async fn physical_fixture(
    rows: usize,
    trained: bool,
    external_cancel: Option<Arc<AtomicBool>>,
) -> Result<PhysicalFixture, Box<dyn std::error::Error>> {
    let (mut work, memory) = counted_work(external_cancel)?;
    let session = AnnLanceSession::new(AnnStoreLimits::default(), &mut work)?;
    let recipe = Digest([9; 32]);
    let vectors: Vec<_> = (0..rows)
        .map(|ordinal| u16::try_from(ordinal).map(vector))
        .collect::<Result<_, _>>()?;
    let ids: Vec<_> = (0..rows)
        .map(|ordinal| u16::try_from(ordinal).map(u16::to_be_bytes))
        .collect::<Result<_, _>>()?;
    let region_rows = fixture_rows(&ids, &vectors, recipe);
    let (dataset, seal) = session
        .build_region(&region_rows, recipe, 1, 8, &mut work)
        .await?;
    if trained != seal.vector_index.ann.is_some() {
        return Err("Lance fixture selected the wrong index branch".into());
    }
    let region = open_region(dataset, seal, &mut work)
        .await?
        .with_read_store(session.read_store());
    let _files = session.freeze_and_snapshot().await?;
    let baseline = memory.0.load(Ordering::SeqCst);
    Ok(PhysicalFixture {
        work,
        memory,
        session,
        region,
        vectors,
        baseline,
    })
}

async fn cancelled_seal_drains_object_write(
    rows: u16,
    directory: &'static str,
) -> Result<(), Box<dyn std::error::Error>> {
    let (mut work, memory) = counted_work(None)?;
    let session = AnnLanceSession::new(AnnStoreLimits::default(), &mut work)?;
    let baseline = memory.0.load(Ordering::SeqCst);
    let recipe = Digest([9; 32]);
    let vectors: Vec<_> = (0..rows).map(vector).collect();
    let ids: Vec<_> = (0..rows).map(u16::to_be_bytes).collect();
    let region_rows = fixture_rows(&ids, &vectors, recipe);
    let (gate, started) = TestIoGate::new();
    session
        .read_store()
        .arm_test_write_gate(directory, Arc::clone(&gate));
    let cancel = work.request().cancel_handle();
    let mut seal = Box::pin(session.build_region(&region_rows, recipe, 1, 8, &mut work));
    tokio::select! {
        started = tokio::time::timeout(Duration::from_secs(30), started) => {
            started.map_err(|_| format!("Lance did not write an object in {directory}"))??;
        }
        _ = &mut seal => return Err(format!("Lance seal returned before its {directory} write").into()),
    }

    cancel.cancel();
    let early = tokio::time::timeout(Duration::from_millis(100), &mut seal).await;
    let active = gate.active();
    let retained = memory.0.load(Ordering::SeqCst);
    gate.release();
    if early.is_ok() || active != 1 || baseline == 0 || retained < baseline {
        return Err(format!("Lance seal lost staging custody during its {directory} write").into());
    }

    let result = tokio::time::timeout(Duration::from_secs(5), seal).await?;
    if !matches!(session.resolve(result), Err(IndexError::Cancelled)) || gate.active() != 0 {
        return Err(
            format!("Lance seal returned early or lost cancellation in {directory}").into(),
        );
    }
    if !matches!(
        session.freeze_and_snapshot().await,
        Err(IndexError::Cancelled)
    ) {
        return Err("cancelled Lance seal yielded an installable inventory".into());
    }
    drop(session);
    if memory.0.load(Ordering::SeqCst) != 0 {
        return Err(
            format!("Lance seal retained its admitted memory after {directory} retired").into(),
        );
    }
    Ok(())
}

#[tokio::test]
async fn seal_cancel_drains_physical_lance_data_write() -> Result<(), Box<dyn std::error::Error>> {
    cancelled_seal_drains_object_write(4, "data").await
}

#[tokio::test]
async fn seal_cancel_drains_physical_lance_ivf_index_write()
-> Result<(), Box<dyn std::error::Error>> {
    cancelled_seal_drains_object_write(256, "_indices").await
}

async fn interrupted_physical_read(
    rows: usize,
    trained: bool,
    interruption: Interruption,
) -> Result<(), Box<dyn std::error::Error>> {
    let external_cancel = matches!(interruption, Interruption::ExternalCancel)
        .then(|| Arc::new(AtomicBool::new(false)));
    let PhysicalFixture {
        mut work,
        memory,
        session,
        region,
        vectors,
        baseline,
    } = physical_fixture(rows, trained, external_cancel.clone()).await?;
    // Bound only the query, after fixture construction and index training.
    let query_deadline = if matches!(interruption, Interruption::Deadline) {
        let deadline = Instant::now()
            .checked_add(Duration::from_secs(5))
            .ok_or(IndexError::ResourceLimited)?;
        work.cap_deadline(deadline);
        Some(deadline)
    } else {
        None
    };
    let (gate, started) = TestIoGate::new();
    session.arm_test_read_gate(Arc::clone(&gate));
    let cancel = work.request().cancel_handle();
    let query_vector = vectors.get(rows / 2).ok_or("query vector missing")?;
    let mut query = Box::pin(query_region(
        &region,
        query_vector,
        1,
        1,
        1,
        &mut work,
        |_candidate, _budget| Ok(Some(RefillProgress::Vector)),
    ));
    tokio::select! {
        started = tokio::time::timeout(Duration::from_secs(10), started) => {
            started.map_err(|_| "Lance query never entered object read")?
                .map_err(|_| "Lance read start signal dropped")?;
        }
        result = &mut query => {
            return Err(format!("Lance query returned before object read: {result:?}").into());
        }
    }
    if gate.active() != 1 {
        gate.release();
        return Err("Lance read gate did not hold a physical read".into());
    }
    let observation_deadline = match interruption {
        Interruption::Cancel => {
            cancel.cancel();
            Instant::now()
                .checked_add(Duration::from_secs(2))
                .ok_or(IndexError::ResourceLimited)?
        }
        Interruption::ExternalCancel => {
            external_cancel
                .ok_or("external cancellation flag missing")?
                .store(true, Ordering::Release);
            Instant::now()
                .checked_add(Duration::from_secs(2))
                .ok_or(IndexError::ResourceLimited)?
        }
        Interruption::Deadline => query_deadline
            .ok_or("query deadline missing")?
            .checked_add(Duration::from_secs(2))
            .ok_or(IndexError::ResourceLimited)?,
    };
    // Keep polling the pending vendor query while the first object read stays parked.
    let early = tokio::time::timeout_at(
        tokio::time::Instant::from_std(observation_deadline),
        &mut query,
    )
    .await;
    let returned_before_release = early.is_ok();
    let active_before_release = gate.active();
    gate.release();
    let response = match early {
        Ok(response) => response,
        Err(_) => query.await,
    };
    let response = session.resolve(response);
    let expected = match interruption {
        Interruption::Cancel | Interruption::ExternalCancel => IndexError::Cancelled,
        Interruption::Deadline => IndexError::ResourceLimited,
    };
    if !matches!(&response, Err(error) if *error == expected) {
        return Err(format!(
            "interrupted Lance query returned {response:?}, expected {expected:?}"
        )
        .into());
    }
    if !returned_before_release || active_before_release != 0 {
        return Err("interrupted Lance query waited for the parked physical read".into());
    }
    if gate.active() != 0 {
        return Err("Lance read remained active after query settlement".into());
    }
    if memory.0.load(Ordering::SeqCst) != baseline {
        return Err("Lance query retained its scratch memory after physical stop".into());
    }
    Ok(())
}

#[test]
fn flat_query_cancel_owns_parked_physical_read() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    crate::run_blocking(
        &runtime,
        interrupted_physical_read(4, false, Interruption::Cancel),
    )
}

async fn cancelled_scan_holds_its_scratch(
    rows: usize,
    trained: bool,
    attest: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let PhysicalFixture {
        mut work,
        memory,
        session,
        region,
        vectors,
        baseline,
    } = physical_fixture(rows, trained, None).await?;
    let (worker_entered, worker_started) = tokio::sync::oneshot::channel();
    let (worker_release, worker_parked) = tokio::sync::oneshot::channel();
    let (gate, read_started) = TestIoGate::with_detached_work(move || {
        let registered = lance::request_work::RequestWork::current_child().is_some();
        let _started = worker_entered.send(registered);
        let _released = worker_parked.blocking_recv();
    });
    session.arm_test_read_gate(Arc::clone(&gate));
    let cancel = work.request().cancel_handle();
    let store = session.read_store();
    let callbacks = std::cell::Cell::new(0usize);
    let query = vectors.get(rows / 2).ok_or("query vector missing")?;
    let mut scan = Box::pin(async {
        if attest {
            attest_region_rows(&region.dataset, &region.seal, &store, &mut work).await
        } else {
            query_region(&region, query, 1, 1, 1, &mut work, |_candidate, _budget| {
                callbacks.set(callbacks.get() + 1);
                Ok(Some(RefillProgress::Vector))
            })
            .await
            .map(|_| ())
        }
    });
    let registered = tokio::select! {
        started = tokio::time::timeout(Duration::from_secs(10), async {
            read_started.await?;
            worker_started.await
        }) => {
            started??
        }
        result = &mut scan => {
            return Err(format!("Lance scan returned before its read and detached worker: {result:?}").into());
        }
    };
    cancel.cancel();
    let early = tokio::time::timeout(Duration::from_millis(100), &mut scan).await;
    let live_at_park = memory.0.load(Ordering::SeqCst);
    let active_reads = gate.active();
    worker_release
        .send(())
        .map_err(|_closed| "detached worker ended early")?;
    gate.release();
    if !registered || early.is_ok() || live_at_park <= baseline || active_reads != 0 {
        return Err(format!(
            "scan custody at cancel: registered={registered}, returned={}, live={live_at_park}, baseline={baseline}, reads={active_reads}",
            early.is_ok()
        )
        .into());
    }
    let outcome = tokio::time::timeout(Duration::from_secs(2), scan).await?;
    if !matches!(session.resolve(outcome), Err(IndexError::Cancelled))
        || memory.0.load(Ordering::SeqCst) != baseline
        || callbacks.get() != 0
    {
        return Err("scan lost the refusal, accepted a late row, or retained scratch".into());
    }
    Ok(())
}

async fn cancelled_refill_owns_next_physical_prefix(
    rows: usize,
    trained: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let PhysicalFixture {
        mut work,
        memory,
        session,
        region,
        vectors,
        baseline,
    } = physical_fixture(rows, trained, None).await?;
    let store = session.read_store();
    let (worker_entered, worker_started) = tokio::sync::oneshot::channel();
    let (worker_release, worker_parked) = tokio::sync::oneshot::channel();
    let worker_finished = Arc::new(AtomicBool::new(false));
    let finished = Arc::clone(&worker_finished);
    let (gate, read_started) = TestIoGate::with_detached_work(move || {
        let registered = lance::request_work::RequestWork::current_child().is_some();
        let _started = worker_entered.send(registered);
        let _released = worker_parked.blocking_recv();
        finished.store(true, Ordering::Release);
    });
    let first_prefix_live = Arc::new(OnceLock::new());
    let prefix_observed = Arc::clone(&first_prefix_live);
    let prefix_memory = Arc::clone(&memory);
    let next_read_store = Arc::clone(&store);
    let next_read_gate = Arc::clone(&gate);
    let region = region.after_first_refill_prefix(move || {
        // This runs after query_prefix has waited for its vendor workers.
        // The gate can therefore only intercept the next real Lance prefix.
        let _saved = prefix_observed.set(prefix_memory.0.load(Ordering::SeqCst));
        next_read_store.arm_test_read_gate(next_read_gate);
    });
    let cancel = work.request().cancel_handle();
    let query_vector = vectors.get(rows / 2).ok_or("query vector missing")?;
    let callbacks = AtomicUsize::new(0);
    let mut query = Box::pin(query_region(
        &region,
        query_vector,
        1,
        1,
        3,
        &mut work,
        |_candidate, _budget| {
            let _previous = callbacks.fetch_add(1, Ordering::SeqCst);
            Ok(None)
        },
    ));
    let registered = tokio::select! {
        started = tokio::time::timeout(Duration::from_secs(10), async {
            read_started.await?;
            worker_started.await
        }) => started??,
        result = &mut query => {
            return Err(format!("refill returned before its next physical prefix: {result:?}").into());
        }
    };
    let first_prefix_live = *first_prefix_live
        .get()
        .ok_or("refill did not settle its first prefix before the next read")?;
    if callbacks.load(Ordering::SeqCst) != 1 || !registered || gate.active() != 1 {
        return Err("refill did not deliver and settle its first prefix before the next read".into());
    }
    cancel.cancel();
    // The budget watcher observes cancellation on its next poll interval.
    // Keep driving the query until the actual read retires, with the child
    // still parked, and fail if the query returns first.
    tokio::select! {
        biased;
        result = &mut query => {
            return Err(format!("refill returned before its tracked child retired: {result:?}").into());
        }
        retired = tokio::time::timeout(Duration::from_secs(2), gate.wait_for_retirement()) => {
            retired.map_err(|_| "refill did not retire its cancelled physical read")?;
        }
    }
    if !store.reads_stopped() || gate.active() != 0 {
        return Err("refill retired its physical read without observing cancellation".into());
    }
    if worker_finished.load(Ordering::Acquire) || futures::poll!(query.as_mut()).is_ready() {
        return Err("refill did not hold the query pending for its parked child".into());
    }
    if memory.0.load(Ordering::SeqCst) <= first_prefix_live {
        return Err("refill released second-prefix scratch while vendor work was live".into());
    }
    worker_release
        .send(())
        .map_err(|_closed| "refill tracked child ended before release")?;
    gate.release();
    let result = tokio::time::timeout(Duration::from_secs(5), query).await?;
    if !matches!(session.resolve(result), Err(IndexError::Cancelled))
        || callbacks.load(Ordering::SeqCst) != 1
        || !worker_finished.load(Ordering::Acquire)
        || gate.active() != 0
        || memory.0.load(Ordering::SeqCst) != baseline
    {
        return Err("refill lost cancellation, accepted a late candidate, or retained scratch".into());
    }
    Ok(())
}

#[tokio::test]
async fn flat_refill_cancel_after_first_prefix_owns_next_physical_read()
-> Result<(), Box<dyn std::error::Error>> {
    cancelled_refill_owns_next_physical_prefix(4, false).await
}

#[tokio::test]
async fn trained_refill_cancel_after_first_prefix_owns_next_physical_read()
-> Result<(), Box<dyn std::error::Error>> {
    cancelled_refill_owns_next_physical_prefix(256, true).await
}

#[tokio::test]
async fn flat_query_scratch_survives_detached_vendor_read_work()
-> Result<(), Box<dyn std::error::Error>> {
    cancelled_scan_holds_its_scratch(4, false, false).await
}

#[tokio::test]
async fn trained_query_scratch_survives_detached_vendor_read_work()
-> Result<(), Box<dyn std::error::Error>> {
    cancelled_scan_holds_its_scratch(256, true, false).await
}

#[tokio::test]
async fn seal_row_scratch_survives_detached_vendor_read_work()
-> Result<(), Box<dyn std::error::Error>> {
    cancelled_scan_holds_its_scratch(4, false, true).await
}

#[test]
fn trained_query_cancel_owns_parked_physical_read() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    crate::run_blocking(
        &runtime,
        interrupted_physical_read(256, true, Interruption::Cancel),
    )
}

#[test]
fn flat_query_observes_external_cancel_while_physical_read_is_parked()
-> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    crate::run_blocking(
        &runtime,
        interrupted_physical_read(4, false, Interruption::ExternalCancel),
    )
}

#[test]
fn flat_query_deadline_owns_parked_physical_read() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    crate::run_blocking(
        &runtime,
        interrupted_physical_read(4, false, Interruption::Deadline),
    )
}

#[test]
fn seal_row_attestation_cancels_parked_physical_read() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    crate::run_blocking(&runtime, async {
        let PhysicalFixture {
            mut work,
            memory,
            session,
            region,
            baseline,
            ..
        } = physical_fixture(4, false, None).await?;
        let store = session.read_store();
        let (gate, started) = TestIoGate::new();
        session.arm_test_read_gate(Arc::clone(&gate));
        let cancel = work.request().cancel_handle();
        let mut attestation = Box::pin(attest_region_rows(
            &region.dataset,
            &region.seal,
            &store,
            &mut work,
        ));
        tokio::select! {
            started = tokio::time::timeout(Duration::from_secs(10), started) => {
                started.map_err(|_| "Lance attestation never entered object read")?
                    .map_err(|_| "Lance attestation read start signal dropped")?;
            }
            result = &mut attestation => {
                return Err(format!("Lance attestation returned before object read: {result:?}").into());
            }
        }
        cancel.cancel();
        let early = tokio::time::timeout(Duration::from_secs(2), &mut attestation).await;
        let returned_before_release = early.is_ok();
        let active_before_release = gate.active();
        gate.release();
        let result = match early {
            Ok(result) => result,
            Err(_) => attestation.await,
        };
        if !returned_before_release {
            return Err("Lance attestation waited for the parked physical read".into());
        }
        if !matches!(session.resolve(result), Err(IndexError::Cancelled)) {
            return Err("Lance attestation did not preserve cancellation".into());
        }
        if active_before_release != 0 || memory.0.load(Ordering::SeqCst) != baseline {
            return Err(
                "Lance attestation retained a read or scratch memory after settlement".into(),
            );
        }
        Ok(())
    })
}

#[test]
fn flat_query_preserves_first_candidate_refusal() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    crate::run_blocking(&runtime, async {
        let PhysicalFixture {
            mut work,
            memory,
            session,
            region,
            vectors,
            baseline,
        } = physical_fixture(4, false, None).await?;
        let cancel = work.request().cancel_handle();
        let sentinel = IndexError::Storage("first flat candidate refusal".into());
        let mut callbacks = 0;
        let response = tokio::time::timeout(
            Duration::from_secs(10),
            query_region(
                &region,
                &vectors[2],
                2,
                2,
                2,
                &mut work,
                |_candidate, _budget| {
                    callbacks += 1;
                    cancel.cancel();
                    Err(sentinel.clone())
                },
            ),
        )
        .await
        .map_err(|_| "flat query did not settle after candidate refusal")?;
        let response = session.resolve(response);
        if !matches!(&response, Err(error) if *error == sentinel) {
            return Err(format!(
                "flat candidate refusal returned {response:?}, expected {sentinel:?}"
            )
            .into());
        }
        if callbacks != 1 {
            return Err(format!("flat query invoked {callbacks} callbacks after refusal").into());
        }
        if memory.0.load(Ordering::SeqCst) != baseline {
            return Err("flat query retained scratch memory after candidate refusal".into());
        }
        Ok(())
    })
}

#[tokio::test]
async fn selected_region_open_cancel_owns_parked_manifest_read()
-> Result<(), Box<dyn std::error::Error>> {
    let PhysicalFixture {
        mut work,
        memory,
        session,
        region,
        baseline,
        ..
    } = physical_fixture(4, false, None).await?;
    let (gate, started) = TestIoGate::new();
    session.arm_test_read_gate(Arc::clone(&gate));
    let cancel = work.request().cancel_handle();
    let mut opening = Box::pin(session.open_region(region.seal.clone(), &mut work));
    tokio::select! {
        started = tokio::time::timeout(Duration::from_secs(10), started) => {
            started.map_err(|_| "selected open never entered the manifest read")?
                .map_err(|_| "selected open read start signal dropped")?;
        }
        _result = &mut opening => {
            return Err("selected open finished without reaching the parked read".into());
        }
    }
    cancel.cancel();
    let response = tokio::time::timeout(Duration::from_secs(2), &mut opening).await;
    let active = gate.active();
    gate.release();
    let outcome = match response {
        Ok(outcome) => outcome,
        Err(_) => {
            let _settled = opening.await;
            return Err("selected open required manual release after cancellation".into());
        }
    };
    if !matches!(outcome, Err(IndexError::Cancelled)) {
        return Err("selected open did not propagate cancellation".into());
    }
    if active != 0 || memory.0.load(Ordering::SeqCst) != baseline {
        return Err("selected open returned before manifest read settlement".into());
    }
    Ok(())
}

#[test]
fn cancelling_a_parked_read_leaves_the_other_private_lance_session_usable()
-> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    crate::run_blocking(&runtime, async {
        let mut parked = physical_fixture(4, false, None).await?;
        let mut healthy = physical_fixture(7, false, None).await?;
        let (gate, started) = TestIoGate::new();
        parked.session.arm_test_read_gate(Arc::clone(&gate));
        let cancel = parked.work.request().cancel_handle();
        let parked_vector = parked.vectors.first().ok_or("parked query missing")?;
        let query = query_region(
            &parked.region,
            parked_vector,
            1,
            1,
            1,
            &mut parked.work,
            |_candidate, _budget| {
                Err(IndexError::BackendViolation(
                    "parked query admitted a candidate".into(),
                ))
            },
        );
        tokio::pin!(query);
        tokio::select! {
            signal = tokio::time::timeout(Duration::from_secs(5), started) => {
                signal.map_err(|_| "parked store was never read")??;
            }
            _result = &mut query => return Err("parked query returned before cancellation".into()),
        }

        let mut matched = false;
        let healthy_vector = healthy.vectors.last().ok_or("healthy query missing")?;
        let sibling = query_region(
            &healthy.region,
            healthy_vector,
            1,
            1,
            1,
            &mut healthy.work,
            |candidate, _budget| {
                // ID 6 exists only in this private session, despite sharing
                // the logical URI and table name with the parked query.
                matched = candidate.vector_id.as_slice() == 6_u16.to_be_bytes();
                Ok(Some(RefillProgress::Vector))
            },
        );
        cancel.cancel();
        let (cancelled, sibling) = tokio::join!(
            tokio::time::timeout(Duration::from_secs(5), &mut query),
            tokio::time::timeout(Duration::from_secs(5), sibling),
        );
        let reads_before_release = gate.active();
        gate.release();
        if !matches!(cancelled?, Err(IndexError::Cancelled)) || reads_before_release != 0 {
            return Err("cancelled query did not stop its private read".into());
        }
        if sibling??.inspected != 1 || !matched {
            return Err("healthy query did not return its own Lance row".into());
        }
        if parked.memory.0.load(Ordering::SeqCst) != parked.baseline
            || healthy.memory.0.load(Ordering::SeqCst) != healthy.baseline
        {
            return Err("one of the private queries retained scratch memory".into());
        }
        Ok(())
    })
}
