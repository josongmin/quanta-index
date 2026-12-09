# 07 · Lance 작업 정산과 Product4K

**W0 기존 후보와 Off/Record 입장 확인 → W1 정산 수리 → W2 J06 · Semantic/B 채널.** Q `quanta-index-semantic/src/native/ann_lance*`, 후보 reader/runtime의 물리 보유 경계와 기존 B controller 담당이 각 소유 hunk를 맡는다.

<a id="dec09-lane07-handoff"></a>

## 12월 9일 · 남은 작업과 완료 판정

### 최종 코드 인계와 일괄 검증

- **통합 동결.** `codex/dec08-lane07-batch-ready`의 `e32a03000e9c00ed37f4cb91febf928d8f81474a` (tree `52aeb6b70e581f67f0b80a4730855bf51c015058`)에 두 패치를 묶었다. 기준 `main`은 `27d9daad63065f0cc9df4f38118395f83753e04a`다. Store 한도 두 파일은 `6738fab3c`, 후속 prefix 회귀 두 파일은 `e32a03000`에 각각 원 후보 바이트 그대로 있다. Cargo·vendor 입력은 기준과 일치한다.
- **후속 prefix 회귀 합류.** `eaf823c6`의 변경은 테스트 전용 hook과 flat·IVF 회귀 2건이다. 로컬 `main` `fa535d7b6e3b78dde372058bf75d2e8552b30c01`에 `git apply --check`가 통과했다. 격리 패치 SHA와 새 본문 2건을 일괄 검증 대상으로 인계한다.
- **후보 Store 선별 합류.** 검증 후보의 단일 FD·한 길이·1회 retire 구현과 회귀 3건을 `main` `5f53942b2dc5a49893db0117be7f29e1e6c151fd`에 반영했다. 공유 작업본의 개수·합산 바이트 검사와 fallible reserve는 그대로 보존하고, 두 파일의 동일 내용을 별도 후보 `4d05c89a3acc6a56475021d1e37f35c5e39c38d8`로 동결했다. 이 후보에서 단일 FD·retire 3건과 preflight 한도 1건을 일괄 검증한 뒤 한도 변경을 합류한다.
- **검증 회차.** 사용자가 지정하는 일괄 회차에 통합 후보의 Store 4건·후속 prefix 2건, 기존 Lance 소유 3건, ANN4K → Product4K Off를 판정한다. macOS에서 실행할 경우, 실제 ENOSPC 재시도를 통과한 Apple Command Line Tools의 `DEVELOPER_DIR`·`SDKROOT` 입력을 재대조한다. Product4K 수리와 Record 실행기 복구는 실제 Off 실패 때 결정한다. [검증된 CLT 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/07-w1-lance-real-enospc-cold-reopen-v5/clt.env.json)

**코드 감사 기준은 Store 합류 직후 로컬 `main` `5f53942b2dc5a49893db0117be7f29e1e6c151fd`다.** Native ANN 정산·Lance 7.0.0 여섯 패키지·Cargo resolver는 `b28f5eccf04364b8b62a676986c383720e0554a6`에 합류했다. Cargo 두 파일, vendor subtree, Native Semantic 경로와 단일 FD Store 파일은 검증 후보 `b452cbf8037eff776b39222e3f1fe86d096f915b`와 바이트 단위로 일치한다. Linux arm64 **31/31 · exit 0 · VERIFIED**는 그 검증 후보의 결과다. Store 한도·할당 후계의 본문은 **NOT_RUN**이다. [정산 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/07-w1-lance-bound-semantic-compile-bodies-v6.json) · [resolver 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/07-w1-lance-bound-resolver-preflight-v4.json)

| 경계 | 현재 코드와 잔여 작업 |
| --- | --- |
| E07-1 Native 조회 | 제품 호출이 파일셋을 검증한 다음 `AnnLanceSession::hydrate → open_region → query_region`으로 들어간다. `query_prefix`가 scratch를 보유한 채 `settle_private_reads`에서 vendor 종료를 기다린다. flat·IVF 첫 읽기 중단 및 마지막 작업 보유는 본문 통과. 실제 다음 prefix 취소 시험 두 건은 아래 격리 후보에 있다. [제품 호출](../../../../crates/quanta-index-semantic/src/native/embedding/ann_query.rs#L877) · [정산](../../../../crates/quanta-index-semantic/src/native/ann_lance.rs#L684) |
| E07-2 Native seal | 실제 호출이 `write_region → vector index → attest_region_rows`를 순서대로 실행한다. 쓰기·IVF 인덱스·행 검증 중단과 외래 row 거절이 검증 후보에서 통과했다. 커널 ENOSPC 1건과 동일 operation 복구·새 프로세스 재오픈의 중앙 결과도 확정됐다. [seal 경로](../../../../crates/quanta-index-semantic/src/native/ann_lance.rs#L527) |
| E07-3 후보 저장소 | 커밋된 `main`의 `get_ranges`가 `open_work_dataset_reader`를 한 번 호출하고 `read_work_ranges`에서 같은 FD와 길이를 재사용한다. 후계 `4d05c89a`는 개수·합산 바이트 사전 검사, staging·sealed의 fallible reserve와 `work_range_preflight_uses_delivered_width_and_rejects_unrepresentable_batches`를 추가한다. 후보 builder의 호출 세 곳은 Runtime 테스트에 있다. [공유 구현](../../../../crates/quanta-index-semantic/src/qualified_fs/candidate_store.rs#L546) · [builder](../../../../crates/quanta-index-semantic/src/persisted.rs#L302) |
| E07-4/E07-5 제품 실행 | 독립 ANN4K와 Product4K의 selector, 원 watchdog, overlay close와 두 번째 재시작이 코드에 있다. 현재 후보의 Off 본문 결과로 제품 수리 필요성을 판정한다. [독립 ANN4K](../../../../crates/quanta-index-semantic/src/native/embedding/tests/ann_product_tests/ann4k_tests.rs#L397) · [제품 4K](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/ann_quality.rs#L2011) |

### 코드·실행기 작업

1. **E07-1 · 실제 후속 Lance 작업 회귀.** 격리 커밋 `eaf823c6a2703de9c289860210956aea7ba056f5`에서 첫 prefix 정산 이후 flat·IVF가 시작한 다음 store read를 관측하는 회귀 2건을 추가했다. 테스트는 내부 `InMemory` 읽기 완료 뒤 store 응답을 보류하고, 별도로 주입한 등록된 blocking 작업이 살아 있는 동안 원 취소 보존·후속 후보 0·scratch 보유·종료 뒤 환급을 판정한다. 이 증거는 다음 실제 호출의 취소 경계와 등록 작업의 자원 수명에 한정한다. Native ANN 한 prefix는 최대 1,024행을 선택하고 TopK가 입력을 소비한 후 결과를 내므로 같은 prefix의 후속 결과 batch와 refill은 다른 경계다. 첫 오류 뒤 같은 stream의 순서는 기존 합성 회귀에 귀속한다. 두 신규 본문은 **NOT_RUN**이다. [중앙 exact 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/07-w1-lance-refill-physical-prefix-exacts-v1.json)
2. **E07-4 · 후기 Record 컨트롤러 복구.** B 실행기 오너가 `resume_record.py`의 입력인 `ann4k-late-record-5w6y78vu/controller.py`를 기대 SHA-256 `4c3a56d5f5648079e909868ccab82fd0c573f38899f8a56a5ca1ce88126f3638`로 회수한다. 확인한 ANN4K 캐시와 07 산출물에는 해당 해시의 파일이 없다. Off가 실제로 읽는 파일 4개를 해시 확인해 v7에 고정했다. 실제 Product4K Off 실패가 발생하고 원본을 회수할 수 없으면, B 오너가 같은 selector·argv·공용 잠금·1 GiB 한도를 검증한 후계 Record 실행기를 새 해시로 진단 요청에 결속한다. [Record 로더](/Users/songmin/Library/Caches/quanta-index/ann4k-owner-budget-repair-uls30q9w/clean-worktree-off/resume_record.py:75) · [동결 Off 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/07-w2-original-ann4k-product4k-off-v7.json)
3. **E07-5 · 실제 Off 실패가 지목한 코드만 수리.** 현재 후보의 `ann_materialization.rs`와 `ann_quality.rs`는 기준 `a7c1674fd`와 바이트가 같다. 예전 3,077/4,096은 1,200초 시점의 관측치이며, 그 실행에는 소스와 resolver 변경이 있었다. 새 Off의 SourceAdvance가 먼저 실패하면 `BuildPrepare`와 Lexical postings를 본다. materialization 지연이면 `Kernel::materialize`의 `NativeCoverageSave`를 `SemanticPrepare`·lock wait·owner 완료율과 비교한다. 후반 실패면 해당 overlay 또는 재시작 경계를 본다. 실제 실패와 단계별 비용을 확보한 뒤 해당 오너가 수정한다. [기존 4K 원장](../../nov-20-native-cutover-closeout/tickets/07-product-qualification.md#L329) · [CoverageSave 코드](../../../../crates/quanta-index-kernel/src/update.rs)

### 중앙 검증과 종료 순서

| 항목 | 현재 증거 | 종료 기준 |
| --- | --- | --- |
| Lance 소유 exact 3건 | 잠금 의존성 654개 공급 **VERIFIED**. `07-w1-lance-vendor-owner-exacts-v2` 종료 영수증 없음. | 현재 후보와 바이트 동일한 `lance-core`·`lance-io`를 확인하고 3/3 · exit 0 수거. [공급 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/07-w1-lance-vendor-locked-dev-source-v1.json) · [소유 테스트 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/07-w1-lance-vendor-owner-exacts-v2.json) |
| 후속 prefix exact 2건 | 기존 중앙 macOS 실행은 `ld64.lld`의 Xcode SDK TAPI 링크 오류로 **FAILED · 본문 0 · exit 101**. 통합 후보 본문은 **NOT_RUN**. | 일괄 회차에서 유효 SDK·링커로 두 본문을 판정하고 둘 다 1/1 · exit 0이면 테스트 두 파일 합류. [종료 영수증](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/07-w1-lance-refill-physical-prefix-exacts-v1.json) |
| Store 한도·할당 후계 4건 | `4d05c89a`는 Store 작업본 두 파일을 동결한 후계. 본문 **NOT_RUN**. | 후보 feature에서 단일 FD·retire 3건과 range preflight 1건이 모두 PASS·exit 0이면 해당 두 파일을 선별 합류. |
| 실제 ENOSPC·새 프로세스 재오픈 | 첫 시도는 macOS 링크 오류로 본문 0 · exit 101. Apple CLT 재시도 **VERIFIED · 1/1 · exit 0**. | 실제 커널 ENOSPC, 기존 선택 뷰 보존, 동일 operation 복구, 새 프로세스 재오픈 증거를 `07-w1-lance-real-enospc-cold-reopen-v5`에 귀속했다. [중앙 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/07-w1-lance-real-enospc-cold-reopen-v5.json) |
| ANN4K → Product4K Off | 같은 후보의 원 selector 두 개 **NOT_RUN**. Off 파일 4개 해시 일치. 명시된 선행 조건 중 마지막 미확정 결과는 Lance 소유 exact 3건이다. | 기존 중앙 경로로 직렬 실행하고 각각 1/1 · exit 0을 수거. 동일 clean SHA·resolver와 공통 잠금, 원 4,096×64/Q64/K10 입력, 필터별 Recall@10 ≥0.95·빈 구간, 1,200초 안의 materialization·overlay close·두 차례 재시작을 확인. [실행 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/07-w2-original-ann4k-product4k-off-v7.json) |

중앙 대기열에 남은 구 `07-w1-semantic-owned-settlement-bodies-v3`의 22개 selector는 동일 `qualified-memory-uri-candidate` feature로 수행한 v6의 31개에 모두 포함된다. 현 후보의 본문 증거는 v6으로 인수한다. 최종 인계에는 후속 prefix 합류 SHA, 후보 Store 별도 합류 SHA, Off 두 본문의 SHA·resolver·종료 결과를 기록한다. 후보 저장소를 제품으로 승격할 때는 `with_qualified_memory_uri_candidate`에 staging·sealed read·maintenance 권위, 실제 range count·누적 byte 한도와 read-memory lease를 연결한다. [구 22건 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/07-w1-semantic-owned-settlement-bodies-v3.json) · [E07-3 범위](../../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/07-semantic-runtime.md#dec07-e07-current-code)

## 수용 계약

1. query와 seal에서 첫 typed 실패·원 deadline/cancel을 vendor 작업에 전달한다. 마지막 실제 작업이 끝날 때까지 pin·예약·scratch·private session을 보유하고 한 번 반환한다. late 결과의 채택·부분 view 게시를 막는다. Seal은 write/index/row-attestation과 fileset/단일 FD 비용·무결성 검증을 거쳐 기존 CAS를 사용한다. CANCEL/ENOSPC, 손상·외래 row, 후보 정상 복귀 및 종료 뒤 재접근을 기존 소유 반례로 검증한다.
2. 기존 Off/Record runner의 원 selector·argv를 유지하고 공통 잠금, 1 GiB Record trace 한도, clean SHA·입력·exit·terminal 순서를 결속한다. admission wait와 제품 watchdog의 원 계약을 대조한다. vendor 종료·정산을 증명한 한 후보에서 기존 ANN4K Off → Product4K Off를 직렬로 실행한다. Off의 실제 첫 실패만 Record로 비용 위치를 수거한다.
3. 과거 Product4K는 4,096 Source 게시 후 1,200초 시점에 owner 완료 3,077개로 실패했다. 최초 병목을 찾을 때 `BuildPrepare`·`SemanticPrepare`·`CoverageSave`·lock wait 및 owner 완료율을 계측하고 phase 중복 시간을 합산하지 않는다. 원 watchdog과 4,096코퍼스를 유지해 materialization·overlay close·두 번째 재시작까지 확인한다. ANN4K는 원 `4,096×64/Q64/K10` 입력·resolver에서 독립 exact 대비 필터별 Recall@10 **≥0.95**와 빈 구간을 판정한다.
4. **종료.** 물리 시작/중단/최종 종료/반환과 부분 성공 0을 flat/IVF·seal에서 확인한다. 동일 소스·부하·입력에서 ANN4K와 Product4K Off 각 1/1 및 exit 0을 확인한다. 과거 PREFIX4K·Record 결과는 각각의 원 입력에 귀속한다. [07.5 제품 자격](../../nov-20-native-cutover-closeout/tickets/07-product-qualification.md#L323) · [S Semantic 원장](../../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/07-semantic-runtime.md)
