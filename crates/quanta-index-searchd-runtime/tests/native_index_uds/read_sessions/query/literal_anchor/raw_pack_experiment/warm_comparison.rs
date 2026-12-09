use std::{sync::Arc, time::Instant};

use serde::Serialize;

use super::{
    AnchoredTextLayout, CANDIDATE_QUERY, Experiment, Fixture, NativeIndexErrorCode,
    NativeServiceGuard, NativeTextPathPageV1, NativeUdsClient, NativeUdsError, RawSourcePackSet,
    TestResult, ViewRef, ViewSelection, anchored_service_with_layout, assert_page, assert_rank,
    budget, choose_rows, hex, latest, native_text_request, view_pin_count,
};

const PAIRS: usize = 10;
const WARMUPS: usize = 2;
const TIMED_PER_BLOCK: usize = 100;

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
}

struct WarmComparison {
    fixture: Fixture,
    layout: AnchoredTextLayout,
    view: ViewRef,
    packs: Arc<RawSourcePackSet>,
    expected: Option<NativeTextPathPageV1>,
}

impl WarmComparison {
    fn block(&mut self, arm: Arm, block: usize) -> TestResult<Vec<Sample>> {
        let service = match arm {
            Arm::Loose => anchored_service_with_layout(
                self.fixture.root.path(),
                &self.fixture.socket,
                self.layout,
            )?,
            Arm::Raw => Experiment::with_pack_set(
                Arc::clone(&self.packs),
                self.view,
                self.fixture.cut,
                false,
            )
            .start(&self.fixture, self.layout)?,
        };
        let guard = NativeServiceGuard::start(service);
        let samples = self.requests(block);
        let stopped = guard.stop();
        let samples = samples?;
        stopped?;
        Ok(samples)
    }

    fn requests(&mut self, block: usize) -> TestResult<Vec<Sample>> {
        let client = NativeUdsClient::new(self.fixture.socket.as_path());
        assert_eq!(latest(&self.fixture, &client)?.identity, self.view);
        let pins = view_pin_count(self.fixture.root.path(), self.view.sequence)?;
        let mut samples = Vec::with_capacity(TIMED_PER_BLOCK);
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
                client.open_read_session(ViewSelection::Exact(self.view), nonce, &budget())?;
            let query = native_text_request(CANDIDATE_QUERY, 4);
            let deadline = budget();
            let started = Instant::now();
            let result = client.search_text_path_page_in_read_session(
                &session,
                self.layout.text_spec().instance,
                query,
                None,
                &deadline,
            );
            let elapsed_ns = u64::try_from(started.elapsed().as_nanos())?;
            let _released = client.release_read_session(&session, &budget())?;
            let outcome = match result {
                Ok(page) => {
                    if let Some(expected) = self.expected.as_ref() {
                        assert_page(&page, expected)?;
                    } else {
                        assert_rank(&page.ranked)?;
                        self.expected = Some(page);
                    }
                    "ok"
                }
                Err(error) if request < WARMUPS => return Err(error.into()),
                Err(NativeUdsError::Refused(refusal)) => match refusal.code {
                    NativeIndexErrorCode::ResourceLimited => "resource_limited",
                    NativeIndexErrorCode::Cancelled => "cancelled",
                    _ => "refused",
                },
                Err(_) => "transport_or_protocol_failure",
            };
            if request >= WARMUPS {
                samples.push(Sample {
                    elapsed_ns,
                    outcome,
                });
            }
        }
        assert_eq!(
            view_pin_count(self.fixture.root.path(), self.view.sequence)?,
            pins
        );
        Ok(samples)
    }
}

#[test]
#[ignore = "W0 controlled release A/A and alternating A/B warm public SDK timing"]
fn layered_16388_public_raw_source_pack_warm_abba() -> TestResult {
    if cfg!(debug_assertions) || std::env::var_os("QIDX_DEC8_03_SOURCE_OPEN_TRACE").is_some() {
        return Err("warm comparison requires a release binary with trace collection off".into());
    }
    let fixture = Fixture::prepare()?;
    let layout = AnchoredTextLayout::SegmentedLayeredV2;
    let rows = choose_rows()?;
    let (packs, _) = fixture.pack(rows)?;
    let service = anchored_service_with_layout(fixture.root.path(), &fixture.socket, layout)?;
    let guard = NativeServiceGuard::start(service);
    let view = latest(&fixture, &NativeUdsClient::new(fixture.socket.as_path()));
    guard.stop()?;
    let view = view?.identity;
    let cut = hex(fixture.cut.input_context_digest()?.0);
    let view_digest = hex(view.digest.0);
    let mut comparison = WarmComparison {
        fixture,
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
                let samples = comparison.block(arm, block)?;
                let refused = samples.iter().any(|sample| sample.outcome != "ok");
                let record = serde_json::json!({
                    "phase": phase,
                    "pair": pair,
                    "position": position,
                    "role": role,
                    "arm": arm.name(),
                    "view_digest": view_digest,
                    "source_cut_digest": cut,
                    "pack_rows": rows,
                    "warmups": WARMUPS,
                    "samples": samples,
                });
                #[expect(
                    clippy::print_stderr,
                    reason = "emit the complete timed block for central analysis"
                )]
                {
                    eprintln!("\nq03_w0_warm_block {record}");
                }
                if refused {
                    return Err("a timed block contained a refusal or transport failure".into());
                }
                block = block.checked_add(1).ok_or("timing block number overflow")?;
            }
        }
    }
    Ok(())
}
