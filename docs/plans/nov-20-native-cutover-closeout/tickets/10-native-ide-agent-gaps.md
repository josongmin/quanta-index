# 10 · Native IDE·에이전트 기능 수락

10.2의 심볼 정의 제공 여부가 미결이다. 원문 매치와 저장소별 오버레이의 승인 설치 수락은 아래 기존 티켓을 사용한다. 기본 검색은 [09](09-native-search-gaps.md)가 맡는다.

## 진행 기록

11월 24일 계약·엔진·SDK 통합과 동결 기준의 검증 결과는 확정 소스에 보관한다. [이전 원장](https://github.com/josongmin/quanta-index/blob/ff2fe946625827413f025b0a929d31f22cbd2508/docs/plans/nov-20-native-cutover-closeout/tickets/10-native-ide-agent-gaps.md#진행-기록)

## 10.1 · 원문 매치 위치를 이어 읽기

공용 Matches의 런타임 dispatch와 SDK·CLI가 main에 있다. 원문 byte 범위와 같은 뷰·Source 신원에 결속한 페이지 계약, regex 과금 및 취소를 구현했다. 승인 설치의 보호 조회 권한·전 페이지 수락과 현행 exact-path 회귀는 [I01](../../nov-24-native-enhancement/tickets/I01-match-occurrences.md)에서 이어간다. [공용 dispatch](../../../../crates/quanta-index-searchd-runtime/src/native_dispatch.rs#L422) · [공개 SDK](../../../../crates/quanta-index-sdk/src/lexical.rs#L377) · [CLI](../../../../crates/quanta-index-searchctl/src/native/matches.rs)

## 10.2 · 심볼 정의 검색의 Native 대체 또는 퇴역

현행 Native Text는 `symbol.has.name`을 명시적으로 거절한다. 구 Quanta Symbol 조회는 [04](04-maintained-test-migration.md)의 고정 old-Q 데몬 테스트에서 유지된다. 11월 24일 데몬 회귀는 같은 뷰가 일반 문자열 검색에 응답하고 SDK와 raw 요청이 Symbol을 거절해도 세션이 유지됨을 확인했다. 현행 SDK는 실행할 수 없는 질의 형태를 `UnsupportedCombo`로 분류한다. [기존 데몬 회귀](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/symbol_refusal.rs) · [현행 SDK 분류](../../../../crates/quanta-index-sdk/src/native_uds.rs#L4215)

- [ ] **10.2a 결정.** 생산자가 보증한 이름·종류·원문 범위와 Source 신원을 Native에 연결할지, 명시적 거절과 기존 분석 경로를 정식으로 유지할지 결정한다.
- [ ] **10.2b 수락.** 제공 시 두 repo의 동명 심볼과 DELTA의 삭제·이동을 독립 심볼 목록으로 대조한다. 퇴역 시 공개 SDK·CLI의 거절 안내와 대체 경로를 확인하고 04·06의 퇴역 목록에 기록한다.

기존 TEXT 오너와 Semantica 심볼 생산자가 [I02](../../nov-24-native-enhancement/tickets/I02-symbol-definitions.md)에서 추적한다.

## 10.3 · 오버레이의 저장소별 경로 식별

로컬 동결에서는 저장소별 경로 격리·Source 회수 **17/17**와 Unicode 재시작 **1/1**을 확인했다. 승인 Linux 설치에서 두 repo의 동일 경로, NFC·NFD 원본 경로, publisher 재시작·재제출과 동시 저장 격리 판정은 **NOT_RUN**이다. [로컬 결과](../../dec-8-index-closeout/EVIDENCE.md#i03-overlay-closeout) · [V03 설치 수락](../../nov-24-native-enhancement/tickets/V03-signed-release.md#완료-조건)
