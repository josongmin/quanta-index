//! Fixed two-repository gold for the Native repository file predicate.

use super::*;
use quanta_index_contract::{RepoId, parse_native_content_query};
use quanta_index_core::index::{SourcePathOwners, SourcePathRepositoryKey};

fn repo_id(value: &str) -> Result<RepoId, IndexError> {
    RepoId::new(value).map_err(|error| IndexError::InvalidInput(error.to_string()))
}

fn add_repository_source(
    fixture: &mut VisitorFixture,
    paths: MapRoot,
    bucket: u8,
    owner: OwnerKey,
    source: ObjectRef,
    path: &str,
    repository: &RepoId,
) -> Result<(), IndexError> {
    let stored = fixture
        .objects
        .stored
        .get(&source)
        .ok_or(IndexError::ResourceLimited)?;
    let mut record: SourceRecord = decode(&stored.payload)?;
    record.path = path.into();
    record.source_repo_id = Some(repository.clone());
    fixture
        .objects
        .add(source, encode(&record)?, vec![record.bytes])?;
    let mut path_key = b"path\0".to_vec();
    path_key.extend_from_slice(path.as_bytes());
    fixture.maps.add(
        paths,
        path_key,
        SourcePathOwners::Repositories(reference(bucket)).encode()?,
    )?;
    let repo_key = SourcePathRepositoryKey::new(Some(repository))?;
    fixture.maps.add(
        MapRoot(Some(reference(bucket))),
        repo_key.as_slice()?.to_vec(),
        quanta_index_core::index::path_owner_map_value(owner)?,
    )?;
    Ok(())
}

fn repo_fixture() -> Result<(VisitorFixture, OwnerKey), IndexError> {
    repo_fixture_with_second_path("body/b.rs")
}

fn repo_fixture_with_second_path(
    second_path: &str,
) -> Result<(VisitorFixture, OwnerKey), IndexError> {
    repo_fixture_with_second_path_and_repository(second_path, false)
}

fn repo_fixture_with_second_path_and_repository(
    second_path: &str,
    same_repository: bool,
) -> Result<(VisitorFixture, OwnerKey), IndexError> {
    let (mut fixture, other) = two_owner_phrase_fixture()?;
    let first_repo = repo_id("corp-a")?;
    let other_repo = if same_repository {
        first_repo.clone()
    } else {
        repo_id("corp-b")?
    };
    let paths = MapRoot(Some(reference(80)));
    let first_owner = fixture.owner;
    let first_source = fixture.source_ref;
    add_repository_source(
        &mut fixture,
        paths,
        81,
        first_owner,
        first_source,
        "body/a.rs",
        &first_repo,
    )?;
    add_repository_source(
        &mut fixture,
        paths,
        if second_path == "body/a.rs" { 81 } else { 82 },
        other,
        reference(71),
        second_path,
        &other_repo,
    )?;

    // This published source is a witness, not a Text member candidate. A
    // matching file in corp-a must gate corp-a's different body/a.rs file.
    let witness = OwnerKey {
        producer: fixture.owner.producer,
        stable_id: StableOwnerId([93; 16]),
    };
    let witness_body = reference(91);
    let witness_source = reference(92);
    fixture
        .objects
        .add(witness_body, b"needle alpha".to_vec(), Vec::new())?;
    fixture.objects.add(
        witness_source,
        encode(&SourceRecord {
            path: "src/lib.rs".into(),
            bytes: witness_body,
            byte_len: 12,
            text: SourceTextAdmission::Utf8 {
                policy: fixture.recipe.admission_policy,
            },
            source_repo_id: Some(first_repo.clone()),
            language: None,
        })?,
        vec![witness_body],
    )?;
    fixture.maps.add(
        fixture.ticket.view.source.owners,
        owner_map_key(witness).to_vec(),
        witness_source,
    )?;
    add_repository_source(
        &mut fixture,
        paths,
        83,
        witness,
        witness_source,
        "src/lib.rs",
        &first_repo,
    )?;
    fixture.ticket.view.source.paths = paths;
    // The base phrase fixture used unidentified Source records. Replace its
    // directory with the three authenticated repository identities above.
    let directory = fixture_repository_path_root();
    let _previous = fixture
        .maps
        .roots
        .remove(&directory.0.ok_or(IndexError::ResourceLimited)?);
    for (owner, source) in [
        (first_owner, first_source),
        (other, reference(71)),
        (witness, witness_source),
    ] {
        seed_fixture_repository_owner(&mut fixture, directory, owner, source)?;
    }
    let artifact = fixture.member.artifact;
    let stored = fixture
        .objects
        .stored
        .get(&artifact)
        .ok_or(IndexError::ResourceLimited)?;
    let mut root: Root = decode(&stored.payload)?;
    check_eq!(root.path_postings, directory);
    root.path_docs = 3;
    let payload = encode(&root)?;
    fixture.member.logical_commitment = Digest(Sha256::digest(&payload).into());
    fixture
        .objects
        .add(artifact, payload, root_children(root).as_slice().to_vec())?;
    fixture.objects.add(
        fixture.member_ref,
        encode(&fixture.member)?,
        vec![artifact, reference(1)],
    )?;
    Ok((fixture, other))
}

#[test]
fn scoped_witnesses_visit_only_one_repository_even_when_foreign_paths_fill_a_second_page()
-> Result<(), IndexError> {
    use crate::native::text_path::repository_owners::visit_repository_owner_edits;
    use crate::native::text_repo_predicate::RepoPredicateProgram;
    use crate::plan::{RepoFileConstraint, RepoFileMatcher};

    let witness_reads = |foreign_paths: u16| -> Result<(usize, usize), IndexError> {
        let (mut fixture, foreign_owner) = repo_fixture()?;
        let paths = fixture.ticket.view.source.paths;
        let postings = MapRoot(Some(reference(97)));
        let witness = OwnerKey {
            producer: fixture.owner.producer,
            stable_id: StableOwnerId([93; 16]),
        };
        let witness_source = reference(92);
        let stored = fixture
            .objects
            .stored
            .get(&witness_source)
            .ok_or(IndexError::ResourceLimited)?;
        let mut record: SourceRecord = decode(&stored.payload)?;
        record.text = SourceTextAdmission::Excluded;
        fixture
            .objects
            .add(witness_source, encode(&record)?, vec![record.bytes])?;
        let add_posting = |fixture: &mut VisitorFixture, owner, source| -> Result<(), IndexError> {
            let stored = fixture
                .objects
                .stored
                .get(&source)
                .ok_or(IndexError::ResourceLimited)?;
            let change = SourceChange {
                owner,
                prior: None,
                next: Some((
                    source,
                    SourceRecordOwner::new_unscoped(decode(&stored.payload)?),
                )),
            };
            visit_repository_owner_edits(&change, |key, expected, selected| {
                check_eq!(expected, None);
                let selected = selected.ok_or(IndexError::ResourceLimited)?;
                fixture.maps.add(postings, key.to_vec(), selected)
            })
        };
        let first_owner = fixture.owner;
        let first_source = fixture.source_ref;
        add_posting(&mut fixture, first_owner, first_source)?;
        add_posting(&mut fixture, witness, witness_source)?;
        add_posting(&mut fixture, foreign_owner, reference(71))?;

        let foreign_repo = repo_id("corp-b")?;
        for index in 0..foreign_paths {
            let path = format!("foreign/{index:03}.rs");
            let mut source_digest = [240; 32];
            source_digest[..2].copy_from_slice(&index.to_be_bytes());
            let source = ObjectRef(Digest(source_digest));
            let mut stable_id = [241; 16];
            stable_id[..2].copy_from_slice(&index.to_be_bytes());
            let owner = OwnerKey {
                producer: fixture.owner.producer,
                stable_id: StableOwnerId(stable_id),
            };
            let record = SourceRecord {
                path: path.clone(),
                bytes: reference(70),
                byte_len: 7,
                text: SourceTextAdmission::Excluded,
                source_repo_id: Some(foreign_repo.clone()),
                language: None,
            };
            fixture
                .objects
                .add(source, encode(&record)?, vec![record.bytes])?;
            fixture.maps.add(
                fixture.ticket.view.source.owners,
                owner_map_key(owner).to_vec(),
                source,
            )?;
            add_repository_source(
                &mut fixture,
                paths,
                u8::try_from(100 + index).map_err(|_| IndexError::ResourceLimited)?,
                owner,
                source,
                &path,
                &foreign_repo,
            )?;
            add_posting(&mut fixture, owner, source)?;
        }

        let repository = repo_id("corp-a")?;
        let constraint = RepoFileConstraint {
            matchers: vec![RepoFileMatcher::Path("src/lib.rs".into())],
        };
        fixture.maps.counted_inventory = paths;
        fixture.maps.witness_root = postings;
        let mut work = repo_budget()?;
        let mut context = TextReadContext {
            ticket: &fixture.ticket,
            objects: &fixture.objects,
            maps: &fixture.maps,
            budget: &mut work,
        };
        let index = NativeTextIndex::new(fixture.recipe);
        let program = RepoPredicateProgram::prepare(
            &[Some(&constraint)],
            SelectedTextRoot::Tree(Root {
                path_postings: postings,
                path_docs: 3 + u64::from(foreign_paths),
                ..Root::default()
            }),
            Some(&repository),
            None,
            CaseMode::Sensitive,
            &index,
            &mut context,
        )?;
        check_eq!(
            program.mask(&index, first_owner, first_source, &mut context)?,
            1
        );
        Ok((
            fixture.maps.inventory_scans.load(Ordering::Relaxed),
            fixture.maps.witness_rows.load(Ordering::Relaxed),
        ))
    };

    check_eq!(witness_reads(0)?, (0, 2));
    check_eq!(witness_reads(129)?, (0, 2));
    Ok(())
}

#[test]
fn scoped_witness_charges_utf8_work_before_validating_body() -> Result<(), IndexError> {
    use crate::native::text_repo_predicate::RepoPredicateProgram;
    use crate::plan::{RepoFileConstraint, RepoFileMatcher};

    let observe = |byte_len: usize, limit: u64, expect_denial: bool| -> Result<u64, IndexError> {
        let (mut fixture, _) = repo_fixture()?;
        let body = reference(91);
        let source = reference(92);
        let stored = fixture
            .objects
            .stored
            .get(&source)
            .ok_or(IndexError::ResourceLimited)?;
        let mut witness: SourceRecord = decode(&stored.payload)?;
        witness.byte_len = u64::try_from(byte_len).map_err(|_| IndexError::ResourceLimited)?;
        let mut malformed = vec![b'x'; byte_len];
        *malformed.last_mut().ok_or(IndexError::ResourceLimited)? = 0xff;
        fixture.objects.add(body, malformed, Vec::new())?;
        fixture.objects.add(source, encode(&witness)?, vec![body])?;
        fixture.objects.counted_body = Some(body);

        let deadline = Instant::now()
            .checked_add(Duration::from_secs(30))
            .ok_or(IndexError::ResourceLimited)?;
        let mut work = WorkBudget::new(
            WorkLimits {
                reads: 1_000_000,
                writes: 0,
                bytes: limit,
                mutations: 0,
            },
            deadline,
        );
        let repository = repo_id("corp-a")?;
        let constraint = RepoFileConstraint {
            matchers: vec![
                RepoFileMatcher::Path("src/lib.rs".into()),
                RepoFileMatcher::Content("needle".into()),
            ],
        };
        let result = RepoPredicateProgram::prepare(
            &[Some(&constraint)],
            SelectedTextRoot::Tree(Root {
                path_postings: fixture_repository_path_root(),
                path_docs: 3,
                ..Root::default()
            }),
            Some(&repository),
            None,
            CaseMode::Sensitive,
            &NativeTextIndex::new(fixture.recipe),
            &mut TextReadContext {
                ticket: &fixture.ticket,
                objects: &fixture.objects,
                maps: &fixture.maps,
                budget: &mut work,
            },
        );
        check_eq!(fixture.objects.body_reads.load(Ordering::Relaxed), 1);
        if expect_denial {
            check!(matches!(result, Err(IndexError::ResourceLimited)));
        } else {
            check!(matches!(result, Err(IndexError::CorruptObject(message))
                if message == "repository witness admitted text is not UTF-8"));
        }
        Ok(work.usage().bytes)
    };

    // The fixture ports charge reads but do not charge body bytes. These two
    // Source records have the same wire length and differ only in body length.
    let short = observe(128, u64::MAX, false)?;
    let long = observe(256, u64::MAX, false)?;
    check_eq!(long, short + 128);
    let _used = observe(256, long - 1, true)?;
    Ok(())
}

#[test]
fn overlay_search_checks_every_selected_path_owner_in_a_repository_bucket() -> Result<(), IndexError>
{
    use super::overlay_tests::{captured_overlay, reader_overlay};
    use quanta_index_core::index::NativeTextHitSource;

    let (fixture, other) = repo_fixture()?;
    let query = |fixture: &VisitorFixture, mask_other| {
        let mut overlay = vec![captured_overlay(
            fixture.owner,
            Some("body/a.rs"),
            Some("one draft"),
        )];
        if mask_other {
            overlay.push(captured_overlay(other, None, None));
            overlay.sort_unstable_by_key(|row| row.owner);
        }
        let constraints = quanta_index_contract::QueryConstraintSetV1::unconstrained();
        reader_overlay(fixture, overlay, &constraints, 2)
    };
    let require_overlay_hit = |fixture: &VisitorFixture, mask_other, matched| {
        let result = query(fixture, mask_other)?;
        check_eq!(result.matched, matched);
        check!(result.hits.iter().any(|hit| {
            hit.owner == fixture.owner
                && hit.source == NativeTextHitSource::Overlay { revision: 19 }
                && hit.path == "body/a.rs"
        }));
        Ok(())
    };
    require_overlay_hit(&fixture, false, 2)?;

    let (shared_path, _) = repo_fixture_with_second_path("body/a.rs")?;
    require_overlay_hit(&shared_path, false, 2)?;

    let (same_repository, second) =
        repo_fixture_with_second_path_and_repository("body/b.rs", true)?;
    let query_second = |mask_first| {
        let mut overlay = vec![captured_overlay(
            second,
            Some("body/a.rs"),
            Some("one draft"),
        )];
        if mask_first {
            overlay.push(captured_overlay(same_repository.owner, None, None));
            overlay.sort_unstable_by_key(|row| row.owner);
        }
        let constraints = quanta_index_contract::QueryConstraintSetV1::unconstrained();
        reader_overlay(&same_repository, overlay, &constraints, 2)
    };
    check!(matches!(query_second(false), Err(IndexError::Conflict)));
    let result = query_second(true)?;
    check_eq!(result.matched, 1);
    check!(result.hits.iter().any(|hit| {
        hit.owner == second
            && hit.source == NativeTextHitSource::Overlay { revision: 19 }
            && hit.path == "body/a.rs"
    }));
    Ok(())
}

#[test]
fn overlay_rename_in_repository_bucket_keeps_stable_results() -> Result<(), IndexError> {
    use super::overlay_tests::{captured_overlay, reader_overlay};
    use quanta_index_core::index::NativeTextHitSource;

    let (fixture, other) = repo_fixture_with_second_path("body/a.rs")?;
    let overlay = || {
        let mut rows = vec![
            captured_overlay(fixture.owner, Some("body/a.rs"), Some("one draft")),
            captured_overlay(other, Some("body/renamed.rs"), Some("one revised")),
        ];
        rows.sort_unstable_by_key(|row| row.owner);
        rows
    };
    let constraints = quanta_index_contract::QueryConstraintSetV1::unconstrained();
    let first = reader_overlay(&fixture, overlay(), &constraints, 2)?;
    let repeated = reader_overlay(&fixture, overlay(), &constraints, 2)?;
    check_eq!(first.matched, 2);
    check_eq!(first.remaining, 2);
    check_eq!(first.hits.len(), 2);
    check_eq!(repeated.matched, first.matched);
    check_eq!(repeated.remaining, first.remaining);
    check_eq!(first.hits, repeated.hits);
    check!(
        first
            .hits
            .iter()
            .all(|hit| hit.source == NativeTextHitSource::Overlay { revision: 19 })
    );
    check!(
        first
            .hits
            .iter()
            .any(|hit| { hit.owner == fixture.owner && hit.path == "body/a.rs" })
    );
    check!(
        first
            .hits
            .iter()
            .any(|hit| { hit.owner == other && hit.path == "body/renamed.rs" })
    );
    Ok(())
}

#[test]
fn overlay_repository_bucket_rejects_corrupt_source_repository_and_path() -> Result<(), IndexError>
{
    use super::overlay_tests::{captured_overlay, reader_overlay};

    let (mut fixture, other) = repo_fixture_with_second_path("body/a.rs")?;
    let source = reference(71);
    let stored = fixture
        .objects
        .stored
        .get(&source)
        .ok_or(IndexError::ResourceLimited)?;
    let original: SourceRecord = decode(&stored.payload)?;
    let overlay = || {
        let mut rows = vec![
            captured_overlay(fixture.owner, Some("body/a.rs"), Some("one draft")),
            captured_overlay(other, None, None),
        ];
        rows.sort_unstable_by_key(|row| row.owner);
        rows
    };
    let constraints = quanta_index_contract::QueryConstraintSetV1::unconstrained();

    let mut wrong_repository = original.clone();
    wrong_repository.source_repo_id = Some(repo_id("corp-a")?);
    fixture.objects.add(
        source,
        encode(&wrong_repository)?,
        vec![wrong_repository.bytes],
    )?;
    check!(matches!(
        reader_overlay(&fixture, overlay(), &constraints, 2),
        Err(IndexError::CorruptObject(_))
    ));

    let mut wrong_path = original;
    wrong_path.path = "body/foreign.rs".into();
    fixture
        .objects
        .add(source, encode(&wrong_path)?, vec![wrong_path.bytes])?;
    check!(matches!(
        reader_overlay(&fixture, overlay(), &constraints, 2),
        Err(IndexError::CorruptObject(_))
    ));
    Ok(())
}

/// [`repo_fixture`] with its keyword path postings published, so the
/// member answers `select:path` pages.
fn path_projected_fixture() -> Result<(VisitorFixture, OwnerKey), IndexError> {
    let (mut fixture, other) = repo_fixture()?;
    let path_root = MapRoot(Some(reference(94)));
    let witness = OwnerKey {
        producer: fixture.owner.producer,
        stable_id: StableOwnerId([93; 16]),
    };
    for (owner, source) in [
        (fixture.owner, fixture.source_ref),
        (other, reference(71)),
        (witness, reference(92)),
    ] {
        seed_fixture_repository_owner(&mut fixture, path_root, owner, source)?;
    }
    for (owner, record, name) in [
        (fixture.owner, fixture.source_ref, b"a".as_slice()),
        (other, reference(71), b"b".as_slice()),
    ] {
        for term in [b"body".as_slice(), name, b"rs".as_slice()] {
            for case in [0, 1] {
                let length = u16::try_from(term.len().saturating_add(1))
                    .map_err(|_error| IndexError::ResourceLimited)?;
                let mut key = length.to_be_bytes().to_vec();
                key.push(case);
                key.extend_from_slice(term);
                key.extend_from_slice(&owner_key(owner));
                fixture.maps.add(path_root, key, record)?;
            }
        }
    }
    let artifact = fixture.member.artifact;
    let stored = fixture
        .objects
        .stored
        .get(&artifact)
        .ok_or(IndexError::ResourceLimited)?;
    let mut root: Root = decode(&stored.payload)?;
    root.path_postings = path_root;
    root.path_indexed_tokens = 6;
    let payload = encode(&root)?;
    fixture.member.logical_commitment = Digest(Sha256::digest(&payload).into());
    fixture
        .objects
        .add(artifact, payload, root_children(root).as_slice().to_vec())?;
    fixture.objects.add(
        fixture.member_ref,
        encode(&fixture.member)?,
        vec![fixture.member.artifact, reference(1)],
    )?;

    Ok((fixture, other))
}

#[test]
fn select_path_unions_only_singleton_keyword_path_postings() -> Result<(), IndexError> {
    use quanta_index_contract::{LqCase, LqExpr, LqFilter, LqLeaf, LqQuery, LqSelect, LqSpan};

    let (fixture, _other) = path_projected_fixture()?;
    let keyword = |value: &str| LqExpr::Leaf(LqLeaf::Keyword(value.into()));
    let search = |expr, project| {
        let mut query = LqQuery::empty(LqSpan::synthetic(0));
        query.expr = expr;
        query.options.case = Some(LqCase::Sensitive);
        if project {
            query.filters.push(LqFilter::Select {
                dim: LqSelect::Path,
            });
        }
        let plan = crate::planner::LexicalPlanner::plan(&query)
            .map_err(|error| IndexError::InvalidInput(error.to_string()))?;
        search_phrase_plan(&fixture, &plan, 1)
    };
    check_eq!(search(keyword("body"), false)?.matched, 0);
    let ranked = search(keyword("body"), true)?;
    check_eq!(ranked.matched, 2);
    check_eq!(ranked.remaining, 2);
    check_eq!(ranked.hits.len(), 1);
    check_eq!(
        ranked.hits.first().map(|hit| hit.owner),
        Some(fixture.owner)
    );
    check_eq!(search(keyword("body/a"), true)?.matched, 1);
    check_eq!(search(keyword("a/body"), true)?.matched, 0);
    check_eq!(search(keyword("one"), true)?.matched, 2);
    check_eq!(
        search(LqExpr::All(vec![keyword("body"), keyword("one")]), true)?.matched,
        0
    );
    Ok(())
}

#[test]
fn select_path_reuses_tree_source_and_checks_reverse_owner() -> Result<(), IndexError> {
    let (mut fixture, _) = path_projected_fixture()?;
    fixture
        .objects
        .tracked_sources
        .extend([fixture.source_ref, reference(71)]);
    let query = "one select:path case:yes";
    let ranking = search(&fixture, query, 1)?;
    check_eq!(ranking.matched, 2);
    check_eq!(ranking.hits.len(), 1);
    check_eq!(
        fixture.objects.tracked_source_reads.load(Ordering::Relaxed),
        2
    );

    let second_repo = repo_id("corp-b")?;
    let second_key = SourcePathRepositoryKey::new(Some(&second_repo))?;
    fixture.maps.add(
        MapRoot(Some(reference(82))),
        second_key.as_slice()?.to_vec(),
        quanta_index_core::index::path_owner_map_value(fixture.owner)?,
    )?;
    check!(matches!(
        search(&fixture, query, 1),
        Err(IndexError::CorruptObject(message))
            if message == "native text source path owner differs from selected owner"
    ));
    Ok(())
}

#[test]
fn select_path_rejects_late_posting_corruption_after_top_k_is_full() -> Result<(), IndexError> {
    let (mut fixture, second) = path_projected_fixture()?;
    let query = "one select:path case:yes";
    let intact = search(&fixture, query, 1)?;
    check_eq!(intact.matched, 2);
    check_eq!(
        intact.hits.first().map(|hit| hit.owner),
        Some(fixture.owner)
    );
    check!(fixture.owner < second);

    let occurrence = fixture
        .maps
        .lookup_object(
            MapRoot(Some(reference(72))),
            &stored_term_key("one", CaseMode::Sensitive)?,
            &mut repo_budget()?,
        )?
        .ok_or_else(|| IndexError::BackendViolation("second path posting absent".into()))?;
    fixture.objects.counted_occurrence = Some(occurrence);
    fixture.objects.add(occurrence, b"{".to_vec(), Vec::new())?;
    check!(matches!(
        search(&fixture, query, 1),
        Err(IndexError::CorruptObject(_))
    ));
    check!(fixture.objects.occurrence_reads.load(Ordering::Relaxed) > 0);
    Ok(())
}

#[test]
fn select_path_reuses_layered_source_and_checks_reverse_owner() -> Result<(), IndexError> {
    use text_segment::wire_v2;

    let (mut fixture, second) = two_segment_read_fixture(true)?;
    let paths = MapRoot(Some(reference(80)));
    let first_repo = repo_id("corp-a")?;
    let second_repo = repo_id("corp-b")?;
    let first_owner = fixture.owner;
    let first_source = fixture.source_ref;
    add_repository_source(
        &mut fixture,
        paths,
        81,
        first_owner,
        first_source,
        "one/a.rs",
        &first_repo,
    )?;
    add_repository_source(
        &mut fixture,
        paths,
        82,
        second,
        reference(91),
        "body/b.rs",
        &second_repo,
    )?;
    fixture.ticket.view.source.paths = paths;

    // The V2 root authenticates both Source map roots, so publish the new cut
    // while retaining the fixture's dense partition and path index.
    let artifact = fixture.member.artifact;
    let stored = fixture
        .objects
        .stored
        .get(&artifact)
        .ok_or(IndexError::ResourceLimited)?;
    let root = wire_v2::decode_root(
        &stored.payload,
        fixture.recipe.output_policy(),
        &stored.registration.children,
    )?;
    let path = root.path;
    check_eq!(root.count, 1);
    let rows = [wire_v2::RootRow {
        upper: [0xff; 32],
        kind: wire_v2::PartitionKind::Manifest,
        reference: reference(94),
        live_docs: 2,
        live_tokens: 8,
    }];
    let cut = wire_v2::TextCut::of(fixture.ticket.view.source);
    let mut payload = Vec::new();
    let (docs, tokens) = wire_v2::encode_root(
        &mut payload,
        fixture.recipe.output_policy(),
        cut,
        path,
        &rows,
    )?;
    check_eq!((docs, tokens), (2, 8));
    fixture.objects.add(
        artifact,
        payload,
        cut.edges()
            .chain(path.postings.0)
            .chain(rows.iter().map(|row| row.reference))
            .collect(),
    )?;
    fixture.member.logical_commitment =
        wire_v2::logical_commitment(fixture.recipe.output_policy(), cut, docs, tokens, path);
    fixture.objects.add(
        fixture.member_ref,
        encode(&fixture.member)?,
        std::iter::once(artifact)
            .chain(fixture.ticket.view.source.owners.0)
            .collect(),
    )?;

    let body_ranking = search(&fixture, "one case:yes", 1)?;
    fixture
        .objects
        .tracked_sources
        .extend([fixture.source_ref, reference(91)]);
    let query = "one select:path case:yes";
    let ranking = search(&fixture, query, 1)?;
    check_eq!(ranking.matched, 2);
    check_eq!(ranking.remaining, 2);
    check_eq!(ranking.hits.len(), 1);
    check_eq!(ranking.hits[0].owner, fixture.owner);
    check_eq!(ranking.matched, body_ranking.matched);
    check_eq!(
        ranking.hits[0].score.to_bits(),
        body_ranking.hits[0].score.to_bits()
    );
    check_eq!(
        ranking.hits[0].source,
        crate::native::text_query::NativeTextHitSource::Durable(fixture.source_ref)
    );
    check_eq!(
        fixture.objects.tracked_source_reads.load(Ordering::Relaxed),
        2
    );

    // Two distinct Layered term heads share each pinned Source. The owner
    // merge authenticates each record once, including the second owner that
    // a narrower Boolean expression will not select.
    let _previous = fixture
        .objects
        .tracked_source_reads
        .swap(0, Ordering::Relaxed);
    let both = search(&fixture, "one AND two select:path case:yes", 1)?;
    check_eq!(both.matched, 2);
    check_eq!(
        fixture.objects.tracked_source_reads.load(Ordering::Relaxed),
        2
    );

    let narrow = search(&fixture, "one AND three select:path case:yes", 1)?;
    check_eq!(narrow.matched, 1);
    check_eq!(
        narrow.hits.first().map(|hit| hit.owner),
        Some(fixture.owner)
    );

    let second_source = fixture
        .objects
        .stored
        .get(&reference(91))
        .ok_or(IndexError::ResourceLimited)?
        .clone();
    fixture.objects.add(
        reference(91),
        b"{".to_vec(),
        second_source.registration.children.clone(),
    )?;
    check!(matches!(
        search(&fixture, "one AND three select:path case:yes", 1),
        Err(IndexError::CorruptObject(_))
    ));
    fixture.objects.add(
        reference(91),
        second_source.payload.clone(),
        second_source.registration.children.clone(),
    )?;

    // Give the first owner a genuine Layered path hit for `one`. This query
    // must borrow the path-owned record rather than read its Source again.
    let term_key = stored_term_key("one", CaseMode::Sensitive)?;
    let mut path_key = u16::try_from(term_key.len())
        .map_err(|_width| IndexError::ResourceLimited)?
        .to_be_bytes()
        .to_vec();
    path_key.extend_from_slice(&term_key);
    path_key.extend_from_slice(&owner_key(first_owner));
    fixture.maps.add(
        path.postings,
        path_key,
        MapValue::inline(&first_source.0.0, [])?,
    )?;
    let mut path_with_one = path;
    path_with_one.statistics.indexed_tokens = 6;
    let mut payload = Vec::new();
    let (docs, tokens) = wire_v2::encode_root(
        &mut payload,
        fixture.recipe.output_policy(),
        cut,
        path_with_one,
        &rows,
    )?;
    fixture.objects.add(
        artifact,
        payload,
        cut.edges()
            .chain(path_with_one.postings.0)
            .chain(rows.iter().map(|row| row.reference))
            .collect(),
    )?;
    fixture.member.logical_commitment = wire_v2::logical_commitment(
        fixture.recipe.output_policy(),
        cut,
        docs,
        tokens,
        path_with_one,
    );
    fixture.objects.add(
        fixture.member_ref,
        encode(&fixture.member)?,
        std::iter::once(artifact)
            .chain(fixture.ticket.view.source.owners.0)
            .collect(),
    )?;

    let _previous = fixture
        .objects
        .tracked_source_reads
        .swap(0, Ordering::Relaxed);
    let path_hit = search(&fixture, query, 1)?;
    check_eq!(path_hit.matched, 2);
    check_eq!(path_hit.hits[0].owner, first_owner);
    check!(path_hit.hits[0].score > ranking.hits[0].score);
    check_eq!(
        fixture.objects.tracked_source_reads.load(Ordering::Relaxed),
        2
    );

    // The Layered path root stores repository owner values as inline Source
    // digests. These rows are independent of the reverse path directory.
    for (owner, source) in [(first_owner, first_source), (second, reference(91))] {
        let stored = fixture
            .objects
            .stored
            .get(&source)
            .ok_or(IndexError::ResourceLimited)?;
        let record: SourceRecord = decode(&stored.payload)?;
        let change = SourceChange {
            owner,
            prior: None,
            next: Some((source, SourceRecordOwner::new_unscoped(record))),
        };
        crate::native::text_path::repository_owners::visit_repository_owner_edits(
            &change,
            |key, expected, next| {
                if expected.is_some() {
                    return Err(IndexError::BackendViolation(
                        "scoped Layered fixture unexpectedly removed a repository owner".into(),
                    ));
                }
                let source = next.ok_or(IndexError::ResourceLimited)?;
                fixture.maps.add(
                    path.postings,
                    key.to_vec(),
                    MapValue::inline(&source.0.0, [])?,
                )
            },
        )?;
    }

    // Repository-scoped Layered path grouping must authenticate the local
    // Source once across two term heads. A proven foreign owner needs no
    // Source object, even though its posting rows must still reach EOF.
    let scoped_query = parse_native_content_query("one AND two select:path case:yes")
        .map_err(|error| IndexError::InvalidInput(error.to_string()))?;
    let scoped_plan = crate::planner::LexicalPlanner::plan(&scoped_query)
        .map_err(|error| IndexError::InvalidInput(error.to_string()))?;
    let scoped = |fixture: &VisitorFixture, repository: &RepoId| {
        let mut work = repo_budget()?;
        let bound = BoundTextMember {
            member: fixture.member.clone(),
            view: fixture.ticket.view.identity,
        };
        NativeTextIndex::new(fixture.recipe).search_content_with_bound_member(
            &bound,
            &scoped_plan,
            &quanta_index_contract::QueryConstraintSetV1::unconstrained(),
            Some(repository),
            None,
            crate::native::text_query::TextContentExecution {
                top_k: 1,
                policy: crate::native::text_query::Bm25Policy { k1: 1.2, b: 0.75 },
                rank_after: None,
            },
            None,
            false,
            None,
            None,
            None,
            TextReadContext {
                ticket: &fixture.ticket,
                objects: &fixture.objects,
                maps: &fixture.maps,
                budget: &mut work,
            },
        )
    };
    let foreign = fixture
        .objects
        .stored
        .remove(&reference(91))
        .ok_or(IndexError::ResourceLimited)?;
    let _prior = fixture
        .objects
        .tracked_source_reads
        .swap(0, Ordering::Relaxed);
    let local = scoped(&fixture, &first_repo)?;
    check_eq!(local.matched, 1);
    check_eq!(local.hits.first().map(|hit| hit.owner), Some(first_owner));
    check_eq!(
        fixture.objects.tracked_source_reads.load(Ordering::Relaxed),
        1
    );
    let _previous = fixture.objects.stored.insert(reference(91), foreign);

    let first = fixture
        .objects
        .stored
        .remove(&first_source)
        .ok_or(IndexError::ResourceLimited)?;
    let _prior = fixture
        .objects
        .tracked_source_reads
        .swap(0, Ordering::Relaxed);
    let late = scoped(&fixture, &second_repo)?;
    check_eq!(late.matched, 1);
    check_eq!(late.hits.first().map(|hit| hit.owner), Some(second));
    check_eq!(
        fixture.objects.tracked_source_reads.load(Ordering::Relaxed),
        1
    );
    let second_record = fixture
        .objects
        .stored
        .get(&reference(91))
        .ok_or(IndexError::ResourceLimited)?
        .clone();
    fixture.objects.add(
        reference(91),
        b"{".to_vec(),
        second_record.registration.children.clone(),
    )?;
    check!(matches!(scoped(&fixture, &second_repo), Err(IndexError::CorruptObject(_))));
    let _previous = fixture.objects.stored.insert(reference(91), second_record);
    let _previous = fixture.objects.stored.insert(first_source, first);

    // A path posting can authenticate an Excluded Source, but a same-owner
    // body term must still enforce the Text admission policy.
    let stored = fixture
        .objects
        .stored
        .get(&fixture.source_ref)
        .ok_or(IndexError::ResourceLimited)?;
    let mut excluded: SourceRecord = decode(&stored.payload)?;
    excluded.text = SourceTextAdmission::Excluded;
    fixture
        .objects
        .add(fixture.source_ref, encode(&excluded)?, vec![excluded.bytes])?;
    check!(matches!(
        search(&fixture, query, 1),
        Err(IndexError::CorruptObject(message))
            if message == "text universe source admission, path or edges mismatch"
    ));
    excluded.text = SourceTextAdmission::Utf8 {
        policy: fixture.recipe.admission_policy,
    };
    fixture
        .objects
        .add(fixture.source_ref, encode(&excluded)?, vec![excluded.bytes])?;

    let second_key = SourcePathRepositoryKey::new(Some(&second_repo))?;
    fixture.maps.add(
        MapRoot(Some(reference(82))),
        second_key.as_slice()?.to_vec(),
        quanta_index_core::index::path_owner_map_value(fixture.owner)?,
    )?;
    check!(matches!(
        search(&fixture, query, 1),
        Err(IndexError::CorruptObject(message))
            if message == "native text source path owner differs from selected owner"
    ));
    Ok(())
}

fn search(
    fixture: &VisitorFixture,
    source: &str,
    top_k: u32,
) -> Result<crate::native::text_query::NativeTextRanking, IndexError> {
    search_with_budget(fixture, source, top_k, &mut repo_budget()?)
}

fn search_with_budget(
    fixture: &VisitorFixture,
    source: &str,
    top_k: u32,
    work: &mut WorkBudget,
) -> Result<crate::native::text_query::NativeTextRanking, IndexError> {
    let query = parse_native_content_query(source)
        .map_err(|error| IndexError::InvalidInput(error.to_string()))?;
    let plan = crate::planner::LexicalPlanner::plan(&query)
        .map_err(|error| IndexError::InvalidInput(error.to_string()))?;
    NativeTextIndex::new(fixture.recipe).search_content(
        &fixture.member,
        &plan,
        &quanta_index_contract::QueryConstraintSetV1::unconstrained(),
        top_k,
        crate::native::text_query::Bm25Policy { k1: 1.2, b: 0.75 },
        TextReadContext {
            ticket: &fixture.ticket,
            objects: &fixture.objects,
            maps: &fixture.maps,
            budget: work,
        },
    )
}

fn repo_budget() -> Result<WorkBudget, IndexError> {
    let deadline = Instant::now()
        .checked_add(Duration::from_secs(30))
        .ok_or(IndexError::ResourceLimited)?;
    Ok(WorkBudget::new(
        WorkLimits {
            reads: 1_000_000,
            writes: 0,
            bytes: 256 * 1024 * 1024,
            mutations: 0,
        },
        deadline,
    ))
}

fn funded_repo_budget(ceiling: u64) -> Result<(WorkBudget, Arc<TokenMemory>), IndexError> {
    let memory = Arc::new(TokenMemory {
        ceiling,
        ..TokenMemory::default()
    });
    let mut work = repo_budget()?;
    work.bind_memory_scope(Some(quanta_index_core::index::MemoryScope::new(Arc::new(
        BatchOutputMemoryScope(Arc::clone(&memory)),
    ))));
    Ok((work, memory))
}

fn set_source_language(
    fixture: &mut VisitorFixture,
    source: ObjectRef,
    language: &str,
) -> Result<(), IndexError> {
    let stored = fixture
        .objects
        .stored
        .get(&source)
        .ok_or(IndexError::ResourceLimited)?;
    let mut record: SourceRecord = decode(&stored.payload)?;
    record.language = Some(
        quanta_index_contract::lex::LanguageCode::new(language)
            .map_err(|error| IndexError::InvalidInput(error.into()))?,
    );
    fixture
        .objects
        .add(source, encode(&record)?, vec![record.bytes])?;
    Ok(())
}

#[test]
fn repo_file_language_matches_same_file_authenticated_metadata_without_extension_inference()
-> Result<(), IndexError> {
    let (mut fixture, _) = repo_fixture()?;
    let body = fixture.source_ref;
    set_source_language(&mut fixture, body, "rust")?;
    // The authenticated language deliberately disagrees with the .rs suffix.
    set_source_language(&mut fixture, reference(92), "python")?;
    let result = search(
        &fixture,
        "one AND repo:has.file(path:src/lib.rs, lang:PyThOn, content:needle) case:yes",
        1,
    )?;
    assert_eq!(result.matched, 1);
    assert_eq!(result.hits[0].owner, fixture.owner);
    assert_eq!(
        search(
            &fixture,
            "one AND repo:has.file(path:src/lib.rs, lang:python, lang:rust) case:yes",
            1
        )?
        .matched,
        0
    );
    assert_eq!(
        search(
            &fixture,
            "one AND repo:has.file(path:src/lib.rs, lang:rust, content:needle) case:yes",
            1
        )?
        .matched,
        0
    );
    assert_eq!(
        search(
            &fixture,
            "one AND repo:has.file(path:body/a.rs, lang:rust, content:needle) case:yes",
            1
        )?
        .matched,
        0
    );
    Ok(())
}

#[test]
fn repo_file_language_preserves_boolean_gates_and_refunds_funded_memory() -> Result<(), IndexError>
{
    let (mut fixture, other) = repo_fixture()?;
    let body = fixture.source_ref;
    set_source_language(&mut fixture, body, "rust")?;
    set_source_language(&mut fixture, reference(71), "typescript")?;
    set_source_language(&mut fixture, reference(92), "python")?;
    let (mut work, memory) = funded_repo_budget(64 * 1024 * 1024)?;
    let result = search_with_budget(
        &fixture,
        "one AND repo:has.file(lang:python) case:yes",
        1,
        &mut work,
    )?;
    assert_eq!(result.matched, 1);
    assert_eq!(result.hits[0].owner, fixture.owner);
    drop(result);
    assert_eq!(memory.live.load(Ordering::Relaxed), 0);
    let complement = search(
        &fixture,
        "one AND NOT repo:has.file(lang:python) case:yes",
        1,
    )?;
    assert_eq!(complement.matched, 1);
    assert_eq!(complement.hits[0].owner, other);
    assert_eq!(
        search(&fixture, "one OR repo:has.file(lang:python) case:yes", 1)?.matched,
        2
    );
    let (mut denied, memory) = funded_repo_budget(0)?;
    assert!(matches!(
        search_with_budget(
            &fixture,
            "one AND repo:has.file(lang:python) case:yes",
            1,
            &mut denied
        ),
        Err(IndexError::ResourceLimited)
    ));
    assert_eq!(memory.live.load(Ordering::Relaxed), 0);
    Ok(())
}

#[test]
fn repo_file_language_refuses_unknown_metadata_instead_of_a_false_empty_result()
-> Result<(), IndexError> {
    let (fixture, _) = repo_fixture()?;
    for input in [
        "one AND repo:has.file(path:src/lib.rs, lang:rust) case:yes",
        "one AND NOT repo:has.file(path:src/lib.rs, lang:rust) case:yes",
    ] {
        let (mut work, memory) = funded_repo_budget(64 * 1024 * 1024)?;
        assert!(matches!(search_with_budget(&fixture, input, 1, &mut work),
            Err(IndexError::InvalidInput(message)) if message.contains("authenticated language")));
        assert_eq!(memory.live.load(Ordering::Relaxed), 0);
    }
    assert_eq!(
        search(
            &fixture,
            "one AND repo:has.file(path:missing.rs, lang:rust) case:yes",
            1
        )?
        .matched,
        0
    );
    Ok(())
}

#[test]
fn repo_predicate_absence_never_requests_zero_byte_memory_grant() -> Result<(), IndexError> {
    let (fixture, _) = two_owner_phrase_fixture()?;
    let query = parse_native_content_query("one case:yes")
        .map_err(|error| IndexError::InvalidInput(error.to_string()))?;
    let plan = crate::planner::LexicalPlanner::plan(&query)
        .map_err(|error| IndexError::InvalidInput(error.to_string()))?;
    let (mut work, memory) = funded_batch_budget(64 * 1024 * 1024)?;
    let result = NativeTextIndex::new(fixture.recipe).search_content(
        &fixture.member,
        &plan,
        &quanta_index_contract::QueryConstraintSetV1::unconstrained(),
        2,
        crate::native::text_query::Bm25Policy { k1: 1.2, b: 0.75 },
        TextReadContext {
            ticket: &fixture.ticket,
            objects: &fixture.objects,
            maps: &fixture.maps,
            budget: &mut work,
        },
    )?;
    assert_eq!(result.matched, 2);
    drop(result);
    assert_eq!(memory.live.load(Ordering::Relaxed), 0);
    Ok(())
}

#[test]
fn repo_file_witness_gates_other_file_in_only_its_repository_before_top_k() -> Result<(), IndexError>
{
    let (mut fixture, other) = repo_fixture()?;
    let baseline = search(&fixture, "one case:yes", 2)?;
    assert_eq!(baseline.matched, 2);
    assert!(baseline.hits.iter().any(|hit| hit.owner == fixture.owner));
    assert!(baseline.hits.iter().any(|hit| hit.owner == other));

    let ungated_top = search(&fixture, "two case:yes", 1)?;
    assert_eq!(ungated_top.matched, 2);
    assert_eq!(ungated_top.hits[0].owner, other);
    let gated = search(
        &fixture,
        "two AND repo:has.file(path:src/lib.rs) case:yes",
        1,
    )?;
    assert_eq!(gated.matched, 1);
    assert_eq!(gated.hits.len(), 1);
    assert_eq!(gated.hits[0].owner, fixture.owner);

    fixture.objects.counted_body = Some(reference(91));
    let gated = search(
        &fixture,
        concat!(
            "two AND repo:has.file(path:src/lib.rs, content:needle) ",
            "AND NOT repo:has.file(path:src/lib.rs, content:missing) case:yes",
        ),
        1,
    )?;
    assert_eq!(gated.matched, 1);
    assert_eq!(gated.hits.len(), 1);
    assert_eq!(gated.hits[0].owner, fixture.owner);
    assert_eq!(fixture.objects.body_reads.load(Ordering::Relaxed), 1);
    Ok(())
}

#[test]
fn repo_file_regex_name_and_content_match_the_same_published_file() -> Result<(), IndexError> {
    let (fixture, _) = repo_fixture()?;
    let matched = search(
        &fixture,
        r"one AND repo:has.file(path:src/.*, name:lib\.rs, content:needle) case:yes",
        1,
    )?;
    assert_eq!(matched.matched, 1);
    assert_eq!(matched.hits[0].owner, fixture.owner);
    let wrong_file = search(
        &fixture,
        r"one AND repo:has.file(path:body/a\.rs, content:needle) case:yes",
        1,
    )?;
    assert_eq!(wrong_file.matched, 0);
    // Tantivy RegexQuery matches the indexed field as a whole. A substring
    // verify on the Native path/name would silently expand this scope.
    assert_eq!(
        search(&fixture, "one AND repo:has.file(path:lib) case:yes", 1)?.matched,
        0
    );
    assert_eq!(
        search(&fixture, "one AND repo:has.file(name:lib) case:yes", 1)?.matched,
        0
    );
    Ok(())
}

#[test]
fn repo_file_content_uses_shared_nfc_and_query_case_for_keyword_and_regex() -> Result<(), IndexError>
{
    let (mut fixture, _) = repo_fixture()?;
    let body = "cafe\u{301} NEEDLE";
    fixture
        .objects
        .add(reference(91), body.as_bytes().to_vec(), Vec::new())?;
    let source = reference(92);
    let stored = fixture
        .objects
        .stored
        .get(&source)
        .ok_or(IndexError::ResourceLimited)?;
    let mut record: SourceRecord = decode(&stored.payload)?;
    record.byte_len = u64::try_from(body.len()).map_err(|_| IndexError::ResourceLimited)?;
    fixture
        .objects
        .add(source, encode(&record)?, vec![record.bytes])?;

    assert_eq!(
        search(&fixture, "repo:has.file(content:café) case:no", 1)?.matched,
        1
    );
    assert_eq!(
        search(&fixture, "repo:has.file(content:/café/) case:no", 1)?.matched,
        1
    );
    assert_eq!(
        search(&fixture, "repo:has.file(content:needle) case:yes", 1)?.matched,
        0
    );
    Ok(())
}

#[test]
fn repo_file_empty_utf8_body_is_a_valid_nonmatch_for_content_regex() -> Result<(), IndexError> {
    let (mut fixture, _) = repo_fixture()?;
    fixture.objects.add(reference(91), Vec::new(), Vec::new())?;
    let source = reference(92);
    let stored = fixture
        .objects
        .stored
        .get(&source)
        .ok_or(IndexError::ResourceLimited)?;
    let mut witness: SourceRecord = decode(&stored.payload)?;
    witness.byte_len = 0;
    fixture
        .objects
        .add(source, encode(&witness)?, vec![witness.bytes])?;
    let input = "one AND repo:has.file(path:src/lib.rs, content:/needle/) case:yes";
    let parsed = parse_native_content_query(input)
        .map_err(|error| IndexError::InvalidInput(error.to_string()))?;
    let _plan = crate::planner::LexicalPlanner::plan(&parsed)
        .map_err(|error| IndexError::InvalidInput(error.to_string()))?;
    let (mut work, memory) = funded_repo_budget(64 * 1024 * 1024)?;
    let result = search_with_budget(&fixture, input, 1, &mut work)?;
    assert_eq!(result.matched, 0);
    assert!(result.hits.is_empty());
    drop(result);
    assert_eq!(memory.live.load(Ordering::Relaxed), 0);
    Ok(())
}

#[test]
fn repo_file_scope_preserves_leading_flags_and_full_alternative_match() -> Result<(), IndexError> {
    let (mut fixture, _) = repo_fixture()?;
    assert_eq!(
        search(
            &fixture,
            r"one AND repo:has.file(name:(?i)LIB\.RS) case:yes",
            1
        )?
        .matched,
        1
    );
    assert_eq!(
        search(
            &fixture,
            r"one AND repo:has.file(path:(?i)SRC/LIB\.RS) case:yes",
            1
        )?
        .matched,
        1
    );

    let source = reference(92);
    let stored = fixture
        .objects
        .stored
        .get(&source)
        .ok_or(IndexError::ResourceLimited)?;
    let mut witness: SourceRecord = decode(&stored.payload)?;
    witness.path = "src/aa".into();
    fixture
        .objects
        .add(source, encode(&witness)?, vec![witness.bytes])?;
    let paths = MapRoot(Some(reference(80)));
    let rows = fixture
        .maps
        .roots
        .get_mut(&reference(80))
        .ok_or(IndexError::ResourceLimited)?;
    let previous = rows
        .remove(b"path\0src/lib.rs".as_slice())
        .ok_or(IndexError::ResourceLimited)?;
    fixture
        .maps
        .add(paths, b"path\0src/aa".to_vec(), previous)?;
    assert_eq!(
        search(&fixture, "one AND repo:has.file(name:a|aa) case:yes", 1)?.matched,
        1
    );
    Ok(())
}

#[test]
fn repo_file_path_witness_keeps_excluded_source_but_content_requires_text_admission()
-> Result<(), IndexError> {
    let (mut fixture, _) = repo_fixture()?;
    let source = reference(92);
    let stored = fixture
        .objects
        .stored
        .get(&source)
        .ok_or(IndexError::ResourceLimited)?;
    let mut witness: SourceRecord = decode(&stored.payload)?;
    witness.text = SourceTextAdmission::Excluded;
    fixture
        .objects
        .add(source, encode(&witness)?, vec![witness.bytes])?;
    assert_eq!(
        search(
            &fixture,
            "one AND repo:has.file(path:src/lib.rs) case:yes",
            1
        )?
        .matched,
        1
    );
    assert_eq!(
        search(
            &fixture,
            "one AND repo:has.file(path:src/lib.rs, content:needle) case:yes",
            1
        )?
        .matched,
        0
    );
    Ok(())
}

#[test]
fn repo_file_gate_preserves_or_not_and_counts_before_top_k() -> Result<(), IndexError> {
    let (fixture, other) = repo_fixture()?;
    let complement = search(
        &fixture,
        "one AND NOT repo:has.file(path:src/lib.rs) case:yes",
        1,
    )?;
    assert_eq!(complement.matched, 1);
    assert_eq!(complement.hits[0].owner, other);
    let disjunction = search(
        &fixture,
        "one OR repo:has.file(path:src/lib.rs) case:yes",
        1,
    )?;
    assert_eq!(disjunction.matched, 2);
    assert_eq!(disjunction.hits.len(), 1);
    Ok(())
}

#[test]
fn repo_file_witness_rejects_wrong_repository_and_path_binding() -> Result<(), IndexError> {
    let (mut fixture, _) = repo_fixture()?;
    let source = reference(92);
    let stored = fixture
        .objects
        .stored
        .get(&source)
        .ok_or(IndexError::ResourceLimited)?;
    let original: SourceRecord = decode(&stored.payload)?;
    let mut wrong_repo = original.clone();
    wrong_repo.source_repo_id = Some(repo_id("corp-b")?);
    fixture
        .objects
        .add(source, encode(&wrong_repo)?, vec![wrong_repo.bytes])?;
    let query = "one AND repo:has.file(path:src/lib.rs) case:yes";
    assert!(matches!(
        search(&fixture, query, 1),
        Err(IndexError::CorruptObject(_))
    ));

    let mut wrong_path = original;
    wrong_path.path = "src/other.rs".into();
    fixture
        .objects
        .add(source, encode(&wrong_path)?, vec![wrong_path.bytes])?;
    assert!(matches!(
        search(&fixture, query, 1),
        Err(IndexError::CorruptObject(_))
    ));
    Ok(())
}

#[test]
fn repo_file_refuses_missing_repository_identity_in_old_cut() -> Result<(), IndexError> {
    let (mut fixture, other) = two_owner_phrase_fixture()?;
    seed_phrase_source_paths(&mut fixture, other)?;
    let input = "one AND repo:has.file(path:src/lib.rs) case:yes";
    let query = parse_native_content_query(input)
        .map_err(|error| IndexError::InvalidInput(error.to_string()))?;
    let _plan = crate::planner::LexicalPlanner::plan(&query)
        .map_err(|error| IndexError::InvalidInput(error.to_string()))?;
    assert!(matches!(
        search(&fixture, input, 1),
        Err(IndexError::InvalidInput(message)) if message.contains("repository")
    ));
    Ok(())
}

#[test]
fn repo_file_refuses_overlay_without_authenticated_repository_identity() -> Result<(), IndexError> {
    use crate::native::text_overlay::TextOverlayInput;
    use crate::native::text_query::{Bm25Policy, TextContentExecution, TextOverlaySource};

    let (fixture, _) = repo_fixture()?;
    let index = NativeTextIndex::new(fixture.recipe);
    let input = [TextOverlayInput {
        owner: fixture.owner,
        revision: 7,
        text: Some("one"),
    }];
    let mut preparation = budget()?;
    let corpus = index.prepare_overlay_corpus(
        &fixture.member,
        &input,
        &mut TextReadContext {
            ticket: &fixture.ticket,
            objects: &fixture.objects,
            maps: &fixture.maps,
            budget: &mut preparation,
        },
    )?;
    let sources = [TextOverlaySource {
        owner: fixture.owner,
        revision: 7,
        path: "body/a.rs",
        body: "one",
        repository: None,
        language: None,
    }];
    let query = parse_native_content_query("one AND repo:has.file(path:src/lib.rs) case:yes")
        .map_err(|error| IndexError::InvalidInput(error.to_string()))?;
    let plan = crate::planner::LexicalPlanner::plan(&query)
        .map_err(|error| IndexError::InvalidInput(error.to_string()))?;
    let mut work = budget()?;
    assert!(matches!(
        index.search_content_with_overlay(
            &fixture.member,
            &plan,
            &quanta_index_contract::QueryConstraintSetV1::unconstrained(),
            TextContentExecution {
                top_k: 1,
                policy: Bm25Policy { k1: 1.2, b: 0.75 },
                rank_after: None,
            },
            Some((&corpus, &sources)),
            TextReadContext {
                ticket: &fixture.ticket,
                objects: &fixture.objects,
                maps: &fixture.maps,
                budget: &mut work,
            },
        ),
        Err(IndexError::InvalidInput(_))
    ));
    Ok(())
}

#[test]
fn repo_file_selected_witness_obeys_work_and_refunds_source_memory() -> Result<(), IndexError> {
    let (fixture, _) = repo_fixture()?;
    let mut observed = 0usize;
    let (mut admitted, admitted_memory) = funded_batch_budget(1_000_000)?;
    quanta_index_core::index::visit_repository_path_sources(
        reference(83),
        "src/lib.rs",
        fixture.ticket.view.source.owners,
        &fixture.maps,
        &fixture.objects,
        &mut admitted,
        &mut |_owner, _source, record, _budget| {
            assert_eq!(record.source_repo_id.as_ref(), Some(&repo_id("corp-a")?));
            observed += 1;
            Ok(())
        },
    )?;
    assert_eq!(observed, 1);
    assert!(admitted.usage().reads > 0);
    assert_eq!(admitted_memory.live.load(Ordering::Relaxed), 0);

    let (mut denied, denied_memory) = funded_batch_budget(0)?;
    assert!(matches!(
        quanta_index_core::index::visit_repository_path_sources(
            reference(83),
            "src/lib.rs",
            fixture.ticket.view.source.owners,
            &fixture.maps,
            &fixture.objects,
            &mut denied,
            &mut |_owner, _source, _record, _budget| Ok(()),
        ),
        Err(IndexError::ResourceLimited)
    ));
    assert_eq!(denied_memory.live.load(Ordering::Relaxed), 0);
    Ok(())
}

/// A page answered from a captured order equals the re-ranked page, including
/// each hit's representative `CodeSearch` witness.
#[test]
fn cached_order_pages_equal_ranked_pages_with_their_witness() -> Result<(), IndexError> {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering as AtomicOrdering},
    };

    use crate::native::{
        Bm25Policy, NativeTextReader, PlannedTextRead, TextRankOrder, TextRankOrderLookup,
        TextReadResult,
    };
    use quanta_index_contract::{
        LqCase, LqExpr, LqFilter, LqLeaf, LqPredicateArg, LqQuery, LqSelect, LqSpan,
    };
    use quanta_index_core::index::{IndexQueryPort, QueryReadContext, effort::ResourceNeed};

    #[derive(Debug)]
    struct ObservedLookup {
        calls: Arc<AtomicUsize>,
        order: Arc<TextRankOrder>,
    }

    impl TextRankOrderLookup for ObservedLookup {
        fn lookup(&self, _work: &WorkBudget) -> Result<Option<Arc<TextRankOrder>>, IndexError> {
            self.calls.fetch_add(1, AtomicOrdering::Relaxed);
            Ok(Some(Arc::clone(&self.order)))
        }
    }

    let (fixture, _other) = path_projected_fixture()?;
    let leaf = |name: &str| {
        LqExpr::Leaf(LqLeaf::Predicate {
            name: name.into(),
            args: vec![LqPredicateArg::RawString("one".into())],
        })
    };
    let mut query = LqQuery::empty(LqSpan::synthetic(0));
    query.expr = LqExpr::Any(vec![leaf("file.contains"), leaf("path.contains")]);
    query.options.case = Some(LqCase::Sensitive);
    query.filters.push(LqFilter::Select {
        dim: LqSelect::Path,
    });
    let plan = || {
        crate::planner::LexicalPlanner::plan(&query)
            .map_err(|error| IndexError::InvalidInput(error.to_string()))
    };
    let reader = NativeTextReader::new(
        fixture.recipe,
        Bm25Policy { k1: 1.2, b: 0.75 },
        ResourceNeed {
            cpu_units: 1,
            io_bytes: 64 * 1024,
            memory_bytes: 4 * 1024 * 1024,
            provider_units: 0,
        },
    )?;
    let instance = context(fixture.recipe, fixture.ticket.view.source.owners).instance;
    let read = |request: PlannedTextRead| -> Result<TextReadResult, IndexError> {
        let mut budget = budget()?;
        Ok(reader
            .query(
                &request,
                &mut QueryReadContext {
                    ticket: &fixture.ticket,
                    instance: &instance,
                    objects: &fixture.objects,
                    maps: &fixture.maps,
                    budget: &mut budget,
                },
            )?
            .into_result())
    };
    let constraints = quanta_index_contract::QueryConstraintSetV1::unconstrained();
    let new =
        |top_k| PlannedTextRead::new(plan()?, top_k, &constraints, |_bytes, _lifetime| Ok(None));
    let mut first = read(new(1)?.with_order_capture())?;
    let order = std::sync::Arc::new(
        first
            .take_order()
            .ok_or_else(|| IndexError::BackendViolation("no order captured".into()))?,
    );
    check_eq!(first.matched, 2);
    check_eq!(
        u64::try_from(order.len()).map_err(|_e| IndexError::ResourceLimited)?,
        2
    );
    check!(
        order
            .entries()
            .iter()
            .all(|entry| entry.code_search.is_some())
    );
    check!(first.hits.iter().all(|hit| hit.code_search.is_some()));
    // The first page itself, from the order.
    let cached_first = read(new(1)?.with_cached_order(std::sync::Arc::clone(&order)))?;
    check_eq!(cached_first, first);
    check_eq!(
        cached_first.hits.first().map(|hit| hit.code_search),
        first.hits.first().map(|hit| hit.code_search)
    );
    let foreign_repository = RepoId::new("outside-cache-repository")
        .map_err(|error| IndexError::InvalidInput(error.to_string()))?;
    let scoped = || new(1)?.with_repository_scope(&foreign_repository, |_, _| Ok(None));
    let other_path = exact_path_constraint("not-in-cached-order.rs")?;
    let exact = PlannedTextRead::new(plan()?, 1, &other_path, |_, _| Ok(None))?;
    for request in [scoped()?, exact] {
        check!(matches!(
            read(request.with_cached_order(Arc::clone(&order))),
            Err(IndexError::InvalidInput(message))
                if message == "cached text order source differs from the requested repository or path"
        ));
    }
    // The second page: re-ranked after the anchor, and from the order.
    let anchor = first
        .hits
        .first()
        .and_then(|hit| {
            hit.path_group_repository_v1()
                .map(|repository| (hit.score, repository.clone(), hit.path.clone()))
        })
        .ok_or_else(|| IndexError::BackendViolation("first page has no anchor".into()))?;
    let foreign_artifact = ObjectRef(Digest([0x6b; 32]));
    check!(foreign_artifact != first.artifact);
    let calls = Arc::new(AtomicUsize::new(0));
    let lookup = || {
        Box::new(ObservedLookup {
            calls: Arc::clone(&calls),
            order: Arc::clone(&order),
        })
    };
    check!(matches!(
        read(new(1)?
            .with_path_rank_after_v1(foreign_artifact, anchor.clone(), None)
            .with_continuation_order_lookup(lookup())),
        Err(IndexError::InvalidInput(message)) if message == "path page artifact differs"
    ));
    check_eq!(calls.load(AtomicOrdering::Relaxed), 0);
    let ranked = read(new(1)?.with_path_rank_after_v1(first.artifact, anchor.clone(), None))?;
    let cached = read(
        new(1)?
            .with_path_rank_after_v1(first.artifact, anchor.clone(), None)
            .with_continuation_order_lookup(lookup()),
    )?;
    check_eq!(calls.load(AtomicOrdering::Relaxed), 1);
    check_eq!(cached, ranked);
    let (score, _, path) = anchor;
    let foreign_anchor = (score, foreign_repository.clone(), path);
    check!(matches!(
        read(scoped()?
            .with_path_rank_after_v1(first.artifact, foreign_anchor, None)
            .with_continuation_order_lookup(lookup())),
        Err(IndexError::InvalidInput(message))
            if message == "cached text order source differs from the requested repository or path"
    ));
    check_eq!(calls.load(AtomicOrdering::Relaxed), 2);
    check_eq!(cached.remaining, 1);
    check_eq!(
        cached
            .hits
            .iter()
            .map(|hit| hit.code_search)
            .collect::<Vec<_>>(),
        ranked
            .hits
            .iter()
            .map(|hit| hit.code_search)
            .collect::<Vec<_>>()
    );
    Ok(())
}
