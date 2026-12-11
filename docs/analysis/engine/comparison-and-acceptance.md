# 엔진 비교 판정과 합격 기준

## 현재 우위와 격차

Cursor의 비교 대상은 로컬 **Instant Grep**이다. 현재 작업 트리에 대한 첫 정확 매치와 편집 가시성을 비교할 때 포함한다. 동일 리비전의 정확 건수·랭킹과 다중 ref 비교에는 각각 해당 계약을 갖는 참조 엔진을 사용한다. [Cursor 기술 감사](cursor-instant-grep.md) · [보완 우선순위](quanta-lexical-engine-improvements.md)

| 비교 계약 | quanta-lexical-engine 관측 | 외부 구현과 판정 |
| --- | --- | --- |
| 변경에서 검색까지 | Literal·LayeredV2에는 변경 owner 증분이 있다. LayeredV2가 루트 행을 다시 쓰고, S Store 전체 방문·CAS 검증이 남은 제품 경로가 있다. | Zoekt는 Git 트리 DELTA를 지원한다. Sourcegraph의 색인은 최신 커밋보다 늦을 수 있다. 각 엔진이 마지막으로 본 상태부터가 아니라 **같은 편집 또는 push 이벤트부터 첫 정확한 공개 검색까지** 잰다. [증분 구현](quanta-lexical-engine.md) · [Zoekt와 제품 갱신](zoekt-sourcegraph.md) |
| 내구 게시·조회 격리 | 동기화한 불변 객체와 Catalog 트랜잭션에 검색 뷰 및 작업 결과를 결속한다. 로컬 ACK 재생 및 강제 종료 회귀가 있다. | Zoekt upstream `Builder.Finish`의 개별 rename 실패 계약에는 혼합 shard가 남을 수 있다. Sourcegraph 서비스가 검색에 노출하는 동작은 별도 관측이다. 동일 실패 경계에서 원자 가시성·재시도·기존 reader 유지·회수를 확인한다. [Catalog 게시](../../../crates/quanta-index-catalog/src/native/authority.rs#L5277) · [Zoekt 게시 코드](https://github.com/sourcegraph/zoekt/blob/d3b208e5cdb0eb319522b29b777a8bd14905731d/index/builder.go#L750-L935) |
| 조회 비용·완전성 | 범위가 넓으면 구조적 후보 예산에서 거절하며, 일부 exact top-k 경로는 정확 건수를 위해 posting을 끝까지 읽는다. 순위 재사용은 세션에 할당된 메모리를 사용한다. | Zoekt는 선택한 위치 trigram으로 후보를 줄이고 shard/global 검색 한도를 적용한다. Lucene의 top-k는 경쟁할 수 없는 블록을 건너뛰고 건수 정확도를 별도로 표시할 수 있다. 빠른 top-k, 정확 count, 원문 매치 전수를 각기 같은 계약끼리 비교한다. [후보 상한](../../../crates/quanta-index-lexical/src/native/text_query.rs#L1033) · [Zoekt 위치 trigram](https://github.com/sourcegraph/zoekt/blob/d3b208e5cdb0eb319522b29b777a8bd14905731d/index/indexdata.go#L353-L385) · [Lucene WAND 구현](https://github.com/apache/lucene/blob/releases/lucene/10.6.0/lucene/core/src/java/org/apache/lucene/search/WANDScorer.java) · [Lucene count 계약](https://github.com/apache/lucene/blob/releases/lucene/10.6.0/lucene/core/src/java/org/apache/lucene/search/TotalHits.java) |
| 브랜치와 미저장 작업 | exact revision route와 작고 일시적인 에디터 overlay가 있다. Git fork 공유 루트와 ref 이동 그래프는 현 제품 경로에서 확인되지 않았다. | Zoekt는 동일 path/blob을 branch mask로 공유한다. Sourcegraph는 자주 쓰는 리비전을 색인하고 그 밖의 검색 경로를 제공한다. Blackbird는 blob 공유와 커밋 일관성을, Google은 고정 베이스와 작업공간 변경분 합성을 공개했다. [브랜치 비용](zoekt-sourcegraph.md) · [블롭과 workspace 설계](other-engines.md) |
| DSL과 서비스 | 공개 파일 CodeSearch, Native LQ 실행 부분집합, 고정 커서와 원문 매치가 있다. 일반 revision DSL과 공개 탐색 모드별 제약은 미완이다. | Sourcegraph의 ref/rev·repo·path·lang·Boolean, diff/commit·symbol, context·job·export를 기반으로 검색 대상과 결과 단위를 분리한다. 구조·정확 참조 탐색은 별도 생산자와 동일 Source cut을 결속한다. [공개 API](quanta-lexical-engine.md) · [Sourcegraph 문법](https://sourcegraph.com/docs/code-search/queries) |

## 브랜치와 워크트리 설계 검토

**우선 검증할 구조는 동일 저장소의 불변 루트 공유와 브랜치별 COW 게시다.** 현재 quanta-lexical-engine의 Source map, 콘텐츠 주소 객체, 파티션, 정확 뷰를 재사용하는 경로가 가장 작다. ref를 읽는 순간 commit과 정책을 고정하고, 권위 있는 base cut에서 target tree로 가는 경로·blob 차이만 준비한다. 브랜치마다 완전한 논리 Source cut과 뷰를 게시하고 물리 본문·포스팅과 미변경 파티션을 공유한다. 같은 본문으로 rename해도 경로 포스팅·언어·권한은 새 tree 기준으로 결정한다. 삭제·덮어쓴 경로·권한 범위는 후보와 점수 계산 전에 적용한다. 이 절차는 제안이며 branch-aware 생성과 운영 비용을 입증할 본문이 필요하다. [현재 뷰 선택](../../../crates/quanta-index-contract/src/index.rs#L1428) · [Git 트리와 merge-base 비교](https://git-scm.com/docs/git-diff)

```mermaid
flowchart LR
    Base["고정 base commit의 Source·검색 루트"]
    FeatureA["feature A의 변경 경로·삭제"]
    FeatureB["feature B의 변경 경로·삭제"]
    ViewA["feature A exact view"]
    ViewB["feature B exact view"]
    Draft["A의 미저장 에디터 overlay"]
    Base --> ViewA
    Base --> ViewB
    FeatureA --> ViewA
    FeatureB --> ViewB
    ViewA --> Draft
```

| 대안 | 적용 조건과 비용 |
| --- | --- |
| 브랜치별 COW 루트 | 고정 뷰·복구와 수명 관리를 재사용할 수 있다. 변경량이 작더라도 현재 root 행 재작성과 compaction 비용을 재므로 브랜치 추가 비용이 작다는 가정은 계측한다. |
| 공유 posting과 branch membership | 비슷한 branch를 많이 동시에 검색하는 경우 문서 공유 효과를 기대할 수 있다. 브랜치 집합 변경, 삭제 membership, rank 통계와 커서 재현 비용을 COW 대안과 비교한다. [Zoekt 브랜치 데이터](https://github.com/sourcegraph/zoekt/blob/d3b208e5cdb0eb319522b29b777a8bd14905731d/doc/design.md#branches) |
| 작은 변경분 스캔 또는 지연 색인 | 접근이 드문 ref나 적은 미저장 변경에서 초기 전체 색인을 피할 수 있다. 실행 예산과 지연·부분 결과를 드러내고 pinned base의 미변경 부분과 합성한다. [Google workspace](https://abseil.io/resources/swe-book/html/ch17.html) · [Sourcegraph 미색인 경로](https://sourcegraph.com/docs/admin/architecture) |

사용자에게는 **브랜치 전체 파일**, **base 대비 바뀐 파일의 현재 내용**, **base→target에 추가·삭제된 줄**을 각각 제공한다. Git 이력의 커밋 단위 diff 검색도 별도 기능이다. 같은 이름의 파일을 브랜치 두 곳에서 다르게 수정한 경우, merge-base 뒤 main에만 생긴 파일, rename·삭제, rebase/force-push 뒤 늦게 도착한 게시와 branch 삭제를 정답에 포함한다. 기존 페이지는 기존 정확 뷰를 유지하며, 새 조회는 승인된 새 head를 선택한다. [Git diff 기준](https://git-scm.com/docs/git-diff) · [Sourcegraph 이력 질의](https://sourcegraph.com/docs/code-search/queries#diff-and-commit-searches)

## 검증 원장과 실행 순서

| 순서 | 기존 담당 | 합격선 |
| --- | --- | --- |
| 1. 생산자 증분과 범위 확정 | [S01](../../plans/nov-24-native-enhancement/tickets/S01-corpus-reconciliation.md)·[S02](../../plans/nov-24-native-enhancement/tickets/S02-single-edit-delta.md)·[Q02](../../plans/dec-8-index-closeout/REMAINING.md#protected-search) | 같은 ref 이벤트/operation에서 수집, 변경 manifest, Store, 엔진 게시, Latest 공개 검색까지 연결한다. 한 파일 편집의 유지 파일 방문과 무관 본문 I/O를 확인한다. Git ref가 가리킨 commit과 실제 검색한 Source cut을 증명한다. |
| 2. 포스팅·DELTA 비용 축소 | [Q03](../../adr/NOV-12-001-native-query-and-semantic-engine.md#source-predicate-candidate-admission)·[P01](../../plans/nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#094--고정-뷰-페이지-순회의-반복-비용)·[P02](../../plans/nov-24-native-enhancement/tickets/P02-layered-delta-cost.md) | 선택도가 낮은 질의에서는 후보 수·posting bytes·본문 get·거절률을 비교한다. 위치 gram이나 block-max는 관측한 병목에 적용하고, pruning 이후에도 같은 결과 단위의 독립 정답을 만족시킨다. 고정 changed-files에서 루트 행과 16-layer 경계를 바꾸어 메타데이터·물리 I/O를 분리한다. V2의 rare-term DF prepass와 기본 cache 0의 깊은 페이지를 별도로 측정한다. [자료구조](quanta-lexical-engine-data-structures.md#우선순위와-채택-조건) · [커서](quanta-lexical-engine-cursors.md) |
| 3. 브랜치 공유와 오버레이 | S01/Q02와 P02를 선행 입력으로 사용한다. [I03](../../adr/NOV-12-001-native-query-and-semantic-engine.md#repository-scoped-overlay-identity)의 에디터 오버레이 수용을 인수한다. | 브랜치 1·10·50개와 1·100·1,000개 변경에서 각 commit의 `git ls-tree`, blob digest, 독립 FULL의 결과·순위·정확 count와 대조한다. 공유 비율, 증분 쓰기·RAM·피크 디스크, GC 후 핀 유지, 부하에서 p95를 기록한다. |
| 4. 비교와 출하 | [V02](../../plans/nov-24-native-enhancement/tickets/V02-zoekt-comparison.md)·[V03](../../plans/nov-24-native-enhancement/tickets/V03-signed-release.md)·[D01](../../plans/dec-8-index-closeout/REMAINING.md#independent-ack8) | 엔진 최적화 재현을 기존 TEXT 07.3에서 인수한다. Linux에서 공통 질의·범위·정답을 잠그고 V02의 `AB`/`BA` 5쌍으로 warm 편집→가시성·동시 검색 p95/p99·실패율·디스크를 비교한다. 서명 설치의 재시작·rollback/restore-forward와 ACK 재생은 별도 수용한다. |

벤치마크는 같은 파일 명부와 제외 정책, case/regex/결과 단위, CPU·SSD·메모리·부하, 바이너리와 옵션을 고정한다. 하나의 집계에서 **첫 결과 지연**, **top-k 완료**, **정확 건수 대조**, **전체 매치 내보내기**를 섞지 않는다. 타임아웃·잘림·예산 거절을 원 분모와 함께 기록하고, 동일 결과 범위를 통과한 격에서만 성능을 대조한다. 절대 상한과 상대 비율은 기존 09.3 승인 절차에서 실행 전에 확정한다. [09.3 비교 정책](../../plans/nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#093--nativezoekt-동일-조건-비교의-입력과-합격선)

## 직접 다시 연 원본 결과

| 증거 | 판정과 범위 |
| --- | --- |
| Zoekt `b55ce727df8c` etcd | 공개 Git commit의 1,489 blob 중 사용한 1,421개에 대한 로컬 명부와 네 질의 파일 집합 **4/4** 일치를 원 로그에서 확인했다. standalone `zoekt-index` 결과이고 Sourcegraph 제품 처리량·동시 검색의 증거는 별도다. [원 로그](/Users/songmin/Library/Caches/quanta-index/v02-zoekt-oracle.ZTqaPG/etcd-oracle.log) |
| quanta-lexical-engine 로컬 4,097파일 | 단일 term top‑16·정확 건수 회귀 **2/2**, 두 레이아웃의 부정 조건과 공개 B8 UTF‑8 발췌 합동 **3/3**의 Nextest 원본을 다시 열었다. 이전 작업 트리와 fixture의 정확성 증거다. [top‑16](/Users/songmin/Library/Caches/quanta-index/q03-common-top-k-clt.DcEr72/nextest.log#L63) · [공개 조건·발췌](/Users/songmin/Library/Caches/quanta-index/native-q03-not-q01-b8.MSReW22g/nextest.log#L31) |
| quanta-lexical-engine↔Zoekt 짝 비교 | V02는 같은 etcd 1,421파일을 사용한 로컬 debug FULL 게시가 기존 SDK 60초 기한을 넘겨 실패했다고 기록한다. 해당 원 로그 경로는 이번 확인에서 부재했다. 짝 정확성·검색·재오픈과 동등 Linux 비용은 `NOT_RUN`이다. [V02 결과](../../plans/nov-24-native-enhancement/tickets/V02-zoekt-comparison.md) |
| 승인 설치 | 정본 P07 CURRENT 디렉터리 부재를 확인했다. 유지 회귀 적격 본문은 V01의 **0/128**, 서명 설치·절체·복귀는 V03에서 `BLOCKED`다. [V01](../../plans/nov-20-native-cutover-closeout/tickets/04-maintained-test-migration.md) · [V03](../../plans/nov-24-native-enhancement/tickets/V03-signed-release.md) |
