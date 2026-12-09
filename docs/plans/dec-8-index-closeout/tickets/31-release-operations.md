# 31 · J07 자격, signed 절체 및 복구

31번은 CI 회귀와 C-04/D·P10/P11의 서명 설치·운영 증거를 기존 중앙 레인에서 수거한다. **제품 Tantivy 제거는 11월 22일 Q `f08990c96`에 합류했다.** 현행 Cargo 매니페스트·lock에는 Tantivy 의존성이 없고 정상 searchd는 Native 진입점을 사용한다. 기존 Legacy 저장 형식 판독 경로는 보존하며, 승인 old-Q는 호환성 검증에 사용한다. [데몬 진입점](../../../../crates/quanta-index-searchd-runtime/src/bin/quanta-index-searchd.rs#L6) · [제거 인수 이력](../../nov-20-native-cutover-closeout/tickets/06-tantivy-retirement.md)

남은 코드는 승인 controller의 C-04 발급 호출과 승인 대상용 P11 운영 어댑터·등록이다. 퇴역 전 유지 테스트의 동결 출하 증거는 [기존 04.4 원장 절차](#retained-test-evidence)를 따른다.

## 12월 9일 현재 상태

Q main `2faa30295`와 S 운영 호출부를 재대조했다. CI 취소 제어와 P11 v2 검증기는 합류했고, C-04 발급기의 서명 전 설치 결속은 Q `6283fff69`, P11 History terminal 수용은 Q `06f7669ff`에 있다. 두 후속 변경은 중앙 `READY_STATIC`이며 실행 본문은 각각 0건이다. 정식 P10·P11 paired와 P11 운영 세 등록은 `staged`다. 승인 설치 공급은 0/4 `BLOCKED`다. [C-04 정적 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-31-c04-installed-signing-preflight-overlay-v1.json) · [P11 정적 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-31-p11-history-fixture-overlay-v1.json) · [04 공급](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json)

| 범위 | 완료 근거와 남은 판정 |
| --- | --- |
| CI-01–04 | Q main `0662958d8`의 `nextest list` 취소 정리 위에 `02953c248`로 상위 proof runner의 최초 신호 1회 전달·성공 proof 미게시와 결합 회귀를 합류했다. 합성 취소 12/12와 metadata 6/6은 원 격리 후보에서 각각 exit 0이었다. 합류본의 130/143·자식 회수·잠금 재획득·proof 미게시는 일괄 검증에 남았다. [CI 원 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-31-w1-ci-collection-custody-v1.json) |
| 퇴역 후 유지 테스트 출하 증거 | Q `632517bfb`의 수집기가 기존 Lexical/Runtime 원장의 대체·보존 실명을 호스트·old-Q별로 묶는다. Q `2faa30295`의 `--list-roster`에서 128개 실명·17타깃·9패키지를 정적으로 다시 확인했다. 승인 Linux에서 출하 후보에 결속한 126+2 본문은 0/128 `NOT_RUN`이다. [기존 중앙 roster 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-31-w1-tantivy-roster-v2.json) · [원장과 출하 검사](#retained-test-evidence) |
| 31 합류 확인 | `DEC9-31-local-main-intake-v1`은 Q `fb1ddf411`의 Python 21개와 정적 roster를 참조한다. 중앙이 `HOLD_FOR_AUTHORIZED_BATCH`를 확인했고 실행 본문은 0이다. 원 요청의 물리 후보는 보존하고 다음 일괄 실행은 별도로 승인된 main을 동결한다. [중앙 보류 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-31-defer-runtime-for-main-batch-v1.json) |
| C-04/D·R5·P10 | S `0c940c3d5`에 V5 Required→V7 FD6의 retained AST 호출이 연결됐다. P10 및 P11 caller/kernel 실명도 등록됐다. 승인 전임자·후계, P07 `CURRENT`·유효 lease와 같은 설치의 역할, Q/SQL ELF·설정, 보호 BOOT·Source·History가 공급돼야 실행할 수 있다. Q 로컬 FD6 BOOT 1/1은 그 로컬 후보에 귀속한다. [04 공급](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json) · [C-04/P11 등록 확인](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-31-w1-release-registration-v1.json) |
| P11 운영 | 공용 runner와 v2 검증기가 main에 있다. 세 운영 항목은 `operational_contract`와 `attestation_public_key` 공급을 기다린다. v2 합류 회귀와 실제 운영은 `NOT_RUN`이다. P10 Linux ELF, host·경로·설정, pre/action/post actor, 독립 oracle, 복구 정책과 signer socket을 대상별로 결속한다. [P11 운영 계약](../../../../docs/operator/p11-operational-proof.md) |

<a id="dec09-release-code"></a>

## 합류한 구현과 남은 운영 연결

아래 합류 내역은 검증 입력으로 인수한다. C-04와 P11의 실제 운영 연결은 기존 오너와 공급 경로를 사용한다. 05·13·15·16의 제품 변경 및 수용은 각 티켓이 관리한다.

- **CI 원 후보 `b85f2ae5a`.** E08 runner·테스트의 원 81/81 입력을 바이트 대조로 인수했다. `--offline` 뒤 `llvm-cov nextest`가 실제 중첩 자식을 만들었는지 확인하고 proof runner → 실제 `cargow` 목록·실행의 INT/TERM 사례 4개를 추가했다. [취소 픽스처](../../../../tools/ci/tests/test_cargow_resource_admission.py)
- **P11 원 후보 `0e29c60a5`.** D/E08의 v2 소유 변경을 인수하고, registry 검사가 합성 executable v2를 받아들이고 v1·공개키 누락을 거절하는 3개 사례를 추가했다. [등록 검증 픽스처](../../../../tools/ci/tests/test_check_proof_authority.py)
- **P11 paired Python 격리.** Cargo 해석기, 보존 데몬 선택기, 바이너리 고정·재검사에도 런처의 격리 모드와 전용 bytecode cache 설정을 적용했다. 기존 런처 픽스처에서 네 호출의 실제 시작 옵션을 단언하도록 보강했다. 본문은 일괄 검증에 인계했다. [paired 런처](../../../../scripts/verify-repomap-cross-repo.sh#L126) · [런처 회귀](../../../../tools/ci/tests/test_paired_cargo_resolution.py#L408)
- **P11 운영 증거 디렉터리.** 실행 중에는 처음 연 raw 디렉터리 FD를 유지한다. 사전 관측 뒤와 서명 중에 같은 바이트를 가진 다른 디렉터리로 바꿔도 지목된 디렉터리와의 불일치를 감지한다. 기존 운영 픽스처에 action 미실행과 서명 파일 미발급 반례를 추가했다. [운영 실행기](../../../../tools/ci/proof_operational_result.py#L1020) · [디렉터리 교체 회귀](../../../../tools/ci/tests/test_proof_operational_result.py#L913)
- **P11 History terminal.** Rust 복구 helper는 History가 포함된 게시·ACK 재생에 `AppliedHistory`·`ReconciledHistory`를 반환한다. `02953c248`의 운영 검증기가 일반형만 허용해, 이 결과를 live 관측과 보관 증거 재검증에서 거절했다. 두 성공 계열에 History를 추가하고 게시 CAS 1회, 동일 operation·선택 SHA, 재생 CAS 추가 0회 조건을 유지했다. 보관 증거 History 정상 1건과 계열을 뒤집은 반례 2건을 일괄 대상에 추가했다. [Rust terminal](../../../../crates/quanta-index-searchd-runtime/src/native_recovery.rs#L552) · [공용 관측 검증](../../../../tools/ci/proof_operational_result.py#L184) · [회귀](../../../../tools/ci/tests/test_proof_operational_result.py#L405)
- **합류 검증.** Q `02953c248`의 tree는 `214988c9340de241b981372eeda9650c290a6246`이다. 변경 8경로가 원 후보와 모두 바이트 일치하며 해당 index·작업 트리는 clean이다. Python AST·Ruff·diff whitespace와 registry 자체 검사에서 오류 0, 세 P11 운영 항목 `staged`를 정적으로 확인했다. 테스트와 운영 실행은 일괄 검증으로 보류한다.
- **유지 테스트 증거 수집기 취소.** Q `95ad7a3a6`에서 메타데이터 재사용 `nextest list`에도 취소 전달과 자식 종료 대기를 적용했다. 이 경로의 빌드 슬롯 우회는 유지한다. Q `d02d0ebb9`에서 수집기가 받은 INT/TERM을 기존 프로세스 감독기로 전달하고, 감독기가 자식 그룹 정리까지 roster 증거 디렉터리 잠금을 보유한다. 취소 시 다음 수집 단계를 시작하기 전에 종료한다. Bash 구문, Python AST, Ruff 및 diff 검사는 `VERIFIED`다. 회귀 본문은 일괄 검증에 인계했다. [메타데이터 재사용 회귀](../../../../tools/ci/tests/test_cargow_resource_admission.py#L324) · [증거 잠금 회귀](../../../../tools/ci/tests/test_lexical_test_disposition.py#L1351)
- **CI·유지 테스트 증거 경계.** 메타데이터 재사용 픽스처는 Nextest 대역이 detached 자식을 회수하는 경로를 검사한다. 단독 `cargow`의 비협조적 detached 자식과 수집기 자체의 SIGKILL은 현행 픽스처의 검증 범위 밖이다. 이관에서 없어진 Tantivy 다중 owner 대표 선택의 대응 계약은 Native `select:path`의 같은 SourceCut 내 역방향 경로 소유권이다. 실제 순위 경로가 heap 삽입 전에 이를 확인하고, 기존 역방향 소유권 회귀가 잘못된 owner를 거절한다. 최종 정산에는 이 근거와 heap·공개 UDS exact의 실제 종단을 연결한다. [정상 순위 경로](../../../../crates/quanta-index-lexical/src/native/text_query.rs#L3750) · [역방향 owner 반례](../../../../crates/quanta-index-lexical/src/native/text/tests/repo_has_file.rs#L545)
- **워크트리 정리.** Q 로컬 main `c85a92814`와 원격 main `e7d21994c724`를 대조했다. 미합류 소유 변경은 없었다. `dec09-lane31-code/quanta-index`를 제거하고 원 후보 `0e29c60a5`는 `refs/archive/dec9-lane31/code-intake`와 원 tree를 재현하는 패치에 보존했다. 이전 `dec08-lane31.qSgzOi3t/source`는 중앙 대기열의 `DEC9-31-local-main-intake-v1` 입력이라 보존했다. [원 후보 패치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-31-code-intake-archived.patch) · [정적 경로 폐기 인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-31-retire-landed-static-worktree-v1.json)

| 남은 구현과 담당 | 현재 호출 경계 | 착수 조건과 연결 |
| --- | --- | --- |
| **C-04/D·04 Root/F · CAS 후 서명 발급 호출** | S `ast_prepared_v7.rs`는 V7 선택 CAS 및 FD6 판독 뒤 `approval_output` JSON의 신규 발급을 최대 90초 기다린 다음 Q를 새 PID로 시작한다. Q의 `approve_selected_install`은 active selection에 결속된 영수증을 쓰고 launcher가 그 서명을 검증한다. 현재 Q/S 저장소에서 테스트 외 발급 호출자를 확인하지 못했다. S AG5 배포 승인기의 서명 도메인과 키는 Q retirement 발급 계약과 다르다. [S retained AST 호출](../../../../../semantica-codegraph-v2/crates/quanta-cli-server/tests/server_socket_daemon_e2e/native_offline_recovery_v1/ast_prepared_v7.rs#L454) · [Q 발급기](../../../../tools/deployment/native_release_approval.py#L302) | 04 Root/F의 승인 controller 진입점과 설치 trust key 접근 계약을 수거한다. 실제 첫 CAS readback → 동일 selection·Q/AG5·manifest·정책의 기존 발급 API 호출 → 보호 경로 게시를 연결한다. 승인 입력 확보 뒤 새 PID의 FD6/BOOT·History와 ACK 유실 뒤 추가 선택 CAS 0을 retained exact 1/1로 확인한다. |
| **D/E08·Root/F · P11 대상 구현** | `operational_proof._run_registered`는 `executable`과 tracked contract를 확인한 뒤 선행 영수증·대상·ELF를 검사한다. 현재 세 운영 proof는 이 진입점에서 `staged`로 거절되며 실제 대상별 pre/action/post 계약·actor·공개키가 없다. main의 v2 검증기는 활성화 CAS·ACK replay와 이전 활성화에 결속된 precommit 복구를 확인한다. [실행 진입점](../../../../tools/ci/operational_proof.py#L23) · [등록](../../../../tools/ci/proof-authority.toml#L664) · [v2 운영 검증](../../../../tools/ci/proof_operational_result.py#L464) | 승인 대상의 실제 action과 독립 readback을 구현한다. 동결된 P10 ELF로 P11 paired 2개를 확인한 뒤 deployment·activation·rollback을 기존 등록에 연결해 각각 현행 영수증을 얻는다. |

### 승인 controller와 독립 관측 연결

- **C-04 발급 경계.** 영수증을 게시할 때 Q 발급기는 deployment lock과 설치 rotation lock 아래 서명된 Product active, 일치하는 AG5 active 및 release manifest로 허용된 서명 바이트를 먼저 만든다. controller가 고정한 선택·Q ELF·정책·설치 세대·manifest가 그 바이트와 맞을 때 서명 콜백을 호출한다. 이어 같은 잠금 아래 설치와 서명을 재검증하고 새 영수증을 게시하거나 기존 바이트 일치를 확인한다. S의 실제 절체 terminal과 CAS readback을 받은 승인 controller가 설치키에 위임받은 권한으로 이 발급기를 호출한다. [Q 발급기](../../../../tools/deployment/native_release_approval.py#L302) · [S CAS 후 인계 지점](../../../../../semantica-codegraph-v2/crates/quanta-cli-server/tests/server_socket_daemon_e2e/native_offline_recovery_v1/ast_prepared_v7.rs#L465)
- **P11 설치.** 승인된 설치 controller의 설치 action을 사용한다. 독립 관측기는 실제 설치 P10 ELF·설정·release manifest의 digest와 state format을 읽는다. Q launcher의 `inspect-selection`은 선택 SHA와 root 확인에 사용한다. [Q 선택 조회](../../../../tools/deployment/launcher.py#L1017)
- **P11 활성화·복구.** S의 `daemon native-offline-cutover`가 실제 변경을 담당한다. 승인 대상이 socket·session, 선택·후보·config·helper 경로와 digest, 원 FULL sequence를 제공한다. CLI terminal 결과는 `applied` 또는 `reconciled`로 축약되므로, 활성화의 operation ID·선택 전후 SHA·CAS 1/0·ACK 재생과 Source/History·새 Q PID·query 결과는 내구 원본과 Q 응답에서 별도로 읽는다. 복구는 이전 활성화에 결속된 precommit 복구, 백업 데이터 digest와 sequence, 새 root incarnation을 각각 관측한다. 운영 계약과 공개키 등록은 승인 controller·관측 원본 공급 후 진행한다. [S CLI 입력](../../../../../semantica-codegraph-v2/crates/quanta-cli/src/grammar/daemon.rs#L186) · [S CLI 응답 변환](../../../../../semantica-codegraph-v2/crates/quanta-cli-server/src/native_offline_cutover_v1/cutover_terminal_v1.rs#L39) · [P11 운영 계약](../../../operator/p11-operational-proof.md)

<a id="dec09-release-next"></a>

## 중앙 일괄 검증과 출하 증거

- **CI·P11 기존 일괄 검증.** CI·증거 수집기 회귀 29건과 P11 회귀 52건은 기존 중앙 입력의 선언 수이며 실행은 0건이다. P11 History 3건은 해당 입력에 추가됐다. 기존 21개 중 겹치는 실명은 최신 배치에서 한 번만 선택한다. [중앙 인수 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-31-landed-main-batch-input-v1.json) · [History 추가 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-31-p11-history-fixture-overlay-v1.json)
- **C-04 발급기 회귀.** 기존 04 오너의 발급기 선택자에 합류한 설치 결속 회귀를 포함한다. 최신 코드는 16건 선언, `NOT_RUN`이다. 실제 운영의 승인 입력과 실행 순서는 [승인 공급](04-signed-inputs.md)과 [최종 릴리스 게이트](../../nov-20-native-cutover-closeout/tickets/08-release-activation.md#release-gates)를 따른다. [공용 인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-31-c04-installed-signing-preflight-overlay-v1.json)

<a id="retained-test-evidence"></a>

### 퇴역 후 유지 테스트의 출하 자격

기존 04.4의 원 ID에 동결 출하 후보의 결과를 결속한다. 128개 실명은 Lexical·Runtime 원장의 대체·보존 테스트다. CircleCI `verify-rust-tests`는 workspace 회귀를 실행한다. 같은 후보의 실명·feature·해시·이벤트를 남기는 04.4 `--capture-roster`는 승인된 출하 검증에서 사용한다. [CircleCI](../../../../.circleci/config.yml#L140) · [04.4 정본](../../nov-20-native-cutover-closeout/tickets/04-maintained-test-migration.md)

출하 후보를 동결하면 기존 수집기가 동일 소스와 선택에 귀속된 통과 배치를 재사용한다. 원장에는 원 ID별 inventory·Nextest terminal·source manifest를 기록한다. `just rust-check-tantivy-retirement`는 작업 트리의 소스 인벤토리와 원장을 검사한다. 정식 shipment는 선택된 출하 Q 커밋의 두 원장과 데몬·CLI/SDK 빌드·서명 설치를 대조하며, 보존 old-Q 두 건의 `VERIFIED`를 요구한다. [기존 수집기](../../../../tools/ci/retirement_nextest.py#L1094) · [커밋 기준 검사](../../../../tools/ci/check-tantivy-retirement.py#L1423) · [old-Q 판정](../../../../tools/ci/lint/check-lexical-test-disposition.py#L265)

## 채택 시 추가되는 범위

- **C1 writer**는 [21](21-warm-delta-acceptance.md)의 추가 승인 범위다. S `b3271976038`에 보호 Store가 합류했다. 통합 S/Q/G의 실제 보호 fixture·writer epoch·terminal replay는 `BLOCKED`이고 기존 signed 6개 본문은 `0/6 NOT_RUN`이다. [21 중앙 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-21-status.json)
- **Packed layout**은 [03](03-lexical-pack-experiment.md)의 공개 정확성·물리 open·비용 gate가 열릴 때 [22](22-lexical-pack-cutover.md)로 넘긴다. 제품 pack 구현에는 15의 동일 SourceCut 복구와 location/pin 수명주기가 선행한다.
- **이전 형식과 비교**는 승인된 지원 범위를 따른다. 별도 Legacy root 또는 보호 route 없는 이전 Native를 지원할 때 C-04를 확장한다. 부분 Legacy Graph를 유지할 때 S의 `take_repo_map_path_census_v3`와 `install_native_delta_path_census_v3`를 실제 producer에 연결하고 rename/delete·cross-file edge를 독립 FULL과 대조한다. Q의 `forget_generation`은 전체 kind를 대상으로 하므로 RepoMap 물리 회수를 승인하면 kind 전용 정산 경로에서 참조·pin/lease/replay 해제를 확인한다. Zoekt/V02는 09.3a에서 승인한 경우 출하 기준에 포함한다. [이전 root 보존](../../nov-23-repomap-retirement/03-storage-retirement.md) · [Q 세대 정산](../../../../crates/quanta-index-catalog/src/idempotency.rs#L2380) · [V02 비교 정책](../../nov-24-native-enhancement/tickets/V02-zoekt-comparison.md)
