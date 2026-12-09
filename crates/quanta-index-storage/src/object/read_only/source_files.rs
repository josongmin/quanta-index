//! Repository-aware Source readback using the same held immutable reader as
//! offline BOOT. No writer, scratch store or alternate root is constructed.

use super::*;
use quanta_index_core::index::{
    MapPageEntry, MapRoot, MapValue, OwnerKey, RepoId, SourceCut, SourcePathKey, SourcePathOwners,
    SourcePathRepositoryKey, SourceRecord, SourceRecordOwner, owner_from_map_key, owner_map_key,
};

impl FileObjectReader {
    /// Lend exactly one repository/path's authenticated original bytes. Source
    /// revision and complete-census authority remain the caller's responsibility.
    pub fn with_repository_source_file_v1<T>(
        &self,
        cut: &SourceCut,
        repository: &RepoId,
        path: &str,
        budget: &mut WorkBudget,
        visit: impl FnOnce(OwnerKey, &SourceRecord, &[u8], &mut WorkBudget) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        let (owner, reference) =
            self.repository_source_binding_v1(cut, repository, path, budget)?;
        let stored = self.get(reference, budget)?;
        let record =
            SourceRecordOwner::decode_json(&stored.payload, budget, MemoryLifetime::Retained)?;
        if record.path != path
            || record.source_repo_id.as_ref() != Some(repository)
            || stored.registration.children.as_slice() != [record.bytes]
        {
            return Err(IndexError::DigestConflict);
        }
        self.with_source_body_v1(&record, budget, |bytes, budget| {
            visit(owner, &record, bytes, budget)
        })
    }

    /// Visit each selected original owner in canonical owner-map order. The
    /// reverse repo/path lookup must resolve to the same owner and record
    /// reference before its body is lent. An error invalidates the visit.
    pub fn visit_repository_source_files_v1(
        &self,
        cut: &SourceCut,
        budget: &mut WorkBudget,
        mut visit: impl FnMut(&RepoId, &SourceRecord, &[u8], &mut WorkBudget) -> Result<(), IndexError>,
    ) -> Result<u64, IndexError> {
        self.visit_repository_source_records_v1(cut, budget, |_, _, repository, record, budget| {
            self.with_source_body_v1(record, budget, |bytes, budget| {
                visit(repository, record, bytes, budget)
            })
        })
    }

    /// Lend the selected owner and record reference with its authenticated Source record.
    /// The reverse repo/path binding and the record's `bytes` edge are verified.
    /// Body availability, closure integrity and repair authority belong to the caller.
    pub fn visit_repository_source_records_v1(
        &self,
        cut: &SourceCut,
        budget: &mut WorkBudget,
        mut visit: impl FnMut(
            OwnerKey,
            ObjectRef,
            &RepoId,
            &SourceRecord,
            &mut WorkBudget,
        ) -> Result<(), IndexError>,
    ) -> Result<u64, IndexError> {
        self.visit_source_owners_v1(cut, budget, |owner, reference, budget| {
            let stored = self.get(reference, budget)?;
            let record =
                SourceRecordOwner::decode_json(&stored.payload, budget, MemoryLifetime::Temporary)?;
            let repository = record
                .source_repo_id
                .as_ref()
                .ok_or(IndexError::DigestConflict)?;
            if stored.registration.children.as_slice() != [record.bytes] {
                return Err(IndexError::DigestConflict);
            }
            if self.repository_source_binding_v1(cut, repository, &record.path, budget)?
                != (owner, reference)
            {
                return Err(IndexError::DigestConflict);
            }
            visit(owner, reference, repository, &record, budget)
        })
    }

    fn repository_source_binding_v1(
        &self,
        cut: &SourceCut,
        repository: &RepoId,
        path: &str,
        budget: &mut WorkBudget,
    ) -> Result<(OwnerKey, ObjectRef), IndexError> {
        let key = SourcePathKey::copy(path, budget)?;
        let entry = self
            .lookup_map_value_v1(cut.paths, key.as_slice(), budget)?
            .ok_or(IndexError::SnapshotUnavailable)?;
        let SourcePathOwners::Repositories(repositories) = SourcePathOwners::decode(entry, budget)?
        else {
            return Err(IndexError::DigestConflict);
        };
        let key = SourcePathRepositoryKey::new(Some(repository))?;
        let owner = self
            .lookup_map_value_v1(MapRoot(Some(repositories)), key.as_slice()?, budget)?
            .ok_or(IndexError::SnapshotUnavailable)?;
        let SourcePathOwners::LegacyOwner(owner) = SourcePathOwners::decode(owner, budget)? else {
            return Err(IndexError::DigestConflict);
        };
        let reference = self
            .lookup_map_object(cut.owners, &owner_map_key(owner), budget)?
            .ok_or(IndexError::SnapshotUnavailable)?;
        Ok((owner, reference))
    }

    fn with_source_body_v1<T>(
        &self,
        record: &SourceRecord,
        budget: &mut WorkBudget,
        visit: impl FnOnce(&[u8], &mut WorkBudget) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        let body = self.get(record.bytes, budget)?;
        if !body.registration.children.is_empty()
            || u64::try_from(body.payload.len()).map_err(|_| IndexError::ResourceLimited)?
                != record.byte_len
        {
            return Err(IndexError::DigestConflict);
        }
        visit(&body.payload, budget)
    }

    /// Count every original owner from the actual selected Source map. Combine
    /// with unique per-file equality loans to reject an extra or omitted file.
    pub fn source_file_count_v1(
        &self,
        cut: &SourceCut,
        budget: &mut WorkBudget,
    ) -> Result<u64, IndexError> {
        self.visit_source_owners_v1(cut, budget, |_, _, _| Ok(()))
    }

    fn visit_source_owners_v1(
        &self,
        cut: &SourceCut,
        budget: &mut WorkBudget,
        mut visit: impl FnMut(OwnerKey, ObjectRef, &mut WorkBudget) -> Result<(), IndexError>,
    ) -> Result<u64, IndexError> {
        let mut count = 0_u64;
        let mut after: Option<MapPageEntry> = None;
        loop {
            let page = self.scan_map(
                cut.owners,
                after.as_ref().map(|entry| entry.key()).transpose()?,
                128,
                budget,
            )?;
            for (key, value) in &page.entries {
                let owner = owner_from_map_key(key)?;
                let MapValue::Object(reference) = value else {
                    return Err(IndexError::DigestConflict);
                };
                visit(owner, *reference, budget)?;
                count = count.checked_add(1).ok_or(IndexError::ResourceLimited)?;
            }
            if !page.has_more {
                return Ok(count);
            }
            let next = page.cursor().last().ok_or(IndexError::ResourceLimited)?;
            if after
                .as_ref()
                .map(|entry| entry.key())
                .transpose()?
                .is_some_and(|previous| next.key().is_ok_and(|next| next <= previous))
            {
                return Err(IndexError::DigestConflict);
            }
            after = Some(next);
        }
    }
}
