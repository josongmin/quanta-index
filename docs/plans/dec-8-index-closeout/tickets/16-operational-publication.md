# 16 · 운영 Catalog의 실제 게시 관측

<a id="실제-제품-경로의-남은-순서"></a>
<a id="dec11-original-prepared-product-inputs"></a>
<a id="dec11-pending-product-root-replay"></a>
<a id="dec11-prepared-runtime-metadata-input"></a>
<a id="dec10-prepared-observation-candidates"></a>

선택된 Linux Native `Serve`의 `prepared_product_approval_outbox`는 `directory`, 32바이트 `installation_scope`, `materialization_owner_uid`를 받는다. 디렉터리는 선택된 StateRoot 하위에 미리 설치하고, Q UID로 보유한다. 같은 lease의 op8에서 원 예약을 읽고, Q가 부여한 최초 시간·시퀀스를 보호 파일에 저장한 뒤 op6 또는 op7로 진행한다. 승인자는 grant에 묶인 Q UID와 실제 Product 파일 경로를 받아 원 Source 관측·예약도 각각 다시 연다.

실제 SDK·Watch의 Prepared lease 발급, 승인 전 op5 입력, 보호 Product 파일과 Source 관측을 승인자에게 전달하는 설치 연결이 남았다. 스키마·런처 및 전송 회귀 후보는 중앙 검증 원장에 둔다.

[Prepared 계약](../REMAINING.md#prepared-contract) · [같은 Pending의 Prepared 발급·보유](../REMAINING.md#prepared-publication) · [원 Pending 보유권 판정](../EVIDENCE.md#pending-product-custody) · [검증 근거](../EVIDENCE.md)
