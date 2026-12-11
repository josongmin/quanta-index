# 09 · Native 기본 검색 연결, 본문 질의 입장 정책, Zoekt 비교 합격선

공개 검색의 승인 설치 수락과 비교 측정에 남은 작업만 관리한다.

## 진행 기록

[이전 진행 기록](https://github.com/josongmin/quanta-index/blob/ca8bb7cdd579e0274d909283b963bd81ddb81b95/docs/plans/nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#진행-기록) · [Q01 공개 SDK·CLI 근거](../../dec-8-index-closeout/EVIDENCE.md#j03-code-search-closeout) · [R18 커서 근거](../../dec-8-index-closeout/EVIDENCE.md#r18-ranked-continuations)

## 09.1 · SDK·CLI 기본 `.text()`를 Native에 연결

- [ ] **09.1d 질의 완전성.** 기본 SDK·CLI 실행에 이어 공개 계약의 전체 골든을 인수한다. 실행 중 취소와 넓은 regex의 예산 거절을 동일 공개 입구에서 확인한다. 기존 지원 DSL의 `AND`·`OR`·`NOT`, 괄호 우선순위, 인접 토큰 phrase를 독립 골든과 대조한다. 양의 검색어가 없는 질의와 후보가 넓은 regex는 수용과 예산 거절을 각각 확인한다. `count:all`과 `count:0`은 현재 입구에서 거절되므로, 이 거절이 SDK·CLI 호출자에게 명시적 오류로 보이는지 확인한다. Native Text의 `matched`는 선택한 투영의 전체 결과 행 수이고, `top_k`·`count:N`은 반환 행만 제한한다는 점을 결과로 검증한다. 예산 초과·취소·미완료를 0건이나 완료로 표시하면 실패다. [불리언 입력](../../../../crates/quanta-index-lexical/src/native/text_preflight.rs#L149) · [count 거절](../../../../crates/quanta-index-lexical/src/native/text_preflight.rs#L262) · [Text 결과 계약](../../../../crates/quanta-index-contract/src/native_protocol.rs#L1145)

**담당** SDK·CLI 및 TEXT 오너. 같은 승인 설치의 기본 SDK·CLI로 수락한다. S Original의 승인 발급과 설치 Q의 query peer 결속은 [06·17 보호 Text](../../dec-8-index-closeout/REMAINING.md#protected-search), 서명 후보 수락은 [V03](../../nov-24-native-enhancement/tickets/V03-signed-release.md)에서 관리한다. 승인 설치 **BLOCKED**.

## 09.2 · 본문 질의 DF 사전 거절의 정책 결정과 목표치

**남은 수락** 07/V03의 승인 설치에서 기존 4,097파일·97,240바이트 고정 fixture를 인수한다. `common`은 4,096파일에 있고 `rare`와 고유 본문 표지는 그중 1파일에만 있다. 희소 AND의 Native SDK·CLI와 기본 CodeSearch 결과는 `rg -l`의 1파일 정답과 일치해야 한다. 넓은 OR는 `ResourceLimited`를 반환하고 CLI stdout에는 결과 행을 쓰지 않아야 한다. 본문 검증 상한은 4,096파일이다. **담당** TEXT 및 07 설치 수락 오너. [07 입장 정책](07-product-qualification.md#native-lexical-rca) · [처리량·포맷 검증](../../dec-8-index-closeout/REMAINING.md#pack-cutover) · [동결 fixture와 실행 근거](https://github.com/josongmin/quanta-index/blob/ca8bb7cdd579e0274d909283b963bd81ddb81b95/docs/plans/nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#092--본문-질의-df-사전-거절의-정책-결정과-목표치)

## 09.3 · Native↔Zoekt 동일 조건 비교의 입력과 합격선

**현행 계약.** 출하 비교 기준은 구 서명 릴리스 대비 `AB`/`BA` 5쌍, p95 비율 중앙값 `≤1.05`다. Zoekt 비교는 DoD와 원장에 기준이 없다. [고정 성능 기준](../../nov-12-native-cutover/DOD.md#기존-고정-성능-및-자원-기준) · [07 비교 입력](07-product-qualification.md#출하-벤치와-비교-입력)

- [ ] **09.3a 게이트 여부.** Zoekt 비교가 출하 게이트인지 먼저 정한다. 기본안은 **비게이트 참고 지표**다. 결과는 P2 비용 개선의 우선순위 근거로 쓰고, 공통 질의의 정확성 불일치만 해당 결함 티켓으로 넘긴다. 게이트로 정하면 아래 수치를 DoD에 추가한다.
- [ ] **09.3b 입력 고정.** 실행 전에 기록한다: Zoekt `b55ce727df8c`와 빌드·인덱서 옵션, `SearchOptions`의 shard·전체·표시 한도, 같은 Linux·SSD, 코퍼스 commit과 파일 manifest(양쪽 제외 규칙의 차이 포함), 질의 대응표(대소문자, regex 방언, 파일 단위 vs line/chunk 결과). 대응표에 없는 질의는 비교하지 않는다.
  - **입력 초안 (11월 24일, 승인 전).** 코퍼스는 07.3과 같은 Caddy 590파일·etcd 1,421파일과 07.4 Large 4,096파일을 쓴다. Zoekt는 `b55ce727df8c`를 `go build`하고 `zoekt-git-index`로 같은 commit을 색인한다. 크기 상한 등 제외 규칙의 차이는 양쪽 파일 manifest를 비교해 기록한다. `SearchOptions`의 `ShardMaxMatchCount`·`TotalMaxMatchCount`·`MaxDocDisplayCount`는 코퍼스 파일 수 이상으로 두고, `Stats`의 `ShardsSkipped`·`FilesSkipped`가 0이 아니면 잘린 결과로 분류한다.
  - **질의 대응 초안.** 양쪽 모두 대소문자를 명시한다(`case:no`/`case:yes`). Native CodeSearch 리터럴 `foo` ↔ Zoekt 이스케이프한 리터럴(Zoekt는 검색어를 기본적으로 regex로 해석), 인용문 `"a b"` ↔ `"a b"`, `regex:/r/` ↔ `r`, `path:p` ↔ `file:p`. 언어 필터는 Native SDK `.language_any_of([language])` 또는 CLI `--language CODE` ↔ Zoekt `lang:LANG`으로 적용한다. Native CodeSearch 문자열의 `lang:`은 거절되므로 언어별 독립 파일 집합을 양쪽에 같은 범위로 적용했는지 대조한다. 가장 가까운 공통 정확성 단위는 파일 집합이다. [SDK 제약](../../../../crates/quanta-index-sdk/src/lexical.rs#L1014) · [CLI 인자](../../../../crates/quanta-index-searchctl/src/native/code_search.rs#L103) · [문자열 문법](../../../../crates/quanta-index-contract/src/query/code_search.rs#L555)
- [ ] **09.3c 정확성 선행.** 대응표의 공통 질의마다 양쪽 파일 집합이 `rg` 독립 정답과 일치해야 수치 비교에 넣는다. 거절·timeout·잘림은 분모에서 빼지 않고 따로 집계한다.
- [ ] **09.3d 측정과 합격선.** FULL 구축 시간, 한 파일 반복 편집·delete·rename의 게시→검색 가능 시각, 읽기·게시 동시 부하의 검색 p95/p99, 쓰기 바이트·peak 디스크·RSS를 `AB`/`BA` 5쌍으로 잰다. 비율 합격선은 **실행 전에** 이 체크박스에 적고, 실행 뒤에는 바꾸지 않는다. Native 고유의 원자 게시·ACK 재생·고정 뷰 계약은 비율이 아니라 절대 통과로 따로 판정한다.

**담당** 기존 Bench 오너([05](05-bench-callers-hosted-ci.md)·[07](07-product-qualification.md)), F 인수. **상태** 09.3a 결정은 열려 있다. 로컬 Zoekt etcd 1,421파일·정확성 4/4를 인수한다. Linux 후보의 입력 고정과 짝 비교는 `NOT_RUN`이다. [V02 실행 근거](../../nov-24-native-enhancement/tickets/V02-zoekt-comparison.md)

## 09.4 · 고정 뷰 페이지 순회의 반복 비용

main의 페이지 조회는 세션·view·instance·query에 결속한 순위를 재사용한다. 기존 SDK 차등 회귀에서 동일 결과를 확인했고 7개 Source의 일반 페이지와 캐시 이어 읽기의 본문 방문은 **8회/1회**였다. [코드](../../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport/page.rs#L52) · [P01 원문](https://github.com/josongmin/quanta-index/blob/7bdf4756eed3d5653bdbedba64f41765fde2b80e/docs/plans/nov-24-native-enhancement/tickets/P01-ranked-pagination.md) · [09.4 과거 계측](https://github.com/josongmin/quanta-index/blob/7bdf4756eed3d5653bdbedba64f41765fde2b80e/docs/plans/nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#094--고정-뷰-페이지-순회의-반복-비용)

- [ ] **TEXT·Runtime · 승인 설치 비용.** 같은 Source cut과 공개 SDK 커서로 rank share 0/양수를 대조한다. 1,000파일 `page_cost`와 공개 소비자의 끝 페이지에서 결과·순위·`matched`, posting/body 수, 캐시 hit, 최대 보유 메모리, p95/p99를 기록한다. 낮은 Work·메모리 조건의 재평가와 예약 오류 전파를 함께 판정한다. 승인 후보 입력 **BLOCKED**. [보호 설치 공급](../../dec-8-index-closeout/REMAINING.md#protected-search)
