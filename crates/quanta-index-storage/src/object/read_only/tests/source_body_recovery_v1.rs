use super::*;
use quanta_index_core::index::{
    Digest, OwnerKey, ProducerId, RepoId, SourceCut, SourcePathKey, SourcePathOwners,
    SourcePathRepositoryKey, StableOwnerId, owner_map_key,
};

const BODY: &[u8] = b"fn fixed() {}";
const PATH: &str = "src/fixed.rs";

struct Fixture {
    _root: tempfile::TempDir,
    reader: FileObjectReader,
    reads: Arc<Reads>,
    cut: SourceCut,
    repo: RepoId,
    old_body_file: PathBuf,
    other_body_file: PathBuf,
    other_protected: ObjectRef,
    shared_through_record: ObjectRef,
    shared_through_other_edge: ObjectRef,
    aliased_owner_cuts: [SourceCut; 3],
    aliased_path_cuts: [SourceCut; 2],
}

impl Fixture {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        Self::with_body(BODY)
    }

    fn with_body(source: &[u8]) -> Result<Self, Box<dyn std::error::Error>> {
        let root = private_root()?;
        let store = FileObjectStore::open(root.path())?;
        let mut work = budget(2_000)?;
        let repo = RepoId::new("recovered")?;
        let owner = OwnerKey {
            producer: ProducerId([11; 16]),
            stable_id: StableOwnerId([22; 16]),
        };
        let body = store.put(source, &[], &mut work)?.reference;
        let ObjectRef(Digest(body_digest)) = body;
        let byte_list = body_digest
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(",");
        // Independent physical input for the actual Source record decoder.
        let encoded = format!(
            r#"{{"path":"{PATH}","bytes":[{byte_list}],"byte_len":{},"text":"Excluded","source_repo_id":"recovered","language":"rust"}}"#,
            source.len(),
        );
        let record = store.put(encoded.as_bytes(), &[body], &mut work)?.reference;
        let owners = store
            .apply(
                MapRoot(None),
                &[MapEdit::objects(
                    owner_map_key(owner).to_vec(),
                    None,
                    Some(record),
                )],
                &AcceptMapInstall,
                &mut work,
            )?
            .root;
        let repositories = store
            .apply(
                MapRoot(None),
                &[MapEdit {
                    key: SourcePathRepositoryKey::new(Some(&repo))?
                        .as_slice()?
                        .to_vec(),
                    expected: None,
                    next: Some(SourcePathOwners::LegacyOwner(owner).encode()?),
                }],
                &AcceptMapInstall,
                &mut work,
            )?
            .root
            .0
            .ok_or(IndexError::SnapshotUnavailable)?;
        let paths = store
            .apply(
                MapRoot(None),
                &[MapEdit {
                    key: SourcePathKey::copy(PATH, &work)?.as_slice().to_vec(),
                    expected: None,
                    next: Some(SourcePathOwners::Repositories(repositories).encode()?),
                }],
                &AcceptMapInstall,
                &mut work,
            )?
            .root;
        let other = store.put(b"independent history", &[], &mut work)?.reference;
        let other_protected = store
            .put(b"history from other cut", &[other], &mut work)?
            .reference;
        let shared_through_record = store
            .put(b"history also owns selected record", &[record], &mut work)?
            .reference;
        let shared_through_other_edge = store
            .put(b"projection also sees this exact body", &[body], &mut work)?
            .reference;
        let distinct_owner = OwnerKey {
            producer: owner.producer,
            stable_id: StableOwnerId([23; 16]),
        };
        let cut = SourceCut {
            owners,
            paths,
            frontiers: MapRoot(None),
        };
        // All three variants preserve the target repo/path lookup. They add a
        // different logical owner with a direct or transitive alias.
        let mut aliased_owner_cuts = [cut; 3];
        for (slot, aliased_value) in aliased_owner_cuts.iter_mut().zip([
            record,
            shared_through_record,
            shared_through_other_edge,
        ]) {
            slot.owners = store
                .apply(
                    owners,
                    &[MapEdit::objects(
                        owner_map_key(distinct_owner).to_vec(),
                        None,
                        Some(aliased_value),
                    )],
                    &AcceptMapInstall,
                    &mut work,
                )?
                .root;
        }
        let aliased_path_cuts = alias_path_cuts(&store, cut, repositories, owner, &mut work)?;
        drop(store);

        let reads = Arc::new(Reads::default());
        let reader = reader(root.path(), Arc::clone(&reads))?;
        let objects = root.path().join("objects");
        Ok(Self {
            _root: root,
            reader,
            reads,
            cut,
            repo,
            old_body_file: super::super::super::read_io::object_path(&objects, body),
            other_body_file: super::super::super::read_io::object_path(&objects, other),
            other_protected,
            shared_through_record,
            shared_through_other_edge,
            aliased_owner_cuts,
            aliased_path_cuts,
        })
    }

    fn check(
        &self,
        roots: &[ObjectRef],
        bytes: &[u8],
        repository: &RepoId,
        path: &str,
    ) -> Result<(), IndexError> {
        self.reader.verify_source_body_recovery_closure_v1(
            &self.cut,
            SourceBodyRecoveryTargetV1 {
                repository,
                path,
                candidate_bytes: bytes,
            },
            roots,
            256,
            &mut budget(2_000)?,
        )
    }
}

fn alias_path_cuts(
    store: &FileObjectStore,
    cut: SourceCut,
    repositories: ObjectRef,
    owner: OwnerKey,
    budget: &mut WorkBudget,
) -> Result<[SourceCut; 2], Box<dyn std::error::Error>> {
    let current = SourcePathOwners::Repositories(repositories).encode()?;
    let extra_path = store
        .apply(
            cut.paths,
            &[MapEdit {
                key: SourcePathKey::copy("src/unlisted.rs", budget)?
                    .as_slice()
                    .to_vec(),
                expected: None,
                next: Some(current),
            }],
            &AcceptMapInstall,
            budget,
        )?
        .root;

    let foreign = RepoId::new("foreigner")?;
    let extra_repository = store
        .apply(
            MapRoot(Some(repositories)),
            &[MapEdit {
                key: SourcePathRepositoryKey::new(Some(&foreign))?
                    .as_slice()?
                    .to_vec(),
                expected: None,
                next: Some(SourcePathOwners::LegacyOwner(owner).encode()?),
            }],
            &AcceptMapInstall,
            budget,
        )?
        .root
        .0
        .ok_or(IndexError::SnapshotUnavailable)?;
    let extra_bucket_entry = store
        .apply(
            cut.paths,
            &[MapEdit {
                key: SourcePathKey::copy(PATH, budget)?.as_slice().to_vec(),
                expected: Some(current),
                next: Some(SourcePathOwners::Repositories(extra_repository).encode()?),
            }],
            &AcceptMapInstall,
            budget,
        )?
        .root;
    Ok([
        SourceCut {
            paths: extra_path,
            ..cut
        },
        SourceCut {
            paths: extra_bucket_entry,
            ..cut
        },
    ])
}

#[test]
fn recovery_closure_skips_only_the_exact_reconstructed_source_edge() -> TestResult {
    let f = Fixture::new()?;
    // Keep the body present first: a redundant open would succeed and be counted.
    f.check(&[f.other_protected], BODY, &f.repo, PATH)?;
    let reads = f.reads.0.lock().map_err(|_error| IndexError::Conflict)?;
    require(reads.contains(&f.other_body_file))?;
    require(!reads.contains(&f.old_body_file))?;
    drop(reads);

    fs::remove_file(&f.old_body_file)?;
    f.check(&[f.other_protected], BODY, &f.repo, PATH)?;
    require(matches!(
        f.reader.verify_closure(
            &[f.cut.owners.0.ok_or(IndexError::SnapshotUnavailable)?],
            256,
            &mut budget(2_000)?
        ),
        Err(IndexError::CorruptObject(_))
    ))?;

    fs::remove_file(&f.other_body_file)?;
    require(matches!(
        f.check(&[f.other_protected], BODY, &f.repo, PATH),
        Err(IndexError::CorruptObject(_))
    ))?;
    Ok(())
}

#[test]
fn recovery_closure_refuses_body_shared_by_any_separate_protected_route() -> TestResult {
    let f = Fixture::new()?;
    let source_alias = f.cut.owners.0.ok_or(IndexError::SnapshotUnavailable)?;
    let reject_aliases = || -> TestResult {
        for alias in [
            f.shared_through_record,
            f.shared_through_other_edge,
            source_alias,
        ] {
            for roots in [[f.other_protected, alias], [alias, f.other_protected]] {
                require(matches!(
                    f.check(&roots, BODY, &f.repo, PATH),
                    Err(IndexError::DigestConflict)
                ))?;
            }
        }
        Ok(())
    };
    // Role failure occurs before any body read, independent of disk state or traversal order.
    reject_aliases()?;
    fs::remove_file(&f.old_body_file)?;
    reject_aliases()?;
    fs::write(&f.old_body_file, b"damaged object frame")?;
    reject_aliases()?;
    require(
        !f.reads
            .0
            .lock()
            .map_err(|_error| IndexError::Conflict)?
            .contains(&f.old_body_file),
    )?;
    Ok(())
}

#[test]
fn recovery_closure_refuses_a_different_body_or_foreign_source_path() -> TestResult {
    let f = Fixture::new()?;
    require(matches!(
        f.check(&[], b"fn rogue() {}", &f.repo, PATH),
        Err(IndexError::DigestConflict)
    ))?;
    require(matches!(
        f.check(&[], BODY, &RepoId::new("foreign")?, PATH),
        Err(IndexError::SnapshotUnavailable)
    ))?;
    require(matches!(
        f.check(&[], BODY, &f.repo, "src/other.rs"),
        Err(IndexError::SnapshotUnavailable)
    ))?;
    Ok(())
}

#[test]
fn recovery_closure_refuses_another_owner_with_a_direct_or_transitive_alias() -> TestResult {
    let f = Fixture::new()?;
    for cut in &f.aliased_owner_cuts {
        require(matches!(
            f.reader.verify_source_body_recovery_closure_v1(
                cut,
                SourceBodyRecoveryTargetV1 {
                    repository: &f.repo,
                    path: PATH,
                    candidate_bytes: BODY,
                },
                &[],
                256,
                &mut budget(2_000)?,
            ),
            Err(IndexError::DigestConflict)
        ))?;
    }
    let reads = f.reads.0.lock().map_err(|_error| IndexError::Conflict)?;
    require(!reads.contains(&f.old_body_file))?;
    Ok(())
}

fn manifest_file() -> SourceRecoveryFullFileV1<'static> {
    SourceRecoveryFullFileV1 {
        path: PATH,
        language: "rust",
        byte_len: 13,
        sha256: [
            0xfa, 0x4e, 0x29, 0x46, 0xc9, 0xf4, 0x15, 0xbe, 0xbf, 0x61, 0x8a, 0x6e, 0x22, 0x4d,
            0x5f, 0x76, 0xdf, 0x46, 0xb1, 0x63, 0x21, 0x9c, 0x3c, 0x62, 0xdd, 0xed, 0x5b, 0xf0,
            0x11, 0x66, 0x35, 0x68,
        ],
    }
}

#[test]
fn recovery_closure_refuses_target_owner_aliased_by_path_or_repository() -> TestResult {
    let f = Fixture::new()?;
    for cut in &f.aliased_path_cuts {
        require(matches!(
            f.reader.verify_source_body_recovery_closure_v1(
                cut,
                SourceBodyRecoveryTargetV1 {
                    repository: &f.repo,
                    path: PATH,
                    candidate_bytes: BODY,
                },
                &[f.other_protected],
                256,
                &mut budget(2_000)?,
            ),
            Err(IndexError::DigestConflict)
        ))?;
    }
    require(
        !f.reads
            .0
            .lock()
            .map_err(|_error| IndexError::Conflict)?
            .contains(&f.old_body_file),
    )?;
    Ok(())
}

#[test]
fn recovery_full_matches_physical_candidate_against_manifest_rows() -> TestResult {
    let f = Fixture::new()?;
    let cut = f.cut.input_context_digest()?;
    require(
        f.reader.verify_source_recovery_full_v1(
            &f.cut,
            cut,
            &f.repo,
            [manifest_file()],
            &mut budget(2_000)?,
        )? == 1,
    )?;
    require(
        f.reads
            .0
            .lock()
            .map_err(|_error| IndexError::Conflict)?
            .contains(&f.old_body_file),
    )?;
    Ok(())
}

#[test]
fn recovery_full_retains_target_body_only_after_complete_manifest_match() -> TestResult {
    let f = Fixture::new()?;
    let expected_cut = f.cut.input_context_digest()?;
    let (count, body) = f.reader.verify_source_recovery_full_body_v1(
        &f.cut,
        expected_cut,
        &f.repo,
        [manifest_file()],
        PATH,
        &mut budget(2_000)?,
    )?;
    require(count == 1 && body.payload.as_slice() == BODY)?;
    let reads = f.reads.0.lock().map_err(|_| IndexError::Conflict)?;
    require(
        reads
            .iter()
            .filter(|path| **path == f.old_body_file)
            .count()
            == 1,
    )?;
    drop(reads);

    require(matches!(
        f.reader.verify_source_recovery_full_body_v1(
            &f.cut,
            expected_cut,
            &f.repo,
            [manifest_file(), manifest_file()],
            PATH,
            &mut budget(2_000)?,
        ),
        Err(IndexError::DigestConflict)
    ))?;
    require(matches!(
        f.reader.verify_source_recovery_full_body_v1(
            &f.cut,
            expected_cut,
            &f.repo,
            [manifest_file()],
            "src/not-in-manifest.rs",
            &mut budget(2_000)?,
        ),
        Err(IndexError::SnapshotUnavailable)
    ))?;
    Ok(())
}

#[test]
fn recovery_full_refuses_changed_body_language_or_cut() -> TestResult {
    let changed = Fixture::with_body(b"fn other() {}")?;
    require(matches!(
        changed.reader.verify_source_recovery_full_v1(
            &changed.cut,
            changed.cut.input_context_digest()?,
            &changed.repo,
            [manifest_file()],
            &mut budget(2_000)?,
        ),
        Err(IndexError::DigestConflict)
    ))?;
    let normal = Fixture::new()?;
    let mut wrong_language = manifest_file();
    wrong_language.language = "python";
    require(matches!(
        normal.reader.verify_source_recovery_full_v1(
            &normal.cut,
            normal.cut.input_context_digest()?,
            &normal.repo,
            [wrong_language],
            &mut budget(2_000)?,
        ),
        Err(IndexError::DigestConflict)
    ))?;
    require(matches!(
        normal.reader.verify_source_recovery_full_v1(
            &normal.cut,
            changed.cut.input_context_digest()?,
            &normal.repo,
            [manifest_file()],
            &mut budget(2_000)?,
        ),
        Err(IndexError::DigestConflict)
    ))?;
    Ok(())
}

#[test]
fn recovery_full_refuses_omitted_duplicate_or_foreign_rows() -> TestResult {
    let f = Fixture::new()?;
    let extra = f.aliased_owner_cuts[0];
    let digest = extra.input_context_digest()?;
    for rows in [
        vec![manifest_file()],
        vec![manifest_file(), manifest_file()],
    ] {
        require(matches!(
            f.reader.verify_source_recovery_full_v1(
                &extra,
                digest,
                &f.repo,
                rows,
                &mut budget(2_000)?,
            ),
            Err(IndexError::DigestConflict)
        ))?;
    }
    require(matches!(
        f.reader.verify_source_recovery_full_v1(
            &f.cut,
            f.cut.input_context_digest()?,
            &RepoId::new("foreign")?,
            [manifest_file()],
            &mut budget(2_000)?,
        ),
        Err(IndexError::SnapshotUnavailable)
    ))?;
    Ok(())
}

#[test]
fn recovery_full_refuses_an_unlisted_path_or_repository_alias() -> TestResult {
    let f = Fixture::new()?;
    for cut in &f.aliased_path_cuts {
        let mut work = budget(2_000)?;
        require(f.reader.source_file_count_v1(cut, &mut work)? == 1)?;
        f.reader.with_repository_source_file_v1(
            cut,
            &f.repo,
            PATH,
            &mut work,
            |_, _, bytes, _| require(bytes == BODY),
        )?;
        require(matches!(
            f.reader.verify_source_recovery_full_v1(
                cut,
                cut.input_context_digest()?,
                &f.repo,
                [manifest_file()],
                &mut work,
            ),
            Err(IndexError::DigestConflict)
        ))?;
    }
    Ok(())
}
