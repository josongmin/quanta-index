# Dec 8 closeout · 남은 작업

<a id="dec11-current-13-22"></a><a id="dec10-central-followup"></a><a id="중앙-후속-판정--12월-10일"></a><a id="중앙-합류-판정--12월-10일"></a><a id="12월-11일-중앙-인수"></a><a id="dec13-next-owned-changes"></a>

12월 14일 KST 갱신. [기존 결과와 코드 근거](EVIDENCE.md) · [정리 전 작업본](../../ARCHIVE-INDEX.md#dec14-dec8-remaining-history) · [S 별도 작업](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/CODE-REMAINING.md#dec10-main-and-proof)

## 먼저 끝낼 코드

| 담당 | 남은 변경 | 다음 확인 |
| --- | --- | --- |
| **R01/12·13/16 · 보호 Watch** | 물리 Input 결속 `b2b74b3ca19`와 CAS 전 원 발급 증거 `635c0a5909c`는 S 로컬 `main`에 합류했다. 완료 V58의 Original Query·CFG 대여는 S 로컬 `main`의 `ebce090d052`에 합류했다. SDK warm·Native V17의 정산을 합류시킨다. Q 원격 `main`의 Prepared Structural predecessor `d26d4fdb3`와 원 경로를 보존하는 V2 roster `0bdbeddbf`를 S 로컬 `main` `5dcecb9868f`에서 고정했다. S 통합 후보 `b7f0b48be84`는 QWREF004 원 Writer 기록, 서명된 Prepared Product 입력, 최초 ACK 기반 Pending의 V159·BoundV2 원자 저장과 Cold의 원 예약·Source·Git HEAD 기반 SDK host 재개방을 묶었다. 격리 인덱스 포맷·safety·diff는 **VERIFIED**다. S 후계 `b9f48798713`에 최초 paid Native planner와 SDK Facts Writer 준비, SDK warm·Native V17의 관측 Source CAS, 원 Q peer에서 효과 부재를 확인한 미송신 시도 정리를 합쳤다. 격리 rustfmt·safety·diff는 **VERIFIED**다. 직계 후계 `303799b390c`는 원 ACK에 결속한 Pending, frozen Writer 참조와 dispatch를 함께 보존하는 Runtime 진입을 추가했다. 남은 코드는 최초 SDK Journal이 설치 캡처와 paid Writer를 그 signed target으로 넘기고, 승인된 Changed가 원 Store 경계에서 첫 Stage·Submit을 호출하는 연결이다. [제품 경계](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md#r01-watch-open-code) | SDK·Native V17 두 진입에서 동일 attempt·SourceCut으로 ACK8 1회, 추가 Stage·Submit·Source CAS 0회. Q가 이미 Published면 Resume도 0회. TargetedV6 기록 뒤 ACK 또는 RepoState 게시 전에 종료해도 같은 서명 successor로 정산한다. [소유 경계](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md#r01-watch-open-code) |
| **I02 · 심볼 정의** | S generation-bound 검색·SCV2 fusion과 Q SDK·CLI가 사용하는 Legacy Symbol의 대체 또는 유지 여부를 결정한다. Native 제공을 선택하면 정의 범위와 Source 신원을 생산자부터 연결한다. | [실제 소비자와 선택지](../nov-24-native-enhancement/tickets/I02-symbol-definitions.md) |

<a id="installation-approval"></a><a id="외부-입력검증"></a><a id="prepared-publication"></a><a id="source-issuer"></a><a id="r04-installation-plan"></a><a id="r04-lane-closeout"></a><a id="r04-pending-source-cut"></a><a id="r02-open-acceptance"></a><a id="prepared-contract"></a><a id="구현연결"></a>

## 설치 입력과 권위

- **04/05 · 승인 Original — BLOCKED.** 기존 writer를 배제한 lease, 별도 발급 UID, 격리 mount namespace, 실제 Btrfs Source·private-storage FD와 Git 권위를 공급한다. Q 22/D01의 동일 peer·Pending SourceCut과 결속해 Fresh·Watch, 봉인 Prepared V2와 D02에 넘긴다. 승인 설치에서 같은 attempt의 복구와 외래 attempt의 무효과 거절을 판정한다. [S 공급 순서](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md#r01-source-authority) · [Prepared 설치 호출](EVIDENCE.md#sealed-prepared-r04)
- **04·22 · 봉인 Prepared V2.** 승인 controller의 배포 진입에서 같은 pending의 S Prepared owner와 독립 Original 예약 판독자를 연결한다. 기존 배치에서 봉인 V1 조합·직접 Q 기동의 outbox 접근 거절과 보조 FD 정리 실패 뒤 EOF를 확인한다. hosted Q 선택은 게시된 SHA와 두 S lock에 결속한다. [Prepared 계약](EVIDENCE.md#prepared-v2-transport) · [설치 자격](EVIDENCE.md#sealed-q-direct-admission)
- **05·12·13·16 · 보호 Fresh/DELTA.** 승인 설치에서 같은 attempt의 Stage → Source CAS → HEAD → Prepared → Published → FULL/Changed ACK8을 확인한다. Cold History wire 88은 S 원격 반영·컴파일과 view 회수 뒤 최초·반복 ACK 복구가 남았다. [Cold 호출과 수락](EVIDENCE.md#r02-published-history-wire88)

<a id="protected-search"></a>

- **04/05·06·17 · 보호 Text와 검색.** Q 작업본은 새 연장 전에 원 query UID·view·repo·revision의 grant와 Original 관측 digest를 확인한다. 승인 controller의 실제 관측·grant 발급과 철회를 기존 outbox에 연결한다. 보호 UDS/SDK scope·cursor, 첫 페이지 foreign member 거절, rank 취소 후 순서·비용, 기존 Matches **45개 본문**을 확인한다. [연장 구현과 회귀](EVIDENCE.md#dec14-protected-text-renewal) · [현재 시험 계약](EVIDENCE.md#source-search-exacts)

<a id="store-expiry"></a>

- **11·13 · 게시 pin 퇴역 — BLOCKED.** 같은 cut의 Source·Workspace HEAD, ACK·continuation·미해결 intent·RecordOnly 및 Q Catalog의 전체 참조가 필요하다. 승인된 내구 만료를 선택 세대에 묶고 writer fence를 퇴역 기록부터 unlink·sync까지 유지한다. 중단 뒤 퇴역한 pin의 재게시와 부모 사용을 거절한다. [Store 소유와 수락](../../../../semantica-codegraph-v2/docs/plans/dec-12-misc-c.md#r13-store-retention)

<a id="independent-full"></a>

## D02 독립 FULL 수락

- **hosted 후계.** Q 원격 `main`에 D02 `1ad837330`을 게시했다. S 로컬 `main`에 `e726b48b5fc`의 모듈 선언·retained axes·semantic loan이 합류했다. S 로컬 `main`은 `4a6bf1d8ce7`에서 이 Q SHA를 고정했다. S 원격 공개는 **BLOCKED**다. 원격의 첫 미게시 후계 `34eaac7443c0`에 해당 커밋의 활성 claim과 게시 품질 영수증이 없다. 기존 중앙 Linux 후계 `85ca1b53b9c`는 S pin과 기존 MemSSA 3파일, Q `1ad837330`, G `3328ad8d` 및 네 lock을 고정했다. S hosted 컴파일은 **FAILED · exit 101 · 본문 0**이다. `quanta-runtime-source-authority-wire`의 `bank_v4.rs` 2건, `closure_v4.rs` 3건, `closure_v4/rows_v4.rs` 1건이 `unreachable_pub`에 걸렸다. S 로컬 `main`의 `028a13b076b`에서 여섯 선언을 실제 호출 범위로 좁혔다. 수정 후 hosted 컴파일과 제품 본문은 **NOT_RUN**이다. [중앙 Linux 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-15-d02-independent-full-single-read-exact-rebind-v1/linux-s-hosted-published-provider-85ca1b53/terminal.json) [게시와 핀 대조](EVIDENCE.md#dec14-code-intake-readback) · [기존 검증 근거](EVIDENCE.md#d02-central-linux)
- **승인 설치 입력 — BLOCKED.** 04/05의 승인 Original lease·Btrfs·Git, Q 22/D01의 같은 Pending SourceCut, 동일 S/Q/G 설치의 승인 P07 `CURRENT` 또는 후계와 활성 lease를 공급한다. [Original·Pending](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-04-installed-source-owner-handoff-v1.json) · [P07](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json)
- **설치 수락 — NOT_RUN.** 실제 `recover-native`에서 단일 Source 본문 복구, 공유 보호 역할·누락 Product 거절, 새 PID에서 동일 terminal·History 및 SDK 검색을 확인한다. 서명 설치의 주기 scrub은 재시작 후 `roster.next_after` 끝까지 순회해 `roster.total`과 완료·미검사 수를 대조한다. `roster_work_limited`가 참이면 전수 수락을 보류한다. 마지막 pin 해제 후 다른 활성 pin을 보존하며 재시작 없이 60초 이내 reclaimable debt 0을 확인한다. [설치 호출](EVIDENCE.md#installed-cutover-callers) · [07.9 회수 기준](../nov-20-native-cutover-closeout/tickets/07-product-qualification.md#원-e07과-비교)

<a id="release-operations"></a><a id="p11-release-verification"></a><a id="c04-approval-worktree-followup"></a><a id="p11-held-actor-index-fixtures"></a><a id="p11-interrupted-settlement"></a>

## 출시·운영

- **04/31 · C-04·P07 — BLOCKED.** 등록된 승인 경로 0/4. 승인 controller ref, P07 `CURRENT` 또는 승인 후계, 같은 설치 lease와 held signer, 동일 S/Q/G·signed Q/SQL Linux 이미지를 확보한다. 원 V7 선택 CAS·FD6를 읽고 S 소비 전에 승인 발급기를 호출한다. 기존 설치 세대 FD·회전 잠금·원 ELF·bind 직전 판독과 격리 설치 회귀를 중앙에서 확인한다. [승인 입력과 검증 근거](EVIDENCE.md#p07-installed-cohort-custody)
- **31 · P11 — BLOCKED.** 필수 manifest 0/6. 적격 P10 ELF와 승인 Linux 설치를 확보한 뒤 actor의 배포·활성화·RestoreForward 및 독립 pre/post 관측을 연결한다. 원 attempt·archive와 설치 writer fence에 결속된 claim을 기존 중단 정산 발급기에 공급하고 actor·alias·archive·terminal 회귀를 판정한다. [운영 계약](../../operator/p11-operational-proof.md) · [P11 근거](EVIDENCE.md#p11-live-supplier-custody)

<a id="r15-cargow-verification"></a><a id="release-guard-verification"></a>

- **R15·Paired R5 — NOT_RUN · USER_HOLD.** R15는 `DEC8-31-w1-ci-collection-custody-v1`에서 Darwin staging·보유 FD·searchd·nextest 회귀와 승인 Linux 퇴역을 확인한다. Paired R5는 기존 `DEC8-31-w1-release-registration-v1`에서 공급자 manifest/lock·daemon 이미지·QBC locator/recipe/시도·영수증 결속과 승인 조합을 확인한다. [R15 기존 입력](EVIDENCE.md#r15-frozen-capture-results) · [Paired R5](EVIDENCE.md#paired-r5-regular-resolution-files)

<a id="pack-cutover"></a><a id="pack-validation"></a>

## Pack 절체

1. **W0 검증.** 기존 `DEC10-03-w0-query-matrix-cursor-input-v2`의 4,097·8,194·16,388, 게시 중 pin·warm과 희소 물리 open, 기존 Storage 공개 포트의 identity 교체·취소/FD 반환 exact가 남았다. [현행 Store·matrix 근거](EVIDENCE.md#pack-r07-current)
2. **W1 검증 — NOT_RUN · USER_HOLD.** 이전 `DEC8-03-gate`는 물리 배타 판정에서 실패했다. v10 후계의 같은 View·SourceCut·ARM64 ELF로 정확성 → 공개 진단 → 물리 open → warm ABBA를 판정한다. p95 짝비 ≤0.80이며 A/A 변동 범위 밖의 개선이 필요하다. [이전 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-03-gate.json) · [v10 입력](EVIDENCE.md#pack-w1-main-composition)
3. **Q22 절체 — BLOCKED.** W1 수락 뒤 Catalog location generation을 read ticket에 고정하고 Storage `get`·`visit_payload`를 같은 세대 resolver에 연결한다. 내구 Pack 이후 게시 CAS, 마지막 pin 반환 뒤 회수 및 새 PID BOOT·restore를 연결한다. [Pack 소스 근거](EVIDENCE.md#pack-r07-source-closeout)

<a id="central-validation"></a>

## 중앙에 남은 검증

기존 요청과 정확한 실행 입력은 [Q 증거 원장](EVIDENCE.md#central-inputs)과 [S 검증 원장](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md)에 있다.

| 담당 | 아직 필요한 판정 |
| --- | --- |
| <a id="independent-ack8"></a> **D01 승인 절체** | 승인 설치의 같은 P07·lease와 current/previous 서명 예약으로 FD7 원 배타 잠금·FD8, rename 전 외래 권위 거절 및 rename 뒤 같은 journal/witness 정산을 확인한다. [기존 판정](EVIDENCE.md#d01-current-verification) · [원 잠금 범위](EVIDENCE.md#recovery-original-linux-flock) |
| **T07 · M23 Original Java** | S 로컬 `main` `d839802cda9`에 발행 수리가 합류했다. 기존 `72c707424e5ddc1b25e401f07f2ebe46`의 후계에서 `issue` 성공 뒤 같은 snapshot·HEAD의 새 PID 첫 공개 MayAlias를 확인한다. 실패 시 기존 파일·멤버 ordinal과 최초 거절 단계를 확인한다. 제품 본문 **NOT_RUN**. [수리 근거](EVIDENCE.md#dec14-code-intake-readback) |
| <a id="java-validation"></a> **Java · R11, Bank, paid owner** | R11 후계는 E0277·본문 0건이다. S의 retained taint scratch 수리를 원 동결에 결속한 `141c86e3624`에서 기존 SDK exact를 판정한다. Bank는 G 선언·물리 공급자 불일치를 해소한 뒤 map → 같은 동결 pending-header → 14 paid owner 원 10개 순서다. [기존 요청](../../../../semantica-codegraph-v2/docs/bugbash/dec-4-07-java-relations-final/validation.md#r11-central-plan) · [Bank 공급](EVIDENCE.md#bank-archive-content-replay) |
| **R12 Runtime4** | 기존 Solver 후계의 AttrLoad·mixed call/return을 같은 Runtime 4개 본문에서 확인한다. [기존 요청과 동결](EVIDENCE.md#r12-runtime4-g3-terminal) |
| <a id="semantic-validation"></a><a id="dec07-e07-current-code"></a><a id="dec06-e07-audit"></a> **R09 / E07 Semantic·4K** | 독립 Lance 회귀, 같은 후보·기존 B 실행기의 ANN4K → Product4K Off, vendor 종료·grant 반환·RSS 상한·두 번째 재시작을 확인한다. macOS W2 Off는 quiet-host, Linux 4K는 승인 ELF·XFS project·verifier·quota·writer lease가 필요하다. [기존 요청과 범위](EVIDENCE.md#semantic-exacts) |
| <a id="structural-validation"></a> **R10 보호 Structural** | 별도 query UID와 발급·철회 권위 공급 뒤 기존 protected/sole-predecessor 대응과 재시작을 확인한다. [검증 입력](EVIDENCE.md#structural-evidence) |
| **11·13·16·22 Source·Runtime** | 기존 Source pre-disk permit 두 exact, CAS FD/owner GC, 봉인 Prepared·Published 유지, 루스 포맷 거절과 retained BOOT marker 선택 보존을 확인한다. [기존 요청과 커밋](EVIDENCE.md#central-inputs) |
| <a id="integration-validation"></a> **21·R17 V9·QE** | 일반 V9 rename/base·snapshot/retained-origin 후계를 검증한다. 겹치는 rename/base 두 selector는 한 번 실행한다. 승인 IFX150 QE와 혼합 Required→V7·Signed Watch/4,097단계는 각 기존 요청에서 판정한다. [R17 실행 순서](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md#r17-central-verification) |
| **12 Wire·Facts·IDE** | 동일 S/Q/G 동결의 Wire·Facts exact와 IDE Original Source-A 입장·predecessor·완료 재생의 본문을 확인한다. [S 소유 검증](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md) |
| **Q 집중 유닛** | 기존 8개 Structural·Matches·Prepared V2·Pack lib exact를 판정한다. [기존 유닛 입력](EVIDENCE.md#12월-11일--집중-유닛-회귀) |
| **P02·V02·P03 제품 실측** | P02는 승인 XFS에서 Small seed 42·LayeredV2·Off와 독립 FULL 대조를 판정한다. V02는 SDK60의 실제 색인 경로와 본문을 맞추고 Linux Zoekt AB/BA를 실행한다. P03은 같은 view의 실제 후보와 독립 qrels를 결속해 랭킹 품질을 판정한다. [활성 벤치 티켓](../nov-24-native-enhancement/tickets/README.md) |
