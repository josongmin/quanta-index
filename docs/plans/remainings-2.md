# 먼저 끝낼 코드 작업 · Quanta Index

2026-12-04 KST 기준. Quanta Index(Q) 로컬 `main` `d58be17e89516d423ca2efe7db14966e4aab8a53`와 공유 작업본, Semantica(S) `main` `eca71ce52d7b0501e2de6a25f5a10bf8692d83cf`를 대조했다. 이 채팅의 14일 감사 후속과 그에 필요한 생산자 경계가 범위다. [14일 로컬 마감](oct-22-finalizing/VALIDATION.md#dec-04-14일-감사-로컬-마감) · [S 운영 Catalog 공급·승인 게시](../../../semantica-codegraph-v2/docs/plans/dec-4-remaining-work/remainings-1.md)

## 착수 순서

| 착수 단계 | 작업 | 현재 상태 | 기존 담당 |
| --- | --- | --- | --- |
| 1 | [Q02 커밋된 S/Q 호환](#q02-clean-pair) | P0 · 26파일 후보 정적 검사 통과 · 본문과 종료 영수증 미확보 · 합류 남음 | Q02 · S Runtime SDK · Root/F |
| 1 | [Q01 게시 요청 보존과 SDK 커서](#q01) | 역할 증거 보강 후보 있음 · Rust `NOT_RUN` · custody와 커서 합류 남음 | Q01 · Catalog/SDK/Runtime · Root/F |
| 1 | [Q02 보호 경로 witness 범위](#q02-witness) | RED 및 동결 후보 UDS 2/2·SDK 1/1 · 합류 남음 | Q02 · Core/Lexical · SDK |
| 1 | [I01 전수 매치 이어 읽기·UTF-8 예산](#i01) | 수정 동결 후보 Lexical 31/31 · 합류와 공개 UDS 재검증 남음 | I01 · Lexical/Runtime |
| 1 | [Q03 4,097파일 공개 질의 기한과 literal 보강](#q03) | 공개 질의 `FAILED` 재현 · 후속 비용 수리의 합류·재수용 남음 | Q03 · TEXT/Lexical |
| 1 | [D02 검증한 실행 이미지의 기동 결속](#d02-producer-exec) | 파일 교체·내용 덮어쓰기 2건 `FAILED` · Q/S 실행 권위 설계와 수리 남음 | D02 · D/E08 launcher · S 설치 신뢰 |
| 1 | [IPC·CI 작업 트리 수리 합류](#ipc-ci) | 0바이트 취소 typed 오류와 실행기 신호 처리 합류 남음 | IPC · 빌드/CI |
| 2 | [Q02 typed 범위와 S01 Source 권위](#q02-s01) | 공용 repo/revision 연결과 S01 생산자 구현 남음 | Q02 · Q01 · S01 |
| 2 | [Q02 저장소별 witness 순회 비용](#q02-witness-pages) | P2 · 전역 순회 소스 확인 · 독립 대조 본문 `NOT_RUN` | Q02 · Core/Lexical |
| 2 | [S01 중첩 제외 정책과 감사 기록](#s01-exclusions) | P2 · 격리 구현 있음 · 후계 linker `FAILED`, 본문 0/1 | S01 · S capture/scan-policy |
| 2 | [D02 손상 원본을 읽지 않는 복구](#d02) | 독립 Source 기반 복구 경로 구현 남음 · S01 공급 필요 | D02 · D01 · S01 |
| 2 | [Store V4 물리 보유권](#store-v4) | 실제 설치 backing과 선택 검증 연결 남음 | S Store · 기존 01 담당 |
| 2 | [ItemIndex 증분 경계와 설치 테스트 실패](#itemindex) | 전체 순회 잔존 · 이전 설치 0/2 `FAILED` · 두 스택 수리 후계 0/2 `NOT_RUN` | S SDK/QE · 기존 02 담당 |
| 2 | [S02 전체 Source 헤더·revision 투영 제거](#source-v2) | C1 발급 연결 있음 · V1 호환 pin과 소비자 전체 투영 남음 | S Source/SDK · INC-01/03 |
| 2 | [S Watch V16 trait와 cold SDK 복구](#cold-sdk-watch) | Watch Runtime 연결 존재 · SDK trait 합류와 cold Apply/Rollback 호출 연결 남음 | S Watch · S SDK 복구 |
| 2 | [Lance 조회·봉인의 중단과 정산](#lance-settlement) | private read 중단 경로 존재 · vendor 조회·쓰기·인덱스 종료 계약 잔여 | B · Semantic/Runtime |
| 2 | [Tantivy 이관 테스트·증거](#tantivy-migration) | 이관 게이트 `FAILED` · 잔여 원 ID의 대응 본문·퇴역 처분 확인 필요 | Lexical · Runtime · 기존 이관 담당 |
| 3 | [C-04/D V7 양성 설치 fixture](#c04) | 기존 fixture 확장 · 승인 입력 `BLOCKED` | C-04/D · Root/F |
| 3 | [E08 대상별 action·observer 연결](#e08-actions) | 공용 검증기 존재 · 대상 확정 뒤 운영 어댑터와 복구 연결 필요 | D/E08 · Root/F |

같은 단계의 독립 변경은 병렬로 진행한다. 공용 SDK·Runtime·wire는 Root/F가 한 후보에 합류한다. Q02의 S/Q 호환과 witness 격리는 같은 Q 변경으로 합류하고 I01은 자체 후보에서 검증한다. S01은 Q02와 D02에 같은 명부·Source cut을 공급한다. Store와 ItemIndex는 기존 S 담당이 진행한다. 기존 실행은 정확한 후보와 종료 상태를 확인한 뒤 인수한다. [Q 담당표](nov-24-native-enhancement/tickets/README.md) · [교차 저장소 티켓](nov-26-remaining/tickets/README.md)

<a id="q02-clean-pair"></a>

### Q02 선행 · 커밋된 S/Q에서 저장소 지정 페이지를 사용할 수 있게 합류

- **현 코드와 실패 경계.** S의 `index-sdk-ingress`는 `text_path_page_in_repository_admitted`를 호출한다. Q `main`의 공개 SDK·`SearchTextPathPageV1`에는 그 범위 지정 계약이 아직 없다. 공유 수리의 SDK·wire·커서·Runtime·Source를 같은 후보에 담는다. Q `d7b157d16942`와 S `974bb80bcd49`·QGL `f9533c4a7c86`의 격리 후보에서 형제 의존성 resolve를 확인했다. 저장된 ranked 실행 로그는 등록되지 않은 기존 레인에서 입장을 거절했다. 본문은 `0 · NOT_RUN`이다. [S 호출과 clean 후보](nov-24-native-enhancement/tickets/Q02-query-scope.md#보호-경로의-repohasfile-조회-범위)
- **Q 합류 후보.** Q `dd478a632` 기반 26파일 후보 tree `dd04c2d4e55da0e97e6ff78db77c19ccf06f1ff3`에서 I01 전용 `SearchTextMatches` 호출 변경을 제거했다. no-allow·hexagonal·module discipline·module cycles·wire inventory가 통과했다. 테스트 로그는 컴파일에서 끊겼고 현재 PID와 종료 영수증이 없다. 관측된 본문은 0건이다. 기존 담당이 최종 상태를 확인하고 필요하면 같은 소유 레인으로 재접수한다. [분리 후보](/Users/songmin/Library/Caches/quanta-index/q02-clean-pair.vq8keV7R/source) · [실행 로그](/Users/songmin/Library/Caches/quanta-index/q02-clean-pair.vq8keV7R/nextest.log)
- **종료 조건.** Q 후보의 기존 wire·SDK·UDS를 확인하고 합류한다. 소유 S 레인에서 커밋된 형제 Q로 실제 컴파일과 ranked·공개 파일 Release exact를 판정한다. 외부 repo 행, 같은 view의 범위 변경, 늦은 응답을 검증하고 두 호출 모두 세션과 Original grant를 회수한다. 커밋된 wire inventory·모듈/공개 API 기준선을 함께 확인한다.

<a id="q01"></a>

### 1. Q01 · 게시 요청 보존을 Catalog 상태 전이에 합류

- **현 코드와 실패.** 자동 retention에서 현재 Source/게시 요청의 자식 참조가 `1 → 0`으로 회수된 뒤 보호 route sealing이 실패했다. `publication_request_custody.rs`와 적용 지점은 공유 작업본에 있다. 기존 operation-key 상한 `b7199d112`는 `main`에 있다. [RED와 후보 실행](nov-24-native-enhancement/tickets/Q01-sdk-codesearch.md#현황)
- **코드 경계.** [게시 custody](../../crates/quanta-index-catalog/src/native/authority/publication_request_custody.rs), [Catalog 전이](../../crates/quanta-index-catalog/src/native/authority.rs), [terminal 회수](../../crates/quanta-index-catalog/src/native/authority/terminal_custody.rs), [capture/import 스키마](../../crates/quanta-index-catalog/src/native/authority/capture_format.rs)를 함께 추출한다. 한 트랜잭션에서 현재 유효한 게시와 Source origin 요청의 보유권을 바꾸고 마지막 역할을 벗어난 요청만 재큐한다. 레거시 행에 대한 초기화와 재진입에서 중복 해제·재큐를 막는다. 게시 모듈과 terminal 모듈 양방향 참조는 후보에서 검사하고 남아 있으면 큐 원시 연산 또는 공유 계약을 Catalog 하위 경계 한 곳으로 내린다.
- **종료 조건.** projection-only 게시와 재시작 후 origin이 남고, 후속 Source 게시로 마지막 역할이 빠질 때 한 번 회수된다. 자동 retention 도중 기존 CLI 커서가 읽히고 보존 floor를 넘으면 계약대로 거절한다. 같은 후보에서 custody exact, Catalog lib, 공개 CLI와 보호 Source/History import를 확인한다. 이전 공유 후보는 Catalog exact 4/4, lib 498/498, 자동 retention CLI 1/1, 보호 import·History 2/2다. 합류 소스가 다르면 영향 exact를 다시 실행한다. Catalog 모듈 순환, 공개 API, 스냅숏 스키마 검사를 확인한다.
- **역할 증거 수리.** 이전 후보는 역할 행 단독 유실을 레거시로 해석했다. 별도 3파일 후보가 전역 포맷 표식과 workspace 역할 증거를 추가하고 게시 트랜잭션에서 함께 쓴다. 진짜 구형 DB와 기존 역할을 가진 구형 DB의 이행, 행·테이블 단독 손실, digest·revision 불일치, 증거 쓰기 실패 시 롤백 회귀가 있다. patch 적용·형식 검사는 통과했고 후보 Rust는 `NOT_RUN`이다. 단일 손실 검증 범위와 이행 비용을 실제 SQLite 호출에서 확인한 뒤 합류한다. [선택적 차이](/Users/songmin/Library/Caches/quanta-index/q01-role-loss-red.d3Xos4/q01-role-latch-candidate.patch)
- **독립 SDK 합류 경계.** 공유 [CodeSearch](../../crates/quanta-index-sdk/src/client/native_code_search.rs#L56)의 활성 view 커서 64개 상한, 동일 커서 교체와 보호 revision 결속을 기존 SDK 30/30·UDS 11/11 후보에서 추출한다. 초과 입장에 기존 커서가 유실되지 않고 완료·교체가 슬롯을 돌려주는지, 다른 repo/revision을 거절하는지, CLI 프로세스 재개가 유지되는지 본다. late Open/Renew/Release ACK는 `72e018ef6`에 합류했고 해당 SDK 후보 19/19을 인수한다. S의 실제 제품 Release는 [clean S/Q 항목](#q02-clean-pair)에서 받는다.
- **B8 발췌와 예산.** 공유 [Runtime 발췌](../../crates/quanta-index-searchd-runtime/src/native_code_search_excerpt.rs)와 [공개 UTF-8 SDK/UDS 회귀](../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/code_search_frontdoor.rs#L1600)의 검증 힌트·예산 checkpoint·대표 위치 변경을 기존 B8 담당이 hunk 단위로 인수한다. 동결 UDS 1/1의 매치 바이트 `121..137`, 발췌 `2..256`, 원문 2행, highlight offset 119·길이 16을 고정한다. 최소 예산 거절과 P01의 단일 물리 fetch 계수를 함께 확인한다.

<a id="q02-witness"></a>

### 2. Q02 · 본문 조회 전에 요청 저장소로 witness를 한정

- **현 코드와 실패.** [Text 계획](../../crates/quanta-index-lexical/src/native/text_query.rs)에서 범위를 적용하기 전에 [repo predicate](../../crates/quanta-index-lexical/src/native/text_repo_predicate.rs)가 witness를 준비한다. 수정 전 같은 A 요청에서 B를 추가하자 결과는 같았고 본문 조회가 1회에서 4회로 늘었다. 공유 수리는 인증된 `RepoId`와 [Core Source exact 조회](../../crates/quanta-index-core/src/index/source_paths.rs)를 연결한다. 공유 [Contract wire](../../crates/quanta-index-contract/src/native_protocol/read_session/path_page_scope_wire.rs)와 [SDK admitted 회귀](../../crates/quanta-index-sdk/src/native_uds/read_session/admitted/tests.rs)도 같은 후보로 결속한다. [실제 RED·컴파일·집중 레인](nov-24-native-enhancement/tickets/Q02-query-scope.md#보호-경로의-repohasfile-조회-범위)
- **코드 경계.** repo는 경로 문자열에서 유추하지 않고 선택 뷰의 인증된 Source owner를 사용한다. 그 owner에서 witness·긍정/부정 집합을 평가한다. 요청 repo·고정 뷰·질의를 커서와 순위 키에 결속하고 SDK는 정상 wire에서도 외부 repo 응답을 거절한다. 동일 작업을 S Source-only 페이지 호출에서 다시 구현하지 않고 인증 ID를 기존 Q API에 전달한다.
- **종료 조건.** 혼합 뷰에서 A의 행·count·본문 조회가 A 전용 뷰와 같아야 한다. B에만 있는 조건의 긍정 결과 0, 부정 결과 A 1, B witness 본문 손상 시 A 범위 정상과 무범위 `CorruptObject`를 확인한다. B 객체 I/O 격리는 포트에서 관측한다. 범위 생략·변경 커서와 외부 repo 응답을 거절한다. [UDS 재현](../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/repo_predicates.rs)과 wire·SDK admitted exact를 같은 소스로 실행한다. 기존 혼합 CodeSearch 1/1과 wire 3/3의 성공 범위는 이 witness 수정 후 본문과 별개다.
- **실행 귀속.** `e6e2e616f780` 기반 동결 소스의 34/34에는 witness UDS 2/2와 admitted SDK 1/1이 포함된다. Q02만 분리한 합류본 및 S/Q 페어 결과는 각각 [선행 항목](#q02-clean-pair)에 결속한다. [34/34 원장](oct-22-finalizing/VALIDATION.md#dec-04-q02i01-집중-본문-검증)

<a id="q02-witness-pages"></a>

### Q02 후속 · 다른 저장소 경로 수와 witness 예산을 분리

- **P2 근거.** exact repo 본문 조회 이후에도 [witness 준비](../../crates/quanta-index-lexical/src/native/text_repo_predicate.rs#L507)는 전체 `SourceCut.paths`를 페이지 순회한다. 후보 회귀는 A 경로 3개와 B 전용 129개로 128행 경계를 넘기고 Source 경로 root의 scan 수를 비교한다. 적용 검사만 통과했다. 예산에 따른 호출 실패는 현재 `NOT_RUN`이다.
- **종료 조건.** 기존 오너가 A와 예산을 고정해 B-only 증가의 양성·부정 결과와 map scan을 확인한다. repo별 구조가 필요하면 검색 비적격 파일을 포함한 전체 SourceChange를 받아 Tree와 Layered를 같게 처리한다. repo 이전·동일 경로·삭제·offline restore를 포함하고, 정확한 Source cut/Text member에 결속하며 무범위 검증을 보존한다. [원 회귀와 구조 경계](nov-24-native-enhancement/tickets/Q02-query-scope.md#보호-경로의-repohasfile-조회-범위)

<a id="i01"></a>

### 3. I01 · 전수 매치의 이어 읽기와 실제 UTF-8 비용을 결속

- **현 코드.** 공유 [매치 스캔](../../crates/quanta-index-lexical/src/native/text_match_scan.rs)에는 `paid_utf8_text`에 의한 본문 전체 검증 비용과 [같은 줄의 resume 모듈](../../crates/quanta-index-lexical/src/native/text_match_scan/search.rs)이 있다. 새 동결본 `e6e2e616f780` 기반의 수정 후 Lexical 31/31을 확인했다. 그중 `LEAK` 1건은 동일 바이너리 단독 재실행 1/1에서 표시되지 않았다. 이는 총 34/34에 포함된 본문이다. 독립 합류본과 명시 cache 설정의 공개 UDS 재실행은 남았다. [티켓과 실행](nov-24-native-enhancement/tickets/I01-match-occurrences.md)
- **코드 경계.** 저장된 시작점은 고정 뷰, Source 본문, 질의와 커서에 귀속한다. 캐시 미스·불일치·이전 커서는 기존 위치 확인 절차를 사용한다. look/zero-width 매치와 UTF-8 경계 및 CRLF를 보존한다. 실제 Source fetch와 전체 본문 UTF-8 검사 각각의 비용을 청구하고 전체 페이지를 확정하기 전에 예산을 판정한다.
- **종료 조건.** [Lexical exact](../../crates/quanta-index-lexical/src/native/text/tests/match_scan.rs)와 [공개 UDS](../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/text_matches.rs)에서 고정 원문/독립 `rg` 오라클의 순서·바이트 범위가 페이지 연결과 일치한다. 긴 UTF-8/CRLF/빈 줄 입력의 241페이지, 한 응답 중 동일 본문 한 번 fetch, 늦은 재개 작업량, 한 바이트 부족 시 페이지 전체 거절을 확인한다. 캐시 없는 경로의 결과도 같은 오라클과 비교한다.

<a id="q03"></a>

### Q03 · 필수 literal과 안전한 Unicode/NOT 후보만 기존 레인에 합류

- **현재 확인.** TreeV1·LayeredV2 4,097파일 공개 호출은 `123aa333d` 기반 작업본에서 2/2였다. 공유 [필수 literal](../../crates/quanta-index-lexical/src/native/text_required_literals.rs)의 Unicode fold와 예산, [공개 NOT 회귀](../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/literal_anchor.rs)는 현재 커밋과 차이가 있다. 실제 Q03 후보의 코드와 hunk를 먼저 대조한다. P02 생성 단계 진단과 Q02 범위 변경은 각각 원 소유 후보에서 가져간다.
- **기한 실패 수리.** 후속 4,097파일 실행은 Source 게시와 봉인 이후 첫 SDK IPC 호출이 29,985ms에서 취소되어 **0/1 · exit 100**이었다. 별도 계측에서 Tree 희소 AND는 19.462초 중 posting 조회·검증에 19.032초를 썼고 이어진 CLI는 29.994초에 실패했다. Layered의 조회·검증은 6.095초였다. 기존 packed block 재사용, 중복 gram 조회 제거와 Tree의 빈도 경로를 후보에 결속한다. 이후에도 30초를 넘기면 관측된 posting/객체 검증 비용을 같은 레인에서 수리한다. EOF DF와 뒤쪽 비선택 posting 손상·점수 비트·취소 전파가 회귀의 기준이다. [실패와 구간 계측](nov-24-native-enhancement/tickets/Q03-regex-budget.md#4097파일-공개-질의-실패-rca)
- **종료 조건.** 기존 TEXT 담당이 Unicode case folding과 Word Boundary/NOT의 필수 literal이 안전한 상한이라는 독립 원문 오라클을 유지한다. 제한을 넘는 경우 비용을 검증하고 typed 예산 거절 계약을 지킨다. 실제로 반영한 소스에서 동일 Source cut의 양쪽 레이아웃, SDK·CLI, 넓은 OR·NOT, 희소 AND의 결과와 30초 조건을 다시 귀속한다. [Q03 후보와 과거 timeout](nov-24-native-enhancement/tickets/Q03-regex-budget.md)

<a id="ipc-ci"></a>

### IPC·CI · 이미 작성된 취소 수리를 소유 변경으로 합류

- **IPC.** 첫 product-frame write가 0바이트를 보낸 상태에서 취소된 요청은 기존 typed `RequestNotSent` 원인을 유지한다. 공유 수리와 exact가 있고 해당 Rust 실행은 입장 대기에서 멈춰 본문 `NOT_RUN`이다. 같은 후보에서 0바이트·일부 write·정상 송신을 대조해 연결 재사용과 재시도 권위를 확인한다. [IPC 경계](../../crates/quanta-index-ipc/src/server.rs#L4088) · [회귀](../../crates/quanta-index-ipc/src/server.rs#L4387)
- **CI.** 공유 작업본의 Nextest 자식 등록 직후 중복 신호 전달 수리와 일반/proof 실행 경로 통합을 기존 담당이 추출한다. 기존 Python 러너 72건, 취소·기동 6건, CLT coverage 5건은 각 후보에 귀속한다. 합류본에서 등록 전후 `SIGINT`/`SIGTERM`, exit 130/143, 슬롯 정산과 중단한 proof의 성공 미게시를 확인한다. `main`에 들어간 Cargow의 daemon custody·feature/target·LCOV 수집은 기존 결과를 인수한다. [실행기](../../tools/ci/run-local-test-scope.py#L398) · [프로세스 회귀](../../tools/ci/tests/test_run_local_test_scope.py#L854)

<a id="q02-s01"></a>

### 4. Q02/S01 · typed repo·revision과 복원 Source 범위를 끝까지 연결

- **현 코드.** [공용 제약 DTO](../../crates/quanta-index-contract-base/src/query/constraints.rs)에 typed path·lang이 있고, 인증 메타데이터를 쓰는 Native repo/lang 조건과 [고정 뷰 revision 해석](../../crates/quanta-index-sdk/src/native_uds/root_scoped_view.rs)이 있다. 공용 typed repo identity·revision과 수집/복원 권위의 완전한 결속은 열려 있다. [Q02 작업 범위](nov-24-native-enhancement/tickets/Q02-query-scope.md#작업-범위)
- **코드 경계.** S01은 실제 수집·제외 경로, 콘텐츠 식별, repo·revision, Git HEAD/index와 ignore 정책을 인증 가능한 Source/cut에 묶는다. Q02는 이를 공용 DTO, 메모리 입장, Text/overlay·Semantic·DSL·History 후보 제한과 커서로 내린다. Q01은 SDK·CLI를 연결한다. revision 생산자가 없는 `repo@rev`와 필요한 메타데이터를 증명할 수 없는 복원 뷰는 명시적으로 거절한다. [S01 권위](nov-24-native-enhancement/tickets/S01-corpus-reconciliation.md)
- **종료 조건.** 동일 상대 경로의 두 repo, 삭제 항목, 낮은 점수의 유일한 허용 언어, revision 불일치 및 메타데이터가 없는 복원 뷰를 고정 오라클로 판정한다. 제한은 `matched`와 top-k 전에 적용한다. 후속 게시 뒤 기존 핀은 같은 결과를 유지하고 다른 view/repo/revision에는 기존 커서를 사용할 수 없다.

<a id="s01-exclusions"></a>

### S01 후속 · 제외 경로 기록을 정확한 capture에 결속

- **현 코드.** S 격리 `d7c9af4e048`은 첫 pinned scan에서 제외 사유를 기록하고, 제외 조상에 포함된 중첩 디렉터리는 별도 제외 행을 발급하지 않는다. S `main`에는 미합류다. 기존 QBC는 먼저 구형 lock에서 **exit 101**, 최신 S에 재기준화한 후계는 Xcode SDK TAPI/`ld64.lld` 불일치로 **exit 101 · 본문 0/1**이었다. 같은 QBC 선택자에 호환 CLT 15.5 SDK를 적용한 본문과 SDK 소비 회귀를 인수한다. 완전 명부 발급과 운영 감사 소비 연결은 별도 구현으로 남아 있다. [S01 현행·P2](nov-24-native-enhancement/tickets/S01-corpus-reconciliation.md) · [후계 종단 영수증](/Users/songmin/Library/Caches/semantica-codegraph-v2-target/quanta-build-cli/_state/execution-roots/semantica-codegraph-v2-s01-policy-pruned-dec04-cb61b51292dd/lanes/s01-policy-capture-dec04-snapshot-artifact/verification-results/20261203T220421.480871Z-9442f2d91c50/receipt.json)
- **종료 조건.** Git HEAD·index·ignore 정책 및 포함/제외 원인을 같은 닫힌 capture와 Source cut에 봉인하고 운영 감사가 그 기록을 사용한다. 제외 조상 아래 `tests/.private`·`tests/target`에서 중복 행 0, 형제/기존 분류 유지, 대량 제외의 예산 제한을 확인한다. 이벤트 유실·오프라인 편집·HEAD/ignore 전환 후 포함 파일·본문 해시·제외 사유가 독립 FULL/DELTA 오라클과 맞아야 한다.

<a id="d02"></a>

### 5. D02 · Q 원본이 손상된 상태의 독립 Source 재빌드와 절체

- **현 코드.** scrub 자동 입장·roster·bounded 검증은 구현돼 있다. `1f2a1cd88`은 후보 데몬이 준비된 뒤 S producer와 Source를 다시 확인한다. 대응 후보의 launcher 테스트 173건 통과와 Linux 전용 5건 skip은 D02 티켓에 있다. 정상 RestoreForward는 이전 Q Root/Source 인증과 원본 대조를 한다. 해당 원본이 손상된 경우에 이 경로로는 parity proof를 만들 수 없다. [기존 Native 보유](../../crates/quanta-index-searchd-runtime/src/native_boot/restore_forward/held_previous_native_v1.rs) · [보존 대조](../../crates/quanta-index-searchd-runtime/src/native_boot/restore_forward/preserved_native_v1.rs) · [D02 잔여](nov-26-remaining/tickets/03-native-source-scrub-rebuild.md)
- **코드 경계.** D02/D01은 S01의 인증된 전체 파일 명부·본문 digest·Source cut으로 새 incarnation의 FULL을 만든다. 기존 `recover-native`는 후보 대조 전에 이전 BOOT의 보호 객체 전체를 읽으므로 별도의 손상 복구 인증이 필요하다. 이전 선택·incarnation·offline Catalog·History와 fenced producer outbox를 확인한다. 예외는 같은 cut의 Source record가 가리키는 정확한 body leaf에 한정하고, 그 ref가 요청·History·projection 등 다른 보호 역할에도 필요한 경우 거절한다. 후보의 완전한 경로·본문·cut을 독립 manifest에 대조한 뒤 기존 예상 HEAD CAS·fsync·동일 키 정산 경계에 연결한다. 정상 RestoreForward와 기존 signed Source-only 복구는 각자의 현행 검증을 유지한다.
- **종료 조건.** 손상한 Q leaf를 숨긴 fixture에서 해당 leaf를 읽지 않고 복구하며 새 PID의 SDK 결과를 독립 FULL과 대조한다. 승인 누락·cut 불일치·stale HEAD·취소는 선택을 바꾸지 않는다. CAS 전후 장애와 ACK 유실에 같은 요청의 게시가 한 번뿐이고, 기존의 유효 핀을 보존하며 손상 root는 격리 상태를 유지한다. 실제 운영 검증은 승인 Source와 설치 후보를 별도로 받는다.
- **현재 회귀 범위.** 실제 leaf 삭제→이전 BOOT의 typed 거절→선택 bytes·inode 보존→복원 후 동일 nonce 인증을 검사하는 Linux 테스트는 현행 소스에 적용 가능한 격리 patch로 있다. Rust 본문은 `NOT_RUN`이다. 이 fixture는 이전 BOOT 인증을 호출하며 전체 `recover-native`의 FULL·CAS·ACK 성공은 위 종료 조건으로 확인한다. [회귀와 손상 경계](nov-26-remaining/tickets/03-native-source-scrub-rebuild.md#현재-경계)

<a id="d02-producer-exec"></a>

### D02 선행 · Source producer의 검증 내용과 실제 실행을 결속

- **실제 실패.** `d58be17e8`의 기록에서 준비 후 SHA 검사와 실제 프로세스 실행 사이 파일 교체·동일 inode 내용 변경을 별도 검증했다. 양쪽 모두 검증되지 않은 내용이 실행되어 **0/2 · FAILED · exit 1**이다. 기존 selection은 보존되고 후보·BOOT는 게시되지 않았다. 기존 `1f2a1cd88`의 준비 대기 회귀 173건은 해당 선행 검사 범위다. [D02 실패 원장](nov-26-remaining/tickets/03-native-source-scrub-rebuild.md) · [launcher 실행 경계](../../tools/deployment/launcher.py#L1406)
- **코드 경계.** Q는 해시한 파일을 닫고 `Popen`에서 경로를 다시 연다. 기존 Rust 실행 도구는 Linux의 sealed memfd를 제공한다. S signed Linux의 `/proc/self/exe` 검증은 설치 이미지의 dev·inode·길이와 일치해야 하며, scan worker도 canonical 실행 경로를 대조한다. 현재 계약 아래 임시 사본만 실행하면 정상 signed 기동이 거절된다. Q launcher·S 설치 신뢰 담당이 설치 권위와 커널 실행 객체를 함께 결속하는 공통 경계를 정한다. root 소유·쓰기 금지 설치 조건과 비서명 개발 경로의 차이를 각각 검증한다. [공용 실행 custody](../../shared/quanta-explicit-fd-process/src/lib.rs) · [S 실행 이미지 검증](../../../semantica-codegraph-v2/crates/quanta-cli-server/src/main.rs#L202)
- **종료 조건.** D02/D/E08이 검증된 실행 이미지와 커널 실행 객체를 결속한다. 기존 역할·서명·승인 worker 계약, 후보 잠금 FD 인계·프로세스 정리를 유지한다. 두 결정적 회귀와 정상 기동을 같은 실행 경계에서 확인하며 거절 시 자식 실행·selection/CAS/BOOT 부수 효과가 0이어야 한다. 플랫폼별 지원은 승인 설치 경로에 맞춰 검증한다.

<a id="store-v4"></a>

### 6. Store V4 · 설치 backing의 물리 불변성과 HEAD 검증

- **현 코드.** S의 [Store V4 구현](../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-session-backend-owner/src/durable_normal_source_attribution_generation_store_v1/source_tree_manifest_v4.rs)에서 change rows/C1 재사용, 경쟁 HEAD 거절, sync 복구와 Unix 디렉터리 교체 검사는 구현돼 있다. stage와 HEAD 선택은 여전히 전체 census/body를 검증한다. [01 현행 판정](nov-26-remaining/tickets/01-store-sparse-warm-commit.md)
- **코드 경계.** 객체의 바이트·이름공간·회수 수명을 설치 backing이 실제로 보호하고, 그 권위를 동일 Store·repo·predecessor·target·C1 roots에 결속한다. stage부터 durable HEAD까지 권위가 유효할 때만 인증된 기존 객체를 재사용한다. cold/FULL, 권위 없는 재개는 전체 검증을 유지하거나 계약된 typed 거절로 끝낸다.
- **종료 조건.** 한 파일 warm DELTA에서 무관 객체 open/read/hash 0, 바뀐 객체 검증과 최종 FULL 대조를 실제 포트에서 관측한다. 대상 교체·손상, 수명 만료, HEAD 경쟁, ENOSPC와 sync 뒤 응답 유실에서 허용된 복구 또는 거절을 확인한다. 비용 카운터만으로 물리 보유나 I/O 생략을 판정하지 않는다.

<a id="itemindex"></a>

### 7. ItemIndex · 변경 범위만 읽는 생산·소비 경로와 실패한 설치 exact

- **현 코드와 실패.** S의 `EvidenceMapCount`/`EvidenceMapRows`는 전체 순회한다. 생산자 census 3/3은 통과했다. 설치 SDK `66031b333b3`는 두 exact가 시작한 뒤 스택 오버플로·SIGABRT로 완료 0/2, 각각 exit 101이었다. `be454505ce1`은 첫 admission/prepare 경계의 큰 상태를 힙으로 옮겼고 `3ec72554d31`은 별도 제품 worker의 큰 bootstrap future에도 수리를 추가했다. 현 S `main`에는 두 스택 후계가 미합류이고 새 설치 exact는 0/2 `NOT_RUN`이다. [Evidence 코드](../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/sdk/search_builder_retrieval_helpers/native_evidence_v3.rs#L367) · [후계와 진단 로그](nov-26-remaining/tickets/02-itemindex-sparse-delta.md)
- **코드 경계.** SDK/QE 기존 담당이 설치 실패를 별도 재현하고 문제가 있는 호출·데이터 경계를 수리한다. Current의 인증된 이전 결과와 변경·삭제·rename 범위를 seal/Evidence/V9 및 실제 SDK 소비까지 전달한다. Source·Current·QE의 선택을 같은 generation에 결속한다. 결정적 재현에 근거해 수리하며 스택 크기 상향만으로 처리하지 않는다.
- **종료 조건.** 실패한 설치 exact 2/2의 실제 본문을 확인한다. 변경·삭제·rename·empty와 FULL fallback에서 누락 없이 독립 FULL과 동일한 결과를 반환한다. 무관 Source/QE 조회 0과 공개 계약상 전체 Evidence 출력 비용을 별도 관측한다. 생산자 census 통과와 실제 설치 합격을 각각 기록한다. [S02 DELTA 계약](nov-24-native-enhancement/tickets/S02-single-edit-delta.md)

<a id="source-v2"></a>

### 8. S02 · C1 발급 뒤 전체 V1 pin·revision 투영을 줄인다

- **현 코드.** Facts·disk의 staged V4에서 C1 roots를 전달하고 SDK는 지원 입력에 V2 발급을 사용한다. `issue_ordered_original_from_c1_v2`는 내부에서 `issue_prepared_delta_query_pin_v11`로 V1 호환 pin을 생성한다. 전체 identity 헤더와 flat digest, InputStore의 전체 revision 투영은 남아 있다. [발급 코드](../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/orchestration/generation_source_closure/closure/original_successor_v11.rs#L1651) · [S02 현재 범위](nov-24-native-enhancement/tickets/S02-single-edit-delta.md#작업-범위)
- **코드 경계.** 새 발급 헤더와 InputStore 소비를 같은 인증된 C1·이전 원본 pin·target revision에 결속하고 인증된 변경 행만 적용한다. 기존 V1 독자와 FULL·재개는 기존 검증 경로와 호환한다. Store 물리 검증 및 ItemIndex의 QE·Evidence 합성과 별도로 비용을 판정한다.
- **종료 조건.** 공개 SDK·Watch의 한 파일 변경, 삭제, rename 및 재시작을 독립 FULL과 대조한다. 같은 path+다른 내용, 다른 predecessor/C1과 변경 집합 불일치는 거절한다. 몸체 물리 조회, identity/header 방문, revision 생성, QE/Evidence 방문의 실제 수를 각각 확인한다.

<a id="cold-sdk-watch"></a>

### S SDK/Watch · cold 호출과 ACK된 DELTA 승계 확인

- **현 코드.** Watch V16 Runtime은 동일 Source의 Target을 `restore_delta_v16`으로 넘긴다. IFX150 티켓에서 S SDK trait 구현의 공유 작업본과 cold Apply/Rollback 연결을 별도 인계했다. SDK V7 predecessor 판독 및 승인된 Normal 경로의 staged Host 검사는 있다. 기존 담당이 trait의 `main` 귀속 및 공개 cold Apply/Rollback의 호출 도달성을 확인한다. 빠진 진입점이 있으면 그곳에서 원 ACK·Source cut에 결속된 DELTA QMP 복구와 live successor Host를 기존 writer에 연결한다. [IFX150 기존 복구 오너](nov-26-remaining/tickets/04-ifx150-source-publication-integration.md) · [RepoMap SDK/Watch 담당표](nov-23-repomap-retirement/README.md)
- **종료 조건.** 승인 동일 S/Q 설치에서 Watch V16, 공개 cold Apply/Rollback을 각각 실행한다. 이전 ACK의 정확한 Source·Q peer·Host를 읽고 조회 결과를 독립 FULL과 대조한다. 동일 요청 재시도에 추가 CAS/Q 게시 0, 승인되지 않은 Host·peer 또는 Source 변경에 효과 0, 응답 전후 재시작 시 정산이 같은 결과에 수렴해야 한다. 이미 합류한 Q HistoryCut V2와 기존 IFX150 응답 유실 수리는 원 티켓에서 수용한다.

<a id="lance-settlement"></a>

### Semantic B · 실제 Lance 작업 종료까지 조회·봉인 권위를 보유

- **현 코드.** 조회와 seal row 검증에는 private read 중단 경로가 있다. 조회 오류 뒤 tail과 seal write/index의 vendor 작업 종료까지는 별도 정산이 필요하다. parked row-read 및 cancel 후 쓰기 정산 회귀를 같은 생산 경계에 결속한다. [조회와 row 검증](../../crates/quanta-index-semantic/src/native/ann_lance.rs#L576) · [쓰기 정산](../../crates/quanta-index-semantic/src/native/ann_lance/write_settle.rs)
- **할 일과 종료 조건.** 실제 flat·IVF의 첫/후속 배치와 write·index·row 검증을 중단한다. vendor 작업이 끝날 때까지 pin·메모리·scratch·실행 예약을 보유하고 한 번에 정산한다. 첫 원인 보존, 경쟁 요청의 조기 재사용 거절, 실패와 재시작 뒤 기존 뷰 유지가 합격선이다. Product4K 성능 코드는 같은 후보의 최초 병목을 재현한 기존 B 담당에서 정한다. [B 제품 판정](nov-21-bugbash-source-advance-4k/04-product-acceptance.md)

<a id="tantivy-migration"></a>

### Tantivy · 유지 계약의 대체 테스트와 누락 증거를 닫는다

- **실제 게이트.** source/dependency inventory는 통과했다. `--check-migrations`는 **FAILED · exit 1**이다. Lexical 원 ID는 `sealed_manifest` 42개, `text_authority_shards` 7개, `tantivy_smoke` 41개다. Runtime의 현행 증거 9그룹과 독립 exact 4개는 `NOT_RUN`이다. 기존 roster에서 ID별 대체 oracle, fixture와 실제 제품 호출을 대조한다. 빠진 유지 계약은 해당 오너가 회귀를 채우고 의도적 퇴역은 승인된 처분에 결속한다. 최종 승인 Linux의 Native 대체 126개와 old-Q 유지 2개는 그 다음 검증 단계다. [대응 기준](nov-20-native-cutover-closeout/tickets/04-maintained-test-migration.md) · [퇴역 게이트와 원 ID](nov-20-native-cutover-closeout/tickets/06-tantivy-retirement.md)

<a id="c04"></a>

### 9. C-04/D · 승인 Native V5 Required → V7 FD6 양성 설치 fixture

- **현 코드.** Q의 V7 preflight와 요청 재정산은 구현돼 있다. S의 기존 AST-head 두 번째 RestoreForward fixture는 V5 SQL/Source 경로와 재기동을 검증한다. V5 Required의 실제 History와 signed V7 FD6를 함께 통과시키는 분기·fixture·launcher 등록이 남았다. [C-04 코드와 입력](nov-23-repomap-retirement/04-integration-acceptance.md#c04-fd6-remaining-code)
- **종료 조건.** `installed_native_ast_head_restore_forward_preserves_source_v1`을 확장해 기존 V5 대조군과 V7의 실제 signed envelope·FD6를 실행한다. V7에 별도 RepoMap 선택이 없음을 확인하고 이전 Source operation·request ref·view·cut 및 History census를 새 PID 결과와 대조한다. ACK 유실 뒤 같은 요청을 재정산하고 추가 CAS는 0이어야 한다. 승인 입력과 동일 설치 후보는 `BLOCKED`다. 별도 Legacy RepoMap root 및 보호 route 없는 이전 Native 지원은 실제 배포 입력과 정책을 받은 뒤 판단한다.

<a id="e08-actions"></a>

### E08 · 승인 Linux 대상의 게시·독립 관측·복구 어댑터 연결

- **코드 경계.** 공용 proof 정책과 운영 결과 검증기는 있다. 대상과 복구 정책을 확정한 뒤 기존 runner에 실제 게시·활성화·복구 action 및 독립 observer를 연결한다. 동일 후보의 Source cut·History high-water·이전 writer fence·outbox 정산을 검증한다. 최초 durable commit 전에는 승인된 이전 상태 복귀를 연결하고, durable commit 뒤에는 기존 RestoreForward를 사용한다. [E08 운영 계약](nov-20-native-cutover-closeout/tickets/08-release-activation.md#release-gates) · [P11 authority](../../tools/ci/proof-authority.toml#L664)
- **종료 조건.** 실제 승인 대상의 정상 CAS 1회, ACK 유실 후 추가 CAS 0, 새 PID의 Source·History·검색과 서명 선택을 독립 관측자에서 확인한다. P07 CURRENT 및 운영 대상 입력은 `BLOCKED`, 실제 설치·활성화 본문은 `NOT_RUN`이다.

## 합류 시 확인할 기준선과 검증 잔여

- **Contract 기준선.** clean 기준 수정 `6c398f1d0`는 `main`에 있다. 이번 공유 작업본의 `python3 tools/ci/lint/check-cargo-modules-snapshot.py --packages quanta-index-contract`는 **`FAILED` · exit 1**이다. 현 스냅숏 대비 `NativeImportOperationsV7`과 `path_page_scope_wire::Fields`가 생성 목록에 추가된다. 각각 FD6와 Q02 소유 후보에서 관련 기준선과 공개 API/wire를 함께 확인한다. 기존 공유 기준선에도 여러 소유자의 변경이 섞여 있다. [기준선](../../tools/ci/lint/baselines/cargo-modules/quanta-index-contract.txt)
- **최종 Tantivy 검증.** Native 대체 본문 126개와 승인 old-Q 유지 본문 2개는 **0/128 `NOT_RUN`**이다. [이관 코드·증거 선행](#tantivy-migration)을 닫고 clean Linux·old-Q 승인 입력과 hosted job을 같은 출하 후보에 결속한다.
- **이 채팅의 로컬 완료.** P01 순위 캐시·계측, P08 정상 종료, I03 오버레이 격리, QDL1 거절 기한, 보호 스냅숏 typed 취소, sparse 사전·마지막 pin 회수, Rust 모듈 구조, 같은 프로세스 ReadSession 재기동의 기존 수정은 `main`과 [마감 원장](oct-22-finalizing/VALIDATION.md#dec-04-14일-감사-로컬-마감)에 귀속한다. P01 운영 기본 cache 0과 명시 양수의 같은 Source·설치·질의 차등 및 SDK p95/p99, P08/V03 signed Linux, IFX150의 제품 DELTA는 기존 설치 레인에서 처리한다. [P01](nov-24-native-enhancement/tickets/P01-ranked-pagination.md) · [V03](nov-24-native-enhancement/tickets/V03-signed-release.md) · [IFX150](nov-26-remaining/tickets/04-ifx150-source-publication-integration.md)
- **S Source-only SDK.** 티켓에 비어 있다고 적힌 staged Host는 현 S 코드에서 승인된 `NormalOriginal` 예약을 통해 준비된다. 공개 전에는 staged Host와 signed Q checkpoint를 함께 검사하고 Source receipt·원 세션·peer를 재검증한다. Source-only 예약이 없는 일반 분기는 Host를 전달하지 않는다. 기존 SDK 레인에서 실제 승인 설치의 예약 → stage → 정상 게시와 재입장을 확인한다. 추가 연결 작업은 빠진 제품 진입점을 확인한 경우에만 그 진입점의 담당에게 둔다. [S stage](../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/mutation_api/recorded_rollback_product_transaction_v1.rs#L1048) · [S 게시 전 재검증](../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/mutation_api/publication_transition_v11.rs#L111) · [기존 설치 티켓](nov-23-repomap-retirement/04-integration-acceptance.md)
- **운영 공급.** 운영 Catalog의 applied/materialized 관측과 승인 게시, Linux 게시·복구 action과 독립 observer는 각 기존 레인에서 결속한다. 실제 내구 관측과 동일 후보의 서명·결과를 사용한다. [S 운영 백로그](../../../semantica-codegraph-v2/docs/plans/dec-4-remaining-work/remainings-1.md) · [E08 코드 경계](#e08-actions)
- **I02 제품 결정.** Native Text의 정의 조건은 현재 SDK·raw daemon에서 명시적으로 거절한다. 정의 검색이 출하 범위에 들어오면 기존 구조·심볼 생산자의 정의 신원과 Q02 범위를 재사용한다. 퇴역을 택하면 거절·대체 경로와 실제 호출자 이관으로 닫는다. [I02](nov-24-native-enhancement/tickets/I02-symbol-definitions.md)
- **P02 물리 비용.** Tree no-op 재사용과 로컬 partition 메모리 회귀는 기존 결과를 인수한다. 공유 Layered 단계 계측의 후보 귀속, 16-layer와 비어 있지 않은 DELTA의 read/write/sync, compaction 피크 디스크, 독립 FULL과의 데이터·순위 일치를 기존 TEXT에서 확인한다. 실제 원인과 새 코드 필요 여부는 이 실행에서 판단한다. [P02](nov-24-native-enhancement/tickets/P02-layered-delta-cost.md)
- **P03·V02 품질 및 비교.** P03의 점수·페이지 골든과 평가 도구는 동작 기록이 있다. 독립 식별자/무정답 골든에서 Native/old-Q와 공통 범위의 Zoekt를 같은 분모로 비교한다. V02의 Native etcd debug FULL 기한 초과는 동일 코퍼스·동일 목표 기한에서 최적화 후보로 재현해 원인 오너를 찾는다. 승인 Linux의 양쪽 정확성과 짝 비용은 미실행이다. [P03](nov-24-native-enhancement/tickets/P03-identifier-ranking.md) · [V02](nov-24-native-enhancement/tickets/V02-zoekt-comparison.md)
- **D01·D02 설치 내구성.** D01의 객체/디렉터리 fsync, local ACK/reopen 회귀와 D02 명부·저예산/EOF 수리 `949e8b329`는 기존 검증을 인수한다. 서명 설치 장애·재시작과 E07 디스크 압박에서의 60초 물리 회수는 `NOT_RUN`이다. 별도 승인 입력에서 기존 오너가 수행한다. [D01](nov-24-native-enhancement/tickets/D01-durable-recovery.md) · [D02](nov-24-native-enhancement/tickets/D02-pin-scrub-rebuild.md)
- **V03·P11·제품 규모.** clean Q `b4bf57d25135`의 정책 Python 213/213은 `VERIFIED`다. P07 CURRENT 승인 입력과 P11의 동일 Linux ELF·운영 action·독립 관측자가 필요하며 실제 설치·운영은 `NOT_RUN`이다. SDK60·Large·ANN4K/whole SDK·Hybrid·E07은 기존 원 레인에서 동일 출하 후보로 판정한다. 과거 ANN4K 초기 SourceAdvance와 Product4K materialization timeout을 새 결과로 덮지 않고, 현 후보의 결정적 실패를 생산자 오너에 연결한다. [V03/P11 정책 검증](oct-22-finalizing/VALIDATION.md#dec-04-v03p11-로컬-릴리스-정책-검증) · [제품 수용 07](nov-20-native-cutover-closeout/tickets/07-product-qualification.md)

## 승인 또는 제품 결정에 달린 코드 경계

- **Semantic 후보 파일 저장소 승격.** 현 `with_qualified_memory_uri_candidate`는 Runtime 테스트에서 호출하며 기본은 `Unqualified`다. 제품 승격 시 기존 staging·sealed read·maintenance 권위를 연결하고 `get_ranges`의 범위 개수·총 반환 바이트를 예산에 결속한다. 초과와 overflow는 할당 전에 거절하고 실제 build/search/reopen과 FD·메모리 반환을 검증한다. [후보 등록](../../crates/quanta-index-semantic/src/persisted.rs#L302) · [범위 읽기](../../crates/quanta-index-semantic/src/qualified_fs/candidate_store.rs#L387)
- **RepoMap 이전 root의 물리 퇴역.** D/H·Q Catalog/GC·S Store는 승인된 복구 보존 기간 종료와 active/saved selection, BOOT·백업·outbox·재생·pin 및 lease의 참조 해제를 받아야 한다. 현 [`forget_generation`](../../crates/quanta-index-catalog/src/idempotency.rs#L2380)은 같은 세대의 모든 operation kind를 정산한다. 공유 저널에 유지 ingest가 있을 때는 RepoMap 전용 행·참조 해제가 필요하면 전용 migration/정산을 구현한다. 재시작·중단 재시도, non-RepoMap 행과 Source/History 보존, 이전 inode/할당량·quota 전후를 검증한다. [물리 퇴역 정본](nov-23-repomap-retirement/03-storage-retirement.md)
- **RepoMap legacy 부분 Graph 게시.** S의 현 입력은 전체 `RepoMapSourceBundle`이고 영향 owner 조회 helper는 있다. 유지해야 할 legacy 제품 계약이 전체 처리의 부분화를 요구할 때 S 생산자·Runtime 기존 오너가 정확한 전후 Source/Graph에 파일별 incident/cross-file edge, 원격 chunk, 명시적 retire를 증명해 Required/outbox·cold replay에 전달한다. 기존 R5 caller 본문은 `0/1 NOT_RUN`이다. 유지 owner backing·미변경 rank, rename/delete·incoming edge와 재시작·ACK 재시도를 독립 FULL과 대조한다. 새 RepoMap 게시를 끄는 경로에는 이 기능을 연결하지 않는다. [Legacy DELTA 원장](nov-20-native-cutover-closeout/tickets/06-tantivy-retirement.md) · [S bundle 호출](../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-retrieval-kernel/src/index_sdk_ingress/native_repomap_projection_v1.rs#L33) · [퇴역 정책](nov-23-repomap-retirement/02-quanta-index.md)
- **브랜치 검색의 확장 범위.** ref→commit의 인증·force-push 뒤 stale 게시 방지·고정 exact view는 [Q02/S01](#q02-s01)에 포함한다. hot/cold 다중 ref, 분산 fan-out, 공개 changed 결과 모드와 서비스 기능은 실제 출하 범위가 확정될 때 기존 설계에서 인수한다. [브랜치 설계와 범위](nov-24-native-enhancement/branch-query-audit.md)

## 누락 대조표

원 감사의 first-parent 범위는 `ade5fadc1a084fbb81eba831861e996081d80867`에서 `28784da2692e3bd1c2bdf49fe7c50b99fa4f9471`까지다. Git에서 first-parent 163커밋·merge 1개, 최종 diff 1,993경로, `fc056179d` 로컬 통합의 현재 `main` 조상 관계를 확인했다. 새 항목이 생기면 원 티켓과 이 표에서 담당·상태·검증 경계를 같이 갱신한다. [동결 범위와 최초 통합](oct-22-finalizing/VALIDATION.md#nov-28-local-integration-checks)

| 대조한 원장 | 작업 추적 |
| --- | --- |
| [Native enhancement 16개 티켓](nov-24-native-enhancement/tickets/README.md) | Q01, Q02, Q03, I01, S01, S02, D02의 구현·합류는 본문. I02는 제품 결정. I03·P01·D01은 로컬 완료와 제품 수용. P02·P03·V01·V02·V03은 위 검증 및 운영 수용에서 추적. |
| [11월 26일 잔여 01–05](nov-26-remaining/tickets/README.md) | 01 Store V4, 02 ItemIndex, 03 D02, 04 IFX150·SDK/Watch, 05 P01 순위 비용에 각각 연결. |
| [Native cutover 01–10](nov-20-native-cutover-closeout/tickets/README.md) | 01 Q 회귀·기준선은 로컬 마감과 합류 검증. 02 S Runtime·SDK는 clean S/Q와 SDK/Watch. 03 CP2·07 제품·08 E08은 서명 공급·운영. 04–06 이관·벤치·hosted 증거는 기존 레인. 09 검색·10 IDE는 해당 Q/I 티켓. |
| [RepoMap 퇴역 01–04](nov-23-repomap-retirement/README.md) | S 공급과 SDK/Watch, Q signed V7/C-04, Legacy 이전 root와 물리 퇴역, 설치·운영 수용을 각각 추적. |

기존 14일 통합·interfaces·release·search 참조를 patch-id로 비교했다. 남아 보이는 `53e97b259`의 Contract fixture 정리는 `305c09c66`·`4e35cc0b8`, `7f3a590e7`의 Lexical 테스트는 `cd15caabf`·`224671464` 및 v20 후속과 현재 파일을 대조했다. `025258148`의 BOOT import 대상 테스트 모듈은 후속에서 교체됐고 현 [retained 후보 거절 회귀](../../crates/quanta-index-searchd-runtime/src/native_boot/restore_forward_tests.rs#L1152)가 있다. interfaces와 release 참조에는 patch-id 기준으로 별도 반영할 변경이 없었다.

앞선 감사에서 공유 작업본의 `just rust-module-cycles`는 **`VERIFIED` · exit 0**이었다. 이번 보강은 코드·Git·기존 실행의 정적 대조이며 새 Rust 테스트 본문은 0건이다. 각 코드 항목은 같은 합류 후보에서 결정적 본문과 실제 종료를 확인한 뒤 기존 티켓을 닫는다.
