//! Type-specific, bounded decoding for one-shot Native publication replies.
//!
//! The IPC layer already owns the admitted raw response body. This decoder
//! accepts only publication variants before asking Serde to decode a payload.

use std::{fmt, io::Cursor};

use quanta_index_contract::{
    index::{
        CatalogView, ImmutableOperation, IngressRef, MapRoot, ObjectRef, OperationReply,
        OperationStatus, OwnerMutationSet, SubmitOutcome, ViewRef,
    },
    native_protocol::{
        MAX_NATIVE_DSL_STRUCTURAL_CHUNK_BYTES_V1, MAX_NATIVE_DSL_STRUCTURAL_CHUNKS_PER_PAGE_V1,
        MAX_NATIVE_SOURCE_OWNER_LOOKUP, NativeDslStructuralChunkMemberV1,
        NativeDslStructuralChunkMemberV2, NativeIndexErrorCode, NativeIndexResponse,
        NativeIndexResponseEnvelope, NativeIndexWireError, NativeProducerProjectionOwnerV1,
        NativeProjectionOwnerBinding, NativeProjectionOwnerLookup, NativeProjectionRead,
        NativeSealedDslSubmitV1, NativeSourceOwnerBinding, NativeSourceOwnerLookup,
        NativeStubReply, SourceStageReplayReceiptV1,
    },
};
use serde::de::{self, EnumAccess, MapAccess, SeqAccess, VariantAccess, Visitor};

use super::NativeUdsError;

pub(super) const MAX_PUBLICATION_SOURCE_REFS: usize = super::MAX_NATIVE_STAGE_SOURCES_INPUTS;
const SOURCE_REFS_BOUND_ERROR: &str = "source reference count exceeds native bound";
pub(super) const MAX_PUBLICATION_ERROR_MESSAGE_BYTES: usize = 4096;
// The longest current publication field or enum identifier is shorter than
// 32 bytes. A longer token is not produced by the canonical wire encoder.
const MAX_PUBLICATION_IDENTIFIER_BYTES: usize = 32;
const MAX_PUBLICATION_CBOR_DEPTH: usize = 32;
// Preflight admits only bounded identifiers. The response variant visitor
// uses a fixed rejection message so its diagnostic stays bounded as tags grow.
const MAX_PUBLICATION_DIAGNOSTIC_BYTES: usize = 512;
const MAX_STUB_REPLY_BODY_BYTES: usize = 1 << 20;
const MAX_STUB_EDITS: u64 = 64;
const MAX_STUB_REPLACEMENT_BYTES: u64 = 256 << 10;

pub(super) fn decoded_retained_limit() -> Result<u64, NativeUdsError> {
    use quanta_index_contract::native_protocol::{
        NativeProducerProjectionOwnerPageV1, NativeProducerSourceOwner, NativeProducerSourcePage,
    };
    let references = MAX_PUBLICATION_SOURCE_REFS
        .checked_mul(std::mem::size_of::<ObjectRef>())
        .ok_or_else(|| NativeUdsError::Protocol("publication reply memory overflow".into()))?;
    let owner_rows = MAX_NATIVE_SOURCE_OWNER_LOOKUP
        .checked_mul(std::mem::size_of::<NativeSourceOwnerBinding>())
        .ok_or_else(|| NativeUdsError::Protocol("publication reply memory overflow".into()))?;
    let projection_rows = MAX_NATIVE_SOURCE_OWNER_LOOKUP
        .checked_mul(std::mem::size_of::<NativeProjectionOwnerBinding>())
        .and_then(|value| value.checked_mul(2))
        .and_then(|value| value.checked_add(std::mem::size_of::<NativeProjectionOwnerLookup>()))
        .ok_or_else(|| NativeUdsError::Protocol("projection-owner reply memory overflow".into()))?;
    let owner_page = MAX_NATIVE_SOURCE_OWNER_LOOKUP
        .checked_mul(
            std::mem::size_of::<NativeProducerSourceOwner>()
                .max(std::mem::size_of::<NativeProducerProjectionOwnerV1>()),
        )
        .and_then(|value| value.checked_mul(2))
        .and_then(|value| {
            value.checked_add(
                std::mem::size_of::<NativeProducerSourcePage>()
                    .max(std::mem::size_of::<NativeProducerProjectionOwnerPageV1>()),
            )
        })
        .ok_or_else(|| NativeUdsError::Protocol("producer owner page memory overflow".into()))?;
    // The Published History reply owns repo/revision strings for at most two
    // cuts. Allow spare String capacity just as for retained query replies.
    let history_identities = 4
        * (quanta_index_contract::RepoId::MAX_UTF8_BYTES_V1
            + quanta_index_contract::RevisionId::MAX_UTF8_BYTES_V1);
    u64::try_from(
        references
            .max(owner_rows)
            .max(projection_rows)
            .max(owner_page)
            .max(history_identities)
            .max(MAX_PUBLICATION_ERROR_MESSAGE_BYTES),
    )
    .map_err(|_error| NativeUdsError::Protocol("publication reply memory overflow".into()))
}

pub(super) fn stub_decoded_retained_limit() -> Result<u64, NativeUdsError> {
    let edits = usize::try_from(MAX_STUB_EDITS)
        .map_err(|error| NativeUdsError::Protocol(format!("Stub edit bound overflow: {error}")))?;
    let replacements = usize::try_from(MAX_STUB_REPLACEMENT_BYTES).map_err(|error| {
        NativeUdsError::Protocol(format!("Stub replacement bound overflow: {error}"))
    })?;
    let edit_bytes = edits
        .checked_mul(std::mem::size_of::<
            quanta_index_contract::native_protocol::NativeStubByteEdit,
        >())
        .and_then(|bytes| bytes.checked_mul(2))
        .ok_or_else(|| NativeUdsError::Protocol("Stub decoded charge overflow".into()))?;
    u64::try_from(
        replacements
            .checked_mul(2)
            .and_then(|value| value.checked_add(edit_bytes))
            .and_then(|value| {
                MAX_PUBLICATION_ERROR_MESSAGE_BYTES
                    .checked_add(64)
                    .and_then(|overhead| value.checked_add(overhead))
            })
            .ok_or_else(|| NativeUdsError::Protocol("Stub decoded charge overflow".into()))?,
    )
    .map_err(|error| NativeUdsError::Protocol(format!("Stub decoded charge overflow: {error}")))
}

pub(super) fn parser_temporary_limit() -> Result<u64, NativeUdsError> {
    // One canonical String map/enum identifier can remain live at each
    // recursive level. Every known identifier is <=32 bytes and is copied in
    // one Ciborium scratch chunk; a failure may additionally format one
    // bounded Serde diagnostic. Error messages and History repo/revision
    // strings have separate retained output charges.
    let bytes = MAX_PUBLICATION_CBOR_DEPTH
        .checked_add(1)
        .and_then(|levels| levels.checked_mul(MAX_PUBLICATION_IDENTIFIER_BYTES))
        .and_then(|identifiers| identifiers.checked_add(MAX_PUBLICATION_DIAGNOSTIC_BYTES))
        .ok_or_else(|| NativeUdsError::Protocol("parser memory overflow".into()))?;
    u64::try_from(bytes).map_err(|_error| NativeUdsError::Protocol("parser memory overflow".into()))
}

#[cfg(test)]
pub(super) fn decode(bytes: &[u8]) -> Result<NativeIndexResponseEnvelope, NativeUdsError> {
    decode_with_mode(bytes, false)
}

#[cfg(test)]
pub(super) fn decode_stub(bytes: &[u8]) -> Result<NativeIndexResponseEnvelope, NativeUdsError> {
    if bytes.len() > MAX_STUB_REPLY_BODY_BYTES {
        return Err(NativeUdsError::Protocol(
            "Stub reply exceeds admitted body bound".into(),
        ));
    }
    decode_with_mode(bytes, true)
}

#[cfg(test)]
fn decode_with_mode(
    bytes: &[u8],
    allow_stub: bool,
) -> Result<NativeIndexResponseEnvelope, NativeUdsError> {
    let mode = if allow_stub {
        ReplyMode::Stub
    } else {
        ReplyMode::Publication
    };
    prepare(bytes, mode)?.decode()
}

/// Allocation-free preflight result; it borrows the already admitted raw owner.
/// No alternate response representation or second CBOR decoder is introduced.
pub(super) struct PreparedReply<'a> {
    bytes: &'a [u8],
    decoded_bytes: u64,
}

impl PreparedReply<'_> {
    pub(super) fn decoded_retained_limit(&self) -> Result<u64, NativeUdsError> {
        Ok(self.decoded_bytes)
    }

    pub(super) fn decode(self) -> Result<NativeIndexResponseEnvelope, NativeUdsError> {
        let mut reader = Cursor::new(self.bytes);
        let envelope: PublicationEnvelope =
            ciborium::de::from_reader(&mut reader).map_err(|_error| {
                NativeUdsError::Protocol("malformed or unsupported Native publication reply".into())
            })?;
        let decoded_bytes = usize::try_from(reader.position()).map_err(|error| {
            NativeUdsError::Protocol(format!(
                "Native publication reply position overflow: {error}"
            ))
        })?;
        if decoded_bytes != self.bytes.len() {
            return Err(NativeUdsError::Protocol(
                "Native publication reply has trailing CBOR".into(),
            ));
        }
        Ok(envelope.0)
    }
}

fn read_size(value: usize) -> Result<u64, NativeUdsError> {
    u64::try_from(value)
        .map_err(|_overflow| NativeUdsError::Protocol("retained read backing overflow".into()))
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum ReplyMode {
    Publication,
    Stub,
    ReadSession,
    GraphQuery,
}

pub(super) fn prepare(bytes: &[u8], mode: ReplyMode) -> Result<PreparedReply<'_>, NativeUdsError> {
    let allow_stub = mode == ReplyMode::Stub;
    let allow_read = mode == ReplyMode::ReadSession;
    let allow_graph = mode == ReplyMode::GraphQuery;
    if allow_stub && bytes.len() > MAX_STUB_REPLY_BODY_BYTES {
        return Err(NativeUdsError::Protocol(
            "Stub reply exceeds admitted body bound".into(),
        ));
    }
    let mut scan = CborScan {
        bytes,
        offset: 0,
        allow_stub,
        allow_read,
        allow_graph,
        stub_replacement_bytes: 0,
        structural_chunk_text_bytes: 0,
        structural_chunks_v2: false,
        read_decoded_bytes: read_size(std::mem::size_of::<NativeIndexResponseEnvelope>())?,
    };
    scan.item(0, None, false)?;
    if scan.offset != bytes.len() {
        return Err(NativeUdsError::Protocol(
            "Native publication reply has trailing CBOR".into(),
        ));
    }
    let decoded_bytes = if allow_read || allow_graph {
        // Fixed fields are inline in the envelope. The scan includes every
        // dynamic vector/string, including the canonical Error.message.
        scan.read_decoded_bytes
    } else if allow_stub {
        stub_decoded_retained_limit()?
    } else {
        decoded_retained_limit()?
    };
    Ok(PreparedReply {
        bytes,
        decoded_bytes,
    })
}

#[cfg(test)]
fn preflight_canonical_cbor(bytes: &[u8], allow_stub: bool) -> Result<(), NativeUdsError> {
    let mode = if allow_stub {
        ReplyMode::Stub
    } else {
        ReplyMode::Publication
    };
    prepare(bytes, mode).map(|_| ())
}

struct CborScan<'a> {
    bytes: &'a [u8],
    offset: usize,
    allow_stub: bool,
    allow_read: bool,
    allow_graph: bool,
    read_decoded_bytes: u64,
    stub_replacement_bytes: u64,
    structural_chunk_text_bytes: u64,
    structural_chunks_v2: bool,
}

impl<'a> CborScan<'a> {
    fn byte(&mut self) -> Result<u8, NativeUdsError> {
        let byte =
            self.bytes.get(self.offset).copied().ok_or_else(|| {
                NativeUdsError::Protocol("truncated Native publication CBOR".into())
            })?;
        self.offset = self
            .offset
            .checked_add(1)
            .ok_or_else(|| NativeUdsError::Protocol("CBOR offset overflow".into()))?;
        Ok(byte)
    }

    fn take(&mut self, length: u64) -> Result<&'a [u8], NativeUdsError> {
        let length = usize::try_from(length)
            .map_err(|_error| NativeUdsError::Protocol("CBOR length overflow".into()))?;
        let end = self
            .offset
            .checked_add(length)
            .ok_or_else(|| NativeUdsError::Protocol("CBOR offset overflow".into()))?;
        let bytes = self
            .bytes
            .get(self.offset..end)
            .ok_or_else(|| NativeUdsError::Protocol("truncated Native publication CBOR".into()))?;
        self.offset = end;
        Ok(bytes)
    }

    fn argument(&mut self, additional: u8) -> Result<u64, NativeUdsError> {
        match additional {
            0..=23 => Ok(u64::from(additional)),
            24 => self.byte().map(u64::from),
            25 => {
                let bytes = self.take(2)?;
                let array: [u8; 2] = bytes.try_into().map_err(|_error| {
                    NativeUdsError::Protocol("invalid CBOR integer width".into())
                })?;
                Ok(u64::from(u16::from_be_bytes(array)))
            }
            26 => {
                let bytes = self.take(4)?;
                let array: [u8; 4] = bytes.try_into().map_err(|_error| {
                    NativeUdsError::Protocol("invalid CBOR integer width".into())
                })?;
                Ok(u64::from(u32::from_be_bytes(array)))
            }
            27 => {
                let bytes = self.take(8)?;
                let array: [u8; 8] = bytes.try_into().map_err(|_error| {
                    NativeUdsError::Protocol("invalid CBOR integer width".into())
                })?;
                Ok(u64::from_be_bytes(array))
            }
            28..=31 => Err(NativeUdsError::Protocol(
                "Native publication CBOR must use definite valid lengths".into(),
            )),
            _ => Err(NativeUdsError::Protocol("invalid CBOR argument".into())),
        }
    }

    fn map_key(&mut self) -> Result<&'a str, NativeUdsError> {
        let header = self.byte()?;
        if header >> 5 != 3 {
            return Err(NativeUdsError::Protocol(
                "Native publication CBOR map key is not text".into(),
            ));
        }
        let length = self.argument(header & 0x1f)?;
        if length
            > u64::try_from(MAX_PUBLICATION_IDENTIFIER_BYTES)
                .map_err(|_error| NativeUdsError::Protocol("identifier bound overflow".into()))?
        {
            return Err(NativeUdsError::Protocol(
                "Native publication identifier exceeds 32 bytes".into(),
            ));
        }
        let key = std::str::from_utf8(self.take(length)?)
            .map_err(|_error| NativeUdsError::Protocol("invalid CBOR map key UTF-8".into()))?;
        if !(known_identifier(key) || self.allow_graph && graph_identifier(key)) {
            return Err(NativeUdsError::Protocol(
                "unknown Native publication CBOR identifier".into(),
            ));
        }
        if !self.allow_read && read_identifier(key) {
            return Err(NativeUdsError::Protocol(
                "retained read is outside admitted publication reply".into(),
            ));
        }
        if !self.allow_stub && matches!(key, "Stub" | "Prepared") {
            return Err(NativeUdsError::Protocol(
                "Stub is outside admitted publication reply".into(),
            ));
        }
        if key == "DslStructuralChunksPageV2" {
            self.structural_chunks_v2 = true;
        }
        Ok(key)
    }

    fn item(
        &mut self,
        depth: usize,
        field: Option<&str>,
        in_published_history: bool,
    ) -> Result<(), NativeUdsError> {
        if depth > MAX_PUBLICATION_CBOR_DEPTH {
            return Err(NativeUdsError::Protocol(
                "Native publication CBOR nesting exceeds contract".into(),
            ));
        }
        let header = self.byte()?;
        let major = header >> 5;
        let value = self.argument(header & 0x1f)?;
        // The response envelope's payload is a map with the variant as its key.
        let in_published_history =
            in_published_history || (depth == 2 && field == Some("PublishedSourceHistoryV1"));
        match major {
            0 | 1 => Ok(()),
            2 if self.allow_stub && field == Some("replacement") => {
                self.charge_stub_replacement(value)?;
                let _skipped = self.take(value)?;
                Ok(())
            }
            2 => Err(NativeUdsError::Protocol(
                "Native publication CBOR byte strings are outside the canonical wire".into(),
            )),
            3 => {
                let history_identity =
                    in_published_history && matches!(field, Some("repo_id" | "revision_id"));
                let read_text = self.allow_read
                    && matches!(
                        field,
                        Some(
                            "message"
                                | "path"
                                | "repo_id"
                                | "revision_id"
                                | "repository"
                                | "repositories"
                                | "source_repo_id"
                                | "candidate_id"
                                | "metavariable"
                                | "pattern_kind"
                                | "matched_node"
                                | "chunk_id"
                                | "source_path"
                                | "snippet"
                                | "text"
                        )
                    )
                    || self.allow_graph
                        && (field == Some("message") || field.is_some_and(graph_text_field));
                let limit = if field == Some("message") {
                    MAX_PUBLICATION_ERROR_MESSAGE_BYTES
                } else if (self.allow_read || history_identity) && field == Some("revision_id") {
                    quanta_index_contract::RevisionId::MAX_UTF8_BYTES_V1
                } else if (self.allow_read || history_identity)
                    && matches!(
                        field,
                        Some("repo_id" | "repository" | "repositories" | "source_repo_id")
                    )
                {
                    quanta_index_contract::RepoId::MAX_UTF8_BYTES_V1
                } else if self.allow_read && matches!(field, Some("path" | "source_path")) {
                    super::MAX_SOURCE_PATH_BYTES
                } else if read_text {
                    self.bytes.len()
                } else if self.allow_stub && field == Some("language") {
                    64
                } else {
                    MAX_PUBLICATION_IDENTIFIER_BYTES
                };
                if value
                    > u64::try_from(limit)
                        .map_err(|_error| NativeUdsError::Protocol("text bound overflow".into()))?
                {
                    return Err(NativeUdsError::Protocol(
                        "Native publication text exceeds its typed bound".into(),
                    ));
                }
                if read_text {
                    if matches!(field, Some("chunk_id" | "source_path")) {
                        let limit = read_size(MAX_NATIVE_DSL_STRUCTURAL_CHUNK_BYTES_V1)?;
                        self.structural_chunk_text_bytes = self
                            .structural_chunk_text_bytes
                            .checked_add(value)
                            .filter(|total| *total <= limit)
                            .ok_or_else(|| {
                                NativeUdsError::Protocol(
                                    "Native Structural chunk IDs exceed their page text bound"
                                        .into(),
                                )
                            })?;
                    }
                    self.charge_read(value.max(8), 1)?;
                }
                let text = self.take(value)?;
                if field != Some("message")
                    && field != Some("language")
                    && !read_text
                    && !history_identity
                {
                    let identifier = std::str::from_utf8(text).map_err(|_error| {
                        NativeUdsError::Protocol("invalid CBOR identifier UTF-8".into())
                    })?;
                    if !(known_identifier(identifier)
                        || self.allow_graph && graph_identifier(identifier))
                        || (!self.allow_stub && matches!(identifier, "Stub" | "Prepared"))
                        || (!self.allow_read && read_identifier(identifier))
                    {
                        return Err(NativeUdsError::Protocol(
                            "unknown Native publication CBOR identifier".into(),
                        ));
                    }
                }
                Ok(())
            }
            4 => {
                if self.allow_read || self.allow_graph {
                    self.read_array(field, value)?;
                }
                if self.allow_stub && field == Some("edits") && value > MAX_STUB_EDITS {
                    return Err(NativeUdsError::Protocol(
                        "Stub edit count exceeds bound".into(),
                    ));
                }
                if self.allow_stub && field == Some("replacement") {
                    self.charge_stub_replacement(value)?;
                }
                if value
                    > u64::try_from(self.bytes.len().saturating_sub(self.offset))
                        .map_err(|_error| NativeUdsError::Protocol("array bound overflow".into()))?
                {
                    return Err(NativeUdsError::Protocol("CBOR array exceeds frame".into()));
                }
                let next = depth
                    .checked_add(1)
                    .ok_or_else(|| NativeUdsError::Protocol("CBOR depth overflow".into()))?;
                for _item in 0..value {
                    self.item(
                        next,
                        if field == Some("repositories") {
                            field
                        } else {
                            None
                        },
                        in_published_history,
                    )?;
                }
                Ok(())
            }
            5 => {
                let remaining = self.bytes.len().saturating_sub(self.offset);
                let minimum = value
                    .checked_mul(2)
                    .ok_or_else(|| NativeUdsError::Protocol("map bound overflow".into()))?;
                if minimum
                    > u64::try_from(remaining)
                        .map_err(|_error| NativeUdsError::Protocol("map bound overflow".into()))?
                {
                    return Err(NativeUdsError::Protocol("CBOR map exceeds frame".into()));
                }
                let next = depth
                    .checked_add(1)
                    .ok_or_else(|| NativeUdsError::Protocol("CBOR depth overflow".into()))?;
                for _entry in 0..value {
                    let key = self.map_key()?;
                    self.item(next, Some(key), in_published_history)?;
                }
                Ok(())
            }
            6 => Err(NativeUdsError::Protocol(
                "Native publication CBOR tag is outside the canonical wire".into(),
            )),
            7 if header & 0x1f <= 27 => Ok(()),
            7 => Err(NativeUdsError::Protocol("invalid CBOR simple value".into())),
            _ => Err(NativeUdsError::Protocol("invalid CBOR major type".into())),
        }
    }

    fn charge_read(&mut self, count: u64, size: usize) -> Result<(), NativeUdsError> {
        // Serde's Vec cautious size hint may grow geometrically. Include its
        // spare capacity, and String/byte-vector minimum allocation capacity.
        let bytes = count
            .checked_mul(read_size(size)?)
            .and_then(|bytes| bytes.checked_mul(2))
            .ok_or_else(|| NativeUdsError::Protocol("retained read backing overflow".into()))?;
        self.read_decoded_bytes = self
            .read_decoded_bytes
            .checked_add(bytes)
            .ok_or_else(|| NativeUdsError::Protocol("retained read backing overflow".into()))?;
        Ok(())
    }

    fn read_array(&mut self, field: Option<&str>, count: u64) -> Result<(), NativeUdsError> {
        use quanta_index_contract::{
            index::InstanceSpec,
            native_protocol::{
                MAX_NATIVE_READ_PROFILE_INSTANCES, MAX_NATIVE_SEMANTIC_TOP_K,
                MAX_NATIVE_SEMANTIC_VECTOR_ID_BYTES, MAX_NATIVE_TEXT_TOP_K,
                NATIVE_DSL_RUNTIME_CATALOG_PAGE_BYTES_V1, NativeDslRuntimeHitV1,
                NativeDslStructuralHitV1, NativeSemanticFileHit, NativeTextHit,
            },
        };
        let (limit, size) = match field {
            Some("edges") if self.allow_graph => (
                u64::from(quanta_index_contract::native_protocol::MAX_NATIVE_GRAPH_EDGES),
                std::mem::size_of::<quanta_index_contract::native_protocol::NativeGraphRow>(),
            ),
            Some("instances") => (
                read_size(MAX_NATIVE_READ_PROFILE_INSTANCES)?,
                std::mem::size_of::<InstanceSpec>(),
            ),
            // Text/Page rows and fused rows share the hits field; the largest
            // canonical row is conservative for each of those schemas.
            Some("hits" | "lexical_pool") => (
                u64::from(MAX_NATIVE_TEXT_TOP_K),
                std::mem::size_of::<NativeTextHit>().max(std::mem::size_of::<
                    quanta_index_contract::native_protocol::NativeHybridFileHit,
                >()),
            ),
            Some("dense_pool") => (
                u64::from(MAX_NATIVE_SEMANTIC_TOP_K),
                std::mem::size_of::<NativeSemanticFileHit>(),
            ),
            Some("Structural") => (
                u64::from(MAX_NATIVE_TEXT_TOP_K),
                std::mem::size_of::<NativeDslStructuralHitV1>(),
            ),
            Some("RuntimeMetadata") => (
                u64::from(MAX_NATIVE_TEXT_TOP_K),
                std::mem::size_of::<NativeDslRuntimeHitV1>(),
            ),
            Some("bindings") => (
                read_size(self.bytes.len())?,
                std::mem::size_of::<quanta_index_contract::StructuralBinding>(),
            ),
            Some("repositories") => (
                u64::from(MAX_NATIVE_TEXT_TOP_K),
                std::mem::size_of::<quanta_index_contract::RepoId>(),
            ),
            // One CodeSearch match per path-page row.
            Some("code_search") => (
                u64::from(MAX_NATIVE_TEXT_TOP_K),
                std::mem::size_of::<
                    Option<quanta_index_contract::native_protocol::NativeCodeSearchMatch>,
                >(),
            ),
            Some("vector_id") => (read_size(MAX_NATIVE_SEMANTIC_VECTOR_ID_BYTES)?, 1),
            Some("chunks") if self.allow_read => (
                read_size(MAX_NATIVE_DSL_STRUCTURAL_CHUNKS_PER_PAGE_V1)?,
                if self.structural_chunks_v2 {
                    std::mem::size_of::<NativeDslStructuralChunkMemberV2>()
                } else {
                    std::mem::size_of::<NativeDslStructuralChunkMemberV1>()
                },
            ),
            Some("bytes") if self.allow_read => {
                (u64::from(NATIVE_DSL_RUNTIME_CATALOG_PAGE_BYTES_V1), 1)
            }
            // Canonical fixed-size IDs/roots are inline fields, not heaps.
            Some("stream") => (16, 0),
            Some("input") => (32, 0),
            Some(
                "session"
                | "query"
                | "tenant"
                | "collection"
                | "worktree"
                | "slot"
                | "producer"
                | "stable_id"
                | "digest"
                | "payload_digest"
                | "profile"
                | "owners"
                | "paths"
                | "frontiers"
                | "projections"
                | "members"
                | "coverage"
                | "root"
                | "artifact"
                | "lexical_artifact"
                | "source"
                | "instance"
                | "text_instance"
                | "semantic_instance"
                | "kind"
                | "group"
                | "schema"
                | "policy"
                | "format"
                | "projection"
                | "structural_certificate"
                | "output"
                | "context"
                | "id"
                | "payload"
                | "input_digest"
                | "searchable"
                | "producer_context"
                | "derivation_policy"
                | "missing"
                | "previous_missing"
                | "member"
                | "snapshot_digest"
                | "replay_start"
                | "source_input"
                | "original"
                | "repo_commit_recency"
                | "file_contributor"
                | "predecessor_context",
            ) => (32, 0),
            _ => {
                return Err(NativeUdsError::Protocol(
                    "noncanonical retained read array".into(),
                ));
            }
        };
        if count > limit {
            return Err(NativeUdsError::Protocol(
                "retained read array exceeds typed bound".into(),
            ));
        }
        if size != 0 {
            self.charge_read(
                if matches!(field, Some("vector_id" | "bytes")) {
                    count.max(8)
                } else {
                    count
                },
                size,
            )?;
        }
        Ok(())
    }

    fn charge_stub_replacement(&mut self, value: u64) -> Result<(), NativeUdsError> {
        if value > 64 << 10 {
            return Err(NativeUdsError::Protocol(
                "Stub replacement exceeds per-edit bound".into(),
            ));
        }
        self.stub_replacement_bytes = self
            .stub_replacement_bytes
            .checked_add(value)
            .ok_or_else(|| NativeUdsError::Protocol("Stub replacement size overflow".into()))?;
        if self.stub_replacement_bytes > MAX_STUB_REPLACEMENT_BYTES {
            return Err(NativeUdsError::Protocol(
                "Stub replacement total exceeds bound".into(),
            ));
        }
        Ok(())
    }
}

fn graph_identifier(value: &str) -> bool {
    graph_text_field(value)
        || matches!(
            value,
            "Graph"
                | "edges"
                | "edge"
                | "target"
                | "source_supporters"
                | "supporters"
                | "payload_digest"
                | "exhaustive"
                | "Call"
                | "Import"
                | "Contains"
                | "OwnsChunk"
                | "DependsOn"
        )
}

fn graph_text_field(value: &str) -> bool {
    matches!(value, "File" | "Module" | "Symbol" | "Chunk")
}

fn read_identifier(value: &str) -> bool {
    matches!(
        value,
        "ReadSession"
            | "ReadSessionProfile"
            | "DslPageV1"
            | "DslRuntimeCatalogPageV1"
            | "DslStructuralChunksPageV1"
            | "DslStructuralChunksPageV2"
            | "chunks"
            | "chunk_id"
            | "source_path"
            | "HistoryCut"
            | "InitialHistoryCutV1"
            | "InitialHistoryCutV2"
            | "HistoryGeneration"
            | "TextRanked"
            | "TextRankedPage"
            | "TextPathRankedV1"
            | "TextPathPageV1"
            | "HybridFileRanked"
            | "code_search"
            | "excerpt"
    )
}

fn known_identifier(value: &str) -> bool {
    matches!(
        value,
        "ReadSession"
            | "ReadSessionProfile"
            | "DslPageV1"
            | "DslRuntimeCatalogPageV1"
            | "DslStructuralChunksPageV1"
            | "DslStructuralChunksPageV2"
            | "Structural"
            | "RuntimeMetadata"
            | "structural_certificate"
            | "total_bytes"
            | "chunks"
            | "chunk_id"
            | "source_path"
            | "chunk_offset"
            | "offset"
            | "bytes"
            | "candidate"
            | "candidate_id"
            | "bindings"
            | "metavariable"
            | "match_range"
            | "byte_start"
            | "byte_end"
            | "line_start"
            | "line_end"
            | "start_line"
            | "end_line"
            | "pattern_kind"
            | "matched_node"
            | "source_repo_id"
            | "snippet"
            | "window"
            | "returned"
            | "candidate_count"
            | "value"
            | "exact"
            | "at_least"
            | "HistoryCut"
            | "InitialHistoryCutV1"
            | "InitialHistoryCutV2"
            | "HistoryGeneration"
            | "member"
            | "source_input"
            | "predecessor_context"
            | "inputs"
            | "original"
            | "repo_commit_recency"
            | "file_contributor"
            | "cut"
            | "generation"
            | "repo_id"
            | "revision_id"
            | "durable_epoch"
            | "snapshot_digest"
            | "replay_start"
            | "TextRanked"
            | "TextRankedPage"
            | "TextPathRankedV1"
            | "TextPathPageV1"
            | "ranked"
            | "ranking"
            | "repositories"
            | "repository"
            | "previews"
            | "HybridFileRanked"
            | "Released"
            | "Settlement"
            | "Active"
            | "Closing"
            | "SettledAtSnapshot"
            | "Incomplete"
            | "expires_at_ms"
            | "state"
            | "status"
            | "has_remaining_target_pins"
            | "head"
            | "exact_floor"
            | "instances"
            | "instance"
            | "kind"
            | "group"
            | "activation"
            | "input_domain"
            | "policy"
            | "format"
            | "CoreRequired"
            | "AsyncCoverage"
            | "SourceLocal"
            | "matched"
            | "exhaustive"
            | "hits"
            | "path"
            | "score"
            | "artifact"
            | "remaining"
            | "after"
            | "query"
            | "text_instance"
            | "semantic_instance"
            | "lexical_artifact"
            | "lexical_matched"
            | "semantic_coverage"
            | "semantic_traversal"
            | "semantic_exhaustive"
            | "scanned_owners"
            | "skipped_stale"
            | "file_top_k"
            | "lexical_pool"
            | "dense_pool"
            | "projection_owner"
            | "vector_id"
            | "chunk"
            | "lexical_rank"
            | "dense_rank"
            | "desired"
            | "covered"
            | "searchable"
            | "Complete"
            | "Partial"
            | "previous_missing"
            | "missing"
            | "context"
            | "ExactExhausted"
            | "ExactCapped"
            | "Approximate"
            | "capped"
            | "id"
            | "input"
            | "producer_context"
            | "derivation_policy"
            | "input_digest"
            | "span"
            | "SourcePayload"
            | "ProjectionPayload"
            | "RenderedMember"
            | "start_byte"
            | "end_byte"
            | "ordinal"
            | "request_id"
            | "payload"
            | "Created"
            | "Staged"
            | "Submitted"
            | "View"
            | "PublishedViewMetadata"
            | "OperationRequestIdentityV1"
            | "PublishedSourceSealV1"
            | "PublishedSourceHistoryV1"
            | "prior_profile"
            | "published_profile"
            | "predecessor"
            | "published"
            | "generation_inputs"
            | "role"
            | "prepared_claim_digest"
            | "staged_snapshot"
            | "input_context_digest"
            | "published_view"
            | "RootScopedView"
            | "CandidateInstallationV1"
            | "cursor"
            | "config_sha256"
            | "descriptor"
            | "member_binding"
            | "root_nonce"
            | "root_device"
            | "root_inode"
            | "Status"
            | "Error"
            | "InputOpened"
            | "MutationPageStaged"
            | "MutationsStaged"
            | "MutationsSealedForReplayV1"
            | "SealedMutationsForReplayV1"
            | "SealedDslRequestV1"
            | "replay"
            | "request_ref"
            | "basis"
            | "Exact"
            | "event_predecessor"
            | "authority"
            | "InputDiscarded"
            | "StagedSources"
            | "SourceOwners"
            | "Projection"
            | "ProjectionOwners"
            | "ProducerProjectionOwnersV1"
            | "ProducerSourceOwners"
            | "source_epoch"
            | "ProjectionSourceDiff"
            | "expected"
            | "next"
            | "has_more"
            | "contribution"
            | "source_owner"
            | "source_records_root"
            | "dependency_stamp"
            | "output"
            | "Stub"
            | "Prepared"
            | "document"
            | "session"
            | "publisher"
            | "revision"
            | "selected"
            | "language"
            | "selected_id"
            | "edits"
            | "target_id"
            | "start"
            | "end"
            | "replacement"
            | "binding"
            | "projection"
            | "schema"
            | "producer_policy"
            | "dependency_context"
            | "certificate"
            | "view"
            | "PendingSourceCutV1"
            | "prior_view"
            | "prior_source"
            | "published_source"
            | "seal"
            | "target_snapshot"
            | "storage_root"
            | "transition"
            | "InitialFull"
            | "Changed"
            | "expected_view"
            | "expected_source"
            | "immutable_request"
            | "next_source"
            | "rows"
            | "owner"
            | "stable_id"
            | "workspace"
            | "epoch"
            | "sequence"
            | "digest"
            | "tenant"
            | "collection"
            | "worktree"
            | "slot"
            | "producer"
            | "stream"
            | "stream_epoch"
            | "operation"
            | "key"
            | "request"
            | "source_mode"
            | "Unchanged"
            | "Advance"
            | "Resync"
            | "prior_epoch"
            | "ingress"
            | "correlation"
            | "history"
            | "attempt"
            | "fence"
            | "root"
            | "count"
            | "identity"
            | "profile"
            | "source"
            | "projections"
            | "members"
            | "coverage"
            | "owners"
            | "paths"
            | "frontiers"
            | "code"
            | "message"
            | "Accepted"
            | "Terminal"
            | "Unknown"
            | "Pending"
            | "Published"
            | "Refused"
            | "Conflict"
            | "FenceLost"
            | "InvalidInput"
            | "ResourceLimited"
            | "BackendViolation"
            | "RebuildRequired"
            | "MaintenanceRequired"
            | "Denied"
            | "DigestConflict"
            | "Cancelled"
            | "SnapshotUnavailable"
            | "CorruptObject"
            | "Storage"
            | "Overloaded"
            | "ResponseTooLarge"
            | "CapabilityUnavailable"
            | "FocusSubjectNotFound"
            | "ProcessRssCeilingExceeded"
            // CodeSearch match positions on retained path pages.
            | "code_search"
            | "Content"
            | "Path"
            | "excerpt"
            | "text"
    )
}

struct PublicationEnvelope(NativeIndexResponseEnvelope);

enum EnvelopeField {
    RequestId,
    Payload,
}

impl<'de> serde::Deserialize<'de> for EnvelopeField {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct FieldVisitor;
        impl Visitor<'_> for FieldVisitor {
            type Value = EnvelopeField;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("request_id or payload")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                match value {
                    "request_id" => Ok(EnvelopeField::RequestId),
                    "payload" => Ok(EnvelopeField::Payload),
                    _ => Err(E::unknown_field(value, &["request_id", "payload"])),
                }
            }
        }
        deserializer.deserialize_identifier(FieldVisitor)
    }
}

impl<'de> serde::Deserialize<'de> for PublicationEnvelope {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct EnvelopeVisitor;
        impl<'de> Visitor<'de> for EnvelopeVisitor {
            type Value = PublicationEnvelope;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("closed Native publication reply envelope")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut request_id = None;
                let mut payload = None;
                while let Some(field) = map.next_key::<EnvelopeField>()? {
                    match field {
                        EnvelopeField::RequestId => {
                            if request_id.is_some() {
                                return Err(de::Error::duplicate_field("request_id"));
                            }
                            request_id = Some(map.next_value::<u64>()?);
                        }
                        EnvelopeField::Payload => {
                            if payload.is_some() {
                                return Err(de::Error::duplicate_field("payload"));
                            }
                            payload = Some(map.next_value::<PublicationPayload>()?.0);
                        }
                    }
                }
                Ok(PublicationEnvelope(NativeIndexResponseEnvelope {
                    request_id: request_id.ok_or_else(|| de::Error::missing_field("request_id"))?,
                    payload: payload.ok_or_else(|| de::Error::missing_field("payload"))?,
                }))
            }
        }
        deserializer.deserialize_struct(
            "NativeIndexResponseEnvelope",
            &["request_id", "payload"],
            EnvelopeVisitor,
        )
    }
}

struct PublicationPayload(NativeIndexResponse);

enum PublicationVariant {
    Created,
    Staged,
    Submitted,
    View,
    PublishedViewMetadata,
    OperationRequestIdentityV1,
    PublishedSourceSealV1,
    PublishedSourceHistoryV1,
    RootScopedView,
    CandidateInstallationV1,
    Graph,
    Status,
    Error,
    InputOpened,
    MutationPageStaged,
    MutationsStaged,
    MutationsSealedForReplayV1,
    SealedMutationsForReplayV1,
    SealedDslRequestV1,
    InputDiscarded,
    StagedSources,
    SourceOwners,
    Projection,
    ProjectionOwners,
    ProducerProjectionOwnersV1,
    ProducerSourceOwners,
    ProjectionSourceDiff,
    ReadSession,
    ReadSessionProfile,
    DslPageV1,
    DslRuntimeCatalogPageV1,
    DslStructuralChunksPageV1,
    DslStructuralChunksPageV2,
    HistoryCut,
    InitialHistoryCutV1,
    InitialHistoryCutV2,
    PendingSourceCutV1,
    HistoryGeneration,
    TextRanked,
    TextRankedPage,
    TextPathRankedV1,
    TextPathPageV1,
    HybridFileRanked,
    Stub,
}

const PUBLICATION_VARIANTS: &[&str] = &[
    "Created",
    "Staged",
    "Submitted",
    "View",
    "PublishedViewMetadata",
    "OperationRequestIdentityV1",
    "PublishedSourceSealV1",
    "PublishedSourceHistoryV1",
    "RootScopedView",
    "CandidateInstallationV1",
    "Graph",
    "Status",
    "Error",
    "InputOpened",
    "MutationPageStaged",
    "MutationsStaged",
    "MutationsSealedForReplayV1",
    "SealedMutationsForReplayV1",
    "SealedDslRequestV1",
    "InputDiscarded",
    "StagedSources",
    "SourceOwners",
    "Projection",
    "ProjectionOwners",
    "ProducerProjectionOwnersV1",
    "ProducerSourceOwners",
    "ProjectionSourceDiff",
    "ReadSession",
    "ReadSessionProfile",
    "DslPageV1",
    "DslRuntimeCatalogPageV1",
    "DslStructuralChunksPageV1",
    "DslStructuralChunksPageV2",
    "HistoryCut",
    "InitialHistoryCutV1",
    "InitialHistoryCutV2",
    "PendingSourceCutV1",
    "HistoryGeneration",
    "TextRanked",
    "TextRankedPage",
    "TextPathRankedV1",
    "TextPathPageV1",
    "HybridFileRanked",
    "Stub",
];

impl<'de> serde::Deserialize<'de> for PublicationVariant {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct VariantVisitor;
        impl Visitor<'_> for VariantVisitor {
            type Value = PublicationVariant;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("Native publication response variant")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                match value {
                    "Created" => Ok(PublicationVariant::Created),
                    "Staged" => Ok(PublicationVariant::Staged),
                    "Submitted" => Ok(PublicationVariant::Submitted),
                    "View" => Ok(PublicationVariant::View),
                    "PublishedViewMetadata" => Ok(PublicationVariant::PublishedViewMetadata),
                    "OperationRequestIdentityV1" => {
                        Ok(PublicationVariant::OperationRequestIdentityV1)
                    }
                    "RootScopedView" => Ok(PublicationVariant::RootScopedView),
                    "PublishedSourceSealV1" => Ok(PublicationVariant::PublishedSourceSealV1),
                    "PublishedSourceHistoryV1" => Ok(PublicationVariant::PublishedSourceHistoryV1),
                    "CandidateInstallationV1" => Ok(PublicationVariant::CandidateInstallationV1),
                    "Graph" => Ok(PublicationVariant::Graph),
                    "Status" => Ok(PublicationVariant::Status),
                    "Error" => Ok(PublicationVariant::Error),
                    "InputOpened" => Ok(PublicationVariant::InputOpened),
                    "MutationPageStaged" => Ok(PublicationVariant::MutationPageStaged),
                    "MutationsStaged" => Ok(PublicationVariant::MutationsStaged),
                    "MutationsSealedForReplayV1" => {
                        Ok(PublicationVariant::MutationsSealedForReplayV1)
                    }
                    "SealedMutationsForReplayV1" => {
                        Ok(PublicationVariant::SealedMutationsForReplayV1)
                    }
                    "SealedDslRequestV1" => Ok(PublicationVariant::SealedDslRequestV1),
                    "InputDiscarded" => Ok(PublicationVariant::InputDiscarded),
                    "StagedSources" => Ok(PublicationVariant::StagedSources),
                    "SourceOwners" => Ok(PublicationVariant::SourceOwners),
                    "Projection" => Ok(PublicationVariant::Projection),
                    "ProjectionOwners" => Ok(PublicationVariant::ProjectionOwners),
                    "ProducerProjectionOwnersV1" => {
                        Ok(PublicationVariant::ProducerProjectionOwnersV1)
                    }
                    "ProducerSourceOwners" => Ok(PublicationVariant::ProducerSourceOwners),
                    "ProjectionSourceDiff" => Ok(PublicationVariant::ProjectionSourceDiff),
                    "ReadSession" => Ok(PublicationVariant::ReadSession),
                    "ReadSessionProfile" => Ok(PublicationVariant::ReadSessionProfile),
                    "DslPageV1" => Ok(PublicationVariant::DslPageV1),
                    "DslRuntimeCatalogPageV1" => Ok(PublicationVariant::DslRuntimeCatalogPageV1),
                    "DslStructuralChunksPageV1" => {
                        Ok(PublicationVariant::DslStructuralChunksPageV1)
                    }
                    "DslStructuralChunksPageV2" => {
                        Ok(PublicationVariant::DslStructuralChunksPageV2)
                    }
                    "HistoryCut" => Ok(PublicationVariant::HistoryCut),
                    "InitialHistoryCutV1" => Ok(PublicationVariant::InitialHistoryCutV1),
                    "InitialHistoryCutV2" => Ok(PublicationVariant::InitialHistoryCutV2),
                    "PendingSourceCutV1" => Ok(PublicationVariant::PendingSourceCutV1),
                    "HistoryGeneration" => Ok(PublicationVariant::HistoryGeneration),
                    "TextRanked" => Ok(PublicationVariant::TextRanked),
                    "TextRankedPage" => Ok(PublicationVariant::TextRankedPage),
                    "TextPathRankedV1" => Ok(PublicationVariant::TextPathRankedV1),
                    "TextPathPageV1" => Ok(PublicationVariant::TextPathPageV1),
                    "HybridFileRanked" => Ok(PublicationVariant::HybridFileRanked),
                    "Stub" => Ok(PublicationVariant::Stub),
                    _ => Err(E::custom("unsupported admitted Native reply variant")),
                }
            }
        }
        deserializer.deserialize_identifier(VariantVisitor)
    }
}

impl<'de> serde::Deserialize<'de> for PublicationPayload {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct PayloadVisitor;
        impl<'de> Visitor<'de> for PayloadVisitor {
            type Value = PublicationPayload;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("bounded Native publication response")
            }

            fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<Self::Value, A::Error> {
                let (tag, variant) = data.variant::<PublicationVariant>()?;
                let response = match tag {
                    PublicationVariant::Created => {
                        NativeIndexResponse::Created(variant.newtype_variant::<ViewRef>()?)
                    }
                    PublicationVariant::Staged => {
                        NativeIndexResponse::Staged(variant.newtype_variant::<ObjectRef>()?)
                    }
                    PublicationVariant::Submitted => NativeIndexResponse::Submitted(
                        variant.newtype_variant::<OperationReply<SubmitOutcome>>()?,
                    ),
                    PublicationVariant::Projection => NativeIndexResponse::Projection(
                        variant.newtype_variant::<NativeProjectionRead>()?,
                    ),
                    PublicationVariant::ProjectionOwners => NativeIndexResponse::ProjectionOwners(
                        variant.newtype_variant::<NativeProjectionOwnerLookup>()?,
                    ),
                    PublicationVariant::ProducerProjectionOwnersV1 => NativeIndexResponse::ProducerProjectionOwnersV1(
                        variant.newtype_variant::<quanta_index_contract::native_protocol::NativeProducerProjectionOwnerPageV1>()?,
                    ),
                    PublicationVariant::ProducerSourceOwners => NativeIndexResponse::ProducerSourceOwners(
                        variant.newtype_variant::<quanta_index_contract::native_protocol::NativeProducerSourcePage>()?,
                    ),
                    PublicationVariant::ProjectionSourceDiff => NativeIndexResponse::ProjectionSourceDiff(
                        variant.newtype_variant::<quanta_index_contract::native_protocol::NativeProjectionSourceDiff>()?,
                    ),
                    PublicationVariant::ReadSession => NativeIndexResponse::ReadSession(variant.newtype_variant::<quanta_index_contract::native_protocol::NativeReadSessionReply>()?),
                    PublicationVariant::ReadSessionProfile => NativeIndexResponse::ReadSessionProfile(variant.newtype_variant::<quanta_index_contract::native_protocol::NativeReadSessionProfile>()?),
                    PublicationVariant::DslStructuralChunksPageV1 => NativeIndexResponse::DslStructuralChunksPageV1(
                        variant.newtype_variant::<quanta_index_contract::native_protocol::NativeDslStructuralChunksPageV1>()?,
                    ),
                    PublicationVariant::DslStructuralChunksPageV2 => NativeIndexResponse::DslStructuralChunksPageV2(
                        variant.newtype_variant::<quanta_index_contract::native_protocol::NativeDslStructuralChunksPageV2>()?,
                    ),
                    PublicationVariant::DslRuntimeCatalogPageV1 => NativeIndexResponse::DslRuntimeCatalogPageV1(
                        variant.newtype_variant::<quanta_index_contract::native_protocol::NativeDslRuntimeCatalogPageV1>()?,
                    ),
                    PublicationVariant::DslPageV1 => NativeIndexResponse::DslPageV1(variant.newtype_variant::<quanta_index_contract::native_protocol::NativeDslPageV1>()?),
                    PublicationVariant::HistoryCut => NativeIndexResponse::HistoryCut(variant.newtype_variant::<quanta_index_contract::native_protocol::NativeReadSessionHistoryCutV1>()?),
                    PublicationVariant::InitialHistoryCutV1 => NativeIndexResponse::InitialHistoryCutV1(variant.newtype_variant::<quanta_index_contract::native_protocol::NativeInitialHistoryCutV1>()?),
                    PublicationVariant::InitialHistoryCutV2 => NativeIndexResponse::InitialHistoryCutV2(variant.newtype_variant::<quanta_index_contract::native_protocol::NativeInitialHistoryCutV2>()?),
                    PublicationVariant::PendingSourceCutV1 => NativeIndexResponse::PendingSourceCutV1(variant.newtype_variant::<quanta_index_contract::native_protocol::NativePendingSourceCutV1>()?),
                    PublicationVariant::HistoryGeneration => NativeIndexResponse::HistoryGeneration(variant.newtype_variant::<quanta_index_contract::native_protocol::NativeReadSessionHistoryGenerationV1>()?),
                    PublicationVariant::TextRanked => NativeIndexResponse::TextRanked(variant.newtype_variant::<quanta_index_contract::native_protocol::NativeTextResult>()?),
                    PublicationVariant::TextRankedPage => NativeIndexResponse::TextRankedPage(variant.newtype_variant::<quanta_index_contract::native_protocol::NativeTextPage>()?),
                    PublicationVariant::TextPathRankedV1 => NativeIndexResponse::TextPathRankedV1(variant.newtype_variant::<quanta_index_contract::native_protocol::NativeTextPathResultV1>()?),
                    PublicationVariant::TextPathPageV1 => NativeIndexResponse::TextPathPageV1(variant.newtype_variant::<quanta_index_contract::native_protocol::NativeTextPathPageV1>()?),
                    PublicationVariant::HybridFileRanked => NativeIndexResponse::HybridFileRanked(variant.newtype_variant::<quanta_index_contract::native_protocol::NativeHybridFileResult>()?),
                    PublicationVariant::Stub => {
                        NativeIndexResponse::Stub(variant.newtype_variant::<NativeStubReply>()?)
                    }
                    PublicationVariant::PublishedViewMetadata => NativeIndexResponse::PublishedViewMetadata(
                        variant.newtype_variant::<OperationReply<CatalogView>>()?,
                    ),
                    PublicationVariant::OperationRequestIdentityV1 => NativeIndexResponse::OperationRequestIdentityV1(
                        variant.newtype_variant::<OperationReply<ImmutableOperation>>()?,
                    ),
                    PublicationVariant::PublishedSourceSealV1 => NativeIndexResponse::PublishedSourceSealV1(
                        variant.newtype_variant::<quanta_index_contract::native_protocol::NativePublishedSourceSealV1>()?,
                    ),
                    PublicationVariant::PublishedSourceHistoryV1 => NativeIndexResponse::PublishedSourceHistoryV1(
                        variant.newtype_variant::<quanta_index_contract::native_protocol::NativePublishedSourceHistoryV1>()?,
                    ),
                    PublicationVariant::RootScopedView => NativeIndexResponse::RootScopedView(
                        variant.newtype_variant::<quanta_index_contract::native_protocol::NativeRootScopedViewV1>()?,
                    ),
                    PublicationVariant::CandidateInstallationV1 => NativeIndexResponse::CandidateInstallationV1(
                        variant.newtype_variant::<quanta_index_contract::native_protocol::NativeCandidateInstallationV1>()?,
                    ),
                    PublicationVariant::Graph => NativeIndexResponse::Graph(
                        variant.newtype_variant::<quanta_index_contract::native_protocol::NativeGraphResult>()?,
                    ),
                    PublicationVariant::View => {
                        NativeIndexResponse::View(variant.newtype_variant::<CatalogView>()?)
                    }
                    PublicationVariant::Status => NativeIndexResponse::Status(
                        variant.newtype_variant::<OperationReply<OperationStatus>>()?,
                    ),
                    PublicationVariant::Error => {
                        NativeIndexResponse::Error(variant.newtype_variant::<BoundedError>()?.0)
                    }
                    PublicationVariant::InputOpened => {
                        NativeIndexResponse::InputOpened(variant.newtype_variant::<IngressRef>()?)
                    }
                    PublicationVariant::MutationPageStaged => {
                        NativeIndexResponse::MutationPageStaged(
                            variant.newtype_variant::<MapRoot>()?,
                        )
                    }
                    PublicationVariant::MutationsStaged => NativeIndexResponse::MutationsStaged(
                        variant.newtype_variant::<OwnerMutationSet>()?,
                    ),
                    PublicationVariant::MutationsSealedForReplayV1 => {
                        NativeIndexResponse::MutationsSealedForReplayV1(
                            variant.newtype_variant::<SourceStageReplayReceiptV1>()?,
                        )
                    }
                    PublicationVariant::SealedMutationsForReplayV1 => {
                        NativeIndexResponse::SealedMutationsForReplayV1(
                            variant.newtype_variant::<Option<SourceStageReplayReceiptV1>>()?,
                        )
                    }
                    PublicationVariant::SealedDslRequestV1 => {
                        NativeIndexResponse::SealedDslRequestV1(
                            variant.newtype_variant::<Option<NativeSealedDslSubmitV1>>()?,
                        )
                    }
                    PublicationVariant::InputDiscarded => NativeIndexResponse::InputDiscarded(
                        variant.newtype_variant::<IngressRef>()?,
                    ),
                    PublicationVariant::StagedSources => NativeIndexResponse::StagedSources(
                        variant.newtype_variant::<BoundedSourceRefs>()?.0,
                    ),
                    // The canonical row owner enforces a definite, ordered,
                    // unique table of at most 128 fixed-size bindings. Its
                    // backing is covered by decoded_retained_limit before
                    // this decoder is entered.
                    PublicationVariant::SourceOwners => NativeIndexResponse::SourceOwners(
                        variant.newtype_variant::<NativeSourceOwnerLookup>()?,
                    ),
                };
                Ok(PublicationPayload(response))
            }
        }
        deserializer.deserialize_enum("NativeIndexResponse", PUBLICATION_VARIANTS, PayloadVisitor)
    }
}

struct BoundedSourceRefs(Vec<ObjectRef>);

impl<'de> serde::Deserialize<'de> for BoundedSourceRefs {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct RefsVisitor;
        impl<'de> Visitor<'de> for RefsVisitor {
            type Value = BoundedSourceRefs;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(
                    f,
                    "at most {MAX_PUBLICATION_SOURCE_REFS} source object references"
                )
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                if seq
                    .size_hint()
                    .is_some_and(|count| count > MAX_PUBLICATION_SOURCE_REFS)
                {
                    return Err(de::Error::custom(SOURCE_REFS_BOUND_ERROR));
                }
                let mut references = Vec::new();
                references
                    .try_reserve_exact(MAX_PUBLICATION_SOURCE_REFS)
                    .map_err(|_error| de::Error::custom("source reference allocation refused"))?;
                while references.len() < MAX_PUBLICATION_SOURCE_REFS {
                    let Some(reference) = seq.next_element::<ObjectRef>()? else {
                        return Ok(BoundedSourceRefs(references));
                    };
                    references.push(reference);
                }
                if seq.next_element_seed(RejectExtraElement)?.is_some() {
                    return Err(de::Error::custom(SOURCE_REFS_BOUND_ERROR));
                }
                Ok(BoundedSourceRefs(references))
            }
        }
        deserializer.deserialize_seq(RefsVisitor)
    }
}

struct RejectExtraElement;

impl<'de> de::DeserializeSeed<'de> for RejectExtraElement {
    type Value = ();

    fn deserialize<D: serde::Deserializer<'de>>(
        self,
        _deserializer: D,
    ) -> Result<Self::Value, D::Error> {
        Err(de::Error::custom(SOURCE_REFS_BOUND_ERROR))
    }
}

struct BoundedError(NativeIndexWireError);

enum ErrorField {
    Code,
    Message,
}

impl<'de> serde::Deserialize<'de> for ErrorField {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct FieldVisitor;
        impl Visitor<'_> for FieldVisitor {
            type Value = ErrorField;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("code or message")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                match value {
                    "code" => Ok(ErrorField::Code),
                    "message" => Ok(ErrorField::Message),
                    _ => Err(E::unknown_field(value, &["code", "message"])),
                }
            }
        }
        deserializer.deserialize_identifier(FieldVisitor)
    }
}

struct BoundedMessage(String);

impl<'de> serde::Deserialize<'de> for BoundedMessage {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MessageVisitor;
        impl Visitor<'_> for MessageVisitor {
            type Value = BoundedMessage;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("Native error message of at most 4096 UTF-8 bytes")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                if value.len() > MAX_PUBLICATION_ERROR_MESSAGE_BYTES {
                    return Err(E::custom("Native error message exceeds 4096 bytes"));
                }
                let mut message = String::new();
                message
                    .try_reserve_exact(value.len())
                    .map_err(|_error| E::custom("Native error message allocation refused"))?;
                message.push_str(value);
                Ok(BoundedMessage(message))
            }
        }
        deserializer.deserialize_str(MessageVisitor)
    }
}

impl<'de> serde::Deserialize<'de> for BoundedError {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ErrorVisitor;
        impl<'de> Visitor<'de> for ErrorVisitor {
            type Value = BoundedError;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("closed bounded Native error")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut code = None;
                let mut message = None;
                while let Some(field) = map.next_key::<ErrorField>()? {
                    match field {
                        ErrorField::Code => {
                            if code.is_some() {
                                return Err(de::Error::duplicate_field("code"));
                            }
                            code = Some(map.next_value::<NativeIndexErrorCode>()?);
                        }
                        ErrorField::Message => {
                            if message.is_some() {
                                return Err(de::Error::duplicate_field("message"));
                            }
                            message = Some(map.next_value::<BoundedMessage>()?.0);
                        }
                    }
                }
                Ok(BoundedError(NativeIndexWireError {
                    code: code.ok_or_else(|| de::Error::missing_field("code"))?,
                    message: message.ok_or_else(|| de::Error::missing_field("message"))?,
                }))
            }
        }
        deserializer.deserialize_struct("NativeIndexWireError", &["code", "message"], ErrorVisitor)
    }
}

#[cfg(test)]
mod tests {
    use ciborium::Value;
    use quanta_index_contract::{
        index::{
            CollectionId, Digest, OperationKey, OwnerKey, OwnerMutationSet, ProducerId,
            ProjectionId, SlotId, StableOwnerId, StreamId, TenantId, ViewRef, WorkspaceKey,
            WorktreeId,
        },
        native_protocol::{
            NativeIndexErrorCode, NativeIndexResponse, NativeInteractionPublisherId,
            NativeOverlayDocument, NativeOverlaySession, NativeProjectionOwnerRows,
            NativeStubBinding, NativeStubByteEdit,
        },
    };

    use super::*;

    fn request_id() -> u64 {
        41
    }

    fn operation() -> OperationKey {
        OperationKey {
            workspace: WorkspaceKey {
                tenant: TenantId([1; 16]),
                collection: CollectionId([2; 16]),
                worktree: WorktreeId([3; 16]),
                slot: SlotId([4; 16]),
            },
            epoch: 5,
            producer: ProducerId([6; 16]),
            stream: StreamId([7; 16]),
            stream_epoch: 8,
            sequence: 9,
        }
    }

    fn encoded(response: NativeIndexResponse) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let envelope = NativeIndexResponseEnvelope {
            request_id: request_id(),
            payload: response,
        };
        let mut bytes = Vec::new();
        ciborium::ser::into_writer(&envelope, &mut bytes)?;
        Ok(bytes)
    }

    #[test]
    fn admitted_operation_identity_decodes_every_source_mode()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::collections::BTreeMap;

        use quanta_index_contract::index::{
            AttemptId, AttemptRef, AuxiliaryGenerationKeyV1, HistoryGenerationAdvanceV1,
            HistoryGenerationInputV1, HistorySourceCutV1, HistoryTransition, ImmutableOperation,
            IndexInstanceId, OperationReply, SourceCut, SourceHistoryBootstrapV1,
            SourceHistoryTransitionV1, SourceOperationMode, SourceTransition, UpdateKind,
            UpdateRequest,
        };
        use quanta_index_contract::native_protocol::{
            NativeIndexRequest, NativePreparedSourceSealRoleV1, NativePreparedSourceSealV1,
            NativePublishedSourceHistoryV1, NativePublishedSourceSealV1,
            NativeSourceHistoryEvidenceV1, NativeSourceHistoryMemberV1,
            NativeSourceSealCommitBindingV1,
        };
        use quanta_index_contract::{RepoId, RevisionId};

        let key = operation();
        for (field, limit) in [
            ("repo_id", RepoId::MAX_UTF8_BYTES_V1),
            ("revision_id", RevisionId::MAX_UTF8_BYTES_V1),
        ] {
            for (variant, length, expected) in [
                (
                    "PublishedSourceHistoryV1",
                    limit + 1,
                    "Native publication text exceeds its typed bound",
                ),
                (
                    "PublishedSourceSealV1",
                    12,
                    "unknown Native publication CBOR identifier",
                ),
            ] {
                let sample = BTreeMap::from([(
                    "payload",
                    BTreeMap::from([(variant, BTreeMap::from([(field, "r".repeat(length))]))]),
                )]);
                let mut bytes = Vec::new();
                ciborium::ser::into_writer(&sample, &mut bytes)?;
                assert!(matches!(prepare(&bytes, ReplyMode::Publication),
                    Err(NativeUdsError::Protocol(message)) if message == expected));
            }
        }
        for source_mode in [
            SourceOperationMode::Unchanged,
            SourceOperationMode::Advance,
            SourceOperationMode::Resync { prior_epoch: 4 },
        ] {
            let expected = NativeIndexResponse::OperationRequestIdentityV1(OperationReply {
                operation: key,
                payload: ImmutableOperation {
                    key,
                    request: ObjectRef(Digest([8; 32])),
                    source_mode,
                },
            });
            let bytes = encoded(expected.clone())?;
            let reply = prepare(&bytes, ReplyMode::Publication)?.decode()?;
            if reply.payload != expected {
                return Err(format!("operation identity changed for {source_mode:?}").into());
            }
        }

        let immutable_request = ObjectRef(Digest([8; 32]));
        let prior_view = ViewRef {
            workspace: key.workspace,
            epoch: key.epoch,
            sequence: 10,
            digest: Digest([9; 32]),
        };
        let empty = SourceCut {
            owners: MapRoot(None),
            paths: MapRoot(None),
            frontiers: MapRoot(None),
        };
        let published_source = SourceCut {
            frontiers: MapRoot(Some(ObjectRef(Digest([10; 32])))),
            ..empty
        };
        let request = NativeIndexRequest::ReadPublishedSourceSealV1 {
            operation: key,
            immutable_request,
        };
        for role in [
            NativePreparedSourceSealRoleV1::InitialFull,
            NativePreparedSourceSealRoleV1::Changed,
        ] {
            let published = NativePublishedSourceSealV1 {
                binding: NativeSourceSealCommitBindingV1 {
                    attempt: AttemptRef {
                        operation: key,
                        attempt: AttemptId([11; 16]),
                        fence: 4,
                    },
                    immutable_request,
                    prepared_claim_digest: Digest([12; 32]),
                    prior_view,
                    prior_source: empty,
                    published_view: ViewRef {
                        sequence: 11,
                        digest: Digest([13; 32]),
                        ..prior_view
                    },
                    published_source,
                    seal: NativePreparedSourceSealV1 {
                        role,
                        target_snapshot: 5,
                        storage_root: Digest([14; 32]),
                        transition: Digest([15; 32]),
                    },
                },
                input_context_digest: published_source.input_context_digest()?,
                staged_snapshot: Digest([16; 32]),
            };
            let expected = NativeIndexResponse::PublishedSourceSealV1(published);
            let bytes = encoded(expected.clone())?;
            let reply = prepare(&bytes, ReplyMode::Publication)?.decode()?;
            assert_eq!(reply.payload, expected);
            assert!(super::super::publication_response_matches_request(
                &request,
                &reply.payload,
            ));
            assert!(!super::super::publication_response_matches_request(
                &NativeIndexRequest::ReadPublishedSourceSealV1 {
                    operation: key,
                    immutable_request: ObjectRef(Digest([17; 32])),
                },
                &reply.payload,
            ));

            let history_member = |generation, marker| -> Result<_, Box<dyn std::error::Error>> {
                Ok(NativeSourceHistoryMemberV1 {
                    instance: IndexInstanceId([marker; 16]),
                    member: ObjectRef(Digest([marker; 32])),
                    source_input: ObjectRef(Digest([marker + 1; 32])),
                    cut: HistorySourceCutV1 {
                        generation: AuxiliaryGenerationKeyV1 {
                            repo_id: RepoId::new("r".repeat(RepoId::MAX_UTF8_BYTES_V1))?,
                            revision_id: RevisionId::new(format!(
                                "{generation:0width$}",
                                width = RevisionId::MAX_UTF8_BYTES_V1
                            ))?,
                            generation: quanta_index_contract::ManifestGeneration::new(generation),
                        },
                        durable_epoch: quanta_index_contract::AuxEpochV1::new(1),
                        snapshot_digest: Digest([marker + 2; 32]),
                        replay_start: Digest([marker + 3; 32]),
                    },
                })
            };
            let (predecessor, generation_inputs) = match role {
                NativePreparedSourceSealRoleV1::InitialFull => (None, None),
                NativePreparedSourceSealRoleV1::Changed => (
                    Some(history_member(1, 20)?),
                    Some(HistoryGenerationInputV1 {
                        original: ObjectRef(Digest([24; 32])),
                        repo_commit_recency: None,
                        file_contributor: None,
                    }),
                ),
            };
            let history = NativePublishedSourceHistoryV1 {
                binding: published.binding,
                history: NativeSourceHistoryEvidenceV1 {
                    prior_profile: ObjectRef(Digest([25; 32])),
                    published_profile: ObjectRef(Digest([26; 32])),
                    predecessor,
                    published: history_member(2, 27)?,
                    generation_inputs,
                },
            };
            let history_request = NativeIndexRequest::ReadPublishedSourceHistoryV1 {
                operation: key,
                immutable_request,
            };
            let expected = NativeIndexResponse::PublishedSourceHistoryV1(history.clone());
            let bytes = encoded(expected.clone())?;
            let decoded = prepare(&bytes, ReplyMode::Publication)?.decode()?;
            assert_eq!(decoded.payload, expected);
            assert!(super::super::publication_response_matches_request(
                &history_request,
                &decoded.payload
            ));
            let source = SourceTransition {
                expected_source: empty,
                owners: OwnerMutationSet {
                    root: MapRoot(None),
                    count: 0,
                    digest: Digest([36; 32]),
                },
                events: Vec::new(),
            };
            let observed = &history.history.published;
            let profile = history.history.published_profile;
            let kind = if let Some(predecessor) = &history.history.predecessor {
                UpdateKind::SourceHistoryAdvance(Box::new(SourceHistoryTransitionV1 {
                    source,
                    history: HistoryGenerationAdvanceV1 {
                        prior_instance: predecessor.instance,
                        expected: predecessor.cut.clone(),
                        instance: observed.instance,
                        input: observed.source_input,
                        profile,
                    },
                }))
            } else {
                UpdateKind::SourceHistoryBootstrap(Box::new(SourceHistoryBootstrapV1 {
                    source,
                    history: HistoryTransition {
                        instance: observed.instance,
                        expected: None,
                        next: observed.cut.clone(),
                        input: observed.source_input,
                        profile,
                    },
                }))
            };
            let original_request = UpdateRequest {
                operation: key,
                expected_view: prior_view,
                kind,
            };
            let prior_profile = history.history.prior_profile;
            assert!(history.matches_original_source_request_v1(
                &original_request,
                published.binding,
                prior_profile,
                generation_inputs,
            ));
            assert!(!history.matches_original_source_request_v1(
                &original_request,
                NativeSourceSealCommitBindingV1 {
                    prepared_claim_digest: Digest([37; 32]),
                    ..published.binding
                },
                prior_profile,
                generation_inputs,
            ));
            assert!(!history.matches_original_source_request_v1(
                &original_request,
                published.binding,
                ObjectRef(Digest([38; 32])),
                generation_inputs,
            ));
            let mut foreign_history = history.clone();
            foreign_history.history.published.source_input = ObjectRef(Digest([39; 32]));
            assert!(!foreign_history.matches_original_source_request_v1(
                &original_request,
                published.binding,
                prior_profile,
                generation_inputs,
            ));
            if let Some(mut foreign_inputs) = generation_inputs {
                let mut foreign_repo = history.clone();
                foreign_repo.history.published.cut.generation.repo_id = RepoId::new("foreign")?;
                let mut generation_gap = history.clone();
                generation_gap.history.published.cut.generation.generation =
                    quanta_index_contract::ManifestGeneration::new(3);
                let mut wrong_epoch = history.clone();
                wrong_epoch.history.published.cut.durable_epoch =
                    quanta_index_contract::AuxEpochV1::new(2);
                for invalid in [foreign_repo, generation_gap, wrong_epoch] {
                    assert!(!super::super::publication_response_matches_request(
                        &history_request,
                        &NativeIndexResponse::PublishedSourceHistoryV1(invalid),
                    ));
                }
                foreign_inputs.original = ObjectRef(Digest([40; 32]));
                assert!(!history.matches_original_source_request_v1(
                    &original_request,
                    published.binding,
                    prior_profile,
                    Some(foreign_inputs),
                ));
            }
            let unbound =
                NativeIndexResponse::PublishedSourceHistoryV1(NativePublishedSourceHistoryV1 {
                    binding: NativeSourceSealCommitBindingV1 {
                        immutable_request: ObjectRef(Digest([35; 32])),
                        ..history.binding
                    },
                    ..history
                });
            assert!(!super::super::publication_response_matches_request(
                &history_request,
                &unbound
            ));

            let attempt = published.binding.attempt;
            for invalid_attempt in [
                AttemptRef {
                    fence: 0,
                    ..attempt
                },
                AttemptRef {
                    attempt: AttemptId([0; 16]),
                    ..attempt
                },
            ] {
                let unbound =
                    NativeIndexResponse::PublishedSourceSealV1(NativePublishedSourceSealV1 {
                        binding: NativeSourceSealCommitBindingV1 {
                            attempt: invalid_attempt,
                            ..published.binding
                        },
                        ..published
                    });
                let bytes = encoded(unbound)?;
                let reply = prepare(&bytes, ReplyMode::Publication)?.decode()?;
                assert!(!super::super::publication_response_matches_request(
                    &request,
                    &reply.payload,
                ));
            }
        }
        Ok(())
    }

    fn cbor_field_mut<'a>(value: &'a mut Value, field: &str) -> Option<&'a mut Value> {
        value
            .as_map_mut()?
            .iter_mut()
            .find(|(key, _)| key.as_text() == Some(field))
            .map(|(_, value)| value)
    }

    fn remove_cbor_field(value: &mut Value, field: &str) -> Option<()> {
        let fields = value.as_map_mut()?;
        let index = fields
            .iter()
            .position(|(key, _)| key.as_text() == Some(field))?;
        let _removed = fields.remove(index);
        Some(())
    }

    #[test]
    fn admitted_stub_decoder_retains_exact_prepared_payload_and_bounds_replacements()
    -> Result<(), Box<dyn std::error::Error>> {
        let operation = operation();
        let binding = NativeStubBinding {
            document: NativeOverlayDocument {
                session: NativeOverlaySession {
                    workspace: operation.workspace,
                    publisher: NativeInteractionPublisherId([1; 32]),
                    epoch: 1,
                },
                owner: OwnerKey {
                    producer: operation.producer,
                    stable_id: StableOwnerId([2; 16]),
                },
            },
            revision: 1,
            selected: ViewRef {
                workspace: operation.workspace,
                epoch: operation.epoch,
                sequence: 1,
                digest: Digest([3; 32]),
            },
            source: ObjectRef(Digest([4; 32])),
            language: "rust".into(),
        };
        let reply = NativeStubReply::Prepared {
            binding,
            selected_id: Digest([5; 32]),
            edits: vec![NativeStubByteEdit {
                target_id: Digest([5; 32]),
                start: 0,
                end: 1,
                replacement: b"x".to_vec(),
            }],
        };
        let bytes = encoded(NativeIndexResponse::Stub(reply.clone()))?;
        if decode_stub(&bytes)?.payload != NativeIndexResponse::Stub(reply.clone()) {
            return Err("admitted Stub payload changed".into());
        }
        if decode(&bytes).is_ok() {
            return Err("publication decoder must reject Stub".into());
        }
        let NativeStubReply::Prepared {
            mut edits,
            binding,
            selected_id,
        } = reply
        else {
            return Err("fixture is not a prepared Stub".into());
        };
        edits.first_mut().ok_or("fixture edit missing")?.replacement = vec![b'x'; (64 << 10) + 1];
        let oversized = encoded(NativeIndexResponse::Stub(NativeStubReply::Prepared {
            binding,
            selected_id,
            edits,
        }))?;
        if decode_stub(&oversized).is_ok() {
            return Err("oversized replacement reached Serde".into());
        }
        Ok(())
    }

    #[test]
    fn bounded_publication_decodes_canonical_cbor_without_wire_twin()
    -> Result<(), Box<dyn std::error::Error>> {
        use quanta_index_contract::{
            index::{ProjectionBinding, SchemaId, SourceCut},
            native_protocol::{
                NativeProducerProjectionOwnerPageV1, NativeProducerProjectionOwnerRowsV1,
                NativeProducerSourceOwner, NativeProducerSourcePage, NativeProducerSourceRows,
            },
        };

        let sources: Vec<ObjectRef> = (0..MAX_PUBLICATION_SOURCE_REFS)
            .map(|id| {
                ObjectRef(Digest(
                    [u8::try_from(id).expect("source ordinal fits u8"); 32],
                ))
            })
            .collect();
        let projection_owner = NativeIndexResponse::ProjectionOwners(NativeProjectionOwnerLookup {
            view: ViewRef {
                workspace: operation().workspace,
                epoch: operation().epoch,
                sequence: 1,
                digest: Digest([7; 32]),
            },
            projection: ProjectionId([8; 16]),
            binding: None,
            rows: NativeProjectionOwnerRows::new(vec![NativeProjectionOwnerBinding {
                owner: OwnerKey {
                    producer: operation().producer,
                    stable_id: StableOwnerId([9; 16]),
                },
                contribution: Some(ObjectRef(Digest([10; 32]))),
            }])
            .expect("ordered projection owner row"),
        });
        let view = ViewRef {
            workspace: operation().workspace,
            epoch: operation().epoch,
            sequence: 1,
            digest: Digest([7; 32]),
        };
        let source = SourceCut {
            owners: MapRoot(Some(ObjectRef(Digest([10; 32])))),
            paths: MapRoot(None),
            frontiers: MapRoot(None),
        };
        let owner = OwnerKey {
            producer: operation().producer,
            stable_id: StableOwnerId([9; 16]),
        };
        let contribution = ObjectRef(Digest([10; 32]));
        let cases = [
            NativeIndexResponse::Staged(ObjectRef(Digest([1; 32]))),
            NativeIndexResponse::StagedSources(sources),
            NativeIndexResponse::MutationsStaged(OwnerMutationSet {
                root: MapRoot(None),
                count: 0,
                digest: Digest([2; 32]),
            }),
            NativeIndexResponse::MutationsSealedForReplayV1(SourceStageReplayReceiptV1 {
                ingress: IngressRef {
                    operation: operation(),
                    fence: 11,
                },
                owners: OwnerMutationSet {
                    root: MapRoot(Some(ObjectRef(Digest([12; 32])))),
                    count: 1,
                    digest: Digest([13; 32]),
                },
                context: quanta_index_contract::native_protocol::SourceStageReplayContextV1 {
                    correlation: Digest([14; 32]),
                    history: Some(
                        quanta_index_contract::native_protocol::SourceStageHistoryRefsV1 {
                            profile: ObjectRef(Digest([15; 32])),
                            root: ObjectRef(Digest([16; 32])),
                        },
                    ),
                },
            }),
            NativeIndexResponse::SealedMutationsForReplayV1(None),
            NativeIndexResponse::Submitted(OperationReply {
                operation: operation(),
                payload: SubmitOutcome::Unknown(operation()),
            }),
            projection_owner,
            NativeIndexResponse::ProducerSourceOwners(NativeProducerSourcePage {
                view,
                source,
                producer: owner.producer,
                source_epoch: Some(1),
                rows: NativeProducerSourceRows::new(vec![NativeProducerSourceOwner {
                    owner,
                    source: contribution,
                }])?,
                has_more: false,
            }),
            NativeIndexResponse::ProducerProjectionOwnersV1(NativeProducerProjectionOwnerPageV1 {
                view,
                binding: ProjectionBinding {
                    projection: ProjectionId([8; 16]),
                    producer: owner.producer,
                    owners: MapRoot(Some(contribution)),
                    source,
                    schema: SchemaId([12; 16]),
                    producer_policy: Digest([13; 32]),
                    dependency_context: Digest([14; 32]),
                    certificate: contribution,
                },
                source_records_root: source.owners,
                rows: Some(NativeProducerProjectionOwnerRowsV1::new(vec![
                    NativeProducerProjectionOwnerV1 {
                        owner,
                        contribution,
                        source_owner: Some(owner),
                        source: Some(contribution),
                        dependency_stamp: Digest([15; 32]),
                        output: Some(contribution),
                    },
                ])?),
                has_more: false,
            }),
            NativeIndexResponse::ProjectionSourceDiff(
                quanta_index_contract::native_protocol::NativeProjectionSourceDiff {
                    view: ViewRef {
                        workspace: operation().workspace,
                        epoch: operation().epoch,
                        sequence: 1,
                        digest: Digest([7; 32]),
                    },
                    projection: ProjectionId([8; 16]),
                    binding: None,
                    source: quanta_index_contract::index::SourceCut {
                        owners: MapRoot(None),
                        paths: MapRoot(None),
                        frontiers: MapRoot(None),
                    },
                    producer: operation().producer,
                    rows: quanta_index_contract::native_protocol::NativeSourceDiffRows::new(vec![
                        quanta_index_contract::index::OwnerMutation {
                            owner: OwnerKey {
                                producer: operation().producer,
                                stable_id: StableOwnerId([9; 16]),
                            },
                            expected: Some(ObjectRef(Digest([10; 32]))),
                            next: None,
                        },
                    ])?,
                    has_more: false,
                },
            ),
            NativeIndexResponse::Error(NativeIndexWireError {
                code: NativeIndexErrorCode::Conflict,
                message: "source conflict".into(),
            }),
            NativeIndexResponse::Error(NativeIndexWireError {
                code: NativeIndexErrorCode::FocusSubjectNotFound,
                message: "selected focus is absent".into(),
            }),
            NativeIndexResponse::Error(NativeIndexWireError {
                code: NativeIndexErrorCode::ProcessRssCeilingExceeded,
                message: "process RSS exceeds the publication ceiling".into(),
            }),
            NativeIndexResponse::Error(NativeIndexWireError {
                code: NativeIndexErrorCode::Storage,
                message: "x".repeat(MAX_PUBLICATION_ERROR_MESSAGE_BYTES),
            }),
        ];
        let page_response = cases
            .iter()
            .find(|response| matches!(response, NativeIndexResponse::ProducerProjectionOwnersV1(_)))
            .ok_or("producer projection page fixture missing")?;
        let mut missing_stamp = Value::serialized(page_response)?;
        let mut missing_root = missing_stamp.clone();
        let page = cbor_field_mut(&mut missing_root, "ProducerProjectionOwnersV1")
            .ok_or("producer projection page missing")?;
        remove_cbor_field(page, "source_records_root").ok_or("fixture Source root missing")?;
        if missing_root.deserialized::<NativeIndexResponse>().is_ok() {
            return Err("producer projection page accepted a missing Source root".into());
        }
        let NativeIndexResponse::ProducerProjectionOwnersV1(page) = page_response else {
            return Err("producer projection page fixture changed".into());
        };
        let mut wrong_root = page.clone();
        wrong_root.source_records_root = MapRoot(None);
        if wrong_root.matches_request(view, ProjectionId([8; 16]), owner.producer, None, 128) {
            return Err("producer projection page accepted a wrong Source root".into());
        }
        let page = cbor_field_mut(&mut missing_stamp, "ProducerProjectionOwnersV1")
            .ok_or("producer projection page missing")?;
        let row = cbor_field_mut(page, "rows")
            .and_then(Value::as_array_mut)
            .and_then(|rows| rows.first_mut())
            .ok_or("producer projection row missing")?;
        remove_cbor_field(row, "dependency_stamp").ok_or("fixture dependency stamp missing")?;
        if missing_stamp.deserialized::<NativeIndexResponse>().is_ok() {
            return Err("producer projection page accepted a missing stamp".into());
        }
        for response in cases {
            let body = encoded(response.clone())?;
            let parsed = decode(&body)?;
            if parsed.request_id != request_id() || parsed.payload != response {
                return Err("admitted publication decode differs from canonical wire".into());
            }
            let canonical: NativeIndexResponseEnvelope =
                ciborium::de::from_reader(body.as_slice())?;
            if parsed != canonical {
                return Err("canonical and admitted publication decoders disagree".into());
            }
        }
        Ok(())
    }

    #[test]
    fn exact_graph_reply_uses_only_its_funded_admitted_route()
    -> Result<(), Box<dyn std::error::Error>> {
        use quanta_index_contract::{
            ChunkId, RepoMapEdgeKind, RepoMapNodeRef, SymbolId,
            index::IndexInstanceId,
            native_protocol::{GraphEdge, GraphNode, NativeGraphResult, NativeGraphRow},
        };
        let operation = operation();
        let view = ViewRef {
            workspace: operation.workspace,
            epoch: operation.epoch,
            sequence: 1,
            digest: Digest([21; 32]),
        };
        let chunk = RepoMapNodeRef::Chunk(ChunkId::new("src/b.rs::chunk"));
        let response = NativeIndexResponse::Graph(NativeGraphResult {
            view,
            instance: IndexInstanceId([22; 16]),
            source: Some(GraphNode {
                identity: chunk.clone(),
                payload_digest: Digest([23; 32]),
            }),
            source_supporters: 1,
            edges: vec![NativeGraphRow {
                edge: GraphEdge {
                    kind: RepoMapEdgeKind::OwnsChunk,
                    source: RepoMapNodeRef::Symbol(SymbolId::new("src/a.rs::A")),
                    target: chunk,
                },
                supporters: 1,
            }],
            exhaustive: true,
        });
        let bytes = encoded(response.clone())?;
        let graph = prepare(&bytes, ReplyMode::GraphQuery)?;
        if graph.decode()?.payload != response
            || prepare(&bytes, ReplyMode::Publication).is_ok()
            || prepare(&bytes, ReplyMode::ReadSession).is_ok()
        {
            return Err("Graph reply crossed its admitted read route".into());
        }
        Ok(())
    }

    #[test]
    fn publication_decoder_rejects_unbounded_or_unrelated_payloads()
    -> Result<(), Box<dyn std::error::Error>> {
        let many: Vec<ObjectRef> = (0..=MAX_PUBLICATION_SOURCE_REFS)
            .map(|id| {
                ObjectRef(Digest(
                    [u8::try_from(id).expect("source ordinal fits u8"); 32],
                ))
            })
            .collect();
        let invalid = [
            NativeIndexResponse::StagedSources(many),
            NativeIndexResponse::Error(NativeIndexWireError {
                code: NativeIndexErrorCode::Storage,
                message: "x".repeat(MAX_PUBLICATION_ERROR_MESSAGE_BYTES.saturating_add(1)),
            }),
            NativeIndexResponse::ReadyWork(Vec::new()),
        ];
        for response in invalid {
            let body = encoded(response)?;
            if decode(&body).is_ok() {
                return Err("unbounded or unrelated publication payload accepted".into());
            }
        }
        let mut body = encoded(NativeIndexResponse::Staged(ObjectRef(Digest([1; 32]))))?;
        body.push(0xf6);
        if decode(&body).is_ok() {
            return Err("trailing CBOR accepted".into());
        }
        Ok(())
    }

    #[test]
    fn admitted_structural_chunks_keep_owner_tags_and_reject_flat_or_oversized_pages()
    -> Result<(), Box<dyn std::error::Error>> {
        use quanta_index_contract::{
            ChunkId,
            index::SourceCut,
            native_protocol::{
                NATIVE_DSL_PRODUCER_V1, NativeDslStructuralChunksPageV1, NativeReadSessionId,
            },
        };

        let make_row = |id, text| NativeDslStructuralChunkMemberV1 {
            owner: OwnerKey {
                producer: NATIVE_DSL_PRODUCER_V1,
                stable_id: StableOwnerId([id; 16]),
            },
            chunk_id: ChunkId::new(text),
        };
        let mut page = NativeDslStructuralChunksPageV1 {
            session: NativeReadSessionId([8; 32]),
            view: ViewRef {
                workspace: operation().workspace,
                epoch: operation().epoch,
                sequence: 1,
                digest: Digest([9; 32]),
            },
            source: SourceCut {
                owners: MapRoot(None),
                paths: MapRoot(None),
                frontiers: MapRoot(None),
            },
            projection: ObjectRef(Digest([10; 32])),
            structural_certificate: ObjectRef(Digest([11; 32])),
            chunks: vec![make_row(1, "a".repeat(64)), make_row(2, "b".repeat(64))],
            after: None,
        };
        let response = NativeIndexResponse::DslStructuralChunksPageV1(page.clone());
        let body = encoded(response.clone())?;
        let prepared = prepare(&body, ReplyMode::ReadSession)?;
        if prepared.decode()?.payload != response {
            return Err("owner-tagged reply changed during admitted decoding".into());
        }

        let mut flat: Value = ciborium::de::from_reader(body.as_slice())?;
        let payload = cbor_field_mut(&mut flat, "payload").ok_or("missing reply payload")?;
        let flat_page = cbor_field_mut(payload, "DslStructuralChunksPageV1")
            .ok_or("missing Structural chunk reply")?;
        remove_cbor_field(flat_page, "chunks").ok_or("missing owner-tagged chunk rows")?;
        flat_page
            .as_map_mut()
            .ok_or("invalid Structural page map")?
            .push((
                Value::Text("chunk_ids".into()),
                Value::Array(vec![
                    Value::Text("a".repeat(64)),
                    Value::Text("b".repeat(64)),
                ]),
            ));
        let mut flat_body = Vec::new();
        ciborium::ser::into_writer(&flat, &mut flat_body)?;
        if !matches!(prepare(&flat_body, ReplyMode::ReadSession), Err(NativeUdsError::Protocol(message))
            if message == "unknown Native publication CBOR identifier")
        {
            return Err("flat Structural reply crossed the owner-tagged preflight".into());
        }

        page.chunks = vec![
            make_row(1, "a".repeat(MAX_NATIVE_DSL_STRUCTURAL_CHUNK_BYTES_V1)),
            make_row(2, "b".to_owned()),
        ];
        let oversized = encoded(NativeIndexResponse::DslStructuralChunksPageV1(page))?;
        if !matches!(prepare(&oversized, ReplyMode::ReadSession), Err(NativeUdsError::Protocol(message))
            if message == "Native Structural chunk IDs exceed their page text bound")
        {
            return Err("oversized Structural text crossed the decode allocation boundary".into());
        }
        Ok(())
    }

    #[test]
    fn admitted_path_replies_charge_repository_and_cursor_backing()
    -> Result<(), Box<dyn std::error::Error>> {
        use quanta_index_contract::{
            FiniteScore, RepoId,
            index::IndexInstanceId,
            native_protocol::{
                MAX_NATIVE_TEXT_TOP_K, NativeReadSessionId, NativeTextCoverage, NativeTextHit,
                NativeTextPathCursorV1, NativeTextPathPageV1, NativeTextPathRankingV1,
                NativeTextPathResultV1, NativeTextResult,
            },
        };

        let view = ViewRef {
            workspace: operation().workspace,
            epoch: operation().epoch,
            sequence: 1,
            digest: Digest([9; 32]),
        };
        let instance = IndexInstanceId([11; 16]);
        let artifact = ObjectRef(Digest([12; 32]));
        let repository = RepoId::new("a-repository-identifier-longer-than-a-wire-field")?;
        let score = FiniteScore::new(1.5)?;
        let path = "src/body.rs";
        let mut ranked = NativeTextPathRankingV1 {
            ranking: NativeTextResult {
                view,
                instance,
                artifact,
                matched: 2,
                exhaustive: true,
                coverage: NativeTextCoverage::CoreRequired,
                hits: vec![NativeTextHit {
                    owner: OwnerKey {
                        producer: operation().producer,
                        stable_id: StableOwnerId([13; 16]),
                    },
                    source: ObjectRef(Digest([14; 32])),
                    score,
                    path: path.into(),
                }],
            },
            repositories: vec![repository.clone()],
        };
        let unpaged = NativeIndexResponse::TextPathRankedV1(NativeTextPathResultV1 {
            ranked: ranked.clone(),
            previews: None,
        });
        let paged = NativeIndexResponse::TextPathPageV1(NativeTextPathPageV1 {
            session: NativeReadSessionId([7; 32]),
            ranked: ranked.clone(),
            remaining: 2,
            after: Some(NativeTextPathCursorV1 {
                view,
                instance,
                query: Digest([15; 32]),
                artifact,
                score,
                repository: repository.clone(),
                path: path.into(),
            }),
            code_search: Vec::new(),
        });
        let unpaged_body = encoded(unpaged.clone())?;
        let paged_body = encoded(paged.clone())?;
        assert!(prepare(&unpaged_body, ReplyMode::Publication).is_err());
        let unpaged_reply = prepare(&unpaged_body, ReplyMode::ReadSession)?;
        let paged_reply = prepare(&paged_body, ReplyMode::ReadSession)?;
        assert!(
            unpaged_reply.decoded_retained_limit()?
                >= u64::try_from(
                    std::mem::size_of::<NativeIndexResponseEnvelope>()
                        + std::mem::size_of::<NativeTextHit>()
                        + std::mem::size_of::<RepoId>()
                        + repository.as_str().len()
                        + path.len(),
                )?
        );
        assert!(
            paged_reply.decoded_retained_limit()?
                >= unpaged_reply.decoded_retained_limit()?
                    + u64::try_from(repository.as_str().len() + path.len())?
        );
        assert_eq!(unpaged_reply.decode()?.payload, unpaged);
        assert_eq!(paged_reply.decode()?.payload, paged);

        ranked
            .repositories
            .resize(usize::try_from(MAX_NATIVE_TEXT_TOP_K)? + 1, repository);
        let malformed = encoded(NativeIndexResponse::TextPathRankedV1(
            NativeTextPathResultV1 {
                ranked,
                previews: None,
            },
        ))?;
        assert!(
            matches!(prepare(&malformed, ReplyMode::ReadSession), Err(NativeUdsError::Protocol(message))
            if message == "retained read array exceeds typed bound")
        );
        Ok(())
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "fixed wire gold and charge bounds are independent test oracles"
    )]
    fn admitted_path_pages_carry_and_charge_code_search_matches()
    -> Result<(), Box<dyn std::error::Error>> {
        use quanta_index_contract::{
            FiniteScore, PreviewByteRange, RepoId,
            index::IndexInstanceId,
            native_protocol::{
                MAX_NATIVE_TEXT_TOP_K, NativeCodeSearchExcerpt, NativeCodeSearchMatch,
                NativeReadSessionId, NativeTextCoverage, NativeTextHit, NativeTextPathPageV1,
                NativeTextPathRankingV1, NativeTextResult,
            },
        };

        let view = ViewRef {
            workspace: operation().workspace,
            epoch: operation().epoch,
            sequence: 1,
            digest: Digest([9; 32]),
        };
        let hit = |stable: u8, path: &str| -> Result<NativeTextHit, Box<dyn std::error::Error>> {
            Ok(NativeTextHit {
                owner: OwnerKey {
                    producer: operation().producer,
                    stable_id: StableOwnerId([stable; 16]),
                },
                source: ObjectRef(Digest([stable; 32])),
                score: FiniteScore::new(1.5)?,
                path: path.into(),
            })
        };
        let repository = RepoId::new("repo")?;
        let page = |code_search: Vec<Option<NativeCodeSearchMatch>>|
         -> Result<NativeIndexResponse, Box<dyn std::error::Error>> {
            Ok(NativeIndexResponse::TextPathPageV1(NativeTextPathPageV1 {
                session: NativeReadSessionId([7; 32]),
                ranked: NativeTextPathRankingV1 {
                    ranking: NativeTextResult {
                        view,
                        instance: IndexInstanceId([11; 16]),
                        artifact: ObjectRef(Digest([12; 32])),
                        matched: 3,
                        exhaustive: true,
                        coverage: NativeTextCoverage::CoreRequired,
                        hits: vec![hit(1, "src/lib.rs")?, hit(2, "src/alpha.rs")?, hit(3, "x.rs")?],
                    },
                    repositories: vec![repository.clone(); 3],
                },
                remaining: 0,
                after: None,
                code_search,
            }))
        };
        // "todo!()\nfn main() {}\n": `main` is 11..15 on line 2.
        let text = "todo!()\nfn main() {}\n";
        let matched = page(vec![
            Some(NativeCodeSearchMatch::Content {
                start: 11,
                end: 15,
                start_line: 2,
                end_line: 2,
                excerpt: Some(NativeCodeSearchExcerpt {
                    context: PreviewByteRange { start: 0, end: 21 },
                    text: text.into(),
                }),
            }),
            Some(NativeCodeSearchMatch::Path { start: 4, end: 9 }),
            None,
        ])?;
        let bare = page(vec![None, None, None])?;
        let matched_body = encoded(matched.clone())?;
        let bare_body = encoded(bare.clone())?;
        let matched_reply = prepare(&matched_body, ReplyMode::ReadSession)?;
        let bare_reply = prepare(&bare_body, ReplyMode::ReadSession)?;
        assert!(
            matched_reply.decoded_retained_limit()?
                >= bare_reply.decoded_retained_limit()? + u64::try_from(text.len())?
        );
        assert_eq!(matched_reply.decode()?.payload, matched);
        assert_eq!(bare_reply.decode()?.payload, bare);
        // The matches are read-session data, never a publication reply.
        assert!(prepare(&encoded(matched)?, ReplyMode::Publication).is_err());
        let oversized = page(vec![None; usize::try_from(MAX_NATIVE_TEXT_TOP_K)? + 1])?;
        assert!(
            matches!(prepare(&encoded(oversized)?, ReplyMode::ReadSession), Err(NativeUdsError::Protocol(message))
            if message == "retained read array exceeds typed bound")
        );
        Ok(())
    }

    #[test]
    fn known_field_in_reply_tag_has_a_bounded_diagnostic() {
        use serde::Deserialize as _;
        use serde::de::value::{Error, StrDeserializer};

        assert!(known_identifier("ranking"));
        let tag = PublicationVariant::deserialize(StrDeserializer::<Error>::new("ranking"));
        assert!(
            matches!(tag, Err(error) if error.to_string() == "unsupported admitted Native reply variant")
        );
    }

    #[test]
    fn token_preflight_rejects_oversized_identifier_indefinite_text_bytes_and_depth()
    -> Result<(), Box<dyn std::error::Error>> {
        use serde::ser::SerializeMap as _;

        struct OversizedIdentifier;
        impl serde::Serialize for OversizedIdentifier {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("request_id", &41_u64)?;
                let malformed = "x".repeat(MAX_PUBLICATION_IDENTIFIER_BYTES.saturating_add(1));
                map.serialize_entry(&malformed, &0_u8)?;
                map.end()
            }
        }
        let mut bytes = Vec::new();
        ciborium::ser::into_writer(&OversizedIdentifier, &mut bytes)?;
        if !matches!(
            decode(&bytes),
            Err(NativeUdsError::Protocol(message))
                if message == "Native publication identifier exceeds 32 bytes"
        ) {
            return Err("oversized identifier reached eager decoder".into());
        }
        if preflight_canonical_cbor(&[0x7f, 0xff], false).is_ok() {
            return Err("indefinite text reached eager decoder".into());
        }
        if !matches!(
            preflight_canonical_cbor(&[0x58, 0xff], false),
            Err(NativeUdsError::Protocol(message))
                if message == "Native publication CBOR byte strings are outside the canonical wire"
        ) {
            return Err("byte string reached eager decoder".into());
        }
        let byte_message = [
            0xa1, 0x67, b'm', b'e', b's', b's', b'a', b'g', b'e', 0x59, 0x10, 0x01,
        ];
        if !matches!(
            preflight_canonical_cbor(&byte_message, false),
            Err(NativeUdsError::Protocol(message))
                if message == "Native publication CBOR byte strings are outside the canonical wire"
        ) {
            return Err("oversized byte string message reached eager decoder".into());
        }
        let byte_variant = [0xa1, 0x41, b'E', 0xf6];
        if !matches!(
            preflight_canonical_cbor(&byte_variant, false),
            Err(NativeUdsError::Protocol(message))
                if message == "Native publication CBOR map key is not text"
        ) {
            return Err("byte string variant reached eager decoder".into());
        }
        let mut nested = vec![0x81; MAX_PUBLICATION_CBOR_DEPTH.saturating_add(1)];
        nested.push(0xf6);
        if preflight_canonical_cbor(&nested, false).is_ok() {
            return Err("deep CBOR reached eager decoder".into());
        }
        Ok(())
    }
}
