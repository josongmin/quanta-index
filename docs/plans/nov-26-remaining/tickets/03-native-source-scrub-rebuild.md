# 03 · Native Source 전수 감사와 안전 재빌드

**기존 소유자:** [D02 · Pin 정산과 손상 감사·재빌드](../../nov-24-native-enhancement/tickets/D02-pin-scrub-rebuild.md). 이 문서는 D02의 남은 통합·제품 수용 조건을 좁혀 기록한다. 새 scrub 실행기나 별도 복구 오너를 만들지 않는다. Source 원본과 cut은 [S01](../../nov-24-native-enhancement/tickets/S01-corpus-reconciliation.md), 객체 설치·게시·ACK 경계는 [D01](../../nov-24-native-enhancement/tickets/D01-durable-recovery.md), 동일 서명 후보의 최종 수용은 [V03](../../nov-24-native-enhancement/tickets/V03-signed-release.md)에 인계한다.

## 현재 경계

- **합류 인계.** 최초 동결 Q `28784da26`에는 `source_scrub_progress.rs`와 `source_scrub_page.rs`가 없었으나, Q main의 `e7d21994c`에 영속 페이지 API가 합류했다. main `b2651153a`에는 `07abd838b`·`a27c90b86`·`b8e303100`의 bounded 보존 scope/target 조회, fixture 변조 확인, 완료 뷰의 generation 결속 재감사까지 합류했다. D02 로컬 브랜치의 선택 본문은 Catalog **6/6**, Runtime UDS **3/3 PASS**였다. `901ba8416`의 로컬 Catalog lib는 **468/468 VERIFIED**이고, 서명 설치본은 **NOT_RUN**이다. [전체 Catalog 검증](../../oct-22-finalizing/VALIDATION.md#nov-29-integration-follow-up) [실행 범위](../../nov-24-native-enhancement/tickets/D02-pin-scrub-rebuild.md#수리-절차) Q main `688493c12`에서 `source_scrub` 자동 유지보수를 기존 pump에 연결했다. 로컬 데몬의 정기 순회·재시작·손상 후 후속 범위 검사는 **1/1 VERIFIED**다. 후속 구현이 주기별 전역 명부와 항목별 조회를 추가했다. 권위 Source로부터 독립 FULL 검증과 절체·서명 설치본 수용은 남았다.
- **로컬 `VERIFIED`:** 명시적으로 선택한 exact 뷰의 bounded Source owner/body 페이지, 격리된 뷰의 maintenance pin, 재시작 후 다음 페이지, 실패한 페이지의 진행 보류와 경합 CAS를 확인했다. Catalog pin `ea172a13` 1/1, Runtime 페이지 `67075a3d` 1/1, Catalog 퇴역·진행 `616537b1` 1/1, Runtime 재시작 `3ae68f74` 1/1이다. CAS `2b88ead7` 1/1은 안정된 Q cohort에 현행 Catalog 파일 4개의 동일 바이트를 적용한 **격리 실행**이다. [페이지 API](../../../../crates/quanta-index-searchd-runtime/src/native/source_scrub_page.rs) · [영속 진행](../../../../crates/quanta-index-catalog/src/native/authority/source_scrub_progress.rs) · [D02 증거](../../nov-24-native-enhancement/tickets/D02-pin-scrub-rebuild.md#수리-절차)
- **미완료.** 격리 뒤 권위 Source의 독립 FULL 구축·검증과 CAS 절체는 S01의 전체 파일 manifest와 Source cut이 필요하다. 서명 설치본 수용은 V03에서 같은 Q/S 후보로 검증한다.

**자동 감사의 범위.** `688493c12`는 선택형 `source_scrub` 설정을 기존 자동 유지보수에 결속한다. `round_interval_ms`, `rescan_interval_ms`, `round_timeout_ms`, `work_limits`, `page_limit`을 명시하며 생략하면 비활성이다. Catalog는 cycle·workspace/epoch·상한 sequence·active generation·다음 시각을 저장한다. 일정 테이블은 활성화 후 첫 영속 상태 기록에서만 생성된다. 이 테이블을 정의하지 않은 이전 바이너리는 해당 Native 카탈로그를 포맷 단계에서 거절한다. 소유자 맵을 읽을 수 없는 뷰는 격리를 커밋한 뒤 해당 cycle의 미검사 수에 넣고 다른 범위를 처리한다. 중단 시에는 저장된 커서에서 재개한다. 최초 구현은 범위별 상한을 고정했다. 아래 후속 구현은 감사 명부 전체를 한 Catalog 스냅샷에서 동결한다.

Catalog 후보 `d38b0b86e`의 `./scripts/cargow nextest run -p quanta-index-catalog --lib` 집중 실행은 **8/8 VERIFIED · exit 0**이었다. 상한 뒤 게시 제외, 미검사 수의 주기 전이, stale CAS, 재시작과 손상 거절을 포함한다. 합류 코드와 같은 후보 `701971438`에서 `-p quanta-index-searchd-runtime --test native_product_process`의 `native_daemon_resumes_scheduled_source_scrub_after_restart` **1/1 VERIFIED · exit 0**이다. 앞선 10초 관측 시도가 시간 초과한 뒤 기존 데몬 fixture의 30초 watchdog을 사용했다. 서명 설치본 검증은 **NOT_RUN**이다. [Catalog 실행](/private/tmp/quanta-d02-schedule-proof.hSXV8ZXP/catalog-facade.log) · [데몬 실행](/private/tmp/quanta-d02-schedule-proof.hSXV8ZXP/process-promotion.log)

**오프라인 운영 조회.** Q main `336f20677`의 `quanta-index-searchd inspect-native-source-scrub --config ABS --config-digest SHA256`은 기존 StateRoot를 독점 임대한 상태에서 보호된 Catalog 스냅샷의 일정 행을 읽는다. 실행 중인 데몬이 root를 소유하면 거절한다. stdout의 `configured`는 제공한 설정의 활성 여부이고, `schedule`은 디스크의 영속 상태다. 일정 테이블이 없으면 `schedule: null`이고, 설치된 테이블의 단일 행이 없거나 digest가 다르면 상태를 출력하지 않고 오류로 끝난다. `schedule`은 시각 또는 진행 범위·상한·감사 세대와 현재/직전 cycle의 미검사 수를 제공한다. 읽은 상태는 영속 스케줄 한 건이다. `completed_cycles`는 순회의 종료 횟수다. 최신 감사 전이 검사 `2cc0738ef`를 포함한 `573e927e8` 후보에서 Catalog **2/2**, 실제 데몬·CLI **2/2 VERIFIED · exit 0**이다. 합류 코드와 후보의 생산·테스트 파일은 동일하다. [Catalog 로그](/private/tmp/quanta-d02-inspect-proof.W1JEaNUH/catalog-proof.log) · [프로세스 로그](/private/tmp/quanta-d02-inspect-proof.W1JEaNUH/process-proof.log)

**명부 동결과 운영 조회.** 한 SQLite 트랜잭션에서 보존 floor와 exact 뷰를 확인하고 cycle에 결속한다. 명부 확정 뒤 게시된 뷰는 다음 cycle에서 검사한다. 감사 전 퇴역한 항목은 `retired`로 정산한다. 페이지를 모두 감사한 뷰는 `audited`, 영속 격리 상태에서도 감사를 마친 뷰는 `quarantined`, Source owner map을 읽을 수 없어 격리하고 감사를 마치지 못한 뷰는 `unresolved`다. 결과와 스케줄 커서를 같은 CAS에서 저장한다. 다른 cycle의 명부로 넘어갔으면 이전 페이지 커서를 거절한다. 명부 생성이 WorkBudget을 초과하면 전체 롤백하고 그 cycle에 `roster_work_limited: true` 상태를 남긴다. 그 cycle은 보존 뷰의 기존 순회로 계속하며, 다음 cycle에 명부 동결을 다시 시도한다. [운영 명령](../../../operator/state-cutover-runbook.md#offline-source-scrub-status) · [스케줄러](../../../../crates/quanta-index-searchd-runtime/src/native/source_scrub_schedule.rs)

**11월 30일 로컬 합류.** Q main `a0b24dcb9`의 소스는 데몬·CLI 검증 후보 `288f9cb09`와 동일하다. `./scripts/cargow --lane main-review-validation-lane nextest run -p quanta-index-searchd-runtime --test native_product_process --no-default-features --locked --offline --no-tests fail -E 'test(native_source_scrub_) | test(native_daemon_resumes_scheduled_source_scrub_after_restart)'`는 실제 **3/3 VERIFIED · exit 0**이었다. 5개 뷰의 항목별 결과·두 페이지·오래된 커서 거절, 경합 lease·미설치 root 거절, 12개 뷰의 불충분한 동결 예산 이후 감사 계속 및 이전 명부의 소규모 정리를 검증했다. `quanta-index-searchd --lib`의 검사·preflight 파서 집중 실행은 **2/2 VERIFIED · exit 0**이다. [실제 데몬·CLI](/private/tmp/quanta-d02-roster-proof.a09ehRz4/process-pump-owner.log) · [파서 실행](/private/tmp/quanta-d02-roster-proof.a09ehRz4/parser.log)

Catalog lib 집중 실행 `-E 'test(source_scrub)'`에서 **14/14 VERIFIED · exit 0**으로 기존 진행·격리·일정과 명부 회귀를 확인했다. 명부의 증거 없는 완료는 거절하며 퇴역 floor, WorkBudget rollback, 동결 뒤 게시 제외, 기존 일정 JSON을 포함한다. 일정 codec과 CAS 구현을 분리한 최종 후보 `288f9cb09`에서 다시 실행해 같은 **14/14 VERIFIED · exit 0**을 확인했다. `just rust-derive-allowlist`는 통과했다. `just rust-module-cycles`는 기준 `8248cbb32`와 같은 기존 위반 5건으로 exit 1이며 D02가 추가한 위반은 없다. [Catalog](/private/tmp/quanta-d02-roster-proof.a09ehRz4/catalog-split.log) · [기준 모듈 검사](/private/tmp/quanta-d02-roster-proof.a09ehRz4/module-cycles-baseline.log) · [D02 모듈 검사](/private/tmp/quanta-d02-roster-proof.a09ehRz4/module-cycles-final.log)

## 마감한 회귀

| 우선순위 | 트리거와 실패 | 합류한 수리 |
| --- | --- | --- |
| P2 | 진행 증거 없이 active 뷰를 소비하면 실제 페이지를 실행하지 않은 뷰도 `audited`로 조회됐다. | 정산 CAS가 같은 트랜잭션에서 선택 generation 완료, 영속 격리 또는 인증된 퇴역 floor를 확인한다. [정산](../../../../crates/quanta-index-catalog/src/native/authority/source_scrub_roster.rs#L416) |
| P2 | 동결 명부 전수가 한 라운드 예산을 넘으면 매번 롤백돼 기존 감사도 중단됐다. 이전 명부 정리도 한 페이지 정리 비용이 예산을 초과하면 같은 페이지에서 반복 정지했다. | 동결 거절을 영속 상태로 기록하고 해당 주기의 순회를 계속한다. 정리 거절은 다음 라운드에서 페이지 크기를 줄여 재시도한다. [스케줄](../../../../crates/quanta-index-searchd-runtime/src/native/source_scrub_schedule.rs#L101) |
| P2 | 항목이 있는 마지막 페이지도 다음 커서를 발급해 운영자가 추가 빈 페이지를 읽게 됐다. | 다음 키가 있는 경우에만 cycle에 결속된 커서를 발급한다. [페이지](../../../../crates/quanta-index-catalog/src/native/authority/source_scrub_roster.rs#L605) |

## 남은 코드와 불변식

**Catalog CAS 전이 보강 완료.** active 뷰나 generation 교체, 같은 범위의 상한 변경, 커서·scope 역행을 저장 전에 거절한다. active 뷰를 정산할 때만 같은 범위의 해당 sequence로 전진한다. 거절 뒤 저장 행, 재시작, 다음 범위 이동과 미검사 수 정산을 실제 SQLite CAS에서 검증했다. 수정 전 재현 **1건 실패**, 수정 후 Catalog scrub **9/9 `VERIFIED`**다. [실행 명령과 결과](../../oct-22-finalizing/VALIDATION.md#nov-29-integration-follow-up) · [저장 전이](../../../../crates/quanta-index-catalog/src/native/authority/source_scrub_schedule_cas.rs)

**정기 감사의 진행 계약.** 이미 진행 중인 구형 스케줄은 이전 경로에서 끝낸다. 새 cycle은 명부를 생성하고, 감사 도중 재시작하면 같은 exact 뷰의 마지막 커밋 페이지와 generation에서 재개한다. [영속 진행 행](../../../../crates/quanta-index-catalog/src/native/authority/source_scrub_progress.rs#L322)

1. **페이지·격리의 실패 의미를 유지한다.** 인증된 Source owner map과 선택 뷰를 매 페이지 대조하고, 격리된 뷰에도 유지보수 pin만 허용한다. 일반 조회의 격리 거절은 유지한다. 모든 선택 행의 record와 body를 검증하고 손상 객체를 참조하는 뷰를 영속 격리한 뒤에만 진행 CAS를 커밋한다. 취소·기한·예산 거절, 객체 누락/변조, 잘못된 cursor, 경합 또는 프로세스 중단은 정상 0건이나 전수 완료가 아니다. 실패한 페이지는 마지막 커밋 위치에서 재시도하며, 이미 격리된 뷰에서도 후속 손상을 찾는다.
2. **권위 Source에서 새 incarnation을 독립 FULL로 만든다.** S01의 인증된 파일 집합·본문 digest·Source cut을 고정하고, 손상된 Q 객체를 입력으로 재사용하지 않는다. 별도 인스턴스에 FULL을 구축한 뒤 독립 manifest의 경로·바이트·해시와 공개 SDK 검색 결과를 대조한다. 검증된 후보만 예상 head에 대한 CAS로 교체하고, 동일 요청·cut의 재시도와 ACK 유실에서 게시 receipt가 하나인지 확인한다. 교체 전 실패·ENOSPC·stale head에는 기존 정상 뷰와 pin을 보존한다. 교체 후에도 옛 격리 뷰를 임의로 정상화하지 않고, pin 해제와 보존 floor를 지난 객체만 회수한다.

## 합격 증거

- **기능:** 여러 뷰와 두 개 이상의 손상 객체를 가진 서명 설치본에서 주기 감사가 전체 대상·미검사 범위·완료를 정확히 보고한다. 손상 발견 뒤 서비스를 강제 종료·재시작해 같은 cut의 다음 페이지를 처리한다. Source record 길이/본문 불일치, 삭제·같은 크기 변조·symlink 대체, 외래 cut·퇴역·동시 실행을 포함한다. 정상 뷰 검색은 지속되고 격리 뷰의 일반 조회는 거절된다.
- **복구:** 같은 승인 Q/S 후보에서 독립 Source manifest와 FULL 결과를 대조하고, CAS 전·후 중단 및 ACK 유실을 재실행한다. 공개 SDK의 파일 집합·점수/결과를 독립 정답과 비교한다. 구형 root의 `RebuildRequired`와 위조 root의 `CorruptObject`를 구별한다. 혼합 결과, 중복 교체 receipt, 손상 후 정상 0건은 실패다.
- **운영:** 다른 활성 pin을 보호한 채 마지막 pin 해제 뒤 [E07](../../oct-22-finalizing/E07-performance-operations.md)의 60초 물리 회수와 디스크 압박 복귀를 같은 설치 후보에서 측정한다. 현재 로컬 pin·Layered 회수 통과는 이 제품 측정을 대체하지 않는다. 위 세 설치본 범위는 현재 `NOT_RUN`이다.
