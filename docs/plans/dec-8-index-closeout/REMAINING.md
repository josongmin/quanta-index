# Dec 8 closeout · 남은 작업

<a id="dec11-current-13-22"></a>
<a id="dec10-central-followup"></a><a id="중앙-후속-판정--12월-10일"></a><a id="중앙-합류-판정--12월-10일"></a><a id="12월-11일-중앙-인수"></a>

[기존 검증과 원본](EVIDENCE.md) · [S 별도 작업](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/CODE-REMAINING.md#dec10-main-and-proof)

**집중 유닛 회귀.** 기존 중앙 요청의 Structural·Matches·Prepared V2·Pack `lib` exact 8개를 컴파일 수리가 포함된 Q 후보에 재결속한다. 등록 입력 `1d16e1599`의 본문은 **NOT_RUN**이다. [유닛 회귀 근거](EVIDENCE.md#12월-11일--집중-유닛-회귀)

[R01 Source 발급·Btrfs·CAS 합류 순서](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md#r01-source-authority)에서 04/05와 Q 22/D01의 공급 조건 및 [기존 중앙 검증](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md#r01-central-verification)을 관리한다.

보호 게시의 남은 코드 작업은 S의 SDK·Watch 설치 호출과 Q 배포 V2 연결이다. Pack은 03의 warm 판정 뒤 착수한다. [제품 호출부 판독](EVIDENCE.md#r01-published-component-readback) · [R18 중앙 인계](../../../../semantica-codegraph-v2/docs/plans/oct-26-master-closeout/tickets/MAIN-AI-SDK-CLOSEOUT-20261110.md#r18-central-runtime)

<a id="installation-approval"></a><a id="외부-입력검증"></a>

## 받아야 할 입력

| 담당 | 실제 입력 |
| --- | --- |
| **04 · 승인 설치 입력** | W2용 승인 Original writer·발급 UID·격리 mount namespace·Git 환경·실 Btrfs source/snapshot FD·이전 writer 차단. 서명 W3용 정본 P07 CURRENT와 유효 lease·동일 S/Q/G 및 signed Q/Linux SQL 이미지. [기존 Source 입력 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-product-authority-supply-v1.json) · [04 설치·Q SourceCut 공급 분담](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-04-installed-source-owner-handoff-v1.json) · [P07 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json) · [원 요청 슬롯의 누락 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-05-product-authority-supply-v1/04-installed-authority-lease-missing-readback-dec11-v1.json) |
| <a id="store-expiry"></a>**11·13 · Store 회수** | 초기·후속·RecordOnly Source intent는 S의 기존 Analysis reachability 버전을 무효화한다. 게시 pin 회수는 **BLOCKED**다. 같은 cut의 Source/Workspace·ACK·continuation·미해결 intent·RecordOnly 목록, 승인된 내구 만료, 모든 참조 writer의 fence가 필요하다. [R13 중앙 검증](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/05-facts-replay.md#r13-central-verification) · [만료·보유 목록 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-13-published-retention-membership-supply-v1.json) |

<a id="prepared-publication"></a>

## 보호 게시 · 04 → 11·13·16·22

- **11·13·16:** 이전 writer를 배제한 설치에서 signed AST 스키마를 적용한다. 보호 SDK·Watch가 기존 첫 Submit·cold Pending·Source CAS·Prepared Resume과 terminal seal·Required·ACK8 정산을 실제로 호출하도록 연결한다. 첫 전송 전 종료된 Unknown은 결속된 시도가 없고 이전 송신자 종료와 원 Stage가 확인된 경우에만 재개한다. [S 제품 연결](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md#r01-source-authority)
- **04·22:** Q 배포 V2에 S 스트림과 독립 예약 판독자를 넘긴다. 같은 Pending으로 승인 대기와 재획득을 이어가고, 정확한 원 FD 네 개를 Catalog CAS 반환까지 보유한다. [Q 설치 순서](#r04-installation-plan)
- **21:** 기존 13의 signed predecessor 및 cold Pending을 먼저 판정하고 16·22의 승인·V2 exact를 이어간다. 마지막 REOPEN 뒤 S 종료, CAS 응답 유실 뒤 새 PID의 원 attempt·Required·ACK8 재개는 실제 승인 설치에서 수락한다. [중앙 검증](#central-validation) · [독립 ACK8](#independent-ack8)

<a id="r04-installation-plan"></a>

## R04 · 봉인 V2와 C-04 설치 순서

Q 배포 바이너리는 일반 `run_command`를 연결한다. `run_command_with_sealed_prepared_stream_v2`에 원 S 스트림과 설치 `NativePreparedSourceCustodyAuthorityV2`를 넘기는 배포 호출이 남았다. S SDK·Watch의 Prepared driver 연결은 [E01](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md#r01-source-authority)에서 추적한다. [Q 배포 진입](../../../crates/quanta-index-searchd-runtime/src/bin/quanta-index-searchd.rs#L5) · [Q V2 진입](../../../crates/quanta-index-searchd-runtime/src/native_product.rs#L2886)

| 순서 · 담당 | 남은 작업과 완료 조건 |
| --- | --- |
| 1 · 04 Root/F · R14 | W2 설치 판정에 승인 Original/Btrfs·Git 권위와 이전 writer 배제 증거를 공급한다. C-04는 P07 CURRENT 또는 승인 후계의 동일 S/Q/G·SQL/ELF·유효 lease, 최초 발행용 held signer를 공급한다. 설치 증거 **BLOCKED**. [04 원 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json) · [원 Source 공급](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-04-installed-source-owner-handoff-v1.json) |
| 2 · R04/Q 22 · R01/R02/R14 | controller가 선택 보호 설정·grant·실제 기동한 Q peer를 함께 확인하고, Q V2 진입에 원 S 스트림과 독립 설치 권위를 전달한다. 독립 판독자는 같은 scope·attempt·원 요청·물리 snapshot의 네 역할과 op8 예약 원문 SHA-256을 원 저장소에서 읽는다. S의 설치 driver와 SDK·Watch 호출자가 같은 채널에서 원 Pending·Source CAS·Resume을 잇는다. Q는 Catalog CAS 직전에 원 예약 해시와 네 역할을 S 스트림 없이 다시 확인하고, op9로 받은 네 잠금을 CAS 반환까지 유지한다. 구성요소 **READY_STATIC**, 제품 호출 구현 대기, 승인 설치 검증 **BLOCKED**. [V2 소스 판정](EVIDENCE.md#sealed-prepared-r04) · [연결 FD 회귀](EVIDENCE.md#r04-prepared-socket-flags) · [S 합류 경계](../../../../semantica-codegraph-v2/docs/plans/oct-26-master-closeout/tickets/MAIN-AI-SDK-CLOSEOUT-20261110.md#r18-보호-게시-합류-순서) |
| 3 · 04 Root/F · 31 C-04/D | 같은 승인 설치의 V5 Required → V7 두 번째 RestoreForward에서 선택 CAS와 FD6를 독립 판독한 뒤 controller가 기존 `approve_selected_install`을 호출한다. 응답 유실 재시도에서는 기존 정규 영수증을 재개하고 새 Q PID에서 동일 BOOT·History를 대조한다. 발행기 재개 **READY_STATIC**, 설치 호출 **BLOCKED**. [발행기 판정](EVIDENCE.md#c04-retained-approval-replay) · [31 caller 원 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-31-c04-v7-controller-caller-custody-v1.json) |
| 4 · 21 중앙 검증 | 실행 보류 해제 후 기존 13·16·22 요청에서 signed Store와 Q V1/V2·승인 FD 회귀를 같은 동결로 묶는다. 기존 31 승인서 회귀를 이어서 수거한다. 설치는 같은 채널 Pending 재획득, 외래 peer·예약의 첫 부작용 전 거절, op8 뒤 독립 예약이 바뀌면 CAS 전 거절, 마지막 REOPEN 이후 S 종료에도 원 예약 독립 판독과 네 잠금 유지, CAS 응답 유실 뒤 새 PID의 동일 terminal seal·ACK8, C-04의 영수증·History를 확인한다. 현행 본문 **NOT_RUN**. [V1 기존 배치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-22-prepared-v1-reply-descriptor-refusal-main-supply-v1.json) · [V2 기존 배치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-22-sealed-prepared-v2-transport-pair-preflight-v1.json) · [31 승인서 기존 배치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-31-c04-retirement-receipt-authority-overlay-v1.json) |


<a id="r02-open-acceptance"></a>

### R02 · 남은 수락

| 담당 | 남은 일 |
| --- | --- |
| 13·16 / 05·12 | 설치 SDK·Watch의 per-Original 공급자에서 signed Store와 Prepared 드라이버를 호출한다. 같은 원 attempt의 검증된 terminal을 FULL·Changed의 Required/ACK8까지 전달한다. 회수된 query view 재열람 없이 정산해야 한다. [설치 호출 경계](../../../../semantica-codegraph-v2/docs/plans/oct-26-master-closeout/tickets/MAIN-AI-SDK-CLOSEOUT-20261110.md#r18-controller-location) |

| 21 중앙 · 보호 C1 | 일반 C1 Core의 종료된 1본문은 증거 원장에 보존한다. D01 원 인계는 **READY_STATIC**이다. 후속 중앙 입장은 정본 S/Q/G 동결과 Store 프로필 등록이 빠져 **BLOCKED**, 보호 terminal·signed Store 본문은 0건이다. 승인 설치 ACK8은 [독립 ACK8](#independent-ack8)에서 판정한다. [보호 C1 근거](EVIDENCE.md#r02-c1-published-source-seal) |
| 12·13 / 21 중앙 · Cold Watch | 기존 `DEC9-12-protected-signed-java-current-watch-two-pid-fixture-static-v1` **BLOCKED**, 본문 0건. 승인된 V7·Q·SQL·poll 입력, 보호 Store와 원 Source 오너가 갖춰지면 기존 signed Java 두 PID 재시작을 수락한다. [중앙 판정](EVIDENCE.md#r02-cold-watch-main) |
| <a id="prepared-contract"></a>**T10 · hosted Q 검증** | `main`의 Q 핀 `0ca99f20e`로 기존 hosted 컴파일·locked graph를 판정한다. 현행 본문 **NOT_RUN**. [핀과 원 검증 범위](EVIDENCE.md#r02-c1-published-source-seal) |

<a id="구현연결"></a>

## 붙여야 할 제품 코드

| 담당 | 남은 연결 |
| --- | --- |
| <a id="source-issuer"></a>**05·12 · Source 발급** | 보호 Fresh·Watch에서 승인 per-Original 공급자를 등록하고 signed Store·Prepared를 호출한다. Git/Btrfs 관측과 같은 Pending의 SourceCut 보관은 구현돼 있다. 제품 호출 **미연결**, 설치 **BLOCKED**. [S의 현재 호출과 담당](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md#r01-source-authority) · [제품 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-04-installed-source-owner-handoff-v1.json) |
| <a id="protected-search"></a>**06·17 · 보호 검색** | Catalog가 BOOT의 내구 보호 결속으로 일반 Exact·Latest 발급과 기존 pin 사용을 거절한다. 공개 stateless Text 계열, Semantic의 두 경로와 QueryGraph도 이 입장을 사용한다. Native metadata와 Source·Projection owner 조회도 같은 보호 입장을 사용한다. 단일 Control 소켓에서 커널이 확인한 소유자 UID 또는 root는 설치 게시와 복구의 원 readback을 계속 사용할 수 있다. 공개 PublishedViewMetadata는 보유 중인 공개 view만 반환한다. Linux의 실제 비소유자 Control peer 회귀를 기존 06·17 보조 범위에 연결했다. root·SETUID/SETGID가 있는 호스트의 본문은 **NOT_RUN**이다. Q `995b2df33`은 첫 Published Source seal부터 BOOT 선택 전까지의 일반 읽기도 거절한다. S Source-only ranked·unpaged Text는 설치 Source의 repo·revision·exact view로 보호 ticket을 연다. 기존 06·17에서 보호 지정 전 일반 pin, 과거 Exact view의 재시작 뒤 일반 재오픈, 정상 보호 첫 페이지·cursor를 확인한다. 실제 봉인 V2 배포 호출과 04·05 Original 명부 공급은 **BLOCKED**이고 현행 본문은 **NOT_RUN**이다. [Catalog 입장](../../../crates/quanta-index-catalog/src/native/authority/lifetime.rs) · [이전 공개 composite 경로 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-17-i01-landed-exacts-v5/r08-01-public-composite-admission-readback-v2.json) · [후계 동결과 기존 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-17-i01-landed-exacts-v5/r08-01-landed-public-seal-and-s-consumer-readback-v3.json) · [공개 회귀](../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/code_search_frontdoor.rs) |
| <a id="independent-full"></a>**15 / D02 · 독립 FULL** | 중앙 Linux 단위 회귀 5개 **NOT_RUN**. 설치 최초 게시의 명부 공급은 **BLOCKED**다. S 최초 게시의 영수증·봉인 FD8 수신 경로가 연결됐다. 04/05의 승인 Original 스냅숏·Git 명부와 Q 22/D01의 동일 Pending 게시 전 SourceCut을 기존 설치 서명 영수증에 공급한다. 별도 P07도 같은 설치 후보에 결속한다. 설치 본문 **NOT_RUN**. 승인 입력이 갖춰지면 단일 leaf CAS, 공유·누락 Product 거절, 새 PID의 동일 terminal을 기존 중앙 실행에서 확인한다. [중앙 회귀](EVIDENCE.md#d02-central-linux) · [제품 호출부](EVIDENCE.md#installed-cutover-callers) · [04/05 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-04-installed-source-owner-handoff-v1.json) |
| <a id="release-operations"></a>**31 · 서명 설치 운영** | C-04 발행기의 기존 영수증 재개는 Q main에 있다. 설치 연결은 **BLOCKED**다. 승인된 controller가 같은 P07 또는 승인된 후계 lease에서 V7 선택 CAS·FD6 판독 뒤 `approve_selected_install`을 호출하고, 최초 발행에 held signer를 공급해야 한다. 이어 S receipt 재개방과 P11 보호 설치를 연결한다. [발행기 현행 소스](EVIDENCE.md#c04-retained-approval-replay) · [발행 caller 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-31-c04-v7-controller-caller-custody-v1.json) · [P11 잔여 증명](#p11-release-verification) |

<a id="p11-release-verification"></a>

**31 · P11 출하 `BLOCKED`.** P09 선행 결과, 승인 Linux P10 ELF와 현재 manifest를 공급한다. 같은 S/Q/G·Cargo lock·등록 QBC lane에서 caller/kernel 2건을 실행한 뒤, 같은 ELF의 승인 대상에서 v2 actor·독립 관측자·등록 Ed25519 키로 deploy → activation → rollback을 검증한다. P10과 P11 네 등록은 `staged`이며 Q 로컬 등록 경로의 현재 manifest는 0/5다. [운영 입력](../../operator/p11-operational-proof.md#registered-inputs) · [DEC8-31 등록](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-31-w1-release-registration-v1.json) · [DEC9-31 배치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-31-landed-main-batch-input-v1.json)

<a id="release-guard-verification"></a>

**04/06/31 · guard 회귀 `NOT_RUN`.** 실행 보류가 해제되면 기존 검증 요청에서 frozen list·중첩 Cargo의 owner 강제 종료와 P11 발급자 강제 종료를 확인한다. 정산 동안 경쟁자가 진입하지 못하고, 정산 뒤 잠금을 다시 잡으며, 미완료 퇴역 manifest나 이전 P11 성공이 발행되지 않아야 한다. 관측 실패 주입은 복구 뒤 실제 정산까지 잠금 유지를 확인한다. 04.4의 승인 Linux 퇴역 본문 128개는 별도 수용 조건이다. [회귀와 소스 근거](EVIDENCE.md#release-guard-custody) · [퇴역 수용](../nov-20-native-cutover-closeout/tickets/06-tantivy-retirement.md#검증) · [기존 P11 오너 인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-31-c04-p11-existing-owner-handoff-v1.json)

**31 · 저장된 P11 terminal 재발급 회귀 `NOT_RUN`.** 기존 발급 요청에서 기본 CLI의 archive·current alias 결속과 외래 schema 거절을 확인한다. [회귀 근거](EVIDENCE.md#p11-default-schema-retry)

**31 · 중단된 P11 시도 정산.** 강제 종료 뒤 같은 시도의 완성된 서명 terminal만 재발급하는 회귀는 **NOT_RUN**이다. Post 전 중단의 성공 정산은 **BLOCKED**다. 기존 E06/E08·P11 오너가 원 run/request와 실제 target commit을 결속한 독립 기록, post 확인까지의 선택·writer fence 연속성을 공급해야 한다. [운영 정산 계약](../../operator/p11-operational-proof.md#execution-and-publication) · [기존 오너 인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-31-c04-p11-existing-owner-handoff-v1.json)

<a id="pack-cutover"></a>

## 제품 코드 착수 조건 · 03 → 22 Pack

1. **03 W0 공개 읽기.** Q `655967ce3`의 CodeSearch matrix는 loose SourceRecord를 숨긴 상태에서 공개 첫 페이지와 4,096파일·캐시 활성 연속 페이지의 excerpt, 게시 `OwnerKey`·`ObjectRef`, 연속 페이지의 본문 읽기 1회를 확인한다. SourceRecord wire·child refs·FD 손상 거절은 기존 `DEC8-03-raw-probe-v3`와 `DEC9-03-public-raw-w0-v1`, matrix는 `DEC10-03-w0-query-matrix-cursor-input-v2`를 사용한다. pinned publish와 W0 warm은 기존 물리·공개 판정에 의존한다. 현행 Rust 본문은 **NOT_RUN**이다. [이전 W0 물리 open 동결](EVIDENCE.md#pack-w0-physical) · [공개 matrix](../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/literal_anchor/raw_pack_experiment/query_matrix.rs) · [현행 중앙 근거](EVIDENCE.md#pack-r07-current)
2. **03 W1 후보 판정.** 기존 `DEC8-03-gate`에서 raw·warm fixture 패치를 보호 세션 진입점에 재결속한다. 후계 Source·tree·lock·ARM64 ELF를 결속한 뒤 같은 ELF로 회귀·공개 정확성 → physical open census → warm ABBA를 판정한다. Census는 실제 SourceRecord open과 동일 View·SourceCut의 대조군 분모를 요구한다. 기존 W1의 document 대조군은 보호 세션에서 거절되는 `SearchTextPage`를 호출한다. 보호 `SearchText`와 실제 document open·거절 순서·phase 관측을 함께 결속한 뒤 후보를 판정한다. Literal copy elision은 현재 동결 후보에서 repository scope가 없을 때만 활성화되므로 보호 경로의 효과를 별도로 확인한다. 동결 `596b2d62d`의 30/31 및 같은 ELF 한정 warm 재개는 해당 후보의 기록이다. 현행 W1은 **NOT_RUN**이고 중앙 실행은 **USER_HOLD**다. [동결 근거](EVIDENCE.md#pack-warm-evidence) · [중앙 실행 오너](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/owner-01a26233.json)
3. **22 위치 세대와 회수.** W1에서 정확성·물리 open과 p95 짝비 ≤0.80 및 A/A 변동 밖 개선이 모두 **VERIFIED**가 되어야 착수한다. 위치 세대 pin·영속 쓰기·게시 CAS를 연결하고, 마지막 reader pin 반환 뒤 회수와 새 PID에서의 재시작을 확인한다. 공유 Catalog·selection 합류는 13 → 15 → 22 순서다. Pack 단독은 현행 Q SourceCut·operation·ACK를 유지하고 15의 독립 FULL로 판독한다. C1 동시 후보에는 13·21 수용 근거도 필요하다. [15 입력](EVIDENCE.md#installed-cutover-callers)

<a id="central-validation"></a>

## 중앙 검증 · 기존 요청

기존 요청은 중앙 큐에서 이어간다. [실행 인계 원본](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/handoff-01a26233.json) · [구 요청의 후계·동결 실행·W0 소스 복구 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-CENTRAL-resume-and-retired-input-readback.json)

**P02 Small Off.** main `5201a0467`의 Rust exact 2건은 중앙 결과를 기다린다. 승인 Linux XFS writer·quota·lease 부재로 Small seed 42·Layered V2·Off 입장은 **BLOCKED**, 실행은 0건이다. 입장 뒤 교체 직후와 재시작 후의 v3 독립 FULL 증거와 단계 시간을 확인한다. [P02 수용 범위](../nov-24-native-enhancement/tickets/P02-layered-delta-cost.md#12월-11일--첫-q-단독-layered-v2-off) · [중앙 후계 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC11-P02-small42-layered-off-main-successor-v2.json) · [writer 입장 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-P02-small42-layered-off-main-successor-v2/runtime-admission.json)

| 담당 | 첫 미실행 범위 |
| --- | --- |
| <a id="independent-ack8"></a>**01·13 / D01 · 승인 설치 검증** | S→Q의 독립 ACK8 인계·수신은 main에 있다. 기존 Signed Linux 요청에 P07 CURRENT·유효 lease와 current/previous 서명 예약을 결속한다. 외래 요청의 rename 전 거절과 rename 뒤 terminal 유실 재개가 남았다. 설치 **BLOCKED**, 현행 설치 본문 **NOT_RUN**. [원 설치 요청과 근거](EVIDENCE.md#d01-current-verification) · [설치 수락](../../../../semantica-codegraph-v2/docs/plans/nov-28-bugbash-structural-closeout/tickets/13-cutover-r5-p11.md#r05-d01-original-ack8) |
| <a id="java-validation"></a>**02·14 Java 수락** | 첫 미실행 단계는 02의 수리 동결 Bank map이다. 보관 Q overlay·G와 S tree `bbcc31a5daf2`를 결속한다. 중앙에서 map 1/1·exit 0 뒤 같은 동결의 pending-header를 판정하고, header도 1/1·exit 0이면 14 paid owner 원 10개를 입장시킨다. [입력·기존 실패·요청 ID](EVIDENCE.md#java-structural) · [S 중앙 계획](../../../../semantica-codegraph-v2/docs/bugbash/dec-4-07-java-relations-final/validation.md#r11-central-plan) |
| **05·06·17 Source·검색** | Source Wire·SDK/Linux, 06 Q/S scope·cursor와 선택 rank lookup의 메모리 미확보, 17 Matches v5의 등록 45개를 확인한다. [Source·검색 입력](EVIDENCE.md#source-search-exacts) · [ranked 후계와 기존 요청](EVIDENCE.md#r18-ranked-continuations) · [R08 Matches·cursor 기존 요청 결속](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-17-i01-landed-exacts-v5/r08-sdk-and-warm-cursor-source-rebind.json) |
| <a id="pack-validation"></a>**03 Pack · R07** | 기존 Storage·공개 포트 2건은 `70db439ca`에서 **2/2 · exit 0**이다. [동결 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/r07-r09-focused-existing-exacts-70db439ca/r07-storage.terminal.json) 다음은 보호 세션을 사용하는 기존 matrix의 4,096파일·128행 pack이다. matrix는 4,096·4,097·8,194·16,388파일 입력과 기존 selector를 사용한다. 게시 중 pin과 W0 warm은 기존 물리·공개 선행 조건 이후에 이어간다. W1은 기존 gate에서 하나의 후계 ARM64 ELF로 정확성·물리 open·warm을 모두 결속한다. 현행 본문은 **NOT_RUN**이다. [03 → 22 착수 조건](#pack-cutover) · [현행 중앙 입력](EVIDENCE.md#pack-r07-current) |
| <a id="semantic-validation"></a>**07 Semantic·4K** | **실행만 남음.** UDS·Auto 2건은 공용 Harness 수정 `aa9202d72` 이후의 중앙 입력에서 실행한다. W1 vendor 3건·multipart 4건도 판정한다. 동일 소스·resolver의 ANN4K → macOS Product4K Off v7도 미실행이다. Linux release 4K는 승인 ELF·stock SQLite/XFS quota·writer preflight를 받아 trace Off, 첫 재시작 필터 40/200/600/0행, overlay close, 두 번째 재시작과 세 ELF 해시를 확인한다. 실제 reclaim·reopen·fallback 0은 [Root/F](../nov-20-native-cutover-closeout/tickets/07-product-qualification.md#ann과-hybrid), 선택 BOOT·서명 P07/P11은 [31 설치](#release-operations)가 담당한다. [완료 근거와 실행 입력](EVIDENCE.md#semantic-exacts) |
| <a id="structural-validation"></a>**18 Structural** | 원 v6 후속 실행은 28/29 **FAILED**다. 현행 lock에서 당시 실패한 cold scope-cache selector 1개를 먼저 확인한다. 통과하면 기존 후속 32개를 실행한다. [Structural 입력과 실패 selector](EVIDENCE.md#structural-evidence) · [07·17·18 입력 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-CENTRAL-product-consumer-and-gate-input-readback.json) |
| **13·16 Source 재개** | signed 스키마 이관과 원 매니페스트 누락·손상 시 게시 콜백 거절을 검증한다. [Source 재개](EVIDENCE.md#source-manifest-reopen) |
| **11·22 Source CAS FD** | v5 두 exact에 승인 Linux와 no-default QBC class `quanta-sdk-session-backend-owner.no-default.0ffaedf60540` 등록이 필요하다. Owner GC·재시작 회귀는 그 뒤 독립 판정한다. FD 인계 양성은 Owner·Publisher·SDK 세 UID의 실제 FULL → V4 issued DELTA A → DELTA B fixture로 확인한다. [기존 exact와 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-22-s-retained-source-cas-reclaim-fd-main-supply-v1.json) |
| **22 Runtime·retained BOOT** | 기존 두 exact는 main에 있고 본문은 **NOT_RUN**이다. 중앙 일괄에서 소켓 bind 전 loose 포맷 불일치 거절과 손상된 retained marker의 선택 보존을 각각 확인한다. [기존 selector 결속](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-22-q-session-hardening-main-batch-input-v1/current-main-runtime-boot-source-binding.json) |
| **22 런처·Prepared 전송** | 기존 보호 런처 selector에서 봉인 설정의 자식 미기동과 원 소켓 유지를 확인한다. 기존 Prepared 배치의 Linux exact 1개에서 V1 응답 길이·본문의 부가 FD 거절, 연결 재사용 거절, 잠금 해제를 확인한다. [런처 수정 범위](EVIDENCE.md#dec11-sealed-launcher) · [V1 소스와 selector](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-22-prepared-v1-reply-descriptor-refusal-main-supply-v1.json) |

| <a id="integration-validation"></a>**21 일반 V9 Store** | 기존 Store의 마지막 실행은 `E0308` 컴파일 실패·본문 0건이다. 후계의 rename/base·snapshot 4개와 retained-origin 할당 1개는 기존 QBC 프로필에서 **NOT_RUN**이다. [원 실패·현행 선택자](EVIDENCE.md#integration-exacts) |
| **12·21 서명 Watch·V9** | 같은 S/Q/G의 P07 CURRENT, 실제 Q·SQL 이미지/lock, 활성 lease가 필요하다. 서명 Watch와 4,097단계 Source·Product의 별도 PID 재개는 **BLOCKED**·본문 0건이다. [서명 입장](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-12-v9-signed-depth-4097-existing-sdk-exact-v1.json) · [보호 설치 시나리오](#prepared-publication) |
| **12 Wire·Facts** | 이전 영수증은 해당 동결에 귀속한다. 현행 같은 Q/G 보관본의 두 exact는 **NOT_RUN**이다. [원 요청과 동결](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-12-wire-facts-existing-paid-source-exacts-main-v1.json) · [후계 Q/G 공급](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-12-wire-facts-memssa-shared-qg-archive-supply-v1.json) |

[이전 실행 보류 기록](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-03-user-hold-runtime-code-only-v1.json)
