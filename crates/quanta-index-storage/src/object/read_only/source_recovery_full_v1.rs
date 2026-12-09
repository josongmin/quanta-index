//! Physical verification of a FULL candidate against reopened manifest rows.

use super::{FileObjectReader, IndexError, MemoryLifetime, ObjectRef, WorkBudget, WorkUsage};
use quanta_index_core::index::{
    Digest, MapRoot, OwnerKey, RepoId, SourceCut, SourcePathKey, SourcePathOwners,
    SourcePathRepositoryKey, SourceRecordOwner, StoredObject, owner_map_key,
};
use sha2::{Digest as _, Sha256};

const PATH_PAGE: u32 = 128;

/// Borrowed fields of an included row. The manifest owner authenticates the
/// complete roster, scope, policy and cut before lending the row.
pub struct SourceRecoveryFullFileV1<'a> {
    pub path: &'a str,
    pub language: &'a str,
    pub byte_len: u64,
    pub sha256: [u8; 32],
}

impl FileObjectReader {
    /// Verify the exact path and owner census for one repository with the
    /// expected cut digest supplied by the independently reopened manifest.
    /// Additional repositories require separate complete authority.
    pub fn verify_source_recovery_full_v1<'a>(
        &self,
        cut: &SourceCut,
        expected_cut: Digest,
        repository: &RepoId,
        included: impl IntoIterator<Item = SourceRecoveryFullFileV1<'a>>,
        budget: &mut WorkBudget,
    ) -> Result<u64, IndexError> {
        self.verify_source_recovery_full_inner_v1(
            cut,
            expected_cut,
            repository,
            included,
            None,
            budget,
        )
        .map(|(count, _)| count)
    }

    /// Retain the authenticated candidate body for one included path using the
    /// same traversal as the complete FULL census. The body is returned only
    /// after the remaining rows and namespace have passed verification.
    pub fn verify_source_recovery_full_body_v1<'a>(
        &self,
        cut: &SourceCut,
        expected_cut: Digest,
        repository: &RepoId,
        included: impl IntoIterator<Item = SourceRecoveryFullFileV1<'a>>,
        path: &str,
        budget: &mut WorkBudget,
    ) -> Result<(u64, StoredObject), IndexError> {
        let (count, body) = self.verify_source_recovery_full_inner_v1(
            cut,
            expected_cut,
            repository,
            included,
            Some(path),
            budget,
        )?;
        Ok((count, body.ok_or(IndexError::SnapshotUnavailable)?))
    }

    fn verify_source_recovery_full_inner_v1<'a>(
        &self,
        cut: &SourceCut,
        expected_cut: Digest,
        repository: &RepoId,
        included: impl IntoIterator<Item = SourceRecoveryFullFileV1<'a>>,
        retain_path: Option<&str>,
        budget: &mut WorkBudget,
    ) -> Result<(u64, Option<StoredObject>), IndexError> {
        budget.checkpoint()?;
        let actual_cut = cut
            .input_context_digest()
            .map_err(|error| IndexError::Storage(error.to_string()))?;
        if actual_cut != expected_cut {
            return Err(IndexError::DigestConflict);
        }

        let owner_count = self.source_file_count_v1(cut, budget)?;
        let repository_key = SourcePathRepositoryKey::new(Some(repository))?;
        let mut included = included.into_iter();
        let mut matched = 0_u64;
        let mut previous = None;
        let mut retained_body = None;
        self.visit_existing_map_pages_v1(cut.paths, PATH_PAGE, None, budget, |page, budget| {
            // Scan actual path entries in lexical order. A point lookup
            // alone cannot expose an unlisted path or repository alias.
            for (key, value) in &page.entries {
                budget.checkpoint()?;
                let row = included.next().ok_or(IndexError::DigestConflict)?;
                if matched == owner_count || previous.is_some_and(|path| path >= row.path) {
                    return Err(IndexError::DigestConflict);
                }
                let expected_key = SourcePathKey::copy(row.path, budget)?;
                if key.as_slice() != expected_key.as_slice() {
                    return Err(IndexError::DigestConflict);
                }
                let SourcePathOwners::Repositories(bucket) =
                    SourcePathOwners::decode(*value, budget)?
                else {
                    return Err(IndexError::DigestConflict);
                };
                let owner = self.only_recovery_repository_owner(bucket, &repository_key, budget)?;
                let body = self.check_candidate_source_row(cut, repository, owner, &row, budget)?;
                if retain_path == Some(row.path) {
                    retained_body = Some(body);
                }
                matched += 1;
                previous = Some(row.path);
            }
            Ok(())
        })?;
        if matched != owner_count || included.next().is_some() {
            return Err(IndexError::DigestConflict);
        }
        let _namespace = self.namespace_binding()?;
        budget.checkpoint()?;
        Ok((matched, retained_body))
    }

    fn only_recovery_repository_owner(
        &self,
        bucket: ObjectRef,
        expected: &SourcePathRepositoryKey,
        budget: &mut WorkBudget,
    ) -> Result<OwnerKey, IndexError> {
        let rows = self.scan_map(MapRoot(Some(bucket)), None, 1, budget)?;
        let [(key, value)] = rows.entries.as_slice() else {
            return Err(IndexError::DigestConflict);
        };
        if rows.has_more {
            return Err(IndexError::DigestConflict);
        }
        if key.as_slice() != expected.as_slice()? {
            return Err(IndexError::SnapshotUnavailable);
        }
        match SourcePathOwners::decode(*value, budget)? {
            SourcePathOwners::LegacyOwner(owner) => Ok(owner),
            SourcePathOwners::Repositories(_) => Err(IndexError::DigestConflict),
        }
    }

    fn check_candidate_source_row(
        &self,
        cut: &SourceCut,
        repository: &RepoId,
        owner: OwnerKey,
        row: &SourceRecoveryFullFileV1<'_>,
        budget: &mut WorkBudget,
    ) -> Result<StoredObject, IndexError> {
        let reference = self
            .lookup_map_object(cut.owners, &owner_map_key(owner), budget)?
            .ok_or(IndexError::SnapshotUnavailable)?;
        let stored = self.get(reference, budget)?;
        let record =
            SourceRecordOwner::decode_json(&stored.payload, budget, MemoryLifetime::Temporary)?;
        if record.path != row.path
            || record.source_repo_id.as_ref() != Some(repository)
            || record.byte_len != row.byte_len
            || record.language.as_ref().map(|lang| lang.as_str()) != Some(row.language)
            || stored.registration.children.as_slice() != [record.bytes]
        {
            return Err(IndexError::DigestConflict);
        }
        let body = self.get(record.bytes, budget)?;
        if !body.registration.children.is_empty()
            || u64::try_from(body.payload.len()).map_err(|_error| IndexError::ResourceLimited)?
                != row.byte_len
            || candidate_file_sha256(&body.payload, budget)? != row.sha256
        {
            return Err(IndexError::DigestConflict);
        }
        Ok(body)
    }
}

fn candidate_file_sha256(bytes: &[u8], budget: &mut WorkBudget) -> Result<[u8; 32], IndexError> {
    let mut hash = Sha256::new();
    for chunk in bytes.chunks(1024 * 1024) {
        budget.checkpoint()?;
        budget.charge(WorkUsage {
            bytes: u64::try_from(chunk.len()).map_err(|_error| IndexError::ResourceLimited)?,
            ..WorkUsage::default()
        })?;
        hash.update(chunk);
    }
    Ok(hash.finalize().into())
}
