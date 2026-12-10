# 03 · Lexical Source pack 실험과 typed row 판정

03은 첫 페이지 W0 공개 검증과 W1 typed row 실험을 소유한다. 합류한 reader·객체 신원·FD 입장·open 분모는 [Native custody ADR](../../../adr/NOV-07-001-native-index-execution-and-custody.md#experimental-sourcerecord-pack-reads)에 있다. 후보별 수정과 과거 Q03 물리 비용은 [압축 전 원문](../../../ARCHIVE-INDEX.md#2026-12-10-q03-lexical-pack-compaction)에서 복구한다.

<a id="dec09-q03-first-runtime"></a>

## W0 · 남은 비교

공개 raw reader와 8개 경로는 Q main `1de1498fb`에 합류했다. 독점 물리 exact 두 건은 **VERIFIED 2/2/2, exit 0**이며 Source open은 loose **16,389회**, raw **130회**, 허용 상한 **3,277회**다. 완료된 계약과 중앙 증거는 [Native custody ADR](../../../adr/NOV-07-001-native-index-execution-and-custody.md#experimental-sourcerecord-pack-reads)에 있다.

아래 네 범위의 fixture와 byte-cap plumbing은 `1de1498fb`에 합류했다. 현재 로컬·원격 main의 8개 소유 blob을 중앙 동결 `c9589a40d`와 대조했다. 기존 중앙 입력은 **READY_STATIC 0/0/0**, 본문과 비용 판정은 **NOT_RUN**이다. 이후 실행 승인 시 해당 main 소스에서 동결한다. 삭제된 선행 checkout과 overlay는 원 이력 복구용이다. [중앙 checkout 정리 기록](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-03-retire-predecessor-worktrees-custody-v1.json)

| 범위 | 판정 조건과 기존 입력 |
| --- | --- |
| 질의 matrix | sparse 4,097/8,194/16,388, cache 0과 양수의 4,096/4,097 경계, Native 희소·공통어·repo·phrase·regex 및 CodeSearch Literal을 비교한다. 같은 view에서 FULL 결과·DF·순위 비트와 첫·다음 페이지의 전체 cursor를 대조한다. 혼합 repo는 A를 고정하고 B만 늘린다. [cursor 포함 matrix 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-03-w0-query-matrix-cursor-input-v2.json) |
| 게시 중 pin | 읽기 세션의 view와 SourceCut을 고정한 상태로 게시를 진행해 결과·오류 순서와 종료 후 FD·pin·memory 반환을 확인한다. [기존 pin 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-03-w0-pinned-publish-input-v1.json) |
| pack 크기 | 기존 64/128/256행과 128행의 1 MiB·4 KiB cap을 비교한다. cap은 header·slot entry·canonical wire를 합산하며 pack 수·크기를 해당 open/warm 로그 SHA에 결속한다. [cap 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-03-w0-byte-cap-input-v1.json) |
| warm | cache 0, 진단 off, 동일 장치에서 A/A 동일 root 후 A/B 별도 root를 비교한다. 블록별 예열 2회, fresh session, 교대 최소 5쌍과 arm·질의군당 timed 1,000회다. SDK 페이지 p50/p95/p99, timeout·거절·큐 대기와 장치 읽기·pressure·swap·RSS·FD를 기록한다. 장치 cold와 동시 게시를 별도 구간에 둔다. [warm 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-03-w0-warm-root-pair-input-v1.json) · [최신 layout 집계 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-03-w0-warm-layout-v5-input-v1.json) |

동결에는 Q tree·lock·feature·release flags, 소비 버전, CPU·메모리 한도, root inode·장치, LayeredV2 recipe와 `text_order_memory_bytes`를 남긴다. 추가 물리 I/O는 Source 명부·ViewRef·SourceCut·root witness를 결속하고 완료 syscall을 요청 창에 귀속한다. [파일 I/O 집계 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-03-w0-bound-file-io-profile-input-v1.json)

## W1 · 같은 pack의 typed row gate

현재 동결은 `596b2d62d` (tree `7672d6a163b9`)의 소유 10경로다. 준비 단계에서 canonical SourceRecord를 엄격히 해석하고 manifest에 원본 extent·ObjectRef·body edge·typed row digest를 결속한다. 방문마다 wire와 등록 정보를 인증한다. Scope와 결과 경로가 필요 없는 경우, 필수 양의 Literal anchor 밖 Source는 먼저 인증한 뒤 사용하지 않는 record 복사를 생략한다. 일반 loose JSON fallback과 path hit에 필요한 소유 복사, FD·pin·memory 반환 계약을 유지한다. [동결 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-03-gate-deferred-literal-copy-elision/frozen-narrow-exact-input.json)

| 범위 | 중앙 결과 |
| --- | --- |
| 대상 정확성 | 필수 Literal 조건과 258-Source SDK exact 합계 **VERIFIED 2/2/2, exit 0**. 같은 view의 loose·typed path hit와 anchor 밖 첫 손상 거절, FD·pin·memory 반환을 확인했다. [종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-03-gate-deferred-literal-copy-elision/narrow-terminal.json) |
| 보호 회귀 | 직접 영향받는 exact 3건을 재실행했다. 새 exact 총 5건과 선행 결과 22건을 결속한 회귀 종단은 **VERIFIED 27/27/27, exit 0**이다. [종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-03-gate-deferred-literal-copy-elision/arm64-regressions/terminal.json) |
| 공개 SDK·CLI와 물리 open | 같은 ARM64 release ELF `6ecd503df305…`의 16,388-Source 공개 exact **VERIFIED 1/1/1**과 독점 물리 pair **VERIFIED 2/2/2**, 각각 exit 0. Source JSON decode는 첫 path·문서에서 loose **16,386·16,388회**, typed **0·0회**다. 같은 ViewRef·SourceCut·Source 명부에서 loose **16,389 open**, typed **130 pack open·0 loose Source open**, 허용 상한 **3,277**이다. [공개 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-03-gate-deferred-literal-copy-elision/arm64-public-diagnostic/terminal.json) · [물리 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-03-gate-deferred-literal-copy-elision/arm64-fenced-physical-pair/terminal.json) |
| 비계측 warm | 호스트 process census의 `ps` 8초 타임아웃으로 독점 관측이 끊겼다. 26블록에서 중단했으며 **FAILED 1/1/0, exit 137**이다. 이 동결의 성능 판정은 **NOT_RUN**이다. 선행 두 동결의 완주 p95 짝비는 **0.844785**, **0.811512**로 각각 상한 **0.80**을 넘었다. [중단 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-03-gate-deferred-literal-copy-elision/arm64-fenced-warm-abba/terminal.json) · [manifest 후계 성능 집계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-03-gate-typed-manifest-binding/arm64-fenced-warm-abba/warm.json) |

## 현재 담당과 다음 결정

- **중앙 검증**은 사용자 지시에 따라 warm 재실행 예약을 입장 전에 철회했다. 재실행은 **NOT_RUN 0/0/0**이며, 기존 물리 통과와 warm 실패 영수증을 보존했다. 새 승인 후 기존 `DEC8-03-gate`와 같은 ELF로 warm에만 입장한다. 입장부터 종료까지 독점을 관측하고, 40블록·4,000회 성공·거절과 deadline 초과 0건을 확인한다. typed/raw SDK p95 짝비 중앙값은 **0.80 이하**이고 A/A 최솟값보다 낮아야 한다. [중앙 중단 확인](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-03-user-hold-runtime-code-only-v1.json) · [기존 게이트 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-03-gate.json)
- **03**은 warm 통과 후 실제 Q 원격·로컬 main과 소유 10개 blob, 공용 `text_query.rs`, `Cargo.lock`을 대조하고 이 범위만 합류한다. 원 후보는 `refs/archive/dec11-lane03/w1-main-deferred-literal-copy-elision`에 보존했다. 03 로컬 작업본과 브랜치 정리는 끝났으며 중앙 소유 checkout은 검증 입력으로 보존한다. [후보·원문 복구](../../../ARCHIVE-INDEX.md#2026-12-10-q03-lexical-pack-compaction)
- **22**가 영속 포맷과 제품 절체를 소유한다. W1 warm 판정과 release 재현성 확인까지 W2 착수는 보류한다. FULL·1-file DELTA·16-layer compaction의 임시 쓰기와 공간 증가는 [P02](../../nov-24-native-enhancement/tickets/P02-layered-delta-cost.md)가 판정한다.
