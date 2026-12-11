//! Retain an approval input in the directory supplied by the installed Q owner.

use std::{
    fs::File,
    io::Write as _,
    os::unix::fs::{FileExt as _, MetadataExt as _},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use quanta_index_core::index::{Digest, IndexError, OperationKey, WorkBudget, WorkUsage};
use rustix::fs::{
    AtFlags, Mode, OFlags, RenameFlags, fchmod, open, openat, renameat_with, unlinkat,
};
use rustix::io::Errno;
use sha2::{Digest as _, Sha256};

use super::super::operation_key;
use super::{
    PreparedProductApprovalOriginV1, PrivateProductObservationV1, SqliteCatalog, lower_hex,
};

const FINAL_MODE: u32 = 0o640;
const TEMP_ATTEMPTS: usize = 32;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// A directory descriptor selected by installed Product composition. The
/// scope and owner UID must come from the verified operating approval grant.
pub struct PreparedProductApprovalOutboxV1 {
    directory: File,
    path: PathBuf,
    scope: Digest,
    owner_uid: u32,
}

impl PreparedProductApprovalOutboxV1 {
    /// Open the already provisioned path selected by the installed service.
    pub fn open_selected_directory_v1(
        path: PathBuf,
        scope: Digest,
        owner_uid: u32,
    ) -> Result<Self, IndexError> {
        let directory = open_output_directory(&path)?;
        Self::from_installed_directory_v1(directory, path, scope, owner_uid)
    }

    pub fn from_installed_directory_v1(
        directory: File,
        path: PathBuf,
        scope: Digest,
        owner_uid: u32,
    ) -> Result<Self, IndexError> {
        if scope.0 == [0; 32] || !path.is_absolute() || path == Path::new("/") {
            return Err(IndexError::FenceLost);
        }
        let outbox = Self {
            directory,
            path,
            scope,
            owner_uid,
        };
        outbox.require_directory()?;
        Ok(outbox)
    }

    fn require_directory(&self) -> Result<(), IndexError> {
        let current = self
            .directory
            .metadata()
            .map_err(|error| io_failure("inspect held Product outbox", error))?;
        let named = open_output_directory(&self.path)?
            .metadata()
            .map_err(|error| io_failure("inspect named Product outbox", error))?;
        if !current.is_dir()
            || current.uid() != self.owner_uid
            || current.mode() & 0o027 != 0
            || rustix::process::geteuid().as_raw() != self.owner_uid
            || current.dev() != named.dev()
            || current.ino() != named.ino()
        {
            return Err(IndexError::FenceLost);
        }
        Ok(())
    }

    // Name the original observation by its operation, independent of both
    // attempt and request-object identity.
    fn artifact_name(&self, operation: OperationKey) -> Result<String, IndexError> {
        let lookup: [u8; 32] = Sha256::digest(operation_key(operation)?).into();
        Ok(format!(
            "{}.{}.generation-materialized.json",
            lower_hex(&self.scope.0),
            lower_hex(&lookup),
        ))
    }

    fn retain_observation(
        &self,
        operation: OperationKey,
        bytes: &[u8],
        budget: &mut WorkBudget,
    ) -> Result<File, IndexError> {
        self.require_directory()?;
        budget.checkpoint()?;
        let name = self.artifact_name(operation)?;
        let retained = self.readback(&name, bytes, budget)?;
        // Charge for settling the directory entry before any path can promote
        // the stage. Cancellation during readback must not skip that sync.
        budget.charge(WorkUsage {
            writes: 1,
            ..WorkUsage::default()
        })?;
        let file = if let Some(file) = retained {
            self.sync_observation_directory()?;
            file
        } else {
            self.stage_and_promote(&name, bytes, budget)?;
            self.readback(&name, bytes, budget)?
                .ok_or(IndexError::DigestConflict)?
        };
        self.require_directory()?;
        Ok(file)
    }

    fn sync_observation_directory(&self) -> Result<(), IndexError> {
        self.directory
            .sync_all()
            .map_err(|error| io_failure("sync Product outbox directory", error))
    }

    fn readback(
        &self,
        name: &str,
        expected: &[u8],
        budget: &mut WorkBudget,
    ) -> Result<Option<File>, IndexError> {
        let expected_len = u64::try_from(expected.len())
            .map_err(|_conversion_error| IndexError::ResourceLimited)?;
        let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        budget.charge(WorkUsage {
            reads: 4,
            bytes: expected_len,
            ..WorkUsage::default()
        })?;
        let file = match openat(&self.directory, name, flags, Mode::empty()) {
            Ok(fd) => File::from(fd),
            Err(Errno::NOENT) => return Ok(None),
            Err(error) => return Err(io_failure("open original Product observation", error)),
        };
        let original = file
            .metadata()
            .map_err(|error| io_failure("inspect original Product observation", error))?;
        if !original.is_file()
            || original.uid() != self.owner_uid
            || original.mode() & 0o7777 != FINAL_MODE
            || original.nlink() != 1
            || original.len() != expected_len
        {
            return Err(IndexError::DigestConflict);
        }
        let mut buffer = [0; 8192];
        let mut offset = 0;
        for chunk in expected.chunks(buffer.len()) {
            budget.checkpoint()?;
            let observed = buffer
                .get_mut(..chunk.len())
                .ok_or(IndexError::ResourceLimited)?;
            file.read_exact_at(observed, offset)
                .map_err(|error| io_failure("read original Product observation", error))?;
            if observed.iter().ne(chunk) {
                return Err(IndexError::DigestConflict);
            }
            offset += u64::try_from(chunk.len()).map_err(|_| IndexError::ResourceLimited)?;
        }
        let after = file
            .metadata()
            .map_err(|error| io_failure("recheck original Product observation", error))?;
        let named = File::from(
            openat(&self.directory, name, flags, Mode::empty())
                .map_err(|error| io_failure("reopen Product observation name", error))?,
        )
        .metadata()
        .map_err(|error| io_failure("inspect reopened Product observation", error))?;
        if !same_version(&original, &after) || !same_version(&original, &named) {
            return Err(IndexError::DigestConflict);
        }
        Ok(Some(file))
    }

    fn stage_and_promote(
        &self,
        target: &str,
        bytes: &[u8],
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        let length =
            u64::try_from(bytes.len()).map_err(|_conversion_error| IndexError::ResourceLimited)?;
        budget.charge(WorkUsage {
            writes: 3,
            mutations: 2,
            bytes: length,
            ..WorkUsage::default()
        })?;
        let (staging, mut file) = self.create_staging()?;
        let result = (|| {
            for chunk in bytes.chunks(64 * 1024) {
                budget.checkpoint()?;
                file.write_all(chunk)
                    .map_err(|error| io_failure("write staged Product observation", error))?;
            }
            fchmod(&file, Mode::RUSR | Mode::WUSR | Mode::RGRP)
                .map_err(|error| io_failure("protect staged Product observation", error))?;
            file.sync_all()
                .map_err(|error| io_failure("sync staged Product observation", error))?;
            budget.checkpoint()?;
            self.require_directory()?;
            self.require_named_inode(&staging, &file)?;
            match renameat_with(
                &self.directory,
                staging.as_str(),
                &self.directory,
                target,
                RenameFlags::NOREPLACE,
            ) {
                Ok(()) => {
                    self.sync_observation_directory()?;
                    self.require_named_inode(target, &file)
                }
                Err(Errno::EXIST) => self.discard_staging(&staging, &file),
                Err(error) => Err(io_failure("promote Product observation", error)),
            }
        })();
        if let Err(primary) = result {
            return match self.discard_staging(&staging, &file) {
                Ok(()) => Err(primary),
                Err(cleanup) => Err(IndexError::Storage(format!(
                    "Product observation retention refused: {primary}; stage cleanup: {cleanup}"
                ))),
            };
        }
        Ok(())
    }

    fn create_staging(&self) -> Result<(String, File), IndexError> {
        for _ in 0..TEMP_ATTEMPTS {
            let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let name = format!(".runtime-catalog-product-{}-{sequence}", std::process::id());
            let flags =
                OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
            match openat(
                &self.directory,
                name.as_str(),
                flags,
                Mode::RUSR | Mode::WUSR,
            ) {
                Ok(fd) => return Ok((name, File::from(fd))),
                Err(Errno::EXIST) => {}
                Err(error) => return Err(io_failure("create staged Product observation", error)),
            }
        }
        Err(IndexError::Conflict)
    }

    fn require_named_inode(&self, name: &str, original: &File) -> Result<(), IndexError> {
        if self.named_inode_matches(name, original)? {
            return Ok(());
        }
        Err(IndexError::DigestConflict)
    }

    fn named_inode_matches(&self, name: &str, original: &File) -> Result<bool, IndexError> {
        let held = original
            .metadata()
            .map_err(|error| io_failure("inspect held Product file", error))?;
        let named = match openat(
            &self.directory,
            name,
            OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Ok(fd) => File::from(fd)
                .metadata()
                .map_err(|error| io_failure("inspect named Product file", error))?,
            Err(Errno::NOENT) => return Ok(false),
            Err(error) => return Err(io_failure("reopen named Product file", error)),
        };
        if !same_version(&held, &named) {
            return Err(IndexError::DigestConflict);
        }
        Ok(true)
    }

    fn discard_staging(&self, name: &str, original: &File) -> Result<(), IndexError> {
        if !self.named_inode_matches(name, original)? {
            return Ok(());
        }
        unlinkat(&self.directory, name, AtFlags::empty())
            .map_err(|error| io_failure("unlink Product stage", error))?;
        self.directory
            .sync_all()
            .map_err(|error| io_failure("sync Product stage cleanup", error))
    }
}

impl SqliteCatalog {
    /// Retain the exact first observation under the installed Product UID
    /// before asking the live Prepared owner for the operating approval. The
    /// decoded row stays charged while lending the verified read-only file to
    /// the same Prepared approval call.
    pub fn with_retained_prepared_product_approval_input_v1(
        &self,
        outbox: &PreparedProductApprovalOutboxV1,
        origin: PreparedProductApprovalOriginV1<'_>,
        budget: &mut WorkBudget,
        approve: impl FnOnce(
            &PrivateProductObservationV1,
            &File,
            &mut WorkBudget,
        ) -> Result<(), IndexError>,
    ) -> Result<(), IndexError> {
        if origin.install_scope != outbox.scope {
            return Err(IndexError::FenceLost);
        }
        outbox.require_directory()?;
        let (observed, input, input_memory) =
            self.prepare_approval_input_v1(origin, outbox.scope, budget)?;
        let retained = outbox.retain_observation(observed.row.attempt.operation, &input, budget)?;
        drop(input);
        drop(input_memory);
        approve(&observed.row, &retained, budget)
    }
}

fn open_output_directory(path: &Path) -> Result<File, IndexError> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut directory = File::from(
        open("/", flags, Mode::empty())
            .map_err(|error| io_failure("open Product outbox path root", error))?,
    );
    for component in path.components() {
        match component {
            Component::RootDir => {}
            Component::Normal(name) => {
                directory = File::from(
                    openat(&directory, name, flags, Mode::empty())
                        .map_err(|error| io_failure("reopen Product outbox path", error))?,
                );
            }
            _ => return Err(IndexError::FenceLost),
        }
    }
    Ok(directory)
}

fn same_version(left: &std::fs::Metadata, right: &std::fs::Metadata) -> bool {
    left.dev() == right.dev()
        && left.ino() == right.ino()
        && left.uid() == right.uid()
        && left.mode() == right.mode()
        && left.nlink() == right.nlink()
        && left.len() == right.len()
        && left.mtime() == right.mtime()
        && left.mtime_nsec() == right.mtime_nsec()
        && left.ctime() == right.ctime()
        && left.ctime_nsec() == right.ctime_nsec()
}

fn io_failure(operation: &str, error: impl std::fmt::Display) -> IndexError {
    IndexError::Storage(format!("{operation}: {error}"))
}

#[cfg(test)]
mod tests {
    use std::{
        error::Error,
        fs,
        os::unix::fs::PermissionsExt as _,
        time::{Duration, Instant},
    };

    use quanta_index_core::index::{ProducerId, StreamId, WorkLimits};

    use super::*;

    #[test]
    fn product_observation_name_binds_operation_even_with_a_shared_request()
    -> Result<(), Box<dyn Error>> {
        let directory = tempfile::tempdir()?;
        fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o700))?;
        let root = directory.path().canonicalize()?;
        let outbox = PreparedProductApprovalOutboxV1::from_installed_directory_v1(
            File::open(&root)?,
            root,
            Digest([31; 32]),
            rustix::process::geteuid().as_raw(),
        )?;
        let first = super::super::super::super::tests::operation(40, 42);
        let second = super::super::super::super::tests::operation(41, 42);
        assert_eq!(first.request, second.request);
        assert_ne!(
            outbox.artifact_name(first.key)?,
            outbox.artifact_name(second.key)?
        );
        // Shared with the installed approval reader's OperationKey fixture.
        let approval_operation = OperationKey {
            epoch: 5,
            producer: ProducerId([6; 16]),
            stream: StreamId([7; 16]),
            stream_epoch: 8,
            sequence: 9,
            ..first.key
        };
        assert_eq!(
            outbox.artifact_name(approval_operation)?,
            format!(
                "{}.a4a6c60f6bf87247b13f4418391d0680cc4ba129b705550db6b0e7a7db409e95.generation-materialized.json",
                "1f".repeat(32)
            ),
        );
        Ok(())
    }

    #[test]
    fn product_observation_reserves_directory_sync_before_promotion() -> Result<(), Box<dyn Error>>
    {
        let directory = tempfile::tempdir()?;
        fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o700))?;
        let root = directory.path().canonicalize()?;
        let outbox = PreparedProductApprovalOutboxV1::from_installed_directory_v1(
            File::open(&root)?,
            root.clone(),
            Digest([31; 32]),
            rustix::process::geteuid().as_raw(),
        )?;
        let operation = super::super::super::super::tests::operation(40, 42).key;
        let original = b"original Product observation";
        let budget = |writes| {
            WorkBudget::new(
                WorkLimits {
                    reads: 16,
                    writes,
                    bytes: 4096,
                    mutations: 2,
                },
                Instant::now() + Duration::from_secs(10),
            )
        };

        assert!(matches!(
            outbox.retain_observation(operation, original, &mut budget(3)),
            Err(IndexError::ResourceLimited)
        ));
        assert!(fs::read_dir(&root)?.next().is_none());

        let output = outbox.retain_observation(operation, original, &mut budget(4))?;
        let mut readback = [0; b"original Product observation".len()];
        output.read_exact_at(&mut readback, 0)?;
        assert_eq!(&readback, original);
        assert_eq!(
            output.metadata()?.ino(),
            fs::metadata(root.join(outbox.artifact_name(operation)?))?.ino()
        );
        let original_metadata = output.metadata()?;
        let reopened = outbox.retain_observation(operation, original, &mut budget(4))?;
        assert!(same_version(&original_metadata, &reopened.metadata()?));
        Ok(())
    }
}
