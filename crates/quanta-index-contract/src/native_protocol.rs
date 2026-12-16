//! Opt-in native incremental index control wire. No generic object CRUD.

use crate::index::{
    CatalogView, CoverageBinding, Digest, HistorySourceCutV1, ImmutableOperation, IndexInstanceId,
    IndexKind, IndexProfile, IngressRef, MapRoot, ObjectRef, OperationKey, OperationReply,
    OperationStatus, OwnerKey, OwnerMutation, OwnerMutationSet, ProducerId, ProjectionBinding,
    ProjectionCertificate, ProjectionId, ProjectionOwnerContribution, RetiredProjectionPolicyRefV1,
    SchemaId, SourceCut, SourceInput, SourceRecord, SourceTextAdmission, StableOwnerId,
    StorageFormatId, SubmitOutcome, UpdateRequest, ViewRef, ViewSelection, WorkClaim, WorkIntent,
    WorkStatus, WorkspaceKey,
};
use crate::{FiniteScore, RepoId, RevisionId, SemanticQueryRequest, TextQueryRequest};

mod dsl;
pub use dsl::{
    MAX_NATIVE_DSL_STRUCTURAL_CHUNK_BYTES_V1, MAX_NATIVE_DSL_STRUCTURAL_CHUNKS_PER_PAGE_V1,
    NATIVE_DSL_HEADER_OWNER_V1, NATIVE_DSL_POLICY_V1, NATIVE_DSL_PRODUCER_V1,
    NATIVE_DSL_RUNTIME_CATALOG_MAX_BYTES_V1, NATIVE_DSL_RUNTIME_CATALOG_PAGE_BYTES_V1,
    NATIVE_DSL_SCHEMA_V1, NATIVE_DSL_STRUCTURAL_CHUNK_PAGE_ITEMS_V1,
    NATIVE_DSL_STRUCTURAL_CHUNK_PAGE_TEXT_BYTES_V1, NativeDslCorpusV1, NativeDslCursorV1,
    NativeDslFileV1, NativeDslKindV1, NativeDslMatchRangeV1, NativeDslPageV1,
    NativeDslPreparedRuntimeMetadataV1, NativeDslQueryDigestErrorV1, NativeDslQueryV1,
    NativeDslReplayBasisV1, NativeDslReplayV1, NativeDslRowsV1, NativeDslRuntimeCatalogPageV1,
    NativeDslRuntimeCatalogV1, NativeDslRuntimeHitV1, NativeDslScopeV1,
    NativeDslStructuralChunkCursorV1, NativeDslStructuralChunkMemberV1,
    NativeDslStructuralChunkMemberV2, NativeDslStructuralChunkPageV1,
    NativeDslStructuralChunksCursorV1, NativeDslStructuralChunksPageV1,
    NativeDslStructuralChunksPageV2, NativeDslStructuralHitV1, native_dsl_context_v1,
    native_dsl_corpus_scope_digest_with_work_v1, native_dsl_file_owner_v1, native_dsl_sequence_v1,
};
mod protected_text_path;
pub use protected_text_path::{
    MAX_SOURCE_PATH_MATCH_CELLS_V1, MAX_SOURCE_PATH_SCOPE_PATTERN_BYTES_V1,
    MAX_SOURCE_PATH_SCOPE_PATTERN_COUNT_V1, MAX_SOURCE_PATH_SCOPE_TOTAL_BYTES_V1,
    NativeProtectedTextPathOptionsV1, NativeSourcePathMatchScratchV1, NativeSourcePathPatternV1,
    NativeSourcePathScopeV1, NativeTextPathOrderV1,
};
mod read_session;
mod text_matches;
mod text_path;
mod text_preview;
pub use read_session::{
    MAX_NATIVE_READ_PROFILE_INSTANCES, NativeHistoryCursor, NativeHistoryPage,
    NativeHistoryPageRef, NativeHybridFileHit, NativeHybridFileResult,
    NativeProtectedStructuralReadScopeV1, NativeProtectedTextReadScopeV1,
    NativeReadSessionHistoryCutV1, NativeReadSessionHistoryGenerationV1, NativeReadSessionProfile,
    NativeReadSessionReply, NativeReadSessionRequest, NativeReadSessionSettlement,
    NativeReadSessionState, NativeReadSessionStatus, NativeReadSettlementState,
    NativeSemanticFileHit, NativeTextCursor, NativeTextPage, NativeTextPathCursorV1,
    compare_native_text_path_rank_v1, native_history_query_digest,
    native_protected_text_path_query_digest_v1, native_text_path_query_digest_v1,
    native_text_query_digest, rank_native_hybrid_files, validate_native_history_query,
    validate_native_hybrid_file_query,
};
pub use text_matches::{
    MAX_NATIVE_TEXT_MATCH_LIMIT, MAX_NATIVE_TEXT_MATCH_PATTERN_BYTES, NativeTextMatch,
    NativeTextMatchCase, NativeTextMatchCompletion, NativeTextMatchCursor, NativeTextMatchPage,
    NativeTextMatchPattern, NativeTextMatchQuery, NativeTextMatchesRequest,
    native_text_match_query_digest,
};
pub use text_path::{
    MAX_NATIVE_CODE_SEARCH_EXCERPT_SOURCE_BYTES, NATIVE_CODE_SEARCH_CONTEXT_BYTES,
    NATIVE_TEXT_KIND, NativeCodeSearchExcerpt, NativeCodeSearchMatch, NativeTextPathPageV1,
    NativeTextPathRankingV1, NativeTextPathResultV1,
};
pub use text_preview::{
    MAX_NATIVE_TEXT_PREVIEW_BYTES, MAX_NATIVE_TEXT_PREVIEW_HIGHLIGHTS, NativeTextExcerpt,
    NativeTextPreview, NativeTextPreviewEvidence, NativeTextPreviewResult,
};
mod graph;
mod legacy_repomap;
mod projection_children;
pub use projection_children::NativeProjectionOutputChildren;
mod immutable_children;
pub use immutable_children::NativeImmutableObjectChildrenV1;
mod immutable_payload;
pub use crate::index::MAX_NATIVE_IMMUTABLE_OBJECT_WIRE_BYTES_V1;
pub use immutable_payload::NativeImmutableObjectPayloadV1;
mod published_source_seal;
pub use published_source_seal::{
    NativePreparedSourceSealRoleV1, NativePreparedSourceSealV1, NativePublishedSourceHistoryV1,
    NativePublishedSourceSealV1, NativeSourceHistoryEvidenceV1, NativeSourceHistoryMemberV1,
    NativeSourceSealCommitBindingV1,
};
mod source_diff;
pub use source_diff::{NativeProjectionSourceDiff, NativeSourceDiffRows};
mod headless;
mod stub;
mod stub_certificate;
mod stub_schema;
#[cfg(test)]
use graph::NativeRepoMapQuery;
pub use graph::{
    GraphEdge, GraphNode, GraphOwnerOutput, GraphProjectionRow, MAX_NATIVE_GRAPH_EDGES,
    MAX_NATIVE_GRAPH_ITEMS, MAX_NATIVE_GRAPH_OUTPUT_BYTES, MAX_NATIVE_REPOMAP_ENDPOINT_OWNERS_V2,
    MAX_REPOMAP_RANK_PATH_BYTES, MAX_REPOMAP_RANK_PROJECTION_LEAF_BYTES,
    MAX_REPOMAP_RANK_SEARCH_TEXT_BYTES, MAX_REPOMAP_RANK_SUBJECT_BYTES,
    NATIVE_REPOMAP_RANK_POLICY_DESCRIPTOR, NativeGraphDirection, NativeGraphQuery,
    NativeGraphResult, NativeGraphRow, NativeRepoMapEndpointOwnerV2,
    NativeRepoMapEndpointOwnersResultV2, NativeRepoMapFileFactsV1,
    NativeRepoMapFileOwnerProjectionV1, NativeRepoMapOwnerError, NativeRepoMapOwnerProjection,
    NativeRepoMapPriorAffectedV1, NativeRepoMapPriorFileResultV1, NativeRepoMapPriorFileV1,
    NativeRepoMapPriorNodeDegreeV1, native_repomap_rank_policy,
};
pub use headless::{
    NativeOverlayCorpusStamp, NativeOverlayDocument, NativeOverlayEffortContext, NativeOverlayMask,
    NativeOverlayReply, NativeOverlayRequest, NativeOverlayRevision, NativeOverlaySaveIntent,
    NativeOverlaySaveReceipt, NativeOverlaySemanticChunk, NativeOverlaySemanticHit,
    NativeOverlaySemanticHitOrigin, NativeOverlaySemanticResult, NativeOverlaySession,
    NativeOverlaySnapshot, NativeOverlayTextHit, NativeOverlayTextQuery, NativeOverlayTextResult,
    NativeOverlayTextSource,
};
pub use legacy_repomap::{
    NATIVE_LEGACY_REPOMAP_FORMAT_V1, NATIVE_LEGACY_REPOMAP_KIND_V1, NATIVE_LEGACY_REPOMAP_SCHEMA_V1,
};
pub use stub::{
    NativeStubBinding, NativeStubByteEdit, NativeStubCoordinateUnit, NativeStubEdit,
    NativeStubItem, NativeStubPosition, NativeStubRange, NativeStubReply, NativeStubRequest,
};
pub use stub_certificate::{
    MAX_NATIVE_STUB_CERTIFICATE_BYTES, MAX_NATIVE_STUB_CERTIFICATE_ITEMS, NATIVE_STUB_AST_PRODUCER,
    NATIVE_STUB_AST_PROJECTION, NATIVE_STUB_AST_SCHEMA, NativeStubCertificate,
    NativeStubCertificateError, NativeStubCertificateHeader, NativeStubCertificateItem,
    NativeStubCertificateIter, encode_native_stub_certificate_into,
    native_stub_certificate_encoded_len, native_stub_certificate_policy,
};
pub use stub_schema::native_stub_preflight_schema_v1;

mod semantic_chunk;
mod semantic_chunk_manifest;
pub use semantic_chunk::{
    NativeSemanticChunk, NativeSemanticChunkSpan, NativeSemanticChunkValidationError,
};
pub use semantic_chunk_manifest::{
    NativeSemanticChunkManifest, NativeSemanticManifestError, NativeSemanticManifestHeader,
    NativeSemanticManifestIter, NativeSemanticManifestLimits, NativeSemanticManifestMember,
    encode_native_semantic_manifest_into, native_semantic_manifest_encoded_len,
};

/// Native text reader cap; the canonical public request may permit a larger
/// `top_k`, which this native route refuses before executing a query.
pub const MAX_NATIVE_TEXT_TOP_K: u32 = 1_024;
/// Upper bound for one native semantic ranked page.
pub const MAX_NATIVE_SEMANTIC_TOP_K: u32 = 4_096;
/// Upper bound on UTF-8 query bytes accepted by the native semantic route.
pub const MAX_NATIVE_SEMANTIC_QUERY_BYTES: usize = 16 * 1_024;
/// Maximum number of owners the native semantic reader scans per query.
pub const MAX_NATIVE_SEMANTIC_OWNER_SCAN: u32 = 100_000;
/// Upper bound on a vector identity in one native semantic hit.
pub const MAX_NATIVE_SEMANTIC_VECTOR_ID_BYTES: usize = 1_024;
/// Maximum direct child references in one immutable projection output.
pub const MAX_NATIVE_PROJECTION_OUTPUT_CHILDREN: usize =
    crate::index::MAX_NATIVE_PROJECTION_OUTPUT_CHILDREN;
/// Maximum number of exact source-owner bindings in one lookup.
pub const MAX_NATIVE_SOURCE_OWNER_LOOKUP: usize = 128;

trait SourceOwnerItem {
    fn owner(&self) -> OwnerKey;
}

impl SourceOwnerItem for OwnerKey {
    fn owner(&self) -> OwnerKey {
        *self
    }
}

fn validate_source_owner_items<T: SourceOwnerItem, const ALLOW_EMPTY: bool>(
    items: &[T],
) -> Result<(), &'static str> {
    if (!ALLOW_EMPTY && items.is_empty()) || items.len() > MAX_NATIVE_SOURCE_OWNER_LOOKUP {
        return Err("source owner lookup requires 1..=128 owners");
    }
    let mut previous = None;
    for item in items {
        let owner = item.owner();
        if previous.is_some_and(|last| last >= owner) {
            return Err("source owner lookup owners must be strictly ascending and unique");
        }
        previous = Some(owner);
    }
    Ok(())
}

fn deserialize_source_owner_items<'de, D, T, const ALLOW_EMPTY: bool>(
    deserializer: D,
) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de> + SourceOwnerItem,
{
    use serde::de::{Error as _, Visitor};
    struct ItemsVisitor<T, const ALLOW_EMPTY: bool>(std::marker::PhantomData<T>);
    struct RejectExtra;

    impl<'de> serde::de::DeserializeSeed<'de> for RejectExtra {
        type Value = ();

        fn deserialize<D: serde::Deserializer<'de>>(
            self,
            _deserializer: D,
        ) -> Result<Self::Value, D::Error> {
            Err(D::Error::custom("source owner lookup count exceeds 128"))
        }
    }

    impl<'de, T, const ALLOW_EMPTY: bool> Visitor<'de> for ItemsVisitor<T, ALLOW_EMPTY>
    where
        T: serde::Deserialize<'de> + SourceOwnerItem,
    {
        type Value = Vec<T>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            if ALLOW_EMPTY {
                formatter.write_str("0..=128 strictly ascending unique source owners")
            } else {
                formatter.write_str("1..=128 strictly ascending unique source owners")
            }
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            if seq
                .size_hint()
                .is_some_and(|hint| hint > MAX_NATIVE_SOURCE_OWNER_LOOKUP)
            {
                return Err(A::Error::custom(
                    "source owner lookup declared count exceeds 128",
                ));
            }
            let mut items = Vec::new();
            if let Some(hint) = seq.size_hint() {
                items.try_reserve_exact(hint).map_err(A::Error::custom)?;
            }
            let mut previous = None;
            loop {
                if items.len() == MAX_NATIVE_SOURCE_OWNER_LOOKUP {
                    if seq.next_element_seed(RejectExtra)?.is_some() {
                        return Err(A::Error::custom("source owner lookup count exceeds 128"));
                    }
                    break;
                }
                let Some(item) = seq.next_element::<T>()? else {
                    break;
                };
                let owner = item.owner();
                if previous.is_some_and(|last| last >= owner) {
                    return Err(A::Error::custom(
                        "source owner lookup owners must be strictly ascending and unique",
                    ));
                }
                items.try_reserve_exact(1).map_err(A::Error::custom)?;
                items.push(item);
                previous = Some(owner);
            }
            if !ALLOW_EMPTY && items.is_empty() {
                return Err(A::Error::custom(
                    "source owner lookup requires at least one owner",
                ));
            }
            Ok(items)
        }
    }

    deserializer.deserialize_seq(ItemsVisitor::<T, ALLOW_EMPTY>(std::marker::PhantomData))
}

/// Ordered unique lookup keys. Construction and decoding enforce the same cap.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeSourceOwnerKeys(Vec<OwnerKey>);

impl NativeSourceOwnerKeys {
    pub fn new(owners: Vec<OwnerKey>) -> Result<Self, &'static str> {
        validate_source_owner_items::<_, false>(&owners)?;
        Ok(Self(owners))
    }

    #[must_use]
    pub fn as_slice(&self) -> &[OwnerKey] {
        &self.0
    }
}

impl serde::Serialize for NativeSourceOwnerKeys {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for NativeSourceOwnerKeys {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserialize_source_owner_items::<_, _, false>(deserializer).map(Self)
    }
}

/// One source binding under the selected immutable source cut.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeSourceOwnerBinding {
    pub owner: OwnerKey,
    pub source: Option<ObjectRef>,
}

impl SourceOwnerItem for NativeSourceOwnerBinding {
    fn owner(&self) -> OwnerKey {
        self.owner
    }
}

/// Ordered unique source bindings; the SDK additionally checks request equality.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeSourceOwnerRows(Vec<NativeSourceOwnerBinding>);

impl NativeSourceOwnerRows {
    pub fn new(rows: Vec<NativeSourceOwnerBinding>) -> Result<Self, &'static str> {
        validate_source_owner_items::<_, false>(&rows)?;
        Ok(Self(rows))
    }

    #[must_use]
    pub fn as_slice(&self) -> &[NativeSourceOwnerBinding] {
        &self.0
    }
}

impl serde::Serialize for NativeSourceOwnerRows {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for NativeSourceOwnerRows {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserialize_source_owner_items::<_, _, false>(deserializer).map(Self)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeSourceOwnerLookup {
    pub view: ViewRef,
    pub source: SourceCut,
    pub rows: NativeSourceOwnerRows,
}

/// A projection contribution CAS stamp, distinct from a source record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeProjectionOwnerBinding {
    pub owner: OwnerKey,
    pub contribution: Option<ObjectRef>,
}

impl SourceOwnerItem for NativeProjectionOwnerBinding {
    fn owner(&self) -> OwnerKey {
        self.owner
    }
}

/// One bounded exact projection-owner lookup; missing owners retain None.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeProjectionOwnerRows(Vec<NativeProjectionOwnerBinding>);

impl NativeProjectionOwnerRows {
    pub fn new(rows: Vec<NativeProjectionOwnerBinding>) -> Result<Self, &'static str> {
        validate_source_owner_items::<_, false>(&rows)?;
        Ok(Self(rows))
    }

    #[must_use]
    pub fn as_slice(&self) -> &[NativeProjectionOwnerBinding] {
        &self.0
    }
}

impl serde::Serialize for NativeProjectionOwnerRows {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for NativeProjectionOwnerRows {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserialize_source_owner_items::<_, _, false>(deserializer).map(Self)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeProjectionOwnerLookup {
    pub view: ViewRef,
    pub projection: ProjectionId,
    pub binding: Option<ProjectionBinding>,
    pub rows: NativeProjectionOwnerRows,
}

/// One authenticated projection contribution in an exact producer page.
/// Unlike an owner lookup, page rows are present and carry their immutable
/// contribution's output-reuse inputs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeProducerProjectionOwnerV1 {
    pub owner: OwnerKey,
    pub contribution: ObjectRef,
    pub source_owner: Option<OwnerKey>,
    pub source: Option<ObjectRef>,
    pub dependency_stamp: Digest,
    pub output: Option<ObjectRef>,
}
crate::native_serde_struct!(NativeProducerProjectionOwnerV1 {
    owner: OwnerKey,
    contribution: ObjectRef,
    source_owner: Option<OwnerKey>,
    source: Option<ObjectRef>,
    dependency_stamp: Digest,
    output: Option<ObjectRef>
});

impl SourceOwnerItem for NativeProducerProjectionOwnerV1 {
    fn owner(&self) -> OwnerKey {
        self.owner
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeProducerProjectionOwnerRowsV1(Vec<NativeProducerProjectionOwnerV1>);

impl NativeProducerProjectionOwnerRowsV1 {
    pub fn new(rows: Vec<NativeProducerProjectionOwnerV1>) -> Result<Self, &'static str> {
        validate_source_owner_items::<_, false>(&rows)?;
        Ok(Self(rows))
    }

    pub fn as_slice(&self) -> &[NativeProducerProjectionOwnerV1] {
        &self.0
    }
}

impl serde::Serialize for NativeProducerProjectionOwnerRowsV1 {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for NativeProducerProjectionOwnerRowsV1 {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserialize_source_owner_items::<_, _, false>(deserializer).map(Self)
    }
}

/// One bounded page of a producer's contributions under an exact projection.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeProducerProjectionOwnerPageV1 {
    pub view: ViewRef,
    pub binding: ProjectionBinding,
    /// Source owner root used to authenticate every source-bound row.
    pub source_records_root: MapRoot,
    pub rows: Option<NativeProducerProjectionOwnerRowsV1>,
    pub has_more: bool,
}

impl NativeProducerProjectionOwnerPageV1 {
    pub fn rows(&self) -> &[NativeProducerProjectionOwnerV1] {
        self.rows
            .as_ref()
            .map_or(&[], NativeProducerProjectionOwnerRowsV1::as_slice)
    }

    pub fn next_after(&self) -> Option<StableOwnerId> {
        if self.has_more {
            self.rows().last().map(|row| row.owner.stable_id)
        } else {
            None
        }
    }

    pub fn matches_request(
        &self,
        view: ViewRef,
        projection: ProjectionId,
        producer: ProducerId,
        after: Option<StableOwnerId>,
        limit: u32,
    ) -> bool {
        let rows = self.rows();
        let Ok(limit) = usize::try_from(limit) else {
            return false;
        };
        (1..=MAX_NATIVE_SOURCE_OWNER_LOOKUP).contains(&limit)
            && self.view == view
            && self.binding.projection == projection
            && self.binding.producer == producer
            && self.source_records_root == self.binding.source.owners
            && rows.len() <= limit
            && (!self.has_more || rows.len() == limit)
            && rows.iter().all(|row| {
                row.owner.producer == producer
                    && row.source_owner.is_some() == row.source.is_some()
                    && after.is_none_or(|after| row.owner.stable_id > after)
            })
    }
}
crate::native_serde_struct!(NativeProducerProjectionOwnerPageV1 {
    view: ViewRef,
    binding: ProjectionBinding,
    source_records_root: MapRoot,
    rows: Option<NativeProducerProjectionOwnerRowsV1>,
    has_more: bool
});

/// One existing source owner in a producer-scoped recovery page. Deleted or
/// absent owners are omitted rather than represented by a nullable source.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeProducerSourceOwner {
    pub owner: OwnerKey,
    pub source: ObjectRef,
}

impl SourceOwnerItem for NativeProducerSourceOwner {
    fn owner(&self) -> OwnerKey {
        self.owner
    }
}

/// Zero to 128 strictly ordered owner bindings. An empty final page is valid.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeProducerSourceRows(Vec<NativeProducerSourceOwner>);

impl NativeProducerSourceRows {
    pub fn new(rows: Vec<NativeProducerSourceOwner>) -> Result<Self, &'static str> {
        validate_source_owner_items::<_, true>(&rows)?;
        Ok(Self(rows))
    }

    #[must_use]
    pub fn as_slice(&self) -> &[NativeProducerSourceOwner] {
        &self.0
    }
}

impl serde::Serialize for NativeProducerSourceRows {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for NativeProducerSourceRows {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserialize_source_owner_items::<_, _, true>(deserializer).map(Self)
    }
}

/// Exact current-view producer inventory for rebuilding a complete resync
/// baseline. `has_more` requires a nonempty page so its cursor can advance.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeProducerSourcePage {
    pub view: ViewRef,
    pub source: SourceCut,
    pub producer: ProducerId,
    pub source_epoch: Option<u64>,
    pub rows: NativeProducerSourceRows,
    pub has_more: bool,
}

impl NativeProducerSourcePage {
    fn validate(&self) -> Result<(), &'static str> {
        if self.has_more && self.rows.as_slice().is_empty() {
            return Err("producer source continuation requires a nonempty page");
        }
        if self.source_epoch.is_none() && !self.rows.as_slice().is_empty() {
            return Err("producer source rows require an established source epoch");
        }
        if self
            .rows
            .as_slice()
            .iter()
            .any(|row| row.owner.producer != self.producer)
        {
            return Err("producer source row belongs to another producer");
        }
        Ok(())
    }

    #[must_use]
    pub fn next_after(&self) -> Option<StableOwnerId> {
        if self.has_more {
            self.rows.as_slice().last().map(|row| row.owner.stable_id)
        } else {
            None
        }
    }
}

impl serde::Serialize for NativeProducerSourcePage {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        let mut state = serializer.serialize_struct("NativeProducerSourcePage", 6)?;
        serde::ser::SerializeStruct::serialize_field(&mut state, "view", &self.view)?;
        serde::ser::SerializeStruct::serialize_field(&mut state, "source", &self.source)?;
        serde::ser::SerializeStruct::serialize_field(&mut state, "producer", &self.producer)?;
        serde::ser::SerializeStruct::serialize_field(
            &mut state,
            "source_epoch",
            &self.source_epoch,
        )?;
        serde::ser::SerializeStruct::serialize_field(&mut state, "rows", &self.rows)?;
        serde::ser::SerializeStruct::serialize_field(&mut state, "has_more", &self.has_more)?;
        serde::ser::SerializeStruct::end(state)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct NativeProducerSourcePageWire {
    view: ViewRef,
    source: SourceCut,
    producer: ProducerId,
    source_epoch: Option<u64>,
    rows: NativeProducerSourceRows,
    has_more: bool,
}

impl<'de> serde::Deserialize<'de> for NativeProducerSourcePage {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = <NativeProducerSourcePageWire as serde::Deserialize>::deserialize(deserializer)?;
        let page = Self {
            view: wire.view,
            source: wire.source,
            producer: wire.producer,
            source_epoch: wire.source_epoch,
            rows: wire.rows,
            has_more: wire.has_more,
        };
        page.validate().map_err(serde::de::Error::custom)?;
        Ok(page)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NativeIndexRequestEnvelope {
    pub request_id: u64,
    pub payload: NativeIndexRequest,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeIndexResponseEnvelope {
    pub request_id: u64,
    pub payload: NativeIndexResponse,
}

/// Opaque identity of a server-owned retained read session.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct NativeReadSessionId(pub [u8; 32]);

quanta_index_contract_base::native_serde_newtype!(NativeReadSessionId, [u8; 32]);

/// One server-issued foreground publisher session. A new session receives a
/// fresh opaque identity; an expired or ended identity cannot be renewed.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct NativeInteractionPublisherId(pub [u8; 32]);

/// Explicit effort request on the native stream route. Auto is reserved for
/// a server that has an installed policy and live signal source.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeEffortPreference {
    Fast,
    Deep,
    Auto,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeEffortReason {
    ExplicitFast,
    ExplicitDeep,
    RequiredProgress,
    StableRefinement,
    Pressure,
    UnknownTelemetry,
    Dwell,
    NoOpportunity,
    ResourceDenied,
    TransitionCapped,
    ProviderUnavailable,
    AwaitRequired,
    AwaitOptional,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeEffortDone {
    pub corpus: Option<NativeOverlayCorpusStamp>,
    pub view: ViewRef,
    pub reason: NativeEffortReason,
    pub deep_delivered: bool,
}

/// Authenticated projection CAS stamp from one ticket-pinned view.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeProjectionRead {
    pub view: ViewRef,
    pub binding: Option<ProjectionBinding>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SourceStageHistoryRefsV1 {
    pub profile: ObjectRef,
    pub root: ObjectRef,
}

/// Q-owned fold of one ingress-confirmed first Native History generation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeInitialHistoryCutV1 {
    pub instance: IndexInstanceId,
    pub cut: HistorySourceCutV1,
}

/// First Native History preview with the exact request scope echoed by Q.
/// The echo binds the reply to its request; the final publication still
/// recomputes the cut from the authenticated immutable input.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeInitialHistoryCutV2 {
    pub ingress: IngressRef,
    pub expected_view: ViewRef,
    pub input: ObjectRef,
    pub profile: ObjectRef,
    pub instance: IndexInstanceId,
    pub cut: HistorySourceCutV1,
}

/// Q's private Source map roots for the original protected Pending request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativePendingSourceCutV1 {
    pub attempt: crate::index::AttemptRef,
    pub immutable_request: ObjectRef,
    pub expected_view: ViewRef,
    pub expected_source: SourceCut,
    pub next_source: SourceCut,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SourceStageReplayContextV1 {
    pub correlation: Digest,
    pub history: Option<SourceStageHistoryRefsV1>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SourceStageReplayReceiptV1 {
    pub ingress: IngressRef,
    pub owners: OwnerMutationSet,
    pub context: SourceStageReplayContextV1,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeSealedDslSubmitV1 {
    pub replay: NativeDslReplayV1,
    pub ingress: IngressRef,
    pub request_ref: ObjectRef,
}

/// Private input construction under an authenticated Pending. These commands
/// install immutable objects only; neither phase publishes a Catalog view.
#[derive(Clone, Debug, PartialEq)]
pub enum NativePrivateSourceProjectionStageV1 {
    Owner {
        target_source: SourceCut,
        projection: ProjectionId,
        producer: ProducerId,
        owner: OwnerKey,
        source_owner: Option<OwnerKey>,
        dependency_stamp: Digest,
        output: ObjectRef,
    },
    Binding {
        certificate: ProjectionCertificate,
    },
    Reopen {
        target_source: SourceCut,
        projection: ProjectionId,
        binding: ObjectRef,
    },
    Certificate {
        certificate: ProjectionCertificate,
    },
    /// Rebind an unchanged Structural file from the Pending request's exact
    /// predecessor. Q resolves the old immutable contribution itself.
    RetainStructuralOwnerV1 {
        target_source: SourceCut,
        scope: NativeDslScopeV1,
        predecessor_view: ViewRef,
        predecessor_scope: NativeDslScopeV1,
        source_owner: OwnerKey,
    },
}
quanta_index_contract_base::native_serde_enum!(NativePrivateSourceProjectionStageV1 {
    units {} newtypes {} records {
        Owner = 0 { target_source: SourceCut, projection: ProjectionId, producer: ProducerId,
            owner: OwnerKey, source_owner: Option<OwnerKey>, dependency_stamp: Digest, output: ObjectRef },
        Binding = 1 { certificate: ProjectionCertificate },
        RetainStructuralOwnerV1 = 4 { target_source: SourceCut, scope: NativeDslScopeV1,
            predecessor_view: ViewRef, predecessor_scope: NativeDslScopeV1, source_owner: OwnerKey },
        Reopen = 2 { target_source: SourceCut, projection: ProjectionId, binding: ObjectRef },
        Certificate = 3 { certificate: ProjectionCertificate },
    }
});

#[derive(Clone, Debug, PartialEq)]
pub enum NativeIndexRequest {
    /// Atomically transfer a prepared route object's ingress custody to BOOT.
    /// Deployment selection and signed Source acceptance remain offline work.
    SealCandidateWithSourceRoutes {
        primary: OperationKey,
        ingress: IngressRef,
        routes: ObjectRef,
    },
    /// V2 candidate BOOT carries a physically staged, still provisional retired-ID policy.
    SealCandidateWithSourceRoutesAndRetiredPolicyV1 {
        primary: OperationKey,
        ingress: IngressRef,
        routes: ObjectRef,
        retired_policy: RetiredProjectionPolicyRefV1,
    },
    /// Map-only retirement: no Source route is synthesized.
    SealCandidateWithRetiredPolicyOnlyV1 {
        primary: OperationKey,
        ingress: IngressRef,
        retired_policy: RetiredProjectionPolicyRefV1,
    },
    ReadSession(NativeReadSessionRequest),
    CreateWorkspace {
        workspace: WorkspaceKey,
        epoch: u64,
    },
    /// Opens or fences one durable operation-scoped ingress before any input write.
    BeginInput(OperationKey),
    /// Reopen the same operation at a confirmed immutable stage root.
    ReopenInputWithRootForSourceStageV1 {
        operation: OperationKey,
        root: ObjectRef,
    },
    /// A staged record belongs to the ingress operation and must be retried
    /// with that operation key after an uncertain ACK.
    StageSource {
        ingress: IngressRef,
        path: String,
        bytes: Vec<u8>,
        text: SourceTextAdmission,
    },
    /// Bounded child-first source upload; reply record refs preserve input order.
    StageSources {
        ingress: IngressRef,
        inputs: Vec<SourceInput>,
    },
    /// Stage a bounded batch with one producer-supplied repository identity.
    StageRepositorySources {
        ingress: IngressRef,
        repository: crate::RepoId,
        inputs: Vec<SourceInput>,
    },
    StageProfile {
        ingress: IngressRef,
        profile: IndexProfile,
    },
    /// Opaque immutable projection output and its sorted, unique direct children.
    StageProjectionOutput {
        ingress: IngressRef,
        bytes: Vec<u8>,
        children: NativeProjectionOutputChildren,
    },
    /// Copy one authenticated immutable object without reordering its edges.
    StageImmutableObject {
        ingress: IngressRef,
        bytes: NativeImmutableObjectPayloadV1,
        children: NativeImmutableObjectChildrenV1,
    },
    /// Preview the exact first History FULL before binding the Source request.
    PreviewInitialHistoryCutV1 {
        ingress: IngressRef,
        expected_view: ViewRef,
        input: ObjectRef,
        profile: ObjectRef,
    },
    /// Preview with an exact request-scope echo in the response.
    PreviewInitialHistoryCutV2 {
        ingress: IngressRef,
        expected_view: ViewRef,
        input: ObjectRef,
        profile: ObjectRef,
    },
    PreparePendingSourceCutV1 {
        attempt: crate::index::AttemptRef,
        immutable_request: ObjectRef,
        expected_view: ViewRef,
        expected_source: SourceCut,
    },

    StageProjectionOwner {
        ingress: IngressRef,
        contribution: ProjectionOwnerContribution,
    },
    StageProjectionCertificate {
        ingress: IngressRef,
        certificate: ProjectionCertificate,
    },
    /// Stage a private Product input beneath the original live Source Pending.
    StagePrivateSourceProjectionV1 {
        attempt: crate::index::AttemptRef,
        immutable_request: ObjectRef,
        input: NativePrivateSourceProjectionStageV1,
    },
    /// At most 128 ordered owner changes per request; `base` is the previous
    /// sealed page root, not a substitute for the original source CAS.
    StageMutationPage {
        ingress: IngressRef,
        base: MapRoot,
        mutations: Vec<OwnerMutation>,
    },
    SealMutations {
        ingress: IngressRef,
        root: MapRoot,
        count: u64,
    },
    /// Seal and retain one complete stage for exact pre-submit recovery.
    SealMutationsForReplayV1 {
        ingress: IngressRef,
        root: MapRoot,
        count: u64,
        context: SourceStageReplayContextV1,
    },
    /// Read only the current ingress fence's retained stage.
    ReadSealedMutationsForReplayV1 {
        operation: OperationKey,
        correlation: Digest,
    },
    DiscardInput(IngressRef),
    /// Exact case-sensitive byte literal at one acquired view. Continue with
    /// the previous page's exclusive owner cursor and exact returned view.
    SearchLiteral {
        selection: ViewSelection,
        instance: IndexInstanceId,
        literal: Vec<u8>,
        after: Option<Vec<u8>>,
        limit: u32,
    },
    /// File inventory prefix page. Continue with the previous page's last
    /// path and exact returned view.
    QueryPaths {
        selection: ViewSelection,
        instance: IndexInstanceId,
        prefix: String,
        after: Option<String>,
        limit: u32,
    },
    /// Repository-aware file inventory ordered by path, then repository.
    QueryRepositoryPaths {
        selection: ViewSelection,
        instance: IndexInstanceId,
        prefix: String,
        after: Option<NativeRepositoryPathCursor>,
        limit: u32,
    },
    /// Every match of one literal or regex over the selected view; see
    /// [`NativeTextMatchesRequest`]. A continuation names its cursor's exact
    /// view, which stays selectable only while something retains it; the
    /// read-session form keeps it retained across publications.
    TextMatches(NativeTextMatchesRequest),
    /// Ranked native text search under one selected, ticket-pinned view.
    SearchText {
        selection: ViewSelection,
        instance: IndexInstanceId,
        query: TextQueryRequest,
    },
    /// Ranked native text with an optional physical excerpt for each selected hit.
    SearchTextPreview {
        selection: ViewSelection,
        instance: IndexInstanceId,
        query: TextQueryRequest,
    },
    /// Atomic unsaved corpus over one selected durable member. A supplied stamp
    /// refuses a different live overlay corpus before execution.
    SearchOverlayText(NativeOverlayTextQuery),
    /// Ranked native semantic search under one selected, ticket-pinned view.
    SearchSemantic {
        selection: ViewSelection,
        instance: IndexInstanceId,
        query: SemanticQueryRequest,
    },
    /// One admitted intent and one selected view; the server returns a Fast
    /// stage, optional Deep stage, then one `EffortDone` or Error terminal.
    QueryEffortStream {
        overlay: Option<NativeOverlayEffortContext>,
        selection: ViewSelection,
        text_instance: IndexInstanceId,
        semantic_instance: IndexInstanceId,
        text_query: TextQueryRequest,
        semantic_query: SemanticQueryRequest,
        preference: NativeEffortPreference,
    },
    /// Acquire one finite foreground publisher lease. This is not an activity
    /// event and does not make idle time known until a real event is reported.
    InteractionBegin {
        window_millis: u64,
    },
    InteractionActivity {
        publisher: NativeInteractionPublisherId,
        sequence: u64,
    },
    InteractionRenew {
        publisher: NativeInteractionPublisherId,
        sequence: u64,
    },
    InteractionEnd {
        publisher: NativeInteractionPublisherId,
        sequence: u64,
    },
    Submit(UpdateRequest),
    /// Submit the immutable Source request using its original sealed stage.
    SubmitStagedSourceV1 {
        request: UpdateRequest,
        receipt: SourceStageReplayReceiptV1,
    },
    SealStagedDslRequestV1 {
        ingress: IngressRef,
        request: UpdateRequest,
    },
    SubmitSealedDslV1(NativeSealedDslSubmitV1),
    ReadSealedDslV1(NativeDslReplayV1),
    /// Resume the original admitted operation from its immutable journal entry.
    Resume(OperationKey),
    /// Resume only if the durable projection descriptor binds this caller.
    ReplayDslV1(NativeDslReplayV1),
    Overlay(NativeOverlayRequest),
    Stub(NativeStubRequest),
    BindOverlaySave(NativeOverlaySaveIntent),
    CompleteOverlaySave(NativeOverlaySaveReceipt),
    QueryGraph {
        selection: ViewSelection,
        instance: IndexInstanceId,
        query: NativeGraphQuery,
    },
    ReadView(ViewSelection),
    /// Observe the selected view and actual held root identity in one daemon.
    /// This metadata grants no EX lease, Original admission or issuer authority.
    ObserveRootView(ViewSelection),
    /// Observe the loaded config and held root before creating any workspace.
    ObserveCandidateInstallationV1,
    /// Resolve one protected source revision from the selected BOOT route.
    /// The request never supplies a route object or workspace identity.
    ResolveProtectedSourceHead {
        repo_id: RepoId,
        revision_id: RevisionId,
    },
    /// Resolve a retained view only when its exact repository revision was
    /// selected by a protected Source route and the current route still
    /// authorizes that repository and workspace.
    ResolveProtectedSourceViewV1 {
        repo_id: RepoId,
        revision_id: RevisionId,
        view: ViewRef,
    },
    /// Read the exact producer stamp; does not expose object CRUD.
    ReadProjection {
        selection: ViewSelection,
        projection: ProjectionId,
    },
    /// Resolve exact source-record references under one ticket-pinned view.
    LookupSourceOwners {
        selection: ViewSelection,
        owners: NativeSourceOwnerKeys,
    },
    ListProducerProjectionOwnersV1 {
        view: ViewRef,
        projection: ProjectionId,
        producer: ProducerId,
        after: Option<StableOwnerId>,
        limit: u32,
    },
    LookupProjectionOwners {
        selection: ViewSelection,
        projection: ProjectionId,
        owners: NativeSourceOwnerKeys,
    },
    /// Bounded producer prefix inventory under one exact current view.
    ListProducerSourceOwners {
        selection: ViewSelection,
        producer: ProducerId,
        after: Option<StableOwnerId>,
        limit: u32,
    },
    /// Diff the selected projection's retained `SourceCut` against this view.
    /// No caller-supplied root or full-scan fallback is accepted.
    DiffProjectionSourceOwners {
        selection: ViewSelection,
        projection: ProjectionId,
        producer: ProducerId,
        after: Option<StableOwnerId>,
        limit: u32,
    },
    Status(OperationKey),
    /// Historical publication metadata only; does not pin a view or authorize reads.
    PublishedViewMetadata(OperationKey),
    /// Read-only immutable request identity for exact terminal reconciliation.
    OperationRequestIdentityV1(OperationKey),
    /// Exact terminal Source evidence for an authenticated control owner.
    ReadPublishedSourceSealV1 {
        operation: OperationKey,
        immutable_request: ObjectRef,
    },
    /// Exact terminal History evidence for an authenticated control owner.
    ReadPublishedSourceHistoryV1 {
        operation: OperationKey,
        immutable_request: ObjectRef,
    },
    ReadyWork {
        workspace: WorkspaceKey,
        epoch: u64,
        limit: u32,
    },
    ClaimWork {
        intent: WorkIntent,
        lease_millis: u64,
    },
    RenewWork {
        claim: WorkClaim,
        lease_millis: u64,
    },
    WorkStatus(WorkIntent),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NativeIndexResponse {
    InitialHistoryCutV1(NativeInitialHistoryCutV1),
    InitialHistoryCutV2(NativeInitialHistoryCutV2),
    PendingSourceCutV1(NativePendingSourceCutV1),
    PublishedSourceSealV1(NativePublishedSourceSealV1),
    PublishedSourceHistoryV1(NativePublishedSourceHistoryV1),
    DslPageV1(NativeDslPageV1),
    DslRuntimeCatalogPageV1(NativeDslRuntimeCatalogPageV1),
    DslStructuralChunksPageV1(NativeDslStructuralChunksPageV1),
    DslStructuralChunksPageV2(NativeDslStructuralChunksPageV2),
    HistoryPage(NativeHistoryPage),
    HistoryCut(NativeReadSessionHistoryCutV1),
    HistoryGeneration(NativeReadSessionHistoryGenerationV1),
    HybridFileRanked(NativeHybridFileResult),
    TextRankedPage(NativeTextPage),
    ReadSessionProfile(NativeReadSessionProfile),
    ReadSession(NativeReadSessionReply),
    Created(ViewRef),
    InputOpened(IngressRef),
    Staged(ObjectRef),
    StagedSources(Vec<ObjectRef>),
    MutationPageStaged(MapRoot),
    MutationsStaged(OwnerMutationSet),
    MutationsSealedForReplayV1(SourceStageReplayReceiptV1),
    SealedMutationsForReplayV1(Option<SourceStageReplayReceiptV1>),
    SealedDslRequestV1(Option<NativeSealedDslSubmitV1>),
    InputDiscarded(IngressRef),
    LiteralPage(NativeLiteralPage),
    PathPage(NativePathPage),
    RepositoryPathPage(NativeRepositoryPathPage),
    TextRanked(NativeTextResult),
    TextPreviewRanked(NativeTextPreviewResult),
    TextPathRankedV1(NativeTextPathResultV1),
    TextPathPageV1(NativeTextPathPageV1),
    TextMatchPage(NativeTextMatchPage),
    OverlayTextRanked(NativeOverlayTextResult),
    SemanticRanked(NativeSemanticResult),
    OverlaySemanticRanked(NativeOverlaySemanticResult),
    EffortDone(NativeEffortDone),
    InteractionBegun(NativeInteractionPublisherId),
    InteractionAccepted(NativeInteractionPublisherId),
    Submitted(OperationReply<SubmitOutcome>),
    View(CatalogView),
    Projection(NativeProjectionRead),
    Overlay(NativeOverlayReply),
    Stub(NativeStubReply),
    Graph(NativeGraphResult),
    SourceOwners(NativeSourceOwnerLookup),
    ProjectionOwners(NativeProjectionOwnerLookup),
    ProducerProjectionOwnersV1(NativeProducerProjectionOwnerPageV1),
    ProducerSourceOwners(NativeProducerSourcePage),
    ProjectionSourceDiff(NativeProjectionSourceDiff),
    Status(OperationReply<OperationStatus>),
    PublishedViewMetadata(OperationReply<CatalogView>),
    OperationRequestIdentityV1(OperationReply<ImmutableOperation>),
    RootScopedView(NativeRootScopedViewV1),
    CandidateInstallationV1(NativeCandidateInstallationV1),
    ReadyWork(Vec<WorkIntent>),
    Claimed(WorkClaim),
    Renewed(WorkClaim),
    WorkStatus(WorkStatus),
    Error(NativeIndexWireError),
}

/// Data observed under one held daemon root and selected canonical view.
/// Device/inode/nonce are observations, not authorization or read authority.
/// A caller must authenticate the responding process and installed provider.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeRootScopedViewV1 {
    pub view: CatalogView,
    pub root_nonce: Digest,
    pub root_device: u64,
    pub root_inode: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeRepoMapGraphDescriptorV1 {
    pub kind: IndexKind,
    pub schema: SchemaId,
    pub format: StorageFormatId,
}

/// Facts about the loaded candidate process, independent of any workspace.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeCandidateInstallationV1 {
    pub config_sha256: Digest,
    pub root_nonce: Digest,
    pub root_device: u64,
    pub root_inode: u64,
}

/// Boot observations to compare with independently authenticated release inputs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeRepoMapGraphInstallationV1 {
    pub root: NativeRootScopedViewV1,
    pub config_sha256: Digest,
    pub descriptor: NativeRepoMapGraphDescriptorV1,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeIndexErrorCode {
    Denied,
    InvalidInput,
    Conflict,
    DigestConflict,
    FenceLost,
    ResourceLimited,
    Cancelled,
    SnapshotUnavailable,
    CorruptObject,
    BackendViolation,
    Storage,
    RebuildRequired,
    MaintenanceRequired,
    Overloaded,
    ResponseTooLarge,
    CapabilityUnavailable,
    FocusSubjectNotFound,
    ProcessRssCeilingExceeded,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeIndexWireError {
    pub code: NativeIndexErrorCode,
    pub message: String,
}

impl std::fmt::Display for NativeIndexWireError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:?}: {}", self.code, self.message)
    }
}

impl std::error::Error for NativeIndexWireError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeLiteralHit {
    pub owner: OwnerKey,
    pub record: SourceRecord,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeLiteralPage {
    pub view: ViewRef,
    pub hits: Vec<NativeLiteralHit>,
    pub after: Option<Vec<u8>>,
    pub has_more: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeFilePathEntry {
    pub owner: OwnerKey,
    pub path: String,
    pub source: ObjectRef,
    pub bytes: ObjectRef,
    pub byte_len: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativePathPage {
    pub view: ViewRef,
    pub entries: Vec<NativeFilePathEntry>,
    pub has_more: bool,
}

/// The exclusive continuation of one exact view and repository-aware prefix.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeRepositoryPathCursor {
    pub view: ViewRef,
    pub instance: IndexInstanceId,
    pub prefix: String,
    pub path: String,
    /// `None` is the original unscoped source, ordered before named repositories.
    pub repository: Option<crate::RepoId>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeRepositoryPathEntry {
    pub repository: Option<crate::RepoId>,
    pub file: NativeFilePathEntry,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeRepositoryPathPage {
    pub view: ViewRef,
    pub entries: Vec<NativeRepositoryPathEntry>,
    pub has_more: bool,
    pub next_after: Option<NativeRepositoryPathCursor>,
}

/// The current native text member is synchronously required. This is query
/// coverage, distinct from async publication `CoverageStatus`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeTextCoverage {
    CoreRequired,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeTextHit {
    pub owner: OwnerKey,
    pub source: ObjectRef,
    pub path: String,
    pub score: FiniteScore,
}

/// A fully scanned, ranked native text response.
///
/// In owner-ranked replies, hits are distinct owners ordered by descending
/// score (`total_cmp`) and ascending owner for equal scores. In a
/// `NativeTextPathRankingV1`, the rows are representatives ordered by
/// score, repository and path. `matched` counts the full verified match set
/// for the chosen projection. The native first path requires `exhaustive == true` and returns
/// exactly `min(matched, query.top_k, count)` hits when a bounded Native `count:N`
/// is present, and `min(matched, query.top_k)` otherwise; a partial mode needs a new explicit
/// contract before it can return fewer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeTextResult {
    pub view: ViewRef,
    pub instance: IndexInstanceId,
    pub coverage: NativeTextCoverage,
    pub artifact: ObjectRef,
    pub matched: u64,
    pub exhaustive: bool,
    pub hits: Vec<NativeTextHit>,
}

impl NativeIndexResponse {
    pub fn serialize_text_path_ranked_ref<S: serde::Serializer>(
        result: &NativeTextPathResultV1,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_variant("NativeIndexResponse", 47, "TextPathRankedV1", result)
    }

    pub fn serialize_text_path_page_ref<S: serde::Serializer>(
        result: &NativeTextPathPageV1,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_variant("NativeIndexResponse", 48, "TextPathPageV1", result)
    }

    /// Borrow a match page while its retained allocation owner lives.
    pub fn serialize_text_match_page_ref<S: serde::Serializer>(
        result: &NativeTextMatchPage,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_variant("NativeIndexResponse", 77, "TextMatchPage", result)
    }

    /// Borrow source references while their retained allocation owner lives.
    /// Serialize a refusal without allocating another canonical response DTO.
    pub fn serialize_error_ref<S: serde::Serializer>(
        error: &NativeIndexWireError,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_variant("NativeIndexResponse", 9, "Error", error)
    }

    /// Borrow the canonical profile while its Kernel allocation owner lives.
    pub fn serialize_read_session_profile_ref<S: serde::Serializer>(
        session: NativeReadSessionId,
        view: &CatalogView,
        profile: &IndexProfile,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        struct BorrowedProfile<'a> {
            session: NativeReadSessionId,
            view: &'a CatalogView,
            profile: &'a IndexProfile,
        }
        impl serde::Serialize for BorrowedProfile<'_> {
            fn serialize<T: serde::Serializer>(&self, serializer: T) -> Result<T::Ok, T::Error> {
                use serde::ser::SerializeStruct;
                let mut state = serializer.serialize_struct("NativeReadSessionProfile", 3)?;
                state.serialize_field("session", &self.session)?;
                state.serialize_field("view", self.view)?;
                state.serialize_field("profile", self.profile)?;
                state.end()
            }
        }
        serializer.serialize_newtype_variant(
            "NativeIndexResponse",
            36,
            "ReadSessionProfile",
            &BorrowedProfile {
                session,
                view,
                profile,
            },
        )
    }

    pub fn serialize_staged_sources_ref<S: serde::Serializer>(
        references: &[ObjectRef],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_variant("NativeIndexResponse", 16, "StagedSources", references)
    }

    /// Borrow a canonical literal page while its result allocation owner lives.
    pub fn serialize_literal_page_ref<S: serde::Serializer>(
        result: &NativeLiteralPage,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_variant("NativeIndexResponse", 14, "LiteralPage", result)
    }

    /// Borrow a canonical path page while its result allocation owner lives.
    pub fn serialize_path_page_ref<S: serde::Serializer>(
        result: &NativePathPage,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_variant("NativeIndexResponse", 15, "PathPage", result)
    }

    pub fn serialize_repository_path_page_ref<S: serde::Serializer>(
        result: &NativeRepositoryPathPage,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_variant(
            "NativeIndexResponse",
            42,
            "RepositoryPathPage",
            result,
        )
    }

    /// Borrow the canonical semantic result while its allocation owner lives.
    pub fn serialize_semantic_ranked_ref<S: serde::Serializer>(
        result: &NativeSemanticResult,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_variant("NativeIndexResponse", 18, "SemanticRanked", result)
    }

    /// Serialize the canonical `TextRanked` variant from a protected borrowed
    /// result. Resource custody stays in the runtime owner, outside the DTO.
    pub fn serialize_text_ranked_ref<S: serde::Serializer>(
        result: &NativeTextResult,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_variant("NativeIndexResponse", 17, "TextRanked", result)
    }

    /// Borrow the optional preview result through synchronous wire emission.
    pub fn serialize_text_preview_ranked_ref<S: serde::Serializer>(
        result: &NativeTextPreviewResult,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_variant("NativeIndexResponse", 46, "TextPreviewRanked", result)
    }

    /// Serialize a canonical lookup while runtime-owned retained memory lives
    /// through the synchronous wire emission.
    pub fn serialize_projection_source_diff_ref<S: serde::Serializer>(
        result: &NativeProjectionSourceDiff,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_variant(
            "NativeIndexResponse",
            32,
            "ProjectionSourceDiff",
            result,
        )
    }

    pub fn serialize_source_owners_ref<S: serde::Serializer>(
        result: &NativeSourceOwnerLookup,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_variant("NativeIndexResponse", 22, "SourceOwners", result)
    }

    pub fn serialize_projection_owners_ref<S: serde::Serializer>(
        result: &NativeProjectionOwnerLookup,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_variant("NativeIndexResponse", 31, "ProjectionOwners", result)
    }

    /// Borrow a producer-scoped recovery page through the synchronous wire
    /// emission while the runtime retains the page's allocation custody.
    pub fn serialize_producer_source_owners_ref<S: serde::Serializer>(
        result: &NativeProducerSourcePage,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_variant(
            "NativeIndexResponse",
            23,
            "ProducerSourceOwners",
            result,
        )
    }
}

impl NativeIndexResponseEnvelope {
    /// The canonical envelope accepts a borrowed serialization owner without
    /// copying its payload or adding allocation fields to the wire.
    pub fn serialize_payload_ref<S: serde::Serializer, P: serde::Serialize>(
        request_id: u64,
        payload: &P,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct as _;
        let mut envelope = serializer.serialize_struct("NativeIndexResponseEnvelope", 2)?;
        envelope.serialize_field("request_id", &request_id)?;
        envelope.serialize_field("payload", payload)?;
        envelope.end()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeSemanticHit {
    pub owner: OwnerKey,
    pub vector_id: Vec<u8>,
    pub score: FiniteScore,
    pub chunk: Option<NativeSemanticChunk>,
}

/// Search traversal is independent of source coverage. Approximate traversal
/// cannot certify exhaustive recall even when no explicit cap was reached.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeSemanticTraversal {
    ExactExhausted,
    ExactCapped,
    Approximate { capped: bool },
}

impl NativeSemanticTraversal {
    #[must_use]
    pub fn certifies_exhaustive(self, coverage: &CoverageBinding, skipped_stale: u32) -> bool {
        matches!(self, Self::ExactExhausted)
            && matches!(coverage.status, crate::index::CoverageStatus::Complete)
            && coverage.covered == Some(coverage.desired)
            && skipped_stale == 0
    }
}

quanta_index_contract_base::native_serde_enum!(NativeSemanticTraversal { units { ExactExhausted = 0, ExactCapped = 1 } newtypes { } records { Approximate = 2 { capped: bool } } });

/// Ranked semantic result bound to the selected view and its full async
/// coverage identity. Complete coverage may still have a capped scan.
///
/// Hits are ordered by descending score (`total_cmp`), then ascending owner,
/// then ascending vector ID. Multiple vectors may belong to one owner.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeSemanticResult {
    pub view: ViewRef,
    pub instance: IndexInstanceId,
    pub coverage: CoverageBinding,
    pub traversal: NativeSemanticTraversal,
    pub exhaustive: bool,
    pub scanned_owners: u32,
    pub skipped_stale: u32,
    pub hits: Vec<NativeSemanticHit>,
}

// Closed manual codecs preserve the named JSON/CBOR representation.
quanta_index_contract_base::native_serde_struct!(NativeInitialHistoryCutV1 {
    instance: IndexInstanceId,
    cut: HistorySourceCutV1
});
quanta_index_contract_base::native_serde_struct!(NativeInitialHistoryCutV2 {
    ingress: IngressRef,
    expected_view: ViewRef,
    input: ObjectRef,
    profile: ObjectRef,
    instance: IndexInstanceId,
    cut: HistorySourceCutV1
});
quanta_index_contract_base::native_serde_struct!(NativePendingSourceCutV1 {
    attempt: crate::index::AttemptRef,
    immutable_request: ObjectRef,
    expected_view: ViewRef,
    expected_source: SourceCut,
    next_source: SourceCut
});
quanta_index_contract_base::native_serde_struct!(SourceStageHistoryRefsV1 {
    profile: ObjectRef,
    root: ObjectRef
});
quanta_index_contract_base::native_serde_struct!(SourceStageReplayContextV1 {
    correlation: Digest,
    history: Option<SourceStageHistoryRefsV1>
});
quanta_index_contract_base::native_serde_struct!(SourceStageReplayReceiptV1 {
    ingress: IngressRef,
    owners: OwnerMutationSet,
    context: SourceStageReplayContextV1
});
quanta_index_contract_base::native_serde_struct!(NativeSealedDslSubmitV1 {
    replay: NativeDslReplayV1,
    ingress: IngressRef,
    request_ref: ObjectRef
});
quanta_index_contract_base::native_serde_struct!(NativeIndexRequestEnvelope {
    request_id: u64,
    payload: NativeIndexRequest
});
quanta_index_contract_base::native_serde_struct!(NativeIndexResponseEnvelope {
    request_id: u64,
    payload: NativeIndexResponse
});
quanta_index_contract_base::native_serde_newtype!(NativeInteractionPublisherId, [u8; 32]);
quanta_index_contract_base::native_serde_enum!(NativeEffortPreference { units { Fast = 0, Deep = 1, Auto = 2 } newtypes { } records { } });
quanta_index_contract_base::native_serde_enum!(NativeEffortReason { units { ExplicitFast = 0, ExplicitDeep = 1, RequiredProgress = 2, StableRefinement = 3, Pressure = 4, UnknownTelemetry = 5, Dwell = 6, NoOpportunity = 7, ResourceDenied = 8, TransitionCapped = 9, ProviderUnavailable = 10, AwaitRequired = 11, AwaitOptional = 12 } newtypes { } records { } });
quanta_index_contract_base::native_serde_struct!(NativeEffortDone {
    corpus: Option<NativeOverlayCorpusStamp>,
    view: ViewRef,
    reason: NativeEffortReason,
    deep_delivered: bool
});
quanta_index_contract_base::native_serde_struct!(NativeRootScopedViewV1 {
    view: CatalogView,
    root_nonce: Digest,
    root_device: u64,
    root_inode: u64
});
quanta_index_contract_base::native_serde_struct!(NativeRepoMapGraphDescriptorV1 {
    kind: IndexKind,
    schema: SchemaId,
    format: StorageFormatId
});
quanta_index_contract_base::native_serde_struct!(NativeCandidateInstallationV1 {
    config_sha256: Digest,
    root_nonce: Digest,
    root_device: u64,
    root_inode: u64
});
quanta_index_contract_base::native_serde_struct!(NativeRepoMapGraphInstallationV1 {
    root: NativeRootScopedViewV1,
    config_sha256: Digest,
    descriptor: NativeRepoMapGraphDescriptorV1
});
quanta_index_contract_base::native_serde_enum!(NativeIndexRequest { units { ObserveCandidateInstallationV1 = 68 } newtypes { ReadSealedDslV1 = 81 => NativeDslReplayV1, SubmitSealedDslV1 = 80 => NativeSealedDslSubmitV1, Submit = 6 => UpdateRequest, Resume = 7 => OperationKey, ReplayDslV1 = 65 => NativeDslReplayV1, ReadView = 8 => ViewSelection, Status = 9 => OperationKey, PublishedViewMetadata = 41 => OperationKey, OperationRequestIdentityV1 = 76 => OperationKey, ObserveRootView = 42 => ViewSelection, WorkStatus = 13 => WorkIntent, BeginInput = 14 => OperationKey, DiscardInput = 17 => IngressRef, Overlay = 31 => NativeOverlayRequest, Stub = 33 => NativeStubRequest, BindOverlaySave = 34 => NativeOverlaySaveIntent, CompleteOverlaySave = 35 => NativeOverlaySaveReceipt, SearchOverlayText = 36 => NativeOverlayTextQuery, ReadSession = 40 => NativeReadSessionRequest, TextMatches = 82 => NativeTextMatchesRequest } records { ReadPublishedSourceSealV1 = 87 { operation: OperationKey, immutable_request: ObjectRef }, ReadPublishedSourceHistoryV1 = 88 { operation: OperationKey, immutable_request: ObjectRef }, SealStagedDslRequestV1 = 79 { ingress: IngressRef, request: UpdateRequest }, SubmitStagedSourceV1 = 78 { request: UpdateRequest, receipt: SourceStageReplayReceiptV1 }, CreateWorkspace = 0 { workspace: WorkspaceKey, epoch: u64 }, StageSource = 1 { ingress: IngressRef, path: String, bytes: Vec<u8>, text: SourceTextAdmission }, StageProfile = 2 { ingress: IngressRef, profile: IndexProfile }, StageProjectionOutput = 3 { ingress: IngressRef, bytes: Vec<u8>, children: NativeProjectionOutputChildren }, SealCandidateWithSourceRoutes = 46 { primary: OperationKey, ingress: IngressRef, routes: ObjectRef }, SealCandidateWithSourceRoutesAndRetiredPolicyV1 = 74 { primary: OperationKey, ingress: IngressRef, routes: ObjectRef, retired_policy: RetiredProjectionPolicyRefV1 }, SealCandidateWithRetiredPolicyOnlyV1 = 75 { primary: OperationKey, ingress: IngressRef, retired_policy: RetiredProjectionPolicyRefV1 }, ResolveProtectedSourceHead = 47 { repo_id: RepoId, revision_id: RevisionId }, ResolveProtectedSourceViewV1 = 83 { repo_id: RepoId, revision_id: RevisionId, view: ViewRef }, StageImmutableObject = 45 { ingress: IngressRef, bytes: NativeImmutableObjectPayloadV1, children: NativeImmutableObjectChildrenV1 }, StageProjectionOwner = 4 { ingress: IngressRef, contribution: ProjectionOwnerContribution }, StageProjectionCertificate = 5 { ingress: IngressRef, certificate: ProjectionCertificate }, StagePrivateSourceProjectionV1 = 85 { attempt: crate::index::AttemptRef, immutable_request: ObjectRef, input: NativePrivateSourceProjectionStageV1 }, PreparePendingSourceCutV1 = 86 { attempt: crate::index::AttemptRef, immutable_request: ObjectRef, expected_view: ViewRef, expected_source: SourceCut }, ReadyWork = 10 { workspace: WorkspaceKey, epoch: u64, limit: u32 }, ClaimWork = 11 { intent: WorkIntent, lease_millis: u64 }, RenewWork = 12 { claim: WorkClaim, lease_millis: u64 }, StageMutationPage = 15 { ingress: IngressRef, base: MapRoot, mutations: Vec<OwnerMutation> }, SealMutations = 16 { ingress: IngressRef, root: MapRoot, count: u64 }, SealMutationsForReplayV1 = 69 { ingress: IngressRef, root: MapRoot, count: u64, context: SourceStageReplayContextV1 }, ReadSealedMutationsForReplayV1 = 70 { operation: OperationKey, correlation: Digest }, ReopenInputWithRootForSourceStageV1 = 71 { operation: OperationKey, root: ObjectRef }, PreviewInitialHistoryCutV1 = 77 { ingress: IngressRef, expected_view: ViewRef, input: ObjectRef, profile: ObjectRef }, PreviewInitialHistoryCutV2 = 84 { ingress: IngressRef, expected_view: ViewRef, input: ObjectRef, profile: ObjectRef }, SearchLiteral = 18 { selection: ViewSelection, instance: IndexInstanceId, literal: Vec<u8>, after: Option<Vec<u8>>, limit: u32 }, QueryPaths = 19 { selection: ViewSelection, instance: IndexInstanceId, prefix: String, after: Option<String>, limit: u32 }, QueryRepositoryPaths = 44 { selection: ViewSelection, instance: IndexInstanceId, prefix: String, after: Option<NativeRepositoryPathCursor>, limit: u32 }, StageSources = 20 { ingress: IngressRef, inputs: Vec<SourceInput> }, StageRepositorySources = 43 { ingress: IngressRef, repository: crate::RepoId, inputs: Vec<SourceInput> }, SearchText = 21 { selection: ViewSelection, instance: IndexInstanceId, query: TextQueryRequest }, SearchTextPreview = 51 { selection: ViewSelection, instance: IndexInstanceId, query: TextQueryRequest }, SearchSemantic = 22 { selection: ViewSelection, instance: IndexInstanceId, query: SemanticQueryRequest }, QueryEffortStream = 23 { overlay: Option<NativeOverlayEffortContext>, selection: ViewSelection, text_instance: IndexInstanceId, semantic_instance: IndexInstanceId, text_query: TextQueryRequest, semantic_query: SemanticQueryRequest, preference: NativeEffortPreference }, InteractionBegin = 24 { window_millis: u64 }, InteractionActivity = 25 { publisher: NativeInteractionPublisherId, sequence: u64 }, InteractionRenew = 26 { publisher: NativeInteractionPublisherId, sequence: u64 }, InteractionEnd = 27 { publisher: NativeInteractionPublisherId, sequence: u64 }, LookupSourceOwners = 28 { selection: ViewSelection, owners: NativeSourceOwnerKeys }, ListProducerSourceOwners = 29 { selection: ViewSelection, producer: ProducerId, after: Option<StableOwnerId>, limit: u32 }, ReadProjection = 30 { selection: ViewSelection, projection: ProjectionId }, LookupProjectionOwners = 38 { selection: ViewSelection, projection: ProjectionId, owners: NativeSourceOwnerKeys }, ListProducerProjectionOwnersV1 = 73 { view: ViewRef, projection: ProjectionId, producer: ProducerId, after: Option<StableOwnerId>, limit: u32 }, DiffProjectionSourceOwners = 39 { selection: ViewSelection, projection: ProjectionId, producer: ProducerId, after: Option<StableOwnerId>, limit: u32 }, QueryGraph = 32 { selection: ViewSelection, instance: IndexInstanceId, query: NativeGraphQuery }, } });
quanta_index_contract_base::native_serde_enum!(NativeIndexResponse { units { } newtypes { Created = 0 => ViewRef, Staged = 1 => ObjectRef, Submitted = 2 => OperationReply<SubmitOutcome>, View = 3 => CatalogView, Status = 4 => OperationReply<OperationStatus>, ReadyWork = 5 => Vec<WorkIntent>, Claimed = 6 => WorkClaim, Renewed = 7 => WorkClaim, WorkStatus = 8 => WorkStatus, Error = 9 => NativeIndexWireError, InputOpened = 10 => IngressRef, MutationPageStaged = 11 => MapRoot, MutationsStaged = 12 => OwnerMutationSet, MutationsSealedForReplayV1 = 69 => SourceStageReplayReceiptV1, SealedMutationsForReplayV1 = 70 => Option<SourceStageReplayReceiptV1>, SealedDslRequestV1 = 81 => Option<NativeSealedDslSubmitV1>, InputDiscarded = 13 => IngressRef, LiteralPage = 14 => NativeLiteralPage, PathPage = 15 => NativePathPage, RepositoryPathPage = 42 => NativeRepositoryPathPage, StagedSources = 16 => Vec<ObjectRef>, TextRanked = 17 => NativeTextResult, TextPreviewRanked = 46 => NativeTextPreviewResult, TextPathRankedV1 = 47 => NativeTextPathResultV1, TextPathPageV1 = 48 => NativeTextPathPageV1, SemanticRanked = 18 => NativeSemanticResult, EffortDone = 19 => NativeEffortDone, InteractionBegun = 20 => NativeInteractionPublisherId, InteractionAccepted = 21 => NativeInteractionPublisherId, SourceOwners = 22 => NativeSourceOwnerLookup, ProducerSourceOwners = 23 => NativeProducerSourcePage, Projection = 24 => NativeProjectionRead, Overlay = 25 => NativeOverlayReply, Graph = 26 => NativeGraphResult, Stub = 27 => NativeStubReply, OverlayTextRanked = 28 => NativeOverlayTextResult, OverlaySemanticRanked = 29 => NativeOverlaySemanticResult, ProjectionOwners = 31 => NativeProjectionOwnerLookup, ProducerProjectionOwnersV1 = 72 => NativeProducerProjectionOwnerPageV1, ProjectionSourceDiff = 32 => NativeProjectionSourceDiff, ReadSession = 33 => NativeReadSessionReply, HybridFileRanked = 34 => NativeHybridFileResult, TextRankedPage = 35 => NativeTextPage, ReadSessionProfile = 36 => NativeReadSessionProfile, PublishedViewMetadata = 37 => OperationReply<CatalogView>, OperationRequestIdentityV1 = 76 => OperationReply<ImmutableOperation>, RootScopedView = 38 => NativeRootScopedViewV1, CandidateInstallationV1 = 67 => NativeCandidateInstallationV1, HistoryPage = 39 => NativeHistoryPage, HistoryCut = 40 => NativeReadSessionHistoryCutV1, InitialHistoryCutV1 = 77 => NativeInitialHistoryCutV1, InitialHistoryCutV2 = 83 => NativeInitialHistoryCutV2, PendingSourceCutV1 = 84 => NativePendingSourceCutV1, PublishedSourceSealV1 = 87 => NativePublishedSourceSealV1, PublishedSourceHistoryV1 = 88 => NativePublishedSourceHistoryV1, HistoryGeneration = 41 => NativeReadSessionHistoryGenerationV1, DslPageV1 = 64 => NativeDslPageV1, DslRuntimeCatalogPageV1 = 78 => NativeDslRuntimeCatalogPageV1, DslStructuralChunksPageV1 = 79 => NativeDslStructuralChunksPageV1, DslStructuralChunksPageV2 = 89 => NativeDslStructuralChunksPageV2, TextMatchPage = 82 => NativeTextMatchPage } records {  } });
quanta_index_contract_base::native_serde_struct!(NativeProjectionRead { view: ViewRef, binding: Option<ProjectionBinding> });
quanta_index_contract_base::native_serde_struct!(NativeProjectionOwnerBinding { owner: OwnerKey, contribution: Option<ObjectRef> });
quanta_index_contract_base::native_serde_struct!(NativeProjectionOwnerLookup { view: ViewRef, projection: ProjectionId, binding: Option<ProjectionBinding>, rows: NativeProjectionOwnerRows });
quanta_index_contract_base::native_serde_struct!(NativeSourceOwnerBinding { owner: OwnerKey, source: Option<ObjectRef> });
quanta_index_contract_base::native_serde_struct!(NativeProducerSourceOwner {
    owner: OwnerKey,
    source: ObjectRef
});
quanta_index_contract_base::native_serde_struct!(NativeProducerSourcePageWire {
    view: ViewRef,
    source: SourceCut,
    producer: ProducerId,
    source_epoch: Option<u64>,
    rows: NativeProducerSourceRows,
    has_more: bool
});
quanta_index_contract_base::native_serde_struct!(NativeSourceOwnerLookup {
    view: ViewRef,
    source: SourceCut,
    rows: NativeSourceOwnerRows
});
quanta_index_contract_base::native_serde_enum!(NativeIndexErrorCode { units { Denied = 0, InvalidInput = 1, Conflict = 2, DigestConflict = 3, FenceLost = 4, ResourceLimited = 5, Cancelled = 6, SnapshotUnavailable = 7, CorruptObject = 8, BackendViolation = 9, Storage = 10, RebuildRequired = 11, MaintenanceRequired = 12, Overloaded = 13, ResponseTooLarge = 14, CapabilityUnavailable = 15, FocusSubjectNotFound = 16, ProcessRssCeilingExceeded = 17 } newtypes {  } records {  } });
quanta_index_contract_base::native_serde_struct!(NativeIndexWireError {
    code: NativeIndexErrorCode,
    message: String
});
quanta_index_contract_base::native_serde_struct!(NativeLiteralHit {
    owner: OwnerKey,
    record: SourceRecord
});
quanta_index_contract_base::native_serde_struct!(NativeLiteralPage { view: ViewRef, hits: Vec<NativeLiteralHit>, after: Option<Vec<u8>>, has_more: bool });
quanta_index_contract_base::native_serde_struct!(NativeFilePathEntry {
    owner: OwnerKey,
    path: String,
    source: ObjectRef,
    bytes: ObjectRef,
    byte_len: u64
});
quanta_index_contract_base::native_serde_struct!(NativePathPage { view: ViewRef, entries: Vec<NativeFilePathEntry>, has_more: bool });
quanta_index_contract_base::native_serde_struct!(NativeRepositoryPathCursor { view: ViewRef, instance: IndexInstanceId, prefix: String, path: String, repository: Option<crate::RepoId> });
quanta_index_contract_base::native_serde_struct!(NativeRepositoryPathEntry { repository: Option<crate::RepoId>, file: NativeFilePathEntry });
quanta_index_contract_base::native_serde_struct!(NativeRepositoryPathPage { view: ViewRef, entries: Vec<NativeRepositoryPathEntry>, has_more: bool, next_after: Option<NativeRepositoryPathCursor> });
quanta_index_contract_base::native_serde_enum!(NativeTextCoverage { units { CoreRequired = 0 } newtypes { } records { } });
quanta_index_contract_base::native_serde_struct!(NativeTextHit {
    owner: OwnerKey,
    source: ObjectRef,
    path: String,
    score: FiniteScore
});
quanta_index_contract_base::native_serde_struct!(NativeTextResult { view: ViewRef, instance: IndexInstanceId, coverage: NativeTextCoverage, artifact: ObjectRef, matched: u64, exhaustive: bool, hits: Vec<NativeTextHit> });
quanta_index_contract_base::native_serde_struct!(NativeSemanticHit { owner: OwnerKey, vector_id: Vec<u8>, score: FiniteScore, chunk: Option<NativeSemanticChunk> });
quanta_index_contract_base::native_serde_struct!(NativeSemanticResult { view: ViewRef, instance: IndexInstanceId, coverage: CoverageBinding, traversal: NativeSemanticTraversal, exhaustive: bool, scanned_owners: u32, skipped_stale: u32, hits: Vec<NativeSemanticHit> });

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        FiniteScore, QueryConstraintSetV1, SemanticQueryRequest, TextQueryRequest, TextQuerySyntax,
        index::{
            CollectionId, CoverageBinding, CoverageStatus, Digest, InputBinding, ProducerId,
            SchemaId, SlotId, StableOwnerId, StreamId, TenantId, WorktreeId,
        },
    };

    #[test]
    fn private_source_projection_wire_retains_pending_and_rejects_injected_source_ref()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::index::{AttemptId, AttemptRef};
        let source = SourceCut {
            owners: MapRoot(None),
            paths: MapRoot(None),
            frontiers: MapRoot(None),
        };
        let producer = ProducerId([6; 16]);
        let attempt = AttemptRef {
            operation: OperationKey {
                workspace: WorkspaceKey {
                    tenant: TenantId([1; 16]),
                    collection: CollectionId([2; 16]),
                    worktree: WorktreeId([3; 16]),
                    slot: SlotId([4; 16]),
                },
                epoch: 5,
                producer,
                stream: StreamId([7; 16]),
                stream_epoch: 8,
                sequence: 9,
            },
            attempt: AttemptId([10; 16]),
            fence: 11,
        };
        let request = NativeIndexRequest::StagePrivateSourceProjectionV1 {
            attempt,
            immutable_request: ObjectRef(Digest([12; 32])),
            input: NativePrivateSourceProjectionStageV1::Owner {
                target_source: source,
                projection: ProjectionId([13; 16]),
                producer,
                owner: OwnerKey {
                    producer,
                    stable_id: StableOwnerId([14; 16]),
                },
                source_owner: Some(OwnerKey {
                    producer,
                    stable_id: StableOwnerId([15; 16]),
                }),
                dependency_stamp: Digest([16; 32]),
                output: ObjectRef(Digest([17; 32])),
            },
        };
        let wire = serde_json::to_value(&request)?;
        assert_eq!(
            serde_json::from_value::<NativeIndexRequest>(wire.clone())?,
            request
        );
        let mut cbor = Vec::new();
        ciborium::ser::into_writer(&request, &mut cbor)?;
        assert_eq!(
            ciborium::de::from_reader::<NativeIndexRequest, _>(cbor.as_slice())?,
            request
        );
        let mut forged = wire;
        // The caller names a source owner. Only Q may resolve its Source ref
        // against the exact private cut beneath this Pending.
        forged["StagePrivateSourceProjectionV1"]["input"]["Owner"]["source"] =
            serde_json::to_value(ObjectRef(Digest([18; 32])))?;
        assert!(serde_json::from_value::<NativeIndexRequest>(forged).is_err());
        Ok(())
    }

    #[test]
    fn initial_history_preview_v2_echo_has_distinct_closed_wire()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::index::{AuxiliaryGenerationKeyV1, HistorySourceCutV1};
        use crate::{AuxEpochV1, ManifestGeneration, RepoId, RevisionId};

        let view = ViewRef {
            workspace: WorkspaceKey {
                tenant: TenantId([1; 16]),
                collection: CollectionId([2; 16]),
                worktree: WorktreeId([3; 16]),
                slot: SlotId([4; 16]),
            },
            epoch: 5,
            sequence: 7,
            digest: Digest([6; 32]),
        };
        let ingress = IngressRef {
            operation: OperationKey {
                workspace: view.workspace,
                epoch: view.epoch,
                producer: ProducerId([7; 16]),
                stream: StreamId([8; 16]),
                stream_epoch: 1,
                sequence: 9,
            },
            fence: 10,
        };
        let input = ObjectRef(Digest([11; 32]));
        let profile = ObjectRef(Digest([12; 32]));
        let request = NativeIndexRequest::PreviewInitialHistoryCutV2 {
            ingress,
            expected_view: view,
            input,
            profile,
        };
        let cut = HistorySourceCutV1 {
            generation: AuxiliaryGenerationKeyV1 {
                repo_id: RepoId::new("repo")?,
                revision_id: RevisionId::new("revision")?,
                generation: ManifestGeneration::new(1),
            },
            durable_epoch: AuxEpochV1::new(1),
            snapshot_digest: Digest([13; 32]),
            replay_start: Digest([14; 32]),
        };
        let legacy = NativeIndexResponse::InitialHistoryCutV1(NativeInitialHistoryCutV1 {
            instance: IndexInstanceId([15; 16]),
            cut: cut.clone(),
        });
        let bound = NativeIndexResponse::InitialHistoryCutV2(NativeInitialHistoryCutV2 {
            ingress,
            expected_view: view,
            input,
            profile,
            instance: IndexInstanceId([15; 16]),
            cut,
        });
        assert_eq!(
            serde_json::to_value(&legacy)?["InitialHistoryCutV1"]
                .as_object()
                .ok_or("legacy preview must be a record")?
                .len(),
            2,
        );
        assert_eq!(
            serde_json::to_value(&bound)?["InitialHistoryCutV2"]
                .as_object()
                .ok_or("bound preview must be a record")?
                .len(),
            6,
        );
        let request_json = serde_json::to_vec(&request)?;
        assert_eq!(
            serde_json::from_slice::<NativeIndexRequest>(&request_json)?,
            request
        );
        let mut request_cbor = Vec::new();
        ciborium::ser::into_writer(&request, &mut request_cbor)?;
        assert_eq!(
            ciborium::de::from_reader::<NativeIndexRequest, _>(request_cbor.as_slice())?,
            request
        );
        let mut missing_input = serde_json::to_value(&request)?;
        let request_fields = missing_input["PreviewInitialHistoryCutV2"]
            .as_object_mut()
            .ok_or("bound preview request must be a record")?;
        assert!(request_fields.remove("input").is_some());
        assert!(serde_json::from_value::<NativeIndexRequest>(missing_input).is_err());

        let mut extra_field = serde_json::to_value(&bound)?;
        extra_field["InitialHistoryCutV2"]["unexpected"] = serde_json::Value::Bool(true);
        assert!(serde_json::from_value::<NativeIndexResponse>(extra_field.clone()).is_err());
        let mut extra_field_cbor = Vec::new();
        ciborium::ser::into_writer(&extra_field, &mut extra_field_cbor)?;
        assert!(
            ciborium::de::from_reader::<NativeIndexResponse, _>(extra_field_cbor.as_slice())
                .is_err()
        );
        for response in [legacy, bound] {
            let json = serde_json::to_vec(&response)?;
            assert_eq!(
                serde_json::from_slice::<NativeIndexResponse>(&json)?,
                response
            );
            let mut wire = Vec::new();
            ciborium::ser::into_writer(&response, &mut wire)?;
            assert_eq!(
                ciborium::de::from_reader::<NativeIndexResponse, _>(wire.as_slice())?,
                response
            );
        }
        Ok(())
    }

    macro_rules! check {
        ($condition:expr $(,)?) => {
            if !$condition {
                return Err(format!("condition failed: {}", stringify!($condition)).into());
            }
        };
    }

    macro_rules! check_eq {
        ($left:expr, $right:expr $(,)?) => {{
            let left = &$left;
            let right = &$right;
            if left != right {
                return Err(format!(
                    "values differ: {} and {}",
                    stringify!($left),
                    stringify!($right)
                )
                .into());
            }
        }};
    }

    macro_rules! check_ne {
        ($left:expr, $right:expr $(,)?) => {{
            let left = &$left;
            let right = &$right;
            if left == right {
                return Err(format!(
                    "values unexpectedly equal: {} and {}",
                    stringify!($left),
                    stringify!($right)
                )
                .into());
            }
        }};
    }

    struct OldRepoMapQueryWire<'a> {
        selection: &'a ViewSelection,
        instance: IndexInstanceId,
        query: &'a NativeRepoMapQuery,
    }

    impl serde::Serialize for OldRepoMapQueryWire<'_> {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            use serde::ser::SerializeStructVariant as _;
            // HEAD's previous NativeIndexRequest discriminant and field order.
            let mut variant =
                serializer.serialize_struct_variant("NativeIndexRequest", 37, "QueryRepoMap", 3)?;
            variant.serialize_field("selection", self.selection)?;
            variant.serialize_field("instance", &self.instance)?;
            variant.serialize_field("query", self.query)?;
            variant.end()
        }
    }

    #[test]
    fn old_encoder_repomap_query_frame_is_unknown_to_new_native_decoder()
    -> Result<(), Box<dyn std::error::Error>> {
        let selection = ViewSelection::Latest {
            workspace: WorkspaceKey {
                tenant: TenantId([1; 16]),
                collection: CollectionId([2; 16]),
                worktree: WorktreeId([3; 16]),
                slot: SlotId([4; 16]),
            },
            epoch: 1,
        };
        let query = NativeRepoMapQuery {
            query_text: "old rank".to_string(),
            focus_subjects: Vec::new(),
            top_k: 5,
            token_budget: 1024,
        };
        let old = OldRepoMapQueryWire {
            selection: &selection,
            instance: IndexInstanceId([5; 16]),
            query: &query,
        };
        let json = serde_json::to_vec(&old)?;
        let error = serde_json::from_slice::<NativeIndexRequest>(&json)
            .expect_err("old encoder request must be unknown");
        check!(error.to_string().contains("unknown field"));
        let mut cbor = Vec::new();
        ciborium::ser::into_writer(&old, &mut cbor)?;
        let error = ciborium::de::from_reader::<NativeIndexRequest, _>(cbor.as_slice())
            .expect_err("old encoder CBOR request must be unknown");
        check!(error.to_string().contains("unknown field"));
        Ok(())
    }

    #[test]
    fn retired_repomap_native_tags_are_rejected_before_payload_decode()
    -> Result<(), Box<dyn std::error::Error>> {
        for tag in [
            "ObserveRepoMapGraphInstallationV1",
            "ObserveRepoMapEventFrontierV1",
            "ResolveProtectedRepoMapHead",
            "ReadImportedRepoMapMember",
            "ReadRepoMapPriorFileV1",
            "QueryRepoMap",
            "QueryImportedRepoMap",
        ] {
            let old = serde_json::json!({(tag): {}});
            let error = serde_json::from_value::<NativeIndexRequest>(old.clone())
                .expect_err("retired request tag must be unknown");
            check!(error.to_string().contains("unknown field"));
            let mut cbor = Vec::new();
            ciborium::ser::into_writer(&old, &mut cbor)?;
            let error = ciborium::de::from_reader::<NativeIndexRequest, _>(cbor.as_slice())
                .expect_err("retired CBOR request tag must be unknown");
            check!(error.to_string().contains("unknown field"));
        }
        for tag in [
            "RepoMapGraphInstallationV1",
            "RepoMapEventFrontierV1",
            "ProtectedRepoMapHead",
            "ImportedRepoMapMember",
            "RepoMapPriorFileV1",
            "RepoMapRanked",
            "ImportedRepoMap",
        ] {
            let old = serde_json::json!({(tag): {}});
            let error = serde_json::from_value::<NativeIndexResponse>(old.clone())
                .expect_err("retired response tag must be unknown");
            check!(error.to_string().contains("unknown field"));
            let mut cbor = Vec::new();
            ciborium::ser::into_writer(&old, &mut cbor)?;
            let error = ciborium::de::from_reader::<NativeIndexResponse, _>(cbor.as_slice())
                .expect_err("retired CBOR response tag must be unknown");
            check!(error.to_string().contains("unknown field"));
        }
        Ok(())
    }

    struct BorrowedStagedSources<'a>(&'a [ObjectRef]);

    impl serde::Serialize for BorrowedStagedSources<'_> {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            NativeIndexResponse::serialize_staged_sources_ref(self.0, serializer)
        }
    }

    #[test]
    fn borrowed_staged_source_references_preserve_json_and_cbor_wire()
    -> Result<(), Box<dyn std::error::Error>> {
        let references = vec![ObjectRef(Digest([4; 32])), ObjectRef(Digest([5; 32]))];
        let borrowed = BorrowedStagedSources(&references);
        let canonical = NativeIndexResponse::StagedSources(references.clone());
        let json = serde_json::to_vec(&borrowed)?;
        check_eq!(json, serde_json::to_vec(&canonical)?);
        check_eq!(
            serde_json::from_slice::<NativeIndexResponse>(&json)?,
            canonical
        );
        let mut cbor = Vec::new();
        ciborium::ser::into_writer(&canonical, &mut cbor)?;
        let mut borrowed_cbor = Vec::new();
        ciborium::ser::into_writer(&borrowed, &mut borrowed_cbor)?;
        check_eq!(borrowed_cbor, cbor);
        check_eq!(
            ciborium::de::from_reader::<NativeIndexResponse, _>(borrowed_cbor.as_slice())?,
            canonical
        );
        Ok(())
    }

    fn source_lookup_owner(stable: u8) -> OwnerKey {
        OwnerKey {
            producer: ProducerId([3; 16]),
            stable_id: StableOwnerId([stable; 16]),
        }
    }

    struct BorrowedSourceOwners<'a>(&'a NativeSourceOwnerLookup);

    impl serde::Serialize for BorrowedSourceOwners<'_> {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            NativeIndexResponse::serialize_source_owners_ref(self.0, serializer)
        }
    }

    struct BorrowedProjectionOwners<'a>(&'a NativeProjectionOwnerLookup);

    impl serde::Serialize for BorrowedProjectionOwners<'_> {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            NativeIndexResponse::serialize_projection_owners_ref(self.0, serializer)
        }
    }

    #[test]
    fn projection_owner_lookup_wire_is_bounded_and_keeps_contribution_distinct()
    -> Result<(), Box<dyn std::error::Error>> {
        let view = ViewRef {
            workspace: WorkspaceKey {
                tenant: TenantId([1; 16]),
                collection: CollectionId([2; 16]),
                worktree: WorktreeId([3; 16]),
                slot: SlotId([4; 16]),
            },
            epoch: 7,
            sequence: 9,
            digest: Digest([8; 32]),
        };
        let projection = ProjectionId([5; 16]);
        let owner = source_lookup_owner(1);
        let contribution = ObjectRef(Digest([6; 32]));
        let request = NativeIndexRequest::LookupProjectionOwners {
            selection: ViewSelection::Exact(view),
            projection,
            owners: NativeSourceOwnerKeys::new(vec![owner])?,
        };
        let request_wire = serde_json::to_vec(&request)?;
        check_eq!(
            serde_json::from_slice::<NativeIndexRequest>(&request_wire)?,
            request
        );
        let lookup = NativeProjectionOwnerLookup {
            view,
            projection,
            binding: Some(ProjectionBinding {
                projection,
                producer: owner.producer,
                owners: MapRoot(Some(ObjectRef(Digest([10; 32])))),
                source: SourceCut {
                    owners: MapRoot(None),
                    paths: MapRoot(None),
                    frontiers: MapRoot(None),
                },
                schema: crate::index::SchemaId([11; 16]),
                producer_policy: Digest([12; 32]),
                dependency_context: Digest([13; 32]),
                certificate: ObjectRef(Digest([14; 32])),
            }),
            rows: NativeProjectionOwnerRows::new(vec![NativeProjectionOwnerBinding {
                owner,
                contribution: Some(contribution),
            }])?,
        };
        let canonical = NativeIndexResponse::ProjectionOwners(lookup.clone());
        let json = serde_json::to_vec(&BorrowedProjectionOwners(&lookup))?;
        check_eq!(json, serde_json::to_vec(&canonical)?);
        check_eq!(
            serde_json::from_slice::<NativeIndexResponse>(&json)?,
            canonical
        );
        let mut borrowed_cbor = Vec::new();
        ciborium::ser::into_writer(&BorrowedProjectionOwners(&lookup), &mut borrowed_cbor)?;
        let mut canonical_cbor = Vec::new();
        ciborium::ser::into_writer(&canonical, &mut canonical_cbor)?;
        check_eq!(borrowed_cbor, canonical_cbor);
        check!(NativeProjectionOwnerRows::new(vec![]).is_err());
        check!(
            NativeProjectionOwnerRows::new(vec![
                NativeProjectionOwnerBinding {
                    owner,
                    contribution: None
                },
                NativeProjectionOwnerBinding {
                    owner,
                    contribution: None
                },
            ])
            .is_err()
        );
        check!(
            NativeProjectionOwnerRows::new(
                (0..=128)
                    .map(|id| NativeProjectionOwnerBinding {
                        owner: source_lookup_owner(id),
                        contribution: None,
                    })
                    .collect()
            )
            .is_err()
        );
        let invalid = serde_json::json!({"ProjectionOwners": {
            "view": view, "projection": projection, "binding": null,
            "rows": [{"owner": owner, "source": contribution}]
        }});
        check!(serde_json::from_value::<NativeIndexResponse>(invalid).is_err());
        Ok(())
    }

    struct BorrowedProducerSourceOwners<'a>(&'a NativeProducerSourcePage);

    impl serde::Serialize for BorrowedProducerSourceOwners<'_> {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            NativeIndexResponse::serialize_producer_source_owners_ref(self.0, serializer)
        }
    }

    #[test]
    fn source_owner_lookup_wire_is_bounded_ordered_and_roundtrips()
    -> Result<(), Box<dyn std::error::Error>> {
        let workspace = WorkspaceKey {
            tenant: TenantId([1; 16]),
            collection: CollectionId([2; 16]),
            worktree: WorktreeId([3; 16]),
            slot: SlotId([4; 16]),
        };
        let view = ViewRef {
            workspace,
            epoch: 7,
            sequence: 9,
            digest: Digest([8; 32]),
        };
        let owners =
            NativeSourceOwnerKeys::new(vec![source_lookup_owner(1), source_lookup_owner(2)])?;
        let request = NativeIndexRequest::LookupSourceOwners {
            selection: ViewSelection::Exact(view),
            owners,
        };
        let json = serde_json::to_value(&request)?;
        check_eq!(serde_json::from_value::<NativeIndexRequest>(json)?, request);
        let mut cbor = Vec::new();
        ciborium::ser::into_writer(&request, &mut cbor)?;
        check_eq!(
            ciborium::de::from_reader::<NativeIndexRequest, _>(cbor.as_slice())?,
            request
        );

        let source = SourceCut {
            owners: MapRoot(None),
            paths: MapRoot(None),
            frontiers: MapRoot(None),
        };
        let lookup = NativeSourceOwnerLookup {
            view,
            source,
            rows: NativeSourceOwnerRows::new(vec![
                NativeSourceOwnerBinding {
                    owner: source_lookup_owner(1),
                    source: Some(ObjectRef(Digest([5; 32]))),
                },
                NativeSourceOwnerBinding {
                    owner: source_lookup_owner(2),
                    source: None,
                },
            ])?,
        };
        let response = NativeIndexResponse::SourceOwners(lookup);
        let json = serde_json::to_value(&response)?;
        let NativeIndexResponse::SourceOwners(borrowed) = &response else {
            return Err("source-owner response variant changed".into());
        };
        check_eq!(serde_json::to_value(BorrowedSourceOwners(borrowed))?, json);
        check_eq!(
            serde_json::from_value::<NativeIndexResponse>(json)?,
            response
        );
        let mut cbor = Vec::new();
        ciborium::ser::into_writer(&response, &mut cbor)?;
        let mut borrowed_cbor = Vec::new();
        ciborium::ser::into_writer(&BorrowedSourceOwners(borrowed), &mut borrowed_cbor)?;
        check_eq!(borrowed_cbor, cbor);
        check_eq!(
            ciborium::de::from_reader::<NativeIndexResponse, _>(cbor.as_slice())?,
            response
        );

        check!(NativeSourceOwnerKeys::new(Vec::new()).is_err());
        check!(
            NativeSourceOwnerKeys::new(vec![source_lookup_owner(1), source_lookup_owner(1)])
                .is_err()
        );
        check!(
            NativeSourceOwnerKeys::new(vec![source_lookup_owner(2), source_lookup_owner(1)])
                .is_err()
        );
        check!(NativeSourceOwnerKeys::new((0..=128).map(source_lookup_owner).collect()).is_err());
        let boundary = NativeSourceOwnerKeys::new((0..128).map(source_lookup_owner).collect())?;
        let mut boundary_cbor = Vec::new();
        ciborium::ser::into_writer(&boundary, &mut boundary_cbor)?;
        check_eq!(
            ciborium::de::from_reader::<NativeSourceOwnerKeys, _>(boundary_cbor.as_slice())?,
            boundary
        );
        let mut malformed_extra = serde_json::to_string(boundary.as_slice())?;
        if malformed_extra.pop() != Some(']') {
            return Err("source-owner JSON sequence shape changed".into());
        }
        malformed_extra.push_str(", {\"nested\": [");
        let refusal = serde_json::from_str::<NativeSourceOwnerKeys>(&malformed_extra)
            .err()
            .ok_or("malformed 129th source owner was accepted")?;
        check!(refusal.to_string().contains("count exceeds 128"));
        for invalid in [
            Vec::new(),
            vec![source_lookup_owner(1), source_lookup_owner(1)],
            vec![source_lookup_owner(2), source_lookup_owner(1)],
            (0..=128).map(source_lookup_owner).collect(),
        ] {
            let json = serde_json::to_value(&invalid)?;
            check!(serde_json::from_value::<NativeSourceOwnerKeys>(json.clone()).is_err());
            let mut invalid_request = serde_json::to_value(&request)?;
            let fields = invalid_request
                .get_mut("LookupSourceOwners")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or("missing source-owner lookup request fields")?;
            let _previous = fields.insert("owners".into(), json);
            check!(serde_json::from_value::<NativeIndexRequest>(invalid_request).is_err());
            let mut cbor = Vec::new();
            ciborium::ser::into_writer(&invalid, &mut cbor)?;
            check!(ciborium::de::from_reader::<NativeSourceOwnerKeys, _>(cbor.as_slice()).is_err());
        }
        // The declared size is refused before allocating or decoding an item.
        check!(
            ciborium::de::from_reader::<NativeSourceOwnerKeys, _>(
                [0x9a, 0x00, 0x00, 0x10, 0x00].as_slice()
            )
            .is_err()
        );
        for invalid in [
            Vec::new(),
            vec![
                NativeSourceOwnerBinding {
                    owner: source_lookup_owner(1),
                    source: None,
                },
                NativeSourceOwnerBinding {
                    owner: source_lookup_owner(1),
                    source: None,
                },
            ],
            vec![
                NativeSourceOwnerBinding {
                    owner: source_lookup_owner(2),
                    source: None,
                },
                NativeSourceOwnerBinding {
                    owner: source_lookup_owner(1),
                    source: None,
                },
            ],
            (0..=128)
                .map(|stable| NativeSourceOwnerBinding {
                    owner: source_lookup_owner(stable),
                    source: None,
                })
                .collect(),
        ] {
            check!(NativeSourceOwnerRows::new(invalid.clone()).is_err());
            let json = serde_json::to_value(&invalid)?;
            check!(serde_json::from_value::<NativeSourceOwnerRows>(json).is_err());
            let mut cbor = Vec::new();
            ciborium::ser::into_writer(&invalid, &mut cbor)?;
            check!(ciborium::de::from_reader::<NativeSourceOwnerRows, _>(cbor.as_slice()).is_err());
        }
        Ok(())
    }

    #[test]
    fn producer_source_inventory_wire_is_closed_bounded_and_nonnullable()
    -> Result<(), Box<dyn std::error::Error>> {
        let view = ViewRef {
            workspace: WorkspaceKey {
                tenant: TenantId([1; 16]),
                collection: CollectionId([2; 16]),
                worktree: WorktreeId([3; 16]),
                slot: SlotId([4; 16]),
            },
            epoch: 7,
            sequence: 9,
            digest: Digest([8; 32]),
        };
        let producer = ProducerId([3; 16]);
        let request = NativeIndexRequest::ListProducerSourceOwners {
            selection: ViewSelection::Exact(view),
            producer,
            after: Some(StableOwnerId([1; 16])),
            limit: 128,
        };
        let request_json = serde_json::to_value(&request)?;
        check_eq!(
            serde_json::from_value::<NativeIndexRequest>(request_json.clone())?,
            request
        );
        let mut request_cbor = Vec::new();
        ciborium::ser::into_writer(&request, &mut request_cbor)?;
        check_eq!(
            ciborium::de::from_reader::<NativeIndexRequest, _>(request_cbor.as_slice())?,
            request
        );
        let mut unknown_request = request_json;
        let fields = unknown_request
            .get_mut("ListProducerSourceOwners")
            .and_then(serde_json::Value::as_object_mut)
            .ok_or("missing producer-source request fields")?;
        let _previous = fields.insert("undeclared".into(), serde_json::json!(true));
        check!(serde_json::from_value::<NativeIndexRequest>(unknown_request).is_err());

        let source = SourceCut {
            owners: MapRoot(None),
            paths: MapRoot(None),
            frontiers: MapRoot(None),
        };
        let row = |stable| NativeProducerSourceOwner {
            owner: source_lookup_owner(stable),
            source: ObjectRef(Digest([stable; 32])),
        };
        let page = NativeProducerSourcePage {
            view,
            source,
            producer,
            source_epoch: Some(13),
            rows: NativeProducerSourceRows::new(vec![row(2), row(3)])?,
            has_more: true,
        };
        check_eq!(page.next_after(), Some(StableOwnerId([3; 16])));
        let response = NativeIndexResponse::ProducerSourceOwners(page.clone());
        let response_json = serde_json::to_value(&response)?;
        let NativeIndexResponse::ProducerSourceOwners(borrowed) = &response else {
            return Err("producer-source response variant changed".into());
        };
        check_eq!(
            serde_json::to_value(BorrowedProducerSourceOwners(borrowed))?,
            response_json
        );
        check_eq!(
            serde_json::from_value::<NativeIndexResponse>(response_json.clone())?,
            response
        );
        let mut response_cbor = Vec::new();
        ciborium::ser::into_writer(&response, &mut response_cbor)?;
        let mut borrowed_cbor = Vec::new();
        ciborium::ser::into_writer(&BorrowedProducerSourceOwners(borrowed), &mut borrowed_cbor)?;
        check_eq!(borrowed_cbor, response_cbor);
        check_eq!(
            ciborium::de::from_reader::<NativeIndexResponse, _>(response_cbor.as_slice())?,
            response
        );

        let final_page = NativeProducerSourcePage {
            rows: NativeProducerSourceRows::new(Vec::new())?,
            has_more: false,
            ..page
        };
        check_eq!(final_page.next_after(), None);
        let final_response = NativeIndexResponse::ProducerSourceOwners(final_page);
        let final_json = serde_json::to_value(&final_response)?;
        check_eq!(
            serde_json::from_value::<NativeIndexResponse>(final_json.clone())?,
            final_response
        );
        let mut final_cbor = Vec::new();
        ciborium::ser::into_writer(&final_response, &mut final_cbor)?;
        check_eq!(
            ciborium::de::from_reader::<NativeIndexResponse, _>(final_cbor.as_slice())?,
            final_response
        );

        check!(NativeProducerSourceRows::new(vec![row(1), row(1)]).is_err());
        check!(NativeProducerSourceRows::new(vec![row(2), row(1)]).is_err());
        check!(NativeProducerSourceRows::new((0..=128).map(row).collect()).is_err());
        let boundary = NativeProducerSourceRows::new((0..128).map(row).collect())?;
        let mut boundary_cbor = Vec::new();
        ciborium::ser::into_writer(&boundary, &mut boundary_cbor)?;
        check_eq!(
            ciborium::de::from_reader::<NativeProducerSourceRows, _>(boundary_cbor.as_slice())?,
            boundary
        );
        let mut malformed_extra = serde_json::to_string(boundary.as_slice())?;
        if malformed_extra.pop() != Some(']') {
            return Err("producer-source JSON sequence shape changed".into());
        }
        malformed_extra.push_str(", {\"nested\": [");
        let refusal = serde_json::from_str::<NativeProducerSourceRows>(&malformed_extra)
            .err()
            .ok_or("malformed 129th producer source owner was accepted")?;
        check!(refusal.to_string().contains("count exceeds 128"));
        check!(
            ciborium::de::from_reader::<NativeProducerSourceRows, _>(
                [0x9a, 0x00, 0x00, 0x10, 0x00].as_slice()
            )
            .is_err()
        );
        for invalid_rows in [
            vec![row(1), row(1)],
            vec![row(2), row(1)],
            (0..=128).map(row).collect(),
        ] {
            let json = serde_json::to_value(&invalid_rows)?;
            check!(serde_json::from_value::<NativeProducerSourceRows>(json).is_err());
            let mut cbor = Vec::new();
            ciborium::ser::into_writer(&invalid_rows, &mut cbor)?;
            check!(
                ciborium::de::from_reader::<NativeProducerSourceRows, _>(cbor.as_slice()).is_err()
            );
        }
        for mut invalid in [response_json, final_json] {
            let fields = invalid
                .get_mut("ProducerSourceOwners")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or("missing producer-source response fields")?;
            let _previous = fields.insert("has_more".into(), serde_json::json!(true));
            if fields
                .get("rows")
                .and_then(serde_json::Value::as_array)
                .is_some_and(Vec::is_empty)
            {
                check!(serde_json::from_value::<NativeIndexResponse>(invalid.clone()).is_err());
                let mut cbor = Vec::new();
                ciborium::ser::into_writer(&invalid, &mut cbor)?;
                check!(
                    ciborium::de::from_reader::<NativeIndexResponse, _>(cbor.as_slice()).is_err()
                );
            } else {
                let _previous = fields.insert("undeclared".into(), serde_json::json!(true));
                check!(serde_json::from_value::<NativeIndexResponse>(invalid).is_err());
            }
        }
        let mut nullable = serde_json::to_value(&response)?;
        *nullable
            .pointer_mut("/ProducerSourceOwners/rows/0/source")
            .ok_or("missing source reference")? = serde_json::Value::Null;
        check!(serde_json::from_value::<NativeIndexResponse>(nullable.clone()).is_err());
        let mut nullable_cbor = Vec::new();
        ciborium::ser::into_writer(&nullable, &mut nullable_cbor)?;
        check!(
            ciborium::de::from_reader::<NativeIndexResponse, _>(nullable_cbor.as_slice()).is_err()
        );
        let mut missing_epoch = serde_json::to_value(&response)?;
        *missing_epoch
            .pointer_mut("/ProducerSourceOwners/source_epoch")
            .ok_or("missing source epoch")? = serde_json::Value::Null;
        check!(serde_json::from_value::<NativeIndexResponse>(missing_epoch.clone()).is_err());
        let mut missing_epoch_cbor = Vec::new();
        ciborium::ser::into_writer(&missing_epoch, &mut missing_epoch_cbor)?;
        check!(
            ciborium::de::from_reader::<NativeIndexResponse, _>(missing_epoch_cbor.as_slice())
                .is_err()
        );
        let invalid_page = NativeProducerSourcePage {
            source_epoch: None,
            ..(*borrowed).clone()
        };
        check!(serde_json::to_value(invalid_page).is_err());
        let mut wrong_producer = serde_json::to_value(&response)?;
        *wrong_producer
            .pointer_mut("/ProducerSourceOwners/rows/0/owner/producer")
            .ok_or("missing producer")? = serde_json::to_value(ProducerId([4; 16]))?;
        check!(serde_json::from_value::<NativeIndexResponse>(wrong_producer).is_err());
        Ok(())
    }

    fn inject_nonfinite_score(value: &mut ciborium::value::Value) -> bool {
        if let ciborium::value::Value::Map(entries) = value {
            for (key, child) in entries {
                if matches!(key, ciborium::value::Value::Text(name) if name == "score") {
                    *child = ciborium::value::Value::Float(f64::NAN);
                    return true;
                }
                if inject_nonfinite_score(child) {
                    return true;
                }
            }
            false
        } else if let ciborium::value::Value::Array(items) = value {
            items.iter_mut().any(inject_nonfinite_score)
        } else {
            false
        }
    }

    #[test]
    fn native_interaction_session_wire_is_closed_and_roundtrips()
    -> Result<(), Box<dyn std::error::Error>> {
        let publisher = NativeInteractionPublisherId([7; 32]);
        let requests = [
            NativeIndexRequest::InteractionBegin {
                window_millis: 1_000,
            },
            NativeIndexRequest::InteractionActivity {
                publisher,
                sequence: 1,
            },
            NativeIndexRequest::InteractionRenew {
                publisher,
                sequence: 2,
            },
            NativeIndexRequest::InteractionEnd {
                publisher,
                sequence: 3,
            },
        ];
        for request in requests {
            let json = serde_json::to_value(&request)?;
            check_eq!(
                serde_json::from_value::<NativeIndexRequest>(json.clone())?,
                request
            );
            let mut missing = json.clone();
            let fields = missing
                .as_object_mut()
                .and_then(|variant| variant.values_mut().next())
                .and_then(serde_json::Value::as_object_mut)
                .ok_or("interaction request record missing")?;
            let field = fields
                .keys()
                .next()
                .cloned()
                .ok_or("interaction field missing")?;
            let _removed = fields
                .remove(&field)
                .ok_or("interaction field disappeared")?;
            check!(serde_json::from_value::<NativeIndexRequest>(missing).is_err());
            let mut unknown = json;
            let fields = unknown
                .as_object_mut()
                .and_then(|variant| variant.values_mut().next())
                .and_then(serde_json::Value::as_object_mut)
                .ok_or("interaction request record missing")?;
            let _previous = fields.insert("undeclared".into(), serde_json::json!(true));
            check!(serde_json::from_value::<NativeIndexRequest>(unknown).is_err());
            let mut cbor = Vec::new();
            ciborium::ser::into_writer(&request, &mut cbor)?;
            check_eq!(
                ciborium::de::from_reader::<NativeIndexRequest, _>(cbor.as_slice())?,
                request
            );
        }
        check_eq!(
            serde_json::to_value(NativeIndexRequest::InteractionBegin {
                window_millis: 1_000
            })?,
            serde_json::json!({"InteractionBegin": {"window_millis": 1000}})
        );
        let mut missing = serde_json::to_value(NativeIndexRequest::InteractionActivity {
            publisher,
            sequence: 1,
        })?;
        check!(
            missing
                .get_mut("InteractionActivity")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or("missing activity record")?
                .remove("sequence")
                .is_some()
        );
        check!(serde_json::from_value::<NativeIndexRequest>(missing).is_err());
        let mut unknown = serde_json::to_value(NativeIndexRequest::InteractionRenew {
            publisher,
            sequence: 2,
        })?;
        let _previous = unknown
            .get_mut("InteractionRenew")
            .and_then(serde_json::Value::as_object_mut)
            .ok_or("missing renewal record")?
            .insert("undeclared".into(), serde_json::json!(true));
        check!(serde_json::from_value::<NativeIndexRequest>(unknown).is_err());
        check!(serde_json::from_str::<NativeIndexRequest>(r#"{"InteractionUnknown":{}}"#).is_err());
        let responses = [
            NativeIndexResponse::InteractionBegun(publisher),
            NativeIndexResponse::InteractionAccepted(publisher),
        ];
        for response in responses {
            let json = serde_json::to_value(&response)?;
            check_eq!(
                serde_json::from_value::<NativeIndexResponse>(json)?,
                response
            );
            let mut cbor = Vec::new();
            ciborium::ser::into_writer(&response, &mut cbor)?;
            check_eq!(
                ciborium::de::from_reader::<NativeIndexResponse, _>(cbor.as_slice())?,
                response
            );
        }
        check!(
            serde_json::from_str::<NativeIndexResponse>(r#"{"InteractionUnknown":{}}"#).is_err()
        );
        check!(serde_json::from_str::<NativeIndexResponse>(r#"{"InteractionBegun":[]}"#).is_err());
        check!(
            serde_json::from_str::<NativeIndexResponse>(r#"{"InteractionAccepted":[]}"#).is_err()
        );
        check!(serde_json::from_str::<NativeInteractionPublisherId>("[]").is_err());
        Ok(())
    }

    fn ingress() -> IngressRef {
        IngressRef {
            operation: OperationKey {
                workspace: WorkspaceKey {
                    tenant: TenantId([1; 16]),
                    collection: CollectionId([2; 16]),
                    worktree: WorktreeId([3; 16]),
                    slot: SlotId([4; 16]),
                },
                epoch: 1,
                producer: ProducerId([5; 16]),
                stream: StreamId([6; 16]),
                stream_epoch: 1,
                sequence: 1,
            },
            fence: 1,
        }
    }

    #[test]
    fn source_text_admission_is_required_and_roundtrips_on_both_wires()
    -> Result<(), Box<dyn std::error::Error>> {
        for text in [
            SourceTextAdmission::Excluded,
            SourceTextAdmission::Utf8 {
                policy: Digest([7; 32]),
            },
        ] {
            let request = NativeIndexRequest::StageSource {
                ingress: ingress(),
                path: "a.rs".into(),
                bytes: b"source".to_vec(),
                text,
            };
            let json = serde_json::to_value(&request)?;
            check_eq!(
                serde_json::from_value::<NativeIndexRequest>(json.clone())?,
                request
            );
            let mut cbor = Vec::new();
            ciborium::ser::into_writer(&request, &mut cbor)?;
            check_eq!(
                ciborium::de::from_reader::<NativeIndexRequest, _>(cbor.as_slice())?,
                request
            );
            let mut absent = json;
            check!(
                absent
                    .get_mut("StageSource")
                    .ok_or("missing StageSource variant")?
                    .as_object_mut()
                    .ok_or("missing request record")?
                    .remove("text")
                    .is_some()
            );
            check!(serde_json::from_value::<NativeIndexRequest>(absent).is_err());
            let input = SourceInput {
                path: "a.rs".into(),
                bytes: b"source".to_vec(),
                text,
                language: None,
            };
            let record = SourceRecord {
                path: "a.rs".into(),
                bytes: ObjectRef(Digest([8; 32])),
                byte_len: 6,
                text,
                source_repo_id: None,
                language: None,
            };
            let mut input_json = serde_json::to_value(&input)?;
            check!(
                input_json
                    .as_object_mut()
                    .ok_or("missing input record")?
                    .remove("text")
                    .is_some()
            );
            check!(serde_json::from_value::<SourceInput>(input_json).is_err());
            let mut record_json = serde_json::to_value(&record)?;
            check!(record_json.get("source_repo_id").is_none());
            check!(serde_json::from_value::<SourceRecord>(record_json.clone())? == record);
            let mut repository_record = record;
            repository_record.source_repo_id = Some(crate::RepoId::new("corp-a")?);
            let scoped_json = serde_json::to_value(&repository_record)?;
            check!(
                scoped_json
                    .get("source_repo_id")
                    .and_then(serde_json::Value::as_str)
                    == Some("corp-a")
            );
            check!(serde_json::from_value::<SourceRecord>(scoped_json)? == repository_record);
            check!(
                record_json
                    .as_object_mut()
                    .ok_or("missing source record")?
                    .remove("text")
                    .is_some()
            );
            check!(serde_json::from_value::<SourceRecord>(record_json).is_err());
        }
        Ok(())
    }

    #[test]
    fn source_text_policy_rejects_unknown_and_incomplete_admission() {
        for invalid in [
            r#"{"Utf8":{}}"#,
            r#"{"Utf8":{"policy":[1]}}"#,
            r#""Auto""#,
            r#"{"Utf8":{"policy":null}}"#,
        ] {
            assert!(serde_json::from_str::<SourceTextAdmission>(invalid).is_err());
        }
    }

    #[test]
    fn source_input_language_keeps_legacy_wire_and_rejects_untrusted_values()
    -> Result<(), Box<dyn std::error::Error>> {
        let legacy = SourceInput {
            path: "a.rs".into(),
            bytes: Vec::new(),
            text: SourceTextAdmission::Excluded,
            language: None,
        };
        let legacy_map = serde_json::to_value(&legacy)?;
        check!(legacy_map.get("language").is_none());
        check_eq!(
            serde_json::to_string(&legacy)?,
            r#"{"path":"a.rs","bytes":[],"text":"Excluded"}"#
        );
        check_eq!(serde_json::from_value::<SourceInput>(legacy_map)?, legacy);
        check_eq!(
            serde_json::from_str::<SourceInput>(r#"{"path":"a.rs","bytes":[],"text":"Excluded"}"#)?,
            legacy
        );
        let legacy_sequence = serde_json::json!(["a.rs", [], "Excluded"]);
        check_eq!(
            serde_json::from_value::<SourceInput>(legacy_sequence)?,
            legacy
        );
        let explicit_null =
            serde_json::json!({"path":"a.rs","bytes":[],"text":"Excluded","language":null});
        check_eq!(
            serde_json::from_value::<SourceInput>(explicit_null)?,
            legacy
        );

        let with_language = SourceInput {
            language: Some(crate::lex::LanguageCode::new("rust").expect("canonical language")),
            ..legacy
        };
        let wire = serde_json::to_value(&with_language)?;
        check_eq!(
            wire.get("language").and_then(serde_json::Value::as_str),
            Some("rust")
        );
        check_eq!(serde_json::from_value::<SourceInput>(wire)?, with_language);
        let mut cbor = Vec::new();
        ciborium::ser::into_writer(&with_language, &mut cbor)?;
        check_eq!(
            ciborium::de::from_reader::<SourceInput, _>(cbor.as_slice())?,
            with_language
        );

        for invalid in [
            r#"{"path":"a.rs","bytes":[],"text":"Excluded","language":"Rust"}"#,
            r#"{"path":"a.rs","bytes":[],"text":"Excluded","language":null,"language":"rust"}"#,
            r#"{"path":"a.rs","bytes":[],"text":"Excluded","language":"rust","language":"python"}"#,
            r#"{"path":"a.rs","bytes":[],"text":"Excluded","unknown":1}"#,
            r#"["a.rs",[],"Excluded","rust",1]"#,
        ] {
            check!(serde_json::from_str::<SourceInput>(invalid).is_err());
        }
        Ok(())
    }

    #[test]
    fn borrowed_text_stage_preserves_canonical_json_and_cbor_envelope()
    -> Result<(), Box<dyn std::error::Error>> {
        struct BorrowedText<'a>(&'a NativeTextResult);
        impl serde::Serialize for BorrowedText<'_> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                NativeIndexResponse::serialize_text_ranked_ref(self.0, serializer)
            }
        }
        struct BorrowedEnvelope<'a> {
            request_id: u64,
            text: &'a NativeTextResult,
        }
        impl serde::Serialize for BorrowedEnvelope<'_> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                NativeIndexResponseEnvelope::serialize_payload_ref(
                    self.request_id,
                    &BorrowedText(self.text),
                    serializer,
                )
            }
        }
        let text = text_result();
        let canonical = NativeIndexResponseEnvelope {
            request_id: 91,
            payload: NativeIndexResponse::TextRanked(text.clone()),
        };
        let borrowed = BorrowedEnvelope {
            request_id: 91,
            text: &text,
        };
        let json = serde_json::to_vec(&borrowed)?;
        check_eq!(json, serde_json::to_vec(&canonical)?);
        let from_json: NativeIndexResponseEnvelope = serde_json::from_slice(&json)?;
        check_eq!(from_json, canonical);
        let mut borrowed_cbor = Vec::new();
        ciborium::ser::into_writer(&borrowed, &mut borrowed_cbor)?;
        let mut canonical_cbor = Vec::new();
        ciborium::ser::into_writer(&canonical, &mut canonical_cbor)?;
        check_eq!(borrowed_cbor, canonical_cbor);
        let from_cbor: NativeIndexResponseEnvelope =
            ciborium::de::from_reader(borrowed_cbor.as_slice())?;
        check_eq!(from_cbor, canonical);
        Ok(())
    }

    fn text_query() -> TextQueryRequest {
        TextQueryRequest {
            syntax: TextQuerySyntax::CodeSearch,
            query_text: "needle".into(),
            constraints: QueryConstraintSetV1::unconstrained(),
            generation: None,
            generation_selector: None,
            top_k: 1,
            cursor: None,
        }
    }

    fn text_result() -> NativeTextResult {
        NativeTextResult {
            view: ViewRef {
                workspace: ingress().operation.workspace,
                epoch: 1,
                sequence: 3,
                digest: Digest([8; 32]),
            },
            instance: IndexInstanceId([9; 16]),
            coverage: NativeTextCoverage::CoreRequired,
            artifact: ObjectRef(Digest([10; 32])),
            matched: 1,
            exhaustive: true,
            hits: vec![NativeTextHit {
                owner: OwnerKey {
                    producer: ProducerId([5; 16]),
                    stable_id: StableOwnerId([11; 16]),
                },
                source: ObjectRef(Digest([12; 32])),
                path: "src/lib.rs".into(),
                score: FiniteScore::new(1.25).expect("finite score"),
            }],
        }
    }

    #[test]
    fn native_text_request_reuses_canonical_query_and_has_closed_wire_shape()
    -> Result<(), Box<dyn std::error::Error>> {
        let selection = ViewSelection::Exact(text_result().view);
        let request = NativeIndexRequest::SearchText {
            selection,
            instance: IndexInstanceId([9; 16]),
            query: text_query(),
        };
        let json = serde_json::to_value(&request)?;
        check_eq!(
            json,
            serde_json::json!({
                "SearchText": {
                    "selection": serde_json::to_value(selection)?,
                    "instance": serde_json::to_value(IndexInstanceId([9; 16]))?,
                    "query": {
                        "syntax": "code_search",
                        "query_text": "needle",
                        "constraints": {"language_any_of": []},
                        "top_k": 1
                    }
                }
            })
        );
        check_eq!(
            serde_json::from_value::<NativeIndexRequest>(json.clone())?,
            request
        );
        let mut cbor = Vec::new();
        ciborium::ser::into_writer(&request, &mut cbor)?;
        check_eq!(
            ciborium::de::from_reader::<NativeIndexRequest, _>(cbor.as_slice())?,
            request
        );
        let mut missing_query = json.clone();
        check!(
            missing_query
                .get_mut("SearchText")
                .ok_or("missing SearchText variant")?
                .as_object_mut()
                .ok_or("request record")?
                .remove("query")
                .is_some()
        );
        check!(serde_json::from_value::<NativeIndexRequest>(missing_query).is_err());
        let mut unknown = json;
        let _previous = unknown
            .get_mut("SearchText")
            .and_then(serde_json::Value::as_object_mut)
            .ok_or("missing SearchText record")?
            .insert("undeclared".into(), serde_json::json!(true));
        check!(serde_json::from_value::<NativeIndexRequest>(unknown).is_err());
        Ok(())
    }

    #[test]
    fn native_text_result_roundtrips_and_refuses_unknown_coverage_or_score()
    -> Result<(), Box<dyn std::error::Error>> {
        let result = text_result();
        let response = NativeIndexResponse::TextRanked(result.clone());
        let json = serde_json::to_value(&response)?;
        check_eq!(
            json,
            serde_json::json!({
                "TextRanked": {
                    "view": serde_json::to_value(result.view)?,
                    "instance": serde_json::to_value(result.instance)?,
                    "coverage": "CoreRequired",
                    "artifact": serde_json::to_value(result.artifact)?,
                    "matched": 1,
                    "exhaustive": true,
                    "hits": [{
                        "owner": serde_json::to_value(result.hits.first().ok_or("missing text hit")?.owner)?,
                        "source": serde_json::to_value(result.hits.first().ok_or("missing text hit")?.source)?,
                        "path": "src/lib.rs",
                        "score": 1.25
                    }]
                }
            })
        );
        check_eq!(
            serde_json::from_value::<NativeIndexResponse>(json.clone())?,
            response
        );
        let mut cbor = Vec::new();
        ciborium::ser::into_writer(&response, &mut cbor)?;
        check_eq!(
            ciborium::de::from_reader::<NativeIndexResponse, _>(cbor.as_slice())?,
            response
        );
        let mut poisoned: ciborium::value::Value = ciborium::de::from_reader(cbor.as_slice())?;
        check!(inject_nonfinite_score(&mut poisoned));
        let mut poisoned_cbor = Vec::new();
        ciborium::ser::into_writer(&poisoned, &mut poisoned_cbor)?;
        check!(
            ciborium::de::from_reader::<NativeIndexResponse, _>(poisoned_cbor.as_slice()).is_err()
        );
        let mut unknown_coverage = json.clone();
        *unknown_coverage
            .pointer_mut("/TextRanked/coverage")
            .ok_or("missing text coverage")? = serde_json::json!("Complete");
        check!(serde_json::from_value::<NativeIndexResponse>(unknown_coverage).is_err());
        let mut malformed_score = json.clone();
        *malformed_score
            .pointer_mut("/TextRanked/hits/0/score")
            .ok_or("missing text score")? = serde_json::json!("NaN");
        check!(serde_json::from_value::<NativeIndexResponse>(malformed_score).is_err());
        let mut missing_instance = json;
        check!(
            missing_instance
                .get_mut("TextRanked")
                .ok_or("missing TextRanked variant")?
                .as_object_mut()
                .ok_or("result record")?
                .remove("instance")
                .is_some()
        );
        check!(serde_json::from_value::<NativeIndexResponse>(missing_instance).is_err());
        check!(serde_json::from_str::<NativeIndexResponse>(r#"{"TextRankedUnknown":{}}"#).is_err());
        Ok(())
    }

    fn semantic_query() -> SemanticQueryRequest {
        SemanticQueryRequest {
            query_text: "dense needle".into(),
            constraints: QueryConstraintSetV1::unconstrained(),
            generation: None,
            generation_selector: None,
            lexical_scope: None,
            top_k: 2,
        }
    }

    fn semantic_result() -> NativeSemanticResult {
        let instance = IndexInstanceId([9; 16]);
        let owner_root = MapRoot(Some(ObjectRef(Digest([16; 32]))));
        let desired = InputBinding {
            root: owner_root,
            schema: SchemaId([13; 16]),
            policy: Digest([14; 32]),
            context: Digest([15; 32]),
        };
        NativeSemanticResult {
            view: text_result().view,
            instance,
            coverage: CoverageBinding {
                instance,
                desired,
                covered: Some(desired),
                searchable: owner_root.0,
                status: CoverageStatus::Complete,
                owners: owner_root,
            },
            traversal: NativeSemanticTraversal::ExactExhausted,
            exhaustive: true,
            scanned_owners: 2,
            skipped_stale: 0,
            hits: vec![NativeSemanticHit {
                owner: OwnerKey {
                    producer: ProducerId([5; 16]),
                    stable_id: StableOwnerId([11; 16]),
                },
                vector_id: b"vector-1".to_vec(),
                score: FiniteScore::new(0.75).expect("finite cosine"),
                chunk: None,
            }],
        }
    }

    #[test]
    fn borrowed_literal_and_path_pages_preserve_canonical_json_and_cbor()
    -> Result<(), Box<dyn std::error::Error>> {
        struct BorrowedLiteral<'a>(&'a NativeLiteralPage);
        impl serde::Serialize for BorrowedLiteral<'_> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                NativeIndexResponse::serialize_literal_page_ref(self.0, serializer)
            }
        }
        struct BorrowedPath<'a>(&'a NativePathPage);
        impl serde::Serialize for BorrowedPath<'_> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                NativeIndexResponse::serialize_path_page_ref(self.0, serializer)
            }
        }
        let view = semantic_result().view;
        let owner = source_lookup_owner(1);
        let bytes = ObjectRef(Digest([2; 32]));
        let literal = NativeLiteralPage {
            view,
            hits: vec![NativeLiteralHit {
                owner,
                record: SourceRecord {
                    path: "a.rs".into(),
                    bytes,
                    byte_len: 9,
                    text: SourceTextAdmission::Excluded,
                    source_repo_id: None,
                    language: None,
                },
            }],
            after: Some(vec![3; 32]),
            has_more: true,
        };
        let path = NativePathPage {
            view,
            entries: vec![NativeFilePathEntry {
                owner,
                path: "a.rs".into(),
                source: ObjectRef(Digest([4; 32])),
                bytes,
                byte_len: 9,
            }],
            has_more: false,
        };
        let canonical_literal = NativeIndexResponse::LiteralPage(literal.clone());
        let canonical_path = NativeIndexResponse::PathPage(path.clone());
        check_eq!(
            serde_json::to_vec(&BorrowedLiteral(&literal))?,
            serde_json::to_vec(&canonical_literal)?
        );
        check_eq!(
            serde_json::to_vec(&BorrowedPath(&path))?,
            serde_json::to_vec(&canonical_path)?
        );
        let mut encoded_literal = Vec::new();
        let mut encoded_path = Vec::new();
        let mut expected_literal = Vec::new();
        let mut expected_path = Vec::new();
        ciborium::ser::into_writer(&BorrowedLiteral(&literal), &mut encoded_literal)?;
        ciborium::ser::into_writer(&BorrowedPath(&path), &mut encoded_path)?;
        ciborium::ser::into_writer(&canonical_literal, &mut expected_literal)?;
        ciborium::ser::into_writer(&canonical_path, &mut expected_path)?;
        check_eq!(encoded_literal, expected_literal);
        check_eq!(encoded_path, expected_path);
        check_eq!(
            ciborium::de::from_reader::<NativeIndexResponse, _>(encoded_literal.as_slice())?,
            canonical_literal
        );
        check_eq!(
            ciborium::de::from_reader::<NativeIndexResponse, _>(encoded_path.as_slice())?,
            canonical_path
        );
        Ok(())
    }

    #[test]
    fn repository_path_cursor_and_page_preserve_json_and_cbor_wire()
    -> Result<(), Box<dyn std::error::Error>> {
        struct BorrowedRepositoryPath<'a>(&'a NativeRepositoryPathPage);
        impl serde::Serialize for BorrowedRepositoryPath<'_> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                NativeIndexResponse::serialize_repository_path_page_ref(self.0, serializer)
            }
        }
        let view = semantic_result().view;
        let instance = IndexInstanceId([9; 16]);
        let repository = crate::RepoId::new("corp-a")?;
        let cursor = NativeRepositoryPathCursor {
            view,
            instance,
            prefix: "src/".into(),
            path: "src/a.rs".into(),
            repository: Some(repository.clone()),
        };
        let request = NativeIndexRequest::QueryRepositoryPaths {
            selection: ViewSelection::Exact(view),
            instance,
            prefix: "src/".into(),
            after: Some(cursor.clone()),
            limit: 8,
        };
        let response = NativeIndexResponse::RepositoryPathPage(NativeRepositoryPathPage {
            view,
            entries: vec![NativeRepositoryPathEntry {
                repository: Some(repository),
                file: NativeFilePathEntry {
                    owner: source_lookup_owner(1),
                    path: cursor.path.clone(),
                    source: ObjectRef(Digest([4; 32])),
                    bytes: ObjectRef(Digest([2; 32])),
                    byte_len: 9,
                },
            }],
            has_more: true,
            next_after: Some(cursor),
        });
        let request_json = serde_json::to_vec(&request)?;
        check_eq!(
            serde_json::from_slice::<NativeIndexRequest>(&request_json)?,
            request
        );
        let mut request_cbor = Vec::new();
        ciborium::ser::into_writer(&request, &mut request_cbor)?;
        check_eq!(
            ciborium::de::from_reader::<NativeIndexRequest, _>(request_cbor.as_slice())?,
            request
        );
        let json = serde_json::to_vec(&response)?;
        check_eq!(
            serde_json::from_slice::<NativeIndexResponse>(&json)?,
            response
        );
        let mut cbor = Vec::new();
        ciborium::ser::into_writer(&response, &mut cbor)?;
        check_eq!(
            ciborium::de::from_reader::<NativeIndexResponse, _>(cbor.as_slice())?,
            response
        );
        let NativeIndexResponse::RepositoryPathPage(ref page) = response else {
            unreachable!("constructed repository path page")
        };
        check_eq!(serde_json::to_vec(&BorrowedRepositoryPath(page))?, json);
        let mut borrowed = Vec::new();
        ciborium::ser::into_writer(&BorrowedRepositoryPath(page), &mut borrowed)?;
        check_eq!(borrowed, cbor);
        Ok(())
    }

    #[test]
    fn borrowed_semantic_stage_preserves_canonical_json_and_cbor()
    -> Result<(), Box<dyn std::error::Error>> {
        struct BorrowedSemantic<'a>(&'a NativeSemanticResult);
        impl serde::Serialize for BorrowedSemantic<'_> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                NativeIndexResponse::serialize_semantic_ranked_ref(self.0, serializer)
            }
        }
        let result = semantic_result();
        let canonical = NativeIndexResponse::SemanticRanked(result.clone());
        let borrowed = BorrowedSemantic(&result);
        let json = serde_json::to_vec(&borrowed)?;
        check_eq!(json, serde_json::to_vec(&canonical)?);
        let value: serde_json::Value = serde_json::from_slice(&json)?;
        check!(value.get("SemanticRanked").is_some());
        check!(value.get("TextRanked").is_none());
        let mut cbor = Vec::new();
        ciborium::ser::into_writer(&borrowed, &mut cbor)?;
        let mut canonical_cbor = Vec::new();
        ciborium::ser::into_writer(&canonical, &mut canonical_cbor)?;
        check_eq!(cbor, canonical_cbor);
        check_eq!(
            ciborium::de::from_reader::<NativeIndexResponse, _>(cbor.as_slice())?,
            canonical
        );
        Ok(())
    }

    #[test]
    fn native_semantic_request_reuses_canonical_ir_and_closed_distinct_wire_tag()
    -> Result<(), Box<dyn std::error::Error>> {
        let result = semantic_result();
        let selection = ViewSelection::Exact(result.view);
        let request = NativeIndexRequest::SearchSemantic {
            selection,
            instance: result.instance,
            query: semantic_query(),
        };
        let json = serde_json::to_value(&request)?;
        check_eq!(
            json,
            serde_json::json!({
                "SearchSemantic": {
                    "selection": serde_json::to_value(selection)?,
                    "instance": serde_json::to_value(result.instance)?,
                    "query": {
                        "query_text": "dense needle",
                        "constraints": {"language_any_of": []},
                        "top_k": 2
                    }
                }
            })
        );
        check_eq!(
            serde_json::from_value::<NativeIndexRequest>(json.clone())?,
            request
        );
        let mut cbor = Vec::new();
        ciborium::ser::into_writer(&request, &mut cbor)?;
        check_eq!(
            ciborium::de::from_reader::<NativeIndexRequest, _>(cbor.as_slice())?,
            request
        );
        let text = NativeIndexRequest::SearchText {
            selection,
            instance: result.instance,
            query: text_query(),
        };
        let mut text_cbor = Vec::new();
        ciborium::ser::into_writer(&text, &mut text_cbor)?;
        check_ne!(cbor, text_cbor);
        let mut absent = json.clone();
        check!(
            absent
                .get_mut("SearchSemantic")
                .ok_or("missing SearchSemantic variant")?
                .as_object_mut()
                .ok_or("semantic request")?
                .remove("query")
                .is_some()
        );
        check!(serde_json::from_value::<NativeIndexRequest>(absent).is_err());
        let mut unknown = json;
        let _previous = unknown
            .get_mut("SearchSemantic")
            .and_then(serde_json::Value::as_object_mut)
            .ok_or("missing SearchSemantic record")?
            .insert("undeclared".into(), serde_json::json!(true));
        check!(serde_json::from_value::<NativeIndexRequest>(unknown).is_err());
        check!(
            serde_json::from_str::<NativeIndexRequest>(r#"{"SearchSemanticUnknown":{}}"#).is_err()
        );
        Ok(())
    }

    #[test]
    fn semantic_traversal_has_fixed_wire_and_independent_coverage_truth_table()
    -> Result<(), Box<dyn std::error::Error>> {
        use NativeSemanticTraversal::{Approximate, ExactCapped, ExactExhausted};
        let traversals = [
            ExactExhausted,
            ExactCapped,
            Approximate { capped: false },
            Approximate { capped: true },
        ];
        let fixed_json = [
            serde_json::json!("ExactExhausted"),
            serde_json::json!("ExactCapped"),
            serde_json::json!({"Approximate": {"capped": false}}),
            serde_json::json!({"Approximate": {"capped": true}}),
        ];
        for (traversal, gold) in traversals.into_iter().zip(fixed_json) {
            check_eq!(serde_json::to_value(traversal)?, gold);
            check_eq!(
                serde_json::from_value::<NativeSemanticTraversal>(gold)?,
                traversal
            );
            let mut bytes = Vec::new();
            ciborium::ser::into_writer(&traversal, &mut bytes)?;
            check_eq!(
                ciborium::de::from_reader::<NativeSemanticTraversal, _>(bytes.as_slice())?,
                traversal
            );
        }
        let complete = semantic_result().coverage;
        let mut partial = complete;
        partial.status = CoverageStatus::Partial {
            missing: MapRoot(None),
        };
        partial.covered = None;
        let mut pending = partial;
        pending.status = CoverageStatus::Pending {
            previous_missing: MapRoot(None),
        };
        let mut inconsistent = complete;
        inconsistent.covered = None;
        for (coverage, stale, gold) in [
            (complete, 0, [true, false, false, false]),
            (complete, 1, [false, false, false, false]),
            (partial, 0, [false, false, false, false]),
            (pending, 0, [false, false, false, false]),
            (inconsistent, 0, [false, false, false, false]),
        ] {
            for (traversal, expected) in traversals.into_iter().zip(gold) {
                check_eq!(traversal.certifies_exhaustive(&coverage, stale), expected);
            }
        }
        let mut missing = serde_json::to_value(semantic_result())?;
        check!(
            missing
                .as_object_mut()
                .ok_or("semantic record")?
                .remove("traversal")
                .is_some()
        );
        check!(serde_json::from_value::<NativeSemanticResult>(missing).is_err());
        check!(serde_json::from_str::<NativeSemanticTraversal>(r#"{"Approximate":{}}"#).is_err());
        check!(serde_json::from_str::<NativeSemanticTraversal>(r#""Unknown""#).is_err());
        Ok(())
    }

    #[test]
    fn native_semantic_result_roundtrips_full_coverage_and_rejects_bad_wire()
    -> Result<(), Box<dyn std::error::Error>> {
        let result = semantic_result();
        let response = NativeIndexResponse::SemanticRanked(result.clone());
        let json = serde_json::to_value(&response)?;
        check_eq!(
            json,
            serde_json::json!({
                "SemanticRanked": {
                    "view": serde_json::to_value(result.view)?,
                    "instance": serde_json::to_value(result.instance)?,
                    "coverage": {
                        "instance": serde_json::to_value(result.instance)?,
                        "desired": serde_json::to_value(result.coverage.desired)?,
                        "covered": serde_json::to_value(result.coverage.covered)?,
                        "searchable": serde_json::to_value(result.coverage.searchable)?,
                        "status": "Complete",
                        "owners": serde_json::to_value(result.coverage.owners)?
                    },
                    "exhaustive": true,
                    "traversal": "ExactExhausted",
                    "scanned_owners": 2,
                    "skipped_stale": 0,
                    "hits": [{
                        "owner": serde_json::to_value(result.hits.first().ok_or("missing semantic hit")?.owner)?,
                        "vector_id": b"vector-1".to_vec(),
                        "score": 0.75,
                        "chunk": null
                    }]
                }
            })
        );
        check_eq!(
            serde_json::from_value::<NativeIndexResponse>(json.clone())?,
            response
        );
        let mut cbor = Vec::new();
        ciborium::ser::into_writer(&response, &mut cbor)?;
        check_eq!(
            ciborium::de::from_reader::<NativeIndexResponse, _>(cbor.as_slice())?,
            response
        );
        let mut unknown = json.clone();
        let _previous = unknown
            .get_mut("SemanticRanked")
            .and_then(serde_json::Value::as_object_mut)
            .ok_or("missing SemanticRanked record")?
            .insert("undeclared".into(), serde_json::json!(true));
        check!(serde_json::from_value::<NativeIndexResponse>(unknown).is_err());
        let mut missing_coverage = json.clone();
        check!(
            missing_coverage
                .get_mut("SemanticRanked")
                .ok_or("missing SemanticRanked variant")?
                .as_object_mut()
                .ok_or("semantic result")?
                .remove("coverage")
                .is_some()
        );
        check!(serde_json::from_value::<NativeIndexResponse>(missing_coverage).is_err());
        let mut malformed_score = json.clone();
        *malformed_score
            .pointer_mut("/SemanticRanked/hits/0/score")
            .ok_or("missing semantic score")? = serde_json::json!("NaN");
        check!(serde_json::from_value::<NativeIndexResponse>(malformed_score).is_err());
        let mut unknown_status = json;
        *unknown_status
            .pointer_mut("/SemanticRanked/coverage/status")
            .ok_or("missing semantic coverage status")? = serde_json::json!("Invented");
        check!(serde_json::from_value::<NativeIndexResponse>(unknown_status).is_err());
        check!(
            serde_json::from_str::<NativeIndexResponse>(r#"{"SemanticRankedUnknown":{}}"#).is_err()
        );
        Ok(())
    }

    #[test]
    fn effort_stream_tags_roundtrip_and_refuse_unknown_or_incomplete_records()
    -> Result<(), Box<dyn std::error::Error>> {
        let view = text_result().view;
        let request = NativeIndexRequest::QueryEffortStream {
            overlay: None,
            selection: ViewSelection::Exact(view),
            text_instance: text_result().instance,
            semantic_instance: semantic_result().instance,
            text_query: text_query(),
            semantic_query: semantic_query(),
            preference: NativeEffortPreference::Deep,
        };
        let request_json = serde_json::to_value(&request)?;
        check_eq!(
            request_json
                .pointer("/QueryEffortStream/preference")
                .ok_or("missing effort preference")?,
            &serde_json::json!("Deep")
        );
        check_eq!(
            request_json.as_object().ok_or("request enum object")?.len(),
            1
        );
        check_eq!(
            serde_json::from_value::<NativeIndexRequest>(request_json.clone())?,
            request
        );
        let mut request_cbor = Vec::new();
        ciborium::ser::into_writer(&request, &mut request_cbor)?;
        let request_value: ciborium::value::Value =
            ciborium::de::from_reader(request_cbor.as_slice())?;
        check!(
            matches!(request_value, ciborium::value::Value::Map(ref entries)
            if entries.len() == 1
                && matches!(entries.first(), Some((ciborium::value::Value::Text(name), _)) if name == "QueryEffortStream"))
        );
        check_eq!(
            ciborium::de::from_reader::<NativeIndexRequest, _>(request_cbor.as_slice())?,
            request
        );
        let mut missing = request_json.clone();
        check!(
            missing
                .get_mut("QueryEffortStream")
                .ok_or("missing effort request variant")?
                .as_object_mut()
                .ok_or("request record")?
                .remove("semantic_query")
                .is_some()
        );
        check!(serde_json::from_value::<NativeIndexRequest>(missing).is_err());
        let mut unknown = request_json;
        *unknown
            .pointer_mut("/QueryEffortStream/preference")
            .ok_or("missing effort preference")? = serde_json::json!("Speculative");
        check!(serde_json::from_value::<NativeIndexRequest>(unknown).is_err());

        let response = NativeIndexResponse::EffortDone(NativeEffortDone {
            view,
            reason: NativeEffortReason::ExplicitDeep,
            deep_delivered: true,
            corpus: None,
        });
        let response_json = serde_json::to_value(&response)?;
        check_eq!(
            response_json
                .pointer("/EffortDone/reason")
                .ok_or("missing effort reason")?,
            &serde_json::json!("ExplicitDeep")
        );
        check_eq!(
            response_json
                .pointer("/EffortDone/deep_delivered")
                .ok_or("missing effort delivery flag")?,
            &serde_json::json!(true)
        );
        check_eq!(
            serde_json::from_value::<NativeIndexResponse>(response_json.clone())?,
            response
        );
        let mut response_cbor = Vec::new();
        ciborium::ser::into_writer(&response, &mut response_cbor)?;
        let response_value: ciborium::value::Value =
            ciborium::de::from_reader(response_cbor.as_slice())?;
        check!(
            matches!(response_value, ciborium::value::Value::Map(ref entries)
            if entries.len() == 1
                && matches!(entries.first(), Some((ciborium::value::Value::Text(name), _)) if name == "EffortDone"))
        );
        check_eq!(
            ciborium::de::from_reader::<NativeIndexResponse, _>(response_cbor.as_slice())?,
            response
        );
        let mut incomplete = response_json.clone();
        check!(
            incomplete
                .get_mut("EffortDone")
                .ok_or("missing effort result variant")?
                .as_object_mut()
                .ok_or("response record")?
                .remove("deep_delivered")
                .is_some()
        );
        check!(serde_json::from_value::<NativeIndexResponse>(incomplete).is_err());
        let mut bad_reason = response_json;
        *bad_reason
            .pointer_mut("/EffortDone/reason")
            .ok_or("missing effort reason")? = serde_json::json!("Invented");
        check!(serde_json::from_value::<NativeIndexResponse>(bad_reason).is_err());
        check_eq!(
            serde_json::to_value(NativeIndexErrorCode::CapabilityUnavailable)?,
            "CapabilityUnavailable"
        );
        check_eq!(
            serde_json::to_value(NativeIndexErrorCode::ProcessRssCeilingExceeded)?,
            "ProcessRssCeilingExceeded"
        );
        check!(serde_json::from_str::<NativeIndexErrorCode>("\"Invented\"").is_err());
        Ok(())
    }
}

#[cfg(test)]
#[path = "native_protocol/root_scoped_view_tests.rs"]
mod root_scoped_view_tests;
