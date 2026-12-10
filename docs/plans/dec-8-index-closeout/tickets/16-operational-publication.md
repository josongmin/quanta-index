# 16 · 운영 Catalog의 실제 게시 관측

<a id="dec09-owner-recheck"></a>
<a id="dec09-single-owner-handoff"></a>
<a id="dec10-prepared-observation-candidates"></a>

## 현재 로컬 main

- **S main**에는 inherited Prepared responder와 설치된 Source outbox가 있다. `f0960818606`은 Source CAS의 xattr 재개방, 원 예약·변경 행 대조, op6 승인 검증을 포함한 소유 파일 13개를 합류시켰다. 설치된 SDK·Watch의 `PreparedOwnerV1` 구현과 `attach_installed_source_apply_v1`의 제품 호출은 없다. [S responder](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-execution/src/native_prepared_inherited_v1.rs#L106) · [S Source permit](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/coordination/source_publication_pre_disk_barrier_v1.rs#L1770)
- **Q `ced00c67a`·`537962716`·`865363b5e`**는 보호 Submit의 Pending 보존, inherited op5/op6 소비, 승인 전후 재검증을 포함한다. `cabec5fbc`는 원 Source producer를 먼저 검증한다. `5b00a3095`는 재시작 중 원 Structural root와 view의 보유를 유지한다. [Q 게시 직전 검증](../../../../crates/quanta-index-searchd-runtime/src/native_product/precommit_admission.rs#L252) · [Q op5/op6](../../../../crates/quanta-index-searchd-runtime/src/native_product/precommit_inherited.rs#L185)

## 실제 제품 경로의 남은 순서

| 담당 | 필요한 제품 연결 |
| --- | --- |
| **13 · 원 요청과 Stage·claim·terminal** | Source CAS 전에 원 outbox와 같은 서명 요청을 protected Submit으로 보낸다. Q의 Pending을 보존하고 명시 Resume의 ACQUIRE에서 받은 candidate를 16에 넘긴다. 현재 Watch는 Source 작업과 journal을 동시에 시작한다. journal은 완성 Catalog를 요구한 뒤 permit을 소비하고, Submit은 후속 terminal 경로에 있다. 최초 Q Pending을 얻기 전에 permit을 소비하는 이 순서를 바꿔야 한다. [Watch 실행 순서](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/indexing_api/workspace_invalidator_factory/native_watch_source_v11/source_attempt_v11.rs#L132) · [Watch gate](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/indexing_api/workspace_invalidator_factory/native_watch_source_v11/journal_v11.rs#L890) · [13 경계](13-c1-publication-replay.md) |
| **16 · SDK/Watch Source·운영 승인 생산자** | 설치된 `PreparedOwnerV1`이 원 reservation·claim·요청, Resume에서 받은 Q attempt, 05의 스냅숏 lease를 재검증한다. 처음에는 같은 permit에 durable CAS 관측을 결속하고, 재개 시에는 그 xattr과 원 예약을 재개방한다. op5에서 동일 lease의 두 원 Q binding ref를, op6에서 원 Q row까지 결속된 기존 운영 승인 아티팩트 ID·SHA-256을 돌려준다. [16 Source 재개 후보](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-16-source-witness-reopen-v2/source-witness-reopen-handoff.json) |
| **22 · Q 종단의 비공개 stage 및 launcher** | 같은 Q Pending의 target SourceCut에 Structural·RuntimeMetadata 객체를 Q에 등록하고 그 ref를 원 예약에서 재개방한다. 기존 DSL stage는 이미 공개된 view와 Structural certificate를 요구한다. op5의 선행 입력은 승인 후 완성되는 `RuntimeCatalogIngestBatch`에서 읽지 않고, 같은 Prepared의 Structural 입력과 최초 시각·sequence 이전에 생성 가능한 Product 네 행 계열에서 조립해야 한다. 기존 Q RuntimeMetadata 소비자는 완성 배치 형식을 채택하고 있어 결합 계약을 함께 바꿔야 한다. [DSL 기존 stage](../../../../crates/quanta-index-sdk/src/native_uds/dsl.rs#L563) · [Q op5 materializer](../../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport/dsl/publication.rs#L492) · [FD launcher](../../../../tools/deployment/launcher.py#L506) |
| **05·12 · Source 권위와 제품 호출** | 05의 실제 Btrfs snapshot·producer UID·Git 입력이 일치하는 설치를 SDK/Watch에서 보유한다. scanner와 lease 코드는 S main에 있다. 운영 namespace와 설치 권위는 제품 코호트에서 검증한다. [05 Source 권위](05-source-authority.md) · [12 SDK/QE](12-c1-sdk-qe.md) |
| **04·31 · 운영 승인 입력** | 실제 설치 grant와 승인 역할로 발행된 원본이 있어야 W3를 시작한다. [W3 공급](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json) |

## 격리 후보

- **S `bc2d34292e9`**는 기존 op6 보완 `76f492d354e8`을 인수하고, 직접 op6 판독과 V3 게시 Catalog 판독 모두에서 요청 locator를 원 예약 및 서명된 Source operation과 대조한다. 동일 서명·예약을 다른 locator에 놓거나 서명된 본문만 다른 operation을 담으면 거절한다. [S 정적 검사](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-16-product-outbox-and-locator-v3/s-prepared-operation-locator-static.json)
- **Q `caeaf0ff675`**는 같은 Pending의 첫 Product 행에서 승인 입력을 재개방한다. 설치 Product UID와 보호 디렉터리의 절대 경로·FD가 같은 inode를 가리킬 때만 operation별 파일을 보존한다. 이미 존재하는 원본은 동일 바이트에서만 재사용하고, 교체된 디렉터리·다른 UID·다른 내용은 거절한다. [Q 정적 검사](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-16-product-outbox-and-locator-v3/q-installed-product-outbox-static.json)
- 제품 결합에는 Q startup에서 설치 grant의 scope·Product UID에 결속된 outbox 디렉터리 FD를 받아 같은 Pending의 원 reservation으로 보존을 호출하는 지점이 필요하다. 기존 inherited FD는 Source custody와 op5/op6를 전송한다. Q가 보존한 파일을 읽는 운영 승인은 설치된 두 생산자 UID와 원 outbox owner를 확인한다. Source HEAD UID가 outbox owner와 다른 설치에서는 HEAD 역할의 보호 sink도 필요하다. [Q 승인 호출 위치](../../../../crates/quanta-index-searchd-runtime/src/native_product/precommit_admission.rs#L382) · [이전 중앙 제품 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-16-product-observation-export-v1.json)

## 검증

- S transport 중앙 회귀 **2/2, exit 0**, Q Catalog·D02 회귀 **5/5, exit 0** 및 기존 최초 관측 GREEN **112/112, exit 0**를 인수한다. [S transport](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-13-prepared-stream-fixture-compile-repair-v3.json) · [Q Catalog](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-15-22-catalog-explicit-drop-compile-repair-v6.json) · [최초 관측](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-16-first-observation-owner-v2-wheel-v4.json)
- 오프라인 Python 원 승인 exact는 **1/1/1, exit 0**이다. 후계는 포맷·스코프 정적 검사를 통과했다. 중앙 Linux 컴파일 전용 판정은 슬롯 대기로 **NOT_RUN (0/0/0, exit 없음)**이다. 이 두 제품 코드 후보의 main 합류를 보류한다. [기존 승인 실행](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-16-source-witness-reopen-v2.json) · [후계 중앙 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-16-product-outbox-and-locator-v3.json)
- W2는 **BLOCKED**다. 같은 S/Q 후보에서 예약 불일치·stale attempt·한쪽 원본이나 승인 누락의 공개 0회와, 새 PID의 재개에서 원 Source bytes·Q root·sequence·시각을 재사용하고 Source CAS와 Q 공개를 반복하지 않는지를 판정한다. [기존 W2 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-16-prepared-publication-interface-v1.json)
