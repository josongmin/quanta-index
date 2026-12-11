//! Render an approval input from Q's durable private Product row.

use std::fmt;

use quanta_index_contract::{ManifestGeneration, RepoId, RevisionId};
use quanta_index_core::index::{
    AttemptRef, Digest, IndexError, MemoryLease, MemoryLifetime, ObjectRef, OperationKey,
    WorkBudget, WorkUsage,
};
use serde::de::{self, MapAccess, Visitor};
use serde::ser::SerializeStruct;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{
    AccountedProductObservationV1, MAX_PAYLOAD_BYTES, PendingInputCustody,
    PrivateProductObservationV1, SqliteCatalog, check_attempt, json_size, require_attempt_root,
    require_prepared_input_roots, sql,
};

#[cfg(target_os = "linux")]
#[path = "approval_outbox.rs"]
mod approval_outbox;
#[cfg(target_os = "linux")]
pub use approval_outbox::PreparedProductApprovalOutboxV1;

const MAX_RESERVATION_BYTES: usize = 4096;

/// Exact Pending coordinates and original S wire supplied by the held lease.
pub struct PreparedProductApprovalOriginV1<'a> {
    pub attempt: AttemptRef,
    pub immutable_request: ObjectRef,
    pub prepared_claim_digest: Digest,
    pub prepared_inputs: (ObjectRef, ObjectRef),
    pub install_scope: Digest,
    pub reservation: &'a str,
}

const RESERVATION_FIELDS: &[&str] = &[
    "source_operation",
    "repo_id",
    "revision_id",
    "generation",
    "source_intent_digest",
    "predecessor_digest",
    "product_claim_digest",
];

struct OriginalReservation<'a> {
    source_operation: OperationKey,
    repo_id: RepoId,
    revision_id: RevisionId,
    generation: ManifestGeneration,
    source_intent_digest: &'a str,
    predecessor_digest: &'a str,
    product_claim_digest: &'a str,
}

struct ReservationVisitor;

fn read_product_field<'de, A: MapAccess<'de>, T: Deserialize<'de>>(
    map: &mut A,
    field: &mut Option<T>,
    key: &'static str,
) -> Result<(), A::Error> {
    if field.is_some() {
        return Err(de::Error::duplicate_field(key));
    }
    *field = Some(map.next_value()?);
    Ok(())
}

impl<'de> Visitor<'de> for ReservationVisitor {
    type Value = OriginalReservation<'de>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an original Prepared reservation")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut source_operation = None;
        let mut repo_id = None;
        let mut revision_id = None;
        let mut generation = None;
        let mut source_intent_digest = None;
        let mut predecessor_digest = None;
        let mut product_claim_digest = None;
        while let Some(field) = map.next_key::<String>()? {
            match field.as_str() {
                "source_operation" => {
                    read_product_field(&mut map, &mut source_operation, "source_operation")?
                }
                "repo_id" => read_product_field(&mut map, &mut repo_id, "repo_id")?,
                "revision_id" => read_product_field(&mut map, &mut revision_id, "revision_id")?,
                "generation" => read_product_field(&mut map, &mut generation, "generation")?,
                "source_intent_digest" => {
                    read_product_field(&mut map, &mut source_intent_digest, "source_intent_digest")?
                }
                "predecessor_digest" => {
                    read_product_field(&mut map, &mut predecessor_digest, "predecessor_digest")?
                }
                "product_claim_digest" => {
                    read_product_field(&mut map, &mut product_claim_digest, "product_claim_digest")?
                }
                _ => return Err(de::Error::unknown_field(&field, RESERVATION_FIELDS)),
            }
        }
        Ok(OriginalReservation {
            source_operation: source_operation
                .ok_or_else(|| de::Error::missing_field("source_operation"))?,
            repo_id: repo_id.ok_or_else(|| de::Error::missing_field("repo_id"))?,
            revision_id: revision_id.ok_or_else(|| de::Error::missing_field("revision_id"))?,
            generation: generation.ok_or_else(|| de::Error::missing_field("generation"))?,
            source_intent_digest: source_intent_digest
                .ok_or_else(|| de::Error::missing_field("source_intent_digest"))?,
            predecessor_digest: predecessor_digest
                .ok_or_else(|| de::Error::missing_field("predecessor_digest"))?,
            product_claim_digest: product_claim_digest
                .ok_or_else(|| de::Error::missing_field("product_claim_digest"))?,
        })
    }
}

impl<'de> Deserialize<'de> for OriginalReservation<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(ReservationVisitor)
    }
}

impl Serialize for OriginalReservation<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut value =
            serializer.serialize_struct("OriginalReservation", RESERVATION_FIELDS.len())?;
        value.serialize_field("source_operation", &self.source_operation)?;
        value.serialize_field("repo_id", &self.repo_id)?;
        value.serialize_field("revision_id", &self.revision_id)?;
        value.serialize_field("generation", &self.generation)?;
        value.serialize_field("source_intent_digest", &self.source_intent_digest)?;
        value.serialize_field("predecessor_digest", &self.predecessor_digest)?;
        value.serialize_field("product_claim_digest", &self.product_claim_digest)?;
        value.end()
    }
}

struct PreparedCoordinates<'a>(&'a PrivateProductObservationV1);

impl Serialize for PreparedCoordinates<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let row = self.0;
        let mut value = serializer.serialize_struct("PreparedCoordinates", 5)?;
        value.serialize_field("attempt", &row.attempt)?;
        value.serialize_field("immutable_request", &row.immutable_request)?;
        value.serialize_field("structural_root", &row.structural_root)?;
        value.serialize_field("first_materialized_at_ms", &row.first_materialized_at_ms)?;
        value.serialize_field("first_publisher_sequence", &row.first_publisher_sequence)?;
        value.end()
    }
}

struct ProductMaterialization<'a> {
    install_scope: String,
    reservation: OriginalReservation<'a>,
    row: &'a PrivateProductObservationV1,
}

impl Serialize for ProductMaterialization<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let row = self.row;
        let mut value = serializer.serialize_struct("ProductMaterialization", 11)?;
        value.serialize_field("kind", "runtime-catalog-generation-materialized-v1")?;
        value.serialize_field("install_scope", &self.install_scope)?;
        value.serialize_field("reservation", &self.reservation)?;
        value.serialize_field("sequence", &row.first_publisher_sequence)?;
        value.serialize_field("materialized_at_ms", &row.first_materialized_at_ms)?;
        value.serialize_field("overlay_epoch_ms", &row.rows.overlay_epoch_ms)?;
        value.serialize_field("facet_entries", &row.rows.facet_entries)?;
        value.serialize_field("snapshot_entries", &row.rows.snapshot_entries)?;
        value.serialize_field("affected_entries", &row.rows.affected_entries)?;
        value.serialize_field("invalidated_by_entries", &row.rows.invalidated_by_entries)?;
        value.serialize_field("prepared_product_observation", &PreparedCoordinates(row))?;
        value.end()
    }
}

impl SqliteCatalog {
    fn prepare_approval_input_v1(
        &self,
        origin: PreparedProductApprovalOriginV1<'_>,
        install_scope: Digest,
        budget: &mut WorkBudget,
    ) -> Result<(AccountedProductObservationV1, Vec<u8>, Option<MemoryLease>), IndexError> {
        budget.checkpoint()?;
        if install_scope.0 == [0; 32]
            || origin.prepared_claim_digest.0 == [0; 32]
            || origin.reservation.is_empty()
            || origin.reservation.len() > MAX_RESERVATION_BYTES
        {
            return Err(IndexError::FenceLost);
        }
        let reservation_len = u64::try_from(origin.reservation.len())
            .map_err(|_conversion_error| IndexError::ResourceLimited)?;
        budget.charge(WorkUsage {
            bytes: reservation_len,
            ..WorkUsage::default()
        })?;
        let reservation: OriginalReservation<'_> = serde_json::from_str(origin.reservation)
            .map_err(|_invalid_reservation| IndexError::FenceLost)?;
        if reservation.source_operation != origin.attempt.operation
            || reservation.product_claim_digest != lower_hex(&origin.prepared_claim_digest.0)
            || !is_nonzero_digest(reservation.source_intent_digest)
            || !is_nonzero_digest(reservation.predecessor_digest)
        {
            return Err(IndexError::FenceLost);
        }

        let observed = self
            .pending_product_observation_v1(
                origin.attempt,
                origin.immutable_request,
                origin.prepared_claim_digest,
                origin.prepared_inputs,
                PendingInputCustody::Verify,
                budget,
            )?
            .ok_or(IndexError::SnapshotUnavailable)?;
        let row = &observed.row;
        if row.rows.repo_id != reservation.repo_id
            || row.rows.revision_id != reservation.revision_id
            || row.rows.generation != reservation.generation
        {
            return Err(IndexError::FenceLost);
        }
        let (bytes, memory) = encode_materialization(
            &ProductMaterialization {
                install_scope: lower_hex(&install_scope.0),
                reservation,
                row,
            },
            budget,
        )?;

        // Export is a live-attempt read, unlike terminal evidence recovery.
        // Recheck the original immutable request and root after encoding.
        let mut connection = self.lock_native_budget(budget)?;
        let read = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Deferred)
            .map_err(|error| sql(&error))?;
        budget.charge(WorkUsage {
            reads: 4,
            ..WorkUsage::default()
        })?;
        if check_attempt(&read, origin.attempt)?.immutable.request != origin.immutable_request {
            return Err(IndexError::DigestConflict);
        }
        require_attempt_root(&read, origin.attempt, row.structural_root, budget)?;
        require_prepared_input_roots(&read, row, budget)?;
        budget.checkpoint()?;
        read.commit().map_err(|error| sql(&error))?;
        Ok((observed, bytes, memory))
    }
}

fn encode_materialization(
    wire: &ProductMaterialization<'_>,
    budget: &mut WorkBudget,
) -> Result<(Vec<u8>, Option<MemoryLease>), IndexError> {
    let size = json_size::charged_json_len(
        wire,
        usize::try_from(MAX_PAYLOAD_BYTES)
            .map_err(|_conversion_error| IndexError::ResourceLimited)?,
        budget,
        encode_error,
    )?;
    let size_u64 = u64::try_from(size).map_err(|_conversion_error| IndexError::ResourceLimited)?;
    let memory = budget.reserve_memory(size_u64, MemoryLifetime::Temporary)?;
    budget.charge(WorkUsage {
        bytes: size_u64,
        ..WorkUsage::default()
    })?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(size)
        .map_err(|_conversion_error| IndexError::ResourceLimited)?;
    serde_json::to_writer(&mut bytes, wire).map_err(encode_error)?;
    Ok((bytes, memory))
}

fn encode_error(error: serde_json::Error) -> IndexError {
    IndexError::Storage(format!("encode private Product approval input: {error}"))
}

fn is_nonzero_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        && value.bytes().any(|byte| byte != b'0')
}

fn lower_hex(bytes: &[u8; 32]) -> String {
    fn hex_digit(nibble: u8) -> char {
        if nibble < 10 {
            char::from(b'0'.saturating_add(nibble))
        } else {
            char::from(b'a'.saturating_add(nibble.saturating_sub(10)))
        }
    }

    let mut hex = String::with_capacity(64);
    for byte in bytes {
        hex.push(hex_digit(byte >> 4));
        hex.push(hex_digit(byte & 0x0f));
    }
    hex
}
