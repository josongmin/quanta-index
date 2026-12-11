use std::fs::File;

use quanta_index_contract::{
    index::Digest,
    native_protected_text_grant_v1::{
        MAX_PROTECTED_TEXT_GRANT_BYTES_V1, NativeProtectedTextGrantV1,
        native_protected_text_grant_name_v1, native_protected_text_observation_name_v1,
    },
    native_protocol::NativeProtectedTextReadScopeV1,
    source_observation_manifest_v1::{
        MAX_WIRE_BYTES_V1, SourceObservationExpectedV1, SourceObservationManifestV1,
        VerifiedSourceObservationManifestV1,
    },
};
use quanta_index_core::index::{IndexError, MemoryLease, MemoryLifetime, WorkBudget, WorkUsage};

use super::super::precommit_inherited::NativeInstalledProtectedTextReadV2;
use super::read_original;

struct ReadBinding<'a> {
    config_digest: Digest,
    installation_scope: Digest,
    uid: u32,
    scope: &'a NativeProtectedTextReadScopeV1,
    source_cut: Digest,
}

pub(super) fn read_authorized(
    registry: &File,
    owner: u32,
    request: &NativeInstalledProtectedTextReadV2<'_>,
    budget: &mut WorkBudget,
) -> Result<(VerifiedSourceObservationManifestV1, MemoryLease), IndexError> {
    if request.scope.view != request.selected.identity {
        return Err(IndexError::SnapshotUnavailable);
    }
    let source_cut = request
        .selected
        .source
        .input_context_digest()
        .map_err(|_| IndexError::DigestConflict)?;
    read_grant(
        registry,
        owner,
        &ReadBinding {
            config_digest: request.config_digest,
            installation_scope: request.installation_scope,
            uid: request.uid,
            scope: request.scope,
            source_cut,
        },
        budget,
    )
}

fn read_grant(
    registry: &File,
    owner: u32,
    binding: &ReadBinding<'_>,
    budget: &mut WorkBudget,
) -> Result<(VerifiedSourceObservationManifestV1, MemoryLease), IndexError> {
    let name = native_protected_text_grant_name_v1(binding.uid, binding.scope)
        .map_err(|_| IndexError::DigestConflict)?;
    let (observation, _grant_memory) = read_original(
        registry,
        owner,
        (&name, MAX_PROTECTED_TEXT_GRANT_BYTES_V1),
        budget,
        |bytes, budget| {
            let grant: NativeProtectedTextGrantV1 =
                serde_json::from_slice(bytes).map_err(|_| IndexError::FenceLost)?;
            if grant.q_config_sha256 != binding.config_digest
                || grant.installation_scope != binding.installation_scope
                || grant.query_uid != binding.uid
                || &grant.scope != binding.scope
                || grant.source_cut != binding.source_cut
                || grant.observation_digest.0 == [0; 32]
                || grant.observation_policy.0 == [0; 32]
            {
                return Err(IndexError::FenceLost);
            }
            let name = native_protected_text_observation_name_v1(grant.observation_digest);
            let (verified, _wire_memory) = read_original(
                registry,
                owner,
                (&name, MAX_WIRE_BYTES_V1),
                budget,
                |bytes, budget| {
                    let length =
                        u64::try_from(bytes.len()).map_err(|_| IndexError::ResourceLimited)?;
                    let backing = length
                        .checked_mul(8)
                        .and_then(|bytes| bytes.checked_add(4096))
                        .ok_or(IndexError::ResourceLimited)?;
                    let memory = budget
                        .reserve_memory(backing, MemoryLifetime::Temporary)?
                        .ok_or(IndexError::ResourceLimited)?;
                    budget.charge(WorkUsage {
                        bytes: length,
                        ..WorkUsage::default()
                    })?;
                    let manifest = SourceObservationManifestV1::reopen_v1(
                        bytes,
                        SourceObservationExpectedV1 {
                            digest: grant.observation_digest.0,
                            repository: binding.scope.repository.as_str(),
                            revision: binding.scope.revision.as_str(),
                            source_cut: binding.source_cut.0,
                            policy: grant.observation_policy.0,
                        },
                    )
                    .map_err(|_| IndexError::FenceLost)?;
                    Ok((manifest, memory))
                },
            )?;
            Ok(verified)
        },
    )?;
    Ok(observation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use quanta_index_contract::{
        RepoId, RevisionId,
        index::{CollectionId, SlotId, TenantId, ViewRef, WorkspaceKey, WorktreeId},
        source_observation_manifest_v1::{SourceObservationBindingV1, SourceObservationIncludedV1},
    };
    use quanta_index_core::index::{MemoryLeaseOwner, MemoryScope, MemoryScopePort, WorkLimits};
    use std::{
        fs,
        os::unix::fs::{MetadataExt, PermissionsExt},
        path::Path,
        sync::Arc,
        time::{Duration, Instant},
    };

    struct FixtureMemory;

    impl MemoryLeaseOwner for FixtureMemory {
        fn release(&self, _bytes: u64) {}
    }

    impl MemoryScopePort for FixtureMemory {
        fn reserve(
            &self,
            bytes: u64,
            _lifetime: MemoryLifetime,
        ) -> Result<MemoryLease, IndexError> {
            Ok(MemoryLease::new(bytes, Arc::new(Self)))
        }
    }

    fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        fs::write(path, bytes)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))
    }

    #[test]
    fn installed_text_grant_requires_the_original_peer_scope_cut_and_observation()
    -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o700))?;
        let registry = File::open(directory.path())?;
        let owner = registry.metadata()?.uid();
        let scope = NativeProtectedTextReadScopeV1 {
            view: ViewRef {
                workspace: WorkspaceKey {
                    tenant: TenantId([1; 16]),
                    collection: CollectionId([2; 16]),
                    worktree: WorktreeId([3; 16]),
                    slot: SlotId([4; 16]),
                },
                epoch: 1,
                sequence: 2,
                digest: Digest([5; 32]),
            },
            repository: RepoId::new("repo")?,
            revision: RevisionId::new("revision")?,
        };
        let binding = ReadBinding {
            config_digest: Digest([6; 32]),
            installation_scope: Digest([7; 32]),
            uid: 42,
            scope: &scope,
            source_cut: Digest([8; 32]),
        };
        let policy = Digest([9; 32]);
        let manifest = SourceObservationManifestV1::seal_v1(
            SourceObservationBindingV1 {
                repository: scope.repository.as_str().into(),
                revision: scope.revision.as_str().into(),
                source_cut: binding.source_cut.0,
                git_head: None,
                git_index: None,
                policy: policy.0,
                applied_ignore: [10; 32],
            },
            vec![SourceObservationIncludedV1 {
                path: "src/lib.rs".into(),
                language: "rust".into(),
                byte_len: 4,
                sha256: [11; 32],
            }],
            Vec::new(),
        )?;
        let mut grant = NativeProtectedTextGrantV1 {
            q_config_sha256: binding.config_digest,
            installation_scope: binding.installation_scope,
            query_uid: binding.uid,
            scope: scope.clone(),
            source_cut: binding.source_cut,
            observation_digest: Digest(manifest.digest_v1()),
            observation_policy: policy,
        };
        let grant_path = directory
            .path()
            .join(native_protected_text_grant_name_v1(binding.uid, &scope)?);
        let observation_path = directory
            .path()
            .join(native_protected_text_observation_name_v1(
                grant.observation_digest,
            ));
        let read = |binding: &ReadBinding<'_>| {
            let mut budget = WorkBudget::new(
                WorkLimits {
                    reads: 32,
                    writes: 0,
                    bytes: 64 * 1024,
                    mutations: 0,
                },
                Instant::now() + Duration::from_secs(5),
            );
            budget.bind_memory_scope(Some(MemoryScope::new(Arc::new(FixtureMemory))));
            read_grant(&registry, owner, binding, &mut budget)
        };
        let write_grant = |grant: &NativeProtectedTextGrantV1| -> anyhow::Result<()> {
            write_private(&grant_path, &serde_json::to_vec(grant)?)?;
            Ok(())
        };

        assert!(matches!(
            read(&binding),
            Err(IndexError::SnapshotUnavailable)
        ));
        write_grant(&grant)?;
        assert!(matches!(
            read(&binding),
            Err(IndexError::SnapshotUnavailable)
        ));
        write_private(&observation_path, &manifest.encode_v1()?)?;
        assert_eq!(read(&binding)?.0.digest_v1(), manifest.digest_v1());

        let foreign_uid = ReadBinding { uid: 43, ..binding };
        assert!(matches!(
            read(&foreign_uid),
            Err(IndexError::SnapshotUnavailable)
        ));
        fs::remove_file(&observation_path)?;
        grant.query_uid = foreign_uid.uid;
        write_grant(&grant)?;
        assert!(matches!(read(&binding), Err(IndexError::FenceLost)));
        grant.query_uid = binding.uid;
        grant.source_cut = Digest([12; 32]);
        write_grant(&grant)?;
        assert!(matches!(read(&binding), Err(IndexError::FenceLost)));
        grant.source_cut = binding.source_cut;
        grant.scope.view.sequence += 1;
        write_grant(&grant)?;
        assert!(matches!(read(&binding), Err(IndexError::FenceLost)));
        grant.scope = scope.clone();
        write_grant(&grant)?;
        write_private(&observation_path, b"foreign observation")?;
        assert!(matches!(read(&binding), Err(IndexError::FenceLost)));
        Ok(())
    }
}
