//! Format 7 retains the existing physical publication evidence and binds the
//! C1 suffix to the same immutable writer attempts. It uses evidence descriptor
//! 6; descriptor 7 remains the independent Legacy History writer fence.

use super::{
    NativeCutoverDigest64V1, NativeCutoverEvidenceSyntaxErrorV1 as SyntaxError,
    NativeCutoverPreviousPublicationV6, NativeCutoverSourceOnlyEvidenceV6,
    NativeCutoverSourceOnlyPublicationV7, NativeCutoverWriterAckV7,
};
use crate::index::{Digest, ObjectRef, OperationKey};
use crate::native_cutover_source_binding::{
    NativeCutoverC1AckSourceBindingV8, NativeCutoverC1AckSourceMismatchV8,
};

#[path = "source_only_v7/ack8_readback_v1.rs"]
mod ack8_readback_v1;
pub use ack8_readback_v1::{
    NativeCutoverAck8LineageV1, NativeCutoverAck8ReadbackErrorV1, NativeCutoverAck8ReadbackScopeV1,
    NativeCutoverAck8ReadbackTargetV1, NativeCutoverAck8ReadbackV1, NativeCutoverOriginalAck8FileV1,
    NativeCutoverOriginalAck8V1, NativeCutoverOriginalAck8WireV1,
    decode_native_cutover_original_ack8_v1,
};

/// Identity of the exact published writer row. The original writer attempt
/// is distinct from both Semantica's Source CAS attempt and Q's claim fence.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeCutoverWriterAttemptV8 {
    pub publish_generation: u64,
    pub state_revision: u64,
    pub closeout_id: String,
    pub attempt_id: String,
    pub ack_evidence_digest: NativeCutoverDigest64V1,
}
crate::native_serde_struct!(NativeCutoverWriterAttemptV8 {
    publish_generation: u64,
    state_revision: u64,
    closeout_id: String,
    attempt_id: String,
    ack_evidence_digest: NativeCutoverDigest64V1
});

impl NativeCutoverWriterAttemptV8 {
    fn matches_physical_writer(&self, writer: &NativeCutoverWriterAckV7) -> bool {
        self.publish_generation == writer.publish_generation
            && self.state_revision == writer.state_revision
            && self.closeout_id == writer.closeout_id
            && self.attempt_id == writer.attempt_id
            && self.ack_evidence_digest == writer.ack_evidence_digest
    }
}

/// Exact Semantica Source and Store addresses for protected initial FULL.
/// Initial FULL has no predecessor Current, edit set or changed-Source CAS.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeCutoverFullSourceIdentityV4 {
    pub repository_digest: Digest,
    pub store_manifest_digest: Digest,
    pub world_digest: Digest,
    pub content_root: Digest,
    pub membership_root: Digest,
    pub storage_root: Digest,
    pub source_manifest_digest: Digest,
    pub publication_intent_digest: Digest,
    pub completion_pointer_digest: Digest,
    pub target_snapshot_id: u64,
}
crate::native_serde_struct!(NativeCutoverFullSourceIdentityV4 {
    repository_digest: Digest,
    store_manifest_digest: Digest,
    world_digest: Digest,
    content_root: Digest,
    membership_root: Digest,
    storage_root: Digest,
    source_manifest_digest: Digest,
    publication_intent_digest: Digest,
    completion_pointer_digest: Digest,
    target_snapshot_id: u64
});

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeCutoverFullAckSourceBindingV8 {
    pub operation: OperationKey,
    pub request_ref: ObjectRef,
    pub source: NativeCutoverFullSourceIdentityV4,
    pub q_source_storage_root_digest: Digest,
    pub q_source_transition_digest: Digest,
}
crate::native_serde_struct!(NativeCutoverFullAckSourceBindingV8 {
    operation: OperationKey,
    request_ref: ObjectRef,
    source: NativeCutoverFullSourceIdentityV4,
    q_source_storage_root_digest: Digest,
    q_source_transition_digest: Digest
});

/// The current Changed authority additionally addresses the predecessor
/// publication intent that belongs to its predecessor Current.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeCutoverChangedAckSourceBindingV8 {
    pub transition: NativeCutoverC1AckSourceBindingV8,
    pub predecessor_intent_digest: Digest,
}
crate::native_serde_struct!(NativeCutoverChangedAckSourceBindingV8 {
    transition: NativeCutoverC1AckSourceBindingV8,
    predecessor_intent_digest: Digest
});

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeCutoverWriterSourceBindingV8 {
    Changed(NativeCutoverChangedAckSourceBindingV8),
    Full(NativeCutoverFullAckSourceBindingV8),
}
crate::native_serde_enum!(NativeCutoverWriterSourceBindingV8 {
    units {}
    newtypes {
        Changed = 0 => NativeCutoverChangedAckSourceBindingV8,
        Full = 1 => NativeCutoverFullAckSourceBindingV8
    }
    records {}
});

struct AckPublicationIdentityV8 {
    operation: OperationKey,
    request_ref: ObjectRef,
    target_snapshot_id: u64,
    source_manifest_digest: Digest,
    completion_pointer_digest: Digest,
    q_source_storage_root_digest: Digest,
    q_source_transition_digest: Digest,
}

impl NativeCutoverWriterSourceBindingV8 {
    fn validate(self) -> Result<(), NativeCutoverC1AckSourceMismatchV8> {
        match self {
            Self::Changed(binding) => {
                binding.transition.validate_v8()?;
                if binding.predecessor_intent_digest == Digest([0; 32]) {
                    return Err(NativeCutoverC1AckSourceMismatchV8::MissingIdentity);
                }
                Ok(())
            }
            Self::Full(binding) => {
                let source = binding.source;
                if binding.operation.sequence == 0
                    || source.target_snapshot_id == 0
                    || [
                        binding.request_ref.0,
                        source.repository_digest,
                        source.store_manifest_digest,
                        source.world_digest,
                        source.content_root,
                        source.membership_root,
                        source.storage_root,
                        source.source_manifest_digest,
                        source.publication_intent_digest,
                        source.completion_pointer_digest,
                        binding.q_source_storage_root_digest,
                        binding.q_source_transition_digest,
                    ]
                    .contains(&Digest([0; 32]))
                {
                    return Err(NativeCutoverC1AckSourceMismatchV8::MissingIdentity);
                }
                Ok(())
            }
        }
    }

    fn publication(self) -> AckPublicationIdentityV8 {
        match self {
            Self::Changed(binding) => {
                let b = binding.transition;
                AckPublicationIdentityV8 {
                    operation: b.operation,
                    request_ref: b.request_ref,
                    target_snapshot_id: b.source.target_snapshot_id,
                    source_manifest_digest: b.source.source_manifest_digest,
                    completion_pointer_digest: b.source.completion_pointer_digest,
                    q_source_storage_root_digest: b.q_source_storage_root_digest,
                    q_source_transition_digest: b.q_source_transition_digest,
                }
            }
            Self::Full(b) => AckPublicationIdentityV8 {
                operation: b.operation,
                request_ref: b.request_ref,
                target_snapshot_id: b.source.target_snapshot_id,
                source_manifest_digest: b.source.source_manifest_digest,
                completion_pointer_digest: b.source.completion_pointer_digest,
                q_source_storage_root_digest: b.q_source_storage_root_digest,
                q_source_transition_digest: b.q_source_transition_digest,
            },
        }
    }

    fn require_matches(self, expected: Self) -> Result<(), NativeCutoverC1AckSourceMismatchV8> {
        use NativeCutoverC1AckSourceMismatchV8::{Operation, QPhysicalSource, Source};
        self.validate()?;
        expected.validate()?;
        match (self, expected) {
            (Self::Changed(actual), Self::Changed(expected)) => {
                actual.transition.require_matches_v8(&expected.transition)?;
                if actual.predecessor_intent_digest != expected.predecessor_intent_digest {
                    return Err(Source);
                }
                Ok(())
            }
            (Self::Full(actual), Self::Full(wanted)) => {
                if actual.operation != wanted.operation || actual.request_ref != wanted.request_ref
                {
                    return Err(Operation);
                }
                if actual.source != wanted.source {
                    return Err(Source);
                }
                if actual.q_source_storage_root_digest != wanted.q_source_storage_root_digest
                    || actual.q_source_transition_digest != wanted.q_source_transition_digest
                {
                    return Err(QPhysicalSource);
                }
                Ok(())
            }
            _ => Err(Source),
        }
    }
}

/// The C1 part of a versioned writer ACK. The matching physical publication
/// provides its original artifact, handoff, issued marker and QMP receipt.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeCutoverWriterAckV8 {
    pub writer: NativeCutoverWriterAttemptV8,
    pub binding: NativeCutoverWriterSourceBindingV8,
}
crate::native_serde_struct!(NativeCutoverWriterAckV8 {
    writer: NativeCutoverWriterAttemptV8,
    binding: NativeCutoverWriterSourceBindingV8
});

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeCutoverWriterAckMismatchV8 {
    WriterAttempt,
    Binding(NativeCutoverC1AckSourceMismatchV8),
}

impl NativeCutoverWriterAckV8 {
    /// The receiver must derive these expected values from authenticated
    /// durable Source and writer records and the independently held Q Catalog.
    /// References from the decoded envelope cannot establish this check.
    pub fn require_authenticated_v8(
        &self,
        expected_writer: &NativeCutoverWriterAttemptV8,
        expected_binding: &NativeCutoverWriterSourceBindingV8,
    ) -> Result<(), NativeCutoverWriterAckMismatchV8> {
        if &self.writer != expected_writer {
            return Err(NativeCutoverWriterAckMismatchV8::WriterAttempt);
        }
        self.binding
            .require_matches(*expected_binding)
            .map_err(NativeCutoverWriterAckMismatchV8::Binding)
    }

    fn validate_physical_publication(
        &self,
        publication: &NativeCutoverSourceOnlyPublicationV7,
        initial: bool,
    ) -> Result<(), SyntaxError> {
        self.binding
            .validate()
            .map_err(|_| SyntaxError::NonCanonical)?;
        let binding = self.binding.publication();
        let source = &publication.source;
        let writer = &publication.writer_ack;
        let source_binding_matches_role = matches!(
            (self.binding, initial),
            (NativeCutoverWriterSourceBindingV8::Full(_), true)
                | (NativeCutoverWriterSourceBindingV8::Changed(_), false)
        );
        if !source_binding_matches_role
            || !self.writer.matches_physical_writer(writer)
            || binding.operation != publication.target.operation
            || binding.request_ref != publication.request_ref
            || binding.target_snapshot_id != source.target_snapshot_id
            || !matches_hex(binding.source_manifest_digest, source.transition_digest)
            || !matches_hex(
                binding.completion_pointer_digest,
                source.completion_pointer_digest,
            )
            || !matches_hex(
                binding.q_source_storage_root_digest,
                writer.q_source_storage_root_digest,
            )
            || !matches_hex(
                binding.q_source_transition_digest,
                writer.q_source_transition_digest,
            )
        {
            return Err(SyntaxError::NonCanonical);
        }
        Ok(())
    }
}

pub(crate) fn matches_hex(digest: Digest, hex: NativeCutoverDigest64V1) -> bool {
    blake3::Hash::from_bytes(digest.0).to_hex().as_bytes() == hex.0.as_slice()
}

/// The complete format-7 evidence. The physical component retains the exact
/// syntax and digest domains of format 6, including its legacy FULL prefix.
/// The C1 entries cover a continuous suffix; the verifier independently checks
/// the first protected publication in each retained lineage.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeCutoverSourceOnlyEvidenceV7 {
    pub format_version: u32,
    pub physical: NativeCutoverSourceOnlyEvidenceV6,
    pub current_writer_acks: Vec<NativeCutoverWriterAckV8>,
    pub previous_writer_acks: Vec<NativeCutoverWriterAckV8>,
}
crate::native_serde_struct!(NativeCutoverSourceOnlyEvidenceV7 {
    format_version: u32,
    physical: NativeCutoverSourceOnlyEvidenceV6,
    current_writer_acks: Vec<NativeCutoverWriterAckV8>,
    previous_writer_acks: Vec<NativeCutoverWriterAckV8>
});

impl NativeCutoverSourceOnlyEvidenceV7 {
    pub const FORMAT_VERSION: u32 = 7;

    pub fn validate_structure_v7(&self) -> Result<(), SyntaxError> {
        if self.format_version != Self::FORMAT_VERSION {
            return Err(SyntaxError::Unsupported);
        }
        self.physical.validate_structure_v6()?;
        if self.current_writer_acks.is_empty() {
            return Err(SyntaxError::NonCanonical);
        }
        validate_suffix(
            &self.current_writer_acks,
            &self.physical.initial_full,
            &self.physical.successors,
        )?;
        match self
            .physical
            .previous_native
            .as_ref()
            .map(|previous| &previous.publication)
        {
            Some(NativeCutoverPreviousPublicationV6::SourceOnlyV7(previous)) => validate_suffix(
                &self.previous_writer_acks,
                &previous.initial_full,
                &previous.successors,
            ),
            _ if self.previous_writer_acks.is_empty() => Ok(()),
            _ => Err(SyntaxError::NonCanonical),
        }
    }
}

fn validate_suffix(
    acks: &[NativeCutoverWriterAckV8],
    initial: &NativeCutoverSourceOnlyPublicationV7,
    successors: &[NativeCutoverSourceOnlyPublicationV7],
) -> Result<(), SyntaxError> {
    for (ack, (index, publication)) in
        acks.iter()
            .zip(suffix_publications(initial, successors, acks.len())?)
    {
        ack.validate_physical_publication(publication, index == 0)?;
    }
    Ok(())
}

fn suffix_publications<'a>(
    initial: &'a NativeCutoverSourceOnlyPublicationV7,
    successors: &'a [NativeCutoverSourceOnlyPublicationV7],
    protected_len: usize,
) -> Result<impl Iterator<Item = (usize, &'a NativeCutoverSourceOnlyPublicationV7)>, SyntaxError> {
    let prefix = (successors.len() + 1)
        .checked_sub(protected_len)
        .ok_or(SyntaxError::NonCanonical)?;
    Ok(std::iter::once(initial)
        .chain(successors)
        .enumerate()
        .skip(prefix))
}

/// Separate closed tag so format-6 readers reject the newer bytes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeCutoverSourceOnlyWireV7 {
    pub source_only_v8: NativeCutoverSourceOnlyEvidenceV7,
}
crate::native_serde_struct!(NativeCutoverSourceOnlyWireV7 {
    source_only_v8: NativeCutoverSourceOnlyEvidenceV7
});
