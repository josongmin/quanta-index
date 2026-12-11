//! Canonical, complete repository observation shared by Source scope and recovery.
//!
//! The digest binds the wire bytes. The caller must authenticate the expected
//! digest and Source cut independently before reopening it.

use sha2::{Digest as _, Sha256};
use unicode_normalization::is_nfc;

const WIRE_DOMAIN_V1: &[u8] = b"semantica/source-observation-manifest/v1\0";
const DIGEST_DOMAIN_V1: &[u8] = b"semantica/source-observation-manifest-digest/v1\0";
const COMPLETE_V1: u8 = 1;
pub const MAX_WIRE_BYTES_V1: usize = 64 * 1024 * 1024;
const MAX_PATH_BYTES_V1: usize = 4091;
const MAX_IDENTITY_BYTES_V1: usize = 512;
pub const MAX_INCLUDED_ROWS: usize = 1_000_000;
pub const MAX_EXCLUDED_ROWS: usize = 250_000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceObservationBindingV1 {
    pub repository: String,
    pub revision: String,
    pub source_cut: [u8; 32],
    pub git_head: Option<String>,
    pub git_index: Option<[u8; 32]>,
    pub policy: [u8; 32],
    pub applied_ignore: [u8; 32],
}

/// Stable census identity captured before the target Source cut is published.
pub struct SourceObservationScopeV1 {
    pub repository: String,
    pub revision: String,
    pub git_head: Option<String>,
    pub git_index: Option<[u8; 32]>,
    pub policy: [u8; 32],
    pub applied_ignore: [u8; 32],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceObservationIncludedV1 {
    pub path: String,
    pub language: String,
    pub byte_len: u64,
    pub sha256: [u8; 32],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceObservationEntryKindV1 {
    File,
    DirectoryTree,
    Symlink,
    Special,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceObservationExclusionV1 {
    Hidden,
    SharedSkip,
    ProductionSkip,
    ProductionTest,
    GitIgnored,
    NotIndexed,
    Auxiliary,
    UnsupportedEntry,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceObservationExcludedV1 {
    pub path: String,
    pub kind: SourceObservationEntryKindV1,
    pub reason: SourceObservationExclusionV1,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceObservationErrorV1 {
    MissingManifest,
    MissingAuthority,
    ObservationChanged,
    CandidateSourceMismatch,
    UnsupportedScope,
    ExclusionBudget,
    InvalidIdentity,
    InvalidPath,
    InvalidEntry,
    DuplicatePath,
    OverlappingScope,
    WireTooLarge,
    MalformedWire,
    NoncanonicalWire,
    DigestMismatch,
    ForeignScope,
    ForeignCut,
    ForeignPolicy,
}

impl std::fmt::Display for SourceObservationErrorV1 {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for SourceObservationErrorV1 {}

#[derive(Clone, Copy, Debug)]
pub struct SourceObservationExpectedV1<'a> {
    pub digest: [u8; 32],
    pub repository: &'a str,
    pub revision: &'a str,
    pub source_cut: [u8; 32],
    pub policy: [u8; 32],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceObservationManifestV1 {
    binding: SourceObservationBindingV1,
    included: Vec<SourceObservationIncludedV1>,
    excluded: Vec<SourceObservationExcludedV1>,
    digest: [u8; 32],
    wire_len: usize,
}

/// Validated roster with no publishable wire representation until a cut is bound.
pub struct PreparedSourceObservationManifestV1 {
    inner: SourceObservationManifestV1,
}

impl PreparedSourceObservationManifestV1 {
    /// Final framing length, including the fixed-width cut.
    #[must_use]
    pub fn wire_len_v1(&self) -> usize {
        self.inner.wire_len_v1()
    }

    pub fn bind_cut_v1(
        mut self,
        source_cut: [u8; 32],
    ) -> Result<SourceObservationManifestV1, SourceObservationErrorV1> {
        if source_cut == [0; 32] {
            return Err(SourceObservationErrorV1::MissingAuthority);
        }
        self.inner.binding.source_cut = source_cut;
        let mut hash = Sha256::new();
        hash.update(DIGEST_DOMAIN_V1);
        self.inner
            .visit_wire_parts_v1(|part| {
                hash.update(part);
                Ok::<(), std::convert::Infallible>(())
            })
            .unwrap_or_else(|never| match never {});
        self.inner.digest = hash.finalize().into();
        Ok(self.inner)
    }
}

/// A reopened manifest whose bytes and expected external authority were checked.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedSourceObservationManifestV1 {
    inner: SourceObservationManifestV1,
}

impl VerifiedSourceObservationManifestV1 {
    #[must_use]
    pub fn as_manifest_v1(&self) -> &SourceObservationManifestV1 {
        &self.inner
    }

    #[must_use]
    pub fn binding_v1(&self) -> &SourceObservationBindingV1 {
        self.inner.binding_v1()
    }

    #[must_use]
    pub fn included_v1(&self) -> &[SourceObservationIncludedV1] {
        self.inner.included_v1()
    }

    #[must_use]
    pub fn excluded_v1(&self) -> &[SourceObservationExcludedV1] {
        self.inner.excluded_v1()
    }

    #[must_use]
    pub fn digest_v1(&self) -> [u8; 32] {
        self.inner.digest_v1()
    }

    /// Capacity of the live heap buffers, excluding the inline manifest value.
    #[must_use]
    pub fn retained_backing_bytes_v1(&self) -> Option<usize> {
        let manifest = &self.inner;
        let binding = &manifest.binding;
        let row_backing = manifest
            .included
            .capacity()
            .checked_mul(std::mem::size_of::<SourceObservationIncludedV1>())?
            .checked_add(
                manifest
                    .excluded
                    .capacity()
                    .checked_mul(std::mem::size_of::<SourceObservationExcludedV1>())?,
            )?;
        [
            binding.repository.capacity(),
            binding.revision.capacity(),
            binding.git_head.as_ref().map_or(0, String::capacity),
        ]
        .into_iter()
        .chain(
            manifest
                .included
                .iter()
                .flat_map(|row| [row.path.capacity(), row.language.capacity()]),
        )
        .chain(manifest.excluded.iter().map(|row| row.path.capacity()))
        .try_fold(row_backing, usize::checked_add)
    }
}

impl SourceObservationManifestV1 {
    pub fn seal_v1(
        binding: SourceObservationBindingV1,
        included: Vec<SourceObservationIncludedV1>,
        excluded: Vec<SourceObservationExcludedV1>,
    ) -> Result<Self, SourceObservationErrorV1> {
        let source_cut = binding.source_cut;
        Self::prepare_parts_v1(binding, included, excluded, true)?.bind_cut_v1(source_cut)
    }

    pub fn prepare_v1(
        scope: SourceObservationScopeV1,
        included: Vec<SourceObservationIncludedV1>,
        excluded: Vec<SourceObservationExcludedV1>,
    ) -> Result<PreparedSourceObservationManifestV1, SourceObservationErrorV1> {
        let binding = SourceObservationBindingV1 {
            repository: scope.repository,
            revision: scope.revision,
            source_cut: [0; 32],
            git_head: scope.git_head,
            git_index: scope.git_index,
            policy: scope.policy,
            applied_ignore: scope.applied_ignore,
        };
        Self::prepare_parts_v1(binding, included, excluded, false)
    }

    fn prepare_parts_v1(
        binding: SourceObservationBindingV1,
        included: Vec<SourceObservationIncludedV1>,
        excluded: Vec<SourceObservationExcludedV1>,
        require_cut: bool,
    ) -> Result<PreparedSourceObservationManifestV1, SourceObservationErrorV1> {
        validate_binding_v1(&binding, require_cut)?;
        if included.len() > MAX_INCLUDED_ROWS {
            return Err(SourceObservationErrorV1::WireTooLarge);
        }
        if excluded.len() > MAX_EXCLUDED_ROWS {
            return Err(SourceObservationErrorV1::ExclusionBudget);
        }
        for row in &included {
            validate_path_v1(&row.path)?;
            if !valid_language_v1(&row.language) || row.sha256 == [0; 32] {
                return Err(SourceObservationErrorV1::InvalidEntry);
            }
        }
        for row in &excluded {
            validate_excluded_row_v1(row)?;
        }
        validate_merged_paths_v1(&included, &excluded)?;
        let mut inner = Self {
            binding,
            included,
            excluded,
            digest: [0; 32],
            wire_len: 0,
        };
        let mut byte_count = 0usize;
        inner.visit_wire_parts_v1(|part| {
            byte_count = byte_count
                .checked_add(part.len())
                .ok_or(SourceObservationErrorV1::WireTooLarge)?;
            if byte_count > MAX_WIRE_BYTES_V1 {
                return Err(SourceObservationErrorV1::WireTooLarge);
            }
            Ok(())
        })?;
        inner.wire_len = byte_count;
        Ok(PreparedSourceObservationManifestV1 { inner })
    }

    #[must_use]
    pub fn binding_v1(&self) -> &SourceObservationBindingV1 {
        &self.binding
    }

    #[must_use]
    pub fn included_v1(&self) -> &[SourceObservationIncludedV1] {
        &self.included
    }

    #[must_use]
    pub fn excluded_v1(&self) -> &[SourceObservationExcludedV1] {
        &self.excluded
    }

    #[must_use]
    pub fn digest_v1(&self) -> [u8; 32] {
        self.digest
    }

    #[must_use]
    pub fn wire_len_v1(&self) -> usize {
        self.wire_len
    }

    pub fn encode_v1(&self) -> Result<Vec<u8>, SourceObservationErrorV1> {
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(self.wire_len_v1())
            .map_err(|_| SourceObservationErrorV1::WireTooLarge)?;
        if bytes.capacity() > self.wire_len_v1() {
            return Err(SourceObservationErrorV1::WireTooLarge);
        }
        self.visit_wire_parts_v1(|part| append_v1(&mut bytes, part))?;
        Ok(bytes)
    }

    // Construction bounds every string and row count before framing.
    fn visit_wire_parts_v1<E>(
        &self,
        mut emit: impl FnMut(&[u8]) -> Result<(), E>,
    ) -> Result<(), E> {
        emit(WIRE_DOMAIN_V1)?;
        emit(&[COMPLETE_V1])?;
        emit_string_v1(&mut emit, &self.binding.repository)?;
        emit_string_v1(&mut emit, &self.binding.revision)?;
        emit(&self.binding.source_cut)?;
        match &self.binding.git_head {
            Some(head) => {
                emit(&[1])?;
                emit_string_v1(&mut emit, head)?;
            }
            None => emit(&[0])?,
        }
        match self.binding.git_index {
            Some(index) => {
                emit(&[1])?;
                emit(&index)?;
            }
            None => emit(&[0])?,
        }
        emit(&self.binding.policy)?;
        emit(&self.binding.applied_ignore)?;
        emit(&(self.included.len() as u32).to_be_bytes())?;
        for row in &self.included {
            emit_string_v1(&mut emit, &row.path)?;
            emit_string_v1(&mut emit, &row.language)?;
            emit(&row.byte_len.to_be_bytes())?;
            emit(&row.sha256)?;
        }
        emit(&(self.excluded.len() as u32).to_be_bytes())?;
        for row in &self.excluded {
            emit_string_v1(&mut emit, &row.path)?;
            emit(&[row.kind.as_u8_v1(), row.reason.as_u8_v1()])?;
        }
        Ok(())
    }

    pub fn reopen_v1(
        bytes: &[u8],
        expected: SourceObservationExpectedV1<'_>,
    ) -> Result<VerifiedSourceObservationManifestV1, SourceObservationErrorV1> {
        use SourceObservationErrorV1 as Error;
        if bytes.is_empty() {
            return Err(Error::MissingManifest);
        }
        if bytes.len() > MAX_WIRE_BYTES_V1 {
            return Err(Error::WireTooLarge);
        }
        if expected.digest == [0; 32] || expected.source_cut == [0; 32] {
            return Err(Error::MissingAuthority);
        }
        if digest_bytes_v1(bytes) != expected.digest {
            return Err(Error::DigestMismatch);
        }
        let mut reader = WireReaderV1::new(bytes);
        if reader.take_v1(WIRE_DOMAIN_V1.len())? != WIRE_DOMAIN_V1
            || reader.byte_v1()? != COMPLETE_V1
        {
            return Err(Error::MalformedWire);
        }
        let binding = SourceObservationBindingV1 {
            repository: reader.string_v1(MAX_IDENTITY_BYTES_V1)?,
            revision: reader.string_v1(MAX_IDENTITY_BYTES_V1)?,
            source_cut: reader.hash_v1()?,
            git_head: match reader.byte_v1()? {
                0 => None,
                1 => Some(reader.string_v1(128)?),
                _ => return Err(Error::MalformedWire),
            },
            git_index: match reader.byte_v1()? {
                0 => None,
                1 => Some(reader.hash_v1()?),
                _ => return Err(Error::MalformedWire),
            },
            policy: reader.hash_v1()?,
            applied_ignore: reader.hash_v1()?,
        };
        if binding.repository != expected.repository || binding.revision != expected.revision {
            return Err(Error::ForeignScope);
        }
        if binding.source_cut != expected.source_cut {
            return Err(Error::ForeignCut);
        }
        if binding.policy != expected.policy {
            return Err(Error::ForeignPolicy);
        }
        let included_count = reader.u32_v1()? as usize;
        if included_count > MAX_INCLUDED_ROWS || included_count > reader.remaining_v1() / 48 {
            return Err(Error::WireTooLarge);
        }
        let mut included = Vec::new();
        included
            .try_reserve_exact(included_count)
            .map_err(|_| Error::WireTooLarge)?;
        for _ in 0..included_count {
            included.push(SourceObservationIncludedV1 {
                path: reader.string_v1(MAX_PATH_BYTES_V1)?,
                language: reader.string_v1(128)?,
                byte_len: reader.u64_v1()?,
                sha256: reader.hash_v1()?,
            });
        }
        let excluded_count = reader.u32_v1()? as usize;
        if excluded_count > MAX_EXCLUDED_ROWS || excluded_count > reader.remaining_v1() / 6 {
            return Err(Error::ExclusionBudget);
        }
        let mut excluded = Vec::new();
        excluded
            .try_reserve_exact(excluded_count)
            .map_err(|_| Error::ExclusionBudget)?;
        for _ in 0..excluded_count {
            excluded.push(SourceObservationExcludedV1 {
                path: reader.string_v1(MAX_PATH_BYTES_V1)?,
                kind: SourceObservationEntryKindV1::from_u8_v1(reader.byte_v1()?)?,
                reason: SourceObservationExclusionV1::from_u8_v1(reader.byte_v1()?)?,
            });
        }
        if !reader.finished_v1() {
            return Err(Error::MalformedWire);
        }
        let manifest = Self::seal_v1(binding, included, excluded)?;
        if manifest.digest != expected.digest {
            return Err(Error::NoncanonicalWire);
        }
        Ok(VerifiedSourceObservationManifestV1 { inner: manifest })
    }
}

fn validate_binding_v1(
    binding: &SourceObservationBindingV1,
    require_cut: bool,
) -> Result<(), SourceObservationErrorV1> {
    use SourceObservationErrorV1 as Error;
    if !valid_identity_v1(&binding.repository, MAX_IDENTITY_BYTES_V1)
        || !valid_identity_v1(&binding.revision, MAX_IDENTITY_BYTES_V1)
    {
        return Err(Error::InvalidIdentity);
    }
    if binding.policy == [0; 32] || (require_cut && binding.source_cut == [0; 32]) {
        return Err(Error::MissingAuthority);
    }
    validate_source_observation_git_identity_v1(
        binding.git_head.as_deref(),
        binding.git_index.as_ref(),
        &binding.applied_ignore,
    )
}

/// Validate the Git identities shared by first-FD issuance and reopen.
/// Absent HEAD or index is represented by `None`. An observed empty ignore
/// ruleset still has a digest. Zero identities carry no authority.
pub fn validate_source_observation_git_identity_v1(
    git_head: Option<&str>,
    git_index: Option<&[u8; 32]>,
    applied_ignore: &[u8; 32],
) -> Result<(), SourceObservationErrorV1> {
    use SourceObservationErrorV1 as Error;
    if *applied_ignore == [0; 32] || git_index == Some(&[0; 32]) {
        return Err(Error::MissingAuthority);
    }
    if let Some(head) = git_head {
        if !(head.len() == 40 || head.len() == 64)
            || !head
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(Error::InvalidIdentity);
        }
        if head.bytes().all(|byte| byte == b'0') {
            return Err(Error::MissingAuthority);
        }
    }
    Ok(())
}

fn valid_identity_v1(value: &str, max_bytes: usize) -> bool {
    !value.is_empty()
        && value.len() <= max_bytes
        && !value.chars().any(char::is_control)
        && is_nfc(value)
}

fn valid_language_v1(value: &str) -> bool {
    value.len() <= 128
        && value.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || matches!(byte, b'-' | b'_' | b'+')
        })
}

fn validate_excluded_row_v1(
    row: &SourceObservationExcludedV1,
) -> Result<(), SourceObservationErrorV1> {
    use SourceObservationEntryKindV1 as Kind;
    use SourceObservationExclusionV1 as Reason;

    validate_path_v1(&row.path)?;
    let compatible = match row.reason {
        Reason::ProductionTest | Reason::NotIndexed | Reason::Auxiliary => row.kind == Kind::File,
        Reason::UnsupportedEntry => matches!(row.kind, Kind::Symlink | Kind::Special),
        Reason::Hidden | Reason::SharedSkip | Reason::ProductionSkip | Reason::GitIgnored => true,
    };
    if !compatible {
        return Err(SourceObservationErrorV1::InvalidEntry);
    }
    Ok(())
}

fn validate_path_v1(path: &str) -> Result<(), SourceObservationErrorV1> {
    if !path_is_representable(path) {
        return Err(SourceObservationErrorV1::InvalidPath);
    }
    Ok(())
}

pub fn path_is_representable(path: &str) -> bool {
    !(path.is_empty()
        || path.len() > MAX_PATH_BYTES_V1
        || path.starts_with('/')
        || path.chars().any(char::is_control)
        || (path.as_bytes().get(1) == Some(&b':')
            && path.as_bytes().first().is_some_and(u8::is_ascii_alphabetic))
        || path.contains('\\')
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == ".."))
}

fn validate_merged_paths_v1<'a>(
    included: &'a [SourceObservationIncludedV1],
    excluded: &'a [SourceObservationExcludedV1],
) -> Result<(), SourceObservationErrorV1> {
    use SourceObservationErrorV1 as Error;
    for pair in included.windows(2) {
        if pair[0].path >= pair[1].path {
            return Err(if pair[0].path == pair[1].path {
                Error::DuplicatePath
            } else {
                Error::NoncanonicalWire
            });
        }
    }
    for pair in excluded.windows(2) {
        if pair[0].path >= pair[1].path {
            return Err(if pair[0].path == pair[1].path {
                Error::DuplicatePath
            } else {
                Error::NoncanonicalWire
            });
        }
    }
    let (mut left, mut right) = (0, 0);
    let mut previous: Option<&str> = None;
    while left < included.len() || right < excluded.len() {
        let take_included = right == excluded.len()
            || (left < included.len() && included[left].path <= excluded[right].path);
        let path = if take_included {
            let path = included[left].path.as_str();
            left += 1;
            path
        } else {
            let row = &excluded[right];
            right += 1;
            row.path.as_str()
        };
        if previous.is_some_and(|prior| prior == path) {
            return Err(Error::DuplicatePath);
        }
        let ancestor_is_entry = path.match_indices('/').any(|(end, _)| {
            let ancestor = &path[..end];
            included
                .binary_search_by(|row| row.path.as_str().cmp(ancestor))
                .is_ok()
                || excluded
                    .binary_search_by(|row| row.path.as_str().cmp(ancestor))
                    .is_ok()
        });
        if ancestor_is_entry {
            return Err(Error::OverlappingScope);
        }
        previous = Some(path);
    }
    Ok(())
}

fn append_v1(bytes: &mut Vec<u8>, part: &[u8]) -> Result<(), SourceObservationErrorV1> {
    let next = bytes
        .len()
        .checked_add(part.len())
        .ok_or(SourceObservationErrorV1::WireTooLarge)?;
    if next > MAX_WIRE_BYTES_V1 {
        return Err(SourceObservationErrorV1::WireTooLarge);
    }
    bytes
        .try_reserve(part.len())
        .map_err(|_| SourceObservationErrorV1::WireTooLarge)?;
    bytes.extend_from_slice(part);
    Ok(())
}

fn emit_string_v1<E>(
    emit: &mut impl FnMut(&[u8]) -> Result<(), E>,
    value: &str,
) -> Result<(), E> {
    emit(&(value.len() as u32).to_be_bytes())?;
    emit(value.as_bytes())
}

fn digest_bytes_v1(bytes: &[u8]) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(DIGEST_DOMAIN_V1);
    hash.update(bytes);
    hash.finalize().into()
}

struct WireReaderV1<'a> {
    remaining: &'a [u8],
}

impl<'a> WireReaderV1<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { remaining: bytes }
    }

    fn take_v1(&mut self, count: usize) -> Result<&'a [u8], SourceObservationErrorV1> {
        let (head, tail) = self
            .remaining
            .split_at_checked(count)
            .ok_or(SourceObservationErrorV1::MalformedWire)?;
        self.remaining = tail;
        Ok(head)
    }

    fn byte_v1(&mut self) -> Result<u8, SourceObservationErrorV1> {
        Ok(self.take_v1(1)?[0])
    }

    fn u32_v1(&mut self) -> Result<u32, SourceObservationErrorV1> {
        Ok(u32::from_be_bytes(
            self.take_v1(4)?
                .try_into()
                .map_err(|_| SourceObservationErrorV1::MalformedWire)?,
        ))
    }

    fn u64_v1(&mut self) -> Result<u64, SourceObservationErrorV1> {
        Ok(u64::from_be_bytes(
            self.take_v1(8)?
                .try_into()
                .map_err(|_| SourceObservationErrorV1::MalformedWire)?,
        ))
    }

    fn hash_v1(&mut self) -> Result<[u8; 32], SourceObservationErrorV1> {
        self.take_v1(32)?
            .try_into()
            .map_err(|_| SourceObservationErrorV1::MalformedWire)
    }

    fn string_v1(&mut self, max_bytes: usize) -> Result<String, SourceObservationErrorV1> {
        let count = self.u32_v1()? as usize;
        if count > max_bytes {
            return Err(SourceObservationErrorV1::MalformedWire);
        }
        let text = std::str::from_utf8(self.take_v1(count)?)
            .map_err(|_| SourceObservationErrorV1::MalformedWire)?;
        Ok(text.to_owned())
    }

    fn finished_v1(&self) -> bool {
        self.remaining.is_empty()
    }

    fn remaining_v1(&self) -> usize {
        self.remaining.len()
    }
}

impl SourceObservationEntryKindV1 {
    fn as_u8_v1(self) -> u8 {
        match self {
            Self::File => 0,
            Self::DirectoryTree => 1,
            Self::Symlink => 2,
            Self::Special => 3,
        }
    }

    fn from_u8_v1(value: u8) -> Result<Self, SourceObservationErrorV1> {
        match value {
            0 => Ok(Self::File),
            1 => Ok(Self::DirectoryTree),
            2 => Ok(Self::Symlink),
            3 => Ok(Self::Special),
            _ => Err(SourceObservationErrorV1::MalformedWire),
        }
    }
}

impl SourceObservationExclusionV1 {
    fn as_u8_v1(self) -> u8 {
        match self {
            Self::Hidden => 0,
            Self::SharedSkip => 1,
            Self::ProductionSkip => 2,
            Self::ProductionTest => 3,
            Self::GitIgnored => 4,
            Self::NotIndexed => 5,
            Self::Auxiliary => 6,
            Self::UnsupportedEntry => 7,
        }
    }

    fn from_u8_v1(value: u8) -> Result<Self, SourceObservationErrorV1> {
        match value {
            0 => Ok(Self::Hidden),
            1 => Ok(Self::SharedSkip),
            2 => Ok(Self::ProductionSkip),
            3 => Ok(Self::ProductionTest),
            4 => Ok(Self::GitIgnored),
            5 => Ok(Self::NotIndexed),
            6 => Ok(Self::Auxiliary),
            7 => Ok(Self::UnsupportedEntry),
            _ => Err(SourceObservationErrorV1::MalformedWire),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding_v1() -> SourceObservationBindingV1 {
        SourceObservationBindingV1 {
            repository: "repo".into(),
            revision: "revision".into(),
            source_cut: [1; 32],
            git_head: Some("a".repeat(40)),
            git_index: Some([2; 32]),
            policy: [3; 32],
            applied_ignore: [4; 32],
        }
    }

    fn source_v1(path: &str, body: u8) -> SourceObservationIncludedV1 {
        SourceObservationIncludedV1 {
            path: path.into(),
            language: "rust".into(),
            byte_len: 1,
            sha256: [body; 32],
        }
    }

    fn excluded_v1(path: &str, kind: SourceObservationEntryKindV1) -> SourceObservationExcludedV1 {
        SourceObservationExcludedV1 {
            path: path.into(),
            kind,
            reason: SourceObservationExclusionV1::GitIgnored,
        }
    }

    fn expected_v1<'a>(digest: [u8; 32]) -> SourceObservationExpectedV1<'a> {
        SourceObservationExpectedV1 {
            digest,
            repository: "repo",
            revision: "revision",
            source_cut: [1; 32],
            policy: [3; 32],
        }
    }

    #[test]
    fn sealed_manifest_reopens_with_same_cut_and_complete_rows_v1() {
        let sealed = SourceObservationManifestV1::seal_v1(
            binding_v1(),
            vec![source_v1("src/a.rs", 5), source_v1("src/z.rs", 6)],
            vec![excluded_v1("target", SourceObservationEntryKindV1::DirectoryTree)],
        )
        .unwrap();
        let bytes = sealed.encode_v1().unwrap();
        assert_eq!(sealed.wire_len_v1(), bytes.len());
        assert_eq!(bytes.len(), 376);
        assert_eq!(sealed.digest_v1(), [
            0x0a, 0x6c, 0x2a, 0x07, 0x4a, 0x9a, 0xc2, 0x32,
            0x9b, 0x68, 0xdb, 0x07, 0xd6, 0xde, 0xf0, 0xf5,
            0x4a, 0xb5, 0xbb, 0xa5, 0x8c, 0x90, 0x5d, 0x0d,
            0xad, 0x32, 0x11, 0xeb, 0x85, 0xf0, 0x10, 0xfa,
        ]);
        let reopened =
            SourceObservationManifestV1::reopen_v1(&bytes, expected_v1(sealed.digest_v1()))
                .unwrap();
        assert_eq!(reopened.as_manifest_v1(), &sealed);
        assert_eq!(reopened.included_v1()[0].path, "src/a.rs");
        assert_eq!(reopened.excluded_v1()[0].path, "target");
        assert_eq!(
            reopened.retained_backing_bytes_v1(),
            Some(
                2 * std::mem::size_of::<SourceObservationIncludedV1>()
                    + std::mem::size_of::<SourceObservationExcludedV1>()
                    + "repo".len()
                    + "revision".len()
                    + 40
                    + "src/a.rsrustsrc/z.rsrusttarget".len()
            )
        );
    }

    #[test]
    fn complete_roster_is_checked_before_cut_and_preserves_canonical_bytes_v1() {
        let scope = || {
            let binding = binding_v1();
            SourceObservationScopeV1 {
                repository: binding.repository,
                revision: binding.revision,
                git_head: binding.git_head,
                git_index: binding.git_index,
                policy: binding.policy,
                applied_ignore: binding.applied_ignore,
            }
        };
        let rows = || vec![source_v1("src/a.rs", 5), source_v1("src/z.rs", 6)];
        let exclusions = || vec![excluded_v1("target", SourceObservationEntryKindV1::DirectoryTree)];
        assert!(matches!(
            SourceObservationManifestV1::prepare_v1(
                scope(),
                vec![source_v1("target/nested.rs", 5)],
                exclusions(),
            ),
            Err(SourceObservationErrorV1::OverlappingScope)
        ));
        let prepared = SourceObservationManifestV1::prepare_v1(scope(), rows(), exclusions())
            .unwrap();
        assert_eq!(
            prepared.bind_cut_v1([0; 32]),
            Err(SourceObservationErrorV1::MissingAuthority)
        );
        let prepared = SourceObservationManifestV1::prepare_v1(scope(), rows(), exclusions())
            .unwrap();
        let v1 = SourceObservationManifestV1::seal_v1(binding_v1(), rows(), exclusions()).unwrap();
        let wire_len = prepared.wire_len_v1();
        let bound = prepared.bind_cut_v1(v1.binding_v1().source_cut).unwrap();
        let encoded = bound.encode_v1().unwrap();
        assert_eq!(encoded.len(), wire_len);
        assert_eq!(bound.digest_v1(), v1.digest_v1());
        assert_eq!(encoded, v1.encode_v1().unwrap());
    }

    #[test]
    fn duplicate_and_excluded_subtree_are_rejected_v1() {
        assert_eq!(
            SourceObservationManifestV1::seal_v1(
                binding_v1(),
                vec![source_v1("a.rs", 5)],
                vec![excluded_v1("a.rs", SourceObservationEntryKindV1::File)],
            ),
            Err(SourceObservationErrorV1::DuplicatePath)
        );
        assert_eq!(
            SourceObservationManifestV1::seal_v1(
                binding_v1(),
                vec![source_v1("target/a.rs", 5)],
                vec![excluded_v1(
                    "target",
                    SourceObservationEntryKindV1::DirectoryTree,
                )],
            ),
            Err(SourceObservationErrorV1::OverlappingScope)
        );
        let sibling = SourceObservationManifestV1::seal_v1(
            binding_v1(),
            vec![source_v1("target-/a.rs", 5)],
            vec![excluded_v1(
                "target",
                SourceObservationEntryKindV1::DirectoryTree,
            )],
        );
        assert!(sibling.is_ok());
    }

    #[test]
    fn ancestor_overlap_survives_intervening_sibling_v1() {
        assert_eq!(
            SourceObservationManifestV1::seal_v1(
                binding_v1(),
                vec![source_v1("target-/a.rs", 6), source_v1("target/a.rs", 5)],
                vec![excluded_v1(
                    "target",
                    SourceObservationEntryKindV1::DirectoryTree,
                )],
            ),
            Err(SourceObservationErrorV1::OverlappingScope)
        );
    }

    #[test]
    fn exclusion_reason_must_match_the_observed_entry_kind_v1() {
        use SourceObservationEntryKindV1 as Kind;
        use SourceObservationExclusionV1 as Reason;

        let rows = vec![
            SourceObservationExcludedV1 {
                path: "cache".into(),
                kind: Kind::DirectoryTree,
                reason: Reason::GitIgnored,
            },
            SourceObservationExcludedV1 {
                path: "template.jsp".into(),
                kind: Kind::File,
                reason: Reason::Auxiliary,
            },
            SourceObservationExcludedV1 {
                path: "unsupported".into(),
                kind: Kind::Symlink,
                reason: Reason::UnsupportedEntry,
            },
        ];
        let valid =
            SourceObservationManifestV1::seal_v1(binding_v1(), vec![], rows).unwrap();
        let bytes = valid.encode_v1().unwrap();
        let reopened =
            SourceObservationManifestV1::reopen_v1(&bytes, expected_v1(valid.digest_v1()))
                .unwrap();
        assert_eq!(reopened.excluded_v1(), valid.excluded_v1());

        for reason in [
            Reason::ProductionTest,
            Reason::NotIndexed,
            Reason::Auxiliary,
            Reason::UnsupportedEntry,
        ] {
            let mut forged = valid.clone();
            forged.excluded[0].reason = reason;
            assert_eq!(
                SourceObservationManifestV1::seal_v1(
                    forged.binding.clone(),
                    vec![],
                    forged.excluded.clone(),
                ),
                Err(SourceObservationErrorV1::InvalidEntry)
            );

            let bytes = forged.encode_v1().unwrap();
            assert_eq!(
                SourceObservationManifestV1::reopen_v1(
                    &bytes,
                    expected_v1(digest_bytes_v1(&bytes)),
                ),
                Err(SourceObservationErrorV1::InvalidEntry)
            );
        }
    }

    #[test]
    fn malformed_path_is_rejected_v1() {
        for path in ["", "/a", "a//b", "a/./b", "a/../b", "a\\b", "a\0b"] {
            assert_eq!(
                SourceObservationManifestV1::seal_v1(
                    binding_v1(),
                    vec![source_v1(path, 5)],
                    vec![],
                ),
                Err(SourceObservationErrorV1::InvalidPath),
                "{path:?}"
            );
        }
    }

    #[test]
    fn missing_git_identity_refuses_sealing_and_reopen_v1() {
        let edits: [fn(&mut SourceObservationBindingV1); 3] = [
            |binding| binding.applied_ignore = [0; 32],
            |binding| binding.git_index = Some([0; 32]),
            |binding| binding.git_head = Some("0".repeat(40)),
        ];
        for edit in edits {
            let mut forged =
                SourceObservationManifestV1::seal_v1(binding_v1(), vec![], vec![]).unwrap();
            edit(&mut forged.binding);
            assert_eq!(
                SourceObservationManifestV1::seal_v1(forged.binding.clone(), vec![], vec![]),
                Err(SourceObservationErrorV1::MissingAuthority)
            );
            let bytes = forged.encode_v1().unwrap();
            assert_eq!(
                SourceObservationManifestV1::reopen_v1(
                    &bytes,
                    expected_v1(digest_bytes_v1(&bytes)),
                ),
                Err(SourceObservationErrorV1::MissingAuthority)
            );
        }

        let mut absent = binding_v1();
        absent.git_head = None;
        absent.git_index = None;
        let admitted = SourceObservationManifestV1::seal_v1(absent, vec![], vec![]).unwrap();
        let bytes = admitted.encode_v1().unwrap();
        let reopened =
            SourceObservationManifestV1::reopen_v1(&bytes, expected_v1(admitted.digest_v1()))
                .unwrap();
        assert_eq!(reopened.binding_v1().git_head, None);
        assert_eq!(reopened.binding_v1().git_index, None);
    }

    #[test]
    fn reopen_rejects_digest_scope_and_noncanonical_order_v1() {
        let sealed = SourceObservationManifestV1::seal_v1(
            binding_v1(),
            vec![source_v1("a.rs", 5), source_v1("b.rs", 6)],
            vec![],
        )
        .unwrap();
        let mut bytes = sealed.encode_v1().unwrap();
        bytes.push(0);
        assert_eq!(
            SourceObservationManifestV1::reopen_v1(&bytes, expected_v1(sealed.digest_v1())),
            Err(SourceObservationErrorV1::DigestMismatch)
        );
        let bytes = sealed.encode_v1().unwrap();
        let mut foreign = expected_v1(sealed.digest_v1());
        foreign.source_cut = [8; 32];
        assert_eq!(
            SourceObservationManifestV1::reopen_v1(&bytes, foreign),
            Err(SourceObservationErrorV1::ForeignCut)
        );
        let mut foreign = expected_v1(sealed.digest_v1());
        foreign.repository = "other-repo";
        assert_eq!(
            SourceObservationManifestV1::reopen_v1(&bytes, foreign),
            Err(SourceObservationErrorV1::ForeignScope)
        );
        let mut foreign = expected_v1(sealed.digest_v1());
        foreign.policy = [8; 32];
        assert_eq!(
            SourceObservationManifestV1::reopen_v1(&bytes, foreign),
            Err(SourceObservationErrorV1::ForeignPolicy)
        );
        let mut reversed = sealed.clone();
        reversed.included.reverse();
        let bytes = reversed.encode_v1().unwrap();
        assert_eq!(
            SourceObservationManifestV1::reopen_v1(&bytes, expected_v1(digest_bytes_v1(&bytes))),
            Err(SourceObservationErrorV1::NoncanonicalWire)
        );
        assert_eq!(
            SourceObservationManifestV1::reopen_v1(&[], expected_v1(sealed.digest_v1())),
            Err(SourceObservationErrorV1::MissingManifest)
        );
    }

    #[test]
    fn exclusion_count_budget_rejects_before_encoding_v1() {
        let exclusions = (0..=MAX_EXCLUDED_ROWS)
            .map(|index| {
                excluded_v1(
                    &format!("skip{index:06}"),
                    SourceObservationEntryKindV1::File,
                )
            })
            .collect();
        assert_eq!(
            SourceObservationManifestV1::seal_v1(binding_v1(), vec![], exclusions),
            Err(SourceObservationErrorV1::ExclusionBudget)
        );
    }
}
