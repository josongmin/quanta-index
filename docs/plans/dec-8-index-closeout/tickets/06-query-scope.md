# 06 · 제품 repo/revision 검색

[합류한 보호 검색·커서 계약](../../../adr/NOV-07-001-native-index-execution-and-custody.md#protected-repository-search-and-rank-continuation) · [이전 티켓 복구](../../../ARCHIVE-INDEX.md#2026-12-10-q02-protected-scope-compaction)

## 남은 코드 · 05 제품 입력 대기

1. **05·12·16·D01**이 첫 FD부터 전체 worktree·Git 입력을 보유하는 제품 스냅샷으로 명부를 발급한다. Btrfs topology v3는 **READY_STATIC · 본문 0**이며 승인 호스트의 전체 입력과 SDK/Watch 연결이 필요하다. Q Runtime에는 조건부 precommit 포트가 합류했다. 실제 provider가 같은 게시 시도의 보유권과 비공개 `SourceCut`을 인증해 공급해야 한다. [Btrfs v3 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-05-s-product-snapshot-topology-intake-v3.json) · [Q 공급자 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-22-selected-native-precommit-main-batch-input-v1.json)
2. **06**은 읽기 ticket의 `SourceCut::input_context_digest()`와 독립적으로 인증한 명부 digest·repo·revision·정책으로 `reopen_v1`을 호출한다. 인증된 repo/revision 범위를 witness 본문 읽기·`matched`·top-k 전에 적용한다. SDK와 Runtime의 새 cursor를 view·cut·repo/revision·query·lease에 결속한다. [05 인계 계약](05-source-authority.md#제품-입력-인수와-공개-순서) · [검색 입장](../../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport/page.rs)
3. **06**은 같은 상대 경로의 두 repo에서 정상 결과·count·continuation을 대조한다. 누락·외래·철회된 권위, 변경된 revision·query·lease는 typed refusal과 부분 DATA 0으로 판정한다. `SearchText`·`SearchTextPage`의 미지원 조합은 입장에서 거절한다. Matches와 DSL/Structural, Semantic, History의 계약 소비 또는 거절은 각 오너가 확인한다. [17 Matches](17-text-matches.md) · [18 Structural](18-structural-budget.md) · [15 복구](15-source-recovery.md)

## 남은 중앙 일괄 검증

| 범위 | 입장 조건과 완료 기준 |
| --- | --- |
| Q 기존 보호 API | 기존 정확 selector 3개, 본문 **0/3 · NOT_RUN**. 원 동결에서 3/3과 exit 0을 확인한다. Linux 미착수·입장 불가일 때 기존 macOS 대체 요청만 사용한다. [원 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-06-main-scope-exacts-v1.json) · [macOS 대체](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-06-main-scope-exacts-mac-fallback-v2.json) |
| Q witness·path cursor | 기존 witness 비용 3개와 path cursor artifact 3개, 본문 **0/6 · NOT_RUN**. 각각 등록된 동결에서 3/3과 exit 0을 확인한다. [Witness 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-06-q02-witness-utf8-hardening-batch-v1.json) · [Path cursor 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-06-path-cursor-artifact-early-batch-v1.json) |
| Q owner cursor·SDK query | exact 4개, 본문 **0/4 · NOT_RUN**. 기존 동결의 owner·overlay 3개는 artifact 단독 변조 거절, witness 본문 0회와 정상 순위를 확인한다. SDK 1개는 `07b6d271b` 후계로 교체해 질의나 명시한 Text instance가 다르면 소켓 조회 전에 `CursorContextMismatch`인지 검사한다. [기존 정적 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-06-text-owner-and-sdk-cursor-batch-v1.json) · [SDK 후계 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-06-sdk-configured-instance-early-batch-v1.json) |
| Q CLI cursor | exact 1개, 본문 **0/1 · NOT_RUN**. 한 페이지에서 받은 커서로 질의만 바꾸면 소켓 없이도 `CursorContextMismatch`와 stdout 0을 확인한다. 정상 커서는 새 CLI client에서 같은 view의 다음 파일을 반환한다. 중앙 정적 인수 완료. [중앙 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-06-cli-cursor-admission-batch-v1.json) |
| S ranked·File Release | ranked 1개와 Release 2개, 본문 **0/3 · NOT_RUN**. `--locked` 동결 S/Q/G에서 같은 세션의 ACK·해제 동작과 3/3·exit 0을 확인한다. 실제 서명 설치에서의 pin 반환은 별도 acceptance다. [S 후계 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-06-s-ranked-release-repaired-main-intake-v1.json) |
