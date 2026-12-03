//! Maintenance authority retained independently of the IPC dispatcher.

use std::sync::Arc;

use quanta_index_catalog::SqliteCatalog;
use quanta_index_contract::index::{IndexInstanceId, ObjectRef, OwnerKey, ViewRef, ViewSelection};
use quanta_index_core::index::{
    BootstrapRef, IndexError, InputDomain, MAX_RECLAIM_DRAIN_PAGE, MemoryLifetime,
    SourceRecordOwner, WorkBudget, decode_member_binding,
    effort::{ReservationGuard, ResourceNeed},
    member_map_key, owner_map_key,
    ports::{CatalogGenesisPort, ImmutableObjectPort, PersistentMapPort},
};
use quanta_index_kernel::{Kernel, with_loaded_profile_v1};
use quanta_index_searchd::app::runtime::StateRootLease;
use quanta_index_storage::FileObjectStore;

use crate::{
    native_reclaim_driver::{NativeReclaimConfig, NativeReclaimStep, reclaim_one_step},
    native_resources::{NativeClassScheduler, NativeResourcePlan},
    native_scratch_io::NativeScratchIo,
};

#[path = "native/source_scrub_page.rs"]
mod source_scrub_page;
#[path = "native/source_scrub_schedule.rs"]
mod source_scrub_schedule;
pub use source_scrub_page::{NativeSourceScrubCursor, NativeSourceScrubPage};
pub(crate) use source_scrub_schedule::NativeSourceScrubConfig;

// One bounded GC step may decode a 1 MiB catalog registration and stream a
// 16 MiB object with a second physical recheck. The extra 64 KiB is the
// store's streaming hash buffer. These are logical service reservations,
// not a measured RSS or disk ceiling.
const GC_STEP_MIN_MEMORY_BYTES: u64 = 4_259_840;
const GC_STEP_MIN_IO_BYTES: u64 = 67_108_864;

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
    pub(super) fn new(
        kernel: Arc<Kernel<SqliteCatalog>>,
        catalog: Arc<SqliteCatalog>,
        objects: Arc<FileObjectStore>,
        maintenance_scheduler: Arc<NativeClassScheduler>,
        maintenance_need: ResourceNeed,
        io: Arc<NativeScratchIo>,
        wal_checkpoint_bytes: u64,
        lease: Arc<StateRootLease>,
    ) -> Self {
        Self {
            kernel,
            catalog,
            objects,
            maintenance_scheduler,
            maintenance_need,
            io,
            wal_checkpoint_bytes,
            _lease: lease,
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
