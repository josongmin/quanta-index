# 21 · committed C1 합류와 IFX150 설치 수용

<a id="prepared-보유권-장애-판정"></a>
<a id="12월-11일--중앙-실행-경계"></a>
<a id="prepared-runtimemetadata와-pending-재개"></a>
<a id="설치-w2의-호출-경계"></a>

## 설치 W2 승인 경계

Q `2a5c943de`는 선택된 Linux serve에서 보호 Product outbox를 열고, S `477a7a326c2`는 보유 lease의 op8 응답을 제공한다. 이 동결의 Linux 재시작 fixture에는 `approval_outbox` 필드가 빠져 있다. 제품 판정에는 fixture 후계, 실제 S Prepared 발급자, Q가 보존한 Product 파일 경로와 승인 UID를 S approver에게 전달하는 설치 연결이 남았다. 본문은 **NOT_RUN**이다. [동결·소유 경계](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC10-16-installed-source-prepared-owner-reconciliation-v2/central-op8-approval-outbox-main-readback.json)

[중앙 통합 검증](../REMAINING.md#central-validation) · [검증 근거](../EVIDENCE.md)
