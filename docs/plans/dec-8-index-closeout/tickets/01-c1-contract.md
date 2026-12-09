# 01 · committed C1 단일 계약

**W0 · P0.** Q J05/INC-01과 S E04-03의 공용 생산자·소비자 계약이다. [11 Store](11-c1-store.md), [12 SDK·QE](12-c1-sdk-qe.md), [13 게시·재생](13-c1-publication-replay.md)이 이 계약의 같은 버전과 실패 의미를 사용한다. [21 설치 수락](21-warm-delta-acceptance.md)은 세 결과를 합친다.

## 12월 9일 · 보호 SDK·Watch 발급 입력 합류

S 로컬 main `1c5f3888a56`에서 정상 SDK 디스크 변경과 Facts·Watch의 공통 요청에 원 Store attempt의 operation·request·attempt, E02에서 읽은 정확한 이전 Current와 Stage의 정규화 편집 digest를 결속했다. `0f63fe65fb2`가 11의 잠금 대여 및 회귀를 인수해 첫 Source manifest 주소 계산을 이전 Workspace HEAD와 원 예약을 보유한 콜백 안으로 옮겼다. 런타임의 재구체화에도 같은 요청 입력을 사용한다. 11의 이 경계는 최신 main exact 하나로 검증한다. [11 합류 exact 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-11-preaddress-landed-owner-exact-v3.json)

S main `2521c7a1f85`는 E02 판독 7곳에서 실제 intent로 Current를 복원한다. 이전에는 flat 축으로 Current를 다시 조립해 intent v13의 C1 신원을 잃었다. 주간 감사에서 합류한 `8d7369930aa`는 전진 C1의 동일 content root 거절을 공통 Core 헤더로 옮겨 ordinary·checkpoint·paid 재개방에 적용했다. [E02 main 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-01-e02-typed-current-readers-landing-v1.json) · [Core 정적 영수증](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-01-c1-v3-content-root-main-batch-intake-v1.json)

S main은 Source v3를 발급한다. 격리 후계 `c51db315337`는 보호 Store에서 같은 Current의 이전 intent 주소를 받아 Source v4에 결속한다. Watch cold는 기존 exact selector로 그 intent를 고르고 이전 Current 체크섬을 확인한다. Product recipe는 이전 Current v4 전체 wire를 보존하고 변조·잘림·구형 치환을 거절한다. [S 후계 전처리](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-01-source-v4-exact-predecessor-intent-preflight-v4.json)

첫 FULL은 Store manifest와 HEAD가 Source Genesis보다 먼저 확정된다. Source Genesis에는 C1 축이 없으므로 같은 cut에서 검증한 Store 주소·repo·snapshot·world·roots를 이어야 한다. 기존 Genesis는 주소를 재발급하면 Current 및 initial intent와 불일치하므로 기존 주소로 복구한다. 중앙은 실제 FULL predecessor와 같은 cut의 완료 증거를 공급할 때까지 보류했다. [FULL 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-01-full-predecessor-e02-store-authority-supply-v1.json)

Q 로컬 main `74b39cfca6a`의 ACK8 Source 서브레코드는 Semantica CAS 예약의 operation·request·attempt를 Q operation/request와 Q 물리 root·전환에서 분리한다. 서명 ACK8의 writer attempt와 FD7/SQL 생산·판독은 13이 연결한다. [Q main 인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-01-q-ack8-source-identity-main-batch-intake-v2.json)

## 12월 9일 · 현행 코드와 담당

아래 표는 로컬 main에서 확인한 코드와 현재 인계 범위를 기록한다. Q raw SDK에는 공유 작업본이 별도로 있다. 과거 동결은 해당 영수증에 귀속한다. [SDK·Watch 발급 정적 영수증](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-01-held-store-source-issuer-main-batch-intake-v1.json)

| 담당 | main에서 확인한 코드 | 다음 소유 변경 또는 대기 입력 |
| --- | --- | --- |
| **01 계약** | `1c5f3888a56`와 `0f63fe65fb2`에서 SDK·Watch가 Store 원 예약 및 Workspace HEAD를 보유하고, 정확한 이전 Current와 정규화 edits를 Source 주소 입력으로 사용한다. `2521c7a1f85`에서 E02가 intent 기반으로 Current를 복원한다. | 일반 v3 발급은 main에 있다. 첫 FULL Store 권위와 E02 Current의 결속, 13의 cold/retained 및 signed Q 생산·판독을 같은 v4 후보에서 닫는다. [S v4 후보](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-01-source-v4-exact-predecessor-intent-preflight-v4.json) · [Q ACK8 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-01-q-c1-ack-source-cas-domain-preflight-v2.json) |
| **11 Store** | `b3271976038`에 보호 Store v11, Source CAS/Workspace HEAD 검증과 현재 committed HEAD의 selected member 포트가 들어 있다. Java Facts 추론 오류는 이후 `d6767d758b8`에서 수리됐다. | 01 발급에 동일한 보유 예약을 제공한다. 실제 세 UID와 동일 Source pointer·Workspace HEAD·Owner lineage 및 독립 postimage를 쓰는 보호 FD fixture는 중앙 공급 대기다. 게시된 이전 coverage의 reader·재시도 수명 기반 회수도 11 소유다. [11 Store](11-c1-store.md) · [FD 입력 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-11-unsigned-w2-protected-reader-supply-v2.json) |
| **12 SDK·QE** | `4d525be337b`에 선택 revision·삭제 부재 검사, QE/V9 유지 조건과 cold readback이 들어 있다. 실제 SDK·Watch의 완료 DELTA 경로는 보호 Store reader를 호출한다. | 일반 SDK·Watch의 선행 예약 경계는 main에서 01이 인수했다. IDE preapplied의 동일 operation witness, Current가 바뀐 warm predecessor의 선택 증명, 임의 과거 ACK의 보호 historical HEAD 대여는 12·11에 남는다. [SDK 제품 호출](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/mutation_api/native_source_delta_commitment_v2/protected_committed_rows_v2.rs#L181) · [12 작업](12-c1-sdk-qe.md#dec09-sdk-qe-static-intake) · [IDE 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-12-preapplied-c1-authority-supply-v1.json) |
| **13 게시·재생 및 Q SDK** | `20ad7eddace`와 `dc1bb814fd9`에 원 intent·closeout 및 Stage·Pending·Published 재생 가드가 들어 있다. `6b69bd91183`에서 Initial FULL은 첫 Submit만 수행하고 이후 settlement를 판독한다. 현행 S terminal은 V1 flat 값과 Q의 `physical_target_source_digest`를 비교한다. Q main의 raw Stage에는 ACK 검증과 원 operation을 보존하는 불확실성 처리가 있다. 현재 공유 작업본의 generic 요청에서는 이 두 검사가 빠졌다. | 01 공용 포맷을 E02 cold·retained 판독과 같은 cut에 연결하고, Q 서명 FD7/ACK8의 실제 생산자와 검증기를 함께 바꾼다. ACK8 Source subrecord의 S CAS 축은 01 후계 preflight에 동결했다. [계약 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-01-q-c1-ack-source-cas-domain-preflight-v2.json) Q SDK 오너는 raw Stage ACK 및 `Unknown(operation)` 동작을 공유 hunk 합류 전에 보존한다. 운영 Catalog의 같은 예약 내 비공개 Q root·최초 sequence와 S 실제 적용 증거는 별도 05·D01·16 공급이다. [S terminal 판독](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/coordination/incremental_publication_runtime_v1/source_terminal_authentication_v1.rs#L240) · [13과 Q SDK 인계](13-c1-publication-replay.md) · [Q ACK8 후보](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-01-q-ack-binding.patch) · [운영 공급 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-16-prepared-publication-interface-v1.json) |
| **21 중앙 통합 검증** | W2는 같은 S/Q/G에서 생산·소비·재생을 연결한 후보와 보호 Linux fixture가 없어 실행 본문 0이다. W3 승인 설치도 본문 0이다. | 코드 결선 뒤 중앙에서 W2 한 후보로 판정한다. W3는 04의 승인 CURRENT 또는 승인 후계, 활성 lease와 같은 signed Q/SQL 입력을 받는다. [21 통합 수락](21-warm-delta-acceptance.md) · [중앙 상태](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC8-21-status.json) |

11의 Store 대여는 01이 main에서 인수했다. 12는 IDE preapplied와 QE 소비자 경계를, 13은 기존 Initial FULL settlement와 v4 이후 signed Q 경계를 맡는다. 두 후계 요청은 정적 전처리이며 제품 본문은 중앙 일괄 검증에서 판정한다.

**검증 인수.** 원 동결의 Wire는 1/1·exit 0이다. 같은 요청의 Core libtest는 `make_query_key`에서 컴파일이 중단돼 본문 0·exit 101이다. 현재 main의 Core는 그 libtest 대신 독립 no-default 통합 target으로 판정한다. 01의 기존 개별 실행 6건은 일괄 검증까지 보류했고 현재 main의 새 본문 영수증은 없다. [원 결과](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-01-owner-exacts-v1.json) · [일괄 검증 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC9-01-retire-worktrees-for-main-batch-v1.json)

## 목표 계약과 이행 순서

1. 기존 `SourceCommitmentTransitionBindingV2`는 repo, base manifest, base·target snapshot/world/roots의 전환 digest를 발급한다. 전환 형식에서 상위 manifest·intent가 그 digest와 정확한 predecessor Current/Store, 정규화 edits와 operation·request·attempt를 결속해야 한다. V1 flat digest, C1 신원, Q 물리 CAS 신원을 별도 domain으로 인코딩하고 구형·신형 판독기가 서로의 값을 대체하지 못하게 한다. 같은 roots에 다른 manifest·권위·편집 정책을 결합한 입력도 거절한다. [현행 binding](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-contract-semantic-dependency-shared/src/source_commitment_binding_v2.rs#L21)
2. `C1 stage → Source manifest 주소 확정 → Workspace manifest 주소 확정 → intent 내구화 → Source CAS → participant HEAD/closeout → committed pin` 순서를 사용한다. 전환 binding과 Source manifest의 해시 입력에는 아직 발급되지 않은 target/Workspace manifest 주소를 넣지 않는다. 각 공개 소비자는 참여자별 완료를 같은 cut에서 검증한다. `RecordOnly`는 Source/snapshot 불변, `EquivalentSnapshot`은 독립 멤버·내용·revision 동등성 증명을 요구한다. C1 검증의 동등성 기준은 같은 postimage를 새로 만든 FULL이다. 정규화 정책과 버전을 계약에 고정해 같은 논리 편집의 정렬·삭제·rename 의미가 프로세스마다 달라지지 않게 한다. [독립 재계산의 정확성 기준](https://www.cambridge.org/core/journals/journal-of-functional-programming/article/build-systems-a-la-carte-theory-and-practice/097CE52C750E69BD16B78C318754C7A4)
3. Source manifest·intent·Current pointer·Analysis/Product·Workspace·Q terminal ACK·SDK rollback·Watch cold가 같은 committed 신원을 읽도록 각 owner 인터페이스를 함께 변경한다. 구형 durable record는 기존 read/recovery 경계에서만 해석하고 새 writer는 C1만 기록한다. 확인 가능한 C1 base가 없는 기존 저장소는 명시적 FULL로 승격한다.

**범위 밖.** Q `UpdateRequest`/`SourceCut`와 공개 `apply_changes`/`rollback`의 서명·JSON은 증거 없이 바꾸지 않는다. 추가 writer, 별도 저널, V1/C1 이중 내부 IR을 만들지 않는다.

**충돌 및 인계.** S `source_commitment_v2.rs`, Runtime `original_successor_v11.rs`, E02 Source/Workspace manifest와 SDK 발급 경로는 한 계약 owner가 interface와 호출자를 함께 합친다. 공유 main의 다른 소유 hunk와 diff를 먼저 대조한다. 11/12/13은 이 타입을 복제하거나 독자 버전을 만들지 않는다.

## 종료 판정

- **W0 인계.** 타입·해시 입력 순서, phase 별 durable authority, 허용 reader/writer 조합, 실패 및 migration 정책을 `11/12/13` 오너가 리뷰한다. 기존 Wire·Runtime C1 exact의 소유 증거는 구현 후 `21`이 좁은 범위에서 합친다. 과거 Store 8/8, SDK 5/5·disk 1/1, Wire·Facts 각 1/1은 각 동결에 귀속한다.
- 같은 base의 변경·삭제·rename·no-op, 다른 repo/Current/storage root/manifest, competing HEAD와 재시작을 대조한다. 입장 전 거절의 새 durable 효과는 0이다. pointer 공개 뒤에는 `13`의 같은 operation 복구가 권위다.
- 통합 비용·독립 FULL parity와 signed 새 PID는 21이 판정한다. 여기서는 계약과 비서명 owner 본문까지만 `VERIFIED`할 수 있다.

근거 [S E04](</Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/04-warm-delta.md>), [S 중앙 검증](</Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md>), [Q INC-01 이관](../EVIDENCE.md#q-inc01), [S Wire](</Users/songmin/Documents/code-new/semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-source-authority-wire/src/source_commitment_v2.rs>), [S Runtime](</Users/songmin/Documents/code-new/semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/orchestration/generation_source_closure/closure/original_successor_v11.rs>).
