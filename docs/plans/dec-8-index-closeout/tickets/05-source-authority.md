# 05 · S01 완전 Source 명부 발급

**W0 계약 → W1 생산자 · S01 scanner/capture 채널.** S first-FD scan·ignore/HEAD/index·capture 봉인에 쓰기를 한정한다. [06](06-query-scope.md)과 [15](15-source-recovery.md)에 같은 명부를 공급한다.

1. Source cut, repo/revision, scan policy digest, 포함 항목의 path/language/content identity, 제외 항목의 경로·사유·완전성 및 범위가 한 번의 관측에 속함을 증명할 wire와 재검증 API를 확정한다. 접근 중 변경과 제외 목록 예산 소진에는 typed 거절을 발급한다.
2. 원 walker와 nested exclude 후보를 인수한다. 같은 scan을 사용해 포함·제외를 봉인하고, 복구 소비자가 부재·외래 cut·잘못된 정책·해시 변조를 검증할 수 있게 한다. SDK/Watch의 운영 관측은 [16](16-operational-publication.md)의 예약과 이벤트를 사용한다.
3. **종료.** 독립 스캔과 비교해 Watch 유실·삭제/rename·동일 경로 새 body·중첩 ignore·중간 HEAD/index 변경을 판정한다. 정상 재개방 명부는 Q02 scope와 D02 FULL에서 같은 cut으로 받아들여야 한다. 불완전 명부나 변경된 권위는 게시 효과 0이다. 과거 linker 실패는 해당 실행의 컴파일 결과로 기록한다. [S Source 오너](../../../../../semantica-codegraph-v2/docs/plans/dec-4-misc/epics/01-source-authority-recovery.md) · [Q S01](../../nov-24-native-enhancement/tickets/S01-corpus-reconciliation.md)
