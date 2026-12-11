//! Comparison boundary for independently authenticated installed ACK8 readback.

use crate::index::{AttemptRef, Digest, ObjectRef};

use super::super::{
    MAX_NATIVE_CUTOVER_EVIDENCE_SEQUENCE_ITEMS_V1, NativeCutoverControlBeginV1,
    NativeCutoverEvidenceDecodeErrorV1, NativeCutoverEvidenceFileIdentityV1,
    NativeCutoverEvidenceSyntaxErrorV1, NativeCutoverRecoveryModeV1,
    validate_native_cutover_evidence_cbor_v1,
};
use super::{
    NativeCutoverPreviousPublicationV6, NativeCutoverSourceOnlyEvidenceV7,
    NativeCutoverSourceOnlyPublicationV7, NativeCutoverWriterAckMismatchV8,
    NativeCutoverWriterAckV8, suffix_publications,
};

/// The selected recovery target before a Control Begin exists. This value
/// carries binding fields only. Installed receiver admission and image custody
/// must be established independently before starting Host handoff.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeCutoverAck8ReadbackTargetV1 {
    config_sha256: Digest,
    before_selection_sha256: Digest,
    candidate_selection_sha256: Digest,
    installed_generation: u64,
    installed_server_sha256: Digest,
}
crate::native_serde_struct!(NativeCutoverAck8ReadbackTargetV1 {
    config_sha256: Digest,
    before_selection_sha256: Digest,
    candidate_selection_sha256: Digest,
    installed_generation: u64,
    installed_server_sha256: Digest
});

impl NativeCutoverAck8ReadbackTargetV1 {
    pub fn try_new_v1(
        config_sha256: Digest,
        before_selection_sha256: Digest,
        candidate_selection_sha256: Digest,
        installed_generation: u64,
        installed_server_sha256: Digest,
    ) -> Result<Self, NativeCutoverEvidenceSyntaxErrorV1> {
        let target = Self {
            config_sha256,
            before_selection_sha256,
            candidate_selection_sha256,
            installed_generation,
            installed_server_sha256,
        };
        target.require_valid_v1()?;
        Ok(target)
    }

    fn require_valid_v1(self) -> Result<(), NativeCutoverEvidenceSyntaxErrorV1> {
        if self.installed_generation == 0
            || [
                self.config_sha256,
                self.before_selection_sha256,
                self.candidate_selection_sha256,
                self.installed_server_sha256,
            ]
            .contains(&Digest([0; 32]))
        {
            return Err(NativeCutoverEvidenceSyntaxErrorV1::NonCanonical);
        }
        Ok(())
    }

    /// Bind the later request to the selections retained before handoff.
    /// The config comes from the installed recovery context and is checked
    /// against FD6 before the original rows reach the Catalog verifier.
    pub fn bind_begin_v1<'a>(
        self,
        begin: &'a NativeCutoverControlBeginV1,
    ) -> Result<NativeCutoverAck8ReadbackScopeV1<'a>, NativeCutoverEvidenceSyntaxErrorV1> {
        self.require_valid_v1()?;
        begin.validate_v1()?;
        if begin.mode != NativeCutoverRecoveryModeV1::RestoreForward
            || begin.nonce == Digest([0; 32])
            || begin.current_selection_sha256 != self.before_selection_sha256
            || begin.candidate_selection_sha256 != self.candidate_selection_sha256
        {
            return Err(NativeCutoverEvidenceSyntaxErrorV1::NonCanonical);
        }
        Ok(NativeCutoverAck8ReadbackScopeV1 {
            begin,
            target: self,
        })
    }
}

/// The exact Control Begin and its installed parent. The Begin binds the
/// evidence length and digest as well as the invocation and its deadline.
/// The recovery nonce and the original publication's writer attempt are separate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeCutoverAck8ReadbackScopeV1<'a> {
    begin: &'a NativeCutoverControlBeginV1,
    target: NativeCutoverAck8ReadbackTargetV1,
}

impl<'a> NativeCutoverAck8ReadbackScopeV1<'a> {
    /// Project identity from an already authenticated recovery invocation.
    /// Callers retaining a target before handoff bind that target directly.
    pub fn try_from_begin_v1(
        begin: &'a NativeCutoverControlBeginV1,
        config_sha256: Digest,
        installed_generation: u64,
        installed_server_sha256: Digest,
    ) -> Result<Self, NativeCutoverEvidenceSyntaxErrorV1> {
        NativeCutoverAck8ReadbackTargetV1::try_new_v1(
            config_sha256,
            begin.current_selection_sha256,
            begin.candidate_selection_sha256,
            installed_generation,
            installed_server_sha256,
        )?
        .bind_begin_v1(begin)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeCutoverAck8LineageV1 {
    Candidate,
    Previous,
}

/// An Original ACK and the exact Q reservation from the authenticated
/// Prepared approval for that ACK. FD6 supplies none of these expected values.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeCutoverOriginalAck8V1 {
    pub ack: NativeCutoverWriterAckV8,
    pub q_attempt: AttemptRef,
    pub q_request: ObjectRef,
    pub q_prepared_claim: Digest,
}
crate::native_serde_struct!(NativeCutoverOriginalAck8V1 {
    ack: NativeCutoverWriterAckV8,
    q_attempt: AttemptRef,
    q_request: ObjectRef,
    q_prepared_claim: Digest
});

/// The installed resident's independently reopened Original ACK8 and Prepared
/// reservations. The helper accepts this file only as a sealed descriptor
/// from the authenticated resident, with the corresponding Original FD7.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeCutoverOriginalAck8WireV1 {
    pub original_ack8_v1: NativeCutoverOriginalAck8FileV1,
}
crate::native_serde_struct!(NativeCutoverOriginalAck8WireV1 {
    original_ack8_v1: NativeCutoverOriginalAck8FileV1
});

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeCutoverOriginalAck8FileV1 {
    pub begin: NativeCutoverControlBeginV1,
    pub target: NativeCutoverAck8ReadbackTargetV1,
    pub writer_root: NativeCutoverEvidenceFileIdentityV1,
    pub writer_fence: NativeCutoverEvidenceFileIdentityV1,
    pub current: Vec<NativeCutoverOriginalAck8V1>,
    pub previous: Vec<NativeCutoverOriginalAck8V1>,
}
crate::native_serde_struct!(NativeCutoverOriginalAck8FileV1 {
    begin: NativeCutoverControlBeginV1,
    target: NativeCutoverAck8ReadbackTargetV1,
    writer_root: NativeCutoverEvidenceFileIdentityV1,
    writer_fence: NativeCutoverEvidenceFileIdentityV1,
    current: Vec<NativeCutoverOriginalAck8V1>,
    previous: Vec<NativeCutoverOriginalAck8V1>
});

/// FD8 uses the same bounded canonical CBOR syntax as FD6 and a distinct tag.
pub fn decode_native_cutover_original_ack8_v1(
    bytes: &[u8],
) -> Result<NativeCutoverOriginalAck8FileV1, NativeCutoverEvidenceDecodeErrorV1> {
    use NativeCutoverEvidenceDecodeErrorV1::{Cbor, Structure, Syntax};

    validate_native_cutover_evidence_cbor_v1(bytes).map_err(Syntax)?;
    let wire: NativeCutoverOriginalAck8WireV1 = ciborium::de::from_reader(bytes).map_err(Cbor)?;
    let original = wire.original_ack8_v1;
    let _validated_scope = original.target.bind_begin_v1(&original.begin).map_err(Structure)?;
    if original.current.is_empty() {
        return Err(Structure(NativeCutoverEvidenceSyntaxErrorV1::NonCanonical));
    }
    if original.current.len() > MAX_NATIVE_CUTOVER_EVIDENCE_SEQUENCE_ITEMS_V1
        || original.previous.len() > MAX_NATIVE_CUTOVER_EVIDENCE_SEQUENCE_ITEMS_V1
    {
        return Err(Structure(NativeCutoverEvidenceSyntaxErrorV1::SequenceTooLarge));
    }
    Ok(original)
}

/// Borrow the original signed ACK rows in publication order. The verifier
/// must supply rows from the separately authenticated Original producer, which
/// determines both protected suffixes from the held Source lineage.
#[derive(Clone, Copy)]
pub struct NativeCutoverAck8ReadbackV1<'a> {
    pub scope: NativeCutoverAck8ReadbackScopeV1<'a>,
    pub current: &'a [NativeCutoverOriginalAck8V1],
    pub previous: &'a [NativeCutoverOriginalAck8V1],
}

#[derive(Debug, Eq, PartialEq)]
pub enum NativeCutoverAck8ReadbackErrorV1<E> {
    Scope,
    Structure(NativeCutoverEvidenceSyntaxErrorV1),
    Coverage(NativeCutoverAck8LineageV1),
    Ack(NativeCutoverAck8LineageV1, NativeCutoverWriterAckMismatchV8),
    Reservation(NativeCutoverAck8LineageV1),
    Catalog(NativeCutoverAck8LineageV1, E),
}

impl NativeCutoverSourceOnlyEvidenceV7 {
    /// Check FD6 against an independently authenticated Original readback.
    /// Supply the exact scope from the held recovery invocation. For each
    /// matched Original row the callback receives its FD6 publication and its
    /// zero-based lineage position, including the legacy prefix. Reopen its
    /// full Q attempt and claim, request, view, SourceCut and two physical
    /// digest axes under the corresponding locked Catalog root. Reserve the
    /// recovery budget before invoking the check and keep both roots and the
    /// installed peer authority held through publication.
    pub fn require_independent_ack8_v1<E>(
        &self,
        held_scope: &NativeCutoverAck8ReadbackScopeV1<'_>,
        readback: &NativeCutoverAck8ReadbackV1<'_>,
        mut require_catalog: impl FnMut(
            NativeCutoverAck8LineageV1,
            usize,
            &NativeCutoverSourceOnlyPublicationV7,
            &NativeCutoverOriginalAck8V1,
        ) -> Result<(), E>,
    ) -> Result<(), NativeCutoverAck8ReadbackErrorV1<E>> {
        use NativeCutoverAck8LineageV1::{Candidate, Previous};
        use NativeCutoverAck8ReadbackErrorV1::{
            Ack, Catalog, Coverage, Reservation, Scope, Structure,
        };

        let physical = &self.physical;
        let header = &physical.header;
        if &readback.scope != held_scope
            || header.config_sha256 != held_scope.target.config_sha256
            || header.current_selection_sha256 != held_scope.target.before_selection_sha256
            || header.candidate_selection_sha256 != held_scope.target.candidate_selection_sha256
        {
            return Err(Scope);
        }
        self.validate_structure_v7().map_err(Structure)?;
        for (role, submitted, original) in [
            (
                Candidate,
                self.current_writer_acks.as_slice(),
                readback.current,
            ),
            (
                Previous,
                self.previous_writer_acks.as_slice(),
                readback.previous,
            ),
        ] {
            if submitted.len() != original.len()
                || original.len() > MAX_NATIVE_CUTOVER_EVIDENCE_SEQUENCE_ITEMS_V1
            {
                return Err(Coverage(role));
            }
        }

        let mut compare =
            |role,
             submitted: &[NativeCutoverWriterAckV8],
             original: &[NativeCutoverOriginalAck8V1],
             initial: &NativeCutoverSourceOnlyPublicationV7,
             successors: &[NativeCutoverSourceOnlyPublicationV7]| {
                let publications =
                    suffix_publications(initial, successors, original.len()).map_err(Structure)?;
                for ((actual, expected), (position, publication)) in
                    submitted.iter().zip(original).zip(publications)
                {
                    actual
                        .require_authenticated_v8(&expected.ack.writer, &expected.ack.binding)
                        .map_err(|error| Ack(role, error))?;
                    if expected.q_attempt.operation != publication.target.operation
                        || expected.q_request != publication.request_ref
                        || expected.q_attempt.fence == 0
                        || expected.q_prepared_claim == Digest([0; 32])
                    {
                        return Err(Reservation(role));
                    }
                    require_catalog(role, position, publication, expected)
                        .map_err(|error| Catalog(role, error))?;
                }
                Ok(())
            };
        compare(
            Candidate,
            &self.current_writer_acks,
            readback.current,
            &physical.initial_full,
            physical.successors.as_slice(),
        )?;
        if let Some(NativeCutoverPreviousPublicationV6::SourceOnlyV7(previous)) = physical
            .previous_native
            .as_ref()
            .map(|entry| &entry.publication)
        {
            compare(
                Previous,
                &self.previous_writer_acks,
                readback.previous,
                &previous.initial_full,
                previous.successors.as_slice(),
            )?;
        }
        Ok(())
    }
}
