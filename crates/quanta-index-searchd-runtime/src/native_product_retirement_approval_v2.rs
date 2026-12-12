//! Selected Q retirement approval consumer. Environment paths are locators;
//! only the fixed installed S trust key and selected BOOT can grant authority.

#[cfg(target_os = "linux")]
use super::Sha256;
use super::{NativeConfigSource, NativeStateCommandV1, ValidatedConfig};
use anyhow::Result;
#[cfg(not(target_os = "linux"))]
use anyhow::bail;
#[cfg(target_os = "linux")]
use anyhow::{Context as _, anyhow, ensure};
use quanta_index_core::index::WorkBudget;
#[cfg(target_os = "linux")]
use quanta_index_core::index::WorkUsage;
#[cfg(target_os = "linux")]
use sha2::Digest as _;
#[cfg(target_os = "linux")]
use std::{
    fs::{self, File},
    io::Read,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

#[cfg(target_os = "linux")]
fn same_file_version(left: &fs::Metadata, right: &fs::Metadata) -> bool {
    left.dev() == right.dev()
        && left.ino() == right.ino()
        && left.len() == right.len()
        && left.mode() == right.mode()
        && left.uid() == right.uid()
        && left.gid() == right.gid()
        && left.mtime() == right.mtime()
        && left.mtime_nsec() == right.mtime_nsec()
        && left.ctime() == right.ctime()
        && left.ctime_nsec() == right.ctime_nsec()
}

#[cfg(target_os = "linux")]
pub(crate) struct VerifiedApprovalV2 {
    signed: quanta_installed_artifact_trust::VerifiedNativeQRetirementApprovalV2,
    approved_files: [ApprovedFileVersion; 4],
    deployment_lock_path: PathBuf,
    deployment_lock: File,
}

#[cfg(not(target_os = "linux"))]
pub(crate) struct VerifiedApprovalV2;

impl VerifiedApprovalV2 {
    pub(crate) fn require_current_selection(&self, budget: &mut WorkBudget) -> Result<()> {
        #[cfg(target_os = "linux")]
        {
            budget.charge(WorkUsage {
                reads: 2 * self.approved_files.len() as u64,
                ..WorkUsage::default()
            })?;
            require_current_approved_files(&self.approved_files)?;
            require_deployment_lock(
                &self.deployment_lock_path,
                &self.deployment_lock,
                Some(budget),
            )?;
            budget.charge(WorkUsage {
                reads: self.signed.current_validation_reads_v2(),
                ..WorkUsage::default()
            })?;
            self.signed
                .require_current_v2()
                .context("installed retirement approval changed before serving")?;
            budget.checkpoint()?;
            Ok(())
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = budget;
            bail!("signed Q retirement approval requires Linux installed trust")
        }
    }
}

#[cfg(target_os = "linux")]
fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut result = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        result.push(char::from(DIGITS[usize::from(byte >> 4)]));
        result.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    result
}

#[cfg(target_os = "linux")]
pub(super) struct ApprovedFileVersion {
    path: PathBuf,
    file: File,
    metadata: fs::Metadata,
}

#[cfg(target_os = "linux")]
impl ApprovedFileVersion {
    pub(super) fn observed(path: PathBuf, file: File, metadata: fs::Metadata) -> Self {
        Self {
            path,
            file,
            metadata,
        }
    }
}

#[cfg(target_os = "linux")]
fn require_current_approved_files(files: &[ApprovedFileVersion]) -> Result<()> {
    for file in files {
        let held = file.file.metadata()?;
        let named = fs::symlink_metadata(&file.path)
            .with_context(|| format!("read approved file {}", file.path.display()))?;
        ensure!(
            same_file_version(&file.metadata, &held) && same_file_version(&file.metadata, &named),
            "approved file changed: {}",
            file.path.display()
        );
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn read_control(path: PathBuf, maximum: u64) -> Result<(Vec<u8>, ApprovedFileVersion)> {
    ensure!(
        path.is_absolute() && fs::canonicalize(&path)? == path,
        "retirement control path is not canonical"
    );
    let mut file = File::from(rustix::fs::open(
        &path,
        rustix::fs::OFlags::RDONLY
            | rustix::fs::OFlags::NOFOLLOW
            | rustix::fs::OFlags::NONBLOCK
            | rustix::fs::OFlags::CLOEXEC,
        rustix::fs::Mode::empty(),
    )?);
    let metadata = file.metadata()?;
    let named = fs::symlink_metadata(&path)?;
    ensure!(
        metadata.is_file() && same_file_version(&metadata, &named) && metadata.len() <= maximum,
        "retirement control file exceeds bound"
    );
    let mut bytes = Vec::with_capacity(usize::try_from(metadata.len())?);
    let read_bytes = (&mut file).take(maximum + 1).read_to_end(&mut bytes)?;
    ensure!(
        u64::try_from(read_bytes)? == metadata.len()
            && same_file_version(&metadata, &file.metadata()?)
            && same_file_version(&metadata, &fs::symlink_metadata(&path)?),
        "retirement control file changed"
    );
    Ok((bytes, ApprovedFileVersion::observed(path, file, metadata)))
}

#[cfg(target_os = "linux")]
enum ImageSource<'a> {
    Selected(&'a Path),
    Running,
}

#[cfg(target_os = "linux")]
fn digest_image(image: ImageSource<'_>, maximum: u64) -> Result<(String, ApprovedFileVersion)> {
    use rustix::fs::{Mode, OFlags, open};

    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK;
    let (path, named, flags) = match image {
        ImageSource::Selected(path) => {
            ensure!(
                path.is_absolute() && fs::canonicalize(path)? == path,
                "selected Q image path is not canonical"
            );
            let named = fs::symlink_metadata(path)?;
            ensure!(
                named.is_file() && named.len() <= maximum,
                "selected Q image is not a bounded regular file"
            );
            (path, Some(named), flags | OFlags::NOFOLLOW)
        }
        ImageSource::Running => (Path::new("/proc/self/exe"), None, flags),
    };
    let mut file = File::from(open(path, flags, Mode::empty())?);
    let metadata = file.metadata()?;
    if let Some(expected) = &named {
        ensure!(
            same_file_version(&metadata, expected)
                && same_file_version(&metadata, &fs::symlink_metadata(path)?),
            "selected Q image changed"
        );
    }
    ensure!(
        metadata.is_file() && metadata.len() <= maximum,
        "Q image exceeds bound"
    );
    let mut hasher = Sha256::new();
    let mut bytes = [0; 64 * 1024];
    let mut total = 0u64;
    loop {
        let count = file.read(&mut bytes)?;
        if count == 0 {
            break;
        }
        total = total
            .checked_add(u64::try_from(count)?)
            .ok_or_else(|| anyhow!("Q image size overflow"))?;
        ensure!(total <= maximum, "Q image exceeds bound");
        hasher.update(&bytes[..count]);
    }
    ensure!(
        total == metadata.len()
            && same_file_version(&metadata, &file.metadata()?)
            && (named.is_none() || same_file_version(&metadata, &fs::symlink_metadata(path)?)),
        "Q image changed"
    );
    Ok((
        hex(&hasher.finalize()),
        ApprovedFileVersion::observed(path.to_path_buf(), file, metadata),
    ))
}

#[cfg(target_os = "linux")]
fn retain_selection_lock(selected_path: &Path, raw: i32) -> Result<(PathBuf, File)> {
    ensure!(
        selected_path.is_absolute(),
        "selected Q path is not absolute"
    );
    let parent = selected_path
        .parent()
        .ok_or_else(|| anyhow!("selected Q parent missing"))?;
    ensure!(
        fs::canonicalize(parent)? == parent,
        "selected Q parent is not canonical"
    );
    let named = parent.join(".quanta-index-deployment.lock");
    let lock = quanta_explicit_fd_process::try_duplicate_inherited_read_only_regular_file_v1(raw)?;
    require_deployment_lock(&named, &lock, None)?;
    Ok((named, lock))
}

#[cfg(target_os = "linux")]
fn require_deployment_lock(
    named: &Path,
    lock: &File,
    budget: Option<&mut WorkBudget>,
) -> Result<()> {
    use crate::native_flock_custody::{OriginalFlockMode, require_original_flock};

    let held = lock.metadata()?;
    ensure!(
        held.is_file()
            && held.uid() == rustix::process::geteuid().as_raw()
            && held.mode() & 0o077 == 0
            && held.nlink() == 1
            && same_file_version(&held, &fs::symlink_metadata(named)?),
        "inherited deployment lock differs from selected path"
    );
    // Approval starts before Control admission. The fdinfo reader is bounded
    // in both calls and also charges the admitted boot budget at service start.
    require_original_flock(lock, OriginalFlockMode::Exclusive, budget)
        .context("inherited deployment lock has no original exclusive flock")?;
    ensure!(
        same_file_version(&held, &lock.metadata()?)
            && same_file_version(&held, &fs::symlink_metadata(named)?),
        "deployment lock changed"
    );
    Ok(())
}

#[cfg(target_os = "linux")]
pub(super) fn verify_selected_v2(
    command: &NativeStateCommandV1,
    config: &ValidatedConfig,
    config_source: NativeConfigSource,
) -> Result<VerifiedApprovalV2> {
    let receipt_path = PathBuf::from(
        std::env::var_os("QUANTA_NATIVE_RETIREMENT_APPROVAL_PATH_V2")
            .ok_or_else(|| anyhow!("retired Native serve requires signed approval locator"))?,
    );
    let decision_path = PathBuf::from(
        std::env::var_os("QUANTA_NATIVE_RETIREMENT_DECISION_POLICY_PATH_V2")
            .ok_or_else(|| anyhow!("retired Native serve requires decision policy locator"))?,
    );
    let signed =
        quanta_installed_artifact_trust::verify_native_q_retirement_approval_v2(&receipt_path)?;
    let payload = signed.payload_v2();
    let field = |name: &str| -> Result<&str> {
        payload
            .get(name)
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| anyhow!("signed Q approval field {name} differs"))
    };
    let selected_path = PathBuf::from(field("selection_path")?);
    let raw = std::env::var("QUANTA_NATIVE_DEPLOYMENT_LOCK_FD_V2")?.parse::<i32>()?;
    let (deployment_lock_path, deployment_lock) = retain_selection_lock(&selected_path, raw)?;
    let (selected_bytes, selected_control) = read_control(selected_path, 64 * 1024)?;
    ensure!(
        hex(&Sha256::digest(&selected_bytes)) == field("selection_sha256")?,
        "signed Q approval selection changed"
    );
    let selected: serde_json::Value = serde_json::from_slice(&selected_bytes)?;
    ensure!(
        selected
            .get("schema_version")
            .and_then(serde_json::Value::as_u64)
            == Some(3)
            && selected.get("mode").and_then(serde_json::Value::as_str) == Some("native"),
        "signed Q approval requires schema-3 Native selection"
    );
    let selected_field = |name: &str| -> Result<&str> {
        selected
            .get(name)
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| anyhow!("selected Q field {name} differs"))
    };
    ensure!(
        selected_field("state_root")?
            == config
                .state_root
                .to_str()
                .ok_or_else(|| anyhow!("state root is not UTF-8"))?
            && selected_field("state_root")? == field("state_root")?
            && selected_field("native_config")?
                == command
                    .config_path
                    .to_str()
                    .ok_or_else(|| anyhow!("config path is not UTF-8"))?
            && selected_field("native_config_sha256")? == hex(&config_source.digest.0)
            && field("config_sha256")? == hex(&config_source.digest.0),
        "signed Q approval config or root differs"
    );
    let q_image_sha = field("q_elf_sha256")?;
    let image_path = PathBuf::from(selected_field("binary")?);
    ensure!(
        selected_field("binary_sha256")? == q_image_sha,
        "signed Q approval executable differs"
    );
    let image_maximum = 2 * 1024 * 1024 * 1024;
    let (image_sha, image_control) =
        digest_image(ImageSource::Selected(&image_path), image_maximum)?;
    ensure!(
        image_sha == q_image_sha
            && digest_image(ImageSource::Running, image_maximum)?.0 == q_image_sha,
        "signed Q approval executable differs"
    );
    let boot = payload
        .get("boot_receipt")
        .ok_or_else(|| anyhow!("signed BOOT receipt missing"))?;
    ensure!(
        selected.get("native_boot_receipt") == Some(boot),
        "signed BOOT receipt differs from selected BOOT"
    );
    let identity = command
        .identity
        .ok_or_else(|| anyhow!("selected BOOT identity missing"))?;
    ensure!(
        boot.get("root_nonce_hex")
            .and_then(serde_json::Value::as_str)
            == Some(hex(&identity.root_nonce).as_str())
            && boot
                .get("manifest_object_hex")
                .and_then(serde_json::Value::as_str)
                == Some(hex(&identity.manifest_object.0.0).as_str())
            && boot
                .get("source_cut_digest_hex")
                .and_then(serde_json::Value::as_str)
                == Some(hex(&identity.source_cut_digest.0).as_str())
            && boot.get("manifest_operation")
                == Some(&serde_json::to_value(identity.manifest_operation)?),
        "signed BOOT identity differs"
    );
    let expected_routes = identity
        .protected_source_routes
        .map(|reference| hex(&reference.0.0));
    ensure!(
        boot.get("protected_source_routes_hex")
            .and_then(serde_json::Value::as_str)
            == expected_routes.as_deref(),
        "signed BOOT Source routes differ"
    );
    let policy = identity
        .retired_projection_policy
        .ok_or_else(|| anyhow!("retired BOOT policy missing"))?;
    let signed_policy = payload
        .get("retired_projection_policy")
        .ok_or_else(|| anyhow!("signed policy missing"))?;
    ensure!(
        boot.get("retired_policy_object_hex")
            .and_then(serde_json::Value::as_str)
            == Some(hex(&policy.object.0.0).as_str())
            && boot
                .get("retired_policy_sha256_hex")
                .and_then(serde_json::Value::as_str)
                == Some(hex(&policy.sha256.0).as_str())
            && boot
                .get("retired_policy_identity_count")
                .and_then(serde_json::Value::as_u64)
                == Some(u64::from(policy.identity_count))
            && signed_policy
                .get("object_hex")
                .and_then(serde_json::Value::as_str)
                == Some(hex(&policy.object.0.0).as_str())
            && signed_policy
                .get("sha256_hex")
                .and_then(serde_json::Value::as_str)
                == Some(hex(&policy.sha256.0).as_str())
            && signed_policy
                .get("identity_count")
                .and_then(serde_json::Value::as_u64)
                == Some(u64::from(policy.identity_count)),
        "signed retirement policy differs"
    );
    let (decision_bytes, decision_control) = read_control(decision_path, 1024 * 1024)?;
    ensure!(
        hex(&Sha256::digest(&decision_bytes)) == field("decision_policy_sha256")?,
        "signed decision policy changed"
    );
    let approved_files = [
        selected_control,
        config_source.approval_file,
        decision_control,
        image_control,
    ];
    require_current_approved_files(&approved_files)?;
    require_deployment_lock(&deployment_lock_path, &deployment_lock, None)?;
    Ok(VerifiedApprovalV2 {
        signed,
        approved_files,
        deployment_lock_path,
        deployment_lock,
    })
}

#[cfg(not(target_os = "linux"))]
pub(super) fn verify_selected_v2(
    _command: &NativeStateCommandV1,
    _config: &ValidatedConfig,
    _config_source: NativeConfigSource,
) -> Result<VerifiedApprovalV2> {
    bail!("signed Q retirement approval requires Linux installed trust")
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use rustix::{
        fs::{FlockOperation, flock},
        io::{FdFlags, fcntl_getfd, fcntl_setfd},
    };
    use std::os::{
        fd::AsRawFd as _,
        unix::fs::{OpenOptionsExt as _, PermissionsExt as _},
    };

    #[test]
    fn retirement_approval_rejects_changed_approved_files_before_serving_v2() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().canonicalize()?;
        let selection = path.join("active.json");
        let config = path.join("native.json");
        let decision = path.join("decision.json");
        let image = path.join("selected-q");
        let files = [&selection, &config, &decision, &image];
        for file in files {
            fs::write(file, b"approved bytes")?;
        }
        let capture = || -> Result<[ApprovedFileVersion; 4]> {
            let (bytes, source) = super::super::read_config_input(&config)?;
            assert_eq!(bytes.as_slice(), b"approved bytes");
            assert_eq!(
                source.digest.0,
                <[u8; 32]>::from(Sha256::digest(b"approved bytes"))
            );
            Ok([
                read_control(selection.clone(), 64)?.1,
                source.approval_file,
                read_control(decision.clone(), 64)?.1,
                digest_image(ImageSource::Selected(&image), 64)?.1,
            ])
        };

        let replacement = path.join("replacement.json");
        for file in files {
            let originals = capture()?;
            require_current_approved_files(&originals)?;
            fs::write(&replacement, b"approved bytes")?;
            fs::rename(&replacement, file)?;
            assert!(require_current_approved_files(&originals).is_err());
        }
        let originals = capture()?;
        fs::write(&config, b"new config contents")?;
        assert!(require_current_approved_files(&originals).is_err());
        Ok(())
    }

    #[test]
    fn retirement_approval_refuses_nonregular_selected_image_without_waiting_v2() -> Result<()> {
        use std::{process::Command, sync::mpsc, thread, time::Duration};

        let directory = tempfile::tempdir()?;
        let selected = directory.path().canonicalize()?.join("selected-q");
        let image = b"selected executable fixture";
        fs::write(&selected, image)?;
        assert_eq!(
            digest_image(ImageSource::Selected(&selected), 64)?.0,
            hex(&Sha256::digest(image))
        );

        fs::remove_file(&selected)?;
        ensure!(
            Command::new("mkfifo").arg(&selected).status()?.success(),
            "mkfifo fixture setup failed"
        );
        let (send, receive) = mpsc::channel();
        let worker = thread::spawn(move || {
            send.send(digest_image(ImageSource::Selected(&selected), 64))
                .is_ok()
        });
        let result = receive
            .recv_timeout(Duration::from_secs(3))
            .context("selected image check waited on a FIFO")?;
        let Err(error) = result else {
            anyhow::bail!("selected image check accepted a FIFO");
        };
        assert!(error.to_string().contains("bounded regular file"));
        assert!(worker.join().map_err(|_| anyhow!("image check panicked"))?);
        Ok(())
    }

    #[test]
    fn retirement_approval_requires_inherited_read_only_deployment_flock_v2() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let directory_path = directory.path().canonicalize()?;
        let selected = directory_path.join("active.json");
        let named = directory_path.join(".quanta-index-deployment.lock");
        let writable = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&named)?;
        let original = File::open(&named)?;
        flock(&original, FlockOperation::NonBlockingLockExclusive)?;
        fcntl_setfd(&original, FdFlags::empty())?;
        let (lock_path, retained) = retain_selection_lock(&selected, original.as_raw_fd())?;
        assert_eq!(lock_path, named);
        assert!(fcntl_getfd(&retained)?.contains(FdFlags::CLOEXEC));
        assert!(fcntl_getfd(&original)?.contains(FdFlags::CLOEXEC));

        let unrelated = File::open(&named)?;
        fcntl_setfd(&unrelated, FdFlags::empty())?;
        assert!(retain_selection_lock(&selected, unrelated.as_raw_fd()).is_err());
        flock(&original, FlockOperation::Unlock)?;
        assert!(require_deployment_lock(&lock_path, &retained, None).is_err());
        fcntl_setfd(&unrelated, FdFlags::empty())?;
        assert!(retain_selection_lock(&selected, unrelated.as_raw_fd()).is_err());
        flock(&unrelated, FlockOperation::NonBlockingLockShared)?;
        flock(&unrelated, FlockOperation::Unlock)?;

        flock(&writable, FlockOperation::NonBlockingLockExclusive)?;
        fcntl_setfd(&writable, FdFlags::empty())?;
        assert!(retain_selection_lock(&selected, writable.as_raw_fd()).is_err());
        flock(&writable, FlockOperation::Unlock)?;
        fcntl_setfd(&writable, FdFlags::CLOEXEC)?;

        writable.set_permissions(fs::Permissions::from_mode(0o644))?;
        flock(&original, FlockOperation::NonBlockingLockExclusive)?;
        assert!(require_deployment_lock(&lock_path, &retained, None).is_err());
        Ok(())
    }
}
