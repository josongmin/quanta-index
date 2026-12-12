//! Authenticate a Q retirement approval under the fixed installed S trust root.
//! The signed payload remains data until Q compares it with its selected BOOT,
//! executable, config and physically verified retirement object.

use super::*;
use std::os::unix::fs::OpenOptionsExt;

const APPROVAL_DOMAIN_V2: &[u8] = b"semantica.installed-native-q-approval.v2\n";
const APPROVAL_SCHEMA_V2: &str = "semantica-installed-native-q-approval/v2";
const MAX_APPROVAL_BYTES_V2: u64 = 8 * 1024;

/// A signed receipt with its authority files and the installation rotation lock retained.
/// No caller-provided key or active generation can construct this capability.
pub struct VerifiedNativeQRetirementApprovalV2 {
    payload_v2: Value,
    trust_root_v2: PathBuf,
    owner_uid_v2: u32,
    rotation_lock_v2: File,
    authority_v2: Vec<InstalledAuthorityFileV1>,
}

impl VerifiedNativeQRetirementApprovalV2 {
    pub fn payload_v2(&self) -> &Value {
        &self.payload_v2
    }

    /// Recheck the original lock against its protected name before using the approval.
    pub fn require_current_rotation_lock_v2(&self) -> Result<(), InstalledTrustErrorV1> {
        let mut admission_v2 = UnmeteredInstalledAdmissionV1;
        let mut context_v2 = VerifyContextV1 {
            admission_v1: &mut admission_v2,
            leases_v1: Vec::new(),
            refusal_v1: None,
        };
        context_v2.require_named_rotation_lock_v1(
            &self.trust_root_v2,
            &self.rotation_lock_v2,
            self.owner_uid_v2,
        )
    }

    /// The final check stats the descriptor and the name of each retained file and lock.
    pub fn current_validation_reads_v2(&self) -> u64 {
        2 * (self.authority_v2.len() as u64 + 1)
    }

    pub fn require_current_v2(&self) -> Result<(), InstalledTrustErrorV1> {
        let mut admission_v2 = UnmeteredInstalledAdmissionV1;
        let mut context_v2 = VerifyContextV1 {
            admission_v1: &mut admission_v2,
            leases_v1: Vec::new(),
            refusal_v1: None,
        };
        self.require_current_with_context_v2(&mut context_v2)
    }

    fn require_current_with_context_v2(
        &self,
        context_v2: &mut VerifyContextV1<'_, UnmeteredInstalledAdmissionV1>,
    ) -> Result<(), InstalledTrustErrorV1> {
        for file_v2 in &self.authority_v2 {
            file_v2.require_current_v1(context_v2)?;
        }
        context_v2.require_named_rotation_lock_v1(
            &self.trust_root_v2,
            &self.rotation_lock_v2,
            self.owner_uid_v2,
        )
    }
}

/// `receipt_path_v2` is only a locator. Its signature, active generation and
/// installed manifest are checked under the fixed root before returning.
pub fn verify_native_q_retirement_approval_v2(
    receipt_path_v2: &Path,
) -> Result<VerifiedNativeQRetirementApprovalV2, InstalledTrustErrorV1> {
    let mut admission_v2 = UnmeteredInstalledAdmissionV1;
    let mut context_v2 = VerifyContextV1 {
        admission_v1: &mut admission_v2,
        leases_v1: Vec::new(),
        refusal_v1: None,
    };
    let trust_root_v2 = Path::new(TRUST_ROOT_V1);
    let anchor_v2 = Path::new("/");
    let mut authority_v2 = Vec::new();
    let selected_v2 = verify_signed_install_with_authority_v1(
        &mut context_v2,
        trust_root_v2,
        anchor_v2,
        0,
        Some(&mut authority_v2),
    )?;
    verify_retirement_receipt_v2(
        &mut context_v2,
        selected_v2,
        receipt_path_v2,
        trust_root_v2,
        0,
        authority_v2,
    )
}

pub(super) fn verify_retirement_receipt_v2(
    context_v2: &mut VerifyContextV1<'_, UnmeteredInstalledAdmissionV1>,
    selected_v2: VerifiedSignedInstallV1,
    receipt_path_v2: &Path,
    trust_root_v2: &Path,
    owner_uid_v2: u32,
    mut authority_v2: Vec<InstalledAuthorityFileV1>,
) -> Result<VerifiedNativeQRetirementApprovalV2, InstalledTrustErrorV1> {
    let active_sha_v2 = sha256_v1(&selected_v2.active_envelope_v1);
    if !receipt_path_v2.is_absolute() {
        return Err(InstalledTrustErrorV1::InvalidActiveGeneration);
    }
    context_v2.io_v1()?;
    let receipt_v2 = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(receipt_path_v2)
        .map_err(|_| InstalledTrustErrorV1::Io)?;
    context_v2.io_v1()?;
    if !receipt_v2
        .metadata()
        .map_err(|_| InstalledTrustErrorV1::Io)?
        .is_file()
    {
        return Err(InstalledTrustErrorV1::InvalidActiveGeneration);
    }
    let raw_v2 = context_v2.read_install_authority_v1(
        receipt_path_v2,
        &receipt_v2,
        MAX_APPROVAL_BYTES_V2,
        Some(&mut authority_v2),
    )?;
    let envelope_v2: Value = serde_json::from_slice(&raw_v2)
        .map_err(|_| InstalledTrustErrorV1::InvalidActiveGeneration)?;
    let fields_v2 = envelope_v2
        .as_object()
        .ok_or(InstalledTrustErrorV1::InvalidActiveGeneration)?;
    if fields_v2.len() != 2
        || !fields_v2.contains_key("payload")
        || !fields_v2.contains_key("signature_hex")
    {
        return Err(InstalledTrustErrorV1::InvalidActiveGeneration);
    }
    let payload_v2 = envelope_v2
        .get("payload")
        .ok_or(InstalledTrustErrorV1::InvalidActiveGeneration)?;
    let payload_fields_v2 = payload_v2
        .as_object()
        .ok_or(InstalledTrustErrorV1::InvalidActiveGeneration)?;
    let expected_fields_v2 = [
        "schema_version",
        "active_generation_sha256",
        "release_manifest_sha256",
        "q_elf_sha256",
        "selection_sha256",
        "selection_path",
        "state_root",
        "boot_receipt",
        "config_sha256",
        "decision_policy_sha256",
        "retired_projection_policy",
    ];
    if payload_fields_v2.len() != expected_fields_v2.len()
        || !expected_fields_v2
            .iter()
            .all(|name_v2| payload_fields_v2.contains_key(*name_v2))
        || field_v1(payload_v2, "schema_version")? != APPROVAL_SCHEMA_V2
        || field_v1(payload_v2, "active_generation_sha256")? != active_sha_v2
        || field_v1(payload_v2, "release_manifest_sha256")? != selected_v2.manifest_digest_v1
    {
        return Err(InstalledTrustErrorV1::InvalidActiveGeneration);
    }
    for name_v2 in [
        "active_generation_sha256",
        "release_manifest_sha256",
        "selection_sha256",
        "decision_policy_sha256",
    ] {
        let _ = hex_bytes_v1::<32>(field_v1(payload_v2, name_v2)?)?;
    }
    let q_image_v2 = hex_bytes_v1::<32>(field_v1(payload_v2, "q_elf_sha256")?)?;
    let q_config_v2 = hex_bytes_v1::<32>(field_v1(payload_v2, "config_sha256")?)?;
    let installed_q_v2 = selected_v2
        .native_recovery_v2
        .as_ref()
        .map(|grant| (grant.q_image_sha256_v2(), grant.q_config_sha256_v2()))
        .or_else(|| {
            selected_v2
                .native_facts_publication_v3
                .as_ref()
                .map(|grant| (grant.q_image_sha256_v3(), grant.q_config_sha256_v3()))
        });
    if installed_q_v2.is_some_and(|(image, config)| image != &q_image_v2 || config != &q_config_v2)
    {
        return Err(InstalledTrustErrorV1::InvalidActiveGeneration);
    }
    let signature_v2 = hex_bytes_v1::<64>(field_v1(&envelope_v2, "signature_hex")?)?;
    let canonical_v2 = canonical_value_v1(&envelope_v2)?;
    if raw_v2 != canonical_v2 && raw_v2 != [canonical_v2, b"\n".to_vec()].concat() {
        return Err(InstalledTrustErrorV1::InvalidActiveGeneration);
    }
    let mut signed_v2 = APPROVAL_DOMAIN_V2.to_vec();
    signed_v2.extend(canonical_value_v1(payload_v2)?);
    selected_v2
        .deployment_key_v1
        .verify_strict(&signed_v2, &Signature::from_bytes(&signature_v2))
        .map_err(|_| InstalledTrustErrorV1::InvalidSignature)?;
    let verified_v2 = VerifiedNativeQRetirementApprovalV2 {
        payload_v2: payload_v2.clone(),
        trust_root_v2: trust_root_v2.to_path_buf(),
        owner_uid_v2,
        rotation_lock_v2: selected_v2.rotation_lock_v1,
        authority_v2,
    };
    verified_v2.require_current_with_context_v2(context_v2)?;
    Ok(verified_v2)
}
