# 다른 검색 엔진과 코드 검색 설계

2026년 12월 4일. 공개된 **제작사 문서와 공개 소스**를 quanta-lexical-engine 코드와 대조했다. 이 문서는 구현 방식의 참조 기준이다. Blackbird와 Google Code Search의 내부 코드·설치본은 공개 자료만으로 검증할 수 없으며, 아래의 성능·내구성 비교는 실행하지 않았다(`NOT_RUN`). quanta-lexical-engine의 현재 구현과 브랜치 수용 경계는 [기존 코드 감사](../../plans/nov-24-native-enhancement/branch-query-audit.md)에 연결한다.

## 공개 근거와 적용 범위

| 기준 | 공개 자료에서 확인한 설계·기능 | 확인할 수 없는 부분 |
| --- | --- | --- |
| **GitHub Blackbird** | Rust 코드 검색 엔진. Git blob ID로 본문을 분산·중복 제거하고, 경로·브랜치·저장소 위치 메타데이터를 트리와 delta로 표현한다. Git push 이벤트→crawler→Kafka→shard 색인, 작은 인덱스의 compaction, commit 단위 결과 일관성을 설명한다. 정렬된 posting iterator를 교집합·합집합으로 소비하고 regex를 n-gram 질의로 낮춘다. [설계 공개](https://github.blog/engineering/architecture-optimization/the-technology-behind-githubs-new-code-search/) | 색인·게시·복구의 내부 소스, 현행 운영 지연·쓰기량·비용, 모든 Git ref에 대한 제품 검색 계약은 공개 설계 글만으로 확인할 수 없다. 2023년 베타 규모 수치를 현재 성능으로 전용할 수 없다. |
| **Google Code Search** | Piper 이력 인덱스의 sparse n-gram, 검색·랭킹의 별도 최적화, 작은 workspace delta의 별도 brute-force 검색을 설명한다. 변경본은 첫 요청에 로드하고 파일 변경을 따라 갱신하며, 미변경 파일은 동기화된 repository 상태의 이력 인덱스를 검색한다. [Google 엔지니어링 책, 17장](https://abseil.io/resources/swe-book/html/ch17.html) | 내부 소스·운영 프로필이 없다. 이력 압축 자원 증가 약 2.5배는 Piper/Google 자료의 관측치이며 Git DAG나 quanta-lexical-engine의 예상치가 아니다. |
| **Tantivy 0.22.1** | `add_document`, `delete_term`, `commit`, segment `merge`와 GC가 있다. `commit`은 변경을 게시·지속화하고, reader는 자동 지연 reload 또는 명시적 reload로 새 커밋을 본다. 같은 `Searcher`는 일관된 segment 집합을 읽는다. [IndexWriter](https://docs.rs/tantivy/0.22.1/tantivy/indexer/struct.IndexWriter.html) · [IndexReader](https://docs.rs/tantivy/0.22.1/tantivy/struct.IndexReader.html) | 일반 목적 검색 라이브러리가 Git ref, 저장소 ACL, Source cut, 브랜치 공유, 코드 DSL의 제품 계약을 자체 제공한다고 볼 근거는 없다. 이는 통합 계층에서 결정한다. |
| **Lucene** | `DirectoryReader.openIfChanged(oldReader, writer)`로 미커밋 변경을 읽는 near-real-time 경로가 있다. 문서에는 가시성 지연 보장이 없고 reader 재개방·삭제 적용·segment warming의 자원 비용이 명시돼 있다. [DirectoryReader API](https://lucene.apache.org/core/10_4_0/core/org/apache/lucene/index/DirectoryReader.html) | 이 NRT 경로는 커밋 ACK 후 재시작 내구성을 입증하는 경로가 아니다. Lucene 자체의 Git 브랜치 검색 기능이라고 해석하면 안 된다. |
| **Livegrep** | `codesearch`가 설정한 저장소에서 인덱스를 만들며, 디스크의 독립 인덱스 파일을 생성·재사용할 수 있다. GitHub reindex 도구로 선택 저장소를 다시 색인한다. [프로젝트 README](https://github.com/livegrep/livegrep/blob/main/README.md) | README의 reindex 절차는 한 파일 수정에 비례하는 지속 증분 게시·브랜치 오버레이 계약을 증명하지 않는다. 비교 시 정적 색인/재색인 대조군으로 쓴다. |

### GitHub Blackbird의 본문 신원과 위치·가시성

공개 설계에서 같은 Git blob은 한 번 색인하고, 그 blob이 나타나는 경로·브랜치·저장소를 별도 메타데이터로 관리한다. 저장소 전체가 변하는 중에도 질의는 처리된 commit 하나의 일관된 상태를 본다. 신호가 약한 짧은 문자열의 posting 폭을 줄이려고 sparse gram을 도입했다고 설명한다. 이것은 quanta-lexical-engine의 객체 CAS와 정확 뷰에 직접 대응되는 *설계 질문*이다. 동일 본문 재사용이 되더라도 경로 필터·언어·ACL·브랜치별 랭킹 문맥은 target commit에 따라 달라질 수 있다. [Blackbird 색인·조회 설계](https://github.blog/engineering/architecture-optimization/the-technology-behind-githubs-new-code-search/)

quanta-lexical-engine은 불변 객체와 `ViewRef`의 정확 cut, Catalog 게시 트랜잭션을 갖는다. 현재 확인된 제품 경로에는 여러 활성 Git ref를 동일 본문·posting에 연결하는 membership과 ref→commit 권위가 없다. 그러므로 블롭 물리 재사용만으로 브랜치 증분 비용을 해결했다고 판정하지 않는다. Blackbird식 blob 분산도 지금 당장 도입할 요구가 아니다. 먼저 단일 저장소의 두 브랜치에서 동일 본문·다른 경로의 결과와 신규 색인 바이트를 검사하고, 다중 저장소 분산이 실제 병목일 때 shard 경계를 결정한다. [Native 브랜치 경계](../../plans/nov-24-native-enhancement/branch-query-audit.md#브랜치-커밋-미저장-편집)

### Google Code Search의 지속 이력과 작은 작업공간 변경분

Google의 공개 설명은 새 workspace 변경분을 별도 머신에 로드해 작은 집합으로 검색하고, 변경 없는 문서는 workspace가 동기화한 repository 상태의 이력 인덱스에서 찾는다. 이 설계에서 가져올 계약은 **base cut + 변경·삭제 마스크를 한 논리 트리로 검색**하는 것이다. Native에는 이미 프로세스 로컬 editor overlay가 있지만 16세션·256문서·문서 1 MiB·총 16 MiB 제한과 재시작 후 재제출 계약이 있다. 작은 미저장 편집에 맞고, Git feature branch의 독립 head·영속 이력을 대신하지는 않는다. [Google workspace 설계](https://abseil.io/resources/swe-book/html/ch17.html) · [Native overlay 코드](../../../crates/quanta-index-searchd-runtime/src/native_overlay.rs) · [Native 경계](../../plans/nov-24-native-enhancement/branch-query-audit.md#브랜치-커밋-미저장-편집)

Google의 sparse n-gram 전환은 디스크/flash 접근에서 posting 수와 크기의 교환 관계를 보여준다. quanta-lexical-engine의 후보 앵커가 흔한 짧은 질의·regex에서 실제로 많은 원문 검증을 유발할 때만 위치 정보나 sparse gram을 시험한다. 추가 index 크기, PATCH 쓰기, 압축, query p95를 함께 재야 한다. Google이 보고한 효율 수치를 Native 예상 개선율로 쓰지 않는다. [Google 색인 설계](https://abseil.io/resources/swe-book/html/ch17.html) · [Native 후보 감사](../../plans/nov-24-native-enhancement/branch-query-audit.md#경쟁-기준과-검증-순서)

### Tantivy와 Lucene의 증분·가시성·내구성

Tantivy 0.22.1은 추가·삭제·commit·merge를 제공한다. `IndexWriter.commit()`으로 문서를 지속화하고 `IndexReader`는 자동 지연 reload 또는 명시적 reload에서 그 커밋을 본다. Lucene의 writer 기반 NRT reader는 commit 전 변경까지 볼 수 있다. 재시작 내구성의 측정 경계는 commit이다. [Tantivy writer](https://docs.rs/tantivy/0.22.1/tantivy/indexer/struct.IndexWriter.html#method.commit) · [Tantivy reader](https://docs.rs/tantivy/0.22.1/tantivy/struct.IndexReader.html#method.reload) · [Lucene NRT API](https://lucene.apache.org/core/10_4_0/core/org/apache/lucene/index/DirectoryReader.html)

구 Quanta `d8a490565e6f`에는 세대 clone intent 기록·재개와 변경 없는 파일의 hard link 재사용이 있었다. 삭제가 걸린 segment는 merge 과정에서 다시 쓰인다. Native와의 교체 비교에는 라이브러리 API뿐 아니라 이 세대 재사용·게시 비용도 기준에 포함한다. [구 Quanta 세대 재사용](https://github.com/josongmin/quanta-index/blob/d8a490565e6f9997c6a6cc0c87f92867ea7e9eb1/crates/quanta-index-lexical/src/generation_dir.rs#L221) · [세그먼트 병합](https://github.com/josongmin/quanta-index/blob/d8a490565e6f9997c6a6cc0c87f92867ea7e9eb1/crates/quanta-index-lexical/src/adapter.rs#L441) · [clone intent 재개](https://github.com/josongmin/quanta-index/blob/d8a490565e6f9997c6a6cc0c87f92867ea7e9eb1/crates/quanta-index-lexical/src/adapter.rs#L563)

엔진 비교에서 분리해야 할 시계는 `변경 감지→Source 공급`, `Source→색인·게시 ACK`, `ACK→새 reader 가시성`, `ACK→강제 종료 후 재시작`이다. quanta-lexical-engine의 Catalog 트랜잭션이 Source 리비전·검색 뷰·게시 결과를 묶는다는 코드는 확인됐다. 이 장점은 설치본의 경계별 강제 종료, 오래된 reader pin, 반복 operation 재시도로 검증되어야 한다. 단일 파일 PATCH의 물리 쓰기량도 Tantivy의 segment add/delete/merge와 같은 조건으로 측정해야 한다. [Native 게시](../../../crates/quanta-index-catalog/src/native/authority.rs) · [Native DELTA 비용 감사](../../plans/nov-24-native-enhancement/branch-query-audit.md#경쟁-기준과-검증-순서)

### Livegrep 정적 색인 대조군

Livegrep의 디스크 인덱스는 재시작 읽기와 대량 조회의 정적 기준으로 유용하다. reindex helper가 있다는 사실만으로 변경 단위 색인, atomic branch cut, editor overlay가 성립하지는 않는다. 실제 비교에서는 동일 Git tree를 색인한 뒤 regex·경로·파일 건수를 확인하고, 새 커밋 반영 비용은 별도로 잰다. [Livegrep README](https://github.com/livegrep/livegrep/blob/main/README.md)

## quanta-lexical-engine에 필요한 결정과 검증

1. **브랜치 신원과 공유.** `ref`의 가변 포인터와 불변 commit/Source cut을 분리하고, 게시 시점의 ref→commit·인덱싱 정책·manifest를 기록한다. 브랜치 root는 공통 base를 공유하되 교체·삭제 경로를 후보 선택 전에 가린다. 동일 blob의 새 경로·언어·ACL과 강제 push를 포함한 독립 `git ls-tree` FULL 정답이 필요하다. Blackbird는 blob/위치 분리의 참조, Google은 작은 변경분 합성의 참조다. [Blackbird](https://github.blog/engineering/architecture-optimization/the-technology-behind-githubs-new-code-search/) · [Google](https://abseil.io/resources/swe-book/html/ch17.html) · [Native 설계·합격 조건](../../plans/nov-24-native-enhancement/branch-query-audit.md#권장-구조와-확장성)
2. **검색 최신성과 게시.** 입력 공급, 색인, 새 reader 노출, 재시작 내구성의 시간을 각각 기록한다. `SIGKILL`을 객체 설치 전후와 Catalog commit 전후, ACK 전후에 놓고 기존 pin과 재시도를 확인한다. Lucene NRT와 Tantivy 자동 reload는 다른 가시성 계약이므로 같은 “실시간” 숫자로 합치지 않는다. [Tantivy](https://docs.rs/tantivy/0.22.1/tantivy/struct.IndexReader.html) · [Lucene](https://lucene.apache.org/core/10_4_0/core/org/apache/lucene/index/DirectoryReader.html) · [Native 검증](../../plans/nov-24-native-enhancement/branch-query-audit.md#합격-증거)
3. **질의 비용.** 흔한 짧은 용어, 선택적 문자열, 고정 문자열 없는 regex, 넓은 `NOT`, 파일 수를 키운 랭킹·페이지를 별도 측정한다. 정확 건수·첫 페이지·전수 occurrence는 다른 성능 목표다. sparse/위치 gram은 원문 검증과 posting I/O를 실제로 줄이는 경우에만 채택한다. [Blackbird 조회](https://github.blog/engineering/architecture-optimization/the-technology-behind-githubs-new-code-search/) · [Google n-gram](https://abseil.io/resources/swe-book/html/ch17.html) · [Native 현재 한계](../../plans/nov-24-native-enhancement/branch-query-audit.md#경쟁-기준과-검증-순서)
4. **DSL과 결과 계약.** GitHub의 공개 코드 검색 문법은 Boolean, regex, `repo:`, `path:`, `language:`, `symbol:`을 제공한다. quanta-lexical-engine은 지원하는 구문만 parser·CLI·SDK에서 일치시켜 실행하고, `repo@rev`·branch/diff·symbol의 미구현 범위는 typed 거절과 별도 수용 테스트로 다룬다. 결과 필터·권한은 랭킹과 건수 계산 전에 적용한다. [GitHub 구문](https://docs.github.com/en/search-github/github-code-search/understanding-github-code-search-syntax) · [Native DSL 감사](../../plans/nov-24-native-enhancement/branch-query-audit.md#엔진과-제품-dsl-범위)

**판정:** 공개 설계·API 확인 `VERIFIED`. 이 문서의 타 엔진 대비 실측 우위, 분산 확장성, 엔진의 branch 공유 출하, 최종 설치본 장애 복구는 `NOT_RUN` 또는 별도 미수용 계약이다. 상대 우위는 같은 corpus·리비전·결과·상한·머신에서 정확성 통과 후 쓰기 바이트, 가시성 p95/p99, 디스크·메모리, 결과 완결성을 함께 측정해야 한다.
