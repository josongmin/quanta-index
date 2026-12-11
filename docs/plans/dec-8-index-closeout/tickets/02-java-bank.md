# 02 · Java Bank 최초 Product 원인과 기본 스택

**코드 합류 · 중앙 일괄 검증 대기.** S E04-05의 초기 Product 인계와 프레임 수리 `f5da7efd0738`, handoff 회귀 `941f1ce00b8`가 S main에 있다. Bank 02에 추가로 합칠 소유 코드는 확인되지 않았다. [14 paid owner API](14-java-paid-owner.md)는 소스에 합류했고, 02의 Bank map·header 두 exact는 검증 선행 조건으로 남았다. [02 코드 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-02-bank-integrated-code-batch-custody-v1.json)

## 현재 종단

S `0a21dc46bf2`의 기본 8 MiB map-alias는 초기 `SupplierOriginalSource → MissingContext`에서 0/1·exit 101이었다. 초기 세대 인계 수리 `d96f6a8a539` 뒤 중앙 재개는 Source 대여를 통과했고 Native DFG preissue 스택에서 **0/1·SIGABRT·exit 101**이었다. 이 재개의 Bank 단언과 header는 미진입이다. 이후 호출 프레임 수리 후보 tree `bbcc31a5daf2a3613c9063e0f40ef6a88b8b0aef`의 소유 13경로는 S main `e474895d8ee`와 동일하고, 새 map/header 증거는 아직 미수락이다. [12월 9일 Bank 입력·실행](../../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md#dec09-bank-input-audit)

## 소유 파일과 합류한 수리

S SDK `initial_generation_owner_v22.rs`, `normal_source_attribution_production_bootstrap_v1.rs`의 `freeze_and_create_initial_generation_owner_from_retained_v11`, `initial_java_owner_pair_v81.rs` 및 Runtime composition `port_impls.rs`가 첫 원인 경계다. FD precommit이 검증한 root·Parser·Product owner·Native capture pair를 초기 Product로 보유 전달하도록 수리했다. 설치 전 `runtime_floor_v1`에서 새 Java build owner를 조회하던 순환을 끊고 Original Current·Source seal 확인과 기존 delegate 설치 순서·오류 보유를 유지했다.

**범위 밖.** 스택 상향, eager FULL, fixture 우회, C1 wire 변경, v119 그룹 계약 재설계는 하지 않는다. 실패 원인을 가리는 광범위한 catch/fallback도 추가하지 않는다.

**소유와 인계.** 02는 최초 Product 인계, Bank 프레임과 handoff 회귀를 소유한다. 중앙은 실행 보류된 원 요청을 재사용해 기본 8 MiB에서 map → pending-header → handoff 회귀를 판정한다. 프레임 수리 후계의 map·header는 `0/2 NOT_RUN`이다. S `7734877bdcc`가 같은 Java capture 경로의 parent와 paid owner child를 바꿨다. 현행 main을 판정할 때 기존 두 exact와 8 MiB를 유지하면서 S/Q/G·lock을 다시 결속한다. [중앙 Git 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-CENTRAL.json) 02 결과를 회수한 뒤 14의 API 동결에서 map·header를 다시 판정한다. [02 일괄 검증 보류](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-02-defer-bank-runtime-for-batch-v1.json)

## 정확한 검증

- 기존 중앙 QBC 레인 `inc01-sdk-source-owner-snapshot-artifact`, `quanta-sdk-runtime-executor --lib --no-default-features --features native-item-index-memo-policy-test-support`, Java Class·Function·Module fixture와 기본 8 MiB를 유지한다. map 요청 `6aeea4c9a6084672b9024bec13a10e39`, pending-header `52e91c53f3840a916e245369b447bdd4`의 현재 상태를 먼저 확인하고 진행 중인 같은 요청을 중복 제출하지 않는다.
- 각 기존 exact가 `ensure_indexed`를 지나 selected=executed=passed 1/1·exit 0이어야 한다. map alias의 typed 거절, pending-header의 부분 상태 보존, 재시도 무추가 과금과 최종 정확 환급을 실제 본문에서 확인한다.
- 컴파일 실패는 본문 `NOT_RUN`, 시작 뒤 assertion 실패는 `FAILED`, 끊긴 receipt는 미종단으로 구분한다. 후계 tree의 코드 존재나 과거 `0/2`를 수락으로 승격하지 않는다.

근거 [S Bank 현행 종단과 후계](</Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md>), [S E04 Bank](</Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/04-warm-delta.md>), [최초 map receipt](</Users/songmin/Library/Caches/semantica-codegraph-v2-target/quanta-build-cli/_state/execution-roots/semantica-codegraph-v2-f8c07a0edb9b/lanes/inc01-sdk-source-owner-snapshot-artifact/verification-results/20261208T055712.913372Z-e8e962a77062/receipt.json>).
