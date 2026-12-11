use std::collections::BTreeMap;

use quanta_index_contract::{
    ChunkId, GenerationPin, PrivateProductCatalogRowsV1, RuntimeCatalogIngestBatch,
    index::{MapRoot, ProducerId, ProjectionBinding, SourceCut},
    lex::DirtyRecord,
    native_protocol::{
        NATIVE_DSL_HEADER_OWNER_V1, NATIVE_DSL_PRODUCER_V1, NativeDslCorpusV1, NativeDslKindV1,
        NativeDslPreparedRuntimeMetadataV1, NativeDslRuntimeCatalogV1, NativeDslScopeV1,
        native_dsl_sequence_v1,
    },
};
use quanta_index_core::index::{
    AttemptContext, IndexError, MapEdit, MemoryLifetime, ObjectRef, OrdinalMapEdit, WorkBudget,
    WorkUsage, decode_projection_binding, decode_projection_certificate, owner_map_key,
    ports::MapEditCursor,
};
use quanta_index_ipc::{
    CanonicalBatchDigestProgressError, canonical_batch_digest_with_progress_v1,
    matches_batch_digest_token_v1,
};
use quanta_index_kernel::{ProjectionCommitBasis, ProjectionCommitValidator};
use quanta_index_search_plane::{native_dsl, readiness::StructuralAuthorityState};
use serde::{
    Deserialize,
    de::{self, IgnoredAny, MapAccess, SeqAccess, Visitor},
};
use sha2::{Digest as _, Sha256};

use super::{
    Decoded, DslStorage, corrupt, decode, load_header, load_header_output, native_dsl_binding,
    query_error, require_complete_source_domain, validate_file, visit_corpus_files,
};

/// Only an admitted attempt writes this key. Producer mutations use owner_map_key.
pub(super) const CHUNK_INDEX: &[u8] = b"native-dsl-chunks\0v1";
const CHUNK_INDEX_HEADER_KEY: [u8; 33] = [0; 33];

pub(crate) struct NativeDslCommitValidator;

struct HeaderShape {
    pin: Option<IgnoredAny>,
    catalog: Option<IgnoredAny>,
}

impl<'de> Deserialize<'de> for HeaderShape {
    fn deserialize<D: serde::Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
        const FIELDS: &[&str] = &["pin", "catalog"];

        enum Field {
            Pin,
            Catalog,
            Other,
        }

        impl<'de> Deserialize<'de> for Field {
            fn deserialize<D: serde::Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
                struct Key;
                impl Visitor<'_> for Key {
                    type Value = Field;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter<'_>,
                    ) -> std::fmt::Result {
                        formatter.write_str("a Native DSL header field")
                    }

                    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                        Ok(match value {
                            "pin" => Field::Pin,
                            "catalog" => Field::Catalog,
                            _ => Field::Other,
                        })
                    }

                    fn visit_bytes<E: de::Error>(self, value: &[u8]) -> Result<Self::Value, E> {
                        Ok(match value {
                            b"pin" => Field::Pin,
                            b"catalog" => Field::Catalog,
                            _ => Field::Other,
                        })
                    }
                }
                decoder.deserialize_identifier(Key)
            }
        }

        struct Header;
        impl<'de> Visitor<'de> for Header {
            type Value = HeaderShape;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a Native DSL header shape")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let (mut pin, mut catalog) = (None, None);
                let (mut seen_pin, mut seen_catalog) = (false, false);
                while let Some(field) = map.next_key::<Field>()? {
                    match field {
                        Field::Pin => {
                            if seen_pin {
                                return Err(de::Error::duplicate_field("pin"));
                            }
                            pin = map.next_value()?;
                            seen_pin = true;
                        }
                        Field::Catalog => {
                            if seen_catalog {
                                return Err(de::Error::duplicate_field("catalog"));
                            }
                            catalog = map.next_value()?;
                            seen_catalog = true;
                        }
                        Field::Other => {
                            let _ = map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(HeaderShape { pin, catalog })
            }

            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut sequence: A,
            ) -> Result<Self::Value, A::Error> {
                let pin = sequence
                    .next_element()?
                    .ok_or_else(|| de::Error::invalid_length(0, &self))?;
                let catalog = sequence
                    .next_element()?
                    .ok_or_else(|| de::Error::invalid_length(1, &self))?;
                if sequence.next_element::<IgnoredAny>()?.is_some() {
                    return Err(de::Error::invalid_length(3, &self));
                }
                Ok(HeaderShape { pin, catalog })
            }
        }

        decoder.deserialize_struct("HeaderShape", FIELDS, Header)
    }
}

impl ProjectionCommitValidator for NativeDslCommitValidator {
    fn seal(
        &self,
        basis: ProjectionCommitBasis<'_>,
        next: &ProjectionBinding,
        context: &mut AttemptContext<'_>,
    ) -> Result<MapRoot, IndexError> {
        if next.producer != NATIVE_DSL_PRODUCER_V1 {
            return Ok(next.owners);
        }
        seal_dsl(basis, next, context).map_err(|error| match error {
            IndexError::CorruptObject(reason) => IndexError::InvalidInput(reason),
            IndexError::SnapshotUnavailable => invalid("Native DSL Source coverage is incomplete"),
            other => other,
        })
    }
}

fn seal_dsl(
    basis: ProjectionCommitBasis<'_>,
    next: &ProjectionBinding,
    context: &mut AttemptContext<'_>,
) -> Result<MapRoot, IndexError> {
    if !native_dsl_binding(next) {
        return Err(invalid("Native DSL publication authority differs"));
    }
    let storage = DslStorage {
        objects: basis.objects,
        maps: basis.maps,
    };
    let header = load_header_output(storage, *next, context.budget)?;
    let kind = {
        let shape = decode::<HeaderShape>(&header, context.budget)?;
        (shape.value.pin.is_some(), shape.value.catalog.is_some())
    };
    match kind {
        (true, false) => {
            let corpus = decode::<NativeDslCorpusV1>(&header, context.budget)?;
            validate_event(
                &basis,
                next,
                &NativeDslScopeV1::for_pin(&corpus.value.pin),
                NativeDslKindV1::Structural,
            )?;
            seal_corpus(storage, next, &corpus.value, context)
        }
        (false, true) => {
            let runtime = decode::<NativeDslRuntimeCatalogV1>(&header, context.budget)?;
            let scope = NativeDslScopeV1 {
                repository: runtime.value.catalog.repo_id.clone(),
                revision: runtime.value.catalog.revision_id.clone(),
            };
            validate_event(&basis, next, &scope, NativeDslKindV1::RuntimeMetadata)?;
            if basis.transition.owners.count != 1 {
                return Err(invalid(
                    "Native RuntimeMetadata publication requires one catalog owner",
                ));
            }
            validate_runtime_catalog(
                &basis,
                storage,
                next,
                &scope,
                &runtime.value,
                context.budget,
            )?;
            Ok(next.owners)
        }
        _ => Err(invalid("Native DSL publication header kind is invalid")),
    }
}

fn validate_event(
    basis: &ProjectionCommitBasis<'_>,
    next: &ProjectionBinding,
    scope: &NativeDslScopeV1,
    kind: NativeDslKindV1,
) -> Result<(), IndexError> {
    let [event] = basis.transition.events.as_slice() else {
        return Err(invalid("Native DSL publication requires exactly one event"));
    };
    let predecessor = basis
        .transition
        .expected
        .map_or(0, |prior| native_dsl_sequence_v1(prior.dependency_context));
    if next.projection != scope.projection(kind)
        || basis.operation.stream != scope.stream(kind)
        || basis.operation.stream_epoch != 1
        || event.predecessor != predecessor
        || predecessor.checked_add(1) != Some(event.sequence)
        || event.sequence != native_dsl_sequence_v1(next.dependency_context)
    {
        return Err(invalid("Native DSL event and projection scope differ"));
    }
    Ok(())
}

pub(super) fn chunk_key(id: &ChunkId) -> [u8; 33] {
    let mut key = [1; 33];
    key[1..].copy_from_slice(&Sha256::digest(id.as_str().as_bytes()));
    key
}

struct ChunkMapEdits(std::collections::btree_map::IntoIter<[u8; 33], ObjectRef>);

impl MapEditCursor for ChunkMapEdits {
    fn next_edit(&mut self, work: &mut WorkBudget) -> Result<Option<OrdinalMapEdit>, IndexError> {
        self.0
            .next()
            .map(|(key, file)| OrdinalMapEdit::copy_object_key(0, &key, None, Some(file), work))
            .transpose()
    }
}

fn seal_corpus(
    storage: DslStorage<'_>,
    binding: &ProjectionBinding,
    header: &NativeDslCorpusV1,
    context: &mut AttemptContext<'_>,
) -> Result<MapRoot, IndexError> {
    let work = &mut *context.budget;
    require_complete_source_domain(storage, *binding, header, work)?;
    let mut members = BTreeMap::new();
    let mut memory = Vec::new();
    let header_ref = storage
        .maps
        .lookup_object(
            binding.owners,
            &owner_map_key(NATIVE_DSL_HEADER_OWNER_V1),
            work,
        )?
        .ok_or_else(|| invalid("Native DSL projection header is missing"))?;
    // The header sentinel also gives an empty corpus a durable seal.
    let _previous_header = members.insert(CHUNK_INDEX_HEADER_KEY, header_ref);
    visit_corpus_files(storage, *binding, work, |reference, record, file, work| {
        validate_file(storage, binding.source, record, header, &file.value, work)?;
        let bytes = u64::try_from(file.value.chunks.len())
            .ok()
            .and_then(|count| count.checked_mul(160))
            .and_then(|bytes| bytes.checked_add(128))
            .ok_or(IndexError::ResourceLimited)?;
        memory.push(work.reserve_memory(bytes, MemoryLifetime::Retained)?);
        for chunk in &file.value.chunks {
            work.checkpoint()?;
            if members
                .insert(chunk_key(&chunk.chunk_id), reference)
                .is_some()
            {
                return Err(invalid("Native DSL chunk identity is duplicated"));
            }
        }
        native_dsl::add_native_dsl_file_v1(
            &mut StructuralAuthorityState::default(),
            file.value,
            work.request(),
        )
        .map_err(|error| query_error(work, error))
    })?;
    let old = storage
        .maps
        .lookup_object(binding.owners, CHUNK_INDEX, work)?;
    let index = context.apply_stream(&[MapRoot(None)], &mut ChunkMapEdits(members.into_iter()))?;
    let [root] = index.as_slice() else {
        return Err(IndexError::BackendViolation(
            "Native DSL chunk index lost its root".into(),
        ));
    };
    let fresh = root
        .0
        .ok_or_else(|| invalid("Native DSL chunk index is empty"))?;
    context.apply(
        binding.owners,
        &[MapEdit::objects(CHUNK_INDEX.to_vec(), old, Some(fresh))],
    )
}

fn validate_runtime_catalog(
    basis: &ProjectionCommitBasis<'_>,
    storage: DslStorage<'_>,
    next: &ProjectionBinding,
    scope: &NativeDslScopeV1,
    runtime: &NativeDslRuntimeCatalogV1,
    work: &mut WorkBudget,
) -> Result<(), IndexError> {
    let digest = validate_runtime_catalog_digest(&runtime.catalog, work)?;
    let corpus = basis
        .binding(scope.projection(NativeDslKindV1::Structural), work)?
        .filter(|binding| {
            native_dsl_binding(binding)
                && binding.source == basis.view.source
                && binding.certificate == runtime.corpus_certificate
        })
        .ok_or_else(|| invalid("Native RuntimeMetadata requires the current chunk projection"))?;
    let header = load_header::<NativeDslCorpusV1>(storage, corpus, work)?;
    validate_runtime_catalog_header(runtime, &header.value.pin, work)?;
    if let Some(prior) = basis.transition.expected {
        let prior = load_header::<NativeDslRuntimeCatalogV1>(storage, prior, work)?;
        if prior.value.catalog.generation == runtime.catalog.generation {
            let same = prior.value.catalog.overlay_epoch_ms == runtime.catalog.overlay_epoch_ms
                && catalog_digest(&prior.value.catalog, work)? == digest
                && same_dirty_records(&prior.value.dirty, &runtime.dirty, work)?;
            native_dsl::enforce_runtime_catalog_epoch_v1(
                prior.value.catalog.overlay_epoch_ms,
                &runtime.catalog,
                same,
            )
            .map_err(|error| query_error(work, error))?;
        }
    }
    validate_runtime_catalog_chunks(storage, corpus, runtime, work)?;
    require_catalog_owner(storage, next, work)
}

fn validate_runtime_catalog_digest(
    batch: &RuntimeCatalogIngestBatch,
    work: &mut WorkBudget,
) -> Result<[u8; 32], IndexError> {
    let digest = catalog_digest(batch, work)?;
    if !batch.batch_digest.is_empty()
        && !matches_batch_digest_token_v1(&batch.batch_digest, &digest)
    {
        return Err(invalid("Native RuntimeMetadata catalog digest differs"));
    }
    Ok(digest)
}

fn validate_runtime_catalog_header(
    runtime: &NativeDslRuntimeCatalogV1,
    pin: &GenerationPin,
    work: &WorkBudget,
) -> Result<(), IndexError> {
    native_dsl::validate_native_runtime_catalog_pin_v1(runtime, pin)
        .map_err(|error| query_error(work, error))?;
    native_dsl::validate_native_runtime_catalog_keys_v1(&runtime.catalog, work.request())
        .map_err(|error| query_error(work, error))?;
    native_dsl::validate_native_runtime_dirty_v1(runtime, work.request())
        .map_err(|error| query_error(work, error))
}

fn validate_runtime_catalog_chunks(
    storage: DslStorage<'_>,
    corpus: ProjectionBinding,
    runtime: &NativeDslRuntimeCatalogV1,
    work: &mut WorkBudget,
) -> Result<(), IndexError> {
    let chunks = runtime
        .dirty
        .iter()
        .map(|record| &record.doc_id)
        .chain(native_dsl::runtime_catalog_chunk_ids_v1(&runtime.catalog));
    require_catalog_chunk_membership(storage, corpus, chunks, work)
}

fn require_catalog_chunk_membership<'a>(
    storage: DslStorage<'_>,
    corpus: ProjectionBinding,
    chunks: impl Iterator<Item = &'a ChunkId>,
    work: &mut WorkBudget,
) -> Result<(), IndexError> {
    let index = chunk_index(storage, corpus, work)?;
    for id in chunks {
        if storage
            .maps
            .lookup_object(index, &chunk_key(id), work)?
            .is_none()
        {
            return Err(invalid(
                "Native RuntimeMetadata doc_id is not present in the pinned lexical chunk universe",
            ));
        }
    }
    Ok(())
}

fn require_catalog_owner(
    storage: DslStorage<'_>,
    binding: &ProjectionBinding,
    work: &mut WorkBudget,
) -> Result<(), IndexError> {
    // A header-only catalog must never inherit file contributions.
    let owners = storage.maps.scan(binding.owners, None, 2, work)?;
    if owners.has_more || owners.entries.len() != 1 {
        return Err(invalid(
            "Native RuntimeMetadata publication requires one catalog owner",
        ));
    }
    Ok(())
}

fn read_private_binding(
    storage: DslStorage<'_>,
    reference: ObjectRef,
    source: SourceCut,
    work: &mut WorkBudget,
) -> Result<ProjectionBinding, IndexError> {
    let object = storage.objects.get(reference, work)?;
    let binding = decode_projection_binding(&object.payload, work)?;
    if object.registration.reference != reference
        || object.registration.children.as_slice() != binding.object_children().as_slice()
        || !native_dsl_binding(&binding)
        || binding.source != source
    {
        return Err(IndexError::FenceLost);
    }
    let object = storage.objects.get(binding.certificate, work)?;
    let certificate = decode_projection_certificate(&object.payload, work)?;
    if object.registration.reference != binding.certificate
        || object.registration.children.as_slice() != certificate.object_children().as_slice()
        || certificate.target_source != source
        || certificate.projection != binding.projection
        || certificate.producer != binding.producer
        || certificate.schema != binding.schema
        || certificate.producer_policy != binding.producer_policy
        || certificate.dependency_context != binding.dependency_context
    {
        return Err(IndexError::FenceLost);
    }
    Ok(binding)
}

fn with_prepared_corpus_source<T>(
    header: &NativeDslCorpusV1,
    source_producer: ProducerId,
    open_metadata: impl FnOnce() -> Result<T, IndexError>,
) -> Result<T, IndexError> {
    // Completeness scans the producer named by the header. An unrelated
    // producer may have an empty domain in an otherwise valid Source cut.
    if header.source_producer != source_producer {
        return Err(IndexError::FenceLost);
    }
    if !header.structural_ready {
        return Err(IndexError::SnapshotUnavailable);
    }
    open_metadata()
}

fn read_prepared_product_bindings(
    storage: DslStorage<'_>,
    source: SourceCut,
    source_producer: ProducerId,
    structural: ObjectRef,
    runtime_metadata: ObjectRef,
    work: &mut WorkBudget,
) -> Result<
    (
        ProjectionBinding,
        Decoded<NativeDslCorpusV1>,
        ProjectionBinding,
    ),
    IndexError,
> {
    let corpus = read_private_binding(storage, structural, source, work)?;
    let header = load_header::<NativeDslCorpusV1>(storage, corpus, work)?;
    let runtime_binding = with_prepared_corpus_source(&header.value, source_producer, || {
        read_private_binding(storage, runtime_metadata, source, work)
    })?;
    let scope = NativeDslScopeV1::for_pin(&header.value.pin);
    if corpus.projection != scope.projection(NativeDslKindV1::Structural)
        || runtime_binding.projection != scope.projection(NativeDslKindV1::RuntimeMetadata)
        || storage
            .maps
            .lookup_object(corpus.owners, CHUNK_INDEX, work)?
            .is_some()
    {
        return Err(IndexError::FenceLost);
    }
    require_catalog_owner(storage, &runtime_binding, work)?;
    Ok((corpus, header, runtime_binding))
}

pub(crate) fn seal_prepared_source_product(
    source: SourceCut,
    structural: ObjectRef,
    runtime_metadata: ObjectRef,
    context: &mut AttemptContext<'_>,
) -> Result<
    (
        ObjectRef,
        PrivateProductCatalogRowsV1,
        quanta_index_core::index::MemoryLease,
    ),
    IndexError,
> {
    let storage = DslStorage {
        objects: context.objects,
        maps: context.maps,
    };
    let work = &mut *context.budget;
    let (mut corpus, header, runtime_binding) = read_prepared_product_bindings(
        storage,
        source,
        context.attempt.operation.producer,
        structural,
        runtime_metadata,
        work,
    )?;
    let Decoded {
        value: runtime,
        _memory,
    } = load_header::<NativeDslPreparedRuntimeMetadataV1>(storage, runtime_binding, work)?;
    if runtime.corpus_certificate != corpus.certificate {
        return Err(IndexError::FenceLost);
    }
    native_dsl::validate_native_prepared_product_catalog_v1(
        &runtime.prepared_catalog,
        &header.value.pin,
        work.request(),
    )
    .map_err(|error| query_error(work, error))?;

    // Build the chunk index from the held Source files and attempt-owned writes.
    corpus.owners = seal_corpus(storage, &corpus, &header.value, context)?;
    require_catalog_chunk_membership(
        storage,
        corpus,
        runtime.prepared_catalog.referenced_chunks_v1(),
        context.budget,
    )?;
    let root = corpus
        .owners
        .0
        .ok_or_else(|| invalid("Native Structural seal is empty"))?;
    Ok((root, runtime.prepared_catalog, _memory))
}

/// Verify the immutable Source bindings and the attempt's already-sealed root.
/// The Catalog authenticates the first Product row and its two exact refs.
pub(crate) fn reopen_prepared_source_product(
    source: SourceCut,
    structural: ObjectRef,
    runtime_metadata: ObjectRef,
    sealed_root: ObjectRef,
    context: &mut AttemptContext<'_>,
) -> Result<(), IndexError> {
    let storage = DslStorage {
        objects: context.objects,
        maps: context.maps,
    };
    let work = &mut *context.budget;
    let (corpus, _header, _runtime) = read_prepared_product_bindings(
        storage,
        source,
        context.attempt.operation.producer,
        structural,
        runtime_metadata,
        work,
    )?;
    let header_key = owner_map_key(NATIVE_DSL_HEADER_OWNER_V1);
    let header_ref = storage
        .maps
        .lookup_object(corpus.owners, &header_key, work)?
        .ok_or(IndexError::FenceLost)?;
    let sealed = MapRoot(Some(sealed_root));
    if storage.maps.lookup_object(sealed, &header_key, work)? != Some(header_ref) {
        return Err(IndexError::FenceLost);
    }
    let (_, sealed_header) = chunk_index_seal(storage, sealed, work)?;
    if sealed_header != Some(header_ref) {
        return Err(IndexError::FenceLost);
    }
    Ok(())
}

fn same_dirty_records(
    previous: &[DirtyRecord],
    incoming: &[DirtyRecord],
    work: &WorkBudget,
) -> Result<bool, IndexError> {
    if previous.len() != incoming.len() {
        return Ok(false);
    }
    for (previous, incoming) in previous.iter().zip(incoming) {
        work.request()
            .checkpoint("native-runtime-metadata:dirty-replay")
            .map_err(|error| query_error(work, error))?;
        if previous != incoming {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(super) fn chunk_index(
    storage: DslStorage<'_>,
    corpus: ProjectionBinding,
    work: &mut WorkBudget,
) -> Result<MapRoot, IndexError> {
    let (index, sealed_header) = chunk_index_seal(storage, corpus.owners, work)?;
    let header = storage
        .maps
        .lookup_object(
            corpus.owners,
            &owner_map_key(NATIVE_DSL_HEADER_OWNER_V1),
            work,
        )?
        .ok_or_else(|| corrupt("Native Structural corpus header is absent"))?;
    if sealed_header != Some(header) {
        return Err(corrupt(
            "Native Structural chunk index seal differs from its corpus header",
        ));
    }
    Ok(index)
}

fn chunk_index_seal(
    storage: DslStorage<'_>,
    owners: MapRoot,
    work: &mut WorkBudget,
) -> Result<(MapRoot, Option<ObjectRef>), IndexError> {
    let index = storage
        .maps
        .lookup_object(owners, CHUNK_INDEX, work)?
        .map(|root| MapRoot(Some(root)))
        .ok_or(IndexError::RebuildRequired)?;
    let sealed_header = storage
        .maps
        .lookup_object(index, &CHUNK_INDEX_HEADER_KEY, work)?;
    Ok((index, sealed_header))
}

fn catalog_digest(
    batch: &RuntimeCatalogIngestBatch,
    work: &mut WorkBudget,
) -> Result<[u8; 32], IndexError> {
    canonical_batch_digest_with_progress_v1(batch, &mut |bytes| {
        work.charge(WorkUsage {
            bytes: u64::try_from(bytes).map_err(|_| IndexError::ResourceLimited)?,
            ..WorkUsage::default()
        })
    })
    .map_err(|error| match error {
        CanonicalBatchDigestProgressError::Progress(error) => error,
        CanonicalBatchDigestProgressError::Encode(error) => {
            IndexError::InvalidInput(error.to_string())
        }
    })
}

fn invalid(message: &str) -> IndexError {
    IndexError::InvalidInput(message.into())
}

#[cfg(test)]
mod header_shape_tests {
    use super::{
        AttemptContext, CHUNK_INDEX, CHUNK_INDEX_HEADER_KEY, DslStorage, GenerationPin,
        HeaderShape, IndexError, MapEdit, MapRoot, NativeDslCorpusV1, NativeDslKindV1,
        NativeDslScopeV1, ProducerId, ProjectionBinding, SourceCut, WorkBudget, chunk_index,
        owner_map_key, reopen_prepared_source_product, with_prepared_corpus_source,
    };
    use crate::native_read_session_transport::attempt_memory;
    use crate::native_resources::{NativeResourceLedger, NativeResourcePlan};
    use quanta_index_catalog::SqliteCatalog;
    use quanta_index_contract::{
        ChunkId, ManifestGeneration, PrivateProductCatalogRowsV1, RepoId, RevisionId,
        RuntimeCatalogIngestBatch, RuntimeSnapshotRecord,
        index::{OwnerMutationSet, ProjectionCertificate, ProjectionOwnerContribution},
        native_protocol::{
            NATIVE_DSL_HEADER_OWNER_V1, NATIVE_DSL_POLICY_V1, NATIVE_DSL_PRODUCER_V1,
            NATIVE_DSL_SCHEMA_V1, NativeDslPreparedRuntimeMetadataV1, NativeDslRuntimeCatalogV1,
        },
    };
    use quanta_index_core::index::{
        AttemptId, AttemptRef, CollectionId, Digest, ObjectRef, OperationKey, OwnerMutationDigest,
        RegisteredObject, SlotId, StreamId, TenantId, WorkLimits, WorkspaceKey, WorktreeId,
        effort::ResourceNeed,
        ports::{ImmutableObjectPort, ObjectWriteSink, PersistentMapPort},
    };
    use quanta_index_ipc::{decode_cbor_payload, encode_cbor_payload, stamp_batch_digest_v1};
    use quanta_index_storage::{FileObjectStore, FileScratchSpace};
    use sha2::{Digest as _, Sha256};
    use std::time::{Duration, Instant};

    struct FixtureMapSink;

    impl ObjectWriteSink for FixtureMapSink {
        fn reserve(&self, _object: &RegisteredObject) -> Result<(), IndexError> {
            Ok(())
        }

        fn installed(&self, _object: &RegisteredObject) -> Result<(), IndexError> {
            Ok(())
        }

        fn reserve_batch(&self, _objects: &[RegisteredObject]) -> Result<(), IndexError> {
            Ok(())
        }

        fn installed_batch(&self, _objects: &[RegisteredObject]) -> Result<(), IndexError> {
            Ok(())
        }
    }

    #[test]
    fn pending_product_reopens_legacy_metadata_with_the_original_structural_seal()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let catalog = SqliteCatalog::open(directory.path(), Duration::from_secs(1))?;
        let objects = FileObjectStore::open(directory.path().join("objects"))?;
        let scratch = FileScratchSpace::open_standalone(directory.path().join("scratch"), 1 << 20)?;
        let need = ResourceNeed {
            cpu_units: 1,
            io_bytes: 1 << 20,
            memory_bytes: 1 << 20,
            provider_units: 1,
        };
        let ledger = NativeResourceLedger::new(NativeResourcePlan {
            capacity: ResourceNeed {
                cpu_units: 8,
                io_bytes: 32 << 20,
                memory_bytes: 32 << 20,
                provider_units: 8,
            },
            control: need,
            interactive: need,
            core: need,
            enrichment: need,
        })?;
        let limits = WorkLimits {
            reads: 1_000,
            writes: 1_000,
            bytes: 16 << 20,
            mutations: 1_000,
        };
        let mut setup = WorkBudget::new(limits, Instant::now() + Duration::from_secs(10));
        setup.bind_memory_scope(Some(attempt_memory(&ledger)?));
        let source = SourceCut {
            owners: MapRoot(None),
            paths: MapRoot(None),
            frontiers: MapRoot(None),
        };
        let pin = GenerationPin::new(
            RepoId::new("prepared-repo")?,
            RevisionId::new("prepared-revision")?,
            ManifestGeneration::new(1),
        );
        let scope = NativeDslScopeV1::for_pin(&pin);
        let producer = ProducerId([11; 16]);
        let header_key = owner_map_key(NATIVE_DSL_HEADER_OWNER_V1);
        let put_map = |base, key: &[u8], object, work: &mut WorkBudget| {
            objects
                .apply(
                    base,
                    &[MapEdit::objects(key.to_vec(), None, Some(object))],
                    &FixtureMapSink,
                    work,
                )
                .map(|map| map.root)
        };
        let put_projection = |kind,
                              payload: &[u8],
                              work: &mut WorkBudget|
         -> Result<
            (ObjectRef, ProjectionBinding, ObjectRef),
            Box<dyn std::error::Error>,
        > {
            let certificate = ProjectionCertificate {
                projection: scope.projection(kind),
                producer: NATIVE_DSL_PRODUCER_V1,
                prior: None,
                target_source: source,
                schema: NATIVE_DSL_SCHEMA_V1,
                producer_policy: NATIVE_DSL_POLICY_V1,
                dependency_context: source.input_context_digest()?,
                affected: OwnerMutationSet {
                    root: MapRoot(None),
                    count: 0,
                    digest: OwnerMutationDigest::default().finish(),
                },
            };
            let output = objects.put(payload, &[], work)?.reference;
            let contribution = ProjectionOwnerContribution {
                projection: certificate.projection,
                producer: certificate.producer,
                owner: NATIVE_DSL_HEADER_OWNER_V1,
                source_owner: None,
                source: None,
                dependency_stamp: Digest(Sha256::digest(payload).into()),
                output: Some(output),
            };
            let owner = objects
                .put(
                    &serde_json::to_vec(&contribution)?,
                    &contribution.object_children(),
                    work,
                )?
                .reference;
            let binding = ProjectionBinding {
                projection: certificate.projection,
                producer: certificate.producer,
                owners: put_map(MapRoot(None), &header_key, owner, work)?,
                source,
                schema: certificate.schema,
                producer_policy: certificate.producer_policy,
                dependency_context: certificate.dependency_context,
                certificate: objects
                    .put(
                        &serde_json::to_vec(&certificate)?,
                        &certificate.object_children(),
                        work,
                    )?
                    .reference,
            };
            let reference = objects
                .put(
                    &serde_json::to_vec(&binding)?,
                    &binding.object_children(),
                    work,
                )?
                .reference;
            Ok((reference, binding, owner))
        };
        let corpus = encode_cbor_payload(&NativeDslCorpusV1 {
            pin: pin.clone(),
            source_producer: producer,
            structural_ready: true,
        })?;
        let (structural, binding, original_header) =
            put_projection(NativeDslKindV1::Structural, &corpus, &mut setup)?;
        let mut legacy = NativeDslRuntimeCatalogV1 {
            corpus_certificate: binding.certificate,
            dirty: Vec::new(),
            catalog: RuntimeCatalogIngestBatch {
                repo_id: pin.repo_id.clone(),
                revision_id: pin.revision_id.clone(),
                generation: pin.manifest_generation,
                overlay_epoch_ms: 70,
                batch_digest: String::new(),
                producer_head_applied_at_ms: 72,
                generation_materialized_at_ms: 75,
                changed_entries: Vec::new(),
                facet_entries: Vec::new(),
                snapshot_entries: Vec::new(),
                affected_entries: Vec::new(),
                invalidated_by_entries: Vec::new(),
            },
        };
        stamp_batch_digest_v1(&mut legacy.catalog)?;
        let legacy = encode_cbor_payload(&legacy)?;
        assert!(decode_cbor_payload::<NativeDslPreparedRuntimeMetadataV1>(&legacy).is_err());
        let (runtime, _, foreign_header) =
            put_projection(NativeDslKindV1::RuntimeMetadata, &legacy, &mut setup)?;
        let sealed = |header, work: &mut WorkBudget| -> Result<ObjectRef, IndexError> {
            let index = put_map(MapRoot(None), &CHUNK_INDEX_HEADER_KEY, header, work)?
                .0
                .ok_or(IndexError::SnapshotUnavailable)?;
            put_map(binding.owners, CHUNK_INDEX, index, work)?
                .0
                .ok_or(IndexError::SnapshotUnavailable)
        };
        let expected_root = sealed(original_header, &mut setup)?;
        let replaced_root = sealed(foreign_header, &mut setup)?;
        let unsealed_index = put_map(
            MapRoot(None),
            &super::chunk_key(&ChunkId::new("old")),
            original_header,
            &mut setup,
        )?
        .0
        .ok_or(IndexError::SnapshotUnavailable)?;
        let unsealed_root = put_map(binding.owners, CHUNK_INDEX, unsealed_index, &mut setup)?
            .0
            .ok_or(IndexError::SnapshotUnavailable)?;
        drop(setup);
        let attempt = AttemptRef {
            operation: OperationKey {
                workspace: WorkspaceKey {
                    tenant: TenantId([1; 16]),
                    collection: CollectionId([2; 16]),
                    worktree: WorktreeId([3; 16]),
                    slot: SlotId([4; 16]),
                },
                epoch: 1,
                producer,
                stream: StreamId([6; 16]),
                stream_epoch: 1,
                sequence: 1,
            },
            attempt: AttemptId([9; 16]),
            fence: 1,
        };
        let mut read = WorkBudget::new(
            WorkLimits {
                writes: 0,
                mutations: 0,
                ..limits
            },
            Instant::now() + Duration::from_secs(10),
        );
        read.bind_memory_scope(Some(attempt_memory(&ledger)?));
        let mut context = AttemptContext {
            attempt,
            objects: &objects,
            maps: &objects,
            custody: &catalog,
            scratch: &scratch,
            budget: &mut read,
        };
        let storage = DslStorage {
            objects: &objects,
            maps: &objects,
        };
        for (root, valid) in [
            (expected_root, true),
            (replaced_root, false),
            (unsealed_root, false),
        ] {
            let corpus = ProjectionBinding {
                owners: MapRoot(Some(root)),
                ..binding
            };
            match chunk_index(storage, corpus, context.budget) {
                Ok(_) if valid => {}
                Err(IndexError::CorruptObject(_)) if !valid => {}
                other => {
                    return Err(format!("unexpected Structural chunk index seal: {other:?}").into());
                }
            }
        }
        reopen_prepared_source_product(source, structural, runtime, expected_root, &mut context)?;
        assert_eq!(
            reopen_prepared_source_product(
                source,
                structural,
                runtime,
                replaced_root,
                &mut context
            ),
            Err(IndexError::FenceLost)
        );
        Ok(())
    }

    #[test]
    fn prepared_corpus_requires_original_source_producer() -> Result<(), Box<dyn std::error::Error>>
    {
        let source_producer = ProducerId([11; 16]);
        let mut header = NativeDslCorpusV1 {
            pin: GenerationPin::new(
                RepoId::new("prepared-repo")?,
                RevisionId::new("prepared-revision")?,
                ManifestGeneration::new(1),
            ),
            source_producer,
            structural_ready: true,
        };
        let metadata_reads = std::cell::Cell::new(0);
        let open_missing_metadata = || -> Result<(), IndexError> {
            metadata_reads.set(metadata_reads.get() + 1);
            Err(IndexError::Storage(
                "missing RuntimeMetadata binding".into(),
            ))
        };

        header.source_producer = ProducerId([12; 16]);
        assert_eq!(
            with_prepared_corpus_source(&header, source_producer, &open_missing_metadata),
            Err(IndexError::FenceLost)
        );
        header.source_producer = source_producer;
        header.structural_ready = false;
        assert_eq!(
            with_prepared_corpus_source(&header, source_producer, &open_missing_metadata),
            Err(IndexError::SnapshotUnavailable)
        );
        assert_eq!(metadata_reads.get(), 0);

        header.structural_ready = true;
        assert_eq!(
            with_prepared_corpus_source(&header, source_producer, open_missing_metadata),
            Err(IndexError::Storage(
                "missing RuntimeMetadata binding".into()
            ))
        );
        assert_eq!(metadata_reads.get(), 1);
        Ok(())
    }

    #[test]
    fn prepared_runtime_metadata_carries_product_rows_without_completion_fields()
    -> Result<(), Box<dyn std::error::Error>> {
        let document = ChunkId::new("prepared-document");
        let prepared = NativeDslPreparedRuntimeMetadataV1 {
            corpus_certificate: ObjectRef(Digest([15; 32])),
            prepared_catalog: PrivateProductCatalogRowsV1 {
                repo_id: RepoId::new("prepared-repo")?,
                revision_id: RevisionId::new("prepared-revision")?,
                generation: ManifestGeneration::new(1),
                overlay_epoch_ms: 70,
                facet_entries: Vec::new(),
                snapshot_entries: vec![RuntimeSnapshotRecord {
                    name: "prepared-snapshot".into(),
                    doc_ids: vec![document.clone()],
                }],
                affected_entries: Vec::new(),
                invalidated_by_entries: Vec::new(),
            },
        };
        let prepared_bytes = encode_cbor_payload(&prepared)?;
        let reopened: NativeDslPreparedRuntimeMetadataV1 = decode_cbor_payload(&prepared_bytes)?;
        assert_eq!(reopened, prepared);
        assert_eq!(
            reopened
                .prepared_catalog
                .referenced_chunks_v1()
                .collect::<Vec<_>>(),
            vec![&document],
        );
        assert!(decode_cbor_payload::<NativeDslRuntimeCatalogV1>(&prepared_bytes).is_err());

        let mut mislabeled = serde_json::to_value(&prepared)?;
        mislabeled["prepared_catalog"]["generation_materialized_at_ms"] = serde_json::json!(75);
        assert!(serde_json::from_value::<NativeDslPreparedRuntimeMetadataV1>(mislabeled).is_err());

        let rows = prepared.prepared_catalog;
        let published = NativeDslRuntimeCatalogV1 {
            corpus_certificate: prepared.corpus_certificate,
            dirty: Vec::new(),
            catalog: RuntimeCatalogIngestBatch {
                repo_id: rows.repo_id,
                revision_id: rows.revision_id,
                generation: rows.generation,
                overlay_epoch_ms: rows.overlay_epoch_ms,
                batch_digest: String::new(),
                producer_head_applied_at_ms: 72,
                generation_materialized_at_ms: 75,
                changed_entries: Vec::new(),
                facet_entries: rows.facet_entries,
                snapshot_entries: rows.snapshot_entries,
                affected_entries: rows.affected_entries,
                invalidated_by_entries: rows.invalidated_by_entries,
            },
        };
        let published_bytes = encode_cbor_payload(&published)?;
        let reopened: NativeDslRuntimeCatalogV1 = decode_cbor_payload(&published_bytes)?;
        assert_eq!(reopened, published);
        assert!(
            decode_cbor_payload::<NativeDslPreparedRuntimeMetadataV1>(&published_bytes).is_err()
        );
        Ok(())
    }

    #[test]
    fn header_shape_preserves_map_defaults_null_and_positional_fields() {
        for (wire, pin, catalog) in [
            (r#"{}"#, false, false),
            (r#"{"pin":null,"catalog":null}"#, false, false),
            (r#"{"pin":{"value":1},"future":[1,2]}"#, true, false),
            (r#"{"catalog":{"value":2}}"#, false, true),
            (r#"[null,null]"#, false, false),
            (r#"[{"value":1},null]"#, true, false),
        ] {
            let shape: HeaderShape = serde_json::from_str(wire).expect("header shape");
            assert_eq!(shape.pin.is_some(), pin, "{wire}");
            assert_eq!(shape.catalog.is_some(), catalog, "{wire}");
        }
        for wire in [
            r#"{"pin":null,"pin":null}"#,
            r#"{"catalog":null,"catalog":null}"#,
            r#"[]"#,
            r#"[null]"#,
            r#"[null,null,null]"#,
        ] {
            assert!(serde_json::from_str::<HeaderShape>(wire).is_err(), "{wire}");
        }
    }
}
