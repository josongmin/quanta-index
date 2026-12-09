# Zoekt 엔진과 Sourcegraph 검색 제품 감사

2026-12-04 기준. Zoekt 구현 판단은 upstream `d3b208e5cdb0eb319522b29b777a8bd14905731d`의 소스와 공식 설계 문서에 한정한다. Sourcegraph 제품 계약은 별도의 현재 공식 문서를 기준으로 한다. 로컬 비교 기준 `b55ce727df8cfbed76b8a1420445fd0cf93f3256`과 현재 upstream은 서로 다른 입력이다. 이 문서는 소스 및 문서 감사 `VERIFIED`이며, 해당 커밋을 빌드하거나 장애 주입한 결과는 `NOT_RUN`이다. [upstream 커밋](https://github.com/sourcegraph/zoekt/tree/d3b208e5cdb0eb319522b29b777a8bd14905731d) · [로컬 V02 비교 기록](../../plans/nov-24-native-enhancement/tickets/V02-zoekt-comparison.md)

## Zoekt 엔진 구현

### Git 증분과 색인 단위

`zoekt-git-index -delta`는 이전 색인에 기록된 각 브랜치의 커밋 트리와 현재 트리를 `DiffTreeWithOptions`로 비교한다. 변경된 경로와 blob 해시를 모으고, 삭제 또는 수정된 옛 경로는 현재의 다른 브랜치에 남아 있는 버전까지 다시 추가한다. 같은 경로와 blob을 공유하는 브랜치는 한 번만 저장할 수 있다. `DetectRenames: false`이므로 rename은 삭제와 추가로 처리된다. 증분 입력 단위는 Git 커밋이다. [Git delta 준비](https://github.com/sourcegraph/zoekt/blob/d3b208e5cdb0eb319522b29b777a8bd14905731d/gitindex/index.go#L1017-L1235)

delta 준비 오류는 normal build로 돌아간다. 기존 shard가 없거나 compound shard에 저장됐거나, 브랜치 이름 집합 또는 색인 옵션이 달라졌거나, submodule 또는 `.sourcegraph/ignore` 변경을 처리해야 하면 이 경로를 탈 수 있다. shard 수 임계치도 FULL fallback을 유발한다. 따라서 `-delta`는 모든 편집에서 작은 쓰기 비용을 보증하지 않는다. Sourcegraph indexserver에서는 repository allowlist에 들어간 저장소에 `UseDelta`를 설정하며, 동등한 최신 상태는 증분 재색인을 생략한다. 이 소스 사실을 모든 Sourcegraph 설치의 delta 기본값으로 일반화할 수 없다. [delta fallback](https://github.com/sourcegraph/zoekt/blob/d3b208e5cdb0eb319522b29b777a8bd14905731d/gitindex/index.go#L678-L694) · [delta 제한](https://github.com/sourcegraph/zoekt/blob/d3b208e5cdb0eb319522b29b777a8bd14905731d/gitindex/index.go#L1017-L1081) · [indexserver 선택](https://github.com/sourcegraph/zoekt/blob/d3b208e5cdb0eb319522b29b777a8bd14905731d/cmd/zoekt-sourcegraph-indexserver/main.go#L653-L680)

Zoekt builder는 새 delta shard를 쌓고 옛 shard마다 변경 경로 tombstone 및 브랜치 커밋 정보를 담은 metadata sidecar를 갱신한다. 새 shard 파일과 metadata 파일은 임시 파일에서 최종 경로로 순서대로 rename되고, 새 데이터가 metadata보다 먼저 게시된다. `Finish` 주석은 게시 실패 시 재시도 전까지 구 shard와 신 shard가 섞일 수 있다고 명시한다. 즉 개별 파일 rename과 재시도 가능성이 저장소 전체의 단일 원자적 검색 뷰를 증명하지는 않는다. 이 경계의 실제 질의 결과와 전원 손실 내구성은 이 감사에서 실행 검증하지 않았다. [builder 게시](https://github.com/sourcegraph/zoekt/blob/d3b208e5cdb0eb319522b29b777a8bd14905731d/index/builder.go#L750-L935)

색인 갱신 지연은 별도의 운영 조건이다. Sourcegraph 공식 문서는 기본 브랜치를 색인하며 최신 커밋보다 뒤처질 수 있고 저장소 수와 색인 자원에 따라 지연이 변한다고 설명한다. 따라서 Zoekt가 Git tree delta를 지원한다는 사실만으로 제품의 실시간 증분성을 주장할 수 없다. [Sourcegraph 색인 설정](https://sourcegraph.com/docs/code-search/configuration)

### 검색 자료구조와 실행

Zoekt는 파일 본문과 경로에 위치가 있는 trigram posting을 만든다. 리터럴에서 빈도가 낮은 trigram을 골라 가능한 한 겹침을 줄이고, 위치 간격으로 후보를 좁힌다. 정규식은 추출 가능한 리터럴 원자를 먼저 검색하고 남은 후보에서 원 정규식을 검사한다. 이 설계상 원자 추출이 약한 패턴은 후보 축소 효과가 작을 수 있다. shard는 mmap 가능한 파일이고 본문·경로·posting·브랜치 mask·metadata를 포함한다. [설계 문서](https://github.com/sourcegraph/zoekt/blob/d3b208e5cdb0eb319522b29b777a8bd14905731d/doc/design.md) · [선택 trigram 구현](https://github.com/sourcegraph/zoekt/blob/d3b208e5cdb0eb319522b29b777a8bd14905731d/index/indexdata.go#L353-L385)

파일 blob의 branch bitmask가 같은 내용을 여러 브랜치에서 공유하고 서로 다른 버전만 추가 저장한다. 이 dedup은 공통 base를 지닌 브랜치 검색에 적합하다. Sourcegraph의 브랜치 색인 설정은 현재 문서에서 실험 기능이며 저장소당 최대 64개 브랜치를 명시한다. 고유 문서 수에 따라 index가 증가하고 브랜치를 추가할수록 CPU·메모리 요구가 늘어난다. 임의 개수의 브랜치를 무료로 얹는 구조는 아니다. [Zoekt 브랜치 설계](https://github.com/sourcegraph/zoekt/blob/d3b208e5cdb0eb319522b29b777a8bd14905731d/doc/design.md#branches) · [Sourcegraph 다중 브랜치 설정](https://sourcegraph.com/docs/code-search/configuration)

Zoekt API는 shard·전체 match 수, wall time, 표시 문서·match 수 및 stream flush 시간을 선택하는 필드와 `StreamSearch`를 제공한다. 반환 한도와 검색 비용 한도는 정확성 판정에서 구분해야 한다. 예를 들어 제한으로 끝난 결과를 전체 hit set의 정답으로 해석할 수 없다. 이 감사에서는 제품 UI의 실제 부분 결과 표기까지 검증하지 않았다. [SearchOptions와 Streamer](https://github.com/sourcegraph/zoekt/blob/d3b208e5cdb0eb319522b29b777a8bd14905731d/api.go#L1040-L1218)

## Sourcegraph 제품 기능

Sourcegraph는 기본 브랜치 색인 조회와 색인되지 않은 revision의 요청 시 검색을 조합한다. `index:only`는 색인된 revision만, `index:no`는 색인을 사용하지 않는 경로를 지정한다. 기본 색인은 1 MB 초과 파일, NUL을 포함한 바이너리, 고유 trigram 20,000개 초과 파일을 건너뛰고, 설정으로 일부 큰 파일을 예외 처리할 수 있다. 비색인 검색은 trigram 제한이 다르므로 같은 질의가 다른 파일 집합을 볼 수 있다. 범위와 누락 사유를 결과 계약에 포함해야 한다. [색인 및 제한](https://sourcegraph.com/docs/code-search/configuration) · [질의 문법](https://sourcegraph.com/docs/code-search/queries)

검색 DSL은 `repo:`·`file:`·`lang:`·`content:`·`case:`·`context:`·`rev:`·`type:`·`select:`·`count:`·`timeout:`과 불리언 조합을 제공한다. `repo:...@rev`는 branch, tag, commit, 여러 revision 또는 glob을 가리킬 수 있다. `type:diff`는 커밋 변경 내용, `type:commit`은 커밋 메시지를 찾으며 추가·삭제 라인 선택도 가능하다. history 질의는 현재 파일의 브랜치 overlay 조회와 실행 경로가 다르고, 공식 문서도 저장소와 날짜로 범위를 좁히도록 권한다. `patterntype:structural`은 별도 실험 설정이 필요한 제품 기능이다. [질의 문법과 revision](https://sourcegraph.com/docs/code-search/queries) · [구조 검색 설정](https://sourcegraph.com/docs/code-search/configuration)

Search Context는 저장소와 선택적 revision의 이름 붙은 집합이며 사용자의 저장소 권한을 늘리지 않는다. Search Jobs는 사용자의 권한 아래 백그라운드에서 미색인 브랜치를 포함한 범위를 검색하고 결과를 내보내지만, symbol·repo 유형, `select:`, 구조 검색 등은 지원 범위에서 제외된다. `count:`를 잘못 넣으면 전체 검색을 끝냈더라도 revision별 결과가 잘릴 수 있다. Code Monitor와 저장 질의도 제품 계층의 후속 작업 기능이다. [Context와 Jobs](https://sourcegraph.com/docs/code-search) · [Code Monitor](https://sourcegraph.com/docs/code-monitoring)

대화형 검색은 Sourcegraph streaming API를 사용한다. API는 결과와 metadata 이벤트를 스트리밍하며 표시 제한과 `count:` 종료 기준을 따로 둔다. Repository permissions는 검색 결과에 적용된다. 검색 엔진의 low-level streaming API만으로 권한 필터, 사용자별 범위, 장기 작업의 완결성을 모두 제공한다고 해석해서는 안 된다. [스트리밍 API](https://sourcegraph.com/docs/api/stream-api) · [접근 범위](https://sourcegraph.com/docs/code-search)

Code Navigation은 별도 기능이다. 기본 탐색은 검색 기반 휴리스틱을 쓰고, 정확한 정의·참조는 언어 인덱서가 만든 SCIP 색인을 업로드해 강화한다. 웹 탐색은 정확한 데이터가 없을 때 검색 기반 결과로 돌아갈 수 있다. 따라서 코드 검색의 textual hit와 의미적 symbol identity 또는 cross-repository reference를 동일 기능으로 비교하면 안 된다. [Code Navigation](https://sourcegraph.com/docs/code-navigation) · [precise navigation 설정](https://sourcegraph.com/docs/code-navigation/precise-code-navigation)

대규모 운영에서는 Sourcegraph가 Zoekt replica 사이에 repository shard를 배분하고 replica 변경 시 재균형한다. Zoekt shard는 mmap과 page cache에 의존하므로 RAM과 디스크 I/O가 지연에 영향을 준다. 작은 shard의 compound merge는 shard당 오버헤드를 줄이지만, 위 delta 경로에서 compound shard는 FULL fallback 요인이다. 단일 monorepo도 여러 shard로 나뉠 수 있으며 Git의 파일 수에 비례하는 작업은 백그라운드에 둔다. 이는 분산 운영 설계에 관한 문서 근거이고, 특정 환경에서의 지연 상한은 아니다. [검색 성능과 scaling](https://sourcegraph.com/docs/self-hosted/deploy/search-performance) · [monorepo 운영](https://sourcegraph.com/docs/admin/monorepo)

## 로컬 비교 증거의 범위

로컬 V02는 고정 Zoekt `b55ce727df8cfbed76b8a1420445fd0cf93f3256`에서 etcd 1,421개 파일의 네 질의 파일 집합을 독립 `rg`와 비교한 정확성 결과만 기록한다. 같은 입력의 quanta-lexical-engine의 FULL은 SDK 60초 기한으로 검색 전에 실패했다. 따라서 이 증거는 quanta-lexical-engine과 Zoekt 간 FULL/DELTA 비용, 최신성, 게시 원자성, 장애 복구 또는 SOTA 우열을 판정하지 못한다. 그 비교의 입력·후보·원값 수용 조건은 V02가 소유한다. [V02 고정 비교](../../plans/nov-24-native-enhancement/tickets/V02-zoekt-comparison.md)
