use std::fs::File;

use anyhow::{Context, Result, ensure};
use quanta_index_core::index::IndexError;
use quanta_index_searchd::app::runtime::StateRootLease;
use rustix::{
    fs::{AtFlags, FileType, Mode, OFlags, fstat, fsync, openat, statat},
    io::Errno,
};

use crate::publication_file_capacity::{InodeObservation, PublicationFileCapacity};

pub(super) const MARKER_NAME: &str = ".native-source-precommit-required-v1";
pub(super) const SEAL_MARKER_NAME: &str = ".native-source-precommit-seal-required-v1";

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum SourcePrecommitStartupPolicy {
    Unprotected,
    Prepared,
    Sealed,
}

pub(crate) fn require_policy(
    lease: &StateRootLease,
    configured: SourcePrecommitStartupPolicy,
) -> Result<()> {
    let directory = lease.borrow_root_directory_read_v1()?;
    let exists = |name| match statat(&directory, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(_) => Ok(true),
        Err(Errno::NOENT) => Ok(false),
        Err(error) => Err(error).context("read Native Source precommit root policy"),
    };
    if configured != SourcePrecommitStartupPolicy::Sealed && exists(SEAL_MARKER_NAME)? {
        return Err(IndexError::SnapshotUnavailable)
            .context("protected Native Source root requires its precommit seal writer");
    }
    if configured == SourcePrecommitStartupPolicy::Unprotected && exists(MARKER_NAME)? {
        return Err(IndexError::SnapshotUnavailable)
            .context("protected Native Source root requires its precommit provider");
    }
    directory.require_current_v1()?;
    Ok(())
}

/// Record the one-way root policy while the verified StateRoot lease is held.
/// A protected writer cannot enter the Catalog until its policy is durable.
pub(super) fn persist(
    lease: &StateRootLease,
    physical: &PublicationFileCapacity,
    configured: SourcePrecommitStartupPolicy,
) -> Result<()> {
    match configured {
        SourcePrecommitStartupPolicy::Unprotected => Ok(()),
        SourcePrecommitStartupPolicy::Prepared => persist_marker(lease, physical, MARKER_NAME),
        SourcePrecommitStartupPolicy::Sealed => {
            persist_marker(lease, physical, SEAL_MARKER_NAME)?;
            persist_marker(lease, physical, MARKER_NAME)
        }
    }
}

fn persist_marker(
    lease: &StateRootLease,
    physical: &PublicationFileCapacity,
    name: &str,
) -> Result<()> {
    let directory = lease.borrow_root_directory_read_v1()?;
    let read_flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
    match openat(&directory, name, read_flags, Mode::empty()) {
        Ok(file) => {
            let marker = fstat(&file)?;
            let named = statat(&directory, name, AtFlags::SYMLINK_NOFOLLOW)?;
            ensure!(
                FileType::from_raw_mode(marker.st_mode) == FileType::RegularFile
                    && marker.st_mode & 0o7777 == 0o600
                    && marker.st_uid == fstat(&directory)?.st_uid
                    && marker.st_nlink == 1
                    && marker.st_size == 0
                    && (marker.st_dev, marker.st_ino) == (named.st_dev, named.st_ino),
                "invalid Native Source precommit root policy"
            );
            fsync(&file)?;
        }
        Err(Errno::NOENT) => {
            let path = lease.state_root_identity_v1().join(name);
            let mut ticket = physical.begin_native_create(&path)?;
            directory.require_current_v1()?;
            ticket.creation_started()?;
            let file = File::from(openat(
                &directory,
                name,
                OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::RUSR | Mode::WUSR,
            )?);
            let written = (|| -> Result<()> {
                ticket.observe_native_fd(InodeObservation::from_file(&file)?)?;
                file.sync_all()?;
                let _retained =
                    ticket.settle_after_native_sync(InodeObservation::from_file(&file)?, None)?;
                Ok(())
            })();
            let observed = InodeObservation::from_file(&file);
            if let Err(error) = crate::owned_fd_close::close_owned_file(file) {
                physical.mark_close_unwitnessed();
                return Err(error).context("close Native Source precommit root policy");
            }
            match written {
                Ok(()) => ticket.confirmed_native_fd_retired()?,
                Err(error) => {
                    if let Ok(observed) = observed {
                        ticket.confirmed_unsynced_native_fd_retired(observed)?;
                    } else {
                        physical.mark_close_unwitnessed();
                    }
                    return Err(error);
                }
            }
        }
        Err(error) => return Err(error).context("open Native Source precommit root policy"),
    }
    fsync(&directory).context("sync Native Source precommit root policy")?;
    directory.require_current_v1()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt as _};

    use quanta_index_core::RequestBudgetV1;

    use super::{
        IndexError, PublicationFileCapacity, Result,
        SourcePrecommitStartupPolicy::{Prepared, Sealed, Unprotected},
        StateRootLease, persist, require_policy,
    };
    use crate::publication_inventory::{PublicationBootInventoryLimits, seed_publication_capacity};

    #[test]
    fn sealed_source_startup_policy_survives_restart_before_first_publication() -> Result<()> {
        let parent = tempfile::tempdir()?;
        let root = parent.path().join("state");
        fs::create_dir(&root)?;
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
        {
            let lease = StateRootLease::acquire(&root)?;
            let capacity = seed_publication_capacity(
                &lease,
                lease.state_root_identity_v1(),
                PublicationBootInventoryLimits {
                    max_bytes: 1024 * 1024,
                    max_files: 16,
                    max_pending: 16,
                    max_entries: 32,
                    max_depth: 8,
                    max_pending_frames: 16,
                },
                &[],
                &RequestBudgetV1::unbounded(),
            )?;
            let physical = PublicationFileCapacity::new(lease.clone(), capacity, 16, 64, 256)?;
            require_policy(&lease, Unprotected)?;
            persist(&lease, &physical, Prepared)?;
            require_policy(&lease, Prepared)?;
            assert!(require_policy(&lease, Unprotected).is_err());
            require_policy(&lease, Sealed)?;
            persist(&lease, &physical, Sealed)?;
        }

        assert!(!root.join("catalog").try_exists()?);
        let lease = StateRootLease::acquire_existing(&root)?;
        require_policy(&lease, Sealed)?;
        for policy in [Prepared, Unprotected] {
            let refusal = require_policy(&lease, policy).expect_err("seal policy downgraded");
            assert_eq!(
                refusal.downcast_ref::<IndexError>(),
                Some(&IndexError::SnapshotUnavailable)
            );
        }
        Ok(())
    }
}
