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

pub(crate) fn require_provider(lease: &StateRootLease, installed: bool) -> Result<()> {
    let directory = lease.borrow_root_directory_read_v1()?;
    match statat(&directory, MARKER_NAME, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(_) if !installed => {
            return Err(IndexError::SnapshotUnavailable)
                .context("protected Native Source root requires its precommit provider");
        }
        Ok(_) | Err(Errno::NOENT) => {}
        Err(error) => return Err(error).context("read Native Source precommit root policy"),
    }
    directory.require_current_v1()?;
    Ok(())
}

/// Record the one-way root policy while the verified StateRoot lease is held.
/// A protected writer cannot enter the Catalog until both fsyncs have returned.
pub(super) fn persist(lease: &StateRootLease, physical: &PublicationFileCapacity) -> Result<()> {
    let directory = lease.borrow_root_directory_read_v1()?;
    let read_flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
    match openat(&directory, MARKER_NAME, read_flags, Mode::empty()) {
        Ok(file) => {
            let marker = fstat(&file)?;
            let named = statat(&directory, MARKER_NAME, AtFlags::SYMLINK_NOFOLLOW)?;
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
            let path = lease.state_root_identity_v1().join(MARKER_NAME);
            let mut ticket = physical.begin_native_create(&path)?;
            directory.require_current_v1()?;
            ticket.creation_started()?;
            let file = File::from(openat(
                &directory,
                MARKER_NAME,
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
