# 05 · S01 완전 Source 명부 발급

공용 계약은 [ADR-0066](../../../../../semantica-codegraph-v2/docs/adr/ADR-0066-index-access-keeps-source-and-completion-authority.md#complete-source-observation)에 있다. 이 티켓이 S 스냅숏 발급·명부 봉인의 단일 인수 지점이다.

<a id="dec09-s01-code-audit"></a>

## 현재 코드와 증거

- **S main `3c729d3440f`.** first-FD 스캐너·Btrfs backend·SDK carrier·Prepared 스트림 responder가 합류했다. `4576373c883` 소유 7개 파일 중 6개는 main과 동일하고, 나머지 스캐너 파일은 Linux 타입 수리 `16d6b0cbe1f`와 동일하다. Mac 물리·논리 root exact **1/1 · exit 0**, ARM64 Linux는 **컴파일 exit 0·본문 0**이다. 두 동결 검증이 사용한 Q pin은 `00d481d7e`다. V50 이후 hosted pin·lock 전환은 기존 외부 workspace 오너가 관리한다. [Mac 실행](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-05-physical-snapshot-root-existing-qbc-v2.json) · [Linux 컴파일](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-05-physical-snapshot-linux-type-repair-v6.json)
- **S main `53975df3818`.** 논리 경로가 그대로인 채 live repo 디렉터리가 교체되는 경우를 거절한다. live subvolume과 frozen snapshot의 대응 inode, 공급받은 snapshot FD를 검사하고 불일치·mount 경계에서 lease를 철회한다. 공유 main의 exact-index rustfmt·staged safety 통과. 새 Linux 회귀 본문 미실행. [합류 코드](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-source-authority-wire/src/btrfs_worktree_snapshot_v1.rs#L260) · [중앙 정적 인수 · 본문 0](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-05-s-btrfs-logical-root-pair-intake-v1.json)
- **S main 5ab9e9743a9.** Btrfs source·snapshot·스캔 root·정리 경계가 같은 mount ID를 요구한다. 같은 inode를 공유하는 다른 mount의 FD도 거절한다. STATX_MNT_ID를 제공하는 Linux 커널이 필요하다. 후계 bdc296e1d5f의 로컬 회귀는 /proc에 의존하지 않는다. 동일 inode의 bind mount 거절은 기존 Linux 제품 수락에 남는다. [후계 정적 인수 · 본문 0](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-05-s-btrfs-mounted-identity-main-intake-v1.json) [mount 검사](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-source-authority-wire/src/btrfs_worktree_snapshot_v1/mount.rs)
- **S main 95cf240ae07.** 스냅숏 FD 기준으로 .git, linked worktree의 private Git dir, commondir를 연다. 논리 절대 경로는 캡처한 subvolume의 FD 아래에서 해석하고, 상대 경로는 원래 부모 경로를 유지한 채 커널에 연다. 외부 경로·symlink·다른 mount를 거절한다. exact-index rustfmt·staged safety 통과. 새 Linux 회귀 본문 미실행. [합류 코드](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-source-authority-wire/src/btrfs_worktree_snapshot_v1/git_admin.rs#L57) · [중앙 정적 인수 · 본문 0](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-05-frozen-git-admin-layout-intake-v1.json)
- **S main `0530b95f077` → `7481a5c9d7e`.** Git 관리 FD 대여는 읽기 전후에 live repo의 inode·mount와 스냅숏의 대응을 검사하고, 실패 시 lease를 철회한다. `SourceTrackedGitPathsV1`은 보호된 Git의 stage 출력을 검증한다. 현재 파일 종류가 달라도 인덱스의 동일 경로를 인정하고, 디렉터리 하위 조회는 슬래시 경계를 지킨다. Git 예약 관리 경로가 출력에 섞이면 거절한다. V3 후보의 patch·tree·3개 소유 blob이 중앙 동결과 일치한다. 판정은 `READY_STATIC`, 실행 본문 0이다. [tracked-path 구현](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-source-authority-wire/src/original_repository_source_scan_v3/tracked_git_paths_v1.rs) · [중앙 정적 인수 V3](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-05-frozen-git-read-and-tracked-paths-intake-v3.json)
- **S main `cda9e148007`.** Git 관리 FD와 Source stamp 재검증에서 같은 디렉터리 전용 `openat2` 경계를 사용한다. live subvolume 이름에서 symlink와 비디렉터리 교체를 거절하며 실패한 lease는 다시 사용할 수 없다. 기존 inode·mount·Btrfs UUID 검사는 이어진다. 중앙 동결의 patch·합류 tree·3개 소유 blob을 대조했다. 판정은 `READY_STATIC`, 실행 본문 0이다. [공통 revalidation](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-source-authority-wire/src/btrfs_worktree_snapshot_v1.rs#L267) · [중앙 정적 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-05-live-source-directory-reopen-intake-v1.json)
- **Q main.** 코덱 `08a51b1c0`, 상속 FD 입장 `53395dd4b`, 보호 Submit `ced00c67a`, 비공개 Product·승인 호출 `537962716`을 인수한다. 동결 코덱 본문 **9/9 · exit 0**이다. S `PreparedOwnerV1`의 제품 구현·소켓 공급이 남았다. [Q 진입](../../../../crates/quanta-index-searchd-runtime/src/native_product.rs#L2914) · [중앙 코덱 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-paired-v9-q-codec-mac-v1.json) · [16의 실제 호출 추적](16-operational-publication.md) · [설치 원본 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-16-installed-source-prepared-owner-reconciliation-v2.json)

<a id="dec09-s01-producer-handoff"></a>

## 한 명씩 맡는 쓰기 경계

| 담당 | 다음 구현과 인수 기준 |
| --- | --- |
| **05 · S01** | 설치 오너가 승인한 Linux mount namespace와 issuer 권한에서 Btrfs snapshot을 한 번 발급한다. 같은 FD의 실제 HEAD, 유효 index, Git config, 저장소 안팎의 적용 ignore 및 tracked 하위 경로를 한 `SourceObservationSnapshotLeaseV1` 구현에서 읽는다. 동일 행을 기존 Wire·SDK carrier로 넘기고, 22/D01이 인증한 같은 시도의 비공개 cut으로만 봉인한다. 누락된 입력과 상실한 보유권은 효과 전에 typed 거절한다. 현재 trait 구현은 fixture에 있고, `capture_v1`·`borrow_btrfs_owner_v1`·`scan_source_observation_from_adapter_v1`의 제품 연결이 첫 잔여다. |
| **12 · SDK 입장** | 05가 만든 lease를 SDK/Watch 진입의 기존 작업에 연결한다. `scan_v4`의 기본 `scan_from_adapter_v3` 경로와 보호 발급 경로의 계약을 구분한다. [SDK 진입](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/indexing_api/index_repository_stages_v4/scan_v4.rs#L83) |
| **16 · Source CAS / 13 · 게시** | 16이 실제 `PreparedOwnerV1`과 관측 CAS에서 05의 lease를 같은 예약의 CAS/Prepared 반환까지 보유한다. 13은 원 Pending·Stage·terminal과 재생을 이어 붙인다. [16 경계](16-operational-publication.md) · [13 경계](13-c1-publication-replay.md) |
| **22/D01 · Q precommit** | 기존 상속 FD 입장에 실제 provider endpoint를 연결하고 operation·attempt·원 요청·Q 비공개 `SourceCut` 및 staged S snapshot을 인증한다. [Q 오너](22-lexical-pack-cutover.md) |
| **06·15 · 소비** | 인증된 동일 cut의 명부를 `reopen_v1`으로 읽어 검색/cursor 또는 FULL·FD6·BOOT 복구에 연결한다. [06](06-query-scope.md) · [15](15-source-recovery.md) |

기존 후보와 각 오너의 원 요청을 승계한다. 다른 티켓에서 S 명부 발급기·Git 정책 해석·Btrfs 스캐너를 다시 만들지 않는다. 설치 공급이 들어오기 전에는 SHA/경로/협력 잠금만으로 물리 권위를 대체하지 않는다. 호스트 증거는 실제 발급 UID, live mount 보유와 효과적인 Git 입력을 한 cut에 결속한다. [제품 공급 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-product-authority-supply-v1.json)

### 설치 인계에서 확인할 실제 입력

- 04/설치 오너는 승인된 Linux 호스트의 Btrfs subvolume FD와 실제 발급 UID, 발급 시점부터 바뀌지 않는 mount namespace, 읽기 전용 snapshot의 보호 저장 위치와 정리 주체를 공급한다. 설치 호스트에 대한 이 공급은 아직 확인되지 않았다. [04 설치 입력](04-signed-inputs.md) · [05 topology·발급 권한 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-05-s-product-snapshot-topology-intake-v3.json)
- 05는 Git admin·공용 디렉터리·유효 index·effective config와 include·excludes 및 .gitignore를 같은 불변 뷰에서 해석한다. 외부 경로도 같은 권위로 보유할 수 있을 때만 입장한다. 기존 Product History Git 실행기는 보호된 Git과 cwd로 HEAD를 읽으며 HOME·XDG_CONFIG_HOME은 설치 환경에서 인수한다. 명부 발급자는 이 값들이 읽게 하는 config와 ignore도 같은 불변 뷰에 보유해야 한다. [기존 History Git 경로](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/indexing_api/product_history_git_capture_v3.rs#L276) · [Git bootstrap 환경](../../../../shared/quanta-explicit-fd-process/src/git_bootstrap_authority_v1.rs#L35)
- 보호 Git reader는 발급된 worktree·private/common FD를 명시 입력으로 사용한다. snapshot cwd에서 .git을 다시 검색하면 원본 gitfile의 절대 경로가 live admin으로 돌아갈 수 있다. FD callback의 읽기·재검증을 끝낸 후 같은 lease와 Q cut으로만 발급한다.
- 설치 Git child에는 동일 읽기 전용 worktree/private/common 디렉터리 FD와 유효 config/input 범위를 전달하는 읽기 격리 경계가 필요하다. 현 일반 실행기는 cwd만 넘기고 고정 FD 실행기는 SQLite용 디렉터리·파일 두 개를 넘긴다. [명시 FD 실행기](../../../../shared/quanta-explicit-fd-process/src/request.rs#L36)
- Q의 기존 Prepared 후보에는 `AttemptRef`, `immutable_request`, `next_source`, `input_context_digest`가 있고, 응답 신원에는 `staged_snapshot`도 있다. 설치된 16 `PreparedOwnerV1`이 원 Pending/Prepared와 스냅숏 보유권으로 같은 시도를 인증할 때, S 원본으로 repo·revision을 확인하고 `input_context_digest`와 `staged_snapshot`을 05 명부 봉인에 전달한다. 이 인계의 wire 필드는 이미 있다. [Q 후보 생성](../../../../crates/quanta-index-kernel/src/update.rs#L3476) · [S 보유권 인터페이스](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-execution/src/native_prepared_inherited_v1.rs#L103)
- V50 이후 hosted Q pin 6779e016e는 S main d2f84458923에서 인수했다. 기존 Source 본문은 각 실행이 동결한 Q pin에 귀속한다.

## 제품 수락

기존 27개 중앙 배치에는 Q 코덱 9개 통과가 기록됐다. S Wire 15개·SDK 3개는 해당 동결에서 실행되지 않았다. 위 Mac exact와 결합 W2는 각각 별도 검증이다. 실 Btrfs와 서로 다른 UID의 설치 본문은 **0건**이다. 성공은 Watch 유실 뒤 첫 FD 명부와 독립 FULL 일치 및 06/15의 같은 cut 재개방으로 확인한다. foreign attempt, 새 디렉터리로 교체, 루트·Git drift, nested subvolume·mount, lease 철회, 명부 변조·취소는 발급·CAS·게시 효과 0을 요구한다. [기존 중앙 배치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-paired-main-owner-exacts-v9.json)

종료된 05 동결의 S·Q·G 임시 worktree를 퇴역했다. S `4576373c883`은 기존 archive ref로 복원할 수 있고 Q/G 핀은 Git ref에 남는다. [이전 05 정리 영수증](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-05-worktree-custody-v1.json)
