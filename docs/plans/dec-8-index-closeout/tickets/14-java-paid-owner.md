# 14 · Java preissue와 Native lowering의 단일 paid owner

**W1 · P0.** [02 Bank](02-java-bank.md)의 두 기본 8 MiB exact가 통과한 뒤 진행한다. Bank 초기 Product 수리와 별도 Rust API 변경이다. S QRA/PTA·SDK Native lowering owner가 맡는다.

## 근거와 소유 파일

별도 v119 Native bind에서 `ForeignFunctionEvidence`가 확인됐다. SDK는 공유 main `b15cd9ed0d6`에서 DFG preissue가 보유한 memory group을 Native lowering에도 전달한다. 이는 Bank map의 최초 `MissingContext` 원인이나 paid owner API가 안전하게 봉인됐다는 증거가 아니다. 현행 QRA `ProductionLiveNativeLoweringInputsV3`는 `retained_group_v3`와 `preissued_java_file_evidence_v5`를 독립 필드로 받고, PTA `OriginalJavaFileEvidenceBirthV3`의 issued-parts 조립 및 mutable 접근이 권위를 느슨하게 한다.

## 변경

1. QRA 입력의 독립 `group + bare evidence`를 `Preissued(paid_owner) | Fresh(group)` 합타입으로 바꾼다. Native에는 paid owner를 통째로 대여하고 내부에서 group·grant·Current·operation·Parser backing과 evidence를 대조한다. Fresh만 신규 group을 취득한다.
2. PTA가 validated issuance 경로에서만 paid owner를 완성하게 한다. `from_issued_parts_v6`, 외부 `DerefMut` 또는 동등한 공개 조립 우회를 닫는다. 알려진 SDK 제품/fixture caller를 컴파일 한 경계로 이행하고 내부 오류 은행은 보존한다.
3. 실패나 취소 때 evidence·partial state를 보유한 채 typed 거절하고 payload가 funding보다 먼저 drop되도록 한다. 다른 Current·operation·Parser backing과 group 혼합은 Native bind 전에 거절한다.

**범위 밖.** C1 persisted format, Q wire, Source manifest, Bank 최초 Java pair를 이 티켓에서 변경하지 않는다. preissue를 없애거나 eager rebuild로 대체하지 않는다.

**충돌 및 인계.** QRA `production_live_native_lowering_generation_parts_v1.rs`, PTA `production_live_native_workspace_generation_v1/original_java_evidence_v1.rs`, SDK `production_live_native_lowering_generation_parts_authority_v1/java_generation_capture_v235.rs`가 한 API 컷이다. 현재 S main의 Java field-chain·DFG dirty 작업과 소유 hunk를 대조하고 QRA/PTA/SDK caller를 직렬로 합친다. Bank owner가 최초 Product 경로를 안정화한 후 API 컷을 시작한다.

## 종료 판정

- 기존 v119 Native bind와 영향 feature의 QRA/PTA/SDK owner exact를 새 API 후보에서 실행한다. 정상 preissue와 Fresh, foreign Current·operation·Parser/group·grant, 중복 소비·취소를 검증한다. 실패 뒤 evidence/funding 보존과 payload→funding 해제 순서를 실제 반환과 비용 단언으로 확인한다. selected=executed=passed와 exit 0을 명시한다.
- 02의 map/header 두 본문을 같은 API 후보에서 다시 실행해 8 MiB 2/2·exit 0, alias/부분 상태/정확 환급을 유지한다. 컴파일 성공만으로 v119 의미나 Bank 결과를 수락하지 않는다.

근거 [S Bank와 그룹 진단](</Users/songmin/Documents/code-new/semantica-codegraph-v2/docs/plans/dec-4-misc/epics/VALIDATION.md>), [QRA 입력](</Users/songmin/Documents/code-new/semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime-analysis/src/queries/intraprocedural/production_live_native_lowering_generation_parts_v1.rs>), [PTA evidence](</Users/songmin/Documents/code-new/semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-adapters-pta/src/production_live_native_workspace_generation_v1/original_java_evidence_v1.rs>), [SDK 그룹 전달](</Users/songmin/Documents/code-new/semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-sdk-runtime-executor/src/client/production_live_native_lowering_generation_parts_authority_v1/java_generation_capture_v235.rs>).
