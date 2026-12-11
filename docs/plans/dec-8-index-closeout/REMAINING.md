# Dec 8 closeout · 남은 작업

<a id="dec11-current-13-22"></a>
<a id="dec10-central-followup"></a><a id="중앙-후속-판정--12월-10일"></a><a id="중앙-합류-판정--12월-10일"></a><a id="12월-11일-중앙-인수"></a>

[기존 검증과 원본](EVIDENCE.md) · [S 별도 작업](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/CODE-REMAINING.md#dec10-main-and-proof)

**집중 유닛 회귀.** 기존 중앙 요청에서 컴파일 수리를 포함한 Q `c5b832b5a`의 Structural·Matches·Prepared V2·Pack `lib` exact 8개를 판정한다. 중앙에 후계 입력을 전달했다. 본문은 **NOT_RUN · 0/0/0**이다. [유닛 회귀 근거](EVIDENCE.md#12월-11일--집중-유닛-회귀)

[R01 Source 발급·Btrfs·CAS 합류 순서](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md#r01-source-authority)에서 04/05와 Q 22/D01의 공급 조건 및 [기존 중앙 검증](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md#r01-central-verification)을 관리한다.

남은 제품 코드는 [S SDK·Watch 설치 호출](#source-issuer)과 [Q 설치 보호 읽기 권위](#protected-search)다. 04·22의 [Q 봉인 V2](#r04-installation-plan)는 승인 입력을 받아 설치 수락을 판정한다. Pack은 03의 warm 판정 뒤 착수한다. [제품 호출부 판독](EVIDENCE.md#r01-published-component-readback) · [R18 중앙 인계](../../../../semantica-codegraph-v2/docs/plans/oct-26-master-closeout/tickets/MAIN-AI-SDK-CLOSEOUT-20261110.md#r18-central-runtime)

<a id="installation-approval"></a><a id="외부-입력검증"></a>

## 받아야 할 입력

| 담당 | 실제 입력 |
| --- | --- |
| **04 · 승인 설치 입력** | W2용 승인 Original writer·발급 UID·격리 mount namespace·Git 환경·실 Btrfs source/snapshot FD·이전 writer 차단. 서명 W3용 정본 P07 CURRENT와 유효 lease·동일 S/Q/G 및 signed Q/Linux SQL 이미지. [기존 Source 입력 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-product-authority-supply-v1.json) · [04 설치·Q SourceCut 공급 분담](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-04-installed-source-owner-handoff-v1.json) · [P07 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json) · [원 요청 슬롯의 누락 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-05-product-authority-supply-v1/04-installed-authority-lease-missing-readback-dec11-v1.json) |
| <a id="store-expiry"></a>**11·13 · Store 회수** | 초기·후속·RecordOnly Source intent는 S의 기존 Analysis reachability 버전을 무효화한다. 게시 pin 회수는 **BLOCKED**다. 같은 cut의 Source/Workspace·ACK·continuation·미해결 intent·RecordOnly 목록, 승인된 내구 만료, 모든 참조 writer의 fence가 필요하다. [R13 중앙 검증](../../../../semantica-codegraph-v2/docs/plans/dec-12-misc-c.md#r13-central-verification) · [만료·보유 목록 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-13-published-retention-membership-supply-v1.json) |

<a id="prepared-publication"></a>

## 보호 게시 · 04 → 11·13·16·22

<a id="source-issuer"></a>

**05·12 · 설치 Source 발급 BLOCKED.** 04는 이전 writer를 배제한 Original writer lease, 실제 Btrfs Source·private-storage FD와 격리된 Git 권위를 공급한다. 발급 프로세스는 private-storage FD의 소유 UID이며 Source 작업공간과 UID가 달라야 한다. 04 설치 증거는 같은 mount·user namespace에서 그 발급 주체가 Source에 대한 Btrfs 생성 ioctl의 소유자·권한 검사를 통과함을 보여야 한다. Q 22·D01은 같은 Q peer의 operation·Pending attempt·fence, 불변 요청과 predecessor에 결속된 게시 전 SourceCut을 인증한다. 승인과 일정은 두 슬롯에서 모두 미회신이다. 05·12는 두 입력으로 보호 Fresh·Watch에서 원 캡처의 명부를 Source CAS 전에 결속하고, 첫 Submit·재시작·원 terminal을 13·16의 기존 경로에 연결한다. [공급 슬롯과 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-04-q-source-supply-eta-v1.json) · [현행 main과 중앙 검증 인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-05-product-authority-supply-v1/05-fresh-watch-existing-requests-dec12-v1.json) · [S 제품 호출 순서](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md#r01-source-authority) · [Linux Btrfs 생성 권한](https://github.com/torvalds/linux/blob/v6.8/fs/btrfs/ioctl.c#L1198-L1228) · [Linux UID·권한 검사](https://github.com/torvalds/linux/blob/v6.8/fs/inode.c#L2220-L2245)

**05 테스트 검증.** 중앙 Linux 격리 저장소의 실제 Btrfs와 테스트 Q로 Fresh·Watch의 같은 operation·attempt 게시 성공과 다른 attempt의 Source CAS 전 거절을 각각 확인한다. 거절에서는 Source Current·Workspace HEAD·공개 Q view가 유지되어야 한다. 04 운영 승인과 P07 없이 테스트 환경을 준비할 수 있다. 현재 기존 제품 진입의 설치 발급자 호출은 미연결이며, 실제 Btrfs 캡처 구성요소와 제품 경로 실행은 **NOT_RUN**이다. [격리 fixture와 중앙 검증 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC12-05-isolated-btrfs-fresh-watch-test-v1.json)

<a id="r04-installation-plan"></a><a id="release-operations"></a>

## R04 · 봉인 V2와 C-04의 첫 미완료 단계

| 담당 | 잔여 작업 |
| --- | --- |
| **04·22 · 봉인 V2 설치 수락** | 기존 설치 요청에서 승인 Original·이전 writer 배제와 같은 S/Q 설정, Prepared 스트림, peer witness, 원 custody 디렉터리 FD와 설치 레코드 SHA-256을 결속한다. 승인 실물 **BLOCKED**, 설치 본문 **NOT_RUN**. [Q 설치 입력](../../../crates/quanta-index-searchd-runtime/src/native_product/installed_prepared_v2.rs#L44) · [04 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-04-installed-source-owner-handoff-v1.json) |
| **04·31 · C-04 설치 발행** | 승인 controller가 V5 Required→V7 두 번째 RestoreForward의 선택 CAS·FD6를 독립 판독한 뒤, S가 영수증을 열기 전에 기존 `approve_selected_install`을 호출한다. P07 CURRENT 또는 승인 후계 lease·held signer 공급 **BLOCKED**. 설치 뒤 새 Q PID의 동일 BOOT·Source·History와 응답 유실 재정산을 확인한다. [C-04 caller 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-31-c04-v7-controller-caller-custody-v1.json) · [P07 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json) |
| **21 · 중앙 회귀** | 기존 Q 22 배치에서 런처의 봉인 설정·V1 조합 거절, V2 보조 FD 정리 실패 뒤 원 Prepared EOF, Q 직접 기동의 outbox 열기 전 거절을 확인한다. V1 부가 FD 거절, V2 보유 lease의 폐기와 재시도 응답 구분, S 종료 뒤 원 예약·네 FD 재검사, CAS 전 원 custody 레코드 교체 거절도 같은 배치에서 판정한다. 기존 31 배치에서 영수증 발행·재개, [C-04 원 배포 잠금과 선택 ELF의 FIFO 거절](EVIDENCE.md#c04-original-deployment-lock) exact를 판정한다. 해당 변경 본문은 **NOT_RUN**이다. [봉인 런처](EVIDENCE.md#dec11-sealed-launcher) · [Q 직접 기동](EVIDENCE.md#sealed-q-direct-admission) · [S 대여 종료](EVIDENCE.md#prepared-v2-terminal-refusal) · [V1 기존 배치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-22-prepared-v1-reply-descriptor-refusal-main-supply-v1.json) · [V2 기존 배치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-22-sealed-prepared-v2-transport-pair-preflight-v1.json) · [31 기존 배치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-31-c04-retirement-receipt-authority-overlay-v1.json) |

봉인 설치의 `serve`에는 `--source-precommit-provider-fd`, `--source-precommit-install-scope`, `--sealed-source-peer-witness-fd`, `--sealed-source-custody-directory-fd`, `--sealed-source-custody-installation-sha256`을 함께 공급한다. 마지막 값은 설치 오너가 승인한 `installation-v2.json`의 원문 해시다. 두 스트림은 같은 실제 S PID를 peer로 관측해야 한다. Q의 mount namespace에서 S가 기록한 원 네 경로를 읽어 같은 inode를 재열 수 있어야 한다. [런처 인계](../../../tools/deployment/launcher.py) · [설치 레코드](../../../crates/quanta-index-contract/src/native_prepared_custody_v2.rs)

<a id="r02-open-acceptance"></a>

13은 [Source CAS 직전 signed Store·Q Pending 재확인](EVIDENCE.md#r02-installed-stage-peer)을 S main에 합쳤다. 남은 구현은 04의 승인된 writer lease와 05·12의 실제 Source 발급을 받은 SDK·Watch에서 최초 Stage를 만들고, 같은 attempt를 Source CAS·Workspace HEAD·16 Prepared·Q terminal·FULL/Changed ACK8까지 전달하는 제품 호출이다. 보호 C1·Cold Watch는 기존 중앙 검증을 사용한다. S 보호 재개 exact 세 개는 기존 13번 배치에 묶여 있으며, 배치 재개 전까지 **NOT_RUN**이다. [현재 전담 채팅과 기존 실행 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-13-runtime-batch-hold-v1/dec12-r02-owner-routing-existing-source-exacts.json) [C1 terminal](EVIDENCE.md#r02-c1-published-source-seal) · [보호 Resume](EVIDENCE.md#r02-protected-resume-attempt) · [Cold Watch](EVIDENCE.md#r02-cold-watch-main)

**01·13 · FD8 원 잠금 회귀.** Q 수신자는 Linux에서 상속한 FD의 원 배타 잠금을 확인한다. 이전 Q `ff43b6b0a`의 Linux arm64 표준 test profile에서 잘못된 FD8 거절은 **VERIFIED · 1/1/1 · exit 0**이다. 원 배타 잠금 판독을 포함한 현행 FD8·원 잠금 selector는 **NOT_RUN**이다. 승인 Original·P07이 필요한 설치 실행은 별도 수락이다. [현행 커밋과 중앙 입력](EVIDENCE.md#recovery-original-linux-flock)

<a id="prepared-contract"></a>

현행 hosted Q/G 해석·컴파일은 [S T10](../../../../semantica-codegraph-v2/docs/plans/nov-28-bugbash-structural-closeout/tickets/10-hardening-external-cargo.md#t16-current-hosted-pin)에 귀속한다.

<a id="구현연결"></a>

## 붙여야 할 제품 코드

| 담당 | 남은 연결 |
| --- | --- |
| <a id="protected-search"></a>**R08-01 · 설치 보호 Text** | 04·05는 S 설치 Fresh에서 서명된 스캔 허가를 연결하고, 같은 workspace·repo·revision·SourceCut에 Original 관측 명부와 승인 query peer를 결속해 공급한다. 06·17은 Q 설치 custody의 `authorize_protected_text_v2`에서 승인 peer와 원 명부 digest를 독립적으로 확인한다. 승인된 S/Q 설치에서 보호 Matches·ranked·단발 Text의 성공과 누락·stale·외래 grant 거절을 확인한다. 단발 경로 응답은 승인 repo와 다른 행을 소비자에게 전달하지 않고 세션을 해제해야 한다. **설치 BLOCKED.** [S Fresh 진입](../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/indexing_api/index_repository_stages_v4/scan_v4.rs#L87) · [Q 승인 메서드](../../../crates/quanta-index-searchd-runtime/src/native_product/precommit_inherited.rs#L160) · [04·05 기존 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-04-installed-source-owner-handoff-v1.json) |
| **15 / D02 · 독립 FULL** | 04/05의 승인 Original과 Q 22/D01의 동일 Pending 공급이 **BLOCKED**다. [공급 조건과 중앙 수락](#independent-full) |

<a id="independent-full"></a>

### R06 · D02의 남은 수락 조건

- **설치 입력 `BLOCKED`.** 04 Root·F/05의 승인 Original writer lease·Btrfs snapshot FD·Git reader와 Q 22/D01이 동일 peer의 원 Pending에서 인증한 게시 전 SourceCut이 필요하다. 두 입력의 기존 공급 슬롯에는 승인 근거와 확정 일정이 없다. P07의 유효한 `CURRENT`와 활성 lease는 별도 기존 요청으로 확보한다. [04/05·Q 입력 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-04-installed-source-owner-handoff-v1.json) · [오너별 공급 슬롯](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-04-q-source-supply-eta-v1.json) · [P07 입력 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json)
- **중앙 회귀 `NOT_RUN`.** 기존 D02 Linux 요청에서 단일 `SourceRecordOwner.bytes` 허용과 같은 digest의 다른 보호 역할 거절을 확인한다. Product 결손, published-only 정산 마지막 선택 파일 교체, 닫힌 상속 FD 거절을 현행 후보에 결속한다. S 발행 회귀에서는 외래 Pending 거절과 원 영수증을 보존한 명부 복원을 확인한다. [기존 D02 증거와 요청](EVIDENCE.md#d02-central-linux) · [마지막 선택 재확인](EVIDENCE.md#d02-selection-post-sync-readback) · [상속 FD 입장](EVIDENCE.md#recovery-inherited-fd-admission)
- **설치 수락 `NOT_RUN`.** 실제 `recover-native`의 단일 leaf 교체와 공유 역할·누락 Product 거절을 확인한다. 게시 중단 뒤 새 PID가 같은 terminal·History를 읽고 같은 Source cut의 SDK 검색을 회복해야 한다. [설치 호출과 근거](EVIDENCE.md#installed-cutover-callers)
- **scrub·물리 회수 `NOT_RUN`.** 서명 설치의 주기 scrub과 재시작 뒤 진행을 확인한다. 고정 config로 `inspect-native-source-scrub`의 한 cycle을 `roster.next_after` 끝까지 읽어 `roster.total`과 완료·미검사 범위를 대조한다. `roster_work_limited`가 참이면 전체 검사 수락을 보류한다. 마지막 pin 해제는 다른 활성 pin을 보호하며 재시작 없이 60초 안에 reclaimable debt 0을 충족해야 한다. [scrub 검사 진입점](../../../crates/quanta-index-searchd/src/cli/command.rs#L305) · [기존 07.9 수락](../nov-20-native-cutover-closeout/tickets/07-product-qualification.md#원-e07과-비교)

**06·17 · 공개 범위와 Matches.** 동결 Q `ac6cfb73a`의 exact-path Contract는 다른 경로의 응답·커서를 거절하고 일치하는 경로를 허용하는 회귀 **1/1 · exit 0 `VERIFIED`**다. 미식별 Source 거절, 후계 응답·SDK 회귀와 승인 S/Q/G의 인증 Source 선택·고정 뷰 커서·S Ranked·파일 Release는 **NOT_RUN**이다. [I01 Contract 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC12-17-i01-exact-path-response-contract-v1.json) · [Q02 중앙 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/q02-protected-lexical-exact-path-5a122fb5f-source-intake.json)

**06·15·17 · 보호 읽기·이행 수락.** v5 기존 45개 본문 및 기존 보호 UDS·Catalog 회귀는 **NOT_RUN**이다. 일반 Exact·Latest와 stateless 요청, 기존 pin·과거 view와 재시작, BOOT 선택 교체 중 보호 Open을 확인한다. Catalog 이행·가져오기는 stamp 실패, 회수 이후 보호, 손상 거절과 유효한 공개 view를 확인한다. 비소유자 Control peer는 Linux root·SETUID/SETGID·setpriv 환경이 필요하다. 구 형식에서 Source 게시 이력과 보호 증거를 모두 잃은 입력은 원본 명부나 백업이 필요하다. [중앙 근거](EVIDENCE.md#r08-sealed-source-view-retirement) · [기존 v5 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-17-i01-landed-exacts-v5.json)

<a id="p11-release-verification"></a>

**31 · P11 출하 `BLOCKED`.** P09 선행 결과, 승인 Linux P10 ELF와 현재 manifest를 공급한다. 같은 S/Q/G·Cargo lock·등록 QBC lane에서 caller/kernel 2건을 실행한 뒤, 같은 ELF의 승인 대상에서 v2 actor·독립 관측자·등록 Ed25519 키로 deploy → activation → rollback을 검증한다. P10과 P11 네 등록은 `staged`이며 Q 로컬 등록 경로의 현재 manifest는 0/5다. [운영 입력](../../operator/p11-operational-proof.md#registered-inputs) · [DEC8-31 등록](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-31-w1-release-registration-v1.json) · [DEC9-31 배치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-31-landed-main-batch-input-v1.json)

<a id="release-guard-verification"></a>

**04/06/31 · R15 cargow 회귀 `NOT_RUN` · `USER_HOLD`.** Q `c7fd97e3d`는 Darwin v1 설정의 immutable flag 해제 직후 복구 기록을 다시 검사한다. 기록이 달라졌으면 보유한 설정 FD에 flag를 복원하고 삭제를 중지한다. 기존 강제 종료 selector의 변경 전후 경계 2건을 같은 수집 요청에 결속했다. 기존 macOS·Linux 수집 회귀와 활성 reader 회귀도 보류 중이다. [Darwin 동결](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-31-w1-ci-collection-custody-v1/r15-darwin-store-post-flag-intent-source-intake-c7fd97e3d.json) · [소스와 회귀](EVIDENCE.md#r15-cargow-artifact-custody)

**04/31 · 출하 witness의 daemon 선택 회귀 `NOT_RUN` · `USER_HOLD`.** Q `94f7a0818`의 명시 pin·입력 누락·자동 pin 거절과 목록 수집 대조는 기존 수집 요청의 Python 4건이다. 직접 진입점의 Rust 선택 1건은 기존 출하 요청에 결속했다. 실제 승인 daemon 해시 대조는 출하 수락에 남아 있다. [두 기존 요청의 공용 동결](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-31-w1-ci-collection-custody-v1/r15-explicit-daemon-witness-input-source-intake-94f7a0818.json) · [소스와 회귀](EVIDENCE.md#r15-cargow-artifact-custody)

**04/06/31 · 공용 guard 관측 실패 회귀 `NOT_RUN` · `USER_HOLD`.** Q `2695a0b8a`는 부모 연결이 열린 상태에서 자식 종료 알림 파이프 EOF를 주입한다. 별도 프로세스 그룹과 세션 정산이 확인될 때까지 증거·호스트 잠금을 보유하는지 기존 세 분기와 함께 판정한다. 총 4건은 기존 퇴역 정산 요청에 결속했다. [동결 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-31-w1-tantivy-batch-custody-v1/r15-child-notification-eof-source-intake-2695a0b8a.json) · [소스와 회귀](EVIDENCE.md#release-guard-custody)

**04/06/31 · guard 회귀 `NOT_RUN`.** 실행 보류가 해제되면 기존 검증 요청에서 frozen list·중첩 Cargo의 owner 강제 종료와 P11 발급자 강제 종료를 확인한다. 정산 동안 경쟁자가 진입하지 못하고, 정산 뒤 잠금을 다시 잡으며, 미완료 퇴역 manifest나 이전 P11 성공이 발행되지 않아야 한다. 관측 실패 주입은 복구 뒤 실제 정산까지 잠금 유지를 확인한다. 04.4의 승인 Linux 퇴역 본문 128개는 별도 수용 조건이다. [회귀와 소스 근거](EVIDENCE.md#release-guard-custody) · [퇴역 수용](../nov-20-native-cutover-closeout/tickets/06-tantivy-retirement.md#검증) · [기존 P11 오너 인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-31-c04-p11-existing-owner-handoff-v1.json)

<a id="p11-held-actor-index-fixtures"></a>**31 · P11 공급자 변경·서명 중단 회귀 `NOT_RUN` · `USER_HOLD`.** Q `6fcfbb76c` 동결은 pending 정산 5건, 공급자 교체 5건, 서명 게시 중단 2건을 포함한다. 기존 `DEC8-31-w1-release-registration-v1`과 `DEC9-31-landed-main-batch-input-v1`의 중복 입력은 중앙에서 합친다. [동결 입력과 12개 selector](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-31-w1-release-registration-v1/r15-p11-durable-terminal-before-signature-source-intake-6fcfbb76c.json) · [공급자 변경 회귀](EVIDENCE.md#p11-live-supplier-custody)

**31 · Paired R5 terminal 회귀 `NOT_RUN` · `USER_HOLD`.** Q `426c510d0`의 terminal 링크 중 G 교체와 동일 바이트 외래 서명 교체를 기존 Paired R5 발급 pytest 1개에 결속했다. 두 분기를 같은 본문에서 판정한다. 실제 서명된 Paired R5 발급은 기존 출하 수락에 남아 있다. [동결 입력과 selector](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-31-w1-release-registration-v1/r15-paired-r5-terminal-signature-source-intake-426c510d0.json) · [소스와 회귀](EVIDENCE.md#p11-live-supplier-custody)

**31 · 집계 발급·복구 회귀 `NOT_RUN` · `USER_HOLD`.** Q `b52f29671`은 alias 교체 전에 복구 파일을 준비한다. 발행 후 공간 할당이 거절돼도 이전 본문을 복구하는 회귀 4건과 동일 바이트 외래 임시 파일·alias 보존 4건은 기존 출하 요청에 결속했다. [동결 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-31-w1-release-registration-v1/r15-p11-aggregate-prepared-rollback-source-intake-b52f29671.json) · [소스와 회귀](EVIDENCE.md#release-guard-custody)

**06/31 · 퇴역 roster·판정 후계 `NOT_RUN` · `USER_HOLD`.** Q `a671efee9`의 최종 판정 직전 이벤트 교체 1건과 선행 Q `c25bc53b2`의 조회 입력·checkout 교체 5건을 기존 `DEC8-31-w1-tantivy-batch-custody-v1`에 결속했다. 승인 Linux 퇴역 본문은 04.4에서 판정한다. [여섯 회귀 동결](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-31-w1-tantivy-batch-custody-v1/r15-retirement-last-read-source-intake-a671efee9.json) · [소스와 회귀](EVIDENCE.md#release-guard-custody)

**31 · 저장된 P11 terminal 재발급 회귀 `NOT_RUN` · `USER_HOLD`.** 기존 발급 요청은 기본 CLI의 archive·current alias 결속과 외래 schema 거절을 포함한다. Q `6fcfbb76c`에서 서명 게시 전 중단 시 성공 재발급을 거절하고, 서명 게시 후 중단 시 같은 run의 terminal을 재발급하는 두 경우를 동결에 추가했다. [공용 동결](#p11-held-actor-index-fixtures) · [회귀 근거](EVIDENCE.md#p11-default-schema-retry)

**31 · 중단된 P11 시도 정산.** Q `ec7564d88`에서 추가한 actor 기동 직전·terminal 발급 직전 pending alias·인덱스 교체 4건과 정상 대조 1건은 `6fcfbb76c` 공용 동결에 포함됐다. 원 실행의 완성된 서명 terminal 재발급과 새 회귀는 **NOT_RUN · USER_HOLD**다. Post 전 중단의 성공 정산은 **BLOCKED**다. 기존 E06/E08·P11 오너가 원 run/request와 실제 target commit을 결속한 독립 기록, post 확인까지의 선택·writer fence 연속성을 공급해야 한다. [공용 동결](#p11-held-actor-index-fixtures) · [기존 오너 인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-31-c04-p11-existing-owner-handoff-v1.json)

<a id="pack-cutover"></a>

## 제품 코드 착수 조건 · 03 → 22 Pack

1. **03 W0 공개 matrix.** 기존 `DEC10-03-w0-query-matrix-cursor-input-v2`의 4,096파일·128행 pack은 동결 `3df63dc0c`에서 metadata observer의 `unused-results` 컴파일 오류가 났고 본문은 0건이다. main `2f05f7768`은 각 응답의 view를 예정된 exact view와 대조한다. 중앙이 이 수리와 `0e0f3ab26`의 BM25 페이지·Native Source 대조를 포함한 `2f05f7768` 동결로 같은 selector를 입장시켰다. 컴파일 중이며 후계 본문은 **NOT_RUN**이다. main `5cd983156`·`593fb044a`의 exact Catalog View pin 오라클은 다음 동결 범위다. 후계는 보호 세션 Open·갱신 동안 정확한 view에 pin 1개를 유지하고, 해제 뒤 기준 수로 복귀하며, 모든 ranked 페이지가 같은 ViewRef를 반환하는지 확인한다. 중앙은 진행 중인 동결의 종단을 먼저 인수한다. 기존 4,097·8,194·16,388과 게시 중 pin·W0 warm은 각 선행 조건에 따라 이어간다. [현행 수리와 기존 실패](EVIDENCE.md#pack-r07-current) · [후계 고정 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-03-w0-query-matrix-cursor-input-v2/r07-w0-matrix-exact-view-pin-lifetime-593fb044a.json)
2. **03 W0 Storage 취소.** `c5b832b5a`가 loose visitor 종료 직후 요청을 다시 확인하고 취소된 요청의 열린 pack FD를 반환한다. 보강된 기존 Storage 공개 포트 exact 1건은 **NOT_RUN**이다. [수리와 중앙 입력](EVIDENCE.md#pack-r07-current)
3. **03 W1 게이트.** 중앙에서 기존 `DEC8-03-gate`의 후계 회귀 계획과 판정 입력을 `ecb101c6` 소스에 결속한다. Source·tree·lock·ARM64 ELF를 고정하고 동일 ELF·View·SourceCut에서 Storage·보호 회귀와 공개 path·document 정확성 → 물리 open census → warm ABBA 순으로 판정한다. 후계 실행은 **NOT_RUN / USER_HOLD**다. [후계 소스와 판정 입력](EVIDENCE.md#pack-w1-successor)
4. **22 위치 세대와 회수.** W1에서 정확성·물리 open과 p95 짝비 ≤0.80 및 A/A 변동 밖 개선이 모두 **VERIFIED**가 되어야 착수한다. 위치 세대 pin·영속 쓰기·게시 CAS를 연결하고, 마지막 reader pin 반환 뒤 회수와 새 PID에서의 재시작을 확인한다. 공유 Catalog·selection 합류는 13 → 15 → 22 순서다. Pack 단독은 현행 Q SourceCut·operation·ACK를 유지하고 15의 독립 FULL로 판독한다. C1 동시 후보에는 13·21 수용 근거도 필요하다. [15 입력](EVIDENCE.md#installed-cutover-callers)

<a id="central-validation"></a>

## 중앙 검증 · 기존 요청

기존 요청은 중앙 큐에서 이어간다. [실행 인계 원본](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/handoff-01a26233.json) · [구 요청의 후계·동결 실행·W0 소스 복구 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-CENTRAL-resume-and-retired-input-readback.json)

**P02 Small Off.** 동결 Q `34871d2fd`의 Rust exact **2/2**, Q `d18b2fecb`의 DELTA 계측 구간 Python exact **6/6**, Q `85d318601`의 독립 FULL Source 지문 Python exact **6/6**은 각각 **VERIFIED · exit 0**이다. 승인 Linux XFS writer·verifier·quota·lease가 공급되면 Small seed 42·Layered V2·Off 한 회차에서 교체 직후와 재시작 후의 독립 FULL 결과·순위·BM25 점수 비트와 단계 시간을 판정한다. 벤치 **BLOCKED · 0건**. [Rust 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-P02-small42-layered-off-main-successor-v2.json) · [계측 구간 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC12-P02-native-timing-boundaries-v1.json) · [FULL 지문 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC12-P02-native-full-source-parity-v1.json) · [P02 수락](../nov-24-native-enhancement/tickets/P02-layered-delta-cost.md#12월-11일--첫-q-단독-layered-v2-off)

**P02 검증 출처 · P2 수리.** Q `b9ed1d604`의 중앙 Python 회귀는 **VERIFIED · 8/8 · exit 0**이다. 판정 소스 13개의 해시와 제품 검증 중 프로필·증거 판독·타임라인·유한 수 검증 파일 변경을 거절하는 네 분기를 확인했다. 이후 main에서는 공용 `evidence.py`와 `producer_execution.py`가 바뀌었다. 8/8은 동결 입력에 귀속하며, 실제 Small Off 입장에서는 선택한 후보의 공용 모듈까지 다시 결속한다. [후계 중앙 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC12-P02-native-validation-provenance-v1/b9ed1d604-central-fixture/terminal.json) · [이전 중앙 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC12-P02-native-validation-provenance-v1.json)

**P02 독립 FULL 계측 후계.** Q `f7fe107b4`의 Python 회귀는 **VERIFIED · 선택/실행/통과 7/7/7 · exit 0**이다. 독립 FULL 두 회차의 구축·조회 시간과 합계 경계를 확인했다. 실제 Small Off는 승인 Linux XFS writer·verifier·quota·lease 공급까지 **BLOCKED**다. [중앙 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC12-P02-native-timing-boundaries-v1/f7fe107b4-central-fixture/terminal.json) · [동결과 오라클](EVIDENCE.md#p02-independent-full-timing)

| 담당 | 첫 미실행 범위 |
| --- | --- |
| <a id="independent-ack8"></a>**01·13 / D01 · 승인 설치** | 승인 P07 CURRENT·유효 lease와 current/previous 서명 예약을 기존 Signed Linux 입력에 결속한다. 외래 요청·원 부모 불일치가 rename 전에 거절되고, rename 뒤 terminal 유실 시 같은 journal·witness로 재개하는지 판정한다. 설치 **BLOCKED**, 설치 본문 **NOT_RUN**. [입력과 실행 근거](EVIDENCE.md#d01-current-verification) |
| <a id="java-validation"></a>**02·14 Java 수락** | 첫 미실행 단계는 02의 수리 동결 Bank map이다. 보관 Q overlay·G와 S tree `bbcc31a5daf2`를 결속한다. 중앙에서 map 1/1·exit 0 뒤 같은 동결의 pending-header를 판정하고, header도 1/1·exit 0이면 14 paid owner 원 10개를 입장시킨다. [입력·기존 실패·요청 ID](EVIDENCE.md#java-structural) · [S 중앙 계획](../../../../semantica-codegraph-v2/docs/bugbash/dec-4-07-java-relations-final/validation.md#r11-central-plan) |
| **05·06·17 Source·검색** | Source Wire·SDK/Linux, 06 Q/S scope·cursor와 선택 rank lookup의 메모리 미확보, 17 Matches v5의 등록 45개를 확인한다. [Source·검색 입력](EVIDENCE.md#source-search-exacts) · [ranked 후계와 기존 요청](EVIDENCE.md#r18-ranked-continuations) · [R08 Matches·cursor 기존 요청 결속](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-17-i01-landed-exacts-v5/r08-sdk-and-warm-cursor-source-rebind.json) |
| <a id="pack-validation"></a>**03 Pack · R07** | 기존 W0 matrix의 4,096파일·128행 pack부터 중앙에서 판정한다. [W0·W1·22 잔여 조건](#pack-cutover) |
| <a id="semantic-validation"></a>**07 Semantic·4K · R09** | **중앙 검증.** W1 `6793594e7`에서 `lance-core` 1/1을 인수했다. 중앙이 standalone `lance-core` 경로 패치를 적용했다. 같은 lock·offline metadata에서 `lance-core`와 `lance-io`의 로컬 경로를 확인했고, 04:42 KST부터 남은 IO 두 exact 중 첫 컴파일을 시작했다. 두 테스트 본문은 **NOT_RUN**이다. [중앙 resolver 보정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/07-w1-lance-vendor-owner-exacts-v2/locked-lance-core-path-rebind/invocation.json) · [첫 IO 재입장](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/07-w1-lance-vendor-owner-exacts-v2/locked-lance-core-path-rebind/2-lance-io/r09-vendor-resolved-exact-2.launch.json) · [첫 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/07-w1-lance-vendor-owner-exacts-v2.json) W1 세 exact의 종단이 모이면 W2 Off v7의 동결 `b452cbf80`·resolver에서 독립 ANN4K → macOS Product4K Off 순으로 본문 1건씩 판정한다. main multipart 4건은 현행 `lance-io` standalone 2건과 Q workspace Semantic lib 2건이다. 진단 UTF-8 절단 수리 `cc616f1d6`는 기존 exact 2건을 중앙에 접수했고 본문은 **NOT_RUN**이다. [중앙 접수 `DEC12-R09-ann-diagnostics-regressions-cc616f1d`](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC12-R09-ann-diagnostics-regressions-cc616f1d.json) · [수리와 회귀](../nov-21-bugbash-source-advance-4k/04-product-acceptance.md#r09-diagnostic-boundary) writer timeout `f0ab4b019` 1건과 Linux 이미지 결속 `50aa230b3` 2건은 하나의 중앙 요청으로 접수했다. 공용 sealed-image exact는 후자에서 한 번 판정하며 각 본문은 **NOT_RUN**이다. [중앙 접수 `DEC12-R09-linux-writer-fixture-custody-v1`](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC12-R09-linux-writer-fixture-custody-v1.json) [writer 대기 회귀](../nov-21-bugbash-source-advance-4k/04-product-acceptance.md#r09-writer-preflight-deadline) · [Linux 이미지 회귀](../nov-21-bugbash-source-advance-4k/04-product-acceptance.md#r09-release-image) **Linux release 4K · BLOCKED.** 후속 multipart·제품 fixture를 포함한 현행 소스와 승인 ELF를 결속한다. Stock SQLite/XFS quota·양성 writer preflight 뒤 trace Off, 첫 재시작 필터 40/200/600/0행, overlay close, 두 번째 재시작과 실제 자식 ELF 해시 3개를 확인한다. 실제 reclaim·reopen·fallback 0은 [Root/F](../nov-20-native-cutover-closeout/tickets/07-product-qualification.md#ann과-hybrid), 선택 BOOT·서명 P07/P11은 [31 설치](#release-operations)가 담당한다. 실행 담당은 **빌드와 검증 관리** `01a26646-fd2f-7c23-a948-b93acb687d8b`다. [W1 기존 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/07-w1-lance-vendor-owner-exacts-v2.json) · [W1 공급 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/07-w1-lance-vendor-locked-dev-source-v1.json) · [W2 기존 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/07-w2-original-ann4k-product4k-off-v7.json) · [multipart·Linux 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/07-w2-original-ann4k-product4k-off-v7/r09-main-ann-existing-run-readback-v5.json) · [증거 원장](EVIDENCE.md#semantic-exacts) |
| <a id="structural-validation"></a>**18 Structural · R10** | **중앙 검증.** 중앙 승인 Linux ARM64에서 현행 source·lock·vendor·래퍼를 결속해 기존 `DEC9-18-native-budget-cold-first-v9` 1개를 확인한다. 같은 입력에서 통과하면 `DEC9-18-native-budget-protected-remainder-v9` 32개를 이어간다. 현행 본문은 **NOT_RUN**이다. **보호 제품 연결 · BLOCKED.** [설치 보호 읽기 발급](#protected-search)에 필요한 04/05의 승인 Original 명부·query peer 공급을 공유한다. Q/S 조회 오너는 같은 View·SourceCut·repo/revision의 보호 DSL 티켓에서 projection과 Source 파일 소유권을 판독한다. 첫 페이지·cursor의 외래 repo 거절을 cache 앞에서 확인하고, 승인 설치의 기존 새 PID 제품 호출을 판정한다. [현행 소스와 중앙 입력](EVIDENCE.md#structural-evidence) |
| **13·16 Source 재개** | signed 스키마 이관과 원 매니페스트 누락·손상 시 게시 콜백 거절을 검증한다. [Source 재개](EVIDENCE.md#source-manifest-reopen) |
| **11·22 Source CAS FD** | v5 두 exact에 승인 Linux와 no-default QBC class `quanta-sdk-session-backend-owner.no-default.0ffaedf60540` 등록이 필요하다. Owner GC·재시작 회귀는 그 뒤 독립 판정한다. FD 인계 양성은 Owner·Publisher·SDK 세 UID의 실제 FULL → V4 issued DELTA A → DELTA B fixture로 확인한다. [기존 exact와 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-22-s-retained-source-cas-reclaim-fd-main-supply-v1.json) |
| **22 Runtime·retained BOOT** | 기존 두 exact는 main에 있고 본문은 **NOT_RUN**이다. 중앙 일괄에서 소켓 bind 전 loose 포맷 불일치 거절과 손상된 retained marker의 선택 보존을 각각 확인한다. [기존 selector 결속](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-22-q-session-hardening-main-batch-input-v1/current-main-runtime-boot-source-binding.json) |
| <a id="integration-validation"></a>**21 일반 V9 Store** | 과거 `E0308`은 S `c9f99e37451`에 수리됐다. depth 1/1은 이전 동결 결과다. 기존 QBC 프로필의 현행 rename/base·snapshot 4개와 retained-origin 1개는 **NOT_RUN**이다. 두 요청에 겹치는 rename/base 두 selector는 한 번만 판정한다. [원 실패·현행 선택자](EVIDENCE.md#integration-exacts) |
| **12·21 서명 Watch·V9** | 같은 S/Q/G의 P07 CURRENT, 실제 Q·SQL 이미지/lock, 활성 lease가 필요하다. 서명 Watch와 4,097단계 Source·Product의 별도 PID 재개는 **BLOCKED**·본문 0건이다. [서명 입장](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-12-v9-signed-depth-4097-existing-sdk-exact-v1.json) · [보호 설치 시나리오](#prepared-publication) |
| **12 Wire·Facts** | 이전 영수증은 해당 동결에 귀속한다. 현행 같은 Q/G 보관본의 두 exact는 **NOT_RUN**이다. [원 요청과 동결](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-12-wire-facts-existing-paid-source-exacts-main-v1.json) · [후계 Q/G 공급](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-12-wire-facts-memssa-shared-qg-archive-supply-v1.json) |

[이전 실행 보류 기록](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-03-user-hold-runtime-code-only-v1.json)
