//! Resolve protected revisions from the live selected BOOT manifest.
//! The caller supplies only a repository pair, never an object or workspace.

use super::*;
use quanta_index_contract::{
    index::CatalogView,
    native_protocol::{NativeProtectedTextReadScopeV1, NativeRootScopedViewV1},
    source_observation_manifest_v1::VerifiedSourceObservationManifestV1,
};
use quanta_index_core::index::{
    MAX_NATIVE_PROTECTED_VIEW_MARKER_BYTES_V1, MemoryLease, MemoryLifetime,
    NativeProtectedSourceRoutesV1, native_immutable_object_ref_v1,
    native_protected_view_marker_bytes_v1, ports::ImmutableObjectPort,
    with_native_protected_source_routes_v1,
};

/// Installed Original authority for public protected Text leases.
pub trait NativeProtectedTextAuthorityV1: Send + Sync {
    /// Authorize the kernel-authenticated peer for this tenant and repository,
    /// then independently authenticate the Original observation for the selected
    /// cut. The returned grant owns the verified observation's heap backing.
    fn authorize(
        &self,
        uid: u32,
        scope: &NativeProtectedTextReadScopeV1,
        selected: &CatalogView,
        budget: &mut WorkBudget,
    ) -> Result<(VerifiedSourceObservationManifestV1, MemoryLease), IndexError>;
}

impl NativeDispatcher {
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
        let observation = authority.authorize(uid, &scope, &selected.view, budget)?;
        let ticket = self
            .kernel
            .pin_view(ViewSelection::Exact(scope.view), budget)?;
        // The independent Original read can outlive a BOOT selection. Observe
        // the selected authority again while the exact view is already pinned.
        if self.catalog.native_boot_manifest(budget)?.as_ref() != Some(&boot)
            || self.current_root_identity_for_view(budget)?
                != (quanta_index_core::publication_capacity::InodeKey {
                    device: selected.root_device,
                    inode: selected.root_inode,
                })
        {
            return ticket.finish(Err(IndexError::SnapshotUnavailable), budget);
        }
        let bytes = u64::try_from(scope.repository.backing_capacity())
            .map_err(|_width| IndexError::ResourceLimited)?;
        let scope_memory = self.resources.reserve_response_memory(bytes)?;
        ticket.bind_protected_text_v1(scope, &selected.view, &observation.0, scope_memory)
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
