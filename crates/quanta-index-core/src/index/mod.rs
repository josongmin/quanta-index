//! Native incremental application contracts. No backend or runtime dependency.
mod attempt;
pub mod budget;
pub mod effort;
mod error;
pub mod existing_file;
pub(crate) mod existing_tree;
pub mod history_checkpoint;
mod install_ports;
mod lifetime;
mod map_roots;
mod map_value;
mod memory;
mod metadata;
mod mutations;
pub mod object_install;
mod object_ref_trie;
mod owned_work;
mod owner_coverage;
pub mod ports;
mod protected_text_observation;
mod protected_source_routes;
mod query;
mod read_attempt;
mod read_settlement;
mod reclaim;
mod records;
mod registration;
mod repository_key;
mod scratch;
mod searchable;
mod source_paths;
mod staging_payload;
mod work;
pub use budget::scoped_memory::ScopedMemoryBudget;
pub use budget::{QueryVisitUsage, WorkBudget, WorkBudgetDenial, WorkLimits, WorkUsage};
pub use error::IndexError;
pub use lifetime::{
    ReadSessionLease, ReadSessionRecoveryPage, ReadSessionRef, ReadTicketLease,
    validate_read_ticket_lease,
};
pub use map_roots::{MapRootBuilder, StagedMapRootIter, StagedMapRoots};
pub use map_value::{
    EncodedMapValue, InlineMapValue, MAX_MAP_INLINE_BYTES, MAX_MAP_INLINE_CHILDREN,
    MAX_MAP_VALUE_WIRE_BYTES, MapValue,
};
pub use memory::{
    MemoryCredit, MemoryCreditClosePort, MemoryCreditLimits, MemoryLease, MemoryLeaseOwner,
    MemoryLifetime, MemoryScope, MemoryScopePort,
};
pub use metadata::{
    MAX_BINDING_METADATA_BYTES, decode_coverage_binding, decode_member_binding,
    decode_owner_coverage, decode_owner_member_binding, decode_projection_binding,
    decode_projection_certificate, decode_projection_owner,
};
pub use mutations::{
    OwnerMutationCursor, OwnerMutationDigest, SourceChangeCursor, SourceInputCursor,
    SourceSnapshotCursor, decode_owner_mutation_value, is_canonical_empty_mutation_set,
    owner_mutation_value,
};
pub use object_ref_trie::ObjectRefTrie;
pub use owned_work::{
    OWNED_WORK_PRODUCER, OwnedReadyOutcome, OwnedWorkAssignment, OwnedWorkBegin, OwnedWorkDefer,
    OwnedWorkGrant, OwnedWorkPolicy, OwnedWorkReport, OwnedWorkTerminal,
};
pub use owner_coverage::{pending_owner_coverage_value, read_owner_coverage};
pub use ports::{
    AttemptContext, ObjectReadFile, ObjectReadIoPort, ObjectWriteIoPort,
    ObjectWriteSyncDirectories, ObjectWriteTicket,
};
pub use protected_source_routes::{
    NativeProtectedSnapshotPageV1, decode_native_protected_source_routes_v1,
    validate_inline_native_protected_snapshot_v1, with_native_protected_snapshot_stream_v1,
    with_native_protected_snapshot_v1, with_native_protected_source_routes_v1,
};
pub use protected_text_observation::ProtectedTextObservation;
pub use quanta_index_contract::RepoId;
pub use quanta_index_contract::index::*;
pub use query::{
    FiniteScore, FiniteScoreError, IndexQueryPort, NativeTextHitSource, QueryCoverage,
    QueryOutcome, QueryReadContext,
};
pub use read_attempt::CatalogReadAttempt;
pub use read_settlement::{
    CatalogReadSettlementPort, NativeReadReleaseObservation, NativeReadSettlement,
    NativeReadSettlementBlocker, NativeReadSettlementScope, NativeReadSettlementStatus,
};
pub use reclaim::{
    MAX_RECLAIM_CANDIDATES, MAX_RECLAIM_CHILDREN, MAX_RECLAIM_DRAIN_PAGE, ObjectNamespaceBinding,
    ObjectUnlinkPort, PhysicalIncarnation, ReclaimCandidate, ReclaimDrainPage, ReclaimKind,
    ReclaimPermit, ReclaimTarget, ReclaimWork, ReclaimWorkPage, RetiringRef,
};
pub use records::{
    AdmissionOutcome, BaseMember, BootstrapRef, DeltaInput, MapBatchRequest, MapBatchWrite,
    MapEdit, MapPage, MapPageCursor, MapPageData, MapPageEntry, MapWrite, ObjectBatchInput,
    ObjectInstallScope, OrdinalMapEdit, PlanContext, PlanDecision, PreparedPublication,
    SourceChange, SourceDelta, SourcePathKey, SourcePathOwners, SourcePathRepositoryKey,
    SourceRecordOwner, StagedObjectReferenceIter, StagedObjectReferences, StoredObject,
    StoredObjectData, TicketRecord, member_map_key, owner_from_map_key, owner_from_path_map_value,
    owner_map_key, path_owner_map_value, producer_owner_prefix,
};
pub use registration::{
    RegisteredObject, RegisteredObjectBatch, RegisteredObjectData, RegisteredObjectIter,
};
pub use scratch::{
    ScratchAllocation, ScratchIoBinding, ScratchIoScope, ScratchNamespaceLease, ScratchRequest,
    ScratchSpacePort, ScratchSqliteVfs,
};
pub use source_paths::{
    read_repository_path_source, validate_source_path_repository_key, visit_repository_path_owners,
    visit_repository_path_sources,
};
pub use work::{
    MAX_WORK_ACTION_BYTES, ObjectChildren, WorkAction, WorkActionDigest, WorkActionSet,
};

pub use searchable::{SearchableParentPreparation, SearchablePreparation};
pub use staging_payload::{StagedObjectBatch, StagedPayload, encode_staged_json};
