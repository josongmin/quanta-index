use super::*;

fn observation() -> Result<NativeRootScopedViewV1, Box<dyn std::error::Error>> {
    let operation = key(77);
    let mut view = CatalogView {
        identity: ViewRef {
            workspace: operation.workspace,
            epoch: operation.epoch,
            sequence: 123,
            digest: Digest([0; 32]),
        },
        profile: ObjectRef(Digest([11; 32])),
        source: SourceCut {
            owners: MapRoot(Some(ObjectRef(Digest([12; 32])))),
            paths: MapRoot(None),
            frontiers: MapRoot(None),
        },
        projections: MapRoot(Some(ObjectRef(Digest([13; 32])))),
        members: MapRoot(None),
        coverage: MapRoot(None),
    };
    view.identity.digest = view.identity_digest()?;
    Ok(NativeRootScopedViewV1 {
        view,
        root_nonce: Digest([31; 32]),
        root_device: 0x1234,
        root_inode: 0x5678,
    })
}

#[test]
fn admitted_candidate_seals_accept_bound_root_and_refuse_foreign_ack()
-> Result<(), Box<dyn std::error::Error>> {
    let primary = key(77);
    let ingress = IngressRef {
        operation: key(78),
        fence: 19,
    };
    let routes = ObjectRef(Digest([44; 32]));
    let retired_policy = quanta_index_contract::index::RetiredProjectionPolicyRefV1 {
        object: ObjectRef(Digest([45; 32])),
        sha256: Digest([46; 32]),
        identity_count: 0,
    };
    let requests = [
        NativeIndexRequest::SealCandidateWithSourceRoutes {
            primary,
            ingress,
            routes,
        },
        NativeIndexRequest::SealCandidateWithSourceRoutesAndRetiredPolicyV1 {
            primary,
            ingress,
            routes,
            retired_policy,
        },
        NativeIndexRequest::SealCandidateWithRetiredPolicyOnlyV1 {
            primary,
            ingress,
            retired_policy,
        },
    ];
    for request in requests {
        for case in 0..5 {
            let mut observed = observation()?;
            match case {
                0 => {}
                1 => {
                    observed.view.identity.workspace.slot = SlotId([99; 16]);
                    observed.view.identity.digest = observed.view.identity_digest()?;
                }
                2 => {
                    observed.view.identity.epoch += 1;
                    observed.view.identity.digest = observed.view.identity_digest()?;
                }
                3 => observed.view.identity.digest.0[0] ^= 1,
                4 => observed.root_nonce = Digest([0; 32]),
                _ => unreachable!(),
            }
            let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
            let (memory, active, _) = publication_scope(false);
            let expected = NativeIndexResponse::RootScopedView(observed);
            let (result, _) =
                exchange_request(request.clone(), Some(expected.clone()), |client| {
                    client.request_publication_admitted(request.clone(), &budget, &memory)
                })?;
            if case == 0 {
                let reply = result?;
                assert_eq!(reply.response(), &expected);
                drop(reply);
            } else {
                assert!(matches!(
                    result,
                    Err(NativeUdsError::Unknown(key)) if key == ingress.operation
                ));
            }
            assert_eq!(active.load(AtomicOrdering::SeqCst), 0);
        }

        let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
        let (memory, active, _) = publication_scope(false);
        let refusal = NativeIndexResponse::Error(NativeIndexWireError {
            code: NativeIndexErrorCode::InvalidInput,
            message: "candidate seal refused".into(),
        });
        let (result, _) = exchange_request(request.clone(), Some(refusal.clone()), |client| {
            client.request_publication_admitted(request.clone(), &budget, &memory)
        })?;
        let reply = result?;
        assert_eq!(reply.response(), &refusal);
        drop(reply);
        assert_eq!(active.load(AtomicOrdering::SeqCst), 0);
    }
    Ok(())
}

#[test]
fn admitted_dsl_seals_require_the_exact_object_and_keep_the_original_key()
-> Result<(), Box<dyn std::error::Error>> {
    use quanta_index_contract::index::{ProducerCompleteness, ProjectionTransition};

    let mut request = source_submit_request();
    let source = request
        .kind
        .source_transition_v1()
        .ok_or("missing Source cut")?;
    request.operation.producer = NATIVE_DSL_PRODUCER_V1;
    request.kind = UpdateKind::ProjectionAdvance(Box::new(ProjectionTransition {
        projection: ProjectionId([51; 16]),
        producer: request.operation.producer,
        expected: None,
        target_source: source.expected_source,
        schema: SchemaId([52; 16]),
        producer_policy: Digest([53; 32]),
        dependency_context: Digest([54; 32]),
        completeness: ProducerCompleteness::CompleteAffectedDomain {
            certificate: ObjectRef(Digest([55; 32])),
        },
        owners: OwnerMutationSet {
            root: MapRoot(Some(ObjectRef(Digest([56; 32])))),
            ..source.owners
        },
        events: Vec::new(),
    }));
    let ingress = IngressRef {
        operation: request.operation,
        fence: 19,
    };
    let reference = native_update_request_object_ref_with_work_v1(&request, &mut || {
        Ok::<(), std::convert::Infallible>(())
    })?
    .ok_or("missing seal fixture identity")?;
    let mut foreign_ref = reference;
    foreign_ref.0.0[0] ^= 1;
    let payload = NativeIndexRequest::SealStagedDslRequestV1 {
        ingress,
        request: request.clone(),
    };
    let refusal = NativeIndexWireError {
        code: NativeIndexErrorCode::DigestConflict,
        message: "DSL seal conflicts".into(),
    };
    for response in [
        Some(NativeIndexResponse::Staged(reference)),
        Some(NativeIndexResponse::Staged(foreign_ref)),
        Some(NativeIndexResponse::InputOpened(ingress)),
        Some(NativeIndexResponse::Error(refusal.clone())),
        Some(NativeIndexResponse::Error(NativeIndexWireError {
            code: NativeIndexErrorCode::ResponseTooLarge,
            message: "DSL seal response lost".into(),
        })),
        None,
    ] {
        let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
        let (memory, active, _) = publication_scope(false);
        let (generic, _) = exchange_request(payload.clone(), response.clone(), |client| {
            client.request_publication_admitted(payload.clone(), &budget, &memory)
        })?;
        let (borrowed, _) = exchange_request(payload.clone(), response.clone(), |client| {
            client.seal_dsl_request_borrowed_admitted_v1(ingress, &request, &budget, &memory)
        })?;
        if response == Some(NativeIndexResponse::Staged(reference)) {
            assert_eq!(generic?.response(), &NativeIndexResponse::Staged(reference));
            assert_eq!(borrowed?, reference);
        } else if response == Some(NativeIndexResponse::Error(refusal.clone())) {
            assert_eq!(
                generic?.response(),
                &NativeIndexResponse::Error(refusal.clone())
            );
            assert!(matches!(borrowed, Err(NativeUdsError::Refused(error)) if error == refusal));
        } else {
            assert!(
                matches!(generic, Err(NativeUdsError::Unknown(key)) if key == ingress.operation)
            );
            assert!(
                matches!(borrowed, Err(NativeUdsError::Unknown(key)) if key == ingress.operation)
            );
        }
        assert_eq!(active.load(AtomicOrdering::SeqCst), 0);
    }

    let directory = tempfile::tempdir()?;
    let socket = directory.path().join("dsl-seal.sock");
    let listener = UnixListener::bind(&socket)?;
    listener.set_nonblocking(true)?;
    let client = NativeUdsClient::new(socket);
    let (memory, active, _) = publication_scope(false);
    let budget = RequestBudgetV1::until(Instant::now() - Duration::from_secs(1));
    assert!(matches!(
        client.seal_dsl_request_borrowed_admitted_v1(ingress, &request, &budget, &memory),
        Err(NativeUdsError::Transport(_))
    ));
    assert!(
        matches!(listener.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
    );
    assert_eq!(active.load(AtomicOrdering::SeqCst), 0);
    Ok(())
}

#[test]
fn projection_and_immutable_stages_require_exact_payload_and_child_order()
-> Result<(), Box<dyn std::error::Error>> {
    use quanta_index_contract::{
        index::native_immutable_object_ref_v1,
        native_protocol::{
            NativeImmutableObjectChildrenV1, NativeImmutableObjectPayloadV1,
            NativeProjectionOutputChildren,
        },
    };

    let ingress = IngressRef {
        operation: key(81),
        fence: 4,
    };
    let bytes = vec![5, 7, 9];
    let first = ObjectRef(Digest([17; 32]));
    let second = ObjectRef(Digest([21; 32]));
    let ordered = native_immutable_object_ref_v1(&bytes, &[first, second]).ok_or("ordered ref")?;
    let reversed =
        native_immutable_object_ref_v1(&bytes, &[second, first]).ok_or("reversed ref")?;
    let other_bytes =
        native_immutable_object_ref_v1(&[5, 7, 8], &[first, second]).ok_or("other ref")?;
    let projection = NativeIndexRequest::StageProjectionOutput {
        ingress,
        bytes: bytes.clone(),
        children: NativeProjectionOutputChildren::new(vec![first, second])?,
    };
    let immutable = NativeIndexRequest::StageImmutableObject {
        ingress,
        bytes: NativeImmutableObjectPayloadV1::new(bytes.clone())?,
        children: NativeImmutableObjectChildrenV1::new(vec![second, first])?,
    };
    for (request, expected, foreign) in [
        (projection.clone(), ordered, reversed),
        (immutable, reversed, ordered),
    ] {
        for response in [expected, foreign, other_bytes] {
            let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
            let (memory, active, _) = publication_scope(false);
            let (result, _) = exchange_request(
                request.clone(),
                Some(NativeIndexResponse::Staged(response)),
                |client| client.request_publication_admitted(request.clone(), &budget, &memory),
            )?;
            if response == expected {
                assert_eq!(result?.response(), &NativeIndexResponse::Staged(expected));
            } else {
                assert!(
                    matches!(result, Err(NativeUdsError::Unknown(key)) if key == ingress.operation)
                );
            }
            assert_eq!(active.load(AtomicOrdering::SeqCst), 0);
        }
    }
    for response in [ordered, reversed, other_bytes] {
        let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
        let (result, _) = exchange_request(
            projection.clone(),
            Some(NativeIndexResponse::Staged(response)),
            |client| {
                client.stage_projection_output_with_children(
                    ingress,
                    &bytes,
                    &[first, second],
                    &budget,
                )
            },
        )?;
        if response == ordered {
            assert_eq!(result?, ordered);
        } else {
            assert!(
                matches!(result, Err(NativeUdsError::Unknown(key)) if key == ingress.operation)
            );
        }
    }
    Ok(())
}

#[test]
fn metadata_stages_require_the_canonical_profile_owner_and_certificate_ref()
-> Result<(), Box<dyn std::error::Error>> {
    let ingress = IngressRef {
        operation: key(82),
        fence: 9,
    };
    let owner = OwnerKey {
        producer: ingress.operation.producer,
        stable_id: StableOwnerId([23; 16]),
    };
    let source = ObjectRef(Digest([24; 32]));
    let projection = ProjectionId([25; 16]);
    let contribution = ProjectionOwnerContribution {
        projection,
        producer: owner.producer,
        owner,
        source_owner: Some(owner),
        source: Some(source),
        dependency_stamp: Digest([26; 32]),
        output: Some(source),
    };
    let certificate = ProjectionCertificate {
        projection,
        producer: owner.producer,
        prior: None,
        target_source: SourceCut {
            owners: MapRoot(Some(ObjectRef(Digest([27; 32])))),
            paths: MapRoot(Some(source)),
            frontiers: MapRoot(None),
        },
        schema: SchemaId([28; 16]),
        producer_policy: Digest([29; 32]),
        dependency_context: Digest([30; 32]),
        affected: OwnerMutationSet {
            root: MapRoot(Some(source)),
            count: 1,
            digest: Digest([31; 32]),
        },
    };
    let profile = IndexProfile { instances: vec![] };
    let mut checkpoint = || Ok::<(), std::convert::Infallible>(());
    let requests = [
        (
            profile.staged_object_ref_with_work_v1(&mut checkpoint)?,
            NativeIndexRequest::StageProfile { ingress, profile },
        ),
        (
            contribution.staged_object_ref_with_work_v1(&mut checkpoint)?,
            NativeIndexRequest::StageProjectionOwner {
                ingress,
                contribution,
            },
        ),
        (
            certificate.staged_object_ref_with_work_v1(&mut checkpoint)?,
            NativeIndexRequest::StageProjectionCertificate {
                ingress,
                certificate,
            },
        ),
    ];
    for (expected, request) in requests {
        let expected = expected.ok_or("metadata fixture has no object identity")?;
        let mut foreign = expected;
        foreign.0.0[0] ^= 1;
        for reference in [expected, foreign] {
            let response = NativeIndexResponse::Staged(reference);
            let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
            let (memory, active, _) = publication_scope(false);
            let (admitted, _) =
                exchange_request(request.clone(), Some(response.clone()), |client| {
                    client.request_publication_admitted(request.clone(), &budget, &memory)
                })?;
            let (ordinary, _) = exchange_request(request.clone(), Some(response), |client| {
                client.write_stage(ingress.operation, request.clone(), &budget)
            })?;
            if reference == expected {
                let expected_response = NativeIndexResponse::Staged(expected);
                assert_eq!(admitted?.response(), &expected_response);
                assert_eq!(ordinary?, expected_response);
            } else {
                assert!(
                    matches!(admitted, Err(NativeUdsError::Unknown(key)) if key == ingress.operation)
                );
                assert!(
                    matches!(ordinary, Err(NativeUdsError::Unknown(key)) if key == ingress.operation)
                );
            }
            assert_eq!(active.load(AtomicOrdering::SeqCst), 0);
        }
    }
    Ok(())
}

fn exchange_request<R>(
    expected_request: NativeIndexRequest,
    response: Option<NativeIndexResponse>,
    call: impl FnOnce(&NativeUdsClient<PathBuf>) -> R,
) -> Result<(R, usize), Box<dyn std::error::Error>> {
    let directory = tempfile::tempdir()?;
    let socket = directory.path().join("root-scope.sock");
    let listener = UnixListener::bind(&socket)?;
    listener.set_nonblocking(true)?;
    let peer = std::thread::spawn(move || -> Result<usize, String> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(2))
                }
                Err(e) => return Err(e.to_string()),
            }
        };
        stream.set_nonblocking(false).map_err(|e| e.to_string())?;
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| e.to_string())?;
        stream
            .set_write_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| e.to_string())?;
        let request: NativeIndexRequestEnvelope =
            quanta_index_ipc::decode_request(&mut stream).map_err(|e| e.to_string())?;
        if request.payload != expected_request {
            return Err("root observation changed the selected request".into());
        }
        let Some(payload) = response else {
            return Ok(0);
        };
        let frame = quanta_index_ipc::encode_response(&NativeIndexResponseEnvelope {
            request_id: request.request_id,
            payload,
        })
        .map_err(|e| e.to_string())?;
        let body = frame.len().checked_sub(4).ok_or("short frame")?;
        stream.write_all(&frame).map_err(|e| e.to_string())?;
        Ok(body)
    });
    let result = call(&NativeUdsClient::new(socket));
    Ok((
        result,
        peer.join()
            .map_err(|_| "root observation peer panicked")??,
    ))
}

fn exchange<R>(
    selection: ViewSelection,
    response: Option<NativeIndexResponse>,
    call: impl FnOnce(&NativeUdsClient<PathBuf>) -> R,
) -> Result<(R, usize), Box<dyn std::error::Error>> {
    exchange_request(
        NativeIndexRequest::ObserveRootView(selection),
        response,
        call,
    )
}

#[test]
fn root_observation_ordinary_and_admitted_decoders_keep_exact_metadata()
-> Result<(), Box<dyn std::error::Error>> {
    let expected = observation()?;
    let envelope = NativeIndexResponseEnvelope {
        request_id: 71,
        payload: NativeIndexResponse::RootScopedView(expected.clone()),
    };
    let mut bytes = Vec::new();
    ciborium::ser::into_writer(&envelope, &mut bytes)?;
    assert_eq!(admitted_reply_v1::decode(&bytes)?, envelope);
    for selection in [
        ViewSelection::Exact(expected.view.identity),
        ViewSelection::Latest {
            workspace: expected.view.identity.workspace,
            epoch: expected.view.identity.epoch,
        },
    ] {
        let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
        let (result, _) = exchange(selection, Some(envelope.payload.clone()), |client| {
            client.observe_root_view(selection, &budget)
        })?;
        assert_eq!(result?, expected);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn root_observation_admitted_borrows_peer_and_dto_until_last_grant_drop()
-> Result<(), Box<dyn std::error::Error>> {
    let expected = observation()?;
    let selection = ViewSelection::Exact(expected.view.identity);
    let response = NativeIndexResponse::RootScopedView(expected);
    let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
    let (memory, active, _) = publication_scope(false);
    let (result, body_bytes) = exchange(selection, Some(response.clone()), |client| {
        client.observe_root_view_admitted(selection, &budget, &memory)
    })?;
    let result = result?;
    assert_eq!(result.response(), &response);
    assert_eq!(result.peer_credentials().pid, Some(std::process::id()));
    let reply_charge = u64::try_from(body_bytes)? + admitted_reply_v1::decoded_retained_limit()?;
    let charged = active.load(AtomicOrdering::SeqCst);
    assert!(
        charged > reply_charge,
        "connected process custody keeps its own Original grant"
    );
    assert_eq!(
        result.peer_process_v1().credentials_v1(),
        result.peer_credentials()
    );
    assert!(result.peer_process_v1().pidfd_v1().is_ok());
    let mut bytes = Vec::new();
    ciborium::ser::into_writer(result.response(), &mut bytes)?;
    assert_eq!(active.load(AtomicOrdering::SeqCst), charged);
    drop(result);
    assert_eq!(active.load(AtomicOrdering::SeqCst), 0);
    Ok(())
}

#[test]
fn root_observation_refuses_zero_nonce_foreign_selection_and_bad_digest()
-> Result<(), Box<dyn std::error::Error>> {
    let expected = observation()?;
    let selection = ViewSelection::Exact(expected.view.identity);
    for case in 0..5 {
        let mut wrong = expected.clone();
        match case {
            0 => wrong.root_nonce = Digest([0; 32]),
            1 => {
                wrong.view.identity.workspace.slot = SlotId([99; 16]);
                wrong.view.identity.digest = wrong.view.identity_digest()?;
            }
            2 => {
                wrong.view.identity.epoch += 1;
                wrong.view.identity.digest = wrong.view.identity_digest()?;
            }
            3 => wrong.view.identity.digest.0[0] ^= 1,
            4 => {}
            _ => unreachable!(),
        }
        let response = if case == 4 {
            NativeIndexResponse::View(wrong.view)
        } else {
            NativeIndexResponse::RootScopedView(wrong)
        };
        let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
        let (result, _) = exchange(selection, Some(response.clone()), |client| {
            client.observe_root_view(selection, &budget)
        })?;
        assert!(
            matches!(result, Err(NativeUdsError::Protocol(_))),
            "ordinary case {case}"
        );
        #[cfg(target_os = "linux")]
        {
            let (memory, active, _) = publication_scope(false);
            let (result, _) = exchange(selection, Some(response), |client| {
                client.observe_root_view_admitted(selection, &budget, &memory)
            })?;
            assert!(
                matches!(result, Err(NativeUdsError::Protocol(_))),
                "admitted case {case}"
            );
            assert_eq!(active.load(AtomicOrdering::SeqCst), 0);
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn root_observation_expiry_cancel_and_memory_denial_connect_no_socket()
-> Result<(), Box<dyn std::error::Error>> {
    let directory = tempfile::tempdir()?;
    let socket = directory.path().join("no-connect.sock");
    let listener = UnixListener::bind(&socket)?;
    listener.set_nonblocking(true)?;
    let client = NativeUdsClient::new(socket);
    let selection = ViewSelection::Exact(observation()?.view.identity);
    let expired = RequestBudgetV1::until(Instant::now() - Duration::from_secs(1));
    let cancelled = RequestBudgetV1::for_duration(Duration::from_secs(5));
    cancelled.cancel_handle().cancel();
    for budget in [&expired, &cancelled] {
        let (memory, active, admissions) = publication_scope(false);
        assert!(client.observe_root_view(selection, budget).is_err());
        assert!(
            client
                .observe_root_view_admitted(selection, budget, &memory)
                .is_err()
        );
        assert_eq!(admissions.load(AtomicOrdering::SeqCst), 0);
        assert_eq!(active.load(AtomicOrdering::SeqCst), 0);
        assert!(matches!(listener.accept(),Err(e) if e.kind()==std::io::ErrorKind::WouldBlock));
    }
    let (memory, active, admissions) = publication_scope(true);
    let result = client.observe_root_view_admitted(
        selection,
        &RequestBudgetV1::for_duration(Duration::from_secs(5)),
        &memory,
    );
    assert!(result.is_err() && !matches!(result, Err(NativeUdsError::Unknown(_))));
    assert_eq!(admissions.load(AtomicOrdering::SeqCst), 1);
    assert_eq!(active.load(AtomicOrdering::SeqCst), 0);
    assert!(matches!(listener.accept(),Err(e) if e.kind()==std::io::ErrorKind::WouldBlock));
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn root_observation_admitted_distinguishes_unsent_from_lost_reply()
-> Result<(), Box<dyn std::error::Error>> {
    let selection = ViewSelection::Exact(observation()?.view.identity);
    let directory = tempfile::tempdir()?;
    let socket = directory.path().join("root-cancelled-before-send.sock");
    let listener = UnixListener::bind(&socket)?;
    listener.set_nonblocking(true)?;
    let client = NativeUdsClient::new(socket);
    let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
    let (memory, active, admissions) = publication_scope(false);
    let cancelling_scope = MemoryScope::new(Arc::new(CancelOnFrameReservation {
        budget: budget.clone(),
        memory,
    }));
    let result = client.observe_root_view_admitted(selection, &budget, &cancelling_scope);
    assert!(matches!(result, Err(NativeUdsError::Refused(error))
        if error.code == NativeIndexErrorCode::Cancelled));
    assert!(admissions.load(AtomicOrdering::SeqCst) > 0);
    assert_eq!(active.load(AtomicOrdering::SeqCst), 0);
    assert!(matches!(listener.accept(), Err(error)
        if error.kind() == std::io::ErrorKind::WouldBlock));

    let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
    let (memory, active, _) = publication_scope(false);
    let (result, _) = exchange(selection, None, |client| {
        client.observe_root_view_admitted(selection, &budget, &memory)
    })?;
    assert!(matches!(result, Err(NativeUdsError::Transport(_))));
    assert_eq!(active.load(AtomicOrdering::SeqCst), 0);
    Ok(())
}

#[test]
fn root_observation_transport_loss_is_never_an_unknown_write()
-> Result<(), Box<dyn std::error::Error>> {
    let selection = ViewSelection::Exact(observation()?.view.identity);
    let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
    let (result, _) = exchange(selection, None, |client| {
        client.observe_root_view(selection, &budget)
    })?;
    assert!(matches!(result, Err(NativeUdsError::Transport(_))));
    Ok(())
}

#[test]
fn root_observation_preserves_canonical_refusals_and_charged_error_reply()
-> Result<(), Box<dyn std::error::Error>> {
    let selection = ViewSelection::Exact(observation()?.view.identity);
    let error = NativeIndexWireError {
        code: NativeIndexErrorCode::Conflict,
        message: "fixed root observation refusal".into(),
    };
    let response = NativeIndexResponse::Error(error.clone());
    let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
    let (result, _) = exchange(selection, Some(response.clone()), |client| {
        client.observe_root_view(selection, &budget)
    })?;
    assert!(matches!(result,Err(NativeUdsError::Refused(actual)) if actual==error));
    #[cfg(target_os = "linux")]
    {
        let (memory, active, _) = publication_scope(false);
        let (result, _) = exchange(selection, Some(response.clone()), |client| {
            client.observe_root_view_admitted(selection, &budget, &memory)
        })?;
        let result = result?;
        assert_eq!(result.response(), &response);
        assert!(active.load(AtomicOrdering::SeqCst) > 0);
        drop(result);
        assert_eq!(active.load(AtomicOrdering::SeqCst), 0);
    }
    Ok(())
}

// Classifier coverage is distinct from the IPC actual-process regressions.
#[test]
fn prewrite_peer_refusal_is_not_submit_unknown_v1() {
    use quanta_index_ipc::PeerBindingRefusalV1 as Refusal;
    let operation = key(93);
    let budget = RequestBudgetV1::for_duration(Duration::from_secs(3));
    for refusal in [
        Refusal::Unsupported,
        Refusal::UnsupportedRoute,
        Refusal::ProcessExited,
        Refusal::ForeignProcess,
        Refusal::InvalidKernelCredentials,
        Refusal::Kernel {
            operation: "poll",
            errno: 5,
        },
    ] {
        let result = classify_submit_result(
            Err(NativeUdsError::PeerBindingRefused(refusal)),
            operation,
            &budget,
        );
        assert!(
            matches!(result, Err(NativeUdsError::PeerBindingRefused(actual)) if actual == refusal)
        );
        assert!(
            matches!(classify_write_stage_result(operation, &budget, Err(NativeUdsError::PeerBindingRefused(refusal))),
            Err(NativeUdsError::PeerBindingRefused(actual)) if actual == refusal)
        );
        assert!(
            matches!(AdmittedWireError::from_ipc(IpcError::PeerBindingRefused(refusal), &budget).for_operation(Some(operation)),
            NativeUdsError::PeerBindingRefused(actual) if actual == refusal)
        );
    }
    assert!(
        matches!(classify_submit_result(Err(NativeUdsError::Transport("response lost after send".into())), operation, &budget),
        Err(NativeUdsError::Unknown(actual)) if actual == operation)
    );
    assert!(
        matches!(AdmittedWireError::from_ipc(IpcError::Io(std::io::Error::other("response lost after send")), &budget).for_operation(Some(operation)),
        NativeUdsError::Unknown(actual) if actual == operation)
    );
}

#[cfg(target_os = "linux")]
#[test]
fn candidate_installation_admitted_keeps_same_connection_peer_and_refuses_invalid_identity_v1()
-> Result<(), Box<dyn std::error::Error>> {
    use quanta_index_contract::native_protocol::NativeCandidateInstallationV1;

    let expected = NativeCandidateInstallationV1 {
        config_sha256: Digest([41; 32]),
        root_nonce: Digest([42; 32]),
        root_device: 43,
        root_inode: 44,
    };
    let request = NativeIndexRequest::ObserveCandidateInstallationV1;
    let budget = RequestBudgetV1::for_duration(Duration::from_secs(5));
    let (memory, active, _) = publication_scope(false);
    let (result, body_bytes) = exchange_request(
        request.clone(),
        Some(NativeIndexResponse::CandidateInstallationV1(expected)),
        |client| client.observe_candidate_installation_admitted_v1(&budget, &memory),
    )?;
    let result = result?;
    assert_eq!(*result.observation_v1(), expected);
    assert_eq!(
        result.peer_process_v1().credentials_v1().pid,
        Some(std::process::id())
    );
    assert!(result.peer_process_v1().pidfd_v1().is_ok());
    assert!(body_bytes > 0 && active.load(AtomicOrdering::SeqCst) > 0);
    drop(result);
    assert_eq!(active.load(AtomicOrdering::SeqCst), 0);

    for (case, observed) in [
        (
            "zero config",
            NativeCandidateInstallationV1 {
                config_sha256: Digest([0; 32]),
                ..expected
            },
        ),
        (
            "zero nonce",
            NativeCandidateInstallationV1 {
                root_nonce: Digest([0; 32]),
                ..expected
            },
        ),
        (
            "zero inode",
            NativeCandidateInstallationV1 {
                root_inode: 0,
                ..expected
            },
        ),
    ] {
        let (memory, active, _) = publication_scope(false);
        let (result, _) = exchange_request(
            request.clone(),
            Some(NativeIndexResponse::CandidateInstallationV1(observed)),
            |client| client.observe_candidate_installation_admitted_v1(&budget, &memory),
        )?;
        assert!(matches!(result, Err(NativeUdsError::Protocol(_))), "{case}");
        assert_eq!(active.load(AtomicOrdering::SeqCst), 0, "{case}");
    }

    let (memory, active, _) = publication_scope(false);
    let (result, _) = exchange_request(
        request.clone(),
        Some(NativeIndexResponse::RootScopedView(observation()?)),
        |client| client.observe_candidate_installation_admitted_v1(&budget, &memory),
    )?;
    assert!(matches!(result, Err(NativeUdsError::Protocol(_))));
    assert_eq!(active.load(AtomicOrdering::SeqCst), 0);

    let refusal = NativeIndexWireError {
        code: NativeIndexErrorCode::Conflict,
        message: "candidate installation refused".into(),
    };
    let (memory, active, _) = publication_scope(false);
    let (result, _) = exchange_request(
        request,
        Some(NativeIndexResponse::Error(refusal.clone())),
        |client| client.observe_candidate_installation_admitted_v1(&budget, &memory),
    )?;
    assert!(matches!(result, Err(NativeUdsError::Refused(actual)) if actual == refusal));
    assert_eq!(active.load(AtomicOrdering::SeqCst), 0);
    Ok(())
}

#[test]
fn candidate_installation_admitted_decoder_accepts_fixed_wire_v1()
-> Result<(), Box<dyn std::error::Error>> {
    let envelope = NativeIndexResponseEnvelope {
        request_id: 71,
        payload: NativeIndexResponse::CandidateInstallationV1(
            quanta_index_contract::native_protocol::NativeCandidateInstallationV1 {
                config_sha256: Digest([41; 32]),
                root_nonce: Digest([42; 32]),
                root_device: 43,
                root_inode: 44,
            },
        ),
    };
    let frame = quanta_index_ipc::encode_response(&envelope)?;
    assert_eq!(
        admitted_reply_v1::decode(frame.get(4..).ok_or("short frame")?)?,
        envelope
    );
    Ok(())
}
