# V03 · 단일 통합 오너와 서명 출하 인계

## 현황

**12월 11일 출하 판정 `BLOCKED`.** 로컬 등록 경로의 P10 및 P11 manifest는 0/5다. 승인 P10 Linux ELF와 같은 S/Q/G·resolver로 caller/kernel을 실행하고, 같은 ELF의 승인 대상에서 v2 actor·독립 observer·등록 Ed25519 키를 공급해야 한다. 발급자 강제 종료 뒤 재입장 회귀는 **NOT_RUN**이다. P07과 기존 출하 순서는 31번 설치 원장과 R14 수락을 따른다. [현행 출하 입력](../../dec-8-index-closeout/REMAINING.md#p11-release-verification) · [남은 회귀](../../dec-8-index-closeout/REMAINING.md#release-guard-verification) · [S/Q R14 중앙 수락](https://github.com/josongmin/semantica-codegraph-v2/blob/8d3dcd2755013cb13a5d0ac13b39bf7be3a0b406/docs/plans/nov-28-bugbash-structural-closeout/tickets/12-c05-c08-signed-supply.md#r14-central-runtime-acceptance)

### 이전 후보 기록

보존 후보의 집중 회귀와 Caddy·etcd Record, Large 결과는 각 동결 입력에 귀속한다. [03 설치 원장](../../nov-20-native-cutover-closeout/tickets/03-signed-published-cp2.md)의 S `2efdb35a328`·Q `28784da2692e+ovl-cb270e7e…` 준비 기록은 승인 Q **2/3**, S SQL **27/48**까지 확인했다. 이 준비본은 이후 물리 Source 경로가 유실되어 독립 검토 전에 퇴역했다. 퇴역 manifest `3c1f4e3b4c8b…`의 사유는 `PHYSICAL_SOURCE_MISSING`이며, 서명 Linux 설치·제품 실행은 `NOT_RUN`이다. [04.4](../../nov-20-native-cutover-closeout/tickets/04-maintained-test-migration.md)의 최종 유지 본문은 **0/128 `NOT_RUN`**이다. [08 활성화](../../nov-20-native-cutover-closeout/tickets/08-release-activation.md)의 T/A/B와 운영 증명은 열려 있고 저장된 aggregate는 `production_ready=false`다.

다음 P07 준비 실행 `p07-source-current-cohort.JWdBz8`은 Q 작업 트리를 수집하는 동안 overlay digest와 unstaged diff가 바뀌어 `SnapshotSourceDriftV1`, exit 1로 종료됐다. 이 실행의 후보 준비는 `FAILED`이고 서명·설치 본문은 `NOT_RUN`이다. 11월 25일 다시 확인한 활성 pin의 S·Q 물리 경로는 둘 다 부재했고, 후속 후보의 캡처·독립 검토 기록도 없었다. 기존 P07 경로에는 안정된 S·Q 입력, 독립 검토와 승인 pin이 필요하다. [준비 원로그](/Users/songmin/Library/Caches/quanta-index/p07-source-current-cohort.JWdBz8/prepare.log)

Q01 집중 실행 40/41과 수정 후 실제 CLI exact 1/1을 로컬 수용 범위로 인수한다. Q main `b2651153a`의 Q01 세 경계 수리와 `688493c12`의 D02 자동 Source scrub을 인수한다. D02의 합류 후보에서 Catalog **8/8** 및 로컬 데몬 재시작 **1/1**을 확인했다. 오프라인 일정 조회는 `336f20677`의 로컬 데몬·CLI **2/2**에서 확인했다. [D02 후속](../../dec-8-index-closeout/EVIDENCE.md#installed-cutover-callers)은 전역 고정 감사 명부와 항목별 상태 조회를 추가했다. 독립 FULL 안전 교체 및 승인 Linux 설치 수용은 D02의 남은 조건이다. 최신 후보 원장의 승인 S/Q 동결본과 동일 후보 P10 Linux ELF가 아직 없어 출하 입장은 `BLOCKED`다. Root/F가 승인 후보에 Q01의 Native 태그 83과 가산 Catalog 스키마를 결속한 뒤 `just rust-public-api`를 실행한다. V03의 서명 Linux 설치·이전 설치 복귀는 그 후보에서 실행한다. 공용 API 검사와 설치 본문은 `NOT_RUN`이다. [Q01 마감 순서](../../dec-8-index-closeout/EVIDENCE.md#j03-code-search-closeout) · [후보 원장](../../nov-23-repomap-retirement/04-integration-acceptance.md#candidate-custody) · [공용 API 검사](../../../../tools/ci/lint/check-public-api.py)

**출하 입력 기록 · 11월 30일 KST.** 외장 SSD는 마운트되어 있었고 정본 P07 CURRENT intake 경로 `/Volumes/Extreme SSD 1/rr-internal-controller/published-current-20261115`는 없었다. 당시 P10·P11과 배포·활성화·rollback은 `staged`였다. 같은 승인 Linux 데몬, 동결 S/Q·QBC, 운영 action/observer가 없어 출하는 **BLOCKED**, 새 설치 본문은 **0건 · NOT_RUN**이었다. 이전 P10의 1/1은 그 ELF에서 실행했다. [활성화 입력](../../nov-20-native-cutover-closeout/tickets/08-release-activation.md#release-gates) · [IFX150 수용 입력](../../dec-8-index-closeout/REMAINING.md#integration-validation)

## 작업 범위

C-04 제품 승인까지의 소유권과 순서는 [R04 설치 순서](../../dec-8-index-closeout/REMAINING.md#r04-installation-plan)에서 관리한다. 승인 controller는 같은 P07 lease 아래 V7 선택 CAS·FD6를 관측한 뒤 기존 발행기를 호출한다. 회귀와 승인 설치 실행은 기존 중앙 요청으로 수락한다. 같은 controller가 서비스 시작에서 공급하는 Q 봉인 V2의 독립 예약 판독은 Catalog CAS 직전까지 필요하다. V2 실행과 C-04 발행·History의 수락 기록은 각각의 기존 요청에 남긴다. 영수증 동기화 뒤 입력 재판독이 실패하면 보존 영수증을 먼저 대조하고 같은 요청으로 재개한다. [C-04 재개 계약](../../dec-8-index-closeout/EVIDENCE.md#c04-retained-approval-replay)

**12월 3일 P08 로컬 회귀.** 수락된 유휴 UDS 연결이 첫 프레임을 30초까지 기다려 SIGINT 종료의 5초 회귀에서 실패했다. IPC 서버는 종료 시 대기 중인 프레임 읽기를 깨우고 이미 입장한 요청의 응답을 마친 뒤 연결을 정리한다. 열린 유휴 연결과 부분 프레임을 동시에 닫으면서 진행 중인 응답을 온전히 쓰는 회귀를 추가했다. 수정 후 `cargow nextest run --locked --offline --no-default-features`에서 IPC 유닛 **218/218**, 서비스 정산과 실제 로컬 데몬 **2/2 `VERIFIED` · exit 0**이다. P08 서명 Linux 수용은 기존 릴리스 절차에서 확인한다. [수정 전](/Users/songmin/.codex/artifacts/quanta-cutover-contract-audit.OWvElEwP/runtime-nextest.log) · [수정 후](/Users/songmin/.codex/artifacts/quanta-cutover-contract-audit.OWvElEwP/shutdown-nextest.log)

**P08 로컬 main 반영.** `da00abf68`·`fb0f8176b`는 종료 코드와 수락 오류 시 읽기 중단·스레드 회수 검사를 반영한다. `fb0f8176b`에서 macOS 15.5 SDK를 지정하고 `./scripts/cargow --lane p08-ipc-lane test --locked --offline -p quanta-index-ipc --no-default-features --lib`를 실행해 IPC **216/216 `VERIFIED`**를 확인했다. 같은 테스트 바이너리에서 수락 오류, 패닉 정리, 정상 종료 테스트를 각 48회 실행해 **144/144 `VERIFIED`**를 확인했다. 위 220건은 앞선 작업본의 결과다. [수락 오류 회귀](../../../../crates/quanta-index-ipc/src/server/tests.rs#L44)

**P08 현행 소스 재실행.** `fb0f8176b`와 Rust 소스 및 Cargo 입력이 같은 로컬 main `da221b9c9`의 깨끗한 체크아웃에서 macOS 15.5 SDK로 `./scripts/cargow --lane p08-ipc-lane nextest run --locked --offline --no-default-features -p quanta-index-searchd-runtime --lib --test native_product_process`를 실행했다. 선택자는 `-E 'test(=native_release::native_signals_drain_peer_fds_and_required_maintenance_loss_stops_serving) | test(=native::native_closeout_tests::listener_pump_worker_and_provider_failures_remain_visible_after_all_joins)'`다. Nextest `977defc2-8ae9-4669-a8e6-aeab2e290f02`는 **2/2 `VERIFIED` · exit 0**이다. P08의 승인 서명 Linux 설치는 **`NOT_RUN`**이다. [서비스 정산](../../../../crates/quanta-index-searchd-runtime/src/native.rs#L3558) · [데몬 신호 종료](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process/native_release.rs#L849)

**12월 1일 재검증.** Quanta `cbd3161ec`는 `just rust-coverage-changed`가 보고서를 만들기 전에 기준 브랜치를 커밋 SHA로 고정한다. 빌드 도중 기준 ref가 HEAD로 이동해도 미실행 변경 줄을 검사하며, 없는 기준은 빌드 전에 거절한다. `9207cd461`은 checkout 검사와 변경 줄 계산이 원래 Git 객체를 사용하도록 한다. 로컬 replace ref가 다른 checkout 바이트를 숨기거나 기준 diff를 비울 수 있던 두 회귀를 재현해 수정했다. 변경 줄 검사 유닛·recipe 회귀 **40/40 VERIFIED**. 외장 SSD가 다시 마운트된 뒤에도 P07 CURRENT intake 경로가 없었다. 승인 설치본 접근은 **BLOCKED**, 서명 Linux·SDK 소비자 본문은 **0건 · NOT_RUN**이다. [커버리지 recipe](../../../../Justfile#L1254) · [회귀](../../../../tools/ci/tests/test_check_changed_line_coverage.py)

`fd14c261b`는 서명 설치 입력을 열기 직전에 일반 파일이 FIFO로 바뀌어도 판독기가 대기하지 않고 거절하도록 한다. 실제 FIFO와 열린 디스크립터를 사용하는 회귀를 포함해 퇴역·서명 검증기 로컬 테스트는 **171/171 VERIFIED**였다. [입력 판독](../../../../tools/ci/check-tantivy-retirement.py#L561) · [회귀](../../../../tools/ci/tests/test_check_tantivy_retirement.py#L34)

**12월 1일 후속 확인.** 호스트에서 외장 물리 디스크가 열거되지 않았고 `/Volumes/Extreme SSD 1` 마운트와 P07 CURRENT intake 경로가 모두 없었다. 승인 Linux 데몬·동일 S/Q 원본을 받기 전 설치·복구와 소비자 E2E는 **BLOCKED**, 현 후보의 실행 본문은 **0건 · NOT_RUN**이다. 독립 전체 파일 명부와 Source cut은 [S01](S01-corpus-reconciliation.md), D02 독립 FULL·CAS 절체와 같은 후보의 제품 수용은 [D02](../../dec-8-index-closeout/EVIDENCE.md#q-nov26-scrub) 담당이 이어서 확인한다.

**재마운트 후 재대조.** `/Volumes/Extreme SSD 1`은 다시 마운트됐다. 정본 `rr-internal-controller/published-current-20261115`과 상위 컨트롤러 경로는 여전히 없다. 외장에 남은 과거 `verified_custody` intake 네 건의 S 실행 루트도 모두 부재했다. 승인 S/Q·Linux ELF를 결속할 수 없어 설치·복구 및 소비자 본문은 **0건 · NOT_RUN**이다.

릴리스·CI 유닛 8개 파일의 합동 실행은 **665/667 · exit 1**이었다. 취소 회귀 두 건이 높은 호스트 부하에서 5초 안에 가짜 Nextest 준비 표식을 보지 못했다. 테스트 전용 준비 대기와 실행 제한을 각각 30초·45초로 설정하고, 신호 종료 상태와 정리 전 잠금 보유 검사를 유지했다. 수정 뒤 `uv run --frozen --offline --extra dev python -m pytest -q tools/ci/tests/test_cargow_resource_admission.py`에서 네 가지 취소 조합을 포함해 **37/37 VERIFIED · exit 0**이었다. [취소 회귀](../../../../tools/ci/tests/test_cargow_resource_admission.py#L126)

12월 2일에는 깨끗한 Q main `03b8bc571` 스냅샷에서 같은 8개 파일을 다시 실행했다. 현 스냅샷에서 수집된 **666/666 VERIFIED · exit 0**이었다. [실행 로그](/Users/songmin/Library/Caches/quanta-index/session-hardening-dec01/release-ci-python-recheck-03b8bc571.log)

```bash
uv run --frozen --offline --extra dev python -m pytest -q \
  tools/ci/tests/test_{check_changed_line_coverage,check_tantivy_retirement,check_proof_authority,paired_r5_result,paired_cargo_resolution,run_local_test_scope,cargow_lane_env,cargow_resource_admission}.py
```

**12월 3일 Cargow 자동 searchd 핀.** Q `1554a79fe`는 선행 Cargo의 성공한 JSON에서 해당 패키지의 실행 파일을 확인하고, 협력 빌드 슬롯을 반납하기 전에 호출별 디렉터리로 복사한다. 동일 레인의 다음 빌드가 공유 실행 파일을 바꾼 뒤에도 첫 Nextest에서 이전 호출의 복사본이 실행됐다. 산출물 누락·중복과 실패는 Nextest 진입 전에 멈추며, 복사 중 SIGINT/SIGTERM은 exit 130/143으로 끝나고 임시 파일과 슬롯을 정리했다. Cargow·resource-admission·CI 선택 및 소스 결속 Python 회귀는 **97/97 VERIFIED · exit 0**이었다. [래퍼](../../../../scripts/cargow#L402) · [동시 실행 회귀](../../../../tools/ci/tests/test_cargow_resource_admission.py#L707)

Cargo 1.92.0·Nextest 0.9.104 무의존성 워크스페이스에서 `./scripts/cargow --lane host-config-fixture-lane --offline --config 'build.target="aarch64-apple-darwin"' nextest run --workspace --locked --no-tests fail --status-level pass`를 실행했다. 기존 래퍼는 선행 빌드 성공 뒤 기본 경로 검사에서 **0건 · exit 1**, 수정본은 복사본을 실행한 테스트 **1/1 VERIFIED · exit 0**이었다. 이 실행은 격리 fixture와 Command Line Tools SDK를 사용했다. 실제 Quanta Rust 워크스페이스와 서명 Linux 출하 본문은 이 변경에서 **NOT_RUN**이다.

**12월 4일 Coverage 데몬 실행 파일.** 직접 `cargow llvm-cov nextest --workspace`에서 먼저 만든 데몬은 비계측이었다. Cargo 1.92.0·Nextest 0.9.104·cargo-llvm-cov 0.8.5의 무의존성 워크스페이스에서 기본 설정은 데몬의 `cfg(coverage)` 불일치로 **0/1 · exit 100**, `--no-cfg-coverage`는 본문 **1/1** 뒤 데몬 실행 줄의 LCOV 횟수가 **0**이라 실패했다. Cargow는 cargo-llvm-cov의 외부 계측 빌드 환경을 사용하고, 실제 Cargo JSON 산출물을 복사한다. 협력 모드에서 정리·선행 빌드·Nextest·보고서가 한 슬롯과 같은 coverage target을 사용한다. 로컬과 CircleCI의 워크스페이스 LCOV 수집도 이 경로로 진입한다. [래퍼](../../../../scripts/cargow) · [실제 실행 회귀](../../../../tools/ci/tests/test_cargow_searchd_coverage.py) · [CircleCI](../../../../.circleci/config.yml)

**12월 4일 로컬 릴리스 정책 완료.** 깨끗한 Q `b4bf57d25135`에서 V03·P11 운영 결과와 증명 권위의 Python 정책 회귀 **213/213 · exit 0**을 검증했다. [실행 원장](../../oct-22-finalizing/VALIDATION.md#dec-04-v03p11-로컬-릴리스-정책-검증)

**12월 4일 출하 입력 확인.** 최초 확인에서는 외장 볼륨과 정본 P07 CURRENT 경로가 둘 다 없었다. 같은 날 재대조에서 외장 볼륨은 다시 마운트됐고 정본 P07 CURRENT 경로는 여전히 없었다. 승인된 동일 S/Q 후보와 P10 Linux ELF·서명 설치본, Native 절체의 offline Catalog 기준점과 fenced producer outbox 입력은 **BLOCKED**다. 새 D02 독립 FULL/CAS, P10·P11 및 소비자 E2E는 **0건 · NOT_RUN**이다. [D02 수용](../../dec-8-index-closeout/REMAINING.md#independent-full) · [후보 원장](../../nov-23-repomap-retirement/04-integration-acceptance.md#candidate-custody)

같은 Rust 도구와 macOS 15.5 SDK를 사용한 집중 pytest는 **46/46 VERIFIED · exit 0**이다. 실제 Nextest 네 호출은 각각 **1/1**이며, 각 호출에서 private 데몬이 실행한 줄의 LCOV 횟수가 정확히 1이다. 데몬 패키지를 테스트 목록에서 제외한 실행과 기존 수집 함수의 실행을 포함한다. 다섯 번째는 필터가 **0건**을 선택해 Nextest exit 4를 전달했고 LCOV를 남기지 않았다. Cargow 입장·취소·레인 pytest는 **177/177 VERIFIED · exit 0**이다. 전체 Quanta workspace LCOV와 hosted CircleCI 실행은 **NOT_RUN**이다.

- 공유 SDK/daemon 설정·등록·CI·출하 manifest 수정은 V03 한 통합 오너가 순서대로 합친다. Q01–Q03 승인 결과와 S01–S02, D01–D02, V01의 기존 소유 결과를 입력으로 받고 중복 검증 레인을 만들지 않는다.
- 동일 source/Cargo·feature·설정·정책·바이너리와 Linux 설치 신원을 [04 유지 테스트](../../nov-20-native-cutover-closeout/tickets/04-maintained-test-migration.md), [05 공개 호출자·벤치](../../nov-20-native-cutover-closeout/tickets/05-bench-callers-hosted-ci.md), [06 퇴역](../../nov-20-native-cutover-closeout/tickets/06-tantivy-retirement.md)의 원 증거와 대조한다.
- [09.3a 정책](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#093--nativezoekt-동일-조건-비교의-입력과-합격선)을 최종 후보 확정 전에 인수한다. V02 결과는 Zoekt 비교가 출하 게이트로 확정된 경우에 필수 입력이다. I01–I03은 해당 IDE 기능을 출하할 때 수용하고, P01–P03은 각 개선 범위와 기존 제품 게이트에 따라 인수한다.

**12월 7일 출하 경계 재판독.** Q 로컬 FD6 History BOOT 후계 1/1과 Linux Legacy History 1/1의 집중 증거를 원 후보에서 인수한다. P07 CURRENT·승인 V5/V7·유효 lease의 서명 설치 공급은 `BLOCKED`다. `proof-authority.toml`의 paired P11 및 deployment·activation·rollback은 `staged`이며 실제 대상 action과 독립 observer가 필요하다. [Q 릴리스 합류](../../dec-8-index-closeout/EVIDENCE.md#q-release) · [P11 등록](../../../../tools/ci/proof-authority.toml#L635)

## 완료 조건

- [x] **P08 로컬 종료 수리와 회귀.** `da00abf68`·`fb0f8176b`가 main에 포함돼 있다. 유휴·부분 프레임 연결을 닫고 입장한 응답과 유지보수 종료를 정산하는 로컬 검증은 위 P08 실행에 귀속한다.
- [ ] 같은 승인 Linux에서 [09.1](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#091--sdkcli-기본-text를-native에-연결)의 공개 SDK·CLI 결과와 별도 CLI 프로세스의 고정 뷰 이어 읽기, [09.2](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#092--본문-질의-df-사전-거절의-정책-결정과-목표치)의 Tree·Layered 4,097파일 희소 AND·넓은 OR typed 거절을 확인한다. Q02의 같은 후보 필터·Source 결속을 함께 수용한다. [Q01 완료 기록](../../dec-8-index-closeout/EVIDENCE.md#j03-code-search-closeout) · [Q03 완료 기록](../../dec-8-index-closeout/EVIDENCE.md#j04-regex-budget-closeout)
- [ ] S01–S02·D01–D02·V01의 기존 결과와 [04.4](../../nov-20-native-cutover-closeout/tickets/04-maintained-test-migration.md)·[05.6](../../nov-20-native-cutover-closeout/tickets/05-bench-callers-hosted-ci.md)·[06.4/06.5](../../nov-20-native-cutover-closeout/tickets/06-tantivy-retirement.md)의 기존 분모를 같은 후보·본문·원 영수증에 결속한다.
- [ ] [03](../../nov-20-native-cutover-closeout/tickets/03-signed-published-cp2.md)의 승인 Linux 서명 설치·복구와 [07.3–07.8](../../nov-20-native-cutover-closeout/tickets/07-product-qualification.md)의 SDK60, Large, ANN4K/whole SDK, 독립 Hybrid, E07 및 두 기존 기준본 비교를 각 원 오너 결과로 확인한다. Zoekt 수치는 09.3a 승인 범위만 적용한다.
- [ ] [08.1–08.7](../../nov-20-native-cutover-closeout/tickets/08-release-activation.md)의 격리 T, 통합 A, 코드 자격, 실제 운영 입력·선택 CAS, 통합 B/P11, 최종 aggregate를 순서대로 인수한다. 첫 durable commit 전 복귀와 이후 restore-forward를 구분하고, 필수 `FAILED`·`BLOCKED`·`NOT_RUN`이 남으면 승인하지 않는다.

## 의존·인계

기존 D/E08/F 및 각 코드·제품 오너가 원 영수증을 발급한다. V03은 동일 후보 결속과 공유 변경의 단일 합류를 책임지고, 운영 선택·최종 증명은 [08](../../nov-20-native-cutover-closeout/tickets/08-release-activation.md)의 권위에 인계한다. 새 검증 작업은 원 담당 티켓에서 실행·판정한다.
