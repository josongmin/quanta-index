# Dec 8 closeout · 남은 작업

<a id="dec11-current-13-22"></a>
<a id="dec10-central-followup"></a><a id="중앙-후속-판정--12월-10일"></a><a id="중앙-합류-판정--12월-10일"></a><a id="12월-11일-중앙-인수"></a>

[기존 검증과 원본](EVIDENCE.md) · [S 별도 작업](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/CODE-REMAINING.md#dec10-main-and-proof)

12월 11일 구조 감사에서 설치 제품의 첫 차단은 실제 S `PreparedOwnerV1`과 설치 controller 연결로 확인했다. 봉인 모드는 Q의 독립 보유권 수신까지 필요하다. D01·D02·C-04와 보호 Matches의 제품 연결은 아래 각 담당이 소유한다. [코드·판정 근거](EVIDENCE.md#dec11-final-structural-audit)

<a id="installation-approval"></a><a id="외부-입력검증"></a>

## 받아야 할 입력

| 담당 | 실제 입력 |
| --- | --- |
| **04 · 설치 controller** | W2용 승인 Original writer·발급 UID·격리 mount namespace·Git 환경·실 Btrfs source/snapshot FD·이전 writer 차단. 서명 W3용 정본 P07 CURRENT와 유효 lease·동일 S/Q/G 및 signed Q/Linux SQL 이미지. [Source 입력 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-product-authority-supply-v1.json) · [P07 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json) |
| <a id="prepared-contract"></a>**T16 → T10 · hosted Q 핀** | T16의 승인 SHA·ref·Q lock으로 T10이 S 핀과 root/nested lock을 결속한다. 호환 후보 `1daeb91eb`은 원격 main에 있으며, S의 현 핀 `6779e016e`에 Prepared 헤더가 없다. [T10 인수 조건](../../../../semantica-codegraph-v2/docs/plans/nov-28-bugbash-structural-closeout/tickets/10-hardening-external-cargo.md#t16-current-hosted-pin) |
| <a id="store-expiry"></a>**11·13 · Store 회수** | 같은 cut의 전체 보유 목록, 승인된 내구 만료 결정, 참조 writer fence를 받아 실제 회수에 연결한다. [만료·보유 목록 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-13-published-retention-membership-supply-v1.json) |

<a id="prepared-publication"></a>

## 보호 게시 · 04 → 11·13·16·22

설치 입력이 들어오면 아래 순서로 한 번 연결한다. 기존 Submit 응답 검증, 읽기 전용 재개, Product FD 송수신과 S Current·lifecycle 잠금 발급은 [반영 근거](EVIDENCE.md#pending-product-custody)에 있다.

1. **04·11·16·22 · 설치 입장.** 동일 root의 이전 writer를 배제하고 signed claim 스키마를 설치한다. 설치 controller가 grant scope·원 provider FD·승인 UID를 공급해 `source_precommit_required` Q를 구성한다. 봉인 설치는 22의 독립 보유권 수신 경로를 Q 기동 전에 연결해야 한다. V1 공급은 `source_precommit_seal_required`에서 자식 기동 전에 거절하며 원 소켓을 보존한다. [런처 경계](EVIDENCE.md#dec11-sealed-launcher)
2. **13·16 · 원 요청.** 13은 원 claim·live Stage로 보호 Q에 첫 Submit을 한 번 보내고 같은 Q peer의 Status·원 요청·같은 Pending attempt를 확인한다. 이 단계의 Resume은 0회다. Unknown 재송신에는 이전 송신자 종료·재시작 차단과 원 Stage 재검증이 필요하다. 실제 `PreparedOwnerV1`은 같은 Pending의 op5 객체 두 개와 Source 관측을 발급하고, 수신한 Product FD를 승인 명령의 `--prepared-product-fd`에 전달한다.
3. **13·22**는 같은 permit으로 S CAS·HEAD를 내구화한 뒤 Q를 Resume한다. 22는 같은 attempt의 S Current·lifecycle FD와 Btrfs 공유 잠금 FD, 보호 Source CAS 객체 디렉터리의 공유 회수 잠금을 Q에서 인증해 S 종료 뒤에도 Catalog CAS 반환까지 보유하게 한다. 설치 저장소 오너는 검증한 기록으로 `unlink_snapshot_v1`을 호출하고 Btrfs 커밋 또는 재시작 대조까지 회수 기록을 보존한다. Published 재개는 원 view에 동일 attempt의 내구 ACK·HEAD를 연결해 완료한다. [S Store FD 인계](EVIDENCE.md#prepared-store-reclaim-fd)

<a id="구현연결"></a>

## 붙여야 할 제품 코드

| 담당 | 남은 연결 |
| --- | --- |
| <a id="source-issuer"></a>**05·12 · Source 발급** | **05**는 04가 공급한 실 Btrfs source/snapshot FD·격리 namespace·발급 UID·Original writer 권위로 `InstalledBtrfsGitReaderV1`과 `InstalledGitSourceObservationV1::open_v1`을 연결한다. 같은 lease로 worktree·HEAD·유효 index·설정·ignore를 읽고, Q의 같은 operation·attempt에 인증된 비공개 SourceCut으로 명부를 봉인해 Source CAS까지 보유한다. **12**는 이 발급자를 기존 보호 Fresh·Watch·IDE 진입에 연결하고 승인 predecessor를 전달한다. [설치 발급 입력과 호출 지점](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-05-product-authority-supply-v1/central-installed-source-issuer-config-readback-v3.json) |
| <a id="protected-search"></a>**06·17 · 보호 검색** | 06은 05의 명부를 view·SourceCut·repo/revision과 read ticket에 결속한다. 17은 첫 페이지와 cursor 재개에서 캐시의 순서·후보·witness를 읽기 전에 같은 ticket을 검증한다. 구성요소는 독립 fixture로 확인할 수 있다. [기존 경로 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-06-text-owner-and-sdk-cursor-batch-v1/central-protected-matches-ticket-and-cache-order-readback.json) |
| <a id="independent-ack8"></a>**01·13 / D01 · 독립 ACK8** | FD6 밖의 인증된 원 S current/previous ACK8·retained target·writer guard를 Q `SourceOnlyV8` 수신과 기존 잠긴 Catalog 비교에 연결한다. 원 요청·attempt를 대조한다. [수신기 입력 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-13-d01-independent-protected-ack8-receiver-supply-v1.json) |
| <a id="independent-full"></a>**15 / D02 · 독립 FULL** | 05의 독립 FULL Source를 설치 FD6에서 인증하고 그 입력을 Q `recover-native` 게시에 연결한다. 현행 FULL 게시 함수와 후보 검증기는 테스트 전용이다. [D02 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-15-d02-independent-full-single-read-exact-rebind-v1.json) · [제품 호출부](EVIDENCE.md#installed-cutover-callers) |
| <a id="release-operations"></a>**31 · 서명 설치 운영** | 같은 04 승인 설치의 C-04 V7 선택 CAS·FD6 판독 뒤 기존 `approve_selected_install`을 호출하고 S receipt 재개방과 P11 보호 설치를 운영 진입에 연결한다. [발행 caller 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-31-c04-v7-controller-caller-custody-v1.json) |

<a id="pack-cutover"></a>

## 제품 코드 착수 조건 · 03 → 22 Pack

03의 `596b2d62d` 후보에서 회귀·공개 정확성·물리 open 30건을 통과했다. 마지막 warm은 호스트 관측 시간 초과로 무효다. 실행 보류가 해제되고 호스트 배타 관측을 확보하면 보관한 동일 ARM64 ELF로 warm ABBA 1건만 재개한다. p95 짝비 ≤0.80과 A/A 변동 밖 개선이 통과하면 최신 main 합류를 확인한 뒤 22가 위치 세대 pin·영속 쓰기·게시 CAS·회수를 연결한다. 이후 15 독립 FULL과 새 PID에서 확인한다. [기존 게이트](EVIDENCE.md#pack-warm-evidence)

<a id="central-validation"></a>

## 실행 보류 · 재개 시 기존 요청

기존 요청은 중앙 큐에서 이어간다. [실행 인계 원본](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/handoff-01a26233.json) · [구 요청의 후계·동결 실행·W0 소스 복구 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-CENTRAL-resume-and-retired-input-readback.json)

| 담당 | 첫 미실행 범위 |
| --- | --- |
| <a id="java-validation"></a>**02·14 Java** | 원 Bank map은 stack overflow로 **FAILED**다. 보관 Q overlay를 복구해 수리 후보에서 map과 pending-header를 순서대로 확인한다. 같은 tree에서 둘 다 통과하면 14 paid owner 10개를 기존 요청으로 실행한다. [Java 입력](EVIDENCE.md#java-structural) |
| **05·06·17 Source·검색** | Source Wire·SDK/Linux, 06 Q/S scope·cursor, 17 Matches v5의 등록 45개를 확인한다. [Source·검색 입력](EVIDENCE.md#source-search-exacts) |
| <a id="semantic-validation"></a>**07 Semantic·4K** | Lance 독립 3개 뒤 현행 Semantic·Searchd Runtime·cargow에 결속한 ANN4K·Product4K Off를 판정한다. [Semantic 입력](EVIDENCE.md#semantic-exacts) |
| <a id="structural-validation"></a>**18 Structural** | 원 v6 후속 실행은 28/29 **FAILED**다. 현행 lock에서 당시 실패한 cold scope-cache selector 1개를 먼저 확인한다. 통과하면 기존 후속 32개를 실행한다. [Structural 입력과 실패 selector](EVIDENCE.md#java-structural) · [07·17·18 입력 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-CENTRAL-product-consumer-and-gate-input-readback.json) |
| **11·22 Source CAS FD** | 기존 11 retained-reader exact에 S 후계를 결속했다. 재개 시 승인 Linux와 no-default Owner 두 feature 프로필, Owner·Publisher·SDK 세 UID의 실제 FULL → DELTA A → DELTA B fixture가 필요하다. V4 issued DELTA로 FD 인계 양성을 확인한다. [기존 exact와 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-22-s-retained-source-cas-reclaim-fd-main-supply-v1.json) |
| **22 런처·Prepared 전송** | 기존 보호 런처 selector에서 봉인 설정의 자식 미기동과 원 소켓 유지를 확인한다. 기존 Prepared 배치의 Linux exact 1개에서 V1 응답 길이·본문의 부가 FD 거절, 연결 재사용 거절, 잠금 해제를 확인한다. [런처 수정 범위](EVIDENCE.md#dec11-sealed-launcher) · [V1 소스와 selector](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-22-prepared-v1-reply-descriptor-refusal-main-supply-v1.json) |
| <a id="integration-validation"></a>**21 통합** | V9 rename/base·snapshot 4개와 SDK·Watch·Prepared/BOOT의 기존 exact를 판정한다. 04 승인 설치에서는 원 ACK8·독립 FULL·최종 REOPEN 직후 S 종료와 Q CAS/새 PID, 서명 Fresh·restart·rollback/restore-forward 및 비용을 판정한다. [통합 입력](EVIDENCE.md#integration-exacts) |

[사용자 실행 보류](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-03-user-hold-runtime-code-only-v1.json)
