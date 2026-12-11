# P02 · Native Layered DELTA 쓰기 증폭

우선순위 **P1 계측·병목 확인**, 비용 개선은 실측으로 위치를 정한다. Source 생산자의 전수 검증은 S02 소관이다.

## 현황

이 티켓은 Layered DELTA·compaction의 실제 물리 쓰기 수용을 소유한다. 읽기 측정·제품 layout 선택·조건부 포맷 변경의 착수 판정은 [Pack 착수·검증](../../dec-8-index-closeout/REMAINING.md#pack-cutover)에 연결한다.

### 12월 11일 · 첫 Q 단독 Layered V2 Off

**main 후계.** Q `37c64f546`에 XFS writer 입장, 배치·rename, 구간별 계측 및 두 독립 FULL 검증을 반영했다. 후속 검증기는 새 관리형 캡처에 DELTA 계측을 요구하며 Small Off의 DELTA·FULL 순위와 점수·owner/Source 신원 지문을 양쪽에서 각각 보존해 대조한다. 중앙 한 곳에서만 Rust 집중 검증과 승인 Linux XFS의 Small Off를 진행한다. [실행 계약](../../../../tools/benchmark/retrieval/README.md#native-delta)

**후속 소스 감사.** 원 후보는 Linux XFS writer 입장 입력이 없고 독립 FULL이 quota 없이 기동하므로 중앙에 입장 보류를 인계했다. 이 회차는 **NOT_RUN**이다. 후속 후보 `87a4ad54e`에 XFS 입장, DELTA 배치·rename, 구간별 계측과 두 뷰의 독립 FULL 대조를 반영했다. [중앙 보류 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC11-P02-small42-writer-admission-hold-v1.json) · [후속 감사 원장](/Users/songmin/.codex/worktrees/p02-bench-static-closeout/quanta-index/docs/plans/nov-24-native-enhancement/tickets/P02-layered-delta-cost.md)

Small 16파일·seed 42·Layered V2·Off 한 회차만 중앙에 요청했다. Q 후보 `50d9706bd`의 기존 Native SDK/UDS 경로로 FULL→한 파일 교체→frontier-only no-op→삭제→재시작을 실행한다. 재개한 최종 뷰의 생존 15파일을 같은 실행 파일과 별도 상태 루트의 독립 FULL에 대조한다. 공통 토큰 2개, 삭제 파일·교체 토큰 2개, 생존 파일별 토큰 15개의 전체 히트에서 경로·owner·Source 객체 참조·정렬·BM25 점수 비트를 검사한다. 독립 FULL과 대조용 질의는 주요 단계 시간과 별도로 기록한다. [동결 실행 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC11-P02-small42-layered-off-independent-full-v1.json)

12월 11일 19:53 KST에 중앙 두 슬롯은 기존 Semantica Cargo 빌드와 R05 Linux 재시도에 사용 중이었다. P02 입장·실행 파일이 생성되기 전이라 Small Off와 독립 FULL 판정은 **NOT_RUN**이다. 기존 `delta_event_ack`와 `full_event_ack`는 이전 뷰 조회와 mutation staging을 포함한다. 단일 Off의 단계별 시간은 Small 진단에 귀속한다. 100·1,000파일 배치, rename, compaction 경계와 물리 디스크 I/O는 이 회차 밖에 남는다.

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
