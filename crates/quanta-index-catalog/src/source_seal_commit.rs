use quanta_index_core::index::{IndexError, ViewRef};

use crate::{NativeSourceSealCommitBindingV1, SqliteCatalog};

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
