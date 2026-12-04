//! Exact immutable identity of a staged Source record without copying its path.

use super::{ObjectRef, SourceTextAdmission, immutable_object_wire};
use crate::{RepoId, lex::LanguageCode};
use serde::{Serialize, Serializer, ser::SerializeStruct};

/// Borrowed form of the canonical `SourceRecord` JSON object. Keep this wire
/// shape shared by the producer, Kernel staging and the SDK's ACK verifier.
pub(super) struct BorrowedSourceRecordV1<'a> {
    pub path: &'a str,
    pub bytes: ObjectRef,
    pub byte_len: u64,
    pub text: SourceTextAdmission,
    pub source_repo_id: Option<&'a RepoId>,
    pub language: Option<&'a LanguageCode>,
}

impl Serialize for BorrowedSourceRecordV1<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let fields = 4_usize
            .saturating_add(usize::from(self.source_repo_id.is_some()))
            .saturating_add(usize::from(self.language.is_some()));
        let mut state = serializer.serialize_struct("SourceRecord", fields)?;
        state.serialize_field("path", &self.path)?;
        state.serialize_field("bytes", &self.bytes)?;
        state.serialize_field("byte_len", &self.byte_len)?;
        state.serialize_field("text", &self.text)?;
        if self.source_repo_id.is_some() {
            state.serialize_field("source_repo_id", &self.source_repo_id)?;
        }
        if self.language.is_some() {
            state.serialize_field("language", &self.language)?;
        }
        state.end()
    }
}

/// Hash the childless Source body and its canonical Source record. The caller
/// supplies the work checkpoint for both body bytes and two JSON passes.
pub fn native_source_stage_record_ref_with_work_v1<E>(
    path: &str,
    body: &[u8],
    text: SourceTextAdmission,
    repository: Option<&RepoId>,
    language: Option<&LanguageCode>,
    checkpoint: &mut impl FnMut() -> Result<(), E>,
) -> Result<Option<ObjectRef>, immutable_object_wire::NativeProtectedEncodingErrorV1<E>> {
    let Some(body_ref) =
        immutable_object_wire::native_immutable_object_ref_with_work_v1(body, &[], checkpoint)
            .map_err(immutable_object_wire::NativeProtectedEncodingErrorV1::Work)?
    else {
        return Ok(None);
    };
    let byte_len = u64::try_from(body.len()).map_err(|_error| {
        immutable_object_wire::NativeProtectedEncodingErrorV1::Format(
            "Source body length does not fit its record",
        )
    })?;
    let record = BorrowedSourceRecordV1 {
        path,
        bytes: body_ref,
        byte_len,
        text,
        source_repo_id: repository,
        language,
    };
    immutable_object_wire::native_json_object_ref_with_work_v1(&record, &[body_ref], checkpoint)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{Digest, SourceRecord};

    #[test]
    fn source_stage_identity_matches_owned_record_json_and_immutable_edges()
    -> Result<(), Box<dyn std::error::Error>> {
        let body = b"fn main() {}\n";
        let repository = RepoId::new("example-repo")?;
        let language = LanguageCode::new("rust")?;
        // Lock the legacy record field order and omitted fields independently
        // of the serializer shared by the owned and borrowed forms.
        for (text, repo, lang, optional_fields) in [
            (SourceTextAdmission::Excluded, None, None, ""),
            (
                SourceTextAdmission::Excluded,
                Some(&repository),
                None,
                r#","source_repo_id":"example-repo""#,
            ),
            (
                SourceTextAdmission::Excluded,
                None,
                Some(&language),
                r#","language":"rust""#,
            ),
            (
                SourceTextAdmission::Utf8 {
                    policy: Digest([7; 32]),
                },
                Some(&repository),
                Some(&language),
                r#","source_repo_id":"example-repo","language":"rust""#,
            ),
        ] {
            let body_ref = immutable_object_wire::native_immutable_object_ref_v1(body, &[])
                .ok_or("body identity exceeded bound")?;
            let owned = SourceRecord {
                path: "src/lib.rs".into(),
                bytes: body_ref,
                byte_len: u64::try_from(body.len())?,
                text,
                source_repo_id: repo.cloned(),
                language: lang.cloned(),
            };
            let borrowed = BorrowedSourceRecordV1 {
                path: &owned.path,
                bytes: body_ref,
                byte_len: owned.byte_len,
                text,
                source_repo_id: repo,
                language: lang,
            };
            let expected_json = format!(
                r#"{{"path":"src/lib.rs","bytes":{},"byte_len":13,"text":{}{optional_fields}}}"#,
                serde_json::to_string(&body_ref)?,
                serde_json::to_string(&text)?,
            );
            assert_eq!(serde_json::to_string(&owned)?, expected_json);
            assert_eq!(serde_json::to_string(&borrowed)?, expected_json);
            let expected = immutable_object_wire::native_immutable_object_ref_v1(
                expected_json.as_bytes(),
                &[body_ref],
            );
            let actual = native_source_stage_record_ref_with_work_v1(
                &owned.path,
                body,
                text,
                repo,
                lang,
                &mut || Ok::<(), std::convert::Infallible>(()),
            )?;
            assert_eq!(actual, expected);
        }
        Ok(())
    }

    #[test]
    fn source_stage_identity_stops_at_caller_work_refusal() {
        let mut calls = 0_u32;
        let result = native_source_stage_record_ref_with_work_v1(
            "src/lib.rs",
            b"source",
            SourceTextAdmission::Excluded,
            None,
            None,
            &mut || {
                calls += 1;
                if calls >= 2 { Err("refused") } else { Ok(()) }
            },
        );
        assert!(matches!(
            result,
            Err(immutable_object_wire::NativeProtectedEncodingErrorV1::Work(
                "refused"
            ))
        ));
    }
}
