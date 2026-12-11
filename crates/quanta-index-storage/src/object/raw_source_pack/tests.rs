use std::{
    fs::{self, File, OpenOptions},
    os::unix::fs::{FileExt as _, PermissionsExt as _},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use quanta_index_core::index::{
    IndexError, MemoryLifetime, ObjectReadFile, ObjectReadIoPort, ObjectRef, RegisteredObject,
    SourceRecordOwner, WorkBudget, WorkLimits, native_immutable_object_header_v1,
    native_immutable_object_ref_v1,
};

use super::*;

#[cfg(feature = "raw-source-pack-experiment")]
use crate::FileObjectStore;
#[cfg(feature = "raw-source-pack-experiment")]
use quanta_index_core::index::{
    MemoryLeaseOwner, MemoryScope, MemoryScopePort, WorkBudgetDenial,
    ports::ImmutableObjectPort as _,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn private_root() -> std::io::Result<tempfile::TempDir> {
    let root = tempfile::tempdir()?;
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700))?;
    Ok(root)
}

fn budget(reads: u64) -> Result<WorkBudget, IndexError> {
    Ok(WorkBudget::new(
        WorkLimits {
            reads,
            writes: 100,
            bytes: 4 * 1024 * 1024,
            mutations: 100,
        },
        Instant::now()
            .checked_add(Duration::from_secs(30))
            .ok_or(IndexError::ResourceLimited)?,
    ))
}

fn source_wire(path: &str, body: &[u8]) -> Result<(ObjectRef, Vec<u8>, ObjectRef), IndexError> {
    let body_ref = native_immutable_object_ref_v1(body, &[]).ok_or(IndexError::ResourceLimited)?;
    let payload = format!(
        r#"{{"path":"{path}","bytes":{:?},"byte_len":{},"text":"Excluded"}}"#,
        body_ref.0.0,
        body.len(),
    );
    let reference = native_immutable_object_ref_v1(payload.as_bytes(), &[body_ref])
        .ok_or(IndexError::ResourceLimited)?;
    let payload_len = u32::try_from(payload.len()).map_err(|_| IndexError::ResourceLimited)?;
    let mut wire = Vec::new();
    wire.extend_from_slice(&native_immutable_object_header_v1(payload_len, 1));
    wire.extend_from_slice(&body_ref.0.0);
    wire.extend_from_slice(payload.as_bytes());
    Ok((reference, wire, body_ref))
}

fn write_pack(
    path: &Path,
    rows: &[(ObjectRef, &[u8])],
) -> Result<PackLayout, Box<dyn std::error::Error>> {
    let mut output = File::create(path)?;
    output.set_permissions(fs::Permissions::from_mode(0o600))?;
    let layout = encode_pack(rows, 256, 1024 * 1024, &mut output, &mut budget(100)?)?;
    output.sync_all()?;
    Ok(layout)
}

#[derive(Debug, Default)]
struct TrackedIo {
    opens: Arc<AtomicU64>,
    live: Arc<AtomicU64>,
    peak: AtomicU64,
}

struct TrackedFile {
    file: File,
    live: Arc<AtomicU64>,
}

impl Drop for TrackedFile {
    fn drop(&mut self) {
        let _previous = self.live.fetch_sub(1, Ordering::SeqCst);
    }
}

impl ObjectReadFile for TrackedFile {
    fn file(&self) -> Result<&File, IndexError> {
        Ok(&self.file)
    }
}

impl ObjectReadIoPort for TrackedIo {
    fn open(
        &self,
        path: &Path,
        budget: &mut WorkBudget,
    ) -> Result<Box<dyn ObjectReadFile>, IndexError> {
        budget.checkpoint()?;
        let file = File::open(path).map_err(|error| IndexError::Storage(error.to_string()))?;
        let _previous_opens = self.opens.fetch_add(1, Ordering::SeqCst);
        let live = self.live.fetch_add(1, Ordering::SeqCst) + 1;
        let _previous_peak = self.peak.fetch_max(live, Ordering::SeqCst);
        Ok(Box::new(TrackedFile {
            file,
            live: Arc::clone(&self.live),
        }))
    }
}

#[test]
fn raw_pack_preserves_source_ref_children_and_one_admitted_open() -> TestResult {
    let root = private_root()?;
    let path = root.path().join("source.pack");
    let (first_ref, first_wire, first_body) = source_wire("src/a.rs", b"first")?;
    let (second_ref, second_wire, second_body) = source_wire("src/b.rs", b"second")?;
    let layout = write_pack(
        &path,
        &[(first_ref, &first_wire), (second_ref, &second_wire)],
    )?;
    let [first_slot, second_slot] = layout.slots.as_slice() else {
        return Err("fixture expects exactly two slots".into());
    };
    assert_eq!(first_slot.reference, first_ref);
    assert_eq!(second_slot.reference, second_ref);
    let second_offset = second_slot.offset;

    let pack = RawSourcePack::bind(&path, layout, &budget(100)?)?;
    let io = TrackedIo::default();
    let mut seen = 0_u32;
    let mut visit = |registration: &RegisteredObject,
                     payload: &[u8],
                     budget: &mut WorkBudget|
     -> Result<(), IndexError> {
        assert_eq!(registration.reference, second_ref);
        assert_eq!(registration.children.as_slice(), &[second_body]);
        let record = SourceRecordOwner::decode_json(payload, budget, MemoryLifetime::Temporary)?;
        assert_eq!(record.path, "src/b.rs");
        assert_eq!(record.bytes, second_body);
        seen = seen.saturating_add(1);
        Ok(())
    };
    let mut reader = pack.reader(&io);
    let mut work = budget(100)?;
    reader.visit(1, second_ref, &mut work, &mut visit)?;
    let mut visit_first = |registration: &RegisteredObject,
                           payload: &[u8],
                           budget: &mut WorkBudget|
     -> Result<(), IndexError> {
        assert_eq!(registration.reference, first_ref);
        assert_eq!(registration.children.as_slice(), &[first_body]);
        let record = SourceRecordOwner::decode_json(payload, budget, MemoryLifetime::Temporary)?;
        assert_eq!(record.path, "src/a.rs");
        Ok(())
    };
    reader.visit(0, first_ref, &mut work, &mut visit_first)?;
    assert_eq!(seen, 1);
    assert_eq!(io.opens.load(Ordering::SeqCst), 1);
    assert_eq!(io.live.load(Ordering::SeqCst), 1);
    assert_eq!(reader.observation().leaf_opens, 1);
    assert_eq!(reader.observation().manifest_reads, 4);
    assert_eq!(reader.observation().slot_reads, 2);
    assert_eq!(reader.observation().authenticated, 2);
    assert_eq!(
        reader.observation().wire_bytes,
        width(first_wire.len().saturating_add(second_wire.len()))?
    );

    drop(reader);
    assert_eq!(io.live.load(Ordering::SeqCst), 0);

    let manifest = width(HEADER_BYTES + SLOT_BYTES)?;
    let writer = OpenOptions::new().read(true).write(true).open(&path)?;
    let header_error = "source pack header mismatch";
    let manifest_error = "source pack manifest entry mismatch";
    let wire_error = "object digest or size mismatch";
    for (field, offset, expected) in [
        ("magic", 0, header_error),
        ("row count", 11, header_error),
        ("reserved header", 15, header_error),
        ("slot reference", manifest, manifest_error),
        ("slot offset", manifest + 39, manifest_error),
        ("slot width", manifest + 47, manifest_error),
        ("object header", second_offset, wire_error),
        (
            "child reference",
            second_offset + width(HEADER_LEN)?,
            wire_error,
        ),
        (
            "payload",
            second_offset + width(second_wire.len() - 1)?,
            wire_error,
        ),
    ] {
        let io = TrackedIo::default();
        let mut reader = pack.reader(&io);
        let mut work = budget(100)?;
        reader.visit(0, first_ref, &mut work, &mut visit_first)?;
        assert_eq!(io.live.load(Ordering::SeqCst), 1, "{field}");

        let mut original = [0; 1];
        writer.read_exact_at(&mut original, offset)?;
        writer.write_all_at(&[original[0] ^ 1], offset)?;
        let mut callbacks = 0;
        let mut reject_visit = |_: &RegisteredObject, _: &[u8], _: &mut WorkBudget| {
            callbacks += 1;
            Ok(())
        };
        assert!(
            matches!(
                reader.visit(1, second_ref, &mut work, &mut reject_visit),
                Err(IndexError::CorruptObject(ref message)) if message == expected
            ),
            "retained FD accepted corrupted {field} or failed at the wrong layer"
        );
        assert_eq!(reader.observation().authenticated, 1, "{field}");
        let slot_read = u64::from(expected == wire_error);
        assert_eq!(reader.observation().slot_reads, 1 + slot_read, "{field}");
        assert_eq!(io.opens.load(Ordering::SeqCst), 1, "{field}");
        assert_eq!(io.live.load(Ordering::SeqCst), 0, "{field}");

        let mut reopened = pack.reader(&io);
        assert!(
            matches!(
                reopened.visit(1, second_ref, &mut budget(100)?, &mut reject_visit),
                Err(IndexError::CorruptObject(ref message)) if message == expected
            ),
            "fresh FD accepted corrupted {field} or failed at the wrong layer"
        );
        assert_eq!(reopened.observation().authenticated, 0, "{field}");
        assert_eq!(reopened.observation().slot_reads, slot_read, "{field}");
        assert_eq!(callbacks, 0, "{field}");
        assert_eq!(io.opens.load(Ordering::SeqCst), 2, "{field}");
        assert_eq!(io.live.load(Ordering::SeqCst), 0, "{field}");
        writer.write_all_at(&original, offset)?;
    }
    let mut restored = pack.reader(&io);
    restored.visit(
        1,
        second_ref,
        &mut budget(100)?,
        &mut |registration, _, _| {
            assert_eq!(registration.reference, second_ref);
            Ok(())
        },
    )?;
    assert_eq!(restored.observation().authenticated, 1);
    Ok(())
}

#[test]
fn raw_pack_rejects_noncanonical_reference_and_source_edge_before_writing() -> TestResult {
    let (reference, wire, _) = source_wire("src/a.rs", b"first")?;
    let other_ref =
        native_immutable_object_ref_v1(b"other", &[]).ok_or(IndexError::ResourceLimited)?;
    let mut output = Vec::new();
    assert!(matches!(
        encode_pack(
            &[(other_ref, &wire)],
            1,
            1024,
            &mut output,
            &mut budget(100)?
        ),
        Err(IndexError::CorruptObject(_))
    ));
    assert!(output.is_empty());

    let mut wrong_edge = wire;
    let tail = wrong_edge
        .get_mut(HEADER_LEN..)
        .ok_or("fixture wire header missing")?;
    let (child, payload) = tail
        .split_at_mut_checked(32)
        .ok_or("fixture body child missing")?;
    child.copy_from_slice(&other_ref.0.0);
    let wrong_edge_ref =
        native_immutable_object_ref_v1(payload, &[other_ref]).ok_or(IndexError::ResourceLimited)?;
    output.clear();
    assert!(matches!(
        encode_pack(
            &[(wrong_edge_ref, &wrong_edge)],
            1,
            1024,
            &mut output,
            &mut budget(100)?
        ),
        Err(IndexError::CorruptObject(_))
    ));
    assert!(output.is_empty());
    assert_ne!(reference, other_ref);
    Ok(())
}

#[test]
fn raw_pack_rejects_later_same_length_corruption_without_callback_or_leak() -> TestResult {
    let root = private_root()?;
    let path = root.path().join("source.pack");
    let (first_ref, first_wire, _) = source_wire("src/a.rs", b"first")?;
    let (second_ref, second_wire, _) = source_wire("src/b.rs", b"second")?;
    let layout = write_pack(
        &path,
        &[(first_ref, &first_wire), (second_ref, &second_wire)],
    )?;
    let second_offset = layout
        .slots
        .get(1)
        .ok_or("fixture second slot missing")?
        .offset;
    let pack = RawSourcePack::bind(&path, layout, &budget(100)?)?;
    let file = OpenOptions::new().write(true).open(&path)?;
    let patch_offset = second_offset
        .checked_add(width(HEADER_LEN)?.saturating_add(41))
        .ok_or(IndexError::ResourceLimited)?;
    file.write_all_at(b"X", patch_offset)?;
    file.sync_all()?;

    let io = TrackedIo::default();
    let mut reader = pack.reader(&io);
    let mut seen = Vec::new();
    let mut visit =
        |registration: &RegisteredObject, _: &[u8], _: &mut WorkBudget| -> Result<(), IndexError> {
            seen.push(registration.reference);
            Ok(())
        };
    let mut work = budget(100)?;
    reader.visit(0, first_ref, &mut work, &mut visit)?;
    assert!(matches!(
        reader.visit(1, second_ref, &mut work, &mut visit),
        Err(IndexError::CorruptObject(_))
    ));
    assert_eq!(seen, vec![first_ref]);
    assert_eq!(io.live.load(Ordering::SeqCst), 0);
    Ok(())
}

#[test]
fn raw_pack_rejects_overlapping_slot_and_truncated_pack() -> TestResult {
    let root = private_root()?;
    let path = root.path().join("source.pack");
    let (first_ref, first_wire, _) = source_wire("src/a.rs", b"first")?;
    let (second_ref, second_wire, _) = source_wire("src/b.rs", b"second")?;
    let layout = write_pack(
        &path,
        &[(first_ref, &first_wire), (second_ref, &second_wire)],
    )?;
    let mut overlapping = layout;
    let [first_slot, second_slot] = overlapping.slots.as_mut_slice() else {
        return Err("fixture expects exactly two slots".into());
    };
    second_slot.offset = first_slot.offset.saturating_add(1);
    assert!(matches!(
        RawSourcePack::bind(&path, overlapping, &budget(100)?),
        Err(IndexError::CorruptObject(_))
    ));

    let layout = write_pack(
        &path,
        &[(first_ref, &first_wire), (second_ref, &second_wire)],
    )?;
    let pack = RawSourcePack::bind(&path, layout, &budget(100)?)?;
    OpenOptions::new()
        .write(true)
        .open(&path)?
        .set_len(width(HEADER_BYTES)?)?;
    let io = TrackedIo::default();
    let mut visits = 0_u32;
    let mut visit = |_: &RegisteredObject, _: &[u8], _: &mut WorkBudget| {
        visits = visits.saturating_add(1);
        Ok(())
    };
    assert!(matches!(
        pack.reader(&io)
            .visit(0, first_ref, &mut budget(100)?, &mut visit),
        Err(IndexError::CorruptObject(_))
    ));
    assert_eq!(visits, 0);
    assert_eq!(io.live.load(Ordering::SeqCst), 0);
    Ok(())
}

#[test]
fn raw_pack_rejects_replaced_inode_with_identical_bytes() -> TestResult {
    let root = private_root()?;
    let path = root.path().join("source.pack");
    let (reference, wire, _) = source_wire("src/a.rs", b"first")?;
    let layout = write_pack(&path, &[(reference, &wire)])?;
    let pack = RawSourcePack::bind(&path, layout, &budget(100)?)?;
    let replacement = root.path().join("replacement.pack");
    let _copied = fs::copy(&path, &replacement)?;
    fs::rename(&replacement, &path)?;

    let io = TrackedIo::default();
    let mut visited = false;
    let mut visit = |_: &RegisteredObject, _: &[u8], _: &mut WorkBudget| {
        visited = true;
        Ok(())
    };
    assert!(matches!(
        pack.reader(&io)
            .visit(0, reference, &mut budget(100)?, &mut visit),
        Err(IndexError::CorruptObject(_))
    ));
    assert!(!visited);
    assert_eq!(io.live.load(Ordering::SeqCst), 0);
    Ok(())
}

#[test]
fn raw_pack_read_budget_denial_does_not_open_or_visit() -> TestResult {
    let root = private_root()?;
    let path = root.path().join("source.pack");
    let (reference, wire, _) = source_wire("src/a.rs", b"first")?;
    let layout = write_pack(&path, &[(reference, &wire)])?;
    let pack = RawSourcePack::bind(&path, layout, &budget(100)?)?;

    let io = TrackedIo::default();
    let mut visited = false;
    let mut visit = |_: &RegisteredObject, _: &[u8], _: &mut WorkBudget| {
        visited = true;
        Ok(())
    };
    assert!(matches!(
        pack.reader(&io)
            .visit(0, reference, &mut budget(0)?, &mut visit),
        Err(IndexError::ResourceLimited)
    ));
    assert!(!visited);
    assert_eq!(io.opens.load(Ordering::SeqCst), 0);
    assert_eq!(io.live.load(Ordering::SeqCst), 0);
    Ok(())
}

#[test]
fn raw_pack_256_source_records_grouped_64_128_256_keep_exact_payload_and_authentication()
-> TestResult {
    let root = private_root()?;
    let mut fixture = Vec::new();
    for ordinal in 0..256 {
        let path = format!("src/{ordinal}.rs");
        let body = format!("body-{ordinal}");
        fixture.push(source_wire(&path, body.as_bytes())?);
    }

    for (group_rows, expected_opens) in [(64, 4), (128, 2), (256, 1)] {
        let io = TrackedIo::default();
        let mut opens = 0_u64;
        let mut authenticated = 0_u64;
        let mut work = budget(512)?;
        for (pack_ordinal, group) in fixture.chunks(group_rows).enumerate() {
            let path = root
                .path()
                .join(format!("source-{group_rows}-{pack_ordinal}.pack"));
            let rows = group
                .iter()
                .map(|(reference, wire, _)| (*reference, wire.as_slice()))
                .collect::<Vec<_>>();
            let layout = write_pack(&path, &rows)?;
            let pack = RawSourcePack::bind(&path, layout, &work)?;
            let mut reader = pack.reader(&io);
            for (ordinal, (reference, wire, body_ref)) in group.iter().enumerate() {
                let expected_payload = wire
                    .get(HEADER_LEN.saturating_add(32)..)
                    .ok_or("fixture payload missing")?;
                let mut visit = |registration: &RegisteredObject,
                                 payload: &[u8],
                                 _: &mut WorkBudget|
                 -> Result<(), IndexError> {
                    assert_eq!(registration.reference, *reference);
                    assert_eq!(registration.children.as_slice(), &[*body_ref]);
                    assert_eq!(payload, expected_payload);
                    Ok(())
                };
                reader.visit(ordinal, *reference, &mut work, &mut visit)?;
            }
            assert_eq!(reader.observation().leaf_opens, 1);
            assert_eq!(reader.observation().slot_reads, width(group_rows)?);
            opens = opens.saturating_add(reader.observation().leaf_opens);
            authenticated = authenticated.saturating_add(reader.observation().authenticated);
            drop(reader);
            assert_eq!(io.live.load(Ordering::SeqCst), 0);
        }
        assert_eq!(opens, expected_opens);
        assert_eq!(authenticated, 256);
        assert_eq!(io.opens.load(Ordering::SeqCst), opens);
    }
    Ok(())
}

#[derive(Debug, Default)]
struct DenyIo(AtomicU64);

impl ObjectReadIoPort for DenyIo {
    fn open(
        &self,
        _path: &Path,
        _budget: &mut WorkBudget,
    ) -> Result<Box<dyn ObjectReadFile>, IndexError> {
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
        Err(IndexError::ResourceLimited)
    }
}

#[test]
fn raw_pack_fd_admission_denial_suppresses_callback() -> TestResult {
    let root = private_root()?;
    let path = root.path().join("source.pack");
    let (reference, wire, _) = source_wire("src/a.rs", b"first")?;
    let layout = write_pack(&path, &[(reference, &wire)])?;
    let pack = RawSourcePack::bind(&path, layout, &budget(100)?)?;
    let io = DenyIo::default();
    let mut visited = false;
    let mut visit = |_: &RegisteredObject, _: &[u8], _: &mut WorkBudget| {
        visited = true;
        Ok(())
    };
    let mut reader = pack.reader(&io);
    assert!(matches!(
        reader.visit(0, reference, &mut budget(100)?, &mut visit),
        Err(IndexError::ResourceLimited)
    ));
    assert!(!visited);
    assert_eq!(io.0.load(Ordering::SeqCst), 1);
    assert_eq!(reader.observation().leaf_opens, 0);
    assert_eq!(reader.observation().authenticated, 0);
    Ok(())
}

#[test]
fn raw_pack_cancelled_request_retires_open_fd_before_next_callback() -> TestResult {
    let root = private_root()?;
    let path = root.path().join("source.pack");
    let (first_ref, first_wire, _) = source_wire("src/a.rs", b"first")?;
    let (second_ref, second_wire, _) = source_wire("src/b.rs", b"second")?;
    let layout = write_pack(
        &path,
        &[(first_ref, &first_wire), (second_ref, &second_wire)],
    )?;
    let pack = RawSourcePack::bind(&path, layout, &budget(100)?)?;
    let io = TrackedIo::default();
    let mut work = budget(100)?;
    let mut reader = pack.reader(&io);
    let mut seen = 0_u32;
    let mut visit = |_: &RegisteredObject, _: &[u8], _: &mut WorkBudget| {
        seen = seen.saturating_add(1);
        Ok(())
    };
    reader.visit(0, first_ref, &mut work, &mut visit)?;
    assert_eq!(io.live.load(Ordering::SeqCst), 1);
    work.request().cancel_handle().cancel();
    assert!(matches!(
        reader.visit(1, second_ref, &mut work, &mut visit),
        Err(IndexError::Cancelled)
    ));
    assert_eq!(seen, 1);
    assert_eq!(io.live.load(Ordering::SeqCst), 0);
    Ok(())
}

#[cfg(feature = "raw-source-pack-experiment")]
#[derive(Default)]
struct LivePackMemory(AtomicU64);

#[cfg(feature = "raw-source-pack-experiment")]
impl MemoryLeaseOwner for LivePackMemory {
    fn release(&self, bytes: u64) {
        let previous = self.0.fetch_sub(bytes, Ordering::SeqCst);
        assert!(previous >= bytes);
    }
}

#[cfg(feature = "raw-source-pack-experiment")]
#[derive(Default)]
struct PackMemory {
    live: Arc<LivePackMemory>,
    deny: std::sync::atomic::AtomicBool,
    cancel_on_retained: std::sync::OnceLock<quanta_index_core::request_budget::CancelHandleV1>,
}

#[cfg(feature = "raw-source-pack-experiment")]
impl MemoryScopePort for PackMemory {
    fn reserve(&self, bytes: u64, lifetime: MemoryLifetime) -> Result<MemoryLease, IndexError> {
        if self.deny.load(Ordering::SeqCst) {
            return Err(IndexError::ResourceLimited);
        }
        if matches!(lifetime, MemoryLifetime::Retained)
            && let Some(cancel) = self.cancel_on_retained.get()
        {
            cancel.cancel();
        }
        let _previous = self.live.0.fetch_add(bytes, Ordering::SeqCst);
        Ok(MemoryLease::new(bytes, self.live.clone()))
    }
}

#[cfg(feature = "raw-source-pack-experiment")]
#[test]
fn raw_pack_public_port_get_visit_and_corruption_keep_loose_fallback_closed() -> TestResult {
    let root = private_root()?;
    let store = FileObjectStore::open(root.path().join("loose"))?;
    let (reference, wire, body_ref) = source_wire("src/a.rs", b"first")?;
    let mut build = budget(100)?;
    let body = store.put(b"first", &[], &mut build)?;
    assert_eq!(body.reference, body_ref);
    let payload = wire
        .get(HEADER_LEN.saturating_add(32)..)
        .ok_or("fixture source payload missing")?;
    let record = store.put(payload, &[body_ref], &mut build)?;
    assert_eq!(record.reference, reference);

    let pack_directory = root.path().join("packs");
    fs::create_dir(&pack_directory)?;
    fs::set_permissions(&pack_directory, fs::Permissions::from_mode(0o700))?;
    let (second, second_wire, second_body) = source_wire("src/b.rs", b"first")?;
    assert_eq!(second_body, body_ref);
    let second_payload = second_wire
        .get(HEADER_LEN.saturating_add(32)..)
        .ok_or("second fixture source payload missing")?;
    assert_eq!(
        store
            .put(second_payload, &[body_ref], &mut build)?
            .reference,
        second
    );

    // The one-row pack has a 16-byte header and one 48-byte slot entry.
    let one_row_cap = width(wire.len())?
        .checked_add(16 + 48)
        .ok_or("fixture cap overflow")?;
    let too_small = one_row_cap.checked_sub(1).ok_or("fixture cap is zero")?;
    let omitted = pack_directory.join("must-not-exist.pack");
    assert!(matches!(
        RawSourcePack::prepare_prefix(
            &store,
            &omitted,
            &[reference, second],
            too_small,
            &mut build
        ),
        Err(IndexError::ResourceLimited)
    ));
    assert!(!omitted.exists());
    assert!(matches!(
        RawSourcePack::prepare(
            &store,
            &omitted,
            &[reference, second],
            one_row_cap,
            &mut build
        ),
        Err(IndexError::ResourceLimited)
    ));
    assert!(!omitted.exists());

    let path = pack_directory.join("source.pack");
    let references = [reference, second];
    let (pack, consumed) =
        RawSourcePack::prepare_prefix(&store, &path, &references, one_row_cap, &mut build)?;
    assert_eq!(consumed, 1);
    assert_eq!(pack.encoded_len(), one_row_cap);
    assert_eq!(fs::metadata(&path)?.len(), one_row_cap);
    let remainder = references
        .get(consumed..)
        .ok_or("missing remaining Source")?;
    let tail_path = pack_directory.join("tail.pack");
    let (tail, tail_count) =
        RawSourcePack::prepare_prefix(&store, &tail_path, remainder, one_row_cap, &mut build)?;
    assert_eq!(tail_count, 1);
    assert_eq!(tail.encoded_len(), one_row_cap);
    let prepared_namespace = fs::symlink_metadata(&pack_directory)?;
    let prepared_file = fs::symlink_metadata(&path)?;
    pack.require_prepared_identity(&prepared_namespace, &prepared_file)?;
    let foreign_namespace = fs::symlink_metadata(root.path())?;
    assert!(matches!(
        pack.require_prepared_identity(&foreign_namespace, &prepared_file),
        Err(IndexError::CorruptObject(ref message))
            if message == "source pack directory changed during preparation"
    ));
    let foreign_file = fs::symlink_metadata(&tail_path)?;
    assert!(matches!(
        pack.require_prepared_identity(&prepared_namespace, &foreign_file),
        Err(IndexError::CorruptObject(ref message))
            if message == "source pack file changed during preparation"
    ));
    let slot_offset = pack
        .layout
        .slots
        .first()
        .ok_or("fixture pack slot missing")?
        .offset;
    let set = RawSourcePackSet::new(vec![pack, tail], &build)?;
    let mut packed_references = [reference, second];
    packed_references.sort_unstable();
    assert!(set.source_references().eq(packed_references));
    let tail_io = TrackedIo::default();
    let mut tail_query = budget(100)?;
    let tail_reader = set.reader(&store, &tail_io, &tail_query)?;
    assert_eq!(
        tail_reader.get(second, &mut tail_query)?.payload.as_slice(),
        second_payload
    );
    assert_eq!(tail_reader.finish()?.authenticated, 1);
    assert_eq!(tail_io.live.load(Ordering::SeqCst), 0);
    let denied_io = TrackedIo::default();
    let mut denied_query = budget(100)?;
    let memory = Arc::new(PackMemory::default());
    denied_query.bind_memory_scope(Some(MemoryScope::new(memory.clone())));
    let denied_reader = set.reader(&store, &denied_io, &denied_query)?;
    let reader_bytes = memory.live.0.load(Ordering::SeqCst);
    assert!(reader_bytes > 0);
    memory.deny.store(true, Ordering::SeqCst);
    let mut denied_callback = false;
    assert!(matches!(
        denied_reader.visit_payload(
            reference,
            &mut denied_query,
            &mut |_registration, _payload, _budget| {
                denied_callback = true;
                Ok(())
            },
        ),
        Err(IndexError::ResourceLimited)
    ));
    assert!(!denied_callback);
    assert_eq!(denied_io.opens.load(Ordering::SeqCst), 1);
    assert_eq!(denied_io.live.load(Ordering::SeqCst), 0);
    assert_eq!(memory.live.0.load(Ordering::SeqCst), reader_bytes);
    let denied_observation = denied_reader.finish()?;
    assert_eq!(denied_observation.slot_reads, 0);
    assert_eq!(memory.live.0.load(Ordering::SeqCst), 0);

    // The request fence releases the open pack on either object route.
    for expired_reference in [reference, body_ref] {
        let expired_io = TrackedIo::default();
        let mut expired_query = budget(100)?;
        let expired_reader = set.reader(&store, &expired_io, &expired_query)?;
        drop(expired_reader.get(reference, &mut expired_query)?);
        assert_eq!(expired_io.live.load(Ordering::SeqCst), 1);
        let past = Instant::now()
            .checked_sub(Duration::from_secs(1))
            .ok_or(IndexError::ResourceLimited)?;
        expired_query.cap_deadline(past);
        let mut expired_callback = false;
        assert!(matches!(
            expired_reader.visit_payload(
                expired_reference,
                &mut expired_query,
                &mut |_registration, _payload, _budget| {
                    expired_callback = true;
                    Ok(())
                },
            ),
            Err(IndexError::ResourceLimited)
        ));
        assert_eq!(
            expired_query.first_denial(),
            Some(WorkBudgetDenial::Deadline)
        );
        assert!(!expired_callback);
        assert_eq!(expired_io.live.load(Ordering::SeqCst), 0);
        let expired_observation = expired_reader.finish()?;
        assert_eq!(expired_observation.leaf_opens, 1);
        assert_eq!(expired_observation.slot_reads, 1);
    }

    let foreign_io = TrackedIo::default();
    let mut original_query = budget(100)?;
    let original_reader = set.reader(&store, &foreign_io, &original_query)?;
    drop(original_reader.get(reference, &mut original_query)?);
    assert_eq!(foreign_io.live.load(Ordering::SeqCst), 1);
    assert!(matches!(
        original_reader.get(body_ref, &mut budget(100)?),
        Err(IndexError::BackendViolation(ref message))
            if message == "source pack reader used outside its original request"
    ));
    assert_eq!(foreign_io.live.load(Ordering::SeqCst), 0);
    assert_eq!(original_reader.finish()?.authenticated, 1);

    let switch_io = TrackedIo::default();
    let mut switch_query = budget(100)?;
    let switch_reader = set.reader(&store, &switch_io, &switch_query)?;
    for (source, expected) in [
        (reference, payload),
        (reference, payload),
        (second, second_payload),
        (second, second_payload),
        (reference, payload),
    ] {
        assert_eq!(
            switch_reader
                .get(source, &mut switch_query)?
                .payload
                .as_slice(),
            expected
        );
        assert_eq!(switch_io.live.load(Ordering::SeqCst), 1);
    }
    let switched = switch_reader.finish()?;
    assert_eq!(switched.leaf_opens, 3);
    assert_eq!(switched.authenticated, 5);
    assert_eq!(switch_io.peak.load(Ordering::SeqCst), 1);
    assert_eq!(switch_io.live.load(Ordering::SeqCst), 0);

    let callback_io = TrackedIo::default();
    let mut callback_query = budget(100)?;
    let callback_reader = set.reader(&store, &callback_io, &callback_query)?;
    let mut callbacks = 0;
    assert!(matches!(
        callback_reader.visit_payload(
            reference,
            &mut callback_query,
            &mut |_registration, _payload, work| {
                callbacks += 1;
                assert!(matches!(
                    callback_reader.get(second, work),
                    Err(IndexError::BackendViolation(ref message))
                        if message == "source pack reader cannot be reentered while a slot is borrowed"
                ));
                assert_eq!(callback_io.opens.load(Ordering::SeqCst), 1);
                assert_eq!(callback_io.live.load(Ordering::SeqCst), 1);
                Err(IndexError::Conflict)
            },
        ),
        Err(IndexError::Conflict)
    ));
    assert_eq!(callbacks, 1);
    assert_eq!(callback_io.live.load(Ordering::SeqCst), 0);
    assert_eq!(
        callback_reader
            .get(second, &mut callback_query)?
            .payload
            .as_slice(),
        second_payload
    );
    let mut cancelled_callbacks = 0;
    assert!(matches!(
        callback_reader.visit_payload(
            second,
            &mut callback_query,
            &mut |_registration, _payload, work| {
                cancelled_callbacks += 1;
                work.request().cancel_handle().cancel();
                Ok(())
            },
        ),
        Err(IndexError::Cancelled)
    ));
    assert_eq!(cancelled_callbacks, 1);
    assert_eq!(callback_io.live.load(Ordering::SeqCst), 0);
    let callbacks_finished = callback_reader.finish()?;
    assert_eq!(callbacks_finished.authenticated, 3);
    assert_eq!(callbacks_finished.leaf_opens, 2);
    assert_eq!(callback_io.peak.load(Ordering::SeqCst), 1);

    let fallback_io = TrackedIo::default();
    let mut fallback_query = budget(100)?;
    let fallback_reader = set.reader(&store, &fallback_io, &fallback_query)?;
    drop(fallback_reader.get(reference, &mut fallback_query)?);
    assert_eq!(fallback_io.live.load(Ordering::SeqCst), 1);
    let mut fallback_visits = 0;
    assert_eq!(
        fallback_reader.visit_payload(
            body_ref,
            &mut fallback_query,
            &mut |registration, payload, work| {
                assert_eq!(registration.reference, body_ref);
                assert_eq!(payload, b"first");
                fallback_visits += 1;
                work.request().cancel_handle().cancel();
                Ok(())
            },
        ),
        Err(IndexError::Cancelled)
    );
    assert_eq!(fallback_visits, 1);
    assert_eq!(fallback_io.live.load(Ordering::SeqCst), 0);
    let fallback_observation = fallback_reader.finish()?;
    assert_eq!(fallback_observation.authenticated, 1);
    assert_eq!(fallback_observation.leaf_opens, 1);

    let loose_get_io = TrackedIo::default();
    let mut loose_get_query = budget(100)?;
    let loose_get_memory = Arc::new(PackMemory::default());
    loose_get_query.bind_memory_scope(Some(MemoryScope::new(loose_get_memory.clone())));
    let loose_get_reader = set.reader(&store, &loose_get_io, &loose_get_query)?;
    drop(loose_get_reader.get(reference, &mut loose_get_query)?);
    assert_eq!(loose_get_io.live.load(Ordering::SeqCst), 1);
    let reader_bytes = loose_get_memory.live.0.load(Ordering::SeqCst);
    assert!(reader_bytes > 0);
    // Cancel when the real loose store reserves the body payload, after open.
    assert!(
        loose_get_memory
            .cancel_on_retained
            .set(loose_get_query.request().cancel_handle())
            .is_ok()
    );
    assert!(matches!(
        loose_get_reader.get(body_ref, &mut loose_get_query),
        Err(IndexError::Cancelled)
    ));
    assert_eq!(loose_get_io.live.load(Ordering::SeqCst), 0);
    assert_eq!(loose_get_memory.live.0.load(Ordering::SeqCst), reader_bytes);
    let loose_get_observation = loose_get_reader.finish()?;
    assert_eq!(loose_get_observation.authenticated, 1);
    assert_eq!(loose_get_observation.leaf_opens, 1);
    assert_eq!(loose_get_memory.live.0.load(Ordering::SeqCst), 0);

    let io = TrackedIo::default();
    let mut query = budget(100)?;
    let reader = set.reader(&store, &io, &query)?;

    let stored = reader.get(reference, &mut query)?;
    assert_eq!(stored.registration, record);
    assert_eq!(stored.payload.as_slice(), payload);
    let mut visits = 0_u32;
    reader.visit_payload(
        reference,
        &mut query,
        &mut |registration, actual, _budget| {
            assert_eq!(registration, &record);
            assert_eq!(actual, payload);
            visits = visits.saturating_add(1);
            Ok(())
        },
    )?;
    assert_eq!(visits, 1);
    assert_eq!(
        reader.get(body_ref, &mut query)?.payload.as_slice(),
        b"first"
    );
    assert_eq!(io.opens.load(Ordering::SeqCst), 1);

    let file = OpenOptions::new().read(true).write(true).open(&path)?;
    let patch_offset = slot_offset
        .checked_add(width(HEADER_LEN)?.saturating_add(41))
        .ok_or(IndexError::ResourceLimited)?;
    let mut original = [0; 1];
    file.read_exact_at(&mut original, patch_offset)?;
    file.write_all_at(&[original[0] ^ 1], patch_offset)?;
    file.sync_all()?;
    assert!(matches!(
        reader.get(reference, &mut query),
        Err(IndexError::CorruptObject(ref message)) if message == "object digest or size mismatch"
    ));
    assert_eq!(io.live.load(Ordering::SeqCst), 0);
    let mut fallback_callbacks = 0;
    assert!(matches!(
        reader.visit_payload(reference, &mut query, &mut |_, _, _| {
            fallback_callbacks += 1;
            Ok(())
        }),
        Err(IndexError::CorruptObject(ref message)) if message == "object digest or size mismatch"
    ));
    assert_eq!(fallback_callbacks, 0);
    assert_eq!(
        store.get(reference, &mut query)?.payload.as_slice(),
        payload
    );
    assert_eq!(io.live.load(Ordering::SeqCst), 0);
    let observation = reader.finish()?;
    assert_eq!(observation.leaf_opens, 2);
    assert_eq!(observation.authenticated, 2);

    // Keep a reader on the intact second pack, then damage only its header.
    let mut query = budget(100)?;
    let reader = set.reader(&store, &io, &query)?;
    assert_eq!(
        reader.get(second, &mut query)?.payload.as_slice(),
        second_payload
    );
    let file = OpenOptions::new().write(true).open(&tail_path)?;
    file.write_all_at(b"X", 0)?;
    file.sync_all()?;
    drop(file);
    assert!(matches!(
        reader.get(second, &mut query),
        Err(IndexError::CorruptObject(ref message)) if message == "source pack header mismatch"
    ));
    assert_eq!(io.live.load(Ordering::SeqCst), 0);
    assert_eq!(reader.finish()?.leaf_opens, 1);
    Ok(())
}
