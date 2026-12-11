# Quanta Index × Semantica 구현 티켓

2026-12-08 KST. 이 표는 작업 배정과 다음 웨이브의 착수 조건을 관리한다. 채널마다 티켓 하나를 열고 해당 티켓의 쓰기 경계, 현행 후보, 기존 실행 요청부터 확인한다. 완료 판정은 원 selector와 같은 입력에서 실제 본문 수와 exit를 확인한 뒤 이 표에 연결한다.

12월 9일의 합류 커밋, 남은 제품 코드, 중앙 검증 결과는 [최종 코드 합류와 중앙 검증 상태](../EVIDENCE.md#dec09-implementation-followup)에 기록한다. 웨이브 표는 착수 조건을 정한다.

13·22의 현재 합류와 실제 잔여는 [main 기준 현재 판정](../REMAINING.md#dec11-current-13-22)에 기록한다. 이 페이지의 웨이브 표는 원 배정과 착수 순서다.

| 웨이브 | 병렬 채널 | 다음 인계 |
| --- | --- | --- |
| **W0 · 즉시** | [01 C1 계약](01-c1-contract.md) · [02 Java Bank](02-java-bank.md) · [03 Lexical pack 기준선·원본 실험](03-lexical-pack-experiment.md) · [04 승인 입력](04-signed-inputs.md) · [05 Source 명부 계약](05-source-authority.md) · [06 Query 원 실행 인수](06-query-scope.md) · [07 Semantic 원 후보 인수](07-semantic-product4k.md) | `01` 공용 신원/실패 계약을 `11/12/13`에 전달. `02`/`14` 코드 합류. 중앙의 `02` 두 기본 8 MiB exact 후 `14` 결합 검증. `05` 명부 계약을 `06/15`에 전달. |
| **W1 · 구현** | [11 Store](11-c1-store.md) · [12 SDK/QE](12-c1-sdk-qe.md) · [13 E02/Q 게시와 재생](13-c1-publication-replay.md) · [14 Java paid owner](14-java-paid-owner.md) · [15 독립 Source 복구](15-source-recovery.md) · [16 운영 Catalog](16-operational-publication.md) · [17 I01 전수 매치](17-text-matches.md) · [18 Structural 예산](18-structural-budget.md) | 아래 경계별 선행 조건이 열린 채널부터 시작한다. `03` typed row, `05/06/07`의 소유 구현, `31`의 합류한 CI 회귀는 기존 중앙 배치에 인계한다. |
| **W2 · 통합** | [21 C1 후보와 로컬 절단](21-warm-delta-acceptance.md) · [22 조건부 pack 후보](22-lexical-pack-cutover.md) · [15 J02 FULL 복구](15-source-recovery.md) · [16 무서명 운영 재생](16-operational-publication.md) · [07 J06 ANN4K/4K](07-semantic-product4k.md) · J01/J04 공개 합류 [06](06-query-scope.md) [17](17-text-matches.md) [18](18-structural-budget.md) | 각 후보에서 실제 caller·독립 oracle·중단/재개를 판정하고, 성공한 경계만 W3에 전달한다. |
| **W3 · 승인 설치** | [21 IFX150/SDK/Watch](21-warm-delta-acceptance.md) · [22 pack 선택 후보의 signed 비용](22-lexical-pack-cutover.md) · [31 signed 제품·절체·운영](31-release-operations.md) | 요청/제품별로 [04](04-signed-inputs.md)의 입력을 결속한다. 기본 출하 계약, C1 writer 활성화, 조건부 pack 채택은 각각 판정한다. |

## 착수 조건과 합류 순서

| 산출물 | 준비와 합류 시점 |
| --- | --- |
| **C1** | `01`의 계약 리뷰가 `11/12/13` 병렬 착수 조건이다. 구현 후 소유 테스트와 `21` W2 검증을 수행한다. `11`은 소비자 포트와 fixture를 먼저 주고, `12`는 그 권위로 SDK 소비를, `13`은 기존 게시 단계별 재생을 합친다. W3 `21`은 W2 결과와 `04`의 해당 승인 cohort를 받는다. |
| **Bank / paid owner** | 02 Product·스택 수리와 14 paid owner API는 합류했다. 중앙은 02의 기본 8 MiB map·header 기준을 먼저 확인하고 14 결합 동결에서 오너 10개와 Bank 2개를 판정한다. Java 인수는 실행 결과를 21에 연결한다. [현재 상태](14-java-paid-owner.md) |
| **Source / 검색** | `05`의 공유 명부 계약은 [ADR-0066](../../../../../semantica-codegraph-v2/docs/adr/ADR-0066-index-access-keeps-source-and-completion-authority.md#complete-source-observation)에 있고 코덱은 Q main에 있다. [제품 발급](05-source-authority.md#dec09-s01-producer-handoff)은 `05/16`의 S 스냅숏·Source CAS와 `22/D01`의 인증된 Q cut 공급이 필요하다. `06/15`는 이를 W2 검색·복구에서 소비한다. `17/18`은 확정 scope/view 계약으로 준비하고 공개 fixture는 `06` 합류 후 실행한다. Q 보호 검색·커서와 S ranked/Release의 남은 중앙 검증은 [06](06-query-scope.md#남은-중앙-일괄-검증)에 있다. |
| **운영 Catalog** | `16`의 관측 경계 조사와 계약은 W0부터 가능하다. 실제 생산자 변경은 관측의 전후 순서를 확정한 뒤 착수하고 `13`은 같은 예약·publication phase를 인수한다. W2 재생에는 둘의 해당 경계가 필요하다. |
| **Pack** | `03` W0 open gate → W1 typed row gate → `22` 구현이다. `22` 게시 통합은 `15`의 D02 계약을 소비한다. C1과 pack을 같은 배포 후보에 넣을 때 두 절체를 격리 후보에서 각각 증명한 뒤 같은 SourceCut에서 결합 검증한다. Pack 중단은 해당 후보의 선택만 종료한다. |
| **설치** | `04`는 기존 승인 입력을 회수한다. `31`의 남은 구현은 승인 대상의 C-04·P11 운영 연결이다. 제품 제거 이후 유지 테스트는 [기존 출하 증거 절차](31-release-operations.md#retained-test-evidence)를 따른다. P07·signed 입력은 해당 W3 실행의 조건이다. 최신 승인된 후보가 필요한 시점은 W2의 제품별 합류 뒤다. |

## 공용 쓰기 경계

- Source 명부 발급은 [05 단일 인수표](05-source-authority.md#dec09-s01-producer-handoff)를 사용한다. `12/16/13/22`는 자기 경계만 연결하고 `06/15`는 발급된 동일 cut을 소비한다. 기존 scanner·codec·backend와 중앙 요청을 인수한다.
- `01`이 versioned C1·terminal 신원과 거절 계약을 소유한다. `11`은 Store/권위 pin·과거 reader lease·게시 세대 GC를 단일 소유한다. `13`은 E02/Watch/Q terminal·재생에서 인증된 Source/ACK와 보유해야 할 cut을 공급하고, `12`는 SDK/QE에서 11의 기존 포트를 연결한다. [Store 인계와 합류 기준](11-c1-store.md#store-reader-소유권과-인계) 공용 wire 수정은 한 패치로 통합한다.
- `02`는 Java 초기 Product handoff, `14`는 QRA/PTA paid owner 계약을 맡는다. 공용 SDK는 두 소유 변경을 main에 보존했다. [코드 종료·중앙 인계](14-java-paid-owner.md#dec09-java-paid-owner-handoff)에서 남은 실행과 재개 조건을 확인한다.
- Q Lexical/Runtime 합류는 `06`이 scope 함수부터 적용한 뒤 `03` pack reader, `17` match scan/page, `18` Structural admission/encode를 각 소유 심볼로 적용한다. Q Catalog/selection은 D01 조율자가 `13` 게시/terminal hunk, `15` old-root/selection hunk, `22` location·reclaim hunk 순으로 반영한다. 독립 파일·fixture는 병렬 작업할 수 있다. 동시에 같은 함수나 wire를 바꾸는 채널은 먼저 타입·변경 hunk를 해당 합류자에게 넘긴다.
- `21`은 통합 검증 입력과 결과를 관리한다. 실행 입장과 Q `Justfile`/`scripts/cargow`·S QBC 운영 권한은 **빌드 큐 관리 통합**으로 인계됐으며 사용자 실행 보류를 적용한다. 재개 승인 후에도 빌드·런타임·벤치는 합산 최대 **2개**, 동일 target·설치·측정 슬롯은 직렬이다. [실행 큐 인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/handoff-01a26233.json) · [현재 실행 권위](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-CENTRAL.json) 각 레인은 공용 큐로 검증 요청과 결과만 주고받는다. 후보 commit/tree, selector, 본문 수·exit 및 첫 실패를 원 요청에 남긴다. [12월 9일 main 인수 판정](../EVIDENCE.md#dec09-main-intake)

## 이전 범위 인수

R01/R02/R07/R12 → `05/06`, R03/R14 → `15`, R04/R17 → 기존 J03 국소 검증·`13/16`의 영향 경계, R05/R16/R18 → `03/06/17/18/31`, R06/R08/R09 → `01/02/11–14/21`, R10/R13 → `07`, R11/R15 → `04/31`. P01/P02는 `03/22/31`의 성능과 제품 부하로 인수한다. `quanta-codeagent-v3`의 현재 제품 경로는 자체 index/VectorStore를 사용하며 이번 S/Q SDK 계약의 직접 소비자가 확인되지 않았다. [이관 근거 및 이전 판정](../EVIDENCE.md)
