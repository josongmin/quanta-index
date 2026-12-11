# I01 · 원문 매치 전수 순회

전체 검색·치환이나 자동 편집이 이 API를 전제로 나갈 때 제품 수용이 필요하다. 06·17과 04·05의 기존 요청에서 확인한다. [보호 검색 원장](../../dec-8-index-closeout/REMAINING.md#protected-search)

## 현황

공개 SDK·CLI, 고정 뷰 커서와 요청 예산은 main에 있다. exact-path를 지정한 요청은 digest가 일치해도 다른 경로의 행과 커서를 거절한다. 공용 Contract를 단발·retained SDK 응답에서 사용한다. 새 exact는 중앙에 접수됐고 종단은 아직 없다. [공용 응답 검증](../../../../crates/quanta-index-contract/src/native_protocol/text_matches.rs#L388) · [중앙 Contract 요청](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/inbox/DEC12-17-i01-exact-path-response-contract-v1.json)

## 작업 범위

출하 바이너리의 `InstalledOriginalCustodyV2`에 보호 조회 권한 공급을 연결한다. 같은 설치에서 요청 UID·repo·revision·view·SourceCut을 승인하고, 독립 Original에서 manifest digest를 읽어 그 관측을 재개방한다. 승인 공급은 **BLOCKED**다. [설치 구현](../../../../crates/quanta-index-searchd-runtime/src/native_product/installed_prepared_v2.rs) · [설치 권위와 오너](../../dec-8-index-closeout/REMAINING.md#protected-search)

## 후보 순서 재사용 검증

기존 중앙 06·17에서는 동일 Source cut·instance에서 재평가/보관 순서의 경로·byte 범위, 변경된 커서 거절과 취소 시 페이지 원자성을 확인한다. 이전 수치와 실패 이력은 각각 동결 입력에 귀속한다. [이전 전체 원장](https://github.com/josongmin/quanta-index/blob/ca8bb7cdd579e0274d909283b963bd81ddb81b95/docs/plans/nov-24-native-enhancement/tickets/I01-match-occurrences.md#후보-순서-재사용-검증)

## 완료 조건

- [ ] 승인 설치의 공개 소비자를 끝 페이지까지 실행하고, 독립 원문 스캔과 UTF‑8·NFC·CRLF의 파일·byte 범위를 대조한다. 동일 파일 반복·페이지 경계와 멀티라인 거절을 포함한다.
- [ ] 예산 만료·취소에서 부분 완료 신호가 없고, 후속 Source에는 이전 범위를 적용하지 않음을 확인한다.
- [ ] 같은 scope의 고정 뷰 이어 읽기와 외래·누락·만료 grant 거절을 판정한다. [현재 제품 수락](../../dec-8-index-closeout/REMAINING.md#protected-search)
