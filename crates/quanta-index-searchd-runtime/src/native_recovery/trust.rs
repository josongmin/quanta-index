//! Adapter to the one signed-installation verifier. No trust JSON or crypto
//! is decoded here. The verifier's token and original grants enclose publish.

use anyhow::{Result, anyhow, ensure};
use quanta_index_contract::native_cutover_evidence_v1::{
    NativeCutoverAck8ReadbackScopeV1, NativeCutoverAck8ReadbackTargetV1,
    NativeCutoverControlBeginV1, NativeCutoverEvidenceSyntaxErrorV1,
};
use quanta_index_core::index::{
    Digest, IndexError, MemoryLease, MemoryLifetime, WorkBudget, WorkUsage,
};
use quanta_index_searchd::cli::NativeRecoveryCommandV1;
use quanta_installed_artifact_trust::{
    InstalledArtifactTrustAdmissionV1, with_verified_installed_server_peer_v1,
};

use crate::deployment_selection::DeploymentSelectionErrorV1 as Error;

/// The actual Begin scoped by the verified installed recovery peer.
pub(crate) struct VerifiedRecoveryInvocationV1<'a> {
    begin: &'a NativeCutoverControlBeginV1,
    installed_generation: u64,
    server_sha256: Digest,
}

#[cfg(test)]
pub(super) fn test_recovery_invocation_v1(
    begin: &NativeCutoverControlBeginV1,
) -> VerifiedRecoveryInvocationV1<'_> {
    VerifiedRecoveryInvocationV1 {
        begin,
        installed_generation: 7,
        server_sha256: Digest([5; 32]),
    }
}

impl VerifiedRecoveryInvocationV1<'_> {
    pub(crate) fn begin_v1(&self) -> &NativeCutoverControlBeginV1 {
        self.begin
    }

    pub(crate) fn bind_pre_handoff_ack8_v1(
        &self,
        retained_target: NativeCutoverAck8ReadbackTargetV1,
        config_sha256: Digest,
    ) -> Result<NativeCutoverAck8ReadbackScopeV1<'_>, NativeCutoverEvidenceSyntaxErrorV1> {
        let installed_target = NativeCutoverAck8ReadbackTargetV1::try_new_v1(
            config_sha256,
            self.begin.current_selection_sha256,
            self.begin.candidate_selection_sha256,
            self.installed_generation,
            self.server_sha256,
        )?;
        if retained_target != installed_target {
            return Err(NativeCutoverEvidenceSyntaxErrorV1::NonCanonical);
        }
        retained_target.bind_begin_v1(self.begin)
    }
}

struct Admission<'a> {
    budget: &'a mut WorkBudget,
}

impl InstalledArtifactTrustAdmissionV1 for Admission<'_> {
    type RefusalV1 = IndexError;
    type MemoryLeaseV1 = MemoryLease;

    fn checkpoint_v1(&mut self) -> std::result::Result<(), IndexError> {
        self.budget.checkpoint()
    }
    fn charge_io_v1(&mut self, operations: u64) -> std::result::Result<(), IndexError> {
        self.budget.charge(WorkUsage {
            reads: operations,
            ..WorkUsage::default()
        })
    }
    fn charge_read_v1(&mut self, bytes: u64) -> std::result::Result<(), IndexError> {
        self.budget.charge(WorkUsage {
            bytes,
            ..WorkUsage::default()
        })
    }
    fn charge_hash_v1(&mut self, bytes: u64) -> std::result::Result<(), IndexError> {
        self.budget.charge(WorkUsage {
            bytes,
            ..WorkUsage::default()
        })
    }
    fn reserve_memory_v1(&mut self, bytes: usize) -> std::result::Result<MemoryLease, IndexError> {
        self.budget
            .reserve_memory(
                u64::try_from(bytes).map_err(|_| IndexError::ResourceLimited)?,
                MemoryLifetime::Temporary,
            )?
            .ok_or(IndexError::ResourceLimited)
    }
}

pub(super) fn with_installed_parent_v1<T>(
    peer: &super::peer::ObservedParentV1,
    request: (&NativeRecoveryCommandV1, &NativeCutoverControlBeginV1),
    budget: &mut WorkBudget,
    execute: impl FnOnce(
        &VerifiedRecoveryInvocationV1<'_>,
        &mut WorkBudget,
    ) -> std::result::Result<T, Error>,
) -> std::result::Result<T, Error> {
    let (command, begin) = request;
    let mut admission = Admission { budget };
    // The canonical verifier performs fallible verification before entering
    // this callback. No post-callback failure may be flattened into Before.
    with_verified_installed_server_peer_v1(&peer.image, &mut admission, |verified, admission| {
        let binding = || -> Result<()> {
            ensure!(
                command.parent_executable == verified.server_path_v1(),
                "parent executable differs from the signed installed server"
            );
            ensure!(
                &command.parent_executable_sha256.0 == verified.server_image_sha256_bytes_v1(),
                "parent digest differs from the signed installed server"
            );
            ensure!(
                verified.generation_v1() > 0,
                "installed parent has no active generation"
            );
            Ok(())
        };
        binding().map_err(Error::RefusedBeforeRename)?;
        let invocation = VerifiedRecoveryInvocationV1 {
            begin,
            installed_generation: verified.generation_v1(),
            server_sha256: command.parent_executable_sha256,
        };
        execute(&invocation, admission.budget)
    })
    .map_err(|error| Error::RefusedBeforeRename(anyhow!(error)))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use quanta_index_contract::native_cutover_evidence_v1::NativeCutoverRecoveryModeV1;

    #[test]
    fn retained_ack8_target_requires_the_verified_installation() -> Result<()> {
        let begin = NativeCutoverControlBeginV1 {
            format_version: NativeCutoverControlBeginV1::FORMAT_VERSION_V1,
            operation_id: "restore-forward".into(),
            mode: NativeCutoverRecoveryModeV1::RestoreForward,
            current_selection_sha256: Digest([1; 32]),
            candidate_selection_sha256: Digest([2; 32]),
            deadline_ns: 1,
            evidence_length: 1,
            evidence_sha256: Digest([3; 32]),
            nonce: Digest([4; 32]),
        };
        let invocation = VerifiedRecoveryInvocationV1 {
            begin: &begin,
            installed_generation: 7,
            server_sha256: Digest([5; 32]),
        };
        let config = Digest([6; 32]);
        let target = |config, generation, server| {
            NativeCutoverAck8ReadbackTargetV1::try_new_v1(
                config,
                begin.current_selection_sha256,
                begin.candidate_selection_sha256,
                generation,
                server,
            )
        };
        let retained = target(config, 7, invocation.server_sha256)?;
        assert_eq!(
            invocation.bind_pre_handoff_ack8_v1(retained, config)?,
            retained.bind_begin_v1(&begin)?
        );
        for foreign in [
            target(Digest([7; 32]), 7, invocation.server_sha256)?,
            target(config, 8, invocation.server_sha256)?,
            target(config, 7, Digest([8; 32]))?,
        ] {
            assert!(matches!(
                invocation.bind_pre_handoff_ack8_v1(foreign, config),
                Err(NativeCutoverEvidenceSyntaxErrorV1::NonCanonical)
            ));
        }
        Ok(())
    }
}
