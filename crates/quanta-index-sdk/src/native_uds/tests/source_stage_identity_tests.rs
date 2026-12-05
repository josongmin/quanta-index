use super::*;
use quanta_index_contract::{RepoId, index::native_source_stage_record_ref_with_work_v1};

pub(super) fn expected_record(input: &SourceInput, repository: Option<&RepoId>) -> ObjectRef {
    // The Contract tests independently lock the owned wire bytes. This fixture
    // tests the SDK receipt matching, including equal-size foreign references.
    native_source_stage_record_ref_with_work_v1(
        &input.path,
        &input.bytes,
        input.text,
        repository,
        input.language.as_ref(),
        &mut || Ok::<(), std::convert::Infallible>(()),
    )
    .expect("canonical Source record JSON")
    .expect("bounded record identity")
}

#[test]
fn source_stage_ack_binds_body_text_and_order_on_generic_and_borrowed_routes()
-> Result<(), Box<dyn std::error::Error>> {
    let ingress = IngressRef {
        operation: key(91),
        fence: 7,
    };
    let repository = RepoId::new("source-ack-repo")?;
    let inputs = [
        SourceInput {
            path: "src/a.rs".into(),
            bytes: b"alpha\n".to_vec(),
            text: SourceTextAdmission::Utf8 {
                policy: Digest([19; 32]),
            },
            language: Some(quanta_index_contract::lex::LanguageCode::new("rust")?),
        },
        SourceInput {
            path: "src/b.rs".into(),
            bytes: b"beta\n".to_vec(),
            text: SourceTextAdmission::Excluded,
            language: None,
        },
    ];
    let [first, second] = &inputs;
    let first_ref = expected_record(first, Some(&repository));
    let second_ref = expected_record(second, Some(&repository));
    let expected = [first_ref, second_ref];
    let wrong_body = expected_record(
        &SourceInput {
            bytes: b"omega\n".to_vec(),
            ..first.clone()
        },
        Some(&repository),
    );
    let other_repository = RepoId::new("different-source-repo")?;
    let wrong_repo = expected_record(first, Some(&other_repository));
    let wrong_language = expected_record(
        &SourceInput {
            language: None,
            ..first.clone()
        },
        Some(&repository),
    );
    let borrowed = inputs
        .iter()
        .map(|input| BorrowedSourceInput {
            path: &input.path,
            bytes: &input.bytes,
            text: input.text,
            language: input.language.as_ref(),
        })
        .collect::<Vec<_>>();
    for references in [
        expected.to_vec(),
        vec![second_ref, first_ref],
        vec![wrong_body, second_ref],
        vec![wrong_repo, second_ref],
        vec![wrong_language, second_ref],
    ] {
        let valid = references.as_slice() == expected.as_slice();
        let payload = NativeIndexRequest::StageRepositorySources {
            ingress,
            repository: repository.clone(),
            inputs: inputs.to_vec(),
        };
        let (memory, active, _) = publication_scope(false);
        let result = scripted_reply(
            NativeIndexResponse::StagedSources(references.clone()),
            |client, budget| client.request_publication_admitted(payload, budget, &memory),
        );
        if valid {
            let reply = result?;
            assert_eq!(
                reply.response(),
                &NativeIndexResponse::StagedSources(expected.to_vec())
            );
            drop(reply);
        } else {
            assert!(
                matches!(result, Err(NativeUdsError::Unknown(key)) if key == ingress.operation)
            );
        }
        assert_eq!(active.load(AtomicOrdering::SeqCst), 0);

        let (memory, active, _) = publication_scope(false);
        let result = scripted_reply(
            NativeIndexResponse::StagedSources(references),
            |client, budget| {
                client.stage_repository_sources_borrowed_admitted(
                    ingress,
                    &repository,
                    &borrowed,
                    budget,
                    &memory,
                )
            },
        );
        if valid {
            let reply = result?;
            assert_eq!(
                reply.response(),
                &NativeIndexResponse::StagedSources(expected.to_vec())
            );
            drop(reply);
        } else {
            assert!(
                matches!(result, Err(NativeUdsError::Unknown(key)) if key == ingress.operation)
            );
        }
        assert_eq!(active.load(AtomicOrdering::SeqCst), 0);
    }
    Ok(())
}

#[test]
fn single_source_stage_ack_binds_exact_record_and_keeps_typed_refusal()
-> Result<(), Box<dyn std::error::Error>> {
    let ingress = IngressRef {
        operation: key(92),
        fence: 11,
    };
    let input = SourceInput {
        path: "src/a.rs".into(),
        bytes: b"alpha\n".to_vec(),
        text: SourceTextAdmission::Excluded,
        language: None,
    };
    let expected = expected_record(&input, None);
    let wrong = expected_record(
        &SourceInput {
            text: SourceTextAdmission::Utf8 {
                policy: Digest([9; 32]),
            },
            ..input.clone()
        },
        None,
    );
    for response in [expected, wrong] {
        let result = scripted_reply(NativeIndexResponse::Staged(response), |client, budget| {
            client.stage_source(
                ingress,
                input.path.clone(),
                &input.bytes,
                input.text,
                budget,
            )
        });
        if response == expected {
            assert_eq!(result?, expected);
        } else {
            assert!(
                matches!(result, Err(NativeUdsError::Unknown(key)) if key == ingress.operation)
            );
        }
    }
    let refusal = NativeIndexWireError {
        code: NativeIndexErrorCode::InvalidInput,
        message: "Source stage rejected".into(),
    };
    let result = scripted_reply(
        NativeIndexResponse::Error(refusal.clone()),
        |client, budget| {
            client.stage_source(
                ingress,
                input.path.clone(),
                &input.bytes,
                input.text,
                budget,
            )
        },
    );
    assert!(matches!(result, Err(NativeUdsError::Refused(error)) if error == refusal));
    Ok(())
}

#[test]
fn raw_source_stage_ack_requires_exact_shape_and_order() -> Result<(), Box<dyn std::error::Error>> {
    let ingress = IngressRef {
        operation: key(93),
        fence: 12,
    };
    let first = SourceInput {
        path: "src/a.rs".into(),
        bytes: b"alpha\n".to_vec(),
        text: SourceTextAdmission::Excluded,
        language: None,
    };
    let second = SourceInput {
        path: "src/b.rs".into(),
        bytes: b"omega\n".to_vec(),
        ..first.clone()
    };
    let first_ref = expected_record(&first, None);
    let second_ref = expected_record(&second, None);
    let repository = RepoId::new("source-raw-ack-repo")?;
    let repo_ref = expected_record(&first, Some(&repository));

    for (request, valid, invalid) in [
        (
            NativeIndexRequest::StageSource {
                ingress,
                path: first.path.clone(),
                bytes: first.bytes.clone(),
                text: first.text,
            },
            NativeIndexResponse::Staged(first_ref),
            [
                NativeIndexResponse::Staged(second_ref),
                NativeIndexResponse::StagedSources(vec![first_ref]),
            ],
        ),
        (
            NativeIndexRequest::StageSources {
                ingress,
                inputs: vec![first.clone(), second],
            },
            NativeIndexResponse::StagedSources(vec![first_ref, second_ref]),
            [
                NativeIndexResponse::StagedSources(vec![second_ref, first_ref]),
                NativeIndexResponse::StagedSources(vec![first_ref, first_ref]),
            ],
        ),
        (
            NativeIndexRequest::StageRepositorySources {
                ingress,
                repository,
                inputs: vec![first],
            },
            NativeIndexResponse::StagedSources(vec![repo_ref]),
            [
                NativeIndexResponse::StagedSources(vec![first_ref]),
                NativeIndexResponse::Staged(repo_ref),
            ],
        ),
    ] {
        let actual = scripted_reply(valid.clone(), |client, budget| {
            client.request(request.clone(), budget)
        })?;
        assert_eq!(actual, valid);
        for response in invalid {
            let actual = scripted_reply(response, |client, budget| {
                client.request(request.clone(), budget)
            });
            assert!(
                matches!(actual, Err(NativeUdsError::Unknown(key)) if key == ingress.operation)
            );
        }
    }
    Ok(())
}

#[test]
fn raw_source_stage_ack_preserves_limit_refusal_without_accepting_success() {
    let ingress = IngressRef {
        operation: key(94),
        fence: 14,
    };
    let input = SourceInput {
        path: "src/a.rs".into(),
        bytes: b"x".to_vec(),
        text: SourceTextAdmission::Excluded,
        language: None,
    };
    let reference = expected_record(&input, None);
    let request = NativeIndexRequest::StageSources {
        ingress,
        inputs: (0..=MAX_NATIVE_STAGE_SOURCES_INPUTS)
            .map(|_| input.clone())
            .collect(),
    };
    let error = NativeIndexWireError {
        code: NativeIndexErrorCode::ResourceLimited,
        message: "source admission refused".into(),
    };
    let refusal = scripted_reply(
        NativeIndexResponse::Error(error.clone()),
        |client, budget| client.request(request.clone(), budget),
    );
    assert!(matches!(refusal, Err(NativeUdsError::Refused(actual)) if actual == error));
    let invalid = scripted_reply(
        NativeIndexResponse::StagedSources(vec![reference]),
        |client, budget| client.request(request, budget),
    );
    assert!(matches!(invalid, Err(NativeUdsError::Unknown(key)) if key == ingress.operation));
}

#[test]
fn source_stage_ack_preflight_cancelled_request_never_connects()
-> Result<(), Box<dyn std::error::Error>> {
    let directory = tempfile::tempdir()?;
    let socket = directory.path().join("cancelled-source-stage.sock");
    let listener = UnixListener::bind(&socket)?;
    listener.set_nonblocking(true)?;
    let client = NativeUdsClient::new(socket);
    let ingress = IngressRef {
        operation: key(95),
        fence: 15,
    };
    let payload = NativeIndexRequest::StageSource {
        ingress,
        path: "src/a.rs".into(),
        bytes: b"alpha\n".to_vec(),
        text: SourceTextAdmission::Excluded,
    };
    let budget = RequestBudgetV1::for_duration(Duration::from_secs(2));
    budget.cancel_handle().cancel();
    let result = client.request(payload.clone(), &budget);
    let (memory, active, admissions) = publication_scope(false);
    let admitted = client.request_publication_admitted(payload, &budget, &memory);
    for error in [result.err(), admitted.err()] {
        assert!(matches!(
            error,
            Some(NativeUdsError::Refused(NativeIndexWireError {
                code: NativeIndexErrorCode::Cancelled,
                ..
            }))
        ));
    }
    assert!(
        matches!(listener.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
    );
    assert_eq!(active.load(AtomicOrdering::SeqCst), 0);
    assert_eq!(admissions.load(AtomicOrdering::SeqCst), 0);
    Ok(())
}
