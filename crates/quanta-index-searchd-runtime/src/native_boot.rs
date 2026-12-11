//! Selection, physical authentication and same-lease service handoff.
//! Catalog is the sole selection issuer; no second durable head is introduced.

#[path = "native_boot/catalog_digest.rs"]
mod catalog_digest;
#[path = "native_boot/receipt.rs"]
mod receipt;
#[path = "native_boot/restore_forward.rs"]
mod restore_forward;
#[path = "native_boot/retired_policy_profile_v1.rs"]
pub(crate) mod retired_policy_profile_v1;
#[path = "native_boot/settle_published_v1.rs"]
mod settle_published_v1;
#[path = "native_boot/source_body_recovery_v1.rs"]
mod source_body_recovery_v1;

pub(super) use restore_forward::publish_v1 as publish_restore_forward_under_locked_selection_v1;
pub(crate) use restore_forward::{
    CatalogWatchPublicationV7, HeldAck8CatalogReadbackV1, HeldPreviousNativeV1, RestoreForwardSourceRefusalV1,
    publish_installed_independent_full_v1, verify_locked_source_only_catalog_v7,
};
pub(crate) use settle_published_v1::with_verified_settlement_root_v1;

use std::{fs, sync::Arc};

use anyhow::{Result, anyhow, bail};
use quanta_index_catalog::{
    LegacyHistorySourceProofV1, LegacyHistorySourceVerifier, NativeBootManifest,
    verify_native_boot_candidate, verify_native_boot_catalog, verify_native_boot_current_candidate,
    verify_native_legacy_history_recovery_publications_v1,
    verify_native_rollback_with_source_publications,
};
use quanta_index_contract::index::{
    RetiredProjectionPolicyErrorV1, RetiredProjectionPolicyRefV1, WorkspaceKey,
    decode_retired_projection_policy_v1, preflight_retired_projection_policy_v1,
};
use quanta_index_contract::native_cutover_evidence_v1::{
    NativeCutoverControlTerminalV1, NativeCutoverEvidenceLegacyHistoryV1,
    NativeCutoverInstalledHistoryV1,
};
use quanta_index_core::{
    RequestBudgetV1,
    index::{
        IndexError, IndexInstanceId, MemoryLease, MemoryLifetime, ObjectReadIoPort, ObjectRef,
        RegisteredObject, WorkBudget, effort::ReservationGuard,
    },
};
use quanta_index_kernel::{AdapterRegistry, verify_native_boot_inputs};
use quanta_index_search_plane::native_history::NativeHistoryBootSourceV1;
use quanta_index_searchd::{
    app::{runtime::StateRootLease, state_root_quota::restrict_stock_sqlite_writes},
    cli::{NativeBootIdentityV1, NativeCommandModeV1, NativeStateCommandV1},
};
use quanta_index_storage::FileObjectReader;
use sha2::{Digest as _, Sha256};

use super::ValidatedConfig;
use crate::deployment_selection::{
    DeploymentSelectionErrorV1, DeploymentSelectionPublishedV1, LockedDeploymentSelectionV1,
};
use crate::{
    native::{
        NativeBootAuthority, prepare_native_boot_authority, prepare_native_recovery_boot_authority,
        verify_existing_native_format,
    },
    native_object_read_io::NativeObjectReadIo,
    native_resources::{NativeResourceClass, NativeResourceLedger},
};

/// Reopen only the policy object already authenticated by selected BOOT.
/// Recheck its body before transferring it to the listener's request gate.
pub(super) fn read_verified_retirement_policy_v2(
    authority: &NativeBootAuthority,
    policy: RetiredProjectionPolicyRefV1,
    budget: &mut WorkBudget,
) -> Result<(
    Vec<quanta_index_contract::index::ProjectionId>,
    Vec<IndexInstanceId>,
    MemoryLease,
)> {
    let root = authority.lease.state_root_identity_v1();
    let object_root = root.join("native-objects");
    let io = Arc::new(NativeObjectReadIo::new(Arc::clone(&authority.physical)));
    let lock = io.open(&object_root.join(".object-namespace.lease"), budget)?;
    let reader = FileObjectReader::open_existing(&object_root, lock, io, budget)?;
    let stored = reader.get(policy.object, budget)?;
    if !stored.registration.children.is_empty()
        || stored.payload.len()
            > quanta_index_contract::index::MAX_RETIRED_PROJECTION_POLICY_BYTES_V1
        || preflight_retired_projection_policy_v1(&stored.payload)
            .map_err(|_| IndexError::DigestConflict)?
            != policy.identity_count as usize
        || quanta_index_core::index::Digest(Sha256::digest(&stored.payload).into()) != policy.sha256
    {
        return Err(IndexError::DigestConflict.into());
    }
    let count = policy.identity_count as usize;
    let retained_bytes = count
        .checked_mul(
            std::mem::size_of::<IndexInstanceId>()
                + std::mem::size_of::<quanta_index_contract::index::ProjectionId>(),
        )
        .ok_or(IndexError::ResourceLimited)?;
    let grant_bytes = u64::try_from(retained_bytes)?
        .checked_mul(2)
        .and_then(|bytes| bytes.checked_add(128))
        .ok_or(IndexError::ResourceLimited)?;
    let retained = budget
        .reserve_memory(grant_bytes, MemoryLifetime::Retained)?
        .ok_or(IndexError::ResourceLimited)?;
    let mut scratch = Vec::new();
    scratch
        .try_reserve_exact(count)
        .map_err(|_| IndexError::ResourceLimited)?;
    scratch.resize(count, IndexInstanceId([0; 16]));
    let view = decode_retired_projection_policy_v1(&stored.payload, &mut scratch, &mut || {
        budget.checkpoint()
    })
    .map_err(|error| match error {
        RetiredProjectionPolicyErrorV1::Admission(error) => error,
        _ => IndexError::DigestConflict,
    })?;
    let mut projections = Vec::new();
    projections
        .try_reserve_exact(count)
        .map_err(|_| IndexError::ResourceLimited)?;
    let actual_bytes = scratch
        .capacity()
        .checked_mul(std::mem::size_of::<IndexInstanceId>())
        .and_then(|bytes| {
            projections
                .capacity()
                .checked_mul(std::mem::size_of::<
                    quanta_index_contract::index::ProjectionId,
                >())
                .and_then(|other| bytes.checked_add(other))
        })
        .ok_or(IndexError::ResourceLimited)?;
    if u64::try_from(actual_bytes)? > grant_bytes {
        return Err(IndexError::ResourceLimited.into());
    }
    for index in 0..count {
        budget.checkpoint()?;
        projections.push(
            view.identity_v1(index)
                .ok_or(IndexError::DigestConflict)?
                .projection,
        );
    }
    Ok((projections, scratch, retained))
}

fn identity(nonce: [u8; 32], manifest: &NativeBootManifest) -> Result<NativeBootIdentityV1> {
    Ok(NativeBootIdentityV1 {
        root_nonce: nonce,
        manifest_operation: manifest.operation.key,
        manifest_object: manifest.operation.request,
        source_cut_digest: manifest.source_cut_digest()?,
        protected_source_routes: manifest.protected_source_routes.map(|routes| routes.object),
        retired_projection_policy: manifest.retired_projection_policy,
    })
}

/// Borrowed Q expectations from the already joined Original producer DATA.
/// This is neither a producer permit nor an independently usable root owner.
struct RecoverySourceInputs<'a> {
    target: &'a quanta_index_contract::native_cutover_evidence_v1::NativeCutoverEvidenceTargetV1,
    // Selected original FULL scope, copied only from the canonical Source join.
    baseline_candidate_root_nonce: Option<quanta_index_contract::index::Digest>,
    request: &'a quanta_index_core::index::UpdateRequest,
    // Exact current Native reservation, independently borrowed from Source.
    // These fields must not silently alias the historical FULL accessor.
    current_target: &'a quanta_index_contract::native_cutover_evidence_v1::NativeCutoverEvidenceTargetV1,
    current_request: &'a quanta_index_core::index::UpdateRequest,
    legacy_publication: Option<&'a quanta_index_contract::native_cutover_evidence_v1::NativeCutoverEvidenceLegacyPublicationV1>,
    joined_source: Option<&'a quanta_index_contract::native_cutover_source_join_v1::NativeCutoverJoinedSourceFactsV1<'a>>,
    ast_work: Option<RecoveryAstInputs<'a>>,
}

/// Only the fields used by Q, borrowed from the already joined AST record.
/// This private projection cannot issue Source or publication authority.
struct RecoveryAstInputs<'a> {
    operation: quanta_index_core::index::OperationKey,
    publication: quanta_index_core::index::ViewRef,
    source_view: quanta_index_core::index::ViewRef,
    source_cut: quanta_index_core::index::SourceCut,
    request: &'a quanta_index_core::index::UpdateRequest,
}

fn joined_ast_inputs(
    fact: Option<
        &quanta_index_contract::native_cutover_evidence_v1::NativeCutoverEvidenceSourceFactV1,
    >,
) -> Result<Option<RecoveryAstInputs<'_>>> {
    use quanta_index_contract::native_cutover_evidence_v1::NativeCutoverEvidenceSourceFactV1 as Fact;
    match fact {
        None => Ok(None),
        Some(Fact::AstWork {
            ast_operation: Some(operation),
            published_view: Some(publication),
            source_view,
            source_cut,
            request: Some(request),
            ..
        }) => Ok(Some(RecoveryAstInputs {
            operation: *operation,
            publication: *publication,
            source_view: *source_view,
            source_cut: *source_cut,
            request,
        })),
        Some(_) => Err(IndexError::SnapshotUnavailable.into()),
    }
}

struct RecoveryCapture<'a, 'facts> {
    source: &'a RecoverySourceInputs<'facts>,
    full: &'a quanta_index_catalog::NativeBootPublishedOperation,
}

#[derive(Clone, Copy)]
struct LegacyHistoryRecoveryV1<'a> {
    legacy: &'a legacy_read_factory::LegacyReadAuthorityV1,
    producer: quanta_index_catalog::LegacyHistoryProducerScopeV1<'a>,
}

/// Authenticate a Legacy carrier and report whether it proves the signed ACK.
/// A fresh Native generation has no Legacy proof to lend to the census.
fn verify_legacy_history_boot_source_v1(
    cut: &quanta_index_contract::index::HistorySourceCutV1,
    input: &NativeHistoryBootSourceV1<'_>,
    required: Option<&NativeCutoverEvidenceLegacyHistoryV1>,
    verify: &mut LegacyHistorySourceVerifier<'_>,
    budget: &mut WorkBudget,
) -> Result<Option<bool>, IndexError> {
    let required = required.filter(|expected| expected.generation == cut.generation);
    match input {
        NativeHistoryBootSourceV1::Replay(input) => {
            verify(cut, LegacyHistorySourceProofV1::Replay(input), budget)?;
            if let Some(expected) = required {
                for original in &input.publications {
                    budget.checkpoint()?;
                    if original.ack.durable_sequence == expected.durable_sequence
                        && original.ack.batch_digest == expected.batch_digest
                    {
                        return Ok(Some(true));
                    }
                }
            }
            Ok(Some(false))
        }
        NativeHistoryBootSourceV1::Snapshot(checkpoint) => {
            verify(
                cut,
                LegacyHistorySourceProofV1::Snapshot {
                    checkpoint,
                    required,
                },
                budget,
            )?;
            Ok(Some(required.is_some()))
        }
        NativeHistoryBootSourceV1::NativeInitial(_) => Ok(None),
        NativeHistoryBootSourceV1::NativeRestore(_) => Err(IndexError::DigestConflict),
    }
}

pub(crate) struct FundedInstalledHistoryV1 {
    pub(crate) value: NativeCutoverInstalledHistoryV1,
    pub(crate) _memory: Option<MemoryLease>,
}

pub(super) struct FundedNativeRestoreInputV1 {
    pub(super) value: quanta_index_contract::index::NativeHistoryRestoreInputV1,
    pub(super) source_input: ObjectRef,
    pub(super) _memory: Option<MemoryLease>,
}

pub(crate) struct RestoreForwardHistoryV1<'a> {
    pub(crate) retained_terminal: Option<&'a NativeCutoverControlTerminalV1>,
    pub(crate) selected: &'a mut Option<FundedInstalledHistoryV1>,
}

impl RestoreForwardHistoryV1<'_> {
    fn matches_retained_v1(&self, selected: Option<&NativeCutoverInstalledHistoryV1>) -> bool {
        use NativeCutoverControlTerminalV1 as Terminal;
        match self.retained_terminal {
            Some(
                terminal @ (Terminal::Applied { .. }
                | Terminal::Reconciled { .. }
                | Terminal::AppliedHistory { .. }
                | Terminal::ReconciledHistory { .. }),
            ) => terminal.installed_history_v1() == selected,
            _ => true,
        }
    }
}

/// Keep the saved Native selection, physical root lease and Catalog snapshot
/// alive while an installed producer borrows its immutable History inventory.
pub(crate) fn with_selected_native_history_v1<T>(
    selection: &crate::deployment_selection::DeploymentSelectionDocumentV1,
    budget: &mut WorkBudget,
    read: impl FnOnce(&restore_forward::HeldPreviousNativeV1<'_>, &mut WorkBudget) -> Result<T>,
) -> Result<T> {
    let held =
        restore_forward::HeldPreviousNativeV1::acquire_retained_source_v1(selection, None, budget)?;
    let result = read(&held, budget)?;
    held.require_current_and_retired_v1(budget)?;
    Ok(result)
}

enum ProtectedRouteCheckV1<'a> {
    Retained(Option<&'a source_body_recovery_v1::ReconstructedOldSourceV1<'a>>),
    Current,
    CandidateResume,
}

fn authenticate(
    authority: &NativeBootAuthority,
    snapshot: &quanta_index_catalog::NativeBootCatalogSnapshot,
    manifest: &NativeBootManifest,
    registry: &AdapterRegistry,
    maximum: u64,
    recovery: Option<&RecoveryCapture<'_, '_>>,
    require_current_routes: bool,
    candidate_profile: bool,
    budget: &mut WorkBudget,
) -> Result<()> {
    authenticate_with_legacy_history_v1(
        authority,
        snapshot,
        manifest,
        registry,
        maximum,
        recovery,
        None,
        None,
        if require_current_routes {
            ProtectedRouteCheckV1::Current
        } else {
            ProtectedRouteCheckV1::Retained(None)
        },
        candidate_profile,
        None,
        budget,
    )
    .map(|_| ())
}

fn authenticate_retained_source_v20<'a>(
    authority: &NativeBootAuthority,
    snapshot: &quanta_index_catalog::NativeBootCatalogSnapshot,
    manifest: &NativeBootManifest,
    registry: &AdapterRegistry,
    maximum: u64,
    text: quanta_index_kernel::RetainedSourceTextPolicyV20,
    reconstruction: Option<&'a source_body_recovery_v1::ReconstructedOldSourceV1<'a>>,
    budget: &mut WorkBudget,
) -> Result<()> {
    authenticate_with_legacy_history_v1(
        authority,
        snapshot,
        manifest,
        registry,
        maximum,
        None,
        None,
        None,
        ProtectedRouteCheckV1::Retained(reconstruction),
        false,
        Some(text),
        budget,
    )
    .map(|_| ())
}

fn authenticate_with_legacy_history_v1(
    authority: &NativeBootAuthority,
    snapshot: &quanta_index_catalog::NativeBootCatalogSnapshot,
    manifest: &NativeBootManifest,
    registry: &AdapterRegistry,
    maximum: u64,
    recovery: Option<&RecoveryCapture<'_, '_>>,
    legacy_history: Option<LegacyHistoryRecoveryV1<'_>>,
    native_history: Option<&[FundedNativeRestoreInputV1]>,
    route_check: ProtectedRouteCheckV1<'_>,
    candidate_profile: bool,
    retained_text: Option<quanta_index_kernel::RetainedSourceTextPolicyV20>,
    budget: &mut WorkBudget,
) -> Result<Option<FundedInstalledHistoryV1>> {
    let root = authority.lease.state_root_identity_v1();
    if let Some(capture) = recovery {
        budget.charge(quanta_index_core::index::WorkUsage {
            bytes: 64,
            ..Default::default()
        })?;
        let expected = capture
            .source
            .baseline_candidate_root_nonce
            .ok_or(IndexError::SnapshotUnavailable)?;
        // Operation/SourceCut/object equality cannot identify an incarnation.
        // This stamp was read under the actual held Q lease and transaction.
        if expected.0 != snapshot.root_nonce {
            return Err(IndexError::DigestConflict.into());
        }
    }
    let object_root = root.join("native-objects");
    let io = Arc::new(NativeObjectReadIo::new(Arc::clone(&authority.physical)));
    let lock = io.open(&object_root.join(".object-namespace.lease"), budget)?;
    let reader = FileObjectReader::open_existing(&object_root, lock, io, budget)?;
    if snapshot.namespace != Some(reader.namespace_binding()?) {
        return Err(IndexError::DigestConflict.into());
    }
    // Every pending reference comes from one extant immutable edge. The explicit
    // whole-root entry ceiling also bounds this separately admitted frontier.
    let maximum = u32::try_from(maximum).map_err(|_error| IndexError::ResourceLimited)?;
    let [request, profile] = match &route_check {
        ProtectedRouteCheckV1::Retained(Some(source)) => {
            source_body_recovery_v1::verify_closure_v1(
                authority,
                snapshot.root_nonce,
                &reader,
                manifest,
                source,
                maximum,
                budget,
            )?
        }
        _ => {
            let mut roots = [manifest.operation.request; 7];
            let mut count = 0usize;
            for root in manifest.all_protected_roots() {
                *roots.get_mut(count).ok_or(IndexError::ResourceLimited)? = root;
                count = count.checked_add(1).ok_or(IndexError::ResourceLimited)?;
            }
            reader.verify_closure_with_selected_roots(
                roots.get(..count).ok_or(IndexError::ResourceLimited)?,
                [manifest.operation.request, manifest.publication.profile],
                maximum,
                budget,
            )?
        }
    };
    if let Some(policy) = manifest.retired_projection_policy {
        let stored = reader.get(policy.object, budget)?;
        if !stored.registration.children.is_empty() {
            return Err(IndexError::DigestConflict.into());
        }
        let count = preflight_retired_projection_policy_v1(&stored.payload)
            .map_err(|_| IndexError::DigestConflict)?;
        let scratch_bytes = count
            .checked_mul(std::mem::size_of::<IndexInstanceId>())
            .and_then(|bytes| u64::try_from(bytes).ok())
            .ok_or(IndexError::ResourceLimited)?;
        let _scratch_lease = budget
            .reserve_memory(scratch_bytes.max(1), MemoryLifetime::Temporary)?
            .ok_or(IndexError::ResourceLimited)?;
        let mut scratch = vec![IndexInstanceId([0; 16]); count];
        let view = decode_retired_projection_policy_v1(&stored.payload, &mut scratch, &mut || {
            budget.checkpoint()
        })
        .map_err(|error| match error {
            RetiredProjectionPolicyErrorV1::Admission(error) => error,
            _ => IndexError::DigestConflict,
        })?;
        if view.len_v1() != policy.identity_count as usize
            || quanta_index_core::index::Digest(Sha256::digest(&stored.payload).into())
                != policy.sha256
            || view.header_v1().candidate_root_nonce.0 != snapshot.root_nonce
            || view.header_v1().candidate_profile_ref != manifest.publication.profile
        {
            return Err(IndexError::DigestConflict.into());
        }
        retired_policy_profile_v1::reject_candidate_profile_overlap_v1(
            &view,
            &scratch,
            &profile.payload,
            budget,
        )?;
    }
    if let Some(route) = manifest.protected_source_routes
        && !matches!(route_check, ProtectedRouteCheckV1::Retained(Some(_)))
    {
        let stored = reader.get(route.object, budget)?;
        quanta_index_core::index::with_native_protected_source_routes_v1(
            route.object,
            Some(route.count),
            stored,
            budget,
            |routes, budget| {
                match route_check {
                ProtectedRouteCheckV1::Retained(None) => {
                    quanta_index_catalog::verify_native_protected_source_routes_v1(
                        root,
                        authority.io.as_ref(),
                        manifest,
                        routes,
                        budget,
                    )
                }
                ProtectedRouteCheckV1::Current => {
                    quanta_index_catalog::verify_native_protected_source_routes_if_current_v1(
                        root,
                        authority.io.as_ref(),
                        manifest,
                        routes,
                        budget,
                    )
                }
                ProtectedRouteCheckV1::CandidateResume => {
                    quanta_index_catalog::verify_native_protected_source_routes_for_candidate_resume_v1(
                        root,
                        authority.io.as_ref(),
                        manifest,
                        routes,
                        budget,
                    )
                }
                ProtectedRouteCheckV1::Retained(Some(_)) => Err(IndexError::DigestConflict),
            }
            },
        )?;
    }
    let _historical_text = if candidate_profile && let Some(text) = retained_text {
        quanta_index_kernel::verify_native_boot_live_text_inputs_v20(
            &manifest.operation,
            &manifest.publication,
            &request,
            &profile,
            registry,
            text,
            budget,
        )?
    } else if candidate_profile {
        quanta_index_kernel::verify_native_boot_candidate_inputs(
            &manifest.operation,
            &manifest.publication,
            &request,
            &profile,
            registry,
            budget,
        )?;
        None
    } else if let Some(text) = retained_text {
        quanta_index_kernel::verify_native_boot_retained_source_inputs_v20(
            &manifest.operation,
            &manifest.publication,
            &request,
            &profile,
            registry,
            text,
            budget,
        )?
    } else {
        verify_native_boot_inputs(
            &manifest.operation,
            &manifest.publication,
            &request,
            &profile,
            registry,
            budget,
        )?;
        None
    };
    if let Some(text) = retained_text {
        quanta_index_catalog::visit_native_boot_scope_current_view_v1(
            root,
            authority.io.as_ref(),
            manifest,
            manifest.publication.identity.workspace,
            budget,
            |current, budget| {
                let current = current.ok_or(IndexError::SnapshotUnavailable)?;
                let current_profile = reader.get(current.profile, budget)?;
                let Some((instance, actual_policy)) =
                    quanta_index_kernel::verify_native_boot_current_text_profile_v20(
                        current,
                        &current_profile,
                        registry,
                        text,
                        candidate_profile,
                        budget,
                    )?
                else {
                    return Ok(());
                };
                let reference = reader
                    .lookup_map_object(
                        current.members,
                        &quanta_index_core::index::member_map_key(instance),
                        budget,
                    )?
                    .ok_or(IndexError::SnapshotUnavailable)?;
                let stored = reader.get(reference, budget)?;
                let member =
                    quanta_index_core::index::decode_member_binding(&stored.payload, budget)?;
                let context = current.source.input_context_digest().map_err(|error| {
                    IndexError::InvalidInput(format!("source context encoding: {error}"))
                })?;
                if stored.registration.reference != reference
                    || member.instance != instance
                    || member.format != text.descriptor.format
                    || member.input.schema != text.descriptor.schema
                    || member.input.policy != actual_policy
                    || member.input.root != current.source.owners
                    || member.input.context != context
                    || !stored.registration.children.iter().copied().eq([
                        Some(member.artifact),
                        member.input.root.0,
                    ]
                    .into_iter()
                    .flatten())
                {
                    return Err(IndexError::DigestConflict);
                }
                Ok(())
            },
        )?;
    }
    verify_selected_native_initial_history_v1(
        authority, &reader, manifest, &request, &profile, budget,
    )?;
    let installed_history = if let Some(capture) = recovery {
        authenticate_recovery_capture(
            authority,
            &reader,
            manifest,
            &request,
            &profile,
            capture,
            legacy_history,
            native_history,
            maximum,
            budget,
        )?
    } else {
        None
    };
    drop(profile);
    drop(request);
    drop(reader);
    authority.physical.sweep_retired()?;
    authority.lease.require_state_root_v1(root)?;
    budget.checkpoint()?;
    Ok(installed_history)
}

fn verify_selected_native_initial_history_v1(
    authority: &NativeBootAuthority,
    reader: &FileObjectReader,
    selected: &NativeBootManifest,
    request: &quanta_index_core::index::StoredObject,
    profile: &quanta_index_core::index::StoredObject,
    budget: &mut WorkBudget,
) -> Result<()> {
    quanta_index_kernel::with_decoded_update_request_v1(
        &request.payload,
        budget,
        |decoded, budget| {
            let transition = match &decoded.kind {
                quanta_index_core::index::UpdateKind::SourceHistoryBootstrap(pair) => &pair.history,
                quanta_index_core::index::UpdateKind::HistoryAdvance(history)
                    if history.expected.is_none() =>
                {
                    history
                }
                _ => return Ok(()),
            };
            let source = reader.get(transition.input, budget)?;
            quanta_index_search_plane::native_history::with_native_history_boot_source_v1(
                transition.input,
                &source,
                budget,
                |input, budget| {
                    use quanta_index_search_plane::native_history::NativeHistoryBootSourceV1;
                    let NativeHistoryBootSourceV1::NativeInitial(input) = input else {
                        // Existing Legacy replay, checkpoint, and Native restore
                        // sources retain their established BOOT proof routes.
                        return Ok(());
                    };
                    quanta_index_kernel::with_native_boot_source_history_initial_v1(
                        &selected.operation,
                        &selected.publication,
                        request,
                        profile,
                        budget,
                        |history, budget| {
                            if history != transition {
                                return Err(IndexError::DigestConflict);
                            }
                            let custody =
                                quanta_index_catalog::verify_native_boot_history_member_view_v1(
                                    authority.lease.state_root_identity_v1(),
                                    authority.io.as_ref(),
                                    &selected.publication,
                                    budget,
                                )?;
                            verify_native_initial_history_member_v1(
                                reader,
                                selected.operation.key,
                                selected.publication.identity.sequence,
                                custody.members,
                                custody.identity != selected.publication.identity,
                                history,
                                &source.registration,
                                *input,
                                budget,
                            )?;
                            Ok(())
                        },
                    )?
                    .ok_or(IndexError::DigestConflict)
                },
            )
        },
    )??;
    Ok(())
}

// The final BOOT map can retain a historical History partition even when the
// original query view has retired. Its cut, Original and publication sequence
// must still match the immutable operation that first created that partition.
fn verify_native_initial_history_member_v1(
    reader: &FileObjectReader,
    operation: quanta_index_core::index::OperationKey,
    sequence: u64,
    members: quanta_index_core::index::MapRoot,
    retired: bool,
    history: &quanta_index_core::index::HistoryTransition,
    source: &RegisteredObject,
    input: quanta_index_contract::index::NativeHistoryInitialInputV1,
    budget: &mut WorkBudget,
) -> Result<(), IndexError> {
    let member = read_history_member_v1(reader, members, history.instance, budget)?;
    let artifact = reader.get(member.artifact, budget)?;
    use quanta_index_search_plane::native_history::{
        verify_native_history_initial_boot_member_v1,
        verify_retained_native_initial_history_boot_member_v1,
    };
    let get = |reference, budget: &mut WorkBudget| reader.get(reference, budget);
    let prepared = if retired {
        verify_retained_native_initial_history_boot_member_v1(
            &member,
            &artifact,
            &history.next,
            source,
            input,
            operation,
            sequence,
            get,
            budget,
        )
    } else {
        verify_native_history_initial_boot_member_v1(
            &member,
            &artifact,
            &history.next,
            source,
            input,
            operation,
            sequence,
            get,
            budget,
        )
    }?;
    let _verified_root = prepared.verify_boot_rows_v1(
        |reference, budget| reader.get(reference, budget),
        |root, after, limit, budget| reader.scan_map(root, after, limit, budget),
        budget,
    )?;
    Ok(())
}

/// Borrow only metadata actually present in this Catalog observation.
/// Same-key initial FULL is deduplication, never a historical/current alias.
fn current_native_publication_v1<'a>(
    selected: &'a NativeBootManifest,
    capture: &'a RecoveryCapture<'_, '_>,
) -> Result<(
    &'a quanta_index_core::index::ImmutableOperation,
    &'a quanta_index_core::index::CatalogView,
)> {
    let key = capture.source.current_target.operation;
    if let Some(actual) = capture.full.published_for(key) {
        return Ok(actual);
    }
    if selected.operation.key == key {
        return Ok((&selected.operation, &selected.publication));
    }
    // An AST selection cannot stand in for the independently keyed current
    // Native publication. That row must be retained by this same snapshot.
    Err(IndexError::SnapshotUnavailable.into())
}

// Predecessor lookup resolves a durable Published row under the caller's
// state-root lease. Sequence zero has deterministic Kernel genesis.
fn verify_recovery_source_publication_v1(
    reader: &FileObjectReader,
    target: &quanta_index_contract::native_cutover_evidence_v1::NativeCutoverEvidenceTargetV1,
    request: &quanta_index_core::index::UpdateRequest,
    operation: &quanta_index_core::index::ImmutableOperation,
    publication: &quanta_index_core::index::CatalogView,
    identified_request: ObjectRef,
    budget: &mut WorkBudget,
    read_prior: impl FnOnce(
        quanta_index_core::index::ViewRef,
        &mut WorkBudget,
    ) -> Result<quanta_index_core::index::CatalogView, IndexError>,
) -> Result<(), IndexError> {
    use quanta_index_core::index::UpdateKind;
    if !matches!(
        &request.kind,
        UpdateKind::SourceHistoryBootstrap(_)
            | UpdateKind::SourceHistoryAdvance(_)
            | UpdateKind::SourceHistoryResync { .. }
    ) {
        return quanta_index_kernel::verify_native_published_source_target_v1(
            target,
            request,
            operation,
            publication.identity,
            publication.profile,
            identified_request,
            budget,
        );
    }
    if target.expected_view.workspace != operation.key.workspace
        || target.expected_view.epoch != operation.key.epoch
    {
        return Err(IndexError::DigestConflict);
    }
    let prior = if target.expected_view.sequence == 0 {
        quanta_index_kernel::native_boot_source_genesis_v1(
            target.expected_view,
            budget,
            |payload, children, budget| reader.identify(payload, children, budget),
        )?
    } else {
        read_prior(target.expected_view, budget)?
    };
    quanta_index_kernel::verify_native_published_source_history_target_v1(
        target,
        request,
        operation,
        publication,
        &prior,
        identified_request,
        budget,
    )
}

fn authenticate_recovery_capture(
    authority: &NativeBootAuthority,
    reader: &FileObjectReader,
    selected: &NativeBootManifest,
    selected_request: &quanta_index_core::index::StoredObject,
    selected_profile: &quanta_index_core::index::StoredObject,
    capture: &RecoveryCapture<'_, '_>,
    legacy_history: Option<LegacyHistoryRecoveryV1<'_>>,
    native_history: Option<&[FundedNativeRestoreInputV1]>,
    maximum: u32,
    budget: &mut WorkBudget,
) -> Result<Option<FundedInstalledHistoryV1>> {
    let full_request = capture.source.request;
    // Bind SourceCut and profile to the actual historical FULL row, rather
    // than substituting fields from the selected derived publication.
    let full_publication = capture.full.publication_metadata();
    if full_publication.identity != capture.full.publication()
        || capture.source.target.source_mode
            != quanta_index_core::index::SourceOperationMode::Advance
        || capture.source.target.event_predecessor != 0
        || capture.source.target.event_sequence != 1
    {
        return Err(IndexError::DigestConflict.into());
    }
    let identified = quanta_index_kernel::identify_update_request_with(
        full_request,
        budget,
        |payload, children, budget| reader.identify(payload, children, budget),
    )?;
    let read_prior = |view, budget: &mut WorkBudget| {
        quanta_index_catalog::verify_native_published_view_v1(
            authority.lease.state_root_identity_v1(),
            authority.io.as_ref(),
            view,
            budget,
        )
    };
    verify_recovery_source_publication_v1(
        reader,
        capture.source.target,
        full_request,
        capture.full.operation(),
        full_publication,
        identified,
        budget,
        read_prior,
    )?;
    if let Some(history) = full_request.kind.source_history_bootstrap_v1()
        && selected.operation.key != capture.full.operation().key
    {
        let replacement;
        let custody = if let Some(retained) = capture.full.retained_publication_v1() {
            retained
        } else {
            replacement = quanta_index_catalog::verify_native_boot_history_member_view_v1(
                authority.lease.state_root_identity_v1(),
                authority.io.as_ref(),
                full_publication,
                budget,
            )?;
            &replacement
        };
        let source = reader.get(history.input, budget)?;
        quanta_index_search_plane::native_history::with_native_history_boot_source_v1(
            history.input,
            &source,
            budget,
            |input, budget| {
                use quanta_index_search_plane::native_history::NativeHistoryBootSourceV1;
                let NativeHistoryBootSourceV1::NativeInitial(input) = input else {
                    return Err(IndexError::DigestConflict);
                };
                verify_native_initial_history_member_v1(
                    reader,
                    capture.full.operation().key,
                    full_publication.identity.sequence,
                    custody.members,
                    custody.identity != full_publication.identity,
                    history,
                    &source.registration,
                    *input,
                    budget,
                )
            },
        )?;
    }
    let (current_operation, current_publication) =
        current_native_publication_v1(selected, capture)?;
    let current_request = capture.source.current_request;
    let current_identified = if current_request == full_request {
        identified
    } else {
        quanta_index_kernel::identify_update_request_with(
            current_request,
            budget,
            |payload, children, budget| reader.identify(payload, children, budget),
        )?
    };
    if capture.source.current_target != capture.source.target || current_request != full_request {
        verify_recovery_source_publication_v1(
            reader,
            capture.source.current_target,
            current_request,
            current_operation,
            current_publication,
            current_identified,
            budget,
            read_prior,
        )?;
    } else if current_operation != capture.full.operation()
        || current_publication != full_publication
    {
        return Err(IndexError::DigestConflict.into());
    }
    let has_history =
        legacy_history.is_some() || native_history.is_some_and(|expected| !expected.is_empty());
    if selected.publication.source != current_publication.source
        || (!has_history && selected.publication.profile != current_publication.profile)
    {
        return Err(IndexError::DigestConflict.into());
    }
    let history_prior = if let Some(ast) = capture.source.ast_work.as_ref() {
        let ast_request = ast.request;
        let (operation, publication) = if has_history {
            capture
                .full
                .published_for(ast.operation)
                .or_else(|| {
                    capture
                        .full
                        .snapshot()
                        .history_predecessors()
                        .iter()
                        .find(|step| step.operation.key == ast.operation)
                        .map(|step| (&step.operation, &step.publication))
                })
                .ok_or(IndexError::SnapshotUnavailable)?
        } else {
            (&selected.operation, &selected.publication)
        };
        if operation.key != ast.operation
            || publication.identity != ast.publication
            || ast.source_view != current_publication.identity
            || ast.source_cut != current_publication.source
            || publication.profile != current_publication.profile
            || publication.source != current_publication.source
        {
            return Err(IndexError::DigestConflict.into());
        }
        let quanta_index_core::index::UpdateKind::ProjectionAdvance(transition) = &ast_request.kind
        else {
            return Err(IndexError::DigestConflict.into());
        };
        // Projection `expected` is the prior projection binding. Its source
        // fence is `target_source`, which the canonical projection admission
        // requires to equal the current published SourceCut.
        if transition.target_source != selected.publication.source {
            return Err(IndexError::DigestConflict.into());
        }
        if has_history {
            let ast_object = reader.get(operation.request, budget)?;
            quanta_index_kernel::verify_native_boot_captured_request_v1(
                ast_request,
                operation,
                &ast_object,
                budget,
            )?;
        } else {
            quanta_index_kernel::verify_native_boot_captured_request_v1(
                ast_request,
                operation,
                selected_request,
                budget,
            )?;
        }
        publication
    } else {
        if !has_history {
            if selected.operation != *current_operation
                || selected.publication.identity != current_publication.identity
            {
                return Err(IndexError::DigestConflict.into());
            }
            quanta_index_kernel::verify_native_boot_captured_request_v1(
                current_request,
                &selected.operation,
                selected_request,
                budget,
            )?;
        }
        current_publication
    };
    let mut installed_history = None;
    if let Some(LegacyHistoryRecoveryV1 { legacy, producer }) = legacy_history {
        let publication = capture
            .source
            .legacy_publication
            .ok_or(MissingLegacyPublicationInputV1)?;
        let expected = &publication.activation.active.generation.lexical;
        let required = publication.history.as_ref();
        let mut found_required = required.is_none();
        let predecessors = capture.full.snapshot().history_predecessors();
        quanta_index_catalog::verify_legacy_history_source_inventory_v1(
            legacy.root(),
            legacy.catalog(),
            &expected.repo_id,
            producer,
            budget,
            |budget, verify| {
                let mut prior = history_prior;
                for step in predecessors.iter().chain(std::iter::once(selected)) {
                    let prior_profile = reader.get(prior.profile, budget)?;
                    let intermediate = if step.operation.key != selected.operation.key {
                        Some((
                            reader.get(step.operation.request, budget)?,
                            reader.get(step.publication.profile, budget)?,
                        ))
                    } else {
                        None
                    };
                    let (request, profile) = intermediate.as_ref().map_or(
                        (selected_request, selected_profile),
                        |(request, profile)| (request, profile),
                    );
                    quanta_index_kernel::with_native_boot_history_full_v1(
                        prior,
                        &step.operation,
                        &step.publication,
                        request,
                        &prior_profile,
                        profile,
                        budget,
                        |transition, budget| {
                            let stored = reader.get(transition.input, budget)?;
                            let prepared = quanta_index_search_plane::native_history::with_native_history_boot_source_v1(
                                transition.input,
                                &stored,
                                budget,
                                |input, budget| {
                                    found_required |= verify_legacy_history_boot_source_v1(
                                        &transition.next, &input, required, verify, budget,
                                    )?.ok_or(IndexError::DigestConflict)?;
                                    // Older FULLs must remain in the final member map even
                                    // when their original query views have retired.
                                    verify_installed_history_member_v1(
                                        reader,
                                        &selected.publication,
                                        transition,
                                        &stored.registration,
                                        &input,
                                        budget,
                                    )
                                },
                            )?;
                            drop(stored);
                            let member = prepared.verify_boot_rows_v1(
                                |reference, budget| reader.get(reference, budget),
                                |root, after, limit, budget| {
                                    reader.scan_map(root, after, limit, budget)
                                },
                                budget,
                            )?;
                            if step.operation.key == selected.operation.key {
                                installed_history = Some(fund_installed_history_v1(
                                    &step.operation,
                                    &selected.publication,
                                    transition,
                                    member,
                                    budget,
                                )?);
                            }
                            Ok(())
                        },
                    )?;
                    prior = &step.publication;
                }
                if !found_required {
                    return Err(IndexError::DigestConflict);
                }
                Ok(())
            },
        )?;
        let members = selected
            .publication
            .members
            .0
            .ok_or(IndexError::SnapshotUnavailable)?;
        reader.verify_closure(&[members], maximum, budget)?;
        if installed_history.is_none() {
            return Err(IndexError::SnapshotUnavailable.into());
        }
    }
    if let Some(expected) = native_history {
        use quanta_index_search_plane::native_history::NativeHistoryBootSourceV1;
        if !expected.is_empty() {
            let seen_bytes =
                u64::try_from(expected.len()).map_err(|_| IndexError::ResourceLimited)?;
            let _seen_memory = budget
                .reserve_memory(
                    seen_bytes,
                    quanta_index_core::index::MemoryLifetime::Temporary,
                )?
                .ok_or(IndexError::ResourceLimited)?;
            let mut seen = Vec::new();
            seen.try_reserve_exact(expected.len())
                .map_err(|_| IndexError::ResourceLimited)?;
            seen.resize(expected.len(), false);
            let mut prior = history_prior;
            for step in capture
                .full
                .snapshot()
                .history_predecessors()
                .iter()
                .chain(std::iter::once(selected))
                .filter(|step| step.publication.identity.sequence > history_prior.identity.sequence)
            {
                let prior_profile = reader.get(prior.profile, budget)?;
                let intermediate = if step.operation.key != selected.operation.key {
                    Some((
                        reader.get(step.operation.request, budget)?,
                        reader.get(step.publication.profile, budget)?,
                    ))
                } else {
                    None
                };
                let (request, profile) = intermediate.as_ref().map_or(
                    (selected_request, selected_profile),
                    |(request, profile)| (request, profile),
                );
                quanta_index_kernel::with_native_boot_history_full_v1(
                    prior,
                    &step.operation,
                    &step.publication,
                    request,
                    &prior_profile,
                    profile,
                    budget,
                    |transition, budget| {
                        let index = expected
                            .binary_search_by(|old| {
                                old.value
                                    .cut
                                    .generation
                                    .repo_id
                                    .cmp(&transition.next.generation.repo_id)
                                    .then_with(|| {
                                        old.value.cut.generation.bootstrap_order_key_v1().cmp(
                                            &transition.next.generation.bootstrap_order_key_v1(),
                                        )
                                    })
                            })
                            .map_err(|_| IndexError::DigestConflict)?;
                        let old = &expected[index];
                        if old.value.instance != transition.instance {
                            return Err(IndexError::DigestConflict);
                        }
                        if seen[index] || transition.next != old.value.cut {
                            return Err(IndexError::DigestConflict);
                        }
                        let stored = reader.get(transition.input, budget)?;
                        let prepared = quanta_index_search_plane::native_history::with_native_history_boot_source_v1(
                            transition.input,
                            &stored,
                            budget,
                            |input, budget| {
                                let NativeHistoryBootSourceV1::NativeRestore(actual) = &input else {
                                    return Err(IndexError::DigestConflict);
                                };
                                if *actual != &old.value {
                                    return Err(IndexError::DigestConflict);
                                }
                                verify_installed_history_member_v1(
                                    reader,
                                    &selected.publication,
                                    transition,
                                    &stored.registration,
                                    &input,
                                    budget,
                                )
                            },
                        )?;
                        let member = prepared.verify_boot_rows_v1(
                            |reference, budget| reader.get(reference, budget),
                            |root, after, limit, budget| {
                                reader.scan_map(root, after, limit, budget)
                            },
                            budget,
                        )?;
                        seen[index] = true;
                        if step.operation.key == selected.operation.key {
                            installed_history = Some(fund_installed_history_v1(
                                &step.operation,
                                &selected.publication,
                                transition,
                                member,
                                budget,
                            )?);
                        }
                        Ok(())
                    },
                )?;
                prior = &step.publication;
            }
            if seen.iter().any(|seen| !seen) || installed_history.is_none() {
                return Err(IndexError::DigestConflict.into());
            }
        }
        let profile_bytes = u64::try_from(selected_profile.payload.len())?
            .checked_mul(32)
            .and_then(|bytes| bytes.checked_add(4096))
            .ok_or(IndexError::ResourceLimited)?;
        let _profile_memory = budget
            .reserve_memory(
                profile_bytes,
                quanta_index_core::index::MemoryLifetime::Temporary,
            )?
            .ok_or(IndexError::ResourceLimited)?;
        let final_profile: quanta_index_core::index::IndexProfile =
            serde_json::from_slice(&selected_profile.payload)?;
        let final_history_count = final_profile
            .instances
            .iter()
            .filter(|instance| {
                instance.input_domain == quanta_index_core::index::InputDomain::History
            })
            .count();
        if final_history_count != expected.len() {
            return Err(IndexError::DigestConflict.into());
        }
        if !expected.is_empty() {
            let members = selected
                .publication
                .members
                .0
                .ok_or(IndexError::SnapshotUnavailable)?;
            reader.verify_closure(&[members], maximum, budget)?;
        }
    }
    budget.checkpoint()?;
    Ok(installed_history)
}

fn fund_installed_history_v1(
    operation: &quanta_index_core::index::ImmutableOperation,
    publication: &quanta_index_core::index::CatalogView,
    transition: &quanta_index_core::index::HistoryTransition,
    member: ObjectRef,
    budget: &mut WorkBudget,
) -> Result<FundedInstalledHistoryV1, IndexError> {
    let bytes = transition
        .next
        .generation
        .repo_id
        .as_str()
        .len()
        .checked_add(transition.next.generation.revision_id.as_str().len())
        .and_then(|size| u64::try_from(size).ok())
        .ok_or(IndexError::ResourceLimited)?;
    let memory =
        budget.reserve_memory(bytes, quanta_index_core::index::MemoryLifetime::Retained)?;
    let value = NativeCutoverInstalledHistoryV1 {
        operation: operation.key,
        view: publication.identity,
        instance: transition.instance,
        member,
        source_input: transition.input,
        cut: transition.next.clone(),
    };
    value
        .validate_v1()
        .map_err(|error| IndexError::CorruptObject(error.to_string()))?;
    Ok(FundedInstalledHistoryV1 {
        value,
        _memory: memory,
    })
}

fn verify_installed_history_member_v1(
    reader: &FileObjectReader,
    publication: &quanta_index_core::index::CatalogView,
    transition: &quanta_index_core::index::HistoryTransition,
    source: &RegisteredObject,
    input: &quanta_index_search_plane::native_history::NativeHistoryBootSourceV1<'_>,
    budget: &mut WorkBudget,
) -> Result<quanta_index_search_plane::native_history::PreparedNativeHistoryV1, IndexError> {
    let member = read_history_member_v1(reader, publication.members, transition.instance, budget)?;
    let artifact = reader.get(member.artifact, budget)?;
    quanta_index_search_plane::native_history::verify_native_history_boot_member_v1(
        &member,
        &artifact,
        &transition.next,
        source,
        input,
        |reference, budget| reader.get(reference, budget),
        budget,
    )
}

fn read_history_member_v1(
    reader: &FileObjectReader,
    members: quanta_index_core::index::MapRoot,
    instance: IndexInstanceId,
    budget: &mut WorkBudget,
) -> Result<quanta_index_core::index::MemberBinding, IndexError> {
    let key = quanta_index_core::index::member_map_key(instance);
    let reference = reader
        .lookup_map_object(members, &key, budget)?
        .ok_or(IndexError::SnapshotUnavailable)?;
    let stored = reader.get(reference, budget)?;
    let member = quanta_index_core::index::decode_member_binding(&stored.payload, budget)?;
    if member.instance != instance
        || stored.registration.reference != reference
        || !stored.registration.children.iter().copied().eq([
            Some(member.artifact),
            member.input.root.0,
        ]
        .into_iter()
        .flatten())
    {
        return Err(IndexError::DigestConflict);
    }
    Ok(member)
}

// Close failures poison the Common owner even when they were observed in a
// destructor. No receipt or listener handoff may precede this witness.
fn require_retired(authority: &NativeBootAuthority) -> Result<()> {
    authority.io.drain_retirements()?;
    authority.physical.sweep_retired()?;
    if !authority.physical.is_quiescent()? {
        return Err(IndexError::BackendViolation(
            "native boot retained unresolved physical IO custody".into(),
        )
        .into());
    }
    Ok(())
}

pub(super) fn writes_native_selection(mode: NativeCommandModeV1) -> bool {
    matches!(
        mode,
        NativeCommandModeV1::Select
            | NativeCommandModeV1::SelectCandidate {
                protected_source_routes: None,
                ..
            }
    )
}

/// Before a mutable selection, compare retained custody with what its writer can persist.
fn refuses_mutable_retained_selection_v1(
    mode: NativeCommandModeV1,
    protected_source_routes: Option<ObjectRef>,
    retired_projection_policy: Option<RetiredProjectionPolicyRefV1>,
) -> bool {
    let written_policy = match mode {
        NativeCommandModeV1::Select => None,
        NativeCommandModeV1::SelectCandidate {
            protected_source_routes: None,
            retired_projection_policy,
            ..
        } => retired_projection_policy,
        _ => return false,
    };
    protected_source_routes.is_some() || retired_projection_policy != written_policy
}

/// The original Control reservation and its one WorkBudget precede the
/// deployment lock and Q root lease; this is the only runtime ledger for the
/// complete offline transaction.
pub(super) fn with_control_budget<T>(
    command: &NativeStateCommandV1,
    config: &ValidatedConfig,
    request: RequestBudgetV1,
    callback: impl FnOnce(&mut WorkBudget, Option<MemoryLease>) -> Result<T>,
) -> Result<T> {
    match command.mode {
        NativeCommandModeV1::Select | NativeCommandModeV1::SelectCandidate { .. }
            if command.select_operation.is_none() || command.receipt_path.is_none() =>
        {
            bail!("native selection requires an operation and receipt path")
        }
        NativeCommandModeV1::SelectCandidate { .. } if command.config_digest.is_none() => {
            bail!("native candidate selection requires a pinned config digest")
        }
        NativeCommandModeV1::Verify | NativeCommandModeV1::VerifyCandidate
            if command.identity.is_none()
                || command.config_digest.is_none()
                || command.install_catalog_digest.is_none() =>
        {
            bail!("native verification requires complete identity and install digests")
        }
        NativeCommandModeV1::Serve
            if command.identity.is_none() || command.config_digest.is_none() =>
        {
            bail!("selected Native service requires complete identity and config digest")
        }
        NativeCommandModeV1::Select
        | NativeCommandModeV1::SelectCandidate { .. }
        | NativeCommandModeV1::Verify
        | NativeCommandModeV1::VerifyCandidate
        | NativeCommandModeV1::Serve => {}
        NativeCommandModeV1::ServeCandidate
        | NativeCommandModeV1::PreflightWriter
        | NativeCommandModeV1::InspectSourceScrub { .. } => {
            bail!("service or writer preflight does not enter the offline BOOT path")
        }
    }
    with_admitted_control_budget(
        config,
        request,
        writes_native_selection(command.mode),
        callback,
    )
}

/// Reuse the same Control ledger for recovery before reading its FD evidence
/// or acquiring the deployment/root locks. No second WorkBudget is created.
pub(super) fn with_admitted_control_budget<T>(
    config: &ValidatedConfig,
    request: RequestBudgetV1,
    reserve_select_cache: bool,
    callback: impl FnOnce(&mut WorkBudget, Option<MemoryLease>) -> Result<T>,
) -> Result<T> {
    if fs::symlink_metadata(&config.state_root)?
        .file_type()
        .is_symlink()
    {
        bail!("selected native state root must not be a symlink");
    }
    let ledger = NativeResourceLedger::with_maintenance(
        config.resources.execution,
        config.owned_work.is_some(),
        config.maintenance.is_some(),
    )?;
    let catalog_cache_memory =
        if reserve_select_cache {
            Some(ledger.reserve_catalog_cache(
                config.resources.catalog_writer_cache.reservation_bytes()?,
            )?)
        } else {
            None
        };
    let scheduler = ledger.scheduler(NativeResourceClass::Control);
    let control =
        ReservationGuard::try_acquire(Arc::clone(&scheduler), config.resources.execution.control)
            .ok_or_else(|| scheduler.denial())?;
    let mut budget = WorkBudget::with_request(config.limits, request);
    budget.bind_memory_scope(control.memory_scope());
    let result = callback(&mut budget, catalog_cache_memory);
    drop(control);
    result
}

/// The caller retains its deployment lock before entering this scope. The
/// actual StateRootLease, physical owner, and budget remain live through the
/// callback and any directory fsync it performs.
pub(super) fn with_boot_authority<T>(
    config: &ValidatedConfig,
    mut budget: &mut WorkBudget,
    callback: impl FnOnce(NativeBootAuthority, &mut WorkBudget) -> Result<T>,
) -> Result<T> {
    let lease = Arc::new(StateRootLease::acquire_existing(&config.state_root)?);
    #[cfg(target_os = "linux")]
    config.admit_state_root_quota(&lease, budget.request())?;
    let authority = prepare_native_boot_authority(
        lease,
        &config.socket_path,
        &config.resources,
        budget.request(),
    )?;
    verify_existing_native_format(&authority, &config.socket_path, &mut budget)?;
    callback(authority, budget)
}

/// Recovery's Native root uses the Original-funded inventory; ordinary
/// select/serve boot keeps its existing service resource path.
fn with_recovery_boot_authority<T>(
    config: &ValidatedConfig,
    budget: &mut WorkBudget,
    callback: impl FnOnce(NativeBootAuthority, &mut WorkBudget) -> Result<T>,
) -> Result<T> {
    let (lease, memory) = acquire_recovery_root_v1(&config.state_root, budget)?;
    #[cfg(target_os = "linux")]
    config.admit_state_root_quota(&lease, budget.request())?;
    let authority = prepare_native_recovery_boot_authority(
        Arc::new(lease),
        memory,
        &config.socket_path,
        &config.resources,
        budget,
    )?;
    verify_existing_native_format(&authority, &config.socket_path, budget)?;
    callback(authority, budget)
}

pub(super) fn inspect_source_scrub(
    config: &ValidatedConfig,
    after: Option<(u64, WorkspaceKey, u64, u64)>,
    limit: u32,
    request: RequestBudgetV1,
) -> Result<quanta_index_catalog::NativeSourceScrubInspectionV1> {
    with_admitted_control_budget(config, request, false, |budget, _unused_cache| {
        with_boot_authority(config, budget, |authority, budget| {
            let inspection = quanta_index_catalog::inspect_native_source_scrub_roster_page_v1(
                authority.lease.state_root_identity_v1(),
                authority.io.as_ref(),
                after,
                limit,
                budget,
            )?;
            require_retired(&authority)?;
            authority
                .lease
                .require_state_root_v1(authority.lease.state_root_identity_v1())?;
            budget.checkpoint()?;
            Ok(inspection)
        })
    })
}

pub(super) fn require_candidate_start_v1(
    authority: &NativeBootAuthority,
    config: &ValidatedConfig,
    registry: &AdapterRegistry,
    request: &RequestBudgetV1,
) -> Result<()> {
    let root = authority.lease.state_root_identity_v1();
    let directory = quanta_index_catalog::catalog_dir(root);
    let catalog = directory.join(quanta_index_catalog::CATALOG_FILE_NAME);
    match fs::symlink_metadata(&catalog) {
        Ok(_) => with_admitted_control_budget(config, request.clone(), false, |budget, _| {
            verify_existing_native_format(authority, &config.socket_path, budget)?;
            let snapshot = verify_native_boot_catalog(root, authority.io.as_ref(), budget)?;
            if let Some(selected) = snapshot.selected.as_ref() {
                // A policy-only V2 BOOT is the map-only predecessor case: it
                // has no candidate Source route to protect, but is still a
                // resumable candidate after physical policy authentication.
                if selected.protected_source_routes.is_none()
                    && selected.retired_projection_policy.is_none()
                {
                    return Err(IndexError::Conflict.into());
                }
                let _installed_history = authenticate_with_legacy_history_v1(
                    authority,
                    &snapshot,
                    selected,
                    registry,
                    config.resources.physical.inventory.max_entries,
                    None,
                    None,
                    None,
                    ProtectedRouteCheckV1::CandidateResume,
                    true,
                    None,
                    budget,
                )?;
                let after = verify_native_boot_catalog(root, authority.io.as_ref(), budget)?;
                if after.root_nonce != snapshot.root_nonce
                    || after.selected.as_ref() != Some(selected)
                {
                    return Err(IndexError::DigestConflict.into());
                }
            }
            authority.lease.require_state_root_v1(root)?;
            budget.checkpoint()?;
            Ok(())
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            match fs::symlink_metadata(&directory) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Ok(metadata) if metadata.is_dir() && fs::read_dir(directory)?.next().is_none() => {
                    Ok(())
                }
                Ok(_) => Err(IndexError::RebuildRequired.into()),
                Err(error) => Err(error.into()),
            }
        }
        Err(error) => Err(error.into()),
    }
}

/// Plain Native Serve may create an empty root, but a selected retirement
/// BOOT needs its exact identity and signed policy capability before listen.
pub(super) fn refuse_plain_serve_on_selected_boot_v2(
    authority: &NativeBootAuthority,
    config: &ValidatedConfig,
    request: &RequestBudgetV1,
) -> Result<()> {
    let root = authority.lease.state_root_identity_v1();
    let catalog =
        quanta_index_catalog::catalog_dir(root).join(quanta_index_catalog::CATALOG_FILE_NAME);
    match fs::symlink_metadata(&catalog) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
        Ok(_) => {}
    }
    with_admitted_control_budget(config, request.clone(), false, |budget, _| {
        verify_existing_native_format(authority, &config.socket_path, budget)?;
        let snapshot = verify_native_boot_catalog(root, authority.io.as_ref(), budget)?;
        if snapshot
            .selected
            .as_ref()
            .is_some_and(|selected| selected.retired_projection_policy.is_some())
        {
            bail!("plain Native serve cannot reopen a selected retirement BOOT");
        }
        Ok(())
    })
}

/// None is offline completion; Some transfers the same root and Common owner.
pub(super) fn execute(
    command: &NativeStateCommandV1,
    config: &ValidatedConfig,
    registry: &AdapterRegistry,
    request: RequestBudgetV1,
) -> Result<Option<NativeBootAuthority>> {
    with_control_budget(
        command,
        config,
        request,
        |budget, mut catalog_cache_memory| {
            with_boot_authority(config, budget, |authority, mut budget| {
                let root = authority.lease.state_root_identity_v1().to_path_buf();
                let maximum = config.resources.physical.inventory.max_entries;
                if matches!(
                    command.mode,
                    NativeCommandModeV1::Select | NativeCommandModeV1::SelectCandidate { .. }
                ) {
                    let target = receipt::target(
                        command
                            .receipt_path
                            .as_ref()
                            .ok_or_else(|| anyhow!("missing native receipt"))?,
                        &root,
                    )?;
                    let operation = command
                        .select_operation
                        .ok_or_else(|| anyhow!("missing native operation"))?;
                    let candidate = if matches!(
                        command.mode,
                        NativeCommandModeV1::SelectCandidate {
                            protected_source_routes: None,
                            ..
                        }
                    ) {
                        verify_native_boot_current_candidate(
                            &root,
                            authority.io.as_ref(),
                            operation,
                            &mut budget,
                        )?
                    } else {
                        verify_native_boot_candidate(
                            &root,
                            authority.io.as_ref(),
                            operation,
                            &mut budget,
                        )?
                    };
                    let presealed = match command.mode {
                        NativeCommandModeV1::SelectCandidate {
                            protected_source_routes: Some(reference),
                            ..
                        } => {
                            let selected = candidate
                                .snapshot()
                                .selected
                                .as_ref()
                                .ok_or(IndexError::SnapshotUnavailable)?;
                            if selected.protected_source_routes.map(|route| route.object)
                                != Some(reference)
                                || selected.operation != candidate.manifest().operation
                                || selected.publication != candidate.manifest().publication
                            {
                                return Err(IndexError::DigestConflict.into());
                            }
                            Some(selected.clone())
                        }
                        _ => None,
                    };
                    let mut proposed_manifest = candidate.manifest().clone();
                    if let NativeCommandModeV1::SelectCandidate {
                        protected_source_routes: None,
                        retired_projection_policy: Some(policy),
                        ..
                    } = command.mode
                    {
                        proposed_manifest.format_version = NativeBootManifest::FORMAT_VERSION_V2;
                        proposed_manifest.retired_projection_policy = Some(policy);
                    }
                    let manifest = presealed.as_ref().unwrap_or(&proposed_manifest);
                    let expected = identity(candidate.snapshot().root_nonce, manifest)?;
                    if let NativeCommandModeV1::SelectCandidate {
                        root_nonce,
                        source_cut_digest,
                        protected_source_routes,
                        retired_projection_policy,
                    } = command.mode
                    {
                        if expected.root_nonce != root_nonce
                            || expected.source_cut_digest != source_cut_digest
                            || expected.protected_source_routes != protected_source_routes
                            || expected.retired_projection_policy != retired_projection_policy
                        {
                            return Err(IndexError::DigestConflict.into());
                        }
                        if candidate
                            .snapshot()
                            .selected
                            .as_ref()
                            .is_some_and(|selected| selected != manifest)
                        {
                            // Candidate preparation may retry the same selection after an
                            // uncertain receipt write. It cannot replace another BOOT.
                            return Err(IndexError::Conflict.into());
                        }
                    }
                    // A mutable selection needs physical authentication before
                    // the Catalog write. A presealed route is authenticated
                    // once from the receipt snapshot under the same root lease.
                    let writes_selection = writes_native_selection(command.mode);
                    if refuses_mutable_retained_selection_v1(
                        command.mode,
                        manifest.protected_source_routes.map(|route| route.object),
                        manifest.retired_projection_policy,
                    ) {
                        return Err(IndexError::DigestConflict.into());
                    }
                    if writes_selection {
                        authenticate(
                            &authority,
                            candidate.snapshot(),
                            manifest,
                            registry,
                            maximum,
                            None,
                            false,
                            true,
                            &mut budget,
                        )?;
                    }
                    drop(candidate);
                    if writes_selection {
                        let mut select = |budget: &mut WorkBudget| -> Result<()> {
                            budget.checkpoint()?;
                            let _funding = authority.io.enter_maintenance_scope()?;
                            let mut catalog = authority.io.open_catalog_writer(
                                std::time::Duration::ZERO,
                                config.resources.catalog_writer_cache,
                                catalog_cache_memory.take().ok_or_else(|| {
                                    IndexError::BackendViolation(
                                        "native selection Catalog cache lease is missing".into(),
                                    )
                                })?,
                            )?;
                            if let Some(observation) = catalog.writer_cache_observation() {
                                crate::native_catalog_cache_diagnostics::record_catalog_writer_cache(
                                    budget.request().diagnostic_context(),
                                    &observation,
                                );
                            }
                            let selected = match command.mode {
                                NativeCommandModeV1::SelectCandidate {
                                    retired_projection_policy: Some(policy),
                                    ..
                                } => catalog
                                    .select_native_boot_manifest_with_retired_policy_if_current(
                                        operation, policy, budget,
                                    )?,
                                NativeCommandModeV1::SelectCandidate { .. } => catalog
                                    .select_native_boot_manifest_if_current(operation, budget)?,
                                _ => catalog.select_native_boot_manifest(operation, budget)?,
                            };
                            if identity(catalog.native_root_nonce(budget)?, &selected)? != expected
                            {
                                return Err(IndexError::DigestConflict.into());
                            }
                            catalog.close_checked()?;
                            Ok(())
                        };
                        if config.uses_stock_sqlite() {
                            // The parent publishes the external receipt after
                            // this scoped writer has closed and joined.
                            std::thread::scope(|scope| {
                                std::thread::Builder::new()
                                    .name("native-stock-selection".into())
                                    .spawn_scoped(scope, || {
                                        restrict_stock_sqlite_writes(&authority.lease, None)?;
                                        select(budget)
                                    })?
                                    .join()
                                    .map_err(|_panic| {
                                        anyhow!("stock Catalog selection thread panicked")
                                    })?
                            })?;
                        } else {
                            select(budget)?;
                        }
                    }
                    require_retired(&authority)?;
                    let snapshot =
                        verify_native_boot_catalog(&root, authority.io.as_ref(), &mut budget)?;
                    let selected = snapshot
                        .selected
                        .as_ref()
                        .ok_or(IndexError::SnapshotUnavailable)?;
                    if identity(snapshot.root_nonce, selected)? != expected {
                        return Err(IndexError::DigestConflict.into());
                    }
                    authenticate(
                        &authority,
                        &snapshot,
                        selected,
                        registry,
                        maximum,
                        None,
                        presealed.is_some(),
                        true,
                        &mut budget,
                    )?;
                    let digest = catalog_digest::catalog_content_digest(&authority, &mut budget)?;
                    drop(snapshot);
                    require_retired(&authority)?;
                    authority.lease.require_state_root_v1(&root)?;
                    budget.checkpoint()?;
                    // Publication is the final fallible operation. Catalog selection may
                    // already be committed on failure; postcommit uncertainty can also
                    // leave a durable receipt. Inspect that outcome before retrying with
                    // a fresh, absent target; installation must independently verify it.
                    target.write(expected, digest, &mut budget)?;
                    return Ok(None);
                }
                let verify_current = command.mode == NativeCommandModeV1::VerifyCandidate;
                // Protected candidates have their own current-head and
                // quiescence checks over all selected workspaces.
                let routeless_candidate = verify_current
                    && command
                        .identity
                        .is_none_or(|identity| identity.protected_source_routes.is_none());
                let catalog_snapshot;
                let current_candidate;
                let snapshot = if routeless_candidate {
                    let operation = command
                        .identity
                        .ok_or(IndexError::SnapshotUnavailable)?
                        .manifest_operation;
                    current_candidate = verify_native_boot_current_candidate(
                        &root,
                        authority.io.as_ref(),
                        operation,
                        &mut budget,
                    )?;
                    let snapshot = current_candidate.snapshot();
                    if snapshot.selected.as_ref() != Some(current_candidate.manifest()) {
                        return Err(IndexError::Conflict.into());
                    }
                    snapshot
                } else {
                    catalog_snapshot =
                        verify_native_boot_catalog(&root, authority.io.as_ref(), &mut budget)?;
                    &catalog_snapshot
                };
                let selected = snapshot
                    .selected
                    .as_ref()
                    .ok_or(IndexError::SnapshotUnavailable)?;
                if Some(identity(snapshot.root_nonce, selected)?) != command.identity {
                    return Err(IndexError::DigestConflict.into());
                }
                if matches!(
                    command.mode,
                    NativeCommandModeV1::Serve | NativeCommandModeV1::Verify
                ) {
                    let _installed_history = authenticate_with_legacy_history_v1(
                        &authority,
                        snapshot,
                        selected,
                        registry,
                        maximum,
                        None,
                        None,
                        None,
                        ProtectedRouteCheckV1::Retained(None),
                        true,
                        config.retained_text(),
                        &mut budget,
                    )?;
                } else {
                    authenticate(
                        &authority,
                        snapshot,
                        selected,
                        registry,
                        maximum,
                        None,
                        verify_current,
                        true,
                        &mut budget,
                    )?;
                }
                if let Some(expected) = command.install_catalog_digest
                    && catalog_digest::catalog_content_digest(&authority, &mut budget)? != expected
                {
                    return Err(IndexError::DigestConflict.into());
                }
                require_retired(&authority)?;
                authority.lease.require_state_root_v1(&root)?;
                budget.checkpoint()?;
                if command.mode == NativeCommandModeV1::Serve {
                    Ok(Some(authority))
                } else {
                    Ok(None)
                }
            })
        },
    )
}

/// One borrowed projection for both recovery directions. Only the signed-parent
/// receiver may supply this already joined Original Source inventory.
fn recovery_source_inputs_v1<'a>(
    evidence: &'a quanta_index_contract::native_cutover_evidence_v1::NativeCutoverEvidenceV1,
    joined: &'a quanta_index_contract::native_cutover_source_join_v1::NativeCutoverJoinedSourceFactsV1<'a>,
) -> Result<RecoverySourceInputs<'a>> {
    Ok(RecoverySourceInputs {
        target: &evidence.baseline,
        baseline_candidate_root_nonce: joined.baseline_candidate_root_nonce,
        request: joined
            .native_update_request_v1()
            .ok_or(IndexError::SnapshotUnavailable)?,
        current_target: joined.current_native_target,
        current_request: joined
            .current_native_update_request_v1()
            .ok_or(IndexError::SnapshotUnavailable)?,
        legacy_publication: evidence.legacy_publication.as_ref(),
        joined_source: Some(joined),
        ast_work: joined_ast_inputs(joined.ast_published_work)?,
    })
}

/// Authenticate a prepared candidate with its exact installed BOOT and Source
/// publications under one held Q root. The retained result is DATA, not a permit.
fn verify_recovery_candidate_with_source_capture_v1(
    authority: &NativeBootAuthority,
    command: &NativeStateCommandV1,
    registry: &AdapterRegistry,
    source: &RecoverySourceInputs<'_>,
    maximum: u64,
    budget: &mut WorkBudget,
) -> Result<quanta_index_catalog::NativeBootPublishedOperation> {
    verify_recovery_candidate_with_legacy_history_v1(
        authority, command, registry, source, maximum, None, None, budget,
    )
    .map(|(full, _)| full)
}

fn verify_recovery_candidate_with_legacy_history_v1(
    authority: &NativeBootAuthority,
    command: &NativeStateCommandV1,
    registry: &AdapterRegistry,
    source: &RecoverySourceInputs<'_>,
    maximum: u64,
    legacy_history: Option<LegacyHistoryRecoveryV1<'_>>,
    native_history: Option<&[FundedNativeRestoreInputV1]>,
    budget: &mut WorkBudget,
) -> Result<(
    quanta_index_catalog::NativeBootPublishedOperation,
    Option<FundedInstalledHistoryV1>,
)> {
    if legacy_history.is_some() && native_history.is_some() {
        return Err(IndexError::DigestConflict.into());
    }
    let root = authority.lease.state_root_identity_v1();
    let witness_operation = match (legacy_history, source.ast_work.as_ref()) {
        (Some(_), Some(ast)) => {
            if source.target.operation != source.current_target.operation {
                return Err(IndexError::DigestConflict.into());
            }
            ast.operation
        }
        _ => source.current_target.operation,
    };
    let capture_history =
        legacy_history.is_some() || native_history.is_some_and(|expected| !expected.is_empty());
    let full = if let Some(expected_routes) = command
        .identity
        .and_then(|identity| identity.protected_source_routes)
    {
        let snapshot = verify_native_boot_catalog(root, authority.io.as_ref(), budget)?;
        let selected = snapshot
            .selected
            .as_ref()
            .ok_or(IndexError::SnapshotUnavailable)?;
        if Some(identity(snapshot.root_nonce, selected)?) != command.identity {
            return Err(IndexError::DigestConflict.into());
        }
        let route = selected
            .protected_source_routes
            .ok_or(IndexError::SnapshotUnavailable)?;
        let objects = root.join("native-objects");
        let io = Arc::new(NativeObjectReadIo::new(Arc::clone(&authority.physical)));
        let lock = io.open(&objects.join(".object-namespace.lease"), budget)?;
        let reader = FileObjectReader::open_existing(&objects, lock, io, budget)?;
        if snapshot.namespace != Some(reader.namespace_binding()?) {
            return Err(IndexError::DigestConflict.into());
        }
        let stored = reader.get(expected_routes, budget)?;
        quanta_index_core::index::with_native_protected_source_routes_v1(
            expected_routes,
            Some(route.count),
            stored,
            budget,
            |routes, budget| {
                quanta_index_catalog::verify_native_recovery_publications_with_routes_v1(
                    root,
                    authority.io.as_ref(),
                    source.target.operation,
                    witness_operation,
                    routes,
                    capture_history,
                    budget,
                )
            },
        )?
    } else {
        let observe = if capture_history {
            verify_native_legacy_history_recovery_publications_v1
        } else {
            verify_native_rollback_with_source_publications
        };
        observe(
            root,
            authority.io.as_ref(),
            source.target.operation,
            witness_operation,
            budget,
        )?
    };
    let snapshot = full.snapshot();
    snapshot.require_source_seal_coverage_v1(false)?;
    let selected = snapshot
        .selected
        .as_ref()
        .ok_or(IndexError::SnapshotUnavailable)?;
    if Some(identity(snapshot.root_nonce, selected)?) != command.identity {
        return Err(IndexError::DigestConflict.into());
    }
    let installed_history = authenticate_with_legacy_history_v1(
        authority,
        snapshot,
        selected,
        registry,
        maximum,
        Some(&RecoveryCapture {
            source,
            full: &full,
        }),
        legacy_history,
        native_history,
        ProtectedRouteCheckV1::Retained(None),
        false,
        None,
        budget,
    )?;
    require_retired(authority)?;
    authority.lease.require_state_root_v1(root)?;
    budget.checkpoint()?;
    Ok((full, installed_history))
}

/// Private Q half of the resident transaction. The peer-bound helper
/// retains genuine producer/SDK custody while calling it; no Source or ACK
/// authorization is inferred from the Catalog snapshot or selection document.
pub(super) fn publish_rollback_under_locked_selection_v1(
    command: &NativeStateCommandV1,
    config: &ValidatedConfig,
    registry: &AdapterRegistry,
    evidence: &quanta_index_contract::native_cutover_evidence_v1::NativeCutoverEvidenceV1,
    joined: &quanta_index_contract::native_cutover_source_join_v1::NativeCutoverJoinedSourceFactsV1<
        '_,
    >,
    locked: &mut LockedDeploymentSelectionV1,
    budget: &mut WorkBudget,
    custody_checkpoint: &mut dyn FnMut(&mut WorkBudget) -> Result<()>,
) -> std::result::Result<DeploymentSelectionPublishedV1, DeploymentSelectionErrorV1> {
    let source = recovery_source_inputs_v1(evidence, joined)
        .map_err(DeploymentSelectionErrorV1::RefusedBeforeRename)?;
    publish_rollback_with_source_capture_v1(
        command,
        config,
        registry,
        &source,
        locked,
        budget,
        custody_checkpoint,
    )
}

/// The optional typed Legacy input is absent. Presence alone is still DATA
/// and cannot replace the genuine Source and physical-root verification.
#[derive(Debug)]
struct MissingLegacyPublicationInputV1;

impl std::fmt::Display for MissingLegacyPublicationInputV1 {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(
            "Legacy source verification unavailable: typed Legacy publication input is missing",
        )
    }
}

impl std::error::Error for MissingLegacyPublicationInputV1 {}

#[derive(Debug)]
struct LegacyPhysicalVerificationUnavailableV1;
impl std::fmt::Display for LegacyPhysicalVerificationUnavailableV1 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Legacy publication DATA is present but its genuine Source and held-root physical verification are not connected")
    }
}
impl std::error::Error for LegacyPhysicalVerificationUnavailableV1 {}

#[path = "native_boot/legacy_read_factory.rs"]
mod legacy_read_factory;

struct VerifiedLegacyPublicationV1 {
    repomap: Option<VerifiedLegacyRepoMapV1>,
    has_history_rows: bool,
}

fn verify_legacy_publication_v1(
    authority: &legacy_read_factory::LegacyReadAuthorityV1,
    source: &RecoverySourceInputs<'_>,
    native: &NativeBootAuthority,
    config: &ValidatedConfig,
    locked: &LockedDeploymentSelectionV1,
    budget: &mut WorkBudget,
) -> Result<VerifiedLegacyPublicationV1> {
    let publication = source
        .legacy_publication
        .ok_or(MissingLegacyPublicationInputV1)?;
    // The Source association is borrowed from the canonical join made inside
    // the signed-parent/Original custody scope. Optional receipt DATA cannot
    // replace that current replay + acknowledged Source association.
    let joined = source
        .joined_source
        .ok_or(LegacyPhysicalVerificationUnavailableV1)?;
    if joined.current_legacy_replay.is_none()
        || (joined.current_legacy_sdk_ack.is_none()
            && joined.current_legacy_ordinary_binding.is_none())
    {
        return Err(LegacyPhysicalVerificationUnavailableV1.into());
    }
    let expected = &publication.activation.active;
    let generation = &expected.generation;
    let lexical = &generation.lexical;
    let semantic = &generation.semantic;
    let frame = authority
        .root()
        .as_os_str()
        .len()
        .checked_add(lexical.repo_id.as_str().len())
        .and_then(|n| n.checked_add(lexical.revision_id.as_str().len()))
        .and_then(|n| n.checked_add(semantic.repo_id.as_str().len()))
        .and_then(|n| n.checked_add(semantic.revision_id.as_str().len()))
        .and_then(|n| n.checked_add(publication.receipt.batch_digest.len()))
        .and_then(|n| n.checked_mul(16))
        .and_then(|n| n.checked_add(65536))
        .ok_or(IndexError::ResourceLimited)?;
    let _frame = budget
        .reserve_memory(
            u64::try_from(frame)?,
            quanta_index_core::index::MemoryLifetime::Temporary,
        )?
        .ok_or(IndexError::ResourceLimited)?;
    expected.validate_v1()?;
    let key = quanta_index_core::IdempotencyKeyV1 {
        kind: quanta_index_contract::IngestOperationKindV1::SearchCorpus,
        repo_id: lexical.repo_id.clone(),
        revision_id: lexical.revision_id.clone(),
        generation: publication.receipt.generation,
        batch_digest: publication.receipt.batch_digest.clone(),
    };
    // This admitted path/frame grant precedes all owned keys and path joins.
    // Current physical Source was separately checked by the signed Original
    // supplier. These on-disk observations never mint that authority.
    let root = authority.root();
    let quiescence = quanta_index_catalog::verify_legacy_catalog_quiescence_v1(
        root,
        authority.catalog(),
        &lexical.repo_id,
        &lexical.revision_id,
        budget,
    )?;
    if quiescence.latest_retained_search_corpus_sequence
        != Some(publication.receipt.durable_sequence)
    {
        return Err(IndexError::DigestConflict.into());
    }
    let repomap = verify_legacy_repomap_v1(
        authority,
        &quiescence,
        &publication.repomap,
        Some(native.io.as_ref()),
        config,
        locked,
        budget,
    )?;
    let has_history_rows = quiescence.has_history_rows_v1();
    if publication.history.is_some() && !has_history_rows {
        return Err(IndexError::DigestConflict.into());
    }
    drop(quiescence);
    let activation_root = root.join("activations");
    let before = quanta_index_search_plane::readiness::inspect_existing_activation_repository_v1(
        &activation_root,
        &lexical.repo_id,
        &lexical.revision_id,
        authority.objects(),
        authority.metadata(),
        budget,
    )?;
    if before.head_v1() != Some(expected) {
        return Err(IndexError::DigestConflict.into());
    }
    let receipt = quanta_index_catalog::verify_legacy_terminal_batch_receipt(
        root,
        authority.catalog(),
        &key,
        &publication.receipt,
        budget,
    )?;
    verify_legacy_active_search_corpus_v1(
        authority,
        expected,
        publication.receipt.generation,
        budget,
    )?;
    let after = quanta_index_search_plane::readiness::inspect_existing_activation_repository_v1(
        &activation_root,
        &lexical.repo_id,
        &lexical.revision_id,
        authority.objects(),
        authority.metadata(),
        budget,
    )?;
    if after.head_v1() != Some(expected) {
        return Err(IndexError::DigestConflict.into());
    }
    drop((before, after, receipt));
    authority.require_current_and_retired(budget)?;
    budget.checkpoint()?;
    Ok(VerifiedLegacyPublicationV1 {
        repomap,
        has_history_rows,
    })
}

fn verify_legacy_active_search_corpus_v1(
    authority: &legacy_read_factory::LegacyReadAuthorityV1,
    active: &quanta_index_contract::SearchCorpusActiveHeadV1,
    sealed_generation: quanta_index_contract::ManifestGeneration,
    budget: &mut WorkBudget,
) -> Result<()> {
    let generation = &active.generation;
    let lexical = &generation.lexical;
    let semantic = &generation.semantic;
    let root = authority.root();
    quanta_index_search_plane::readiness::inspect_existing_sealed_search_corpus_v1(
        root,
        &lexical.repo_id,
        &lexical.revision_id,
        sealed_generation,
        &lexical.manifest_digest,
        authority.objects(),
        budget,
    )?;
    let lexical_track = root.join("indexes/lexical");
    let semantic_track = root.join("indexes/semantic");
    let semantic_path = quanta_index_core::GenerationStorageKeyV1::for_repo_revision(
        &semantic.repo_id,
        &semantic.revision_id,
    )
    .generation_dir(&semantic_track, semantic.manifest_generation);
    let owner = rustix::process::geteuid().as_raw();
    quanta_index_lexical::legacy::verify_existing_lexical_generation_read_only(
        &lexical_track,
        lexical,
        owner,
        authority.maximum_objects(),
        authority.metadata(),
        authority.objects(),
        budget,
    )?;
    quanta_index_semantic::legacy::verify_existing_semantic_generation_read_only(
        &semantic_path,
        semantic,
        owner,
        authority.metadata(),
        authority.objects(),
        budget,
        |roots, _budget| {
            if roots != &generation.semantic_content {
                return Err(IndexError::DigestConflict.into());
            }
            Ok(())
        },
    )?;
    Ok(())
}

struct VerifiedLegacyRepoMapV1 {
    files: quanta_index_repomap::VerifiedActiveRepoMapFilesV1,
    separate: Option<legacy_read_factory::LegacyReadAuthorityV1>,
    locator: quanta_index_contract::native_cutover_evidence_v1::NativeCutoverDigest64V1,
}

impl VerifiedLegacyRepoMapV1 {
    fn require_current_v1(
        &self,
        legacy: Option<&legacy_read_factory::LegacyReadAuthorityV1>,
        config: &ValidatedConfig,
        budget: &mut WorkBudget,
    ) -> Result<()> {
        let root = self
            .separate
            .as_ref()
            .or(legacy)
            .ok_or_else(|| anyhow::anyhow!("RepoMap proof lost its retained Legacy root"))?;
        root.require_repomap_locator_v1(self.locator, budget)?;
        self.files
            .require_current_v1(root.root(), root.objects(), budget)?;
        if self.separate.is_some() {
            let selection = config
                .legacy_repomap_selection
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("separate RepoMap selection binding disappeared"))?;
            LockedDeploymentSelectionV1::require_legacy_repomap_selection_v1(
                &selection.path,
                quanta_index_core::index::Digest(selection.sha256),
                budget,
            )?;
            root.require_current_and_retired(budget)?;
        }
        Ok(())
    }
}

fn verify_legacy_repomap_v1(
    legacy: &legacy_read_factory::LegacyReadAuthorityV1,
    quiescence: &quanta_index_catalog::LegacyCatalogQuiescenceV1,
    expected: &quanta_index_contract::native_cutover_evidence_v1::NativeCutoverEvidenceLegacyRepoMapV1,
    native_io: Option<&crate::native_scratch_io::NativeScratchIo>,
    config: &ValidatedConfig,
    locked: &LockedDeploymentSelectionV1,
    budget: &mut WorkBudget,
) -> Result<Option<VerifiedLegacyRepoMapV1>> {
    use quanta_index_contract::native_cutover_evidence_v1::NativeCutoverEvidenceLegacyRepoMapV1 as RepoMap;
    let RepoMap::Required {
        state_root,
        locator_digest,
        publish,
        activation,
    } = expected
    else {
        if config.legacy_repomap_selection.is_some()
            || quiescence.active_repomap_candidate_v1().is_some()
        {
            return Err(IndexError::DigestConflict.into());
        }
        return Ok(None);
    };
    let root = std::path::Path::new(state_root);
    let receipts = (publish, activation);
    if root == legacy.root() {
        anyhow::ensure!(
            config.legacy_repomap_selection.is_none(),
            "same-root RepoMap must use the saved Legacy selection"
        );
        legacy.require_repomap_locator_v1(*locator_digest, budget)?;
        return Ok(Some(VerifiedLegacyRepoMapV1 {
            files: legacy.verify_active_repomap_v1(quiescence, receipts, budget)?,
            separate: None,
            locator: *locator_digest,
        }));
    }
    anyhow::ensure!(
        quiescence.active_repomap_candidate_v1().is_none(),
        "Legacy SearchCorpus root has an unexpected active RepoMap"
    );
    for other in [legacy.root(), config.state_root.as_path()] {
        anyhow::ensure!(
            !root.starts_with(other) && !other.starts_with(root),
            "separate RepoMap root overlaps a recovery root"
        );
    }
    let selection = config
        .legacy_repomap_selection
        .as_ref()
        .ok_or_else(|| anyhow!("separate RepoMap root has no saved physical policy selection"))?;
    let saved = locked.read_legacy_repomap_selection_v1(
        &selection.path,
        quanta_index_core::index::Digest(selection.sha256),
        root,
        budget,
    )?;
    let (lease, memory) = acquire_recovery_root_v1(root, budget)?;
    let native_io = native_io.ok_or(IndexError::SnapshotUnavailable)?;
    let authority = legacy_read_factory::LegacyReadAuthorityV1::acquire(
        &saved, native_io, lease, memory, budget,
    )?;
    authority.require_repomap_locator_v1(*locator_digest, budget)?;
    let observed = quanta_index_catalog::verify_legacy_catalog_quiescence_v1(
        authority.root(),
        authority.catalog(),
        &publish.mutation.repo_id,
        &publish.mutation.revision_id,
        budget,
    )?;
    let files = authority.verify_active_repomap_v1(&observed, receipts, budget)?;
    drop(observed);
    authority.retire_catalog(budget)?;
    Ok(Some(VerifiedLegacyRepoMapV1 {
        files,
        separate: Some(authority),
        locator: *locator_digest,
    }))
}

fn acquire_recovery_root_v1(
    root: &std::path::Path,
    budget: &mut WorkBudget,
) -> Result<(
    StateRootLease,
    Arc<crate::publication_file_capacity::RecoveryReadMemoryV1>,
)> {
    let memory = crate::publication_file_capacity::RecoveryReadMemoryV1::new(root, budget)?;
    budget.charge(quanta_index_core::index::WorkUsage {
        reads: u64::try_from(root.components().count())?
            .checked_mul(128)
            .and_then(|n| n.checked_add(128))
            .ok_or(IndexError::ResourceLimited)?,
        ..Default::default()
    })?;
    Ok((StateRootLease::acquire_existing(root)?, memory))
}

pub(crate) fn with_legacy_checkpoint_catalog_v1<T>(
    selection: &crate::deployment_selection::DeploymentSelectionDocumentV1,
    budget: &mut WorkBudget,
    read: impl FnOnce(
        &std::path::Path,
        &dyn quanta_index_catalog::CatalogReadOnlyIoAdmission,
        &mut WorkBudget,
    ) -> Result<T>,
) -> Result<T> {
    let (lease, memory) = acquire_recovery_root_v1(selection.state_root_v1(), budget)?;
    let authority = legacy_read_factory::LegacyReadAuthorityV1::acquire_for_checkpoint_export_v1(
        selection, lease, memory, budget,
    )?;
    let result = read(authority.root(), authority.catalog(), budget)?;
    authority.require_current_root_v1()?;
    Ok(result)
}

/// Lend the same held, offline Legacy root and read-only physical ports to a
/// complete Source export. The callback cannot outlive the root lease.
pub(crate) fn with_legacy_source_export_v1<T>(
    selection: &crate::deployment_selection::DeploymentSelectionDocumentV1,
    budget: &mut WorkBudget,
    read: impl FnOnce(
        &std::path::Path,
        &dyn quanta_index_catalog::CatalogReadOnlyIoAdmission,
        &dyn quanta_index_core::index::ports::ObjectReadIoPort,
        &dyn quanta_index_core::ExistingTreeMetadataIoPortV1,
        usize,
        u64,
        &mut WorkBudget,
    ) -> Result<T>,
) -> Result<T> {
    let (lease, memory) = acquire_recovery_root_v1(selection.state_root_v1(), budget)?;
    let authority = legacy_read_factory::LegacyReadAuthorityV1::acquire_for_checkpoint_export_v1(
        selection, lease, memory, budget,
    )?;
    let result = read(
        authority.root(),
        authority.catalog(),
        authority.objects(),
        authority.metadata(),
        authority.maximum_objects(),
        authority.repomap_candidate_file_bytes_v1(),
        budget,
    )?;
    authority.retire_catalog(budget)?;
    authority.require_current_root_v1()?;
    Ok(result)
}

/// Both recovery directions retain the same physical/Original authorities
/// through the single canonical selection publisher and its final checks.
fn publish_with_held_recovery_roots_v1(
    native: &NativeBootAuthority,
    legacy_for_repomap: Option<&legacy_read_factory::LegacyReadAuthorityV1>,
    previous_current: &mut dyn FnMut(&mut WorkBudget) -> Result<()>,
    repomap: Option<&VerifiedLegacyRepoMapV1>,
    config: &ValidatedConfig,
    locked: &mut LockedDeploymentSelectionV1,
    budget: &mut WorkBudget,
    custody_checkpoint: &mut dyn FnMut(&mut WorkBudget) -> Result<()>,
) -> std::result::Result<DeploymentSelectionPublishedV1, DeploymentSelectionErrorV1> {
    let mut checkpoint = |budget: &mut WorkBudget| -> Result<()> {
        require_retired(native)?;
        native
            .lease
            .require_state_root_v1(native.lease.state_root_identity_v1())?;
        custody_checkpoint(budget)?;
        if let Some(repomap) = repomap {
            repomap.require_current_v1(legacy_for_repomap, config, budget)?;
        }
        previous_current(budget)?;
        budget.checkpoint()?;
        Ok(())
    };
    locked.publish_with_custody_v1(budget, &mut checkpoint)
}

fn publish_rollback_with_source_capture_v1(
    command: &NativeStateCommandV1,
    config: &ValidatedConfig,
    registry: &AdapterRegistry,
    source: &RecoverySourceInputs<'_>,
    locked: &mut LockedDeploymentSelectionV1,
    budget: &mut WorkBudget,
    custody_checkpoint: &mut dyn FnMut(&mut WorkBudget) -> Result<()>,
) -> std::result::Result<DeploymentSelectionPublishedV1, DeploymentSelectionErrorV1> {
    let verified = with_recovery_boot_authority(
        config,
        budget,
        |authority,
         budget|
         -> Result<
            std::result::Result<DeploymentSelectionPublishedV1, DeploymentSelectionErrorV1>,
        > {
            // The saved Legacy root must also be offline. Acquisition is
            // nonblocking and existing-only; no other owner's daemon is stopped.
            let (legacy_lease, legacy_memory) =
                acquire_recovery_root_v1(locked.candidate_v1().state_root_v1(), budget)?;
            custody_checkpoint(budget)?;
            let full = verify_recovery_candidate_with_source_capture_v1(
                &authority,
                command,
                registry,
                source,
                config.resources.physical.inventory.max_entries,
                budget,
            )?;
            legacy_lease.require_state_root_v1(locked.candidate_v1().state_root_v1())?;
            custody_checkpoint(budget)?;
            if source.legacy_publication.is_none() {
                return Err(MissingLegacyPublicationInputV1.into());
            }
            let legacy = legacy_read_factory::LegacyReadAuthorityV1::acquire(
                locked.candidate_v1(),
                authority.io.as_ref(),
                legacy_lease,
                legacy_memory,
                budget,
            )?;
            let verified =
                verify_legacy_publication_v1(&legacy, source, &authority, config, locked, budget)?;
            legacy.retire_catalog(budget)?;
            let publication = source
                .legacy_publication
                .ok_or(MissingLegacyPublicationInputV1)?;
            locked.prepare_recovery_witness_v1(
                None,
                legacy.observe_current_root_inode_v1()?,
                Some(
                    crate::deployment_selection::LegacyPublishedRecoveryWitnessV1::from_publication_v1(
                        publication, budget,
                    )?,
                ),
                &publication.repomap,
                budget,
            )?;
            let published = publish_with_held_recovery_roots_v1(
                &authority,
                Some(&legacy),
                &mut |budget| legacy.require_current_and_retired(budget),
                verified.repomap.as_ref(),
                config,
                locked,
                budget,
                custody_checkpoint,
            );
            drop(full);
            Ok(published)
        },
    );
    verified.map_err(DeploymentSelectionErrorV1::RefusedBeforeRename)?
}

#[cfg(test)]
#[path = "native_boot/legacy_candidate_tests.rs"]
mod legacy_candidate_tests;
