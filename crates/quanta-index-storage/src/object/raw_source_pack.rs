//! Isolated SourceRecord pack experiment. Existing objects remain authoritative.
//! The encoder returns the trusted layout to its caller. This probe has no
//! persistent manifest importer, publication authority, or fallback on damage.

use std::{
    fs::{self, File, Metadata},
    io::{ErrorKind, Write},
    os::unix::fs::{FileExt as _, MetadataExt as _},
    path::{Path, PathBuf},
};

use quanta_index_core::RequestBudgetV1;
use quanta_index_core::index::{
    IndexError, MemoryLease, MemoryLifetime, ObjectReadFile, ObjectReadIoPort, ObjectRef,
    RegisteredObject, SourceRecordOwner, WorkBudget, WorkUsage,
};

use super::{
    HEADER_LEN, MAX_WIRE, charge_decoded_wire, decode_wire_registration, parse_authenticated_wire,
    private_directory_metadata, storage_error, validate_private_file, wire_hasher,
};
use sha2::Digest as _;

const MAGIC: [u8; 8] = *b"QSRPACK0";
const HEADER_BYTES: usize = 16;
const SLOT_BYTES: usize = 48;
const MAX_ROWS: usize = 256;
const MAX_PACK_BYTES: u64 = 32 * 1024 * 1024;
const CHECKPOINT_BYTES: usize = 64 * 1024;

#[cfg(feature = "raw-source-pack-experiment")]
mod public;
#[cfg(test)]
mod tests;
#[cfg(feature = "raw-source-pack-experiment")]
pub use public::{RawSourcePackObjects, RawSourcePackObservation, RawSourcePackSet};

fn width(bytes: usize) -> Result<u64, IndexError> {
    u64::try_from(bytes).map_err(|_error| IndexError::ResourceLimited)
}

fn corrupt(message: &str) -> IndexError {
    IndexError::CorruptObject(message.into())
}

#[derive(Clone, Copy)]
struct Slot {
    reference: ObjectRef,
    offset: u64,
    bytes: u64,
}

impl Slot {
    fn encoded(self) -> [u8; SLOT_BYTES] {
        let mut entry = [0; SLOT_BYTES];
        let (reference, range) = entry.split_at_mut(32);
        let (offset, bytes) = range.split_at_mut(8);
        reference.copy_from_slice(&self.reference.0.0);
        offset.copy_from_slice(&self.offset.to_be_bytes());
        bytes.copy_from_slice(&self.bytes.to_be_bytes());
        entry
    }
}

struct PackLayout {
    slots: Vec<Slot>,
    bytes: u64,
    _allocation: Option<MemoryLease>,
}

impl PackLayout {
    fn validate(&self, budget: &WorkBudget) -> Result<(), IndexError> {
        if !(1..=MAX_ROWS).contains(&self.slots.len()) || self.bytes > MAX_PACK_BYTES {
            return Err(corrupt("source pack layout exceeds its limits"));
        }
        let legal_slot_size = width(HEADER_LEN)?..=width(MAX_WIRE)?;
        let mut end = header_entry_offset(self.slots.len())?;
        for slot in &self.slots {
            budget.checkpoint()?;
            if slot.offset != end || !legal_slot_size.contains(&slot.bytes) {
                return Err(corrupt("source pack slot ranges are not contiguous"));
            }
            end = end
                .checked_add(slot.bytes)
                .ok_or_else(|| corrupt("source pack slot range overflows"))?;
        }
        if end != self.bytes {
            return Err(corrupt("source pack layout does not cover the file"));
        }
        Ok(())
    }

    fn header(&self) -> Result<[u8; HEADER_BYTES], IndexError> {
        let mut header = [0; HEADER_BYTES];
        let (magic, counts) = header.split_at_mut(8);
        let (slot_count, reserved) = counts.split_at_mut(4);
        magic.copy_from_slice(&MAGIC);
        slot_count.copy_from_slice(
            &u32::try_from(self.slots.len())
                .map_err(|_error| IndexError::ResourceLimited)?
                .to_be_bytes(),
        );
        reserved.fill(0);
        Ok(header)
    }
}

fn hash_wire(wire: &[u8], reference: ObjectRef, budget: &WorkBudget) -> Result<(), IndexError> {
    let mut hasher = wire_hasher();
    for chunk in wire.chunks(CHECKPOINT_BYTES) {
        budget.checkpoint()?;
        hasher.update(chunk);
    }
    let hash: [u8; 32] = hasher.finalize().into();
    if hash != reference.0.0 {
        return Err(corrupt("object digest or size mismatch"));
    }
    Ok(())
}

fn encode_pack(
    rows: &[(ObjectRef, &[u8])],
    maximum_rows: usize,
    maximum_bytes: u64,
    output: &mut impl Write,
    budget: &mut WorkBudget,
) -> Result<PackLayout, IndexError> {
    if !(1..=MAX_ROWS).contains(&maximum_rows)
        || !(1..=MAX_PACK_BYTES).contains(&maximum_bytes)
        || rows.is_empty()
        || rows.len() > maximum_rows
    {
        return Err(IndexError::ResourceLimited);
    }
    let slot_storage = rows
        .len()
        .checked_mul(size_of::<Slot>())
        .ok_or(IndexError::ResourceLimited)?;
    let allocation = budget.reserve_memory(width(slot_storage)?, MemoryLifetime::Retained)?;
    let mut slots = Vec::new();
    slots
        .try_reserve_exact(rows.len())
        .map_err(|_error| IndexError::ResourceLimited)?;
    let mut end = header_entry_offset(rows.len())?;
    for &(reference, wire) in rows {
        budget.checkpoint()?;
        let bytes = width(wire.len())?;
        let next_end = end.checked_add(bytes).ok_or(IndexError::ResourceLimited)?;
        if next_end > maximum_bytes {
            return Err(IndexError::ResourceLimited);
        }
        if !(HEADER_LEN..=MAX_WIRE).contains(&wire.len()) {
            return Err(corrupt("invalid source pack wire width"));
        }
        budget.charge(WorkUsage {
            bytes,
            ..WorkUsage::default()
        })?;
        hash_wire(wire, reference, budget)?;
        let parts = parse_authenticated_wire(wire)?;
        let record =
            SourceRecordOwner::decode_json(parts.payload, budget, MemoryLifetime::Temporary)?;
        if parts.children != record.bytes.0.0.as_slice() {
            return Err(corrupt("source pack record has wrong body edge"));
        }
        slots.push(Slot {
            reference,
            offset: end,
            bytes,
        });
        end = next_end;
    }
    let layout = PackLayout {
        slots,
        bytes: end,
        _allocation: allocation,
    };
    budget.charge(WorkUsage {
        bytes: end,
        writes: 1,
        ..WorkUsage::default()
    })?;
    write_pack(&layout, rows, output, budget)?;
    Ok(layout)
}

fn write_pack(
    layout: &PackLayout,
    rows: &[(ObjectRef, &[u8])],
    output: &mut impl Write,
    budget: &WorkBudget,
) -> Result<(), IndexError> {
    output
        .write_all(&layout.header()?)
        .map_err(|error| storage_error(&error))?;
    for slot in &layout.slots {
        budget.checkpoint()?;
        output
            .write_all(&slot.encoded())
            .map_err(|error| storage_error(&error))?;
    }
    for &(_reference, wire) in rows {
        for chunk in wire.chunks(CHECKPOINT_BYTES) {
            budget.checkpoint()?;
            output
                .write_all(chunk)
                .map_err(|error| storage_error(&error))?;
        }
    }
    budget.checkpoint()
}

fn header_entry_offset(ordinal: usize) -> Result<u64, IndexError> {
    ordinal
        .checked_mul(SLOT_BYTES)
        .and_then(|bytes| HEADER_BYTES.checked_add(bytes))
        .ok_or(IndexError::ResourceLimited)
        .and_then(width)
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct Inode {
    device: u64,
    inode: u64,
}

impl From<&Metadata> for Inode {
    fn from(metadata: &Metadata) -> Self {
        Self {
            device: metadata.dev(),
            inode: metadata.ino(),
        }
    }
}

pub struct RawSourcePack {
    path: PathBuf,
    namespace: Inode,
    inode: Inode,
    layout: PackLayout,
    _allocation: Option<MemoryLease>,
}

impl RawSourcePack {
    /// The fixture must pass its original layout and bind the completed file.
    /// The directory and leaf cannot subsequently be rebound by pathname.
    fn bind(path: &Path, layout: PackLayout, budget: &WorkBudget) -> Result<Self, IndexError> {
        layout.validate(budget)?;
        let directory = pack_directory(path)?;
        let namespace = Inode::from(&private_directory_metadata(directory)?);
        let metadata = leaf_metadata(path)?;
        if metadata.len() != layout.bytes {
            return Err(corrupt("source pack length differs from layout"));
        }
        let allocation =
            budget.reserve_memory(width(path.as_os_str().len())?, MemoryLifetime::Retained)?;
        Ok(Self {
            path: path.to_owned(),
            namespace,
            inode: Inode::from(&metadata),
            layout,
            _allocation: allocation,
        })
    }

    fn reader<'a>(&'a self, io: &'a dyn ObjectReadIoPort) -> PackReader<'a> {
        PackReader {
            pack: self,
            io,
            owner: None,
            request: None,
            observation: PackObservation::default(),
        }
    }

    fn live_leaf(&self) -> Result<Metadata, IndexError> {
        let directory = pack_directory(&self.path)?;
        let namespace = private_directory_metadata(directory)
            .map_err(|_error| corrupt("source pack namespace unavailable"))?;
        if Inode::from(&namespace) != self.namespace {
            return Err(corrupt("source pack namespace changed"));
        }
        let leaf = leaf_metadata(&self.path)?;
        self.verify_leaf(&leaf)?;
        Ok(leaf)
    }

    fn verify_leaf(&self, metadata: &Metadata) -> Result<(), IndexError> {
        validate_private_file(metadata)?;
        if Inode::from(metadata) != self.inode || metadata.len() != self.layout.bytes {
            return Err(corrupt("source pack inode or width changed"));
        }
        Ok(())
    }
}

fn pack_directory(path: &Path) -> Result<&Path, IndexError> {
    path.parent()
        .filter(|parent| parent.is_absolute())
        .ok_or_else(|| IndexError::InvalidInput("source pack needs an absolute path".into()))
}

fn leaf_metadata(path: &Path) -> Result<Metadata, IndexError> {
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        if error.kind() == ErrorKind::NotFound {
            corrupt("referenced source pack is absent")
        } else {
            storage_error(&error)
        }
    })?;
    validate_private_file(&metadata)?;
    Ok(metadata)
}

#[derive(Clone, Copy, Default)]
struct PackObservation {
    leaf_opens: u64,
    manifest_reads: u64,
    slot_reads: u64,
    wire_bytes: u64,
    authenticated: u64,
}

/// Request-local custody. One active pack can be held through adjacent visits.
/// The fixture keeps visit order under the original owner merge, without
/// gathering, sorting or reading source wires ahead of that merge.
struct PackReader<'a> {
    pack: &'a RawSourcePack,
    io: &'a dyn ObjectReadIoPort,
    owner: Option<Box<dyn ObjectReadFile>>,
    request: Option<RequestBudgetV1>,
    observation: PackObservation,
}

impl PackReader<'_> {
    fn observation(&self) -> PackObservation {
        self.observation
    }

    fn visit(
        &mut self,
        ordinal: usize,
        reference: ObjectRef,
        budget: &mut WorkBudget,
        visit: &mut dyn FnMut(&RegisteredObject, &[u8], &mut WorkBudget) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        let result = self.visit_slot(ordinal, reference, budget, visit);
        if result.is_err() {
            drop(self.owner.take());
        }
        result
    }

    fn visit_slot(
        &mut self,
        ordinal: usize,
        reference: ObjectRef,
        budget: &mut WorkBudget,
        visit: &mut dyn FnMut(&RegisteredObject, &[u8], &mut WorkBudget) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        budget.checkpoint()?;
        let request = self.request.get_or_insert_with(|| budget.request().clone());
        if !request.same_request_as(budget.request())
            || request.deadline() != budget.request().deadline()
        {
            return Err(IndexError::BackendViolation(
                "source pack reader used outside its original request".into(),
            ));
        }
        let slot = *self
            .pack
            .layout
            .slots
            .get(ordinal)
            .filter(|slot| slot.reference == reference)
            .ok_or_else(|| corrupt("source pack ordinal or reference mismatch"))?;
        let manifest_offset = header_entry_offset(ordinal)?;
        let data_start = header_entry_offset(self.pack.layout.slots.len())?;
        if slot.offset < data_start
            || !slot
                .offset
                .checked_add(slot.bytes)
                .is_some_and(|end| end <= self.pack.layout.bytes)
        {
            return Err(corrupt("source pack range exceeds its layout"));
        }
        let wire_len = usize::try_from(slot.bytes).map_err(|_error| IndexError::ResourceLimited)?;
        if !(HEADER_LEN..=MAX_WIRE).contains(&wire_len) {
            return Err(corrupt("invalid source pack wire width"));
        }
        let wire = self.read_slot(slot, manifest_offset, wire_len, budget)?;
        hash_wire(&wire.bytes, reference, budget)?;
        self.observation.authenticated = self.observation.authenticated.saturating_add(1);
        let parts = parse_authenticated_wire(&wire.bytes)?;
        charge_decoded_wire(parts.payload.len(), parts.children.len(), budget)?;
        let registration = decode_wire_registration(reference, wire_len, parts.children, budget)?;
        budget.checkpoint()?;
        visit(&registration, parts.payload, budget)?;
        budget.checkpoint()
    }

    fn open(&mut self, metadata: &Metadata, budget: &mut WorkBudget) -> Result<(), IndexError> {
        let owner = self
            .io
            .open_after_path_metadata(&self.pack.path, metadata, budget)?;
        self.observation.leaf_opens = self.observation.leaf_opens.saturating_add(1);
        let file = owner.file()?;
        self.pack
            .verify_leaf(&file.metadata().map_err(|error| storage_error(&error))?)?;
        self.owner = Some(owner);
        Ok(())
    }

    fn read_slot(
        &mut self,
        slot: Slot,
        manifest_offset: u64,
        wire_len: usize,
        budget: &mut WorkBudget,
    ) -> Result<SlotWire, IndexError> {
        budget.charge(WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        })?;
        let metadata = self.pack.live_leaf()?;
        if self.owner.is_none() {
            self.open(&metadata, budget)?;
        }
        let file = self
            .owner
            .as_ref()
            .ok_or_else(|| IndexError::BackendViolation("source pack owner is missing".into()))?
            .file()?;
        // A retained FD fixes the inode, but the on-file header can still change.
        budget.charge(WorkUsage {
            bytes: width(HEADER_BYTES)?,
            ..WorkUsage::default()
        })?;
        let mut header = [0; HEADER_BYTES];
        read_at(file, &mut header, 0, budget)?;
        self.observation.manifest_reads = self.observation.manifest_reads.saturating_add(1);
        if header != self.pack.layout.header()? {
            return Err(corrupt("source pack header mismatch"));
        }
        budget.charge(WorkUsage {
            bytes: width(SLOT_BYTES)?,
            ..WorkUsage::default()
        })?;
        let mut entry = [0; SLOT_BYTES];
        read_at(file, &mut entry, manifest_offset, budget)?;
        self.observation.manifest_reads = self.observation.manifest_reads.saturating_add(1);
        if entry != slot.encoded() {
            return Err(corrupt("source pack manifest entry mismatch"));
        }
        budget.charge(WorkUsage {
            bytes: slot.bytes,
            ..WorkUsage::default()
        })?;
        let allocation = budget.reserve_memory(slot.bytes, MemoryLifetime::Temporary)?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(wire_len)
            .map_err(|_error| IndexError::ResourceLimited)?;
        bytes.resize(wire_len, 0);
        read_at(file, &mut bytes, slot.offset, budget)?;
        self.observation.slot_reads = self.observation.slot_reads.saturating_add(1);
        self.observation.wire_bytes = self.observation.wire_bytes.saturating_add(slot.bytes);
        let _live = self.pack.live_leaf()?;
        Ok(SlotWire {
            bytes,
            _allocation: allocation,
        })
    }
}

struct SlotWire {
    bytes: Vec<u8>,
    _allocation: Option<MemoryLease>,
}

fn read_at(
    file: &File,
    mut buffer: &mut [u8],
    mut offset: u64,
    budget: &WorkBudget,
) -> Result<(), IndexError> {
    while !buffer.is_empty() {
        budget.checkpoint()?;
        let take = buffer.len().min(CHECKPOINT_BYTES);
        let chunk = buffer.get_mut(..take).ok_or(IndexError::ResourceLimited)?;
        let count = match file.read_at(chunk, offset) {
            Ok(0) => return Err(corrupt("object truncated during read")),
            Ok(count) => count,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(storage_error(&error)),
        };
        buffer = buffer.get_mut(count..).ok_or(IndexError::ResourceLimited)?;
        offset = offset
            .checked_add(width(count)?)
            .ok_or(IndexError::ResourceLimited)?;
    }
    Ok(())
}
