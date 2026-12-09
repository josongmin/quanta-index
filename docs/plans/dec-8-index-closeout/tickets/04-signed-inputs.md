# 04 · P07 서명 설치 입력 결속

**W0 승인 공급 재확인 → W2/W3 후보 고정 · Root/F, S E06/12, Q NC-D/F.** 현재 P07 `CURRENT`/lease, 승인된 원격 Q SHA와 S external pin·각 lock, 기존 원 요청의 상태를 확인한다. W0에서 전임자·공급자·후보 입장 조건을 확인하고 실제 최종 artifact는 통합 후보가 정해진 뒤 결속한다. 제품 본문은 [21](21-warm-delta-acceptance.md)과 [31](31-release-operations.md)이 실행한다.

- 기존 P07 `CURRENT` 및 승인 이전 설치를 실제 저장소에서 확인한 뒤, 유효 lease와 S/Q/G·Q external pin 및 lock, S root/nested lock, Q daemon/config, SQL worker/image, 설치 CLI/resident·launcher/rulepack·trust root·역할 SHA를 같은 승인 manifest에 결속한다. 승인된 전임자 또는 독립 승인 후계가 필요하다. 보호 설치가 요구하는 CAS 오너·UID까지 확인한다.
- IFX150 비용 fixture 3행, Q Submit 응답 유실용 1행, C-04 V5 Required→V7 FD6·R5와 E08/P11 Linux 대상 입력을 기존 오너에서 인수한다. 이전 릴리스 비교 입력과 해당 장치·캐시·부하 설정도 같은 공급 표에 연결한다. Q/S 배포 접점만 이 채널이 관리한다.
- **입력 단위.** Cold ACK·Watch 두 건·Java first DELTA는 공통 Q daemon/SQL image와 각 SHA가 registry 필수 입력이다. 비용 3행과 reply-loss 1행은 해당 selector에 추가하고, F04는 active install·Facts fixture·config SHA·release key를 별도로 결속한다. C-04/R5/P11 또는 승인 이전 릴리스 비교는 각각의 원 계약에 있는 P07과 실제 운영 입력으로 판정한다.
- **종료.** 제품 오너에게 요청별 승인 ref·manifest·artifact SHA·해당 lease 및 fixture를 전달한다. 마지막 원장 관측의 P07 역할은 0/4이고 기존 여섯 제품 본문은 6/6 해석·0/6 실행이었다. 묶음 단위로 최신 종단과 첫 누락 입력을 회수한다. [Q P07](../../nov-20-native-cutover-closeout/tickets/03-signed-published-cp2.md) · [S 공급 계약](../../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/06-install-release.md) · [기존 signed selector](../../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md#dec08-e04-ticket-audit-proof)

## 12월 9일 · main 통합과 남은 게이트

비교 기준은 Q 원격 `e7d21994c724`·로컬 `a7c1674fddc7`, S 원격 `8560a7f95dc2`·로컬 `e474895d8eec`이다. 각 검증기·테스트의 blob과 실제 호출 경로를 대조했다. Q 공유 Rust trust의 독립 변경은 해당 오너의 범위다.

| 범위 | 통합 및 관측한 증거 |
| --- | --- |
| Q 승인 영수증 | 로컬 main `f5c8efda3`은 AG5 레코드 해시와 세대 범위를 검증한다. 중앙 Python **7/7·exit 0**이다. 후계 `9337f003c`는 AG5 세대·설치 루트·manifest SHA, Rust와 같은 manifest 스키마·크기 제한, 영수증 게시까지 S rotation lock을 결속한다. 후계 v2는 Python **13/13·exit 0**, Ruff lint **exit 0**, 포맷 **exit 1**이었다. main 반영본은 중앙 Ruff가 출력한 다섯 포맷 변경과 바이트가 일치하고 두 파일의 AST가 동일하다. 반영본 중앙 Ruff lint·포맷도 **각 exit 0 VERIFIED**다. [선행 회귀](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-q-active-record-python-v1.json) · [후계 회귀](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-q-install-cohort-python-v2.json) · [반영본 포맷](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-q-install-cohort-format-v3.json) |
| S IFX150 export | 로컬 main `6265aa581bd`의 소유 두 파일이 중앙 Python **4/4·exit 0** 후보와 바이트까지 일치한다. 별도 파일의 동일 바이트를 수용하며 같은 경로와 하드링크를 거절한다. 정본 호스트 관리자가 수집한 별도 파일이 해당 실행에서 생성됐는지는 인증된 실행 영수증에 결속해야 한다. [중앙 회귀](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-facts-export-python-v1.json) |
| S 활성 설치 발행 | 최종 콜백 뒤 배포 키·AG5 원본·이전 활성 레코드를 재확인하는 후보는 `READY_STATIC`이다. 격리 시도는 생성 SDK 계약과 Python 의존성 누락으로 본문 수집 전에 중단됐다. 최근 시도는 cbor2 import 실패로 양쪽 exit 4·본문 0건이었다. 원 요청에 같은 Git 기준의 계약 파일 두 개와 잠금 버전의 cbor2·blake3를 보유한 arm64 Python 3.12 경로를 전달했다. 격리 실행은 live main을 가리키는 editable 설정을 제외한다. 본문 종단은 아직 미수신이다. [정적 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-s-publish-authority-preflight-v1.json) · [SDK 계약 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-04-s-publish-generated-inputs-v1.json) · [Python 환경 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-04-s-publish-python-runtime-inputs-v1.json) |

### 현재 main 코드 감사와 종료 조건

12월 9일 재감사 기준은 Q `bb45ad097a38`, S `b32719760387`이다. 실제 진입점과 중앙 동결본을 대조했다. 04 소유 미완료 코드 작업은 S 발행기 후보 합류와 IFX150 호스트 결선이다. C-04의 선택 CAS 뒤 서명 발급 호출은 04 Root/F와 31 C-04/D의 공동 경계다.

| 순서 | 현행 코드와 종료 조건 |
| --- | --- |
| **1. S 활성 설치 발행기 후보 합류 · 04/S·중앙** | `publish_installed_linux_selection_v1`은 rotation lock 아래 `_publish_selected_locked_v1`에 진입한다. 현행 main은 배포 키·AG5 `records/active.json`·이전 활성 레코드를 먼저 읽고, 최종 콜백과 sidecar 확인 뒤 세 값을 다시 읽지 않은 채 `os.replace`를 호출한다. [후보 패치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-04-s-publish-authority.patch)의 SHA와 현행 main 적용 가능성을 확인했다. 원 중앙 요청 `DEC8-04-s-publish-authority-python-v1`에서 수정 전 네 반례와 후보 회귀 8건을 판정한다. 키·AG5·활성 레코드 교체와 첫 게시 직전 활성 레코드 생성에서 후보가 게시를 거절하고 기존 파일 및 임시 파일을 정산하면 소유 두 파일을 합류한다. 현재 **READY_STATIC**, 최신 양쪽 수집 `exit 4`·본문 **0건 NOT_RUN**이다. [발행 진입](/Users/songmin/Documents/code-new/semantica-codegraph-v2/tools/daemon_release_manifest/installed_linux_trust_v1.py:473) · [현재 게시 지점](/Users/songmin/Documents/code-new/semantica-codegraph-v2/tools/daemon_release_manifest/installed_linux_trust_v1.py:440) · [최근 수집 로그](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-04-s-publish-authority-python-v1-locked-deps/green.log) |
| **2. IFX150 정본 호스트 결선 · S E06-2·Root/F** | S main 검증기는 5-cut·서명 설치·proof/receipt/stderr 해시·별도 inode를 확인한다. S 저장소에서 이 함수의 호출은 테스트에만 있고, 기록된 정본 `published_vm_evidence.py` 경로는 부재한다. 보존 어댑터는 `fresh`가 없으면 검증기에 `None`을 전달한다. 정본 호출부를 회수해 새 실행에서 fresh export를 필수로 하고 guest proof·stderr·export를 같은 인증된 실행 영수증에 결속한다. 설치 세대와 build receipt SHA는 설치·빌드의 신원이므로 이 값과 별도 inode만으로 다른 실행에서 만든 proof의 재사용을 판정할 수 없다. 보존 결과 판독은 기존 용도로 유지한다. 정본 결선 **BLOCKED**, signed Linux host 본문 **0/1 NOT_RUN**이다. [저장소 검증기](/Users/songmin/Documents/code-new/semantica-codegraph-v2/tools/daemon_release_manifest/native_facts_signed_suite_v3.py:272) · [보존 어댑터](/Users/songmin/.codex/artifacts/semantica-runtime-queue-01a1f9da/receipts/c-native-facts-v3-wiring-TfF1siDJ/ifx150-existing-host-continuity-adapter-20261201.patch) |
| **공동. C-04 CAS 후 발급 호출 · 04 Root/F·31 C-04/D** | S retained AST는 V7 선택 CAS와 FD6 확인 뒤 새 `approval_output`을 최대 90초 기다리고 Q를 재시작한다. Q `approve_selected_install`은 그 영수증을 발행할 수 있고 launcher가 소비한다. Q/S main의 호출 검색에는 테스트와 발급기 정의만 있다. S의 AG5 deployment issuer는 별도 `ag5-product-deployment-approval/v4`를 발행한다. 정본 승인 controller 또는 기존 실행자를 회수해 CAS readback의 같은 selection·Q/AG5·manifest·정책을 Q retirement 발급 호출과 보호 출력에 연결한다. 이 연결과 승인 P07이 확보된 뒤 새 PID의 FD6·BOOT·History 및 ACK 유실 재생에서 추가 선택 CAS 0을 retained AST **1/1**로 확인한다. 현재 발급 호출 결선 **BLOCKED**, signed AST **0/1 NOT_RUN**이다. [S 대기 및 재시작](/Users/songmin/Documents/code-new/semantica-codegraph-v2/crates/quanta-cli-server/tests/server_socket_daemon_e2e/native_offline_recovery_v1/ast_prepared_v7.rs:454) · [Q 발급기](../../../../tools/deployment/native_release_approval.py#L302) · [31 소유 경계](31-release-operations.md#12월-9일-감사) |
| **병렬 선행 입력. P07 승인 설치 · Root/F·S E06/12·Q NC-D/F** | 정본 `CURRENT`, 승인 전임자 또는 독립 승인 후계, 유효 lease, 동일 S/Q/G·lock·네 역할·Q/SQL 바이트/SHA를 결속한다. 조회한 정본 controller·trust root 경로는 부재하고 승인 역할은 **0/4 BLOCKED**다. signed roster 본문은 **0/6 NOT_RUN**이다. 공통 Q/SQL 공급 뒤 비용 3행·응답 유실 1행·F04 전용 fixture와 키를 요청별로 결속한다. [중앙 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json) · [제품 원 요청](21-warm-delta-acceptance.md) |

Q 승인 writer와 launcher의 설치 검증은 main 반영본이 중앙 v3의 두 파일과 바이트까지 일치한다. 실제 서명 설치를 통한 발행·재오픈은 승인 공급 뒤 검증한다. P10/P11의 Linux 실행과 배포·활성화·복구 어댑터 및 운영 영수증은 [31](31-release-operations.md)의 소유 범위다. [Q 승인 writer](../../../../tools/deployment/native_release_approval.py) · [Q launcher](../../../../tools/deployment/launcher.py)

S 발행기 CLI의 출하·retained recovery·IFX150 qualification 경로는 같은 게시 함수에 진입하며 선택적 `before_replace_v1`을 직접 전달하지 않는다. 네 반례는 이 훅으로 게시 직전 변경을 주입한다. 후보의 최종 재검사는 훅 유무와 무관하게 실행된다. 이 회귀의 수락은 로컬 게시 가드에 귀속한다. [CLI 분기](/Users/songmin/Documents/code-new/semantica-codegraph-v2/tools/daemon_release_manifest/installed_linux_trust_v1.py:559)

### signed 본문 0/6의 정확한 범위

[S E04 원장](/Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md#dec08-e04-ticket-audit-proof)의 여섯 선택자는 각 한 본문을 선택한다. 공통 입력은 `QUANTA_INDEX_SEARCHD_BIN`, `QUANTA_NATIVE_INSTALLED_Q_SHA256_V1`, `QUANTA_NATIVE_REPLAY_SQL_IMAGE_V1`, `QUANTA_NATIVE_REPLAY_SQL_IMAGE_SHA256_V1`이다.

| 원 요청 | 공통 입력 외 추가 공급 |
| --- | --- |
| Cold ACK, 완료 Watch, Warm Watch | 등록상 공통 Q/SQL 네 입력. [Cold ACK](/Users/songmin/Documents/code-new/semantica-codegraph-v2/tools/testing/suite-registry-v1.yaml:14746) · [Watch 2건](/Users/songmin/Documents/code-new/semantica-codegraph-v2/tools/testing/suite-registry-v1.yaml:28993) |
| IFX150 비용, Submit 응답 유실 | 비용 보호 fixture 3행과 응답 유실용 보호 fixture 1행을 각 요청에 공급. [비용](/Users/songmin/Documents/code-new/semantica-codegraph-v2/tools/testing/suite-registry-v1.yaml:14595) · [응답 유실](/Users/songmin/Documents/code-new/semantica-codegraph-v2/tools/testing/suite-registry-v1.yaml:15031) |
| F04 공개 SDK 콜드 롤백 | V7 active install·fixture root·Q config SHA·release 공개키와 ID·Facts config. [롤백 등록](/Users/songmin/Documents/code-new/semantica-codegraph-v2/tools/testing/suite-registry-v1.yaml:15428) |

Java first DELTA·head 복구, F04 RecordOnly, IFX150 signed 호스트, C-04 AST·resident 및 R5는 각 원 요청의 분모에 남긴다. [Java·RecordOnly 분모](21-warm-delta-acceptance.md) · [IFX150 서명 호스트 등록](/Users/songmin/Documents/code-new/semantica-codegraph-v2/tools/testing/suite-registry-v1.yaml:29350)
