# Documentation and Ticket Recovery Index

Status: `HISTORICAL RECOVERY INDEX`

Accepted contracts live in [ADRs](adr/README.md); full-product scope lives in
[Oct-22 SSOT](plans/oct-22-finalizing/README.md). Current Native cutover work is
owned by the [Nov-12 plan](plans/nov-12-native-cutover/README.md), and C0/P09
execution is owned by the [Nov-12 verification packet](plans/nov-12-bugbash-c0-p09/tickets/B05-final-verification.md).
Historical commands, counts and receipts do not qualify newer source.
Dated sections describe their then-current paths. The Oct-22 epics own full-product scope;
[Nov-5 bugbash](plans/nov-5-indexing-bugbash/README.md) owns current Native indexing performance RCA and new packets.

## Historical record recovery

<a id="dec14-dec8-remaining-history"></a>

### 2026-12-14 Dec 8 작업 원장 원문

정리 직전 작업본의 345줄은 미커밋 변경까지 포함해 보관했다. [보관 원문](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/retired-plans/docs/plans/dec-8-index-closeout/REMAINING-2026-12-14.md) · [현행 잔여 작업](plans/dec-8-index-closeout/REMAINING.md) · [검증 근거](plans/dec-8-index-closeout/EVIDENCE.md)

작업본 SHA-256은 `1eb588b33c15fd5b88718d9fc4a985a89f17ad2f3a31e0a5a3f356936b4a5921`이다. 추적되었던 이전 버전도 Git에서 조회할 수 있다.

```sh
git show 1f549fc5b940648327d15a2570516c4f7cd81d67:docs/plans/dec-8-index-closeout/REMAINING.md
```

<a id="dec8-packet-compaction"></a>

### 2026-12-11 Dec 8 문서 압축

[남은 작업](plans/dec-8-index-closeout/REMAINING.md) · [Prepared ADR](adr/NOV-23-001-repomap-retirement-and-source-custody.md#dec8-prepared-product-custody) · [S Source ADR](../../semantica-codegraph-v2/docs/adr/ADR-0066-index-access-keeps-source-and-completion-authority.md#complete-source-observation)

Q의 02·04·07·11·13·14·17·18·31 티켓과 S의 이전 인터페이스·작업 목록은 아래 Git 이력에서 회수한다. [이전 워크트리 연결 정리 근거](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/artifacts/DEC11-CENTRAL-already-retired-worktree-attachment-custody.json)

```sh
git ls-tree --name-only 539e4a35abec1e2fb63a62a80b09eae3279f3b80:docs/plans/dec-8-index-closeout/tickets
git show 539e4a35abec1e2fb63a62a80b09eae3279f3b80:docs/plans/dec-8-index-closeout/EVIDENCE.md
git -C ../semantica-codegraph-v2 show 97276b8c758ef54235b30fe1b5d5524005021054:docs/plans/dec-4-misc/epics/INTERFACES.md
git -C ../semantica-codegraph-v2 show 97276b8c758ef54235b30fe1b5d5524005021054:docs/plans/dec-4-remaining-work/remainings-1.md
```

남은 안내용 티켓과 번호표의 마지막 원문은 같은 Git 디렉터리에서 회수한다. 제품 작업과 원 검증은 각각 [남은 작업](plans/dec-8-index-closeout/REMAINING.md)과 [검증 근거](plans/dec-8-index-closeout/EVIDENCE.md)가 관리한다.

```sh
git ls-tree --name-only 668fa24912402d752e1c2ea5e3b38426c83e8967:docs/plans/dec-8-index-closeout/tickets
```

<a id="v03-completed-snapshots"></a>

### 2026-12-11 V03 완료 회귀와 이전 후보

P08 종료, 과거 P07 준비, 로컬 출하 정책의 상세 기록은 정리 전 V03에서 복구한다. [현재 V03 수락](plans/nov-24-native-enhancement/tickets/V03-signed-release.md#완료-조건)

```sh
git show ff2fe946625827413f025b0a929d31f22cbd2508:docs/plans/nov-24-native-enhancement/tickets/V03-signed-release.md
```

<a id="dec8-incremental-ticket-preimages"></a>

INC-01·INC-03과 Nov-26 티켓의 원문은 압축 직전 `cda2a80328c07bac9bc5996c0b7e20cc3ef9c4a6`에 있다. [현재 담당과 기존 수락](plans/dec-8-index-closeout/EVIDENCE.md#q-inc-index)

```sh
git ls-tree --name-only cda2a80328c07bac9bc5996c0b7e20cc3ef9c4a6:docs/bugbash/nov-20-native-delta-cost/tickets
git ls-tree --name-only cda2a80328c07bac9bc5996c0b7e20cc3ef9c4a6:docs/plans/nov-26-remaining/tickets
git show cda2a80328c07bac9bc5996c0b7e20cc3ef9c4a6:docs/plans/remainings-2.md
```

### 2026-12-10 Q02 protected scope compaction

The [Native custody ADR](adr/NOV-07-001-native-index-execution-and-custody.md#protected-repository-search-and-rank-continuation)
records the landed contracts. The [current protected-search work](plans/dec-8-index-closeout/REMAINING.md#protected-search)
retains manifest-backed search and pending validation. The old owner candidates,
original evidence paths and worktree custody can be recovered from this revision.

```text
git show be659c56d298ea8b32f795ece5e63de164854e72:docs/plans/dec-8-index-closeout/tickets/06-query-scope.md
```

### 2026-12-10 Q03 lexical pack compaction

Recover the complete pre-compaction Q03 ticket from
`953a90f2300866e6ba9e9e224ca24774990b1075` for intermediate candidates,
per-run diagnostics, historical measurements and original receipt paths.

```text
git show 953a90f2300866e6ba9e9e224ca24774990b1075:docs/plans/dec-8-index-closeout/tickets/03-lexical-pack-experiment.md
```

Recover the full W0 public run and intermediate fixture and parser records
from the last unabridged ticket before the follow-up compaction.

```text
git show d1485f222ebb4bcfdac5b06337459842a55021a7:docs/plans/dec-8-index-closeout/tickets/03-lexical-pack-experiment.md
```


Recover the unabridged W1 audit for intermediate candidates, compile repairs,
original measurements and the first host-observation failure.

```text
git show 510e2c2fa19bd12108687d826de9bf6b367985f5:docs/plans/dec-8-index-closeout/tickets/03-lexical-pack-experiment.md
```

The seven retired 03 worktrees are recoverable by name under
`refs/archive/worktree-cleanup-20261210/codex/`. Central validation rebound
future source materialization to the immutable W0 commit and recorded each
retired path, commit and tree. [Central custody record](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-03-retire-predecessor-worktrees-custody-v1.json)

The final lane-owned `dec10-03-w0-log-boundary` checkout and branch were removed
after central released the path. Recover commit `9a3964dfc283b9a2fb96b8d3f28e2d9c5727c65b`
and tree `1bffb970e7ce175ffe4ded981678b03ff66dad67` from
`refs/archive/dec10-lane03/w0-log-boundary-v1`. [Central release record](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-03-w0-log-boundary-checkout-release-v1.json)

The lane-owned `dec10-03-w1-typed-source` checkout and branch were removed
on December 11. The archive ref
`refs/archive/worktree-reconcile-20261211/dec10-03-w1-typed-source/head`
preserves original commit `984589f3b48b`, tree `29bd338b60aa`. Its ten owned
blobs equal those in the distinct central candidate `5c901ce41a69`. The
central checkout still supplies the pending W1 gate.
[Reconciliation record](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/main-reconciliation-20261211/worktree-reconciliation.md)

The [Native custody ADR](adr/NOV-07-001-native-index-execution-and-custody.md#experimental-sourcerecord-pack-reads)
records the landed W0 decision. The [current Pack gate](plans/dec-8-index-closeout/REMAINING.md#pack-cutover)
owns the W0 runtime, candidate intake and W1 implementation.

### 2026-11-28 Local integration and ticket compaction

The pre-edit tracked bodies for this pass are in
`fc056179d3aee56a01b8ddf106b725b6672e5028`. Use
`git show fc056179d3aee56a01b8ddf106b725b6672e5028:<path>` to read the exact
version of each compacted packet.

| Path | Recovered detail and current owner |
| --- | --- |
| `docs/plans/nov-20-native-cutover-closeout/tickets/01-q-regressions.md` | Previous build, capacity, compiler and module-policy chronology. [01](plans/nov-20-native-cutover-closeout/tickets/01-q-regressions.md#완료-조건) retains final candidate checks. |
| `docs/plans/nov-20-native-cutover-closeout/tickets/08-release-activation.md` | Prior staged dependency checks, Linux candidate handoff and local P12A outcomes. [08](plans/nov-20-native-cutover-closeout/tickets/08-release-activation.md) owns signed release and activation. |
| `docs/plans/nov-24-native-enhancement/tickets/Q03-regex-budget.md` | Individual retries, candidate-policy diagnostics and exact local run records. [Q03](plans/dec-8-index-closeout/EVIDENCE.md#j04-regex-budget-closeout) retains the fixed regression and signed acceptance handoff. |

The [execution ADR](adr/NOV-12-002-execution-admission-and-terminal-recovery.md#test-collection-cancellation-and-coverage)
and [Native query ADR](adr/NOV-12-001-native-query-and-semantic-engine.md#admitted-sdk-read-reply-ownership)
hold reusable contracts. The [local integration ledger](plans/oct-22-finalizing/VALIDATION.md#nov-28-local-integration-checks)
records the exact executed body counts and pending release evidence.

### 2026-11-24 NC-H checks and source custody

[NC-H](plans/nov-12-native-cutover/tickets/NC-H-history.md) owns the next
paired S/Q run, [03.7](plans/nov-20-native-cutover-closeout/tickets/03-signed-published-cp2.md#history-03-7)
owns the signed installation acceptance, and the
[History ADR](adr/NOV-12-001-native-query-and-semantic-engine.md#native-history-publication-and-read-contract)
records the published contract. The historical results below apply to their
recorded inputs.

| Check | Recorded result |
| --- | --- |
| Q History Runtime and SDK UDS retry | Runtime **4/4** in `6a988b77-fcb1-4851-99be-e7fed604315e`. UDS **1/1** on Q `65ef552d702d` in `9a2a521c-a90e-4e21-8308-68654fd083d8`. The 1,374-file Runtime closure and 1,354-file UDS inputs plus old-Q ELF were checked for their respective runs. |
| Q expanded macOS process roster | **5/5** in `be242edb-e31d-4287-ac88-2702db9db3a0` covered retained History/reopen, Original append, cross-root restore, atomic Source/History and DSL warm/cold. The 2,449-file input matched at start and finish. |
| Q Catalog and exporter | Catalog **9/9** in `61d2f67d-6a74-4215-b711-c76aad391735` on the 382-file closure, including the six 03.7 selectors, two earlier orphan/BOOT cases and single-workspace orphan refusal. The later Catalog **7/7** and Kernel **3/3** owner result used another roster. Source exporter **1/1** in `4bd33309-ca38-4ad2-874b-1f416722f51e` and a budget/cancellation case **1/1** in `f541bfcd-f10a-4ba0-8af3-7a8b6018fa44` on its later input. |
| Original S owner receipts | Production compile exit 0 in `20261122T160639.418133Z-f4c56d306c5e` and CLI compile exit 0 in `20261122T182431.287276Z-c4208e5f9d37`. Original replay **2/2** in `20261122T231637.103774Z-42eab1cab035` and Required DATA **2/2** in `20261122T121408.682064Z-b5d727533865`. Each receipt binds its own input. |
| Focused regressions | Q History selection **43/43**, Q Contract **485/485**, S Legacy V2 codec **7/7** on macOS, isolated checkpoint **1/1**, Watch **4/4**, S registry and completion **74/74**. The preimages identify each run and its input. |

The earlier Required DATA run `20261122T114342.990945Z-9e514429e4ab` selected
two bodies and overflowed the libtest stack. The successful `b5d727533865`
run used the existing dedicated stack worker from S `d75e8d6b987`.

Exact worktree preimages, including prior dirty edits, are indexed by
repository-relative path and SHA-256 in the [preimage manifest](/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov24-nc-h-closeout-db9_yk97/SHA256SUMS).
[Full NC-H history](/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov24-nc-h-closeout-db9_yk97/docs/plans/nov-12-native-cutover/tickets/NC-H-history.md) ·
[Previous 03.7 detail](/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov24-nc-h-closeout-db9_yk97/docs/plans/nov-20-native-cutover-closeout/tickets/03-signed-published-cp2.md).

### 2026-11-23 Benchmark and validation history preimages

The exact worktree preimages and SHA-256 manifest are under
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov23-benchmark-and-rfc-history-czu_m_jc`.
The archive uses the original repository-relative paths and includes prior
worktree edits.

#### Late October run preimages

The [validation ledger](plans/oct-22-finalizing/VALIDATION.md) retains scoped
outcomes under their original headings. The preimage preserves the complete
dated E02 and E07 commands, retry chains and terminal details.

#### Benchmark dispatch and diagnostic preimages

Original dispatch notes and diagnostic transcripts are in the preimages of
the [Nov-5 packet](plans/nov-5-indexing-bugbash/README.md) and
[product qualification](plans/nov-20-native-cutover-closeout/tickets/07-product-qualification.md).
The [capture ADR](adr/OCT-05-002-native-capture-clock-and-index-scope.md)
retains the scoped Gin and B09 outcomes. The archive records the full source,
request, label and result identities for those diagnostics.

### 2026-11-23 Additional execution cohort preimages

The exact worktree preimages, including earlier edits, and their SHA-256
manifest are under
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov23-archived-validation-and-cutover-cohorts-eaatq4a1`.
Each original repository-relative path and heading is recoverable there.

#### Additional October validation cohorts

The [validation ledger](plans/oct-22-finalizing/VALIDATION.md) summarizes older
execution cohorts in their original sections. The corresponding preimage
retains their commands, result bodies, inputs and source identities. The
current ledger and individual epics own acceptance.

#### Older Native cutover cohorts

The cutover ticket preimages retain the original dated attempts, including
qualified results, refusals and abandoned candidates. The [Native cutover plan](plans/nov-12-native-cutover/README.md)
and [closeout queue](plans/nov-20-native-cutover-closeout/tickets/LANES.md)
own the current input and execution order.

#### Earlier benchmark diagnostics

The ADR preimages retain proof identities, raw counts and detailed outcomes
of earlier scoped benchmark runs. The [capture ADR](adr/OCT-05-002-native-capture-clock-and-index-scope.md)
and [cost ADR](adr/OCT-05-004-cost-capacity-and-qualification-boundaries.md)
retain the measurement and qualification contracts.

### 2026-11-23 Old execution and decision preimages

Exact worktree preimages and their SHA-256 manifest are under
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov23-old-rca-and-validation-8flre433`.
The archive keeps the original repository-relative paths. Deleted tracked files
are also recoverable from Git revision `28784da2692e3bd1c2bdf49fe7c50b99fa4f9471`.
Use the worktree preimages for edits that were present outside that revision.

#### Oct-22 execution ledger preimage

The full `docs/plans/oct-22-finalizing/VALIDATION.md` preimage retains original
heading fragments, test identities, attempts, commands and terminal evidence.
The [active validation ledger](plans/oct-22-finalizing/VALIDATION.md) keeps its
current execution evidence and links to the original record for compacted runs.

#### Nov-5 indexing RCA preimage

`docs/plans/nov-5-indexing-bugbash/RCA.md` contains the Nov-5–12 source-bound
diagnostics, including unsuccessful alternatives and the F2 XL and Mixed runs.
The [current RCA disposition](plans/nov-5-indexing-bugbash/README.md) and
[execution plan](plans/nov-5-indexing-bugbash/WORKPLAN.md) own the remaining gates.

#### Tantivy retirement plan preimage

`docs/plans/nov-12-native-cutover/TANTIVY-RETIREMENT.md` preserves the original
Nov-12–19 retirement plan and pre-removal results. The
[engine ADR](adr/NOV-12-001-native-query-and-semantic-engine.md#engine-composition-and-retirement)
records the implemented removal. The [closeout tickets](plans/nov-20-native-cutover-closeout/tickets/README.md)
own release evidence, maintained callers, comparisons and signed recovery.

#### Superseded decision preimages

The original F16 `docs/adr/OCT-10-001-seal-owned-lexical-serving-metadata.md`
records the older seal and identity decision. The
[later lexical ADR](adr/OCT-10-002-shared-paged-lexical-authorities.md) covers
the paged Legacy contract. The exact decision IDs of the former
`docs/adr/MAY-JUN-2026-DECISION-REGISTRY.md` remain in its preimage. The
[ADR index](adr/README.md) continues to link their owning decisions.

#### 2026-12-12 R09 product qualification summaries

The [07 tracker](plans/dec-8-index-closeout/REMAINING.md#semantic-validation) carries checks that still need a verdict. The [07 evidence ledger](plans/dec-8-index-closeout/EVIDENCE.md#semantic-exacts) records closed implementation and the latest execution receipts. Recover the prior dated summaries, old controller readbacks and original log paths from these Git preimages.

```sh
git show b0a4eaf82:docs/plans/nov-20-native-cutover-closeout/tickets/07-product-qualification.md
git show b0a4eaf82:docs/plans/nov-21-bugbash-source-advance-4k/04-product-acceptance.md
git show b0a4eaf82:docs/plans/nov-21-bugbash-source-advance-4k/README.md
```

#### Nov-20 ANN audit preimage

`docs/bugbash/nov-20/findings.md` records the original LanceDB and 4K diagnostic
inputs and outcomes. The [central 07 tracker](plans/dec-8-index-closeout/REMAINING.md#semantic-validation)
holds the later verification and remaining product work.

<a id="retired-nc-b-semantic"></a>

#### NC-B Semantic implementation ticket

The completed implementation ticket was removed from the active tree. The
[07 evidence ledger](plans/dec-8-index-closeout/EVIDENCE.md#semantic-exacts)
holds current source and executed evidence. B129 recorded the focused carry
regression 15/15, B130 recorded the last-pin and recovery group 3/3, and B143
retains the ANN4K pass and Product4K watchdog failure on its recorded cohort.
The preimage keeps the exact file and source identity contract, B133's atomic
refusal, original selectors, and raw evidence references.

```sh
git show 32e706cca1418239401ded02b3098d498e3dbaca:docs/plans/nov-12-native-cutover/tickets/NC-B-semantic.md
```

### 2026-11-23 October and E07 snapshot retirement

The 52 Markdown snapshots formerly under `docs/history/` are retained at
Git revision `28784da2692e3bd1c2bdf49fe7c50b99fa4f9471`. All removed
worktree files matched the recorded Git blobs exactly. List the original paths
or retrieve an individual file from that revision:

```sh
git ls-tree -r --name-only 28784da2692e3bd1c2bdf49fe7c50b99fa4f9471 -- docs/history/
git show 28784da2692e3bd1c2bdf49fe7c50b99fa4f9471:docs/history/oct-10-index-closeout/RFC-CHECKPOINTS-2026-10-21.md
git archive -o /tmp/quanta-index-history-28784da.tar 28784da2692e3bd1c2bdf49fe7c50b99fa4f9471 docs/history/
```

#### Oct-10 RFC and lexical preimages

`oct-10-index-closeout/` contains ten files. `RFC-CHECKPOINTS-2026-10-21.md`
contains the original §23 checkpoints. `RFC-IMPLEMENTATION-CHECKPOINTS-2026-10-21.md`
contains §17.2.3–17.2.4 and §22. The delivery register, lexical design and
integration records, trace plans and packets, audit, and validation through
October 21 have their original filenames. Use the [fixed RFC requirements](rfc/oct-10-native-incremental-vnext.md#23-fixed-full-product-implementation-and-acceptance-ledger),
[legacy lexical ADR](adr/OCT-10-002-shared-paged-lexical-authorities.md), and
[Native index ADR](adr/NOV-07-001-native-index-execution-and-custody.md) for the
active lexical boundaries.

#### Oct-13 Wave 2 preimages

`oct-13-native-incremental-wave2/` contains the residual ledger, 19 W2 ticket
specifications and the writer map. The [Oct-22 DoD](plans/oct-22-finalizing/DOD.md)
maps the original W2 requirements to current epics. The [single-writer rules](plans/oct-22-finalizing/OWNERSHIP.md)
own current file boundaries and handoff.

#### Oct-17 dispatch preimages

`oct-17-index-closeout/tickets/` contains nine files with the earlier dispatch
index, ownership history and seven execution histories. Current assignments and
acceptance are in the [Oct-22 epics](plans/oct-22-finalizing/README.md).

#### Oct-22 validation and W2 preimages

`oct-22-finalizing/oct-10-index-closeout/VALIDATION.md` records the
pre-migration test/platform, semantic compatibility, performance and release
results. `oct-22-finalizing/oct-17-index-closeout/tickets/` contains the nine
pre-migration W2 contract and ownership bodies. Use [current validation](plans/oct-22-finalizing/VALIDATION.md)
for scoped results and the [current epics](plans/oct-22-finalizing/README.md)
for pending acceptance.

#### Nov-5 E07 preimages

`nov-5-indexing-bugbash/` contains `E07-performance-operations.md` and
`E07-WAVES.md`. Current acceptance and measurement rules are in [E07](plans/oct-22-finalizing/E07-performance-operations.md).
The [Nov-5 bugbash plan](plans/nov-5-indexing-bugbash/README.md) owns current
Native indexing RCA and execution.

### 2026-11-23 Native cohort and proof history

The [NC-F cohort summary](plans/nov-12-native-cutover/tickets/NC-F-integration.md#고정-입력별-진행-기록--현재-판정으로-재사용하지-않음)
records historical Runtime291, Java7 and Native2 outcomes. The
[compact-cursor summary](plans/nov-12-native-cutover/tickets/NC-TEXT-build-final.md#historical-compact-cursor-closeout-verification-2026-11-16)
and [Text ADR](adr/NOV-07-001-native-index-execution-and-custody.md#native-lexical-replay-and-cold-build-evidence)
record historical Lexical410, Runtime15, F integration and SDK results. The
[retirement ledger](plans/nov-20-native-cutover-closeout/tickets/06-tantivy-retirement.md)
owns the 128-case execution and signed-release evidence. The
[retirement ADR](adr/NOV-12-001-native-query-and-semantic-engine.md#engine-composition-and-retirement)
records the source cutover. Old checker results retain their original source
scope before or after the removal.

The three exact worktree preimages and their SHA-256 manifest are preserved at
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov23-native-cohort-and-proof-history-y02g2l4t`.

### 2026-11-23 Native supplier and Runtime history

Earlier Root queue and terminated capacity attempts remain recoverable from
the preimages below. [Q regression results](plans/nov-20-native-cutover-closeout/tickets/01-q-regressions.md#runtime-sixty-results)
retain the original 58 Runtime passes and the two repaired bodies. The
[current queue](plans/nov-20-native-cutover-closeout/tickets/LANES.md#root-단일-실행-큐)
owns new execution and exact-input reuse.

The [supplier ADR](adr/NOV-12-002-execution-admission-and-terminal-recovery.md#r25-source-bound-supply)
records the R25 control contract. The [Text ADR](adr/NOV-07-001-native-index-execution-and-custody.md#native-lexical-replay-and-cold-build-evidence)
records Dense recovery and its scoped evidence. The
[R25 owner](plans/nov-20-native-cutover-closeout/tickets/02-semantica-runtime-sdk.md),
[CURRENT signed-install owner](plans/nov-20-native-cutover-closeout/tickets/03-signed-published-cp2.md)
and [NC-TEXT owner](plans/nov-12-native-cutover/tickets/NC-TEXT-build-final.md)
retain their own pending acceptance.

The exact worktree preimages for the five compacted documents and two inbound
link updates, with their SHA-256 manifest, are preserved at
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov23-native-supplier-and-runtime-history-73rrap4c`.

### 2026-11-23 Lexical and RepoMap evidence history

The [maintained-test ledger](plans/nov-20-native-cutover-closeout/tickets/04-maintained-test-migration.md#044-id별-유지퇴역-판정)
retains the final roster, original-to-replacement assertions and pending Linux
execution. The early 92-ID count and temporary retirement classifications were
superseded by the committed 93-ID inventory. The original queue and retry
chronology remains recoverable below.

The [Native ADR](adr/NOV-12-001-native-query-and-semantic-engine.md#historical-repomap-kernel-and-cleanup-evidence)
retains the scoped RepoMap Kernel and cleanup evidence. The [current RepoMap plan](plans/nov-23-repomap-retirement/README.md)
owns the release removal and existing `Required` recovery. The preserved
[DELTA design](plans/nov-20-native-cutover-closeout/tickets/06-tantivy-retirement.md#현행-코드-작업-순서)
retains the prior producer, cost and correctness conditions.

The two exact worktree preimages and their SHA-256 manifest are under
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov23-lexical-and-repomap-history-wqc834qk`.

### 2026-11-24 RepoMap retirement plan compaction

The [RepoMap ADR](adr/NOV-23-001-repomap-retirement-and-source-custody.md)
owns the accepted decision and completed source contracts. The [active plan](plans/nov-23-repomap-retirement/README.md)
keeps the current implementation, execution gates and existing owners.

The exact five plan preimages and their SHA-256 manifest are preserved at
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov24-repomap-retirement-r5g4_dz9`. Verify the directory with
`shasum -a 256 -c SHA256SUMS`. The archived files include the full historical
tables, original selectors, proof attempts and prior link inventory.

### 2026-11-23 Native closeout history compaction

The [Tantivy removal ADR](adr/NOV-12-001-native-query-and-semantic-engine.md#engine-composition-and-retirement)
owns the completed cutover boundary. The [release execution ADR](adr/NOV-12-002-execution-admission-and-terminal-recovery.md#paired-release-execution-custody)
owns the existing P11 launch and proof-publication controls. The audit and
retry chronology is recoverable from the preimages below. Older temporary
rosters and successful control checks retain their original scope.

The existing [closeout index](plans/nov-20-native-cutover-closeout/tickets/README.md)
continues to own the pending maintained-test, product and release gates.
The [local lexical retry summary](plans/nov-20-native-cutover-closeout/tickets/07-product-qualification.md#로컬-게이트-실행-이력)
preserves the Contract dependency referenced by History and the observed
Kernel and Catalog results. The formal P10/P11 and signed-install conditions
remain in the live [06](plans/nov-20-native-cutover-closeout/tickets/06-tantivy-retirement.md)
and [08](plans/nov-20-native-cutover-closeout/tickets/08-release-activation.md) ledgers.

The receipt recorded seven worktree preimages and a SHA-256 manifest at
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov23-native-followup-compaction-vm7ocd3j`.
That external path was unavailable on 2026-11-28. Recover the tracked
pre-compaction versions with `git show 82769f94a3beac20a504a98e5ed2146d018907ef:<path>`.
Exact worktree-only bytes and the external SHA-256 manifest still require the
original artifact.

### 2026-11-23 Completed Native tickets

INC-02 closed its changed-directory publication and seal work. Its contract,
cost and correctness oracles, and focused run identities are in
[NOV-07-001](adr/NOV-07-001-native-index-execution-and-custody.md#native-literal-changed-directory-publication).
The original ticket was removed from the live tree. Installed SDK and Watch
acceptance remains in [INC-03](plans/dec-8-index-closeout/REMAINING.md#integration-validation).

Completed Runtime migration items 04.1 and 04.2 and Tantivy source removal
items 06.2 and 06.3 are recorded in [NOV-12-001](adr/NOV-12-001-native-query-and-semantic-engine.md#engine-composition-and-retirement).
The open migration roster, Linux release, signed installation and recovery gates
remain in [04](plans/nov-20-native-cutover-closeout/tickets/04-maintained-test-migration.md)
and [06](plans/nov-20-native-cutover-closeout/tickets/06-tantivy-retirement.md).

Recover the deleted ticket and the pre-compaction 04 body from Q revision
`28784da2692e3bd1c2bdf49fe7c50b99fa4f9471`.

```sh
git show 28784da2692e3bd1c2bdf49fe7c50b99fa4f9471:docs/bugbash/nov-20-native-delta-cost/tickets/INC-02-literal-directory.md
git show 28784da2692e3bd1c2bdf49fe7c50b99fa4f9471:docs/plans/nov-20-native-cutover-closeout/tickets/04-maintained-test-migration.md
```

The original INC-02 SHA-256 is `df7c985bd0d8467183687caa66e22315a91442997c0b085ec545f907a6314fc7`.
The 06 worktree preimage and its SHA-256 manifest are preserved at
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov23-completed-native-tickets-buh12sy0`.

### 2026-11-17 RFC source and current SDK reconciliation

The RFC's stale Lexical-default statement now follows the actual empty
default features and the existing engine-retirement ADR. No R01–R40,
performance, installed or deletion criterion changed.
D's November-15 missing-API and fixture intake is compacted to historical
routes. The ADR retains ordinary initial Source and completed Watch custody;
D1–D3 retain owning, CP2 mixed and signed installation.
Text's old top-level candidate/failure table now yields to its latest original
Record and Off ledger. Original commands, hashes, prior refusals, partial
results and trace limits remain in these exact preimages. The active tracker
retains the fixed etcd funding conflict and affected final-candidate checks.
B's intake revision and top summary no longer imply a current frozen source
or active runner. No old or new execution is promoted beyond its source scope.

Exact dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov17-rfc-source-and-current-sdk-reconciliation-m37josbo`.

### 2026-11-17 Upper-plan and retired-audit consolidation

E04's implemented SearchablePreparation, non-seal delta/coverage and deferred
owner-install contracts now live in the [Native ADR](adr/NOV-07-001-native-index-execution-and-custody.md#prepared-searchable-installation).
Its R18–R22, original ANN4K and remaining product DoD are unchanged.
The Tantivy plan routes current History/Source/Text/Hybrid/retirement status to
the six active tickets instead of maintaining another gap table. The original
T phase, benchmarks, signed installation and deletion conditions remain.
F's November-15 static/trace and design audits are historical scoped indexes.
Their source hashes, measured failure table, withdrawn proposals and references
are retained in the exact preimages. No historical or current gate is promoted.

Exact dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov17-upper-plan-and-retired-audit-99gzyuez`.

### 2026-11-17 Six-ticket historical body compaction

B112–B119, F105–F109, the D Nov-14 retry windows, the earlier History
authority audit and the R11/R12 Text handoffs are compacted to scoped result
indexes. B05's eight review items resolve to the existing execution ADR.
The preimages retain every original command, source digest, RED/GREEN,
candidate table and execution limit. Active IDs and acceptance remain in
the six tickets. Documentation entry links follow the root README's current
Development and verification heading.

Exact dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov17-six-ticket-history-compaction-cecgdzz5`.

### 2026-11-17 E03 retirement and owning proof reconciliation

The duplicate E03 plan `E03-lexical-construction.md` is retired. The
[Final DoD](plans/oct-22-finalizing/DOD.md#e03-lexical-acceptance) carries
all six acceptance checks and the original requirement and work IDs.
The ADRs carry the cold Directory and SQL paths, ANN carry refusal and
Native DSL diagnostics. The earlier D CP2 compiler attempts are preserved in
its exact preimage. Current product closure follows the active tickets.

Exact dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov17-e03-lexical-contract-retirement-6xxsn83w`.

### 2026-11-17 Caller handoff and Off admission reconciliation

The cold graph handoff, owning fixture, typed Java cause and original host
observations remain in these exact preimages. The
[caller ADR](adr/NOV-12-001-native-query-and-semantic-engine.md#native-caller-disposition)
owns the supplied contract. F and Text retain Caddy's post-reboot admission
outcome and outstanding quiet Off proof.

Exact dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov17-caller-handoff-off-admission-fok2oav6`.

### 2026-11-17 Restart and cursor contract reconciliation

The [F execution table](plans/nov-12-native-cutover/tickets/NC-F-integration.md#root-단일-큐-현재-검증--2026-11-16)
owns R16, WorkStorage3 and Caller/Published progress. The execution and
custody ADRs retain resume binding, History terminal matching and the
Directory cursor contract. The older Q0–Q6 assignments and duplicate
controller observations remain in the exact preimages.

Exact dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov17-restart-and-cursor-reconciliation-svqupgqx`.

### 2026-11-17 Caddy, History DATA and default feature reconciliation

The active tracker reuses the bound Caddy Record and Large runs, scoped
History DATA and component proof, and the default feature cut. The ADRs
retain the managed Catalog namespace proof, Required History custody and
explicit Legacy feature boundary. Original etcd, quiet Off, signed History
and full retirement remain in their owner tickets.

Exact dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov17-caddy-history-default-closeout-3o31zbgf`.

### 2026-11-17 Active ticket proof refresh

The six-ticket tracker retains next actions and original acceptance. F's
superseded R12–R14 top-table state and Text's interrupted release attempts
are in the exact dirty preimages, with their original source scope.

Exact dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov17-active-six-proof-refresh-0xx7z0y6`.

### 2026-11-17 Native dispatch retirement and six-ticket intake

The duplicate Native dispatch plan is retired. The
[cutover plan](plans/nov-12-native-cutover/README.md#레인별-착수와-인계)
keeps the four acceptance IDs and active ownership rules. Exact earlier
assignments and revisions remain recoverable below. The
[active tickets](plans/oct-22-finalizing/README.md#활성-작업-문서) own remaining work.

Exact dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov17-dispatch-retirement-4mt_03sd`.

### 2026-11-17 BOOT and cutover history compaction

The superseded single-generation History status and duplicate Native
implementation table were replaced by the existing ADRs. The Nov-12/13 D
assembly, baseline, component, journal and restore-forward bodies are
recoverable in full. Their original selectors, commands, failures and source
hashes remain in these exact dirty preimages; D retains the scoped outcomes
and its current signed acceptance.

Exact dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov17-boot-cutover-history-compaction-8qdoz99z`.

### 2026-11-17 Six-ticket source reconciliation

The reviewed worker pair, Native-to-Native coverage, default engine composition,
History revision/generation ordering and physical child-check reuse live in
the existing ADRs. Queue snapshots and superseded work instructions remain
recoverable from the exact dirty preimages. [Active tracker](plans/oct-22-finalizing/README.md#활성-작업-문서)

Exact dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov17-six-ticket-code-reconciliation-e6_uwknz`.

### 2026-11-16 History handoff and cold posting reconciliation

The [History ADR](adr/NOV-12-001-native-query-and-semantic-engine.md#legacy-history-replay-during-cutover)
records the supplied checkpoint and active successor paths. The History
ticket tracks installed qualification, V9 interruption recovery and sibling
active heads. The [posting custody ADR](adr/NOV-07-001-native-index-execution-and-custody.md#cold-text-installation-and-packet-custody)
records the connected cold writer. The Text ticket retains current-source
owner, original SDK and Large acceptance.

Exact dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-history-text-live-paths-xoxs5lhk`.

### 2026-11-16 History supply and posting/ANN contract refresh

H-INTEGRATE-02/03 move to supplied code and scoped evidence. The active H/D
acceptance retains pre-seal checkpoint handoff, the active Source/History
successor, multi-generation FULL, same-candidate retry, DELTA and restart.
The ADRs hold exact-CAS ANN consolidation and funded Text packet reuse.
The F table now records the R14 Native2 interruption and the last Caller
prerequisite status. No new runtime bodies were executed for these edits.

Exact dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-multigen-compaction-packets-n9zljqo7`.


### 2026-11-16 History candidate retry and Runtime6 routing

The cutover ADR and active plan now point to the existing H/D work for
same-candidate retry after History commits. H retains the complete-source
checkpoint, multi-generation and signed FULL/DELTA/restart conditions.
The retirement plan delegates current work state to the six active tickets.
F records the Runtime6 controller's removed SDK-summary prerequisite and the
original capacity refusal. Rust body coverage is pending.

Exact dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-history-candidate-runtime6-_re1szyd`.


### 2026-11-16 Text custody and History backlog refresh

The [Text custody ADR](adr/NOV-07-001-native-index-execution-and-custody.md#cold-text-installation-and-packet-custody)
owns completed cold-window install, compact rows and authenticated packet
boundaries. The retirement plan links the original body and product gates.
[NC-TEXT](plans/nov-12-native-cutover/tickets/NC-TEXT-build-final.md#현재-원-sdk-진단과-다음-수리-경계)
keeps candidate-specific Work and SDK results, including the R10 Record refusals.
H-CLOSE-04 moved to the recorded compile evidence. H-INTEGRATE-01/02 retain the
snapshot and multi-generation work with installed proof. D's 220-body result
keeps its original cohort.

Exact dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-text-contract-h-closeout-va8e1jdl`.


### 2026-11-16 C0/P09 routing and retained History replay

The C0/P09 overview and dispatch documents are retired. The [execution ADR](adr/NOV-12-002-execution-admission-and-terminal-recovery.md#shared-execution-and-handoff)
retains the shared admission and handoff contract. [B05](plans/nov-12-bugbash-c0-p09/tickets/B05-final-verification.md)
owns the original C0 receipt, current P09 attempt and exit conditions.

The [History ADR](adr/NOV-12-001-native-query-and-semantic-engine.md#legacy-history-replay-during-cutover)
records the current producer inventory, held Legacy source check and one-generation
candidate path. [NC-H](plans/nov-12-native-cutover/tickets/NC-H-history.md#current-actionable-backlog--2026-11-16-re-audit)
owns missing-original and multi-generation migration and installed proof. B121
ANN and the earlier D wire/join result retain their original cohorts.

Exact dirty preimages and SHA-256 manifest for all edits and both deleted
documents: `/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-c0-routes-history-replay-41ve6ds5`.


### 2026-11-16 Native source audit retirement

The Nov-12 Native audit is retired. The [Query ADR](adr/NOV-12-001-native-query-and-semantic-engine.md#native-search-design-basis)
keeps the ANN, fusion and publication design rationale. The
[evidence ADR](adr/SEP-26-003-retrieval-evidence-custody-and-qualification.md#experiment-and-holdout-custody)
keeps the blind holdout and isolated lexical comparison rules.
[Native plan](plans/nov-12-native-cutover/README.md#현재-종료-판정) and its
[retirement gate](plans/nov-20-native-cutover-closeout/tickets/06-tantivy-retirement.md#검증)
keep the original acceptance routes. F owns current execution inventories.
B05 keeps its current source guard refusal above the preserved scoped PASS and
admission history.

Exact dirty preimages and SHA-256 manifest, including the deleted audit and
superseded B05 prose: `/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-native-audit-retirement-g93imbud`.


### 2026-11-16 Status ownership and historical retry compaction

Removed duplicate candidate hashes, run counts and liveness/terminal statements
from the Oct-22 and Native overview tables. Their current source/receipt and
acceptance authority remains the existing six tickets; fixed closure scopes,
budgets and original DoD are unchanged. F's dated PID/run labels and TEXT's
old ordered-packet SHA are explicitly historical. The latest TEXT result was
read against its original summary/pair/trace; no new product run was executed.

RCA duplicate wait0/admission/retry prose is compacted while preserving original
commands, manifests/binary/source hashes, receipt URIs, failure thresholds and
nonexecution limits. Unique run failures remain in the historical RCA. P07
dispatch and W1 reuse completed supply and reference existing current owners.

Root dirty preimages and SHA manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-status-owner-compaction-rdcdfphe`.
RCA raw preimage/manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-rca-4doxitpo`.
Dispatch/Wave raw preimages/manifest, with intermediate P07 edit under
followup-current-before-edit:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-dispatch-wave-audit-6qy72eos`.
These edits change no live execution, lease or product source. Original IDs,
anchors, checklists and fixed acceptance remain recoverable and authoritative.


### 2026-11-16 Parallel source audit and disposition refresh

RFC/epics, all six active tickets, and operator/reference/E06/E08/index routing
were audited against current producers, callers and consumers. The RFC's old
Tantivy-allowed option and W0/W1 launch wording are historical; current shipping
removal and active-ticket acceptance remain authoritative. The runbook reuses
the adopted cold graph/Source/RepoMap/FD6 supply. Native provider configuration
supports OpenAI and LocalCode; presence is separate from runtime acceptance.

B121 ANN4K1/1 and TEXT437/437 retain their exact prior cohorts. Whole4K's actual
seed55 deadline failure and TEXT's actual Record Work-byte failures replace old
NOT_RUN or missing-code descriptions; current inputs/product gates stay open.
B05's current read-only guard rejects changed common-owner semantics. Its old
three-file PASS remains historical, with owner review/exact-pair reconciliation
required before current supply/P09. No guard whitelist or product source changed.

Root dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-parallel-disposition-refresh-oqy1o6r7`.
Independent RFC/E03/E05 audit preimages:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-rfc-epics-audit-mfwap67p`.
Operator audit preimages:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-ops-source-audit-h2padsvu`.
F R13/Caller terminal reconciliation preimage and SHA manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-parallel-f-terminal-fix-if43nb08`.
The original R13 receipt/stage records SIGTERM, compile/body0; Caller status
records supplier failure. Earlier live/waiting observations remain history.
Original IDs, fixed R01-R40/oracles, thresholds, headings and task checklists
remain. This pass reads existing receipts and runs documentation/source-guard
checks; it executes no new Rust, benchmark, SDK or installed-product bodies.


### 2026-11-16 Native plan and dispatch compaction

Retired duplicate A/C launch tasks, F1/F2/F3 execution ordering, temporary
Text/D lease declarations and Caller/Source/Watch fan-out from the Native plan
and dispatch. Current function ownership/intake stays with the existing packets;
this documentation edit changes no live claim, lease, process or coordinator.
Completed Large executable binding and Native family quality replay are ADR
contracts. Mixed bench-to-signed-release binding remains real F work. Original
R01-R40, product/retirement gates, budgets, targets, observers and rejection
oracles are preserved. RFC technical requirements and historical checkpoints
remain in their existing authority/history; no new execution queue is added.

Exact six-document dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-plan-dispatch-compaction-oe5o22tm`.
Original thread/loan details, launch instructions and source-specific results
are recoverable there. This pass executes documentation checks only.


### 2026-11-16 Six-ticket source reconciliation

All six active tickets were compared with their actual producer/caller/consumer
source. Existing code is separated from missing code, owning execution and input
qualification in the Oct-22 active-document table. No ticket is closed merely
because a method exists; original DoD/oracles and body/product obligations remain.

Corrections: B05's Native pending-selector import and reviewed-pair guard exist;
current validate_source accepted all3 owned files. This does not execute the
no-default worker/P09. B120 observations are written, not a new coding task.
D normal scenario already invokes exact_source_term_v1 before/after restart and
reconciliation; missing-Q-query text is retired, actual signed proof remains.
H's old no-Native-RepoMap-loan/no-V5-field claim is superseded by aggregate/replay,
CLI and Q carrier/verifier source. Real History snapshot bootstrap is still
absent. F-CODE-1 quality/controlled-capture source exists, while Runtime/Lexical
legacy-tantivy defaults, nine lock packages and vendor still require coherent
retirement. Text's coalescer/counters/Directory/Shared/ColdRoots are reused;
ColdTokens still appends each occurrence's key bytes. Interning/expanded streaming
is conditional, not an unconditional new exit implementation.

D's Host cancelled-persist/completion mutation owner, cancellation/failure cases
and actual filtered-to-semantic startup regression are now in source. Their old
missing-code descriptions are retired; owning/compiler/installed acceptance
remains unproven by this source review. No new runner, publisher,
Source/ACK issuer or snapshot store is introduced.

Exact dirty preimages and SHA-256 manifest for all nine edited documents:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-six-ticket-code-reconciliation-1ayoywya`.
Earlier task IDs, receiver designs, scoped receipts and superseded lookup text
remain recoverable; current owner/compiler/body and fixed product gates are kept.
This pass executes only the existing read-only B05 source guard; no Rust,
benchmark, SDK, installed recovery or product qualification is run.


### 2026-11-16 Bugbash evidence index compaction

The Nov-5 WORKPLAN's 510-line historical quote dump is retired from the current
execution plan. Its Q0-Q6/source/binary/oracle/Original/product/overhead gates and
all packet recovery anchors remain in the [workplan](plans/nov-5-indexing-bugbash/WORKPLAN.md).
The [current packet](plans/nov-5-indexing-bugbash/README.md) keeps source-bound
Large/XL/Mixed verdicts and execution order. The README preimage below retains
all 103 raw result rows and their original status, selector and source.

Exact dirty preimages and SHA-256 manifest for all four edited documents:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-bugbash-evidence-index-compaction-k1ek1whc`.
The full quoted commands, failure details, test counts, original limit/recipe
values, source/branch/run hashes and each raw result cell remain in those bodies.
README SHA-256: `98d7ec1de878cf556dc90ba986cfa1b08dc118f3af8392c91966aed00a8ceb83`.
WORKPLAN SHA-256: `503b70ed507c581c80ec897e03c55f350cef0482c1af124173f42734079a72a2`.

Key quoted source scope: ac0a0c8e2586cf20a13c83c5a533269d80879933,
nextest d3779948-07e1-4abc-a7df-7830b0944363:338/338; sensitivity
5da10bd6-73fb-46a5-b3c0-f175e0f1c655:2 executed expected FAIL, restoration
e9c85626-222a-4bc0-add9-858bbf1ae3b4:2/2 PASS. These overlap and are not added
together or promoted to current-main/full performance qualification.

OCT-10-002's Legacy contract is unchanged; its context now separates the Native
SDK default constructor from daemon/installed/dependency retirement. Current
Native QITXOC01 constants remain8192 bytes/512 terms; the README's contract
paragraph is unchanged. No format, policy, limit, parser or decoder is edited.

The complete status-grouped lookup remains in the
[archive index preimage](#benchmark-dispatch-and-diagnostic-preimages). Use the
older README preimage above for original result cells and source bindings.

### 2026-11-16 Integration ticket history compaction

NC-F's initial F01-F104 handoff, compiler/retry, first supplier wait and frozen
benchmark-pair dispatch are retired as current instructions. Current F-CODE,
Nov-16 local intake, P07/Caller and D3 packets remain; F105 onward source-scoped
results and all original product/retirement gates are retained. Implemented
Query/History and B file APIs are consumed contracts, not new supplier queues.
SC-F-READ/REPLY/FILE lifetime/refusal rows are unchanged. SC-F-BENCH/BOOT now point
to mounted Native quality/Catalog/receiver components and their real unresolved
caller/runtime boundaries. No original SDK60/ANN/holdout/installed criterion is
closed by documentation compaction.

Native quality/controlled-capture scope is in
[SEP-26-003](adr/SEP-26-003-retrieval-evidence-custody-and-qualification.md#native-quality-and-controlled-capture).
Replay/process evidence does not set runtime_qualified or product_default_decision.
The late F evidence still owns full-source/component/product distinctions; no
historical compiler/body0 or partial profile is upgraded to whole PASS.

Exact dirty preimages and SHA-256 manifest for all five edited documents:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-integration-history-compaction-9gyz2tpx`.
Original NC-F body SHA-256: `db548ef3d85d823efd304a4a0f8437b4f6d4b384e60e243933fddfc8d81080e7`.
The preimage preserves every removed API/ownership/claim ID, full source/run
identity, command/selector, failure and custody proposal. Old NC-F fragments
resolve through the recovery aliases below; no old PID/patch/lease is revived.

| Historical scope | Original boundary |
| --- | --- |
| Native-only optimized daemon | Recorded macOS ARM64 SHA0b4107566d53f607198dd95727a8937826aed9018b4b1d3ad4cdd046a58928b1; real one-file SDK/reopen, not full workspace engine removal or installed recovery |
| F26/F39 owning graph | Fixed-source graph/ANN4K/Kernel/lifecycle receipts retain their exact local scope; no whole-SDK or new-source promotion |
| F42 SDK product | Initial/cold64-query quality passed but changed sweep hit original1200s watchdog before final phases; historical product FAILED, later full repeat is its own gate |
| F50-F52/C39 | Actual replay/SDK consumer REDs and later scoped GREEN remain in the exact original source packet; not current SDK60/holdout/runtime proof |
| F70-F104 caller/metadata/physical/cost | Ordinary Native construction, admitted DATA, metadata and canonical physical/capture seams are implemented and source-scoped; actual Linux/Original/installed input and product gates remain separate. Later F105+ results stay in NC-F |


### 2026-11-16 Full document and ticket reconciliation

The 128 Markdown documents were inventoried for current/historical ownership and
relative reference integrity. NC-D's current D1–D3 packet and later hardening /
executed result suffix remain exact; its old initial supplier-absence, Source
compiler, in-process proposal and freeze/checkpoint narratives are retired.
Original D oracle01–04 and acceptance remain. B05's latest status and complete
execution/observer/exit criteria remain exact; old PID/reservation/host/guest/
service/preflight chronology is historical, not current admission authority.
Current receiver/publisher custody is in [NOV-07-001](adr/NOV-07-001-native-index-execution-and-custody.md#recovery-receiver-and-selection-custody).

Copied cold-caller/SDK/compile-wait status in the general README/AUDIT/DISPATCH/
DOD is replaced by the original F and D working packets. Original DOD checkbox
and quality/resource/removal criteria are unchanged. The Native quality replay
and optional Linux peer binding already exist in source; plans reuse them.
quality_admit/reject is not runtime/installed/default qualification: the actual
Native decision still returns runtime_qualified=false and
product_default_decision=false. No current SDK/operational proof is created.

Exact dirty preimages and SHA-256 manifest for all ten edited documents:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-full-doc-ticket-reconciliation-9jskvggf`.
The full preimages preserve every removed command, field/API/claim ID, source/run
digest, failure and receipt path. Historical key scopes, not added together:

| Record | Original scope / retained limit |
| --- | --- |
| D initial safety subset | 124 baseline /125 subsequent launcher are source-specific; later immutable-baseline5 and full130 records remain in D. Missing input refusal is not installed success |
| D Source76 | FAILED compile101/body0; owning current S and signed worker/SDK/CP3 remained separate |
| D Q forest | nextestdcfaa980-1aef-4979-8bf0-6b23f4e37a36:38/38 focused contract bodies, not whole daemon/installed |
| D Q Source30 | nextest8154c216-89d0-492b-b013-24b86418fc7d:30 Source/wire PASS; same aggregate31 had separate Lexical1 FAIL and exit100. The whole rail was FAILED |
| B05 C0/P09 | Completed original C0 1/1 remains in current status. Current P09 input/supplier/body0/1, no-default rail and exact claim/container cleanup are not closed by historical capacity/service/preflight observations |

Original copied Native summary and SDK row (each refers only to its then-recorded
candidate/source, not the current candidate):

**미완료.** Tantivy 없는 Native 최적화 macOS 빌드는 실제 SDK 파일 한 개의 게시·검색·재시작을 통과했다. Literal V3와 packed seek를 포함한 이전 Native 최적화 후보에서는 4,096개 파일의 실제 daemon 재시작 두 번을 **1/1, 320.116초**에 확인했다. 현재 출하 후보의 History·설치 복구·SDK60·독립 Hybrid 비교와 전체 의존성 퇴역은 남아 있다. [빌드 기록](plans/nov-12-native-cutover/tickets/NC-F-integration.md#tantivy-분리) · [성능 기록](plans/nov-12-native-cutover/tickets/NC-F-integration.md#f--original-sdk60-and-native-buildprepare-budget--2026-11-14)

| Caddy·etcd 원 SDK60 | 최신 실제 Native SDK 진단은 둘 다 **FAILED**다. Caddy는 첫 182개 posting 페이지의 root Work를 32.9MB 줄여 221개를 완료했고, 222번째 object batch에서 536,864,614+48,504B로 거절됐다. etcd는 Literal Work를 50.2MB 줄였고, 세 번째 Text inventory map 배치에서 536,870,903+455B로 거절됐다. 파일 30,000·Work 512MiB·R/W/M 각 100만·SDK 60초를 유지했다. 공식 quiet-host 수용은 **BLOCKED**다. 이전 Legacy 비교 4/4와 이후 V6의 3/4는 각각의 동결 입력 결과다. [단계별 진단](plans/nov-12-native-cutover/tickets/NC-F-integration.md#f--original-sdk60-and-native-buildprepare-budget--2026-11-14) |


### 2026-11-16 Semantic ticket history compaction

NC-B's completed B01–B111 implementation, compilation/retry, outside-patch and
source-freeze dispatch is compressed. Current ANN mutation/admission and pure
recipe contracts are in [NOV-12-001](adr/NOV-12-001-native-query-and-semantic-engine.md#semantic-mutation-and-admission);
the mounted existing-only Semantic verifier/borrowed roots contract is in
[NOV-07-001](adr/NOV-07-001-native-index-execution-and-custody.md#existing-only-semantic-recovery-verification).
B112–B119 commands/results and original independent file/ANN/lifetime/budget/
product oracles stay in NC-B. Dedicated4K, original SDK product, genuine
Legacy/Source/Linux/installed proof and coherent engine removal remain open.
No historical runner/source reservation or obsolete B60/B81 overlay is revived.

Exact dirty preimages and SHA-256 manifest for the eight edited documents:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-semantic-history-compaction-iyc60k5b`.
Original NC-B body SHA-256: `57fbeedac76dd7594ac4ac47e1562386390604b462cf6d2f4ae9e4c60ddb3e20`.
All older IDs, complete source/run digests, exact selectors, commands, failed
attempts and owner/API proposals remain in that preimage. NC-B's retired section
anchors resolve to this record. The word current in a quoted historical record
below describes its original source, not today's checkout or running process.

| Closed source scope | Recorded proof / retained boundary |
| --- | --- |
| B53/B55 pure recipe and provider metadata | nextest a970b2d4-2026-4cd1-8bdb-df856109878d,15/15 PASS/360 skipped/exit0,5.997s. No live provider/installed/ANN product qualification |
| B56 offline provider-free composition | Actual no-key Select/Verify process GREEN after old-compose credential RED; SourceUtf8/empty reconfiguration only. Chunk/projection fixed unit gold does not supply populated process recovery |
| B73 shared physical hash | Core4 PASS under original admission; data hashing/custody, not authentic Source |
| B75/B79 physical and CBOR custody | B75 four bodies executed in existing34/34 integration; wrapper9+CBOR4+metadata11 passed24/24, nextest4b4fcddc-855e-4b4c-bf64-32a674efb088; added scope1 passed nextestc0dcce12-e8b4-483c-a31d-87b55b8969e3. Helper9 passed nextestf91395a7-b15e-4d03-8023-a61ed5d6ac78. Finite ports are not production Linux/Source proof |
| B80/B82/B83 Native admission and failure atomicity | Actual graph byte-before-memory RED→21/21 GREEN8007c438-d209-4099-865c-8bab07b91f4c; owner/row counter repair122/122; late COW/consolidation REDs→126/126 GREENcf8f529f-c441-4366-860a-4c9eb32e7ad2. Dedicated ANN4K excluded |
| B84–B111 page/member/source/cache boundaries | Exact fixed source regressions, refusal/cancellation, selected binding and retained grants are in the preimage; later B112–B119 affected proof remains in the active ticket, with its original scope |

Historical proof summary from the pre-compaction ticket (recorded scopes only):

- VERIFIED current B117: source/caller/dirty-state inspection at stated HEAD; the new duplicate-recall counterexample executed RED1/1, then the corrected owner selection passed35/35 with no relevant source drift. Scoped rustfmt, hexagonal boundaries, cargo-module snapshots and diff checks passed. The exact selections and bounded verdict are recorded in B117; neither 4K body is included.
- FAILED (expected behavioral RED): F canonical nextest run `2835af7f-9f2f-492d-abe3-d4954dc0175a`, B original file-window body1 executed and failed2!=1 before repair; exact command/result in B-RED-CONSUMED-11.
- VERIFIED (F-PROOF-COHERENT-LIB-14 owning bodies): file7 (including original repaired RED) and graph5 passed inside393-body scope; actual source7 repair GREEN observed. Exact same-body command/limits remain below.
- VERIFIED historical producer31481a37: F run630f6457-6bf2-4a5c-9087-818e88f76125,8/8 pass (ANN4K1/graph5/original rerank1/region loss1), exit0. Build R8225/W25/B5185104/M965422, Recall640/640; first3 graph refs unchanged from pre-repair baseline.
- FAILED (historical RED before repair): owner ANN4K graph construction region3 mutations1M (R8204/W9/B1945740); exact same original oracle is now GREEN without raising caps.
- VERIFIED historical producer31481a37: F runa43a5342-ba8d-408f-a16d-ef19c93a46c0 physical Kernel pin/replacement and second-seal reopen2, plus24 additional native lifecycle cases. C exact-mode Hybrid/page/lifetime/CLI functional scopes passed per C34; graph producer change does not affect their unchanged exact API input.
- VERIFIED historical producer90063f0e/testc46731c8: F39 rune9cb512f-a79d-4959-8e52-bc3890aff652 graph6 (partial Recall316/320), original ANN4K640/640 at buildM783119, both original lifecycle failures and actual Kernel pin/reopen2 PASS. Full scope21 executed/20 PASS/1 product FAIL; B30 records exact scope and limits.
- FAILED remaining (latest recorded full product): F42 run7e8a26cf-fac4-443a-a8c2-6c4cca054edd passed source publication24.696s, initial64-query and first cold-reopen64-query quality but timed out during changed sweep at original1200s; final sweep/second restart unfinished. F44 observer repair whole repeat NOT_RUN per F49. This supersedes old F39 source-read failure; it is not full product PASS.
- VERIFIED historical owning source: B41 run96e9a9e6-2f41-4587-999f-e90c540b3717,1/1 PASS/exit0 (expanded ANN4K file/raw eligibility); B42 run8651f16a-ca24-454b-97e6-d7c7c816779c,61/61 PASS/exit0 (affected owners and actual consumers). Exact commands/raw terminals outside checkout and source hashes below. Strengthened original memory-grant oracle is included. Original caps/gold remain unchanged. Full product, shipped/default/installer/holdout remain unqualified.
- BLOCKED full product admission: B43 `python3 tools/ci/timing/check_host_contention.py` exit1, foreign Rust4/load30.731445>8.0; body NOT_RUN. User explicitly chose **기존 admission을 유지하고 대기**. No diagnostic override is authorized or used; do not restart a product body until clean admission and a fresh shared source boundary.


### 2026-11-16 Query supplier ticket retirement

NC-C-query-sdk.md is retired after its bounded C85 supplier/interface closeout.
Implemented retained Query, admitted DATA custody, metadata and Native History
contracts are in [NOV-12-001](adr/NOV-12-001-native-query-and-semantic-engine.md#closed-query-supplier-scope).
This does not close actual producer/caller migration, Source/Original authority,
Linux/non-operator/default installation, SDK60, independent quality, engine
removal, the full wire-artifact guard or SDK-wide strict lint. Existing D/F/H and
the original E06/E08/product gates keep those scopes; no substitute C queue is made.
C40's initial Legacy/default/History absence table and all compile/retry/freeze
instructions are historical, superseded by the mounted implementation and C85.
B-SOURCE-01's vector-only/Lance gap and initial hashes are also historical;
B119's unresolved ANN/product proof remains in its existing active ticket.

Exact dirty preimages (including the full untracked C ticket) and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov16-query-ticket-retirement-2telh9go`.
Retired C body SHA-256: `481599d0dc5337758b7bd2d51f4cdeb4323171de4baeec4639e14b1104d6634f`.
The preimage retains all commands, test names, source/run digests, failure details
and custody/owner proposals; old IDs below are recovery targets, not work requests.

| Recorded closure | Source-scoped result and boundary |
| --- | --- |
| C42 | nextest d99550b0-778a-4ce5-891f-49980c0d97b1:29/29 PASS; raw terminal lacked a separately published numeric exit, none is invented |
| C54/C57 | Requested10 and independent retained-view/count guards closed; fixed scoped inputs, not actual upstream Original/product |
| C63 | nextest 0b26b368-0013-4036-93e0-eaef14da7f72:89/89 exit0; independently matched requested C32 names32/32, not aggregate inference |
| C66/C69/C74 | Recorded budget RED2→GREEN34; valid chunk/incomplete coverage repair; canonical4, SDK37+public10, actual Runtime Hybrid2+generic2 and selected interface closure; see exact preimage selectors/source |
| C77 | Metadata SDK14, Runtime26 and Catalog4 scopes; Catalog snapshot nextest73697751-3a75-43ce-a3af-cd5d5f01d8d1; retired view metadata never grants access/pin |
| C79 | Contract-only strict lint and RRF4 closed; recorded SDK-wide FAILED67 was outside that two-file scope |
| C82/C83 | Pure History helper6 within13; fixed-input actual SDK/ordinary CLI/UDS nextest8e36bbaa-3cef-40d8-959a-4f0b79302be0:1 PASS/74 skipped/exit0, body3.742s. Test SHA4213971c90321b0d816286ae714d460259dd1bab1217bdbe71332aefd7c5dfc2. Later bound-peer routing was not reexecuted by C83 |
| C85 | HistoryPage IPC registration; actual generated Contract/SDK API and Contract/Core/Kernel modules adopted and checked. API exit0/6.075s, module exit0/56.642s; recorded source drift0. Full artifact guard separately FAILED12 at that record |

C85 exact recorded controller/check outputs:
`/tmp/qidx-c85-interface-closeout-2rxj0ea3/`.
Its five recorded baseline identities still matched at this documentation audit;
this is a byte comparison, not a renderer/runtime/whole-guard rerun:

- `tools/ci/lint/baselines/public-api/quanta-index-contract.txt`: `d45b74e6880a8d1bede11208c04d1aac529b2f5b6f47008262ea80391b54a9f1`.
- `tools/ci/lint/baselines/public-api/quanta-index-sdk.txt`: `b0b32ded7be8ddc8d14a43113585808e0a061d9190e49642abcc7f28f683af09`.
- `tools/ci/lint/baselines/cargo-modules/quanta-index-contract.txt`: `7f0ecb050f54297612727c11589795061118548db158ec51294e5fa7d10a623a`.
- `tools/ci/lint/baselines/cargo-modules/quanta-index-core.txt`: `eb3611da345fa045b53987d75702eb40828c468125f47f9edc6120bcaeefd0cc`.
- `tools/ci/lint/baselines/cargo-modules/quanta-index-kernel.txt`: `ae4f0c3b12b66167cedac4b321a82da24f42423d2829cb7326061f2f961a8ecd`.

The current IPC-only canonical check returned zero findings; this does not
qualify the full artifact inventory. Historical B initial source hashes:

| File | SHA-256 |
| --- | --- |
| `embedding.rs` | `d4f488941c97a6f7d411bd5e3ec01a98c62d3e11eeb86772c09158ac501fd94b` |
| `embedding/ann_query.rs` | `e71a59624716cd720fc35bc71cde68173f20fd597bfefa4f8fc3c893474bd507` |
| `embedding/ann_materialization.rs` | `a03a19f8bc136a3a3faf80121a860b349fbba49f27aef5f0f872d0b330805ebb` |
| `embedding/selected_owner.rs` | `3b92fc5fb9578068a6033f11e2badfedc3e869535597ce010b51316d731cac42` |
| `embedding/ann_directory.rs` | `976ea4112eb99a524b855cf1b88432b660bbad340c2be5ac44a2458f562ee7cb` |

Retired C section recovery (all IDs refer to the exact preimage above):

| Historical section | Recovery owner |
| --- | --- |
| <a id="nc-c-nc-c--단일-view-hybrid공개-query"></a>NC-C · 단일 view Hybrid·공개 Query | C ticket preimage |
| <a id="nc-c-소유-범위"></a>소유 범위 | C ticket preimage |
| <a id="nc-c-핵심-계약과-tdd"></a>핵심 계약과 TDD | C ticket preimage |
| <a id="nc-c-완료-조건"></a>완료 조건 | C ticket preimage |
| <a id="nc-c-상태"></a>상태 | C ticket preimage |
| <a id="nc-c-current-proof_requests--f-single-runner"></a>Current proof_requests · F single runner | C ticket preimage |
| <a id="nc-c-shared_contracts--2026-11-12-initial-source-inspection"></a>shared_contracts · 2026-11-12 initial source inspection | C ticket preimage |
| <a id="nc-c-source-bindings-before-handoff"></a>Source bindings before handoff | C ticket preimage |
| <a id="nc-c-dependency_requests"></a>dependency_requests | C ticket preimage |
| <a id="nc-c-proof_requests--initial-exact-boundaries"></a>proof_requests · initial exact boundaries | C ticket preimage |
| <a id="nc-c-c-b-file-02--concrete-canonical-reader-mode-for-b-c-file-01"></a>C-B-FILE-02 · concrete canonical reader mode for B-C-FILE-01 | C ticket preimage |
| <a id="nc-c-c-a-page-02--reader-mount-boundary"></a>C-A-PAGE-02 · reader mount boundary | C ticket preimage |
| <a id="nc-c-c-consumer-01--inspected-product-routing"></a>C-CONSUMER-01 · inspected product routing | C ticket preimage |
| <a id="nc-c-c-proof-auth-red-01--ready-for-f-execution-before-repair"></a>C-PROOF-AUTH-RED-01 · ready for F execution before repair | C ticket preimage |
| <a id="nc-c-c-wire-02--concrete-declarations-for-f-req-c01-implementation-in-progress"></a>C-WIRE-02 · concrete declarations for F-REQ-C01 (implementation in progress) | C ticket preimage |
| <a id="nc-c-c-wire-03--pageresult-mount-ready-declarations-supersedes-page-shape-in-c-wire-02"></a>C-WIRE-03 · page/result mount ready declarations (supersedes page shape in C-WIRE-02) | C ticket preimage |
| <a id="nc-c-c-impl-04--pending-bf-compile-closure"></a>C-IMPL-04 · pending B/F compile closure | C ticket preimage |
| <a id="nc-c-c-proof-page-05--source-batch-ready-for-owning-validation"></a>C-PROOF-PAGE-05 · source batch ready for owning validation | C ticket preimage |
| <a id="nc-c-c-cli-large-07--concrete-consumers-and-source-handoff"></a>C-CLI-LARGE-07 · concrete consumers and source handoff | C ticket preimage |
| <a id="nc-c-c-f-auth-08--actual-non-operator-endpoint-supply"></a>C-F-AUTH-08 · actual non-operator endpoint supply | C ticket preimage |
| <a id="nc-c-c-page-correction-09--source-change-request-before-refreeze"></a>C-PAGE-CORRECTION-09 · source change request before refreeze | C ticket preimage |
| <a id="nc-c-c-witness-correction-10--source-change-request"></a>C-WITNESS-CORRECTION-10 · source change request | C ticket preimage |
| <a id="nc-c-c-hybrid-uds-11--dedicated-actual-reader-test-authored"></a>C-HYBRID-UDS-11 · dedicated actual-reader test authored | C ticket preimage |
| <a id="nc-c-c-page-correction-12--cursor-input-error-taxonomy"></a>C-PAGE-CORRECTION-12 · cursor input error taxonomy | C ticket preimage |
| <a id="nc-c-consumed--a-final-anchor-authority"></a>consumed · A final anchor authority | C ticket preimage |
| <a id="nc-c-c-compile-correction-13"></a>C-COMPILE-CORRECTION-13 | C ticket preimage |
| <a id="nc-c-c-test-correction-14--existing-fixture-interface"></a>C-TEST-CORRECTION-14 · existing fixture interface | C ticket preimage |
| <a id="nc-c-consumed--f-actual-benchmark-caller-and-oracle"></a>consumed · F actual benchmark caller and oracle | C ticket preimage |
| <a id="nc-c-c-b-red-consumed-15"></a>C-B-RED-CONSUMED-15 | C ticket preimage |
| <a id="nc-c-c-auth-repair-16--executed-red-consumed-before-source-change"></a>C-AUTH-REPAIR-16 · executed RED consumed before source change | C ticket preimage |
| <a id="nc-c-c-hybrid-mount-17--implemented-b-api-consumed--source-change-request"></a>C-HYBRID-MOUNT-17 · implemented B API consumed / source change request | C ticket preimage |
| <a id="nc-c-c-large-key-18--f-correction-consumed-before-child-refreeze"></a>C-LARGE-KEY-18 · F correction consumed before child refreeze | C ticket preimage |
| <a id="nc-c-c-source-ready-19--owned-leaf-handoff-not-qualification"></a>C-SOURCE-READY-19 · owned leaf handoff, not qualification | C ticket preimage |
| <a id="nc-c-c-converter-correction-20--same-boundary-validation-before-owning-run"></a>C-CONVERTER-CORRECTION-20 · same-boundary validation before owning run | C ticket preimage |
| <a id="nc-c-c-f-large-config-21--exact-remaining-parent-precondition"></a>C-F-LARGE-CONFIG-21 · exact remaining parent precondition | C ticket preimage |
| <a id="nc-c-c-b-rebind-22--synchronous-native-graph-reader"></a>C-B-REBIND-22 · synchronous Native graph reader | C ticket preimage |
| <a id="nc-c-c-budget-oracle-23--test-only-extension-before-uds-qualification"></a>C-BUDGET-ORACLE-23 · test-only extension before UDS qualification | C ticket preimage |
| <a id="nc-c-c-filter-oracle-24--same-mounted-hybrid-body-extension"></a>C-FILTER-ORACLE-24 · same mounted Hybrid body extension | C ticket preimage |
| <a id="nc-c-consumed--f-replystreamlarge-source-closure"></a>consumed · F reply/stream/Large source closure | C ticket preimage |
| <a id="nc-c-c-test-mount-correction-25"></a>C-TEST-MOUNT-CORRECTION-25 | C ticket preimage |
| <a id="nc-c-c-custody-oracle-26--unfinished-physical-provider-after-client-cancellation"></a>C-CUSTODY-ORACLE-26 · unfinished physical provider after client cancellation | C ticket preimage |
| <a id="nc-c-c-proof-lib-consumed-27--custody-test-ordering-correction"></a>C-PROOF-LIB-CONSUMED-27 / custody test ordering correction | C ticket preimage |
| <a id="nc-c-c-hybrid-red-rca-28--actual-uds-barrier-failure"></a>C-HYBRID-RED-RCA-28 · actual UDS barrier failure | C ticket preimage |
| <a id="nc-c-c-proof-large-consumed-29"></a>C-PROOF-LARGE-CONSUMED-29 | C ticket preimage |
| <a id="nc-c-c-hybrid-publication-30--exact-first-phase-failure"></a>C-HYBRID-PUBLICATION-30 · exact first-phase failure | C ticket preimage |
| <a id="nc-c-c-publication-admission-rca-31--source-bound-routing-cause"></a>C-PUBLICATION-ADMISSION-RCA-31 · source-bound routing cause | C ticket preimage |
| <a id="nc-c-c-hybrid-staging-consume-32"></a>C-HYBRID-STAGING-CONSUME-32 | C ticket preimage |
| <a id="nc-c-c-hybrid-green-consumed-33--same-body-after-fixture-repair"></a>C-HYBRID-GREEN-CONSUMED-33 · same body after fixture repair | C ticket preimage |
| <a id="nc-c-c-owning-green-consumed-34--consumer-boundary-remains-open"></a>C-OWNING-GREEN-CONSUMED-34 · consumer boundary remains open | C ticket preimage |
| <a id="nc-c-c-session-hardening-35--current-calling-thread-scope"></a>C-SESSION-HARDENING-35 · current calling-thread scope | C ticket preimage |
| <a id="nc-c-c-sh35-red-request--f-single-runner"></a>C-SH35-RED-REQUEST · F single runner | C ticket preimage |
| <a id="nc-c-c-sh36-red-consumed--owner-repair-authorized"></a>C-SH36-RED-CONSUMED / owner repair authorized | C ticket preimage |
| <a id="nc-c-c-sh36-green-request--current-complete-owned-freeze"></a>C-SH36-GREEN-REQUEST · current complete owned freeze | C ticket preimage |
| <a id="nc-c-c-session-hardening-closeout-37"></a>C-SESSION-HARDENING-CLOSEOUT-37 | C ticket preimage |
| <a id="nc-c-c-session-hardening-38--second-calling-thread-pass"></a>C-SESSION-HARDENING-38 · second calling-thread pass | C ticket preimage |
| <a id="nc-c-c38-bounded-closeout--f-refresh-remains-not_run"></a>C38 bounded closeout / F refresh remains NOT_RUN | C ticket preimage |
| <a id="nc-c-c-continue-39--common-eligibility-versus-inline-lexical-filters"></a>C-CONTINUE-39 · common eligibility versus inline lexical filters | C ticket preimage |
| <a id="nc-c-c39-red-request--exact-live-sdkserver-consumers"></a>C39-RED-REQUEST · exact live SDK/server consumers | C ticket preimage |
| <a id="nc-c-c-public-support-40--f56-read-only-callerselection-handoff"></a>C-PUBLIC-SUPPORT-40 · F56 read-only caller/selection handoff | C ticket preimage |
| <a id="nc-c-actual-caller-chain-and-maintainedunsupported-capability"></a>Actual caller chain and maintained/unsupported capability | C ticket preimage |
| <a id="nc-c-authoritative-binding-facts-existing-fields-no-inferred-identity"></a>Authoritative binding facts (existing fields, no inferred identity) | C ticket preimage |
| <a id="nc-c-read-only-source-identities-for-f-consumption"></a>Read-only source identities for F consumption | C ticket preimage |
| <a id="nc-c-c41-c39-red-consumed--actual-consumer-failures-and-owner-repair"></a>C41-C39-RED-CONSUMED · actual consumer failures and owner repair | C ticket preimage |
| <a id="nc-c-c41-green-request--final-declared-fix--source-freeze"></a>C41-GREEN-REQUEST · final declared fix / source freeze | C ticket preimage |
| <a id="nc-c-c-continue-closeout-42--actual-raw-green-and-read-only-caller-contract"></a>C-CONTINUE-CLOSEOUT-42 · actual raw GREEN and read-only caller contract | C ticket preimage |
| <a id="nc-c-c43-caller-profile-contract--producerconsumer-proposal-before-source-release"></a>C43-CALLER-PROFILE-CONTRACT · producer/consumer proposal before source release | C ticket preimage |
| <a id="nc-c-c44-profile-prepared--accepted-f64-api-external-candidates-only"></a>C44-PROFILE-PREPARED · accepted F64 API, external candidates only | C ticket preimage |
| <a id="nc-c-c45-cli-output-red-prepared--dup-cli-01-consumed-no-mounted-source"></a>C45-CLI-OUTPUT-RED-PREPARED · DUP-CLI-01 consumed, no mounted source | C ticket preimage |
| <a id="nc-c-c46-protocol-source-ready--explicit-source_edit_release-consumed"></a>C46-PROTOCOL-SOURCE-READY · explicit SOURCE_EDIT_RELEASE consumed | C ticket preimage |
| <a id="nc-c-c47-profile-consumers-source-ready--private-mounts-complete-owning-proof-requested"></a>C47-PROFILE-CONSUMERS-SOURCE-READY · private mounts complete, owning proof requested | C ticket preimage |
| <a id="nc-c-c48-cli-acceptance-refreeze--explicit-defaultjsonordinary-pretty-gold"></a>C48-CLI-ACCEPTANCE-REFREEZE · explicit default/JSON/ordinary pretty gold | C ticket preimage |
| <a id="nc-c-c49-owning-terminal-followthrough--current-user-requires-actual10-green"></a>C49-OWNING-TERMINAL-FOLLOWTHROUGH · current user requires actual10 GREEN | C ticket preimage |
| <a id="nc-c-c50-cli-actual-green--reuse2-remaining8-only"></a>C50-CLI-ACTUAL-GREEN · reuse2, remaining8 only | C ticket preimage |
| <a id="nc-c-c51-f66-in-flight--remaining8-admitted-no-duplicate-cli"></a>C51-F66-IN-FLIGHT · remaining8 admitted, no duplicate CLI | C ticket preimage |
| <a id="nc-c-c52-peer-io-actual-failure-910-private-fixture-repair-boundary"></a>C52-PEER-IO-ACTUAL-FAILURE ·9/10, private fixture repair boundary | C ticket preimage |
| <a id="nc-c-c53-peer-io-source-ready--exact-affected4-request"></a>C53-PEER-IO-SOURCE-READY · exact affected4 request | C ticket preimage |
| <a id="nc-c-c54-requested10-verified--actual-body-closure-no-duplicate-execution"></a>C54-REQUESTED10-VERIFIED · actual body closure, no duplicate execution | C ticket preimage |
| <a id="nc-c-c55-session-hardening-oracle--isolated-count-and-retained-view-guards"></a>C55-SESSION-HARDENING-ORACLE · isolated count and retained-view guards | C ticket preimage |
| <a id="nc-c-c56-oracle-source-ready--exact-test-only-release-consumed"></a>C56-ORACLE-SOURCE-READY · exact test-only release consumed | C ticket preimage |
| <a id="nc-c-c57-session-hardening-verified--independent-guards-actual-owning-proof"></a>C57-SESSION-HARDENING-VERIFIED · independent guards, actual owning proof | C ticket preimage |
| <a id="nc-c-c58-nonoverlap-remainder-check--no-independent-c-task-left"></a>C58-NONOVERLAP-REMAINDER-CHECK · no independent C task left | C ticket preimage |
| <a id="nc-c-c59-original-admitted-read-contract--new-concrete-caller-gap-prepare-only"></a>C59-ORIGINAL-ADMITTED-READ-CONTRACT · new concrete caller gap, prepare only | C ticket preimage |
| <a id="nc-c-c60-original-admitted-read-mount--sole-decoder-and-grant-bearing-reads"></a>C60-ORIGINAL-ADMITTED-READ-MOUNT · sole decoder and grant-bearing reads | C ticket preimage |
| <a id="nc-c-c61-c32-owning-followthrough--actual-requested32-f-sole-runner"></a>C61-C32-OWNING-FOLLOWTHROUGH · actual requested32, F sole runner | C ticket preimage |
| <a id="nc-c-c62-f76-compiler-repair--dependency-free-fixture-correction-behavior-still-not_run"></a>C62-F76-COMPILER-REPAIR · dependency-free fixture correction, behavior still NOT_RUN | C ticket preimage |
| <a id="nc-c-c63-requested32-verified--actual-green-closeout-no-duplicate-runner"></a>C63-REQUESTED32-VERIFIED · actual GREEN closeout, no duplicate runner | C ticket preimage |
| <a id="nc-c-c64-session-hardening-budget-red--current-thread-scope-exact-owner-defects"></a>C64-SESSION-HARDENING-BUDGET-RED · current-thread scope, exact owner defects | C ticket preimage |
| <a id="nc-c-c65-budget-owner-repair--actual-red2-and-canonical-checkpoints"></a>C65-BUDGET-OWNER-REPAIR · actual RED2 and canonical checkpoints | C ticket preimage |
| <a id="nc-c-c66-session-hardening-verified--red2--green34-scoped-complete"></a>C66-SESSION-HARDENING-VERIFIED · RED2 → GREEN34, scoped complete | C ticket preimage |
| <a id="nc-c-c67-current-audit-chunk-schema-red--valid-producer-metadata-rejected"></a>C67-CURRENT-AUDIT-CHUNK-SCHEMA-RED · valid producer metadata rejected | C ticket preimage |
| <a id="nc-c-c68-schema-owner-repair--independent-reds-and-one-bounded-scanner-correction"></a>C68-SCHEMA-OWNER-REPAIR · independent REDs and one bounded scanner correction | C ticket preimage |
| <a id="nc-c-c69-current-audit-verified--valid-chunk-and-incomplete-coverage-now-work"></a>C69-CURRENT-AUDIT-VERIFIED · valid chunk and incomplete coverage now work | C ticket preimage |
| <a id="nc-c-c70-session-hardening-source-binding--semantic-file-witness-gap-external-preparation"></a>C70-SESSION-HARDENING-SOURCE-BINDING · semantic file witness gap, external preparation | C ticket preimage |
| <a id="nc-c-c71-canonical-file-source-binding--repair-mounted-f-only-green-pending"></a>C71-CANONICAL-FILE-SOURCE-BINDING · repair mounted, F-only GREEN pending | C ticket preimage |
| <a id="nc-c-c72-actual-sdk-green--initial-trigger-and-retainedpublic-consumers-verified"></a>C72-ACTUAL-SDK-GREEN · initial trigger and retained/public consumers verified | C ticket preimage |
| <a id="nc-c-c73-actual-runtime-green--all-four-remaining-functional-bodies-verified"></a>C73-ACTUAL-RUNTIME-GREEN · all four remaining functional bodies verified | C ticket preimage |
| <a id="nc-c-c74-actual-api-green-closeout--c-ticket-closed"></a>C74-ACTUAL-API-GREEN-CLOSEOUT · C ticket closed | C ticket preimage |
| <a id="nc-c-c75-session-hardening-audit--existing-green-retained"></a>C75-SESSION-HARDENING-AUDIT · existing GREEN retained | C ticket preimage |
| <a id="nc-c-c76-published-operation-metadata--independent-p1-scope-phase-a-red-pending"></a>C76-PUBLISHED-OPERATION-METADATA · independent P1 scope, phase-A RED pending | C ticket preimage |
| <a id="nc-c-c77-published-metadata-green-closeout--c76-supplier-scope-complete"></a>C77-PUBLISHED-METADATA-GREEN-CLOSEOUT · C76 supplier scope complete | C ticket preimage |
| <a id="nc-c-c78-read-session-lint-repair--two-file-scope-f-verification-pending"></a>C78-READ-SESSION-LINT-REPAIR · two-file scope, F verification pending | C ticket preimage |
| <a id="nc-c-c79-read-session-lint-green-closeout--c78-exact-two-file-scope"></a>C79-READ-SESSION-LINT-GREEN-CLOSEOUT · C78 exact two-file scope | C ticket preimage |
| <a id="nc-c-c81-native-history--new-functional-scope-producer-contract-pending"></a>C81-NATIVE-HISTORY · new functional scope, producer contract pending | C ticket preimage |
| <a id="nc-c-c82-kernel-history-loan--exclusive-new-leaf-pure-helper-scope-verified"></a>C82-KERNEL-HISTORY-LOAN · exclusive new leaf, pure helper scope VERIFIED | C ticket preimage |
| <a id="nc-c-c83-actual-history-sdk-uds--green--verified-for-fixed-source-actual-sdkuds"></a>C83-ACTUAL-HISTORY-SDK-UDS · GREEN / VERIFIED for fixed-source actual SDK/UDS | C ticket preimage |
| <a id="nc-c-c84-current-scope-audit--c83-functional-green-retained-whole-chat-completion-not-achieved"></a>C84-CURRENT-SCOPE-AUDIT · C83 functional GREEN retained, whole-chat completion NOT achieved | C ticket preimage |
| <a id="nc-c-c85-interface-supply-closeout--green--verified--complete"></a>C85-INTERFACE-SUPPLY-CLOSEOUT · GREEN / VERIFIED / complete | C ticket preimage |
| <a id="nc-c-c85-session-hardening--complete-no-confirmed-in-scope-defect"></a>C85-SESSION-HARDENING · complete, no confirmed in-scope defect | C ticket preimage |


### 2026-11-16 History contract and Text plan consolidation

NC-H's implemented source carrier/build/member/query contract is consolidated in
[NOV-12-001](adr/NOV-12-001-native-query-and-semantic-engine.md#native-history-publication-and-read-contract).
Completed H-API-07 compile retries/frozen-runner instructions are retired; Q
library7, Runtime2 and C83 retain their original scoped receipts in NC-H.
H-CLOSE-02 is removed from the actionable queue and retained as completed proof.
Actual S caller/production proof, authoritative snapshot export/high-water join
and installed migration remain open; the full existing authority/design is kept.

TANTIVY-RETIREMENT points to NC-TEXT for implemented NTX1a/NTX2A and later
Descriptor failures instead of reissuing their initial implementation. The paid
Java inventory lender and seed graph installation already exist at the actual
prepare_preseed_pair_v7 caller; its lifetime and candidate behavior proof remain
separate. Original Hybrid/installed/SDK60/performance/removal gates are unchanged.
The earlier pattern references below are historical design context, not a claim
of current comparative performance or an implementation assignment.

Exact dirty preimages and SHA-256 manifest for all five edited documents:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov15-history-text-plan-consolidation-xr2xmiot`.

Recorded H identities below identify their original proof cohort only. They do
not attest current bytes or assign exclusive parent-file ownership. Superseded
carrier identity: `14eea9d228fbdad03a10f3681aef5c8d58dbf2285990b5b36f67b2e34f79a3df`.

| Source | SHA256 |
| --- | --- |
| `crates/quanta-index-contract/src/index.rs` | `f5315294fe8d1e72482682c4d5d590cb52e03ba8206a2e414482fa4c3eea7b35` |
| `crates/quanta-index-contract/src/index/history.rs` | `5d5c1be3e5916288f34370c31a88a738fea4692071baa57a3907159e3d9d384a` |
| `crates/quanta-index-contract/src/index/history/source_input.rs` | `af37947e595fdf579467ec742e8b720299de282a0709c9ec6b3dbcfd1b44220d` |
| `crates/quanta-index-core/src/domains/auxiliary.rs` | `577056c250c27214efc17bee1e11cad476e6f7e75765569212e1f0e96b55c354` |
| `crates/quanta-index-catalog/src/auxiliary.rs` | `8464fdc6650f0c9f826697775389eaa1015bc35366ad44068721eaf36694cdef` |
| `crates/quanta-index-search-plane/src/auxiliary_authority.rs` | `18166b7c913f90de2117ee18a9fd754a28ab9419cbc0575cf22118e78bdfa8f4` |
| `crates/quanta-index-search-plane/src/auxiliary_authority/history_source.rs` | `a0408e587eb83bc39a4e9480d1a4b9bee87825a522a44fcd99b97b5c7e39559d` |
| `crates/quanta-index-search-plane/src/auxiliary_authority/history_source/tests.rs` | `05b1bd120a8e5b8d9ab6653d4d77e71630f05682a7f24a7bba94590000693817` |
| `crates/quanta-index-search-plane/src/lib.rs` | `b558760e6b145935ca85c5fc30949eea3eadab81abcf3e84faf4c0b8be0a25c9` |
| `crates/quanta-index-search-plane/src/native_history.rs` | `9aea62459f9931bff8c2bee658553bc4fe41d6a61806d69f4951545c348ba42b` |
| `crates/quanta-index-search-plane/src/native_history/build.rs` | `6ef368bfdb612f6cd9cd09b4139bb7387f92a42bbbe9fbf8dba8a583ab00e620` |
| `crates/quanta-index-search-plane/src/native_history/query.rs` | `b639dc37ae051b1fa91fac0b0b67109b0bfdd0861320ca4aed3b6a2e1717505c` |
| `crates/quanta-index-search-plane/src/native_history/reader.rs` | `4abddda107f40e1ed3e2da859a37e4bbe4012ec69fdef6667047bbcda726759e` |
| `crates/quanta-index-search-plane/src/query_dispatcher/mod.rs` | `e0a7787c484faa08f88d1430a714a3f9f22d9e8d029d727faaea068ddc4009af` |
| `crates/quanta-index-search-plane/src/query_dispatcher/routes/mod.rs` | `4d4dd87d8b64bee8773a764b487bf10df39fb4437ab1211378cab3b8fc3dfd00` |
| `crates/quanta-index-search-plane/src/query_dispatcher/routes/history.rs` | `da867309e3f25353e94900bd2a3a0ce748cf80e0e65e5b64ae06333b72ef91cb` |
| `crates/quanta-index-search-plane/src/query_dispatcher/routes/history_records.rs` | `4eb72ffc921ebc4944fb70fe8174c1204762221ea0af86b1c588ca39a7dfb136` |
| `crates/quanta-index-search-plane/src/readiness/mod.rs` | `ec0518c103272a3cccc731da1ee79c2d8aa9948523611d83d9f7d14ce385737b` |
| `crates/quanta-index-search-plane/src/readiness/serde_support.rs` | `13be86d72163c346f4b9fb547ffefc6eaa837bf179fcee9cc88232aea3bb2069` |
| `crates/quanta-index-searchd-runtime/tests/e2e_auxiliary_catalog.rs` | `d0736a6942c6e10623161985749cfd9373f04aa438149795f7b041d17147a73b` |
| `crates/quanta-index-searchd-runtime/tests/e2e_auxiliary_catalog/history_source_readback.rs` | `3ee123b508ef45bd536ad9a60a4a26884cc3f8ee418a66f754ab6bd72c572db4` |
| `crates/quanta-index-searchd-runtime/tests/e2e_auxiliary_catalog/history_native.rs` | `99d00718c65a1d1868ee16bef714dcb640d652d4fea3185de76f5164a0e1a4a5` |

Retired Text design reference routes: [reference](#tantivy-retirement-plan-preimage), [reference](../crates/quanta-index-catalog/src/native/authority/managed_install.rs#L472), [reference](../crates/quanta-index-catalog/src/native/authority/managed_install.rs#L773), [reference](../crates/quanta-index-core/src/index/budget.rs#L143), [reference](../crates/quanta-index-core/src/index/staging_payload.rs#L48), [reference](../crates/quanta-index-lexical/src/native/text.rs#L10206), [reference](../crates/quanta-index-lexical/src/native/text/cold_tokens.rs#L350), [reference](../crates/quanta-index-lexical/src/native/text/dense_posting/write.rs#L469), [reference](../crates/quanta-index-lexical/src/native/text/occurrence_pack.rs#L420), [reference](../crates/quanta-index-lexical/src/native/text/tests/inventory_trace_tests.rs#L170), [reference](../crates/quanta-index-storage/src/object.rs#L1726), [reference](https://arxiv.org/abs/2104.08663), [reference](https://arxiv.org/abs/2210.11934), [reference](https://cormack.uwaterloo.ca/cormack/cormacksigir09-rrf.pdf), [reference](https://github.com/apache/lucene/blob/main/lucene/core/src/java/org/apache/lucene/index/IndexWriter.java), [reference](https://github.com/apache/lucene/blob/releases/lucene/10.3.0/lucene/core/src/java/org/apache/lucene/index/TermsHashPerField.java), [reference](https://github.com/meta/rocksdb/wiki/MANIFEST), [reference](https://lucene.apache.org/core/10_3_0/core/org/apache/lucene/util/BytesRefHash.html), [reference](https://nlp.stanford.edu/IR-book/html/htmledition/single-pass-in-memory-indexing-1.html), [reference](https://trec.nist.gov/data/reljudge_eng.html), [reference](https://www.elastic.co/docs/reference/elasticsearch/rest-apis/reciprocal-rank-fusion), [reference](https://www.sqlite.org/wal.html).


### 2026-11-15 SDK producer contract cleanup

OCT-04-003 now retains the implemented preparation/publication/caller contract,
public examples and original recovery obligations. Its old uncommitted-API label,
main/private-branch comparison tables and compiler queues are retired. Legacy
SearchCorpusBatch lowering is scoped separately from selected-view Native APIs.
E01 reuses the actual committed-FULL/owned-receipt Symbol caller; ImportGraph's
static call path is not an executed success or failure. RFC 17.3 points to actual
Core interfaces rather than schematic ports to recreate. Fixed product/IDE/
resource/installed gates and E01's original oracles remain unchanged.

Recorded Oct-8/9 identities below preserve their original source scope only:

| Record | Identity | Recorded scope |
| --- | --- | --- |
| Main Oct-9 daemon | `7e2b00a6aafa2768dd41bc4d1be63661d9e4b968693920e0e64c50441b65524b` | SDK L2 five tests/eight crash cuts; not Semantica qualification |
| Earlier main-split daemon | `1005ff0b3034dd881c3d89875573d382530105db5e6ffb741b20101acca0fbdd` | One process scenario/four filtered; not the five-scenario rail |
| Recorded remote main | `433a9363ed7ce52cd60a7c33842e9a391a815481` | Then-observed remote HEAD, not today's remote state or CI |
| Isolated daemon | `0bbd47275904d0cf595a4bc195cd412af3092dbe0e503412530d85da0982bcdb` | Five L2/eight cuts and 300/10 skipped daemon scope; not performance/release |
| Semantica R3 source | `2d2669674eef6208f5ff61a93f046e43b15cb02cc3b49df86db6d0ca9eda1399` | compile101/19 kernel-contract diagnostics/body0 |
| Committed-base Semantica source | `42f301a8c09a43c16b74c881cb3000bea5b287e3f41865c2b34d16365aaa3b93` | compile101/101 parser diagnostics/body0 |
| Foreign-overlay Semantica source | `816a260c609bcc63dc2a67289ad098adc3cdec4150b550f9f830589b770891af` | run `20261008T152558.067342Z-f3564a380bae`, compile101/334 diagnostics in126 files/body0 |

These counts do not describe current shared main. Exact pre-edit ADR/RFC/E01
bodies, old selectors/branches and SHA-256 manifest are at:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov15-sdk-producer-contract-cleanup-q48vlh_7`.


### 2026-11-15 RFC source map and plan reconciliation

RFC 2/17.4–17.6 replaces decision-time missing-module/file-creation lists with
current source owners and standing producer/caller contracts. Existing Native
Kernel/Storage/DTO/SDK routing is not a new W0/W1 task. The original Stage exits,
IDE/Auto, replacement, work/resource and R01–R40 gates remain unchanged.
The delivered foundation contract lives in NOV-07-001; E02 reuses its four cuts
and canonical WAVES order instead of another chat-specific step table.
Legacy dependencies and current product/installed acceptance remain open in
existing packets. Exact pre-edit RFC/plan/ADR bodies and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov15-rfc-source-reconciliation-lfrg9sn5`.

### 2026-11-15 P07 provider packet retirement

The Oct-28 entrypoint, verification map and duplicate P07 ticket are retired.
Their implemented configured-Host contract is retained in
[NOV-07-001](adr/NOV-07-001-native-index-execution-and-custody.md#decision) and
[E02 Provider](plans/oct-22-finalizing/E02-publication-recovery.md#configured-native-provider-status-20261030-c).
Current SDK/Runtime/Published inputs and owning execution are already maintained
by [NC-F's P07 packet](plans/nov-12-native-cutover/tickets/NC-F-integration.md#p07-final-actions-20261115).
This retires a duplicate document queue; it does not close public/installed,
remote/provider, DELTA or product acceptance. The original E02 CP1–CP3/five-cut
contract and B05 installed scope remain unchanged.

| Retired path | Current authority |
| --- | --- |
| `docs/plans/oct-28-e02-native-closeout/README.md` | [E02 routing](plans/oct-22-finalizing/README.md#e02) |
| `docs/plans/oct-28-e02-native-closeout/VERIFICATION.md` | [E02 acceptance](plans/oct-22-finalizing/E02-publication-recovery.md#e02-checkpoint-acceptance) and the dated proof below |
| `docs/plans/oct-28-e02-native-closeout/tickets/P07-native-provider.md` | [NC-F P07 acceptance](plans/nov-12-native-cutover/tickets/NC-F-integration.md#p07-final-actions-20261115) |

Recorded run40 proof, reconciled on 2026-11-12, not a new execution:

| Scope | Immutable run and result |
| --- | --- |
| Whole `retrieval::voyage_adapter`, Runtime class `502ba7d77f57` | `20261110T235042.349793Z-1f0f14806040`, **282/282 PASS**, exit 0. Includes actual initialized Host HTTPS, proxy/CONNECT, TLS/refusal, cancellation/custody and codec bodies. |
| Runtime SDK facade `native_semantic_artifacts_v3::tests_v3::configured_sdk_v3` | `20261110T233215.095351Z-5ebc273a66e6`, **3/3 PASS**, exit 0. This is not the separate SDK executor's public Host HTTP test. |

The [immutable run40 audit](/Users/songmin/Library/Application%20Support/semantica-codegraph-v2/recovery/p07-runtime-closeout-20261109-01a183c0/run-40/final-six-scope-audit.json)
binds source `7474831961…`, receipt hashes and environment/toolchain. The old
request `0ebcece46ed34f33c9b51d8459630862` and Runtime class `502ba7d77f57`
are historical resolution, not today's unfinished inventory. At that audit
68/76 postimages matched; the eight differences and raw readback details remain
in the exact preimage. Those GREENs do not qualify newer source.

C3's [recorded status](/tmp/c3-r23-v48-proof.sy5wke13/closeout-current-status.json)
was Host7/Runtime88 NOT_RUN; SDK classes `9b11044c90bc`/`769bd332637d` were
separate from Runtime facade3. Linux attempt13/retry2 had an interrupted
supervision snapshot, not a final terminal. Current requests, platform/feature
inventory, transport credentials and incumbent/terminal reconciliation follow
NC-F and its existing provider owner. Do not resubmit an old fixed-count request
or infer a live container from those snapshots.

Exact dirty preimages for all three retired files, affected routing and the
one-link historical-ledger correction have repository-relative paths and a
SHA-256 manifest at:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov15-p07-packet-retirement-wh40ctfv`.


### 2026-11-15 completed implementation packet consolidation

Completed B01–B83, Alias/Posting, A–E and F1/F2 implementation/dispatch prose is
retired from WORKPLAN. Inventory Diff's standing six-counter contract is in
[NOV-07-001](adr/NOV-07-001-native-index-execution-and-custody.md#inventory-diff-observation).
Current tickets retain actual code/product/installed acceptance. RCA keeps its
source-bound failures; WORKPLAN keeps unique proof excerpts, original fragments
and exact-source lookup. No product or release gate is closed by this cleanup.
Exact pre-edit bodies and SHA-256 manifest for this consolidation:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov15-completed-packet-retirement-lwxvqccm`.

Earlier Nov-15 consolidations retained these recovery locations:

| Earlier scope | Exact preimages and manifest |
| --- | --- |
| <a id="2026-11-15-resume-and-producer-checkpoint-retirement"></a>2026-11-15 resume and producer checkpoint retirement | `/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov15-checkpoint-retirement-2h2o0z0z` |
| <a id="2026-11-15-completed-packets-and-f1-f2-routing"></a>2026-11-15 completed packets and F1-F2 routing | `/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov15-stale-workplan-mvxyx0op` |
| <a id="2026-11-15-active-plan-and-control-contract-consolidation"></a>2026-11-15 active plan and control contract consolidation | `/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov15-active-plan-consolidation-o7g4twdd` |
| <a id="2026-11-15-source-contracts-and-recovery-index-compaction"></a>2026-11-15 source contracts and recovery index compaction | `/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov15-recovery-compaction-hfw76y7t` |

Standing contracts: [contract](adr/NOV-07-001-native-index-execution-and-custody.md#consolidated-implementation-boundaries), [contract](adr/SEP-26-003-retrieval-evidence-custody-and-qualification.md#native-file-replay).

### 2026-11-14 component decisions and live routing

Contracts: [Legacy retention settlement](adr/SEP-27-005-catalog-recovery-supervision-and-proof-custody.md#pinned-handles-failure-settlement-and-retirement),
[Native file replay](adr/SEP-26-003-retrieval-evidence-custody-and-qualification.md#native-file-replay)
and [candidate drain/BOOT](adr/NOV-07-001-native-index-execution-and-custody.md#candidate-preparation-and-selection-durability).
The source map records ordinary SDK/CLI Native routing. NC-D/F and B05 retain
installed recovery, SDK60, holdout and installed P09 gates; C0 reuses its receipt.
Preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/nov14-component-contracts-lz26riby`.

### 2026-11-13 recent component closeout and routing

NOV-07-001/NOV-12-001 own live root/view and same-socket peer/reply custody,
paired FULL/current/BOOT reads and immutable BOOT baselines. Packed-run scratch
uses optional Original memory credit with bounded fallback and separate seeks.
Passive AUDIT/DISPATCH and E02 retire dated counts/claims; four CLOSE-* gates,
B43, DELTA/L3/C2/L1, Runtime5/public SDK1 and NoSolver acceptance remain.
Preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/recent-completed-20261113T051904Z`.
Git HEAD `ade5fadc1a084fbb81eba831861e996081d80867` cannot recover dirty preimages.

### 2026-11-13 ownership and ticket consolidation

[OWNERSHIP](plans/oct-22-finalizing/OWNERSHIP.md) retains hunk/handoff boundaries,
anchors, W205's six-objective denominators and E01–E08/P2I/R01–R40 criteria.
The retired `docs/plans/nov-7-repo-audit-closeout/tickets/P09-native-ipc-terminal.md`
and its directory's `README.md` are consolidated in
[NOV-07-001](adr/NOV-07-001-native-index-execution-and-custody.md#consolidated-implementation-boundaries)
and [NOV-12-001](adr/NOV-12-001-native-query-and-semantic-engine.md#retained-profile-and-terminal-reply-details).
[B05](plans/nov-12-bugbash-c0-p09/tickets/B05-final-verification.md#p09-observer-acceptance)
owns installed DELTA, same-input G1/G2, zero-send refusal, terminal and cleanup.
Historical SDK2/IPC6, poisoned-lock7 and observer8 overlap the 93-body run
`4eb023e4-a5af-462e-b5b0-0d24e8cf9a84`; installed DELTA executed zero.
C0 reuses 1/1 receipt `20261112T094353.543064Z-b94847376727`; no rerun occurred.
Nov-5 retains unique raw ID rows and original XL/Mixed/SDK60 acceptance.

```sh
git show ade5fadc1a084fbb81eba831861e996081d80867:docs/plans/nov-7-repo-audit-closeout/tickets/P09-native-ipc-terminal.md
git show ade5fadc1a084fbb81eba831861e996081d80867:docs/plans/oct-22-finalizing/OWNERSHIP.md
```

Dirty preimages and SHA-256 manifest:
`/Users/songmin/.codex/artifacts/quanta-index-nov-13-doc-preimages/adr-consolidation-20261113T023117Z/`.

### 2026-11-12 seven-ticket code and owner reconciliation

Historical checkpoint; use [current routing](plans/oct-22-finalizing/README.md#활성-티켓과-문서-처분--2026-11-13).
B41 eligibility1/1, B42 consumers61/61, C54 closure10 and F66 Map12→1 were
completed local work. P07 run40 Voyage282/282 and Runtime facade3/3 replaced
initial codec/transport TODOs; eight of76 postimages had changed, and Host7 was
unexecuted. The running Linux attempt13 was not duplicated. At this checkpoint
03B/03D handoff was pending and the existing 증분 chat owned 03C.
Raw P07 receipts and C3 scope: [verification route](#2026-11-15-p07-provider-packet-retirement).
Preimages:
`/Users/songmin/.codex/artifacts/quanta-index-nov-12-doc-preimages/remaining-seven-code-owner-audit-d2k6ezan/`.

### 2026-11-12 completed lexical and runner packets

NC-A is consolidated in [NOV-12-001](adr/NOV-12-001-native-query-and-semantic-engine.md).
Run `134f3e16-0ed1-47e9-90fc-d0f9f050073c`: 8/8, exit0, 528 source identities
stable during that run; [inputs](/tmp/nc-a-hardening-rm87ievv/inputs.json),
[terminal](/tmp/nc-a-hardening-rm87ievv/terminal.json),
[output](/tmp/nc-a-hardening-rm87ievv/nextest.log).
SDK/UDS/CLI run `d99550b0-778a-4ce5-891f-49980c0d97b1`: 29/29 at its recorded
input; [raw output](/tmp/qidx-native-sdk60-f58.d5_o48gj/c41-green.stdout).
Neither receipt qualifies newer consumers or SDK60/ANN/holdout/installed/performance.

B01–B04 are consolidated in [NOV-12-002](adr/NOV-12-002-execution-admission-and-terminal-recovery.md).
Historical 125/125 = coordinator41 + observation18 + execution18 + guest10 + QBC38.
Later coordinator49 and shell12 replace overlapping scopes; eight helpers matched
[activation hashes](/Users/songmin/.codex/task-evidence/qidx-nov12-bugbash-qiisv3su/activation.json).
QBC38 used a temporary coordination root. At consolidation C0/P09 were both
0/1 `NOT_RUN`, with installed inputs `BLOCKED`; later state belongs to
[B05](plans/nov-12-bugbash-c0-p09/tickets/B05-final-verification.md).
The five retired tickets were untracked: restore exact bodies from the mirrored
preimages, not Git:
`/Users/songmin/.codex/artifacts/quanta-index-nov-12-doc-preimages/closed-a-and-runner-packets-lo71bewx/`.

### 2026-11-12 decision scope and completed SDK integration

May–Jun LanceDB/generation/separate-activation decisions and SEP-21 concrete
rows are Legacy-scoped. MAY-27 uses integrated `publish_outcome`,
`activate_published` and `SdkError::AfterPublish`; Index source preparation is
implemented, with Semantica/installed/product acceptance separate.
B41/B42 local results at B40 hashes and F62's failure remain source-scoped.
Committed originals: `ade5fadc1`. Dirty preimages under local Codex artifacts:
`quanta-index-nov-12-doc-preimages/decision-scope-and-proof-ac1ysbvl/`.

### 2026-11-12 public usage and operator consolidation

Usage guidance separates Legacy and Native configuration/call paths; workspace
inventory replaces a fixed crate count. The operator runbook retains staging,
producer, replay/FULL, offline recovery and source-bound acceptance, including
P11's then-outstanding target/actor and installed/pair gates. Original checkpoint:
`git show ade5fadc1:docs/operator/state-cutover-runbook.md`.
Dirty preimages under local Codex artifacts:
`quanta-index-nov-12-doc-preimages/usage-and-runbook-lh3weznd/`.

### 2026-11-12 semantic source histories and validation IDs

Semantica R57–R796 claims, PIDs and compiler/body-zero chronology are retired;
Source/Original custody, six-objective criteria and producer/SDK/Host/Linux/Product
gates remain. Nov-5 retains unique validation/run-ID rows and raw failures;
F60 diagnostics and F62 filtered-Recall failure do not qualify newer source.
Original: `git show ade5fadc1:docs/plans/oct-22-finalizing/OWNERSHIP.md`.
Dirty preimages under local Codex artifacts:
`quanta-index-nov-12-doc-preimages/semantic-owner-history-mpvcrejt/`.
Mirrors: `docs/plans/oct-22-finalizing/OWNERSHIP.md`,
`docs/plans/nov-5-indexing-bugbash/README.md`,
`docs/plans/nov-12-native-cutover/AUDIT.md`, `docs/ARCHIVE-INDEX.md`.

### 2026-11-12 late ownership and bugbash entrypoint consolidation

Oct-25–30 E04/E07 claim/retry snapshots and repeated Nov-5 repair narratives
are retired. [Nov-13 preimages](#2026-11-13-ownership-and-ticket-consolidation)
preserve interleaved Semantica/W205/E02 history; [Native dispatch](plans/nov-12-native-cutover/README.md#레인별-착수와-인계)
owns current routing. Original ownership: `git show ade5fadc1:docs/plans/oct-22-finalizing/OWNERSHIP.md`.
Dirty preimages, including the 1,008-line Nov-5 README, under local Codex artifacts:
`quanta-index-nov-12-doc-preimages/late-owner-bugbash-f8c5cxm7/`.
Mirrors: `docs/plans/oct-22-finalizing/OWNERSHIP.md`,
`docs/plans/nov-5-indexing-bugbash/README.md`, `docs/ARCHIVE-INDEX.md`.

### 2026-11-12 ownership and RFC snapshot consolidation

Oct-23–25 ownership and RFC §17.2.2's Oct-12 audit are retired; headings,
shared-file/verification/Catalog/PHYSICAL boundaries, fixed stage graph,
replacement matrix, R01–R40 and [E04](plans/oct-22-finalizing/E04-semantic-ann.md)/[E07](plans/oct-22-finalizing/E07-performance-operations.md)
acceptance remain. Historical tests do not qualify current release/performance.

```sh
git show ade5fadc1:docs/plans/oct-22-finalizing/OWNERSHIP.md
git show ade5fadc1:docs/rfc/oct-10-native-incremental-vnext.md
```

Preimages under local Codex artifacts:
`quanta-index-nov-12-doc-preimages/ownership-rfc-tj40o7op/`.

### 2026-11-12 semantic plan consolidation

E04 retains R18–R22, ANN4K/provider admission, non-seal publication and unmet
product/resource gates. Native decisions live in
[NOV-12-001](adr/NOV-12-001-native-query-and-semantic-engine.md); NC-B/C/F own current work.

```sh
git show ade5fadc1a084fbb81eba831861e996081d80867:docs/plans/oct-22-finalizing/E04-semantic-ann.md
```

Old Lance candidate `5c6d0f8a` ANN4K results do not qualify Native, default callers
or shipped dependency retirement. Legacy LanceDB retains its own path contract.
Preimages under local Codex artifacts:
`quanta-index-nov-12-doc-preimages/semantic-query-si0thsdg/`.

### 2026-11-12 publication and Sidecar closeout

The completed P04 and P08 audit tickets were retired after source and
source-scoped verification review. Their contracts live in
[NOV-07-001](adr/NOV-07-001-native-index-execution-and-custody.md).

| Scope | Completed evidence |
| --- | --- |
| P04 daemon calculations | On the Nov-8 isolated source based on `7a16f48a2`, a debug daemon and the SDK crash fixture observed canonical wire digest, event payload hash and footprint once each for new publication, the attempt stopped after semantic seal, and its Pending recovery. The count scenario passed through recovery and search. Four rejection cases also passed, for five selected/executed/passed cases. The probe was applied only to the isolated source. |
| P08 Sidecar | Source-bound runs covered actual HFS+ foreign-device refusal, held-FD custody, bind rollback and original-ticket retry, post-publication lease refusal, checked rename/delete and final refund. The Nov-9 selection passed 81/81, nextest `d5d5a9cc-51ce-4c76-9b48-a44412fd0a9e`. Earlier counts cover their recorded selections and are not added into a new total. |

The exact committed ticket bodies are recoverable at the pre-removal revision:

```sh
git show ade5fadc1:docs/plans/nov-7-repo-audit-closeout/tickets/P04-publication-batch-proof.md
git show ade5fadc1:docs/plans/nov-7-repo-audit-closeout/tickets/P08-sidecar-parent.md
```

[P09 installed acceptance in B05](plans/nov-12-bugbash-c0-p09/tickets/B05-final-verification.md)
retains its installed DELTA acceptance. Its current input and execution owner
is [B05](plans/nov-12-bugbash-c0-p09/tickets/B05-final-verification.md).
The Nov-7 E02 status table and execution narrative removed from the epic
entrypoint remain recoverable with
`git show ade5fadc1:docs/plans/oct-22-finalizing/README.md`.
Dirty documentation preimages from this pass are preserved outside the checkout
under `quanta-index-nov-12-doc-preimages/closeout-ade5fadc1-nrejxkbe/` in the
local Codex artifacts directory.

### 2026-11-08 November audit ticket closeout

Implemented contracts are consolidated in
[NOV-07-001](adr/NOV-07-001-native-index-execution-and-custody.md).
P01–P03 and P05–P07 were retired from the audit queue on the evidence below.
The [Nov-12 closeout](#2026-11-12-publication-and-sidecar-closeout) records the
later P04 daemon counts and P08 Sidecar custody. The later
[Nov-13 consolidation](#2026-11-13-ownership-and-ticket-consolidation) retires the
audit index and moves P09 installed acceptance to B05.

| Closed scope | Source-scoped execution |
| --- | --- |
| P01 Native ANN | Working tree based on `7a16f48a2`. `./scripts/cargow nextest run --locked -p quanta-index-semantic --lib --no-tests fail -E 'test(ann_store) \| test(ann_lance)'` ran 16/16 with 228 filtered out. Nextest run `86fdd938-9fcd-47aa-b177-88ff49480752`. |
| P02 Go trace-file reply | G69 reproduced the duplicate chunk ID across distinct files. G70 passed dispatcher 39/39 and ordinary Hybrid runtime-risk 2/2 on its fixed input. The [execution record](plans/oct-22-finalizing/VALIDATION.md#source-file-identity-repair--2026-11-06) owns the exact source and ranking scope. |
| P03 read sessions | Working tree based on `7a16f48a2`. Kernel 23/23, Registry 9/9 and UDS 2/2 passed, with 713 filtered out. The SQLite witness counted six lease checks in the prior borrowed path and five in the shared first-stage path. Expiry before reservation caused zero reader reservation and query calls while the original pin survived. |
| P05 Native boot, P06 Source member authentication, P07 Map batch | The combined P04–P07 focused run passed 86/86 across six crates. The real Native boot selection, verification and serve case passed 1/1. The two SDK publication and restart cases also passed on the matched daemon, including eight named crash cuts. Those SDK cases cover P04 behavior. |

Exact copies of the six retired untracked tickets and the pre-compaction P04
ticket are in the local Codex artifacts directory
`quanta-index-nov-08-doc-preimages/audit-tickets/`. The original selectors and
implementation plans are recoverable there.

### 2026-11-07 November closeout

Scope: November 1–7 KST, through `7a16f48a20e2af2a37ed16847509bf6208dc8a6b`.

| Changes | Current authority |
| --- | --- |
| `484e796d3` retired 39 superseded Oct-10/13/17 forwarding pages | [Original recovery mapping](#2026-11-05-forwarding-page-retirement). |
| `d7df99efe`, `de16b193b` corrected completed IPC write settlement, hangup cancellation ordering, typed causes and platform inventory counters | [IPC and custody ADR](adr/NOV-07-001-native-index-execution-and-custody.md). |
| `48666a746` integrated Native indexing, catalog installation, Go trace file ranking, SQLite diagnostics and the pinned rusqlite interface | [Native ADR](adr/NOV-07-001-native-index-execution-and-custody.md) for implemented contracts. [Fixed acceptance scope](plans/oct-22-finalizing/DOD.md) and [current E02](plans/oct-22-finalizing/README.md#e02) for execution. |
| `c5370025b`, `7a16f48a2` updated lexical profiling and Native indexing RCA/workplan | [Native bugbash](plans/nov-5-indexing-bugbash/README.md) owns current source, bounded proofs and measurements. The last recorded Large Off attempt `lo12` failed the original 120-second bound. The subsequent diagnostic build and Large Record were not run in that checkpoint. |

The Oct-28 E02 write map, lane assignments and nine dated ticket bodies were
retired. The [remaining E02 routes](plans/oct-22-finalizing/README.md#e02)
retain open GC/lifecycle, reuse, DELTA, Provider and owning/installed acceptance.
P01 Acked closed on [its selected cohort](plans/oct-22-finalizing/VALIDATION.md#e02-deduplicated-current-work-20261030-root).
The old caller-zero successor diagnosis and the borrowed Provider path as the
only configured route were superseded by the actual DELTA and owned Host paths.
The exact original fourteen files, including the older Provider and verification
instructions, are recoverable from the pre-edit revision:

```sh
git ls-tree -r --name-only 7a16f48a2 docs/plans/oct-28-e02-native-closeout
git show 7a16f48a2:<repository-relative-path>
```

For Native lexical work, the 4,096-byte/128-row occurrence policy and the
4 KiB single Posting Block candidate are retired. The candidate that retired
all block work on any cold-byte increase was also withdrawn. The
[current workplan](plans/nov-5-indexing-bugbash/WORKPLAN.md) retains the original
metric-region and mixed-query bounds. Focused lexical regressions, cached pair
builds and fixed 512 MiB Medium diagnostics have separate scopes from Large,
XL, mixed-load and release acceptance.

#### Nov-7 audit P10

`VERIFIED` on the working tree based on `7a16f48a2`. P10 fixed five links
(benchmark E07 interpretation, three references to the shared Native bugbash
source-availability anchor, and vendored rusqlite SQLCipher license) and four
EOF whitespace findings (three history pages and the process monitor test).
`just lint-doc-paths`, `git diff --check` and
`git diff --check c32cd1915 -- . ':!vendor'` passed. The closed ticket and
dispatch copy were retired from the audit queue. Their exact untracked bodies
were saved in the local Codex artifacts directory
`quanta-index-nov-07-doc-preimages/P10/`. This was a documentation check.

#### Plan and ticket deduplication

At this checkpoint, the nine Nov-7 audit tickets retained their original
paths and acceptance. The ten forwarding documents under
`docs/plans/nov-7-repo-audit-closeout/tickets/packets/` were retired. Their
distinct commands and shared handoff requirements were moved to the tickets
and their index. The exact untracked copies are in the local Codex artifacts
directory `quanta-index-nov-07-doc-preimages/audit-packets/`.

The [current wave plan](plans/oct-22-finalizing/WAVES.md) retains W0–W6, the
fixed [product DoD](plans/oct-22-finalizing/DOD.md), current E02 join order and
the incoming anchors. The dated execution tables, old Provider readiness
assumption and source-specific proof counts are recoverable with
`git show 7a16f48a2:docs/plans/oct-22-finalizing/WAVES.md`.
The [E04 plan](plans/oct-22-finalizing/E04-semantic-ann.md#acceptance-and-rca-routing)
links directly to the original ANN 4K fixed-cohort result and keeps operational
acceptance in E07. The older October failure summaries are recoverable with
`git show 7a16f48a2:docs/plans/oct-22-finalizing/E04-semantic-ann.md`.

### 2026-11-05 Native indexing RCA consolidation

Current RCA, unresolved decisions and implementation/test packets live in
[Nov-5 bugbash](plans/nov-5-indexing-bugbash/README.md).
The prior [E07 body](#nov-5-e07-preimages)
and [E07 wave section](#nov-5-e07-preimages) retain their
dated content with relative links rebased to the archive location.
The E07 contract entry retains Fixed profiles and DoD. Existing wave anchors
resolve to their historical bodies. Source-bound VALIDATION results remain
at their original paths. This migration adds no runtime or performance proof.

### 2026-11-05 forwarding page retirement

The 39 Oct-10/13/17 forwarding pages were removed after their in-tree links
were redirected to current epic owners or the original historical sections.
Their exact pre-removal pages and fragments are recoverable at
`90a0ec340388400828c193809e533de2b1fb9001`:

```sh
git show 90a0ec340:<repository-relative-path>
git ls-tree -r --name-only 90a0ec340 docs/plans
```

The [Oct-22 epics](plans/oct-22-finalizing/README.md) remain the execution owner.
The [Native RFC](rfc/oct-10-native-incremental-vnext.md) and
[R01–R40 DoD](plans/oct-22-finalizing/DOD.md) retain their acceptance scope.

### 2026-10-07 dated packet retirement

The final dated RFC/plan/ticket retirement on 2026-10-07 uses pre-deletion revision
`4f07c3c5ac57f161aa6870a5cc661b0038932993`. It removes 39 Markdown files under
`docs/plans/` plus the redundant `tickets/README.md`; the residual ledger was
retained at that checkpoint and is superseded by the Oct-10 plan below.
The executable handoff schema moved unchanged to
`tools/ci/lane-handoff.schema.json`.

Recover an original body into a separate directory:

```sh
git show 4f07c3c5:<repository-relative-path>
git ls-tree -r --name-only 4f07c3c5 docs/plans tickets
```

| Retired packet | Current contract / remaining owner |
| --- | --- |
| Sep27 code-search RFCs, Sep30 B01–B09 | [Review/corpus/statistics](adr/OCT-05-001-review-admission-and-result-identity.md), [native/update](adr/OCT-05-002-native-capture-clock-and-index-scope.md), [cost/host](adr/OCT-05-004-cost-capacity-and-qualification-boundaries.md); E1/E2/E4/I0 |
| Sep21 residual plan, S21-11/12/13, prompts/handoff usage | [Proof/backup/custody](adr/SEP-27-005-catalog-recovery-supervision-and-proof-custody.md), [installed/pair/actions](adr/OCT-05-004-cost-capacity-and-qualification-boundaries.md#installed-paired-and-operational-acceptance), operator runbooks and executable registry; I0 |
| Jul15 QIT, Sep27 MISC and root ticket index | [Selected regression/platform](adr/SEP-27-005-catalog-recovery-supervision-and-proof-custody.md#selected-regression-and-platform-acceptance), [CI provider](adr/SEP-28-001-circleci-provider-and-credit-boundary.md); test/platform/E1/E2/E4 |
| Jun7 J7Q quality and May25 semantic | [Consumer preview/operator](adr/SEP-27-005-catalog-recovery-supervision-and-proof-custody.md#consumer-preview-and-operator-acceptance), [semantic generation](adr/MAY-31-001-lancedb-semantic-generation-authority.md), cost/review ADRs; semantic/E1/E4/I0 |
| Oct4 owner map / Semantica pointer | [Current ownership](plans/oct-22-finalizing/OWNERSHIP.md#exclusive-boundaries), [consumer acceptance](#oct-22-validation-and-w2-preimages); external producer fact resolution stays producer-owned |

Retired IDs and their original task bodies are recoverable from the revisions
below. They are not additional active tasks; current validation is in the
[closeout validation plan](plans/oct-22-finalizing/VALIDATION.md).
Completed source-bound cache/lifecycle/F15/CI/Medium/Ready9 checkpoints remain in
those ADRs; deleting a packet does not issue fresh execution or qualification.
Unadmitted numeric hardening/holdout targets remain historical proposals.

## Oct-10 plan retirement

Pre-deletion committed revision: `de279c45d0a24cc6bb87a478dc20cda80b5284d7`.
The user requested replacing the old work documents with a new Index-only plan.
Removed bodies:

- `docs/plans/oct-4-parallel-closure/tickets/INDEX.md`
- `docs/plans/oct-8-incremental-index-hardening/README.md`
- `docs/plans/oct-8-incremental-index-hardening/VALIDATION.md`
- `docs/plans/oct-8-incremental-index-hardening/REFERENCES.md`

Recover committed bodies with `git show de279c45:<repository-relative-path>`.
The latest uncommitted scope-only refinement is incorporated in the new plan;
the pre-deletion revision is not claimed to contain that later edit.
Candidate/proof chronology is historical; accepted ADRs and their source-bound
results remain. The Oct-10 plan took over at that checkpoint; its remaining
work is now routed through the [Oct-22 epics](plans/oct-22-finalizing/README.md)
and [source-scoped validation](plans/oct-22-finalizing/VALIDATION.md).
Deletion does not mark pending code, quality, performance or release accepted.

## Earlier recovery boundaries

- `6a3f6afc8c286176962e722ce75524aefcfa7607`: earlier May–Oct05 documentation
  and packet consolidation, including the original `docs/ARCHIVE-INDEX.md` and
  `docs/plans/ARCHIVE-INDEX.md` mappings.
- `a5e87614bee79bf9d67c8358df01313242548798`: earlier Oct07 completed OCT04
  status detail and B07 execution chronology.

Read those historical recovery indexes with `git show <revision>:<path>` for
exact older source/artifact identities and removed-path sets. Dirty/untracked
Sep27 preimages require the external content backup named there; Git cannot
recover never-committed bytes. Temporary external backups are not durable history.
Missing old native/raw/review roots cannot be recreated from hashes or counters.


## Oct-14 execution SSOT consolidation

Current tasks/owners/order: [Oct-22 SSOT](plans/oct-22-finalizing/README.md).
The Oct10 README/NI queue and Wave2 parent/index/ownership/ticket dated status
passes were consolidated. Ticket IDs, unique scope/acceptance contracts,
completed reuse boundaries and the existing VALIDATION results remain.
RFC requirement/IR contracts and Accepted ADR decisions were not replaced.
No pending implementation, measurement, product or release gate was closed.

Pre-edit committed base: `c32cd191554031b9a7d04207ffa3410e8fc201ba`.
That base does **not** contain all dirty/untracked preimages. Their verified
external custody is:

- Archive: `/Users/songmin/.codex/artifacts/qidx-document-custody-20261014T132216Z/preimages.tar.gz`
- SHA-256: `9980c2b5eaff6ed3d8c7745befe7eaa9b1aa24852363bb4c0b80b0798cd5cc9a`
- File hash manifest: `/Users/songmin/.codex/artifacts/qidx-document-custody-20261014T132216Z/manifest.json`
- Coverage: 65 Markdown preimages, including untracked Wave2/NI documents.

Recover to a separate directory with `tar -xzf <archive> -C <recovery-directory>`.
The archive was read back and every member SHA-256 matched before edits.
Keep this external archive with the repository history until a durable committed
custody transfer exists. It is historical recovery, not another execution queue.

### Retired execution prose

The following historical bodies are now stored as reference documents. Current
paths preserve their original headings and link to the moved text so existing
deep links remain usable. Only the Oct-17 SSOT owns actionable status.

| Original entry | Preserved body |
| --- | --- |
| Oct-10 audit | [Historical audit](#oct-10-rfc-and-lexical-preimages) |
| Lexical plan sections 7 and 10 | [Execution order and checkpoints](#oct-10-rfc-and-lexical-preimages) |
| RFC initial section 23.55 register and sections 23.75–23.77 | [Delivery/progress/assignment history](#oct-10-rfc-and-lexical-preimages) |

These moves preserve technical rationale and source-scoped observations. They
do not retire unresolved acceptance or qualify current behavior. Do not append
fresh tasks, percentages, owner assignments or results to the historical bodies.

## Oct-17 residual SSOT consolidation

Current tasks/owners/order live only in [Oct-17 tickets](plans/oct-22-finalizing/README.md). The former19 W2 entries map to7 active residual tickets; the mapping preserves every old ID without reopening completed subfeatures. Existing validation-only gates are consolidated into W2-19, producer outputs into W2-05, and conditional upkeep into W2-09.

The pre-migration dirty/untracked Oct-13 ledger is preserved in [RESIDUAL-LEDGER](#oct-13-wave-2-preimages). At that checkpoint, previous W2 specification and handoff bodies remained at their original paths with historical-reference banners. The Oct-18 retirement below moves those bodies into history and keeps anchor-preserving entrypoints. Their TODO/status statements do not create work. Existing source-bound failures/results remain in VALIDATION; migration is not acceptance.


## Oct-18 final ticket audit and history retirement

Current tasks/status/owners/next gates remain in the seven-row [Oct-22 SSOT](plans/oct-22-finalizing/README.md). Active tickets retain current contracts and acceptance boundaries; they no longer accumulate version-specific commands, candidate suggestions, test counts or next-run chronology. At that checkpoint VALIDATION remained append-only execution history; the Oct-21 compaction below separates its current summary from immutable dated history.

| Retired text | Preserved history | Original path |
| --- | --- | --- |
| Oct-17 ticket pre-cleanup bodies | [Ticket history](#oct-17-dispatch-preimages) and sibling seven-ticket bodies | Current tickets retain current contracts; previous heading anchors remain |
| Oct-13 nineteen ticket specifications and write ownership | [Wave2 history](#oct-13-wave-2-preimages) and sibling files | Anchor-preserving link entrypoints only |
| Legacy lexical/query/store and trace plan/packets | [Lexical history](#oct-10-rfc-and-lexical-preimages), [store contract](#oct-10-rfc-and-lexical-preimages), [trace plan](#oct-10-rfc-and-lexical-preimages), [trace packets](#oct-10-rfc-and-lexical-preimages) | Anchor-preserving link entrypoints only |

Bodies were preserved from the shared dirty/untracked documents, with relative links relocated to their original targets. This is document maintenance, not a new runtime receipt, source qualification, code change or closure of Native18/4K/producer/operations/release. Prior Native15–17 cost floors and debug/optimized failures remain historical; original4K per-request caps remain the current product condition. Current external S compiler/caller acceptance was not rerun, so its prior accessor failure is not asserted as a fresh failure. Do not update historical TODOs or revive rejected micro-cache/prefix-reuse proposals as new assignments.


## Oct-21 closeout document compaction

Current state/owners/next gates remain only in the seven-row [Oct-22 SSOT](plans/oct-22-finalizing/README.md). Current source-scoped execution results live in the compact [validation summary](plans/oct-22-finalizing/VALIDATION.md). No runtime,benchmark or release was performed for this document change.

| Preserved body | Source path | Recovery |
| --- | --- | --- |
| [Full validation through 2026-10-21](#oct-10-rfc-and-lexical-preimages) | `docs/plans/oct-10-index-closeout/VALIDATION.md` | All existing failure/timeout/repair/pass records and heading anchors preserved; relative links rebased to their original targets |
| [Previous SSOT and dispatch chronology](#oct-17-dispatch-preimages) | `docs/plans/oct-17-index-closeout/tickets/README.md` | Candidate versions,dated status additions and duplicate dispatch tables are historical,not a second current queue |

### Ownership and caller-summary follow-up

Historical child assignments, old active W/M/I roles and the dated dependency join moved to [ownership history](#oct-17-dispatch-preimages). The active ownership page retains only current packet boundaries and handoff/verification contracts. Its old heading aliases remain valid.

Thirty-three caller/source/run observation blocks not already present in the validation history were preserved in [producer observations](#oct-10-rfc-and-lexical-preimages). The active producer summary now distinguishes source-connected support from actual producer/publisher and Runtime/product qualification. The former SDK funded-accessor rewrite instructions moved to [SDK handoff history](#oct-17-dispatch-preimages); the current ticket reuses the actual scoped client/RPC loan.

Old Oct-13 tickets and lexical/trace pages remain retired link entrypoints. Accepted ADR requirements and RFC constraints are unchanged; only execution/history routing links were corrected. No new ticket/status ledger, runtime result or qualification was created.

Active lexical/trace/audit entrypoints keep their old fragment aliases and link directly to their existing full histories. Fixed contracts and Accepted ADR/RFC requirements are unchanged. Long future execution records belong in dated history;the active validation summary records exact source/command/scope and links to that history. Do not append a second status ledger below SSOT's seven rows.

Pre-compaction document SHA256: VALIDATION `25ec65ab6b0210c9c6ca396f7643df92c475f7a447eab8092bb44cfc6682a2e9`; SSOT `11928e23af8c7eca7a6e7728e45aa2bde1a6140fe9ff74c1dd4e131cb52ad92c`. These are document recovery identities,not product/source qualification.


### Oct-21 Native RFC checkpoint retirement

The Native RFC section 23 implementation/progress table and dated sections
23.1–23.90 now live in [checkpoint history](#oct-10-rfc-and-lexical-preimages).
The active RFC retains the original forty R01–R40 requirement/exit-condition rows,
without historical code-state or verification columns, and all previous fragment
IDs. At that pass sections 1–22 were retained; the follow-up relocation below
removes additional dated implementation records without changing their contracts.
The F01–F09 records and nested technical constraints remain in the preserved body;
this move does not change scope, accept a gate or authorize a new implementation.
The source-map page no longer repeats frozen release-run results; VALIDATION
owns those source-specific observations. The active validation summary is updated
in place by its existing writer; prior raw results belong to dated history.

Pre-move RFC SHA256: `b2e14773326c90d7cd73e86c42d05d9d1d3840a572bdd78176a437c4b497b97e`. This identifies the documentation preimage, not a qualified executable source.


### Oct-21 follow-up implementation-history cleanup

The dated section 17.2.3–17.2.4 rechecks and section 22 executable checkpoints
were moved to [implementation history](#oct-10-rfc-and-lexical-preimages).
The active RFC retains their headings and fragment IDs as navigation entries.
The full bodies preserve technical contracts, original test results, failures,
commands and old source observations. Current work/status stays in the existing
seven-row SSOT; the active RFC does not repeat those historical assignments.
The fixed R01–R40 requirement rows and all other RFC sections are unchanged.

Pre-move RFC SHA256: `84bb351abbfdeb230f4867cc6b6fada0dff13d401381b308515df383b4b0eac3`.
This is a document recovery identity, not executable qualification.


<a id="oct-22-finalizing-migration"></a>
## Oct-22 finalizing migration

Current work/status/owners/next conditions live only in [eight epics](plans/oct-22-finalizing/README.md).
[Final DoD](plans/oct-22-finalizing/DOD.md) maps all original R01-R40 exactly once to a primary epic and preserves P2I/UX/AUTO, performance/operations, installed/CI/release and actual IntelliJ acceptance. Prior deferrals are not completion or implicit scope removal.

| Preserved record | Archive | Live destination |
| --- | --- | --- |
| Oct-17 seven tickets, prior SSOT and source/hunk rules | [Original ticket bodies](#oct-22-validation-and-w2-preimages) and siblings | [Epics](plans/oct-22-finalizing/README.md), [single-writer map](plans/oct-22-finalizing/OWNERSHIP.md) |
| Full validation immediately before migration | [Source/run history](#oct-22-validation-and-w2-preimages) | [Compact current validation](plans/oct-22-finalizing/VALIDATION.md) |

At this checkpoint ten former live documents became forwarding pages with
867 fragment aliases. The forwarding pages were later removed as recorded
above. Accepted ADR/RFC constraints and the original forty-requirement
denominator remain unchanged. This migration creates no runtime, benchmark or
release qualification.

<a id="2026-12-11-qidx-cold-hardening-worktrees"></a>
## 2026-12-11 Q cold and hardening worktrees

The two detached checkouts under `/Volumes/Extreme SSD 1/build-cache` were
removed after their changed source bytes, executable modes, and deleted paths
were verified against local archive trees. Both trees have the original Q
base `ade5fadc1a084fbb81eba831861e996081d80867` as their parent.

| Checkout | Local archive ref | Source commit | Changed paths | Previously untracked |
| --- | --- | --- | ---: | ---: |
| `qidx-cold-ss-u39wp4r2/quanta-index` | `refs/archive/worktree-reconcile-20261211/qidx-cold-ss-u39wp4r2/working-source` | `b7f323840d3ca74514cc67004c93a8cfc74d4802` | 744 | 226 |
| `qidx-hardening-current-vzex4hhg/quanta-index` | `refs/archive/worktree-reconcile-20261211/qidx-hardening-current-vzex4hhg/working-source` | `932afd54ce72fdc123528989675804f50318273b` | 745 | 227 |

Both original `proof-inputs.json` files remain in their respective parent
folders. Replaying each archive diff onto the original base in a disposable
Git index reproduced its exact tree and count of changed paths. The retained
proof files also matched their recorded SHA-256 digests. Historical runtime
verification still requires the recorded source and original admission contract.
[Cold source verification history](plans/nov-12-native-cutover/tickets/NC-D-boot.md)

Of the 721 common changed paths, 133 match Q main `996f13922` exactly and 355
match earlier first-parent main history after the original base. The remaining
233 common paths and the 24 differing paths are available in the archive trees
for semantic review. The archived source changes remain in local archive refs.

<a id="2026-12-11-q-prepared-outbox-local-branch"></a>
## 2026-12-11 Q Prepared outbox local branch

The local `codex/dec10-lane16-q-outbox-directory-sync-current` branch had no
checkout. Its remote branch and the local archive ref
`refs/archive/worktree-reconcile-20261211/codex/dec10-lane16-q-outbox-directory-sync-current`
both retain `df5b1259dd95853dc2259097bf095736e3d076b0`. The existing Linux
compile-only request is bound to the preserved candidate SHA.
[Central source intake](/Users/songmin/.codex/artifacts/quanta-dec8-index-closeout/dispatch/results/DEC10-16-q-outbox-directory-sync-supply-v1.json)

<a id="2026-12-11-q-source-seal-worktrees"></a>
## 2026-12-11 Q Source seal worktrees

The clean `dec11-lane16-q-sealed-catalog` and
`dec11-q-installed-seal-runtime` checkouts and local branches were removed.
The Catalog predecessor `5bac85c7c` remains at
`refs/archive/dec11-q-installed-seal-runtime/replaced-catalog-authoring-v1`.
The runtime input `35dbf1ab5` and isolated D01 input `20a583b4a` remain at
`refs/archive/dec11-q-installed-seal-runtime/selected-sqlite-publish-v2` and
`refs/archive/dec11-q-installed-seal-runtime/d01-locked-catalog-ack8-v1`.
The superseded Catalog lineage checkout and local branch were also removed.
The original `3d8470e82` is at
`refs/archive/dec11-q-installed-seal-runtime/replaced-catalog-lineage-v2`.
Central intake now uses the archived role guard `5d4496b2c`.
The duplicate W1 NFC authoring checkout and local branch were removed after
its tree matched the adopted `3f086f11e` exactly. The central W1 checkout
continues to serve the regression and measurement run.
[Source seal and D01 status](plans/dec-8-index-closeout/REMAINING.md#prepared-publication)

<a id="closed-native-search-tickets-20261211"></a>

## 2026-12-11 completed Native search tickets

Use `git show fbbd64c30f2d980272f35e79df69e720d1e7940a:<path>` to recover the exact pre-deletion Markdown.

| Path | Accepted scope and follow-up |
| --- | --- |
| `docs/plans/nov-24-native-enhancement/closed/Q01-sdk-codesearch.md` | [Q01 CodeSearch](plans/dec-8-index-closeout/EVIDENCE.md#j03-code-search-closeout) |
| `docs/plans/nov-24-native-enhancement/closed/Q03-regex-budget.md` | [Q03 후보 예산](plans/dec-8-index-closeout/EVIDENCE.md#j04-regex-budget-closeout) |
| `docs/plans/nov-24-native-enhancement/tickets/I03-overlay-identity.md` | [I03 오버레이](plans/dec-8-index-closeout/EVIDENCE.md#i03-overlay-closeout) |


<a id="native-dec12-consolidated-tickets"></a>

## 2026-12-12 Native implementation ticket consolidation

The five duplicate implementation tickets below were removed from the active plan.
Read each original at `7bdf4756eed3d5653bdbedba64f41765fde2b80e` using `git show <commit>:<path>`.
Pending acceptance stays with its existing owner.

| Original path | Open acceptance owner |
| --- | --- |
| `docs/plans/nov-24-native-enhancement/tickets/Q02-query-scope.md` | [06·17 protected and paired search](plans/dec-8-index-closeout/REMAINING.md#protected-search) |
| `docs/plans/nov-24-native-enhancement/tickets/D01-durable-recovery.md` | [01·13 installed FD8 and recovery](plans/dec-8-index-closeout/REMAINING.md#independent-ack8) |
| `docs/plans/nov-24-native-enhancement/tickets/D02-pin-scrub-rebuild.md` | [15 independent FULL, scrub and reclamation](plans/dec-8-index-closeout/REMAINING.md#independent-full) |
| `docs/plans/nov-24-native-enhancement/tickets/P01-ranked-pagination.md` | [09.4 ranked page cost](plans/nov-20-native-cutover-closeout/tickets/09-native-search-gaps.md#094--고정-뷰-페이지-순회의-반복-비용) |
| `docs/plans/nov-24-native-enhancement/tickets/V01-maintained-regressions.md` | [04.4 maintained bodies](plans/nov-20-native-cutover-closeout/tickets/04-maintained-test-migration.md) · [06 retirement](plans/nov-20-native-cutover-closeout/tickets/06-tantivy-retirement.md) |
