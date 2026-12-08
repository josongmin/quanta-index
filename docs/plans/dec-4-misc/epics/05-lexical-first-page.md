# Native lexical 첫 페이지 · RCA와 실행 SSOT

2026-12-07 KST. RCA 기준은 Q `c3bd8a94e71f6b55bf7b45f85070da91f62a25eb`, tree `96ecff27f9a975168c4d28de0a60656cff3d7c19`다. ARM64 Linux J04 **21/21**은 이 기준의 공개 계약과 원 30초 질의 기한을 확인했다. 후속 구현과 검증은 [현재 실행](#dec07-first-page-physical-io)에 기록한다. [J04 중앙 실행](/private/tmp/qidx-remaining.baRiOI/j04-main-central.log) · [Q03 원장](../../nov-24-native-enhancement/tickets/Q03-regex-budget.md)

**문서 기준.** 이 문서가 Q 첫 페이지 성능의 판정·다음 작업·수용 기준을 소유한다. Q03·R16·09는 이전 실행과 의미 계약을, P01·P02·V02·07은 각 제품 수용 원장을 소유한다. Semantica E02는 실제 Q 소비 세 요청과 승인 공급을 추적한다.

**목표.** 첫 페이지에서 DF 증가에 따라 작은 파일을 반복해서 여는 비용을 줄인다. 공개 SDK·CLI는 동일 고정 뷰에서 정확한 `matched`, 순위·점수, repo·path, cursor와 완료 상태를 유지한다. 포맷이 필요하면 물리 ObjectStore 변경과 Layered 산출물 변경을 구분하고, 선택한 포맷의 재빌드·절체를 함께 검증한다. 봉인 이후 원본 객체의 손상 감지 시점을 바꾸는 안은 별도 제품 계약으로 판정한다.

## 재감사 판정

| 구분 | 확인한 상태 | 다음 판정 |
| --- | --- | --- |
| **구현·Q 합류 완료** | Q02 repo 지정 SDK/wire·인증된 owner prefix·외래 Source 격리, Literal anchor·필수 literal·넓은 질의 거절, Tree의 path grouping SourceRecord 재사용은 `c3bd8a94`에 있다. 중앙 ARM64 21/21 통과. Tree dense 페이지, Layered segment와 Source ref 배치, Storage stat을 Runtime에 전달하는 read broker도 이미 존재한다. | 동일 기능을 다시 구현할 이유가 없다. old selector는 신규 경계의 회귀 방어로 인수한다. |
| **설정·통합 검증** | daemon의 `layout` 생략 기본값은 TreeV1이다. LayeredV2는 명시 선택과 format `[77;16]` 검증이 이미 구현됐다. P01 보관 순위도 구현됐으며 설정의 `text_order_memory_bytes` 생략은 0으로 해석된다. 현재 승인 설치가 어떤 layout/캐시를 쓰는지는 새 증거가 필요하다. | 실제 설치의 profile·Text recipe·cache bytes를 readback한다. 현행 Layered의 read/write 비용과 P01의 첫·후속 split을 동일 Source에서 판정한 뒤 배포 설정 문제인지 판단한다. [layout 기본값](../../../../crates/quanta-index-searchd-runtime/src/native_product.rs#L605) · [layout 검증](../../../../crates/quanta-index-searchd-runtime/src/native_product.rs#L1898) · [캐시 설정](../../../../crates/quanta-index-searchd-runtime/src/native_product.rs#L1557) |
| **S/Q 소비 합류·공급** | S `3c07b3bba66f`의 ranked caller는 repo 지정 SDK를 사용한다. hosted Q 핀 `f08990c96ad7`의 SDK blob에는 이 메서드가 없고 Q 로컬 main에는 있다. 이 차이는 세대가 일치한 Q 제품 소비의 증거 공백이다. | 기존 T16이 승인 Q 리비전과 동일 locked graph를 공급하고, 기존 S 레인이 ranked 1·파일 Release 2건과 grant 반환을 판정한다. 이 통합 결과를 Q 첫 페이지 속도의 원인으로 쓰지 않는다. [S 호출](../../../../../semantica-codegraph-v2/packages/analysis/quanta-v2/crates/quanta-runtime/src/sdk/search_builder/index_owner_env_authority/source_only_ranked_text_session_v7.rs#L128) · [hosted 핀](../../../../../semantica-codegraph-v2/tools/ci/contracts/external-rust-workspaces-v1.toml#L19) |
| **구조적 비용** | Native term 경로는 후보 원문을 좁힌 뒤에도 무결성·DF를 위해 필요한 term 스트림을 끝까지 검증한다. Tree/Layered의 고유 SourceRecord 물리 open과 Native read broker의 opening/pin 재탐색이 코드에 남는다. 공유 dirty의 입력 UTF‑8 청구·Layered write 진단·repo Source export는 이 read 경로 수리가 아니다. | 최신 동일 입력으로 원인별 비용을 분해한 뒤 Storage 단건 재탐색 또는 canonical Source 물리 배치 중 지배 비용을 변경한다. |
| **측정 및 출시 입력** | J04 성공 로그는 공개 결과와 기한을 확인한다. 질의별 phase JSON과 물리 open 계수는 후속 A와 B에서 수거한다. P01 signed 비용·07/V03 공식 비교는 기존 승인 설치를 사용한다. V02 Native etcd FULL은 이전 게시 단계에서 막혔다. | V02 검색 비교 **NOT_RUN**. 승인된 릴리스 코호트·동일 코퍼스가 필요한 공식 비교는 **BLOCKED**. [현재 실행](#dec07-first-page-physical-io) |

<a id="dec07-first-page-physical-io"></a>

## 12월 7일 물리 읽기 구현과 중앙 수용

| 입력 | 변경 | 실행 상태 |
| --- | --- | --- |
| **A** `cbb533a15cf7f929ee5b1321b2fb04591a351606` · tree `3b239f72334f86c91d657db1f55e477fc34d4ba3` | 기존 lexical probe가 고른 동기 evaluator에서 물리 read를 계측한다. Namespace, shard/leaf 메타데이터, directory open, Native opening과 pin, leaf open, post-open 메타데이터, read/검증/decode의 시도·성공·경과 시간과 승인된 wire bytes를 기록한다. 첫 8질의 범위이며 Off일 때 이 계측용 시계를 읽지 않는다. | **3/3 VERIFIED · exit 0**, Nextest `38d8a3af-358e-4fbd-ad8e-a07acb21bb4c`. Core 단언과 두 공개 4,097파일 본문. 로컬 main에 합류했다. [A 실행](/private/tmp/qidx-remaining.baRiOI/q03-first-page-io-arm64-v5.log#L57) |
| **B** `531aac773c334673d5ff39c3e21fd34574791b59` · tree `9564f436dba905c8384dc9efb3b07263347cd4e2` | Linux Storage 메타데이터 확인을 받은 `native-objects/objects/<shard>` 부모의 세 컴포넌트를 성공한 `openat2` 한 번으로 조회한다. opening과 pin이 각각 현재 경로를 해석한다. `BENEATH\|NO_SYMLINKS`를 적용하고 실패 시 기존 컴포넌트 조회를 사용한다. Portable·공용 Native reader, leaf FD 확인, Catalog 보유, digest·EOF 및 포맷을 기존 경계에 둔다. | **27/27 VERIFIED · exit 0**, Nextest `bd262728-8ee6-4808-a88d-cf3a428a9569`. J04 21건, probe 1건, Runtime custody 5건. 로컬 main에 합류했다. 선행 `512d27cea`는 제품 루트 깊이와 불일치해 본문 전에 중단했다. [선행 중단](/private/tmp/qidx-remaining.baRiOI/q03-first-page-io-b-arm64.log) · [후계 실행](/private/tmp/qidx-remaining.baRiOI/q03-first-page-io-b-final-arm64.log#L57) |
| **C1** `561a280481fdd78514d9130694bdec5e683b06d9` · tree `fbdde4f2ad89a6858045f2e64845f99a7b9c8700` | Term cursor가 pinned Source map·digest·admission·repo를 검증한 현재 posting의 `SourceRecordOwner`를 경로 그룹에 넘긴다. 그룹은 같은 owner/ref를 확인하고 별도로 reverse path owner를 검증한다. 현재 posting당 한 decode lease를 사용하고 cursor를 전진할 때 해제한다. | **4/4 VERIFIED · exit 0**, Nextest `056756c1-cfad-495a-9e24-fb7ac07022a1`. 새 Layered Source 2회 읽기·reverse owner 거절, Tree 기존 회귀, Layered repo 격리, 공개 Layered 4,097파일을 수용했다. 로컬 main에 합류했다. [C1 실행](/private/tmp/qidx-remaining.baRiOI/q03-first-page-io-c1-arm64.log#L57) |

### 동결 A의 4,097파일 질의별 계수

| 공개 fixture의 질의 | LayeredV2 leaf / directory / evaluator | TreeV1 leaf / directory / evaluator |
| --- | ---: | ---: |
| 첫 Native `let select:path` | 13,091 / 78,546 / 5,524ms | 13,398 / 80,388 / 2,983ms |
| 첫 Native 희소+본문 predicate | 4,616 / 27,696 / 661ms | 8,998 / 53,988 / 1,633ms |
| 첫 순수 CodeSearch | 113 / 678 / 29.6ms | 114 / 684 / 30.5ms |

첫 `let select:path`의 directory open은 Layered 136ms, Tree 81ms였다. Layered의 candidate scan 약 5.44초 중 posting 단계는 약 1.11초다. 경로 그룹의 SourceRecord 재조회는 코드와 C1의 독립 read 횟수 단언에서 확인했다. 나머지 후보 순회의 세부 지연 귀속은 후속 분해가 필요하다. [Layered 원시 로그](/private/tmp/qidx-remaining.baRiOI/q03-first-page-io-arm64-v5.log#L86) · [Tree 원시 로그](/private/tmp/qidx-remaining.baRiOI/q03-first-page-io-arm64-v5.log#L112)

### 동결 B의 상위 디렉터리 조회

| 첫 질의 | LayeredV2 directory open A → B | TreeV1 directory open A → B |
| --- | ---: | ---: |
| Native `let select:path` | 78,546 → 26,182 | 80,388 → 26,796 |
| Native 희소+본문 predicate | 27,696 → 9,232 | 53,988 → 17,996 |
| CodeSearch | 678 → 226 | 684 → 228 |

두 레이아웃에서 leaf open·posting 횟수·wire bytes가 A와 같다. 첫 Native `let select:path`에서 directory open은 객체당 6회에서 2회로 감소했다. 같은 단회 진단의 B evaluator는 Layered 8,836ms, Tree 5,047ms로 A보다 높았다. 물리 조회 횟수와 전체 지연의 방향이 달랐으므로 실제 지연 효과는 release profile의 A/A와 반복 A/B에서 판정한다. [Layered B](/private/tmp/qidx-remaining.baRiOI/q03-first-page-io-b-final-arm64.log#L423) · [Tree B](/private/tmp/qidx-remaining.baRiOI/q03-first-page-io-b-final-arm64.log#L449)

### 동결 C1의 Layered 경로 그룹

첫 Native `let select:path`의 leaf open은 B **13,091 → C1 8,938**로 4,153회 줄었다. directory open은 B **26,182 → C1 17,876**, 승인 wire는 **5,802,676 → 4,257,136 B**다. 양쪽 모두 posting 호출 4,098회, 완전한 결과, 기존 top-K·BM25 비트 단언을 충족했다. 4,153은 전체 evaluator의 물리 계수 차이다. 객체 종류를 특정하는 별도 단언은 두 owner의 고정 fixture에서 SourceRecord get이 정확히 2회인지 확인한다. C1의 단회 evaluator는 4,975ms였다. [C1 물리 계수](/private/tmp/qidx-remaining.baRiOI/q03-first-page-io-c1-arm64.log#L124) · [B 대조](/private/tmp/qidx-remaining.baRiOI/q03-first-page-io-b-final-arm64.log#L423)

Tree·Layered의 Q03 수용 범위에서 B/C1은 완료했다. 정확한 posting·Source 계약이 남긴 물리 증가율과 지연 목표는 대규모와 승인 설치에서 다시 판정한다. C2의 저장 형식 선택은 그 결과에 결속한다.

`directory_open`은 성공한 디렉터리 FD 조회와 실패한 시도를 센다. Native opening과 pin에는 자기 안에서 실행한 directory open 시간이 포함된다. 승인된 wire bytes는 예산이 수용한 용량이다. 이 캡처에서 성공한 syscall 수를 실제 디스크 접근이나 지연 분포로 환산하지 않는다. FD/RSS high-water, cold/warm, 8,194·16,388 규모, 캐시·signed p95는 별도 검증 단계다.

### 중앙 실행 재현

A·B·C1은 기존 ARM64 Linux `test-workspace-lane`을 사용한다. `QUANTA_INDEX_NATIVE_WORK_DIAGNOSTICS_V1=1 ./scripts/cargow --lane test-workspace-lane nextest run --locked --offline --no-default-features --lib --test native_index_uds --run-ignored all --no-tests fail --no-fail-fast --test-threads 1 --success-output final`에 crate와 exact 선택식을 붙인다. A는 Core probe 단언과 공개 Tree·Layered, B는 기존 J04 21개와 Core probe·Runtime custody 5개다. C1은 Lexical/Runtime에서 아래 네 실명을 한 번 실행한다. 다른 선택자의 성공은 각각 해당 동결 입력에 귀속한다. [J04 21개 실명](/private/tmp/qidx-remaining.baRiOI/j04-main-central.log)

- `select_path_reuses_layered_source_and_checks_reverse_owner`
- `select_path_reuses_tree_source_and_checks_reverse_owner`
- `layered_keyword_scope_survives_missing_foreign_source`
- `sdk_text_over_large_layered_view_reads_only_literal_anchored_bodies`

## 후속 코드 감사

기준 Q `f94e4c7e1`의 코드 경로를 기존 A·B·C1 결과와 대조했다. 이후 코드 수리와 ARM64 회귀는 아래 실행 기록에 결속한다.

| 순서 | 확인한 경계 | 수리·검증 |
| --- | --- | --- |
| 1 · Q03 Lexical | 기준 코드에서는 작은 페이지에도 모든 경로를 보관하고 정렬했다. | **합류 완료.** 필수 페이지를 bounded heap으로 계산한다. [수리와 실행](#dec07-path-rank-remediation) |
| 2 · 기존 P01 | 4,097건의 exact 질의는 순위 보관 상한을 넘는다. | **정책 분리 및 경계 검증 완료.** 4,096건은 충분한 share에서 순위를 재사용하고 4,097건은 같은 결과를 재스캔한다. [순위 정책과 실행](#dec07-path-rank-remediation) |
| 3 · Q03 진단과 custody | C1의 8,938 leaf open에서 posting 단계의 SourceRecord decode는 4,097건이다. 나머지 open의 종류는 확인되지 않았다. C1은 최대 64개 term cursor 각각에 현재 head의 임시 Source grant를 유지할 수 있다. Linux 빠른 조회는 `ENOSYS`를 기억한다. `EPERM` 등은 시도 후 기존 walk로 돌아가므로 fallback 환경의 실패 syscall 계수가 별도로 필요하다. | `SourceRecord`, owner map, reverse path map, posting/segment의 물리 open과 그룹/정렬 단계를 같은 질의에서 분리한다. 저메모리·다중 term·repo 지정·취소에서 grant 반환을 단언한다. 기존 Runtime 회귀에 실제 제품 깊이의 root-lock 교체와 실패 syscall의 typed fallback을 더한다. 먼저 정상과 차단 환경의 실제 시도 수를 확인한 뒤 capability 캐시 범위를 정한다. [C1 원시 결과](/private/tmp/qidx-remaining.baRiOI/q03-first-page-io-c1-arm64.log#L124) · [cursor custody](../../../../crates/quanta-index-lexical/src/native/text_segment/read/read_v2.rs#L1032) · [Linux fallback](../../../../crates/quanta-index-searchd-runtime/src/publication_file_capacity.rs#L1618) |

검증은 기존 중앙 레인을 사용한다. unsigned 비교는 위 코드 경계와 첫 페이지·후속 페이지의 물리 계수를 판정한다. 현행 Core 진단 모듈과 cargo-modules baseline, Runtime의 non-Linux 분기는 현재 ARM64 본문의 범위 밖이었다. `just rust-public-api`, `just rust-cargo-modules`와 non-Linux 좁은 빌드가 남는다. 동일 Source와 release 프로필의 승인 설치 p95는 SDK 왕복을 포함하며 기존 P01·07/V03에 귀속한다. canonical pack과 새 저장 포맷은 정렬·메모리·설정 비용을 떼어낸 뒤 남은 객체 접근이 목표를 지배할 때 판정한다.

<a id="dec07-path-rank-remediation"></a>

### 실행 결정 · 필수 페이지 결과와 선택 순위 보관

**12월 7일 KST · 코드 수리 완료.** 최종 코드 Q `041f063fb169276cf43d650db2a2df47d202c80d` · tree `34932e37dfe7a02cf4aed1c8724597c12d30ca16`를 로컬 main에 fast-forward했다. 기존 ARM64 Linux `test-workspace-lane`에서 **24 시작·24 통과 VERIFIED · exit 0**, Nextest `383ec99c-69a3-430b-a16f-ee75641b99b5`. 같은 clean 소스의 Preview 재오픈 exact는 **1 시작·1 통과 VERIFIED · exit 0**, Nextest `7d5c9ec3-a068-41f4-bcc7-f5d41c547d59`다. 두 실행의 전후 HEAD·tree가 일치한다. [최종 24개 실명 및 본문](/private/tmp/qidx-remaining.baRiOI/q03-path-rank-041f063fb-arm64.log#L57) · [Preview 본문](/private/tmp/qidx-remaining.baRiOI/q03-path-rank-041f063fb-preview-arm64.log#L21)

**후계 이력.** 1차 Q `8b277c28a7bc6653dfdd2c8d4913dc9b2b8c116f` · tree `286a8974868ba69a3422d7069f3b743d56dc899e`는 같은 레인에서 **19/19 VERIFIED · exit 0**, Nextest `2619e20f-2ef9-4838-a9cd-21814089db0d`다. `ff2f17f02`는 Preview 콜백이 결과의 빌림을 끝내기 전에 결과를 이동하는 `E0505`가 관측됐다. 최종본으로 교체하면서 본문 시작 전 종료했다(exit 143). 최종 코드는 콜백과 결과를 투영 클로저 안에 두고, 필수 CodeSearch 발췌 이후에만 선택 정렬을 실행한다. 합류 때 공유 파일의 기존 I01 UTF-8 작업 hunk를 작업 트리에 보존했다. [1차 중앙 로그](/private/tmp/qidx-remaining.baRiOI/q03-path-rank-8b277c28a-arm64.log#L57) · [E0505 진단](/private/tmp/qidx-remaining.baRiOI/q03-path-rank-ff2f17f02-arm64.log#L50)

**RCA.** 기준 Q `f94e4c7e1`의 `search_content_with_overlay_inner` 경로 분기는 캐시 모드와 상관없이 `PathGroupAccumulator`에 검증된 모든 결과를 보관한다. `finish`는 그룹 전체의 인덱스를 만들고 정렬한 뒤 비교 비용을 청구하며, 그 이후에만 세션 순위 캡처를 시도한다. 따라서 최초 retained 요청에서 share가 부족하거나 4,097번째 행에서 캡처가 폐기되면, 이미 전체 그룹 메모리와 정렬 비용을 사용한 뒤 다음 페이지도 재스캔한다. 제품 설정에서 share를 생략하면 0이다. 기존 Lexical `rank_order_capture_is_dropped_above_its_bound`가 4,097건 반환과 순위 폐기를 명시적으로 단언한다. [Runtime의 모드 선택](../../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport/page.rs#L52) · [4,097건 Lexical 회귀](../../../../crates/quanta-index-lexical/src/native/text/tests/path_contains.rs#L598) · [제품 기본값](../../../../crates/quanta-index-searchd-runtime/src/native_product.rs#L1558)

1. **Q03에서 필수 페이지를 스트리밍한다.** 기존 merge loop가 같은 owner의 body·path hit를 먼저 결합하고, pinned reverse map이 정확한 `(repo,path)`를 단일 owner에 결속한다. 이 증거를 가진 durable row만 순위기에 넘긴다. producer에서 owner 단조 증가와 path docs 상한을 확인하고, 순위기는 기존 `compare_native_text_path_rank_v1`로 비교 전에 작업량을 청구하는 bounded heap을 사용한다. 전체 `matched`, 커서와 같은 행의 존재 및 커서 뒤 `remaining`을 스트리밍으로 세고 최대 K개만 유지한다. anchor가 없으면 기존 오류를 반환한다. 공개 결과는 모든 입력의 EOF/DF 및 reverse owner 검증이 끝난 뒤 발행한다. 시간·메모리 차수는 순위 단계에 한정해 `O(N log K)`·`O(K)`다. 전체 posting 검증은 여전히 입력에 비례한다. [owner merge](../../../../crates/quanta-index-lexical/src/native/text_query.rs#L3089) · [reverse map](../../../../crates/quanta-index-core/src/index/source_paths.rs#L17) · [공개 비교자](../../../../crates/quanta-index-contract/src/native_protocol/read_session/ranking.rs#L11)
2. **Q03와 P01의 접점에서 보관을 선택 작업으로 분리한다.** 필수 heap은 캐시 0·양수 양쪽에서 사용한다. 후계 RCA에서 키만 회수하면 직접 호출의 순위 엔트리 grant가 살아 있고, 별도 작업 원장의 정렬이 요청의 작업량 계측을 우회하는 것을 확인했다. 순위 엔트리와 인증 경로 키를 한 회수 가능 슬롯에 넣고 Source 조회와 최종 페이지 projection까지 유지한다. retained Runtime 경로에서는 실행 단계 사이의 수명을 retained grant로 결속해 CodeSearch 발췌와 응답 할당까지 같은 슬롯을 유지한다. 메모리 거절은 슬롯 전체를 해제하고 필수 할당을 재시도한다. 모든 필수 응답 작업이 끝난 뒤 완전한 순위만 기존 Interactive 승인을 받아 원 요청의 남은 작업량에서 비교 비용을 청구하며 정렬한다. Interactive 여유나 로컬 작업량이 부족하면 캐시를 포기하고 필수 페이지는 반환한다. 기한·취소·무결성·원장 오류는 기존 typed 오류로 전달한다. P01 Runtime은 기존 view/instance/query/repo/투영 키와 member artifact를 사용하고 성공한 전수 스캔에서 생성된 순위만 보관한다.
3. **P01은 후보 상한과 캐시 정책을 분리한다.** Source predicate 4,096 한도와 기존 배포 기본값을 유지하고, 큰 순위를 제품에서 수용할 때만 별도 행·per-order bytes 정책을 기존 전체 Interactive share 검증과 묶어 도입한다. 상수를 올리면 테스트 기본 share와 daemon 최대 설정 검증도 같이 커지는 현재 의존성을 제거한다. 초기에는 기존 complete order 의미를 유지한다. 상위 일부만 보관하는 모델은 초기 몇 페이지의 반복이 제품 요구일 때에만 추가한다. 그 경우 전수 스캔의 정확한 total과 coverage를 명시하고 page/anchor가 coverage 밖이면 기존 exact 재스캔으로 연결한다. [share 검증](../../../../crates/quanta-index-searchd-runtime/src/native_read_sessions.rs#L204) · [cached path projection](../../../../crates/quanta-index-lexical/src/native/text_reader.rs#L791)

**검증 범위.** Lexical은 동점·동일 경로의 다른 repo, 정확한 anchor와 부재 anchor, owner·문서 상한, reverse owner·늦게 발견한 비선택 posting 손상, SourceRecord 재사용과 CodeSearch witness를 확인했다. 공개 Preview exact는 재오픈 후 순위·Source 좌표가 동일함을 확인했다. P01은 기존 `page_reuse`의 22·86건 owner/CodeSearch 경로 오라클을 사용해, 별도 4,096·4,097 pinned view마다 cache 0·충분 설정의 Native `alpha select:path` 첫 페이지·같은 첫 페이지·다음 페이지를 비교한다. 동일 내용으로 만든 경로 순서 골든, `matched`, `remaining`, page/cursor bytes와 rank share를 단언한다. 4,096의 반복·다음 페이지에서는 posting 호출 0회, 4,097에서는 순위 점유 0과 전체 재스캔을 확인했다. 별도 fixture에서 부족한 세션 share, 직접 호출의 메모리 회수, retained grant 수명과 정렬 작업량 거절을 검증했다. SDK CodeSearch 회귀는 같은 Source cut에서 캐시 0으로 계측한 정확한 요청 bytes 한도에서도 응답·발췌와 작업량이 동일하며 rank share가 0임을 확인했다. 기존 100·1,000 heavy `page_cost`는 owner 페이지 검증이다. 승인 설치에서의 지연 분포와 더 큰 코퍼스의 비용은 아래 제품 수용 조건에서 판정한다. [retained path 오라클](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/page_reuse.rs#L379) · [owner cost](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/page_cost.rs#L119)

### 후속 수리 · Top-K 교체와 Layered Source 인증

- **Top-K 교체.** 기존 순위기는 비교로 폐기가 확정된 최악 행의 경로·저장소 grant를 보유한 채 더 좋은 행의 grant를 예약했다. 결과 K개와 응답 배열에는 충분한 한도에서 교체 중 `ResourceLimited`가 발생했다. 기존 교체를 복원한 RED `5b40600ab`의 본문은 의도대로 **0/1 FAILED · exit 100**, Nextest `9c013845-b305-48ee-92c8-0bd73f4ef499`다. 최악 키를 먼저 반환한 GREEN `c1587e8a8`은 **1/1 VERIFIED · exit 0**, Nextest `454569df-a87f-4a99-b951-a282eaf829d3`이다. K=2에서 두 번 교체한 최종 owner와 grant 반환 0을 단언했다. `c1587e8a8`을 로컬 main에 합류했다. [RED](/private/tmp/qidx-remaining.baRiOI/q03-top-k-heap-red-arm64.log#L108) · [GREEN](/private/tmp/qidx-remaining.baRiOI/q03-top-k-heap-green-fresh-arm64.log#L28)
- **실행 소스 결속.** GREEN 첫 시도에서 공유 ARM64 캐시의 고정 소스 경로와 mtime이 겹쳐 변경 전 바이너리를 재사용했다. 이 시도에서 실제 본문은 실패했고 코드 검증에는 사용하지 않았다. 격리 파일의 바이트·Git 지문을 유지한 채 대상 mtime을 갱신해 Cargo의 변경 감지와 Lexical 재컴파일을 확인한 실행을 인수한다. [첫 GREEN 시도](/private/tmp/qidx-remaining.baRiOI/q03-top-k-heap-green-arm64.log#L18) · [Cargo freshness 진단](/private/tmp/qidx-remaining.baRiOI/q03-top-k-heap-green-fresh-arm64.log#L19)
- **LayeredV2 Source 읽기.** unscoped 경로 질의에서 기존 term cursor는 같은 owner의 SourceRecord를 term마다 읽고 각 head의 임시 grant를 유지했다. pinned owner/ref·occurrence·DF는 term producer에 남기고, 같은 owner가 합류할 때 SourceRecord를 한 번 인증한다. 비매칭 owner도 순서대로 인증하며, 이미 인증된 path/census record를 쓸 때는 body term의 입장 규약을 유지한다. 결과에 뽑은 경로는 reverse owner를 확인한다. Tree·V1과 repository scope는 기존 경계를 사용한다. 최초 후보 `dab7bc942`는 커서 래퍼·Tree 연결의 컴파일 오류로 **FAILED · exit 101 · 본문 0건**이었다. 레이아웃별 연결을 수리한 `f0946c97c` · tree `6992df3c11caac447aa3ae54023c45a165f8f174`에서 Lexical **2/2 VERIFIED · exit 0**, Nextest `418e8f4c-cc10-4c89-92dd-233e8068b71a`를 확인했다. 두 owner가 같은 두 term에 걸리는 fixture에서 Source read 2회, 비매칭 Source 손상 거절, path posting으로도 일치하는 Excluded Source의 본문 term 거절을 확인했다. 같은 소스의 Runtime repo scope exact는 **1/1 VERIFIED · exit 0**, Nextest `a5414949-a83b-424b-8542-4d1be8454039`다. `f0946c97c`를 로컬 main에 합류하고 공유 Lexical 파일 두 개에 있던 I01 및 게시 관련 작업 hunk를 보존했다. [초도 컴파일](/private/tmp/qidx-remaining.baRiOI/q03-layered-scaling-dab7bc942-focused-arm64.log#L136) · [Lexical 본문](/private/tmp/qidx-remaining.baRiOI/q03-layered-scaling-f0946c97c-focused-arm64.log#L138) · [repo scope 본문](/private/tmp/qidx-remaining.baRiOI/q03-layered-scaling-f0946c97c-reposcope-arm64.log#L127)
- **규모 검증.** LayeredV2 8,194·16,388 공개 회귀는 동일한 희소 witness를 고정하고 30초 요청 기한을 유지한다. 게시·전수 Source 대조·비선택 body 제거 뒤 Exact(view) 첫 페이지의 posting·본문 읽기·작업량을 모은다. 같은 결과를 Native SDK·CLI와 CodeSearch SDK·CLI에서 각각 확인한다. 같은 `f0946c97c`의 기존 ARM64 `test-workspace-lane`에서 8,194는 **1/1 VERIFIED · exit 0**, Nextest `601ce9b8-749f-42d7-9a24-e93578ec2252`, 16,388은 **1/1 VERIFIED · exit 0**, Nextest `19234ed9-f44e-4323-a4f2-3a85648bedd5`다. 전후 Git 지문이 각각 일치했다. [8,194파일 로그](/private/tmp/qidx-remaining.baRiOI/q03-layered-scaling-f0946c97c-8194-arm64.log#L22) · [16,388파일 로그](/private/tmp/qidx-remaining.baRiOI/q03-layered-scaling-f0946c97c-16388-arm64.log#L22)

| LayeredV2 고정 뷰 · 희소 질의 | 요청 경과 | posting 호출·hit | 성공 본문 읽기 | `leaf_open` 성공 | 승인 wire bytes | 논리 query bytes |
| --- | --- | --- | --- | --- | --- | --- |
| 8,194파일 | 1,573ms | 8,196·8,194 | 1 | 9,115 | 8,504,568 | 32,676,299 |
| 16,388파일 | 1,720ms | 16,390·16,388 | 1 | 18,121 | 14,576,302 | 57,779,344 |

희소 witness의 원문 읽기는 한 건을 유지했다. posting과 leaf open은 입력 규모를 따라 증가한다. 경과 시간은 ARM64 Linux의 단회 SDK 왕복이다. 게시·재오픈·검사 전체 본문은 각각 144.360초와 190.257초다. 다회 지연 분포와 승인 설치 수용은 별도다. [8,194 요청 원값](/private/tmp/qidx-remaining.baRiOI/q03-layered-scaling-f0946c97c-8194-arm64.log#L30) · [16,388 요청 원값](/private/tmp/qidx-remaining.baRiOI/q03-layered-scaling-f0946c97c-16388-arm64.log#L31)

<a id="dec08-performance-audit"></a>

## 12월 8일 물리 읽기 수리

**Runtime · VERIFIED.** 관리되는 Linux Native 객체는 Storage가 넘긴 inode 관측값이 있을 때 보유한 root FD에서 `openat2`로 leaf를 직접 연다. 열린 FD를 기대 inode와 대조하고 fresh pathname pin을 얻는다. 지원되지 않는 시스템에서는 기존 component walk를 사용한다. 중앙 ARM64에서 수정 전 `338d4240e`는 body 1개에서 디렉터리/leaf `2/1`로 기대 `1/1`에 실패했다. Nextest `a1233fd4-67f1-468f-ae66-6f379b952d72`, exit 100. main 합류 `4a826afd0`은 같은 회귀와 Native reader 9개를 모두 통과했다. Nextest `ee8562d0-0931-4f0b-9914-4ae4d326c08a`, exit 0. 회귀는 같은 bytes의 shard 교체와 이미 연 구 FD의 fresh pin 실패도 확인한다. [구현](../../../../crates/quanta-index-searchd-runtime/src/publication_file_capacity.rs#L5703)

**Layered repo-scope.** 경로 단위 검색에서 owner의 term head를 합쳐 SourceRecord를 인증하고 같은 record를 필터 평가와 경로 그룹에 전달한다. 범위는 overlay와 후보 universe가 없는 LayeredV2 repo 지정 요청이다. 각 posting의 owner→Source binding, repository directory, occurrence·DF는 개별로 검증한다. 외래 owner임을 증명하면 SourceRecord를 열지 않으며 로컬 owner는 결과 탈락 전에도 Source 내용과 repo를 인증한다. Keyword path가 이미 Source를 인증했다면 같은 record와 admission을 사용한다.

중앙 ARM64에서 `3514d2ce9`의 본문 1개가 SourceRecord read 3회로 기대 1회에 실패했다. Nextest `2bb4a1e8-d972-4739-ba15-8a67f9fc84e1`, exit 100. 중간 `d266fc0ec`에서 두 term의 인증을 합친 뒤에도 record 필터의 재조회가 남아 2회로 실패했다. Nextest `4084a6c5-7b53-45a5-9f57-65f5471c6799`, exit 100. `fbe063922`에서 인증한 레코드를 기존 metadata·path·regex 평가에 전달한 뒤 SourceRecord read 1회와 늦은 posting 손상 거절이 통과했다. Nextest `021549db-a27a-4418-a776-07963b5ac459`는 이 2개가 PASS했고 별도 메타데이터 fixture가 검색 전 path map bootstrap에서 실패했다. 이를 수리한 `0cc961362`에서 메타데이터 두 본문만 다시 실행해 모두 통과했다. Nextest `f7464e9a-18ed-4628-9efb-c4d5021852e3`, exit 0. 후계의 Lexical 제품 코드는 `fbe063922`와 같다.

단위 증거를 확인한 `0cc961362`를 `main`에 합류했다. 공유 작업 트리의 UTF-8 작업량 청구 변경도 새 `evaluate_record`에 남겼다. 05:30 KST 호스트 재시작으로 중앙 `/private/tmp/qidx-remaining.baRiOI`가 사라졌다. 위 종료 수와 Nextest ID는 재시작 전에 본문과 exit에서 확인했다. 공개 Runtime은 링크 중단 시점에 테스트 본문이 없었고 캐시에 보존된 동일 후보에서 재개했다. 아래의 기존 임시 경로 링크에도 같은 로그 유실이 적용된다.

**공개 Runtime · VERIFIED.** `0cc961362` ARM64에서 TreeV1·SegmentV1·LayeredV2 repo-scope 3개가 모두 통과했다. 동일 repo 두 term, 외래 term과 SourceRecord 누락, 로컬 SourceRecord 누락 거절, 언어 수락·배제를 포함한다. Nextest `066957f1-acbc-4217-9623-87098c393615`, exit 0. [실행 로그](/Users/songmin/Library/Caches/quanta-index/dec08-central-arm64-recovery.j4EJbdwW/q03-0cc961362-runtime-arm64.log#L33)

**16,388파일 구조 계측 · VERIFIED.** 동일 후계와 Runtime 바이너리에서 공개 Native·CodeSearch SDK·CLI exact 1/1이 통과했다. Native 첫 요청의 디렉터리 열기 성공은 `36,242 → 18,121`이고 leaf·fresh pin은 각 `18,121`회였다. SourceRecord 인증 `16,386`, posting calls/hits `16,390/16,388`, 원문 fetch `1`, evaluator admitted wire bytes `14,576,302`가 기준선과 같다. Nextest `20e6e3ab-25ec-42c3-a58d-5bef3108bebf`, exit 0. `just`가 없는 이미지에서 종료한 첫 호출은 exit 127·본문 0으로 보존하고 기존 recipe 본문을 `cargow`로 그대로 실행했다. [계측과 전체 결과](/Users/songmin/Library/Caches/quanta-index/dec08-central-arm64-recovery.j4EJbdwW/q03-0cc961362-scale-recipe-arm64.log#L45) · [도구 진단](/Users/songmin/Library/Caches/quanta-index/dec08-central-arm64-recovery.j4EJbdwW/q03-0cc961362-scale-arm64.log) · [recipe](../../../../Justfile#L664)

**지연 판정.** 재시작 후 동시 부하에서 단회 Native SDK 왕복은 `11,027ms`, 전체 fixture는 `933.45s`였다. 과거 동일 fixture의 `1,720ms` 및 `190.26s`보다 길었다. 양쪽 출하 프로필, 부하, 파일 캐시가 일치하는 대조가 없어서 지연 증감의 원인은 미확정이다. 후계 후보 순회 `9,344.7ms`에는 SourceRecord 객체 읽기 `4,686.6ms`가 포함된다. leaf open은 여전히 후보 규모에 따라 늘어난다. 동일 설치·코퍼스 A/A와 A/B에서 지연 게이트 미달과 SourceRecord 읽기 지배가 함께 재현되면 C2 실험을 진행한다. 서명 p95·p99 수용은 아래 출하 게이트가 필요하다. [Native 첫 요청](/Users/songmin/Library/Caches/quanta-index/dec08-central-arm64-recovery.j4EJbdwW/q03-0cc961362-scale-recipe-arm64.log#L46)

### 1.720초와 11.027초의 재현 조건

두 실행의 첫 Native 요청은 같은 16,388파일 fixture, 질의, lockfile, ARM64 도구와 관리 레인을 사용했다. 결과와 게시물 읽기 계수도 일치했다. SourceRecord `objects.get`은 `665.7 → 4,686.6ms`로 늘었고, 나머지 후보 순회도 `827.0 → 4,658.1ms`로 늘었다. 직접 바뀐 leaf open 자체는 `14.8 → 181.7ms`였다. 게시와 다른 질의가 포함된 fixture 전체 시간도 약 4.9배 길어졌다. 후계 실행은 호스트 재시작 후 Bank 빌드와 겹쳤고 이전 회차의 호스트 계측은 보존되지 않았다. [중앙 사전 대조](/Users/songmin/Library/Caches/quanta-index/dec08-central-arm64-recovery.j4EJbdwW/q03-16388-latency-preflight.json)

원본 A `f0946c97c`와 B `0cc961362`에 동일한 테스트 계측만 덧붙인다. A에서 원본 16,388파일을 게시·봉인하고 실제 파일 시스템 root와 고정 Source cut을 두 바이너리의 모든 회차에 사용한다. 각 블록은 검색 세션마다 새 open key를 사용한다. 같은 첫 페이지를 두 번 예열한 다음 10회 측정한다. 전용 ARM64 컨테이너에서 빌드를 끝낸 뒤 A/A와 A/B/B/A를 이어 실행하고 블록별 CPU와 메모리·I/O 압력을 기록한다. 상세 계측은 별도 A/B에서 수집한다. 이 회차는 SourceRecord `objects.get`, JSON decode와 전체 후보 순회를 구분해 원인을 판정한다.

12월 8일 10:33 KST 사전 점검에서 중앙 호스트의 기존 Facts Rust 컴파일이 2시간 21분째 실행 중이고 swap 사용량은 약 48.6GiB였다. 당시에는 동일 부하 비교를 보류했다. 비교 계측 커밋 A `b9ec6555e`, B `e7a0fd60a`는 동일 테스트 파일 SHA256 `a5fdcafcb0bb0fb4e22f2bf7adb120855961c0d079967173ea3688781955ba35`를 사용했다. [실행 구성](/Users/songmin/Library/Caches/quanta-index/dec08-central-arm64-recovery.j4EJbdwW/controlled-16388/measure-host.sh)

**중앙 A/B · VERIFIED.** 호스트 재시작 후 기존 ARM64 이미지와 레인에서 A·B를 각각 재컴파일했다. 같은 root inode `65025:44`에서 게시·봉인 1개 및 비교 8개 본문이 exit 0이다. 모든 블록에서 고정 뷰, 랭킹과 점수, 논리 읽기 `35,647 / 57,779,344B`, posting hit `16,388`, 원문 fetch 1이 같았다. 두 번 예열 후 10건의 중앙값은 A/A **4.303 / 4.372초**, ABBA **4.285 / 4.123 / 4.158 / 4.105초**다. 인접 B/A 짝비는 **0.962 / 1.013**이다. 예열 요청까지 포함한 최댓값은 **6.042초**였다. OS 페이지 캐시를 비우는 cold 대조는 아니다. 첫 쌍의 호스트 swapout과 각 블록의 실행 배경을 기록했다. 두 쌍의 근소한 지연 차이는 방향이 달랐고 기존 6.4배 급등은 재현되지 않았다. [비교 본문](/Users/songmin/Library/Caches/quanta-index/dec08-central-arm64-recovery.j4EJbdwW/controlled-16388/measure/comparison.json) · [자원 지표](/Users/songmin/Library/Caches/quanta-index/dec08-central-arm64-recovery.j4EJbdwW/controlled-16388/measure/resource-intervals.json)

별도 진단 블록의 예열 후 네 요청에서 SourceRecord 객체 읽기 중앙값은 A **1.725초**, B **1.334초**였고 JSON decoding은 **0.879 / 0.778초**였다. 이는 전체 후보 순회 **3.905 / 3.209초**에 포함된다. 두 바이너리가 인증한 SourceRecord 수는 각각 16,386개다. 따라서 기존 11초 급등의 원인과 별개로 개별 SourceRecord 읽기가 반복 비용임을 확인했다. 기존 wire와 무결성 검증을 유지하면서 SourceRecord를 파싱하기 위한 중간 payload 할당을 제거하는 수리를 별도 TDD로 평가한다. [단계별 진단](/Users/songmin/Library/Caches/quanta-index/dec08-central-arm64-recovery.j4EJbdwW/controlled-16388/measure/diagnostics.json)

### SourceRecord 작은 wire의 중간 사본

기존 `ImmutableObjectPort::get`은 SourceRecord를 파싱하기 전에 인증한 payload를 `StoredObject`에 복사하고 별도 retained lease를 잡는다. 후보는 `visit_payload`로 검증이 끝난 512바이트 이하 wire의 payload를 bounded stack에서 빌린다. 큰 객체는 같은 admitted 파일에서 기존 retained read로 처리한다. Lexical의 등록 정보·JSON 검증 순서와 무결성 거절, 논리 작업량 청구를 유지한다. 논리 객체·포맷·위치·pin 계약에는 변경이 없고, 개별 leaf open과 JSON 파싱도 제거하지 않는다.

- **중앙 RED · 기대 실패 확인.** 첫 `36569b866`은 테스트를 macOS 전용 모듈에 등록해 ARM64 본문 0개·exit 4였다. 공용 모듈로 옮긴 `06272d541`의 3개 중 손상 거절과 wire 경계는 통과했고, 중간 retained lease 없음을 요구한 회귀만 `235B != 120B`로 실패했다. Nextest `b3f0bbdc-c767-43b9-894f-e36a851bce1c`, exit 100. [원시 로그](/Users/songmin/Library/Caches/quanta-index/dec08-central-arm64-recovery.j4EJbdwW/q03-source-payload/red-portable/nextest.log)
- **중앙 GREEN · VERIFIED.** `e3520e04c`의 Storage 3개와 Layered Lexical 2개가 모두 통과했다. 작은 wire에서 registration의 120B만 보유하고 손상된 payload에는 callback을 호출하지 않는다. 512/513B 경계의 bytes·작업량과 callback 오류·lease 반환, 이미 인증한 repo Source 재사용과 Top-K가 가득 찬 뒤의 posting 손상 거절을 확인했다. Nextest `e754974a-1291-4ab1-a66a-a0fae5f2bf12`, exit 0. [원시 로그](/Users/songmin/Library/Caches/quanta-index/dec08-central-arm64-recovery.j4EJbdwW/q03-source-payload/green-portable/nextest.log)
- **중앙 C 측정 바이너리 · VERIFIED.** `b2c59991b`는 GREEN 제품 코드에 이전 A/B와 동일한 측정 fixture만 얹는다. 최초 병렬 링크는 호스트 swap 증가로 종료했고 본문은 0개였다. 작업 하나로 제한해 기존 ARM64 레인에서 실제 Runtime 재컴파일, 바이너리 해시 `87f4c470aaac…` 및 동일 exact 선택을 확인했다. 이 기록은 측정 본문 실행과 별개다. [성공 빌드](/Users/songmin/Library/Caches/quanta-index/dec08-central-arm64-recovery.j4EJbdwW/q03-source-payload/build-c/build.log)

**중앙 B/C 정확성 · VERIFIED.** 동일 봉인 root `65025:44`에서 이전 B 바이너리와 C를 교대로 실행했다. B/C/C/B와 별도 진단 두 블록 모두 exact 본문 1개씩, 총 6개가 exit 0이었다. 동일 Source cut, 전체 ranked JSON, 논리 읽기 `35,647 / 57,779,344B`, posting hit `16,388` 및 원문 fetch 1이 A/B와도 일치했다. 물리 `directory_open`, `leaf_open`, live pin은 각각 `18,121`, SourceRecord decode는 `16,386`, admitted wire는 `14,576,302B`로 B와 C가 같다. [전체 결과](/Users/songmin/Library/Caches/quanta-index/dec08-central-arm64-recovery.j4EJbdwW/q03-source-payload/measure-bc/comparison.json) · [진단](/Users/songmin/Library/Caches/quanta-index/dec08-central-arm64-recovery.j4EJbdwW/q03-source-payload/measure-bc/diagnostics.json)

**지연 판정.** 예열 후 10건 중앙값은 B/C/C/B **1,499.7 / 1,350.3 / 1,398.2 / 1,409.8ms**, C/B 짝비 **0.900 / 0.992**다. 첫 B 블록에만 게스트 저장 장치 읽기 `102,109,184B`가 있었고, 나머지 세 블록은 0이었다. 게스트 throttle과 호스트 swapout은 네 블록 모두 0이다. 두 블록 모두 게스트 장치 읽기가 0인 역순 쌍의 차이는 약 0.8%여서 단순 짝비 중앙값 **0.946**을 코드 개선 폭으로 채택하지 않는다. 별도 진단에서 SourceRecord 객체 읽기 **491.85 → 475.95ms**, JSON decode **319.55 → 319.50ms**, 후보 순회 **1,207.30 → 1,179.88ms**로 관측됐다. 이 두 진단 블록의 호스트 I/O가 달라 각 단계의 인과적 개선도 미확정이다. [블록별 부하](/Users/songmin/Library/Caches/quanta-index/dec08-central-arm64-recovery.j4EJbdwW/q03-source-payload/measure-bc/resource-intervals.json)

**합류 범위.** `main`의 `bffd6ead3`에는 작은 객체의 중간 메모리 보유를 제거하고 기존 정확성을 보존한 4개 파일만 합류했다. 측정 전용 fixture는 합류하지 않았다. 지연 개선은 입증하지 못했고 `16,386`개 개별 SourceRecord 인증도 그대로다. 이 증가율을 바꾸는 일은 아래 C2의 canonical pack 범위이며, 원본 digest와 기존 pin·회수 계약을 보존해야 한다.

## 12월 8일 성능 감사와 합격 기준

**관측.** 기준 Q `73991ffe7`의 코드와 `f0946c97c` ARM64 실행을 대조했다. Native 희소 질의에서 8,194→16,388파일로 늘리면 원문 조회는 1회, posting hit는 8,194→16,388, SourceRecord 인증은 8,192→16,386회, 전체 `leaf_open`은 9,115→18,121회다. Stage 계수와 현재 구현의 인증당 `objects.get` 한 건을 대조하면 16,388파일에서 약 90%가 SourceRecord 개별 인증에 귀속된다. 나머지 1,735회의 객체 종류별 구성은 미확정이다. 첫 Native 16,388 호출에서 SourceRecord 객체 읽기 665.7ms는 후보 순회 1,492.7ms에 포함된다. `native_opening`·`native_pin` 같은 중첩 phase는 합산하지 않는다. `leaf_open`이 실제 디스크 읽기 횟수를 나타내지는 않는다. [8,194 계측](/private/tmp/qidx-remaining.baRiOI/q03-layered-scaling-f0946c97c-8194-arm64.log#L30) · [16,388 계측](/private/tmp/qidx-remaining.baRiOI/q03-layered-scaling-f0946c97c-16388-arm64.log#L31) · [Source 인증](../../../../crates/quanta-index-lexical/src/native/text.rs#L11523) · [객체 열기](../../../../crates/quanta-index-storage/src/object/read_io.rs#L550)

**경로 차이.** 같은 fixture의 CodeSearch `content:` 순수 Literal AND는 8,194→16,388에서 term posting hit 0, `leaf_open` 118→123회, 후보 1건을 관측했다. 이 경로에는 Zoekt와 유사한 선택도 기반 후보 제어가 이미 있다. Native 혼합 term+predicate는 희소 원문만 읽으면서도 비매칭 owner를 포함한 exact posting·DF·Source 인증을 수행한다. 기준선의 owner 합류는 무스코프 LayeredV2 path에 적용됐다. 실제 repo 지정·phrase/regex·흔한 term·owner 결과와 혼합 저장소는 성능 분모를 따로 유지한다. 제품 설정의 layout 생략 값은 TreeV1이고 순위 캐시 생략 값은 0이다. 샘플의 Rank share 18,432B는 관측된 할당량이다. 설치 후보의 profile·recipe·캐시 설정을 읽어 적용 경로를 확정한다. [owner 합류](../../../../crates/quanta-index-lexical/src/native/text_query.rs#L3192) · [제품 layout](../../../../crates/quanta-index-searchd-runtime/src/native_product.rs#L615) · [제품 캐시](../../../../crates/quanta-index-searchd-runtime/src/native_product.rs#L1566) · [Zoekt 설계](https://github.com/sourcegraph/zoekt/blob/main/doc/design.md)

| 우선순위 | 분류·오너 | 구현 결정과 검증 |
| --- | --- | --- |
| 1 | **측정 공백 · Q03/P01** | 현행 release 후보에서 같은 코퍼스 생성 규칙과 질의로 4,097→8,194→16,388을 측정한다. 기존 Runtime observer와 E07을 사용한다. SourceRecord, owner/reverse map, segment/posting, 원문별 `get`·open·bytes를 요청에 결속한다. 현재 phase probe는 프로세스당 첫 8개만 기록하므로 원인 계측과 지연 회차를 분리한다. Native 희소·공통어·repo 지정·phrase/regex와 순수 Literal, 첫·반복·다음 페이지, 4,096/4,097 cache 경계와 0/양수 share를 각각 보고한다. [규모 fixture](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/literal_anchor.rs#L781) · [probe 범위](../../../../crates/quanta-index-lexical/src/native/text_query.rs#L59) |
| 2 | **통합·쓰기 비용 · P02 및 07/V03** | 동일 Source cut을 Tree/Layered로 별도 구축하고 결과·재시작·고정 뷰·설정 readback을 대조한다. 검색 지연과 함께 FULL, 1-file DELTA, 16-layer compaction, 피크·회수와 게시 중 조회를 측정한다. Layered가 기존 제품 게이트를 충족하면 기존 layout 선택과 Source 기반 재구축·활성화로 닫는다. [P02 범위](../../nov-24-native-enhancement/tickets/P02-layered-delta-cost.md#작업-범위) |
| 3 | **구조 후보 C2 · Storage/Runtime 및 Catalog/Kernel** | 지연 미달 요청에서 SourceRecord 인증이 여전히 지배하면 canonical pack으로 개별 FD open을 방문한 pack 수에 비례하게 만든다. 물리 위치만 세대별로 바꾸고 같은 ObjectRef와 원 bytes·children·개별 digest·범위 끝·오류 순서를 보존한다. 원 요청의 논리 작업량, pin·GC·import·재시작·rollback도 같은 입력에서 확인한다. 분할 크기와 read-ahead는 bytes·FD·RSS 결과로 고른다. [C2 계약](#2-조건부-브레이킹-변경) · [Git pack 형식](https://git-scm.com/docs/gitformat-pack) · [RocksDB block layout](https://github.com/meta/rocksdb/wiki/Rocksdb-BlockBasedTable-Format) |
| 후순위 | **잔여 조회·알고리즘 · Q03/Storage** | SourceRecord를 떼어낸 뒤 DF 산정과 순회에서 반복하는 파티션·posting 로드, batch 간 map prefix 재조회가 남는지 확인한다. 지속 `EPERM` fallback은 정상 호스트와 분리해 실패 syscall 수부터 잰다. Block-Max WAND는 별도 top-K 계약을 검토할 때 사용한다. 현 exact 경로에서 점수 상한만으로 posting을 생략하면 정확 건수와 온라인 손상 검출 계약이 달라진다. [Layered 두 순회](../../../../crates/quanta-index-lexical/src/native/text_segment/read/read_v2.rs#L1097) · [Block-Max 논문](https://research.engineering.nyu.edu/~suel/papers/bmw.pdf) · [Lucene 집계 의미](https://lucene.apache.org/core/9_12_3/core/org/apache/lucene/search/IndexSearcher.html) |

### 판정 수치와 비교 방법

- **기존 기능 게이트.** 8,194·16,388 fixture마다 요청 30초, pinned 결과 1건, `posting_hits=N`·`posting_calls=N+2`·원문 1회와 Native/CodeSearch 양쪽 SDK·CLI 동등성이다. 엔진 변경 시 exact count·점수 비트·순서·cursor와 비선택 posting/Source 손상으로 인한 typed 거절, 부분 성공 0 및 해제 후 FD·pin 반환을 유지한다.
- **기존 공식 제품 게이트.** E07 Large Linux aarch64 2CPU/6GiB/SSD에서 60초 warmup+900초 open-loop 50QPS, 동시성 4·큐 64와 초당 한 파일의 게시 부하를 사용한다. warm lexical 예정 발행→decoded top20 **p95≤100ms/p99≤500ms**, 단일 파일 게시→검색 freshness **p95≤1s/p99≤5s**, 전체 프로세스 RSS **≤2GiB**, allocated scratch **≤4GiB**, physical **≤64GiB**다. 07.8은 이전 서명 릴리스와 삭제 전 Native 각각의 AB/BA 5쌍에서 submit→ACK와 조회 p95 짝비 중앙값 **≤1.05**를 요구한다. [E07 프로필과 DoD](../../oct-22-finalizing/E07-performance-operations.md#fixed-profiles-and-oracles) · [07.8](../../nov-20-native-cutover-closeout/tickets/07-product-qualification.md#출하-벤치와-비교-입력)
- **C2 착수·채택 제안.** 동일 release 입력과 조용한 Linux에서 A/A 변동을 먼저 고정한다. 기존 layout이 지연 게이트에 미달하고 SourceRecord 객체 읽기가 지연의 주요 부분으로 반복 관측되면 격리 pack 실험을 진행한다. 16k 대조에서 SourceRecord 물리 open **80% 이상 감소**와 동일 질의 SDK p95 **20% 이상 개선**을 1차 가치 기준으로 제안한다. 짝비로 평가하고 A/A 변동보다 개선이 커야 한다. DELTA·compaction·freshness·RSS·디스크는 위 공식 기준과 짝 비교로 수용한다. 이 수치는 사전 실험 기준이며 기존 제품 SLO는 그대로 적용한다.
- **벤치마크 통제.** pinned corpus/Source cut, 바이너리·설정, 도달률과 결과 단위, warm/cold 정의, 샘플 수를 고정한다. E07의 전체 10,000건·질의군별 1,000건 이상을 tail 판정에 적용한다. cold는 프로세스 재시작과 OS 파일 캐시 상태를 각각 기록한다. 비교 회차에서는 상세 probe를 Off로 두고 별도 원인 회차에서 I/O와 자원 사용을 캡처한다. p50/p95/p99를 질의군별로 보고하고 예정 발행→응답, 전송→응답, 서버 단계 시간을 분리한다. 처리율·timeout·typed 거절·부분 응답의 모든 시도를 보존한다. 1,573/1,720ms는 동시 부하가 있었던 합성 단회 SDK 왕복이다. [Rally 측정 정의](https://esrally.readthedocs.io/en/stable/summary_report.html#latency)
- **외부 비교 · V02.** Zoekt와는 동일 Git commit·파일 manifest에서 공통 literal·regex·path·무결과의 파일 집합을 독립 원문 오라클과 맞춘 뒤 비교한다. limits·shards skipped·부분 응답, daemon 왕복 또는 엔진 내부 시간, cold/warm, 동시성, FULL→검색 가능 및 DELTA 비용을 동일 경계에 둔다. exact BM25·retained cursor는 자체 회귀와 운영 SLO로 평가한다. etcd 1,421파일의 Zoekt/원문 정확성은 4/4이고 Native 이전 시도는 FULL ACK 전 SDK60 기한 초과였으므로 짝 비교는 **NOT_RUN**이다. V02의 출하 게이트 지정은 기존 09.3에서 판정한다. 승인 signed E07·07.8은 P07 CURRENT/동일 ELF와 Source가 없어 **BLOCKED**다. [V02 원장](../../nov-24-native-enhancement/tickets/V02-zoekt-comparison.md#현황)

## 실제 코드와 RCA 근거

| 경로 | 확인한 구조와 남은 비용 |
| --- | --- |
| 첫 페이지 | Runtime `order_mode`·`execute_text`가 고정 뷰의 순위를 계산하고 P01 캐시는 같은 질의의 후속 페이지에서 재사용한다. `top_k`는 결과 힙을 제한한다. evaluator는 반환되지 않는 posting도 EOF까지 읽어 DF와 손상을 검증한다. 비선택 posting 변조 시 전체 질의 거절을 요구하는 회귀가 있다. [Runtime](../../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport/page.rs#L215) · [evaluator](../../../../crates/quanta-index-lexical/src/native/text_query.rs#L3640) · [손상 회귀](../../../../crates/quanta-index-lexical/src/native/text/tests/file_contains.rs#L285) |
| Tree | `PostingPageLookups`는 map 참조를 페이지 단위로 읽는다. hit 검증은 Contribution·SourceRecord·occurrence를 대조하고 별도 Contribution 객체와 SourceRecord를 각각 연다. J04의 경로 그룹 개선은 이미 읽은 SourceRecord를 재사용한다. [hit 검증](../../../../crates/quanta-index-lexical/src/native/text.rs#L11498) · [그룹 재사용](../../../../crates/quanta-index-lexical/src/native/text_query.rs#L3550) |
| LayeredV2 | segment 문서 행은 owner·Source ref·문서 토큰 수를, posting은 TF·위치를 보유한다. `SourceBatch`는 owner→ref 조회를 묶는다. reader는 파티션의 live mask를 적용한다. 별도 Contribution read는 빠졌지만 SourceRecord 내용은 여전히 개별 인증한다. 과거 Layered 진단은 posting **8.015초 중 SourceRecord get 6.082초**였다. [문서 행](../../../../crates/quanta-index-lexical/src/native/text_segment/wire.rs#L51) · [참조 묶음](../../../../crates/quanta-index-lexical/src/native/text_segment/read/read_v2.rs#L778) · [과거 계측](../../nov-24-native-enhancement/tickets/Q03-regex-budget.md#L71) |
| 물리 I/O | 각 `get`에서 namespace·shard·leaf 검사, Native read admission, directory walk, 실제 FD·inode와 digest·EOF를 확인한다. 이 경계는 bulk map 조회 뒤에도 객체마다 반복된다. 최신 실행에서 상위 경로 탐색, leaf open, decode·hash의 기여도를 분리한다. [Storage](../../../../crates/quanta-index-storage/src/object/read_io.rs#L543) · [directory walk](../../../../crates/quanta-index-searchd-runtime/src/publication_file_capacity.rs#L1624) · [read admission](../../../../crates/quanta-index-searchd-runtime/src/publication_file_capacity.rs#L2121) |

### 분리 재현해야 하는 공개 경로

- **Native LQ term / term+본문 조건.** `search-text --syntax native`의 `let select:path`, `rare AND common AND file.contains(...)`, regex/phrase를 분리한다. `candidate_bound`는 후보 본문 읽기의 상한이다. posting의 끝까지 검증하는 비용은 별도로 남으므로 낮은 후보 수를 낮은 I/O로 해석하지 않는다. 단일 공통어는 path posting도 열 수 있으므로 body posting·path posting·path grouping을 각각 잰다. [후보 상한](../../../../crates/quanta-index-lexical/src/native/text_query.rs#L1046) · [path term 초기화](../../../../crates/quanta-index-lexical/src/native/text_query.rs#L2975)
- **공개 CodeSearch SDK·CLI.** `content:rare content:common content:"::needle"` 같은 순수 본문 AND는 별도 syntax에서 lowering되어 기존 Literal anchor를 사용한다. Native term probe의 4,099 posting을 이 경로의 비용으로 돌리지 않는다. term/regex와 순수 Literal의 실제 관측을 별도 query ID로 보존한다. [syntax 분기](../../../../crates/quanta-index-searchd-runtime/src/native_query_lowering.rs#L43) · [Literal conjunction](../../../../crates/quanta-index-lexical/src/native/text_query.rs#L2304) · [공개 fixture](../../../../crates/quanta-index-searchd-runtime/tests/native_index_uds/read_sessions/query/literal_anchor.rs#L161)
- **페이지 경계.** fresh session의 첫 페이지에서 캐시 0과 유효한 양수를 먼저 비교한다. 양수인 경우 miss에서 full order capture를 붙인다. capture 견적·메모리·rank sort와 4,096/4,097 행 상한을 따로 잰다. 동일 세션·동일 query의 첫 페이지 재호출과 다음 페이지는 따로 측정하고, 0·eviction·unfunded는 별도 입력이다. P01 기존 7-Source 단언의 첫 읽기 8/8·후속 8/1은 캐시 차등 증거로 유지한다. [order mode](../../../../crates/quanta-index-searchd-runtime/src/native_read_session_transport/page.rs#L52) · [capture 생성](../../../../crates/quanta-index-lexical/src/native/text_query.rs#L2024) · [P01 영수증](../../nov-26-remaining/tickets/05-lexical-ranked-page-integration.md#L15)

이전 P01 포함 실행의 4,097파일 첫 희소 SDK evaluator는 LayeredV2 **5.419초**, Tree **8.579초**, 각각 posting **4,099회**와 원문 **1건**이었다. J04 수정 전 ARM64 Tree의 `let select:path`는 원문 확인 **0회** 상태에서 29.980초에 타임아웃했다. 후보 순회 29.853초 중 posting은 13.686초로, Contribution 6.764초와 SourceRecord 4.629초를 포함했다. 남은 시간을 각각 어떤 비용에 귀속할지는 최신 계측이 필요하다. 최신 성공 로그의 230.753초와 168.509초는 게시·봉인·여러 질의를 포함한 테스트 전체 시간이다. 이 증거는 지배 경로 가설과 원 30초 통과를 분리하며 최신 p95나 개선 배율을 산출하지 않는다. [이전 질의별 계측](../../nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#L519) · [ARM64 실패 진단](/private/tmp/qidx-remaining.baRiOI/j04-linux.log#L527) · [최신 성공 로그](/private/tmp/qidx-remaining.baRiOI/j04-main-central.log#L74)

## 외부 엔진에서 확인한 설계

| 구현 | 구현 패턴과 Quanta의 선택 |
| --- | --- |
| Lucene 9.12 | 긴 posting을 고정 블록으로 저장하고 skip data로 문서 ID를 전진한다. 기본 top-hit 집계는 필요에 따라 정확한 건수 대신 하한을 노출하고, 전수 검사는 `CheckIndex`에 있다. Quanta는 물리 블록을 인수한다. exact 계약에서 비경쟁 hit를 생략하려면 별도의 membership/count와 무결성 증명이 필요하다. [posting format](https://lucene.apache.org/core/9_12_3/core/org/apache/lucene/codecs/lucene912/Lucene912PostingsFormat.html) · [집계 계약](https://lucene.apache.org/core/9_12_3/core/org/apache/lucene/search/IndexSearcher.html) · [CheckIndex](https://lucene.apache.org/core/9_12_3/core/org/apache/lucene/index/CheckIndex.html) |
| Zoekt | positional trigram에서 선택도가 높은 gram으로 후보를 만든 뒤 실제 내용과 맞춘다. Quanta의 기존 Literal 후보 제어를 인수하고, 이번 수리는 일반 term posting의 문서 메타데이터 인증 비용에 집중한다. V02는 같은 정답·기능이 성립하는 질의만 짝 비교한다. [설계](https://github.com/sourcegraph/zoekt/blob/main/doc/design.md) · [후보 선택 구현](https://github.com/sourcegraph/zoekt/blob/main/index/indexdata.go) |
| RocksDB | 정렬 행을 블록으로 배치하고 작은 인덱스에서 블록 offset과 크기를 찾는다. 접근 블록 검증과 전수 checksum 검사를 구분한다. Quanta는 불변 블록·디렉터리의 크기와 메모리 상한을 함께 설계하고, 내용 주소·Source 소유권·Catalog 격리는 기존 권위를 사용한다. [테이블 형식](https://github.com/meta/rocksdb/wiki/Rocksdb-BlockBasedTable-Format) · [검증 경계](https://github.com/facebook/rocksdb/wiki/Basic-Operations/ab3d9a0639e0c9ff3a075bcca6b07ba26f7eefad#checksums) |

Tree에는 이미 dense posting 페이지가 있고 LayeredV2에는 불변 segment와 파티션 live mask가 있다. 새 포맷의 변경 대상은 **posting과 같은 뷰에서 쓰는 문서별 Source 근거의 물리 배치**다. 퇴역한 `text_authority_shards`에서 독립 FULL·DELTA base 손상·게시 원자성·재시작 계약과 유지 회귀를 인수한다. [Tree 블록](../../../../crates/quanta-index-lexical/src/native/text/dense_posting/wire.rs#L12) · [Layered 파티션](../../../../crates/quanta-index-lexical/src/native/text_segment/wire_v2.rs#L5) · [이전 이관 판정](../../nov-20-native-cutover-closeout/tickets/04-maintained-test-migration.md#L381)

## 인터페이스와 병렬 레인

| 레인 | 소유 범위 | 합류 조건 |
| --- | --- | --- |
| A · 진단·정답 · Q03 및 기존 P01/05 | `QueryPhaseProbe`·`QueryVisitCounter`와 Runtime trace 재사용. Storage/Runtime 계수는 같은 request·view에 연결한다. 정답은 공개 회귀와 독립 원문·FULL 오라클이 소유한다. | 성공 stderr를 포함한 지문·실명과 원값. 진단과 release 지연 비교는 별도 회차로 고정하고 latency 회차의 probe는 끈다. |
| B · 물리 read · Storage/Runtime | `object/read_io.rs`, `ObjectReadIoPort`, `NativeObjectReadIo`, `PublicationFileCapacity`. 기존 evaluator가 대조군이다. | 요청 예산·namespace·Catalog pin 계약에서 directory 재사용을 실제 FD 비용으로 판정한다. |
| C · TEXT/Q03 + P02 | C1은 Layered term cursor가 이미 인증한 SourceRecord를 경로 그룹에서 재사용한다. C2의 조건부 포맷은 TEXT가 segment와 recipe를, P02가 DELTA·분할·compaction의 물리 쓰기를 맡는다. `build_v2.rs`의 기존 dirty 계측과 출력 변경은 같은 hunk만 기존 오너가 합류한다. | C1의 물리 read 감소와 정확성을 확인한다. C2 앞에서 동일 Source의 B·C1 후 잔여 비용과 제품 목표를 비교한다. |
| D · 절체·제품 · Kernel/Catalog/BOOT + Root/F | 기존 Source FULL·profile/member 게시, retained BOOT, History import/reopen, scrub/quarantine, 승인 설치를 소비한다. S ranked·Release와 R18·I01 전체는 원 오너가 인수한다. | 중앙 기존 조율 채팅에서 새 동결 공개·포맷·설치 본문을 범위별 한 번 실행한다. |

A의 계측·골든, B의 Storage 반례, C의 format·rebuild 설계, D의 절체 fixture는 병렬로 준비한다. 먼저 같은 request/view와 읽기 계수, FD·메모리 admission, 오류 순서·취소를 공용 경계로 고정한다. 포맷 결정 뒤 writer·reader·activation은 한 동결 후보에 합류한다.

## 1. 기준선과 결정 순서

| 같은 입력에서 확인한 결과 | 다음 작업과 담당 |
| --- | --- |
| Tree 비용이 크고 동일 Source의 Layered가 query·DELTA·reopen과 제품 목표를 만족 | **기존 Layered 활성화의 통합 문제.** signed profile/format과 Source 기반 member 재구축·재시작을 기존 P02/Root에 연결한다. |
| 첫 페이지 또는 재호출 차이가 order capture·retained admission·cache 0에 의해 설명됨 | **P01 통합 또는 capture 경로.** 기존 캐시의 설정 A/B로 분리하고 capture 비용일 때만 P01 오너가 그 경계를 수리한다. 후속 캐시 구현을 재개하지 않는다. |
| directory walk/admission이 지배하고 leaf·decode 비중이 작음 | **B Storage/Runtime 수리.** opening과 pin의 두 live anchor walk를 먼저 비교하고 한 leaf의 순서에서 상위 경로 비용만 줄인다. |
| Layered에서 이미 인증한 SourceRecord를 경로 그룹이 다시 열고 해석 | **C1 중복 제거.** 기존 Tree와 같은 cursor-head 인계로 재사용하고 reverse path 검증을 유지한다. |
| C1 이후에도 DF 증가에 따라 고유 SourceRecord leaf open이 지배하고 현행 형식에서 제품 목표 미달 | **C2 구조 변경.** online 손상 검출을 보존하는 동일 ObjectRef의 canonical block 저장을 먼저 검토한다. |
| profile·Source ingest 또는 S 호출이 데이터 본문 전에 실패 | 기존 P02/07 게시 또는 T16/S 소비 오너가 실패 경계를 닫는다. 첫 페이지 지연과 성능 포맷 결정의 원 분모에는 검색 본문 0을 남긴다. |

같은 baseline의 A/A 변동 및 기존 제품 기준으로 중단 조건을 먼저 고정한다. 좁은 변경이나 기존 layout 통합으로 목표를 충족하면 새 포맷을 착수하지 않는다.

### 계측과 물리 수리

1. 기존 중앙 Tree·Layered 4,097파일 selector 두 개에서 `QUANTA_INDEX_NATIVE_WORK_DIAGNOSTICS_V1=1`과 성공 stderr를 수거한다. 게시·재오픈부터 질의 시간을 분리한다. A의 물리 계수에서 posting·후보·원문, 객체 종류별 `get`, 상위 경로 탐색/open, leaf open, bytes와 read/검증/decode를 대조한다. 별도의 용량 회차에서 FD/메모리 high-water와 최초 거절을 같은 요청에 결속한다. [기존 probe](../../../../crates/quanta-index-lexical/src/native/text_query.rs#L59)
2. 기존 고정 4,097파일을 기준으로 **4,097 → 8,194 → 16,388**에서 희소 anchor와 정답을 고정하고 고빈도 posting만 늘린다. 혼합 repo에서는 A를 고정하고 B만 늘린다. 기존 unanchored 상한과 typed 거절을 같은 계약으로 유지한다. 실제 repo는 기존 07/V02의 etcd·Large와 고정 쿼리를 재사용한다. etcd의 이전 Native FULL은 60초 SDK 기한에서 끝났으므로 재현하면 07 게시 오너가 그 경계를 먼저 닫는다. [V02의 현재 입력과 종단](../../nov-24-native-enhancement/tickets/V02-zoekt-comparison.md#현황)
3. B는 opening과 `opened_witness` → `pin_native_witness`의 두 live lookup을 각각 줄인다. **동시 leaf FD 1개와 순차 read 순서**를 유지한 채 디렉터리 open 계수와 leaf open 계수를 따로 확인한다. 같은 크기 파일을 담은 shard 교체, symlink 및 root lock 교체에서 기존 typed 거절을 확인한다. 후속 공용 anchor 변경은 B 결과와 지연 분포에서 지배 비용으로 확인될 때 판정한다. [기존 opening과 pin](../../../../crates/quanta-index-searchd-runtime/src/publication_file_capacity.rs#L2086)
4. **RED → GREEN.** 같은 shard 반복, root/shard/leaf 교체, 동일 길이 변조와 마지막 객체 절단, 둘 이상 잘못된 객체의 첫 오류 순서, FD·메모리 부족, 취소 후 실제 close를 비교한다. 원 응답과 오류가 동일하고 실제 directory 탐색이 감소하며 요청 종료 뒤 추가 pin·FD가 0이어야 한다. `get` 반복을 하나의 API로 감싸는 변경은 물리 감소로 계산하지 않는다.

## 2. 조건부 브레이킹 변경

**선택 기준.** B·C1 이후에도 현재 LayeredV2 첫 페이지의 p95가 Source 메타데이터의 개별 leaf open 증가에 지배되고 제품 목표에 못 미치면 C2에서 포맷을 전환한다. 현행 포맷에서 목표를 충족하면 측정과 수리 결과를 근거로 닫는다. Tree의 별도 Contribution 비용은 같은 입력으로 분리하고, 새 포맷은 Layered 한 경로에서 제품 수용한 뒤 Tree 변경 여부를 판정한다.

**기본안과 변경 범위.** 기존 즉시 손상 검출을 유지하는 기본안은 **canonical SourceRecord의 블록 저장**이다. Layered 문서 행은 기존 owner·SourceRecord ref·토큰 수와 local doc ID를 계속 사용한다. reader 포트는 해당 ref가 가리키는 정확한 원래 bytes·children을 읽고 각 ref의 동일 digest를 확인한다. 온디스크 위치를 고정된 블록과 bounded slot/range로 해석하는 권위를 Storage가 소유한다. Source owners map의 논리 ObjectRef나 결과 wire를 이 최적화의 요구로 바꾸지 않는다.

**파생 데이터 선택지.** 제품이 봉인 이후 원본만의 손상 감지 시점 변경을 별도로 선택한 경우에만 Layered 문서 블록에 owner마다 한 번 검증한 Source 근거를 둔다. 기존 local doc ID로 조회하고 term별 복사를 피한다. `owner → SourceRecord ObjectRef`, repo·path·admission, 필요한 body ref/길이·랭킹 메타데이터를 같은 `TextCut`에 결속한다. 실제 소비 필드만 넣고 인코더가 bytes와 fanout을 제한한다. 별도 디렉터리 ref가 필요하면 root child·logical commitment와 partition 수 상한에 포함한다. 기존 segment의 128개 문서와 저장소의 4,096 child 상한을 기준으로 최대 row·bytes·분할 경계를 계산한다. FULL은 인증한 Source로 생성하고 DELTA는 변경된 owner만 갱신한다. insert/delete/rename·제외와 Source ref 교체는 반영하고, frontier-only advance는 동일 root를 재사용한다. compaction은 논리 결과와 owner/ref를 유지한다. [Layered wire](../../../../crates/quanta-index-lexical/src/native/text_segment/wire_v2.rs#L5) · [DELTA writer](../../../../crates/quanta-index-lexical/src/native/text_segment/build_v2.rs#L618) · [compaction](../../../../crates/quanta-index-lexical/src/native/text_segment/compact_v2.rs#L154)

**질의 계약.** canonical 블록 경로도 원 ordinal 순서대로 필요한 레코드를 인증한다. mapping·range·digest 오류 또는 block의 일부 유실은 영향을 받는 요청과 Catalog 격리·reclaim에서 검증한다. 저장 위치의 교체는 새 요청의 pin과 기존 reader 수명을 보호해야 한다. 파일·range 검증을 공유하더라도 원 `WorkBudget` 논리 작업·취소·오류 계약을 유지한다.  같은 view의 policy·live mask·범위·child edge·posting 정렬·TF/positions·DF를 검증하고, 실제 predicate나 발췌에 필요한 원문은 기존 exact Source 경로로 인증한다. 첫 새 포맷은 비선택 posting을 포함한 필요한 블록을 검사하고 기존 `matched`·BM25·순서·cursor와 typed 실패를 유지한다. 내용 주소·checksum이 정상이어도 다른 Source cut의 블록은 거절한다.

**손상 탐지 결정.** 검색용 파생 블록을 신뢰하고 별도 원본 SourceRecord를 생략하면 봉인 이후 그 원본만 손상됐을 때의 실패 시점이 바뀐다. 파생 데이터 선택이 승인되면 운영 계약에 표기하고 기존 scrub→quarantine에서 이미 pin된 세션·새 pin·재시작·후속 view를 테스트한다. 기존 즉시 검출이 필요한 기본안은 **원본 SourceRecord 자체**를 블록 내에서 동일 ObjectRef로 인증·읽는다. 그 경우 블록 식별·범위·각 ObjectRef의 digest를 원자적으로 결속하고, Storage·Kernel·Catalog의 보유·import·reclaim까지 범위에 포함한다. 두 경우 모두 활성화 전 파생 데이터의 출처 검증과 온라인에서 읽은 블록/본문의 무결성 검증이 필요하다. 초기에 seal만 검증하거나 파생 행을 복제한 채 원본을 다시 여는 형태는 비용 목표를 충족하지 않는다. [현행 Source 검증](../../../../crates/quanta-index-lexical/src/native/text.rs#L11400) · [격리와 재개](../../../../crates/quanta-index-catalog/src/native/authority/view_quarantine.rs#L976)

**포맷과 운영 절체.** 실제 변경한 저장 경계에 format ID를 부여한다. **canonical pack**이 논리 ObjectRef·Text member bytes·의미를 보존하면 ObjectStore 위치/pack manifest의 버전과 읽기·쓰기·복구를 함께 이행한다. 같은 논리 member의 Text recipe는 유지할 수 있다. 동일 ObjectRef와 children의 논리 등록·물리 위치·보유권을 함께 증명하고, pack 안의 원 개별 객체 EOF에 해당하는 범위 일치와 pack truncation을 검사한다. 공유 블록은 마지막 논리 보유권과 열린 reader가 모두 끝난 뒤에만 회수한다. 임시 pack 누락·중단, 엇갈린 location index와 registry, 다른 namespace의 정상 pack 치환을 RED에 넣는다. storage-only 이행은 기존 승인된 activation/복구 경계에서 위치 세대를 전환하고 기존 namespace를 롤백 근거로 보존한다.

| 구현 합류 경계 | 전환을 증명할 테스트 |
| --- | --- |
| **Catalog·Kernel** · 논리 ref/edge와 `pack 세대 + slot/range`를 결속하고 논리 참조 회수와 물리 pack 회수를 분리한다. | 한 ref를 삭제해도 나머지 slot 조회와 해당 pack의 pin이 유효하다. 마지막 ref·reader가 끝난 후 그 세대의 inode만 회수한다. [현행 대상 등록](../../../../crates/quanta-index-catalog/src/native/authority.rs#L225) · [현행 unlink](../../../../crates/quanta-index-storage/src/object/reclaim.rs#L343) |
| **Storage** · 동일 location resolver를 관리 쓰기, 독립 wire 읽기와 기존 객체의 BOOT·import에 연결한다. | slot 절단·교체, 다른 namespace의 동일 bytes, location과 registry 불일치에서 해당 ObjectRef를 거절한다. 임시 pack 뒤 SIGKILL에서도 이전 세대로 reopen이 가능하다. [현행 wire 읽기](../../../../crates/quanta-index-storage/src/object/read_io.rs#L553) · [read-only 경로](../../../../crates/quanta-index-storage/src/object/read_only.rs#L89) |
| **Runtime** · pack 파일도 기존 FD admission·inode witness·pin을 사용하고 각 slot은 자신이 속한 pinned 세대에서 읽는다. | 절체 직전에 연 reader·History는 구 위치를 유지하고, 새 reader만 새 세대를 본다. fd close 및 종료 시 quota가 돌아온다. [조립](../../../../crates/quanta-index-searchd-runtime/src/native.rs#L2544) · [pin·close](../../../../crates/quanta-index-searchd-runtime/src/native_object_read_io.rs#L157) |

**Text 산출물 변경**을 선택하면 format ID·`TextRecipe::output_policy`·logical commitment를 함께 올린다. 알려진 이전 포맷은 기존 지원 reader 또는 구 바이너리 상태에서 pin·History를 drain한다. 인증된 구형 입력의 지원되는 불일치는 `RebuildRequired`, 미지·변조 bytes는 무결성 거절로 구분한다. BOOT·History·보호 import의 reader부터 마련하고, 동일 Source cut의 새 FULL member를 예상 HEAD CAS로 활성화한다. 신뢰할 수 없는 import는 실제 Source 대조 또는 typed rebuild를 요구한다. 실패는 원 operation과 이전 view를 보존한다. 롤백은 보존한 기존 바이너리·호환 member 또는 동일 Source의 구형 FULL에서 검증한다. 새 형식 상태의 구 바이너리 직접 재개는 거절 회귀로 판정한다. [recipe](../../../../crates/quanta-index-lexical/src/native/text.rs#L145) · [재빌드 판별](../../../../crates/quanta-index-lexical/src/native/text_segment/retired.rs) · [retained BOOT](../../../../crates/quanta-index-searchd-runtime/src/native_boot/restore_forward/held_previous_native_v1.rs#L210)

**조기 종료의 후속 조건.** exact 경로에서 score 상한으로 skip하려면 독립 count/membership과 현행 무결성 검출이 함께 성립해야 한다. 제품이 하한이나 제한된 결과를 선택하면 기존 exact 호출에 섞지 않고 응답·CLI·cursor의 변경 계약부터 고정한다. 이 작업의 첫 포맷 수용 조건은 exact의 블록 비용 개선이다.

## 3. 합격 기준과 종료

| 판정 | 결정적 본문과 합격선 |
| --- | --- |
| 정확성·실패 | 새 동결에서 J04의 공개 21개를 한 번 수용한다. 희소·고빈도 AND, phrase·Unicode/regex, AND-NOT/OR-NOT, 혼합 repo·동일 경로, 동점과 다중 페이지를 독립 원문·FULL 오라클과 비교한다. BM25 비트, exact count·path·repo와 cursor가 맞아야 한다. 허위 DF, 변조·누락, 교차 view, budget·취소의 typed 결과와 부분 DATA 0·자원 반환을 확인한다. |
| 게시·절체 | 새 포맷이면 edit/delete/rename/no-op/frontier-only, 빈 초기 인덱스, 광범위 FULL 대조, 16-layer compaction, 지속 pin과 이전 History, 절체 중 SIGKILL·새 PID, import·롤백을 실제 fixture로 판정한다. 동등 결과와 각 출력 정책의 typed 재빌드/손상 거절을 확인한다. |
| 비용 구조 | B는 같은 posting 수에서 상위 path walk가 감소해야 한다. C는 선택 질의에서 **문서당 SourceRecord 파일 open의 증가가 방문한 문서 블록·실제 본문 후보 수의 증가로 바뀌어야** 한다. 고정 DF 범위, repo 혼합, cold/warm, 첫/후속 페이지와 게시 동시 부하에서 확인한다. 읽기 bytes·RSS·FD·DELTA 쓰기·게시 지연의 비용 전이도 기록한다. |
| 성능·제품 | 07 기존 signed Linux release 조건과 이전 릴리스 및 삭제 전 Native의 `AB`/`BA` 5쌍, submit→ACK·조회 p95 짝비 중앙값 `≤1.05`를 적용한다. 첫 페이지 신규 개선 목표는 동일 소스 A/A 변동을 보고 후보 A/B 전에 고정한다. 변동을 넘는 개선과 정상 질의·게시의 기존 기준을 함께 요구한다. release profile·worker 수·메모리/FD와 캐시 초기화·warmup을 회차 사이에 고정한다. p50/p95/p99, timeout·거절·부분 응답의 전체 분모, 쓰기·RSS·디스크를 남긴다. [07.8 기준](../../nov-20-native-cutover-closeout/tickets/07-product-qualification.md#L375) |

실행 순서는 **계측 기준선 → Storage의 공개·custody 수용 → Layered 경로 그룹 수용 → P01/P02 제품 A/B → 조건 충족 시 포맷·절체 exact → 기존 07/V03 승인 설치**다. 같은 후보의 성공 실행은 기존 중앙 레인에서 인수하고, 실패 수정 뒤에는 영향 selector를 새 지문에 결속한다. S 실소비와 Zoekt 비교는 원 담당의 기존 요청에 귀속한다. 승인 입력이 없으면 정식 설치 수용은 **BLOCKED**로 기록하고 코드와 비서명 결과를 먼저 정리한다. 최종 기록에 **제거한 물리 작업, 전후 지표, 의미·손상 계약, 포맷 결정, 적용 시 롤백 증거**가 있어야 닫는다.

12월 8일 호스트 재확인에서 외장 볼륨은 보였고 정본 P07 CURRENT 경로는 부재했다. 승인된 짝 S/Q와 동일 P10 Linux ELF·서명 설치 입력이 필요한 제품 p95·설치 수용은 **BLOCKED**다. 비서명 LayeredV2 8,194·16,388 희소 공개 질의와 16,388 warm A/B는 위 중앙 실행에서 검증했다. 비서명 단일 질의 비교는 출하 프로필의 장시간 open-loop 검증을 대체하지 않는다. [승인 입력 원장](../../nov-24-native-enhancement/tickets/V03-signed-release.md)
