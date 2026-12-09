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

### 남은 작업과 담당

1. **S E06-2·Root/F**에서 정본 `published_vm_evidence.py`와 원 host 영수증을 회수한다. 실물 호출부에 기존 어댑터를 붙이고 새 실행에서는 fresh export 대조를 필수로 한다. guest proof·stderr·host export를 같은 인증 실행에 결속한다. 현재 정본 호출부는 확인되지 않아 **BLOCKED**다.
2. **중앙 검증**에서 S 발행 회귀의 종단을 수거한다. 입력 변경·첫 게시 직전 외부 쓰기에서 활성 레코드 보존과 임시 파일 정리를 확인한다. 원 요청은 `DEC8-04-s-publish-authority-python-v1`이다.
3. **P07 Root/F·S E06/12·Q NC-D/F**에서 정본 `CURRENT`, 승인 전임자 또는 독립 승인 후계, 유효 lease, 동일 설치의 네 역할과 Q·SQL 바이트/SHA를 결속한다. 현재 승인 역할은 **0/4 BLOCKED**다. 공급 뒤 fixture별로 [21](21-warm-delta-acceptance.md)·[31](31-release-operations.md)의 원 제품 요청으로 인계한다. 기존 signed 제품 본문은 **0/6 NOT_RUN**이다. [공급 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json)
