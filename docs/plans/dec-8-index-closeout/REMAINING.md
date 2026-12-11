# Dec 8 closeout · 남은 작업

<a id="dec11-current-13-22"></a>
<a id="dec10-central-followup"></a><a id="중앙-후속-판정--12월-10일"></a><a id="중앙-합류-판정--12월-10일"></a><a id="12월-11일-중앙-인수"></a>

[기존 검증과 원본](EVIDENCE.md) · [S 별도 작업](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/CODE-REMAINING.md#dec10-main-and-proof)

[R01 Source 발급·Btrfs·CAS 합류 순서](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md#r01-source-authority)에서 04/05와 Q 22/D01의 공급 조건 및 [기존 중앙 검증](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md#r01-central-verification)을 관리한다.

22의 보호 게시 V2 연결은 04·05의 승인 설치 입력과 Q의 게시 전 SourceCut을 사용하는 S 설치 호출부를 기다린다. Pack은 03의 warm 판정 뒤 착수한다. D01·D02·C-04와 보호 Matches의 담당은 아래에 있다. [main 호출 경로](EVIDENCE.md#dec11-final-structural-audit)

<a id="installation-approval"></a><a id="외부-입력검증"></a>

## 받아야 할 입력

| 담당 | 실제 입력 |
| --- | --- |
| **04 · 설치 controller** | W2용 승인 Original writer·발급 UID·격리 mount namespace·Git 환경·실 Btrfs source/snapshot FD·이전 writer 차단. 서명 W3용 정본 P07 CURRENT와 유효 lease·동일 S/Q/G 및 signed Q/Linux SQL 이미지. [기존 Source 입력 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-product-authority-supply-v1.json) · [04 설치·Q SourceCut 공급 분담](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-04-installed-source-owner-handoff-v1.json) · [P07 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json) · [원 요청 슬롯의 누락 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-05-product-authority-supply-v1/04-installed-authority-lease-missing-readback-dec11-v1.json) |
| **05·12·13 → Q 22·D01 · 인증 SourceCut** | Q `0f2edfff3`가 같은 Pending과 predecessor에 결속된 판독을 제공한다. S hosted 핀과 설치 SDK·Watch 호출부가 이 응답을 원 peer·signed claim·동결 Original 명부에 결속해 S CAS 전에 소비해야 한다. 승인 설치 입력은 공급 대기며 본문은 **NOT_RUN**이다. [Q 소스 판독](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-22-sealed-prepared-v2-transport-pair-preflight-v1/q-pending-source-cut-main-readback.json) · [설치 공급 일정 판독](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-04-q-source-supply-eta-v1.json) |
| <a id="prepared-contract"></a>**T16 → T10 · hosted Q 검증** | S `faa9bc29bc9`가 hosted Q를 Prepared API와 SDK ACK 수리가 들어간 `6600bc695`에 결속했다. Q manifest·lock과 S root/nested lock은 핀 변경 전과 같다. 의존성 그래프 3/3 · exit 0은 이전 Q `dd715c173`의 결과다. 현행 hosted 컴파일과 제품 본문은 **NOT_RUN**이다. [현행 핀 중앙 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-16-installed-source-prepared-owner-reconciliation-v2/r16-prepared-sdk-hosted-index-main-pin-readback.json) [기존 그래프 영수증](/Users/songmin/.codex/task-evidence/main-integration-dispatch-20261109-01a1a9cb/worktree-closeout-ss-rr-current/prepared-owner-pin-20261211/static-pin-receipt.json) [현재 핀](../../../../semantica-codegraph-v2/tools/ci/contracts/external-rust-workspaces-v1.toml#L17) · [중앙 정적 판독](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-05-product-authority-supply-v1/central-prepared-hosted-q-pin-main-readback.json) |
| <a id="store-expiry"></a>**11·13 · Store 회수** | 초기·후속·RecordOnly Source intent는 S의 기존 Analysis reachability 버전을 무효화한다. 게시 pin 회수는 **BLOCKED**다. 같은 cut의 Source/Workspace·ACK·continuation·미해결 intent·RecordOnly 목록, 승인된 내구 만료, 모든 참조 writer의 fence가 필요하다. [R13 중앙 검증](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/05-facts-replay.md#r13-central-verification) · [만료·보유 목록 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-13-published-retention-membership-supply-v1.json) |

<a id="prepared-publication"></a>

## 보호 게시 · 04 → 11·13·16·22

봉인 V2 송수신과 네 잠금의 Q CAS 보유 검증은 Q·S main에 있다. S 승인 판독기와 전달부도 main에 반영됐다. [V2 합류와 판정](EVIDENCE.md#prepared-v2-transport) · [R04 설치 입장·CAS 재검사](EVIDENCE.md#sealed-prepared-r04) · [잠금 보유](EVIDENCE.md#prepared-q-custody-candidate) · [승인 판독과 전달부](EVIDENCE.md#prepared-approval-fd-readback)

1. **04·11 · 설치 입장.** 이전 writer를 배제한 signed 트랜잭션에서 claim·보유 스키마 설치 함수를 호출한다. 기존 claim 전용 스키마에서는 보유 스키마를 검증해 추가한 뒤 보호 게시에 입장한다. controller가 grant scope·원 provider FD·승인 UID로 보호 Q를 구성한다. controller는 서명에 결속된 `source_precommit_required` 설정과 실제 기동한 Q 프로세스를 함께 인증해, 같은 연결에서만 S의 첫 Submit을 허용한다.
2. **13 · 원 요청과 S CAS.** 설치 FULL·Changed 호출부가 원 Stage를 대조하고 첫 claim과 Btrfs 식별을 한 signed 트랜잭션에 저장한다. 첫 Submit은 같은 보호 Q peer의 Pending에서 반환하고 `AttemptRef`를 내구 결속한다. 같은 peer에 목표 SourceCut을 요청하고, 원 claim과 Original 명부에 결속해 S CAS 전에 사용한다. 같은 permit의 S CAS·HEAD 내구화 뒤에만 Q Resume을 보낸다. [Q 판독 경계](EVIDENCE.md#pending-source-cut-pre-cas) Unknown 재송신은 결속한 시도가 없고 이전 송신자 종료와 원 Stage를 확인한 경우에 한한다. Store 재개는 원 물리 Btrfs 잠금을 먼저 잡고, 같은 peer의 Pending과 원 보유 행을 다시 대조한다. 설치 호출부와 실제 signed AST worker가 필요하다.
3. **05·16·22 · 봉인 보유권 인계.** 설치 S 발급자가 서명 claim, 같은 peer에서 확인한 Q `AttemptRef`, Btrfs의 원 이름·물리 ID가 함께 결속된 기록을 읽고 op9로 Current·lifecycle·Btrfs·Source CAS FD를 넘긴다. Q 설치는 같은 서명 scope에서 원 예약을 독립 판독하는 권위를 V2 제품 진입에 넘긴다. Q는 받은 FD를 검증하고 S 종료 후에도 Catalog CAS 반환까지 보유한다. 설치 저장소 오너는 검증된 회수 기록으로 Btrfs unlink를 호출한다. [호출 경로와 미연결 지점](EVIDENCE.md#prepared-custody-gap)
4. **16 · S Prepared 발급.** S의 `InstalledPreparedOwnerV1`이 op5 입력·op7 승인 전달·op9 잠금을 연결한다. Q `464e11ca0`·`b8317ec3e`는 같은 Pending 아래 private Product 입력 생성·재개방을 제공한다. Q `300140c79`는 인증서를 같은 private 경로에서 등록한다. Q `6600bc695`는 비공개 staging ACK를 처리한다. 기존 Pending과 SDK 응답 회귀는 **NOT_RUN**이다. [중앙 소스 결속](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-22-sealed-prepared-v2-transport-pair-preflight-v1/q-prepared-private-stage-ack-main-readback.json) S V2 controller는 정상 RELEASE 뒤 연결·sequence·lease ID를 보존해 다음 Resume에서 재획득할 수 있다. 미해제 lease 또는 전송 결과 불명에서는 채널을 닫는다. 설치 SDK·Watch가 같은 채널 오너를 재사용하며 원 Product 공급자·설정·FD를 전달하는 호출은 남았다. [승인 판독](EVIDENCE.md#prepared-approval-fd-readback) · [S V2 채널](/Users/songmin/Documents/code-new/semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-execution/src/native_prepared_inherited_v1.rs) · [S controller](/Users/songmin/Documents/code-new/semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/indexing_machine_v2/store/source_pre_cas_claim_v1/installed_prepared_owner_v1/controller_v1.rs)
5. **13 · Published 재개와 ACK8.** S는 signed 보유 행에서 기대 `AttemptRef`를 얻는다. Q의 정본 `NativeBootPublicationReader::published_source_seal_v1`은 잠긴 Catalog에서 실제 attempt·원 요청·view를 판독한다. 현재 S 제품의 재개 경계에는 이 결과를 전달하는 경로가 없고 `PublishedViewMetadata`는 view만 전한다. 원 reader를 재사용하는 설치 경계를 연결하고, 그 결과를 signed 보유 행·원 HEAD·Required 영수증과 대조한 뒤 ACK8을 확정한다. FULL·Changed와 FD7 current/previous는 같은 결속을 사용한다. [Q terminal 정본](../../../crates/quanta-index-catalog/src/native/authority/read_only.rs#L193) · [Q 운영 복구의 exact 비교](../../../crates/quanta-index-searchd-runtime/src/native_boot/restore_forward/source_only_catalog_v7.rs#L1200)

**중앙 검증 순서.** 동일 S/Q/G, 선택 설정·두 lock·실행 이미지·signed worker를 동결한다. 기존 13의 signed predecessor 및 cold Pending exact를 먼저 확인한다. 통과한 뒤 기존 16/22의 승인·V2 exact를 이어간다. 설치 통합은 같은 Q PID·채널의 승인 대기 후 재획득, 마지막 REOPEN 뒤 S 종료와 Q CAS 반환까지 네 잠금 유지, CAS 응답 유실 뒤 새 PID의 동일 attempt·Required·ACK8 재개를 확인한다. 외래 fence·누락 Required·바뀐 물리 ID는 각각 첫 부작용 전에 거절돼야 한다. 기존 요청의 첫 미실행 단계만 중앙에서 재개한다. [signed predecessor](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-13-signed-source-predecessor-commit-fence-main-supply-v1.json) · [cold Pending](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-13-pre-cas-cold-pending-transport-exact-v1.json) · [V2·op7 기존 인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/handoff-01a26233.json)

<a id="구현연결"></a>

## 붙여야 할 제품 코드

| 담당 | 남은 연결 |
| --- | --- |
| <a id="source-issuer"></a>**05·12 · Source 발급** | 05가 04의 승인 Original writer·Btrfs·격리 Git 입력으로 설치 발급자를 연결한다. Q 22/D01은 같은 Pending의 비공개 cut을 S CAS 전에 독립 판독할 수 있게 한다. 12는 보호 Fresh·Watch에 발급자를 연결하고, IDE는 accepted document Source head를 기존 설치 permit에 결속한다. [설치 발급 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-05-product-authority-supply-v1/central-installed-source-issuer-config-readback-v3.json) · [R01 실제 진입과 소유권](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md#r01-source-authority) |
| <a id="protected-search"></a>**06·17 · 보호 검색** | 06은 05의 명부를 view·SourceCut·repo/revision과 read ticket에 결속한다. 17은 첫 페이지와 cursor 재개에서 캐시의 순서·후보·witness를 읽기 전에 같은 ticket을 검증한다. 구성요소는 독립 fixture로 확인할 수 있다. [기존 경로 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-06-text-owner-and-sdk-cursor-batch-v1/central-protected-matches-ticket-and-cache-order-readback.json) |
| <a id="independent-ack8"></a>**01·13 / D01 · 독립 ACK8** | Q `b92bcfad1` 이후 `recover-native`는 인증된 S parent와 원 FD8의 ACK8을 writer fence 아래 읽고 잠긴 selection에 결속한다. 같은 P07·lease에서 실제 current/previous의 원 요청·attempt와 새 PID를 검증하도록 승인 설치 입력을 공급한다. [현행 수신](/Users/songmin/Documents/code-new/quanta-index/crates/quanta-index-searchd-runtime/src/native_recovery.rs#L190) · [기존 공급 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-13-d01-independent-protected-ack8-receiver-supply-v1.json) |
| <a id="independent-full"></a>**15 / D02 · 독립 FULL** | Q `recover-native`의 FD6 증거·봉인 FD8 명부 검증과 독립 FULL 게시는 원격 main에 있다. 05가 승인 설치의 FD8에 원 Source 명부를 공급한 뒤 같은 요청·후보 seal·새 PID 재개를 검증한다. [D02 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-15-d02-independent-full-single-read-exact-rebind-v1.json) · [제품 호출부](EVIDENCE.md#installed-cutover-callers) |
| <a id="release-operations"></a>**31 · 서명 설치 운영** | C-04 발행기의 기존 영수증 재개는 Q main에 있다. 설치 연결은 **BLOCKED**다. 승인된 controller가 같은 P07 또는 승인된 후계 lease에서 V7 선택 CAS·FD6 판독 뒤 `approve_selected_install`을 호출하고, 최초 발행에 held signer를 공급해야 한다. 이어 S receipt 재개방과 P11 보호 설치를 연결한다. [발행기 현행 소스](EVIDENCE.md#c04-retained-approval-replay) · [발행 caller 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-31-c04-v7-controller-caller-custody-v1.json) |

<a id="pack-cutover"></a>

## 제품 코드 착수 조건 · 03 → 22 Pack

동결 `596b2d62d`의 회귀·공개 정확성·물리 open 30건은 통과했고 warm은 호스트 관측 시간 초과로 실패했다. 동일 ELF의 warm 1건에 한정된 재개 승인은 단계별 후보와 영수증을 검증하는 중앙 집계 바인딩으로 이어진다. 이 입력의 warm 본문은 **NOT_RUN**이다. 구 ELF의 결과는 동결 후보에 귀속한다. [재개 승인](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-03-user-resume-existing-w1-warm-v1.json) · [R07 중앙 큐 바인딩](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-03-gate-deferred-literal-copy-elision/warm-only-central-runner-binding-r07-v2.json)

R07 main은 열린 FD의 헤더 검증 `99b3c6380`, 손상 회귀 `f2d66d5ce`, CodeSearch 본문 인계와 공개 matrix `c52f9519b`를 포함한다. [중앙 정적 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-03-gate-deferred-literal-copy-elision/r07-main-existing-selectors-readback-v1.json)의 기존 Rust exact 3개와 현행 W1 검증은 **NOT_RUN**이다. 실행 재개 후 중앙 큐에서 이 exact들을 기존 ID로 판정하고, 헤더 읽기와 excerpt 경로가 바뀐 W1 후보의 ELF를 따로 결속한다.

`DEC8-03-gate`가 해당 후보의 정확성·물리 open과 p95 짝비 ≤0.80 및 A/A 변동 밖 개선까지 **VERIFIED**로 판정하면 22가 위치 세대 pin·영속 쓰기·게시 CAS·회수를 연결한다. 공유 Catalog·selection 합류는 13 → 15 → 22 순서다. Pack 단독은 현행 Q SourceCut·operation·ACK를 유지하고 15의 독립 FULL 및 새 PID로 판독한다. C1 동시 후보에는 13·21 수용 근거도 필요하다. [동결 근거](EVIDENCE.md#pack-warm-evidence) · [15 입력](EVIDENCE.md#installed-cutover-callers)

<a id="central-validation"></a>

## 실행 보류 · 재개 시 기존 요청

기존 요청은 중앙 큐에서 이어간다. [실행 인계 원본](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/handoff-01a26233.json) · [구 요청의 후계·동결 실행·W0 소스 복구 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-CENTRAL-resume-and-retired-input-readback.json)

| 담당 | 첫 미실행 범위 |
| --- | --- |
| <a id="java-validation"></a>**02·14 Java** | 중앙 실행 보류. 원 map `ca700548229c`는 S SDK 기본 8 MiB 워커에서 **FAILED** 0/1·exit 101이며 해당 header는 미진입이다. 보관 Q overlay·G를 수리 S tree `bbcc31a5daf2`에 결속한 뒤 기존 `DEC8-02-bank-native-frame-v1`에서 map→header를 순서대로 판정한다. 같은 동결 입력의 각 1/1·exit 0 이후에만 기존 14 paid owner 10개가 입장한다. [동결과 본문](EVIDENCE.md#java-structural) · [S R11 중앙 계획](../../../../semantica-codegraph-v2/docs/bugbash/dec-4-07-java-relations-final/validation.md#r11-central-plan) |
| **05·06·17 Source·검색** | Source Wire·SDK/Linux, 06 Q/S scope·cursor, 17 Matches v5의 등록 45개를 확인한다. [Source·검색 입력](EVIDENCE.md#source-search-exacts) |
| <a id="semantic-validation"></a>**07 Semantic·4K** | 중앙 실행 보류 해제 후 Lance 독립 3개를 먼저 확인하고, 현행 Semantic·Searchd Runtime·cargow에 결속한 ANN4K와 macOS fixture Product4K Off를 판정한다. Linux 제품 수용은 승인 ELF·XFS writer 입력으로 같은 4K selector를 실행해 첫 재시작의 40/200/600/0 필터군, overlay close, 두 번째 재시작과 세 기동의 ELF digest를 확인해야 한다. Linux 입력은 **BLOCKED**, 현행 4K 본문은 **NOT_RUN**이다. [Semantic 입력](EVIDENCE.md#semantic-exacts) |
| <a id="structural-validation"></a>**18 Structural** | 원 v6 후속 실행은 28/29 **FAILED**다. 현행 lock에서 당시 실패한 cold scope-cache selector 1개를 먼저 확인한다. 통과하면 기존 후속 32개를 실행한다. [Structural 입력과 실패 selector](EVIDENCE.md#structural-evidence) · [07·17·18 입력 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-CENTRAL-product-consumer-and-gate-input-readback.json) |
| **13·16 Source 재개** | 13은 승인된 기존 writer 배제 아래 signed AST worker의 기존 claim 스키마 확장을 검증한다. 16은 Current만 남거나 원 매니페스트가 바뀐 경우 게시 콜백이 실행되지 않는지 기존 Rust exact의 RED·GREEN 한 건씩 확인한다. 최신 격리 패치는 오너 합류 대기다. [Source 재개 근거](EVIDENCE.md#source-manifest-reopen) |
| **11·22 Source CAS FD** | v5 두 exact에 승인 Linux와 no-default QBC class `quanta-sdk-session-backend-owner.no-default.0ffaedf60540` 등록이 필요하다. Owner GC·재시작 회귀는 그 뒤 독립 판정한다. FD 인계 양성은 Owner·Publisher·SDK 세 UID의 실제 FULL → V4 issued DELTA A → DELTA B fixture로 확인한다. [기존 exact와 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-22-s-retained-source-cas-reclaim-fd-main-supply-v1.json) |
| **22 Runtime·retained BOOT** | 기존 두 exact는 main에 있고 본문은 **NOT_RUN**이다. 중앙 일괄에서 소켓 bind 전 loose 포맷 불일치 거절과 손상된 retained marker의 선택 보존을 각각 확인한다. [기존 selector 결속](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-22-q-session-hardening-main-batch-input-v1/current-main-runtime-boot-source-binding.json) |
| **22 런처·Prepared 전송** | 기존 보호 런처 selector에서 봉인 설정의 자식 미기동과 원 소켓 유지를 확인한다. 기존 Prepared 배치의 Linux exact 1개에서 V1 응답 길이·본문의 부가 FD 거절, 연결 재사용 거절, 잠금 해제를 확인한다. [런처 수정 범위](EVIDENCE.md#dec11-sealed-launcher) · [V1 소스와 selector](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-22-prepared-v1-reply-descriptor-refusal-main-supply-v1.json) |
| <a id="integration-validation"></a>**21 통합** | V9 rename/base·snapshot 4개와 신규 보유 할당 회귀 1개를 기존 Store 프로필에서 한 번씩 판정한다. 서명 Source·Product의 4,097단계 새 PID 재개와 SDK·Watch·Prepared/BOOT의 기존 exact를 확인한다. 04 승인 설치에서는 원 ACK8·독립 FULL을 확인한다. Q가 op7 승인 뒤 마지막 REOPEN 응답을 받은 시점과 Catalog CAS 사이에 S를 종료하고, 경쟁 writer·회수가 CAS 반환까지 차단되는지 확인한다. 새 PID에서 같은 attempt의 terminal seal을 대조한다. 서명 Fresh·restart·rollback/restore-forward 및 비용도 판정한다. [통합 입력](EVIDENCE.md#integration-exacts) |

[사용자 실행 보류](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-03-user-hold-runtime-code-only-v1.json)
