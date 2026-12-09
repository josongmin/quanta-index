# 05 · S01 완전 Source 명부 발급

[ADR-0066](../../../../../semantica-codegraph-v2/docs/adr/ADR-0066-index-access-keeps-source-and-completion-authority.md#complete-source-observation)이 공용 계약을 소유한다. 이 티켓은 S 제품 발급과 검증을 추적한다.

<a id="dec09-s01-code-audit"></a>

## 현재 제품 호출

S SDK의 `scan_v4`는 기존 `scan_from_adapter_v3`를 호출한다. Watch는 Source CAS 전에 기존 postimage를 대조한다. 두 경로 모두 제품 스냅숏과 완전 명부를 연결해야 한다. Q searchd 바이너리는 보호 포트가 주입된 진입점 대신 현재 `run_command`를 호출한다. 실제 제품 provider 등록이 남았다. [SDK 진입](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/indexing_api/index_repository_stages_v4/scan_v4.rs#L83) · [Watch CAS](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/indexing_api/workspace_invalidator_factory.rs#L1067) · [Q 바이너리](../../../../crates/quanta-index-searchd-runtime/src/bin/quanta-index-searchd.rs#L9) · [보호 진입점](../../../../crates/quanta-index-searchd-runtime/src/native_product.rs#L2809)

| 코드 | 상태 |
| --- | --- |
| Q 공용 코덱·Kernel | 명부 준비·cut 결속·재개방 코덱 `08a51b1c0`, Kernel 포트 `44c53103b`, 교체된 게시 시도 거절 `2f9511f75`가 main에 있다. 동결 코덱 본문 **9/9 · exit 0**. [기존 중앙 코덱 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-paired-v9-q-codec-mac-v1.json) |
| S 스캐너·스냅숏 | S main의 기존 Original capture는 제외 경로·종류·사유를 보유한다. 완전 명부 스캐너와 Btrfs backend는 격리되어 있다. 현 backend tree `c31d8c3f6754`, 스캐너 합성 tree `0021d055b0fb`. Btrfs가 만든 읽기 전용 FD에서 모든 항목을 확인하고 누락된 중첩 subvolume·mount 경계·예산 부족을 lease 발급 전에 거절한다. 루트 신원을 마지막에 재검증한다. [현행 patch와 정적 검사](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-05-s-btrfs-snapshot-backend-v3.json) · 중앙 **READY_STATIC · 본문 0/0/0 · 정적 exit 0**. [중앙 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-05-s-product-snapshot-topology-intake-v3.json) |
| 제품 호출 후보 | 16의 `3edf581d350`은 Store 테스트에서 내구 Source CAS 적용 증거를 보존한다. 22/D01의 `53395dd4b`는 주입된 Prepared 권위 검증과 선택된 Native의 보호 재시작 거절을 Q main에 합류시켰다. 실제 searchd provider 설치와 같은 작업의 결합 검증이 남았다. [16 인수](16-operational-publication.md) · [22/D01 구현](22-lexical-pack-cutover.md) |

<a id="dec09-s01-producer-handoff"></a>

## 남은 작업

1. **05와 설치 오너**가 실제 Linux 저장소의 논리 경로를 동일한 읽기 전용 스냅숏 FD로 연결한다. 같은 뷰에서 Git HEAD·유효 index·config·적용 ignore를 해석하고 tracked 하위 경로를 판정한다. 설치 오너가 발급 UID 권한, 원본의 모든 mount와 외부 Git 입력을 보유한다. 스냅숏 순회에는 원본에만 있던 mount가 나타나지 않는다.
2. **12·16**이 SDK/Watch 입장권을 연결하고 첫 FD 전부터 같은 Source CAS/Prepared 반환까지 그 lease를 보유한다. **22/D01**이 같은 operation·attempt와 staged S snapshot에 결속된 비공개 Q `SourceCut`을 인증한다. **05**는 이 cut으로만 준비 명부를 봉인한다. **13**은 기존 게시와 재생 경계를 사용한다. [제품 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-product-authority-supply-v1.json)
3. **06·15**가 같은 명부를 재개방한다. 06은 repo/revision 검색과 cursor, 15는 독립 FULL·FD6·BOOT·절체를 연결한다. [06](06-query-scope.md) · [15](15-source-recovery.md)
4. **T16/T10·중앙**이 정확한 Q SHA·ref·lock을 승인하고 기존 합동 검증을 진행한다. S Wire **0/15**, SDK **0/3**이다. 해당 합류 조건은 [승인 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-hosted-q-pin-admission-intake-v1.json)와 [기존 중앙 배치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-paired-main-owner-exacts-v9.json)에 남긴다.

## 제품 수락

Watch 유실 뒤 첫 FD 재수집을 독립 FULL 결과와 대조한다. 삭제·rename·본문 교체·중첩 ignore·tracked 경로를 포함한다. 루트·HEAD/index/ignore 변경, 외래 시도, lease 철회, 누락·변조, 취소, 중첩 subvolume이나 외부 mount에서는 명부 발급·Source CAS·Q 게시 효과가 0이어야 한다. 정상은 Q02와 D02가 같은 cut을 재개방한다. [설치 승인 입력](04-signed-inputs.md)
