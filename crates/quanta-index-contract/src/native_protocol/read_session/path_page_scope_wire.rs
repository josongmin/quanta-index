//! The path-page request keeps its original four-field wire when unscoped.

use std::fmt;

use serde::{
    Serializer,
    de::{MapAccess, SeqAccess, VariantAccess, Visitor},
    ser::SerializeStructVariant,
};

use super::{NativeReadSessionId, NativeTextPathCursorV1};
use crate::{RepoId, TextQueryRequest, index::IndexInstanceId};

type Fields = (
    NativeReadSessionId,
    IndexInstanceId,
    TextQueryRequest,
    Option<NativeTextPathCursorV1>,
    Option<RepoId>,
);

const FIELDS: &[&str] = &["session", "instance", "query", "after", "repository"];

pub(super) fn serialize_variant<S: Serializer>(
    serializer: S,
    name: &'static str,
    index: u32,
    variant: &'static str,
    session: &NativeReadSessionId,
    instance: &IndexInstanceId,
    query: &TextQueryRequest,
    after: &Option<NativeTextPathCursorV1>,
    repository: &Option<RepoId>,
) -> Result<S::Ok, S::Error> {
    let count = if repository.is_some() { 5 } else { 4 };
    let mut state = serializer.serialize_struct_variant(name, index, variant, count)?;
    state.serialize_field("session", session)?;
    state.serialize_field("instance", instance)?;
    state.serialize_field("query", query)?;
    state.serialize_field("after", after)?;
    if let Some(repository) = repository {
        state.serialize_field("repository", repository)?;
    }
    state.end()
}

pub(super) fn deserialize_variant<'de, A: VariantAccess<'de>>(
    variant: A,
) -> Result<Fields, A::Error> {
    struct RecordVisitor;

    impl<'de> Visitor<'de> for RecordVisitor {
        type Value = Fields;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a closed Native path-page request")
        }

        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Fields, M::Error> {
            let mut session = None;
            let mut instance = None;
            let mut query = None;
            // Both current nullable `after` and new `repository` need a
            // separate seen state: null is a value, not an absent key.
            let mut after = None;
            let mut repository = None;
            while let Some(key) =
                map.next_key_seed(quanta_index_contract_base::ClosedFieldKeySeedV1(FIELDS))?
            {
                match key {
                    "session" if session.is_none() => session = Some(map.next_value()?),
                    "instance" if instance.is_none() => instance = Some(map.next_value()?),
                    "query" if query.is_none() => query = Some(map.next_value()?),
                    "after" if after.is_none() => after = Some(map.next_value()?),
                    "repository" if repository.is_none() => repository = Some(map.next_value()?),
                    "session" | "instance" | "query" | "after" | "repository" => {
                        return Err(serde::de::Error::duplicate_field(key));
                    }
                    _ => unreachable!("closed field seed only returns schema keys"),
                }
            }
            Ok((
                session.ok_or_else(|| serde::de::Error::missing_field("session"))?,
                instance.ok_or_else(|| serde::de::Error::missing_field("instance"))?,
                query.ok_or_else(|| serde::de::Error::missing_field("query"))?,
                after.ok_or_else(|| serde::de::Error::missing_field("after"))?,
                repository.flatten(),
            ))
        }

        fn visit_seq<M: SeqAccess<'de>>(self, mut seq: M) -> Result<Fields, M::Error> {
            let session = seq
                .next_element()?
                .ok_or_else(|| serde::de::Error::invalid_length(0, &self))?;
            let instance = seq
                .next_element()?
                .ok_or_else(|| serde::de::Error::invalid_length(1, &self))?;
            let query = seq
                .next_element()?
                .ok_or_else(|| serde::de::Error::invalid_length(2, &self))?;
            let after = seq
                .next_element()?
                .ok_or_else(|| serde::de::Error::invalid_length(3, &self))?;
            let repository: Option<RepoId> = seq.next_element()?.flatten();
            if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(serde::de::Error::invalid_length(6, &self));
            }
            Ok((session, instance, query, after, repository))
        }
    }

    variant.struct_variant(FIELDS, RecordVisitor)
}
