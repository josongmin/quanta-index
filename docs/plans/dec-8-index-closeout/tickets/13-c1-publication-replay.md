# 13 · C1 게시와 원 operation 재생

**W1 · P0.** [01 C1 계약](01-c1-contract.md)에 의존한다. S E04-03/05와 Q INC-01·IFX150의 기존 SDK·Watch·Q terminal owner가 맡는다. 11/12와 같은 후보로 [21 Warm 수락](21-warm-delta-acceptance.md)에 인계한다.

## 12월 9일 재감사와 종료 순서

**판정.** S 소유 수정 4건은 격리 tree `9f57d6da107ea0265835d33f148dd093f1f6cf7d`에 있다. 기준은 S `529137975775`와 Q `a7c1674fddc7`이다. 감사 시점 S `383c28f84664`의 대상 5개 파일은 후보 기준과 같고, 결합 패치의 적용 검사와 `git diff --check`는 통과했다. 네 owner 요청의 검증 상태와 W2/W3의 입장 상태는 아래에 기록한다. [결합 패치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-13-cas-intent-v1/s-13-combined.patch)

**S 로컬 main.** `20ad7eddace5`에 원 intent의 잠금 내 CAS 검증, `AlreadyConsumed`의 참여자·내구 completion/closeout 검증과 CAS 회귀 fixture를 반영했다. 커밋 훅의 Rust 포맷과 정적 안전 검사를 통과했다. S의 Q `Unknown`/레거시 `Published` 재생 수정 및 별도 closeout 회귀는 격리 후보다. 이를 담은 S 파일 3개의 포맷 전용 차이는 +1,244/-561줄이다. 포맷과 소유 수정을 별도 패치로 분리했으며 순서대로 적용한 격리 tree의 포맷과 패치 검사를 통과했다. [S E05](../../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/05-facts-replay.md#dec09-e05-c1-replay-integration) · [격리 패치와 해시](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/lane-13-dec09-audit/main-integration/S-replay-format-isolated.json)

| S 소유 경계 | 후보의 동작 | 중앙 요청과 분모 |
| --- | --- | --- |
| transaction-bound Source CAS | 잠금 안에서 원 intent를 읽고 그 intent가 발급할 포인터와 대조한다. intent 부재·같은 키의 다른 snapshot은 포인터 공개 전에 거절한다. | [DEC8-13-cas-intent-owner-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-13-cas-intent-owner-v1.json) · RED 1 / GREEN 1 |
| 이미 완료된 participant closeout | 원 참여자와 내구 completion을 대조하고, 그 completion이 가리키는 내구 closeout을 검증한다. 이전 분기는 `AlreadyConsumed`에서 바로 성공을 반환했다. 재호출 중 증거가 없으면 거절하며 기존 복구 경로가 판단한다. | [DEC8-13-consumed-closeout-owner-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-13-consumed-closeout-owner-v1.json) · RED 1 / GREEN 1 |
| Q `Unknown` 재개 | 현재 Q가 보유한 원 Stage fence와 전체 receipt를 readback한 뒤 원 Submit을 허용한다. 없거나 바뀐 Stage는 추가 Submit 없이 거절한다. | [DEC8-13-q-stage-fence-owner-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-13-q-stage-fence-owner-v1.json) · RED 1 / GREEN 3 |
| 레거시 Resume에서 Q `Published` 확인 | 원 operation·mode·canonical request ref를 `OperationRequestIdentityV1`로 대조한다. 그 경계 뒤의 두 번째 Submit을 없앴다. | [DEC8-13-terminal-readback-owner-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-13-terminal-readback-owner-v1.json) · RED 1 / GREEN 2 |

중앙에 등록된 RED 4 / GREEN 7은 **요청 분모**다. 네 실행의 종료 영수증을 아직 확인하지 못했다. 13 사전 검토는 `READY_STATIC`, 본문 0이다. 한 요청에서 다음 단계로 넘어갈 때는 같은 동결의 예상 RED 실패 지점, GREEN 본문과 exit 0을 확인한다. 컴파일·선택·취소는 RED를 충족하지 않는다. 기존 J03 Catalog 503/503, SDK/Contract/IPC 16/16, Runtime 5/5는 각각 `ee55b1da4`, `c7973878e`, `24cbaa2d5`의 원장에 귀속한다. [DEC8-13-publication-preflight-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-13-publication-preflight-v1.json)

### 지금 할 순서

1. **13 소유 검증과 01 Core를 병행한다.** 중앙은 위 네 요청의 기존 ID에서 결과를 수거하고 실패가 있으면 첫 원인만 다음 후보에서 수정한다. 01 오너는 `quanta-core-contract`의 no-default libtest에서 `delta_authority_v2/graph_ops_helpers/tests_v3.rs:131`의 `crate::test_utils::make_query_key` 누락(E0425)을 고쳐 Core exact를 다시 실행한다. 01 Wire는 1/1·exit 0, Core는 컴파일 실패·본문 0/1·exit 101이다. Wire 결과는 원 동결에 귀속한다. [DEC8-01-owner-exacts-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-01-owner-exacts-v1.json)
2. **공용 wire 한 후보를 만든다.** 01이 Source manifest·Current V4, intent V13, Q FD7·writer ACK8의 최종 필드와 구형 record 판독 경계를 고정한다. 13 S는 원 repo·peer·operation·attempt·request/claim·base/target cut을 intent/Current에 묶고, 같은 cut의 Workspace/Analysis/Product와 인증 Q terminal을 대조하는 읽기 경로를 기존 SDK Apply/Rollback과 Watch Changed에 연결한다. 13 Q는 같은 신원의 Stage/terminal 생산자와 FD/ACK 검증기를 함께 연결한다. Q의 물리 root/transition digest는 독립 축으로 검증한다. 구형 V1/FD6의 비교는 해당 포맷의 판독 경계에 유지한다. [DEC8-01-contract](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-01-contract.json) · [Q FD6 비교](../../../../crates/quanta-index-contract/src/native_cutover_evidence_v1/source_only_v6.rs#L122)
3. **Q 합류에서 두 결정만 먼저 닫는다.** S replay 소비자가 유효 lease 동안 요구하는 대상이 immutable row/ref, Published view, request object 중 어디까지인지 실제 caller로 정한다. Q의 현재 보호는 현행 effective/source 역할 중심이다. 과거 request object까지 필요하면 Q Catalog에 원 operation·lease 만료/해제 신원을 전달하고 기존 terminal custody·reclaim에 연결한다. 같은 key의 foreign request·만료된 Unknown·reclaim과 replay 경합에서 추가 effect 0을 확인한다. 동시에 Q SDK의 공유 dirty `request_envelope`은 raw `request(StageSource*)`의 기존 canonical ACK/`Unknown(operation)` 검사를 제거하고, admitted 경로는 검사를 보유한다. 임의로 합류하지 말고 raw API를 유지하면 기존 J03 계약과 raw/admitted 오라클을 복구하고, 폐기한다면 호출자와 공개 계약을 함께 전환한다. Q Catalog/selection 합류 순서는 13→15→22다. [Q request custody](../../../../crates/quanta-index-catalog/src/native/authority/publication_request_custody.rs#L602) · [Q SDK raw 경로](../../../../crates/quanta-index-sdk/src/native_uds.rs#L803)
4. **11·12·13을 묶어 W2로 보낸다.** 11은 동일 Source cut의 보호된 Store HEAD와 selected revision 핸들을, 12는 predecessor retirement 후에도 해당 Source/Output을 소비하는 실제 SDK/Watch 경로를 제공한다. 현재 11 selected handoff와 12 disk oracle은 `READY_STATIC`이다. 21은 같은 S/Q/G 후보에서 새 PID, 두 writer epoch 경합, predecessor가 없는 상태의 명시적 FULL, 독립 FULL과 결과 대조를 수행한다. 운영 Catalog를 요구하는 경로는 16이 제공하는 원 예약·claim의 Source apply와 Q private prepare 증거를 추가로 소비한다. 16은 독립 내구화 지점, producer sequence/time, 재생 가능한 증거가 없어 `BLOCKED`다. [DEC9-11-store-selected-c1-handoff-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-11-store-selected-c1-handoff-v1.json) · [DEC8-12-selected-revision-disk-oracle-preflight-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-12-selected-revision-disk-oracle-preflight-v1.json) · [DEC8-16-prepared-producer-supply](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-16-prepared-producer-supply.json) · [W2 통합 상태](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-21-status.json)
5. **W3는 승인 설치 입력이 있는 exact부터 판정한다.** `04`의 승인 CURRENT 또는 독립 승인 후계, 동결 S/Q/G·유효 lease, 승인 Q/SQL 이미지와 각각의 SHA를 결속한다. F04는 활성 설치·Facts/key, Watch Changed는 scan-worker ELF/SHA, 응답 유실은 보호 전용 fixture를 추가한다. 04 approved role 공급은 0/4이며 signed 제품 본문은 `BLOCKED`/`NOT_RUN`이다. 비서명 SDK DELTA origin 수락·Watch origin 거절은 같은 후보에서 별도 owner exact로 판정한다. [DEC8-04-supply](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json)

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
