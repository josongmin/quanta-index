use std::{fs, os::unix::fs::MetadataExt as _, sync::Arc, time::Instant};

use serde::Serialize;

use super::{
    AnchoredTextLayout, CANDIDATE_QUERY, Experiment, Fixture, NativeIndexErrorCode,
    NativeReadSessionConfig, NativeServiceGuard, NativeTextPathPageV1, NativeUdsClient,
    NativeUdsError, RawSourcePackSet, TestResult, ViewRef, ViewSelection,
    anchored_service_with_session_config, assert_page, assert_rank, budget, choose_rows, hex,
    latest, native_text_request, view_pin_count,
};

const PAIRS: usize = 10;
const WARMUPS: usize = 2;
const TIMED_PER_BLOCK: usize = 100;
const RANK_CACHE_BYTES: u64 = 0;

fn session_config() -> NativeReadSessionConfig {
    NativeReadSessionConfig {
        text_order_memory: RANK_CACHE_BYTES,
        ..NativeReadSessionConfig::default()
    }
}

#[derive(Clone, Copy)]
enum Arm {
    Loose,
    Raw,
}

impl Arm {
    const fn name(self) -> &'static str {
        match self {
            Self::Loose => "loose",
            Self::Raw => "raw",
        }
    }
}

#[derive(Serialize)]
struct Sample {
    elapsed_ns: u64,
    outcome: &'static str,
    client_deadline_elapsed: bool,
}

struct WarmComparison {
    loose: Fixture,
    raw: Fixture,
    loose_root: [u64; 2],
    raw_root: [u64; 2],
    layout: AnchoredTextLayout,
    view: ViewRef,
    packs: Arc<RawSourcePackSet>,
    expected: Option<NativeTextPathPageV1>,
}

fn root_identity(fixture: &Fixture) -> TestResult<[u64; 2]> {
    let metadata = fs::symlink_metadata(fixture.root.path())?;
    if !metadata.is_dir() {
        return Err("timed fixture state root changed type".into());
    }
    Ok([metadata.dev(), metadata.ino()])
}

fn loose_view(fixture: &Fixture, layout: AnchoredTextLayout) -> TestResult<ViewRef> {
    let service = anchored_service_with_session_config(
        fixture.root.path(),
        &fixture.socket,
        layout,
        session_config(),
        |reader| reader,
    )?;
    let guard = NativeServiceGuard::start(service);
    let selected = latest(fixture, &NativeUdsClient::new(fixture.socket.as_path()));
    let stopped = guard.stop();
    let selected = selected?;
    stopped?;
    Ok(selected.identity)
}

impl WarmComparison {
    fn block(&mut self, arm: Arm, block: usize, samples: &mut Vec<Sample>) -> TestResult {
        let (fixture, expected_root) = match arm {
            Arm::Loose => (&self.loose, self.loose_root),
            Arm::Raw => (&self.raw, self.raw_root),
        };
        if root_identity(fixture)? != expected_root {
            return Err("timed fixture state root changed before the block".into());
        }
        let service = match arm {
            Arm::Loose => anchored_service_with_session_config(
                fixture.root.path(),
                &fixture.socket,
                self.layout,
                session_config(),
                |reader| reader,
            )?,
            Arm::Raw => {
                Experiment::with_pack_set(Arc::clone(&self.packs), self.view, fixture.cut, false)
                    .start_with_config(fixture, self.layout, session_config())?
            }
        };
        let guard = NativeServiceGuard::start(service);
        let requested = Self::requests(
            fixture,
            self.layout,
            self.view,
            block,
            &mut self.expected,
            samples,
        );
        let stopped = guard.stop();
        requested?;
        stopped?;
        if root_identity(fixture)? != expected_root {
            return Err("timed fixture state root changed during the block".into());
        }
        Ok(())
    }

    fn requests(
        fixture: &Fixture,
        layout: AnchoredTextLayout,
        view: ViewRef,
        block: usize,
        expected: &mut Option<NativeTextPathPageV1>,
        samples: &mut Vec<Sample>,
    ) -> TestResult {
        let client = NativeUdsClient::new(fixture.socket.as_path());
        assert_eq!(latest(fixture, &client)?.identity, view);
        let protected = super::REVISION.ranked_scope(view)?;
        let pins = view_pin_count(fixture.root.path(), view.sequence)?;
        let total = WARMUPS
            .checked_add(TIMED_PER_BLOCK)
            .ok_or("timing block request count overflow")?;
        for request in 0..total {
            let mut nonce = [0; 32];
            let (block_tag, rest) = nonce.split_at_mut(size_of::<u64>());
            let (request_tag, _) = rest.split_at_mut(size_of::<u64>());
            block_tag.copy_from_slice(&u64::try_from(block)?.to_be_bytes());
            request_tag.copy_from_slice(&u64::try_from(request)?.to_be_bytes());
            let session =
                client.open_protected_text_read_session_v1(protected.clone(), nonce, &budget())?;
            let query = native_text_request(CANDIDATE_QUERY, 4);
            let deadline = budget();
            let started = Instant::now();
            let result = client.search_protected_text_path_page_v1(
                &session,
                &protected,
                layout.text_spec().instance,
                query,
                None,
                &deadline,
            );
            let finished = Instant::now();
            if request >= WARMUPS {
                let outcome = match &result {
                    Ok(_) => "ok",
                    Err(NativeUdsError::Refused(refusal)) => match refusal.code {
                        NativeIndexErrorCode::ResourceLimited => "resource_limited",
                        NativeIndexErrorCode::Cancelled => "cancelled",
                        _ => "refused",
                    },
                    Err(_) => "transport_or_protocol_failure",
                };
                samples.push(Sample {
                    elapsed_ns: u64::try_from(finished.duration_since(started).as_nanos())?,
                    outcome,
                    client_deadline_elapsed: finished >= deadline.deadline(),
                });
            }
            let _released = client.release_read_session(&session, &budget())?;
            match result {
                Ok(page) => {
                    if let Some(reference) = expected.as_ref() {
                        assert_page(&page, reference)?;
                    } else {
                        assert_rank(&page.ranked)?;
                        *expected = Some(page);
                    }
                }
                Err(error) if request < WARMUPS => return Err(error.into()),
                Err(_) => {}
            }
        }
        if view_pin_count(fixture.root.path(), view.sequence)? != pins {
            return Err("timed read sessions left view pins behind".into());
        }
        Ok(())
    }
}

#[test]
#[ignore = "W0 controlled release A/A and alternating A/B warm public SDK timing"]
fn layered_16388_public_raw_source_pack_warm_abba() -> TestResult {
    if cfg!(debug_assertions)
        || std::env::var_os("QIDX_DEC8_03_SOURCE_OPEN_TRACE").is_some()
        || std::env::var_os("QUANTA_INDEX_NATIVE_WORK_DIAGNOSTICS_V1").is_some()
    {
        return Err("warm comparison requires a release binary with trace collection off".into());
    }
    let loose = Fixture::prepare()?;
    let raw = Fixture::prepare()?;
    let layout = AnchoredTextLayout::SegmentedLayeredV2;
    let rows = choose_rows()?;
    assert_eq!(loose.cut, raw.cut);
    assert_eq!(loose.sources, raw.sources);
    let loose_root = root_identity(&loose)?;
    let raw_root = root_identity(&raw)?;
    let [loose_device, loose_inode] = loose_root;
    let [raw_device, raw_inode] = raw_root;
    if loose_device != raw_device || loose_inode == raw_inode {
        return Err("warm A/B needs two distinct state roots on one device".into());
    }
    let view = loose_view(&loose, layout)?;
    assert_eq!(loose_view(&raw, layout)?, view);
    let (packs, _) = raw.pack(rows)?;
    let cut = hex(loose.cut.input_context_digest()?.0);
    let view_digest = hex(view.digest.0);
    let mut comparison = WarmComparison {
        loose,
        raw,
        loose_root,
        raw_root,
        layout,
        view,
        packs: Arc::new(packs),
        expected: None,
    };
    let mut block = 0usize;
    for (phase, challenger) in [("aa", Arm::Loose), ("ab", Arm::Raw)] {
        for pair in 0..PAIRS {
            let mut order = [("reference", Arm::Loose), ("challenger", challenger)];
            if !pair.is_multiple_of(2) {
                order.reverse();
            }
            for (position, (role, arm)) in order.into_iter().enumerate() {
                let mut samples = Vec::with_capacity(TIMED_PER_BLOCK);
                let completed = comparison.block(arm, block, &mut samples);
                let refused = samples
                    .iter()
                    .any(|sample| sample.outcome != "ok" || sample.client_deadline_elapsed);
                let state_identity = match arm {
                    Arm::Loose => loose_root,
                    Arm::Raw => raw_root,
                };
                let record = serde_json::json!({
                    "phase": phase,
                    "pair": pair,
                    "position": position,
                    "role": role,
                    "arm": arm.name(),
                    "view_digest": view_digest,
                    "source_cut_digest": cut,
                    "state_identity": state_identity,
                    "text_order_memory_bytes": RANK_CACHE_BYTES,
                    "pack_rows": rows,
                    "warmups": WARMUPS,
                    "samples": samples,
                    "completed": completed.is_ok(),
                    "block_error": completed.as_ref().err().map(ToString::to_string),
                });
                #[expect(
                    clippy::print_stderr,
                    reason = "emit the complete timed block for central analysis"
                )]
                {
                    eprintln!("\nq03_w0_warm_block {record}");
                }
                completed?;
                if refused {
                    return Err(
                        "a timed SDK request was refused, failed or exceeded its deadline".into(),
                    );
                }
                block = block.checked_add(1).ok_or("timing block number overflow")?;
            }
        }
    }
    Ok(())
}
