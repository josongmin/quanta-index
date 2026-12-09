# 01 · committed C1 단일 계약

**W0 · P0.** Q J05/INC-01과 S E04-03의 공용 생산자·소비자 계약이다. [11 Store](11-c1-store.md), [12 SDK·QE](12-c1-sdk-qe.md), [13 게시·재생](13-c1-publication-replay.md)이 이 계약의 같은 버전과 실패 의미를 사용한다. [21 설치 수락](21-warm-delta-acceptance.md)은 세 결과를 합친다.

## 현재 근거와 소유 경계

- S Wire `SourceGenerationKeyV2`, `SourceGenerationIndexKeyV2`, `SourceGenerationSealV2`, `SourceCommitmentTransitionBindingV2`와 Runtime `stage_original_v2`의 C1 path-copy는 있다. Runtime의 V1 전체 pin·flat digest, Store V5 호환 index 전수, C1 미준비 시 전체 revision 투영은 제품 warm 경로에 남아 있다.
- S Runtime/Core/E02가 C1 발급·Source/Current·Workspace 신원을 소유한다. S Store 05는 물리 커밋을, SDK/Facts·Watch는 소비를 소유한다. Q SourceStage의 물리 신원과 S의 Source 신원은 별도 축이다. 현 S terminal 인증기는 `physical_target_source_digest`를 V1 flat digest에 대조하므로 `13`이 versioned ACK evidence의 실제 생산자와 검증기를 함께 바꾼다. [현행 비교](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/coordination/incremental_publication_runtime_v1/source_terminal_authentication_v1.rs#L240)

## 결정과 변경

1. 기존 `SourceCommitmentTransitionBindingV2`는 repo, base manifest, base·target snapshot/world/roots의 전환 digest를 발급한다. 상위 manifest·intent가 그 digest와 정확한 predecessor Current/Store, 정규화 edits와 operation/attempt를 결속한다. V1 flat digest, C1 신원, Q 물리 CAS 신원을 별도 domain으로 인코딩하고 구형·신형 판독기가 서로의 값을 대체하지 못하게 한다. 같은 roots에 다른 manifest·권위·편집 정책을 결합한 입력도 거절한다. [현행 binding](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-contract-semantic-dependency-shared/src/source_commitment_binding_v2.rs#L21)
2. `C1 stage → Source manifest 주소 확정 → Workspace manifest 주소 확정 → intent 내구화 → Source CAS → participant HEAD/closeout → committed pin` 순서를 사용한다. 전환 binding과 Source manifest의 해시 입력에는 아직 발급되지 않은 target/Workspace manifest 주소를 넣지 않는다. 각 공개 소비자는 참여자별 완료를 같은 cut에서 검증한다. `RecordOnly`는 Source/snapshot 불변, `EquivalentSnapshot`은 독립 멤버·내용·revision 동등성 증명을 요구한다. C1 검증의 동등성 기준은 같은 postimage를 새로 만든 FULL이다. 정규화 정책과 버전을 계약에 고정해 같은 논리 편집의 정렬·삭제·rename 의미가 프로세스마다 달라지지 않게 한다. [독립 재계산의 정확성 기준](https://www.cambridge.org/core/journals/journal-of-functional-programming/article/build-systems-a-la-carte-theory-and-practice/097CE52C750E69BD16B78C318754C7A4)
3. Source manifest·intent·Current pointer·Analysis/Product·Workspace·Q terminal ACK·SDK rollback·Watch cold가 같은 committed 신원을 읽도록 각 owner 인터페이스를 함께 변경한다. 구형 durable record는 기존 read/recovery 경계에서만 해석하고 새 writer는 C1만 기록한다. 확인 가능한 C1 base가 없는 기존 저장소는 명시적 FULL로 승격한다.

**범위 밖.** Q `UpdateRequest`/`SourceCut`와 공개 `apply_changes`/`rollback`의 서명·JSON은 증거 없이 바꾸지 않는다. 추가 writer, 별도 저널, V1/C1 이중 내부 IR을 만들지 않는다.

**충돌 및 인계.** S `source_commitment_v2.rs`, Runtime `original_successor_v11.rs`, E02 Source/Workspace manifest와 SDK 발급 경로는 한 계약 owner가 interface와 호출자를 함께 합친다. 공유 main의 다른 소유 hunk와 diff를 먼저 대조한다. 11/12/13은 이 타입을 복제하거나 독자 버전을 만들지 않는다.

## 종료 판정

- **W0 인계.** 타입·해시 입력 순서, phase 별 durable authority, 허용 reader/writer 조합, 실패 및 migration 정책을 `11/12/13` 오너가 리뷰한다. 기존 Wire·Runtime C1 exact의 소유 증거는 구현 후 `21`이 좁은 범위에서 합친다. 과거 Store 8/8, SDK 5/5·disk 1/1, Wire·Facts 각 1/1은 각 동결에 귀속한다.
- 같은 base의 변경·삭제·rename·no-op, 다른 repo/Current/storage root/manifest, competing HEAD와 재시작을 대조한다. 입장 전 거절의 새 durable 효과는 0이다. pointer 공개 뒤에는 `13`의 같은 operation 복구가 권위다.
- 통합 비용·독립 FULL parity와 signed 새 PID는 21이 판정한다. 여기서는 계약과 비서명 owner 본문까지만 `VERIFIED`할 수 있다.

근거 [S E04](</Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/04-warm-delta.md>), [S 중앙 검증](</Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md>), [Q INC-01 이관](../EVIDENCE.md#q-inc01), [S Wire](</Users/songmin/Documents/code-new/semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-source-authority-wire/src/source_commitment_v2.rs>), [S Runtime](</Users/songmin/Documents/code-new/semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/orchestration/generation_source_closure/closure/original_successor_v11.rs>).
