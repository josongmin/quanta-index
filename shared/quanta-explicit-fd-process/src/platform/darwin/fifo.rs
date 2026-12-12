use super::custody_error_v1;
use super::namespace_cleanup::cleanup_owned_namespace_v1;
use crate::{ExplicitFdProcessErrorV1, SpawnedProcessV1};
use std::ffi::{CStr, CString};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;

pub(super) struct DarwinStdioFifosV1 {
    directory_path_v1: CString,
    directory_v1: OwnedFd,
    stdin_path_v1: CString,
    stdout_path_v1: CString,
    stderr_path_v1: CString,
    stdin_guard_v1: Option<OwnedFd>,
    parent_stdin_v1: Option<OwnedFd>,
    parent_stdout_v1: Option<OwnedFd>,
    parent_stderr_v1: Option<OwnedFd>,
}

impl DarwinStdioFifosV1 {
    pub(super) fn try_new_v1() -> Result<Self, ExplicitFdProcessErrorV1> {
        let directory_path_v1 = create_private_directory_v1()?;
        let directory_v1 = open_directory_v1(&directory_path_v1)?;
        let stdin_path_v1 = child_path_v1(&directory_path_v1, "stdin")?;
        let stdout_path_v1 = child_path_v1(&directory_path_v1, "stdout")?;
        let stderr_path_v1 = child_path_v1(&directory_path_v1, "stderr")?;
        let mut fifos_v1 = Self {
            directory_path_v1,
            directory_v1,
            stdin_path_v1,
            stdout_path_v1,
            stderr_path_v1,
            stdin_guard_v1: None,
            parent_stdin_v1: None,
            parent_stdout_v1: None,
            parent_stderr_v1: None,
        };
        fifos_v1.open_parent_ends_v1()?;
        fifos_v1.freeze_paths_v1()?;
        fifos_v1.verify_before_spawn_v1()?;
        Ok(fifos_v1)
    }

    pub(super) fn stdin_path_v1(&self) -> &CStr {
        &self.stdin_path_v1
    }

    pub(super) fn stdout_path_v1(&self) -> &CStr {
        &self.stdout_path_v1
    }

    pub(super) fn stderr_path_v1(&self) -> &CStr {
        &self.stderr_path_v1
    }

    pub(super) fn finish_after_spawn_v1(
        mut self,
        pid_v1: libc::pid_t,
    ) -> Result<SpawnedProcessV1, ExplicitFdProcessErrorV1> {
        let stdout_v1 =
            self.parent_stdout_v1
                .as_ref()
                .ok_or(ExplicitFdProcessErrorV1::DarwinCustody {
                    operation_v1: "stdout_fifo_missing_v1",
                    errno_v1: libc::EIO,
                })?;
        clear_nonblocking_v1(stdout_v1.as_fd())?;
        let stderr_v1 =
            self.parent_stderr_v1
                .as_ref()
                .ok_or(ExplicitFdProcessErrorV1::DarwinCustody {
                    operation_v1: "stderr_fifo_missing_v1",
                    errno_v1: libc::EIO,
                })?;
        clear_nonblocking_v1(stderr_v1.as_fd())?;
        self.cleanup_v1();
        drop(self.stdin_guard_v1.take());
        let stdin_v1 =
            self.parent_stdin_v1
                .take()
                .ok_or(ExplicitFdProcessErrorV1::DarwinCustody {
                    operation_v1: "stdin_fifo_missing_v1",
                    errno_v1: libc::EIO,
                })?;
        let stdout_v1 =
            self.parent_stdout_v1
                .take()
                .ok_or(ExplicitFdProcessErrorV1::DarwinCustody {
                    operation_v1: "stdout_fifo_missing_v1",
                    errno_v1: libc::EIO,
                })?;
        let stderr_v1 =
            self.parent_stderr_v1
                .take()
                .ok_or(ExplicitFdProcessErrorV1::DarwinCustody {
                    operation_v1: "stderr_fifo_missing_v1",
                    errno_v1: libc::EIO,
                })?;
        Ok(SpawnedProcessV1 {
            pid_v1,
            isolated_process_group_v1: false,
            stdin_v1,
            stdout_v1,
            stderr_v1,
            process_lifetime_guard_v1: None,
        })
    }

    fn create_entry_v1(&self, name_v1: &CStr) -> Result<OwnedFd, ExplicitFdProcessErrorV1> {
        let parent_v1 = self.directory_v1.as_raw_fd();
        // SAFETY: mkfifoat is rooted at the private directory and name is NUL-terminated.
        if unsafe { libc::mkfifoat(parent_v1, name_v1.as_ptr(), 0o600) } != 0 {
            return Err(custody_error_v1("mkfifoat_stdio_v1"));
        }
        let created_v1 = stat_at_v1(parent_v1, name_v1)?;
        let endpoint_v1 = open_fifo_at_v1(parent_v1, name_v1, libc::O_RDONLY | libc::O_NONBLOCK)?;
        if !is_private_fifo_v1(&created_v1)
            || !same_node_v1(&created_v1, &fstat_v1(endpoint_v1.as_fd())?)
        {
            return Err(invariant_error_v1("new_stdio_fifo_identity_drift_v1"));
        }
        Ok(endpoint_v1)
    }

    fn open_parent_ends_v1(&mut self) -> Result<(), ExplicitFdProcessErrorV1> {
        self.stdin_guard_v1 = Some(self.create_entry_v1(c"stdin")?);
        self.parent_stdout_v1 = Some(self.create_entry_v1(c"stdout")?);
        self.parent_stderr_v1 = Some(self.create_entry_v1(c"stderr")?);
        let stdin_v1 = open_fifo_at_v1(
            self.directory_v1.as_raw_fd(),
            c"stdin",
            libc::O_WRONLY | libc::O_NONBLOCK,
        )?;
        clear_nonblocking_v1(stdin_v1.as_fd())?;
        self.parent_stdin_v1 = Some(stdin_v1);
        Ok(())
    }

    fn freeze_paths_v1(&mut self) -> Result<(), ExplicitFdProcessErrorV1> {
        for endpoint_v1 in [
            &self.stdin_guard_v1,
            &self.parent_stdout_v1,
            &self.parent_stderr_v1,
        ] {
            let file_v1 = endpoint_v1
                .as_ref()
                .ok_or_else(|| invariant_error_v1("stdio_endpoint_missing_during_freeze_v1"))?;
            freeze_descriptor_v1(file_v1.as_fd())?;
        }
        freeze_descriptor_v1(self.directory_v1.as_fd())?;
        // SAFETY: fsync persists the complete FIFO namespace before spawn.
        if unsafe { libc::fsync(self.directory_v1.as_raw_fd()) } != 0 {
            return Err(custody_error_v1("fsync_stdio_directory_v1"));
        }
        Ok(())
    }

    pub(super) fn verify_before_spawn_v1(&self) -> Result<(), ExplicitFdProcessErrorV1> {
        verify_private_directory_binding_v1(&self.directory_path_v1, self.directory_v1.as_fd())?;
        verify_fifo_binding_v1(
            &self.stdin_path_v1,
            self.stdin_guard_v1
                .as_ref()
                .ok_or_else(|| invariant_error_v1("stdin_fifo_guard_missing_during_verify_v1"))?
                .as_fd(),
        )?;
        verify_fifo_binding_v1(
            &self.stdin_path_v1,
            self.parent_stdin_v1
                .as_ref()
                .ok_or_else(|| invariant_error_v1("stdin_fifo_missing_during_verify_v1"))?
                .as_fd(),
        )?;
        verify_fifo_binding_v1(
            &self.stdout_path_v1,
            self.parent_stdout_v1
                .as_ref()
                .ok_or_else(|| invariant_error_v1("stdout_fifo_missing_during_verify_v1"))?
                .as_fd(),
        )?;
        verify_fifo_binding_v1(
            &self.stderr_path_v1,
            self.parent_stderr_v1
                .as_ref()
                .ok_or_else(|| invariant_error_v1("stderr_fifo_missing_during_verify_v1"))?
                .as_fd(),
        )
    }

    fn cleanup_v1(&self) {
        cleanup_owned_namespace_v1(
            &self.directory_path_v1,
            self.directory_v1.as_fd(),
            &[
                (c"stdin", self.stdin_guard_v1.as_ref().map(AsFd::as_fd)),
                (c"stdout", self.parent_stdout_v1.as_ref().map(AsFd::as_fd)),
                (c"stderr", self.parent_stderr_v1.as_ref().map(AsFd::as_fd)),
            ],
        );
    }
}

impl Drop for DarwinStdioFifosV1 {
    fn drop(&mut self) {
        self.cleanup_v1();
    }
}

fn create_private_directory_v1() -> Result<CString, ExplicitFdProcessErrorV1> {
    let mut template_v1 = std::env::temp_dir();
    template_v1.push("quanta-explicit-fd-stdio.XXXXXX");
    let mut bytes_v1 = template_v1.as_os_str().as_bytes().to_vec();
    bytes_v1.push(0);
    // SAFETY: mkdtemp mutates the writable NUL-terminated template.
    if unsafe { libc::mkdtemp(bytes_v1.as_mut_ptr().cast()) }.is_null() {
        return Err(custody_error_v1("mkdtemp_stdio_v1"));
    }
    bytes_v1.pop();
    CString::new(bytes_v1).map_err(|_| ExplicitFdProcessErrorV1::InvalidCString {
        field_v1: "Darwin stdio directory",
    })
}

fn child_path_v1(directory_v1: &CStr, name_v1: &str) -> Result<CString, ExplicitFdProcessErrorV1> {
    let mut bytes_v1 = directory_v1.to_bytes().to_vec();
    bytes_v1.push(b'/');
    bytes_v1.extend_from_slice(name_v1.as_bytes());
    CString::new(bytes_v1).map_err(|_| ExplicitFdProcessErrorV1::InvalidCString {
        field_v1: "Darwin stdio FIFO path",
    })
}

fn open_directory_v1(path_v1: &CStr) -> Result<OwnedFd, ExplicitFdProcessErrorV1> {
    // SAFETY: open atomically applies CLOEXEC and rejects symlinks.
    let raw_v1 = unsafe {
        libc::open(
            path_v1.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
        )
    };
    owned_fd_v1(raw_v1, "open_stdio_directory_v1")
}

#[cfg(test)]
fn open_fifo_v1(path_v1: &CStr, flags_v1: i32) -> Result<OwnedFd, ExplicitFdProcessErrorV1> {
    open_fifo_at_v1(libc::AT_FDCWD, path_v1, flags_v1)
}

fn open_fifo_at_v1(
    parent_v1: i32,
    name_v1: &CStr,
    flags_v1: i32,
) -> Result<OwnedFd, ExplicitFdProcessErrorV1> {
    // SAFETY: parent is live and openat atomically applies CLOEXEC and NOFOLLOW.
    let raw_v1 = unsafe {
        libc::openat(
            parent_v1,
            name_v1.as_ptr(),
            flags_v1 | libc::O_CLOEXEC | libc::O_NOFOLLOW,
        )
    };
    owned_fd_v1(raw_v1, "open_stdio_fifo_v1")
}

fn freeze_descriptor_v1(file_v1: BorrowedFd<'_>) -> Result<(), ExplicitFdProcessErrorV1> {
    let flags_v1 = fstat_v1(file_v1)?.st_flags;
    // SAFETY: flags are written to only the live descriptor owned by the launcher.
    if unsafe { libc::fchflags(file_v1.as_raw_fd(), flags_v1 | libc::UF_IMMUTABLE) } != 0 {
        return Err(custody_error_v1("fchflags_stdio_v1"));
    }
    Ok(())
}

fn owned_fd_v1(
    raw_v1: i32,
    operation_v1: &'static str,
) -> Result<OwnedFd, ExplicitFdProcessErrorV1> {
    if raw_v1 < 0 {
        return Err(custody_error_v1(operation_v1));
    }
    // SAFETY: open returned a fresh descriptor owned here.
    Ok(unsafe { OwnedFd::from_raw_fd(raw_v1) })
}

fn clear_nonblocking_v1(descriptor_v1: BorrowedFd<'_>) -> Result<(), ExplicitFdProcessErrorV1> {
    // SAFETY: F_GETFL reads flags from a live owned descriptor.
    let flags_v1 = unsafe { libc::fcntl(descriptor_v1.as_raw_fd(), libc::F_GETFL) };
    if flags_v1 < 0 {
        return Err(custody_error_v1("fcntl_getfl_stdio_v1"));
    }
    // SAFETY: F_SETFL changes only the non-inheritance status flags; FD_CLOEXEC
    // remains set and is never cleared.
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

fn verify_private_directory_binding_v1(
    path_v1: &CStr,
    descriptor_v1: BorrowedFd<'_>,
) -> Result<(), ExplicitFdProcessErrorV1> {
    let descriptor_stat_v1 = fstat_v1(descriptor_v1)?;
    let path_stat_v1 = lstat_v1(path_v1)?;
    // SAFETY: geteuid has no preconditions and observes process credentials.
    let effective_user_v1 = unsafe { libc::geteuid() };
    if !same_node_v1(&descriptor_stat_v1, &path_stat_v1)
        || descriptor_stat_v1.st_mode & libc::S_IFMT != libc::S_IFDIR
        || descriptor_stat_v1.st_mode & 0o777 != 0o700
        || descriptor_stat_v1.st_uid != effective_user_v1
        || descriptor_stat_v1.st_nlink < 2
        || descriptor_stat_v1.st_flags & libc::UF_IMMUTABLE == 0
    {
        return Err(invariant_error_v1("stdio_directory_identity_drift_v1"));
    }
    Ok(())
}

fn verify_fifo_binding_v1(
    path_v1: &CStr,
    descriptor_v1: BorrowedFd<'_>,
) -> Result<(), ExplicitFdProcessErrorV1> {
    let descriptor_stat_v1 = fstat_v1(descriptor_v1)?;
    let path_stat_v1 = lstat_v1(path_v1)?;
    if !same_node_v1(&descriptor_stat_v1, &path_stat_v1)
        || !is_private_fifo_v1(&descriptor_stat_v1)
        || descriptor_stat_v1.st_flags & libc::UF_IMMUTABLE == 0
    {
        return Err(invariant_error_v1("stdio_fifo_identity_drift_v1"));
    }
    Ok(())
}

fn is_private_fifo_v1(stat_v1: &libc::stat) -> bool {
    // SAFETY: geteuid has no preconditions and observes process credentials.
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
        && left_v1.st_flags == right_v1.st_flags
}

fn fstat_v1(descriptor_v1: BorrowedFd<'_>) -> Result<libc::stat, ExplicitFdProcessErrorV1> {
    let mut stat_v1 = MaybeUninit::<libc::stat>::uninit();
    // SAFETY: fstat initializes the pointed-to stat on success.
    if unsafe { libc::fstat(descriptor_v1.as_raw_fd(), stat_v1.as_mut_ptr()) } != 0 {
        return Err(custody_error_v1("fstat_stdio_namespace_v1"));
    }
    // SAFETY: successful fstat initialized the value.
    Ok(unsafe { stat_v1.assume_init() })
}

fn lstat_v1(path_v1: &CStr) -> Result<libc::stat, ExplicitFdProcessErrorV1> {
    let mut stat_v1 = MaybeUninit::<libc::stat>::uninit();
    // SAFETY: lstat initializes the pointed-to stat on success and rejects
    // pathname substitution by comparing the returned inode with the open FD.
    if unsafe { libc::lstat(path_v1.as_ptr(), stat_v1.as_mut_ptr()) } != 0 {
        return Err(custody_error_v1("lstat_stdio_namespace_v1"));
    }
    // SAFETY: successful lstat initialized the value.
    Ok(unsafe { stat_v1.assume_init() })
}

fn stat_at_v1(parent_v1: i32, name_v1: &CStr) -> Result<libc::stat, ExplicitFdProcessErrorV1> {
    let mut stat_v1 = MaybeUninit::<libc::stat>::uninit();
    // SAFETY: fstatat is rooted at the held directory and initializes stat on success.
    if unsafe {
        libc::fstatat(
            parent_v1,
            name_v1.as_ptr(),
            stat_v1.as_mut_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    } != 0
    {
        return Err(custody_error_v1("fstatat_new_stdio_fifo_v1"));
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
    use super::{open_fifo_v1, verify_fifo_binding_v1, DarwinStdioFifosV1};
    use std::ffi::{CString, OsStr};
    use std::os::fd::{AsFd, AsRawFd};
    use std::os::unix::ffi::OsStrExt;
    use std::path::PathBuf;

    #[test]
    fn stdio_cleanup_preserves_foreign_entry_in_owned_directory_v1() -> std::io::Result<()> {
        let fifos = DarwinStdioFifosV1::try_new_v1().expect("freeze stdio namespace");
        let path = PathBuf::from(OsStr::from_bytes(fifos.directory_path_v1.to_bytes()));
        let stdout = path.join("stdout");
        let held = path.join("held-stdout");
        for file in [
            &fifos.directory_v1,
            fifos.stdin_guard_v1.as_ref().expect("stdin FIFO"),
            fifos.parent_stdout_v1.as_ref().expect("stdout FIFO"),
            fifos.parent_stderr_v1.as_ref().expect("stderr FIFO"),
        ] {
            // SAFETY: the test mutates only the live fixture-owned descriptors.
            assert_eq!(unsafe { libc::fchflags(file.as_raw_fd(), 0) }, 0);
        }
        std::fs::rename(&stdout, &held)?;
        std::fs::write(&stdout, b"foreign output")?;
        drop(fifos);
        let bytes = std::fs::read(&stdout);
        let held_exists = held.exists();
        let cleanup = std::fs::remove_dir_all(&path);
        assert_eq!(bytes?, b"foreign output");
        assert!(held_exists);
        cleanup
    }

    #[test]
    fn fifo_path_must_resolve_to_the_open_parent_endpoint_v1() {
        let directory_v1 = tempfile::tempdir().expect("temporary FIFO directory");
        let first_path_v1 = directory_v1.path().join("first");
        let second_path_v1 = directory_v1.path().join("second");
        let first_c_v1 = CString::new(first_path_v1.as_os_str().as_bytes()).expect("first path");
        let second_c_v1 = CString::new(second_path_v1.as_os_str().as_bytes()).expect("second path");
        // SAFETY: both paths are distinct, NUL-terminated, and owned by the test.
        assert_eq!(unsafe { libc::mkfifo(first_c_v1.as_ptr(), 0o600) }, 0);
        // SAFETY: both paths are distinct, NUL-terminated, and owned by the test.
        assert_eq!(unsafe { libc::mkfifo(second_c_v1.as_ptr(), 0o600) }, 0);
        let second_v1 = open_fifo_v1(&second_c_v1, libc::O_RDWR).expect("open second FIFO");
        assert_eq!(
            // SAFETY: immutable flags are set only on the two test-owned FIFOs.
            unsafe { libc::chflags(first_c_v1.as_ptr(), libc::UF_IMMUTABLE) },
            0
        );
        assert_eq!(
            // SAFETY: immutable flags are set only on the two test-owned FIFOs.
            unsafe { libc::chflags(second_c_v1.as_ptr(), libc::UF_IMMUTABLE) },
            0
        );
        verify_fifo_binding_v1(&second_c_v1, second_v1.as_fd())
            .expect("matching immutable FIFO binding");
        assert!(verify_fifo_binding_v1(&first_c_v1, second_v1.as_fd()).is_err());
        // SAFETY: cleanup clears flags only on the two test-owned FIFOs.
        unsafe { libc::chflags(first_c_v1.as_ptr(), 0) };
        // SAFETY: cleanup clears flags only on the two test-owned FIFOs.
        unsafe { libc::chflags(second_c_v1.as_ptr(), 0) };
    }
}
