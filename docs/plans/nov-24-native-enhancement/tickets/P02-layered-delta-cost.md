# P02 · Native Layered DELTA 쓰기 증폭

우선순위 **P1 계측·병목 확인**, 비용 개선은 실측으로 위치를 정한다. Source 생산자의 전수 검증은 S02 소관이다.

## 현황

이 티켓은 Layered DELTA·compaction의 실제 물리 쓰기 수용을 소유한다. 읽기 측정·제품 layout 선택·조건부 포맷 변경의 착수 판정은 [Pack 착수·검증](../../dec-8-index-closeout/REMAINING.md#pack-cutover)에 연결한다.

### 12월 11일 · 첫 Q 단독 Layered V2 Off

**중앙 후계 `aa9202d72`.** 재시작의 선택적 rank 결과와 최종 drain 오류를 처리하는 match arm의 타입을 수정했다. 이전 `5201a0467` 요청은 시작 0건에서 기존 큐의 같은 두 Rust exact를 후계에 결속했다. 현행 Rust 종단 **NOT_RUN**, 승인 Linux XFS 입장 **BLOCKED**와 Small Off 본문 **0건**을 유지한다. [중앙 재결속](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-P02-small42-layered-off-main-successor-v2/rust-rebind-central-authorization.json)

**동결 실행 계약.** P02는 중앙 Rust exact 2건 뒤 Small 16파일·seed 42·Layered V2·Off 한 회차로 진행한다. 승인 Linux XFS writer에서 FULL→한 파일 교체→frontier-only no-op→삭제→재시작을 실행한다. 교체 직후의 16파일과 재시작 후의 15파일을 각기 독립 FULL에 대조한다. 두 결과의 경로·순위·BM25 점수 비트·owner/Source 신원 지문을 v3 증거에 각각 기록한다. 독립 FULL과 대조용 조회의 시간은 단계별 시간에서 분리한다. 중앙 writer 입장은 승인 Linux XFS 프로젝트·검증 소켓·quota 및 lease 입력 부재로 **BLOCKED**, Small Off 본문 0건이다. Rust exact는 별도 중앙 결과를 기다린다. [동결 실행 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC11-P02-small42-layered-off-main-successor-v2.json) · [writer 입장 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-P02-small42-layered-off-main-successor-v2/runtime-admission.json) · [실행 계약](../../../../tools/benchmark/retrieval/README.md#native-delta)

새 관리형 캡처가 DELTA 계측 없이 통과하던 경로와 단면 순위만으로 양쪽 결과 일치를 기록하던 경로를 닫았다. Python 캡처·프로필·ingest fixture는 **596 통과, 2 skip, 5 제외**였다. 제외는 interrupt 실행 경로이며 skip은 prebuilt fixture의 관리형 빌드 영수증 범위다. 과거 후보 `50d9706bd`는 독립 FULL quota 누락으로 입장을 보류했다. 배치, rename, compaction 경계와 장치 I/O는 단일 Small Off의 수용 범위 밖이다. [과거 후보 보류 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC11-P02-small42-writer-admission-hold-v1.json)

SourceAdvance의 canonical 빈 mutation에서 이전·새 Text cut이 같으면 Tree `plan`은 `Reuse`로 `prepare`를 건너뛴다. Kernel·SQLite·FileObjectStore 회귀에서 이전 pin의 BM25·Literal·FileMap 결과와 멤버 객체 접근 0을 확인했다. Segmented·Layered는 `prepare`에서 이전 루트를 읽고 Source cut과 논리 commitment를 인증한 뒤 같은 artifact를 재사용한다. 같은 attempt의 `AuthenticatedReuse`는 재검증 없이 봉인된다. 빈 mutation의 설치본 물리 I/O는 `NOT_RUN`이다. 비어 있지 않은 DELTA는 이전 루트 행 전체를 읽고 새 루트를 인코딩하며, 조건에 따라 파티션을 압축하거나 나눈다. 관리형 객체 재사용에도 기존 wire 검증 I/O가 발생할 수 있다. [Tree plan](../../../../crates/quanta-index-lexical/src/native/text.rs#L14920) · [Segmented 재사용](../../../../crates/quanta-index-lexical/src/native/text.rs#L14966) · [Layered 루트 읽기](../../../../crates/quanta-index-lexical/src/native/text_segment/build_v2.rs#L104) · [로컬 no-op 결과](../../dec-8-index-closeout/EVIDENCE.md#q-inc03)

LayeredV2는 출력 루트에 최대 4,096행을 먼저 예약하던 경로를 제거했다. FULL은 봉인된 segment 수만큼, DELTA는 기존 파티션 수와 변경 건수로 계산한 분할 상한만큼 예약한다. 루트·경로를 저장하기 전에 이전 행과 segment 임시 버퍼를 반환한다. 파티션 행 상한 모델은 **29,537개 사례 통과**. 4 KiB 메모리로 빈 루트를 준비하고 메모리를 반환하는 회귀와 기존 두 segment의 오버레이·regex·이어 읽기는 Nextest `0c0cf6ff-fdcd-4b6a-a393-425ad6121704`에서 **2/2 `VERIFIED`**. 비어 있지 않은 DELTA의 설치본 물리 I/O는 `NOT_RUN`이다. [루트 메모리 예약](../../../../crates/quanta-index-lexical/src/native/text_segment/build_v2.rs#L561) · [저메모리 회귀](../../../../crates/quanta-index-lexical/src/native/text.rs#L1913)

## 작업 범위

- Q 단독 `causal_cost_capture --native-text-layout segmented-layered-v2`가 같은 Text 레이아웃을 데몬 설정과 게시 프로필에 적용한다. 고정 seed의 FULL→한 파일 DELTA→no-op→삭제→이전 뷰·재기동 조회를 기록한다. 리플레이는 Layered 레이아웃이나 format ID가 누락 또는 불일치하면 거절한다. 현 변경의 Rust·데몬 본문은 **NOT_RUN**이다. [실행 입력](../../../../tools/benchmark/retrieval/README.md#layered-v2-single-file-delta)
- 로컬 제품 프로세스의 Layered FULL→PATCH·고정 뷰·재시작과 16개 레이어 compaction은 Nextest `be7bdfd8-8884-456d-9316-74656122f712`에서 **2/2 `VERIFIED`**다. 12월 3일 05:34 KST 로컬 제품 fixture로 마지막 pin 해제 뒤 기존 segment·posting 파일 회수도 **1/1, exit 0**을 확인했다. 서명 설치본의 물리 I/O와 pin 해제 뒤 회수는 열린 상태다. [FULL·PATCH·재시작 로그](/Users/songmin/Library/Caches/quanta-index/native-layered-delta-reopen.cqLlrL/nextest.log) · [마지막 pin 회귀](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/segmented_layered.rs#L897) · [회수 로그](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/p02-last-pin-baseline.pZfwhW7O/exact.log)
- 이전 루트 읽기, 파티션 로드, 파티션 manifest 저장, 자동 compaction을 구간별로 기록한다. Native ingest 보고서는 V5 trace의 Work 사용량과 구간별 Catalog 확인 완료 CAS 재사용을 집계한다. 같은 객체가 여러 구간에 속할 수 있으며, 재사용 경로에도 임시 객체 쓰기가 발생할 수 있다. 보고서·타임라인·캡처 **829건 통과**, 관리형 빌드 증명이 필요한 2건 건너뜀. 16-layer 제품 trace와 서명 설치본의 물리 디스크 I/O 실행은 `NOT_RUN`이다. [Layered 루트와 파티션](../../../../crates/quanta-index-lexical/src/native/text_segment/build_v2.rs#L104) · [제품 trace 회귀](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/segmented_layered.rs#L1213) · [재사용 집계 회귀](../../../../tools/ci/tests/test_causal_cost_native_ingest.py#L164) · [테스트 결과](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/p02-reuse-final.dIxYl7Lm/junit.xml)
- Native build의 루트·파티션·posting·성공한 객체 reuse·압축 비용을 나눈다. 기존 계측으로 읽기·쓰기 바이트, WAL, sync, 피크 디스크와 게시 지연을 함께 기록한다.
- 1·100·1,000파일 변경과 반복 단일 편집, 동일 본문 rename, compaction 경계를 비교한다. Tree `plan`의 재사용과 Layered `prepare`의 이전 루트 인증 비용을 각각 측정한다. 직접 빈 builder 호출은 내부 비용 비교에 사용한다. 고정 변경량에서 파티션 수를 키운다. 집계는 S02의 생산자 Source I/O와 구별한다. [직접 빈 patch 잔여](../../dec-8-index-closeout/EVIDENCE.md#q-inc03)

## 완료 조건

- [x] **로컬 Tree no-op 범위.** canonical 빈 mutation의 `Reuse`, core 객체 접근 0, 이전 pin의 결과 동등성을 집중 회귀에서 확인했다. [원 회귀](../../dec-8-index-closeout/EVIDENCE.md#q-inc03)
- [ ] 빈 patch와 비어 있지 않은 patch의 Text 루트·파티션·객체 read/write/sync 비용을 계측한다. 정상 경로에서 Tree `Reuse`와 Layered `AuthenticatedReuse`가 적용되는지도 확인한다.
- [ ] 루트 크기·레이어 수·재사용 수에 따른 비용을 실제 실행으로 제시하고 지배 경로를 확인한다. 변경량에 비례한다는 주장은 해당 측정이 있는 범위에서만 한다.
- [ ] 수리 후 독립 FULL과 Source·점수·순위가 동일하고 고정 뷰, 재시작, 기존 compaction·회수 계약이 통과한다. [기존 제품 검증](../../nov-20-native-cutover-closeout/tickets/07-product-qualification.md)

## 의존·인계

TEXT의 layered build와 전용 계측을 소유한다. [S02](S02-single-edit-delta.md)와 데이터 준비는 병렬 가능하다. Object/Catalog 영속화 변경이 필요하면 [D01](D01-durable-recovery.md)이 해당 파일을 소유한다. 동등 기능 비교 입력과 단계를 [V02](V02-zoekt-comparison.md)에 인계한다.
