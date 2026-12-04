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

    pub(super) fn matches_response(&self, response: &NativeIndexResponse) -> bool {
        match response {
            NativeIndexResponse::Staged(reference) => self.matches(std::slice::from_ref(reference)),
            NativeIndexResponse::StagedSources(references) => self.matches(references),
            NativeIndexResponse::Error(_) => true,
            _ => false,
        }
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

/// Compute the expected identities before transmitting any Source stage.
pub(super) fn for_request(
    request: &NativeIndexRequest,
    budget: &RequestBudgetV1,
) -> Result<Option<ExpectedSourceRefsV1>, NativeUdsError> {
    match request {
        NativeIndexRequest::StageSource {
            path, bytes, text, ..
        } => expected_source_ref(path, bytes, *text, None, None, budget)
            .map(ExpectedSourceRefsV1::single)
            .map(Some),
        NativeIndexRequest::StageSources { inputs, .. } => {
            expected_source_refs(inputs, None, budget).map(Some)
        }
        NativeIndexRequest::StageRepositorySources {
            repository, inputs, ..
        } => expected_source_refs(inputs, Some(repository), budget).map(Some),
        _ => Ok(None),
    }
}
