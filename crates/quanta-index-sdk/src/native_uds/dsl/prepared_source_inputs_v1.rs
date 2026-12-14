//! Build actual immutable Product inputs at a still-private Source cut.

use std::path::Path;

use quanta_index_contract::{
    PrivateProductCatalogRowsV1,
    index::{
        AttemptRef, Digest, IngressRef, ObjectRef, OperationKey, OwnerKey, OwnerMutation,
        ProjectionBinding, ProjectionCertificate, ProjectionId, SourceCut, StreamId, ViewRef,
    },
    native_protocol::{
        NATIVE_DSL_HEADER_OWNER_V1, NATIVE_DSL_POLICY_V1, NATIVE_DSL_PRODUCER_V1,
        NATIVE_DSL_SCHEMA_V1, NativeDslCorpusV1, NativeDslKindV1, NativeDslScopeV1,
        NativeIndexRequest, NativeIndexResponse, NativePrivateSourceProjectionStageV1,
        native_dsl_context_v1, native_dsl_file_owner_v1,
    },
};
use quanta_index_ipc::{MemoryScope, RequestBudgetV1};
use serde::{Serialize, Serializer, ser::SerializeStruct};
use sha2::{Digest as _, Sha256};

use super::{
    DslAccess, NativeDslFileChangeV1, NativeUdsClient, NativeUdsError, protocol,
    stage_projection_output,
};

pub struct NativePreparedSourceProductInputV1<'a> {
    pub attempt: AttemptRef,
    pub immutable_request: ObjectRef,
    pub next_source: SourceCut,
    pub header: &'a NativeDslCorpusV1,
    /// Complete frozen target roster, including unchanged files for a DELTA.
    pub files: &'a [NativeDslFileChangeV1],
    pub product: &'a PrivateProductCatalogRowsV1,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativePreparedSourceProductRefsV1 {
    pub structural: ObjectRef,
    pub runtime_metadata: ObjectRef,
}

pub struct NativePreparedStructuralPredecessorV1<'a> {
    pub view: ViewRef,
    pub scope: &'a NativeDslScopeV1,
    pub binding: ProjectionBinding,
}

/// Borrow the existing header wire without copying all Product families.
struct RuntimeHeaderRefV1<'a>(ObjectRef, &'a PrivateProductCatalogRowsV1);

impl Serialize for RuntimeHeaderRefV1<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut value = serializer.serialize_struct("NativeDslPreparedRuntimeMetadataV1", 2)?;
        value.serialize_field("corpus_certificate", &self.0)?;
        value.serialize_field("prepared_catalog", self.1)?;
        value.end()
    }
}

struct PrivateStageV1<'a, P> {
    access: DslAccess<'a, P>,
    ingress: IngressRef,
    input: &'a NativePreparedSourceProductInputV1<'a>,
}

impl<P: AsRef<Path>> PrivateStageV1<'_, P> {
    fn stage(
        &self,
        input: NativePrivateSourceProjectionStageV1,
    ) -> Result<ObjectRef, NativeUdsError> {
        self.access
            .staged(NativeIndexRequest::StagePrivateSourceProjectionV1 {
                attempt: self.input.attempt,
                immutable_request: self.input.immutable_request,
                input,
            })
    }

    fn owner(
        &self,
        projection: ProjectionId,
        owner: OwnerKey,
        source_owner: Option<OwnerKey>,
        value: &impl Serialize,
    ) -> Result<OwnerMutation, NativeUdsError> {
        let (output, dependency_stamp) =
            stage_projection_output(value, None, self.ingress, &self.access)?;
        let reference = self.stage(NativePrivateSourceProjectionStageV1::Owner {
            target_source: self.input.next_source,
            projection,
            producer: NATIVE_DSL_PRODUCER_V1,
            owner,
            source_owner,
            dependency_stamp,
            output,
        })?;
        Ok(OwnerMutation {
            owner,
            expected: None,
            next: Some(reference),
        })
    }

    fn retained_owners<'a>(
        &'a self,
        scope: &'a NativeDslScopeV1,
        predecessor: &'a NativePreparedStructuralPredecessorV1<'_>,
    ) -> impl Iterator<Item = Result<OwnerMutation, NativeUdsError>> + 'a {
        let (mut page, mut offset, mut after, mut done) = (
            None::<super::AdmittedNativePublicationReply>,
            0,
            None,
            false,
        );
        let mut read = move || loop {
            if let Some(reply) = &page {
                let NativeIndexResponse::ProducerProjectionOwnersV1(rows) = reply.response() else {
                    return Err(protocol("Structural predecessor response changed"));
                };
                if let Some(row) = rows.rows().get(offset) {
                    offset += 1;
                    let Some(source_owner) = row.source_owner else {
                        if row.owner == NATIVE_DSL_HEADER_OWNER_V1 && row.output.is_some() {
                            continue;
                        }
                        return Err(protocol("Structural predecessor owner has no Source"));
                    };
                    if row.owner != native_dsl_file_owner_v1(source_owner)
                        || row.output.is_none()
                        || source_owner.producer != self.input.attempt.operation.producer
                    {
                        return Err(protocol("Structural predecessor file identity differs"));
                    }
                    if self
                        .input
                        .files
                        .binary_search_by_key(&source_owner, |file| file.source_owner)
                        .is_ok()
                    {
                        continue;
                    }
                    let next = self.stage(
                        NativePrivateSourceProjectionStageV1::RetainStructuralOwnerV1 {
                            target_source: self.input.next_source,
                            scope: scope.clone(),
                            predecessor_view: predecessor.view,
                            predecessor_scope: predecessor.scope.clone(),
                            source_owner,
                        },
                    )?;
                    return Ok(Some(OwnerMutation {
                        owner: row.owner,
                        expected: None,
                        next: Some(next),
                    }));
                }
                after = rows.next_after();
                if after.is_none() {
                    return Ok(None);
                }
            }

            // Keep one admitted page. Each retain request pins and verifies
            // this exact predecessor before adding the output to Pending custody.
            drop(page.take());
            offset = 0;
            let view = predecessor.view;
            let projection = predecessor.binding.projection;
            let producer = NATIVE_DSL_PRODUCER_V1;
            let limit = 128;
            let request = NativeIndexRequest::ListProducerProjectionOwnersV1 {
                view,
                projection,
                producer,
                after,
                limit,
            };
            let reply = self.access.client.request_publication_admitted_ref(
                &request,
                self.access.budget,
                self.access
                    .memory
                    .ok_or_else(|| protocol("Structural predecessor has no admission"))?,
            )?;
            match reply.response() {
                NativeIndexResponse::ProducerProjectionOwnersV1(rows)
                    if rows.binding == predecessor.binding
                        && rows.matches_request(view, projection, producer, after, limit)
                        && rows
                            .rows()
                            .windows(2)
                            .all(|pair| pair[0].owner < pair[1].owner) =>
                {
                    page = Some(reply);
                }
                NativeIndexResponse::Error(error) => {
                    return Err(NativeUdsError::Refused(error.clone()));
                }
                _ => return Err(protocol("Structural predecessor page differs")),
            }
        };
        std::iter::from_fn(move || {
            if done {
                return None;
            }
            match read() {
                Ok(Some(mutation)) => Some(Ok(mutation)),
                Ok(None) => {
                    done = true;
                    None
                }
                Err(error) => {
                    done = true;
                    Some(Err(error))
                }
            }
        })
    }

    fn binding(
        &self,
        projection: ProjectionId,
        changes: impl IntoIterator<Item = Result<OwnerMutation, NativeUdsError>>,
    ) -> Result<(ObjectRef, ProjectionCertificate), NativeUdsError> {
        let owners =
            self.access
                .client
                .stage_mutations_with_send(self.ingress, changes, |request| {
                    self.access.call(request, |response| match response {
                        NativeIndexResponse::MutationPageStaged(root) => {
                            Some(NativeIndexResponse::MutationPageStaged(*root))
                        }
                        NativeIndexResponse::MutationsStaged(set) => {
                            Some(NativeIndexResponse::MutationsStaged(*set))
                        }
                        _ => None,
                    })
                })?;
        let certificate = ProjectionCertificate {
            projection,
            producer: NATIVE_DSL_PRODUCER_V1,
            prior: None,
            target_source: self.input.next_source,
            schema: NATIVE_DSL_SCHEMA_V1,
            producer_policy: NATIVE_DSL_POLICY_V1,
            // This is preparation context, not Q's first Product sequence.
            dependency_context: native_dsl_context_v1(
                self.input.header.pin.manifest_generation.get(),
                self.input.immutable_request.0,
            ),
            affected: owners,
        };
        let binding = self.stage(NativePrivateSourceProjectionStageV1::Binding {
            certificate: certificate.clone(),
        })?;
        Ok((binding, certificate))
    }
}

impl<P: AsRef<Path>> NativeUdsClient<P> {
    /// Reopen and retain both original immutable closures without rebuilding
    /// their owner maps or copying Product rows on every op5 retry.
    pub fn reopen_source_product_inputs_admitted_v1(
        &self,
        attempt: AttemptRef,
        immutable_request: ObjectRef,
        next_source: SourceCut,
        scope: &NativeDslScopeV1,
        refs: NativePreparedSourceProductRefsV1,
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<NativePreparedSourceProductRefsV1, NativeUdsError> {
        let access = DslAccess {
            client: self,
            memory: Some(memory),
            budget,
        };
        for (kind, binding) in [
            (NativeDslKindV1::Structural, refs.structural),
            (NativeDslKindV1::RuntimeMetadata, refs.runtime_metadata),
        ] {
            let reopened = access.staged(NativeIndexRequest::StagePrivateSourceProjectionV1 {
                attempt,
                immutable_request,
                input: NativePrivateSourceProjectionStageV1::Reopen {
                    target_source: next_source,
                    projection: scope.projection(kind),
                    binding,
                },
            })?;
            if reopened != binding {
                return Err(protocol("private Product input changed during reopen"));
            }
        }
        Ok(refs)
    }

    pub fn prepare_source_product_inputs_admitted_v1(
        &self,
        input: &NativePreparedSourceProductInputV1<'_>,
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<NativePreparedSourceProductRefsV1, NativeUdsError> {
        self.prepare_source_product_inputs_with_predecessor_v1(input, None, budget, memory)
    }

    pub fn prepare_source_product_delta_inputs_admitted_v1(
        &self,
        input: &NativePreparedSourceProductInputV1<'_>,
        predecessor: &NativePreparedStructuralPredecessorV1<'_>,
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<NativePreparedSourceProductRefsV1, NativeUdsError> {
        if predecessor.scope.repository != input.header.pin.repo_id
            || predecessor.binding.projection
                != predecessor.scope.projection(NativeDslKindV1::Structural)
            || predecessor.binding.producer != NATIVE_DSL_PRODUCER_V1
            || predecessor.binding.schema != NATIVE_DSL_SCHEMA_V1
            || predecessor.binding.producer_policy != NATIVE_DSL_POLICY_V1
            || input
                .files
                .windows(2)
                .any(|pair| pair[0].source_owner >= pair[1].source_owner)
        {
            return Err(protocol(
                "invalid Structural DELTA predecessor or changed file roster",
            ));
        }
        self.prepare_source_product_inputs_with_predecessor_v1(
            input,
            Some(predecessor),
            budget,
            memory,
        )
    }

    fn prepare_source_product_inputs_with_predecessor_v1(
        &self,
        input: &NativePreparedSourceProductInputV1<'_>,
        predecessor: Option<&NativePreparedStructuralPredecessorV1<'_>>,
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<NativePreparedSourceProductRefsV1, NativeUdsError> {
        if input.header.pin.repo_id != input.product.repo_id
            || input.header.pin.revision_id != input.product.revision_id
            || input.header.pin.manifest_generation != input.product.generation
            || input.header.source_producer != input.attempt.operation.producer
            || !input.header.structural_ready
            || input.immutable_request == ObjectRef(Digest([0; 32]))
        {
            return Err(protocol(
                "private Product inputs differ from the original Source scope",
            ));
        }
        let scope = NativeDslScopeV1::for_pin(&input.header.pin);
        let mut digest = Sha256::new();
        digest.update(b"quanta-private-source-product-stage-v1\0");
        digest.update(input.immutable_request.0.0);
        digest.update(input.attempt.attempt.0);
        digest.update(input.attempt.fence.to_be_bytes());
        let stream: [u8; 32] = digest.finalize().into();
        let operation = OperationKey {
            producer: NATIVE_DSL_PRODUCER_V1,
            stream: StreamId(
                stream[..16]
                    .try_into()
                    .map_err(|_| protocol("private Product stream length differs"))?,
            ),
            stream_epoch: 1,
            ..input.attempt.operation
        };
        let access = DslAccess {
            client: self,
            memory: Some(memory),
            budget,
        };
        let ingress = access.call(NativeIndexRequest::BeginInput(operation), |response| {
            if let NativeIndexResponse::InputOpened(ingress) = response {
                (ingress.operation == operation).then_some(*ingress)
            } else {
                None
            }
        })?;
        let stage = PrivateStageV1 {
            access,
            ingress,
            input,
        };
        let structural_id = scope.projection(NativeDslKindV1::Structural);
        let header = stage.owner(
            structural_id,
            NATIVE_DSL_HEADER_OWNER_V1,
            None,
            input.header,
        )?;
        let files = input.files.iter().filter_map(|file| {
            file.next.as_ref().map(|value| {
                stage.owner(
                    structural_id,
                    native_dsl_file_owner_v1(file.source_owner),
                    Some(file.source_owner),
                    value,
                )
            })
        });
        let inherited = predecessor
            .into_iter()
            .flat_map(|prior| stage.retained_owners(&scope, prior));
        let (structural, certificate) = stage.binding(
            structural_id,
            std::iter::once(Ok(header)).chain(files).chain(inherited),
        )?;
        let certificate =
            stage.stage(NativePrivateSourceProjectionStageV1::Certificate { certificate })?;
        let metadata_id = scope.projection(NativeDslKindV1::RuntimeMetadata);
        let header = stage.owner(
            metadata_id,
            NATIVE_DSL_HEADER_OWNER_V1,
            None,
            &RuntimeHeaderRefV1(certificate, input.product),
        )?;
        let (runtime_metadata, _) = stage.binding(metadata_id, std::iter::once(Ok(header)))?;
        // Both immutable closures are now held by the original Q Pending.
        // On uncertainty preserve this ingress for the same attempt's retry.
        stage
            .access
            .call(NativeIndexRequest::DiscardInput(ingress), |response| {
                matches!(response, NativeIndexResponse::InputDiscarded(value) if *value == ingress)
                    .then_some(())
            })?;
        Ok(NativePreparedSourceProductRefsV1 {
            structural,
            runtime_metadata,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::RuntimeHeaderRefV1;
    use quanta_index_contract::{
        ManifestGeneration, PrivateProductCatalogRowsV1, RepoId, RevisionId,
        index::{Digest, ObjectRef},
        native_protocol::NativeDslPreparedRuntimeMetadataV1,
    };

    #[test]
    fn borrowed_prepared_header_is_the_canonical_product_wire_without_completion_fields()
    -> Result<(), Box<dyn std::error::Error>> {
        let rows = PrivateProductCatalogRowsV1 {
            repo_id: RepoId::new("repo")?,
            revision_id: RevisionId::new("revision")?,
            generation: ManifestGeneration::new(1),
            overlay_epoch_ms: 2,
            facet_entries: Vec::new(),
            snapshot_entries: Vec::new(),
            affected_entries: Vec::new(),
            invalidated_by_entries: Vec::new(),
        };
        let certificate = ObjectRef(Digest([3; 32]));
        let borrowed = RuntimeHeaderRefV1(certificate, &rows);
        let mut wire = Vec::new();
        ciborium::ser::into_writer(&borrowed, &mut wire)?;
        let actual: NativeDslPreparedRuntimeMetadataV1 =
            ciborium::de::from_reader(wire.as_slice())?;
        assert_eq!(actual.corpus_certificate, certificate);
        assert_eq!(actual.prepared_catalog, rows);
        let json = serde_json::to_value(borrowed)?;
        assert_eq!(json.as_object().unwrap().len(), 2);
        assert!(
            json["prepared_catalog"]
                .get("generation_materialized_at_ms")
                .is_none()
        );
        assert!(json["prepared_catalog"].get("sequence").is_none());
        Ok(())
    }
}
