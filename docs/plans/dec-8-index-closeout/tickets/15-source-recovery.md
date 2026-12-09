# 15 · 손상 Source의 독립 FULL 복구

**W1 준비 → W2 J02 · D02/D01 채널.** [05](05-source-authority.md) 명부의 wire가 정해지면 Q Catalog old-root verifier·independent FULL·selection 소비를 연결한다. Q authority/선택 코드의 동일 hunk는 [13](13-c1-publication-replay.md)과 하나의 합류 담당이 적용한다. [22](22-lexical-pack-cutover.md)는 D02의 내구 보유와 기존 restore-forward를 소비한다.

1. 손상된 old body의 정확한 leaf/edge 역할에서만 예외를 허용한다. Catalog·History·다른 보호 참조와 공유한 digest, 외래 명부, 바뀐 body/cut/policy는 거절한다. old-root 검증을 후보 준비와 절체 직전 모두 같은 authority API에서 수행한다.
2. W2 로컬 fixture에서 S01 독립 권위로 새 FULL·FD6 census 및 BOOT closure를 만든다. 손상 leaf 본문을 읽지 않는지 계수하고, 검증된 후보에만 기존 fsync·예상 HEAD CAS·terminal replay를 적용한다. W3 signed launcher는 [04](04-signed-inputs.md)의 승인 image SHA·역할과 실제 실행 FD를 결속한다. 동일 inode 내용 변경·다른 inode 교체·불완전 seal을 검증과 exec 사이에 주입한다. 변조 fixture의 자식 시작·CAS·BOOT 효과는 0이다.
3. **종료.** 실제 `recover-native`에서 old body leaf 제거 → 독립 FULL → durable CAS → 새 PID의 SDK Source/History/검색을 같은 명부와 대조한다. ENOSPC, stale HEAD, 취소, CAS 전 SIGKILL은 정상 기존 선택·pin 보존과 성공 CAS 0이다. CAS 후 ACK 유실은 동일 terminal·추가 CAS 0과 완전한 새 view를 요구한다. 정상 이전 pin과 손상 leaf를 읽는 요청의 typed 실패를 따로 검증한다. 서명 실행과 V5→V7 운영 인수는 [31](31-release-operations.md)이 소유한다. [D01](../../nov-24-native-enhancement/tickets/D01-durable-recovery.md) · [D02](../../nov-24-native-enhancement/tickets/D02-pin-scrub-rebuild.md)
