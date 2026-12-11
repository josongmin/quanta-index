# S02 · 생산자 한 파일 편집 DELTA 비용

우선순위 **P0 제품 증분 검증**. Semantica Source 발급·Store·SDK·Watch의 쓰기 경로를 소유한다. Q Native Layered 루트·파티션 증폭은 [P02](P02-layered-delta-cost.md) 소관이다.

## 현황

**12월 11일.** C1 기반 선택 DELTA·ItemIndex 유지 집합과 signed Prepared controller는 S에 있다. 설치 SDK·Watch의 실제 Original 공급→Source CAS→Resume을 연결한 뒤 전체 방문·검증 잔량을 동일 operation으로 판정한다. [설치 호출 경계](../../dec-8-index-closeout/REMAINING.md#prepared-publication) · [ItemIndex 인계](#12월-7일--itemindex-소비-연결)

S `d9a78bd8e95a`의 staged C1은 Facts·디스크의 E02 manifest, durable pointer와 복구에 연결됐다. 준비된 C1 구간의 SDK는 변경 경로 revision을 선택한다. 보호 Store는 stage·HEAD에서 인증 Owner hold를, Warm Java ItemIndex는 유지 집합의 부모 맵을 사용한다. 전체 V1 호환 pin·flat digest, C1 없는 projection, 보호 Store의 논리 index 비용이 남았다. [S E04 코드 판정](/Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/04-warm-delta.md#dec08-e04-code-and-proof) · [INC-01](https://github.com/josongmin/semantica-codegraph-v2/blob/8d3dcd2755013cb13a5d0ac13b39bf7be3a0b406/docs/adr/ADR-0066-index-access-keeps-source-and-completion-authority.md#current-original-source-publication-confirmation)

S01 Wire 제외 회귀의 **1/1**과 과거 비용 **18/18**은 각 동결본의 결과다. E04-03의 `sfix24` SDK 모듈 **5/5**, 디스크 **1/1**이 통과했다. Facts는 후계 `sfix26`에서도 **0/1 실패**였다. 설치 SDK·Watch의 전체 열거 0회와 독립 FULL은 서명 코호트에서 판정한다. [중앙 실행](/Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md#dec07-inc01-central)

`98e9070c6d4`·`6d0590463cb`의 정확한 reopen C1과 hydrate 전 외래 binding 거절을 유지한다. 다음 Source 전환은 E02 게시 계약·Product·Workspace·cold reader가 committed C1 identity를 함께 소비하는 것이다. 전환 전 독립 FULL을 비교 오라클로 쓰고, 전환 시 호환 V1 생산자·소비자를 함께 제거한다. [발급자와 소비자](/Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/04-warm-delta.md#dec07-e04-03-revision-cut)

이전 현황은 Git blob `fc01e83513cff3636b6913d6f0a390613e1f719d`의 동일 섹션에 있다. 구간 SHA-256은 `99bc8aafed77e591e4e4855c1b849f6775397f1b0c8a8ea1d0735ac43365499e`이다.

## 작업 범위

- 연결된 V2 발급의 정확한 predecessor·변경 행과 Source CAS 뒤의 committed manifest·seal을 검증한다. 준비·재시작·ACK 유실에서 미게시 target을 공개 Source head로 오인하지 않는다. Store의 무변경 CAS 대여는 불변 custody를 증명할 때만 전체 검증을 건너뛴다. [기존 단계별 소유](../../nov-23-vendor-retirement/05-integration-and-release.md#warm-delta)
- 설치 경로에서 Store 전체 preflight·inventory와 ItemIndex 유지 행을 실제로 다시 방문하는 구간을 식별하고, 남은 전수 작업을 변경 경로 단위로 좁힌다. C1 기반 ItemIndex의 기존 부모 맵과 signed Store의 인증 hold를 재사용한다. 독립 FULL identity와 손상·외래 hold 거절을 검증한다. [비용 소유 경계](../../dec-8-index-closeout/EVIDENCE.md#q-inc01)
- 동일 operation의 Runtime 발급·pin, Store 준비/커밋, ItemIndex, E02 게시, Q submit/ACK, Watch Latest를 단계별로 계측한다. 기존 Store 관측과 별도로 Runtime·ItemIndex·Q ACK까지 전체 경로 방문과 무관 본문 read/copy/hash/write, 변경 본문 읽기, WAL·sync·지연을 기록한다. 관측 누락은 0으로 간주하지 않는다. [INC-01 계측](../../dec-8-index-closeout/EVIDENCE.md#q-inc01) · [INC-03 비용 입력](../../dec-8-index-closeout/EVIDENCE.md#q-inc03)
- 무관 파일 **1개 × 256 B**, **32개 × 256 B**, **1개 × 16,384 B**의 세 행을 각각 독립 FULL 기준점에서 시작해 같은 한 파일을 편집한다. 경로 수와 파일 크기 영향을 따로 판정한다. Q 객체 재사용 wire 검증과 생산자 Source 본문 재검사는 별도 비용으로 기록한다.

## 수리 절차

1. **연결된 V2 발급의 방문 비용과 게시를 검증한다.** 현행 Source/Cargo와 기존 QBC Wire·Store·SDK 소비자를 같은 후보로 결속한다. Facts·disk 양쪽에서 정확한 predecessor와 변경 행으로 준비한 V2 target이 실제 Source CAS·committed holder·복구까지 이어져야 한다. 기존 V1 데이터의 조회·재생, 다른 holder, 오래된 predecessor, 준비 중 종료·커밋 후 ACK 유실을 검증한다. [INC-01 발급 경계](../../dec-8-index-closeout/EVIDENCE.md#q-inc01)
2. **Store의 warm 전수 검증을 줄인다.** V2 holder의 불변 객체 주소·바이트와 세대 보존 권위를 증명한 경우 변경 경로에만 물리 대조와 inventory 갱신을 건다. 상속 객체의 권위를 복구할 수 없는 경우 기존 검증 경로를 유지하고 별도 케이스로 기록한다. 혼합 포맷 재개방, foreign holder·상속 객체 손상과 동시에 GC가 도는 경우를 기존 Store 회귀로 확인한다.
3. **ItemIndex를 변경 경로로 합성한다.** 이전 ItemIndex에 영향·변경·삭제 경로만 투영한다. import/rename으로 영향받는 유지 경로는 재검증하며, QE가 재사용 권위를 낸 유지 결과만 인수한다. 독립 FULL과 경로·Source·공개 결과를 맞춘 뒤 전수 열거 제거를 Work 카운터로 확인한다.
4. **세 제품 행을 기존 선택자로 실행한다.** SDK 비용 `ifx150-source-v2-single-edit-cost-product-owner`, Watch 비용 `p60-native-watch-warm-zero-full-tree-walk-owner-v11`, 독립 FULL·재시작 `p60-native-completed-watch-process-owner-v11`의 현재 담당 큐를 재사용한다. 세 무관 파일 행 모두에서 변경 본문 1건, 무관 본문 I/O·해시 0 B, Store 검증·경로 열거 0회를 같은 operation으로 확인한다. [소유 선택자와 계측](../../dec-8-index-closeout/EVIDENCE.md#q-inc03)

## 완료 조건

- [x] **코드 연결 범위.** Facts·disk의 준비된 C1 target을 Source manifest·durable pointer·복구에 연결했다. [구현 경계](../../dec-8-index-closeout/EVIDENCE.md#q-inc01)
- [ ] 설치 SDK와 Watch 각각에서 FULL→한 파일 교체·추가·삭제·rename·no-op→DELTA→재시작을 수행한다. 새 Source·C1·공개 검색 결과가 같은 입력의 독립 FULL과 일치하고 이전 뷰도 정확히 읽힌다. [INC-03 제품 본문](../../dec-8-index-closeout/EVIDENCE.md#q-inc03)
- [ ] 세 비용 행 모두에서 warm 전체 경로 열거 **0회**, Store 전체 본문 검증 **0회**, 무관 본문 read/copy/hash/write 각각 **0 B**, 변경 본문 읽기 **1건**을 동일 operation으로 입증한다. 기존 소스에서 남은 전체 검증을 제거하지 못하면 미충족으로 기록한다. cold 최초 구축·복원은 별도 분모다.
- [ ] 응답 유실과 재시작에서 같은 attempt·operation·root·Source cut·V9 ACK를 복구하고 Source CAS와 Q 논리 Submit의 중복을 허용하지 않는다. 현행 signed 제품 본문이 없으면 `NOT_RUN`을 유지한다. [기존 절단·멱등성](../../nov-23-vendor-retirement/05-integration-and-release.md#warm-delta)

## 의존·인계

[INC-01](https://github.com/josongmin/semantica-codegraph-v2/blob/8d3dcd2755013cb13a5d0ac13b39bf7be3a0b406/docs/adr/ADR-0066-index-access-keeps-source-and-completion-authority.md#current-original-source-publication-confirmation)·[INC-03](../../dec-8-index-closeout/REMAINING.md#integration-validation)의 기존 Semantica/E02/NC-F owner와 exact 본문을 재사용한다. [S01](S01-corpus-reconciliation.md)의 완전 코퍼스·Source cut을 입력받는다. Q Native 내부 write/read amplification 수치와 개선은 [P02](P02-layered-delta-cost.md)에 인계하며, 동일 서명 설치본의 영속 장애 절단은 [D01](../../dec-8-index-closeout/REMAINING.md#independent-ack8)에 인계한다.

### 12월 7일 · ItemIndex 소비 연결

S02의 C1 변경 집합은 E04-04의 Source 근거다. S Runtime/QE는 exact Product 부모에서 인증한 유지 행을 공유하고 Fresh V9는 변경·삭제·rename만 저장한다. signed SDK·Watch 재개방이 base ACK·CAS를 검증해 목표 세대를 복원한다. 제품 본문은 **NOT_RUN**이다. [S E04-04](/Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/04-warm-delta.md#dec07-e04-itemindex-custody-audit)
