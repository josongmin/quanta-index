//! Closure authentication for an exact, independently reconstructed old Source body.

use super::{FileObjectReader, IndexError, NativeBootAuthority, NativeBootManifest, WorkBudget};
use quanta_index_contract::{
    RevisionId,
    index::{NativeProtectedSourceRoutesV1, native_protected_view_marker_ref_v1},
    native_independent_source_recovery_v1::IndependentRecoveryPublicationV1,
};
use quanta_index_core::index::{Digest, MemoryLifetime, ObjectRef, SourceCut, StoredObject};
use quanta_index_storage::SourceBodyRecoveryTargetV1;

/// Inputs must be bound by the caller to the held old selection and independent
/// FULL. Extra roots come from the same held custody for protection outside
/// the protected route and retained Catalog custody. This input alone does not authorize publication.
pub(super) struct ReconstructedOldSourceV1<'a> {
    pub(super) cut: &'a SourceCut,
    pub(super) revision: &'a RevisionId,
    pub(super) body: SourceBodyRecoveryTargetV1<'a>,
    pub(super) separately_protected_roots: &'a [ObjectRef],
}

/// An independently verified reconstruction bound to the exact old selection.
/// This type is held through the cutover checkpoints. Byte-bearing wire input
/// must pass the independent FULL/manifest verification before construction.
pub(super) struct SelectedOldSourceRecoveryV1<'a> {
    previous: IndependentRecoveryPublicationV1,
    revision: &'a RevisionId,
    body: SourceBodyRecoveryTargetV1<'a>,
}

impl SelectedOldSourceRecoveryV1<'_> {
    pub(super) fn require_selection_v1(&self, fingerprint: Digest) -> Result<(), IndexError> {
        if self.previous.selection_sha256 != fingerprint {
            return Err(IndexError::DigestConflict);
        }
        Ok(())
    }

    pub(super) fn require_publication_v1<'a>(
        &'a self,
        fingerprint: Digest,
        root_nonce: [u8; 32],
        selected: &'a NativeBootManifest,
    ) -> Result<ReconstructedOldSourceV1<'a>, IndexError> {
        self.require_selection_v1(fingerprint)?;
        if self.previous.root_nonce != Digest(root_nonce)
            || self.previous.operation != selected.operation
            || self.previous.view != selected.publication.identity
            || self.previous.source_cut
                != selected
                    .publication
                    .source
                    .input_context_digest()
                    .map_err(|error| IndexError::Storage(error.to_string()))?
        {
            return Err(IndexError::DigestConflict);
        }
        Ok(ReconstructedOldSourceV1 {
            cut: &selected.publication.source,
            revision: self.revision,
            body: SourceBodyRecoveryTargetV1 {
                repository: self.body.repository,
                path: self.body.path,
                candidate_bytes: self.body.candidate_bytes,
            },
            separately_protected_roots: &[],
        })
    }
}

// The fixture supplies the independent custody records. Product construction
// belongs at the FD6 ingress that will authenticate the producer reservation.
#[cfg(test)]
pub(super) struct VerifiedCandidateRecoveryBodyV1<'a> {
    matched: quanta_index_contract::native_independent_source_recovery_v1::MatchedIndependentNativeFullV1<'a>,
    body: StoredObject,
}

#[cfg(test)]
impl<'a> VerifiedCandidateRecoveryBodyV1<'a> {
    pub(super) fn verify_v1(
        matched: quanta_index_contract::native_independent_source_recovery_v1::MatchedIndependentNativeFullV1<'a>,
        reader: &FileObjectReader,
        new_cut: &SourceCut,
        budget: &mut WorkBudget,
    ) -> Result<Self, IndexError> {
        let binding = matched.binding_v1();
        let matches_request = {
            let request = reader.get(binding.candidate.operation.request, budget)?;
            quanta_index_kernel::with_decoded_update_request_v1(
                &request.payload,
                budget,
                |decoded, _| {
                    decoded.operation == binding.candidate.operation.key
                        && decoded.kind.source_mode() == binding.candidate.operation.source_mode
                        && decoded.expected_view == binding.private_source_custody.prior_view
                },
            )?
        };
        if !matches_request {
            return Err(IndexError::DigestConflict);
        }
        let (_count, body) = reader.verify_source_recovery_full_body_v1(
            new_cut,
            binding.candidate.source_cut,
            &binding.repo_id,
            matched.manifest_v1().included_v1().iter().map(|row| {
                quanta_index_storage::SourceRecoveryFullFileV1 {
                    path: &row.path,
                    language: &row.language,
                    byte_len: row.byte_len,
                    sha256: row.sha256,
                }
            }),
            &matched.target_v1().path,
            budget,
        )?;
        Ok(Self { matched, body })
    }

    pub(super) fn for_previous_v1(&self) -> SelectedOldSourceRecoveryV1<'_> {
        let binding = self.matched.binding_v1();
        SelectedOldSourceRecoveryV1 {
            previous: binding.previous,
            revision: &binding.revision_id,
            body: SourceBodyRecoveryTargetV1 {
                repository: &binding.repo_id,
                path: &self.matched.target_v1().path,
                candidate_bytes: &self.body.payload,
            },
        }
    }
}

pub(super) fn verify_closure_v1(
    authority: &NativeBootAuthority,
    root_nonce: [u8; 32],
    reader: &FileObjectReader,
    manifest: &NativeBootManifest,
    recovery: &ReconstructedOldSourceV1<'_>,
    maximum: u32,
    budget: &mut WorkBudget,
) -> Result<[StoredObject; 2], IndexError> {
    let route = manifest
        .protected_source_routes
        .ok_or(IndexError::SnapshotUnavailable)?;
    // The first recovery scope is one direct Source head. An origin/anchor
    // can itself carry a protected owner edge, including a compact ancestor.
    if route.marker_anchor.is_some() || route.count != 1 {
        return Err(IndexError::Conflict);
    }
    let stored = reader.get(route.object, budget)?;
    let registration = stored.registration.clone();
    quanta_index_core::index::with_native_protected_source_routes_v1(
        route.object,
        Some(route.count),
        stored,
        budget,
        |routes, budget| {
            let strict_edges =
                strict_route_edges_v1(manifest, routes, &registration.children, recovery)?;
            let mut body_reference = None;
            quanta_index_catalog::visit_native_source_recovery_roots_v1(
                authority.lease.state_root_identity_v1(),
                authority.io.as_ref(),
                manifest,
                routes,
                root_nonce,
                budget,
                |roots, budget| {
                    let reference = match body_reference {
                        Some(reference) => reference,
                        None => {
                            let reference = reader
                                .identify(recovery.body.candidate_bytes, &[], budget)?
                                .reference;
                            body_reference = Some(reference);
                            reference
                        }
                    };
                    reader.verify_source_recovery_protected_roots_v1(
                        roots, reference, maximum, budget,
                    )
                },
            )?;
            let extra = recovery.separately_protected_roots;
            let count = strict_edges
                .iter()
                .flatten()
                .count()
                .checked_add(usize::from(manifest.retired_projection_policy.is_some()))
                .and_then(|count| count.checked_add(extra.len()))
                .ok_or(IndexError::ResourceLimited)?;
            if count > usize::try_from(maximum).map_err(|_| IndexError::ResourceLimited)? {
                return Err(IndexError::ResourceLimited);
            }
            let bytes = count
                .checked_mul(std::mem::size_of::<ObjectRef>())
                .and_then(|bytes| u64::try_from(bytes).ok())
                .ok_or(IndexError::ResourceLimited)?;
            let _memory = budget
                .reserve_memory(bytes, MemoryLifetime::Temporary)?
                .ok_or(IndexError::ResourceLimited)?;
            budget.checkpoint()?;
            let mut roots = Vec::new();
            roots
                .try_reserve_exact(count)
                .map_err(|_| IndexError::ResourceLimited)?;
            if roots.capacity() > count {
                return Err(IndexError::ResourceLimited);
            }
            roots.extend(strict_edges.into_iter().flatten());
            roots.extend(
                manifest
                    .retired_projection_policy
                    .map(|policy| policy.object),
            );
            roots.extend_from_slice(extra);
            let target = SourceBodyRecoveryTargetV1 {
                repository: recovery.body.repository,
                path: recovery.body.path,
                candidate_bytes: recovery.body.candidate_bytes,
            };
            reader.verify_source_body_recovery_closure_v1(
                recovery.cut,
                target,
                &roots,
                maximum,
                budget,
            )
        },
    )?;
    Ok([
        reader.get(manifest.operation.request, budget)?,
        reader.get(manifest.publication.profile, budget)?,
    ])
}

fn strict_route_edges_v1(
    manifest: &NativeBootManifest,
    routes: &NativeProtectedSourceRoutesV1,
    physical_children: &[ObjectRef],
    recovery: &ReconstructedOldSourceV1<'_>,
) -> Result<[Option<ObjectRef>; 10], IndexError> {
    let [head] = routes.heads.as_slice() else {
        return Err(IndexError::Conflict);
    };
    if routes.native_origin.is_some() || !routes.repomap_heads.is_empty() {
        return Err(IndexError::Conflict);
    }

    let publication = &head.publication;
    if &head.repo_id != recovery.body.repository
        || &head.revision_id != recovery.revision
        || head.operation != manifest.operation
        || publication != &manifest.publication
        || &publication.source != recovery.cut
        || &head.source_publication.source != recovery.cut
    {
        return Err(IndexError::DigestConflict);
    }
    let owners = publication
        .source
        .owners
        .0
        .ok_or(IndexError::SnapshotUnavailable)?;
    let marker = native_protected_view_marker_ref_v1(publication.identity)
        .map_err(|_| IndexError::DigestConflict)?;
    // Omit only the authenticated (BOOT and direct route) Source owners role.
    // A strict role that aliases that same object stays in the strict walk.
    let strict = [
        Some(head.operation.request),
        Some(head.source_operation.request),
        Some(publication.profile),
        Some(head.source_publication.profile),
        publication.source.paths.0,
        publication.source.frontiers.0,
        publication.projections.0,
        publication.members.0,
        publication.coverage.0,
        Some(marker),
    ];
    // Require full coverage of the authenticated physical direct children.
    // An unrecognized wire edge must never disappear from the strict walk.
    if physical_children.binary_search(&owners).is_err()
        || strict
            .iter()
            .flatten()
            .any(|edge| physical_children.binary_search(edge).is_err())
        || physical_children.iter().any(|edge| {
            *edge != owners
                && !strict
                    .iter()
                    .flatten()
                    .any(|strict_edge| strict_edge == edge)
        })
    {
        return Err(IndexError::DigestConflict);
    }
    Ok(strict)
}
