# Retrieval benchmark usage

Run from the repository root with frozen external inputs and fresh output roots.
[Code-search runbook](../CODE_SEARCH_RUNBOOK.md) owns live matrix commands;
[pair schema](pair-spec.schema.json), [suite schema](suite.schema.json) and
[runner schema](runner.schema.json) own input fields.

Permanent scoring, custody and qualification rules live in
[SEP-26-003](../../../docs/adr/SEP-26-003-retrieval-evidence-custody-and-qualification.md),
[review/unit contracts](../../../docs/adr/OCT-05-001-review-admission-and-result-identity.md#review-completion-and-diagnostic-units)
and [response verification](../../../docs/adr/OCT-05-004-cost-capacity-and-qualification-boundaries.md#completed-response-verification).
Open work is in the [single residual ledger](../../../docs/plans/oct-22-finalizing/README.md).
This guide declares no
current capture, quality, speed or default-policy result.

## Native timing and resource observer selection

<a id="layered-v2-single-file-delta"></a>
### Native DELTA

From a clean, frozen checkout, the existing Native scale capture can run the
synthetic FULL, single-file replacement, frontier-only no-op, delete, prior
view query and daemon reopen with the Layered V2 Text layout. The production
writer needs a provisioned Linux XFS project and live quota verifier. Export
`QIDX_NATIVE_XFS_TEST_PARENT`, `QIDX_NATIVE_XFS_VERIFIER_SOCKET`,
`QIDX_NATIVE_XFS_PROJECT_ID`, `QIDX_NATIVE_XFS_HARD_BYTES` and
`QIDX_NATIVE_XFS_HARD_INODES` from that provisioning before capture. Input
and socket path checks run before the managed build. The daemon runs its
writer preflight for each fresh StateRoot.

```sh
python3 -m tools.benchmark.retrieval.causal_cost_capture \
  --backend index-native --managed-build \
  --cwd "$QIDX_BENCH_CHECKOUT" --source-revision "$QIDX_BENCH_HEAD" \
  --native-text-layout segmented-layered-v2 --native-trace-mode off \
  --native-delta-files 1 \
  --tier small --seed 42 --max-seconds 600 --out-root "$QIDX_BENCH_OUT"
```

Choose a new output path under an existing parent outside the checkout and
the XFS project. Use the same tier, seed and
limits for both layouts. `--native-delta-files 100` and
`--native-delta-files 1000` select a bounded prefix of the corpus. Select a
tier with enough files and supply explicit Work limits for Large and XL.
`--native-delta-rename` changes one path with identical body bytes and stable
owner identity. The subsequent no-op, delete and reopen verify the expected
changed-file roster. The fixed mixed-load, quality and repeated same-owner
churn profiles keep the standard single-file replacement.

The summary separates staged sources, predecessor read and mutation
preparation, submit to observed Published, and first validated query. The
combined lifecycle ACK phase retains its wider scope. Small Off without
churn compares the edited view and the reopened post-delete view with
independent FULL builds in fresh roots under the same XFS project. It checks
complete result rosters, source references, rank order and BM25 score bits.
The v6 receipt binds the two measured Source publication ACK views to the exact
views read after measurement. Each ranked stream binds paths, score bits and
digests of owner and Source references. Each independent FULL
records `build_ms` from opening input through observed publication, `query_ms`
for the comparison queries, and `wall_ms` for the oracle lifecycle through
daemon drain. `oracle_reads_ms` records the extra reads of the DELTA and
reopened views in a verification-only process started after the measured
daemons have drained. Fresh managed Small Off captures without churn require
both v6 comparisons and the split DELTA timings.
The execution record binds the capture and product validator module sources by
SHA-256 in `native_validation_source_sha256`, alongside the separate Rust
source and binary identities. The module files must retain the captured bytes
through product validation.
The separate process keeps those oracle reads out of the measured lifecycle
and resource sampling windows.

For the live-layer compaction boundary, use the existing
`segmented_layered::layered_text_sixteen_live_layers_compact_without_losing_owners`
product case. It changes distinct owners and requires the automatic
compaction trace. Same-owner churn measures repeated edit cost. V5 logical
work, process I/O and allocated-block samples have different measurement
scopes. Device-level physical I/O requires its own monitored Linux run.

`causal_cost_capture --native-resource-sampling periodic` retains the existing
Native observer: child RSS/process I/O every 100ms and allocated fixture-disk
census every 500ms. It is the default and is required for `--native-mixed-load`.
`--disk-observation boundary-only` controls the phase boundary census;it does not
turn off that separate Native observer.

For an explicit observer-isolation or trace-overhead diagnostic,use
`--native-resource-sampling off` with either Native trace mode. This uses the
existing disabled Native observer and expects `native_resource_observation:null`.
The original daemon work/time/physical limits and failure diagnostics stay active.
It supplies no Native RSS/disk sampled maximum,continuous peak or operating
qualification. Mixed/off and conflicting inherited sampling flags are refused.
Keep resource-observed runs separate and retain the fixed periodic resource
acceptance gates;an unsampled functional result does not waive them.

## Worker RCA without repeated trace decoding

For an already captured Native run or its control directory, start with:

```sh
python3 -m tools.benchmark.retrieval.causal_cost_diagnostic native-triage \
  --run-dir /absolute/saved-run --json
```

This reads saved product/refusal/staging evidence. Add `--trace` for trace
replay; it does not launch a product run. For repeated worker-level queries,
build the index below once.

Build a worker index once from a complete, lossless schema-v4 or schema-v5 daemon capture.
Use an external output path. The optional stderr input joins bounded refusal
records by the exact capture/span reference; no timestamp matching is used.

```sh
python3 -m tools.benchmark.retrieval.causal_cost_diagnostic build \
  --input /absolute/ann-initial.qtrace --stderr /absolute/product.stderr \
  --max-capture-bytes 1073741824 --out /absolute/worker-index.json

python3 -m tools.benchmark.retrieval.causal_cost_diagnostic query \
  --index /absolute/worker-index.json --worker-span-id 123

python3 -m tools.benchmark.retrieval.causal_cost_diagnostic query \
  --index /absolute/worker-index.json --stage sqlite_work --lane 11 \
  --refusals-only

python3 -m tools.benchmark.retrieval.causal_cost_diagnostic query \
  --index /absolute/worker-index.json --stage sqlite_work --lane 25
```

Queries read the index without reopening the qtrace. Groups retain the nearest
daemon worker phase, inclusive interval unions and direct counters. Nested groups
can overlap; their durations are not additive CPU. SQLite lane22 bytes are
requested bytes, not device writes. Each worker also retains a `backfill`
projection over the complete worker, even when the query filters its displayed
groups. Lane25 measures the observed VFS window starting at `CKPT_START`;
the lane22 write counts in that projection require actual lane25 ancestry.
`window_outcomes` distinguishes an `ok` matched `CKPT_DONE` from an `aborted`
span closed at scope end without `CKPT_DONE`. Neither duration asserts
checkpoint completion. No lane25 span means no marker was observed in this
capture, not proof of zero checkpoints. The window excludes preceding WAL sync
and following main truncate/sync. `commit_overlap_ns` is the intersection
of lane3 COMMIT and lane25 interval unions; `commit_minus_backfill_ns` subtracts
that overlap once. These times are not additive, and overlap does not identify
whether a checkpoint was automatic or explicitly requested. Explicit funded
PRAGMA TRUNCATE calls use lane26 and remain a separate group. The index cache
format is version 2; rebuild version-1 indexes from the original qtrace.
Zero sampled refusals are explicitly N/A.
The index is `UNBOUND_DIAGNOSTIC_ONLY`: capture integrity is not source/binary
qualification, worker terminal is not public completion, and these queries do
not establish tracing overhead or an Off/Record performance comparison.

For Catalog contention in initial indexing, maintenance runs outside owned
worker subtrees. Project it with the same canonical reader:

```sh
python3 -m tools.benchmark.retrieval.causal_cost_diagnostic closed-maintenance \
  --input /absolute/daemon.qtrace --out /absolute/maintenance-scopes.json
```

The report keeps only observed closed maintenance subtrees, Catalog wait/hold
groups and reached explicit checkpoint spans (`sqlite_work`, lane26), including
their outcomes. A partial capture remains partial; missing checkpoint spans do
not prove no WAL check occurred. Maintenance root, Catalog hold and nested
checkpoint durations overlap and cannot be added or attributed as causal savings.
Existing output is refused. This is offline analysis, not another product run.

## Offline macOS stack symbol lookup

`native_stack_symbols.py` can look up `???` addresses from an existing macOS
`sample` text capture against a separately built symbol-bearing companion. The
original executable SHA-256, sample module/load address/UUID, and every
`__TEXT` section's address, size, flags, file offset, and bytes must match the
companion. A changed Mach-O header or UUID alone is allowed. Only thin arm64
executables with an executable `__TEXT,__text` are supported. This verifies
code-address layout, not the companion symbol names or their build provenance.
Inputs are read as bounded regular files; the companion is passed to `atos`,
never executed.

```sh
python3 -m tools.benchmark.retrieval.native_stack_symbols \
  --original /absolute/original/quanta-index-searchd \
  --expected-sha256 ORIGINAL_BINARY_SHA256 \
  --companion /absolute/symbols/quanta-index-searchd \
  --sample /absolute/existing-sample.txt \
  --module quanta-index-searchd \
  --out /absolute/external/stack-symbols.json
```

Build a candidate with symbols retained, then check its actual names with
`nm` before using it. Retaining symbols does not guarantee that internal
functions are present. Only an independently trusted build receipt can establish
symbol-name provenance; this tool reports `atos_candidate` and
`symbol_name_provenance: UNVERIFIED`. A layout mismatch refuses retrospective
lookup; a new capture of the candidate is a different run. Unresolved `atos`
addresses remain unresolved. Reported frame-line counts are neither CPU percentages nor
representative request timing; this diagnostic cannot qualify an Off/Record
comparison or the original 4K performance gate.

<a id="native-quanta-capture-and-recorded-evaluation"></a>
## Generation SDK capture and recorded evaluation

The `run` command below uses the generation SDK and starts Legacy `serve`
through [the SDK harness](../../../benchmarks/retrieval/src/sdk.rs).
Explicit Native selected-view capture uses the separate file profile below.

Use a clean corpus checkout pinned at the suite's `repository_commit`. Keep
suite, query pack, manifest, state and output outside it. Existing output,
nonempty state, dirty/wrong-HEAD source and changed input are refused. `freeze`
blinds an authored suite; it does not generate labels.

```sh
python3 -m tools.benchmark.retrieval freeze \
  --repo /absolute/clean/repository --suite /absolute/suite.json \
  --output /absolute/query-pack.json

# freeze prints the canonical query_pack_sha256 for the runner record.

# Build searchd and the benchmark CLI through scripts/cargow, then run the
# benchmark CLI against the blind pack. The manifest is JSON with exactly
# repository_commit and files [{path, file_sha256}] for the admitted universe.
# The state root and output must be outside the clean source checkout.
./scripts/cargow --lane bench-lane build -p quanta-index-searchd-runtime \
  --bin quanta-index-searchd --locked
./scripts/cargow --lane bench-lane run -p quanta-index-retrieval-bench \
  --bin quanta-index-retrieval-bench --locked -- run \
  --repo /absolute/clean/repository --manifest /absolute/manifest.json \
  --query-pack /absolute/query-pack.json --strategy brace_heuristic \
  --routes lexical,semantic,hybrid --top-k 20 \
  --repo-id benchmark-repo --revision-id pinned-revision --generation 1 \
  --state-root /absolute/fresh-state-root \
  --searchd-bin /absolute/quanta-index-searchd \
  --searchd-expected-sha256 <lowercase-sha256-of-searchd> \
  --runner-name quanta-sdk --runner-revision pinned-revision --run-id run-1 \
  --blinding attested --isolation-method query-pack-only \
  --access-block-log runner-was-not-given-gold \
  --out /absolute/recorded-run.json

python3 -m tools.benchmark.retrieval evaluate \
  --repo /absolute/clean/repository --suite /absolute/suite.json \
  --runner /absolute/recorded-run.json \
  --baseline-route lexical --candidate-route hybrid \
  --output /absolute/report.json
```

| Option | Selection / limit |
| --- | --- |
| `--embedder hash-dev` | Development diagnostic only. |
| `--embedder potion-code` | Pinned local V1 assets, effective 512-token encoder. |
| `--embedder potion-code-full-v2` | Fresh vector generation; uncapped tokenizer with 16 KiB/text, 4 MiB/1,024-text batch admission. Exploratory, no quality/speed/same-model claim. |
| `symbol_total_timeout_ms` in spec | Forwards `--symbol-total-timeout-ms`; default 120,000 ms for complete preflight/source validation. Replay binds overrides; per-file and producer refusals remain. |
| `symbol_coverage_policy` | Default `require-complete`; explicit `allow-incomplete` is diagnostic text coverage. Parse/time/resource failures refuse under either policy. Inspect `symbol-preflight.json`; native `preflight` starts no daemon. |
| `symbol_candidate_manifest` + `symbol_candidate_manifest_sha256` | Required for Go, JavaScript, TypeScript or TSX in the admitted corpus. The absolute manifest path and pinned SHA-256 bind Rust symbol preflight and the independent Python oracle to the same installed helper artifacts. Standalone capture is exploratory. A qualified pair also records a census of every affected admitted file and verifies the census during verdict replay. |

Symbol phrase/regex/raw-string refuses with `LEX_PLANNER_UNSUPPORTED_FILTER_COMBO`.
A literal policy does not turn it into symbol keyword search.

## Explicit Native file profile

`quanta-index-retrieval-bench native-file-profile` consumes an existing Native
endpoint and retained selected view. Its `--native-socket`, `--view-json`,
`--open-key`, `--text-instance` and `--semantic-instance` bind the actual
admitted producer/configuration identities. `--lane-top-k` and `--file-top-k`
control the declared candidate windows. See the
[command](../../../benchmarks/retrieval/src/native_file_profile.rs) and
[recorded evaluator](native_file_evidence.py).

For blind review, freeze the task roster in an unlabelled suite and run the same
Native profile with its frozen query pack. The controlled `native-file-capture`
profile verifies and archives the raw execution before qrels are available.
Bind the decision policy to the cohort manifest. Replay checks the archived
policy against that manifest. Capture and replay pin the active family's
inputs and recheck its frozen Git revision and clean worktree before accepting
a result. The capture output and RunStore-managed paths must be disjoint
from the Git checkouts, release trees, and input files of every declared family.
Put new captures and Native evaluation or decision reports in a separate
directory such as `exports/`. The evaluation and decision commands recheck
the replayed Git sources before issuing their results.

Use `--require-signed-install` with `benchctl run native-file-capture`,
`validate`, `summarize`, `replay <run-id>`, and the Native decision CLI
when verifying a signed Linux installation. This mode requires a v2 capture
plan with the installed approval. Replay checks the original published run,
and a signed decision requires the matching controlled runs for every family
on the same installed generation, release manifest, and Q executable.
After the capture completes, issue the reviewer forms in a fresh directory.

```sh
uv run --frozen --offline python -m tools.benchmark.retrieval.holdout_review prepare-native \
  --repo "$checkout" --suite "$unlabelled_suite" --query-pack "$pack" \
  --capture "$native_capture" --contexts "$review_contexts" \
  --control-pools "$control_pools" --seed "$review_seed" --output "$external_output"
```

For a composite source, also pass `--source-universe`, `--source-binding`,
`--base-release`, `--target-releases` and `--family-id`. `--target-releases`
accepts one target release directory containing `release.json`, or a parent
whose release subdirectories each contain their own `release.json`.

The review contexts supply task rubrics. The control pools supply source
alternatives and seeded random controls. Reviewers see source files with empty
grades in shuffled order. Version 2 forms carry an opaque `review_inputs_sha256`
that binds the query pack, rubrics, pool membership, seed and Native capture.
Keep the original `owner/custody.json` with the completed forms. To validate or
finalize Native reviews, replay the original raw capture with
`capture_native_review_pools` and pass its capture custody as `native_capture`.
Finalized labels inherit the same input digest. Version 1 forms require reissue.
Pass `--native-reviewed-labels` to the Native decision CLI with a JSON object
mapping every family ID to its finalized labels receipt path. The decision
replays the original capture and applies those labels after verifying the query
pack and exact capture bytes. The original cohort manifest and SDK runner files
stay fixed during scoring.

For independently seeded state roots, use `schema_version: 2` in the Native
cohort manifest. Each family pins `daemon_config` and `daemon_config_sha256`.
Families served by `serve-native` also pin `selection_path` and
`selection_sha256`. Use `serve-native-candidate` for an unselected v2 cohort.
Use one serving mode throughout the cohort. Each family has its own state root
and socket, with the same daemon configuration for every other setting. Pass
the family's config and selection to its capture plan. The decision CLI reads
them from the manifest, so omit its `--daemon-config` flag for v2 manifests.

File pool hashes and replayable ranks do not establish the actual indexed
universe, runtime qualification or a default-product decision. Those acceptance
gaps remain with the [Native owner](../../../docs/plans/nov-12-native-cutover/README.md).

<a id="native-scale-capacity-profile"></a>
## Generation scale and Native indexing fixtures

Run `just rust-verify-quality-scale` from the current checkout for Native scale
verification. The `scale-supported-v1` examples below reproduce the Legacy
generation-serving baseline from a compatible archived checkout.

`scale_matrix` keeps the fixed small/medium/large/xlarge shapes (16/256/4,096/32,768
files). Its default `scale-supported-v1` profile uses a 600-second client timeout,
two retained generations, 1 GiB per repo/revision pair, 2 GiB total history,
100,000 ingest records, 128 MiB source/text, 256 MiB vectors, a 512 MiB staged
body limit and an explicit 4 GiB process memory ceiling.
Coverage keeps its 64 MiB aggregate encoded-page and 256 MiB decode-admission
limits. Both indexes share key and row allocations; writer admission, cold/reuse
decoding and opened-handle charges use the snapshot owner's structural bound.
These are conservative policy charges, not measured allocator use or RSS.
These inputs appear in the artifact and config digest; explicit timeout/history
overrides remain separate diagnostic inputs. The archived ordinary harness unit
fixture kept a 16 MiB retention limit. A profile or limit change never requalifies an
older result.

```sh
# Run from the clean archived Legacy checkout, with fresh external roots.
./scripts/cargow --lane bench-scale-lane build --release \
  -p quanta-index-searchd-harness --bin scale_matrix --features legacy-bench --locked
/absolute/matching/scale_matrix --backend legacy --tier large --out-dir /absolute/new-large-root
/absolute/matching/scale_matrix --backend legacy --tier xlarge --out-dir /absolute/new-xlarge-root
```

For causal comparisons, `causal_cost_capture.py --backend legacy --managed-build`
accepts that checkout through `--cwd` and pins its commit with `--source-revision`.
The runner retains the compiler output and executable digest from that build.
The current `scale_matrix` binary requires a Native daemon in every Cargo feature
configuration. Managed Legacy capture requires a separate archived checkout.

SDK and harness publications above 64 MiB use 1 MiB IPC parts followed by one
commit. Parts are stored under the private state-root `source-publication-uploads`
directory. Admission permits at most eight staged bodies and 1 GiB of staged
bytes. The default daemon body limit is 128 MiB; the scale profile explicitly
sets it to the absolute 512 MiB transport maximum. Completed uploads are removed, explicit
discard is idempotent, and later stage admissions reclaim bodies untouched for
24 hours. A producer
retry sends the same parts and original publication: matching durable prefixes
are accepted, changed bytes and gaps are refused. Uploading reserves no source
event and changes no generation. Commit verifies the complete length/hash,
CBOR allocation bounds and original binding, then uses the existing publication
journal and paired activation contract.

The ordinary 128 MiB IPC decoded-request limit remains in force. Commit reads
the bounded complete batch DTO from disk; this transport does not provide a
constant-memory decoder for arbitrarily large individual publications.
Searchd's ordinary ingest text default remains 64 MiB. A standalone daemon
using this scale capacity must set `QUANTA_INDEX_INGEST_MAX_RECORDS=100000`,
`QUANTA_INDEX_INGEST_MAX_TEXT_BYTES=134217728`,
`QUANTA_INDEX_INGEST_MAX_VECTOR_BYTES=268435456`,
`QUANTA_INDEX_SOURCE_PUBLICATION_MAX_BYTES=536870912` and
`QUANTA_INDEX_PROCESS_MEMORY_CEILING_BYTES=4294967296`,
configure the matching history bounds and use an explicit client timeout.
The process memory ceiling validates the declared resident policies; it is not
an OS RSS limit. The hash embedder and same-process scale rail are diagnostic; they do not prove
model quality, quiet-host latency, multi-owner concurrency or OS-process crash
recovery.

The separate `index-native` causal-cost fixture in `scale/native_index.rs`
selects a 600-second client I/O deadline and an independent 120-second Native
server dispatch deadline. It explicitly enables maintenance at a 20ms interval,
one step per round, a 2-second round budget and a 512KiB physical maintenance
reserve. These are fixture inputs, not Native operator defaults or a required
20ms policy. Original4K vector-row, Large file-tier and mixed-load results retain
their separate input contracts. Kernel occurrence-input counts and object
reserve/confirm entry counts do not measure unique file births or device writes.
See the [counter and maintenance interpretation contract](../../../docs/plans/oct-22-finalizing/E07-performance-operations.md#비용-계수와-maintenance-설정-해석).

## Select the query policy and result unit

Each row is a separate intent/profile; use separate suites/output roots. The
independent planner binds the effective request and current versioned profile.
Files, declarations and chunks have separate gold and denominators.

| `query_input_policy` | Input / request | Native unit and ordering |
| --- | --- | --- |
| `native` | Admitted Native DSL; unit-changing `select:`/`type:path`/`type:repo` refused | Published chunks; quoted `"select:file"` remains content text |
| `exact_symbol_name` | Bare ASCII names; `--routes symbol`; `symbol.local_name.exact(name) case:yes` | New records: published symbol ID/indexed declaration span, `rank_unit: symbol`, `symbol-unit-v1` |
| `literal_file` | Quoted/escaped content phrase under `select:file` | Distinct files, `path_order_constant_score`; observed prefix, not relevance order |
| `keyword_file` | One bare ASCII identifier, <=256 bytes, not AND/OR/NOT; `select:file case:yes` | Scored content/path files, `score_desc_path_tiebreak` |
| `substring_file` | 3–256 byte fragment, no single quote/control; case-sensitive raw content substring | Distinct files, `path_order_constant_score`; capped prefix is alphabetical |
| `code_search_file` | 1–32 bare ASCII identifier atoms, <=256 bytes each, public `.code_search(raw)`; other ASCII controls refused | Folded content/path scored files; binds `syntax: code_search`, not Native |
| `natural_language_file` | Pinned `natural_language` token-OR under Native `select:file` | Scored files with representative published chunk witness; reviewed `semantic_intent`/`natural_language_file_search`, diagnostic |
| `code_search_typo_file` | One ASCII identifier, 3–64 bytes; public `typo:<identifier>` | Content-identifier folded OSA1 scored files; separate from default bare search |
| `code_search_components_file` | 2–32 canonical lowercase ASCII components; `components:"word word"` | Adjacent components in one indexed local symbol name; scored files; incomplete coverage refusal remains an execution failure |

Use the current profile's exact identity; do not rewrite historical record units,
ordering, scores or projection. `code_search_exact_content_file` also remains a
separate diagnostic profile. New scored file records retain finite SDK scores;
Semble `lexical-file` retains BM25 native first-file order/ties and collection
counts, while `lexical-only` returns ten chunks. These profiles cannot share a
score or latency denominator. Historical symbol records without explicit unit
are ineligible for declaration-rank metrics.

Reissue reviewed natural-language tasks with a new suite identity:

```sh
python -m tools.benchmark.retrieval.holdout_review \
  --repo /absolute/frozen-checkout --suite /absolute/original-suite.json \
  --suite-id new-nl-file-diagnostic --output /absolute/new-external-root
```

The reissue validates the entire original suite; selected query/label/review
identities stay fixed and the changed request gets new source/input lineage.
AI provenance stays AI, and old split/review receipts keep their old commitment.
After capture, evaluate one source-bound route:

```sh
uv run --frozen --extra dev python tools/benchmark/retrieval/evaluator.py evaluate-diagnostic \
  --repo /absolute/corpus --suite /absolute/suite.json \
  --runner /absolute/record.json --output /absolute/diagnostic.json
```

Read eligible/excluded tasks, execution coverage, conditional and operational
means separately. This report is `diagnostic_unqualified`, outside the paired
quality gate. `complete_ranked_pool_v1` requires explicit grade 0–3 for every
ranked top-10 unit; missing judgments exclude, rather than imply irrelevant.
Set `answerability_min_grade: 2` in both context and task for sufficient-answer
rubrics. Thresholds, missing-pool behavior and reviewed receipt shapes are
[ADR-owned](../../../docs/adr/OCT-05-001-review-admission-and-result-identity.md#review-completion-and-diagnostic-units).

## Review preparation and repository scheduling

Use existing [review owner](holdout_review.py) functions; none creates actual
review execution or human provenance:

| Function | Required input / result |
| --- | --- |
| `capture_review_pool(checkout, suite_path, record_path, pool_id=...)` | Validated single-route file capture; preserves abstentions, paths/hashes and source/pack binding; no chunk collapse |
| `prepare` / `write` | Frozen diverse pools and context; both outputs remain unjudged |
| `finalize_file_review_labels` | Two completed forms, slot-1 adjudication with third identity, `natural_language_file_search`; validates full frozen labels/threshold and emits file witnesses, not declaration/context spans |
| `replay_native_review_labels` | Rebuilds the same lexical, Hybrid and ANN pools from the pinned Native capture, validates the original forms and recomputes the adjudicated file labels |
| `bind_supplemental_review_tasks(checkout, suite_bytes, tasks)` | Bind before actual request/schema preflight; refuses judged/duplicate pairs, source/threshold drift and supplied decisions; subset cannot issue overall answerability |

For a Native quality decision with `--require-signed-install`, pass
`--native-reviewed-labels` as a JSON map from family IDs to review source
manifests. Each manifest uses `schema_version: "native-file-review-source/v1"`,
the integer `seed` used to issue the forms, and an `inputs` object with these
keys.

- `contexts` and `control_pools` contain the inputs to `prepare-native`.
- `review_1` and `review_2` contain the two completed forms.
- `adjudication` contains the third reviewer's completed slot-1 form.
- `task_contracts` maps task IDs to their file-evaluation contracts.

Every input is an object with a `path` and a hexadecimal `sha256` of its original
JSON bytes. Relative paths resolve from the family manifest. The signed decision records the
family manifest hashes and scores the labels it recomputes from those inputs.
For 07.6 acceptance, retain the independent reviewer custody evidence alongside
the result.

Changed labels require a new suite validated by `evaluator.validate_suite`,
new blind commitment and capture. Never rebind an old record to new qrels.
Adjudicator overrides retain ambiguity. Keep actual request/result custody with
the owner; no one-off finalizer may silently drop the answerability threshold.
`execution_batch.iter_repository_admissions` drains ready/failed cells with
upstream liveness, poll/deadline and known failures. Consumers validate bindings;
aggregate failures remain visible and an unresolved earlier repo cannot stall
later ready ones.

## Source oracles and identifier robustness

Set `query_intent: bare_symbol`, `judgment_policy: source_oracle_complete_v1`
and exactly the matching judgment kind. `label_review` and qualified annotation
receipts cannot turn these mechanical labels into reviewed relevance.

| Oracle | Independent source scope |
| --- | --- |
| `go_exact_local_name_v3` (`symbol`/`distinct_file`) | Exact case-sensitive Go functions/methods/types/aliases/direct named-interface methods; indexed declaration spans, not local-name token spans; anonymous-interface methods excluded |
| `ascii_identifier_word_v1` (`distinct_file`) | ASCII identifier words anywhere in frozen bytes, including tests/comments |
| `<language>_exact_local_name_v1`, `<language>_declaration_name_{prefix,infix,components,osa1}_v1` | Rust/Python/TypeScript/JavaScript declaration census; named items/functions/classes/methods/interfaces/aliases/enums, no variables/fields/namespaces/anonymous expressions |
| Go prefix/infix | `go_declaration_name_{prefix,infix}_v1`, case-sensitive, >=3 characters |
| Go typo | `go_declaration_name_osa1_casefold_v1`, ASCII folded OSA distance 1, folded exact-name collisions excluded; historical `osa1_v1` stays case-sensitive |
| Go components | `go_declaration_name_components_v1`, contiguous lowercase `camel-snake-v1` run; non-ASCII names have no components |

Build one suite per lane; exposed baseline names produce exposed diagnostics:

```sh
python3 tools/benchmark/retrieval/identifier_robustness_suite.py \
  --repo /absolute/clean/repository --baseline-suite /absolute/baseline.json \
  --output-root /absolute/fresh-output --seed 20260930
```

`--language` requires exact independent per-file name/start-byte census parity
(CPython `ast`, pinned `syn`, TypeScript compiler or `go/ast`). Refusal/disagreement
means unsupported, never empty gold. TypeScript/TSX use the producer's vendored
grammar; Darwin/Linux requires `cc` and source/platform-keyed external cache
(`QUANTA_CENSUS_PARSER_CACHE`). Bind actual C/header/factory bytes plus exact
`pyproject.toml`/`uv.lock` parser/tokenizer pins. Changed loaded grammar or source
requires a fresh producer/capsule; immutable old identities are not rewritten.

```sh
uv run --frozen --extra dev python -m tools.benchmark.retrieval.declaration_census_audit \
  --release /absolute/release --repository NAME --language rust \
  --output /absolute/new-external-root/census-audit.json
```

`holdout_sampling.py` freezes label-free quotas/inclusion probabilities/underfill,
schema-v2 single-split recipes and a corpus-wide manifest. `corpus_binding.capture_gold`
validates development/holdout releases, assignments and exact/near copies before
labels. NL lanes stay underfilled until reviewed qrels exist.

| Negative lane | What absence proves |
| --- | --- |
| `no-answer` | Declaration absence only |
| `no-answer-content-v2` | `ascii_content_absent_casefold_v1`, all frozen content under UTF-8 replacement/casefold; default search additionally needs path absence |
| `typo-content-absence` | Casefold bytes absent from all content **and paths**; default hard negative, separate from declaration recovery |
| `typo-osa1-absence` | `ascii_identifier_osa1_absent_casefold_v1`, no exact/one-edit ASCII content identifier for explicit `typo:`; no path-absence claim |

```sh
uv run --frozen --extra dev python -m tools.benchmark.retrieval.identifier_osa1_absence_suite \
  --repo /absolute/corpus --source-suite /absolute/no-answer-content-suite.json \
  --output-root /absolute/new-external-root
```

The derived OSA1-absence suite has lexical only and binds suite/pack/census/
manifest. Older declaration-only NOC oracles retain their original diagnostic
scope. Reports expose `evaluation_intent`, `negative_reference_scope` and neutral
`no_answer.nonempty_results`; a file-hit label is not whole-file relevance or
declaration localization. `literal_relation` and `surviving_components` describe
frozen name/query bytes under the oracle tokenizer, not the engine's cause.
Join a validated Quanta/Semble file report without rescoring:

```sh
uv run --frozen --extra dev python -m tools.benchmark.retrieval.identifier_robustness_report \
  --repo /absolute/corpus --suite /absolute/suite.json \
  --record /absolute/record.json --diagnostic /absolute/diagnostic.json \
  --census /absolute/census.json \
  --generation-manifest /absolute/manifest.json --lane prefix \
  --output /absolute/new-external-root/report.json
```

The exact generation manifest binds census/lane bytes. Report unique/ambiguous
Hit@10, unsupported forms, status, no-answer and admission populations separately.
With paired clean inputs, `paired_clean_typo.inputs` identifies each selected
route and capture, its request profile, and the canonical suite, runner record,
and diagnostic commitments used for scoring.
Sourcegraph/cs/OpenGrok use another capture contract. Create single-route suites:

```sh
uv run --frozen --extra dev python -m tools.benchmark.retrieval.source_oracle_suite \
  --repo /absolute/clean/corpus \
  --baseline-suite /absolute/frozen-suite.json \
  --output-root /absolute/new-oracle-output
```

The generator emits identifier-word/file, Go declaration/file and Go symbol
suites/packs; it recomputes answerability and representative first-match lines.
Admission caps: 4,096 files, 2,000 queries, 512 MiB source bytes, checked before
oversized materialization; these are not RSS bounds. Tool snapshots/output
manifest bind new inputs; old runner commitments cannot score a changed pack.

## External annotation and snippet inputs

Download the exact [CodeSearchNet CSV revision](https://github.com/github/CodeSearchNet/blob/106e827405c968597da938f6b373d30183918869/resources/annotationStore.csv)
outside the checkout:

```sh
uv run --frozen --extra dev python -m tools.benchmark.retrieval.codesearchnet_qrels \
  --csv /absolute/external/annotationStore.csv \
  --output /absolute/existing-external-directory/new-review-seed.json
```

The intake checks the pinned digest and preserves repeated/fractional grades,
notes and unknowns. It refuses normalization collisions, mutable URLs and
existing/checkout-local outputs. It is a review seed, not an executable suite.
Source/licensing/scoring admission remains [B09 work](../../../docs/adr/OCT-05-001-review-admission-and-result-identity.md#corpus-gold-and-holdout-acceptance).
Materialize without dropping unavailable-source tasks or inventing snippets:

```sh
uv run --frozen --extra dev python -m tools.benchmark.retrieval.codesearchnet_materialize \
  --csv /absolute/pinned/annotationStore.csv \
  --output-root /absolute/new-materialization-root
```

`clarc_adapter.py` admits pinned CLARC original/neutral pairs;
`external_snippet_benchmark.prepare_external_lanes()` writes separate synthetic
corpora/schema-3 packs by variant/language. Scorer gold stays in its bound
sidecar; distinct paths/modes alone do not prove enforced isolation. Use actual
manifest populations, submissions, source-blocked and profile-refused counts;
old diagnostic totals are archived.

Keep Python driver source, runner build source and daemon build source separate
with both executable hashes. `--nl-max-tokens` is NL-only, 1–64 (default 32);
nondefault budgets remain exploratory and digest-bound. An admitted source over
1 MiB needs explicit recorded `--max-file-bytes`, not source exclusion.
Use `natural_language_file`/Semble `lexical-file` for lexical diagnostics only.
Synthetic snippet files are not full upstream files. Full native record replay
precedes scoring. CLARC positive targets support Hit/MRR, not fabricated exhaustive
NDCG/precision; CSN retains fractional/pool-estimated versus official judged-only
metrics. Zero-positive pools do not prove no answer. Execution/source/conditional
quality denominators, licensing and missing upstream universe remain separate.

## Recorded external rescoring and query-pool guard

Use original immutable suite/pack/capture/raw rows; do not rewrite native rank:

```sh
uv run --frozen --extra dev python -m tools.benchmark.retrieval.lexical_external_oracle \
  --repo /absolute/clean/corpus \
  --suite /absolute/original-suite.json \
  --query-pack /absolute/original-blind-pack.json \
  --capture-manifest /absolute/native-external/capture.json \
  --sourcegraph-rows /absolute/native-external/sourcegraph_rows.jsonl \
  --opengrok-rows /absolute/native-external/opengrok_rows.jsonl \
  --cs-rows /absolute/native-external/cs_rows.jsonl \
  --out /absolute/new-output-root/result.json
```

The three-product oracle checks capture/row/raw digests, query/path/status/hit
bindings and complete source-derived file judgments. A representative first
line cannot replace the full file judgment set. Digests alone do not replay
native parsing or prove external indexed-universe equivalence.
For original paired `native-tree.zip`:

```sh
uv run --frozen --extra dev python -m tools.benchmark.retrieval.lexical_five_product_oracle \
  --repo /absolute/clean/corpus \
  --suite /absolute/original-suite.json \
  --query-pack /absolute/original-blind-pack.json \
  --capture-manifest /absolute/native-external/capture.json \
  --sourcegraph-rows /absolute/native-external/sourcegraph_rows.jsonl \
  --opengrok-rows /absolute/native-external/opengrok_rows.jsonl \
  --cs-rows /absolute/native-external/cs_rows.jsonl \
  --native-evidence /absolute/pair-evidence/evidence.json \
  --native-archive /absolute/pair-evidence/raw/native-tree.zip \
  --out /absolute/new-output-root/result.json
```

The pair report/verdict/archive and original rank/source/hit flags are checked.
Native ten-chunk first-file collapse and external ten-file units keep separate
NDCG columns/denominators. Archived Go v1/v2 gold stays with its tool snapshots;
v2 local-name-token symbol scores were invalid, and new Go oracles require v3.
Before review/search, compare proposals with every previously exposed pool:

```sh
uv run --frozen --extra dev python -m tools.benchmark.retrieval.query_pool_guard \
  --repo /absolute/clean/corpus \
  --reference-suite /absolute/previous-suite.json \
  --reference-proposals /absolute/previous-proposals.jsonl \
  --candidate-proposals /absolute/new-proposals.jsonl \
  --output /absolute/new-pool-check.json
```

Repeat references as needed. Candidates require `proposal_id`, `query`, `stratum`,
`status: unreviewed_query_proposal`; conflicts/malformed inputs exit 2, with at
most 10,000 conflict rows and no overwrite. Authored status does not prove
unseen custody; retain a separately controlled proposal freeze/review sequence.

## Paired capture and replay

Replace [example](examples/pair-spec.exploratory.json) paths/digests, pin binaries
and exact Semble environment, generate host profile, then capture sequentially:

```sh
python3 -m tools.benchmark.retrieval.semble check --python /absolute/semble-venv/bin/python
python3 tools/benchmark/retrieval/run.py host-profile \
  --profile-id measurement-host --out /absolute/host-profile.json
python3 tools/benchmark/retrieval/run.py pair --spec /absolute/pair-spec.json
```

Keep corpus/native/evidence roots disjoint. Use registered `retrieval-diagnostic`
for immutable common capture, validation and raw replay. Required keys:
`repo`, `manifest`, `suite`, `query_pack`, `top_k`, `output_root`, `runner_binary`,
`searchd_binary`, `searchd_expected_sha256`, `strategies`, `host_profile`,
`semble_python`, `semble_lockfile`, `semble_lockfile_sha256`.
The schema owns all fields; common options:

| Key | Default | Meaning |
| --- | --- | --- |
| `routes` | `["lexical","semantic","hybrid"]` | Quanta routes (must be suite routes) |
| `strategies` | required for `quanta`/`pair` | e.g. `[{"name":"whole_file"},{"name":"brace_heuristic"}]` |
| `searchd_binary` | required | explicit daemon pin; unpinned capture is refused |
| `embedder` | `potion-code` | Rust runner embedder profile (`hash-dev` is an explicit diagnostic control) |
| `query_stage_observation` | `enabled` | Exact `enabled`/`disabled` server query-stage policy; optional in the spec, explicit in daemon env and protocol4/diagnostic6 config SHA |
| `experimental_hybrid_fetch_floor` | `100` | Exact string `25`/`50`/`100`; default `100`; diagnostic experiment only |
| `repo_id`/`revision_id`/`generation` | `bench-repo`/`bench-rev`/`7` | batch identity |
| `runner_name`/`run_id` | `quanta-sdk-runner`/`run` | runner identity; `runner_revision` is derived from the binary SHA-256 |
| `blinding` | `attested` | `isolated` requires the enforced Seatbelt (macOS) or Landlock (Linux) path; unsupported or unavailable backends fail closed |
| `suite_secret_root` | none | required for `isolated`; external evaluator-only root containing the suite and no runner-readable input |
| `isolation_method`/`access_block_log` | `attested-only…` | supplied for attested runs; driver-generated and proof-bound for isolated runs |
| `semble_python` | required for `pair` | pinned Semble venv interpreter |
| `semble_lockfile` | required for `pair` | external exact-environment freeze path (frozen into the stage) |
| `semble_lockfile_sha256` | required for `pair` | SHA-256 of the external freeze; installed distributions must match every pinned line with no extras, including `semble==0.6.0` |
| `semble_route` | derived from Semble profile | `lexical-only` -> `semble-lexical-only`, `lexical-file` -> `semble-lexical-file`, `semantic-only` -> `semble-semantic-only`, and `native-default`/`hybrid-no-rerank` -> `semble-hybrid`; explicit mismatches are refused |
| `semble_cache_root` | `<out>/semble-cache` | Semble + HF caches (outside checkout) |
| `query_repetitions_per_root`/`query_warmup_passes` | `1`/`1` | one driver-generated, digest-bound randomized schedule consumed by both runners; qualified speed requires warmup >= 1 and at least 1,000 warm observations per route across roots |
| `semble_model_revision` | observed | pinned HF revision (drift fails) |
| `quanta_model_dir` | none | explicit local model directory; required for a `potion-code` speed claim and counted separately from index storage |
| `repetitions` | `1` | external reps on fresh state; qualified speed requires at least 5 |
| `alternate_order` | `true` | alternate system order per rep; qualified speed rejects `false` |
| `order` | `["quanta","semble"]` | base system order |
| `baseline_route` | Semble route | Must match `semble_route`; the spec loader refuses a different baseline label |
| `scope` | `exploratory` | `exploratory` or `qualified` |
| `admission` | required for `qualified` | v2 within-repository or v3 repository-disjoint manifest, with the applicable frozen source, license and independent annotation/adjudication receipts; the verdict revalidates source and label custody |
| `host_profile` | required for `pair` | path to a generated host-profile JSON; the file is frozen, digest-bound, and matched against both host probes |
| `linux_cgroup_parent` | none | required for qualified native Linux: an explicitly delegated cgroup v2 parent, frozen by path/device/inode and rechecked with the resource owner |
| `claims` | all `false` | `{quality,speed,same_model,incremental}` |
| `receipts` | omitted | paths to contract/SDK summaries, receipts, raw JUnit/nextest JSONL, actual-runner record and Python/Rust/SDK collection inventories; all bytes are frozen and raw evidence is reparsed by the verdict |
| `timeout_secs` | `1800` | per-capture timeout |

Direct `quanta` defaults to zero warmups/one measured traversal. Explicit warmup/
repetition controls bind actual phase receipts; direct capture has one root,
while `pair.repetitions` creates fresh roots/indexes. A later invocation rebuilds;
retained captures are not live indexes. For 100-task descriptive warm timing,
choose one root, one warmup and ten measured passes before capture; this gives
1,000 calls, not 1,000 distinct queries.

Qualified scope requires complete admission/experiment/independent labels,
proof inputs and actual isolation/host controls. Attested quality is not isolated
quality; Linux also requires explicitly delegated `linux_cgroup_parent`. Use
[ADR receipt fields](../../../docs/adr/OCT-05-001-review-admission-and-result-identity.md#qualified-review-receipt-shapes).
`code_search_file` pairs exactly lexical with Semble `lexical-file`; qualified
file scope needs v3 repository-disjoint admission, complete source-bound reviewed
file labels and scored order. Other file-intent profiles remain diagnostic.
A verdict does not select defaults. Freeze `decision_policy_sha256` before capture;
execute `python -m tools.benchmark.retrieval.decision --repo REPO --suite SUITE
--run-manifest RUN_MANIFEST --policy POLICY --out DECISION_JSON` afterwards.
Exit 0 admits, 1 refuses thresholds, 2 refuses malformed/missing proof.
[Statistics/decision owner](../../../docs/adr/OCT-05-001-review-admission-and-result-identity.md#statistical-units-and-default-decisions)
and `decision.py` own closed policy fields and inference; single-repository
policy does not establish a multi-repository default. C5 context-policy v2/
scored-file-policy v3 replay without a decision is `replayed_no_default_decision`.
For Linux host controls, choose the actual thermal zone/limits:

```sh
python3 tools/benchmark/retrieval/run.py host-probe
python3 tools/benchmark/retrieval/run.py host-profile \
  --profile-id linux-perf-host --linux-thermal-zone thermal_zone0 \
  --linux-max-thermal-millidegrees 80000 --linux-min-frequency-percent 90 \
  --out /absolute/host-profile.json
```

Qualified speed needs one Quanta route, >=20 tasks, >=5 fresh roots, alternating
order, warmup and >=1,000 warm observations/route plus all admitted host inputs.
Short socket runtime paths are automatic in the composed workflow (103 bytes
macOS, 107 Linux); native Windows pairs are unsupported, WSL uses Linux.

## Read outputs and diagnostic clocks

Inspect `run-manifest.json`, `protocol-lock.json`, native records, phase/resource
observations and `verdict.json` under the native root. Validity/quality/speed/
conditional claims are separate. File recall is all-gold-file coverage; file
hit-rate is any-gold-file recovery. Chunk/span/context metrics keep their units.
`first-source-span-v1` records every published native unit's scored span/rank;
replay refuses missing/substituted/reordered proofs, and dedup count is not
exhaustion. Server stage clocks may overlap; do not sum them into wall time.
Every timed cold/warmup/measured output binds the
[completed-response contract](../../../docs/adr/OCT-05-004-cost-capacity-and-qualification-boundaries.md#completed-response-verification).

Use `run.py verdict --help` or common `benchctl replay --family retrieval-pair
--evidence-root ROOT`. Changed source/input/binary or missing raw requires fresh
capture. Capture identical enabled/disabled query-stage observations with separate
roots/protocol and >=2 measured repetitions, then replay:

```sh
PYTHONPATH=. uv run --frozen --extra dev python -m tools.benchmark.retrieval.query_timing_overhead \
  --on-record ON_RECORD --off-record OFF_RECORD \
  --on-phases ON_PHASES --off-phases OFF_PHASES \
  --on-diagnostic ON_DIAGNOSTIC --off-diagnostic OFF_DIAGNOSTIC \
  --pack PROJECTED_QUERY_PACK --out NEW_RESULT
```

This `diagnostic_unqualified` v2 measures plane/response trace observation;
backend clocks run in both modes. It does not establish total instrumentation
or IPC cost. Historical v1 retains its scope.

## Conditional model/incremental proof

`PYTHONPATH=. uv run --frozen --extra dev python -m tools.benchmark.retrieval.conditional_proof`
produces schema 2 bundles in a new external output directory. Common arguments:
`--kind model_vectors|incremental_rows --suite SUITE --corpus CORPUS --records RECORD... --semble-lockfile LOCK --out NEW_DIRECTORY`.
The producer requires a clean retrieval source closure and builds the owner binary
through `./scripts/cargow --lane test-daemon-lane ... --locked`.

- T15 also requires `--model-dir PINNED_MODEL --reference-python PYTHON_313`.
  The separate reference environment must contain model2vec 0.9.0. All 256
  components, reversed batch order, norms and pairwise cosines are replayed
  against the pinned reference for the adversarial inputs and frozen suite queries.
- T16 requires `--plan PLAN`. Schema 1 plans have sorted `cases`, each with
  `case_id`, `fresh`, `before`, and `delta` canonical `SemanticIngestBatch` objects.
  Required cases are append, clear_surface, membership_replace, replace, tombstone.
  Fresh/before are sealed ReplaceGeneration batches; delta is sealed Delta with
  its before generation as base. Repo, revision and model contracts must agree.
  The owner exports every semantic and membership column from the sealed tables.
  Replay checks the independent fresh input oracle, mutation coverage, receipts,
  complete row sets, payload/vector changes and membership order/content digest.


A conditional bundle is required only when the corresponding claim is enabled.
It does not replace pair admission or holdout qualification.

## Edit-loop checks

```sh
just retrieval-contract-local
just retrieval-contract-proof /absolute/fresh-contract-proof
just retrieval-sdk-proof /absolute/fresh-sdk-proof
```

Local checks work during edits. Formal proof binds clean source and actual
selected/executed inventories; [cross-language fixtures](fixtures/README.md)
supply evaluator/runner inputs. Current commands and runtime inputs remain here;
older implementation/results are recoverable through
[history](../../../docs/ARCHIVE-INDEX.md#historical-record-recovery).
