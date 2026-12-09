# 02 · Java Bank 최초 Product 원인과 기본 스택

**W0 · P0.** S E04-05의 독립 진단·수리 경로다. [14 paid owner API](14-java-paid-owner.md)는 두 기존 Bank exact 통과에 의존한다. C1 durable 계약과 별도 후보로 판정한다.

## 현재 종단

S `0a21dc46bf2`의 기본 8 MiB map-alias는 초기 `SupplierOriginalSource → MissingContext`에서 0/1·exit 101이었다. 초기 세대 인계 수리 `d96f6a8a539` 뒤 중앙 재개는 Source 대여를 통과했고 Native DFG preissue 스택에서 **0/1·SIGABRT·exit 101**이었다. 이 재개의 Bank 단언과 header는 미진입이다. 이후 호출 프레임 수리 후보 tree `bbcc31a5daf2a3613c9063e0f40ef6a88b8b0aef`의 소유 13경로는 S main `e474895d8ee`와 동일하고, 새 map/header 증거는 아직 미수락이다. [12월 9일 Bank 입력·실행](../../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md#dec09-bank-input-audit)

## 소유 파일과 작업

S SDK `initial_generation_owner_v22.rs`, `normal_source_attribution_production_bootstrap_v1.rs`의 `freeze_and_create_initial_generation_owner_from_retained_v11`, `initial_java_owner_pair_v81.rs` 및 Runtime composition `port_impls.rs`가 첫 원인 경계다. FD precommit에서 검증한 root·Parser·Product owner·Native capture pair를 초기 Product에 보유 전달한다. 아직 설치 전 `runtime_floor_v1`에서 새 Java build owner를 조회하는 순환을 끊는다. Original Current·Source seal을 다시 확인하고 기존 delegate 설치 순서와 오류 보유를 유지한다.

**범위 밖.** 스택 상향, eager FULL, fixture 우회, C1 wire 변경, v119 그룹 계약 재설계는 하지 않는다. 실패 원인을 가리는 광범위한 catch/fallback도 추가하지 않는다.

**충돌 및 인계.** 최신 S main에는 Java field-chain 관련 대규모 dirty hunk가 있다. Bank owner는 해당 SDK/Runtime 파일만 소유하고 현재 source와 후계 tree의 함수 단위 차분을 본 뒤 합친다. 14는 Bank 통과 영수증과 소유 API를 받아 진행한다.

## 정확한 검증

- 기존 중앙 QBC 레인 `inc01-sdk-source-owner-snapshot-artifact`, `quanta-sdk-runtime-executor --lib --no-default-features --features native-item-index-memo-policy-test-support`, Java Class·Function·Module fixture와 기본 8 MiB를 유지한다. map 요청 `6aeea4c9a6084672b9024bec13a10e39`, pending-header `52e91c53f3840a916e245369b447bdd4`의 현재 상태를 먼저 확인하고 진행 중인 같은 요청을 중복 제출하지 않는다.
- 각 기존 exact가 `ensure_indexed`를 지나 selected=executed=passed 1/1·exit 0이어야 한다. map alias의 typed 거절, pending-header의 부분 상태 보존, 재시도 무추가 과금과 최종 정확 환급을 실제 본문에서 확인한다.
- 컴파일 실패는 본문 `NOT_RUN`, 시작 뒤 assertion 실패는 `FAILED`, 끊긴 receipt는 미종단으로 구분한다. 후계 tree의 코드 존재나 과거 `0/2`를 수락으로 승격하지 않는다.

근거 [S Bank 현행 종단과 후계](</Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md>), [S E04 Bank](</Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/04-warm-delta.md>), [최초 map receipt](</Users/songmin/Library/Caches/semantica-codegraph-v2-target/quanta-build-cli/_state/execution-roots/semantica-codegraph-v2-f8c07a0edb9b/lanes/inc01-sdk-source-owner-snapshot-artifact/verification-results/20261208T055712.913372Z-e8e962a77062/receipt.json>).
