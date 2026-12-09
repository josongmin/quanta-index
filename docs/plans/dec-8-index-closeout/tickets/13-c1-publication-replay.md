# 13 · C1 게시와 원 operation 재생

**W1 · P0.** [01 C1 계약](01-c1-contract.md)에 의존한다. S E04-03/05와 Q INC-01·IFX150의 기존 SDK·Watch·Q terminal owner가 맡는다. 11/12와 같은 후보로 [21 Warm 수락](21-warm-delta-acceptance.md)에 인계한다.

## 12월 9일 재감사와 종료 순서

**S 로컬 main.** `20ad7eddace5`의 원 intent 잠금 내 검증과 `AlreadyConsumed` 참여자·내구 완료 검증에 이어, `dc1bb814fd94`에 Stage receipt 확인, Resume 전 원 요청 검증, Published 읽기 전용 재생과 독립 closeout 회귀를 반영했다. 변경 Rust 파일 3개는 정적 합류 후보 `41acfa49bb1f`와 바이트가 같다. 기존 포맷 정리와 선택적 이전 파일 수의 명시적 분기를 함께 반영했고, main 커밋의 포맷·정적 안전 훅을 통과했다. [S E05](../../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/05-facts-replay.md#dec09-e05-c1-replay-integration) · [동결 후보](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-13-replay-main-owner-v1/S-static-main-inputs.json)

**실행 보류.** 기존 중앙 요청의 Linux 실행기 입장이 막혀 selected/executed/passed 0/0/0, exit 없음이다. 사용자가 지정한 통합 후보 일괄 검증까지 이전 요청과 재실행을 보류한다. [중앙 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-13-replay-main-owner-v1.json) · [일괄 검증 보류](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-13-runtime-batch-hold-v1.json)

| S 소유 경계 | 후보의 동작 | 중앙 요청과 분모 |
| --- | --- | --- |
| transaction-bound Source CAS | 잠금 안에서 원 intent를 읽고 그 intent가 발급할 포인터와 대조한다. intent 부재·같은 키의 다른 snapshot은 포인터 공개 전에 거절한다. | [DEC8-13-cas-intent-owner-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-13-cas-intent-owner-v1.json) · RED 1 / GREEN 1 |
| 이미 완료된 participant closeout | 원 참여자와 내구 completion을 대조하고, 그 completion이 가리키는 내구 closeout을 검증한다. 이전 분기는 `AlreadyConsumed`에서 바로 성공을 반환했다. 재호출 중 증거가 없으면 거절하며 기존 복구 경로가 판단한다. | [DEC8-13-consumed-closeout-owner-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-13-consumed-closeout-owner-v1.json) · RED 1 / GREEN 1 |
| Q `Unknown` 재개 | 현재 Q가 보유한 원 Stage fence와 전체 receipt를 readback한 뒤 원 Submit을 허용한다. 없거나 바뀐 Stage는 추가 Submit 없이 거절한다. | [DEC8-13-q-stage-fence-owner-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-13-q-stage-fence-owner-v1.json) · RED 1 / GREEN 3 |
| 레거시 Resume에서 Q `Published` 확인 | 원 operation·mode·canonical request ref를 `OperationRequestIdentityV1`로 대조한다. 그 경계 뒤의 두 번째 Submit을 없앴다. | [DEC8-13-terminal-readback-owner-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-13-terminal-readback-owner-v1.json) · RED 1 / GREEN 2 |

중앙에 등록된 RED 4 / GREEN 7은 **요청 분모**다. 네 실행의 종료 영수증을 아직 확인하지 못했다. 13 사전 검토는 `READY_STATIC`, 본문 0이다. 한 요청에서 다음 단계로 넘어갈 때는 같은 동결의 예상 RED 실패 지점, GREEN 본문과 exit 0을 확인한다. 컴파일·선택·취소는 RED를 충족하지 않는다. 기존 J03 Catalog 503/503, SDK/Contract/IPC 16/16, Runtime 5/5는 각각 `ee55b1da4`, `c7973878e`, `24cbaa2d5`의 원장에 귀속한다. [DEC8-13-publication-preflight-v1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-13-publication-preflight-v1.json)

<a id="dec09-lane13-code-reaudit"></a>

### 현재 코드와 남은 작업

S `6b69bd91183`는 live·cold Initial FULL에서 first Submit 뒤 읽기 전용 대조를 적용했다. S `234ac8018b6`는 cold 첫 claim 전에 원 operation의 Q `Unknown`과 현재 Stage receipt 전체를 요구한다. Stage 부재 또는 fence·owners·History context 변경 시 claim과 Submit을 만들지 않으며, claim 경합에서 패한 호출은 읽기 전용이다. Q `44c53103b`는 Catalog 공개 직전 SourceCut 검증·lease 입장점을 추가했다. Q `2f9511f75`는 lease 획득 중 복구가 attempt를 교체하면 공급자 재검사 전에 기존 lease를 해제한다. 보호 S snapshot을 사용하는 제품 포트 설치와 같은 원 reservation의 비공개 내구 Product root·최초 publisher sequence가 남았다. [Q Prepared 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-16-prepared-publication-interface-v1.json) · [13/D01 소유 인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-13-prepared-interface-stage-boundary-handoff-v1.json)

| 오너·상태 | 실제 호출과 남은 변경 |
| --- | --- |
| **13 S · Source Stage 합류** | 공개 Apply/Rollback과 Watch가 기존 V7 경로를 소비한다. Q `Unknown + RecoverStaged`는 operation/correlation으로 현재 receipt를 읽고 fence·owners·context가 같을 때만 staged Submit을 보낸다. 조회 후 fence 경합에서는 Q Catalog admission이 다시 거절한다. [S Stage](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-retrieval-kernel/src/index_sdk_ingress/native_source_publish_v1.rs#L3022) · [Q admission](../../../../crates/quanta-index-catalog/src/native/authority.rs#L4366) |
| **13 S · terminal 재생 합류** | 현재 `Pending`과 원 key·request ref·mode를 모두 대조한 뒤 Resume을 한 번 보낸다. `Published`는 identity·metadata를 읽고, Stage 없는 레거시 `Unknown`에는 재전송을 보내지 않는다. 외래 Pending·원 Pending·closeout 증거 손실 회귀가 포함됐다. Initial FULL의 첫 Submit이 Resume을 시도한 뒤에는 같은 호출에서 추가 Resume·Submit을 보내지 않는다. 다음 호출은 원 Stage 또는 Pending에서 다시 시작한다. [S 실제 분기](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-retrieval-kernel/src/index_sdk_ingress/native_source_publish_v1.rs#L3268) · [Q Pending claim](../../../../crates/quanta-index-kernel/src/update.rs#L2973) |
| **13 Q · 공개 raw Stage main 합류** | `00d481d7e`에서 `NativeUdsClient::request(StageSource*)`의 canonical ACK·`Unknown(operation)` 검사가 빠졌다. Q main `68ee83611`은 원 단건·배치·repo Stage 검증과 회귀 3개를 되살린다. typed `write_stage`와 S 제품의 `stage_repository_sources_borrowed_admitted`는 자체 검사를 유지한다. [Q raw request](../../../../crates/quanta-index-sdk/src/native_uds.rs#L753) · [중앙 정적 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-13-q-raw-source-stage-ack-restore-preflight-v1.json) |
| **13 Q · phase별 보존 수락** | 확인한 terminal 소비 경로는 `Status`, immutable request ref, `PublishedViewMetadata`를 읽는다. 이 경로는 요청 body fetch나 과거 view pin을 요구하지 않는다. `Pending` Resume은 Q request body를 읽고, `Unknown` 재개는 현재 Stage fence·receipt·objects를 필요로 한다. terminal lease 동안 row/ref/metadata 재생을 확인하고 body 또는 과거 exact view를 다시 여는 통합 caller가 확인되면 그 범위의 custody를 연결한다. 현재 물리 보호는 effective/source와 boot 역할에 결속된다. [operation 조회](../../../../crates/quanta-index-kernel/src/update.rs#L2299) · [view metadata](../../../../crates/quanta-index-catalog/src/native/authority/publication_result.rs#L38) · [terminal 보존](../../../../crates/quanta-index-catalog/src/native/authority/terminal_custody.rs#L575) |
| **01·12·13 S/Q · 보호 C1 전환 미완** | 현행 S terminal은 구형 `physical_target_source_digest`를 대조한다. ACK8 Source 신원은 Q `74b39cfca`에 합류했고 FD7 writer·reader는 아래 격리 후보에 있다. Source/Workspace·Analysis·Product·인증 Q를 같은 cut에서 대조하는 실제 SDK·Watch terminal/SQL 활성화가 남았다. Q 저장소 root·transition을 별도로 검증한다. Q Catalog/selection 합류 순서는 13→15→22다. [S terminal](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/coordination/incremental_publication_runtime_v1/source_terminal_authentication_v1.rs#L240) · [01 계약](01-c1-contract.md) |

### V4 Source의 13 소비 후보

Q ACK8 Source 신원 타입은 `74b39cfca`에 합류했다. 01 S `c51db315337`은 직전 intent 결속을 포함한 정적 후보이며, 13 S `9dd5dbb5689`는 완료 Source manifest·intent·Current를 대조한 뒤 신원 축을 실제 offline writer에 전달한다. 두 후보와 Q 계약 합류는 중앙 `READY_STATIC`, selected/executed/passed 0/0/0이다. [01 S 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-01-source-v4-exact-predecessor-intent-preflight-v4.json) · [01 Q 합류 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-01-q-ack8-source-identity-main-batch-intake-v2.json) · [13 Source 투영 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-13-v4-terminal-projection-legacy-fence-preflight-v1.json)

13 격리 후보 S `243b363a064`와 Q `a537aeb5572`는 evidence descriptor 6에서 format 7을 발급하고 읽는다. descriptor 7은 Legacy History fence다. 새 바디는 원 writer attempt·request와 Source CAS 신원을 연결하고, Q 물리 root·transition을 별도로 대조한다. 구형 publication chain은 기존 바이트와 판독 경로를 사용한다. 중앙은 두 동결 tree를 재현해 `READY_STATIC` 0/0/0·exit 0으로 인수했다. [S/Q 동결 트리 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-13-fd7-ack8-paired-writer-reader-preflight-v1.json)

01 후계 `c192f88b436`는 최초 FULL에서 `full_binding_v4`만 발급한다. 13 격리 후보 `f26d3174254`는 legacy terminal과 writer 증거 발급이 이 FULL을 구형 Genesis로 처리하지 못하게 하고, 같은 Genesis constructor에서 legacy 수락과 보호 FULL 거절을 확인하는 회귀를 추가한다. Store FULL에는 predecessor·edits 축을 채우지 않는다. [01 Genesis 정적 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-01-c1-full-genesis-addressed-contract-preflight-v1.json) · [13 FULL fence 정적 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-13-protected-full-genesis-legacy-fence-preflight-v1.json)

**13에 남은 보호 경로.** 현 후보는 인증된 기존 SQL row를 바탕으로 증거 파일을 만들고 Q에서 형식을 판독한다. SQL ACK8 발급과 S live/cold terminal 전환이 남았다. Q는 독립 Source/intent/Current와 별도로 보유한 Q Catalog/ACK 증거를 대조할 수 있을 때까지 rename 전에 거절한다. 첫 FULL의 실제 Store/Workspace predecessor는 01/11 공급, 같은 `Prepared`에서 실제 S CAS witness와 Q 비공개 Product root/sequence는 16·D01·22 공급이다. [첫 FULL 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-01-full-predecessor-e02-store-authority-supply-v1.json) · [Prepared 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-16-prepared-publication-interface-v1.json)

### 최종 코드 인수와 담당

13 원 Stage·terminal·closeout은 S `dc1bb814fd9`, Initial FULL 전송 제한과 cold Stage 선검증은 S `6b69bd91183`·`234ac8018b6`에 있다. 중앙은 두 합류 트리를 `READY_STATIC`, selected/executed/passed 0/0/0, exit 0으로 인수했다. S `cc8fe2917db`는 공개 SDK를 호출하는 signed IFX150 fixture에 정상 Stage 재시작과 폐기된 Stage 첫 claim 거절을 추가했다. 폐기 경로는 원 operation의 V9·Source pointer·Q 선택과 Submit/Resume·Source CAS 횟수를 확인한다. 제품 본문은 기존 일괄 검증에 보류했다. [제품 회귀 정적 인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-13-full-preclaim-product-regression-static-input-v1.json) [Stage 선검증 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-13-cold-full-stage-preclaim-batch-input-v1.json) · [첫 전송 제한 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-13-initial-full-first-submit-static-supply-v1.json) 이전 정리 시점에 격리 워크트리의 변경 3파일과 당시 `main`의 blob이 같았다. 작업목록과 후보 Git 번들을 남기고 워크트리 1개·브랜치 3개를 제거했다. 기존 요청에 기록된 임시 워크트리는 퇴역했다. 다음 일괄 검증은 통합 main SHA를 사용하며, 원 후보가 필요하면 Git 번들과 기존 동결 패치를 사용한다. [정리 증거](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-13-replay-main-owner-v1/S-lane13-worktree-cleanup.json) · [보존 번들](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-13-replay-main-owner-v1/S-lane13-retired-candidates.bundle)

| 기존 담당 | 이미 반영된 코드 | 다음 코드와 인계 조건 |
| --- | --- | --- |
| **01 · 인수인계 → 13** | S `4ff839c5ab6` 전환 digest, `1c5f3888a56` 일반 SDK·Watch 주소 발급, `0f63fe65fb2` 발급 중 원 Store 예약 보유, `8d7369930aa` v3 내구 재개방 거절이 합류했다. Q ACK8 신원 서브레코드는 `74b39cfca`에 합류했다. | **01/11**은 첫 FULL Store/Workspace 선행 권위와 실제 V4/v13 발급 전환을 공급한다. **13**은 같은 원 operation의 SQL ACK writer, live/cold terminal과 독립 Q 판독에 결속한다. [01 계약](01-c1-contract.md) · [FULL predecessor 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-01-full-predecessor-e02-store-authority-supply-v1.json) |
| **11 Store·13 재생 → 12 · 감사 및 SDK·QE 구현** | Store v11 `b3271976038`, selected revision·Facts·디스크·Watch·cold ItemIndex 소비 `4d525be337b`, 13 원 operation 재생 `dc1bb814fd9`. | IDE required Product turn과 fresh PID bootstrap은 원 operation·before/after snapshot·changed-cell witness를 이미 내구 기록에서 읽는다. 12의 완료·폐기 SDK 전달 후보와 11의 보호 reader 작업은 진행 중이다. 중앙 공급은 동일 cut의 selected Store generation·Owner lease 입력 부재로 `BLOCKED`다. 13은 원 witness에 Source pointer·Workspace participant·C1을 결속해 공급하고, 12는 11의 leased exact-cut Store reader와 함께 소비한다. 과거 ACK를 소비하는 보호 Store 판독은 11 보유권과 13 ACK 인증을 받아 12가 연결한다. 12의 종료된 Current 이후 선택 revision은 01·11 공급에 의존한다. [IDE 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-12-ide-preapplied-c1-owner-supply-v2.json) · [12 티켓](12-c1-sdk-qe.md) |
| **16 · 구현 운영 Catalog 관측 레인 / D01 → 13** | 최초 관측 `1ae91411c90`, 운영 승인 `c64e4d72dfc`, startup에서 정확한 Source pointer를 먼저 정산하는 `6e8e90ca0b3`가 합류했다. | 16이 실제 S 적용 witness와 Product materializer 원본을 맡고, 22가 S snapshot/fence와 D01 제품 입장 연결을 배정했다. Q Kernel의 `44c53103b`는 lease를 공개 CAS 반환까지 보유한다. 설치 Runtime에서 실제 S 권위를 소비하고 같은 예약의 Q 비공개 root·publisher sequence를 내구화한 뒤 13이 기존 예약과 재생에 연결한다. 기존 Q Stage와 terminal custody는 인수한다. [16 티켓](16-operational-publication.md) · [생산자 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-16-prepared-publication-interface-v1.json) |
| **Q SDK / D01** | `00d481d7e`가 typed/admitted 검증을 강화하면서 이전 공개 raw Stage 검증을 제거했다. | Q `68ee83611`에 복구 코드와 원 회귀 3개가 합류했다. 중앙의 정적 후보와 소유 파일 blob이 같다. Q SDK/D01과 일괄 검증은 이 main 변경을 인수한다. [복구 정적 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-13-q-raw-source-stage-ack-restore-preflight-v1.json) |

### 실행과 인계 순서

1. **S Runtime과 실제 Q 효과는 일괄 검증에서 확인한다.** 기존 요청 수를 합격 수로 세지 않는다. 통합 후보에서 외래/원 Pending, 오래된 Stage, Published 조회와 closeout을 선택한다. Initial FULL first claim 직후 Q가 Pending·응답 유실·Unknown인 경우 같은 호출의 Resume 최대 1회, 원 operation 수와 Source CAS·Q 게시 효과를 각각 센다. Q raw ACK의 회귀 3개는 합류한 SDK 코드의 일괄 검증에 남는다. [보류 기록](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-13-runtime-batch-hold-v1.json)
2. **01의 현행 계약과 실행 입력을 인수한다.** S `4ff839c5ab6`가 transition digest와 Core integration exact를 추가했다. 기존 Wire 1/1·exit 0 및 Core 본문 0/1·exit 101은 이전 동결의 결과다. durable wire·선행 권위는 코드 후속으로 남고, 현 main의 exact는 일괄 검증에서 확인한다. [01 이전 실행](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-01-owner-exacts-v1.json) · [현행 01 선행 권위](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-01-c1-preaddress-authority-supply-v1.json)
3. **11·12·13으로 W2 후보를 만든다.** 11 Store v11은 합류했다. 이전 ordinary guard는 Java Facts `.into()` E0283으로 본문 0·exit 101이었다. S `d6767d758b8`에 추론 수정이 들어갔으며, 통합 후보의 재검증과 보호 reader는 일괄 검증에 남는다. 별도 UID, 동일 cut의 Source pointer·Workspace HEAD·Owner lineage와 독립 baseline/postimage가 필요하다. 12의 selected revision disk oracle과 Warm admission은 `READY_STATIC` 본문 0이다. 16이 필요한 운영 Catalog에만 실제 Source apply와 Q durable prepare sequence/time을 받는다. 21은 통합 후보에서 두 PID·writer epoch, CAS/HEAD/ACK 절단, 같은 operation 재생과 독립 FULL을 확인한다. [11 컴파일 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-11-main-v11-ordinary-guard-v1.json) · [11 보호 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-11-unsigned-w2-protected-reader-supply-v2.json) · [12 판독](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-12-selected-revision-disk-oracle-preflight-v1.json) · [16 생산자](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-16-prepared-producer-supply.json) · [21 상태](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-21-status.json)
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
