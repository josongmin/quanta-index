//! Wire identities shared by cutover evidence and the Source restore manifest.

use crate::index::{
    Digest, ObjectRef, OperationKey, SourceCut, SourceOperationMode, SourceTextAdmission, ViewRef,
};
use quanta_index_contract_base::NativeCutoverDigest64V1;

/// An authenticated signed-store target. `expected_source` is the prior CAS
/// cut; a Q receiver must independently read the actually Published `SourceCut`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeCutoverEvidenceTargetV1 {
    pub operation: OperationKey,
    pub expected_view: ViewRef,
    pub expected_source: SourceCut,
    pub expected_profile: ObjectRef,
    pub source_mode: SourceOperationMode,
    pub event_predecessor: u64,
    pub event_sequence: u64,
    pub owner_identity_policy_digest: Digest,
    pub text_admission: SourceTextAdmission,
    pub canonical_target_digest: Digest,
}
crate::native_serde_struct!(NativeCutoverEvidenceTargetV1 {
    operation: OperationKey,
    expected_view: ViewRef,
    expected_source: SourceCut,
    expected_profile: ObjectRef,
    source_mode: SourceOperationMode,
    event_predecessor: u64,
    event_sequence: u64,
    owner_identity_policy_digest: Digest,
    text_admission: SourceTextAdmission,
    canonical_target_digest: Digest
});

/// The existing producer's committed Source association. Ordinary Replay and
/// Native initial and completed Watch facts reuse these exact axes and wire.
/// Terminal/ACK and Q publication identities remain on their existing facts.
/// Decoding this tuple never proves that its producer or publication is genuine.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeCutoverEvidenceSourcePublicationBindingV1 {
    pub transition_digest: NativeCutoverDigest64V1,
    pub completion_pointer_digest: NativeCutoverDigest64V1,
    pub physical_target_source_digest: NativeCutoverDigest64V1,
    pub target_snapshot_id: u64,
}
crate::native_serde_struct!(NativeCutoverEvidenceSourcePublicationBindingV1 {
    transition_digest: NativeCutoverDigest64V1,
    completion_pointer_digest: NativeCutoverDigest64V1,
    physical_target_source_digest: NativeCutoverDigest64V1,
    target_snapshot_id: u64
});

/// Addressed Semantica C1 Source evidence. The Source manifest commits the
/// typed edits and predecessor Current; the commitment digest commits the
/// predecessor Store and the base/target C1 axes. The operation, request and
/// attempt digests belong to the held Semantica Source CAS reservation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeCutoverC1SourceIdentityV2 {
    pub repository_digest: Digest,
    pub source_manifest_digest: Digest,
    pub predecessor_current_digest: Digest,
    pub normalized_edits_digest: Digest,
    pub source_operation_digest: Digest,
    pub source_request_digest: Digest,
    pub source_cas_attempt_digest: Digest,
    pub source_commitment_transition_digest: Digest,
    pub publication_intent_digest: Digest,
    pub completion_pointer_digest: Digest,
    pub target_snapshot_id: u64,
}
crate::native_serde_struct!(NativeCutoverC1SourceIdentityV2 {
    repository_digest: Digest,
    source_manifest_digest: Digest,
    predecessor_current_digest: Digest,
    normalized_edits_digest: Digest,
    source_operation_digest: Digest,
    source_request_digest: Digest,
    source_cas_attempt_digest: Digest,
    source_commitment_transition_digest: Digest,
    publication_intent_digest: Digest,
    completion_pointer_digest: Digest,
    target_snapshot_id: u64
});

/// The Source identity subrecord in writer ACK v8. The complete signed ACK
/// also authenticates its own writer attempt, marker, handoff artifacts and
/// QMP receipt. The operation and request reference here address Q objects.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeCutoverC1AckSourceBindingV8 {
    pub version: u16,
    pub operation: OperationKey,
    pub request_ref: ObjectRef,
    pub source: NativeCutoverC1SourceIdentityV2,
    pub q_source_storage_root_digest: Digest,
    pub q_source_transition_digest: Digest,
}
crate::native_serde_struct!(NativeCutoverC1AckSourceBindingV8 {
    version: u16,
    operation: OperationKey,
    request_ref: ObjectRef,
    source: NativeCutoverC1SourceIdentityV2,
    q_source_storage_root_digest: Digest,
    q_source_transition_digest: Digest
});

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeCutoverC1AckSourceMismatchV8 {
    UnsupportedVersion,
    MissingIdentity,
    Operation,
    Source,
    QPhysicalSource,
}

impl NativeCutoverC1AckSourceBindingV8 {
    pub const VERSION: u16 = 8;

    /// Compare a signed ACK with independently authenticated Source, operation
    /// and Q physical publication evidence. Decoding does not grant authority.
    pub fn require_matches_v8(
        &self,
        expected: &Self,
    ) -> Result<(), NativeCutoverC1AckSourceMismatchV8> {
        use NativeCutoverC1AckSourceMismatchV8::{Operation, QPhysicalSource, Source};

        self.validate_v8()?;
        expected.validate_v8()?;
        if self.operation != expected.operation || self.request_ref != expected.request_ref {
            return Err(Operation);
        }
        if self.source != expected.source {
            return Err(Source);
        }
        if self.q_source_storage_root_digest != expected.q_source_storage_root_digest
            || self.q_source_transition_digest != expected.q_source_transition_digest
        {
            return Err(QPhysicalSource);
        }
        Ok(())
    }

    pub(crate) fn validate_v8(&self) -> Result<(), NativeCutoverC1AckSourceMismatchV8> {
        use NativeCutoverC1AckSourceMismatchV8::{MissingIdentity, UnsupportedVersion};

        if self.version != Self::VERSION {
            return Err(UnsupportedVersion);
        }
        if self.operation.sequence == 0
            || self.source.target_snapshot_id == 0
            || [
                self.request_ref.0,
                self.source.repository_digest,
                self.source.source_manifest_digest,
                self.source.predecessor_current_digest,
                self.source.normalized_edits_digest,
                self.source.source_operation_digest,
                self.source.source_request_digest,
                self.source.source_cas_attempt_digest,
                self.source.source_commitment_transition_digest,
                self.source.publication_intent_digest,
                self.source.completion_pointer_digest,
                self.q_source_storage_root_digest,
                self.q_source_transition_digest,
            ]
            .contains(&Digest([0; 32]))
        {
            return Err(MissingIdentity);
        }
        Ok(())
    }
}

pub(crate) fn canonical_digest64(digest: &NativeCutoverDigest64V1) -> bool {
    digest
        .0
        .iter()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte))
}
