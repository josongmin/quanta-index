# 12월 8일 closeout 남은 작업

<a id="dec11-current-13-22"></a>

2026-12-11 KST · Prepared 승인 코드 대조 S `477a7a326c2`, Q `2a5c943de`. 중앙 빌드·테스트·벤치 실행은 보류 중이다. [실행 보류](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-03-user-hold-runtime-code-only-v1.json) · [검증 근거](EVIDENCE.md)

## 먼저 할 코드

<a id="prepared-contract"></a>
- **[S 10/T16](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/08-proof-tooling.md)·16·22 Prepared 계약** — Prepared 헤더를 내보내는 승인 Q 리비전을 정하고 S의 external pin과 root·nested lock을 같은 Q/G 후보로 묶는다. 현재 S pin `6779e016e`에는 이 계약이 없다. [계약 증거](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-05-product-authority-supply-v1/central-prepared-producer-hosted-contract-readback.json)

<a id="protected-search"></a>
- **06·17 보호 검색과 Matches** — 인증 Source 명부를 제품 read ticket에 붙여 SourceCut·선택 view·repo/revision을 결속한다. 보호 Matches가 후보 수집 전에 같은 ticket을 사용하도록 연결한다. 실제 명부를 사용하는 제품 수락은 05 공급 뒤 판정한다. [제품 호출 판독](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-06-text-owner-and-sdk-cursor-batch-v1/central-protected-source-manifest-matches-admission-readback.json)

## 설치 입력을 받아 연결할 코드

<a id="source-issuer"></a>
### 05·12 Source 발급과 SDK·Watch 연결

- 05는 승인된 Linux/Btrfs에서 동일 Original의 worktree·HEAD·유효 index·Git 설정·ignore를 읽는 제품 발급자를 연결한다. 12는 보호 Fresh·Watch와 보호 IDE 게시 진입이 그 명부 및 승인된 predecessor를 받도록 연결한다. 실제 스냅숏과 Git reader 공급이 먼저다. [설치 발급 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-product-authority-supply-v1.json)

<a id="prepared-publication"></a>
### 13·16·22 같은 Pending의 게시와 보유권

- 13은 Changed·Initial FULL의 Stage·signed claim·첫 Submit 및 Source CAS를 같은 Q Pending과 단일 사용 permit에 연결한다. 16은 Source ACK 전에 실제 대상 cut의 Structural·RuntimeMetadata를 Q에 등록해 op5로 제공하고, 같은 lease에서 원 Source reservation을 op8로 연다. Q는 선택 설정의 승인 outbox를 시작 시 연다. 설치 구성은 Q Product 파일의 실제 경로·UID와 S Source head를 같은 시도의 approver에 전달해야 한다. [제품 Prepared 공급](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-16-installed-source-prepared-owner-reconciliation-v2.json) · [중앙 설치 경계](tickets/21-warm-delta-acceptance.md#설치-w2의-호출-경계)
- 16이 최종 REOPEN 뒤 S가 종료돼도 유지되는 설치 writer·snapshot·회수 보유권을 발급하면, 22가 그 보유권을 Q 런처와 같은 시도의 Catalog CAS에 연결한다. 보유권이 없으면 CAS 효과는 0이어야 한다. [Q 보유권 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-16-22-q-pending-product-input-custody-main-supply-v2.json)

<a id="independent-ack8"></a>
### 01·13 D01 독립 ACK8 수신

- 13/D01은 승인 설치에서 S 원 current·previous ACK8와 retained target을 FD6과 독립적으로 판독해 기존 잠긴 Q Catalog 비교기에 연결한다. 01의 원 요청·attempt 및 versioned C1 계약을 재사용한다. [독립 수신기 공급](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-13-d01-independent-protected-ack8-receiver-supply-v1.json)

<a id="independent-full"></a>
### 15 D02 독립 FULL 복구

- 05의 실제 발급자에서 독립 FULL·FD6을 발급하고 Q 제품 `recover-native`가 기존 FULL 게시 함수를 호출하도록 연결한다. 잠긴 비교와 새 PID에서 SourceCut·History·operation/ACK를 원 입력과 대조한다. [기존 D02 인수](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-15-d02-independent-full-single-read-exact-rebind-v1.json)

## 성능 게이트 통과 뒤 구현

<a id="pack-cutover"></a>
### 03→22 영속 Pack

- 실행 보류 해제 뒤 03의 동일 후보 warm 게이트를 완료한다. p95 짝비 ≤0.80, A/A 변동 밖 개선, 기존 정확성·물리 open 조건 통과가 22 착수 조건이다.
- 22는 통과한 뒤 위치 세대 pin, 영속 쓰기·게시 CAS·회수를 연결한다. 15의 독립 FULL 및 새 PID에서 위치 세대와 회수를 대조한다. [Pack 선행 게이트](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-03-gate.json)

## 승인 설치 뒤 운영 연결

<a id="release-operations"></a>
### 31 서명 설치 운영

- 04의 승인 controller·signer와 동일 signed cohort를 받으면 C-04의 V7 선택 CAS·FD6 판독 뒤 기존 `approve_selected_install`을 호출한다. S receipt 재개방과 P11 보호 설치를 실제 운영 호출에 연결한다. [승인 발행 호출 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-31-c04-v7-controller-caller-custody-v1.json)

## 공급·승인 대기

<a id="installation-approval"></a>
- **04 설치 권위** — W2에는 발급 UID·격리 mount namespace·승인 Git 환경·실 Btrfs source 및 snapshot 저장 FD와 이전 writer 차단이 필요하다. 서명 W3에는 정본 P07 CURRENT·유효 lease·승인 S/Q/G 및 Q/SQL 이미지가 추가로 필요하다. [설치 Source 공급](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-05-product-authority-supply-v1.json) · [P07 공급](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-04-supply.json)
<a id="store-expiry"></a>
- **11·13 Store 회수** — 같은 cut의 전체 보유 목록, 승인된 내구 만료 결정과 참조 writer fence를 받아 실제 회수를 적용한다. [만료 및 보유 목록](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-13-published-retention-membership-supply-v1.json)

<a id="central-validation"></a>
## 실행 보류

| 기존 검증 | 재개 후 확인할 범위 |
| --- | --- |
| 02·14 Java | 기존 Bank map부터 확인한다. 통과하면 pending-header를 판정하고, 14의 별도 기존 요청에서 paid owner 10개를 판정한다. [Bank 인계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-02-bank-existing-batch-authorization-readback-v1.json) |
| 05·06·17 Source·검색 | Source Wire·SDK와 Linux 후계, 06 Q/S scope·cursor, 17 Matches 45개 등록 범위의 중복·누락·예산을 원 큐에서 판정한다. [Source 원 큐 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-05-observation-original-mandatory-static-v3/existing-batch-original-source-main-rebind.json) · [06 원 배치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-06-text-owner-and-sdk-cursor-batch-v1.json) · [17 원 배치](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC8-17-i01-main-integration-v4.json) |
| 07 Semantic·4K | 기존 Lance 독립 3개, 이어 ANN4K·Product4K Off를 원 요청으로 판정한다. Off v7은 현행 Semantic·Searchd Runtime·cargow에 다시 결속한 뒤 입장한다. [동결 차이](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/07-w2-original-ann4k-product4k-off-v7/central-main-and-vendor-prerequisite-readback.json) · [Lance 3개](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/07-w1-lance-vendor-owner-exacts-v2.json) · [Off v7](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/07-w2-original-ann4k-product4k-off-v7.json) |
| 18 Structural | 현행 lock에 묶인 cold 1개를 먼저 판정하고 통과 뒤 후속 32개를 실행한다. [현행 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC9-18-landed-main-batch-input.json) |
| 21 C1·설치 통합 | V9 warm/rename·base scope, 01 paid RecordOnly, SDK·Watch·Prepared/BOOT의 잔여 exact와, 설치 공급 이후 원 ACK8·독립 FULL·새 PID 재시작 및 최종 REOPEN 직후 S 종료를 기존 일괄에서 판정한다. 서명 Fresh·restart·rollback/restore-forward와 비용은 04 승인 뒤 기존 W3 묶음에서 한다. [중앙 입력과 결과](EVIDENCE.md#central-inputs) |

[티켓 번호표](tickets/README.md) · [중앙 증거](EVIDENCE.md) · [S 독립 작업](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/CODE-REMAINING.md#dec10-main-and-proof)

<a id="dec10-central-followup"></a>
<a id="중앙-후속-판정--12월-10일"></a>
<a id="중앙-합류-판정--12월-10일"></a>
<a id="12월-11일-중앙-인수"></a>
<a id="구현연결"></a>
<a id="외부-입력검증"></a>
