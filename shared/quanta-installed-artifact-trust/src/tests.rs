use super::*;
use ed25519_dalek::{Signer as _, SigningKey};
use std::cell::Cell;
use std::fs;
use std::io::Seek;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::rc::Rc;

struct FixtureV1 {
    _root_v1: tempfile::TempDir,
    trust_v1: PathBuf,
    anchor_v1: PathBuf,
    server_v1: PathBuf,
    owner_uid_v1: u32,
}

fn write_v1(path_v1: &Path, bytes_v1: &[u8], mode_v1: u32) {
    fs::create_dir_all(path_v1.parent().expect("parent")).expect("mkdir");
    fs::write(path_v1, bytes_v1).expect("write");
    fs::set_permissions(path_v1, fs::Permissions::from_mode(mode_v1)).expect("mode");
}

impl FixtureV1 {
    fn new_v1() -> Self {
        Self::with_json_edit_v1(|_, _| {})
    }

    fn with_json_edit_v1(mut edit_v1: impl FnMut(&str, &mut Vec<u8>)) -> Self {
        let root_v1 = tempfile::tempdir().expect("tempdir");
        let anchor_v1 = root_v1.path().canonicalize().expect("canonical root");
        let owner_uid_v1 = anchor_v1.metadata().expect("metadata").uid();
        let trust_v1 = anchor_v1.join("trust");
        let install_v1 = anchor_v1.join("install");
        fs::create_dir_all(&trust_v1).expect("trust dir");
        fs::create_dir_all(install_v1.join("records")).expect("records dir");
        write_v1(&trust_v1.join("rotation.lock"), b"", 0o444);
        let signer_v1 = SigningKey::from_bytes(&[7u8; 32]);
        write_v1(
            &trust_v1.join("deployment-public-key.bin"),
            &signer_v1.verifying_key().to_bytes(),
            0o444,
        );
        let server_bytes_v1 = b"server-image";
        let server_sha_v1 = sha256_v1(server_bytes_v1);
        let manifest_v1 = serde_json::json!({
            "schema_version": "quanta-release-bundle-v4",
            "artifacts": [{
                "role": "server",
                "relative_path": "libexec/quanta/quanta-cli-server",
                "sha256": server_sha_v1,
                "size_bytes": server_bytes_v1.len(),
            }],
        });
        let mut manifest_bytes_v1 = canonical_value_v1(&manifest_v1).expect("manifest");
        edit_v1("release-manifest.json", &mut manifest_bytes_v1);
        let manifest_sha_v1 = sha256_v1(&manifest_bytes_v1);
        let release_v1 = install_v1.join("releases").join(&manifest_sha_v1);
        write_v1(
            &release_v1.join("share/quanta/release-manifest.json"),
            &manifest_bytes_v1,
            0o444,
        );
        let server_v1 = release_v1.join("libexec/quanta/quanta-cli-server");
        write_v1(&server_v1, server_bytes_v1, 0o555);
        for (relative_v1, bytes_v1) in [
            ("bin/quanta", b"cli-image".as_slice()),
            (
                "libexec/quanta/quanta-sql-rulepack-worker",
                b"sql-image".as_slice(),
            ),
            (
                "libexec/quanta/quanta_native_worker_v3",
                b"parser-image".as_slice(),
            ),
        ] {
            write_v1(&release_v1.join(relative_v1), bytes_v1, 0o555);
        }
        let active_record_v1 = serde_json::json!({"payload": {
            "generation": 1,
            "active_manifest_sha256": manifest_sha_v1,
            "install_root": install_v1.to_str().expect("utf8"),
        }});
        let mut active_record_bytes_v1 =
            canonical_value_v1(&active_record_v1).expect("active record");
        active_record_bytes_v1.push(b'\n');
        edit_v1("records/active.json", &mut active_record_bytes_v1);
        let active_record_sha_v1 = sha256_v1(&active_record_bytes_v1);
        write_v1(
            &install_v1.join("records/active.json"),
            &active_record_bytes_v1,
            0o444,
        );
        let payload_v1 = serde_json::json!({
            "schema_version": ACTIVE_SCHEMA_V1,
            "install_root": install_v1.to_str().expect("utf8"),
            "generation": 1,
            "ag5_active_record_sha256": active_record_sha_v1,
            "release_manifest_sha256": manifest_sha_v1,
            "cli_sha256": sha256_v1(b"cli-image"),
            "server_sha256": server_sha_v1,
            "sql_rulepack_worker_sha256": sha256_v1(b"sql-image"),
            "parser_native_worker_sha256": sha256_v1(b"parser-image"),
        });
        let mut signed_v1 = ACTIVE_DOMAIN_V1.to_vec();
        signed_v1.extend(canonical_value_v1(&payload_v1).expect("signed payload"));
        let signature_v1 = signer_v1.sign(&signed_v1);
        let signature_hex_v1 = signature_v1
            .to_bytes()
            .iter()
            .map(|byte_v1| format!("{byte_v1:02x}"))
            .collect::<String>();
        let envelope_v1 =
            serde_json::json!({"payload": payload_v1, "signature_hex": signature_hex_v1});
        let mut envelope_bytes_v1 = canonical_value_v1(&envelope_v1).expect("envelope");
        envelope_bytes_v1.push(b'\n');
        write_v1(
            &trust_v1.join("active-generation.json"),
            &envelope_bytes_v1,
            0o444,
        );
        Self {
            _root_v1: root_v1,
            trust_v1,
            anchor_v1,
            server_v1,
            owner_uid_v1,
        }
    }

    fn verify_v1<A: InstalledArtifactTrustAdmissionV1, R>(
        &self,
        peer_v1: &File,
        admission_v1: &mut A,
        use_verified_v1: impl FnOnce(&VerifiedInstalledServerPeerV1<A::MemoryLeaseV1>, &mut A) -> R,
    ) -> Result<R, InstalledArtifactPeerErrorV1<A::RefusalV1>> {
        with_verified_installed_server_peer_fixture_v1(
            peer_v1,
            admission_v1,
            &self.trust_v1,
            &self.anchor_v1,
            self.owner_uid_v1,
            use_verified_v1,
        )
    }

    #[cfg(feature = "s-product-startup-v1")]
    fn resign_active_v2(&self, recovery_v2: Value, domain_v2: &[u8]) {
        self.resign_active_with_grant_v1(
            ACTIVE_SCHEMA_V2,
            "native_recovery",
            recovery_v2,
            domain_v2,
        );
    }

    #[cfg(feature = "s-product-startup-v1")]
    fn resign_active_v3(&self, publication_v3: Value, domain_v3: &[u8]) {
        self.resign_active_with_grant_v1(
            ACTIVE_SCHEMA_V3,
            "native_facts_publication",
            publication_v3,
            domain_v3,
        );
    }

    #[cfg(feature = "s-product-startup-v1")]
    fn resign_active_with_grant_v1(
        &self,
        schema_v1: &str,
        grant_name_v1: &str,
        grant_v1: Value,
        domain_v1: &[u8],
    ) {
        let active_v1 = self.trust_v1.join("active-generation.json");
        let mut envelope_v1: Value =
            serde_json::from_slice(&fs::read(&active_v1).expect("active envelope"))
                .expect("active JSON");
        envelope_v1["payload"]["schema_version"] = Value::String(schema_v1.to_owned());
        envelope_v1["payload"][grant_name_v1] = grant_v1;
        let mut signed_v1 = domain_v1.to_vec();
        signed_v1.extend(canonical_value_v1(&envelope_v1["payload"]).expect("signed payload"));
        let signer_v1 = SigningKey::from_bytes(&[7u8; 32]);
        envelope_v1["signature_hex"] = Value::String(
            signer_v1
                .sign(&signed_v1)
                .to_bytes()
                .iter()
                .map(|byte_v1| format!("{byte_v1:02x}"))
                .collect(),
        );
        let mut bytes_v1 = canonical_value_v1(&envelope_v1).expect("signed envelope");
        bytes_v1.push(b'\n');
        fs::set_permissions(&active_v1, fs::Permissions::from_mode(0o644)).expect("mutable active");
        fs::write(&active_v1, bytes_v1).expect("write signed active");
        fs::set_permissions(&active_v1, fs::Permissions::from_mode(0o444)).expect("seal active");
    }
}

#[test]
#[cfg(feature = "s-product-startup-v1")]
fn retirement_receipt_requires_the_verified_installation_snapshot() {
    use super::native_q_retirement_approval_v2::verify_retirement_receipt_v2;

    let fixture = FixtureV1::new_v1();
    let mut admission = UnmeteredInstalledAdmissionV1;
    let mut context = VerifyContextV1 {
        admission_v1: &mut admission,
        leases_v1: Vec::new(),
        refusal_v1: None,
    };
    let capture = |context: &mut VerifyContextV1<'_, UnmeteredInstalledAdmissionV1>,
                   fixture: &FixtureV1| {
        let mut authority = Vec::new();
        let selected = verify_signed_install_with_authority_v1(
            context,
            &fixture.trust_v1,
            &fixture.anchor_v1,
            fixture.owner_uid_v1,
            Some(&mut authority),
        )
        .expect("verify installation before reading any receipt");
        (selected, authority)
    };
    let (selected, _initial_authority) = capture(&mut context, &fixture);
    let active_digest = sha256_v1(&selected.active_envelope_v1);
    let payload = serde_json::json!({
        "schema_version": "semantica-installed-native-q-approval/v2",
        "active_generation_sha256": active_digest,
        "release_manifest_sha256": selected.manifest_digest_v1,
        "q_elf_sha256": sha256_v1(b"Q image"),
        "selection_sha256": sha256_v1(b"selection"),
        "selection_path": "/installation/active.json",
        "state_root": "/installation/state",
        "boot_receipt": {},
        "config_sha256": sha256_v1(b"config"),
        "decision_policy_sha256": sha256_v1(b"policy"),
        "retired_projection_policy": {},
    });
    let receipt = fixture.anchor_v1.join("approval.json");
    let sign = |domain: &[u8], payload: &Value, key: &SigningKey| {
        let mut message = domain.to_vec();
        message.extend(canonical_value_v1(payload).expect("canonical approval payload"));
        key.sign(&message)
            .to_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    let publish_at = |path: &Path, payload: &Value, key: [u8; 32]| {
        let signature = sign(
            b"semantica.installed-native-q-approval.v2\n",
            payload,
            &SigningKey::from_bytes(&key),
        );
        let envelope = serde_json::json!({"payload": payload, "signature_hex": signature});
        write_v1(
            path,
            &canonical_value_v1(&envelope).expect("receipt"),
            0o600,
        );
    };
    let publish = |payload: &Value, key: [u8; 32]| publish_at(&receipt, payload, key);
    let verify = |context: &mut VerifyContextV1<'_, UnmeteredInstalledAdmissionV1>,
                  (snapshot, authority)| {
        verify_retirement_receipt_v2(
            context,
            snapshot,
            &receipt,
            &fixture.trust_v1,
            fixture.owner_uid_v1,
            authority,
        )
    };
    publish(&payload, [7; 32]);
    let snapshot = capture(&mut context, &fixture);
    let verified = verify(&mut context, snapshot).expect("matching receipt");
    assert_eq!(verified.payload_v2(), &payload);
    assert_eq!(verified.current_validation_reads_v2(), 12);
    verified
        .require_current_v2()
        .expect("current approval cohort");

    let replace_identical = |path: &Path| {
        let retained = path.with_extension("retained");
        fs::rename(path, &retained).expect("hold original name and inode");
        let original = fs::metadata(&retained).expect("original file");
        write_v1(
            path,
            &fs::read(&retained).expect("original bytes"),
            original.mode() & 0o777,
        );
        assert_ne!(
            original.ino(),
            fs::metadata(path).expect("replacement file").ino()
        );
        retained
    };
    let snapshot = capture(&mut context, &fixture);
    let retained = replace_identical(&selected.manifest_path_v1);
    assert!(matches!(
        verify(&mut context, snapshot),
        Err(InstalledTrustErrorV1::InvalidActiveGeneration)
    ));
    fs::rename(retained, &selected.manifest_path_v1).expect("restore original manifest");
    for path in [
        receipt.clone(),
        fixture.trust_v1.join("deployment-public-key.bin"),
        fixture.trust_v1.join("active-generation.json"),
        fixture.anchor_v1.join("install/records/active.json"),
        selected.manifest_path_v1.clone(),
    ] {
        let snapshot = capture(&mut context, &fixture);
        let verified = verify(&mut context, snapshot).expect("authorize the current cohort");
        let retained = replace_identical(&path);
        assert_eq!(
            verified.require_current_v2(),
            Err(InstalledTrustErrorV1::InvalidActiveGeneration),
            "{}",
            path.display(),
        );
        assert_eq!(
            fs::read(&path).expect("preserved replacement"),
            fs::read(&retained).expect("preserved original")
        );
        fs::rename(retained, path).expect("restore original inode");
    }

    let old_generation = capture(&mut context, &fixture);
    let old_key = capture(&mut context, &fixture);
    // The new key and generation bytes are each valid for the same manifest.
    // A consumer must not mix these bytes with a snapshot it already verified.
    let mut replacement: Value =
        serde_json::from_slice(&selected.active_envelope_v1).expect("generation envelope");
    let new_signer = SigningKey::from_bytes(&[8; 32]);
    let new_key = new_signer.verifying_key().to_bytes();
    replacement["signature_hex"] =
        Value::String(sign(ACTIVE_DOMAIN_V1, &replacement["payload"], &new_signer));
    let mut new_generation = canonical_value_v1(&replacement).expect("replacement generation");
    new_generation.push(b'\n');
    let temporary = fixture.trust_v1.join("replacement");
    for (name, bytes) in [
        ("deployment-public-key.bin", new_key.as_slice()),
        ("active-generation.json", new_generation.as_slice()),
    ] {
        write_v1(&temporary, bytes, 0o444);
        fs::rename(&temporary, fixture.trust_v1.join(name)).expect("replace authority file");
    }

    let mut foreign_generation = payload.clone();
    foreign_generation["active_generation_sha256"] = Value::String(sha256_v1(&new_generation));
    publish(&foreign_generation, [8; 32]);
    assert!(matches!(
        verify(&mut context, old_generation),
        Err(InstalledTrustErrorV1::InvalidActiveGeneration)
    ));
    let rotated = capture(&mut context, &fixture);
    let verified = verify(&mut context, rotated).expect("current installation receipt");
    verified
        .require_current_rotation_lock_v2()
        .expect("original installed lock still named at handoff");

    publish(&payload, [8; 32]);
    assert!(matches!(
        verify(&mut context, old_key),
        Err(InstalledTrustErrorV1::InvalidSignature)
    ));

    publish(&foreign_generation, [8; 32]);
    let lock_candidate = capture(&mut context, &fixture);
    let lock = fixture.trust_v1.join("rotation.lock");
    fs::rename(&lock, fixture.trust_v1.join("old-rotation.lock")).expect("rotate lock path");
    write_v1(&lock, b"", 0o444);
    assert!(matches!(
        verified.require_current_rotation_lock_v2(),
        Err(InstalledTrustErrorV1::MissingOrUnsafeTrustRoot)
    ));
    assert!(matches!(
        verify(&mut context, lock_candidate),
        Err(InstalledTrustErrorV1::MissingOrUnsafeTrustRoot)
    ));

    for (schema, name, grant, domain) in [
        (
            ACTIVE_SCHEMA_V2,
            "native_recovery",
            native_recovery_fixture_v2(),
            ACTIVE_DOMAIN_V2,
        ),
        (
            ACTIVE_SCHEMA_V3,
            "native_facts_publication",
            native_facts_publication_fixture_v3(),
            ACTIVE_DOMAIN_V3,
        ),
    ] {
        let fixture = FixtureV1::new_v1();
        fixture.resign_active_with_grant_v1(schema, name, grant.clone(), domain);
        let receipt = fixture.anchor_v1.join("approval.json");
        let snapshot = capture(&mut context, &fixture);
        let mut matching = payload.clone();
        matching["active_generation_sha256"] =
            Value::String(sha256_v1(&snapshot.0.active_envelope_v1));
        matching["release_manifest_sha256"] = Value::String(snapshot.0.manifest_digest_v1.clone());
        matching["q_elf_sha256"] = grant["q_image_sha256"].clone();
        matching["config_sha256"] = grant["q_config_sha256"].clone();
        let verify = |context: &mut VerifyContextV1<'_, UnmeteredInstalledAdmissionV1>,
                      (snapshot, authority)| {
            verify_retirement_receipt_v2(
                context,
                snapshot,
                &receipt,
                &fixture.trust_v1,
                fixture.owner_uid_v1,
                authority,
            )
        };
        publish_at(&receipt, &matching, [7; 32]);
        assert!(verify(&mut context, snapshot).is_ok());

        for field in ["q_elf_sha256", "config_sha256"] {
            let mut foreign = matching.clone();
            foreign[field] = Value::String(sha256_v1(b"foreign Q grant"));
            publish_at(&receipt, &foreign, [7; 32]);
            let snapshot = capture(&mut context, &fixture);
            assert!(matches!(
                verify(&mut context, snapshot),
                Err(InstalledTrustErrorV1::InvalidActiveGeneration)
            ));
        }
    }
}

#[cfg(feature = "s-product-startup-v1")]
fn native_recovery_fixture_v2() -> Value {
    serde_json::json!({
        "analysis_family": "taint_rows_ifds",
        "repository_root": "/srv/semantica/repo",
        "q_image_sha256": sha256_v1(b"Q image"),
        "q_config_sha256": sha256_v1(b"Q config"),
    })
}

#[cfg(feature = "s-product-startup-v1")]
fn native_facts_publication_fixture_v3() -> Value {
    serde_json::json!({
        "repository_root": "/srv/semantica/facts-repo",
        "q_image_sha256": sha256_v1(b"Facts Q image"),
        "q_config_sha256": sha256_v1(b"Facts Q config"),
    })
}

#[test]
#[cfg(feature = "s-product-startup-v1")]
fn signed_v3_native_facts_publication_issues_only_exact_typed_token() {
    let fixture_v3 = FixtureV1::new_v1();
    fixture_v3.resign_active_v3(native_facts_publication_fixture_v3(), ACTIVE_DOMAIN_V3);
    let installed_v3 = verify_full_installed_artifacts_fixture_v1(
        &fixture_v3.trust_v1,
        &fixture_v3.anchor_v1,
        fixture_v3.owner_uid_v1,
    )
    .expect("verified V3 installation");
    assert!(installed_v3.native_recovery_v2.is_none());
    let facts_v3 = installed_v3
        .native_facts_publication_v3
        .expect("V3 Facts authority");
    assert_eq!(facts_v3.repository_root_v3(), "/srv/semantica/facts-repo");
    let q_image_v3: [u8; 32] = Sha256::digest(b"Facts Q image").into();
    let q_config_v3: [u8; 32] = Sha256::digest(b"Facts Q config").into();
    assert_eq!(facts_v3.q_image_sha256_v3(), &q_image_v3);
    assert_eq!(facts_v3.q_config_sha256_v3(), &q_config_v3);
}

#[test]
#[cfg(feature = "s-product-startup-v1")]
fn signed_v3_native_facts_publication_refuses_v2_domain_and_dual_grants() {
    let fixture_v3 = FixtureV1::new_v1();
    fixture_v3.resign_active_v3(native_facts_publication_fixture_v3(), ACTIVE_DOMAIN_V2);
    assert!(matches!(
        verify_full_installed_artifacts_fixture_v1(
            &fixture_v3.trust_v1,
            &fixture_v3.anchor_v1,
            fixture_v3.owner_uid_v1,
        ),
        Err(InstalledTrustErrorV1::InvalidSignature)
    ));

    let fixture_v3 = FixtureV1::new_v1();
    let mut both_v3 = native_facts_publication_fixture_v3();
    both_v3["analysis_family"] = Value::String("taint_rows_ifds".to_owned());
    fixture_v3.resign_active_v3(both_v3, ACTIVE_DOMAIN_V3);
    assert!(matches!(
        verify_full_installed_artifacts_fixture_v1(
            &fixture_v3.trust_v1,
            &fixture_v3.anchor_v1,
            fixture_v3.owner_uid_v1,
        ),
        Err(InstalledTrustErrorV1::InvalidActiveGeneration)
    ));

    let fixture_v3 = FixtureV1::new_v1();
    fixture_v3.resign_active_v2(native_recovery_fixture_v2(), ACTIVE_DOMAIN_V2);
    fixture_v3.resign_active_v3(native_facts_publication_fixture_v3(), ACTIVE_DOMAIN_V3);
    assert!(matches!(
        verify_full_installed_artifacts_fixture_v1(
            &fixture_v3.trust_v1,
            &fixture_v3.anchor_v1,
            fixture_v3.owner_uid_v1,
        ),
        Err(InstalledTrustErrorV1::InvalidActiveGeneration)
    ));
}

#[test]
#[cfg(feature = "s-product-startup-v1")]
fn signed_v3_native_facts_publication_refuses_invalid_root_digest_and_extra_field() {
    for (field_v3, value_v3) in [
        (
            "repository_root",
            Value::String("/srv/../foreign".to_owned()),
        ),
        ("q_image_sha256", Value::String("0".repeat(64))),
        ("q_config_sha256", Value::String("A".repeat(64))),
        ("foreign", Value::String("unexpected".to_owned())),
    ] {
        let fixture_v3 = FixtureV1::new_v1();
        let mut publication_v3 = native_facts_publication_fixture_v3();
        publication_v3[field_v3] = value_v3;
        fixture_v3.resign_active_v3(publication_v3, ACTIVE_DOMAIN_V3);
        assert!(
            matches!(
                verify_full_installed_artifacts_fixture_v1(
                    &fixture_v3.trust_v1,
                    &fixture_v3.anchor_v1,
                    fixture_v3.owner_uid_v1,
                ),
                Err(InstalledTrustErrorV1::InvalidActiveGeneration)
            ),
            "accepted {field_v3}"
        );
    }
}

#[test]
#[cfg(feature = "s-product-startup-v1")]
fn signed_v2_native_recovery_issues_exact_typed_token() {
    let fixture_v2 = FixtureV1::new_v1();
    fixture_v2.resign_active_v2(native_recovery_fixture_v2(), ACTIVE_DOMAIN_V2);
    let installed_v2 = verify_full_installed_artifacts_fixture_v1(
        &fixture_v2.trust_v1,
        &fixture_v2.anchor_v1,
        fixture_v2.owner_uid_v1,
    )
    .expect("verified V2 installation");
    let recovery_v2 = installed_v2
        .native_recovery_v2
        .expect("V2 recovery authority");
    assert_eq!(recovery_v2.repository_root_v2(), "/srv/semantica/repo");
    let q_image_v2: [u8; 32] = Sha256::digest(b"Q image").into();
    let q_config_v2: [u8; 32] = Sha256::digest(b"Q config").into();
    assert_eq!(recovery_v2.q_image_sha256_v2(), &q_image_v2);
    assert_eq!(recovery_v2.q_config_sha256_v2(), &q_config_v2);
}

#[test]
#[cfg(feature = "s-product-startup-v1")]
fn signed_v2_native_recovery_rejects_v1_domain_and_invalid_fields() {
    let fixture_v2 = FixtureV1::new_v1();
    fixture_v2.resign_active_v2(native_recovery_fixture_v2(), ACTIVE_DOMAIN_V1);
    assert!(matches!(
        verify_full_installed_artifacts_fixture_v1(
            &fixture_v2.trust_v1,
            &fixture_v2.anchor_v1,
            fixture_v2.owner_uid_v1,
        ),
        Err(InstalledTrustErrorV1::InvalidSignature)
    ));

    for bad_root_v2 in [
        "/",
        "/srv//repo",
        "/srv/../repo",
        "/srv/repo/",
        "/srv/./repo",
        "relative",
        "/srv/repo\n",
    ] {
        let fixture_v2 = FixtureV1::new_v1();
        let mut recovery_v2 = native_recovery_fixture_v2();
        recovery_v2["repository_root"] = Value::String(bad_root_v2.to_owned());
        fixture_v2.resign_active_v2(recovery_v2, ACTIVE_DOMAIN_V2);
        assert!(
            matches!(
                verify_full_installed_artifacts_fixture_v1(
                    &fixture_v2.trust_v1,
                    &fixture_v2.anchor_v1,
                    fixture_v2.owner_uid_v1,
                ),
                Err(InstalledTrustErrorV1::InvalidActiveGeneration)
            ),
            "accepted {bad_root_v2:?}"
        );
    }
}

struct LeaseV1(Rc<Cell<usize>>);
impl Drop for LeaseV1 {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

struct AdmissionV1 {
    live_v1: Rc<Cell<usize>>,
    ios_v1: u64,
    io_limit_v1: Option<u64>,
    reads_v1: u64,
    hashes_v1: u64,
    refuse_v1: bool,
    replace_rotation_lock_on_hash_v1: Option<PathBuf>,
}
impl AdmissionV1 {
    fn new_v1() -> Self {
        Self {
            live_v1: Rc::new(Cell::new(0)),
            ios_v1: 0,
            io_limit_v1: None,
            reads_v1: 0,
            hashes_v1: 0,
            refuse_v1: false,
            replace_rotation_lock_on_hash_v1: None,
        }
    }
}
impl InstalledArtifactTrustAdmissionV1 for AdmissionV1 {
    type RefusalV1 = &'static str;
    type MemoryLeaseV1 = LeaseV1;
    fn checkpoint_v1(&mut self) -> Result<(), Self::RefusalV1> {
        if self.refuse_v1 {
            Err("cancelled")
        } else {
            Ok(())
        }
    }
    fn charge_io_v1(&mut self, operations_v1: u64) -> Result<(), Self::RefusalV1> {
        let next_v1 = self.ios_v1 + operations_v1;
        if self.io_limit_v1.is_some_and(|limit_v1| next_v1 > limit_v1) {
            return Err("io budget");
        }
        self.ios_v1 = next_v1;
        Ok(())
    }
    fn charge_read_v1(&mut self, bytes_v1: u64) -> Result<(), Self::RefusalV1> {
        self.reads_v1 += bytes_v1;
        Ok(())
    }
    fn charge_hash_v1(&mut self, bytes_v1: u64) -> Result<(), Self::RefusalV1> {
        self.hashes_v1 += bytes_v1;
        if let Some(lock_v1) = self.replace_rotation_lock_on_hash_v1.take() {
            let replacement_v1 = lock_v1.with_extension("replacement");
            write_v1(&replacement_v1, b"", 0o444);
            fs::rename(replacement_v1, lock_v1).expect("replace rotation lock during verification");
        }
        Ok(())
    }
    fn reserve_memory_v1(
        &mut self,
        _bytes_v1: usize,
    ) -> Result<Self::MemoryLeaseV1, Self::RefusalV1> {
        self.live_v1.set(self.live_v1.get() + 1);
        Ok(LeaseV1(self.live_v1.clone()))
    }
}

#[test]
fn bounded_read_charges_second_metadata_and_refuses_before_read_v1() {
    let root_v1 = tempfile::tempdir().expect("tempdir");
    let path_v1 = root_v1.path().join("bounded-image");
    fs::write(&path_v1, b"abc").expect("write image");
    let file_v1 = File::open(&path_v1).expect("open image");
    let mut admission_v1 = AdmissionV1::new_v1();
    {
        let mut context_v1 = VerifyContextV1 {
            admission_v1: &mut admission_v1,
            leases_v1: Vec::new(),
            refusal_v1: None,
        };
        assert_eq!(
            context_v1.bounded_read_v1(&file_v1, 3).expect("read"),
            b"abc"
        );
    }
    assert_eq!(admission_v1.ios_v1, 4);
    assert_eq!(admission_v1.reads_v1, 4);
    assert_eq!(admission_v1.live_v1.get(), 0);

    let mut file_v1 = File::open(&path_v1).expect("reopen image");
    let mut admission_v1 = AdmissionV1::new_v1();
    admission_v1.io_limit_v1 = Some(3);
    {
        let mut context_v1 = VerifyContextV1 {
            admission_v1: &mut admission_v1,
            leases_v1: Vec::new(),
            refusal_v1: None,
        };
        assert!(matches!(
            context_v1.bounded_read_v1(&file_v1, 3),
            Err(InstalledTrustErrorV1::AdmissionRefused)
        ));
        assert_eq!(context_v1.refusal_v1, Some("io budget"));
    }
    assert_eq!(admission_v1.ios_v1, 3);
    assert_eq!(file_v1.stream_position().expect("file position"), 0);
    assert_eq!(admission_v1.live_v1.get(), 0);
}

#[test]
fn signed_server_peer_retains_files_rotation_and_memory_until_callback_v1() {
    let fixture_v1 = FixtureV1::new_v1();
    let peer_v1 = File::open(&fixture_v1.server_v1).expect("peer");
    let mut admission_v1 = AdmissionV1::new_v1();
    let live_v1 = admission_v1.live_v1.clone();
    let expected_sha_v1: [u8; 32] = Sha256::digest(b"server-image").into();
    fixture_v1
        .verify_v1(&peer_v1, &mut admission_v1, |token_v1, admission_v1| {
            assert!(live_v1.get() > 0);
            assert_eq!(token_v1.generation_v1(), 1);
            assert_eq!(token_v1.server_image_sha256_bytes_v1(), &expected_sha_v1);
            assert_eq!(
                token_v1
                    .server_image_v1()
                    .metadata()
                    .expect("server metadata")
                    .len(),
                12
            );
            let manifest_bytes_v1 = token_v1
                .manifest_image_v1()
                .metadata()
                .expect("manifest metadata")
                .len();
            assert!(manifest_bytes_v1 > 0);
            let active_bytes_v1 = fs::metadata(fixture_v1.trust_v1.join("active-generation.json"))
                .expect("signed active metadata")
                .len();
            let ag5_bytes_v1 =
                fs::metadata(fixture_v1.anchor_v1.join("install/records/active.json"))
                    .expect("AG5 active metadata")
                    .len();
            // Four bounded reads each admit a trailing-byte probe. Only the
            // server image uses streaming reads (one window and its EOF probe).
            assert_eq!(
                admission_v1.reads_v1,
                32 + active_bytes_v1 + ag5_bytes_v1 + manifest_bytes_v1 + 4 + 2 * 64 * 1024
            );
            assert!(admission_v1.hashes_v1 >= manifest_bytes_v1);
            let competing_v1 =
                File::open(fixture_v1.trust_v1.join("rotation.lock")).expect("lock file");
            assert!(fs2::FileExt::try_lock_exclusive(&competing_v1).is_err());
        })
        .expect("verified server peer");
    assert_eq!(live_v1.get(), 0);
}

#[test]
fn replaced_rotation_lock_refuses_verified_peer_v1() {
    let fixture_v1 = FixtureV1::new_v1();
    let peer_v1 = File::open(&fixture_v1.server_v1).expect("peer");
    let mut admission_v1 = AdmissionV1::new_v1();
    admission_v1.replace_rotation_lock_on_hash_v1 = Some(fixture_v1.trust_v1.join("rotation.lock"));
    let called_v1 = Cell::new(false);

    let refused_v1 = fixture_v1.verify_v1(&peer_v1, &mut admission_v1, |_, _| {
        called_v1.set(true);
    });
    assert!(matches!(
        refused_v1,
        Err(InstalledArtifactPeerErrorV1::Trust(
            InstalledTrustErrorV1::MissingOrUnsafeTrustRoot
        ))
    ));
    assert!(!called_v1.get());
    assert!(admission_v1.replace_rotation_lock_on_hash_v1.is_none());
    assert_eq!(admission_v1.live_v1.get(), 0);
    fixture_v1
        .verify_v1(&peer_v1, &mut admission_v1, |_, _| ())
        .expect("a new verification takes the currently named lock");
}

#[test]
fn rotation_lock_rechecks_charge_each_metadata_lookup_before_peer_use_v1() {
    let fixture_v1 = FixtureV1::new_v1();
    let peer_v1 = File::open(&fixture_v1.server_v1).expect("peer");
    let mut baseline_v1 = AdmissionV1::new_v1();
    fixture_v1
        .verify_v1(&peer_v1, &mut baseline_v1, |_, _| ())
        .expect("unrestricted verification");
    let required_io_v1 = baseline_v1.ios_v1;

    for budget_v1 in [required_io_v1 - 2, required_io_v1 - 1] {
        let mut limited_v1 = AdmissionV1::new_v1();
        limited_v1.io_limit_v1 = Some(budget_v1);
        let called_v1 = Cell::new(false);
        let refused_v1 =
            fixture_v1.verify_v1(&peer_v1, &mut limited_v1, |_, _| called_v1.set(true));
        assert!(matches!(
            refused_v1,
            Err(InstalledArtifactPeerErrorV1::Admission("io budget"))
        ));
        assert!(!called_v1.get());
        assert_eq!(limited_v1.ios_v1, budget_v1);
        assert_eq!(limited_v1.hashes_v1, baseline_v1.hashes_v1);
        assert_eq!(limited_v1.live_v1.get(), 0);
    }

    let mut exact_v1 = AdmissionV1::new_v1();
    exact_v1.io_limit_v1 = Some(required_io_v1);
    fixture_v1
        .verify_v1(&peer_v1, &mut exact_v1, |token_v1, _| {
            assert_eq!(token_v1.generation_v1(), 1);
        })
        .expect("the exact I/O budget admits the verified peer");
    assert_eq!(exact_v1.ios_v1, required_io_v1);
    assert_eq!(exact_v1.live_v1.get(), 0);
}

#[test]
fn foreign_peer_and_cancelled_admission_fail_closed_v1() {
    let fixture_v1 = FixtureV1::new_v1();
    let foreign_v1 = fixture_v1.trust_v1.join("foreign");
    write_v1(&foreign_v1, b"foreign-image", 0o555);
    let foreign_v1 = File::open(foreign_v1).expect("foreign peer");
    let mut admission_v1 = AdmissionV1::new_v1();
    assert!(matches!(
        fixture_v1.verify_v1(&foreign_v1, &mut admission_v1, |_, _| ()),
        Err(InstalledArtifactPeerErrorV1::Trust(
            InstalledTrustErrorV1::ForeignImage
        ))
    ));
    admission_v1.refuse_v1 = true;
    let peer_v1 = File::open(&fixture_v1.server_v1).expect("peer");
    assert!(matches!(
        fixture_v1.verify_v1(&peer_v1, &mut admission_v1, |_, _| ()),
        Err(InstalledArtifactPeerErrorV1::Admission("cancelled"))
    ));
    assert_eq!(admission_v1.live_v1.get(), 0);
}

#[test]
fn signed_generation_and_server_mutation_are_refused_v1() {
    let fixture_v1 = FixtureV1::new_v1();
    let peer_v1 = File::open(&fixture_v1.server_v1).expect("peer");
    let mut admission_v1 = AdmissionV1::new_v1();
    fs::set_permissions(&fixture_v1.server_v1, fs::Permissions::from_mode(0o644))
        .expect("make mutable for adversarial fixture");
    fs::write(&fixture_v1.server_v1, b"changed-image").expect("mutate server");
    fs::set_permissions(&fixture_v1.server_v1, fs::Permissions::from_mode(0o555))
        .expect("restore executable mode");
    assert!(matches!(
        fixture_v1.verify_v1(&peer_v1, &mut admission_v1, |_, _| ()),
        Err(InstalledArtifactPeerErrorV1::Trust(
            InstalledTrustErrorV1::ChangedImage
        ))
    ));

    let fixture_v1 = FixtureV1::new_v1();
    let peer_v1 = File::open(&fixture_v1.server_v1).expect("peer");
    let active_v1 = fixture_v1.trust_v1.join("active-generation.json");
    fs::set_permissions(&active_v1, fs::Permissions::from_mode(0o644)).expect("mutable active");
    let mut envelope_v1: Value =
        serde_json::from_slice(&fs::read(&active_v1).expect("read active")).expect("envelope JSON");
    let signature_v1 = envelope_v1["signature_hex"]
        .as_str()
        .expect("signature")
        .to_owned();
    let first_v1 = if signature_v1.starts_with('0') {
        "1"
    } else {
        "0"
    };
    envelope_v1["signature_hex"] = Value::String(format!("{first_v1}{}", &signature_v1[1..]));
    let mut raw_v1 = canonical_value_v1(&envelope_v1).expect("mutated envelope");
    raw_v1.push(b'\n');
    fs::write(&active_v1, raw_v1).expect("mutate active signature");
    fs::set_permissions(&active_v1, fs::Permissions::from_mode(0o444)).expect("restore mode");
    assert!(matches!(
        fixture_v1.verify_v1(&peer_v1, &mut admission_v1, |_, _| ()),
        Err(InstalledArtifactPeerErrorV1::Trust(
            InstalledTrustErrorV1::InvalidSignature
        ))
    ));
}

#[test]
fn signed_manifest_bytes_must_match_the_signed_digest_v1() {
    let fixture_v1 = FixtureV1::new_v1();
    let peer_v1 = File::open(&fixture_v1.server_v1).expect("peer");
    let active_v1: Value = serde_json::from_slice(
        &fs::read(fixture_v1.trust_v1.join("active-generation.json")).expect("signed active"),
    )
    .expect("signed active JSON");
    let digest_v1 = active_v1["payload"]["release_manifest_sha256"]
        .as_str()
        .expect("signed manifest digest");
    let manifest_v1 = fixture_v1
        .anchor_v1
        .join("install/releases")
        .join(digest_v1)
        .join("share/quanta/release-manifest.json");
    let original_v1 = fs::read(&manifest_v1).expect("manifest");
    let parsed_v1: Value = serde_json::from_slice(&original_v1).expect("manifest JSON");
    let mutated_v1 = format!(
        "{{\"schema_version\":{},\"artifacts\":{}}}",
        parsed_v1["schema_version"], parsed_v1["artifacts"]
    );
    assert_ne!(mutated_v1.as_bytes(), original_v1);
    assert_eq!(mutated_v1.len(), original_v1.len());
    assert_eq!(
        serde_json::from_str::<Value>(&mutated_v1).expect("reordered manifest JSON"),
        parsed_v1
    );
    fs::set_permissions(&manifest_v1, fs::Permissions::from_mode(0o644)).expect("mutable manifest");
    fs::write(&manifest_v1, mutated_v1).expect("mutate same-size manifest");
    fs::set_permissions(&manifest_v1, fs::Permissions::from_mode(0o444))
        .expect("restore manifest mode");
    let mut admission_v1 = AdmissionV1::new_v1();
    assert!(matches!(
        fixture_v1.verify_v1(&peer_v1, &mut admission_v1, |_, _| ()),
        Err(InstalledArtifactPeerErrorV1::Trust(
            InstalledTrustErrorV1::InvalidActiveGeneration
        ))
    ));
    assert_eq!(admission_v1.live_v1.get(), 0);

    // These variants are signed over the modified bytes. The conflicting key
    // comes first so a last-value-wins decoder accepts the authoritative value.
    for (document_v1, field_v1, duplicate_v1) in [
        (
            "release-manifest.json",
            r#""schema_version":"quanta-release-bundle-v4""#,
            r#""schema_version":"foreign","schema_version":"quanta-release-bundle-v4""#,
        ),
        (
            "records/active.json",
            r#""generation":1"#,
            r#""gen\u0065ration":0,"generation":1"#,
        ),
    ] {
        let fixture_v1 = FixtureV1::with_json_edit_v1(|name_v1, bytes_v1| {
            if name_v1 == document_v1 {
                let raw_v1 = std::str::from_utf8(bytes_v1).expect("fixture JSON");
                assert!(raw_v1.contains(field_v1));
                *bytes_v1 = raw_v1.replacen(field_v1, duplicate_v1, 1).into_bytes();
            }
        });
        let peer_v1 = File::open(&fixture_v1.server_v1).expect("peer");
        let mut admission_v1 = AdmissionV1::new_v1();
        let called_v1 = Cell::new(false);
        let outcome_v1 =
            fixture_v1.verify_v1(&peer_v1, &mut admission_v1, |_, _| called_v1.set(true));
        assert!(
            matches!(
                outcome_v1,
                Err(InstalledArtifactPeerErrorV1::Trust(
                    InstalledTrustErrorV1::InvalidActiveGeneration
                ))
            ),
            "{document_v1}"
        );
        assert!(!called_v1.get(), "{document_v1}");
        assert_eq!(admission_v1.live_v1.get(), 0, "{document_v1}");
    }

    // The release writer uses UTF-8. Raw signed subordinate documents do not
    // inherit the canonical ASCII + newline format of the signature envelope.
    let fixture_v1 = FixtureV1::with_json_edit_v1(|name_v1, bytes_v1| {
        if name_v1 == "release-manifest.json" {
            let tail_v1 = bytes_v1.split_off(1);
            bytes_v1.extend_from_slice("\n \"note\":\"한글\", ".as_bytes());
            bytes_v1.extend(tail_v1);
        }
    });
    let peer_v1 = File::open(&fixture_v1.server_v1).expect("peer");
    let mut admission_v1 = AdmissionV1::new_v1();
    fixture_v1
        .verify_v1(&peer_v1, &mut admission_v1, |_, _| ())
        .expect("signed UTF-8 manifest with JSON whitespace");
    assert_eq!(admission_v1.live_v1.get(), 0);
}

#[cfg(feature = "s-product-startup-v1")]
#[test]
fn signed_startup_image_identity_binds_each_retained_role_v1() {
    let fixture_v1 = FixtureV1::new_v1();
    let server_v1 = File::open(&fixture_v1.server_v1).expect("open installed server");
    let verified_v1 = verify_full_installed_product_fixture_v1(
        &fixture_v1.trust_v1,
        &fixture_v1.anchor_v1,
        fixture_v1.owner_uid_v1,
        InstalledRoleV1::Server,
        &server_v1,
    )
    .expect("admit the signed startup against its running server image");

    let roles_v1 = [
        (
            "bin/quanta",
            &verified_v1.cli_image_v2,
            b"cli-image".as_slice(),
        ),
        (
            "libexec/quanta/quanta-cli-server",
            &verified_v1.server_image_v1,
            b"server-image".as_slice(),
        ),
        (
            "libexec/quanta/quanta-sql-rulepack-worker",
            &verified_v1.sql_worker_image_v1,
            b"sql-image".as_slice(),
        ),
        (
            "libexec/quanta/quanta_native_worker_v3",
            &verified_v1.parser_worker_image_v1,
            b"parser-image".as_slice(),
        ),
    ];
    assert_eq!(verified_v1.image_identities_v1.len(), roles_v1.len());
    for (relative_v1, image_v1, bytes_v1) in roles_v1 {
        let identity_v1 = &verified_v1.image_identities_v1[relative_v1];
        assert_eq!(identity_v1.sha256_v1(), sha256_v1(bytes_v1).as_str());
        assert_eq!(identity_v1.size_bytes_v1(), bytes_v1.len() as u64);
        identity_v1
            .require_current_v1(image_v1)
            .expect("retained role");
    }

    let identity_v1 = &verified_v1.image_identities_v1["libexec/quanta/quanta-cli-server"];
    let other_path_v1 = fixture_v1.anchor_v1.join("other-server");
    write_v1(&other_path_v1, b"server-image", 0o555);
    let other_v1 = File::open(other_path_v1).expect("open byte-identical copy");
    assert_eq!(
        identity_v1.require_current_v1(&other_v1),
        Err(InstalledTrustErrorV1::ChangedImage),
    );

    fs::set_permissions(&fixture_v1.server_v1, fs::Permissions::from_mode(0o550))
        .expect("change the retained file's mode");
    assert_eq!(
        identity_v1.require_current_v1(&verified_v1.server_image_v1),
        Err(InstalledTrustErrorV1::ChangedImage),
    );
}

#[cfg(feature = "s-product-startup-v1")]
#[test]
fn candidate_producer_requires_signed_server_and_immutable_running_image_v1() {
    use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
    use std::io::Write as _;

    fn image_v1(bytes_v1: &[u8], seals_v1: SealFlags) -> File {
        let descriptor_v1 = memfd_create(
            "candidate-producer-image",
            MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
        )
        .expect("create candidate image");
        let mut image_v1 = File::from(descriptor_v1);
        image_v1.write_all(bytes_v1).expect("write candidate image");
        fcntl_add_seals(&image_v1, seals_v1).expect("seal candidate image");
        image_v1
    }

    let fixture_v1 = FixtureV1::new_v1();
    let required_v1 = SealFlags::WRITE | SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL;
    let sealed_v1 = image_v1(b"server-image", required_v1);
    let verify_v1 = |running_v1: &File, actual_v1: &File| {
        verify_installed_candidate_producer_image_fixture_v1(
            &fixture_v1.trust_v1,
            &fixture_v1.anchor_v1,
            fixture_v1.owner_uid_v1,
            running_v1,
            actual_v1,
        )
    };
    let verified_v1 = verify_v1(&sealed_v1, &sealed_v1).expect("signed sealed Server image");
    assert_eq!(verified_v1.server_sha256_v1, sha256_v1(b"server-image"));
    assert_eq!(verified_v1.server_path_v1, fixture_v1.server_v1);
    let installed_v1 = File::open(&fixture_v1.server_v1).expect("installed Server");
    let direct_v1 =
        verify_v1(&installed_v1, &installed_v1).expect("direct signed Server candidate");
    assert_eq!(direct_v1.server_sha256_v1, verified_v1.server_sha256_v1);
    assert_eq!(direct_v1.server_path_v1, verified_v1.server_path_v1);
    assert!(matches!(
        verify_v1(&installed_v1, &sealed_v1),
        Err(InstalledTrustErrorV1::ForeignImage)
    ));
    assert!(
        verify_full_installed_product_fixture_v1(
            &fixture_v1.trust_v1,
            &fixture_v1.anchor_v1,
            fixture_v1.owner_uid_v1,
            InstalledRoleV1::Server,
            &installed_v1,
        )
        .is_ok()
    );
    assert!(matches!(
        verify_full_installed_product_fixture_v1(
            &fixture_v1.trust_v1,
            &fixture_v1.anchor_v1,
            fixture_v1.owner_uid_v1,
            InstalledRoleV1::Server,
            &sealed_v1,
        ),
        Err(InstalledTrustErrorV1::ForeignImage)
    ));

    let unsealed_v1 = image_v1(b"server-image", SealFlags::empty());
    let mutable_v1 = image_v1(b"server-image", required_v1 & !SealFlags::WRITE);
    let foreign_v1 = image_v1(b"servEr-image", required_v1);
    let short_v1 = image_v1(b"server", required_v1);
    for image_v1 in [&unsealed_v1, &mutable_v1, &short_v1] {
        assert!(matches!(
            verify_v1(image_v1, image_v1),
            Err(InstalledTrustErrorV1::ForeignImage)
        ));
    }
    assert!(matches!(
        verify_v1(&foreign_v1, &foreign_v1),
        Err(InstalledTrustErrorV1::ChangedImage)
    ));
    assert!(matches!(
        verify_v1(&sealed_v1, &foreign_v1),
        Err(InstalledTrustErrorV1::ForeignImage)
    ));

    let active_v1 = fixture_v1.trust_v1.join("active-generation.json");
    fs::set_permissions(&active_v1, fs::Permissions::from_mode(0o644)).expect("mutable active");
    let mut envelope_v1: Value =
        serde_json::from_slice(&fs::read(&active_v1).expect("read active")).expect("signed JSON");
    envelope_v1["signature_hex"] = Value::String("0".repeat(128));
    let mut tampered_v1 = canonical_value_v1(&envelope_v1).expect("tampered active");
    tampered_v1.push(b'\n');
    fs::write(&active_v1, tampered_v1).expect("write tampered active");
    fs::set_permissions(&active_v1, fs::Permissions::from_mode(0o444)).expect("restore active");
    assert!(matches!(
        verify_v1(&sealed_v1, &sealed_v1),
        Err(InstalledTrustErrorV1::InvalidSignature)
    ));
}
