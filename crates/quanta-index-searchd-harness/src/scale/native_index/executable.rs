//! Bind repeated daemon launches to one observed path and file content.
//! Linux and macOS commands launch the immutable bytes retained at capture.

#[cfg(not(target_os = "macos"))]
use std::process::Command;
#[cfg(target_os = "macos")]
use std::{ffi::OsString, os::fd::AsFd as _};
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::Read as _,
    os::unix::fs::{MetadataExt as _, OpenOptionsExt as _},
    path::{Path, PathBuf},
};

#[cfg(not(target_os = "macos"))]
use crate::product_xfs::ProductXfsProfile;
use anyhow::{Context as _, Result, ensure};
use nix::fcntl::OFlag;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use quanta_explicit_fd_process::PinnedExecutableV1;
#[cfg(target_os = "macos")]
use quanta_explicit_fd_process::{ExplicitFdChildV1, ExplicitFdSpawnRequestV1};
use sha2::{Digest as _, Sha256};

const HASH_BUFFER_BYTES: usize = 8 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FileIdentity {
    device: u64,
    inode: u64,
    mode: u32,
    links: u64,
    owner: u32,
    group: u32,
    size: u64,
    modified_seconds: i64,
    modified_nanos: i64,
    changed_seconds: i64,
    changed_nanos: i64,
}

impl FileIdentity {
    fn of(metadata: &Metadata) -> Self {
        Self {
            device: metadata.dev(),
            inode: metadata.ino(),
            mode: metadata.mode(),
            links: metadata.nlink(),
            owner: metadata.uid(),
            group: metadata.gid(),
            size: metadata.size(),
            modified_seconds: metadata.mtime(),
            modified_nanos: metadata.mtime_nsec(),
            changed_seconds: metadata.ctime(),
            changed_nanos: metadata.ctime_nsec(),
        }
    }
}

#[derive(Clone)]
struct Snapshot {
    identity: FileIdentity,
    sha256: String,
}

fn snapshot(path: &Path) -> Result<(Snapshot, File)> {
    // Reject a nonregular path early. O_NONBLOCK also prevents a FIFO swapped
    // into this path before open from blocking the caller.
    let path_before = fs::metadata(path).context("stat native daemon executable")?;
    ensure!(
        path_before.is_file(),
        "native daemon executable is not a regular file"
    );
    let identity = FileIdentity::of(&path_before);

    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(OFlag::O_NONBLOCK.bits())
        .open(path)
        .context("open native daemon executable")?;
    let opened_before = file
        .metadata()
        .context("stat opened native daemon executable")?;
    ensure!(
        opened_before.is_file() && FileIdentity::of(&opened_before) == identity,
        "native daemon executable changed before hashing"
    );

    let mut digest = Sha256::new();
    let mut buffer = [0_u8; HASH_BUFFER_BYTES];
    let maximum_read = identity
        .size
        .checked_add(1)
        .context("native daemon executable length overflows hash bound")?;
    let mut observed = 0_u64;
    loop {
        let remaining = maximum_read
            .checked_sub(observed)
            .context("native daemon executable hash bound exhausted")?;
        let requested = usize::try_from(
            remaining.min(u64::try_from(buffer.len()).context("hash buffer length overflows")?),
        )
        .context("native daemon executable read size overflows")?;
        let count = file
            .read(
                buffer
                    .get_mut(..requested)
                    .context("native daemon executable read slice absent")?,
            )
            .context("read native daemon executable")?;
        if count == 0 {
            break;
        }
        observed = observed
            .checked_add(u64::try_from(count).context("native daemon executable read overflow")?)
            .context("native daemon executable length overflow")?;
        ensure!(
            observed <= identity.size,
            "native daemon executable grew during hashing"
        );
        digest.update(
            buffer
                .get(..count)
                .context("native daemon executable read exceeded hash buffer")?,
        );
    }
    ensure!(
        observed == identity.size,
        "native daemon executable length changed during hashing"
    );

    let opened_after = file
        .metadata()
        .context("restat opened native daemon executable")?;
    let path_after = fs::metadata(path).context("restat native daemon executable path")?;
    ensure!(
        FileIdentity::of(&opened_after) == identity
            && path_after.is_file()
            && FileIdentity::of(&path_after) == identity,
        "native daemon executable changed during hashing"
    );
    let digest = digest.finalize();
    Ok((
        Snapshot {
            identity,
            sha256: format!("{digest:x}"),
        },
        file,
    ))
}

/// Observed path/content consistency across the first and reopened daemon.
#[derive(Clone)]
pub(super) struct NativeExecutable {
    path: PathBuf,
    initial: Snapshot,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    image: PinnedExecutableV1,
}

impl NativeExecutable {
    pub(super) fn capture(path: &Path) -> Result<Self> {
        ensure!(
            path.is_absolute(),
            "native daemon executable path must be absolute"
        );
        let (initial, source) = snapshot(path)?;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let image = {
            let image = PinnedExecutableV1::try_pin_v1(&source, &initial.sha256)
                .context("pin native daemon executable")?;
            ensure!(
                FileIdentity::of(&source.metadata()?) == initial.identity
                    && FileIdentity::of(&fs::metadata(path)?) == initial.identity,
                "native daemon executable changed during pinning"
            );
            image
        };
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        drop(source);
        Ok(Self {
            path: path.to_path_buf(),
            initial,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            image,
        })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn sha256(&self) -> &str {
        &self.initial.sha256
    }

    pub(super) fn verify(&self) -> Result<()> {
        let (current, _) = snapshot(&self.path)?;
        ensure!(
            current.identity == self.initial.identity,
            "native daemon executable path identity changed"
        );
        ensure!(
            current.sha256 == self.initial.sha256,
            "native daemon executable content changed"
        );
        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn command(&self, sqlite_temp: Option<&Path>) -> Result<Command> {
        #[cfg(target_os = "linux")]
        let path = Path::new("/proc/self/fd/0");
        #[cfg(not(target_os = "linux"))]
        let path = &self.path;
        let command = match sqlite_temp {
            Some(temp) => ProductXfsProfile::command(path, temp),
            None => Command::new(path),
        };
        #[cfg(target_os = "linux")]
        let command = {
            let mut command = command;
            // The two Native commands take input by path or UDS. Give stdin
            // directly to the sealed image for both the XFS shell and direct exec.
            let image = self.image.try_open_linux_sealed_image_v1()?;
            let _stdin = command.stdin(std::process::Stdio::from(image));
            command
        };
        Ok(command)
    }

    #[cfg(target_os = "macos")]
    pub(super) fn spawn_macos(
        &self,
        arguments: &[OsString],
        stderr: &File,
    ) -> Result<ExplicitFdChildV1> {
        let stdin = File::open("/dev/null")?;
        let stdout = OpenOptions::new().write(true).open("/dev/null")?;
        let argv =
            std::iter::once(self.path.as_os_str()).chain(arguments.iter().map(OsString::as_os_str));
        Ok(
            ExplicitFdSpawnRequestV1::try_new_v1(&self.image, argv, std::env::vars_os())?
                .with_child_input_file_v1(stdin.as_fd())?
                .with_child_output_file_v1(stdout.as_fd(), nix::libc::STDOUT_FILENO)?
                .with_child_output_file_v1(stderr.as_fd(), nix::libc::STDERR_FILENO)?
                .spawn_v1()?,
        )
    }

    pub(super) fn writer_preflight(&self, config: &Path, sqlite_temp: &Path) -> Result<()> {
        ensure!(
            config.is_absolute() && sqlite_temp.is_absolute(),
            "product writer preflight requires absolute config and SQLite temp paths"
        );
        self.verify()
            .context("native executable changed before writer preflight")?;
        #[cfg(target_os = "linux")]
        {
            ProductXfsProfile::preflight_command(self.command(Some(sqlite_temp))?, config)
        }
        #[cfg(target_os = "macos")]
        {
            anyhow::bail!("Native writer preflight requires Linux XFS StateRoot quota");
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            ProductXfsProfile::preflight(&self.path, config, sqlite_temp)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt as _};

    use anyhow::{Result, ensure};
    use nix::{sys::stat::Mode, unistd::mkfifo};

    use super::NativeExecutable;

    fn executable(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
        fs::write(path, bytes)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
        Ok(())
    }

    #[test]
    fn unchanged_executable_verifies_and_same_length_rewrite_is_rejected() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("daemon");
        executable(&path, b"first-image")?;
        let captured = NativeExecutable::capture(&path)?;
        ensure!(captured.path() == path.as_path());
        ensure!(
            captured.sha256() == "c4fa18ea50d5eec4c0beb98a66bc09e0e807b55e47826cf3c696f7346547df8a",
            "native executable SHA differs from the independent fixed golden"
        );
        captured.verify()?;

        executable(&path, b"other-image")?;
        ensure!(
            captured.verify().is_err(),
            "same-length in-place rewrite kept the first binary binding"
        );
        Ok(())
    }

    #[test]
    fn atomic_executable_path_replacement_is_rejected() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("daemon");
        let replacement = directory.path().join("replacement");
        executable(&path, b"first-image")?;
        let captured = NativeExecutable::capture(&path)?;
        executable(&replacement, b"first-image")?;
        fs::rename(replacement, &path)?;
        ensure!(
            captured.verify().is_err(),
            "new inode with identical bytes replaced the first binary"
        );
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn prepared_linux_commands_use_the_sealed_image_after_path_replacement() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("daemon");
        executable(
            &path,
            br#"#!/bin/sh
printf 'captured\n'
if [ -n "$SQLITE_TMPDIR" ]; then
    ulimit -Sn && ulimit -Hn
fi
"#,
        )?;
        let captured = NativeExecutable::capture(&path)?;
        let mut direct = captured.command(None)?;
        let _environment = direct.env_remove("SQLITE_TMPDIR");
        let mut xfs = captured.command(Some(directory.path()))?;
        let replacement = directory.path().join("replacement");
        executable(&replacement, b"#!/bin/sh\nprintf 'foreign\\n'\n")?;
        fs::rename(replacement, &path)?;

        assert!(captured.verify().is_err());
        let direct = direct.output()?;
        assert!(direct.status.success());
        assert_eq!(direct.stdout, b"captured\n");
        let xfs = xfs.output()?;
        assert!(xfs.status.success());
        let limit = crate::product_xfs::MAX_PROCESS_FDS;
        assert_eq!(
            String::from_utf8(xfs.stdout)?,
            format!("captured\n{limit}\n{limit}\n")
        );
        Ok(())
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_spawn_uses_captured_image_and_file_backed_stderr() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("daemon");
        executable(&path, b"#!/bin/sh\nprintf 'captured\\n' >&2\nexit 23\n")?;
        let captured = NativeExecutable::capture(&path)?;
        let replacement = directory.path().join("replacement");
        executable(&replacement, b"#!/bin/sh\nprintf 'foreign\\n' >&2\n")?;
        fs::rename(replacement, &path)?;
        let stderr = directory.path().join("daemon.stderr");
        let output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&stderr)?;
        let held_stderr = directory.path().join("held.stderr");
        fs::rename(&stderr, &held_stderr)?;
        fs::write(&stderr, b"foreign stderr")?;

        assert!(captured.verify().is_err());
        let mut child = captured.spawn_macos(&[], &output)?;
        assert!(child.take_stdin_v1().is_none());
        assert!(child.take_stdout_v1().is_none());
        assert!(child.take_stderr_v1().is_none());
        assert_eq!(child.wait_v1()?.code(), Some(23));
        assert_eq!(fs::read(&held_stderr)?, b"captured\n");
        assert_eq!(fs::read(&stderr)?, b"foreign stderr");
        Ok(())
    }

    #[test]
    fn nonregular_and_missing_executable_paths_are_rejected() -> Result<()> {
        let directory = tempfile::tempdir()?;
        ensure!(NativeExecutable::capture(directory.path()).is_err());
        let socket = directory.path().join("socket");
        let _listener = std::os::unix::net::UnixListener::bind(&socket)?;
        ensure!(NativeExecutable::capture(&socket).is_err());
        let fifo = directory.path().join("fifo");
        mkfifo(&fifo, Mode::S_IRUSR | Mode::S_IWUSR)?;
        ensure!(NativeExecutable::capture(&fifo).is_err());
        let missing = directory.path().join("missing");
        ensure!(NativeExecutable::capture(&missing).is_err());

        let path = directory.path().join("daemon");
        executable(&path, b"first-image")?;
        let captured = NativeExecutable::capture(&path)?;
        fs::remove_file(path)?;
        ensure!(
            captured.verify().is_err(),
            "missing path did not preserve its metadata/read error"
        );
        Ok(())
    }
}
