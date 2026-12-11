//! Retained original descriptors. These checks observe custody; they do not
//! authenticate an installed producer or turn evidence data into permission.

use anyhow::{Result, anyhow, ensure};
use quanta_explicit_fd_process::{
    try_duplicate_inherited_read_only_regular_file_v1, try_duplicate_inherited_regular_file_v1,
};
use quanta_index_contract::{
    index::Digest,
    native_cutover_evidence_v1 as wire,
    native_independent_source_recovery_v1::NativeCutoverIndependentFullEvidenceV1,
    source_observation_manifest_v1::{
        SourceObservationExpectedV1, SourceObservationManifestV1,
        VerifiedSourceObservationManifestV1,
    },
};
use quanta_index_core::index::{MemoryLease, MemoryLifetime, WorkBudget, WorkUsage};
#[cfg(any(test, not(target_os = "linux")))]
use rustix::fs::{FlockOperation, flock};
use rustix::fs::{Mode, OFlags, open, openat};
use sha2::{Digest as _, Sha256};
use std::{
    fs::File,
    os::unix::fs::{FileExt, MetadataExt},
    path::Path,
};

// The 1 MiB CBOR body, bounded typed vectors/strings, and streaming scratch
// remain covered by this one retained grant. No allocation fallback exists.
const EVIDENCE_MEMORY: u64 = 16 * wire::MAX_NATIVE_CUTOVER_EVIDENCE_BYTES_V1 as u64;

pub(super) struct InheritedCustodyV1 {
    host: File,
    sdk: File,
    evidence: File,
    history: Option<File>,
}

pub(super) struct RetainedEvidenceV1 {
    pub(super) facts: wire::NativeCutoverEvidenceEnvelopeV1,
    _memory: MemoryLease,
}

pub(super) struct RetainedOriginalAck8V1<'a> {
    facts: wire::NativeCutoverOriginalAck8FileV1,
    writer_fence: HeldHistoryWriterFenceV1<'a>,
    _memory: MemoryLease,
}

impl RetainedOriginalAck8V1<'_> {
    pub(super) fn bind_v1<'a>(
        &'a self,
        parent: &'a super::VerifiedRecoveryInvocationV1<'a>,
    ) -> Result<super::HeldAck8CatalogReadbackV1<'a>> {
        Ok(super::HeldAck8CatalogReadbackV1 {
            invocation: parent,
            retained_target: self.facts.target,
            original: wire::NativeCutoverAck8ReadbackV1 {
                scope: self.facts.target.bind_begin_v1(&self.facts.begin)?,
                current: &self.facts.current,
                previous: &self.facts.previous,
            },
            writer_fence: &self.writer_fence,
        })
    }
}

/// The Original writer lock and its named root remain borrowed through CAS.
pub(crate) struct HeldHistoryWriterFenceV1<'a> {
    file: &'a File,
    root: &'a Path,
    _root_file: File,
    root_identity: wire::NativeCutoverEvidenceFileIdentityV1,
}

impl<'a> HeldHistoryWriterFenceV1<'a> {
    fn acquire(file: &'a File, root: &'a Path, budget: &mut WorkBudget) -> Result<Self> {
        let (root_file, root_identity) =
            require_original_history_writer_fence_v1(file, root, budget)?;
        Ok(Self {
            file,
            root,
            _root_file: root_file,
            root_identity,
        })
    }

    pub(crate) fn require_original_v1(
        &self,
        writer_root: &Path,
        budget: &mut WorkBudget,
    ) -> Result<()> {
        ensure!(
            writer_root == self.root,
            "ACK8 writer root differs from the held fence"
        );
        self.require_current_v1(budget)
    }

    pub(crate) fn require_current_v1(&self, budget: &mut WorkBudget) -> Result<()> {
        let (_, observed) = require_original_history_writer_fence_v1(self.file, self.root, budget)?;
        ensure!(
            observed == self.root_identity,
            "held History writer root changed"
        );
        Ok(())
    }

    fn require_readback_identity_v1(
        &self,
        original: &wire::NativeCutoverOriginalAck8FileV1,
        budget: &mut WorkBudget,
    ) -> Result<()> {
        charge(budget, 1, 0)?;
        let lock = self.file.metadata()?;
        ensure!(
            self.root_identity == original.writer_root
                && (lock.dev(), lock.ino())
                    == (original.writer_fence.device, original.writer_fence.inode),
            "ACK8 readback does not hold its Original writer root and fence"
        );
        Ok(())
    }
}

/// An immutable roster vouched for by the installed parent on FD6.
/// Catalog and physical candidate comparisons are still required under CAS.
pub(crate) struct InstalledIndependentFullV1<'a> {
    evidence: &'a NativeCutoverIndependentFullEvidenceV1,
    manifest: VerifiedSourceObservationManifestV1,
    _memory: MemoryLease,
}

impl<'a> InstalledIndependentFullV1<'a> {
    pub(crate) fn evidence_v1(&self) -> &'a NativeCutoverIndependentFullEvidenceV1 {
        self.evidence
    }

    pub(crate) fn manifest_v1(&self) -> &VerifiedSourceObservationManifestV1 {
        &self.manifest
    }
}

pub(super) fn read_independent_full_v1<'a>(
    custody: &InheritedCustodyV1,
    parent: &super::VerifiedRecoveryInvocationV1<'_>,
    evidence: &'a NativeCutoverIndependentFullEvidenceV1,
    roster: &File,
    budget: &mut WorkBudget,
) -> Result<InstalledIndependentFullV1<'a>> {
    let begin = parent.begin_v1();
    ensure!(
        begin.mode == wire::NativeCutoverRecoveryModeV1::RestoreForward
            && evidence.binding.previous.selection_sha256 == begin.current_selection_sha256
            && evidence.binding.candidate.selection_sha256 == begin.candidate_selection_sha256,
        "independent FULL differs from the installed invocation"
    );
    evidence.validate_structure_v1()?;
    let (manifest, memory) = read_independent_full_roster_v1(
        &custody.evidence,
        roster,
        evidence.manifest_length,
        evidence.binding.manifest_expectation_v1()?,
        budget,
    )?;
    Ok(InstalledIndependentFullV1 {
        evidence,
        manifest,
        _memory: memory,
    })
}

fn read_independent_full_roster_v1(
    evidence: &File,
    roster: &File,
    length: u64,
    expected: SourceObservationExpectedV1<'_>,
    budget: &mut WorkBudget,
) -> Result<(VerifiedSourceObservationManifestV1, MemoryLease)> {
    charge(budget, 3, 0)?;
    let fd6 = evidence.metadata()?;
    let metadata = roster.metadata()?;
    ensure!(
        metadata.is_file()
            && metadata.len() == length
            && (metadata.dev(), metadata.ino()) != (fd6.dev(), fd6.ino()),
        "independent FULL needs a distinct roster matching the FD6 length"
    );
    require_immutable_evidence_v1(roster)?;
    // Fund the wire buffer, decoded rows and their independently allocated
    // path/language strings, including the compact exclusion representation.
    let memory_bytes = length
        .checked_mul(8)
        .and_then(|bytes| bytes.checked_add(4096))
        .ok_or_else(|| anyhow!("independent FULL roster memory bound overflow"))?;
    let memory = budget
        .reserve_memory(memory_bytes, MemoryLifetime::Temporary)?
        .ok_or_else(|| anyhow!("independent FULL roster requires admitted memory"))?;
    let mut bytes = vec![0; usize::try_from(length)?];
    read_exact_at_v1(roster, &mut bytes, budget)?;
    charge(budget, 0, length * 3)?;
    let manifest = SourceObservationManifestV1::reopen_v1(&bytes, expected)?;
    budget.checkpoint()?;
    Ok((manifest, memory))
}

const PUBLISHED_BEFORE_BYTES: u64 = 64 * 1024;

pub(super) fn read_published_before_v1(
    length: u64,
    expected: Digest,
    budget: &mut WorkBudget,
) -> Result<(wire::NativeCutoverEvidenceBeforeSelectionV1, MemoryLease)> {
    ensure!(
        length > 0 && length <= PUBLISHED_BEFORE_BYTES + 512,
        "published recovery intent exceeds its physical bound"
    );
    let memory = budget
        .reserve_memory(
            4 * (PUBLISHED_BEFORE_BYTES + 512),
            MemoryLifetime::Temporary,
        )?
        .ok_or_else(|| anyhow!("published recovery intent requires admitted memory"))?;
    charge(budget, 4, 0)?;
    let file = try_duplicate_inherited_read_only_regular_file_v1(6)?;
    let bytes = read_sealed_evidence_v1(&file, length, expected, budget)?;
    wire::validate_native_cutover_evidence_cbor_v1(&bytes)?;
    let before: wire::NativeCutoverEvidenceBeforeSelectionV1 =
        ciborium::de::from_reader_with_recursion_limit(bytes.as_slice(), 8)?;
    ensure!(
        before.file_version.is_some()
            && !before.document.0.is_empty()
            && u64::try_from(before.document.0.len())? <= PUBLISHED_BEFORE_BYTES,
        "published recovery intent has no exact before selection"
    );
    budget.checkpoint()?;
    Ok((before, memory))
}

impl InheritedCustodyV1 {
    pub(super) fn import_v1(budget: &mut WorkBudget, history: Option<File>) -> Result<Self> {
        charge(budget, 10, 0)?;
        Ok(Self {
            host: try_duplicate_inherited_regular_file_v1(4)?,
            sdk: try_duplicate_inherited_regular_file_v1(5)?,
            evidence: try_duplicate_inherited_read_only_regular_file_v1(6)?,
            history,
        })
    }

    pub(super) fn read_evidence_v1(
        &self,
        length: u64,
        expected: Digest,
        budget: &mut WorkBudget,
    ) -> Result<RetainedEvidenceV1> {
        ensure!(
            length > 0 && length <= wire::MAX_NATIVE_CUTOVER_EVIDENCE_BYTES_V1 as u64,
            "cutover evidence length exceeds its physical bound"
        );
        let memory = budget
            .reserve_memory(EVIDENCE_MEMORY, MemoryLifetime::Temporary)?
            .ok_or_else(|| anyhow!("cutover evidence requires original admitted memory"))?;
        let bytes = read_sealed_evidence_v1(&self.evidence, length, expected, budget)?;
        let facts = wire::decode_native_cutover_evidence_envelope_v1(&bytes)?;
        drop(bytes);
        budget.checkpoint()?;
        Ok(RetainedEvidenceV1 {
            facts,
            _memory: memory,
        })
    }

    pub(super) fn read_original_ack8_v1<'a>(
        &'a self,
        parent: &super::VerifiedRecoveryInvocationV1<'_>,
        readback: &File,
        writer_root: &'a Path,
        budget: &mut WorkBudget,
    ) -> Result<RetainedOriginalAck8V1<'a>> {
        charge(budget, 3, 0)?;
        let fd6 = self.evidence.metadata()?;
        let fd8 = readback.metadata()?;
        ensure!(
            (fd6.dev(), fd6.ino()) != (fd8.dev(), fd8.ino()),
            "Original ACK8 descriptor aliases the submitted FD6 evidence"
        );
        ensure!(
            fd8.is_file()
                && (1..=wire::MAX_NATIVE_CUTOVER_EVIDENCE_BYTES_V1 as u64).contains(&fd8.len()),
            "Original ACK8 descriptor exceeds its physical bound"
        );
        require_immutable_evidence_v1(readback)?;
        let memory_bytes = fd8
            .len()
            .checked_mul(16)
            .and_then(|bytes| bytes.checked_add(4096))
            .ok_or_else(|| anyhow!("Original ACK8 readback memory bound overflow"))?;
        let memory = budget
            .reserve_memory(memory_bytes, MemoryLifetime::Temporary)?
            .ok_or_else(|| anyhow!("Original ACK8 readback requires admitted memory"))?;
        let mut bytes = vec![0; usize::try_from(fd8.len())?];
        read_exact_at_v1(readback, &mut bytes, budget)?;
        charge(budget, 0, fd8.len())?;
        let facts = wire::decode_native_cutover_original_ack8_v1(&bytes)?;
        ensure!(
            &facts.begin == parent.begin_v1(),
            "Original ACK8 differs from the exact Control Begin"
        );
        let writer_fence = self.hold_history_writer_fence_v1(writer_root, budget)?;
        writer_fence.require_readback_identity_v1(&facts, budget)?;
        budget.checkpoint()?;
        Ok(RetainedOriginalAck8V1 {
            facts,
            writer_fence,
            _memory: memory,
        })
    }

    /// Repeated immediately before publication and after directory fsync.
    /// Never explicitly unlock these descriptors: parent and child share OFDs.
    pub(super) fn revalidate_locks_v1(
        &self,
        header: &wire::NativeCutoverEvidenceHeaderV1,
        sdk_lock_path: &Path,
        budget: &mut WorkBudget,
    ) -> Result<()> {
        require_original_host_namespace_lock_v1(&self.host, &header.host, budget)?;
        require_original_exclusive_lock_v1(&self.sdk, sdk_lock_path, header.sdk_lock_file, budget)?;
        ensure!(
            header.host.namespace_file != header.sdk_lock_file,
            "producer and SDK descriptors alias the same namespace"
        );
        if let Some(history) = &self.history {
            drop(require_original_history_writer_fence_v1(
                history,
                Path::new(&header.writer_state_root),
                budget,
            )?);
        }
        budget.checkpoint()?;
        Ok(())
    }

    pub(super) fn require_history_writer_fence_v1(
        &self,
        writer_root: &Path,
        budget: &mut WorkBudget,
    ) -> Result<()> {
        drop(self.hold_history_writer_fence_v1(writer_root, budget)?);
        Ok(())
    }

    pub(super) fn hold_history_writer_fence_v1<'a>(
        &'a self,
        writer_root: &'a Path,
        budget: &mut WorkBudget,
    ) -> Result<HeldHistoryWriterFenceV1<'a>> {
        let history = self.history.as_ref().ok_or_else(|| {
            anyhow!("recovery requires the inherited original History writer fence")
        })?;
        HeldHistoryWriterFenceV1::acquire(history, writer_root, budget)
    }
}

fn read_sealed_evidence_v1(
    file: &File,
    length: u64,
    expected: Digest,
    budget: &mut WorkBudget,
) -> Result<Vec<u8>> {
    charge(budget, 1, 0)?;
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && metadata.len() == length,
        "cutover evidence descriptor length/type differs from Begin"
    );
    require_immutable_evidence_v1(file)?;
    let mut bytes = vec![0; usize::try_from(length)?];
    read_exact_at_v1(file, &mut bytes, budget)?;
    ensure!(
        Digest(Sha256::digest(&bytes).into()) == expected,
        "cutover evidence digest differs from Begin"
    );
    Ok(bytes)
}

fn require_original_history_writer_fence_v1(
    held: &File,
    writer_root: &Path,
    budget: &mut WorkBudget,
) -> Result<(File, wire::NativeCutoverEvidenceFileIdentityV1)> {
    const NAME: &str = ".history-source-writer.lock";
    charge(
        budget,
        4,
        u64::try_from(writer_root.as_os_str().as_encoded_bytes().len())?,
    )?;
    ensure!(
        writer_root.is_absolute()
            && !writer_root.components().any(|component| {
                matches!(
                    component,
                    std::path::Component::CurDir | std::path::Component::ParentDir
                )
            })
            && writer_root.canonicalize()?.as_path() == writer_root,
        "History writer root is not one canonical existing directory"
    );
    let root = File::from(open(
        writer_root,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    let root_metadata = root.metadata()?;
    ensure!(
        root_metadata.is_dir() && root_metadata.uid() == rustix::process::geteuid().as_raw(),
        "History writer root is not owned by the recovery user"
    );
    let probe = File::from(openat(
        &root,
        NAME,
        OFlags::RDWR | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    let original = held.metadata()?;
    let named = probe.metadata()?;
    let uid = rustix::process::geteuid().as_raw();
    for metadata in [&original, &named] {
        ensure!(
            metadata.is_file()
                && metadata.uid() == uid
                && metadata.mode() & 0o077 == 0
                && metadata.nlink() == 1
                && metadata.len() == 0,
            "History writer fence is not one private empty regular file"
        );
    }
    ensure!(
        (original.dev(), original.ino()) == (named.dev(), named.ino()),
        "History writer fence differs from the named original"
    );
    require_original_exclusive_flock_v1(held, &probe, budget)?;
    budget.checkpoint()?;
    Ok((
        root,
        wire::NativeCutoverEvidenceFileIdentityV1 {
            device: root_metadata.dev(),
            inode: root_metadata.ino(),
        },
    ))
}

fn require_original_host_namespace_lock_v1(
    held: &File,
    host: &wire::NativeCutoverEvidenceHostSealV1,
    budget: &mut WorkBudget,
) -> Result<()> {
    let namespace = Path::new(&host.namespace_root);
    charge(budget, 0, u64::try_from(host.namespace_root.len())?)?;
    ensure!(
        namespace.is_absolute()
            && !namespace
                .components()
                .any(|part| part == std::path::Component::ParentDir)
            && namespace.file_name().is_some_and(|name| {
                let bytes = name.as_encoded_bytes();
                bytes.len() == 64 && bytes.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            }),
        "Host custody namespace is not an absolute V3 digest directory"
    );
    // The producer holds one EX lease for the state root, above the
    // per-workspace inbox selected by its signed namespace digest.
    let state_root = namespace
        .parent()
        .filter(|path| path.file_name().is_some_and(|name| name == "namespaces-v3"))
        .and_then(Path::parent)
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name == "delivery-inbox-v2")
        })
        .and_then(Path::parent)
        .ok_or_else(|| anyhow!("Host custody namespace is outside the V3 inbox layout"))?;
    let path = state_root.join("delivery-inbox-v3.lease");
    require_original_exclusive_lock_v1(held, &path, host.namespace_file, budget)
}

#[cfg(target_os = "linux")]
fn require_immutable_evidence_v1(file: &File) -> Result<()> {
    use rustix::fs::{SealFlags, fcntl_get_seals};
    let required = SealFlags::SEAL | SealFlags::SHRINK | SealFlags::GROW | SealFlags::WRITE;
    ensure!(
        fcntl_get_seals(file)?.contains(required),
        "cutover evidence descriptor is not immutable"
    );
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn require_immutable_evidence_v1(_file: &File) -> Result<()> {
    anyhow::bail!("installed recovery requires Linux immutable descriptor authentication")
}

fn require_original_exclusive_lock_v1(
    held: &File,
    path: &Path,
    expected: wire::NativeCutoverEvidenceFileIdentityV1,
    budget: &mut WorkBudget,
) -> Result<()> {
    ensure!(path.is_absolute(), "custody lock path must be absolute");
    charge(budget, 3, 0)?;
    let original = held.metadata()?;
    let named = std::fs::symlink_metadata(path)?;
    let uid = rustix::process::geteuid().as_raw();
    for metadata in [&original, &named] {
        ensure!(
            metadata.is_file()
                && metadata.uid() == uid
                && metadata.mode() & 0o077 == 0
                && metadata.nlink() == 1,
            "custody lock is not a private original regular file"
        );
        ensure!(
            (metadata.dev(), metadata.ino()) == (expected.device, expected.inode),
            "custody lock identity differs from the authenticated producer"
        );
    }
    let probe = File::from(open(
        path,
        OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::empty(),
    )?);
    let observed = probe.metadata()?;
    ensure!(
        (observed.dev(), observed.ino()) == (expected.device, expected.inode),
        "custody lock pathname changed during revalidation"
    );
    require_original_exclusive_flock_v1(held, &probe, budget)?;
    budget.checkpoint()?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn require_original_exclusive_flock_v1(
    held: &File,
    _probe: &File,
    budget: &mut WorkBudget,
) -> Result<()> {
    use anyhow::Context as _;

    use crate::native_flock_custody::{OriginalFlockMode, require_original_flock};

    require_original_flock(held, OriginalFlockMode::Exclusive, Some(budget))
        .context("inherited custody has no original exclusive flock")
}

#[cfg(not(target_os = "linux"))]
fn require_original_exclusive_flock_v1(
    held: &File,
    probe: &File,
    budget: &mut WorkBudget,
) -> Result<()> {
    match flock(probe, FlockOperation::NonBlockingLockShared) {
        Err(rustix::io::Errno::WOULDBLOCK) => {}
        Ok(()) => return Err(anyhow!("inherited custody did not exclude another reader")),
        Err(error) => return Err(error.into()),
    }
    flock(held, FlockOperation::NonBlockingLockExclusive)?;
    budget.checkpoint()?;
    Ok(())
}

fn read_exact_at_v1(file: &File, bytes: &mut [u8], budget: &mut WorkBudget) -> Result<()> {
    let mut offset = 0;
    while offset < bytes.len() {
        let end = bytes.len().min(offset + 64 * 1024);
        charge(budget, 1, u64::try_from(end - offset)?)?;
        let count = file.read_at(&mut bytes[offset..end], u64::try_from(offset)?)?;
        ensure!(
            count > 0,
            "cutover evidence ended before its declared length"
        );
        offset += count;
    }
    charge(budget, 1, 1)?;
    let mut extra = [0];
    ensure!(
        file.read_at(&mut extra, u64::try_from(offset)?)? == 0,
        "cutover evidence has an unaccounted trailing body"
    );
    Ok(())
}

pub(super) fn charge(budget: &mut WorkBudget, reads: u64, bytes: u64) -> Result<()> {
    budget.charge(WorkUsage {
        reads,
        bytes,
        ..WorkUsage::default()
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs::{self, OpenOptions},
        os::unix::fs::{DirBuilderExt, OpenOptionsExt},
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
        time::{Duration, Instant},
    };
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    struct Fixture {
        path: PathBuf,
    }
    impl Fixture {
        fn new() -> Result<Self> {
            let path = std::env::temp_dir().join(format!(
                "qidx-retained-cutover-lock-{}-{}",
                std::process::id(),
                SEQUENCE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::DirBuilder::new().mode(0o700).create(&path)?;
            Ok(Self { path })
        }
        fn file(&self, name: &str) -> Result<(File, PathBuf)> {
            let path = self.path.join(name);
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)?;
            Ok((file, path))
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _removed = fs::remove_dir_all(&self.path);
        }
    }
    fn budget() -> WorkBudget {
        WorkBudget::new(
            quanta_index_core::index::WorkLimits {
                reads: 100,
                writes: 0,
                bytes: 4096,
                mutations: 0,
            },
            Instant::now() + Duration::from_secs(10),
        )
    }
    fn identity(file: &File) -> Result<wire::NativeCutoverEvidenceFileIdentityV1> {
        let metadata = file.metadata()?;
        Ok(wire::NativeCutoverEvidenceFileIdentityV1 {
            device: metadata.dev(),
            inode: metadata.ino(),
        })
    }

    #[test]
    fn original_ack8_fd8_rejects_bad_descriptors_before_readback() -> Result<()> {
        use std::io::Write as _;

        let fixture = Fixture::new()?;
        let root = fixture.path.canonicalize()?;
        let (fd6, _) = fixture.file("fd6")?;
        let alias = fd6.try_clone()?;
        let custody = InheritedCustodyV1 {
            host: fd6.try_clone()?,
            sdk: fd6.try_clone()?,
            evidence: fd6,
            history: None,
        };
        let begin = wire::NativeCutoverControlBeginV1 {
            format_version: wire::NativeCutoverControlBeginV1::FORMAT_VERSION_V1,
            operation_id: "restore".into(),
            mode: wire::NativeCutoverRecoveryModeV1::RestoreForward,
            current_selection_sha256: Digest([1; 32]),
            candidate_selection_sha256: Digest([2; 32]),
            evidence_length: 1,
            evidence_sha256: Digest([3; 32]),
            deadline_ns: 1,
            nonce: Digest([4; 32]),
        };
        let peer = super::super::trust::test_recovery_invocation_v1(&begin);
        let (empty, _) = fixture.file("empty")?;
        let (over_limit, _) = fixture.file("over-limit")?;
        over_limit.set_len(wire::MAX_NATIVE_CUTOVER_EVIDENCE_BYTES_V1 as u64 + 1)?;
        for (fd8, reason) in [
            (&alias, "aliases the submitted FD6 evidence"),
            (&empty, "exceeds its physical bound"),
            (&over_limit, "exceeds its physical bound"),
        ] {
            let error = custody
                .read_original_ack8_v1(&peer, fd8, &root, &mut budget())
                .err()
                .expect("inadmissible descriptor reached readback");
            assert!(error.to_string().contains(reason), "{error:#}");
        }
        let (mut mutable, _) = fixture.file("mutable")?;
        mutable.write_all(&[0xa0])?;
        let error = custody
            .read_original_ack8_v1(&peer, &mutable, &root, &mut budget())
            .err()
            .expect("unsealed Original descriptor was accepted");
        let expected =
            require_immutable_evidence_v1(&mutable).expect_err("fixture must be mutable");
        assert_eq!(error.to_string(), expected.to_string());
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn independent_full_roster_rejects_mutable_aliased_and_foreign_evidence() -> Result<()> {
        use crate::native_resources::{
            NativeResourceClass, NativeResourceLedger, NativeResourcePlan,
        };
        use quanta_index_contract::source_observation_manifest_v1::{
            SourceObservationBindingV1, SourceObservationErrorV1, SourceObservationIncludedV1,
        };
        use quanta_index_core::index::effort::{ReservationGuard, ResourceNeed};
        use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
        use std::io::Write as _;

        let manifest = SourceObservationManifestV1::seal_v1(
            SourceObservationBindingV1 {
                repository: "recovery-repo".into(),
                revision: "recovery-revision".into(),
                source_cut: [1; 32],
                git_head: None,
                git_index: None,
                policy: [2; 32],
                applied_ignore: [3; 32],
            },
            vec![SourceObservationIncludedV1 {
                path: "src/restore.rs".into(),
                language: "rust".into(),
                byte_len: 3,
                sha256: Sha256::digest(b"fn ").into(),
            }],
            vec![],
        )?;
        let bytes = manifest.encode_v1()?;
        let length = u64::try_from(bytes.len())?;
        let binding = manifest.binding_v1();
        let expected = SourceObservationExpectedV1 {
            digest: manifest.digest_v1(),
            repository: &binding.repository,
            revision: &binding.revision,
            source_cut: binding.source_cut,
            policy: binding.policy,
        };
        let seal = |bytes: &[u8], seals: SealFlags| -> Result<File> {
            let mut file = File::from(memfd_create(
                "d02-independent-roster",
                MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
            )?);
            file.write_all(bytes)?;
            fcntl_add_seals(&file, seals)?;
            Ok(file)
        };
        let required = SealFlags::SEAL | SealFlags::SHRINK | SealFlags::GROW | SealFlags::WRITE;
        let fd6 = seal(&bytes, required)?;
        let roster = seal(&bytes, required)?;
        let need = ResourceNeed {
            cpu_units: 1,
            io_bytes: 1,
            memory_bytes: 64 * 1024,
            provider_units: 0,
        };
        let ledger = NativeResourceLedger::new(NativeResourcePlan {
            capacity: ResourceNeed {
                cpu_units: 4,
                io_bytes: 4,
                memory_bytes: 4 * need.memory_bytes,
                provider_units: 0,
            },
            control: need,
            interactive: need,
            core: need,
            enrichment: need,
        })?;
        let guard =
            ReservationGuard::try_acquire(ledger.scheduler(NativeResourceClass::Core), need)
                .ok_or_else(|| anyhow!("FD8 fixture reservation unavailable"))?;
        let scope = guard
            .memory_scope()
            .ok_or_else(|| anyhow!("FD8 fixture lacks a memory scope"))?;
        let funded = || {
            let mut budget = budget();
            budget.bind_memory_scope(Some(scope.clone()));
            budget
        };
        let open = |descriptor: &File, length, expected| {
            read_independent_full_roster_v1(&fd6, descriptor, length, expected, &mut funded())
        };

        let (verified, memory) = open(&roster, length, expected)?;
        assert_eq!(verified.as_manifest_v1(), &manifest);
        drop(verified);
        drop(memory);
        let alias = fd6.try_clone()?;
        for (file, length) in [
            (&alias, length),
            (&roster, length - 1),
            (&roster, length + 1),
        ] {
            let error = open(file, length, expected)
                .err()
                .expect("alias or length was accepted");
            assert!(
                error
                    .to_string()
                    .contains("distinct roster matching the FD6 length")
            );
        }
        for missing in [
            SealFlags::SEAL,
            SealFlags::SHRINK,
            SealFlags::GROW,
            SealFlags::WRITE,
        ] {
            let partial = seal(&bytes, required & !missing)?;
            let error = open(&partial, length, expected)
                .err()
                .expect("partial seals were accepted");
            assert!(
                error.to_string().contains("descriptor is not immutable"),
                "missing {missing:?}: {error:#}"
            );
        }

        use SourceObservationErrorV1::{DigestMismatch, ForeignCut, ForeignPolicy, ForeignScope};
        let mut changed = bytes.clone();
        changed[0] ^= 1;
        let foreign_roster = seal(&changed, required)?;
        for (file, authority, refusal) in [
            (&foreign_roster, expected, DigestMismatch),
            (
                &roster,
                SourceObservationExpectedV1 {
                    repository: "foreign-repo",
                    ..expected
                },
                ForeignScope,
            ),
            (
                &roster,
                SourceObservationExpectedV1 {
                    revision: "foreign-revision",
                    ..expected
                },
                ForeignScope,
            ),
            (
                &roster,
                SourceObservationExpectedV1 {
                    source_cut: [4; 32],
                    ..expected
                },
                ForeignCut,
            ),
            (
                &roster,
                SourceObservationExpectedV1 {
                    policy: [5; 32],
                    ..expected
                },
                ForeignPolicy,
            ),
        ] {
            let error = open(file, length, authority)
                .err()
                .expect("foreign roster was accepted");
            assert_eq!(
                error.downcast_ref::<SourceObservationErrorV1>(),
                Some(&refusal)
            );
        }
        let unfunded =
            read_independent_full_roster_v1(&fd6, &roster, length, expected, &mut budget())
                .err()
                .expect("unfunded roster was accepted");
        assert!(
            unfunded
                .to_string()
                .contains("roster requires admitted memory")
        );
        let mut constrained = funded();
        let occupied = constrained
            .reserve_memory(need.memory_bytes - 4095, MemoryLifetime::Temporary)?
            .ok_or_else(|| anyhow!("FD8 undersized reservation fixture was not funded"))?;
        let refused =
            read_independent_full_roster_v1(&fd6, &roster, length, expected, &mut constrained)
                .err()
                .expect("an undersized FD8 grant was accepted");
        assert_eq!(
            refused.downcast_ref::<quanta_index_core::index::IndexError>(),
            Some(&quanta_index_core::index::IndexError::ResourceLimited),
        );
        drop(occupied);
        assert!(
            funded()
                .reserve_memory(need.memory_bytes, MemoryLifetime::Temporary)?
                .is_some()
        );
        Ok(())
    }

    #[test]
    fn history_writer_fence_requires_same_held_private_original() -> Result<()> {
        let fixture = Fixture::new()?;
        let root = fixture.path.canonicalize()?;
        let (owner, path) = fixture.file(".history-source-writer.lock")?;
        let inherited = owner.try_clone()?;
        let mut budget = budget();
        assert!(require_original_history_writer_fence_v1(&inherited, &root, &mut budget).is_err());
        flock(&owner, FlockOperation::NonBlockingLockExclusive)?;
        let held = HeldHistoryWriterFenceV1::acquire(&inherited, &root, &mut budget)?;
        held.require_original_v1(&root, &mut budget)?;

        let alias = root.join("another-link");
        fs::hard_link(&path, &alias)?;
        assert!(require_original_history_writer_fence_v1(&inherited, &root, &mut budget).is_err());
        fs::remove_file(alias)?;

        fs::rename(&path, root.join("old-lock"))?;
        let (_replacement, _) = fixture.file(".history-source-writer.lock")?;
        assert!(require_original_history_writer_fence_v1(&inherited, &root, &mut budget).is_err());

        // Moving the original locked inode into a replacement directory does
        // not transfer authority to the replacement writer root.
        fs::remove_file(&path)?;
        fs::rename(root.join("old-lock"), &path)?;
        held.require_current_v1(&mut budget)?;
        let displaced = Fixture::new()?;
        let old_root = displaced.path.join("writer");
        fs::rename(&root, &old_root)?;
        fs::DirBuilder::new().mode(0o700).create(&root)?;
        fs::rename(old_root.join(".history-source-writer.lock"), &path)?;
        drop(require_original_history_writer_fence_v1(
            &inherited,
            &root,
            &mut budget,
        )?);
        assert!(held.require_current_v1(&mut budget).is_err());
        Ok(())
    }
    #[test]
    fn host_namespace_revalidates_original_state_root_lease() -> Result<()> {
        let fixture = Fixture::new()?;
        let host_root = fixture.path.canonicalize()?;
        let namespace = host_root
            .join("delivery-inbox-v2/namespaces-v3")
            .join("a".repeat(64));
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&namespace)?;
        let (file, _) = fixture.file("delivery-inbox-v3.lease")?;
        flock(&file, FlockOperation::NonBlockingLockExclusive)?;
        let mut host = wire::NativeCutoverEvidenceHostSealV1 {
            canonical_workspace_root: "/workspace".into(),
            host_instance: 1,
            host_generation: 1,
            watch_mode: wire::NativeCutoverHostWatchModeV1::Polling,
            custody_mode: wire::NativeCutoverHostCustodyModeV1::DurableInbox,
            namespace_root: namespace
                .to_str()
                .ok_or_else(|| anyhow!("namespace is not UTF-8"))?
                .into(),
            namespace_file: identity(&file)?,
        };
        require_original_host_namespace_lock_v1(&file, &host, &mut budget())?;

        let wrong_path = namespace.join("delivery-inbox-v3.lease");
        let wrong = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(wrong_path)?;
        flock(&wrong, FlockOperation::NonBlockingLockExclusive)?;
        host.namespace_file = identity(&wrong)?;
        ensure!(require_original_host_namespace_lock_v1(&wrong, &host, &mut budget()).is_err());
        host.namespace_root = host_root
            .join("other/namespaces-v3")
            .join("a".repeat(64))
            .to_str()
            .ok_or_else(|| anyhow!("namespace is not UTF-8"))?
            .into();
        host.namespace_file = identity(&file)?;
        ensure!(require_original_host_namespace_lock_v1(&file, &host, &mut budget()).is_err());
        Ok(())
    }
    #[test]
    fn original_exclusive_ofd_excludes_an_independent_shared_reader() -> Result<()> {
        let fixture = Fixture::new()?;
        let (file, path) = fixture.file("exclusive.lock")?;
        flock(&file, FlockOperation::NonBlockingLockExclusive)?;
        require_original_exclusive_lock_v1(&file, &path, identity(&file)?, &mut budget())?;
        let other = File::options().read(true).write(true).open(&path)?;
        ensure!(
            require_original_exclusive_lock_v1(&other, &path, identity(&file)?, &mut budget())
                .is_err(),
            "a different file description inherited another holder's authority"
        );
        let duplicate = file.try_clone()?;
        drop(file);
        require_original_exclusive_lock_v1(
            &duplicate,
            &path,
            identity(&duplicate)?,
            &mut budget(),
        )?;
        drop(duplicate);
        ensure!(
            require_original_exclusive_lock_v1(&other, &path, identity(&other)?, &mut budget())
                .is_err(),
            "an unlocked description gained authority during validation"
        );
        flock(&other, FlockOperation::NonBlockingLockShared)?;
        Ok(())
    }
    #[test]
    fn ordinary_shared_reader_cannot_be_upgraded_into_offline_authority() -> Result<()> {
        let fixture = Fixture::new()?;
        let (file, path) = fixture.file("shared.lock")?;
        flock(&file, FlockOperation::NonBlockingLockShared)?;
        let error =
            require_original_exclusive_lock_v1(&file, &path, identity(&file)?, &mut budget())
                .err()
                .ok_or_else(|| {
                    anyhow!("shared reader incorrectly admitted as offline exclusive")
                })?;
        let expected = if cfg!(target_os = "linux") {
            "no original exclusive flock"
        } else {
            "did not exclude another reader"
        };
        ensure!(error.to_string().contains(expected));
        Ok(())
    }
    #[test]
    fn replacing_lock_path_does_not_transfer_original_descriptor_custody() -> Result<()> {
        let fixture = Fixture::new()?;
        let (file, path) = fixture.file("original.lock")?;
        flock(&file, FlockOperation::NonBlockingLockExclusive)?;
        let expected = identity(&file)?;
        fs::rename(&path, fixture.path.join("retired.lock"))?;
        let (_replacement, _) = fixture.file("original.lock")?;
        ensure!(require_original_exclusive_lock_v1(&file, &path, expected, &mut budget()).is_err());
        Ok(())
    }
}
