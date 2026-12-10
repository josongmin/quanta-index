# 03 · Lexical Source pack 실험과 typed row 판정

03은 첫 페이지 W0 공개 검증과 W1 typed row 실험을 소유한다. 합류한 reader·객체 신원·FD 입장·open 분모는 [Native custody ADR](../../../adr/NOV-07-001-native-index-execution-and-custody.md#experimental-sourcerecord-pack-reads)에 있다. 후보별 수정과 과거 Q03 물리 비용은 [압축 전 원문](../../../ARCHIVE-INDEX.md#2026-12-10-q03-lexical-pack-compaction)에서 복구한다.

<a id="dec09-q03-first-runtime"></a>

## W0 · 공개 검증과 물리 open

| 범위별 최신 본문 | 선택/실행/통과 | Exit | 결과 |
| --- | --- | --- | --- |
| Storage exact | 1/1/1 | 0 | `VERIFIED`. `5564eb4e0`의 D02 fixture 반환형 수정은 Q main `369afd8a9`에 있다. [Storage 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-03-w0-storage-d02-compile-repair-v3.json) |
| 혼합 repo UDS | 1/1/1 | 0 | `VERIFIED`. `4618dcbe2`의 혼합 repo fixture 수정은 Q main `fc794f4d8`에 있다. [혼합 repo 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-03-user-authorized-existing-w0-batch-v1/linux-runner-02-e0599/mixed_repo/terminal.json) |
| 16,388 loose SDK/CLI · 무추적 복구 | 1/1/1 | 0 | `VERIFIED`. 첫 SDK 페이지 5,705 ms. 조회 전후 ViewRef·SourceCut·Source 명부 일치. [loose 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-03-w0-loose-settle-diagnostic-v2.json) |
| 16,388 공개 raw SDK/CLI · 무추적 복구 | 1/1/0 | 101 | `FAILED`. Native·scoped SDK·CLI 응답 비교 뒤 Source 인증 단언이 실패했다. [raw 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-03-w0-recovered-elf-pair-input-v1/untraced-raw/terminal.json) |
| 인증 계측 수정으로 기존 raw selector 재검증 | — | — | `NOT_RUN`. 중앙 동결 `c9589a40d`의 소유 8개 blob은 제출본 `81c9432b6`과 일치한다. 중앙 실행기는 슬롯 대기 중이다. [동결 소스](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-03-w0-authentication-census-repair-v1/materialization.json) · [재검증 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-03-w0-authentication-census-repair-v1.json) |
| 짝지은 물리 Source open | — | — | `BLOCKED`. 같은 새 ELF에서 raw exact 통과와 loose/raw 성공 trace가 필요하다. `B`와 `floor(B/5)` 미확정. |

이전 ARM64 추적 실행 `4618dcbe2`에서 loose와 raw는 모두 loose 첫 SDK 페이지의 30초 IPC 제한에서 멈췄다. loose의 미완료 요청 창에서 trace 한 스레드의 성공 object open 11,383건 중 Source open은 10,025건이었다. 최소한 이 요청의 성공 종단과 양쪽 trace가 필요하므로 이 값은 `B`에 사용하지 않는다. 같은 ELF의 무추적 재시도는 조회 전 fixture 게시 작업이 32회 재조정 후 미완료로 끝났다. [동결과 요청 창](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-03-user-authorized-existing-w0-batch-v1/linux-runner-02-e0599/loose-timeout-observed.json) · [이전 raw 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-03-user-authorized-existing-w0-batch-v1/linux-runner-02-e0599/raw-timeout-observed.json) · [이전 무추적 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-03-user-authorized-existing-w0-batch-v1/linux-w0-timeout-untraced-loose/terminal.json)

무추적 복구 양쪽은 Linux ARM64 release `6cc707a9f`, tree `d8406c4b0ad1`, ELF `35cc7b5ab2266e17f46f552ea2ec6aa81d3c57b1a43093e49baf64a0e62d8b3b`를 사용했다. 게시 재조정 수정은 Q main `33845a336`에 선별 합류했다. raw는 128행·1 MiB cap으로 16,388개 Source의 pack 129개를 생성했고 물리 open 판정 전에 단언에서 멈췄다. [공통 ELF 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-03-w0-recovered-elf-pair-input-v1.json)

과거 C2의 16,386은 deferred posting 단계의 Source 인증 수다. 같은 fixture의 common term은 16,387개 owner를 포함한다. 선택된 한 Source는 Literal anchor로 연결된 universe에서 먼저 인증되고, `file.contains`와 결과 경로 투영에서 각각 owned get으로 두 번 인증된다. 따라서 공개 W0에서는 posting 단계 16,386과 전체 slot 인증 16,389를 구분한다. 후보 `81c9432b6` (tree `d1e251b47338`)는 전체 16,389회, payload 16,387회와 owned get 2회를 각각 확인한다. 응답 일치·인증 단언 앞에 원 카운터를 출력하며, 실패한 본문은 집계가 거절한다. Q main `d5afe5997`의 격리 index에서 두 패치를 순서대로 적용했다. 합성 tree `25e753c7a45e`의 소유 파일 8개 blob은 동결 후계와 일치했고 기존 게시 helper와 Cargo.lock도 대조했다. 검증 후계는 새 ELF와 인증 카운터 형식을 사용하고 물리 open은 census v5·paired v6에서 대조한다. [기존 raw 재검증 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-03-w0-authentication-census-repair-v1.json)

### 현재 담당과 다음 결정

| 순서 | 담당 | 남은 작업 |
| --- | --- | --- |
| 1 | 중앙 검증·03 | `81c9432b6`으로 새 Linux ARM64 ELF를 동결하고, 기존 `DEC9-03-public-raw-w0-v1`의 raw selector를 무추적 30초 조건으로 재검증한다. Storage·혼합 repo와 기존 loose 진단은 각 동결의 증거로 재사용한다. [중앙 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-03-w0-authentication-census-repair-v1.json) |
| 2 | 중앙 검증·03 | 무추적 raw가 동일 30초 조건에서 공개 페이지를 완료하면, 동일 ELF에서 두 기존 selector의 open 계열 중심 추적으로 paired `B`와 `floor(B/5)`를 판정한다. 진단용 연장 timeout은 제품 판정에서 제외한다. 이후 기존 질의 matrix, warm A/A·A/B, 게시 중 pin, pack 크기 입력을 판정한다. 최초 실패가 나오면 같은 동결에서 해당 소유 경로를 수리한다. [질의 matrix](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-03-w0-query-matrix-input-v1.json) · [warm](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-03-w0-warm-root-pair-input-v1.json) · [게시 중 pin](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-03-w0-pinned-publish-input-v1.json) |
| 3 | 03 | W0 통과 뒤 검증된 후보의 8개 경로를 로컬 main에 선별 합류하고 W1 typed row를 구현한다. W1 정확성·open·비용 증거를 `DEC8-03-gate`로 인계한다. [W1 조건](#w1--같은-pack의-typed-row-gate) |
| 4 | 22 | `DEC8-03-gate VERIFIED`와 15 복구 증거를 받아 영속 위치·게시·회수·절체를 연결한다. 22의 loose Runtime·retained BOOT 회귀는 별도 중앙 요청을 사용한다. [22 조건부 절체](22-lexical-pack-cutover.md) |

**후보 적용 범위.** W0 공개 reader `d271540c8`·`cb15f28ef`는 Q main에 있다. Q 로컬 `58dca25b5`와 원격 `c15b4775d`에서 후속 후보와의 차이는 소유 fixture 6개·Storage 실험 2개다. W0 통과 후 파일별로 대조해 그 8개 경로의 검증된 변경만 합류한다. 제품 조회의 수정이 필요하면 `text_query.rs`의 deferred Source 인증과 `text.rs`의 pinned owner/object 검증을 유지한다. [선행 작업본 복구](../../../ARCHIVE-INDEX.md#2026-12-10-q03-lexical-pack-compaction)

중앙이 원 warm·layout 물리 경로를 해제했다. 미커밋·untracked·ignored 변경이 없음을 재확인하고 `dec10-03-w0-log-boundary` 체크아웃과 동명의 `codex/` 브랜치를 제거했다. 원 tree는 `refs/archive/dec10-lane03/w0-log-boundary-v1`에 보존했다. 중앙의 W0 체크아웃은 `c9589a40d`에 있다. [중앙 경로 해제](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-03-w0-log-boundary-checkout-release-v1.json)

**현행 main 기반 합성 후보.** `971522a31` (tree `9dbb06a95943`, base `2e57d1c70`)는 `anchored_service_with_session_config`와 호출하는 fixture를 같은 8개 경로로 동결했다. 합성된 `protected_revision.rs` blob은 성공한 loose 동결의 blob과 일치하고, 공용 게시 helper는 main `33845a336`을 그대로 상속한다. 격리 index 적용과 경로 범위를 확인했다. 중앙이 8개 blob을 `READY_STATIC 0/0/0`으로 인수했다. [최종 raw·matrix 소스 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-03-w0-main-cohort-input-v1.json)

Q `main` `4c46e373d`의 별도 임시 index에 최종 패치를 다시 적용했다. 원 동결의 소유 8개 blob이 모두 재현됐고 `Cargo.lock`과 공용 게시 helper는 동일했다. 첫 raw 진단은 선행 loose에서 사용한 ARM64 ELF `35cc7b5a…`를 SHA-256으로 재확인해 사용한다. 이 ELF의 실행 결과와 최종 8경로 소스 동결의 검증 결과는 각 입력에 귀속한다. [복구 ELF 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-03-w0-recovered-elf-pair-input-v1.json)

**페이지 커서 검증 후보.** `81358d0d5` (tree `7a9c3c24143f`)는 `9a3964dfc`의 기존 query matrix 한 줄을 보강한다. loose·raw arm이 반환한 stateless 커서의 전체 값을 비교한다. 별도 페이지 세션은 각 arm에서 검증한다. 이 검증은 기존 ELF에서 통과한 loose 진단과 별도로 판정한다. 격리 index의 8개 파일 적용과 `git diff --check`는 통과했다. 중앙은 해당 commit·tree·패치를 `READY_STATIC 0/0/0`으로 인수했다. matrix 본문은 `NOT_RUN`이다. [중앙 matrix 인수 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-03-w0-query-matrix-cursor-input-v2.json)

**공개 raw 실패 검증 후보.** `a3abd91ba` (tree `7f7d8e08c832`)는 같은 공개 exact에서 두 손상 요청의 첫 UDS 응답이 `CorruptObject`인지 직접 확인한다. 기존 pin·FD 검사를 유지하고 서비스 종료 후 live·retained 메모리와 pending escape가 0인지 관측한다. 비선택 repo pack 손상은 이미 통과한 혼합 repo exact가 검사한다. 격리 index 적용은 통과했고 새 raw 본문은 `NOT_RUN`이다. [기존 raw 후계 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-03-w0-raw-fault-custody-input-v1.json) · [혼합 repo 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-03-user-authorized-existing-w0-batch-v1/linux-runner-02-e0599/mixed_repo/terminal.json)

**이전 실험 소스 보존.** 중앙이 최초 standalone census와 raw probe의 물리 경로 의존을 해제했다. 두 detached 체크아웃은 tracked·untracked·ignored 변경이 없어 제거했다. 원 census `0dc8e057fe`와 raw probe v3 `978d697fe`를 bundle에 보존했다. 옛 raw probe v2 `f5bd47f83`는 v3의 조상이다. [중앙 경로 해제](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-03-raw-input-adoption-v1.json) · [복원 bundle](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-03-experiment-sources.bundle)

**집계 입력 후계.** 타임스탬프가 없는 open 계열 행이 Source open 수에서 빠지는 경로와, 측정·layout보다 앞선 성공 요약이 새 관측을 통과시키는 경로를 거절한다. 중앙은 집계 입력을 `READY_STATIC` 0/0/0으로 인수했다. 이후 Python 3.12의 paired v5는 13/13, layout v2는 3/3이 통과했고 둘 다 exit 0이다. 이 결과는 집계 파서 범위다. Warm 집계의 기존 3개 결과는 해당 버전에 귀속한다. Rust 실행이 이미 존재하면 같은 원 trace와 로그를 다시 집계한다. [중앙 인수 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-03-w0-trace-and-layout-completeness-input-v1.json)

paired v6·census v5의 요청 SHA 세 개를 확인했다. 독립 검토에서 Python 3.12.12로 합성 로그 15/15, exit 0을 보고했다. 호스트 기본 Python 3.9.6은 `Path.hardlink_to` 미지원으로 14건 통과·1건 오류였다. 중앙에는 새 실행 없이 기존 결과 인수와 3.12 사용을 전달했다. [파서 인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-03-w0-authentication-census-parser-custody-v1.json)

**warm layout 결속.** 기존 warm selector에 128행·1 MiB cap을 모두 고정한다. 후계 집계기는 같은 exact 로그의 SHA-256, 16,388개 Source의 pack layout, layout 뒤의 timed block과 성공 종단을 함께 확인한다. 외부 인수에는 cap 불일치·layout 미기록·시간 순서·다른 로그 해시에 대한 회귀 네 건을 묶었다. 요청에 기록된 Python 입력 네 파일의 SHA-256을 대조한 뒤 `python3 -B DEC10-03-test-w0-warm-layout-v5.py -v`로 합성 로그 회귀 **4/4 · exit 0 VERIFIED**를 확인했다. 실제 warm selector와 p95 판정은 `NOT_RUN`이다. [기존 warm 후계 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-03-w0-warm-layout-v5-input-v1.json)

## W0 · 기준선과 원본 pack

- **동결 입력.** Q tree·lock·feature·release flags, S/Q 소비 버전, CPU·메모리 한도, root inode·장치, LayeredV2 recipe와 `text_order_memory_bytes`를 기록한다. sparse 4,097/8,194/16,388, cache 0/양수의 4,096/4,097 경계, Native 희소·공통어·repo·phrase·regex, CodeSearch Literal 및 첫·반복·다음 페이지를 판정한다. 혼합 repo는 A를 고정하고 B만 늘린다. 같은 view에서 순위 JSON·BM25 비트·cursor를 독립 FULL과 대조한다. [기준 exact](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/literal_anchor.rs) · [J04 원 selector](../../nov-24-native-enhancement/tickets/Q03-regex-budget.md) · [P01](../../nov-24-native-enhancement/tickets/P01-ranked-pagination.md)
- **정확성과 고장.** 16,388 exact에서 posting 단계 Source 인증 16,386회의 범위를 보존한다. 공개 요청 전체에서 **payload 16,387회·owned get 2회**, 같은 결과·순서·DF·첫 오류 ordinal을 요구한다. slot 겹침·EOF·truncation, 잘못된 ref·namespace·digest, 동일 길이 변조·inode 교체, 비선택 Source와 복수 손상, 취소·deadline·budget·FD/메모리 거절을 확인한다. 실패는 부분 DATA 0, 종료 뒤 FD·pin·memory grant 0이다. 보호 scope 밖의 Source 손상은 선택 repo에 영향을 주지 않는다. [공개 raw exact](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/literal_anchor/raw_pack_experiment.rs) · [Storage exact](../../../../crates/quanta-index-storage/src/object/raw_source_pack/tests.rs)
- **물리 open.** loose 원 trace에서 Source 데이터 파일의 성공 open `B`를 한 번 계산한다. raw의 Source loose open과 최초·재개방 pack open 합계가 **`≤ floor(B/5)`**여야 한다. Source 명부 해시·ViewRef·SourceCut·root witness로 두 원 trace를 결속한다. thread별로 완료된 syscall과 요청 경계를 검증한다. manifest/sidecar open·lookup, read·metadata syscall, 반환 바이트와 장치 읽기는 해당 측정 구간에 귀속한다. [paired v6 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-03-w0-authentication-census-repair-v1.json) · [파일 I/O 집계 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-03-w0-bound-file-io-profile-input-v1.json)
- **pack 크기와 지연.** 기존 selector에서 64/128/256행과 128행의 1 MiB·4 KiB cap을 같은 조건으로 비교한다. byte cap은 header·slot entry·canonical wire를 합산한다. pack 수·크기는 해당 open/warm 로그의 SHA에 결속한다. 캐시 0과 진단 probe off에서 A/A 동일 root를 먼저 재고, A/B는 동일 장치의 별도 root를 사용한다. 블록별 예열 2회, fresh session, 교대 A/B 최소 5쌍과 arm·질의군마다 timed 요청 1,000개 이상을 확보한다. 기존 warm fixture는 세션 생성 뒤의 SDK 페이지 호출을 재며, 장치 cold와 동시 게시 부하는 별도 구간으로 기록한다. timeout·거절·큐 대기를 포함해 p50/p95/p99와 장치 읽기·pressure·swap·RSS·FD를 보고한다. [cap 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-03-w0-byte-cap-input-v1.json) · [최신 warm 집계 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-03-w0-log-boundary-input-v1.json)

## W1 · 같은 pack의 typed row gate

W0의 정확성·물리 open·재현성이 통과하면 03이 착수한다. 현재 Lexical은 `SourceRecordOwner::decode_json`을 사용한다. 게시 시 엄격한 decoder가 승인한 raw wire에서 `path`, body ref, byte 길이, admission, repo, language를 만든다. slot과 row를 1:1 ordinal로 연결하고 manifest가 원본 길이·ref·digest·children과 row digest를 함께 인증한다. 외부 import는 원본에서 row를 재생성하거나 typed rebuild를 요구한다. 조회는 원본 wire를 검증한 뒤 typed 필드를 사용한다. 참조 필드는 pack lease, 소유 결과는 메모리 lease에 결속한다. 공용 Lexical scope 변경은 [06](06-query-scope.md)의 합류 순서를 따른다. [Core decoder](../../../../crates/quanta-index-core/src/index/records.rs) · [현재 Lexical 호출](../../../../crates/quanta-index-lexical/src/native/text_query.rs#L1507)

미지·중복 JSON 필드, 정규화·선택 필드, 같은 ordinal의 외래 ref, repo/path/body/admission 오표기를 독립 decoder로 대조한다. W0 open 한도와 동일 공개 결과·DF·늦은 손상 거절·자원 반환을 유지하고 기존 J04 21개를 새 tree에서 판단한다. **posting 단계 Source wire 인증 16,386회, Source JSON decode 0회, SDK p95 후보/기준 짝비 중앙값 ≤0.80과 A/A 변동 밖 개선**을 같은 후보에서 확인한다. warm 16,388 exact p95 ≤500ms·p99 ≤1s는 별도 최적화 목표다. [22 제품 수용](22-lexical-pack-cutover.md)

## 결과 인수와 중단

같은 동결에서 compile/selector·selected/executed/passed·exit·원 로그를 인수한다. W0 open, W1 정확성·p95, release 재현성 중 하나가 실패하면 W2 착수를 중단한다. FULL·1-file DELTA·16-layer compaction의 임시 쓰기와 공간 증가는 [P02](../../nov-24-native-enhancement/tickets/P02-layered-delta-cost.md)가 판정한다.
