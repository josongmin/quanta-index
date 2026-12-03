use quanta_index_core::index::{
    CatalogView, Digest, IndexError, IndexProfile, InputDomain, MapRoot, ObjectRef, ProducerId,
    SourceCut, UpdateKind, UpdateRequest, ViewRef, WorkBudget, WorkspaceKey,
};

use crate::profile::MAX_PROFILE_INSTANCES;

// Fixed by Semantica's NativeRepoMapRouteV1; its projection and instance IDs
// vary by repository/revision, while this producer remains stable.
pub(crate) const RETIRED_REPOMAP_PRODUCER: ProducerId = ProducerId(*b"semantica-r5-v1!");

pub(crate) fn reject_retired_repomap_identity(
    policy: Digest,
    producer: ProducerId,
) -> Result<(), IndexError> {
    if policy == quanta_index_contract::native_protocol::native_repomap_rank_policy()
        || producer == RETIRED_REPOMAP_PRODUCER
    {
        return Err(IndexError::InvalidInput(
            "retired RepoMap projection identity".into(),
        ));
    }
    Ok(())
}

pub(crate) fn reject_retired_repomap_request(request: &UpdateRequest) -> Result<(), IndexError> {
    if request.operation.producer == RETIRED_REPOMAP_PRODUCER {
        return Err(IndexError::InvalidInput(
            "retired RepoMap projection identity".into(),
        ));
    }
    if let UpdateKind::ProjectionAdvance(transition) = &request.kind {
        reject_retired_repomap_identity(transition.producer_policy, transition.producer)?;
    }
    Ok(())
}

pub(crate) fn reject_retired_repomap_profile(
    profile: &IndexProfile,
    budget: &WorkBudget,
) -> Result<(), IndexError> {
    budget.checkpoint()?;
    if profile.instances.len() > MAX_PROFILE_INSTANCES {
        return Err(IndexError::ResourceLimited);
    }
    for instance in &profile.instances {
        budget.checkpoint()?;
        if instance.policy == quanta_index_contract::native_protocol::native_repomap_rank_policy()
            || matches!(instance.input_domain, InputDomain::Projection { producer, .. }
                if producer == RETIRED_REPOMAP_PRODUCER)
        {
            return Err(IndexError::InvalidInput(
                "retired RepoMap projection identity".into(),
            ));
        }
    }
    Ok(())
}

pub(crate) fn genesis_view(
    workspace: WorkspaceKey,
    epoch: u64,
    profile: ObjectRef,
) -> Result<CatalogView, IndexError> {
    let mut view = CatalogView {
        identity: ViewRef {
            workspace,
            epoch,
            sequence: 0,
            digest: Digest([0; 32]),
        },
        profile,
        source: SourceCut {
            owners: MapRoot(None),
            paths: MapRoot(None),
            frontiers: MapRoot(None),
        },
        projections: MapRoot(None),
        members: MapRoot(None),
        coverage: MapRoot(None),
    };
    view.identity = view_identity(&view)?;
    Ok(view)
}

pub(crate) fn source_context(source: SourceCut) -> Result<Digest, IndexError> {
    source
        .input_context_digest()
        .map_err(|error| IndexError::InvalidInput(format!("source context encoding: {error}")))
}

pub(crate) fn view_identity(view: &CatalogView) -> Result<ViewRef, IndexError> {
    let mut identity = view.identity;
    identity.digest = view
        .identity_digest()
        .map_err(|error| IndexError::InvalidInput(format!("view encoding: {error}")))?;
    Ok(identity)
}
