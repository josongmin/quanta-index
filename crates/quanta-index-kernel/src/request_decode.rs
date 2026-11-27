//! Original-funded decoding of durable requests and their escaping backing.

use std::{fmt, ops::Deref};

use quanta_index_core::index::{
    HistoryAppendV1, HistoryGenerationAdvanceV1, HistoryTransition, IndexError, MemoryLease,
    MemoryLifetime, OperationKey, OwnerMutationSet, ProducerCompleteness, ProducerId,
    ProjectionBinding, ProjectionId, ProjectionTransition, SchemaId, SourceCut, SourceEvent,
    SourceHistoryBootstrapV1, SourceHistoryTransitionV1, SourceTransition, UpdateKind,
    UpdateRequest, ViewRef, WorkBudget, WorkClaim,
};
use quanta_index_core::index::{IndexInstanceId, ObjectRef, OwnerKey};
use serde::{
    Deserialize,
    de::{DeserializeSeed, EnumAccess, IgnoredAny, SeqAccess, VariantAccess, Visitor},
};
use serde_json::value::RawValue;

struct RequestFieldSeed {
    fields: &'static [&'static str],
    open: bool,
}

impl<'de> DeserializeSeed<'de> for RequestFieldSeed {
    type Value = Option<&'static str>;

    fn deserialize<D: serde::Deserializer<'de>>(self, decoder: D) -> Result<Self::Value, D::Error> {
        struct FieldVisitor(RequestFieldSeed);

        impl Visitor<'_> for FieldVisitor {
            type Value = Option<&'static str>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a request field name")
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                if let Some(field) = self.0.fields.iter().copied().find(|field| *field == value) {
                    Ok(Some(field))
                } else if self.0.open {
                    Ok(None)
                } else {
                    Err(E::unknown_field(value, self.0.fields))
                }
            }

            fn visit_bytes<E: serde::de::Error>(self, value: &[u8]) -> Result<Self::Value, E> {
                let name = std::str::from_utf8(value).map_err(|_error| {
                    E::invalid_value(serde::de::Unexpected::Bytes(value), &self)
                })?;
                self.visit_str(name)
            }
        }

        decoder.deserialize_identifier(FieldVisitor(self))
    }
}

// Decode only declared fields. Open census records still discard unrelated
// fields; strict request records reject them. RawValue fields borrow the input.
macro_rules! request_record_codec {
    ([$($generics:tt)*] $record:ty, $name:ident, $mode:ident { $($field:ident : $ty:ty $(= $default:ident)?),+ $(,)? }) => {
        impl<$($generics)*> serde::Deserialize<'de> for $record {
            fn deserialize<D: serde::Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
                const FIELDS: &[&str] = &[$(stringify!($field)),+];
                struct RecordVisitor<R>(std::marker::PhantomData<R>);
                impl<$($generics)*> Visitor<'de> for RecordVisitor<$record> {
                    type Value = $record;

                    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                        formatter.write_str(concat!("a ", stringify!($name), " record"))
                    }

                    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                        $(let mut $field: Option<$ty> = None;)+
                        while let Some(key) = map.next_key_seed(RequestFieldSeed {
                            fields: FIELDS,
                            open: request_record_codec!(@is_open $mode),
                        })? {
                            match key {
                                $(Some(stringify!($field)) => {
                                    if $field.is_some() {
                                        return Err(serde::de::Error::duplicate_field(stringify!($field)));
                                    }
                                    $field = Some(map.next_value::<$ty>()?);
                                },)+
                                None => { let _: IgnoredAny = map.next_value()?; },
                                Some(_) => unreachable!("field seed only returns known names"),
                            }
                        }
                        Ok($name { $($field: request_record_codec!(@value $field $(= $default)?),)+ })
                    }

                    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Self::Value, A::Error> {
                        $(let $field = request_record_codec!(@sequence sequence $field : $ty $(= $default)?);)+
                        if sequence.next_element::<IgnoredAny>()?.is_some() {
                            return Err(serde::de::Error::invalid_length(FIELDS.len().saturating_add(1), &self));
                        }
                        Ok($name { $($field,)+ })
                    }
                }
                decoder.deserialize_struct(stringify!($name), FIELDS, RecordVisitor::<$record>(std::marker::PhantomData))
            }
        }
    };
    (@is_open closed) => { false };
    (@is_open open) => { true };
    (@value $field:ident) => {
        $field.ok_or_else(|| serde::de::Error::missing_field(stringify!($field)))?
    };
    (@value $field:ident = default) => { $field.unwrap_or_default() };
    (@sequence $sequence:ident $field:ident : $ty:ty) => {
        $sequence.next_element::<$ty>()?.ok_or_else(|| serde::de::Error::missing_field(stringify!($field)))?
    };
    (@sequence $sequence:ident $field:ident : $ty:ty = default) => {
        $sequence.next_element::<$ty>()?.ok_or_else(|| serde::de::Error::missing_field(stringify!($field)))?
    };
}

pub(crate) struct LoadedRequest {
    request: UpdateRequest,
    // The request's Vec/Box backing dies before its retained allocation grant.
    _memory: Option<MemoryLease>,
}

impl Deref for LoadedRequest {
    type Target = UpdateRequest;

    fn deref(&self) -> &Self::Target {
        &self.request
    }
}

struct Header<'a> {
    operation: OperationKey,
    expected_view: ViewRef,
    kind: RawKind<'a>,
}
request_record_codec!(['de: 'a, 'a] Header<'a>, Header, closed {
    operation: OperationKey,
    expected_view: ViewRef,
    kind: RawKind<'a>,
});

enum KindTag {
    SourceAdvance,
    SourceHistoryAdvance,
    SourceHistoryBootstrap,
    SourceResync,
    SourceHistoryResync,
    ProjectionAdvance,
    HistoryAdvance,
    HistoryAppend,
    Reconfigure,
    CompactSourceLocal,
    Materialize,
}
quanta_index_contract::native_serde_enum!(KindTag {
    units {
        SourceAdvance = 0, SourceHistoryAdvance = 1, SourceResync = 2,
        ProjectionAdvance = 3, HistoryAdvance = 4, HistoryAppend = 5,
        Reconfigure = 6, CompactSourceLocal = 7, Materialize = 8, SourceHistoryResync = 9,
        SourceHistoryBootstrap = 10,
    }
    newtypes { }
    records { }
});

struct RawKind<'a> {
    tag: KindTag,
    payload: &'a RawValue,
}

impl<'de: 'a, 'a> Deserialize<'de> for RawKind<'a> {
    fn deserialize<D: serde::Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
        struct KindVisitor;

        impl<'de> Visitor<'de> for KindVisitor {
            type Value = RawKind<'de>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("one closed UpdateKind variant")
            }

            fn visit_enum<A: EnumAccess<'de>>(self, variants: A) -> Result<Self::Value, A::Error> {
                let (tag, payload) = variants.variant::<KindTag>()?;
                Ok(RawKind {
                    tag,
                    payload: payload.newtype_variant()?,
                })
            }
        }

        decoder.deserialize_enum(
            "UpdateKind",
            &[
                "SourceAdvance",
                "SourceHistoryAdvance",
                "SourceHistoryBootstrap",
                "SourceResync",
                "ProjectionAdvance",
                "HistoryAdvance",
                "HistoryAppend",
                "Reconfigure",
                "CompactSourceLocal",
                "Materialize",
                "SourceHistoryResync",
            ],
            KindVisitor,
        )
    }
}

struct SourceParts<'a> {
    expected_source: SourceCut,
    owners: OwnerMutationSet,
    events: &'a RawValue,
}
request_record_codec!(['de: 'a, 'a] SourceParts<'a>, SourceParts, closed {
    expected_source: SourceCut,
    owners: OwnerMutationSet,
    events: &'a RawValue,
});

struct SourceHistoryParts<'a> {
    source: SourceParts<'a>,
    history: &'a RawValue,
}
request_record_codec!(['de: 'a, 'a] SourceHistoryParts<'a>, SourceHistoryParts, closed {
    source: SourceParts<'a>,
    history: &'a RawValue,
});

struct ResyncParts<'a> {
    prior_epoch: u64,
    transition: SourceParts<'a>,
}
request_record_codec!(['de: 'a, 'a] ResyncParts<'a>, ResyncParts, closed {
    prior_epoch: u64,
    transition: SourceParts<'a>,
});

struct HistoryResyncParts<'a> {
    prior_epoch: u64,
    transition: SourceHistoryParts<'a>,
}
request_record_codec!(['de: 'a, 'a] HistoryResyncParts<'a>, HistoryResyncParts, closed {
    prior_epoch: u64,
    transition: SourceHistoryParts<'a>,
});

// Copy is a compile-time constraint on these heap-free variant payloads.
#[derive(Clone, Copy)]
struct ReconfigureParts {
    profile: quanta_index_core::index::ObjectRef,
}
request_record_codec!(['de] ReconfigureParts, ReconfigureParts, closed {
    profile: ObjectRef,
});

struct CompactSourceLocalParts {
    instance: IndexInstanceId,
    expected_artifact: ObjectRef,
    owner: OwnerKey,
}
request_record_codec!(['de] CompactSourceLocalParts, CompactSourceLocalParts, closed {
    instance: IndexInstanceId,
    expected_artifact: ObjectRef,
    owner: OwnerKey,
});

#[derive(Clone, Copy)]
struct MaterializeParts {
    claim: WorkClaim,
}
request_record_codec!(['de] MaterializeParts, MaterializeParts, closed {
    claim: WorkClaim,
});

struct ProjectionParts<'a> {
    projection: ProjectionId,
    producer: ProducerId,
    expected: Option<ProjectionBinding>,
    target_source: SourceCut,
    schema: SchemaId,
    producer_policy: quanta_index_core::index::Digest,
    dependency_context: quanta_index_core::index::Digest,
    completeness: ProducerCompleteness,
    owners: OwnerMutationSet,
    events: &'a RawValue,
}
request_record_codec!(['de: 'a, 'a] ProjectionParts<'a>, ProjectionParts, closed {
    projection: ProjectionId,
    producer: ProducerId,
    expected: Option<ProjectionBinding>,
    target_source: SourceCut,
    schema: SchemaId,
    producer_policy: quanta_index_core::index::Digest,
    dependency_context: quanta_index_core::index::Digest,
    completeness: ProducerCompleteness,
    owners: OwnerMutationSet,
    events: &'a RawValue,
});

/// Allocation census only. The canonical HistoryTransition decoder below
/// still owns required/closed fields, identifiers and digest validation.
struct HistoryNameLayout {
    expected: Option<HistoryCutNames>,
    next: HistoryCutNames,
}
request_record_codec!(['de] HistoryNameLayout, HistoryNameLayout, open {
    expected: Option<HistoryCutNames> = default,
    next: HistoryCutNames,
});

struct HistoryAppendNameLayout {
    expected: HistoryCutNames,
}
request_record_codec!(['de] HistoryAppendNameLayout, HistoryAppendNameLayout, open {
    expected: HistoryCutNames,
});

struct HistoryCutNames {
    generation: HistoryGenerationNames,
}
request_record_codec!(['de] HistoryCutNames, HistoryCutNames, open {
    generation: HistoryGenerationNames,
});

struct HistoryGenerationNames {
    repo_id: StringBytes,
    revision_id: StringBytes,
}
request_record_codec!(['de] HistoryGenerationNames, HistoryGenerationNames, open {
    repo_id: StringBytes,
    revision_id: StringBytes,
});

struct StringBytes(usize);

impl<'de> Deserialize<'de> for StringBytes {
    fn deserialize<D: serde::Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
        struct CountString;
        impl serde::de::Visitor<'_> for CountString {
            type Value = StringBytes;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a History identity string")
            }
            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                Ok(StringBytes(value.len()))
            }
        }
        decoder.deserialize_str(CountString)
    }
}

struct CountEvents<'a>(&'a WorkBudget);

impl<'de> DeserializeSeed<'de> for CountEvents<'_> {
    type Value = usize;

    fn deserialize<D: serde::Deserializer<'de>>(self, decoder: D) -> Result<usize, D::Error> {
        decoder.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for CountEvents<'_> {
    type Value = usize;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a durable source event array")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<usize, A::Error> {
        let mut count = 0usize;
        loop {
            self.0.checkpoint().map_err(serde::de::Error::custom)?;
            if sequence.next_element::<IgnoredAny>()?.is_none() {
                return Ok(count);
            }
            count = count
                .checked_add(1)
                .ok_or_else(|| serde::de::Error::custom("request event count overflow"))?;
        }
    }
}

struct EventsSeed<'a> {
    events: Vec<SourceEvent>,
    count: usize,
    budget: &'a WorkBudget,
}

impl<'de> DeserializeSeed<'de> for EventsSeed<'_> {
    type Value = Vec<SourceEvent>;

    fn deserialize<D: serde::Deserializer<'de>>(self, decoder: D) -> Result<Self::Value, D::Error> {
        decoder.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for EventsSeed<'_> {
    type Value = Vec<SourceEvent>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the admitted durable event array")
    }

    fn visit_seq<A: SeqAccess<'de>>(mut self, mut sequence: A) -> Result<Self::Value, A::Error> {
        loop {
            self.budget.checkpoint().map_err(serde::de::Error::custom)?;
            // Check the bound before decoding another record or growing output.
            if self.events.len() == self.count {
                if sequence.next_element::<IgnoredAny>()?.is_some() {
                    return Err(serde::de::Error::custom("request event census changed"));
                }
                return Ok(self.events);
            }
            let event = sequence
                .next_element::<SourceEvent>()?
                .ok_or_else(|| serde::de::Error::custom("request event census changed"))?;
            self.events.push(event);
        }
    }
}

fn read<'de, T: Deserialize<'de>>(bytes: &'de [u8], budget: &WorkBudget) -> Result<T, IndexError> {
    budget.checkpoint()?;
    let result = serde_json::from_slice(bytes)
        .map_err(|error| IndexError::CorruptObject(format!("durable request: {error}")));
    budget.checkpoint()?;
    result
}

fn events(
    raw: &RawValue,
    boxed_bytes: usize,
    budget: &WorkBudget,
) -> Result<(Vec<SourceEvent>, Option<MemoryLease>), IndexError> {
    let mut decoder = serde_json::Deserializer::from_str(raw.get());
    let count = CountEvents(budget)
        .deserialize(&mut decoder)
        .map_err(|error| IndexError::CorruptObject(format!("request event census: {error}")));
    budget.checkpoint()?;
    let count = count?;
    decoder.end().map_err(|error| {
        IndexError::CorruptObject(format!("request event census trailing input: {error}"))
    })?;
    let backing_bytes = count
        .checked_mul(std::mem::size_of::<SourceEvent>())
        .and_then(|bytes| bytes.checked_add(boxed_bytes))
        .ok_or(IndexError::ResourceLimited)?;
    let memory = if backing_bytes == 0 {
        None
    } else {
        budget.reserve_memory(
            u64::try_from(backing_bytes).map_err(|_error| IndexError::ResourceLimited)?,
            MemoryLifetime::Retained,
        )?
    };
    let mut events = Vec::new();
    events
        .try_reserve_exact(count)
        .map_err(|_error| IndexError::ResourceLimited)?;
    let mut decoder = serde_json::Deserializer::from_str(raw.get());
    let result = EventsSeed {
        events,
        count,
        budget,
    }
    .deserialize(&mut decoder)
    .map_err(|error| IndexError::CorruptObject(format!("request events: {error}")));
    budget.checkpoint()?;
    let event_rows = result?;
    decoder.end().map_err(|error| {
        IndexError::CorruptObject(format!("request events trailing input: {error}"))
    })?;
    Ok((event_rows, memory))
}

fn source_history(
    parts: SourceHistoryParts<'_>,
    budget: &WorkBudget,
) -> Result<(Box<SourceHistoryTransitionV1>, Option<MemoryLease>), IndexError> {
    let history_raw = parts.history.get().as_bytes();
    let layout: HistoryAppendNameLayout = read(history_raw, budget)?;
    let backing = std::mem::size_of::<SourceHistoryTransitionV1>()
        .checked_add(layout.expected.generation.repo_id.0)
        .and_then(|size| size.checked_add(layout.expected.generation.revision_id.0))
        .ok_or(IndexError::ResourceLimited)?;
    let (events, memory) = events(parts.source.events, backing, budget)?;
    let history: HistoryGenerationAdvanceV1 = read(history_raw, budget)?;
    Ok((
        Box::new(SourceHistoryTransitionV1 {
            source: SourceTransition {
                expected_source: parts.source.expected_source,
                owners: parts.source.owners,
                events,
            },
            history,
        }),
        memory,
    ))
}

fn source_history_bootstrap(
    parts: SourceHistoryParts<'_>,
    budget: &WorkBudget,
) -> Result<(Box<SourceHistoryBootstrapV1>, Option<MemoryLease>), IndexError> {
    let history_raw = parts.history.get().as_bytes();
    let layout: HistoryNameLayout = read(history_raw, budget)?;
    let mut names = layout.expected.iter().chain(std::iter::once(&layout.next));
    let backing = names.try_fold(
        std::mem::size_of::<SourceHistoryBootstrapV1>(),
        |size, cut| {
            size.checked_add(cut.generation.repo_id.0)
                .and_then(|size| size.checked_add(cut.generation.revision_id.0))
                .ok_or(IndexError::ResourceLimited)
        },
    )?;
    let (events, memory) = events(parts.source.events, backing, budget)?;
    let history: HistoryTransition = read(history_raw, budget)?;
    Ok((
        Box::new(SourceHistoryBootstrapV1 {
            source: SourceTransition {
                expected_source: parts.source.expected_source,
                owners: parts.source.owners,
                events,
            },
            history,
        }),
        memory,
    ))
}

pub(crate) fn decode(bytes: &[u8], budget: &WorkBudget) -> Result<LoadedRequest, IndexError> {
    budget.checkpoint()?;
    // This parser allowance funds copied/escaped serde keys and scratch. It
    // does not stand in for the separately retained event/Box backing below.
    let allowance = bytes
        .len()
        .checked_mul(8)
        .and_then(|bytes| bytes.checked_add(512))
        .ok_or(IndexError::ResourceLimited)?;
    let _parser = budget.reserve_memory(
        u64::try_from(allowance).map_err(|_error| IndexError::ResourceLimited)?,
        MemoryLifetime::Temporary,
    )?;
    let header: Header<'_> = read(bytes, budget)?;
    let raw = header.kind.payload.get().as_bytes();
    let (kind, memory) = match header.kind.tag {
        KindTag::SourceAdvance => {
            let parts: SourceParts<'_> = read(raw, budget)?;
            let (events, memory) = events(parts.events, 0, budget)?;
            (
                UpdateKind::SourceAdvance(SourceTransition {
                    expected_source: parts.expected_source,
                    owners: parts.owners,
                    events,
                }),
                memory,
            )
        }
        KindTag::SourceHistoryAdvance => {
            let (transition, memory) = source_history(read(raw, budget)?, budget)?;
            (UpdateKind::SourceHistoryAdvance(transition), memory)
        }
        KindTag::SourceHistoryBootstrap => {
            let (transition, memory) = source_history_bootstrap(read(raw, budget)?, budget)?;
            (UpdateKind::SourceHistoryBootstrap(transition), memory)
        }
        KindTag::SourceResync => {
            let parts: ResyncParts<'_> = read(raw, budget)?;
            let (events, memory) = events(parts.transition.events, 0, budget)?;
            (
                UpdateKind::SourceResync {
                    prior_epoch: parts.prior_epoch,
                    transition: SourceTransition {
                        expected_source: parts.transition.expected_source,
                        owners: parts.transition.owners,
                        events,
                    },
                },
                memory,
            )
        }
        KindTag::SourceHistoryResync => {
            let parts: HistoryResyncParts<'_> = read(raw, budget)?;
            let (transition, memory) = source_history(parts.transition, budget)?;
            (
                UpdateKind::SourceHistoryResync {
                    prior_epoch: parts.prior_epoch,
                    transition,
                },
                memory,
            )
        }
        KindTag::ProjectionAdvance => {
            let parts: ProjectionParts<'_> = read(raw, budget)?;
            let (events, memory) = events(
                parts.events,
                std::mem::size_of::<ProjectionTransition>(),
                budget,
            )?;
            (
                UpdateKind::ProjectionAdvance(Box::new(ProjectionTransition {
                    projection: parts.projection,
                    producer: parts.producer,
                    expected: parts.expected,
                    target_source: parts.target_source,
                    schema: parts.schema,
                    producer_policy: parts.producer_policy,
                    dependency_context: parts.dependency_context,
                    completeness: parts.completeness,
                    owners: parts.owners,
                    events,
                })),
                memory,
            )
        }
        KindTag::HistoryAdvance => {
            // Census the decoded string lengths without owning them, then
            // fund their escaping backing before canonical decoding. Parser
            // scratch is already admitted by the enclosing temporary grant.
            let layout: HistoryNameLayout = read(raw, budget)?;
            let retained_bytes = layout
                .expected
                .iter()
                .chain(std::iter::once(&layout.next))
                .try_fold(0_usize, |bytes, cut| {
                    bytes
                        .checked_add(cut.generation.repo_id.0)
                        .and_then(|bytes| bytes.checked_add(cut.generation.revision_id.0))
                        .ok_or(IndexError::ResourceLimited)
                })?;
            let memory = budget.reserve_memory(
                u64::try_from(retained_bytes).map_err(|_| IndexError::ResourceLimited)?,
                MemoryLifetime::Retained,
            )?;
            let transition: HistoryTransition = read(raw, budget)?;
            (UpdateKind::HistoryAdvance(transition), memory)
        }
        KindTag::HistoryAppend => {
            let layout: HistoryAppendNameLayout = read(raw, budget)?;
            let retained_bytes = layout
                .expected
                .generation
                .repo_id
                .0
                .checked_add(layout.expected.generation.revision_id.0)
                .ok_or(IndexError::ResourceLimited)?;
            let memory = budget.reserve_memory(
                u64::try_from(retained_bytes).map_err(|_| IndexError::ResourceLimited)?,
                MemoryLifetime::Retained,
            )?;
            let append: HistoryAppendV1 = read(raw, budget)?;
            (UpdateKind::HistoryAppend(append), memory)
        }
        KindTag::Reconfigure => {
            let parts: ReconfigureParts = read(raw, budget)?;
            (
                UpdateKind::Reconfigure {
                    profile: parts.profile,
                },
                None,
            )
        }
        KindTag::CompactSourceLocal => {
            let parts: CompactSourceLocalParts = read(raw, budget)?;
            (
                UpdateKind::CompactSourceLocal {
                    instance: parts.instance,
                    expected_artifact: parts.expected_artifact,
                    owner: parts.owner,
                },
                None,
            )
        }
        KindTag::Materialize => {
            let parts: MaterializeParts = read(raw, budget)?;
            (UpdateKind::Materialize { claim: parts.claim }, None)
        }
    };
    let loaded = LoadedRequest {
        request: UpdateRequest {
            operation: header.operation,
            expected_view: header.expected_view,
            kind,
        },
        _memory: memory,
    };
    budget.checkpoint()?;
    Ok(loaded)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicU64, Ordering},
        },
        time::{Duration, Instant},
    };

    use quanta_index_core::{
        CancelHandleV1,
        index::{MemoryLeaseOwner, MemoryScope, MemoryScopePort, WorkLimits},
    };

    use super::*;
    use crate::{request_preparation::tests::requests, staging_payload::tests::require};

    pub(crate) struct Ledger {
        cap: u64,
        live: AtomicU64,
        retained_attempts: AtomicU64,
        cancel_on_retained: Option<CancelHandleV1>,
    }

    impl Ledger {
        pub(crate) fn live(&self) -> u64 {
            self.live.load(Ordering::SeqCst)
        }
    }

    impl MemoryLeaseOwner for Ledger {
        fn release(&self, bytes: u64) {
            let _prior = self.live.fetch_sub(bytes, Ordering::SeqCst);
        }
    }

    struct Scope(Arc<Ledger>);

    impl MemoryScopePort for Scope {
        fn reserve(&self, bytes: u64, lifetime: MemoryLifetime) -> Result<MemoryLease, IndexError> {
            if lifetime == MemoryLifetime::Retained {
                let _prior = self.0.retained_attempts.fetch_add(1, Ordering::SeqCst);
            }
            let _previous_live = self
                .0
                .live
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |live| {
                    live.checked_add(bytes).filter(|next| *next <= self.0.cap)
                })
                .map_err(|_prior| IndexError::ResourceLimited)?;
            if lifetime == MemoryLifetime::Retained
                && let Some(cancel) = &self.0.cancel_on_retained
            {
                cancel.cancel();
            }
            Ok(MemoryLease::new(bytes, self.0.clone()))
        }
    }

    pub(crate) fn scoped(
        cap: u64,
        late_cancel: bool,
    ) -> Result<(WorkBudget, Arc<Ledger>), IndexError> {
        let mut budget = WorkBudget::new(
            WorkLimits {
                reads: 1_000,
                writes: 1_000,
                bytes: 1_000_000,
                mutations: 1_000,
            },
            Instant::now()
                .checked_add(Duration::from_secs(30))
                .ok_or(IndexError::ResourceLimited)?,
        );
        let ledger = Arc::new(Ledger {
            cap,
            live: AtomicU64::new(0),
            retained_attempts: AtomicU64::new(0),
            cancel_on_retained: late_cancel.then(|| budget.request().cancel_handle()),
        });
        budget.bind_memory_scope(Some(MemoryScope::new(Arc::new(Scope(ledger.clone())))));
        Ok((budget, ledger))
    }

    fn retained_gold(request: &UpdateRequest) -> Result<u64, Box<dyn std::error::Error>> {
        let bytes = match &request.kind {
            UpdateKind::SourceAdvance(transition) | UpdateKind::SourceResync { transition, .. } => {
                std::mem::size_of_val(transition.events.as_slice())
            }
            UpdateKind::ProjectionAdvance(transition) => {
                std::mem::size_of_val(transition.events.as_slice())
                    .checked_add(std::mem::size_of_val(transition.as_ref()))
                    .ok_or(IndexError::ResourceLimited)?
            }
            UpdateKind::SourceHistoryAdvance(transition)
            | UpdateKind::SourceHistoryResync { transition, .. } => {
                let generation = &transition.history.expected.generation;
                std::mem::size_of_val(transition.source.events.as_slice())
                    .checked_add(std::mem::size_of_val(transition.as_ref()))
                    .and_then(|size| size.checked_add(generation.repo_id.as_str().len()))
                    .and_then(|size| size.checked_add(generation.revision_id.as_str().len()))
                    .ok_or(IndexError::ResourceLimited)?
            }
            UpdateKind::SourceHistoryBootstrap(transition) => {
                let mut names = transition
                    .history
                    .expected
                    .iter()
                    .chain(std::iter::once(&transition.history.next));
                let backing =
                    names.try_fold(std::mem::size_of_val(transition.as_ref()), |size, cut| {
                        size.checked_add(cut.generation.repo_id.as_str().len())
                            .and_then(|size| {
                                size.checked_add(cut.generation.revision_id.as_str().len())
                            })
                            .ok_or(IndexError::ResourceLimited)
                    })?;
                std::mem::size_of_val(transition.source.events.as_slice())
                    .checked_add(backing)
                    .ok_or(IndexError::ResourceLimited)?
            }
            UpdateKind::HistoryAdvance(transition) => transition
                .expected
                .iter()
                .chain(std::iter::once(&transition.next))
                .try_fold(0_usize, |bytes, cut| {
                    bytes
                        .checked_add(cut.generation.repo_id.as_str().len())
                        .and_then(|bytes| {
                            bytes.checked_add(cut.generation.revision_id.as_str().len())
                        })
                        .ok_or(IndexError::ResourceLimited)
                })?,
            UpdateKind::HistoryAppend(append) => append
                .expected
                .generation
                .repo_id
                .as_str()
                .len()
                .checked_add(append.expected.generation.revision_id.as_str().len())
                .ok_or(IndexError::ResourceLimited)?,
            UpdateKind::Reconfigure { .. }
            | UpdateKind::CompactSourceLocal { .. }
            | UpdateKind::Materialize { .. } => 0,
        };
        Ok(u64::try_from(bytes)?)
    }

    fn parser_floor(bytes: &[u8]) -> Result<u64, Box<dyn std::error::Error>> {
        u64::try_from(bytes.len())?
            .checked_mul(8)
            .and_then(|bytes| bytes.checked_add(512))
            .ok_or_else(|| IndexError::ResourceLimited.into())
    }

    #[test]
    fn all_request_kinds_match_old_codec_and_keep_only_actual_retained_backing()
    -> Result<(), Box<dyn std::error::Error>> {
        for request in requests() {
            let bytes = serde_json::to_vec(&request)?;
            let old: UpdateRequest = serde_json::from_slice(&bytes)?;
            let (budget, ledger) = scoped(u64::MAX, false)?;
            let loaded = decode(&bytes, &budget)?;
            require(*loaded == old && old == request && ledger.live() == retained_gold(&request)?)?;
            drop(budget);
            require(*loaded == request && ledger.live() == retained_gold(&request)?)?;
            drop(loaded);
            require(ledger.live() == 0)?;
        }
        Ok(())
    }

    #[test]
    fn sixty_five_events_refuse_retained_floor_before_vector_and_refund_parser()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut request = requests()
            .into_iter()
            .find(|request| matches!(request.kind, UpdateKind::SourceAdvance(_)))
            .ok_or(IndexError::Conflict)?;
        let UpdateKind::SourceAdvance(transition) = &mut request.kind else {
            return Err(IndexError::Conflict.into());
        };
        let event = *transition.events.first().ok_or(IndexError::Conflict)?;
        transition.events = vec![event; 65];
        let bytes = serde_json::to_vec(&request)?;
        // The parser is admitted; no byte remains for the independent event Vec.
        let parser_floor = parser_floor(&bytes)?;
        let (denied, ledger) = scoped(parser_floor, false)?;
        require(matches!(
            decode(&bytes, &denied),
            Err(IndexError::ResourceLimited)
        ))?;
        require(ledger.live() == 0 && ledger.retained_attempts.load(Ordering::SeqCst) == 1)?;
        let floor = parser_floor
            .checked_add(retained_gold(&request)?)
            .ok_or(IndexError::ResourceLimited)?;
        let (budget, ledger) = scoped(floor, false)?;
        let loaded = decode(&bytes, &budget)?;
        require(*loaded == request && ledger.live() == retained_gold(&request)?)?;
        drop(loaded);
        require(ledger.live() == 0)?;
        Ok(())
    }

    #[test]
    fn closed_record_corruption_matches_old_decoder_and_releases_all_custody()
    -> Result<(), Box<dyn std::error::Error>> {
        let source = requests()
            .into_iter()
            .find(|request| matches!(request.kind, UpdateKind::SourceAdvance(_)))
            .ok_or(IndexError::Conflict)?;
        let source_json = serde_json::to_string(&source)?;
        let projection = requests()
            .into_iter()
            .find(|request| matches!(request.kind, UpdateKind::ProjectionAdvance(_)))
            .ok_or(IndexError::Conflict)?;
        let projection_json = serde_json::to_string(&projection)?;
        let duplicate = source_json.replacen("\"events\":[", "\"events\":[],\"events\":[", 1);
        let unknown = source_json.replacen("\"events\":[", "\"unexpected\":0,\"events\":[", 1);
        let missing_nullable = projection_json.replacen("\"expected\":null,", "", 1);
        let invalid_event = source_json.replacen("\"events\":[{", "\"events\":[null,{", 1);
        for input in [
            duplicate,
            unknown,
            missing_nullable,
            invalid_event,
            format!("{source_json} null"),
            "{".into(),
        ] {
            require(serde_json::from_str::<UpdateRequest>(&input).is_err())?;
            let (budget, ledger) = scoped(u64::MAX, false)?;
            require(matches!(
                decode(input.as_bytes(), &budget),
                Err(IndexError::CorruptObject(_))
            ))?;
            require(ledger.live() == 0)?;
        }
        Ok(())
    }

    #[test]
    fn source_history_resync_refunds_retained_backing_when_history_input_is_missing()
    -> Result<(), Box<dyn std::error::Error>> {
        let request = requests()
            .into_iter()
            .find(|request| matches!(request.kind, UpdateKind::SourceHistoryResync { .. }))
            .ok_or(IndexError::Conflict)?;
        let mut wire = serde_json::to_value(request)?;
        // Keep the name layout and Source events valid so decoding reaches
        // retained admission before discovering the missing History input.
        let history = wire
            .pointer_mut("/kind/SourceHistoryResync/transition/history")
            .and_then(serde_json::Value::as_object_mut)
            .ok_or(IndexError::Conflict)?;
        let _removed = history.remove("input").ok_or(IndexError::Conflict)?;
        let bytes = serde_json::to_vec(&wire)?;
        require(serde_json::from_slice::<UpdateRequest>(&bytes).is_err())?;

        let (budget, ledger) = scoped(u64::MAX, false)?;
        require(matches!(
            decode(&bytes, &budget),
            Err(IndexError::CorruptObject(_))
        ))?;
        require(ledger.retained_attempts.load(Ordering::SeqCst) == 1)?;
        require(ledger.live() == 0)?;
        Ok(())
    }

    #[test]
    fn source_history_resync_requires_exact_decode_budget_and_refunds_it()
    -> Result<(), Box<dyn std::error::Error>> {
        let request = requests()
            .into_iter()
            .find(|request| matches!(request.kind, UpdateKind::SourceHistoryResync { .. }))
            .ok_or(IndexError::Conflict)?;
        let bytes = serde_json::to_vec(&request)?;
        let retained = retained_gold(&request)?;
        let exact = parser_floor(&bytes)?
            .checked_add(retained)
            .ok_or(IndexError::ResourceLimited)?;

        let (budget, ledger) = scoped(exact - 1, false)?;
        require(matches!(
            decode(&bytes, &budget),
            Err(IndexError::ResourceLimited)
        ))?;
        require(ledger.retained_attempts.load(Ordering::SeqCst) == 1)?;
        require(ledger.live() == 0)?;

        let (budget, ledger) = scoped(exact, false)?;
        let loaded = decode(&bytes, &budget)?;
        require(*loaded == request && ledger.live() == retained)?;
        drop(loaded);
        require(ledger.live() == 0)?;
        Ok(())
    }

    #[test]
    fn initial_and_post_reservation_original_cancel_never_become_corruption()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = requests();
        let advance = fixture
            .iter()
            .find(|request| matches!(request.kind, UpdateKind::ProjectionAdvance(_)))
            .ok_or(IndexError::Conflict)?;
        let resync = fixture
            .iter()
            .find(|request| matches!(request.kind, UpdateKind::SourceHistoryResync { .. }))
            .ok_or(IndexError::Conflict)?;
        for request in [advance, resync] {
            let bytes = serde_json::to_vec(request)?;
            let (budget, ledger) = scoped(0, false)?;
            budget.request().cancel_handle().cancel();
            require(matches!(
                decode(&bytes, &budget),
                Err(IndexError::Cancelled)
            ))?;
            require(ledger.live() == 0 && ledger.retained_attempts.load(Ordering::SeqCst) == 0)?;

            let (budget, ledger) = scoped(u64::MAX, true)?;
            require(matches!(
                decode(&bytes, &budget),
                Err(IndexError::Cancelled)
            ))?;
            require(ledger.live() == 0 && ledger.retained_attempts.load(Ordering::SeqCst) == 1)?;
        }
        Ok(())
    }
}
