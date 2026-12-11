#![forbid(unsafe_code)]
#![deny(unused_must_use)]
#![deny(clippy::let_underscore_must_use)]
#![deny(clippy::map_err_ignore)]

//! DTO surface shared between producer (`semantica-codegraph-v2`) and search-plane.
//!
//! Two surfaces:
//!
//! * Query path (`query`, `results`, `ipc` envelopes/split) — UDS frame payloads sent by query clients.
//! * Channel path (`channel`) — legacy typed transport ops still consumed by
//!   `searchd` internals. New producer-facing publish authority lives under
//!   `ipc`.
//!
//! Core identifiers, generation pinning, and text-query syntax live in the
//! sibling `quanta-index-contract-base` crate. They are re-exported here so
//! existing imports keep working while downstream crates that only need the
//! core surface can migrate to depend on `quanta-index-contract-base` directly.

#[macro_use]
mod macros;
mod bounded_cluster_members;
pub mod canonical_order;
mod native_boot_source_cut_digest;
mod native_score;
mod semantic_kinds;
mod source_coverage;

pub use native_boot_source_cut_digest::{
    NativeBootSourceCutDigestErrorV1, native_boot_source_cut_digest_v1,
    native_boot_source_cut_digest_with_work_v1,
};
pub use native_score::{FiniteScore, FiniteScoreError};
pub use quanta_index_contract_base::{
    AdmittedBoxedTextSeedV1, AdmittedByteStringSeedV1, AdmittedOptionalSeedV1,
    AdmittedSequenceSeedV1, AdmittedTextSeedV1, DecodeAttemptStateV1, DecodeBackingAdmissionV1,
    DecodeBackingRefusalV1, DecodeFieldGuardV1, DecodeFieldKindV1, DecodeFieldTokenV1,
    ParserTextInputErrorV1, PreviewByteRange, PreviewKind, PreviewMetadata,
    PreviewUnavailableReason, SourceFileKey, SourceFileRevision, SourceIdentityDecodeAdmissionV1,
};
pub use source_coverage::{
    FileCoverageIter, FileCoverageSnapshot, SourceCoverageError, SourceCoverageProgressError,
    SourceFileCoverage, SourcePublicationEvent, SymbolCoverage, SymbolNameSourcePolicyV1,
    source_file_unit_set_sha256, source_file_unit_set_sha256_with_borrowed_scratch,
    source_file_unit_set_sha256_with_borrowed_scratch_and_sort_v3,
    source_file_unit_set_sha256_with_borrowed_scratch_sort_and_work_v3,
    source_file_unit_set_sha256_with_progress,
};

/// Internal legacy channel surface used by `searchd` composition-root,
/// replay, and restart recovery paths.
///
/// External producer/query callers should use typed DTOs under `ipc`, `query`,
/// `repomap`, and `results` instead of importing channel ops from this module.
pub mod channel;
pub mod index;
pub mod ipc;
pub mod native_cutover_evidence_v1;
mod native_cutover_source_binding;
pub use native_cutover_source_binding::{
    NativeCutoverC1AckSourceBindingV8, NativeCutoverC1AckSourceMismatchV8,
    NativeCutoverC1SourceIdentityV2,
};
pub mod native_cutover_source_join_v1;
pub mod native_independent_source_recovery_v1;
pub mod native_protocol;
pub mod product_root_locator_v2;
pub mod query;
pub mod repomap;
pub mod results;

pub use channel::{
    ChunkId, ChunkRecord, ChunkStructuralMetadata, ClearLexicalSurface, EmbeddingId,
    EmbeddingRecord, LexicalFullBundle, LexicalSeal, OwnerDocKind, ReplaceLexicalScope,
    ReplaceStructuralScope, SymbolId, TombstoneLexicalScope, UpsertChunk, UpsertCommit,
    UpsertParseTree, UpsertRef, UpsertSymbol,
};
pub use ipc::*;
pub use quanta_index_contract_base::source_observation_manifest_v1;
pub use quanta_index_contract_base::{
    ACTIVATION_ROOT_INCARNATION_BYTES_V1, ActivationTokenValidationErrorV1, ApproximateMethodV2,
    ApproximateQualityContractV2, CURSOR_ENVELOPE_V2_VERSION, CandidateCountV1,
    ContinuationTokenError, ContinuationTokenV2, CoverageV1, CursorAuxEpochKindV2,
    CursorAuxEpochV2, CursorBindingV2, CursorEnvelopeError, CursorEnvelopeV2, CursorKeyV2,
    CursorRouteV2, CursorTtlPolicyV2, EmptyProvenanceV2, ExaminedUniverseV1, ExecutionOutcomeV2,
    ExhaustionProofV1, FileId, GenerationId, GenerationPin, INTERNAL_FETCH_CEILING,
    INTERNAL_FETCH_OUT_OF_RANGE_CODE, IdentityValidationErrorV1, InternalFetchOutOfRangeV1,
    InterruptedReasonV2, LaneTraceV1, LogicalGenerationIdentityV1, ManifestDigest,
    ManifestGeneration, NativeIdentityCopyDataV1, NativeIdentityCopyErrorV1,
    NativeIdentityCopyRefusalV1, PUBLIC_TOP_K_MAX, PUBLIC_TOP_K_MIN, QueryResultWindowV1,
    QueryResultWindowV2, RepoId, RepoRelativePath, RepositoryRevisionIdentityV1, RevisionId,
    SearchCorpusActivationTokenV1, TOP_K_OUT_OF_RANGE_CODE, TopKOutOfRangeV1,
    continuation_fetch_size, try_copy_string_into_slots_with_native_birth_v1,
    try_copy_string_into_with_native_birth_v1, try_copy_string_with_native_birth_v1,
    validate_internal_fetch_size, validate_public_top_k,
};
pub use query::*;
pub use repomap::*;
pub use results::*;

// PRE-CONTRACT-EXT canonical LQ-family wire types. `lex::*` is a thin
// re-export facade over `results::explanation::*` for the ranker-explanation
// surface (`ExplanationRow`, `SearchExplanation`, ...) plus the LQ-family
// records that live only under `lex` (`CommitRecord`, `SymbolRecord`, ...).
pub mod lex;

#[cfg(feature = "quanta-native-identity-v1")]
pub use quanta_index_contract_base::{
    NativeIdentityConstructionErrorV1, NativeIdentityConstructionSlotsV1,
    NativeIdentityDecodeAdmissionV1, NativeIdentityDecodeDataRefusalV1, NativeIdentityDecodeDataV1,
    NativeIdentityDecodeLoanV1, NativeIdentityDecodeRunnerV1, NativeManifestGenerationDecodeDataV1,
    NativeRetainedScalarDecodeDataV1, NativeRetainedScalarLeafV1,
};

#[cfg(feature = "quanta-native-identity-v1")]
pub use quanta_index_contract_base::{
    NativeActivationTokenDataFailureV1, NativeActivationTokenDecodeAdmissionV1,
    NativeActivationTokenDecodeDataV1,
};

#[cfg(feature = "quanta-native-identity-v1")]
pub use quanta_index_contract_base::{
    NativeNormalizationAdmissionV1, NativeNormalizationDataRefusalV1, NativeNormalizationDataV1,
    NativeNormalizationErrorV1, NativeNormalizationOutcomeV1, NativeNormalizationScratchDemandV1,
    NativeNormalizationScratchOwnerV1, try_for_each_nfc_into_with_native_admission_v1,
    try_is_nfc_into_with_native_admission_v1, try_is_nfc_with_native_admission_v1,
};
pub use quanta_index_contract_base::{
    native_serde_enum, native_serde_newtype, native_serde_struct,
};
pub mod native_prepared_custody_v2;
pub mod native_protected_text_grant_v1;
