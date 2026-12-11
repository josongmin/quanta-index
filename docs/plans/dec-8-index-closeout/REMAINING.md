# Dec 8 closeout · 남은 작업

<a id="dec11-current-13-22"></a>
<a id="dec10-central-followup"></a><a id="중앙-후속-판정--12월-10일"></a><a id="중앙-합류-판정--12월-10일"></a><a id="12월-11일-중앙-인수"></a>

[기존 검증과 원본](EVIDENCE.md) · [S 별도 작업](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/CODE-REMAINING.md#dec10-main-and-proof)

**집중 유닛 회귀.** 기존 중앙 요청의 Structural·Matches·Prepared V2·Pack `lib` exact 8개를 컴파일 수리가 포함된 Q 후보에 재결속한다. 등록 입력 `1d16e1599`의 본문은 **NOT_RUN**이다. [유닛 회귀 근거](EVIDENCE.md#12월-11일--집중-유닛-회귀)

[R01 Source 발급·Btrfs·CAS 합류 순서](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md#r01-source-authority)에서 04/05와 Q 22/D01의 공급 조건 및 [기존 중앙 검증](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md#r01-central-verification)을 관리한다.

보호 게시의 남은 제품 코드는 [S SDK·Watch 설치 호출](#source-issuer)이다. 04·22의 [Q 봉인 V2](#r04-installation-plan)는 승인 입력을 받아 설치 수락을 판정한다. Pack은 03의 warm 판정 뒤 착수한다. [제품 호출부 판독](EVIDENCE.md#r01-published-component-readback) · [R18 중앙 인계](../../../../semantica-codegraph-v2/docs/plans/oct-26-master-closeout/tickets/MAIN-AI-SDK-CLOSEOUT-20261110.md#r18-central-runtime)

<a id="installation-approval"></a><a id="외부-입력검증"></a>

## 받아야 할 입력

| 담당 | 실제 입력 |
| --- | --- |
| **04 · 승인 설치 입력** | W2용 승인 Original writer·발급 UID·격리 mount namespace·Git 환경·실 Btrfs source/snapshot FD·이전 writer 차단. 서명 W3용 정본 P07 CURRENT와 유효 lease·동일 S/Q/G 및 signed Q/Linux SQL 이미지. [기존 Source 입력 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-product-authority-supply-v1.json) · [04 설치·Q SourceCut 공급 분담](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-04-installed-source-owner-handoff-v1.json) · [P07 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json) · [원 요청 슬롯의 누락 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-05-product-authority-supply-v1/04-installed-authority-lease-missing-readback-dec11-v1.json) |
| <a id="store-expiry"></a>**11·13 · Store 회수** | 초기·후속·RecordOnly Source intent는 S의 기존 Analysis reachability 버전을 무효화한다. 게시 pin 회수는 **BLOCKED**다. 같은 cut의 Source/Workspace·ACK·continuation·미해결 intent·RecordOnly 목록, 승인된 내구 만료, 모든 참조 writer의 fence가 필요하다. [R13 중앙 검증](../../../../semantica-codegraph-v2/docs/plans/dec-12-misc-c.md#r13-central-verification) · [만료·보유 목록 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-13-published-retention-membership-supply-v1.json) |

<a id="prepared-publication"></a>

## 보호 게시 · 04 → 11·13·16·22

<a id="source-issuer"></a>

**05·12 → 13·16 · S 제품 호출.** 보호 Fresh·Watch에서 승인 Original 발급자를 등록한다. 같은 Original의 signed writer·Btrfs 핸들·Prepared 스트림을 quanta-runtime의 설치 호출 경계에 전달해 첫 게시의 `submit_first_sealed_btrfs_v1`과 재시작의 `with_recorded_recovery_v1`을 실제로 호출한다. 같은 attempt의 Source CAS·HEAD 이후 `drive_installed_prepared_v1`을 호출하고, 인증된 `SealRequired` terminal을 FULL·Changed의 Required 정산에 넘긴다. 설치는 04의 승인 입력 대기로 **BLOCKED**다. [제품 호출과 담당](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md#r01-source-authority) · [04 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-04-installed-source-owner-handoff-v1.json)

**13 · 재시작 물리 검증.** Q 응답 대기 중 원 Btrfs 스냅숏의 identity 또는 읽기 전용 상태가 바뀌면 복구 cut 저장과 검증 FD 인계를 모두 거절해야 한다. 현행 Store에는 Q 판독 뒤 물리 재검증이 있다. 실제 설치 호출과 Linux 검증은 **NOT_RUN**이다. [현행 소스와 확인 범위](EVIDENCE.md#r02-recorded-btrfs-after-q)

**S 제품 입장 확인.** S 시작 옵션의 Source CAS 등록은 root·repository·UID를 받는다. 보호 Fresh·Watch에는 설치 관측의 실제 source/private 디렉터리 FD, 동결 Git 입력, 원 권위와 선택된 Q 설치 입력을 제공하는 오너 연결이 남아 있다. 설치 공급은 **BLOCKED**다. [S 시작 옵션](../../../../semantica-codegraph-v2/crates/quanta-cli-server/src/startup_options_v1.rs#L578) · [설치 관측 계약](../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/indexing_api/original_repository_scan_birth_v3/installed_observation_v1.rs#L40)

<a id="r04-installation-plan"></a><a id="release-operations"></a>

## R04 · 봉인 V2와 C-04의 첫 미완료 단계

| 담당 | 잔여 작업 |
| --- | --- |
| **04·22 · 봉인 V2 설치 수락** | 기존 설치 요청에서 승인 Original·이전 writer 배제와 같은 S/Q 설정, Prepared 스트림, peer witness, 원 custody 디렉터리 FD와 설치 레코드 SHA-256을 결속한다. 승인 실물 **BLOCKED**, 설치 본문 **NOT_RUN**. [Q 설치 입력](../../../crates/quanta-index-searchd-runtime/src/native_product/installed_prepared_v2.rs#L44) · [04 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-04-installed-source-owner-handoff-v1.json) |
| **04·31 · C-04 설치 발행** | 승인 controller가 V5 Required→V7 두 번째 RestoreForward의 선택 CAS·FD6를 독립 판독한 뒤, S가 영수증을 열기 전에 기존 `approve_selected_install`을 호출한다. P07 CURRENT 또는 승인 후계 lease·held signer 공급 **BLOCKED**. 설치 뒤 새 Q PID의 동일 BOOT·Source·History와 응답 유실 재정산을 확인한다. [C-04 caller 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-31-c04-v7-controller-caller-custody-v1.json) · [P07 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json) |
| **21 · 중앙 회귀** | 기존 Q 22 배치에서 런처의 봉인 설정·V1 조합 거절과 Q 직접 기동의 outbox 열기 전 거절을 확인한다. V1 부가 FD 거절, V2 보유 lease의 폐기와 재시도 응답 구분, 원 예약·네 FD 재검사와 S 종료 뒤 CAS 보유도 같은 배치에 있다. 기존 31 배치에서 영수증 발행·재개와 [C-04 원 배포 잠금](EVIDENCE.md#c04-original-deployment-lock) exact를 판정한다. 해당 변경 본문은 **NOT_RUN**이다. [봉인 런처](EVIDENCE.md#dec11-sealed-launcher) · [Q 직접 기동](EVIDENCE.md#sealed-q-direct-admission) · [S 대여 종료](EVIDENCE.md#prepared-v2-terminal-refusal) · [V1 기존 배치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-22-prepared-v1-reply-descriptor-refusal-main-supply-v1.json) · [V2 기존 배치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-22-sealed-prepared-v2-transport-pair-preflight-v1.json) · [31 기존 배치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-31-c04-retirement-receipt-authority-overlay-v1.json) |

봉인 설치의 `serve`에는 `--source-precommit-provider-fd`, `--source-precommit-install-scope`, `--sealed-source-peer-witness-fd`, `--sealed-source-custody-directory-fd`, `--sealed-source-custody-installation-sha256`을 함께 공급한다. 마지막 값은 설치 오너가 승인한 `installation-v2.json`의 원문 해시다. 두 스트림은 같은 실제 S PID를 peer로 관측해야 한다. Q의 mount namespace에서 S가 기록한 원 네 경로를 읽어 같은 inode를 재열 수 있어야 한다. [런처 인계](../../../tools/deployment/launcher.py) · [설치 레코드](../../../crates/quanta-index-contract/src/native_prepared_custody_v2.rs)

<a id="r02-open-acceptance"></a>

### R02 · 남은 수락

| 담당 | 첫 미실행 범위 |
| --- | --- |
| **21 · 보호 C1** | Q의 기존 Catalog·SDK·Runtime·Control 네 selector는 현행 소스에서 **NOT_RUN**이다. S signed Store는 기존 D01 인계의 정본 S/Q/G 실행 스냅샷과 feature profile 두 개가 필요해 **BLOCKED · 본문 0건**이다. 보호 정산 호출은 [S 제품 연결](#source-issuer), 승인 설치 ACK8은 [독립 ACK8](#independent-ack8)에서 추적한다. [기존 동결과 중앙 입장](EVIDENCE.md#r02-c1-published-source-seal) |
| **12·13 / 21 · Cold Watch** | 승인 V7·Q·SQL·poll, 보호 Store와 원 Source 오너를 기존 signed Java 두 PID 요청에 결속한다. **BLOCKED · 본문 0건**. [중앙 판정](EVIDENCE.md#r02-cold-watch-main) |

**01·13 · FD8 원 잠금 회귀.** Q 수신자는 Linux에서 상속한 FD의 원 배타 잠금을 확인한다. 이전 Q `ff43b6b0a`의 Linux arm64 표준 test profile에서 잘못된 FD8 거절은 **VERIFIED · 1/1/1 · exit 0**이다. 원 배타 잠금 판독을 포함한 현행 FD8·원 잠금 selector는 **NOT_RUN**이다. 승인 Original·P07이 필요한 설치 실행은 별도 수락이다. [현행 커밋과 중앙 입력](EVIDENCE.md#recovery-original-linux-flock)

<a id="prepared-contract"></a>

현행 hosted Q/G 해석·컴파일은 [S T10](../../../../semantica-codegraph-v2/docs/plans/nov-28-bugbash-structural-closeout/tickets/10-hardening-external-cargo.md#t16-current-hosted-pin)에 귀속한다.

<a id="구현연결"></a>

## 붙여야 할 제품 코드

| 담당 | 남은 연결 |
| --- | --- |
| <a id="protected-search"></a>**06·17 · 보호 검색** | Catalog가 BOOT의 내구 보호 결속으로 일반 Exact·Latest 발급과 기존 pin 사용을 거절한다. 공개 stateless Text 계열, Semantic의 두 경로와 QueryGraph도 이 입장을 사용한다. Native metadata와 Source·Projection owner 조회도 같은 보호 입장을 사용한다. 단일 Control 소켓에서 커널이 확인한 소유자 UID 또는 root는 설치 게시와 복구의 원 readback을 계속 사용할 수 있다. 공개 PublishedViewMetadata는 보유 중인 공개 view만 반환한다. Linux의 실제 비소유자 Control peer 회귀를 기존 06·17 보조 범위에 연결했다. root·SETUID/SETGID가 있는 호스트의 본문은 **NOT_RUN**이다. Q `995b2df33`은 첫 Published Source seal부터 BOOT 선택 전까지의 일반 읽기도 거절한다. S Source-only ranked·unpaged Text는 설치 Source의 repo·revision·exact view로 보호 ticket을 연다. 기존 06·17에서 보호 지정 전 일반 pin, 과거 Exact view의 재시작 뒤 일반 재오픈, 정상 보호 첫 페이지·cursor를 확인한다. 실제 봉인 V2 배포 호출과 04·05 Original 명부 공급은 **BLOCKED**이고 현행 본문은 **NOT_RUN**이다. [Catalog 입장](../../../crates/quanta-index-catalog/src/native/authority/lifetime.rs) · [이전 공개 composite 경로 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-17-i01-landed-exacts-v5/r08-01-public-composite-admission-readback-v2.json) · [후계 동결과 기존 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-17-i01-landed-exacts-v5/r08-01-landed-public-seal-and-s-consumer-readback-v3.json) · [공개 회귀](../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/code_search_frontdoor.rs) |
| <a id="independent-full"></a>**15 / D02 · 독립 FULL** | 중앙 Linux 단위 회귀 5개 **NOT_RUN**. published-only 정산 마지막 선택 재확인과 공용 FD import의 닫힌 슬롯 거절도 본문 **NOT_RUN**이다. 설치 최초 게시의 명부 공급은 **BLOCKED**다. S 최초 게시의 영수증·봉인 FD8 수신 경로가 연결됐다. 04/05의 승인 Original 스냅숏·Git 명부와 Q 22/D01의 동일 Pending 게시 전 SourceCut을 기존 설치 서명 영수증에 공급한다. 별도 P07도 같은 설치 후보에 결속한다. 설치 본문 **NOT_RUN**. 승인 입력이 갖춰지면 단일 leaf CAS, 공유·누락 Product 거절, 새 PID의 동일 terminal을 기존 중앙 실행에서 확인한다. [중앙 회귀](EVIDENCE.md#d02-central-linux) · [선택 재확인](EVIDENCE.md#d02-selection-post-sync-readback) · [상속 FD 입장](EVIDENCE.md#recovery-inherited-fd-admission) · [제품 호출부](EVIDENCE.md#installed-cutover-callers) · [04/05 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-04-installed-source-owner-handoff-v1.json) |

**06·17 · 구 봉인 Catalog 이행.** Q main은 게시·이행에서 독립 범위 fence를 보존한다. 기존 중앙 exact는 단계 stamp 실패, 재개방, seal·범위 동시 소실 뒤의 거절, Source를 유지한 일반 게시의 공개 성공을 확인한다. 본문은 **NOT_RUN**이다. 이전에 Source 게시 operation과 보호 증거를 함께 잃은 범위는 원본 명부나 백업이 필요하다. [현행 이행과 허용 조건](EVIDENCE.md#r08-sealed-source-view-retirement)

**06·15·17 · 보호 Native 가져오기.** Q main은 BOOT 전 가져오기 커밋에 보호 범위 fence를 함께 기록한다. 기존 Catalog 회귀의 일반 Exact·metadata 거절과 정상 Exact 성공은 **NOT_RUN**이다. [가져오기 커밋과 중앙 입력](EVIDENCE.md#r08-sealed-source-view-retirement)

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

**P02 Small Off.** 재시작·최종 drain 타입 수리 `aa9202d72`에 기존 Rust exact 2건을 재결속했다. 종단은 **NOT_RUN**이다. 승인 Linux XFS writer·quota·lease 부재로 Small seed 42·Layered V2·Off 입장은 **BLOCKED**, 실행은 0건이다. 입장 뒤 교체 직후와 재시작 후의 v3 독립 FULL 증거와 단계 시간을 확인한다. [P02 수용 범위](../nov-24-native-enhancement/tickets/P02-layered-delta-cost.md#12월-11일--첫-q-단독-layered-v2-off) · [중앙 후계 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC11-P02-small42-layered-off-main-successor-v2.json) · [writer 입장 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-P02-small42-layered-off-main-successor-v2/runtime-admission.json)

| 담당 | 첫 미실행 범위 |
| --- | --- |
| <a id="independent-ack8"></a>**01·13 / D01 · 승인 설치** | 승인 P07 CURRENT·유효 lease와 current/previous 서명 예약을 기존 Signed Linux 입력에 결속한다. 외래 요청·원 부모 불일치가 rename 전에 거절되고, rename 뒤 terminal 유실 시 같은 journal·witness로 재개하는지 판정한다. 설치 **BLOCKED**, 설치 본문 **NOT_RUN**. [입력과 실행 근거](EVIDENCE.md#d01-current-verification) |
| <a id="java-validation"></a>**02·14 Java 수락** | 첫 미실행 단계는 02의 수리 동결 Bank map이다. 보관 Q overlay·G와 S tree `bbcc31a5daf2`를 결속한다. 중앙에서 map 1/1·exit 0 뒤 같은 동결의 pending-header를 판정하고, header도 1/1·exit 0이면 14 paid owner 원 10개를 입장시킨다. [입력·기존 실패·요청 ID](EVIDENCE.md#java-structural) · [S 중앙 계획](../../../../semantica-codegraph-v2/docs/bugbash/dec-4-07-java-relations-final/validation.md#r11-central-plan) |
| **05·06·17 Source·검색** | Source Wire·SDK/Linux, 06 Q/S scope·cursor와 선택 rank lookup의 메모리 미확보, 17 Matches v5의 등록 45개를 확인한다. [Source·검색 입력](EVIDENCE.md#source-search-exacts) · [ranked 후계와 기존 요청](EVIDENCE.md#r18-ranked-continuations) · [R08 Matches·cursor 기존 요청 결속](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-17-i01-landed-exacts-v5/r08-sdk-and-warm-cursor-source-rebind.json) |
| <a id="pack-validation"></a>**03 Pack · R07** | 기존 Storage·공개 포트 2건은 `70db439ca`에서 **2/2 · exit 0**이다. [동결 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/r07-r09-focused-existing-exacts-70db439ca/r07-storage.terminal.json) 다음은 보호 세션을 사용하는 기존 matrix의 4,096파일·128행 pack이다. matrix는 4,096·4,097·8,194·16,388파일 입력과 기존 selector를 사용한다. 게시 중 pin과 W0 warm은 기존 물리·공개 선행 조건 이후에 이어간다. W1은 기존 gate에서 하나의 후계 ARM64 ELF로 정확성·물리 open·warm을 모두 결속한다. 현행 본문은 **NOT_RUN**이다. [03 → 22 착수 조건](#pack-cutover) · [현행 중앙 입력](EVIDENCE.md#pack-r07-current) |
| <a id="semantic-validation"></a>**07 Semantic·4K** | **실행만 남음.** UDS·Auto 2건은 공용 Harness 수정 `aa9202d72` 이후의 중앙 입력에서 실행한다. W1 vendor 3건·multipart 4건도 판정한다. 동일 소스·resolver의 ANN4K → macOS Product4K Off v7도 미실행이다. Linux release 4K는 승인 ELF·stock SQLite/XFS quota·writer preflight를 받아 trace Off, 첫 재시작 필터 40/200/600/0행, overlay close, 두 번째 재시작과 세 ELF 해시를 확인한다. 실제 reclaim·reopen·fallback 0은 [Root/F](../nov-20-native-cutover-closeout/tickets/07-product-qualification.md#ann과-hybrid), 선택 BOOT·서명 P07/P11은 [31 설치](#release-operations)가 담당한다. [완료 근거와 실행 입력](EVIDENCE.md#semantic-exacts) |
| <a id="structural-validation"></a>**18 Structural** | 원 v6 후속 실행은 28/29 **FAILED**다. 현행 lock에서 당시 실패한 cold scope-cache selector 1개를 먼저 확인한다. 통과하면 기존 후속 32개를 실행한다. [Structural 입력과 실패 selector](EVIDENCE.md#structural-evidence) · [07·17·18 입력 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-CENTRAL-product-consumer-and-gate-input-readback.json) |
| **13·16 Source 재개** | signed 스키마 이관과 원 매니페스트 누락·손상 시 게시 콜백 거절을 검증한다. [Source 재개](EVIDENCE.md#source-manifest-reopen) |
| **11·22 Source CAS FD** | v5 두 exact에 승인 Linux와 no-default QBC class `quanta-sdk-session-backend-owner.no-default.0ffaedf60540` 등록이 필요하다. Owner GC·재시작 회귀는 그 뒤 독립 판정한다. FD 인계 양성은 Owner·Publisher·SDK 세 UID의 실제 FULL → V4 issued DELTA A → DELTA B fixture로 확인한다. [기존 exact와 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-22-s-retained-source-cas-reclaim-fd-main-supply-v1.json) |
| **22 Runtime·retained BOOT** | 기존 두 exact는 main에 있고 본문은 **NOT_RUN**이다. 중앙 일괄에서 소켓 bind 전 loose 포맷 불일치 거절과 손상된 retained marker의 선택 보존을 각각 확인한다. [기존 selector 결속](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-22-q-session-hardening-main-batch-input-v1/current-main-runtime-boot-source-binding.json) |
| <a id="integration-validation"></a>**21 일반 V9 Store** | 과거 `E0308`은 S `c9f99e37451`에 수리됐다. depth 1/1은 이전 동결 결과다. 기존 QBC 프로필의 현행 rename/base·snapshot 4개와 retained-origin 1개는 **NOT_RUN**이다. 두 요청에 겹치는 rename/base 두 selector는 한 번만 판정한다. [원 실패·현행 선택자](EVIDENCE.md#integration-exacts) |
| **12·21 서명 Watch·V9** | 같은 S/Q/G의 P07 CURRENT, 실제 Q·SQL 이미지/lock, 활성 lease가 필요하다. 서명 Watch와 4,097단계 Source·Product의 별도 PID 재개는 **BLOCKED**·본문 0건이다. [서명 입장](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-12-v9-signed-depth-4097-existing-sdk-exact-v1.json) · [보호 설치 시나리오](#prepared-publication) |
| **12 Wire·Facts** | 이전 영수증은 해당 동결에 귀속한다. 현행 같은 Q/G 보관본의 두 exact는 **NOT_RUN**이다. [원 요청과 동결](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-12-wire-facts-existing-paid-source-exacts-main-v1.json) · [후계 Q/G 공급](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-12-wire-facts-memssa-shared-qg-archive-supply-v1.json) |

[이전 실행 보류 기록](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-03-user-hold-runtime-code-only-v1.json)
