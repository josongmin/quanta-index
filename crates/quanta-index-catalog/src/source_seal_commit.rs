use quanta_index_core::index::{AttemptRef, Digest, IndexError, ObjectRef, SourceCut, ViewRef};

use crate::SqliteCatalog;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativePreparedSourceSealRoleV1 {
    InitialFull,
    Changed,
}

/// The installed producer's original Source commitment. It is not a Q
/// SourceCut digest or evidence that the Catalog has published it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativePreparedSourceSealV1 {
    pub role: NativePreparedSourceSealRoleV1,
    pub target_snapshot: u64,
    pub storage_root: Digest,
    pub transition: Digest,
}

impl NativePreparedSourceSealV1 {
    pub fn require_valid(self) -> Result<(), IndexError> {
        if self.target_snapshot == 0 || [self.storage_root.0, self.transition.0].contains(&[0; 32])
        {
            return Err(IndexError::FenceLost);
        }
        Ok(())
    }
}

/// Exact Published binding demanded of the seal-enabled SQLite transaction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeSourceSealCommitBindingV1 {
    pub attempt: AttemptRef,
    pub immutable_request: ObjectRef,
    pub prepared_claim_digest: Digest,
    pub prior_view: ViewRef,
    pub prior_source: SourceCut,
    pub published_view: ViewRef,
    pub published_source: SourceCut,
    pub seal: NativePreparedSourceSealV1,
}

/// Evidence from the Catalog that atomically published the exact binding.
/// The Catalog may issue it only after committing both durable records or
/// after independently reading both from the same existing-only transaction.
#[must_use]
pub struct CommittedNativeSourceSealV1<'a> {
    pub(crate) catalog: &'a SqliteCatalog,
    pub(crate) binding: NativeSourceSealCommitBindingV1,
}

impl CommittedNativeSourceSealV1<'_> {
    pub fn require_exact_v1(
        self,
        catalog: &SqliteCatalog,
        expected: NativeSourceSealCommitBindingV1,
    ) -> Result<ViewRef, IndexError> {
        if !std::ptr::eq(self.catalog, catalog) || self.binding != expected {
            return Err(IndexError::FenceLost);
        }
        Ok(self.binding.published_view)
    }
}
