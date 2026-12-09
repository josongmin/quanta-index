//! Request-bound Source record identities for staged ACKs.

use super::*;

/// At most one Native source batch, kept on the stack before the durable send.
/// Comparing the received ACK then needs no new work or allocation.
pub(super) struct ExpectedSourceRefsV1 {
    references: [ObjectRef; MAX_NATIVE_STAGE_SOURCES_INPUTS],
    len: usize,
}

impl ExpectedSourceRefsV1 {
    pub(super) fn matches(&self, actual: &[ObjectRef]) -> bool {
        actual == &self.references[..self.len]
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
        &mut || admitted_checkpoint_at(budget, "native_source_stage_identity"),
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
