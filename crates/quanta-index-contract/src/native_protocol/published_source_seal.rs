//! Exact operation evidence retained by the Catalog after Source publication.

use crate::index::{
    AttemptRef, Digest, HistoryGenerationInputV1, HistorySourceCutV1, IndexInstanceId, ObjectRef,
    OperationKey, SourceCut, UpdateRequest, ViewRef,
};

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

/// History values read from one authenticated view while its objects still exist.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeSourceHistoryMemberV1 {
    pub instance: IndexInstanceId,
    pub member: ObjectRef,
    pub source_input: ObjectRef,
    pub cut: HistorySourceCutV1,
}

/// History across the Source publication. Bootstrap has no predecessor;
/// its exact input closure is named by the published member's source input.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeSourceHistoryEvidenceV1 {
    pub prior_profile: ObjectRef,
    pub published_profile: ObjectRef,
    pub predecessor: Option<NativeSourceHistoryMemberV1>,
    pub published: NativeSourceHistoryMemberV1,
    pub generation_inputs: Option<HistoryGenerationInputV1>,
}

impl NativeSourceHistoryEvidenceV1 {
    #[must_use]
    pub fn is_valid_v1(&self) -> bool {
        let zero = Digest([0; 32]);
        self.predecessor.is_some() == self.generation_inputs.is_some()
            && ![self.prior_profile.0, self.published_profile.0].contains(&zero)
            && self.predecessor.as_ref().is_none_or(|prior| {
                let next = &self.published.cut;
                next.durable_epoch.get() == 1
                    && prior.cut.generation.is_next_generation_of_repo_v1(
                        &next.generation.repo_id,
                        next.generation.generation,
                    )
            })
            && self
                .predecessor
                .iter()
                .chain(std::iter::once(&self.published))
                .all(|member| {
                    member.cut.durable_epoch.get() != 0
                        && ![
                            member.member.0,
                            member.source_input.0,
                            member.cut.snapshot_digest,
                            member.cut.replay_start,
                        ]
                        .contains(&zero)
                })
    }
}

/// Published History retained with the authenticated Source seal.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativePublishedSourceHistoryV1 {
    pub binding: NativeSourceSealCommitBindingV1,
    pub history: NativeSourceHistoryEvidenceV1,
}

impl NativePublishedSourceHistoryV1 {
    #[must_use]
    pub fn matches_request_v1(&self, operation: OperationKey, request: ObjectRef) -> bool {
        self.binding.matches_request_v1(operation, request) && self.history.is_valid_v1()
    }

    /// Compare readback against a caller's authenticated request and preparation.
    /// The caller supplies the original seal, prior profile and input closure from that authority.
    #[must_use]
    pub fn matches_original_source_request_v1(
        &self,
        request: &UpdateRequest,
        original: NativeSourceSealCommitBindingV1,
        prior_profile: ObjectRef,
        generation_inputs: Option<HistoryGenerationInputV1>,
    ) -> bool {
        let Some(source) = request.kind.source_transition_v1() else {
            return false;
        };
        if self.binding != original
            || !self.matches_request_v1(request.operation, original.immutable_request)
            || self.binding.prior_view != request.expected_view
            || self.binding.prior_source != source.expected_source
            || self.history.prior_profile != prior_profile
            || self.history.generation_inputs != generation_inputs
        {
            return false;
        }
        let published = &self.history.published;
        if let Some(initial) = request.kind.source_history_bootstrap_v1() {
            return initial.expected.is_none()
                && self.history.predecessor.is_none()
                && self.history.published_profile == initial.profile
                && published.instance == initial.instance
                && published.source_input == initial.input
                && published.cut == initial.next;
        }
        let Some(advance) = request.kind.history_generation_advance_v1() else {
            return false;
        };
        self.history.published_profile == advance.profile
            && published.instance == advance.instance
            && published.source_input == advance.input
            && self.history.predecessor.as_ref().is_some_and(|prior| {
                prior.instance == advance.prior_instance && prior.cut == advance.expected
            })
    }
}

quanta_index_contract_base::native_serde_struct!(NativeSourceHistoryMemberV1 {
    instance: IndexInstanceId,
    member: ObjectRef,
    source_input: ObjectRef,
    cut: HistorySourceCutV1
});
quanta_index_contract_base::native_serde_struct!(NativeSourceHistoryEvidenceV1 {
    prior_profile: ObjectRef,
    published_profile: ObjectRef,
    predecessor: Option<NativeSourceHistoryMemberV1>,
    published: NativeSourceHistoryMemberV1,
    generation_inputs: Option<HistoryGenerationInputV1>
});
quanta_index_contract_base::native_serde_struct!(NativePublishedSourceHistoryV1 {
    binding: NativeSourceSealCommitBindingV1,
    history: NativeSourceHistoryEvidenceV1
});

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
