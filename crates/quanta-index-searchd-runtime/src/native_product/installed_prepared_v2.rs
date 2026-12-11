//! Linux deployment's independent read-side of the Original custody ledger.

mod protected_text;

use std::{
    alloc::Layout,
    fs::{File, Metadata},
    io::Read,
    os::{
        fd::{AsFd, RawFd},
        unix::fs::MetadataExt,
    },
    path::{Component, Path},
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, ensure};
use quanta_index_contract::native_prepared_custody_v2::{
    MAX_ORIGINAL_APPROVAL_RESERVATION_BYTES_V1, MAX_PREPARED_CUSTODY_RECORD_BYTES_V2,
    MAX_PROTECTED_STRUCTURAL_GRANT_BYTES_V1, NativePreparedCustodyInstallationV2,
    NativePreparedCustodyRecordV2, NativePreparedCustodyRoleV2, NativeProtectedStructuralGrantV1,
    PREPARED_CUSTODY_INSTALLATION_FILE_V2, native_prepared_custody_record_name_v2,
    native_protected_structural_grant_name_v1, native_protected_structural_observation_name_v1,
    original_approval_operation_locator_v1, original_approval_reservation_name_v1,
};
use quanta_index_contract::source_observation_manifest_v1::{
    MAX_WIRE_BYTES_V1, SourceObservationExpectedV1, SourceObservationManifestV1,
    VerifiedSourceObservationManifestV1,
};
use quanta_index_core::index::{
    Digest, IndexError, MemoryLease, MemoryLifetime, WorkBudget, WorkUsage,
};
use quanta_index_ipc::KernelConnectedPeerProcessLeaseV1;
use rustix::fs::{Mode, OFlags, ResolveFlags, open, openat, openat2};
use sha2::{Digest as _, Sha256};

use crate::native_resources::NativeResourceLedger;

use super::{
    NativeCommandModeV1, NativePreparedSourceLaunch, NativeStateCommandV1, ValidatedConfig,
    precommit_admission::NativePreparedSourceIdentityV1,
    precommit_custody::{
        NativePreparedSourceCustodyFileIdentityV1, NativePreparedSourceCustodyFilesV1,
    },
    precommit_inherited::{
        NativeInstalledProtectedStructuralReadV2, NativePreparedSourceCustodyAuthorityV2,
    },
};

struct InstalledOriginalCustodyV2 {
    registry: File,
    registry_owner: u32,
    mount_root: File,
    installation: NativePreparedCustodyInstallationV2,
    source_peer: KernelConnectedPeerProcessLeaseV1,
    _installation_memory: MemoryLease,
}

pub(super) fn read_launcher_installation(
    command: &NativeStateCommandV1,
    config: &ValidatedConfig,
    explicit_source_precommit: bool,
) -> Result<Option<NativePreparedSourceLaunch>> {
    let fds = [
        std::env::var_os("QUANTA_NATIVE_SOURCE_PREPARED_FD_V2"),
        std::env::var_os("QUANTA_NATIVE_SOURCE_PEER_WITNESS_FD_V2"),
        std::env::var_os("QUANTA_NATIVE_SOURCE_CUSTODY_DIRECTORY_FD_V2"),
    ];
    let scope = std::env::var_os("QUANTA_NATIVE_SOURCE_PRECOMMIT_INSTALL_SCOPE_V2");
    let installation_sha256 =
        std::env::var_os("QUANTA_NATIVE_SOURCE_CUSTODY_INSTALLATION_SHA256_V2");
    if fds.iter().all(Option::is_none) && scope.is_none() && installation_sha256.is_none() {
        return Ok(None);
    }
    ensure!(
        !explicit_source_precommit,
        "Original custody requires a single installation supplier"
    );
    ensure!(
        command.mode == NativeCommandModeV1::Serve
            && command.identity.is_some()
            && config.source_precommit_required
            && config.source_precommit_seal_required
            && config.prepared_product_approval_outbox.is_some(),
        "Original custody V2 requires the selected sealed serve configuration"
    );
    ensure!(
        std::env::var_os("QUANTA_NATIVE_SOURCE_PRECOMMIT_PROVIDER_FD_V1").is_none()
            && std::env::var_os("QUANTA_NATIVE_SOURCE_PRECOMMIT_INSTALL_SCOPE_V1").is_none(),
        "Original custody V2 cannot use inherited V1 inputs"
    );
    let selected_config = command
        .config_digest
        .context("missing selected Q configuration digest")?;
    let scope = scope
        .as_deref()
        .and_then(std::ffi::OsStr::to_str)
        .filter(|scope| scope.len() <= 512)
        .context("missing or malformed Original custody installation scope")?;
    let scope: Digest =
        serde_json::from_str(scope).context("decode Original custody installation scope")?;
    ensure!(
        scope.0 != [0; 32],
        "Original custody installation scope is zero"
    );
    let installation_sha256 = installation_sha256
        .as_deref()
        .and_then(std::ffi::OsStr::to_str)
        .filter(|value| {
            value.len() == 64
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        })
        .context("missing or malformed Original custody installation digest")?;
    let parse_fd = |fd: Option<std::ffi::OsString>| {
        fd.as_deref()
            .and_then(std::ffi::OsStr::to_str)
            .and_then(|raw| raw.parse::<RawFd>().ok())
            .filter(|raw| *raw > 2)
            .context("missing or malformed Original custody descriptor")
    };
    let [prepared, witness, registry] = fds;
    let prepared = parse_fd(prepared)?;
    let witness = parse_fd(witness)?;
    let registry = parse_fd(registry)?;
    ensure!(
        prepared != witness && prepared != registry && witness != registry,
        "Original custody descriptors must be distinct"
    );
    let registry =
        quanta_explicit_fd_process::try_duplicate_inherited_read_only_directory_v1(registry)?;
    let directory = registry.metadata()?;
    ensure!(
        directory.mode() & 0o027 == 0 && directory.nlink() != 0,
        "Original custody directory is not owner-controlled"
    );

    // Check the selected installation before importing either stream or
    // opening the Product outbox. Reserve the peer capture's boot memory.
    let ledger = NativeResourceLedger::with_maintenance(config.resources.execution, false, false)?;
    let reservation = ledger.reserve_core_without_provider()?;
    let memory = reservation
        .memory_scope()
        .context("missing Original custody boot memory")?;
    let mut budget = WorkBudget::new(config.limits, Instant::now() + Duration::from_secs(5));
    budget.bind_memory_scope(Some(memory.clone()));
    let (installation, header_memory): (NativePreparedCustodyInstallationV2, _) = read_original(
        &registry,
        directory.uid(),
        (
            PREPARED_CUSTODY_INSTALLATION_FILE_V2,
            MAX_PREPARED_CUSTODY_RECORD_BYTES_V2,
        ),
        &mut budget,
        |bytes, _| {
            if format!("{:x}", Sha256::digest(bytes)) != installation_sha256 {
                return Err(IndexError::FenceLost);
            }
            serde_json::from_slice(bytes).map_err(|_| IndexError::FenceLost)
        },
    )?;
    drop(header_memory);
    ensure!(
        installation.q_config_sha256 == selected_config && installation.installation_scope == scope,
        "Original custody installation differs from the selected Q config and scope"
    );
    ensure!(
        directory.uid() == installation.source_peer_uid,
        "Original custody directory owner differs from the approved Source producer"
    );
    let witness = quanta_explicit_fd_process::try_duplicate_inherited_unix_stream_v1(witness)?;
    let stream = quanta_explicit_fd_process::try_duplicate_inherited_unix_stream_v1(prepared)?;
    let witness_info = rustix::fs::fstat(&witness)?;
    let prepared_info = rustix::fs::fstat(&stream)?;
    ensure!(
        (witness_info.st_dev, witness_info.st_ino) != (prepared_info.st_dev, prepared_info.st_ino),
        "Original peer witness aliases the Prepared stream"
    );
    let source_peer = quanta_index_ipc::capture_peer_process_on_connected_stream_v1(
        &witness,
        budget.request(),
        &memory,
    )?
    .share_lease_v1();
    ensure!(
        source_peer.credentials_v1().uid == installation.source_peer_uid,
        "Original Source peer UID differs from the installation"
    );
    source_peer.with_live_executable_v1(|image| -> Result<()> {
        let image = rustix::fs::fstat(image)?;
        ensure!(
            (image.st_dev, image.st_ino)
                == (
                    installation.source_executable_device,
                    installation.source_executable_inode
                ),
            "Original Source peer executable differs from the installation"
        );
        Ok(())
    })??;
    source_peer.validate_connected_stream_v1(&stream)?;
    let mount_root = File::from(open(
        "/",
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::DIRECTORY,
        Mode::empty(),
    )?);
    let layout =
        MemoryLease::shared_allocation_backing_layout(Layout::new::<InstalledOriginalCustodyV2>())?;
    let installation_memory =
        memory.reserve(u64::try_from(layout.size())?, MemoryLifetime::Retained)?;
    Ok(Some(NativePreparedSourceLaunch::SealedV2 {
        stream,
        installation_scope: scope,
        original: Arc::new(InstalledOriginalCustodyV2 {
            registry,
            registry_owner: directory.uid(),
            mount_root,
            installation,
            source_peer,
            _installation_memory: installation_memory,
        }),
    }))
}

fn require_original_registry(registry: &File, owner: u32) -> Result<(), IndexError> {
    let directory = registry.metadata().map_err(|_| IndexError::FenceLost)?;
    if directory.uid() != owner || directory.mode() & 0o027 != 0 || directory.nlink() == 0 {
        return Err(IndexError::FenceLost);
    }
    Ok(())
}

fn read_original<T>(
    registry: &File,
    owner: u32,
    (name, maximum): (&str, usize),
    budget: &mut WorkBudget,
    read: impl FnOnce(&[u8], &mut WorkBudget) -> Result<T, IndexError>,
) -> Result<(T, MemoryLease), IndexError> {
    budget.charge(WorkUsage {
        reads: 7,
        ..WorkUsage::default()
    })?;
    require_original_registry(registry, owner)?;
    let reopen = || {
        openat(
            registry,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
        )
        .map(File::from)
    };
    let mut file = reopen().map_err(|error| {
        if error == rustix::io::Errno::NOENT {
            IndexError::SnapshotUnavailable
        } else {
            IndexError::FenceLost
        }
    })?;
    let metadata = file.metadata().map_err(|_| IndexError::FenceLost)?;
    let length = usize::try_from(metadata.len()).map_err(|_| IndexError::ResourceLimited)?;
    if !metadata.is_file()
        || metadata.uid() != owner
        || metadata.mode() & 0o037 != 0
        || metadata.nlink() == 0
        || length == 0
        || length > maximum
    {
        return Err(IndexError::FenceLost);
    }
    let memory = budget
        .reserve_memory(
            u64::try_from(length * 3 + std::mem::size_of::<T>())
                .map_err(|_| IndexError::ResourceLimited)?,
            MemoryLifetime::Temporary,
        )?
        .ok_or(IndexError::ResourceLimited)?;
    budget.charge(WorkUsage {
        bytes: metadata.len(),
        ..WorkUsage::default()
    })?;
    let mut bytes = vec![0; length];
    file.read_exact(&mut bytes)
        .map_err(|_| IndexError::FenceLost)?;
    let mut extra = [0_u8; 1];
    if file.read(&mut extra).map_err(|_| IndexError::FenceLost)? != 0 {
        return Err(IndexError::FenceLost);
    }
    // Recheck the opened and named file after every dependent read.
    let data = read(&bytes, budget)?;
    let confirmed = file.metadata().map_err(|_| IndexError::FenceLost)?;
    let named = reopen()
        .map_err(|_| IndexError::FenceLost)?
        .metadata()
        .map_err(|_| IndexError::FenceLost)?;
    let identity = |metadata: &Metadata| {
        (
            metadata.dev(),
            metadata.ino(),
            metadata.uid(),
            metadata.mode(),
            metadata.len(),
            metadata.mtime(),
            metadata.mtime_nsec(),
            metadata.ctime(),
            metadata.ctime_nsec(),
        )
    };
    if identity(&confirmed) != identity(&metadata) || identity(&named) != identity(&metadata) {
        return Err(IndexError::FenceLost);
    }
    require_original_registry(registry, owner)?;
    budget.checkpoint()?;
    Ok((data, memory))
}

impl InstalledOriginalCustodyV2 {
    fn with_original_record<T>(
        &self,
        scope: Digest,
        binding: &NativePreparedSourceIdentityV1,
        budget: &mut WorkBudget,
        read: impl FnOnce(&NativePreparedCustodyRecordV2, &mut WorkBudget) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        if self.installation.installation_scope != scope {
            return Err(IndexError::FenceLost);
        }
        let candidate = binding.candidate;
        let ((_, value), _memory) = read_original(
            &self.registry,
            self.registry_owner,
            (
                &native_prepared_custody_record_name_v2(candidate.attempt),
                MAX_PREPARED_CUSTODY_RECORD_BYTES_V2,
            ),
            budget,
            |bytes, budget| {
                let record: NativePreparedCustodyRecordV2 =
                    serde_json::from_slice(bytes).map_err(|_| IndexError::FenceLost)?;
                if record.installation_scope != scope
                    || record.attempt != candidate.attempt
                    || record.immutable_request != candidate.immutable_request
                    || record.prior_view != candidate.prior_view
                    || record.next_view != candidate.next_view
                    || record.input_context_digest != candidate.input_context_digest
                    || record.claim != binding.claim
                    || record.writer_pointer != binding.writer_pointer
                    || record.staged_snapshot != binding.staged_snapshot
                    || record.approval_reservation_sha256.0 == [0; 32]
                {
                    return Err(IndexError::FenceLost);
                }
                let value = read(&record, budget)?;
                Ok((record, value))
            },
        )?;
        Ok(value)
    }

    fn open_role(
        &self,
        original: &NativePreparedCustodyRoleV2,
        directory: bool,
        budget: &mut WorkBudget,
    ) -> Result<(File, NativePreparedSourceCustodyFileIdentityV1), IndexError> {
        let relative = Path::new(&original.path)
            .strip_prefix("/")
            .map_err(|_| IndexError::FenceLost)?;
        if relative.as_os_str().is_empty()
            || !relative
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
        {
            return Err(IndexError::FenceLost);
        }
        budget.charge(WorkUsage {
            reads: 2,
            ..WorkUsage::default()
        })?;
        let file = File::from(
            openat2(
                &self.mount_root,
                relative,
                OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK,
                Mode::empty(),
                ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS,
            )
            .map_err(|_| IndexError::FenceLost)?,
        );
        let metadata = file.metadata().map_err(|_| IndexError::FenceLost)?;
        if (directory && !metadata.is_dir())
            || (!directory && !metadata.is_file())
            || metadata.nlink() == 0
            || (metadata.dev(), metadata.ino(), metadata.uid())
                != (original.device, original.inode, original.owner_uid)
        {
            return Err(IndexError::FenceLost);
        }
        Ok((
            file,
            NativePreparedSourceCustodyFileIdentityV1 {
                device: original.device,
                inode: original.inode,
                owner_uid: original.owner_uid,
            },
        ))
    }

    fn open_source_roles(
        &self,
        record: &NativePreparedCustodyRecordV2,
        budget: &mut WorkBudget,
    ) -> Result<
        NativePreparedSourceCustodyFilesV1<NativePreparedSourceCustodyFileIdentityV1>,
        IndexError,
    > {
        let (_lifecycle_fd, lifecycle) = self.open_role(&record.lifecycle, false, budget)?;
        let (_current_fd, current) = self.open_role(&record.current, false, budget)?;
        let (snapshot_fd, btrfs_snapshot) = self.open_role(&record.btrfs_snapshot, true, budget)?;
        let (_objects_fd, source_cas_objects) =
            self.open_role(&record.source_cas_objects, true, budget)?;
        budget.charge(WorkUsage {
            reads: 2,
            ..WorkUsage::default()
        })?;
        let actual =
            quanta_explicit_fd_process::read_linux_btrfs_snapshot_identity_v1(snapshot_fd.as_fd())
                .map_err(|_| IndexError::FenceLost)?;
        if actual != record.snapshot_identity.retention_wire_v2() {
            return Err(IndexError::FenceLost);
        }
        Ok(NativePreparedSourceCustodyFilesV1 {
            lifecycle,
            current,
            btrfs_snapshot,
            source_cas_objects,
        })
    }

    fn read_approval_reservation(
        &self,
        record: &NativePreparedCustodyRecordV2,
        budget: &mut WorkBudget,
    ) -> Result<Digest, IndexError> {
        let operation = original_approval_operation_locator_v1(record.attempt.operation);
        let name = original_approval_reservation_name_v1(&record.installation_scope.0, &operation);
        let (observed, _reservation_memory) = read_original(
            &self.registry,
            self.registry_owner,
            (&name, MAX_ORIGINAL_APPROVAL_RESERVATION_BYTES_V1),
            budget,
            |bytes, _| Ok(Digest(Sha256::digest(bytes).into())),
        )?;
        if observed != record.approval_reservation_sha256 {
            return Err(IndexError::FenceLost);
        }
        Ok(observed)
    }

    fn with_selected_installation_read_v2<T>(
        &self,
        config: Digest,
        scope: Digest,
        budget: &mut WorkBudget,
        read: impl FnOnce(&mut WorkBudget) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        // One live-process probe and two image observations. Each image
        // observation opens /proc/<pid>/exe, probes liveness and checks both
        // descriptor identities and their read-only/CLOEXEC flags.
        budget.charge(WorkUsage {
            reads: 21,
            ..WorkUsage::default()
        })?;
        let peer = self.require_selected_installation_peer_v2(config, scope)?;
        let value = peer
            .with_live_executable_v1(|_| read(budget))
            .map_err(|_| IndexError::FenceLost)??;
        budget.checkpoint()?;
        Ok(value)
    }
}

impl NativePreparedSourceCustodyAuthorityV2 for InstalledOriginalCustodyV2 {
    fn authorize_protected_text_v2(
        &self,
        request: super::precommit_inherited::NativeInstalledProtectedTextReadV2<'_>,
        budget: &mut WorkBudget,
    ) -> Result<(
        quanta_index_contract::source_observation_manifest_v1::VerifiedSourceObservationManifestV1,
        MemoryLease,
    ), IndexError>{
        self.with_selected_installation_read_v2(
            request.config_digest,
            request.installation_scope,
            budget,
            |budget| {
                protected_text::read_authorized(
                    &self.registry,
                    self.registry_owner,
                    &request,
                    budget,
                )
            },
        )
    }

    fn authorize_protected_structural_v2(
        &self,
        request: NativeInstalledProtectedStructuralReadV2<'_>,
        budget: &mut WorkBudget,
    ) -> Result<(VerifiedSourceObservationManifestV1, MemoryLease), IndexError> {
        self.with_selected_installation_read_v2(
            request.config_digest,
            request.installation_scope,
            budget,
            |budget| {
                let repository = &request.scope.scope.repository;
                let revision = &request.scope.scope.revision;
                let source_view = request.scope.source_view;
                let source_cut = request
                    .selected
                    .source
                    .input_context_digest()
                    .map_err(|_| IndexError::DigestConflict)?;
                let name = native_protected_structural_grant_name_v1(
                    request.uid,
                    source_view,
                    repository,
                    revision,
                )
                .map_err(|_| IndexError::DigestConflict)?;
                let (verified, _grant_memory) = read_original(
                    &self.registry,
                    self.registry_owner,
                    (&name, MAX_PROTECTED_STRUCTURAL_GRANT_BYTES_V1),
                    budget,
                    |bytes, budget| {
                        let grant: NativeProtectedStructuralGrantV1 =
                            serde_json::from_slice(bytes).map_err(|_| IndexError::FenceLost)?;
                        if grant.q_config_sha256 != request.config_digest
                            || grant.installation_scope != request.installation_scope
                            || grant.query_uid != request.uid
                            || grant.source_view != source_view
                            || &grant.repository != repository
                            || &grant.revision != revision
                            || grant.source_cut != source_cut
                            || grant.observation_digest.0 == [0; 32]
                            || grant.observation_policy.0 == [0; 32]
                        {
                            return Err(IndexError::FenceLost);
                        }
                        let name = native_protected_structural_observation_name_v1(
                            grant.observation_digest,
                        );
                        let (verified, _read_memory) = read_original(
                            &self.registry,
                            self.registry_owner,
                            (&name, MAX_WIRE_BYTES_V1),
                            budget,
                            |bytes, budget| {
                                let length = u64::try_from(bytes.len())
                                    .map_err(|_| IndexError::ResourceLimited)?;
                                let backing = length
                                    .checked_mul(8)
                                    .and_then(|bytes| bytes.checked_add(4096))
                                    .ok_or(IndexError::ResourceLimited)?;
                                let memory = budget
                                    .reserve_memory(backing, MemoryLifetime::Temporary)?
                                    .ok_or(IndexError::ResourceLimited)?;
                                budget.charge(WorkUsage {
                                    bytes: length,
                                    ..WorkUsage::default()
                                })?;
                                let observation = SourceObservationManifestV1::reopen_v1(
                                    bytes,
                                    SourceObservationExpectedV1 {
                                        digest: grant.observation_digest.0,
                                        repository: repository.as_str(),
                                        revision: revision.as_str(),
                                        source_cut: source_cut.0,
                                        policy: grant.observation_policy.0,
                                    },
                                )
                                .map_err(|_| IndexError::FenceLost)?;
                                Ok((observation, memory))
                            },
                        )?;
                        Ok(verified)
                    },
                )?;
                Ok(verified)
            },
        )
    }

    fn require_selected_installation_peer_v2(
        &self,
        config: Digest,
        scope: Digest,
    ) -> Result<KernelConnectedPeerProcessLeaseV1, IndexError> {
        if config != self.installation.q_config_sha256
            || scope != self.installation.installation_scope
        {
            return Err(IndexError::FenceLost);
        }
        self.source_peer
            .ensure_live_v1()
            .map_err(|_| IndexError::FenceLost)?;
        Ok(self.source_peer.clone())
    }

    fn expected_source_locks_v2(
        &self,
        scope: Digest,
        binding: &NativePreparedSourceIdentityV1,
        budget: &mut WorkBudget,
    ) -> Result<
        NativePreparedSourceCustodyFilesV1<NativePreparedSourceCustodyFileIdentityV1>,
        IndexError,
    > {
        self.with_original_record(scope, binding, budget, |record, budget| {
            self.open_source_roles(record, budget)
        })
    }

    fn expected_product_approval_reservation_sha256_v2(
        &self,
        scope: Digest,
        binding: &NativePreparedSourceIdentityV1,
        budget: &mut WorkBudget,
    ) -> Result<Digest, IndexError> {
        self.with_original_record(scope, binding, budget, |record, budget| {
            self.read_approval_reservation(record, budget)
        })
    }

    fn require_publication_custody_v2(
        &self,
        scope: Digest,
        binding: &NativePreparedSourceIdentityV1,
        reservation_sha256: Digest,
        budget: &mut WorkBudget,
    ) -> Result<
        NativePreparedSourceCustodyFilesV1<NativePreparedSourceCustodyFileIdentityV1>,
        IndexError,
    > {
        self.with_original_record(scope, binding, budget, |record, budget| {
            let roles = self.open_source_roles(record, budget)?;
            if self.read_approval_reservation(record, budget)? != reservation_sha256 {
                return Err(IndexError::FenceLost);
            }
            Ok(roles)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt};

    use quanta_index_core::index::{MemoryLeaseOwner, MemoryScope, MemoryScopePort, WorkLimits};

    use super::*;

    struct FixtureMemory;

    impl MemoryLeaseOwner for FixtureMemory {
        fn release(&self, _bytes: u64) {}
    }

    impl MemoryScopePort for FixtureMemory {
        fn reserve(
            &self,
            bytes: u64,
            _lifetime: MemoryLifetime,
        ) -> Result<MemoryLease, IndexError> {
            Ok(MemoryLease::new(bytes, Arc::new(Self)))
        }
    }

    #[test]
    fn original_custody_rejects_record_replaced_during_dependent_reads() -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o700))?;
        let registry = File::open(directory.path())?;
        let owner = registry.metadata()?.uid();
        let original = directory.path().join("original.json");
        let replacement = directory.path().join("replacement.json");
        for (path, bytes) in [(&original, b"first"), (&replacement, b"later")] {
            fs::write(path, bytes)?;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        }
        let mut budget = WorkBudget::new(
            WorkLimits {
                reads: 32,
                writes: 0,
                bytes: 1024,
                mutations: 0,
            },
            Instant::now() + Duration::from_secs(5),
        );
        budget.bind_memory_scope(Some(MemoryScope::new(Arc::new(FixtureMemory))));
        let stable = read_original(
            &registry,
            owner,
            ("original.json", 64),
            &mut budget,
            |bytes, _| Ok(Sha256::digest(bytes)),
        )?;
        assert_eq!(stable.0, Sha256::digest(b"first"));
        let changed = read_original(
            &registry,
            owner,
            ("original.json", 64),
            &mut budget,
            |bytes, _| {
                assert_eq!(bytes, b"first");
                fs::rename(&replacement, &original)
                    .map_err(|error| IndexError::Storage(error.to_string()))?;
                Ok(())
            },
        );
        assert!(matches!(changed, Err(IndexError::FenceLost)));
        assert_eq!(fs::read(&original)?, b"later");

        let shared_registry = read_original(
            &registry,
            owner,
            ("original.json", 64),
            &mut budget,
            |bytes, _| {
                assert_eq!(bytes, b"later");
                fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o720))
                    .map_err(|error| IndexError::Storage(error.to_string()))?;
                Ok(())
            },
        );
        assert!(matches!(shared_registry, Err(IndexError::FenceLost)));
        assert_eq!(registry.metadata()?.mode() & 0o777, 0o720);
        assert_eq!(fs::read(&original)?, b"later");
        Ok(())
    }
}
