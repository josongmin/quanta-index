//! Repository membership keys share the path index's authenticated source values.

use std::cell::Cell;

use quanta_index_contract::RepoId;
use quanta_index_core::index::{
    IndexError, MapRoot, MapValue, ObjectRef, OwnerKey, SourceChange, WorkBudget,
    ports::{MapDiffRange, MapDiffVisitor, PersistentMapPort},
    validate_source_path_repository_key,
};

use super::{PathPostingValue, decode_owner, decode_posting_value, owner_bytes};
use crate::native::text::TextReadContext;

// A path term is at most 1,024 bytes, so its two-byte length cannot be this tag.
const REPOSITORY_TAG: [u8; 2] = [0xff, 0xff];
const OWNER_BYTES: usize = 32;
const REPOSITORY_HEAD_BYTES: usize = 4;
const REPOSITORY_KEY_BYTES: usize = REPOSITORY_HEAD_BYTES + RepoId::MAX_UTF8_BYTES_V1 + OWNER_BYTES;
const PAGE_ROWS: u32 = 128;

#[derive(Clone, Copy, Eq, PartialEq)]
struct RepositoryOwnerKey {
    bytes: [u8; REPOSITORY_KEY_BYTES],
    len: usize,
}

impl RepositoryOwnerKey {
    fn prefix(repository: Option<&RepoId>) -> Result<Self, IndexError> {
        let repository = repository.map_or("", RepoId::as_str).as_bytes();
        let repository_len =
            u16::try_from(repository.len()).map_err(|_error| IndexError::ResourceLimited)?;
        let len = REPOSITORY_HEAD_BYTES + usize::from(repository_len);
        let mut bytes = [0; REPOSITORY_KEY_BYTES];
        bytes[..2].copy_from_slice(&REPOSITORY_TAG);
        bytes[2..REPOSITORY_HEAD_BYTES].copy_from_slice(&repository_len.to_be_bytes());
        bytes
            .get_mut(REPOSITORY_HEAD_BYTES..len)
            .ok_or(IndexError::ResourceLimited)?
            .copy_from_slice(repository);
        Ok(Self { bytes, len })
    }

    fn with_owner(mut self, owner: OwnerKey) -> Result<Self, IndexError> {
        let len = self.len + OWNER_BYTES;
        self.bytes
            .get_mut(self.len..len)
            .ok_or(IndexError::ResourceLimited)?
            .copy_from_slice(&owner_bytes(owner));
        self.len = len;
        Ok(self)
    }

    fn as_slice(&self) -> &[u8] {
        &self.bytes[..self.len]
    }

    fn from_directory_row(key: &[u8], budget: &mut WorkBudget) -> Result<Self, IndexError> {
        const SOURCE_REPOSITORY_TAG: &[u8] = b"repo\0";
        let invalid = || IndexError::CorruptObject("invalid repository owner directory key".into());
        let Some([0xff, 0xff, high, low]) = key.get(..REPOSITORY_HEAD_BYTES) else {
            return Err(invalid());
        };
        let width = usize::from(u16::from_be_bytes([*high, *low]));
        let len = REPOSITORY_HEAD_BYTES
            .checked_add(width)
            .ok_or_else(invalid)?;
        if width > RepoId::MAX_UTF8_BYTES_V1 || len.checked_add(OWNER_BYTES) != Some(key.len()) {
            return Err(invalid());
        }
        let mut canonical = [0; SOURCE_REPOSITORY_TAG.len() + RepoId::MAX_UTF8_BYTES_V1];
        let (marker, name) = canonical.split_at_mut(SOURCE_REPOSITORY_TAG.len());
        marker.copy_from_slice(SOURCE_REPOSITORY_TAG);
        name.get_mut(..width)
            .ok_or_else(invalid)?
            .copy_from_slice(key.get(REPOSITORY_HEAD_BYTES..len).ok_or_else(invalid)?);
        let canonical_end = SOURCE_REPOSITORY_TAG
            .len()
            .checked_add(width)
            .ok_or_else(invalid)?;
        validate_source_path_repository_key(
            canonical.get(..canonical_end).ok_or_else(invalid)?,
            budget,
        )?;
        let mut bytes = [0; REPOSITORY_KEY_BYTES];
        bytes
            .get_mut(..len)
            .ok_or_else(invalid)?
            .copy_from_slice(key.get(..len).ok_or_else(invalid)?);
        Ok(Self { bytes, len })
    }

    fn end_of_repository(mut self) -> Result<Self, IndexError> {
        let end = self
            .len
            .checked_add(OWNER_BYTES)
            .ok_or(IndexError::ResourceLimited)?;
        self.bytes
            .get_mut(self.len..end)
            .ok_or(IndexError::ResourceLimited)?
            .fill(u8::MAX);
        self.len = end;
        Ok(self)
    }
}

/// Membership in one repository of the pinned Text member. Source owner
/// reference checks remain required for every posting, including foreign hits.
pub(in crate::native) struct RepositoryPostingScope<'a> {
    repository: &'a RepoId,
    directory: MapRoot,
    value: PathPostingValue,
    recent_foreign: Cell<Option<RepositoryOwnerKey>>,
}

impl<'a> RepositoryPostingScope<'a> {
    pub(in crate::native) const fn new(
        repository: &'a RepoId,
        directory: MapRoot,
        value: PathPostingValue,
    ) -> Self {
        Self {
            repository,
            directory,
            value,
            recent_foreign: Cell::new(None),
        }
    }

    pub(in crate::native) fn includes(
        &self,
        owner: OwnerKey,
        source: ObjectRef,
        context: &mut TextReadContext<'_>,
    ) -> Result<bool, IndexError> {
        let selected = RepositoryOwnerKey::prefix(Some(self.repository))?;
        if self.proves_source(selected, owner, source, context)? {
            return Ok(true);
        }
        let unidentified = RepositoryOwnerKey::prefix(None)?;
        if self.proves_source(unidentified, owner, source, context)? {
            return Err(IndexError::InvalidInput(
                "native repo filter requires repository metadata on every selected source record"
                    .into(),
            ));
        }
        let recent = self.recent_foreign.get();
        if let Some(prefix) = recent
            && self.proves_source(prefix, owner, source, context)?
        {
            return Ok(false);
        }
        // A local key miss does not establish foreign membership. Seek one
        // entry per repository, then prove the exact foreign owner and Source.
        let mut after = RepositoryOwnerKey {
            bytes: [u8::MAX; REPOSITORY_KEY_BYTES],
            len: REPOSITORY_TAG.len(),
        };
        loop {
            context.budget.checkpoint()?;
            let page =
                context
                    .maps
                    .scan(self.directory, Some(after.as_slice()), 1, context.budget)?;
            let Some((key, _)) = page.entries.first() else {
                if page.has_more {
                    return Err(IndexError::BackendViolation(
                        "repository directory seek did not advance".into(),
                    ));
                }
                break;
            };
            if page.entries.len() != 1 || key.as_slice() <= after.as_slice() {
                return Err(IndexError::BackendViolation(
                    "repository directory seek returned an invalid page".into(),
                ));
            }
            let prefix = RepositoryOwnerKey::from_directory_row(key.as_slice(), context.budget)?;
            let has_more = page.has_more;
            drop(page);
            if prefix != selected
                && prefix != unidentified
                && Some(prefix) != recent
                && self.proves_source(prefix, owner, source, context)?
            {
                self.recent_foreign.set(Some(prefix));
                return Ok(false);
            }
            if !has_more {
                break;
            }
            after = prefix.end_of_repository()?;
        }
        Err(IndexError::CorruptObject(
            "text owner has no authenticated repository directory membership".into(),
        ))
    }

    fn proves_source(
        &self,
        prefix: RepositoryOwnerKey,
        owner: OwnerKey,
        source: ObjectRef,
        context: &mut TextReadContext<'_>,
    ) -> Result<bool, IndexError> {
        let key = prefix.with_owner(owner)?;
        let Some(value) = context
            .maps
            .lookup(self.directory, key.as_slice(), context.budget)?
        else {
            return Ok(false);
        };
        if decode_posting_value(self.value, &value)? != source {
            return Err(IndexError::CorruptObject(
                "repository owner differs from the selected Source reference".into(),
            ));
        }
        Ok(true)
    }

    pub(in crate::native) fn validate_record(
        &self,
        actual: Option<&RepoId>,
    ) -> Result<(), IndexError> {
        if actual == Some(self.repository) {
            Ok(())
        } else {
            Err(IndexError::CorruptObject(
                "repository owner differs from the selected Source record".into(),
            ))
        }
    }
}

/// Emit exact before/after values even for a same-path move between repositories.
pub(in crate::native) fn visit_repository_owner_edits(
    change: &SourceChange,
    mut emit: impl FnMut(&[u8], Option<ObjectRef>, Option<ObjectRef>) -> Result<(), IndexError>,
) -> Result<(), IndexError> {
    let key = |repository| RepositoryOwnerKey::prefix(repository)?.with_owner(change.owner);
    let prior = change
        .prior
        .as_ref()
        .map(|(source, record)| {
            Ok::<_, IndexError>((key(record.source_repo_id.as_ref())?, *source))
        })
        .transpose()?;
    let next = change
        .next
        .as_ref()
        .map(|(source, record)| {
            Ok::<_, IndexError>((key(record.source_repo_id.as_ref())?, *source))
        })
        .transpose()?;
    if let (Some((prior_key, prior_ref)), Some((next_key, next_ref))) = (&prior, &next)
        && prior_key.as_slice() == next_key.as_slice()
    {
        if prior_ref != next_ref {
            emit(prior_key.as_slice(), Some(*prior_ref), Some(*next_ref))?;
        }
        return Ok(());
    }
    if let Some((key, source)) = prior {
        emit(key.as_slice(), Some(source), None)?;
    }
    if let Some((key, source)) = next {
        emit(key.as_slice(), None, Some(source))?;
    }
    Ok(())
}

struct RepositoryOwnerPage<'a, V> {
    prefix: &'a [u8],
    value: PathPostingValue,
    last_owner: Option<OwnerKey>,
    rows: u32,
    visit: &'a mut V,
}

impl<V> MapDiffVisitor for RepositoryOwnerPage<'_, V>
where
    V: FnMut(OwnerKey, ObjectRef, &mut WorkBudget) -> Result<(), IndexError>,
{
    fn changed(
        &mut self,
        key: &[u8],
        expected: Option<MapValue>,
        next: Option<MapValue>,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        budget.checkpoint()?;
        if self.rows >= PAGE_ROWS || expected.is_some() {
            return Err(IndexError::BackendViolation(
                "repository owner scan has invalid page shape".into(),
            ));
        }
        let owner = key.strip_prefix(self.prefix).ok_or_else(|| {
            IndexError::BackendViolation("repository owner scan crossed its prefix".into())
        })?;
        let owner = decode_owner(owner)?;
        if self.last_owner.is_some_and(|prior| owner <= prior) {
            return Err(IndexError::BackendViolation(
                "repository owner scan repeated or reversed a key".into(),
            ));
        }
        let value = next.ok_or_else(|| {
            IndexError::BackendViolation("repository owner scan omitted its value".into())
        })?;
        (self.visit)(owner, decode_posting_value(self.value, &value)?, budget)?;
        self.last_owner = Some(owner);
        self.rows += 1;
        Ok(())
    }
}

/// Visit only the exact repository prefix. The caller binds each value to the
/// corresponding Source record under the selected SourceCut before using it.
pub(in crate::native) fn visit_repository_owners(
    root: MapRoot,
    repository: Option<&RepoId>,
    value: PathPostingValue,
    maps: &dyn PersistentMapPort,
    budget: &mut WorkBudget,
    mut visit: impl FnMut(OwnerKey, ObjectRef, &mut WorkBudget) -> Result<(), IndexError>,
) -> Result<(), IndexError> {
    let prefix = RepositoryOwnerKey::prefix(repository)?;
    let mut last_owner = None;
    loop {
        budget.checkpoint()?;
        let after = last_owner
            .map(|owner| RepositoryOwnerKey::prefix(repository)?.with_owner(owner))
            .transpose()?;
        let mut page = RepositoryOwnerPage {
            prefix: prefix.as_slice(),
            value,
            last_owner,
            rows: 0,
            visit: &mut visit,
        };
        let has_more = maps.visit_diff(
            MapRoot(None),
            root,
            MapDiffRange {
                prefix: prefix.as_slice(),
                after: after.as_ref().map(RepositoryOwnerKey::as_slice),
                limit: PAGE_ROWS,
            },
            &mut page,
            budget,
        )?;
        if !has_more {
            return budget.checkpoint();
        }
        if page.rows == 0 {
            return Err(IndexError::BackendViolation(
                "repository owner scan did not advance".into(),
            ));
        }
        last_owner = page.last_owner;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quanta_index_core::index::{
        Digest, ProducerId, SourceRecord, SourceRecordOwner, SourceTextAdmission, StableOwnerId,
    };

    #[test]
    fn repository_keys_have_exact_disjoint_prefixes() -> Result<(), IndexError> {
        let owner = OwnerKey {
            producer: ProducerId([0x11; 16]),
            stable_id: StableOwnerId([0x22; 16]),
        };
        let short = RepoId::new("corp-a").expect("canonical repository");
        let long = RepoId::new("corp-aa").expect("canonical repository");
        let prefix = RepositoryOwnerKey::prefix(Some(&short))?;
        assert_eq!(prefix.as_slice(), b"\xff\xff\x00\x06corp-a");
        let long = RepositoryOwnerKey::prefix(Some(&long))?.with_owner(owner)?;
        assert!(!long.as_slice().starts_with(prefix.as_slice()));
        let unknown = RepositoryOwnerKey::prefix(None)?.with_owner(owner)?;
        assert!(!unknown.as_slice().starts_with(prefix.as_slice()));
        let max = RepoId::new("r".repeat(RepoId::MAX_UTF8_BYTES_V1))
            .expect("maximum-length canonical repository");
        let max = RepositoryOwnerKey::prefix(Some(&max))?.with_owner(owner)?;
        assert_eq!(max.as_slice().len(), REPOSITORY_KEY_BYTES);
        assert!(max.as_slice().len() <= super::super::MAX_KEY_BYTES);
        Ok(())
    }

    #[test]
    fn same_path_repository_move_includes_excluded_sources() -> Result<(), IndexError> {
        let owner = OwnerKey {
            producer: ProducerId([0x11; 16]),
            stable_id: StableOwnerId([0x22; 16]),
        };
        let record = |repo| {
            SourceRecordOwner::new_unscoped(SourceRecord {
                path: "same/path.txt".into(),
                bytes: ObjectRef(Digest([0x44; 32])),
                byte_len: 4,
                text: SourceTextAdmission::Excluded,
                source_repo_id: Some(RepoId::new(repo).expect("canonical repository")),
                language: None,
            })
        };
        let prior = ObjectRef(Digest([0x55; 32]));
        let next = ObjectRef(Digest([0x66; 32]));
        let change = SourceChange {
            owner,
            prior: Some((prior, record("corp-a"))),
            next: Some((next, record("corp-b"))),
        };
        let mut edits = Vec::new();
        visit_repository_owner_edits(&change, |key, expected, selected| {
            edits.push((key.to_vec(), expected, selected));
            Ok(())
        })?;
        assert_eq!(edits.len(), 2);
        assert!(edits[0].0.starts_with(b"\xff\xff\x00\x06corp-a"));
        assert_eq!((edits[0].1, edits[0].2), (Some(prior), None));
        assert!(edits[1].0.starts_with(b"\xff\xff\x00\x06corp-b"));
        assert_eq!((edits[1].1, edits[1].2), (None, Some(next)));
        Ok(())
    }
}
