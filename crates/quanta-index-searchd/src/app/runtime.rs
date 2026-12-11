//! Composed runtime artefacts. Built once per daemon process.

use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
use std::fs::File;
#[cfg(not(unix))]
use std::fs::OpenOptions;
use std::io::Read;
use std::num::NonZeroU128;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};
use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::Result;
use fs2::FileExt;
use memchr::memchr_iter;
use quanta_index_contract::lex::{LexicalErrorCode, ParseTreeRecord};
use quanta_index_contract::{
    ChunkId, ChunkRecord, GenerationPin, GenerationSelector, LqFileScope, LqStructuralBlock,
    ProcessProviderClaimV1, SearchPlaneControlIpcRequest, SearchPlaneControlIpcResponse,
    SearchPlaneIngestIpcRequest, SearchPlaneIngestIpcResponse, SearchPlaneQueryIpcRequest,
    SearchPlaneQueryIpcResponse, SearchPlaneTrackKind,
};
use quanta_index_core::domains::structural::{
    StructuralExecutableFilter, StructuralProducerPort,
    StructuralQueryRequest as DomainStructuralQueryRequest, map_structural_budget_error,
    structural_checkpoint,
};
use quanta_index_core::publication_admission::{
    DurableControlFileAdmissionPort, PublicationResourceAdmissionPort,
};
#[cfg(unix)]
use quanta_index_core::publication_capacity::InodeKey;
use quanta_index_core::{
    AUX_EPOCH_EXPIRED_CODE, AUX_EPOCH_UNKNOWN_CODE, AuxiliaryAuthorityCatalogPort, CoreError,
    DiagnosticLaneV1, DiagnosticStageV1, DiagnosticTerminalV1, DoorFindingQuarantinePort,
    FileContributorIngestPort, FileOwnershipIngestPort, GenerationIdentityValidatePort,
    HistoryTextIndexPort, IdempotencyCatalogPort, IncompleteGenerationDiscardPort,
    IntegrityScrubPort, L2UnitEmbeddingProvider, LexicalIndexOpenPort, MetricSourcePort,
    MutationCoordinatorPort, ProcessMemoryProbePort, ProviderBudgetLedger,
    QuarantinedGenerationDiscardPort, RepoCommitRecencyIngestPort, RepoDescriptionIngestPort,
    RepoMetaIngestPort, RepoTopicIngestPort, RequestBudgetV1, SealedGenerationIdentityProbePort,
    SealedGenerationReclaimPort, SealedGenerationScanPort, SearchCorpusBatchBuildPort,
    SearchCorpusIngestPort, SemanticContentRootsPort, SemanticEgressPolicyV1,
    SemanticIndexOpenPort, SemanticIngestPort, SemanticScopeStreamBuildPort, StructuralError,
    StructuralMatchBinding, StructuralMatchCandidate, StructuralReadiness, TextEmbeddingProvider,
    TrackDiskUsagePort, WriterIdleSweepPort,
};
use quanta_index_embed::{
    CachingEmbeddingProvider, EmbeddingCacheIdentityV1, FileEmbeddingCache,
    OpenAiEmbedRequestSampleTelemetrySource, OpenAiEmbedTelemetrySource, OpenAiEmbeddingProvider,
    PotionCodeEmbeddingProvider, ProviderAttemptPool,
};

/// Provider HTTP test seam owned by the daemon composition crate. Consumers
/// need no direct dependency on the concrete embedding adapter.
#[cfg(feature = "test-provider-transport")]
pub mod test_provider_transport {
    pub use quanta_index_embed::{EmbeddingTransport, HttpResponse};
}
use quanta_index_ipc::{IpcDispatcher, IpcServerCounters, ServerAdmissionPolicy};
use quanta_index_lq_regex::{RegexErrorCode, RegexExecutor};
use quanta_index_lq_structural::{
    PreparedStructuralRegexes, StructuralAuthorityCandidate as LqStructuralAuthorityCandidate,
    StructuralAuthorityPatternError, StructuralAuthorityPatternRef, StructuralAuthorityView,
    StructuralError as LqStructuralError, StructuralErrorCode as LqStructuralErrorCode,
    StructuralPattern as LqStructuralPattern, TruthfulSubsetAuthorityMatcher,
    compile_authoritative_pattern, matcher::StructuralMatchProgress,
};
use quanta_index_search_plane::{
    ActivationPromotionParts, AuxiliaryMaterializerParts, AuxiliaryMutationCoordinator,
    BoundedQueryObsStore, CursorKeyStore, DirectHistoryMaterializer,
    DirectRuntimeMetadataMaterializer, DirectSearchCorpusMaterializer, DirectSemanticMaterializer,
    DirectStructuralMaterializer, HashingQueryTextEmbedder, HistoryIngestPort,
    HistoryTextIndexParts, Ledger, ObservabilityScrape, ProcessReadinessPort,
    ProcessRequestEventsPort, ProviderBoundaryQueryEmbedder, QuarantineService,
    QuarantineServiceParts, QueryObsSink, QueryTextEmbedderPort, RuntimeMetadataIngestPort,
    SEARCH_OWNED_SEMANTIC_DIMENSION, SearchCorpusAuthorityInspectPort,
    SearchCorpusAuthorityWritePort, SearchCorpusLifecycleOwner, SearchCorpusLifecycleParts,
    SearchCorpusMaterializerParts, SearchPlaneControlDispatcher, SearchPlaneControlDispatcherParts,
    SearchPlaneDispatcher, SearchPlaneIngestDispatcher, SnapshotInventoryAdmission,
    SnapshotRegistries, StructuralIngestPort,
};

use crate::app::boot_inventory::{self, BootInventoryReportV1, HalfSealedPair};
use crate::app::config::{
    ProviderEgressGrantConfig, ProviderWorkBudgetConfig, SearchdConfig, SemanticEmbedderProfile,
};
use crate::app::integrity_scrub::{PacedIntegrityScrubV1, ScrubSchedulerV1, ScrubTalliesV1};
use crate::app::ipc_dispatcher::{
    SearchPlaneControlIpcAdapter, SearchPlaneIngestIpcAdapter, SearchPlaneQueryIpcAdapter,
};
use crate::app::maintenance::{
    BackendProbeParts, MaintenanceMetricSource, MaintenanceParts, MaintenanceTimer,
};
use crate::app::readiness::{ProvenActive, RuntimeReadiness};
use crate::app::request_events::RuntimeRequestEvents;
use crate::app::semantic_boot;
use crate::app::server::{
    SearchPlaneControlServer, SearchPlaneIngestServer, SearchPlaneQueryServer,
};
use crate::app::socket_access::SocketRole;
use crate::app::supervisor::SupervisorStatus;
mod retirement;
use crate::app::trace_recorder::DiagnosticCaptureLeaseV1;
use retirement::RuntimeRetirementGuard;
pub use retirement::RuntimeRetirementPort;

const BENCH_DISABLE_QUERY_OBS_ENV: &str = "QUANTA_INDEX_BENCH_DISABLE_QUERY_OBS";

fn trace_boot_phase<T, E>(
    capture: Option<&DiagnosticCaptureLeaseV1>,
    stage: DiagnosticStageV1,
    work: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    trace_boot_phase_with_context(capture, stage, |_| work())
}

fn trace_boot_phase_with_context<T, E>(
    capture: Option<&DiagnosticCaptureLeaseV1>,
    stage: DiagnosticStageV1,
    work: impl FnOnce(Option<&quanta_index_core::DiagnosticContextV1>) -> Result<T, E>,
) -> Result<T, E> {
    let span = capture.and_then(|lease| {
        let context = lease.context();
        crate::app::trace_recorder::trace_span_or_health(
            context,
            context.enter(stage, DiagnosticLaneV1(0)),
        )
    });
    let child = capture
        .zip(span.as_ref())
        .map(|(lease, span)| lease.context().child_context(span));
    let result = work(child.as_ref());
    if let Some(span) = span {
        let outcome = DiagnosticTerminalV1::from_result(&result);
        let _finished = span.finish(outcome);
    }
    result
}

pub struct SearchdRuntimeParts {
    /// An explicit process capture lease, created before any state-root open.
    pub diagnostic_capture: Option<DiagnosticCaptureLeaseV1>,
    pub state_root_lease: StateRootLease,
    pub physical_retirement: Arc<dyn RuntimeRetirementPort>,
    pub search_corpus_build_port: Arc<dyn SearchCorpusBatchBuildPort + Send + Sync>,
    /// One required authority shared by journal and materialization admission.
    pub publication_admission: Arc<dyn PublicationResourceAdmissionPort>,
    /// Service-owned Control custody for the persistent cursor signing key.
    pub durable_control_file_admission: Arc<dyn DurableControlFileAdmissionPort>,
    /// Service custody for upload bodies admitted before publication events.
    pub source_upload_file_admission:
        Arc<dyn quanta_index_core::SourcePublicationUploadFileAdmissionPort>,
    /// Catalog event writes reuse their already-held publication parent.
    pub catalog_publication_funding:
        Arc<dyn quanta_index_core::publication_admission::CatalogPublicationFundingPort>,
    pub lexical_generation_scanner: Arc<dyn SealedGenerationScanPort + Send + Sync>,
    pub lexical_generation_validator: Arc<dyn GenerationIdentityValidatePort + Send + Sync>,
    pub lexical_identity_probe: Arc<dyn SealedGenerationIdentityProbePort>,
    pub lexical_incomplete_discard: Arc<dyn IncompleteGenerationDiscardPort + Send + Sync>,
    pub lexical_sealed_reclaim: Arc<dyn SealedGenerationReclaimPort + Send + Sync>,
    pub lex_open_port: Arc<dyn LexicalIndexOpenPort + Send + Sync>,
    pub repo_commit_recency_ingest_port: Arc<dyn RepoCommitRecencyIngestPort + Send + Sync>,
    pub repo_topic_ingest_port: Arc<dyn RepoTopicIngestPort + Send + Sync>,
    pub repo_description_ingest_port: Arc<dyn RepoDescriptionIngestPort + Send + Sync>,
    pub file_ownership_ingest_port: Arc<dyn FileOwnershipIngestPort + Send + Sync>,
    pub file_contributor_ingest_port: Arc<dyn FileContributorIngestPort + Send + Sync>,
    pub repo_meta_ingest_port: Arc<dyn RepoMetaIngestPort + Send + Sync>,
    pub sem_build_port: Arc<dyn SemanticScopeStreamBuildPort + Send + Sync>,
    pub semantic_generation_scanner: Arc<dyn SealedGenerationScanPort + Send + Sync>,
    pub semantic_generation_validator: Arc<dyn GenerationIdentityValidatePort + Send + Sync>,
    pub semantic_identity_probe: Arc<dyn SealedGenerationIdentityProbePort>,
    /// The content roots a sealed semantic generation carries (QI-BB-028):
    /// attested on sealed receipts, proven at activation and rehydrate.
    pub semantic_content_roots: Arc<dyn SemanticContentRootsPort + Send + Sync>,
    pub semantic_incomplete_discard: Arc<dyn IncompleteGenerationDiscardPort + Send + Sync>,
    pub semantic_sealed_reclaim: Arc<dyn SealedGenerationReclaimPort + Send + Sync>,
    pub sem_open_port: Arc<dyn SemanticIndexOpenPort + Send + Sync>,
    /// The quarantine's destructive side (QI-BB-026): one discard port per
    /// generation track.
    pub lexical_quarantine_discard: Arc<dyn QuarantinedGenerationDiscardPort + Send + Sync>,
    pub semantic_quarantine_discard: Arc<dyn QuarantinedGenerationDiscardPort + Send + Sync>,
    /// Where activation and rollback record a content defect a door
    /// proved on the generation they picked (QI-BB-026): each track's
    /// adapter re-proves it and writes the quarantine receipt.
    pub lexical_door_findings: Arc<dyn DoorFindingQuarantinePort + Send + Sync>,
    pub semantic_door_findings: Arc<dyn DoorFindingQuarantinePort + Send + Sync>,
    pub search_corpus_lifecycle: Arc<SearchCorpusLifecycleOwner>,
    /// Durable ingest operation journal (QI-BB-032, SEP-21 P02B).
    pub idempotency: Arc<dyn IdempotencyCatalogPort + Send + Sync>,
    /// The state-root-global durable mutation coordinator
    /// (`MutationCoordinatorV1`, SEP-21 P02B).
    pub mutation_coordinator: Arc<dyn MutationCoordinatorPort + Send + Sync>,
    /// Durable auxiliary authority rows (QI-BB-020).
    pub auxiliary_catalog: Arc<dyn AuxiliaryAuthorityCatalogPort + Send + Sync>,
    /// The per-epoch history text index the relevance order scores with
    /// (QI-BB-023 follow-up #1); published with every history epoch,
    /// opened by the history route, reclaimed with epoch retention.
    pub history_text_index: Arc<dyn HistoryTextIndexPort + Send + Sync>,
    /// Adapters that keep their own accounting, for the metrics scrape
    /// (QI-BB-015); the composition root adds its own sources to these.
    pub adapter_metric_sources: Vec<Arc<dyn MetricSourcePort>>,
    /// Every adapter whose sealed generations the integrity scrub proves
    /// as maintenance (QI-BB-017).
    pub integrity_scrub_ports: Vec<Arc<dyn IntegrityScrubPort + Send + Sync>>,
    /// The lexical writer cache's idle sweep, run by the maintenance timer
    /// (QI-BB-016).
    pub writer_idle_sweep: Arc<dyn WriterIdleSweepPort>,
    /// Each track's own byte walker, for the generation disk gauges the
    /// maintenance timer refreshes (QI-BB-015).
    pub lexical_disk_usage: Arc<dyn TrackDiskUsagePort>,
    pub semantic_disk_usage: Arc<dyn TrackDiskUsagePort>,
    /// Where the process reads its resident memory (QI-BB-016): the
    /// kernel in production, a script in a test.
    pub memory_probe: Arc<dyn ProcessMemoryProbePort>,
}

/// Exclusive process-lifetime ownership of one daemon state root.
///
/// The lock file is intentionally persistent; the OS lock, not file presence,
/// owns liveness. Clones share the same locked open-file description: the last
/// owner releases the lease after crashes or normal shutdown without stale-file
/// recovery heuristics. Output custody may therefore outlive runtime shutdown
/// without admitting a second writer to still-owned files.
#[derive(Clone, Debug)]
pub struct StateRootLease {
    // This owner keeps the locked open-file description alive through clones.
    _lock_file: Arc<File>,
    #[cfg(unix)]
    root_directory: Arc<File>,
    // Type/device/inode cannot change while these original FDs remain owned.
    // Live pathname permissions and lock security are never cached here.
    #[cfg(unix)]
    root_inode_v1: InodeKey,
    #[cfg(unix)]
    lock_inode_v1: InodeKey,
    state_root_identity_v1: PathBuf,
}

impl crate::app::supervisor::SupervisorGuards for StateRootLease {
    fn retire(self) -> Result<(), CoreError> {
        drop(self);
        Ok(())
    }
}

/// Borrowed existing root FD. This allocates no descriptor and retains the
/// actual lease by reference. A caller cloning the FD owns admission and
/// retirement of that clone; this DATA loan grants no publication authority.
#[cfg(unix)]
pub struct StateRootDirectoryReadRefV1<'a> {
    lease: &'a StateRootLease,
}
#[cfg(unix)]
impl StateRootDirectoryReadRefV1<'_> {
    pub fn require_current_v1(&self) -> Result<(), CoreError> {
        self.lease
            .require_current_root_at_v1(&self.lease.root_directory)
    }
}
#[cfg(unix)]
impl std::os::fd::AsFd for StateRootDirectoryReadRefV1<'_> {
    fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
        std::os::fd::AsFd::as_fd(self.lease.root_directory.as_ref())
    }
}

/// Owned root-directory custody that keeps the process lease live.
///
/// I/O borrows its directory FD through [`std::os::fd::AsFd`]. Writers retain
/// this guard until their child files and pending operations are retired; a
/// duplicated child FD alone is not a substitute for the guard. Field order
/// closes this directory FD before releasing its lease owner.
#[cfg(unix)]
#[derive(Debug)]
pub struct StateRootDirectoryV1 {
    directory: File,
    lease: StateRootLease,
}

#[cfg(unix)]
impl StateRootDirectoryV1 {
    /// Revalidate the root and held lock before a filesystem transition.
    pub fn require_current_v1(&self) -> Result<(), CoreError> {
        // This private FD is created only by duplicating this lease's root.
        self.lease.require_current_root_at_v1(&self.directory)
    }
}

#[cfg(unix)]
impl std::os::fd::AsFd for StateRootDirectoryV1 {
    fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
        std::os::fd::AsFd::as_fd(&self.directory)
    }
}

#[cfg(unix)]
impl quanta_index_ipc::SourcePublicationUploadParent for StateRootDirectoryV1 {
    fn require_current_v1(&self) -> Result<(), CoreError> {
        StateRootDirectoryV1::require_current_v1(self)
    }
}

impl StateRootLease {
    /// Take the root under [`StateRootAccessV1::Private`].
    pub fn acquire(state_root: &Path) -> Result<Self, CoreError> {
        Self::acquire_with_access(state_root, StateRootAccessV1::Private)
    }

    /// Take the root, refusing typed (`STATE_ROOT_INSECURE`) one wider than
    /// `access` allows; a created root is `0700` whatever the access.
    pub fn acquire_with_access(
        state_root: &Path,
        access: StateRootAccessV1,
    ) -> Result<Self, CoreError> {
        Self::acquire_root(state_root, access, true)
    }

    /// Take exclusive custody of an existing private root and lock. Missing
    /// entries refuse; verification never creates a root or lock as a side effect.
    pub fn acquire_existing(state_root: &Path) -> Result<Self, CoreError> {
        Self::acquire_existing_with_access(state_root, StateRootAccessV1::Private)
    }

    /// Existing-only custody under the selected access policy; no entry creation.
    pub fn acquire_existing_with_access(
        state_root: &Path,
        access: StateRootAccessV1,
    ) -> Result<Self, CoreError> {
        Self::acquire_root(state_root, access, false)
    }

    fn acquire_root(
        state_root: &Path,
        access: StateRootAccessV1,
        create: bool,
    ) -> Result<Self, CoreError> {
        #[cfg(not(unix))]
        ensure_state_root_security_supported_v1(state_root)?;
        if create {
            ensure_durable_state_root_v1(state_root)?;
        }
        let state_root_identity_v1 = canonical_state_root_identity_v1(state_root)?;
        ensure_private_state_root_v1(&state_root_identity_v1, access)?;
        #[cfg(unix)]
        let root_directory = open_state_root_directory_nofollow_v1(&state_root_identity_v1)
            .map_err(|error| {
                CoreError::Storage(format!(
                    "searchd state-root lease: open root directory {}: {error}",
                    state_root_identity_v1.display()
                ))
            })?;
        let path =
            state_root_identity_v1.join(crate::app::state_format::STATE_ROOT_LEASE_FILE_NAME);
        #[cfg(unix)]
        let opened = open_state_root_lock_nofollow_v1(&root_directory, &path, create);
        #[cfg(not(unix))]
        let opened = open_state_root_lock_nofollow_v1(&path, create);
        let file = opened.map_err(|error| {
            CoreError::Storage(format!(
                "searchd state-root lease: open {}: {error}",
                path.display()
            ))
        })?;
        match file.try_lock_exclusive() {
            Ok(()) => {
                #[cfg(unix)]
                let (root_inode_v1, lock_inode_v1) =
                    pinned_state_root_inodes_v1(&root_directory, &file)?;
                let lease = Self {
                    _lock_file: Arc::new(file),
                    #[cfg(unix)]
                    root_directory: Arc::new(root_directory),
                    #[cfg(unix)]
                    root_inode_v1,
                    #[cfg(unix)]
                    lock_inode_v1,
                    state_root_identity_v1,
                };
                // A rename/replacement during acquisition cannot return a
                // lease for a different pathname root than the held lock.
                ensure_private_state_root_v1(&lease.state_root_identity_v1, access)?;
                lease.require_state_root_v1(state_root)?;
                Ok(lease)
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => Err(CoreError::Typed {
                code: quanta_index_contract::SearchPlaneErrorCodeV2::StateRootInUse,
                message: format!(
                    "searchd state root already has a live owner: {}",
                    state_root.display()
                ),
            }),
            Err(error) => Err(CoreError::Storage(format!(
                "searchd state-root lease: lock {}: {error}",
                path.display()
            ))),
        }
    }

    pub fn require_state_root_v1(&self, state_root: &Path) -> Result<(), CoreError> {
        let observed = canonical_state_root_identity_v1(state_root)?;
        if observed != self.state_root_identity_v1 {
            return Err(CoreError::InvalidContract(format!(
                "searchd state-root lease: identity mismatch: lease={} requested={}",
                self.state_root_identity_v1.display(),
                observed.display(),
            )));
        }
        #[cfg(unix)]
        {
            let current = open_state_root_directory_nofollow_v1(&observed).map_err(|error| {
                CoreError::Storage(format!(
                    "searchd state-root lease: reopen root {}: {error}",
                    observed.display()
                ))
            })?;
            self.require_opened_state_root_v1(&current)
        }
        #[cfg(not(unix))]
        {
            Ok(())
        }
    }

    /// Prove a caller's opened root directory is the directory pinned by this
    /// lease, and that its current lock entry is still the held lock inode.
    pub fn require_opened_state_root_v1(&self, opened: &File) -> Result<(), CoreError> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;

            let candidate = opened.metadata().map_err(|error| {
                CoreError::Storage(format!(
                    "searchd state-root lease: stat opened root: {error}"
                ))
            })?;
            if !candidate.is_dir()
                || candidate.dev() != self.root_inode_v1.device
                || candidate.ino() != self.root_inode_v1.inode
            {
                return Err(CoreError::InvalidContract(
                    "searchd state-root lease: opened root directory identity mismatch".into(),
                ));
            }
            self.require_current_root_at_v1(opened)
        }
        #[cfg(not(unix))]
        {
            let _ = opened;
            ensure_state_root_security_supported_v1(&self.state_root_identity_v1)
        }
    }

    /// The caller either checked this FD's identity or owns a private duplicate
    /// created by this lease. Every call still reopens both live names.
    #[cfg(unix)]
    fn require_current_root_at_v1(&self, opened: &File) -> Result<(), CoreError> {
        use std::os::unix::fs::MetadataExt as _;

        require_held_state_root_lock_entry_v1(opened, self.lock_inode_v1)?;
        // Bind current read permission and pathname identity to the same FD.
        let current = open_state_root_directory_nofollow_v1(&self.state_root_identity_v1).map_err(
            |error| {
                CoreError::Storage(format!(
                    "searchd state-root lease: reopen canonical root: {error}"
                ))
            },
        )?;
        let current = current.metadata().map_err(|error| {
            CoreError::Storage(format!(
                "searchd state-root lease: stat canonical root: {error}"
            ))
        })?;
        if current.dev() != self.root_inode_v1.device || current.ino() != self.root_inode_v1.inode {
            return Err(CoreError::InvalidContract(
                "searchd state-root lease: canonical root directory identity mismatch".into(),
            ));
        }
        Ok(())
    }

    /// Observe the original pinned root inode after validating its live names.
    /// This fixed DATA is not another lease, build permit, or publication proof.
    #[cfg(unix)]
    pub fn observe_current_root_inode_v1(&self) -> Result<InodeKey, CoreError> {
        self.require_current_root_at_v1(&self.root_directory)?;
        Ok(self.root_inode_v1)
    }

    /// Borrow the actual pinned directory without allocating another FD.
    #[cfg(unix)]
    pub fn borrow_root_directory_read_v1(
        &self,
    ) -> Result<StateRootDirectoryReadRefV1<'_>, CoreError> {
        self.require_current_root_at_v1(&self.root_directory)?;
        Ok(StateRootDirectoryReadRefV1 { lease: self })
    }

    /// Duplicate the pinned directory FD together with a shared lease owner.
    /// This validates the current root and lock identities before handing out
    /// directory custody; it does not create another lease or expose a File
    /// that could normally outlive its lock owner.
    #[cfg(unix)]
    pub fn try_clone_root_directory_v1(&self) -> Result<StateRootDirectoryV1, CoreError> {
        self.require_current_root_at_v1(&self.root_directory)?;
        let directory = self.root_directory.try_clone().map_err(|error| {
            CoreError::Storage(format!(
                "searchd state-root lease: clone pinned root directory: {error}"
            ))
        })?;
        Ok(StateRootDirectoryV1 {
            directory,
            lease: self.clone(),
        })
    }

    #[must_use]
    pub fn state_root_identity_v1(&self) -> &Path {
        &self.state_root_identity_v1
    }
}

#[cfg(not(unix))]
fn ensure_state_root_security_supported_v1(state_root: &Path) -> Result<(), CoreError> {
    Err(CoreError::Typed {
        code: quanta_index_contract::SearchPlaneErrorCodeV2::StateRootInsecure,
        message: format!(
            "searchd state root {} cannot be admitted: owner and access control verification is not implemented on this platform",
            state_root.display(),
        ),
    })
}

#[cfg(unix)]
fn pinned_state_root_inodes_v1(
    root: &File,
    lock: &File,
) -> Result<(InodeKey, InodeKey), CoreError> {
    use std::os::unix::fs::MetadataExt as _;

    let root = root.metadata().map_err(|error| {
        CoreError::Storage(format!(
            "searchd state-root lease: stat pinned root: {error}"
        ))
    })?;
    let lock = lock.metadata().map_err(|error| {
        CoreError::Storage(format!("searchd state-root lease: stat held lock: {error}"))
    })?;
    if !root.is_dir() || !lock.is_file() {
        return Err(CoreError::InvalidContract(
            "searchd state-root lease: pinned root or lock descriptor kind differs".into(),
        ));
    }
    Ok((
        InodeKey {
            device: root.dev(),
            inode: root.ino(),
        },
        InodeKey {
            device: lock.dev(),
            inode: lock.ino(),
        },
    ))
}

#[cfg(unix)]
fn open_state_root_directory_nofollow_v1(path: &Path) -> std::io::Result<File> {
    use rustix::fs::{Mode, OFlags, open};

    open(
        path,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::DIRECTORY | OFlags::NOFOLLOW,
        Mode::empty(),
    )
    .map(File::from)
    .map_err(|error| std::io::Error::from_raw_os_error(error.raw_os_error()))
}

#[cfg(unix)]
fn open_state_root_lock_nofollow_v1(
    root: &File,
    path: &Path,
    create: bool,
) -> std::io::Result<File> {
    use rustix::fs::{Mode, OFlags, openat};
    use std::os::unix::fs::MetadataExt;

    let mut flags = OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOFOLLOW;
    if create {
        flags |= OFlags::CREATE;
    }
    let file = openat(
        root,
        Path::new(crate::app::state_format::STATE_ROOT_LEASE_FILE_NAME),
        flags,
        Mode::from_raw_mode(0o600),
    )
    .map(File::from)
    .map_err(|error| std::io::Error::from_raw_os_error(error.raw_os_error()))?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(std::io::Error::other(format!(
            "state-root lock is not a regular file: {}",
            path.display()
        )));
    }
    // A lock that already existed must still be exactly this process's
    // (S21-09): expected owner, the exact private mode, and a single
    // link — a foreign, permissive, or hard-linked lock is refused, not
    // adopted.
    if metadata.uid() != rustix::process::geteuid().as_raw() {
        return Err(std::io::Error::other(format!(
            "state-root lock is owned by another uid: {}",
            path.display()
        )));
    }
    if metadata.mode() & 0o7777 != 0o600 {
        return Err(std::io::Error::other(format!(
            "state-root lock mode is not exactly 0600: {}",
            path.display()
        )));
    }
    if metadata.nlink() != 1 {
        return Err(std::io::Error::other(format!(
            "state-root lock has more than one link: {}",
            path.display()
        )));
    }
    Ok(file)
}

#[cfg(unix)]
fn require_held_state_root_lock_entry_v1(root: &File, held: InodeKey) -> Result<(), CoreError> {
    use rustix::fs::{Mode, OFlags, openat};
    use std::os::unix::fs::MetadataExt as _;

    let current = openat(
        root,
        Path::new(crate::app::state_format::STATE_ROOT_LEASE_FILE_NAME),
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
        Mode::empty(),
    )
    .map(File::from)
    .map_err(|error| {
        CoreError::Storage(format!(
            "searchd state-root lease: reopen held lock entry: {error}"
        ))
    })?;
    let current = current.metadata().map_err(|error| {
        CoreError::Storage(format!(
            "searchd state-root lease: stat current lock: {error}"
        ))
    })?;
    if !current.is_file()
        || current.dev() != held.device
        || current.ino() != held.inode
        || current.uid() != rustix::process::geteuid().as_raw()
        || current.mode() & 0o7777 != 0o600
        || current.nlink() != 1
    {
        return Err(CoreError::InvalidContract(
            "searchd state-root lease: held lock entry identity or security changed".into(),
        ));
    }
    Ok(())
}

#[cfg(not(unix))]
fn open_state_root_lock_nofollow_v1(path: &Path, create: bool) -> std::io::Result<File> {
    if fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        return Err(std::io::Error::other(format!(
            "state-root lock is a symlink: {}",
            path.display()
        )));
    }
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(create)
        .truncate(false)
        .open(path)
}

fn canonical_state_root_identity_v1(state_root: &Path) -> Result<PathBuf, CoreError> {
    fs::canonicalize(state_root).map_err(|error| {
        CoreError::Storage(format!(
            "searchd state-root lease: resolve state-root identity {}: {error}",
            state_root.display(),
        ))
    })
}

/// Mode of a state-root directory this daemon creates: its owner only.
#[cfg(unix)]
const STATE_ROOT_DIRECTORY_MODE: u32 = 0o700;

/// How wide the state root may be (QI-BB-014).
///
/// Private: exactly `0700` — the daemon's index files, catalogs and, by
/// default, its sockets live under the root, and every wider mode is
/// refused typed, not just a writable one. Shared: the operator opened at
/// least one socket to other users, and the default socket directory sits
/// under the root, so the peers need to traverse it; the root may then
/// carry group/other traverse bits (`0710`, `0711`) but still no read or
/// write bit for them. The root is judged as the path resolves (a symlink
/// to a private directory is that directory); the socket directory's own
/// policy handles the socket parent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StateRootAccessV1 {
    Private,
    SharedTraversal,
}

impl StateRootAccessV1 {
    /// Traversal is shared when any socket admits other users.
    #[must_use]
    pub fn for_sockets(policies: &crate::app::socket_access::SocketAccessPolicies) -> Self {
        if crate::app::socket_access::SocketRole::ALL
            .iter()
            .any(|role| policies.for_role(*role).admits_others())
        {
            Self::SharedTraversal
        } else {
            Self::Private
        }
    }

    #[cfg(unix)]
    const fn admits_mode(self, mode: u32) -> bool {
        match self {
            Self::Private => mode == STATE_ROOT_DIRECTORY_MODE,
            // Owner rwx, group/other at most x.
            Self::SharedTraversal => mode & 0o7700 == 0o700 && mode & 0o066 == 0,
        }
    }

    #[cfg(unix)]
    const fn expectation(self) -> &'static str {
        match self {
            Self::Private => "exactly 0700 (chmod 700)",
            Self::SharedTraversal => {
                "0700 with at most the group/other traverse bits, since a socket is shared (chmod 711 or 710)"
            }
        }
    }
}

/// Refuse a state root wider than its policy (QI-BB-014).
///
/// A directory this daemon created is `0700`. A pre-existing one must be
/// owned by the user the daemon runs as and be no wider than
/// [`StateRootAccessV1`] allows: index files, catalogs and sockets live
/// under it, and a root others can read or write lets another local user
/// read or replace any of them under the daemon.
#[cfg(unix)]
fn ensure_private_state_root_v1(
    state_root: &Path,
    access: StateRootAccessV1,
) -> Result<(), CoreError> {
    use std::os::unix::fs::MetadataExt as _;
    let metadata = fs::metadata(state_root).map_err(|error| {
        CoreError::Storage(format!(
            "searchd state-root lease: inspect {}: {error}",
            state_root.display()
        ))
    })?;
    let owner = rustix::process::geteuid().as_raw();
    let mode = metadata.mode() & 0o7777;
    if metadata.uid() != owner || !access.admits_mode(mode) {
        return Err(CoreError::Typed {
            code: quanta_index_contract::SearchPlaneErrorCodeV2::StateRootInsecure,
            message: format!(
                "searchd state root {} is uid {} mode {mode:04o}; it must belong to uid {owner} and be {}",
                state_root.display(),
                metadata.uid(),
                access.expectation()
            ),
        });
    }
    Ok(())
}

#[cfg(not(unix))]
fn ensure_private_state_root_v1(
    state_root: &Path,
    _access: StateRootAccessV1,
) -> Result<(), CoreError> {
    ensure_state_root_security_supported_v1(state_root)
}

#[cfg(unix)]
fn create_private_directory_v1(directory: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt as _;
    fs::DirBuilder::new()
        .mode(STATE_ROOT_DIRECTORY_MODE)
        .create(directory)
}

#[cfg(not(unix))]
fn create_private_directory_v1(directory: &Path) -> std::io::Result<()> {
    fs::create_dir(directory)
}

fn ensure_durable_state_root_v1(state_root: &Path) -> Result<(), CoreError> {
    ensure_durable_state_root_with_v1(state_root, &|parent| {
        File::open(parent).and_then(|directory| directory.sync_all())
    })
}

fn ensure_durable_state_root_with_v1(
    state_root: &Path,
    sync_parent: &dyn Fn(&Path) -> std::io::Result<()>,
) -> Result<(), CoreError> {
    if state_root.is_dir() {
        return Ok(());
    }

    let mut missing: Vec<PathBuf> = Vec::new();
    let mut cursor = state_root;
    while !cursor.exists() {
        missing.push(cursor.to_path_buf());
        cursor = cursor.parent().ok_or_else(|| {
            CoreError::Storage(format!(
                "searchd state-root lease: no existing ancestor for {}",
                state_root.display()
            ))
        })?;
    }
    if !cursor.is_dir() {
        return Err(CoreError::Storage(format!(
            "searchd state-root lease: ancestor is not a directory: {}",
            cursor.display()
        )));
    }

    for directory in missing.iter().rev() {
        match create_private_directory_v1(directory) {
            Ok(()) => {}
            Err(error)
                if error.kind() == std::io::ErrorKind::AlreadyExists && directory.is_dir() => {}
            Err(error) => {
                return Err(CoreError::Storage(format!(
                    "searchd state-root lease: create {}: {error}",
                    directory.display()
                )));
            }
        }
        let parent = directory.parent().ok_or_else(|| {
            CoreError::Storage(format!(
                "searchd state-root lease: created directory has no parent: {}",
                directory.display()
            ))
        })?;
        sync_parent(parent).map_err(|error| {
            CoreError::Storage(format!(
                "searchd state-root lease: fsync parent {} after creating {}: {error}",
                parent.display(),
                directory.display()
            ))
        })?;
    }
    Ok(())
}

struct ProviderUnavailableQueryTextEmbedder;

impl QueryTextEmbedderPort for ProviderUnavailableQueryTextEmbedder {
    fn embed_query(
        &self,
        _query_text: &str,
        _budget: &RequestBudgetV1,
    ) -> Result<Vec<f32>, quanta_index_core::CoreError> {
        Err(quanta_index_core::CoreError::Typed {
            code: quanta_index_contract::SearchPlaneErrorCodeV2::Lexical(
                LexicalErrorCode::SemProviderUnavailable,
            ),
            message: "query-time embedder is not configured for this runtime".to_string(),
        })
    }

    fn model_id(&self) -> &'static str {
        // Sentinel only: this embedder always fails `embed_query` before any
        // model-identity comparison runs, so this value is never used to decide
        // a query. It must not collide with a real model id.
        "provider-unavailable"
    }

    fn model_revision(&self) -> &'static str {
        "unavailable"
    }
}

struct NoopQueryObsSink;

impl QueryObsSink for NoopQueryObsSink {
    fn emit(&self, _sample: quanta_index_search_plane::MetricSample) {}
}

/// Adapts the batch-capable [`TextEmbeddingProvider`] to the query side.
///
/// [`QueryTextEmbedderPort`] embeds one text at a time under the request's
/// budget; routing it through the same provider instance the corpus path
/// uses means the two cannot diverge on model identity.
struct QueryEmbedderAdapter(Arc<dyn TextEmbeddingProvider + Send + Sync>);

impl QueryTextEmbedderPort for QueryEmbedderAdapter {
    fn embed_query(
        &self,
        query_text: &str,
        budget: &RequestBudgetV1,
    ) -> Result<Vec<f32>, CoreError> {
        self.0
            .embed_batch_within(&[query_text], budget)?
            .into_unscoped()?
            .into_iter()
            .next()
            .ok_or_else(|| {
                CoreError::Storage("embedder returned no vector for query text".to_string())
            })
    }

    fn model_id(&self) -> &str {
        self.0.model_id()
    }

    fn model_revision(&self) -> &str {
        self.0.model_revision()
    }
}

/// The supervisor id provider reservations enroll to (S21-08).
///
/// The name is fixed at composition so reserved work always has an
/// owner; the supervisor that actually spawns/registers/cancels/joins
/// it is P08 (S21-09).
const PROVIDER_SUPERVISOR_ID: &str = "searchd-provider-supervisor";

/// The query-side and corpus-side embedders resolved for one profile.
///
/// Both halves are backed by the same provider for `Hash`/`OpenAi` so model
/// identity matches; for `Unavailable` the query embedder fails closed while
/// the corpus still hash-derives (the deliberate degraded-config contract).
/// `metric_sources` carries whatever the profile built that keeps its own
/// accounting (the embedding cache), for the metrics scrape (QI-BB-015).
/// `provider_ledger` is the process-global provider work ledger the query
/// boundary reserves against (S21-08); `source_egress_policy` gates the
/// corpus derivation batches (`None` is a local-only composition).
/// `provider_attempt_pool` is the supervisor-owned attempt pool (S21-09),
/// present exactly when the composition can spawn attempt threads.
struct SemanticEmbedders {
    query: Arc<dyn QueryTextEmbedderPort + Send + Sync>,
    corpus: Arc<dyn TextEmbeddingProvider + Send + Sync>,
    metric_sources: Vec<Arc<dyn MetricSourcePort>>,
    provider_ledger: Arc<ProviderBudgetLedger>,
    source_egress_policy: Option<SemanticEgressPolicyV1>,
    provider_attempt_pool: Option<Arc<ProviderAttemptPool>>,
}

/// Resolve the (query embedder, corpus embedder) pair for a profile.
///
/// See [`SemanticEmbedders`] for the identity contract the pair upholds.
/// The query half sits behind the provider boundary (S21-08): admission,
/// the declared-model gate and the global reservation run before any
/// provider I/O, and every settlement lands in the ledger's audit ring.
/// An `OpenAi` profile whose egress grant is incomplete refuses boot —
/// external egress without an explicit grant never serves.
#[cfg(test)]
fn build_semantic_embedders(
    profile: &SemanticEmbedderProfile,
    state_root: &Path,
    budget: &ProviderWorkBudgetConfig,
    grant: &ProviderEgressGrantConfig,
) -> Result<SemanticEmbedders, CoreError> {
    build_semantic_embedders_with_transport(profile, state_root, budget, grant, false, None)
}

fn build_semantic_embedders_with_transport(
    profile: &SemanticEmbedderProfile,
    state_root: &Path,
    budget: &ProviderWorkBudgetConfig,
    grant: &ProviderEgressGrantConfig,
    request_sample_metrics: bool,
    transport: Option<Box<dyn quanta_index_embed::EmbeddingTransport>>,
) -> Result<SemanticEmbedders, CoreError> {
    let provider_ledger = Arc::new(ProviderBudgetLedger::new(budget.to_budget())?);
    match profile {
        SemanticEmbedderProfile::Hash { dimension } => {
            let provider: Arc<dyn TextEmbeddingProvider + Send + Sync> =
                Arc::new(HashingQueryTextEmbedder::new(*dimension));
            let inner: Arc<dyn QueryTextEmbedderPort + Send + Sync> =
                Arc::new(QueryEmbedderAdapter(Arc::clone(&provider)));
            Ok(SemanticEmbedders {
                query: Arc::new(ProviderBoundaryQueryEmbedder::new(
                    inner,
                    Arc::clone(&provider_ledger),
                    SemanticEgressPolicyV1::Loopback,
                    PROVIDER_SUPERVISOR_ID,
                )),
                corpus: provider,
                metric_sources: Vec::new(),
                provider_ledger,
                source_egress_policy: None,
                provider_attempt_pool: None,
            })
        }
        SemanticEmbedderProfile::PotionCode {
            model_dir,
            encoding,
        } => {
            let model =
                PotionCodeEmbeddingProvider::from_local_dir_with_policy(model_dir, *encoding)?;
            let normalized = L2UnitEmbeddingProvider::new(model)?;
            let raw_norms: Arc<dyn MetricSourcePort> = normalized.raw_norm_tallies();
            let provider: Arc<dyn TextEmbeddingProvider + Send + Sync> = Arc::new(normalized);
            let inner: Arc<dyn QueryTextEmbedderPort + Send + Sync> =
                Arc::new(QueryEmbedderAdapter(Arc::clone(&provider)));
            Ok(SemanticEmbedders {
                query: Arc::new(ProviderBoundaryQueryEmbedder::new(
                    inner,
                    Arc::clone(&provider_ledger),
                    SemanticEgressPolicyV1::Loopback,
                    PROVIDER_SUPERVISOR_ID,
                )),
                corpus: provider,
                metric_sources: vec![raw_norms],
                provider_ledger,
                source_egress_policy: None,
                provider_attempt_pool: None,
            })
        }
        SemanticEmbedderProfile::OpenAi {
            model,
            model_revision,
            dimension,
            api_key,
            tuning,
        } => {
            // Thread the env-resolved operational knobs into the provider config
            // (mapping owned + unit-tested on OpenAiEmbedderTuning::provider_config).
            let provider_config = tuning.provider_config(
                model.clone(),
                model_revision.clone(),
                *dimension,
                api_key.clone(),
            );
            let (model_id, model_revision, _, _) = provider_config.model_metadata()?;
            let egress_grant = grant.to_grant("openai", &model_id, model_revision);
            let max_request_cost_micros =
                budget.openai_max_request_cost_micros.ok_or_else(|| CoreError::Typed {
                    code: quanta_index_core::PROVIDER_EGRESS_DENIED_CODE,
                    message: "OpenAI egress requires QUANTA_INDEX_PROVIDER_OPENAI_MAX_REQUEST_COST_MICROS"
                        .into(),
                })?;
            let (openai, budget_metrics) = OpenAiEmbeddingProvider::new_approved(
                provider_config,
                &egress_grant,
                Arc::clone(&provider_ledger),
                max_request_cost_micros,
                transport,
            )?;
            let attempt_pool = openai.attempt_pool();
            // Raw provider output is unit-normalized by the shared wrapper
            // before either the cache or a path sees it (QI-BB-031).
            let normalized = L2UnitEmbeddingProvider::new(openai)?;
            // The provider's retry/transport/HTTP failure counters reach the
            // scrape as `embed_provider_…` (QI-BB-009 #5, QI-BB-015), and
            // how far its raw vectors were from unit as
            // `semantic_embedding_raw_…` (QI-BB-031 #4).
            let raw_norms: Arc<dyn MetricSourcePort> = normalized.raw_norm_tallies();
            let provider_metrics: Arc<dyn MetricSourcePort> = if request_sample_metrics {
                Arc::new(OpenAiEmbedRequestSampleTelemetrySource)
            } else {
                Arc::new(OpenAiEmbedTelemetrySource)
            };
            let mut metric_sources: Vec<Arc<dyn MetricSourcePort>> =
                vec![provider_metrics, raw_norms];
            if request_sample_metrics {
                metric_sources.push(budget_metrics);
            }
            let provider: Arc<dyn TextEmbeddingProvider + Send + Sync> = if tuning.cache_enabled {
                // Persistent content-hash cache under the identity's own
                // namespace (model, revision, dimension, policy — QI-BB-028)
                // so rebuilds / incrementals avoid paid re-embedding of
                // unchanged chunks and a revision rotation never reuses the
                // previous revision's vectors.
                let identity = EmbeddingCacheIdentityV1::of(&normalized);
                let cache = Arc::new(FileEmbeddingCache::new(
                    &state_root.join("embed-cache"),
                    &identity,
                    tuning.cache_retention,
                )?);
                let open_source: Arc<dyn MetricSourcePort> = cache.clone();
                metric_sources.push(open_source);
                let caching = Arc::new(CachingEmbeddingProvider::new(
                    Box::new(normalized),
                    Box::new(SharedFileEmbeddingCache(cache)),
                ));
                let cache_source: Arc<dyn MetricSourcePort> = caching.clone();
                metric_sources.push(cache_source);
                caching
            } else {
                Arc::new(normalized)
            };
            let policy = SemanticEgressPolicyV1::External(egress_grant);
            let inner: Arc<dyn QueryTextEmbedderPort + Send + Sync> =
                Arc::new(QueryEmbedderAdapter(Arc::clone(&provider)));
            Ok(SemanticEmbedders {
                query: Arc::new(ProviderBoundaryQueryEmbedder::new(
                    inner,
                    Arc::clone(&provider_ledger),
                    policy.clone(),
                    PROVIDER_SUPERVISOR_ID,
                )),
                corpus: provider,
                metric_sources,
                provider_ledger,
                source_egress_policy: Some(policy),
                provider_attempt_pool: Some(attempt_pool),
            })
        }
        SemanticEmbedderProfile::LocalCode { binding, tuning } => {
            let egress_grant = local_code_egress_grant(grant, &binding.endpoint())?;
            binding.verify_health(tuning.timeout.min(Duration::from_secs(5)))?;
            let config = quanta_index_embed::OpenAiProviderConfig::new_local_code(binding)
                .with_max_batch(tuning.max_batch)
                .with_max_estimated_tokens_per_request(tuning.max_estimated_tokens_per_request)
                .with_max_retries(tuning.max_retries)
                .with_timeout(tuning.timeout)
                .with_concurrency(tuning.concurrency);
            let local = match transport {
                Some(transport) => OpenAiEmbeddingProvider::new(config, transport)?,
                None => OpenAiEmbeddingProvider::with_reqwest(config)?,
            };
            let attempt_pool = Arc::new(ProviderAttemptPool::new(tuning.concurrency)?);
            let local = local.with_attempt_pool(Arc::clone(&attempt_pool));
            let normalized = L2UnitEmbeddingProvider::new(local)?;
            let raw_norms: Arc<dyn MetricSourcePort> = normalized.raw_norm_tallies();
            let mut metric_sources: Vec<Arc<dyn MetricSourcePort>> =
                vec![Arc::new(OpenAiEmbedTelemetrySource), raw_norms];
            let provider: Arc<dyn TextEmbeddingProvider + Send + Sync> = if tuning.cache_enabled {
                let identity = EmbeddingCacheIdentityV1::of(&normalized);
                let cache = Arc::new(FileEmbeddingCache::new(
                    &state_root.join("embed-cache"),
                    &identity,
                    tuning.cache_retention,
                )?);
                metric_sources.push(cache.clone());
                let caching = Arc::new(CachingEmbeddingProvider::new(
                    Box::new(normalized),
                    Box::new(SharedFileEmbeddingCache(cache)),
                ));
                metric_sources.push(caching.clone());
                caching
            } else {
                Arc::new(normalized)
            };
            if provider.model_id() != quanta_index_embed::LOCAL_CODE_MODEL_ID
                || provider.model_revision() != quanta_index_embed::LOCAL_CODE_MODEL_REVISION
            {
                return Err(CoreError::InvalidContract(
                    "local code provider identity drift".into(),
                ));
            }
            let policy = SemanticEgressPolicyV1::External(egress_grant);
            let inner: Arc<dyn QueryTextEmbedderPort + Send + Sync> =
                Arc::new(QueryEmbedderAdapter(Arc::clone(&provider)));
            Ok(SemanticEmbedders {
                query: Arc::new(ProviderBoundaryQueryEmbedder::new(
                    inner,
                    Arc::clone(&provider_ledger),
                    policy.clone(),
                    PROVIDER_SUPERVISOR_ID,
                )),
                corpus: provider,
                metric_sources,
                provider_ledger,
                source_egress_policy: Some(policy),
                provider_attempt_pool: Some(attempt_pool),
            })
        }
        SemanticEmbedderProfile::Unavailable => {
            let corpus: Arc<dyn TextEmbeddingProvider + Send + Sync> = Arc::new(
                HashingQueryTextEmbedder::new(SEARCH_OWNED_SEMANTIC_DIMENSION),
            );
            Ok(SemanticEmbedders {
                query: Arc::new(ProviderUnavailableQueryTextEmbedder),
                corpus,
                metric_sources: Vec::new(),
                provider_ledger,
                source_egress_policy: None,
                provider_attempt_pool: None,
            })
        }
    }
}

fn local_code_egress_grant(
    grant: &ProviderEgressGrantConfig,
    endpoint: &str,
) -> Result<quanta_index_core::SemanticEgressGrantV1, CoreError> {
    if grant.endpoint != endpoint || !grant.source_content_consent {
        return Err(CoreError::InvalidContract(
            "local code source grant must name the exact loopback embedding endpoint and consent"
                .into(),
        ));
    }
    let egress = grant.to_grant(
        "local-code",
        quanta_index_embed::LOCAL_CODE_MODEL_ID,
        quanta_index_embed::LOCAL_CODE_MODEL_REVISION,
    );
    egress.validate()?;
    Ok(egress)
}

/// The file store behind an `Arc`, so the scrape can read its open report
/// while the caching provider owns the store's traffic.
struct SharedFileEmbeddingCache(Arc<FileEmbeddingCache>);

impl quanta_index_embed::EmbeddingCache for SharedFileEmbeddingCache {
    fn get(&self, key: &quanta_index_embed::EmbeddingCacheKey) -> Option<Vec<f32>> {
        self.0.get(key)
    }

    fn put(&self, key: &quanta_index_embed::EmbeddingCacheKey, vector: &[f32]) {
        self.0.put(key, vector);
    }

    fn evict(&self, key: &quanta_index_embed::EmbeddingCacheKey) {
        self.0.evict(key);
    }

    fn stats(&self) -> quanta_index_embed::EmbeddingCacheStats {
        self.0.stats()
    }
}

struct LedgerStructuralProducer {
    ledger: Arc<RwLock<Ledger>>,
}

impl LedgerStructuralProducer {
    fn new(ledger: Arc<RwLock<Ledger>>) -> Self {
        Self { ledger }
    }

    fn snapshot(
        &self,
        pin: &GenerationPin,
        epoch: quanta_index_contract::AuxEpochV1,
    ) -> Result<Arc<quanta_index_search_plane::readiness::StructuralAuthorityState>, StructuralError>
    {
        Ok(self
            .ledger
            .read()
            .map_err(|err| {
                StructuralError::ProducerExecution(format!("structural ledger poisoned: {err}"))
            })?
            .structural_read_at(
                &pin.repo_id,
                &pin.revision_id,
                pin.manifest_generation,
                Some(epoch),
                Instant::now(),
            )
            .map_err(map_structural_read_error)?
            .ok_or(StructuralError::GenerationNotReady)?
            .state)
    }
}

impl StructuralProducerPort for LedgerStructuralProducer {
    fn readiness(
        &self,
        request: &DomainStructuralQueryRequest,
        budget: &RequestBudgetV1,
    ) -> Result<StructuralReadiness, StructuralError> {
        let pin = resolve_structural_pin(request)?;
        let state = self.snapshot(&pin, request.aux_epoch)?;
        if state.parse_trees().is_empty() {
            return Ok(StructuralReadiness::GenerationNotReady);
        }
        for chunk_id in state.parse_trees().keys() {
            structural_checkpoint(budget, "structural:readiness-chunk")?;
            if !state.chunks().contains_key(chunk_id) {
                return Ok(StructuralReadiness::ShardUnavailable);
            }
        }
        Ok(StructuralReadiness::Ready)
    }

    fn execute(
        &self,
        request: &DomainStructuralQueryRequest,
        budget: &RequestBudgetV1,
    ) -> Result<Vec<StructuralMatchCandidate>, StructuralError> {
        execute_structural_snapshot_v1(request, budget, |pin| {
            self.snapshot(pin, request.aux_epoch)
        })
    }
}

/// Native and Legacy reads use the same structural matcher and capture
/// projection. The caller supplies an already validated immutable snapshot.
pub fn native_dsl_structural_producer_v1(
    state: Arc<quanta_index_search_plane::readiness::StructuralAuthorityState>,
) -> Arc<dyn StructuralProducerPort + Send + Sync> {
    Arc::new(NativeDslStructuralProducerV1(state))
}

struct NativeDslStructuralProducerV1(
    Arc<quanta_index_search_plane::readiness::StructuralAuthorityState>,
);

impl StructuralProducerPort for NativeDslStructuralProducerV1 {
    fn readiness(
        &self,
        _request: &DomainStructuralQueryRequest,
        _budget: &RequestBudgetV1,
    ) -> Result<StructuralReadiness, StructuralError> {
        Ok(StructuralReadiness::Ready)
    }

    fn execute(
        &self,
        request: &DomainStructuralQueryRequest,
        budget: &RequestBudgetV1,
    ) -> Result<Vec<StructuralMatchCandidate>, StructuralError> {
        execute_structural_snapshot_v1(request, budget, |_| Ok(Arc::clone(&self.0)))
    }
}

fn execute_structural_snapshot_v1(
    request: &DomainStructuralQueryRequest,
    budget: &RequestBudgetV1,
    snapshot: impl FnOnce(
        &GenerationPin,
    ) -> Result<
        Arc<quanta_index_search_plane::readiness::StructuralAuthorityState>,
        StructuralError,
    >,
) -> Result<Vec<StructuralMatchCandidate>, StructuralError> {
    quanta_index_core::domains::structural::structural_checkpoint(budget, "structural:compile")?;
    let pin = resolve_structural_pin(request)?;
    // Compile every filter before any short circuit or candidate traversal.
    // This also rejects malformed filters for an empty candidate universe.
    let filters = CompiledStructuralFilters::compile(&request.filters, budget)?;
    quanta_index_core::domains::structural::structural_checkpoint(
        budget,
        "structural:where-regex",
    )?;
    let regexes =
        PreparedStructuralRegexes::from_block_with_compiler(&request.pattern, |pattern| {
            quanta_index_search_plane::native_dsl::compile_structural_regex_admitted_v1(
                pattern, budget,
            )
            .map_err(map_structural_budget_error)
            .map_err(LiveStructuralMatchError::Admission)
        })
        .map_err(map_live_structural_match_error)?;
    if !filters.repo_matches(&pin, budget)? {
        return Ok(Vec::new());
    }
    let requested_lang = request
        .requested_lang
        .as_deref()
        .or(request.pattern.lang.as_deref())
        .map(str::trim)
        .filter(|lang| !lang.is_empty());
    // The request pins the structural authority epoch the whole query
    // reads (QI-BB-020 W2): every leaf executes against that snapshot,
    // and an epoch the ledger no longer retains — or never had — is
    // refused typed rather than served from the current one.
    let state = snapshot(&pin)?;
    let requested_pattern = requested_lang
        .map(|lang| compile_live_structural_pattern(&request.pattern, lang))
        .transpose()?;
    let mut results = Vec::new();
    let mut observed_unsupported_lang: Option<String> = None;
    let mut saw_supported_lang = false;
    let mut inferred_patterns = BTreeMap::new();
    visit_structural_parse_trees(
        &state,
        request.candidate_scope.as_deref(),
        budget,
        |chunk_id, tree| {
            let tree_lang = tree.lang.as_str();
            if let Some(lang) = requested_lang
                && tree_lang != lang
            {
                return Ok(());
            }
            let compiled_pattern: &LqStructuralPattern =
                if let Some(pattern) = requested_pattern.as_ref() {
                    pattern
                } else {
                    match inferred_patterns.entry(tree_lang) {
                        Entry::Occupied(entry) => entry.into_mut(),
                        Entry::Vacant(entry) => {
                            match compile_live_structural_pattern(&request.pattern, tree_lang) {
                                Ok(pattern) => entry.insert(pattern),
                                Err(StructuralError::LangNotSupported(lang)) => {
                                    if observed_unsupported_lang.is_none() {
                                        observed_unsupported_lang = Some(lang);
                                    }
                                    return Ok(());
                                }
                                Err(err) => return Err(err),
                            }
                        }
                    }
                };
            saw_supported_lang = true;
            let authority_pattern = lower_live_authority_pattern(compiled_pattern)?;
            let chunk = state
                .chunks()
                .get(chunk_id)
                .ok_or(StructuralError::ShardUnavailable)?;
            if !filters.chunk_matches(chunk, budget)? {
                return Ok(());
            }
            let authority_candidates = TruthfulSubsetAuthorityMatcher::new()
                .match_authority_prepared_with_progress(
                    authority_pattern,
                    StructuralAuthorityView::new(chunk.text.as_ref(), tree),
                    &regexes,
                    |progress| {
                        admit_structural_match_progress(budget, progress)
                            .map_err(LiveStructuralMatchError::Admission)
                    },
                )
                .map_err(map_live_structural_match_error)?;
            for candidate in &authority_candidates {
                structural_checkpoint(budget, "structural:project-candidate")?;
                budget
                    .reserve_structural_rows_v1::<StructuralMatchCandidate>(
                        1,
                        Some(0),
                        "structural:producer-rows",
                    )
                    .map_err(map_structural_budget_error)?;
                results.push(project_structural_candidate(
                    chunk_id, chunk, candidate, budget,
                )?);
            }
            Ok(())
        },
    )?;
    if requested_lang.is_none()
        && !saw_supported_lang
        && let Some(lang) = observed_unsupported_lang
    {
        return Err(StructuralError::LangNotSupported(lang));
    }
    Ok(results)
}

fn visit_structural_parse_trees<'state>(
    state: &'state quanta_index_search_plane::readiness::StructuralAuthorityState,
    scope: Option<&[String]>,
    budget: &RequestBudgetV1,
    mut visit: impl FnMut(&'state ChunkId, &'state ParseTreeRecord) -> Result<(), StructuralError>,
) -> Result<(), StructuralError> {
    let Some(scope) = scope else {
        for (id, tree) in state.parse_trees() {
            structural_checkpoint(budget, "structural:chunk")?;
            visit(id, tree)?;
        }
        return Ok(());
    };
    // Evaluator seeds already arrive in candidate-ID order. Direct port calls
    // may carry arbitrary order or duplicates.
    let mut previous = "";
    for id in scope {
        structural_checkpoint(budget, "structural:producer-scope")?;
        if previous > id.as_str() {
            let ordered = scope
                .iter()
                .map(|id| {
                    structural_checkpoint(budget, "structural:producer-scope")?;
                    Ok(id.as_str())
                })
                .collect::<Result<BTreeSet<_>, StructuralError>>()?;
            return visit_scoped_structural_parse_trees(state, ordered.into_iter(), budget, visit);
        }
        previous = id.as_str();
    }
    visit_scoped_structural_parse_trees(state, scope.iter().map(String::as_str), budget, visit)
}

fn visit_scoped_structural_parse_trees<'state, 'id>(
    state: &'state quanta_index_search_plane::readiness::StructuralAuthorityState,
    ids: impl Iterator<Item = &'id str>,
    budget: &RequestBudgetV1,
    mut visit: impl FnMut(&'state ChunkId, &'state ParseTreeRecord) -> Result<(), StructuralError>,
) -> Result<(), StructuralError> {
    let mut previous = None;
    for id in ids {
        structural_checkpoint(budget, "structural:scoped-chunk")?;
        if previous == Some(id) {
            continue;
        }
        previous = Some(id);
        if let Some((id, tree)) = state.parse_trees().get_key_value(id) {
            visit(id, tree)?;
        }
    }
    Ok(())
}

/// The structural producer's typed refusal for a ledger read at a pinned
/// epoch: the two epoch refusals keep their wire codes, anything else is
/// a producer execution failure.
fn map_structural_read_error(err: CoreError) -> StructuralError {
    match err {
        CoreError::Typed { code, message } if code == AUX_EPOCH_EXPIRED_CODE => {
            StructuralError::AuxEpochExpired(message)
        }
        CoreError::Typed { code, message } if code == AUX_EPOCH_UNKNOWN_CODE => {
            StructuralError::AuxEpochUnknown(message)
        }
        other @ (CoreError::InvalidContract(_)
        | CoreError::Typed { .. }
        | CoreError::NotReady(_)
        | CoreError::NotImplemented(_)
        | CoreError::NotFound(_)
        | CoreError::Storage(_)
        | CoreError::StorageIo { .. }) => StructuralError::ProducerExecution(format!(
            "structural ledger read at the pinned epoch failed: {other}"
        )),
    }
}

struct CompiledStructuralFilters {
    repo: Vec<RegexExecutor>,
    file: Vec<(LqFileScope, RegexExecutor)>,
}

impl CompiledStructuralFilters {
    fn compile(
        filters: &[StructuralExecutableFilter],
        budget: &RequestBudgetV1,
    ) -> Result<Self, StructuralError> {
        let mut compiled = Self {
            repo: Vec::new(),
            file: Vec::new(),
        };
        for filter in filters {
            quanta_index_core::domains::structural::structural_checkpoint(
                budget,
                "structural:filter-regex",
            )?;
            match filter {
                StructuralExecutableFilter::RepoRegexNoRev { pattern } => compiled
                    .repo
                    .push(compile_structural_filter_regex("repo", pattern, budget)?),
                StructuralExecutableFilter::FileRegex { pattern, scope } => compiled.file.push((
                    *scope,
                    compile_structural_filter_regex("file", pattern, budget)?,
                )),
            }
        }
        Ok(compiled)
    }

    fn repo_matches(
        &self,
        pin: &GenerationPin,
        budget: &RequestBudgetV1,
    ) -> Result<bool, StructuralError> {
        for executor in &self.repo {
            let matched = quanta_index_search_plane::native_dsl::verify_structural_regex_v1(
                executor,
                pin.repo_id.as_str(),
                budget,
            )
            .map_err(map_structural_budget_error)?;
            if !matched {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn chunk_matches(
        &self,
        chunk: &ChunkRecord,
        budget: &RequestBudgetV1,
    ) -> Result<bool, StructuralError> {
        let path = chunk.repo_relative_path.as_str();
        for (scope, executor) in &self.file {
            let matched = quanta_index_search_plane::native_dsl::verify_structural_path_regex_v1(
                *scope, executor, path, budget,
            )
            .map_err(map_structural_budget_error)?;
            if !matched {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn compile_structural_filter_regex(
    filter_name: &str,
    pattern: &str,
    budget: &RequestBudgetV1,
) -> Result<RegexExecutor, StructuralError> {
    quanta_index_search_plane::native_dsl::compile_structural_regex_admitted_v1(pattern, budget)
        .map_err(map_structural_budget_error)?
        .map_err(|err| {
            let detail = format!("{filter_name} filter pattern failed to compile as regex: {err}");
            match err.code {
                RegexErrorCode::ParseFail | RegexErrorCode::ForbiddenSyntax => {
                    StructuralError::InvalidRequest(detail)
                }
                RegexErrorCode::PlanLimitExceeded => {
                    StructuralError::RegexPlanLimitExceeded(detail)
                }
                RegexErrorCode::RegexPrefilterUnusable
                | RegexErrorCode::QueryTimeout
                | RegexErrorCode::Interrupted
                | RegexErrorCode::ExecutionInternal => StructuralError::ProducerExecution(detail),
            }
        })
}

fn resolve_structural_pin(
    request: &DomainStructuralQueryRequest,
) -> Result<GenerationPin, StructuralError> {
    match &request.generation {
        GenerationSelector::Pinned(pin) => Ok(pin.clone()),
        GenerationSelector::Active { .. } | GenerationSelector::ResolvedActive { .. } => {
            Err(StructuralError::InvalidRequest(
                "search-plane structural producer requires a pinned generation".to_string(),
            ))
        }
    }
}

fn compile_live_structural_pattern(
    block: &LqStructuralBlock,
    lang: &str,
) -> Result<LqStructuralPattern, StructuralError> {
    compile_authoritative_pattern(block, lang).map_err(|err| match err.code {
        LqStructuralErrorCode::StrLangNotSupported => {
            StructuralError::LangNotSupported(lang.to_string())
        }
        LqStructuralErrorCode::StrHoleKindUnsupported => {
            StructuralError::HoleKindUnsupported(err.to_string())
        }
        LqStructuralErrorCode::StrParseFail
        | LqStructuralErrorCode::StrInvalidMetavar
        | LqStructuralErrorCode::PlanLimitExceeded
        | LqStructuralErrorCode::RegexInvalidPattern => {
            StructuralError::InvalidRequest(err.to_string())
        }
        LqStructuralErrorCode::RegexPlanLimitExceeded => {
            StructuralError::RegexPlanLimitExceeded(err.to_string())
        }
        LqStructuralErrorCode::RegexExecutionInternal => {
            StructuralError::ProducerExecution(err.to_string())
        }
    })
}

fn lower_live_authority_pattern(
    pattern: &LqStructuralPattern,
) -> Result<StructuralAuthorityPatternRef<'_>, StructuralError> {
    StructuralAuthorityPatternRef::try_from(pattern).map_err(|err| match err {
        StructuralAuthorityPatternError::UnsupportedShape => StructuralError::InvalidRequest(
            "the current structural adapter set executes only parse-tree-authoritative structural shapes: descendant anchors, contiguous sibling sequences, variadic holes, where constraints, and inside/outside context".to_string(),
        ),
    })
}

enum LiveStructuralMatchError {
    Matcher(LqStructuralError),
    Admission(StructuralError),
}

fn map_live_structural_match_error(error: LiveStructuralMatchError) -> StructuralError {
    match error {
        LiveStructuralMatchError::Matcher(cause) => map_live_authority_error(cause),
        LiveStructuralMatchError::Admission(cause) => cause,
    }
}

fn admit_structural_match_progress(
    budget: &RequestBudgetV1,
    progress: StructuralMatchProgress,
) -> Result<(), StructuralError> {
    match progress {
        StructuralMatchProgress::Checkpoint => budget.checkpoint("structural:parse-tree-walk"),
        StructuralMatchProgress::Work(units) => budget.charge_structural_work_v1(
            u64::try_from(units).unwrap_or(u64::MAX),
            "structural:parse-tree-work",
        ),
        StructuralMatchProgress::SourceBytes(bytes) => budget.charge_structural_work_v1(
            u64::try_from(bytes.div_ceil(1024)).unwrap_or(u64::MAX),
            "structural:parse-tree-source",
        ),
        StructuralMatchProgress::Scratch(bytes) => {
            budget.reserve_structural_memory_v1(bytes, "structural:matcher-scratch")
        }
    }
    .map_err(map_structural_budget_error)
}

impl From<LqStructuralError> for LiveStructuralMatchError {
    fn from(error: LqStructuralError) -> Self {
        Self::Matcher(error)
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "callers use map_err with an owned structural error"
)]
fn map_live_authority_error(err: LqStructuralError) -> StructuralError {
    match err.code {
        LqStructuralErrorCode::StrLangNotSupported => {
            StructuralError::LangNotSupported(err.detail.to_string())
        }
        LqStructuralErrorCode::StrHoleKindUnsupported => {
            StructuralError::HoleKindUnsupported(err.to_string())
        }
        LqStructuralErrorCode::StrParseFail => StructuralError::ShardUnavailable,
        LqStructuralErrorCode::RegexInvalidPattern => {
            StructuralError::InvalidRequest(err.to_string())
        }
        LqStructuralErrorCode::StrInvalidMetavar
        | LqStructuralErrorCode::PlanLimitExceeded
        | LqStructuralErrorCode::RegexExecutionInternal => {
            StructuralError::ProducerExecution(err.to_string())
        }
        LqStructuralErrorCode::RegexPlanLimitExceeded => {
            StructuralError::RegexPlanLimitExceeded(err.to_string())
        }
    }
}

fn project_structural_candidate(
    chunk_id: &ChunkId,
    chunk: &ChunkRecord,
    candidate: &LqStructuralAuthorityCandidate,
    budget: &RequestBudgetV1,
) -> Result<StructuralMatchCandidate, StructuralError> {
    let copied_bytes = candidate
        .binding
        .bindings
        .keys()
        .try_fold(chunk_id.as_str().len(), |bytes, name| {
            bytes.checked_add(name.as_str().len())
        });
    budget
        .reserve_structural_rows_v1::<StructuralMatchBinding>(
            candidate.binding.len(),
            copied_bytes,
            "structural:producer-bindings",
        )
        .map_err(map_structural_budget_error)?;
    let bindings = candidate
        .binding
        .bindings
        .iter()
        .map(|(metavar, span)| {
            structural_checkpoint(budget, "structural:project-binding")?;
            budget
                .charge_structural_work_v1(
                    u64::from(span.start().saturating_add(span.end()).div_ceil(1024)),
                    "structural:producer-lines",
                )
                .map_err(map_structural_budget_error)?;
            let (start_line, end_line) = chunk_line_span(chunk, span.start(), span.end())?;
            Ok(StructuralMatchBinding {
                metavariable: metavar.as_str().to_string(),
                start_byte: span.start(),
                end_byte: span.end(),
                start_line,
                end_line,
            })
        })
        .collect::<Result<Vec<_>, StructuralError>>()?;
    Ok(StructuralMatchCandidate {
        candidate_id: chunk_id.as_str().to_string(),
        pattern_start_byte: candidate.pattern_span.start(),
        pattern_end_byte: candidate.pattern_span.end(),
        bindings,
    })
}

fn chunk_line_span(
    chunk: &ChunkRecord,
    start_byte: u32,
    end_byte: u32,
) -> Result<(u32, u32), StructuralError> {
    let text = chunk.text.as_ref();
    let text_bytes = text.as_bytes();
    let start = usize::try_from(start_byte).map_err(|err| {
        StructuralError::ProducerExecution(format!("invalid structural start byte: {err}"))
    })?;
    let end = usize::try_from(end_byte).map_err(|err| {
        StructuralError::ProducerExecution(format!("invalid structural end byte: {err}"))
    })?;
    if start > end || end > text.len() {
        return Err(StructuralError::ShardUnavailable);
    }
    let start_line_offset = count_line_breaks(
        text_bytes
            .get(..start)
            .ok_or(StructuralError::ShardUnavailable)?,
    );
    let end_line_offset = if end == 0 {
        0
    } else {
        count_line_breaks(
            text_bytes
                .get(..end.saturating_sub(1))
                .ok_or(StructuralError::ShardUnavailable)?,
        )
    };
    Ok((
        chunk.start_line.saturating_add(start_line_offset),
        chunk.start_line.saturating_add(end_line_offset),
    ))
}

fn count_line_breaks(text: &[u8]) -> u32 {
    u32::try_from(memchr_iter(b'\n', text).count()).map_or(u32::MAX, core::convert::identity)
}

/// Composed runtime: direct-ingest adapters, ledger, and UDS servers.
pub struct SearchdRuntime {
    pub(crate) diagnostic_capture: Option<DiagnosticCaptureLeaseV1>,
    pub config: SearchdConfig,
    pub query_server: SearchPlaneQueryServer<
        dyn IpcDispatcher<SearchPlaneQueryIpcRequest, SearchPlaneQueryIpcResponse>,
    >,
    pub control_server: SearchPlaneControlServer<
        dyn IpcDispatcher<SearchPlaneControlIpcRequest, SearchPlaneControlIpcResponse>,
    >,
    pub ingest_server: SearchPlaneIngestServer<
        dyn IpcDispatcher<SearchPlaneIngestIpcRequest, SearchPlaneIngestIpcResponse>,
    >,
    pub query_obs_store: Arc<BoundedQueryObsStore>,
    /// The process-global provider work ledger (S21-08): reservations,
    /// spend accounting and the bounded audit ring the query boundary
    /// records every settlement into. Read by readiness probes and the
    /// metrics scrape.
    pub provider_ledger: Arc<ProviderBudgetLedger>,
    /// The supervisor-owned provider attempt pool (S21-09), present
    /// exactly when the composition can spawn attempt threads. The
    /// daemon entry drains it as a supervised child.
    pub provider_attempt_pool: Option<Arc<ProviderAttemptPool>>,
    /// Live process readiness, published by the supervisor and child loops.
    pub(crate) process_status: Arc<SupervisorStatus>,
    pub semantic_boot: semantic_boot::SemanticBootReport,
    /// What boot inventoried, quarantined and proved (QI-BB-026).
    pub boot_inventory: BootInventoryReportV1,
    /// The one process memory envelope this runtime was validated under
    /// (QI-BB-016).
    pub process_memory_envelope: quanta_index_core::ProcessMemoryEnvelopeV1,
    /// What boot wants the operator to read, one line each: the
    /// development-embedder warning (QI-BB-007) and the writer gate's
    /// ceiling or absence (QI-BB-016). The daemon entry prints them; an
    /// in-process harness keeps them as data.
    pub boot_notices: Vec<String>,
    /// The maintenance timer (QI-BB-016, QI-BB-015). It runs until the
    /// supervisor drains it; since SEP-21 P08 the serving path hands it
    /// to the supervisor (`into_servers_guards_and_boot_notices`) so it
    /// is never a detached thread and never torn down after the lease.
    _maintenance: MaintenanceTimer,
    _search_corpus_lifecycle: Arc<SearchCorpusLifecycleOwner>,
    _physical_retirement: RuntimeRetirementGuard,
    // Rust drops fields in declaration order. Keep the state-root lease last
    // so every adapter, server, and authority handle is gone before ownership
    // of the shared root is released. The serving path moves these three
    // into the supervisor's `RuntimeGuards` bundle, which drops only after
    // every supervised child has joined, including custody-reaped children
    // (S21-09); `SearchdRuntime::drop` alone is the non-serving fallback.
    _state_root_lease: StateRootLease,
}

/// The serving surfaces of one assembled runtime, split from its
/// lifetime guards (SEP-21 P08 / S21-09).
pub struct RuntimeServers {
    /// The query accept loop's bound server.
    pub query: SearchPlaneQueryServer<
        dyn IpcDispatcher<SearchPlaneQueryIpcRequest, SearchPlaneQueryIpcResponse>,
    >,
    /// The control accept loop's bound server.
    pub control: SearchPlaneControlServer<
        dyn IpcDispatcher<SearchPlaneControlIpcRequest, SearchPlaneControlIpcResponse>,
    >,
    /// The ingest accept loop's bound server.
    pub ingest: SearchPlaneIngestServer<
        dyn IpcDispatcher<SearchPlaneIngestIpcRequest, SearchPlaneIngestIpcResponse>,
    >,
}

/// The lifetime guards of one assembled runtime: the search-corpus
/// lifecycle owner and the state-root lease (SEP-21 P08 / S21-09).
///
/// The maintenance timer is split out at the same time and becomes a
/// supervised child of its own. The supervisor owns this bundle for the
/// whole serving interval; the guards drop only after every supervised
/// child — accept loops, the connections they joined, the maintenance
/// timer, provider tasks — has joined, including those reaped after a
/// hard-deadline escalation. In particular the state-root lease is held from
/// construction until every child exits, so a second daemon cannot
/// acquire the same state root while the first is still serving.
pub struct RuntimeGuards {
    /// Kept through child drain and custody so a capture cannot close early.
    pub diagnostic_capture: Option<DiagnosticCaptureLeaseV1>,
    /// The search-corpus lifecycle owner (readiness/GC authority).
    pub search_corpus_lifecycle: Arc<SearchCorpusLifecycleOwner>,
    physical_retirement: RuntimeRetirementGuard,
    /// The state-root lease; released last, after everything else.
    pub state_root_lease: StateRootLease,
}

impl crate::app::supervisor::SupervisorGuards for RuntimeGuards {
    fn retire(self) -> Result<(), CoreError> {
        let Self {
            diagnostic_capture,
            search_corpus_lifecycle,
            mut physical_retirement,
            state_root_lease,
        } = self;
        drop(search_corpus_lifecycle);
        let result = physical_retirement.retire_checked();
        drop(physical_retirement);
        drop(state_root_lease);
        drop(diagnostic_capture);
        result
    }
}

impl SearchdRuntime {
    /// Assemble the runtime from externally-supplied ports.
    pub fn assemble(config: SearchdConfig, parts: SearchdRuntimeParts) -> Result<Self> {
        Self::assemble_inner(config, parts, None)
    }

    /// Substitute provider HTTP I/O while retaining the production provider,
    /// normalization, cache, admission, adapters and IPC servers.
    /// This seam has no daemon command or environment selector.
    #[cfg(feature = "test-provider-transport")]
    pub fn assemble_with_embedding_transport(
        config: SearchdConfig,
        parts: SearchdRuntimeParts,
        transport: Box<dyn quanta_index_embed::EmbeddingTransport>,
    ) -> Result<Self> {
        if !matches!(
            config.semantic_embedder_profile(),
            SemanticEmbedderProfile::OpenAi { .. }
        ) {
            return Err(anyhow::anyhow!(
                "provider HTTP test transport requires an OpenAI profile"
            ));
        }
        Self::assemble_inner(config, parts, Some(transport))
    }

    fn assemble_inner(
        config: SearchdConfig,
        parts: SearchdRuntimeParts,
        transport: Option<Box<dyn quanta_index_embed::EmbeddingTransport>>,
    ) -> Result<Self> {
        let SearchdRuntimeParts {
            diagnostic_capture,
            state_root_lease,
            physical_retirement,
            search_corpus_build_port,
            publication_admission,
            durable_control_file_admission,
            source_upload_file_admission,
            catalog_publication_funding,
            lexical_generation_scanner,
            lexical_generation_validator,
            lexical_identity_probe,
            lexical_incomplete_discard,
            lexical_sealed_reclaim,
            lex_open_port,
            repo_commit_recency_ingest_port,
            repo_topic_ingest_port,
            repo_description_ingest_port,
            file_ownership_ingest_port,
            file_contributor_ingest_port,
            repo_meta_ingest_port,
            sem_build_port,
            semantic_generation_scanner,
            semantic_generation_validator,
            semantic_identity_probe,
            semantic_content_roots,
            semantic_incomplete_discard,
            semantic_sealed_reclaim,
            sem_open_port,
            lexical_quarantine_discard,
            semantic_quarantine_discard,
            lexical_door_findings,
            semantic_door_findings,
            search_corpus_lifecycle,
            idempotency,
            mutation_coordinator,
            auxiliary_catalog,
            history_text_index,
            adapter_metric_sources,
            integrity_scrub_ports,
            writer_idle_sweep,
            lexical_disk_usage,
            semantic_disk_usage,
            memory_probe,
        } = parts;
        state_root_lease
            .require_state_root_v1(config.state_root())
            .map_err(anyhow::Error::from)?;
        // The one envelope (QI-BB-016): every resident byte policy of this
        // config, summed and refused typed over the ceiling, before any
        // adapter holds a byte of it.
        let process_memory_envelope = config.process_memory_envelope()?;
        let profile = config.semantic_embedder_profile();
        let mut boot_notices: Vec<String> = Vec::new();
        if profile.is_dev() {
            // The development label (QI-BB-007): the boot log names the
            // profile and the scrape reports it, so no deployment serves
            // token overlap as semantics unknowingly.
            boot_notices.push(format!(
                "WARNING: semantic embedder profile `{}` is a development/test embedder (hash slots, no learned semantics); name `openai` for a learned provider",
                profile.selector()
            ));
        }
        boot_notices.push(process_memory_envelope.rss_ceiling.map_or_else(
            || {
                "lexical writer gate disabled: no QUANTA_INDEX_PROCESS_RSS_CEILING_BYTES configured"
                    .to_string()
            },
            |ceiling| {
                format!(
                    "lexical writer gate: resident-memory ceiling {ceiling} bytes ({})",
                    crate::app::process_memory::KernelResidentMemoryProbe::semantics()
                )
            },
        ));
        search_corpus_lifecycle
            .require_state_root_v1(config.state_root())
            .map_err(anyhow::Error::from)?;
        let leased_state_root = state_root_lease.state_root_identity_v1().to_path_buf();
        // Refuse a legacy layout before any adapter opens it.
        crate::app::state_format::refuse_legacy_state_root_v1(&leased_state_root)
            .map_err(anyhow::Error::from)?;
        let activation_catalog = search_corpus_lifecycle.activation_catalog();
        let aux_authority_store = search_corpus_lifecycle.authority_store();
        let ledger = Arc::new(RwLock::new(Ledger::new()));
        // The durable search-corpus history first (QI-BB-003): the sealed
        // identities it retains are the serving boundary, and the inventory
        // below is measured against them — a sealed directory the history
        // does not retain is an orphan, not a seed.
        trace_boot_phase_with_context(
            diagnostic_capture.as_ref(),
            DiagnosticStageV1::BootRestore,
            |diagnostic| {
                let mut guard = ledger.write().map_err(|err| {
                    anyhow::anyhow!("ledger poisoned during search-corpus history bootstrap: {err}")
                })?;
                aux_authority_store
                    .restore_into_with_diagnostic(&mut guard, diagnostic)
                    .map_err(anyhow::Error::from)?;
                Ok::<(), anyhow::Error>(())
            },
        )?;
        // Reclaims a crash cut short are finished before any inventory
        // (QI-BB-003): each is out of the generation namespace already.
        let (lexical_interrupted, semantic_interrupted) = trace_boot_phase_with_context(
            diagnostic_capture.as_ref(),
            DiagnosticStageV1::BootReclaim,
            |diagnostic| {
                Ok::<_, anyhow::Error>((
                    boot_inventory::finish_interrupted_reclaims(
                        lexical_sealed_reclaim.as_ref(),
                        diagnostic,
                    )?,
                    boot_inventory::finish_interrupted_reclaims(
                        semantic_sealed_reclaim.as_ref(),
                        diagnostic,
                    )?,
                ))
            },
        )?;
        boot_notices.extend(
            [
                lexical_interrupted.boot_notice(SearchPlaneTrackKind::Lexical),
                semantic_interrupted.boot_notice(SearchPlaneTrackKind::Semantic),
            ]
            .into_iter()
            .flatten(),
        );
        // Boot inventory (QI-BB-026): identities only, per track; nothing is
        // opened or hashed until the active pairs are proven below.
        let (lexical_inventory, semantic_inventory, seed_micros) = trace_boot_phase(
            diagnostic_capture.as_ref(),
            DiagnosticStageV1::BootInventory,
            || {
                let lexical_inventory = boot_inventory::seed_track_readiness(
                    &ledger,
                    SearchPlaneTrackKind::Lexical,
                    lexical_generation_scanner.as_ref(),
                )?;
                let seed_start = std::time::Instant::now();
                let semantic_inventory = semantic_boot::seed_persisted_semantic_readiness(
                    &ledger,
                    semantic_generation_scanner.as_ref(),
                )
                .map_err(anyhow::Error::from)?;
                Ok::<_, anyhow::Error>((
                    lexical_inventory,
                    semantic_inventory,
                    seed_start.elapsed().as_micros(),
                ))
            },
        )?;
        let boot_report = semantic_boot::SemanticBootReport {
            seed: semantic_boot::SemanticSeedReport::from_track_report(&semantic_inventory),
            seed_micros,
        };
        // The only deep validation boot performs: each active pair, once. A
        // defective active generation fails here, typed, before any bind,
        // and the proven handles go straight into the snapshot registries
        // so the first query after restart is a hit (QI-BB-017 #4).
        let snapshots = SnapshotRegistries::new(config.snapshot_registry_policy());
        let promotion = ActivationPromotionParts {
            lexical_open: Arc::clone(&lex_open_port),
            semantic_open: Arc::clone(&sem_open_port),
            semantic_content_roots: Arc::clone(&semantic_content_roots),
            lexical_door_findings,
            semantic_door_findings,
            snapshots: snapshots.clone(),
        };
        let (active_pairs_validated, boot_proven_active) = trace_boot_phase(
            diagnostic_capture.as_ref(),
            DiagnosticStageV1::BootActiveProof,
            || {
                let boot_active_before = activation_catalog
                    .active_inventory_v1()
                    .map_err(anyhow::Error::from)?
                    .0;
                let active_pairs_validated = search_corpus_lifecycle
                    .validate_rehydrated_active_generations_v1(&promotion)
                    .map_err(anyhow::Error::from)?;
                let boot_proven_active = activation_catalog
                    .active_inventory_v1()
                    .map_err(anyhow::Error::from)?
                    .0;
                if boot_proven_active != boot_active_before
                    || boot_proven_active.len() != active_pairs_validated
                {
                    return Err(anyhow::anyhow!(
                        "boot active identity changed during physical pair proof"
                    ));
                }
                Ok((active_pairs_validated, boot_proven_active))
            },
        )?;
        // Legacy auxiliary snapshots are refused by the format gate above.
        // Boot only restores rows already present in the current catalog.
        let auxiliary_rows_restored = {
            let mut guard = ledger.write().map_err(|err| {
                anyhow::anyhow!("ledger poisoned during auxiliary authority bootstrap: {err}")
            })?;
            quanta_index_search_plane::readiness::restore_auxiliary_rows_into(
                &mut guard,
                auxiliary_catalog.as_ref(),
            )
            .map_err(anyhow::Error::from)?
        };
        // The scrub receipts the adapters keep beside their generations
        // (QI-BB-017): what boot found already proven and what never was.
        let lexical_scrub = boot_inventory::inventory_scrub_receipts(
            SearchPlaneTrackKind::Lexical,
            &integrity_scrub_ports,
        )?;
        let semantic_scrub = boot_inventory::inventory_scrub_receipts(
            SearchPlaneTrackKind::Semantic,
            &integrity_scrub_ports,
        )?;
        let half_sealed_pairs =
            boot_inventory::half_sealed_pairs(&lexical_inventory, &semantic_inventory);
        boot_notices.extend(half_sealed_pairs.iter().map(HalfSealedPair::boot_notice));
        let boot_inventory = BootInventoryReportV1 {
            lexical: lexical_inventory
                .with_scrub(lexical_scrub)
                .with_interrupted_reclaims(lexical_interrupted),
            semantic: semantic_inventory
                .with_scrub(semantic_scrub)
                .with_interrupted_reclaims(semantic_interrupted),
            active_pairs_validated,
            half_sealed_pairs,
            auxiliary_rows_restored,
            socket_access: config.socket_access_policies().clone(),
            semantic_profile_is_dev: profile.is_dev(),
        };
        let auxiliary_parts = AuxiliaryMaterializerParts {
            catalog: Arc::clone(&auxiliary_catalog),
            // The durable MutationCoordinatorV1 (SEP-21 P02B): the
            // state-root-global mutation lease the catalog machine-enforces.
            coordinator: AuxiliaryMutationCoordinator::durable(Arc::clone(&mutation_coordinator)),
            ledger: Arc::clone(&ledger),
        };
        // One registry of opened history text epochs, shared by the route
        // that acquires them and the two mutation paths that retire them.
        let history_text = HistoryTextIndexParts::new(history_text_index);
        let SemanticEmbedders {
            query: query_text_embedder,
            corpus: corpus_embedder,
            metric_sources: embedder_metric_sources,
            provider_ledger,
            source_egress_policy,
            provider_attempt_pool,
        } = build_semantic_embedders_with_transport(
            config.semantic_embedder_profile(),
            &leased_state_root,
            config.provider_work_budget(),
            config.provider_egress_grant(),
            config.openai_request_sample_metrics(),
            transport,
        )
        .map_err(anyhow::Error::from)?;
        let semantic_materializer =
            Arc::new(DirectSemanticMaterializer::new(Arc::clone(&sem_build_port)));
        let direct_sem_ingest_port: Arc<dyn SemanticIngestPort + Send + Sync> =
            semantic_materializer.clone();
        let authority_write_port: Arc<dyn SearchCorpusAuthorityWritePort + Send + Sync> =
            aux_authority_store.clone();
        let authority_inspect_port: Arc<dyn SearchCorpusAuthorityInspectPort + Send + Sync> =
            aux_authority_store;
        let search_corpus_materializer =
            DirectSearchCorpusMaterializer::new_with_search_owned_semantics(
                SearchCorpusMaterializerParts {
                    source_publication: activation_catalog.clone(),
                    builder: Arc::clone(&search_corpus_build_port),
                    ledger: Arc::clone(&ledger),
                    semantic_ingest: Arc::clone(&direct_sem_ingest_port),
                    semantic_embedder: corpus_embedder,
                    authority: authority_write_port,
                    lexical_generation_validator,
                    semantic_generation_validator,
                    semantic_content_roots,
                    lexical_incomplete_discard: Arc::clone(&lexical_incomplete_discard),
                    semantic_incomplete_discard: Arc::clone(&semantic_incomplete_discard),
                    lexical_reclaim: Arc::clone(&lexical_sealed_reclaim),
                    semantic_reclaim: Arc::clone(&semantic_sealed_reclaim),
                    snapshots: snapshots.clone(),
                    idempotency: Arc::clone(&idempotency),
                    resource_policy: config.ingest_resource_policy(),
                    semantic_stream_policy: config.semantic_stream_window_policy(),
                    source_egress_policy,
                    auxiliary_catalog: Arc::clone(&auxiliary_parts.catalog),
                    auxiliary_coordinator: Arc::clone(&auxiliary_parts.coordinator),
                },
            )
            .with_history_text(history_text.clone());
        let search_corpus_materializer: Arc<DirectSearchCorpusMaterializer> = Arc::new(
            search_corpus_materializer
                .with_publication_resource_admission(Arc::clone(&publication_admission)),
        );
        let direct_search_corpus_ingest_port: Arc<dyn SearchCorpusIngestPort + Send + Sync> =
            search_corpus_materializer.clone();
        let direct_history_ingest_port: Arc<dyn HistoryIngestPort + Send + Sync> = Arc::new(
            DirectHistoryMaterializer::new(auxiliary_parts.clone())
                .with_history_text(history_text.clone()),
        );
        let direct_runtime_ingest_port: Arc<dyn RuntimeMetadataIngestPort + Send + Sync> = Arc::new(
            DirectRuntimeMetadataMaterializer::new(auxiliary_parts.clone()),
        );
        let direct_structural_ingest_port: Arc<dyn StructuralIngestPort + Send + Sync> =
            Arc::new(DirectStructuralMaterializer::new(auxiliary_parts));

        let query_obs_store = Arc::new(BoundedQueryObsStore::default());
        let query_obs_sink: Arc<dyn QueryObsSink + Send + Sync> =
            if std::env::var_os(BENCH_DISABLE_QUERY_OBS_ENV).is_some() {
                Arc::new(NoopQueryObsSink)
            } else {
                query_obs_store.clone()
            };
        // The metrics scrape (QI-BB-015): every source is registered here,
        // before any socket exists, so a scrape never sees a partial set.
        // The socket counters are created ahead of their servers for the
        // same reason.
        let (query_counters, control_counters, ingest_counters) = ipc_plane_counters_v1()?;
        let mut metric_sources: Vec<Arc<dyn MetricSourcePort>> = adapter_metric_sources;
        metric_sources.extend(embedder_metric_sources);
        for counters in [&query_counters, &control_counters, &ingest_counters] {
            let source: Arc<dyn MetricSourcePort> = counters.clone();
            metric_sources.push(source);
        }
        let snapshot_source: Arc<dyn MetricSourcePort> = Arc::new(snapshots.clone());
        metric_sources.push(snapshot_source);
        // History text discards that failed after their mutation was
        // durable (QI-BB-020), each left for the next pass.
        let history_text_source: Arc<dyn MetricSourcePort> = Arc::new(history_text.clone());
        metric_sources.push(history_text_source);
        let ingest_source: Arc<dyn MetricSourcePort> = search_corpus_materializer;
        metric_sources.push(ingest_source);
        let semantic_ingest_source: Arc<dyn MetricSourcePort> = semantic_materializer;
        metric_sources.push(semantic_ingest_source);
        let boot_source: Arc<dyn MetricSourcePort> = Arc::new(boot_inventory.clone());
        metric_sources.push(boot_source);
        // The integrity scrub (QI-BB-017) is paced on the maintenance timer:
        // one bounded step at most every policy interval, retiring a
        // quarantined generation's resident handle from the registries.
        let scrub_tallies = Arc::new(ScrubTalliesV1::default());
        let integrity_scrub = (!integrity_scrub_ports.is_empty()).then(|| {
            Mutex::new(PacedIntegrityScrubV1::new(
                ScrubSchedulerV1::new(
                    integrity_scrub_ports,
                    config.integrity_scrub_policy(),
                    snapshots.clone(),
                    Arc::clone(&scrub_tallies),
                ),
                config.integrity_scrub_policy(),
                Instant::now(),
            ))
        });
        let scrub_source: Arc<dyn MetricSourcePort> = scrub_tallies.clone();
        metric_sources.push(scrub_source);
        // The maintenance timer (QI-BB-016, QI-BB-015): the idle writer
        // sweep, the per-track disk gauges and the scrub run on it, and its
        // tallies plus the process gauge join the scrape.
        let maintenance = MaintenanceTimer::start_with_diagnostic(
            MaintenanceParts {
                writer_sweep: writer_idle_sweep,
                lexical_disk_usage,
                semantic_disk_usage,
                backend_probe: Some(BackendProbeParts {
                    catalog: Arc::clone(&activation_catalog),
                    lexical: Arc::clone(&lexical_identity_probe),
                    semantic: Arc::clone(&semantic_identity_probe),
                }),
                inventory_admission: Some(Arc::new(SnapshotInventoryAdmission::new(
                    Arc::clone(&ledger),
                    lexical_identity_probe,
                    semantic_identity_probe,
                    snapshots.clone(),
                ))),
                integrity_scrub,
            },
            config.maintenance_policy().tick(),
            diagnostic_capture.clone(),
        )
        .map_err(anyhow::Error::from)?;
        let maintenance_source: Arc<dyn MetricSourcePort> = Arc::new(MaintenanceMetricSource::new(
            maintenance.tallies(),
            memory_probe,
        ));
        metric_sources.push(maintenance_source);
        let observability = Arc::new(ObservabilityScrape::new(
            Arc::clone(&query_obs_store),
            metric_sources,
        ));
        let cursor_keys = CursorKeyStore::open_with_durable_file_admission(
            &leased_state_root,
            durable_control_file_admission.as_ref(),
        )
        .map_err(anyhow::Error::from)?;
        let query_dispatcher = Arc::new(
            SearchPlaneDispatcher::new_with_obs(
                Arc::clone(&lex_open_port),
                Arc::clone(&sem_open_port),
                snapshots.clone(),
                Arc::new(LedgerStructuralProducer::new(Arc::clone(&ledger))),
                Arc::clone(&ledger),
                activation_catalog.clone(),
                query_text_embedder,
                query_obs_sink,
            )
            .with_cursor_key_store(cursor_keys)
            .with_history_text(history_text)
            .with_query_stage_observation(config.query_stage_observation())
            .with_hybrid_fetch_floor(config.hybrid_fetch_floor())
            .with_response_budget(config.query_response_budget()),
        );
        let quarantine = QuarantineService::new(QuarantineServiceParts {
            lexical_scanner: Arc::clone(&lexical_generation_scanner),
            semantic_scanner: Arc::clone(&semantic_generation_scanner),
            lexical_discard: lexical_quarantine_discard,
            semantic_discard: semantic_quarantine_discard,
            lexical_reclaim: Arc::clone(&lexical_sealed_reclaim),
            semantic_reclaim: Arc::clone(&semantic_sealed_reclaim),
            ledger: Arc::clone(&ledger),
            lifecycle: Arc::clone(&search_corpus_lifecycle),
            snapshots,
        });
        let process_status = Arc::new(SupervisorStatus::default());
        let socket_probes = Arc::new(OnceLock::new());
        let readiness: Arc<dyn ProcessReadinessPort> = Arc::new(RuntimeReadiness {
            status: Arc::clone(&process_status),
            socket_probes: Arc::clone(&socket_probes),
            maintenance: maintenance.tallies(),
            maintenance_cadence: config.maintenance_policy().tick(),
            activation_catalog: Arc::clone(&activation_catalog),
            lifecycle: Arc::clone(&search_corpus_lifecycle),
            promotion: promotion.clone(),
            provider_claim: if matches!(profile, SemanticEmbedderProfile::Unavailable) {
                ProcessProviderClaimV1::Degraded
            } else {
                ProcessProviderClaimV1::Required
            },
            provider_child_required: provider_attempt_pool.is_some(),
            scrub: Arc::clone(&scrub_tallies),
            // Boot already opened and proved these exact active pairs. The
            // scrub tally starts at zero; any finding before the first
            // readiness poll invalidates this cache entry.
            proven_active: Mutex::new(
                (!boot_proven_active.is_empty())
                    .then(|| ProvenActive::new(boot_proven_active, (0, 0))),
            ),
        });
        let request_events: Arc<dyn ProcessRequestEventsPort> =
            Arc::new(RuntimeRequestEvents::new(
                Arc::clone(&query_counters),
                Arc::clone(&control_counters),
                Arc::clone(&ingest_counters),
            ));
        let control_dispatcher = Arc::new(SearchPlaneControlDispatcher::new(
            SearchPlaneControlDispatcherParts {
                lifecycle: SearchCorpusLifecycleParts {
                    activation_catalog: Arc::clone(&activation_catalog),
                    idempotency: idempotency.clone(),
                    ledger: Arc::clone(&ledger),
                    authority: Arc::clone(&authority_inspect_port),
                    promotion,
                },
                observability,
                quarantine,
                readiness: Some(readiness),
                request_events: Some(request_events),
            },
        ));
        let upload_parent = state_root_lease.try_clone_root_directory_v1()?;
        let upload = quanta_index_ipc::SourcePublicationUploadStore::open_at_with_file_admission(
            upload_parent,
            state_root_lease.state_root_identity_v1(),
            std::ffi::OsStr::new("source-publication-uploads"),
            config.source_publication_max_bytes(),
            source_upload_file_admission,
        )?;
        let ingest_dispatcher = SearchPlaneIngestDispatcher::new(
            direct_search_corpus_ingest_port,
            direct_history_ingest_port,
            repo_commit_recency_ingest_port,
            repo_topic_ingest_port,
            repo_description_ingest_port,
            file_ownership_ingest_port,
            file_contributor_ingest_port,
            repo_meta_ingest_port,
            direct_runtime_ingest_port,
            direct_structural_ingest_port,
            idempotency,
            activation_catalog,
            authority_inspect_port,
        )
        .with_source_upload(Arc::new(upload))
        .with_publication_resource_admission(publication_admission)
        .with_catalog_publication_funding(catalog_publication_funding);
        let ingest_dispatcher = Arc::new(ingest_dispatcher);
        let query_adapter: Arc<
            dyn IpcDispatcher<SearchPlaneQueryIpcRequest, SearchPlaneQueryIpcResponse>,
        > = Arc::new(SearchPlaneQueryIpcAdapter::new(query_dispatcher));
        // Each socket carries its own access policy (QI-BB-014); a shared
        // query socket leaves control and ingest private unless they were
        // opened by name.
        let socket_access = config.socket_access_policies();
        // The directory the three sockets share is held to the widest of
        // their policies (QI-BB-014).
        let directory_access = quanta_index_ipc::SocketAccessPolicy::widest(
            SocketRole::ALL
                .iter()
                .map(|role| socket_access.for_role(*role)),
        );
        let ingress = Arc::new(quanta_index_ipc::IngressBudget::for_process());
        let mut query_server = SearchPlaneQueryServer::bind(
            quanta_index_ipc::IpcPlane::Query,
            "quanta-index-query-uds",
            config.query_socket_path(),
            query_adapter,
            config.query_admission_policy(),
            socket_access.for_role(SocketRole::Query).clone(),
            &directory_access,
            query_counters,
        )
        .map_err(anyhow::Error::from)?
        .with_ingress_budget(Arc::clone(&ingress));
        if let Some(capture) = diagnostic_capture.as_ref() {
            query_server = query_server.with_diagnostic_context(capture.context().clone());
        }
        let control_adapter: Arc<
            dyn IpcDispatcher<SearchPlaneControlIpcRequest, SearchPlaneControlIpcResponse>,
        > = Arc::new(SearchPlaneControlIpcAdapter::new(control_dispatcher));
        // Control and ingest mutate; their dispatches serialize by policy
        // while their connections still read independently (QI-BB-002).
        let mut control_server = SearchPlaneControlServer::bind(
            quanta_index_ipc::IpcPlane::Control,
            "quanta-index-control-uds",
            config.control_socket_path(),
            control_adapter,
            ServerAdmissionPolicy::SERIAL_DISPATCH,
            socket_access.for_role(SocketRole::Control).clone(),
            &directory_access,
            control_counters,
        )
        .map_err(anyhow::Error::from)?
        .with_ingress_budget(Arc::clone(&ingress));
        if let Some(capture) = diagnostic_capture.as_ref() {
            control_server = control_server.with_diagnostic_context(capture.context().clone());
        }
        let ingest_adapter: Arc<
            dyn IpcDispatcher<SearchPlaneIngestIpcRequest, SearchPlaneIngestIpcResponse>,
        > = Arc::new(SearchPlaneIngestIpcAdapter::new(ingest_dispatcher));
        let mut ingest_server = SearchPlaneIngestServer::bind(
            quanta_index_ipc::IpcPlane::Ingest,
            "quanta-index-ingest-uds",
            config.ingest_socket_path(),
            ingest_adapter,
            ServerAdmissionPolicy::SERIAL_DISPATCH,
            socket_access.for_role(SocketRole::Ingest).clone(),
            &directory_access,
            ingest_counters,
        )
        .map_err(anyhow::Error::from)?
        .with_ingress_budget(ingress);
        if let Some(capture) = diagnostic_capture.as_ref() {
            ingest_server = ingest_server.with_diagnostic_context(capture.context().clone());
        }
        socket_probes
            .set([
                query_server.bound_socket_path_probe(),
                control_server.bound_socket_path_probe(),
                ingest_server.bound_socket_path_probe(),
            ])
            .map_err(|probes| {
                anyhow::anyhow!("process readiness socket identities already installed: {probes:?}")
            })?;

        Ok(Self {
            diagnostic_capture,
            config,
            query_server,
            control_server,
            ingest_server,
            query_obs_store,
            provider_ledger,
            provider_attempt_pool,
            process_status,
            semantic_boot: boot_report,
            boot_inventory,
            process_memory_envelope,
            boot_notices,
            _maintenance: maintenance,
            _search_corpus_lifecycle: search_corpus_lifecycle,
            _physical_retirement: RuntimeRetirementGuard::new(
                physical_retirement,
                state_root_lease.clone(),
            ),
            _state_root_lease: state_root_lease,
        })
    }

    /// Split the runtime into its serving surfaces, its maintenance
    /// timer, and its lifetime guards (SEP-21 P08 / S21-09). The
    /// supervisor takes all of them: the servers and the timer are
    /// spawned as supervised children, the guards are held until every
    /// child has joined, including escalated children — never released
    /// before serving ends.
    #[must_use]
    pub fn into_servers_maintenance_guards_and_boot_notices(
        self,
    ) -> (RuntimeServers, MaintenanceTimer, RuntimeGuards, Vec<String>) {
        let Self {
            diagnostic_capture,
            query_server,
            control_server,
            ingest_server,
            boot_notices,
            _maintenance: maintenance,
            _search_corpus_lifecycle: search_corpus_lifecycle,
            _physical_retirement: physical_retirement,
            _state_root_lease: state_root_lease,
            ..
        } = self;
        (
            RuntimeServers {
                query: query_server,
                control: control_server,
                ingest: ingest_server,
            },
            maintenance,
            RuntimeGuards {
                diagnostic_capture,
                search_corpus_lifecycle,
                physical_retirement,
                state_root_lease,
            },
            boot_notices,
        )
    }
}

fn ipc_plane_counters_v1() -> Result<(
    Arc<IpcServerCounters>,
    Arc<IpcServerCounters>,
    Arc<IpcServerCounters>,
)> {
    let mut process_instance_bytes = [0_u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut process_instance_bytes)?;
    let process_instance = NonZeroU128::new(u128::from_ne_bytes(process_instance_bytes))
        .ok_or_else(|| anyhow::anyhow!("zero process-instance entropy"))?;
    Ok((
        Arc::new(IpcServerCounters::for_plane_with_instance(
            "query",
            process_instance,
        )),
        Arc::new(IpcServerCounters::for_plane_with_instance(
            "control",
            process_instance,
        )),
        Arc::new(IpcServerCounters::for_plane_with_instance(
            "ingest",
            process_instance,
        )),
    ))
}

#[cfg(test)]
#[expect(
    clippy::panic_in_result_fn,
    reason = "Result-returning runtime tests assert with `assert!` on fixture invariants; a violated fixture invariant is not a propagatable error"
)]
mod tests {
    use super::{
        CompiledStructuralFilters, DomainStructuralQueryRequest, GenerationPin, GenerationSelector,
        Ledger, LedgerStructuralProducer, LqStructuralBlock, RequestBudgetV1,
        StructuralExecutableFilter, StructuralProducerPort, StructuralReadiness,
        ensure_durable_state_root_with_v1, ipc_plane_counters_v1,
    };
    use quanta_index_contract::lex::LanguageCode;
    use quanta_index_contract::{
        ChunkId, ChunkRecord, LqFileScope, LqOptions, RepoId, RepoRelativePath, RevisionId,
        SearchPlaneErrorCodeV2,
    };
    use quanta_index_core::StructuralError;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::{Arc, Mutex, RwLock};
    type TestRes = Result<(), Box<dyn std::error::Error>>;

    #[cfg(not(unix))]
    #[test]
    fn unsupported_platform_refuses_state_root_before_creation() -> TestRes {
        let parent = tempfile::tempdir()?;
        let state_root = parent.path().join("uncreated-state");
        let result = super::StateRootLease::acquire(&state_root);
        assert!(
            matches!(
                result,
                Err(quanta_index_core::CoreError::Typed {
                    code: quanta_index_contract::SearchPlaneErrorCodeV2::StateRootInsecure,
                    ..
                })
            ),
            "state-root security must fail closed on unsupported platforms"
        );
        assert!(
            !state_root.exists(),
            "refusal must precede filesystem writes"
        );
        Ok(())
    }

    #[test]
    fn one_runtime_instance_binds_all_three_plane_windows() -> TestRes {
        let (query, control, ingest) = ipc_plane_counters_v1()?;
        let query_window = query.request_event_window_v1(1)?;
        let control_window = control.request_event_window_v1(1)?;
        let ingest_window = ingest.request_event_window_v1(1)?;
        assert_eq!(query_window.plane, "query");
        assert_eq!(control_window.plane, "control");
        assert_eq!(ingest_window.plane, "ingest");
        assert_eq!(
            query_window.process_instance,
            control_window.process_instance
        );
        assert_eq!(
            query_window.process_instance,
            ingest_window.process_instance
        );
        Ok(())
    }

    fn request_with_generation(generation: GenerationSelector) -> DomainStructuralQueryRequest {
        DomainStructuralQueryRequest {
            pattern: LqStructuralBlock {
                lang: None,
                nodes: Vec::new(),
                exprs: Vec::new(),
            },
            requested_lang: None,
            filters: Vec::new(),
            candidate_scope: None,
            options: LqOptions::defaults(),
            generation,
            aux_epoch: quanta_index_contract::AuxEpochV1::GENESIS,
        }
    }

    fn pinned_request() -> DomainStructuralQueryRequest {
        request_with_generation(GenerationSelector::Pinned(GenerationPin::new(
            RepoId::new("repo".to_string()).expect("static fixture ID satisfies canonical policy"),
            RevisionId::new("rev".to_string())
                .expect("static fixture ID satisfies canonical policy"),
            quanta_index_contract::ManifestGeneration::new(7),
        )))
    }

    fn filter_chunk(path: &str) -> ChunkRecord {
        ChunkRecord {
            chunk_id: ChunkId::new(path),
            repo_relative_path: RepoRelativePath::new(path),
            language: LanguageCode::new("rust").expect("static test language"),
            start_byte: 0,
            end_byte: 1,
            start_line: 1,
            end_line: 1,
            text: "x".into(),
            structural: None,
            parent_chunk_id: None,
            source_repo_id: None,
        }
    }

    fn structural_fixture_admission() -> quanta_index_core::StructuralRequestAdmissionV1 {
        quanta_index_core::StructuralRequestAdmissionV1::direct(
            &RequestBudgetV1::unbounded(),
            quanta_index_core::request_budget::STRUCTURAL_REQUEST_WORK_UNITS_V1,
            quanta_index_core::request_budget::STRUCTURAL_DIRECT_SCRATCH_BYTES_V1,
        )
        .expect("structural fixture admission")
    }

    #[test]
    fn structural_filters_fail_before_empty_or_short_circuited_universe() {
        let producer = LedgerStructuralProducer::new(Arc::new(RwLock::new(Ledger::new())));
        for filter in [
            StructuralExecutableFilter::RepoRegexNoRev {
                pattern: "[".to_owned(),
            },
            StructuralExecutableFilter::FileRegex {
                pattern: "[".to_owned(),
                scope: LqFileScope::PathOnly,
            },
        ] {
            let mut request = pinned_request();
            request.filters.push(filter);
            assert!(matches!(
                producer.execute(&request, structural_fixture_admission().request()),
                Err(StructuralError::InvalidRequest(_))
            ));
        }
        let mut request = pinned_request();
        request.filters = vec![
            StructuralExecutableFilter::RepoRegexNoRev {
                pattern: "^another-repo$".to_owned(),
            },
            StructuralExecutableFilter::FileRegex {
                pattern: "[".to_owned(),
                scope: LqFileScope::PathOnly,
            },
        ];
        assert!(matches!(
            producer.execute(&request, structural_fixture_admission().request()),
            Err(StructuralError::InvalidRequest(_))
        ));
    }

    #[test]
    fn structural_producer_refuses_cancelled_budget_before_regex_compilation() {
        let producer = LedgerStructuralProducer::new(Arc::new(RwLock::new(Ledger::new())));
        let mut request = pinned_request();
        request.filters.push(StructuralExecutableFilter::FileRegex {
            pattern: "[".to_owned(),
            scope: LqFileScope::PathOnly,
        });
        let budget = RequestBudgetV1::unbounded();
        budget.cancel_handle().cancel();
        let error = producer
            .execute(&request, &budget)
            .expect_err("cancelled budget must refuse before compilation");
        assert_eq!(error.code(), quanta_index_core::REQUEST_CANCELLED_CODE);
    }

    #[test]
    fn scoped_structural_producer_reads_pinned_ids_in_page_order() -> TestRes {
        use quanta_index_contract::StructuralTreeRecord;
        use quanta_index_contract::lex::{ParseNode, compute_parse_tree_source_hash};
        use quanta_index_contract::native_protocol::NativeDslFileV1;
        use quanta_index_contract::{LqStructuralExpr, LqStructuralNode};
        use quanta_index_search_plane::{
            native_dsl::add_native_dsl_file_v1, readiness::StructuralAuthorityState,
        };

        let chunks: Vec<_> = [("a", 0, 1), ("b", 1, 2), ("c", 2, 3)]
            .into_iter()
            .map(|(id, start, end)| {
                let mut chunk = filter_chunk("src/chunks.rs");
                chunk.chunk_id = ChunkId::new(id);
                chunk.start_byte = start;
                chunk.end_byte = end;
                chunk
            })
            .collect();
        let trees = chunks
            .iter()
            .map(|chunk| StructuralTreeRecord {
                chunk_id: chunk.chunk_id.clone(),
                record: ParseTreeRecord {
                    wire_version: 1,
                    lang: chunk.language.clone(),
                    root: ParseNode {
                        kind: "identifier".into(),
                        byte_start: 0,
                        byte_end: 1,
                        children: Vec::new(),
                    },
                    source_hash: compute_parse_tree_source_hash(chunk.text.as_ref()),
                    role_tag_schema_version: 1,
                    role_tags: Vec::new(),
                },
            })
            .collect();
        let budget = RequestBudgetV1::unbounded();
        let mut state = StructuralAuthorityState::default();
        add_native_dsl_file_v1(&mut state, NativeDslFileV1 { chunks, trees }, &budget)?;
        let producer = NativeDslStructuralProducerV1(Arc::new(state));
        let mut request = pinned_request();
        let nodes = vec![LqStructuralNode::Literal("identifier".into())];
        request.pattern.nodes.clone_from(&nodes);
        request.pattern.exprs = vec![LqStructuralExpr::Pattern(nodes)];
        let cases: [(Option<Vec<&str>>, &[&str]); 4] = [
            (None, &["a", "b", "c"]),
            (Some(vec!["a", "a", "c", "missing"]), &["a", "c"]),
            (Some(vec!["c", "missing", "a", "c"]), &["a", "c"]),
            (Some(Vec::new()), &[]),
        ];
        for (scope, expected) in cases {
            request.candidate_scope = scope.map(|ids| ids.into_iter().map(str::to_owned).collect());
            let rows = producer.execute(&request, structural_fixture_admission().request())?;
            let actual: Vec<_> = rows.iter().map(|row| row.candidate_id.as_str()).collect();
            assert_eq!(actual, expected);
        }
        Ok(())
    }

    #[test]
    fn structural_filters_preserve_shared_regex_dialect_and_resource_code() {
        let producer = LedgerStructuralProducer::new(Arc::new(RwLock::new(Ledger::new())));
        for filter_name in ["repo", "file"] {
            let filter = |pattern| match filter_name {
                "repo" => StructuralExecutableFilter::RepoRegexNoRev { pattern },
                _ => StructuralExecutableFilter::FileRegex {
                    pattern,
                    scope: LqFileScope::PathOnly,
                },
            };
            for (pattern, expected) in [
                (
                    "x".repeat(65_537),
                    SearchPlaneErrorCodeV2::LexRegexPlanLimitExceeded,
                ),
                (
                    r"foo(?=bar)".to_owned(),
                    SearchPlaneErrorCodeV2::StrInvalidRequest,
                ),
            ] {
                let mut request = pinned_request();
                request.filters.push(filter(pattern));
                let error = producer
                    .execute(&request, structural_fixture_admission().request())
                    .expect_err("filter must be refused");
                assert_eq!(error.code(), expected);
            }
        }
    }

    #[test]
    fn structural_where_regex_refuses_before_empty_generation_with_typed_cause() {
        use quanta_index_contract::{
            LqMetaVar, LqStructuralConstraint, LqStructuralConstraintOperand, LqStructuralExpr,
            LqStructuralHoleMultiplicity, LqStructuralHoleRef, LqStructuralNode,
        };

        let producer = LedgerStructuralProducer::new(Arc::new(RwLock::new(Ledger::new())));
        for (pattern, expected) in [
            ("[".to_owned(), SearchPlaneErrorCodeV2::StrInvalidRequest),
            (
                "x".repeat(65_537),
                SearchPlaneErrorCodeV2::LexRegexPlanLimitExceeded,
            ),
            (
                r"[\x{80}-\x{10FFFF}]{20000}".to_owned(),
                SearchPlaneErrorCodeV2::LexRegexPlanLimitExceeded,
            ),
        ] {
            let mut request = pinned_request();
            let name = LqMetaVar::new("name".to_owned());
            request.pattern.exprs = vec![
                LqStructuralExpr::Pattern(vec![LqStructuralNode::Hole {
                    name: Some(name.clone()),
                    multiplicity: LqStructuralHoleMultiplicity::One,
                }]),
                LqStructuralExpr::Where(vec![LqStructuralConstraint {
                    left: LqStructuralHoleRef {
                        name,
                        multiplicity: LqStructuralHoleMultiplicity::One,
                    },
                    right: LqStructuralConstraintOperand::Regex(pattern),
                }]),
            ];
            let error = producer
                .execute(&request, structural_fixture_admission().request())
                .expect_err(
                    "where regex must be admitted before an absent generation can short-circuit",
                );
            assert_eq!(error.code(), expected);
        }
    }

    #[test]
    fn structural_filters_reuse_compiled_semantics_across_chunks_and_scopes() -> TestRes {
        let repo = pinned_request();
        let GenerationSelector::Pinned(pin) = repo.generation else {
            return Err("fixture must pin generation".into());
        };
        let admission = structural_fixture_admission();
        let budget = admission.request();
        let filters = CompiledStructuralFilters::compile(
            &[
                StructuralExecutableFilter::RepoRegexNoRev {
                    pattern: "^repo$".to_owned(),
                },
                StructuralExecutableFilter::FileRegex {
                    pattern: r"(?i)^foo\.rs$".to_owned(),
                    scope: LqFileScope::NameOnly,
                },
            ],
            budget,
        )?;
        assert!(filters.repo_matches(&pin, budget)?);
        assert!(filters.chunk_matches(&filter_chunk("src/Foo.rs"), budget)?);
        assert!(filters.chunk_matches(&filter_chunk("tests/foo.rs"), budget)?);
        assert!(!filters.chunk_matches(&filter_chunk("tests/foo.ts"), budget)?);

        let path_only = CompiledStructuralFilters::compile(
            &[StructuralExecutableFilter::FileRegex {
                pattern: "^src/".to_owned(),
                scope: LqFileScope::PathOnly,
            }],
            budget,
        )?;
        assert!(path_only.chunk_matches(&filter_chunk("src/Foo.rs"), budget)?);
        assert!(!path_only.chunk_matches(&filter_chunk("tests/foo.rs"), budget)?);

        let either = CompiledStructuralFilters::compile(
            &[StructuralExecutableFilter::FileRegex {
                pattern: "^src/|^foo\\.rs$".to_owned(),
                scope: LqFileScope::NameAndPath,
            }],
            budget,
        )?;
        assert!(either.chunk_matches(&filter_chunk("src/bar.rs"), budget)?);
        assert!(either.chunk_matches(&filter_chunk("tests/foo.rs"), budget)?);
        assert!(!either.chunk_matches(&filter_chunk("tests/bar.rs"), budget)?);
        Ok(())
    }

    #[test]
    fn structural_readiness_rejects_active_generation_selector() {
        let producer = LedgerStructuralProducer::new(Arc::new(RwLock::new(Ledger::new())));
        let request = request_with_generation(GenerationSelector::Active {
            repo_id: RepoId::new("repo".to_string())
                .expect("static fixture ID satisfies canonical policy"),
            revision_id: RevisionId::new("rev".to_string())
                .expect("static fixture ID satisfies canonical policy"),
        });
        let readiness = producer.readiness(&request, structural_fixture_admission().request());
        assert!(matches!(
            readiness,
            Err(StructuralError::InvalidRequest(message))
                if message == "search-plane structural producer requires a pinned generation"
        ));
    }

    #[test]
    fn structural_readiness_fails_closed_on_poisoned_ledger() {
        let result = (|| -> TestRes {
            struct PanicOnDrop;

            impl Drop for PanicOnDrop {
                fn drop(&mut self) {
                    std::panic::resume_unwind(Box::new("poison structural ledger"));
                }
            }

            let ledger = Arc::new(RwLock::new(Ledger::new()));
            let poisoned = Arc::clone(&ledger);
            let unwind = catch_unwind(AssertUnwindSafe(move || -> TestRes {
                let _guard = poisoned.write().map_err(|err| {
                    format!("test must acquire write lock before poisoning: {err}")
                })?;
                let _tripwire = PanicOnDrop;
                Ok(())
            }));
            match unwind {
                Err(_) => {}
                Ok(Ok(())) => return Err("poison tripwire did not unwind".into()),
                Ok(Err(err)) => return Err(err),
            }
            let producer = LedgerStructuralProducer::new(ledger);
            let readiness =
                producer.readiness(&pinned_request(), structural_fixture_admission().request());
            assert!(matches!(
                readiness,
                Err(StructuralError::ProducerExecution(message))
                    if message.starts_with("structural ledger poisoned:")
            ));
            Ok(())
        })();
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn structural_readiness_uses_retained_epoch_after_current_chunk_clear() -> TestRes {
        use quanta_index_contract::channel::{
            ClearLexicalSurface, LexicalChannelOp, UpsertChunk, UpsertParseTree,
        };
        use quanta_index_contract::lex::{ParseNode, compute_parse_tree_source_hash};
        use quanta_index_contract::{AuxEpochV1, SearchScopeSurface};

        let mut request = pinned_request();
        let GenerationSelector::Pinned(pin) = &request.generation else {
            return Err("fixture requires a pinned generation".into());
        };
        let mut ledger = Ledger::new();
        let chunk = filter_chunk("src/pinned.rs");
        let tree = ParseTreeRecord {
            wire_version: 1,
            lang: chunk.language.clone(),
            root: ParseNode {
                kind: "identifier".into(),
                byte_start: 0,
                byte_end: 1,
                children: Vec::new(),
            },
            source_hash: compute_parse_tree_source_hash(chunk.text.as_ref()),
            role_tag_schema_version: 1,
            role_tags: Vec::new(),
        };
        let now = std::time::Instant::now();
        for op in [
            LexicalChannelOp::UpsertChunk(UpsertChunk {
                repo_id: pin.repo_id.clone(),
                revision_id: pin.revision_id.clone(),
                generation: pin.manifest_generation,
                chunk_id: chunk.chunk_id.clone(),
                payload: quanta_index_ipc::encode_cbor_payload(&chunk)?,
            }),
            LexicalChannelOp::UpsertParseTree(UpsertParseTree {
                repo_id: pin.repo_id.clone(),
                revision_id: pin.revision_id.clone(),
                generation: pin.manifest_generation,
                chunk_id: chunk.chunk_id.clone(),
                payload: quanta_index_ipc::encode_cbor_payload(&tree)?,
            }),
            LexicalChannelOp::ClearLexicalSurface(ClearLexicalSurface {
                repo_id: pin.repo_id.clone(),
                revision_id: pin.revision_id.clone(),
                generation: pin.manifest_generation,
                base_generation: None,
                surface: SearchScopeSurface::Chunk,
            }),
        ] {
            ledger.apply_lexical_authority_op(&op, now)?;
        }
        let producer = LedgerStructuralProducer::new(Arc::new(RwLock::new(ledger)));
        let admission = structural_fixture_admission();
        request.aux_epoch = AuxEpochV1::new(2);
        assert!(matches!(
            producer.readiness(&request, admission.request()),
            Ok(StructuralReadiness::Ready)
        ));
        let empty = quanta_index_core::StructuralRequestAdmissionV1::direct(
            &RequestBudgetV1::unbounded(),
            1,
            4096,
        )?;
        // One item consumes the full work allowance. No further work can be funded.
        assert!(matches!(
            producer.readiness(&request, empty.request()),
            Ok(StructuralReadiness::Ready)
        ));
        assert!(matches!(
            producer.readiness(&request, empty.request()),
            Err(StructuralError::ResourceLimit(_))
        ));
        request.aux_epoch = AuxEpochV1::new(3);
        assert!(matches!(
            producer.readiness(&request, admission.request()),
            Ok(StructuralReadiness::ShardUnavailable)
        ));
        Ok(())
    }

    // The cache_enabled knob gates whether the OpenAi provider is wrapped in a
    // FileEmbeddingCache (which materializes an `embed-cache` dir under the state
    // root). These two tests pin BOTH branches of the composition root — provider
    // construction is offline (a non-empty key builds the client without any
    // network call), so the only observable is the cache dir.
    fn openai_profile(cache_enabled: bool) -> super::SemanticEmbedderProfile {
        super::SemanticEmbedderProfile::OpenAi {
            model: "text-embedding-3-small".to_string(),
            model_revision: "unit-test".to_string(),
            dimension: 1536,
            api_key: "sk-unit-test".to_string(),
            tuning: crate::app::config::OpenAiEmbedderTuning {
                cache_enabled,
                ..Default::default()
            },
        }
    }

    fn test_budget() -> super::ProviderWorkBudgetConfig {
        super::ProviderWorkBudgetConfig {
            openai_max_request_cost_micros: std::num::NonZeroU64::new(10),
            ..Default::default()
        }
    }

    /// A complete egress grant: every field the engine requires, without
    /// source-content consent unless the case opts in.
    fn test_grant() -> super::ProviderEgressGrantConfig {
        super::ProviderEgressGrantConfig {
            tenant_id: "unit-test-tenant".to_string(),
            endpoint: "https://api.openai.com/v1/embeddings".to_string(),
            region: "unit-test-region".to_string(),
            retention: "unit-test-30d".to_string(),
            profile: "unit-test-release".to_string(),
            source_content_consent: false,
        }
    }

    #[test]
    fn local_code_grant_requires_exact_loopback_endpoint_and_source_consent() {
        let endpoint = "http://127.0.0.1:12345/v1/embeddings";
        let mut grant = test_grant();
        grant.endpoint = endpoint.into();
        assert!(super::local_code_egress_grant(&grant, endpoint).is_err());
        grant.source_content_consent = true;
        let admitted =
            super::local_code_egress_grant(&grant, endpoint).expect("complete local source grant");
        assert_eq!(admitted.provider_id, "local-code");
        assert_eq!(admitted.model_id, quanta_index_embed::LOCAL_CODE_MODEL_ID);
        assert!(
            super::local_code_egress_grant(&grant, "http://127.0.0.1:12346/v1/embeddings").is_err()
        );
        grant.tenant_id.clear();
        assert!(super::local_code_egress_grant(&grant, endpoint).is_err());
    }

    // CASE-COVERS (positive half of the identity-coupling invariant): the query
    // embedder and corpus embedder that `build_semantic_embedders` returns for the
    // SAME provider profile MUST advertise the SAME model identity. This is the
    // property that makes the query-time model-identity gate automatically
    // consistent with the vectors the corpus derivation indexed — instead of the
    // two sides being hardcoded/asserted to agree, they share one provider identity
    // by construction. A real (OpenAi) provider is used so the identity is a genuine
    // network-model id (`openai:text-embedding-3-small`), not the hash fixture's
    // constant.
    //
    // If a future refactor built the query and corpus embedders from DIFFERENT
    // providers (the exact drift this seam exists to prevent), their model_id()s
    // would diverge and this assertion would fail.
    #[test]
    fn build_semantic_embedders_couples_query_and_corpus_model_identity_for_real_provider()
    -> TestRes {
        let dir = tempfile::tempdir()?;
        let super::SemanticEmbedders {
            query: query_embedder,
            corpus: corpus_embedder,
            ..
        } = super::build_semantic_embedders(
            &openai_profile(false),
            dir.path(),
            &test_budget(),
            &test_grant(),
        )
        .map_err(|err| format!("offline construction must succeed: {err:?}"))?;

        // Positive: matched identity across the two sides (id AND version).
        if query_embedder.model_id() != corpus_embedder.model_id() {
            return Err(format!(
                "query/corpus model_id drift: query={:?} corpus={:?} (the shared-provider seam is broken)",
                query_embedder.model_id(),
                corpus_embedder.model_id()
            )
            .into());
        }
        if query_embedder.model_revision() != corpus_embedder.model_revision() {
            return Err(format!(
                "query/corpus model_revision drift: query={:?} corpus={:?}",
                query_embedder.model_revision(),
                corpus_embedder.model_revision()
            )
            .into());
        }
        if query_embedder.model_revision() != "unit-test" {
            return Err(format!(
                "the pinned revision must reach both halves, got {:?}",
                query_embedder.model_revision()
            )
            .into());
        }
        // The coupled identity is the genuine provider model id (the OpenAI provider
        // namespaces it as `openai:<model>`), NOT the hash fixture constant — proving
        // the real provider (not a silent hash fallback) is wired on BOTH sides in the
        // production `OpenAi` profile.
        if query_embedder.model_id() != "openai:text-embedding-3-small" {
            return Err(format!(
                "expected real provider model id on the query side, got {:?} (hash fallback leaked?)",
                query_embedder.model_id()
            )
            .into());
        }
        if query_embedder.model_id() == quanta_index_search_plane::SEARCH_OWNED_SEMANTIC_MODEL_ID {
            return Err(
                "OpenAi profile must NOT advertise the search-owned hash fixture identity".into(),
            );
        }
        Ok(())
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "index follows an exact length assert on the same corpus vector"
    )]
    #[test]
    #[cfg_attr(
        not(quanta_index_test_pinned_potion_model),
        ignore = "requires the pinned 33 MB upstream model assets"
    )]
    fn potion_code_profile_uses_one_model_for_query_and_corpus() -> TestRes {
        let model_dir = std::env::var("QUANTA_INDEX_TEST_POTION_CODE_MODEL_DIR")?;
        let state_root = tempfile::tempdir()?;
        let super::SemanticEmbedders {
            query,
            corpus,
            source_egress_policy,
            ..
        } = super::build_semantic_embedders(
            &super::SemanticEmbedderProfile::PotionCode {
                model_dir: model_dir.into(),
                encoding: quanta_index_embed::PotionCodeEncodingPolicy::Pinned512V1,
            },
            state_root.path(),
            &test_budget(),
            &super::ProviderEgressGrantConfig::default(),
        )?;
        assert!(source_egress_policy.is_none());
        assert_eq!(query.model_id(), corpus.model_id());
        assert_eq!(query.model_revision(), corpus.model_revision());
        let query_vector =
            query.embed_query("refresh access token", &RequestBudgetV1::unbounded())?;
        let corpus_vector = corpus.embed_batch(&["refresh access token"])?;
        assert_eq!(corpus_vector.len(), 1);
        assert_eq!(query_vector, corpus_vector[0]);
        Ok(())
    }

    // CASE-COVERS (negative half of the identity-coupling invariant): the
    // deliberately-degraded `Unavailable` profile DECOUPLES the query identity from
    // the corpus identity — the query embedder advertises the `provider-unavailable`
    // sentinel while the corpus still hash-derives under the search-owned hash id.
    // Because those identities differ, a semantic query in this config fails closed
    // at the query-time model-identity gate (it never silently reuses the hash
    // corpus vectors as if a real query embedder had produced the query vector).
    // This is the structural counter-case to the positive coupling test above:
    // matched profile -> identities agree; degraded profile -> identities disagree
    // by design, which the gate then rejects.
    #[test]
    fn unavailable_profile_decouples_query_identity_from_corpus_identity() -> TestRes {
        let dir = tempfile::tempdir()?;
        let super::SemanticEmbedders {
            query: query_embedder,
            corpus: corpus_embedder,
            ..
        } = super::build_semantic_embedders(
            &super::SemanticEmbedderProfile::Unavailable,
            dir.path(),
            &test_budget(),
            &super::ProviderEgressGrantConfig::default(),
        )
        .map_err(|err| format!("unavailable-profile construction must succeed: {err:?}"))?;

        // Corpus side still derives under the search-owned hash identity (so the
        // generation materializes) — the deliberate degraded-config contract.
        if corpus_embedder.model_id() != quanta_index_search_plane::SEARCH_OWNED_SEMANTIC_MODEL_ID {
            return Err(format!(
                "unavailable profile must keep the hash corpus identity, got {:?}",
                corpus_embedder.model_id()
            )
            .into());
        }

        // Query side is the fail-closed sentinel, NOT the corpus identity: the two
        // sides are decoupled, so a query cannot masquerade as the hash-indexed model.
        if query_embedder.model_id() == corpus_embedder.model_id() {
            return Err(
                "unavailable profile must NOT let the query embedder advertise the corpus identity"
                    .into(),
            );
        }

        // And the sentinel query embedder itself fails closed on embed — proving no
        // real query vector is ever produced in this config (no silent hash fallback).
        match query_embedder.embed_query("anything", &RequestBudgetV1::unbounded()) {
            Err(quanta_index_core::CoreError::Typed { code, .. }) => {
                let expected = quanta_index_contract::lex::LexicalErrorCode::SemProviderUnavailable
                    .as_code_str();
                if code.as_wire_str() != expected {
                    return Err(
                        format!("expected SEM_PROVIDER_UNAVAILABLE, got code {code}").into(),
                    );
                }
            }
            other => {
                return Err(
                    format!("unavailable query embedder must fail closed, got {other:?}").into(),
                );
            }
        }
        Ok(())
    }

    // S21-08 production wiring: the Hash query half sits behind the
    // provider boundary — a tokenless query is refused before any
    // provider I/O (and before any reservation, so the audit ring stays
    // empty), while a valid query settles and records its audit identity.
    #[expect(
        clippy::indexing_slicing,
        reason = "index follows an exact length assert on the same audit tail"
    )]
    #[test]
    fn hash_profile_query_sits_behind_the_provider_boundary() -> TestRes {
        use quanta_index_search_plane::SEARCH_OWNED_SEMANTIC_DIMENSION;

        let profile = super::SemanticEmbedderProfile::Hash {
            dimension: SEARCH_OWNED_SEMANTIC_DIMENSION,
        };
        let dir = tempfile::tempdir()?;
        let super::SemanticEmbedders {
            query,
            provider_ledger,
            source_egress_policy,
            provider_attempt_pool,
            ..
        } = super::build_semantic_embedders(
            &profile,
            dir.path(),
            &test_budget(),
            &super::ProviderEgressGrantConfig::default(),
        )
        .map_err(|err| format!("hash composition must succeed: {err:?}"))?;
        assert!(
            source_egress_policy.is_none(),
            "a local composition carries no source egress policy"
        );
        assert!(
            provider_attempt_pool.is_none(),
            "a local composition spawns no attempt threads"
        );

        let err = query
            .embed_query("   ", &RequestBudgetV1::unbounded())
            .expect_err("a tokenless query must be refused pre-I/O");
        let quanta_index_core::CoreError::Typed { code, .. } = err else {
            return Err("tokenless refusal must be typed".into());
        };
        assert_eq!(code.as_wire_str(), "EMPTY_QUERY");
        assert!(
            provider_ledger
                .audit_tail(8)
                .map_err(|err| format!("audit tail must read: {err:?}"))?
                .is_empty(),
            "a refusal before reservation records no audit event"
        );

        let vector = query
            .embed_query("needle", &RequestBudgetV1::unbounded())
            .map_err(|err| format!("a valid query must embed: {err:?}"))?;
        assert_eq!(vector.len(), SEARCH_OWNED_SEMANTIC_DIMENSION);
        let tail = provider_ledger
            .audit_tail(8)
            .map_err(|err| format!("audit tail must read: {err:?}"))?;
        assert_eq!(tail.len(), 1, "one settled call records one audit event");
        let event = &tail[0];
        assert_eq!(
            event.kind,
            quanta_index_core::ProviderSettlementKindV1::Success
        );
        assert_eq!(
            event.declared_model_id,
            quanta_index_search_plane::SEARCH_OWNED_SEMANTIC_MODEL_ID
        );
        assert_eq!(event.observed_dimension, SEARCH_OWNED_SEMANTIC_DIMENSION);
        Ok(())
    }

    // S21-08 production wiring: an OpenAi profile without a complete
    // egress grant refuses boot — external egress without an explicit
    // grant never serves.
    #[test]
    fn openai_profile_without_a_complete_grant_refuses_boot() {
        let dir = tempfile::tempdir().expect("tempdir");
        match super::build_semantic_embedders(
            &openai_profile(false),
            dir.path(),
            &test_budget(),
            &super::ProviderEgressGrantConfig::default(),
        ) {
            Err(quanta_index_core::CoreError::Typed { code, .. }) => {
                assert_eq!(code.as_wire_str(), "PROVIDER_EGRESS_DENIED");
            }
            Err(other) => panic!("grant refusal must be typed, got {other:?}"),
            Ok(_) => panic!("an incomplete grant must refuse boot"),
        }
    }

    // S21-08 production wiring: an OpenAi profile with a complete grant
    // composes the external policy for both the query boundary and the
    // corpus derivation gate.
    #[test]
    fn openai_profile_with_a_complete_grant_composes_external_policy() -> TestRes {
        let dir = tempfile::tempdir()?;
        let super::SemanticEmbedders {
            source_egress_policy,
            ..
        } = super::build_semantic_embedders(
            &openai_profile(false),
            dir.path(),
            &test_budget(),
            &test_grant(),
        )
        .map_err(|err| format!("a granted composition must succeed: {err:?}"))?;
        let Some(quanta_index_core::SemanticEgressPolicyV1::External(grant)) = source_egress_policy
        else {
            return Err("a granted OpenAi composition must carry the external policy".into());
        };
        assert_eq!(grant.model_id, "openai:text-embedding-3-small");
        assert!(!grant.source_content_consent);
        Ok(())
    }

    #[test]
    fn openai_request_sample_metrics_are_registered_only_when_configured() -> TestRes {
        let dir = tempfile::tempdir()?;
        for enabled in [false, true] {
            let embedders = super::build_semantic_embedders_with_transport(
                &openai_profile(false),
                dir.path(),
                &test_budget(),
                &test_grant(),
                enabled,
                None,
            )?;
            let provider_points = embedders
                .metric_sources
                .first()
                .ok_or("OpenAI provider metrics source missing")?
                .scrape()?;
            assert!(
                provider_points
                    .iter()
                    .any(|point| point.name == "embed_provider_http_requests_total")
            );
            assert_eq!(
                provider_points
                    .iter()
                    .any(|point| point.name == "embed_provider_request_samples_capacity"),
                enabled
            );
        }
        Ok(())
    }

    struct CountingOpenAiTransport {
        calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
        status: u16,
    }

    impl quanta_index_embed::EmbeddingTransport for CountingOpenAiTransport {
        fn post_embeddings(
            &self,
            url: &str,
            _api_key: &str,
            _body: &str,
            _timeout: std::time::Duration,
        ) -> Result<quanta_index_embed::HttpResponse, quanta_index_core::CoreError> {
            let _previous = self
                .calls
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if url != "https://api.openai.com/v1/embeddings" {
                return Err(quanta_index_core::CoreError::InvalidContract(
                    "mock received a different embedding endpoint".into(),
                ));
            }
            Ok(quanta_index_embed::HttpResponse {
                status: self.status,
                body: serde_json::json!({
                    "model": "text-embedding-3-small",
                    "data": [{"index": 0, "embedding": vec![1.0_f32; 1536]}],
                })
                .to_string(),
            })
        }
    }

    #[test]
    fn openai_egress_refuses_wrong_endpoint_or_missing_charge_before_any_io() -> TestRes {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };

        let dir = tempfile::tempdir()?;
        let calls = Arc::new(AtomicUsize::new(0));
        let mut wrong_endpoint = test_grant();
        wrong_endpoint.endpoint = "https://api.openai.com/v1".into();
        for (grant, budget, reason) in [
            (wrong_endpoint, test_budget(), "exact embedding endpoint"),
            (
                test_grant(),
                super::ProviderWorkBudgetConfig::default(),
                "MAX_REQUEST_COST_MICROS",
            ),
        ] {
            let error = super::build_semantic_embedders_with_transport(
                &openai_profile(false),
                dir.path(),
                &budget,
                &grant,
                true,
                Some(Box::new(CountingOpenAiTransport {
                    calls: Arc::clone(&calls),
                    status: 200,
                })),
            )
            .err()
            .ok_or("invalid egress configuration composed a provider")?;
            assert!(matches!(
                &error,
                quanta_index_core::CoreError::Typed { code, .. }
                    if *code == quanta_index_core::PROVIDER_EGRESS_DENIED_CODE
            ));
            assert!(error.to_string().contains(reason), "{error}");
        }
        assert_eq!(calls.load(Ordering::Relaxed), 0);
        Ok(())
    }

    #[test]
    fn openai_cost_ceiling_is_shared_by_source_and_query() -> TestRes {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };

        let dir = tempfile::tempdir()?;
        let mut grant = test_grant();
        grant.source_content_consent = true;
        let budget = super::ProviderWorkBudgetConfig {
            inflight_requests_cap: 1,
            total_cost_micros_ceiling: 10,
            ..test_budget()
        };
        for source_first in [false, true] {
            let calls = Arc::new(AtomicUsize::new(0));
            let embedders = super::build_semantic_embedders_with_transport(
                &openai_profile(false),
                dir.path(),
                &budget,
                &grant,
                true,
                Some(Box::new(CountingOpenAiTransport {
                    calls: Arc::clone(&calls),
                    status: 200,
                })),
            )?;
            let source = || embedders.corpus.embed_batch(&["source content"]).map(drop);
            let query = || {
                embedders
                    .query
                    .embed_query("query text", &RequestBudgetV1::unbounded())
                    .map(drop)
            };
            let denied = if source_first {
                source()?;
                query()
            } else {
                query()?;
                source()
            };
            assert!(matches!(
                &denied,
                Err(quanta_index_core::CoreError::Typed { code, .. })
                    if *code == quanta_index_core::PROVIDER_BUDGET_EXHAUSTED_CODE
            ));
            assert_eq!(calls.load(Ordering::Relaxed), 1);
            let spent = embedders.provider_ledger.snapshot()?;
            assert_eq!(spent.spent_cost_micros, 10);
            assert_eq!(spent.live_tickets, 0);
        }
        Ok(())
    }

    #[test]
    fn openai_retry_ceiling_stops_source_and_query_before_a_third_attempt() -> TestRes {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };

        let dir = tempfile::tempdir()?;
        let mut grant = test_grant();
        grant.source_content_consent = true;
        let budget = super::ProviderWorkBudgetConfig {
            retry_attempts_cap: 1,
            ..test_budget()
        };
        let calls = Arc::new(AtomicUsize::new(0));
        let embedders = super::build_semantic_embedders_with_transport(
            &openai_profile(false),
            dir.path(),
            &budget,
            &grant,
            false,
            Some(Box::new(CountingOpenAiTransport {
                calls: Arc::clone(&calls),
                status: 429,
            })),
        )?;
        assert!(embedders.corpus.embed_batch(&["source content"]).is_err());
        assert_eq!(calls.load(Ordering::Relaxed), 2);
        assert!(
            embedders
                .query
                .embed_query("query text", &RequestBudgetV1::unbounded())
                .is_err()
        );
        assert_eq!(calls.load(Ordering::Relaxed), 4);
        assert_eq!(embedders.provider_ledger.snapshot()?.spent_cost_micros, 40);
        Ok(())
    }

    // S21-09 production wiring: the OpenAi composition shares one
    // supervisor-owned attempt pool between the provider (spawn path)
    // and the supervised drain (join path). Shutting the pool down
    // refuses new attempts before any HTTP.
    #[test]
    fn openai_composition_shares_the_supervised_attempt_pool() -> TestRes {
        let dir = tempfile::tempdir()?;
        let super::SemanticEmbedders {
            query,
            provider_attempt_pool,
            ..
        } = super::build_semantic_embedders(
            &openai_profile(false),
            dir.path(),
            &test_budget(),
            &test_grant(),
        )
        .map_err(|err| format!("a granted composition must succeed: {err:?}"))?;
        let pool = provider_attempt_pool.ok_or("an OpenAi composition must own an attempt pool")?;
        pool.shutdown();
        match query.embed_query("needle", &RequestBudgetV1::unbounded()) {
            Err(quanta_index_core::CoreError::Typed { code, .. }) => {
                assert_eq!(code.as_wire_str(), "REQUEST_CANCELLED");
            }
            other => {
                return Err(format!("a shut-down pool must refuse, got {other:?}").into());
            }
        }
        Ok(())
    }

    // A1 HERMETIC SEMANTIC SMOKE (searchd real vector path, NO network): the
    // `Hash` profile is the deterministic hermetic embedder searchd defaults to
    // when `QUANTA_INDEX_EMBEDDER` is unset / `hash` (see
    // `config::semantic_embedder_profile_from_env`). This smoke proves the REAL
    // searchd semantic vector derivation — the exact query + corpus embedders
    // `SearchdRuntime::assemble` wires for the Hash profile — actually produces
    // non-degenerate, dimension-correct, deterministic vectors and that the query
    // and corpus sides share ONE model identity (so a query vector is comparable
    // against corpus-indexed vectors). This is the offline vector-path proof; the
    // full daemon ingest->query round-trip over UDS is proven on the semantica
    // product-path integration test (`search_owner_semantic_product_path_contract_test`,
    // which spawns the real searchd process with `QUANTA_INDEX_EMBEDDER=hash`).
    //
    // The RELEASE truth proof — `QUANTA_INDEX_EMBEDDER=openai` + `OPENAI_API_KEY`
    // + a live `/v1/embeddings` ingest->query run — is a documented MANUAL rail and
    // is deliberately NOT run here (needs network + key). See A1-closeout (qidx).
    #[test]
    fn hermetic_hash_profile_derives_real_coupled_semantic_vectors_v1() -> TestRes {
        use quanta_index_search_plane::SEARCH_OWNED_SEMANTIC_DIMENSION;

        // The hermetic default: the exact profile `semantic_embedder_profile_from_env`
        // returns for `QUANTA_INDEX_EMBEDDER=hash` / unset.
        let profile = super::SemanticEmbedderProfile::Hash {
            dimension: SEARCH_OWNED_SEMANTIC_DIMENSION,
        };
        let dir = tempfile::tempdir()?;
        let super::SemanticEmbedders {
            query: query_embedder,
            corpus: corpus_embedder,
            ..
        } = super::build_semantic_embedders(
            &profile,
            dir.path(),
            &test_budget(),
            &super::ProviderEgressGrantConfig::default(),
        )
        .map_err(|err| format!("hermetic hash embedder construction must succeed: {err:?}"))?;

        // (1) Query + corpus share ONE model identity by construction (no drift
        // between the vector the query path embeds and the vectors the corpus
        // derivation indexed).
        if query_embedder.model_id() != corpus_embedder.model_id() {
            return Err(format!(
                "hash profile query/corpus model_id drift: query={:?} corpus={:?}",
                query_embedder.model_id(),
                corpus_embedder.model_id()
            )
            .into());
        }
        if query_embedder.model_id() != quanta_index_search_plane::SEARCH_OWNED_SEMANTIC_MODEL_ID {
            return Err(format!(
                "hash profile must advertise the search-owned hash identity, got {:?}",
                query_embedder.model_id()
            )
            .into());
        }

        // (2) The REAL query vector path: a non-empty text derives a
        // dimension-correct, non-degenerate (not all-zero) vector.
        let corpus_text = "semantica hermetic semantic ingest anchor token";
        let query_text = "semantica hermetic semantic ingest anchor token";
        let corpus_vectors = corpus_embedder
            .embed_batch(&[corpus_text])
            .map_err(|err| format!("hash corpus embed_batch must derive a real vector: {err:?}"))?;
        let corpus_vector = corpus_vectors
            .first()
            .ok_or("hash corpus derivation returned no vector")?;
        let query_vector = query_embedder
            .embed_query(query_text, &RequestBudgetV1::unbounded())
            .map_err(|err| format!("hash query embed must derive a real vector: {err:?}"))?;
        if query_vector != *corpus_vector {
            return Err(
                "hash query and corpus embedders must derive the same vector for identical text"
                    .into(),
            );
        }

        if corpus_vector.len() != SEARCH_OWNED_SEMANTIC_DIMENSION
            || query_vector.len() != SEARCH_OWNED_SEMANTIC_DIMENSION
        {
            return Err(format!(
                "hash vectors must have the search-owned dimension {SEARCH_OWNED_SEMANTIC_DIMENSION}, got corpus={} query={}",
                corpus_vector.len(),
                query_vector.len()
            )
            .into());
        }
        if corpus_vector.iter().all(|value| *value == 0.0)
            || query_vector.iter().all(|value| *value == 0.0)
        {
            return Err(
                "hash vectors must be non-degenerate (an all-zero vector means the real derivation did not run)"
                    .into(),
            );
        }

        // (3) Determinism: re-deriving the SAME text yields the identical vector
        // (searchd's real path must be reproducible for cache/incremental sanity).
        let query_vector_again = query_embedder
            .embed_query(query_text, &RequestBudgetV1::unbounded())
            .map_err(|err| format!("hash query re-embed must succeed: {err:?}"))?;
        if query_vector != query_vector_again {
            return Err(
                "hash query derivation must be deterministic across identical input".into(),
            );
        }

        // (4) Discrimination: a DIFFERENT text derives a DIFFERENT vector (the
        // embedder is not a constant — the negative half of the smoke).
        let other_vector = query_embedder
            .embed_query(
                "completely unrelated lexical payload zzz",
                &RequestBudgetV1::unbounded(),
            )
            .map_err(|err| format!("hash query embed (other text) must succeed: {err:?}"))?;
        if query_vector == other_vector {
            return Err(
                "hash query derivation must distinguish distinct inputs (constant embedder detected)"
                    .into(),
            );
        }

        Ok(())
    }

    #[test]
    fn build_semantic_embedders_creates_cache_dir_when_cache_enabled() {
        let dir = tempfile::tempdir().expect("tempdir");
        // `expect` only needs the CoreError (Err) to be Debug; the Ok tuple of
        // trait objects is not, so we bind it rather than format it.
        let _embedders = super::build_semantic_embedders(
            &openai_profile(true),
            dir.path(),
            &test_budget(),
            &test_grant(),
        )
        .expect("offline construction must succeed");
        assert!(
            dir.path().join("embed-cache").is_dir(),
            "cache_enabled=true must materialize the embed-cache dir"
        );
    }

    #[test]
    fn build_semantic_embedders_skips_cache_dir_when_cache_disabled() {
        let dir = tempfile::tempdir().expect("tempdir");
        let _embedders = super::build_semantic_embedders(
            &openai_profile(false),
            dir.path(),
            &test_budget(),
            &test_grant(),
        )
        .expect("offline construction must succeed");
        assert!(
            !dir.path().join("embed-cache").exists(),
            "cache_enabled=false must NOT create the embed-cache dir (bare provider)"
        );
    }

    #[test]
    fn fresh_nested_state_root_syncs_every_created_parent_in_order() -> TestRes {
        let parent = tempfile::tempdir()?;
        let state_root = parent.path().join("one").join("two").join("state");
        let synced = Mutex::new(Vec::new());

        ensure_durable_state_root_with_v1(&state_root, &|path| {
            synced
                .lock()
                .map_err(|err| std::io::Error::other(format!("sync log poisoned: {err}")))?
                .push(path.to_path_buf());
            Ok(())
        })?;

        assert!(state_root.is_dir());
        assert_eq!(
            synced
                .into_inner()
                .map_err(|err| format!("sync log poisoned: {err}"))?,
            vec![
                parent.path().to_path_buf(),
                parent.path().join("one"),
                parent.path().join("one").join("two"),
            ]
        );
        Ok(())
    }

    #[test]
    fn fresh_state_root_parent_sync_failure_is_not_acknowledged() -> TestRes {
        let parent = tempfile::tempdir()?;
        let state_root = parent.path().join("state");
        let error = ensure_durable_state_root_with_v1(&state_root, &|_path| {
            Err(std::io::Error::other("injected parent sync failure"))
        })
        .expect_err("parent sync failure must fail state-root bootstrap");

        assert!(format!("{error:?}").contains("injected parent sync failure"));
        assert!(!state_root.join(".searchd-state-root.lock").exists());
        Ok(())
    }

    // QI-BB-014: the state root is private by construction and by check —
    // exactly 0700 in private mode; wider modes, readable ones included,
    // are refused typed. With a shared socket the traverse bits alone are
    // admitted, so the peers can reach the socket directory.
    #[cfg(unix)]
    #[test]
    fn a_created_state_root_is_0700_and_any_wider_existing_root_is_refused() -> TestRes {
        use super::StateRootAccessV1;
        use std::os::unix::fs::PermissionsExt as _;
        let parent = tempfile::tempdir()?;
        let created = parent.path().join("fresh").join("state");
        let lease = super::StateRootLease::acquire(&created)?;
        let mode = std::fs::metadata(&created)?.permissions().mode() & 0o7777;
        assert_eq!(mode, 0o700, "a created state root is its owner's alone");
        drop(lease);

        let existing = parent.path().join("existing");
        std::fs::create_dir(&existing)?;
        for (mode, access, admitted) in [
            (0o777, StateRootAccessV1::Private, false),
            (0o755, StateRootAccessV1::Private, false),
            (0o750, StateRootAccessV1::Private, false),
            (0o711, StateRootAccessV1::Private, false),
            (0o700, StateRootAccessV1::Private, true),
            (0o777, StateRootAccessV1::SharedTraversal, false),
            (0o755, StateRootAccessV1::SharedTraversal, false),
            (0o722, StateRootAccessV1::SharedTraversal, false),
            (0o711, StateRootAccessV1::SharedTraversal, true),
            (0o710, StateRootAccessV1::SharedTraversal, true),
            (0o700, StateRootAccessV1::SharedTraversal, true),
        ] {
            std::fs::set_permissions(&existing, std::fs::Permissions::from_mode(mode))?;
            let outcome = super::StateRootLease::acquire_with_access(&existing, access);
            match (outcome, admitted) {
                (Ok(lease), true) => drop(lease),
                (Err(quanta_index_core::CoreError::Typed { code, message }), false) => {
                    assert_eq!(
                        code,
                        quanta_index_contract::SearchPlaneErrorCodeV2::StateRootInsecure,
                        "mode {mode:04o} {access:?}"
                    );
                    assert!(message.contains(&format!("mode {mode:04o}")), "{message}");
                    assert!(message.contains("chmod"), "{message}");
                }
                (other, _) => {
                    return Err(format!(
                        "mode {mode:04o} under {access:?}: expected admitted={admitted}, got {other:?}"
                    )
                    .into());
                }
            }
        }
        Ok(())
    }

    fn private_tempdir() -> Result<tempfile::TempDir, Box<dyn std::error::Error>> {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir()?;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700))?;
        Ok(dir)
    }

    #[test]
    fn state_root_lease_rejects_a_foreign_runtime_root_v1() -> TestRes {
        let owned_root = private_tempdir()?;
        let foreign_root = private_tempdir()?;
        let lease = super::StateRootLease::acquire(owned_root.path())?;

        let rejected = lease.require_state_root_v1(foreign_root.path());
        let Err(quanta_index_core::CoreError::InvalidContract(message)) = rejected else {
            return Err("state-root lease accepted a foreign runtime root".into());
        };
        assert!(message.contains("identity mismatch"));
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn state_root_lease_remains_exclusive_until_last_custody_clone_drops_v1() -> TestRes {
        let owned_root = private_tempdir()?;
        let lease = super::StateRootLease::acquire(owned_root.path())?;
        let output_custody = lease.clone();
        let opened = output_custody.try_clone_root_directory_v1()?;
        opened.require_current_v1()?;
        drop(lease);
        drop(output_custody);

        let refused = super::StateRootLease::acquire(owned_root.path());
        assert!(matches!(
            refused,
            Err(quanta_index_core::CoreError::Typed {
                code: quanta_index_contract::SearchPlaneErrorCodeV2::StateRootInUse,
                ..
            })
        ));
        drop(opened);

        let reacquired = super::StateRootLease::acquire(owned_root.path())?;
        reacquired.require_state_root_v1(owned_root.path())?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn state_root_lease_source_upload_keeps_last_owner_live_v1() -> TestRes {
        let owned_root = private_tempdir()?;
        let lease = super::StateRootLease::acquire(owned_root.path())?;
        let store = quanta_index_ipc::SourcePublicationUploadStore::open_at(
            lease.try_clone_root_directory_v1()?,
            lease.state_root_identity_v1(),
            std::ffi::OsStr::new("source-publication-uploads"),
            16,
        )?;
        drop(lease);
        let refused = super::StateRootLease::acquire(owned_root.path());
        if !matches!(
            refused,
            Err(quanta_index_core::CoreError::Typed {
                code: quanta_index_contract::SearchPlaneErrorCodeV2::StateRootInUse,
                ..
            })
        ) {
            return Err("source upload store released its parent root lease".into());
        }
        drop(store);
        let reacquired = super::StateRootLease::acquire(owned_root.path())?;
        reacquired.require_state_root_v1(owned_root.path())?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn state_root_lease_source_upload_refuses_replaced_lock_before_io_v1() -> TestRes {
        use quanta_index_core::SourcePublicationUploadPort as _;
        use std::os::unix::fs::PermissionsExt as _;

        let owned_root = private_tempdir()?;
        let lease = super::StateRootLease::acquire(owned_root.path())?;
        let store = quanta_index_ipc::SourcePublicationUploadStore::open_at(
            lease.try_clone_root_directory_v1()?,
            lease.state_root_identity_v1(),
            std::ffi::OsStr::new("source-publication-uploads"),
            4096,
        )?;
        let batch = quanta_index_contract::SearchCorpusIngestBatch {
            source_event: quanta_index_contract::SourcePublicationEvent {
                stream_id: "lease-upload".into(),
                event_id: "event-1".into(),
                expected_base_event_id: None,
                payload_sha256: [0; 32],
            },
            repo_id: quanta_index_contract::RepoId::new("repo")?,
            revision_id: quanta_index_contract::RevisionId::new("revision")?,
            generation: quanta_index_contract::ManifestGeneration::new(1),
            base_generation: None,
            manifest_digest: "manifest".into(),
            batch_digest: String::new(),
            mode: quanta_index_contract::BatchIngestMode::ReplaceGeneration,
            bundle_payload: None,
            clear_surfaces: Vec::new(),
            replace_scopes: Vec::new(),
            tombstone_scopes: Vec::new(),
            semantic_replace_scopes: Vec::new(),
            semantic_tombstone_scopes: Vec::new(),
            seal: true,
        };
        let identity = quanta_index_ipc::source_publication_upload_identity(&batch)?;
        let part = quanta_index_contract::SourcePublicationUploadPart {
            identity,
            offset: 0,
            bytes: quanta_index_ipc::encode_cbor_payload(&batch)?,
        };
        let budget = RequestBudgetV1::unbounded();
        let _ack = store.stage(&part, &budget)?;
        let _loaded = store.load(identity, &budget, &mut |_bytes| Ok(()))?;
        let uploads = owned_root.path().join("source-publication-uploads");
        let before = std::fs::read_dir(&uploads)?
            .map(|entry| entry.and_then(|entry| std::fs::read(entry.path())))
            .collect::<Result<Vec<_>, _>>()?;
        let lock = owned_root
            .path()
            .join(crate::app::state_format::STATE_ROOT_LEASE_FILE_NAME);
        std::fs::rename(&lock, owned_root.path().join("original-lock"))?;
        std::fs::write(&lock, b"")?;
        std::fs::set_permissions(&lock, std::fs::Permissions::from_mode(0o600))?;
        let replacement_owner = super::StateRootLease::acquire(owned_root.path())?;
        replacement_owner.require_state_root_v1(owned_root.path())?;
        if store.stage(&part, &budget).is_ok()
            || store.load(identity, &budget, &mut |_bytes| Ok(())).is_ok()
            || store.discard(identity).is_ok()
        {
            return Err("upload I/O continued after the held lock entry was replaced".into());
        }
        let after = std::fs::read_dir(&uploads)?
            .map(|entry| entry.and_then(|entry| std::fs::read(entry.path())))
            .collect::<Result<Vec<_>, _>>()?;
        if before.len() != 1 || after != before {
            return Err("replaced lock refusal changed the staged upload".into());
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn state_root_existing_lease_refuses_missing_entries_without_creation() -> TestRes {
        let parent = private_tempdir()?;
        let missing = parent.path().join("missing-root");
        assert!(super::StateRootLease::acquire_existing(&missing).is_err());
        assert!(!missing.exists());
        let existing = private_tempdir()?;
        let marker = existing.path().join("preserved");
        std::fs::write(&marker, b"unchanged")?;
        assert!(super::StateRootLease::acquire_existing(existing.path()).is_err());
        assert!(
            !existing
                .path()
                .join(crate::app::state_format::STATE_ROOT_LEASE_FILE_NAME)
                .exists()
        );
        assert_eq!(std::fs::read(&marker)?, b"unchanged");
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn state_root_existing_lease_preserves_identity_bytes_and_live_owner_refusal() -> TestRes {
        use std::os::unix::fs::MetadataExt as _;
        let root = private_tempdir()?;
        let original = super::StateRootLease::acquire(root.path())?;
        assert!(matches!(
            super::StateRootLease::acquire_existing(root.path()),
            Err(quanta_index_core::CoreError::Typed {
                code: quanta_index_contract::SearchPlaneErrorCodeV2::StateRootInUse,
                ..
            })
        ));
        drop(original);
        let lock = root
            .path()
            .join(crate::app::state_format::STATE_ROOT_LEASE_FILE_NAME);
        std::fs::write(&lock, b"unchanged-lock")?;
        let before = std::fs::metadata(&lock)?;
        let lease = super::StateRootLease::acquire_existing(root.path())?;
        let after = std::fs::metadata(&lock)?;
        assert_eq!(
            (before.dev(), before.ino(), before.mode()),
            (after.dev(), after.ino(), after.mode())
        );
        assert_eq!(std::fs::read(&lock)?, b"unchanged-lock");
        lease.require_state_root_v1(root.path())?;
        let pinned = lease.try_clone_root_directory_v1()?;
        drop(lease);
        assert!(super::StateRootLease::acquire_existing(root.path()).is_err());
        drop(pinned);
        drop(super::StateRootLease::acquire_existing(root.path())?);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn state_root_lease_refuses_symlink_lock_file_v1() -> TestRes {
        use std::os::unix::fs::symlink;

        let owned_root = private_tempdir()?;
        let attacker_root = private_tempdir()?;
        let attacker_target = attacker_root.path().join("attacker-lock");
        std::fs::write(&attacker_target, b"attacker-controlled")?;
        let lock_path = owned_root.path().join(".searchd-state-root.lock");
        symlink(&attacker_target, &lock_path)?;

        let result = super::StateRootLease::acquire(owned_root.path());
        let Err(quanta_index_core::CoreError::Storage(message)) = result else {
            return Err("state-root lease followed a symlink lock file".into());
        };
        assert!(message.contains(".searchd-state-root.lock"));
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn state_root_lease_accepts_canonical_alias_and_its_opened_directory() -> TestRes {
        use std::os::unix::fs::symlink;

        let parent = private_tempdir()?;
        let root = parent.path().join("state");
        let alias = parent.path().join("alias");
        let lease = super::StateRootLease::acquire(&root)?;
        symlink(&root, &alias)?;
        lease.require_state_root_v1(&alias)?;
        lease.require_opened_state_root_v1(&std::fs::File::open(&root)?)?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn state_root_lease_refuses_foreign_opened_directory() -> TestRes {
        let owned = private_tempdir()?;
        let foreign = private_tempdir()?;
        let lease = super::StateRootLease::acquire(owned.path())?;
        let opened = std::fs::File::open(foreign.path())?;
        assert!(lease.require_opened_state_root_v1(&opened).is_err());
        lease.require_opened_state_root_v1(&std::fs::File::open(owned.path())?)?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn state_root_lease_refuses_same_path_directory_replacement() -> TestRes {
        use std::os::unix::fs::PermissionsExt as _;

        let parent = private_tempdir()?;
        let root = parent.path().join("state");
        let moved = parent.path().join("moved-state");
        let lease = super::StateRootLease::acquire(&root)?;
        std::fs::rename(&root, &moved)?;
        std::fs::create_dir(&root)?;
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700))?;
        assert!(lease.require_state_root_v1(&root).is_err());
        assert!(
            lease
                .require_opened_state_root_v1(&std::fs::File::open(&root)?)
                .is_err()
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn state_root_lease_refuses_lock_entry_replacement_while_held() -> TestRes {
        use std::os::unix::fs::PermissionsExt as _;

        let owned = private_tempdir()?;
        let lease = super::StateRootLease::acquire(owned.path())?;
        let lock = owned.path().join(".searchd-state-root.lock");
        let moved = owned.path().join("old-lock");
        std::fs::rename(&lock, &moved)?;
        std::fs::write(&lock, b"")?;
        std::fs::set_permissions(&lock, std::fs::Permissions::from_mode(0o600))?;
        assert!(lease.require_state_root_v1(owned.path()).is_err());
        assert!(
            lease
                .require_opened_state_root_v1(&std::fs::File::open(owned.path())?)
                .is_err()
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn state_root_directory_rechecks_lock_mode_without_cached_success() -> TestRes {
        use std::os::unix::fs::PermissionsExt as _;

        let root = private_tempdir()?;
        let lease = super::StateRootLease::acquire(root.path())?;
        let directory = lease.try_clone_root_directory_v1()?;
        let lock = root.path().join(".searchd-state-root.lock");
        directory.require_current_v1()?;
        std::fs::set_permissions(&lock, std::fs::Permissions::from_mode(0o640))?;
        assert!(matches!(
            directory.require_current_v1(),
            Err(quanta_index_core::CoreError::InvalidContract(_))
        ));
        std::fs::set_permissions(&lock, std::fs::Permissions::from_mode(0o600))?;
        directory.require_current_v1()?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn state_root_directory_rechecks_effective_root_read_permission() -> TestRes {
        use std::os::unix::fs::PermissionsExt as _;

        let root = private_tempdir()?;
        let lease = super::StateRootLease::acquire(root.path())?;
        let directory = lease.try_clone_root_directory_v1()?;
        std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o300))?;
        let refused = directory.require_current_v1();
        std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700))?;
        // The privileged Unix user can read this inode despite its mode;
        // ordinary owners must preserve O_RDONLY's read-access refusal.
        if rustix::process::geteuid().as_raw() == 0 {
            assert!(refused.is_ok());
        } else {
            assert!(matches!(
                refused,
                Err(quanta_index_core::CoreError::Storage(_))
            ));
        }
        directory.require_current_v1()?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn state_root_directory_refuses_canonical_name_symlink_to_held_root() -> TestRes {
        use std::os::unix::fs::symlink;

        let parent = private_tempdir()?;
        let root = parent.path().join("state");
        let moved = parent.path().join("moved-state");
        let lease = super::StateRootLease::acquire(&root)?;
        let directory = lease.try_clone_root_directory_v1()?;
        std::fs::rename(&root, &moved)?;
        symlink(&moved, &root)?;
        assert!(matches!(
            directory.require_current_v1(),
            Err(quanta_index_core::CoreError::Storage(_))
        ));
        std::fs::remove_file(&root)?;
        std::fs::rename(&moved, &root)?;
        directory.require_current_v1()?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn state_root_directory_refuses_symlink_to_held_lock() -> TestRes {
        use std::os::unix::fs::symlink;

        let root = private_tempdir()?;
        let lease = super::StateRootLease::acquire(root.path())?;
        let directory = lease.try_clone_root_directory_v1()?;
        let lock = root.path().join(".searchd-state-root.lock");
        let moved = root.path().join("moved-lock");
        std::fs::rename(&lock, &moved)?;
        symlink(&moved, &lock)?;
        assert!(matches!(
            directory.require_current_v1(),
            Err(quanta_index_core::CoreError::Storage(_))
        ));
        std::fs::remove_file(&lock)?;
        std::fs::rename(&moved, &lock)?;
        directory.require_current_v1()?;
        Ok(())
    }
}
