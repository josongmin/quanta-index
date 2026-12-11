use quanta_index_contract::source_observation_manifest_v1::{
    SourceObservationIncludedV1, VerifiedSourceObservationManifestV1,
};
use sha2::{Digest as _, Sha256};

use super::{Digest, IndexError, MemoryLease, WorkBudget, WorkUsage};

/// A verified Original manifest and its retained allocation custody.
#[derive(Debug)]
pub struct ProtectedTextObservation {
    manifest: VerifiedSourceObservationManifestV1,
    _memory: MemoryLease,
}

impl ProtectedTextObservation {
    pub fn new(manifest: VerifiedSourceObservationManifestV1, memory: MemoryLease) -> Self {
        Self {
            manifest,
            _memory: memory,
        }
    }

    pub fn digest(&self) -> Digest {
        Digest(self.manifest.digest_v1())
    }

    pub fn included(&self) -> &[SourceObservationIncludedV1] {
        self.manifest.included_v1()
    }

    pub fn find_included(
        &self,
        path: &str,
        budget: &mut WorkBudget,
    ) -> Result<Option<&SourceObservationIncludedV1>, IndexError> {
        let rows = self.included();
        let mut low = 0;
        let mut high = rows.len();
        while low < high {
            let middle = usize::midpoint(low, high);
            let row = &rows[middle];
            let bytes = u64::try_from(row.path.len().max(path.len()))
                .map_err(|_width| IndexError::ResourceLimited)?;
            budget.charge(WorkUsage {
                bytes,
                ..WorkUsage::default()
            })?;
            match row.path.as_str().cmp(path) {
                std::cmp::Ordering::Less => low = middle + 1,
                std::cmp::Ordering::Equal => return Ok(Some(row)),
                std::cmp::Ordering::Greater => high = middle,
            }
        }
        budget.checkpoint()?;
        Ok(None)
    }

    pub fn verify_body(
        &self,
        path: &str,
        bytes: &[u8],
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        let row = self
            .find_included(path, budget)?
            .ok_or(IndexError::SnapshotUnavailable)?;
        let length = u64::try_from(bytes.len()).map_err(|_width| IndexError::ResourceLimited)?;
        if row.byte_len != length {
            return Err(IndexError::DigestConflict);
        }
        budget.charge(WorkUsage {
            bytes: length,
            ..WorkUsage::default()
        })?;
        let mut hash = Sha256::new();
        for chunk in bytes.chunks(64 * 1024) {
            budget.checkpoint()?;
            hash.update(chunk);
        }
        budget.checkpoint()?;
        let actual: [u8; 32] = hash.finalize().into();
        if actual != row.sha256 {
            return Err(IndexError::DigestConflict);
        }
        Ok(())
    }
}
