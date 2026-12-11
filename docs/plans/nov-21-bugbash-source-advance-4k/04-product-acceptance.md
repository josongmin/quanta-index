# 04 · 같은 제품 4K와 ANN4K의 수용

**담당과 실행 경로.** 빌드와 검증 관리가 기존 07 요청의 실행과 입력 대조를 맡는다. 결과는 [중앙 07 증거 원장](../dec-8-index-closeout/EVIDENCE.md#semantic-exacts)에 기록한다. 기존 prefix 실행기의 순서와 결과는 [01](01-attribution.md)에 보존한다. 현행 실행 순서는 [중앙 07 계획](../dec-8-index-closeout/REMAINING.md#semantic-validation)에 둔다.

## 현재 코드와 실행 판정

현행 구현과 중앙 실행 종단은 [07 증거 원장](../dec-8-index-closeout/EVIDENCE.md#semantic-exacts)에 기록한다. 바뀐 소스로 기존 요청을 묶는 순서는 [중앙 07](../dec-8-index-closeout/REMAINING.md#semantic-validation)에서 관리한다. [이전 구현·입장 이력](../../ARCHIVE-INDEX.md#2026-12-12-r09-product-qualification-summaries)

- **독립 ANN4K.** Semantic lib가 요청 예산으로 실제 Lance 파일셋의 후보를 수집하고 raw·파일 순위를 독립 exact와 비교한다. [ANN selector](../../../crates/quanta-index-semantic/src/native/embedding/tests/ann_product_tests/ann4k_tests.rs#L397) · [요청의 Lance 읽기 정산](../../../crates/quanta-index-semantic/src/native/ann_lance.rs#L970)
- **Product4K Off.** 선택된 daemon의 `serve-native`에 공개 UDS로 Source·검색·overlay 요청을 보낸다. runtime이 Worker→Kernel→Catalog를 통해 소유 작업을 실행한다. Native Semantic은 Lance 읽기와 쓰기·index seal에 요청 정산을 건다. [제품 진입](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality.rs#L2230) · [데몬 실행](../../../crates/quanta-index-searchd-runtime/tests/native_product_process.rs#L472) · [Lance write와 index seal](../../../crates/quanta-index-semantic/src/native/ann_lance.rs#L551)
- **Linux release.** `QUANTA_INDEX_SEARCHD_BIN`으로 승인 release ELF를 공급하고 stock SQLite/XFS project quota writer preflight를 통과한다. `QIDX_NATIVE_ANN_TRACE_DIR`을 비워 trace Off를 유지한다. `QUANTA_PROOF_DAEMON_WITNESS_DIR`·`QUANTA_PROOF_DAEMON_WITNESS_NONCE`로 증거를 요청하면 preflight와 세 번의 기동에 같은 sealed ELF를 쓰며, 실제 자식 ELF 해시 세 개를 승인 SHA-256과 대조한다. [Linux writer preflight](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality.rs#L104) · [실제 자식 ELF 세 개](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality.rs#L2926)

<a id="r09-release-image"></a>

**Linux release 이미지 결속 · P2.** `50aa230b3`에서 witness가 요청된 ANN은 writer preflight 전에 ELF를 봉인한다. 최초와 두 차례 재시작에서 같은 descriptor launch를 사용하고 실제 `/proc` 실행 이미지를 확인한 뒤 기존 witness를 작성한다. 중앙은 witness 해시를 승인 ELF에 결속한다. 경로 교체와 공용 sealed-image exact 2건의 Linux 실행은 **NOT_RUN**이다. [이미지 고정](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality.rs#L171) · [실제 자식 확인](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality.rs#L161) · [경로 교체 회귀](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality.rs#L205)

<a id="r09-writer-preflight-deadline"></a>

**Linux writer preflight 대기 · P2.** `f0ab4b019`에서 양성 writer preflight 자식의 90초 기한과 종료 회수를 추가했다. 기존 writer 내부 60초 budget에 시작 여유를 더했으며, captured XFS의 sealed 실행 이미지 stdin과 설정 digest를 유지한다. 공용 호출자는 ANN, read-view, retired RepoMap와 Native scale이다. 새 timeout exact는 **NOT_RUN**이다. 기존 sealed-image exact는 Linux 이미지 결속 회차에 포함한다. 승인 ELF·stock SQLite/XFS의 양성 입장은 별도 증거가 필요하다. [preflight 구현](../../../crates/quanta-index-searchd-harness/src/product_xfs.rs#L224) · [timeout exact](../../../crates/quanta-index-searchd-harness/src/product_xfs.rs#L318) · [sealed 이미지 회귀](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/native_boot/stock_xfs.rs#L80)

<a id="r09-diagnostic-boundary"></a>

**진단 출력 경계 · P2.** `cc616f1d6`에서 기존 64 KiB 읽기 한도를 유지하면서 완전한 진단 줄과 절단 표기를 보존한다. 마지막 줄이 UTF-8 문자 중간에서 잘릴 때 정상 종료한 본문이 디코딩 오류로 뒤집히던 경계를 수리했다. 실패 경로는 원 오류와 확보한 진단 prefix를 함께 반환한다. 기존 진단 exact 2건의 현행 실행은 **NOT_RUN**이다. [진단 경계](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality.rs#L1450) · [경계 회귀](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality.rs#L1521)

## 고정한 실행과 판정

| 실행 | 정확한 본문과 통과 조건 |
| --- | --- |
| 제품 4K · tracing Off | `quanta-index-searchd-runtime --test native_product_process`의 `ann_quality::product_native_ann_quality_4096x64_reopens_at_fixed_recall`. 단일 초기 SourceAdvance의 30초 요청·100만 읽기와 전체 fixture의 1,200초를 유지한다. 4,096 source 게시·materialization, 초기 검색, 첫 재시작, 교체·삭제 후 검색, 미저장 overlay의 검색과 종료 후 durable 결과, 두 번째 재시작 후 원본·변경 view 결과와 Lance 파일셋 확인까지 본문 1 PASS·exit 0. [제품 진입점](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality.rs#L2230) · [마지막 재시작 확인](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality.rs#L2770) |
| 독립 ANN4K | `quanta-index-semantic --lib`의 `native::embedding::tests::ann_product_tests::ann4k_tests::native_ann4k_selected_file_recall_matches_independent_exact`. 4,096×64·Q64·K10, 전체와 비어 있지 않은 각 필터 구간 Recall@10 ≥0.95, 빈 구간 0건 및 raw·파일 결과의 기존 oracle을 통과. 본문 1 PASS·exit 0. [독립 exact 비교](../../../crates/quanta-index-semantic/src/native/embedding/tests/ann_product_tests/ann4k_tests.rs#L397) · [필터별 판정](../../../crates/quanta-index-semantic/src/native/embedding/tests/ann_product_tests/ann4k_tests.rs#L796) |

**점수표를 읽는 기준.** 비어 있지 않은 각 파일 구간은 Q64×K10이므로 최소 608/640이다. raw는 구간마다 고정 질의 1개에서 독립 정답 집합과 정확히 일치해야 한다(10/10). 빈 구간은 분모 0으로 기록하고 hit 0·exhaustive를 확인한다. 원 제품 watchdog은 프로필 구성 후 시작하며 Nextest 전체 wall time과 다르다. 제품 공개 hit에는 owner·vector ID·score·선택적 chunk가 담긴다. source inventory 대조, 선택 경로 검사와 재시작 후 seal 검증의 범위를 구별한다. [raw·파일 판정식](../../../crates/quanta-index-semantic/src/native/embedding/tests/ann_product_tests/ann4k_tests.rs#L1047) · [제품 watchdog 시작](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality.rs#L2327) · [공개 hit 계약](../../../crates/quanta-index-contract/src/native_protocol.rs#L1204)

## 실패별 후속 작업

### 가장 먼저 실패한 경계로 분기

서로 다른 실행에서 첫 실패 단계가 달랐다. Root NoFeatures `205c7073…`는 초기 `SourceAdvance`에서 **30.0018초**, `DeadlineExceeded`로 실패했다. B 결합 `492227b4…`는 4,096개 게시 후 materialization에서 만료됐다. 과거 제품 단독 `6747f847…`는 4,096 owner를 915.319초에 완료한 뒤 증분 ANN seed 38에서 1,200초 watchdog에 걸렸다. 현 후보에서 실제로 실패한 단계와 비용으로 수리 범위를 정한다. [Root 후속 원장](../nov-20-native-cutover-closeout/tickets/07-product-qualification.md#ann-재시작-후속-실행) · [B 결합 실행](#기존-실행기-결과) · [제품 단독 실행](../../ARCHIVE-INDEX.md#retired-nc-b-semantic)

| 현 후보 Record에서 처음 확인한 결과 | 첫 수리 경계 |
| --- | --- |
| 초기 `SourceAdvance` 30초 또는 읽기 한도 실패 | 원 요청과 같은 operation의 durable 상태를 확인한다. `BuildPrepare → LexicalBuild → NativeTextPostings`의 시간·사용량을 대조한다. lane 39는 term dictionary 준비와 `apply_stream`을 함께 감싼다. 필요하면 두 자식 구간을 분리한다. 최초 취소 줄은 비용 귀속으로 사용하지 않는다. [30초 요청 생성](../../../crates/quanta-index-searchd-runtime/tests/native_product_process.rs#L1139) · [동일 요청 예산 전달](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality.rs#L676) · [lane 39](../../../crates/quanta-index-lexical/src/native/text.rs#L13797) |
| 초기 게시 성공 후 owner materialization 실패 | 같은 capture의 성공 owner 및 재시도에 대해 실제 ready 발견, assignment, enqueue, grant, worker 실행, 게시와 정산을 분리한다. 지배하는 단일 슬롯 비용 하나를 수정한다. [단일 슬롯 수정 결정표](#측정으로-고를-단일-슬롯-수정) |
| materialization 성공 후 검색·증분·overlay·재시작 실패 | 실제 처음 실패한 phase와 그 요청·view·남은 watchdog을 대조한다. 첫 daemon의 초기 trace는 이후 daemon의 시간을 입증하지 못하므로 해당 phase의 기존 계측을 사용한다. [제품 후반 흐름](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality.rs#L2135) |
| 제품 진단 본문 PASS | 정식 수용을 위해 원 tracing Off Product4K와 독립 ANN4K의 공통 입력과 본문 결과를 확인한다. |

**11월 22일 16:00 KST B 수정 후보.** Native Worker는 Kernel의 `execute_owned_work`를 호출한다. Kernel은 기존 Catalog 권한 검증에서 얻은 operation 상태로 신규 요청·Pending 복구·terminal을 분기한다. Catalog 잠금 대기 기한과 exact terminal 재생 회귀가 추가됐다. Catalog 회귀는 **VERIFIED 7/7**이다. 현 작업 트리의 Kernel/Worker 통합과 전체 PRODUCT4K는 **NOT_RUN**이다. 후반 처리 비용과 원 한도의 실제 재검증으로 병목 기여도를 판정한다. [Worker 호출](../../../crates/quanta-index-searchd-runtime/src/native_worker.rs#L1042) · [Kernel 분기](../../../crates/quanta-index-kernel/src/update.rs#L2233) · [Catalog 검증](../../../crates/quanta-index-catalog/src/native/authority/owned_work.rs#L827)

- **초기 게시 거절.** 실제 거절 axis·stage·누적 사용량과 남은 기한을 [01](01-attribution.md)의 닫힌 구간에 대조한다. 읽기 한도나 파일 수를 바꾸거나 여러 SourceAdvance로 분할하면 원 제품 실패 재검증이 성립하지 않는다.
- **게시 이후 watchdog.** 원 실행 로그의 실패 phase·seed, SDK 왕복과 provider 관측, 남은 기한으로 원인을 좁힌다. 128 완료 prefix는 후반 오버레이·두 번째 재시작을 실행하지 않는다. 수정한 뒤 기존 제품 본문을 처음부터 재검증한다. [기존 watchdog 기록](../../ARCHIVE-INDEX.md#retired-nc-b-semantic)
- **ANN 품질 실패.** 기존 LanceDB 실행의 `correlated_gt10pct`는 적격 2,048개에서 raw 8/10·파일 506/640이었다. 같은 seed·필터에서 exact 상위 owner가 속하는 리전과 8개 리전의 실제 방문·미처리 사유, 리전 내부 후보, 1,024 owner 한도 도달 여부, 재채점과 파일별 중복 제거 결과를 대조해 최초 누락 지점을 찾는다. 그 실행에서는 비어 있지 않은 구간의 리전 수와 당시 라우팅 상한이 모두 8이었다. 9번째 리전 제외 사례를 이 실패의 원인으로 인계하지 않는다. 이 경로의 Semantic 수리와 동일 ANN 본문 재검증도 기존 B 범위다. [선택/탐색 손실을 구분하는 회귀](../../../crates/quanta-index-semantic/src/native/embedding/tests/ann_product_tests/ann4k_tests.rs#L581)

### Lance 조회 취소 · 구현과 완료 기준

최초 감사에서는 `settle_query_batches`가 첫 오류를 보존하면서도 다음 배치가 계속 pending이면 반환하지 않는 경계를 결정적 스트림 회귀로 재현했다. 실제 Lance 정체와 제품 materialization 실패의 인과관계는 미확인이다. `scan`, `take`, scheduler I/O와 flat·IVF CPU 작업은 스트림을 drop한 뒤에도 살아 있을 수 있다. 동시에 Native는 조회가 반환되면 실행 예약과 티켓을 정산한다. 작업 종료를 확인하기 전에 반환하면 물리 작업에 대한 비용과 수명 보장이 깨진다. [스트림 정산](../../../crates/quanta-index-semantic/src/native/ann_lance.rs#L765) · [Lance 조회 수명](../nov-23-vendor-retirement/10-execution-work-breakdown.md#lance) · scheduler I/O (당시 소스: `git show 82769f94a3beac20a504a98e5ed2146d018907ef:vendor/lance-io-7.0.0/src/scheduler.rs`, 432행) · [실행 예약](../../../crates/quanta-index-searchd-runtime/src/native.rs#L447) · [티켓 정산](../../../crates/quanta-index-kernel/src/update.rs#L779)

요청별 중단과 종료 대기는 현행 Native read/write의 공용 정산 경계에 연결됐다. multipart는 part 종료와 abort를 기다리고, complete 실패 뒤 원 오류를 보존한다. 기존 flat·IVF·seal 본문과 새 multipart exact의 실행 범위는 [07 증거 원장](../dec-8-index-closeout/EVIDENCE.md#semantic-exacts)에 있다. [Native 정산](../../../crates/quanta-index-semantic/src/native/ann_lance.rs#L694) · [multipart 정산](../../../vendor/lance/lance-io/src/object_writer.rs#L328)

**실제 private store 읽기 · VERIFIED.** 수정 전 Nextest `06e50b52-61bf-4e3e-a04b-52185ebd3933`는 flat·trained IVF 모두 첫 객체 읽기가 멈추면 원 요청 취소 후에도 읽기 gate 해제까지 반환하지 않았다. 0/2, exit 100. 선택 리전의 private 읽기에 원 요청 중단을 연결했다. 후보 처리의 첫 오류도 private 읽기에 중단을 알리며, 이미 시작한 Lance 스트림을 정산하고 활성 읽기가 끝난 뒤 반환한다. 이 경계의 물리 작업은 private `get_opts`·`get_ranges`다. 독립 vendor CPU 작업이나 영구 pending vendor 스트림의 중단은 미검증이다. [생산 연결](../../../crates/quanta-index-semantic/src/native/embedding/ann_query.rs#L902) · [private I/O 중단 경계](../../../crates/quanta-index-semantic/src/native/ann_store/read_scope.rs#L19)

**분리 회귀 · VERIFIED.** 수정 후 `./scripts/cargow --lane test-workspace-lane nextest run --locked --offline -p quanta-index-semantic --lib`의 좁은 선택에서 Nextest `4a75ac45-44ed-4a11-9764-ac6e56a3389d`, 19/19·exit 0. 실제 Lance flat 취소, IVF 취소, flat 기한 만료, 첫 후보 오류 보존은 각각 독립 선택자다. pending tail 신호, 이미 시작한 블로킹 배치의 정산, 중단 신호와 읽기 등록의 경쟁, 기존 routing·refill·cache도 검사했다. [실제 Lance 선택자](../../../crates/quanta-index-semantic/src/native/ann_lance/physical_query_tests.rs#L250)

**소규모 데몬에서 찾은 별도 조회 경계 · VERIFIED.** `product_daemon_owns_openai_semantic_materialization_query_scope_and_reopen`는 Nextest `5567a76f-ae08-4a6f-b8a6-f8cd70fffb4a`, 0/1·exit 100으로 `allocation scope has ended`를 반환했다. 티켓 검증은 Catalog에서 임시 메모리를 예약한다. scoped 조회와 Fast/Deep의 다음 단계는 새 control grant를 얻고도 세션에 끝난 grant의 메모리 scope를 남기고 있었다. 같은 티켓과 작업 예산을 유지하고, 단계 준비·티켓 갱신 시 현재 control grant의 메모리 scope를 바인딩한다. 수정 후 Nextest `b06f7d4e-b6cf-4b5f-b2b0-07e9fcca093e`, 5/5·exit 0에서 같은 데몬 본문, Fast/Deep과 기존 view, optional Deep 거절·fallback, 취소 후 pin 반환을 확인했다. [Catalog 티켓 검증](../../../crates/quanta-index-catalog/src/native/authority/lifetime.rs#L1045) · [Control 예약](../../../crates/quanta-index-searchd-runtime/src/native_semantic_scope.rs#L27) · [데몬 회귀](../../../crates/quanta-index-searchd-runtime/tests/native_product_process.rs#L1680)

**정식 4K는 기존 단일 큐를 사용한다.** 이미 대기 중인 controller의 단계와 캡처를 확인한다. 수정된 입력이 어떤 본문에 실제로 포함됐는지 소스·resolver로 판정하고, 영향을 받은 본문만 같은 큐에서 재검증한다. 제품이 검색 전에 멈추면 위의 [첫 실패 경계](#가장-먼저-실패한-경계로-분기)로 RCA를 진행한다. 두 본문의 조건과 입력 결합은 [고정한 실행과 판정](#고정한-실행과-판정)을 적용한다.

### 4K 전 집중 회귀

| 명령 | 빠르게 잡는 결함 |
| --- | --- |
| `just rust-test-native-ann-read` | 외부 atomic 취소, flat·IVF의 물리 읽기·기한·첫 오류, 활성 읽기가 둘일 때 마지막 종료까지 대기, 작은 seal·routing·refill·캐시 회귀 |
| `just rust-test-native-ann-runtime` | in-process 서비스에서 provider 포화 중 빈 scoped Semantic, provider `Busy`에서 기본 및 별도 lexical scope를 쓰는 빈 Auto Deep, 새 control 예약, 검색 pin·예약 반환 |
| `just rust-test-native-ann-daemon-smoke` | 로컬 embedding stub을 쓰는 소규모 적재·검색·재시작과 SDK 배선. 완료 판정, 선택 경로·오버레이 오류 거절, 재시작 시 Lance 인덱스 검증과 불필요한 재임베딩 방지를 작은 개별 테스트로 확인 |

아래 적대 입력을 추가하기 전 세 명령은 **VERIFIED**였다. 읽기 22/22·32.068초(Nextest `a3bff62d-a02d-46f6-a730-e319a50b167c`), in-process 5/5·12.937초(`92c212d8-21af-4b29-8a1a-526080189bb1`), 데몬·단계 판정 9/9·12.137초(`6f0cc002-e613-49d9-b573-fb969f77ea01`)로 각각 exit 0이었다. 시간은 각 Nextest의 본문 실행 구간이다.

공유 Rust 실행 잠금에서 각 명령은 독립 Nextest 프로세스 하나를 연다. 읽기와 요청 처리 경계부터 실행하고, 실제 데몬 배선·재시작은 별도 smoke로 확인한다. 봉인 리전의 필터 품질을 데몬에서 확인할 때는 기존 192-owner 선택자 `ann_quality::filtered_quality::product_native_ann_selected_lexical_scopes_match_independent_filtered_gold`가 있다. 정식 ANN4K·제품 4K의 실행기, admission, 본문·입력 일치 판정은 위 수용 기준을 적용한다.

### 집중 회귀의 적대 입력

- **읽기와 취소.** 읽기 준비·중단·관측 순서 6개를 고정해 이미 관측한 성공과 중단 후 후보 거절을 검증한다. 별도 Lance 세션 두 개가 같은 논리 URI를 사용해도, 한 세션의 읽기가 멈췄다가 취소되면 다른 세션은 자신에게만 있는 벡터를 반환한다.
- **누적 후보 상한.** 1~64개와 1,023/1,024개 한도에서 276,509개의 행 수·첫 prefix 조합을 독립 열거한다. 반복 조회는 물리 요청한 행마다 한도를 소비한다. 남은 한도로 더 큰 prefix를 만들 수 없으면 추가 조회를 거부한다. 되풀이된 후보의 input stamp가 바뀌는 경우도 검사한다. 실제 `next_prefix`와 열거 회귀를 임시 크레이트로 추출해 1/1·0.26초를 확인했다. 남은 예산을 무시한 변조와 같은 prefix를 허용한 변조는 각각 0/1로 실패했다.
- **종료 뒤 복구.** Fast와 Deep을 전달한 뒤 terminal observer가 오류를 내면 원 오류, 검색 pin과 실행 예약의 반환, 같은 서비스의 다음 Deep 성공을 확인한다.
- **제품 판정 위조 응답.** Deep 커버리지가 다른 인스턴스를 가리키거나 검색 루트가 빠진 페이지를 거부한다. 일반 ANN·exact path·lexical scope·overlay·봉인 리전의 완전 커버리지 판정에 같은 검사를 쓴다. 오버레이 Fast의 `exhaustive=false` 페이지도 거부한다. 실제 봉인과 재시작을 한 단계 더 검사하는 작은 본문은 기존 64-owner 선택자 `ann_regions::product_daemon_seals_managed_ann_region_and_reopens_selected_view`다.

공유 체크아웃에서는 동시 RepoMap 프로토콜 편집 중 `NativeIndexRequest`·`NativeIndexResponse`와 직렬화 선언이 어긋나 세 명령이 본문 실행 전에 실패했다. `70d17e3cb`에 현재 ANN·관련 런타임 및 테스트 소스를 반영한 임시 입력에서 같은 세 명령과 공유 build admission으로 검증했다. 세 명령 모두 **VERIFIED**, 44/44·exit 0이다.

| 명령 | 본문 | Nextest run ID |
| --- | --- | --- |
| `just rust-test-native-ann-read` | 27/27, 7.769초 | `3cde3725-5a4d-4ae3-9930-545d55674103` |
| `just rust-test-native-ann-runtime` | 6/6, 9.322초 | `c77c3902-67e8-41db-8b84-2b2816c3d602` |
| `just rust-test-native-ann-daemon-smoke` | 11/11, 10.000초 | `b3be265c-3769-465c-882b-82244a9a1947` |

같은 격리 입력에서 기존 64-owner 데몬 선택자는 **VERIFIED**, Nextest `3552063e-9aeb-49cc-bb18-4b12457f9a92`, 1/1·exit 0, 본문 17.647초였다. 실제 봉인 리전과 프로세스 재시작 뒤 선택 view를 새 커버리지 검사로 확인했다. 정식 4K 두 본문은 기존 실행기의 host admission 대기 중이다.

### 초기 게시와 owner 게시의 집중 회귀

`SourceAdvance`는 source manifest와 기준 view를 검증하고 새 `SourceCut`을 만든다. Kernel의 `build_members`에서 `CoreRequired` Text는 같은 요청 예산으로 postings·path·term dictionary를 준비한다. `AsyncCoverage` Semantic은 필요한 owner별 coverage와 work intent를 만든다. 첫 Catalog commit은 source, 필수 Text member, Semantic pending coverage·work를 함께 게시한다. [분기](../../../crates/quanta-index-kernel/src/update.rs#L3129) · [work 생성](../../../crates/quanta-index-kernel/src/update.rs#L3484) · [첫 게시](../../../crates/quanta-index-kernel/src/update.rs#L2864)

첫 게시 이후 Pump가 workspace·epoch마다 ready owner 한 건을 가져온다. Kernel `Materialize`는 현재 claim과 입력을 검증하고, 준비된 artifact가 없을 때 owner adapter를 호출한다. 이어 owner·missing map을 편집하고 Semantic searchable delta와 필요 시 Lance seal/carry를 만들며, coverage 객체를 설치한다. Catalog는 새 view, `Completed(ViewRef)`, assignment 해제를 같은 트랜잭션에서 게시한다. 이 전이는 source와 필수 Text member를 재사용한다. 읽기에서 lexical scope가 필요한 요청은 같은 view에서 Text eligibility를 먼저 얻어 Semantic 후보에 넘긴다. [Pump](../../../crates/quanta-index-searchd-runtime/src/native_pump.rs#L961) · [owner 준비](../../../crates/quanta-index-kernel/src/update.rs#L4172) · [coverage 저장](../../../crates/quanta-index-kernel/src/update.rs#L4434) · [완료 게시](../../../crates/quanta-index-catalog/src/native/authority.rs#L4847) · [조회 결합](../../../crates/quanta-index-searchd-runtime/src/native_semantic_scope.rs#L79)

| 우선순위 | 집중 회귀 | 기존 검증 재사용과 판정 |
| --- | --- | --- |
| 1. Semantic owner 게시 | 미완료 owner 1·64·512개에서 실제 LanceDB adapter와 결정적 provider로 한 건만 처리한다. 선택 owner 완료, 다른 owner Pending, old view, 원 영수증 재생, provider 1회를 확인한다. 실제 managed `ObjectMapBatchPort` 경로를 사용한다. | 초기 owner·missing 루트가 같고 고정 길이 owner 키를 담은 루트의 직접 자식이 16개 이하인지 확인한다. 98·130개 별도 입력에서 Source 루트의 직접 자식 3개와 Coverage 루트의 미변경 분기 2개를 확인한다. 큰 분기의 직접 자식 16개 아래 owner만 늘렸을 때 Coverage 저장 논리 읽기가 같아야 한다. 초기 게시와 사후 판독은 materialization 계수 밖이다. [Kernel 회귀](../../../crates/quanta-index-kernel/tests/native_query_session_real/ann_regions.rs) |
| 2. Lexical 초기 SourceAdvance | 63/64/65 및 255/256/257 owner를 각각 단일 cold 요청으로 제출한다. `row-{seed}` 본문·ASCII owner 사전순, `src/{seed:04}.rs` 경로와 100만 읽기·30초 요청 예산을 적용한다. | 제품 기본 256-root cold 배치의 occurrence 설치 횟수, 전체 source map·경로·원본·posting을 독립 corpus에서 대조한다. 공통 `row`는 위치 0, 경계의 개별 숫자 토큰은 해당 owner와 위치 1을 요구한다. [Lexical 회귀](../../../crates/quanta-index-kernel/tests/native_lifecycle/lexical_cold_source_advance.rs) |
| 3. Semantic seal/carry | 기존 64행 리전과 63행 delta에 64번째 owner를 넣어 64+64 carry를 실제 LanceDB로 실행한다. 네 번째 owner가 255→256행을 만드는 별도 입력은 행 기준 seal을 검사한다. | 이전 artifact 샘플의 물리 읽기 1회, 이전·새 directory 도달성, 결과 행 수·fileset 및 메모리 반환을 확인한다. 128행은 flat, 256행은 trained index의 256행 커버리지를 확인한다. [Lance 회귀](../../../crates/quanta-index-semantic/src/native/embedding/tests/ann_product_tests/maintenance.rs#L1209) |

Pump 제어·재시작에는 기존 `completed_owned_run_wakes_same_scope_backlog_before_long_poll`과 `native_owned_assignment_survives_reopen_and_completes_original_receipt`를 재사용한다. artifact 저장 전 실패, 저장 후 같은 입력 재시도, 입력 교체·삭제로 인한 stale claim, commit 후 ACK 유실은 기대값이 다르다. 저장 후에는 같은 작업의 준비본을 재사용하고, stale claim은 게시를 거부하며, ACK 유실은 원 영수증을 반환해야 한다. 실패 지점별 기존 본문을 먼저 골라 중복을 피한다. [staging 이후 재생](../../../crates/quanta-index-kernel/tests/native_lifecycle/searchable_preparation.rs#L489) · [claim과 재생](../../../crates/quanta-index-kernel/tests/native_lifecycle.rs#L5297)

`just rust-test-native-owner-local`은 Catalog due 인덱스, Lexical 초기 게시, Semantic 단일 owner 게시, 두 Lance 쓰기 회귀, readiness 회귀 두 개를 선택한다. 데몬 부팅과 실제 4K corpus 없이 실행하는 범위다. 초기 Text 게시와 readiness 회귀는 기존 lexical·smoke 명령에도 등록했다. 후기 worker 비용 귀속에는 같은 owner에서 due/ready·queue·grant·worker·게시·정산을 연결한다. 상태 조회 누적 시간은 worker 시간과 겹치고 실패 뒤 조회는 비원자적이다. 실제 4K의 30초·1,200초 한도와 두 번의 재시작은 같은 4K 수용 본문으로 확인한다.

`just rust-test-authority`, Rust 포맷 검사, `git diff --check`를 통과했다. `just --dry-run rust-test-native-owner-local`은 본문 7개를 각각 한 번씩 선택한다. 입장 대기로 끝난 초기 시도 이후 실제 통합 빌드에서 RepoMap wire fixture의 테스트 전용 선언과 `searchctl` 파서 import 경계가 각각 컴파일을 막았다. fixture 의존성을 테스트로 옮기고 운영 CLI 파서 import를 복원했다. SDK의 기존 순환 의존 그룹에서 제거된 `repomap` 정점과 연결 3개를 확인하고 기준표를 정정한 뒤 `just rust-module-cycles`를 통과했다.

두 빌드 차단을 고친 입력은 `searchd-runtime`의 복구 코드에서 `authenticate` 호출 인자와 `LanguageCode` 접근이 어긋나 통합 컴파일이 중단됐다. Runtime readiness 두 본문은 동일한 테스트 소스를 가진 기존 고정 입력에서 실행했다. 추가로 선택한 RepoMap 호환성 두 본문은 `quanta-index-contract --lib`의 폐기 wire fixture와 IPC 테스트가 컴파일되지 않아 **NOT_RUN**이다. Catalog·Kernel·Semantic 다섯 본문을 독립 선택하고, Semantic 두 회귀의 `Copy` 값 해제 호출을 제거해 `dropping_copy_types` 오류를 고쳤다.

Nextest `ecba0ae0-130a-4060-9dd3-63aea2a9d2c1`에서 Catalog due 조회와 Lance 쓰기·봉인 3개는 **VERIFIED**였다. Kernel 2개가 실패해 전체 명령은 3/5·exit 100이었다. Lexical의 단일 맵 호출은 `paths.finish`의 정상 path posting 루트 게시였다. `src/NNNN.rs`의 토큰 3개와 두 case surface로 owner당 edit 6개를 요구하도록 판정을 수정했다. 재실행 `d98bab5c-c655-4478-b516-a21d09cd63e4`에서 Lexical 6개 입력 경계는 **VERIFIED**, 본문 6.798초였다. 257건에서 논리 읽기 66,861회 및 occurrence 설치 2회를 확인했다.

같은 재실행에서 materialization은 1·64·512개 Pending을 두고 한 owner를 각각 게시했다. 전체 논리 읽기 614·2,155·3,226회 중 `NativeCoverageSave`가 430·1,970·3,034회였고, `SemanticPrepare`는 6·7·7회였다. 최초 `<512` 전체 읽기 판정은 owner 하나일 때의 고정 비용부터 초과했다. 별개로 `NativeCoverageSave`에서도 64→512 증가분이 1,064회로 추가 owner 448개를 넘었다. 초기 공용 루트의 nested packing으로 여러 하위 owner edge가 한 물리 노드에 들어가고, 첫 scalar COW가 새 owner·missing 루트를 설치하면서 그 외부 자식을 다시 인증한다. 초기 공용 루트는 유지하고 이 경로에서 sibling radix 서브트리를 물리 참조로 남기도록 했다. [cold 루트 준비](../../../crates/quanta-index-kernel/src/update.rs) · [managed 자식 인증](../../../crates/quanta-index-catalog/src/native/authority/managed_install.rs)

같은 입력에서 레이아웃 수정 후 전체 논리 읽기는 614·1,261·1,936회, Coverage 저장은 430·1,070·1,744회였다. 512건 cold SourceAdvance 자체는 논리 읽기 64,700회를 기록했다. 64→512 증분 단정은 1차 radix fan-out이 5→16으로 달라지는 비용까지 포함해 실패했다. 33·65개 입력은 초기 분기 폭이 같았지만 선택 owner 삭제 후 단일 자식 압축으로 새 missing 루트가 바깥 sibling의 자식들을 직접 가리켰다. 고정 분기를 추가한 34·66개에서도 Coverage 저장 읽기가 618·682회로 달랐다. Coverage는 기존 Source owner 루트도 직접 참조한다. 이 루트의 edge 수가 32개 늘어 reserve·confirm이 두 번 인증하는 비용과 64회 증가가 일치한다. 최종 98·130개는 큰 Source 분기를 물리 노드 뒤로 보내 Source 루트의 직접 edge 수까지 고정한다. [Coverage의 Source 링크](../../../crates/quanta-index-kernel/src/binding_metadata.rs#L44)

최종 owner 게시 회귀는 **VERIFIED**, Nextest `adb6626f-b2c0-4c64-900c-8502fb2cc87d`, 1/1·exit 0, 25.875초였다. 98·130개 입력에서 양쪽 Source 루트의 직접 자식은 3개였고, 각 새 missing 루트에서 해당 이전 루트의 두 미변경 분기 참조를 확인했다. 두 입력의 전체 materialization과 Coverage 저장 논리 읽기는 각각 740회와 556회로 같았다. 이로써 두 고정 입력에 걸쳐 owner-local 7개를 모두 실행해 통과했다. 신규 ANN4K·제품 4K와 전체 후보의 통합 실행은 **NOT_RUN**이다.

고정 입력과 현재 워크트리에서 레이아웃 변경과 회귀 소스를 대조했다. 현재 `update.rs`의 후속 `ready_work_filtered_v2` 및 새 CBOR·Unicode 의존성은 이 실행 범위 밖이다.

기존 packed 루트 호환은 `nested_mode_reduces_physical_nodes_and_preserves_lookup_diff_and_reopen`에 기본 scalar COW 분기를 추가해 검사했다. 같은 고정 키 삭제 후 이전·새 루트의 lookup, 정확히 한 변경을 반환하는 diff, 전체 scan, 재오픈 양쪽 결과가 **VERIFIED**였다. Nextest `1060d6fd-ab17-46ab-8950-1e67e26897a8`, 1/1·exit 0, 0.250초. [저장소 회귀](../../../crates/quanta-index-storage/src/map/tests/packed_subtrees.rs#L625)

Catalog의 `ready_work_lanes_use_ordered_bounded_indexes`에 실제 `OWNED_DUE_QUERY`를 추가했다. 기존 open/expired 조회와 함께 due 인덱스 선택 및 임시 정렬 미사용을 확인한다. 기존 빌드의 vendored SQLite 3.53.2 archive에 연결한 인메모리 검증에서 pending 4,096건, 또는 pending 512건·parked 4,096건과 due 1/64건 모두 `ANALYZE` 전후 기대한 첫 행·범위 탐색·PK 조인을 확인했다. 런타임 잠금·I/O 시간은 별도 측정 항목이다. [due 조회](../../../crates/quanta-index-catalog/src/native/authority/owned_work.rs#L59) · [쿼리 계획 테스트](../../../crates/quanta-index-catalog/src/native/authority.rs#L6452)

제품 readiness는 `Complete`에서 source owner root뿐 아니라 선택한 Catalog view·Semantic spec으로 계산한 schema·policy·source context를 대조한다. 소스가 비어 있지 않은 이 fixture에서는 covered owner map과 searchable root도 있어야 한다. SDK의 view·instance 확인 이후에도 가능한 빈 map과 stale input binding을 `readiness_probe_rejects_malformed_complete_coverage`에 넣었다. 처음 단독 시도는 공유 build admission을 720초 기다린 뒤 exit 124로 끝났다. 현재 테스트 두 파일을 바이트 단위로 대조한 기존 고정 입력에서 readiness 두 본문은 **VERIFIED**, Nextest `326feaaf-f067-4181-92be-7dd3bee99c76`, 2/2·exit 0, 0.098초였다. [도달 판정](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality.rs#L814)

Observer의 완료 관측 시간도 worker 완료 시간과 분리한다. 완료 4,096개가 이미 준비돼도 비어 있는 cursor에서 시작하면 최대 64개씩 읽고 성공 페이지 사이에 500ms를 쉬므로 RPC 시간을 제외한 대기 설정만 31.5초다. 새 가상 시간 회귀는 역순 영수증의 31초 기한·32초 기한과 1,200초 동안 계속 Pending인 상태를 각각 검증한다. 이미 실패한 실행은 별도 스냅샷에서 Pending 603개를 관측했다. [가상 시간 회귀](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality/work_status.rs#L546) · [관측 결과](#기존-실행기-결과)

기존 128-owner prefix를 `native-ingest`와 `closed-workers`로 다시 판독했다. 닫힌 초기 게시에서 `BuildPrepare` 760,090 읽기, 그 안의 `LexicalBuild` 678,560 읽기, 그 안의 `NativeTextPostings` 289,962 읽기를 확인했다. 닫힌 worker 134개 중 133개가 정상 완료했다. 상위·하위 span의 작업량은 겹치며, 이 캡처의 범위는 [초기 prefix](01-attribution.md#prefix-실측-결과)다. 계측기의 중첩 작업량·wall time 회귀 2개는 통과했다.

## 종료 시 인계할 값

각 실행에 대해 run ID, full selector, 실제 본문 수·exit, 제품의 마지막 성공 phase, ANN 구간별 분자/분모를 기록한다. 원 실행기의 `source_before`, `resolution_before`, 실행 중 `source_drift`·`resolution_drift`를 사용해 두 실행의 공통 소스·의존성 일치를 별도로 판정한다. 변경 중 얻은 PASS도 실행 사실로 남기고, 공통 입력 불일치가 있으면 동일 후보 수용 여부를 별도로 적는다. 이전 통과 결과를 재사용할 때도 같은 비교를 적용하고, 변경의 영향을 받은 본문만 기존 큐에서 다시 실행한다.

Prefix 게시가 확인되고 ANN4K와 제품 4K가 모두 종료되면 `product_after_prefix.py`가 각 실행의 terminal과 공통 입력 대조를 `quality-pair.json`에 기록한다. 단독 `retry.py` 실행은 각 실행 기록을 남긴다. 최종 판정은 두 본문과 결합 결과를 [00의 종료 기준](00-final-audit.md)으로 대조한다.

원 실행 호스트에서 비교할 기록은 아래와 같다. 출력 원본은 캐시에 보존하고 두 본문의 최종 결과와 후속 작업을 기존 07.5에 한 번 반영한다. Root/F는 이 결과와 07.5에 별도로 명시된 reclaim·fallback 등 출하 증거를 결합한다.

| `~/Library/Caches/quanta-index/` 아래 위치 | 용도 |
| --- | --- |
| `ann4k-product-retry-qz01qq7p/PRODUCT4K.log` | 초기 SourceAdvance 거절, exit 100 |
| `ann4k-resume-20261117/ANN4K.log`, `ann4k-lancedb-e1a28m08/ANN4K.log` | 이전 ANN 통과와 후속 LanceDB 품질 실패 비교 |
| `ann4k-owner-budget-repair-uls30q9w/{ANN4K,PRODUCT4K}/state.json` | 수정 후보의 terminal과 공통 입력 대조. 결합 결과는 같은 경로의 `quality-pair.json`에 있다 |

## 기존 실행기 결과

- **ANN4K · VERIFIED.** `2a4843ca-a052-44e2-b98e-12d96e2073b3`에서 1 PASS·exit 0. 비어 있지 않은 필터 6개가 각각 파일 640/640·raw 10/10을 기록했다. 빈 필터는 0건이다.
- **제품 4K · FAILED.** `492227b4-a0d2-4863-9433-e69d6d85a674`에서 1 FAIL·exit 100. 초기 4,096개 소스는 18.258초에 게시됐다. 이후 materialization의 1,200초 공통 watchdog이 만료됐다. 진행 폴링은 완료 3,077건을 관측했고, 실패 직후의 비원자적 공개 상태 조회에서는 완료 3,490건, 대기 603건, claim 3건이었다. Provider는 고유 행 3,520개와 질의 0개를 기록했다. 초기 검색과 후속 증분·overlay·두 번의 재시작 검증은 이 본문에서 실행되지 않았다.
- **공통 입력.** 원 비교 함수로 시작 시점 공통 소스 1,071개와 resolver 입력 67개를 대조했으며 차이가 없었다. 제품 종료 기록에는 소스 경로 drift 204개와 resolver 경로 drift 2개가 있다. 결합 상태는 `quality_incomplete`다.

제품 fixture의 `batch_limit`과 `max_in_flight`는 각각 1이다. 후기 공개 영수증의 관측 처리율은 초당 약 3.4–4.6건이었다. 603건은 실제 대기 상태였고, 관찰 폴링과 임베딩 중복만으로는 지연을 설명할 근거가 없다. 첫 128건 trace에서는 CoverageSave와 그 안의 Catalog 잠금이 다음 계측 지점을 좁혀 준다. 후기 원인을 확정하려면 같은 owner 처리에서 대기·provider·객체 설치·Catalog 게시를 대조해야 한다. [직렬 fixture](../../../crates/quanta-index-searchd-runtime/tests/native_product_process.rs#L1346) · [초기 worker 관측](01-attribution.md#prefix-실측-결과)

## Materialization 코드 RCA

- 이전 `ann4k-resume-20261117/PRODUCT4K.log:69–80`은 초기 owner 전체를 814.467초에 확인한 뒤 overlay에서 실패했다. 최근 실행의 초기 owner 대기 기한은 1,169.397초였으므로 평균 초당 3.50건 이상을 처리해야 했다. 두 실행의 `WorkStatus` 호출 수는 6,719회와 6,731회로 비슷했고 RPC 누적 wall time은 43.921초와 111.970초였다. 기록된 두 revision 모두 같은 Worker 중복 조회와 단일 in-flight 설정을 포함한다. 소스와 실행 조건을 통제한 비교 실험은 없었다.
- 초기 prefix의 정상 종료 worker 133개를 재집계했다. 관측된 wall time 중앙값은 `CoverageSave` 63.732ms, `BuildPrepare` 25.872ms, `Publish` 13.118ms, `SemanticPrepare` 3.930ms였다. 관측된 compaction 두 번은 약 102ms와 296ms였다. 전체 후기 처리율과 단계별 비중을 추정하기에는 캡처 범위가 부족하다. [초기 캡처 범위](01-attribution.md#prefix-실측-결과)
- Worker의 별도 `status()` 조회를 제거했다. Catalog는 이미 동일 트랜잭션에서 operation 상태, 보관된 원본 요청, live claim을 검증한다. Kernel은 이 결과로 신규 실행·Pending 복구·terminal 반환을 결정한다. 합쳐진 검증은 원 요청의 deadline으로 Catalog 연결을 얻고, 검증 후에도 같은 deadline을 확인한다. 정상 dispatch당 독립 Catalog 잠금·조회 한 번이 사라진다. [Worker](../../../crates/quanta-index-searchd-runtime/src/native_worker.rs#L1040) · [Kernel](../../../crates/quanta-index-kernel/src/update.rs#L2234) · [Catalog](../../../crates/quanta-index-catalog/src/native/authority/owned_work.rs#L827)
- 정상 Materialize의 Catalog commit은 view 게시, work 완료, active assignment 해제를 같은 트랜잭션에서 수행한다. Pump 정산은 재조회로 반환된 게시 영수증과 Claimed 상태의 불일치를 검출한다. 일반 `Published` 반환만으로 이 검사를 건너뛰려면 정확한 publication commit의 완료 증거를 전달하는 계약이 필요하다. [원자 게시](../../../crates/quanta-index-catalog/src/native/authority.rs#L4617) · [정산 검사](../../../crates/quanta-index-catalog/src/native/authority/owned_work.rs#L740)
- 4,096개 단일 벡터 owner가 교체 없이 완료되는 경우 64-owner delta 봉인은 64회이며, 512행까지의 binary carry를 포함하면 LanceDB에 누적 10,240행을 다시 쓴다. 일반 게시마다 한 리전의 생존 검증도 수행한다. 지배 비용을 판정하려면 후반 worker에서 `BuildPrepare`, `SemanticPrepare`의 compaction·seal, `CoverageSave`, Catalog publish 및 lock wait를 서로 겹치지 않는 경계로 비교한다. [봉인 경계](../../../crates/quanta-index-semantic/src/native/embedding/ann_materialization.rs#L196) · [binary carry](../../../crates/quanta-index-semantic/src/native/embedding/ann_directory/consolidation.rs#L650) · [생존 검증](../../../crates/quanta-index-semantic/src/native/embedding/ann_directory/maintenance.rs#L411)

수정 범위의 `git diff --check`, `just rust-module-cycles`, `just rust-module-discipline`, `just rust-hexagonal`은 통과했다. `just rust-cargo-modules`는 현재 체크아웃의 Contract, Core, Kernel 기존 선언과 baseline 차이로 실패했다. Catalog 집중 검증은 `./scripts/cargow --lane test-workspace-lane nextest run`에서 `build-test.lock`을 600초 기다린 뒤 exit 124로 종료됐다. 이 대기는 해당 실행의 이력이다. 이후 실제 Catalog·Kernel·Runtime 집중 회귀는 아래에 기록했다. 수정 후 제품 4K는 `NOT_RUN`이다.

## Materialization 구조 감사와 수정 순서

2026-11-23 KST, Q `0e450adc7` 작업 트리를 대조했다. 마지막 제품 실행은 ingress와 SourceAdvance 뒤 **1,169.397초**가 남았다. 초기 owner 4,096개만 완료하는 하한은 **3.50개/초**, 직렬 슬롯 기준 건당 **285.5ms**다. 검색·오버레이·두 번의 재시작도 이 기한을 공유한다. 723초까지 완료가 관측된 owner는 1,318개였다. 그 시점부터는 **6.22개/초**가 필요했고, 723–1,146초의 관측률은 **4.00개/초**였다. 만료 뒤 별도 스냅샷에도 603개가 Pending이었다. `WorkStatus` RPC 누적 111.970초와 폴링 대기 1,057.325초는 daemon 작업과 겹친다. 앞선 후보는 materialization을 814.467초에 끝냈고 입력이 달랐다. 이 차이로 특정 단계의 회귀를 판정할 수 없다. [마지막 실패](/Users/songmin/Library/Caches/quanta-index/ann4k-owner-budget-repair-uls30q9w/PRODUCT4K/PRODUCT4K.log) · [이전 실행](/Users/songmin/Library/Caches/quanta-index/ann4k-resume-20261117/PRODUCT4K.log)

현재 **ready → claim/grant → artifact 준비·저장 → 최신 head 기반 coverage·ANN 준비 → view CAS → quiescence·정산**이 같은 scope 슬롯을 차지한다. Pump는 scope당 ready owner를 한 개씩 가져오고 Worker도 동일 workspace·epoch를 독점한다. 원 fixture는 `batch_limit=1`, `max_in_flight=1`, CPU 5다. 자원 검사에서 Control 두 몫, Interactive·Core·Enrichment 각 한 몫을 보호한다. 원 프로필을 개선하는 첫 패치는 지배하는 단일 슬롯 비용을 줄인다. 준비 병렬화는 별도 자원 계약과 프로필의 과제다. [fixture](../../../crates/quanta-index-searchd-runtime/tests/native_product_process.rs#L1334) · [자원 보호](../../../crates/quanta-index-searchd-runtime/src/native_resources.rs#L139) · [Pump](../../../crates/quanta-index-searchd-runtime/src/native_pump.rs#L934) · [Worker](../../../crates/quanta-index-searchd-runtime/src/native_worker.rs#L1214)

초기 prefix에서 정상 종료한 worker 133개의 비중첩 합계는 `CoverageSave` **9.616초**, `BuildPrepare` **3.384초**, `SemanticPrepare` **1.252초**였다. Coverage 저장 아래 Catalog 락 보유 **6.710초**, 락 대기 **0.298ms**였고, 전체 worker의 별도 하위 분할에서 WAL sync가 **8.287초**였다. WAL sync와 Coverage 저장은 겹친다. backfill marker는 WAL sync 이후부터 main DB sync 이전까지의 관측 구간이다. 저장과 동기화는 후기에서 먼저 확인할 후보이며, 이 prefix에는 누락 이벤트 17,858개가 있다. [prefix 범위](01-attribution.md#prefix-실측-결과) · [시간 분할](../../../tools/benchmark/retrieval/causal_cost_worker_scopes.py#L71)

### Materialization 계측 · 성공 owner의 전 구간을 연결

1. 기존 Record의 queue는 실제 채널 전달부터 센다. 그 이후의 grant, worker 결과 전달, quiescence와 Catalog 정산은 같은 worker에 연결할 수 있다. 공개 완료 영수증은 선택된 view에서 따로 대조한다. [제어 단계](../../../crates/quanta-index-searchd-runtime/src/native_work_diagnostic.rs#L832) · [Pump 정산](../../../crates/quanta-index-searchd-runtime/src/native_pump.rs#L1395)
2. ready 공백의 귀속이 필요하면 Pump의 ready 발견·예약·assignment와 실제 enqueue를 연결한다. 동일 operation의 재시도를 grant별로 분리하고 predecessor와 결과 `ViewRef`는 실제 Catalog 게시 경계에서 얻는다. 필요한 경우 Core typed trace·recorder·스키마·판독기를 함께 변경하고 누락·잘림, 기존 캡처 읽기와 Record On/Off 결과·예산 동등성을 확인한다. [Pump 준비](../../../crates/quanta-index-searchd-runtime/src/native_pump.rs#L1163) · [trace 스키마](../../../tools/benchmark/retrieval/causal_timeline.schema.json)
3. 원 실행기·selector·quiet-host admission을 사용한다. PID·공용 잠금·terminal을 대조해 미접수일 때 한 건만 접수한다. host 검사에 기록되는 free bytes와 별도로 Record 출력 및 실제 테스트 temp·state 볼륨에 캡처 상한과 실행 공간이 있는지 확인한다. 공간이 부족하면 본문 접수 전 **BLOCKED**로 기록한다. 최초 daemon의 `ann-initial.qtrace`로 같은 클록의 SourceAdvance와 실제로 도달한 materialization 구간을 판독한다. drop·truncation 때문에 귀속할 수 없는 구간은 미확정으로 남긴다. [host 공간 기록](../../../tools/ci/timing/check_host_contention.py#L90) · [Record 판독](01-attribution.md#후기-실행의-판독-기준) · [제품 trace 위치](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality.rs#L1958)
4. 구간별 ready backlog·완료율·재시도 수와 queue·provider·reserve/install/confirm·WAL sync/backfill·ANN seal·CAS·정산의 비중첩 시간을 기록한다. 제거 가능한 시간이 처리량 부족을 얼마나 설명하는지 산정하고 첫 수정 경계를 고른다. 초기 prefix만 확보되면 후보 순위까지만 판정한다. 성능 수용은 tracing Off 원 제품 본문에서 확인한다.

### 측정으로 고를 단일 슬롯 수정

| 관측 결과 | 수정 경계 | 회귀와 채택 조건 |
| --- | --- | --- |
| ready backlog와 슬롯 공백이 겹침 | Pump의 ready 조회, 예약·grant·wake와 정산을 분리해 지배하는 호출만 줄인다. 완료 재조회 생략은 Catalog가 해당 grant의 게시·park를 원자적으로 확정한 결과를 전달할 수 있을 때 검토한다. | due-retry 우선순위, worker quiescence, 취소, ACK 유실·재시작을 검증한다. 실제 ready→dispatch 지연이나 정산 비용이 내려가야 한다. [스캔 우선순위](../../../crates/quanta-index-catalog/src/native/authority/owned_work.rs#L419) · [정산](../../../crates/quanta-index-catalog/src/native/authority/owned_work.rs#L740) |
| CoverageSave·동기화가 지배 | 기존 `ObjectMapBatchPort`에서 per-owner COW 생성, reserve/install/confirm, Catalog publish 중 실제 반복 비용을 줄인다. 이미 묶는 객체와 새로 묶을 수 있는 트랜잭션을 구별한다. | 동일 coverage root·owner 영수증·내구성을 보존한다. reserve 뒤, 물리 설치 뒤, commit 직전·직후의 중단과 재시도를 검증한다. 지배하는 설치 bytes, commit 또는 sync 수가 줄어야 한다. [Coverage 저장](../../../crates/quanta-index-kernel/src/update.rs#L4415) |
| WAL backfill 또는 main sync가 지배 | 관리 checkpoint 후보를 검증한다. `WAL/FULL`을 유지하고, 실제 디스크·WAL 상한으로 쓰기 입장을 제어한다. 현재 reclaim은 WAL이 I/O 예산의 1/4보다 크면 `DeferredUnfunded`다. 관리 checkpoint는 현재 제품 fixture에 연결되어 있지 않다. | 긴 reader 때문에 reclaim이 밀려도 한도를 지키고 reader 종료 뒤 재개해야 한다. WAL sync 자체가 지배하면 checkpoint 분리로 줄일 수 있는 비용과 구별한다. [WAL 예산](../../../crates/quanta-index-catalog/src/connection.rs#L114) · [SQLite WAL](https://www.sqlite.org/wal.html) |
| provider·artifact 준비가 지배 | 원 단일 슬롯에서 검증한 artifact의 재사용, 중복 provider 호출·직렬화·저장을 측정해 해당 경계부터 수정한다. 여러 owner의 동시 준비는 별도 프로필에서 검증한다. | 같은 입력에서 provider 호출 수와 준비 시간 감소를 확인한다. stale prior·claim 만료, stage 뒤 종료와 재개를 재현한다. [Kernel 재사용](../../../crates/quanta-index-kernel/src/update.rs#L4152) |
| ANN seal·carry가 지배 | 아래의 검색 가능한 미인덱싱 범위를 먼저 보장하고 최적화를 별도 작업으로 옮긴다. | seal이 게시 임계 경로에서 빠지고, 미인덱싱 상태에서도 기존 ANN4K 필터·삭제·교체·old-view oracle을 만족해야 한다. |

### 목표 파이프라인 · 제한된 준비와 순서 게시

- **준비와 자원.** 기존 `prepared_work`·`stage_work`의 authority를 재사용한다. artifact는 owner·input·instance·recipe와 사용한 prior에 결속한다. grant의 기한·fence, 실제 메모리·provider·I/O 예약을 보존한다. 준비 큐는 수량·bytes·수명으로 제한하고 게시·회수에 자원을 남긴다. 현재 claim의 총 기한은 획득부터 흐르므로, 실행 자원보다 앞서 여러 claim을 잡으면 대기 중 만료된다. 별도 준비 프로필에서 실제 겹침, 자원 부족·lease 만료, SourceAdvance·재설정 경쟁과 stage 뒤 재시작을 검증한다. [claim 획득](../../../crates/quanta-index-catalog/src/native/authority/owned_work.rs#L519) · [staging](../../../crates/quanta-index-catalog/src/native/authority.rs#L4318)
- **게시와 영수증.** 같은 workspace·epoch의 게시자 한 곳이 최신 source/projection/profile과 claim을 재검사하고 coverage·ANN 변경을 만들어 CAS한다. 경쟁에서 artifact가 여전히 유효하면 재사용하고, head에 의존하는 변경은 다시 만든다. 새 view·operation terminal·`Completed(ViewRef)`·assignment park는 같은 원자 경계에 남는다. 물리 commit을 묶는 설계는 owner별 predecessor와 서로 다른 결과 view를 보존하고, 중간 view 선택·중단·ACK 재생을 검증한 뒤 채택한다. RocksDB의 분리된 write 단계와 group commit은 이 선택의 비교 기준이다. [Catalog CAS](../../../crates/quanta-index-catalog/src/native/authority.rs#L4573) · [완료 기록](../../../crates/quanta-index-catalog/src/native/authority.rs#L4859) · [제품 영수증 검사](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality/work_status.rs#L294) · [RocksDB Pipelined Write](https://github.com/meta/rocksdb/wiki/Pipelined-Write) · [RocksDB WAL Performance](https://github.com/facebook/rocksdb/wiki/WAL-Performance)

### 목표 파이프라인 · 검색 가능한 delta와 LanceDB 최적화

- **먼저 검색 가시성을 검증한다.** 현재 64-owner/256-row 봉인은 foreground에서 새 테이블을 만든다. 4,096개 단일 벡터 owner의 무교체 조건에서는 테이블 64개·누적 10,240행·index 생성 16회다. Lance 조회의 고정 8리전 상한을 제거했다. 작은 리전을 늘리면 검색 가시성은 원 요청의 owner·읽기·바이트 한도와 파일셋별 선결제 비용에 영향을 받는다. 선택된 `AnnDirectory`에 읽을 미인덱싱 범위를 명시하고, 전체 범위를 기존 index 후보와 함께 평가한다. selected owner/input 인증과 삭제·교체·필터·파일별 중복 제거를 같은 view에서 적용한다. tail의 1위, 9개 이상 리전, 오래된 리전 다수 삭제, 빈 필터, tail 포화를 독립 exact oracle로 검사한다. [봉인](../../../crates/quanta-index-semantic/src/native/embedding/ann_materialization.rs#L217) · [리전 순회·예산](../../../crates/quanta-index-semantic/src/native/embedding/ann_query.rs#L1179) · [Lance 인덱스 수명주기](https://lance.org/guide/indexing/) · [Qdrant Optimizer](https://qdrant.tech/documentation/ops-optimization/optimizer/)
- **최적화는 새 파일셋을 게시한다.** 퇴역 전 vendored LanceDB 0.30의 `OptimizeAction::Index`는 한 테이블을 처리한다. 현재 256행 이상 seal은 index 완전 커버를 확인한다. 별도 작업은 입력 directory를 pin하고 사설 staging에서 row digest·index coverage·파일셋을 검증한 뒤 예상 coverage를 CAS한다. 실패·충돌 결과와 기존 view 파일은 Catalog의 pin·회수 계약을 따른다. `OptimizeAction::All`의 자체 prune은 Catalog pin 정책과 충돌할 수 있다. tail·읽기·디스크 한도에서는 쓰기에 backpressure를 적용하고, 옵티마이저가 새 owner 게시에 의존하지 않고 진행하는지 검증한다. [seal 검증](../../../crates/quanta-index-semantic/src/vector_index.rs#L1157) · 당시 vendored optimize (`git show 82769f94a3beac20a504a98e5ed2146d018907ef:vendor/lancedb-0.30.0/src/table/optimize.rs`, 160–185행) · [현재 공급 기록](../nov-23-vendor-retirement/10-execution-work-breakdown.md#lance) · [리전 retirement](../../../crates/quanta-index-semantic/src/native/embedding/ann_directory/maintenance.rs#L411)

## 적용한 수정과 남은 수용 기준

- **Lance 조회 라우팅 수정.** 제품 Lance 경로는 선택 뷰의 리전 descriptor를 순서대로 검증하며 파일셋을 한 번에 하나만 연다. delta를 처리한 뒤 남은 owner 슬롯을 잔여 리전 수로 배분하고 미사용 슬롯을 넘긴다. 이미 등록한 owner의 여러 벡터는 후보 예산 안에서 계속 채점할 수 있다. owner 슬롯 부족으로 건너뛴 리전은 `capped`에 반영하며, 실행 중 취소·기한·스토리지·자원 오류는 기존 경로로 전파한다. 기존 `QueryCandidate` span에서 리전별 승인 work와 owner 슬롯 거절을 기록한다. [순회와 owner 배분](../../../crates/quanta-index-semantic/src/native/embedding/ann_query.rs#L1179)
- **라우팅 회귀와 실행 상태.** Semantic 테스트 바이너리 컴파일과 Nextest `b445ba51-294c-4aca-b633-cda47a85bc6a` 집중 회귀 **7/7 PASS·exit 0**. 훈련 Lance 9리전은 owner 한도 1,024와 192에서 각각 전역 1위와 Recall@10 10/10을 확인했다. 소형 반례의 여덟 슬롯 `capped`, 한 owner 슬롯에서 두 벡터 유지, refill 및 캐시 경계도 통과했다. `rustfmt --check`, `git diff --check`, `just rust-module-cycles`는 통과했다. 기존 admission이 외부 Rust 작업과 호스트 부하를 거절했고 후기 Record가 공용 잠금을 보유했다. 수정 전 동일 회귀, 정식 ANN4K, 제품 4K는 **NOT_RUN**이다. [9리전 회귀](../../../crates/quanta-index-semantic/src/native/embedding/tests/ann_product_tests/ann4k_tests.rs#L580) · [다중 벡터 회귀](../../../crates/quanta-index-semantic/src/native/embedding/tests/ann_product_tests/lance_cache.rs#L264)
- **선택 뷰와 delta 후속 회귀.** Nextest `ea97f6d4-b8b6-4de2-97cf-2293eb2fc321` **5/5 PASS·exit 0**. Lance와 Graph에서 owner 슬롯 두 개로 delta 1위와 봉인 리전 결과를 함께 반환했다. 기존 교체·삭제, overlay 슬롯, 렉시컬 범위, 잘못된 리전 페이지 연속 키도 검사했다. [delta 회귀](../../../crates/quanta-index-semantic/src/native/embedding/tests/ann_product_tests/maintenance.rs#L2432)
- **미사용 owner 슬롯 재배분.** 뒤 리전이 obsolete일 때 이전 조회는 owner 슬롯 두 개 중 한 개만 쓰고 결과 한 건을 반환했다. 독립 exact는 `[1, 2]`였고, 같은 Lance 선택자에서 Nextest `7bf40b1a-9153-4bb4-b954-42cc31fe9036` **0/1·exit 100**으로 확인했다. 첫 순회가 남긴 슬롯으로 quota에 걸린 리전에 한 차례 재조회하며, 첫 순회에서 청구한 prefix 수를 같은 리전의 후보 한도에서 차감한다. 전역 결과가 이미 K건이어도 재조회 후보가 순위를 개선할 수 있다. [재현 회귀](../../../crates/quanta-index-semantic/src/native/embedding/tests/ann_product_tests/maintenance.rs#L6534)
- **알려진 hydration 비용을 먼저 계산.** 선택한 파일셋의 manifest와 seal로 기존 선결제, chunk 검증 바이트, 첫 prefix의 비용을 계산하고 원 요청에서 이 비용을 감당할 수 있을 때 chunk를 읽는다. 비용을 감당할 수 없는 리전은 `capped`에 반영하며, 실행을 시작한 뒤의 취소·기한·스토리지 오류와 실제 자원 거부는 전파한다. 선결제 공식은 유지한다. 리전 수 증가에 따른 실제 I/O 및 p95/p99는 정식 ANN4K·제품 본문에서 확인한다. [manifest 입장 경계](../../../crates/quanta-index-semantic/src/native/ann_files.rs#L828) · [순회와 재조회](../../../crates/quanta-index-semantic/src/native/embedding/ann_query.rs#L1179)
- **후속 수정의 집중 검증.** Nextest `4d2104fe-a51a-4062-864b-671325475d87` **10/10 PASS·exit 0**. RED 회귀와 이미 찬 top-K 순위 교체, 5,000/10,000 읽기 조건의 계획된 `capped`, 기존 9리전·delta·다중 벡터 및 fileset 무결성·선결제를 확인했다. `just rust-module-cycles`, 포맷 검사, `git diff --check`도 통과했다. 정식 ANN4K와 제품 4K는 기존 잠금과 실행기로 한 슬롯에 직렬 접수했다. ANN4K가 host admission을 기다리고 있으며 정식 두 본문 모두 **NOT_RUN**이다. [새 ANN4K 슬롯](/Users/songmin/Library/Caches/quanta-index/ann4k-lance-owner-replay-rb41ojs0/ANN4K/state.json)
- **최종 정적·집중 감사.** 1-row Lance 리전 32개, `max_owners=100,000`, 4 MiB 요청 메모리에서 owner 테이블 선예약이 `ResourceLimited`로 끝나는 것을 Nextest `aab81fcc-c6dc-4a74-9ff6-23943c4a789f` **0/1·exit 100**으로 재현했다. 실제 owner가 들어올 때만 메모리를 확보하도록 변경했다. Lance open의 고정 읽기 비용을 포함하고, chunk 인증 후 private session을 열기 전에 남은 budget을 재검사한다. Nextest `60ef57ae-99a7-4bf4-bd46-9f3bbbe3e9f0` **12/12 PASS·exit 0**으로 32 owner 조회와 메모리 반환, chunk 이후 입장 경계의 `capped`, 기존 9리전·delta·overlay·refill·무결성 회귀를 확인했다. 기존 4K 슬롯을 이어서 사용한다. [owner 메모리](../../../crates/quanta-index-semantic/src/native/embedding/ann_query.rs#L327) · [세션 직전 입장 검사](../../../crates/quanta-index-semantic/src/native/embedding/ann_query.rs#L837)

- **제한된 owner 슬롯의 리전 순서.** owner 슬롯이 하나일 때 ordinal 0의 먼 후보가 슬롯을 써서 독립 exact의 1위인 ordinal 1을 놓쳤다. Lance는 descriptor 검증에서 얻은 경량 조회 메타데이터를 중심점 cosine 내림차순과 ordinal 오름차순으로 정렬한다. 이미 검증한 descriptor를 재조회하지 않고, 남은 슬롯은 기존 배분·재조회 규칙을 따른다. 슬롯이 부족하면 `capped`를 유지한다. [라우팅](../../../crates/quanta-index-semantic/src/native/embedding/ann_query.rs#L1117) · [exact 비교 회귀](../../../crates/quanta-index-semantic/src/native/embedding/tests/ann_product_tests/maintenance.rs#L6534)
- **63/64 prefix 메모리.** 첫 63행 요청 뒤에는 누적 64행 한도에서 1행만 남으므로 더 넓은 prefix를 요청할 수 없다. 이 경우 단일 prefix로 실행한다. 확대하는 경우에는 앞 prefix의 후보와 그 메모리 예약을 다음 조회의 중복·입력 binding 검증에 넘긴다. 최초 한도 전체의 별도 예약이 사라지며 실제 요청한 행은 반복분을 포함해 원 예산에 청구한다. [prefix 입장](../../../crates/quanta-index-semantic/src/native/ann_lance.rs#L733) · [메모리 회귀](../../../crates/quanta-index-semantic/src/native/ann_lance.rs#L1315)
- **초기 합성 스트림 재현.** Nextest `46a7057a-af9a-4a86-977f-ca93aac3209a`에서 두 조회 회귀와 pending 스트림 진단 두 건이 실패했다(**0/4**, exit 100). 진단은 취소 또는 첫 오류 뒤 다음 배치가 끝나지 않을 때 호출이 대기하는 것을 확인했다. 실제 Lance private 읽기 재현과 보완 범위는 [Lance 조회 취소](#lance-조회-취소--구현과-완료-기준)에 있다. [스트림 정산](../../../crates/quanta-index-semantic/src/native/ann_lance.rs#L854)
- **VERIFIED · 집중 회귀 17/17.** `./scripts/cargow --lane test-workspace-lane nextest run --locked --offline -p quanta-index-semantic --lib`에서 RED의 두 조회 선택자와 9리전, owner 재배분, prefix 상한·중복 검증, 캐시 메모리, 정상 배치 정산을 검사했다. 최종 Nextest `91ab3e9a-82de-4c63-8dfc-cb00096ab689`, exit 0. ANN4K·제품 4K는 기존 controller와 admission에 귀속한다. [실행 상태](/Users/songmin/Library/Caches/quanta-index/ann4k-lance-owner-replay-rb41ojs0/ANN4K/state.json)

| 경계 | Before | After | 확인 방법 |
| --- | --- | --- | --- |
| 준비 결과 조회 | 원 요청 deadline 없이 mutex를 기다리고 `BEGIN IMMEDIATE`로 쓰기를 예약 | 원 `WorkBudget`으로 연결 취득·반환을 검사하고 `BEGIN DEFERRED`의 동일 읽기 스냅샷에서 claim·artifact 검증 | Catalog 락을 해제하기 전에 deadline 오류가 도착. 별도 SQLite writer가 연결을 보유해도 committed 준비 상태만 읽음 |
| 준비 결과 저장 | 원 요청 deadline 없이 연결을 기다리고 commit | 같은 예산으로 연결을 취득하고 commit 직전에 재검사. 성공한 commit에는 `Ok` 반환 | 취소로 staged payload와 work root가 함께 롤백. commit 중 취소된 성공 결과는 reopen 후에도 같은 binding 조회 |
| Catalog 지속 I/O | 각 owner의 durable save에서 commit thread가 WAL backfill을 수행할 수 있음 | 후기 실측에서 지배 비용으로 확인되면 예산 내 maintenance와 WAL 상한 전 쓰기 제어를 설계 | 긴 reader가 checkpoint를 미뤄도 WAL·disk hard cap을 지키고, reader 종료 후 재개. `FULL` 내구성과 기존 4K profile 유지 |
| 작업 복구 fence | `Pending` 조회 뒤 mutex를 기다리는 동안 만료돼도 fence를 교체할 수 있음 | 원 `WorkBudget`으로 락 대기와 commit 직전을 검사. 성공한 commit의 fence는 그대로 반환 | 락 해제 전 deadline 거절, UPDATE 후 취소에서 Pending과 fence 카운터 유지, COMMIT 중 취소에서 reopen 후 새 fence 유지 |
| owner 처리량과 ANN 유지보수 | 한 scope 슬롯에 준비·게시·봉인이 이어짐 | 검증된 준비 artifact는 제한된 슬롯에서 겹쳐 실행. workspace별 순서 게시와 검색 가능한 delta를 경유해 최적화를 분리 | stale input·claim 거절, owner별 view 영수증과 restart, 9개 이상 리전에서 대량 삭제 후 검색 및 정리, 원 ANN4K 필터 oracle·제품 4K 전체 통과 |

조회·저장 두 경계는 코드에 적용했다. `WorkBudget`은 프로세스 내 Catalog 연결 대기와 명시적 체크포인트에 적용한다. 이미 실행 중인 SQLite 호출을 선점하는 기능은 없다. 일반 SQLite 3.50.4 WAL 세션에서 경쟁 writer를 잡고 비교했을 때 `BEGIN IMMEDIATE`는 `SQLITE_BUSY`, `BEGIN DEFERRED`는 이전 committed 스냅샷 반환을 확인했다. 이 실험은 트랜잭션 방식의 차이를 확인하며 제품 처리량은 측정하지 않았다. [Catalog 구현](../../../crates/quanta-index-catalog/src/native/authority.rs#L4134) · [커밋 경계 회귀](../../../crates/quanta-index-catalog/src/native/authority.rs#L8722) · [Kernel 호출](../../../crates/quanta-index-kernel/src/update.rs#L4128)

- **VERIFIED** `git diff --check`, Rust 모듈 순환·구조·hexagonal 검사, SQLite 트랜잭션 비교 및 위 소스 링크 확인.
- **초기 실행 기록.** 집중 Catalog `nextest`는 canonical `test-workspace-lane`의 공유 빌드 락을 360초 기다린 뒤 exit 124로 종료됐고 본문 실행은 0건이었다. 후기 계측 절의 재실행 기록이 최신 판정이다.
- **NOT_RUN** 수정 후 전체 제품 4K. Catalog 수정의 처리량 효과와 전체 E2E 통과는 미검증이다.

## 최종 감사 판정과 실행 순서

현행 실행 순서는 [중앙 07 잔여 작업](../dec-8-index-closeout/REMAINING.md#semantic-validation)에 있다. 이 절의 실행 결과는 당시 동결 입력에 귀속한다. [원 본문과 합격 조건](#고정한-실행과-판정) · [첫 실패 경계](#가장-먼저-실패한-경계로-분기) · [인수 필드](#종료-시-인계할-값)

11월 24일 복구 실행은 원 B runner와 두 argv 해시를 확인했고 당시 실제 로그 fixture의 terminal parser **8/8**을 통과했다. 해당 슬롯은 입장 대기 중 종료했다. 12월 4일 clean worktree 연결기의 합성 parser 검사는 별도 이력이다. [11월 슬롯](/Users/songmin/Library/Caches/quanta-index/ann4k-owner-budget-repair-uls30q9w/restored-20261124-2345/state.json) · [12월 실행 원장](../nov-20-native-cutover-closeout/tickets/07-product-qualification.md#ann과-hybrid)

같은 컨트롤러는 11월 25일 00:22 KST에 원 입장 대기 1,800초를 소진해 **exit 1**로 종료했다. 마지막 사전 검사는 외부 Rust 9개, 1분 부하 **994.783691 / 상한 8.0**이었다. ANN4K와 tracing Off Product4K의 자식 실행과 입력 캡처는 각 0건이다. [종료 상태](/Users/songmin/Library/Caches/quanta-index/ann4k-owner-budget-repair-uls30q9w/restored-20261124-2345/state.json)

11월 24일 19:47 KST 재감사에서 기존 `run_quality.py`와 종전 `quality_incomplete` 상태를 확인했다. 현 후보의 두 본문을 실행하는 프로세스는 없었다. `python3 tools/ci/timing/check_host_contention.py --expected-os darwin`은 외부 Rust 프로세스 18개, 1분 부하 323.79 / 상한 8.0으로 **BLOCKED · exit 1**이었다. 기존 B 실행기와 원래 admission에 귀속한다. [기존 실행기](/Users/songmin/Library/Caches/quanta-index/ann4k-resume-20261117/run_quality.py)

## 후기 worker 계측 준비

아래 PID·슬롯은 당시 실행 기록이다. 현행 Record의 실행·입장은 [중앙 07 계획](../dec-8-index-closeout/REMAINING.md#semantic-validation)을 따른다.

- 실제 worker queue를 채널 전달 직전부터 worker의 command 처리 진입까지 계측하고, 같은 worker의 grant와 별도 span으로 연결했다. 기존 Record는 `closed-workers`의 `linked_control_phases.worker_queue`로 읽는다. 아직 queue에 도달하지 않은 ready·assignment 시간은 이 수치에 포함되지 않는다. 수정 전 Python 회귀는 queue 링크 누락으로 실패했다. 수정 후 Python **45/45 PASS**, Runtime Nextest `99b3262a-93c2-4f29-b9d5-9a498142a193` **2/2 PASS·exit 0**으로 실제 dispatch에서 queue 종료가 grant 시작보다 앞서고 원 deadline·취소가 유지되는지 확인했다. [실제 dispatch 회귀](../../../crates/quanta-index-searchd-runtime/src/native_worker.rs#L2252)
- SourceAdvance가 통과한 기존 prefix에서 postings lane 39의 직접 자식 `map_apply/0`을 확인했다. 관측 wall은 map span 진입 전 **688.660ms**, map span 안 **1,930.724ms**였다. lane 39의 승인 읽기는 **280,350회**다. 이 구간은 map 입력 스트림 소비를 포함한다. 별도 Root의 30초 실패에 대한 시간·읽기 귀속에는 그 실행의 trace가 필요하다. [기존 prefix 캡처](/Users/songmin/Library/Caches/quanta-index/ann4k-materialization-diagnostic-mug1rt81/trace/ann-materialization-4096-prefix128.qtrace)

- 후기 실행 대기 중 기존 prefix의 정상 worker 133개를 실행 순서대로 66개와 67개로 나눠 재집계했다. 두 구간의 `CoverageSave` 비중첩 중앙값은 64.327ms와 63.308ms, `BuildPrepare`는 25.563ms와 26.139ms였다. 가장 느린 worker 10개에서는 `CoverageSave` 합계 825.872ms와 `SemanticPrepare` 합계 849.021ms가 비슷했지만, `SemanticPrepare`의 중앙값은 4.840ms였다. 초기 표본에서 반복 저장 비용과 일부 worker에 집중된 준비 지연을 구별할 수 있다. 후기 4K 비용은 같은 방식으로 새 캡처에서 확인한다. [원 prefix 캡처](/Users/songmin/Library/Caches/quanta-index/ann4k-materialization-diagnostic-mug1rt81/trace/ann-materialization-4096-prefix128.qtrace)
- Runtime은 Catalog grant, 결과 전달, worker 종료 대기, Catalog 정산을 같은 캡처의 worker span에 링크한다. `closed-workers`의 `linked_control_phases`에서 각각의 시작·종료·결과를 읽는다. 관련 span의 시간은 서로 겹칠 수 있다. 이전 캡처나 누락된 링크에서는 worker 바깥 시간을 특정 단계에 귀속하지 않는다. [계측](../../../crates/quanta-index-searchd-runtime/src/native_work_diagnostic.rs) · [판독](../../../tools/benchmark/retrieval/causal_cost_worker_scopes.py)
- 계측 Rust 집중 회귀 Nextest `1aebee2a-393f-4294-922c-27cd62ecfbe0`에서 실제 recorder의 grant/worker 링크와 기존 renewal 링크 **2/2 PASS·exit 0**. Python 리포터·ingest는 **45/45 PASS**다. 기존 컨트롤러의 `--check`에서 원 Product4K selector와 1 GiB Record 상한을 확인했다. 같은 컨트롤러를 새 진단 슬롯에 한 번 접수했다. [후기 Record 컨트롤러 로그](/Users/songmin/Library/Caches/quanta-index/ann4k-late-record-1Be7zwOY/controller.log)

- 실제 Kernel 빌드에서 `resume_owned_work`와 `prepare_and_commit`의 `OperationStatus` 두 곳을 버려 `unused-results`로 실패했다. 두 경계에서 검증 오류는 그대로 전파하고, 반환 상태는 명시적으로 바인딩했다. Catalog fixture의 `CatalogView` 반환 세 곳도 같은 방식으로 처리했다. [Kernel 복구](../../../crates/quanta-index-kernel/src/update.rs#L2472) · [Kernel materialization 진입](../../../crates/quanta-index-kernel/src/update.rs#L2630) · [Catalog fixture](../../../crates/quanta-index-catalog/src/native/authority.rs#L6567)
- `closed-workers --window-ns START END --minimum-closed-workers N`은 qtrace의 같은 클록에서 창에 완전히 들어오는 닫힌 worker만 선택한다. 표본 미달이면 리포트를 생성하지 않는다. worker 시간을 관측 단계 하나만 활성인 구간, 서로 다른 관측 단계가 겹친 구간, 관측 단계 밖으로 나눈다. 기존 Catalog lock·SQLite·물리 설치 하위 union은 그대로 확인할 수 있다. 미계측 구간과 capture loss를 남기며 worker 종료를 공개 `WorkStatus` 완료 영수증으로 해석하지 않는다. [윈도 리포터](../../../tools/benchmark/retrieval/causal_cost_worker_scopes.py) · [고정 interval·partial 회귀](../../../tools/ci/tests/test_causal_cost_worker_scopes.py)
- Python TDD는 새 window 두 회귀가 RED에서 시작했고, 관련 trace 테스트 745개가 PASS했다. 기존 4K prefix 실파일을 다시 읽어 닫힌 worker 134개 모두의 시간 분할 합계가 원 worker 기간과 정확히 일치함을 확인했다. 같은 prefix로 900–1,200초의 후기 창을 요청했을 때 worker 0개로 거절됐다. 이 기록은 실제 후기 4K 캡처를 대체하지 않는다.
- 연속 실행 후기 진단은 기존 `product_native_ann_quality_4096x64_reopens_at_fixed_recall`의 trace opt-in을 별도 슬롯에서 사용한다. 원 host gate와 diagnostic 독점 락을 확보하고, 새 데몬 재시작 없이 단일 4K 실행에서 `QIDX_NATIVE_ANN_TRACE_DIR`와 명시적 파일 상한을 설정한다. 캡처 상한 초과, drop, 열린 span, 후기 표본 미달은 리포터에 그대로 남긴다. 시간 창은 원 SourceAdvance와 worker trace가 사용하는 동일 캡처 클록에서 정한다. 정식 제품 수용은 기존 runner가 trace를 끈 별도 4K 본문이 담당한다. [제품의 opt-in](../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality.rs#L1853) · [기록기 상한](../../../crates/quanta-index-searchd/src/app/trace_recorder.rs#L30)

- `native-ingest`는 이제 관측된 daemon 요청의 `start_ns`와 `end_ns`를 노출한다. 열린 요청의 종료는 `null`이다. 완결 요청과 열린 요청 반례를 먼저 실패시킨 뒤 관련 Python 테스트 745개가 통과했다. 동일 prefix 실파일에서 원 SourceAdvance 요청 구간은 `13,889,702,333–33,209,837,833ns`, 첫 worker 시작은 `33,205,947,875ns`였다. 두 리포터의 trace SHA가 일치했고 SourceAdvance 요청 시작을 기준으로 잡아 134개 닫힌 worker를 유지했다. 요청 종료를 창 시작으로 사용하면 이미 시작한 worker를 누락한다. 시간 정보는 성공 worker를 개별 owner ID와 결합하는 증거가 아니다. [요청 시각](../../../tools/benchmark/retrieval/causal_cost_native_ingest.py#L249)
- **NOT_RUN · 후기 Record.** `~/Library/Caches/quanta-index/ann4k-late-record-6cO3Bn2x/`에서 원 Product4K 실행기로 진단을 한 번 예약했다. 기존 host gate, diagnostic·product 직렬 잠금, 원 selector, 1 GiB Record, `acceptance_eligible=false`를 사용한다. 20:32 KST 확인에서 PID `5314`와 활성 후속 selector를 찾지 못했다. 마지막 preflight는 외부 Rust 3개와 부하 23.93 / 상한 8.0으로 거절됐으며, `state.json`에는 대기 상태가 남아 있다. child·본문 로그·소스 캡처·trace·terminal은 없다. 실행기가 사라진 원인은 기록되지 않았다. 다시 실행할 때 기존 두 잠금과 소유권을 확인한 뒤 원 실행기를 한 번만 접수한다. 이 진단 슬롯의 결과는 정식 제품 수용 입력에서 제외한다. [상태](/Users/songmin/Library/Caches/quanta-index/ann4k-late-record-6cO3Bn2x/state.json) · [마지막 preflight](/Users/songmin/Library/Caches/quanta-index/ann4k-late-record-6cO3Bn2x/LATE4K_RECORD-preflight.txt)
- 집중 Catalog 실행은 공유 락 대기 1,800초 후 exit 124로 종료됐다. 본문 실행은 0건이다. 종료를 확인한 뒤 동일 selector·lane·공유 락으로 한 건 접수했고 대기 예산은 7,200초로 설정했다. 원본 출력은 위 진단 디렉터리의 `focused/catalog.MnYuWPre`에 기록한다. 연속 실행 진단은 기존 controller를 유지하며, 별도의 추가 진단이나 정식 제품 실행은 이 시점에 접수되지 않았다.
- 후기 창 리포트는 Catalog 락 대기, WAL·main DB sync, WAL backfill, 관리 객체 설치, Semantic build·seal의 관측 시간을 활성 단계 조합별로 분할한다. ANN 리전 등록은 기존 context로 객체를 설치하므로 trace에서 형제인 span도 실제 시간은 겹친다. 각 조합을 한 번씩 집계하고, 관측 단계 밖 시간은 별도로 표시한다. `semantic_seal`은 실제 기록된 등록 구간으로 ANN carry 전체를 포함하지 않는다. 새 반례는 RED를 확인했고 trace 테스트 1,417개가 통과했다. managed build receipt가 필요한 2개는 skip됐다. 부분 prefix의 worker 134개는 각각 분할 합계와 관측 wall time이 일치했고, seal과 객체 설치 12.23ms 및 seal과 WAL sync 36.70ms의 겹침이 관측됐다. 이 수치의 범위는 해당 prefix다. [리포터](../../../tools/benchmark/retrieval/causal_cost_worker_scopes.py#L74) · [겹침 회귀](../../../tools/ci/tests/test_causal_cost_worker_scopes.py#L130)
- **VERIFIED** 집중 Catalog 재실행이 공유 락을 취득해 nextest run `16de81e6-d23e-4380-a149-ae8d0d10fec8`에서 본문 7개를 실행했고 7개 통과, exit 0으로 끝났다. 복구 fence deadline·취소·재오픈, owner 준비 deadline·취소, 준비 재생 및 clock floor, 소유 입력 검증 deadline, materialization row 읽기 한 번, stale fence·root 충돌을 검증했다. 출력은 `focused/catalog.MnYuWPre` 114–125행이다.
- 전체 창에는 닫힌 worker root의 관측 합집합과 그 밖의 시간을 함께 기록한다. 창 경계에 걸친 닫힌 root는 경계에서 자르고 겹치는 root는 한 번 집계한다. 종료를 보지 못한 root는 시작 건수만 센다. 마지막 관측 이벤트 이후의 시간도 구분한다. 이 방식으로 worker 밖의 scan·접수·정산과 누락 이벤트를 worker 내부 비용에 섞지 않는다. 새 반례는 RED를 확인했고 trace 테스트 1,418개가 통과했다. 초기 부분 캡처의 SourceAdvance 종료 뒤 관측 26.191초 중 닫힌 worker 134개의 합집합은 24.376초, 그 밖의 시간은 1.815초였다. 후기 비교에는 새 캡처를 사용한다. [창 점유 시간](../../../tools/benchmark/retrieval/causal_cost_worker_scopes.py#L147) · [경계·누락 회귀](../../../tools/ci/tests/test_causal_cost_worker_scopes.py#L183)
- **후기 Record 재접수.** 이전 PID `5314`와 child·본문·trace가 없는 상태를 확인하고, 같은 controller를 새 슬롯 `ann4k-late-record-h4a2lcwt`에서 한 번 접수했다. PID `99430`, 원 Product4K selector·공용 잠금·quiet-host 기준 및 1 GiB Record를 사용한다. [현재 상태](/Users/songmin/Library/Caches/quanta-index/ann4k-late-record-h4a2lcwt/state.json) · [호스트 admission](/Users/songmin/Library/Caches/quanta-index/ann4k-late-record-h4a2lcwt/LATE4K_RECORD-preflight.txt)
- **점유 전용 실파일 확인.** 기존 부분 prefix에서 SourceAdvance 응답 직후 1,062,167ns 창을 골랐다. 기본 리포트는 완전 포함 worker 0개로 거절했고, 점유 전용 리포트는 창을 가로지른 닫힌 worker 1개의 관측 합집합 1,062,167ns와 미분류 0ns를 반환했다. 이 실측은 후기 4K의 원인 판정에 사용하지 않는다.
- **새 Catalog 집중 회귀.** 넓은 패키지 합성 실행은 관계없는 Runtime 테스트 빌드까지 진행해 본문 전에 종료했다. 정확한 Catalog lib 선택자로 좁힌 첫 실행은 공유 락 300초 후 exit 124·본문 0이었다. 같은 선택자의 재실행은 228.57초 후 락을 취득했고 Nextest `fdf6c877-a0e6-4cf1-8102-e8af505d620f`에서 **1 PASS·exit 0**이었다. 락 해제 전 deadline·취소 반환, exact Pending과 추가 읽기 0, 미존재 키 오류를 확인했다. [Catalog 로그](/private/tmp/qidx-owned-operation-request.p1kCJZ/catalog-retry.log#L104)
- **NOT_RUN · 후기 Record 재접수 종료.** PID `99430`은 원 호스트 admission 대기 중 사라졌다. 원 로그에는 preflight 파일 쓰기와 terminal `state.tmp` 저장에 각각 `ENOSPC`가 있다. `state.json`의 대기 상태는 남아 있지만 child·본문·trace는 없다. 내부 볼륨 여유와 기존 admission이 회복된 뒤 기존 controller 한 건으로 이어간다. [controller 예외](/Users/songmin/Library/Caches/quanta-index/ann4k-late-record-h4a2lcwt/controller.log#L16)

후기 Record의 기존 `quality_receipts.py`를 보존된 원본 출력에서 복구했다. 세 출력 구간의 중첩과 원 파일 크기 11,292바이트를 대조했으며, 복구본 SHA-256은 `7d3a653a0bbe40ff5e83955a16c4a3092ee477a9da1573e7806b9be1b96153f0`이다. 기존 controller `--check`는 import를 통과한 뒤 동일 소스에 결속된 `source-bound-local/build-env.json` 누락으로 exit 1을 반환했다. 후기 Record는 **BLOCKED**이며 제품 본문은 **NOT_RUN**이다. [기존 진단 controller](/Users/songmin/Library/Caches/quanta-index/ann4k-late-record-1Be7zwOY/controller.py) · [복구 모듈](/Users/songmin/Library/Caches/quanta-index/ann4k-owner-budget-repair-uls30q9w/quality_receipts.py)

후기 Record의 누락된 빌드 경로 설정을 현재 `test-workspace-lane` target과 macOS 사용자 temp 디렉터리로 발급했다. 기존 진단·제품 잠금 안에서 파일을 새로 게시하고 기존 controller의 `--check`로 원 Product4K selector와 진단 전용 1 GiB trace 상한을 확인했다. 원 호스트 입장 검사는 외부 Rust 4개, 1분 load 44.000488/8로 **BLOCKED · exit 1**이었다. 후기 Record와 공식 Off 제품 본문은 **NOT_RUN**이다. [빌드 경로 설정](/Users/songmin/Library/Caches/quanta-index/ann4k-owner-budget-repair-uls30q9w/source-bound-local/build-env.json)

11월 25일 Off controller의 원 runner·두 selector digest와 terminal parser 회귀 **8/8**을 `--check`에서 확인했다. 해당 슬롯은 ANN4K→Product4K 직렬 잠금을 획득하고 첫 ANN4K의 입장을 기다렸다. 실행기는 각 본문 전후 및 두 본문 사이에 Source·Cargo resolver의 동일성을 검사한다. [당시 Off 직렬 실행](/Users/songmin/Library/Caches/quanta-index/ann4k-owner-budget-repair-uls30q9w/off-pair-VspciXA3/controller.log)

이 Off 실행은 11월 25일 09:30 KST에 공통 입장 대기 1,800초를 소진하여 **exit 1**로 종료했다. 마지막 ANN4K 사전 검사는 외부 Rust 2개와 부하 48.092285/8을 기록했다. 두 타깃은 모두 `runner_error`이며 자식 실행과 본문은 0건으로 **NOT_RUN**이다. [Off 종료 상태](/Users/songmin/Library/Caches/quanta-index/ann4k-owner-budget-repair-uls30q9w/off-pair-VspciXA3/state.json)

Lance 통계 JSON의 네 금지 derive를 명시적 역직렬화로 교체했다. 기존 유형 별칭과 거리 이름, map의 선택 필드, 위치 기반 레코드, 확장 필드 처리와 중복 필드 거절을 유지한다. `test-workspace-lane`의 Semantic lib 집중 Nextest `fead55b3-f556-4a3c-9a60-27c90c4a803a`는 **2/2 `VERIFIED` · exit 0**이다. ANN4K·Product4K는 위 직렬 실행에서 확인한다. [Lance 통계 codec](../../../crates/quanta-index-semantic/src/vector_index.rs#L75)

- 현행 작업 트리에서 `just rust-derive-allowlist`는 위반 0건으로 종료했다. 복구된 Record와 Off 컨트롤러는 각각 `--check`를 통과했다. 기존 Record 컨트롤러를 새 슬롯에서 한 건 시작했고, 기존 진단 잠금과 두 제품 직렬 잠금을 확보한 상태에서 원 호스트 admission을 기다린다. 후기 Record 및 Off 두 본문은 **NOT_RUN**이다. [Record 로그](/Users/songmin/Library/Caches/quanta-index/ann4k-late-record-zjT2kiis/controller.log) · [호스트 사전 검사](/Users/songmin/Library/Caches/quanta-index/ann4k-late-record-zjT2kiis/LATE4K_RECORD-preflight.txt)

- **11월 26일 후기 판독기 · VERIFIED.** `closed-workers`는 잘못된 window·최소 표본·점유 조합을 qtrace 파일을 열기 전에 거절한다. 59 MiB prefix에서 window 없는 최소 표본 옵션이 전체 디코딩 뒤 거절되는 동작을 확인했다. 누락 입력을 사용한 네 반례는 수정 전 4 FAIL, 수정 후 worker·native-ingest와 합쳐 49 PASS·exit 0이다. CLI와 리포터 호출이 같은 옵션 검증을 사용한다. [CLI](../../../tools/benchmark/retrieval/causal_cost_diagnostic.py#L1173) · [회귀](../../../tools/ci/tests/test_causal_cost_worker_scopes.py#L468)
- **Causal-cost 전체 회귀 · FAILED.** `pytest -q -p no:cacheprovider tools/ci/tests/test_causal_cost*.py`는 1,424 PASS·2 FAIL·2 skip이다. 별도 capture subprocess 회귀의 timeout·interrupt가 실패했다. 두 케이스만 다시 실행한 결과 interrupt는 통과했고, timeout은 2초 만료 전에 fixture daemon의 PID 파일이 생성되지 않아 다시 실패했다. 이 두 테스트 경로는 변경한 `closed-workers` 옵션 검증을 호출하지 않는다. [capture subprocess 회귀](../../../tools/ci/tests/test_causal_cost_capture.py#L1927)
- **11월 26일 후속 재검증 · VERIFIED.** `test_causal_cost_worker_scopes.py`, `test_causal_cost_native_ingest.py`, `test_causal_cost_capture.py`에서 `-k 'not test_capture or capture_owns_descendants_and_retains_execution_failure'`를 적용해 190 PASS·2 skip·14 deselected·exit 0을 확인했다. 종전 timeout·interrupt 두 케이스도 통과했다. 앞선 전체 실패 기록은 해당 실행에 귀속한다. timeout fixture는 2초 안에 자식 시작까지 요구하므로 실패가 재현되면 자식 시작과 deadline·정리 검사를 분리하는 회귀 수정을 검토한다. 현재 생산 코드의 타임아웃 또는 process cleanup 결함은 미확정이다.

## 실행 전 조회 취소 재감사

- 후속 회귀 `cancellation_during_failed_lookup_recheck_is_returned_to_resume_callers`은 정상 Pending 작업의 Catalog 행 digest를 조회 직전에 손상시키고, 조회가 실패한 뒤 같은 요청을 취소한다. 수정 전 Nextest `dd05f80c-ceb1-4608-9b38-6ef1a469a45d`에서 미리보기는 `Storage`를 반환했고 실행 진입은 `Unknown`을 반환했다(0/1, exit 100). 미리보기는 상태 재조회 오류를 전파하고 실행 진입은 원 요청의 `Cancelled`와 `ResourceLimited`를 전파한다. 확인된 상태만 응답으로 변환하는 함수를 공유한다. 수정 후 `c41d7e73-eeaf-4d65-b235-404dc8877b73`에서 같은 회귀와 기존 취소·projection 재개 회귀 **3/3 PASS·exit 0**을 확인했다. Product4K는 이번 회귀 검증 범위 밖이다. [회귀](../../../crates/quanta-index-kernel/tests/native_projection.rs#L1007) · [수정 전 로그](/private/tmp/qidx-rr2-recheck.pGIAux/red.log) · [수정 후 로그](/private/tmp/qidx-rr2-recheck.pGIAux/green.log)

- 이전 조회 기한 변경의 집중 검증은 Catalog `fdf6c877-a0e6-4cf1-8102-e8af505d620f` 1/1, Kernel `33ec3ca4-7858-407b-82f2-edc1ba27b953` 3/3, Runtime overlay `c2382d95-134f-49dd-a2ab-945bff55bfb6` 1/1이었다. 서로 다른 실행에 귀속한다.
- 실행 전 두 경로는 `WorkBudget::first_denial()`을 현재 조회 오류와 대조했다. 이전 읽기 거부가 기록된 뒤 취소되면 새 취소를 놓치고 무기한 사후 조정으로 들어갔다. 실행 전 상태 재조회는 원 요청의 `OperationInspectAccess::Request`를 사용하며, 실행 진입 전 취소·자원 거부는 실제 오류를 전파한다. [미리보기](../../../crates/quanta-index-kernel/src/update.rs#L2142) · [실행 진입](../../../crates/quanta-index-kernel/src/update.rs#L2587)
- canonical `test-workspace-lane`에서 `quanta-index-kernel --test native_projection`의 `pre_execution_lookup_cancellation_keeps_its_error_after_a_prior_denial`을 실행했다. 수정 전 `d135fff9-a31f-473b-9d7b-cf5523fd77ac`는 취소됐는데 경쟁 terminal을 반환해 **1 FAIL·exit 100**이었다. 수정 후 같은 선택자 `ae9f5ecf-56c2-4be1-bd11-1b6382362578`는 미리보기와 실행 진입 모두의 취소 및 Catalog 상태를 확인해 **1 PASS·exit 0**이었다. [반례](/private/tmp/qidx-rr2-pre-execution/red-retry.log#L120) · [회귀](/private/tmp/qidx-rr2-pre-execution/green.log#L118) · [테스트](../../../crates/quanta-index-kernel/tests/native_projection.rs#L869)
- 후기 점유·ingest의 Python 집중 테스트는 **44 PASS**였다. 이번 감사에서 같은 후보의 ANN4K·Product4K 또는 후기 Record 본문은 **NOT_RUN**이다.
- 기존 projection 재개 경로도 같은 `native_projection` 타깃의 `unchanged_source_owner_can_be_replaced_by_producer_certified_dependency_delta`에서 **1 PASS·exit 0**이었다. Nextest `cbad7fcf-2de4-4e1b-a703-250103d6969e`. [기존 동작 검증](/private/tmp/qidx-rr2-pre-execution/existing-resume.log#L117)
