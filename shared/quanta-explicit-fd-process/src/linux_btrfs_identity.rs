use std::{
    io,
    os::fd::{AsRawFd, BorrowedFd},
};

/// Verify a read-only Btrfs subvolume root and return the Source retention wire
/// identity: little-endian tree ID, snapshot UUID, parent UUID and generation.
pub fn read_linux_btrfs_snapshot_identity_v1(fd: BorrowedFd<'_>) -> io::Result<[u8; 48]> {
    let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: the borrowed descriptor stays open and fstat initializes stat.
    if unsafe { libc::fstat(fd.as_raw_fd(), stat.as_mut_ptr()) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: fstat succeeded.
    let stat = unsafe { stat.assume_init() };
    if stat.st_mode & libc::S_IFMT != libc::S_IFDIR || stat.st_ino != 256 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "expected a Btrfs root",
        ));
    }
    let mut flags = 0_u64;
    let mut info = [0_u64; 63];
    // SAFETY: the ioctl output buffers have the exact sizes and alignment
    // of the Linux Btrfs UAPI. Only initialized integer and byte data is read.
    if unsafe { libc::ioctl(fd.as_raw_fd(), libc::_IOR::<u64>(0x94, 25) as _, &mut flags) } < 0
        || unsafe {
            libc::ioctl(
                fd.as_raw_fd(),
                libc::_IOR::<[u64; 63]>(0x94, 60) as _,
                info.as_mut_ptr(),
            )
        } < 0
    {
        return Err(io::Error::last_os_error());
    }
    if flags & (1 << 1) == 0 || info[0] == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "expected a read-only Btrfs snapshot",
        ));
    }
    let mut identity = [0_u8; 48];
    identity[..8].copy_from_slice(&info[0].to_le_bytes());
    for (bytes, field) in identity[8..40].chunks_exact_mut(8).zip(&info[37..41]) {
        bytes.copy_from_slice(&field.to_ne_bytes());
    }
    identity[40..].copy_from_slice(&info[35].to_le_bytes());
    if identity[8..24] == [0; 16] || identity[24..40] == [0; 16] {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "missing Btrfs snapshot lineage",
        ));
    }
    Ok(identity)
}
