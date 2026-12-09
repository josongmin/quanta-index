//! Physical old-Source closure for replacing one independently recovered leaf.

use super::{FileObjectReader, IndexError, MemoryLifetime, ObjectRef, WorkBudget};
use quanta_index_core::index::{
    MapRoot, MapValue, OwnerKey, RepoId, SourceCut, SourcePathKey, SourcePathOwners,
    SourcePathRepositoryKey, SourceRecordOwner, owner_from_map_key,
};

const OWNER_PAGE: u32 = 128;

/// One old Source body reconstructed from an independently verified FULL.
/// Candidate bytes prove both the old digest and the leaf role.
pub struct SourceBodyRecoveryTargetV1<'a> {
    pub repository: &'a RepoId,
    pub path: &'a str,
    pub candidate_bytes: &'a [u8],
}

impl FileObjectReader {
    /// Authenticate a separately protected closure. Reaching the reconstructed
    /// Source body through any of these roots is a conflict before reading it.
    pub fn verify_source_recovery_protected_roots_v1(
        &self,
        roots: &[ObjectRef],
        body: ObjectRef,
        max_pending: u32,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        self.verify_closure_inner(roots, None, Some(body), max_pending, budget)
            .map(|_| ())
    }

    /// Verify physical closure with one exception for the exact target's body
    /// edge. The caller authenticates the selected cut and candidate manifest,
    /// and supplies every separately protected root with its protection intact.
    pub fn verify_source_body_recovery_closure_v1(
        &self,
        cut: &SourceCut,
        target: SourceBodyRecoveryTargetV1<'_>,
        other_protected_roots: &[ObjectRef],
        max_pending: u32,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        let body = self
            .identify(target.candidate_bytes, &[], budget)?
            .reference;
        let forbidden = Some(body);
        self.verify_source_recovery_protected_roots_v1(
            other_protected_roots,
            body,
            max_pending,
            budget,
        )?;
        for root in [cut.paths.0, cut.frontiers.0].into_iter().flatten() {
            self.verify_closure_inner(&[root], None, forbidden, max_pending, budget)
                .map(|_| ())?;
        }

        let owner = self.recovery_owner_v1(cut, &target, forbidden, max_pending, budget)?;
        let mut matched = false;
        self.visit_existing_map_pages_v1(
            cut.owners,
            OWNER_PAGE.min(max_pending),
            forbidden,
            budget,
            |page, budget| {
                // The typed scan authenticates the complete radix map and each
                // logical owner edge, including owners packed in the same node.
                // Other owners start independent strict walks even if they
                // lead back into the selected record or the owners map.
                let mut roots = [body; OWNER_PAGE as usize];
                let mut count = 0;
                for (key, value) in &page.entries {
                    budget.checkpoint()?;
                    let key = owner_from_map_key(key)?;
                    let MapValue::Object(reference) = *value else {
                        return Err(IndexError::DigestConflict);
                    };
                    if key == owner {
                        if matched {
                            return Err(IndexError::DigestConflict);
                        }
                        self.check_recovered_record_v1(reference, body, &target, budget)?;
                        matched = true;
                    } else {
                        *roots.get_mut(count).ok_or(IndexError::ResourceLimited)? = reference;
                        count += 1;
                    }
                }
                self.verify_closure_inner(&roots[..count], None, forbidden, max_pending, budget)
                    .map(|_| ())
            },
        )?;
        if !matched {
            return Err(IndexError::SnapshotUnavailable);
        }
        Ok(())
    }

    fn recovery_owner_v1(
        &self,
        cut: &SourceCut,
        target: &SourceBodyRecoveryTargetV1<'_>,
        forbidden: Option<ObjectRef>,
        max_pending: u32,
        budget: &mut WorkBudget,
    ) -> Result<OwnerKey, IndexError> {
        let path_key = SourcePathKey::copy(target.path, budget)?;
        let entry = self
            .lookup_map_value_v1(cut.paths, path_key.as_slice(), budget)?
            .ok_or(IndexError::SnapshotUnavailable)?;
        let SourcePathOwners::Repositories(repositories) = SourcePathOwners::decode(entry, budget)?
        else {
            return Err(IndexError::DigestConflict);
        };
        let repository_key = SourcePathRepositoryKey::new(Some(target.repository))?;
        let entry = self
            .lookup_map_value_v1(
                MapRoot(Some(repositories)),
                repository_key.as_slice()?,
                budget,
            )?
            .ok_or(IndexError::SnapshotUnavailable)?;
        let SourcePathOwners::LegacyOwner(owner) = SourcePathOwners::decode(entry, budget)? else {
            return Err(IndexError::DigestConflict);
        };
        let target_repository = repository_key.as_slice()?;

        // Inline path owners are logical links. The physical closure walk above
        // cannot see a second path or repository mapping to this same owner.
        let page_size = OWNER_PAGE.min(max_pending);
        self.visit_existing_map_pages_v1(
            cut.paths,
            page_size,
            forbidden,
            budget,
            |page, budget| {
                for (path, value) in &page.entries {
                    let bucket = match SourcePathOwners::decode(*value, budget)? {
                        SourcePathOwners::LegacyOwner(found) if found == owner => {
                            return Err(IndexError::DigestConflict);
                        }
                        SourcePathOwners::LegacyOwner(_) => continue,
                        SourcePathOwners::Repositories(bucket) => bucket,
                    };
                    let target_path = path.as_slice() == path_key.as_slice();
                    self.visit_existing_map_pages_v1(
                        MapRoot(Some(bucket)),
                        page_size,
                        forbidden,
                        budget,
                        |repositories, budget| {
                            for (repository, value) in &repositories.entries {
                                let SourcePathOwners::LegacyOwner(found) =
                                    SourcePathOwners::decode(*value, budget)?
                                else {
                                    return Err(IndexError::DigestConflict);
                                };
                                if found == owner
                                    && (!target_path || repository.as_slice() != target_repository)
                                {
                                    return Err(IndexError::DigestConflict);
                                }
                            }
                            Ok(())
                        },
                    )?;
                }
                Ok(())
            },
        )?;
        Ok(owner)
    }

    fn check_recovered_record_v1(
        &self,
        reference: ObjectRef,
        body: ObjectRef,
        target: &SourceBodyRecoveryTargetV1<'_>,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        if reference == body {
            return Err(IndexError::DigestConflict);
        }
        let stored = self.get(reference, budget)?;
        let record =
            SourceRecordOwner::decode_json(&stored.payload, budget, MemoryLifetime::Temporary)?;
        if record.path != target.path
            || record.source_repo_id.as_ref() != Some(target.repository)
            || record.byte_len
                != u64::try_from(target.candidate_bytes.len())
                    .map_err(|_error| IndexError::ResourceLimited)?
            || record.bytes != body
            || stored.registration.children.as_slice() != [body]
        {
            return Err(IndexError::DigestConflict);
        }
        Ok(())
    }
}
