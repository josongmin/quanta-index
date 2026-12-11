//! Authorize native requests before dispatching one-shot or streaming work.

use quanta_index_contract::native_protocol::NativeIndexRequest;
use quanta_index_ipc::{IpcPlane, PeerCredentials};

#[derive(Clone, Copy)]
pub(crate) enum MetadataReadAuthority {
    OwnerControl,
    PublicUnscoped,
}

impl MetadataReadAuthority {
    pub(crate) fn for_peer(
        plane: IpcPlane,
        principal: Option<PeerCredentials>,
        owner_uid: u32,
    ) -> Self {
        if owner_control_authorized(plane, principal, owner_uid) {
            Self::OwnerControl
        } else {
            Self::PublicUnscoped
        }
    }
}

fn owner_control_authorized(
    plane: IpcPlane,
    principal: Option<PeerCredentials>,
    owner_uid: u32,
) -> bool {
    plane == IpcPlane::Control
        && principal.is_some_and(|peer| peer.uid == owner_uid || peer.uid == 0)
}

pub(crate) fn request_authorized(
    plane: IpcPlane,
    principal: Option<PeerCredentials>,
    owner_uid: u32,
    request: &NativeIndexRequest,
) -> bool {
    if principal.is_none() {
        return false;
    }
    match request {
        NativeIndexRequest::ReadSession(_)
        | NativeIndexRequest::ReadView(_)
        | NativeIndexRequest::ObserveRootView(_)
        | NativeIndexRequest::ResolveProtectedSourceHead { .. }
        | NativeIndexRequest::ResolveProtectedSourceViewV1 { .. }
        | NativeIndexRequest::PublishedViewMetadata(_)
        | NativeIndexRequest::ReadProjection { .. }
        | NativeIndexRequest::LookupSourceOwners { .. }
        | NativeIndexRequest::ListProducerSourceOwners { .. }
        | NativeIndexRequest::LookupProjectionOwners { .. }
        | NativeIndexRequest::DiffProjectionSourceOwners { .. }
        | NativeIndexRequest::SearchLiteral { .. }
        | NativeIndexRequest::QueryPaths { .. }
        | NativeIndexRequest::QueryRepositoryPaths { .. }
        | NativeIndexRequest::TextMatches(_)
        | NativeIndexRequest::SearchText { .. }
        | NativeIndexRequest::SearchTextPreview { .. }
        | NativeIndexRequest::SearchSemantic { .. }
        | NativeIndexRequest::QueryGraph { .. }
        | NativeIndexRequest::QueryEffortStream { .. } => {
            matches!(plane, IpcPlane::Query | IpcPlane::Control)
        }
        _ => owner_control_authorized(plane, principal, owner_uid),
    }
}
