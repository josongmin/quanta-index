# 03 · Lexical Source pack 실험과 typed row 판정

03은 첫 페이지 W0 공개 검증과 W1 typed row 실험을 소유한다. 합류한 reader·객체 신원·FD 입장·open 분모는 [Native custody ADR](../../../adr/NOV-07-001-native-index-execution-and-custody.md#experimental-sourcerecord-pack-reads)에 있다. 후보별 수정과 과거 Q03 물리 비용은 [압축 전 원문](../../../ARCHIVE-INDEX.md#2026-12-10-q03-lexical-pack-compaction)에서 복구한다.

<a id="dec09-q03-first-runtime"></a>

## W0 실행 대기

최신 03 후보 `9a3964dfc`의 8개 소유 blob이 중앙 Storage 실행 커밋 `0fffe3983` (tree `0f13fa37ea04`)과 모두 일치한다. 8개 후속 변경은 Q main 합류 대기 중이다. 공개 W0 통과는 0/4다. Storage 첫 시도는 Xcode SDK의 TAPI 파일을 `ld64.lld`가 읽지 못해 테스트 선택 전에 `FAILED` 0/0/0·exit 101로 끝났다. Apple CLT 재시도는 15/D02의 공유 테스트 반환 타입 오류 `E0308`으로 `FAILED` 0/0/0·exit 101이었다. 중앙 후계 `5564eb4e0`은 그 오류를 수정했고 03 소유 blob 8개를 보존했다. ARM64 Linux의 `strace` 실행은 확인했으나, release 빌드 중 Docker 데몬이 종료돼 exit 125, 본문 0이었다. 집계 파서 회귀는 Python 3.12에서 paired 11/11, warm 3/3으로 `VERIFIED`다. [Storage 첫 시도](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-03-user-authorized-existing-w0-batch-v1/storage-wrapper/terminal.json) · [CLT 종단 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-03-user-authorized-existing-w0-batch-v1/storage-wrapper-02-clt/terminal.json)

### 현재 담당과 다음 결정

| 순서 | 담당 | 남은 작업 |
| --- | --- | --- |
| 1 | 중앙 검증 | 기존 Storage 후계 `DEC10-03-w0-storage-d02-compile-repair-v3`의 종단을 인수한다. 후계는 원 요청 `DEC9-03-public-raw-w0-v1`의 같은 selector를 재사용한다. 혼합 repo UDS·16,388건 loose `B`·128행 1 MiB raw SDK/CLI는 `desktop-linux` 데몬 연결 실패와 승인된 대체 ARM64 Linux `strace` 환경 부재로 `BLOCKED`다. 환경 확보 후 원 요청 `DEC8-03-raw`와 `DEC9-03-public-raw-w0-v1`에서 같은 release Runtime 바이너리·ViewRef·SourceCut·Source 명부로 판정한다. [loose 기준 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-03-raw.json) · [Storage·공개 raw 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-03-public-raw-w0-v1.json) · [Storage 후계 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-03-w0-storage-d02-compile-repair-v3.json) |
| 2 | 중앙 검증·03 | 첫 결과가 유효하면 기존 질의 matrix, warm A/A·A/B, 게시 중 pin, pack 크기 입력을 판정한다. 최초 실패가 나오면 같은 동결에서 해당 소유 경로를 수리한다. [질의 matrix](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-03-w0-query-matrix-input-v1.json) · [warm](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-03-w0-warm-root-pair-input-v1.json) · [게시 중 pin](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-03-w0-pinned-publish-input-v1.json) |
| 3 | 03 | W0 통과 뒤 검증된 후보의 8개 경로를 로컬 main에 선별 합류하고 W1 typed row를 구현한다. W1 정확성·open·비용 증거를 `DEC8-03-gate`로 인계한다. [W1 조건](#w1--같은-pack의-typed-row-gate) |
| 4 | 22 | `DEC8-03-gate VERIFIED`와 15 복구 증거를 받아 영속 위치·게시·회수·절체를 연결한다. 22의 loose Runtime·retained BOOT 회귀는 별도 중앙 요청을 사용한다. [22 조건부 절체](22-lexical-pack-cutover.md) |

**후보 적용 범위.** `b7dd4ff73..9a3964dfc`의 fixture 6개와 Storage 실험 2개만 적용한다. 03 작업용 브랜치는 `codex/dec10-03-w0-log-boundary`를 쓴다. 중앙 재판정은 같은 동결 커밋과 원 요청 ID를 재사용한다. 혼합 repo selector는 main의 외래 경로 커서 회귀를 포함한 현재 `repo_predicates.rs`에서 실행한다. [선행 작업본 복구](../../../ARCHIVE-INDEX.md#2026-12-10-q03-lexical-pack-compaction) · [혼합 repo 소스](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/repo_predicates.rs)

**집계 입력 후계.** 타임스탬프가 없는 open 계열 행이 Source open 수에서 빠지는 경로와, 측정·layout보다 앞선 성공 요약이 새 관측을 통과시키는 경로를 거절한다. 중앙은 집계 입력을 `READY_STATIC` 0/0/0으로 인수했다. 이후 Python 3.12의 paired v5는 13/13, layout v2는 3/3이 통과했고 둘 다 exit 0이다. 이 결과는 집계 파서 범위다. Warm 집계의 기존 3개 결과는 해당 버전에 귀속한다. Rust 실행이 이미 존재하면 같은 원 trace와 로그를 다시 집계한다. [중앙 인수 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-03-w0-trace-and-layout-completeness-input-v1.json)

## W0 · 기준선과 원본 pack

- **동결 입력.** Q tree·lock·feature·release flags, S/Q 소비 버전, CPU·메모리 한도, root inode·장치, LayeredV2 recipe와 `text_order_memory_bytes`를 기록한다. sparse 4,097/8,194/16,388, cache 0/양수의 4,096/4,097 경계, Native 희소·공통어·repo·phrase·regex, CodeSearch Literal 및 첫·반복·다음 페이지를 판정한다. 혼합 repo는 A를 고정하고 B만 늘린다. 같은 view에서 순위 JSON·BM25 비트·cursor를 독립 FULL과 대조한다. [기준 exact](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/literal_anchor.rs) · [J04 원 selector](../../nov-24-native-enhancement/tickets/Q03-regex-budget.md) · [P01](../../nov-24-native-enhancement/tickets/P01-ranked-pagination.md)
- **정확성과 고장.** 16,388 exact에서 Source 인증 **16,386회**, 같은 결과·순서·DF·첫 오류 ordinal을 요구한다. slot 겹침·EOF·truncation, 잘못된 ref·namespace·digest, 동일 길이 변조·inode 교체, 비선택 Source와 복수 손상, 취소·deadline·budget·FD/메모리 거절을 확인한다. 실패는 부분 DATA 0, 종료 뒤 FD·pin·memory grant 0이다. 보호 scope 밖의 Source 손상은 선택 repo에 영향을 주지 않는다. [공개 raw exact](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/literal_anchor/raw_pack_experiment.rs) · [Storage exact](../../../../crates/quanta-index-storage/src/object/raw_source_pack/tests.rs)
- **물리 open.** loose 원 trace에서 Source 데이터 파일의 성공 open `B`를 한 번 계산한다. raw의 Source loose open과 최초·재개방 pack open 합계가 **`≤ floor(B/5)`**여야 한다. Source 명부 해시·ViewRef·SourceCut·root witness로 두 원 trace를 결속한다. thread별로 완료된 syscall과 요청 경계를 검증한다. manifest/sidecar open·lookup, read·metadata syscall, 반환 바이트와 장치 읽기를 함께 보고한다. [현재 open 집계 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-03-w0-open-window-input-v1.json) · [파일 I/O 집계 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-03-w0-bound-file-io-profile-input-v1.json)
- **pack 크기와 지연.** 기존 selector에서 64/128/256행과 128행의 1 MiB·4 KiB cap을 같은 조건으로 비교한다. byte cap은 header·slot entry·canonical wire를 합산한다. pack 수·크기는 해당 open/warm 로그의 SHA에 결속한다. 캐시 0과 진단 probe off에서 A/A 동일 root를 먼저 재고, A/B는 동일 장치의 별도 root를 사용한다. 블록별 예열 2회, fresh session, 교대 A/B 최소 5쌍과 arm·질의군마다 timed 요청 1,000개 이상을 확보한다. 기존 warm fixture는 세션 생성 뒤의 SDK 페이지 호출을 재며, 장치 cold와 동시 게시 부하는 별도 구간으로 기록한다. timeout·거절·큐 대기를 포함해 p50/p95/p99와 장치 읽기·pressure·swap·RSS·FD를 보고한다. [cap 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-03-w0-byte-cap-input-v1.json) · [최신 warm 집계 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-03-w0-log-boundary-input-v1.json)

## W1 · 같은 pack의 typed row gate

W0의 정확성·물리 open·재현성이 통과하면 03이 착수한다. 현재 Lexical은 `SourceRecordOwner::decode_json`을 사용한다. 게시 시 엄격한 decoder가 승인한 raw wire에서 `path`, body ref, byte 길이, admission, repo, language를 만든다. slot과 row를 1:1 ordinal로 연결하고 manifest가 원본 길이·ref·digest·children과 row digest를 함께 인증한다. 외부 import는 원본에서 row를 재생성하거나 typed rebuild를 요구한다. 조회는 원본 wire를 검증한 뒤 typed 필드를 사용한다. 참조 필드는 pack lease, 소유 결과는 메모리 lease에 결속한다. 공용 Lexical scope 변경은 [06](06-query-scope.md)의 합류 순서를 따른다. [Core decoder](../../../../crates/quanta-index-core/src/index/records.rs) · [현재 Lexical 호출](../../../../crates/quanta-index-lexical/src/native/text_query.rs#L1507)

미지·중복 JSON 필드, 정규화·선택 필드, 같은 ordinal의 외래 ref, repo/path/body/admission 오표기를 독립 decoder로 대조한다. W0 open 한도와 동일 공개 결과·DF·늦은 손상 거절·자원 반환을 유지하고 기존 J04 21개를 새 tree에서 판단한다. **Source wire 인증 16,386회, Source JSON decode 0회, SDK p95 후보/기준 짝비 중앙값 ≤0.80과 A/A 변동 밖 개선**을 같은 후보에서 확인한다. warm 16,388 exact p95 ≤500ms·p99 ≤1s는 별도 최적화 목표다. [22 제품 수용](22-lexical-pack-cutover.md)

## 결과 인수와 중단

같은 동결에서 compile/selector·selected/executed/passed·exit·원 로그를 인수한다. W0 open, W1 정확성·p95, release 재현성 중 하나가 실패하면 W2 착수를 중단한다. FULL·1-file DELTA·16-layer compaction의 임시 쓰기와 공간 증가는 [P02](../../nov-24-native-enhancement/tickets/P02-layered-delta-cost.md)가 판정한다.
