# 17 · I01 전수 매치의 이어 읽기와 요청 예산

**W1 · I01 Lexical/Runtime 채널.** `quanta-index-lexical/src/native/text_match_scan*`와 `quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/text_matches.rs`를 맡는다. 공유 `WorkBudget`은 Core 오너가 관리한다. 기존 고정 view·retained session에서 전수 매치와 예산을 검증한다. 일반 typed repo/revision 연결은 [06](06-query-scope.md)과 함께 진행한다.

- 과거 34/38과 별도 4/4를 각각 귀속한다. 긴 UTF-8·CRLF·빈 줄·zero-width, 같은 페이지의 늦은 resume, 변조 cursor를 원문 오라클로 재현한다. 검증된 byte/line 위치부터 재개하고 cache miss에는 원문으로 확인한다. 동일 응답 Source fetch 1회와 fetch·UTF-8 validation 작업 청구, 부족 예산의 전체 페이지 거절을 단언한다.
- **종료.** 원 Lexical 31·Runtime lib 1·UDS 6개의 실제 실명과 새 SDK TextMatches의 실명·target을 기존 원 owner 요청에서 확인한다. 131,796 B Lexical 직접 241페이지와 공개 UDS 241매치·16페이지는 각각 cache 0/양수, 순서와 절대 byte range, 실제 fetch와 UTF-8 비용을 판정한다. 한 바이트 부족 시 부분 DATA 0과 자원 반환을 확인한다. J04 합류자는 공용 Runtime/SDK 공개 fixture 변경을 [06](06-query-scope.md), [18](18-structural-budget.md)와 직렬 적용한다. [I01 원 검증](../../nov-24-native-enhancement/tickets/I01-match-occurrences.md)

## 2026-12-09 감사

17 소유 제품 변경은 로컬 main의 `e6efd91dd05179769276b248adf2d64f1e36b462`에 합류했다. 재감사 기준 main `fa535d7b6e3b78dde372058bf75d2e8552b30c01`에서 당시 소유 3파일, TextMatches Runtime·SDK·wire 경로, `Cargo.toml`과 `Cargo.lock`이 제품 변경 합류 시점과 바이트 단위로 일치했다. UDS fixture 수정 1파일은 로컬 main `8d9879266da135ed1ec6cfec535743a4c7e14f9d`에 선별 합류했다. 정적 검사는 `VERIFIED`, 합류 후 컴파일·본문 실행은 `NOT_RUN`이다.

| 실제 코드 경계 | 정적 판정 |
| --- | --- |
| 커서와 Source | wire는 커서를 exact view·instance·query digest에 결속하고, Runtime은 세션의 고정 view를 확인한다. Lexical은 후보 파일의 owner·Source와 바이트 위치를 재검증한다. 서버의 재개 힌트는 실제 매치 결과에서 발급하며, 유효하지 않은 줄 위치는 원문 검증으로 돌아간다. [Wire 계약](../../../../crates/quanta-index-contract/src/native_protocol/text_matches.rs) · [Runtime 세션 경로](../../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport/matches.rs) · [재개·Source 검사](../../../../crates/quanta-index-lexical/src/native/text_match_scan.rs#L630) |
| 작업 예산과 페이지 | 후보 정렬·중복 검사·커서 파일 탐색은 키 비교 전에 작업을 청구한다. Source 읽기 비용을 지불한 후 본문을 열고 UTF-8 검증을 별도로 청구한다. 거절 시 전체 페이지를 폐기한다. 241페이지 직접 회귀와 241매치·16페이지 UDS 회귀가 캐시 0/양수의 동일 결과, 페이지당 fetch 1회와 비용 하한을 검사한다. [정렬·탐색](../../../../crates/quanta-index-lexical/src/native/text_match_scan.rs#L995) · [Lexical 회귀](../../../../crates/quanta-index-lexical/src/native/text/tests/match_scan.rs#L813) · [UDS 회귀](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/text_matches.rs#L389) |

| 중앙 요청 | 근거와 판정 |
| --- | --- |
| v1·v2 | 후계가 대체해 `NOT_RUN`. 실행 본문 0. |
| v3 `ad3c4a38a` | `FAILED`, compile exit 101, 실행 본문 0. 새 정렬 테스트가 `MatchFile`의 private 필드에 접근한 E0616이다. 합류 커밋에서 테스트를 `native::text_match_scan::order_tests`로 옮겼다. [v3 종료 기록](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-17-i01-scope-joined-exacts-v3.json) |
| v4 `5f5cf1ea8` | 접수 상태. 시작 산출물과 종료 기록을 확인하지 못했다. 초기 격리 main 후보의 lock SHA-256은 `9bcc3a03…`이다. v5 요청은 미입장 v4를 대체하도록 지정했다. [v4 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-17-i01-main-integration-v4.json) |
| v5 `e6efd91dd` | 접수 상태. 시작 산출물과 종료 기록을 확인하지 못했다. 목표 45개는 Lexical 35, Runtime lib 1, UDS 7, SDK 2다. 동결 tree는 `1af6620109840f8f18a5a0a6bfdbeae6f51ac2e9`, lock SHA-256은 `96b4da866fe5c8d86da11c0ffded99a1d9116e4ea9dd1aa3fe0b0a75515c1f6b`다. [v5 요청과 실명](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-17-i01-landed-exacts-v5.json) |
| macOS UDS `a8cd9f75f` | 중앙에 등록된 7개 UDS 실명은 기존 45개에 포함된다. 중앙 checkout의 SHA·tree·lock과 resolver blob을 대조했다. 실행 시작 산출물과 종료 기록은 확인되지 않았다. [중앙 UDS 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-17-i01-corrected-fixture-uds-mac-v1.json) |

과거 I01 34/38과 후계 4/4는 서로 다른 동결 결과다. 보호 Q02의 3/3과 overlay 거절 2/2도 06의 실행이다. Q02 세 파일은 별도 커밋 `a2f903cf1`·`cda2a8032`에 반영했다. [원 검증 이력](../../nov-24-native-enhancement/tickets/I01-match-occurrences.md) · [06 보호 경로 3/3](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-06-protected-regressions-v2.json) · [06 overlay 2/2](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-06-scope-overlay-runtime.json)

### UDS 수정 합류와 완료 판정

1. **17 오너 · UDS 기준선 합류 완료.** main의 `8d9879266`은 격리 후보 `a8cd9f75f`의 `query/text_matches.rs` 한 파일과 같은 blob을 담는다. main 반영 tree는 `4c19d64fc876e4bf780e154ed27f697cc2332b6a`, lock SHA-256은 `96b4da866fe5c8d86da11c0ffded99a1d9116e4ea9dd1aa3fe0b0a75515c1f6b`다. 같은 세션의 `ReadProfile`로 Catalog `ObservationGroup`을 초기화하고 옵서버 이벤트를 소비한다. Profile과 예산 거절이 끝날 때 각각 연결 0, 실행 예약 0, pending escape 0을 확인하고 전체 자원 스냅샷을 비교한다. 그다음 Release ACK를 확인한다. 성공 비용 대비 1 B 부족, 원 wire `ResourceLimited` 응답, 두 번째 본문 fetch를 검사한다. `rustfmt --edition 2024 --check`와 `git diff --check`는 통과했다. [I01 자원 테스트](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/text_matches.rs#L938) · [작업 옵서버](../../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport.rs#L368) · [Catalog의 지연 할당](../../../../crates/quanta-index-catalog/src/native/authority/lifetime/read_attempt.rs#L435) · [Release 후 ticket 보관](../../../../crates/quanta-index-searchd-runtime/src/native_read_sessions.rs#L899)
2. **중앙 21 · 일괄 실행 때 45개 판정.** 17 레인에서는 실행과 추가 dispatch를 보류한다. 일괄 실행 때 v4·v5 및 macOS UDS 요청의 입장·종료를 확인하고 합류한 fixture를 포함한 동결 입력에 기존 실명 45개를 결속한다. Lexical 35·Runtime lib 1·UDS 7·SDK 2에서 `45/45`·exit 0과 실행 SHA/tree/lock, wrapper, 바이너리별 selected/executed/passed를 확인한다. Lexical 241페이지·UDS 241매치/16페이지, 캐시별 비용·UTF-8, 1 B 부족 시 부분 DATA 0·자원 반환, SDK 토큰·응답 필드 순서가 종료 조건이다. [기존 45개 selector](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-17-i01-landed-exacts-v5.json)
3. **17 오너 · 이전 검증 워크트리 정리.** `lane17-i01-audit-final`은 v4, `lane17-i01-landed-proof`는 v5의 원본 경로다. 중앙의 인수나 종결 기록을 확인한 뒤 정리한다. 기존 제품 커밋은 main에 있고 이전 코드 후보는 `refs/archive/dec8-i01/*`에 보존돼 있다.

**별도 제품 단계.** 일반 typed repo/revision은 05·06이 맡는다. Q `08a51b1c0`에 명부 계약이 있다. 현재 I01의 `candidate_files`는 기존 쿼리 제약을 넘기고 typed scope 인자로 `None`을 전달한다. 제품 발급에는 동일 작업의 S 스냅샷 또는 강제 가능한 writer fence, 인증된 Q 후보 readback 및 동일 `SourceCut::input_context_digest` 공급이 필요하다. 06이 권위와 lease·cursor를 공개 요청에 연결한 뒤 해당 경로를 검증한다. 승인 설치와 Structural 공개 검증은 [31](31-release-operations.md)과 [18](18-structural-budget.md)에서 판정한다. [I01 후보 선택](../../../../crates/quanta-index-lexical/src/native/text_match_scan.rs#L930) · [05 제품 공급 차단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-product-snapshot-intake.json) · [06 공개 범위 계약](06-query-scope.md)
