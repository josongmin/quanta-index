# 17 · I01 전수 매치의 이어 읽기와 요청 예산

**W1 · I01 Lexical/Runtime 채널.** `quanta-index-lexical/src/native/text_match_scan*`와 `quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/text_matches.rs`를 맡는다. 공유 `WorkBudget`은 Core 원 오너 hunk를 받아 사용한다. [06](06-query-scope.md)의 고정 view·scope·lease와 결속한다.

- 과거 34/38과 별도 4/4를 각각 귀속한다. 긴 UTF-8·CRLF·빈 줄·zero-width, 같은 페이지의 늦은 resume, 변조 cursor를 원문 오라클로 재현한다. 검증된 byte/line 위치부터 재개하고 cache miss에는 원문으로 확인한다. 동일 응답 Source fetch 1회와 fetch·UTF-8 validation 작업 청구, 부족 예산의 전체 페이지 거절을 단언한다.
- **종료.** 원 Lexical 31·Runtime lib 1·UDS 6개의 실제 실명과 새 SDK TextMatches의 실명·target을 기존 원 owner 요청에서 확인한다. 131,796 B Lexical 직접 241페이지와 공개 UDS 241매치·16페이지는 각각 cache 0/양수, 순서와 절대 byte range, 실제 fetch와 UTF-8 비용을 판정한다. 한 바이트 부족 시 부분 DATA 0과 자원 반환을 확인한다. J04 합류자는 공용 Runtime/SDK 공개 fixture 변경을 [06](06-query-scope.md), [18](18-structural-budget.md)와 직렬 적용한다. [I01 원 검증](../../nov-24-native-enhancement/tickets/I01-match-occurrences.md)
