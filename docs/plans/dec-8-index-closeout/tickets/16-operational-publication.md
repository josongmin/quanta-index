# 16 · 운영 Catalog의 실제 게시 관측

<a id="실제-제품-경로의-남은-순서"></a>

**설치 발급·승인 연결**

- 05·12의 설치 Original 및 13의 signed Pending에서 S SDK·Watch가 Prepared lease를 발급하고, 대상 SourceCut의 Structural·RuntimeMetadata 두 객체를 동일 attempt의 op5에 공급한다. 두 객체의 보유는 Q Catalog의 원 attempt 경로를 사용한다.
- Q가 부여한 최초 관측 time/sequence와 원 approval을 보호 outbox로 전달하는 제품 호출을 연결한다. 최종 REOPEN 이후 S 종료에도 Q terminal까지 writer·snapshot·reclaim을 막거나 Q가 게시를 거절해야 한다.

[설치 owner 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-16-installed-source-prepared-owner-reconciliation-v2.json) · [13 재생](13-c1-publication-replay.md) · [22 Q 보유](22-lexical-pack-cutover.md)

<a id="dec11-original-prepared-product-inputs"></a>
<a id="dec11-pending-product-root-replay"></a>
<a id="dec11-prepared-runtime-metadata-input"></a>

**원 Pending의 Product 입력 보유.** Q `b416027a6`은 기존 attempt 보유 행과 reclaim 절차를 사용해 첫 Product 관측과 이미 등록된 Structural·RuntimeMetadata 입력 두 개를 한 Catalog 거래에 보존한다. 기존 행은 같은 fence·요청·claim·op5 참조의 등록이 유효할 때만 원 보유권을 복구한다. Q `b45420d39`까지 일반 Pending 증거 조회·승인용 조회·Source CAS의 root 검사를 맞췄다. 기존 SQLite 회귀는 두 번째 입력 누락 시 부분 보유·순번 발급 0, 원 입력 복구, 체크섬 손상 거절, terminal 해제를 판정한다. 중앙은 현행 소스와 기존 selector 8개를 **READY_STATIC 0/0/0**으로 인수했다. 변경 본문은 **0/8 NOT_RUN**이다. [정적 감사](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-16-22-q-pending-product-input-custody-main-supply-v2/q-original-prepared-input-custody-static.json) · [중앙 판정](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-16-22-q-pending-product-input-custody-main-supply-v2.json)

[편집 전 원문](https://github.com/josongmin/quanta-index/blob/cd860e5dce5a0974b6986e5b1e3ab802a202bb2e/docs/plans/dec-8-index-closeout/tickets/16-operational-publication.md)

<a id="dec10-prepared-observation-candidates"></a>[이전 Prepared 관측 후보](https://github.com/josongmin/quanta-index/blob/cd860e5dce5a0974b6986e5b1e3ab802a202bb2e/docs/plans/dec-8-index-closeout/tickets/16-operational-publication.md#dec10-prepared-observation-candidates)
