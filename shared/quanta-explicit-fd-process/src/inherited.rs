use crate::{platform, ExplicitFdProcessErrorV1};
use std::fs::File;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::net::{UnixDatagram, UnixStream};

/// Safely duplicate an explicit child pipe mapping into an owned CLOEXEC file.
///
/// This is a child-entry boundary, not a generic raw-FD ownership conversion.
/// The inherited descriptor remains process-owned and is never wrapped or
/// closed here; the returned file owns a fresh `F_DUPFD_CLOEXEC` duplicate.
/// Requiring the inherited descriptor itself to be non-CLOEXEC distinguishes
/// the explicit child mapping produced by this crate from parent sources.
pub fn try_duplicate_inherited_read_pipe_v1(
    raw_fd_v1: RawFd,
) -> Result<File, ExplicitFdProcessErrorV1> {
    if raw_fd_v1 < 3 {
        return Err(ExplicitFdProcessErrorV1::InvalidInheritedDescriptor);
    }
    Ok(File::from(platform::duplicate_inherited_read_pipe_v1(
        raw_fd_v1,
    )?))
}

/// Safely duplicate an explicit child control socket into owned CLOEXEC custody.
///
/// This boundary accepts only a connected Unix datagram socket deliberately
/// inherited across exec. The inherited descriptor stays process-owned but is
/// immediately resealed `FD_CLOEXEC`; the returned socket owns a fresh
/// `F_DUPFD_CLOEXEC` duplicate. Stream sockets,
/// unconnected datagram sockets, non-Unix sockets, and ambient CLOEXEC
/// descriptors fail closed.
pub fn try_duplicate_inherited_unix_datagram_v1(
    raw_fd_v1: RawFd,
) -> Result<UnixDatagram, ExplicitFdProcessErrorV1> {
    duplicate_inherited_v1(
        raw_fd_v1,
        ExplicitFdProcessErrorV1::InvalidInheritedUnixDatagramDescriptor,
        |fd| is_connected_unix_socket_v1(fd, libc::SOCK_DGRAM),
    )
    .map(UnixDatagram::from)
}

/// Import a connected Unix stream that was explicitly inherited across exec.
pub fn try_duplicate_inherited_unix_stream_v1(
    raw_fd_v1: RawFd,
) -> Result<UnixStream, ExplicitFdProcessErrorV1> {
    duplicate_inherited_v1(
        raw_fd_v1,
        ExplicitFdProcessErrorV1::InvalidInheritedUnixStreamDescriptor,
        |fd| is_connected_unix_socket_v1(fd, libc::SOCK_STREAM),
    )
    .map(UnixStream::from)
}

/// Import an independently supplied, read-only installation directory.
#[cfg(target_os = "linux")]
pub fn try_duplicate_inherited_read_only_directory_v1(
    raw_fd_v1: RawFd,
) -> Result<File, ExplicitFdProcessErrorV1> {
    duplicate_inherited_v1(
        raw_fd_v1,
        ExplicitFdProcessErrorV1::InvalidInheritedDescriptor,
        |fd| {
            let mut metadata = MaybeUninit::<libc::stat>::uninit();
            // SAFETY: fstat initializes the structure on success.
            if unsafe { libc::fstat(fd.as_raw_fd(), metadata.as_mut_ptr()) } != 0 {
                return false;
            }
            // SAFETY: fstat succeeded.
            let metadata = unsafe { metadata.assume_init() };
            metadata.st_mode & libc::S_IFMT == libc::S_IFDIR
                && platform::descriptor_is_read_only_v1(fd).is_ok_and(|read_only| read_only)
        },
    )
    .map(File::from)
}

/// Duplicates one explicit inherited read-write regular file into owned
/// CLOEXEC custody and reseals the process-owned inherited descriptor.
pub fn try_duplicate_inherited_regular_file_v1(
    raw_fd_v1: RawFd,
) -> Result<File, ExplicitFdProcessErrorV1> {
    duplicate_inherited_v1(
        raw_fd_v1,
        ExplicitFdProcessErrorV1::InvalidInheritedRegularFileDescriptor,
        |fd| validate_retained_regular_file_v1(fd).is_ok(),
    )
    .map(File::from)
}

/// Import an optional explicitly mapped regular file. Only `EBADF` means the
/// child mapping is absent; a present but malformed descriptor is a refusal.
pub fn try_duplicate_optional_inherited_regular_file_v1(
    raw_fd_v1: RawFd,
) -> Result<Option<File>, ExplicitFdProcessErrorV1> {
    if raw_fd_v1 < 3 {
        return Err(ExplicitFdProcessErrorV1::InvalidInheritedRegularFileDescriptor);
    }
    // SAFETY: F_GETFD only inspects the process-owned descriptor. The optional
    // probe never assumes ownership; the mandatory importer performs all
    // descriptor checks and creates the owned CLOEXEC duplicate.
    if unsafe { libc::fcntl(raw_fd_v1, libc::F_GETFD) } < 0 {
        return match std::io::Error::last_os_error().raw_os_error() {
            Some(libc::EBADF) => Ok(None),
            _ => Err(ExplicitFdProcessErrorV1::InvalidInheritedRegularFileDescriptor),
        };
    }
    try_duplicate_inherited_regular_file_v1(raw_fd_v1).map(Some)
}

/// Duplicates one explicit inherited read-only regular file into owned
/// CLOEXEC custody and reseals the process-owned inherited descriptor.
/// The parent maps it through `with_pinned_read_only_file_v1`.
pub fn try_duplicate_inherited_read_only_regular_file_v1(
    raw_fd_v1: RawFd,
) -> Result<File, ExplicitFdProcessErrorV1> {
    duplicate_inherited_v1(
        raw_fd_v1,
        ExplicitFdProcessErrorV1::InvalidInheritedReadOnlyRegularFileDescriptor,
        |fd| {
            platform::descriptor_identity_v1(fd).is_ok_and(|identity| identity.regular_file_v1)
                && platform::descriptor_is_read_only_v1(fd).is_ok_and(|read_only| read_only)
        },
    )
    .map(File::from)
}

fn duplicate_inherited_v1(
    raw: RawFd,
    invalid: ExplicitFdProcessErrorV1,
    validate: impl FnOnce(BorrowedFd<'_>) -> bool,
) -> Result<OwnedFd, ExplicitFdProcessErrorV1> {
    if raw < 3 {
        return Err(invalid);
    }
    // SAFETY: fcntl inspects a numeric descriptor and returns EBADF for a
    // missing inheritance slot. The raw input is never a Rust FD borrow.
    let flags = unsafe { libc::fcntl(raw, libc::F_GETFD) };
    if flags < 0 || flags & libc::FD_CLOEXEC != 0 {
        return Err(invalid);
    }
    // SAFETY: F_DUPFD_CLOEXEC returns a new owned descriptor on success.
    let duplicate = unsafe { libc::fcntl(raw, libc::F_DUPFD_CLOEXEC, 3) };
    if duplicate < 0 {
        return Err(invalid);
    }
    // SAFETY: only the successful duplication above transfers this FD.
    let duplicate = unsafe { OwnedFd::from_raw_fd(duplicate) };
    if !validate(duplicate.as_fd()) {
        return Err(invalid);
    }
    // SAFETY: reseal the numeric child-entry descriptor without owning it.
    if unsafe { libc::fcntl(raw, libc::F_SETFD, flags | libc::FD_CLOEXEC) } < 0 {
        return Err(invalid);
    }
    Ok(duplicate)
}

pub(crate) fn validate_retained_regular_file_v1(
    descriptor_v1: BorrowedFd<'_>,
) -> Result<(), ExplicitFdProcessErrorV1> {
    if !platform::descriptor_identity_v1(descriptor_v1)?.regular_file_v1 {
        return Err(ExplicitFdProcessErrorV1::InvalidRetainedRegularFileDescriptor);
    }
    // SAFETY: F_GETFL only observes the live borrowed descriptor.
    let flags_v1 = unsafe { libc::fcntl(descriptor_v1.as_raw_fd(), libc::F_GETFL) };
    if flags_v1 < 0 || flags_v1 & libc::O_ACCMODE != libc::O_RDWR {
        return Err(ExplicitFdProcessErrorV1::InvalidRetainedRegularFileDescriptor);
    }
    Ok(())
}

pub(crate) fn validate_connected_unix_datagram_v1(
    descriptor_v1: BorrowedFd<'_>,
) -> Result<(), ExplicitFdProcessErrorV1> {
    if is_connected_unix_socket_v1(descriptor_v1, libc::SOCK_DGRAM) {
        Ok(())
    } else {
        Err(ExplicitFdProcessErrorV1::InvalidInheritedUnixDatagramDescriptor)
    }
}

fn is_connected_unix_socket_v1(descriptor_v1: BorrowedFd<'_>, socket_kind: libc::c_int) -> bool {
    let mut socket_type_v1: libc::c_int = 0;
    let mut socket_type_len_v1 = std::mem::size_of::<libc::c_int>() as libc::socklen_t;
    // SAFETY: the value and length pointers name initialized writable storage.
    let socket_type_result_v1 = unsafe {
        libc::getsockopt(
            descriptor_v1.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_TYPE,
            std::ptr::addr_of_mut!(socket_type_v1).cast(),
            &mut socket_type_len_v1,
        )
    };
    if socket_type_result_v1 != 0
        || socket_type_len_v1 as usize != std::mem::size_of::<libc::c_int>()
        || socket_type_v1 != socket_kind
    {
        return false;
    }

    let mut peer_v1 = MaybeUninit::<libc::sockaddr_storage>::zeroed();
    let mut peer_len_v1 = std::mem::size_of::<libc::sockaddr_storage>() as libc::socklen_t;
    // SAFETY: getpeername writes at most peer_len_v1 bytes into peer_v1 and
    // initializes peer_len_v1 on success.
    let peer_result_v1 = unsafe {
        libc::getpeername(
            descriptor_v1.as_raw_fd(),
            peer_v1.as_mut_ptr().cast(),
            &mut peer_len_v1,
        )
    };
    if peer_result_v1 != 0
        || peer_len_v1 < std::mem::size_of::<libc::sa_family_t>() as libc::socklen_t
    {
        return false;
    }
    // SAFETY: successful getpeername initialized at least the family field.
    let peer_v1 = unsafe { peer_v1.assume_init() };
    i32::from(peer_v1.ss_family) == libc::AF_UNIX
}
