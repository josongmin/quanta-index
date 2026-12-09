//! Request-bound Source record identities for staged ACKs.

use super::*;

/// At most one Native source batch, kept on the stack before the durable send.
/// Comparing the received ACK then needs no new work or allocation.
pub(super) struct ExpectedSourceRefsV1 {
    references: [ObjectRef; MAX_NATIVE_STAGE_SOURCES_INPUTS],
    len: usize,
}

impl ExpectedSourceRefsV1 {
    fn single(reference: ObjectRef) -> Self {
        let mut references = [ObjectRef(Digest([0; 32])); MAX_NATIVE_STAGE_SOURCES_INPUTS];
        let [first, ..] = &mut references;
        *first = reference;
        Self { references, len: 1 }
    }

    pub(super) fn matches(&self, actual: &[ObjectRef]) -> bool {
        self.references.get(..self.len) == Some(actual)
    }
}

pub(super) fn expected_source_ref(
    path: &str,
    bytes: &[u8],
    text: SourceTextAdmission,
    repository: Option<&quanta_index_contract::RepoId>,
    language: Option<&quanta_index_contract::lex::LanguageCode>,
    budget: &RequestBudgetV1,
) -> Result<ObjectRef, NativeUdsError> {
    check_stage_bytes_before_copy(bytes.len(), MAX_MULTIFRAME_REQUEST_BODY_BYTES, budget)?;
    quanta_index_contract::index::native_source_stage_record_ref_with_work_v1(
        path,
        bytes,
        text,
        repository,
        language,
        &mut || read_session::admitted_budget_checkpoint(budget),
    )
    .map_err(|error| error.into_error(|message| NativeUdsError::Protocol(message.into())))?
    .ok_or_else(|| NativeUdsError::Protocol("Source record is not representable".into()))
}

pub(super) fn expected_source_refs<T: SourceInputView>(
    inputs: &[T],
    repository: Option<&quanta_index_contract::RepoId>,
    budget: &RequestBudgetV1,
) -> Result<ExpectedSourceRefsV1, NativeUdsError> {
    // This existing aggregate bound precedes both hashing passes. It also
    // proves the fixed stack table cannot be indexed beyond its last slot.
    validate_stage_sources_inputs(inputs, repository)?;
    hash_source_refs(inputs, repository, budget)
}

fn hash_source_refs<T: SourceInputView>(
    inputs: &[T],
    repository: Option<&quanta_index_contract::RepoId>,
    budget: &RequestBudgetV1,
) -> Result<ExpectedSourceRefsV1, NativeUdsError> {
    let mut expected = ExpectedSourceRefsV1 {
        references: [ObjectRef(Digest([0; 32])); MAX_NATIVE_STAGE_SOURCES_INPUTS],
        len: inputs.len(),
    };
    for (slot, input) in expected.references.iter_mut().zip(inputs) {
        *slot = expected_source_ref(
            input.path(),
            input.bytes(),
            input.text(),
            repository,
            input.language(),
            budget,
        )?;
    }
    Ok(expected)
}

/// The public Source stage receipt shape, expected identities and original operation.
pub(super) struct ExpectedSourceStageAckV1 {
    operation: OperationKey,
    single: bool,
    references: Option<ExpectedSourceRefsV1>,
}

impl ExpectedSourceStageAckV1 {
    pub(super) const fn operation(&self) -> OperationKey {
        self.operation
    }

    pub(super) fn matches_response(&self, response: &NativeIndexResponse) -> bool {
        match (self.single, &self.references, response) {
            (true, Some(expected), NativeIndexResponse::Staged(reference)) => {
                expected.matches(std::slice::from_ref(reference))
            }
            (false, Some(expected), NativeIndexResponse::StagedSources(references)) => {
                expected.matches(references)
            }
            (_, _, NativeIndexResponse::Error(_)) => true,
            _ => false,
        }
    }
}

fn wire_batch_refs(
    inputs: &[SourceInput],
    repository: Option<&quanta_index_contract::RepoId>,
    budget: &RequestBudgetV1,
) -> Result<Option<ExpectedSourceRefsV1>, NativeUdsError> {
    if validate_stage_sources_inputs(inputs, repository).is_err() {
        // Raw and generic requests preserve the daemon's typed admission
        // refusal. An out-of-bounds batch can never acknowledge a success.
        return Ok(None);
    }
    hash_source_refs(inputs, repository, budget).map(Some)
}

/// Compute the expected identities before transmitting any Source stage.
pub(super) fn for_request(
    request: &NativeIndexRequest,
    budget: &RequestBudgetV1,
) -> Result<Option<ExpectedSourceStageAckV1>, NativeUdsError> {
    let (operation, single, references) = match request {
        NativeIndexRequest::StageSource {
            ingress,
            path,
            bytes,
            text,
        } => (
            ingress.operation,
            true,
            Some(ExpectedSourceRefsV1::single(expected_source_ref(
                path, bytes, *text, None, None, budget,
            )?)),
        ),
        NativeIndexRequest::StageSources { ingress, inputs } => (
            ingress.operation,
            false,
            wire_batch_refs(inputs, None, budget)?,
        ),
        NativeIndexRequest::StageRepositorySources {
            ingress,
            repository,
            inputs,
        } => (
            ingress.operation,
            false,
            wire_batch_refs(inputs, Some(repository), budget)?,
        ),
        _ => return Ok(None),
    };
    Ok(Some(ExpectedSourceStageAckV1 {
        operation,
        single,
        references,
    }))
}
