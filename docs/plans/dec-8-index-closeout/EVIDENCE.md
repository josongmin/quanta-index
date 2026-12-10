# 기존 실행과 문서 이관

[현재 구현 티켓](tickets/README.md)의 판정은 실제 명령, 본문과 exit, 입력이 일치하는 경우에 갱신한다. 아래 결과는 기존 동결의 근거다.

<a id="dec09-code-open"></a>

## 12월 9일 · 최초 감사와 당시 잔여

Q 로컬 main `89dde47df089fbe9668ed8c04a9ad9d1a09aabd4`, S 로컬 main `d6cf036193692c1209bce99729783415dcb99303`의 커밋 소스와 공유 작업본을 구분했다. Q는 `fd5bb8f23`, S는 `b3271976038` 이후 이 감사 기준까지 각각 문서만 추가됐다. 중앙 파일에서 시작과 종단을 구분했다. 21의 W2/W3 현황 파일은 지난 스냅샷이고, 새 통합 완료 영수증은 확인되지 않았다. [중앙 실행 상태](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-CENTRAL.json)

### 13 · 후속 코드 실사

**12월 11일 후계.** Product revision `9662db2416a`와 서명 Store writer 연결 `cea25de3c3c`의 중앙 판정은 각각 `READY_STATIC`, selected/executed/passed `0/0/0`이다. 재확인 후계 `40d692eef4e` (tree `d37a11298848`)는 같은 Q Pending이라도 매번 서명 행을 다시 열며, 오래된 판독을 제품 호출자에게 노출하지 않는다. 중앙 `READY_STATIC 0/0/0` 확인 후 네 blob을 S main `5097ed69739` (tree `e3bbf05e1f42`)에 인수했다. 회귀 본문과 제품 실행은 미실행이다. [revision 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-13-pre-cas-product-revision-supply-v3.json) · [writer 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-13-pre-cas-signed-writer-connection-supply-v1.json) · [재확인 중앙 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-13-pre-cas-fresh-signed-recheck-supply-v2.json) · [S main 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-13-pre-cas-fresh-signed-recheck-supply-v2/s-main-intake.json)

**12월 11일 Stage Store 원격 인수.** 11의 signed prefix·seal v2 `8a0c589e6a4`는 중앙 `READY_STATIC 0/0/0`, exit `0` 이후 S `484903af41e` (tree `b3276138658`)에 5개 blob으로 들어갔다. 실제 S 원격 main `47310f97058`의 조상 및 동일 blob을 확인했다. 기존 13 claim과 Cargo lockfile 26개는 보존됐다. 이 원격 위에 13의 기존 3파일 패치를 격리 index로 적용한 tree `56e51a394e6`에서 양쪽 고정 blob을 대조했다. Rust 본문은 `NOT_RUN`이다. 13 후계 3파일도 중앙 `READY_STATIC 0/0/0`, exit `0`으로 S 원격 main `5a1d724f481`에 합류했다. [13 중앙 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-13-pre-cas-signed-stage-driver-supply-v1.json) · [13 원격 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-13-pre-cas-signed-stage-driver-supply-v1/s-main-intake.json) [11 중앙 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-11-pre-cas-stage-prefix-seal-store-candidate-v2.json) · [S main 인수와 보관](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-11-pre-cas-stage-prefix-seal-store-candidate-v2/s-main-intake.json) · [13 기존 후계 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC11-13-pre-cas-signed-stage-driver-supply-v1.json)

**12월 11일 Stage 원 target과 재확인.** 중앙 `READY_STATIC 0/0/0`의 원 target reader와 Q Stage 재확인 코드는 각각 S 로컬 main `919d69ea02b`와 `57eac56463b`에 인수했다. 후계 `153985426d0` (tree `44015bff262`)는 11 `8a0c589e6a4`를 고정하고 기존 빈 ingress/confirmed-root 재개와 같은 claim 거래의 signed seal 대조를 추가한다. 13 후계는 S 원격 main `5a1d724f481`에 합류했다. Rust 본문은 `NOT_RUN`이다. [13 원격 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-13-pre-cas-signed-stage-driver-supply-v1/s-main-intake.json) [Q Stage 중앙 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-13-pre-cas-live-stage-first-claim-supply-v1.json) · [S 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-13-pre-cas-live-stage-first-claim-supply-v1/s-main-intake.json) · [통합 정적 인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC11-13-pre-cas-signed-stage-driver-supply-v1.json) Changed와 Initial FULL의 원 Stage→canonical 요청→claim 후보 `05a8725b94c`는 `READY_STATIC 0/0/0`, exit `0`을 받았다. 01 공용 API `20be7706e8e`가 원격에 들어간 뒤, 13의 세 blob을 S 원격 main `a9af3693d46` (tree `dc825553634`)에 인수했다. Rust 본문은 미실행이다. [Stage→claim 중앙 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-13-pre-cas-stage-claim-loans-supply-v1.json) · [S main 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-13-pre-cas-stage-claim-loans-supply-v1/s-main-intake.json) · [S 원격 main 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-13-pre-cas-stage-claim-loans-supply-v1/s-remote-main-readback.json)

**13의 중단 판독.** S 원격 main `1dd8f2b8001` (tree `f931e86db58`)은 후보 `81e132385de`와 동일한 세 blob을 인수했다. 원 signed claim과 S intent·manifest·Current를 재개방하고 같은 Q peer에서 Pending·원 요청 identity·Pending을 확인한다. S 포인터가 원 target인지 대조해 CAS 전 Pending과 Source가 가시화된 Pending을 구분한다. CAS 전 Q Unknown은 조회로 끝내고, Source 가시화 뒤 Q Unknown은 거절한다. 중앙 판정은 `READY_STATIC 0/0/0`, exit `0`이다. Rust 본문은 미실행이다. [13 복구 판독 중앙 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-13-pre-cas-source-recovery-phase-supply-v1.json) · [S main 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-13-pre-cas-source-recovery-phase-supply-v1/s-main-intake.json) · [S 원격 main 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-13-pre-cas-source-recovery-phase-supply-v1/s-remote-main-readback.json)

**실시간·냉간 Resume 재확인.** S 원격 main `f5d8a52233a` (tree `8c1852c4c9a`)은 `b959ae67b58`의 두 blob을 인수했다. 기존 두 제품 경로에서 원 immutable request identity 뒤 Q Status를 다시 읽는다. 동일 Pending이면 기존 Resume을 보내고, fence가 바뀌거나 Unknown이면 전송을 거절한다. 그사이 Published이면 operation의 게시 view를 읽어 기존 terminal 검증을 수행한다. 중앙 `READY_STATIC 0/0/0`, exit `0`과 staged 포맷·safety를 확인했다. Rust 본문은 미실행이다. [Resume 재확인 중앙 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-13-q-resume-pending-reread-supply-v1.json) · [S main 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-13-q-resume-pending-reread-supply-v1/s-main-intake.json)

**첫 signed claim의 Source 단계.** S 원격 main `04506b50fe4` (tree `2ad24d5c9a9`)은 `c4d190d782c`의 소유 blob을 인수했다. 이 변경은 첫 송신 기록을 발급하기 전에 원 S intent·manifest와 아직 동일한 Source predecessor를 확인한다. 원 target이 이미 가시화됐거나 Source Current가 확인 도중 바뀌면 거절한다. 새 서명 행이 커밋된 뒤 바뀐 경우 행은 읽기 전용 복구에 남고 송신 기록은 발급하지 않는다. Source와 Q 판독은 SQL 잠금 밖에서 수행한다. 중앙 `READY_STATIC 0/0/0`, exit `0`이다. Rust 본문은 미실행이다. [첫 claim 중앙 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-13-first-claim-source-current-supply-v1.json) · [S main 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-13-first-claim-source-current-supply-v1/s-main-intake.json) · [S 원격 main 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-13-first-claim-source-current-supply-v1/s-remote-main-readback.json)

**보호 ACK8의 지원 불가 처리.** S 원격 main `2f94144179c` (tree `6027f1d7d0a`)은 `b620b4be0f1`의 소유 blob을 인수했다. 이 변경은 같은 Original의 현재·이전 서명 계보에 ACK8이 있으면 설치된 독립 수신기 부재로 거절한다. FD6 핀, journal 첫 intent, Q helper 실행 전에 멈춘다. 기존 Host·manager handoff가 이 Source 분류보다 앞서므로 실패 정리의 drain·restart는 여전히 가능하다. Host 인계 전 거절은 01·04의 독립 설치 권위와 원 분류가 필요하다. v1의 부분 이동 뒤 borrow를 v2에서 수정했고, ACK8이 없는 V7과 현재·이전 ACK8 거절의 회귀 소스를 추가했다. v2 중앙 `READY_STATIC 0/0/0`, exit `0`이다. Rust 본문은 미실행이다. [v1 정적 차단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-13-d01-ack8-before-journal-supply-v1.json) · [ACK8 v2 정적 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-13-d01-ack8-before-journal-supply-v2.json) · [S main 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-13-d01-ack8-before-journal-supply-v2/s-main-intake.json)

**13 ACK8의 Host 인계 전 판독.** S 로컬 main `edf928c8113` (tree `efe1107b97d`)은 `d7eb5ccdb43`의 3개 소유 blob을 인수했다. 중앙 판정은 `READY_STATIC 0/0/0`, exit `0`이며 Rust 본문은 미실행이다. 연결된 Source-only RestoreForward에서 설치 Original의 현재·이전 서명 계보와 원 선택 파일 digest로 ACK8을 입증하면 Host handoff·drain·PrepareRestart·선택 변경 전에 거절한다. 이 판독은 SDK EX 범위를 벗어나기 전에 끝난다. 판독 불가, 변경된 선택, 그사이 원 Source가 바뀐 경우에는 기존 인계 후 재검증이 남는다. ACK8이 없는 V7은 입장 과정에서 서명 판독을 두 번 할 수 있다. 01·04/D01의 독립 설치 수신기와 승인된 signed P07은 남았다. [ACK8 Host 인계 전 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-13-d01-ack8-before-host-supply-v1.json) · [S main 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-13-d01-ack8-before-host-supply-v1/s-main-intake.json)

S main에는 원 요청·Stage 검증 `dc1bb814fd9`, Initial FULL 전송 제한·cold 첫 claim 검증 `6b69bd91183`·`234ac8018b6`, signed SDK 회귀 `cc8fe2917db`가 있다. Q main `74b39cfca`의 ACK8 신원 타입 위에서 13의 format 7 writer·reader를 격리했다. Q `00d481d7e`가 제거한 공개 raw Stage 검증과 원 회귀 3개는 Q main `68ee83611`에 합류했다. 두 코드 후보의 중앙 사전 검토는 `READY_STATIC` 0/0/0이다. 보호 C1 terminal은 독립 FULL predecessor와 설치된 Source/Catalog 판독 입력이 남았으며 제품 실행은 기존 일괄 요청에 보류했다. [13 현재 작업과 담당](tickets/13-c1-publication-replay.md#dec09-lane13-code-reaudit) · [S/Q format 7 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-13-fd7-ack8-paired-writer-reader-preflight-v1.json) · [Q raw Stage 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-13-q-raw-source-stage-ack-restore-preflight-v1.json) · [S 보호 FULL fence 후보](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-13-protected-full-genesis-legacy-fence-preflight-v1.json)

### 제품 코드 또는 합류가 남음

| 레인 | 현재 코드에서 확인한 경계 | 남은 작업과 담당 |
| --- | --- | --- |
| **01·11·12·13·21 · C1** | S main `1c5f3888a56`·`0f63fe65fb2`에서 실제 SDK·Facts·Watch가 원 Store 예약, 이전 Current, 정규화 편집을 Source 주소 계산 전에 확인한다. `2521c7a1f85`는 E02가 intent에서 정확한 Current를 복원하고, Q `74b39cfca`는 C1 ACK8 Source 신원을 Q 물리 CAS와 분리한다. | **01**의 Source v4·intent v13·Current v4는 보호 발급·게시 경로가 맞물릴 때 절체한다. **12**의 typed cold Watch와 **13**의 Changed dispatch·ACK8·재생은 최신 보호 후보에 정적으로 합성됐다. 같은 예약의 실제 Source/Workspace·Q precommit/Prepared 생산물, 승인된 Q ref·lock과 signed 설치 입력이 남았다. **21**은 CAS·ACK 유실·새 PID·독립 FULL을 같은 후보로 검증한다. [01](tickets/01-c1-contract.md) · [13 최신 보호 합성](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-13-protected-replay-latest-source-custody-v1.json) · [21](tickets/21-warm-delta-acceptance.md) |
| **05·06 · Source 명부와 일반 scope** | Q 공용 명부 코덱 `08a51b1c0`이 합류했고 동결 코덱 exact는 9/9다. S `Skipped`는 경로만 넘긴다. 기존 좁은 보호 repo 검색과 overlay 거절은 Q `a2f903cf1`·`cda2a8032`에 들어갔다. | **05**의 제품 작업은 S의 전체 Git 입력이 보존된 스냅숏에서 명부를 준비하고 **22/D01**이 인증한 비공개 cut으로 봉인하는 것이다. **06**은 제품 typed repo/revision의 후보·view·cursor에 그 명부를 소비한다. [05 현재 코드·제품 경계](tickets/05-source-authority.md#dec09-s01-code-audit) · [06](tickets/06-query-scope.md) |
| **15 · 손상 Source 독립 FULL** | launcher의 sealed spawn 전 거절은 Q `38cb4f1ff`에 합류했다. 현재 restore-forward `verify_source_files_v1`은 이전 Source의 본문을 읽어 비교한다. 정확한 손상 leaf 예외를 가진 Storage `e0fdc489f`는 격리 후보이고, 공유 `read_only.rs`의 closure·WorkBudget과 겹친다. | **15·Storage/D01**이 같은 함수의 소유 변경을 선별 합류하고, **05** 독립 FULL 행과 실제 Source hold 및 **13** Q 게시 증거로 기존 Catalog/Runtime 준비·절체 직전을 연결한다. 보호 역할 alias가 없는 정확한 old leaf만 예외로 인정한다. [현재 old-reader 호출](../../../crates/quanta-index-searchd-runtime/src/native_boot/restore_forward/preserved_native_v1.rs#L51) · [Storage 인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-15-d02-main-storage-handoff-v1.json) |
| **16 · 운영 Catalog** | S main에 최초 관측·승인·Source 재개방이 있다. 16의 S/Q 관측·승인 브리지는 격리 후보로 `READY_STATIC 0/0/0`이다. | 05의 실제 스냅숏·lease, 16의 같은 예약 관측, 22/D01의 제품 포트·Structural custody, 13의 승인·terminal 연결이 남았다. [현재 코드와 담당](tickets/16-operational-publication.md#dec10-prepared-observation-candidates) · [16 중앙 정적 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-16-prepared-observation-owner-candidates-v1.json) |
| **07 · Lance·Product4K** | native query/seal 정산과 vendor가 Q `b28f5eccf`에 합류했다. 커밋된 `candidate_store::get_ranges`는 범위마다 `read_work_range`를 호출하고, 단일 FD와 range·byte 사전 할당 검사는 공유 작업본에만 있다. | **07·후보 Store 오너**가 단일 FD·한도 검사를 선별 합류한다. Native ANN 후속 prefix 반례 2건과 vendor exact 3건을 확인한 뒤 ANN4K → Product4K Off를 기존 controller에서 판정한다. 이전 1,200초 병목은 새 Off의 최초 실패가 재현한 경우에만 수정 범위를 연다. [후보 Store](../../../crates/quanta-index-semantic/src/qualified_fs/candidate_store.rs) · [07 보유와 Off](tickets/07-semantic-product4k.md) |
| **03·22 · Lexical pack** | Q main `1de1498fb`에 중앙 동결 `c9589a40d`와 동일한 W0 소유 blob 8개가 합류했다. 같은 ARM64 ELF의 독점 loose/raw는 각 **1/1/1, exit 0**이다. 첫 페이지 물리 open은 loose **16,389회**, raw **130회**, 상한 **3,277회**다. `313d7b9dc`에는 22 loose Runtime/retained BOOT 회귀가 있다. | **03**은 격리 W1 `984589f3b`에 공개 문서 조회와 손상 순서 반례를 추가했다. 중간 집계 입력은 인증 분할 불일치로 **BLOCKED 0/0/0**이었다. RED 후계 `1a0f7ec8a`는 최종 typed 16,389회·owned get 0회 단언과 공용 delta 보류를 함께 기록한다. Warm 집계 합성 회귀는 **6/6/6, exit 0**, W1 공개 exact·실측은 **NOT_RUN**이다. **05**의 설치 Source 권위와 동일 게시 시도의 `SourceCut`, **06** 제품 scope 합류 뒤 `DEC8-03-gate`를 실행한다. 기존 W0 matrix·warm·게시 중 pin·pack 크기 검증은 별도다. **22**의 영속 Pack은 03 판정과 15 복구 증거에 의존한다. [독점 비교 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-03-w0-authentication-census-repair-v1/traced-open-pair-fenced-v2/terminal.json) · [W1 최신 상태](tickets/03-lexical-pack-experiment.md#w1--같은-pack의-typed-row-gate) · [22 조건부 절체](tickets/22-lexical-pack-cutover.md) |
| **04·31 · 설치·릴리스** | 설치 발행기의 교체 전 재확인, 발급·CI·P11 검증 계약은 [설치 승인 ADR](../../adr/NOV-23-001-repomap-retirement-and-source-custody.md#c04-candidate-and-selected-peer)과 [운영 증명 ADR](../../adr/OCT-05-004-cost-capacity-and-qualification-boundaries.md#operational-actions)을 따른다. | 승인 설치·IFX150 실제 호스트는 [04](tickets/04-signed-inputs.md), C-04/P11 운영 연결과 유지 테스트의 출하 증거는 [31](tickets/31-release-operations.md)에서 판정한다. |

### 기존 코드의 중앙 결과를 먼저 회수할 항목

| 레인 | 아직 닫을 수 없는 이유와 다음 결정 |
| --- | --- |
| **18 · Structural** | 35개 소유 경로와 Native 커서·콜드 적재 수리 및 회귀가 Q main `364fd5390`에 합류했다. **중앙 21**이 기존 콜드 1건·후속 32건을 인수했다. 정적 인수 `READY_STATIC`, 최신 후보 본문 0/33 `NOT_RUN`. 중앙 Linux ARM64 일괄 입장이 남아 있다. [18 티켓](tickets/18-structural-budget.md) · [18 중앙 인수 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-18-landed-main-batch-input.json) |
| **02 → 14** | 초기 Java 입력 수리 뒤 Bank map이 Native DFG preissue에서 `SIGABRT 0/1·exit 101`, header는 미진입이었다. 02 프레임 `f5da7efd0738`과 handoff 반례 `941f1ce00b8`, 14 API `09305183070`과 fixture 분리 `5fc4c6d9a10`는 합류했다. **02**는 코드 인계를 마쳤고 **중앙**이 일괄 요청을 받으면 02 기준과 14 결합 본문을 순서대로 판정한다. 새 Bank 2/2 및 14 본문 영수증은 없다. [이전 Bank 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-02-bank-continuation-v1.json) · [02 일괄 검증 보류](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-02-defer-bank-runtime-for-batch-v1.json) · [14 합류 SHA·tree와 검증 항목](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/lane-14/java-paid-owner-local-main-v2.json) |
| **01·11·06(S)** | 01은 Wire 1/1과 이전 Core libtest 컴파일 실패를 각 동결에 귀속한다. 11의 첫 guard는 Java Facts `E0283`으로 본문 0·exit 101이었다. S `d6767d758b8`이 해당 변환을 제거했고 **11**의 ordinary 1개와 **06**의 root ranked/Release 3개 후계가 이미 등록됐다. 두 후계 모두 중앙 종단이 없다. 11의 구조 23 exact와 실제 UID fixture, 06의 별도 locked nested 입력은 각각의 요청에서 판정한다. [11 이전 컴파일 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-11-main-v11-ordinary-guard-v1.json) · [11 ordinary 후계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-11-main-v11-after-facts-ordinary-guard-v2.json) · [06 ranked/Release 후계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-06-s-ranked-release-after-facts-v3.json) |
| **17** | Q `e6efd91dd` I01 코드와 cursor/work-budget는 합류했다. UDS의 자원 기준선이 첫 retained read의 공용 지연 할당 전이고 비교는 Release 뒤라 `ObservationGroup`/ticket 수명이 결과를 오염시킬 수 있다. **17**이 fixture 기준선을 바로잡고 **중앙**이 현재 lock의 Lexical 35·Runtime 1·UDS 7·SDK 2, 총 **45/45**를 기존 요청으로 판정한다. [17 실제 코드·fixture](tickets/17-text-matches.md) |
| **21·31** | 기존 W2 통합 후보의 writer epoch/replay/FULL parity 증거는 확인되지 않았다. W3 서명 제품은 핵심 6/6 해석·**0/6 실제 본문**이며 Java 등 추가 exact는 별도다. **중앙**은 양쪽 소유 후보의 현재 S/Q/G·lock으로 W2를 동결하고, **04/31**은 승인 입력별로 W3를 연다. [21 상태](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-21-status.json) |

착수 우선순위는 **05 물리 Source 발급**, **01·12·13 C1 소비와 재생**, **18 공유 합류**, **16 운영 관측 발급**이다. Bank·Store·I01·07 소유 exact의 현재 요청은 중앙에서 독립적으로 판정한다. 승인 공급은 별도 레인, pack 제품 절체는 실험 결과에 따른 조건부 레인이다. 중앙의 빌드·런타임 합산 동시 최대 2개와 큐 경계를 유지한다.

이번 비교에서 제품 코드는 변경하지 않았다. 문서 검증은 링크와 범위 diff, 각 수치의 원 자료를 대조한다. 새 빌드·런타임·signed 설치는 `NOT_RUN`이다.

<a id="dec09-implementation-followup"></a>

### 12월 9일 · 최종 코드 합류와 중앙 검증 상태

17개 기존 구현 레인과 중앙 채팅을 재사용했다. 실행은 중앙이 같은 후보와 selector를 대조한 뒤 합산 최대 2개까지 입장시킨다. 레인 사이 전달은 기존 요청·결과 큐를 사용한다. [중앙 실행 상태](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-CENTRAL.json)

최종 코드 대조 기준은 Q 로컬 main `976c30e7cd63`과 S 로컬 main `4ff839c5ab69`다. 아래 코드 커밋의 main 포함 여부를 확인했다. 이 마감에서는 새 빌드·테스트·런타임을 시작하지 않았다. 실행 결과는 아래 각 후보에 귀속하며, 마지막 D02 컴파일 수정 이후의 일괄 검증은 `NOT_RUN`이다.

| 범위 | 코드 상태와 확인된 중앙 결과 |
| --- | --- |
| **05 Source 명부** | 동결 Q 코덱 **9/9 · exit 0**. S Wire·SDK 본문은 기존 합동 배치에서 미실행이다. [Q exact](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-paired-v9-q-codec-mac-v1.json) · [합동 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-paired-main-owner-exacts-v9.json) · [05 현재 후보](tickets/05-source-authority.md#dec09-s01-code-audit) |
| **12 SDK·13 게시 재생** | S `4d525be337b`에서 보호 Store selected revision·삭제 부재가 SDK/Facts·디스크·QE/V9·Watch에 연결됐다. 콜드 Prepared 첫 CAS와 기록된 rollback이 원 intent로 Current를 만드는 두 경로는 S `79af35f4dfc`에 합류했다. Warm Facts는 S `10bbdb745a3`에서 인증된 InputStore HEAD가 없으면 전체 선행 Source를 복사하기 전에 typed 거절한다. 신규 보호 FULL의 SDK 연결은 중앙 `READY_STATIC 0/0/0`이다. 13의 최초 FULL Preparing·live ACK8 writer는 격리 후보에서 중앙 `READY_STATIC 0/0/0`이다. 12 v5는 13의 보호 FULL ACK8 가시화에 복구·수집 후 SDK Current 검사를 연결했다. signed reader 포함 조립 `e361fd0244`는 중앙 `READY_STATIC 0/0/0`이다. 12 v6는 13의 현재 초기 FULL retained ACK8 reader를 연결했고 Watch 회귀 포함 조립 `3168c6dfa2`는 중앙 `READY_STATIC 0/0/0`이다. signed V50 제품 설치와 Watch 원 완료 edge가 남았다. [초기 FULL·Attach 조립](tickets/12-c1-sdk-qe.md#dec09-initial-full-v8) [12 코드와 소유](tickets/12-c1-sdk-qe.md#dec09-sdk-qe-owner-recheck) · [Warm Facts main 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-12-warm-facts-certified-input-head-static-supply-v1-main-intake.json) · [콜드 SDK main 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-12-sdk-cold-typed-current-static-supply-v1-main-intake.json) · [SDK V8 v2 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-12-sdk-initial-full-v8-loan-parse-repair-v2.json) · [최초 FULL SDK 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-12-initial-checked-full-sdk-static-supply-v1.json) |
| **11 공용 빌드·보호 Store** | E0283 수리는 S main `d6767d758b8`에 합류했다. 이전 11 guard의 본문 0·exit 101과 별개로 수정 후 컴파일 및 원 guard 결과가 필요하다. 과거 FULL·DELTA reader v5의 실행은 `NOT_RUN` 0/0/0이다. 중앙 일괄 실행과 같은 cut의 세 UID 입력을 기다린다. 보호 직전 pin v4는 S 로컬 main `d98d655c391`에 합류했다. 신규 FULL Store 스칼라·CAS hold는 중앙 `READY_STATIC` 0/0/0·exit 0이다. cold reopen v5는 V1 pin과 미완료 DELTA hold 두 형식의 객체 누락을 시작 시 거절한다. 중앙 cold v5의 본문은 `NOT_RUN` 0/0/0, exit 없음이다. [cold v5 중앙 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-11-owner-cold-coverage-sync-main-exact-v5.json) · [cold v4 실행 영수증](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-11-owner-cold-coverage-sync-main-exact-v4.json) · [v5 영수증](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-11-w2-retained-protected-delta-reader-exact-v5.json) · [v4 로컬 main 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-11-w2-protected-predecessor-coverage-owner-exact-v4-main-intake.json) · [신규 FULL Store 사전 검토](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-11-checked-typed-full-store-cas-hold-preflight-v1.json) · [Facts 인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-06-s-facts-e0283-owner-intake-v1.json) · [11](tickets/11-c1-store.md) |
| **01 C1 신원 계약** | Source v3 선행 발급과 E02 intent 기반 Current는 S main에 있다. Source v4는 예약의 operation·request·attempt, 정확한 이전 Current·intent와 정규화 편집을 주소 해시에 결속한다. v4·intent v13·Current v4 제품 절체에는 같은 cut의 보호 FULL, live·cold DELTA 소비와 Q 서명 생산자가 필요하다. [01](tickets/01-c1-contract.md) |
| **16 운영 관측** | 최초 관측 보존 `1ae91411c90`의 GREEN **112/112, exit 0**은 당시 동결에 귀속한다. 최신 생산자 후보의 중앙 인수는 **정적 exit 0, 본문 0**이다. [최초 관측 영수증](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-16-first-observation-owner-v2-wheel-v4.json) · [16 중앙 정적 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-16-prepared-observation-owner-candidates-v1.json) |
| **07 독립 결과** | Q 단일 FD `5f53942b2`, 범위·할당 가드 `3dd4558a9`의 합류 후 첫 본문 실행은 **4/6, exit 100**이었다. 가드 4개는 통과했다. 즉시 poll 단언에서 실패한 flat·IVF refill 두 본문은 실제 읽기 종료를 기다리는 fixture `d1dfbd496`에서 각각 통과해 **2/2, exit 0**이다. Lance 공급자 3건과 ANN4K·Product4K Off는 별도다. [07 첫 실행](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-07-main-range-and-physical-exacts-mac-v3.json) · [07 재검증](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-07-physical-prefix-retirement-main-mac-v4.json) · [07](tickets/07-semantic-product4k.md) |
| **17 I01 UDS** | 두 중앙 실행 모두 컴파일 단계에서 **본문 0/7, exit 101**이었다. 첫 오류인 `ReadProfile` 반환값 미사용은 Q main `fa49b72b0`에서, 후계에서 드러난 D02 Storage의 `verify_closure_inner` 반환값 미사용 세 곳은 `976c30e7c`에서 수리했다. 두 번째 수리 이후 같은 UDS 7개는 다음 중앙 일괄 검증에 남는다. [17 첫 실행](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-17-i01-landed-fixture-uds-mac-v2.json) · [17 후계 실행](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-17-i01-profile-drop-uds-mac-v3.json) · [17](tickets/17-text-matches.md) |
| **기타 독립 레인 main 반영** | Q의 03 raw reader `d271540c8`, 15 Storage 물리 검증 `308dfc110`, 18 Structural 35경로 `364fd5390`, 22 BOOT 회귀 `313d7b9dc`, 31 CI/P11 `02953c248`과 S의 02 Java handoff 회귀 `941f1ce00b8`, 04 게시 전 권위 재대조 `fa17f00c0d7`, 14 Java paid owner `09305183070`와 fixture 분리 `5fc4c6d9a10`이 합류했다. [14 코드 종료·중앙 인계](tickets/14-java-paid-owner.md#dec09-java-paid-owner-handoff)를 기준으로 실행 분모를 회수한다. 실행 결과는 각 중앙 요청에 귀속한다. 15 독립 FULL과 W2/W3 제품 판정은 미완료다. [03](tickets/03-lexical-pack-experiment.md) · [14](tickets/14-java-paid-owner.md) · [15](tickets/15-source-recovery.md) · [18](tickets/18-structural-budget.md) |

남은 제품 구현은 05 Source 명부 발급과 인증된 Q precommit SourceCut, 01·12·13·16의 공용 발급·과거 ACK 재개방·Prepared 관측, 06 일반 scope와 15 독립 FULL의 실제 호출 연결이다. 22 pack 절체는 03 공개 경로의 정확성·비용 판정에 의존한다. 04·31의 배포 승인 호출과 P07·P11의 운영 입력은 각 티켓에 남는다. [제품 통합과 서명 수락](tickets/21-warm-delta-acceptance.md) · [pack 절체](tickets/22-lexical-pack-cutover.md) · [승인 입력](tickets/04-signed-inputs.md) · [릴리스 운영](tickets/31-release-operations.md)

<a id="dec09-live-ownership"></a>

### 12월 9일 · 실제 착수 채팅과 다음 인계

16:09 KST 기준. Q `c55c26a1a`, S `4ff839c5ab6`의 제품 코드와 각 채팅의 최신 작업 지시를 확인했다. 이후 양쪽 main의 추가 커밋은 이 범위의 문서 변경이다. 구현 착수는 최신 턴에서 확인하고, main 합류와 중앙 실행은 각각 커밋과 실제 결과로 판정한다.

| 범위 | 지금 맡은 채팅과 실제 상태 | 다음 인계 |
| --- | --- | --- |
| **S 제품 스냅숏·Q 게시 전 `SourceCut`** | 05 Btrfs 후계는 lease 발급 전 스냅숏 전체를 검사한다. Q `53395dd4b`에 상속 FD 입장과 보호 재시작 검증이 합류했다. 실제 보유권을 대는 FD provider가 남았다. | 실제 Linux 설치의 Git/mount 보유와 논리 경로 매핑, 16의 Source CAS lease, 같은 Q 게시 시도 결속이 남았다. [05 생산자 인계](tickets/05-source-authority.md#dec09-s01-producer-handoff) · [15 실제 호출](tickets/15-source-recovery.md) |
| **01 C1 선행 발급** | S main `1c5f3888a56`·`0f63fe65fb2`에 SDK·Watch의 Source 주소 계산 전 원 Store 예약 및 이전 Current·정규화 편집 확인이 합류했다. | **01**의 주소 신원 v4와 **13**의 signed ACK8 생산·판독을 같은 보호 FULL·DELTA cut에 맞춰 합류한다. [01 담당과 코드](tickets/01-c1-contract.md) · [11 Store](tickets/11-c1-store.md) |
| **12 IDE 완료·폐기** | S main `6ab259f018f`는 새 보호 IDE Source 전이를 Product 공급이 없을 때 첫 Source 효과 전에 거절한다. `d87c201afbc7`은 V4 Source A witness·ingress·Owner lineage를 복구하고, `c4b60d03e41`는 이미 게시된 V3/V4 편집·폐기의 정확한 Current·operation 및 selected revision·tombstone을 검증한다. | 복구 합류의 중앙 판정 `READY_STATIC 0/0/0`, 런타임 exit 없음. 새 보호 편집·폐기 게시는 **11**의 보호 Store 발급·lease 및 **13**의 동일 operation 인계·fresh PID fixture를 기다린다. [12 실제 main 인수](tickets/12-c1-sdk-qe.md#dec10-sdk-final-main-recheck) · [11·13 기존 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-12-ide-preapplied-c1-owner-supply-v2.json) |
| **12 현재 ACK의 cold Watch** | 13 Acked 복원기, 12 typed SDK와 두 보호 Java 회귀를 조립한 S 트리는 `e33414eaf29599fdeb1df66ad54c5f1f89002fb1`다. SDK는 admitted pointer·원 operation·Workspace와 private InputStore의 선택 revision·삭제를 대조한다. | 중앙 READY_STATIC 0/0/0, 실행 exit 없음. 실제 Watch V16 admission과 최종 대여 재검사는 V7을 쓰므로 보호 Changed가 SDK 콜백 전에 거절된다. 13의 동일 signed ACK8 연결과 첫 live 게시, 승인 Q·signed 설치가 남는다. [13 Acked mount 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-13-protected-changed-acked-mount-preflight-v1.json) · [Watch 호출 근거](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-12-acked-mount-watch-callsite-audit-v1.json) |
| **16 Prepared 관측** | 13의 보호 트리에서 05 스냅숏, 16 Source·Product·승인 후보, 22 주입형 제품 입장을 정적으로 조립했다. | S의 첫 CAS 전 완성 Catalog 요구와 Q의 미설치 제품 포트 때문에 실제 관측·승인 소비 연결이 남았다. [현재 코드와 담당](tickets/16-operational-publication.md#dec10-prepared-observation-candidates) · [13 정적 조립](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-13-prepared-owner-source-composition-v1/intake.json) |
| **13 보호 재생·11 회수 경계** | S main `0906a71d082`의 historical RecordOnly 인증과 snapshot 변조 회귀는 보호 tree `0786ee2f0a0e`의 기존 V4 blob `3884bf29a306`에 포함돼 있다. V4는 predecessor Current·intent까지 인증한다. [동일 blob의 중앙 정적 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-01-v4-historical-source-predecessor-paired-preflight-v1.json) | **13**은 05/22/D01·16의 같은 예약 생산물을 원 operation 재생에 연결한다. 게시 세대 회수는 **13**의 Source/ACK 보유 목록과 **11**의 Store 회수 사이에 전체 참조 쓰기를 보호하는 fence와 승인된 내구 만료 결정이 필요하다. [13 게시·재생](tickets/13-c1-publication-replay.md) · [회수 입력 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-13-published-retention-membership-supply-v1.json) |
| **코드 합류 후 일괄 검증** | Java Bank·paid owner, 07 Lance의 소유 수정, 17 I01, 18 Structural은 합류했다. 07 후계 **2/2**를 인수했다. 18 Native cursor와 cold 제외 목록은 합류본에서 scratch를 선청구한다. | **DEC8 중앙 검증 준비 및 조정**이 D02 수정 뒤 UDS 7개, Bank·Store·Structural·제품 검증을 기존 요청으로 인수한다. 03 raw Pack은 W0 실측 후 typed row, 22 영속 Pack은 W0/W1 수락 후 착수다. W3는 승인 공급을 기다린다. [17 선행 오류와 수정](tickets/17-text-matches.md) · [18 합류](tickets/18-structural-budget.md) · [22 Pack 판정](tickets/22-lexical-pack-cutover.md) · [21 중앙 수락](tickets/21-warm-delta-acceptance.md) |

이번 담당 대조에서는 새 빌드·런타임을 실행하지 않았다. 중앙이 마지막으로 기록한 17 UDS는 D02 수정 전 컴파일 종료 0/7이고, 수정 후 본문 결과는 아직 없다.

## 12월 11일 · 중앙 실행과 제품 수용

현재 중앙 상태는 [21 실행 판정](tickets/21-warm-delta-acceptance.md#12월-11일--중앙-실행-경계)과 [코드·설치의 남은 작업](REMAINING.md#12월-11일-중앙-인수)에 기록한다. W0 물리 비교와 V9 ordinary Store의 깊이 exact는 완료됐다. V9 동결 `26c3a3c2a`의 실제 결과는 **1/1/1 · exit 0**이다. W1 typed 후보의 기존 배타 ARM64 build는 exit 0이다. 같은 release ELF의 Storage NFC 후계가 **2/2/2 · exit 0**, Core·Lexical 보호 회귀가 **15/15/15 · exit 0**이다. UDS **8/8/8**까지 통과했다. 기존 Storage 2건을 결속한 보호 정확성 종단은 **VERIFIED 25/25/25 · exit 0**이다. 같은 ELF의 공개 진단은 **1/1/1 · exit 0**이다. 첫 Native·문서 페이지에서 Source JSON decode는 loose **16,386·16,388회**, typed **0·0회**였다. 배타 물리 open 비교는 입장했다. [공개 진단 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-03-gate-protected-targets/arm64-public-diagnostic/terminal.json) · [물리 입장](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-03-gate-protected-targets/arm64-fenced-physical-pair/admission.json) [보호 정확성 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-03-gate-protected-targets/arm64-regressions/terminal.json) [보호 회귀 첫 타깃](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-03-gate-protected-targets/arm64-regressions/j04_and_06_protected_regressions/unit_regressions/summary.json) [V9 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-21-v9-ordinary-sdk-test-import-exact-v4.json) · [W1 입장](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-03-gate/arm64-release-build/admission.json) W2 설치에서는 Original Source와 Prepared 소비 호출이 필요하고 W3 signed 검증은 P07 공급이 필요하다.

기존 D01 Catalog 3개·retained target 1개의 입력은 공용 계약이 합류한 Q 원격 위 추가 19파일에 결속했다. 16 outbox의 optional memory lease 후계는 별도 정적 tree다. 구형 V9 Q·G 워크트리의 대체 경로와 원 영수증을 보존하고 두 checkout을 제거했다. [D01 결속](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-13-d01-protected-ack8-authority-handoff-v1/central-d01-locked-catalog-ack8-remote-main-overlay-and-exact-binding.json) · [outbox v2](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-13-d01-protected-ack8-authority-handoff-v1/central-d01-outbox-composition-static-intake-v2.json) · [V9 Q·G 정리](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-CENTRAL-retired-duplicate-hosted-v9-QG-checkouts.json)

12의 `72c5588b2f`는 동기 Watch의 디스크 복구·Live scan 경로가 남아 정적 `BLOCKED`다. 요청의 기존 selector들은 이 분기의 효과를 검사하지 않는다. [정적 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-12-protected-entry-existing-exacts-main-intake-v1.json)

## 기존 동결 결과

| 범위 | 인수한 증거와 진행 상태 |
| --- | --- |
| **Source/Store/C1** | 기존 중앙 Store HEAD 선행 **8/8**. SDK 모듈 **5/5**, 디스크 **1/1**은 `sfix24`. Source 대여 수리 `0a21dc46bf2` Wire·Facts 각각 **1/1·exit 0**. 보호 Store 분기의 end-to-end parity·warm 비용은 `NOT_RUN`. [S 중앙 원장](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md#dec08-e04-paid-marker-reborrow) |
| **Java Bank** | 진단 동결 `0a21dc46bf2` map은 컴파일 뒤 Java 초기 `MissingContext` **0/1·exit 101**, header 미진입. 기존 FD precommit owner/Native capture를 초기 Product에 이관한 후보가 중앙으로 전달됐다. 현재 합격에는 기본 8 MiB의 map·header 두 실제 종단과 환급 단언이 필요하다. [S Bank 후계](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md#dec08-e04-bank-current-exacts) · [실행 티켓](tickets/02-java-bank.md) |
| **J03·J04** | Q J03 ARM64 Catalog **503/503**, SDK/Contract/IPC **16/16**, Runtime **5/5**를 각각의 동결에 귀속한다. Q J04 `c3bd8a94` ARM64 Q02/Q03 **21/21**. S ranked/Release, I01 전수, Structural 공개 admission은 각 후계에서 판정한다. [J03](../nov-24-native-enhancement/tickets/Q01-sdk-codesearch.md#dec07-j03-main-central-results) · [J04](../nov-24-native-enhancement/tickets/Q03-regex-budget.md#dec07-j04-main-central) |
| **Lexical C2·03 W0 선행 증거** | 동일 ARM64 Source cut의 C2 B/C 정확성 **6/6**, SourceRecord 인증 16,386회, 원문 fetch 1회였다. 게스트 물리 I/O가 0인 짝에서 1.410→1.398초를 관측했다. 격리 Storage codec `978d697fe`는 **9/9, exit 0**이고 22 검토의 합성 marker·witness는 각각 **4/4·2/2, exit 0**이다. 공개 W0와 최신 fixture는 별도 판정한다. [원값 복구](../../ARCHIVE-INDEX.md#2026-12-10-q03-lexical-pack-compaction) · [Storage 9/9](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-03-raw-probe-v3.json) · [현행 W0/W1](tickets/03-lexical-pack-experiment.md#dec09-q03-first-runtime) |
| **승인 설치** | signed suite **6/6 해석, 0/6 본문 `NOT_RUN`**. P07 네 역할의 최근 승인 공급 **0/4**, 입장 `BLOCKED`. [설치 입력](tickets/04-signed-inputs.md) · [제품 판정](tickets/21-warm-delta-acceptance.md) |

## 구조 감사 · 12월 8일

18개 티켓의 착수 순서, 중복 쓰기 범위, 실제 설치 selector를 다시 대조했다. 아래 설계 기준은 티켓의 구현·검증 계약이다. 제품 성능·절체 검증 여부는 실행 결과에 귀속한다.

| 확인한 경계 | 보완한 계약 |
| --- | --- |
| C1 전환 digest와 전체 operation 권위가 같은 타입으로 적혀 있었다. | `01`은 기존 transition digest를 재사용하고 manifest/intent에서 실제 편집·operation·참여자 권위를 결속한다. `12/21`은 독립 FULL과 정책·resolver 변경의 무효화를 판정한다. [증분 재계산의 정확성](https://www.cambridge.org/core/journals/journal-of-functional-programming/article/build-systems-a-la-carte-theory-and-practice/097CE52C750E69BD16B78C318754C7A4) |
| 응답 유실 시 추가 전송 금지가 Q dispatcher·설치 oracle과 충돌했다. | `13`은 상태별 동일 키 재시도를 허용하고 신규 Source/Q 게시 효과를 별도로 센다. `16`은 준비 권한과 관측 후 공개를 분리하고 운영 관측이 늦게 생기는 경우의 결정 지점을 명시한다. [AWS 재시도의 멱등성](https://aws.amazon.com/builders-library/making-retries-safe-with-idempotent-APIs/) |
| W2 로컬 절체와 W3 승인 운영의 범위가 섞여 있었다. | `04/21/31`은 입력별 입장과 실제 활성화를 분리한다. 기존 writer fencing, 승인 최소 대상, 독립 관측과 최신 수락 상태를 재생하는 복구를 판정한다. [Google SRE의 canary 및 대조 관측](https://sre.google/workbook/canarying-releases/) |
| Pack의 Source 인증 수와 파일 open, 구조 실험 목표와 공식 제품 합격선이 섞일 수 있었다. | `03`에서 실제 Source open 분모를 고정하고, `22`에서 pin/incarnation·리클레임·내구 경계를 검증한다. E07은 원 signed 부하와 SLO를 판정한다. [RocksDB의 pin 기반 파일 수명](https://github.com/facebook/rocksdb/wiki/Delete-Stale-Files) · [SQLite의 crash 검증](https://www.sqlite.org/testing.html#crashtesting) |

<a id="dec09-main-intake"></a>

## 12월 9일 main 합류 판정

코드 감사 기준은 원격 Q `e7d21994c7248734d10ef22affd54b4d20d855a7`과 로컬 Q `cda2a80328c07bac9bc5996c0b7e20cc3ef9c4a6`다. 아래는 원 요청·동결 후보·실제 제품 호출을 비교한 인수 범위다. 새 완료 증거는 기존 중앙 큐와 티켓에 귀속한다.

| 결정 | 범위와 근거 | 다음 소유자와 조건 |
| --- | --- | --- |
| **main 유지** | Q에는 test-only raw pack `38e913aa4`, loose Catalog 거절 `7cb2622b4`, Source 관측 wire `08a51b1c0`, AG5와 설치 cohort `f5c8efda3`/`9337f003c`, Lance 보유 `b28f5eccf`, 봉인 producer 거절 `38cb4f1ff`, I01 `e6efd91dd`, 보호 scope 회귀와 overlay 거절 `a2f903cf1`/`cda2a8032`가 들어갔다. 07 문서는 `e91d74e29`에 있다. | 같은 계약을 재적용하지 않는다. Pack codec 9/9·loose Catalog 1/1은 좁은 검증이다. 공개 pack 비용, S 연결, J02 독립 FULL과 4K 제품 재검증은 원 티켓에 남는다. |
| **선별 통합** | 이 작업의 18개 티켓·정본 진입·이전 티켓 라우팅만 인수한다. 이전 계획 23개는 운영 목록에서 내렸고 원문을 SHA-256 보존했다. | 문서와 기존 링크 이관은 제품 후보의 승인과 독립이다. 새 제품 구현은 각 레인의 패치와 중앙 결과에 귀속한다. |
| **후속 후보 보존** | 06 보호 scope `8bf2648b` 3/3은 협폭 공개 경로다. 일반 repo/revision 후보는 `READY_STATIC`, S ranked/Release는 해당 동결의 컴파일 실패로 본문 0/3이다. 07의 `b452cbf8` 31/31은 격리 소유 증거이며, 비교한 query·seal·물리 회귀 3파일은 `b28f5eccf`와 바이트가 같다. 15/17의 옛 컴파일 실패와 18의 28/29 remainder 실패는 해당 후보 기록이다. | 06/07/15/17/18은 합류 SHA로 바뀐 범위만 다시 판정한다. 05의 물리 Source 권위와 13의 출판 증거가 필요한 D02 제품 판정은 해당 입력을 받는다. [중앙 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results) |
| **중복 적용 제외** | 위 main 계약과 동등한 부분은 구 후보의 커밋 번호가 달라도 재적용 대상에서 제외한다. 중앙 입장 전 superseded된 07 Off·17 joined·18 structural·22 loose-runtime 구 요청은 실행 대상으로 내리지 않는다. | 구 요청 및 실패는 검증 이력으로 보존한다. 살아 있는 산출물과 타 레인 브랜치·워크트리는 각 오너가 유지한다. |
| **승인·제품 대기** | 02의 초기 Java 입력 수리 뒤 map이 DFG preissue 스택에서 0/1·SIGABRT·exit 101로 실패했다. 그 다음 크기 수리의 13경로는 S `e474895d8ee`와 동일하지만 새 map/header 실본문 증거는 아직 없다. 31의 CI 합성 RED/GREEN은 좁은 증거로 인수하고 signed C-04/P11 입장은 승인 입력을 기다린다. | 02는 같은 동결의 Bank 두 종단으로, 04/21/31은 요청별 승인 설치와 기존 selector로 판정한다. [S Bank 후계](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md#dec09-bank-input-audit) |

이 채팅의 변경은 공유 Q main의 계획·라우팅에 있다. Dec8 런타임과 패치는 중앙 또는 각 기능 레인이 소유한다. 별도로 정리할 이 채팅 소유 Q 브랜치나 워크트리는 확인되지 않았다.

31번의 현재 코드 잔여와 승인·실행 조건은 [31 운영 연결](tickets/31-release-operations.md#dec09-release-code)과 [중앙 일괄 검증](tickets/31-release-operations.md#dec09-release-next)에 유지한다.

## 이전 문서의 원문 위치

이전 작업본의 정확한 바이트와 SHA-256을 [로컬 보존본](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans)으로 옮겼다. 당시 추적 파일의 커밋 원문은 Q `a7c1674fddc72c6230e630e0c75c401bd065dd1c`의 아래 경로에서도 조회할 수 있다. 미커밋 원문은 로컬 보존본이 근거다.


<!-- Retired source map -->

<a id="q-role-survey"></a>

- [docs/plans/remainings-1.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-1.md) · 인용된 절 [3-offrecord-실행기-보강](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-1.md#3-offrecord-실행기-보강), [4-product4k-첫-실패별-성능-수정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-1.md#4-product4k-첫-실패별-성능-수정), [b-detail](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-1.md#b-detail), [dec07-r18-direct-admission](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-1.md#dec07-r18-direct-admission), [r01](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-1.md#r01), [r02](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-1.md#r02), [r03](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-1.md#r03), [r04](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-1.md#r04), [r05](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-1.md#r05), [r12](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-1.md#r12), [r14](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-1.md#r14), [r15](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-1.md#r15), [r18](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-1.md#r18), [작업-순서와-병렬-소유권](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-1.md#작업-순서와-병렬-소유권)

<a id="q-tail-survey"></a>

- [docs/plans/remainings-2.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-2.md) · 인용된 절 [d02](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-2.md#d02), [d02-producer-exec](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-2.md#d02-producer-exec), [i01](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-2.md#i01), [q01](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-2.md#q01), [q02-clean-pair](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-2.md#q02-clean-pair), [q02-witness-pages](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-2.md#q02-witness-pages), [q03](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-2.md#q03), [tantivy-migration](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/remainings-2.md#tantivy-migration)

<a id="q-earlier-survey"></a>

- [docs/plans/dec-4-remaining-work/remainings-2.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/dec-4-remaining-work/remainings-2.md)

<a id="q-execution"></a>

- [docs/plans/dec-4-misc/EXECUTION.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/dec-4-misc/EXECUTION.md)

<a id="q-epic-index"></a>

- [docs/plans/dec-4-misc/epics/README.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/dec-4-misc/epics/README.md)

<a id="q-authority"></a>

- [docs/plans/dec-4-misc/epics/01-source-authority.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/dec-4-misc/epics/01-source-authority.md)

<a id="q-sessions"></a>

- [docs/plans/dec-4-misc/epics/02-publication-sessions.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/dec-4-misc/epics/02-publication-sessions.md)

<a id="q-recovery"></a>

- [docs/plans/dec-4-misc/epics/03-source-recovery.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/dec-4-misc/epics/03-source-recovery.md)

<a id="q-scope"></a>

- [docs/plans/dec-4-misc/epics/04-query-scope.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/dec-4-misc/epics/04-query-scope.md)

<a id="q-first-page"></a>

- [docs/plans/dec-4-misc/epics/05-lexical-first-page.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/dec-4-misc/epics/05-lexical-first-page.md) · 인용된 절 [dec08-performance-audit](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/dec-4-misc/epics/05-lexical-first-page.md#dec08-performance-audit)

<a id="q-query-cost"></a>

- [docs/plans/dec-4-misc/epics/05-lexical-structural.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/dec-4-misc/epics/05-lexical-structural.md)

<a id="q-incremental"></a>

- [docs/plans/dec-4-misc/epics/06-incremental-source.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/dec-4-misc/epics/06-incremental-source.md)

<a id="q-semantic"></a>

- [docs/plans/dec-4-misc/epics/07-semantic-product4k.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/dec-4-misc/epics/07-semantic-product4k.md)

<a id="q-release"></a>

- [docs/plans/dec-4-misc/epics/08-release-qualification.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/dec-4-misc/epics/08-release-qualification.md) · 인용된 절 [dec07-approved-input](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/dec-4-misc/epics/08-release-qualification.md#dec07-approved-input)

<a id="q-nov26-index"></a>

- [docs/plans/nov-26-remaining/tickets/README.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/README.md)

<a id="q-nov26-store"></a>

- [docs/plans/nov-26-remaining/tickets/01-store-sparse-warm-commit.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/01-store-sparse-warm-commit.md) · 인용된 절 [L13](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/01-store-sparse-warm-commit.md#L13), [L53](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/01-store-sparse-warm-commit.md#L53)

<a id="q-nov26-itemindex"></a>

- [docs/plans/nov-26-remaining/tickets/02-itemindex-sparse-delta.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/02-itemindex-sparse-delta.md) · 인용된 절 [2026-12-03-생산-census-통과와-설치-bank-sdk-후계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/02-itemindex-sparse-delta.md#2026-12-03-생산-census-통과와-설치-bank-sdk-후계), [L120](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/02-itemindex-sparse-delta.md#L120), [L3](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/02-itemindex-sparse-delta.md#L3)

<a id="q-nov26-scrub"></a>

- [docs/plans/nov-26-remaining/tickets/03-native-source-scrub-rebuild.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/03-native-source-scrub-rebuild.md) · 인용된 절 [12월-7일--d02-손상-full과-d01-인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/03-native-source-scrub-rebuild.md#12월-7일--d02-손상-full과-d01-인계), [L17](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/03-native-source-scrub-rebuild.md#L17), [L47](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/03-native-source-scrub-rebuild.md#L47), [L97](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/03-native-source-scrub-rebuild.md#L97), [dec06-d02-parallel-closeout](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/03-native-source-scrub-rebuild.md#dec06-d02-parallel-closeout), [dec06-d02-plan](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/03-native-source-scrub-rebuild.md#dec06-d02-plan), [dec07-d02-manifest-handoff](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/03-native-source-scrub-rebuild.md#dec07-d02-manifest-handoff), [dec07-r14-intake](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/03-native-source-scrub-rebuild.md#dec07-r14-intake), [합격-증거](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/03-native-source-scrub-rebuild.md#합격-증거), [현재-경계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/03-native-source-scrub-rebuild.md#현재-경계)

<a id="q-nov26-ifx150"></a>

- [docs/plans/nov-26-remaining/tickets/04-ifx150-source-publication-integration.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/04-ifx150-source-publication-integration.md) · 인용된 절 [비용과-설치-선행-조건](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/04-ifx150-source-publication-integration.md#비용과-설치-선행-조건)

<a id="q-nov26-ranked"></a>

- [docs/plans/nov-26-remaining/tickets/05-lexical-ranked-page-integration.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/05-lexical-ranked-page-integration.md) · 인용된 절 [닫는-조건](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/05-lexical-ranked-page-integration.md#닫는-조건), [실행-경계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/nov-26-remaining/tickets/05-lexical-ranked-page-integration.md#실행-경계)

<a id="q-inc-index"></a>

- [docs/bugbash/nov-20-native-delta-cost/tickets/README.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/bugbash/nov-20-native-delta-cost/tickets/README.md)

<a id="q-inc01"></a>

- [docs/bugbash/nov-20-native-delta-cost/tickets/INC-01-source-closure.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/bugbash/nov-20-native-delta-cost/tickets/INC-01-source-closure.md) · 인용된 절 [2026-12-01-main-재대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/bugbash/nov-20-native-delta-cost/tickets/INC-01-source-closure.md#2026-12-01-main-재대조), [남은-실행-검증](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/bugbash/nov-20-native-delta-cost/tickets/INC-01-source-closure.md#남은-실행-검증), [소유-회귀-영수증](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/bugbash/nov-20-native-delta-cost/tickets/INC-01-source-closure.md#소유-회귀-영수증), [코드-단위-현황과-검증](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/bugbash/nov-20-native-delta-cost/tickets/INC-01-source-closure.md#코드-단위-현황과-검증), [현재-남은-제품-코드--2026-11-25](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/bugbash/nov-20-native-delta-cost/tickets/INC-01-source-closure.md#현재-남은-제품-코드--2026-11-25)

<a id="q-inc03"></a>

- [docs/bugbash/nov-20-native-delta-cost/tickets/INC-03-product-acceptance.md](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/bugbash/nov-20-native-delta-cost/tickets/INC-03-product-acceptance.md) · 인용된 절 [2026-11-24-보강-계획에서-추가한-케이스](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/bugbash/nov-20-native-delta-cost/tickets/INC-03-product-acceptance.md#2026-11-24-보강-계획에서-추가한-케이스), [2026-11-24-설치-입력과-증분-수용](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/bugbash/nov-20-native-delta-cost/tickets/INC-03-product-acceptance.md#2026-11-24-설치-입력과-증분-수용), [한-파일-편집-비용-측정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/bugbash/nov-20-native-delta-cost/tickets/INC-03-product-acceptance.md#한-파일-편집-비용-측정), [현행-판정--2026-11-25](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/bugbash/nov-20-native-delta-cost/tickets/INC-03-product-acceptance.md#현행-판정--2026-11-25)
