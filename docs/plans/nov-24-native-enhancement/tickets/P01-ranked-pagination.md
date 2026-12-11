# P01 · 고정 뷰의 순위 페이지 반복 스캔 제거

우선순위 **P1**. 각 페이지의 파일 순위와 전체 건수 계약을 유지하면서 전체 순회 비용을 낮춘다.

## 현황

보관 순위와 방문량 구현은 현행 Q main에 있다. 제품 설정에서 명시된 캐시 share와 signed 비용 수용은 이 티켓에서 판정하고, 첫 페이지 구조 수리나 배포 layout의 판단은 [Pack 착수·검증](../../dec-8-index-closeout/REMAINING.md#pack-cutover)를 따른다.

**12월 4일 KST · 로컬 코드·회귀 완료.** 순위 원장 `d53a753bb`, 요청 계측 `851d89dbc`, UTF-8 본문 조회 계수 `93ee49b70`의 합류와 공개 SDK·UDS 회귀를 확인했다. 남은 제품 비용 수용은 승인된 서명 설치본과 같은 Source cut이 필요해 **BLOCKED**다. [합류와 제품 검증](../../dec-8-index-closeout/EVIDENCE.md#q-nov26-ranked)

**11월 29일 · 순위 원장 및 회귀 합류.** Q `d53a753bb`에 예약·손상 상태의 원자적 갱신, Release·만료 반환, 공개 SDK의 고정 뷰 캐시 차등 회귀가 합류했다. 합류한 네 파일과 동일한 소스에서 원장 lib **1/1**, 실제 UDS **2/2 VERIFIED**, 각각 exit 0이다. 11월 28일 동결 후보의 비용·공개 SDK·페이지 재사용·부팅 결과는 인계 티켓에 보존한다. 설치본의 방문량·실사용 메모리·p95/p99는 열려 있다. [현행 실행](/Users/songmin/.codex/artifacts/semantica-runtime-queue-01a1f9da/receipts/p01-retained-share-wait-existing-20261129.xhdf3fj9/terminal.json) · [P01 수용 원장](../../dec-8-index-closeout/REMAINING.md#protected-search)

### 이전 검증 이력

**09.4a 계측 `VERIFIED`.** Tree에서 한 페이지 10건으로 끝까지 읽었을 때, 100파일은 총 3,546회, 1,000파일은 총 330,435회 읽었다. 이 기준선은 페이지마다 후보를 다시 평가했다. 아래의 재사용 실행은 페이지당 4건인 별도 fixture에서 검증했다. [페이지 실행](../../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport/page.rs#L39) · [09.4 원장](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#094--고정-뷰-페이지-순회의-반복-비용)

09.4b 별도 작업 트리의 코드 감사에서 첫 페이지의 선택적 순위 수집이 `WorkUsage.bytes`를 강제 차감하는 경로를 확인했다. 수집 활성 상태에서만 bytes 한도를 넘으면 첫 조회가 `ResourceLimited`로 끝날 수 있다. 세션 응답 메모리 예약의 `BackendViolation`을 용량 부족과 함께 삼키는 경로도 있다. 선택적 수집·보관에 실패해도 일반 검색의 결과가 유지되고, 한도 부족 외의 오류는 호출자에게 전달해야 한다. main 작업 트리는 세션 몫으로 직접 수집하며 아래 회귀에서 첫 페이지 work bytes 동등성을 확인했다. [WorkBudget 한도 처리](../../../../crates/quanta-index-core/src/index/budget.rs#L275) · [09.4 재사용 계약](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#094--고정-뷰-페이지-순회의-반복-비용)

A 레인 `2c386d011`의 Lexical lib 실행은 **820 통과·3 실패·1 제외 `FAILED`**였다. 본문 제외 파일의 경로 편집, 경로 필드가 추가된 root JSON, 경로 포맷을 결속한 Tree digest 등 세 fixture를 수정한 main은 Nextest `0c0cf6ff-fdcd-4b6a-a393-425ad6121704`에서 해당 **3/3 `VERIFIED`**다. 별도 P01 순위 재사용 검증은 아래에 기록했다. [경로 편집 회귀](../../../../crates/quanta-index-lexical/src/native/text/tests/map_read_window_tests.rs#L324) · [root 예산 골든](../../../../crates/quanta-index-lexical/src/native/text.rs#L7341) · [Tree digest 골든](../../../../crates/quanta-index-lexical/src/native/text_reader.rs#L1587)

**초기 로컬 실행 이력.** `08fc64167`은 공유 입장 대기에서 exit 124, 이후 Xcode 라이선스 오류로 Cargo exit 101이었다. CLT 재접수는 `OpenGuard::into_held_reader` 미사용 오류에서 멈췄고 `55d401e84`가 실제 호출자와 같은 feature로 수리했다. `ef4c91eba`의 입장 대기도 exit 124였다. `fbc8c9665`는 UDS fixture의 wire 필드와 공용 연결부가 맞지 않아 Cargo exit 101이었다. 모두 본문 0건이다. [최초 링크 실패](/Users/songmin/Library/Caches/quanta-index/p01-rebase-after-contention.WWgta3KS/nextest.log:7) · [CLT와 feature 진단](/Users/songmin/Library/Caches/quanta-index/p01-rebase-clt.LwqywT5h/nextest.log:486) · [rank share 입장 만료](/Users/songmin/Library/Caches/quanta-index/p01-rank-share-clt.s8lz3z/page-reuse.log) · [fixture 컴파일 진단](/Users/songmin/Library/Caches/quanta-index/p01-replacement-proof-clt.6FHgmo/page-reuse.log:3)

**로컬 고정 후보 · 완료.** `d37a8979c`에서 wire와 fixture를 정렬했다. `page_reuse`의 `31072ad8-30e2-4d94-aa8f-cbb8dd1d2e3d`는 **4/4**, rank-share 부팅의 `07fe5790-5cbf-48d7-8afb-ab8894ee2e2d`는 **1/1**, 둘 다 exit 0이다. A→B 교체, 이전 커서, 페이지 바이트, 저예산 재순위, Interactive 한도 초과 거절을 검사했다. 부팅은 초과한 설정에서 상태·소켓이 생성되기 전에 거절했고 허용 설정은 공개 UDS workspace 생성까지 이어졌다. [페이지 실행](/Users/songmin/Library/Caches/quanta-index/p01-wire-fixture-clt.NFU1Ke/page-reuse.log) · [부팅 실행](/Users/songmin/Library/Caches/quanta-index/p01-wire-fixture-clt.NFU1Ke/product-boot.log)

**공유 작업 트리 회귀 · 완료.** 첫 페이지 순위 수집은 세션 시작 시 예약한 몫을 사용한다. 새 질의는 순위를 교체하고, 기존 조회가 보유 중인 몫은 조회 완료 시 반환된다. 기존 질의의 뒤늦은 이어 읽기는 새 순위를 비우지 않는다. Nextest `847e05b2-fdf8-4c67-91ba-953bd996d18c`는 **4/4·exit 0**으로 A→B 교체에서 첫 페이지의 추가 work bytes가 0임을 확인했다. 고정 뷰 순회의 `LEAK` 표시를 단독 재실행한 `31cd16fa-0d1d-4b15-ab32-84f7590fb378`은 **1/1·exit 0**이었다. 86파일의 마지막 페이지까지 논리 읽기는 owner 8,014→769회, 경로 21,848→2,048회였다. 제품 설정의 미지정 순위 저장 몫은 0이며 양수 몫의 로컬 증거는 해당 실행에 귀속한다. [페이지 조립](../../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport/page.rs#L53) · [설정 검사](../../../../crates/quanta-index-searchd-runtime/src/native_product.rs#L1807) · [부팅 fixture](../../../../crates/quanta-index-searchd-runtime/tests/native_product_process.rs#L2727) · [공유 실행](/Users/songmin/Library/Caches/quanta-index/p01-main-integrated-clt.2m2gHt/page-reuse.log) · [단독 재실행](/Users/songmin/Library/Caches/quanta-index/p01-main-pipe-check-clt.Hhdl4d/nextest.log)

12월 1일 작업 트리는 고정 뷰 조회의 posting 커서 호출·hit, 성공한 Source 본문 읽기와 원장의 순위 캐시 예약량을 관측한다. 계측용 메모리가 거절된 요청은 방문량을 미측정으로 표시한다. Core 유닛의 자식 예산 전파·취소 거절 **2/2**와 Runtime 원장 **3/3**이 통과했다. 종합 실행의 Release·만료 회귀는 공유 RPC 기한의 잔여 234ms에서 전송 오류로 실패했다. 정상 RPC별 기한과 만료 직전 보유량 확인을 적용한 Nextest `d93ebd60-48b8-45a1-83ad-1565600cdb5f`의 공개 UDS는 **2/2 `VERIFIED` · exit 0**이다. 설치본의 실사용 메모리·p95/p99는 `NOT_RUN`이다. [이벤트 생산](../../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport.rs) · [UDS 재실행](/Users/songmin/.codex/artifacts/quanta-session-hardening.6k8Vq8/p01-nextest-retry.log)

**12월 2일 · Rust 계측 합류.** `851d89dbc`는 방문 카운터를 요청 예산의 고정 크기 상태로 보관하고 데몬 trace에 기록한다. 격리 후보 `e45691da1`의 데몬·공개 SDK **4/4**, Core·trace **2/2**가 통과했다. 승인 서명 설치본과 같은 Source cut이 필요한 제품 비용 검증은 **`BLOCKED`**다. [실행과 합류 이력](../../oct-22-finalizing/VALIDATION.md#dec-01-retained-page-and-scrub-closeout)

**12월 3일 · Source 본문 조회 계수.** 인증된 UTF-8 leaf의 `get`은 Core가 한 번 기록한다. Preview와 CodeSearch excerpt에서 같은 읽기의 중복 기록을 제거했다. 같은 세 계수 지점을 사용한 현행 Lexical Preview와 공개 SDK 순위 캐시 회귀가 각각 **1/1·exit 0**이다. Preview의 실제 조회는 1회이고, 7-Source CodeSearch fixture의 일반 페이지는 8회, 캐시 이어 읽기는 1회다. 두 실행의 해당 소스 지문은 일치한다. [Core 계수](../../../../crates/quanta-index-core/src/index/ports.rs#L282) · [Preview 종료 로그](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/p01-joint-body-accounting.XSPGYkea/preview-retry.log) · [CodeSearch 종료 로그](/Users/songmin/.codex/artifacts/01a2330d-8eca-7fa2-88c8-b8b6d34b81b3/p01-joint-body-accounting.XSPGYkea/rank-cache.log)

## 작업 범위

- **합류 경계.** main 작업 트리의 페이지 경로는 동일한 view·instance·query·artifact의 순위와 hit 증거를 재사용한다. 세션 release·만료에서 메모리 lease를 반환한다. 낮은 예산에서 선택적 수집이나 예약 거절이 기존 검색을 실패시키지 않는지, 실제 원장 오류는 호출자에게 남는지 확인한다. [main 페이지](../../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport/page.rs#L39) · [09.4b 합류·수용](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#094--고정-뷰-페이지-순회의-반복-비용)
- **합류 완료.** 09.4b의 순위 재사용이 현재 페이지 경로에 있다. 공개 SDK의 v2 cursor를 유지하고, 순위 보관 거절 시에도 필수 검색·정확 건수·이어 읽기를 보존한다. 원장 손상은 호출자에게 오류로 전달한다. [합류와 회귀](../../dec-8-index-closeout/EVIDENCE.md#q-nov26-ranked)
- **제품 비용 측정.** 승인 설치본에서 첫 페이지와 후속 페이지의 posting·body 방문량, 보관 몫의 실사용과 반환, 공개 SDK 지연을 같은 입력으로 비교한다.
- Cursor의 view·instance·query 결속, 동점 순서, 삭제 후 고정 뷰와 취소·만료·해제 동작을 유지한다. I01의 매치 위치 전수 순회는 별도의 결과 단위로 둔다.

## 완료 조건

- [x] **로컬 UTF-8 본문 조회 계수:** `93ee49b70`에서 Core 조회 계수를 Preview와 excerpt가 공유한다. 기존 Preview·공개 SDK 집중 회귀를 각 **1/1** 확인했다. [공동 실행 기록](#이전-검증-이력)
- [x] 로컬 고정 뷰의 정확 건수·동점 순위·마지막 페이지와 재게시 뒤 공개 SDK 커서와 다른 revision 커서의 거절을 대조했다. 캐시를 켜고 끈 UDS 결과와 첫 페이지 비용이 일치했고, 후속 페이지의 논리 읽기가 줄었다.
- [x] 로컬에서 보관 용량 부족 시 같은 페이지를 재계산하고, 과다 반환 뒤의 원장 오류와 Release·만료의 1회 반환을 확인했다. [실행과 소스](../../dec-8-index-closeout/EVIDENCE.md#q-nov26-ranked)
- [ ] **제품 수용 BLOCKED.** 승인된 서명 설치본과 동일 Source cut에서 캐시 0/양수의 posting 호출·hit, 성공한 본문 조회, 실사용 메모리와 SDK p95/p99를 측정한다.

## 의존·인계

현재 고정 뷰 fixture와 단계별 계측을 기존 실행에 사용한다. [Q01](../../../adr/NOV-12-001-native-query-and-semantic-engine.md#admitted-sdk-read-reply-ownership)의 파일 결과와 [Q03](../../../adr/NOV-12-001-native-query-and-semantic-engine.md#source-predicate-candidate-admission)의 후보 정책을 인수한다. Q03의 구조 상한과 09.2b의 4,097파일 Tree·Layered 공개 SDK·CLI 본문 2/2는 확인했다. 최종 호스트의 지연·페이지별 작업량과 서명 설치 수용은 남았다. `text_query.rs` 공통 루프 변경은 기존 TEXT·Runtime 세션 오너가 09.4에서 조정하고, [D02](D02-pin-scrub-rebuild.md)에 해제·회수 관측을 전달한다. [09.4](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#094--고정-뷰-페이지-순회의-반복-비용)
