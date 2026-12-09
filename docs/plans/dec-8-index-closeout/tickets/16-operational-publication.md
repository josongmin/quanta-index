# 16 · 운영 Catalog의 실제 게시 관측

현재 SDK와 Watch는 완성된 Catalog를 읽은 뒤에야 Source CAS에 입장한다. 운영 Catalog의 원 적용 시각과 Product materialization은 그 입장 이후에 생긴다. 제품 경로는 한 `Prepared`에서 Source와 Q의 원본을 각각 보존하고, 기존 운영 승인을 받은 뒤 공개해야 한다.

<a id="dec09-owner-recheck"></a>
<a id="dec09-single-owner-handoff"></a>
<a id="dec10-prepared-observation-candidates"></a>

## 남은 코드와 담당

| 담당 채팅 | 제품 코드에서 남은 연결 |
| --- | --- |
| **05 · 구현 Source 권위 레인 S01** | 실제 worktree·HEAD·index·config·ignore의 완전한 스냅숏을 발급하고, 발급자 권위와 보유 수명을 같은 attempt의 SourceCut에 결속한다. Btrfs 후보는 정적 인수를 받았다. 운영 Linux namespace·발급 UID·전체 Git mount 입력은 아직 공급되지 않았다. [05 제품 권위](05-source-authority.md) · [Btrfs 정적 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-05-s-product-snapshot-backend-intake-v2.json) |
| **16 · 구현 운영 Catalog 관측 레인** | SDK·Watch의 입장을 원 `Prepared` 예약과 보호 lease로 바꾼다. `source_io::commit_source_authority_v1`에서 원 intent·예약·attempt·변경 행을 같은 CAS에 결속하고, 최초 적용 시각과 변경·삭제 행을 기존 승인용 보호 원본으로 내보낸다. Q에서는 실제 비공개 Structural/Chunk 후보와 네 행 계열을 같은 claim으로 저장한 뒤 기존 운영 승인에 두 원본을 전달한다. 22에 필요한 `Prepared` 내구 재개방은 Q 관측 결과가 생기기 전에 가능해야 한다. [S SDK 실제 호출](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/retrieval/port_impls/index_projection_writer/source_only_dirty_publication_v7.rs#L1074) · [S Watch 실제 호출](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/sdk/search_builder/index_owner_env_authority/source_only_watch_catalog_v7.rs#L830) · [S CAS 실제 호출](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/coordination/atomic_change_coordinator/coordinator/apply_changes/source_io.rs#L107) |
| **22 · Pack 조건부 절체 레인 / D01** | 제품 searchd 런처가 (16의 보호 재개방과 05의 실제 lease를 가진) provider를 `KernelServices::with_source_precommit_port`에 설치한다. `projection_advance → seal_corpus`가 만든 실제 Structural/Chunk 객체의 attempt custody를 Q 관측에 넘긴다. Q main `53395dd4b`에 주입된 Prepared 권위 검증과 선택된 Native root의 재시작 거절 경계가 합류했다. 선택 런처가 명시 FD를 전달하면 바이너리의 `run_command_inner`가 실제 포트를 설치한다. 05의 물리 lease와 16의 내구 Prepared를 그 FD에 공급할 운영 응답자가 남았다. [선택 런처](../../../../tools/deployment/launcher.py) · [제품 시작](../../../../crates/quanta-index-searchd-runtime/src/native_product.rs) · [Q 포트](../../../../crates/quanta-index-kernel/src/update.rs#L241) · [Q 실제 Chunk seal](../../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport/dsl/publication.rs#L256) · [22 후보](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-22-q-native-precommit-admission-v1.json) |
| **13 · 완료 13 C1 게시·재생 레인** | 기존 Stage·claim·terminal 경계에서 같은 예약의 검증된 운영 승인을 대조하고 공개를 한 번 진행한다. 재시작, stale attempt, ACK 유실에서도 원 관측을 재사용한다. 05·16·22 패치의 보호 조립은 진행됐으며 제품 공급은 조립과 별개다. [13 코드 경계](13-c1-publication-replay.md) · [13 조립 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-13-prepared-owner-source-composition-v1/intake.json) |
| **DEC8 중앙 검증 준비 및 조정 · 04·31** | 실제 호출이 들어간 동일 후보에서 기존 W2를 판정한다. W3는 04·31의 승인 P07 설치 코호트에 의존한다. [W2 제품 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-16-prepared-publication-interface-v1.json) · [W3 공급](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json) |

## 코드와 검증

- **S main**은 설치 scope `6265aa581bd`, 최초 관측 보존 `1ae91411c90`, 승인 역할 검증 `c64e4d72dfc`, 내구 Source 재개방 `6e8e90ca0b3`를 포함한다. **Q main**은 게시 전 lease 포트 `44c53103b`와 stale attempt 거절 `2f9511f75`를 포함한다. 최초 관측의 기존 GREEN은 112/112였다. [최초 관측 영수증](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-16-first-observation-owner-v2-wheel-v4.json)
- **16 격리 후보**는 S apply witness `3edf581d350`, Q 비공개 최초 관측 `b4ada2f5e`, Product claim `eccb121d86f`와 승인 브리지 `4dbf952974f`다. 기존 C1 V4 encoder와 decoder는 그대로 유지된다. S witness는 같은 CAS inode의 xattr에 의존하므로 바이트만 복사한 복구본에서는 보호 원본을 다시 발급할 수 없다. [후보와 호출 계약](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-16-prepared-observation-owner-candidates-v1/owner-handoff.json)
- **Q 후속 후보** `c0cfb4418`은 비공개 행의 Serde derive를 수동 코드로 교체했다. 같은 필드 형식을 유지하고 누락·외래·중복 필드를 거절한다. 대상 Rustfmt·derive 검사와 13 보호 tree에서 패치 적용을 확인했다. 초기화 시 테이블을 추가하는 문제는 13의 기존 격리 후보에서 처리 중이다. [후속 소유 패치와 정적 판정 범위](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC10-16-q-observation-codec-owner-supply-v1.json)
- 후보의 중앙 결과는 `READY_STATIC`, selected/executed/passed **0/0/0**, 정적 exit **0**이다. 제품 W2는 `BLOCKED`다. 한쪽 원본·승인이 없거나 예약/attempt가 다를 때 공개 0회, 같은 예약을 새 PID에서 재개하면 최초 시각·sequence·관측 바이트가 같고 추가 Source CAS·Q 공개 0회인지를 기존 W2에서 검증한다. [16 중앙 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-16-prepared-observation-owner-candidates-v1.json)
