# I03 · 미저장 버퍼의 저장소별 격리

우선순위 **P1**. 다중 저장소의 미저장 검색을 제공하는 기능의 필수 조건이다.

## 현황

현재 main 작업 트리의 오버레이 신원은 인증된 `(repository, path)`다. 서로 다른 repo의 같은 경로는 공존하고, 같은 repo의 중복과 잘못된 witness·저장소로의 저장은 거절한다. [lexical 충돌·masking](../../../../crates/quanta-index-lexical/src/native/text_reader.rs#L1071) · [wire witness·hit repository](../../../../crates/quanta-index-contract/src/native_protocol/headless.rs#L59) · [저장 검사](../../../../crates/quanta-index-searchd-runtime/src/native_overlay_transport.rs#L77). [10 진행 기록](../../nov-20-native-cutover-closeout/tickets/10-native-ide-agent-gaps.md#진행-기록)은 두 repo의 수정·삭제·생성, 재시작, 저장소별 저장과 publisher lease 회귀를 집중 실행한 범위에서 `VERIFIED`로 기록한다. 12월 3일 `just rust-public-api`는 고정 `nightly-2026-08-01`로 계약·SDK의 기준선 3개와 일치해 **VERIFIED · exit 0**이다. 설치 후보 수용은 V03에서 별도로 확인한다. [공개 API 검사](/Users/songmin/.codex/artifacts/quanta-source-stage-audit.40Us9mXh/public-api.log)

기존 파일 수정에서 오버레이 경로를 생략하면 기준 Source 경로를 저장 요청과 선택 결과에 결속한다. 동일 본문을 다른 경로로 게시하려면 오버레이에서 경로를 명시해야 한다. 삭제 저장은 `next=None`을 요구한다. 인증 중 같은 요청이 먼저 저장을 마치면 뒤따른 요청은 결속된 요청 신원으로 재시도를 판정한다. [경로 인증](../../../../crates/quanta-index-searchd-runtime/src/native_overlay_transport.rs#L233) · [저장 회귀](../../../../crates/quanta-index-searchd-runtime/tests/native_overlay_uds/repository_identity.rs#L692) · [경쟁 회귀](../../../../crates/quanta-index-searchd-runtime/src/native_overlay.rs#L1507)

12월 3일 첫 Nextest `e47a789e-7359-4027-b216-798e3a4c8f1e`에서 오버레이 **19/20 `FAILED`**였다. 저장 회귀가 공용 fixture의 문서 4개 한도에서 문서 5개를 열었다. 이 회귀에만 5개를 허용한 Nextest `321835aa-1489-482b-bfb3-2b9a1ea5b1be`에서 Runtime 유닛 **8/8**과 공개 UDS **12/12 `VERIFIED`**였다. 경로 상속과 명시적 이름 변경, 삭제 게시 후 오버레이 정리, 같은 요청의 동시 저장 재시도를 확인했다. [첫 실행](/Users/songmin/.codex/artifacts/quanta-i03-goal.XtTvuhe1/nextest.log) · [재실행](/Users/songmin/.codex/artifacts/quanta-i03-goal.XtTvuhe1/nextest-retry.log)

## 작업 범위

- 오버레이 소유권을 인증된 repo·경로 및 owner에 결속한다. 같은 저장소 내부의 실제 충돌은 명시적으로 거절한다. 수정·삭제·새 파일과 기존 Source masking은 유지한다.
- 저장 CAS가 같은 owner·Source를 게시한 뒤 해당 오버레이만 해제한다. 데몬·publisher 재시작 뒤의 기존 세션 거절과 호출자 재제출을 확인한다.

## 완료 조건

아래 완료 표시는 로컬 UDS 수용에 귀속한다. 서명 설치 수용은 [V03](V03-signed-release.md)에서 확인한다.

- [x] 서로 다른 두 repo의 같은 상대 경로를 동시에 편집한다. A의 저장 CAS는 A의 버퍼만 해제한다. 삭제·재생성도 해당 repo에만 적용한다. [저장 격리](../../../../crates/quanta-index-searchd-runtime/tests/native_overlay_uds/repository_identity.rs#L831) · [삭제·재생성](../../../../crates/quanta-index-searchd-runtime/tests/native_overlay_uds/repository_identity.rs#L285)
- [x] 경합에 밀린 revision·corpus는 거절한다. publisher 종료와 데몬 재시작 뒤 이전 세션은 거절한다. 새 세션은 게시본을 읽고, 다시 제출한 텍스트만 미저장 결과로 읽는다. [corpus 경합 및 재제출](../../../../crates/quanta-index-searchd-runtime/tests/native_overlay_uds/overlay_search.rs) · [publisher 종료](../../../../crates/quanta-index-searchd-runtime/tests/native_overlay_uds.rs#L1361)
- [x] 두 repo의 동일 NFC 경로와 repo A의 미저장 NFD 경로를 `Latest`로 SourceAdvance 전후 조회하는 회귀를 추가했다. repo A의 가림이 repo B에 번지지 않고, NFC·NFD 원본 바이트가 구분되며, repo A의 동일 NFC 중복은 거절되어야 한다. Nextest `c6fa7d37-b39c-490d-a089-95a955bf4e2a`에서 이 본문은 **1/1 `VERIFIED`**였다. 해당 실행에서 Unicode 재시작 조합과 서명 설치 수용은 `NOT_RUN`이었다. [새 fixture](../../../../crates/quanta-index-searchd-runtime/tests/native_overlay_uds/repository_identity.rs#L447) · [Source 경로 규칙](../../../../crates/quanta-index-contract/src/index/source_path.rs#L9)

### 12월 3일 · Unicode 로컬 재시작 회귀

격리 후보와 로컬 `main` 합류 SHA는 모두 `b19416871daa31209575100bce1f244b9e2f6e3b`다. 이전 세션의 검색·스냅샷과 publisher 갱신을 거절한다. 새 세션에서 재제출 전에는 두 repo의 저장본을 반환하며, 재제출 후에는 repo A의 편집이 A의 저장본만 가린다. repo B의 저장본과 repo A의 NFC·NFD 원본 경로 바이트 및 결과 출처를 정확히 비교한다. Nextest `dd424b6c-0fee-4eb8-878b-81b2f7284a87`에서 **1/1 `VERIFIED` · exit 0**이며 같은 바이너리의 다른 12개 본문은 선택 범위 밖이었다. [회귀](../../../../crates/quanta-index-searchd-runtime/tests/native_overlay_uds/repository_identity.rs#L620) · [실행 로그](/Users/songmin/.codex/artifacts/quanta-i03-unicode-restart.mxB9xiMa/native-overlay-uds.log)

```sh
SDKROOT=/Library/Developer/CommandLineTools/SDKs/MacOSX15.5.sdk \
RUSTFLAGS='-C link-arg=-fuse-ld=lld' CARGO_PROFILE_TEST_DEBUG=0 CARGO_BUILD_JOBS=3 \
QUANTA_INDEX_TARGET_GC=0 QUANTA_INDEX_RESOURCE_WAIT_SECONDS=3600 \
QUANTA_INDEX_RESOURCE_TIMEOUT_SECONDS=10800 \
./scripts/cargow --lane test-workspace-lane nextest run --locked --offline \
  -p quanta-index-searchd-runtime --test native_overlay_uds --no-default-features \
  --no-tests fail -E 'test(=repository_identity::unicode_overlay_restart_requires_resubmission_and_keeps_repository_masks)' \
  --test-threads 1
```

### 12월 4일 · 저장 CAS 격리 재검증

Q 후보 `08b1a1c26538`에서 `native_overlay_uds` 전체 **14/14**, retirement `Resume` **3/3**으로 총 **17/17 `VERIFIED` · exit 0**이었다. 선택 밖 Runtime 본문 619건은 실행하지 않았다. 로컬 `main` 합류는 저장 회귀 `1ae0ee5fb0f8`, Resume `376c1d43c950`이며 두 테스트 파일은 후보와 바이트가 같다. 두 repo가 같은 `src/shared.rs`의 revision 1을 올린 뒤 A만 실제 UDS에서 저장했다. 응답의 owner·repo·path·Source를 대조하고, A의 게시본과 B의 미저장 원문 및 revision이 각각 유지되는 것을 확인했다. [신규 UDS 회귀](../../../../crates/quanta-index-searchd-runtime/tests/native_overlay_uds/repository_identity.rs#L831) · [Nextest `0c636af0-c307-469f-adb4-a3da218df526`](/Users/songmin/.codex/artifacts/quanta-overlay-resume-final.ivYtEclw/nextest.log)

```sh
SDKROOT=/Library/Developer/CommandLineTools/SDKs/MacOSX15.5.sdk \
RUSTFLAGS='-C link-arg=-fuse-ld=lld' CARGO_PROFILE_TEST_DEBUG=0 CARGO_BUILD_JOBS=3 \
QUANTA_INDEX_TARGET_GC=0 QUANTA_INDEX_RESOURCE_WAIT_SECONDS=2400 \
QUANTA_INDEX_RESOURCE_TIMEOUT_SECONDS=10800 \
./scripts/cargow --lane test-workspace-lane nextest run --locked --offline \
  -p quanta-index-searchd-runtime --lib --test native_overlay_uds \
  --no-default-features --no-tests fail --no-fail-fast --status-level pass --test-threads 1 \
  -E 'binary(=native_overlay_uds) | test(/::(pending_resume_rechecks_terminal_after_custody_error|retirement_precheck_returns_unknown_for_an_unadmitted_resume|retired_source_terminal_replays_after_request_retirement_and_checks_published_profile)$/)'
```

## 의존·인계

오버레이 fixture는 바로 준비한다. [Q02](Q02-query-scope.md)·[S01](S01-corpus-reconciliation.md)의 repo 신원 규칙을 받는다. `text_reader.rs`의 오버레이 블록을 소유하고, 공용 필터·wire·SDK 변경은 [V03](V03-signed-release.md)와 합류 순서를 맞춘다.
