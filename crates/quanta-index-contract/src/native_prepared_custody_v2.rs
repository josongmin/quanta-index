//! Original custody readback installed independently of the Prepared stream.

use serde::{Deserialize, Serialize};

use crate::index::{AttemptRef, Digest, ObjectRef, ViewRef};

pub const PREPARED_CUSTODY_INSTALLATION_FILE_V2: &str = "installation-v2.json";
pub const MAX_PREPARED_CUSTODY_RECORD_BYTES_V2: usize = 16 * 1024;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativePreparedCustodyInstallationV2 {
    pub q_config_sha256: Digest,
    pub installation_scope: Digest,
    pub source_peer_uid: u32,
    pub source_executable_device: u64,
    pub source_executable_inode: u64,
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
