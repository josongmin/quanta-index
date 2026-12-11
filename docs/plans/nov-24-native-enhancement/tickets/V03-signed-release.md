# V03 · 단일 통합 오너와 서명 출하 인계

## 현황

**12월 11일 출하 판정 `BLOCKED`.** 로컬 등록 경로의 P10 및 P11 manifest는 0/5다. 승인 P10 Linux ELF와 같은 S/Q/G·resolver로 caller/kernel을 실행하고, 같은 ELF의 승인 대상에서 v2 actor·독립 observer·등록 Ed25519 키를 공급해야 한다. 발급자 강제 종료 뒤 재입장 회귀는 **NOT_RUN**이다. P07과 기존 출하 순서는 31번 설치 원장과 R14 수락을 따른다. [현행 출하 입력](../../dec-8-index-closeout/REMAINING.md#p11-release-verification) · [남은 회귀](../../dec-8-index-closeout/REMAINING.md#release-guard-verification) · [S/Q R14 중앙 수락](https://github.com/josongmin/semantica-codegraph-v2/blob/8d3dcd2755013cb13a5d0ac13b39bf7be3a0b406/docs/plans/nov-28-bugbash-structural-closeout/tickets/12-c05-c08-signed-supply.md#r14-central-runtime-acceptance)

C-04의 첫 미완료 단계는 승인 controller가 V7 선택 CAS·FD6 판독 뒤 기존 발행기를 호출하는 것이다. 현행 발행·재개 회귀와 서명 Linux 설치 수락은 [R04 원장](../../dec-8-index-closeout/REMAINING.md#r04-installation-plan)에 있다. Post 관측 전에 끊긴 P11은 동일 run/request에 대한 독립 commit 관측과 연속 writer fence가 필요하다. [P11 정산 계약](../../../operator/p11-operational-proof.md#execution-and-publication)

<a id="작업-범위"></a>

이전 후보·완료 회귀는 [03 설치 원장](../../nov-20-native-cutover-closeout/tickets/03-signed-published-cp2.md), [동결 증거](../../dec-8-index-closeout/EVIDENCE.md#local-contract-closeouts), [V03 이전 원문](../../../ARCHIVE-INDEX.md#v03-completed-snapshots)에서 확인한다.

## 완료 조건

- [ ] 같은 승인 Linux에서 [09.1](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#091--sdkcli-기본-text를-native에-연결)의 공개 SDK·CLI 결과와 별도 CLI 프로세스의 고정 뷰 이어 읽기, [09.2](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#092--본문-질의-df-사전-거절의-정책-결정과-목표치)의 Tree·Layered 4,097파일 희소 AND·넓은 OR typed 거절을 확인한다. Q02의 같은 후보 필터·Source 결속을 함께 수용한다. [Q01 완료 기록](../../dec-8-index-closeout/EVIDENCE.md#j03-code-search-closeout) · [Q03 완료 기록](../../dec-8-index-closeout/EVIDENCE.md#j04-regex-budget-closeout)
- [ ] S01–S02·D01–D02·V01의 기존 결과와 [04.4](../../nov-20-native-cutover-closeout/tickets/04-maintained-test-migration.md)·[05.6](../../nov-20-native-cutover-closeout/tickets/05-bench-callers-hosted-ci.md)·[06.4/06.5](../../nov-20-native-cutover-closeout/tickets/06-tantivy-retirement.md)의 기존 분모를 같은 후보·본문·원 영수증에 결속한다.
- [ ] [03](../../nov-20-native-cutover-closeout/tickets/03-signed-published-cp2.md)의 승인 Linux 서명 설치·복구와 [07.3–07.8](../../nov-20-native-cutover-closeout/tickets/07-product-qualification.md)의 SDK60, Large, ANN4K/whole SDK, 독립 Hybrid, E07 및 두 기존 기준본 비교를 각 원 오너 결과로 확인한다. Zoekt 수치는 09.3a 승인 범위만 적용한다.
- [ ] [08.1–08.7](../../nov-20-native-cutover-closeout/tickets/08-release-activation.md)의 격리 T, 통합 A, 코드 자격, 실제 운영 입력·선택 CAS, 통합 B/P11, 최종 aggregate를 순서대로 인수한다. 첫 durable commit 전 복귀와 이후 restore-forward를 구분하고, 필수 `FAILED`·`BLOCKED`·`NOT_RUN`이 남으면 승인하지 않는다.

## 의존·인계

기존 D/E08/F 및 각 코드·제품 오너가 원 영수증을 발급한다. V03은 동일 후보 결속과 공유 변경의 단일 합류를 책임지고, 운영 선택·최종 증명은 [08](../../nov-20-native-cutover-closeout/tickets/08-release-activation.md)의 권위에 인계한다. 새 검증 작업은 원 담당 티켓에서 실행·판정한다.
