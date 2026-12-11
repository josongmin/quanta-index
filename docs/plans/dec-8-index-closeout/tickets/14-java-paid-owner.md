# 14 · Java preissue와 Native lowering의 단일 paid owner

**코드 합류 · 중앙 일괄 검증 대기.** S main `09305183070`에 paid owner와 실제 QRA/PTA·SDK 호출을 합류했고, `5fc4c6d9a10`에서 v119 fixture를 테스트 전용 경로로 옮겼다. 두 커밋과 [02 Bank](02-java-bank.md) 프레임 수리가 S main `4ff839c5ab6`에 포함된다. 14의 별도 구현·합류 작업은 확인되지 않았다. [14 합류 SHA·tree와 검증 항목](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/lane-14/java-paid-owner-local-main-v2.json)

## 근거와 소유 파일

별도 v119 Native bind의 종전 실패는 `ForeignFunctionEvidence`였다. SDK `b15cd9ed0d6`의 group 재사용 뒤에도 코드는 retained group과 mutable bare evidence를 따로 받았고 공개 issued-parts 조립을 허용했다. `09305183070`이 이를 단일 paid owner로 바꿨다. Bank의 최초 `MissingContext`와 이후 8 MiB 스택 오버플로는 02의 별도 실패다.

기존 정적 요청이 과거 비교 후보로 인용한 S 로컬 브랜치 `codex/dec04-java-sdk-paid-evidence`는 보관 ref `refs/archive/worktree-cleanup-20261210-current/codex/dec04-java-sdk-paid-evidence`에서 원 SHA `05e1434069c`를 복원할 수 있다. 실행 입력과 요청 원문은 기존 동결에 귀속한다. [기존 비교 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-14-java-paid-owner-static-intake-v1.json)

## 합류한 변경

1. QRA 입력을 `Preissued(paid_owner) | Fresh(group)`로 바꿨다. Native는 paid owner에서 group을 얻고, 부착 전에 grant·Current·operation·Parser backing을 대조한다. Fresh 경로는 기존 적법한 group을 전달한다.
2. PTA는 Source read의 scoped 완료 토큰으로 paid owner를 완성한다. 공개 `from_issued_parts_v6`와 `DerefMut`를 제거했고 SDK 제품·fixture 호출을 이행했다.
3. 실패·취소의 typed cause와 partial evidence를 보유하고, payload가 funding보다 먼저 해제되도록 한다. 중복 소비, 외래 Parser backing·Current·operation·grant·group 반례를 추가했다.

**범위 밖.** C1 persisted format, Q wire, Source manifest, Bank 최초 Java pair를 이 티켓에서 변경하지 않는다. preissue를 없애거나 eager rebuild로 대체하지 않는다.

**소유와 인계.** 14의 소유 컷은 QRA 입력, PTA paid evidence, SDK Java capture와 scoped Source 완료에 한정한다. C1 QEO 재수출과 02의 Bank 프레임 수리를 보존해 합류했다. 커밋 훅과 fixture 분리 후 `mixed-language-generation-authority.boundary.v1`은 통과했다. 전체 경계 검사와 컴파일·본문 판정은 미완료다. **중앙 검증 채팅**이 02의 기본 8 MiB 기준을 확인한 뒤 14의 결합 동결에서 오너 10개와 Bank 2개를 판정한다. S `7734877bdcc`가 Java terminal 결과의 보유 위치와 후처리 호출을 바꿨다. Bank fixture blob이 같아도 생산 코드가 달라 이전 동결은 현행 판정에 재사용할 수 없다. 14는 새 영수증의 첫 실패가 자기 코드일 때 수리한다. [중앙 Git 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-CENTRAL.json) [02 일괄 검증 보류](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-02-defer-bank-runtime-for-batch-v1.json) · [14 합류 SHA·tree와 검증 항목](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/lane-14/java-paid-owner-local-main-v2.json)

<a id="dec09-java-paid-owner-handoff"></a>

## 코드 종료와 중앙 인계

14 채팅의 구현·합류 범위는 종료했다. 새 검증에서 첫 실패가 14 소유 코드에 귀속되면 해당 원인만 수리한다.

| 범위 | 코드 상태 | 남은 실행과 담당 |
| --- | --- | --- |
| 02 Bank | 초기 FD Java 인계 `d96f6a8a539`, 프레임 수리 `f5da7efd0738`, handoff 회귀 `941f1ce00b8` 합류 | **중앙**이 기본 8 MiB map·pending-header와 handoff 회귀를 확인한다. 수리 후 기준 두 본문 `0/2 NOT_RUN`. [02 일괄 실행 보류](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-02-defer-bank-runtime-for-batch-v1.json) |
| 14 paid owner | API `09305183070`, 테스트 전용 fixture `5fc4c6d9a10` 합류. 검증 입력 `5fc4c6d9a10` · tree `96f2537d51ea` | **중앙**이 02 기준 확인 뒤 v119·Fresh를 포함한 오너 10개와 동일 API의 Bank 2개를 판정한다. `0/12 NOT_RUN`이며 실행 요청은 아직 제출하지 않았다. [14 검증 입력과 기존 실명](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/lane-14/java-paid-owner-local-main-v2.json) |
| Java Facts | E0283 수정 `d6767d758b8` 합류 | **11·06**이 각각 ordinary 1개와 S root ranked/Release 3개를 기존 중앙 요청에 등록했다. 후계 종단은 미게시다. [11 ordinary 후계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-11-main-v11-after-facts-ordinary-guard-v2.json) · [06 S ranked/Release 후계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-06-s-ranked-release-after-facts-v3.json) |

T07과 14의 v119 실명이 같은 소스·feature·입력에 결속되면 중앙 영수증 하나를 함께 참조한다. 21의 제품 수락은 Java 실행 결과를 인수한다.

## 런타임 수락 조건

- 기존 v119 Native bind와 영향 feature의 QRA/PTA/SDK owner exact를 새 API 후보에서 실행한다. 정상 preissue와 Fresh, foreign Current·operation·Parser/group·grant, 중복 소비·취소를 검증한다. 실패 뒤 evidence/funding 보존과 payload→funding 해제 순서를 실제 반환과 비용 단언으로 확인한다. selected=executed=passed와 exit 0을 명시한다.
- 02의 map/header 두 본문을 같은 API 후보에서 다시 실행해 8 MiB 2/2·exit 0, alias/부분 상태/정확 환급을 유지한다. 컴파일 성공만으로 v119 의미나 Bank 결과를 수락하지 않는다.

근거 [S Bank와 그룹 진단](</Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md>), [QRA 입력](</Users/songmin/Documents/code-new/semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-analysis/src/queries/intraprocedural/production_live_native_lowering_generation_parts_v1.rs>), [PTA evidence](</Users/songmin/Documents/code-new/semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-adapters-pta/src/production_live_native_workspace_generation_v1/original_java_evidence_v1.rs>), [SDK 그룹 전달](</Users/songmin/Documents/code-new/semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/production_live_native_lowering_generation_parts_authority_v1/java_generation_capture_v235.rs>).
