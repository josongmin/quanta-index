//! Opt-in, request-scoped SourceRecord reader for the W0 loose/pack experiment.

use std::{
    fs::{self, Metadata},
    path::Path,
    sync::{Mutex, MutexGuard, TryLockError},
};

use quanta_index_core::RequestBudgetV1;
use quanta_index_core::index::{
    IndexError, MemoryLease, MemoryLifetime, ObjectBatchInput, ObjectReadIoPort, ObjectRef,
    RegisteredObject, RegisteredObjectBatch, StoredObject, WorkBudget, WorkUsage,
    ports::{ImmutableObjectPort, ObjectWriteSink},
};

use super::{
    Inode, MAX_PACK_BYTES, MAX_ROWS, PackObservation, PackReader, RawSourcePack, corrupt,
    encode_pack, header_entry_offset, pack_directory, width,
};
use crate::object::{
    FileObjectStore, ReadWire, private_directory_metadata, storage_error, validate_private_file,
};

impl RawSourcePack {
    /// Create one disposable pack from authenticated loose SourceRecord wires.
    /// The caller supplies a fresh private directory outside the canonical loose
    /// object directory.
    /// No Catalog or publication state is changed by this experiment.
    pub fn prepare(
        store: &FileObjectStore,
        output: &Path,
        references: &[ObjectRef],
        maximum_bytes: u64,
        budget: &mut WorkBudget,
    ) -> Result<Self, IndexError> {
        Self::prepare_inner(store, output, references, maximum_bytes, false, budget)
            .map(|(pack, _rows)| pack)
    }

    /// Create one disposable pack from the longest nonempty prefix that fits.
    /// Header and slot entries count against the same byte cap as the wire.
    /// A first wire that does not fit fails without creating an output file.
    pub fn prepare_prefix(
        store: &FileObjectStore,
        output: &Path,
        references: &[ObjectRef],
        maximum_bytes: u64,
        budget: &mut WorkBudget,
    ) -> Result<(Self, usize), IndexError> {
        Self::prepare_inner(store, output, references, maximum_bytes, true, budget)
    }

    pub fn encoded_len(&self) -> u64 {
        self.layout.bytes
    }

    fn prepare_inner(
        store: &FileObjectStore,
        output: &Path,
        references: &[ObjectRef],
        maximum_bytes: u64,
        allow_prefix: bool,
        budget: &mut WorkBudget,
    ) -> Result<(Self, usize), IndexError> {
        if references.is_empty()
            || references.len() > MAX_ROWS
            || !(1..=MAX_PACK_BYTES).contains(&maximum_bytes)
        {
            return Err(IndexError::ResourceLimited);
        }
        let directory = pack_directory(output)?;
        let namespace = private_directory_metadata(directory)?;
        let input_bytes = references
            .len()
            .checked_mul(size_of::<ReadWire>())
            .ok_or(IndexError::ResourceLimited)?;
        let _input_memory =
            budget.reserve_memory(width(input_bytes)?, MemoryLifetime::Temporary)?;
        let mut wires = Vec::new();
        wires
            .try_reserve_exact(references.len())
            .map_err(|_error| IndexError::ResourceLimited)?;
        let mut payload_bytes = 0_u64;
        for &reference in references {
            budget.checkpoint()?;
            let wire = store.read_wire(reference, budget)?;
            let next_payload_bytes = payload_bytes
                .checked_add(width(wire.bytes().len())?)
                .ok_or(IndexError::ResourceLimited)?;
            let entries = if allow_prefix {
                wires
                    .len()
                    .checked_add(1)
                    .ok_or(IndexError::ResourceLimited)?
            } else {
                references.len()
            };
            let total = header_entry_offset(entries)?
                .checked_add(next_payload_bytes)
                .ok_or(IndexError::ResourceLimited)?;
            if total > maximum_bytes {
                if allow_prefix && !wires.is_empty() {
                    break;
                }
                return Err(IndexError::ResourceLimited);
            }
            payload_bytes = next_payload_bytes;
            wires.push(wire);
        }
        let rows_bytes = wires
            .len()
            .checked_mul(size_of::<(ObjectRef, &[u8])>())
            .ok_or(IndexError::ResourceLimited)?;
        let _rows_memory = budget.reserve_memory(width(rows_bytes)?, MemoryLifetime::Temporary)?;
        let mut rows = Vec::new();
        rows.try_reserve_exact(wires.len())
            .map_err(|_error| IndexError::ResourceLimited)?;
        rows.extend(
            references
                .iter()
                .copied()
                .zip(wires.iter().map(ReadWire::bytes)),
        );

        let mut temporary =
            tempfile::NamedTempFile::new_in(directory).map_err(|error| storage_error(&error))?;
        let created = temporary
            .as_file()
            .metadata()
            .map_err(|error| storage_error(&error))?;
        validate_private_file(&created)?;
        let layout = encode_pack(
            &rows,
            MAX_ROWS,
            maximum_bytes,
            temporary.as_file_mut(),
            budget,
        )?;
        temporary
            .as_file()
            .sync_all()
            .map_err(|error| storage_error(&error))?;
        let current_namespace = private_directory_metadata(directory)?;
        if Inode::from(&current_namespace) != Inode::from(&namespace) {
            return Err(corrupt("source pack directory changed during preparation"));
        }
        // Keep the original inode alive through the final namespace check and cleanup.
        let _published = temporary
            .persist_noclobber(output)
            .map_err(|error| storage_error(&error.error))?;
        let result = Self::bind(output, layout, budget).and_then(|pack| {
            pack.require_prepared_identity(&namespace, &created)?;
            Ok(pack)
        });
        match result {
            Ok(pack) => Ok((pack, rows.len())),
            Err(error) => {
                remove_created(output, directory, &namespace, &created)?;
                Err(error)
            }
        }
    }

    pub(super) fn require_prepared_identity(
        &self,
        namespace: &Metadata,
        created: &Metadata,
    ) -> Result<(), IndexError> {
        if self.namespace != Inode::from(namespace) {
            return Err(corrupt("source pack directory changed during preparation"));
        }
        if self.inode != Inode::from(created) {
            return Err(corrupt("source pack file changed during preparation"));
        }
        Ok(())
    }
}

fn remove_created(
    path: &Path,
    directory: &Path,
    namespace: &Metadata,
    created: &Metadata,
) -> Result<(), IndexError> {
    let current_namespace = private_directory_metadata(directory)?;
    if Inode::from(&current_namespace) != Inode::from(namespace) {
        return Err(corrupt("source pack directory changed before cleanup"));
    }
    let current = match fs::symlink_metadata(path) {
        Ok(current) => current,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(storage_error(&error)),
    };
    if Inode::from(&current) != Inode::from(created) {
        return Err(corrupt("source pack file changed before cleanup"));
    }
    fs::remove_file(path).map_err(|error| storage_error(&error))
}

#[derive(Clone, Copy)]
struct IndexEntry {
    reference: ObjectRef,
    pack: usize,
    ordinal: usize,
}

/// Source references owned by disposable packs. Every reference has one slot.
pub struct RawSourcePackSet {
    packs: Vec<RawSourcePack>,
    index: Vec<IndexEntry>,
    _allocation: Option<MemoryLease>,
}

impl RawSourcePackSet {
    pub fn new(packs: Vec<RawSourcePack>, budget: &WorkBudget) -> Result<Self, IndexError> {
        budget.checkpoint()?;
        if packs.is_empty() {
            return Err(IndexError::InvalidInput("source pack set is empty".into()));
        }
        let count = packs.iter().try_fold(0usize, |total, pack| {
            total
                .checked_add(pack.layout.slots.len())
                .ok_or(IndexError::ResourceLimited)
        })?;
        let memory_bytes = packs
            .capacity()
            .checked_mul(size_of::<RawSourcePack>())
            .and_then(|bytes| bytes.checked_add(count.checked_mul(size_of::<IndexEntry>())?))
            .ok_or(IndexError::ResourceLimited)?;
        let allocation = budget.reserve_memory(width(memory_bytes)?, MemoryLifetime::Retained)?;
        let mut index = Vec::new();
        index
            .try_reserve_exact(count)
            .map_err(|_error| IndexError::ResourceLimited)?;
        for (pack_number, pack) in packs.iter().enumerate() {
            pack.layout.validate(budget)?;
            for (ordinal, slot) in pack.layout.slots.iter().enumerate() {
                budget.checkpoint()?;
                index.push(IndexEntry {
                    reference: slot.reference,
                    pack: pack_number,
                    ordinal,
                });
            }
        }
        index.sort_unstable_by_key(|entry| entry.reference);
        if index
            .windows(2)
            .any(|pair| pair[0].reference == pair[1].reference)
        {
            return Err(corrupt("source pack set contains duplicate references"));
        }
        Ok(Self {
            packs,
            index,
            _allocation: allocation,
        })
    }

    /// Source references covered by the pack set, in canonical ObjectRef order.
    pub fn source_references(&self) -> impl ExactSizeIterator<Item = ObjectRef> + '_ {
        self.index.iter().map(|entry| entry.reference)
    }

    fn lookup(&self, reference: ObjectRef) -> Option<IndexEntry> {
        let ordinal = self
            .index
            .binary_search_by_key(&reference, |entry| entry.reference)
            .ok()?;
        self.index.get(ordinal).copied()
    }

    /// Bind one query to an existing loose object port and an admitted pack I/O port.
    pub fn reader<'a>(
        &'a self,
        loose: &'a dyn ImmutableObjectPort,
        io: &'a dyn ObjectReadIoPort,
        budget: &WorkBudget,
    ) -> Result<RawSourcePackObjects<'a>, IndexError> {
        budget.checkpoint()?;
        let allocation = budget.reserve_memory(
            width(size_of::<RawSourcePackObjectsState<'a>>())?,
            MemoryLifetime::Temporary,
        )?;
        Ok(RawSourcePackObjects {
            set: self,
            loose,
            io,
            request: budget.request().clone(),
            state: Mutex::new(RawSourcePackObjectsState::default()),
            _allocation: allocation,
        })
    }
}

/// Physical counts from the experimental pack reader for one query.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RawSourcePackObservation {
    pub leaf_opens: u64,
    pub manifest_reads: u64,
    pub slot_reads: u64,
    pub wire_bytes: u64,
    pub authenticated: u64,
    /// Subset of authenticated slots read through the owned get path.
    pub owned_get_authenticated: u64,
}

impl RawSourcePackObservation {
    fn add(&mut self, current: PackObservation) -> Result<(), IndexError> {
        let leaf_opens = self
            .leaf_opens
            .checked_add(current.leaf_opens)
            .ok_or(IndexError::ResourceLimited)?;
        let manifest_reads = self
            .manifest_reads
            .checked_add(current.manifest_reads)
            .ok_or(IndexError::ResourceLimited)?;
        let slot_reads = self
            .slot_reads
            .checked_add(current.slot_reads)
            .ok_or(IndexError::ResourceLimited)?;
        let wire_bytes = self
            .wire_bytes
            .checked_add(current.wire_bytes)
            .ok_or(IndexError::ResourceLimited)?;
        let authenticated = self
            .authenticated
            .checked_add(current.authenticated)
            .ok_or(IndexError::ResourceLimited)?;
        *self = Self {
            leaf_opens,
            manifest_reads,
            slot_reads,
            wire_bytes,
            authenticated,
            owned_get_authenticated: self.owned_get_authenticated,
        };
        Ok(())
    }
}

struct RawSourcePackObjectsState<'a> {
    active_pack: Option<usize>,
    reader: Option<PackReader<'a>>,
    completed: RawSourcePackObservation,
}

impl Default for RawSourcePackObjectsState<'_> {
    fn default() -> Self {
        Self {
            active_pack: None,
            reader: None,
            completed: RawSourcePackObservation::default(),
        }
    }
}

impl RawSourcePackObjectsState<'_> {
    fn retire(&mut self) -> Result<(), IndexError> {
        self.active_pack = None;
        if let Some(reader) = self.reader.take() {
            self.completed.add(reader.observation())?;
            drop(reader);
        }
        Ok(())
    }
}

/// Query-local immutable port. At most one pack FD remains open at a time.
pub struct RawSourcePackObjects<'a> {
    set: &'a RawSourcePackSet,
    loose: &'a dyn ImmutableObjectPort,
    io: &'a dyn ObjectReadIoPort,
    request: RequestBudgetV1,
    state: Mutex<RawSourcePackObjectsState<'a>>,
    _allocation: Option<MemoryLease>,
}

impl<'a> RawSourcePackObjects<'a> {
    fn lock_state(&self) -> Result<MutexGuard<'_, RawSourcePackObjectsState<'a>>, IndexError> {
        self.state.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => IndexError::BackendViolation(
                "source pack reader cannot be reentered while a slot is borrowed".into(),
            ),
            TryLockError::Poisoned(_) => {
                IndexError::BackendViolation("source pack reader lock is poisoned".into())
            }
        })
    }

    fn require_request(&self, budget: &WorkBudget) -> Result<(), IndexError> {
        budget.checkpoint()?;
        if !self.request.same_request_as(budget.request())
            || self.request.deadline() != budget.request().deadline()
        {
            return Err(IndexError::BackendViolation(
                "source pack reader used outside its original request".into(),
            ));
        }
        Ok(())
    }

    fn require_request_or_retire(&self, budget: &WorkBudget) -> Result<(), IndexError> {
        if let Err(error) = self.require_request(budget) {
            self.lock_state()?.retire()?;
            return Err(error);
        }
        Ok(())
    }

    fn with_request<T>(
        &self,
        budget: &mut WorkBudget,
        read: impl FnOnce(&mut WorkBudget) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        self.require_request_or_retire(budget)?;
        let result = read(budget);
        // Retire the active pack even if the delegated read already returned an error.
        let request = self.require_request_or_retire(budget);
        result.and_then(|value| request.map(|()| value))
    }

    fn with_pack<T>(
        &self,
        entry: IndexEntry,
        budget: &mut WorkBudget,
        use_reader: impl FnOnce(
            &mut PackReader<'_>,
            &mut WorkBudget,
            &mut RawSourcePackObservation,
        ) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        let mut state = self.lock_state()?;
        if let Err(error) = self.require_request(budget) {
            state.retire()?;
            return Err(error);
        }
        if state.active_pack != Some(entry.pack) {
            state.retire()?;
            let pack: &'a RawSourcePack = self
                .set
                .packs
                .get(entry.pack)
                .ok_or_else(|| corrupt("source pack index is out of bounds"))?;
            state.reader = Some(pack.reader(self.io));
            state.active_pack = Some(entry.pack);
        }
        let RawSourcePackObjectsState {
            reader, completed, ..
        } = &mut *state;
        let reader = reader
            .as_mut()
            .ok_or_else(|| corrupt("source pack reader is unavailable"))?;
        use_reader(reader, budget, completed)
    }

    fn stored_from_pack(
        &self,
        entry: IndexEntry,
        budget: &mut WorkBudget,
    ) -> Result<StoredObject, IndexError> {
        self.with_pack(entry, budget, |reader, budget, completed| {
            let mut stored = None;
            let before = reader.observation().authenticated;
            let read = reader.visit(
                entry.ordinal,
                entry.reference,
                budget,
                &mut |registration, payload, budget| {
                    let memory = budget.reserve_memory(
                        StoredObject::payload_allocation_bytes(payload.len())?,
                        MemoryLifetime::Retained,
                    )?;
                    let mut owned = Vec::new();
                    owned
                        .try_reserve_exact(payload.len())
                        .map_err(|_error| IndexError::ResourceLimited)?;
                    owned.extend_from_slice(payload);
                    stored = Some(StoredObject::new(registration.clone(), owned, memory));
                    Ok(())
                },
            );
            let authenticated = reader
                .observation()
                .authenticated
                .checked_sub(before)
                .ok_or_else(|| corrupt("source pack authentication counter regressed"))?;
            completed.owned_get_authenticated = completed
                .owned_get_authenticated
                .checked_add(authenticated)
                .ok_or(IndexError::ResourceLimited)?;
            read?;
            stored.ok_or_else(|| corrupt("source pack visitor did not return an object"))
        })
    }

    /// Release the current pack FD and return query-local physical counts.
    pub fn finish(self) -> Result<RawSourcePackObservation, IndexError> {
        let mut state = self.state.into_inner().map_err(|_error| {
            IndexError::BackendViolation("source pack reader lock is poisoned".into())
        })?;
        state.retire()?;
        Ok(state.completed)
    }
}

impl ImmutableObjectPort for RawSourcePackObjects<'_> {
    fn identify(
        &self,
        payload: &[u8],
        children: &[ObjectRef],
        budget: &mut WorkBudget,
    ) -> Result<RegisteredObject, IndexError> {
        self.require_request_or_retire(budget)?;
        self.loose.identify(payload, children, budget)
    }

    fn put(
        &self,
        _payload: &[u8],
        _children: &[ObjectRef],
        _budget: &mut WorkBudget,
    ) -> Result<RegisteredObject, IndexError> {
        Err(IndexError::BackendViolation(
            "raw source pack query port cannot write".into(),
        ))
    }

    fn install(
        &self,
        _payload: &[u8],
        _children: &[ObjectRef],
        _sink: &dyn ObjectWriteSink,
        _budget: &mut WorkBudget,
    ) -> Result<RegisteredObject, IndexError> {
        Err(IndexError::BackendViolation(
            "raw source pack query port cannot write".into(),
        ))
    }

    fn install_batch(
        &self,
        _inputs: &[ObjectBatchInput],
        _sink: &dyn ObjectWriteSink,
        _budget: &mut WorkBudget,
    ) -> Result<RegisteredObjectBatch, IndexError> {
        Err(IndexError::BackendViolation(
            "raw source pack query port cannot write".into(),
        ))
    }

    fn get(
        &self,
        reference: ObjectRef,
        budget: &mut WorkBudget,
    ) -> Result<StoredObject, IndexError> {
        match self.set.lookup(reference) {
            Some(entry) => self.stored_from_pack(entry, budget),
            None => self.with_request(budget, |budget| self.loose.get(reference, budget)),
        }
    }

    fn visit_payload(
        &self,
        reference: ObjectRef,
        budget: &mut WorkBudget,
        visit: &mut dyn FnMut(&RegisteredObject, &[u8], &mut WorkBudget) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        match self.set.lookup(reference) {
            Some(entry) => self.with_pack(entry, budget, |reader, budget, _completed| {
                reader.visit(entry.ordinal, reference, budget, visit)
            }),
            None => self.with_request(budget, |budget| {
                self.loose.visit_payload(reference, budget, visit)
            }),
        }
    }

    fn read_retained(
        &self,
        object: &StoredObject,
        budget: &mut WorkBudget,
    ) -> Result<StoredObject, IndexError> {
        self.with_request(budget, |budget| {
            if self.set.lookup(object.registration.reference).is_none() {
                return self.loose.read_retained(object, budget);
            }
            // The caller retains DATA authenticated by this port in this request.
            // Preserve the loose adapter's logical reuse charges without another IO.
            budget.charge(WorkUsage {
                reads: 1,
                ..WorkUsage::default()
            })?;
            budget.charge(WorkUsage {
                bytes: object.registration.bytes,
                ..WorkUsage::default()
            })?;
            let decoded = object
                .registration
                .children
                .len()
                .checked_mul(size_of::<ObjectRef>())
                .and_then(|children| children.checked_add(object.payload.len()))
                .ok_or(IndexError::ResourceLimited)?;
            budget.charge(WorkUsage {
                bytes: width(decoded)?,
                ..WorkUsage::default()
            })?;
            Ok(object.clone())
        })
    }
}
