//! Opt-in public W0 experiment on the canonical sparse Q03 Source cut.

#[path = "raw_pack_experiment/pinned_publish.rs"]
mod pinned_publish;
#[path = "raw_pack_experiment/query_matrix.rs"]
mod query_matrix;
#[path = "raw_pack_experiment/warm_comparison.rs"]
mod warm_comparison;

use std::{
    fs::{self, DirBuilder, Metadata, OpenOptions},
    io::Write as _,
    os::unix::fs::{DirBuilderExt as _, FileExt as _, MetadataExt as _},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

use quanta_index_contract::index::{CatalogView, SourceCut, ViewRef};
use quanta_index_contract::native_protocol::{
    NativeIndexRequestEnvelope, NativeIndexResponseEnvelope, NativeReadSessionRequest,
    NativeTextPathPageV1, NativeTextPathRankingV1,
};
use quanta_index_contract::{NativeSourceIdentity, RepoId, TextQueryResponse};
use quanta_index_core::index::{
    IndexQueryPort, MemoryLease, MemoryLifetime, ObjectReadFile, ObjectReadIoPort, QueryOutcome,
    QueryReadContext,
};
use quanta_index_lexical::native::{NativeTextReader, PlannedTextRead, TextReadResult};
use quanta_index_storage::{RawSourcePack, RawSourcePackObservation, RawSourcePackSet};

use super::super::protected_revision::anchored_service_with_session_config;
use super::super::{
    FileObjectStore, IndexError, InstanceSpec, NativeIndexErrorCode, NativeIndexRequest,
    NativeIndexResponse, NativeIndexService, NativeReadSessionConfig, NativeServiceGuard,
    NativeUdsClient, NativeUdsError, ObjectRef, OwnerKey, RequestBudgetV1, ResourceNeed,
    TestResult, ViewSelection, WorkBudget, budget, native_text_request, private_root, work_limits,
};
use super::{
    AnchoredTextLayout, CANDIDATE_QUERY, FILES_PER_PUBLICATION, REVISION,
    anchored_service_with_layout, hex, publish_and_seal_batches, resolve_published_source_cut,
    scaling_files, source_open_fixture_witness, verify_inventory_and_delete_non_matching_bodies,
    write_source_open_fixture_witness, write_source_open_refs,
};

const SOURCES: usize = 16_388;
const EXPECTED_POSTING_AUTHENTICATIONS: u64 = 16_386;
const EXPECTED_PAYLOAD_AUTHENTICATIONS: u64 = EXPECTED_POSTING_AUTHENTICATIONS + 1;
const EXPECTED_OWNED_GET_AUTHENTICATIONS: u64 = 2;
const MAX_PACK_BYTES: u64 = 1024 * 1024;
const PACK_CODE_SEARCH_QUERY: &str = "content:rare content:common content:\"::needle\"";

struct Fixture {
    root: tempfile::TempDir,
    socket: PathBuf,
    cut: SourceCut,
    sources: Vec<ObjectRef>,
}

fn choose_pack_byte_cap() -> TestResult<u64> {
    match std::env::var("QIDX_DEC9_03_RAW_PACK_BYTES") {
        Ok(value) => {
            let cap = value.parse::<u64>()?;
            if !(1..=MAX_PACK_BYTES).contains(&cap) {
                return Err("W0 pack byte cap must be between 1 and 1048576".into());
            }
            Ok(cap)
        }
        Err(std::env::VarError::NotPresent) => Ok(MAX_PACK_BYTES),
        Err(error) => Err(error.into()),
    }
}

impl Fixture {
    fn prepare() -> TestResult<Self> {
        Self::prepare_corpus(SOURCES, true)
    }

    fn prepare_corpus(count: usize, remove_nonmatching_bodies: bool) -> TestResult<Self> {
        let root = private_root()?;
        let socket = root.path().join("native.sock");
        let layout = AnchoredTextLayout::SegmentedLayeredV2;
        let sources = publish_and_seal_batches(
            root.path(),
            &socket,
            &REVISION,
            &scaling_files(count),
            FILES_PER_PUBLICATION,
            layout,
        )?;
        assert_eq!(sources.len(), count);
        let cut = resolve_published_source_cut(root.path(), &socket, layout, false)?;
        if remove_nonmatching_bodies {
            verify_inventory_and_delete_non_matching_bodies(root.path(), &sources, cut, count, 5)?;
        } else {
            let store = FileObjectStore::open(root.path().join("native-objects"))?;
            let mut work = WorkBudget::with_request(
                work_limits(),
                RequestBudgetV1::for_duration(std::time::Duration::from_secs(180)),
            );
            super::verify_published_source_owners(&store, &sources, cut.owners, &mut work)?;
        }
        Ok(Self {
            root,
            socket,
            cut,
            sources,
        })
    }

    fn pack(&self, rows: usize) -> TestResult<(RawSourcePackSet, PathBuf)> {
        let byte_cap = choose_pack_byte_cap()?;
        let store_root = self.root.path().canonicalize()?.join("native-objects");
        let store = FileObjectStore::open(&store_root)?;
        let directory = store_root.join("w0-source-packs");
        DirBuilder::new().mode(0o700).create(&directory)?;
        let mut budget = WorkBudget::with_request(
            work_limits(),
            RequestBudgetV1::for_duration(std::time::Duration::from_secs(180)),
        );
        let mut packs = Vec::new();
        let mut remaining = self.sources.as_slice();
        let mut byte_limited_packs = 0_usize;
        let mut largest_pack_bytes = 0_u64;
        let mut total_pack_bytes = 0_u64;
        while !remaining.is_empty() {
            let path = directory.join(format!("{:04}.pack", packs.len()));
            let offered = remaining
                .get(..rows.min(remaining.len()))
                .ok_or("invalid W0 pack row range")?;
            let (pack, consumed) =
                RawSourcePack::prepare_prefix(&store, &path, offered, byte_cap, &mut budget)?;
            byte_limited_packs = byte_limited_packs
                .checked_add(usize::from(consumed < offered.len()))
                .ok_or("byte-limited pack count overflow")?;
            let bytes = pack.encoded_len();
            largest_pack_bytes = largest_pack_bytes.max(bytes);
            total_pack_bytes = total_pack_bytes
                .checked_add(bytes)
                .ok_or("pack bytes overflow")?;
            remaining = remaining
                .get(consumed..)
                .ok_or("packed row count exceeds the Source input")?;
            packs.push(pack);
        }
        let pack_count = packs.len();
        let set = RawSourcePackSet::new(packs, &budget)?;
        self.require_pack_source_coverage(&set)?;
        #[expect(
            clippy::print_stderr,
            reason = "report the completed pack layout before any query"
        )]
        {
            eprintln!(
                "\nq03_raw_pack_layout rows_limit={rows} byte_cap={byte_cap} sources={} packs={pack_count} byte_limited_packs={byte_limited_packs} largest_pack_bytes={largest_pack_bytes} total_pack_bytes={total_pack_bytes}",
                self.sources.len()
            );
        }
        Ok((set, directory.join("0000.pack")))
    }

    fn require_pack_source_coverage(&self, set: &RawSourcePackSet) -> TestResult {
        let mut published = self.sources.clone();
        published.sort_unstable();
        if !set.source_references().eq(published) {
            return Err("pack Source refs differ from the published Source manifest".into());
        }
        Ok(())
    }

    fn assert_rare_rank(&self, view: ViewRef, ranked: &NativeTextPathRankingV1) -> TestResult {
        assert_rank(ranked)?;
        assert_eq!(ranked.ranking.view, view);
        let [hit] = ranked.ranking.hits.as_slice() else {
            return Err("the Source oracle selects exactly one hit".into());
        };
        let ordinal = super::RARE_ORDINAL;
        let source = self.sources.get(ordinal).ok_or("missing rare Source ref")?;
        assert_eq!(hit.owner, super::expected_owner(ordinal)?);
        assert_eq!(hit.source, *source);
        Ok(())
    }
}

#[derive(Default, Debug)]
struct IoCustody {
    live: AtomicU64,
    opened: AtomicU64,
}

#[derive(Debug)]
struct ObservedIo {
    native: Arc<dyn ObjectReadIoPort>,
    custody: Arc<IoCustody>,
    pause: Option<pinned_publish::PackOpenPause>,
}

struct ObservedFile {
    native: Option<Box<dyn ObjectReadFile>>,
    custody: Arc<IoCustody>,
    _memory: Option<MemoryLease>,
}

impl Drop for ObservedFile {
    fn drop(&mut self) {
        // The Native reader closes the real handle and retires its inode pin.
        drop(self.native.take());
        let _previous = self.custody.live.fetch_sub(1, Ordering::AcqRel);
    }
}

impl ObjectReadFile for ObservedFile {
    fn file(&self) -> Result<&fs::File, IndexError> {
        self.native
            .as_ref()
            .ok_or_else(|| IndexError::BackendViolation("pack fixture FD retired".into()))?
            .file()
    }
}

impl ObjectReadIoPort for ObservedIo {
    fn open(
        &self,
        path: &Path,
        budget: &mut WorkBudget,
    ) -> Result<Box<dyn ObjectReadFile>, IndexError> {
        let memory = Self::reserve(budget)?;
        self.admit(self.native.open(path, budget)?, memory)
    }

    fn open_after_path_metadata(
        &self,
        path: &Path,
        expected: &Metadata,
        budget: &mut WorkBudget,
    ) -> Result<Box<dyn ObjectReadFile>, IndexError> {
        let memory = Self::reserve(budget)?;
        self.admit(
            self.native
                .open_after_path_metadata(path, expected, budget)?,
            memory,
        )
    }
}

impl ObservedIo {
    fn reserve(budget: &WorkBudget) -> Result<Option<MemoryLease>, IndexError> {
        let bytes = u64::try_from(size_of::<ObservedFile>())
            .map_err(|_width| IndexError::ResourceLimited)?;
        budget.reserve_memory(bytes, MemoryLifetime::Temporary)
    }

    fn admit(
        &self,
        native: Box<dyn ObjectReadFile>,
        memory: Option<MemoryLease>,
    ) -> Result<Box<dyn ObjectReadFile>, IndexError> {
        let _previous = self.custody.live.fetch_add(1, Ordering::AcqRel);
        let _previous = self.custody.opened.fetch_add(1, Ordering::AcqRel);
        let observed = Box::new(ObservedFile {
            native: Some(native),
            custody: Arc::clone(&self.custody),
            _memory: memory,
        });
        if let Some(pause) = &self.pause {
            pause.after_open()?;
        }
        Ok(observed)
    }
}

pub(in super::super) struct Experiment {
    view: ViewRef,
    cut: SourceCut,
    packs: Arc<RawSourcePackSet>,
    io: OnceLock<Arc<dyn ObjectReadIoPort>>,
    custody: Option<Arc<IoCustody>>,
    observed: Mutex<Vec<RawSourcePackObservation>>,
}

impl Experiment {
    pub(in super::super) fn new(
        packs: RawSourcePackSet,
        view: ViewRef,
        cut: SourceCut,
    ) -> Arc<Self> {
        Self::with_pack_set(Arc::new(packs), view, cut, true)
    }

    fn with_pack_set(
        packs: Arc<RawSourcePackSet>,
        view: ViewRef,
        cut: SourceCut,
        observe: bool,
    ) -> Arc<Self> {
        Arc::new(Self {
            packs,
            view,
            cut,
            io: OnceLock::new(),
            custody: observe.then(|| Arc::new(IoCustody::default())),
            observed: Mutex::new(Vec::new()),
        })
    }

    pub(in super::super) fn wrap(self: &Arc<Self>, inner: NativeTextReader) -> PackTextReader {
        PackTextReader {
            inner,
            experiment: Arc::clone(self),
        }
    }

    pub(in super::super) fn bind_io(&self, service: &NativeIndexService) -> TestResult {
        self.bind_io_with_pause(service, None)
    }

    fn bind_io_with_pause(
        &self,
        service: &NativeIndexService,
        pause: Option<pinned_publish::PackOpenPause>,
    ) -> TestResult {
        let native = service.raw_source_pack_experiment_io();
        let io: Arc<dyn ObjectReadIoPort> = match &self.custody {
            Some(custody) => Arc::new(ObservedIo {
                native,
                custody: Arc::clone(custody),
                pause,
            }),
            None if pause.is_some() => return Err("pack pause requires observed IO".into()),
            None => native,
        };
        self.io
            .set(io)
            .map_err(|_existing| "experiment IO is already bound")?;
        Ok(())
    }

    pub(in super::super) fn live_pack_fds(&self) -> TestResult<u64> {
        let custody = self.custody.as_ref().ok_or("missing pack IO observation")?;
        Ok(custody.live.load(Ordering::Acquire))
    }

    fn start(
        self: &Arc<Self>,
        fixture: &Fixture,
        layout: AnchoredTextLayout,
    ) -> TestResult<NativeIndexService> {
        self.start_with_config(fixture, layout, NativeReadSessionConfig::default())
    }

    fn start_with_config(
        self: &Arc<Self>,
        fixture: &Fixture,
        layout: AnchoredTextLayout,
        config: NativeReadSessionConfig,
    ) -> TestResult<NativeIndexService> {
        let service = anchored_service_with_session_config(
            fixture.root.path(),
            &fixture.socket,
            layout,
            config,
            |inner| self.wrap(inner),
        )?;
        self.bind_io(&service)?;
        Ok(service)
    }
}

pub(in super::super) struct PackTextReader {
    inner: NativeTextReader,
    experiment: Arc<Experiment>,
}

impl IndexQueryPort<PlannedTextRead, TextReadResult> for PackTextReader {
    fn validate_instance(&self, instance: &InstanceSpec) -> Result<(), IndexError> {
        self.inner.validate_instance(instance)
    }

    fn validate_searchable(
        &self,
        owner: OwnerKey,
        source: Option<ObjectRef>,
        context: &mut QueryReadContext<'_>,
    ) -> Result<(), IndexError> {
        self.inner.validate_searchable(owner, source, context)
    }

    fn reservation(&self, request: &PlannedTextRead) -> Result<ResourceNeed, IndexError> {
        self.inner.reservation(request)
    }

    fn query(
        &self,
        request: &PlannedTextRead,
        context: &mut QueryReadContext<'_>,
    ) -> Result<QueryOutcome<TextReadResult>, IndexError> {
        let experiment = &self.experiment;
        if context.ticket.view.identity != experiment.view
            || context.ticket.view.source != experiment.cut
        {
            return Err(IndexError::SnapshotUnavailable);
        }
        let io = experiment.io.get().ok_or_else(|| {
            IndexError::BackendViolation("pack fixture has no admitted object reader".into())
        })?;
        let packed = experiment
            .packs
            .reader(context.objects, io.as_ref(), context.budget)?;
        let outcome = self.inner.query(
            request,
            &mut QueryReadContext {
                ticket: context.ticket,
                instance: context.instance,
                objects: &packed,
                maps: context.maps,
                budget: &mut *context.budget,
            },
        );
        let observation = packed.finish()?;
        if experiment.custody.is_some() {
            experiment
                .observed
                .lock()
                .map_err(|_poisoned| {
                    IndexError::BackendViolation("pack fixture observations poisoned".into())
                })?
                .push(observation);
        }
        outcome
    }
}

struct PublicResult {
    native: NativeTextPathPageV1,
    cli: TextQueryResponse,
}

fn view_pin_count(root: &Path, view: ViewRef) -> TestResult<i64> {
    let connection = rusqlite::Connection::open_with_flags(
        root.join("catalog/catalog-v1.sqlite"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    Ok(connection.query_row(
        "SELECT COUNT(*) FROM native_pin_v1 AS pin
         JOIN native_view_v1 AS catalog_view USING (workspace, epoch, sequence)
         WHERE pin.workspace = ?1 AND pin.epoch = ?2 AND pin.sequence = ?3
           AND catalog_view.identity_digest = ?4",
        rusqlite::params![
            serde_json::to_vec(&view.workspace)?,
            i64::try_from(view.epoch)?,
            i64::try_from(view.sequence)?,
            view.digest.0.as_slice(),
        ],
        |row| row.get(0),
    )?)
}

fn latest(fixture: &Fixture, client: &NativeUdsClient<&Path>) -> TestResult<CatalogView> {
    let latest = client.read_view(
        ViewSelection::Latest {
            workspace: REVISION.source_scope(),
            epoch: 1,
        },
        &budget(),
    )?;
    assert_eq!(latest.source, fixture.cut);
    Ok(latest)
}

fn candidate_open_witness(
    fixture: &Fixture,
    client: &NativeUdsClient<&Path>,
    view: ViewRef,
    manifest_digest: &str,
) -> TestResult<serde_json::Value> {
    let selected = client.read_view(ViewSelection::Exact(view), &budget())?;
    assert_eq!(selected.identity, view);
    assert_eq!(selected.source, fixture.cut);
    let mut witness = source_open_fixture_witness(fixture.root.path(), &selected, manifest_digest)?;
    let fields = witness
        .as_object_mut()
        .ok_or("invalid candidate fixture witness")?;
    let root = fixture.root.path().canonicalize()?;
    let pack_directory = root.join("native-objects/w0-source-packs");
    if pack_directory.canonicalize()? != pack_directory {
        return Err("candidate pack directory resolves elsewhere".into());
    }
    let metadata = fs::symlink_metadata(&pack_directory)?;
    if !metadata.is_dir() {
        return Err("candidate pack directory changed type".into());
    }
    let _previous = fields.insert(
        "pack_directory".into(),
        serde_json::Value::String(
            pack_directory
                .to_str()
                .ok_or("non-UTF-8 pack directory")?
                .to_owned(),
        ),
    );
    let _previous = fields.insert(
        "pack_identity".into(),
        serde_json::json!([metadata.dev(), metadata.ino()]),
    );
    Ok(witness)
}

fn public_pages(
    fixture: &Fixture,
    view: ViewRef,
    layout: AnchoredTextLayout,
    trace_candidate: bool,
) -> TestResult<PublicResult> {
    let client = NativeUdsClient::new(fixture.socket.as_path());
    let pins = view_pin_count(fixture.root.path(), view)?;
    let unscoped = client.open_read_session(ViewSelection::Exact(view), [77; 32], &budget());
    assert!(matches!(unscoped, Err(NativeUdsError::Refused(error))
        if error.code == NativeIndexErrorCode::SnapshotUnavailable));
    let protected = REVISION.ranked_scope(view)?;
    let session =
        client.open_protected_text_read_session_v1(protected.clone(), [77; 32], &budget())?;
    assert!(view_pin_count(fixture.root.path(), view)? > pins);
    let checked = (|| -> TestResult<_> {
        let instance = layout.text_spec().instance;
        let witness = if trace_candidate {
            let manifest_digest = write_source_open_refs(&fixture.sources)?;
            let witness = candidate_open_witness(fixture, &client, view, &manifest_digest)?;
            write_source_open_fixture_witness("BEFORE", &witness)?;
            std::io::stderr()
                .lock()
                .write_all(b"QIDX_DEC8_03_FIRST_PAGE_OPEN_BEGIN\n")?;
            Some((witness, manifest_digest))
        } else {
            None
        };
        let native = client.search_protected_text_path_page_v1(
            &session,
            &protected,
            instance,
            native_text_request(CANDIDATE_QUERY, 4),
            None,
            &budget(),
        );
        if let Some((witness, manifest_digest)) = witness {
            std::io::stderr()
                .lock()
                .write_all(b"QIDX_DEC8_03_FIRST_PAGE_OPEN_END\n")?;
            let after = candidate_open_witness(fixture, &client, view, &manifest_digest)?;
            assert_eq!(after, witness);
            write_source_open_fixture_witness("AFTER", &after)?;
        }
        Ok(native?)
    })();
    let release = client.release_read_session(&session, &budget());
    let native = checked?;
    let _released = release?;
    assert_eq!(view_pin_count(fixture.root.path(), view)?, pins);
    fixture.assert_rare_rank(view, &native.ranked)?;
    let cli = cli_result(fixture, layout, 4)?;
    let [native_hit] = native.ranked.ranking.hits.as_slice() else {
        return Err("expected one protected Native result".into());
    };
    let [cli_hit] = cli.results.as_slice() else {
        return Err("expected one protected CLI result".into());
    };
    assert_eq!(cli.generation.manifest_generation.get(), view.sequence);
    assert_eq!(cli_hit.repo_relative_path.as_str(), native_hit.path);
    assert_eq!(
        cli_hit.native_source,
        Some(NativeSourceIdentity {
            owner: native_hit.owner,
            source: native_hit.source,
        })
    );
    Ok(PublicResult { native, cli })
}

fn cli_result(
    fixture: &Fixture,
    layout: AnchoredTextLayout,
    limit: u32,
) -> TestResult<TextQueryResponse> {
    let instance = hex(layout.text_spec().instance.0);
    let limit = limit.to_string();
    let socket = fixture
        .socket
        .to_str()
        .ok_or("fixture socket is not UTF-8")?;
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let exit = quanta_index_searchctl::run(
        [
            "code-search",
            "--protected",
            "--socket",
            socket,
            "--repo",
            REVISION.repo,
            "--revision",
            REVISION.revision,
            "--instance",
            &instance,
            "--query-text",
            PACK_CODE_SEARCH_QUERY,
            "--top-k",
            &limit,
            "--output",
            "json",
        ],
        &mut stdout,
        &mut stderr,
    );
    if exit != std::process::ExitCode::SUCCESS {
        return Err(format!("pack fixture CLI refused: {}", String::from_utf8(stderr)?).into());
    }
    Ok(serde_json::from_slice(&stdout)?)
}

fn assert_page(actual: &NativeTextPathPageV1, expected: &NativeTextPathPageV1) -> TestResult {
    if actual.ranked != expected.ranked
        || actual.remaining != expected.remaining
        || actual.after != expected.after
        || actual.code_search != expected.code_search
    {
        return Err(format!(
            "public page changed relative to loose Source: expected {expected:?}, got {actual:?}"
        )
        .into());
    }
    assert_rank(&actual.ranked)
}

fn assert_rank(ranked: &NativeTextPathRankingV1) -> TestResult {
    assert_eq!(ranked.ranking.matched, 1);
    assert!(ranked.ranking.exhaustive);
    let [hit] = ranked.ranking.hits.as_slice() else {
        return Err("the source oracle selects exactly one hit".into());
    };
    assert_eq!(hit.path, "src/f00011.rs");
    assert_eq!(ranked.repositories, [RepoId::new(REVISION.repo)?]);
    Ok(())
}

fn choose_rows() -> TestResult<usize> {
    let Some(value) = std::env::var_os("QIDX_DEC9_03_RAW_PACK_ROWS") else {
        return Ok(128);
    };
    let rows: usize = value
        .to_str()
        .ok_or("pack row setting is not UTF-8")?
        .parse()?;
    if !matches!(rows, 64 | 128 | 256) {
        return Err("pack row setting must be 64, 128 or 256".into());
    }
    Ok(rows)
}

fn assert_sparse_source_authentications(observation: RawSourcePackObservation) {
    // The Literal anchor supplies an already authenticated Source to the merge.
    // The remaining common-term owners use deferred payload visits. Body
    // verification and result projection each use one owned get.
    assert_eq!(
        observation.owned_get_authenticated,
        EXPECTED_OWNED_GET_AUTHENTICATIONS,
    );
    assert_eq!(
        observation.authenticated,
        EXPECTED_PAYLOAD_AUTHENTICATIONS + EXPECTED_OWNED_GET_AUTHENTICATIONS,
    );
    assert_eq!(observation.slot_reads, observation.authenticated);
    // Every successful visit reads the pack header and its manifest entry.
    assert_eq!(observation.manifest_reads, 2 * observation.slot_reads);
}

#[test]
#[ignore = "W0 isolated 16,388-source SDK/CLI raw pack correctness and open measurement"]
fn layered_16388_public_raw_source_pack_matches_loose() -> TestResult {
    let fixture = Fixture::prepare()?;
    let layout = AnchoredTextLayout::SegmentedLayeredV2;
    let service = anchored_service_with_layout(fixture.root.path(), &fixture.socket, layout)?;
    let running = NativeServiceGuard::start(service);
    let loose = (|| -> TestResult<_> {
        let client = NativeUdsClient::new(fixture.socket.as_path());
        let view = latest(&fixture, &client)?.identity;
        Ok((view, public_pages(&fixture, view, layout, false)?))
    })();
    running.stop()?;
    let (view, loose) = loose?;

    let rows = choose_rows()?;
    let (packs, first_pack) = fixture.pack(rows)?;
    let experiment = Experiment::new(packs, view, fixture.cut);
    let running = NativeServiceGuard::start(experiment.start(&fixture, layout)?);
    let resources = running.resources.clone();
    let checked = (|| -> TestResult {
        let trace_candidate = std::env::var_os("QIDX_DEC8_03_SOURCE_OPEN_TRACE").as_deref()
            == Some(std::ffi::OsStr::new("1"));
        let packed = public_pages(&fixture, view, layout, trace_candidate)?;
        let observed = experiment
            .observed
            .lock()
            .map_err(|_poisoned| "pack observations poisoned")?;
        let [first, remaining @ ..] = observed.as_slice() else {
            return Err("public query did not use the pack reader".into());
        };
        #[expect(
            clippy::print_stderr,
            reason = "return the exact candidate open numerator to the central census"
        )]
        {
            let state = fs::metadata(fixture.root.path())?;
            eprintln!(
                "q03_public_raw rows={rows} view={} source_cut={} state_device={} state_inode={} authenticated={} leaf_opens={} manifest_reads={} slot_reads={} wire_bytes={} owned_get_authenticated={}",
                hex(view.digest.0),
                hex(fixture.cut.input_context_digest()?.0),
                state.dev(),
                state.ino(),
                first.authenticated,
                first.leaf_opens,
                first.manifest_reads,
                first.slot_reads,
                first.wire_bytes,
                first.owned_get_authenticated,
            );
        }
        assert_page(&packed.native, &loose.native)?;
        assert_eq!(packed.cli, loose.cli);

        assert!(
            !remaining.is_empty(),
            "expected a protected CLI adapter call"
        );
        assert_sparse_source_authentications(*first);
        assert!(first.leaf_opens > 0);
        let custody = experiment
            .custody
            .as_ref()
            .ok_or("missing pack IO observation")?;
        assert_eq!(experiment.live_pack_fds()?, 0);
        assert_eq!(
            custody.opened.load(Ordering::Acquire),
            observed.iter().map(|row| row.leaf_opens).sum::<u64>()
        );
        drop(observed);
        reject_corrupt_sources_in_order(&fixture, &experiment, layout, &first_pack)
    })();
    let stopped = running.stop();
    checked.and(stopped)?;
    let state = resources.observe()?;
    assert_eq!(state.live_memory_bytes, 0, "{state:?}");
    assert_eq!(state.retained_memory_bytes, 0, "{state:?}");
    assert_eq!(state.pending_escape_bytes, 0, "{state:?}");
    Ok(())
}

fn reject_corrupt_sources_in_order(
    fixture: &Fixture,
    experiment: &Experiment,
    layout: AnchoredTextLayout,
    path: &Path,
) -> TestResult {
    // The last Source in the second pack belongs to the common term. Mutate
    // its wire after file admission with unchanged size and inode.
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path.with_file_name("0001.pack"))?;
    let offset = file
        .metadata()?
        .len()
        .checked_sub(1)
        .ok_or("empty fixture pack")?;
    let mut last = [0u8; 1];
    file.read_exact_at(&mut last, offset)?;
    let [prior] = last;
    file.write_all_at(&[prior ^ 1], offset)?;
    file.sync_all()?;
    drop(file);

    let late = corrupt_page_observation(
        fixture,
        experiment,
        layout,
        78,
        "object digest or size mismatch",
    )?;
    assert!(late.authenticated > 0);

    // Leave the later wire corrupt and remove the file for the earlier
    // owners. The earlier corruption must win before either pack is opened.
    fs::rename(path, path.with_extension("removed"))?;
    let earlier = corrupt_page_observation(
        fixture,
        experiment,
        layout,
        79,
        "referenced source pack is absent",
    )?;
    assert_eq!(earlier, RawSourcePackObservation::default());
    Ok(())
}

fn corrupt_page_observation(
    fixture: &Fixture,
    experiment: &Experiment,
    layout: AnchoredTextLayout,
    nonce: u8,
    expected_error: &str,
) -> TestResult<RawSourcePackObservation> {
    let client = NativeUdsClient::new(fixture.socket.as_path());
    let pins = view_pin_count(fixture.root.path(), experiment.view)?;
    let prior = experiment
        .observed
        .lock()
        .map_err(|_poisoned| "pack observations poisoned")?
        .len();
    let protected = REVISION.ranked_scope(experiment.view)?;
    let session =
        client.open_protected_text_read_session_v1(protected.clone(), [nonce; 32], &budget())?;
    let envelope = NativeIndexRequestEnvelope {
        request_id: u64::from(nonce),
        payload: NativeIndexRequest::ReadSession(
            NativeReadSessionRequest::SearchProtectedTextPathPageV1 {
                session: session.session,
                instance: layout.text_spec().instance,
                query: native_text_request(CANDIDATE_QUERY, 4),
                after: None,
                scope: protected.repository_revision_digest()?,
                options: Default::default(),
            },
        ),
    };
    // Inspect the first single reply on the wire, before SDK error conversion.
    let reply: Result<NativeIndexResponseEnvelope, _> =
        quanta_index_ipc::send_request_with_budget(&fixture.socket, &envelope, &budget());
    let _released = client.release_read_session(&session, &budget())?;
    let reply = reply?;
    assert_eq!(reply.request_id, envelope.request_id);
    let NativeIndexResponse::Error(refusal) = reply.payload else {
        return Err("mapped Source corruption must refuse the whole page".into());
    };
    assert_eq!(refusal.code, NativeIndexErrorCode::CorruptObject);
    assert!(refusal.message.contains(expected_error), "{refusal}");
    assert_eq!(view_pin_count(fixture.root.path(), experiment.view)?, pins);
    assert_eq!(experiment.live_pack_fds()?, 0);
    let observed = experiment
        .observed
        .lock()
        .map_err(|_poisoned| "pack observations poisoned")?;
    let Some([observation]) = observed.get(prior..) else {
        return Err("corrupt page must produce one pack observation".into());
    };
    Ok(*observation)
}
