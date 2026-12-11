use std::{
    path::Path,
    sync::{Mutex, mpsc},
    thread,
    time::Duration,
};

use super::super::super::super::{
    Digest, OwnerMutation, SourceInput, SourceTextAdmission, UpdateRequest, operation,
    prepare_text_mutations_in_ingress,
};
use super::super::expected_owner;
use super::{
    AnchoredTextLayout, CANDIDATE_QUERY, Experiment, FILES_PER_PUBLICATION, Fixture, IndexError,
    NativeIndexRequest, NativeIndexResponse, NativeReadSessionConfig, NativeServiceGuard,
    NativeTextPathPageV1, NativeUdsClient, REVISION, RepoId, RequestBudgetV1, SOURCES, TestResult,
    ViewRef, ViewSelection, anchored_service_with_layout, anchored_service_with_session_config,
    assert_page, budget, choose_rows, latest, native_text_request, view_pin_count,
};

const ENTER_TIMEOUT: Duration = Duration::from_secs(15);
const PUBLISH_TIMEOUT: Duration = Duration::from_secs(15);
const RELEASE_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug)]
pub(super) struct PackOpenPause {
    channels: Mutex<Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
}

impl PackOpenPause {
    fn new() -> (Self, mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (entered_send, entered) = mpsc::channel();
        let (resume, resume_recv) = mpsc::channel();
        (
            Self {
                channels: Mutex::new(Some((entered_send, resume_recv))),
            },
            entered,
            resume,
        )
    }

    pub(super) fn after_open(&self) -> Result<(), IndexError> {
        let channels = self
            .channels
            .lock()
            .map_err(|_| IndexError::BackendViolation("pack pause poisoned".into()))?
            .take();
        if let Some((entered, resume)) = channels {
            entered
                .send(())
                .map_err(|_| IndexError::BackendViolation("pack entry receiver closed".into()))?;
            resume
                .recv_timeout(RELEASE_TIMEOUT)
                .map_err(|_| IndexError::BackendViolation("pack pause expired or closed".into()))?;
        }
        Ok(())
    }
}

fn baseline(
    fixture: &Fixture,
    layout: AnchoredTextLayout,
) -> TestResult<(ViewRef, NativeTextPathPageV1)> {
    let service = anchored_service_with_layout(fixture.root.path(), &fixture.socket, layout)?;
    let guard = NativeServiceGuard::start(service);
    let result = (|| -> TestResult<_> {
        let client = NativeUdsClient::new(fixture.socket.as_path());
        let view = latest(fixture, &client)?.identity;
        let protected = REVISION.ranked_scope(view)?;
        let session =
            client.open_protected_text_read_session_v1(protected.clone(), [85; 32], &budget())?;
        let page = client.search_protected_text_path_page_v1(
            &session,
            &protected,
            layout.text_spec().instance,
            native_text_request(CANDIDATE_QUERY, 4),
            None,
            &budget(),
        );
        let release = client.release_read_session(&session, &budget());
        let page = page?;
        let _released = release?;
        fixture.assert_rare_rank(view, &page.ranked)?;
        Ok((view, page))
    })();
    let stopped = guard.stop();
    let result = result?;
    stopped?;
    Ok(result)
}

fn prepare_advance(client: &NativeUdsClient<&Path>, view: ViewRef) -> TestResult<UpdateRequest> {
    let publications = SOURCES.div_ceil(FILES_PER_PUBLICATION);
    let next_sequence = u64::try_from(publications)?
        .checked_add(2)
        .ok_or("test publication sequence overflow")?;
    let mut key = operation(next_sequence);
    key.workspace = view.workspace;
    let ingress = client.begin_input(key, &budget())?;
    let NativeIndexResponse::StagedSources(sources) = client.request(
        NativeIndexRequest::StageRepositorySources {
            ingress,
            repository: RepoId::new(REVISION.repo)?,
            inputs: vec![SourceInput {
                path: "src/after-publication.rs".into(),
                bytes: b"let rare common = ::needle; // published later\n".to_vec(),
                text: SourceTextAdmission::Utf8 {
                    policy: Digest([31; 32]),
                },
                language: None,
            }],
        },
        &budget(),
    )?
    else {
        return Err("concurrent publication could not stage its Source".into());
    };
    let [source] = sources.as_slice() else {
        return Err("concurrent publication must stage exactly one Source".into());
    };
    let owner = expected_owner(SOURCES)?;
    assert_eq!(owner.producer, key.producer);
    prepare_text_mutations_in_ingress(
        client,
        view,
        ingress,
        [OwnerMutation {
            owner,
            expected: None,
            next: Some(*source),
        }],
    )
}

#[test]
#[ignore = "W0 public exact over a pinned raw-pack FD while a newer Source view publishes"]
fn layered_16388_raw_pack_keeps_pinned_page_during_source_publish() -> TestResult {
    let fixture = Fixture::prepare_corpus(SOURCES, false)?;
    let layout = AnchoredTextLayout::SegmentedLayeredV2;
    let (view, expected) = baseline(&fixture, layout)?;
    let (packs, _) = fixture.pack(choose_rows()?)?;
    let experiment = Experiment::new(packs, view, fixture.cut);
    let service = anchored_service_with_session_config(
        fixture.root.path(),
        &fixture.socket,
        layout,
        NativeReadSessionConfig::default(),
        |reader| experiment.wrap(reader),
    )?;
    let (pause, entered, resume) = PackOpenPause::new();
    experiment.bind_io_with_pause(&service, Some(pause))?;
    let guard = NativeServiceGuard::start(service);
    let result = (|| -> TestResult {
        let client = NativeUdsClient::new(fixture.socket.as_path());
        let update = prepare_advance(&client, view)?;
        let pins = view_pin_count(fixture.root.path(), view)?;
        let protected = REVISION.ranked_scope(view)?;
        let session =
            client.open_protected_text_read_session_v1(protected.clone(), [86; 32], &budget())?;
        let overlapped = thread::scope(|scope| -> TestResult<_> {
            let reader = scope.spawn(|| {
                let client = NativeUdsClient::new(fixture.socket.as_path());
                client.search_protected_text_path_page_v1(
                    &session,
                    &protected,
                    layout.text_spec().instance,
                    native_text_request(CANDIDATE_QUERY, 4),
                    None,
                    &budget(),
                )
            });
            let published = (|| -> TestResult {
                entered.recv_timeout(ENTER_TIMEOUT)?;
                assert_eq!(experiment.live_pack_fds()?, 1);
                assert!(view_pin_count(fixture.root.path(), view)? > pins);
                let unpinned_view = ViewRef {
                    digest: Digest([0; 32]),
                    ..view
                };
                assert_ne!(unpinned_view, view);
                assert_eq!(view_pin_count(fixture.root.path(), unpinned_view)?, 0);
                let publication = RequestBudgetV1::for_duration(PUBLISH_TIMEOUT);
                let new_view =
                    crate::publication_settle::submit_and_settle(&client, &update, || {
                        publication.clone()
                    })?;
                assert!(new_view.sequence > view.sequence);
                let current = client.read_view(
                    ViewSelection::Latest {
                        workspace: view.workspace,
                        epoch: view.epoch,
                    },
                    &budget(),
                )?;
                assert_eq!(current.identity, new_view);
                assert_ne!(current.source, fixture.cut);
                assert_eq!(experiment.live_pack_fds()?, 1);
                assert!(view_pin_count(fixture.root.path(), view)? > pins);
                Ok(())
            })();
            let signal = resume.send(());
            let page = reader.join().map_err(|_| "overlapped query panicked")?;
            published?;
            signal?;
            Ok(page?)
        });
        let release = client.release_read_session(&session, &budget());
        let pinned_page = overlapped?;
        let _released = release?;
        assert_eq!(pinned_page.ranked.ranking.view, view);
        assert_page(&pinned_page, &expected)?;
        assert_eq!(experiment.live_pack_fds()?, 0);
        assert_eq!(view_pin_count(fixture.root.path(), view)?, pins);
        let observed = experiment
            .observed
            .lock()
            .map_err(|_| "pack observations poisoned")?;
        let [query] = observed.as_slice() else {
            return Err("overlap did not produce exactly one packed query".into());
        };
        super::assert_sparse_source_authentications(*query);
        Ok(())
    })();
    let stopped = guard.stop();
    result.and(stopped)
}
