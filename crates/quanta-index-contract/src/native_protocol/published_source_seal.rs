//! Exact operation evidence retained by the Catalog after Source publication.

use crate::index::{AttemptRef, Digest, ObjectRef, OperationKey, SourceCut, ViewRef};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativePreparedSourceSealRoleV1 {
    InitialFull,
    Changed,
}

/// Original Source commitment supplied by the installed Prepared owner.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativePreparedSourceSealV1 {
    pub role: NativePreparedSourceSealRoleV1,
    pub target_snapshot: u64,
    pub storage_root: Digest,
    pub transition: Digest,
}

impl NativePreparedSourceSealV1 {
    #[must_use]
    pub fn is_valid(self) -> bool {
        self.target_snapshot != 0 && ![self.storage_root.0, self.transition.0].contains(&[0; 32])
    }
}

/// Exact Published binding of the seal-enabled Catalog transaction.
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

impl NativeSourceSealCommitBindingV1 {
    #[must_use]
    pub fn matches_request_v1(&self, operation: OperationKey, request: ObjectRef) -> bool {
        self.attempt.operation == operation
            && self.attempt.attempt.0 != [0; 16]
            && self.attempt.fence != 0
            && self.immutable_request == request
            && self.seal.is_valid()
            && self.prior_view.workspace == operation.workspace
            && self.published_view.workspace == operation.workspace
            && self.prior_view.epoch == operation.epoch
            && self.published_view.epoch == operation.epoch
            && self.prior_view.sequence.checked_add(1) == Some(self.published_view.sequence)
            && self.prior_source != self.published_source
            && ![
                self.prior_view.digest,
                self.published_view.digest,
                self.immutable_request.0,
                self.prepared_claim_digest,
            ]
            .contains(&Digest([0; 32]))
    }
}

/// Durable operation evidence. Its view and objects may already be reclaimed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativePublishedSourceSealV1 {
    pub binding: NativeSourceSealCommitBindingV1,
    pub input_context_digest: Digest,
    pub staged_snapshot: Digest,
}

impl NativePublishedSourceSealV1 {
    #[must_use]
    pub fn matches_request_v1(&self, operation: OperationKey, request: ObjectRef) -> bool {
        self.binding.matches_request_v1(operation, request)
            && self.staged_snapshot != Digest([0; 32])
            && self.binding.published_source.input_context_digest().ok()
                == Some(self.input_context_digest)
    }
}

quanta_index_contract_base::native_serde_enum!(NativePreparedSourceSealRoleV1 {
    units { InitialFull = 0, Changed = 1 }
    newtypes {}
    records {}
});
quanta_index_contract_base::native_serde_struct!(NativePreparedSourceSealV1 {
    role: NativePreparedSourceSealRoleV1,
    target_snapshot: u64,
    storage_root: Digest,
    transition: Digest
});
quanta_index_contract_base::native_serde_struct!(NativeSourceSealCommitBindingV1 {
    attempt: AttemptRef,
    immutable_request: ObjectRef,
    prepared_claim_digest: Digest,
    prior_view: ViewRef,
    prior_source: SourceCut,
    published_view: ViewRef,
    published_source: SourceCut,
    seal: NativePreparedSourceSealV1
});
quanta_index_contract_base::native_serde_struct!(NativePublishedSourceSealV1 {
    binding: NativeSourceSealCommitBindingV1,
    input_context_digest: Digest,
    staged_snapshot: Digest
});
