# V02 · Zoekt 동일 조건 비교 준비와 실행

## 현황

첫 페이지의 Native 단독 RCA·변경은 [Pack 착수·검증](../../dec-8-index-closeout/REMAINING.md#pack-cutover)에서 관리한다. 이 티켓은 이전 FULL 거절 및 동일 조건 Zoekt 비교의 입력·분모·제품 판정을 유지한다.

Zoekt `b55ce727df8c`는 Git FULL·DELTA, 무변경 생략, shard 재적재·정리와 공개 검색을 제공한다. Native와 게시·결과 단위가 다르다. [09.3 비교 정책](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#093--nativezoekt-동일-조건-비교의-입력과-합격선)의 09.3a 출하 게이트 결정은 열려 있으며 기본안은 비게이트다. 09.3b에는 Caddy·etcd·Large 코퍼스와 질의 대응 초안이 있다. etcd의 로컬 Zoekt↔원문 파일 집합을 확인했다. 고정 Linux 후보 입력과 Zoekt `AB`/`BA` 5쌍은 `NOT_RUN`이다. 기존 Native Record·Large나 구 후보 영수증은 Zoekt 짝비 증거가 아니다. 구 서명 릴리스 대비 [07 고정 비교](../../nov-20-native-cutover-closeout/tickets/07-product-qualification.md#원-e07과-비교)는 별개다.

**로컬 etcd 정확성 기준.** upstream `be3acf4ed017efb7008beb08585d890e5364ce93`의 1,489 Git blob 중 보존된 입력 1,421파일의 경로와 blob digest를 전부 대조했다. 이 파일 집합을 Go 1.27.3, clean Zoekt `b55ce727df8cfbed76b8a1420445fd0cf93f3256`의 `zoekt-index -disable_ctags -parallelism 2`로 색인했다. `zoekt -v -l`과 `rg -l --hidden --no-ignore`의 파일 집합은 대소문자 구분 `RegisterClusterHandlerServer` 1건, 비구분 1건, `Register[A-Za-z]+HandlerServer` 3건, 고정 무결과 0건에서 **4/4 `VERIFIED` · exit 0**이었다. 질의별 `FilesSkipped`·취소·`ShardsSkipped`는 0이다. 로컬 기준은 Git FULL·DELTA나 지연 측정에 사용하지 않는다. [etcd 기준 실행](/Users/songmin/Library/Caches/quanta-index/v02-zoekt-oracle.ZTqaPG/etcd-oracle.log) · [고정 Zoekt 인덱서](https://github.com/sourcegraph/zoekt/blob/b55ce727df8cfbed76b8a1420445fd0cf93f3256/cmd/zoekt-index/main.go) · [원본 입력 기록](../../nov-12-native-cutover/tickets/NC-F-integration.md#원본-sdk60-입력-복구와-실행-검증)

**Native 대조 시도.** 이전 원장은 같은 1,421파일·8,666,217바이트의 로컬 NoFeatures `native_corpus`가 프로필 게시와 Source 스테이징 뒤 FULL 대기에서 SDK 60초 기한을 넘겨 exit 1로 종료됐다고 기록한다. 원 로그는 현재 부재다. Native 최적화 빌드의 FULL·조회·재오픈 수락은 기존 TEXT 07.3에서 수행한다. V02는 그 후보와 입력을 받아 공통 질의의 정확성과 Zoekt 짝 비용을 판정한다. [TEXT 07.3](../../nov-20-native-cutover-closeout/tickets/07-product-qualification.md#sdk60와-large)

**12월 12일 · SDK60 입력 복구.** 고정 Git 커밋에서 Caddy 590파일과 etcd 1,421파일을 다시 물질화했다. 두 원본 manifest SHA-256, 파일별 SHA-256, manifest 순서의 전체 입력 SHA-256 및 고정 질의의 유일한 파일이 보존된 SDK60 바인딩과 일치한다. etcd 링크 blob 11개는 링크 문자열의 바이트를 일반 파일로 보존했다. 기존 TEXT 07.3의 입력으로 사용한다. [Caddy 원본 manifest](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/v02-sdk60-original-inputs-20261212/caddy/manifest.json) · [etcd 원본 manifest](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/v02-sdk60-original-inputs-20261212/etcd/manifest.json) · [기존 SDK60 입력 기록](../../nov-12-native-cutover/tickets/NC-F-integration.md#원본-sdk60-입력-복구와-실행-검증)

**etcd Git 비교 입력 차이.** `be3acf4ed017efb7008beb08585d890e5364ce93`의 Git blob 1,489개 중 SDK60 manifest에 없는 일반 파일이 68개다. SDK60의 1,421경로는 모두 Git에 있다. pinned Zoekt의 Git walker는 일반 파일과 symlink blob을 읽으며 원 커밋에는 `.sourcegraph/ignore`가 없다. 빠진 `api/authpb/auth.pb.go`(29,154 B)와 `api/etcdserverpb/rpc.pb.go`(609,624 B)는 기본 `file_limit` 2 MiB보다 작다. Linux 짝 비교는 실제 색인 경로와 본문 해시를 양쪽에서 대조한 뒤 시작한다. 기존 1,421파일 디렉터리 색인 결과는 로컬 정확성 기준이다. [etcd manifest](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/v02-sdk60-original-inputs-20261212/etcd/manifest.json) · [Zoekt Git walker](/Users/songmin/Library/Caches/quanta-index/v02-zoekt-oracle.ZTqaPG/zoekt/gitindex/tree.go#L201) · [기본 파일 상한](/Users/songmin/Library/Caches/quanta-index/v02-zoekt-oracle.ZTqaPG/zoekt/index/builder.go#L326)

Native 코퍼스 입력은 열린 소스 디렉터리에서 manifest와 본문을 읽고 링크·특수 파일을 거절한다. 본문을 읽은 뒤 명부를 다시 대조한다. Q `93386b024`는 Literal 원문 바이트와 기본 Native Text의 대소문자 비구분 단어가 각각 선언된 파일 하나에서만 일치할 때 결과 루트를 생성한다. 다른 파일의 대문자 표기 단어는 거절하며, 더 긴 단어 안의 부분문자열은 Text hit로 세지 않는다. 이 판독 비용은 `input_binding_ms`에 포함된다. [입력 검증](../../../../crates/quanta-index-searchd-harness/src/scale/native_index/corpus.rs#L581) · [회귀](../../../../crates/quanta-index-searchd-harness/src/scale/native_index/corpus.rs#L2084)

## 작업 범위

Sourcegraph가 제공하는 Zoekt 색인의 범위 판정은 기존 경로 목록·저장 본문 검증기를 사용한다. Q `3f02ccb38`은 캡처와 재생 모두 `skipped`가 명시적인 빈 배열일 때만 수용하고, 목록 요약 건수에 정수를 요구한다. 중앙 Python 회귀는 **6/6 · exit 0 `VERIFIED`**다. [기존 색인 범위 검증기](../../../../tools/benchmark/retrieval/sourcegraph_index_scope.py#L275) · [중앙 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC12-V02-zoekt-path-audit-progress-v1.json)

SDK60의 FileMap·Literal·Text 조회는 FULL 직후와 재시작 뒤의 정확한 뷰에서 원본 파일 및 적재된 owner·Source를 대조한다. Q `698d376fe`의 FileMap 판정은 manifest와 적재된 Source에서 첫 prefix 페이지의 경로·owner·Source·본문과 `has_more`를 계산해 실제 응답과 대조한다. 정상 prefix 형제 경로는 허용한다. Text는 정확한 hit 1개와 `matched = 1`을 요구한다. 중앙 Rust 회귀 3건은 **NOT_RUN**이다. 미입장이면 현재 Lance·`cargow` 입력을 반영한 Q `c236c37cf` 동결을 사용한다. 같은 프로필의 P02 ACK 2건도 미입장이면 기존 빌드 한 번으로 판정한다. 실제 SDK60은 기존 TEXT 07.3에서 판정한다. [공용 동결 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC12-V02-native-corpus-descriptor-admission-v1/v02-current-build-p02-shared-c236c37cf.json) · [검색 응답 검증](../../../../crates/quanta-index-searchd-harness/src/scale/native_index/corpus.rs#L784)

- [09.3a–b](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#093--nativezoekt-동일-조건-비교의-입력과-합격선)에 실행 전 게이트 여부·비율 기준, 고정 Zoekt 빌드/옵션·Native 후보, Linux·SSD·캐시, commit·파일 manifest와 제외 규칙을 기록한다. Git branch 입력과 미저장 worktree 입력은 별개 프로필로 표시한다.
- FULL, 한 파일 반복 편집·삭제·rename·no-op, shard 재적재·정리, 검색을 같은 원본에 매핑한다. Zoekt의 delta fallback·tombstone·개별 shard 게시와 Native의 Source cut·Catalog 뷰 차이를 결과에 표시한다. [Native 보강 범위](../readme.md#적대적-감사와-zoekt-비교)
- 질의 대응표에 대소문자·regex 방언·repo/branch/revision·file/lang 필터, 파일 대 line/chunk 결과 단위, top-k·전체 순회, `SearchOptions`의 shard/전체/표시 상한과 잘림 신호를 고정한다. 각 공통 질의의 파일 집합·원문 위치를 독립 정답과 먼저 대조한다.
- 언어 필터 비교에는 Native SDK `.language_any_of([language])` 또는 `searchctl code-search --language CODE`와 Zoekt `lang:LANG`을 사용한다. 비교에 사용할 언어별 파일 집합을 독립 manifest로 대조한다. Native 질의 문자열에 `lang:`을 넣으면 공개 CodeSearch 파서가 거절한다. [SDK 제약](../../../../crates/quanta-index-sdk/src/lexical.rs#L1014) · [CLI 인자](../../../../crates/quanta-index-searchctl/src/native/code_search.rs#L103) · [문자열 문법](../../../../crates/quanta-index-contract/src/query/code_search.rs#L555)
- 입력 준비에는 Q01·Q03의 완료된 공개 계약과 현행 Q02 범위 정책을 사용한다. 측정은 정확성·범위 합격 후 기존 [05 Bench 오너](../../nov-20-native-cutover-closeout/tickets/05-bench-callers-hosted-ci.md)와 [07 출하 비교 레인](../../nov-20-native-cutover-closeout/tickets/07-product-qualification.md)에서만 수행한다.
- 비교 검증기는 `abstained` 행에서 비어 있지 않은 후보 목록·건수, 양성 히트, 무정답에 대한 비어 있지 않은 결과 신호를 거절한다. 모순 4건이 수정 전 집계에 들어갔고, 수정 후 파일 비교·랭킹 리플레이·다제품 집계 Python 회귀 **183/183 `VERIFIED`**. [관측 검증](../../../../tools/benchmark/retrieval/lexical_file_comparison.py#L1256) · [회귀](../../../../tools/ci/tests/test_lexical_file_comparison.py#L471)
- 외부 capture 재생과 Native 채점이 실제로 읽은 suite·query-pack의 SHA-256을 동일 입력에 결속한다. 실행 중 파일을 바꾼 뒤 원복해 전후 경로 검사에서 사라진 불일치 3건이 수정 전 통과했다. 수정 후 파일 비교·랭킹 리플레이·다제품 집계 Python 회귀 **188/188 `VERIFIED`**. [입력 결속](../../../../tools/benchmark/retrieval/lexical_file_comparison.py#L1580) · [원복 회귀](../../../../tools/ci/tests/test_lexical_file_comparison.py#L180)

## 완료 조건

- [ ] [09.3c](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#093--nativezoekt-동일-조건-비교의-입력과-합격선)의 공통 기능은 양쪽 결과가 독립 정답과 일치하고, 거절·timeout·잘림을 원 분모에 남긴다. 불일치는 해당 Q/Source 결함 오너에게 넘긴다.
- [ ] [09.3d](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#093--nativezoekt-동일-조건-비교의-입력과-합격선)의 `AB`/`BA` 5쌍에서 FULL, 게시→검색 가능 시각, 동시 읽기 p95/p99, 쓰기 바이트·peak 디스크·RSS를 원값과 신원에 결속한다. 비율 합격선은 첫 실행 전에 09.3에 확정한다.
- [ ] Zoekt 비교가 09.3a에서 비게이트이면 결과를 참고 지표로 기록한다. 게이트로 승인된 경우에만 그 사전 기준을 V03에 전달한다. Native 고유 ACK 재생·고정 뷰는 [08](../../nov-20-native-cutover-closeout/tickets/08-release-activation.md)의 절대 수용으로 판정한다.

## 의존·인계

Q01–Q03의 공개 검색 정확성·범위, S01–S02/D01–D02의 생산·복구 결과가 측정 대상 후보를 정한다. [04 유지 오라클](../../nov-20-native-cutover-closeout/tickets/04-maintained-test-migration.md)과 [06 퇴역 후보](../../nov-20-native-cutover-closeout/tickets/06-tantivy-retirement.md)를 재사용한다. V02는 별도 출하 게이트나 경쟁 실행기를 등록하지 않는다.
