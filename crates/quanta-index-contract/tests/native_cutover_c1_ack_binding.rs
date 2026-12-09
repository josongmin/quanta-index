use quanta_index_contract::index::{
    CollectionId, Digest, ObjectRef, OperationKey, ProducerId, SlotId, StreamId, TenantId,
    WorkspaceKey, WorktreeId,
};
use quanta_index_contract::native_cutover_evidence_v1::{
    NativeCutoverDigest64V1, NativeCutoverEvidenceSourcePublicationBindingV1,
};
use quanta_index_contract::{
    NativeCutoverC1AckSourceBindingV8 as Binding, NativeCutoverC1AckSourceMismatchV8 as Error,
    NativeCutoverC1SourceIdentityV2,
};

#[test]
fn c1_ack_binding_v8_refuses_legacy_bytes_and_cross_domain_substitution() {
    let identity = |byte| Digest([byte; 32]);
    let expected = Binding {
        version: Binding::VERSION,
        operation: OperationKey {
            workspace: WorkspaceKey {
                tenant: TenantId([1; 16]),
                collection: CollectionId([2; 16]),
                worktree: WorktreeId([3; 16]),
                slot: SlotId([4; 16]),
            },
            epoch: 5,
            producer: ProducerId([6; 16]),
            stream: StreamId([7; 16]),
            stream_epoch: 8,
            sequence: 9,
        },
        request_ref: ObjectRef(identity(11)),
        source: NativeCutoverC1SourceIdentityV2 {
            repository_digest: identity(12),
            source_manifest_digest: identity(13),
            predecessor_current_digest: identity(10),
            normalized_edits_digest: identity(21),
            source_operation_digest: identity(22),
            source_request_digest: identity(23),
            source_cas_attempt_digest: identity(24),
            source_commitment_transition_digest: identity(14),
            publication_intent_digest: identity(15),
            completion_pointer_digest: identity(16),
            target_snapshot_id: 17,
        },
        q_source_storage_root_digest: identity(18),
        q_source_transition_digest: identity(19),
    };
    let mut encoded = Vec::new();
    ciborium::into_writer(&expected, &mut encoded).unwrap();
    let decoded: Binding = ciborium::from_reader(encoded.as_slice()).unwrap();
    assert_eq!(decoded.require_matches_v8(&expected), Ok(()));
    assert!(
        ciborium::from_reader::<NativeCutoverEvidenceSourcePublicationBindingV1, _>(
            encoded.as_slice()
        )
        .is_err()
    );

    let legacy = NativeCutoverEvidenceSourcePublicationBindingV1 {
        transition_digest: NativeCutoverDigest64V1([b'a'; 64]),
        completion_pointer_digest: NativeCutoverDigest64V1([b'b'; 64]),
        physical_target_source_digest: NativeCutoverDigest64V1([b'c'; 64]),
        target_snapshot_id: 17,
    };
    encoded.clear();
    ciborium::into_writer(&legacy, &mut encoded).unwrap();
    assert!(ciborium::from_reader::<Binding, _>(encoded.as_slice()).is_err());

    assert_eq!(
        Binding {
            version: 7,
            ..decoded
        }
        .require_matches_v8(&expected),
        Err(Error::UnsupportedVersion)
    );
    assert_eq!(
        Binding {
            request_ref: ObjectRef(identity(20)),
            ..decoded
        }
        .require_matches_v8(&expected),
        Err(Error::Operation)
    );
    assert_eq!(
        Binding {
            source: NativeCutoverC1SourceIdentityV2 {
                source_cas_attempt_digest: identity(25),
                ..decoded.source
            },
            ..decoded
        }
        .require_matches_v8(&expected),
        Err(Error::Source)
    );
    let mut substituted = decoded;
    std::mem::swap(
        &mut substituted.source.source_commitment_transition_digest,
        &mut substituted.q_source_storage_root_digest,
    );
    assert_eq!(
        substituted.require_matches_v8(&expected),
        Err(Error::Source)
    );
    assert_eq!(
        Binding {
            q_source_transition_digest: identity(21),
            ..decoded
        }
        .require_matches_v8(&expected),
        Err(Error::QPhysicalSource)
    );
    assert_eq!(
        Binding {
            q_source_transition_digest: identity(0),
            ..decoded
        }
        .require_matches_v8(&expected),
        Err(Error::MissingIdentity)
    );
}
