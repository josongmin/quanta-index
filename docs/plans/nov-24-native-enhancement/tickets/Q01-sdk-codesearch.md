# Q01 · 공개 SDK·CLI CodeSearch 연결

## 현황

**12월 4일 · admitted 세션 ACK main 합류.** Q `72e018ef6`에서 Open·Renew·Release가 송신 전 예산을 검사하고, 서버에서 적용된 뒤 검증한 ACK를 호출자에게 돌려준다. 늦은 조회 데이터와 잘못된 뷰·세션 ACK는 거절한다. `dd478a632`에 합류 diff만 적용한 격리 후보에서 `./scripts/cargow --lane test-workspace-lane nextest run --locked --offline --no-default-features -p quanta-index-sdk --lib --no-tests fail --no-fail-fast --status-level pass -E 'test(/^native_uds::read_session::admitted::tests::/)'`가 **19/19 · exit 0 · VERIFIED**였다. 첫 선택식은 0건으로 **exit 4**를 반환했고, 선택식을 고친 뒤 같은 후보 바이너리에서 본문을 실행했다. 게시 요청 보존 기능과 서명 설치 수용은 별도 검증 범위다. [집중 실행](/Users/songmin/Library/Caches/quanta-index/q01-ack-current-main.iMivoaGN/retained-read-session.log) · [0건 거절](/Users/songmin/Library/Caches/quanta-index/q01-ack-current-main.iMivoaGN/nextest.log)

**12월 4일 KST · 게시 요청 보존의 합류 상태.** 공용 operation key 상한과 Catalog custody 회귀는 `b7199d112`에 합류했다. 현행 Source 요청 보존을 위한 별도 역할 테이블과 호출부는 공유 작업 트리에 있다. 아래 Catalog와 자동 retention CLI 실행 결과는 해당 작업본에 귀속한다. 기존 Q01 담당이 기능을 main 후보에 결속하며, 승인 Linux 설치 수용은 V03에 남는다. [공용 키 경계와 검증](../../oct-22-finalizing/VALIDATION.md#dec-04-catalog-custody-key-bound)

**P0 · 2026년 11월 29일 KST.** SDK 세션 정리, Runtime 보관 압박 중 재생, 보호 경로 교체 후 CLI 이어 읽기 수리는 Q main `b2651153a`에 포함된다. 로컬 집중 실행 **40/41 · exit 100**의 실패는 CLI fixture 수정 후 실제 프로세스 **1/1 · exit 0**으로 재검증했다. 이 결과는 해당 로컬 입력에 귀속하며, 현 main의 동일 선택 본문과 서명 Linux 설치는 **NOT_RUN**이다. [수리와 실행](#후속-수리와-로컬-검증)

**현재 구현과 남은 계약.** B5·E2b·E3가 main 작업 트리에 합류했다. bare 리터럴은 본문 또는 경로에 매치하고 `path:` 리터럴과 경로 전용 검색을 지원한다. 오버레이 경로 평가와 엔진의 레거시 점수도 있다. E4는 엔진에 경로 regex를 추가했다. 현행 공개 lowering은 범위 없는 regex의 본문·경로 분기를 제공한다. B8 경로는 Runtime의 검증된 대표 위치를 SDK 줄·스니펫으로 전달한다. 아래 공개 frontdoor 본문에서 이 경로를 확인했다. [현재 lowering](../../../../crates/quanta-index-contract/src/query/code_search.rs#L292) · [오버레이 경로 회귀](../../../../crates/quanta-index-lexical/src/native/text/tests/path_contains.rs#L299) · [SDK 결과](../../../../crates/quanta-index-sdk/src/client/native_code_search.rs#L623) · [09.1e 인계](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#진행-기록)

로컬 Nextest `11207f9c-633f-4021-ba24-f0bfe142f248`에서 공개 SDK 파일 순위와 regex 순위 테스트 본문 **2/2 `VERIFIED`**. 이 순위 결과는 실행된 두 테스트에 귀속한다. [파일 순위 fixture](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/legacy_rank_order.rs#L70) · [regex 순위 fixture](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/legacy_rank_order.rs#L216)

레거시 점수 계산기는 `u16` 범위를 검사한 뒤 Native wire에 `f64`로 실을 점수를 반환한다. SDK는 공개 `f32`로 정확히 변환할 수 없는 응답을 거절해 페이지 정렬 키의 손실을 막는다. 최대 정상 점수, `f32` overflow, 반올림으로 동률이 되는 응답의 SDK 집중 회귀는 Nextest `40c9cf48-c4f5-46cd-96ca-20ef98610005` **1/1 `VERIFIED`**다. [점수 범위](../../../../crates/quanta-index-lexical/src/native/text_code_search_rank.rs#L252) · [SDK 변환](../../../../crates/quanta-index-sdk/src/client/native_code_search.rs#L613) · [회귀](../../../../crates/quanta-index-sdk/src/client/native_code_search.rs#L802)

기본 `searchctl code-search` 출력은 SDK 응답의 점수·후보 수·이어 읽기 여부와 제공된 대표 줄·발췌를 표시한다. 위치 정보가 없는 경로 매치는 줄 없이 표시한다. Nextest `38b10ad9-2f4e-47c9-9db2-a0b0c5e52745`에서 출력 골든과 명령 파싱 **3/3 `VERIFIED`**. 실제 대표 위치는 아래 공개 frontdoor 본문에서도 확인했다. [CLI 출력](../../../../crates/quanta-index-searchctl/src/native/code_search.rs#L209) · [출력 골든](../../../../crates/quanta-index-searchctl/src/native/code_search.rs#L257)

공개 CLI pretty는 Source 경로, repo·revision, 발췌의 터미널 제어문자·줄 구분·방향 표시 문자를 이스케이프한다. 식별자에 실제로 들어 있는 백슬래시도 구분해 출력한다. 저장 가능한 파일명이 가짜 continuation 행을 만들던 경로를 다룬 골든이 Nextest `523a54f6-4940-4d88-b088-4db0b3e5f4b8` **1/1 `VERIFIED`**다. [출력 코드](../../../../crates/quanta-index-searchctl/src/native/code_search.rs#L209) · [회귀 결과](/Users/songmin/Library/Caches/quanta-index/native-code-search-pretty-controls.ouftGX/nextest.log)

## 작업 범위

- **B8·B9 합류.** 격리 통합 기준선에 있는 대표 hit witness와 regex lowering을 기존 Root/F가 인수한다. 검증된 Source byte 범위를 세션 PathPage → SDK `LexicalCandidate` → 두 CLI 출력에 전달한다. 범위 없는 regex는 본문·경로 양쪽을, scoped regex는 지정한 쪽을 검색하고 legacy path witness 점수를 보존한다. main의 repo·revision과 정확 뷰에 결속된 cursor를 함께 유지한다. 공용 wire에서 I01과 겹치는 변경은 한 담당자가 순서대로 합친다. [B8·B9 통합 기준선](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#진행-기록) · [main lowering](../../../../crates/quanta-index-contract/src/query/code_search.rs#L311) · [main SDK 투영](../../../../crates/quanta-index-sdk/src/client/native_code_search.rs#L613)
- **출하 코드 검사.** `CodeSearchCursor`의 `serde::Serialize`·`serde::Deserialize` derive 두 건은 현행 allowlist의 금지 항목이다. 공식 검사기의 `audit_file`에서 두 건을 재현한 뒤 명시적 codec으로 교체했다. 이름과 필드 순서를 유지하고 unknown·duplicate·missing 필드와 첫 CBOR 값 뒤에 붙은 데이터를 `CursorInvalid`로 거절한다. 같은 파일의 재검사 결과는 **0건·exit 0**이다. 현행 SDK libtest 실행 파일을 재사용해 `cursor_tokens_round_trip_and_refuse_foreign_or_corrupt_text`와 `cursor_v2_wire_keeps_field_order_and_rejects_unknown_duplicate_or_missing_fields`를 `--exact`로 실행했다. **2/2 `VERIFIED` · exit 0**이다. 실제 Native SDK·CLI frontdoor 통합 exact는 이 합동 실행에서 시작되지 않았다. sccache 서버 종료 후 Cargo가 로컬 컴파일로 전환했다. DataFusion과 Lance Index에서 로컬 재시도와 이전 고아 컴파일러의 산출물 경로가 각각 겹쳤다. 중복 프로세스 두 건만 종료하고 기존 Cargo의 로컬 컴파일을 유지했다. [SDK 본문](/Users/songmin/Library/Caches/quanta-index/native-q01-cursor-codec.4YQ5DCTH/sdk-libtest-direct.log) [실행 로그](/Users/songmin/Library/Caches/quanta-index/native-q01-cursor-codec.4YQ5DCTH/nextest.log) [SDK cursor](../../../../crates/quanta-index-sdk/src/client/native_code_search.rs#L50) · [derive 검사](../../../../tools/ci/lint/check-rust-derive-allowlist.py#L50)
- [x] 09.1a의 **연결** 결정을 받아 공개 SDK·CLI CodeSearch를 공용 문법과 Native query entry에 배선했다. 기존 `Context`→`WithContext`, `foo::bar`, 공백 인용문, 본문·경로 regex, `case:yes/no`, 같은 파일 복수 조건의 레인 검증 범위는 [09.1b](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#091--sdkcli-기본-text를-native에-연결)에서 인수한다. [기존 호출자](../../nov-20-native-cutover-closeout/tickets/05-bench-callers-hosted-ci.md#053-호출자와-독립-gold)
- [x] bare 단어의 본문 **또는 경로** 매치, 경로 전용 질의와 레거시 점수를 공용 lowering·공개 결과에 결합했다. E2b overlay path 수리와 공개 파일 결과 골든을 인수했다. [09.1e 설계·진행](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#진행-기록)
- [x] 파일별 중복 제거, 결과 신원·점수·정확 건수·top‑k·커서·마지막 페이지·오류를 로컬 공개 경로와 Native UDS 골든에서 확인했다. 기본 대표 위치는 파일당 첫 검증 영역을 사용한다. 전수 위치 API는 [I01](I01-match-occurrences.md) 소관이다. [Text 결과 계약](../../../../crates/quanta-index-contract/src/native_protocol.rs#L1137) · [preview 계약](../../../../crates/quanta-index-contract/src/native_protocol/text_preview.rs#L18) · [현재 파일 페이지](../../../../crates/quanta-index-lexical/src/native/text_reader.rs#L740)
- Q01 로컬 골든은 repo/revision 선택, 언어 필터, 엄격한 cursor 결속과 공개 grammar/fanout 오류를 확인했다. typed Source 범위는 [Q02](Q02-query-scope.md), 대형 후보·취소 수용은 [Q03](Q03-regex-budget.md)의 기존 원장에서 추적한다. Root/F가 공용 DTO·wire를 같은 후보에 합친다.

후속 감사에서 Serde derive가 알려진 필드의 CBOR byte-string 키를 읽었던 것을 확인했다. 첫 수동 codec의 `next_key::<String>()`은 Ciborium에서 byte-string을 거절했다. 식별자 visitor가 text와 byte-string을 같은 필드로 매핑하도록 수정했다. 발급 형식은 기존 text 키 순서를 유지한다. 세 필드의 byte-string 키 수용, text·byte 중복, 외래 키의 두 표현을 회귀에 추가했다. 이 수정 뒤 파일의 공식 `audit_file`은 **0건·exit 0 `VERIFIED`**다. 당시 전체 `just rust-derive-allowlist`는 Semantic의 Deserialize 네 건으로 **exit 1**이었다. 이후 I01 TextMatches 3건과 Semantic 4건도 명시적 codec으로 교체됐다. 11월 26일 현행 작업 트리에서 `just rust-derive-allowlist`를 다시 실행했고, 전체 **0건 · exit 0 `VERIFIED`**다. [식별자 codec](../../../../crates/quanta-index-sdk/src/client/native_code_search.rs#L70) · [CBOR 호환 회귀](../../../../crates/quanta-index-sdk/src/client/native_code_search.rs#L1048) · [Semantic codec](../../../../crates/quanta-index-semantic/src/vector_index.rs#L78)

SDK·Runtime 합동 실행은 sccache 전환 뒤 vendored Lance를 컴파일하다 입장 후 실행 제한 7,200초에 도달했다. **exit 124 · Nextest 본문 0건**이다. 위 SDK 직접 실행 2/2는 식별자 수정 전 바이너리 결과다. 현행 SDK는 고정 exact 두 건으로 분리해 기존 레인에 재접수했다. Q03 Nextest `102caa2c-34d2-493d-b8b5-fbd0c475f353`가 현행 SDK와 `native_index_uds-0756e289be33ea3b`를 빌드했다. Q03 종료 뒤 해당 바이너리에서 `sdk_default_text_on_native_matches_the_legacy_code_search_frontdoor`를 `--exact`로 실행했다. 실제 Native SDK·CLI frontdoor는 **1/1 `VERIFIED` · exit 0 · 15.74초**다. 바이트 키 변경을 포함한 SDK libtest 두 건은 별도 실행 결과를 기다린다. [공개 SDK·CLI 본문](/Users/songmin/Library/Caches/quanta-index/native-q01-frontdoor-current.QFkGIa/libtest.log) [합동 실행 종료](/Users/songmin/Library/Caches/quanta-index/native-q01-cursor-codec.4YQ5DCTH/nextest.log) · [SDK 재접수](/Users/songmin/Library/Caches/quanta-index/native-q01-cursor-identifiers.5Oy7D3/nextest.log) · [공개 frontdoor exact](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/code_search_frontdoor.rs#L349)

06:56 SDK·fixture 합류로 대표 매치·스니펫 경로가 바뀌었고, CodeSearch 태그가 `native-code-search-path:`로 바뀌면서 공유 디코더의 재인코딩 검사가 기존 v2 바이트 키도 거절했다. Q01 계약대로 `native-code-search-path-v2:` 발급과 알려진 CBOR text·byte 키 수용을 복구했다. 하위 hex는 소문자 16진수를 요구하며 외래·중복·누락 필드와 뒤따르는 CBOR는 계속 거절한다. 별도 TextMatches 태그와 정규 재인코딩 검사는 유지한다. 공식 SDK 파일 derive 검사는 **0건·exit 0**이다. 입장한 직전 SDK 두 건은 링크의 Xcode 라이선스 오류로 **본문 0건·Cargo exit 101·wrapper exit 69**였다. Command Line Tools 환경으로 CodeSearch 세 건과 TextMatches 한 건을 합쳐 재접수했다. 위 frontdoor 1/1은 06:56 변경 전 바이너리의 근거다. Q03 `39d63d00-3ea0-4480-ad2d-cb6324f4d3ff`에서 갱신된 fixture가 포함된 `native_index_uds-815483a76eb2d8cb`를 빌드했고, 동일 바이너리의 frontdoor exact 한 건을 열거했다. LayeredV2 종료 뒤 같은 바이너리에서 갱신된 공개 SDK·CLI frontdoor를 실행했다. **1/1 `VERIFIED` · exit 0 · 19.79초**로, 대표 줄·스니펫, regex, v2 발급 후 다음 페이지와 CLI 경로를 확인했다. 선행 SDK 네 건은 **3/4 · exit 100**이었다. 32개 `cursor_id` 항목의 CBOR 배열 길이를 112로 바꾼 토큰이 같은 커서로 해독됐다. 정규 발급형과 바이트 키만 다른 정규 CBOR를 허용하도록 수정했다. 양쪽 모두 열거된 필드와 전체 값의 인코딩을 대조한다. 모든 키가 바이트인 경우와 문자·바이트 키가 섞인 경우를 같은 회귀에 넣었다. 후속 Nextest `ae8f0930-a97a-4e8e-8539-4bca2e8de77d`는 **4/4 `VERIFIED` · exit 0**이다. Q01 CodeSearch 3건과 공유 helper의 TextMatches 커서 회귀 1건이다. 최종 CBOR 코드로 다시 빌드한 실제 Native 데몬의 공개 SDK·CLI frontdoor exact는 Nextest `45624b12-4a77-4845-ac10-2795f0c4fced`에서 **1/1 `VERIFIED` · exit 0 · 12.034초**였다. [최종 frontdoor](/Users/songmin/Library/Caches/quanta-index/native-q01-frontdoor-cbor-shape.Bvrbny/nextest.log) [변조 실패](/Users/songmin/Library/Caches/quanta-index/native-q01-v2-clt.BxgYHX/nextest.log) · [CBOR 수정 재검증](/Users/songmin/Library/Caches/quanta-index/native-q01-v2-cbor-shape.dykUXl/nextest.log) · [CBOR 보강 전 frontdoor](/Users/songmin/Library/Caches/quanta-index/native-q01-frontdoor-v2-current.yi8hhq/libtest.log) [SDK 재접수](/Users/songmin/Library/Caches/quanta-index/native-q01-v2-clt.BxgYHX/nextest.log) · [이전 SDK 링크 실패](/Users/songmin/Library/Caches/quanta-index/native-q01-cursor-identifiers.5Oy7D3/nextest.log) · [토큰 코드](../../../../crates/quanta-index-sdk/src/client/native_code_search.rs#L941)

## old-Q 대응 골든

| 계약 | Native 대체 본문 |
| --- | --- |
| 파일 단위 결과·신원·대표 위치 | old-Q의 같은 파일에 있는 `todo main`, 두 파일에 있는 `sphinx`, path excerpt를 기존 공개 frontdoor에서 고정한다. Native 파일 ID·Source identity와 대표 줄·스니펫을 대조한다. |
| 대소문자·인용문·같은 파일 조건 | 같은 공개 SDK·CLI에서 `Context`와 `WithContext`, `foo::bar`, 두 case mode, 공백 인용문, 불일치 교집합과 본문·경로 regex를 대조한다. 고정 코퍼스의 `rg --json --no-config --sort path` 본문 결과와 독립 경로 검사에서 **11/11 · exit 0**이다. |
| 파일 순위·top-k·마지막 페이지 | 기존 공개 frontdoor의 1+1 페이지 및 후속 게시·retention 회귀, raw UDS 계약의 정확 건수와 2+2+1 페이지를 함께 인수한다. |
| 명시적 거절 | 공개 SDK의 `UNSUPPORTED_COMBO`와 `LIMIT_EXCEEDED_FANOUT`, CLI exit 3·같은 코드·빈 stdout을 검사한다. 4,097파일에서의 실제 `ResourceLimited`는 Q03의 원 본문을 인수한다. |

[고정 old-Q 본문](../../../../crates/quanta-index-searchd-runtime/tests/legacy_sdk_code_search_frontdoor.rs#L31) · [공개 Native SDK·CLI](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/code_search_frontdoor.rs#L349) · [raw Native 계약](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/code_search_contract.rs#L277) · [Q03 예산](Q03-regex-budget.md)

## 확장 frontdoor 실행과 세션 수리

| 증거 | 관측 범위 |
| --- | --- |
| **`VERIFIED` · 수리 후 18/18 · exit 0** | Nextest `542bc2e7-260a-45b6-915f-4d6a7fdd7410`, `test-workspace-lane`, `--locked --offline --no-default-features`. Runtime 세션 12건, raw UDS 골든 3건, 확장 SDK·CLI 및 후속 게시 뒤 SDK 커서 2건, 실제 CLI 프로세스 1건이 통과했다. 실제 `quanta-index-searchctl`을 `QUANTA_INDEX_SEARCHCTL_BIN`으로 지정했다. 기본 설정의 같은 UID로 17회 실행한 뒤 각 호출의 Catalog pin이 0임을 확인했고, 별도 프로세스 간 1+1 페이지도 통과했다. [Nextest 결과](/tmp/quanta-q01-sessions-final.nmbFxC/nextest.log#L28) · [프로세스 회귀](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/code_search_frontdoor.rs#L873) · [재생·한도 회귀](../../../../crates/quanta-index-searchd-runtime/src/native_read_sessions/tests.rs#L579) |
| **`VERIFIED` · SDK 비차단 Drop 1/1 · exit 0** | 같은 레인의 SDK lib Nextest `4f2a02cc-f648-44cc-9a46-f3380a623ce6`. 상대 소켓이 응답하지 않아도 `dropping_the_client_never_waits_on_a_stalled_socket`이 통과했다. [Nextest 결과](/tmp/quanta-q01-sdk-drop-exact.MCpGjq/nextest.log#L9) · [SDK Drop 회귀](../../../../crates/quanta-index-sdk/src/client/native_code_search.rs#L1640) |
| **`VERIFIED` · 독립 파일 정답 11/11** | 고정 원문의 `rg` 본문 검색과 독립 경로 검사 결과다. [fixture와 비교 루프](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/code_search_frontdoor.rs#L658) |
| **`FAILED` · 수리 전 Native UDS 4/5** | 기존 Q 레인 실행 `a03c84ba-24f0-4b83-a8c4-ed181384167b`에서 raw UDS 3건과 후속 게시·retention 뒤의 SDK 커서 1건이 통과했다. 확장 SDK·CLI frontdoor 1건은 CLI의 `ResourceLimited`로 종료됐다. 선행 macOS 빌드의 `dead_code`는 Linux·test 호출부에 맞춘 컴파일 조건으로 해소했다. [Nextest 결과](/Users/songmin/Library/Caches/quanta-index/native-q01-old-q-retry.u45oUN/nextest.log#L71) · [컴파일 조건](../../../../crates/quanta-index-searchd-runtime/src/publication_file_capacity/protected_catalog_read.rs#L169) |
| **`FAILED` · 수리 전 동일 바이너리 진단 0/1 · exit 101** | `QUANTA_INDEX_NATIVE_WORK_DIAGNOSTICS_V1=1`로 확장 본문을 다시 실행했다. 거절 이벤트는 `request_id=2`, `retained_control/session_custody`, `first_local_denial=None`이었다. 이 로그의 단계명은 여러 세션 제어 RPC가 공유한다. [진단 로그](/Users/songmin/Library/Caches/quanta-index/native-q01-old-q-budget.zMfSyp/libtest.log#L14) · [제어 디스패처](../../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport.rs#L381) |

**수리 전 경로.** CLI는 호출마다 새 SDK 클라이언트와 Open key를 사용했다. 일부 거절 질의도 Open 이후 PathPage 입력 검사에 도달했다. `Drop`은 백그라운드 해제만 신호했고, Runtime은 활성 세션과 `Released` 행을 기본 300초 동안 같은 UID당 16개 한도로 셌다.

**실패 위치 추론.** 공용 SDK 1개, CLI 양성 11개, 거절 2개, `todo main`과 언어 제한 조회 2개로 16개다. 회수 없이 이어지면 첫 `sphinx` 페이지가 17번째 Open이다. 진단과 일치하는 후보이며 당시 RPC 종류·활성/종료 슬롯 수·실패 질의는 관측되지 않았다. [CLI 호출 및 페이지 순서](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/code_search_frontdoor.rs#L632)

**반영한 코드.** CLI는 질의 성공과 거절 양쪽에서 반환 전에 Release를 기다리며, 질의 오류를 우선한다. SDK의 비차단 `Drop`과 장기 SDK의 커서 보유는 기존 경로를 사용한다. CLI의 v2 커서는 뷰에 결속되므로 다음 프로세스가 남아 있는 이전 뷰를 다시 열어 이어 읽는다. [CLI 종료](../../../../crates/quanta-index-searchctl/src/native/code_search.rs#L199) · [SDK 명시 해제](../../../../crates/quanta-index-sdk/src/client.rs#L178) · [커서 뷰 선택](../../../../crates/quanta-index-sdk/src/client/native_code_search.rs#L687)

**Runtime 한도.** 기본 활성 한도는 UID당 16개·데몬 전체 64개다. Open 중이거나 해제가 확정되지 않은 세션도 활성 한도를 쓴다. Release가 확정되면 활성 슬롯을 반환한다. 전체 보관 상한은 UID당 128개·데몬 512개이며 예약 메모리에 반영한다. 종료 기록은 기본 300초 전에는 축출하지 않는다. 보관 한도에서 만료된 유휴 기록을 회수할 수 없으면 신규 Open에 `ResourceLimited`를 반환한다. 기존 Open·Release ACK·settlement는 재생할 수 있다. [한도와 회수](../../../../crates/quanta-index-searchd-runtime/src/native_read_sessions.rs#L395) · [ADR](../../../adr/NOV-07-001-native-index-execution-and-custody.md#decision)

<a id="잔여-코드와-재현-조건"></a>

## 후속 수리와 로컬 검증

Q `28784da26` 기반 작업 트리의 세 실패 경로를 수리했다. 소스와 로컬 실행 결과는 아래 범위에 귀속한다.

| 범위 | 반영된 코드 | 회귀 조건 |
| --- | --- | --- |
| **P0 · Q01 SDK 세션 정리** | Open 송신 전에 정리 용량을 확보하고 불확실한 응답에는 원 키를 보관한다. 확인된 Release 실패는 해제 전용으로 남기며 프로필 실패의 원 오류를 보존한다. 정리 I/O에는 별도 상한과 하나의 요청 예산을 적용한다. [SDK 정리](../../../../crates/quanta-index-sdk/src/client/native_code_search.rs#L279) | 응답 유실 뒤 동일 키·세션을 정리하는지, 만료·정리 포화·정상 동시 Open을 구분하는지 확인한다. |
| **P0 · Q01 Runtime 재생 정책** | 보관 한도가 찼을 때 TTL이 지난 유휴 기록만 회수한다. 수명이 남은 기록으로 차 있으면 새 Open을 명시적으로 거절한다. [Runtime 입장](../../../../crates/quanta-index-searchd-runtime/src/native_read_sessions.rs#L395) · [재생 회귀](../../../../crates/quanta-index-searchd-runtime/src/native_read_sessions/tests.rs#L650) | TTL 전에는 원 키의 재생·selection 충돌·Release ACK·settlement가 유지돼야 한다. 만료 뒤 새 Open이 입장하고 TTL 안의 재생에서 두 번째 pin이 생기면 실패다. |
| **P0 · Q01 CLI 커서** | `ResolveProtectedSourceViewV1`으로 서버가 exact view의 이전 repo·revision 선택을 확인한다. Catalog는 BOOT 선택 트랜잭션에 결속을 기록하고, 현행 보호 repo·workspace·epoch와 새 exact 세션의 보존 하한을 다시 확인한다. 결속은 view 퇴역 시 함께 삭제한다. [CLI 입구](../../../../crates/quanta-index-searchctl/src/native/code_search.rs#L162) · [Catalog 권위](../../../../crates/quanta-index-catalog/src/native/authority/boot_manifest.rs#L1155) | CLI 첫 페이지 후 보호 경로를 새 revision으로 전환한다. 별도 프로세스가 여전히 입장 가능한 이전 뷰로 이어 읽고, 타 리비전·미선택 조합·보존 하한 아래의 뷰는 거절한다. 이전 pin을 해제한 뒤 퇴역과 결속 행 삭제를 확인한다. [실제 CLI 회귀](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/code_search_frontdoor.rs#L929) |

**TDD 상태.** 세 결함을 판별하는 회귀를 생산 코드보다 먼저 작성했다. 소스 그래프와 실행 파일을 다시 빌드해야 하므로 별도 수리 전 실행은 `RED NOT_RUN`이다. SQLite 스키마 대조에서 view 삭제의 FK 연쇄와 고아 기록 거절을 확인했고 wire inventory와 derive 허용 목록이 통과했다. 첫 집중 실행은 기존 build/test 락 대기에서 **exit 124 · 본문 0**이었다. [첫 입장 결과](/tmp/quanta-q01-contract-green.v26oJr/nextest.log#L3)

**현행 실행.** Q `28784da26` 기반 작업 트리, `./scripts/cargow --lane test-workspace-lane nextest run --locked --offline --no-default-features`.

- Nextest `fdd876e9-0a73-4982-aec3-04e9cbd6b992`는 Catalog·SDK·Runtime·UDS 선택 **40/41 · exit 100**이었다. 신규 스키마 설치·변조 거절, Open/Release 유실·SDK Drop, 재생 포화·TTL 만료, 앞선 공개 골든과 장기 SDK 커서가 통과했다. 실패한 CLI fixture는 다음 페이지를 요청하기 전에 교체 BOOT route를 봉인하다 `CorruptObject: referenced child is not registered`를 받았다. 해당 경로는 새 route가 자식으로 참조할 terminal 게시 요청 객체를 자동 retention이 회수할 수 있다. [집중 실행](/tmp/quanta-q01-contract-verify.LeVSOk/nextest.log#L60) · [route의 자식 참조](../../../../crates/quanta-index-contract/src/index/protected_source_routes.rs#L603)
- 실제 CLI fixture에서 경로 교체 뒤 보존 하한 전진과 퇴역을 명시적으로 수행했다. 같은 생산 코드로 재실행한 `febfbb75-7b3a-4b1f-8c50-c39d150f2da7`는 **1/1 · exit 0**이다. 실제 `quanta-index-searchctl` 17회와 Catalog pin 해제, 보호 경로 교체 뒤 이전 리비전의 새 프로세스 이어 읽기, 외래·미선택 조합·하한 아래 거절, 퇴역 뒤 결속 행 삭제를 확인했다. [실제 CLI exact](/tmp/quanta-q01-cli-proof.JAAQ59/nextest.log#L9)
- 통과한 exact는 자동 retention 펌프를 끄고 보존 하한과 퇴역을 직접 진행했다. 자동 회수를 켠 후속 재실행은 `NOT_RUN`이다. 설치 경로의 봉인과 객체 보존은 기존 BOOT·V03 검증에서 판정한다. [fixture 설정](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/code_search_frontdoor.rs#L934) · [설치 원장](../../nov-20-native-cutover-closeout/tickets/03-signed-published-cp2.md#완료-조건)
- **현행 정적 확인 `VERIFIED`.** `just rust-wire-inventory` exit 0. Q01 SDK·CLI·Runtime 세션·Catalog BOOT 네 파일을 공식 derive 검사기의 `audit_file`로 확인해 0건·exit 0을 관측했다.

## 합류 절차

1. **Root/F · 후보 결속.** Q01 SDK·CLI·Runtime, wire 태그 83과 가산 Catalog 스키마는 Q main `b2651153a`에 포함된다. 기존 통합 담당이 S/Q 소스와 Cargo 입력을 같은 승인 후보로 고정한다. 입장은 기존 후보 원장을 따른다. [후보 원장](../../nov-23-repomap-retirement/04-integration-acceptance.md#candidate-custody)
2. **Root/F · 후보 검증.** `just rust-public-api`에서 guarded crate 기준선을 대조한다. 고정 후보에서 Q01 공개 SDK 골든과 실제 `searchctl` 프로세스의 커서 회귀를 인수하고, 관련 소스나 바이너리가 바뀐 범위는 기존 Q 레인의 해당 exact를 실행한다. 기존 로컬 40/41과 CLI 1/1은 수리 당시 관측 범위로 기록한다. [공개 frontdoor](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/code_search_frontdoor.rs#L409) · [실제 CLI 회귀](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/code_search_frontdoor.rs#L929)
3. **V03 · 서명 Linux 수용.** 같은 후보 설치에서 v2 토큰과 repo·revision·view 결속, 보호 경로 변경 뒤 이어 읽기, 외래·미선택·보존 하한 아래 뷰의 거절, 가산 Catalog 스키마와 복귀를 확인한다. 후보에서 Q01 동작 실패가 확인되면 해당 SDK·Runtime·CLI 경로와 exact 결과를 Q01에 돌린다. Source 준비와 설치 실패는 원 출하 담당에서 계속 추적한다. [V03](V03-signed-release.md)

## 완료 조건

- [x] Q01 SDK 파일의 금지 derive 2건을 제거하고 v2 토큰, 알려진 text·byte 키, malformed 거절과 repo·revision·view 결속을 검증했다. `audit_file` 0건·exit 0, SDK Nextest 4/4·exit 0, CBOR 보강 기준선의 공개 SDK·CLI frontdoor Nextest 1/1·exit 0이다.
- [x] 같은 UID와 기본 설정에서 실제 `searchctl code-search` 17회, 각각의 Catalog pin 해제, 별도 프로세스의 1+1 페이지를 검증했다. Runtime 집중 회귀에서 활성 세션 한도, Release ACK 재생, 원 티켓을 사용한 settlement 인계를 확인했다.
- [x] 독립 파일 정답을 공개 SDK·CLI 및 raw UDS와 대조했다. case·인용문·regex·같은 파일 AND, 중복 제거, top‑k와 마지막 페이지를 확인했다. 미지원 옵션과 fanout 한도는 타입 오류를 반환했고 CLI는 exit 3과 빈 stdout을 유지했다. [09.1b](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#091--sdkcli-기본-text를-native에-연결) · [old-Q 입구 테스트](../../../../crates/quanta-index-searchd-runtime/tests/legacy_sdk_code_search_frontdoor.rs#L31)
- [x] 대표 body line·snippet과 경로 전용 매치의 미지정 줄을 공개 본문에서 확인했다. 전수 위치 API는 I01 소관이다. [대표 위치 골든](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/code_search_frontdoor.rs#L496)
- [x] [SDK·Runtime·CLI 후속](#후속-수리와-로컬-검증)의 실패 주입·보관 압박·보호 경로 전환 본문을 로컬에서 수용했다.
- [ ] 같은 승인 Linux 설치 후보에서 V03이 공개 결과와 커서를 수용한다. 이 범위는 `NOT_RUN`이다. [V03](V03-signed-release.md)

## 의존·인계

기존 SDK·caller와 TEXT planner 오너가 [09.1](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#091--sdkcli-기본-text를-native에-연결)의 결정을 인수한다. 레인 A의 path/overlay, 레인 B의 lowering·SDK 결과, Q02의 Source 범위, Q03의 predicate 예산, V01의 유지 테스트 대응표를 같은 후보에 합친다. 공개 4,097파일의 선행 Source 경로 설치 실패는 Q03에서 분리해 추적했다. Source 배치와 객체 읽기 수리 이후 같은 고정 fixture의 두 로컬 레이아웃은 **2/2 `VERIFIED`**다. 승인 Linux 설치본은 V03에서 검증한다. [Q03 결과](Q03-regex-budget.md) [09 E1b](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#진행-기록) · [07 제품 수용](../../nov-20-native-cutover-closeout/tickets/07-product-qualification.md#native-text와-literal-검증-순서) · [05 공식 호출·벤치](../../nov-20-native-cutover-closeout/tickets/05-bench-callers-hosted-ci.md#정식-dsl과-실제-제품-호출)

<a id="dec07-j03-main"></a>

## 12월 7일 · J03 로컬 main 합류

코드 기준 `fb3ccaf62e5a0ef0d6d28a313e5c26cd2a79dc0a` · tree `c456d477c5693c184b64f4f5b328a124748de7de`에 Catalog·Contract·Runtime `c6e9d1044`와 IPC `b5a487759`, SDK 송신·ACK 합류를 결속했다. Catalog는 publish/Source 역할 행 유실을 latch로 감지하고, 보호 import가 역할과 요청 객체를 동일 트랜잭션에서 설치한다. SDK는 admitted 송신 전 취소와 송신 후 응답 유실을 구별하며, generic/borrowed Source 및 DSL seal의 ACK를 요청 참조에 대조한다.

`c6e9d1044`의 Catalog 503/503·Runtime 5/5는 기존 동결 증거다. 새 main 코드의 Rust 빌드·본문은 **NOT_RUN**이다. 중앙 J03에서 아래 범위를 검증한다. Catalog 전체 lib의 정상 종료와 보호 import·role/latch 회귀, Runtime 5개 실명, SDK·IPC의 0 B/부분 송신과 ACK 신원 회귀가 수락 조건이다.

```sh
./scripts/cargow --lane test-workspace-lane nextest run --locked --offline --no-default-features -p quanta-index-contract -p quanta-index-sdk -p quanta-index-ipc --lib --no-tests fail -E 'test(/source_stage_identity_v1::tests::/) | test(/source_stage_identity_tests::/) | test(/admitted_dsl_seal_accepts_only_request_bound_reference$/) | test(/root_observation_admitted_distinguishes_unsent_from_lost_reply$/) | test(/server::admitted_client_tests::admitted_(cancellation_after_zero_byte_write|request_original_expiry_(after_first_byte|during_encode|during_deadline_preface))/)'
./scripts/cargow --lane test-workspace-lane nextest run --locked --offline --no-default-features -p quanta-index-catalog --lib --no-tests fail
./scripts/cargow --lane test-daemon-lane nextest run --locked --offline --no-default-features -p quanta-index-searchd-runtime --test native_index_uds --no-tests fail -E 'test(=native_uds_stage_sources_accepts_full_object_batch_and_refuses_overflow) | test(/code_search_cli_processes_reuse_released_capacity_and_continue_a_page$/) | test(/sdk_text_cursor_keeps_its_view_after_a_later_publication_and_retention$/) | test(/native_protected_two_source_heads_import_seal_and_reopen$/) | test(/native_uds_repository_paths_page_same_path_and_bind_cursor$/)'
```
