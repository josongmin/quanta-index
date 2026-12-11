//! Semantic binding for one independently rebuilt Native Source body.
//!
//! Producer custody must authenticate the expected binding. This type joins
//! that evidence to physical observations and does not decode an FD6 envelope.

use crate::{
    RepoId, RevisionId,
    index::{AttemptRef, Digest, ImmutableOperation, SourceOperationMode, ViewRef},
    native_cutover_evidence_v1::{
        NativeCutoverEvidenceSourceFactV1, NativeCutoverEvidenceSyntaxErrorV1,
        NativeCutoverSourceOnlyEvidenceV6,
    },
    native_protocol::NativePendingSourceCutV1,
    query::ExactRepoRelativePathV1,
    source_observation_manifest_v1::{
        MAX_WIRE_BYTES_V1, SourceObservationExpectedV1, SourceObservationIncludedV1,
        SourceObservationManifestV1, VerifiedSourceObservationManifestV1,
    },
};

/// Publication and selection identities measured while retaining the root.
/// `source_cut` is the published Source input-context digest.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IndependentRecoveryPublicationV1 {
    pub selection_sha256: Digest,
    pub root_nonce: Digest,
    pub operation: ImmutableOperation,
    pub view: ViewRef,
    pub source_cut: Digest,
}
crate::native_serde_struct!(IndependentRecoveryPublicationV1 {
    selection_sha256: Digest,
    root_nonce: Digest,
    operation: ImmutableOperation,
    view: ViewRef,
    source_cut: Digest
});

/// Identity from the separately authenticated producer reservation and the
/// matching private Q Source readback before Catalog publication.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IndependentRecoverySourceCustodyV1 {
    pub operation: ImmutableOperation,
    pub attempt: AttemptRef,
    pub prior_view: ViewRef,
    pub target_view: ViewRef,
    pub staged_source_sha256: Digest,
    pub target_source_cut: Digest,
}
crate::native_serde_struct!(IndependentRecoverySourceCustodyV1 {
    operation: ImmutableOperation,
    attempt: AttemptRef,
    prior_view: ViewRef,
    target_view: ViewRef,
    staged_source_sha256: Digest,
    target_source_cut: Digest
});

/// Expected old and new publications plus the independently issued roster.
/// The manifest cut is the candidate publication's cut. The older cut remains
/// separately bound to its original selection.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IndependentNativeFullBindingV1 {
    pub previous: IndependentRecoveryPublicationV1,
    pub candidate: IndependentRecoveryPublicationV1,
    pub private_source_custody: IndependentRecoverySourceCustodyV1,
    pub manifest_sha256: Digest,
    pub manifest_policy: Digest,
    pub repo_id: RepoId,
    pub revision_id: RevisionId,
    pub target_path: ExactRepoRelativePathV1,
}
crate::native_serde_struct!(IndependentNativeFullBindingV1 {
    previous: IndependentRecoveryPublicationV1,
    candidate: IndependentRecoveryPublicationV1,
    private_source_custody: IndependentRecoverySourceCustodyV1,
    manifest_sha256: Digest,
    manifest_policy: Digest,
    repo_id: RepoId,
    revision_id: RevisionId,
    target_path: ExactRepoRelativePathV1
});

/// The installation Original receipt body before adding its deployment signature.
pub const MAX_INDEPENDENT_FULL_ORIGINAL_BODY_BYTES_V1: usize = 16 * 1024 - 64;

pub struct IndependentFullOriginalReceiptV1 {
    pub format_version: u32,
    pub before_file_version: Digest,
    pub binding: IndependentNativeFullBindingV1,
    pub pending: NativePendingSourceCutV1,
    pub prepared_claim: Digest,
    pub btrfs_snapshot: IndependentFullOriginalSnapshotV1,
}
crate::native_serde_struct!(IndependentFullOriginalReceiptV1 {
    format_version: u32,
    before_file_version: Digest,
    binding: IndependentNativeFullBindingV1,
    pending: NativePendingSourceCutV1,
    prepared_claim: Digest,
    btrfs_snapshot: IndependentFullOriginalSnapshotV1
});

pub struct IndependentFullOriginalSnapshotV1 {
    pub tree_id: u64,
    pub uuid: [u8; 16],
    pub parent_uuid: [u8; 16],
    pub generation: u64,
}
crate::native_serde_struct!(IndependentFullOriginalSnapshotV1 {
    tree_id: u64,
    uuid: [u8; 16],
    parent_uuid: [u8; 16],
    generation: u64
});

impl IndependentFullOriginalReceiptV1 {
    /// Check the retained input pair before signing or joining live custody.
    pub fn reopen_roster_v1(
        &self,
        bytes: &[u8],
    ) -> Result<VerifiedSourceObservationManifestV1, IndependentNativeFullMismatchV1> {
        use IndependentNativeFullMismatchV1 as Error;
        let snapshot = &self.btrfs_snapshot;
        let binding = &self.binding;
        if self.format_version != 1
            || self.before_file_version == Digest([0; 32])
            || self.prepared_claim == Digest([0; 32])
            || snapshot.tree_id == 0
            || snapshot.generation == 0
            || snapshot.uuid == [0; 16]
            || snapshot.parent_uuid == [0; 16]
            || snapshot.uuid == snapshot.parent_uuid
        {
            return Err(Error::Authority);
        }
        if self.pending.attempt != binding.private_source_custody.attempt
            || self.pending.immutable_request != binding.candidate.operation.request
            || self.pending.expected_view != binding.private_source_custody.prior_view
            || self
                .pending
                .next_source
                .input_context_digest()
                .map_err(|_| Error::SourceCustody)?
                != binding.candidate.source_cut
        {
            return Err(Error::SourceCustody);
        }
        let roster =
            SourceObservationManifestV1::reopen_v1(bytes, binding.manifest_expectation_v1()?)
                .map_err(|_| Error::Manifest)?;
        let _target = binding.target_row_v1(&roster)?;
        Ok(roster)
    }
}

/// FD6 identifies an installed D02 transaction and authenticates the length
/// and manifest digest of the separately sealed roster on FD8. The roster
/// keeps its own physical bound while FD6 retains the common cutover bound.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeCutoverIndependentFullEvidenceV1 {
    pub physical: NativeCutoverSourceOnlyEvidenceV6,
    pub binding: IndependentNativeFullBindingV1,
    pub prepared_claim: Digest,
    pub manifest_length: u64,
}
crate::native_serde_struct!(NativeCutoverIndependentFullEvidenceV1 {
    physical: NativeCutoverSourceOnlyEvidenceV6,
    binding: IndependentNativeFullBindingV1,
    prepared_claim: Digest,
    manifest_length: u64
});

impl NativeCutoverIndependentFullEvidenceV1 {
    pub fn matches_candidate_source_seal_v1(
        &self,
        snapshot: u64,
        storage_root: Digest,
        transition: Digest,
    ) -> bool {
        self.physical.initial_full.matches_catalog_source_seal_v1(
            snapshot,
            storage_root,
            transition,
        )
    }

    pub fn validate_structure_v1(&self) -> Result<(), NativeCutoverEvidenceSyntaxErrorV1> {
        use NativeCutoverEvidenceSyntaxErrorV1 as Error;
        self.physical.validate_structure_v6()?;
        self.binding
            .validate_v1()
            .map_err(|_| Error::NonCanonical)?;
        let header = &self.physical.header;
        let publication = &self.physical.initial_full;
        let candidate = self.binding.candidate;
        let Some(previous) = &self.physical.previous_native else {
            return Err(Error::NonCanonical);
        };
        if self.prepared_claim == Digest([0; 32])
            || self.manifest_length == 0
            || self.manifest_length > MAX_WIRE_BYTES_V1 as u64
            || self.physical.before_selection.file_version.is_none()
            || !self.physical.successors.is_empty()
            || self.physical.source_facts.iter().any(|fact| {
                matches!(
                    fact,
                    NativeCutoverEvidenceSourceFactV1::ImportedLegacySource { .. }
                        | NativeCutoverEvidenceSourceFactV1::ImportedNativeSource { .. }
                )
            })
            || header.repo_id != self.binding.repo_id.as_str()
            || header.current_selection_sha256 != self.binding.previous.selection_sha256
            || header.candidate_selection_sha256 != candidate.selection_sha256
            || previous.coverage.previous_root_nonce != self.binding.previous.root_nonce
            || publication.target.operation != candidate.operation.key
            || publication.target.source_mode != candidate.operation.source_mode
            || publication.target.expected_view != self.binding.private_source_custody.prior_view
            || publication.request_ref != candidate.operation.request
        {
            return Err(Error::NonCanonical);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeCutoverIndependentFullWireV1 {
    pub independent_full_v1: NativeCutoverIndependentFullEvidenceV1,
}
crate::native_serde_struct!(NativeCutoverIndependentFullWireV1 {
    independent_full_v1: NativeCutoverIndependentFullEvidenceV1
});

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IndependentNativeFullMismatchV1 {
    Authority,
    Candidate,
    SourceCustody,
    Manifest,
    MissingBody,
}

impl std::fmt::Display for IndependentNativeFullMismatchV1 {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Authority => {
                "independent FULL authority is incomplete or aliases the previous selection"
            }
            Self::Candidate => "independent FULL does not match the held candidate publication",
            Self::SourceCustody => {
                "independent FULL attempt or staged Source does not match producer custody"
            }
            Self::Manifest => "independent FULL manifest digest, scope, cut or policy differs",
            Self::MissingBody => {
                "the reconstructed path is absent from the independent FULL manifest"
            }
        })
    }
}

impl std::error::Error for IndependentNativeFullMismatchV1 {}

/// Identity checks have passed. The caller must still verify the actual FULL
/// census and its body under the same candidate hold.
pub struct MatchedIndependentNativeFullV1<'a> {
    binding: &'a IndependentNativeFullBindingV1,
    manifest: &'a VerifiedSourceObservationManifestV1,
    target: &'a SourceObservationIncludedV1,
}

impl<'a> MatchedIndependentNativeFullV1<'a> {
    #[must_use]
    pub fn binding_v1(&self) -> &'a IndependentNativeFullBindingV1 {
        self.binding
    }

    #[must_use]
    pub fn manifest_v1(&self) -> &'a VerifiedSourceObservationManifestV1 {
        self.manifest
    }

    #[must_use]
    pub fn target_v1(&self) -> &'a SourceObservationIncludedV1 {
        self.target
    }
}

impl IndependentNativeFullBindingV1 {
    pub fn validate_v1(&self) -> Result<(), IndependentNativeFullMismatchV1> {
        let old = self.previous;
        let new = self.candidate;
        if old.selection_sha256 == new.selection_sha256
            || old.root_nonce == new.root_nonce
            || old.operation.key == new.operation.key
            || new.operation.source_mode == SourceOperationMode::Unchanged
            || self.private_source_custody.operation != new.operation
            || self.private_source_custody.target_view != new.view
            || self.private_source_custody.target_source_cut != new.source_cut
            || self.private_source_custody.attempt.operation != new.operation.key
            || self.private_source_custody.attempt.fence == 0
            || self.private_source_custody.attempt.attempt.0 == [0; 16]
            || self.private_source_custody.prior_view.workspace != new.operation.key.workspace
            || self.private_source_custody.prior_view.epoch != new.operation.key.epoch
            || self.private_source_custody.prior_view.sequence >= new.view.sequence
            || [
                self.private_source_custody.staged_source_sha256,
                self.private_source_custody.prior_view.digest,
                self.manifest_sha256,
                self.manifest_policy,
            ]
            .contains(&Digest([0; 32]))
            || [old, new].iter().any(|publication| {
                [
                    publication.selection_sha256,
                    publication.root_nonce,
                    publication.operation.request.0,
                    publication.view.digest,
                    publication.source_cut,
                ]
                .contains(&Digest([0; 32]))
                    || publication.view.workspace != publication.operation.key.workspace
                    || publication.view.epoch != publication.operation.key.epoch
            })
        {
            return Err(IndependentNativeFullMismatchV1::Authority);
        }
        Ok(())
    }

    pub fn manifest_expectation_v1(
        &self,
    ) -> Result<SourceObservationExpectedV1<'_>, IndependentNativeFullMismatchV1> {
        self.validate_v1()?;
        Ok(SourceObservationExpectedV1 {
            digest: self.manifest_sha256.0,
            repository: self.repo_id.as_str(),
            revision: self.revision_id.as_str(),
            source_cut: self.candidate.source_cut.0,
            policy: self.manifest_policy.0,
        })
    }

    /// Join the held candidate and find the independent roster row. Verify
    /// the whole candidate before opening and authenticating the previous root.
    pub fn require_candidate_v1<'a>(
        &'a self,
        candidate: IndependentRecoveryPublicationV1,
        private_source_custody: IndependentRecoverySourceCustodyV1,
        manifest: &'a VerifiedSourceObservationManifestV1,
    ) -> Result<MatchedIndependentNativeFullV1<'a>, IndependentNativeFullMismatchV1> {
        let expected = self.manifest_expectation_v1()?;
        if candidate != self.candidate {
            return Err(IndependentNativeFullMismatchV1::Candidate);
        }
        if private_source_custody != self.private_source_custody {
            return Err(IndependentNativeFullMismatchV1::SourceCustody);
        }
        let actual = manifest.binding_v1();
        if manifest.digest_v1() != expected.digest
            || actual.repository != expected.repository
            || actual.revision != expected.revision
            || actual.source_cut != expected.source_cut
            || actual.policy != expected.policy
        {
            return Err(IndependentNativeFullMismatchV1::Manifest);
        }
        Ok(MatchedIndependentNativeFullV1 {
            binding: self,
            manifest,
            target: self.target_row_v1(manifest)?,
        })
    }

    fn target_row_v1<'a>(
        &self,
        manifest: &'a VerifiedSourceObservationManifestV1,
    ) -> Result<&'a SourceObservationIncludedV1, IndependentNativeFullMismatchV1> {
        let rows = manifest.included_v1();
        let index = rows
            .binary_search_by(|row| row.path.as_str().cmp(self.target_path.as_str()))
            .map_err(|_| IndependentNativeFullMismatchV1::MissingBody)?;
        rows.get(index)
            .ok_or(IndependentNativeFullMismatchV1::MissingBody)
    }
}
