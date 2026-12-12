//! Private Q side of a launcher-inherited, connected S Prepared control stream.
//! The peer, not this framing or its digests, owns S custody and the writer fence.
//! The launcher must validate and pass the inherited UnixStream; no path or FD
//! number is accepted from an update request or Native configuration. The Q
//! outbox lends its read-only observation only on the matching approval frame.

use std::{
    ffi::OsStr,
    fs::File,
    io::Write as _,
    net::Shutdown,
    os::{fd::RawFd, unix::net::UnixStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[cfg(target_os = "linux")]
use std::cell::Cell;

use anyhow::Context as _;
use quanta_index_catalog::PrivateProductObservationV1;
use quanta_index_core::index::{
    AttemptRef, Digest, IndexError, ObjectRef, SourceCut, UpdateRequest, ViewRef, WorkBudget,
    WorkUsage,
};
use quanta_index_kernel::SourcePrecommitCandidateV1;
use serde_json::{Value, json};

use super::precommit_admission::{
    NativePreparedApprovalReservationV1, NativePreparedSourceApprovedSealV1,
    NativePreparedSourceAuthorityV1, NativePreparedSourceIdentityV1, NativePreparedSourceLeaseV1,
    NativePreparedSourceProductInputsV1, NativePreparedSourcePublicationApprovalV1,
    NativePreparedSourceSealRoleV1, NativePreparedSourceSealV1,
};
#[cfg(target_os = "linux")]
use super::precommit_custody::{
    NativePreparedSourceCustodyFileIdentityV1, NativePreparedSourceCustodyFilesV1,
    NativePreparedSourceCustodyV1,
};

// This is a private stream protocol, not the public Native IPC or a durable S
// record. S must independently look up its actual durable Prepared, hold the
// writer fence until RELEASE, and revoke every stream lease on EOF. A lease ID
// is only a private routing key and conveys no authority to another process.
const VERSION: u64 = 1;
#[cfg(target_os = "linux")]
const SEALED_VERSION: u64 = 2;
const ACQUIRE: u64 = 1;
const REOPEN: u64 = 2;
const RELEASE: u64 = 3;
const REFUSED: u64 = 4;
const REFUSAL_REVOKED: &str = "revoked";
const PRODUCT_INPUTS: u64 = 5;
const APPROVE_PRODUCT: u64 = 6;
const APPROVE_PRODUCT_WITH_SOURCE_SEAL: u64 = 7;
const APPROVAL_RESERVATION: u64 = 8;
#[cfg(target_os = "linux")]
const SOURCE_CUSTODY: u64 = 9;
const MAX_REQUEST: usize = 8 * 1024 * 1024;
const MAX_REPLY: usize = 8 * 1024;
const MAX_APPROVAL_RESERVATION: usize = 4096;
const MAX_APPROVAL_RESERVATION_REPLY: usize = 32 * 1024;
const CALL_LIMIT: Duration = Duration::from_secs(5);
const IO_POLL: Duration = Duration::from_millis(100);

struct Channel {
    stream: Option<UnixStream>,
    next_sequence: u64,
    last_lease_id: u64,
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
    leased: AtomicBool,
    protocol: PreparedProtocol,
}

/// Resolve the original locked files against the independently authenticated
/// installation and S reservation for this exact attempt. Implementations
/// must also verify the Btrfs incarnation and stable canonical lock names.
/// Stream data or metadata of the received files cannot supply these values.
#[cfg(target_os = "linux")]
pub trait NativePreparedSourceCustodyAuthorityV2: Send + Sync {
    /// Reopen the installation grant for the exact selected Q config and
    /// return the retained process capture of its authorized S responder.
    /// Neither the incoming stream nor its wire replies supply this capture.
    fn require_selected_installation_peer_v2(
        &self,
        selected_config_digest: Digest,
        installation_scope: Digest,
    ) -> Result<quanta_index_ipc::KernelConnectedPeerProcessLeaseV1, IndexError>;

    fn expected_source_locks_v2(
        &self,
        installation_scope: Digest,
        binding: &NativePreparedSourceIdentityV1,
        budget: &mut WorkBudget,
    ) -> Result<
        NativePreparedSourceCustodyFilesV1<NativePreparedSourceCustodyFileIdentityV1>,
        IndexError,
    >;

    /// Reopen the original Product approval reservation from the installed
    /// authority for this exact Prepared attempt. Hash its retained wire
    /// bytes without re-encoding or consulting the Prepared stream. This
    /// must also work after the responder exits with Q still holding custody.
    fn expected_product_approval_reservation_sha256_v2(
        &self,
        installation_scope: Digest,
        binding: &NativePreparedSourceIdentityV1,
        budget: &mut WorkBudget,
    ) -> Result<Digest, IndexError>;

    /// Reopen the publication's expected reservation and locks together.
    /// An installation backed by a mutable ledger must keep its original
    /// entry stable across both reads.
    fn require_publication_custody_v2(
        &self,
        installation_scope: Digest,
        binding: &NativePreparedSourceIdentityV1,
        reservation_sha256: Digest,
        budget: &mut WorkBudget,
    ) -> Result<
        NativePreparedSourceCustodyFilesV1<NativePreparedSourceCustodyFileIdentityV1>,
        IndexError,
    > {
        if self.expected_product_approval_reservation_sha256_v2(
            installation_scope,
            binding,
            budget,
        )? != reservation_sha256
        {
            return Err(IndexError::FenceLost);
        }
        self.expected_source_locks_v2(installation_scope, binding, budget)
    }

    /// Authorize a query peer and independently reopen the Original
    /// observation under the same selected installation as Prepared. The
    /// Prepared stream and the caller's query do not supply the expected
    /// manifest digest or any repository grant.
    fn authorize_protected_text_v2(
        &self,
        _request: NativeInstalledProtectedTextReadV2<'_>,
        _budget: &mut WorkBudget,
    ) -> Result<(
        quanta_index_contract::source_observation_manifest_v1::VerifiedSourceObservationManifestV1,
        quanta_index_core::index::MemoryLease,
    ), IndexError>{
        Err(IndexError::SnapshotUnavailable)
    }

    fn authorize_protected_structural_v2(
        &self,
        _request: NativeInstalledProtectedStructuralReadV2<'_>,
        _budget: &mut WorkBudget,
    ) -> Result<(
        quanta_index_contract::source_observation_manifest_v1::VerifiedSourceObservationManifestV1,
        quanta_index_core::index::MemoryLease,
    ), IndexError>{
        Err(IndexError::SnapshotUnavailable)
    }
}

/// Inputs to the Original owner's independently authenticated read.
#[cfg(target_os = "linux")]
pub struct NativeInstalledProtectedTextReadV2<'a> {
    pub config_digest: Digest,
    pub installation_scope: Digest,
    pub uid: u32,
    pub scope: &'a quanta_index_contract::native_protocol::NativeProtectedTextReadScopeV1,
    pub selected: &'a quanta_index_contract::index::CatalogView,
}

#[cfg(target_os = "linux")]
pub struct NativeInstalledProtectedStructuralReadV2<'a> {
    pub config_digest: Digest,
    pub installation_scope: Digest,
    pub uid: u32,
    pub scope: &'a quanta_index_contract::native_protocol::NativeProtectedStructuralReadScopeV1,
    pub selected: &'a quanta_index_contract::index::CatalogView,
}

#[cfg(target_os = "linux")]
pub(super) struct InstalledProtectedTextAuthorityV2 {
    pub(super) original: Arc<dyn NativePreparedSourceCustodyAuthorityV2>,
    pub(super) config_digest: Digest,
    pub(super) installation_scope: Digest,
}

#[cfg(target_os = "linux")]
impl crate::native::NativeProtectedTextAuthorityV1 for InstalledProtectedTextAuthorityV2 {
    fn authorize(
        &self,
        uid: u32,
        scope: &quanta_index_contract::native_protocol::NativeProtectedTextReadScopeV1,
        selected: &quanta_index_contract::index::CatalogView,
        budget: &mut WorkBudget,
    ) -> Result<(
        quanta_index_contract::source_observation_manifest_v1::VerifiedSourceObservationManifestV1,
        quanta_index_core::index::MemoryLease,
    ), IndexError>{
        self.original.authorize_protected_text_v2(
            NativeInstalledProtectedTextReadV2 {
                config_digest: self.config_digest,
                installation_scope: self.installation_scope,
                uid,
                scope,
                selected,
            },
            budget,
        )
    }

    fn authorize_structural(
        &self,
        uid: u32,
        scope: &quanta_index_contract::native_protocol::NativeProtectedStructuralReadScopeV1,
        selected: &quanta_index_contract::index::CatalogView,
        budget: &mut WorkBudget,
    ) -> Result<(
        quanta_index_contract::source_observation_manifest_v1::VerifiedSourceObservationManifestV1,
        quanta_index_core::index::MemoryLease,
    ), IndexError>{
        self.original.authorize_protected_structural_v2(
            NativeInstalledProtectedStructuralReadV2 {
                config_digest: self.config_digest,
                installation_scope: self.installation_scope,
                uid,
                scope,
                selected,
            },
            budget,
        )
    }
}

enum PreparedProtocol {
    V1,
    #[cfg(target_os = "linux")]
    SealedV2 {
        installation_scope: Digest,
        original: Arc<dyn NativePreparedSourceCustodyAuthorityV2>,
        peer: PreparedV2Peer,
    },
}

#[cfg(target_os = "linux")]
enum PreparedV2Peer {
    Installed(quanta_index_ipc::KernelConnectedPeerProcessLeaseV1),
    #[cfg(test)]
    Fixture,
}

impl PreparedProtocol {
    fn version(&self) -> u64 {
        match self {
            Self::V1 => VERSION,
            #[cfg(target_os = "linux")]
            Self::SealedV2 { .. } => SEALED_VERSION,
        }
    }
}

// Closing a stream releases every S lease on that connection. Reserve the
// stream through the current lease's Catalog CAS and RELEASE so another
// attempt cannot revoke that custody.
struct PreparedStreamSlot {
    peer: Arc<Peer>,
}

impl PreparedStreamSlot {
    fn try_acquire(peer: &Arc<Peer>) -> Result<Self, IndexError> {
        let _acquired = peer
            .leased
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| IndexError::SnapshotUnavailable)?;
        Ok(Self {
            peer: Arc::clone(peer),
        })
    }
}

impl Drop for PreparedStreamSlot {
    fn drop(&mut self) {
        self.peer.leased.store(false, Ordering::Release);
    }
}

/// Receives a connected stream supplied by the trusted launcher.
/// A disconnected or malformed S peer poisons the channel for this process.
pub(super) struct InheritedPreparedSourceAuthorityV1 {
    peer: Arc<Peer>,
}

impl InheritedPreparedSourceAuthorityV1 {
    pub(super) fn from_launcher_v1(
        raw_fd: &OsStr,
        require_source_seal: bool,
    ) -> anyhow::Result<Self> {
        // A successful reply cannot keep S's writer and reclaim fences alive
        // if S exits before Q's Catalog CAS. The V1 stream has no independent
        // hold to retain across that interval.
        if require_source_seal {
            return Err(IndexError::SnapshotUnavailable)
                .context("sealed Native Source requires custody independent of the inherited Prepared stream");
        }
        let fd = raw_fd
            .to_str()
            .and_then(|raw| raw.parse::<RawFd>().ok())
            .ok_or_else(|| {
                anyhow::anyhow!("invalid Native Source precommit provider descriptor")
            })?;
        let stream = quanta_explicit_fd_process::try_duplicate_inherited_unix_stream_v1(fd)
            .context("import Native Source precommit provider descriptor")?;
        Ok(Self::new(stream)?)
    }

    pub(super) fn new(stream: UnixStream) -> Result<Self, IndexError> {
        Self::from_stream(stream, PreparedProtocol::V1)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn new_sealed_v2(
        stream: UnixStream,
        installation_scope: Digest,
        original: Arc<dyn NativePreparedSourceCustodyAuthorityV2>,
        peer: quanta_index_ipc::KernelConnectedPeerProcessLeaseV1,
    ) -> Result<Self, IndexError> {
        Self::from_stream(
            stream,
            PreparedProtocol::SealedV2 {
                installation_scope,
                original,
                peer: PreparedV2Peer::Installed(peer),
            },
        )
    }

    fn from_stream(stream: UnixStream, protocol: PreparedProtocol) -> Result<Self, IndexError> {
        use rustix::io::{FdFlags, fcntl_getfd, fcntl_setfd};

        let flags = fcntl_getfd(&stream).map_err(|_| IndexError::SnapshotUnavailable)?;
        fcntl_setfd(&stream, flags | FdFlags::CLOEXEC)
            .map_err(|_| IndexError::SnapshotUnavailable)?;
        let _peer = stream
            .peer_addr()
            .map_err(|_| IndexError::SnapshotUnavailable)?;
        // The bounded I/O loops rely on socket timeouts to wait for the peer.
        // An inherited nonblocking endpoint would retry EAGAIN without waiting.
        stream
            .set_nonblocking(false)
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
                    last_lease_id: 0,
                }),
                leased: AtomicBool::new(false),
                protocol,
            }),
        })
    }
}

struct HeldRemotePrepared {
    stream: PreparedStreamSlot,
    lease_id: u64,
    binding: NativePreparedSourceIdentityV1,
    #[cfg(target_os = "linux")]
    approval_reservation_sha256: Cell<Option<Digest>>,
}

impl NativePreparedSourceAuthorityV1 for InheritedPreparedSourceAuthorityV1 {
    fn acquire(
        &self,
        candidate: &SourcePrecommitCandidateV1,
        request: &UpdateRequest,
        budget: &mut WorkBudget,
    ) -> Result<Box<dyn NativePreparedSourceLeaseV1>, IndexError> {
        budget.checkpoint()?;
        let stream = PreparedStreamSlot::try_acquire(&self.peer)?;
        // Serialize the possibly large request directly into the bounded
        // frame; do not materialize a second unbounded JSON Value tree.
        let payload = (candidate_wire(candidate), request);
        let reply = self
            .peer
            .exchange(ACQUIRE, 0, payload, Some(budget), None)?;
        if reply.kind == REFUSED {
            return Err(refusal(&reply).inspect_err(|_| self.peer.close())?);
        }
        let binding = identity_from_wire(reply.payload).inspect_err(|_| self.peer.close())?;
        if binding.candidate != *candidate {
            self.peer.close();
            return Err(IndexError::FenceLost);
        }
        Ok(Box::new(HeldRemotePrepared {
            stream,
            lease_id: reply.lease_id,
            binding,
            #[cfg(target_os = "linux")]
            approval_reservation_sha256: Cell::new(None),
        }))
    }
}

impl NativePreparedSourceLeaseV1 for HeldRemotePrepared {
    fn binding(&self) -> NativePreparedSourceIdentityV1 {
        self.binding
    }

    #[cfg(target_os = "linux")]
    fn take_publication_custody_v1(
        &self,
        budget: &mut WorkBudget,
    ) -> Result<NativePreparedSourceCustodyV1, IndexError> {
        let peer = &self.stream.peer;
        let PreparedProtocol::SealedV2 {
            installation_scope,
            original,
            ..
        } = &peer.protocol
        else {
            return Err(IndexError::SnapshotUnavailable);
        };
        let expected =
            original.expected_source_locks_v2(*installation_scope, &self.binding, budget)?;
        let reply = peer.exchange(
            SOURCE_CUSTODY,
            self.lease_id,
            Value::Null,
            Some(&mut *budget),
            None,
        )?;
        if reply.kind == REFUSED {
            return Err(refusal(&reply).inspect_err(|_| peer.close())?);
        }
        let binding = identity_from_wire(reply.payload).inspect_err(|_| peer.close())?;
        if binding != self.binding {
            peer.close();
            return Err(IndexError::FenceLost);
        }
        let reopened = original
            .expected_source_locks_v2(*installation_scope, &binding, budget)
            .inspect_err(|_| peer.close())?;
        if reopened != expected {
            peer.close();
            return Err(IndexError::FenceLost);
        }
        let [lifecycle, current, btrfs_snapshot, source_cas_objects] =
            reply.source_locks.ok_or_else(|| {
                peer.close();
                IndexError::FenceLost
            })?;
        NativePreparedSourceCustodyV1::accept_v1(
            binding,
            expected,
            NativePreparedSourceCustodyFilesV1 {
                lifecycle,
                current,
                btrfs_snapshot,
                source_cas_objects,
            },
            budget,
        )
        .inspect_err(|_| peer.close())
    }

    #[cfg(target_os = "linux")]
    fn recheck_publication_custody_v1(
        &self,
        custody: &NativePreparedSourceCustodyV1,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        let PreparedProtocol::SealedV2 {
            installation_scope,
            original,
            ..
        } = &self.stream.peer.protocol
        else {
            return Err(IndexError::SnapshotUnavailable);
        };
        custody.require_binding_v1(self.binding)?;
        let authenticated_reservation_sha256 = self
            .approval_reservation_sha256
            .get()
            .ok_or(IndexError::SnapshotUnavailable)?;
        let expected_locks = original.require_publication_custody_v2(
            *installation_scope,
            &self.binding,
            authenticated_reservation_sha256,
            budget,
        )?;
        custody.require_original_roles_v1(expected_locks)?;
        custody.require_live_v1(budget)
    }

    fn reopen(
        &self,
        budget: &mut WorkBudget,
    ) -> Result<NativePreparedSourceIdentityV1, IndexError> {
        let peer = &self.stream.peer;
        let reply = peer.exchange(REOPEN, self.lease_id, Value::Null, Some(budget), None)?;
        if reply.kind == REFUSED {
            return Err(refusal(&reply).inspect_err(|_| peer.close())?);
        }
        if reply.kind != REOPEN || reply.lease_id != self.lease_id {
            peer.close();
            return Err(IndexError::FenceLost);
        }
        let binding = identity_from_wire(reply.payload).inspect_err(|_| peer.close())?;
        if binding != self.binding {
            peer.close();
            return Err(IndexError::FenceLost);
        }
        Ok(binding)
    }

    fn reopen_product_inputs(
        &self,
        budget: &mut WorkBudget,
    ) -> Result<NativePreparedSourceProductInputsV1, IndexError> {
        let peer = &self.stream.peer;
        let reply = peer.exchange(
            PRODUCT_INPUTS,
            self.lease_id,
            Value::Null,
            Some(budget),
            None,
        )?;
        if reply.kind == REFUSED {
            return Err(refusal(&reply).inspect_err(|_| peer.close())?);
        }
        if reply.kind != PRODUCT_INPUTS || reply.lease_id != self.lease_id {
            peer.close();
            return Err(IndexError::FenceLost);
        }
        let inputs = product_inputs_from_wire(reply.payload).inspect_err(|_| peer.close())?;
        if inputs.source != self.binding {
            peer.close();
            return Err(IndexError::FenceLost);
        }
        Ok(inputs)
    }

    fn reopen_product_approval_reservation(
        &self,
        budget: &mut WorkBudget,
    ) -> Result<NativePreparedApprovalReservationV1, IndexError> {
        let peer = &self.stream.peer;
        let reply = peer.exchange(
            APPROVAL_RESERVATION,
            self.lease_id,
            Value::Null,
            Some(&mut *budget),
            None,
        )?;
        if reply.kind == REFUSED {
            if matches!(refusal(&reply), Ok(IndexError::SnapshotUnavailable)) {
                return Err(IndexError::SnapshotUnavailable);
            }
            peer.close();
            return Err(IndexError::FenceLost);
        }
        let parse = || {
            if reply.kind != APPROVAL_RESERVATION || reply.lease_id != self.lease_id {
                return Err(IndexError::FenceLost);
            }
            let (scope, reservation): (Digest, String) =
                serde_json::from_value(reply.payload).map_err(|_| IndexError::FenceLost)?;
            if scope.0 == [0; 32]
                || reservation.is_empty()
                || reservation.len() > MAX_APPROVAL_RESERVATION
            {
                return Err(IndexError::FenceLost);
            }
            Ok(NativePreparedApprovalReservationV1 { scope, reservation })
        };
        let original = parse().inspect_err(|_| peer.close())?;
        #[cfg(target_os = "linux")]
        if let PreparedProtocol::SealedV2 {
            installation_scope,
            original: authority,
            ..
        } = &peer.protocol
        {
            use sha2::{Digest as _, Sha256};

            if original.scope != *installation_scope {
                peer.close();
                return Err(IndexError::FenceLost);
            }
            let expected = authority.expected_product_approval_reservation_sha256_v2(
                *installation_scope,
                &self.binding,
                budget,
            )?;
            if Digest(Sha256::digest(original.reservation.as_bytes()).into()) != expected
                || self
                    .approval_reservation_sha256
                    .get()
                    .is_some_and(|first| first != expected)
            {
                peer.close();
                return Err(IndexError::FenceLost);
            }
            self.approval_reservation_sha256.set(Some(expected));
        }
        Ok(original)
    }

    fn approve_product_observation(
        &self,
        observation: &PrivateProductObservationV1,
        product_file: Option<&File>,
        budget: &mut WorkBudget,
    ) -> Result<NativePreparedSourcePublicationApprovalV1, IndexError> {
        let payload =
            self.request_product_approval(APPROVE_PRODUCT, observation, product_file, budget)?;
        let approval = approval_from_wire(payload).inspect_err(|_| self.stream.peer.close())?;
        self.require_approval_observation(observation, &approval)?;
        Ok(approval)
    }

    fn approve_product_with_source_seal(
        &self,
        observation: &PrivateProductObservationV1,
        product_file: Option<&File>,
        budget: &mut WorkBudget,
    ) -> Result<NativePreparedSourceApprovedSealV1, IndexError> {
        let payload = self.request_product_approval(
            APPROVE_PRODUCT_WITH_SOURCE_SEAL,
            observation,
            product_file,
            budget,
        )?;
        let approved =
            approved_seal_from_wire(payload).inspect_err(|_| self.stream.peer.close())?;
        self.require_approval_observation(observation, &approved.approval)?;
        Ok(approved)
    }
}

impl HeldRemotePrepared {
    fn request_product_approval(
        &self,
        kind: u64,
        observation: &PrivateProductObservationV1,
        product_file: Option<&File>,
        budget: &mut WorkBudget,
    ) -> Result<Value, IndexError> {
        if observation.attempt != self.binding.candidate.attempt
            || observation.immutable_request != self.binding.candidate.immutable_request
            || observation.prepared_claim_digest != self.binding.claim
        {
            return Err(IndexError::FenceLost);
        }
        let mut request = vec![
            identity_wire(&self.binding),
            json!(observation.attempt),
            json!(observation.immutable_request),
            json!(observation.prepared_claim_digest),
            json!(observation.structural_root),
            json!(observation.first_materialized_at_ms),
            json!(observation.first_publisher_sequence),
        ];
        // A receiver without descriptor support refuses this approval frame.
        if product_file.is_some() {
            request.push(Value::Bool(true));
        }
        let peer = &self.stream.peer;
        let reply = peer.exchange(kind, self.lease_id, request, Some(budget), product_file)?;
        if reply.kind == REFUSED {
            return Err(refusal(&reply).inspect_err(|_| peer.close())?);
        }
        if reply.kind != kind || reply.lease_id != self.lease_id {
            peer.close();
            return Err(IndexError::FenceLost);
        }
        Ok(reply.payload)
    }

    fn require_approval_observation(
        &self,
        observation: &PrivateProductObservationV1,
        approval: &NativePreparedSourcePublicationApprovalV1,
    ) -> Result<(), IndexError> {
        if approval.source != self.binding
            || approval.attempt != observation.attempt
            || approval.immutable_request != observation.immutable_request
            || approval.prepared_claim_digest != observation.prepared_claim_digest
            || approval.structural_root != observation.structural_root
            || approval.first_materialized_at_ms != observation.first_materialized_at_ms
            || approval.first_publisher_sequence != observation.first_publisher_sequence
        {
            self.stream.peer.close();
            return Err(IndexError::FenceLost);
        }
        Ok(())
    }
}

impl Drop for HeldRemotePrepared {
    fn drop(&mut self) {
        // Kernel drops this guard after the Catalog CAS. On release failure,
        // close the stream so the S peer can revoke all its process leases.
        let peer = &self.stream.peer;
        if peer
            .exchange(RELEASE, self.lease_id, Value::Null, None, None)
            .is_err()
        {
            peer.close();
        }
    }
}

struct Reply {
    kind: u64,
    lease_id: u64,
    payload: Value,
    #[cfg(target_os = "linux")]
    source_locks: Option<[std::os::fd::OwnedFd; 4]>,
}

impl Peer {
    fn close(&self) {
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
        product_file: Option<&File>,
    ) -> Result<Reply, IndexError> {
        let deadline = Instant::now()
            .checked_add(CALL_LIMIT)
            .ok_or(IndexError::SnapshotUnavailable)?;
        let mut channel = self.channel.lock().map_err(|poison| {
            poison.into_inner().close();
            IndexError::SnapshotUnavailable
        })?;
        if channel.stream.is_none() {
            return Err(IndexError::SnapshotUnavailable);
        }
        // The protected process can change while Q boots or while it
        // materializes private Product work. Check before entering each of
        // the two authority-bearing exchanges; post-approval CAS uses the
        // independently held locks instead of requiring a live responder.
        #[cfg(target_os = "linux")]
        if matches!(kind, ACQUIRE | APPROVE_PRODUCT_WITH_SOURCE_SEAL)
            && let PreparedProtocol::SealedV2 {
                peer: PreparedV2Peer::Installed(peer),
                ..
            } = &self.protocol
            && let Some(stream) = channel.stream.as_ref()
            && peer.validate_connected_stream_v1(stream).is_err()
        {
            channel.close();
            return Err(IndexError::FenceLost);
        }
        let sequence = channel.next_sequence;
        let next_sequence = sequence.checked_add(1).ok_or(IndexError::FenceLost)?;
        let wire_version = self.protocol.version();
        let request = (wire_version, sequence, kind, lease_id, payload);
        let mut body = BoundedBody(Vec::new());
        serde_json::to_writer(&mut body, &request).map_err(|_| IndexError::SnapshotUnavailable)?;
        let body = body.0;
        let length = u32::try_from(body.len()).map_err(|_| IndexError::SnapshotUnavailable)?;
        charge(&mut budget, u64::from(length) + 4)?;
        checkpoint(&mut budget)?;
        if Instant::now() >= deadline {
            return Err(IndexError::SnapshotUnavailable);
        }
        // A local refusal above has sent no bytes and consumes no sequence.
        // From the first write on, any failure leaves peer state uncertain.
        channel.next_sequence = next_sequence;
        let result = (|| {
            let stream = channel
                .stream
                .as_mut()
                .ok_or(IndexError::SnapshotUnavailable)?;
            write_request_prefix(
                stream,
                length.to_be_bytes(),
                product_file,
                deadline,
                &mut budget,
            )?;
            write_exact(stream, &body, deadline, &mut budget)?;
            let mut prefix = [0_u8; 4];
            #[cfg(target_os = "linux")]
            let source_locks = if wire_version == SEALED_VERSION && kind == SOURCE_CUSTODY {
                let locks =
                    read_source_custody_prefix(stream, &mut prefix[0], deadline, &mut budget)?;
                read_exact(stream, &mut prefix[1..], deadline, &mut budget)?;
                locks
            } else {
                read_exact(stream, &mut prefix, deadline, &mut budget)?;
                None
            };
            #[cfg(not(target_os = "linux"))]
            read_exact(stream, &mut prefix, deadline, &mut budget)?;
            let response_len =
                usize::try_from(u32::from_be_bytes(prefix)).map_err(|_| IndexError::FenceLost)?;
            let maximum_reply = if kind == APPROVAL_RESERVATION {
                MAX_APPROVAL_RESERVATION_REPLY
            } else {
                MAX_REPLY
            };
            if response_len == 0 || response_len > maximum_reply {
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
            if version.as_u64() != Some(wire_version) || reply_sequence.as_u64() != Some(sequence) {
                return Err(IndexError::FenceLost);
            }
            let reply_kind = reply_kind.as_u64().ok_or(IndexError::FenceLost)?;
            let reply_id = reply_id.as_u64().ok_or(IndexError::FenceLost)?;
            if kind == ACQUIRE {
                // The producer issues monotonically increasing IDs on each
                // stream. A new sequence cannot make an old lease ID valid.
                match reply_kind {
                    ACQUIRE if reply_id > channel.last_lease_id => {
                        channel.last_lease_id = reply_id;
                    }
                    REFUSED if reply_id == 0 => {}
                    _ => return Err(IndexError::FenceLost),
                }
            } else if reply_id != lease_id {
                return Err(IndexError::FenceLost);
            }
            if kind == RELEASE && (reply_kind != RELEASE || !payload.is_null()) {
                return Err(IndexError::FenceLost);
            }
            #[cfg(target_os = "linux")]
            if kind == SOURCE_CUSTODY
                && (wire_version != SEALED_VERSION
                    || !matches!(reply_kind, SOURCE_CUSTODY | REFUSED)
                    || (reply_kind == SOURCE_CUSTODY) != source_locks.is_some())
            {
                return Err(IndexError::FenceLost);
            }
            // A held revocation ends the channel. Skip the RELEASE that
            // the peer can no longer acknowledge.
            if kind != ACQUIRE && reply_kind == REFUSED && payload.as_str() == Some(REFUSAL_REVOKED)
            {
                return Err(IndexError::FenceLost);
            }
            Ok(Reply {
                kind: reply_kind,
                lease_id: reply_id,
                payload,
                #[cfg(target_os = "linux")]
                source_locks,
            })
        })();
        if result.is_err() {
            channel.close();
        }
        result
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

fn approved_seal_from_wire(value: Value) -> Result<NativePreparedSourceApprovedSealV1, IndexError> {
    let [approval, seal]: [Value; 2] =
        serde_json::from_value(value).map_err(|_| IndexError::FenceLost)?;
    let (role, target_snapshot, storage_root, transition): (u64, u64, Digest, Digest) =
        serde_json::from_value(seal).map_err(|_| IndexError::FenceLost)?;
    let role = match role {
        1 => NativePreparedSourceSealRoleV1::InitialFull,
        2 => NativePreparedSourceSealRoleV1::Changed,
        _ => return Err(IndexError::FenceLost),
    };
    let seal = NativePreparedSourceSealV1 {
        role,
        target_snapshot,
        storage_root,
        transition,
    };
    if !seal.is_valid() {
        return Err(IndexError::FenceLost);
    }
    Ok(NativePreparedSourceApprovedSealV1 {
        approval: approval_from_wire(approval)?,
        seal,
    })
}

fn refusal(reply: &Reply) -> Result<IndexError, IndexError> {
    match reply.payload.as_str() {
        Some("unavailable") => Ok(IndexError::SnapshotUnavailable),
        Some(REFUSAL_REVOKED) => Ok(IndexError::FenceLost),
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

fn write_request_prefix(
    stream: &mut UnixStream,
    prefix: [u8; 4],
    product_file: Option<&File>,
    deadline: Instant,
    budget: &mut Option<&mut WorkBudget>,
) -> Result<(), IndexError> {
    let Some(file) = product_file else {
        return write_exact(stream, &prefix, deadline, budget);
    };
    send_product_file(stream, prefix[0], file, deadline, budget)?;
    write_exact(stream, &prefix[1..], deadline, budget)
}

#[cfg(target_os = "linux")]
fn send_product_file(
    stream: &UnixStream,
    first_byte: u8,
    file: &File,
    deadline: Instant,
    budget: &mut Option<&mut WorkBudget>,
) -> Result<(), IndexError> {
    use std::{io::IoSlice, mem::MaybeUninit, os::fd::AsFd as _};

    use rustix::{
        io::Errno,
        net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg},
    };

    let rights = [file.as_fd()];
    let mut ancillary = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut ancillary);
    if !control.push(SendAncillaryMessage::ScmRights(&rights)) {
        return Err(IndexError::SnapshotUnavailable);
    }
    let byte = [first_byte];
    let data = [IoSlice::new(&byte)];
    loop {
        checkpoint(budget)?;
        if Instant::now() >= deadline {
            return Err(IndexError::SnapshotUnavailable);
        }
        // Sending one byte makes retry unambiguous. Once it is sent the
        // receiver owns the descriptor and the remaining bytes are plain.
        match sendmsg(stream, &data, &mut control, SendFlags::NOSIGNAL) {
            Ok(1) => return Ok(()),
            Err(Errno::INTR | Errno::AGAIN | Errno::TIMEDOUT) => {}
            _ => return Err(IndexError::SnapshotUnavailable),
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn send_product_file(
    _stream: &UnixStream,
    _first_byte: u8,
    _file: &File,
    _deadline: Instant,
    _budget: &mut Option<&mut WorkBudget>,
) -> Result<(), IndexError> {
    Err(IndexError::SnapshotUnavailable)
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
        match read_reply_chunk(stream, bytes) {
            Ok(0) => return Err(IndexError::SnapshotUnavailable),
            Ok(read) => bytes = &mut bytes[read..],
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::Interrupted
                        | std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                ) => {}
            Err(error) if error.kind() == std::io::ErrorKind::InvalidData => {
                return Err(IndexError::FenceLost);
            }
            Err(_) => return Err(IndexError::SnapshotUnavailable),
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn read_source_custody_prefix(
    stream: &UnixStream,
    first_byte: &mut u8,
    deadline: Instant,
    budget: &mut Option<&mut WorkBudget>,
) -> Result<Option<[std::os::fd::OwnedFd; 4]>, IndexError> {
    use std::{io::IoSliceMut, mem::MaybeUninit};

    use rustix::{
        io::Errno,
        net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags, recvmsg},
    };

    loop {
        checkpoint(budget)?;
        if Instant::now() >= deadline {
            return Err(IndexError::SnapshotUnavailable);
        }
        let mut ancillary = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(4))];
        let mut control = RecvAncillaryBuffer::new(&mut ancillary);
        let received = match recvmsg(
            stream,
            &mut [IoSliceMut::new(std::slice::from_mut(first_byte))],
            &mut control,
            RecvFlags::CMSG_CLOEXEC,
        ) {
            Ok(received) => received,
            Err(Errno::INTR | Errno::AGAIN | Errno::TIMEDOUT) => continue,
            Err(_) => return Err(IndexError::SnapshotUnavailable),
        };
        if received
            .flags
            .intersects(ReturnFlags::CTRUNC | ReturnFlags::TRUNC)
        {
            return Err(IndexError::FenceLost);
        }
        if received.bytes != 1 {
            return Err(IndexError::SnapshotUnavailable);
        }
        let mut messages = control.drain();
        let Some(message) = messages.next() else {
            // A refusal uses the same frame format without descriptors.
            return Ok(None);
        };
        let RecvAncillaryMessage::ScmRights(mut rights) = message else {
            return Err(IndexError::FenceLost);
        };
        let (Some(lifecycle), Some(current), Some(snapshot), Some(objects), None) = (
            rights.next(),
            rights.next(),
            rights.next(),
            rights.next(),
            rights.next(),
        ) else {
            return Err(IndexError::FenceLost);
        };
        drop(rights);
        if messages.next().is_some() {
            return Err(IndexError::FenceLost);
        }
        return Ok(Some([lifecycle, current, snapshot, objects]));
    }
}

#[cfg(target_os = "linux")]
fn read_reply_chunk(stream: &UnixStream, bytes: &mut [u8]) -> std::io::Result<usize> {
    use std::io::IoSliceMut;

    use rustix::net::{RecvAncillaryBuffer, RecvFlags, ReturnFlags, recvmsg};

    // V1 replies have no control data. With no control space, Linux reports
    // ancillary data as CTRUNC and discards descriptors without installing them.
    let received = recvmsg(
        stream,
        &mut [IoSliceMut::new(bytes)],
        &mut RecvAncillaryBuffer::default(),
        RecvFlags::CMSG_CLOEXEC,
    )?;
    if received
        .flags
        .intersects(ReturnFlags::CTRUNC | ReturnFlags::TRUNC)
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "unexpected ancillary data in Prepared V1 reply",
        ));
    }
    Ok(received.bytes)
}

#[cfg(not(target_os = "linux"))]
fn read_reply_chunk(mut stream: &UnixStream, bytes: &mut [u8]) -> std::io::Result<usize> {
    std::io::Read::read(&mut stream, bytes)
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
    use std::{io::Read as _, os::fd::AsRawFd as _, thread};

    use super::*;
    use quanta_index_core::index::{
        AttemptId, CollectionId, MapRoot, OwnerMutationSet, ProducerId, SlotId, SourceTransition,
        StreamId, TenantId, UpdateKind, WorkLimits, WorkspaceKey, WorktreeId,
    };

    #[test]
    fn inherited_launcher_requires_independent_custody_for_sealed_source() -> anyhow::Result<()> {
        let (stream, _peer) = UnixStream::pair()?;
        rustix::io::fcntl_setfd(&stream, rustix::io::FdFlags::empty())?;
        let fd = stream.as_raw_fd().to_string();

        for raw_fd in [OsStr::new(&fd), OsStr::new("not-a-descriptor")] {
            let Err(refusal) = InheritedPreparedSourceAuthorityV1::from_launcher_v1(raw_fd, true)
            else {
                anyhow::bail!("inherited stream alone admitted sealed Source publication");
            };
            assert_eq!(
                refusal.downcast_ref::<IndexError>(),
                Some(&IndexError::SnapshotUnavailable)
            );
            assert!(refusal.to_string().contains("requires custody independent"));
        }

        // Refusing the sealed policy did not import or reseal the descriptor.
        assert!(!rustix::io::fcntl_getfd(&stream)?.contains(rustix::io::FdFlags::CLOEXEC));
        let _prepared =
            InheritedPreparedSourceAuthorityV1::from_launcher_v1(OsStr::new(&fd), false)?;
        assert!(rustix::io::fcntl_getfd(&stream)?.contains(rustix::io::FdFlags::CLOEXEC));
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn inherited_approval_request_sends_one_product_file_at_its_frame_boundary()
    -> anyhow::Result<()> {
        use std::{io::IoSliceMut, mem::MaybeUninit, os::unix::fs::FileExt as _};

        use rustix::net::{
            RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags, recvmsg,
        };

        const ORIGINAL: &[u8; 16] = b"retained Product";
        let root = tempfile::tempdir()?;
        let path = root.path().join("original.json");
        std::fs::write(&path, ORIGINAL)?;
        let file = File::open(&path)?;
        let (mut local, mut peer) = UnixStream::pair()?;
        let length = 5_u32;
        write_request_prefix(
            &mut local,
            length.to_be_bytes(),
            Some(&file),
            Instant::now() + CALL_LIMIT,
            &mut None,
        )?;
        local.write_all(b"[6,1]")?;
        drop(file);

        let mut prefix = [0; 4];
        let mut data = [IoSliceMut::new(&mut prefix[..1])];
        let mut buffer = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut control = RecvAncillaryBuffer::new(&mut buffer);
        let first = recvmsg(&peer, &mut data, &mut control, RecvFlags::CMSG_CLOEXEC)?;
        assert_eq!(first.bytes, 1);
        assert!(!first.flags.contains(ReturnFlags::CTRUNC));
        let mut messages = control.drain();
        let Some(RecvAncillaryMessage::ScmRights(mut rights)) = messages.next() else {
            anyhow::bail!("approval frame did not carry its Product file");
        };
        let file = File::from(
            rights
                .next()
                .ok_or_else(|| anyhow::anyhow!("missing Product file"))?,
        );
        assert!(rights.next().is_none());
        drop(rights);
        assert!(messages.next().is_none());
        assert!(rustix::io::fcntl_getfd(&file)?.contains(rustix::io::FdFlags::CLOEXEC));
        let mut received_file = [0; ORIGINAL.len()];
        file.read_exact_at(&mut received_file, 0)?;
        assert_eq!(&received_file, ORIGINAL);
        peer.read_exact(&mut prefix[1..])?;
        assert_eq!(u32::from_be_bytes(prefix), length);
        let mut body = [0; 5];
        peer.read_exact(&mut body)?;
        assert_eq!(&body, b"[6,1]");
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn inherited_v1_rejects_and_closes_descriptors_on_reply_prefix_or_body() -> anyhow::Result<()> {
        use std::{io::IoSlice, mem::MaybeUninit, os::fd::AsFd as _};

        use rustix::{
            fs::{FlockOperation, flock},
            net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg},
        };

        let body = serde_json::to_vec(&json!([VERSION, 1, REOPEN, 1, null]))?;
        let mut frame = u32::try_from(body.len())?.to_be_bytes().to_vec();
        frame.extend_from_slice(&body);
        for offset in [0, frame.len() - 1] {
            let (local, mut sender) = UnixStream::pair()?;
            let authority = InheritedPreparedSourceAuthorityV1::new(local)?;
            let contender = tempfile::NamedTempFile::new()?;
            let offered = File::open(contender.path())?;
            flock(&offered, FlockOperation::NonBlockingLockShared)?;
            sender.write_all(&frame[..offset])?;
            let remaining = &frame[offset..];
            {
                let rights = [offered.as_fd()];
                let mut ancillary = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
                let mut control = SendAncillaryBuffer::new(&mut ancillary);
                assert!(control.push(SendAncillaryMessage::ScmRights(&rights)));
                assert_eq!(
                    sendmsg(
                        &sender,
                        &[IoSlice::new(remaining)],
                        &mut control,
                        SendFlags::NOSIGNAL
                    )?,
                    remaining.len()
                );
            }
            drop(offered);

            assert!(matches!(
                authority.peer.exchange(REOPEN, 1, Value::Null, None, None),
                Err(IndexError::FenceLost)
            ));
            assert!(matches!(
                authority.peer.exchange(REOPEN, 1, Value::Null, None, None),
                Err(IndexError::SnapshotUnavailable)
            ));
            flock(
                contender.as_file(),
                FlockOperation::NonBlockingLockExclusive,
            )?;
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    struct OriginalCustodyFixture {
        scope: Digest,
        binding: NativePreparedSourceIdentityV1,
        physical: Mutex<[NativePreparedSourceCustodyFileIdentityV1; 4]>,
        approval_sha256: Mutex<Option<Digest>>,
    }

    #[cfg(target_os = "linux")]
    impl NativePreparedSourceCustodyAuthorityV2 for OriginalCustodyFixture {
        fn require_selected_installation_peer_v2(
            &self,
            _selected_config_digest: Digest,
            _installation_scope: Digest,
        ) -> Result<quanta_index_ipc::KernelConnectedPeerProcessLeaseV1, IndexError> {
            Err(IndexError::SnapshotUnavailable)
        }

        fn expected_source_locks_v2(
            &self,
            installation_scope: Digest,
            binding: &NativePreparedSourceIdentityV1,
            _budget: &mut WorkBudget,
        ) -> Result<
            NativePreparedSourceCustodyFilesV1<NativePreparedSourceCustodyFileIdentityV1>,
            IndexError,
        > {
            if installation_scope != self.scope || binding != &self.binding {
                return Err(IndexError::FenceLost);
            }
            let [lifecycle, current, btrfs_snapshot, source_cas_objects] =
                *self.physical.lock().map_err(|_| IndexError::FenceLost)?;
            Ok(NativePreparedSourceCustodyFilesV1 {
                lifecycle,
                current,
                btrfs_snapshot,
                source_cas_objects,
            })
        }

        fn expected_product_approval_reservation_sha256_v2(
            &self,
            installation_scope: Digest,
            binding: &NativePreparedSourceIdentityV1,
            _budget: &mut WorkBudget,
        ) -> Result<Digest, IndexError> {
            if installation_scope != self.scope || binding != &self.binding {
                return Err(IndexError::FenceLost);
            }
            self.approval_sha256
                .lock()
                .map_err(|_| IndexError::FenceLost)?
                .as_ref()
                .copied()
                .ok_or(IndexError::SnapshotUnavailable)
        }
    }

    #[cfg(target_os = "linux")]
    fn sealed_transport_fixture(
        stream: UnixStream,
        installation_scope: Digest,
        original: Arc<dyn NativePreparedSourceCustodyAuthorityV2>,
    ) -> Result<InheritedPreparedSourceAuthorityV1, IndexError> {
        InheritedPreparedSourceAuthorityV1::from_stream(
            stream,
            PreparedProtocol::SealedV2 {
                installation_scope,
                original,
                peer: PreparedV2Peer::Fixture,
            },
        )
    }

    #[cfg(target_os = "linux")]
    fn send_custody_test_reply(
        stream: &mut UnixStream,
        offset: usize,
        body: Value,
        rights: &[std::os::fd::BorrowedFd<'_>],
    ) -> anyhow::Result<()> {
        use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
        use std::{io::IoSlice, mem::MaybeUninit};

        let body = serde_json::to_vec(&body)?;
        let mut frame = u32::try_from(body.len())?.to_be_bytes().to_vec();
        frame.extend_from_slice(&body);
        stream.write_all(&frame[..offset])?;
        if rights.is_empty() {
            stream.write_all(&frame[offset..])?;
            return Ok(());
        }
        let mut ancillary = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(5))];
        let mut control = SendAncillaryBuffer::new(&mut ancillary);
        assert!(control.push(SendAncillaryMessage::ScmRights(rights)));
        assert_eq!(
            sendmsg(
                &*stream,
                &[IoSlice::new(&frame[offset..offset + 1])],
                &mut control,
                SendFlags::NOSIGNAL
            )?,
            1,
        );
        stream.write_all(&frame[offset + 1..])?;
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sealed_v2_takes_only_the_original_attempt_locks_and_holds_after_peer_close()
    -> anyhow::Result<()> {
        use rustix::{
            fs::{FlockOperation, OFlags, fcntl_getfl, flock},
            io::{FdFlags, fcntl_getfd, fcntl_setfd},
        };
        use sha2::{Digest as _, Sha256};
        use std::{os::fd::AsFd as _, os::unix::fs::MetadataExt as _};

        const APPROVAL_RESERVATION_WIRE: &str = r#"{ "generation": 7 }"#;
        let original = fixture_identity();
        let scope = Digest([16; 32]);
        let root = tempfile::tempdir()?;
        let paths =
            ["lifecycle", "current", "snapshot", "objects"].map(|name| root.path().join(name));
        for path in &paths[..2] {
            drop(File::create(path)?);
        }
        for path in &paths[2..] {
            std::fs::create_dir(path)?;
        }
        let stamp = |index: usize| -> std::io::Result<_> {
            let metadata = paths[index].metadata()?;
            Ok(NativePreparedSourceCustodyFileIdentityV1 {
                device: metadata.dev(),
                inode: metadata.ino(),
                owner_uid: metadata.uid(),
            })
        };
        let (local, mut remote) = UnixStream::pair()?;
        local.set_nonblocking(true)?;
        fcntl_setfd(&local, FdFlags::empty())?;
        let approval_sha256 = Digest(Sha256::digest(APPROVAL_RESERVATION_WIRE.as_bytes()).into());
        let resolver = Arc::new(OriginalCustodyFixture {
            scope,
            binding: original,
            physical: Mutex::new([stamp(0)?, stamp(1)?, stamp(2)?, stamp(3)?]),
            approval_sha256: Mutex::new(Some(approval_sha256)),
        });
        let authority = sealed_transport_fixture(local, scope, resolver.clone())?;
        {
            let channel = authority.peer.channel.lock().expect("Prepared channel");
            let stream = channel.stream.as_ref().expect("open Prepared channel");
            assert!(!fcntl_getfl(stream)?.contains(OFlags::NONBLOCK));
            assert!(fcntl_getfd(stream)?.contains(FdFlags::CLOEXEC));
        }
        let offer = [
            File::open(&paths[0])?,
            File::open(&paths[1])?,
            File::open(&paths[2])?,
            File::open(&paths[3])?,
        ];
        for file in &offer {
            flock(file, FlockOperation::NonBlockingLockShared)?;
        }
        remote.set_read_timeout(Some(Duration::from_secs(2)))?;
        let worker = thread::spawn(move || -> anyhow::Result<()> {
            assert_eq!(
                read_request(&mut remote)?[..4],
                [json!(2), json!(1), json!(ACQUIRE), json!(0)]
            );
            reply(
                &serde_json::to_vec(&json!([2, 1, ACQUIRE, 7, identity_wire(&original)]))?,
                &mut remote,
            )?;
            assert_eq!(
                read_request(&mut remote)?,
                [
                    json!(2),
                    json!(2),
                    json!(SOURCE_CUSTODY),
                    json!(7),
                    Value::Null
                ]
            );
            send_custody_test_reply(
                &mut remote,
                0,
                json!([2, 2, SOURCE_CUSTODY, 7, identity_wire(&original)]),
                &offer.each_ref().map(|file| file.as_fd()),
            )?;
            for (sequence, retained) in [(3, APPROVAL_RESERVATION_WIRE), (4, r#"{"generation":7}"#)]
            {
                assert_eq!(
                    read_request(&mut remote)?,
                    [
                        json!(2),
                        json!(sequence),
                        json!(APPROVAL_RESERVATION),
                        json!(7),
                        Value::Null
                    ]
                );
                reply(
                    &serde_json::to_vec(&json!([
                        2,
                        sequence,
                        APPROVAL_RESERVATION,
                        7,
                        [scope, retained]
                    ]))?,
                    &mut remote,
                )?;
            }
            Ok(())
        });
        let candidate = original.candidate;
        let request = UpdateRequest {
            operation: candidate.attempt.operation,
            expected_view: candidate.prior_view,
            kind: UpdateKind::SourceAdvance(SourceTransition {
                expected_source: candidate.pinned_prior_source,
                owners: OwnerMutationSet {
                    root: MapRoot(None),
                    count: 0,
                    digest: Digest([15; 32]),
                },
                events: Vec::new(),
            }),
        };
        let mut budget = WorkBudget::new(
            WorkLimits {
                reads: 128,
                writes: 0,
                bytes: 64 * 1024,
                mutations: 0,
            },
            Instant::now() + CALL_LIMIT,
        );
        let lease = authority.acquire(&candidate, &request, &mut budget)?;
        let custody = lease.take_publication_custody_v1(&mut budget)?;
        assert_eq!(
            lease.recheck_publication_custody_v1(&custody, &mut budget),
            Err(IndexError::SnapshotUnavailable)
        );
        let retained = lease.reopen_product_approval_reservation(&mut budget)?;
        assert_eq!(retained.scope, scope);
        assert_eq!(retained.reservation, APPROVAL_RESERVATION_WIRE);
        assert!(matches!(
            lease.reopen_product_approval_reservation(&mut budget),
            Err(IndexError::FenceLost)
        ));
        worker
            .join()
            .map_err(|_| anyhow::anyhow!("V2 fixture peer panicked"))??;
        // No S stream remains. Valid FD custody alone cannot authorize CAS
        // if the original reservation changed after Q verified its wire.
        *resolver
            .approval_sha256
            .lock()
            .map_err(|_| anyhow::anyhow!("V2 fixture reservation poisoned"))? =
            Some(Digest([17; 32]));
        assert_eq!(
            lease.recheck_publication_custody_v1(&custody, &mut budget),
            Err(IndexError::FenceLost)
        );
        *resolver
            .approval_sha256
            .lock()
            .map_err(|_| anyhow::anyhow!("V2 fixture reservation poisoned"))? = None;
        assert_eq!(
            lease.recheck_publication_custody_v1(&custody, &mut budget),
            Err(IndexError::SnapshotUnavailable)
        );
        *resolver
            .approval_sha256
            .lock()
            .map_err(|_| anyhow::anyhow!("V2 fixture reservation poisoned"))? =
            Some(approval_sha256);
        lease.recheck_publication_custody_v1(&custody, &mut budget)?;
        resolver
            .physical
            .lock()
            .map_err(|_| anyhow::anyhow!("V2 fixture resolver poisoned"))?
            .swap(0, 1);
        assert_eq!(
            lease.recheck_publication_custody_v1(&custody, &mut budget),
            Err(IndexError::FenceLost)
        );
        drop(lease);
        custody.require_live_v1(&mut budget)?;
        let probes = [
            File::open(&paths[0])?,
            File::open(&paths[1])?,
            File::open(&paths[2])?,
            File::open(&paths[3])?,
        ];
        for probe in &probes {
            assert_eq!(
                flock(probe, FlockOperation::NonBlockingLockExclusive),
                Err(rustix::io::Errno::WOULDBLOCK)
            );
        }
        drop(custody);
        for probe in &probes {
            flock(probe, FlockOperation::NonBlockingLockExclusive)?;
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sealed_v2_refuses_incomplete_or_misplaced_rights_and_poisoned_replies() -> anyhow::Result<()>
    {
        use rustix::fs::{FlockOperation, flock};
        use std::os::fd::AsFd as _;

        let binding = fixture_identity();
        let scope = Digest([16; 32]);
        let placeholder = NativePreparedSourceCustodyFileIdentityV1 {
            device: 1,
            inode: 2,
            owner_uid: 3,
        };
        for (offset, count, kind, version, id) in [
            (0, 0, SOURCE_CUSTODY, 2, 1),
            (0, 1, SOURCE_CUSTODY, 2, 1),
            (0, 5, SOURCE_CUSTODY, 2, 1),
            (1, 4, SOURCE_CUSTODY, 2, 1),
            (4, 4, SOURCE_CUSTODY, 2, 1),
            (0, 4, REFUSED, 2, 1),
            (0, 4, SOURCE_CUSTODY, 1, 1),
            (0, 4, SOURCE_CUSTODY, 2, 2),
        ] {
            let (local, mut sender) = UnixStream::pair()?;
            let authority = sealed_transport_fixture(
                local,
                scope,
                Arc::new(OriginalCustodyFixture {
                    scope,
                    binding,
                    physical: Mutex::new([placeholder; 4]),
                    approval_sha256: Mutex::new(Some(Digest([0; 32]))),
                }),
            )?;
            let contender = tempfile::NamedTempFile::new()?;
            let offered = File::open(contender.path())?;
            flock(&offered, FlockOperation::NonBlockingLockShared)?;
            let rights = [offered.as_fd(); 5];
            send_custody_test_reply(
                &mut sender,
                offset,
                json!([version, 1, kind, id, null]),
                &rights[..count],
            )?;
            drop(offered);

            assert!(matches!(
                authority
                    .peer
                    .exchange(SOURCE_CUSTODY, 1, Value::Null, None, None),
                Err(IndexError::FenceLost)
            ));
            assert!(matches!(
                authority
                    .peer
                    .exchange(SOURCE_CUSTODY, 1, Value::Null, None, None),
                Err(IndexError::SnapshotUnavailable)
            ));
            flock(
                contender.as_file(),
                FlockOperation::NonBlockingLockExclusive,
            )?;
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sealed_v2_rejects_correctly_framed_rights_in_foreign_roles() -> anyhow::Result<()> {
        use rustix::fs::{FlockOperation, flock};
        use std::{os::fd::AsFd as _, os::unix::fs::MetadataExt as _};

        let binding = fixture_identity();
        let scope = Digest([16; 32]);
        let root = tempfile::tempdir()?;
        let paths =
            ["lifecycle", "current", "snapshot", "objects"].map(|name| root.path().join(name));
        for path in &paths[..2] {
            drop(File::create(path)?);
        }
        for path in &paths[2..] {
            std::fs::create_dir(path)?;
        }
        let physical = paths.each_ref().map(|path| {
            let metadata = path.metadata().expect("custody fixture metadata");
            NativePreparedSourceCustodyFileIdentityV1 {
                device: metadata.dev(),
                inode: metadata.ino(),
                owner_uid: metadata.uid(),
            }
        });
        let (local, mut remote) = UnixStream::pair()?;
        let inherited_alias = local.try_clone()?;
        let authority = sealed_transport_fixture(
            local,
            scope,
            Arc::new(OriginalCustodyFixture {
                scope,
                binding,
                physical: Mutex::new(physical),
                approval_sha256: Mutex::new(None),
            }),
        )?;
        let offer = [
            File::open(&paths[0])?,
            File::open(&paths[1])?,
            File::open(&paths[2])?,
            File::open(&paths[3])?,
        ];
        for file in &offer {
            flock(file, FlockOperation::NonBlockingLockShared)?;
        }
        remote.set_read_timeout(Some(Duration::from_secs(2)))?;
        let worker = thread::spawn(move || -> anyhow::Result<()> {
            assert_eq!(
                read_request(&mut remote)?[..4],
                [json!(2), json!(1), json!(ACQUIRE), json!(0)]
            );
            reply(
                &serde_json::to_vec(&json!([2, 1, ACQUIRE, 7, identity_wire(&binding)]))?,
                &mut remote,
            )?;
            assert_eq!(
                read_request(&mut remote)?,
                [
                    json!(2),
                    json!(2),
                    json!(SOURCE_CUSTODY),
                    json!(7),
                    Value::Null
                ]
            );
            send_custody_test_reply(
                &mut remote,
                0,
                json!([2, 2, SOURCE_CUSTODY, 7, identity_wire(&binding)]),
                &[
                    offer[1].as_fd(),
                    offer[0].as_fd(),
                    offer[2].as_fd(),
                    offer[3].as_fd(),
                ],
            )?;
            // Keep the peer and its original FDs alive until the other end
            // shuts down. Closing just one local alias cannot produce EOF.
            let mut unexpected = [0_u8; 1];
            assert_eq!(remote.read(&mut unexpected)?, 0);
            Ok(())
        });
        let candidate = binding.candidate;
        let request = UpdateRequest {
            operation: candidate.attempt.operation,
            expected_view: candidate.prior_view,
            kind: UpdateKind::SourceAdvance(SourceTransition {
                expected_source: candidate.pinned_prior_source,
                owners: OwnerMutationSet {
                    root: MapRoot(None),
                    count: 0,
                    digest: Digest([15; 32]),
                },
                events: Vec::new(),
            }),
        };
        let mut budget = WorkBudget::new(
            WorkLimits {
                reads: 128,
                writes: 0,
                bytes: 64 * 1024,
                mutations: 0,
            },
            Instant::now() + CALL_LIMIT,
        );
        let lease = authority.acquire(&candidate, &request, &mut budget)?;
        assert!(matches!(
            lease.take_publication_custody_v1(&mut budget),
            Err(IndexError::FenceLost)
        ));
        worker
            .join()
            .map_err(|_| anyhow::anyhow!("V2 fixture peer panicked"))??;
        drop(inherited_alias);
        assert_eq!(
            lease.reopen(&mut budget),
            Err(IndexError::SnapshotUnavailable)
        );
        drop(lease);
        for path in &paths {
            let probe = File::open(path)?;
            flock(&probe, FlockOperation::NonBlockingLockExclusive)?;
        }
        Ok(())
    }

    // This peer only exercises Q framing. It is not an S Prepared authority.
    fn reply(bytes: &[u8], stream: &mut UnixStream) -> std::io::Result<()> {
        let length = u32::try_from(bytes.len()).map_err(std::io::Error::other)?;
        stream.write_all(&length.to_be_bytes())?;
        stream.write_all(bytes)
    }

    fn read_request(stream: &mut UnixStream) -> std::io::Result<[Value; 5]> {
        let mut prefix = [0; 4];
        stream.read_exact(&mut prefix)?;
        let length = usize::try_from(u32::from_be_bytes(prefix)).map_err(std::io::Error::other)?;
        if length > 8192 {
            return Err(std::io::Error::other("unexpected test frame length"));
        }
        let mut body = vec![0; length];
        stream.read_exact(&mut body)?;
        serde_json::from_slice(&body).map_err(std::io::Error::other)
    }

    fn test_budget(bytes: u64) -> WorkBudget {
        WorkBudget::new(
            WorkLimits {
                reads: 0,
                writes: 0,
                bytes,
                mutations: 0,
            },
            Instant::now() + Duration::from_secs(10),
        )
    }

    fn fixture_identity() -> NativePreparedSourceIdentityV1 {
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
        NativePreparedSourceIdentityV1 {
            candidate,
            claim: Digest([12; 32]),
            writer_pointer: Digest([13; 32]),
            staged_snapshot: Digest([14; 32]),
        }
    }

    #[test]
    fn product_input_reply_requires_bound_source_and_two_distinct_refs()
    -> Result<(), Box<dyn std::error::Error>> {
        let identity = fixture_identity();
        let candidate = identity.candidate;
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
    fn protected_seal_reply_requires_original_approval_and_canonical_source_seal()
    -> Result<(), IndexError> {
        let identity = fixture_identity();
        let approval = json!([
            identity_wire(&identity),
            identity.candidate.attempt,
            identity.candidate.immutable_request,
            identity.claim,
            ObjectRef(Digest([15; 32])),
            16,
            17,
            "original-approval",
            Digest([18; 32]),
        ]);
        let root = Digest([19; 32]);
        let transition = Digest([20; 32]);
        for (wire, role) in [
            (1, NativePreparedSourceSealRoleV1::InitialFull),
            (2, NativePreparedSourceSealRoleV1::Changed),
        ] {
            let approved =
                approved_seal_from_wire(json!([approval, [wire, 21, root, transition]]))?;
            assert_eq!(approved.approval.source, identity);
            assert_eq!(approved.approval.original_approval_digest, Digest([18; 32]));
            assert_eq!(
                approved.seal,
                NativePreparedSourceSealV1 {
                    role,
                    target_snapshot: 21,
                    storage_root: root,
                    transition,
                }
            );
        }
        for malformed in [
            approval.clone(),
            json!([approval, [0, 21, root, transition]]),
            json!([approval, [1, 0, root, transition]]),
            json!([approval, [2, 21, Digest([0; 32]), transition]]),
            json!([approval, [2, 21, root, Digest([0; 32])]]),
        ] {
            assert_eq!(
                approved_seal_from_wire(malformed),
                Err(IndexError::FenceLost)
            );
        }
        Ok(())
    }

    #[test]
    fn inherited_stream_stays_with_held_attempt_until_release()
    -> Result<(), Box<dyn std::error::Error>> {
        let (local, mut remote) = UnixStream::pair()?;
        remote.set_read_timeout(Some(Duration::from_secs(2)))?;
        let authority = InheritedPreparedSourceAuthorityV1::new(local)?;
        let identity = fixture_identity();
        let candidate = identity.candidate;
        let request = UpdateRequest {
            operation: candidate.attempt.operation,
            expected_view: candidate.prior_view,
            kind: UpdateKind::SourceAdvance(SourceTransition {
                expected_source: candidate.pinned_prior_source,
                owners: OwnerMutationSet {
                    root: MapRoot(None),
                    count: 0,
                    digest: Digest([17; 32]),
                },
                events: Vec::new(),
            }),
        };
        let mut competing = candidate;
        competing.attempt.operation.sequence += 1;
        let competing_request = UpdateRequest {
            operation: competing.attempt.operation,
            ..request.clone()
        };
        let original = format!(
            "{}\n{{ \"generation\": 7 }}",
            "\t".repeat(MAX_APPROVAL_RESERVATION - 32)
        );
        let reservation = original.clone();
        let worker = thread::spawn(move || -> std::io::Result<()> {
            for (seq, kind, id) in [
                (1, ACQUIRE, 0),
                (2, REOPEN, 71),
                (3, PRODUCT_INPUTS, 71),
                (4, APPROVAL_RESERVATION, 71),
                (5, APPROVAL_RESERVATION, 71),
                (6, RELEASE, 71),
                (7, ACQUIRE, 0),
                (8, RELEASE, 72),
                (9, ACQUIRE, 0),
                (10, ACQUIRE, 0),
                (11, REOPEN, 73),
            ] {
                let [version, request_seq, request_kind, lease, request_payload] =
                    read_request(&mut remote)?;
                assert_eq!(
                    [version, request_seq, request_kind, lease],
                    [json!(1), json!(seq), json!(kind), json!(id)]
                );
                if kind == APPROVAL_RESERVATION {
                    assert_eq!(request_payload, Value::Null);
                }
                let (reply_kind, reply_id, payload) = match (seq, kind) {
                    (1, ACQUIRE) | (2, REOPEN) => (kind, 71, identity_wire(&identity)),
                    (3, PRODUCT_INPUTS) => (
                        kind,
                        id,
                        json!([
                            identity_wire(&identity),
                            ObjectRef(Digest([21; 32])),
                            ObjectRef(Digest([22; 32]))
                        ]),
                    ),
                    (4, APPROVAL_RESERVATION) => (REFUSED, id, json!("unavailable")),
                    (5, APPROVAL_RESERVATION) => {
                        (kind, id, json!([Digest([29; 32]), &reservation]))
                    }
                    (7, ACQUIRE) => (
                        kind,
                        72,
                        identity_wire(&NativePreparedSourceIdentityV1 {
                            candidate: competing,
                            ..identity
                        }),
                    ),
                    (9, ACQUIRE) => (REFUSED, 0, json!("revoked")),
                    (10, ACQUIRE) => (kind, 73, identity_wire(&identity)),
                    (11, REOPEN) => (REFUSED, id, json!("revoked")),
                    _ => (kind, id, Value::Null),
                };
                let response = serde_json::to_vec(&json!([1, seq, reply_kind, reply_id, payload]))
                    .map_err(std::io::Error::other)?;
                reply(&response, &mut remote)?;
            }
            // Keep the peer open to observe local shutdown before RELEASE.
            assert_eq!(remote.read(&mut [0; 1])?, 0);
            Ok(())
        });
        let mut budget = test_budget(65_536);
        let first = authority.acquire(&candidate, &request, &mut budget)?;
        assert!(matches!(
            authority.acquire(&competing, &competing_request, &mut budget),
            Err(IndexError::SnapshotUnavailable)
        ));
        assert_eq!(first.reopen(&mut budget)?, identity);
        let inputs = first.reopen_product_inputs(&mut budget)?;
        assert_eq!(inputs.runtime_metadata, ObjectRef(Digest([22; 32])));
        assert!(matches!(
            first.reopen_product_approval_reservation(&mut budget),
            Err(IndexError::SnapshotUnavailable)
        ));
        let observed = first.reopen_product_approval_reservation(&mut budget)?;
        assert_eq!(observed.scope, Digest([29; 32]));
        assert_eq!(observed.reservation, original);
        drop(first);
        let second = authority.acquire(&competing, &competing_request, &mut budget)?;
        assert_eq!(second.binding().candidate, competing);
        drop(second);
        assert!(matches!(
            authority.acquire(&candidate, &request, &mut budget),
            Err(IndexError::FenceLost)
        ));
        let third = authority.acquire(&candidate, &request, &mut budget)?;
        assert_eq!(third.reopen(&mut budget), Err(IndexError::FenceLost));
        drop(third);
        assert!(matches!(
            authority.acquire(&candidate, &request, &mut budget),
            Err(IndexError::SnapshotUnavailable)
        ));
        worker
            .join()
            .map_err(|_| std::io::Error::other("peer worker panicked"))??;
        Ok(())
    }

    #[test]
    fn local_request_refusal_leaves_the_stream_and_sequence_available()
    -> Result<(), Box<dyn std::error::Error>> {
        let (local, mut remote) = UnixStream::pair()?;
        remote.set_read_timeout(Some(Duration::from_secs(2)))?;
        let authority = InheritedPreparedSourceAuthorityV1::new(local)?;
        assert!(matches!(
            authority
                .peer
                .exchange(ACQUIRE, 0, Value::Null, Some(&mut test_budget(0)), None),
            Err(IndexError::ResourceLimited)
        ));
        let worker = thread::spawn(move || -> std::io::Result<()> {
            assert_eq!(
                read_request(&mut remote)?,
                [json!(1), json!(1), json!(1), json!(0), Value::Null]
            );
            reply(br#"[1,1,4,0,"unavailable"]"#, &mut remote)
        });
        let received = authority
            .peer
            .exchange(ACQUIRE, 0, Value::Null, None, None)?;
        assert_eq!(refusal(&received)?, IndexError::SnapshotUnavailable);
        worker
            .join()
            .map_err(|_| std::io::Error::other("peer worker panicked"))??;
        Ok(())
    }

    #[test]
    fn foreign_sequence_closes_inherited_channel() -> Result<(), Box<dyn std::error::Error>> {
        let (local, mut remote) = UnixStream::pair()?;
        let authority = InheritedPreparedSourceAuthorityV1::new(local)?;
        let worker = thread::spawn(move || -> std::io::Result<()> {
            let _request = read_request(&mut remote)?;
            reply(br#"[1,999,1,17,null]"#, &mut remote)
        });
        let result = authority.peer.exchange(ACQUIRE, 0, Value::Null, None, None);
        assert!(matches!(result, Err(IndexError::FenceLost)));
        worker
            .join()
            .map_err(|_| std::io::Error::other("peer worker panicked"))??;
        assert!(matches!(
            authority.peer.exchange(ACQUIRE, 0, Value::Null, None, None),
            Err(IndexError::SnapshotUnavailable)
        ));
        Ok(())
    }

    #[test]
    fn inherited_v1_rejects_reissued_or_regressed_lease_id()
    -> Result<(), Box<dyn std::error::Error>> {
        for invalid_id in [17, 16] {
            let (local, mut remote) = UnixStream::pair()?;
            remote.set_read_timeout(Some(Duration::from_secs(2)))?;
            let authority = InheritedPreparedSourceAuthorityV1::new(local)?;
            let worker = thread::spawn(move || -> std::io::Result<()> {
                for (seq, kind, request_id, response_id) in [
                    (1, ACQUIRE, 0, 17),
                    (2, RELEASE, 17, 17),
                    (3, ACQUIRE, 0, invalid_id),
                ] {
                    assert_eq!(
                        read_request(&mut remote)?,
                        [
                            json!(1),
                            json!(seq),
                            json!(kind),
                            json!(request_id),
                            Value::Null
                        ]
                    );
                    let bytes = serde_json::to_vec(&json!([1, seq, kind, response_id, null]))
                        .map_err(std::io::Error::other)?;
                    reply(&bytes, &mut remote)?;
                }
                assert_eq!(remote.read(&mut [0; 1])?, 0);
                Ok(())
            });
            let first = authority
                .peer
                .exchange(ACQUIRE, 0, Value::Null, None, None)?;
            assert_eq!(first.lease_id, 17);
            let released = authority
                .peer
                .exchange(RELEASE, first.lease_id, Value::Null, None, None)?;
            assert_eq!(released.lease_id, first.lease_id);
            assert!(matches!(
                authority.peer.exchange(ACQUIRE, 0, Value::Null, None, None),
                Err(IndexError::FenceLost)
            ));
            assert!(matches!(
                authority.peer.exchange(ACQUIRE, 0, Value::Null, None, None),
                Err(IndexError::SnapshotUnavailable)
            ));
            worker
                .join()
                .map_err(|_| std::io::Error::other("peer worker panicked"))??;
        }
        Ok(())
    }

    #[test]
    fn disconnected_peer_refuses_without_a_local_lease() -> Result<(), Box<dyn std::error::Error>> {
        let (local, remote) = UnixStream::pair()?;
        let authority = InheritedPreparedSourceAuthorityV1::new(local)?;
        drop(remote);
        assert!(matches!(
            authority.peer.exchange(ACQUIRE, 0, Value::Null, None, None),
            Err(IndexError::SnapshotUnavailable)
        ));
        Ok(())
    }
}
