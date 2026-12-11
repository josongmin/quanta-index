# I01 · 원문 매치 전수 순회

우선순위 **P1**. 전체 검색·치환이나 자동 편집이 이 API의 결과를 전제로 나갈 때 그 기능의 P0다.

## 현황

**12월 12일 · 공개 응답 정합성.** exact-path를 지정한 요청은 같은 digest를 가진 다른 경로의 행과 커서도 거절한다. stateless·retained SDK 응답 확인에 공용 계약을 사용한다. 새 Contract 본문과 승인 설치 수용은 **NOT_RUN**이다. 출하 바이너리의 Installed Original 구현에는 보호 조회 권한·관측 조회가 연결되지 않아 기본 거절을 반환한다. [공용 응답 검증](../../../../crates/quanta-index-contract/src/native_protocol/text_matches.rs#L388) · [중앙 Contract 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC12-17-i01-exact-path-response-contract-v1.json) · [설치 구현](../../../../crates/quanta-index-searchd-runtime/src/native_product/installed_prepared_v2.rs)

**12월 11일.** 공개 SDK·Runtime·CLI와 보호 Source 기반 매치 커서가 main에 있다. 현행 중앙 06·17과 승인 설치의 독립 원문·취소·이어 읽기 수용은 [보호 검색 원장](../../dec-8-index-closeout/REMAINING.md#protected-search)에서 판정한다.

12월 7일 I01 paid scan·continuation 의존 코드는 J04의 Q 로컬 main `c3bd8a94`에 포함됐다. Q02/Q03 중앙 묶음과 I01 전체 38개 선택자의 실행 결과는 각각 해당 원장에 귀속한다. [J04 main](../../dec-8-index-closeout/EVIDENCE.md#j04-regex-budget-closeout)

현재 main 작업 트리에 [매치 페이지·커서 계약](../../../../crates/quanta-index-contract/src/native_protocol/text_matches.rs), [lexical 스캔](../../../../crates/quanta-index-lexical/src/native/text_match_scan.rs), Runtime·[SDK](../../../../crates/quanta-index-sdk/src/client/native_text_matches.rs)·[CLI](../../../../crates/quanta-index-searchctl/src/native/matches.rs) 경로가 있다. 커서는 조회 뷰와 정확한 Source 신원을 보유한다. [10 진행 기록](../../nov-20-native-cutover-closeout/tickets/10-native-ide-agent-gaps.md#진행-기록)의 계약·lexical 집중 회귀는 `VERIFIED`다. 현행 로컬 NoFeatures Nextest `67075a3d-7644-4d9e-9197-ff89c6776b1c`에서 공개 전수 조회 **3/3 `VERIFIED` · exit 0**이다. 두 case mode의 `rg` byte 범위와 페이지, 게시 뒤 고정 뷰, 교체된 Source의 커서 거절, 예산·취소의 전체 페이지 거절을 확인했다. 승인 Linux 설치본 수용은 `NOT_RUN`이다. [실행 로그](/Users/songmin/Library/Caches/quanta-index/native-i01-scrub-current.qo35qi/nextest.log)

줄바꿈이 섞인 대안·선택 반복 regex에서 줄 안의 실제 매치를 허용한다. 필수 줄바꿈 패턴은 본문을 읽기 전에 계속 거절한다. Regex HIR 분류 독립 실행 **16/16**, lexical Nextest `78ad82f7-4105-4e16-ae80-33feba21adf3` **10/10 `VERIFIED`**다. 파일·byte 범위, UTF‑8·CRLF, 페이지, 후보 상한과 취소를 확인했다. [HIR 분류](../../../../crates/quanta-index-lexical/src/native/text_match_scan.rs#L130) · [원문 범위 회귀](../../../../crates/quanta-index-lexical/src/native/text/tests/match_scan.rs#L583)

**출하 정적 검사.** `TextMatchContinuation`의 Serialize·Deserialize와 `NativeTextMatchesResponse`의 Serialize를 명시적으로 구현했다. 기존 커서 CBOR 키와 응답 envelope의 필드 순서, 확장 맵에 대한 정규 토큰 거절과 기존 오류를 대조한다. SDK lib Nextest `8c2b5dcf-d26d-4c66-8ab3-00c0393cbb3f`는 **2/2 `VERIFIED` · exit 0**이었다. 이 변경과 Semantic 통계 codec을 포함한 11월 25일 `just rust-derive-allowlist`도 **`VERIFIED` · exit 0**이었다. [I01 SDK 선언](../../../../crates/quanta-index-sdk/src/client/native_text_matches.rs#L30) · [RepoMap 통합 게이트](../../nov-23-repomap-retirement/04-integration-acceptance.md)

선행 NoFeatures 빌드는 Native ANN의 오류 변환 함수가 legacy 모듈 조건에 걸려 E0433으로 실패했다. 공유 typed 원인 변환은 모든 빌드에서 제공하고 legacy 래퍼에만 조건을 두었다. 이어 드러난 Source scrub의 `unused-results` 세 건은 격리 결과를 명시적으로 바인딩하고 오류는 이전처럼 전파하도록 수정했다. 다음 빌드와 제품 본문이 통과했다. [오류 모듈](../../../../crates/quanta-index-semantic/src/lib.rs#L36) · [원인 변환](../../../../crates/quanta-index-semantic/src/errors.rs#L29) · [실행 로그](/Users/songmin/Library/Caches/quanta-index/native-i01-scrub-current.qo35qi/nextest.log)

11월 30일 후속 감사에서 한 줄의 빈 매치 반복과 커서 앞 매치를 건너뛸 때도 각 매치 탐색 단계의 전후에 취소·기한을 확인하도록 보강했다. 빈 매치 직후 취소를 주입하는 회귀, 줄 단위 regex 오라클, UDS에서의 ripgrep 비교·페이징·전체 페이지 거절을 포함한 Nextest `d3d655b0-c26a-42a6-8ff0-56b2dac55adf`는 **22/22 `VERIFIED`**다.

11월 30일 구현은 매 엔진 호출 전에 남은 줄의 검색 가능 위치 수를 청구했다. 빈 매치 재탐색의 예산 소진, Lexical 오라클, UDS 페이징을 포함한 Nextest `b972d887-f9c5-4450-97ab-b3b566633e75`는 **23/23 `VERIFIED`**였다.

12월 1일 감사에서 `A|B`가 긴 줄 첫 바이트와 일치해도 남은 줄 전체를 청구해 `ResourceLimited`가 발생했다. 현행 작업 트리의 정규식 탐색은 입력 위치·Thompson 상태·분기 방문 전에 비용과 취소·기한을 확인한다. 리터럴은 최대 매치 폭을 포함한 유한 검색 창을 사용한다. Nextest `e835db00-3d49-44fb-b0ff-4c62ad150225`의 Lexical **24/24**, I01 UDS **3/3 `VERIFIED`**다. 초기 매치, 단일 탐색 중 예산·취소·기한, 메모리 예약, UTF‑8 리터럴 창 경계, 참조 범위 11,715쌍과 공개 UDS 페이징을 확인했다. [이전 동작](/Users/songmin/.codex/artifacts/quanta-session-hardening.6k8Vq8/regex-red-before.log) · [현행 본문](/Users/songmin/.codex/artifacts/quanta-session-hardening.6k8Vq8/current-nextest.log)

## 작업 범위

- **wire 등록.** 현행 main은 `TextMatches`·`TextMatchPage`에 82, 세션의 `SearchTextMatches`에 19를 사용한다. 기존 History 77과 DSL 17을 보존한다. 원 binary 골든에서 각 프레임의 variant가 유지되는지 수용한다. [요청·응답 레지스트리](../../../../crates/quanta-index-contract/src/native_protocol.rs#L1515) · [세션 레지스트리](../../../../crates/quanta-index-contract/src/native_protocol/read_session.rs#L337)
- **합류 검증 순서.** 요청·응답·세션 wire 골든을 먼저 실행하고, 공개 전수 매치에서 두 case mode의 독립 바이트 정답, 고정 뷰를 유지하는 다음 페이지, 다른 Source·query에 재사용한 cursor 거절, 취소·예산 한도의 전체 페이지 거절을 확인한다. CLI는 명시적 마지막 페이지와 원문 Source identity를 공개한다.
- 고정 뷰의 원문 매치 조회를 공개 Runtime·SDK·CLI까지 연결한다. repo·경로·검증된 Source 신원과 원문 `[start_byte, end_byte)`, 페이지·취소·거절·완료 상태를 유지한다. 커서는 owner뿐 아니라 **Source 신원 전체**를 묶는다.
- Literal·Text의 원문 검증을 재사용한다. 현재 계약은 줄 단위 leftmost-first 비중첩 매치이며 줄을 넘는 패턴과 빈 매치는 거절한다. 편집 호출자는 적용 직전에 Source 신원을 다시 확인한다. 기본 SDK의 대표 위치와 파일 점수는 Q01, 파일 순위 페이지 비용은 P01 소관이다.

## 후보 순서 재사용 검증

12월 2일 후보는 후보 파일마다 Source record를 한 번 읽고, 명시적으로 할당한 세션 몫 안에서 다음 페이지에 후보 순서를 재사용한다. Q 공유 작업 트리에 반영했다. 격리 후보의 Lexical **28/28**, UDS TextMatches·세션 순위 재사용 **9/9**가 통과했다. Lexical에서 leaky로 표시된 한 건은 별도 실행에서도 **1/1** 통과했다. 로컬 데몬 fixture는 설정 생략과 4 MiB 할당을 받아들였으며, 순위·매치 버퍼와 registry의 합계가 Interactive 한도를 넘으면 상태를 만들기 전에 거절했다. [UDS 실행](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/quanta-i01-runtime-retry.g4eclxBJ/runtime.log) · [기동 결과](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/quanta-i01-config-boot.rx5qgxw_/result.json)

`read_sessions.text_match_order_memory_bytes`의 기본값은 0이다. 할당이 없거나 후보 순서를 보관하지 못한 세션과 raw 요청은 페이지마다 후보를 다시 수집한다. 승인 Linux 설치본 수용은 남았다.

12월 3일 후속은 서버가 바로 앞에 반환한 매치의 위치를 보관해, 동일 Source·본문·쿼리의 긴 한 줄을 커서 위치부터 다시 탐색한다. 이전 커서 재사용과 캐시 미스는 기존 검증을 수행한다. 4,096개 매치의 32페이지와 줄 앵커·단어 경계·빈 매치 규칙을 포함한 Lexical **30/30**, 새 UDS 비용 회귀를 포함한 **11/11**, 로컬 기동 **1/1**이 통과해 공유 작업 트리에 반영했다. 매치를 찾는 앞부분의 반복 탐색은 줄이고, 원문의 객체 조회 비용은 그대로 청구한다. [Lexical](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/quanta-i01-q01-regression.u8ILYI4z/lexical.log) · [UDS](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/quanta-i01-q01-runtime-retry.8RFpq3Al/uds.log) · [기동](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/quanta-i01-q01-runtime-retry.8RFpq3Al/boot.log)

서버는 앞 페이지에서 반환한 매치의 줄 시작 바이트도 세션에 보관한다. 동일 뷰·Source·쿼리·커서를 다시 인증하고 원문 전체의 UTF‑8을 확인하면 그 줄부터 순회한다. 이전 커서·캐시 미스·유효하지 않은 힌트는 바이트 0부터 검증한다. `a91365a5f` 기반 I01 후보의 Lexical **31/31·exit 0**. 131,796바이트의 CRLF·빈 줄·UTF‑8 파일을 세션 몫 0에 해당하는 stateless 경로와 명시적 세션 캐시로 241페이지 끝까지 비교해 독립 byte oracle과 일치했다. 각 경로의 이어 읽기 페이지는 Source body 조회가 1회이며 전체 본문 비용을 청구한다. 마지막 페이지의 Work 바이트는 stateless **264,277**, 캐시 **132,110**이다. 검증한 두 소스 파일을 Q 공유 작업 트리에 반영했다. 설치본의 물리 I/O와 기동 설정별 새 제품 실행은 `NOT_RUN`이다. [읽기와 줄 순회](../../../../crates/quanta-index-lexical/src/native/text_match_scan.rs#L668) · [전체 페이지 회귀](../../../../crates/quanta-index-lexical/src/native/text/tests/match_scan.rs#L805) · [실행 로그](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/i01-multiline-128k-20261203/exact.log)

12월 4일 정적 감사에서 위 31/31 후보는 이어 읽기마다 전체 본문 UTF-8 검증을 하면서 그 순회의 Work bytes를 별도로 청구하지 않는 점을 확인했다. 현재 작업 트리는 Core의 `paid_utf8_text`를 재사용해 본문 조회와 UTF-8 검증을 각각 전체 길이로 청구하고, 기존 전체 페이지 회귀에서 두 비용의 하한을 검사한다. UTF-8 손상은 기존 `CorruptObject`로 거절하고 줄 앵커와 물리 본문 조회 1회는 유지한다. 위 Work bytes 실측치는 수정 전 입력에 귀속한다. 수정 뒤 동결 Lexical의 241페이지 회귀는 현재 하한 검사와 byte oracle을 통과했다. [검증 비용](../../../../crates/quanta-index-lexical/src/native/text_match_scan.rs#L686) · [회귀 하한](../../../../crates/quanta-index-lexical/src/native/text/tests/match_scan.rs#L845)

수정한 I01 소스가 든 Q `e6e2e616f780` 기반 동결 후보에서 Lexical **31/31 · exit 0**을 확인했다. `LEAK`로 표시된 기본 몫 0의 이어 읽기 회귀는 같은 바이너리 단독 libtest에서 **1/1 · exit 0**이었다. 이 실행은 독립 byte oracle과 비용 하한을 확인했다. 현행 수정의 페이지별 실측치, 명시적 캐시 설정 UDS 재검증과 승인 설치의 물리 I/O는 별도 수용 항목이다. [집중 실행](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-q02-i01-static.y93d7sbu/focus-bound.log) · [단독 본문](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-q02-i01-static.y93d7sbu/same-binary-leak-retry.log) · [동일 바이너리](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-q02-i01-static.y93d7sbu/same-binary-leak-retry.binary.txt)

Q02 검증 기준 `f57606c8e` 위에 I01 생산·호출 경로와 회귀를 분리했다. 공개 UDS에서 세션 몫 0과 16 KiB로 UTF-8·CRLF·빈 줄이 있는 241개 원문 매치를 각각 16페이지 끝까지 읽고, 직접 바이트 검색의 정답과 Source 신원·완료 신호를 대조한다. 마지막 캐시 페이지에도 전체 본문 fetch와 UTF-8 검증을 합한 최소 비용을 검사하고, 캐시 없는 페이지와 비교해 줄 앞부분 비용이 줄었는지 확인한다.

첫 분리 tree `857f885554fa`는 Lexical fixture의 Source record 읽기 계측 필드 두 개가 빠져 **exit 101 · 본문 0**이었다. 본문 fetch와 별개인 기존 Source record 계측을 복원한 tree `2609035fae38`은 **17/38 · exit 100**이었다. 그중 공개 UDS는 **6/6**, Runtime 세션 몫은 **1/1**이다. Lexical 실패 20건은 새 segmented path 인덱스의 map stream 쓰기를 fixture가 거절했고, 1건은 Core 예산 checkpoint가 요청 observer의 중단 신호를 읽지 않아 빈 매치를 반환했다. [첫 컴파일](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-i01-isolated.yDVRXZuO/i01-focus.log) · [후계 소스 지문](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-i01-fixture-followup.fzglqcyn/source.json) · [공개 UDS 회귀](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-i01-fixture-followup.fzglqcyn/source/crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/text_matches.rs:374) · [후계 실행](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-i01-fixture-followup.fzglqcyn/i01-focus.log)

후계 정적 합류 tree `822caa28ea1b`는 테스트가 경로 bootstrap의 실제 edit stream을 검증·보유하도록 하고, Core checkpoint가 canonical 요청 중단을 전달하도록 수리했다. 이 후보의 Rust 재실행은 보류했다. [합류 소스](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-native-static-closeout.gs3qob7h/source.json) · [실패 종단](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-i01-fixture-followup.fzglqcyn/i01-focus.log)

### 12월 5일 · E02-4 매치 재개와 검사 전달 인수

`369e5dc62`에 Lexical segmented path edit-stream fixture, Core `WorkBudget::checkpoint`의 observer 중단 전달, `paid_utf8_text`와 Runtime TextMatches를 합류했다. 동반 Q02 fixture의 컴파일 오류가 발생한 `3dfc9de59`는 **exit 101 · 본문 0**이다. Q02 fixture 한 파일을 고친 `90c49e528`에 분리본의 38실명을 기존 Q owner 요청으로 다시 접수했다. 기존 17/38은 이전 후보의 실행 결과다. [소유 파일과 지문](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-e02-owned-integration.dj_r58pg/intake.json) · [동결 파일과 실명](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-e02-owned-integration.dj_r58pg/frozen-proof.json) · [현재 실행](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-e02-owned-integration.dj_r58pg/q-owner.log)

동결 `90c49e528` 원 레인에서 I01 **34/38**을 관측했다. 공개 UDS의 여러 줄 재개와 Source 전체 읽기·UTF-8 비용/유료 prefix 생략, Core observer 중단 전달은 통과했다. 나머지 네 건은 `CorruptObject("literal directory key width differs")`다. `match_scan.rs` fixture가 segmented path bootstrap과 Literal block 디렉터리에 같은 root를 할당했다. `f35f25bfb`에서 Literal fixture root를 별도 태그로 분리했고 해당 I01 실명 **4/4**를 같은 레인에서 관측했다. 통합 종료에는 Q02 일반 term 실패 한 건이 포함돼 **4/5 · exit 100**이다. [첫 34/38](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-e02-owned-integration.dj_r58pg/q-owner-result.json) · [후계 I01 4/4](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-e02-owned-integration.dj_r58pg/q-followup/q-owner-result.json.term-posting) · [I01 수정 파일·지문](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-e02-owned-integration.dj_r58pg/q-followup/frozen-proof.json.term-posting)

SDK TextMatches는 `6eda45cdd`에서 제한과 정규형을 먼저 검증한 뒤 토큰 전체로 세션 슬롯을 식별한다. 같은 envelope nonce를 가진 다른 경계가 기존 슬롯을 소비하지 않으며, Lexical 앵커·Source·UTF-8 회귀는 위 동결의 기존 결과다. 새 SDK 본문은 **NOT_RUN**이다. [후계와 일괄 검증](../../dec-8-index-closeout/EVIDENCE.md#j03-code-search-closeout)

## 완료 조건

- [x] 경로 인덱스 fixture와 Core 예산 checkpoint의 중단 전달을 격리 커밋 `8016cb9eb`에 수리하고 정적 검사를 마쳤다. [커밋 지문](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/dec04-native-static-closeout.gs3qob7h/static-commit.txt)
- [ ] 독립 원문 스캔과 파일·byte 범위 집합이 일치한다. UTF‑8·NFC·CRLF, 동일 파일 반복 매치, 페이지 경계, 멀티라인 명시적 거절과 재게시 중 고정 뷰를 포함한다.
- [ ] 예산 만료·취소·소스 변경을 시험한다. 불완전 결과에 완료 신호가 없고, 바뀐 원문에 이전 범위를 적용하지 않는다.
- [ ] 공개 소비자가 조회를 끝까지 실행하고 마지막 페이지의 완료를 확인한다. [ripgrep JSON](https://docs.rs/grep-printer/latest/grep_printer/struct.JSON.html) · [Sourcegraph 결과 형식](https://sourcegraph.com/docs/code-search/types/search-jobs)

## 의존·인계

독립 원문 골든은 현행 공개 API에 적용한다. [Q01](../../../adr/NOV-12-001-native-query-and-semantic-engine.md#admitted-sdk-read-reply-ownership)의 파일 신원과 [Q02](../../dec-8-index-closeout/REMAINING.md#protected-search)의 범위 계약을 같은 Source cut에서 확인하고, [V03](V03-signed-release.md)에서 승인 설치 결과를 인수한다.
