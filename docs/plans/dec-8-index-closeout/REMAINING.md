# Dec 8 closeout · 현재 작업

<a id="dec11-current-13-22"></a>

2026-12-11 KST. 코드 대조 기준은 S `0a93b213cef`, Q `a9b1f24fd`다. 설치·성능·통합 검증은 등록된 중앙 요청을 사용하며 현재 실행은 보류 중이다.

## 구현·연결

| 담당 | 남은 작업 |
| --- | --- |
| [01](tickets/01-c1-contract.md) | S reserved-request와 Q FD3 Begin 비교의 기존 정적 승인 후계를 소유자가 현행 main에서 인수한다. |
| [05](tickets/05-source-authority.md) · [11](tickets/11-c1-store.md) · [12](tickets/12-c1-sdk-qe.md) · [13](tickets/13-c1-publication-replay.md) · [16](tickets/16-operational-publication.md) · [22](tickets/22-lexical-pack-cutover.md) | 설치 Original에 결속한 Btrfs snapshot·격리 Git reader를 발급하고 구 writer를 차단한다. SDK·Watch의 같은 Q Pending에 Stage·claim·permit과 Product 입력을 연결한다. 마지막 REOPEN 뒤에도 Q terminal까지 writer·snapshot을 보유한다. [설치 권한 판독](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC9-05-product-authority-supply-v1/central-installed-source-issuer-config-readback-v3.json) |
| [13/D01](tickets/13-c1-publication-replay.md) · [15/D02](tickets/15-source-recovery.md) | 독립 ACK8 수신기와 설치 독립 FULL 발행·FD6/선택·새 PID 복구 연결을 완료한다. |
| [06](tickets/06-query-scope.md) | 인증 Source 명부를 제품 검색 read ticket에 연결한다. 17 Matches가 같은 scope를 소비한다. |

## 외부 입력·검증

| 담당 | 재개 조건과 남은 확인 |
| --- | --- |
| [04](tickets/04-signed-inputs.md) · [31](tickets/31-release-operations.md) | 승인 P07 CURRENT·유효 lease·signed cohort 공급 대기. 승인 0/4, 제품 본문 0/6. 승인 후 C-04/P11 및 W3를 이어간다. |
| [11](tickets/11-c1-store.md) | 보호 Store 회수를 위한 승인된 내구 만료 결정과 참조 writer fence가 필요하다. |
| [03](tickets/03-lexical-pack-experiment.md) → [22](tickets/22-lexical-pack-cutover.md) | W1 warm 합산 31/31/30 · exit 137. 동일 후보 p95 짝비 0.80 이하를 충족한 뒤 영속 Pack·위치 pin·회수·독립 복구를 구현한다. |
| [21 중앙 검증](tickets/21-warm-delta-acceptance.md) | 기존 요청에서 02/14 Bank·paid, 06 scope, 07 Lance·4K, 11/12/13 C1·Store·SDK, 17 Matches, 18 Structural, 16/22 Prepared·BOOT 잔여 본문을 판정한다. 사용자 실행 보류 상태다. |

[전체 티켓](tickets/README.md) · [중앙 결과](EVIDENCE.md)

[편집 전 원문](https://github.com/josongmin/quanta-index/blob/cd860e5dce5a0974b6986e5b1e3ab802a202bb2e/docs/plans/dec-8-index-closeout/REMAINING.md)
