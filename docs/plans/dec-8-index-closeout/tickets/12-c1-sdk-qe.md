# 12 · SDK·Facts·QE의 C1 소비

**W1 · P0.** [01 C1 계약](01-c1-contract.md)에 의존한다. S E04-03/04와 Q ItemIndex 02의 기존 owner가 같은 committed Source cut을 소비한다. [11 Store](11-c1-store.md)의 verified reader와 [13 게시·재생](13-c1-publication-replay.md)의 terminal을 [21 Warm 수락](21-warm-delta-acceptance.md)에서 결합한다.

## 소유 경계

S Runtime `original_successor_v11.rs`, SDK `original_source_successor_v11.rs`, `facts_public_source_preparation_v11`, `committed_disk_post_image_tests`, QE `retained_item_index_v9`, `native_memo_capsule_v4`와 Watch/cold SDK caller가 대상이다. Q 기존 sparse ItemIndex/IFX150 원 티켓은 제품 oracle이다. 선택 revision·Warm Java 유지 집합·V9 변경 캡슐은 존재한다. 공개 warm/cold caller 전부의 동일 C1 소비와 비용은 아직 미검증이다.

## 변경

1. Facts·disk가 동일 Source reservation과 committed C1에서 변경 postimage의 FileText revision, 유지 member의 이전 revision, 삭제 부재를 발급한다. `C1` 없이 전체 revision을 투영하는 warm 경로는 typed 거절한다. 별도 V1 full pin·flat digest를 재계산하지 않는다.
2. QE는 인증된 C1과 현재 문법·Product 정책·완료 Chunk의 dependency identity가 일치할 때 유지 집합을 한 번 승인하고 부모 ItemIndex map을 공유한다. parser/정책·resolver·입력 schema 등 결과에 영향을 주는 축이 바뀌면 기존 무효화 경로로 보내고 인증되지 않은 memo는 거절한다. 유지 파일 MemoTable lookup/insert 예약, seed context 재생성과 전체 Evidence 행 생성을 source-only warm 경로에서 제거한다. V9 sparse upsert/delete/rename과 명시적 전체 Evidence 출력 비용은 따로 센다.
3. cold SDK·Watch는 base/target capsule, ACK, signed Output/Trace, Q view와 Store reader를 같은 operation으로 대조한다. Watch는 변경 물리 맵을 QMP 전 확인한다. 복구는 유지 origin과 변경 역할을 검증한 뒤 새 capsule/CAS를 만들지 않고 현재 memo·trace를 재구성한다.

**범위 밖.** 새 ItemIndex writer, memo cache, 재시도 journal을 만들지 않는다. 기존 Q sparse V9를 재구현하지 않는다. C1 contract와 Store manifest는 01/11이 소유한다.

**충돌 및 인계.** SDK Source 발급은 01의 Runtime hunk와, `native_memo_capsule_v4`는 ItemIndex owner와 겹친다. 각 owner가 함수 단위로 diff를 대조한 뒤 한 후보에 합친다. 13에는 original ACK/Source/Q peer/Host를 그대로 전달한다.

## 검증과 실패

- 동일 후보의 SDK module 5/5, Facts 1/1, disk 1/1, QE `retained_item_index_v9::tests`, Runtime `source_only_sparse_memo_v9::tests`와 C1 frontier 두 owner exact를 기존 QBC 레인에서 판정한다. 과거 SDK 5/5·disk 1/1·Wire/Facts 각 1/1은 현 합류 후보 통과가 아니다.
- 변경·삭제·rename 양 끝, no-op, foreign Current/base ACK/CAS, capsule·Output 부재/변조, 변경된 semantic dependency를 확인한다. 입장 전 거절은 partial Output/Trace·Q mutation 효과 0이다. ACKed 재입장은 새 capsule/role write 0이다. 미완료 재개는 [13](13-c1-publication-replay.md)의 phase 판정을 따른다.
- [21](21-warm-delta-acceptance.md)의 설치 IFX150은 유지 집합 승인 1, 새 seed·유지 파일 순회·memo lookup/insert 예약 0, 실제 변경 insert 예약 양수, SQL base header **read 1**, V9 capsule **write 1**, 변경 Output/Trace **write 각 1**을 독립 FULL과 비교한다. DELETE-only·no-op은 해당 oracle의 쓰기 분모를 사용한다.

근거 [S E04 QE/V9](</Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/04-warm-delta.md>), [S E04 검증](</Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md>), [Q ItemIndex 이관](../EVIDENCE.md#q-nov26-itemindex), [Q IFX150 이관](../EVIDENCE.md#q-nov26-ifx150).
