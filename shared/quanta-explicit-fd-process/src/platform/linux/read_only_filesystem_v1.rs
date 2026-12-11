use super::{descriptor_error_v1, descriptor_identity_v1, duplicate_cloexec_v1, errno_v1};
use crate::pin::validate_cloexec_read_only_source_v1;
use crate::{ExplicitFdProcessErrorV1, PinnedWorkingDirectoryV1};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};

const EXECUTE: u64 = 1 << 0;
const READ_FILE: u64 = 1 << 2;
const READ_DIR: u64 = 1 << 3;
// Includes every ABI 3 filesystem right, including REFER and TRUNCATE. Only
// read rights and the explicit interpreter's execute right are ever granted.
const HANDLED_FILESYSTEM: u64 = (1 << 15) - 1;
const RULE_PATH_BENEATH: u32 = 1;

/// Extra filesystem access anchored at admitted, read-only descriptors. A
/// directory grants read access below it. Individual runtime files grant no
/// access to siblings. Use the interpreter role only for an ELF interpreter.
#[derive(Clone, Copy, Debug)]
pub enum LinuxFilesystemReadV1<'fd> {
    Directory(BorrowedFd<'fd>),
    File(BorrowedFd<'fd>),
    Interpreter(BorrowedFd<'fd>),
}

#[repr(C)]
struct RulesetAttr {
    handled_access_fs: u64,
}

#[repr(C, packed)]
struct PathBeneathAttr {
    allowed_access: u64,
    parent_fd: i32,
}

pub(crate) struct ReadOnlyFilesystemRulesetV1(OwnedFd);

impl ReadOnlyFilesystemRulesetV1 {
    pub(crate) fn prepare_v1(
        working_directory_v1: &PinnedWorkingDirectoryV1,
        admitted_v1: &[LinuxFilesystemReadV1<'_>],
    ) -> Result<Self, ExplicitFdProcessErrorV1> {
        let attributes = RulesetAttr {
            handled_access_fs: HANDLED_FILESYSTEM,
        };
        // SAFETY: the initialized structure is the UAPI prefix for ABI 3. A
        // kernel missing any handled right rejects this call before fork.
        let raw = unsafe {
            libc::syscall(
                libc::SYS_landlock_create_ruleset,
                &attributes as *const RulesetAttr,
                std::mem::size_of::<RulesetAttr>(),
                0_u32,
            )
        };
        if raw < 0 {
            return Err(descriptor_error_v1("landlock_create_ruleset_v1"));
        }
        // SAFETY: success returns a new CLOEXEC descriptor as a kernel int.
        let ruleset = unsafe { OwnedFd::from_raw_fd(raw as RawFd) };
        // Keep the ruleset clear of stdio even if the parent has closed fd 0–2.
        let policy = Self(duplicate_cloexec_v1(ruleset.as_fd())?);
        policy.add_v1(LinuxFilesystemReadV1::Directory(
            working_directory_v1.inner_v1.descriptor_v1.as_fd(),
        ))?;
        for rule in admitted_v1 {
            policy.add_v1(*rule)?;
        }
        Ok(policy)
    }

    pub(crate) fn descriptor_v1(&self) -> RawFd {
        self.0.as_raw_fd()
    }

    fn add_v1(&self, rule: LinuxFilesystemReadV1<'_>) -> Result<(), ExplicitFdProcessErrorV1> {
        let (descriptor, access, directory) = match rule {
            LinuxFilesystemReadV1::Directory(fd) => (fd, READ_DIR | READ_FILE, true),
            LinuxFilesystemReadV1::File(fd) => (fd, READ_FILE, false),
            LinuxFilesystemReadV1::Interpreter(fd) => (fd, READ_FILE | EXECUTE, false),
        };
        validate_cloexec_read_only_source_v1(descriptor)?;
        let identity = descriptor_identity_v1(descriptor)?;
        if (directory && !identity.directory_v1) || (!directory && !identity.regular_file_v1) {
            return Err(ExplicitFdProcessErrorV1::DescriptorOperation {
                operation_v1: "landlock_path_descriptor_v1",
                errno_v1: libc::EINVAL,
            });
        }
        let attributes = PathBeneathAttr {
            allowed_access: access,
            parent_fd: descriptor.as_raw_fd(),
        };
        // SAFETY: both descriptors are open for the syscall, and the pointer
        // refers to the packed path-beneath UAPI structure.
        if unsafe {
            libc::syscall(
                libc::SYS_landlock_add_rule,
                self.descriptor_v1(),
                RULE_PATH_BENEATH,
                &attributes as *const PathBeneathAttr,
                0_u32,
            )
        } < 0
        {
            return Err(descriptor_error_v1("landlock_add_rule_v1"));
        }
        Ok(())
    }
}

/// Apply the rules to the calling thread and to children. This introduces no
/// child-side allocation and is intended for the launcher after fork.
///
/// # Safety
/// `ruleset_v1` is an open, parent-prepared Landlock ruleset descriptor.
pub(super) unsafe fn restrict_v1(ruleset_v1: RawFd) -> Result<(), i32> {
    // SAFETY: both operations act on the current thread; the descriptor and
    // flags are valid for the raw syscall.
    if unsafe {
        libc::prctl(
            libc::PR_SET_NO_NEW_PRIVS,
            1 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
        ) != 0
            || libc::syscall(libc::SYS_landlock_restrict_self, ruleset_v1, 0_u32) != 0
    } {
        return Err(errno_v1());
    }
    Ok(())
}

const _: () = {
    assert!(std::mem::size_of::<RulesetAttr>() == 8);
    assert!(std::mem::size_of::<PathBeneathAttr>() == 12);
    assert!(std::mem::offset_of!(PathBeneathAttr, parent_fd) == 8);
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File, OpenOptions};
    use std::os::unix::fs::symlink;

    #[test]
    #[ignore = "requires enabled Linux Landlock ABI 3 or later"]
    fn read_only_filesystem_admits_pinned_reads_and_denies_escape_and_truncation_v1() {
        let fixture = tempfile::tempdir().expect("filesystem fixture");
        let worktree = fixture.path().join("worktree");
        fs::create_dir(&worktree).expect("create worktree");
        let inside = worktree.join("config");
        let outside = fixture.path().join("outside");
        let escape = worktree.join("escape");
        let exact_file = fixture.path().join("runtime-data");
        fs::write(&inside, b"inside").expect("write config");
        fs::write(&outside, b"outside").expect("write outside input");
        fs::write(&exact_file, b"runtime-data").expect("write admitted runtime file");
        symlink(&outside, &escape).expect("write escaping symlink");
        let cwd = PinnedWorkingDirectoryV1::try_pin_v1(File::open(worktree).expect("open cwd"))
            .expect("pin cwd");
        let runtime = File::open(&exact_file).expect("open exact runtime file");
        let policy = ReadOnlyFilesystemRulesetV1::prepare_v1(
            &cwd,
            &[LinuxFilesystemReadV1::File(runtime.as_fd())],
        )
        .expect("prepare complete filesystem policy");
        let parent_inside = inside.clone();
        std::thread::spawn(move || {
            // SAFETY: only this disposable thread is restricted. The prepared
            // ruleset stays open until the syscall completes.
            unsafe { restrict_v1(policy.descriptor_v1()) }.expect("restrict test thread");
            assert_eq!(fs::read(&inside).expect("read config"), b"inside");
            assert_eq!(
                fs::read(exact_file).expect("read runtime file"),
                b"runtime-data"
            );
            for ungranted in [outside, escape] {
                assert_eq!(
                    File::open(ungranted)
                        .expect_err("outside denied")
                        .raw_os_error(),
                    Some(libc::EACCES)
                );
            }
            let error = OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(&inside)
                .expect_err("truncate denied");
            assert_eq!(error.raw_os_error(), Some(libc::EACCES));
        })
        .join()
        .expect("isolated filesystem checks");
        assert_eq!(
            fs::read(parent_inside).expect("read unchanged config"),
            b"inside"
        );
    }
}
