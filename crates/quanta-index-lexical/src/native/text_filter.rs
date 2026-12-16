//! Ticket-bound exact source-path selection for native text candidates.

use super::{NativeTextIndex, TextReadContext};
use quanta_index_contract::{QueryConstraintSetV1, RepoId};
use quanta_index_core::index::{
    IndexError, MAX_SOURCE_PATH_BYTES, MemoryLease, MemoryLifetime, ObjectRef, OwnerKey,
    ProtectedTextObservation, SourcePathOwners, SourcePathRepositoryKey, SourceRecord,
    SourceRecordOwner, StoredObject, WorkBudget, WorkUsage, owner_map_key,
    read_repository_path_source, visit_repository_path_sources,
};

const PATH_KEY_PREFIX: &[u8] = b"path\0";
const MAX_PATH_KEY_BYTES: usize = 4_096;

pub(super) fn read_protected_body(
    observation: &ProtectedTextObservation,
    record: &SourceRecord,
    context: &mut TextReadContext<'_>,
) -> Result<StoredObject, IndexError> {
    context.budget.charge(WorkUsage {
        reads: 1,
        bytes: record.byte_len,
        ..WorkUsage::default()
    })?;
    let body = context.objects.get(record.bytes, context.budget)?;
    context.budget.record_query_body_fetch();
    if body.registration.reference != record.bytes
        || !body.registration.children.is_empty()
        || u64::try_from(body.payload.len()).map_err(|_width| IndexError::ResourceLimited)?
            != record.byte_len
    {
        return Err(IndexError::CorruptObject(
            "protected text body differs from the authenticated Source record".into(),
        ));
    }
    observation.verify_body(&record.path, &body.payload, context.budget)?;
    Ok(body)
}

/// A resolved source identity; callers apply it while generating candidates,
/// before the bounded top-k heap can discard a matching result.
#[derive(Debug)]
pub(super) enum OwnerSelection {
    Any,
    Absent,
    Exact { owner: OwnerKey, source: ObjectRef },
    Repositories(RepositoryOwners),
}

impl OwnerSelection {
    /// A path marker is an exhaustive, source-authenticated candidate list.
    /// `Any` has no certified cardinality and must use the member universe.
    pub(super) fn selected_len(&self) -> Option<usize> {
        match self {
            Self::Any => None,
            Self::Absent => Some(0),
            Self::Exact { .. } => Some(1),
            Self::Repositories(rows) => Some(rows.rows.len()),
        }
    }

    pub(super) fn selected_at(&self, index: usize) -> Option<(OwnerKey, ObjectRef)> {
        match self {
            Self::Exact { owner, source } if index == 0 => Some((*owner, *source)),
            Self::Repositories(rows) => rows.rows.get(index).copied(),
            Self::Any | Self::Absent | Self::Exact { .. } => None,
        }
    }

    pub(super) fn matches(&self, owner: OwnerKey, source: ObjectRef) -> Result<bool, IndexError> {
        match self {
            Self::Any => Ok(true),
            Self::Exact {
                owner: selected_owner,
                source: selected_source,
            } if owner == *selected_owner => {
                if source != *selected_source {
                    return Err(IndexError::CorruptObject(
                        "native text candidate differs from selected source owner".into(),
                    ));
                }
                Ok(true)
            }
            Self::Absent | Self::Exact { .. } => Ok(false),
            Self::Repositories(selected) => {
                let Ok(position) = selected
                    .rows
                    .binary_search_by_key(&owner, |(owner, _)| *owner)
                else {
                    return Ok(false);
                };
                let (_, expected) = selected.rows.get(position).ok_or_else(|| {
                    IndexError::BackendViolation("repository owner selection lost its row".into())
                })?;
                if source != *expected {
                    return Err(IndexError::CorruptObject(
                        "native text candidate differs from selected source owner".into(),
                    ));
                }
                Ok(true)
            }
        }
    }
}

/// Owner identities are funded before growth. Sorting reuses the existing
/// buffer, and the retained grant outlives every candidate comparison.
#[derive(Debug, Default)]
pub(super) struct RepositoryOwners {
    rows: Vec<(OwnerKey, ObjectRef)>,
    memory: Option<MemoryLease>,
}

impl RepositoryOwners {
    fn push(
        &mut self,
        owner: OwnerKey,
        source: ObjectRef,
        budget: &WorkBudget,
    ) -> Result<(), IndexError> {
        budget.checkpoint()?;
        if self.rows.len() == self.rows.capacity() {
            let capacity = self
                .rows
                .capacity()
                .max(4)
                .checked_mul(2)
                .ok_or(IndexError::ResourceLimited)?;
            let bytes = capacity
                .checked_mul(std::mem::size_of::<(OwnerKey, ObjectRef)>())
                .ok_or(IndexError::ResourceLimited)?;
            let bytes = u64::try_from(bytes).map_err(|_width| IndexError::ResourceLimited)?;
            let memory = budget.reserve_memory(bytes, MemoryLifetime::Retained)?;
            let mut rows = Vec::new();
            rows.try_reserve_exact(capacity)
                .map_err(|_error| IndexError::ResourceLimited)?;
            if rows.capacity() > capacity {
                return Err(IndexError::ResourceLimited);
            }
            rows.append(&mut self.rows);
            self.rows = rows;
            self.memory = memory;
        }
        self.rows.push((owner, source));
        Ok(())
    }

    fn complete(mut self) -> Result<OwnerSelection, IndexError> {
        self.rows.sort_unstable_by_key(|(owner, _)| *owner);
        if self.rows.windows(2).any(|pair| {
            pair.first()
                .zip(pair.last())
                .is_some_and(|(first, last)| first.0 == last.0)
        }) {
            return Err(IndexError::CorruptObject(
                "repository path repeats the selected source owner".into(),
            ));
        }
        if self.rows.is_empty() {
            return Ok(OwnerSelection::Absent);
        }
        Ok(OwnerSelection::Repositories(self))
    }
}

/// Resolve an exact path through the selected ticket's reverse path map.
///
/// Prove its forward owner/source binding. A missing path is an
/// ordinary empty result; a dangling or inconsistent binding is corruption.
#[cfg(test)]
pub(super) fn resolve(
    index: &NativeTextIndex,
    constraints: &QueryConstraintSetV1,
    context: &mut TextReadContext<'_>,
) -> Result<OwnerSelection, IndexError> {
    resolve_for_surface(index, constraints, None, false, context)
}

pub(super) fn resolve_for_surface(
    index: &NativeTextIndex,
    constraints: &QueryConstraintSetV1,
    repository_scope: Option<&RepoId>,
    allow_excluded_path: bool,
    context: &mut TextReadContext<'_>,
) -> Result<OwnerSelection, IndexError> {
    context.budget.checkpoint()?;
    if !constraints.language_any_of.is_empty() {
        return Err(IndexError::InvalidInput(
            "native text language constraint requires producer language metadata".into(),
        ));
    }
    let Some(path) = constraints.repo_relative_path_exact.as_ref() else {
        return Ok(OwnerSelection::Any);
    };
    resolve_exact_path(
        index,
        path.as_str(),
        repository_scope,
        allow_excluded_path,
        context,
    )
}

pub(super) fn protected_path_owner(
    index: &NativeTextIndex,
    path: &str,
    repository: &RepoId,
    context: &mut TextReadContext<'_>,
) -> Result<(OwnerKey, ObjectRef), IndexError> {
    match resolve_exact_path(index, path, Some(repository), true, context)? {
        OwnerSelection::Exact { owner, source } => Ok((owner, source)),
        _ => Err(IndexError::DigestConflict),
    }
}

/// A query-local matcher over paths from the verified manifest. Work cells
/// are bounded separately from the Source metadata and document byte grants.
pub(super) struct ProtectedPathMatcher<'a> {
    scope: &'a quanta_index_contract::native_protocol::NativeSourcePathScopeV1,
    cells_left: usize,
    scratch: quanta_index_contract::native_protocol::NativeSourcePathMatchScratchV1,
    _scratch_lease: Option<MemoryLease>,
}

impl<'a> ProtectedPathMatcher<'a> {
    pub(super) fn new(
        scope: &'a quanta_index_contract::native_protocol::NativeSourcePathScopeV1,
        budget: &WorkBudget,
    ) -> Result<Self, IndexError> {
        use quanta_index_contract::native_protocol::{
            MAX_SOURCE_PATH_MATCH_CELLS_V1, NativeSourcePathScopeV1,
        };
        let scratch_bytes = u64::try_from(NativeSourcePathScopeV1::maximum_scratch_bytes())
            .map_err(|_width| IndexError::ResourceLimited)?;
        Ok(Self {
            scope,
            cells_left: MAX_SOURCE_PATH_MATCH_CELLS_V1,
            scratch: Default::default(),
            _scratch_lease: budget.reserve_memory(scratch_bytes, MemoryLifetime::Temporary)?,
        })
    }

    pub(super) fn allows(
        &mut self,
        path: &str,
        budget: &mut WorkBudget,
    ) -> Result<bool, IndexError> {
        if !quanta_index_contract::index::is_canonical_source_path(path) {
            return Err(IndexError::DigestConflict);
        }
        budget.charge(WorkUsage {
            bytes: u64::try_from(path.len()).map_err(|_width| IndexError::ResourceLimited)?,
            ..WorkUsage::default()
        })?;
        let axes = [path];
        let cells = self
            .scope
            .work_cells(&axes)
            .ok_or(IndexError::ResourceLimited)?;
        self.cells_left = self
            .cells_left
            .checked_sub(cells)
            .ok_or(IndexError::ResourceLimited)?;
        let matched = self
            .scope
            .matches_paths_with_scratch(&axes, &mut self.scratch);
        budget.checkpoint()?;
        Ok(matched)
    }
}

pub(super) fn select_protected_paths(
    index: &NativeTextIndex,
    observation: &ProtectedTextObservation,
    repository: &RepoId,
    mut scope: Option<&mut ProtectedPathMatcher<'_>>,
    context: &mut TextReadContext<'_>,
) -> Result<OwnerSelection, IndexError> {
    if scope.is_none() {
        let count = u64::try_from(observation.included().len())
            .map_err(|_width| IndexError::ResourceLimited)?;
        super::text_universe::TextOwnerCursor::check_candidate_bound(count)?;
    }
    let mut selected = RepositoryOwners::default();
    for row in observation.included() {
        if let Some(scope) = scope.as_mut() {
            if !scope.allows(&row.path, context.budget)? {
                continue;
            }
            let count = u64::try_from(selected.rows.len())
                .ok()
                .and_then(|count| count.checked_add(1))
                .ok_or(IndexError::ResourceLimited)?;
            super::text_universe::TextOwnerCursor::check_candidate_bound(count)?;
        }
        let (owner, source) = protected_path_owner(index, &row.path, repository, context)?;
        selected.push(owner, source, context.budget)?;
    }
    selected.complete()
}

pub(super) fn resolve_exact_path(
    index: &NativeTextIndex,
    path: &str,
    repository_scope: Option<&RepoId>,
    allow_excluded_path: bool,
    context: &mut TextReadContext<'_>,
) -> Result<OwnerSelection, IndexError> {
    // The public exact-path scalar permits 4096 bytes, while the native path
    // map can contain at most 4091 path bytes after its canonical prefix.
    // Longer valid queries therefore have no possible native match.
    if path.len() > MAX_SOURCE_PATH_BYTES {
        return Ok(OwnerSelection::Absent);
    }
    let key_len = path
        .len()
        .checked_add(PATH_KEY_PREFIX.len())
        .filter(|len| *len <= MAX_PATH_KEY_BYTES)
        .ok_or(IndexError::ResourceLimited)?;
    let key_bytes = u64::try_from(key_len).map_err(|_error| IndexError::ResourceLimited)?;
    context.budget.charge(WorkUsage {
        bytes: key_bytes,
        ..WorkUsage::default()
    })?;
    let _key_memory = context
        .budget
        .reserve_memory(key_bytes, MemoryLifetime::Temporary)?;
    let mut key = Vec::new();
    key.try_reserve_exact(key_len)
        .map_err(|_error| IndexError::ResourceLimited)?;
    key.extend_from_slice(PATH_KEY_PREFIX);
    key.extend_from_slice(path.as_bytes());
    context.budget.checkpoint()?;

    let Some(marker_ref) =
        context
            .maps
            .lookup(context.ticket.view.source.paths, &key, context.budget)?
    else {
        context.budget.checkpoint()?;
        return Ok(OwnerSelection::Absent);
    };
    let owner = match SourcePathOwners::decode(marker_ref, context.budget)? {
        SourcePathOwners::LegacyOwner(owner) => owner,
        SourcePathOwners::Repositories(root) => {
            if let Some(repository) = repository_scope {
                // An unidentified owner at this path could belong to the
                // requested repository. Its presence makes the selection
                // incomplete even when the named repository has a row.
                let unscoped = SourcePathRepositoryKey::new(None)?;
                if SourcePathOwners::repository_owner(
                    root,
                    unscoped.as_slice()?,
                    context.maps,
                    context.budget,
                )?
                .is_some()
                {
                    return Err(IndexError::InvalidInput(
                        "native repo filter requires repository metadata on every selected source record"
                            .into(),
                    ));
                }
                let Some((owner, source, record)) = read_repository_path_source(
                    root,
                    path,
                    context.ticket.view.source.owners,
                    repository,
                    context.maps,
                    context.objects,
                    context.budget,
                )?
                else {
                    return Ok(OwnerSelection::Absent);
                };
                return if index.validate_selected_source(&record)? || allow_excluded_path {
                    Ok(OwnerSelection::Exact { owner, source })
                } else {
                    Ok(OwnerSelection::Absent)
                };
            }
            let mut selected = RepositoryOwners::default();
            visit_repository_path_sources(
                root,
                path,
                context.ticket.view.source.owners,
                context.maps,
                context.objects,
                context.budget,
                &mut |owner, source, record, budget| {
                    if index.validate_selected_source(&record)? || allow_excluded_path {
                        selected.push(owner, source, budget)?;
                    }
                    Ok(())
                },
            )?;
            return selected.complete();
        }
    };
    context.budget.checkpoint()?;

    let source = context
        .maps
        .lookup_object(
            context.ticket.view.source.owners,
            &owner_map_key(owner),
            context.budget,
        )?
        .ok_or_else(|| {
            IndexError::CorruptObject("native text path marker lacks source owner".into())
        })?;
    let stored = context.objects.get(source, context.budget)?;
    if stored.registration.reference != source || stored.registration.children.len() != 1 {
        return Err(IndexError::CorruptObject(
            "native text exact path source has invalid registration".into(),
        ));
    }
    let record =
        SourceRecordOwner::decode_json(&stored.payload, context.budget, MemoryLifetime::Temporary)?;
    context.budget.charge(WorkUsage {
        bytes: u64::try_from(path.len()).map_err(|_error| IndexError::ResourceLimited)?,
        ..WorkUsage::default()
    })?;
    if stored.registration.children.as_slice() != [record.bytes] || record.path != path {
        return Err(IndexError::CorruptObject(
            "native text exact path differs from selected source record".into(),
        ));
    }
    context.budget.checkpoint()?;
    if let Some(expected) = repository_scope {
        let actual = record.source_repo_id.as_ref().ok_or_else(|| {
            IndexError::InvalidInput(
                "native repo filter requires repository metadata on every selected source record"
                    .into(),
            )
        })?;
        let bytes = u64::try_from(actual.as_str().len().max(expected.as_str().len()).max(1))
            .map_err(|_error| IndexError::ResourceLimited)?;
        context.budget.charge(WorkUsage {
            bytes,
            ..WorkUsage::default()
        })?;
        context.budget.checkpoint()?;
        if actual != expected {
            return Ok(OwnerSelection::Absent);
        }
    }
    if !index.validate_selected_source(&record)? && !allow_excluded_path {
        return Ok(OwnerSelection::Absent);
    }
    Ok(OwnerSelection::Exact { owner, source })
}
