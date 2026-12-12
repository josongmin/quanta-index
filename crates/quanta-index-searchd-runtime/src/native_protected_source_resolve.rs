//! Resolve protected revisions from the live selected BOOT manifest.
//! The caller supplies only a repository pair, never an object or workspace.

use super::*;
use quanta_index_contract::{
    index::CatalogView,
    native_protocol::{
        NATIVE_DSL_POLICY_V1, NATIVE_DSL_PRODUCER_V1, NATIVE_DSL_SCHEMA_V1, NativeDslKindV1,
        NativeProtectedStructuralReadScopeV1, NativeProtectedTextReadScopeV1,
        NativeRootScopedViewV1,
    },
    source_observation_manifest_v1::VerifiedSourceObservationManifestV1,
};
use quanta_index_core::index::{
    MAX_NATIVE_PROTECTED_VIEW_MARKER_BYTES_V1, MemoryLease, MemoryLifetime,
    NativeProtectedSourceRoutesV1, ProtectedTextObservation, native_immutable_object_ref_v1,
    native_protected_view_marker_bytes_v1, ports::ImmutableObjectPort,
    with_native_protected_source_routes_v1,
};

/// Installed Original authority for public protected Text leases.
pub trait NativeProtectedTextAuthorityV1: Send + Sync {
    /// Authorize the kernel-authenticated peer for this tenant and repository,
    /// then independently authenticate the Original observation for the selected
    /// cut. The returned lease funds the verified observation until the
    /// session takes ownership of its retained backing.
    fn authorize(
        &self,
        uid: u32,
        scope: &NativeProtectedTextReadScopeV1,
        selected: &CatalogView,
        budget: &mut WorkBudget,
    ) -> Result<(VerifiedSourceObservationManifestV1, MemoryLease), IndexError>;

    /// Grant Structural independently from an installed Text grant.
    fn authorize_structural(
        &self,
        _uid: u32,
        _scope: &NativeProtectedStructuralReadScopeV1,
        _selected: &CatalogView,
        _budget: &mut WorkBudget,
    ) -> Result<(VerifiedSourceObservationManifestV1, MemoryLease), IndexError> {
        Err(IndexError::SnapshotUnavailable)
    }
}

impl NativeDispatcher {
    pub(crate) fn pin_protected_structural_v1(
        &self,
        uid: u32,
        scope: NativeProtectedStructuralReadScopeV1,
        budget: &mut WorkBudget,
    ) -> Result<quanta_index_kernel::ReadTicket, IndexError> {
        let selection = scope
            .selection_v1()
            .map_err(|_| IndexError::SnapshotUnavailable)?;
        let projection_id = scope.scope.projection(NativeDslKindV1::Structural);
        if let Some(retirement) = &self.retirement_approval {
            retirement.reject_projection(projection_id)?;
        }
        let authority = self
            .protected_text_authority
            .get()
            .ok_or(IndexError::SnapshotUnavailable)?;
        let (selected, boot) = self.selected_protected_source_view_v1(
            &scope.scope.repository,
            &scope.scope.revision,
            scope.source_view,
            budget,
        )?;
        let ticket = self.kernel.pin_view(selection, budget)?;
        if let Err(error) = require_structural_source_basis(&selected.view, ticket.view()) {
            return ticket.finish(Err(error), budget);
        }
        let serving = ticket.view().clone();
        let verify = (|| {
            let observation = authority.authorize_structural(uid, &scope, &serving, budget)?;
            let (view, projection) =
                self.kernel
                    .read_projection_binding_from_ticket(&ticket, projection_id, budget)?;
            let binding = projection
                .filter(|binding| {
                    binding.source == serving.source
                        && binding.producer == NATIVE_DSL_PRODUCER_V1
                        && binding.schema == NATIVE_DSL_SCHEMA_V1
                        && binding.producer_policy == NATIVE_DSL_POLICY_V1
                })
                .ok_or(IndexError::SnapshotUnavailable)?;
            let projection = binding
                .native_object_ref_v1()
                .ok_or(IndexError::DigestConflict)?;
            if scope
                .continuation
                .is_some_and(|expected| expected != (view, projection))
            {
                return Err(IndexError::SnapshotUnavailable);
            }
            self.require_selected_structural_root(&selected, &boot, budget)?;
            Ok((projection, observation))
        })();
        let (projection, (observation, observation_memory)) = match verify {
            Ok(binding) => binding,
            Err(error) => return ticket.finish(Err(error), budget),
        };
        let bytes = scope
            .scope
            .repository
            .backing_capacity()
            .checked_add(scope.scope.revision.backing_capacity())
            .ok_or(IndexError::ResourceLimited)?;
        let backing = observation
            .retained_backing_bytes_v1()
            .and_then(|bytes| u64::try_from(bytes).ok())
            .ok_or(IndexError::ResourceLimited)?;
        if backing > observation_memory.bytes() {
            return ticket.finish(Err(IndexError::ResourceLimited), budget);
        }
        let retained = u64::try_from(bytes)
            .ok()
            .and_then(|bytes| bytes.checked_add(backing))
            .ok_or(IndexError::ResourceLimited)?;
        let memory = self.resources.reserve_response_memory(retained)?;
        let result = ticket.bind_protected_structural_v1(
            scope,
            projection,
            &serving,
            observation,
            memory,
        );
        drop(observation_memory);
        result
    }

    pub(crate) fn verify_protected_structural_renewal_v1(
        &self,
        uid: u32,
        ticket: &quanta_index_kernel::ReadTicket,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        let Some((scope, original)) = ticket.protected_structural_open_v1() else {
            return Ok(());
        };
        let authority = self
            .protected_text_authority
            .get()
            .ok_or(IndexError::SnapshotUnavailable)?;
        let (selected, boot) = self.selected_protected_source_view_v1(
            &scope.scope.repository,
            &scope.scope.revision,
            scope.source_view,
            budget,
        )?;
        require_structural_source_basis(&selected.view, ticket.view())?;
        let (current, _memory) = authority.authorize_structural(uid, scope, ticket.view(), budget)?;
        if quanta_index_core::index::Digest(current.digest_v1()) != original.digest() {
            return Err(IndexError::SnapshotUnavailable);
        }
        self.require_selected_structural_root(&selected, &boot, budget)
    }

    fn require_selected_structural_root(
        &self,
        selected: &NativeRootScopedViewV1,
        boot: &quanta_index_catalog::NativeBootManifest,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        if self.catalog.native_boot_manifest(budget)?.as_ref() != Some(boot)
            || self.catalog.observe_native_root_nonce_v1(budget)? != selected.root_nonce.0
            || self.current_root_identity_for_view(budget)?
                != (quanta_index_core::publication_capacity::InodeKey {
                    device: selected.root_device,
                    inode: selected.root_inode,
                })
        {
            return Err(IndexError::SnapshotUnavailable);
        }
        Ok(())
    }

    pub(crate) fn pin_protected_text_v1(
        &self,
        uid: u32,
        scope: NativeProtectedTextReadScopeV1,
        budget: &mut WorkBudget,
    ) -> Result<quanta_index_kernel::ReadTicket, IndexError> {
        let authority = self
            .protected_text_authority
            .get()
            .ok_or(IndexError::SnapshotUnavailable)?;
        let (selected, boot) = self.selected_protected_source_view_v1(
            &scope.repository,
            &scope.revision,
            scope.view,
            budget,
        )?;
        let (observation, temporary) = authority.authorize(uid, &scope, &selected.view, budget)?;
        let retained = observation
            .retained_backing_bytes_v1()
            .ok_or(IndexError::ResourceLimited)?;
        let retained = u64::try_from(retained).map_err(|_width| IndexError::ResourceLimited)?;
        if retained > temporary.bytes() {
            return Err(IndexError::ResourceLimited);
        }
        budget.checkpoint()?;
        let backing = MemoryLease::shared_allocation_backing_layout(
            std::alloc::Layout::new::<ProtectedTextObservation>(),
        )?;
        let fixed_bytes = scope.repository.backing_capacity()
            .checked_add(backing.size())
            .ok_or(IndexError::ResourceLimited)?;
        let bytes = u64::try_from(fixed_bytes)
            .map_err(|_width| IndexError::ResourceLimited)?
            .and_then(|bytes| bytes.checked_add(retained))
            .ok_or(IndexError::ResourceLimited)?;
        let scope_memory = self.resources.reserve_response_memory(bytes)?;
        drop(temporary);
        let ticket = self
            .kernel
            .pin_view(ViewSelection::Exact(scope.view), budget)?;
        // The independent Original read can outlive a BOOT selection. Observe
        // the selected authority again while the exact view is already pinned.
        if self.catalog.native_boot_manifest(budget)?.as_ref() != Some(&boot)
            || self.catalog.observe_native_root_nonce_v1(budget)? != selected.root_nonce.0
            || self.current_root_identity_for_view(budget)?
                != (quanta_index_core::publication_capacity::InodeKey {
                    device: selected.root_device,
                    inode: selected.root_inode,
                })
        {
            return ticket.finish(Err(IndexError::SnapshotUnavailable), budget);
        }
        ticket.bind_protected_text_v1(scope, &selected.view, observation, scope_memory)
    }

    pub(super) fn verify_protected_view_markers_v1(
        &self,
        routes: &NativeProtectedSourceRoutesV1,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        let marker_scratch = u64::try_from(4 * MAX_NATIVE_PROTECTED_VIEW_MARKER_BYTES_V1)
            .map_err(|_width| IndexError::ResourceLimited)?;
        let _marker_memory = budget
            .reserve_memory(marker_scratch, MemoryLifetime::Temporary)?
            .ok_or(IndexError::ResourceLimited)?;
        // Route validation already binds each shared Source/RepoMap pair
        // to one exact publication. Read that marker once.
        let repomap_only = routes.repomap_heads.iter().filter(|head| {
            let pair = (head.repo_id.as_str(), head.revision_id.as_str());
            routes
                .heads
                .binary_search_by(|source| {
                    (source.repo_id.as_str(), source.revision_id.as_str()).cmp(&pair)
                })
                .is_err()
        });
        let genesis = routes
            .repomap_heads
            .iter()
            .filter(|head| head.source_operation.is_none())
            .map(|head| head.source_publication.identity);
        for view in routes
            .heads
            .iter()
            .map(|head| head.publication.identity)
            .chain(repomap_only.map(|head| head.publication.identity))
            .chain(genesis)
        {
            let expected = native_protected_view_marker_bytes_v1(view)
                .map_err(|message| IndexError::InvalidInput(message.into()))?;
            let marker_ref = native_immutable_object_ref_v1(&expected, &[]).ok_or_else(|| {
                IndexError::InvalidInput("protected view marker identity overflows".into())
            })?;
            let marker = self.objects.get(marker_ref, budget)?;
            if marker.payload != expected || !marker.registration.children.is_empty() {
                return Err(IndexError::DigestConflict);
            }
        }
        Ok(())
    }

    pub(super) fn with_selected_protected_routes_v1<T>(
        &self,
        budget: &mut WorkBudget,
        visit: impl FnOnce(
            &quanta_index_catalog::NativeBootManifest,
            &NativeProtectedSourceRoutesV1,
            &mut WorkBudget,
        ) -> Result<T, IndexError>,
    ) -> Result<
        (
            T,
            quanta_index_core::publication_capacity::InodeKey,
            [u8; 32],
        ),
        IndexError,
    > {
        let before = self.current_root_identity_for_view(budget)?;
        let selected = self
            .catalog
            .native_boot_manifest(budget)?
            .ok_or(IndexError::SnapshotUnavailable)?;
        let route = selected
            .protected_source_routes
            .ok_or(IndexError::SnapshotUnavailable)?;
        let stored = self.objects.get(route.object, budget)?;
        let result = with_native_protected_source_routes_v1(
            route.object,
            Some(route.count),
            stored,
            budget,
            |routes, budget| {
                self.verify_protected_view_markers_v1(routes, budget)?;
                visit(&selected, routes, budget)
            },
        )?;
        let nonce = self.catalog.observe_native_root_nonce_v1(budget)?;
        if self.current_root_identity_for_view(budget)? != before || nonce == [0; 32] {
            return Err(IndexError::DigestConflict);
        }
        budget.checkpoint()?;
        Ok((result, before, nonce))
    }

    pub(super) fn resolve_protected_source_head_v1(
        &self,
        repo_id: &quanta_index_contract::RepoId,
        revision_id: &quanta_index_contract::RevisionId,
        budget: &mut WorkBudget,
    ) -> Result<NativeIndexResponse, IndexError> {
        let (view, before, nonce) =
            self.with_selected_protected_routes_v1(budget, |selected, routes, budget| {
                self.catalog
                    .resolve_selected_native_protected_source_head_v1(
                        selected,
                        routes,
                        repo_id,
                        revision_id,
                        budget,
                    )
            })?;
        Ok(NativeIndexResponse::RootScopedView(
            quanta_index_contract::native_protocol::NativeRootScopedViewV1 {
                view,
                root_nonce: quanta_index_core::index::Digest(nonce),
                root_device: before.device,
                root_inode: before.inode,
            },
        ))
    }

    pub(super) fn resolve_protected_source_view_v1(
        &self,
        repo_id: &quanta_index_contract::RepoId,
        revision_id: &quanta_index_contract::RevisionId,
        expected_view: quanta_index_contract::index::ViewRef,
        budget: &mut WorkBudget,
    ) -> Result<NativeIndexResponse, IndexError> {
        self.selected_protected_source_view_v1(repo_id, revision_id, expected_view, budget)
            .map(|(view, _selected)| NativeIndexResponse::RootScopedView(view))
    }

    fn selected_protected_source_view_v1(
        &self,
        repo_id: &quanta_index_contract::RepoId,
        revision_id: &quanta_index_contract::RevisionId,
        expected_view: quanta_index_contract::index::ViewRef,
        budget: &mut WorkBudget,
    ) -> Result<
        (
            NativeRootScopedViewV1,
            quanta_index_catalog::NativeBootManifest,
        ),
        IndexError,
    > {
        let ((view, boot), before, nonce) =
            self.with_selected_protected_routes_v1(budget, |selected, routes, budget| {
                self.catalog
                    .resolve_selected_native_protected_source_view_v1(
                        selected,
                        routes,
                        repo_id,
                        revision_id,
                        expected_view,
                        budget,
                    )
                    .map(|view| (view, selected.clone()))
            })?;
        Ok((
            NativeRootScopedViewV1 {
                view,
                root_nonce: quanta_index_core::index::Digest(nonce),
                root_device: before.device,
                root_inode: before.inode,
            },
            boot,
        ))
    }
}

fn require_structural_source_basis(
    anchor: &CatalogView,
    serving: &CatalogView,
) -> Result<(), IndexError> {
    if serving.identity.workspace != anchor.identity.workspace
        || serving.identity.epoch != anchor.identity.epoch
        || serving.identity.sequence < anchor.identity.sequence
        || (serving.identity.sequence == anchor.identity.sequence
            && serving.identity != anchor.identity)
        || serving.source != anchor.source
        || serving.profile != anchor.profile
    {
        return Err(IndexError::SnapshotUnavailable);
    }
    Ok(())
}
