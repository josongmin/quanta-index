# 07 · Lance 작업 정산과 Product4K

**W0 기존 후보와 Off/Record 입장 확인 → W1 정산 수리 → W2 J06 · Semantic/B 채널.** Q `quanta-index-semantic/src/native/ann_lance*`, 후보 reader/runtime의 물리 보유 경계와 기존 B controller 담당이 각 소유 hunk를 맡는다.

<a id="dec09-lane07-handoff"></a>

## 12월 9일 · 남은 작업과 완료 판정

**Native ANN 정산·Lance 7.0.0 여섯 패키지·Cargo resolver가 로컬 `main`의 `b28f5eccf04364b8b62a676986c383720e0554a6`에 합류했다.** 해당 경로가 검증 후보 `b452cbf8037eff776b39222e3f1fe86d096f915b`와 바이트 단위로 일치한다. 후보의 Linux arm64 회귀는 **31/31 · exit 0 · VERIFIED**다. 이전에 실패한 flat 조회·seal 행 검증, 데이터·IVF 인덱스 쓰기 취소, 외래 row, 후보 저장소 단일 FD 회귀가 포함된다. 공유 작업본의 별도 `candidate_store.rs`·`candidate_store/sealed.rs`는 범위 한도와 할당 거절 후계를 보유하고 있어 별도 소유 변경으로 남겼다. [정산 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/07-w1-lance-bound-semantic-compile-bodies-v6.json) · [resolver 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/07-w1-lance-bound-resolver-preflight-v4.json)

### 코드·실행기 작업

1. **E07-1 · 실제 후속 Lance 작업 회귀.** 격리 커밋 `eaf823c6a2703de9c289860210956aea7ba056f5`에서 첫 prefix 정산 이후 실제 다음 Lance 읽기를 보류하고 취소하는 flat·IVF 회귀 2건을 추가했다. 후속 후보 채택 0, 원 취소 보존, 마지막 작업 종료 전 scratch·grant 보유, 종료 뒤 1회 반환을 판정한다. Native ANN 한 prefix는 최대 1,024행을 선택하고 TopK가 입력을 소비한 후 결과를 내므로 같은 prefix의 후속 결과 batch와 실제 refill은 다른 경계다. 첫 오류 뒤 같은 stream의 순서는 기존 합성 회귀에 귀속한다. 두 신규 본문은 **NOT_RUN**이다. [중앙 exact 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/07-w1-lance-refill-physical-prefix-exacts-v1.json)
2. **E07-4 · 후기 Record 컨트롤러 복구.** B 실행기 오너가 `resume_record.py`의 입력인 `ann4k-late-record-5w6y78vu/controller.py`를 기대 SHA-256 `4c3a56d5f5648079e909868ccab82fd0c573f38899f8a56a5ca1ce88126f3638`로 회수한다. 확인한 ANN4K 캐시와 07 산출물에는 해당 해시의 파일이 없다. Off가 실제로 읽는 파일 4개를 해시 확인해 v7에 고정했다. 실제 Product4K Off 실패가 발생하고 원본을 회수할 수 없으면, B 오너가 같은 selector·argv·공용 잠금·1 GiB 한도를 검증한 후계 Record 실행기를 새 해시로 진단 요청에 결속한다. [Record 로더](/Users/songmin/Library/Caches/quanta-index/ann4k-owner-budget-repair-uls30q9w/clean-worktree-off/resume_record.py:75) · [동결 Off 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/07-w2-original-ann4k-product4k-off-v7.json)
3. **E07-5 · 실제 Off 실패가 지목한 코드만 수리.** 현재 후보의 `ann_materialization.rs`와 `ann_quality.rs`는 기준 `a7c1674fd`와 바이트가 같다. 예전 3,077/4,096은 1,200초 시점의 관측치이며, 그 실행에는 소스와 resolver 변경이 있었다. 새 Off의 SourceAdvance가 먼저 실패하면 `BuildPrepare`와 Lexical postings를 본다. materialization 지연이면 `Kernel::materialize`의 `NativeCoverageSave`를 `SemanticPrepare`·lock wait·owner 완료율과 비교한다. 후반 실패면 해당 overlay 또는 재시작 경계를 본다. 실제 실패와 단계별 비용을 확보한 뒤 해당 오너가 수정한다. [기존 4K 원장](../../nov-20-native-cutover-closeout/tickets/07-product-qualification.md#L329) · [CoverageSave 코드](../../../../crates/quanta-index-kernel/src/update.rs)

### 중앙 검증과 종료 순서

| 항목 | 현재 증거 | 종료 기준 |
| --- | --- | --- |
| Lance 소유 exact 3건 | 잠금 의존성 654개 공급 **VERIFIED**. `07-w1-lance-vendor-owner-exacts-v2` 종료 영수증 없음. | 현재 후보와 바이트 동일한 `lance-core`·`lance-io`를 확인하고 3/3 · exit 0 수거. [공급 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/07-w1-lance-vendor-locked-dev-source-v1.json) · [소유 테스트 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/07-w1-lance-vendor-owner-exacts-v2.json) |
| 실제 ENOSPC·새 프로세스 재오픈 | 첫 시도는 macOS 링크 오류로 본문 0 · exit 101. Apple CLT 재시도 **VERIFIED · 1/1 · exit 0**. | 실제 커널 ENOSPC, 기존 선택 뷰 보존, 동일 operation 복구, 새 프로세스 재오픈 증거를 `07-w1-lance-real-enospc-cold-reopen-v5`에 귀속했다. [중앙 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/07-w1-lance-real-enospc-cold-reopen-v5.json) |
| ANN4K → Product4K Off | 같은 후보의 원 selector 두 개 **NOT_RUN**. | 기존 중앙 경로로 직렬 실행하고 각각 1/1 · exit 0을 수거. 동일 clean SHA·resolver와 공통 잠금, 원 4,096×64/Q64/K10 입력, 필터별 Recall@10 ≥0.95·빈 구간, 1,200초 안의 materialization·overlay close·두 차례 재시작을 확인. [실행 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/07-w2-original-ann4k-product4k-off-v7.json) |

**인계 산출물.** 실제 후속 배치 회귀와 W1·W2 결과를 검토 가능한 격리 커밋에 결속한다. 후계가 필요하면 바뀐 소스·입력과 영향받는 검증을 다시 결속한다. 중앙 결과가 모두 확인되면 격리 SHA·tree, 실제 본문 수·exit, 공유 Semantic 변경과 겹치는 함수 목록을 합류 오너에게 인계한다. 후보 저장소 제품 승격은 별도 결정이며, 선택 시 `with_qualified_memory_uri_candidate`에 staging·sealed read·maintenance 권위, range count·누적 byte 한도와 read-memory lease를 연결한다. [E07-3 범위](../../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/07-semantic-runtime.md#dec07-e07-current-code)

## 수용 계약

1. query와 seal에서 첫 typed 실패·원 deadline/cancel을 vendor 작업에 전달한다. 마지막 실제 작업이 끝날 때까지 pin·예약·scratch·private session을 보유하고 한 번 반환한다. late 결과의 채택·부분 view 게시를 막는다. Seal은 write/index/row-attestation과 fileset/단일 FD 비용·무결성 검증을 거쳐 기존 CAS를 사용한다. CANCEL/ENOSPC, 손상·외래 row, 후보 정상 복귀 및 종료 뒤 재접근을 기존 소유 반례로 검증한다.
2. 기존 Off/Record runner의 원 selector·argv를 유지하고 공통 잠금, 1 GiB Record trace 한도, clean SHA·입력·exit·terminal 순서를 결속한다. admission wait와 제품 watchdog의 원 계약을 대조한다. vendor 종료·정산을 증명한 한 후보에서 기존 ANN4K Off → Product4K Off를 직렬로 실행한다. Off의 실제 첫 실패만 Record로 비용 위치를 수거한다.
3. 과거 Product4K는 4,096 Source 게시 후 1,200초 시점에 owner 완료 3,077개로 실패했다. 최초 병목을 찾을 때 `BuildPrepare`·`SemanticPrepare`·`CoverageSave`·lock wait 및 owner 완료율을 계측하고 phase 중복 시간을 합산하지 않는다. 원 watchdog과 4,096코퍼스를 유지해 materialization·overlay close·두 번째 재시작까지 확인한다. ANN4K는 원 `4,096×64/Q64/K10` 입력·resolver에서 독립 exact 대비 필터별 Recall@10 **≥0.95**와 빈 구간을 판정한다.
4. **종료.** 물리 시작/중단/최종 종료/반환과 부분 성공 0을 flat/IVF·seal에서 확인한다. 동일 소스·부하·입력에서 ANN4K와 Product4K Off 각 1/1 및 exit 0을 확인한다. 과거 PREFIX4K·Record 결과는 각각의 원 입력에 귀속한다. [07.5 제품 자격](../../nov-20-native-cutover-closeout/tickets/07-product-qualification.md#L323) · [S Semantic 원장](../../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/07-semantic-runtime.md)
