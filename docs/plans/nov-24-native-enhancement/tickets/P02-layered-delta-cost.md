# P02 · Native Layered DELTA 쓰기 증폭

TEXT가 Q의 Layered 루트·파티션·객체 쓰기를 측정한다. S 생산자 비용은 [S02](S02-single-edit-delta.md), 보호 Source Pack의 읽기와 포맷 선택은 [03 Pack](../../dec-8-index-closeout/REMAINING.md#pack-cutover)이 소유한다.

## 현황

### 12월 11일 · 첫 Q 단독 Layered V2 Off

12월 12일 중앙에서 Q `34871d2fd`의 Rust exact **2/2 · exit 0 `VERIFIED`**를 확인했다. 승인 Linux XFS writer·verifier·quota·lease가 없어 Small Off는 **BLOCKED · 본문 0건**이다. 기존 요청은 writer 입장부터 잇는다. [중앙 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC11-P02-small42-layered-off-main-successor-v2.json) · [원 실행 계약](../../../../tools/benchmark/retrieval/README.md#native-delta)

DELTA 시간과 독립 FULL 점수·구축·질의 분리 Python 회귀는 Q `f7fe107b4`에서 **7/7 · exit 0 `VERIFIED`**다. Q `a2417d356`의 v5는 대조용 rank 조회를 마지막 계측 종료 뒤 검증 전용 재개방으로 옮긴다. 교체 직후와 재시작 후의 정확한 ViewRef를 읽으며 이 조회는 후속 단계의 캐시와 리소스 표본에 들어가지 않는다. v5 후계 회귀는 **NOT_RUN**이며 기존 Small Off 요청에 이 입력을 전달했다. [v4 중앙 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC12-P02-native-timing-boundaries-v1/f7fe107b4-central-fixture/terminal.json) · [v5 조회 경로](../../../../crates/quanta-index-searchd-harness/src/scale/native_index/full_parity.rs#L31) · [v5 Python 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC12-P02-native-timing-boundaries-v1/p02-independent-full-read-isolation-a2417d356.json) · [v5 Small Off 입력](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-P02-small42-layered-off-main-successor-v2/p02-small-off-isolated-oracle-a2417d356.json)

Native 실행 기록에는 공용 증거 판독을 포함한 Python 판정 소스 13개의 SHA-256을 담는다. 제품 검증 중 프로필·증거 판독·타임라인·유한 수 검증 파일이 바뀌면 성공 영수증을 발행하지 않는다. 중앙 Python exact는 동결 Q `b9ed1d604`에서 **8/8 · exit 0 `VERIFIED`**다. 기존 Small Off 요청에서는 선택한 후보의 Python 입력을 동결 Rust 입력과 함께 결속한다. [후계 중앙 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC12-P02-native-validation-provenance-v1/b9ed1d604-central-fixture/terminal.json)

독립 FULL 보고서는 동일 경로의 owner·Source 지문이 모든 질의와 삭제 후 재시작에서 유지되고 경로별로 고유한지 확인한다. 질의 점수는 각 독립 FULL의 점수 비트와 대조한다. 중앙 Python exact는 동결 Q `85d318601`에서 **6/6 · exit 0 `VERIFIED`**다. [중앙 종단](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC12-P02-native-full-source-parity-v1.json)

## 작업 범위

1. 동일 승인 XFS writer에서 Q 단독 Small 16파일·seed 42·LayeredV2·Off를 한 번 실행한다. FULL → 한 파일 교체 → frontier-only no-op → 삭제 → 재시작을 순서대로 잰다.
2. 교체 직후 16파일과 재시작 후 15파일을 각각 독립 FULL과 비교한다. 두 시점의 경로·순위·BM25 점수 비트·owner/Source 지문을 남긴다. 단계 시간, 대조용 조회 시간과 독립 FULL 구축 시간을 각각 기록한다.
3. Small Off 수락 이후 1·100·1,000파일 변경, 동일 본문 rename과 반복 편집·compaction을 기존 확대 계측에서 판정한다. Tree `Reuse`와 Layered `AuthenticatedReuse`, 루트·파티션·posting·객체 read/write/sync 및 피크 디스크를 같은 입력에 결속한다.

## 완료 조건

- [ ] 한 회차의 원 실행·단계 시간·독립 FULL 비교를 중앙 종단에서 확인한다.
- [ ] 확대 계측으로 루트 크기·레이어 수·재사용 수에 따른 비용과 병목을 확인한다. 고정 뷰·reopen·compaction·pin 회수는 [07 제품 수락](../../nov-20-native-cutover-closeout/tickets/07-product-qualification.md)의 기존 분모를 사용한다.

[이전 동결·실패·계측 이력](https://github.com/josongmin/quanta-index/blob/ca8bb7cdd579e0274d909283b963bd81ddb81b95/docs/plans/nov-24-native-enhancement/tickets/P02-layered-delta-cost.md)
