//! The public SDK `.text()` builder on a Native connection.
//!
//! Every step drives the same builder calls as
//! `legacy_sdk_code_search_frontdoor.rs`. Native addresses a repository
//! revision through its sealed protected Source head instead of a manifest
//! generation, so the response generation names that head's view sequence.
//! Expected file sets are from `CORPUS`. The public syntax goldens were
//! cross-checked with `rg --json --no-config --sort path`, explicit case
//! flags, and an independent check of the fixture paths. The file id is the
//! fixed published hash.

use super::*;
use quanta_index_contract::index::{
    NativeProtectedSourceHeadV1, NativeProtectedSourceRoutesV1, ViewRef,
    native_protected_view_marker_bytes_v1,
};
use quanta_index_contract::lex::{LanguageCode, LexicalErrorCode};
use quanta_index_contract::native_protocol::{
    NativeImmutableObjectChildrenV1, NativeImmutableObjectPayloadV1, NativeProtectedTextReadScopeV1,
    NativeReadSessionReply,
};
use quanta_index_contract::{
    GenerationPin, ManifestGeneration, RepoId, RevisionId, SearchPlaneErrorCodeV2, TextRankUnit,
};
use quanta_index_sdk::{ClientQueryRpcKindV1, ConnectOptions, QuantaIndex, SdkError};
use quanta_index_searchd_runtime::native::{NativeRetainedReadWork, NativeRetentionObservation};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(all(target_os = "linux", feature = "native-test-fixtures"))]
#[path = "code_search_frontdoor/metadata_observer.rs"]
mod metadata_observer;

const REPO: &str = "repo-e2e";
const REVISION: &str = "rev-e2e";
/// `file:` + SHA-256 of the code-search domain and framed `repo-e2e`/`src/lib.rs`.
const LIB_FILE_ID: &str = "file:b62f08ecdde0f0a5645834653f99ee579f13f7e4d8f2744aabb5fc4634ad2ed5";

/// The Legacy fixture's Sources plus language and query syntax witnesses.
const CORPUS: [(&str, &str, &str); 7] = [
    ("src/lib.rs", "rust", "todo!()\nfn main() {}\n"),
    ("src/alpha.rs", "rust", "sphinx of quartz\n"),
    ("src/beta.rs", "rust", "sphinx riddles\n"),
    ("docs/readme.md", "markdown", "quartz notes\n"),
    ("src/context.rs", "rust", "struct WithContext;\n"),
    ("src/lower.rs", "rust", "let context = load();\n"),
    ("src/paths.rs", "rust", "use foo::bar;\nfoo::bar::go();\n"),
];

fn source_scope() -> WorkspaceKey {
    WorkspaceKey {
        slot: SlotId([41; 16]),
        ..workspace()
    }
}

fn fixture_scope(view: ViewRef, revision: &str) -> TestResult<NativeProtectedTextReadScopeV1> {
    Ok(NativeProtectedTextReadScopeV1 {
        view,
        repository: RepoId::new(REPO)?,
        revision: RevisionId::new(revision)?,
    })
}

#[derive(Default)]
struct RankedObservationFixture {
    mixed_repositories: bool,
    additional_revision: Option<(&'static str, &'static str, String)>,
}

struct RetireSelectionOnAuthorize(SqliteCatalog);

impl quanta_index_searchd_runtime::native::NativeProtectedTextAuthorityV1
    for RetireSelectionOnAuthorize
{
    fn authorize(
        &self,
        uid: u32,
        scope: &NativeProtectedTextReadScopeV1,
        selected: &quanta_index_contract::index::CatalogView,
        work: &mut WorkBudget,
    ) -> Result<
        (
            quanta_index_contract::source_observation_manifest_v1::VerifiedSourceObservationManifestV1,
            quanta_index_core::index::MemoryLease,
        ),
        quanta_index_core::index::IndexError,
    >{
        let original =
            quanta_index_searchd_runtime::native::NativeProtectedTextAuthorityV1::authorize(
                &RankedObservationFixture::default(),
                uid,
                scope,
                selected,
                work,
            )?;
        self.0.clear_native_boot_manifest(work)?;
        Ok(original)
    }
}

impl quanta_index_searchd_runtime::native::NativeProtectedTextAuthorityV1
    for RankedObservationFixture
{
    fn authorize(
        &self,
        uid: u32,
        scope: &NativeProtectedTextReadScopeV1,
        selected: &quanta_index_contract::index::CatalogView,
        work: &mut WorkBudget,
    ) -> Result<(
        quanta_index_contract::source_observation_manifest_v1::VerifiedSourceObservationManifestV1,
        quanta_index_core::index::MemoryLease,
    ), quanta_index_core::index::IndexError>{
        use quanta_index_contract::source_observation_manifest_v1::{
            SourceObservationBindingV1, SourceObservationExpectedV1, SourceObservationIncludedV1,
            SourceObservationManifestV1,
        };
        use quanta_index_core::index::{IndexError, MemoryLifetime};
        use sha2::{Digest as _, Sha256};

        if uid != rustix::process::geteuid().as_raw()
            || scope.repository.as_str() != REPO
            || scope.view != selected.identity
        {
            return Err(IndexError::SnapshotUnavailable);
        }
        let memory = work
            .reserve_memory(64 * 1024, MemoryLifetime::Temporary)?
            .ok_or(IndexError::ResourceLimited)?;
        let cut = selected
            .source
            .input_context_digest()
            .map_err(|_| IndexError::DigestConflict)?
            .0;
        let additional = if scope.revision.as_str() == REVISION {
            None
        } else {
            let (_, path, body) = self
                .additional_revision
                .as_ref()
                .filter(|(revision, _, _)| *revision == scope.revision.as_str())
                .ok_or(IndexError::SnapshotUnavailable)?;
            Some((*path, "rust", body.as_str()))
        };
        let mixed = self
            .mixed_repositories
            .then_some(("body/shared.rs", "rust", "two"));
        let mut included = CORPUS
            .into_iter()
            .chain(mixed)
            .chain(additional)
            .map(|(path, language, body)| {
                Ok(SourceObservationIncludedV1 {
                    path: path.into(),
                    language: language.into(),
                    byte_len: u64::try_from(body.len())
                        .map_err(|_width| IndexError::ResourceLimited)?,
                    sha256: Sha256::digest(body.as_bytes()).into(),
                })
            })
            .collect::<Result<Vec<_>, IndexError>>()?;
        included.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        let manifest = SourceObservationManifestV1::seal_v1(
            SourceObservationBindingV1 {
                repository: REPO.into(),
                revision: scope.revision.as_str().into(),
                source_cut: cut,
                git_head: None,
                git_index: None,
                policy: [31; 32],
                applied_ignore: [32; 32],
            },
            included,
            Vec::new(),
        )
        .map_err(|_| IndexError::DigestConflict)?;
        let wire = manifest
            .encode_v1()
            .map_err(|_| IndexError::DigestConflict)?;
        let observation = SourceObservationManifestV1::reopen_v1(
            &wire,
            SourceObservationExpectedV1 {
                digest: manifest.digest_v1(),
                repository: REPO,
                revision: scope.revision.as_str(),
                source_cut: cut,
                policy: [31; 32],
            },
        )
        .map_err(|_| IndexError::DigestConflict)?;
        Ok((observation, memory))
    }
}

fn in_source_scope(sequence: u64) -> OperationKey {
    let mut key = operation(sequence);
    key.workspace = source_scope();
    key
}

/// Publish the corpus as one repository revision in its own workspace.
/// One published file: its path and the Native Source identity Q reports.
type PublishedFile = (&'static str, quanta_index_contract::NativeSourceIdentity);

fn publish_source_revision<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    mixed_repositories: bool,
) -> TestResult<(
    OperationKey,
    quanta_index_contract::index::ViewRef,
    Vec<PublishedFile>,
)> {
    let NativeIndexResponse::Created(genesis) = client.request(
        NativeIndexRequest::CreateWorkspace {
            workspace: source_scope(),
            epoch: 1,
        },
        &budget(),
    )?
    else {
        return Err("Source revision workspace was not created".into());
    };
    let profile_key = in_source_scope(1);
    let profile_ingress = client.begin_input(profile_key, &budget())?;
    let profile = client.stage_profile(
        profile_ingress,
        IndexProfile {
            instances: vec![native_text_spec()],
        },
        &budget(),
    )?;
    let configured = published(&client.submit(
        UpdateRequest {
            operation: profile_key,
            expected_view: genesis,
            kind: UpdateKind::Reconfigure { profile },
        },
        &budget(),
    )?)?;
    let source_key = in_source_scope(2);
    let ingress = client.begin_input(source_key, &budget())?;
    let mut mutations = Vec::new();
    let mut files = Vec::new();
    for (stable_id, (path, language, text)) in (1_u8..).zip(CORPUS) {
        let NativeIndexResponse::StagedSources(staged) = client.request(
            NativeIndexRequest::StageRepositorySources {
                ingress,
                repository: RepoId::new(REPO)?,
                inputs: vec![SourceInput {
                    path: path.into(),
                    bytes: text.as_bytes().to_vec(),
                    text: SourceTextAdmission::Utf8 {
                        policy: Digest([31; 32]),
                    },
                    language: Some(LanguageCode::new(language)?),
                }],
            },
            &budget(),
        )?
        else {
            return Err("Source revision input was not staged".into());
        };
        let [source] = staged.as_slice() else {
            return Err("one Source input must stage one Source".into());
        };
        let owner = OwnerKey {
            producer: ingress.operation.producer,
            stable_id: StableOwnerId([stable_id; 16]),
        };
        mutations.push(OwnerMutation {
            owner,
            expected: None,
            next: Some(*source),
        });
        files.push((
            path,
            quanta_index_contract::NativeSourceIdentity {
                owner,
                source: *source,
            },
        ));
    }
    if mixed_repositories {
        // The same relative path is legal in two authenticated repositories.
        // The foreign file wins an unscoped top-1 for `two`.
        for (stable_id, repository, body) in [
            (8_u8, REPO, "two"),
            (
                9_u8,
                "corp-b",
                "two two two two\nsphinx sphinx sphinx sphinx",
            ),
        ] {
            let NativeIndexResponse::StagedSources(staged) = client.request(
                NativeIndexRequest::StageRepositorySources {
                    ingress,
                    repository: RepoId::new(repository)?,
                    inputs: vec![SourceInput {
                        path: "body/shared.rs".into(),
                        bytes: body.as_bytes().to_vec(),
                        text: SourceTextAdmission::Utf8 {
                            policy: Digest([31; 32]),
                        },
                        language: Some(LanguageCode::new("rust")?),
                    }],
                },
                &budget(),
            )?
            else {
                return Err("mixed repository Source input was not staged".into());
            };
            let [source] = staged.as_slice() else {
                return Err("mixed repository Source input count differs".into());
            };
            mutations.push(OwnerMutation {
                owner: OwnerKey {
                    producer: ingress.operation.producer,
                    stable_id: StableOwnerId([stable_id; 16]),
                },
                expected: None,
                next: Some(*source),
            });
        }
    }
    let request = prepare_text_mutations_in_ingress(client, configured, ingress, mutations)?;
    Ok((
        source_key,
        published(&client.submit(request, &budget())?)?,
        files,
    ))
}

fn stage_object<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    ingress: IngressRef,
    bytes: Vec<u8>,
    children: Vec<ObjectRef>,
) -> TestResult<ObjectRef> {
    let NativeIndexResponse::Staged(reference) = client.request(
        NativeIndexRequest::StageImmutableObject {
            ingress,
            bytes: NativeImmutableObjectPayloadV1::new(bytes)?,
            children: NativeImmutableObjectChildrenV1::new(children)?,
        },
        &budget(),
    )?
    else {
        return Err("protected route object was not staged".into());
    };
    Ok(reference)
}

/// Seal `(REPO, REVISION)` as a protected Source head beside a primary view.
fn seal_protected_head(
    root: &std::path::Path,
    socket: &std::path::Path,
) -> TestResult<(quanta_index_contract::index::ViewRef, Vec<PublishedFile>)> {
    seal_protected_head_with_mixed_sources(root, socket, false, false)
}

struct MatchObservationFixture {
    scope: quanta_index_contract::native_protocol::NativeProtectedTextReadScopeV1,
    cut: [u8; 32],
    digest: [u8; 32],
    wire: Vec<u8>,
    alternate: ([u8; 32], Vec<u8>),
    use_alternate: Arc<AtomicBool>,
    catalog_path: std::path::PathBuf,
    invalidate_stamp: Arc<AtomicBool>,
}

impl quanta_index_searchd_runtime::native::NativeProtectedTextAuthorityV1
    for MatchObservationFixture
{
    fn authorize(
        &self,
        uid: u32,
        scope: &quanta_index_contract::native_protocol::NativeProtectedTextReadScopeV1,
        selected: &quanta_index_contract::index::CatalogView,
        work: &mut WorkBudget,
    ) -> Result<(
        quanta_index_contract::source_observation_manifest_v1::VerifiedSourceObservationManifestV1,
        quanta_index_core::index::MemoryLease,
    ), quanta_index_core::index::IndexError>{
        use quanta_index_contract::source_observation_manifest_v1::{
            SourceObservationExpectedV1, SourceObservationManifestV1,
        };
        use quanta_index_core::index::{IndexError, MemoryLifetime};

        if uid != rustix::process::geteuid().as_raw()
            || scope != &self.scope
            || selected.identity != self.scope.view
        {
            return Err(IndexError::SnapshotUnavailable);
        }
        let memory = work
            .reserve_memory(64 * 1024, MemoryLifetime::Temporary)?
            .ok_or(IndexError::ResourceLimited)?;
        let (digest, wire) = if self.use_alternate.load(Ordering::Acquire) {
            (self.alternate.0, self.alternate.1.as_slice())
        } else {
            (self.digest, self.wire.as_slice())
        };
        let observation = SourceObservationManifestV1::reopen_v1(
            wire,
            SourceObservationExpectedV1 {
                digest,
                repository: REPO,
                revision: REVISION,
                source_cut: self.cut,
                policy: [31; 32],
            },
        )
        .map_err(|_| IndexError::DigestConflict)?;
        if self.invalidate_stamp.swap(false, Ordering::AcqRel) {
            let invalidate = || -> rusqlite::Result<()> {
                let connection = rusqlite::Connection::open(&self.catalog_path)?;
                connection.busy_timeout(Duration::from_secs(2))?;
                let updated = connection.execute(
                    "UPDATE native_capture_format_v1 SET root_nonce=zeroblob(32) WHERE singleton=1",
                    [],
                )?;
                assert_eq!(updated, 1);
                Ok(())
            };
            invalidate().map_err(|error| IndexError::Storage(error.to_string()))?;
        }
        Ok((observation, memory))
    }
}

#[test]
fn protected_matches_refuse_unbound_pages_before_source_reads() -> TestResult {
    use quanta_index_contract::{
        FileId, QueryConstraintSetV1, RepoMapNodeRef,
        native_protocol::{
            NativeGraphDirection, NativeGraphQuery, NativeProtectedTextReadScopeV1,
            NativeTextMatchCase, NativeTextMatchPattern, NativeTextMatchQuery,
            NativeTextMatchesRequest,
        },
        source_observation_manifest_v1::{
            SourceObservationBindingV1, SourceObservationIncludedV1, SourceObservationManifestV1,
        },
    };
    use sha2::{Digest as _, Sha256};

    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let (view, _) = seal_protected_head_with_mixed_sources(root.path(), &socket, true, true)?;
    let service = super::super::read_session_service_configured(
        root.path(),
        &socket,
        Duration::from_secs(60),
        None,
        work_limits(),
        test_reclaim_config(),
        NativeReadSessionConfig {
            text_match_order_memory: 16 * 1024,
            ..NativeReadSessionConfig::default()
        },
        |reader| reader,
    )?;
    let catalog = SqliteCatalog::open(root.path(), Duration::from_secs(2))?;
    let mut work = WorkBudget::with_request(work_limits(), budget());
    let selected = catalog.published_view_metadata(in_source_scope(2), &mut work)?;
    let catalog_path = catalog.path().to_path_buf();
    drop(catalog);
    let cut = selected.source.input_context_digest()?.0;
    let scope = NativeProtectedTextReadScopeV1 {
        view,
        repository: RepoId::new(REPO)?,
        revision: RevisionId::new(REVISION)?,
    };
    let mut rows = CORPUS
        .into_iter()
        .chain([("body/shared.rs", "rust", "two")])
        .filter(|(path, _, _)| *path != "src/paths.rs")
        .map(|(path, language, text)| -> TestResult<_> {
            Ok(SourceObservationIncludedV1 {
                path: path.into(),
                language: language.into(),
                byte_len: u64::try_from(text.len())?,
                sha256: Sha256::digest(text.as_bytes()).into(),
            })
        })
        .collect::<TestResult<Vec<_>>>()?;
    rows.sort_by(|left, right| left.path.cmp(&right.path));
    let binding = SourceObservationBindingV1 {
        repository: REPO.into(),
        revision: REVISION.into(),
        source_cut: cut,
        git_head: None,
        git_index: None,
        policy: [31; 32],
        applied_ignore: [32; 32],
    };
    let manifest = SourceObservationManifestV1::seal_v1(binding.clone(), rows.clone(), Vec::new())?;
    rows.iter_mut()
        .find(|row| row.path == "src/alpha.rs")
        .ok_or("missing fixture Source")?
        .sha256 = Sha256::digest(b"sphinx of silver\n").into();
    let alternate = SourceObservationManifestV1::seal_v1(binding, rows, Vec::new())?;
    let invalidate_stamp = Arc::new(AtomicBool::new(false));
    let use_alternate = Arc::new(AtomicBool::new(false));
    service.configure_protected_text_authority(Arc::new(MatchObservationFixture {
        scope: scope.clone(),
        cut,
        digest: manifest.digest_v1(),
        wire: manifest.encode_v1()?,
        alternate: (alternate.digest_v1(), alternate.encode_v1()?),
        use_alternate: Arc::clone(&use_alternate),
        catalog_path: catalog_path.clone(),
        invalidate_stamp: Arc::clone(&invalidate_stamp),
    }))?;
    let observed = Arc::new(Mutex::new(Vec::<NativeRetainedReadWork>::new()));
    let sink = Arc::clone(&observed);
    service.observe_retained_read_work(Arc::new(move |work| {
        if let Ok(mut rows) = sink.lock() {
            rows.push(work);
        }
    }))?;
    let running = NativeServiceGuard::start(service);
    let checked = (|| -> TestResult {
        let client = NativeUdsClient::new(&socket);
        let connection = rusqlite::Connection::open(&catalog_path)?;
        connection.busy_timeout(Duration::from_secs(2))?;
        let original_nonce: Vec<u8> = connection.query_row(
            "SELECT root_nonce FROM native_capture_format_v1 WHERE singleton=1",
            [],
            |row| row.get(0),
        )?;
        let pins_before = super::super::view_pin_count(root.path(), view.sequence)?;
        invalidate_stamp.store(true, Ordering::Release);
        let refused = client.open_protected_text_read_session_v1(scope.clone(), [70; 32], &budget());
        let restored = connection.execute(
            "UPDATE native_capture_format_v1 SET root_nonce=?1 WHERE singleton=1",
            [original_nonce],
        )?;
        assert_eq!(restored, 1);
        assert!(!invalidate_stamp.load(Ordering::Acquire));
        // The fixture writes a zero boot nonce. The catalog refuses its
        // invalid shape before it can compare two valid selection stamps.
        assert!(
            matches!(&refused, Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::Storage),
            "protected Open after capture stamp mutation: {:?}",
            refused.as_ref().err(),
        );
        assert_eq!(
            super::super::view_pin_count(root.path(), view.sequence)?,
            pins_before
        );
        drop(connection);

        let scoped = scope.repository_revision_digest()?;
        let cleanup_open = |open_key, protected_scope| {
            client.request(
                NativeIndexRequest::ReadSession(NativeReadSessionRequest::ReleaseOpenV1 {
                    selection: ViewSelection::Exact(view),
                    protected_scope,
                    open_key,
                }),
                &budget(),
            )
        };
        let absent = cleanup_open([73; 32], Some(scoped));
        assert!(matches!(absent, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable));
        let late = client.open_protected_text_read_session_v1(scope.clone(), [73; 32], &budget());
        assert!(matches!(late, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable));
        assert_eq!(
            super::super::view_pin_count(root.path(), view.sequence)?,
            pins_before
        );
        let held =
            client.open_protected_text_read_session_v1(scope.clone(), [71; 32], &budget())?;
        let replay =
            client.open_protected_text_read_session_v1(scope.clone(), [71; 32], &budget())?;
        assert_eq!(held, replay);
        let alias = client.open_read_session(ViewSelection::Exact(view), [71; 32], &budget());
        assert!(alias.is_err(), "unscoped Open replayed a protected pin");
        let unscoped_cleanup = cleanup_open([71; 32], None);
        assert!(matches!(unscoped_cleanup, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::Conflict));
        for selection in [
            ViewSelection::Exact(view),
            ViewSelection::Latest {
                workspace: view.workspace,
                epoch: view.epoch,
            },
        ] {
            let refused = client.open_read_session(selection, [72; 32], &budget());
            assert!(matches!(refused, Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::SnapshotUnavailable));
        }
        let mut request = NativeTextMatchesRequest {
            selection: ViewSelection::Exact(view),
            instance: native_text_spec().instance,
            query: NativeTextMatchQuery {
                pattern: NativeTextMatchPattern::Literal("sphinx".into()),
                case: NativeTextMatchCase::Sensitive,
                constraints: QueryConstraintSetV1::unconstrained(),
            },
            after: None,
            limit: 1,
            protected_scope: None,
        };
        let stateless = client.request(NativeIndexRequest::TextMatches(request.clone()), &budget());
        assert!(matches!(stateless, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable));
        let read = |request: &NativeTextMatchesRequest| {
            client.search_protected_text_matches_in_read_session_v1(
                &held, &scope, request, &budget(),
            )
        };
        let send_unchecked = |request: &NativeTextMatchesRequest| {
            client.request(
                NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchTextMatches {
                    session: held.session,
                    request: request.clone(),
                }),
                &budget(),
            )
        };
        assert!(matches!(read(&request), Err(NativeUdsError::Protocol(_))));
        let refused = send_unchecked(&request);
        assert!(matches!(refused, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable));
        request.protected_scope = Some(scoped);
        assert!(matches!(
            client.search_text_matches_in_read_session(&held, &request, &budget()),
            Err(NativeUdsError::Protocol(_))
        ));
        let first = read(&request)?;
        let [row] = first.matches.as_slice() else {
            return Err("expected one first-page match".into());
        };
        assert_eq!(row.path, "src/alpha.rs");
        assert_eq!(row.repository.as_ref(), Some(&scope.repository));
        let anchor = first.next.ok_or("missing protected cursor")?;
        let mut foreign_repo = request.clone();
        foreign_repo.after = Some(quanta_index_contract::native_protocol::NativeTextMatchCursor {
            repository: Some(RepoId::new("another-repository")?),
            ..anchor.clone()
        });
        assert!(matches!(read(&foreign_repo), Err(NativeUdsError::Protocol(_))));
        let mut foreign = request.clone();
        foreign.protected_scope = Some(Digest([0xf1; 32]));
        let digest = foreign.query_digest()?;
        foreign.after = Some(
            quanta_index_contract::native_protocol::NativeTextMatchCursor {
                query: digest,
                ..anchor.clone()
            },
        );
        assert!(matches!(read(&foreign), Err(NativeUdsError::Protocol(_))));
        let refused = send_unchecked(&foreign);
        assert!(matches!(refused, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable));
        request.after = Some(anchor);
        let page = read(&request)?;
        let [row] = page.matches.as_slice() else {
            return Err("expected one continuation match".into());
        };
        assert_eq!(row.path, "src/beta.rs");
        assert!(page.next.is_none());
        let rows = observed
            .lock()
            .map_err(|_| "protected Matches observer poisoned")?;
        let [missing, first_ok, foreign, continued] = rows.as_slice() else {
            return Err("expected four protected Matches observations".into());
        };
        assert!(
            !missing.succeeded && first_ok.succeeded && !foreign.succeeded && continued.succeeded
        );
        assert!(continued.query.reads < first_ok.query.reads);
        for rejected in [missing, foreign] {
            assert_eq!(rejected.query.reads, 0);
            assert_eq!(
                rejected
                    .query_visits
                    .ok_or("missing query visits")?
                    .body_fetches,
                0
            );
        }
        drop(rows);

        let mut outside = request.clone();
        outside.after.as_mut().ok_or("missing fixture cursor")?.path = "src/paths.rs".into();
        let refused = send_unchecked(&outside);
        assert!(matches!(refused, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable));
        outside.after = None;
        outside.query.pattern = NativeTextMatchPattern::Literal("foo".into());
        assert!(read(&outside)?.matches.is_empty());

        let instance = native_text_spec().instance;
        let mut ranked = native_text_request("sphinx", 1);
        ranked.syntax = quanta_index_contract::TextQuerySyntax::CodeSearch;
        let first = client.search_protected_text_path_page_v1(
            &held,
            &scope,
            instance,
            ranked.clone(),
            None,
            &budget(),
        )?;
        assert_eq!(first.ranked.ranking.matched, 2);
        assert_eq!(first.ranked.repositories, [scope.repository.clone()]);
        let anchor = first.after.ok_or("missing protected path cursor")?;

        let foreign_scope = NativeProtectedTextReadScopeV1 {
            revision: RevisionId::new("another-revision")?,
            ..scope.clone()
        }
        .repository_revision_digest()?;
        let foreign_query =
            quanta_index_contract::native_protocol::native_protected_text_path_query_digest_v1(
                instance,
                &ranked,
                foreign_scope,
                &Default::default(),
            )?;
        let foreign = client.request(
            NativeIndexRequest::ReadSession(
                NativeReadSessionRequest::SearchProtectedTextPathPageV1 {
                    session: held.session,
                    instance,
                    query: ranked.clone(),
                    after: Some(
                        quanta_index_contract::native_protocol::NativeTextPathCursorV1 {
                            query: foreign_query,
                            ..anchor.clone()
                        },
                    ),
                    scope: foreign_scope,
                    options: Default::default(),
                },
            ),
            &budget(),
        );
        assert!(matches!(foreign, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable));

        let bypass = client.request(
            NativeIndexRequest::ReadSession(NativeReadSessionRequest::SearchTextPathPageV1 {
                session: held.session,
                instance,
                query: ranked.clone(),
                after: None,
                repository: Some(scope.repository.clone()),
            }),
            &budget(),
        );
        assert!(matches!(bypass, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable));
        let next = client.search_protected_text_path_page_v1(
            &held,
            &scope,
            instance,
            ranked.clone(),
            Some(anchor.clone()),
            &budget(),
        )?;
        assert_eq!(next.remaining, 1);
        assert_eq!(next.ranked.repositories, [scope.repository.clone()]);
        assert!(next.after.is_none());
        let rows = observed
            .lock()
            .map_err(|_| "protected path observer poisoned")?;
        let [.., first, wrong_scope, wrong_route, warm_work] = rows.as_slice() else {
            return Err("expected four protected path observations".into());
        };
        assert!(
            first.succeeded
                && !wrong_scope.succeeded
                && !wrong_route.succeeded
                && warm_work.succeeded
        );
        assert!(first.rank_share.used > 0);
        let warm_visits = warm_work.query_visits.ok_or("missing warm ranked visits")?;
        assert_eq!(warm_visits.posting_calls, 0);
        assert_eq!(warm_visits.body_fetches, 1);
        for rejected in [wrong_scope, wrong_route] {
            assert_eq!(rejected.query.reads, 0);
            assert_eq!(rejected.rank_share.used, first.rank_share.used);
            assert_eq!(
                rejected
                    .query_visits
                    .ok_or("missing ranked visits")?
                    .body_fetches,
                0
            );
        }
        drop(rows);
        let uncached =
            client.open_protected_text_read_session_v1(scope.clone(), [75; 32], &budget())?;
        let rescanned = client.search_protected_text_path_page_v1(
            &uncached,
            &scope,
            instance,
            ranked.clone(),
            Some(anchor.clone()),
            &budget(),
        )?;
        assert_eq!(rescanned.ranked, next.ranked);
        assert_eq!(rescanned.remaining, next.remaining);
        assert_eq!(rescanned.after, next.after);
        assert_eq!(rescanned.code_search, next.code_search);
        let _released = client.release_read_session(&uncached, &budget())?;
        let outside_cursor = NativeIndexRequest::ReadSession(
            NativeReadSessionRequest::SearchProtectedTextPathPageV1 {
                session: held.session,
                instance,
                query: ranked,
                after: Some(quanta_index_contract::native_protocol::NativeTextPathCursorV1 {
                    path: "src/paths.rs".into(),
                    ..anchor
                }),
                scope: scoped,
                options: Default::default(),
            },
        );
        let refused = client.request(outside_cursor, &budget());
        assert!(matches!(refused, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable));
        let mut outside_ranked = native_text_request("foo", 1);
        outside_ranked.syntax = quanta_index_contract::TextQuerySyntax::CodeSearch;
        let outside_page = client.search_protected_text_path_page_v1(
            &held,
            &scope,
            instance,
            outside_ranked.clone(),
            None,
            &budget(),
        )?;
        assert_eq!(outside_page.ranked.ranking.matched, 0);
        assert!(outside_page.after.is_none());
        let outside_unpaged =
            client.search_text_paths_in_read_session(&held, instance, outside_ranked, &budget())?;
        assert_eq!(outside_unpaged.ranked.ranking.matched, 0);
        assert!(outside_unpaged.ranked.repositories.is_empty());
        for (witness, expected) in [("src/paths.rs", 0), ("src/alpha.rs", 1)] {
            let query = native_text_request(
                &format!("select:path two AND repo:has.file(path:{witness})"),
                1,
            );
            let page = client.search_protected_text_path_page_v1(
                &held,
                &scope,
                instance,
                query,
                None,
                &budget(),
            )?;
            assert_eq!(page.ranked.ranking.matched, expected);
        }
        let mut unpaged_query = native_text_request("two", 1);
        unpaged_query.syntax = quanta_index_contract::TextQuerySyntax::CodeSearch;
        let unpaged =
            client.search_text_paths_in_read_session(&held, instance, unpaged_query, &budget())?;
        assert_eq!(unpaged.ranked.ranking.matched, 1);
        assert_eq!(unpaged.ranked.repositories, [scope.repository.clone()]);
        let NativeIndexResponse::ReadSession(NativeReadSessionReply::Released { status, .. }) =
            cleanup_open([71; 32], Some(scoped))?
        else {
            return Err("missing release acknowledgment for the protected Open key".into());
        };
        assert_eq!((status.session, status.view), (held.session, held.view));
        assert_eq!(status.state, NativeReadSessionState::Released);

        let mut sdk = QuantaIndex::connect_protected_text(
            ConnectOptions::from_native_socket(socket.clone(), ViewSelection::Exact(view)),
            scope.clone(),
        )?;
        let first = sdk.lexical().matches(request.query.clone(), 1, None)?;
        assert_eq!(first.matches[0].path, "src/alpha.rs");
        let continuation = first
            .next_cursor
            .as_ref()
            .ok_or("missing SDK protected Matches cursor")?;
        let next = sdk
            .lexical()
            .matches(request.query, 1, Some(continuation))?;
        assert_eq!(next.matches[0].path, "src/beta.rs");
        let ranked = sdk
            .lexical()
            .query()
            .text("sphinx")
            .active(scope.repository.clone(), scope.revision.clone())
            .top_k(1)
            .execute()?;
        assert_eq!(ranked.results.len(), 1);
        let cursor = ranked
            .next_cursor
            .ok_or("missing SDK protected ranked cursor")?;
        let generation = ranked.generation.manifest_generation.get().to_string();
        sdk.close_native_read_sessions()?;

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let exit = quanta_index_searchctl::run(
            [
                "code-search",
                "--socket",
                socket.to_str().ok_or("invalid test socket")?,
                "--protected",
                "--repo",
                REPO,
                "--revision",
                REVISION,
                "--query-text",
                "sphinx",
                "--top-k",
                "1",
                "--generation",
                &generation,
                "--after",
                cursor.as_str(),
                "--output",
                "json",
            ],
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(exit, std::process::ExitCode::SUCCESS, "{stderr:?}");
        let page: quanta_index_contract::TextQueryResponse = serde_json::from_slice(&stdout)?;
        assert_eq!(page.results.len(), 1);
        assert_eq!(page.results[0].repo_id, scope.repository);
        assert!(page.next_cursor.is_none());
        use_alternate.store(true, Ordering::Release);
        let wrong_body =
            client.open_protected_text_read_session_v1(scope.clone(), [74; 32], &budget())?;
        let mut bad_request = outside;
        bad_request.query.pattern = NativeTextMatchPattern::Literal("sphinx".into());
        let refused = client.search_protected_text_matches_in_read_session_v1(
            &wrong_body, &scope, &bad_request, &budget(),
        );
        assert!(matches!(refused, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::DigestConflict));
        let mut altered_ranked = native_text_request("sphinx", 1);
        altered_ranked.syntax = quanta_index_contract::TextQuerySyntax::CodeSearch;
        let refused = client.search_protected_text_path_page_v1(
            &wrong_body,
            &scope,
            instance,
            altered_ranked.clone(),
            None,
            &budget(),
        );
        assert!(matches!(refused, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::DigestConflict));
        let refused = client.search_text_paths_in_read_session(
            &wrong_body,
            instance,
            altered_ranked,
            &budget(),
        );
        assert!(matches!(refused, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::DigestConflict));
        let _released = client.release_read_session(&wrong_body, &budget())?;
        use_alternate.store(false, Ordering::Release);
        // The mixed-repository fixture already published owners 1 through 9.
        let later = publish_later_file(&client, view, 3, 10, "src/gamma.rs", "sphinx again\n")?;
        let before_seal =
            client.open_read_session(ViewSelection::Exact(later), [78; 32], &budget());
        assert!(matches!(before_seal, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable));
        replace_protected_revision(root.path(), &socket, in_source_scope(3), "rev-next")?;
        Ok(())
    })();
    let stopped = running.stop();
    checked?;
    stopped?;

    let resources = super::super::read_session_resources(Duration::from_secs(30));
    let ceiling = resources.execution.interactive;
    let spec = native_text_spec();
    let descriptor = AdapterDescriptor {
        kind: spec.kind,
        schema: spec.schema,
        format: spec.format,
    };
    let mut capabilities = reclaim_capabilities(None)?;
    capabilities
        .semantic
        .register(descriptor, ceiling, CompositeAdmissionProbe)?;
    let service = NativeIndexService::bind_with_retention(
        root.path(),
        &socket,
        work_limits(),
        capabilities,
        &resources,
        Some(test_reclaim_config()),
        None,
    )?;
    let mut graph = QueryAdapterRegistry::new();
    graph.register(descriptor, ceiling, CompositeAdmissionProbe)?;
    service.configure_graph(graph)?;
    service.configure_read_sessions(NativeReadSessionConfig::default())?;
    service.configure_protected_text_authority(Arc::new(RetireSelectionOnAuthorize(
        SqliteCatalog::open(root.path(), Duration::from_secs(2))?,
    )))?;
    let reopened = NativeServiceGuard::start(service);
    let rechecked = (|| -> TestResult {
        let client = NativeUdsClient::new(&socket);
        let retained = client.resolve_protected_source_view_v1(
            scope.repository.clone(),
            scope.revision.clone(),
            view,
            &budget(),
        )?;
        assert_eq!(retained.view.identity, view);
        let selection = ViewSelection::Exact(view);
        assert!(matches!(
            client.request(NativeIndexRequest::ReadView(selection), &budget())?,
            NativeIndexResponse::View(metadata) if metadata == retained.view
        ));
        assert!(matches!(
            client.request(NativeIndexRequest::ObserveRootView(selection), &budget())?,
            NativeIndexResponse::RootScopedView(observed) if observed == retained
        ));
        assert!(matches!(
            client.request(
                NativeIndexRequest::PublishedViewMetadata(in_source_scope(2)),
                &budget(),
            )?,
            NativeIndexResponse::PublishedViewMetadata(observed)
                if observed.payload.identity == view
        ));
        let ordinary = client.open_read_session(ViewSelection::Exact(view), [77; 32], &budget());
        assert!(matches!(ordinary, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable));
        for (selection, expected) in [
            (
                ViewSelection::Latest {
                    workspace: workspace(),
                    epoch: 1,
                },
                NativeIndexErrorCode::DigestConflict,
            ),
            (
                ViewSelection::Exact(view),
                NativeIndexErrorCode::SnapshotUnavailable,
            ),
            (
                ViewSelection::Latest {
                    workspace: view.workspace,
                    epoch: view.epoch,
                },
                NativeIndexErrorCode::SnapshotUnavailable,
            ),
        ] {
            for request in [
                NativeIndexRequest::SearchSemantic {
                    selection,
                    instance: spec.instance,
                    query: semantic_request("sphinx"),
                },
                NativeIndexRequest::QueryGraph {
                    selection,
                    instance: spec.instance,
                    query: NativeGraphQuery {
                        source: RepoMapNodeRef::File(FileId::new(LIB_FILE_ID.to_owned())),
                        direction: NativeGraphDirection::Outgoing,
                        max_supporters: 1,
                        max_edges: 1,
                    },
                },
            ] {
                let reply = client.request(request, &budget());
                assert!(matches!(reply, Err(NativeUdsError::Refused(error))
                    if error.code == expected));
            }
        }
        let before = view_pin_count(root.path(), view.sequence)?;
        let rotated =
            client.open_protected_text_read_session_v1(scope.clone(), [79; 32], &budget());
        assert!(matches!(rotated, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable));
        assert_eq!(view_pin_count(root.path(), view.sequence)?, before);
        let cleared = client.resolve_protected_source_view_v1(
            scope.repository.clone(),
            scope.revision.clone(),
            view,
            &budget(),
        );
        assert!(matches!(cleared, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable));
        Ok(())
    })();
    let stopped = reopened.stop();
    rechecked?;
    stopped
}

// The ordinary view reaches adapter validation. A protected view must
// refuse before either registered adapter sees the request.
struct CompositeAdmissionProbe;

impl<Q, R> IndexQueryPort<Q, R> for CompositeAdmissionProbe {
    fn validate_instance(&self, _instance: &InstanceSpec) -> Result<(), IndexError> {
        Err(IndexError::DigestConflict)
    }

    fn reservation(&self, _request: &Q) -> Result<ResourceNeed, IndexError> {
        Err(IndexError::DigestConflict)
    }

    fn query(
        &self,
        _request: &Q,
        _context: &mut QueryReadContext<'_>,
    ) -> Result<QueryOutcome<R>, IndexError> {
        Err(IndexError::DigestConflict)
    }
}

fn seal_protected_head_with_mixed_sources(
    root: &std::path::Path,
    socket: &std::path::Path,
    mixed_repositories: bool,
    check_held_public_pin: bool,
) -> TestResult<(quanta_index_contract::index::ViewRef, Vec<PublishedFile>)> {
    let running = NativeServiceGuard::start(read_session_service_with_retention(
        root,
        socket,
        Duration::from_secs(30),
        None,
    )?);
    let client = NativeUdsClient::new(socket);
    let primary = create_text_workspace(&client)?;
    let _primary = publish_text_owner(&client, primary, 2, 1, "primary.rs", "primary only")?;
    let (source_key, source_view, files) = publish_source_revision(&client, mixed_repositories)
        .map_err(|error| format!("publish protected Source fixture: {error}"))?;
    running.stop()?;

    let catalog = SqliteCatalog::open(root, Duration::from_secs(2))?;
    let mut work = WorkBudget::with_request(work_limits(), budget());
    let source_operation = catalog.operation(source_key)?;
    let publication = catalog.published_view_metadata(source_key, &mut work)?;
    let routes = NativeProtectedSourceRoutesV1 {
        wire_version: NativeProtectedSourceRoutesV1::WIRE_VERSION,
        native_origin: None,
        heads: vec![NativeProtectedSourceHeadV1 {
            repo_id: RepoId::new(REPO)?,
            revision_id: RevisionId::new(REVISION)?,
            source_operation,
            source_publication: publication.clone(),
            operation: source_operation,
            publication: publication.clone(),
        }],
        repomap_heads: Vec::new(),
    };
    routes.validate()?;
    drop(catalog);

    let running = NativeServiceGuard::start(read_session_service_with_retention(
        root,
        socket,
        Duration::from_secs(30),
        None,
    )?);
    let sealed = (|| -> TestResult {
        let client = NativeUdsClient::new(socket);
        let held = check_held_public_pin
            .then(|| {
                client.open_read_session(ViewSelection::Exact(source_view), [70; 32], &budget())
            })
            .transpose()?;
        let ingress = client.begin_input(operation(50), &budget())?;
        let _marker = stage_object(
            &client,
            ingress,
            native_protected_view_marker_bytes_v1(publication.identity)?,
            Vec::new(),
        )?;
        let routes_ref = stage_object(
            &client,
            ingress,
            serde_json::to_vec(&routes)?,
            routes.children()?,
        )?;
        let NativeIndexResponse::RootScopedView(_selected) = client.request(
            NativeIndexRequest::SealCandidateWithSourceRoutes {
                primary: operation(2),
                ingress,
                routes: routes_ref,
            },
            &budget(),
        )?
        else {
            return Err("protected Source routes were not sealed".into());
        };
        if let Some(held) = held {
            let refused = client.search_text_path_page_in_read_session(
                &held,
                native_text_spec().instance,
                native_text_request("select:path sphinx", 1),
                None,
                &budget(),
            );
            assert!(
                matches!(&refused, Err(NativeUdsError::Refused(error))
                    if error.code == NativeIndexErrorCode::SnapshotUnavailable),
                "the previous public ticket reached the new protected selection: {:?}",
                refused.as_ref().err(),
            );
            let _released = client.release_read_session(&held, &budget())?;
        }
        Ok(())
    })();
    let stopped = running.stop();
    sealed.map_err(|error| format!("seal protected Source routes: {error}"))?;
    stopped?;
    Ok((source_view, files))
}

/// Replace the selected revision while keeping its Source publication live.
/// The old revision has no selected route after this seal, but its view stays
/// independently retained by the new route.
fn replace_protected_revision(
    root: &std::path::Path,
    socket: &std::path::Path,
    source_key: OperationKey,
    revision: &str,
) -> TestResult {
    let catalog = SqliteCatalog::open(root, Duration::from_secs(2))?;
    let mut work = WorkBudget::with_request(work_limits(), budget());
    let source_operation = catalog.operation(source_key)?;
    let publication = catalog.published_view_metadata(source_key, &mut work)?;
    drop(catalog);
    let routes = NativeProtectedSourceRoutesV1 {
        wire_version: NativeProtectedSourceRoutesV1::WIRE_VERSION,
        native_origin: None,
        heads: vec![NativeProtectedSourceHeadV1 {
            repo_id: RepoId::new(REPO)?,
            revision_id: RevisionId::new(revision)?,
            source_operation,
            source_publication: publication.clone(),
            operation: source_operation,
            publication: publication.clone(),
        }],
        repomap_heads: Vec::new(),
    };
    routes.validate()?;
    let client = NativeUdsClient::new(socket);
    let ingress = client.begin_input(operation(51), &budget())?;
    let _marker = stage_object(
        &client,
        ingress,
        native_protected_view_marker_bytes_v1(publication.identity)?,
        Vec::new(),
    )?;
    let routes_ref = stage_object(
        &client,
        ingress,
        serde_json::to_vec(&routes)?,
        routes.children()?,
    )?;
    let NativeIndexResponse::RootScopedView(_selected) = client.request(
        NativeIndexRequest::SealCandidateWithSourceRoutes {
            primary: operation(2),
            ingress,
            routes: routes_ref,
        },
        &budget(),
    )?
    else {
        return Err("replacement protected Source routes were not sealed".into());
    };
    Ok(())
}

fn paths(response: &quanta_index_contract::TextQueryResponse) -> Vec<&str> {
    response
        .results
        .iter()
        .map(|candidate| candidate.repo_relative_path.as_str())
        .collect()
}

/// Publish one more file of `REPO` into the revision's workspace.
fn publish_later_file<P: AsRef<std::path::Path>>(
    client: &NativeUdsClient<P>,
    expected: quanta_index_contract::index::ViewRef,
    sequence: u64,
    stable_id: u8,
    path: &str,
    text: &str,
) -> TestResult<quanta_index_contract::index::ViewRef> {
    let ingress = client.begin_input(in_source_scope(sequence), &budget())?;
    let NativeIndexResponse::StagedSources(staged) = client.request(
        NativeIndexRequest::StageRepositorySources {
            ingress,
            repository: RepoId::new(REPO)?,
            inputs: vec![SourceInput {
                path: path.into(),
                bytes: text.as_bytes().to_vec(),
                text: SourceTextAdmission::Utf8 {
                    policy: Digest([31; 32]),
                },
                language: Some(LanguageCode::new("rust")?),
            }],
        },
        &budget(),
    )?
    else {
        return Err("later Source input was not staged".into());
    };
    let [source] = staged.as_slice() else {
        return Err("one later input must stage one Source".into());
    };
    let request = prepare_text_mutations_in_ingress(
        client,
        expected,
        ingress,
        [OwnerMutation {
            owner: OwnerKey {
                producer: ingress.operation.producer,
                stable_id: StableOwnerId([stable_id; 16]),
            },
            expected: None,
            next: Some(*source),
        }],
    )?;
    published(&client.submit(request, &budget())?)
}

fn wait_for_reclaimed_view(
    root: &std::path::Path,
    retention: &NativeRetentionObservation,
    view: ViewRef,
) -> TestResult {
    let connection = rusqlite::Connection::open_with_flags(
        root.join("catalog/catalog-v1.sqlite"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let workspace = serde_json::to_vec(&view.workspace)?;
    let epoch = i64::try_from(view.epoch)?;
    let sequence = i64::try_from(view.sequence)?;
    for _ in 0..16 {
        retention.wait_completed_after(retention.mark())?;
        let exists: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM native_view_v1
             WHERE workspace=?1 AND epoch=?2 AND sequence=?3)",
            rusqlite::params![&workspace, epoch, sequence],
            |row| row.get(0),
        )?;
        if !exists {
            return Ok(());
        }
    }
    Err(format!("retention kept the released view {view:?}").into())
}

/// Retain only the newest view of each scope, so a later publication would
/// reclaim the head view unless a read session pins it.
fn newest_view_retention() -> NativeRetentionConfig {
    NativeRetentionConfig {
        scopes: vec![
            NativeRetentionScope {
                workspace: workspace(),
                epoch: 1,
            },
            NativeRetentionScope {
                workspace: source_scope(),
                epoch: 1,
            },
        ],
        sequence_window: 1,
        page_limit: 8,
        custody_page_limit: 8,
        interval: Duration::from_millis(20),
        round_timeout: Duration::from_secs(2),
        work_limits: work_limits(),
        head_probe_every: 2,
    }
}

#[test]
fn cli_rejects_foreign_code_search_query_before_socket_io() -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let (view, _) = seal_protected_head(root.path(), &socket)?;
    let service =
        read_session_service_with_retention(root.path(), &socket, Duration::from_secs(30), None)?;
    service.configure_protected_text_authority(Arc::new(RankedObservationFixture::default()))?;
    let running = NativeServiceGuard::start(service);
    let checked = (|| -> TestResult {
        let run_cli = |socket: &std::path::Path, text: &str, continuation: Option<(&str, &str)>| {
            let mut args = vec![
                "code-search",
                "--protected",
                "--socket",
                socket.to_str().ok_or("socket path is not UTF-8")?,
                "--repo",
                REPO,
                "--revision",
                REVISION,
                "--query-text",
                text,
                "--top-k",
                "1",
                "--output",
                "json",
            ];
            if let Some((generation, token)) = continuation {
                args.extend(["--generation", generation, "--after", token]);
            }
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let exit = quanta_index_searchctl::run(args, &mut stdout, &mut stderr);
            Ok::<_, Box<dyn std::error::Error>>((exit, stdout, stderr))
        };
        let (exit, stdout, stderr) = run_cli(&socket, "sphinx", None)?;
        assert_eq!(
            exit,
            std::process::ExitCode::SUCCESS,
            "{}",
            String::from_utf8_lossy(&stderr)
        );
        let first: quanta_index_contract::TextQueryResponse = serde_json::from_slice(&stdout)?;
        assert_eq!(first.generation.manifest_generation.get(), view.sequence);
        let generation = view.sequence.to_string();
        let token = first.next_cursor.as_ref().ok_or("CLI cursor missing")?;
        let continuation = Some((generation.as_str(), token.as_str()));

        let absent = root.path().join("absent-native.sock");
        let (exit, stdout, stderr) = run_cli(&absent, "quartz", continuation)?;
        assert_eq!(exit, std::process::ExitCode::from(3));
        assert!(stdout.is_empty());
        let message = String::from_utf8(stderr)?;
        assert!(
            message.contains(SearchPlaneErrorCodeV2::CursorContextMismatch.as_wire_str()),
            "{message}"
        );

        let (exit, stdout, stderr) = run_cli(&socket, "sphinx", continuation)?;
        assert_eq!(
            exit,
            std::process::ExitCode::SUCCESS,
            "{}",
            String::from_utf8_lossy(&stderr)
        );
        let second: quanta_index_contract::TextQueryResponse = serde_json::from_slice(&stdout)?;
        assert_eq!(second.generation, first.generation);
        assert!(second.next_cursor.is_none());
        let mut both = paths(&first);
        both.extend(paths(&second));
        both.sort_unstable();
        assert_eq!(both, ["src/alpha.rs", "src/beta.rs"]);
        Ok(())
    })();
    let stopped = running.stop();
    checked?;
    stopped
}

#[test]
fn sdk_default_text_on_native_matches_the_legacy_code_search_frontdoor() -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let (head_view, files) = seal_protected_head(root.path(), &socket)
        .map_err(|error| format!("prepare CodeSearch Source fixture: {error}"))?;
    let head_sequence = head_view.sequence;
    let retention = newest_view_retention();
    let service = read_session_service_with_retention(
        root.path(),
        &socket,
        Duration::from_secs(30),
        Some(retention),
    )?;
    let observed = Arc::new(Mutex::new(Vec::<NativeRetainedReadWork>::new()));
    let sink = Arc::clone(&observed);
    service.observe_retained_read_work(Arc::new(move |work| {
        if let Ok(mut log) = sink.lock() {
            log.push(work);
        }
    }))?;
    service.configure_protected_text_authority(Arc::new(RankedObservationFixture::default()))?;
    let running = NativeServiceGuard::start(service);
    let primary = (|| -> TestResult {
        let client = QuantaIndex::connect_protected_text(
            ConnectOptions::from_native_socket(socket.clone(), ViewSelection::Exact(head_view)),
            fixture_scope(head_view, REVISION)?,
        )?;
        let pin = GenerationPin::new(
            RepoId::new(REPO)?,
            RevisionId::new(REVISION)?,
            ManifestGeneration::new(head_sequence),
        );
        let active = || (RepoId::new(REPO), RevisionId::new(REVISION));

        // Terms on different lines of one Source are one file result.
        let (repo, revision) = active();
        let response = client
            .lexical()
            .query()
            .text("todo main")
            .active(repo?, revision?)
            .top_k(10)
            .execute()
            .map_err(|error| format!("frontdoor step 1: {error:?}"))?;
        assert_eq!(response.generation, pin);
        assert_eq!(response.rank_unit, TextRankUnit::File);
        let [file] = response.results.as_slice() else {
            return Err(format!("todo main must return one file: {response:?}").into());
        };
        assert_eq!(file.repo_relative_path.as_str(), "src/lib.rs");
        assert_eq!(file.candidate_id, LIB_FILE_ID);
        assert_eq!(file.source_repo_id.as_str(), REPO);
        // Native reports the published Source record, not a byte SHA-256.
        assert_eq!(file.source, None);
        let lib_source = files
            .iter()
            .find(|(path, _)| *path == "src/lib.rs")
            .map(|(_, identity)| *identity)
            .ok_or("fixture lost src/lib.rs")?;
        assert_eq!(file.native_source, Some(lib_source));
        // The representative witness is one of the two terms; either way its
        // line is reported and the 21-byte file fits in one excerpt.
        let lines = file
            .lines
            .ok_or("Native CodeSearch row lost its match lines")?;
        assert!(lines.start_line == lines.end_line && (1..=2).contains(&lines.start_line));
        assert_eq!(
            file.excerpt
                .as_ref()
                .map(|excerpt| excerpt.snippet.as_str()),
            Some("todo!()\nfn main() {}\n")
        );
        // Native rows carry no Legacy preview metadata or Source SHA-256.
        assert_eq!(file.preview, None);

        let (repo, revision) = active();
        let two_files = client
            .lexical()
            .query()
            .text("sphinx")
            .active(repo?, revision?)
            .top_k(10)
            .execute()
            .map_err(|error| format!("frontdoor step 2: {error:?}"))?;
        assert_eq!(two_files.generation, pin);
        assert_eq!(
            paths(&two_files).into_iter().collect::<BTreeSet<_>>(),
            BTreeSet::from(["src/alpha.rs", "src/beta.rs"])
        );

        let (repo, revision) = active();
        let first_page = client
            .lexical()
            .query()
            .text("sphinx")
            .active(repo?, revision?)
            .top_k(1)
            .execute()
            .map_err(|error| format!("frontdoor step 3: {error:?}"))?;
        assert_eq!(first_page.rank_unit, TextRankUnit::File);
        assert_eq!(first_page.results.len(), 1);
        let cursor = first_page
            .next_cursor
            .clone()
            .ok_or("first file page lacks continuation")?;
        let second_page = client
            .lexical()
            .query()
            .text("sphinx")
            .pinned(first_page.generation.clone())
            .top_k(1)
            .after(cursor)
            .execute()
            .map_err(|error| format!("frontdoor step 4: {error:?}"))?;
        assert_eq!(second_page.rank_unit, TextRankUnit::File);
        assert_eq!(second_page.results.len(), 1);
        assert!(second_page.next_cursor.is_none());
        assert_ne!(paths(&first_page), paths(&second_page));
        let mut both = paths(&first_page);
        both.extend(paths(&second_page));
        both.sort_unstable();
        assert_eq!(both, ["src/alpha.rs", "src/beta.rs"]);

        for (query, expected) in [
            ("regex:/sphinx.*quartz/", "src/alpha.rs"),
            ("content:regex:/sphinx.*riddles/", "src/beta.rs"),
            ("path:regex:/beta[.]rs/", "src/beta.rs"),
            ("sphinx regex:/quartz/", "src/alpha.rs"),
            // No Source body contains `alpha`, `readme` or `beta.rs`; their
            // paths do.
            ("path:alpha", "src/alpha.rs"),
            ("alpha", "src/alpha.rs"),
            ("readme", "docs/readme.md"),
            ("regex:/beta[.]rs/", "src/beta.rs"),
            ("regex:/read.e/", "docs/readme.md"),
        ] {
            let (repo, revision) = active();
            let before = observed
                .lock()
                .map_err(|error| format!("work observer poisoned: {error}"))?
                .len();
            let response = client
                .lexical()
                .query()
                .text(query)
                .active(repo?, revision?)
                .top_k(10)
                .execute()
                .map_err(|error| format!("frontdoor step 5: {error:?}"))?;
            assert_eq!(paths(&response), [expected], "{query}");
            if matches!(
                query,
                "content:regex:/sphinx.*riddles/" | "path:regex:/beta[.]rs/"
            ) {
                let log = observed
                    .lock()
                    .map_err(|error| format!("work observer poisoned: {error}"))?;
                let pages = log.get(before..).ok_or("work observation lost")?;
                assert!(
                    pages.iter().any(|work| work.succeeded),
                    "{query}: no successful page observation"
                );
                let mut body_fetches = 0_u64;
                for work in pages {
                    let visits = work.query_visits.ok_or("query visit observation missing")?;
                    assert!(!visits.overflowed);
                    body_fetches += visits.body_fetches;
                }
                if query.starts_with("content:") {
                    assert!(
                        body_fetches > 0,
                        "content regex skipped body fetch telemetry"
                    );
                } else {
                    assert_eq!(body_fetches, 1, "protected path result verifies its Source");
                }
            }
        }

        // Match positions, derived by hand from `CORPUS` and the Legacy
        // excerpt rule: up to 120 bytes each side, inside the Source. A path
        // match shows the path itself and reports no lines.
        let lines = |start_line, end_line| {
            Some(quanta_index_contract::LexicalLineRange {
                start_line,
                end_line,
            })
        };
        for (query, expected_path, expected_lines, snippet, offset, len) in [
            // `main` is bytes 11..15 of "todo!()\nfn main() {}\n", line 2.
            (
                "main",
                "src/lib.rs",
                lines(2, 2),
                "todo!()\nfn main() {}\n",
                11,
                4,
            ),
            (
                "content:main",
                "src/lib.rs",
                lines(2, 2),
                "todo!()\nfn main() {}\n",
                11,
                4,
            ),
            // `notes` is bytes 7..12 of "quartz notes\n", line 1.
            (
                "notes",
                "docs/readme.md",
                lines(1, 1),
                "quartz notes\n",
                7,
                5,
            ),
            // `alpha` is bytes 4..9 of the path "src/alpha.rs".
            ("path:alpha", "src/alpha.rs", None, "src/alpha.rs", 4, 5),
            ("alpha", "src/alpha.rs", None, "src/alpha.rs", 4, 5),
            // `beta.rs` is bytes 4..11 of the path "src/beta.rs".
            (
                "path:regex:/beta[.]rs/",
                "src/beta.rs",
                None,
                "src/beta.rs",
                4,
                7,
            ),
            (
                "regex:/beta[.]rs/",
                "src/beta.rs",
                None,
                "src/beta.rs",
                4,
                7,
            ),
        ] {
            let (repo, revision) = active();
            let response = client
                .lexical()
                .query()
                .text(query)
                .active(repo?, revision?)
                .top_k(10)
                .execute()
                .map_err(|error| format!("frontdoor step 5b: {error:?}"))?;
            let [row] = response.results.as_slice() else {
                return Err(format!("{query}: one file expected: {response:?}").into());
            };
            assert_eq!(row.repo_relative_path.as_str(), expected_path, "{query}");
            assert_eq!(row.lines, expected_lines, "{query}");
            assert_eq!(
                row.excerpt,
                Some(quanta_index_contract::LexicalMatchExcerpt {
                    snippet: snippet.to_string(),
                    snippet_hit_offset: Some(offset),
                    highlights: vec![quanta_index_contract::HighlightSpan { start: offset, len }],
                }),
                "{query}"
            );
        }

        // Scores, derived by hand from the Legacy CodeSearch scorer: an exact
        // boundary span scores 100, a path span adds 35 in the basename, a
        // folded literal with its exact spelling in the witness adds 5, and
        // a query with a regex term earns no proximity. `beta.rs` in
        // "src/beta.rs" is a basename boundary span: 135. In
        // `sphinx path:regex:/beta/`, `sphinx` is a body boundary span of
        // "sphinx riddles\n" with its exact spelling (105), and `beta` a
        // basename boundary span (135): 240.
        for (query, expected_path, score) in [
            ("regex:/beta[.]rs/", "src/beta.rs", 135.0),
            ("path:regex:/beta[.]rs/", "src/beta.rs", 135.0),
            ("sphinx path:regex:/beta/", "src/beta.rs", 240.0),
        ] {
            let (repo, revision) = active();
            let response = client
                .lexical()
                .query()
                .text(query)
                .active(repo?, revision?)
                .top_k(10)
                .execute()
                .map_err(|error| format!("frontdoor step 5c: {error:?}"))?;
            let ranked = response
                .results
                .iter()
                .map(|row| (row.repo_relative_path.as_str(), row.score))
                .collect::<Vec<_>>();
            assert_eq!(ranked, [(expected_path, score)], "{query}");
        }

        // The language constraint selects verified Source languages, any-of.
        let rust = LanguageCode::new("rust")?;
        let markdown = LanguageCode::new("markdown")?;
        for (languages, expected) in [
            (Vec::new(), &["docs/readme.md", "src/alpha.rs"][..]),
            (vec![rust.clone()], &["src/alpha.rs"]),
            (vec![markdown.clone()], &["docs/readme.md"]),
            (vec![rust, markdown], &["docs/readme.md", "src/alpha.rs"]),
        ] {
            let (repo, revision) = active();
            let response = client
                .lexical()
                .query()
                .text("quartz")
                .language_any_of(languages.clone())
                .active(repo?, revision?)
                .top_k(10)
                .execute()
                .map_err(|error| format!("frontdoor step 6: {error:?}"))?;
            let mut found = paths(&response);
            found.sort_unstable();
            assert_eq!(found, expected, "{languages:?}");
        }

        // The CLI's repo + revision path reproduces the same goldens.
        let socket_text = socket.to_str().ok_or("socket path is not UTF-8")?;
        let run_cli = |extra: &[&str]| {
            let mut args = vec![
                "code-search",
                "--protected",
                "--socket",
                socket_text,
                "--repo",
                REPO,
                "--revision",
                REVISION,
                "--output",
                "json",
            ];
            args.extend_from_slice(extra);
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let exit = quanta_index_searchctl::run(args, &mut stdout, &mut stderr);
            (exit, stdout, stderr)
        };
        let cli = |extra: &[&str]| -> TestResult<quanta_index_contract::TextQueryResponse> {
            let (exit, stdout, stderr) = run_cli(extra);
            if exit != std::process::ExitCode::SUCCESS {
                return Err(format!(
                    "code-search {extra:?} exited {exit:?}: {}",
                    String::from_utf8_lossy(&stderr)
                )
                .into());
            }
            Ok(serde_json::from_slice(&stdout)?)
        };

        // File goldens from the fixed corpus, including real zero-hit pages.
        for (query, expected) in [
            (
                "content:SPHINX case:no",
                &["src/alpha.rs", "src/beta.rs"][..],
            ),
            ("content:SPHINX case:yes", &[]),
            (r#"content:"sphinx of quartz""#, &["src/alpha.rs"]),
            (r#"content:"sphinx quartz""#, &[]),
            ("Context", &["src/context.rs", "src/lower.rs"]),
            ("case:yes Context", &["src/context.rs"]),
            ("WithContext", &["src/context.rs"]),
            ("foo::bar", &["src/paths.rs"]),
            ("quartz riddles", &[]),
            ("content:regex:/sphinx.*riddles/", &["src/beta.rs"]),
            ("path:regex:/beta[.]rs/", &["src/beta.rs"]),
        ] {
            let (repo, revision) = active();
            let sdk = client
                .lexical()
                .query()
                .text(query)
                .active(repo?, revision?)
                .top_k(10)
                .execute()
                .map_err(|error| format!("frontdoor SDK/CLI parity {query}: {error:?}"))?;
            for response in [sdk, cli(&["--query-text", query, "--top-k", "10"])?] {
                let mut found = paths(&response);
                found.sort_unstable();
                assert_eq!(found, expected, "{query}");
                assert_eq!(response.generation, pin, "{query}");
                assert!(response.window.outcome().is_exhausted(), "{query}");
                assert!(response.next_cursor.is_none(), "{query}");
            }
        }

        for (query, expected) in [
            ("typo:load_jsom", LexicalErrorCode::UnsupportedCombo),
            ("a b c d e", LexicalErrorCode::LimitExceededFanout),
        ] {
            let (repo, revision) = active();
            let refused = client
                .lexical()
                .query()
                .text(query)
                .active(repo?, revision?)
                .top_k(10)
                .execute();
            let expected = SearchPlaneErrorCodeV2::Lexical(expected);
            assert!(
                matches!(&refused, Err(SdkError::Remote { code, .. }) if *code == expected),
                "{query}: {refused:?}"
            );
            let (exit, stdout, stderr) = run_cli(&["--query-text", query, "--top-k", "10"]);
            assert_eq!(exit, std::process::ExitCode::from(3), "{query}");
            assert!(stdout.is_empty(), "{query}: CLI emitted a result page");
            let message = String::from_utf8(stderr)?;
            assert!(
                message.contains(expected.as_wire_str()),
                "{query}: {message}"
            );
        }

        let joined = cli(&["--query-text", "todo main", "--top-k", "10"])?;
        assert_eq!(joined.generation, pin);
        assert_eq!(paths(&joined), ["src/lib.rs"]);
        let narrowed = cli(&[
            "--query-text",
            "quartz",
            "--top-k",
            "10",
            "--language",
            "markdown",
        ])?;
        assert_eq!(paths(&narrowed), ["docs/readme.md"]);
        let first = cli(&["--query-text", "sphinx", "--top-k", "1"])?;
        let token = first
            .next_cursor
            .as_ref()
            .ok_or("CLI first page lacks continuation")?
            .as_str()
            .to_owned();
        let generation = first.generation.manifest_generation.get().to_string();
        let second = cli(&[
            "--query-text",
            "sphinx",
            "--top-k",
            "1",
            "--generation",
            &generation,
            "--after",
            &token,
        ])?;
        assert!(second.next_cursor.is_none());
        let mut both = paths(&first);
        both.extend(paths(&second));
        both.sort_unstable();
        assert_eq!(both, ["src/alpha.rs", "src/beta.rs"]);

        // An explicit member overrides discovery and must exist in the profile.
        let configured = QuantaIndex::connect_protected_text(
            ConnectOptions::from_native_socket(socket.clone(), ViewSelection::Exact(head_view))
                .with_native_text_instance(native_text_spec().instance),
            fixture_scope(head_view, REVISION)?,
        )?;
        let (repo, revision) = active();
        let explicit = configured
            .lexical()
            .query()
            .text("sphinx")
            .active(repo?, revision?)
            .top_k(10)
            .execute()
            .map_err(|error| format!("frontdoor step 7: {error:?}"))?;
        assert_eq!(paths(&explicit), paths(&two_files));
        let absent = QuantaIndex::connect_protected_text(
            ConnectOptions::from_native_socket(socket.clone(), ViewSelection::Exact(head_view))
                .with_native_text_instance(IndexInstanceId([99; 16])),
            fixture_scope(head_view, REVISION)?,
        )?;
        let (repo, revision) = active();
        let refused = absent
            .lexical()
            .query()
            .text("sphinx")
            .active(repo?, revision?)
            .top_k(10)
            .execute();
        assert!(
            matches!(&refused, Err(SdkError::Native(error))
                if matches!(**error, quanta_index_sdk::NativeQueryError::InstanceMismatch)),
            "{refused:?}"
        );

        // A stale generation and an unknown revision refuse typed.
        let stale = client
            .lexical()
            .query()
            .text("sphinx")
            .pinned(GenerationPin::new(
                RepoId::new(REPO)?,
                RevisionId::new(REVISION)?,
                ManifestGeneration::new(head_sequence.checked_add(7).ok_or("sequence")?),
            ))
            .top_k(1)
            .execute();
        assert!(
            matches!(
                &stale,
                Err(SdkError::Remote {
                    code: SearchPlaneErrorCodeV2::GenerationMismatch,
                    ..
                })
            ),
            "{stale:?}"
        );
        let unknown = client
            .lexical()
            .query()
            .text("sphinx")
            .active(RepoId::new(REPO)?, RevisionId::new("rev-absent")?)
            .top_k(1)
            .execute();
        assert!(matches!(&unknown, Err(SdkError::Usage(_))), "{unknown:?}");
        Ok(())
    })();
    let stopped = running.stop();
    primary?;
    stopped
}

#[test]
fn protected_repo_scope_precedes_public_sdk_cli_top_k_on_shared_view() -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let (view, _files) = seal_protected_head_with_mixed_sources(root.path(), &socket, true, false)?;
    let service =
        read_session_service_with_retention(root.path(), &socket, Duration::from_secs(30), None)?;
    service.configure_protected_text_authority(Arc::new(RankedObservationFixture {
        mixed_repositories: true,
        ..RankedObservationFixture::default()
    }))?;
    let observed = Arc::new(Mutex::new(Vec::<NativeRetainedReadWork>::new()));
    let sink = Arc::clone(&observed);
    service.observe_retained_read_work(Arc::new(move |work| {
        if let Ok(mut rows) = sink.lock() {
            rows.push(work);
        }
    }))?;
    let running = NativeServiceGuard::start(service);
    let checked = (|| -> TestResult {
        let native = NativeUdsClient::new(&socket);
        let head = native.resolve_protected_source_head_v1(
            RepoId::new(REPO)?,
            RevisionId::new(REVISION)?,
            &budget(),
        )?;
        assert_eq!(head.view.identity, view);
        let unscoped = native.open_read_session(ViewSelection::Exact(view), [75; 32], &budget());
        assert!(matches!(unscoped, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable));
        let scope = fixture_scope(view, REVISION)?;
        let held =
            native.open_protected_text_read_session_v1(scope.clone(), [76; 32], &budget())?;

        let instance = native_text_spec().instance;
        let mut page_query = native_text_request("sphinx", 1);
        page_query.syntax = quanta_index_contract::TextQuerySyntax::CodeSearch;
        let scoped_page = |query, scope, after| {
            native.request(
                NativeIndexRequest::ReadSession(
                    NativeReadSessionRequest::SearchProtectedTextPathPageV1 {
                        session: held.session,
                        instance,
                        query,
                        after,
                        scope,
                        options: Default::default(),
                    },
                ),
                &budget(),
            )
        };
        let digest = scope.repository_revision_digest()?;
        let repository = scope.repository.clone();
        let NativeIndexResponse::TextPathPageV1(first) =
            scoped_page(page_query.clone(), digest, None)?
        else {
            return Err("first scoped page did not return path rows".into());
        };
        assert_eq!(first.ranked.ranking.matched, 2);
        assert_eq!(first.remaining, 2);
        let cursor = first.after.ok_or("first scoped page lacks its cursor")?;
        let foreign_digest = NativeProtectedTextReadScopeV1 {
            repository: RepoId::new("corp-b")?,
            ..scope.clone()
        }
        .repository_revision_digest()?;
        let refused = scoped_page(page_query.clone(), foreign_digest, Some(cursor.clone()));
        assert!(matches!(refused, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::SnapshotUnavailable));
        let mut other_query = native_text_request("quartz", 1);
        other_query.syntax = quanta_index_contract::TextQuerySyntax::CodeSearch;
        let refused = scoped_page(other_query, digest, Some(cursor.clone()));
        assert!(
            matches!(&refused, Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::InvalidInput),
            "changing the query in the same repository accepted the cursor: {refused:?}"
        );

        let NativeIndexResponse::TextPathPageV1(second) =
            scoped_page(page_query, digest, Some(cursor))?
        else {
            return Err("second scoped page did not return path rows".into());
        };
        assert_eq!(second.ranked.ranking.matched, 2);
        assert_eq!(second.remaining, 1);
        assert!(second.after.is_none());
        let mut paged_paths = BTreeSet::new();
        for page in [first.ranked, second.ranked] {
            assert_eq!(
                page.repositories.as_slice(),
                std::slice::from_ref(&repository)
            );
            assert_eq!(page.ranking.hits.len(), 1);
            assert!(paged_paths.insert(page.ranking.hits[0].path.clone()));
        }
        assert_eq!(
            paged_paths,
            BTreeSet::from(["src/alpha.rs".into(), "src/beta.rs".into()])
        );
        // Scope and path ordering share the existing protected cursor and total.
        use quanta_index_contract::native_protocol::{
            NativeProtectedTextPathOptionsV1, NativeSourcePathPatternV1, NativeTextPathOrderV1,
        };
        let mut query = native_text_request("sphinx", 1);
        query.syntax = quanta_index_contract::TextQuerySyntax::CodeSearch;
        let glob = |glob: &str, exclude| NativeSourcePathPatternV1 { exclude, glob: glob.into() };
        let options = NativeProtectedTextPathOptionsV1 {
            scope: vec![glob("src/**", false), glob("src/paths.rs", true)],
            order: NativeTextPathOrderV1::Path,
        };
        let scoped_exact = |options, after| {
            native.request(
                NativeIndexRequest::ReadSession(
                    NativeReadSessionRequest::SearchProtectedTextPathPageV1 {
                        session: held.session,
                        instance,
                        query: query.clone(),
                        after,
                        scope: digest,
                        options,
                    },
                ),
                &budget(),
            )
        };
        let NativeIndexResponse::TextPathPageV1(first) = scoped_exact(options.clone(), None)? else {
            return Err("scoped exact first page did not return path rows".into());
        };
        assert_eq!(first.ranked.ranking.matched, 2);
        assert_eq!(first.remaining, 2);
        let first_hit = &first.ranked.ranking.hits[0];
        assert_eq!(first_hit.path, "src/alpha.rs");
        assert_eq!(first_hit.score.get(), 1.0);
        assert_eq!(first.ranked.repositories, [repository.clone()]);
        let after = first.after.ok_or("scoped exact first page lacks its cursor")?;
        let only_beta = NativeProtectedTextPathOptionsV1 {
            // An unanchored CodeSearch reads each eligible Source, including
            // non-matches. Admit exactly one path to measure read exclusion.
            scope: vec![
                glob("src/**/alpha.rs", false),
                glob("src/**/b?ta.rs", false),
                glob("src/alpha.rs", true),
            ],
            ..options.clone()
        };
        for changed in [
            only_beta.clone(),
            NativeProtectedTextPathOptionsV1 { order: NativeTextPathOrderV1::Score, ..options.clone() },
        ] {
            assert!(matches!(
                scoped_exact(changed, Some(after.clone())),
                Err(NativeUdsError::Refused(error)) if error.code == NativeIndexErrorCode::InvalidInput
            ));
        }
        for (options, after, total) in [(options, Some(after), 2), (only_beta, None, 1)] {
            let NativeIndexResponse::TextPathPageV1(page) = scoped_exact(options, after)? else {
                return Err("scoped exact final page did not return path rows".into());
            };
            assert_eq!(page.ranked.ranking.matched, total);
            assert_eq!(page.remaining, 1);
            assert!(page.after.is_none());
            assert_eq!(page.ranked.ranking.hits[0].path, "src/beta.rs");
            assert_eq!(page.ranked.ranking.hits[0].score.get(), 1.0);
            assert_eq!(page.ranked.repositories, [repository.clone()]);
        }
        let observations = observed.lock().map_err(|_| "scoped query observer poisoned")?;
        let scoped_visits = observations.last()
            .and_then(|work| work.query_visits)
            .ok_or("scoped query did not report visits")?;
        assert_eq!(scoped_visits.body_fetches, 1, "scoped query read excluded Source bodies");
        drop(observations);
        let (released, _) = native.release_read_session(&held, &budget())?;
        assert_eq!(released.state, NativeReadSessionState::Released);

        let client = QuantaIndex::connect_protected_text(
            ConnectOptions::from_native_socket(socket.clone(), ViewSelection::Exact(view)),
            scope,
        )?;
        let sdk = client
            .lexical()
            .query()
            .text("two")
            .active(RepoId::new(REPO)?, RevisionId::new(REVISION)?)
            .top_k(1)
            .execute();
        let args = [
            "code-search",
            "--protected",
            "--socket",
            socket.to_str().ok_or("non-UTF-8 socket")?,
            "--repo",
            REPO,
            "--revision",
            REVISION,
            "--query-text",
            "two",
            "--top-k",
            "1",
            "--output",
            "json",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let cli_exit = quanta_index_searchctl::run(args, &mut stdout, &mut stderr);
        assert!(
            sdk.is_ok() && cli_exit == std::process::ExitCode::SUCCESS,
            "protected top-1 failed in SDK {sdk:?} or CLI {cli_exit:?}: {}",
            String::from_utf8_lossy(&stderr)
        );
        let sdk = sdk?;
        let cli: quanta_index_contract::TextQueryResponse = serde_json::from_slice(&stdout)?;
        for response in [sdk, cli] {
            assert_eq!(response.generation.repo_id.as_str(), REPO);
            assert_eq!(response.generation.revision_id.as_str(), REVISION);
            assert_eq!(paths(&response), ["body/shared.rs"]);
            assert_eq!(response.results[0].source_repo_id.as_str(), REPO);
            assert_eq!(
                response.window.candidate_count(),
                quanta_index_contract::CandidateCountV1::Exact(1)
            );
            assert!(response.next_cursor.is_none());
        }
        Ok(())
    })();
    let stopped = running.stop();
    checked?;
    stopped
}

// Cargo only exports binary paths for the package under test. When no
// QUANTA_INDEX_SEARCHCTL_BIN is supplied, a child of this test executable
// calls the same public CLI entry as searchctl's main function.
#[test]
fn code_search_cli_child_entry() -> TestResult {
    let Some(output_path) = std::env::var_os("QUANTA_INDEX_Q01_CLI_CHILD_OUTPUT") else {
        return Ok(());
    };
    let args: Vec<String> =
        serde_json::from_str(&std::env::var("QUANTA_INDEX_Q01_CLI_CHILD_ARGS")?)?;
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let exit = quanta_index_searchctl::run(args, &mut stdout, &mut stderr);
    if exit != std::process::ExitCode::SUCCESS {
        return Err(format!(
            "CLI child exited {exit:?}: {}",
            String::from_utf8_lossy(&stderr)
        )
        .into());
    }
    std::fs::write(output_path, stdout)?;
    Ok(())
}

#[test]
fn code_search_cli_processes_reuse_released_capacity_and_continue_a_page() -> TestResult {
    use quanta_index_core::index::ports::{
        CatalogCustodyMaintenancePort as _, CatalogExactHistoryPort as _,
    };

    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let (view, _files) = seal_protected_head(root.path(), &socket)?;
    // Keep the prior view open to new exact sessions through the route
    // change, then advance the floor with one more publication.
    let mut retention_config = newest_view_retention();
    retention_config.scopes = vec![NativeRetentionScope {
        workspace: source_scope(),
        epoch: view.epoch,
    }];
    retention_config.sequence_window = 2;
    let service = read_session_service_with_retention(
        root.path(),
        &socket,
        Duration::from_secs(120),
        Some(retention_config),
    )?;
    let retention = service.retention_observation();
    service.configure_protected_text_authority(Arc::new(RankedObservationFixture {
        additional_revision: Some((
            "rev-next",
            "src/gamma.rs",
            "sphinx from a later Source publication\n".into(),
        )),
        ..RankedObservationFixture::default()
    }))?;
    let running = NativeServiceGuard::start(service);
    let checked = (|| -> TestResult {
        assert_eq!(view_pin_count(root.path(), view.sequence)?, 0);
        let executable = std::env::current_exe()?;
        let searchctl_binary = std::env::var_os("QUANTA_INDEX_SEARCHCTL_BIN");
        let socket_text = socket.to_str().ok_or("fixture socket is not UTF-8")?;
        let started = Instant::now();
        let mut page_number = 0_u32;
        let mut cli =
            |revision: &str,
             query: &str,
             top_k: u32,
             continuation: Option<(&str, u64)>|
             -> TestResult<quanta_index_contract::TextQueryResponse> {
                page_number += 1;
                let output_path = root.path().join(format!("cli-page-{page_number}.json"));
                let top_k = top_k.to_string();
                let mut args = vec![
                    "code-search",
                    "--protected",
                    "--socket",
                    socket_text,
                    "--repo",
                    REPO,
                    "--revision",
                    revision,
                    "--output",
                    "json",
                    "--query-text",
                    query,
                    "--top-k",
                    &top_k,
                ];
                let generation_text;
                if let Some((cursor, generation)) = continuation {
                    generation_text = generation.to_string();
                    args.extend(["--after", cursor, "--generation", &generation_text]);
                }
                let completed = match &searchctl_binary {
                Some(binary) => std::process::Command::new(binary).args(&args).output()?,
                None => std::process::Command::new(&executable)
                    .arg("--exact")
                    .arg("read_sessions::query::code_search_frontdoor::code_search_cli_child_entry")
                    .env("QUANTA_INDEX_Q01_CLI_CHILD_OUTPUT", &output_path)
                    .env("QUANTA_INDEX_Q01_CLI_CHILD_ARGS", serde_json::to_string(&args)?)
                    .output()?,
            };
                if !completed.status.success() {
                    return Err(format!(
                        "CLI process {page_number} failed: stdout={} stderr={}",
                        String::from_utf8_lossy(&completed.stdout),
                        String::from_utf8_lossy(&completed.stderr)
                    )
                    .into());
                }
                let bytes = match searchctl_binary.as_ref() {
                    Some(_) => completed.stdout,
                    None => std::fs::read(output_path)?,
                };
                let page = serde_json::from_slice(&bytes)?;
                Ok(page)
            };

        // A released session must not consume a live-session slot for the
        // full five-minute replay TTL. All children run under the same UID.
        for ordinal in 0..17 {
            let page = cli(REVISION, "content:SPHINX case:no", 10, None)?;
            let mut found = paths(&page);
            found.sort_unstable();
            assert_eq!(found, ["src/alpha.rs", "src/beta.rs"], "{ordinal}");
            assert_eq!(page.generation.manifest_generation.get(), view.sequence);
            assert!(page.next_cursor.is_none(), "{ordinal}");
            assert_eq!(
                view_pin_count(root.path(), view.sequence)?,
                0,
                "CLI process {ordinal} retained a read pin after exit"
            );
        }
        assert!(
            started.elapsed() < Duration::from_secs(300),
            "replay TTL expired before the 17th CLI process"
        );

        let first = cli(REVISION, "sphinx", 1, None)?;
        assert_eq!(paths(&first).len(), 1);
        let cursor = first
            .next_cursor
            .as_ref()
            .ok_or("first CLI process did not issue a cursor")?
            .as_str()
            .to_owned();
        let producer = NativeUdsClient::new(&socket);
        let pin = producer.open_protected_text_read_session_v1(
            fixture_scope(view, REVISION)?,
            [64; 32],
            &budget(),
        )?;
        let next_view = publish_later_file(
            &producer,
            view,
            3,
            9,
            "src/gamma.rs",
            "sphinx from a later Source publication\n",
        )
        .map_err(|error| format!("publish next revision: {error}"))?;
        {
            let catalog = SqliteCatalog::open(root.path(), Duration::from_secs(2))?;
            let mut ready = None;
            for _ in 0..16 {
                retention.wait_completed_after(retention.mark())?;
                ready = catalog.next_terminal_custody(
                    source_scope(),
                    view.epoch,
                    None,
                    None,
                    &mut WorkBudget::with_request(work_limits(), budget()),
                )?;
                if ready.is_none() {
                    break;
                }
            }
            assert!(
                ready.is_none(),
                "terminal custody did not drain before BOOT seal: {ready:?}"
            );
            assert_eq!(
                catalog.exact_history_floor(source_scope(), view.epoch)?,
                view.sequence
            );
        }
        replace_protected_revision(root.path(), &socket, in_source_scope(3), "rev-next")
            .map_err(|error| format!("seal replacement revision: {error}"))?;
        let old_route = producer.resolve_protected_source_head_v1(
            RepoId::new(REPO)?,
            RevisionId::new(REVISION)?,
            &budget(),
        );
        assert!(
            matches!(&old_route, Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::SnapshotUnavailable),
            "old protected route unexpectedly survived replacement: {old_route:?}"
        );
        let new_route = producer.resolve_protected_source_head_v1(
            RepoId::new(REPO)?,
            RevisionId::new("rev-next")?,
            &budget(),
        )?;
        assert_eq!(new_route.view.identity, next_view);
        let retained = producer.resolve_protected_source_view_v1(
            RepoId::new(REPO)?,
            RevisionId::new(REVISION)?,
            view,
            &budget(),
        )?;
        assert_eq!(retained.view.identity, view);
        for (revision, unselected_view) in [(REVISION, next_view), ("rev-next", view)] {
            let refused = producer.resolve_protected_source_view_v1(
                RepoId::new(REPO)?,
                RevisionId::new(revision)?,
                unselected_view,
                &budget(),
            );
            assert!(
                matches!(&refused, Err(NativeUdsError::Refused(error))
                    if error.code == NativeIndexErrorCode::SnapshotUnavailable),
                "unselected revision/view pair was accepted: {refused:?}"
            );
        }
        let foreign_repository = producer.resolve_protected_source_view_v1(
            RepoId::new("another-repository")?,
            RevisionId::new(REVISION)?,
            view,
            &budget(),
        );
        assert!(
            matches!(&foreign_repository, Err(NativeUdsError::Refused(error))
                if error.code == NativeIndexErrorCode::SnapshotUnavailable),
            "foreign repository received the protected view: {foreign_repository:?}"
        );
        let foreign_revision = cli(
            "rev-next",
            "sphinx",
            1,
            Some((&cursor, first.generation.manifest_generation.get())),
        );
        assert!(
            foreign_revision.as_ref().is_err_and(|error| error
                .to_string()
                .contains("QUERY_CURSOR_GENERATION_MISMATCH")),
            "foreign revision accepted the old cursor: {foreign_revision:?}"
        );
        let foreign_generation = cli(REVISION, "sphinx", 1, Some((&cursor, next_view.sequence)));
        assert!(
            foreign_generation.as_ref().is_err_and(|error| error
                .to_string()
                .contains("QUERY_CURSOR_GENERATION_MISMATCH")),
            "foreign generation accepted the old cursor: {foreign_generation:?}"
        );
        let second = cli(
            REVISION,
            "sphinx",
            1,
            Some((&cursor, first.generation.manifest_generation.get())),
        )?;
        assert!(second.next_cursor.is_none());
        let mut found = paths(&first);
        found.extend(paths(&second));
        found.sort_unstable();
        assert_eq!(found, ["src/alpha.rs", "src/beta.rs"]);
        assert_eq!(view_pin_count(root.path(), view.sequence)?, 1);
        // Closing exact admission does not invalidate the old held pin, but
        // it must stop a new CLI process from taking another one.
        let newest = publish_later_file(&producer, next_view, 4, 10, "src/zeta.rs", "zeta only\n")?;
        assert_eq!(newest.sequence, next_view.sequence + 1);
        retention.wait_completed_after(retention.mark())?;
        {
            let catalog = SqliteCatalog::open(root.path(), Duration::from_secs(2))?;
            assert_eq!(
                catalog.exact_history_floor(source_scope(), view.epoch)?,
                next_view.sequence
            );
        }
        let below_floor = cli(REVISION, "sphinx", 1, Some((&cursor, view.sequence)));
        assert!(
            below_floor
                .as_ref()
                .is_err_and(|error| error.to_string().contains("code: SnapshotUnavailable")),
            "CLI opened a new session below the exact floor: {below_floor:?}"
        );
        assert_eq!(view_pin_count(root.path(), view.sequence)?, 1);
        let (released, _) = producer.release_read_session(&pin, &budget())?;
        assert_eq!(released.state, NativeReadSessionState::Released);
        wait_for_reclaimed_view(root.path(), &retention, view)?;
        assert_eq!(view_pin_count(root.path(), view.sequence)?, 0);
        let reclaimed = cli(
            REVISION,
            "sphinx",
            1,
            Some((&cursor, first.generation.manifest_generation.get())),
        );
        assert!(
            reclaimed
                .as_ref()
                .is_err_and(|error| error.to_string().contains("code: SnapshotUnavailable")),
            "reclaimed view remained accessible through the old cursor: {reclaimed:?}"
        );
        let catalog = rusqlite::Connection::open_with_flags(
            root.path().join("catalog/catalog-v1.sqlite"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        let view_present: bool = catalog.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM native_view_v1 WHERE workspace=?1 AND epoch=?2 AND sequence=?3
            )",
            rusqlite::params![
                serde_json::to_vec(&view.workspace)?,
                i64::try_from(view.epoch)?,
                i64::try_from(view.sequence)?,
            ],
            |row| row.get(0),
        )?;
        assert!(
            !view_present,
            "retention left the released exact view registered"
        );
        let retired_bindings: i64 = catalog.query_row(
            "SELECT count(*) FROM native_protected_source_view_v1 WHERE repo=?1 AND revision=?2",
            [REPO, REVISION],
            |row| row.get(0),
        )?;
        assert_eq!(retired_bindings, 0);
        Ok(())
    })();
    let stopped = running.stop();
    checked?;
    stopped
}

#[test]
fn sdk_text_cursor_keeps_its_view_after_a_later_publication_and_retention() -> TestResult {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let (head_view, _files) = seal_protected_head(root.path(), &socket)?;
    let service = read_session_service_with_retention(
        root.path(),
        &socket,
        Duration::from_secs(30),
        Some(newest_view_retention()),
    )?;
    let retention = service.retention_observation();
    service.configure_protected_text_authority(Arc::new(RankedObservationFixture::default()))?;
    let running = NativeServiceGuard::start(service);
    let primary = (|| -> TestResult {
        let client = QuantaIndex::connect_protected_text(
            ConnectOptions::from_native_socket(socket.clone(), ViewSelection::Exact(head_view)),
            fixture_scope(head_view, REVISION)?,
        )?;
        let active = || (RepoId::new(REPO), RevisionId::new(REVISION));
        // A cursor keeps reading its first view after a later publication.
        let (repo, revision) = active();
        let (first_page, first_trace) = client
            .lexical()
            .query()
            .text("sphinx")
            .active(repo?, revision?)
            .top_k(1)
            .execute_observed()
            .map_err(|error| format!("cursor first page: {error:?}"))?;
        use ClientQueryRpcKindV1::{
            NativeOpenReadSession, NativeReadSessionProfile, NativeTextPathPage,
        };
        let trace_keys = |trace: &quanta_index_sdk::ClientLexicalQueryObservationV1| {
            for rpc in &trace.rpcs {
                assert!(rpc.ipc.read_io <= rpc.ipc.decode_call);
                assert!(rpc.ipc.decode_call <= rpc.ipc.total);
                assert!(rpc.ipc.write <= rpc.ipc.total);
            }
            trace
                .rpcs
                .iter()
                .map(|rpc| (rpc.kind, rpc.request_id))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            trace_keys(&first_trace),
            [
                (NativeOpenReadSession, 1),
                (NativeReadSessionProfile, 2),
                (NativeTextPathPage, 3),
            ]
        );
        let cursor = first_page
            .next_cursor
            .clone()
            .ok_or("first file page lacks continuation")?;
        // Two later publications of the same repository move the workspace
        // past the head view. Retention keeps one view per scope, so once it
        // has reclaimed the unpinned middle view, its floor is past the head.
        let producer = NativeUdsClient::new(socket.clone());
        let later_view =
            publish_later_file(&producer, head_view, 3, 9, "src/gamma.rs", "sphinx again\n")?;
        let newest_view =
            publish_later_file(&producer, later_view, 4, 10, "src/zeta.rs", "zeta only\n")?;
        assert_ne!(newest_view, later_view);
        wait_for_reclaimed_view(root.path(), &retention, later_view)?;
        assert_eq!(view_pin_count(root.path(), head_view.sequence)?, 1);
        let foreign = client
            .lexical()
            .query()
            .text("sphinx")
            .pinned(GenerationPin::new(
                RepoId::new(REPO)?,
                RevisionId::new(REVISION)?,
                ManifestGeneration::new(later_view.sequence),
            ))
            .top_k(1)
            .after(cursor.clone())
            .execute();
        assert!(
            matches!(
                &foreign,
                Err(SdkError::Remote {
                    code: SearchPlaneErrorCodeV2::QueryCursorGenerationMismatch,
                    ..
                })
            ),
            "{foreign:?}"
        );
        let foreign_revision = client
            .lexical()
            .query()
            .text("sphinx")
            .active(RepoId::new(REPO)?, RevisionId::new("another-revision")?)
            .top_k(1)
            .after(cursor.clone())
            .execute_observed();
        assert!(
            matches!(
                &foreign_revision,
                Err(SdkError::Remote {
                    code: SearchPlaneErrorCodeV2::QueryCursorGenerationMismatch,
                    ..
                })
            ),
            "{foreign_revision:?}"
        );
        let (second_page, second_trace) = client
            .lexical()
            .query()
            .text("sphinx")
            .pinned(first_page.generation.clone())
            .top_k(1)
            .after(cursor.clone())
            .execute_observed()
            .map_err(|error| format!("cursor second page: {error:?}"))?;
        assert_eq!(trace_keys(&second_trace), [(NativeTextPathPage, 4)]);
        let plain_second = client
            .lexical()
            .query()
            .text("sphinx")
            .pinned(first_page.generation.clone())
            .top_k(1)
            .after(cursor)
            .execute()?;
        assert_eq!(second_page, plain_second);
        assert!(second_page.next_cursor.is_none());
        let mut both = paths(&first_page);
        both.extend(paths(&second_page));
        both.sort_unstable();
        assert_eq!(both, ["src/alpha.rs", "src/beta.rs"]);
        Ok(())
    })();
    let stopped = running.stop();
    primary?;
    stopped
}

#[test]
fn code_search_excerpt_preserves_utf8_byte_offsets_and_context() -> TestResult {
    use quanta_index_contract::native_protocol::NativeCodeSearchMatch;

    const NEEDLE: &str = "BOUNDARYéNEEDLE";
    const NEW_REVISION: &str = "rev-utf8";
    const PATH: &str = "src/utf8.rs";
    // The 120-byte left excerpt edge bisects the leading é.
    let source = format!("é\né{}{}{}é", "a".repeat(116), NEEDLE, "b".repeat(119));
    let authority = Arc::new(RankedObservationFixture {
        additional_revision: Some((NEW_REVISION, PATH, source.clone())),
        ..RankedObservationFixture::default()
    });

    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let (old_view, _files) = seal_protected_head(root.path(), &socket)?;
    let bind = |limits| {
        read_session_service_configured(
            root.path(),
            &socket,
            Duration::from_secs(30),
            None,
            limits,
            test_reclaim_config(),
            NativeReadSessionConfig {
                // The mandatory-page budget excludes the optional order cache.
                text_order_memory: 0,
                ..NativeReadSessionConfig::default()
            },
            |reader| reader,
        )
    };
    let service = bind(work_limits())?;
    let observed = Arc::new(Mutex::new(Vec::<NativeRetainedReadWork>::new()));
    let sink = Arc::clone(&observed);
    service.observe_retained_read_work(Arc::new(move |work| {
        if let Ok(mut log) = sink.lock() {
            log.push(work);
        }
    }))?;
    service.configure_protected_text_authority(authority.clone())?;
    let running = NativeServiceGuard::start(service);
    let checked = (|| -> TestResult<_> {
        let start = 121_u64;
        let end = start + u64::try_from(NEEDLE.len())?;
        assert_eq!(
            source.get(usize::try_from(start)?..usize::try_from(end)?),
            Some(NEEDLE)
        );
        let expected_text = format!("\né{}{}{}", "a".repeat(116), NEEDLE, "b".repeat(119));
        let expected_context_end = end + 119;
        assert_eq!(
            source.get(2..usize::try_from(expected_context_end)?),
            Some(expected_text.as_str())
        );
        assert!(!source.is_char_boundary(1));
        assert!(!source.is_char_boundary(usize::try_from(expected_context_end + 1)?));
        assert_eq!(
            expected_text.len(),
            usize::try_from(expected_context_end - 2)?
        );
        assert_eq!(expected_text.chars().count(), expected_text.len() - 2);
        assert_eq!(NEEDLE.chars().count() + 1, NEEDLE.len());

        let native = NativeUdsClient::new(&socket);
        let view = publish_later_file(&native, old_view, 3, 9, PATH, &source)?;
        replace_protected_revision(root.path(), &socket, in_source_scope(3), NEW_REVISION)?;
        let scope = fixture_scope(view, NEW_REVISION)?;
        let held =
            native.open_protected_text_read_session_v1(scope.clone(), [91; 32], &budget())?;
        let query_text = format!("case:yes content:{NEEDLE}");
        let mut query = native_text_request(&query_text, 4);
        query.syntax = quanta_index_contract::TextQuerySyntax::CodeSearch;
        let page = native.search_protected_text_path_page_v1(
            &held,
            &scope,
            native_text_spec().instance,
            query,
            None,
            &budget(),
        )?;
        assert_eq!(page.ranked.ranking.matched, 1);
        let [hit] = page.ranked.ranking.hits.as_slice() else {
            return Err("UTF-8 CodeSearch returned no unique Native row".into());
        };
        assert_eq!(hit.path, PATH);
        let [
            Some(NativeCodeSearchMatch::Content {
                start: actual_start,
                end: actual_end,
                start_line,
                end_line,
                excerpt: Some(excerpt),
            }),
        ] = page.code_search.as_slice()
        else {
            return Err("Native CodeSearch lost its content witness".into());
        };
        assert_eq!((*actual_start, *actual_end), (start, end));
        assert_eq!((*start_line, *end_line), (2, 2));
        assert_eq!(
            (excerpt.context.start, excerpt.context.end),
            (2, expected_context_end)
        );
        assert_eq!(excerpt.text, expected_text);
        let observation = *observed
            .lock()
            .map_err(|_| "excerpt work observer poisoned")?
            .last()
            .ok_or("excerpt query work was not observed")?;
        assert!(observation.succeeded);
        assert_eq!(observation.session, held.session);
        assert_eq!(observation.rank_share.used, 0);
        let query_bytes = observation.query.bytes;
        assert!(query_bytes > 0);
        let (_released, _) = native.release_read_session(&held, &budget())?;

        let client = QuantaIndex::connect_protected_text(
            ConnectOptions::from_native_socket(socket.clone(), ViewSelection::Exact(view)),
            fixture_scope(view, NEW_REVISION)?,
        )?;
        let result = client
            .lexical()
            .query()
            .text(query_text.as_str())
            .active(RepoId::new(REPO)?, RevisionId::new(NEW_REVISION)?)
            .top_k(4)
            .execute()?;
        let [row] = result.results.as_slice() else {
            return Err("public CodeSearch returned no unique UTF-8 row".into());
        };
        assert_eq!(row.repo_relative_path.as_str(), PATH);
        assert_eq!(
            row.lines,
            Some(quanta_index_contract::LexicalLineRange {
                start_line: 2,
                end_line: 2,
            })
        );
        assert_eq!(
            row.excerpt,
            Some(quanta_index_contract::LexicalMatchExcerpt {
                snippet: expected_text,
                snippet_hit_offset: Some(119),
                highlights: vec![quanta_index_contract::HighlightSpan {
                    start: 119,
                    len: u32::try_from(NEEDLE.len())?,
                }],
            })
        );
        Ok((view, query_bytes))
    })();
    let stopped = running.stop();
    let (view, query_bytes) = checked?;
    stopped?;

    // The same cold Source view needs the complete charged byte allowance.
    // One byte less must refuse the entire page rather than return a partial
    // match or a continuation cursor.
    let reopened_service = bind(WorkLimits {
        bytes: query_bytes - 1,
        ..work_limits()
    })?;
    reopened_service.configure_protected_text_authority(authority)?;
    let reopened = NativeServiceGuard::start(reopened_service);
    let refused = (|| -> TestResult<_> {
        let native = NativeUdsClient::new(&socket);
        let scope = fixture_scope(view, "rev-utf8")?;
        let held =
            native.open_protected_text_read_session_v1(scope.clone(), [92; 32], &budget())?;
        let mut query = native_text_request("case:yes content:BOUNDARYéNEEDLE", 4);
        query.syntax = quanta_index_contract::TextQuerySyntax::CodeSearch;
        let page = native.search_protected_text_path_page_v1(
            &held,
            &scope,
            native_text_spec().instance,
            query,
            None,
            &budget(),
        );
        let _released = native.release_read_session(&held, &budget())?;
        Ok(page)
    })();
    let stopped = reopened.stop();
    let refused = refused?;
    assert!(
        matches!(&refused, Err(NativeUdsError::Refused(error))
            if error.code == NativeIndexErrorCode::ResourceLimited),
        "one byte below the complete excerpt page budget returned {refused:?}"
    );
    stopped
}

/// Run the public file-page cursor through two later publications while its
/// original view is pinned. Each mode owns a fresh copy of the same fixture.
fn sdk_sphinx_pages_with_order_share(
    text_order_memory: u64,
) -> TestResult<(Vec<quanta_index_contract::TextQueryResponse>, [u64; 2])> {
    let root = private_root()?;
    let socket = root.path().join("native.sock");
    let (head_view, _files) = seal_protected_head(root.path(), &socket)?;
    let service = super::super::read_session_service_configured(
        root.path(),
        &socket,
        Duration::from_secs(30),
        Some(newest_view_retention()),
        work_limits(),
        release_bounded_reclaim_config(),
        NativeReadSessionConfig {
            text_order_memory,
            ..NativeReadSessionConfig::default()
        },
        |reader| reader,
    )?;
    let retention = service.retention_observation();
    let observed = Arc::new(Mutex::new(Vec::<NativeRetainedReadWork>::new()));
    let sink = Arc::clone(&observed);
    service.observe_retained_read_work(Arc::new(move |work| {
        if let Ok(mut work_log) = sink.lock() {
            work_log.push(work);
        }
    }))?;
    service.configure_protected_text_authority(Arc::new(RankedObservationFixture::default()))?;
    let running = NativeServiceGuard::start(service);
    let primary = (|| -> TestResult<_> {
        let client = QuantaIndex::connect_protected_text(
            ConnectOptions::from_native_socket(socket.clone(), ViewSelection::Exact(head_view)),
            fixture_scope(head_view, REVISION)?,
        )?;
        let (first, first_trace) = client
            .lexical()
            .query()
            .text("sphinx")
            .active(RepoId::new(REPO)?, RevisionId::new(REVISION)?)
            .top_k(1)
            .execute_observed()?;
        let original = GenerationPin::new(
            RepoId::new(REPO)?,
            RevisionId::new(REVISION)?,
            ManifestGeneration::new(head_view.sequence),
        );
        assert_eq!(first.generation, original);
        assert_eq!(first.rank_unit, TextRankUnit::File);
        assert_eq!(first.window.returned(), 1);
        assert_eq!(
            first.window.candidate_count(),
            quanta_index_contract::CandidateCountV1::Exact(2)
        );
        let cursor = first
            .next_cursor
            .clone()
            .ok_or("first public file page lacks continuation")?;

        let producer = NativeUdsClient::new(socket.clone());
        let middle =
            publish_later_file(&producer, head_view, 3, 9, "src/gamma.rs", "sphinx again\n")?;
        let newest = publish_later_file(&producer, middle, 4, 10, "src/zeta.rs", "zeta only\n")?;
        assert_ne!(newest, middle);
        wait_for_reclaimed_view(root.path(), &retention, middle)?;
        assert_eq!(view_pin_count(root.path(), head_view.sequence)?, 1);

        let before_wrong_revision = observed.lock().map_err(|_| "work observer poisoned")?.len();
        let wrong_revision = client
            .lexical()
            .query()
            .text("sphinx")
            .active(RepoId::new(REPO)?, RevisionId::new("another-revision")?)
            .top_k(1)
            .after(cursor.clone())
            .execute();
        assert!(
            matches!(
                &wrong_revision,
                Err(SdkError::Remote {
                    code: SearchPlaneErrorCodeV2::QueryCursorGenerationMismatch,
                    ..
                })
            ),
            "foreign revision accepted the public cursor: {wrong_revision:?}"
        );
        assert_eq!(
            observed.lock().map_err(|_| "work observer poisoned")?.len(),
            before_wrong_revision,
            "foreign cursor reached a retained read"
        );

        let (second, second_trace) = client
            .lexical()
            .query()
            .text("sphinx")
            .pinned(original)
            .top_k(1)
            .after(cursor)
            .execute_observed()?;
        assert_eq!(second.generation, first.generation);
        assert_eq!(second.rank_unit, TextRankUnit::File);
        assert_eq!(second.window.returned(), 1);
        assert_eq!(
            second.window.candidate_count(),
            quanta_index_contract::CandidateCountV1::Exact(1)
        );
        assert!(second.next_cursor.is_none());
        let mut actual = paths(&first);
        actual.extend(paths(&second));
        actual.sort_unstable();
        assert_eq!(actual, ["src/alpha.rs", "src/beta.rs"]);
        for row in first.results.iter().chain(&second.results) {
            let expected = match row.repo_relative_path.as_str() {
                "src/alpha.rs" => "sphinx of quartz\n",
                "src/beta.rs" => "sphinx riddles\n",
                path => return Err(format!("unexpected sphinx file: {path}").into()),
            };
            assert_eq!(
                row.excerpt.as_ref().map(|excerpt| excerpt.snippet.as_str()),
                Some(expected)
            );
        }
        let work_log = observed
            .lock()
            .map_err(|_poison| "work observer poisoned")?;
        use ClientQueryRpcKindV1::{NativeReadSessionProfile, NativeTextPathPage};
        let observed_rpcs: Vec<_> = first_trace
            .rpcs
            .iter()
            .chain(&second_trace.rpcs)
            .map(|rpc| rpc.kind)
            .filter(|kind| matches!(kind, NativeReadSessionProfile | NativeTextPathPage))
            .collect();
        // The runtime observes both profile and page RPCs. Compare just the
        // page work, correlating observations with the ordered SDK RPC trace.
        assert_eq!(observed_rpcs.len(), work_log.len());
        assert!(work_log.iter().all(|work| work.succeeded));
        let page_work: Vec<_> = observed_rpcs
            .into_iter()
            .zip(work_log.iter())
            .filter_map(|(kind, work)| (kind == NativeTextPathPage).then_some(work))
            .collect();
        let [first_work, second_work] = page_work.as_slice() else {
            return Err(format!("expected two public file pages: {page_work:?}").into());
        };
        assert_eq!(first_work.session, second_work.session);
        // The first page scans all seven admitted Source bodies and makes
        // its excerpt from those bytes. A cached continuation reads only
        // the returned Source and uses that read for both checks and excerpt.
        let first_visits = first_work.query_visits.ok_or("missing first-page visits")?;
        let second_visits = second_work
            .query_visits
            .ok_or("missing continuation visits")?;
        for (work, visits) in [(first_work, first_visits), (second_work, second_visits)] {
            assert!(!visits.overflowed);
            assert_eq!(visits.posting_calls, 0, "{work:?}");
            assert_eq!(visits.posting_hits, 0, "{work:?}");
            assert_eq!(work.rank_share.capacity, text_order_memory);
            assert!(!work.rank_share.invalid);
        }
        let scanned_page_bodies = u64::try_from(CORPUS.len())?;
        assert_eq!(
            first_visits.body_fetches, scanned_page_bodies,
            "{first_work:?}"
        );
        assert_eq!(first_work.rank_share.used, second_work.rank_share.used);
        if text_order_memory == 0 {
            assert_eq!(second_work.rank_share.used, 0);
            assert_eq!(
                second_visits.body_fetches, scanned_page_bodies,
                "{second_work:?}"
            );
        } else {
            assert!((1..=text_order_memory).contains(&second_work.rank_share.used));
            assert_eq!(second_visits.body_fetches, 1, "{second_work:?}");
        }
        Ok((
            vec![first, second],
            [first_work.query.reads, second_work.query.reads],
        ))
    })();
    let stopped = running.stop();
    let pages = primary?;
    stopped?;
    Ok(pages)
}

#[test]
fn sdk_file_pages_match_with_and_without_rank_cache_across_publication() -> TestResult {
    let (uncached, uncached_reads) = sdk_sphinx_pages_with_order_share(0)?;
    let (cached, cached_reads) =
        sdk_sphinx_pages_with_order_share(NativeReadSessionConfig::default().text_order_memory)?;
    assert_eq!(
        uncached_reads[0], cached_reads[0],
        "first page did extra work"
    );
    assert!(
        cached_reads[1] < uncached_reads[1],
        "cached continuation did not skip the re-scan: {cached_reads:?} vs {uncached_reads:?}"
    );
    for (uncached_page, cached_page) in uncached.iter().zip(&cached) {
        assert_eq!(uncached_page.generation, cached_page.generation);
        assert_eq!(uncached_page.rank_unit, cached_page.rank_unit);
        assert_eq!(uncached_page.window, cached_page.window);
        assert_eq!(
            uncached_page.next_cursor.is_some(),
            cached_page.next_cursor.is_some()
        );
        assert_eq!(uncached_page.results, cached_page.results);
        for (uncached_row, cached_row) in uncached_page.results.iter().zip(&cached_page.results) {
            assert_eq!(uncached_row.score.to_bits(), cached_row.score.to_bits());
            assert_eq!(uncached_row.excerpt, cached_row.excerpt);
        }
    }
    Ok(())
}
