//! Comparison boundary for independently authenticated installed ACK8 readback.

use crate::index::Digest;

use super::super::{
    MAX_NATIVE_CUTOVER_EVIDENCE_SEQUENCE_ITEMS_V1, NativeCutoverControlBeginV1,
    NativeCutoverEvidenceSyntaxErrorV1, NativeCutoverRecoveryModeV1,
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

impl NativeCutoverAck8ReadbackTargetV1 {
    pub fn try_new_v1(
        config_sha256: Digest,
        before_selection_sha256: Digest,
        candidate_selection_sha256: Digest,
        installed_generation: u64,
        installed_server_sha256: Digest,
    ) -> Result<Self, NativeCutoverEvidenceSyntaxErrorV1> {
        if installed_generation == 0
            || [
                config_sha256,
                before_selection_sha256,
                candidate_selection_sha256,
                installed_server_sha256,
            ]
            .contains(&Digest([0; 32]))
        {
            return Err(NativeCutoverEvidenceSyntaxErrorV1::NonCanonical);
        }
        Ok(Self {
            config_sha256,
            before_selection_sha256,
            candidate_selection_sha256,
            installed_generation,
            installed_server_sha256,
        })
    }

    /// Bind the later request to the selections retained before handoff.
    /// The config comes from the installed recovery context and is checked
    /// against FD6 before the original rows reach the Catalog verifier.
    pub fn bind_begin_v1<'a>(
        self,
        begin: &'a NativeCutoverControlBeginV1,
    ) -> Result<NativeCutoverAck8ReadbackScopeV1<'a>, NativeCutoverEvidenceSyntaxErrorV1> {
        begin.validate_v1()?;
        if begin.mode != NativeCutoverRecoveryModeV1::RestoreForward
            || begin.nonce == Digest([0; 32])
            || begin.current_selection_sha256 != self.before_selection_sha256
            || begin.candidate_selection_sha256 != self.candidate_selection_sha256
        {
            return Err(NativeCutoverEvidenceSyntaxErrorV1::NonCanonical);
        }
        Ok(NativeCutoverAck8ReadbackScopeV1 {
            operation_id: &begin.operation_id,
            recovery_nonce: begin.nonce,
            target: self,
        })
    }
}

/// The identity of the recovery invocation and its installed parent.
/// The recovery nonce and the original publication's writer attempt are separate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeCutoverAck8ReadbackScopeV1<'a> {
    operation_id: &'a str,
    recovery_nonce: Digest,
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

/// Borrow the original signed ACK rows in publication order. The verifier
/// must supply rows from the separately authenticated Original producer, which
/// determines both protected suffixes from the held Source lineage.
#[derive(Clone, Copy)]
pub struct NativeCutoverAck8ReadbackV1<'a> {
    pub scope: NativeCutoverAck8ReadbackScopeV1<'a>,
    pub current: &'a [NativeCutoverWriterAckV8],
    pub previous: &'a [NativeCutoverWriterAckV8],
}

#[derive(Debug, Eq, PartialEq)]
pub enum NativeCutoverAck8ReadbackErrorV1<E> {
    Scope,
    Structure(NativeCutoverEvidenceSyntaxErrorV1),
    Coverage(NativeCutoverAck8LineageV1),
    Ack(NativeCutoverAck8LineageV1, NativeCutoverWriterAckMismatchV8),
    Catalog(NativeCutoverAck8LineageV1, E),
}

impl NativeCutoverSourceOnlyEvidenceV7 {
    /// Check FD6 against an independently authenticated Original readback.
    /// Supply the exact scope from the held recovery invocation. For each
    /// matched Original row the callback receives its FD6 publication and its
    /// zero-based lineage position, including the legacy prefix. Reopen its
    /// operation, request, view and SourceCut and derive the two Q physical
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
            &NativeCutoverWriterAckV8,
        ) -> Result<(), E>,
    ) -> Result<(), NativeCutoverAck8ReadbackErrorV1<E>> {
        use NativeCutoverAck8LineageV1::{Candidate, Previous};
        use NativeCutoverAck8ReadbackErrorV1::{Ack, Catalog, Coverage, Scope, Structure};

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
             original: &[NativeCutoverWriterAckV8],
             initial: &NativeCutoverSourceOnlyPublicationV7,
             successors: &[NativeCutoverSourceOnlyPublicationV7]| {
                let publications =
                    suffix_publications(initial, successors, original.len()).map_err(Structure)?;
                for ((actual, expected), (position, publication)) in
                    submitted.iter().zip(original).zip(publications)
                {
                    actual
                        .require_authenticated_v8(&expected.writer, &expected.binding)
                        .map_err(|error| Ack(role, error))?;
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
