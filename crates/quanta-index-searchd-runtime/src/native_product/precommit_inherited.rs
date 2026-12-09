//! Private Q side of a launcher-inherited, connected S Prepared control stream.
//! The peer, not this framing or its digests, owns S custody and the writer fence.
//! The launcher must validate and pass the inherited UnixStream; no path or FD
//! number is accepted from an update request or Native configuration.

use std::{
    io::{Read as _, Write as _},
    net::Shutdown,
    os::unix::net::UnixStream,
    sync::{
        Arc, Mutex, TryLockError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use quanta_index_catalog::PrivateProductObservationV1;
use quanta_index_core::index::{
    AttemptRef, Digest, IndexError, ObjectRef, SourceCut, UpdateRequest, ViewRef, WorkBudget,
    WorkUsage,
};
use quanta_index_kernel::SourcePrecommitCandidateV1;
use serde_json::{Value, json};

use super::precommit_admission::{
    NativePreparedSourceAuthorityV1, NativePreparedSourceIdentityV1, NativePreparedSourceLeaseV1,
    NativePreparedSourceProductInputsV1, NativePreparedSourcePublicationApprovalV1,
};

// This is a private stream protocol, not the public Native IPC or a durable S
// record. S must independently look up its actual durable Prepared, hold the
// writer fence until RELEASE, and revoke every stream lease on EOF. A lease ID
// is only a private routing key and conveys no authority to another process.
const VERSION: u64 = 1;
const ACQUIRE: u64 = 1;
const REOPEN: u64 = 2;
const RELEASE: u64 = 3;
const REFUSED: u64 = 4;
const PRODUCT_INPUTS: u64 = 5;
const APPROVE_PRODUCT: u64 = 6;
const MAX_REQUEST: usize = 8 * 1024 * 1024;
const MAX_REPLY: usize = 8 * 1024;
const CALL_LIMIT: Duration = Duration::from_secs(5);
const IO_POLL: Duration = Duration::from_millis(100);

struct Channel {
    stream: Option<UnixStream>,
    next_sequence: u64,
}

impl Channel {
    fn close(&mut self) {
        if let Some(stream) = self.stream.take() {
            // The process still owns the original inherited alias. Shutting
            // down the endpoint also signals that alias's peer immediately.
            let _result = stream.shutdown(Shutdown::Both);
        }
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        self.close();
    }
}

struct Peer {
    channel: Mutex<Channel>,
    revoked: AtomicBool,
}

/// Receives only a connected stream already authenticated by the launcher.
/// A disconnected or malformed S peer poisons the channel for this process.
pub(super) struct InheritedPreparedSourceAuthorityV1 {
    peer: Arc<Peer>,
}

impl InheritedPreparedSourceAuthorityV1 {
    pub(super) fn new(stream: UnixStream) -> Result<Self, IndexError> {
        let _peer = stream
            .peer_addr()
            .map_err(|_| IndexError::SnapshotUnavailable)?;
        stream
            .set_read_timeout(Some(IO_POLL))
            .map_err(|_| IndexError::SnapshotUnavailable)?;
        stream
            .set_write_timeout(Some(IO_POLL))
            .map_err(|_| IndexError::SnapshotUnavailable)?;
        Ok(Self {
            peer: Arc::new(Peer {
                channel: Mutex::new(Channel {
                    stream: Some(stream),
                    next_sequence: 1,
                }),
                revoked: AtomicBool::new(false),
            }),
        })
    }
}

struct HeldRemotePrepared {
    peer: Arc<Peer>,
    lease_id: u64,
    binding: NativePreparedSourceIdentityV1,
}

impl NativePreparedSourceAuthorityV1 for InheritedPreparedSourceAuthorityV1 {
    fn acquire(
        &self,
        candidate: &SourcePrecommitCandidateV1,
        request: &UpdateRequest,
        budget: &mut WorkBudget,
    ) -> Result<Box<dyn NativePreparedSourceLeaseV1>, IndexError> {
        // Serialize the possibly large request directly into the bounded
        // frame; do not materialize a second unbounded JSON Value tree.
        let payload = (candidate_wire(candidate), request);
        let reply = self.peer.exchange(ACQUIRE, 0, payload, Some(budget))?;
        if reply.kind == REFUSED {
            return Err(refusal(&reply).inspect_err(|_| self.peer.close())?);
        }
        if reply.kind != ACQUIRE || reply.lease_id == 0 {
            self.peer.close();
            return Err(IndexError::FenceLost);
        }
        let binding = identity_from_wire(reply.payload).inspect_err(|_| self.peer.close())?;
        if binding.candidate != *candidate {
            self.peer.close();
            return Err(IndexError::FenceLost);
        }
        Ok(Box::new(HeldRemotePrepared {
            peer: Arc::clone(&self.peer),
            lease_id: reply.lease_id,
            binding,
        }))
    }
}

impl NativePreparedSourceLeaseV1 for HeldRemotePrepared {
    fn binding(&self) -> NativePreparedSourceIdentityV1 {
        self.binding
    }

    fn reopen(
        &self,
        budget: &mut WorkBudget,
    ) -> Result<NativePreparedSourceIdentityV1, IndexError> {
        let reply = self
            .peer
            .exchange(REOPEN, self.lease_id, Value::Null, Some(budget))?;
        if reply.kind == REFUSED {
            return Err(refusal(&reply).inspect_err(|_| self.peer.close())?);
        }
        if reply.kind != REOPEN || reply.lease_id != self.lease_id {
            self.peer.close();
            return Err(IndexError::FenceLost);
        }
        let binding = identity_from_wire(reply.payload).inspect_err(|_| self.peer.close())?;
        if binding != self.binding {
            self.peer.close();
            return Err(IndexError::FenceLost);
        }
        Ok(binding)
    }

    fn reopen_product_inputs(
        &self,
        budget: &mut WorkBudget,
    ) -> Result<NativePreparedSourceProductInputsV1, IndexError> {
        let reply = self
            .peer
            .exchange(PRODUCT_INPUTS, self.lease_id, Value::Null, Some(budget))?;
        if reply.kind == REFUSED {
            return Err(refusal(&reply).inspect_err(|_| self.peer.close())?);
        }
        if reply.kind != PRODUCT_INPUTS || reply.lease_id != self.lease_id {
            self.peer.close();
            return Err(IndexError::FenceLost);
        }
        let inputs = product_inputs_from_wire(reply.payload).inspect_err(|_| self.peer.close())?;
        if inputs.source != self.binding {
            self.peer.close();
            return Err(IndexError::FenceLost);
        }
        Ok(inputs)
    }

    fn approve_product_observation(
        &self,
        observation: &PrivateProductObservationV1,
        budget: &mut WorkBudget,
    ) -> Result<NativePreparedSourcePublicationApprovalV1, IndexError> {
        if observation.attempt != self.binding.candidate.attempt
            || observation.immutable_request != self.binding.candidate.immutable_request
            || observation.prepared_claim_digest != self.binding.claim
        {
            return Err(IndexError::FenceLost);
        }
        let request = json!([
            identity_wire(&self.binding),
            observation.attempt,
            observation.immutable_request,
            observation.prepared_claim_digest,
            observation.structural_root,
            observation.first_materialized_at_ms,
            observation.first_publisher_sequence,
        ]);
        let reply = self
            .peer
            .exchange(APPROVE_PRODUCT, self.lease_id, request, Some(budget))?;
        if reply.kind == REFUSED {
            return Err(refusal(&reply).inspect_err(|_| self.peer.close())?);
        }
        if reply.kind != APPROVE_PRODUCT || reply.lease_id != self.lease_id {
            self.peer.close();
            return Err(IndexError::FenceLost);
        }
        let approval = approval_from_wire(reply.payload).inspect_err(|_| self.peer.close())?;
        if approval.source != self.binding
            || approval.attempt != observation.attempt
            || approval.immutable_request != observation.immutable_request
            || approval.prepared_claim_digest != observation.prepared_claim_digest
            || approval.structural_root != observation.structural_root
            || approval.first_materialized_at_ms != observation.first_materialized_at_ms
            || approval.first_publisher_sequence != observation.first_publisher_sequence
        {
            self.peer.close();
            return Err(IndexError::FenceLost);
        }
        Ok(approval)
    }
}

impl Drop for HeldRemotePrepared {
    fn drop(&mut self) {
        // Kernel drops this guard after the Catalog CAS. On release failure,
        // close the stream so the S peer can revoke all its process leases.
        let _result = self
            .peer
            .exchange(RELEASE, self.lease_id, Value::Null, None);
    }
}

struct Reply {
    kind: u64,
    lease_id: u64,
    payload: Value,
}

impl Peer {
    fn close(&self) {
        self.revoked.store(true, Ordering::Release);
        let mut channel = self
            .channel
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        channel.close();
    }

    fn exchange<P: serde::Serialize>(
        &self,
        kind: u64,
        lease_id: u64,
        payload: P,
        mut budget: Option<&mut WorkBudget>,
    ) -> Result<Reply, IndexError> {
        let deadline = Instant::now()
            .checked_add(CALL_LIMIT)
            .ok_or(IndexError::SnapshotUnavailable)?;
        let mut channel = loop {
            if self.revoked.load(Ordering::Acquire) {
                return Err(IndexError::SnapshotUnavailable);
            }
            checkpoint(&mut budget)?;
            if Instant::now() >= deadline {
                // The in-flight holder closes the stream when it leaves the
                // mutex. This also covers a release waiting behind a stall.
                self.revoked.store(true, Ordering::Release);
                return Err(IndexError::SnapshotUnavailable);
            }
            match self.channel.try_lock() {
                Ok(channel) => break channel,
                Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(2)),
                Err(TryLockError::Poisoned(poison)) => {
                    let mut channel = poison.into_inner();
                    channel.close();
                    self.revoked.store(true, Ordering::Release);
                    return Err(IndexError::SnapshotUnavailable);
                }
            }
        };
        if self.revoked.load(Ordering::Acquire) {
            channel.close();
            return Err(IndexError::SnapshotUnavailable);
        }
        let sequence = channel.next_sequence;
        channel.next_sequence = channel
            .next_sequence
            .checked_add(1)
            .ok_or(IndexError::FenceLost)?;
        let result = (|| {
            let stream = channel
                .stream
                .as_mut()
                .ok_or(IndexError::SnapshotUnavailable)?;
            let request = (VERSION, sequence, kind, lease_id, payload);
            let mut body = BoundedBody(Vec::new());
            serde_json::to_writer(&mut body, &request)
                .map_err(|_| IndexError::SnapshotUnavailable)?;
            let body = body.0;
            let length = u32::try_from(body.len()).map_err(|_| IndexError::SnapshotUnavailable)?;
            let frame_bytes = u64::from(length) + 4;
            charge(&mut budget, frame_bytes)?;
            write_exact(stream, &length.to_be_bytes(), deadline, &mut budget)?;
            write_exact(stream, &body, deadline, &mut budget)?;
            let mut prefix = [0_u8; 4];
            read_exact(stream, &mut prefix, deadline, &mut budget)?;
            let response_len =
                usize::try_from(u32::from_be_bytes(prefix)).map_err(|_| IndexError::FenceLost)?;
            if response_len == 0 || response_len > MAX_REPLY {
                return Err(IndexError::FenceLost);
            }
            charge(
                &mut budget,
                u64::try_from(response_len).map_err(|_| IndexError::FenceLost)? + 4,
            )?;
            let mut response = vec![0_u8; response_len];
            read_exact(stream, &mut response, deadline, &mut budget)?;
            let [version, reply_sequence, reply_kind, reply_id, payload]: [Value; 5] =
                serde_json::from_slice(&response).map_err(|_| IndexError::FenceLost)?;
            if version.as_u64() != Some(VERSION) || reply_sequence.as_u64() != Some(sequence) {
                return Err(IndexError::FenceLost);
            }
            let reply_kind = reply_kind.as_u64().ok_or(IndexError::FenceLost)?;
            let reply_id = reply_id.as_u64().ok_or(IndexError::FenceLost)?;
            if kind != ACQUIRE && reply_id != lease_id {
                return Err(IndexError::FenceLost);
            }
            if kind == ACQUIRE && reply_kind == REFUSED && reply_id != 0 {
                return Err(IndexError::FenceLost);
            }
            if kind == RELEASE && (reply_kind != RELEASE || !payload.is_null()) {
                return Err(IndexError::FenceLost);
            }
            Ok(Reply {
                kind: reply_kind,
                lease_id: reply_id,
                payload,
            })
        })();
        if result.is_err() || self.revoked.load(Ordering::Acquire) {
            self.revoked.store(true, Ordering::Release);
            channel.close();
        }
        if self.revoked.load(Ordering::Acquire) && result.is_ok() {
            Err(IndexError::SnapshotUnavailable)
        } else {
            result
        }
    }
}

fn candidate_wire(candidate: &SourcePrecommitCandidateV1) -> Value {
    json!([
        candidate.attempt,
        candidate.immutable_request,
        candidate.prior_view,
        candidate.next_view,
        candidate.declared_prior_source,
        candidate.pinned_prior_source,
        candidate.next_source,
        candidate.input_context_digest,
    ])
}

fn identity_wire(binding: &NativePreparedSourceIdentityV1) -> Value {
    let candidate = &binding.candidate;
    json!([
        candidate.attempt,
        candidate.immutable_request,
        candidate.prior_view,
        candidate.next_view,
        candidate.declared_prior_source,
        candidate.pinned_prior_source,
        candidate.next_source,
        candidate.input_context_digest,
        binding.claim,
        binding.writer_pointer,
        binding.staged_snapshot,
    ])
}

fn identity_from_wire(value: Value) -> Result<NativePreparedSourceIdentityV1, IndexError> {
    let [
        attempt,
        immutable_request,
        prior_view,
        next_view,
        declared_prior_source,
        pinned_prior_source,
        next_source,
        input_context_digest,
        claim,
        writer_pointer,
        staged_snapshot,
    ]: [Value; 11] = serde_json::from_value(value).map_err(|_| IndexError::FenceLost)?;
    fn field<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, IndexError> {
        serde_json::from_value(value).map_err(|_| IndexError::FenceLost)
    }
    Ok(NativePreparedSourceIdentityV1 {
        candidate: SourcePrecommitCandidateV1 {
            attempt: field::<AttemptRef>(attempt)?,
            immutable_request: field::<ObjectRef>(immutable_request)?,
            prior_view: field::<ViewRef>(prior_view)?,
            next_view: field::<ViewRef>(next_view)?,
            declared_prior_source: field::<SourceCut>(declared_prior_source)?,
            pinned_prior_source: field::<SourceCut>(pinned_prior_source)?,
            next_source: field::<SourceCut>(next_source)?,
            input_context_digest: field::<Digest>(input_context_digest)?,
        },
        claim: field::<Digest>(claim)?,
        writer_pointer: field::<Digest>(writer_pointer)?,
        staged_snapshot: field::<Digest>(staged_snapshot)?,
    })
}

fn product_inputs_from_wire(
    value: Value,
) -> Result<NativePreparedSourceProductInputsV1, IndexError> {
    let [source, structural, runtime_metadata]: [Value; 3] =
        serde_json::from_value(value).map_err(|_| IndexError::FenceLost)?;
    let structural: ObjectRef =
        serde_json::from_value(structural).map_err(|_| IndexError::FenceLost)?;
    let runtime_metadata: ObjectRef =
        serde_json::from_value(runtime_metadata).map_err(|_| IndexError::FenceLost)?;
    if structural.0.0 == [0; 32]
        || runtime_metadata.0.0 == [0; 32]
        || structural == runtime_metadata
    {
        return Err(IndexError::FenceLost);
    }
    Ok(NativePreparedSourceProductInputsV1 {
        source: identity_from_wire(source)?,
        structural,
        runtime_metadata,
    })
}

fn approval_from_wire(
    value: Value,
) -> Result<NativePreparedSourcePublicationApprovalV1, IndexError> {
    let [
        source,
        attempt,
        immutable_request,
        prepared_claim_digest,
        structural_root,
        first_materialized_at_ms,
        first_publisher_sequence,
        original_approval_artifact,
        original_approval_digest,
    ]: [Value; 9] = serde_json::from_value(value).map_err(|_| IndexError::FenceLost)?;
    fn field<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, IndexError> {
        serde_json::from_value(value).map_err(|_| IndexError::FenceLost)
    }
    let original_approval_artifact: String = field(original_approval_artifact)?;
    let original_approval_digest: Digest = field(original_approval_digest)?;
    let first_materialized_at_ms: u64 = field(first_materialized_at_ms)?;
    let first_publisher_sequence: u64 = field(first_publisher_sequence)?;
    if original_approval_artifact.trim().is_empty()
        || original_approval_artifact.len() > 256
        || original_approval_digest.0 == [0; 32]
        || first_materialized_at_ms == 0
        || first_publisher_sequence == 0
    {
        return Err(IndexError::FenceLost);
    }
    Ok(NativePreparedSourcePublicationApprovalV1 {
        source: identity_from_wire(source)?,
        attempt: field(attempt)?,
        immutable_request: field(immutable_request)?,
        prepared_claim_digest: field(prepared_claim_digest)?,
        structural_root: field(structural_root)?,
        first_materialized_at_ms,
        first_publisher_sequence,
        original_approval_artifact,
        original_approval_digest,
    })
}

fn refusal(reply: &Reply) -> Result<IndexError, IndexError> {
    match reply.payload.as_str() {
        Some("unavailable") => Ok(IndexError::SnapshotUnavailable),
        Some("revoked") => Ok(IndexError::FenceLost),
        _ => Err(IndexError::FenceLost),
    }
}

fn checkpoint(budget: &mut Option<&mut WorkBudget>) -> Result<(), IndexError> {
    if let Some(budget) = budget.as_deref_mut() {
        budget.checkpoint()?;
    }
    Ok(())
}

fn charge(budget: &mut Option<&mut WorkBudget>, bytes: u64) -> Result<(), IndexError> {
    if let Some(budget) = budget.as_deref_mut() {
        budget.charge(WorkUsage {
            bytes,
            ..WorkUsage::default()
        })?;
    }
    Ok(())
}

fn write_exact(
    stream: &mut UnixStream,
    mut bytes: &[u8],
    deadline: Instant,
    budget: &mut Option<&mut WorkBudget>,
) -> Result<(), IndexError> {
    while !bytes.is_empty() {
        checkpoint(budget)?;
        if Instant::now() >= deadline {
            return Err(IndexError::SnapshotUnavailable);
        }
        match stream.write(bytes) {
            Ok(0) => return Err(IndexError::SnapshotUnavailable),
            Ok(written) => bytes = &bytes[written..],
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::Interrupted
                        | std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return Err(IndexError::SnapshotUnavailable),
        }
    }
    Ok(())
}

fn read_exact(
    stream: &mut UnixStream,
    mut bytes: &mut [u8],
    deadline: Instant,
    budget: &mut Option<&mut WorkBudget>,
) -> Result<(), IndexError> {
    while !bytes.is_empty() {
        checkpoint(budget)?;
        if Instant::now() >= deadline {
            return Err(IndexError::SnapshotUnavailable);
        }
        match stream.read(bytes) {
            Ok(0) => return Err(IndexError::SnapshotUnavailable),
            Ok(read) => bytes = &mut bytes[read..],
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::Interrupted
                        | std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return Err(IndexError::SnapshotUnavailable),
        }
    }
    Ok(())
}

struct BoundedBody(Vec<u8>);

impl std::io::Write for BoundedBody {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.0.len().saturating_add(bytes.len()) > MAX_REQUEST {
            return Err(std::io::Error::other(
                "private Prepared frame exceeds bound",
            ));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quanta_index_core::index::{
        AttemptId, CollectionId, MapRoot, ProducerId, SlotId, StreamId, TenantId, WorkspaceKey,
        WorktreeId,
    };

    // This peer only exercises Q framing. It is not an S Prepared authority.
    fn reply(bytes: &[u8], stream: &mut UnixStream) -> std::io::Result<()> {
        let length = u32::try_from(bytes.len()).map_err(std::io::Error::other)?;
        stream.write_all(&length.to_be_bytes())?;
        stream.write_all(bytes)
    }

    fn drain_request(stream: &mut UnixStream) -> std::io::Result<()> {
        let mut prefix = [0; 4];
        stream.read_exact(&mut prefix)?;
        let length = usize::try_from(u32::from_be_bytes(prefix)).map_err(std::io::Error::other)?;
        let mut body = vec![0; length];
        stream.read_exact(&mut body)
    }

    #[test]
    fn product_input_reply_requires_bound_source_and_two_distinct_refs()
    -> Result<(), Box<dyn std::error::Error>> {
        let workspace = WorkspaceKey {
            tenant: TenantId([1; 16]),
            collection: CollectionId([2; 16]),
            worktree: WorktreeId([3; 16]),
            slot: SlotId([4; 16]),
        };
        let operation = quanta_index_core::index::OperationKey {
            workspace,
            epoch: 1,
            producer: ProducerId([5; 16]),
            stream: StreamId([6; 16]),
            stream_epoch: 1,
            sequence: 1,
        };
        let view = ViewRef {
            workspace,
            epoch: 1,
            sequence: 0,
            digest: Digest([7; 32]),
        };
        let source = SourceCut {
            owners: MapRoot(None),
            paths: MapRoot(None),
            frontiers: MapRoot(None),
        };
        let candidate = SourcePrecommitCandidateV1 {
            attempt: AttemptRef {
                operation,
                attempt: AttemptId([8; 16]),
                fence: 1,
            },
            immutable_request: ObjectRef(Digest([9; 32])),
            prior_view: view,
            next_view: ViewRef {
                sequence: 1,
                digest: Digest([10; 32]),
                ..view
            },
            declared_prior_source: source,
            pinned_prior_source: source,
            next_source: source,
            input_context_digest: Digest([11; 32]),
        };
        let identity = NativePreparedSourceIdentityV1 {
            candidate,
            claim: Digest([12; 32]),
            writer_pointer: Digest([13; 32]),
            staged_snapshot: Digest([14; 32]),
        };
        let source_wire = json!([
            candidate.attempt,
            candidate.immutable_request,
            candidate.prior_view,
            candidate.next_view,
            candidate.declared_prior_source,
            candidate.pinned_prior_source,
            candidate.next_source,
            candidate.input_context_digest,
            identity.claim,
            identity.writer_pointer,
            identity.staged_snapshot,
        ]);
        let structural = ObjectRef(Digest([15; 32]));
        let runtime_metadata = ObjectRef(Digest([16; 32]));
        let input = json!([source_wire, structural, runtime_metadata]);
        let parsed = product_inputs_from_wire(input.clone())?;
        assert_eq!(parsed.source, identity);
        assert_eq!(parsed.structural, structural);
        assert_eq!(parsed.runtime_metadata, runtime_metadata);
        assert!(matches!(
            product_inputs_from_wire(json!([input[0], structural, structural])),
            Err(IndexError::FenceLost)
        ));
        assert!(matches!(
            product_inputs_from_wire(json!([
                input[0],
                ObjectRef(Digest([0; 32])),
                runtime_metadata
            ])),
            Err(IndexError::FenceLost)
        ));
        Ok(())
    }

    #[test]
    fn foreign_sequence_closes_inherited_channel() -> Result<(), Box<dyn std::error::Error>> {
        let (local, mut remote) = UnixStream::pair()?;
        let authority = InheritedPreparedSourceAuthorityV1::new(local)?;
        let worker = thread::spawn(move || -> std::io::Result<()> {
            drain_request(&mut remote)?;
            reply(br#"[1,999,1,17,null]"#, &mut remote)
        });
        let result = authority.peer.exchange(ACQUIRE, 0, Value::Null, None);
        assert!(matches!(result, Err(IndexError::FenceLost)));
        worker
            .join()
            .map_err(|_| std::io::Error::other("peer worker panicked"))??;
        assert!(matches!(
            authority.peer.exchange(ACQUIRE, 0, Value::Null, None),
            Err(IndexError::SnapshotUnavailable)
        ));
        Ok(())
    }

    #[test]
    fn disconnected_peer_refuses_without_a_local_lease() -> Result<(), Box<dyn std::error::Error>> {
        let (local, remote) = UnixStream::pair()?;
        let authority = InheritedPreparedSourceAuthorityV1::new(local)?;
        drop(remote);
        assert!(matches!(
            authority.peer.exchange(ACQUIRE, 0, Value::Null, None),
            Err(IndexError::SnapshotUnavailable)
        ));
        Ok(())
    }
}
