# 31 · 남은 CI·서명 릴리스 작업

완료된 결정은 [Native 엔진과 퇴역](../../../adr/NOV-12-001-native-query-and-semantic-engine.md#engine-composition-and-retirement), [CI 취소와 paired 실행](../../../adr/NOV-12-002-execution-admission-and-terminal-recovery.md#test-collection-cancellation-and-coverage), [C-04 승인](../../../adr/NOV-23-001-repomap-retirement-and-source-custody.md#c04-candidate-and-selected-peer), [P11 운영 증명](../../../adr/OCT-05-004-cost-capacity-and-qualification-boundaries.md#operational-actions)에 기록한다.

<a id="12월-9일-감사"></a>
<a id="dec09-release-code"></a>

## 남은 구현

| 작업과 담당 | 착수 조건 | 연결과 완료 조건 |
| --- | --- | --- |
| **C-04 CAS 후 승인 발급 호출 · C-04/D·04 Root/F** | 유효한 P07 `CURRENT` 또는 승인 후계, 같은 설치의 lease·Q/SQL·승인 controller 진입점과 설치키 계약. 현재 승인 공급 `0/4 BLOCKED`. | S V7의 선택 CAS readback과 FD6를 같은 작업에 묶고, 승인 controller가 기존 Q `approve_selected_install`으로 보호 영수증을 게시한다. 새 Q PID의 BOOT·Source·History와 ACK 유실 재생 시 추가 CAS 0을 retained AST exact로 확인한다. [공급 계약](04-signed-inputs.md) · [S 대기 경계](../../../../../semantica-codegraph-v2/crates/quanta-cli-server/tests/server_socket_daemon_e2e/native_offline_recovery_v1/ast_prepared_v7.rs#L465) · [Q 발급기](../../../../tools/deployment/native_release_approval.py#L302) |
| **P11 운영 어댑터·등록 · D/E08·Root/F** | 승인 Linux 대상, P09 및 같은 P10 릴리스 ELF에 결속된 paired 영수증, 승인 설치 controller·서명 입력. 운영 3종은 `staged`. | 기존 실행기에 대상별 계약·공개키와 독립 pre/action/post를 연결한다. 설치는 승인 controller, 활성화·복구는 S `daemon native-offline-cutover`를 사용한다. 관측기는 실제 설치 digest, 내구 선택 CAS·ACK·Source/History, 새 Q PID·조회와 복구 결과를 같은 실행에 결속한다. [등록](../../../../tools/ci/proof-authority.toml#L664) · [운영 계약](../../../operator/p11-operational-proof.md) · [최종 자격](../../nov-20-native-cutover-closeout/tickets/08-release-activation.md#release-gates) |

<a id="dec09-release-next"></a>
<a id="일괄-검증-인계와-담당"></a>

## 남은 검증

- **중앙 일괄 회귀 · 31/E08 및 04.** 기존 CI·증거 수집기 29건, P11 54건, C-04 발급기 22건은 선언 수다. P11은 History 유무가 다른 게시·재생 두 건을 추가한다. C-04는 기존 04 선택자에 v2 반환형과 게시 직전 정책 변경 거절을 포함한다. 새 후보 실행은 `NOT_RUN`이며 중앙의 기존 요청과 같은 실명을 한 번만 실행한다. [CI 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-31-landed-main-batch-input-v1.json) · [P11 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-31-p11-history-fixture-overlay-v1.json) · [C-04 반환형 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-31-c04-retirement-receipt-authority-overlay-v1.json) · [C-04·P11 감사 후속 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-31-c04-p11-boundary-audit-overlay-v1.json)

<a id="retained-test-evidence"></a>

- **동일 출하 후보의 유지 테스트 증거 · 31·Root/F.** 승인 Linux에서 기존 04.4 로스터의 대체·보존 126+2를 같은 Q SHA와 실행 환경에 결속한다. 본문 `0/128 NOT_RUN`. 기존 통과 배치를 재사용하고 Lexical·Runtime 원장에 원 ID별 inventory·terminal·source manifest를 연결한다. 정식 shipment 검사는 출하 SHA 기준 원장과 데몬·CLI/SDK 빌드 및 서명 설치를 대조한다. [04.4 정본](../../nov-20-native-cutover-closeout/tickets/04-maintained-test-migration.md) · [정식 검사](../../../../tools/ci/check-tantivy-retirement.py#L1431)

C1 writer는 [21](21-warm-delta-acceptance.md), 조건부 pack은 [22](22-lexical-pack-cutover.md)의 채택 조건을 따른다.
