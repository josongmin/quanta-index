//! Local custody of the Source locks furnished by sealed Prepared admission.

#[cfg(target_os = "linux")]
use std::fs::File;

use quanta_index_core::index::{IndexError, WorkBudget};

use super::precommit_admission::NativePreparedSourceIdentityV1;

/// Physical identities and descriptors are supplied in the same role order.
#[cfg(target_os = "linux")]
#[derive(Eq, PartialEq)]
pub struct NativePreparedSourceCustodyFilesV1<T> {
    pub lifecycle: T,
    pub current: T,
    pub btrfs_snapshot: T,
    pub source_cas_objects: T,
}

#[cfg(target_os = "linux")]
impl<T> NativePreparedSourceCustodyFilesV1<T> {
    fn into_array(self) -> [T; 4] {
        [
            self.lifecycle,
            self.current,
            self.btrfs_snapshot,
            self.source_cas_objects,
        ]
    }
}

/// Observed against the independently authenticated installation and original
/// S reservation. These values must not be derived from the received FDs.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct NativePreparedSourceCustodyFileIdentityV1 {
    pub device: u64,
    pub inode: u64,
    pub owner_uid: u32,
}

/// Q's owned lock descriptions for one exact Prepared reservation. Closing the
/// S endpoint cannot release them. Dropping the guard closes the descriptions.
pub struct NativePreparedSourceCustodyV1 {
    binding: NativePreparedSourceIdentityV1,
    #[cfg(target_os = "linux")]
    locks: [File; 4],
    #[cfg(target_os = "linux")]
    expected: [NativePreparedSourceCustodyFileIdentityV1; 4],
}

impl NativePreparedSourceCustodyV1 {
    /// Accept the original shared lock descriptions while S still holds them.
    /// The installed authority authenticates the binding, the Btrfs incarnation
    /// and physical identities independently before offering the descriptors.
    /// The installation must keep the named lock objects stable while held.
    #[cfg(target_os = "linux")]
    pub fn accept_v1(
        binding: NativePreparedSourceIdentityV1,
        expected: NativePreparedSourceCustodyFilesV1<NativePreparedSourceCustodyFileIdentityV1>,
        descriptors: NativePreparedSourceCustodyFilesV1<std::os::fd::OwnedFd>,
        budget: &mut WorkBudget,
    ) -> Result<Self, IndexError> {
        use std::os::unix::fs::MetadataExt as _;

        use quanta_index_core::index::WorkUsage;
        use rustix::io::{FdFlags, fcntl_getfd};

        let expected = expected.into_array();
        let locks = descriptors.into_array().map(File::from);
        budget.charge(WorkUsage {
            reads: 8,
            ..WorkUsage::default()
        })?;
        for (index, (lock, identity)) in locks.iter().zip(&expected).enumerate() {
            let metadata = lock.metadata().map_err(|_| IndexError::FenceLost)?;
            let correct_kind = if index < 2 {
                metadata.is_file()
            } else {
                metadata.is_dir()
            };
            if !correct_kind
                || metadata.nlink() == 0
                || (metadata.dev(), metadata.ino(), metadata.uid())
                    != (identity.device, identity.inode, identity.owner_uid)
                || expected[..index]
                    .iter()
                    .any(|other| (other.device, other.inode) == (identity.device, identity.inode))
                || !fcntl_getfd(lock)
                    .map_err(|_| IndexError::FenceLost)?
                    .contains(FdFlags::CLOEXEC)
            {
                return Err(IndexError::FenceLost);
            }
        }
        let custody = Self {
            binding,
            locks,
            expected,
        };
        custody.require_live_v1(budget)?;
        Ok(custody)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn require_original_roles_v1(
        &self,
        expected: NativePreparedSourceCustodyFilesV1<NativePreparedSourceCustodyFileIdentityV1>,
    ) -> Result<(), IndexError> {
        if self.expected != expected.into_array() {
            return Err(IndexError::FenceLost);
        }
        Ok(())
    }

    pub(super) fn require_binding_v1(
        &self,
        binding: NativePreparedSourceIdentityV1,
    ) -> Result<(), IndexError> {
        if self.binding != binding {
            return Err(IndexError::FenceLost);
        }
        Ok(())
    }

    pub(super) fn require_live_v1(&self, budget: &mut WorkBudget) -> Result<(), IndexError> {
        #[cfg(target_os = "linux")]
        {
            for lock in &self.locks {
                require_original_shared_flock(lock, budget)?;
            }
            budget.checkpoint()
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = budget;
            Err(IndexError::SnapshotUnavailable)
        }
    }
}

#[cfg(target_os = "linux")]
fn require_original_shared_flock(lock: &File, budget: &mut WorkBudget) -> Result<(), IndexError> {
    use std::{io::Read as _, os::fd::AsRawFd as _, os::unix::fs::MetadataExt as _};

    use quanta_index_core::index::WorkUsage;
    use rustix::fs::{Mode, OFlags, fstatfs, open};

    budget.charge(WorkUsage {
        reads: 3,
        ..WorkUsage::default()
    })?;
    if lock.metadata().map_err(|_| IndexError::FenceLost)?.nlink() == 0 {
        return Err(IndexError::FenceLost);
    }
    let mut fdinfo = File::from(
        open(
            format!("/proc/self/fdinfo/{}", lock.as_raw_fd()).as_str(),
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
            Mode::empty(),
        )
        .map_err(|_| IndexError::SnapshotUnavailable)?,
    );
    // Linux PROC_SUPER_MAGIC. The kernel must produce the lock report.
    if fstatfs(&fdinfo)
        .map_err(|_| IndexError::SnapshotUnavailable)?
        .f_type
        != 0x9fa0
    {
        return Err(IndexError::FenceLost);
    }
    let mut body = [0_u8; 4096];
    let mut filled = 0;
    loop {
        budget.charge(WorkUsage {
            reads: 1,
            ..WorkUsage::default()
        })?;
        let n = fdinfo
            .read(&mut body[filled..])
            .map_err(|_| IndexError::SnapshotUnavailable)?;
        if n == 0 {
            break;
        }
        budget.charge(WorkUsage {
            bytes: n as u64,
            ..WorkUsage::default()
        })?;
        filled += n;
        if filled == body.len() {
            return Err(IndexError::FenceLost);
        }
    }
    let info = std::str::from_utf8(&body[..filled]).map_err(|_| IndexError::FenceLost)?;
    // fdinfo reports FLOCK entries for this open file description. Taking a
    // shared flock here would also accept a fresh, previously unlocked FD.
    let shared = info
        .lines()
        .filter_map(|line| line.strip_prefix("lock:"))
        .any(|line| {
            let mut fields = line.split_ascii_whitespace().skip(1);
            fields.next() == Some("FLOCK")
                && fields.next() == Some("ADVISORY")
                && fields.next() == Some("READ")
        });
    if !shared {
        return Err(IndexError::FenceLost);
    }
    Ok(())
}
