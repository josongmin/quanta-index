use super::{RuntimeDocFacetRecord, RuntimeEdgeAuthorityRecord, RuntimeSnapshotRecord, referenced_product_chunks};
use crate::{ChunkId, ManifestGeneration, RepoId, RevisionId};
use core::fmt;
use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{self, MapAccess, Visitor},
    ser::SerializeStruct,
};

/// Product's contribution to the operating catalog. Source apply time and
/// changed entries come from the other producer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrivateProductCatalogRowsV1 {
    pub repo_id: RepoId,
    pub revision_id: RevisionId,
    pub generation: ManifestGeneration,
    pub overlay_epoch_ms: u64,
    pub facet_entries: Vec<RuntimeDocFacetRecord>,
    pub snapshot_entries: Vec<RuntimeSnapshotRecord>,
    pub affected_entries: Vec<RuntimeEdgeAuthorityRecord>,
    pub invalidated_by_entries: Vec<RuntimeEdgeAuthorityRecord>,
}

impl PrivateProductCatalogRowsV1 {
    pub fn referenced_chunks_v1(&self) -> impl Iterator<Item = &ChunkId> {
        referenced_product_chunks(
            &self.facet_entries,
            &self.snapshot_entries,
            &self.affected_entries,
            &self.invalidated_by_entries,
        )
    }
}

const PRODUCT_ROWS_FIELDS: &[&str] = &[
    "repo_id",
    "revision_id",
    "generation",
    "overlay_epoch_ms",
    "facet_entries",
    "snapshot_entries",
    "affected_entries",
    "invalidated_by_entries",
];

impl Serialize for PrivateProductCatalogRowsV1 {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut row = serializer
            .serialize_struct("PrivateProductCatalogRowsV1", PRODUCT_ROWS_FIELDS.len())?;
        row.serialize_field("repo_id", &self.repo_id)?;
        row.serialize_field("revision_id", &self.revision_id)?;
        row.serialize_field("generation", &self.generation)?;
        row.serialize_field("overlay_epoch_ms", &self.overlay_epoch_ms)?;
        row.serialize_field("facet_entries", &self.facet_entries)?;
        row.serialize_field("snapshot_entries", &self.snapshot_entries)?;
        row.serialize_field("affected_entries", &self.affected_entries)?;
        row.serialize_field("invalidated_by_entries", &self.invalidated_by_entries)?;
        row.end()
    }
}

struct ProductRowsVisitorV1;

fn read_product_field<'de, A, T>(
    map: &mut A,
    field: &mut Option<T>,
    key: &'static str,
) -> Result<(), A::Error>
where
    A: MapAccess<'de>,
    T: Deserialize<'de>,
{
    if field.is_some() {
        return Err(de::Error::duplicate_field(key));
    }
    *field = Some(map.next_value()?);
    Ok(())
}

impl<'de> Visitor<'de> for ProductRowsVisitorV1 {
    type Value = PrivateProductCatalogRowsV1;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a private Product catalog row map")
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut repo_id = None;
        let mut revision_id = None;
        let mut generation = None;
        let mut overlay_epoch_ms = None;
        let mut facet_entries = None;
        let mut snapshot_entries = None;
        let mut affected_entries = None;
        let mut invalidated_by_entries = None;
        while let Some(field) = map.next_key::<String>()? {
            match field.as_str() {
                "repo_id" => read_product_field(&mut map, &mut repo_id, "repo_id")?,
                "revision_id" => read_product_field(&mut map, &mut revision_id, "revision_id")?,
                "generation" => read_product_field(&mut map, &mut generation, "generation")?,
                "overlay_epoch_ms" => {
                    read_product_field(&mut map, &mut overlay_epoch_ms, "overlay_epoch_ms")?
                }
                "facet_entries" => {
                    read_product_field(&mut map, &mut facet_entries, "facet_entries")?
                }
                "snapshot_entries" => {
                    read_product_field(&mut map, &mut snapshot_entries, "snapshot_entries")?
                }
                "affected_entries" => {
                    read_product_field(&mut map, &mut affected_entries, "affected_entries")?
                }
                "invalidated_by_entries" => read_product_field(
                    &mut map,
                    &mut invalidated_by_entries,
                    "invalidated_by_entries",
                )?,
                _ => return Err(de::Error::unknown_field(&field, PRODUCT_ROWS_FIELDS)),
            }
        }
        Ok(PrivateProductCatalogRowsV1 {
            repo_id: repo_id.ok_or_else(|| de::Error::missing_field("repo_id"))?,
            revision_id: revision_id.ok_or_else(|| de::Error::missing_field("revision_id"))?,
            generation: generation.ok_or_else(|| de::Error::missing_field("generation"))?,
            overlay_epoch_ms: overlay_epoch_ms
                .ok_or_else(|| de::Error::missing_field("overlay_epoch_ms"))?,
            facet_entries: facet_entries
                .ok_or_else(|| de::Error::missing_field("facet_entries"))?,
            snapshot_entries: snapshot_entries
                .ok_or_else(|| de::Error::missing_field("snapshot_entries"))?,
            affected_entries: affected_entries
                .ok_or_else(|| de::Error::missing_field("affected_entries"))?,
            invalidated_by_entries: invalidated_by_entries
                .ok_or_else(|| de::Error::missing_field("invalidated_by_entries"))?,
        })
    }
}

impl<'de> Deserialize<'de> for PrivateProductCatalogRowsV1 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_struct(
            "PrivateProductCatalogRowsV1",
            PRODUCT_ROWS_FIELDS,
            ProductRowsVisitorV1,
        )
    }
}
