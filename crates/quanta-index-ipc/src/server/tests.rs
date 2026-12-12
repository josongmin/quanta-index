//! Transport server and peer-watch behavior regressions.

use super::{
    ClientIoPolicy, ConnectionCloseReason, DeadlineStream, IpcDispatcher, IpcError, IpcPlane,
    IpcServerCounters, PeerCredentials, PeerWatch, PeerWatchOutcome, RequestEnvelope,
    RequestEventStageV1, ResponseEnvelope, SocketPathIdentity, UdsServer, WatchEvent,
    WatchObserver, connect_before_deadline, connect_requires_completion_wait,
    connect_stream_before_budget, create_connect_socket, decode_response, encode_request,
    handle_connection, send_request, send_request_negotiated, send_request_observed,
    send_request_with_budget, send_request_with_budget_observed_v1, wait_for_connect,
    wait_for_stream_connect,
};
use crate::socket_access::{PRIVATE_DIRECTORY_MODE, PRIVATE_SOCKET_MODE};
use rustix::fs::{OFlags, fcntl_getfl};
use rustix::io::{Errno, FdFlags, fcntl_getfd};
#[cfg(target_os = "linux")]
use rustix::net::SocketAddrUnix;
use std::cell::Cell;
use std::io::{Read, Write};
use std::net::Shutdown;
use std::os::unix::fs::{FileTypeExt as _, MetadataExt as _, PermissionsExt as _};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use quanta_index_core::{
    DiagnosticCaptureIdV1, DiagnosticClockV1, DiagnosticContextV1, DiagnosticEmitV1,
    DiagnosticEventKindV1, DiagnosticEventSinkV1, DiagnosticHealthCodeV1,
};
use quanta_index_core::{RequestBudgetV1, RequestProviderStageV1};
use serde::de::{self, MapAccess, Visitor};
use serde::ser::SerializeStruct;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::admission::{DispatchSlots, IngressBudget, ServerAdmissionPolicy, SlotRefusal};
use crate::error::MAX_FRAME_BODY_BYTES;

type TestRes = Result<(), String>;

#[test]
fn accept_error_stops_frame_reads_and_joins_connections() {
    let wait = Duration::from_secs(2);
    let (peer, stream) = UnixStream::pair().expect("connected sockets");
    let connection = Arc::new(super::ConnectionStream::new(stream));
    let connection_ref = Arc::downgrade(&connection);
    let (worker_started_tx, worker_started_rx) = mpsc::channel();
    let (read_tx, read_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let finished = Arc::new(AtomicBool::new(false));
    let worker_finished = Arc::clone(&finished);
    let worker = thread::spawn(move || {
        assert!(connection.begin_read());
        worker_started_tx.send(()).expect("worker start signal");
        let read = (&connection.socket).read(&mut [0]);
        read_tx
            .send((read, connection.finish_read()))
            .expect("frame read result");
        release_rx.recv().expect("worker release signal");
        worker_finished.store(true, Ordering::Release);
    });
    worker_started_rx
        .recv_timeout(wait)
        .expect("worker started");

    let (returned_tx, returned_rx) = mpsc::channel();
    let joiner = thread::spawn(move || {
        let mut owned = super::OwnedConnectionThreads::new(Arc::new(AtomicBool::new(false)));
        owned.push(worker, connection_ref);
        let result = super::finish_connection_threads(
            owned,
            Err(IpcError::Io(std::io::Error::other("accept failed"))),
        );
        returned_tx
            .send((result, finished.load(Ordering::Acquire)))
            .expect("join result signal");
    });
    let read = read_rx.recv_timeout(wait);
    let before_release = returned_rx.recv_timeout(Duration::from_millis(25));
    // Release the blocked read even when the shutdown path regresses.
    drop(peer);
    release_tx.send(()).expect("release worker");
    let after_release = returned_rx.recv_timeout(wait);
    joiner.join().expect("joiner completed");
    assert!(matches!(read, Ok((Ok(0), false))));
    assert!(matches!(
        before_release,
        Err(mpsc::RecvTimeoutError::Timeout)
    ));
    assert!(matches!(
        after_release,
        Ok((Err(IpcError::Io(error)), true)) if error.to_string() == "accept failed"
    ));
}

#[test]
fn panic_unwind_waits_for_owned_connection_threads() {
    let (release_tx, release_rx) = mpsc::channel();
    let (unwinding_tx, unwinding_rx) = mpsc::channel();
    let (returned_tx, returned_rx) = mpsc::channel();
    let shutdown = Arc::new(AtomicBool::new(false));
    let observed_shutdown = Arc::clone(&shutdown);
    let worker_finished = Arc::new(AtomicBool::new(false));
    let observed_worker_finished = Arc::clone(&worker_finished);
    let joiner = thread::spawn(move || {
        let result = std::panic::catch_unwind(|| {
            let mut owned = super::OwnedConnectionThreads::new(shutdown);
            owned.push(
                thread::spawn(move || {
                    release_rx.recv().expect("worker release");
                    worker_finished.store(true, Ordering::Release);
                }),
                std::sync::Weak::new(),
            );
            unwinding_tx.send(()).expect("unwind signal");
            panic!("scripted accept-loop panic");
        });
        returned_tx.send(result.is_err()).expect("unwind result");
    });
    unwinding_rx.recv().expect("unwind started");
    let before_release = returned_rx.recv_timeout(Duration::from_millis(25));
    release_tx.send(()).expect("release worker");
    let after_release = returned_rx.recv_timeout(Duration::from_secs(2));
    joiner.join().expect("unwind observer finished");
    assert!(matches!(
        before_release,
        Err(mpsc::RecvTimeoutError::Timeout)
    ));
    assert!(matches!(after_release, Ok(true)));
    assert!(observed_shutdown.load(Ordering::Acquire));
    assert!(observed_worker_finished.load(Ordering::Acquire));
}

#[derive(Debug)]
struct TraceTestClock;

impl DiagnosticClockV1 for TraceTestClock {
    fn now_ns(&self) -> u64 {
        42
    }
}

#[derive(Debug, Default)]
struct TraceTestSink(std::sync::Mutex<Vec<DiagnosticEmitV1>>);

impl DiagnosticEventSinkV1 for TraceTestSink {
    fn try_emit(&self, event: DiagnosticEmitV1) -> bool {
        self.0.lock().expect("test trace sink").push(event);
        true
    }
}

#[derive(Debug)]
struct DroppingTraceSink;

impl DiagnosticEventSinkV1 for DroppingTraceSink {
    fn try_emit(&self, _event: DiagnosticEmitV1) -> bool {
        false
    }
}

#[derive(Debug)]
struct QueueWaitSignalSink {
    entered: mpsc::Sender<()>,
    resume: Option<std::sync::Mutex<mpsc::Receiver<()>>>,
}

impl DiagnosticEventSinkV1 for QueueWaitSignalSink {
    fn try_emit(&self, event: DiagnosticEmitV1) -> bool {
        if matches!(
            event.kind,
            DiagnosticEventKindV1::SpanBegin {
                stage: quanta_index_core::DiagnosticStageV1::QueueWait,
                ..
            }
        ) {
            let _signalled = self.entered.send(());
            if let Some(resume) = &self.resume {
                return resume
                    .lock()
                    .expect("test queue gate")
                    .recv_timeout(Duration::from_secs(5))
                    .is_ok();
            }
        }
        true
    }
}

#[test]
fn diagnostic_sink_rejection_does_not_reject_a_validated_request() {
    let capture = DiagnosticContextV1::new(
        DiagnosticCaptureIdV1([1; 16]),
        Arc::new(TraceTestClock),
        Arc::new(DroppingTraceSink),
    );
    let counters = test_counters();
    let mut scope = super::RequestEventScope::new(
        &counters,
        std::num::NonZeroU64::new(1).expect("request ID"),
        IpcPlane::Query,
        1,
        Some(&capture),
        quanta_index_contract::DiagnosticAttemptFieldV1::Absent,
    );
    assert!(scope.diagnostic_context().is_some());
    scope.finish(RequestEventStageV1::ResponseWritten);
}

#[test]
fn request_id_reuse_gets_distinct_roots_and_malformed_attempts_are_unlinked() {
    let sink = Arc::new(TraceTestSink::default());
    let capture = DiagnosticContextV1::new(
        DiagnosticCaptureIdV1([7; 16]),
        Arc::new(TraceTestClock),
        sink.clone(),
    );
    let request_id = std::num::NonZeroU64::new(9).expect("nonzero request ID");
    let counters = test_counters();
    let token = quanta_index_contract::DiagnosticAttemptTokenV1::new(
        [8; 16],
        std::num::NonZeroU64::new(3).expect("nonzero span ID"),
    );
    let mut linked = super::RequestEventScope::new(
        &counters,
        request_id,
        IpcPlane::Query,
        1,
        Some(&capture),
        quanta_index_contract::DiagnosticAttemptFieldV1::Linked(token),
    );
    linked.finish(RequestEventStageV1::ResponseWritten);
    let mut invalid = super::RequestEventScope::new(
        &counters,
        request_id,
        IpcPlane::Query,
        2,
        Some(&capture),
        quanta_index_contract::DiagnosticAttemptFieldV1::Invalid,
    );
    invalid.finish(RequestEventStageV1::ResponseWritten);
    let mut duplicate = super::RequestEventScope::new(
        &counters,
        request_id,
        IpcPlane::Query,
        3,
        Some(&capture),
        quanta_index_contract::DiagnosticAttemptFieldV1::Duplicate,
    );
    duplicate.finish(RequestEventStageV1::ResponseWritten);
    let events = sink.0.lock().expect("test trace sink").clone();
    let roots: Vec<_> = events
        .iter()
        .filter_map(|event| {
            if let DiagnosticEventKindV1::SpanBegin {
                span_id,
                root_kind: Some(_),
                ..
            } = event.kind
            {
                Some(span_id)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(roots.len(), 3);
    assert_ne!(
        *roots.first().expect("request root"),
        *roots.get(1).expect("request root")
    );
    assert_ne!(
        *roots.get(1).expect("request root"),
        *roots.get(2).expect("request root")
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(
                event.kind,
                DiagnosticEventKindV1::RequestIdentity { request_id: 9, .. }
            ))
            .count(),
        3
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event.kind, DiagnosticEventKindV1::Link { .. }))
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(
                event.kind,
                DiagnosticEventKindV1::Counter {
                    key: quanta_index_core::DiagnosticCounterV1::InvalidAttemptTokens,
                    value: 1,
                    ..
                }
            ))
            .count(),
        2
    );
    for code in [
        DiagnosticHealthCodeV1::InvalidAttemptToken,
        DiagnosticHealthCodeV1::DuplicateAttemptToken,
    ] {
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event.kind, DiagnosticEventKindV1::Health { code: observed } if observed == code))
                .count(),
            1,
            "missing health {code:?}"
        );
    }
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(
                event.kind,
                DiagnosticEventKindV1::Health {
                    code: DiagnosticHealthCodeV1::UnlinkedAttempt
                }
            ))
            .count(),
        2
    );
}

fn test_counters() -> Arc<IpcServerCounters> {
    Arc::new(IpcServerCounters::for_plane("test"))
}

fn test_slots() -> DispatchSlots {
    DispatchSlots::for_policy(ServerAdmissionPolicy::DEFAULT)
}

fn test_policy() -> ServerAdmissionPolicy {
    ServerAdmissionPolicy::DEFAULT
}

#[test]
fn diagnostic_preface_selects_linked_request_only_for_active_matching_capture() {
    (|| -> TestRes {
        for (active_capture, expected_payload) in [
            (Some([7; 16]), 13_u64),
            (None, 4_u64),
            (Some([8; 16]), 4_u64),
        ] {
            let dir = private_tempdir()?;
            let socket = dir.path().join("diagnostic-preface.sock");
            let listener = UnixListener::bind(&socket).map_err(|error| error.to_string())?;
            let counters = test_counters();
            let server_counters = Arc::clone(&counters);
            let trace_sink = Arc::new(TraceTestSink::default());
            let server_sink = Arc::clone(&trace_sink);
            let server = thread::spawn(move || -> TestRes {
                let capture = active_capture.map(|id| {
                    DiagnosticContextV1::new(
                        DiagnosticCaptureIdV1(id),
                        Arc::new(TraceTestClock),
                        server_sink,
                    )
                });
                let (stream, _) = listener.accept().map_err(|error| error.to_string())?;
                let policy = test_policy();
                let reason = super::handle_connection_traced::<
                    TestRequestEnvelope,
                    u64,
                    TestResponseEnvelope,
                    u64,
                    TestDispatcher,
                >(
                    &super::ConnectionStream::new(stream),
                    &TestDispatcher,
                    &DispatchSlots::for_policy(policy),
                    policy,
                    IpcPlane::Query,
                    PeerCredentials {
                        uid: 1000,
                        gid: 1000,
                        pid: None,
                    },
                    1000,
                    1,
                    &AtomicBool::new(false),
                    &server_counters,
                    capture.as_ref(),
                );
                if !matches!(reason, ConnectionCloseReason::PeerClosed) {
                    return Err(format!("unexpected close reason: {reason:?}"));
                }
                Ok(())
            });
            let response: TestResponseEnvelope = send_request_negotiated(
                &socket,
                &test_request(23, 4),
                &test_request(23, 13),
                [7; 16],
                ClientIoPolicy::default(),
            )
            .map_err(|error| error.to_string())?;
            server
                .join()
                .map_err(|_panic| "server panicked".to_string())??;
            assert_eq!(response.payload, expected_payload + 1);
            assert_eq!(counters.snapshot().requests_dispatched, 1);
            let events = counters
                .recent_request_events_v1()
                .map_err(|error| error.to_string())?;
            assert!(events.iter().all(|event| event.request_id.get() == 23));
            assert_eq!(
                events
                    .iter()
                    .filter(|event| event.stage == RequestEventStageV1::Validated)
                    .count(),
                1
            );
            assert!(matches!(events.last(), Some(event) if event.stage == RequestEventStageV1::ResponseWritten));
            let identities = trace_sink
                .0
                .lock()
                .expect("test sink")
                .iter()
                .filter(|event| matches!(event.kind, DiagnosticEventKindV1::RequestIdentity { .. }))
                .count();
            assert_eq!(identities, usize::from(active_capture.is_some()));
        }
        Ok(())
    })()
    .expect("diagnostic transport contract");
}

#[test]
fn old_peer_preface_rejection_reconnects_plain_request_under_one_deadline() {
    (|| -> TestRes {
        let dir = private_tempdir()?;
        let socket = dir.path().join("old-peer.sock");
        let listener = UnixListener::bind(&socket).map_err(|error| error.to_string())?;
        let server = thread::spawn(move || -> TestRes {
            let (mut probe, _) = listener.accept().map_err(|error| error.to_string())?;
            let mut magic = [0_u8; 8];
            probe
                .read_exact(&mut magic)
                .map_err(|error| error.to_string())?;
            assert_eq!(magic, crate::codec::DIAGNOSTIC_PREFACE_MAGIC);
            drop(probe);
            let (mut request_stream, _) = listener.accept().map_err(|error| error.to_string())?;
            let request: TestRequestEnvelope =
                super::decode_request(&mut request_stream).map_err(|error| error.to_string())?;
            assert_eq!(request, test_request(31, 5));
            request_stream
                .write_all(
                    &super::encode_response(&TestResponseEnvelope {
                        request_id: 31,
                        payload: 6,
                    })
                    .map_err(|error| error.to_string())?,
                )
                .map_err(|error| error.to_string())?;
            Ok(())
        });
        let deadline = Instant::now() + Duration::from_secs(2);
        let policy =
            ClientIoPolicy::try_with_deadline(deadline).map_err(|error| error.to_string())?;
        let response: TestResponseEnvelope = send_request_negotiated(
            &socket,
            &test_request(31, 5),
            &test_request(31, 99),
            [7; 16],
            policy,
        )
        .map_err(|error| error.to_string())?;
        server
            .join()
            .map_err(|_panic| "server panicked".to_string())??;
        assert_eq!(response.payload, 6);
        Ok(())
    })()
    .expect("diagnostic transport contract");
}

#[test]
fn stalled_old_peer_preface_preserves_plain_request_deadline() {
    (|| -> TestRes {
        struct LinkedRequestEnvelope {
            request_id: u64,
            payload: u64,
            diagnostic_attempt: u64,
        }

        impl Serialize for LinkedRequestEnvelope {
            fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
            where
                S: serde::Serializer,
            {
                use serde::ser::SerializeStruct as _;
                let mut fields = serializer.serialize_struct("LinkedRequestEnvelope", 3)?;
                fields.serialize_field("request_id", &self.request_id)?;
                fields.serialize_field("payload", &self.payload)?;
                fields.serialize_field("diagnostic_attempt", &self.diagnostic_attempt)?;
                fields.end()
            }
        }

        let dir = private_tempdir()?;
        let socket = dir.path().join("stalled-old-peer.sock");
        let listener = UnixListener::bind(&socket).map_err(|error| error.to_string())?;
        listener
            .set_nonblocking(true)
            .map_err(|error| error.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(2);
        let policy =
            ClientIoPolicy::try_with_deadline(deadline).map_err(|error| error.to_string())?;
        let server = thread::spawn(move || -> TestRes {
            let accept_before_deadline = || -> Result<UnixStream, String> {
                loop {
                    match listener.accept() {
                        Ok((stream, _)) => return Ok(stream),
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            if Instant::now() >= deadline {
                                return Err("connection did not arrive before deadline".into());
                            }
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => return Err(error.to_string()),
                    }
                }
            };
            let mut probe = accept_before_deadline()?;
            probe
                .set_nonblocking(false)
                .map_err(|error| error.to_string())?;
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or("preface connection arrived after deadline")?;
            probe
                .set_read_timeout(Some(remaining))
                .map_err(|error| error.to_string())?;
            let mut preface = [0_u8; 24];
            probe
                .read_exact(&mut preface)
                .map_err(|error| error.to_string())?;
            assert_eq!(preface, crate::codec::diagnostic_preface([7; 16]));

            // Keep the preface socket open without an ack or EOF. The client must
            // establish a second connection while its original deadline remains.
            let mut request_stream = accept_before_deadline()?;
            request_stream
                .set_nonblocking(false)
                .map_err(|error| error.to_string())?;
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or("fallback connection arrived after deadline")?;
            request_stream
                .set_read_timeout(Some(remaining))
                .map_err(|error| error.to_string())?;
            let request: TestRequestEnvelope =
                super::decode_request(&mut request_stream).map_err(|error| error.to_string())?;
            assert_eq!(request, test_request(31, 5));
            if Instant::now() >= deadline {
                return Err("plain request was sent after its original deadline".into());
            }
            // TestRequestEnvelope rejects unknown fields, including the linked
            // envelope's diagnostic_attempt. Successful decoding proves absence.
            request_stream
                .write_all(
                    &super::encode_response(&TestResponseEnvelope {
                        request_id: 31,
                        payload: 6,
                    })
                    .map_err(|error| error.to_string())?,
                )
                .map_err(|error| error.to_string())?;
            drop(probe);
            Ok(())
        });
        let response: TestResponseEnvelope = send_request_negotiated(
            &socket,
            &test_request(31, 5),
            &LinkedRequestEnvelope {
                request_id: 31,
                payload: 99,
                diagnostic_attempt: 7,
            },
            [7; 16],
            policy,
        )
        .map_err(|error| error.to_string())?;
        server
            .join()
            .map_err(|_panic| "server panicked".to_string())??;
        assert_eq!(response.payload, 6);
        Ok(())
    })()
    .expect("diagnostic transport contract");
}

#[test]
fn ingress_reader_rejects_an_elapsed_request_deadline() {
    let (mut stream, mut peer) = UnixStream::pair().expect("socket pair");
    peer.write_all(&[7]).expect("available input");
    let mut reader = super::IngressDeadlineReader {
        stream: &mut stream,
        deadline: Instant::now()
            .checked_sub(Duration::from_millis(1))
            .expect("current instant has a preceding millisecond"),
        saw_frame_bytes: false,
        first_read: true,
    };
    let error = reader.read(&mut [0]).expect_err("deadline precedes input");
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
}

#[test]
fn ingress_reader_uses_existing_first_timeout_and_tightens_fragment_timeout() {
    fn expect_timeout(
        socket_timeout: Duration,
        deadline_after: Duration,
        first_read: bool,
    ) -> TestRes {
        let (mut stream, peer) = UnixStream::pair().map_err(|err| err.to_string())?;
        stream
            .set_read_timeout(Some(socket_timeout))
            .map_err(|err| err.to_string())?;
        let (release_tx, release_rx) = mpsc::channel();
        let hold_peer = thread::spawn(move || {
            let _released = release_rx.recv_timeout(Duration::from_secs(5));
            drop(peer);
        });
        let mut reader = super::IngressDeadlineReader {
            stream: &mut stream,
            deadline: Instant::now() + deadline_after,
            saw_frame_bytes: !first_read,
            first_read,
        };
        let observed = reader.read(&mut [0_u8; 1]);
        let _released = release_tx.send(());
        hold_peer
            .join()
            .map_err(|panic| format!("peer hold thread panicked: {panic:?}"))?;
        if matches!(
            &observed,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                )
        ) {
            Ok(())
        } else {
            Err(format!(
                "read must time out before peer closes (socket={socket_timeout:?}, deadline={deadline_after:?}, first={first_read}): {observed:?}"
            ))
        }
    }

    let result = expect_timeout(Duration::from_millis(50), Duration::from_secs(30), true)
        .and_then(|()| expect_timeout(Duration::from_secs(30), Duration::from_millis(50), false));
    assert_test_ok(&result);
}

/// Failure-containment bound for watch-event waits: the test fails
/// instead of hanging when the watch never reports.
const WATCH_EVENT_BOUND: Duration = Duration::from_secs(30);

fn expect_watch_event(received: &mpsc::Receiver<WatchEvent>, expected: WatchEvent) -> TestRes {
    let observed = received
        .recv_timeout(WATCH_EVENT_BOUND)
        .map_err(|err| format!("test must observe watch {expected:?} before the bound: {err}"))?;
    if observed != expected {
        return Err(format!(
            "expected watch {expected:?}, observed {observed:?}"
        ));
    }
    Ok(())
}

struct ByteStringRequest(Vec<u8>);

impl Serialize for ByteStringRequest {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_bytes(&self.0)
    }
}

#[test]
fn client_read_timeout_closes_silent_peer_with_typed_error() -> TestRes {
    let dir = private_tempdir()?;
    let socket = dir.path().join("silent-peer.sock");
    let listener = UnixListener::bind(&socket).map_err(|error| error.to_string())?;
    let (release_tx, release_rx) = mpsc::channel();
    let server = thread::spawn(move || -> TestRes {
        let (_stream, _address) = listener.accept().map_err(|error| error.to_string())?;
        release_rx.recv().map_err(|error| error.to_string())?;
        Ok(())
    });

    let timeout = Duration::from_millis(25);
    let policy = ClientIoPolicy::try_new(timeout).map_err(|error| error.to_string())?;
    let result = send_request::<_, TestResponseEnvelope>(
        &socket,
        &TestRequestEnvelope {
            request_id: 1,
            payload: 7,
        },
        policy,
    );
    release_tx.send(()).map_err(|error| error.to_string())?;
    let server_result = server
        .join()
        .map_err(|_panic_payload| "server panicked".to_string())?;
    server_result?;
    if !matches!(
        result,
        Err(IpcError::Timeout {
            operation: super::IpcIoOperation::Read,
            timeout: observed,
        }) if observed == timeout
    ) {
        return Err(format!("expected typed read timeout, got {result:?}"));
    }
    Ok(())
}

#[test]
fn observed_client_request_preserves_wire_result_and_nested_read_clock() -> TestRes {
    let dir = private_tempdir()?;
    let socket = dir.path().join("observed-client.sock");
    let listener = UnixListener::bind(&socket).map_err(|error| error.to_string())?;
    let (status_tx, status_rx) = mpsc::channel();
    let server = thread::spawn(move || -> TestRes {
        for _ in 0..3 {
            let result = (|| -> TestRes {
                let (mut stream, _address) =
                    listener.accept().map_err(|error| error.to_string())?;
                let request: TestRequestEnvelope =
                    super::decode_request(&mut stream).map_err(|error| error.to_string())?;
                if request
                    != (TestRequestEnvelope {
                        request_id: 17,
                        payload: 23,
                    })
                {
                    return Err(format!("request changed under observation: {request:?}"));
                }
                let frame = super::encode_response(&TestResponseEnvelope {
                    request_id: 17,
                    payload: 24,
                })
                .map_err(|error| error.to_string())?;
                stream
                    .write_all(&frame)
                    .map_err(|error| error.to_string())?;
                Ok(())
            })();
            status_tx
                .send(result.clone())
                .map_err(|error| error.to_string())?;
            result?;
        }
        Ok(())
    });
    let request = TestRequestEnvelope {
        request_id: 17,
        payload: 23,
    };
    let policy =
        ClientIoPolicy::try_new(Duration::from_secs(2)).map_err(|error| error.to_string())?;
    let plain_result = send_request(&socket, &request, policy);
    status_rx
        .recv_timeout(Duration::from_secs(2))
        .map_err(|error| format!("plain server did not finish: {error}"))??;
    let plain: TestResponseEnvelope =
        plain_result.map_err(|error| format!("plain IPC request failed: {error}"))?;
    let observed_result = send_request_observed(&socket, &request, policy);
    status_rx
        .recv_timeout(Duration::from_secs(2))
        .map_err(|error| format!("observed server did not finish: {error}"))??;
    let (observed, timing): (TestResponseEnvelope, _) =
        observed_result.map_err(|error| format!("observed IPC request failed: {error}"))?;
    let budgeted_result = send_request_with_budget_observed_v1(
        &socket,
        &request,
        &RequestBudgetV1::for_duration(Duration::from_secs(2)),
        None,
    );
    status_rx
        .recv_timeout(Duration::from_secs(2))
        .map_err(|error| format!("budgeted observed server did not finish: {error}"))??;
    let (budgeted, budgeted_timing): (TestResponseEnvelope, _) = budgeted_result
        .map_err(|error| format!("budgeted observed IPC request failed: {error}"))?;
    server
        .join()
        .map_err(|_panic_payload| "server panicked".to_string())??;
    if plain
        != (TestResponseEnvelope {
            request_id: 17,
            payload: 24,
        })
        || observed != plain
        || budgeted != plain
    {
        return Err(format!(
            "observed response changed: {plain:?} vs {observed:?}"
        ));
    }
    let disjoint = timing
        .encode
        .checked_add(timing.connect)
        .and_then(|value| value.checked_add(timing.write))
        .and_then(|value| value.checked_add(timing.decode_call))
        .ok_or_else(|| "client timing children overflowed".to_string())?;
    if timing.read_io > timing.decode_call || disjoint > timing.total {
        return Err(format!("client timing hierarchy is invalid: {timing:?}"));
    }
    if budgeted_timing.read_io > budgeted_timing.decode_call
        || budgeted_timing.decode_call > budgeted_timing.total
    {
        return Err(format!(
            "budgeted client timing hierarchy is invalid: {budgeted_timing:?}"
        ));
    }
    Ok(())
}

#[test]
fn budgeted_observed_client_respects_original_preconnect_cancellation() -> TestRes {
    let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
    budget.cancel_handle().cancel();
    let result = send_request_with_budget_observed_v1::<_, TestResponseEnvelope>(
        Path::new("/path/that/must/not/be-connected.sock"),
        &TestRequestEnvelope {
            request_id: 17,
            payload: 23,
        },
        &budget,
        None,
    );
    if !matches!(&result, Err(IpcError::Io(error)) if error.kind() == std::io::ErrorKind::Other) {
        return Err(format!(
            "original cancellation did not gate observed IPC: {result:?}"
        ));
    }
    Ok(())
}

#[test]
fn observed_client_request_rejects_truncated_frame_after_peer_close() -> TestRes {
    let dir = private_tempdir()?;
    let socket = dir.path().join("observed-truncated.sock");
    let listener = UnixListener::bind(&socket).map_err(|error| error.to_string())?;
    let server = thread::spawn(move || -> TestRes {
        let (mut stream, _address) = listener.accept().map_err(|error| error.to_string())?;
        let request: TestRequestEnvelope =
            super::decode_request(&mut stream).map_err(|error| error.to_string())?;
        if request.request_id != 18 || request.payload != 23 {
            return Err(format!("truncated fixture request changed: {request:?}"));
        }
        let frame = super::encode_response(&TestResponseEnvelope {
            request_id: 18,
            payload: 24,
        })
        .map_err(|error| error.to_string())?;
        if frame.len() < 2 {
            return Err("encoded response is too short to truncate".to_string());
        }
        let (_last_byte, truncated) = frame.split_last().ok_or("response frame is empty")?;
        stream
            .write_all(truncated)
            .map_err(|error| error.to_string())?;
        Ok(())
    });
    let policy =
        ClientIoPolicy::try_new(Duration::from_secs(2)).map_err(|error| error.to_string())?;
    let observed = send_request_observed::<_, TestResponseEnvelope>(
        &socket,
        &TestRequestEnvelope {
            request_id: 18,
            payload: 23,
        },
        policy,
    );
    server
        .join()
        .map_err(|_panic_payload| "server panicked".to_string())??;
    if !matches!(observed, Err(IpcError::Truncated)) {
        return Err(format!("truncated frame was not rejected: {observed:?}"));
    }
    Ok(())
}

#[test]
fn observed_client_request_preserves_expired_deadline_refusal() -> TestRes {
    let deadline = Instant::now()
        .checked_add(Duration::from_millis(1))
        .ok_or_else(|| "deadline overflow".to_string())?;
    let policy = ClientIoPolicy::try_with_deadline(deadline).map_err(|error| error.to_string())?;
    thread::sleep(Duration::from_millis(2));
    let result = send_request_observed::<_, TestResponseEnvelope>(
        Path::new("/path/that/must/not/be-connected.sock"),
        &TestRequestEnvelope {
            request_id: 17,
            payload: 23,
        },
        policy,
    );
    if !matches!(result, Err(IpcError::ClientIoDeadlineElapsed)) {
        return Err(format!("observed deadline refusal changed: {result:?}"));
    }
    Ok(())
}

#[test]
fn absolute_client_deadline_does_not_restart_at_send_boundary() -> TestRes {
    let deadline = std::time::Instant::now() + Duration::from_millis(20);
    let policy = ClientIoPolicy::try_with_deadline(deadline).map_err(|error| error.to_string())?;
    thread::sleep(Duration::from_millis(30));

    let result = send_request::<_, TestResponseEnvelope>(
        std::path::Path::new("/path/that/must/not/be-connected.sock"),
        &TestRequestEnvelope {
            request_id: 99,
            payload: 7,
        },
        policy,
    );

    if !matches!(result, Err(IpcError::ClientIoDeadlineElapsed)) {
        return Err(format!(
            "elapsed absolute deadline must fail before socket connect, got {result:?}"
        ));
    }
    Ok(())
}

#[test]
fn connect_readiness_wait_obeys_absolute_deadline() -> TestRes {
    let (mut writer, _reader) = UnixStream::pair().map_err(|error| error.to_string())?;
    writer
        .set_nonblocking(true)
        .map_err(|error| error.to_string())?;
    let payload = vec![0x5a_u8; 64 * 1024];
    loop {
        match writer.write(&payload) {
            Ok(0) => return Err("socket send buffer closed while filling".to_string()),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(error) => return Err(error.to_string()),
        }
    }

    let socket = std::os::fd::OwnedFd::from(writer);
    let deadline = Instant::now() + Duration::from_millis(25);
    let started = Instant::now();
    let error = match wait_for_connect(&socket, deadline) {
        Ok(()) => return Err("saturated socket unexpectedly became writable".to_string()),
        Err(error) => error,
    };
    if error.kind() != std::io::ErrorKind::TimedOut {
        return Err(format!("expected connect readiness timeout, got {error}"));
    }
    if started.elapsed() > Duration::from_secs(1) {
        return Err("connect readiness exceeded its absolute deadline bound".to_string());
    }
    let request_budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
    let cancel = request_budget.cancel_handle();
    let canceller = thread::spawn(move || {
        thread::sleep(Duration::from_millis(5));
        cancel.cancel();
    });
    let cancellation_started = Instant::now();
    let outcome = wait_for_stream_connect(&socket, &request_budget, || {
        super::check_stream_budget(&request_budget)
    });
    canceller
        .join()
        .map_err(|panic| format!("connect canceller panicked: {panic:?}"))?;
    if !matches!(outcome, Err(error) if error.kind() == std::io::ErrorKind::Other) {
        return Err("stream completion poll ignored the original cancellation".into());
    }
    if cancellation_started.elapsed() >= Duration::from_secs(1) {
        return Err("stream completion poll waited for the request deadline".into());
    }
    Ok(())
}

#[test]
fn connect_socket_preserves_descriptor_and_blocking_invariants() -> TestRes {
    let socket = create_connect_socket().map_err(|error| error.to_string())?;
    let descriptor_flags = fcntl_getfd(&socket).map_err(|error| error.to_string())?;
    if !descriptor_flags.contains(FdFlags::CLOEXEC) {
        return Err("connect socket must be close-on-exec".to_string());
    }
    let status_flags = fcntl_getfl(&socket).map_err(|error| error.to_string())?;
    if !status_flags.contains(OFlags::NONBLOCK) {
        return Err("connect socket must start nonblocking".to_string());
    }
    #[cfg(any(
        target_vendor = "apple",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "netbsd",
    ))]
    if !rustix::net::sockopt::socket_nosigpipe(&socket).map_err(|error| error.to_string())? {
        return Err("connect socket must suppress SIGPIPE".to_string());
    }
    drop(socket);

    let dir = private_tempdir()?;
    let socket_path = dir.path().join("descriptor-state.sock");
    let _listener = UnixListener::bind(&socket_path).map_err(|error| error.to_string())?;
    let stream = connect_before_deadline(&socket_path, Instant::now() + Duration::from_secs(1))
        .map_err(|error| error.to_string())?;
    let connected_flags = fcntl_getfl(&stream).map_err(|error| error.to_string())?;
    if connected_flags.contains(OFlags::NONBLOCK) {
        return Err("connected client stream must return to blocking mode".to_string());
    }
    let live_budget = RequestBudgetV1::for_duration(Duration::from_secs(1));
    let stream = connect_stream_before_budget(&socket_path, &live_budget, false)
        .map_err(|error| error.to_string())?;
    if fcntl_getfl(&stream)
        .map_err(|error| error.to_string())?
        .contains(OFlags::NONBLOCK)
    {
        return Err("budgeted stream connect did not restore blocking I/O".into());
    }
    Ok(())
}

#[test]
fn cancelled_stream_read_and_write_escape_codec_retry() -> TestRes {
    let (reader, _writer) = UnixStream::pair().map_err(|error| error.to_string())?;
    let read_budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
    let mut reader = DeadlineStream::new(reader, read_budget.deadline());
    reader.budget = Some(read_budget.clone());
    let cancel = read_budget.cancel_handle();
    let canceller = thread::spawn(move || {
        thread::sleep(Duration::from_millis(5));
        cancel.cancel();
    });
    let mut byte = [0_u8; 1];
    let read_started = Instant::now();
    let read = reader.read_exact(&mut byte);
    canceller
        .join()
        .map_err(|panic| format!("read canceller panicked: {panic:?}"))?;
    if !matches!(read, Err(error) if error.kind() == std::io::ErrorKind::Other) {
        return Err("cancelled read was retried as Interrupted or timed out".into());
    }
    if read_started.elapsed() >= Duration::from_secs(1) {
        return Err("cancelled read waited for the request deadline".into());
    }

    let (mut writer, _reader) = UnixStream::pair().map_err(|error| error.to_string())?;
    writer
        .set_nonblocking(true)
        .map_err(|error| error.to_string())?;
    let payload = vec![0x5a_u8; 64 * 1024];
    loop {
        match writer.write(&payload) {
            Ok(0) => return Err("socket send buffer closed while filling".into()),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(error) => return Err(error.to_string()),
        }
    }
    writer
        .set_nonblocking(false)
        .map_err(|error| error.to_string())?;
    let write_budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
    let mut writer = DeadlineStream::new(writer, write_budget.deadline());
    writer.budget = Some(write_budget.clone());
    let cancel = write_budget.cancel_handle();
    let canceller = thread::spawn(move || {
        thread::sleep(Duration::from_millis(5));
        cancel.cancel();
    });
    let write_started = Instant::now();
    let written = writer.write_all(&[1]);
    canceller
        .join()
        .map_err(|panic| format!("write canceller panicked: {panic:?}"))?;
    if !matches!(written, Err(error) if error.kind() == std::io::ErrorKind::Other) {
        return Err("stalled stream write ignored original cancellation".into());
    }
    if write_started.elapsed() >= Duration::from_secs(1) {
        return Err("cancelled write waited for the request deadline".into());
    }
    Ok(())
}

#[test]
fn one_shot_original_cancel_interrupts_held_header_and_payload() -> TestRes {
    for payload_wait in [false, true] {
        let dir = private_tempdir()?;
        let socket = dir.path().join("held-one-shot.sock");
        let listener = UnixListener::bind(&socket).map_err(|error| error.to_string())?;
        let (sent_tx, sent_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let peer = thread::spawn(move || -> TestRes {
            let (mut stream, _) = listener.accept().map_err(|error| error.to_string())?;
            let request: TestRequestEnvelope =
                super::decode_request(&mut stream).map_err(|error| error.to_string())?;
            if request.request_id != 91 || request.payload != 23 {
                return Err("one-shot fixture request changed".into());
            }
            let frame = super::encode_response(&TestResponseEnvelope {
                request_id: 91,
                payload: 24,
            })
            .map_err(|error| error.to_string())?;
            let prefix = if payload_wait {
                frame.len().checked_sub(1).ok_or("empty response frame")?
            } else {
                1
            };
            stream
                .write_all(frame.get(..prefix).ok_or("invalid response prefix")?)
                .map_err(|error| error.to_string())?;
            sent_tx.send(()).map_err(|error| error.to_string())?;
            let _released = release_rx.recv_timeout(Duration::from_secs(2));
            Ok(())
        });
        let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
        let client_budget = budget.clone();
        let client_socket = socket.clone();
        let (result_tx, result_rx) = mpsc::channel();
        let client = thread::spawn(move || {
            let result = send_request_with_budget::<_, TestResponseEnvelope>(
                &client_socket,
                &TestRequestEnvelope {
                    request_id: 91,
                    payload: 23,
                },
                &client_budget,
            );
            let _sent = result_tx.send(result);
        });
        sent_rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|error| error.to_string())?;
        let started = Instant::now();
        budget.cancel_handle().cancel();
        let observed = result_rx.recv_timeout(Duration::from_secs(1));
        let elapsed = started.elapsed();
        let _released = release_tx.send(());
        let client_join = client.join();
        let peer_join = peer.join();
        client_join.map_err(|panic| format!("client panicked: {panic:?}"))?;
        peer_join.map_err(|panic| format!("peer panicked: {panic:?}"))??;
        let result = observed.map_err(|error| format!("one-shot cancellation ignored: {error}"))?;
        if !matches!(&result, Err(IpcError::Io(error)) if error.kind() == std::io::ErrorKind::Other)
            || elapsed >= Duration::from_secs(1)
        {
            return Err(format!(
                "held one-shot frame escaped cancellation: {result:?}"
            ));
        }
    }
    Ok(())
}

thread_local! {
    static CANCEL_AFTER_DECODE: std::cell::RefCell<Option<quanta_index_core::CancelHandleV1>> =
        const { std::cell::RefCell::new(None) };
}

#[derive(Debug)]
struct CancelAfterDecode;

impl<'de> Deserialize<'de> for CancelAfterDecode {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let response = TestResponseEnvelope::deserialize(deserializer)?;
        if response.request_id != 92 || response.payload != 24 {
            return Err(de::Error::custom("one-shot response fixture changed"));
        }
        CANCEL_AFTER_DECODE.with(|slot| {
            if let Some(handle) = slot.borrow_mut().take() {
                handle.cancel();
            }
        });
        Ok(Self)
    }
}

#[test]
fn one_shot_cannot_return_success_after_fully_decoded_cancelled_reply() -> TestRes {
    let dir = private_tempdir()?;
    let socket = dir.path().join("decoded-one-shot.sock");
    let listener = UnixListener::bind(&socket).map_err(|error| error.to_string())?;
    let peer = thread::spawn(move || -> TestRes {
        let (mut stream, _) = listener.accept().map_err(|error| error.to_string())?;
        let request: TestRequestEnvelope =
            super::decode_request(&mut stream).map_err(|error| error.to_string())?;
        if request.request_id != 92 || request.payload != 23 {
            return Err("decoded fixture request changed".into());
        }
        let frame = super::encode_response(&TestResponseEnvelope {
            request_id: 92,
            payload: 24,
        })
        .map_err(|error| error.to_string())?;
        stream
            .write_all(&frame)
            .map_err(|error| error.to_string())?;
        Ok(())
    });
    let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
    CANCEL_AFTER_DECODE.with(|slot| {
        let _prior = slot.borrow_mut().replace(budget.cancel_handle());
    });
    let result = send_request_with_budget::<_, CancelAfterDecode>(
        &socket,
        &TestRequestEnvelope {
            request_id: 92,
            payload: 23,
        },
        &budget,
    );
    let hook_unused = CANCEL_AFTER_DECODE.with(|slot| slot.borrow_mut().take().is_some());
    peer.join()
        .map_err(|panic| format!("peer panicked: {panic:?}"))??;
    if hook_unused || !budget.is_cancelled() {
        return Err("full reply did not reach the decoder cancellation point".into());
    }
    if !matches!(&result, Err(IpcError::Io(error)) if error.kind() == std::io::ErrorKind::Other) {
        return Err(format!(
            "cancelled fully decoded reply became success: {result:?}"
        ));
    }
    Ok(())
}

#[test]
fn interrupted_connect_enters_completion_wait_contract() {
    assert!(connect_requires_completion_wait(Errno::INTR));
}

/// A tempdir at exactly the private directory mode: `tempfile` creates
/// under the umask, and the server refuses a wider existing directory.
fn private_tempdir() -> Result<tempfile::TempDir, String> {
    let dir = tempfile::tempdir().map_err(|error| error.to_string())?;
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700))
        .map_err(|error| error.to_string())?;
    Ok(dir)
}

fn typed_bind_error(result: Result<UdsServer, IpcError>) -> Result<IpcError, String> {
    match result {
        Ok(_server) => Err("bind must be refused".to_string()),
        Err(error) => Ok(error),
    }
}

fn mode_of(path: &Path) -> Result<u32, String> {
    Ok(std::fs::symlink_metadata(path)
        .map_err(|error| error.to_string())?
        .mode()
        & 0o7777)
}

#[cfg(target_os = "linux")]
#[test]
fn long_socket_path_preserves_the_bound_inode_and_both_client_deadlines() -> TestRes {
    let temp = tempfile::tempdir().map_err(|error| error.to_string())?;
    let parent = temp.path().join("x".repeat(160));
    let path = parent.join("control.sock");
    if SocketAddrUnix::new(&path).is_ok() {
        return Err("fixture socket fits a direct Unix address".into());
    }
    let server = UdsServer::bind(&path).map_err(|error| error.to_string())?;
    let first = SocketPathIdentity::capture(&path).map_err(|error| error.to_string())?;
    if !matches!(
        typed_bind_error(UdsServer::bind(&path))?,
        IpcError::SocketInUse(owned) if owned == path
    ) {
        return Err("duplicate bind did not report the canonical live socket".into());
    }
    let deadline = Instant::now() + Duration::from_secs(1);
    let ordinary = connect_before_deadline(&path, deadline).map_err(|error| error.to_string())?;
    let budget = RequestBudgetV1::for_duration(Duration::from_secs(1));
    let budgeted =
        connect_stream_before_budget(&path, &budget, false).map_err(|error| error.to_string())?;
    if !first.still_owns(&path).map_err(|error| error.to_string())? {
        return Err("second bind or client dial replaced the socket".into());
    }
    drop((budgeted, ordinary, server));
    if path.exists() {
        return Err("socket was not removed at its canonical path".into());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn long_socket_shutdown_removes_its_inode_after_directory_replacement() -> TestRes {
    let temp = tempfile::tempdir().map_err(|error| error.to_string())?;
    let parent = temp.path().join("x".repeat(160));
    let path = parent.join("control.sock");
    let moved = temp.path().join("parked");
    let server = UdsServer::bind(&path).map_err(|error| error.to_string())?;
    std::fs::rename(&parent, &moved).map_err(|error| error.to_string())?;
    let replacement = UdsServer::bind(&path).map_err(|error| error.to_string())?;
    drop(server);
    let current = std::fs::symlink_metadata(&path).map_err(|error| error.to_string())?;
    if moved.join("control.sock").exists() || !current.file_type().is_socket() {
        return Err("old listener touched the replacement or left its old socket behind".into());
    }
    drop(replacement);
    Ok(())
}

// QI-BB-014: a socket path with a live listener is never taken.
#[test]
fn a_live_listener_keeps_its_path_and_a_second_bind_is_refused() -> TestRes {
    let dir = private_tempdir()?;
    let socket_path = dir.path().join("live.sock");
    let first = UdsServer::bind(&socket_path).map_err(|error| error.to_string())?;
    let identity = SocketPathIdentity::capture(&socket_path).map_err(|error| error.to_string())?;
    let refused = typed_bind_error(UdsServer::bind(&socket_path))?;
    if !matches!(refused, IpcError::SocketInUse(ref path) if path == &socket_path) {
        return Err(format!("expected SOCKET_IN_USE, got {refused}"));
    }
    if !identity
        .still_owns(&socket_path)
        .map_err(|error| error.to_string())?
    {
        return Err("the live socket must keep its inode".to_string());
    }
    // The probe's hang-up did not disturb the listener: it still accepts.
    let client = UnixStream::connect(&socket_path).map_err(|error| error.to_string())?;
    drop(client);
    drop(first);
    Ok(())
}

#[test]
fn a_stale_socket_is_reclaimed_and_the_bound_socket_is_private() -> TestRes {
    let dir = private_tempdir()?;
    let socket_dir = dir.path().join("plane");
    let socket_path = socket_dir.join("stale.sock");
    // A socket file nobody listens on any more, in a directory at the
    // private policy's exact mode.
    std::fs::create_dir_all(&socket_dir).map_err(|error| error.to_string())?;
    std::fs::set_permissions(&socket_dir, std::fs::Permissions::from_mode(0o700))
        .map_err(|error| error.to_string())?;
    let stale = UnixListener::bind(&socket_path).map_err(|error| error.to_string())?;
    drop(stale);
    if !std::fs::symlink_metadata(&socket_path)
        .map_err(|error| error.to_string())?
        .file_type()
        .is_socket()
    {
        return Err("the stale socket file must remain for the test".to_string());
    }
    let server = UdsServer::bind(&socket_path).map_err(|error| error.to_string())?;
    if mode_of(&socket_path)? != PRIVATE_SOCKET_MODE {
        return Err(format!(
            "socket mode must be {PRIVATE_SOCKET_MODE:04o}, got {:04o}",
            mode_of(&socket_path)?
        ));
    }
    let client = UnixStream::connect(&socket_path).map_err(|error| error.to_string())?;
    drop(client);
    drop(server);
    Ok(())
}

#[test]
fn final_bind_check_preserves_a_refused_or_replaced_socket() -> TestRes {
    let dir = private_tempdir()?;
    let path = dir.path().join("checked.sock");
    let saved = dir.path().join("previous.sock");
    drop(UnixListener::bind(&path).map_err(|error| error.to_string())?);
    let original = SocketPathIdentity::capture(&path).map_err(|error| error.to_string())?;
    let bind = |check: &mut dyn FnMut() -> Result<(), IpcError>| {
        UdsServer::bind_observed_with_check(
            &path,
            super::ServerAdmissionPolicy::DEFAULT,
            crate::socket_access::SocketAccessPolicy::Private,
            Arc::new(IpcServerCounters::for_plane("test")),
            check,
        )
    };

    let refusal = typed_bind_error(bind(&mut || {
        Err(IpcError::Io(std::io::Error::other(
            "final admission refused",
        )))
    }))?;
    if !matches!(refusal, IpcError::Io(error) if error.to_string() == "final admission refused")
        || !original
            .still_owns(&path)
            .map_err(|error| error.to_string())?
    {
        return Err("a refused bind changed the stale socket".to_string());
    }

    let mut replacement = None;
    let refused = typed_bind_error(bind(&mut || {
        std::fs::rename(&path, &saved).map_err(IpcError::Io)?;
        replacement = Some(UnixListener::bind(&path).map_err(IpcError::Io)?);
        Ok(())
    }))?;
    if !matches!(refused, IpcError::SocketInUse(ref socket) if socket == &path)
        || !original
            .still_owns(&saved)
            .map_err(|error| error.to_string())?
    {
        return Err("a checked bind changed the original or replacement socket".to_string());
    }
    let client = UnixStream::connect(&path).map_err(|error| error.to_string())?;
    drop((client, replacement));

    let server = bind(&mut || Ok(())).map_err(|error| error.to_string())?;
    UnixStream::connect(&path)
        .map_err(|error| error.to_string())
        .map(drop)?;
    drop(server);
    Ok(())
}

#[test]
fn a_directory_the_server_creates_is_private() -> TestRes {
    let dir = private_tempdir()?;
    let socket_dir = dir.path().join("created").join("deeper");
    let socket_path = socket_dir.join("private.sock");
    let server = UdsServer::bind(&socket_path).map_err(|error| error.to_string())?;
    if mode_of(&socket_dir)? != PRIVATE_DIRECTORY_MODE {
        return Err(format!(
            "created socket directory must be {PRIVATE_DIRECTORY_MODE:04o}, got {:04o}",
            mode_of(&socket_dir)?
        ));
    }
    drop(server);
    Ok(())
}

#[test]
fn a_socket_directory_others_can_write_is_refused_unless_sticky() -> TestRes {
    let dir = private_tempdir()?;
    let permissive = dir.path().join("permissive");
    std::fs::create_dir(&permissive).map_err(|error| error.to_string())?;
    std::fs::set_permissions(&permissive, std::fs::Permissions::from_mode(0o777))
        .map_err(|error| error.to_string())?;
    let refused = typed_bind_error(UdsServer::bind(&permissive.join("open.sock")))?;
    if !matches!(refused, IpcError::SocketPathInsecure { ref reason, .. } if reason.contains("writable by others"))
    {
        return Err(format!(
            "expected SOCKET_PATH_INSECURE for a permissive directory, got {refused}"
        ));
    }
    // The sticky bit makes a shared directory safe to bind under: others
    // cannot unlink this user's socket.
    std::fs::set_permissions(&permissive, std::fs::Permissions::from_mode(0o1777))
        .map_err(|error| error.to_string())?;
    let server =
        UdsServer::bind(&permissive.join("shared.sock")).map_err(|error| error.to_string())?;
    drop(server);
    // A group-writable directory of this user's own is refused too.
    let group = dir.path().join("group");
    std::fs::create_dir(&group).map_err(|error| error.to_string())?;
    std::fs::set_permissions(&group, std::fs::Permissions::from_mode(0o770))
        .map_err(|error| error.to_string())?;
    let refused = typed_bind_error(UdsServer::bind(&group.join("group.sock")))?;
    if !matches!(refused, IpcError::SocketPathInsecure { .. }) {
        return Err(format!(
            "expected SOCKET_PATH_INSECURE for a group-writable directory, got {refused}"
        ));
    }
    // So is one merely wider than the private policy: a directory a
    // permissive umask left at 0755 is not 0700 (QI-BB-014).
    let readable = dir.path().join("readable");
    std::fs::create_dir(&readable).map_err(|error| error.to_string())?;
    std::fs::set_permissions(&readable, std::fs::Permissions::from_mode(0o755))
        .map_err(|error| error.to_string())?;
    let refused = typed_bind_error(UdsServer::bind(&readable.join("readable.sock")))?;
    if !matches!(refused, IpcError::SocketPathInsecure { ref reason, .. } if reason.contains("wider than the policy") && reason.contains("0700"))
    {
        return Err(format!(
            "expected SOCKET_PATH_INSECURE for a 0755 directory under a private policy, got {refused}"
        ));
    }
    std::fs::set_permissions(&readable, std::fs::Permissions::from_mode(0o700))
        .map_err(|error| error.to_string())?;
    let server =
        UdsServer::bind(&readable.join("readable.sock")).map_err(|error| error.to_string())?;
    drop(server);
    Ok(())
}

// A symlinked directory is judged by its target (`/tmp` is a symlink on
// macOS): a private target binds, a permissive target is refused.
#[test]
fn a_symlinked_socket_directory_is_judged_by_its_target() -> TestRes {
    let dir = private_tempdir()?;
    let private = dir.path().join("private");
    std::fs::create_dir(&private).map_err(|error| error.to_string())?;
    std::fs::set_permissions(&private, std::fs::Permissions::from_mode(0o700))
        .map_err(|error| error.to_string())?;
    let private_link = dir.path().join("private-link");
    std::os::unix::fs::symlink(&private, &private_link).map_err(|error| error.to_string())?;
    let server =
        UdsServer::bind(&private_link.join("via-link.sock")).map_err(|error| error.to_string())?;
    drop(server);
    let permissive = dir.path().join("permissive");
    std::fs::create_dir(&permissive).map_err(|error| error.to_string())?;
    std::fs::set_permissions(&permissive, std::fs::Permissions::from_mode(0o777))
        .map_err(|error| error.to_string())?;
    let permissive_link = dir.path().join("permissive-link");
    std::os::unix::fs::symlink(&permissive, &permissive_link).map_err(|error| error.to_string())?;
    let refused = typed_bind_error(UdsServer::bind(&permissive_link.join("via-link.sock")))?;
    if !matches!(refused, IpcError::SocketPathInsecure { .. }) {
        return Err(format!(
            "expected SOCKET_PATH_INSECURE through a symlink to a permissive directory, got {refused}"
        ));
    }
    Ok(())
}

#[test]
fn a_regular_file_at_the_socket_path_is_refused_and_left_alone() -> TestRes {
    let dir = private_tempdir()?;
    let socket_path = dir.path().join("not-a-socket.sock");
    std::fs::write(&socket_path, b"keep me").map_err(|error| error.to_string())?;
    let refused = typed_bind_error(UdsServer::bind(&socket_path))?;
    if !matches!(refused, IpcError::SocketPathInsecure { ref reason, .. } if reason.contains("not a socket"))
    {
        return Err(format!(
            "expected SOCKET_PATH_INSECURE for a regular file, got {refused}"
        ));
    }
    if std::fs::read(&socket_path).map_err(|error| error.to_string())? != b"keep me" {
        return Err("the regular file must be untouched".to_string());
    }
    Ok(())
}

#[test]
fn dropping_superseded_server_does_not_unlink_replacement_socket() -> TestRes {
    let dir = private_tempdir()?;
    let socket_path = dir.path().join("replacement.sock");
    let superseded = UdsServer::bind(&socket_path).map_err(|error| error.to_string())?;
    std::fs::remove_file(&socket_path).map_err(|error| error.to_string())?;
    let replacement = UdsServer::bind(&socket_path).map_err(|error| error.to_string())?;

    drop(superseded);

    let client = UnixStream::connect(&socket_path)
        .map_err(|error| format!("replacement socket was unlinked: {error}"))?;
    drop(client);
    drop(replacement);
    Ok(())
}

#[test]
fn client_read_timeout_closes_partial_response_frame_with_typed_error() -> TestRes {
    let dir = private_tempdir()?;
    let socket = dir.path().join("partial-frame.sock");
    let listener = UnixListener::bind(&socket).map_err(|error| error.to_string())?;
    let (release_tx, release_rx) = mpsc::channel();
    let server = thread::spawn(move || -> TestRes {
        let (mut stream, _address) = listener.accept().map_err(|error| error.to_string())?;
        let _request: TestRequestEnvelope =
            super::decode_request(&mut stream).map_err(|error| error.to_string())?;
        stream
            .write_all(&10_u32.to_le_bytes())
            .map_err(|error| error.to_string())?;
        stream
            .write_all(&[0xa1, 0x01])
            .map_err(|error| error.to_string())?;
        release_rx.recv().map_err(|error| error.to_string())?;
        Ok(())
    });

    let timeout = Duration::from_millis(25);
    let policy = ClientIoPolicy::try_new(timeout).map_err(|error| error.to_string())?;
    let result = send_request::<_, TestResponseEnvelope>(
        &socket,
        &TestRequestEnvelope {
            request_id: 2,
            payload: 8,
        },
        policy,
    );
    release_tx.send(()).map_err(|error| error.to_string())?;
    let server_result = server
        .join()
        .map_err(|_panic_payload| "server panicked".to_string())?;
    server_result?;
    if !matches!(
        result,
        Err(IpcError::Timeout {
            operation: super::IpcIoOperation::Read,
            timeout: observed,
        }) if observed == timeout
    ) {
        return Err(format!(
            "expected typed partial-frame timeout, got {result:?}"
        ));
    }
    Ok(())
}

#[test]
fn client_write_timeout_closes_peer_that_never_reads_with_typed_error() -> TestRes {
    let dir = private_tempdir()?;
    let socket = dir.path().join("write-backpressure.sock");
    let listener = UnixListener::bind(&socket).map_err(|error| error.to_string())?;
    let (release_tx, release_rx) = mpsc::channel();
    let server = thread::spawn(move || -> TestRes {
        let (_stream, _address) = listener.accept().map_err(|error| error.to_string())?;
        release_rx.recv().map_err(|error| error.to_string())?;
        Ok(())
    });

    let timeout = Duration::from_millis(25);
    let policy = ClientIoPolicy::try_new(timeout).map_err(|error| error.to_string())?;
    let request = ByteStringRequest(vec![0x5a_u8; 8 * 1024 * 1024]);
    let frame = encode_request(&request).map_err(|error| error.to_string())?;
    if frame.len() <= 1024 * 1024 {
        return Err(format!(
            "write-backpressure fixture frame is unexpectedly small: {} bytes",
            frame.len()
        ));
    }
    // Exercise the actual client writer and its error classification. Encoding
    // an 8 MiB fixture must finish before this write-only deadline starts;
    // otherwise an expired pre-connect budget leaves accept waiting forever.
    let stream = UnixStream::connect(&socket).map_err(|error| error.to_string())?;
    let deadline = policy
        .request_deadline()
        .map_err(|error| error.to_string())?;
    let mut writer = super::DeadlineStream::new(stream, deadline);
    let result = writer.write_all(&frame).map_err(|error| {
        super::classify_client_io_error(error, super::IpcIoOperation::Write, policy)
    });
    drop(writer);
    release_tx.send(()).map_err(|error| error.to_string())?;
    let server_result = server
        .join()
        .map_err(|_panic_payload| "server panicked".to_string())?;
    server_result?;
    if !matches!(
        result,
        Err(IpcError::Timeout {
            operation: super::IpcIoOperation::Write,
            timeout: observed,
        }) if observed == timeout
    ) {
        return Err(format!("expected typed write timeout, got {result:?}"));
    }
    Ok(())
}

#[test]
fn accept_poll_wakes_for_a_queued_connection() -> TestRes {
    let dir = private_tempdir()?;
    let path = dir.path().join("accept-ready.sock");
    let listener = UnixListener::bind(&path).map_err(|error| error.to_string())?;
    listener
        .set_nonblocking(true)
        .map_err(|error| error.to_string())?;
    let (started_tx, started_rx) = mpsc::channel();
    let (result_tx, result_rx) = mpsc::channel();
    let waiter = thread::spawn(move || {
        let _started = started_tx.send(());
        let result = super::wait_for_accept_ready(&listener, Duration::from_secs(2))
            .map_err(|error| error.to_string())
            .and_then(|()| {
                listener
                    .accept()
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            });
        let _finished = result_tx.send(result);
    });
    let observation = (|| -> TestRes {
        started_rx
            .recv_timeout(Duration::from_secs(1))
            .map_err(|error| error.to_string())?;
        thread::sleep(Duration::from_millis(50));
        let client = UnixStream::connect(&path).map_err(|error| error.to_string())?;
        let observed = result_rx.recv_timeout(Duration::from_secs(1));
        drop(client);
        observed.map_err(|error| format!("queued connection did not wake poll: {error}"))??;
        Ok(())
    })();
    waiter
        .join()
        .map_err(|panic| format!("accept waiter panicked: {panic:?}"))?;
    observation
}

#[test]
fn accept_poll_idle_wait_is_bounded() -> TestRes {
    let dir = private_tempdir()?;
    let path = dir.path().join("accept-idle.sock");
    let listener = UnixListener::bind(&path).map_err(|error| error.to_string())?;
    listener
        .set_nonblocking(true)
        .map_err(|error| error.to_string())?;
    let (started_tx, started_rx) = mpsc::channel();
    let (result_tx, result_rx) = mpsc::channel();
    let waiter = thread::spawn(move || {
        let _started = started_tx.send(());
        let result = super::wait_for_accept_ready(&listener, Duration::from_millis(200))
            .map_err(|error| error.to_string())
            .and_then(|()| match listener.accept() {
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => Ok(()),
                outcome => Err(format!("idle listener accepted or failed: {outcome:?}")),
            });
        let _finished = result_tx.send(result);
    });
    let observation = (|| -> TestRes {
        started_rx
            .recv_timeout(Duration::from_secs(1))
            .map_err(|error| error.to_string())?;
        let observed = result_rx.recv_timeout(Duration::from_secs(2));
        observed.map_err(|error| format!("idle poll did not time out: {error}"))??;
        Ok(())
    })();
    waiter
        .join()
        .map_err(|panic| format!("idle waiter panicked: {panic:?}"))?;
    observation
}

#[test]
fn sequential_one_shot_requests_do_not_wait_for_accept_idle() -> TestRes {
    let dir = private_tempdir()?;
    let path = dir.path().join("accept-sequential.sock");
    let server = UdsServer::bind(&path).map_err(|error| error.to_string())?;
    let shutdown = server.shutdown_handle();
    let dispatcher = Arc::new(TestDispatcher);
    let server_thread = thread::spawn(move || {
        server
            .run::<TestRequestEnvelope, u64, TestResponseEnvelope, u64, _>(
                &dispatcher,
                IpcPlane::Query,
                Duration::from_secs(2),
            )
            .map_err(|error| error.to_string())
    });
    let requests = (|| -> TestRes {
        let first: TestResponseEnvelope = send_request_with_budget(
            &path,
            &test_request(501, 9),
            &RequestBudgetV1::for_duration(Duration::from_secs(2)),
        )
        .map_err(|error| error.to_string())?;
        if first
            != (TestResponseEnvelope {
                request_id: 501,
                payload: 10,
            })
        {
            return Err(format!("first response changed: {first:?}"));
        }
        // Let the server finish the first connection and enter its idle wait.
        thread::sleep(Duration::from_millis(50));
        let second: TestResponseEnvelope = send_request_with_budget(
            &path,
            &test_request(502, 10),
            &RequestBudgetV1::for_duration(Duration::from_secs(1)),
        )
        .map_err(|error| error.to_string())?;
        if second
            != (TestResponseEnvelope {
                request_id: 502,
                payload: 11,
            })
        {
            return Err(format!("second response changed: {second:?}"));
        }
        Ok(())
    })();
    shutdown.trigger();
    let server_result = server_thread
        .join()
        .map_err(|panic| format!("accept server panicked: {panic:?}"))?;
    requests?;
    server_result?;
    if path.exists() {
        return Err("shutdown did not remove the owned socket path".into());
    }
    Ok(())
}

#[test]
fn shutdown_interrupts_accepted_frame_reads_and_drains_dispatched_reply() -> TestRes {
    struct HeldDispatch {
        entered: mpsc::Sender<()>,
        finish: std::sync::Mutex<mpsc::Receiver<()>>,
    }

    impl IpcDispatcher<u64, u64> for HeldDispatch {
        fn dispatch(
            &self,
            _context: &super::DispatchContextV1,
            request: u64,
            budget: &RequestBudgetV1,
        ) -> u64 {
            self.entered.send(()).expect("dispatch entry");
            self.finish
                .lock()
                .expect("dispatch gate")
                .recv_timeout(Duration::from_secs(5))
                .expect("dispatch release");
            budget
                .checkpoint("test reply")
                .expect("reply still admitted");
            request.saturating_add(1)
        }
    }

    let root = private_tempdir()?;
    let path = root.path().join("shutdown-ingress.sock");
    let server = UdsServer::bind(&path).map_err(|error| error.to_string())?;
    let counters = server.counters();
    let shutdown = server.shutdown_handle();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (finish_tx, finish_rx) = mpsc::channel();
    let dispatcher = Arc::new(HeldDispatch {
        entered: entered_tx,
        finish: std::sync::Mutex::new(finish_rx),
    });
    let server_thread = thread::spawn(move || {
        server.run::<TestRequestEnvelope, u64, TestResponseEnvelope, u64, _>(
            &dispatcher,
            IpcPlane::Query,
            Duration::from_millis(10),
        )
    });
    let request_path = path.clone();
    let requesting = thread::spawn(move || {
        send_request_with_budget::<_, TestResponseEnvelope>(
            &request_path,
            &test_request(501, 9),
            &RequestBudgetV1::for_duration(Duration::from_secs(5)),
        )
    });

    let observed = (|| -> TestRes {
        let wait = Duration::from_secs(2);
        entered_rx
            .recv_timeout(wait)
            .map_err(|error| error.to_string())?;
        let mut idle = UnixStream::connect(&path).map_err(|error| error.to_string())?;
        let mut partial = UnixStream::connect(&path).map_err(|error| error.to_string())?;
        idle.set_read_timeout(Some(wait))
            .map_err(|error| error.to_string())?;
        partial
            .set_read_timeout(Some(wait))
            .map_err(|error| error.to_string())?;
        partial
            .write_all(&super::REQUEST_DEADLINE_PREFACE_V1)
            .map_err(|error| error.to_string())?;
        let mut ack = [0; 4];
        partial
            .read_exact(&mut ack)
            .map_err(|error| error.to_string())?;
        if ack != super::REQUEST_DEADLINE_ACK_V1 || counters.snapshot().connections_live != 3 {
            return Err("three admitted connections were not established".into());
        }
        shutdown.trigger();
        for peer in [&mut idle, &mut partial] {
            match peer.read(&mut [0]) {
                Ok(0) => {}
                Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => {}
                outcome => return Err(format!("pending ingress did not close: {outcome:?}")),
            }
        }
        Ok(())
    })();
    shutdown.trigger();
    let _released = finish_tx.send(());
    let response = requesting
        .join()
        .map_err(|_| "request thread panicked".to_string())?;
    server_thread
        .join()
        .map_err(|_| "server thread panicked".to_string())?
        .map_err(|error| error.to_string())?;
    observed?;
    assert_eq!(
        response.map_err(|error| error.to_string())?,
        TestResponseEnvelope {
            request_id: 501,
            payload: 10,
        }
    );
    let snapshot = counters.snapshot();
    assert_eq!(snapshot.connections_live, 0);
    assert_eq!(snapshot.requests_dispatched, 1);
    assert_eq!(snapshot.request_decode_failures, 0);
    assert!(!path.exists());
    Ok(())
}

struct TestDispatcher;

impl IpcDispatcher<u64, u64> for TestDispatcher {
    fn dispatch(
        &self,
        _context: &super::DispatchContextV1,
        request: u64,
        _budget: &RequestBudgetV1,
    ) -> u64 {
        request.saturating_add(1)
    }
}

struct CountingDispatcher(Arc<AtomicUsize>);

impl IpcDispatcher<u64, u64> for CountingDispatcher {
    fn dispatch(
        &self,
        _context: &super::DispatchContextV1,
        request: u64,
        _budget: &RequestBudgetV1,
    ) -> u64 {
        let _previous = self.0.fetch_add(1, Ordering::AcqRel);
        request
    }

    fn dispatch_stream(
        &self,
        _context: &super::DispatchContextV1,
        _request: u64,
        _budget: &RequestBudgetV1,
        _emit: &mut dyn FnMut(u64) -> Result<(), IpcError>,
    ) -> super::StreamDispatch<u64> {
        let _previous = self.0.fetch_add(1, Ordering::AcqRel);
        super::StreamDispatch::Unsupported
    }
}

struct DeadlineConsistencyDispatcher(Option<Instant>);

impl IpcDispatcher<u64, u64> for DeadlineConsistencyDispatcher {
    fn dispatch(
        &self,
        context: &super::DispatchContextV1,
        _request: u64,
        budget: &RequestBudgetV1,
    ) -> u64 {
        u64::from(
            context.deadline == budget.deadline()
                && context.deadline > Instant::now()
                && self
                    .0
                    .is_none_or(|client_deadline| budget.deadline() <= client_deadline),
        )
    }
}

#[test]
fn dispatch_context_uses_the_admitted_budget_deadline() -> TestRes {
    let dir = private_tempdir()?;
    let socket_path = dir.path().join("deadline-consistency.sock");
    let listener = UnixListener::bind(&socket_path).map_err(|error| error.to_string())?;
    let default = ServerAdmissionPolicy::DEFAULT;
    let policy = ServerAdmissionPolicy::new(
        default.max_connections(),
        default.dispatch_slots(),
        default.max_in_flight_per_repo(),
        default.queue_wait(),
        Duration::from_secs(u64::MAX),
        default.io_timeout(),
    )
    .map_err(|error| error.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(3);
    let server = thread::spawn(move || -> TestRes {
        for (client_deadline, expired) in [(None, false), (Some(deadline), false), (None, true)] {
            let (stream, _address) = listener.accept().map_err(|error| error.to_string())?;
            let reason = handle_connection::<
                TestRequestEnvelope,
                u64,
                TestResponseEnvelope,
                u64,
                DeadlineConsistencyDispatcher,
            >(
                stream,
                &DeadlineConsistencyDispatcher(client_deadline),
                &DispatchSlots::for_policy(policy),
                policy,
                IpcPlane::Query,
                PeerCredentials {
                    uid: 1000,
                    gid: 1000,
                    pid: None,
                },
                1000,
                1,
                &AtomicBool::new(false),
                &test_counters(),
            );
            match (expired, reason) {
                (false, ConnectionCloseReason::PeerClosed)
                | (
                    true,
                    ConnectionCloseReason::RequestDecodeFailed(IpcError::ClientIoDeadlineElapsed),
                ) => {}
                (_, reason) => return Err(format!("unexpected close reason: {reason:?}")),
            }
        }
        Ok(())
    });
    let request = test_request(23, 4);
    let responses = [
        send_request::<_, TestResponseEnvelope>(&socket_path, &request, ClientIoPolicy::default()),
        super::send_request_with_commit_deadline_v1(
            &socket_path,
            &request,
            &RequestBudgetV1::until(deadline),
        ),
    ];
    for response in responses {
        let response = response.map_err(|error| error.to_string())?;
        if response.payload != 1 {
            return Err(format!("dispatch deadlines disagreed: {response:?}"));
        }
    }
    let io_error = |error: std::io::Error| error.to_string();
    let mut client = UnixStream::connect(&socket_path).map_err(io_error)?;
    client
        .set_read_timeout(Some(Duration::from_secs(3)))
        .map_err(io_error)?;
    client
        .write_all(&super::REQUEST_DEADLINE_PREFACE_V1)
        .map_err(io_error)?;
    let mut ack = [0; 4];
    client.read_exact(&mut ack).map_err(io_error)?;
    if ack != super::REQUEST_DEADLINE_ACK_V1 {
        return Err(format!("unexpected deadline acknowledgement: {ack:?}"));
    }
    client.write_all(&0_u64.to_be_bytes()).map_err(io_error)?;
    if client.read(&mut [0]).map_err(io_error)? != 0 {
        return Err("expired publication received a response".into());
    }
    server
        .join()
        .map_err(|_panic_payload| "server panicked".to_string())??;
    Ok(())
}

struct ExpiredReplyDispatcher;

impl IpcDispatcher<u64, u64> for ExpiredReplyDispatcher {
    fn dispatch(
        &self,
        context: &super::DispatchContextV1,
        request: u64,
        _budget: &RequestBudgetV1,
    ) -> u64 {
        // Exercise the transport boundary even when a backend returns late.
        thread::sleep(context.deadline.saturating_duration_since(Instant::now()));
        request.saturating_add(1)
    }
}

#[test]
fn one_shot_response_after_original_deadline_writes_no_frame() -> TestRes {
    let policy = ServerAdmissionPolicy::new(
        1,
        1,
        1,
        Duration::from_secs(1),
        Duration::from_millis(25),
        Duration::from_secs(2),
    )
    .map_err(|error| error.to_string())?;
    let (stream, mut client) = UnixStream::pair().map_err(|error| error.to_string())?;
    client
        .set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(|error| error.to_string())?;
    let counters = test_counters();
    let server_counters = Arc::clone(&counters);
    let server = thread::spawn(move || {
        handle_connection::<
            TestRequestEnvelope,
            u64,
            TestResponseEnvelope,
            u64,
            ExpiredReplyDispatcher,
        >(
            stream,
            &ExpiredReplyDispatcher,
            &DispatchSlots::for_policy(policy),
            policy,
            IpcPlane::Query,
            PeerCredentials {
                uid: 1000,
                gid: 1000,
                pid: None,
            },
            1000,
            1,
            &AtomicBool::new(false),
            &server_counters,
        )
    });
    client
        .write_all(&encode_request(&test_request(23, 4)).map_err(|error| error.to_string())?)
        .map_err(|error| error.to_string())?;
    let received = client.read(&mut [0]);
    drop(client);
    let reason = server
        .join()
        .map_err(|_panic_payload| "server panicked".to_string())?;
    if !matches!(received, Ok(0))
        || !matches!(&reason, ConnectionCloseReason::ResponseEncodeFailed(IpcError::Io(error)) if error.kind() == std::io::ErrorKind::TimedOut)
    {
        return Err(format!(
            "late reply crossed transport: read={received:?}, reason={reason:?}"
        ));
    }
    let snapshot = counters.snapshot();
    let events = counters
        .recent_request_events_v1()
        .map_err(|error| error.to_string())?;
    if snapshot.requests_dispatched != 1
        || snapshot.response_bytes != 0
        || snapshot.dispatch_in_flight != 0
        || !events
            .iter()
            .any(|event| event.stage == RequestEventStageV1::ResponseEncodeFailed)
        || events
            .iter()
            .any(|event| event.stage == RequestEventStageV1::ResponseWritten)
    {
        return Err(format!(
            "late reply cleanup or diagnostics changed: {snapshot:?}, events={events:?}"
        ));
    }
    Ok(())
}

struct ProviderStageDispatcher;

impl IpcDispatcher<u64, u64> for ProviderStageDispatcher {
    fn dispatch(
        &self,
        _context: &super::DispatchContextV1,
        request: u64,
        budget: &RequestBudgetV1,
    ) -> u64 {
        budget.record_provider_stage_v1(RequestProviderStageV1::Started { ticket_id: 91 });
        budget.record_provider_stage_v1(RequestProviderStageV1::Returned { ticket_id: 91 });
        request.saturating_add(1)
    }
}

#[derive(Debug, PartialEq)]
struct TestRequestEnvelope {
    request_id: u64,
    payload: u64,
}

impl Serialize for TestRequestEnvelope {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut state = serializer.serialize_struct("TestRequestEnvelope", 2)?;
        state.serialize_field("request_id", &self.request_id)?;
        state.serialize_field("payload", &self.payload)?;
        state.end()
    }
}

impl<'de> Deserialize<'de> for TestRequestEnvelope {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct TestRequestEnvelopeVisitor;

        impl<'de> Visitor<'de> for TestRequestEnvelopeVisitor {
            type Value = TestRequestEnvelope;

            fn expecting(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                formatter.write_str("a TestRequestEnvelope map")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut request_id: Option<u64> = None;
                let mut payload: Option<u64> = None;
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "request_id" => {
                            if request_id.is_some() {
                                return Err(de::Error::duplicate_field("request_id"));
                            }
                            request_id = Some(map.next_value()?);
                        }
                        "payload" => {
                            if payload.is_some() {
                                return Err(de::Error::duplicate_field("payload"));
                            }
                            payload = Some(map.next_value()?);
                        }
                        _ => {
                            return Err(de::Error::unknown_field(&key, &["request_id", "payload"]));
                        }
                    }
                }
                Ok(TestRequestEnvelope {
                    request_id: request_id.ok_or_else(|| de::Error::missing_field("request_id"))?,
                    payload: payload.ok_or_else(|| de::Error::missing_field("payload"))?,
                })
            }
        }

        deserializer.deserialize_struct(
            "TestRequestEnvelope",
            &["request_id", "payload"],
            TestRequestEnvelopeVisitor,
        )
    }
}

impl RequestEnvelope<u64> for TestRequestEnvelope {
    fn into_parts(self) -> (u64, u64, quanta_index_contract::DiagnosticAttemptFieldV1) {
        (
            self.request_id,
            self.payload,
            quanta_index_contract::DiagnosticAttemptFieldV1::Absent,
        )
    }

    fn repo_scope(_request: &u64) -> Option<String> {
        None
    }
}

struct StreamingTestRequestEnvelope(TestRequestEnvelope);

impl Serialize for StreamingTestRequestEnvelope {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for StreamingTestRequestEnvelope {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        TestRequestEnvelope::deserialize(deserializer).map(Self)
    }
}

impl RequestEnvelope<u64> for StreamingTestRequestEnvelope {
    fn into_parts(self) -> (u64, u64, quanta_index_contract::DiagnosticAttemptFieldV1) {
        self.0.into_parts()
    }

    fn streaming(_request: &u64) -> bool {
        true
    }

    fn repo_scope(_request: &u64) -> Option<String> {
        None
    }
}

#[derive(Debug, PartialEq)]
struct TestResponseEnvelope {
    request_id: u64,
    payload: u64,
}

impl Serialize for TestResponseEnvelope {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut state = serializer.serialize_struct("TestResponseEnvelope", 2)?;
        state.serialize_field("request_id", &self.request_id)?;
        state.serialize_field("payload", &self.payload)?;
        state.end()
    }
}

impl<'de> Deserialize<'de> for TestResponseEnvelope {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct TestResponseEnvelopeVisitor;

        impl<'de> Visitor<'de> for TestResponseEnvelopeVisitor {
            type Value = TestResponseEnvelope;

            fn expecting(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                formatter.write_str("a TestResponseEnvelope map")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut request_id: Option<u64> = None;
                let mut payload: Option<u64> = None;
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "request_id" => {
                            if request_id.is_some() {
                                return Err(de::Error::duplicate_field("request_id"));
                            }
                            request_id = Some(map.next_value()?);
                        }
                        "payload" => {
                            if payload.is_some() {
                                return Err(de::Error::duplicate_field("payload"));
                            }
                            payload = Some(map.next_value()?);
                        }
                        _ => {
                            return Err(de::Error::unknown_field(&key, &["request_id", "payload"]));
                        }
                    }
                }
                Ok(TestResponseEnvelope {
                    request_id: request_id.ok_or_else(|| de::Error::missing_field("request_id"))?,
                    payload: payload.ok_or_else(|| de::Error::missing_field("payload"))?,
                })
            }
        }

        deserializer.deserialize_struct(
            "TestResponseEnvelope",
            &["request_id", "payload"],
            TestResponseEnvelopeVisitor,
        )
    }
}

impl ResponseEnvelope<u64> for TestResponseEnvelope {
    fn from_parts(request_id: u64, payload: u64) -> Self {
        Self {
            request_id,
            payload,
        }
    }

    fn result_too_large(_request_id: u64, _encoded_bytes: u64, _limit_bytes: u64) -> Option<Self> {
        None
    }

    fn overloaded(_request_id: u64, _refusal: &SlotRefusal) -> Option<Self> {
        None
    }
}

#[derive(Debug)]
struct DelayedTestResponseEnvelope;

thread_local! {
    static LATE_DECODE_DEADLINE: Cell<Option<Instant>> = const { Cell::new(None) };
    static LATE_DECODE_STARTED_BEFORE_DEADLINE: Cell<bool> = const { Cell::new(false) };
}

impl<'de> Deserialize<'de> for DelayedTestResponseEnvelope {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let _response = TestResponseEnvelope::deserialize(deserializer)?;
        let deadline = LATE_DECODE_DEADLINE
            .with(Cell::get)
            .ok_or_else(|| de::Error::custom("late-decode fixture has no deadline"))?;
        if Instant::now() >= deadline {
            return Err(de::Error::custom(
                "response decode began after the client deadline",
            ));
        }
        LATE_DECODE_STARTED_BEFORE_DEADLINE.with(|started| started.set(true));
        thread::sleep(
            deadline.saturating_duration_since(Instant::now()) + Duration::from_millis(10),
        );
        Ok(Self)
    }
}

#[test]
fn absolute_client_deadline_rejects_response_completed_after_decode() -> TestRes {
    let dir = private_tempdir()?;
    let socket_path = dir.path().join("late-decode.sock");
    let listener = UnixListener::bind(&socket_path).map_err(|error| error.to_string())?;
    listener
        .set_nonblocking(true)
        .map_err(|error| error.to_string())?;
    let server = thread::spawn(move || -> TestRes {
        let accept_deadline = Instant::now() + Duration::from_secs(4);
        let stream = loop {
            match listener.accept() {
                Ok((stream, _address)) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() >= accept_deadline {
                        return Err("client did not connect before accept deadline".into());
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                Err(error) => return Err(error.to_string()),
            }
        };
        let policy = ServerAdmissionPolicy::new(
            1,
            1,
            1,
            Duration::from_secs(1),
            Duration::from_secs(4),
            Duration::from_secs(4),
        )
        .map_err(|error| error.to_string())?;
        let reason = handle_connection::<
            TestRequestEnvelope,
            u64,
            TestResponseEnvelope,
            u64,
            TestDispatcher,
        >(
            stream,
            &TestDispatcher,
            &DispatchSlots::for_policy(policy),
            policy,
            super::IpcPlane::Query,
            super::PeerCredentials {
                uid: 1000,
                gid: 1000,
                pid: None,
            },
            1000,
            1,
            &AtomicBool::new(false),
            &test_counters(),
        );
        if !matches!(reason, ConnectionCloseReason::PeerClosed) {
            return Err(format!("unexpected close reason: {reason:?}"));
        }
        Ok(())
    });

    let deadline = Instant::now() + Duration::from_secs(2);
    let policy = ClientIoPolicy::try_with_deadline(deadline).map_err(|error| error.to_string())?;
    LATE_DECODE_DEADLINE.with(|cell| cell.set(Some(deadline)));
    LATE_DECODE_STARTED_BEFORE_DEADLINE.with(|cell| cell.set(false));
    let result =
        send_request::<_, DelayedTestResponseEnvelope>(&socket_path, &test_request(17, 4), policy);
    LATE_DECODE_DEADLINE.with(|cell| cell.set(None));
    let decode_started_before_deadline = LATE_DECODE_STARTED_BEFORE_DEADLINE.with(Cell::get);
    let server_result = server
        .join()
        .map_err(|_panic_payload| "server panicked".to_string())?;
    server_result?;
    if !decode_started_before_deadline {
        return Err(format!(
            "response decode did not begin before the deadline: {result:?}"
        ));
    }
    if !matches!(
        result,
        Err(IpcError::Timeout {
            operation: super::IpcIoOperation::Read,
            ..
        })
    ) {
        return Err(format!(
            "response completed after its deadline must be rejected, got {result:?}"
        ));
    }
    Ok(())
}

struct FailingResponseEnvelope;

impl Serialize for FailingResponseEnvelope {
    fn serialize<S>(&self, _serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        Err(serde::ser::Error::custom(
            "simulated response encode failure",
        ))
    }
}

impl ResponseEnvelope<u64> for FailingResponseEnvelope {
    fn from_parts(_request_id: u64, _payload: u64) -> Self {
        Self
    }

    fn result_too_large(_request_id: u64, _encoded_bytes: u64, _limit_bytes: u64) -> Option<Self> {
        None
    }

    fn overloaded(_request_id: u64, _refusal: &SlotRefusal) -> Option<Self> {
        Some(Self)
    }
}

/// Encodes past the frame limit on the first serialization and answers
/// the oversize refusal with a small typed marker, so the test can see
/// that the server sent the refusal rather than closing.
enum OversizedResponseEnvelope {
    Oversized { request_id: u64 },
    Refusal { request_id: u64, encoded_bytes: u64 },
}

impl Serialize for OversizedResponseEnvelope {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Oversized { request_id } => {
                let mut state = serializer.serialize_struct("OversizedResponseEnvelope", 2)?;
                state.serialize_field("request_id", request_id)?;
                let filler = vec![0_u8; MAX_FRAME_BODY_BYTES.saturating_add(1)];
                state.serialize_field("payload", &CborBytes(&filler))?;
                state.end()
            }
            Self::Refusal {
                request_id,
                encoded_bytes,
            } => {
                let mut state = serializer.serialize_struct("OversizedResponseEnvelope", 2)?;
                state.serialize_field("request_id", request_id)?;
                state.serialize_field("payload", encoded_bytes)?;
                state.end()
            }
        }
    }
}

/// Serialize a byte vector as a CBOR byte string without a `serde_bytes`
/// dependency: a `serde::Serialize` shim over `&[u8]`.
struct CborBytes<'a>(&'a [u8]);

impl Serialize for CborBytes<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_bytes(self.0)
    }
}

impl ResponseEnvelope<u64> for OversizedResponseEnvelope {
    fn from_parts(request_id: u64, _payload: u64) -> Self {
        Self::Oversized { request_id }
    }

    fn result_too_large(request_id: u64, encoded_bytes: u64, _limit_bytes: u64) -> Option<Self> {
        Some(Self::Refusal {
            request_id,
            encoded_bytes,
        })
    }

    fn overloaded(_request_id: u64, _refusal: &SlotRefusal) -> Option<Self> {
        None
    }
}

struct BlockingDispatcher {
    entered: mpsc::Sender<()>,
    gate: Arc<Barrier>,
    /// Whether, after the gate, the budget reported the peer's hang-up
    /// within a bounded wait: the cooperative cancellation signal.
    observed_cancel: Arc<AtomicBool>,
}

impl IpcDispatcher<u64, u64> for BlockingDispatcher {
    fn dispatch(
        &self,
        _context: &super::DispatchContextV1,
        request: u64,
        budget: &RequestBudgetV1,
    ) -> u64 {
        let send_result = self.entered.send(());
        assert!(
            send_result.is_ok(),
            "test must observe dispatcher entry: {send_result:?}"
        );
        let _wait = self.gate.wait();
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(2) {
            if budget.is_cancelled() {
                self.observed_cancel.store(true, Ordering::Release);
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        request.saturating_add(1)
    }
}

struct FailingWatchDispatcher {
    entered: mpsc::Sender<()>,
    gate: Arc<Barrier>,
    callback_entered: mpsc::Sender<()>,
}

struct PanickingDispatcher;

impl IpcDispatcher<u64, u64> for PanickingDispatcher {
    fn dispatch(
        &self,
        _context: &super::DispatchContextV1,
        _request: u64,
        _budget: &RequestBudgetV1,
    ) -> u64 {
        panic!("scripted dispatcher panic");
    }
}

impl IpcDispatcher<u64, u64> for FailingWatchDispatcher {
    fn dispatch(
        &self,
        _context: &super::DispatchContextV1,
        request: u64,
        budget: &RequestBudgetV1,
    ) -> u64 {
        let callback_entered = self.callback_entered.clone();
        let _failing_waiter = budget.cancel_waiter(Arc::new(move || {
            let _reported = callback_entered.send(());
            panic!("scripted watcher cancellation failure");
        }));
        self.entered.send(()).expect("dispatcher entry is observed");
        let _wait = self.gate.wait();
        request.saturating_add(1)
    }
}

/// Signals entry, waits at the gate, then answers; records whether the
/// budget was cancelled by the time it was released.
struct HalfCloseDispatcher {
    entered: mpsc::Sender<()>,
    gate: Arc<Barrier>,
    observed_cancel: Arc<AtomicBool>,
}

impl IpcDispatcher<u64, u64> for HalfCloseDispatcher {
    fn dispatch(
        &self,
        _context: &super::DispatchContextV1,
        request: u64,
        budget: &RequestBudgetV1,
    ) -> u64 {
        let send_result = self.entered.send(());
        assert!(
            send_result.is_ok(),
            "test must observe dispatcher entry: {send_result:?}"
        );
        let _wait = self.gate.wait();
        if budget.is_cancelled() {
            self.observed_cancel.store(true, Ordering::Release);
        }
        request.saturating_add(1)
    }
}

fn test_request(request_id: u64, payload: u64) -> TestRequestEnvelope {
    TestRequestEnvelope {
        request_id,
        payload,
    }
}

fn assert_test_ok(result: &TestRes) {
    assert!(result.is_ok(), "{result:?}");
}

fn encode_test_frame(request_id: u64, payload: u64) -> Result<Vec<u8>, String> {
    encode_request(&test_request(request_id, payload))
        .map_err(|err| format!("test request must encode: {err}"))
}

// W10-R2: the id gate admits nonzero and refuses 0 typed, before
// admission, dispatch and any response exist.
#[test]
fn envelope_validation_admits_nonzero_and_refuses_zero() {
    let result = (|| -> TestRes {
        let (admitted, payload, attempt) = test_request(41, 8)
            .validated()
            .map_err(|err| format!("nonzero id must validate: {err}"))?;
        if admitted.get() != 41
            || payload != 8
            || attempt != quanta_index_contract::DiagnosticAttemptFieldV1::Absent
        {
            return Err(format!(
                "validated parts must echo the envelope, got {admitted:?}/{payload}/{attempt:?}"
            ));
        }
        match test_request(0, 8).validated() {
            Err(IpcError::ZeroRequestId) => Ok(()),
            other => Err(format!("zero id must refuse typed, got {other:?}")),
        }
    })();
    assert_test_ok(&result);
}

// W10-R2: a zero id over the wire closes the connection typed, with
// no dispatch, no response bytes and a decode-failure count — the
// same refusal a corrupt frame gets.
#[test]
fn handle_connection_refuses_zero_request_id_without_dispatch_or_response() {
    let result = (|| -> TestRes {
        let (mut client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
        let frame = encode_test_frame(0, 8)?;
        client.write_all(&frame).map_err(|err| err.to_string())?;
        client
            .shutdown(Shutdown::Write)
            .map_err(|err| err.to_string())?;

        let counters = test_counters();
        let reason = handle_connection::<
            TestRequestEnvelope,
            u64,
            TestResponseEnvelope,
            u64,
            TestDispatcher,
        >(
            server,
            &TestDispatcher,
            &test_slots(),
            test_policy(),
            IpcPlane::Query,
            PeerCredentials {
                uid: 0,
                gid: 0,
                pid: None,
            },
            0,
            1,
            &AtomicBool::new(false),
            &counters,
        );
        if !matches!(
            reason,
            ConnectionCloseReason::RequestDecodeFailed(IpcError::ZeroRequestId)
        ) {
            return Err(format!("unexpected close reason: {reason:?}"));
        }
        if counters.snapshot().request_decode_failures != 1 {
            return Err(format!(
                "zero-id refusal must count one decode failure, got {:?}",
                counters.snapshot()
            ));
        }
        if !counters
            .recent_request_events_v1()
            .map_err(|error| error.to_string())?
            .is_empty()
        {
            return Err("zero ID must not enter the request event ring".to_string());
        }
        let mut probe = [0u8; 1];
        match client.read(&mut probe) {
            Ok(0) => Ok(()),
            other => Err(format!(
                "refused request must get no response bytes (EOF), got {other:?}"
            )),
        }
    })();
    assert_test_ok(&result);
}

#[test]
fn handle_connection_returns_peer_closed_after_successful_round_trip() {
    let result = (|| -> TestRes {
        let (mut client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
        let frame = encode_test_frame(41, 8)?;
        client.write_all(&frame).map_err(|err| err.to_string())?;
        client
            .shutdown(Shutdown::Write)
            .map_err(|err| err.to_string())?;

        let counters = test_counters();
        let worker_counters = Arc::clone(&counters);
        let handle = thread::spawn(move || {
            handle_connection::<TestRequestEnvelope, u64, TestResponseEnvelope, u64, TestDispatcher>(
                server,
                &TestDispatcher,
                &test_slots(),
                test_policy(),
                IpcPlane::Query,
                PeerCredentials {
                    uid: 0,
                    gid: 0,
                    pid: None,
                },
                0,
                1,
                &AtomicBool::new(false),
                &worker_counters,
            )
        });

        let response = decode_response::<TestResponseEnvelope, _>(&mut client)
            .map_err(|err| format!("server must write one response before closing: {err}"))?;
        let expected = TestResponseEnvelope {
            request_id: 41,
            payload: 9,
        };
        if response != expected {
            return Err(format!("unexpected response: {response:?}"));
        }
        let reason = handle
            .join()
            .map_err(|join_err| format!("server thread panicked: {join_err:?}"))?;
        if !matches!(reason, ConnectionCloseReason::PeerClosed) {
            return Err(format!("unexpected close reason: {reason:?}"));
        }
        if counters.snapshot().request_decode_failures != 0 {
            return Err(format!(
                "clean peer close counted as a decode failure: {:?}",
                counters.snapshot()
            ));
        }
        let events = counters
            .recent_request_events_v1()
            .map_err(|error| error.to_string())?;
        let stages = events.iter().map(|event| event.stage).collect::<Vec<_>>();
        if stages
            != [
                RequestEventStageV1::Validated,
                RequestEventStageV1::QueueAdmitted,
                RequestEventStageV1::DispatchStarted,
                RequestEventStageV1::DispatchReturned,
                RequestEventStageV1::ResponseWritten,
            ]
        {
            return Err(format!("round-trip event stages differ: {stages:?}"));
        }
        if events
            .iter()
            .any(|event| event.request_id.get() != 41 || event.connection_id != 1)
        {
            return Err(format!("round-trip event identity drift: {events:?}"));
        }
        Ok(())
    })();
    assert_test_ok(&result);
}

#[test]
fn a_connection_reset_is_a_close_only_before_the_next_frame() {
    let reset = || IpcError::Io(std::io::Error::from(std::io::ErrorKind::ConnectionReset));
    assert!(super::peer_closed_before_frame(&reset(), false));
    assert!(!super::peer_closed_before_frame(&reset(), true));
    assert!(super::peer_closed_before_frame(&IpcError::Truncated, false));
    assert!(!super::peer_closed_before_frame(&IpcError::Truncated, true));
    assert!(!super::peer_closed_before_frame(
        &IpcError::EmptyFrame,
        false
    ));
}

#[test]
fn a_partial_second_frame_after_a_response_counts_as_a_decode_failure() {
    let result = (|| -> TestRes {
        let (mut client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
        client
            .write_all(&encode_test_frame(51, 8)?)
            .map_err(|err| err.to_string())?;

        let counters = test_counters();
        let worker_counters = Arc::clone(&counters);
        let handle = thread::spawn(move || {
            handle_connection::<TestRequestEnvelope, u64, TestResponseEnvelope, u64, TestDispatcher>(
                server,
                &TestDispatcher,
                &test_slots(),
                test_policy(),
                IpcPlane::Query,
                PeerCredentials {
                    uid: 0,
                    gid: 0,
                    pid: None,
                },
                0,
                1,
                &AtomicBool::new(false),
                &worker_counters,
            )
        });

        let response = decode_response::<TestResponseEnvelope, _>(&mut client)
            .map_err(|err| format!("first request must receive a response: {err}"))?;
        if response.request_id != 51 || response.payload != 9 {
            return Err(format!("unexpected first response: {response:?}"));
        }
        client.write_all(&[4]).map_err(|err| err.to_string())?;
        client
            .shutdown(Shutdown::Write)
            .map_err(|err| err.to_string())?;

        let reason = handle
            .join()
            .map_err(|join_err| format!("server thread panicked: {join_err:?}"))?;
        if !matches!(
            reason,
            ConnectionCloseReason::RequestDecodeFailed(IpcError::Truncated)
        ) {
            return Err(format!("partial second frame was not refused: {reason:?}"));
        }
        let observed = counters.snapshot();
        if observed.request_decode_failures != 1 || observed.requests_dispatched != 1 {
            return Err(format!("partial frame accounting drifted: {observed:?}"));
        }
        Ok(())
    })();
    assert_test_ok(&result);
}

#[test]
fn provider_stages_keep_the_admitted_envelope_and_connection_identity() {
    let result = (|| -> TestRes {
        let (mut client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
        client
            .write_all(&encode_test_frame(42, 8)?)
            .map_err(|err| err.to_string())?;
        client
            .shutdown(Shutdown::Write)
            .map_err(|err| err.to_string())?;

        let counters = test_counters();
        let worker_counters = Arc::clone(&counters);
        let handle = thread::spawn(move || {
            handle_connection::<
                TestRequestEnvelope,
                u64,
                TestResponseEnvelope,
                u64,
                ProviderStageDispatcher,
            >(
                server,
                &ProviderStageDispatcher,
                &test_slots(),
                test_policy(),
                IpcPlane::Query,
                PeerCredentials {
                    uid: 0,
                    gid: 0,
                    pid: None,
                },
                0,
                7,
                &AtomicBool::new(false),
                &worker_counters,
            )
        });
        let response = decode_response::<TestResponseEnvelope, _>(&mut client)
            .map_err(|err| format!("provider-stage response: {err}"))?;
        if response
            != (TestResponseEnvelope {
                request_id: 42,
                payload: 9,
            })
        {
            return Err(format!("provider-stage response differs: {response:?}"));
        }
        let reason = handle
            .join()
            .map_err(|error| format!("provider-stage worker panicked: {error:?}"))?;
        if !matches!(reason, ConnectionCloseReason::PeerClosed) {
            return Err(format!("provider-stage close reason differs: {reason:?}"));
        }
        let events = counters
            .recent_request_events_v1()
            .map_err(|error| error.to_string())?;
        let stages = events.iter().map(|event| event.stage).collect::<Vec<_>>();
        if stages
            != [
                RequestEventStageV1::Validated,
                RequestEventStageV1::QueueAdmitted,
                RequestEventStageV1::DispatchStarted,
                RequestEventStageV1::ProviderStarted { ticket_id: 91 },
                RequestEventStageV1::ProviderReturned { ticket_id: 91 },
                RequestEventStageV1::DispatchReturned,
                RequestEventStageV1::ResponseWritten,
            ]
        {
            return Err(format!("provider-stage sequence differs: {stages:?}"));
        }
        if events
            .iter()
            .any(|event| event.request_id.get() != 42 || event.connection_id != 7)
        {
            return Err(format!("provider-stage event identity differs: {events:?}"));
        }
        Ok(())
    })();
    assert_test_ok(&result);
}

#[test]
fn ingest_window_markers_project_into_the_same_transport_ring() {
    let counters = test_counters();
    let bridge = super::ProviderEventBridgeV1 {
        sink: Arc::clone(&counters),
        request_id: std::num::NonZeroU64::new(43).expect("fixed nonzero fixture"),
        connection_id: 8,
        started: Instant::now(),
    };
    for stage in [
        RequestProviderStageV1::IngestWindowStarted { window_ordinal: 1 },
        RequestProviderStageV1::IngestWindowReturned { window_ordinal: 1 },
    ] {
        quanta_index_core::RequestStageDiagnosticPortV1::record_provider_stage_v1(&bridge, stage);
    }
    let events = counters.recent_request_events_v1().expect("ring snapshot");
    assert_eq!(events.len(), 2);
    let first = events.first().expect("first provider event");
    let second = events.get(1).expect("second provider event");
    assert_eq!(first.request_id.get(), 43);
    assert_eq!(second.request_id.get(), 43);
    assert_eq!(first.connection_id, 8);
    assert_eq!(second.connection_id, 8);
    assert_eq!(
        first.stage,
        RequestEventStageV1::IngestWindowStarted { window_ordinal: 1 }
    );
    assert_eq!(
        second.stage,
        RequestEventStageV1::IngestWindowReturned { window_ordinal: 1 }
    );
}

#[test]
fn handle_connection_surfaces_decode_failure_reason() {
    let result = (|| -> TestRes {
        let (mut client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
        client
            .write_all(&[0, 0, 0, 0])
            .map_err(|err| err.to_string())?;
        client
            .shutdown(Shutdown::Write)
            .map_err(|err| err.to_string())?;

        let counters = test_counters();
        let reason = handle_connection::<
            TestRequestEnvelope,
            u64,
            TestResponseEnvelope,
            u64,
            TestDispatcher,
        >(
            server,
            &TestDispatcher,
            &test_slots(),
            test_policy(),
            IpcPlane::Query,
            PeerCredentials {
                uid: 0,
                gid: 0,
                pid: None,
            },
            0,
            1,
            &AtomicBool::new(false),
            &counters,
        );
        if !matches!(
            reason,
            ConnectionCloseReason::RequestDecodeFailed(IpcError::EmptyFrame)
        ) {
            return Err(format!("unexpected close reason: {reason:?}"));
        }
        // The failure is counted where a scrape will read it (QI-BB-015).
        let snapshot = counters.snapshot();
        if snapshot.request_decode_failures != 1 || snapshot.requests_dispatched != 0 {
            return Err(format!("decode failure must be counted once: {snapshot:?}"));
        }
        Ok(())
    })();
    assert_test_ok(&result);
}

#[test]
fn handle_connection_refuses_a_frame_before_dispatch_when_ingress_is_full() {
    let (mut client, server) = UnixStream::pair().expect("socket pair");
    let frame = encode_test_frame(12, 4).expect("request frame");
    client.write_all(&frame).expect("write request");
    client.shutdown(Shutdown::Write).expect("finish request");
    let slots = test_slots();
    let permits: Vec<_> = (0..64)
        .map(|_| {
            slots
                .try_acquire_decode(1, IpcPlane::Query)
                .expect("fill ingress")
        })
        .collect();
    let counters = test_counters();
    let reason =
        handle_connection::<TestRequestEnvelope, u64, TestResponseEnvelope, u64, TestDispatcher>(
            server,
            &TestDispatcher,
            &slots,
            test_policy(),
            IpcPlane::Query,
            PeerCredentials {
                uid: 0,
                gid: 0,
                pid: None,
            },
            0,
            1,
            &AtomicBool::new(false),
            &counters,
        );
    assert!(matches!(
        reason,
        ConnectionCloseReason::RequestDecodeFailed(IpcError::IngressSaturated { requests: 64, .. })
    ));
    let snapshot = counters.snapshot();
    assert_eq!(snapshot.ingress_admission_refusals, 1);
    assert_eq!(snapshot.requests_overloaded, 0);
    assert_eq!(snapshot.request_decode_failures, 0);
    assert_eq!(snapshot.requests_dispatched, 0);
    drop(permits);
}

#[test]
fn control_frame_dispatches_while_query_ingress_is_saturated() {
    let ingress = Arc::new(IngressBudget::for_process());
    let query_slots =
        DispatchSlots::with_shared_ingress(ServerAdmissionPolicy::DEFAULT, Arc::clone(&ingress));
    let control_slots =
        DispatchSlots::with_shared_ingress(ServerAdmissionPolicy::SERIAL_DISPATCH, ingress);
    let query_permits: Vec<_> = (0..64)
        .map(|_| {
            query_slots
                .try_acquire_decode(
                    MAX_FRAME_BODY_BYTES
                        .checked_div(4)
                        .expect("nonzero divisor"),
                    IpcPlane::Query,
                )
                .expect("query permit")
        })
        .collect();
    let (mut client, server) = UnixStream::pair().expect("socket pair");
    client
        .write_all(&encode_test_frame(12, 4).expect("control request"))
        .expect("write control request");
    client.shutdown(Shutdown::Write).expect("finish request");
    let counters = test_counters();
    let reason =
        handle_connection::<TestRequestEnvelope, u64, TestResponseEnvelope, u64, TestDispatcher>(
            server,
            &TestDispatcher,
            &control_slots,
            test_policy(),
            IpcPlane::Control,
            PeerCredentials {
                uid: 0,
                gid: 0,
                pid: None,
            },
            0,
            1,
            &AtomicBool::new(false),
            &counters,
        );
    assert!(matches!(reason, ConnectionCloseReason::PeerClosed));
    let response: TestResponseEnvelope = decode_response(&mut client).expect("control reply");
    assert_eq!(response.request_id, 12);
    assert_eq!(response.payload, 5);
    assert_eq!(counters.snapshot().requests_dispatched, 1);
    drop(query_permits);
}

/// A response that encodes past the frame limit is answered with the
/// envelope's typed refusal, on the same connection, instead of a close.
#[test]
fn handle_connection_sends_a_typed_refusal_for_an_oversized_response() {
    let result = (|| -> TestRes {
        let (mut client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
        let frame = encode_test_frame(12, 4)?;
        client.write_all(&frame).map_err(|err| err.to_string())?;
        client
            .shutdown(Shutdown::Write)
            .map_err(|err| err.to_string())?;

        let handle = thread::spawn(move || {
            handle_connection::<
                TestRequestEnvelope,
                u64,
                OversizedResponseEnvelope,
                u64,
                TestDispatcher,
            >(
                server,
                &TestDispatcher,
                &test_slots(),
                test_policy(),
                IpcPlane::Query,
                PeerCredentials {
                    uid: 0,
                    gid: 0,
                    pid: None,
                },
                0,
                1,
                &AtomicBool::new(false),
                &test_counters(),
            )
        });
        let response: TestResponseEnvelope =
            decode_response(&mut client).map_err(|err| err.to_string())?;
        let reason = handle
            .join()
            .map_err(|_panic| "server thread panicked".to_string())?;
        if response.request_id != 12 {
            return Err(format!(
                "refusal carried request_id {}",
                response.request_id
            ));
        }
        let limit = u64::try_from(MAX_FRAME_BODY_BYTES).map_err(|err| err.to_string())?;
        if response.payload <= limit {
            return Err(format!(
                "refusal must report the oversized body, got {} bytes",
                response.payload
            ));
        }
        if !matches!(reason, ConnectionCloseReason::PeerClosed) {
            return Err(format!("unexpected close reason: {reason:?}"));
        }
        Ok(())
    })();
    assert_test_ok(&result);
}

#[test]
fn handle_connection_surfaces_response_encode_failure_reason() {
    let result = (|| -> TestRes {
        let (mut client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
        let frame = encode_test_frame(7, 4)?;
        client.write_all(&frame).map_err(|err| err.to_string())?;
        client
            .shutdown(Shutdown::Write)
            .map_err(|err| err.to_string())?;

        let counters = test_counters();
        let reason = handle_connection::<
            TestRequestEnvelope,
            u64,
            FailingResponseEnvelope,
            u64,
            TestDispatcher,
        >(
            server,
            &TestDispatcher,
            &test_slots(),
            test_policy(),
            super::IpcPlane::Query,
            super::PeerCredentials {
                uid: 1000,
                gid: 1000,
                pid: None,
            },
            1000,
            1,
            &AtomicBool::new(false),
            &counters,
        );
        let events = counters
            .recent_request_events_v1()
            .map_err(|error| error.to_string())?;
        if !matches!(events.last(), Some(event) if event.stage == RequestEventStageV1::ResponseEncodeFailed && event.request_id.get() == 7)
        {
            return Err(format!("encode failure event missing: {events:?}"));
        }
        if let ConnectionCloseReason::ResponseEncodeFailed(IpcError::Encode(message)) = &reason
            && message.contains("simulated response encode failure")
        {
            return Ok(());
        }
        Err(format!("unexpected close reason: {reason:?}"))
    })();
    assert_test_ok(&result);
}

struct StructuralEncodeRefusalDispatcher {
    budgets: std::sync::Mutex<Option<(RequestBudgetV1, RequestBudgetV1)>>,
    encode_attempts: AtomicUsize,
}

impl IpcDispatcher<u64, u64> for StructuralEncodeRefusalDispatcher {
    fn dispatch(
        &self,
        _context: &super::DispatchContextV1,
        request: u64,
        budget: &RequestBudgetV1,
    ) -> u64 {
        let admission =
            quanta_index_core::StructuralRequestAdmissionV1::direct(budget, 64, 64 * 1024)
                .expect("direct Structural admission");
        admission
            .request()
            .reserve_structural_memory_v1(Some(4096), "fixture:decoded-response")
            .expect("decoded response scratch");
        *self.budgets.lock().expect("captured request budgets") =
            Some((budget.clone(), admission.request().clone()));
        admission
            .retain_for_direct_ipc()
            .expect("retain Structural scratch for IPC response");
        request + 1
    }

    fn reserve_response_memory(
        &self,
        budget: &RequestBudgetV1,
        bytes: u64,
    ) -> Result<Option<quanta_index_core::index::MemoryLease>, IpcError> {
        assert!(
            budget
                .owns_structural_ipc_response_v1()
                .expect("Structural owner query")
        );
        let _previous = self.encode_attempts.fetch_add(1, Ordering::AcqRel);
        Err(IpcError::FrameMemoryLimited { bytes })
    }
}

#[test]
fn structural_one_shot_encode_refusal_releases_scratch_and_dispatch_slot() {
    let result = (|| -> TestRes {
        let policy = ServerAdmissionPolicy::new(
            1,
            1,
            1,
            Duration::ZERO,
            Duration::from_secs(2),
            Duration::from_secs(2),
        )
        .map_err(|error| error.to_string())?;
        let slots = DispatchSlots::for_policy(policy);
        let (mut client, server) = UnixStream::pair().map_err(|error| error.to_string())?;
        client
            .write_all(&encode_test_frame(79, 4)?)
            .map_err(|error| error.to_string())?;
        let dispatcher = StructuralEncodeRefusalDispatcher {
            budgets: std::sync::Mutex::new(None),
            encode_attempts: AtomicUsize::new(0),
        };
        let counters = test_counters();
        let reason = handle_connection::<
            TestRequestEnvelope,
            u64,
            TestResponseEnvelope,
            u64,
            StructuralEncodeRefusalDispatcher,
        >(
            server,
            &dispatcher,
            &slots,
            policy,
            IpcPlane::Query,
            PeerCredentials {
                uid: 1000,
                gid: 1000,
                pid: None,
            },
            1000,
            79,
            &AtomicBool::new(false),
            &counters,
        );
        if !matches!(
            reason,
            ConnectionCloseReason::ResponseEncodeFailed(IpcError::FrameMemoryLimited { .. })
        ) {
            return Err(format!("unexpected encode refusal: {reason:?}"));
        }
        if dispatcher.encode_attempts.load(Ordering::Acquire) != 1 {
            return Err("Structural frame reservation was not attempted exactly once".into());
        }
        let mut byte = [0];
        if client.read(&mut byte).map_err(|error| error.to_string())? != 0
            || counters.snapshot().response_bytes != 0
        {
            return Err("encode refusal wrote response DATA".into());
        }
        let (original, admitted) = dispatcher
            .budgets
            .lock()
            .map_err(|error| error.to_string())?
            .take()
            .ok_or("dispatcher did not retain request budgets")?;
        if original
            .owns_structural_ipc_response_v1()
            .map_err(|error| error.to_string())?
            || admitted.require_structural_admission_v1().is_ok()
        {
            return Err("Structural response scratch remained owned after encode refusal".into());
        }
        let _retry =
            quanta_index_core::StructuralRequestAdmissionV1::direct(&original, 64, 64 * 1024)
                .map_err(|error| format!("Structural claim was not returned: {error}"))?;
        let _slot = slots
            .acquire(Duration::ZERO, None)
            .map_err(|error| format!("dispatch slot was not returned: {error:?}"))?;
        Ok(())
    })();
    assert_test_ok(&result);
}

#[test]
fn overload_response_encode_failure_has_encode_terminal_event() {
    let result = (|| -> TestRes {
        let (mut client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
        client
            .write_all(&encode_test_frame(18, 4)?)
            .map_err(|err| err.to_string())?;
        let policy = ServerAdmissionPolicy::new(
            1,
            1,
            1,
            Duration::ZERO,
            Duration::from_secs(1),
            Duration::from_secs(1),
        )
        .map_err(|err| err.to_string())?;
        let slots = DispatchSlots::for_policy(policy);
        let _held = slots
            .acquire(Duration::ZERO, None)
            .map_err(|err| format!("first slot must admit: {err:?}"))?;
        let counters = test_counters();
        let reason = handle_connection::<
            TestRequestEnvelope,
            u64,
            FailingResponseEnvelope,
            u64,
            TestDispatcher,
        >(
            server,
            &TestDispatcher,
            &slots,
            policy,
            IpcPlane::Query,
            PeerCredentials {
                uid: 1000,
                gid: 1000,
                pid: None,
            },
            1000,
            2,
            &AtomicBool::new(false),
            &counters,
        );
        let events = counters
            .recent_request_events_v1()
            .map_err(|err| err.to_string())?;
        if !matches!(reason, ConnectionCloseReason::ResponseEncodeFailed(_)) {
            return Err(format!("wrong overload close reason: {reason:?}"));
        }
        if !matches!(events.last(), Some(event) if event.stage == RequestEventStageV1::ResponseEncodeFailed && event.request_id.get() == 18 && event.connection_id == 2)
        {
            return Err(format!("wrong overload terminal event: {events:?}"));
        }
        Ok(())
    })();
    assert_test_ok(&result);
}

#[test]
fn dispatcher_panic_emits_one_terminal_event_and_releases_slot() {
    let result = (|| -> TestRes {
        let (mut client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
        client
            .write_all(&encode_test_frame(19, 4)?)
            .map_err(|err| err.to_string())?;
        let counters = test_counters();
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            handle_connection::<
                TestRequestEnvelope,
                u64,
                TestResponseEnvelope,
                u64,
                PanickingDispatcher,
            >(
                server,
                &PanickingDispatcher,
                &test_slots(),
                test_policy(),
                IpcPlane::Query,
                PeerCredentials {
                    uid: 1000,
                    gid: 1000,
                    pid: None,
                },
                1000,
                3,
                &AtomicBool::new(false),
                &counters,
            )
        }));
        if caught.is_ok() {
            return Err("dispatcher panic was not observed".to_owned());
        }
        let events = counters
            .recent_request_events_v1()
            .map_err(|err| err.to_string())?;
        let terminal = events
            .iter()
            .filter(|event| event.stage == RequestEventStageV1::Panicked)
            .count();
        if terminal != 1
            || !matches!(events.last(), Some(event) if event.request_id.get() == 19 && event.connection_id == 3 && event.stage == RequestEventStageV1::Panicked)
        {
            return Err(format!("panic terminal event invalid: {events:?}"));
        }
        if counters.snapshot().dispatch_in_flight != 0 {
            return Err("panic leaked an in-flight slot".to_owned());
        }
        Ok(())
    })();
    assert_test_ok(&result);
}

/// Disarming a watch on a live peer reports `Stopped`: the wake FD
/// lands at once, the thread is joined, and the budget is untouched.
#[test]
fn peer_watch_disarm_with_a_live_peer_reports_stopped() {
    let result = (|| -> TestRes {
        let (_client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
        let budget = RequestBudgetV1::for_duration(Duration::from_secs(60));
        let (observer, received) = WatchObserver::channel();
        let watch = PeerWatch::arm_with_observer(
            &server,
            budget.cancel_handle(),
            test_counters(),
            observer,
        )
        .map_err(|err| err.to_string())?;
        expect_watch_event(&received, WatchEvent::Armed)?;
        let outcome = watch.disarm()?;
        if outcome != PeerWatchOutcome::Stopped {
            return Err(format!("a live peer disarms Stopped, got {outcome:?}"));
        }
        expect_watch_event(&received, WatchEvent::Stopped)?;
        expect_watch_event(&received, WatchEvent::Joined)?;
        if budget.is_cancelled() {
            return Err("disarming a live peer must not cancel".to_string());
        }
        Ok(())
    })();
    assert_test_ok(&result);
}

/// A peer that closes mid-watch reports `PeerDisconnected`: the hang-up
/// is counted on the watch thread, the budget is cancelled, and a
/// disarm after the close still reports `HungUp`.
#[test]
fn peer_watch_hangup_reports_disconnect_and_cancels() {
    let result = (|| -> TestRes {
        let (client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
        let budget = RequestBudgetV1::for_duration(Duration::from_secs(60));
        let counters = test_counters();
        let (observer, received) = WatchObserver::channel();
        let watch = PeerWatch::arm_with_observer(
            &server,
            budget.cancel_handle(),
            Arc::clone(&counters),
            observer,
        )
        .map_err(|err| err.to_string())?;
        expect_watch_event(&received, WatchEvent::Armed)?;
        drop(client);
        expect_watch_event(&received, WatchEvent::PeerDisconnected)?;
        if !budget.is_cancelled() {
            return Err("a hang-up must cancel the budget".to_string());
        }
        if counters.snapshot().peer_hangup_detected != 1 {
            return Err("a hang-up is detected exactly once".to_string());
        }
        let outcome = watch.disarm()?;
        if outcome != PeerWatchOutcome::HungUp {
            return Err(format!("a closed peer disarms HungUp, got {outcome:?}"));
        }
        expect_watch_event(&received, WatchEvent::Joined)?;
        Ok(())
    })();
    assert_test_ok(&result);
}

/// A panicking watcher is never a successful disarm.
///
/// A watcher that panics after detecting a disconnect must not be
/// reported as a successful `HungUp` or `Stopped` observation. The
/// cancellation callback is the existing owner boundary that can
/// fail on the watcher thread; no production mutation hook is needed.
#[test]
fn peer_watch_thread_failure_is_not_a_successful_disarm() {
    let result = (|| -> TestRes {
        let (client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
        let budget = RequestBudgetV1::for_duration(Duration::from_secs(60));
        let (callback_entered_tx, callback_entered_rx) = mpsc::channel();
        let _failing_waiter = budget.cancel_waiter(Arc::new(move || {
            let _reported = callback_entered_tx.send(());
            panic!("scripted cancellation callback failure");
        }));
        let (observer, received) = WatchObserver::channel();
        let watch = PeerWatch::arm_with_observer(
            &server,
            budget.cancel_handle(),
            test_counters(),
            observer,
        )
        .map_err(|err| err.to_string())?;
        expect_watch_event(&received, WatchEvent::Armed)?;
        drop(client);
        callback_entered_rx
            .recv_timeout(WATCH_EVENT_BOUND)
            .map_err(|err| format!("cancellation callback must enter before disarm: {err}"))?;
        let failure = watch
            .disarm()
            .expect_err("a panicking watcher cannot disarm successfully");
        if !failure.contains("peer watch thread panicked") {
            return Err(format!("watcher failure lost its cause: {failure}"));
        }
        expect_watch_event(&received, WatchEvent::Joined)?;
        Ok(())
    })();
    assert_test_ok(&result);
}

/// A half-close is never a hang-up: the close predates every arm, so
/// each watch's first observation deterministically sees it, and every
/// disarm still reports `Stopped` without cancelling.
#[test]
fn peer_watch_half_close_never_cancels_across_repeated_arms() {
    let result = (|| -> TestRes {
        for _ in 0..8 {
            let (client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
            client
                .shutdown(Shutdown::Write)
                .map_err(|err| err.to_string())?;
            let budget = RequestBudgetV1::for_duration(Duration::from_secs(60));
            let (observer, received) = WatchObserver::channel();
            let watch = PeerWatch::arm_with_observer(
                &server,
                budget.cancel_handle(),
                test_counters(),
                observer,
            )
            .map_err(|err| err.to_string())?;
            // The half-close predates the arm: `Armed` proves the
            // watch observed it and stayed watching.
            expect_watch_event(&received, WatchEvent::Armed)?;
            let outcome = watch.disarm()?;
            if outcome != PeerWatchOutcome::Stopped {
                return Err(format!("a half-close disarms Stopped, got {outcome:?}"));
            }
            expect_watch_event(&received, WatchEvent::Stopped)?;
            expect_watch_event(&received, WatchEvent::Joined)?;
            if budget.is_cancelled() {
                return Err("a half-close must not cancel the budget".to_string());
            }
            drop(client);
        }
        Ok(())
    })();
    assert_test_ok(&result);
}

/// Dropping a watch without disarming — the panicking-dispatcher path —
/// still stops and joins the watcher thread.
#[test]
fn peer_watch_drop_without_disarm_stops_and_joins() {
    let result = (|| -> TestRes {
        let (_client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
        let budget = RequestBudgetV1::for_duration(Duration::from_secs(60));
        let (observer, received) = WatchObserver::channel();
        let watch = PeerWatch::arm_with_observer(
            &server,
            budget.cancel_handle(),
            test_counters(),
            observer,
        )
        .map_err(|err| err.to_string())?;
        expect_watch_event(&received, WatchEvent::Armed)?;
        drop(watch);
        expect_watch_event(&received, WatchEvent::Stopped)?;
        expect_watch_event(&received, WatchEvent::Joined)?;
        if budget.is_cancelled() {
            return Err("dropping a live watch must not cancel".to_string());
        }
        Ok(())
    })();
    assert_test_ok(&result);
}

/// Repeated arm/disarm cycles leave no thread or FD behind: a leak
/// would exhaust the process and fail the run instead of this
/// assertion.
#[test]
fn peer_watch_repeated_arms_leave_no_thread_or_fd_behind() {
    let result = (|| -> TestRes {
        let counters = test_counters();
        for _ in 0..256 {
            let (_client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
            let budget = RequestBudgetV1::for_duration(Duration::from_secs(60));
            let watch = PeerWatch::arm(&server, budget.cancel_handle(), Arc::clone(&counters))
                .map_err(|err| err.to_string())?;
            let outcome = watch.disarm()?;
            if outcome != PeerWatchOutcome::Stopped {
                return Err(format!("a live peer disarms Stopped, got {outcome:?}"));
            }
        }
        if counters.snapshot().peer_hangup_detected != 0 {
            return Err("no hang-up was ever detected".to_string());
        }
        Ok(())
    })();
    assert_test_ok(&result);
}

fn closed_queued_peer_skips_dispatch<E>(frame: &[u8], refuse_slot: bool) -> TestRes
where
    E: RequestEnvelope<u64>,
{
    let policy = ServerAdmissionPolicy::new(
        1,
        1,
        1,
        if refuse_slot {
            Duration::from_millis(100)
        } else {
            Duration::from_secs(5)
        },
        Duration::from_secs(2),
        Duration::from_secs(2),
    )
    .map_err(|error| error.to_string())?;
    let slots = Arc::new(DispatchSlots::for_policy(policy));
    let mut held = Some(
        slots
            .acquire(Duration::ZERO, None)
            .map_err(|error| format!("reserve dispatch slot: {error:?}"))?,
    );
    let (mut client, server) = UnixStream::pair().map_err(|error| error.to_string())?;
    client.write_all(frame).map_err(|error| error.to_string())?;
    let (queued_tx, queued_rx) = mpsc::channel();
    let (resume_tx, resume_rx) = mpsc::channel();
    let capture = DiagnosticContextV1::new(
        DiagnosticCaptureIdV1([19; 16]),
        Arc::new(TraceTestClock),
        Arc::new(QueueWaitSignalSink {
            entered: queued_tx,
            resume: refuse_slot.then(|| std::sync::Mutex::new(resume_rx)),
        }),
    );
    let counters = test_counters();
    let calls = Arc::new(AtomicUsize::new(0));
    let worker_counters = Arc::clone(&counters);
    let worker_calls = Arc::clone(&calls);
    let worker_slots = Arc::clone(&slots);
    let handle = thread::spawn(move || {
        super::handle_connection_traced::<E, u64, TestResponseEnvelope, u64, CountingDispatcher>(
            &super::ConnectionStream::new(server),
            &CountingDispatcher(worker_calls),
            &worker_slots,
            policy,
            IpcPlane::Query,
            PeerCredentials {
                uid: 0,
                gid: 0,
                pid: None,
            },
            0,
            1,
            &AtomicBool::new(false),
            &worker_counters,
            Some(&capture),
        )
    });
    // The only dispatch slot remains held after this queue-span signal.
    queued_rx
        .recv_timeout(Duration::from_secs(5))
        .map_err(|error| format!("request did not enter the dispatch queue: {error}"))?;
    drop(client);
    if refuse_slot {
        resume_tx.send(()).map_err(|error| error.to_string())?;
    } else {
        drop(held.take());
    }
    let reason = handle
        .join()
        .map_err(|panic| format!("server thread panicked: {panic:?}"))?;
    drop(held);
    if !matches!(reason, ConnectionCloseReason::PeerClosed) {
        return Err(format!("closed queued peer got {reason:?}"));
    }
    if calls.load(Ordering::Acquire) != 0 {
        return Err("closed queued peer reached dispatcher".into());
    }
    if slots.in_flight() != 0 {
        return Err("closed queued peer retained its dispatch slot".into());
    }
    let snapshot = counters.snapshot();
    if snapshot.dispatch_in_flight != 0
        || snapshot.requests_dispatched != 0
        || snapshot.requests_overloaded != 0
        || snapshot.response_bytes != 0
        || snapshot.peer_hangup_detected != 0
    {
        return Err(format!(
            "pre-dispatch close changed dispatch counters: {snapshot:?}"
        ));
    }
    let events = counters
        .recent_request_events_v1()
        .map_err(|error| error.to_string())?;
    if !matches!(events.last(), Some(event) if event.stage == RequestEventStageV1::PeerCancelled)
        || events
            .iter()
            .any(|event| event.stage == RequestEventStageV1::DispatchStarted)
    {
        return Err(format!(
            "pre-dispatch close event sequence invalid: {events:?}"
        ));
    }
    Ok(())
}

#[test]
fn closed_queued_one_shot_peer_never_enters_dispatcher() {
    let result = encode_test_frame(71, 3)
        .and_then(|frame| closed_queued_peer_skips_dispatch::<TestRequestEnvelope>(&frame, false));
    assert_test_ok(&result);
}

#[test]
fn closed_queued_stream_peer_never_enters_dispatcher() {
    assert_eq!(
        encode_request(&StreamingTestRequestEnvelope(test_request(72, 3)))
            .expect("streaming envelope frame"),
        encode_request(&test_request(72, 3)).expect("inner envelope frame"),
    );
    let result = encode_request(&StreamingTestRequestEnvelope(test_request(72, 3)))
        .map_err(|error| error.to_string())
        .and_then(|frame| {
            closed_queued_peer_skips_dispatch::<StreamingTestRequestEnvelope>(&frame, false)
        });
    assert_test_ok(&result);
}

#[test]
fn closed_queued_refused_peer_has_no_overload_or_response() {
    let result = encode_test_frame(73, 3)
        .and_then(|frame| closed_queued_peer_skips_dispatch::<TestRequestEnvelope>(&frame, true));
    assert_test_ok(&result);
}

#[test]
fn queued_client_deadline_expiry_has_no_overload_or_response() {
    let result = (|| -> TestRes {
        let policy = ServerAdmissionPolicy::new(
            1,
            1,
            1,
            Duration::from_secs(5),
            Duration::from_secs(2),
            Duration::from_secs(2),
        )
        .map_err(|error| error.to_string())?;
        let slots = Arc::new(DispatchSlots::for_policy(policy));
        let held = slots
            .acquire(Duration::ZERO, None)
            .map_err(|error| format!("reserve dispatch slot: {error:?}"))?;
        let (mut client, server) = UnixStream::pair().map_err(|error| error.to_string())?;
        let (queued_tx, queued_rx) = mpsc::channel();
        let capture = DiagnosticContextV1::new(
            DiagnosticCaptureIdV1([20; 16]),
            Arc::new(TraceTestClock),
            Arc::new(QueueWaitSignalSink {
                entered: queued_tx,
                resume: None,
            }),
        );
        let counters = test_counters();
        let calls = Arc::new(AtomicUsize::new(0));
        let worker_counters = Arc::clone(&counters);
        let worker_calls = Arc::clone(&calls);
        let worker_slots = Arc::clone(&slots);
        let handle = thread::spawn(move || {
            super::handle_connection_traced::<
                TestRequestEnvelope,
                u64,
                TestResponseEnvelope,
                u64,
                CountingDispatcher,
            >(
                &super::ConnectionStream::new(server),
                &CountingDispatcher(worker_calls),
                &worker_slots,
                policy,
                IpcPlane::Query,
                PeerCredentials {
                    uid: 0,
                    gid: 0,
                    pid: None,
                },
                0,
                1,
                &AtomicBool::new(false),
                &worker_counters,
                Some(&capture),
            )
        });
        client
            .write_all(&super::REQUEST_DEADLINE_PREFACE_V1)
            .map_err(|error| error.to_string())?;
        let mut ack = [0; 4];
        client
            .read_exact(&mut ack)
            .map_err(|error| error.to_string())?;
        if ack != super::REQUEST_DEADLINE_ACK_V1 {
            return Err(format!("unexpected deadline acknowledgement: {ack:?}"));
        }
        let remaining = Duration::from_millis(200);
        let remaining_nanos = u64::try_from(remaining.as_nanos())
            .map_err(|error| format!("QDL1 deadline overflow: {error}"))?;
        client
            .write_all(&remaining_nanos.to_be_bytes())
            .map_err(|error| error.to_string())?;
        client
            .write_all(&encode_test_frame(74, 3)?)
            .map_err(|error| error.to_string())?;
        queued_rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|error| format!("QDL1 request did not enter the queue: {error}"))?;
        let reason = handle
            .join()
            .map_err(|panic| format!("server thread panicked: {panic:?}"))?;
        drop(held);
        if !matches!(
            reason,
            ConnectionCloseReason::RequestDecodeFailed(IpcError::ClientIoDeadlineElapsed)
        ) {
            return Err(format!("expired queued QDL1 request got {reason:?}"));
        }
        if client.read(&mut [0]).map_err(|error| error.to_string())? != 0 {
            return Err("expired queued QDL1 request received a response".into());
        }
        let snapshot = counters.snapshot();
        if calls.load(Ordering::Acquire) != 0
            || snapshot.requests_dispatched != 0
            || snapshot.requests_overloaded != 0
            || snapshot.response_bytes != 0
        {
            return Err(format!(
                "expired queued QDL1 accounting drifted: {snapshot:?}"
            ));
        }
        Ok(())
    })();
    assert_test_ok(&result);
}

mod native_overload_deadline {
    use super::*;
    use quanta_index_contract::native_protocol::{
        NativeIndexErrorCode, NativeIndexRequest, NativeIndexRequestEnvelope, NativeIndexResponse,
        NativeIndexResponseEnvelope,
    };

    const QDL1_BUDGET: Duration = Duration::from_secs(1);

    struct ResponseAdmission {
        delay: Duration,
        entered: AtomicBool,
    }

    impl IpcDispatcher<NativeIndexRequest, NativeIndexResponse> for ResponseAdmission {
        fn dispatch(
            &self,
            _context: &super::super::DispatchContextV1,
            _request: NativeIndexRequest,
            _budget: &RequestBudgetV1,
        ) -> NativeIndexResponse {
            panic!("request with a held sole slot reached dispatch");
        }

        fn reserve_response_memory(
            &self,
            _budget: &RequestBudgetV1,
            bytes: u64,
        ) -> Result<Option<quanta_index_core::index::MemoryLease>, IpcError> {
            self.entered.store(bytes != 0, Ordering::Release);
            thread::sleep(self.delay);
            Ok(None)
        }
    }

    fn round_trip(delay: Duration) -> Result<(ConnectionCloseReason, Vec<u8>), String> {
        let policy = ServerAdmissionPolicy::new(
            1,
            1,
            1,
            Duration::from_millis(20),
            Duration::from_secs(5),
            Duration::from_secs(5),
        )
        .map_err(|error| error.to_string())?;
        let slots = DispatchSlots::for_policy(policy);
        let _held = slots
            .acquire(Duration::ZERO, None)
            .map_err(|error| format!("reserve dispatch slot: {error:?}"))?;
        let counters = test_counters();
        let dispatcher = ResponseAdmission {
            delay,
            entered: AtomicBool::new(false),
        };
        let request = encode_request(&NativeIndexRequestEnvelope {
            request_id: 75,
            payload: NativeIndexRequest::ObserveCandidateInstallationV1,
        })
        .map_err(|error| error.to_string())?;
        let duration = u64::try_from(QDL1_BUDGET.as_nanos())
            .map_err(|error| format!("QDL1 deadline overflow: {error}"))?;
        let (reason, wire) = thread::scope(|scope| {
            let (mut client, stream) = UnixStream::pair().map_err(|error| error.to_string())?;
            client
                .set_read_timeout(Some(Duration::from_secs(5)))
                .map_err(|error| error.to_string())?;
            let worker = scope.spawn(|| {
                handle_connection::<
                    NativeIndexRequestEnvelope,
                    NativeIndexRequest,
                    NativeIndexResponseEnvelope,
                    NativeIndexResponse,
                    ResponseAdmission,
                >(
                    stream,
                    &dispatcher,
                    &slots,
                    policy,
                    IpcPlane::Query,
                    PeerCredentials {
                        uid: 0,
                        gid: 0,
                        pid: None,
                    },
                    0,
                    1,
                    &AtomicBool::new(false),
                    &counters,
                )
            });
            client
                .write_all(&super::super::REQUEST_DEADLINE_PREFACE_V1)
                .map_err(|error| error.to_string())?;
            let mut ack = [0; 4];
            client
                .read_exact(&mut ack)
                .map_err(|error| error.to_string())?;
            if ack != super::super::REQUEST_DEADLINE_ACK_V1 {
                return Err(format!("unexpected deadline acknowledgement: {ack:?}"));
            }
            client
                .write_all(&duration.to_be_bytes())
                .and_then(|()| client.write_all(&request))
                .and_then(|()| client.shutdown(Shutdown::Write))
                .map_err(|error| error.to_string())?;
            let mut wire = Vec::new();
            let _bytes = client
                .read_to_end(&mut wire)
                .map_err(|error| error.to_string())?;
            let reason = worker
                .join()
                .map_err(|panic| format!("server panicked: {panic:?}"))?;
            Ok((reason, wire))
        })?;
        let snapshot = counters.snapshot();
        if !dispatcher.entered.load(Ordering::Acquire)
            || snapshot.requests_dispatched != 0
            || snapshot.requests_overloaded != 1
            || u64::try_from(wire.len()).ok() != Some(snapshot.response_bytes)
        {
            return Err(format!(
                "overload response missed the admission fixture: {reason:?}, {snapshot:?}"
            ));
        }
        Ok((reason, wire))
    }

    #[test]
    fn expires_during_response_memory_admission() -> TestRes {
        // The server has already decoded QDL1 before invoking memory admission.
        // Holding admission for the whole transmitted duration crosses that deadline.
        let (reason, wire) = round_trip(QDL1_BUDGET)?;
        if !wire.is_empty() {
            let response: NativeIndexResponseEnvelope =
                decode_response(&mut wire.as_slice()).map_err(|error| error.to_string())?;
            return Err(format!(
                "overload escaped QDL1 with {} bytes: {response:?}",
                wire.len()
            ));
        }
        if !matches!(reason, ConnectionCloseReason::ResponseEncodeFailed(IpcError::Io(error)) if error.kind() == std::io::ErrorKind::TimedOut)
        {
            return Err("response admission crossed QDL1 without an encode timeout".into());
        }
        Ok(())
    }

    #[test]
    fn delivers_typed_overload_before_deadline() -> TestRes {
        let (reason, wire) = round_trip(Duration::ZERO)?;
        let response: NativeIndexResponseEnvelope =
            decode_response(&mut wire.as_slice()).map_err(|error| error.to_string())?;
        if !matches!(reason, ConnectionCloseReason::PeerClosed)
            || response.request_id != 75
            || !matches!(response.payload, NativeIndexResponse::Error(error) if error.code == NativeIndexErrorCode::Overloaded)
        {
            return Err("admissible overload lost its native response or request ID".into());
        }
        Ok(())
    }
}

/// A mid-dispatch hang-up cancels the request's budget (QI-BB-002).
///
/// The peer watch notices the hang-up, the dispatcher sees the
/// cancellation at its next checkpoint, and the connection closes as a
/// hang-up instead of a failed write.
/// A peer that sent its request and shut its write side is waiting for
/// the response, not gone: the watch must not cancel it, and the
/// response must still cross the wire. The never-cancel invariant
/// itself is proven at the owner level across repeated deterministic
/// arms; this test keeps the wiring: the response still crosses and
/// the close reason stays honest.
#[test]
fn a_half_closed_peer_is_not_a_hang_up_and_still_gets_its_response() {
    let result = (|| -> TestRes {
        let (mut client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
        let frame = encode_test_frame(7, 3)?;
        client.write_all(&frame).map_err(|err| err.to_string())?;
        client
            .shutdown(Shutdown::Write)
            .map_err(|err| err.to_string())?;

        let (entered_tx, entered_rx) = mpsc::channel();
        let gate = Arc::new(Barrier::new(2));
        let observed_cancel = Arc::new(AtomicBool::new(false));
        let dispatcher = HalfCloseDispatcher {
            entered: entered_tx,
            gate: Arc::clone(&gate),
            observed_cancel: Arc::clone(&observed_cancel),
        };
        let handle = thread::spawn(move || {
            handle_connection::<
                TestRequestEnvelope,
                u64,
                TestResponseEnvelope,
                u64,
                HalfCloseDispatcher,
            >(
                server,
                &dispatcher,
                &test_slots(),
                test_policy(),
                IpcPlane::Query,
                PeerCredentials {
                    uid: 0,
                    gid: 0,
                    pid: None,
                },
                0,
                1,
                &AtomicBool::new(false),
                &test_counters(),
            )
        });
        entered_rx
            .recv()
            .map_err(|err| format!("test must observe dispatcher entry: {err}"))?;
        let _wait = gate.wait();

        let response = decode_response::<TestResponseEnvelope, _>(&mut client)
            .map_err(|err| format!("a half-closed peer must still get its response: {err}"))?;
        if response
            != (TestResponseEnvelope {
                request_id: 7,
                payload: 4,
            })
        {
            return Err(format!("unexpected response: {response:?}"));
        }
        if observed_cancel.load(Ordering::Acquire) {
            return Err("a half-close must not cancel the budget".to_string());
        }
        let reason = handle
            .join()
            .map_err(|join_err| format!("server thread panicked: {join_err:?}"))?;
        if !matches!(reason, ConnectionCloseReason::PeerClosed) {
            return Err(format!("unexpected close reason: {reason:?}"));
        }
        Ok(())
    })();
    assert_test_ok(&result);
}

#[test]
fn a_pipelined_live_peer_passes_the_pre_dispatch_probe_twice() {
    let result = (|| -> TestRes {
        let (mut client, server) = UnixStream::pair().map_err(|error| error.to_string())?;
        client
            .write_all(&encode_test_frame(81, 3)?)
            .map_err(|error| error.to_string())?;
        client
            .write_all(&encode_test_frame(82, 4)?)
            .map_err(|error| error.to_string())?;
        client
            .shutdown(Shutdown::Write)
            .map_err(|error| error.to_string())?;
        let counters = test_counters();
        let worker_counters = Arc::clone(&counters);
        let handle = thread::spawn(move || {
            handle_connection::<TestRequestEnvelope, u64, TestResponseEnvelope, u64, TestDispatcher>(
                server,
                &TestDispatcher,
                &test_slots(),
                test_policy(),
                IpcPlane::Query,
                PeerCredentials {
                    uid: 0,
                    gid: 0,
                    pid: None,
                },
                0,
                1,
                &AtomicBool::new(false),
                &worker_counters,
            )
        });
        for (request_id, payload) in [(81, 4), (82, 5)] {
            let response = decode_response::<TestResponseEnvelope, _>(&mut client)
                .map_err(|error| error.to_string())?;
            if response
                != (TestResponseEnvelope {
                    request_id,
                    payload,
                })
            {
                return Err(format!("pipelined response changed: {response:?}"));
            }
        }
        let reason = handle
            .join()
            .map_err(|panic| format!("server thread panicked: {panic:?}"))?;
        if !matches!(reason, ConnectionCloseReason::PeerClosed)
            || counters.snapshot().requests_dispatched != 2
        {
            return Err(format!("live pipeline did not dispatch twice: {reason:?}"));
        }
        Ok(())
    })();
    assert_test_ok(&result);
}

#[test]
fn a_peer_that_hangs_up_mid_dispatch_cancels_the_budget() {
    let result = (|| -> TestRes {
        let (mut client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
        let frame = encode_test_frame(9, 1)?;
        client.write_all(&frame).map_err(|err| err.to_string())?;

        let (entered_tx, entered_rx) = mpsc::channel();
        let gate = Arc::new(Barrier::new(2));
        let observed_cancel = Arc::new(AtomicBool::new(false));
        let dispatcher = BlockingDispatcher {
            entered: entered_tx,
            gate: Arc::clone(&gate),
            observed_cancel: Arc::clone(&observed_cancel),
        };
        let counters = test_counters();
        let worker_counters = Arc::clone(&counters);
        let handle = thread::spawn(move || {
            handle_connection::<
                TestRequestEnvelope,
                u64,
                TestResponseEnvelope,
                u64,
                BlockingDispatcher,
            >(
                server,
                &dispatcher,
                &test_slots(),
                test_policy(),
                IpcPlane::Query,
                PeerCredentials {
                    uid: 0,
                    gid: 0,
                    pid: None,
                },
                0,
                1,
                &AtomicBool::new(false),
                &worker_counters,
            )
        });

        entered_rx.recv().map_err(|err| {
            format!("test must observe request decode before closing peer: {err}")
        })?;
        drop(client);
        let _wait = gate.wait();

        let reason = handle
            .join()
            .map_err(|join_err| format!("server thread panicked: {join_err:?}"))?;
        if !observed_cancel.load(Ordering::Acquire) {
            return Err("dispatcher never saw the peer's hang-up on its budget".to_string());
        }
        let events = counters
            .recent_request_events_v1()
            .map_err(|error| error.to_string())?;
        if !matches!(events.last(), Some(event) if event.stage == RequestEventStageV1::PeerCancelled && event.request_id.get() == 9)
        {
            return Err(format!("peer cancellation event missing: {events:?}"));
        }
        if matches!(reason, ConnectionCloseReason::PeerClosed) {
            return Ok(());
        }
        Err(format!("unexpected close reason: {reason:?}"))
    })();
    assert_test_ok(&result);
}

#[test]
fn handle_connection_surfaces_a_failed_peer_watch() {
    let result = (|| -> TestRes {
        let (mut client, server) = UnixStream::pair().map_err(|err| err.to_string())?;
        client
            .write_all(&encode_test_frame(11, 1)?)
            .map_err(|err| err.to_string())?;
        let (entered_tx, entered_rx) = mpsc::channel();
        let (callback_tx, callback_rx) = mpsc::channel();
        let gate = Arc::new(Barrier::new(2));
        let dispatcher = FailingWatchDispatcher {
            entered: entered_tx,
            gate: Arc::clone(&gate),
            callback_entered: callback_tx,
        };
        let handle = thread::spawn(move || {
            handle_connection::<
                TestRequestEnvelope,
                u64,
                TestResponseEnvelope,
                u64,
                FailingWatchDispatcher,
            >(
                server,
                &dispatcher,
                &test_slots(),
                test_policy(),
                IpcPlane::Query,
                PeerCredentials {
                    uid: 0,
                    gid: 0,
                    pid: None,
                },
                0,
                1,
                &AtomicBool::new(false),
                &test_counters(),
            )
        });
        entered_rx
            .recv_timeout(Duration::from_secs(10))
            .map_err(|error| format!("dispatcher entry was not observed: {error}"))?;
        drop(client);
        callback_rx
            .recv_timeout(Duration::from_secs(10))
            .map_err(|error| format!("watcher failure was not observed: {error}"))?;
        let _released = gate.wait();
        let reason = handle
            .join()
            .map_err(|panic| format!("connection thread panicked: {panic:?}"))?;
        if !matches!(&reason, ConnectionCloseReason::PeerWatchFailed(message) if message.contains("peer watch thread panicked"))
        {
            return Err(format!(
                "watcher failure must close the connection typed: {reason:?}"
            ));
        }
        Ok(())
    })();
    assert_test_ok(&result);
}

#[test]
fn response_write_cancellation_cannot_undo_a_complete_frame() -> TestRes {
    let frame = b"\x12\x34";
    for (expected, complete) in [(b"\x12".as_slice(), false), (frame.as_slice(), true)] {
        let (mut writer, mut reader) = UnixStream::pair().map_err(|err| err.to_string())?;
        let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
        let cancellation = budget.cancel_handle();
        let outcome = super::write_response_frame_before(frame, &budget, |bytes, timeout| {
            if bytes != frame {
                return Err(std::io::Error::other("unexpected write after cancellation"));
            }
            writer.set_write_timeout(Some(timeout))?;
            writer.write_all(expected)?;
            cancellation.cancel();
            Ok(expected.len())
        });
        drop(writer);
        let mut received = Vec::new();
        let _read = reader
            .read_to_end(&mut received)
            .map_err(|err| err.to_string())?;
        if received != expected {
            return Err(format!(
                "unexpected bytes: {received:?}, expected {expected:?}"
            ));
        }
        match (complete, outcome) {
            (true, Ok(())) => (),
            (false, Err(err)) if err.kind() == std::io::ErrorKind::Interrupted => (),
            (_, outcome) => {
                return Err(format!(
                    "complete={complete}, unexpected outcome: {outcome:?}"
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn response_write_original_cancel_releases_a_blocked_socket() -> TestRes {
    let (stream, mut reader) = UnixStream::pair().map_err(|error| error.to_string())?;
    rustix::net::sockopt::set_socket_send_buffer_size(&stream, 4096)
        .map_err(|error| error.to_string())?;
    reader
        .set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(|error| error.to_string())?;
    let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
    let cancel = budget.cancel_handle();
    let (entered, started) = mpsc::channel();
    let writer = thread::spawn(move || {
        let bytes = vec![0; 4 * 1024 * 1024];
        let _sent = entered.send(());
        super::write_all_before(&stream, &bytes, &budget)
    });
    started
        .recv_timeout(Duration::from_secs(2))
        .map_err(|error| error.to_string())?;
    reader
        .read_exact(&mut [0])
        .map_err(|error| error.to_string())?;
    cancel.cancel();
    let outcome = writer
        .join()
        .map_err(|_panic| "writer panicked".to_string())?;
    if !matches!(outcome, Err(error) if error.kind() == std::io::ErrorKind::Interrupted) {
        return Err("original response cancellation did not interrupt write".into());
    }
    Ok(())
}

#[test]
fn response_write_slow_reader_cannot_restart_absolute_deadline() -> TestRes {
    let (stream, mut reader) = UnixStream::pair().map_err(|error| error.to_string())?;
    let budget = RequestBudgetV1::for_duration(Duration::from_millis(150));
    let deadline = budget.deadline();
    let slow = thread::spawn(move || {
        let _timeout = reader.set_read_timeout(Some(Duration::from_secs(2)));
        let mut byte = [0];
        while Instant::now() < deadline && matches!(reader.read(&mut byte), Ok(1)) {
            thread::sleep(Duration::from_millis(10));
        }
        let _closed = reader.shutdown(Shutdown::Both);
    });
    let bytes = vec![0; 4 * 1024 * 1024];
    let outcome = super::write_all_before(&stream, &bytes, &budget);
    drop(stream);
    slow.join()
        .map_err(|_panic| "reader panicked".to_string())?;
    if outcome.is_ok() || Instant::now() < deadline {
        return Err("trickling reader extended the response deadline".into());
    }
    Ok(())
}

// The response is computed after the request deadline. Only the typed terminal
// error may use a fresh, bounded reply phase; the ordinary success above keeps
// its original deadline and remains a no-frame regression.
struct LateTerminalQueryDispatcher {
    code: quanta_index_contract::SearchPlaneErrorCodeV2,
    original_deadline_observed: Arc<AtomicBool>,
    response_memory_observed: Arc<AtomicBool>,
}

impl
    IpcDispatcher<
        quanta_index_contract::SearchPlaneQueryIpcRequest,
        quanta_index_contract::SearchPlaneQueryIpcResponse,
    > for LateTerminalQueryDispatcher
{
    fn dispatch(
        &self,
        context: &super::DispatchContextV1,
        _request: quanta_index_contract::SearchPlaneQueryIpcRequest,
        budget: &RequestBudgetV1,
    ) -> quanta_index_contract::SearchPlaneQueryIpcResponse {
        while budget.checkpoint("late-terminal-query").is_ok() {
            thread::yield_now();
        }
        self.original_deadline_observed
            .store(Instant::now() > budget.deadline(), Ordering::Release);
        if self.code == quanta_index_contract::SearchPlaneErrorCodeV2::RequestCancelled {
            context.cancellation.cancel();
        }
        quanta_index_contract::SearchPlaneQueryIpcResponse::Error(
            quanta_index_contract::SearchPlaneIpcError {
                code: self.code,
                message: "terminal query interruption".to_string(),
                repair: None,
            },
        )
    }

    fn reserve_response_memory(
        &self,
        budget: &RequestBudgetV1,
        bytes: u64,
    ) -> Result<Option<quanta_index_core::index::MemoryLease>, IpcError> {
        self.response_memory_observed.store(
            bytes > 0 && budget.checkpoint("late-terminal-response-memory").is_ok(),
            Ordering::Release,
        );
        Ok(None)
    }
}

fn late_terminal_query_round_trip(code: quanta_index_contract::SearchPlaneErrorCodeV2) -> TestRes {
    use quanta_index_contract::{
        CurrentGenerationRequest, RepoId, RevisionId, SearchPlaneQueryIpcRequest,
        SearchPlaneQueryIpcRequestEnvelope, SearchPlaneQueryIpcResponse,
        SearchPlaneQueryIpcResponseEnvelope, SearchPlaneTrackKind,
    };

    let policy = ServerAdmissionPolicy::new(
        1,
        1,
        1,
        Duration::from_secs(1),
        Duration::from_millis(25),
        Duration::from_secs(2),
    )
    .map_err(|error| error.to_string())?;
    let (stream, mut client) = UnixStream::pair().map_err(|error| error.to_string())?;
    client
        .set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(|error| error.to_string())?;
    let original_deadline_observed = Arc::new(AtomicBool::new(false));
    let response_memory_observed = Arc::new(AtomicBool::new(false));
    let dispatcher = LateTerminalQueryDispatcher {
        code,
        original_deadline_observed: Arc::clone(&original_deadline_observed),
        response_memory_observed: Arc::clone(&response_memory_observed),
    };
    let counters = test_counters();
    let server_counters = Arc::clone(&counters);
    let server = thread::spawn(move || {
        handle_connection::<
            SearchPlaneQueryIpcRequestEnvelope,
            SearchPlaneQueryIpcRequest,
            SearchPlaneQueryIpcResponseEnvelope,
            SearchPlaneQueryIpcResponse,
            LateTerminalQueryDispatcher,
        >(
            stream,
            &dispatcher,
            &DispatchSlots::for_policy(policy),
            policy,
            IpcPlane::Query,
            PeerCredentials {
                uid: 1000,
                gid: 1000,
                pid: None,
            },
            1000,
            1,
            &AtomicBool::new(false),
            &server_counters,
        )
    });
    let request = SearchPlaneQueryIpcRequestEnvelope {
        request_id: 73,
        diagnostic_attempt: quanta_index_contract::DiagnosticAttemptFieldV1::Absent,
        payload: SearchPlaneQueryIpcRequest::ResolveActiveGeneration(CurrentGenerationRequest {
            repo_id: RepoId::new("terminal-reply").map_err(|error| error.to_string())?,
            revision_id: RevisionId::new("r1").map_err(|error| error.to_string())?,
            track: SearchPlaneTrackKind::Lexical,
        }),
    };
    client
        .write_all(&encode_request(&request).map_err(|error| error.to_string())?)
        .map_err(|error| error.to_string())?;
    let response: SearchPlaneQueryIpcResponseEnvelope =
        decode_response(&mut client).map_err(|error| error.to_string())?;
    drop(client);
    let reason = server
        .join()
        .map_err(|_panic_payload| "server panicked".to_string())?;
    if response.request_id != 73
        || !matches!(&response.payload, SearchPlaneQueryIpcResponse::Error(error) if error.code == code && error.message == "terminal query interruption")
        || !original_deadline_observed.load(Ordering::Acquire)
        || !response_memory_observed.load(Ordering::Acquire)
        || !matches!(reason, ConnectionCloseReason::PeerClosed)
        || counters.snapshot().response_bytes == 0
    {
        return Err(format!(
            "terminal query reply mismatch: response={response:?}, reason={reason:?}, original_expired={}, memory_hook={}, counters={:?}",
            original_deadline_observed.load(Ordering::Acquire),
            response_memory_observed.load(Ordering::Acquire),
            counters.snapshot(),
        ));
    }
    Ok(())
}

#[test]
fn late_query_deadline_reply_preserves_typed_id_and_memory_hook() -> TestRes {
    late_terminal_query_round_trip(
        quanta_index_contract::SearchPlaneErrorCodeV2::RequestDeadlineExceeded,
    )
}

#[test]
fn late_query_cancel_reply_preserves_typed_id_and_memory_hook() -> TestRes {
    late_terminal_query_round_trip(quanta_index_contract::SearchPlaneErrorCodeV2::RequestCancelled)
}

#[derive(Clone, Copy)]
enum LateIngestReply {
    SearchCorpusReceipt,
    HistoryReceipt,
    Refusal(quanta_index_contract::SearchPlaneErrorCodeV2),
}

struct LateIngestDispatcher {
    reply: LateIngestReply,
    original_deadline_observed: Arc<AtomicBool>,
    response_memory_observed: Arc<AtomicBool>,
}

impl
    IpcDispatcher<
        quanta_index_contract::SearchPlaneIngestIpcRequest,
        quanta_index_contract::SearchPlaneIngestIpcResponse,
    > for LateIngestDispatcher
{
    fn dispatch(
        &self,
        _context: &super::DispatchContextV1,
        _request: quanta_index_contract::SearchPlaneIngestIpcRequest,
        budget: &RequestBudgetV1,
    ) -> quanta_index_contract::SearchPlaneIngestIpcResponse {
        use quanta_index_contract::{
            BatchPublishReceipt, GenerationSnapshot, ManifestGeneration, RepoId, RevisionId,
            SearchCorpusPublishOutcome, SearchPlaneIngestIpcResponse, SearchPlaneTrackKind,
            SourcePublicationBinding, SourcePublicationEvent,
        };
        while budget.checkpoint("late-ingest-receipt").is_ok() {
            thread::yield_now();
        }
        self.original_deadline_observed
            .store(Instant::now() > budget.deadline(), Ordering::Release);
        let semantic_content = match self.reply {
            LateIngestReply::SearchCorpusReceipt => {
                Some(quanta_index_contract::SemanticContentRootsV1 {
                    row_root_digest: format!("sha256:{}", "0".repeat(64)),
                    membership_root_digest: format!("sha256:{}", "1".repeat(64)),
                })
            }
            LateIngestReply::HistoryReceipt | LateIngestReply::Refusal(_) => None,
        };
        let receipt = BatchPublishReceipt {
            generation: ManifestGeneration::new(7),
            manifest_digest: Some("manifest:fixed".to_string()),
            batch_digest: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
                .to_string(),
            accepted_replace_scopes: 1,
            accepted_tombstone_scopes: 0,
            accepted_semantic_replace_scopes: 0,
            accepted_semantic_tombstone_scopes: 0,
            accepted_clear_surfaces: 0,
            sealed: true,
            applied: true,
            durable_sequence: 11,
            semantic_content,
        };
        match self.reply {
            LateIngestReply::SearchCorpusReceipt => {
                SearchPlaneIngestIpcResponse::SearchCorpusReceipt(SearchCorpusPublishOutcome {
                    upload_cleanup: None,
                    publication: SourcePublicationBinding {
                        event: SourcePublicationEvent {
                            stream_id: "terminal-test".to_string(),
                            event_id: "event-1".to_string(),
                            expected_base_event_id: None,
                            payload_sha256: [1; 32],
                        },
                        target: GenerationSnapshot {
                            repo_id: RepoId::new("terminal-reply").expect("fixed test repo id"),
                            revision_id: RevisionId::new("r1").expect("fixed test revision id"),
                            track: SearchPlaneTrackKind::Lexical,
                            manifest_generation: ManifestGeneration::new(7),
                            manifest_digest: "manifest:fixed".to_string(),
                        },
                        batch_digest: receipt.batch_digest.clone(),
                    },
                    receipt,
                    observation: None,
                })
            }
            LateIngestReply::HistoryReceipt => {
                SearchPlaneIngestIpcResponse::HistoryReceipt(receipt)
            }
            LateIngestReply::Refusal(code) => {
                SearchPlaneIngestIpcResponse::Error(quanta_index_contract::SearchPlaneIpcError {
                    code,
                    message: "closed ingest refusal".to_string(),
                    repair: None,
                })
            }
        }
    }

    fn reserve_response_memory(
        &self,
        budget: &RequestBudgetV1,
        bytes: u64,
    ) -> Result<Option<quanta_index_core::index::MemoryLease>, IpcError> {
        self.response_memory_observed.store(
            bytes > 0 && budget.checkpoint("late-ingest-response-memory").is_ok(),
            Ordering::Release,
        );
        Ok(None)
    }
}

fn late_ingest_reply_case(reply: LateIngestReply) -> TestRes {
    use quanta_index_contract::{
        SearchPlaneIngestIpcRequest, SearchPlaneIngestIpcRequestEnvelope,
        SearchPlaneIngestIpcResponse, SearchPlaneIngestIpcResponseEnvelope,
        SourcePublicationUploadIdentity,
    };

    let policy = ServerAdmissionPolicy::new(
        1,
        1,
        1,
        Duration::from_secs(1),
        Duration::from_millis(25),
        Duration::from_secs(2),
    )
    .map_err(|error| error.to_string())?;
    let (stream, mut client) = UnixStream::pair().map_err(|error| error.to_string())?;
    client
        .set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(|error| error.to_string())?;
    let original_deadline_observed = Arc::new(AtomicBool::new(false));
    let response_memory_observed = Arc::new(AtomicBool::new(false));
    let dispatcher = LateIngestDispatcher {
        reply,
        original_deadline_observed: Arc::clone(&original_deadline_observed),
        response_memory_observed: Arc::clone(&response_memory_observed),
    };
    let counters = test_counters();
    let server_counters = Arc::clone(&counters);
    let server = thread::spawn(move || {
        handle_connection::<
            SearchPlaneIngestIpcRequestEnvelope,
            SearchPlaneIngestIpcRequest,
            SearchPlaneIngestIpcResponseEnvelope,
            SearchPlaneIngestIpcResponse,
            LateIngestDispatcher,
        >(
            stream,
            &dispatcher,
            &DispatchSlots::for_policy(policy),
            policy,
            IpcPlane::Ingest,
            PeerCredentials {
                uid: 1000,
                gid: 1000,
                pid: None,
            },
            1000,
            1,
            &AtomicBool::new(false),
            &server_counters,
        )
    });
    let request = SearchPlaneIngestIpcRequestEnvelope {
        request_id: 74,
        diagnostic_attempt: quanta_index_contract::DiagnosticAttemptFieldV1::Absent,
        payload: SearchPlaneIngestIpcRequest::DiscardSourcePublicationUpload(
            SourcePublicationUploadIdentity {
                body_sha256: [0; 32],
                body_bytes: 0,
            },
        ),
    };
    client
        .write_all(&encode_request(&request).map_err(|error| error.to_string())?)
        .map_err(|error| error.to_string())?;
    let result = match reply {
        LateIngestReply::SearchCorpusReceipt => {
            let response: SearchPlaneIngestIpcResponseEnvelope =
                decode_response(&mut client).map_err(|error| error.to_string())?;
            if response.request_id != 74
                || !matches!(&response.payload, SearchPlaneIngestIpcResponse::SearchCorpusReceipt(outcome) if outcome.receipt.durable_sequence == 11 && outcome.publication.target.manifest_digest == "manifest:fixed")
            {
                return Err(format!("late durable receipt changed: {response:?}"));
            }
            true
        }
        LateIngestReply::HistoryReceipt => {
            let mut one = [0];
            matches!(client.read(&mut one), Ok(0))
        }
        LateIngestReply::Refusal(expected) => {
            let response: SearchPlaneIngestIpcResponseEnvelope =
                decode_response(&mut client).map_err(|error| error.to_string())?;
            if response.request_id != 74
                || !matches!(&response.payload, SearchPlaneIngestIpcResponse::Error(error)
                    if error.code == expected && error.message == "closed ingest refusal")
            {
                return Err(format!("late ingest refusal changed: {response:?}"));
            }
            true
        }
    };
    drop(client);
    let reason = server
        .join()
        .map_err(|_panic_payload| "server panicked".to_string())?;
    let expected_reason = match reply {
        LateIngestReply::SearchCorpusReceipt | LateIngestReply::Refusal(_) => {
            matches!(reason, ConnectionCloseReason::PeerClosed)
        }
        LateIngestReply::HistoryReceipt => {
            matches!(reason, ConnectionCloseReason::ResponseEncodeFailed(IpcError::Io(ref error)) if error.kind() == std::io::ErrorKind::TimedOut)
        }
    };
    let expected_memory = !matches!(reply, LateIngestReply::HistoryReceipt);
    if !result
        || !expected_reason
        || !original_deadline_observed.load(Ordering::Acquire)
        || response_memory_observed.load(Ordering::Acquire) != expected_memory
        || (counters.snapshot().response_bytes > 0) != expected_memory
    {
        return Err(format!(
            "late ingest reply mismatch: reason={reason:?}, original_expired={}, memory_hook={}, counters={:?}",
            original_deadline_observed.load(Ordering::Acquire),
            response_memory_observed.load(Ordering::Acquire),
            counters.snapshot(),
        ));
    }
    Ok(())
}

#[test]
fn late_durable_search_corpus_receipt_uses_bounded_reply_phase() -> TestRes {
    late_ingest_reply_case(LateIngestReply::SearchCorpusReceipt)
}

#[test]
fn late_wrong_kind_ingest_receipt_still_writes_no_frame() -> TestRes {
    late_ingest_reply_case(LateIngestReply::HistoryReceipt)
}

#[test]
fn late_retention_exhaustion_preserves_typed_ingest_refusal() -> TestRes {
    late_ingest_reply_case(LateIngestReply::Refusal(
        quanta_index_contract::SearchPlaneErrorCodeV2::SearchCorpusHistoryRetentionExhausted,
    ))
}

struct PeerHangupTerminalDispatcher {
    entered: mpsc::Sender<()>,
    observed_cancel: Arc<AtomicBool>,
}

impl
    IpcDispatcher<
        quanta_index_contract::SearchPlaneQueryIpcRequest,
        quanta_index_contract::SearchPlaneQueryIpcResponse,
    > for PeerHangupTerminalDispatcher
{
    fn dispatch(
        &self,
        _context: &super::DispatchContextV1,
        _request: quanta_index_contract::SearchPlaneQueryIpcRequest,
        budget: &RequestBudgetV1,
    ) -> quanta_index_contract::SearchPlaneQueryIpcResponse {
        let _entered = self.entered.send(());
        while budget.checkpoint("peer-hangup-terminal").is_ok() {
            thread::yield_now();
        }
        self.observed_cancel
            .store(budget.is_cancelled(), Ordering::Release);
        quanta_index_contract::SearchPlaneQueryIpcResponse::Error(
            quanta_index_contract::SearchPlaneIpcError {
                code: quanta_index_contract::SearchPlaneErrorCodeV2::RequestCancelled,
                message: "peer closed".to_string(),
                repair: None,
            },
        )
    }
}

#[test]
fn peer_hangup_during_terminal_query_dispatch_writes_no_frame() -> TestRes {
    use quanta_index_contract::{
        CurrentGenerationRequest, RepoId, RevisionId, SearchPlaneQueryIpcRequest,
        SearchPlaneQueryIpcRequestEnvelope, SearchPlaneQueryIpcResponse,
        SearchPlaneQueryIpcResponseEnvelope, SearchPlaneTrackKind,
    };

    let policy = ServerAdmissionPolicy::new(
        1,
        1,
        1,
        Duration::from_secs(1),
        Duration::from_secs(1),
        Duration::from_secs(2),
    )
    .map_err(|error| error.to_string())?;
    let (stream, mut client) = UnixStream::pair().map_err(|error| error.to_string())?;
    let (entered_tx, entered_rx) = mpsc::channel();
    let observed_cancel = Arc::new(AtomicBool::new(false));
    let dispatcher = PeerHangupTerminalDispatcher {
        entered: entered_tx,
        observed_cancel: Arc::clone(&observed_cancel),
    };
    let counters = test_counters();
    let server_counters = Arc::clone(&counters);
    let server = thread::spawn(move || {
        handle_connection::<
            SearchPlaneQueryIpcRequestEnvelope,
            SearchPlaneQueryIpcRequest,
            SearchPlaneQueryIpcResponseEnvelope,
            SearchPlaneQueryIpcResponse,
            PeerHangupTerminalDispatcher,
        >(
            stream,
            &dispatcher,
            &DispatchSlots::for_policy(policy),
            policy,
            IpcPlane::Query,
            PeerCredentials {
                uid: 1000,
                gid: 1000,
                pid: None,
            },
            1000,
            1,
            &AtomicBool::new(false),
            &server_counters,
        )
    });
    let request = SearchPlaneQueryIpcRequestEnvelope {
        request_id: 75,
        diagnostic_attempt: quanta_index_contract::DiagnosticAttemptFieldV1::Absent,
        payload: SearchPlaneQueryIpcRequest::ResolveActiveGeneration(CurrentGenerationRequest {
            repo_id: RepoId::new("terminal-reply").map_err(|error| error.to_string())?,
            revision_id: RevisionId::new("r1").map_err(|error| error.to_string())?,
            track: SearchPlaneTrackKind::Lexical,
        }),
    };
    client
        .write_all(&encode_request(&request).map_err(|error| error.to_string())?)
        .map_err(|error| error.to_string())?;
    entered_rx
        .recv_timeout(Duration::from_secs(2))
        .map_err(|error| error.to_string())?;
    drop(client);
    let reason = server
        .join()
        .map_err(|_panic_payload| "server panicked".to_string())?;
    if !observed_cancel.load(Ordering::Acquire)
        || !matches!(reason, ConnectionCloseReason::PeerClosed)
        || counters.snapshot().response_bytes != 0
    {
        return Err(format!(
            "peer hangup sent terminal reply: reason={reason:?}, observed_cancel={}, counters={:?}",
            observed_cancel.load(Ordering::Acquire),
            counters.snapshot(),
        ));
    }
    Ok(())
}
