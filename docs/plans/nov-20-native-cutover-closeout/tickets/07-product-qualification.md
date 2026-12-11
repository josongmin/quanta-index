# 07 · 최종 후보의 SDK60·Large·ANN·Hybrid·E07

**현행 수용.** 최종 후보의 공개 검색 골든과 깨끗한 호스트의 Off·Mixed 및 기준본 5쌍 비교가 남았다. ANN4K와 Product4K Off의 현행 상태는 중앙 07에서 추적한다. 서명 설치에는 고정 S·Q와 CURRENT intake가 필요하다. [중앙 07 잔여](../../dec-8-index-closeout/REMAINING.md#semantic-validation) · [Lexical 이력](#native-lexical-rca) · [P07 설치 판정](../../dec-8-index-closeout/EVIDENCE.md#q-inc03)

### ANN 재시작 후속 실행

11월 22일 Root NoFeatures Nextest `205c7073-80e6-4be6-8430-35884fede51a`에서 JSON·훈련 하한은 **2/2 PASS**, 4K 재시작은 첫 제품 `SourceAdvance`의 30초 요청에서 **FAILED**였다. Lexical `BuildPrepare`에서 취소됐고 임베딩·재시작·Recall 본문은 실행되지 않았다. 앞선 B의 4K 제한과 첫 실패 단계는 각 실행에 귀속한다. [기존 실패와 다음 진단 조건](../../nov-21-bugbash-source-advance-4k/04-product-acceptance.md#가장-먼저-실패한-경계로-분기) · [당시 원장](../../../ARCHIVE-INDEX.md#2026-12-12-r09-product-qualification-summaries)

**홀드아웃 입력 파서 정책 수리 · Q `de740b8eb`.** 코퍼스 manifest는 공용 closed-record codec을 사용하고, 실제 peer 설정 읽기는 추가 설정 키를 허용하면서 소켓·state root 중복과 누락을 거절한다. 기존 및 변경 codec을 각각 격리 Rust로 실행해 동일 회귀 3/3과 보존된 **12개 actual manifest × 8,197파일** 파싱을 확인했다. 두 소스의 금지 derive는 0건이다. 실제 SDK seed 및 전체 Cargo 타깃은 **NOT_RUN**이다. [코퍼스 manifest](../../../../crates/quanta-index-searchd-harness/src/scale/native_index/corpus.rs#L422) · [peer 설정](../../../../benchmarks/retrieval/src/native_file_runtime.rs#L166)

**SDK seed 설정 고정 · Q `3ff163bc1`.** 기존 seed는 검증 뒤 데몬 기동에 운영 설정 경로를 다시 넘겼다. 현행 seed는 SHA를 검사한 64 KiB 이내의 일반 파일 바이트를 전용 0600 파일에 기록하고, 첫 기동과 재시작에 같은 파일을 사용한다. 원 경로·digest는 F 인수 입력으로 유지하며 원 경로의 심볼릭 링크나 크기 초과를 거절한다. 실제 Rust 설정 함수의 격리 재현에서 동일 바이트 심볼릭 링크는 수정 전 **exit 101**, 수정 후 스냅샷 보존·64 KiB 초과 거절까지 **exit 0**이다. Harness exact와 Linux SDK seed는 **NOT_RUN**이다. [설정 고정 코드](../../../../crates/quanta-index-searchd-harness/src/scale/native_index/corpus.rs#L86)

**Layered Text와 Semantic 공용 캡처 연결 · Q `84983f88e`.** `native_corpus`는 `--text-layout segmented-layered-v2`와 서명 설치의 외부 Semantic 설정을 같은 원본 SDK 호출에서 받을 수 있다. 외부 설정의 Text layout·kind/schema/format·admission policy를 요청의 Text profile과 대조한 뒤 기존 Source·Text·Semantic profile을 한 번 게시한다. 설정이 다르면 출력 경로·데몬·상태를 만들기 전에 거절한다. 기존 `segmented-full-v1`은 격리 Core 대상으로 유지한다. SDK60의 Work·파일 한도는 동일하다. Rust 집중 본문 `native_index::corpus::tests::layered_text_semantic_config_is_bound_before_corpus_side_effects`와 실제 서명 SDK 캡처는 **NOT_RUN**이다. [공용 입장](../../../../crates/quanta-index-searchd-harness/src/scale/native_index/corpus.rs#L876) · [집중 회귀](../../../../crates/quanta-index-searchd-harness/src/scale/native_index/corpus.rs#L1574)

기존 준비 목록의 **12개 저장소·200질의**를 실물로 확인했다. 목록 범위는 검증 전 Source·질의 팩이며 SDK·qrels·제품 완료 플래그는 모두 `false`다. 동일 서명 설치에서 성공한 `capture_view`를 얻은 뒤 두 독립 블라인드 심사와 기존 재정 절차를 실행한다. [보존된 준비 입력](</Volumes/Extreme SSD 1/build-cache/repoqa-f-eval-git-ll7r_mmy/native-review-input-v1/prepared-inputs.json>)

**현행 홀드아웃 입력 대조.** 12개 조합의 준비 JSON **72/72**를 실제 SHA-256으로 확인했다. 각 suite·query pack·SDK 파일 manifest의 커밋 및 파일 목록이 일치한다. 질의는 용도 104개, 식별자·무정답·hard negative 각 32개다. 보존 q20의 88개 질의에서 원문·SDK 변환문 **176개**를 모두 재해시하고, 준비 질의 200개에 현행 정규화와 5-gram Jaccard 0.8 기준을 적용했다. q20과의 겹침 및 준비 질의끼리의 근접 중복은 각각 **0건**이다. 전체 DEV123 split과 독립 qrels는 여전히 필요하다. [준비 목록](</Volumes/Extreme SSD 1/build-cache/repoqa-f-eval-git-ll7r_mmy/native-review-input-v1/prepared-inputs.json>) · [q20 보존 입력](</Volumes/Extreme SSD 1/build-cache/repoqa-f-eval-git-ll7r_mmy/retained-q20-inputs.json>)

**07.2 family 공급 인수.** 기존 D 설치 readback의 `native_q_family_approvals[family_id]`를 각 family의 관리형 실행 계획 `signed_install_approval`에 연결한다. family마다 실제 Q 선택·BOOT·설정이 필요하고, 12개 모두 같은 서명 S 세대·릴리스·Q ELF·판정 정책으로 캡처한다. 서명 실행기 회귀 **18/18**이며 현행 후보의 승인 실물·SDK capture·독립 qrels와 Hybrid 대 lexical 판정은 **NOT_RUN**이다. [기존 D 공급과 입장](03-signed-published-cp2.md#기존-root-재개와-승인-검증--11월-22일)

family마다 동일 출하 Q ELF로 새 상태 루트에 `native_corpus` SDK seed를 실행하고 성공한 `capture_view`를 고정한다. 데몬 종료 뒤 기존 `select-native-state` → `install-native`로 BOOT와 선택을 만든다. 이 선택과 설정으로 D에 서명을 요청하고 기동한 뒤 실제 F 캡처를 수행한다. [기존 BOOT·설치 절차](../../../operator/state-cutover-runbook.md#native-selection-and-restart-2026-10-14)

**SDK seed 입장 입력.** 각 family의 원본은 8,197파일과 약 45.8 MB이며 최대 단일 파일은 954,360 B다. 이 값은 30,000파일 및 512 MiB 입장의 원본 크기 범위에 든다. 실제 누적 Work와 실행 시간은 SDK에서 판정한다. Native 데몬은 family 설정의 `semantic.provider.kind=local_code`에서 Jina 768 loopback 주소·manifest SHA·egress를 읽는다. 현행 준비 목록의 SDK source manifest·smoke query는 각각 12/12 실재한다. 확인한 로컬 native_corpus는 macOS arm64이며, 승인 Linux native_corpus 바이너리·SHA, Jina 768 Linux 모델 manifest·health 결과, family 설정이 아직 공급되지 않았다. signed seed·capture_view는 **NOT_RUN**이다. 현행 Q의 캡처·판정·소스 폐쇄 Python **204/204 · exit 0**을 확인했다. [실제 Native provider 조립](../../../../crates/quanta-index-searchd-runtime/src/native_product.rs#L1739)

**11월 22일 제품 실행 인계.** TEXT의 기존 경로 계측 후보는 원 Caddy·etcd Record를 통과했고, 같은 release daemon으로 Large 4,096파일과 두 OS 재시작을 확인했다. 당시 strict quiet Off는 입장 전 거절됐고, 이 기록의 동결본은 구 후보에 귀속한다. 최종 후보의 07.3/07.4와 독립 Hybrid는 **NOT_RUN**이다. 같은 후보에는 원 30,000파일·512 MiB·R/W/M 각 100만·SDK60을 적용한다. B는 07.5의 whole SDK timeout 수리와 ANN4K 비교를 기존 실행기에 유지하고, D는 07.1에 같은 Linux 설치를 공급한다. [TEXT 동결 Record와 Large](../../nov-12-native-cutover/tickets/NC-TEXT-build-final.md#current-nc-text-acceptance) · [B 제품 4K](../../nov-21-bugbash-source-advance-4k/04-product-acceptance.md)

**11월 22일 품질 판정 입력 결속 수리.** Q `bd0e54ec0`은 같은 파일을 정책과 심사 영수증으로 참조할 때 후속 SHA가 선행 SHA를 덮지 못하도록 고정한다. Git·서명 설치·릴리스 트리 확인 뒤 코호트, 정책·심사 입력, v1 설정 별칭과 각 설치 선택의 경로와 digest를 다시 확인한다. 수정 전 새 회귀 **5 FAIL**, 수정 후 판정기·CLI·Native 증거·holdout review **354/354 · exit 0**이다. 독립 SDK·qrels 실측은 **NOT_RUN**이다. [판정기](../../../../tools/benchmark/retrieval/native_file_decision.py#L507) · [회귀](../../../../tools/ci/tests/test_native_file_decision.py#L346)

**07.6 서명 품질 판정 입력 · Q `88897cc7d`·`11cc2785d`.** 서명 판정은 `--native-reviewed-labels`로 각 family의 `native-file-review-source/v1` manifest를 받는다. 기존 준비기와 같은 SDK view에서 lexical·Hybrid·ANN의 후보를 재구성하고, 두 원본 리뷰와 재정 양식을 검증한 뒤 qrels를 다시 계산한다. 제출된 원본의 digest와 경로도 종료 직전에 재검증한다. ANN 전용 후보의 누락은 수리 전 **1 FAIL**, 수리 후 판정·CLI·Native evidence·holdout review **360/360 VERIFIED**다. 실제 서명 SDK 캡처·독립 심사·Hybrid 우위는 **NOT_RUN**이다. [원본 입력 계약](../../../../tools/benchmark/retrieval/README.md#review-preparation-and-repository-scheduling) · [양식과 qrels 재생](../../../../tools/benchmark/retrieval/holdout_review.py#L633)

**16:02 KST 현행 제품 입장.** Q `74f751c70`의 제품 본문은 **NOT_RUN**이다. 기존 B는 Worker와 Kernel의 Catalog 상태 조회 중복을 줄이는 중이며, 마지막 whole SDK 결과는 materialization **FAILED · exit 100**이다. Caddy·etcd Record와 Large 두 OS 재시작의 PASS는 이전 동결 입력에 귀속한다. 15:58 KST 호스트 1분 부하 **105.36 / 상한 8**에서 quiet Off는 입장할 수 없다. 같은 후보의 서명 설치·복구와 실제 SDK 캡처·독립 qrels가 확보되면 기존 TEXT·D·F-EVAL의 결과를 인수한다. [B 수리](../../nov-21-bugbash-source-advance-4k/04-product-acceptance.md) · [공용 실행표](LANES.md#현행-구현과-수용-순서)

**16:10 KST D 공급 입장 기록.** 유휴 Cargo 중간물 보관·회수 뒤 내부 가용은 **28.21 GiB / D3 재캡처 필요 51.10 GiB**, 공개 복구 VM 기준은 **53.48 GiB**다. 외장 SSD 가용 **56.35 GiB / 필요 51.23 GiB**이지만 내부 입장은 여전히 부족하다. 현행 D3 S/Q·ELF·서명 공급은 **BLOCKED**, 03.6 세 복구 본문은 **NOT_RUN · 0/3**이다. 이 값은 D의 16:10 측정이며 07 제품 본문을 대체하지 않는다. [D 원장](03-signed-published-cp2.md#기존-root-재개와-승인-검증--11월-22일)

**15:26 KST Root 코드 합류와 실측 입장.** Q `1277bc645f6c`에 품질 판정 경로 검증과 미사용 Lindera 제거를 합쳤다. Python 집중 **349/349 · exit 0**이며 퇴역 이관 본문은 [06](06-tantivy-retirement.md)의 동일 후보 증거가 필요하다. 원 quiet-host 사전검사는 Rust 13개와 1분 부하 **36.80 / 상한 8**에서 거절됐다. Caddy·etcd SDK60과 Large 두 재시작의 이 후보 본문은 **NOT_RUN**이다. S/Q 동결 실물 유실과 재캡처 공간 부족으로 서명 설치는 **BLOCKED**, 설치 복구 **0/3**과 독립 블라인드 SDK 품질 판정은 **NOT_RUN**이다. [실행 인계](LANES.md#현행-구현과-수용-순서) · [CURRENT 설치](03-signed-published-cp2.md)

**잔여 인계 · 11월 22일 01:34 KST.** 최종 설치 전에 기존 D 서명 입력, TEXT quiet-host 및 원 코퍼스, B ANN4K/whole SDK 원 oracle, F-EVAL 독립 심사를 각 오너가 병렬 준비한다. 이미 있는 서명 소비·벤치 코드와 동결 R56/ANN 결과를 각 범위에서 인수한다. 현행 06.4 후보의 SDK60/Large·signed Hybrid·ANN·Mixed/E07·두 비교 기준 실행과 원 영수증이 남았다. [레인별 검수](LANES.md#지금-병렬로-준비할-작업)

**담당** 기존 TEXT와 B는 생산·벤치, D는 설치 신원 공급, F는 실제 설치 증거 소비·품질/성능 통합. **상태** R56 `segmented-full-v1`과 후속 shared-case `segmented-layered-v2`는 각각 같은 데몬에서 두 Record와 Large를 통과했다. 최종 퇴역 후보의 제품 수용은 **NOT_RUN**이다.

**Record·Large 인수 신원.** R56은 데몬 `d214a1d513fc…`와 `segmented-full-v1`이다. Large의 전후 입장에서 동일 데몬·SDK 도구와 Record terminal·validator manifest의 SHA가 일치한다. shared-case V2는 데몬 `43072380a7cb…`와 `segmented-layered-v2`이며 V2 Record·Large의 동결 입력도 일치한다. 두 코호트는 각각 해당 layout의 결과로 인수한다. 같은 서명 설치의 Semantic 결합 및 quiet Off는 별도 실행이 필요하다. [R56 Record 원 terminal](</Users/songmin/Library/Caches/quanta-index/native-sdk-caddy/closeout-20261117-o2gex5bs/release-main-56-p0-segmented/record-status.json>) · [R56 Large](</Volumes/Extreme SSD 1/build-cache/r56-driver.5k_evgeu/large-summary.json>) · [shared-case V2 Record](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-shared-case.ArZMh8/release/record-status.json>) · [shared-case V2 Large](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-shared-case.ArZMh8/large-v2.is25udy9/result.json>)

05:48 KST 후속 V2 집중 회귀 `release-cohort.sjb9vswk`는 D recovery의 테스트 오류형 불일치로 **FAILED · E0308 · exit 101 · 본문 0**이다. Root가 [기존 D 테스트 helper](03-signed-published-cp2.md)의 오류형을 교정했다. 기존 TEXT 오너가 수리를 포함한 동결본의 집중 Rust 회귀를 인수한다. [원 집중 로그](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-shared-case.ArZMh8/focused-nextest.log>)

05:54 KST 기존 TEXT의 Layered UDS `c5204948-cfcd-40e7-acf1-67e456116a60`은 **2 PASS · 1 FAIL**이다. 이전 Exact view 경로가 먼저 통과했다. 새 view에서 공개 path 오름차순의 첫 행인 `Renamed.rs` 대신 fixture가 `a.rs`를 기대했다. 기존 오너가 기대 배열 순서 한 줄을 수정했다. 후속 delete·repack·restart 단언까지 실행하는 재검증이 필요하다. [원 본문](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-shared-case.ArZMh8/layered-uds-nextest.log>)

05:59 KST 기존 TEXT의 Lexical/Kernel 집중 실행은 **30 PASS · 1 FAIL**이다. `segmented_full_unanchored_and_regex_use_pinned_document_tables`에서 `ResourceLimited`가 발생했다. 코드에서 fixture의 일반 질의 예산 **1,000,000 B**와 Regex 엔진·준비 고정 청구 **15,782,912 B**의 불일치를 확인했다. 원 로그에는 NOT과 Regex 중 어느 단계에서 처음 거절됐는지 없다. 기존 TEXT 오너의 fixture와 실행을 인수한다. [원 집중 본문](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-shared-case.ArZMh8/text-kernel-unit-nextest.log>) · [Regex 예산 코드](../../../../crates/quanta-index-lexical/src/native/text_regex.rs#L63)

기존 TEXT 작성자가 일반 예산의 Regex 거절 단언을 추가하고 이 fixture의 성공·손상 확인에만 별도 **32 MiB** 예산을 부여했다. 코드 합류를 확인했으며 수정 본문은 **NOT_RUN**이다. [수리된 fixture](../../../../crates/quanta-index-lexical/src/native/text.rs#L1525)

06:18 KST 정렬 fixture 수리본의 정확한 Layered UDS 재실행 `02ea5dab-03bf-4e36-a315-8593f7e0052b`은 **VERIFIED · 1/1 · exit 0 · 6.695초**다. 기존 두 PASS와 동일 selector 그룹의 이전 결과를 인수했다. [Text 오너의 원 terminal](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-shared-case.ArZMh8/case-uds-retry.log>)

06:25 KST 별도 Regex 예산 fixture 재실행 `24869882-025c-4a0d-9776-81d32c8f042b`는 **VERIFIED · 1/1 · exit 0**이다. 선행 30 PASS는 그 선택과 입력 범위에서 유지한다. [Text 오너의 원 terminal](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-shared-case.ArZMh8/regex-unit-retry.log>)

07:24 KST 기존 Text Path census 후보의 실제 제품 회귀 **6/6 · exit 0**을 인수했다. G1 Path-only, V2 본문 파티션 없는 경로, split·compaction, rename·재시작 및 4,096파일·두 OS 재시작 Large를 실행했다. Large는 **118.283초**다. [현행 Text 제품 회귀](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-path-census.jwvgi717/path-regressions.a0dxuj4o/runtime-nextest.log>)

## 먼저 작성할 Hybrid 코드

<a id="signed-install-intake"></a>

- [ ] **07.1** **선행 입력** D 오너에게서 승인 Q ELF·설치 선택·Native BOOT·config/policy를 함께 인증하는 기존 계약과 검증 결과를 인수한다. 현재 peer 및 선택 일치 검사는 그 계약의 소비 기반으로 재사용한다.

**07.1 공개 VM 검증 · 11월 22일 16:04 KST.** 같은 설치의 보호된 배포 공개키로 D의 Native Q 승인 서명을 확인한다. 공개 03.6·CP2는 이 승인과 같은 S 설치·Q ELF를 사용한다. 격리 Linux의 정상 서명 및 거절 2건은 통과했다. 현행 D3 공급과 실제 07.1 발행은 **BLOCKED**다. [Root 인계와 승인 검증](03-signed-published-cp2.md#기존-root-재개와-승인-검증--11월-22일)

**07.1 D3 공급 상태 · 11월 22일 15:28 KST.** 유실 후보의 재캡처 복구 제어는 검증됐다. 내부 용량 기준에 미달해 현행 S/Q 재캡처와 D3 ELF 공급이 **BLOCKED**다. 같은 서명 설치에 결속한 Q 선택·Native BOOT·config/policy 검증 출력은 공급 대기 상태다. [현행 공급 제어와 입장](03-signed-published-cp2.md#현행-d3-재캡처-복구--11월-22일)

**07.1 직접 서명 입장 · 04:12 KST.** CURRENT 직접 서명도 기존 D 재개기가 현행 Source에 고정한 승인 요청과 공용 네 역할 빌드 영수증을 검증한 뒤 스테이지를 준비한다. 기존 승인 선택·BOOT·config/policy 발행은 D3 ELF와 동결 S/Q 공급을 기다린다. [03 제어 회귀](03-signed-published-cp2.md#current-소실재개서명-수리--2026-11-22)

**07.1 입장 감사 · 2026-11-22.** D 재개기와 서명기는 동일한 CURRENT 핀에서 provenance와 D3 파일 해시를 확인한 뒤 승인 요청을 처리한다. 공개 VM도 같은 intake의 서명 readback과 Q ELF를 대조한다. 현행 D3 ELF와 승인 요청이 필요한 07.1 발행은 **BLOCKED**다. [CURRENT 입장 감사](03-signed-published-cp2.md#current-소실재개서명-수리--2026-11-22) · [서명 입장](</Users/songmin/Library/Application Support/semantica-codegraph-v2/recovery/p07-runtime-closeout-20261109-01a183c0/feature-on-retry-linux-main-f82f0ca721d3/sdk-structural/rr-internal-controller/published-current-20261115/sign-installed.py:58>)

**07.1 발행·소비 코드 · 2026-11-21 21:50 KST.** 기존 D 서명기는 `P07_NATIVE_Q_APPROVAL_REQUEST`로 승인 요청의 정상 절대 경로를 받는다. 요청은 `deployment_root`, `selection_path`, `selection_sha256`, `decision_policy_path`, `decision_policy_sha256`를 지정한다. Root가 검증한 Native ELF와 launcher의 선택·BOOT 실물 검증을 사용해 기존 배포 키로 같은 active generation·manifest에 서명한다. 실제 게시된 active bytes를 대조한 뒤 readback의 `native_q_approval`을 공급한다. F의 선택된 관리형 캡처 plan `schema_version=2`는 이 값을 `signed_install_approval`로 받아 캡처 입장, 게시 직전, 재생에서 현재 보호된 설치 키·manifest와 대조한다. 승인 요청과 현행 설치는 **BLOCKED**, 실제 Linux 발행·캡처는 **NOT_RUN**이다. [D 승인 발행](</Users/songmin/Library/Application Support/semantica-codegraph-v2/recovery/p07-runtime-closeout-20261109-01a183c0/feature-on-retry-linux-main-f82f0ca721d3/sdk-structural/rr-internal-controller/published-current-20261115/guest_prepare_installed.py:50>) · [승인 검증](../../../../tools/deployment/native_release_approval.py#L146) · [F 관리형 진입](../../../../tools/benchmark/native_file_capture.py#L266)

**07.1 서명 재시도 · 2026-11-21 22:33 KST.** 서명기는 동결 Q 오너의 선택·정책 해시 검사를 스테이지와 볼륨 준비 전에 호출한다. 게스트는 동일 검사와 실제 선택 파서를 사용해 BOOT 앞뒤를 확인한다. 교체된 정책은 볼륨 조회 전에 거절되고 요청과 실물이 일치하면 같은 설치 단계에 재진입한다. Q launcher·승인·캡처·판정 로컬 회귀는 **266 PASS · Linux 전용 4 SKIP · exit 0**이다. 승인 회귀는 실제 선택 파서와 잠금을 사용하고 searchd 프로세스 실행은 테스트 대역으로 제어한다. **07.1 발행 BLOCKED · Linux BOOT·signed capture NOT_RUN**이다. [Q 승인 입력 검사](../../../../tools/deployment/native_release_approval.py#L93) · [D 실행 입장](</Users/songmin/Library/Application Support/semantica-codegraph-v2/recovery/p07-runtime-closeout-20261109-01a183c0/feature-on-retry-linux-main-f82f0ca721d3/sdk-structural/rr-internal-controller/published-current-20261115/sign-installed.py>)

**07.1 현행 서명 입장 · 2026-11-22.** 기존 D 재개기는 완료한 공급의 Q 영수증에 요청을 대조한 뒤 현행 Source에 고정한다. 고정 전에 서명 볼륨 경로 충돌, 실제 선택 ELF·Native config SHA, BOOT 입력 형식과 정책 SHA를 기존 launcher와 대조한다. 잘못된 요청은 고정 전에 거절해 수정한 요청으로 재진입할 수 있다. 제어 회귀 **212/212**, Q 승인 회귀 **5/5**를 통과했다. 요청이 없으면 `WAITING_CURRENT_NATIVE_Q_APPROVAL_REQUEST`에서 멈추고 동일 빌드의 서명을 재개할 수 있다. 서명기는 실제 Q ELF와 선택·정책 SHA를 기존 서명 볼륨 준비 전에 확인한다. 현행 03.6은 같은 서명 readback을 요구한다. **07.1 발행 BLOCKED · Linux BOOT·복구 본문 NOT_RUN.** [서명 오너](</Users/songmin/Library/Application Support/semantica-codegraph-v2/recovery/p07-runtime-closeout-20261109-01a183c0/feature-on-retry-linux-main-f82f0ca721d3/sdk-structural/rr-internal-controller/published-current-20261115/sign-installed.py:43>) · [03.6 기존 실행 계약](03-signed-published-cp2.md)

**07.1 재개 결속 · 23:26 KST.** 기존 D 재개기는 서명 준비 전에 요청을 현행 Source에 고정한다. 프로세스 교체 뒤에도 고정한 승인 요청이 필요하고, 다른 요청·미승인 설치·다른 Q ELF를 거절한다. F 검증기는 실제 설치의 trust 디렉터리 체인과 열어 본 파일의 신원을 확인한다. 기존 F 최종 게시 검사는 정책·ELF·설치 교체 시 게시를 거절한다. [D 요청 고정](</Users/songmin/Library/Application Support/semantica-codegraph-v2/recovery/p07-runtime-closeout-20261109-01a183c0/feature-on-retry-linux-main-f82f0ca721d3/sdk-structural/rr-internal-controller/resume-published-with-source-lease.py>) · [Q 설치 신뢰 검증](../../../../tools/deployment/native_release_approval.py#L103)

**D 설치 신원 결속 · 2026-11-21 20:58 KST.** 기존 D 서명 성공 기록은 실제 active-generation·release manifest 및 원 설치 readback SHA를 고정한다. VM과 signed SDK가 같은 설치 신원을 검증한다. [서명 기록 수리와 실측 입장 상태](03-signed-published-cp2.md)

- [ ] **07.2** **F 작성 범위** 기존 `native_file_runtime` → `native_file_capture` → `native_file_decision`에서 실제 Linux peer와 승인 선택·root·BOOT·config·policy·runner·capture를 같은 설치에 결속한다. 공개 SDK 동일 view·lexical pool·RunStore·replay 판정은 기존 구현을 사용한다. 기존 capture/decision 회귀에서 정상 증거와 누락·foreign·이전 또는 교체된 증거의 typed 거절을 확인한다. [실제 peer](../../../../benchmarks/retrieval/src/native_file_runtime.rs) · [capture](../../../../tools/benchmark/native_file_capture.py#L463) · [decision](../../../../tools/benchmark/retrieval/native_file_decision.py#L131) · [F 설치 결속](../../nov-12-native-cutover/tickets/NC-F-integration.md#f-code-1--hybrid-설치본-결속)

BOOT operation의 boolean epoch와 다른 root에 결속된 selection을 각각 재현했다. 기존 JSON 정규화로 wire 타입을 보존하고, selection 검증 오류는 `NativeDecisionError`로 전달해 CLI exit 2로 거절한다. capture·cohort·decision·CLI·composite binding 회귀 **112/112 VERIFIED**. 승인 Linux 설치본의 실측은 **NOT_RUN**이다.

**07.1/07.2 공급 인수 · 2026-11-21 01:27 KST.** F의 공용 `exit_code` 타입 수리와 RunStore·capture/decision 제어는 관련 Python **383/383 · exit 0**을 실제 확인했다. `python3.12 -B run-caller-current-published-20261115.py --ordinary-symbol-borrow-successor --inspect-source-loss-preimages`는 exit 0이며 `PHYSICAL_SOURCE_MISSING`, manifest SHA256 `32e05a6b70611ea616b43d5bdf2565da3cccab2cbf0214fd931f79275fb3f13c`를 재확인했다. 내부 capture pool은 **5,548,941,312 B · 0.2781%**, 원 50 GiB 및 2.75% 조건에서 exit 75다. Root Q PID 18183은 별도 관측에서 **4,625,936,384 / 54,868,499,559 B**, `WAITING_CAPACITY`다. `just target-gc --dry-run --json`은 회수 0 B였으며 `python3.12 -B quanta_build_cli.py gc --dry-run --max-lanes 12 --json`은 nonempty 정리 가능 lane 0개, 고아 후보 294곳의 target namespace도 모두 부재했다.

기존 Root 큐에서 Q 선행 본문과 용량 조건을 충족한 뒤 위 manifest를 실행 직전에 재확인하고 기존 supersession·capture·review·pin을 사용한다. D는 동일 후보의 승인 Q ELF SHA·선택 파일 SHA/root·Native BOOT 영수증·config/policy를 함께 인증한 원 검증 출력을 공급한다. 현재 원 입력 보관·재캡처, Native ELF·서명 생성 및 실제 Hybrid 본문은 **NOT_RUN**이고 공급은 **BLOCKED**다. S 네 역할의 기존 서명 및 old-Q 참조 ELF는 각자의 기존 범위로 인수한다. [공개 설치 재개 조건](03-signed-published-cp2.md) · [서명 책임 범위](../../nov-12-native-cutover/tickets/NC-F-integration.md#f-code-1--hybrid-설치본-결속)

**07.2 결속 회귀 수리 · 2026-11-21.** RunStore 승격·도메인 재생·프로필 게시·소비에 같은 레코드 digest를 전달한다. Native capture와 replay는 봉인 SHA·크기를 실제 읽은 바이트에 결속하고 게시 직전에 입력을 재확인한다. 품질 판정은 capture와 채점 입력을 같은 바이트에 결속하며, 실제 `runtime_binding.command`가 섞인 코호트를 거절한다. `uv run --frozen --offline --extra dev python -B -m pytest -q -p no:cacheprovider`의 통합 RunStore·Native 재생 **617/617**, `benchctl`·evidence bridge·policy **139/139**, criterion·recorded·retrieval·lexical·pair 생산자 **303/303**이 각각 exit 0이다. 준비된 홀드아웃 12 family·200질의의 입력 파일 SHA 72개를 재확인했다.

`just benchmark-control-contract-local` 첫 실행은 **2,475 통과·5 실패·exit 1**이다. 홀드아웃 proof 목록을 현행 927개 수집 ID와 맞춘 뒤 retrieval proof·source closure·holdout **242/242**, 기존 nextest fixture에 필수 target을 전달한 뒤 nextest/로컬 scope **62/62**가 각각 exit 0이다. Root의 corpus 입력 타입 수리까지 반영해 첫 실행의 원 실패 **5/5·exit 0**을 확인했다. 광역 전체 재실행은 **NOT_RUN**이다.

**07.1 공급 재확인 · 2026-11-21 02:50 KST.** 기존 Root/D에 인계를 요청했다. `post-reboot-9` PID 46003은 입장·본문 0에서 exit 143이고, 후속 `post-reboot-10` PID 18838은 `lexical/WAITING_Q_ADMISSION`, 본문 0이다. 원 Source 조회는 위와 동일한 manifest SHA에서 `PHYSICAL_SOURCE_MISSING`을 반환했다. 실제 재캡처가 쓰는 내부 풀은 **9,381,408,768 B · 0.470%**로 원 기준 미달이다. D의 승인 Native ELF·선택·BOOT·config/policy 원 검증 출력은 **BLOCKED**, 그 출력이 필요한 07.2 서명 Linux 실행은 **NOT_RUN**이다. [Root 선행 큐](01-q-regressions.md#완료-조건)

**07.2 추가 감사와 수리 · 2026-11-21 03:04 KST.** Native 재생은 `pass`인 contract 레코드만 수용한다. 재생 종료와 프로필 게시 직전에 실행 출력의 경로·SHA·크기를 재확인한다. 판정의 family별 경로·raw SHA·크기 및 cohort·policy·설정·source·selection은 동일 RunStore 기록의 결속과 대조한다. v2 `serve-native`는 선택 증거가 필수이며, 계획의 바이너리·config가 선택과 다르면 기동 전에 거절한다. `uv run --frozen --offline --extra dev python -B -m pytest -q -p no:cacheprovider`의 Native capture·cohort·decision·RunStore·CLI·retrieval proof 영향 범위 **797/797·exit 0**, Ruff 및 `git diff --check` exit 0이다. 정상 v2 선택과 변조 거절은 Python fixture 범위다.

동시 관측에서 기존 Root `18838`은 살아 있고 여전히 `lexical/WAITING_Q_ADMISSION`, 본문 0이다. Caller 원본 조회는 같은 SHA에서 `PHYSICAL_SOURCE_MISSING`을 반환했다. D canonical 재캡처 검사 **16,592,183,296 B · 0.832%**, 원 50 GiB·2.75% 미달이다. 승인 Native 빌드 상태·원 로그·서명 영수증은 부재다. **07.1 `BLOCKED` · 07.2 서명 Linux `NOT_RUN`**을 유지한다.

**07.2 입력 읽기 보완 · 2026-11-21 03:13 KST.** 재생은 고정 descriptor에서 봉인 크기를 확인한 뒤 그 길이만 읽고 SHA를 검증한다. 크기가 바뀐 suite/capture의 본문을 읽는 두 사례를 재현했다. 수정 후 같은 크기의 다른 SHA·본문 읽기 전 거절까지 포함해 Native·RunStore·CLI·retrieval proof 영향 범위 Python **800/800·exit 0**이다. 준비 manifest SHA `01ed0e35…`의 12 family에서 실제 SDK 입력 **98,364파일·549,529,919 B**의 목록과 SHA를 전수 대조했다. Root `18838`은 살아 있고 본문 0으로 잠금 대기 중이다. D canonical 재캡처 풀은 **17,298,374,656 B · 0.867%**이며 승인 Native 빌드·서명 공급은 **BLOCKED**다. 이 소스 대조는 SDK 실행 전 입력 검증이다.

**07.2 경로 충돌 수리 · 2026-11-21 03:23 KST.** Native 출력을 프로필 포인터 위치에 두거나 기존 정책을 그 위치에서 읽으면, 이전 게시기가 성공하면서 해당 파일을 덮어썼다. 증거 저장소나 출력을 원 릴리스 아래에 두면 파일을 만든 뒤에야 실패했다. 입장 전에 계획·cohort를 고정하고 RunStore 관리 경로, 원 릴리스 및 Git 소스와 충돌하는 경로를 거절한다. 입장 뒤 실행 직전에도 같은 결속을 대조한다. 충돌 6건의 무쓰기 거절과 독립 `exports/` 정상 게시를 포함해 Python 영향 범위 **807/807·exit 0**, Ruff와 `git diff --check` exit 0이다.

Root `18838`은 살아 있고 `lexical/WAITING_Q_ADMISSION`, 본문 0이다. Caller 조회는 기존 SHA에서 `PHYSICAL_SOURCE_MISSING`, D canonical 재캡처 풀은 **16,087,412,736 B · 0.806%**다. 승인 Q ELF·선택·BOOT·config/policy를 묶은 서명 공급이 확인될 때까지 07.1은 **BLOCKED**, 실제 07.2 서명 Linux는 **NOT_RUN**이다.

**07.2 평가·게시 감사 · 2026-11-21 14:30 KST.** 코호트 재생에 앞서 family별 suite·pack·capture·source universe·binding의 SHA-256과 크기를 고정한다. 같은 바이트를 채점하고, 집계 뒤 manifest·경로·바이트를 재검사한다. 릴리스 경로를 검증기에 그대로 넘겨 심볼릭 링크 거절을 유지한다. Native 평가의 출력은 기존 파일이나 평가 중 다른 실행이 만든 파일을 덮어쓰지 않는다. 관리형 캡처는 끊어진 출력 링크를 입장 전에 거절하고, 재생 종료와 프로필 게시 직전에 선언된 입력 경로와 해시를 다시 확인한다. 수정 전 회귀 13건이 실패했고, 수정 후 `test_native_file_capture.py`와 `test_native_file_cohort.py`는 **75/75 VERIFIED · exit 0**이다. [평가기](../../../../tools/benchmark/retrieval/evaluator.py#L4732) · [관리형 캡처](../../../../tools/benchmark/native_file_capture.py#L255)

평가기 수정 뒤 시작한 Python 15개 파일 확대 회귀는 **1,308/1,308 VERIFIED · exit 0**이다. 관리형 캡처 수리까지 적용한 최종본에서 Native·composite binding·benchctl·프로필 게시 8개 테스트 파일의 `-k 'native or replaced_after_domain_replay'` 선택은 **322/322 VERIFIED · exit 0**이다. 변경한 Python 네 파일의 Ruff와 diff 공백 검사도 exit 0이다.

**07.1 공급 재확인 · 2026-11-21 14:34 KST.** [Root Q 49/49](01-q-regressions.md)와 Linux Q ELF `885152ca2b4d…`의 현행 Source 재사용 영수증을 확인했다. 기존 D 설치기는 같은 Source에서 `BUILDING_PAIRED_SEMANTICA_FOUR_ROLE`이며 서명 영수증이 없다. 동일 후보의 승인 설치 선택·Native BOOT·config/policy 검증 출력이 필요한 **07.1은 BLOCKED**, 실제 **07.2 서명 Linux SDK 캡처·재생은 NOT_RUN**이다. [기존 설치 큐](03-signed-published-cp2.md)

**07.2 v2 config 경로 재검증 · 2026-11-21 14:40 KST.** 공유 HEAD `df090e56a72f45bcd676686c9c1d8437f54d83db`에서 선택·BOOT가 유효한 v2 fixture를 사용했다. 코호트의 config 링크만 동일 SHA-256의 다른 경로로 바꾸자 도메인 재생 직후 RunStore 프로필이 게시되고, 독립 품질 판정도 `quality_admit`을 반환했다. 캡처는 기존 plan↔cohort 런타임 검사를 재사용해 실행 후·재생 후·게시 직전에 적용하고, 판정은 완료 전에 family가 가리키는 config 경로를 채점 시점의 경로와 대조한다. 집중 선택 `daemon_config and (input_drift_after_domain_replay or same_bytes_runtime_path_replacement)`은 수정 전 **2 FAIL · exit 1**, 수정 후 **2/2 VERIFIED · exit 0**이다. RunStore 음성 회귀에서 프로필 포인터가 생성되지 않았다. [캡처·재생](../../../../tools/benchmark/native_file_capture.py#L306) · [판정](../../../../tools/benchmark/retrieval/native_file_decision.py#L777)

```sh
uv run --frozen --offline --extra dev python -B -m pytest -q -p no:cacheprovider \
  tools/ci/tests/test_native_file_cohort.py tools/ci/tests/test_native_file_capture.py \
  tools/ci/tests/test_native_file_evidence.py tools/ci/tests/test_native_file_decision.py \
  tools/ci/tests/test_native_file_decision_cli.py tools/ci/tests/test_composite_source_binding.py \
  tools/ci/tests/test_benchctl.py tools/ci/tests/test_benchmark_profile_capture.py \
  -k 'native or replaced_after_domain_replay'
```

동일 제어 회귀 선택의 최종 결과는 **324/324 VERIFIED · exit 0**이다. 변경 Python 네 파일의 Ruff와 diff 공백 검사도 exit 0이다. 14:40 KST 기준 D 원 상태와 재사용 영수증의 동일 Source를 확인했다. Q ELF SHA-256은 `885152ca2b4d851fb17ee87c7df2d36d478c9da3a54acc5174d08c7f6e388da4`이고 설치는 `BUILDING_PAIRED_SEMANTICA_FOUR_ROLE`이다. `signing-status.json`과 `signed-product-receipt.json`이 부재해 동일 후보의 승인 선택/root·Native BOOT·config/policy 공식 출력은 **BLOCKED**이고 실제 Linux peer·SDK 캡처/RunStore 재생은 **NOT_RUN · 본문 0**이다. [기존 D 빌드 단계 이력](03-signed-published-cp2.md#cp2-host-prior-build) (원 `installed-status.json`은 현재 부재)

**07.1 D 검증 · 2026-11-21 14:40 KST.** 당시 `ovl-d7610e1d72244d22fd386e7ad0a36205`의 기존 Linux 볼륨에서 Native Q ELF `885152ca2b4d851fb17ee87c7df2d36d478c9da3a54acc5174d08c7f6e388da4`를 실제 해시로 확인했다. 당시 동결본의 S 서명 검증기와 공개 번들 검증기는 S의 CLI·server·SQL worker·parser worker 네 역할을 인증한다. 승인 Q ELF, Q 선택 digest·root, Native BOOT, Q config/policy를 이 서명 설치에 함께 결속할 계약과 원 검증 결과는 해당 입력에서 확보되지 않았다. Q launcher의 선택 CAS 검사는 Q의 선택 신원을 조회한다. 기존 S의 번들/서명 검증 회귀는 **3/3 · exit 0**이며 정식 P11 운영 입력은 `staged`다. **07.1 BLOCKED · 현행 합동 서명 본문 0 · exit 미발행**을 유지한다. [현행 P07 설치 입력 판정](../../dec-8-index-closeout/EVIDENCE.md#q-inc03) · [S 서명 필드](/Users/songmin/Documents/code-new/semantica-codegraph-v2/tools/daemon_release_manifest/installed_linux_trust_v1.py:47) · [번들 역할](/Users/songmin/Documents/code-new/semantica-codegraph-v2/tools/daemon_release_manifest/product_bundle.py:83) · [Q 선택 검사](../../../../tools/deployment/launcher.py#L779) · [P11 계약](../../../operator/p11-operational-proof.md)

**07.1 설치 입력 감사 · 2026-11-21 16:31 KST.** D의 서명 완료 및 VM 입장에서 게스트가 전송한 선택 manifest·원 빌드 영수증·설치 readback을 함께 검증한다. 기존 Q launcher의 선택·BOOT·config 관련 제어는 로컬 **147 PASS · Linux 전용 4 SKIP · exit 0**이다. **07.1 BLOCKED**다. 기존 서명 오너의 검증 출력에 설치의 active-generation 및 release manifest digest와 **승인 Q ELF·선택 digest/root·Native BOOT·config/policy**가 함께 결속돼야 한다. 현재 서명 payload는 S의 네 실행 역할을 인증한다. [D 설치 검증](03-signed-published-cp2.md) · [서명 필드](</Users/songmin/Documents/code-new/semantica-codegraph-v2/tools/daemon_release_manifest/installed_linux_trust_v1.py:50>) · [Q 선택 검사](../../../../tools/deployment/launcher.py#L791)

**07 종료 감사 · 2026-11-21 15:56 KST.** 앞선 두 감사의 중복을 합친 코드 지적 4건은 현행 RunStore digest 결속, 보관 입력 SHA·크기, 채점 원본 결속, v2 실행 모드 검사 및 후속 입력 경로 회귀에 대응한다. `UV_OFFLINE=1 PYTHONDONTWRITEBYTECODE=1 env -u PYTEST_ADDOPTS uv run --frozen --offline --extra dev just benchmark-control-contract-local` 전체는 **2,611/2,611 VERIFIED · exit 0 · 32분 37초**다. 첫 시도에 추가한 `PYTEST_ADDOPTS`가 제어 증거의 환경 검사에 거절돼 해당 실행을 중단했다. 옵션을 제거한 공식 실행의 결과를 인수한다. 실행 뒤 현행 HEAD `d8a490565`에서 위 8개 파일의 Native·게시 선택 **324/324**, `test_benchmark_policy.py` **14/14**를 다시 확인했다. 두 선택 모두 exit 0이다.

**남은 제품 수용.** Q ELF 공급 이후 기존 D의 private late-peak 진단은 통과했다. 기존 설치기의 exit 137은 retained 수리본으로 전환하기 위한 Root의 종료 기록이다. 후속 `ovl-a8e2aace…` 등록은 기존 잠금과 용량 조건을 기다리며 설치·서명 산출물이 없다. 동일 후보 Q ELF·승인 선택/root·Native BOOT·config/policy 공식 검증 출력 인수 **07.1 BLOCKED**, 해당 출력을 연결한 실제 signed Linux peer·SDK capture·RunStore 재생 **07.2 NOT_RUN · 본문 0**이다. [D 후속 큐](03-signed-published-cp2.md#완료-조건)

**07.2 코드 정적 감사·수리 · 2026-11-21 16:17 KST.** HEAD `d8a490565`의 작업 트리에서 Native peer → `benchctl run` → RunStore 재생·게시 → 판정 호출을 대조했다.

- **P1 수리 완료.** 보관된 정책의 SHA와 실행 기록이 일치해도 다른 코호트의 정책이면 재생이 거절해야 한다. 캡처와 직접 판정에 있던 정책 검증기를 봉인된 정책 바이트로 재생할 때도 사용한다. 프로필 게시, CLI 재생·검증, 판정의 controlled capture 소비가 같은 재생 경계를 지난다. [보관 정책 검증](../../../../tools/benchmark/native_file_capture.py#L517) · [정책 소유자](../../../../tools/benchmark/retrieval/native_file_decision.py#L67)
- **P2 수리 완료.** 게시 재생 직후나 최종 해시 검사 도중 Git 소스 링크가 다른 경로를 가리켜도 게시할 수 있었다. 입장에 사용한 Git·suite·pack·source 문서·release 경로를 실행 명령과 재생에 전달한다. 종료 시 봉인 바이트를 검사한 뒤 선언 경로를 다시 확인한다. 두 교체 사례 모두 프로필 포인터 없이 거절한다. [입력 경로 검사](../../../../tools/benchmark/native_file_capture.py#L312) · [재생 입력](../../../../tools/benchmark/native_file_capture.py#L378)

다른 코호트 정책과 Git 링크 교체 두 시점의 회귀는 수정 전 세 사례에서 각각 거절 실패를 확인했다. 최종 아래 선택은 **327/327 VERIFIED · exit 0**이다. Ruff와 `git diff --check`도 exit 0이다. [실행 안내](../../../../tools/benchmark/retrieval/README.md#explicit-native-file-profile)

```sh
uv run --frozen --offline --extra dev python -B -m pytest -q -p no:cacheprovider \
  tools/ci/tests/test_native_file_cohort.py tools/ci/tests/test_native_file_capture.py \
  tools/ci/tests/test_native_file_evidence.py tools/ci/tests/test_native_file_decision.py \
  tools/ci/tests/test_native_file_decision_cli.py tools/ci/tests/test_composite_source_binding.py \
  tools/ci/tests/test_benchctl.py tools/ci/tests/test_benchmark_profile_capture.py \
  -k 'native or replaced_after_domain_replay'
```

**제품 수용 잔여.** 기존 04 로컬 Offline Custody는 공용 잠금 입장 후 컴파일 중이다. 03의 외장 Linux 실행 입력과 같은 후보의 서명 설치·선택·BOOT·설정/정책 검증 출력 인수는 **BLOCKED**다. 07.2의 실제 서명 Linux SDK 캡처·재생과 독립 홀드아웃 판정은 **NOT_RUN**이다. [D 공급 상태](03-signed-published-cp2.md#완료-조건) · [04 실행 범위](04-maintained-test-migration.md)

**07.1·07.2 소비 인수 상태 · 2026-11-21 16:31 KST.** 기존 D readback의 active generation과 release manifest digest는 S 네 실행 역할의 설치를 검증한다. Q ELF·승인 선택/root·Native BOOT·config/policy까지 묶은 현행 후보의 검증 출력은 공급 원 경로에서 확인되지 않았다. 해당 경로의 서명 상태·영수증·일반/retained 서명 입력이 모두 부재하다. **07.1 BLOCKED**다. F의 기존 정책·경로·RunStore 회귀 원 terminal은 **327/327 · exit 0**이다. 기존 `benchctl run native-file-capture --native-plan … --evidence-root …`와 `benchctl replay <run-id> --evidence-root …` 진입점을 대조했다. D 출력 연결은 **BLOCKED**, 실제 서명 Linux 실행·재생은 **07.2 NOT_RUN · 본문 0**이다. [D 공급](03-signed-published-cp2.md#완료-조건) · [캡처 계약](../../../../tools/benchmark/retrieval/README.md#explicit-native-file-profile)

홀드아웃 입력은 12개 조합·200개 질의까지 준비됐다. 기존 Linux 실행 오너가 같은 Q ELF와 모델·예산 설정을 공급하면, 각 조합의 별도 root·socket에서 `native_corpus`의 Semantic seed를 한 번 실행한다. 성공한 `result.json`의 `capture_view`와 실제 instance ID·config SHA를 cohort v2와 기존 `--native-plan`에 결속한다. `source-ack.json`은 Semantic coverage 전에 기록되므로 캡처 view로 사용할 수 없다. 기존 capture를 보존한 뒤 독립 qrels를 모으고 같은 원본으로 채점한다. Q ELF의 컴파일 증거를 확인했다. 승인된 서명 Linux 설치와 해당 설치의 성공 seed 영수증을 기다리며 실행은 **NOT_RUN**이다. [실제 준비 입력](</Volumes/Extreme SSD 1/build-cache/repoqa-f-eval-git-ll7r_mmy/native-review-input-v1/prepared-inputs.json>) · [캡처 계약](../../../../tools/benchmark/retrieval/README.md#explicit-native-file-profile)

11월 21일 실제 Git fixture의 blind pack에서 `top_k`를 `10`에서 `10.0`으로 바꾸고 원본 바이트 SHA를 갱신했을 때, Python 객체 비교가 이를 원 계약과 같은 값으로 수용했다. Native 재생기는 원본 SHA 검사를 유지하고 JSON 타입을 보존하는 정규화 바이트로 동결 pack을 대조한다. 신규 회귀는 수정 전 **FAILED**, 수정 후 증거·판정·review CLI **330/330 VERIFIED · exit 0**이다. 실제 SDK 홀드아웃 점수는 **NOT_RUN**이다. [동결 pack 결속](../../../../tools/benchmark/retrieval/evaluator.py#L4638) · [거절 회귀](../../../../tools/ci/tests/test_native_file_evidence.py#L1615)

**07.2 동결 입력 보호 · 2026-11-21 20:58 KST.** 관리형 캡처 입장·게시·보관 재생과 단일·코호트 평가 및 품질 판정이 공통 경로 검사를 사용한다. 전체 코호트의 Git·release·입력 파일을 캡처와 RunStore 쓰기에서 보호하고, 평가·판정의 보고서 출력은 해당 입력이 없는 경로에 둔다. 디렉터리 신원을 대조해 대소문자 별칭도 거절한다. 게시와 평가·판정 종료에는 기존 Git 검증기로 동결 commit과 작업 트리 상태를 확인하고, 순환 링크를 입력 오류로 변환한다. [공통 경로 검사](../../../../tools/benchmark/retrieval/native_file_paths.py#L47) · [게시 전 Git 확인](../../../../tools/benchmark/native_file_capture.py#L891) · [운영 안내](../../../../tools/benchmark/retrieval/README.md#explicit-native-file-profile)

**07.1 D 공급 재확인 · 2026-11-21 20:58 KST.** 기존 D 경로에서 서명 상태, 제품 영수증, 일반·retained 설치 입력이 부재하고 외장 볼륨은 미마운트다. D가 같은 후보의 승인 Q ELF·선택/root·Native BOOT·config/policy를 설치 증거에 결속할 때까지 **07.1 BLOCKED**, 실제 서명 Linux SDK 캡처·재생 **07.2 NOT_RUN · 본문 0**이다. [기존 D 서명 부재 이력](03-signed-published-cp2.md#prior-signed-install-failure) (원 `installed-status.json`은 현재 부재)

**회귀 검증.** 아래 선택은 **691/691 VERIFIED · exit 0**이다. 배치에는 실제 임시 Git의 HEAD 변경·대소문자 경로 별칭·출력 상위 경로 교체, 다른 family의 Git·release로의 쓰기, 보관 재생, 세 CLI의 순환 링크 거절이 포함된다. Rust SDK 응답을 대체한 회귀와 실제 Git 검사를 함께 사용했다. Ruff와 `git diff --check`는 exit 0이다.

```sh
PYTHONDONTWRITEBYTECODE=1 uv run --frozen --offline --extra dev python -B -m pytest -q -p no:cacheprovider \
  tools/ci/tests/test_native_file_{capture,cohort,decision,decision_cli,evidence}.py \
  tools/ci/tests/test_{composite_source_binding,benchctl,benchmark_profile_capture}.py \
  tools/ci/tests/test_{benchmark_source_closure,benchmark_policy,holdout_review}.py --tb=short
```

**07.2 게시 순서·CLI 재감사 · 2026-11-21.** 재생 뒤 첫 RunStore 재조회 또는 최종 manifest 검증 도중 실제 Git HEAD가 바뀌면, 이전 경계는 프로필과 캡처 레코드를 둘 다 게시했다. 이제 봉인 manifest와 RunStore 원본을 먼저 재검증하고, 동결 Git을 마지막에 확인한 뒤 캡처 레코드와 프로필을 쓴다. `run`·`validate`·`summarize`·`replay`는 순환 `--evidence-root`를 입력 오류로 반환한다. 6개 재현이 변경 전에 실패했다. 관련 Python 회귀 **333/333 VERIFIED · exit 0**, Ruff와 diff 검사도 통과했다. 관리형 캡처 회귀는 실제 Git과 SDK fixture를 사용했다. [게시 경계](../../../../tools/benchmark/profile_capture.py#L560) · [Native Git 검사](../../../../tools/benchmark/native_file_capture.py#L891) · [CLI 입력 검사](../../../../tools/benchmark/benchctl.py)

```sh
PYTHONDONTWRITEBYTECODE=1 uv run --frozen --offline --extra dev python -B -m pytest -q -p no:cacheprovider \
  tools/ci/tests/test_native_file_capture.py tools/ci/tests/test_benchctl.py \
  tools/ci/tests/test_benchmark_profile_capture.py tools/ci/tests/test_native_file_cohort.py \
  tools/ci/tests/test_native_file_decision.py tools/ci/tests/test_native_file_decision_cli.py --tb=short
```

**07.2 서명 설치 수용 · 2026-11-21.** `--require-signed-install`은 캡처·검증·요약·RunStore 재생에 승인된 v2 실행 계획을 요구한다. 재생은 원 게시 manifest에 기록된 단일 run ID와 digest를 대조한다. 품질 판정은 각 family의 실제 채점 입력과 보관 캡처를 대조하고 동일 active generation·release manifest·Q ELF를 요구한다. 캡처 게시와 서명 판정 직전에 설치를 다시 검증한다. 승인 모듈과 회귀는 벤치마크 소스 봉인 및 공식 로컬 테스트 선택에 포함된다. [운영 안내](../../../../tools/benchmark/retrieval/README.md#explicit-native-file-profile) · [게시 경계](../../../../tools/benchmark/native_file_capture.py#L946) · [품질 판정 경계](../../../../tools/benchmark/retrieval/native_file_decision.py#L879) · [테스트 등록](../../../../tools/ci/test-authority.toml#L688)

**집중 회귀.** `d8a490565e6f` 기반 작업 트리에서 아래 선택은 **391/391 VERIFIED · exit 0**이다. 서명 검증은 테스트 키와 설치 fixture로 검사했다. 첫 실행에서 실제 프로듀서의 비정상 종료와 SIGTERM 회귀 두 건이 호스트 부하 중 1초 제한에 걸렸다. 타임아웃 회귀에만 1초 제한을 두고 비정상 종료 코드를 `7`로 검증한 뒤 전체 선택을 다시 통과했다. Ruff, 테스트 등록 검사, `git diff --check`도 통과했다.

```sh
PYTHONDONTWRITEBYTECODE=1 uv run --frozen --offline --no-sync --extra dev python -B -m pytest -q -p no:cacheprovider \
  tools/ci/tests/test_benchctl.py tools/ci/tests/test_native_file_capture.py \
  tools/ci/tests/test_native_file_decision.py tools/ci/tests/test_native_file_decision_cli.py \
  tools/ci/tests/test_native_release_approval.py tools/ci/tests/test_benchmark_profile_capture.py \
  tools/ci/tests/test_benchmark_source_closure.py --tb=short
```

**제품 실행 잔여 · 23:26 KST.** 기존 D 재개는 프로세스 교체 후에도 Source에 고정된 Q 승인 요청을 검증한다. 재마운트된 기존 Q 동결본에는 승인 모듈과 D3 수리가 반영되지 않았다. 현행 S/Q 재캡처, 같은 설치의 승인 발행과 증거 인수는 **07.1 BLOCKED**다. 실제 서명 Linux SDK 캡처·RunStore 재생은 **07.2 NOT_RUN · 본문 0**이다. [기존 D 설치 큐](03-signed-published-cp2.md#완료-조건) · [F 공급·소비 경계](../../nov-12-native-cutover/tickets/NC-F-integration.md#f-code-1--hybrid-설치본-결속)

**07.2 최종 게시 재감사 · 23:20 KST.** 최종 RunStore 재조회 중 정책 파일이나 캡처 출력이 바뀌면 프로필이 게시되고 뒤이은 재생이 거절됐다. 이제 최종 RunStore와 manifest 검증 뒤, 게시 전에 동결 경로·바이트·출력·서명 설치·Git을 모두 검사한다. 두 재현 모두 수정 전 실패했고, 위의 7개 모듈은 수정 후 **396/396 VERIFIED · exit 0**이다. 서명 정책과 Q ELF의 최종 변경 거절도 포함한다. Ruff, 테스트 등록 검사, `git diff --check`는 통과했다. [공용 게시 경계](../../../../tools/benchmark/profile_capture.py#L474) · [Native 종료 검사](../../../../tools/benchmark/native_file_capture.py#L932) · [재현 회귀](../../../../tools/ci/tests/test_native_file_capture.py#L1062)

**07.1 외장 볼륨 복귀 · 23:20 KST.** `Extreme SSD 1`은 91 GiB를 남기고 마운트됐으며 기존 Product `e98501f2…+ovl-d7610e1d…`의 S/Q 원본 경로가 모두 존재한다. 지정된 동결 Q와 S 옆 Q 양쪽에서 07.1 승인 모듈이 부재했다. 기존 설치 상태는 `PAIRED_SEMANTICA_BUILD_FAILED · exit 137`이고 현행 서명 영수증·설치 입력은 부재하다. 기존 D 큐에 동일 후보 S/Q 동결본 및 공급 입장 재확인을 요청했다. 23:28 KST 내부 여유는 약 33 GiB로 기존 50 GiB·2.75% 입장 조건에 미달했다. **07.1 BLOCKED**, **07.2 NOT_RUN · 본문 0**이다. [기존 D 설치 큐](03-signed-published-cp2.md#완료-조건)

**07.1 공급 재확인 · 2026-11-22.** 외장 SSD는 마운트돼 있다. 당시 D intake가 가리킨 S 동결 경로와 그 상위 디렉터리는 `ENOENT`이고, 남아 있는 Q 동결본에는 승인 모듈이 없다. 당시 내부 여유 약 31 GiB는 기존 입장 기준에 미달했으며 공식 서명 영수증·설치 입력은 부재하다. 해당 실행의 S/Q 재동결과 공급은 **BLOCKED**, 실제 서명 Linux SDK 캡처·RunStore 재생은 **NOT_RUN · 본문 0**이다. [현행 P07 설치 입력 판정](../../dec-8-index-closeout/EVIDENCE.md#q-inc03)

**07.2 공통 Git 검증 재감사 · 2026-11-22.** 깨끗한 작업 트리 상태 조회 직후 HEAD가 바뀌거나, 동일 HEAD의 수정된 체크아웃이 같은 경로로 들어오는 두 사례를 실제 임시 Git으로 재현했다. 공통 검증기는 상태 조회 뒤 HEAD를 다시 읽고 검사 전후의 체크아웃 장치·inode를 대조한다. 두 사례는 수정 전 거절 실패를 확인했다. 수정 후 `d8a490565e6f` 기반 작업 트리의 아래 선택은 **565/565 VERIFIED · exit 0**이다. Ruff, 테스트 등록 검사, `git diff --check`도 통과했다. [공통 Git 검증](../../../../tools/benchmark/retrieval/retrieval_contract.py#L194) · [실제 Git 회귀](../../../../tools/ci/tests/test_native_file_evidence.py#L1669)

```bash
PYTHONDONTWRITEBYTECODE=1 uv run --frozen --offline --no-sync --extra dev python -B -m pytest -q -p no:cacheprovider \
  tools/ci/tests/test_{native_file_evidence,native_file_capture,native_file_cohort,native_file_decision,native_file_decision_cli,pair_capture,code_search_workflow,retrieval_contract_proof,benchmark_source_closure}.py --tb=short
```

## Native Text와 Literal 검증 순서

1. `just rust-test-native-lexical`로 Lexical 유닛을 실행한 뒤 SDK, Kernel, Runtime의 지정 회귀를 실행한다. SDK는 후속 owner 순위·`remaining`, Literal·FileMap의 응답과 커서를 검사한다. Literal과 FileMap은 첫 페이지에서 받은 뷰를 `Exact`로 지정해 이어 읽는다. Kernel은 기본 Tree DELTA, cold SourceAdvance의 posting·Work, 짧은 Literal·비 UTF-8과 늦은 seal 실패를 검사한다. Runtime은 이전 뷰의 동점 페이지, 새 DELTA 뷰의 양수·0점 페이지와 재오픈, 128건 mutation page ACK 뒤 SIGKILL, 16층 compaction과 stale owner CAS를 검사한다. SQLite 게시 terminal 쓰기 실패 뒤 기존 attempt를 되읽고, 같은 operation 재개로 생성된 응답을 한 바이트 잘라 ACK 유실을 재현한다. 두 번의 SIGKILL 뒤 동일 operation 행, 후속 뷰 1개, stale SourceCut 거절, 독립 FULL과의 순위·점수, Literal·경로 결과의 동일성을 확인한다. 각 실행에서 실제 선택·통과·실패한 본문 수를 확인한다. [실행 명령](../../../../Justfile) · [SIGKILL 회귀](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/text_shard_contract.rs) · [compaction 회귀](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/segmented_layered.rs)
2. 배포와 같은 레이아웃의 고정 release daemon과 공개 SDK로 Source FULL→DELTA→조회→재시작을 재생한다. 게시 전·후 장애, 동일 operation 재시도, 이전 pin 동안 읽기와 마지막 pin 해제 뒤 회수까지 확인한다. 출하 대상의 설치와 복구는 03의 실물 실행을 인수한다. [서명 설치](03-signed-published-cp2.md)
3. 동일 Linux·Source·쿼리에서 절대 기준과 두 기준본 대비 5쌍 비교를 적용한다. 희소·흔한 term, 1·2바이트 Literal, warm/cold, 고정 변경량에서 코퍼스 크기 변화의 비용을 함께 기록한다. 타임아웃·거절·부분 결과는 원 분모에 남긴다. [성능 합격선](#출하-벤치와-비교-입력)

원본 벤치 입력 **VERIFIED**. Caddy 590개와 etcd 1,421개의 전체 경로·개별 SHA-256·매니페스트·고정 질의를 대조했다. Linux Q 볼륨의 old-Q `ce64d9f6…` 실물은 승인 핀과 일치한다. 현행 Q/S 서명 설치·공개 readback이 공급되지 않아 출하 비교는 **BLOCKED**다. [원본 입력 계약](../../nov-12-native-cutover/tickets/NC-F-integration.md#원본-sdk60-입력-복구와-실행-검증) · [설치 공급](03-signed-published-cp2.md)

삭제 전 Native 기준 바이너리의 공급 신원 **VERIFIED**. Linux Q 볼륨의 `885152ca…` ELF를 원 compiler 로그·status와 같은 보존 Source에 결속했다. Q는 `df090e56a72f45bcd676686c9c1d8437f54d83db+ovl-3abd964e957daf6a1180e2b04156652e`이고 보존 lock에 Tantivy 패키지가 있다. 해당 Native ELF는 Linux x86-64 Rust 1.92.0 `--no-default-features --locked --offline --release` 빌드다. 보존 제품 설정에서도 `segmented-layered-v2`를 선택할 수 있다. 기준 실행의 동등 기능, 출하 후보 비교와 5쌍 timing은 **NOT_RUN**이다. [원 공급 기록](03-signed-published-cp2.md#pre-removal-native-q-supply)

같은 매니페스트에서 아래 진단 질의의 예상 파일 수를 재계산했다. Text는 NFC·소문자·토큰 경계로, Literal은 원본 바이트 포함 여부로 센 값이다. SDK 응답에서 파일 수를 먼저 대조하고, 두 기준본과 계약이 같은 질의에만 상대 시간을 계산한다.

| 원본 | 희소 Text | 공통 Text `func` | Literal 1바이트 `{` | Literal 2바이트 `:=` |
| --- | --- | ---: | ---: | ---: |
| Caddy 590 | `TestFormatter` 1 | 296 | 542 | 273 |
| etcd 1,421 | `RegisterClusterHandlerServer` 1 | 991 | 1,143 | 893 |

### 로컬 게이트 실행 이력

초기 Kernel 4건은 `39dd25cd-6a72-439e-a1ab-c151d7f4e116`에서 통과했다. Runtime의 공유 슬롯 만료는 본문 0건의 `BLOCKED`였고, 이후 Cargo lock·컴파일 실패도 본문 실행 전에 끝났다. Contract의 퇴역 정책 decoder에서 원본 payload에 반환 수명을 묶고, Catalog custody가 보호 루트 7개를 제외하도록 수정했다. Runtime의 BOOT 및 Source export 컴파일 수리 내역은 원문에서 회수한다. [Contract decoder](../../../../crates/quanta-index-contract/src/index/retired_projection_policy_v1.rs) · [Catalog custody](../../../../crates/quanta-index-catalog/src/native/authority/terminal_custody.rs) · [원문 복구](../../../ARCHIVE-INDEX.md#2026-11-23-native-closeout-history-compaction)

cold SourceAdvance는 Tree 경로 posting의 실제 스트림 수를 잘못 요구한 fixture를 고친 뒤 `dba9ddcd-1720-4ecc-8ebf-61e6295ca794`에서 **1/1** 통과했다. Unicode NFC·fold 및 scratch 거절 **2/2**는 `cdc3cd9a-fd69-4f3e-be6f-66d20847f7ae`, Catalog custody **1/1**은 `40719f01-a2a1-4d3f-9546-d99fcdc625fa`에 귀속한다.

2026-11-23 로컬 Lexical 검증은 Q `5452e8cdb` 기반 고정 체크아웃에 빌드 수정과 회귀를 반영해 **VERIFIED · Kernel 5/5 · Runtime 11/11 · 두 실행 모두 exit 0**이다. `just rust-test-native-lexical`의 Nextest IDs는 Kernel `1c47aee9-971e-453e-9ec2-304f46163179`, Runtime `5f5bf971-346e-402f-8f9c-a26345ac319f`다. 원본 Source 131개에서 교체·이름 변경·삭제·추가를 한 DELTA는 SQLite 롤백 후 기존 pending attempt를 복구했다. 재개 중 실제 게시 응답을 한 바이트 잘라 SDK가 같은 operation의 `Unknown`을 받는지 확인했다. 두 번째 SIGKILL 뒤 `Status`, `Resume`, 동일 `Submit`에서 같은 게시 뷰와 operation 행을 읽었고, SQL에서 후속 뷰 1개를 확인했다. 최종 검색 5개의 순위와 점수 비트는 새 FULL과 일치했다. 16층 compaction 회귀에서 stale CAS 거절, 재시작 전후 15개 동점 순위·점수, 현재 참조의 삭제 성공도 확인했다. [커밋·ACK 복구](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/text_shard_contract.rs#L1651) · [compaction과 CAS](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/segmented_layered.rs#L828)

퇴역 검사를 현행 작업 트리에서 재실행했다. `check-tantivy-retirement.py`의 의존성·소스 검사는 **VERIFIED · exit 0**이다. `--check-migrations`는 삭제된 Lexical 테스트 90건에 필요한 검증 기록이 없다고 보고해 **FAILED · exit 1**이다. 현행 Q/S 동결 경로와 서명 readback 부재로 출하 후보 공급은 **BLOCKED**다. 서명 설치 복구와 두 기준본 대비 5쌍 비교는 **NOT_RUN**이다. [퇴역 검사](../../../../tools/ci/check-tantivy-retirement.py) · [현행 공급 원장](03-signed-published-cp2.md)

같은 Q 기준의 Runtime 단위 보조 검증은 **VERIFIED · 9/9 · exit 0**이다. Nextest `fd62b7d6-d8ef-4139-a15c-aeade120b594`에서 schema 2/3 BOOT policy codec, FULL·DELTA·AST 캡처 7건, Catalog checkpoint 용량 거절을 실행했다.

11월 23일 후속 작업 트리의 로컬 검증은 SDK **8/8**, Kernel **5/5**, Runtime **13/13 + 1/1**, 퇴역 정책 보조 회귀 **2/2**가 각각 **VERIFIED · exit 0**이다. 순서대로 Nextest `93812cb0-1645-4c97-99c5-2c2db67bee40`, `23952051-4f83-413a-a1a0-231af99647dc`, `be1a3bb3-7cb8-490d-b370-378ebb43b0be`, `f9c49456-6744-44aa-9a99-20a5f008a1b1`, `58f8c297-93d3-4e01-864b-a717c880b590`이다. Runtime에서 나중에 선택자에 들어온 Source lifecycle은 단독 실행했다. 퇴역 정책이 적용된 `Resume`은 등록 전 관측을 `Unknown`으로 응답하고, 예약된 producer는 기존 오류로 거절한다. 이 회귀는 로컬 Catalog를 사용했다. 서명 Linux 설치는 **NOT_RUN**이다. [Resume 회귀](../../../../crates/quanta-index-searchd-runtime/src/native_owned_pump_fault_tests.rs#L62)

2026-11-23 로컬 재감사는 Q `28784da26`에 Lexical 수정과 BOOT 테스트의 `fs::copy` 반환값 수정을 반영한 별도 Cargo target에서 **VERIFIED · SDK 8/8 · Kernel 5/5 · Runtime 14/14**다. Nextest 실행은 SDK `876ab1d4-c812-4709-847b-d3d9a13f8480`, Kernel `8655dca4-bd79-4d6b-98fb-2cabb110794f`, Runtime `1c5cb3e6-8050-4295-8fa9-cce47002cf50`이며 모두 exit 0이었다. Text SDK는 anchor owner가 낮은 점수로 재등장하거나 후속 페이지의 `remaining`이 전체 건수와 같으면 거절한다. Literal·FileMap 후속 읽기는 첫 페이지의 정확한 뷰를 요구한다. ACK 유실 회귀는 131개 Source의 독립 body ref, Literal·FileMap의 128+3 페이지, stale SourceCut의 `Conflict`, 후속 뷰 1개를 검증했다. 새 DELTA 뷰의 양수·0점 페이지도 cold reopen을 거쳐 독립 FULL과 일치했다. [FileMap SDK 회귀](../../../../crates/quanta-index-sdk/src/native_uds.rs#L6909) · [다세대 DELTA 회귀](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/text_shard_contract.rs#L981)

### Native Lexical RCA

**로컬 재현.** `just rust-test-native-lexical-local`은 기존 데몬 테스트 타깃에서 Layered V2의 10파일·2저장소 케이스 하나를 실행한다. 실제 UDS를 거쳐 FULL을 게시한 뒤 두 번 정상 종료·재기동한다. 독립 BM25 Top‑1, 동점 순서, 4+4+2 전역 랭킹, 최대 4건씩 이어지는 FileMap 페이지, 원본 Source SHA‑256을 확인한다. 요청은 15초 예산을 사용한다. 터미널은 Source 적재·게시·재시작 단계의 경과 시간을 바로 보여준다. 실패 시 단계와 요청 번호, 데몬 stderr 끝 64KiB를 확인하며, 게시 실패에는 동일 operation의 상태를 함께 기록한다. 07.4의 4,096파일 및 ACK receipt는 기존 Large 실행으로 검증한다. [로컬 명령](../../../../Justfile) · [재시작 본문](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/large_restart.rs)

**로컬 재현 VERIFIED.** Q `28784da26` 기반 작업 트리에서 `just rust-test-native-lexical-local`을 실행했다. Nextest `4849f08e-ea5b-4332-8fe3-c34cbf4b2c1b`에서 **1/1 · exit 0**, 본문 **13.356초**였다. 컴파일 **44.48초**와 공유 레인 대기는 본문 시간 밖이다. 10파일 적재 **116ms**, FULL submit→게시 **1.242초**, 재시작 후 조회 **1.286초·1.902초**를 터미널에서 확인했다.

존재하지 않는 Large 릴리스 바이너리와 Large ACK 출력 경로를 환경에 넣고 같은 명령을 다시 실행했다. Nextest `e88ce5de-b5e0-4561-926c-10f6c1f337a5`에서 **1/1 · exit 0**, 본문 **12.017초**였으며, 종료 뒤 Large ACK 파일이 생성되지 않았음을 확인했다.

**로컬 DELTA 헬게이트.** `just rust-test-native-lexical-hellgate`는 10파일의 첫 랭킹 페이지가 BM25 동점 중간에서 끊긴 상태로 삭제·이름 변경·본문 교체·추가를 한 DELTA에 게시한다. 같은 operation을 다시 제출해 후속 뷰가 하나인지 확인한다. 새 뷰에 이전 커서를 직접 UDS로 보내 `InvalidInput`을 확인하고, 새 세션의 정상 조회와 이전 세션의 남은 페이지를 읽는다. DELTA ACK 뒤 데몬에 SIGKILL을 보내고 두 번 재기동한다. 두 뷰의 독립 BM25·FileMap·Source SHA‑256, 최신 뷰와 같은 operation의 `Published`를 각각 대조한다. 교체된 파일은 Source에 남고 공통 term의 매치 수는 10에서 9로 줄어든다. [헬게이트 명령](../../../../Justfile) · [DELTA 본문](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/large_restart/local_delta.rs)

Q `488028840` 기반 별도 체크아웃의 Nextest `c2c8ae87-1dab-405b-b6f7-bc708c46e11a`에서 위 DELTA·SIGKILL 본문이 **VERIFIED · 59.096초**에 통과했다. 해당 본문과 공용 페이지 fixture는 현재 작업 트리와 동일하다. 같은 실행에서 여러 세대 DELTA와 독립 FULL을 비교하는 별도 본문도 **87.904초**에 통과했다. 전체 선택은 **FAILED · 8/14 · exit 100**으로, 132개 Source의 다중 페이지 SIGKILL과 131개 Source의 게시 응답 유실 회귀는 첫 FULL operation에서 `Unknown`으로 끝났다. [다중 페이지와 ACK 유실](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/text_shard_contract.rs)

같은 별도 체크아웃에서 병렬 실행의 실패 6건을 직렬로 재실행했다. Nextest `c4985e43-390c-4be8-8b3a-e160efc51ccf`에서 경계 DELTA와 마지막 pin 회수는 통과했고, 다중 페이지 SIGKILL·partial mutation·게시 ACK 유실 3건은 첫 FULL operation `sequence=2`에서 `Unknown`을 재현했다. dense layer 분할까지 포함한 직렬 결과는 **FAILED · 2/6 · exit 100**이다.

Q `28784da26` 기반 작업 트리의 직렬 Nextest `ca2d7a3a-baa7-42d8-8d77-ff05e9a1b23e`는 **FAILED · 2/4 · exit 100**이다. 10파일 DELTA·SIGKILL은 **26.889초**, 132파일·3세대 DELTA와 독립 FULL의 순위·점수 일치는 **119.926초**에 각각 통과했다. ACK 유실·partial mutation은 초기 FULL이 `Unknown`을 반환했고, 진단 조회에서 같은 operation은 `Pending`, 최신 뷰는 `sequence=1`이었다. 회귀의 초기·비교용 FULL 제출에만 120초를 부여했다. DELTA, 강제 종료, ACK 유실 및 복구는 기존 요청 예산을 사용한다. [작업 상태 진단과 FULL 준비](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/text_shard_contract.rs)

최종 회귀 Nextest `215b2204-0afe-4438-b0d4-4355155ce9fa`는 **VERIFIED · 3/3 · exit 0**이다. Q `28784da26` 기반 Lexical 스냅샷에 동일 테스트 파일을 반영해, 작업 트리의 History 컴파일 오류와 분리해 실행했다. 131파일 ACK 유실·동일 operation 복구 **135.259초**, 144파일의 128건 mutation page ACK 뒤 SIGKILL **51.633초**, 132파일·3세대 DELTA 및 독립 FULL 대조 **87.206초**였다. 초기·비교용 FULL 제출 여섯 건은 **11.022–27.548초**에 게시됐다. 이 시간은 로컬 복구 회귀의 관측값이다. [복구 회귀 본문](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/text_shard_contract.rs)

**현재 작업 트리 재검증.** Q `28784da26` 기반 작업 트리에서 `cargow --lane test-workspace-lane nextest run --locked --offline --no-default-features -p quanta-index-searchd-runtime --test native_product_process --test native_index_uds`의 지정 회귀를 직렬로 실행했다. Nextest `0629e233-f2da-4b54-ba0d-9875cbb878dd`는 **VERIFIED · 5/5 · exit 0**이다. 다른 revision의 커서 거절과 게시·회수 뒤 이전 뷰 유지 **20.665초**, Layered V2 10파일 DELTA·SIGKILL **23.416초**, 131파일 ACK 유실 **99.826초**, 144파일 부분 mutation 재개 **46.613초**, 132파일·3세대 DELTA와 독립 FULL의 순위·점수 대조 **91.079초**다. [SDK 커서 수명 본문](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/code_search_frontdoor.rs) · [복구 회귀 본문](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/text_shard_contract.rs)

**Native 진단 후속 재검증.** `TMPDIR=/tmp`에서 같은 Runtime 타깃 두 개의 Nextest `fe61a7ff-d32e-44e6-bf2d-ba61212e7f68`은 **VERIFIED · 8/8 · exit 0**이다. UDS 2건은 고정 BM25와 SDK의 요청 ID·시간·보유 뷰를 확인했다. 별도 프로세스 6건은 10파일 Layered V2, 경계 DELTA, 131파일 게시 응답 유실·동일 operation 복구, 144파일 부분 mutation 복구, 다세대 모델 및 132파일·3세대 독립 FULL 대조를 검증했다. 132파일 본문은 중간 SIGKILL을 수행한 이 실행에서 **125.088초**였다. 후속 강화분은 최종 양수·0점 페이지 커서가 남아 있을 때 두 번째 SIGKILL을 보내고, 재개된 HEAD와 같은 최종 operation의 Published 및 나머지 순위·점수 비트를 검사한다. [SDK 진단 본문](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/code_search_frontdoor.rs#L645) · [다세대 SIGKILL 본문](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/text_shard_contract.rs)

**4,096파일 Layered V2 로컬 재검증.** `TMPDIR=/tmp QIDX_NATIVE_LARGE_TEXT_LAYOUT=segmented-layered-v2`의 Nextest `3d91cd37-8743-4653-b238-dfe947e0088c`에서 local debug daemon의 Large 본문이 **VERIFIED · 973.763초**였다. Source SHA-256 및 저장소별·전역 랭킹을 두 번의 OS 프로세스 재시작을 포함해 검사했다. 같은 선택의 유료 History preview를 포함한 결과는 **2/2 · exit 0**이다. 서명 릴리스 수용과 청정 호스트 비교는 [07.4의 기존 계약](#출하-벤치와-비교-입력)을 따른다. [Large 실행 본문](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/large_restart.rs)

**강화한 두 번째 SIGKILL 및 파티션 분할.** `TMPDIR=/tmp`에서 `native_product_process`의 두 본문을 선택한 Nextest `1a79f04d-2beb-4195-b307-5762e2e21c72`는 **VERIFIED · 2/2 · exit 0**이다. 132파일·3세대 DELTA는 두 SIGKILL과 최종 operation·커서·독립 FULL 순위 및 점수 비트를 **103.077초**에 확인했다. 1,041 live owner의 Layered V2 파티션 분할·재사용·재기동은 **296.089초**에 통과했다. 청정 호스트 사전 검사는 **BLOCKED · exit 1**, 부하 152.45/8과 외부 Rust 프로세스 27개였다. [다세대 복구](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/text_shard_contract.rs) · [밀집 Layered 회귀](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/segmented_layered.rs)

**데몬 없는 회귀.** `just rust-test-native-lexical-unit`은 Boolean Top‑1의 독립 BM25 점수 비트, 실패한 분기의 점수 제외, 페이지별 `remaining`, 1 ULP 차이의 위조 커서 거절을 검사한다. Layered V2의 TF 조회는 선택한 term 뒤에 있는 미선택 posting의 절단·손상과 연속 조각 사이의 문서 중복까지 검출해야 한다. `just rust-test-native-lexical`은 이 유닛 레일을 먼저 실행하고, SDK에서 동일 점수의 경로 그룹이 저장소와 페이지 경계를 넘을 때 순서와 커서 위치를 검증한다. [Top‑1 회귀](../../../../crates/quanta-index-lexical/src/native/text/tests/count_integration_tests.rs) · [V2 posting 회귀](../../../../crates/quanta-index-lexical/src/native/text_segment/read/read_v2.rs) · [SDK 경로 페이지](../../../../crates/quanta-index-sdk/src/native_uds/read_session/path_page_v1.rs)

Q `28784da26` 기반 작업 트리에서 `just rust-test-native-lexical-unit`의 Nextest `9f3f8bee-a530-4467-88b3-bfa3bdb9927a`가 **VERIFIED · 23/23 · exit 0**으로 끝났다. 테스트 본문 합계는 **0.999초**다. 제외 Source의 경로 edit, root JSON의 정확한 메모리 예산, 이전 경로 정책 digest 거절도 포함했다. SDK 경로 동점 페이지를 단독 선택한 Nextest `b090386b-6b6d-4c97-a4b6-03e925214499`도 **VERIFIED · 1/1 · exit 0**이다.

후속 감사에서 후보 메모리와 Boolean 상한 회귀를 레일에 포함했다. 같은 명령의 Nextest `1e709a54-4bac-4ae7-a120-509425d4e98e`는 **VERIFIED · 26/26 · exit 0**, 본문 **0.942초**였다. SDK의 커서·갱신·Graph·경로 페이지 지정 선택은 **VERIFIED · 9/9 · exit 0**이다. [SDK 감사](09-native-search-gaps.md#091--sdkcli-기본-text를-native에-연결)

- **조회 비용.** Layered V2의 단일 Content term 조회는 DF 산정에 사용한 posting 페이지에서 검증된 TF도 읽고, 같은 요청에서 이를 랭킹에 재사용한다. Source owner map은 파티션 안에서 최대 64키씩 조회하며 각 후보의 SourceRecord와 전체 DF를 검증한다. 문서가 32,768개를 초과하거나 여유 메모리가 부족하면 기존 파티션 순회가 실행된다. 페이지를 새로 요청하는 비용과 조회 p95는 비교 실행에 남는다. [Layered term 조회](../../../../crates/quanta-index-lexical/src/native/text_segment/read/read_v2.rs)
- **본문 질의 입장.** 정확한 경로의 인증된 owner 집합이나 질의 구조에서 계산한 후보 상한이 4,096 이하이면 큰 멤버에서도 본문 regex와 `file.contains`를 진행한다. Term은 DF, Phrase·AND는 유한 자식의 최솟값, OR는 합을 상한으로 쓰고, 안전한 Literal 앵커를 가진 `file.contains`도 유한 후보를 공급한다. 순수 NOT처럼 전체 멤버가 필요한 질의에는 전체 census 상한을 적용한다. 선택된 경로의 Source와 본문 멤버를 확인하고, term posting의 끝까지 읽어 손상을 검출한다. [질의 입장과 후보 병합](../../../../crates/quanta-index-lexical/src/native/text_query.rs)
  - **11월 24일 정책 변경 (09.2a B, main·통합 기준선 반영·미커밋).** "앵커 posting DF 합"을 질의 구조에서 계산한 후보 상한으로 바꿨다. Term=DF, Phrase·AND=유한한 자식의 최솟값, OR=합이고, NOT·regex·contains·repo 단독은 상한을 정하지 않는다. 원문을 검증하는 파일은 구조적 후보뿐이라 그 수가 상한을 넘지 않는다. 앵커가 있는 `file.contains`(Literal gram, 09.1e E1)도 `Finite(|S|)` 후보 공급자다. 4,096 상수와 원문을 읽기 전 거절, posting을 끝까지 읽어 손상을 검출하는 동작은 그대로다. [09.2](09-native-search-gaps.md)
- **첫 게시와 회수.** 로컬 감사의 기존 4,096파일 실행은 첫 `SourceAdvance`의 `BuildPrepare`에서 120.16초 후 `Unknown`이었고 같은 operation은 `Pending`으로 조회됐다. 경로 편집은 Source 하나마다 flush하던 SQLite 경로를 64행 단위로 묶고 마지막 행은 소비자 순회 전에 기록한다. 120초 기준은 유지한다. V2 회귀는 이전 뷰의 마지막 pin 해제 전후에 root·partition·segment·posting page의 물리 수명을 검사한다. [경로 편집 묶음](../../../../crates/quanta-index-lexical/src/native/text_path.rs) · [V2 물리 회수 회귀](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/segmented_layered.rs)
- **로컬 단위 회귀 VERIFIED.** Q `28784da26` 기반 동결본에 관련 변경을 반영해 `scripts/cargow --lane test-workspace-lane nextest run --locked --offline --no-default-features -p quanta-index-lexical --lib`의 해당 11개 본문을 실행했다. Nextest `41dfdd78-f6cf-424e-8643-96e4d3471ad1`에서 **11/11 · exit 0**이다. 4,097문서 경계, 허위 DF와 부분 성공 거절, 공유 세그먼트의 파티션별 TF, SQLite 배치 수와 Off/Record의 편집 결과·WorkUsage를 확인했다.
- **로컬 데몬 회귀 VERIFIED.** 같은 엔진 소스의 `cargow nextest run -p quanta-index-searchd-runtime --test native_product_process --no-default-features`에서 선택 본문 **4/4 · exit 0**이다. 실행 ID는 `cad30dae-f112-4304-97cd-37f0b3303f55`다. DELTA 뒤 이전 뷰와 재시작 후의 Top‑1 동점 페이지·BM25, 두 posting 손상 거절, 마지막 pin 이후 기존 root·partition·segment·posting page 6파일의 회수를 확인했다.
- **로컬 구조적 후보 수용.** 로컬 4,097파일·97,240바이트 고정 입력의 구조적 원문 후보 상한은 4,096파일이다. LayeredV2와 TreeV1은 각각 **1/1 `VERIFIED` · exit 0**이다. 희소 AND의 정확한 파일·점수·완료, SDK·CLI와 넓은 OR 거절을 확인했다. 첫 SDK evaluator는 각각 2.812초와 19.220초였다. LayeredV2는 Tree 실행 당시 빌드 경로의 바이너리 복제본으로 실행했다. 두 계측의 호스트 부하는 다르다. 승인 Linux 후보의 수용 상태는 아래 출하 게이트를 따른다. [LayeredV2](../../../adr/NOV-12-001-native-query-and-semantic-engine.md#source-predicate-candidate-admission) · [동일 바이너리 재현](/Users/songmin/Library/Caches/quanta-index/native-q03-layered-same-artifact.aFWMwQ/libtest.log)

- **로컬 Large FAILED.** 같은 Layered V2 엔진의 macOS 디버그 실행 `ef1a31f4-97ab-4eaa-b815-b9710333648d`는 외장 SSD에서 4,096파일 첫 게시와 첫 데몬 재시작까지 진행했다. 두 차례 재시작·순위 수용은 `SnapshotUnavailable`으로 **FAILED · exit 100**이다. 원 실행은 정확한 만료 요청을 특정하지 못했다. Large fixture의 pin lease만 30초에서 300초로 조정하고 Top‑1과 첫 전체 페이지 사이에 명시적 갱신을 추가했다. 서버의 요청당 120초 제한은 유지한다. 실패 시 재시작 회차, 페이지, 갱신 요청과 첫 게시 시간도 기록한다. `check_host_contention.py --expected-os darwin` 재입장은 1분 부하 **356.71 / 상한 8**, 외부 Rust **1개**로 **BLOCKED · exit 1**이다. 새 fixture의 완주와 Linux 쌍비는 **NOT_RUN**이다. [Large 설정](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/large_restart.rs) · [Top‑1 및 lease 갱신](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/large_restart/global_page.rs)

레인 D의 후속 로컬 Large는 Full 실행 `7f248e61-6cf4-47e4-9140-885906abd30b`에서 두 재시작을 **VERIFIED · 1/1 · exit 0 · 446.667초**에 완료했다. Tree 실행 `d0a02b42-b1e6-4d09-93f9-3ac98924b852`는 4,096개 Source 적재 뒤 첫 `SourceAdvance`의 `BuildPrepare`에서 120.104초 후 `Unknown`으로 **FAILED · 0/1 · exit 100**이었다. 같은 operation은 `Pending`이었고 첫 거절은 deadline이었다. 두 결과는 각각 로컬 레인 결과다. Layered V2 최종 후보와 서명 Linux 수용은 07.4에서 별도로 검증한다. 이후 실행의 시작 로그에는 Text 레이아웃을 포함한다. [Large fixture](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/large_restart.rs)

## SDK60와 Large

12월 12일 Caddy 590·etcd 1,421의 원본 코퍼스와 manifest를 복구했다. 파일별 SHA-256과 순서가 결속된 원문 SHA-256은 보존된 실행 입력과 일치한다. 아래 두 디렉터리의 `source/`와 `manifest.json`을 기존 07.3 요청에 사용한다. 중앙 담당이 기존 TEXT 07.3에 접수했다. 현행 후보의 SDK60 실측은 예약·실행 0건이며 신규 dispatch ID는 없다. [Caddy 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/v02-sdk60-original-inputs-20261212/caddy) · [etcd 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/v02-sdk60-original-inputs-20261212/etcd) · [입력 판정](../../nov-24-native-enhancement/tickets/V02-zoekt-comparison.md#현황)

04:51 KST 기존 TEXT V2의 `large-v2.a3lt_99w`는 동결본 `segmented_layered.rs`의 `serde_json::json!([77_u8; 16])`에서 **FAILED · compile 101 · 본문 0**으로 끝났다. 현행 파일은 제품 계약 fixture의 `format`을 `serde_json::to_value`로 변환해 사용한다. 이 수정의 Large Rust 본문은 **NOT_RUN**이다. Record intake는 Caddy `ingested.json` 부재로 exit 1, Off는 기존 Record 결과 부적합으로 exit 1이다. 기존 TEXT 오너의 다음 원 실행을 수용한다. [Large 원 로그](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-postboot.MHHgvS/large-v2.a3lt_99w/nextest.log>) · [현행 fixture](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/segmented_layered.rs#L81)

05:09 KST 후속 V2 동결본 `release-cohort.g_jaq9uc`에서 release 빌드 **exit 0**, Caddy Record **VERIFIED**다. etcd Record는 FULL `BuildPrepare`에서 mutations **999,969 + 182 > 1,000,000**으로 `ResourceLimited`, 본문 **FAILED · exit 1**이다. 첫 거절은 Catalog의 `managed_install.rs:108`이며 원 코퍼스와 네 축 상한을 유지한다. 이 바이너리의 Clean Off와 Large 완주 판정은 아직 미확인이다. [Record 원 terminal](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-inline.3ENZPq/release/record-status.json>) · [etcd 원 거절](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-inline.3ENZPq/release/etcd-record-1/first.stderr>)

05:28 KST 동일 정규화 경로의 대소문자 posting을 공유한 V2 동결본 `release-cohort.7nq8pv_u`에서 **Caddy 590·etcd 1,421 원 SDK Record 모두 VERIFIED · exit 0**이다. 두 결과의 `segmented-layered-v2`와 데몬 SHA `43072380…`가 일치한다. 원 terminal에 결속된 각 결과에서 submit→게시 시간은 Caddy **3.455초**, etcd **7.763초**이고 stage→검색 가능 시간은 각각 **5.248초**, **11.311초**다. 각 trace ingest의 종료 요청 2건은 모두 `ok`다. etcd FULL 사용량은 **497,183,698 B·990,909 mutations**, 잔여 **39,687,214 B·9,091 mutations**였다. 같은 실행의 Clean Off는 host load **30.51 > 8.0**로 **BLOCKED · exit 75**다. [Record 원 terminal](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-shared-case.ArZMh8/release/record-status.json>) · [Caddy 원 결과](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-shared-case.ArZMh8/release/caddy-record-1/result.json>) · [etcd 원 결과](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-shared-case.ArZMh8/release/etcd-record-1/result.json>) · [Off 입장 실패](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-shared-case.ArZMh8/off.log>)

- [ ] **07.3** 원본 Caddy 590·etcd 1,421파일에서 동일 최종 바이너리로 각각 **Off 2회·Record 1회**, FULL→조회→OS 재오픈을 수행한다. 원 **30,000 물리 파일·512 MiB WorkBytes·R/W/M 각각 100만·SDK 60초**를 유지한다. 단계별 최초 거절·ACK·동일 Source digest·trace 무누락과 네 축의 최종 사용량을 기록한다. R56 Off는 부하 입장에 막혔고 양쪽 Record는 동결 후보에서 통과했다. [TEXT 실행 결과](../../nov-12-native-cutover/tickets/NC-TEXT-build-final.md#admission-decision-and-remaining-product-verification)
- [ ] **07.4** 원본 Large **4,096파일, 두 OS 재시작**, 동일 daemon SHA와 전체 Source·소유자·저장소별/전역 순위·SDK 시간을 확인한다. 기존 R56 1/1은 그 daemon과 결속된 근거로 유지하고, 최종 후보에서 입력·바이너리가 달라진 수용을 실행한다. [Large 계약](../../nov-12-native-cutover/DOD.md#기존-고정-성능-및-자원-기준)

05:38 KST 동일 shared-case V2 동결본의 실제 Large **VERIFIED · 1/1 · exit 0**이다. Nextest `8fe1c13c-d3da-4000-8cc2-7bffde29391f`에서 `native_large_scoped_corpus_two_process_restarts_preserve_sources_and_repo_ranks`가 **69.845초**에 통과했다. 원 4,096파일과 두 OS 재시작을 실행한 선택이다. 결과가 실행 전후 Source/daemon 결속을 유지했고 공유 잠금을 반환했다. Clean Off는 별도 호스트 부하 gate 대기다. [Large 원 terminal](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-shared-case.ArZMh8/large-v2.is25udy9/result.json>)

11월 21일 TEXT의 `fix1`은 ANN import 불일치로 compile 101/body 0, 내부 동결본 `d8a490565`의 첫 release 입장은 공유 잠금 3,600초 만료로 BLOCKED/빌드 0이었다. 후속 3,162–3,166 입력 빌드는 Native DSL 가시성, Legacy 전용 dead code, Kernel 테스트 import, Runtime DSL 사용 오류에서 각각 compile 101/body 0으로 종료했다. 이 실패는 아래 3,167 입력의 성공한 release·Record·Large 결과로 소급 변경하지 않는다. [소스·빌드별 원문](../../../ARCHIVE-INDEX.md#benchmark-dispatch-and-diagnostic-preimages)

11월 21일 21:52 KST Main `d8a490565` 입력 3,167개를 결속한 릴리스 빌드 **VERIFIED · exit 0 · 6분 33초**. 데몬 SHA `240ccfb6…`의 원본 Caddy 590·etcd 1,421파일은 SDK FULL·검색·OS 재오픈과 두 trace 검증 모두 **VERIFIED**다. FULL ACK는 각각 4.499초와 9.281초, Literal·Text는 검색과 재오픈 뒤 각각 1 hit다. 최초 trace 검증의 의존 파일 누락은 검증기 사본에 SHA가 고정된 helper를 추가해 복구했다. 저장된 원 trace만 다시 검증했고 원 SDK 본문은 각각 1회다. etcd 최종 사용량은 **497,183,870 B·990,909 mutations**, 잔여는 **39,687,042 B·9,091 mutations**다. 두 FULL trace의 `NativeTextPostings/49`는 각 1회 완료했다. 이 후보의 Large는 실행 중이고, quiet Off와 06.4 최종 후보 수용은 남아 있다. [릴리스 결속](/Users/songmin/Library/Caches/quanta-index/nc-text-v2-main-admission.jsf2i3bv/release/pair.json) · [Record 원장](/Users/songmin/Library/Caches/quanta-index/nc-text-v2-main-admission.jsf2i3bv/records.json)

11월 21일 같은 데몬의 첫 Large는 ENOSPC로 exit 101/body 0, 다음 재시도는 본문 1건 시작 후 terminal 없이 중단됐다. 종료를 확인하고 동일 동결본을 재접수했다. quiet Off는 부하 109.91/8.0·외부 Rust 3개로 BLOCKED/exit 75, Caddy·etcd 각 0/2였다. [재시도·입장 원문](../../../ARCHIVE-INDEX.md#benchmark-dispatch-and-diagnostic-preimages)

11월 21일 22:41 KST 같은 동결 Main과 릴리스 데몬으로 Large **VERIFIED · 1/1 · exit 0 · 172.802초**. 4,096파일의 소스와 repo 순위가 두 번의 데몬 프로세스 재시작 뒤에도 유지되는지를 확인했다. 실행 전후 동결 입력과 릴리스 바이너리 SHA가 일치했다. 이번 결과는 동결 후보의 07.4 본문 검증이다. 06.4 최종 후보 수용과 Caddy·etcd quiet Off 각 2회는 남아 있다. [Large terminal](/Users/songmin/Library/Caches/quanta-index/nc-text-v2-main-admission.jsf2i3bv/large-v2.d62tuyor/result.json) · [Nextest 로그](/Users/songmin/Library/Caches/quanta-index/nc-text-v2-main-admission.jsf2i3bv/large-v2.d62tuyor/nextest.log)

11월 21일 23:11 KST와 23:40 KST의 quiet Off 입장은 각각 부하 390.72/8.0·외부 Rust 1개, 216.39/8.0·외부 Rust 3개로 BLOCKED였다. 마지막 20분 대기는 exit 75, Off 본문 0건, Caddy·etcd 각 0/2다. 기존 Record·Large 결과만 해당 동결본에 유지한다. [호스트 입장 원문](../../../ARCHIVE-INDEX.md#benchmark-dispatch-and-diagnostic-preimages)

11월 22일 후속 리뷰에서 quiet Off 재개에 필요한 회차별 증거를 보강했다. 보관된 두 Record의 원본 trace·검증 결과·Work를 다시 대조하고 SDK 재실행 없이 SHA를 고정했다. Off 회차 수용은 동일 호스트의 입장 전·공유 잠금 보유 중·실행 후 영수증과 SDK 원본 결과를 재검사한다. 정상 수용과 증거 누락·변경·서로 다른 호스트·잘못된 부하 상한을 포함한 반례 5건을 검증했다. Large 테스트는 성공한 FULL 게시 ACK 시간을 전체 본문 시간과 별개로 기록한다. [Off 검증기](/Users/songmin/Library/Caches/quanta-index/nc-text-v2-main-admission.jsf2i3bv/qualify.py) · [Large ACK 기록](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/large_restart.rs#L653)

11월 22일 01:16 KST 보강한 실행기로 quiet 호스트 입장을 20분간 확인했다. 마지막 1분 부하 **69.84 / 상한 8.0**, 외부 Rust **4개**로 **BLOCKED · exit 75**로 종료됐다. Caddy·etcd Off는 각각 **0/2**다. 기존 동결 소스에 TEXT scratch 계측과 Large ACK 테스트 파일 두 개를 얹은 집중 회귀는 공유 빌드 잠금을 기다리고 있다. [quiet 입장 종료](/Users/songmin/Library/Caches/quanta-index/nc-text-v2-main-admission.jsf2i3bv/quiet-post-review.27h2yob3/terminal.json) · [집중 회귀 입장 로그](/Users/songmin/Library/Caches/quanta-index/nc-text-v2-main-admission.jsf2i3bv/proof-repair.4pps9jzo/lexical.log)

## ANN과 Hybrid

TEXT의 동결 입력 3,084개를 사용한 `release-cohort.ma7fmqs6`는 03:17 KST 공유 잠금 대기 1,800초에서 **BLOCKED · exit 124 · compiler 0 · 본문 0**으로 종료했다. 원 로그를 기존 TEXT 오너에게 인계했다. 이 회차에서 Embed/Core 컴파일은 시작되지 않았다. [동결본 원 로그](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-postboot.MHHgvS/release-cohort.ma7fmqs6/nextest.log>)

Native Text `fix2`는 Semantic release 라이브러리 컴파일을 지나 `quanta-index-embed`의 `ProviderBudgetLedger::with_http_attempt` 미해결과 후속 타입 오류에서 **exit 101 · 본문 0**으로 끝났다. 현재 Main의 Core 소스에는 해당 메서드가 있다. 동결한 의존성에서 원 TEXT 선택을 다시 확인해야 하며, 최종 후보의 SDK60과 Large는 **NOT_RUN**이다. [fix2 원 로그](</Volumes/Extreme SSD 1/build-cache/nc-text-v2-postboot.MHHgvS/fix2/nextest.log>) · [TEXT 원장](../../nov-12-native-cutover/tickets/NC-TEXT-build-final.md#current-combined-dependency-status)

**07.5 실행과 입장**은 [중앙 07 잔여](../../dec-8-index-closeout/REMAINING.md#semantic-validation)에서만 추적한다. [원 두 selector와 합격 조건](../../nov-21-bugbash-source-advance-4k/04-product-acceptance.md#고정한-실행과-판정) · [이전 입장 및 실행 이력](../../../ARCHIVE-INDEX.md#2026-12-12-r09-product-qualification-summaries)

| Root/F에 남은 인수 | 수용 조건 |
| --- | --- |
| 물리 reclaim · reopen | 현행 출하 후보에서 마지막 pin 해제와 delete/merge 후 실제 파일 회수와 시간, 재오픈 결과를 확인한다. [B130 동결 결과](../../../ARCHIVE-INDEX.md#retired-nc-b-semantic) |
| Legacy semantic fallback 0 | Native Catalog의 Lance region으로 실제 build/search/restore를 실행하고 같은 관측에서 각각 fallback 0을 확인한다. **NOT_RUN**. [원 수용 기준](../../nov-12-native-cutover/DOD.md#최종-제거-및-증거-체크리스트) |
| 서명 설치 신원 | 동일 Q ELF·S 빌드·설치 세대의 서명 readback, Native 선택/root·BOOT·설정·정책을 인수한다. **BLOCKED**. [07.1 공급](#signed-install-intake) |

- [ ] **07.6** 기존 F-EVAL 오너가 RRF·ANN·lexical의 실제 동일 view 후보 캡처를 블라인드 입력으로 내고 독립 심사 결과를 원 qrels로 인수한다. 심사 입력에는 검색 경로·순위·점수를 숨기고, 판정에 쓰는 qrels는 원 캡처와 파일 universe에 결속한다. 최소 답변 가능 **100질의/12저장소**, 식별자·hard negative와 무정답 **각 30/4** 및 사전 산정 표본을 적용한다. DEV/EVAL 독립성, timeout 분모와 원 품질 기준을 대조한다. 파일 MRR@10 **+0.02 이상**·저장소 단위 95% 하한 **>0**, Recall@10 하한 **≥−0.01**, 식별자 MRR 차이 **≥−0.01**, 무정답 오탐 차이 **≤+0.01**이다. N3/N4/N5는 DEV에 사용한다. [EVAL 계약](../../nov-12-native-cutover/DOD.md#독립-홀드아웃-실행과-판정) · [원 승격 기준](../../nov-12-native-cutover/DOD.md#이번-이전의-추가-승격-기준)

11월 21일 원 source-only index에 기록된 B08 개발 `release.json`의 SHA-256 `67610c74a57878b6ca69005639f7debf3cba2703cce666377e75a8beaa911ef8`를 실제 파일에서 확인했다. `benchctl.py corpus validate`는 보존 Git 번들 **10개·exit 0**을 확인했다. 개발 코드 **6,477파일**과 EVAL target·parent의 각 **8,197파일**을 다시 해시하고 기존 v3 검사를 적용한 결과 두 쌍 모두 upstream·commit·정확·근접 코드 중복이 0건이었다(123.53초·exit 0). 검증 범위는 해당 보존 릴리스의 소스다. 전체 DEV123/V47 질의 패밀리와 독립 qrels는 **BLOCKED**, 실제 Hybrid 비교는 **NOT_RUN**이다. [B08 보존 릴리스](</Users/songmin/Documents/code-new/qi-b08-closeout-20261004-2i72kj91/release-development/release.json>) · [기존 소스 분리 검사](../../../../tools/benchmark/corpus_binding.py#L439)

split manifest의 `query_family_ids`에 객체나 혼합 타입이 들어오면 정렬·중복 검사에서 `TypeError`가 발생했다. 항목 타입·문법을 먼저 검사해 기존 `EvidenceError`로 거절하도록 수정했다. 두 재현은 수정 전 **2 FAIL·exit 1**, 수정 후 `pytest -q tools/ci/tests/test_corpus_binding.py -k split`은 129개 과거 revision을 포함해 **17/17 VERIFIED·exit 0**이다. [검증기](../../../../tools/benchmark/corpus_binding.py#L316) · [회귀](../../../../tools/ci/tests/test_corpus_binding.py#L748)

**11월 23일 DEV/EVAL 원 입력 재대조.** B08 작업 폴더의 `split-manifest.json` **32개**를 파싱했다. 모두 개발 저장소 10개와 holdout 12개를 기록하며 개발 `query_family_ids`는 각각 **0개**다. 보존 q20은 `complete_dev123=false`이고, 현재 후보의 준비 목록은 `qrels_created=false`, `sdk_executed=false`다. 전체 DEV123/V47 질의 패밀리 분리와 독립 심사는 **BLOCKED**다. [B08 split 예시](/Users/songmin/Documents/code-new/qi-b08-closeout-20261004-2i72kj91/mechanical-capsule-preparation/split-manifest.json) · [보존 q20](</Volumes/Extreme SSD 1/build-cache/repoqa-f-eval-git-ll7r_mmy/retained-q20-inputs.json>) · [준비 목록](</Volumes/Extreme SSD 1/build-cache/repoqa-f-eval-git-ll7r_mmy/native-review-input-v1/prepared-inputs.json>)

원 DEV source-only 목록의 Caddy `18ab0f955fc1075d7727c7658dbfb734c673a5c9`를 보존 Git 객체에서 복구했다. `git fsck --full` 통과, tracked **608**, `code_only` **309**파일, universe SHA-256 `db9d89abaf329f2c12ea84fb301d38b0254e3cb43164538b2e72146c27cf0c79`다. target과 parent의 각 **8,197**파일을 다시 해시한 뒤 기존 v3 기준으로 비교했고 양쪽의 upstream·revision·정확·근접 코드 중복은 0건이었다(58.41초·exit 0). 이 검증은 해당 revision의 보존 소스 범위다. 원 릴리스 번들은 부재하고 전체 DEV 분리·독립 qrels·실제 SDK 품질 판정은 여전히 미수용이다. [Caddy Git 소스](/Users/songmin/.codex/a88-gq0uxqug/go-transfer-src/caddy/18ab0f955fc1075d7727c7658dbfb734c673a5c9)

11월 22일 블라인드 qrels 재생기는 두 리뷰와 재정의 양식 SHA가 서로 다른지 검증한다. 기존 소비기는 같은 양식 SHA를 다른 역할에서 재사용한 라벨을 수용했다. 리뷰 간 중복과 재정의 리뷰 재사용 회귀를 추가했다. 관련 Python 회귀 **324/324**가 통과했다. 실제 SDK 캡처·독립 심사·품질 평가는 **NOT_RUN**이다. [라벨 소비기](../../../../tools/benchmark/retrieval/holdout_review.py) · [회귀](../../../../tools/ci/tests/test_holdout_review.py)

**14:52 KST 심사자 동일성 수리.** 동일 ID에 가장자리 공백이나 탭을 붙이면 양식 발급·Native 라벨 재생·최종 승인 파서에서 다른 심사자로 취급됐다. 공용 평가기의 동일성 비교를 세 경로에 적용하고 영수증에는 제출된 ID를 보존한다. 수정 전 발급·재생 **3 FAIL**, 최종 승인 **1 FAIL**을 재현했다. 수정 후 holdout review·Native file evidence **273/273**, 최종 승인과 고정 영수증 집중 선택 **3/3**을 확인했다. 독립 심사와 Hybrid 승격 실측은 **NOT_RUN**이다. [공용 비교](../../../../tools/benchmark/retrieval/evaluator.py#L163) · [최종 승인](../../../../tools/benchmark/retrieval/run.py#L2894)

**15:14 KST Native 품질 판정 입력 경로 수리.** 이전 승인기는 재생 중 cohort·심사 목록·영수증의 심볼릭 링크가 교체돼도 최초 해석 경로의 해시만 확인했다. 공개 입력 세 종류를 같은 바이트의 다른 파일로 바꾼 경우에 종전 품질 승인기가 거절하지 않았다. 이제 선언 경로의 현재 대상도 처음 재생한 경로와 대조한다. 수정 전 **3 FAIL**, 수정 후 `test_native_file_decision.py`·CLI·native file evidence·holdout review **349/349 · exit 0**이다. 이 결과는 평가기 회귀다. 실제 서명 SDK 캡처, 독립 블라인드 심사와 Hybrid 실측은 **NOT_RUN**이다. [판정기](../../../../tools/benchmark/retrieval/native_file_decision.py#L845) · [회귀](../../../../tools/ci/tests/test_native_file_decision.py#L346)

## 원 E07과 비교

### 출하 벤치와 비교 입력

첫 페이지의 코드 RCA·로컬 기준선·후보 선정은 [Pack 착수·검증](../../dec-8-index-closeout/REMAINING.md#pack-cutover)를 사용한다. 이 절의 기존 Linux release 비교, 승인 공급과 07.8 합격선은 제품 원장에서 판정한다.

- Large의 release 데몬 경로·SHA는 원 helper에 넘기고 준비·두 재시작·종료 뒤 같은 파일을 검증한다. 표준 4,096-file 재시작 seed `5864059738136528177`과 준비 SDK 300초·서버 120초를 유지한다. F1/F2 규모 실행은 별도 seed 42를 쓴다. [Large 본문](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/large_restart.rs) · [실행 파일 결속 ADR](../../../adr/SEP-26-003-retrieval-evidence-custody-and-qualification.md#native-large-executable-binding)
- Mixed는 같은 서명 설치의 release 데몬 SHA·config와 벤치 호출 도구의 고정 빌드 영수증을 요구한다. 관리 `bench` profile·사전 빌드 진단은 원 실행 범위에 귀속한다. 출하 비교는 source·모델·요청·필터·결과 단위·후보 깊이와 Linux/cache를 고정하고, 매 회차 새 루트에서 실행한다. 비교 기능이 다른 경우 공통 기능은 짝비, 새 기능은 절대 기준과 독립 gold를 적용한다.
- SDK60은 `native_corpus`에 원 root/manifest SHA/commit·질의·출하 데몬을 전달한다. 기존 `build-test.lock` 아래 quiet-host 입장과 실제 Off를 같은 실행권으로 수행한다. 같은 후보와 입장의 앞 두 Off 회차는 각 비교에서 재사용할 수 있다. 준비·submit→ACK·조회·재오픈을 따로 기록한다. 타임아웃·거절·부분 응답은 원 분모에 남기고 환경 무효만 재실행한다. 기준본 실패로 짝비를 계산할 수 없으면 실패를 기록하고 해당 비교 판정을 보류한다. [원 SDK 인수](#sdk60와-large)

- [ ] **07.7** 동일 출하 SDK/daemon의 signed Mixed·E07 원 SLO/비용과 별도 HybridFile **960초 p95≤100ms/p99≤500ms**를 확인한다. 실제 요청과 deadline 위반·환경 무효를 원 분모와 함께 보존한다. F2는 부모/자식 terminal의 `case_exit=0`, `status=VERIFIED`, `product_verified=true`를 대조한다. [원 E07 프로필](../../oct-22-finalizing/E07-performance-operations.md#fixed-profiles-and-oracles) · [승격 기준](../../nov-12-native-cutover/DOD.md#이번-이전의-추가-승격-기준)
- [ ] **07.8** 이전 서명 릴리스와 삭제 전 Native **각각**에 대해 동등 기능·같은 Linux 조건으로 `AB`/`BA` 교대 **5쌍**을 실행한다. submit→ACK와 회차별 조회 p95의 짝비 중앙값을 각각 **≤1.05**로 확인하고, 절대 SLO·peak RSS/공간 기준과 원값을 기록한다. [원 비교 기준](#출하-벤치와-비교-입력)
- [ ] **07.9** **pin 해제 연속 실패 뒤 회수 재개.** 단기 조회 ticket의 해제가 Catalog 오류로 두 번 실패하는 경우를 주입한다. 디스크·Catalog가 정상화되면 원래 pin이 데몬 재시작 없이 정산되고, 마지막 해제 후 E07 회수 기준(60초 안 reclaimable debt 0) 안에 회수되는지 확인한다. 살아 있는 세션의 만료된 pin이 회수를 계속 막는 경우도 따로 기록한다. 기준에 미달하면 출하 결함이다. [ticket 해제](../../../../crates/quanta-index-kernel/src/ticket.rs#L223) · [보존 조건](../../../../crates/quanta-index-catalog/src/native/authority/retention.rs#L518) · [E07 회수 기준](../../oct-22-finalizing/E07-performance-operations.md#dod) · [보강 계획 P1](../../nov-24-native-enhancement/readme.md#p1--ide에이전트-기능과-운영-안정성)
  - **11월 24일 구현 합류 (레인 D2, main 작업 트리 반영·미커밋).**
    - **소유 모델.** ticket은 Catalog가 해제를 확인할 때까지 pin을 소유한다. 명시적 해제가 실패해도 소유자로 남고, `Drop`의 마지막 재시도까지 실패하면 새 `CatalogReadPort::abandon_ticket`으로 그 pin을 발급한 Catalog에 넘긴다. Catalog는 이를 프로세스 로컬 큐에 두고, 기존 `recover_read_sessions` 라운드가 먼저 정산한다. 삭제는 `(ticket, fence)` 키로 정확히 한 번 일어난다. 프로세스가 죽으면 죽은 세션 복구가 맡는다. 타이머나 sleep은 쓰지 않는다.
    - **수용 `VERIFIED` (레인 보고).** 실제 SQLite Catalog에서 두 번째 연결이 `BEGIN IMMEDIATE`를 잡아 해제를 두 번 실패시킨 뒤 잠금을 푼다. 복구 한 라운드에서 재시작 없이 pin이 정확히 한 번 정산되고, 같은 세션의 새 pin은 건드리지 않으며, 그 뒤 뷰가 퇴역한다. 수정 전에는 pin이 1개 남아 실패하는 것을 확인했다. kernel lib 153/153, `native_query_session` 31/31, catalog 관련 55건.
    - **기록한 현재 동작.** 살아 있는 세션의 pin은 lease가 만료돼도 소유자가 해제할 때까지 회수를 막는다(`blocked_by_pin_or_work` 설계).
    - **감사 보완 D2c (레인, 미합류).** 큐의 pin 하나가 계속 실패하면 라운드 전체가 실패해 죽은 세션 정리까지 막히던 문제를 고쳤다.
      - pin마다 한 번씩 따로 정산한다. 실패한 pin은 오류를 기록한 채 큐 뒤로 가고, 라운드는 나머지 pin과 죽은 세션 정리를 이어간다.
      - `ReadSessionRecoveryPage`에 `abandoned_settled`·`abandoned_deferred`를 추가했고, `SqliteCatalog::abandoned_read_pins()`로 큐와 마지막 오류를 볼 수 있다.
      - 실제 SQLite trigger로 한 pin의 삭제를 계속 실패시킨 테스트에서, 1라운드 결과는 (정산 1, 보류 1)이고 죽은 세션도 함께 복구됐다. 고장 중인 2라운드는 (0, 1)이면서 라운드 자체는 성공했다. trigger를 지운 뒤에는 (1, 0)이 되고 중복 정산은 없었다.
      - 수정 전에는 라운드 전체가 `Err`로 실패했다. catalog 56건 `VERIFIED`. 통합 기준선에서 kernel lib 153/153·`native_query_session` 31/31 `VERIFIED`. main·통합 기준선에 반영했고 커밋은 하지 않았다.
    - **D8 합류: 해제가 maintenance를 스케줄하지 않던 제품 결함 수정 (main·통합 기준선, 미커밋).**
      - 결함: retention Views sweep은 커서 아래에서 해제된 뷰를 wrap되거나 head probe가 돌 때까지 미뤘다(최대 약 3×scope×`head_probe_every`×interval). reclaim의 read recovery도 head probe 때만 돌았다(최대 300초). 그래서 E07의 60초가 설정에서 따라 나오지 않았다.
      - 수정: Catalog가 커밋 뒤에만 프로세스 로컬 `MaintenanceDemand`를 기록한다. 기록하는 경우는 명시적 해제(scope), abandon과 보류된 정산(read recovery), 복구 중의 해제(scope), 퇴역(reclaim)이다. pump는 retention과 reclaim 라운드 직전에 demand를 꺼낸다. retention은 해제된 scope를 맨 앞에 두고 Views를 head부터 다시 보며, reclaim은 read recovery를 pending으로 두거나 head probe를 한다. 설정한 주기는 바꾸지 않았고 시간 기반 재시도도 없다.
      - 수용 `VERIFIED` (시계 없음): 실제 Catalog·FileObjectStore·kernel에서 pump 라운드 함수를 순서대로 실행했다. `head_probe_every` 64로 head probe가 돌지 않게 했다. 명시적 해제는 retention 1회로 퇴역하고 reclaim 1회로 debt 0이다. abandoned pin은 reclaim(정산), retention(퇴역), reclaim(debt 0) 순이다. demand를 하나씩 끄면 해당 테스트가 실패한다. 런타임 pump·retention·reclaim 48/48, catalog 96건 중 기존 결함 1건만 실패한다(`filtered_ready_work_fills_limit_after_retired_front_row`, 변경 전에도 같다).
      - 11월 24일 Catalog 집중 재현은 `filtered_ready_work_fills_limit_after_retired_front_row`가 작업 입력의 정렬을 확인하는 단계에서 실패했다(`InvalidInput("work actions must be sorted and unique")`). 테스트는 입력을 canonical key로 정렬한 뒤 실제 ReadyWork 첫 행을 제외하고 다음 행으로 limit 1을 채우는지 확인한다. 수정 뒤 본문은 `NOT_RUN`이다. 같은 실행의 수요 전달·staged receipt 회귀는 **5/5** 통과했다. [수정한 테스트](../../../../crates/quanta-index-catalog/src/native/authority.rs#L9327)
      - 설정 경계: 명시적 해제는 `retention.interval + reclaim.interval` 안, abandon 경로는 `retention.interval + 2×reclaim.interval` 안이다. 단 drain이 한 라운드 `max_steps_per_round` 안에 들어가고, 뷰가 head에서 `page_limit` 안에 있어야 한다. demand는 프로세스 로컬이라 재시작하면 주기적 head probe로 돌아간다.
      - **D9 합류: 제품 설정 검증으로 강제 (main·통합 기준선 `c7c2b5229`, 미커밋).**
        - `native_release_deadline.rs`에 `NATIVE_RELEASE_RECLAIM_DEADLINE`(60초, E07 DoD 링크)과 `validate_release_reclaim_deadline`을 두었다. 위반하면 typed `NativeReleaseDeadlineError`로 거절한다.
        - 설정 조건은 (1) `scope 수 × retention.interval + 2×reclaim.interval ≤ 60초`(넘침도 초과), (2) reclaim `max_steps_per_round ≥ MAX_VIEW_ROOTS`(7, 퇴역한 뷰 하나가 내놓는 루트 수), (3) retention `page_limit ≥ 1`이다. D9의 한 scope 식을 다중 scope에 맞게 보강했다. 대상 뷰에 첫 Views 페이지에서 도달하는 조건에서의 주기 상한이며, 뒷 페이지와 실측은 [D02](../../dec-8-index-closeout/REMAINING.md#independent-full)에 남겼다.
        - 저장소 안 설정 5개가 (2)를 어기고 있었다(`max_steps_per_round: 1`). 최소 준수값 7로 바꾸고, 그에 맞춰 work bytes를 939,524,096으로 올렸다. 그중 harness `mixed_native_config`는 E07·DSL history 프로필이라, 기록된 DSL 증거의 `config_template_sha256`이 달라져 다시 기록해야 한다(05.6 원장 확인 필요).
        - 수용 `VERIFIED`: 단위 테스트(정확히 60초는 수용, 초과·6 step·page 0은 거절)는 먼저 실패하는 것을 확인했다. 제품 데몬 거절 매트릭스 2건은 배선을 빼면 실패한다. pump·retention·reclaim 49건, product 6건, kernel lib 154·`native_query_session` 31. `native_lifecycle` 6건 실패는 D1 때 기준선에서 확인한 목록과 같다(그중 1건은 외부 `QIMAP006`).
      - **D10 합류 (main·통합 기준선, 미커밋).**
        - drain이 자식을 enqueue하면 커밋 뒤 reclaim demand를 기록한다.
        - D8의 demand 처리(head probe 강제)는 head 라운드가 1 step만 처리해서, 커서 아래 자식 10개에 10라운드가 걸렸다. 이를 바로잡아 demand가 오면 다음 라운드가 큐 head부터 전진 sweep을 다시 시작한다. 이 수정으로 D9의 "한 라운드에 루트 7개" 주장도 참이 된다.
        - 모델 큐 테스트(4 step/라운드, 매 라운드 새 키 유입)에서 남은 자식 수는 [6, 2, 0], 즉 ceil(10/4)=3라운드다. D8 방식에서는 [10, 10, 10]이었다(red).
        - 용량 조건(설정으로 강제하지 않음): drain은 ceil(S/`max_steps_per_round`)+L 라운드다. L은 연쇄 단계마다 생기는 조기 종료 라운드다. 그래서 E07 60초는 `retention.interval + (1+ceil(S/steps)+L)×reclaim.interval ≤ 60초`일 때 성립한다.
      - **D11 합류 (main·통합 기준선, 미커밋).**
        - 같은 라운드에서 자식을 enqueue한 step이 있고 경합된 키가 없을 때, 전진 sweep이 큐 끝에 닿으면 라운드 안에서 head부터 다시 시작한다. 그래서 drain은 정확히 ceil(S/`max_steps_per_round`) 라운드다. L항은 없앴고, E07 조건은 `retention.interval + (1+ceil(S/steps))×reclaim.interval ≤ 60초`다.
        - 다단 연쇄(S=11, 4 step) 모델 테스트에서 [7, 3, 0], 즉 3라운드다(수정 전 [5, 6, 2]로 4라운드). 경합 키를 같은 라운드에 다시 검사하지 않는 guard 테스트도 있다.
        - 기존 flake `native_automatic_reclaim_resumes_prepared_partial_child_drain_after_service_reopen`은 시계 대기 대신 pump의 큐 비움 라운드 관측(`NativeIndexService::reclaim_observation()`의 `wait_drained_after`, 두 번째 비움 라운드는 커밋 이후임을 보장)으로 확인한다. 원래 계약은 그대로이고, 부하 속에서 5회 연속 통과했다. 런타임 55, `native_index_uds` 17, product 6.
        - 감사 후속 D12: nextest에 강제 종료 기한이 없으므로, pump가 살아 있지만 진행하지 못하면 대기가 멈춰 버린다. 진행 없는 라운드 수로 typed `Stalled`를 내게 한다.
