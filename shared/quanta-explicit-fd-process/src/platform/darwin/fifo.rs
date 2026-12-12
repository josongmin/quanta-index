use super::custody_error_v1;
use super::namespace_cleanup::{cleanup_owned_namespace_v1, unlink_owned_entry_v1};
use crate::{ExplicitFdProcessErrorV1, SpawnedProcessV1};
use std::ffi::{CStr, CString};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

const STDIO_NAMES_V1: [&CStr; 3] = [c"stdin", c"stdout", c"stderr"];

struct FifoEndsV1 {
    child_v1: OwnedFd,
    parent_v1: OwnedFd,
}

pub(super) struct DarwinStdioFifosV1 {
    pipes_v1: [Option<FifoEndsV1>; 3],
}

impl DarwinStdioFifosV1 {
    pub(super) fn try_new_v1(pipes_v1: [bool; 3]) -> Result<Self, ExplicitFdProcessErrorV1> {
        Self::try_new_in_v1(&std::env::temp_dir(), pipes_v1)
    }

    fn try_new_in_v1(
        base_v1: &Path,
        pipes_v1: [bool; 3],
    ) -> Result<Self, ExplicitFdProcessErrorV1> {
        let mut stdio_v1 = Self {
            pipes_v1: [None, None, None],
        };
        if pipes_v1 == [false; 3] {
            return Ok(stdio_v1);
        }

        // Darwin lacks pipe2(CLOEXEC). Open both ends with CLOEXEC in a
        // private namespace, then unlink before any child can use a pipe.
        let mut stage_v1 = FifoStageV1::try_new_v1(base_v1)?;
        for (index_v1, requested_v1) in pipes_v1.into_iter().enumerate() {
            if requested_v1 {
                stdio_v1.pipes_v1[index_v1] = Some(stage_v1.open_pair_v1(index_v1)?);
            }
        }
        // SAFETY: fsync persists the unlink operations in the held directory.
        if unsafe { libc::fsync(stage_v1.directory_v1.as_raw_fd()) } != 0 {
            return Err(custody_error_v1("fsync_unlinked_stdio_v1"));
        }
        Ok(stdio_v1)
    }

    pub(super) fn child_end_v1(&self, index_v1: usize) -> Option<BorrowedFd<'_>> {
        self.pipes_v1[index_v1]
            .as_ref()
            .map(|pipe_v1| pipe_v1.child_v1.as_fd())
    }

    pub(super) fn finish_after_spawn_v1(self, pid_v1: libc::pid_t) -> SpawnedProcessV1 {
        let [stdin_v1, stdout_v1, stderr_v1] = self.pipes_v1;
        SpawnedProcessV1 {
            pid_v1,
            isolated_process_group_v1: false,
            stdin_v1: stdin_v1.map(|pipe_v1| pipe_v1.parent_v1),
            stdout_v1: stdout_v1.map(|pipe_v1| pipe_v1.parent_v1),
            stderr_v1: stderr_v1.map(|pipe_v1| pipe_v1.parent_v1),
            process_lifetime_guard_v1: None,
        }
    }
}

struct FifoStageV1 {
    path_v1: CString,
    directory_v1: OwnedFd,
    readers_v1: [Option<OwnedFd>; 3],
}

impl FifoStageV1 {
    fn try_new_v1(base_v1: &Path) -> Result<Self, ExplicitFdProcessErrorV1> {
        let template_v1 = base_v1.join("quanta-explicit-fd-stdio.XXXXXX");
        let mut bytes_v1 = CString::new(template_v1.as_os_str().as_bytes())
            .map_err(|_| ExplicitFdProcessErrorV1::InvalidCString {
                field_v1: "Darwin stdio path",
            })?
            .into_bytes_with_nul();
        // SAFETY: mkdtemp mutates the writable NUL-terminated template.
        if unsafe { libc::mkdtemp(bytes_v1.as_mut_ptr().cast()) }.is_null() {
            return Err(custody_error_v1("mkdtemp_stdio_v1"));
        }
        let path_v1 = CString::from_vec_with_nul(bytes_v1).map_err(|_| {
            ExplicitFdProcessErrorV1::InvalidCString {
                field_v1: "Darwin stdio path",
            }
        })?;
        let created_v1 = stat_at_v1(libc::AT_FDCWD, &path_v1)?;
        // SAFETY: the path is NUL-terminated and the descriptor is CLOEXEC.
        let raw_v1 = unsafe {
            libc::open(
                path_v1.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
            )
        };
        let directory_v1 = owned_fd_v1(raw_v1, "open_stdio_directory_v1")?;
        // SAFETY: geteuid has no preconditions.
        let effective_user_v1 = unsafe { libc::geteuid() };
        if !same_node_v1(&created_v1, &fstat_v1(directory_v1.as_fd())?)
            || created_v1.st_mode & libc::S_IFMT != libc::S_IFDIR
            || created_v1.st_mode & 0o777 != 0o700
            || created_v1.st_uid != effective_user_v1
        {
            return Err(invariant_error_v1("new_stdio_directory_identity_drift_v1"));
        }
        Ok(Self {
            path_v1,
            directory_v1,
            readers_v1: [None, None, None],
        })
    }

    fn open_reader_v1(&mut self, index_v1: usize) -> Result<(), ExplicitFdProcessErrorV1> {
        let name_v1 = STDIO_NAMES_V1[index_v1];
        let directory_v1 = self.directory_v1.as_raw_fd();
        // SAFETY: mkfifoat is rooted in the owned staging directory.
        if unsafe { libc::mkfifoat(directory_v1, name_v1.as_ptr(), 0o600) } != 0 {
            return Err(custody_error_v1("mkfifoat_stdio_v1"));
        }
        let created_v1 = stat_at_v1(directory_v1, name_v1)?;
        let reader_v1 = open_fifo_v1(directory_v1, name_v1, libc::O_RDONLY)?;
        if !is_private_fifo_v1(&created_v1)
            || !same_node_v1(&created_v1, &fstat_v1(reader_v1.as_fd())?)
        {
            return Err(invariant_error_v1("new_stdio_fifo_identity_drift_v1"));
        }
        self.readers_v1[index_v1] = Some(reader_v1);
        Ok(())
    }

    fn open_pair_v1(&mut self, index_v1: usize) -> Result<FifoEndsV1, ExplicitFdProcessErrorV1> {
        self.open_reader_v1(index_v1)?;
        let reader_v1 = self.readers_v1[index_v1]
            .as_ref()
            .ok_or_else(|| invariant_error_v1("stdio_reader_missing_v1"))?;
        let name_v1 = STDIO_NAMES_V1[index_v1];
        let writer_v1 = open_fifo_v1(self.directory_v1.as_raw_fd(), name_v1, libc::O_WRONLY)?;
        let reader_stat_v1 = fstat_v1(reader_v1.as_fd())?;
        if !is_private_fifo_v1(&reader_stat_v1)
            || !same_node_v1(&reader_stat_v1, &fstat_v1(writer_v1.as_fd())?)
            || !unlink_owned_entry_v1(self.directory_v1.as_fd(), name_v1, reader_v1.as_fd())
            || fstat_v1(reader_v1.as_fd())?.st_nlink != 0
            || fstat_v1(writer_v1.as_fd())?.st_nlink != 0
        {
            return Err(invariant_error_v1("stdio_fifo_detachment_failed_v1"));
        }
        clear_nonblocking_v1(reader_v1.as_fd())?;
        clear_nonblocking_v1(writer_v1.as_fd())?;
        let reader_v1 = self.readers_v1[index_v1]
            .take()
            .ok_or_else(|| invariant_error_v1("stdio_reader_missing_v1"))?;
        let (child_v1, parent_v1) = if index_v1 == 0 {
            (reader_v1, writer_v1)
        } else {
            (writer_v1, reader_v1)
        };
        Ok(FifoEndsV1 {
            child_v1,
            parent_v1,
        })
    }
}

impl Drop for FifoStageV1 {
    fn drop(&mut self) {
        let entries_v1 = std::array::from_fn::<_, 3, _>(|index_v1| {
            (
                STDIO_NAMES_V1[index_v1],
                self.readers_v1[index_v1].as_ref().map(AsFd::as_fd),
            )
        });
        cleanup_owned_namespace_v1(&self.path_v1, self.directory_v1.as_fd(), &entries_v1);
    }
}

fn open_fifo_v1(
    directory_v1: libc::c_int,
    name_v1: &CStr,
    access_v1: libc::c_int,
) -> Result<OwnedFd, ExplicitFdProcessErrorV1> {
    // SAFETY: openat is rooted in the staging directory; all opens are CLOEXEC
    // and nonblocking while the two endpoints are being joined.
    let raw_v1 = unsafe {
        libc::openat(
            directory_v1,
            name_v1.as_ptr(),
            access_v1 | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK,
        )
    };
    owned_fd_v1(raw_v1, "open_stdio_fifo_v1")
}

fn owned_fd_v1(
    raw_v1: i32,
    operation_v1: &'static str,
) -> Result<OwnedFd, ExplicitFdProcessErrorV1> {
    if raw_v1 < 0 {
        return Err(custody_error_v1(operation_v1));
    }
    // SAFETY: open or openat returned a fresh owned descriptor.
    Ok(unsafe { OwnedFd::from_raw_fd(raw_v1) })
}

fn clear_nonblocking_v1(descriptor_v1: BorrowedFd<'_>) -> Result<(), ExplicitFdProcessErrorV1> {
    // SAFETY: F_GETFL reads flags from a live owned descriptor.
    let flags_v1 = unsafe { libc::fcntl(descriptor_v1.as_raw_fd(), libc::F_GETFL) };
    if flags_v1 < 0 {
        return Err(custody_error_v1("fcntl_getfl_stdio_v1"));
    }
    // SAFETY: change only the status flag. FD_CLOEXEC remains set.
    if unsafe {
        libc::fcntl(
            descriptor_v1.as_raw_fd(),
            libc::F_SETFL,
            flags_v1 & !libc::O_NONBLOCK,
        )
    } != 0
    {
        return Err(custody_error_v1("fcntl_setfl_stdio_v1"));
    }
    Ok(())
}

fn is_private_fifo_v1(stat_v1: &libc::stat) -> bool {
    // SAFETY: geteuid has no preconditions.
    let effective_user_v1 = unsafe { libc::geteuid() };
    stat_v1.st_mode & libc::S_IFMT == libc::S_IFIFO
        && stat_v1.st_mode & 0o777 == 0o600
        && stat_v1.st_uid == effective_user_v1
        && stat_v1.st_nlink == 1
}

fn same_node_v1(left_v1: &libc::stat, right_v1: &libc::stat) -> bool {
    left_v1.st_dev == right_v1.st_dev
        && left_v1.st_ino == right_v1.st_ino
        && left_v1.st_mode == right_v1.st_mode
        && left_v1.st_uid == right_v1.st_uid
        && left_v1.st_nlink == right_v1.st_nlink
}

fn fstat_v1(descriptor_v1: BorrowedFd<'_>) -> Result<libc::stat, ExplicitFdProcessErrorV1> {
    let mut stat_v1 = MaybeUninit::<libc::stat>::uninit();
    // SAFETY: fstat initializes stat on success.
    if unsafe { libc::fstat(descriptor_v1.as_raw_fd(), stat_v1.as_mut_ptr()) } != 0 {
        return Err(custody_error_v1("fstat_stdio_namespace_v1"));
    }
    // SAFETY: successful fstat initialized the value.
    Ok(unsafe { stat_v1.assume_init() })
}

fn stat_at_v1(parent_v1: i32, name_v1: &CStr) -> Result<libc::stat, ExplicitFdProcessErrorV1> {
    let mut stat_v1 = MaybeUninit::<libc::stat>::uninit();
    // SAFETY: fstatat is rooted in the held directory and initializes stat on success.
    if unsafe {
        libc::fstatat(
            parent_v1,
            name_v1.as_ptr(),
            stat_v1.as_mut_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    } != 0
    {
        return Err(custody_error_v1("fstatat_stdio_namespace_v1"));
    }
    // SAFETY: successful fstatat initialized the value.
    Ok(unsafe { stat_v1.assume_init() })
}

fn invariant_error_v1(operation_v1: &'static str) -> ExplicitFdProcessErrorV1 {
    ExplicitFdProcessErrorV1::DarwinCustody {
        operation_v1,
        errno_v1: libc::EPROTO,
    }
}

#[cfg(test)]
mod tests {
    use super::{fstat_v1, DarwinStdioFifosV1, FifoStageV1};
    use std::ffi::OsStr;
    use std::io::{Read, Write};
    use std::os::fd::AsFd;
    use std::os::unix::ffi::OsStrExt;
    use std::path::PathBuf;

    #[test]
    fn stdio_pipes_are_unlinked_before_spawn_v1() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let complete = DarwinStdioFifosV1::try_new_in_v1(root.path(), [false; 3])?;
        assert!((0..3).all(|index| complete.child_end_v1(index).is_none()));
        let mut partial = DarwinStdioFifosV1::try_new_in_v1(root.path(), [false, true, false])?;
        assert!(partial.child_end_v1(0).is_none());
        assert!(partial.child_end_v1(2).is_none());
        let output = partial.pipes_v1[1].take().expect("stdout requested");
        assert_eq!(fstat_v1(output.child_v1.as_fd())?.st_nlink, 0);
        assert_eq!(fstat_v1(output.parent_v1.as_fd())?.st_nlink, 0);
        assert!(std::fs::read_dir(root.path())?
            .next()
            .transpose()?
            .is_none());
        std::fs::File::from(output.child_v1).write_all(b"unnamed stdout")?;
        let mut bytes = Vec::new();
        std::fs::File::from(output.parent_v1).read_to_end(&mut bytes)?;
        assert_eq!(bytes, b"unnamed stdout");
        Ok(())
    }

    #[test]
    fn stdio_cleanup_preserves_foreign_entry_in_owned_directory_v1(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let mut stage = FifoStageV1::try_new_v1(root.path())?;
        stage.open_reader_v1(1)?;
        let path = PathBuf::from(OsStr::from_bytes(stage.path_v1.to_bytes()));
        let stdout = path.join("stdout");
        let held = path.join("held-stdout");
        std::fs::rename(&stdout, &held)?;
        std::fs::write(&stdout, b"foreign output")?;
        drop(stage);
        assert_eq!(std::fs::read(&stdout)?, b"foreign output");
        assert!(held.exists());
        Ok(())
    }
}
