# 4K SourceAdvance 제품 검증

4,096개 파일을 한 번의 `SourceAdvance`로 게시한다. 전체 제품 시나리오는 단일 초기 요청의 100만 논리 읽기 한도와 전체 1,200초를 유지하고, 변경·삭제, overlay 종료와 두 차례 재시작을 확인한다. 독립 ANN4K의 필터별 품질은 같은 동결 후보의 별도 본문에서 확인한다. [두 selector와 합격 조건](04-product-acceptance.md#고정한-실행과-판정)

## 현재 인계점

**완료.** 중앙에서 Lance W1 3/3, ANN 진단 2/2, 현행 multipart 정산 4/4, macOS writer timeout 1/1, Linux 이미지 회귀 2/2를 확인했다. [07 증거 원장](../dec-8-index-closeout/EVIDENCE.md#semantic-exacts)

**잔여.** 빌드와 검증 관리가 macOS quiet-host 확보 뒤 같은 W2 후보에서 ANN4K → Product4K Off를 실행한다. Linux 제품 검증은 기존 Root/F의 승인 ELF·XFS 공급을 기다린다. [07 잔여 계획](../dec-8-index-closeout/REMAINING.md#semantic-validation)

## 착수 순서

| 경계 | 실패 뒤 확인할 항목 |
| --- | --- |
| [00 · 최종 감사](00-final-audit.md#작업과-종료-조건) · [04 · 제품 수용](04-product-acceptance.md) | 중앙의 동일 후보 receipt에서 첫 실패와 공통 소스·resolver를 확인한다. 비용 귀속에 증거가 부족하면 중앙의 기존 Record admission을 사용한다. |
| [01 · 비용 귀속](01-attribution.md) | 초기 게시, owner 처리, 증분·overlay 검색을 구분하고 관측 구간만 판정한다. |
| [02 · 쓰기 배치](02-path-write-batching.md) · [03 · 경로 posting](03-path-posting-blocks.md) | 초기 게시에서 scratch 제출 또는 경로 맵 설치·자식 검증이 실패를 설명할 때 해당 생산자에 연결한다. |
| [07.5 · Root/F 인수](../nov-20-native-cutover-closeout/tickets/07-product-qualification.md#ann과-hybrid) | 물리 reclaim·reopen, build/search/restore fallback 0, 서명 설치 신원은 현행 출하 후보의 별도 증거를 결속한다. |

11월 채팅 배정, PID 및 당시 제품·ANN 실행 결과는 Git preimage에 보존했다. [이전 인계·실행 기록](../../ARCHIVE-INDEX.md#2026-12-12-r09-product-qualification-summaries)
