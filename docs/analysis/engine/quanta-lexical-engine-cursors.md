# quanta-lexical-engine 검색 커서 계약

2026-12-04 KST. Quanta Index `d58be17e8`의 작업 트리에서 SDK→UDS→Lexical reader를 추적했다. 아래 실행 결과는 원본 로그에 기록된 후보에 귀속한다. 현재 작업 트리의 신규 빌드·테스트는 `NOT_RUN`이다.

## 공개 경로와 페이지의 정체성

| 경로 | 커서가 묶는 범위 | 계속 읽는 방식 |
| --- | --- | --- |
| 공개 파일 검색 `lexical().query().text()`와 `searchctl code-search` | SDK `CodeSearchCursor`가 리비전과 cursor ID를 `NativeTextPathCursorV1`에 추가한다. wire에는 exact view, index instance, query digest, index artifact, 유한 점수, repo, canonical path가 있다. | 보호 repo·revision 경로에서 view를 선택한다. 다음 페이지는 점수 내림차순과 동점 repo·path의 canonical byte 오름차순에서 앵커 뒤를 읽는다. 데몬과 reader는 현재 세션의 view, artifact, 질의, 실제 순위 행과 대조한다. [SDK](../../../crates/quanta-index-sdk/src/client/native_code_search.rs#L1118) · [wire](../../../crates/quanta-index-contract/src/native_protocol/read_session.rs#L97) · [동점 순서](../../../crates/quanta-index-contract/src/native_protocol/read_session/ranking.rs#L14) · [서버 검사](../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport/page.rs#L144) · [앵커 확인](../../../crates/quanta-index-lexical/src/native/text_reader.rs#L791) |
| 낮은 수준 ranked Text `NativeQuerySession::text_page()`·`text_path_page()` | owner 기반은 `NativeTextCursor`의 score·owner, 경로 기반은 score·repo·path를 앵커로 쓴다. 둘 다 view·member·query·artifact에 결속한다. | 호출자가 세션을 보유하고 갱신·해제한다. 서버는 같은 ordered snapshot에서 `matched`와 `remaining`을 제공하며 페이지 요청의 별도 count 옵션을 거절한다. [SDK 세션](../../../crates/quanta-index-sdk/src/client/native_query.rs#L160) · [응답 타입](../../../crates/quanta-index-contract/src/native_protocol/read_session.rs#L120) · [페이지 실행](../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport/page.rs#L71) |
| 공개 원문 매치 `lexical().matches()` | `NativeTextMatchCursor`는 view·member·query와 마지막 파일의 Source 신원 및 마지막 매치의 바이트 앵커를 결속한다. 페이지는 `(repo,path,start_byte)` 엄격한 순서이며 매치는 원문의 `[start_byte,end_byte)`다. | 다음 요청에서 cursor file의 owner와 SourceRecord를 다시 확인한다. SDK·서버 계약은 범위, 정렬, 같은 파일의 Source 동일성, wire의 `More`·`Exhausted`와 다음 커서의 일치를 검증한다. 바이트 오라클은 독립 `rg` 출력과 비교한다. [타입·검증](../../../crates/quanta-index-contract/src/native_protocol/text_matches.rs#L235) · [SDK](../../../crates/quanta-index-sdk/src/client/native_text_matches.rs#L180) · [앵커 대조](../../../crates/quanta-index-lexical/src/native/text_match_scan.rs#L618) · [공개 회귀](../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/text_matches.rs#L529) |

공개 파일 토큰 `native-code-search-path-v2:`는 canonical CBOR를 소문자 hex로 담고, 디코딩 뒤 재인코딩 일치를 검사한다. SDK는 view당 독립 커서 64개를 보유하고 진행된 커서를 교체한다. 토큰 포맷은 읽을 수 있으며 MAC 필드가 없다. 서버가 조회 권한과 앵커를 별도로 판단하므로 토큰은 클라이언트에서 불투명한 continuation으로 취급한다. 별도 원격 신뢰 경계에서 위변조 방지가 필요해지면 서버 권한 검사를 유지하며 서명·버전·키 관리의 필요성을 먼저 명세한다. [SDK 제한과 타입](../../../crates/quanta-index-sdk/src/client/native_code_search.rs#L50) · [코덱](../../../crates/quanta-index-sdk/src/client/native_code_search.rs#L1433)

## 게시, 세션, 재시작

- 같은 SDK 클라이언트는 view당 세션을 재사용한다. 유효한 커서 또는 진행 중인 페이지가 있으면 renew로 pin을 유지한다. 새 head 게시 뒤에도 기존 커서는 보유한 정확 뷰로 진행한다. 다른 프로세스는 아직 입장 가능한 exact view를 다시 열 수 있다. retention floor 아래의 뷰에는 신규 exact 세션 입장이 거절된다. 이미 pin한 세션은 같은 뷰를 이어 읽으며, 뷰가 회수되면 재개도 거절된다. 클라이언트 Drop은 정리를 비동기로 요청한다. [보유 세션](../../../crates/quanta-index-sdk/src/client/native_code_search.rs#L632) · [공개 SDK/CLI 고정 뷰 회귀](../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/code_search_frontdoor.rs#L1454)
- `72e018ef6`은 admitted 세션 호출의 ACK 경계를 수리했다. 서버에서 이미 적용됐고 결속 검사에 통과한 Open·Renew·Release 응답은 로컬 기한이 지난 뒤에도 호출자에게 돌려준다. 늦은 조회 본문과 잘못 결속된 응답은 거절한다. 새 데몬에서 이어 읽으려면 retention이 보존한 exact view에 다시 입장해야 한다. [admitted SDK](../../../crates/quanta-index-sdk/src/native_uds/read_session/admitted.rs#L13) · [Q01 기록](../../plans/dec-8-index-closeout/EVIDENCE.md#j03-code-search-closeout)

## 커서 전달과 페이지 실행 비용

| 모드 | 현재 동작과 비용 |
| --- | --- |
| ranked cache 0 또는 miss | 페이지는 정확 뷰를 유지하면서 다시 순위를 계산한다. 캐시를 사용할 수 있을 때 최초 페이지에서 전체 순서를 보유한다. 동일 키의 후속 페이지는 binary search로 앵커를 확인한 뒤 필요한 행을 읽는다. 결과용 원문 조회는 남는다. `text_order_memory_bytes` 미지정 기본값은 0이다. [캐시 분기](../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport/page.rs#L1) · [cached reader](../../../crates/quanta-index-lexical/src/native/text_reader.rs#L791) · [설정](../../../crates/quanta-index-searchd-runtime/src/native_product.rs#L1566) |
| occurrence cache 0 또는 miss | 후보 파일 순서를 다시 만든다. 후보 순서가 보유돼 있고 직전 앵커가 파일 인덱스·시작 바이트에 일치할 때 검증된 줄 시작 힌트를 사용한다. 이전 커서·miss는 기존 검증 경로를 쓴다. 힌트를 사용해도 Source body 조회와 전체 UTF-8 검증 work를 청구한다. `text_match_order_memory_bytes` 미지정 기본값은 0이다. [예산과 캐시](../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport/matches.rs#L40) · [본문 검증](../../../crates/quanta-index-lexical/src/native/text_match_scan.rs#L618) · [비용 이력](../../plans/nov-24-native-enhancement/tickets/I01-match-occurrences.md#후보-순서-재사용-검증) |

**보완 우선순위.** 현재 고정 뷰 keyset·정확 순서 계약을 유지한다. P01/I01에서 캐시 0·양수, 첫/두 번째/깊은 페이지, 반복 질의와 질의 교체, 동시 세션, Release·만료, 재게시와 재시작 이후의 재입장을 비교한다. 독립 FULL/원문 정답에 대해 순위·점수 비트·중복/누락·`matched`/완료 상태를 먼저 대조한다. 그런 다음 페이지별 read bytes, 원문 조회, 재순위, RSS 및 핀 보유 시간을 기록한다. IDE의 긴 사용 흐름에서 필요한 보관 규모·퇴출 정책은 이 측정으로 선택한다. 탐색에서 편집으로 넘어갈 때는 직전의 Source 신원을 다시 대조한다. [P01](../../plans/nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#094--고정-뷰-페이지-순회의-반복-비용) · [I01](../../plans/nov-24-native-enhancement/tickets/I01-match-occurrences.md) · [제품 수용](../../plans/dec-8-index-closeout/EVIDENCE.md#q-nov26-ranked)

## 재확인한 실행 근거

| 원본 실행 | 판정 범위 |
| --- | --- |
| Q01 admitted SDK Nextest `09d8593e` | **19/19 `VERIFIED`**. 늦은 세션 ACK와 조회 결속의 집중 SDK 실행이다. [원본](/Users/songmin/Library/Caches/quanta-index/q01-ack-current-main.iMivoaGN/retained-read-session.log) |
| P01 공개 SDK 실제 UDS Nextest `a167a233` | **1/1 `VERIFIED`**. 후보 `93ee49b70`. 원장상 양쪽 첫 페이지의 성공 원문 조회는 8회, 후속 페이지는 캐시 0에서 8회, 양수에서 1회였고 순위·점수·excerpt가 일치했다. [원본](/Users/songmin/Library/Caches/quanta-index/p01-preview-leaf-cohort-93ee49b70/sdk-rank-cache-clt.log) · [비용과 입력](../../plans/dec-8-index-closeout/REMAINING.md#protected-search) |
| I01 동결 후보 Nextest `caabd5fa` | 합동 **34/34**에 leaky 1건이 있었고 해당 본문은 동일 바이너리 단독 **1/1**을 확인했다. I01의 전체 본문 UTF-8 비용·바이트 오라클 회귀가 포함된다. 현행 명시적 cache 설정 UDS 및 승인 설치 물리 I/O는 별도다. [원본](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-q02-i01-static.y93d7sbu/focus-bound.log) · [단독 본문](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-q02-i01-static.y93d7sbu/same-binary-leak-retry.log) |
