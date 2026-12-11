//! Observe the kernel's lock on a retained Linux file description.

use std::{fs::File, io::Read as _, os::fd::AsRawFd as _, os::unix::fs::MetadataExt as _};

use quanta_index_core::index::{IndexError, WorkBudget, WorkUsage};
use rustix::fs::{Mode, OFlags, fstatfs, open};

pub(crate) enum OriginalFlockMode {
    Shared,
    Exclusive,
}

pub(crate) fn require_original_flock(
    lock: &File,
    mode: OriginalFlockMode,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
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
    let expected = match mode {
        OriginalFlockMode::Shared => "READ",
        OriginalFlockMode::Exclusive => "WRITE",
    };
    // fdinfo reports locks on this open description. A flock call could take a
    // new lock after another holder released it, losing the original custody.
    let present = info
        .lines()
        .filter_map(|line| line.strip_prefix("lock:"))
        .any(|line| {
            let mut fields = line.split_ascii_whitespace().skip(1);
            fields.next() == Some("FLOCK")
                && fields.next() == Some("ADVISORY")
                && fields.next() == Some(expected)
        });
    if !present {
        return Err(IndexError::FenceLost);
    }
    budget.checkpoint()
}
