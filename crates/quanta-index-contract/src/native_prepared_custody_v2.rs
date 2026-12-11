//! Original custody readback installed independently of the Prepared stream.

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::{
    RepoId, RevisionId,
    index::{AttemptRef, Digest, ObjectRef, OperationKey, ViewRef},
};

pub const PREPARED_CUSTODY_INSTALLATION_FILE_V2: &str = "installation-v2.json";
pub const MAX_PREPARED_CUSTODY_RECORD_BYTES_V2: usize = 16 * 1024;
pub const MAX_ORIGINAL_APPROVAL_RESERVATION_BYTES_V1: usize = 4096;
pub const MAX_PROTECTED_STRUCTURAL_GRANT_BYTES_V1: usize = 4096;
const SOURCE_DOMAIN_V1: &[u8] = b"semantica.product-runtime-catalog-source.v1\0";

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativePreparedCustodyInstallationV2 {
    pub q_config_sha256: Digest,
    pub installation_scope: Digest,
    pub source_peer_uid: u32,
    pub source_executable_device: u64,
    pub source_executable_inode: u64,
}

/// A Structural-specific grant published by the Original custody owner. Its
/// authenticated installation directory supplies trust in the expected digest.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativeProtectedStructuralGrantV1 {
    pub q_config_sha256: Digest,
    pub installation_scope: Digest,
    pub query_uid: u32,
    pub source_view: ViewRef,
    pub repository: RepoId,
    pub revision: RevisionId,
    pub source_cut: Digest,
    pub observation_digest: Digest,
    pub observation_policy: Digest,
}

pub fn native_protected_structural_grant_name_v1(
    uid: u32,
    source_view: ViewRef,
    repository: &RepoId,
    revision: &RevisionId,
) -> Result<String, serde_json::Error> {
    let mut digest = Sha256::new();
    digest.update(b"quanta-index/original-protected-structural-grant/v1\0");
    serde_json::to_writer(&mut digest, &(uid, source_view, repository, revision))?;
    Ok(format!("structural-read-v1-{:x}.json", digest.finalize()))
}

pub fn native_protected_structural_observation_name_v1(observation: Digest) -> String {
    use std::fmt::Write as _;
    let mut name = String::from("structural-observation-v1-");
    for byte in observation.0 {
        let _ = write!(name, "{byte:02x}");
    }
    name.push_str(".bin");
    name
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativePreparedCustodyRoleV2 {
    /// Canonical installed name in Q's mount namespace.
    pub path: String,
    pub device: u64,
    pub inode: u64,
    pub owner_uid: u32,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativePreparedCustodySnapshotV2 {
    pub tree_id: u64,
    pub uuid: [u8; 16],
    pub parent_uuid: [u8; 16],
    pub generation: u64,
}

impl NativePreparedCustodySnapshotV2 {
    pub fn retention_wire_v2(&self) -> [u8; 48] {
        let mut wire = [0; 48];
        wire[..8].copy_from_slice(&self.tree_id.to_le_bytes());
        wire[8..24].copy_from_slice(&self.uuid);
        wire[24..40].copy_from_slice(&self.parent_uuid);
        wire[40..].copy_from_slice(&self.generation.to_le_bytes());
        wire
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativePreparedCustodyRecordV2 {
    pub installation_scope: Digest,
    pub attempt: AttemptRef,
    pub immutable_request: ObjectRef,
    pub prior_view: ViewRef,
    pub next_view: ViewRef,
    pub input_context_digest: Digest,
    pub claim: Digest,
    pub writer_pointer: Digest,
    pub staged_snapshot: Digest,
    pub approval_reservation_sha256: Digest,
    pub lifecycle: NativePreparedCustodyRoleV2,
    pub current: NativePreparedCustodyRoleV2,
    pub btrfs_snapshot: NativePreparedCustodyRoleV2,
    pub source_cas_objects: NativePreparedCustodyRoleV2,
    pub snapshot_identity: NativePreparedCustodySnapshotV2,
}

pub fn native_prepared_custody_record_name_v2(attempt: AttemptRef) -> String {
    format!(
        "original-v2-{:032x}-{}.json",
        u128::from_be_bytes(attempt.attempt.0),
        attempt.fence
    )
}

pub fn original_approval_operation_locator_v1(source: OperationKey) -> [u8; 120] {
    let mut operation = [0; 120];
    operation[..16].copy_from_slice(&source.workspace.tenant.0);
    operation[16..32].copy_from_slice(&source.workspace.collection.0);
    operation[32..48].copy_from_slice(&source.workspace.worktree.0);
    operation[48..64].copy_from_slice(&source.workspace.slot.0);
    operation[64..72].copy_from_slice(&source.epoch.to_be_bytes());
    operation[72..88].copy_from_slice(&source.producer.0);
    operation[88..104].copy_from_slice(&source.stream.0);
    operation[104..112].copy_from_slice(&source.stream_epoch.to_be_bytes());
    operation[112..].copy_from_slice(&source.sequence.to_be_bytes());
    operation
}

pub fn original_approval_outbox_locator_v1(scope: &[u8; 32], operation: &[u8; 120]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(SOURCE_DOMAIN_V1);
    hasher.update(operation);
    let mut locator = String::with_capacity(129);
    use std::fmt::Write as _;
    for byte in scope {
        let _ = write!(locator, "{byte:02x}");
    }
    let _ = write!(locator, ".{:x}", hasher.finalize());
    locator
}

pub fn original_approval_reservation_name_v1(scope: &[u8; 32], operation: &[u8; 120]) -> String {
    format!(
        "{}.reservation.json",
        original_approval_outbox_locator_v1(scope, operation)
    )
}
