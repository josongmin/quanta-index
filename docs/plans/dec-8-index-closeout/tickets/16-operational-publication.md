# 16 · 운영 Catalog의 실제 게시 관측

<a id="dec09-owner-recheck"></a>
<a id="dec09-single-owner-handoff"></a>
<a id="dec10-prepared-observation-candidates"></a>

## 현재 로컬 main

- **S main `1c55f916836`**에는 V50 설치와 durable ACK8이 있다. `3c729d3440f`에는 05의 Source 스냅숏과 13의 inherited Prepared responder가 있다. `05ac7bc8279`·`b4c7d3b871d`에는 Source CAS xattr, 원 예약·변경 행 대조, 승인 판독이 있다. 설치된 SDK·Watch의 Prepared owner와 launcher의 연결 FD가 필요하다. [S responder](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-execution/src/native_prepared_inherited_v1.rs#L106) · [S Source CAS](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/coordination/atomic_change_coordinator/coordinator/apply_changes/source_io.rs#L107)
- **Q `ced00c67a`·`537962716`·`865363b5e`**는 보호 Submit의 Pending 보존, inherited op5/op6 소비, 승인 전후 재검증을 포함한다. `cabec5fbc`는 원 Source producer를 먼저 검증한다. `5b00a3095`는 재시작 중 원 Structural root와 view의 보유를 유지한다. [Q 게시 직전 검증](../../../../crates/quanta-index-searchd-runtime/src/native_product/precommit_admission.rs#L252) · [Q op5/op6](../../../../crates/quanta-index-searchd-runtime/src/native_product/precommit_inherited.rs#L185)

## 실제 제품 경로의 남은 순서

| 담당 | 필요한 제품 연결 |
| --- | --- |
| **13 · 원 요청과 Stage·claim·terminal** | Source CAS 전에 원 outbox와 같은 서명 요청을 protected Submit으로 보낸다. Q의 Pending을 보존하고 명시 Resume의 ACQUIRE를 시작한다. 기존 Watch는 완성 Catalog를 요구한 뒤에 permit을 소비하고, terminal 경로에서 Submit한다. [Watch gate](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/indexing_api/workspace_invalidator_factory/native_watch_source_v11/journal_v11.rs#L890) · [13 경계](13-c1-publication-replay.md) |
| **16 · SDK/Watch Source·운영 승인 생산자** | 설치된 `PreparedOwnerV1`이 원 reservation·claim·요청, Resume에서 받은 Q attempt, 05의 스냅숏 lease를 재검증한다. 처음에는 같은 permit에 durable CAS 관측을 결속하고, 재개 시에는 그 xattr과 원 예약을 재개방한다. op5에서 동일 lease의 두 원 Q binding ref를, op6에서 원 Q row까지 결속된 기존 운영 승인 아티팩트 ID·SHA-256을 돌려준다. [16 Source 재개 후보](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-16-source-witness-reopen-v2/source-witness-reopen-handoff.json) |
| **22 · Q 종단의 비공개 stage 및 launcher** | 같은 Q Pending의 target SourceCut에 Structural·RuntimeMetadata 객체를 Q에 등록하고 그 ref를 원 예약에서 재개방한다. 기존 DSL stage는 이미 공개된 view와 Structural certificate를 요구한다. op5의 선행 입력은 승인 후 완성되는 `RuntimeCatalogIngestBatch`에서 읽지 않고, 같은 Prepared의 Structural 입력과 최초 시각·sequence 이전에 생성 가능한 Product 네 행 계열에서 조립해야 한다. 기존 Q RuntimeMetadata 소비자는 완성 배치 형식을 채택하고 있어 결합 계약을 함께 바꿔야 한다. [DSL 기존 stage](../../../../crates/quanta-index-sdk/src/native_uds/dsl.rs#L563) · [Q op5 materializer](../../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport/dsl/publication.rs#L492) · [FD launcher](../../../../tools/deployment/launcher.py#L506) |
| **05·12 · Source 권위와 제품 호출** | 05의 실제 Btrfs snapshot·producer UID·Git 입력이 일치하는 설치를 SDK/Watch에서 보유한다. scanner와 lease 코드는 S main에 있다. 운영 namespace와 설치 권위는 제품 코호트에서 검증한다. [05 Source 권위](05-source-authority.md) · [12 SDK/QE](12-c1-sdk-qe.md) |
| **04·31 · 운영 승인 입력** | 실제 설치 grant와 승인 역할로 발행된 원본이 있어야 W3를 시작한다. [W3 공급](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json) |

## 격리 후보

- S `ce496789da6`, tree `a77c4db3ae1a`는 `4bd934d1598`의 후계다. Source CAS와 재개는 원 xattr/예약을 공통으로 재개방한다. op6 승인 검증은 설치 scope·claim·Q attempt·request·root·최초 시각·sequence와 두 보호 관측을 대조한다. 결합 RR에서 승인 테스트 fixture의 필수 Source UID 필드 누락을 고쳤다. 이 변경의 staged Rust 포맷과 safety fence가 통과했다. [컴파일 전용 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-16-original-approval-rust-compile-v1.json)
- 보호 op5의 두 원 참조와 Q SQLite 첫 관측의 보호 파일 export가 필요하다. op5는 공개된 predecessor view 참조를 대용할 수 없다. S 설치 owner는 Resume ACQUIRE에서 받은 실제 attempt와 고정 Source lease를 확인한 뒤 원 관측을 보존하고 op6에서 기존 승인 아티팩트를 반환한다. [Prepared 결합 계약](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-16-source-witness-reopen-v2/prepared-owner-contract.json)

## 검증

- S transport 중앙 회귀 **2/2, exit 0**, Q Catalog·D02 회귀 **5/5, exit 0** 및 기존 최초 관측 GREEN **112/112, exit 0**를 인수한다. [S transport](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-13-prepared-stream-fixture-compile-repair-v3.json) · [Q Catalog](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-15-22-catalog-explicit-drop-compile-repair-v6.json) · [최초 관측](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-16-first-observation-owner-v2-wheel-v4.json)
- 작성된 결합 행동의 좁은 실행 근거는 **오프라인 Python 원 승인 1/1/1, exit 0**이다. 중앙 결합 판정은 `BLOCKED`이며 Rust 및 설치 제품 본문은 0건이다. 최신 S main에 대조한 후계 `fb55b7dd4ef` (tree `62a52d5902d`)는 exact staged Rust 포맷·safety fence·Ruff·diff 검사를 통과했다. 중앙 컴파일과 실제 제품 호출 검증은 별도다. [정적 검사](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-16-original-approval-rust-compile-v1/static-review-gates.json) [오프라인 승인과 중앙 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-16-source-witness-reopen-v2.json)
- W2는 **BLOCKED**다. 같은 S/Q 후보에서 예약 불일치·stale attempt·한쪽 원본이나 승인 누락의 공개 0회와, 새 PID의 재개에서 원 Source bytes·Q root·sequence·시각을 재사용하고 Source CAS와 Q 공개를 반복하지 않는지를 판정한다. [기존 W2 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-16-prepared-publication-interface-v1.json)
