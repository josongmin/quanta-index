# 08 · 격리 후보 T, Native 통합 A/B와 실제 활성화

**12월 11일 P11 현황.** R15-01 공급자 결속 로컬 Python은 P11 12/12와 launcher 표본 18/18로 **`VERIFIED`**다. 08.3의 paired 자격과 08.6의 실제 운영 증명은 **`BLOCKED`**다. 승인 P10 Linux ELF, 동결 S/Q와 resolver·G pin, 승인 대상의 v2 actor·독립 observer·등록 생산자 키가 필요하다. [로컬 검증 근거](../../dec-8-index-closeout/EVIDENCE.md#p11-live-supplier-custody) · [현행 실행 입력](../../dec-8-index-closeout/REMAINING.md#p11-release-verification)

P11 실행기의 셸·Python·Git 환경 격리, 서명 소켓 관리와 출력 디렉터리 교체 검사는 ADR을 따른다. P12A의 소스별 제어 결과와 이전 실패는 원문에서 복구한다. [P11 실행·증거 ADR](../../../adr/NOV-12-002-execution-admission-and-terminal-recovery.md#paired-release-execution-custody) · [원문 복구](../../../ARCHIVE-INDEX.md#2026-11-23-native-closeout-history-compaction)

**11월 29일 KST 재대조.** 로컬 Nextest가 등록된 exact 테스트의 누락을 실행 전에 거절하도록 수리했다. 이 증거는 테스트 도구 범위다. `b2651153a`는 서명 설치 manifest의 동일 바이트 해시·판독과 FD6 디코드 회귀를 포함한다. 정식 P10·P11과 운영 세 항목은 등록 `staged`이며 승인 Linux 데몬, 동결 S/Q·QBC, 운영 action·observer 미공급으로 **`BLOCKED`**다. 이 범위의 새 설치 본문은 0건, hosted Linux·Darwin 전체 LLVM은 **`NOT_RUN`**이다. [실행 원장](../../oct-22-finalizing/VALIDATION.md#nov-29-integration-follow-up) · [운영 공급](../../../operator/p11-operational-proof.md#registered-inputs)

**담당** 기존 E06/E08/P11 오너와 F 증거 인수. **11월 28일 KST 판정** 최종 T와 Native 통합 A/B는 `NOT_RUN`이다. 정식 P10·P11/R5와 배포·활성화·rollback은 승인 Linux 데몬, exact S/Q와 기존 QBC 레인, 운영 action·observer 공급이 필요해 `BLOCKED`다. 해당 설치 본문은 0건이다. 동결 Q `e8b8006b0a06`의 Linux P03/P04/P05/P10은 각각 1/1·2/2·1/1·1/1이며 그 소스·ELF의 이력이다. [11월 28일 실행 원장](../../oct-22-finalizing/VALIDATION.md#nov-28-local-integration-checks) · [정식 등록](../../../../tools/ci/proof-authority.toml) · [이전 검사와 원 증거 복구](../../../ARCHIVE-INDEX.md#2026-11-28-local-integration-and-ticket-compaction)

**11월 25일 FD6 인수.** 이전 Native V5 Required의 보존 별도 RepoMap 선택은 현재 V7이 판독한다. 이전 Legacy 배포의 별도 root와 보호 route 없는 이전 Native는 현재 사전 거절된다. C-04가 368행 V7을 846,313바이트로 줄였고 Q Contract 554/554가 통과했다. E08은 승인 Linux 대상의 실제 action·독립 관측자와 최초 durable commit 전 복구를 맡는다. 서명 설치 본문은 0건이다. [FD6 지원 범위](../../nov-23-repomap-retirement/02-quanta-index.md#단일-sq-비호환-출하) · [현재 검증표](../../nov-23-repomap-retirement/04-integration-acceptance.md#검증-상태)

<a id="release-gates"></a>

- [ ] **08.1** **T 후보 수용.** [03](03-signed-published-cp2.md)의 현재 공개 호출·History·설치/복구, [04](04-maintained-test-migration.md)·[05](05-bench-callers-hosted-ci.md)의 유지 대응, [06](06-tantivy-retirement.md)의 퇴역 후 출하 증거, [07](07-product-qualification.md)의 T 성능과 제품 조건, [09](09-native-search-gaps.md)의 09.1·09.2 기본 검색 계약(09.3a에서 게이트로 정하면 09.3 포함)을 같은 격리 설치 후보에서 수용한다. Q `f08990c96`의 제품 엔진 제거는 합류했다. 이 단계는 같은 서명 후보의 유지 테스트·빌드·설치 증거와 실제 Native 기본 요청·기존 요청 거절을 확인한다. [T 수용](../../nov-12-native-cutover/DOD.md#tantivy-우선-퇴역-t-단계)
- [ ] **08.2** **E08 선행 증거 인수.** 기존 E01–E07 오너에게 R01–R40의 해당 evidence, first FULL 3+Facts 2 durable cut, AST/BOOT·fault/pressure·고정 4K·Large/XL·운영, P2I01–08·UX01–12·AUTO01–10·실제 client/IntelliJ 비교를 받는다. 적용 가능한 항목은 exact-source 결과를 확인하고, 원 계약이 허용하는 N/A만 사유와 부재 capability를 기록한다. [원 E08 분모](../../oct-22-finalizing/E08-integration-release.md#dod)
- [ ] **08.3** **통합 A와 코드 자격.** 출하 예정 exact S/Q·설정·정책·도구를 위 인수 증거와 결속한다. 실제 설치의 FULL→조회→재시작→DELTA/delete/no-op·ACK 유실/재시도→두 번째 재시작과 E07·LanceDB·Native Hybrid·출하 그래프와 번들을 수용한다. E06 전에 동일 후보의 06.4·03·07과 `just rust-policy`, `proof-authority-code-gate`의 증명 묶음을 확인한다. Q P10의 데몬 SHA와 `p11-cross-repo-cutover`의 실제 R5를 대조하고 03의 exact Q/S 설치 복구 본문도 인수한다. [전체 Native DoD](../../nov-12-native-cutover/DOD.md#전체-native-통합-ab) · [P10과 설치 복구의 범위](06-tantivy-retirement.md#p10-오너-증명과-출하-증명-이관) · [코드 자격 레시피](../../../../Justfile#L1009)
- [ ] **08.4** **P11 입력 준비.** 기존 배포/운영 오너가 출하 exact S/Q, 승인 Linux target, 배포·활성화·rollback의 등록 action·독립 observer와 attested inventory를 원 권위에 공급한다. 독립 observer는 실제 설치 선택에서 `release_manifest_sha256`을 관측한다. 배포 후·활성화 전후·restore-forward 전후의 해시는 같은 서명 readback과 일치해야 한다. `staged`나 입력 부재인 범위는 `BLOCKED`로 남긴다. [P11 proof registry](../../../../tools/ci/proof-authority.toml#L631)
- [ ] **08.5** **배포 관측과 E06 기본 선택.** A에서 검증한 후보를 고정하고 승인 타깃의 실제 배포를 관측한다. 기존 실행 권한에서 쓰기 fence·미결 작업 정산·Source high-water·operation·SourceCut·BOOT·선택 CAS를 대조한 뒤 실제 기본 선택을 전환한다. SDK·CLI·런처·벤치 기본 호출을 관측한다. [E06 전환](../../oct-22-finalizing/E06-sdk-service-cutover.md) · [운영 복구 절차](../../../operator/state-cutover-runbook.md#rollback-boundary)
- [ ] **08.6** **통합 B와 P11 운영 증명.** 승인 Linux 타깃·등록 action·독립 observer·정확한 출하 입력으로 실제 기본 호출, 재시작·재생, 첫 durable commit 전 rollback과 이후 restore-forward를 검증한다. `p11-deployment`, `p11-activation`, `p11-rollback`을 실제 관측에 결속하고 08.3의 `CODE_QUALIFIED`와 함께 네 판정을 기록한다. 같은 출하 SHA의 실제 hosted CI·API/module·workspace/full-suite 결과를 인수한다. 전환 뒤 authoritative head·발행/보존 writer의 단일 소유를 확인하고 이전 루트는 pin·replay·복귀 보존 계약에 따라 정리한다. [P11 운영 등록](../../../../tools/ci/proof-authority.toml#L603) · [E08 릴리스 입력](../../oct-22-finalizing/E08-integration-release.md#release-inputs)

- [ ] **08.7** **최종 증명과 마감.** E08/F가 08.6의 운영 결과와 01–09 원 증거를 같은 출하 입력에 결속한다. `proof-authority-final-qualification`으로 aggregate 발급과 검증을 수행한다. 이미 발급된 증명을 인수해 검증할 때는 `proof-authority-release-gate`를 사용한다. 필수 `FAILED`·`BLOCKED`·`NOT_RUN`이 모두 닫히면 E08/Native 원장과 이 목록을 갱신한다. [최종 레시피](../../../../Justfile#L999) · [원 E08 DoD](../../oct-22-finalizing/E08-integration-release.md#dod) · [티켓별 종료 표](LANES.md#티켓별-종료-표)

11월 21일 `just rust-module-cycles`와 `just rust-hexagonal`이 **VERIFIED · exit 0**이다. Core·Search Plane History·Lexical Text·Runtime transport에 이어 Catalog authority의 마지막 신규 순환을 제거했다. 기존 SDK 기준선과 현행 BOOT·Runtime·Lexical Rust 본문, 같은 출하 후보의 전체 `rust-policy`를 확인한다. [변경과 검증 범위](01-q-regressions.md)

서로 다른 후보의 성공을 합쳐 출하 승인하지 않는다. 누락된 수용에 대해서는 기존 요청과 오너를 유지하며 해당 입력과 실제 본문을 보완한다.

<a id="e06-4-7-operational-proof-20261205"></a>

## 12월 5일 E06-4/7 운영 계약과 선행 증거

- **08.4 코드 준비.** 기존 `_activation_cutover`/`validate_transition` 입구가 writer fence와 Required/outbox 0, 선택 CAS 1, 동일 operation·선택의 ACK 유실 재정산과 추가 CAS 0, 새 PID·동일 Source/History·기대 검색 결과를 판정한다. `_restore_activation_run`이 rollback의 승인 원복값을 서명된 activation의 절체 전 선택·Source·History에 결속한다. RestoreForward action 전에 독립 pre-observer가 해당 activation의 commit 전 복구 실행 ID·exit 0·commit 0과 현재 branch의 commit 양수를 수거한다. 이후 독립 post-observer가 backup data·sequence와 새 root incarnation을 확인한다. [운영 계약 v2](../../../operator/p11-operational-proof.md#independent-cutover-and-recovery-observations) · [검증기](../../../../tools/ci/proof_operational_result.py) · [기존 fixture](../../../../tools/ci/tests/test_proof_operational_result.py)
- **08.3/08.6 `BLOCKED`.** 등록 경로의 P08/P09/P10 release, paired P11, deployment/activation/rollback 현재 영수증은 **0/7**이다. 기존 owner→release 의존성으로 선행 영수증을 복구하고, 같은 고정 S/Q·resolver lock·P10 ELF/상태 형식·Linux 후보에서 paired 두 본문과 세 운영 proof를 잇는다. 필요한 입력은 유효 QBC/설치 lease, 승인 설치 경로·전환 및 commit 전 복구 정책, 설치 attestation, 운영 v2 action과 독립 pre/post actor, 등록 생산자 Ed25519 키·제한된 서명 소켓이다. 세 운영 항목은 여전히 `staged`다. 기존 launcher의 Native cross-root와 RollbackLegacy 거절은 offline Catalog와 fenced outbox 권위가 공급될 때까지 유지한다. RollbackLegacy는 이 v2 복구 수락과 별도다. [원 proof 등록](../../../../tools/ci/proof-authority.toml#L401) · [Launcher 경계](../../../../tools/deployment/launcher.py#L2018)
- **조율 레인 검증 `NOT_RUN`.** 같은 동결 후보에서 아래 Python 명령의 fixture와 기존 aggregate 회귀가 전부 통과해야 한다. 승인 공급 뒤 아래 기존 recipes를 순서대로 사용한다. paired caller/kernel 각 1/1·exit 0과 운영 proof별 관측 1/1·exit 0을 해당 현재 영수증에서 수거한다. 최종 aggregate는 네 판정 `CODE_QUALIFIED`, `DEPLOYED`, `ACTIVATED`, `ROLLBACK_PROVEN`과 추가 제품 입력을 같은 후보에 결속해야 한다. [제품 수락](07-product-qualification.md) · [기존 레시피](../../../../Justfile#L1371)

```sh
uv run --frozen --extra dev python -m pytest tools/ci/tests/test_proof_operational_result.py tools/ci/tests/test_write_proof_manifest.py tools/ci/tests/test_write_proof_aggregate.py -q
just proof-p08-runtime-supervisor-owner
just proof-p08-runtime-supervisor
just proof-p09-control-readiness-owner
just proof-p09-control-readiness
just proof-p10-state-migration-owner
just proof-p10-state-migration
just rust-verify-hellgate-cross-repo "$SEMANTICA_CHECKOUT"
just proof-p11-deployment
just proof-p11-activation
just proof-p11-rollback
just proof-authority-final-qualification
```

위 명령은 기존 Root/F 출하 요청에서 정산한다. P08의 기존 P07 선행 영수증, `QUANTA_INDEX_SEARCHD_BIN`, `QUANTA_P11_R5_QBC_LANE`, `SEMANTICA_CHECKOUT`, `QUANTA_P11_SIGNER_SOCKET`과 운영 proof별 신규 `QUANTA_PROOF_RAW_DIR`이 필요하다. V03 서명 설치와 제품 proof의 실행·수락은 각각 기존 원 요청을 따른다. [실행 입력](../../../operator/p11-operational-proof.md#registered-inputs)

**정적 증거 `VERIFIED`.** Q 기준 `ac99d6c0068d3721e5a5ce4c12bed718d0c97d64`의 overlay. Python AST·Ruff 검사/형식, TOML 파싱, 범위 diff 공백 검사 exit 0. Activation·rollback live 입구와 archive replay를 대조했다. 변경 이미지 SHA-256은 다음과 같다.

| 변경 파일 | SHA-256 |
| --- | --- |
| `tools/ci/proof_operational_result.py` | `fd1276ffffdc82cc3199841109828ffdc7cd3d7c70c856e590a247ab7971bb43` |
| `tools/ci/tests/test_proof_operational_result.py` | `25b5c989ef145a069a3e518f87291af7afce30957d158f4813cac7c95d0c4998` |
| `tools/ci/proof-authority.toml` | `66add2a63d3e684a015cc77c54b045c9758971da6273d9d654d5279af1d8e29c` |
| `docs/operator/p11-operational-proof.md` | `932a29c2e7cfeb994c79581a51eab2eb7dc48856695aaa2792b24f3772fa8a20` |

**12월 6일 재감사.** 위 네 파일의 현재 SHA-256과 등록 경로를 다시 확인했다. 출하 현재 영수증 **0/7**, Python 회귀 **NOT_RUN**, 운영 세 항목 `staged`다. 공통 검증기는 서명된 activation의 이전 선택·Source·History와 recovery 관측의 activation run ID를 대조한다. 이전 복구 실행 ID·exit 0·commit 0의 원기록 확인은 승인 대상의 독립 observer가 맡는다. 기존 Q 조율 요청과 D/E08 action 입장을 사용한다. [AST·설치 공급 원장](../../nov-23-repomap-retirement/04-integration-acceptance.md#c04-fd6-v7-positive-fixture)

**12월 7일 Q `88e362b63cb8` 재확인.** 기존 네 v2 파일은 위 SHA-256과 일치했고 Python AST·등록 TOML 파싱은 exit 0이었다. 12월 4일 정책 Python **213/213 · exit 0**의 Q `b4bf57d2513`은 12월 7일의 v2 검증기·fixture와 파일 바이트가 다르다. 12월 7일 기준 위 세 모듈의 조율 실행은 **NOT_RUN**, 등록 경로의 출하 영수증은 **0/7**이었다. 세 운영 등록에 `operational_contract`·생산자 공개 키가 없었다. [12월 4일 실행 원장](../../oct-22-finalizing/VALIDATION.md#dec-04-v03p11-로컬-릴리스-정책-검증)

## 11월 21일 E08/P11 인수 기록

- **08.2 `BLOCKED`**. 원 [R01–R40 추적표](../../oct-22-finalizing/DOD.md#requirements)의 40개 행과 담당 E01–E08을 대조했다. E01–E07 원 결과, P2I01–08·UX01–12·AUTO01–10 및 실제 client/IntelliJ 비교를 같은 T 후보에 결속한 수용 기록이 필요하다. 기존 동결 Source의 통과 결과는 원 기록에 귀속한다. [E08 수용 계약](../../oct-22-finalizing/E08-integration-release.md)
- **08.3 인수 `BLOCKED`**. `p10-state-migration`과 `p11-cross-repo-cutover`는 모두 `staged`이며 현재 영수증이 없다. Root가 같은 ELF의 P10과 실제 Native R5 caller/kernel 본문을 공급해야 한다. [03](03-signed-published-cp2.md)의 Q 49/49와 Linux ELF 두 개는 기존 동결 Source 결과다. D3 수리를 포함한 ELF 재공급은 `BLOCKED`이며 03.6 서명 Linux 본문은 `NOT_RUN` 0/3이다. [06의 P10/R5 인수 조건](06-tantivy-retirement.md#p10-오너-증명과-출하-증명-이관)
- **08.4 `BLOCKED`**. 레지스트리의 P11 네 항목은 `staged`이며 현재 영수증과 생산자 공개 키 등록이 없다. 배포·활성화·rollback 세 항목에는 `operational_contract`가 없다. 같은 출하 Q/S와 승인 Linux target, 실제 설치 경로, 등록 action·독립 관측자, attested inventory는 기존 운영 오너가 원 계약에 공급한다. 배포·활성화·복구 본문은 `NOT_RUN`이다. [레지스트리](../../../../tools/ci/proof-authority.toml#L631) · [운영 입력 계약](../../../operator/p11-operational-proof.md#registered-inputs)
- **08.7**. 등록 P12A 10개 모듈의 로컬 분할 실행은 Q `9371ce509`에서 **646/646 `VERIFIED`**다. 별도의 최종 검증 도구 변경에서 Python **268/268**과 프로세스 취소 **4/4**를 확인했다. 이 결과는 최종 자격 manifest 발급과 별도이며 해당 발급은 **`NOT_RUN`**이다. [실행 범위와 원 결과](../../oct-22-finalizing/VALIDATION.md#nov-28-local-integration-checks)

P04의 `just proof-p04-read-view-lifetime`은 기존 Root 큐와 중복되지 않도록 빌드 락 대기 중 종료했다. 본문 0건, exit 130이며 `NOT_RUN`이다. R5의 정식 Cargo resolver는 Q 작업 트리가 dirty여서 metadata 실행 전에 거절했다. 실제 paired R5와 P04는 기존 06과 Root가 각각 맡는다. [Root 큐와 담당](LANES.md)
