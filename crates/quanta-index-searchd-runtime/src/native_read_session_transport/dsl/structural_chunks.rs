//! Enumerate the authenticated Structural corpus membership in owner order.

use quanta_index_contract::{
    ChunkId,
    index::ViewRef,
    native_protocol::{
        MAX_NATIVE_DSL_STRUCTURAL_CHUNK_BYTES_V1, MAX_NATIVE_DSL_STRUCTURAL_CHUNKS_PER_PAGE_V1,
        NativeDslStructuralChunkMemberV1, NativeDslStructuralChunkMemberV2,
        NativeDslStructuralChunksCursorV1, NativeDslStructuralChunksPageV1,
        NativeDslStructuralChunksPageV2,
    },
};
use quanta_index_core::index::MapRoot;

use super::*;

const OWNER_SCAN_LIMIT: u32 = 32;

pub(in super::super) fn structural_chunks_page(
    dispatcher: &NativeDispatcher,
    ticket: &ReadTicket,
    attempt: &TicketReadAttempt<'_>,
    session: NativeReadSessionId,
    scope: &NativeDslScopeV1,
    after: Option<NativeDslStructuralChunksCursorV1>,
    work: &mut WorkBudget,
) -> Result<NativeReply, IndexError> {
    structural_chunks_page_impl::<NativeDslStructuralChunkMemberV1>(
        dispatcher, ticket, attempt, session, scope, after, work,
    )
}

pub(in super::super) fn structural_chunks_page_v2(
    dispatcher: &NativeDispatcher,
    ticket: &ReadTicket,
    attempt: &TicketReadAttempt<'_>,
    session: NativeReadSessionId,
    scope: &NativeDslScopeV1,
    after: Option<NativeDslStructuralChunksCursorV1>,
    work: &mut WorkBudget,
) -> Result<NativeReply, IndexError> {
    structural_chunks_page_impl::<NativeDslStructuralChunkMemberV2>(
        dispatcher, ticket, attempt, session, scope, after, work,
    )
}

trait StructuralChunkRow: Sized {
    const SOURCE_PATH: bool;
    fn row(owner: OwnerKey, chunk_id: ChunkId, source_path: String) -> Self;
    fn reply(
        session: NativeReadSessionId,
        view: ViewRef,
        source: SourceCut,
        projection: ObjectRef,
        structural_certificate: ObjectRef,
        chunks: Vec<Self>,
        after: Option<NativeDslStructuralChunksCursorV1>,
    ) -> NativeIndexResponse;
}

impl StructuralChunkRow for NativeDslStructuralChunkMemberV1 {
    const SOURCE_PATH: bool = false;
    fn row(owner: OwnerKey, chunk_id: ChunkId, _source_path: String) -> Self {
        Self { owner, chunk_id }
    }
    fn reply(
        session: NativeReadSessionId,
        view: ViewRef,
        source: SourceCut,
        projection: ObjectRef,
        structural_certificate: ObjectRef,
        chunks: Vec<Self>,
        after: Option<NativeDslStructuralChunksCursorV1>,
    ) -> NativeIndexResponse {
        NativeIndexResponse::DslStructuralChunksPageV1(NativeDslStructuralChunksPageV1 {
            session,
            view,
            source,
            projection,
            structural_certificate,
            chunks,
            after,
        })
    }
}

impl StructuralChunkRow for NativeDslStructuralChunkMemberV2 {
    const SOURCE_PATH: bool = true;
    fn row(owner: OwnerKey, chunk_id: ChunkId, source_path: String) -> Self {
        Self {
            owner,
            chunk_id,
            source_path,
        }
    }
    fn reply(
        session: NativeReadSessionId,
        view: ViewRef,
        source: SourceCut,
        projection: ObjectRef,
        structural_certificate: ObjectRef,
        chunks: Vec<Self>,
        after: Option<NativeDslStructuralChunksCursorV1>,
    ) -> NativeIndexResponse {
        NativeIndexResponse::DslStructuralChunksPageV2(NativeDslStructuralChunksPageV2 {
            session,
            view,
            source,
            projection,
            structural_certificate,
            chunks,
            after,
        })
    }
}

fn structural_chunks_page_impl<T: StructuralChunkRow>(
    dispatcher: &NativeDispatcher,
    ticket: &ReadTicket,
    attempt: &TicketReadAttempt<'_>,
    session: NativeReadSessionId,
    scope: &NativeDslScopeV1,
    after: Option<NativeDslStructuralChunksCursorV1>,
    work: &mut WorkBudget,
) -> Result<NativeReply, IndexError> {
    let admission = work.admit_structural_request_v1(structural_work_limit(dispatcher, work))?;
    let budget = admission.request();
    let (projection, corpus) = binding(
        dispatcher,
        ticket,
        attempt,
        scope,
        NativeDslKindV1::Structural,
        work,
    )?;
    let view = ticket.view().identity;
    let source = ticket.view().source;
    let structural_certificate = corpus.certificate;
    if after.is_some_and(|cursor| {
        cursor.view != view
            || cursor.projection != projection
            || cursor.structural_certificate != structural_certificate
            || cursor.owner == NATIVE_DSL_HEADER_OWNER_V1
    }) {
        return Err(IndexError::InvalidInput(
            "Native Structural chunk cursor binding differs".into(),
        ));
    }
    let cursor = |owner, chunk_offset| NativeDslStructuralChunksCursorV1 {
        view,
        projection,
        structural_certificate,
        owner,
        chunk_offset,
    };
    let storage = DslStorage {
        objects: dispatcher.objects.as_ref(),
        maps: dispatcher.objects.as_ref(),
    };
    let head = load_header_with_budget::<NativeDslCorpusV1>(storage, corpus, Some(budget), work)?;
    if !scope.matches_pin(&head.value.pin) {
        return Err(IndexError::SnapshotUnavailable);
    }
    budget
        .charge_structural_work_v1(1, "structural:roster-chunk-index")
        .map_err(|error| query_error(work, error))?;
    let chunk_index = publication::chunk_index(storage, corpus, work)?;
    let slot = NativeReply::reserve_canonical(|bytes| {
        dispatcher
            .resources
            .reserve_response_memory(bytes)
            .map(Some)
    })?;
    let row_bytes = MAX_NATIVE_DSL_STRUCTURAL_CHUNKS_PER_PAGE_V1 * std::mem::size_of::<T>();
    let backing = dispatcher
        .resources
        .reserve_response_memory((MAX_NATIVE_DSL_STRUCTURAL_CHUNK_BYTES_V1 + row_bytes) as u64)?;
    let mut page = ChunkPage {
        storage,
        corpus,
        header: &head.value,
        chunk_index,
        budget,
        chunks: Vec::new(),
        bytes: 0,
    };
    page.chunks
        .try_reserve_exact(MAX_NATIVE_DSL_STRUCTURAL_CHUNKS_PER_PAGE_V1)
        .map_err(|_| IndexError::ResourceLimited)?;
    if page.chunks.capacity() > MAX_NATIVE_DSL_STRUCTURAL_CHUNKS_PER_PAGE_V1 {
        return Err(IndexError::ResourceLimited);
    }
    let after_key = after.map(|cursor| owner_map_key(cursor.owner));
    let next = 'scan: {
        if let Some(previous) = after {
            budget
                .charge_structural_work_v1(1, "structural:roster-resume")
                .map_err(|error| query_error(work, error))?;
            let reference = storage
                .maps
                .lookup_object(corpus.owners, &owner_map_key(previous.owner), work)?
                .ok_or_else(|| {
                    IndexError::InvalidInput("Native Structural cursor owner is absent".into())
                })?;
            if let Some(offset) = previous.chunk_offset {
                if let Some(next) = page.append_file(previous.owner, reference, offset, work)? {
                    break 'scan Some(cursor(previous.owner, Some(next)));
                }
            }
        }
        budget
            .charge_structural_work_v1(1, "structural:roster-scan")
            .map_err(|error| query_error(work, error))?;
        let rows = storage.maps.scan(
            corpus.owners,
            after_key.as_ref().map(|key| key.as_slice()),
            OWNER_SCAN_LIMIT,
            work,
        )?;
        let has_more = rows.has_more;
        let mut previous_owner = after.map(|cursor| cursor.owner);
        for row in rows.cursor() {
            budget
                .charge_structural_work_v1(1, "structural:roster-owner")
                .map_err(|error| query_error(work, error))?;
            let (key, reference) = row.object_parts()?;
            if key.as_slice() == publication::CHUNK_INDEX
                || key.as_slice() == owner_map_key(NATIVE_DSL_HEADER_OWNER_V1)
            {
                continue;
            }
            let owner = owner_from_map_key(key)?;
            if let Some(next) = page.append_file(owner, *reference, 0, work)? {
                break 'scan Some(cursor(owner, Some(next)));
            }
            previous_owner = Some(owner);
        }
        if has_more {
            Some(cursor(
                previous_owner.ok_or_else(|| corrupt("Structural owner scan made no progress"))?,
                None,
            ))
        } else {
            None
        }
    };
    if next.is_some() && next == after {
        return Err(corrupt("Native Structural chunk scan made no progress"));
    }
    work.checkpoint()?;
    Ok(slot.finish_with_extra_memory(
        T::reply(
            session,
            view,
            source,
            projection,
            structural_certificate,
            page.chunks,
            next,
        ),
        Some(backing),
    ))
}

struct ChunkPage<'a, T: StructuralChunkRow> {
    storage: DslStorage<'a>,
    corpus: ProjectionBinding,
    header: &'a NativeDslCorpusV1,
    chunk_index: MapRoot,
    budget: &'a RequestBudgetV1,
    chunks: Vec<T>,
    bytes: usize,
}

impl<T: StructuralChunkRow> ChunkPage<'_, T> {
    fn append_file(
        &mut self,
        owner: OwnerKey,
        reference: ObjectRef,
        offset: u32,
        work: &mut WorkBudget,
    ) -> Result<Option<u32>, IndexError> {
        let record = contribution(self.storage, self.corpus, owner, reference, work)?;
        if record
            .source_owner
            .map(quanta_index_contract::native_protocol::native_dsl_file_owner_v1)
            != Some(owner)
        {
            return Err(corrupt(
                "Native Structural chunk owner differs from its Source owner",
            ));
        }
        let output = load_output_with_budget_at_stage(
            self.storage,
            record,
            Some(self.budget),
            "structural:roster-file-hash",
            work,
        )?;
        self.budget
            .charge_structural_work_v1(
                u64::try_from(output.payload.len().div_ceil(1024)).unwrap_or(u64::MAX),
                "structural:roster-file-decode",
            )
            .map_err(|error| query_error(work, error))?;
        let file = decode::<NativeDslFileV1>(&output, work)?;
        if offset != 0 && offset as usize >= file.value.chunks.len() {
            return Err(IndexError::InvalidInput(
                "Native Structural cursor offset is past its owner".into(),
            ));
        }
        let source = if T::SOURCE_PATH && !file.value.chunks.is_empty() {
            self.budget
                .charge_structural_work_v1(1, "structural:roster-source")
                .map_err(|error| query_error(work, error))?;
            let source = read_corpus_source_record(
                self.storage,
                self.corpus.source,
                record,
                self.header,
                work,
            )?;
            if !quanta_index_contract::index::is_canonical_source_path(&source.path) {
                return Err(corrupt("Native Structural roster Source path is invalid"));
            }
            Some(source)
        } else {
            None
        };
        for (index, chunk) in file
            .value
            .chunks
            .into_iter()
            .enumerate()
            .skip(offset as usize)
        {
            if source
                .as_ref()
                .is_some_and(|source| chunk.repo_relative_path.as_str() != source.path.as_str())
            {
                return Err(corrupt(
                    "Native Structural chunk path differs from its Source record",
                ));
            }
            let text = chunk.chunk_id.into_inner();
            let path = if T::SOURCE_PATH {
                chunk.repo_relative_path.into_inner()
            } else {
                String::new()
            };
            let text_capacity = text
                .capacity()
                .checked_add(path.capacity())
                .ok_or(IndexError::ResourceLimited)?;
            if text_capacity > MAX_NATIVE_DSL_STRUCTURAL_CHUNK_BYTES_V1 {
                return Err(IndexError::ResourceLimited);
            }
            if self.chunks.len() == MAX_NATIVE_DSL_STRUCTURAL_CHUNKS_PER_PAGE_V1
                || text_capacity > MAX_NATIVE_DSL_STRUCTURAL_CHUNK_BYTES_V1 - self.bytes
            {
                return u32::try_from(index)
                    .map(Some)
                    .map_err(|_| IndexError::ResourceLimited);
            }
            let identity_bytes = text
                .len()
                .checked_add(path.len())
                .ok_or(IndexError::ResourceLimited)?;
            let identity_work = u64::try_from(identity_bytes.div_ceil(1024)).unwrap_or(u64::MAX);
            self.budget
                .charge_structural_work_v1(identity_work.saturating_add(1), "structural:roster-row")
                .map_err(|error| query_error(work, error))?;
            work.charge(WorkUsage {
                bytes: (identity_bytes + std::mem::size_of::<OwnerKey>()) as u64,
                ..WorkUsage::default()
            })?;
            let id = ChunkId::new(text);
            if self.storage.maps.lookup_object(
                self.chunk_index,
                &publication::chunk_key(&id),
                work,
            )? != Some(reference)
            {
                return Err(corrupt(
                    "Native Structural chunk index differs from its owner",
                ));
            }
            self.bytes += text_capacity;
            self.chunks.push(T::row(owner, id, path));
        }
        Ok(None)
    }
}
