# 18 · Structural 원 요청 예산과 공개 admission

**현재 상태 · 코드 합류 완료, 중앙 일괄 검증 대기.** Native 커서·콜드 적재 예산과 회귀를 포함한 35개 소유 경로가 로컬 main `364fd5390`에 있다. 중앙 21은 기존 33개 exact를 인수했다. 중앙 관측 `2026-12-09T15:52:45.166776+09:00` 기준 18 실행은 시작 대기이고 최신 후보 본문은 0개다. 일반 typed repo/revision은 [05 Source 명부](05-source-authority.md)와 [06 공개 scope](06-query-scope.md)의 별도 제품 범위다. [18 중앙 인수 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-18-landed-main-batch-input.json)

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

- **v6의 첫 실패와 수리.** cold 요청에서 `ResourceLimited`와 EOF를 관측한 직후 Native 전역 retained 기준선이 23,072,768 B에서 23,073,320 B로 증가했다. Catalog는 해당 세션 첫 retained read에서 64-slot `ObservationGroup`을 lazy 생성한다. 그 charge 구조가 552 B 차이와 일치한다. Structural corpus는 `load_corpus` 성공 후에만 등록되므로 해당 실패 위치는 Structural 캐시 재사용 검증보다 앞이다. v7은 같은 세션에서 먼저 `ReadProfile`로 Catalog만 초기화한 뒤 기준선을 잡는다. Structural 콜드 상태, typed 거절·EOF, drain 후 완전 반환, scoped 캐시 적재·재사용 단언을 모두 유지했다. [격리 후보의 수리 fixture](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/frozen-v7-source/crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/dsl/structural_work_budget.rs#L198) · [Catalog 소유 경계](../../../../crates/quanta-index-catalog/src/native/authority/lifetime/read_attempt.rs#L435)
- **동결 근거.** [v6 선행 encode 1/1](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-18-protected-structural-first-v6.json) · [v6 후속 28/29](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-18-protected-structural-remainder-v6.json) · [v7 첫 exact 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/deferred-for-main-batch/DEC8-18-protected-structural-cold-first-v7.json) · [조건부 v7 후속 29개](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/deferred-for-main-batch/DEC8-18-protected-structural-remainder-v7.json) · [공유 main 소유권 preflight](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/deferred-for-main-batch/DEC8-18-main-owned-integration-preflight-v7.json)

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

## 2026-12-09 코드 재감사

로컬 main `fd5bb8f23163ba660b04b1af6545adf507afb20b`, 원격 main `e7d21994c7248734d10ef22affd54b4d20d855a7`, 격리 후보 `f48d1bcf797157aebf14476580ee43b7461cb183`를 대조했다. **18은 구현 보완·런타임 재검증·공유 합류가 남아 있다.** 06 scope는 `cda2a803`과 `a2f903cf`로 합류했다.

| 경계 | 코드에서 확인한 상태 |
| --- | --- |
| Direct Search Plane | main의 IPC 어댑터는 일반 `dispatch`를 호출한다. 후보는 `dispatch_query_ipc_v1`에서 원 요청에 4,194,304 work units·32 MiB scratch를 붙인다. 후보 수집, pure-NOT, hit×chunk, count, projection, AuxEpoch continuation이 이 요청을 공유한다. 범위를 확정한 뒤 exact count와 cursor를 만든다. [main 호출](/Users/songmin/Documents/code-new/quanta-index/crates/quanta-index-searchd/src/app/ipc_dispatcher.rs#L90) · [후보 진입점](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/frozen-v7-source/crates/quanta-index-search-plane/src/query_dispatcher/dispatcher.rs#L755) |
| Native DSL | main은 corpus 적재 후 기존 WorkBudget으로 평가한다. 후보는 corpus 조회 전 Structural admission을 열고 파일 hash·decode와 shared evaluator에 전달한다. 캐시는 projection binding과 typed scope로 식별한다. 반환 page가 Structural scratch와 Interactive reservation을 serialize까지 보유한다. [후보 Native 진입점](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/frozen-v7-source/crates/quanta-index-searchd-runtime/src/native_read_session_transport/dsl.rs#L235) |
| IPC 응답 | 후보는 decoded 응답과 Structural scratch를 encode까지, dispatch permit을 frame write까지 보유한다. v6의 UDS 반례는 encode 전 거절·취소에서 DATA가 없고 grant가 반환됨을 확인했다. write 중 연결 중단은 프레임 일부 바이트가 전송될 수 있으므로 완성된 DATA 프레임과 구분한다. [IPC 응답 경로](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/frozen-v7-source/crates/quanta-index-ipc/src/server.rs#L2351) |

### 수리 전 코드 감사와 당시 종료 기준

1. **Native Structural cursor의 scratch 보완.** Native 입력 검증은 view/projection/query와 빈 ID를 확인한다. 평가 경로가 `after.candidate_id`를 먼저 복제하고 page heap은 다음 복제만 사전 청구한다. 경계 ID를 빌려 첫 복제를 없애거나 해당 복제를 원 scratch에 미리 청구한다. 같은 view/projection/query의 긴 ID와 제한된 scratch로 사전 거절·완성 DATA 0·grant 반환을 검증하고, 정상 continuation을 함께 확인한다. [Native 검증](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/frozen-v7-source/crates/quanta-index-searchd-runtime/src/native_read_session_transport/dsl.rs#L211) · [첫 복제](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/frozen-v7-source/crates/quanta-index-search-plane/src/query_dispatcher/routes/structural/route.rs#L249) · [page heap 청구](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/frozen-v7-source/crates/quanta-index-search-plane/src/query_dispatcher/routes/structural/route.rs#L372)
2. **Native 콜드 적재의 work 청구 경계 확인.** 원 WorkBudget이 map/header/owner 읽기와 deadline을 관리하고 Structural allowance가 파일 hash·decode를 청구한다. 헤더 hash·decode 및 scope 제한 순회는 Structural work units에 별도로 부과되지 않는다. 제한 scope는 corpus 전체를 적재한 뒤 제외할 ID를 `Vec`에 복제한다. 이 추가 목록은 Structural scratch를 따로 청구하지 않는다. 제외 ID 복제 전에 scratch를 청구하거나 추가 목록 없이 제한한다. 해당 경계의 원 work·scratch 거절과 정상 scope 정확 건수를 검증한다. [헤더 로드](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/frozen-v7-source/crates/quanta-index-searchd-runtime/src/native_read_session_transport/dsl.rs#L550) · [콜드 corpus](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/frozen-v7-source/crates/quanta-index-searchd-runtime/src/native_read_session_transport/dsl.rs#L586) · [scope 제한](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/frozen-v7-source/crates/quanta-index-search-plane/src/native_dsl.rs#L158)
3. **중앙 실행.** v8은 새 lock `96b4da86…`와 35개 경로의 격리 적용 확인까지 `READY_STATIC`, selected/executed/passed `0/0/0`, exit `0`이다. 공유 적용은 `BLOCKED`다. 최신 lock에서 18 런타임은 `NOT_RUN`이며 구 lock의 29/30은 v6 기록이다. 1번 수리 후보의 SHA/tree/lock 및 wrapper를 고정하고, 이전 콜드 실패 exact와 신규 경계 반례를 먼저 실행한다. 이어서 기존 보호 exact의 나머지 29개를 같은 입력에서 판정한다. [v8 중앙 영수증](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-18-main-owned-integration-preflight-v8.json)
4. **공유 합류.** 현재 35개 소유 경로에 base 이후 커밋 겹침은 0개다. 공유 작업 트리에는 tracked unstaged 23개와 untracked 3개가 겹친다. tracked 23개 중 11개와 untracked 3개가 후보와 다르다. 18과 Runtime/IPC 오너가 RequestBudget, Native DSL, Structural route의 차이를 함수 단위로 확인한 뒤 통과 후보만 공유 HEAD/index 직렬 절차로 반영한다. [소유 패치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-18-v7-main-handoff/DEC8-18-v7-owned.patch)

일반 typed repo/revision 성공은 05의 실제 Source 명부 공급에 달려 있다. I02 정의 검색은 제품 채택 결정을 소비한다.

## Native 예산 수리 v9

수리 당시 격리 후보는 `ce8941b21049e8e54f2e522a8f7461d6bc03299a` / tree `fb997366b28d57a61422f7f6fe20e5953b9483c7` / lock SHA-256 `96b4da866fe5c8d86da11c0ffded99a1d9116e4ea9dd1aa3fe0b0a75515c1f6b`다. 06 scope가 포함된 `fa535d7b6` 위에 18 소유 35경로를 올리고 아래 두 경계를 수리했다.

- Native는 입력 커서 ID를 복제하기 전에 원 요청의 scratch를 청구한다. 공개 UDS 회귀는 발급된 view/projection/query를 보존하고 ID만 늘려 최초 scratch 거절·완성 DATA 0·grant 반환을 확인한다. 이후 원래 커서로 정상 continuation을 확인한다.
- 콜드 적재에서 scope key, chunk-index, header owner/hash/decode, owner 순회와 chunk/tree 적재를 같은 Structural work allowance에 청구한다. scope 제한은 스캔과 제거를 청구하고, 제외 ID 목록의 임시 scratch를 먼저 확보한다. work·scratch 거절 시 상태 유지와 충분한 예산에서의 제거를 두 단위 회귀로 확인한다. 공개 콜드 회귀는 1 work unit에서 header owner 거절과 drain, scoped cache 재사용을 확인한다.
- 정적 확인은 `rustfmt --check`와 `git diff --check` 통과다. 중앙 실행은 `NOT_RUN`이다. 새 lock의 콜드 exact 1개가 1/1·exit 0을 반환하면 동일 SHA/tree/lock과 실제 wrapper로 Direct 20, IPC 1, Native 11을 판정한다. 전체 33개에는 기존 30개와 신규 3개가 포함된다. [콜드 선행 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/deferred-for-main-batch/DEC9-18-native-budget-cold-first-v9.json) · [후속 32개 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/deferred-for-main-batch/DEC9-18-native-budget-protected-remainder-v9.json)
- 공유 합류는 위 영수증과 Runtime/IPC 소유권 조율을 기다린다. 공유 DSL fixture의 별도 `generic_seal` 단언 13줄은 로컬 작업을 유지할 수 있도록 후보 적용 검사까지 한 보존 패치에 기록했다. [35경로 후보 패치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/DEC9-18-v9-owned.patch) · [공유 오너 preflight 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/deferred-for-main-batch/DEC9-18-native-budget-shared-owner-preflight-v9.json) · [별도 보존 패치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/preserve-uncommitted-generic-seal.patch)

중앙 상태 관측 `2026-12-09T14:51:05.017379+09:00` 기준으로 v9 시작·종료 영수증과 공유 오너 응답을 확인하지 못했다. 콜드/후속 요청은 접수 대기이고 최신 실행 본문은 `0`, exit는 미기록이다. 동결 후보를 그대로 유지하고 중앙에 가용 ARM64 runner로 기존 요청을 처리하도록 공급 항목을 연결했다. [runner 공급 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/deferred-for-main-batch/DEC9-18-native-budget-runner-supply-v9.json)

## 로컬 main 선별 합류와 일괄 검증 인계

- 18 소유 35개 경로를 `364fd53900c38e2ebb9587e7e3557e39e56d012f` / tree `f39e7d24d6a9ee198d6858baf682f99f05664ceb`로 로컬 main에 반영했다. 06 scope와 기존 main의 Native Source pack 접근자를 유지했다. Native DSL fixture의 별도 `generic_seal` 검증 13줄은 공유 작업본에 유지했다.
- `git diff --check`와 합류 tree·35개 경로 확인은 `VERIFIED`다. 이번 단계의 런타임은 `NOT_RUN`이다. 기존 cold 1개와 후속 32개 selector를 그대로 보존했고, 본문 0개·exit 미기록 상태로 main 일괄 검증에 넘겼다. [중앙 일괄 검증 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/main-batch-input.json)
- v7·v8의 소유 구현은 v9와 합류 코드에 인수했다. 원 후보 SHA와 보존 패치·소스는 브랜치와 worktree를 독립 복구할 수 있게 모았다. 실행 영수증이 있는 v3·v5·v6의 동결 checkout과 원 R18 checkout은 증거에 연결돼 있다. [후보 이력 bundle과 위치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-18-native-budget-handoff/archived-candidate-sources.json)

Q 원격 `90299810e`에서 합류한 35경로 중 31개 blob은 `364fd5390`과 같다. 나머지 4개는 Native startup, 두 seal re-export와 UDS 공용 `publish()`의 seal 왕복 단언을 포함한다. 기존 콜드 1개와 후속 32개의 정적 인수는 원 동결에 귀속하고 현행 본문은 **NOT_RUN**이다. 실행 재개 시 같은 selector를 현행 tree·`scripts/cargow`에 결속한다. [중앙 소스 대조](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-CENTRAL-current-search-and-recovery-source-intake.json) [v9 중앙 인수 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-18-landed-main-batch-input.json)
