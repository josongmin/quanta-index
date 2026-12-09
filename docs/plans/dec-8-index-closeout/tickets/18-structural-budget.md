# 18 · Structural 원 요청 예산과 공개 admission

**W1 · Structural/Search Plane 채널.** `quanta-index-search-plane/src/query_dispatcher/routes/structural/{universe,eval,route,buckets,projection}.rs`와 기존 direct 입장 후보를 대조한다. Core `request_budget/structural_admission.rs`와 Runtime `native_read_session_transport/dsl.rs`는 원 오너의 hunk를 사용한다.

- 후보 수집·평가·count·projection이 같은 RequestBudget 및 절대 기한으로 중단되게 한다. pure NOT의 universe 수집 도중 취소와 count/page 도중 deadline을 실제로 발생시킨다. repo/view가 다른 동일 path/line을 별도 심볼로 취급하고 hit×chunk를 예산에 산입한다. Exact와 cursor는 집계가 끝난 뒤 발급한다.
- R18 direct 후보의 4,194,304 work units 및 32 MiB scratch admission과 IPC DATA encode 종료까지의 보유를 확인한다. 두 동시 요청은 별도 예산을 유지해야 한다. hit×chunk의 상한을 넘는 요청과 같은 요청의 중복 청구, 새 `AuxEpoch` 게시 뒤 이전 유효 cursor, 외래 또는 만료 epoch 거절, 부분 DATA 0과 grant 반환을 검증한다. UDS `native_dsl_structural_{cpu_refusal_releases_request_before_retry,scratch_refusal_releases_request_before_retry,exact_count_peer_cancel_returns_no_page}_v1`은 기존 18번 격리 후보의 fixture를 인수한다. [공용 UDS 등록](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/dsl.rs) · [18 후보의 중앙 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-18-protected-structural-remainder-v6.json)
- **종료.** 직접 Search Plane와 Native DSL 양쪽의 실제 공개 exact에서 정상 결과·취소·기한·예산을 같은 후보에서 판정한다. I02 정의 검색은 기존 제품 채택 결정을 소비한다. [Structural 검증 출발점](../../../../crates/quanta-index-search-plane/src/query_dispatcher/tests/structural.rs) · [Q Native 검색 격차](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md)

## 2026-12-09 감사와 합류 상태

**Structural 종료 미승인.** v6 보호 exact 30개 중 29개 통과, 1개 실패. v7에는 실패한 fixture만 고쳤다. v7의 첫 exact과 조건부 후속 29개는 이전 lock 기준으로 등록했다. 최신 main의 lock/vendor가 바뀌어 미착수 v7의 대체를 요청했다. 종전 본문 수를 현재 합류 후보로 계승하지 않는다.

| 동결 실행 | 판정 | 본문과 종료 |
| --- | --- | --- |
| v3 | FAILED | Direct 17/17, Native 7/8, exit 100. 두 번째 Interactive 자리가 없는 fixture에서 첫 요청 count gate가 풀린 뒤 실패했다. 이 실패는 encode 검사가 실행되기 전이다. |
| v5 | FAILED | Direct·Native는 이전 함수명 `admits_chunk`가 남아 E0425, 본문 0, exit 101. Unix IPC는 1/1, exit 0. |
| v6 `14076d3562d764b38f6f2ea3db1441b6dabfc38d` | FAILED | Native 동시성·encode 1/1, Direct 18/18, Unix IPC 1/1, Native 후속 9/10. 후속 exit 100. |
| v7 `ac567e6a11cbb3b09f727641192bfd270864cda2` | NOT_RUN | 첫 대상은 `native_dsl_structural_cold_corpus_uses_request_admission_and_scope_cache_v1` 하나다. v7 소스 tree는 `dcb65a56257f0f5d49a8858d67a06f74269f8107`. |

- **v6의 첫 실패와 수리.** cold 요청에서 `ResourceLimited`와 EOF를 관측한 직후 Native 전역 retained 기준선이 23,072,768 B에서 23,073,320 B로 증가했다. Catalog는 해당 세션 첫 retained read에서 64-slot `ObservationGroup`을 lazy 생성한다. 그 charge 구조가 552 B 차이와 일치한다. Structural corpus는 `load_corpus` 성공 후에만 등록되므로 해당 실패 위치는 Structural 캐시 재사용 검증보다 앞이다. v7은 같은 세션에서 먼저 `ReadProfile`로 Catalog만 초기화한 뒤 기준선을 잡는다. Structural 콜드 상태, typed 거절·EOF, drain 후 완전 반환, scoped 캐시 적재·재사용 단언을 모두 유지했다. [격리 후보의 수리 fixture](/Users/songmin/.codex/worktrees/dec8-18-cold-corpus/quanta-index/crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/dsl/structural_work_budget.rs#L198) · [Catalog 소유 경계](../../../../crates/quanta-index-catalog/src/native/authority/lifetime/read_attempt.rs#L435)
- **동결 근거.** [v6 선행 encode 1/1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-18-protected-structural-first-v6.json) · [v6 후속 28/29](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-18-protected-structural-remainder-v6.json) · [v7 첫 exact 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-18-protected-structural-cold-first-v7.json) · [조건부 v7 후속 29개](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-18-protected-structural-remainder-v7.json) · [공유 main 소유권 preflight](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-18-main-owned-integration-preflight-v7.json)

### main 대조와 선택

비교 기준은 실제 원격 `e7d21994c7248734d10ef22affd54b4d20d855a7`, 로컬 `7cb2622b473842f531788b6fc28bd2eec4faa420`이다. 후보와 로컬의 공동 기준은 `a7c1674fddc72c6230e630e0c75c401bd065dd1c`다. 이 기준 이후 로컬 main의 별도 변경인 Catalog format 거절 fixture `7cb2622b4`는 보존한다. 브랜치 해시뿐 아니라 patch 동등성과 두 main의 실제 호출을 대조했다.

| 경계 | 판정 |
| --- | --- |
| 기존 main | Search Plane의 pure-NOT 정상·AuxEpoch continuation과 Native retained view/cursor 기반은 이미 있다. 로컬 main의 128/129행 roster와 공용 admitted IPC 취소·기한·종료 개선도 보존한다. 기존 정상 경로 또는 test 이름이 있는 것은 원 Structural 예산과 grant 반환 증명이 아니다. |
| 레인 18 | R18 선행 `cb4e22985`와 소유 dirty hunk를 `00c0c9a61` 계열로 인수했다. Direct 원 예산·4,194,304 work/32 MiB·hit×chunk, Native 콜드 부과·범위 캐시·encode custody, 보호 route 반례는 현 후보를 선별 인수한다. v1–v5는 회귀 증거로만 남기고 적용 후보에서는 제외한다. |
| 06 / 공용 | `8bf2648ba`와 `fa1c35fa0`은 06 축이다. 18 소유 패치와 분리하고 06 scope를 먼저 합류시킨다. `DEC8-06-scope`는 READY_STATIC이며 별도 좁은 보호 실행 3/3은 18 본문 수에 포함하지 않는다. |
| 공유 checkout | 18 소유 패치의 35개 경로 중 공유 tracked unstaged 23개, untracked 3개가 겹치고 staged 겹침은 0개였다. tracked 23개 중 11개는 후보와 내용이 다르다. 공용 `server.rs`, `app/runtime.rs`, Native `dsl.rs`는 소유 hunk로만 적용한다. 공유 checkout HEAD/index에는 반영하지 않았다. |

격리 index에서 06과 분리된 [18 소유 패치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-18-v7-main-handoff/DEC8-18-v7-owned.patch)의 `git apply --cached --check`를 로컬 main 기준으로 통과시켰다. `git merge-tree --write-tree`로 계산한 06+18 결합 검토 tree `deac69299642129b6eac8307d0a0e905b4a63aab`는 v7과 비교해 위 Catalog fixture만 다르다. 그 tree는 공유 main 반영이나 런타임 PASS가 아니다.

### 최신 main 재대조

- 감사 중 로컬 main은 `cda2a80328c07bac9bc5996c0b7e20cc3ef9c4a6`로 전진했다. 06 경계 `fa1c35fa0`은 `cda2a803`, 06 fixture `8bf2648ba`는 `a2f903cf`로 실제 합류했다. 각각 stable patch ID와 세 경로의 최종 blob이 같다. 17 I01 `e6efd91d`도 보존한다. Source의 manifest **계약** 추가는 일반 typed repo/revision에 필요한 실제 물리 명부 공급이 아니다.
- 새 로컬 main에서 18의 35개 경로만 격리 index에 적용했다. `codex/dec8-18-main-candidate`의 `f48d1bcf797157aebf14476580ee43b7461cb183` / tree `6d880790d51b34c60ab5b96f56d384654e4b75f2`다. 35개 경로가 v7과 byte 단위로 같고 그 밖의 경로는 새 main을 그대로 상속한다. `git apply --cached --check`와 `git diff --cached --check`는 VERIFIED. 이 커밋은 로컬 main에 반영된 게 아니다.
- 새 lock은 SHA-256 `96b4da866fe5c8d86da11c0ffded99a1d9116e4ea9dd1aa3fe0b0a75515c1f6b`다. v7의 `9bcc3a03…`와 다르므로 최신 lock/vendor 전처리와 공유 hunk 소유권을 [v8 합류 preflight](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC8-18-main-owned-integration-preflight-v8.json)에 넘겼다. 새 tree 런타임 NOT_RUN. 이후 공유 main에 들어간 `0662958d8`의 `scripts/cargow` 변경은 합류 시 보존하고 중앙 runner는 실제 실행에 사용한 wrapper를 동결한다. 공유 main 코드에는 반영하지 않았다. 런타임 동결·공유 소유권 판정에 쓰이는 worktree와 미보존 detached 계보는 삭제하지 않았다.

### 남은 작업과 종료 기준

1. 중앙은 최신 lock/vendor 준비를 확인하고 `f48d1bcf7`의 콜드 exact만 먼저 판정한다. 동일 SHA/tree/lock에서 1/1, exit 0이면 같은 입력의 나머지 보호 exact 29개를 실행한다. 첫 요청이 실패하면 해당 본문의 첫 소유 원인만 수리한다.
2. 06은 이미 반영됐다. 통합 담당은 공유 dirty의 겹치는 hunk를 원 오너와 대조한 뒤, 같은 후보의 30/30 및 exit 0을 확인하고 공유 HEAD/index 직렬 절차로 18 소유 패치를 한 번만 반영한다. 최종 통합 tree의 관련 입력이 바뀌면 영향 selector만 새로 판정한다.
3. 기존 보호 범위와 별개로 **일반 typed repo/revision 성공**은 05 Source 명부의 실제 공급을 기다린다. **I02 정의 검색**은 제품 채택 결정 범위다. 보호 exact 통과로 이 둘이나 배포 승인을 닫지 않는다.
