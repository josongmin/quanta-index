# 12월 8일 closeout 검증 근거

[남은 작업](REMAINING.md) · [코드 대조 기준](REMAINING.md#dec11-current-13-22). 판정은 영수증에 고정된 소스·입력에 귀속한다.

<a id="central-inputs"></a>
<a id="pending-product-custody"></a>

| 범위 | 현재 판정 또는 기존 큐 입력 |
| --- | --- |
| 승인 설치 | P07 역할 0/4 · 제품 0/6. 요청한 controller·trust 경로는 확인 시 모두 없었다. Q active-record 합성 회귀는 원 동결 green 7/7이며 진단 tree 두 개를 Git archive에서 복원할 수 있다. 설치 Source 발급자·독립 ACK8 수신기·Store 만료 권위 공급 대기. [P07](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json) · [진단 보존과 경로 확인](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-CENTRAL-active-record-diagnostic-retirement-readback.json) · [Source](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-product-authority-supply-v1.json) · [D01](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-13-d01-independent-protected-ack8-receiver-supply-v1.json) · [Store](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-13-published-retention-membership-supply-v1.json) |
| 01·05 Source | S main의 Btrfs Original lease·Git FD 범위와 첫 FD 요구 조건은 `9ec6c50302b`·`393089f5d26`·`0a93b213cef`에 합류했다. S reserved request와 Q Begin도 정적 통과했다. 제품 발급은 **BLOCKED**, 승인 Linux 본문은 **NOT_RUN**이다. 이전 Q codec 9개 통과는 원 동결에 귀속한다. [S 원 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-01-source-reserved-request-admitted-preflight-v1.json) · [Q Begin](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-01-d01-ack8-exact-begin-preflight-v1.json) · [Original lease](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-ack8-original-snapshot-operation-main-intake-v1.json) · [첫 FD와 기존 검증 큐](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-05-observation-original-mandatory-static-v3.json) |
| 12 SDK·Watch | 기존 정적 요청 27개의 Git tree를 격리 index에서 재현했다. 27개 모두 현행 S main과 패치 경로의 postimage가 다르다. 원 패치·selector와 적용 범위별 후계 관계를 보존했고 요청 결과는 **NOT_RUN**이다. [원 요청별 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-CENTRAL-lane12-historical-preflight-custody.json) |
| 13 직접 Published 응답 | S `74f8b1b53a9`은 첫 staged Submit 직후에도 원 Q 요청 주소와 Source mode를 같은 peer에서 확인한 뒤 완료 증거를 읽는다. 외래 요청은 완료 callback·추가 Submit·Resume 없이 거절하는 Linux 회귀를 추가했다. 정적 포맷·안전 검사는 통과했으며 Rust 본문은 **NOT_RUN**이다. [현행 S 소스와 기존 중앙 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-13-q-resume-pending-reread-supply-v1/source-direct-published-original-request-intake.json) |
| 13·16·22 Prepared | Q `1daeb91eb`과 S `413ac2a6e22`에서 같은 Pending의 op5 참조·op8 원 예약과 승인 전 Q 최초 Product 관측 저장을 대조했다. Q는 디코딩 버퍼에 부과한 메모리 예약을 승인 호출까지 보유한다. 중앙 정적 인수는 selector 5개를 확인했다. 설치 제품은 **BLOCKED**, 본문은 **NOT_RUN**이다. [중앙 정적 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-16-22-prepared-product-approval-outbox-main-supply-v1.json) · [Q 기존 exact 8개](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-16-22-q-pending-product-input-custody-main-supply-v2.json) · [S transport 기존 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-05-16-22-ss-op6-final-reopen-owner-supply-v1/central-existing-transport-exacts-current-main.json) |
| 16·22 설치 승인 경계 | Q `d11d1ab72`의 scope 전달과 S `55255498af9`의 예약 경로 수정이 원격 main에 있다. S는 선택 Q 설정의 SHA-256과 운영 UID를 확인하고 원 예약으로 Q Product 파일을 찾는다. 기존 회귀 3개의 소스 결속은 **READY_STATIC**, 본문은 **NOT_RUN**이다. 설치 controller의 grant·FD 공급과 승인 UID의 Product 파일 접근이 남았다. [현행 정적 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-16-22-selected-q-config-product-approval-main-supply-v1.json) · [기존 재시작 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-22-q-session-hardening-main-batch-input-v1/selected-source-outbox-fixture-main-rebind.json) |
| 22 Current 잠금 인계 | S 격리 후보 `302a729c8e0`의 두 파일을 현재 S main에 격리 index로 재현했다. Current와 manifest를 확인한 뒤 기존 lifecycle·Current 잠금 FD를 돌려주는 소스는 **READY_STATIC**, Linux 단위 본문은 **NOT_RUN**이다. Q의 FD 수신과 별도 스냅숏 보유권을 포함한 설치 인계는 **BLOCKED**다. [S 인계 소스](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-22-s-source-pointer-fd-handoff-supply-v1.json) |
| 15 D02 | 이전 published-only exact 1/1은 원 동결에서 통과했다. 현행 독립 FULL single-read는 정적 통과, 설치 FD6·새 PID는 미실행이다. [D02 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-15-d02-independent-full-single-read-exact-rebind-v1.json) |
| 03 Pack | W1 종합 31/31/30, warm 단독 1/1/0 · exit 137. 완료한 두 비교의 p95 짝비는 0.844785·0.811512였다. [종합 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-03-gate.json) · [warm 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-03-gate-deferred-literal-copy-elision/arm64-fenced-warm-abba/terminal.json) |
| 02·14, 18 | Bank 수리 S 13경로를 원 tree에 재현했다. Q overlay는 보관 패치와 untracked 31개로 복구한다. map·header는 **NOT_RUN**이다. 18 cold 1/1은 원 동결 결과다. [Bank 동결 소스](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/lane-02/central-bank-frozen-source-and-retired-diagnostic-readback.json) · [Structural cold](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-18-protected-structural-first-v6.json) |
| 06·17 보호 검색 | 이전 repository path exact 3/3은 원 동결의 결과다. 설치 Matches는 보호 ticket 발급·캐시 조회 전 검사까지 연결해야 하며 본문은 **NOT_RUN**이다. [보호 경로 판독](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-06-text-owner-and-sdk-cursor-batch-v1/central-protected-matches-ticket-and-cache-order-readback.json) |
| 07 Semantic | 이전 Lance 동결 31/31 · exit 0을 인수한다. 현행 독립 3개와 Off는 별도 실행 입력이다. [Lance 동결](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/07-w1-lance-bound-semantic-compile-bodies-v6.json) · [Off v7](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/07-w2-original-ann4k-product4k-off-v7.json) |
| 21 중앙 | V9 depth **VERIFIED** 1/1/1 · exit 0은 원 동결 결과다. S `413ac2a6e22`의 기존 rename/base·snapshot bit-pattern 4개는 원 테스트 소스와 같은 blob·프로필에 결속했다. 현행 후보 본문은 **NOT_RUN**이다. [V9 원 입력 보관](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-21-v9-ordinary-store-existing-exact-owner-ack8-v9/central-v9-original-source-custody-readback.json) · [현행 소스 결속](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-21-v9-ordinary-store-existing-exact-owner-ack8-v9/central-v9-current-main-four-existing-selectors-source-binding.json) · [사용자 실행 보류](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-03-user-hold-runtime-code-only-v1.json) |

[확정 설계 ADR](../../adr/NOV-07-001-native-index-execution-and-custody.md) · [종료된 워크트리 연결 12개 정리](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-CENTRAL-already-retired-worktree-attachment-custody.json) · [이전 상세 원장](https://github.com/josongmin/quanta-index/blob/cd860e5dce5a0974b6986e5b1e3ab802a202bb2e/docs/plans/dec-8-index-closeout/EVIDENCE.md)

<a id="dec09-implementation-followup"></a>
<a id="q-inc-index"></a>
<a id="q-inc01"></a>
<a id="q-inc03"></a>
<a id="q-nov26-ifx150"></a>
<a id="q-nov26-itemindex"></a>
<a id="q-nov26-ranked"></a>
<a id="q-nov26-scrub"></a>
<a id="q-nov26-store"></a>
<a id="q-release"></a>
<a id="q-role-survey"></a>
<a id="q-tail-survey"></a>
<a id="dec09-main-intake"></a>
<a id="이전-검증-원문"></a>
