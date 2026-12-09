# 13 · C1 게시와 원 operation 재생

**W1 · P0.** [01 C1 계약](01-c1-contract.md)에 의존한다. S E04-03/05와 Q INC-01·IFX150의 기존 SDK·Watch·Q terminal owner가 맡는다. 11/12와 같은 후보로 [21 Warm 수락](21-warm-delta-acceptance.md)에 인계한다.

## 12월 9일 재감사와 종료 순서

**판정.** S 소유 수정 4건은 격리 tree `9f57d6da107ea0265835d33f148dd093f1f6cf7d`에 있다. 기준은 S `529137975775`와 Q `a7c1674fddc7`이다. 감사 시점 S `383c28f84664`의 대상 5개 파일은 후보 기준과 같고, 결합 패치의 적용 검사와 `git diff --check`는 통과했다. 네 owner 요청의 검증 상태와 W2/W3의 입장 상태는 아래에 기록한다. [결합 패치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-13-cas-intent-v1/s-13-combined.patch)

**S 로컬 main.** `20ad7eddace5`에 원 intent의 잠금 내 CAS 검증, `AlreadyConsumed`의 참여자·내구 completion/closeout 검증과 CAS 회귀 fixture를 반영했다. 커밋 훅의 Rust 포맷과 정적 안전 검사를 통과했다. S의 Q `Unknown`/레거시 `Published` 재생 수정 및 별도 closeout 회귀는 격리 후보다. 이를 담은 S 파일 3개의 포맷 전용 차이는 +1,244/-561줄이다. 포맷과 소유 수정을 별도 패치로 분리했으며 순서대로 적용한 격리 tree의 포맷과 패치 검사를 통과했다. [S E05](../../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/05-facts-replay.md#dec09-e05-c1-replay-integration) · [격리 패치와 해시](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/lane-13-dec09-audit/main-integration/S-replay-format-isolated.json)

**S 재생 합류 후보.** `ccc3819668fc`(tree `06419da12ccb`)에 원 요청 대조를 `Resume` 앞으로 옮겼다. `Pending`은 key·request ref·mode가 맞을 때만 Resume을 한 번 보낸다. `Published`는 identity와 metadata를 읽고, Stage 없는 `Unknown`은 추가 전송 없이 복구 필요를 반환한다. 현재 Q Stage receipt를 확인한 이후에만 재개 Submit을 허용하는 수정과 consumed closeout 회귀도 포함했다. 세 Rust 파일의 포맷 정리는 별도 선행 커밋이다. 기존 Source CAS·closeout 생산 코드 `20ad7eddace`는 main에 있다. 새 후보는 중앙 RED 1 / GREEN 10을 요청했고, 동일 동결의 실행 영수증을 확인한 뒤 main에 인수한다. [중앙 좁은 실행](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-13-replay-main-owner-v1.json) · [동결 후보와 포맷·소유 패치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-13-replay-main-owner-v1/frozen-inputs.json)

| S 소유 경계 | 후보의 동작 | 중앙 요청과 분모 |
| --- | --- | --- |
| transaction-bound Source CAS | 잠금 안에서 원 intent를 읽고 그 intent가 발급할 포인터와 대조한다. intent 부재·같은 키의 다른 snapshot은 포인터 공개 전에 거절한다. | [DEC8-13-cas-intent-owner-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-13-cas-intent-owner-v1.json) · RED 1 / GREEN 1 |
| 이미 완료된 participant closeout | 원 참여자와 내구 completion을 대조하고, 그 completion이 가리키는 내구 closeout을 검증한다. 이전 분기는 `AlreadyConsumed`에서 바로 성공을 반환했다. 재호출 중 증거가 없으면 거절하며 기존 복구 경로가 판단한다. | [DEC8-13-consumed-closeout-owner-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-13-consumed-closeout-owner-v1.json) · RED 1 / GREEN 1 |
| Q `Unknown` 재개 | 현재 Q가 보유한 원 Stage fence와 전체 receipt를 readback한 뒤 원 Submit을 허용한다. 없거나 바뀐 Stage는 추가 Submit 없이 거절한다. | [DEC8-13-q-stage-fence-owner-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-13-q-stage-fence-owner-v1.json) · RED 1 / GREEN 3 |
| 레거시 Resume에서 Q `Published` 확인 | 원 operation·mode·canonical request ref를 `OperationRequestIdentityV1`로 대조한다. 그 경계 뒤의 두 번째 Submit을 없앴다. | [DEC8-13-terminal-readback-owner-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-13-terminal-readback-owner-v1.json) · RED 1 / GREEN 2 |

중앙에 등록된 RED 4 / GREEN 7은 **요청 분모**다. 네 실행의 종료 영수증을 아직 확인하지 못했다. 13 사전 검토는 `READY_STATIC`, 본문 0이다. 한 요청에서 다음 단계로 넘어갈 때는 같은 동결의 예상 RED 실패 지점, GREEN 본문과 exit 0을 확인한다. 컴파일·선택·취소는 RED를 충족하지 않는다. 기존 J03 Catalog 503/503, SDK/Contract/IPC 16/16, Runtime 5/5는 각각 `ee55b1da4`, `c7973878e`, `24cbaa2d5`의 원장에 귀속한다. [DEC8-13-publication-preflight-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-13-publication-preflight-v1.json)

<a id="dec09-lane13-code-reaudit"></a>

### 현재 코드에서 확인한 잔여 작업

기준 S `b3271976038`, Q `b3359a7b3`. S `20ad7eddace`의 Source CAS 원 intent 대조와 `AlreadyConsumed` 내구 closeout 검증은 합류했다. S `b3271976038`은 보호 Store/Owner v11을 추가했다. S의 재생 후보 두 패치는 v11 위에서도 순서대로 적용되며 이전 후보와 결과 파일 3개의 바이트가 같다. 아래 두 W1 수정과 독립 closeout 회귀는 포맷 전용 변경과 분리된 상태다. [합류된 Source 가드](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/coordination/incremental_publication_runtime_v1/source_transaction_commit_v1.rs#L113) · [격리 패치와 해시](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/lane-13-dec09-audit/main-integration/S-replay-format-isolated.json)

| 오너·상태 | 실제 호출과 남은 변경 |
| --- | --- |
| **13 S · 미합류** | 공개 Apply의 cold retry, Rollback의 recorded restart 및 Watch의 terminal handoff가 기존 V7 경로를 소비한다. `Unknown + RecoverStaged`는 S witness의 operation과 owners를 확인한 뒤 Q의 현재 receipt 조회 없이 staged Submit을 보낸다. 기존 후보로 operation/correlation에서 전체 현재 receipt를 읽어 같은 fence·owners·context로 확인한다. Q는 receipt와 ingress를 검증하고 admission transaction에서 fence·봉인된 request custody를 다시 확인한다. 누락·회전·외래 receipt에서는 S Submit 0, 조회 후 fence 경합에서는 Q 신규 operation/게시 0을 각각 판정한다. [Apply](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/mutation_api.rs#L3302) · [Rollback](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/mutation_api.rs#L2320) · [Watch](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/coordination/change_event_recompute_invalidator/incremental_rail/native_delta_v3/consumer_v3/terminal_handoff_v3.rs#L1550) · [S Unknown](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-retrieval-kernel/src/index_sdk_ingress/native_source_publish_v1.rs#L2693) · [Q admission](../../../../crates/quanta-index-catalog/src/native/authority.rs#L4366) |
| **13 S · 미합류와 추가 코드** | 기존 집계 게시의 V3 경로는 `LegacyReplay`로 연결된다. 기존 후보는 Resume이 `Published`를 반환한 뒤의 두 번째 Submit을 immutable request 조회로 교체한다. **추가 감사에서 그 앞의 미검증 Resume을 확인했다.** 첫 Submit이 `Unknown`이면 현재 main과 후보 모두 identity 대조 전에 key만으로 Resume한다. Q는 `Pending`이면 보관된 body를 읽고 claim을 회전시켜 처리할 수 있다. 같은 key의 외래 Pending에서 Resume 전에 ref·mode를 대조하고 typed 거절해야 한다. 최초 응답이 불명확하며 원 Stage 증거도 없으면 재발급 경계를 명시한다. 기존 V7 `Status → identity → Pending Resume`를 기준으로 외래 Pending의 Resume·claim·게시 각각 0을 기존 회귀에 넣는다. [V3 실제 caller](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/retrieval/port_impls/index_projection_writer/source_bound_projection_assembly/authority_assembly/prepared_aggregate_owner_pipeline_v1.rs#L1951) · [Resume 앞 분기](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-retrieval-kernel/src/index_sdk_ingress/native_source_publish_v1.rs#L2905) · [terminal 뒤 Submit](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-retrieval-kernel/src/index_sdk_ingress/native_source_publish_v1.rs#L2978) · [Q Pending claim](../../../../crates/quanta-index-kernel/src/update.rs#L2973) |
| **13 Q · 공유 변경 조율** | S 제품의 FULL/DELTA Stage는 `stage_repository_sources_borrowed_admitted`를 사용한다. Q 공유 worktree에서 generic `request(StageSource*)`의 canonical ACK·`Unknown(operation)` 검사가 제거됐다. typed stage wrapper와 admitted 경로는 자체 검사를 보유한다. `191983e16`의 공개 raw 계약을 유지해 원 반례를 보존하거나 raw 호출·공개 계약을 같이 전환한다. 외부 raw 호출자는 확인 범위에서 특정하지 못했다. [S Stage](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-retrieval-kernel/src/index_sdk_ingress/native_source_publish_v1.rs#L1783) · [Q raw request](../../../../crates/quanta-index-sdk/src/native_uds.rs#L803) · [typed stage](../../../../crates/quanta-index-sdk/src/native_uds.rs#L1994) |
| **13 Q · phase별 보존 수락** | 확인한 terminal 소비 경로는 `Status`, immutable request ref, `PublishedViewMetadata`를 읽는다. 이 경로는 요청 body fetch나 과거 view pin을 요구하지 않는다. `Pending` Resume은 Q request body를 읽고, `Unknown` 재개는 현재 Stage fence·receipt·objects를 필요로 한다. terminal lease 동안 row/ref/metadata 재생을 확인하고 body 또는 과거 exact view를 다시 여는 통합 caller가 확인되면 그 범위의 custody를 연결한다. 현재 물리 보호는 effective/source와 boot 역할에 결속된다. [operation 조회](../../../../crates/quanta-index-kernel/src/update.rs#L2299) · [view metadata](../../../../crates/quanta-index-catalog/src/native/authority/publication_result.rs#L38) · [terminal 보존](../../../../crates/quanta-index-catalog/src/native/authority/terminal_custody.rs#L575) |
| **01·12·13 S/Q · 공용 코드 미완** | 실제 S terminal은 intent target digest를 구형 binding의 `physical_target_source_digest`와 대조한다. Q FD6/ACK7은 기존 물리 축을 사용한다. 01이 Source/Current V4·intent V13·Q FD7/ACK8 계약을 확정하면 기존 issuer/participant/SDK·Watch/Q writer·reader를 같은 S/Q/G에 연결한다. Source/Workspace·Analysis·Product/인증 Q가 같은 cut을 보여야 한다. Q 저장소 root/transition은 별도로 검증하고 구형 비교는 구형 reader에 둔다. Q Catalog/selection 합류 순서는 13→15→22다. [S terminal](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/coordination/incremental_publication_runtime_v1/source_terminal_authentication_v1.rs#L240) · [Q FD6/ACK7](../../../../crates/quanta-index-contract/src/native_cutover_evidence_v1/source_only_v6.rs#L122) · [01 계약](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-01-contract.json) |

### 실행과 인계 순서

1. **13은 두 격리 수정과 독립 closeout 회귀를 합류시키고, 새로 확인한 pre-Resume gap을 고친다.** S fixture에서 외래 Pending, 동일 operation Pending, 오래된/외래 Stage, `Published` 후 읽기 전용의 transport를 단계별로 확인한다. Q raw 공개 계약은 Q SDK 오너와 조율한다. 네 기존 owner 요청은 아직 결과 파일이 없으며 RED 4 / GREEN 7은 요청 본문 수다. 별도 정적 재대조 요청은 본문 0이다. [13 main 재대조 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-13-main-replay-reconciliation-preflight-v1.json)
2. **01은 Core만 수리 후 재검증한다.** Wire는 1/1·exit 0이다. Core no-default libtest는 `graph_ops_helpers/tests_v3.rs:131`의 cfg 제한 `make_query_key` 호출이 E0425로 실패해 본문 0/1·exit 101이다. [01 실행 영수증](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-01-owner-exacts-v1.json)
3. **11·12·13으로 W2 후보를 만든다.** 11 Store v11은 합류했다. 그 ordinary guard는 Java Facts `.into()` E0283으로 본문 0·exit 101이며, v11의 구조 exact와 실제 보호 reader는 미실행이다. 별도 UID, 동일 cut의 Source pointer·Workspace HEAD·Owner lineage와 독립 baseline/postimage가 필요하다. 12의 selected revision disk oracle과 Warm admission은 `READY_STATIC` 본문 0이다. 16이 필요한 운영 Catalog에만 실제 Source apply와 Q durable prepare sequence/time을 받는다. 21은 통합 후보에서 두 PID·writer epoch, CAS/HEAD/ACK 절단, 같은 operation 재생과 독립 FULL을 확인한다. [11 컴파일 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-11-main-v11-ordinary-guard-v1.json) · [11 보호 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-11-unsigned-w2-protected-reader-supply-v2.json) · [12 판독](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-12-selected-revision-disk-oracle-preflight-v1.json) · [16 생산자](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-16-prepared-producer-supply.json) · [21 상태](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-21-status.json)
4. **04의 승인 설치 이후 해당 W3 실명을 판정한다.** 승인 role은 0/4다. 동일 설치·S/Q/G·Q/SQL 이미지 SHA·활성 lease를 결속한다. F04는 활성 Facts/key, Watch Changed는 scan-worker ELF/SHA, 응답 유실은 보호 fixture가 추가로 필요하다. 비서명 SDK DELTA origin 수락·Watch origin 거절은 별도 owner exact다. [04 공급](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json)

### 실제 프로세스의 판정 경계

| 절단/재시작 입력 | 확인할 효과 |
| --- | --- |
| pre-CAS와 외래 intent/Current | 유효한 원 intent·lease만 첫 CAS를 허용한다. 정상 변경은 Source CAS 성공 1회, foreign·stale writer는 성공 0회다. |
| post-CAS/pre-HEAD, post-HEAD/pre-ACK | 새 PID가 원 Source pointer·Store HEAD·참여자·Q를 각각 읽고 같은 operation을 정산한다. 추가 Source CAS 0회다. |
| Q `Unknown`·`Pending`과 Q 응답 유실 | 허용된 원 Submit/Resume 전송을 별도 계수한다. 같은 immutable operation으로 수렴하고 신규 Q operation과 중복 게시가 각각 0이다. |
| 인증 Q terminal·ACKed·늦은 외래 응답 | 원 request ref·Q view·peer·Host와 승인 식별자를 대조한다. 새 Source CAS, mutation Submit, Resume, 신규 Q 게시가 각각 0이다. |
| writer epoch 교체 및 FULL 복구 | 두 PID 중 한 writer만 새 epoch에서 전진한다. 이전 writer의 늦은 write는 0이며, 새 PID가 대조용 독립 FULL과 동일한 cut을 읽는다. |

## 경계와 변경

S `mutation_api/cold_rollback_entry_v1.rs`, `indexing_api/completed_native_final_cold_v12.rs`, Runtime `native_cold_checkpoint_v16.rs`, Source pointer/Workspace manifest와 Q SourceStage·ACK가 대상이다. SDK·Watch의 실제 cold Apply/Rollback/Changed caller가 C1 발급·복원 타입을 소비하는지 먼저 추적한다.

1. 기존 intent와 Q operation을 repo/peer 범위, 원 operation·attempt, canonical request/claim, base/target cut에 결속한다. 동일 키로 다른 입력이 오면 typed conflict다. Q terminal evidence에는 새 C1 증거와 별도 Q 물리 digest를 검증한다. 구형 V1 digest를 요구하는 검증 분기는 구형 durable record에서 사용한다. 공개 성공은 같은 cut의 Source·Workspace/Analysis/Product와 인증 Q terminal을 대조한 뒤 반환한다. 진행 중 포인터가 섞인 재개 요청은 기존 완전 뷰 또는 typed pending/거절로 정산한다.
2. 각 phase가 사용하는 내구 판정을 아래 표로 검증한다. transport 시도 수, Source CAS 시도/성공, Q operation 생성/공개를 각각 센다. 응답 손실 복구는 같은 요청의 증거를 재사용한다. 유효한 재시도 lease가 참조하는 terminal을 보존한다. 보존 범위를 지난 status unknown이나 외래 predecessor/Current/ACK/manifest·빠진 capsule은 재발급 근거가 없는 경우 typed 거절하고 추가 효과 0으로 종료한다. [동일 키·요청 검증과 안전한 재시도](https://aws.amazon.com/builders-library/making-retries-safe-with-idempotent-APIs/)
3. `21`의 통합 후보에서 writer lease/epoch를 먼저 회수·전환해 구 writer의 늦은 commit과 stale CAS를 차단한다. C1 predecessor 없는 저장소는 동일 승인 cut의 명시적 FULL로 이행한다. 첫 호환 불가능한 durable write 이후에는 최신 수락 operation까지 빠짐없이 복원·재생하고 독립 readback이 성공한 호환 후보로 전진 복구한다. 복원·재생 연속성을 증명할 수 없으면 해당 저장소의 쓰기를 중단한다.

| 새 PID가 확인한 상태 | 재개 동작과 관측 |
| --- | --- |
| `Prepared`, Source 전환 미확인 | 인증 pointer와 predecessor를 먼저 읽는다. 원 intent와 유효 lease가 있으면 같은 CAS를 재개한다. 성공한 Source CAS는 정상 변경당 1회이고 stale writer와 실패한 CAS는 별도 계수다. |
| 인증 Source pointer 공개, closeout 미완료 | Source CAS를 다시 실행할 필요 없이 정확한 원 intent의 Store HEAD·참여자와 Q 작업을 정산한다. Source/HEAD 동시 성공을 추정하지 않는다. |
| Q 상태 `Unknown` / `Pending` | 기존 dispatch의 같은 sealed Submit / Resume로 전진할 수 있다. 새 operation 또는 중복 Q publish는 0이다. |
| 인증 Q terminal / `Acked` | 원 row를 대조해 closeout하거나 ACK를 재생한다. 새 Source CAS, Q mutation Submit, 신규 Q publish는 각각 0이다. |

**범위 밖.** S E03 운영 Dirty Catalog의 실제 Source/Product 관측 생산과 approval은 그 E03 오너가 맡는다. 이 티켓에서 관측 시각·sequence를 합성하거나 두 번째 terminal/dispatcher를 만들지 않는다. Q의 물리 target digest는 C1 root로 치환하지 않는다.

**충돌 및 인계.** SDK mutation/cold와 Runtime checkpoint는 12의 Facts/QE caller와 겹친다. 13은 terminal·replay hunk만 소유하고 12의 verified Source/Output handle을 소비한다. Q SourceStage/ACK는 기존 J03 owner와 diff를 대조해 한 번만 변경한다.

## 종료 판정

- 같은 후보에서 기존 exact 각각 1/1·exit 0을 확인한다. 원 suite는 `ifx150-native-source-only-normal-rollback-owner-v7`, `ifx150-native-source-only-watch-admission-owner-v7`, `ifx150-native-source-only-watch-ordered-record-only-owner-v7`, `ifx150-source-only-sdk-delta-origin-runtime-owner`, `ifx150-native-delta-q-submit-reply-loss-product-owner`, `ifx150-signed-native-facts-resync-process-cuts-owner`다. F04는 Apply와 Rollback을 한 본문에서, 비서명 origin exact는 SDK 수락과 Watch 거절을 한 본문에서 검사한다. 12월 8일 원장의 여섯 selector 해석과 실제 제품 본문 수는 별도 집계다.
- pre-CAS, post-CAS/pre-HEAD, post-HEAD/pre-ACK, 응답 유실, writer 교체 중 두 PID 경합을 실제 복구 caller에서 실행한다. same-key/different-intent와 늦은 응답도 넣는다. 새 PID가 원 terminal·Source·Q peer·Host와 독립 FULL을 대조하고, 각 phase의 허용 transport 및 효과 수가 위 표와 일치해야 한다. [실제 recovery 분류](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-execution/src/coordination/durable_source_publication_transaction_v1.rs#L1895)
- signed 설치 입력이 없으면 cold 제품 본문은 `BLOCKED`/`NOT_RUN`으로 남기고 비서명 owner 회귀만 완료 처리한다.

근거 [S E05 caller와 원 selector](</Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/05-facts-replay.md>), [Q INC-01 이관](../EVIDENCE.md#q-inc01), [IFX150 응답 유실 oracle](../../../../../semantica-codegraph-v2/tools/testing/suite-registry-v1.yaml#L15031).
