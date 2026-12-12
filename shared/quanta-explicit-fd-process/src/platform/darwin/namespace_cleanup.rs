use std::ffi::CStr;
use std::mem::MaybeUninit;
use std::os::fd::{AsRawFd, BorrowedFd};

pub(super) fn cleanup_owned_namespace_v1(
    path: &CStr,
    directory: BorrowedFd<'_>,
    entries: &[(&CStr, Option<BorrowedFd<'_>>)],
) {
    if !matches_directory(path, directory)
        || entries
            .iter()
            .filter_map(|(name, file)| file.map(|file| (*name, file)))
            .any(|(name, file)| !matches_entry(directory, name, file))
        || !clear_user_immutable(directory)
    {
        return;
    }

    for (name, file) in entries {
        let Some(file) = *file else { continue };
        if !unlink_owned_entry_v1(directory, name, file) {
            return;
        }
    }
    if matches_directory(path, directory) {
        // SAFETY: the live path still names the owned directory. rmdir only removes empty dirs.
        unsafe { libc::rmdir(path.as_ptr()) };
    }
}

pub(super) fn unlink_owned_entry_v1(
    directory: BorrowedFd<'_>,
    name: &CStr,
    file: BorrowedFd<'_>,
) -> bool {
    if !matches_entry(directory, name, file)
        || !clear_user_immutable(file)
        || !matches_entry(directory, name, file)
    {
        return false;
    }
    // SAFETY: the entry was checked against the held file in the owned directory.
    unsafe { libc::unlinkat(directory.as_raw_fd(), name.as_ptr(), 0) == 0 }
}

fn matches_entry(directory: BorrowedFd<'_>, name: &CStr, file: BorrowedFd<'_>) -> bool {
    let Some(owned) = descriptor_stat(file) else {
        return false;
    };
    let mut current = MaybeUninit::<libc::stat>::uninit();
    // SAFETY: directory is live, name is NUL-terminated and fstatat initializes the buffer.
    let ok = unsafe {
        libc::fstatat(
            directory.as_raw_fd(),
            name.as_ptr(),
            current.as_mut_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    } == 0;
    // SAFETY: fstatat initialized the buffer on success.
    ok && owned.st_nlink == 1 && same_node(&owned, &unsafe { current.assume_init() })
}

fn matches_directory(path: &CStr, directory: BorrowedFd<'_>) -> bool {
    let Some(owned) = descriptor_stat(directory) else {
        return false;
    };
    let mut current = MaybeUninit::<libc::stat>::uninit();
    // SAFETY: path is NUL-terminated and lstat initializes the buffer on success.
    let ok = unsafe { libc::lstat(path.as_ptr(), current.as_mut_ptr()) } == 0;
    // SAFETY: lstat initialized the buffer on success.
    ok && same_node(&owned, &unsafe { current.assume_init() })
}

fn descriptor_stat(file: BorrowedFd<'_>) -> Option<libc::stat> {
    let mut stat = MaybeUninit::<libc::stat>::uninit();
    // SAFETY: fstat writes into the buffer for the live descriptor.
    let ok = unsafe { libc::fstat(file.as_raw_fd(), stat.as_mut_ptr()) } == 0;
    // SAFETY: success initialized the buffer.
    ok.then(|| unsafe { stat.assume_init() })
}

fn same_node(owned: &libc::stat, current: &libc::stat) -> bool {
    owned.st_dev == current.st_dev
        && owned.st_ino == current.st_ino
        && owned.st_mode & libc::S_IFMT == current.st_mode & libc::S_IFMT
}

fn clear_user_immutable(file: BorrowedFd<'_>) -> bool {
    let Some(stat) = descriptor_stat(file) else {
        return false;
    };
    if stat.st_flags & libc::UF_IMMUTABLE == 0 {
        return true;
    }
    // SAFETY: modify only the immutable bit on the live, caller-owned descriptor.
    unsafe { libc::fchflags(file.as_raw_fd(), stat.st_flags & !libc::UF_IMMUTABLE) == 0 }
}

#[cfg(test)]
mod tests {
    use super::cleanup_owned_namespace_v1;
    use std::ffi::CString;
    use std::fs::{self, File};
    use std::os::fd::AsFd;
    use std::os::unix::ffi::OsStrExt;

    #[test]
    fn cleanup_preserves_replaced_entry_and_directory_names_v1() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        let directory = root.path().join("namespace");
        let held_directory = root.path().join("held-namespace");
        fs::create_dir(&directory)?;
        let directory_fd = File::open(&directory)?;
        let path = CString::new(directory.as_os_str().as_bytes()).expect("namespace path");
        let entry = directory.join("image");
        let held_entry = directory.join("held-image");
        fs::write(&entry, b"owned bytes")?;
        let file = File::open(&entry)?;
        let bindings = [(c"image", Some(file.as_fd()))];

        fs::rename(&entry, &held_entry)?;
        fs::write(&entry, b"foreign entry")?;
        cleanup_owned_namespace_v1(&path, directory_fd.as_fd(), &bindings);
        assert_eq!(fs::read(&entry)?, b"foreign entry");
        assert_eq!(fs::read(&held_entry)?, b"owned bytes");
        fs::remove_file(&entry)?;
        fs::rename(&held_entry, &entry)?;

        fs::rename(&directory, &held_directory)?;
        fs::create_dir(&directory)?;
        cleanup_owned_namespace_v1(&path, directory_fd.as_fd(), &bindings);
        assert!(
            directory.is_dir(),
            "cleanup removed the replacement directory"
        );
        assert_eq!(fs::read(held_directory.join("image"))?, b"owned bytes");

        fs::remove_dir(&directory)?;
        fs::rename(&held_directory, &directory)?;
        cleanup_owned_namespace_v1(&path, directory_fd.as_fd(), &bindings);
        assert!(!directory.exists());
        Ok(())
    }
}
