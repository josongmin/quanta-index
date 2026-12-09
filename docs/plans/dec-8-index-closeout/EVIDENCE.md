# 기존 실행과 문서 이관

[현재 구현 티켓](tickets/README.md)의 판정은 실제 명령, 본문과 exit, 입력이 일치하는 경우에 갱신한다. 아래 결과는 기존 동결의 근거다.

| 범위 | 인수한 증거와 진행 상태 |
| --- | --- |
| **Source/Store/C1** | 기존 중앙 Store HEAD 선행 **8/8**. SDK 모듈 **5/5**, 디스크 **1/1**은 `sfix24`. Source 대여 수리 `0a21dc46bf2` Wire·Facts 각각 **1/1·exit 0**. 보호 Store 분기의 end-to-end parity·warm 비용은 `NOT_RUN`. [S 중앙 원장](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md#dec08-e04-paid-marker-reborrow) |
| **Java Bank** | 진단 동결 `0a21dc46bf2` map은 컴파일 뒤 Java 초기 `MissingContext` **0/1·exit 101**, header 미진입. 기존 FD precommit owner/Native capture를 초기 Product에 이관한 후보가 중앙으로 전달됐다. 현재 합격에는 기본 8 MiB의 map·header 두 실제 종단과 환급 단언이 필요하다. [S Bank 후계](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md#dec08-e04-bank-current-exacts) · [실행 티켓](tickets/02-java-bank.md) |
| **J03·J04** | Q J03 ARM64 Catalog **503/503**, SDK/Contract/IPC **16/16**, Runtime **5/5**를 각각의 동결에 귀속한다. Q J04 `c3bd8a94` ARM64 Q02/Q03 **21/21**. S ranked/Release, I01 전수, Structural 공개 admission은 각 후계에서 판정한다. [J03](../nov-24-native-enhancement/tickets/Q01-sdk-codesearch.md#dec07-j03-main-central-results) · [J04](../nov-24-native-enhancement/tickets/Q03-regex-budget.md#dec07-j04-main-central) |
| **Lexical C2** | 동일 ARM64 Source cut의 B/C 정확성 **6/6**, SourceRecord 인증 16,386, 원문 fetch 1. 게스트 물리 I/O가 모두 0인 짝에서 1.410→1.398초. 이는 제품 p95가 아니다. [원값·비용·재현](tickets/03-lexical-pack-experiment.md) |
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
