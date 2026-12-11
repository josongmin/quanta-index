# Dec 8 closeout · 현재 작업

<a id="dec11-current-13-22"></a>

2026-12-11 KST. S a4ffc725ae2, Q c0cb0a8de의 main 기준이다. 사용자 요청으로 빌드·제품 실행은 보류 중이다.

## 입력 승인 전 착수할 코드

| 담당 | 다음 변경 |
| --- | --- |
| S 10/T16 · [08 핀·QBC](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/08-proof-tooling.md) | 실제 Prepared RuntimeMetadata 계약을 포함하는 호환 Q를 선택하고, S hosted Q pin과 root/nested lock을 같은 Q/G 후보로 결속한다. 실행 검증은 기존 중앙 요청에 둔다. [Prepared 계약 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-05-product-authority-supply-v1/central-prepared-producer-hosted-contract-readback.json) |
| [06 제품 검색](tickets/06-query-scope.md) · [17 Matches](tickets/17-text-matches.md) | 제품 read ticket에 인증 Source 명부를 전달하고, 같은 SourceCut·repo/revision·view를 후보 수집 전에 확인한다. TextMatches는 이 ticket을 소비한다. [호출 경로 판독](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-06-text-owner-and-sdk-cursor-batch-v1/central-protected-source-manifest-matches-admission-readback.json) |

## 설치 입력을 받아 연결할 코드

| 담당 | 다음 변경 |
| --- | --- |
| [05](tickets/05-source-authority.md) · [11](tickets/11-c1-store.md) · [12](tickets/12-c1-sdk-qe.md) · [13](tickets/13-c1-publication-replay.md) · [16](tickets/16-operational-publication.md) · [22](tickets/22-lexical-pack-cutover.md) | 설치 Original에 결속한 Btrfs snapshot·격리 Git reader를 발급하고 구 writer를 차단한다. SDK·Watch에서 같은 Q Pending의 Stage·claim·permit을 설치한다. 설치 발급자가 대상 SourceCut의 Product 객체를 실제 Q 저장소에 등록해 op5로 공급하고, 설치 caller를 Q의 기존 보호 outbox와 S 승인 소비에 연결한다. 승인 전에 두 원 객체를 만드는 경로를 연결한다. 마지막 REOPEN 뒤에도 Q terminal까지 S writer·snapshot을 보유한다. [설치 권한 판독](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-05-product-authority-supply-v1/central-installed-source-issuer-config-readback-v3.json) |
| [01](tickets/01-c1-contract.md) · [04](tickets/04-signed-inputs.md) · [13/D01](tickets/13-c1-publication-replay.md) | 설치 S의 원 current·previous ACK8과 retained target을 FD6과 독립적으로 판독해 잠긴 Q Catalog 비교기에 연결한다. |
| [05](tickets/05-source-authority.md) · [15/D02](tickets/15-source-recovery.md) | 설치 Source에서 독립 FULL·FD6을 발급해 잠긴 선택에 연결하고, 새 PID에서 SourceCut·History·ACK를 대조한다. |

## 외부 입력·검증

| 담당 | 재개 조건과 남은 확인 |
| --- | --- |
| [04](tickets/04-signed-inputs.md) · [31](tickets/31-release-operations.md) | 승인 P07 CURRENT·유효 lease·signed cohort 공급 대기. 승인 0/4, 제품 본문 0/6. 승인 후 C-04/P11 및 W3를 이어간다. |
| [11](tickets/11-c1-store.md) | 보호 Store 회수를 위한 승인된 내구 만료 결정과 참조 writer fence가 필요하다. |
| [03](tickets/03-lexical-pack-experiment.md) → [22](tickets/22-lexical-pack-cutover.md) | W1 종합 게이트 31/31/30, warm 단독 1/1/0 · exit 137. 03이 같은 동결에서 공개 정확성·물리 open·배타 warm과 p95 짝비 ≤0.80을 통과시킨 뒤 영속 Pack·위치 pin·회수·독립 복구를 구현한다. |
| [21 중앙 검증](tickets/21-warm-delta-acceptance.md) | 기존 요청에서 02/14 Bank·paid, 06 scope, 07 Lance·4K, 11/12/13 C1·Store·SDK, 17 Matches, 18 Structural, 16/22 Prepared·BOOT 잔여 본문을 판정한다. 사용자 실행 보류 상태다. |

[전체 티켓](tickets/README.md) · [중앙 결과](EVIDENCE.md) · [S 독립 작업](../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/CODE-REMAINING.md#dec10-main-and-proof)

[편집 전 원문](https://github.com/josongmin/quanta-index/blob/cd860e5dce5a0974b6986e5b1e3ab802a202bb2e/docs/plans/dec-8-index-closeout/REMAINING.md)

<a id="dec10-central-followup"></a>[12월 10일 중앙 후속](https://github.com/josongmin/quanta-index/blob/cd860e5dce5a0974b6986e5b1e3ab802a202bb2e/docs/plans/dec-8-index-closeout/REMAINING.md#dec10-central-followup) · <a id="중앙-후속-판정--12월-10일"></a>[12월 10일 후속 판정](https://github.com/josongmin/quanta-index/blob/cd860e5dce5a0974b6986e5b1e3ab802a202bb2e/docs/plans/dec-8-index-closeout/REMAINING.md#%EC%A4%91%EC%95%99-%ED%9B%84%EC%86%8D-%ED%8C%90%EC%A0%95--12%EC%9B%94-10%EC%9D%BC) · <a id="중앙-합류-판정--12월-10일"></a>[12월 10일 합류 판정](https://github.com/josongmin/quanta-index/blob/cd860e5dce5a0974b6986e5b1e3ab802a202bb2e/docs/plans/dec-8-index-closeout/REMAINING.md#%EC%A4%91%EC%95%99-%ED%95%A9%EB%A5%98-%ED%8C%90%EC%A0%95--12%EC%9B%94-10%EC%9D%BC) · <a id="12월-11일-중앙-인수"></a>[12월 11일 인수 이력](https://github.com/josongmin/quanta-index/blob/cd860e5dce5a0974b6986e5b1e3ab802a202bb2e/docs/plans/dec-8-index-closeout/REMAINING.md#12%EC%9B%94-11%EC%9D%BC-%EC%A4%91%EC%95%99-%EC%9D%B8%EC%88%98)
