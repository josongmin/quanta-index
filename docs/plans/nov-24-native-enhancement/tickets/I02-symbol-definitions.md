# I02 · Native 심볼 정의 탐색

우선순위 **P1**. 정의 탐색을 약속하는 제품 경로의 필수 기능이다.

## 현황

현행 Native Text는 `symbol.has.name`을 `UnsupportedCombo`로 거절한다. D3의 기존 데몬 회귀는 비어 있지 않은 뷰에서 SDK·raw 데몬 거절과 이후 세션 사용을 확인했다. 제공·퇴역 결정은 [10.2 원장](../../nov-20-native-cutover-closeout/tickets/10-native-ide-agent-gaps.md#102--심볼-정의-검색의-native-대체-또는-퇴역)에 남아 있다. [SDK 분류](../../../../crates/quanta-index-sdk/src/native_uds.rs#L4208) · [구 Symbol 라우트](https://github.com/josongmin/quanta-index/blob/d8a490565e6f9997c6a6cc0c87f92867ea7e9eb1/crates/quanta-index-search-plane/src/query_dispatcher/routes/lexical.rs#L538) · [거절 회귀](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/symbol_refusal.rs)

S의 Source 결속 RepoMap 생산자는 symbol ID·owner 경로·로컬명·정규명·종류를 Q에 발행한다. Q의 `RepoMapSymbolNode`에는 정의 byte 범위가 없고 `QueryGraph`는 알려진 노드 ID의 인접 관계를 조회한다. 기존 RepoMap만으로 이름 기반 정의 범위를 제공할 수 없다. S의 기존 의미 분석에서 정의 조회는 `Definitions`를 ItemIndex에 연결한다. [S RepoMap 생산자](/Users/songmin/Documents/code-new/semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/retrieval/port_impls/index_projection_writer/source_bound_projection_assembly/authority_assembly/repo_map_handoff_dispatch/native_emit_v3/nodes_v3.rs#L56) · [Q RepoMap 심볼](../../../../crates/quanta-index-contract/src/repomap.rs#L995) · [Q Graph 조회](../../../../crates/quanta-index-contract/src/native_protocol/graph.rs#L245) · [S 정의 조회](/Users/songmin/Documents/code-new/semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-execution/src/gqlang/semantic_subset_query_v1/part_1.rs#L12)

기존 SDK `symbol().query_request(...)`와 명시적인 `searchctl legacy symbol`은 Legacy Symbol 요청을 사용한다. 두 진입점의 호출자와 호환성은 제공·퇴역 결정에 반영한다. [SDK Symbol](../../../../crates/quanta-index-sdk/src/symbol.rs#L25) · [CLI Symbol dispatch](../../../../crates/quanta-index-searchctl/src/lib.rs#L192)

## 작업 범위

- [10.2a](../../nov-20-native-cutover-closeout/tickets/10-native-ide-agent-gaps.md#102--심볼-정의-검색의-native-대체-또는-퇴역)에서 Native 정의 검색 제공 또는 의도적 퇴역을 결정한다. 제공한다면 기존 구조·심볼 생산자가 검증한 정의 이름·종류·범위와 Source 신원을 인수하고 repo·revision에 결속된 공개 조회를 연결한다. 퇴역한다면 공개 거절·대체 경로와 영향받는 호출자를 04/05/06에 기록한다.
- 일반 문자열 매치와 심볼 정의를 구별한다. 의미 기반 참조·rename은 기존 분석 경로의 심볼 해석을 사용한다.

## 완료 조건

- [ ] 제공을 택하면 동명 심볼·다른 namespace 또는 repo·정의가 삭제된 DELTA에서 심볼 식별과 원문 범위가 고정 골든과 일치한다.
- [ ] 실제 SDK·CLI 또는 기존 소비자가 결정된 경로를 호출한다. 제공 시 메타데이터가 없는 언어·뷰의 정책을 확인하고, 퇴역 시 명시적 거절·안내·대체 경로와 04/05/06 이관을 확인한다.

## 의존·인계

제공을 선택하면 S의 ItemIndex 오너와 정의 위치·Source 신원을 전달하는 경로를 정하고, [S01](S01-corpus-reconciliation.md)의 Source 정책 및 [Q02](../../dec-8-index-closeout/REMAINING.md#protected-search)의 범위 필터를 사용한다. 실제 공개 소비자와 유지·퇴역 분류는 결정과 함께 04/05/06에 기록하고 공용 수락은 [V03](V03-signed-release.md)에 인계한다.
