# 11 · 보호 Store와 committed C1 reader

**W1 · P0.** [01 C1 계약](01-c1-contract.md)의 타입·순서 확정 뒤 S Store 05/E04-01·02가 구현한다. [21 Warm 수락](21-warm-delta-acceptance.md)이 제품 비용과 새 PID를 판정한다.

## 소유 파일과 현황

S `quanta-sdk-session-backend-owner`의 `source_tree_manifest_v4.rs`, `original_full_source_input_v3/source_tree_warm_write_v2.rs`, `exact_source_revision_authority_v2`, `source_cas_attempt_v1` 및 Wire cold reader가 소유 경계다. 보호 Linux Owner hold·변경 본문 FD 판독과 기존 Store exact 8/8은 확인됐으나 committed C1만으로 warm participant를 완주하고 무관 본문·index 전수를 0으로 만든 제품 증거는 없다. V1 pin·V5 호환 index·HEAD 재발급과 Store 수명 보증이 남는다.

## 변경

1. Reader는 정확한 committed HEAD/manifest, 물리 CAS 주소, C1 roots와 Owner coverage pin을 함께 인증한다. 보호 publisher UID, SDK permit, Workspace process lease와 같은 예약을 stage에서 Source CAS·HEAD까지 유지한다. 변경 CAS는 인증된 FD에서 한 번 읽고 유지 본문은 인증한 이전 주소를 대여한다.
2. 기존 path-copy·선택 member reader를 재사용한다. stage에서 인증한 edit roster와 member identity를 CAS/HEAD에서 같은 reservation으로 전달한다. 호환 index 전체 decode, 유지 member scan, 동일 세션 전체 identity/HEAD 재발급을 warm 경로에서 제거한다. V1/legacy read는 명시적인 구형 재개방 경계에 한정한다.
3. 부모 pin 전 조상 순회와 본문 읽기를 별도로 계측한다. 변경 수·트리 크기를 고정하고 누적 DELTA 깊이만 늘려 설정된 깊이 상한에서 admission이 유계인지 확인한다. 기존 Store owner가 증분 보유 증명 또는 checkpoint의 최대 깊이·생성 비용·공간 debt를 실행 전에 고정한다. checkpoint와 오래 열린 reader·GC·재시작을 겹쳐 삭제·rename과 `RecordOnly`의 보유권을 검증한다.

**범위 밖.** 새로운 CAS store, second HEAD, 보호 없는 일반 backing의 무검증 fast path, 무조건 FULL fallback은 만들지 않는다. 설치 fixture가 없는 상태에서 signed 비용 통과를 선언하지 않는다.

**충돌 및 인계.** `source_tree_manifest_v4.rs`와 Source stage/HEAD 호출은 01 및 13과 겹친다. Store owner가 participant·reader·manifest hunk를 직렬 합치고, 12에는 verified changed/retained revision handle만 제공한다. Q Catalog/SourceStage 소유 파일은 Store 티켓에서 수정하지 않는다.

## 검증과 실패

- 기존 `reopened_source_binding_requires_exact_repository_base_and_target_c1_axes_v4`, `v5_changed_recovery_selects_predecessor_without_legacy_indexes`, Store HEAD·directory 8 exact와 V4-off bootstrap을 동일 영향을 받는 후보에서 실행한다. 원 selector·feature의 selected=executed=passed, exit 0을 요구한다.
- 다른 UID의 동일 길이 변조, inode/path 교체, 삭제·재생성, 권한 상실, GC, competing HEAD, ENOSPC, cancellation을 보호 Linux backing에서 판정한다. CAS 전 거절은 전진 0이다. CAS 성공 후 HEAD 실패는 기존 HEAD와 전진한 Source pointer를 각각 관측하고 원 intent의 이전/신규 객체 보유를 유지해 [13](13-c1-publication-replay.md)의 새 PID closeout으로 회복한다. 추가 Source CAS는 0이다.
- FULL→연속 Warm SET/DELETE→새 PID의 Store stage+HEAD에서 무관 FD·본문 0, 변경 본문 완료 읽기는 각 실제 변경 body당 1, tombstone-only의 새 본문 읽기 0, legacy decode·retained scan·verified reopen 전수 0을 각각 계수한다. 보호 fixture와 승인 S/Q/SQL가 필요한 설치 본문은 [21](21-warm-delta-acceptance.md)의 입력별 상태를 사용한다.

근거 [S E04 Store](</Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/04-warm-delta.md>), [Store 05](</Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/nov-28-bugbash-structural-closeout/tickets/05-store-physical-custody.md>), [Q INC-01 이관](../EVIDENCE.md#q-inc01), [S 중앙 검증](</Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md>).
