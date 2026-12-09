use super::*;
use quanta_index_core::index::{
    OwnerKey, ProducerId, RepoId, SourceCut, SourcePathKey, SourcePathOwners,
    SourcePathRepositoryKey, StableOwnerId, owner_map_key,
};

#[test]
fn held_source_reader_preserves_same_path_foreign_repositories_and_binary_bytes() -> TestResult {
    let root = private_root()?;
    let store = FileObjectStore::open(root.path())?;
    let mut work = budget(500)?;
    let repositories = [RepoId::new("first")?, RepoId::new("foreign")?];
    let contents = [vec![0, 255, 1], b"old complete text".to_vec()];
    let mut owner_edits = Vec::new();
    let mut repo_edits = Vec::new();
    let mut records = Vec::new();
    let mut bodies = Vec::new();
    for (ordinal, (repository, bytes)) in repositories.iter().zip(&contents).enumerate() {
        let body = store.put(bytes, &[], &mut work)?.reference;
        bodies.push((body, store.path_for(body)));
        let digest = body
            .0
            .0
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let encoded = format!(
            "{{\"path\":\"shared.rs\",\"bytes\":[{digest}],\"byte_len\":{},\"text\":\"Excluded\",\"source_repo_id\":\"{}\"}}",
            bytes.len(),
            repository.as_str(),
        );
        let record = store.put(encoded.as_bytes(), &[body], &mut work)?.reference;
        let owner = OwnerKey {
            producer: ProducerId([1; 16]),
            stable_id: StableOwnerId([ordinal as u8 + 1; 16]),
        };
        records.push((owner, record, store.path_for(record)));
        owner_edits.push(MapEdit::objects(
            owner_map_key(owner).to_vec(),
            None,
            Some(record),
        ));
        repo_edits.push(MapEdit {
            key: SourcePathRepositoryKey::new(Some(repository))?
                .as_slice()?
                .to_vec(),
            expected: None,
            next: Some(SourcePathOwners::LegacyOwner(owner).encode()?),
        });
    }
    // The canonical map requires ordered edits; repo identity is independent
    // of the containing revision and the shared path itself.
    repo_edits.sort_unstable_by(|left, right| left.key.cmp(&right.key));
    let owners = store
        .apply(MapRoot(None), &owner_edits, &AcceptMapInstall, &mut work)?
        .root;
    let repositories_root = store
        .apply(MapRoot(None), &repo_edits, &AcceptMapInstall, &mut work)?
        .root
        .0
        .ok_or("repository bucket absent")?;
    let paths = store
        .apply(
            MapRoot(None),
            &[MapEdit {
                key: SourcePathKey::copy("shared.rs", &work)?.as_slice().to_vec(),
                expected: None,
                next: Some(SourcePathOwners::Repositories(repositories_root).encode()?),
            }],
            &AcceptMapInstall,
            &mut work,
        )?
        .root;
    let cut = SourceCut {
        owners,
        paths,
        frontiers: MapRoot(None),
    };
    let (first_owner, first_record, _) = records.first().ok_or("first record absent")?;
    let (foreign_owner, foreign_record, _) = records.get(1).ok_or("foreign record absent")?;
    let misbound_cut = SourceCut {
        owners: store
            .apply(
                MapRoot(None),
                &[
                    MapEdit::objects(
                        owner_map_key(*first_owner).to_vec(),
                        None,
                        Some(*foreign_record),
                    ),
                    MapEdit::objects(
                        owner_map_key(*foreign_owner).to_vec(),
                        None,
                        Some(*first_record),
                    ),
                ],
                &AcceptMapInstall,
                &mut work,
            )?
            .root,
        ..cut
    };
    drop(store);
    let reads = Arc::new(Reads::default());
    let held = reader(root.path(), Arc::clone(&reads))?;
    let mut work = budget(500)?;
    require(held.source_file_count_v1(&cut, &mut work)? == 2)?;
    for (repository, expected) in repositories.iter().zip(&contents) {
        held.with_repository_source_file_v1(
            &cut,
            repository,
            "shared.rs",
            &mut work,
            |_, record, bytes, _| {
                require(record.source_repo_id.as_ref() == Some(repository))?;
                require(bytes == expected)?;
                Ok(())
            },
        )?;
    }
    require(matches!(
        held.with_repository_source_file_v1(
            &cut,
            &RepoId::new("absent")?,
            "shared.rs",
            &mut work,
            |_, _, _, _| Ok(()),
        ),
        Err(IndexError::SnapshotUnavailable)
    ))?;

    reads
        .0
        .lock()
        .map_err(|_error| IndexError::Conflict)?
        .clear();
    let mut expected_files = repositories.iter().zip(&contents);
    require(
        held.visit_repository_source_files_v1(&cut, &mut work, |repo, record, bytes, _| {
            let (expected_repo, expected_bytes) =
                expected_files.next().ok_or(IndexError::DigestConflict)?;
            require(repo == expected_repo && record.path == "shared.rs" && bytes == expected_bytes)
        })? == 2,
    )?;
    require(expected_files.next().is_none())?;
    {
        let opened = reads.0.lock().map_err(|_error| IndexError::Conflict)?;
        for (_, _, record_path) in &records {
            require(opened.iter().filter(|path| *path == record_path).count() == 1)?;
        }
    }
    let mut entered = false;
    require(matches!(
        held.visit_repository_source_files_v1(&misbound_cut, &mut work, |_, _, _, _| {
            entered = true;
            Ok(())
        }),
        Err(IndexError::DigestConflict)
    ))?;
    require(!entered)?;
    require(work.usage().writes == 0)?;

    fs::remove_file(&bodies[0].1)?;
    let mut work = budget(500)?;
    let mut expected_records = records.iter().zip(repositories.iter().zip(&bodies));
    let visited = held.visit_repository_source_records_v1(
        &cut,
        &mut work,
        |owner, reference, repo, record, _| {
            let ((expected_owner, expected_record, _), (expected_repo, expected_body)) =
                expected_records.next().ok_or(IndexError::DigestConflict)?;
            require(
                owner == *expected_owner
                    && reference == *expected_record
                    && repo == expected_repo
                    && record.path == "shared.rs"
                    && record.bytes == expected_body.0,
            )
        },
    )?;
    require(visited == 2)?;
    require(expected_records.next().is_none())?;
    require(matches!(
        held.visit_repository_source_files_v1(&cut, &mut work, |_, _, _, _| {
            entered = true;
            Ok(())
        }),
        Err(IndexError::CorruptObject(_))
    ))?;
    require(!entered)?;
    require(work.usage().writes == 0)?;
    Ok(())
}
