//! Explicit opt-in native incremental service. This does not alter the
//! existing daemon routes or write the legacy index formats.

use std::{
    collections::BTreeSet,
    ffi::{OsStr, OsString},
    fs::{self, OpenOptions},
    io::{ErrorKind, Read as _, Write as _},
    os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Component, Path, PathBuf},
    sync::{
        Arc, OnceLock, Weak,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::{Context as _, Result};
#[path = "native_protected_source_resolve.rs"]
mod protected_source_resolve;
mod request;
#[path = "native_retirement_gate_v2.rs"]
mod retirement_gate_v2;
mod service;
#[path = "native_source_route_seal.rs"]
mod source_route_seal;
mod source_scrub_page;
mod source_scrub_schedule;
use quanta_index_catalog::{SqliteCatalog, WalReclaimOutcome};
use quanta_index_contract::{
    SemanticQueryRequest, TextQueryRequest,
    index::{
        IndexInstanceId, OperationKey, OperationStatus, OwnerKey, SubmitOutcome, ViewRef,
        ViewSelection,
    },
    native_protocol::{
        MAX_NATIVE_TEXT_TOP_K, NativeFilePathEntry, NativeIndexErrorCode, NativeIndexResponse,
        NativeIndexWireError, NativeLiteralHit, NativeLiteralPage, NativePathPage,
        NativeTextMatchesRequest,
    },
};
use quanta_index_core::index::{
    BootstrapRef, IndexError, InputDomain, MAX_RECLAIM_DRAIN_PAGE, MemoryLifetime, ObjectRef,
    QueryCoverage, QueryOutcome, SourceRecordOwner, WorkBudget, WorkLimits, decode_member_binding,
    effort::{ReservationGuard, ResourceNeed},
    member_map_key, owner_map_key,
    ports::{
        CatalogGenesisPort, CatalogReadPort, ImmutableObjectPort, ObjectReadIoPort,
        OperationInspectAccess, PersistentMapPort,
    },
    validate_read_ticket_lease,
};
use quanta_index_core::{
    CoreError, PROCESS_RSS_CEILING_EXCEEDED_CODE, ProcessMemoryProbePort, RequestBudgetV1,
};
use quanta_index_ipc::{
    IpcServerCounters, ServerAdmissionPolicy, ShutdownHandle, SocketAccessPolicy, UdsServer,
};
use quanta_index_kernel::{
    AdapterDescriptor, AdapterRegistry, Kernel, KernelServices, QueryAdapterRegistry,
    with_loaded_profile_v1,
};
#[cfg(any(test, feature = "native-test-fixtures"))]
use quanta_index_lexical::native::{NativeLiteralIndex, NativeLiteralReader};
use quanta_index_lexical::{
    native::{
        LiteralPage, LiteralReadRequest, NativeTextMatchResult, PlannedTextRead, TextReadResult,
    },
    planner::LexicalPlanner,
};
use quanta_index_repomap::native::{FilePathPage, PathReadRequest};
#[cfg(any(test, feature = "native-test-fixtures"))]
use quanta_index_repomap::native::{NativeFileMap, NativePathReader};
use quanta_index_searchd::app::{
    runtime::{RuntimeRetirementPort, StateRootLease},
    state_format::STATE_ROOT_LEASE_FILE_NAME,
    state_root_quota::STOCK_SQLITE_TEMP_DIR_NAME,
};
use quanta_index_semantic::native::{
    EmbeddingRecipe, ReadContext as SemanticReadContext, SearchResult, SemanticReadRequest,
    require_lance_writable,
};
use quanta_index_storage::{
    FileObjectStore, FileScratchSpace, ManagedObjectIo, ObjectIoObservation,
};
pub(crate) use source_scrub_schedule::NativeSourceScrubConfig;

pub use crate::native_auto_signals::{
    NativeAutoSignalConfig, NativeAutoSignals, NativeInteractionActivity,
    NativeInteractionActivityPort,
};
pub use crate::native_interaction::NativeInteractionRecorder;
use crate::native_progress_observation::NativeProgressClose as _;
pub use crate::native_progress_observation::{
    NativeProgressKind, NativeProgressMark, NativeProgressObservation, NativeProgressWaitError,
};
pub use crate::native_provider_signals::{NativeProviderPoolSignals, NativeProviderSignalPort};
pub use crate::native_pump::{
    FixedPumpPolicy, NativePumpConfig, NativePumpDecision, NativePumpObservation, NativePumpPolicy,
    NativePumpScope,
};
pub use crate::native_read_sessions::{NativeReadSessionConfig, NativeTextOrderShareUsage};
pub use crate::native_reclaim_driver::{NativeReclaimConfig, NativeReclaimStep};
pub use crate::native_reclaim_observation::{
    NATIVE_RECLAIM_STALL_PASSES, NativeReclaimMark, NativeReclaimObservation, NativeReclaimProgress,
};
pub use crate::native_release_deadline::{
    NATIVE_RELEASE_RECLAIM_DEADLINE, NativeReleaseDeadlineError, validate_release_reclaim_deadline,
};
pub use crate::native_resources::{
    NativeClassSnapshot, NativeResourceObservation, NativeResourcePlan, NativeResourceSnapshot,
};
pub use crate::native_retention::{NativeRetentionConfig, NativeRetentionScope};
pub use crate::native_retention_observation::{
    NATIVE_RETENTION_STALL_PASSES, NativeRetentionMark, NativeRetentionObservation,
    NativeRetentionReleases, NativeRetentionTurns,
};
pub use crate::native_semantic_result::ScopedNativeSemanticResult;
pub use crate::native_text_result::ScopedNativeTextResult;
pub use crate::native_wal_reclaim::NativeWalReclaimPolicy;
pub use crate::native_worker::{
    NativeLaneSnapshot, NativeWorkerObservation, NativeWorkerSnapshot, NativeWorkerStatus,
};
use crate::{
    native_catalog_retirement::NativeCatalogRetirement,
    native_object_read_io::NativeObjectReadIo,
    native_object_reclaim_io::NativeObjectReclaimIo,
    native_object_write_io::NativeObjectWriteIo,
    native_provider_custody::NativeProviderExecutionCustody,
    native_pump::{NativeOwnedPump, NativePumpServices},
    native_reclaim_driver::reclaim_one_step,
    native_resources::{NativeClassScheduler, NativeResourceClass, NativeResourceLedger},
    native_scratch_io::NativeScratchIo,
    native_work_diagnostic::{self, DiscardFailureStage},
    native_worker::{DIRECT_ENRICHMENT_DISPATCH_LIMIT, NativeOperationWorker},
    publication_file_capacity::{
        InodeObservation, PublicationFileCapacity, RecoveryReadMemoryV1,
        RecoveryReadRootRegistrationV1,
    },
    publication_inventory::{
        PublicationBootInventoryLimits, seed_publication_capacity_admitted_stock_catalog_v1,
        seed_publication_capacity_stock_catalog,
    },
};
pub use quanta_index_catalog::CatalogWriterCachePolicy;
pub use source_scrub_page::{NativeSourceScrubCursor, NativeSourceScrubPage};

const PROTECTED_CORE_DISPATCH_SLOTS: usize = 2;

#[cfg(test)]
#[path = "native/dense_install_tests.rs"]
mod dense_install_tests;

fn native_server_admission() -> Result<ServerAdmissionPolicy> {
    let dispatch_slots = DIRECT_ENRICHMENT_DISPATCH_LIMIT
        .checked_add(PROTECTED_CORE_DISPATCH_SLOTS)
        .ok_or(IndexError::ResourceLimited)?;
    Ok(ServerAdmissionPolicy::new(
        64,
        dispatch_slots,
        dispatch_slots,
        Duration::from_secs(10),
        Duration::from_secs(120),
        Duration::from_secs(30),
    )?)
}

// One bounded GC step may decode a 1 MiB catalog registration and stream a
// 16 MiB object with a second physical recheck. The extra 64 KiB is the
// store's streaming hash buffer. These are logical service reservations,
// not a measured RSS or disk ceiling.
const GC_STEP_MIN_MEMORY_BYTES: u64 = 4_259_840;
const GC_STEP_MIN_IO_BYTES: u64 = 67_108_864;
// Service boot owns marker, scratch and Catalog recovery before foreground
// requests exist. One recovery page can inspect 256 open intents and retired
// locks, 32 sessions and up to 256 pins. Leave bounded room for scratch
// retirement; a larger dirty backlog fails closed under this original boot
// request instead of borrowing the caller's foreground per-request limits.
const NATIVE_BOOT_WORK_LIMITS: WorkLimits = WorkLimits {
    reads: 16_384,
    writes: 2_048,
    bytes: 134_217_728,
    mutations: 2_048,
};
pub use quanta_index_contract::index::{
    NATIVE_INDEX_STATE_MARKER_CONTENT as NATIVE_MARKER_CONTENT,
    NATIVE_INDEX_STATE_MARKER_NAME as NATIVE_MARKER_NAME,
};
const PRIOR_NATIVE_MARKER_NAMES: [&str; 19] = [
    ".native-index-v1",
    ".native-index-v2",
    ".native-index-v3",
    ".native-index-v4",
    ".native-index-v5",
    ".native-index-v6",
    ".native-index-v7",
    ".native-index-v8",
    ".native-index-v9",
    ".native-index-v10",
    ".native-index-v11",
    ".native-index-v12",
    ".native-index-v13",
    ".native-index-v14",
    ".native-index-v15",
    ".native-index-v16",
    ".native-index-v17",
    ".native-index-v18",
    ".native-index-v19",
];

fn resolved_socket_entry(socket: &Path) -> Result<PathBuf> {
    let name = socket
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("native socket has no file name"))?;
    let mut parent = socket
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut missing: Vec<OsString> = Vec::new();
    loop {
        match fs::canonicalize(parent) {
            Ok(mut resolved) => {
                for component in missing.into_iter().rev() {
                    if component.as_os_str() != OsStr::new(".") {
                        resolved.push(component);
                        match fs::canonicalize(&resolved) {
                            Ok(existing) => resolved = existing,
                            Err(error) if error.kind() == ErrorKind::NotFound => {}
                            Err(error) => return Err(error.into()),
                        }
                    }
                }
                resolved.push(name);
                return Ok(resolved);
            }
            Err(error) if error.kind() == ErrorKind::NotFound && parent != Path::new(".") => {
                let component = parent
                    .components()
                    .next_back()
                    .ok_or_else(|| anyhow::anyhow!("native socket parent is invalid"))?;
                match component {
                    Component::Normal(_) | Component::CurDir => {
                        missing.push(component.as_os_str().to_os_string());
                    }
                    Component::ParentDir => {
                        return Err(anyhow::anyhow!(
                            "native socket has unresolved parent traversal"
                        ));
                    }
                    Component::RootDir | Component::Prefix(_) => return Err(error.into()),
                }
                parent = parent
                    .parent()
                    .filter(|path| !path.as_os_str().is_empty())
                    .unwrap_or_else(|| Path::new("."));
            }
            Err(error) => return Err(error.into()),
        }
    }
}

// One entry policy shared by startup and the existing-root admitted reader.
fn native_layout_entry_allowed(
    name: &OsStr,
    is_directory: bool,
    is_socket: bool,
    selected_socket: bool,
    initialized: bool,
    stock_sqlite: bool,
) -> bool {
    name == STATE_ROOT_LEASE_FILE_NAME
        || name == NATIVE_MARKER_NAME
        || stock_sqlite && is_directory && name == STOCK_SQLITE_TEMP_DIR_NAME
        || initialized
            && is_directory
            && (name == "catalog" || name == "native-objects" || name == "native-scratch-v1")
        || initialized && selected_socket && is_socket
}

fn check_native_layout(
    root: &Path,
    socket_entry: &Path,
    initialized: bool,
    stock_sqlite: bool,
) -> Result<()> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        let kind = entry.file_type()?;
        if !native_layout_entry_allowed(
            &name,
            kind.is_dir(),
            kind.is_socket(),
            entry.path() == socket_entry,
            initialized,
            stock_sqlite,
        ) {
            return Err(anyhow::anyhow!(
                "native index root contains foreign entry: {}",
                entry.path().display()
            ));
        }
        if name == STOCK_SQLITE_TEMP_DIR_NAME {
            let metadata = entry.metadata()?;
            if !metadata.is_dir()
                || metadata.uid() != rustix::process::geteuid().as_raw()
                || metadata.mode() & 0o7777 != 0o700
            {
                return Err(anyhow::anyhow!(
                    "stock SQLite temp directory must be owned and private"
                ));
            }
        }
    }
    Ok(())
}

fn check_native_layout_admitted(
    root: &Path,
    socket_entry: &Path,
    stock_sqlite: bool,
    io: &crate::publication_file_capacity::ExistingTreeReadIoV1,
    budget: &mut WorkBudget,
) -> Result<()> {
    use quanta_index_core::{ExistingTreeEntryKindV1 as Kind, ExistingTreeMetadataIoPortV1 as _};
    io.visit_directory_v1(root, budget, &mut |name, kind, _bytes, budget| {
        budget.checkpoint()?;
        let selected_socket =
            socket_entry.parent() == Some(root) && socket_entry.file_name() == Some(name);
        if !native_layout_entry_allowed(
            name,
            kind == Kind::Directory,
            kind == Kind::Socket,
            selected_socket,
            true,
            stock_sqlite,
        ) {
            return Err(IndexError::RebuildRequired.into());
        }
        Ok(())
    })?;
    Ok(())
}

fn open_native_format(
    root: &Path,
    socket_entry: &Path,
    stock_sqlite: bool,
    physical: &Arc<PublicationFileCapacity>,
    startup: &mut WorkBudget,
) -> Result<()> {
    for prior in PRIOR_NATIVE_MARKER_NAMES {
        match fs::symlink_metadata(root.join(prior)) {
            Ok(_) => {
                return Err(anyhow::anyhow!(
                    "prior native index state requires an explicit rebuild or new incarnation"
                ));
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    let marker = root.join(NATIVE_MARKER_NAME);
    match fs::symlink_metadata(&marker) {
        Ok(metadata) => {
            if !metadata.file_type().is_file()
                || metadata.permissions().mode() & 0o7777 != 0o600
                || metadata.uid() != fs::metadata(root)?.uid()
                || metadata.nlink() != 1
            {
                return Err(anyhow::anyhow!(
                    "native index marker is not a private regular file"
                ));
            }
            let mut content = Vec::new();
            let owner = NativeObjectReadIo::new(Arc::clone(physical)).open(&marker, startup)?;
            let _marker_bytes_read = owner.file()?.take(64).read_to_end(&mut content)?;
            if content != NATIVE_MARKER_CONTENT {
                return Err(anyhow::anyhow!("native index marker version mismatch"));
            }
            check_native_layout(root, socket_entry, true, stock_sqlite)?;
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            check_native_layout(root, socket_entry, false, stock_sqlite)?;
            let mut ticket = physical.begin_native_create(&marker)?;
            ticket.reserve_end(u64::try_from(NATIVE_MARKER_CONTENT.len())?)?;
            ticket.creation_started()?;
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&marker)?;
            let written = (|| -> Result<()> {
                ticket.observe_native_fd(InodeObservation::from_file(&file)?)?;
                file.write_all(NATIVE_MARKER_CONTENT)?;
                ticket.observe_native_fd(InodeObservation::from_file(&file)?)?;
                file.sync_all()?;
                let _retained =
                    ticket.settle_after_native_sync(InodeObservation::from_file(&file)?, None)?;
                Ok(())
            })();
            let observed = InodeObservation::from_file(&file);
            if let Err(error) = crate::owned_fd_close::close_owned_file(file) {
                physical.mark_close_unwitnessed();
                return Err(anyhow::anyhow!("close native marker: {error}"));
            }
            match written {
                Ok(()) => ticket.confirmed_native_fd_retired()?,
                Err(error) => {
                    if let Ok(observed) = observed {
                        ticket.confirmed_unsynced_native_fd_retired(observed)?;
                    }
                    return Err(error);
                }
            }
        }
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

pub use crate::native_stub_certificate_projection_v1::StubGrammarPolicy;

/// Cloneable, read-only access to the same rank-share ledger used by page
/// execution. A service can hand this to its telemetry owner before `run`.
#[derive(Clone)]
pub struct NativeTextOrderShareObservation {
    sessions: Weak<OnceLock<Arc<crate::native_read_sessions::NativeReadSessions>>>,
}

impl NativeTextOrderShareObservation {
    /// `None` means read-session custody has not been configured.
    #[must_use]
    pub fn observe(&self) -> Option<NativeTextOrderShareUsage> {
        let sessions = self.sessions.upgrade()?;
        sessions
            .get()
            .map(|sessions| sessions.text_order_share_usage())
    }
}

/// Operational telemetry: the logical work one retained read-session query
/// charged.
///
/// The counters are the same `WorkUsage` the request's `WorkLimits` are
/// enforced against, so they report exactly what admission saw. `query` is
/// the request's query budget: planning, member and Source reads, scanning
/// and result projection. `custody` is its session gate: session lookup,
/// ticket validation and admission.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeRetainedReadWork {
    pub session: quanta_index_contract::native_protocol::NativeReadSessionId,
    pub query: quanta_index_core::index::WorkUsage,
    pub custody: quanta_index_core::index::WorkUsage,
    /// Producer-bound posting cursor advances and successful immutable body
    /// reads. An observed zero is meaningful for instrumented lexical routes.
    pub query_visits: Option<quanta_index_core::index::QueryVisitUsage>,
    /// Global rank-share charge when this query completed. Concurrent pages
    /// may change it; use the observation handle for Release/expiry samples.
    pub rank_share: NativeTextOrderShareUsage,
    /// Whether the query produced its reply rather than a refusal.
    pub succeeded: bool,
}

/// Receiver of [`NativeRetainedReadWork`] telemetry; see
/// [`NativeIndexService::observe_retained_read_work`].
pub type NativeRetainedReadWorkObserver = Arc<dyn Fn(NativeRetainedReadWork) + Send + Sync>;

pub(super) struct NativeDispatcher {
    pub(super) retirement_approval: Option<NativeRetirementAuthorityV2>,
    pub(super) read_sessions: Arc<OnceLock<Arc<crate::native_read_sessions::NativeReadSessions>>>,
    pub(super) dsl_corpus_cache: crate::native_read_session_transport::NativeDslCorpusCache,
    pub(super) kernel: Arc<Kernel<SqliteCatalog>>,
    pub(super) catalog: Arc<SqliteCatalog>,
    pub(super) literal_queries: QueryAdapterRegistry<LiteralReadRequest, LiteralPage>,
    pub(super) path_queries: QueryAdapterRegistry<PathReadRequest, FilePathPage>,
    pub(super) repository_path_queries: QueryAdapterRegistry<
        quanta_index_repomap::native::RepositoryPathReadRequest,
        quanta_index_repomap::native::RepositoryFilePathPage,
    >,
    pub(super) text_queries: QueryAdapterRegistry<PlannedTextRead, TextReadResult>,
    pub(super) text_match_queries:
        QueryAdapterRegistry<NativeTextMatchesRequest, NativeTextMatchResult>,
    pub(super) history_queries: QueryAdapterRegistry<
        quanta_index_search_plane::native_history::PlannedNativeHistoryReadV1,
        quanta_index_search_plane::native_history::NativeHistoryQueryResultV1,
    >,
    pub(super) semantic_queries: QueryAdapterRegistry<SemanticReadRequest, SearchResult>,
    pub(super) objects: Arc<FileObjectStore>,
    pub(super) limits: WorkLimits,
    pub(super) worker: Arc<NativeOperationWorker>,
    pub(super) resources: Arc<NativeResourceLedger>,
    pub(super) control_scheduler: Arc<NativeClassScheduler>,
    pub(super) pump_control_scheduler: Arc<NativeClassScheduler>,
    pub(super) interactive_scheduler: Arc<NativeClassScheduler>,
    pub(super) enrichment_scheduler: Arc<NativeClassScheduler>,
    pub(super) control_need: ResourceNeed,
    pub(super) interactive_need: ResourceNeed,
    pub(super) enrichment_need: ResourceNeed,
    pub(super) effort: OnceLock<crate::native_effort_ports::NativeEffortConfiguration>,
    pub(super) graph: OnceLock<
        QueryAdapterRegistry<
            quanta_index_contract::native_protocol::NativeGraphQuery,
            quanta_index_repomap::native::GraphPage,
        >,
    >,
    pub(super) installation_config_sha256: OnceLock<quanta_index_contract::index::Digest>,
    pub(super) overlay: OnceLock<Arc<crate::native_overlay::NativeOverlay>>,
    pub(super) retained_read_work: OnceLock<NativeRetainedReadWorkObserver>,
    pub(super) stub_ast:
        OnceLock<Arc<dyn quanta_index_lexical::native::stub::StubAstCertificatePort>>,
    pub(super) interaction: OnceLock<Arc<crate::native_interaction::NativeInteractionRecorder>>,
    pub(super) root_lease: Arc<StateRootLease>,
    physical: Arc<PublicationFileCapacity>,
    pub(super) io: Arc<NativeScratchIo>,
    wal_checkpoint_bytes: u64,
    pub(super) process_memory_admission: Option<Arc<NativeProcessMemoryAdmission>>,
}

impl NativeDispatcher {
    pub(super) fn search_semantic(
        &self,
        selection: ViewSelection,
        instance: IndexInstanceId,
        query: SemanticQueryRequest,
        budget: &mut WorkBudget,
    ) -> Result<ScopedNativeSemanticResult, IndexError> {
        if query.lexical_scope.is_some() {
            return self.search_semantic_scoped(selection, instance, query, budget);
        }
        let top_k = query.top_k;
        let prepared = {
            let control = ReservationGuard::try_acquire(
                Arc::clone(&self.control_scheduler),
                self.control_need,
            )
            .ok_or_else(|| self.control_scheduler.denial())?;
            budget.bind_memory_scope(control.memory_scope());
            self.kernel.prepare_query(
                &self.semantic_queries,
                selection,
                instance,
                query.into(),
                budget,
            )?
        };
        let need = prepared.required_resources();
        let Some(reservation) =
            ReservationGuard::try_acquire(Arc::clone(&self.interactive_scheduler), need)
        else {
            let denial = self.interactive_scheduler.denial();
            prepared.abort()?;
            return Err(denial);
        };
        let result = if need.provider_units > 0 {
            let custody = NativeProviderExecutionCustody::new_with_owner(
                reservation,
                self.root_lease.clone(),
            )?;
            let outcome =
                prepared.execute_with_provider_custody(custody.reservation(), &custody.port())?;
            native_semantic_result(outcome, instance, top_k, |bytes, lifetime| {
                budget.reserve_memory(bytes, lifetime)
            })?
        } else {
            let outcome = prepared.execute(&reservation)?;
            native_semantic_result(outcome, instance, top_k, |bytes, lifetime| {
                budget.reserve_memory(bytes, lifetime)
            })?
        };
        budget.checkpoint()?;
        Ok(result)
    }

    pub(super) fn search_literal(
        &self,
        selection: ViewSelection,
        instance: IndexInstanceId,
        literal: Vec<u8>,
        after: Option<Vec<u8>>,
        limit: u32,
        budget: &mut WorkBudget,
    ) -> Result<ScopedNativeLiteralPage, IndexError> {
        if after.is_some() && !matches!(selection, ViewSelection::Exact(_)) {
            return Err(IndexError::InvalidInput(
                "literal continuation requires an exact view".into(),
            ));
        }
        let request = LiteralReadRequest {
            literal,
            after,
            limit,
        };
        request.validate()?;
        let requested_after = request
            .after
            .as_deref()
            .map(<[u8; 32]>::try_from)
            .transpose()
            .map_err(|_error| IndexError::InvalidInput("invalid literal cursor".into()))?;
        let prepared = {
            let control = ReservationGuard::try_acquire(
                Arc::clone(&self.control_scheduler),
                self.control_need,
            )
            .ok_or_else(|| self.control_scheduler.denial())?;
            budget.bind_memory_scope(control.memory_scope());
            self.kernel.prepare_query(
                &self.literal_queries,
                selection,
                instance,
                request,
                budget,
            )?
        };
        let need = prepared.required_resources();
        let Some(reservation) =
            ReservationGuard::try_acquire(Arc::clone(&self.interactive_scheduler), need)
        else {
            let denial = self.interactive_scheduler.denial();
            prepared.abort()?;
            return Err(denial);
        };
        let outcome = prepared.execute(&reservation)?;
        native_literal_result(
            outcome,
            limit,
            requested_after.as_ref().map(<[u8; 32]>::as_slice),
            |bytes, lifetime| budget.reserve_memory(bytes, lifetime),
        )
    }

    pub(super) fn query_paths(
        &self,
        selection: ViewSelection,
        instance: IndexInstanceId,
        prefix: String,
        after: Option<String>,
        limit: u32,
        budget: &mut WorkBudget,
    ) -> Result<ScopedNativePathPage, IndexError> {
        if after.is_some() && !matches!(selection, ViewSelection::Exact(_)) {
            return Err(IndexError::InvalidInput(
                "path continuation requires an exact view".into(),
            ));
        }
        let request = PathReadRequest {
            prefix,
            after,
            limit,
        };
        request.validate()?;
        // Validation bounds these UTF-8 bytes. Keep borrowed validation metadata
        // on the stack rather than allocating copies before query admission.
        let mut prefix_bytes = [0; quanta_index_core::index::MAX_SOURCE_PATH_BYTES];
        let mut after_bytes = [0; quanta_index_core::index::MAX_SOURCE_PATH_BYTES];
        let prefix_slice = prefix_bytes
            .get_mut(..request.prefix.len())
            .ok_or(IndexError::ResourceLimited)?;
        prefix_slice.copy_from_slice(request.prefix.as_bytes());
        let requested_prefix = std::str::from_utf8(prefix_slice).map_err(|_error| {
            IndexError::BackendViolation("invalid validated path prefix".into())
        })?;
        let requested_after = if let Some(after) = &request.after {
            let slice = after_bytes
                .get_mut(..after.len())
                .ok_or(IndexError::ResourceLimited)?;
            slice.copy_from_slice(after.as_bytes());
            Some(std::str::from_utf8(slice).map_err(|_error| {
                IndexError::BackendViolation("invalid validated path cursor".into())
            })?)
        } else {
            None
        };
        let prepared = {
            let control = ReservationGuard::try_acquire(
                Arc::clone(&self.control_scheduler),
                self.control_need,
            )
            .ok_or_else(|| self.control_scheduler.denial())?;
            budget.bind_memory_scope(control.memory_scope());
            self.kernel
                .prepare_query(&self.path_queries, selection, instance, request, budget)?
        };
        let need = prepared.required_resources();
        let Some(reservation) =
            ReservationGuard::try_acquire(Arc::clone(&self.interactive_scheduler), need)
        else {
            let denial = self.interactive_scheduler.denial();
            prepared.abort()?;
            return Err(denial);
        };
        let outcome = prepared.execute(&reservation)?;
        native_path_result(
            outcome,
            requested_prefix,
            requested_after,
            limit,
            |bytes, lifetime| budget.reserve_memory(bytes, lifetime),
        )
    }

    fn prepare_discard(
        &self,
        budget: &mut WorkBudget,
    ) -> Result<
        Box<dyn quanta_index_core::publication_admission::CatalogPublicationFundingScope>,
        IndexError,
    > {
        // A discard can grow WAL before reclaiming logical custody. Keep its
        // existing maintenance parent and original request through both steps.
        {
            let _checkpoint_scope = self.io.enter_maintenance_scope().inspect_err(|error| {
                native_work_diagnostic::record_discard_if_enabled(
                    DiscardFailureStage::PhysicalMaintenanceAdmission,
                    budget,
                    error,
                );
            })?;
            // A failed foreground transaction can leave an unsynced local WAL
            // ticket below the background size threshold. Further writes then
            // reuse that ticket, so an untouched maintenance parent alone does
            // not fund its growth. At this explicit cleanup boundary, settle
            // any nonempty WAL through SQLite's existing sync/checkpoint path
            // before deleting custody. Keep the original finite IO/work caps.
            match self
                .catalog
                .checkpoint_wal_for_reclaim(1, self.interactive_need.io_bytes, budget)
            {
                Ok(
                    WalReclaimOutcome::BelowThreshold
                    | WalReclaimOutcome::DeferredUnfunded
                    | WalReclaimOutcome::DeferredBusy
                    | WalReclaimOutcome::Completed,
                ) => {}
                Err(IndexError::ResourceLimited) => {
                    // Preserve explicit cleanup's existing finite native
                    // refusal handling; expiry cannot authorize the discard.
                    budget.checkpoint()?;
                }
                Err(error) => return Err(error),
            }
        }
        // Only actual freed headroom can refill the same held parent. This is
        // admission for the original discard, not a retry or a larger reserve.
        self.io.enter_maintenance_scope().inspect_err(|error| {
            native_work_diagnostic::record_discard_if_enabled(
                DiscardFailureStage::PhysicalMaintenanceAdmission,
                budget,
                error,
            );
        })
    }

    fn with_read_view<T>(
        &self,
        selection: ViewSelection,
        budget: &mut WorkBudget,
        read: impl FnOnce(
            &quanta_index_contract::index::CatalogView,
            &mut WorkBudget,
        ) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        let ticket = self.kernel.pin_view(selection, budget)?;
        let result = ticket
            .validate_for_request(budget)
            .and_then(|()| read(ticket.view(), budget));
        ticket.finish(result, budget)
    }

    fn current_root_identity_for_view(
        &self,
        budget: &mut WorkBudget,
    ) -> Result<quanta_index_core::publication_capacity::InodeKey, IndexError> {
        // The lease's canonical check reopens/stats lock and root and closes
        // those two temporary descriptors. Admit that fixed transcript before
        // effects; the original root/LOCK OFDs are only borrowed, never unlocked.
        let scratch = u64::try_from(self.root_lease.state_root_identity_v1().as_os_str().len())
            .map_err(|_| IndexError::ResourceLimited)?
            .checked_mul(2)
            .and_then(|n| n.checked_add(2 * std::mem::size_of::<std::fs::Metadata>() as u64))
            .ok_or(IndexError::ResourceLimited)?;
        let _memory = budget
            .reserve_memory(scratch, quanta_index_core::index::MemoryLifetime::Temporary)?
            .ok_or(IndexError::ResourceLimited)?;
        budget.charge(quanta_index_core::index::WorkUsage {
            reads: 6,
            bytes: scratch,
            ..Default::default()
        })?;
        self.root_lease
            .observe_current_root_inode_v1()
            .map_err(|error| IndexError::Storage(format!("root-scoped view identity: {error}")))
    }

    pub(super) fn submitted_or_reconcile(
        &self,
        key: OperationKey,
        result: Result<SubmitOutcome, IndexError>,
        observed_admission: Option<OperationStatus>,
    ) -> Result<NativeIndexResponse, IndexError> {
        let payload = match result {
            Ok(outcome) => outcome,
            Err(error)
                if !matches!(
                    &error,
                    IndexError::Storage(_)
                        | IndexError::Cancelled
                        | IndexError::ResourceLimited
                        | IndexError::FenceLost
                ) =>
            {
                // A different immutable payload under this key and other
                // deterministic violations must never become an ACK-loss hint.
                return Err(error);
            }
            Err(error) => match observed_admission.map_or_else(
                || {
                    self.kernel
                        .status(key, OperationInspectAccess::PostFailureReconcile)
                },
                Ok,
            ) {
                // No admission is known, so preserve the concrete refusal.
                Ok(OperationStatus::Unknown) => return Err(error),
                // An admitted operation may have committed despite this error.
                Ok(
                    OperationStatus::Pending(_)
                    | OperationStatus::Published(_)
                    | OperationStatus::Refused(_),
                )
                | Err(_) => SubmitOutcome::Unknown(key),
            },
        };
        Ok(NativeIndexResponse::Submitted(
            quanta_index_core::index::OperationReply {
                operation: key,
                payload,
            },
        ))
    }
}

pub(super) fn plan_native_text(
    query: &TextQueryRequest,
    reserve: impl Fn(
        u64,
        quanta_index_core::index::MemoryLifetime,
    ) -> Result<Option<quanta_index_core::index::MemoryLease>, IndexError>,
) -> Result<PlannedTextRead, IndexError> {
    plan_native_text_query(query, false, reserve)
}

pub(super) fn plan_native_projected_text(
    query: &TextQueryRequest,
    reserve: impl Fn(
        u64,
        quanta_index_core::index::MemoryLifetime,
    ) -> Result<Option<quanta_index_core::index::MemoryLease>, IndexError>,
) -> Result<PlannedTextRead, IndexError> {
    plan_native_text_query(query, true, reserve)
}

fn plan_native_text_query(
    query: &TextQueryRequest,
    allow_path_projection: bool,
    reserve: impl Fn(
        u64,
        quanta_index_core::index::MemoryLifetime,
    ) -> Result<Option<quanta_index_core::index::MemoryLease>, IndexError>,
) -> Result<PlannedTextRead, IndexError> {
    // Native selects published views, never manifest generations.
    if query.generation.is_some()
        || query.generation_selector.is_some()
        || query.cursor.is_some()
        || !(1..=MAX_NATIVE_TEXT_TOP_K).contains(&query.top_k)
    {
        return Err(IndexError::InvalidInput(
            "native text route requires a bounded first-page query on a selected view".into(),
        ));
    }
    let (lowered, lowering_memory) =
        crate::native_query_lowering::lower_native_text_input(query, &reserve)?.into_parts();
    let backing = quanta_index_lexical::native::validate_native_text_input(&lowered)?;
    let plan_memory = reserve(
        backing.retained,
        quanta_index_core::index::MemoryLifetime::Retained,
    )?;
    // The planner's regex HIR and engine sets die before it returns the plan.
    let planning_memory = if backing.planning == 0 {
        None
    } else {
        reserve(
            backing.planning,
            quanta_index_core::index::MemoryLifetime::Temporary,
        )?
    };
    let plan = LexicalPlanner::plan(&lowered)
        .map_err(|error| IndexError::InvalidInput(error.to_string()))?;
    drop(planning_memory);
    if plan.filters.surface == quanta_index_lexical::symbol::ResultSurface::Path
        && !(allow_path_projection
            && lowered.filters.iter().any(|filter| {
                matches!(
                    filter,
                    quanta_index_contract::LqFilter::Select {
                        dim: quanta_index_contract::LqSelect::Path,
                    }
                )
            }))
    {
        return Err(IndexError::InvalidInput(
            "native path grouping requires select:path on a projection-capable text route".into(),
        ));
    }
    // The language constraint is already lowered into per-file `lang:`
    // filters, which the reader verifies against Source language metadata;
    // only the exact-path selection remains a reader constraint.
    let reader_constraints = query
        .constraints
        .repo_relative_path_exact
        .as_ref()
        .map_or_else(
            quanta_index_contract::QueryConstraintSetV1::unconstrained,
            |path| {
                quanta_index_contract::QueryConstraintSetV1::from_exact_repo_relative_path(
                    path.clone(),
                )
            },
        );
    Ok(
        PlannedTextRead::new(plan, query.top_k, &reader_constraints, reserve)?.with_plan_memory([
            plan_memory,
            lowering_memory,
            None,
        ]),
    )
}

fn literal_owner_cursor(owner: &quanta_index_core::index::OwnerKey) -> [u8; 32] {
    let mut cursor = [0; 32];
    cursor[..16].copy_from_slice(&owner.producer.0);
    cursor[16..].copy_from_slice(&owner.stable_id.0);
    cursor
}

pub(crate) type ScopedNativeLiteralPage =
    crate::native_result::ScopedNativeResult<NativeLiteralPage>;
pub(crate) type ScopedNativePathPage = crate::native_result::ScopedNativeResult<NativePathPage>;

pub(super) fn native_literal_result(
    outcome: QueryOutcome<LiteralPage>,
    limit: u32,
    requested_after: Option<&[u8]>,
    reserve: impl Fn(
        u64,
        quanta_index_core::index::MemoryLifetime,
    ) -> Result<Option<quanta_index_core::index::MemoryLease>, IndexError>,
) -> Result<ScopedNativeLiteralPage, IndexError> {
    if !matches!(outcome.coverage(), QueryCoverage::Core) {
        return Err(IndexError::BackendViolation(
            "native literal reader did not return core coverage".into(),
        ));
    }
    let view = outcome.view();
    let exhaustive = outcome.exhaustive();
    let page = outcome.into_result();
    if exhaustive == page.has_more
        || page.hits.len() > usize::try_from(limit).map_err(|_error| IndexError::ResourceLimited)?
        || page.has_more != page.after.is_some()
        || page.after.as_ref().is_some_and(|cursor| {
            cursor.len() != 32 || requested_after.is_some_and(|prior| cursor.as_slice() <= prior)
        })
        || page.has_more && page.hits.is_empty()
    {
        return Err(IndexError::BackendViolation(
            "native literal reader returned an invalid page".into(),
        ));
    }
    let mut prior = requested_after
        .map(<[u8; 32]>::try_from)
        .transpose()
        .map_err(|_error| {
            IndexError::BackendViolation("invalid requested literal cursor".into())
        })?;
    for hit in &page.hits {
        let cursor = literal_owner_cursor(&hit.owner);
        if !quanta_index_contract::index::is_canonical_source_path(&hit.record.path)
            || prior
                .as_ref()
                .is_some_and(|previous| cursor.as_slice() <= previous.as_slice())
        {
            return Err(IndexError::BackendViolation(
                "native literal reader returned unordered hits".into(),
            ));
        }
        prior = Some(cursor);
    }
    if page.has_more && page.after.as_deref() != prior.as_ref().map(<[u8; 32]>::as_slice) {
        return Err(IndexError::BackendViolation(
            "native literal reader cursor differs from last hit".into(),
        ));
    }
    let count = page.hits.len();
    let (hits, payload_memory, capacity) = result_backing::<NativeLiteralPage, NativeLiteralHit>(
        count,
        count.checked_add(1).ok_or(IndexError::ResourceLimited)?,
        &reserve,
    )?;
    let mut converted = crate::native_result::ResultValue {
        result: NativeLiteralPage {
            view,
            hits,
            after: None,
            has_more: page.has_more,
        },
        payload_memory,
        _capacity_memory: capacity,
    };
    let (input_hits, after, _more, old_hit_memory, after_memory) = page.into_parts();
    // Move the cursor before its retained charge; partial results always own
    // bytes before leases, including conversion errors and unwind.
    converted.result.after = after;
    converted.payload_memory.push(after_memory);
    for hit in input_hits {
        let (owner, record, memory) = hit.into_parts();
        converted
            .result
            .hits
            .push(NativeLiteralHit { owner, record });
        converted.payload_memory.push(memory);
    }
    drop(old_hit_memory);
    Ok(crate::native_result::ScopedNativeResult::new(converted))
}

pub(super) fn native_path_result(
    outcome: QueryOutcome<FilePathPage>,
    prefix: &str,
    requested_after: Option<&str>,
    limit: u32,
    reserve: impl Fn(
        u64,
        quanta_index_core::index::MemoryLifetime,
    ) -> Result<Option<quanta_index_core::index::MemoryLease>, IndexError>,
) -> Result<ScopedNativePathPage, IndexError> {
    if !matches!(outcome.coverage(), QueryCoverage::Core) {
        return Err(IndexError::BackendViolation(
            "native path reader did not return core coverage".into(),
        ));
    }
    let view = outcome.view();
    let exhaustive = outcome.exhaustive();
    let page = outcome.into_result();
    if exhaustive == page.has_more
        || page.entries.len()
            > usize::try_from(limit).map_err(|_error| IndexError::ResourceLimited)?
        || page.has_more && page.entries.is_empty()
    {
        return Err(IndexError::BackendViolation(
            "native path reader returned an invalid page".into(),
        ));
    }
    let mut prior = requested_after;
    for entry in &page.entries {
        if !quanta_index_contract::index::is_canonical_source_path(&entry.path)
            || !entry.path.starts_with(prefix)
            || prior.is_some_and(|previous| entry.path.as_str() <= previous)
        {
            return Err(IndexError::BackendViolation(
                "native path reader returned unordered entries".into(),
            ));
        }
        prior = Some(&entry.path);
    }
    let count = page.entries.len();
    let (entries, payload_memory, capacity) =
        result_backing::<NativePathPage, NativeFilePathEntry>(count, count, &reserve)?;
    let mut converted = crate::native_result::ResultValue {
        result: NativePathPage {
            view,
            entries,
            has_more: page.has_more,
        },
        payload_memory,
        _capacity_memory: capacity,
    };
    let (input_entries, _more, old_entry_memory) = page.into_parts();
    for entry in input_entries {
        let (owner, path, source, bytes, byte_len, memory) = entry.into_parts();
        converted.result.entries.push(NativeFilePathEntry {
            owner,
            path,
            source,
            bytes,
            byte_len,
        });
        converted.payload_memory.push(memory);
    }
    drop(old_entry_memory);
    Ok(crate::native_result::ScopedNativeResult::new(converted))
}

type PageResultBacking<H> = (
    Vec<H>,
    Vec<Option<quanta_index_core::index::MemoryLease>>,
    Option<quanta_index_core::index::MemoryLease>,
);

fn result_backing<R, H>(
    count: usize,
    leases: usize,
    reserve: &impl Fn(
        u64,
        quanta_index_core::index::MemoryLifetime,
    ) -> Result<Option<quanta_index_core::index::MemoryLease>, IndexError>,
) -> Result<PageResultBacking<H>, IndexError> {
    let value_bytes = crate::native_result::shared_value_bytes::<R>()?;
    let bytes = count
        .checked_mul(std::mem::size_of::<H>())
        .and_then(|bytes| {
            leases
                .checked_mul(std::mem::size_of::<
                    Option<quanta_index_core::index::MemoryLease>,
                >())
                .and_then(|lease_bytes| bytes.checked_add(lease_bytes))
        })
        .and_then(|bytes| bytes.checked_add(value_bytes))
        .ok_or(IndexError::ResourceLimited)?;
    let memory = reserve(
        u64::try_from(bytes).map_err(|_error| IndexError::ResourceLimited)?,
        quanta_index_core::index::MemoryLifetime::Retained,
    )?;
    let mut hits = Vec::new();
    hits.try_reserve_exact(count)
        .map_err(|_error| IndexError::ResourceLimited)?;
    let mut payload_memory = Vec::new();
    payload_memory
        .try_reserve_exact(leases)
        .map_err(|_error| IndexError::ResourceLimited)?;
    Ok((hits, payload_memory, memory))
}

pub(super) fn native_text_result(
    outcome: QueryOutcome<TextReadResult>,
    instance: IndexInstanceId,
    requested_top_k: u32,
    reserve: impl Fn(
        u64,
        quanta_index_core::index::MemoryLifetime,
    ) -> Result<Option<quanta_index_core::index::MemoryLease>, IndexError>,
) -> Result<ScopedNativeTextResult, IndexError> {
    crate::native_text_result::convert(outcome, instance, requested_top_k, reserve)
}

pub(super) fn native_semantic_result(
    outcome: QueryOutcome<SearchResult>,
    instance: IndexInstanceId,
    top_k: u32,
    reserve: impl Fn(
        u64,
        quanta_index_core::index::MemoryLifetime,
    ) -> Result<Option<quanta_index_core::index::MemoryLease>, IndexError>,
) -> Result<ScopedNativeSemanticResult, IndexError> {
    crate::native_semantic_result::convert(outcome, instance, top_k, reserve)
}

pub(super) fn wire_error(error: &IndexError) -> NativeIndexWireError {
    let code = match error {
        IndexError::InvalidInput(_) => NativeIndexErrorCode::InvalidInput,
        IndexError::FocusSubjectNotFound => NativeIndexErrorCode::FocusSubjectNotFound,
        IndexError::Conflict => NativeIndexErrorCode::Conflict,
        IndexError::DigestConflict => NativeIndexErrorCode::DigestConflict,
        IndexError::FenceLost | IndexError::WorkFenceLost => NativeIndexErrorCode::FenceLost,
        IndexError::ResourceLimited | IndexError::WorkLimitExceeded => {
            NativeIndexErrorCode::ResourceLimited
        }
        IndexError::Cancelled => NativeIndexErrorCode::Cancelled,
        IndexError::SnapshotUnavailable => NativeIndexErrorCode::SnapshotUnavailable,
        IndexError::CorruptObject(_) => NativeIndexErrorCode::CorruptObject,
        IndexError::BackendViolation(_) => NativeIndexErrorCode::BackendViolation,
        IndexError::Storage(_) => NativeIndexErrorCode::Storage,
        IndexError::RebuildRequired => NativeIndexErrorCode::RebuildRequired,
        IndexError::MaintenanceRequired => NativeIndexErrorCode::MaintenanceRequired,
    };
    NativeIndexWireError {
        code,
        message: error.to_string(),
    }
}

/// Holds the sole state-root lease for the service's full listener lifetime.
///
/// One leased root and its existing Common/VFS owner, retained across offline
/// verification and service binding. This grants no receipt identity by itself.
pub(super) struct NativeBootAuthority {
    pub(super) lease: Arc<StateRootLease>,
    pub(super) physical: Arc<PublicationFileCapacity>,
    pub(super) io: Arc<NativeScratchIo>,
    pub(super) request: RequestBudgetV1,
    pub(super) retirement_approval: Option<NativeRetirementAuthorityV2>,
}

pub(super) struct NativeRetirementAuthorityV2 {
    pub(super) approval: crate::native_product::retirement_approval_v2::VerifiedApprovalV2,
    pub(super) retired_projections: Vec<quanta_index_contract::index::ProjectionId>,
    pub(super) retired_instances: Vec<quanta_index_contract::index::IndexInstanceId>,
    pub(super) _index_memory: quanta_index_core::index::MemoryLease,
    pub(super) policy_ref: quanta_index_contract::index::RetiredProjectionPolicyRefV1,
}

pub(super) fn prepare_native_boot_authority(
    lease: Arc<StateRootLease>,
    socket_path: &Path,
    resources: &NativeServiceResources,
    request: &RequestBudgetV1,
) -> Result<NativeBootAuthority> {
    let root = lease.state_root_identity_v1();
    lease.require_state_root_v1(root)?;
    let socket_entry = resolved_socket_entry(socket_path)?;
    if socket_entry
        .strip_prefix(root)
        .is_ok_and(|relative| relative.components().count() > 1)
    {
        return Err(anyhow::anyhow!(
            "native socket must not use a nested directory inside the state root"
        ));
    }
    let authority = seed_publication_capacity_stock_catalog(
        &lease,
        root,
        resources.physical.inventory,
        std::slice::from_ref(&socket_entry),
        request,
    )?;
    let physical = PublicationFileCapacity::new_with_maintenance(
        lease.as_ref().clone(),
        authority,
        usize::try_from(resources.physical.max_reader_handles)?,
        usize::try_from(resources.physical.max_tracked_entries)?,
        usize::try_from(resources.physical.max_process_roots)?,
        resources.physical.maintenance_reserved_bytes,
        u64::from(resources.physical.maintenance_reserved_files),
    )?;
    let io = NativeScratchIo::register_with_maintenance(
        Arc::clone(&physical),
        resources.physical.global_max_sqlite_handles,
    )?;
    Ok(NativeBootAuthority {
        lease,
        physical,
        io,
        request: request.clone(),
        retirement_approval: None,
    })
}

/// Recovery uses the same file capacity authority and stock SQLite as ordinary boot, but its
/// initial physical inventory belongs to the caller's Original Control budget.
pub(super) fn prepare_native_recovery_boot_authority(
    lease: Arc<StateRootLease>,
    memory: Arc<RecoveryReadMemoryV1>,
    socket_path: &Path,
    resources: &NativeServiceResources,
    budget: &mut WorkBudget,
) -> Result<NativeBootAuthority> {
    use quanta_index_core::index::MemoryLifetime;

    let root = lease.state_root_identity_v1();
    lease.require_state_root_v1(root)?;
    let socket_entry = resolved_socket_entry(socket_path)?;
    if socket_entry
        .strip_prefix(root)
        .is_ok_and(|relative| relative.components().count() > 1)
    {
        return Err(anyhow::anyhow!(
            "native socket must not use a nested directory inside the state root"
        ));
    }
    let registration = RecoveryReadRootRegistrationV1::begin(
        lease.as_ref().clone(),
        usize::try_from(resources.physical.max_process_roots)?,
        Arc::clone(&memory),
    )?;
    let inventory = seed_publication_capacity_admitted_stock_catalog_v1(
        &registration,
        resources.physical.inventory,
        std::slice::from_ref(&socket_entry),
        usize::try_from(resources.physical.max_reader_handles)?,
        budget,
    )?;
    let entries = inventory
        .observed_entries
        .checked_add(1)
        .ok_or(IndexError::ResourceLimited)?;
    let handles =
        usize::try_from(resources.physical.max_reader_handles)?.min(usize::try_from(entries)?);
    let tracked =
        usize::try_from(resources.physical.max_tracked_entries)?.min(usize::try_from(entries)?);
    let common_bytes = PublicationFileCapacity::recovery_binder_allocation_bytes_v1(
        inventory.observed_files,
        entries,
        inventory.max_path_bytes,
    )?;
    let scratch_io_layout =
        quanta_index_core::index::MemoryLease::shared_allocation_backing_layout(
            std::alloc::Layout::new::<NativeScratchIo>(),
        )
        .map_err(|_| IndexError::ResourceLimited)?;
    let scratch_io_bytes =
        u64::try_from(scratch_io_layout.size()).map_err(|_| IndexError::ResourceLimited)?;
    let maintenance_layout = quanta_index_core::index::MemoryLease::shared_allocation_backing_layout(
        std::alloc::Layout::new::<quanta_index_core::publication_capacity::PublicationAllowance>(),
    )
    .map_err(|_| IndexError::ResourceLimited)?;
    let maintenance_bytes =
        u64::try_from(maintenance_layout.size()).map_err(|_| IndexError::ResourceLimited)?;
    let backing = common_bytes
        .checked_add(scratch_io_bytes)
        .and_then(|bytes| bytes.checked_add(maintenance_bytes))
        .ok_or(IndexError::ResourceLimited)?;
    let binder = budget
        .reserve_memory(backing, MemoryLifetime::Retained)?
        .ok_or(IndexError::ResourceLimited)?;
    memory.hold_binder(binder)?;
    memory.hold_inventory(inventory.memory)?;
    let physical = PublicationFileCapacity::from_recovery_inventory_with_maintenance_v1(
        registration,
        inventory.capacity,
        handles,
        tracked,
        usize::try_from(resources.physical.max_process_roots)?,
        resources.physical.maintenance_reserved_bytes,
        u64::from(resources.physical.maintenance_reserved_files),
    )?;
    budget.checkpoint()?;
    let io = NativeScratchIo::register_with_maintenance(
        Arc::clone(&physical),
        resources.physical.global_max_sqlite_handles,
    )?;
    Ok(NativeBootAuthority {
        lease,
        physical,
        io,
        request: budget.request().clone(),
        retirement_approval: None,
    })
}

pub(super) fn verify_existing_native_format(
    authority: &NativeBootAuthority,
    socket: &Path,
    budget: &mut WorkBudget,
) -> Result<()> {
    let root = authority.lease.state_root_identity_v1();
    for name in PRIOR_NATIVE_MARKER_NAMES {
        match std::fs::symlink_metadata(root.join(name)) {
            Ok(_) => return Err(IndexError::RebuildRequired.into()),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    let marker = root.join(NATIVE_MARKER_NAME);
    let owner = NativeObjectReadIo::new(Arc::clone(&authority.physical)).open(&marker, budget)?;
    let metadata = owner.file()?.metadata()?;
    if !metadata.is_file()
        || metadata.mode() & 0o7777 != 0o600
        || metadata.uid() != rustix::process::geteuid().as_raw()
        || metadata.nlink() != 1
        || metadata.len() != u64::try_from(NATIVE_MARKER_CONTENT.len())?
    {
        return Err(IndexError::RebuildRequired.into());
    }
    budget.charge(quanta_index_core::index::WorkUsage {
        reads: 1,
        bytes: metadata
            .len()
            .checked_add(1)
            .ok_or(IndexError::ResourceLimited)?,
        ..Default::default()
    })?;
    let mut content = [0_u8; 64];
    let length = usize::try_from(metadata.len())?;
    let mut file = owner.file()?;
    file.read_exact(
        content
            .get_mut(..length)
            .ok_or(IndexError::ResourceLimited)?,
    )?;
    let mut extra = [0_u8; 1];
    let after = file.metadata()?;
    let linked = std::fs::symlink_metadata(&marker)?;
    let unchanged = |actual: &std::fs::Metadata| {
        actual.is_file()
            && actual.dev() == metadata.dev()
            && actual.ino() == metadata.ino()
            && actual.len() == metadata.len()
            && actual.mtime() == metadata.mtime()
            && actual.mtime_nsec() == metadata.mtime_nsec()
            && actual.mode() == metadata.mode()
            && actual.uid() == metadata.uid()
            && actual.nlink() == metadata.nlink()
    };
    if file.read(&mut extra)? != 0
        || !unchanged(&after)
        || !unchanged(&linked)
        || content.get(..length) != Some(NATIVE_MARKER_CONTENT)
    {
        return Err(IndexError::RebuildRequired.into());
    }
    drop(owner);
    authority.physical.sweep_retired()?;
    let socket_entry = resolved_socket_entry(socket)?;
    // Linux offline authentication uses the same inventoried Common and
    // Original work/memory/close custody as its Catalog and object reads.
    // Other Unix platforms keep the existing Native layout check; this does
    // not enable Linux-only installed Legacy recovery there.
    if cfg!(target_os = "linux") {
        check_native_layout_admitted(
            root,
            &socket_entry,
            true,
            &authority.physical.existing_tree_read_io_v1(),
            budget,
        )?;
    } else {
        check_native_layout(root, &socket_entry, true, true)?;
    }
    authority.lease.require_state_root_v1(root)?;
    budget.checkpoint()?;
    Ok(())
}

pub(super) struct NativeSocketBinding<'a> {
    pub path: &'a Path,
    pub access: SocketAccessPolicy,
}

pub struct NativeIndexService {
    server: UdsServer,
    pub(super) dispatcher: Arc<NativeDispatcher>,
    pump: Option<NativeOwnedPump>,
    pub(super) lease: Arc<StateRootLease>,
    provider_attempt_pool: Option<Arc<quanta_index_embed::ProviderAttemptPool>>,
    execution_plan: NativeResourcePlan,
    owned_work_enabled: bool,
    maintenance_enabled: bool,
    object_io_observation: Option<Arc<ObjectIoObservation>>,
    catalog_retirement: Arc<NativeCatalogRetirement>,
    reclaim_observation: Arc<NativeReclaimObservation>,
    retention_observation: Arc<NativeRetentionObservation>,
}

/// In-process maintenance authority retained under the same state-root lease.
///
/// It remains usable while `NativeIndexService::run` owns the listener and
/// keeps the root locked if the listener has already stopped.
pub struct NativeIndexMaintenance {
    kernel: Arc<Kernel<SqliteCatalog>>,
    catalog: Arc<SqliteCatalog>,
    objects: Arc<FileObjectStore>,
    maintenance_scheduler: Arc<NativeClassScheduler>,
    maintenance_need: ResourceNeed,
    io: Arc<NativeScratchIo>,
    wal_checkpoint_bytes: u64,
    _lease: Arc<StateRootLease>,
}

impl NativeIndexMaintenance {
    fn for_dispatcher(
        dispatcher: &NativeDispatcher,
        lease: &Arc<StateRootLease>,
        maintenance_enabled: bool,
    ) -> Self {
        let maintenance_scheduler = if maintenance_enabled {
            dispatcher
                .resources
                .scheduler(NativeResourceClass::MaintenanceControl)
        } else {
            Arc::clone(&dispatcher.control_scheduler)
        };
        Self {
            kernel: Arc::clone(&dispatcher.kernel),
            catalog: Arc::clone(&dispatcher.catalog),
            objects: Arc::clone(&dispatcher.objects),
            maintenance_scheduler,
            maintenance_need: dispatcher.control_need,
            io: Arc::clone(&dispatcher.io),
            wal_checkpoint_bytes: dispatcher.wal_checkpoint_bytes,
            _lease: Arc::clone(lease),
        }
    }

    /// Re-prove the selected source-local member root before opening any of its
    /// child pages. A physical root defect durably fences every retained view
    /// that reaches the same object through the Catalog object graph.
    pub fn scrub_source_member_artifact(
        &self,
        view: ViewRef,
        instance: IndexInstanceId,
        budget: &mut WorkBudget,
    ) -> Result<Option<ObjectRef>, IndexError> {
        budget.checkpoint()?;
        let reservation = ReservationGuard::try_acquire(
            Arc::clone(&self.maintenance_scheduler),
            self.maintenance_need,
        )
        .ok_or_else(|| self.maintenance_scheduler.denial())?;
        budget.bind_memory_scope(reservation.memory_scope());
        let _physical = self.io.enter_maintenance_scope()?;
        if self
            .catalog
            .resume_source_body_quarantine(view, budget)?
            .is_some()
        {
            return self.reprove_quarantined_source_member_artifact(view, instance, budget);
        }
        let result = self.kernel.with_reproved_source_member_artifact(
            ViewSelection::Exact(view),
            instance,
            budget,
            |artifact, intact, budget| {
                if intact {
                    Ok(None)
                } else {
                    self.catalog
                        .quarantine_view_object(view, artifact, budget)
                        .map(Some)
                }
            },
        );
        match result {
            Err(primary @ IndexError::CorruptObject(_)) => {
                if self
                    .catalog
                    .resume_source_body_quarantine(view, budget)?
                    .is_some()
                {
                    self.reprove_quarantined_source_member_artifact(view, instance, budget)
                } else {
                    Err(primary)
                }
            }
            other => other,
        }
    }

    fn reprove_quarantined_source_member_artifact(
        &self,
        view: ViewRef,
        instance_id: IndexInstanceId,
        budget: &mut WorkBudget,
    ) -> Result<Option<ObjectRef>, IndexError> {
        let (profile, members, owners) = self
            .catalog
            .quarantined_member_roots_for_scrub(view, budget)?;
        let artifact = with_loaded_profile_v1(
            profile,
            self.objects.as_ref(),
            budget,
            |profile, budget| {
                // Match the normal Kernel read's retired-profile refusal
                // before resolving any selected member from this view.
                for candidate in &profile.instances {
                    budget.checkpoint()?;
                    if candidate.policy
                        == quanta_index_contract::native_protocol::native_repomap_rank_policy()
                        || matches!(candidate.input_domain, InputDomain::Projection { producer, .. }
                            if producer == quanta_index_contract::index::ProducerId(*b"semantica-r5-v1!"))
                    {
                        return Err(IndexError::InvalidInput(
                            "retired RepoMap projection identity".into(),
                        ));
                    }
                }
                let instance = profile
                    .instances
                    .iter()
                    .find(|instance| instance.instance == instance_id)
                    .ok_or(IndexError::SnapshotUnavailable)?;
                if instance.input_domain != InputDomain::SourceLocal {
                    return Err(IndexError::InvalidInput(
                        "source member requires a source-local instance".into(),
                    ));
                }
                let reference = self
                    .objects
                    .lookup_object(members, &member_map_key(instance_id), budget)?
                    .ok_or(IndexError::SnapshotUnavailable)?;
                let stored = self.objects.get(reference, budget)?;
                let member = decode_member_binding(&stored.payload, budget)?;
                let children = [Some(member.artifact), member.input.root.0];
                if stored.registration.reference != reference
                    || !stored
                        .registration
                        .children
                        .iter()
                        .copied()
                        .eq(children.into_iter().flatten())
                    || member.instance != instance.instance
                    || member.format != instance.format
                    || member.input.schema != instance.schema
                    || member.input.policy != instance.policy
                    || member.input.root != owners
                {
                    return Err(IndexError::CorruptObject(
                        "source member differs from selected ticket or instance".into(),
                    ));
                }
                Ok(member.artifact)
            },
        )??;
        let intact = match self.objects.get(artifact, budget) {
            Ok(stored) => stored.registration.reference == artifact,
            Err(IndexError::CorruptObject(_)) => false,
            Err(error) => return Err(error),
        };
        if intact {
            return self
                .catalog
                .source_body_incident_for_scrub(view, artifact, budget)
                .map(|known| known.then_some(artifact));
        }
        self.catalog
            .quarantine_view_object(view, artifact, budget)
            .map(Some)
    }

    /// Re-prove the selected Source body under the original maintenance budget.
    /// A confirmed defect fences retained views that depend on the body.
    /// An existing receipt resumes an older single-view fence before returning.
    pub fn scrub_source_body(
        &self,
        view: ViewRef,
        owner: OwnerKey,
        budget: &mut WorkBudget,
    ) -> Result<Option<ObjectRef>, IndexError> {
        budget.checkpoint()?;
        let reservation = ReservationGuard::try_acquire(
            Arc::clone(&self.maintenance_scheduler),
            self.maintenance_need,
        )
        .ok_or_else(|| self.maintenance_scheduler.denial())?;
        budget.bind_memory_scope(reservation.memory_scope());
        let _physical = self.io.enter_maintenance_scope()?;
        if self
            .catalog
            .resume_source_body_quarantine(view, budget)?
            .is_some()
        {
            return self.reprove_quarantined_source_body(view, owner, budget);
        }
        match self.reprove_source_body(view, owner, budget) {
            Err(primary @ IndexError::CorruptObject(_)) => {
                if self
                    .catalog
                    .resume_source_body_quarantine(view, budget)?
                    .is_some()
                {
                    self.reprove_quarantined_source_body(view, owner, budget)
                } else {
                    Err(primary)
                }
            }
            other => other,
        }
    }

    fn reprove_source_body(
        &self,
        view: ViewRef,
        owner: OwnerKey,
        budget: &mut WorkBudget,
    ) -> Result<Option<ObjectRef>, IndexError> {
        let ticket = self.kernel.pin_view(ViewSelection::Exact(view), budget)?;
        let result = (|| {
            ticket.validate_for_request(budget)?;
            let (_source, damaged, intact) =
                self.check_source_body(ticket.view().source.owners, owner, budget)?;
            ticket.validate_for_request(budget)?;
            if intact {
                return Ok(None);
            }
            self.catalog
                .quarantine_view_object(view, damaged, budget)
                .map(Some)
        })();
        ticket.finish(result, budget)
    }

    fn reprove_quarantined_source_body(
        &self,
        view: ViewRef,
        owner: OwnerKey,
        budget: &mut WorkBudget,
    ) -> Result<Option<ObjectRef>, IndexError> {
        let owners = self
            .catalog
            .quarantined_source_owners_for_scrub(view, budget)?;
        let (source, damaged, intact) = self.check_source_body(owners, owner, budget)?;
        if intact {
            if self
                .catalog
                .source_body_incident_for_scrub(view, source, budget)?
            {
                return Ok(Some(source));
            }
            return self
                .catalog
                .source_body_incident_for_scrub(view, damaged, budget)
                .map(|known| known.then_some(damaged));
        }
        // The write rechecks the exact view and object reachability under the
        // catalog transaction, including retirement during the physical read.
        self.catalog
            .quarantine_view_object(view, damaged, budget)
            .map(Some)
    }

    fn check_source_body(
        &self,
        owners: quanta_index_contract::index::MapRoot,
        owner: OwnerKey,
        budget: &mut WorkBudget,
    ) -> Result<(ObjectRef, ObjectRef, bool), IndexError> {
        let source = self
            .objects
            .lookup_object(owners, &owner_map_key(owner), budget)?
            .ok_or_else(|| {
                IndexError::InvalidInput("scrub owner is absent from the selected view".into())
            })?;
        let (damaged, intact) = self.check_source_body_ref(source, budget)?;
        Ok((source, damaged, intact))
    }

    /// Re-prove the Source object already selected by an authenticated owner
    /// map row. The scalar scrub looks that row up first; a bounded map page
    /// passes its selected ref directly without paying for a second lookup.
    fn check_source_body_ref(
        &self,
        source: ObjectRef,
        budget: &mut WorkBudget,
    ) -> Result<(ObjectRef, bool), IndexError> {
        let stored = match self.objects.get(source, budget) {
            Ok(stored) => stored,
            Err(IndexError::CorruptObject(_)) => return Ok((source, false)),
            Err(error) => return Err(error),
        };
        let record = match SourceRecordOwner::decode_json(
            &stored.payload,
            budget,
            MemoryLifetime::Temporary,
        ) {
            Ok(record) => record,
            Err(IndexError::CorruptObject(_)) => return Ok((source, false)),
            Err(error) => return Err(error),
        };
        if stored.registration.reference != source
            || stored.registration.children.as_slice() != [record.bytes]
        {
            return Ok((source, false));
        }
        let body = record.bytes;
        let (intact, length) = match self.objects.get(body, budget) {
            Ok(stored) => (
                stored.registration.reference == body && stored.registration.children.is_empty(),
                Some(u64::try_from(stored.payload.len()).map_err(|_| IndexError::ResourceLimited)?),
            ),
            Err(IndexError::CorruptObject(_)) => (false, None),
            Err(error) => return Err(error),
        };
        if intact && length != Some(record.byte_len) {
            // The body is authenticated; its size disagreement belongs to the
            // Source record, which may be shared differently by other views.
            return Ok((source, false));
        }
        Ok((body, intact))
    }

    pub fn recover_read_sessions(
        &self,
        after: Option<quanta_index_core::index::ReadSessionRef>,
        limit: u32,
        budget: &mut WorkBudget,
    ) -> Result<quanta_index_core::index::ReadSessionRecoveryPage, IndexError> {
        budget.checkpoint()?;
        let reservation = ReservationGuard::try_acquire(
            Arc::clone(&self.maintenance_scheduler),
            self.maintenance_need,
        )
        .ok_or_else(|| self.maintenance_scheduler.denial())?;
        budget.bind_memory_scope(reservation.memory_scope());
        let _physical = self.io.enter_maintenance_scope()?;
        self.kernel.recover_read_sessions(after, limit, budget)
    }

    /// Advance at most one catalog work item and one bounded child-edge page.
    /// The caller owns the original budget and restarts a failed sweep at None.
    pub fn reclaim_step(
        &self,
        after: Option<ObjectRef>,
        child_limit: u32,
        budget: &mut WorkBudget,
    ) -> Result<NativeReclaimStep, IndexError> {
        budget.checkpoint()?;
        if child_limit == 0 || child_limit > MAX_RECLAIM_DRAIN_PAGE {
            return Err(IndexError::InvalidInput(
                "reclaim child page limit is out of range".into(),
            ));
        }
        if self.maintenance_need.memory_bytes < GC_STEP_MIN_MEMORY_BYTES
            || self.maintenance_need.io_bytes < GC_STEP_MIN_IO_BYTES
        {
            return Err(IndexError::ResourceLimited);
        }
        let reservation = ReservationGuard::try_acquire(
            Arc::clone(&self.maintenance_scheduler),
            self.maintenance_need,
        )
        .ok_or_else(|| self.maintenance_scheduler.denial())?;
        budget.bind_memory_scope(reservation.memory_scope());
        budget.checkpoint()?;
        let _physical = self.io.enter_maintenance_scope()?;
        let _wal_outcome = self.catalog.checkpoint_wal_for_reclaim(
            self.wal_checkpoint_bytes,
            self.maintenance_need.io_bytes,
            budget,
        )?;
        reclaim_one_step(&self.catalog, &self.objects, after, child_limit, budget)
    }

    /// Explicitly abandon one fenced bootstrap. No stage TTL is inferred.
    pub fn abort_bootstrap(
        &self,
        stage: BootstrapRef,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        budget.checkpoint()?;
        let reservation = ReservationGuard::try_acquire(
            Arc::clone(&self.maintenance_scheduler),
            self.maintenance_need,
        )
        .ok_or_else(|| self.maintenance_scheduler.denial())?;
        budget.bind_memory_scope(reservation.memory_scope());
        budget.checkpoint()?;
        let _physical = self.io.enter_maintenance_scope()?;
        self.catalog.abort_bootstrap(stage, budget)
    }
}

pub(super) fn validate_automatic_reclaim(
    config: NativeReclaimConfig,
    plan: NativeResourcePlan,
    owned_pump: bool,
) -> Result<(), IndexError> {
    config.validate()?;
    config.wal_reclaim.validate(plan.control.io_bytes)?;
    if plan.control.memory_bytes < GC_STEP_MIN_MEMORY_BYTES
        || plan.control.io_bytes < GC_STEP_MIN_IO_BYTES
    {
        return Err(IndexError::InvalidInput(
            "native automatic reclaim Control envelope is insufficient".into(),
        ));
    }
    plan.validate_maintenance(owned_pump)
}

/// Deployment-owned limits for regular-file extents and controlled handles.
///
/// These are not allocated-block/free-space reserves, whole-process FD/RSS
/// limits or measured directory/allocator envelopes. No defaults are inferred.
#[derive(Clone, Copy)]
pub struct NativePhysicalProfile {
    pub inventory: PublicationBootInventoryLimits,
    pub max_reader_handles: u32,
    pub max_tracked_entries: u32,
    pub max_process_roots: u32,
    pub global_max_sqlite_handles: u32,
    pub maintenance_reserved_bytes: u64,
    pub maintenance_reserved_files: u32,
}

impl<'de> serde::Deserialize<'de> for NativePhysicalProfile {
    fn deserialize<D: serde::Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
        use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};

        const FIELDS: &[&str] = &[
            "inventory",
            "max_reader_handles",
            "max_tracked_entries",
            "max_process_roots",
            "global_max_sqlite_handles",
            "maintenance_reserved_bytes",
            "maintenance_reserved_files",
        ];

        struct Field;
        impl<'de> DeserializeSeed<'de> for Field {
            type Value = &'static str;

            fn deserialize<D: serde::Deserializer<'de>>(
                self,
                decoder: D,
            ) -> Result<Self::Value, D::Error> {
                decoder.deserialize_identifier(self)
            }
        }

        impl Visitor<'_> for Field {
            type Value = &'static str;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("field identifier")
            }

            fn visit_str<E: de::Error>(self, field: &str) -> Result<Self::Value, E> {
                FIELDS
                    .iter()
                    .copied()
                    .find(|name| *name == field)
                    .ok_or_else(|| E::unknown_field(field, FIELDS))
            }

            fn visit_bytes<E: de::Error>(self, field: &[u8]) -> Result<Self::Value, E> {
                self.visit_str(&String::from_utf8_lossy(field))
            }

            fn visit_u64<E: de::Error>(self, index: u64) -> Result<Self::Value, E> {
                usize::try_from(index)
                    .ok()
                    .and_then(|index| FIELDS.get(index).copied())
                    .ok_or_else(|| {
                        E::invalid_value(de::Unexpected::Unsigned(index), &"field index 0 <= i < 7")
                    })
            }
        }

        fn read_field<'de, M: MapAccess<'de>, T: serde::Deserialize<'de>>(
            map: &mut M,
            slot: &mut Option<T>,
            field: &'static str,
        ) -> Result<(), M::Error> {
            if slot.is_some() {
                return Err(de::Error::duplicate_field(field));
            }
            *slot = Some(map.next_value()?);
            Ok(())
        }

        fn read_element<'de, S: SeqAccess<'de>, T: serde::Deserialize<'de>>(
            sequence: &mut S,
            index: usize,
        ) -> Result<T, S::Error> {
            sequence.next_element()?.ok_or_else(|| {
                de::Error::invalid_length(index, &"struct NativePhysicalProfile with 7 elements")
            })
        }

        struct Profile;
        impl<'de> Visitor<'de> for Profile {
            type Value = NativePhysicalProfile;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("struct NativePhysicalProfile")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let (mut inventory, mut max_reader_handles, mut max_tracked_entries) =
                    (None, None, None);
                let (mut max_process_roots, mut global_max_sqlite_handles) = (None, None);
                let (mut maintenance_reserved_bytes, mut maintenance_reserved_files) = (None, None);
                while let Some(field) = map.next_key_seed(Field)? {
                    match field {
                        "inventory" => read_field(&mut map, &mut inventory, field)?,
                        "max_reader_handles" => {
                            read_field(&mut map, &mut max_reader_handles, field)?
                        }
                        "max_tracked_entries" => {
                            read_field(&mut map, &mut max_tracked_entries, field)?
                        }
                        "max_process_roots" => read_field(&mut map, &mut max_process_roots, field)?,
                        "global_max_sqlite_handles" => {
                            read_field(&mut map, &mut global_max_sqlite_handles, field)?
                        }
                        "maintenance_reserved_bytes" => {
                            read_field(&mut map, &mut maintenance_reserved_bytes, field)?
                        }
                        "maintenance_reserved_files" => {
                            read_field(&mut map, &mut maintenance_reserved_files, field)?
                        }
                        _ => return Err(de::Error::unknown_field(field, FIELDS)),
                    }
                }
                Ok(NativePhysicalProfile {
                    inventory: inventory.ok_or_else(|| de::Error::missing_field("inventory"))?,
                    max_reader_handles: max_reader_handles
                        .ok_or_else(|| de::Error::missing_field("max_reader_handles"))?,
                    max_tracked_entries: max_tracked_entries
                        .ok_or_else(|| de::Error::missing_field("max_tracked_entries"))?,
                    max_process_roots: max_process_roots
                        .ok_or_else(|| de::Error::missing_field("max_process_roots"))?,
                    global_max_sqlite_handles: global_max_sqlite_handles
                        .ok_or_else(|| de::Error::missing_field("global_max_sqlite_handles"))?,
                    maintenance_reserved_bytes: maintenance_reserved_bytes
                        .ok_or_else(|| de::Error::missing_field("maintenance_reserved_bytes"))?,
                    maintenance_reserved_files: maintenance_reserved_files
                        .ok_or_else(|| de::Error::missing_field("maintenance_reserved_files"))?,
                })
            }

            fn visit_seq<S: SeqAccess<'de>>(
                self,
                mut sequence: S,
            ) -> Result<Self::Value, S::Error> {
                Ok(NativePhysicalProfile {
                    inventory: read_element(&mut sequence, 0)?,
                    max_reader_handles: read_element(&mut sequence, 1)?,
                    max_tracked_entries: read_element(&mut sequence, 2)?,
                    max_process_roots: read_element(&mut sequence, 3)?,
                    global_max_sqlite_handles: read_element(&mut sequence, 4)?,
                    maintenance_reserved_bytes: read_element(&mut sequence, 5)?,
                    maintenance_reserved_files: read_element(&mut sequence, 6)?,
                })
            }
        }

        decoder.deserialize_struct("NativePhysicalProfile", FIELDS, Profile)
    }
}

impl NativePhysicalProfile {
    pub fn validate(self) -> Result<()> {
        if self.inventory.max_bytes == 0
            || self.inventory.max_files == 0
            || self.inventory.max_pending == 0
            || self.inventory.max_entries == 0
            || self.inventory.max_pending_frames == 0
            || self.inventory.max_depth < 3
            || self.max_reader_handles == 0
            || self.max_tracked_entries == 0
            || self.max_process_roots == 0
            || self.global_max_sqlite_handles < self.max_reader_handles
            || self.maintenance_reserved_bytes == 0
            || self.maintenance_reserved_files == 0
            || self.maintenance_reserved_bytes > self.inventory.max_bytes
            || u64::from(self.maintenance_reserved_files) > self.inventory.max_files
        {
            return Err(anyhow::anyhow!(
                "native physical profile requires positive limits and maintenance reserve within its byte/file cap, inventory depth at least3 and a global SQLite handle ceiling covering the root ceiling"
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod native_physical_profile_tests {
    use super::NativePhysicalProfile;

    #[test]
    fn physical_profile_decoder_requires_the_exact_limits() -> anyhow::Result<()> {
        const INVENTORY: &str = r#"{"max_bytes":4096,"max_files":16,"max_pending":2,"max_entries":32,"max_depth":4,"max_pending_frames":8}"#;
        let named = format!(
            r#"{{"inventory":{INVENTORY},"max_reader_handles":2,"max_tracked_entries":40,"max_process_roots":3,"global_max_sqlite_handles":4,"maintenance_reserved_bytes":1024,"maintenance_reserved_files":5}}"#
        );
        let positional = format!("[{INVENTORY},2,40,3,4,1024,5]");
        for input in [&named, &positional] {
            let profile: NativePhysicalProfile = serde_json::from_str(input)?;
            profile.validate()?;
            assert_eq!(profile.inventory.max_bytes, 4096);
            assert_eq!(profile.max_reader_handles, 2);
            assert_eq!(profile.max_tracked_entries, 40);
            assert_eq!(profile.max_process_roots, 3);
            assert_eq!(profile.global_max_sqlite_handles, 4);
            assert_eq!(profile.maintenance_reserved_bytes, 1024);
            assert_eq!(profile.maintenance_reserved_files, 5);
        }
        for input in [
            named.replace(",\"maintenance_reserved_files\":5", ""),
            named.replace(
                "\"max_reader_handles\":2",
                "\"max_reader_handles\":2,\"max_reader_handles\":2",
            ),
            named.replace("\"max_process_roots\":3", "\"unknown\":3"),
            format!("[{INVENTORY},2,40,3,4,1024]"),
            format!("[{INVENTORY},2,40,3,4,1024,5,6]"),
        ] {
            assert!(
                serde_json::from_str::<NativePhysicalProfile>(&input).is_err(),
                "{input}"
            );
        }
        Ok(())
    }
}
/// Explicit per-service physical, scratch, read-ticket, and execution limits.
#[derive(Clone, Copy)]
pub struct NativeServiceResources {
    pub physical: NativePhysicalProfile,
    pub scratch_reserved_bytes: u64,
    pub read_ticket_lease: Duration,
    /// Explicit retained ledger commitment for the single Catalog writer
    /// connection. Its configured cache size is a hint, not an RSS cap.
    pub catalog_writer_cache: CatalogWriterCachePolicy,
    /// Logical aggregate concurrency estimates. These are not measured RSS,
    /// WAL, disk or provider charges.
    pub execution: NativeResourcePlan,
}

/// Optional measured-RSS admission for opening a new native publication.
///
/// This is deliberately separate from [`NativeResourcePlan`]: that plan is a
/// deterministic logical concurrency ledger, while this gate observes the
/// process through the supplied kernel/test probe at each `BeginInput`.
pub struct NativeProcessMemoryAdmission {
    probe: Arc<dyn ProcessMemoryProbePort>,
    ceiling_bytes: u64,
    refusals: AtomicU64,
}

impl core::fmt::Debug for NativeProcessMemoryAdmission {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("NativeProcessMemoryAdmission")
            .field("ceiling_bytes", &self.ceiling_bytes)
            .field("refusals", &self.refusals())
            .finish_non_exhaustive()
    }
}

impl NativeProcessMemoryAdmission {
    pub fn new(probe: Arc<dyn ProcessMemoryProbePort>, ceiling_bytes: u64) -> Result<Self> {
        if ceiling_bytes == 0 {
            return Err(anyhow::anyhow!(
                "native process RSS ceiling must be positive"
            ));
        }
        Ok(Self {
            probe,
            ceiling_bytes,
            refusals: AtomicU64::new(0),
        })
    }

    #[must_use]
    pub fn ceiling_bytes(&self) -> u64 {
        self.ceiling_bytes
    }

    #[must_use]
    pub fn refusals(&self) -> u64 {
        self.refusals.load(Ordering::Acquire)
    }

    pub(super) fn admit_publication_start(&self) -> std::result::Result<(), NativeIndexWireError> {
        let resident = self
            .probe
            .resident_bytes()
            .map_err(|error| NativeIndexWireError {
                code: NativeIndexErrorCode::Storage,
                message: format!("native process RSS admission probe failed: {error}"),
            })?;
        if resident > self.ceiling_bytes {
            return Err(NativeIndexWireError {
                code: NativeIndexErrorCode::ProcessRssCeilingExceeded,
                message: format!(
                    "{}: refusing to begin a native publication: the process holds {resident} resident bytes, above the {} byte ceiling",
                    PROCESS_RSS_CEILING_EXCEEDED_CODE.as_wire_str(),
                    self.ceiling_bytes
                ),
            });
        }
        Ok(())
    }

    pub(super) fn record_refusal(&self) {
        let _prior = self.refusals.fetch_add(1, Ordering::AcqRel);
    }
}

/// Deployment-owned schema/format identifiers for the two installed native
/// adapters. No test identifiers or implicit profile activation are baked in.
#[derive(Clone, Copy)]
pub struct NativeAdapterDescriptors {
    pub literal: AdapterDescriptor,
    pub file_map: AdapterDescriptor,
}

/// Explicit composition of build adapters, typed readers and optional owned work.
/// Provider and recipe policy belong to the registered server-side capabilities.
pub struct NativeServiceCapabilities {
    pub builders: AdapterRegistry,
    pub literal: QueryAdapterRegistry<LiteralReadRequest, LiteralPage>,
    pub path: QueryAdapterRegistry<PathReadRequest, FilePathPage>,
    pub text: QueryAdapterRegistry<PlannedTextRead, TextReadResult>,
    /// Text-match readers; each is the `match_reader` of a `text` reader
    /// registered under the same descriptor and reservation.
    pub text_matches: QueryAdapterRegistry<NativeTextMatchesRequest, NativeTextMatchResult>,
    pub semantic: QueryAdapterRegistry<SemanticReadRequest, SearchResult>,
    pub pump: Option<NativePumpConfig>,
    /// The same pool used by configured providers. Physical attempts retain
    /// their execution grant and root lease until exit, including during drain.
    pub provider_attempt_pool: Option<Arc<quanta_index_embed::ProviderAttemptPool>>,
}

pub(super) struct NativeSemanticStartup<'a> {
    pub(super) scopes: &'a BTreeSet<NativePumpScope>,
    pub(super) descriptor: AdapterDescriptor,
    pub(super) recipe: EmbeddingRecipe,
}

pub(super) struct NativeProductStartup<'a> {
    pub(super) source_scrub: Option<NativeSourceScrubConfig>,
    pub(super) retained_text: Option<quanta_index_kernel::RetainedSourceTextPolicyV20>,
    pub(super) semantic: Option<NativeSemanticStartup<'a>>,
}

impl NativeSemanticStartup<'_> {
    fn validate(
        &self,
        catalog: &SqliteCatalog,
        kernel: &Kernel<SqliteCatalog>,
        budget: &mut WorkBudget,
    ) -> std::result::Result<(), IndexError> {
        for scope in self.scopes {
            let Some(head) = catalog.native_current_view_for_startup(scope.workspace, budget)?
            else {
                continue;
            };
            if head.epoch != scope.epoch {
                continue;
            }
            let mut session = kernel.begin_query_session(ViewSelection::Exact(head), budget)?;
            let validated = session.validate_selected_async_coverage(self.descriptor, |context| {
                require_lance_writable(
                    &context.ticket.view,
                    context.instance,
                    &self.recipe,
                    &mut SemanticReadContext {
                        objects: context.objects,
                        maps: context.maps,
                        budget: &mut *context.budget,
                    },
                )
            });
            let closed = session.close();
            validated.and(closed)?;
        }
        Ok(())
    }
}

impl NativeServiceCapabilities {
    /// Pure startup validation, shared by in-process and product composition.
    /// No state root, socket, worker or catalog is opened here.
    pub(super) fn validate_resources(
        &self,
        resources: &NativeServiceResources,
        maintenance: Option<NativeReclaimConfig>,
        retention: Option<&NativeRetentionConfig>,
    ) -> Result<(ResourceNeed, ResourceNeed)> {
        resources.physical.validate()?;
        if let Some(config) = retention {
            config.validate()?;
            let Some(reclaim) = maintenance else {
                return Err(anyhow::anyhow!(
                    "native retention requires automatic reclaim capacity"
                ));
            };
            validate_release_reclaim_deadline(config, &reclaim)?;
        }
        if let Some(config) = &self.pump {
            config.validate()?;
        }
        if resources.scratch_reserved_bytes == 0 {
            return Err(anyhow::anyhow!(
                "native scratch reservation must be positive"
            ));
        }
        let _validated_lease_ms = validate_read_ticket_lease(resources.read_ticket_lease)?;
        resources.execution.validate()?;
        resources.catalog_writer_cache.validate()?;
        if resources.catalog_writer_cache.reservation_bytes()?
            > resources
                .execution
                .retained_memory_headroom(self.pump.is_some(), maintenance.is_some())?
        {
            return Err(anyhow::anyhow!(
                "Catalog writer cache exceeds native retained-memory headroom"
            ));
        }
        if let Some(config) = maintenance {
            validate_automatic_reclaim(config, resources.execution, self.pump.is_some())?;
        }
        let (core_demand, enrichment_demand) = self.builders.resource_demands()?;
        if !core_demand.fits(resources.execution.core)
            || !enrichment_demand.fits(resources.execution.enrichment)
        {
            return Err(anyhow::anyhow!(
                "native builder resource demand exceeds its execution class"
            ));
        }
        if let Some(config) = &self.pump {
            if maintenance.is_some() {
                resources
                    .execution
                    .validate_parallel_maintenance(config.max_in_flight, enrichment_demand)?;
            } else {
                resources
                    .execution
                    .validate_parallel_owned_pump(config.max_in_flight, enrichment_demand)?;
            }
        }
        self.literal
            .validate_reservation(resources.execution.interactive)?;
        self.path
            .validate_reservation(resources.execution.interactive)?;
        self.text
            .validate_reservation(resources.execution.interactive)?;
        self.text_matches
            .validate_reservation(resources.execution.interactive)?;
        self.semantic
            .validate_reservation(resources.execution.interactive)?;
        Ok((core_demand, enrichment_demand))
    }
}

impl NativeIndexService {
    /// The optional install observer is shared with the object store. Snapshot
    /// only after the service has drained; constructor, GC and Catalog/WAL IO
    /// are outside its scope.
    pub(crate) fn object_io_observation(&self) -> Option<Arc<ObjectIoObservation>> {
        self.object_io_observation.clone()
    }

    pub(crate) fn with_diagnostic_context(
        mut self,
        context: &quanta_index_core::DiagnosticContextV1,
    ) -> Self {
        self.server = self.server.with_diagnostic_context(context.clone());
        self
    }

    pub fn configure_graph(
        &self,
        readers: QueryAdapterRegistry<
            quanta_index_contract::native_protocol::NativeGraphQuery,
            quanta_index_repomap::native::GraphPage,
        >,
    ) -> Result<(), IndexError> {
        readers.validate_reservation(self.dispatcher.interactive_need)?;
        self.dispatcher
            .graph
            .set(readers)
            .map_err(|_readers| IndexError::Conflict)
    }

    pub(crate) fn record_installation_config_sha256(
        &self,
        config_sha256: quanta_index_contract::index::Digest,
    ) -> Result<(), IndexError> {
        if config_sha256.0 == [0; 32] {
            return Err(IndexError::DigestConflict);
        }
        self.dispatcher
            .installation_config_sha256
            .set(config_sha256)
            .map_err(|_| IndexError::Conflict)
    }

    /// Configure bounded ephemeral text before serving. Authentication reuses
    /// the same finite publisher lease as activity, without renewing it.
    pub fn configure_overlay(
        &self,
        sessions: usize,
        documents: usize,
        document_bytes: usize,
        total_bytes: usize,
        text_instance: IndexInstanceId,
    ) -> Result<(), IndexError> {
        let recorder = self
            .dispatcher
            .interaction
            .get()
            .ok_or(IndexError::SnapshotUnavailable)?;
        let auth: Arc<dyn crate::native_overlay::OverlayPublisherAuthPort> = recorder.clone();
        let overlay = crate::native_overlay::NativeOverlay::new(
            crate::native_overlay::OverlayLimits {
                sessions,
                documents,
                document_bytes,
                total_bytes,
            },
            auth,
            text_instance,
        )?;
        self.dispatcher
            .overlay
            .set(Arc::new(overlay))
            .map_err(|_overlay| IndexError::Conflict)
    }

    /// Read published AST evidence only under explicitly approved grammar builds.
    pub fn configure_published_stub(
        &self,
        policies: Vec<StubGrammarPolicy>,
    ) -> Result<(), IndexError> {
        let ast =
            crate::native_stub_certificate_projection_v1::PublishedStubAstCertificatePort::new(
                Arc::clone(&self.dispatcher.kernel),
                Arc::clone(&self.dispatcher.objects),
                policies,
            )?;
        self.configure_stub(Arc::new(ast))
    }

    /// Install the trusted AST producer behind the saved-source action route.
    /// No language or parser is inferred when this authority is absent.
    pub fn configure_stub(
        &self,
        ast: Arc<dyn quanta_index_lexical::native::stub::StubAstCertificatePort>,
    ) -> Result<(), IndexError> {
        if self.dispatcher.overlay.get().is_none() {
            return Err(IndexError::SnapshotUnavailable);
        }
        self.dispatcher
            .stub_ast
            .set(ast)
            .map_err(|_ast| IndexError::Conflict)
    }

    /// Enable bounded product read leases on the existing maintenance pump.
    pub fn configure_read_sessions(
        &self,
        config: crate::native_read_sessions::NativeReadSessionConfig,
    ) -> Result<(), IndexError> {
        if !self.maintenance_enabled {
            return Err(IndexError::InvalidInput(
                "read sessions require configured maintenance".into(),
            ));
        }
        let bytes = crate::native_read_sessions::NativeReadSessions::required_memory(&config)?;
        let memory = self.dispatcher.resources.reserve_response_memory(bytes)?;
        let sessions = crate::native_read_sessions::NativeReadSessions::new(config, memory)?;
        self.dispatcher
            .read_sessions
            .set(Arc::new(sessions))
            .map_err(|_sessions| IndexError::Conflict)
    }

    /// Install the per-request work telemetry of retained read-session
    /// queries.
    ///
    /// Guarantees:
    /// - An observer installed when a retained query enters execution receives
    ///   one [`NativeRetainedReadWork`] for that request, including a rejected
    ///   session lookup. Requests refused before gate memory admission and
    ///   queries already in flight at registration are not reported.
    ///   The covered query routes are
    ///   (`SearchText*`, `SearchHybridFile`,
    ///   `SearchHistory`, `SearchDslV1`, `SearchTextMatches`, `ReadProfile`
    ///   and the History reads), after its result is final and before its
    ///   reply is written, on the dispatching thread. Session control requests
    ///   (open, renew, status, release, settlement) are not reported.
    /// - It is read-only: it receives a copy of the charged counters after
    ///   the result is fixed, so it cannot change limits, admission, results
    ///   or replies.
    /// - At most one observer is installed per service; a second call is
    ///   refused with `Conflict`.
    ///
    /// The observer runs inside the request's dispatch, so it must be cheap,
    /// must not block and must not panic: release builds abort on panic.
    pub fn observe_retained_read_work(
        &self,
        observer: NativeRetainedReadWorkObserver,
    ) -> Result<(), IndexError> {
        self.dispatcher
            .retained_read_work
            .set(observer)
            .map_err(|_observer| IndexError::Conflict)
    }

    /// Inspect the charged rank-order share during requests and after session
    /// Release or expiry. The handle remains valid while the service runs.
    #[must_use]
    pub fn rank_share_observation(&self) -> NativeTextOrderShareObservation {
        NativeTextOrderShareObservation {
            sessions: Arc::downgrade(&self.dispatcher.read_sessions),
        }
    }

    /// Install the bounded foreground publisher source before serving requests.
    /// Publisher freshness is finite; an abrupt client crash becomes Unknown
    /// after expiry because individual SDK calls use separate UDS connections.
    pub fn configure_interaction_activity(
        &self,
        recorder: Arc<crate::native_interaction::NativeInteractionRecorder>,
    ) -> Result<(), IndexError> {
        self.dispatcher
            .interaction
            .set(recorder)
            .map_err(|_recorder| IndexError::Conflict)
    }
    /// Sample this service's actual worker and ledger. User/IDE activity is
    /// an explicit input; its absence never becomes a fabricated idle value.
    pub fn auto_signals(
        &self,
        interaction: Option<Arc<dyn NativeInteractionActivityPort>>,
        worker_lag_max_age: Duration,
        sample_ttl: Duration,
    ) -> Result<NativeAutoSignals, IndexError> {
        NativeAutoSignals::new(
            self.worker_observation(),
            self.resource_observation(),
            interaction,
            NativeAutoSignalConfig {
                resource_plan: self.execution_plan,
                background_control_enabled: self.owned_work_enabled,
                maintenance_control_enabled: self.maintenance_enabled,
                worker_lag_max_age,
                sample_ttl,
            },
        )
    }
    /// Install the policy, estimator and signal source once, before `run`.
    /// Streamed effort requests are refused while this remains unconfigured.
    pub fn configure_effort(
        &self,
        configuration: crate::native_effort_ports::NativeEffortConfiguration,
    ) -> Result<(), IndexError> {
        self.dispatcher
            .effort
            .set(configuration)
            .map_err(|_configuration| IndexError::Conflict)
    }

    /// Acquire a bounded maintenance handle before moving the service into `run`.
    #[must_use]
    pub fn maintenance_handle(&self) -> NativeIndexMaintenance {
        NativeIndexMaintenance::for_dispatcher(
            &self.dispatcher,
            &self.lease,
            self.maintenance_enabled,
        )
    }

    #[cfg(any(test, feature = "native-test-fixtures"))]
    pub fn bind(
        state_root: &Path,
        socket_path: &Path,
        limits: WorkLimits,
        descriptors: NativeAdapterDescriptors,
        resources: &NativeServiceResources,
    ) -> Result<Self> {
        let mut registry = AdapterRegistry::new();
        // These are typed descriptors, not implicit default profile members.
        registry.register(descriptors.literal, NativeLiteralIndex, |delta| {
            Ok(delta.clone())
        })?;
        registry.register(descriptors.file_map, NativeFileMap, |delta| {
            Ok(delta.clone())
        })?;
        let reader_need = ResourceNeed {
            provider_units: 0,
            ..resources.execution.interactive
        };
        let mut literal = QueryAdapterRegistry::new();
        literal.register(
            descriptors.literal,
            reader_need,
            NativeLiteralReader::new(reader_need)?,
        )?;
        let mut path = QueryAdapterRegistry::new();
        path.register(
            descriptors.file_map,
            reader_need,
            NativePathReader::new(reader_need)?,
        )?;
        Self::bind_with_capabilities(
            state_root,
            socket_path,
            limits,
            NativeServiceCapabilities {
                builders: registry,
                literal,
                path,
                text: QueryAdapterRegistry::new(),
                text_matches: QueryAdapterRegistry::new(),
                semantic: QueryAdapterRegistry::new(),
                pump: None,
                provider_attempt_pool: None,
            },
            resources,
        )
    }

    /// Binds a native service with a caller-composed typed adapter registry.
    /// The same registry serves every operation and work claim on this root.
    #[cfg(any(test, feature = "native-test-fixtures"))]
    pub fn bind_with_registry(
        state_root: &Path,
        socket_path: &Path,
        limits: WorkLimits,
        registry: AdapterRegistry,
        resources: &NativeServiceResources,
    ) -> Result<Self> {
        Self::bind_with_registry_and_pump(
            state_root,
            socket_path,
            limits,
            registry,
            resources,
            None,
        )
    }

    /// Binds separately registered native text read capabilities to the same
    /// service root and resource plan as its build adapters.
    #[cfg(any(test, feature = "native-test-fixtures"))]
    pub fn bind_with_registry_and_queries(
        state_root: &Path,
        socket_path: &Path,
        limits: WorkLimits,
        registry: AdapterRegistry,
        queries: QueryAdapterRegistry<PlannedTextRead, TextReadResult>,
        resources: &NativeServiceResources,
    ) -> Result<Self> {
        Self::bind_with_capabilities(
            state_root,
            socket_path,
            limits,
            NativeServiceCapabilities {
                builders: registry,
                literal: QueryAdapterRegistry::new(),
                path: QueryAdapterRegistry::new(),
                text: queries,
                text_matches: QueryAdapterRegistry::new(),
                semantic: QueryAdapterRegistry::new(),
                pump: None,
                provider_attempt_pool: None,
            },
            resources,
        )
    }

    /// Opt in to bounded catalog-owned background materialization.
    ///
    /// Only the
    /// listed workspace epochs are polled; the registry must contain their
    /// owner adapters. Existing bind factories leave the pump disabled.
    #[cfg(any(test, feature = "native-test-fixtures"))]
    pub fn bind_with_registry_and_pump(
        state_root: &Path,
        socket_path: &Path,
        limits: WorkLimits,
        registry: AdapterRegistry,
        resources: &NativeServiceResources,
        pump: Option<NativePumpConfig>,
    ) -> Result<Self> {
        Self::bind_with_capabilities(
            state_root,
            socket_path,
            limits,
            NativeServiceCapabilities {
                builders: registry,
                literal: QueryAdapterRegistry::new(),
                path: QueryAdapterRegistry::new(),
                text: QueryAdapterRegistry::new(),
                text_matches: QueryAdapterRegistry::new(),
                semantic: QueryAdapterRegistry::new(),
                pump,
                provider_attempt_pool: None,
            },
            resources,
        )
    }

    /// Binds all configured native capabilities under one state-root lease.
    /// Reader ceilings are validated before creating any persistent state.
    #[cfg(any(test, feature = "native-test-fixtures"))]
    pub fn bind_with_capabilities(
        state_root: &Path,
        socket_path: &Path,
        limits: WorkLimits,
        capabilities: NativeServiceCapabilities,
        resources: &NativeServiceResources,
    ) -> Result<Self> {
        Self::bind_with_capabilities_and_maintenance(
            state_root,
            socket_path,
            limits,
            capabilities,
            resources,
            None,
        )
    }

    /// Binds native capabilities with an explicit measured-RSS gate on
    /// publication start. The caller retains the admission handle for exact
    /// refusal observation; regular bind factories keep this gate disabled.
    #[cfg(any(test, feature = "native-test-fixtures"))]
    pub fn bind_with_capabilities_and_process_memory_admission(
        state_root: &Path,
        socket_path: &Path,
        limits: WorkLimits,
        capabilities: NativeServiceCapabilities,
        resources: &NativeServiceResources,
        process_memory_admission: Arc<NativeProcessMemoryAdmission>,
    ) -> Result<Self> {
        Self::bind_with_retention_and_process_memory_admission(
            state_root,
            socket_path,
            limits,
            capabilities,
            resources,
            None,
            None,
            Some(process_memory_admission),
        )
    }

    /// Enable bounded service-owned reclaim of objects already queued by
    /// their custody authority. History retirement remains explicit.
    #[cfg(any(test, feature = "native-test-fixtures"))]
    pub fn bind_with_capabilities_and_maintenance(
        state_root: &Path,
        socket_path: &Path,
        limits: WorkLimits,
        capabilities: NativeServiceCapabilities,
        resources: &NativeServiceResources,
        maintenance: Option<NativeReclaimConfig>,
    ) -> Result<Self> {
        Self::bind_with_retention(
            state_root,
            socket_path,
            limits,
            capabilities,
            resources,
            maintenance,
            None,
        )
    }

    /// Install explicit sequence-window retirement before the service opens.
    /// The existing maintenance class and manager also own this work.
    #[cfg(any(test, feature = "native-test-fixtures"))]
    pub fn bind_with_retention(
        state_root: &Path,
        socket_path: &Path,
        limits: WorkLimits,
        capabilities: NativeServiceCapabilities,
        resources: &NativeServiceResources,
        maintenance: Option<NativeReclaimConfig>,
        retention: Option<NativeRetentionConfig>,
    ) -> Result<Self> {
        Self::bind_with_retention_and_process_memory_admission(
            state_root,
            socket_path,
            limits,
            capabilities,
            resources,
            maintenance,
            retention,
            None,
        )
    }

    #[cfg(any(test, feature = "native-test-fixtures"))]
    fn bind_with_retention_and_process_memory_admission(
        state_root: &Path,
        socket_path: &Path,
        limits: WorkLimits,
        capabilities: NativeServiceCapabilities,
        resources: &NativeServiceResources,
        maintenance: Option<NativeReclaimConfig>,
        retention: Option<NativeRetentionConfig>,
        process_memory_admission: Option<Arc<NativeProcessMemoryAdmission>>,
    ) -> Result<Self> {
        let _needs = capabilities.validate_resources(resources, maintenance, retention.as_ref())?;
        let lease = Arc::new(StateRootLease::acquire(state_root)?);
        let authority = prepare_native_boot_authority(
            lease,
            socket_path,
            resources,
            &RequestBudgetV1::unbounded(),
        )?;
        Self::bind_with_boot_authority(
            authority,
            NativeSocketBinding {
                path: socket_path,
                access: SocketAccessPolicy::Private,
            },
            limits,
            capabilities,
            resources,
            maintenance,
            retention,
            process_memory_admission,
            None,
        )
    }

    pub(super) fn bind_with_boot_authority(
        authority: NativeBootAuthority,
        socket: NativeSocketBinding<'_>,
        limits: WorkLimits,
        capabilities: NativeServiceCapabilities,
        resources: &NativeServiceResources,
        maintenance: Option<NativeReclaimConfig>,
        retention: Option<NativeRetentionConfig>,
        process_memory_admission: Option<Arc<NativeProcessMemoryAdmission>>,
        product_startup: Option<NativeProductStartup<'_>>,
    ) -> Result<Self> {
        let NativeSocketBinding {
            path: socket_path,
            access: socket_access,
        } = socket;
        authority.request.checkpoint("native service bind")?;
        let (core_demand, enrichment_demand) =
            capabilities.validate_resources(resources, maintenance, retention.as_ref())?;
        let history_need = ResourceNeed {
            provider_units: 0,
            ..resources.execution.interactive
        };
        let mut history_queries = QueryAdapterRegistry::new();
        history_queries.register(
            AdapterDescriptor {
                kind: quanta_index_search_plane::native_history::NATIVE_HISTORY_KIND_V1,
                schema: quanta_index_search_plane::native_history::NATIVE_HISTORY_SCHEMA_V1,
                format: quanta_index_search_plane::native_history::NATIVE_HISTORY_FORMAT_V1,
            },
            history_need,
            quanta_index_search_plane::native_history::NativeHistoryReaderV1::new(history_need)?,
        )?;
        history_queries.validate_reservation(resources.execution.interactive)?;
        let owned_work_enabled = capabilities.pump.is_some();
        let maintenance_enabled = maintenance.is_some();
        let NativeServiceCapabilities {
            builders: registry,
            literal: literal_queries,
            path: path_queries,
            text: queries,
            text_matches: text_match_queries,
            semantic: semantic_queries,
            pump,
            provider_attempt_pool,
        } = capabilities;
        let repository_path_queries = path_queries
            .with_query_reader(quanta_index_repomap::native::NativeRepositoryPathReader::new)?;
        let ledger = NativeResourceLedger::with_maintenance(
            resources.execution,
            pump.is_some(),
            maintenance.is_some(),
        )?;
        let catalog_cache_bytes = resources.catalog_writer_cache.reservation_bytes()?;
        let catalog_cache_memory = ledger.reserve_catalog_cache(catalog_cache_bytes)?;
        // Share the remaining retained-data capacity with in-flight work.
        let dsl_cache_bytes = (resources
            .execution
            .retained_memory_headroom(pump.is_some(), maintenance.is_some())?
            .saturating_sub(catalog_cache_bytes)
            / 2)
        .min(resources.execution.interactive.memory_bytes);
        let NativeBootAuthority {
            lease,
            physical,
            io,
            request,
            retirement_approval,
        } = authority;
        let root = lease.state_root_identity_v1();
        let socket_entry = resolved_socket_entry(socket_path)?;
        lease.require_state_root_v1(root)?;
        let diagnostic_context = request.diagnostic_context().cloned();
        let object_io_observation = diagnostic_context
            .as_ref()
            .map(|_| Arc::new(ObjectIoObservation::default()));
        // Runtime construction fails before the marker, catalog or object
        // store may be created. The manager owns its Tokio runtime lifetime.
        let worker = NativeOperationWorker::start_with_resources(
            &ledger,
            resources.execution,
            core_demand,
            enrichment_demand,
            pump.as_ref().map_or(1, |config| config.max_in_flight),
        )?;
        worker.bind_provider_owner(lease.clone())?;
        let mut startup = WorkBudget::with_request(NATIVE_BOOT_WORK_LIMITS, request);
        open_native_format(root, &socket_entry, true, &physical, &mut startup)?;
        let scratch = FileScratchSpace::open_managed_with_io_budgeted(
            root.join("native-scratch-v1"),
            resources.scratch_reserved_bytes,
            io.clone(),
            &mut startup,
        )
        .context("open admitted native scratch namespace")?;
        let scratch = Arc::new(scratch.into_quota_managed_stock()?);
        // Retain the maintenance parent for managed boot operations and lock
        // files. Stock Catalog data files use the verified StateRoot quota.
        let boot_funding = io
            .enter_maintenance_scope()
            .context("admit native Catalog recovery funding")?;
        let catalog = Arc::new(
            io.open_catalog_writer(
                Duration::from_secs(2),
                resources.catalog_writer_cache,
                catalog_cache_memory,
            )
            .context("open admitted native Catalog and recover")?,
        );
        if let Some(observation) = catalog.writer_cache_observation() {
            crate::native_catalog_cache_diagnostics::record_catalog_writer_cache(
                diagnostic_context.as_ref(),
                &observation,
            );
        }
        {
            let scheduler = ledger.scheduler(NativeResourceClass::Control);
            let reservation =
                ReservationGuard::try_acquire(Arc::clone(&scheduler), resources.execution.control)
                    .ok_or_else(|| scheduler.denial())?;
            startup.bind_memory_scope(reservation.memory_scope());
            let completed = catalog.complete_legacy_source_body_quarantines(&mut startup);
            startup.bind_memory_scope(None);
            completed
                .context("complete native Source body quarantine before opening the listener")?;
        }
        // Retire one bounded page before creating this process's session.
        // OS lock custody decides death; remaining backlog retains the existing
        // recovery cursor contract and explicit maintenance authority.
        let _recovery = catalog
            .recover_read_sessions(None, MAX_RECLAIM_DRAIN_PAGE, &mut startup)
            .context("recover dead native read sessions before session birth")?;
        let object_root = root.join("native-objects");
        let lock = object_root.join(".object-namespace.lease");
        io.prepare_lock(&lock)
            .context("prepare native object namespace lock")?;
        let read = Arc::new(NativeObjectReadIo::new(Arc::clone(&physical)));
        let objects = Arc::new({
            let objects = FileObjectStore::open_managed_with_io(
                object_root,
                scratch.clone(),
                catalog.clone(),
                ManagedObjectIo {
                    namespace_lock: read.open(&lock, &mut startup)?,
                    read,
                    write: Arc::new(NativeObjectWriteIo::new(Arc::clone(&physical))),
                    reclaim: Arc::new(NativeObjectReclaimIo::new(Arc::clone(&physical))),
                },
            )
            .context("open admitted native object namespace")?;
            match &object_io_observation {
                Some(observer) => objects.with_io_observation(Arc::clone(observer)),
                None => objects,
            }
        });
        let services = KernelServices::new(
            objects.clone(),
            objects.clone(),
            catalog.clone(),
            scratch,
            resources.read_ticket_lease,
        )
        .context("open admitted native Kernel read session")?
        .with_object_map_backend(objects.clone())
        .with_projection_validator(Arc::new(
            crate::native_read_session_transport::NativeDslCommitValidator,
        ));
        let kernel = Arc::new(
            Kernel::new(services, registry).with_retained_text(
                product_startup
                    .as_ref()
                    .and_then(|product| product.retained_text),
            ),
        );
        let source_scrub = product_startup
            .as_ref()
            .and_then(|product| product.source_scrub);
        if let Some(semantic) = product_startup.and_then(|product| product.semantic) {
            let scheduler = ledger.scheduler(NativeResourceClass::Control);
            let reservation =
                ReservationGuard::try_acquire(Arc::clone(&scheduler), resources.execution.control)
                    .ok_or_else(|| scheduler.denial())?;
            startup.bind_memory_scope(reservation.memory_scope());
            let validated = semantic.validate(&catalog, &kernel, &mut startup);
            startup.bind_memory_scope(None);
            validated.context("authenticate selected Semantic coverage before enabling writes")?;
        }
        drop(boot_funding);
        let read_sessions = Arc::new(OnceLock::new());
        let dispatcher = Arc::new(NativeDispatcher {
            retirement_approval,
            read_sessions: Arc::clone(&read_sessions),
            dsl_corpus_cache: crate::native_read_session_transport::NativeDslCorpusCache::new(
                dsl_cache_bytes,
            ),
            kernel,
            catalog,
            literal_queries,
            path_queries,
            repository_path_queries,
            text_queries: queries,
            text_match_queries,
            history_queries,
            semantic_queries,
            objects,
            limits,
            worker: Arc::new(worker),
            control_scheduler: ledger.scheduler(NativeResourceClass::Control),
            pump_control_scheduler: ledger.scheduler(NativeResourceClass::BackgroundControl),
            interactive_scheduler: ledger.scheduler(NativeResourceClass::Interactive),
            enrichment_scheduler: ledger.scheduler(NativeResourceClass::Enrichment),
            resources: ledger,
            control_need: resources.execution.control,
            interactive_need: resources.execution.interactive,
            enrichment_need: resources.execution.enrichment,
            effort: OnceLock::new(),
            interaction: OnceLock::new(),
            graph: OnceLock::new(),
            installation_config_sha256: OnceLock::new(),
            overlay: OnceLock::new(),
            retained_read_work: OnceLock::new(),
            stub_ast: OnceLock::new(),
            root_lease: Arc::clone(&lease),
            wal_checkpoint_bytes: resources.physical.maintenance_reserved_bytes,
            process_memory_admission,
            physical,
            io: Arc::clone(&io),
        });
        // Direct Enrichment alone cannot fill all transport slots, even when
        // several owned Enrichment jobs execute. Catalog CAS and fences
        // arbitrate publication.
        let admission = native_server_admission()?;
        let server = UdsServer::bind_observed(
            socket_path,
            admission,
            socket_access,
            Arc::new(IpcServerCounters::for_plane("native-index")),
        )?;
        let reclaim_observation = Arc::new(NativeReclaimObservation::default());
        if maintenance.is_none() {
            reclaim_observation.close();
        }
        let retention_observation = Arc::new(NativeRetentionObservation::default());
        if retention.is_none() {
            retention_observation.close();
        }
        let pump = if pump.is_some() || maintenance.is_some() {
            Some(NativeOwnedPump::start(
                Arc::new(NativePumpServices {
                    read_sessions,
                    kernel: Arc::clone(&dispatcher.kernel),
                    worker: Arc::clone(&dispatcher.worker),
                    resources: Arc::clone(&dispatcher.resources),
                    pump_control_scheduler: Arc::clone(&dispatcher.pump_control_scheduler),
                    maintenance_scheduler: dispatcher
                        .resources
                        .scheduler(NativeResourceClass::MaintenanceControl),
                    catalog: Arc::clone(&dispatcher.catalog),
                    objects: Arc::clone(&dispatcher.objects),
                    control_need: dispatcher.control_need,
                    io: Arc::clone(&dispatcher.io),
                    diagnostic_context,
                    reclaim_observation: Arc::clone(&reclaim_observation),
                    retention_observation: Arc::clone(&retention_observation),
                }),
                pump,
                maintenance,
                retention,
                source_scrub.map(|config| {
                    (
                        config,
                        NativeIndexMaintenance::for_dispatcher(&dispatcher, &lease, true),
                    )
                }),
                server.shutdown_handle(),
            )?)
        } else {
            None
        };
        let catalog_retirement = Arc::new(NativeCatalogRetirement::new(
            Arc::clone(&dispatcher.catalog),
            Arc::clone(&io),
            Arc::clone(&lease),
        ));
        Ok(Self {
            server,
            dispatcher,
            pump,
            lease,
            provider_attempt_pool,
            execution_plan: resources.execution,
            owned_work_enabled,
            maintenance_enabled,
            object_io_observation,
            catalog_retirement,
            reclaim_observation,
            retention_observation,
        })
    }

    #[must_use]
    pub fn shutdown_handle(&self) -> ShutdownHandle {
        self.server.shutdown_handle()
    }

    /// Retry a failed checked close after external maintenance aliases retire.
    #[must_use]
    pub fn retirement_handle(&self) -> Arc<dyn RuntimeRetirementPort> {
        self.catalog_retirement.clone()
    }

    /// The handle remains readable after `run` consumes this service. Its
    /// monotonic timestamps all use the same worker-local origin.
    #[must_use]
    pub fn worker_observation(&self) -> NativeWorkerObservation {
        self.dispatcher.worker.observation()
    }

    #[must_use]
    pub fn resource_observation(&self) -> NativeResourceObservation {
        self.dispatcher.resources.observation()
    }

    /// Observe accepted connections until their response buffers have been released.
    #[must_use]
    pub fn transport_observation(&self) -> Arc<IpcServerCounters> {
        self.server.counters()
    }

    /// Automatic reclaim progress; closed when the service has no reclaim driver.
    #[must_use]
    pub fn reclaim_observation(&self) -> Arc<NativeReclaimObservation> {
        Arc::clone(&self.reclaim_observation)
    }

    /// Automatic retention progress; closed when the service has no retention driver.
    #[must_use]
    pub fn retention_observation(&self) -> Arc<NativeRetentionObservation> {
        Arc::clone(&self.retention_observation)
    }

    /// The configured regular-file authority; excludes device/RSS/total-FD claims.
    pub fn physical_observation(
        &self,
    ) -> Result<quanta_index_core::publication_capacity::CapacitySnapshot> {
        Ok(self.dispatcher.physical.capacity_snapshot()?)
    }

    /// Unassigned byte/file reserve; this is not actual device free space.
    pub fn maintenance_reserve_available(&self) -> Result<(u64, u64)> {
        Ok(self.dispatcher.physical.maintenance_available()?)
    }
}

fn finish_native_service(
    server: Result<()>,
    read_sessions: Result<(), IndexError>,
    pump: Result<(), IndexError>,
    worker: Result<(), IndexError>,
    provider: Result<(), IndexError>,
    retirement: Result<(), CoreError>,
) -> Result<()> {
    let mut failures = Vec::new();
    if let Err(error) = server {
        failures.push(format!("native listener failed: {error:#}"));
    }
    if let Err(error) = read_sessions {
        failures.push(format!("native read-session drain failed: {error}"));
    }
    if let Err(error) = pump {
        failures.push(format!("native owned pump failed: {error}"));
    }
    if let Err(error) = worker {
        failures.push(format!("native operation worker failed: {error}"));
    }
    if let Err(error) = provider {
        failures.push(format!("native provider drain failed: {error}"));
    }
    if let Err(error) = retirement {
        failures.push(format!("native Catalog retirement failed: {error}"));
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(anyhow::anyhow!(failures.join("; ")))
    }
}

#[cfg(test)]
mod native_closeout_tests {
    use super::*;

    use quanta_index_core::index::{
        CatalogView, CollectionId, Digest, GroupActivation, IndexKind, InputDomain, InstanceSpec,
        MapRoot, MemoryLifetime, OwnerKey, ProducerId, PublicationGroupId, ReadSessionRef,
        ReadTicketLease, SchemaId, SlotId, SourceCut, SourceRecord, SourceTextAdmission,
        StableOwnerId, StorageFormatId, TenantId, TicketId, TicketRecord, ViewRef, WorkspaceKey,
        WorktreeId,
    };

    fn page_fixture<R>(result: R, exhaustive: bool) -> Result<QueryOutcome<R>, IndexError> {
        let view = ViewRef {
            workspace: WorkspaceKey {
                tenant: TenantId([1; 16]),
                collection: CollectionId([2; 16]),
                worktree: WorktreeId([3; 16]),
                slot: SlotId([4; 16]),
            },
            epoch: 1,
            sequence: 1,
            digest: Digest([5; 32]),
        };
        let ticket = TicketRecord {
            lease: ReadTicketLease {
                id: TicketId([6; 16]),
                session: ReadSessionRef { id: 1, fence: 1 },
                fence: 1,
                expires_at_ms: 10_000,
            },
            view: CatalogView {
                identity: view,
                profile: ObjectRef(Digest([7; 32])),
                source: SourceCut {
                    owners: MapRoot(None),
                    paths: MapRoot(None),
                    frontiers: MapRoot(None),
                },
                projections: MapRoot(None),
                members: MapRoot(None),
                coverage: MapRoot(None),
            },
        };
        let instance = InstanceSpec {
            instance: IndexInstanceId([8; 16]),
            kind: IndexKind([9; 16]),
            group: PublicationGroupId([10; 16]),
            activation: GroupActivation::CoreRequired,
            input_domain: InputDomain::SourceLocal,
            schema: SchemaId([11; 16]),
            policy: Digest([12; 32]),
            format: StorageFormatId([13; 16]),
        };
        QueryOutcome::core_scanned(&ticket, &instance, exhaustive, result)
    }

    fn page_ledger() -> Result<
        (
            Arc<NativeResourceLedger>,
            WorkBudget,
            ReservationGuard<NativeClassScheduler>,
        ),
        IndexError,
    > {
        let need = ResourceNeed {
            cpu_units: 1,
            io_bytes: 4096,
            memory_bytes: 65_536,
            provider_units: 0,
        };
        let ledger = NativeResourceLedger::new(NativeResourcePlan {
            capacity: ResourceNeed {
                cpu_units: 8,
                io_bytes: 32_768,
                memory_bytes: 1_048_576,
                provider_units: 0,
            },
            control: need,
            interactive: need,
            core: need,
            enrichment: need,
        })?;
        let guard =
            ReservationGuard::try_acquire(ledger.scheduler(NativeResourceClass::Interactive), need)
                .ok_or(IndexError::ResourceLimited)?;
        let mut work = WorkBudget::with_request(
            WorkLimits {
                reads: 100,
                writes: 100,
                bytes: 1_000_000,
                mutations: 100,
            },
            quanta_index_core::RequestBudgetV1::for_duration(Duration::from_secs(30)),
        );
        work.bind_memory_scope(guard.memory_scope());
        Ok((ledger, work, guard))
    }

    fn admitted_page_reply(
        literal: bool,
        work: &WorkBudget,
        denied: bool,
    ) -> Result<crate::native_reply::NativeReply, IndexError> {
        let owner = OwnerKey {
            producer: ProducerId([1; 16]),
            stable_id: StableOwnerId([2; 16]),
        };
        let path_memory = work.reserve_memory(4, MemoryLifetime::Retained)?;
        let path = String::from("a.rs");
        let bytes = ObjectRef(Digest([3; 32]));
        let source = ObjectRef(Digest([4; 32]));
        let reserve = |bytes, lifetime| {
            if denied {
                Err(IndexError::ResourceLimited)
            } else {
                work.reserve_memory(bytes, lifetime)
            }
        };
        if literal {
            let hit_memory = work.reserve_memory(
                u64::try_from(std::mem::size_of::<quanta_index_lexical::native::LiteralHit>())
                    .map_err(|_error| IndexError::ResourceLimited)?,
                MemoryLifetime::Retained,
            )?;
            let hits = vec![quanta_index_lexical::native::LiteralHit::from_parts(
                owner,
                SourceRecord {
                    path,
                    bytes,
                    byte_len: 9,
                    text: SourceTextAdmission::Excluded,
                    source_repo_id: None,
                    language: None,
                },
                path_memory,
            )];
            let after_memory = work.reserve_memory(32, MemoryLifetime::Retained)?;
            let after = Some(literal_owner_cursor(&owner).to_vec());
            let page = LiteralPage::from_parts(hits, after, true, hit_memory, after_memory);
            native_literal_result(page_fixture(page, false)?, 1, None, reserve)
                .map(crate::native_reply::NativeReply::Literal)
        } else {
            let entry_memory = work.reserve_memory(
                u64::try_from(std::mem::size_of::<
                    quanta_index_repomap::native::FilePathEntry,
                >())
                .map_err(|_error| IndexError::ResourceLimited)?,
                MemoryLifetime::Retained,
            )?;
            let entries = vec![quanta_index_repomap::native::FilePathEntry::from_parts(
                owner,
                path,
                source,
                bytes,
                9,
                path_memory,
            )];
            let page = FilePathPage::from_parts(entries, false, entry_memory);
            native_path_result(page_fixture(page, true)?, "a", None, 1, reserve)
                .map(crate::native_reply::NativeReply::Path)
        }
    }

    #[test]
    fn staged_source_reply_retains_only_memory_until_canonical_emission_ends()
    -> Result<(), Box<dyn std::error::Error>> {
        let (ledger, work, guard) = page_ledger()?;
        let bytes = u64::try_from(std::mem::size_of::<ObjectRef>())?;
        let memory = work.reserve_memory(bytes, MemoryLifetime::Retained)?;
        let reference = ObjectRef(Digest([91; 32]));
        let reply = crate::native_reply::NativeReply::StagedSources(
            quanta_index_core::index::StagedObjectReferences::from_parts(vec![reference], memory)?,
        );
        drop(guard);
        let snapshot = ledger.snapshot()?;
        if snapshot.live_memory_bytes != bytes
            || snapshot.retained_memory_bytes != bytes
            || snapshot.pending_escape_bytes != 0
            || snapshot.reserved != ResourceNeed::default()
        {
            return Err("staged source reply lost data-only retained custody".into());
        }
        let canonical = NativeIndexResponse::StagedSources(vec![reference]);
        let encoded = serde_json::to_vec(&reply)?;
        if encoded != serde_json::to_vec(&canonical)?
            || serde_json::from_slice::<NativeIndexResponse>(&encoded)? != canonical
        {
            return Err("retained source reply changed canonical wire identity".into());
        }
        if ledger.snapshot()?.live_memory_bytes != bytes {
            return Err("source serialization refunded live backing early".into());
        }
        drop(reply);
        let snapshot = ledger.snapshot()?;
        if snapshot.live_memory_bytes != 0
            || snapshot.retained_memory_bytes != 0
            || snapshot.reserved != ResourceNeed::default()
        {
            return Err("source reply did not release its final allocation owner".into());
        }
        Ok(())
    }

    #[test]
    fn ordinal_map_position_keeps_only_memory_after_execution_and_final_clone()
    -> Result<(), Box<dyn std::error::Error>> {
        let (ledger, work, guard) = page_ledger()?;
        let expected = quanta_index_core::index::OrdinalMapEdit::allocation_bytes(
            7,
            None,
            Some(ObjectRef(Digest([82; 32])).into()),
        )?;
        let position = quanta_index_core::index::OrdinalMapEdit::copy_object_key_parts(
            2,
            &[b"path\0", b"ab"],
            None,
            Some(ObjectRef(Digest([82; 32]))),
            &work,
        )?;
        let continuation = position.clone();
        drop(guard);
        let snapshot = ledger.snapshot()?;
        if snapshot.live_memory_bytes != expected
            || snapshot.retained_memory_bytes != expected
            || snapshot.reserved != ResourceNeed::default()
            || snapshot.pending_escape_bytes != 0
        {
            return Err("owned edit retained an execution slot or lost key custody".into());
        }
        drop(position);
        if ledger.snapshot()?.live_memory_bytes != expected || continuation.key() != b"path\0ab" {
            return Err("cursor continuation refunded live key backing".into());
        }
        drop(continuation);
        if ledger.snapshot()?.live_memory_bytes != 0 {
            return Err("final key clone did not refund".into());
        }
        Ok(())
    }

    #[test]
    fn literal_and_path_result_custody_survives_cancel_and_shared_wire_emission()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::native_reply::NativeReply;
        for literal in [true, false] {
            let (ledger, work, guard) = page_ledger()?;
            let reply = admitted_page_reply(literal, &work, false)?;
            drop(guard);
            let before = ledger.snapshot()?;
            if before.live_memory_bytes == 0
                || before.live_memory_bytes != before.retained_memory_bytes
                || before.reserved != ResourceNeed::default()
                || before.pending_escape_bytes != 0
            {
                return Err("page result lost data-only retained custody".into());
            }
            let shared = match &reply {
                NativeReply::Literal(result) => {
                    let shared = result.clone();
                    if shared.hits.as_ptr() != result.hits.as_ptr() {
                        return Err("literal sharing copied hits".into());
                    }
                    NativeReply::Literal(shared)
                }
                NativeReply::Path(result) => {
                    let shared = result.clone();
                    if shared.entries.as_ptr() != result.entries.as_ptr() {
                        return Err("path sharing copied entries".into());
                    }
                    NativeReply::Path(shared)
                }
                NativeReply::Plain(_)
                | NativeReply::Error(_)
                | NativeReply::RepositoryPath(_)
                | NativeReply::ReadSessionProfile { .. }
                | NativeReply::ReadSessionHistoryCut { .. }
                | NativeReply::Text(_)
                | NativeReply::TextPreview(_)
                | NativeReply::TextPaths(_)
                | NativeReply::TextPathPage(_)
                | NativeReply::TextMatches(_)
                | NativeReply::TextPage(_)
                | NativeReply::DslPageV1(_)
                | NativeReply::HistoryPage(_)
                | NativeReply::HybridFile(_)
                | NativeReply::Semantic(_)
                | NativeReply::Graph(_)
                | NativeReply::Stub(_)
                | NativeReply::Overlay(_)
                | NativeReply::OverlayText(_)
                | NativeReply::OverlaySemantic(_)
                | NativeReply::EffortDone(_)
                | NativeReply::SourceOwners(_)
                | NativeReply::ProducerSourceOwners(_)
                | NativeReply::ProjectionOwners(_)
                | NativeReply::ProducerProjectionOwnersV1(_)
                | NativeReply::ProjectionSourceDiff(_)
                | NativeReply::StagedSources(_) => {
                    return Err("unexpected page reply".into());
                }
            };
            work.request().cancel_handle().cancel();
            let encoded = serde_json::to_vec(&shared)?;
            let decoded: NativeIndexResponse = serde_json::from_slice(&encoded)?;
            let valid = if let NativeIndexResponse::LiteralPage(page) = decoded {
                literal && page.has_more && page.hits.len() == 1
            } else if let NativeIndexResponse::PathPage(page) = decoded {
                !literal && !page.has_more && page.entries.len() == 1
            } else {
                false
            };
            if !valid {
                return Err("page wire shape changed".into());
            }
            drop(reply);
            if ledger.snapshot()?.live_memory_bytes != before.live_memory_bytes {
                return Err("shared page charge changed during cancellation/emission".into());
            }
            drop(shared);
            if ledger.snapshot()?.live_memory_bytes != 0 {
                return Err("last page owner leaked memory".into());
            }
        }
        Ok(())
    }

    #[test]
    fn denied_literal_and_path_conversion_releases_input_custody()
    -> Result<(), Box<dyn std::error::Error>> {
        for literal in [true, false] {
            let (ledger, work, guard) = page_ledger()?;
            if !matches!(
                admitted_page_reply(literal, &work, true),
                Err(IndexError::ResourceLimited)
            ) {
                return Err("page mapping ignored capacity denial".into());
            }
            if ledger.snapshot()?.live_memory_bytes != 0 {
                return Err("denied conversion leaked input memory".into());
            }
            drop(guard);
            if ledger.snapshot()?.reserved != ResourceNeed::default() {
                return Err("denied conversion retained execution".into());
            }
        }
        Ok(())
    }

    #[test]
    fn native_ipc_slots_preserve_core_capacity_beyond_direct_enrichment() {
        let result = native_server_admission();
        assert!(result.is_ok(), "native admission policy: {result:?}");
        if let Ok(admission) = result {
            assert!(
                admission
                    .dispatch_slots()
                    .checked_sub(DIRECT_ENRICHMENT_DISPATCH_LIMIT)
                    .is_some_and(|remaining| remaining >= PROTECTED_CORE_DISPATCH_SLOTS)
            );
            assert_eq!(
                admission.max_in_flight_per_repo(),
                admission.dispatch_slots()
            );
        }
    }

    #[test]
    fn listener_pump_worker_and_provider_failures_remain_visible_after_all_joins()
    -> Result<(), Box<dyn std::error::Error>> {
        let result = finish_native_service(
            Err(anyhow::anyhow!("listener failed")),
            Err(IndexError::Storage("read lease drain failed".into())),
            Err(IndexError::Storage("owned settlement failed".into())),
            Err(IndexError::Storage("worker failed".into())),
            Err(IndexError::Storage("physical provider unfinished".into())),
            Err(CoreError::NotReady("Catalog consumer remains".into())),
        );
        let Err(error) = result else {
            return Err("all failures must be returned".into());
        };
        let message = error.to_string();
        if !message.contains("read lease drain failed")
            || !message.contains("listener failed")
            || !message.contains("owned settlement failed")
            || !message.contains("worker failed")
            || !message.contains("physical provider unfinished")
            || !message.contains("Catalog consumer remains")
        {
            return Err(format!("native closeout lost a failure: {message}").into());
        }
        Ok(())
    }
}
