//! Kernel-authenticated foreground telemetry over the bounded control route.

use std::{fs::File, io::Read, sync::Arc, time::Duration};

use quanta_index_contract::native_protocol::{
    NativeIndexRequest, NativeIndexResponse, NativeInteractionPublisherId,
};
use quanta_index_core::{
    RequestBudgetV1,
    index::{IndexError, WorkBudget, effort::ReservationGuard},
};
use quanta_index_ipc::DispatchContextV1;

use crate::native::NativeDispatcher;

pub(super) fn dispatch(
    dispatcher: &NativeDispatcher,
    context: &DispatchContextV1,
    request: &NativeIndexRequest,
    budget: &RequestBudgetV1,
) -> Result<NativeIndexResponse, IndexError> {
    WorkBudget::with_request(dispatcher.limits, budget.clone()).checkpoint()?;
    let peer = context.principal.ok_or_else(|| {
        IndexError::InvalidInput("foreground publication has no authenticated principal".into())
    })?;
    let recorder = dispatcher
        .interaction
        .get()
        .filter(|_recorder| dispatcher.effort.get().is_some() || dispatcher.overlay.get().is_some())
        .ok_or_else(|| IndexError::InvalidInput("foreground publisher is not configured".into()))?;
    let _reservation = ReservationGuard::try_acquire(
        Arc::clone(&dispatcher.control_scheduler),
        dispatcher.control_need,
    )
    .ok_or_else(|| dispatcher.control_scheduler.denial())?;
    match request {
        NativeIndexRequest::InteractionBegin { window_millis } => {
            if !(1..=60_000).contains(window_millis) {
                return Err(IndexError::InvalidInput(
                    "foreground publisher window must be 1..=60000 ms".into(),
                ));
            }
            let mut token = [0_u8; 32];
            File::open("/dev/urandom")
                .and_then(|mut source| source.read_exact(&mut token))
                .map_err(|error| {
                    IndexError::Storage(format!(
                        "foreground publisher entropy unavailable: {error}"
                    ))
                })?;
            let publisher = NativeInteractionPublisherId(token);
            recorder.begin(peer.uid, publisher, Duration::from_millis(*window_millis))?;
            Ok(NativeIndexResponse::InteractionBegun(publisher))
        }
        NativeIndexRequest::InteractionActivity {
            publisher,
            sequence,
        } => {
            recorder.activity(peer.uid, *publisher, *sequence)?;
            Ok(NativeIndexResponse::InteractionAccepted(*publisher))
        }
        NativeIndexRequest::InteractionRenew {
            publisher,
            sequence,
        } => {
            recorder.renew(peer.uid, *publisher, *sequence)?;
            Ok(NativeIndexResponse::InteractionAccepted(*publisher))
        }
        NativeIndexRequest::InteractionEnd {
            publisher,
            sequence,
        } => {
            recorder.end(peer.uid, *publisher, *sequence)?;
            Ok(NativeIndexResponse::InteractionAccepted(*publisher))
        }
        NativeIndexRequest::Overlay(_)
        | NativeIndexRequest::Stub(_)
        | NativeIndexRequest::BindOverlaySave(_)
        | NativeIndexRequest::CompleteOverlaySave(_)
        | NativeIndexRequest::QueryGraph { .. }
        | NativeIndexRequest::LookupSourceOwners { .. }
        | NativeIndexRequest::ListProducerSourceOwners { .. }
        | NativeIndexRequest::DiffProjectionSourceOwners { .. }
        | NativeIndexRequest::CreateWorkspace { .. }
        | NativeIndexRequest::SealCandidateWithSourceRoutes { .. }
        | NativeIndexRequest::SealCandidateWithSourceRoutesAndRetiredPolicyV1 { .. }
        | NativeIndexRequest::SealCandidateWithRetiredPolicyOnlyV1 { .. }
        | NativeIndexRequest::BeginInput(_)
        | NativeIndexRequest::ReopenInputWithRootForSourceStageV1 { .. }
        | NativeIndexRequest::StageSource { .. }
        | NativeIndexRequest::StageSources { .. }
        | NativeIndexRequest::StageRepositorySources { .. }
        | NativeIndexRequest::StageProfile { .. }
        | NativeIndexRequest::StageProjectionOutput { .. }
        | NativeIndexRequest::StageImmutableObject { .. }
        | NativeIndexRequest::SealStagedDslRequestV1 { .. }
        | NativeIndexRequest::PreviewInitialHistoryCutV1 { .. }
        | NativeIndexRequest::PreviewInitialHistoryCutV2 { .. }
        | NativeIndexRequest::PreparePendingSourceCutV1 { .. }
        | NativeIndexRequest::StageProjectionOwner { .. }
        | NativeIndexRequest::StageProjectionCertificate { .. }
        | NativeIndexRequest::StagePrivateSourceProjectionV1 { .. }
        | NativeIndexRequest::StageMutationPage { .. }
        | NativeIndexRequest::SealMutations { .. }
        | NativeIndexRequest::SealMutationsForReplayV1 { .. }
        | NativeIndexRequest::ReadSealedMutationsForReplayV1 { .. }
        | NativeIndexRequest::ReadSealedDslV1(_)
        | NativeIndexRequest::DiscardInput(_)
        | NativeIndexRequest::SearchLiteral { .. }
        | NativeIndexRequest::QueryPaths { .. }
        | NativeIndexRequest::QueryRepositoryPaths { .. }
        | NativeIndexRequest::TextMatches(_)
        | NativeIndexRequest::SearchOverlayText(_)
        | NativeIndexRequest::ReadSession(_)
        | NativeIndexRequest::SearchText { .. }
        | NativeIndexRequest::SearchTextPreview { .. }
        | NativeIndexRequest::SearchSemantic { .. }
        | NativeIndexRequest::QueryEffortStream { .. }
        | NativeIndexRequest::Submit(_)
        | NativeIndexRequest::SubmitStagedSourceV1 { .. }
        | NativeIndexRequest::Resume(_)
        | NativeIndexRequest::ReplayDslV1(_)
        | NativeIndexRequest::SubmitSealedDslV1(_)
        | NativeIndexRequest::ReadView(_)
        | NativeIndexRequest::ObserveRootView(_)
        | NativeIndexRequest::ObserveCandidateInstallationV1
        | NativeIndexRequest::ResolveProtectedSourceHead { .. }
        | NativeIndexRequest::ResolveProtectedSourceViewV1 { .. }
        | NativeIndexRequest::PublishedViewMetadata(_)
        | NativeIndexRequest::OperationRequestIdentityV1(_)
        | NativeIndexRequest::ReadPublishedSourceSealV1 { .. }
        | NativeIndexRequest::ReadPublishedSourceHistoryV1 { .. }
        | NativeIndexRequest::ReadProjection { .. }
        | NativeIndexRequest::LookupProjectionOwners { .. }
        | NativeIndexRequest::ListProducerProjectionOwnersV1 { .. }
        | NativeIndexRequest::Status(_)
        | NativeIndexRequest::ReadyWork { .. }
        | NativeIndexRequest::ClaimWork { .. }
        | NativeIndexRequest::RenewWork { .. }
        | NativeIndexRequest::WorkStatus(_) => Err(IndexError::InvalidInput(
            "request is not foreground telemetry".into(),
        )),
    }
}
