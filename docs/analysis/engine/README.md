# quanta-lexical-engine 감사

2026년 12월 4일 KST. Quanta Index `d58be17e8`의 작업 트리에서 커서와 자료구조를 다시 감사했다. 엔진 명칭은 **quanta-lexical-engine**이다. 코드 참조에는 실제 Cargo 패키지명 `quanta-index-lexical`과 `NativeTextCursor` 같은 Rust/wire 식별자를 사용한다. 새 엔진 빌드·제품 실행·짝 벤치는 `NOT_RUN`이다. [Cargo 패키지](../../../crates/quanta-index-lexical/Cargo.toml#L2)

| 문서 | 범위 |
| --- | --- |
| [quanta-lexical-engine 현황](quanta-lexical-engine.md) | FULL·DELTA, 게시·회수, 검색·DSL, 리비전·오버레이, 실제로 확인한 실행과 남은 검증 |
| [디스크 구조와 핵심 로직](quanta-lexical-engine-storage-and-index.md) | 실제 객체 경로·바이너리 포맷, Literal·Tree·Layered 갱신, 파일 편집의 I/O, 게시·복구, Zoekt·Tantivy와의 물리 구조 비교 |
| [검색 커서와 페이지 계약](quanta-lexical-engine-cursors.md) | 공개 SDK·CLI, ranked Text, occurrence, 고정 뷰·세션, 보관 비용과 검증 |
| [자료구조 감사와 보완안](quanta-lexical-engine-data-structures.md) | 현재 인덱스의 비용, Lucene·Zoekt·연구 자료와 대조, 구현·수용 우선순위 |
| [Cursor Instant Grep](cursor-instant-grep.md) | sparse n-gram, mmap 사전과 postings 파일, Git 기준 편집 증분, 과거 semantic 경로 |
| [Zoekt와 Sourcegraph](zoekt-sourcegraph.md) | 실제 Git DELTA·shard 게시·위치 trigram·브랜치 mask, 제품의 색인·미색인 검색과 UX |
| [기타 엔진과 설계](other-engines.md) | GitHub Blackbird, Google Code Search와 검색 라이브러리 등 각기 다른 규모·기능의 레퍼런스 |
| [비교 판정과 합격 기준](comparison-and-acceptance.md) | 근거별 결론, 공통 베이스의 브랜치 설계, 우선순위와 측정·실패 조건 |
| [보완 우선순위와 합격 기준](quanta-lexical-engine-improvements.md) | 기존 오너별 정확성·비용·제품 수용과 계측에 따른 자료구조 후보 |

## 판정

**quanta-lexical-engine은 디스크 영속화, 증분 갱신, 고정 뷰의 검색 커서를 구현했다.** 로컬에서 4,097파일의 top-k·정확 건수, 제한된 Boolean 본문 검색과 UTF-8 발췌, 증분·재시작·ACK 재시도를 확인한 기록이 있다. **Git 브랜치가 공통 인덱스를 공유하는 제품 경로, 설치본의 한 파일 편집 비용, 환경을 맞춘 Linux 성능 비교와 페이지 재사용 비용 판정이 남았다.** [현황](quanta-lexical-engine.md) · [커서](quanta-lexical-engine-cursors.md) · [비교 판정](comparison-and-acceptance.md#현재-우위와-격차)

**Zoekt는 Git DELTA와 브랜치 내 중복 제거를 이미 제공한다.** Sourcegraph는 그 위에 리비전 지정, 미색인 검색, 이력·심볼, 검색 작업을 제공한다. quanta-lexical-engine이 검증할 경쟁 목표는 같은 결과 범위에서 **warm 편집→검색이 빠르고, 브랜치 추가 비용이 낮고, 조회 중 버전이 섞이지 않는 것**이다. 엔진과 서비스의 통과 조건과 소유는 기존 S01/S02·Q02/Q03·P01/P02·D01·V02/V03에 둔다. [Zoekt와 Sourcegraph](zoekt-sourcegraph.md) · [실행 원장](../../plans/nov-24-native-enhancement/tickets/README.md)
