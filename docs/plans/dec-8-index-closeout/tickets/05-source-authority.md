# 05 · S01 완전 Source 명부 발급

채택된 완전 명부 계약은 [Semantica ADR-0066](../../../../../semantica-codegraph-v2/docs/adr/ADR-0066-index-access-keeps-source-and-completion-authority.md#complete-source-observation)에 둔다. 이 티켓은 S 생산자·발급기와 중앙 검증을 추적한다. 검색과 복구 소비는 [06](06-query-scope.md)·[15](15-source-recovery.md)가 소유한다.

<a id="dec09-s01-code-audit"></a>

## 12월 10일 코드 감사

**제품 발급 미완료.** 활성 Q Runtime에서 게시 전 공급자를 설치하지 않으며, S 제품 SDK는 스냅샷 없이 기존 스캔을 호출한다. Watch는 현행 Source CAS 전에 기존 postimage를 대조한다. 해당 경로에는 전수 명부를 봉인하는 호출이 없다. [SDK 진입](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/indexing_api/index_repository_stages_v4/scan_v4.rs#L83) · [Watch CAS](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/indexing_api/workspace_invalidator_factory.rs#L1067) · [Q 실제 Runtime 진입](../../../../crates/quanta-index-searchd-runtime/src/native_product.rs#L2787)

| 경계 | 확인한 상태 |
| --- | --- |
| Q 공용 wire | `08a51b1c0`은 로컬·원격 main에 합류했다. `prepare_v1`, `bind_cut_v1`, `reopen_v1`이 있으며 제품의 재개방 호출은 아직 없다. 중앙 코덱 exact는 **9/9 · exit 0**이다. [코덱](../../../../crates/quanta-index-contract-base/src/source_observation_manifest_v1.rs) · [동결 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-paired-v9-q-codec-mac-v1.json) |
| Q 게시 전 입장 | `44c53103b`의 선택형 Kernel 포트와 `2f9511f75`의 attempt 교체 거절은 로컬·원격 main에 있다. D01 후보 `b7fab4d8a`는 제품 startup의 주입 접점이며 현행 launcher에서 보호 공급자를 생성·설치하지 않는다. [Kernel 포트](../../../../crates/quanta-index-kernel/src/update.rs#L241) · [중앙 포트 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-22-source-authority-main-intake-v1.json) |
| S first-FD 스캐너·SDK | S main에는 기존 제외 경로·종류·사유 capture `474a2e3139c`가 있다. 완전 명부 스캐너, SDK 타입 보존과 마지막 루트 FD 재확인은 격리 후보에 있다. `71fca7ed5e55`는 중앙 **READY_STATIC · 실행 0**이다. [중앙 코드 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-s-snapshot-root-recheck-main-batch-intake-v1.json) |
| S 물리 스냅샷 | Btrfs v2 `37ad0a55d0a0`는 읽기 전용 subvolume을 만들고 FD·세대·철회를 검사한다. 정리 신원은 보호 스토리지 오너에게 넘긴다. `6fca1575178`에서 스캐너와의 격리 재적용 tree `3ac0770d8b6c`를 재현했다. 중앙 **READY_STATIC · 실행 0**, 제품 권위 **BLOCKED**다. [S 코드·patch digest](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-05-s-btrfs-snapshot-backend-v2.json) · [13·16 인수 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-05-s-product-snapshot-backend-intake-v2.json) |
| 06·15 소비 | Q02의 기존 보호 repo scope와 D02 Storage의 독립 FULL 검증기는 유지한다. 새 명부의 `VerifiedSourceObservationManifestV1` 제품 연결은 각 소비자 작업이다. [06 범위·cursor](06-query-scope.md) · [15 복구·BOOT](15-source-recovery.md) |

### 실제 담당과 선행 인수

| 담당 | 남은 작업 |
| --- | --- |
| **05 · 이 채팅** | 승인된 물리 backend와 현재 스캐너를 S 실제 요청에 연결한다. 같은 불변 뷰에서 Git HEAD·유효 index·config·ignore를 해석하고 tracked 하위 경로까지 검증한다. 실제 디렉터리 전체가 포함됐는지 확인해 누락된 중첩 subvolume이나 외부 mount에서 typed 거절한다. 기존 스캐너의 준비 명부는 같은 작업의 인증된 Q cut으로만 봉인한다. |
| **S 설치 오너·12·16** | 설치 오너는 실제 Git 입력을 한 cut으로 보유하는 승인 Linux 구성을 공급한다. Btrfs 채택 시 보호 작업 디렉터리·별도 정리 오너·실제 발급 권한이 필요하다. 후보는 workspace와 snapshot 발급자에 다른 UID를 요구하며, 일반 mount에서는 UID 매핑 또는 해당 namespace 권한 없이 커널이 `EPERM`으로 거절한다. **12**는 SDK/Watch 입장권을 공급하고 **16**은 첫 FD 전부터 같은 Source CAS/Prepared가 반환할 때까지 해당 lease를 원 예약과 함께 유지한다. |
| **22/D01·13** | Q Runtime에 공급자를 설치해 operation·attempt·immutable request·기대 선행 view·staged S snapshot과 정확한 비공개 `SourceCut`을 인증한다. **13**은 기존 게시와 재생 경계를 사용한다. |
| **T16/T10·중앙** | S에 설정된 Q는 `f08990c96ad7`이다. 코덱을 포함한 원격 Q `00d481d7e`의 pin 후보는 확인됐으며 정확한 SHA·ref·lock 승인과 S/Q/G locked 검증이 남았다. S Wire **0/15**, SDK **0/3**이며 기존 일괄 보류를 유지한다. [승인 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-hosted-q-pin-admission-intake-v1.json) · [기존 18개 요청·증거](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-paired-main-owner-exacts-v9.json) |

<a id="dec09-s01-producer-handoff"></a>

### 제품 입력 인수와 공개 순서

1. 05는 첫 FD 전 제품 lease를 빌려 준비 명부를 만들고 원 SDK/Watch 작업에 둔다. 16은 같은 Source CAS가 반환할 때까지 이를 유지한다.
2. 22/D01의 Q Runtime은 인증한 비공개 후보 cut을 공개 전에 넘긴다. 05는 같은 시도의 S staged snapshot과 대조해 명부를 봉인한다. 일반 Submit·staged Submit·새 PID의 pending Resume에서도 누락·외래 권위는 게시 전에 거절한다.
3. 동일 명부를 06과 15에 넘긴다. 검색은 선택 ticket·cursor에, 복구는 독립 FULL·BOOT·절체에 연결한다. 정적 인수와 기존 영수증은 유지하며 새 런타임 작업은 중앙의 원 배치를 사용한다. [공급 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-05-product-authority-supply-v1.json) · [현재 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-product-authority-supply-v1.json) · [06·15 인수물](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-05-q02-d02-handoff-v1.json) · [배치 보류](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-defer-individual-validation-for-main-batch-v1.json)

### 제품 수락

승인 설치 또는 통합 fixture에서 Watch 유실 뒤 첫 FD 재수집을 독립 FULL과 대조한다. 삭제·rename·같은 경로의 새 본문·중첩 ignore와 tracked 하위 경로를 포함한다. 중간 HEAD/index/ignore·루트 변경, 외래 시도, 보유권 철회, 누락·변조 명부와 취소를 주입한다. 정상은 06·15가 같은 cut을 재개방한다. 각 거절의 명부 발급·Source CAS·Q 게시, Q02 부분 DATA, D02 복구 자식·CAS·BOOT 효과는 0이어야 한다. W3는 [04의 승인 설치](04-signed-inputs.md)를 사용한다.

### 원본 보존

이전 상태와 작업 순서의 원문은 Git `b0a3686db185`의 이 경로에서 보존한다. 정리한 05 워크트리 4개와 중복 디렉터리 6개의 복원 입력은 원 영수증에 남아 있다. 중앙의 이전 staged 증거와 다른 소유 브랜치는 각각 그 소유자가 보관한다. [정리·복원](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-05-worktree-custody-v1.json)
