//! Read-only immutable operation identity for Source terminal reconciliation.

use super::*;
use quanta_index_contract::{
    index::HistoryGenerationInputV1, native_protocol::NativeSourceSealCommitBindingV1,
};

impl<P: AsRef<Path>> NativeUdsClient<P> {
    /// Read the exact Published Source seal under the control peer and the
    /// existing publication budget. No view pin or live Product root is needed.
    pub fn published_source_seal_admitted_v1(
        &self,
        operation: OperationKey,
        immutable_request: ObjectRef,
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<AdmittedNativePublicationReply, NativeUdsError> {
        read_session::admitted_budget_checkpoint(budget)?;
        let reply = self.request_publication_admitted_ref(
            &NativeIndexRequest::ReadPublishedSourceSealV1 {
                operation,
                immutable_request,
            },
            budget,
            memory,
        )?;
        read_session::admitted_budget_checkpoint(budget)?;
        Ok(reply)
    }

    /// Read Published History for the original immutable Source request.
    /// Compare with the original seal and signed preparation independently of query-view retention.
    pub fn published_source_history_admitted_v1(
        &self,
        request: &UpdateRequest,
        original: NativeSourceSealCommitBindingV1,
        prior_profile: ObjectRef,
        generation_inputs: Option<HistoryGenerationInputV1>,
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<AdmittedNativePublicationReply, NativeUdsError> {
        read_session::admitted_budget_checkpoint(budget)?;
        let immutable_request = native_update_request_object_ref_with_work_v1(request, &mut || {
            admitted_checkpoint_at(budget, "native_published_source_history_request_identity")
        })
        .map_err(|error| error.into_error(|message| NativeUdsError::Protocol(message.into())))?;
        if immutable_request != Some(original.immutable_request) {
            return Err(NativeUdsError::Protocol(
                "Published History request does not match the original immutable reference".into(),
            ));
        }
        let reply = self.request_publication_admitted_ref(
            &NativeIndexRequest::ReadPublishedSourceHistoryV1 {
                operation: request.operation,
                immutable_request: original.immutable_request,
            },
            budget,
            memory,
        )?;
        match reply.response() {
            NativeIndexResponse::PublishedSourceHistoryV1(history)
                if history.matches_original_source_request_v1(
                    request,
                    original,
                    prior_profile,
                    generation_inputs,
                ) => {}
            NativeIndexResponse::Error(_) => {}
            _ => {
                return Err(NativeUdsError::Protocol(
                    "Published History differs from the original Source request".into(),
                ));
            }
        }
        read_session::admitted_budget_checkpoint(budget)?;
        Ok(reply)
    }

    /// Retain the exact decoded response and its raw backing under the Native
    /// publication budget. Unknown or reclaimed operations return Q's error.
    pub fn operation_request_identity_admitted_v1(
        &self,
        operation: OperationKey,
        budget: &RequestBudgetV1,
        memory: &MemoryScope,
    ) -> Result<AdmittedNativePublicationReply, NativeUdsError> {
        read_session::admitted_budget_checkpoint(budget)?;
        let reply = self.request_publication_admitted_ref(
            &NativeIndexRequest::OperationRequestIdentityV1(operation),
            budget,
            memory,
        )?;
        match reply.response() {
            NativeIndexResponse::OperationRequestIdentityV1(identity)
                if identity.operation == operation && identity.payload.key == operation => {}
            NativeIndexResponse::Error(_) => {}
            _ => return Err(NativeUdsError::Unknown(operation)),
        }
        read_session::admitted_budget_checkpoint(budget)?;
        Ok(reply)
    }
}
