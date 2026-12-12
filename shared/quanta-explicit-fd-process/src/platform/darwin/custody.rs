mod custody_io;
mod launch_image;

use super::namespace_cleanup::{cleanup_owned_namespace_v1, unlink_owned_entry_v1};
use super::{custody_error_v1, descriptor_identity_v1, DescriptorIdentityV1};
use crate::pin::validate_cloexec_read_only_source_v1;
use crate::ExplicitFdProcessErrorV1;
use custody_io::{copy_exact_bytes_v1, sync_descriptor_v1, verify_custody_sha256_v1};
use std::ffi::{CStr, CString};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;

pub(crate) use launch_image::DarwinEphemeralLaunchImageV1;

const CUSTODY_FILE_NAME_V1: &[u8] = b"image\0";

#[derive(Debug)]
pub(crate) struct DarwinAnonymousCustodyV1 {
    file_v1: OwnedFd,
    file_identity_v1: DescriptorIdentityV1,
}

impl DarwinAnonymousCustodyV1 {
    pub(crate) fn try_copy_v1(
        source_v1: BorrowedFd<'_>,
        size_v1: u64,
        expected_sha256_v1: &str,
    ) -> Result<Self, ExplicitFdProcessErrorV1> {
        let (writer_v1, reader_v1) = anonymous_custody_file_v1()?;
        // Both descriptors refer to the unlinked inode. Seal it before closing
        // the construction writer and accepting the digest.
        copy_exact_bytes_v1(source_v1, writer_v1.as_fd(), size_v1)?;
        // SAFETY: modify only the anonymous custody inode held by the writer.
        if unsafe { libc::fchmod(writer_v1.as_raw_fd(), 0o400) } != 0 {
            return Err(custody_error_v1("fchmod_custody_v1"));
        }
        let flags_v1 = descriptor_stat_v1(writer_v1.as_fd())?.st_flags;
        // SAFETY: seal only the owned, already unlinked inode, preserving its other flags.
        if unsafe { libc::fchflags(writer_v1.as_raw_fd(), flags_v1 | libc::UF_IMMUTABLE) } != 0 {
            return Err(custody_error_v1("fchflags_anonymous_custody_v1"));
        }
        sync_descriptor_v1(writer_v1.as_fd(), "fsync_custody_bytes_v1")?;
        drop(writer_v1);

        let identity_v1 = descriptor_identity_v1(reader_v1.as_fd())?;
        if identity_v1.size_v1 != size_v1 {
            return Err(ExplicitFdProcessErrorV1::ExecutableIdentityDrift);
        }
        let custody_v1 = Self {
            file_v1: reader_v1,
            file_identity_v1: identity_v1,
        };
        custody_v1.verify_v1()?;
        verify_custody_sha256_v1(custody_v1.descriptor_v1(), size_v1, expected_sha256_v1)?;
        Ok(custody_v1)
    }

    pub(crate) fn descriptor_v1(&self) -> BorrowedFd<'_> {
        self.file_v1.as_fd()
    }

    pub(crate) fn size_v1(&self) -> u64 {
        self.file_identity_v1.size_v1
    }

    pub(crate) fn verify_v1(&self) -> Result<(), ExplicitFdProcessErrorV1> {
        let file_v1 = self.file_v1.as_fd();
        validate_cloexec_read_only_source_v1(file_v1)?;
        let stat_v1 = descriptor_stat_v1(file_v1)?;
        if descriptor_identity_v1(file_v1)? != self.file_identity_v1
            || !self.file_identity_v1.regular_file_v1
            || self.file_identity_v1.size_v1 == 0
            || self.file_identity_v1.mode_v1 & 0o777 != 0o400
            || stat_v1.st_nlink != 0
            || stat_v1.st_flags & libc::UF_IMMUTABLE == 0
        {
            return Err(ExplicitFdProcessErrorV1::ExecutableIdentityDrift);
        }
        Ok(())
    }
}

struct EmptyCustodyStageV1 {
    path_v1: CString,
    directory_v1: OwnedFd,
    writer_v1: Option<OwnedFd>,
}

impl EmptyCustodyStageV1 {
    fn cleanup_v1(&self) {
        cleanup_owned_namespace_v1(
            &self.path_v1,
            self.directory_v1.as_fd(),
            &[(c"image", self.writer_v1.as_ref().map(AsFd::as_fd))],
        );
    }
}

impl Drop for EmptyCustodyStageV1 {
    fn drop(&mut self) {
        self.cleanup_v1();
    }
}

fn anonymous_custody_file_v1() -> Result<(OwnedFd, OwnedFd), ExplicitFdProcessErrorV1> {
    let path_v1 = create_private_directory_v1()?;
    let directory_v1 = open_directory_v1(&path_v1)?;
    let mut stage_v1 = EmptyCustodyStageV1 {
        path_v1,
        directory_v1,
        writer_v1: None,
    };
    stage_v1.writer_v1 = Some(create_custody_file_v1(stage_v1.directory_v1.as_fd())?);
    let reader_v1 = open_custody_file_v1(stage_v1.directory_v1.as_fd())?;
    let writer_v1 = stage_v1
        .writer_v1
        .as_ref()
        .ok_or_else(|| custody_error_v1("custody_writer_missing_v1"))?;
    let initial_v1 = descriptor_identity_v1(writer_v1.as_fd())?;
    if !initial_v1.regular_file_v1
        || initial_v1.size_v1 != 0
        || initial_v1 != descriptor_identity_v1(reader_v1.as_fd())?
    {
        return Err(ExplicitFdProcessErrorV1::ExecutableIdentityDrift);
    }
    if !unlink_owned_entry_v1(stage_v1.directory_v1.as_fd(), c"image", writer_v1.as_fd())
        || link_count_v1(writer_v1.as_fd())? != 0
        || link_count_v1(reader_v1.as_fd())? != 0
    {
        return Err(ExplicitFdProcessErrorV1::ExecutableIdentityDrift);
    }
    let writer_v1 = stage_v1
        .writer_v1
        .take()
        .ok_or_else(|| custody_error_v1("custody_writer_missing_v1"))?;
    sync_descriptor_v1(
        stage_v1.directory_v1.as_fd(),
        "fsync_unlinked_custody_stage_v1",
    )?;
    Ok((writer_v1, reader_v1))
}

fn link_count_v1(file_v1: BorrowedFd<'_>) -> Result<libc::nlink_t, ExplicitFdProcessErrorV1> {
    Ok(descriptor_stat_v1(file_v1)?.st_nlink)
}

fn descriptor_stat_v1(file_v1: BorrowedFd<'_>) -> Result<libc::stat, ExplicitFdProcessErrorV1> {
    let mut stat_v1 = MaybeUninit::<libc::stat>::uninit();
    // SAFETY: fstat initializes the output on success; the descriptor is live.
    if unsafe { libc::fstat(file_v1.as_raw_fd(), stat_v1.as_mut_ptr()) } != 0 {
        return Err(custody_error_v1("fstat_anonymous_custody_v1"));
    }
    // SAFETY: fstat initialized stat_v1.
    Ok(unsafe { stat_v1.assume_init() })
}

fn create_private_directory_v1() -> Result<CString, ExplicitFdProcessErrorV1> {
    let mut template_v1 = std::env::temp_dir();
    template_v1.push("quanta-explicit-fd.XXXXXX");
    let mut bytes_v1 = template_v1.as_os_str().as_bytes().to_vec();
    bytes_v1.push(0);
    // SAFETY: mkdtemp mutates the writable NUL-terminated template buffer.
    let result_v1 = unsafe { libc::mkdtemp(bytes_v1.as_mut_ptr().cast()) };
    if result_v1.is_null() {
        return Err(custody_error_v1("mkdtemp_custody_v1"));
    }
    bytes_v1.pop();
    CString::new(bytes_v1).map_err(|_| ExplicitFdProcessErrorV1::InvalidCString {
        field_v1: "Darwin custody path",
    })
}

fn open_directory_v1(path_v1: &CStr) -> Result<OwnedFd, ExplicitFdProcessErrorV1> {
    // SAFETY: path is NUL-terminated and open atomically applies CLOEXEC.
    let raw_v1 = unsafe {
        libc::open(
            path_v1.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
        )
    };
    owned_fd_v1(raw_v1, "open_custody_directory_v1")
}

fn create_custody_file_v1(
    directory_v1: BorrowedFd<'_>,
) -> Result<OwnedFd, ExplicitFdProcessErrorV1> {
    // SAFETY: openat is rooted at the private directory and O_EXCL/O_NOFOLLOW
    // prevent reuse or symlink substitution.
    let raw_v1 = unsafe {
        libc::openat(
            directory_v1.as_raw_fd(),
            CUSTODY_FILE_NAME_V1.as_ptr().cast(),
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_CLOEXEC | libc::O_NOFOLLOW,
            0o600,
        )
    };
    owned_fd_v1(raw_v1, "openat_create_custody_file_v1")
}

fn open_custody_file_v1(directory_v1: BorrowedFd<'_>) -> Result<OwnedFd, ExplicitFdProcessErrorV1> {
    // SAFETY: openat is rooted at the private directory and keeps the reader CLOEXEC.
    let raw_v1 = unsafe {
        libc::openat(
            directory_v1.as_raw_fd(),
            CUSTODY_FILE_NAME_V1.as_ptr().cast(),
            libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
        )
    };
    owned_fd_v1(raw_v1, "openat_read_custody_file_v1")
}

fn owned_fd_v1(
    raw_v1: i32,
    operation_v1: &'static str,
) -> Result<OwnedFd, ExplicitFdProcessErrorV1> {
    if raw_v1 < 0 {
        return Err(custody_error_v1(operation_v1));
    }
    // SAFETY: successful open/openat returned a fresh descriptor.
    Ok(unsafe { OwnedFd::from_raw_fd(raw_v1) })
}

fn path_identity_v1(path_v1: &CStr) -> Result<DescriptorIdentityV1, ExplicitFdProcessErrorV1> {
    let mut stat_v1 = MaybeUninit::<libc::stat>::uninit();
    // SAFETY: lstat initializes stat on success and does not follow symlinks.
    if unsafe { libc::lstat(path_v1.as_ptr(), stat_v1.as_mut_ptr()) } != 0 {
        return Err(custody_error_v1("lstat_custody_v1"));
    }
    // SAFETY: successful lstat initialized the value.
    let stat_v1 = unsafe { stat_v1.assume_init() };
    Ok(DescriptorIdentityV1 {
        device_v1: u64::try_from(stat_v1.st_dev)
            .map_err(|_| ExplicitFdProcessErrorV1::ExecutableIdentityDrift)?,
        inode_v1: stat_v1.st_ino,
        size_v1: u64::try_from(stat_v1.st_size)
            .map_err(|_| ExplicitFdProcessErrorV1::ExecutableIdentityDrift)?,
        mode_v1: u32::from(stat_v1.st_mode),
        modified_seconds_v1: stat_v1.st_mtime,
        modified_nanoseconds_v1: stat_v1.st_mtime_nsec,
        changed_seconds_v1: stat_v1.st_ctime,
        changed_nanoseconds_v1: stat_v1.st_ctime_nsec,
        regular_file_v1: stat_v1.st_mode & libc::S_IFMT == libc::S_IFREG,
        directory_v1: stat_v1.st_mode & libc::S_IFMT == libc::S_IFDIR,
    })
}

#[cfg(test)]
mod tests {
    use super::{link_count_v1, DarwinAnonymousCustodyV1};
    use sha2::{Digest, Sha256};
    use std::fs::{self, File, OpenOptions};
    use std::io;
    use std::os::fd::{AsFd, AsRawFd};
    use std::os::unix::process::ExitStatusExt as _;
    use std::process::Command;
    use std::time::{Duration, Instant};

    const READY_PATH_V1: &str = "QUANTA_DARWIN_ANONYMOUS_CUSTODY_READY_V1";

    #[test]
    fn populated_darwin_custody_leaves_no_named_file_after_owner_kill_v1(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let root_v1 = tempfile::tempdir()?;
        let scratch_v1 = root_v1.path().join("scratch");
        fs::create_dir(&scratch_v1)?;
        let ready_v1 = root_v1.path().join("ready");
        let mut child_v1 = Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "platform::darwin::custody::tests::hold_anonymous_custody_until_killed_v1",
                "--ignored",
            ])
            .env("TMPDIR", &scratch_v1)
            .env(READY_PATH_V1, &ready_v1)
            .spawn()?;
        let observed_v1 = (|| -> io::Result<()> {
            let deadline_v1 = Instant::now() + Duration::from_secs(10);
            while !ready_v1.try_exists()? {
                if let Some(status_v1) = child_v1.try_wait()? {
                    return Err(io::Error::other(format!(
                        "custody holder exited {status_v1}"
                    )));
                }
                if Instant::now() >= deadline_v1 {
                    return Err(io::Error::other("custody holder did not become ready"));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            if fs::read_dir(&scratch_v1)?.next().transpose()?.is_some() {
                return Err(io::Error::other("a populated custody file is still named"));
            }
            Ok(())
        })();
        let killed_v1 = child_v1.kill();
        let status_v1 = child_v1.wait()?;
        observed_v1?;
        killed_v1?;
        assert_eq!(status_v1.signal(), Some(libc::SIGKILL));
        assert!(fs::read_dir(scratch_v1)?.next().transpose()?.is_none());
        Ok(())
    }

    #[test]
    #[ignore = "subprocess-only test helper"]
    fn hold_anonymous_custody_until_killed_v1() -> Result<(), Box<dyn std::error::Error>> {
        let ready_v1 = std::env::var_os(READY_PATH_V1).expect("custody holder marker");
        let source_path_v1 = "/bin/cat";
        let source_v1 = File::open(source_path_v1)?;
        let bytes_v1 = fs::read(source_path_v1)?;
        let digest_v1 = format!("{:x}", Sha256::digest(&bytes_v1));
        let custody_v1 = DarwinAnonymousCustodyV1::try_copy_v1(
            source_v1.as_fd(),
            u64::try_from(bytes_v1.len())?,
            &digest_v1,
        )?;
        assert_eq!(link_count_v1(custody_v1.descriptor_v1())?, 0);
        let fd_path_v1 = format!("/dev/fd/{}", custody_v1.descriptor_v1().as_raw_fd());
        let reopened_v1 = File::open(&fd_path_v1)?;
        assert_eq!(link_count_v1(reopened_v1.as_fd())?, 0);
        let denied_v1 = OpenOptions::new()
            .write(true)
            .open(fd_path_v1)
            .expect_err("a custody reader must not reopen writable");
        assert_eq!(denied_v1.kind(), io::ErrorKind::PermissionDenied);
        fs::write(ready_v1, b"ready")?;
        std::thread::sleep(Duration::from_secs(15));
        custody_v1.verify_v1()?;
        Err("custody holder was not killed".into())
    }
}
