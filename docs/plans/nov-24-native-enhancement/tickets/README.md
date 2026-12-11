# Native 코드 검색 보강 작업 티켓

12월 11일 코드 대조 기준은 Q `main` `1b9c061ef`, S `main` `8d3dcd27550`이다. 보강 작업 16건 중 14건이 열려 있다. 아래 행의 코드 판정은 소스와 호출 경로 기준이다. 실행 결과는 해당 동결 후보에 귀속한다. [현행 설치·중앙 실행 원장](../../dec-8-index-closeout/REMAINING.md) · [기존 출하 담당](../../nov-20-native-cutover-closeout/tickets/README.md)

## 활성 티켓

| 티켓 | main에서 확인한 범위 | 첫 미해결 작업과 오너 |
| --- | --- | --- |
| [Q02 · 검색 범위](Q02-query-scope.md) | SDK·wire의 repo·언어·경로 요청과 lexical의 Source 기반 범위가 연결됐다. Q02/Q03 합류 코호트 **21/21**. [Text reader](../../../../crates/quanta-index-lexical/src/native/text_reader.rs#L108) | **Q02/S01.** 승인 S/Q 페어의 인증 Source와 공개 필터·커서를 대조하고, `repo@rev` 지원 정책을 결정한다. S Ranked·파일 Release는 기존 S 요청을 사용한다. |
| [S01 · 코퍼스·Watch 재대조](S01-corpus-reconciliation.md) | 완전 집합 대조와 보호 Btrfs·Git 관측 구성요소가 있다. [Original 공급 경계](../../dec-8-index-closeout/REMAINING.md#source-issuer) | **05·12.** 승인 FD를 설치 SDK·Watch에 연결하고 이벤트 유실·중단·HEAD/ignore 변경 뒤 독립 파일 명부와 대조한다. 설치 **BLOCKED**. |
| [S02 · 한 파일 DELTA](S02-single-edit-delta.md) | 준비된 C1 V2와 Changed 경로 선택, signed Store·Prepared controller의 구성요소가 있다. [보호 게시 호출 경계](../../dec-8-index-closeout/REMAINING.md#prepared-publication) | **INC-01/03·05.** 현행 설치 호출에서 호환 투영·Store·ItemIndex의 전체 작업 여부를 측정한다. 설치 SDK·Watch의 one-edit 비용, 독립 FULL 동등성, ACK 재생 본문 **NOT_RUN**. |
| [D01 · 내구성·복구](D01-durable-recovery.md) | 객체 동기화→Catalog 확정, 원 operation 재시도, S 발신→Q 독립 FD8 수신·검증이 연결됐다. [FD8 계약과 선행 결과](../../dec-8-index-closeout/EVIDENCE.md#d01-current-verification) | **01·13/03·08.** 중앙 Runtime 후계와 승인 Linux의 current/previous, ACK 유실·복구, 추가 Source CAS·Q Submit 0회를 판정한다. 설치 **BLOCKED**. |
| [D02 · pin·scrub·재빌드](D02-pin-scrub-rebuild.md) | 주기 scrub, 고정 명부·항목 조회와 독립 FULL의 설치 FD6·FD8→검증→선택 CAS·published-only 정산이 구현됐다. [Q 제품 경로](../../../../crates/quanta-index-searchd-runtime/src/native_boot/restore_forward/source_only_catalog_v7/independent_full_v1.rs#L24) | **15/D02.** 중앙 R06 후계, 승인 Original 명부·서명 설치, 이후 보존 뷰 검증과 부하 중 마지막 pin 해제 뒤 60초 물리 회수. 설치 **BLOCKED**. |
| [I01 · 원문 매치 전수](I01-match-occurrences.md) | 공개 Runtime·SDK·CLI와 매치 단위 재개, 보호 Source·커서 검증이 main에 있다. [Runtime 진입](../../../../crates/quanta-index-searchd-runtime/src/native_text_match_transport.rs#L13) | **06·17.** 현행 중앙 선택 본문, 승인 설치 소비자의 전 페이지·byte 오라클 및 취소 검증. 기존 동결 PASS는 원 후보에 귀속한다. |
| [I02 · 심볼 정의](I02-symbol-definitions.md) | Native `symbol.has.name`의 명시적 거절이 공개 계약과 회귀에 있다. [Runtime lowering](../../../../crates/quanta-index-searchd-runtime/src/native_query_lowering.rs#L232) | **10.2·Symbol/TEXT.** Native 정의 검색 제공 또는 호출자 퇴역을 결정하고 해당 소비 경로를 입증한다. |
| [I03 · 미저장 오버레이](I03-overlay-identity.md) | repo/path 결속과 저장 CAS가 구현됐다. 로컬 restart **1/1**, Runtime **8/8**, UDS **12/12**. [저장 검사](../../../../crates/quanta-index-searchd-runtime/src/native_overlay_transport.rs#L233) | **I03·10.3.** 같은 승인 설치에서 두 repo·같은 경로, Unicode, 재시작·저장 경합을 수용한다. |
| [P01 · 순위 페이지 비용](P01-ranked-pagination.md) | 요청 예산 안의 순위 재사용과 무캐시 재평가가 구현됐다. 로컬 SDK 차등에서 본문 방문 8회/1회. [페이지 실행](../../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport/page.rs#L52) | **TEXT.** 같은 Source cut의 서명 설치에서 cache 0/양수의 비용·메모리·p95/p99를 측정한다. **BLOCKED**. |
| [P02 · Layered DELTA 비용](P02-layered-delta-cost.md) | Q 단독 Small Off 시나리오, 독립 FULL 두 개, 경로·순위·BM25 점수 비트·Source 지문 비교 v3, 단계 시간 계측이 main에 있다. [v3 증거 판독](../../../../tools/benchmark/retrieval/causal_cost_profile.py#L2134) | **중앙/P02.** Rust exact 2건의 종단 **NOT_RUN**. 승인 Linux XFS writer·quota·lease가 없어 Small seed 42·LayeredV2·Off **BLOCKED**, 본문 **0건**. 통과 뒤 물리 비용과 확대 매트릭스를 판정한다. |
| [P03 · 식별자 랭킹](P03-identifier-ranking.md) | 기본 토큰 경계와 랭킹 리플레이의 완결성 검사가 있다. [평가 입력 판독](../../../../tools/benchmark/retrieval/code_search_rank_study.py#L188) | **F-EVAL.** 독립 식별자·무정답 qrels로 구 기준과 비교한다. 품질 실측 **NOT_RUN**. |
| [V01 · 유지 회귀·Tantivy 이관](V01-maintained-regressions.md) | 이관 로스터·증거 수집과 내용 지문 검사가 있다. [수집기](../../../../tools/ci/retirement_nextest.py#L844) | **04·05·06.** 승인 Linux 128개 적격 본문·처분과 같은 후보의 compiler/번들·이관 판정. 마지막 기록 **0/128**. |
| [V02 · Zoekt 짝 비교](V02-zoekt-comparison.md) | 고정 etcd 1,421파일의 Zoekt 오라클 **4/4**. Native 로컬 debug FULL은 60초 기한을 넘겼다. [비교 조건](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#093--nativezoekt-동일-조건-비교의-입력과-합격선) | **TEXT 07.3·Bench.** 먼저 동일 Q FULL의 종단을 확보한 뒤 같은 코퍼스 정답과 Linux AB/BA를 대조한다. 짝 실측 **NOT_RUN**. |
| [V03 · 단일 후보·서명 출하](V03-signed-release.md) | 설치 입장·복구·P11 발급과 기존 실행 원장이 있다. [정식 입력](../../dec-8-index-closeout/REMAINING.md#p11-release-verification) | **Root/F·D/E08.** 동일 S/Q/G·P07/CURRENT·P10/P11 운영 입력을 확보하고 03–09의 원 결과를 결속한다. 승인 설치 **BLOCKED**. |

## 완료한 구현

| 보관 기록 | 완료 범위 | 남은 제품 인수 |
| --- | --- | --- |
| [Q01 · 공개 SDK·CLI CodeSearch](../closed/Q01-sdk-codesearch.md) | 기본 SDK·CLI, 대표 위치, 고정 뷰 커서와 세션 정리. J03 중앙 Catalog **503/503**, SDK·Contract·IPC **16/16**, Runtime **5/5**는 각 동결 후보의 결과다. | [09.1](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#091--sdkcli-기본-text를-native에-연결) · [V03](V03-signed-release.md#완료-조건)의 승인 설치 공개 결과·실제 CLI 이어 읽기. |
| [Q03 · 본문 predicate 후보 예산](../closed/Q03-regex-budget.md) | 구조적 후보 상한, 4,096파일 예산·typed 거절. J04의 동결 Linux **21/21**과 Tree·Layered의 4,097파일 공개 회귀를 보존한다. [후보 계산](../../../../crates/quanta-index-lexical/src/native/text_query.rs#L1092) | [09.2](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#092--본문-질의-df-사전-거절의-정책-결정과-목표치) · [V03](V03-signed-release.md#완료-조건)의 승인 설치 계약. 후속 물리 open·warm·배치는 [03 Pack](../../dec-8-index-closeout/REMAINING.md#pack-cutover) 담당. |
