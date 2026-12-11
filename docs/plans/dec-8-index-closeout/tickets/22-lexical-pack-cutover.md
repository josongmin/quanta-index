# 22 · Lexical pack 조건부 절체와 서명 제품 수용

<a id="dec11-lane22-current"></a>

<a id="w2--포맷위치게시복구"></a>

**설치 연결·조건부 구현**

- 16의 실제 S 설치 발급과 함께, 마지막 REOPEN 뒤 S가 종료돼도 Q terminal까지 writer·snapshot·reclaim 보유권을 유지하는 독립 설치 권위를 Q에 연결한다. 같은 Pending의 outbox와 원 승인·게시 증거를 소비한다.
- 03 게이트 통과 후 view에 위치 세대를 pin하고, 영속 Pack 쓰기·sync·게시 CAS·retire를 같은 위치 세대에 묶는다. 15 독립 FULL과 새 PID 회수에서 대조한다.
- 중앙에 등록된 Q Prepared·loose Runtime·retained BOOT 회귀를 판정하고, W3는 04의 동일 승인 설치 후 signed 비용과 회수를 측정한다.

[현재 작업과 실행 보류](../REMAINING.md#dec11-current-13-22) · [기존 Q 회귀 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-16-22-q-pending-product-root-replay-main-supply-v2.json) · [03](03-lexical-pack-experiment.md) · [15](15-source-recovery.md) · [04](04-signed-inputs.md)

<a id="병렬-구현과-선별-합류"></a>[이전 코드 합류](https://github.com/josongmin/quanta-index/blob/cd860e5dce5a0974b6986e5b1e3ab802a202bb2e/docs/plans/dec-8-index-closeout/tickets/22-lexical-pack-cutover.md#%EB%B3%91%EB%A0%AC-%EA%B5%AC%ED%98%84%EA%B3%BC-%EC%84%A0%EB%B3%84-%ED%95%A9%EB%A5%98) · <a id="합류와-검증-상태"></a>[이전 동결과 검증](https://github.com/josongmin/quanta-index/blob/cd860e5dce5a0974b6986e5b1e3ab802a202bb2e/docs/plans/dec-8-index-closeout/tickets/22-lexical-pack-cutover.md#%ED%95%A9%EB%A5%98%EC%99%80-%EA%B2%80%EC%A6%9D-%EC%83%81%ED%83%9C)
