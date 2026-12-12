# P11 operational proof contract

`just proof-p11-deployment`, `just proof-p11-activation` and
`just proof-p11-rollback` use the canonical operational producer and existing
manifest writer/checker/aggregate. They currently refuse because the registry
entries are staged. No concrete target adapter or operational contract is
registered. Local Python fixtures establish control behavior only.
The closeout ledger tracks the supplier regression results, the guard lock
and reentry regressions, and the approved release inputs still required.
[Supplier regression evidence](../plans/dec-8-index-closeout/EVIDENCE.md#p11-live-supplier-custody) ·
[Guard regression evidence](../plans/dec-8-index-closeout/EVIDENCE.md#release-guard-custody) ·
[Release admission](../plans/dec-8-index-closeout/REMAINING.md#p11-release-verification)

## Registered inputs

An executable operational entry must use `execution_mode = "operational-action"`
and name one tracked `operational_contract` file. The contract is a closed
version 2 object with `schema_version`, `proof_id`, `target`, `actors`, `timeout_seconds`
and `expected`. `tools/ci/proof_operational_result.py` owns its semantic grammar.

- Target: actual Linux host identity, absolute installed binary/config/state
  paths. The host identity uses machine-id, hostname and the existing manifest
  host/capacity digest; missing host observations refuse execution.
- Actors: tracked Python sources for `pre`, `action`, `post`. Pre/post source
  paths and bytes must differ from the action source. Each is a separate
  invocation. This is a custody check; concrete observers still need independent
  domain oracles. The runner does not invent them or accept actor overrides.
- Expected deployment: attested daemon digest, configuration digest and current
  state format. Pre/post must show a real transition.
- Expected activation: deployment identity plus selected generation and a fixed
  independently established query-result digest. The generation must change.
- Expected restore-forward: deployment identity plus backup data digest,
  backup root incarnation and sequence high-water. Data/sequence must match the
  backup, and the restored incarnation must differ from both backup and prior root.
  The registry also fixes the approved `precommit_restore` mode, selection SHA,
  Source cut SHA and History high-water SHA. Accepted modes are `native-reversal`
  and `approved-equivalent`.

Actual deployment/service management, activation/query protocol and backup-data
observer implementations depend on the selected target. Register their concrete
contracts after those inputs are defined; generic shell exit codes are insufficient.

Each executable P11 entry registers its producer's public Ed25519 key in
`attestation_public_key` using the two OpenSSH fields `ssh-ed25519 <base64>`.
The producer and replay hosts use `/usr/bin/ssh-keygen -Y`.
The supervised producer receives its dedicated signing agent socket through
`QUANTA_P11_SIGNER_SOCKET`. Access to this agent authorizes issuance and must
be confined to the approved producer on the selected host. Replay uses the
registered public key and the archived detached signature. Producers verify
returned signatures against the current statement. The operational producer
checks signing availability before invoking the first actor.
The Just recipes resolve the Python interpreter without the dedicated signer
socket or its ambient alias. A signed execution uses `uv run --no-sync` with
the already provisioned and approved Linux virtual environment. Provide the
approved interpreter's absolute path in
`QUANTA_P11_ISSUER_PYTHON` and its lowercase SHA-256 in
`QUANTA_P11_ISSUER_PYTHON_SHA256`. These values come from the approved issuer
installation. That installation keeps the interpreter and its runtime
dependencies immutable to the preparation process. The launcher opens the
approved interpreter before preparation and executes the held Linux descriptor
after matching its path, identity and digest. The interpreter starts in
isolated mode with automatic site startup disabled. The issuer
removes the signer from its process environment before adding installed package
directories directly and passes the captured socket to the attestation signer.

The signed Paired R5 launcher uses the same approval variables. Set
`QUANTA_P11_ISSUER_PYTHON` to the absolute interpreter path selected by the
Semantica QBC configuration and supply its approved SHA-256. Resolution and
staged candidate collection run without the signer. The formal runner receives
the signer only when the resolved path matches the approved Linux descriptor
and its digest. It loads installed dependencies with Python startup hooks disabled.
The runner holds the private daemon directory and file from the launcher's
custody claim through QBC admission, capture and terminal publication. The
registered caller independently witnesses the executable bytes of both live
daemon processes.
The runner admits the completion locator with the Semantica QBC owner before
each selected phase and checks that the admission names its held transport
directory. It captures the locator and caller witness through that directory.
The Semantica supplier verifier imports source through a fresh Python cache
namespace. During signed issuance, its child process starts from the approved
interpreter descriptor with site startup disabled and the signer socket removed.
The issuer checks the supplier bootstrap, its Python imports and the workspace
contract against the same Semantica commit. The child loads the captured Python
sources for both named imports and explicit file loads. A new local import must
be included in the captured source list before signed issuance can use it.
The issuer checks the returned contract digest against the workspace contract.
Quanta opens the contract-selected GQLang checkout before starting the
supplier verifier and holds the Semantica and GQLang directories through Cargo
resolution or live proof validation. For direct GQLang dependencies, Quanta
checks the manifest bytes against the supplier receipt. For transitive GQLang
path dependencies, it checks the consumed manifest bytes against the GQLang
commit named by that receipt. It checks both checkout identities before
accepting the result.
Cleanup retains replacement entries and files whose ownership could not be
bound to a completed phase.
Candidate validation and signed staging read the runner's original file
references and committed byte counts. Replacing a capture with an identical
file stops signing while retaining the replacement.
Before using a finished QBC receipt for a candidate or a signed terminal, the
runner checks S's verification authority against the registered caller or
kernel recipe and its list or run phase.
Fresh signing uses a separate nonce for each of the four QBC phases, derived
from the current release attempt. The original QBC receipt intervals must
follow the selected phase order from admission through terminal publication.

## Execution and publication

The isolated Python child verifies the actor and request SHA-256 values before
running any actor code. It executes the verified source bytes and passes the
verified request through an open anonymous file. The child retains Python's
isolated module search path. For signed operations the supervisor and all three
actors execute through the approved interpreter descriptor inherited from the
launcher. Execution records retain the selected Python path in their argv.
Each actor receives
`--request <file>` with a closed request containing schema,
proof ID, fresh run ID, phase and target. Only the action receives `expected`.
Pre/post observers receive no expected success output. Each emits a closed
observation carrying the same run/phase/target and typed observed state. Action
completion alone cannot issue success: the independent post-state must satisfy
the registered transition.

### Independent cutover and recovery observations

- Activation observers report `cutover.selection_sha256`, `source_cut_sha256`,
  `history_high_water_sha256` and `q_pid` from the installed selection and Q
  peer. The prior writer must be fenced with zero `pending_required` and
  `undelivered_outbox`. The new peer must have a different PID and reproduce
  the prior Source and History digests along with the expected query result.
- The activation post-observer also reads the original publication and the
  ACK-loss retry. `publication` records `operation_id`, `terminal`,
  `before_selection_sha256`, `after_selection_sha256` and `selection_cas_count`.
  `ack_replay` records `operation_id`, `terminal`, `ack_lost`, `selection_sha256`
  and `additional_selection_cas_count`. Use the `Applied` and `Reconciled`
  resolution families. Both terminals must agree on whether History is present.
  The original must change the observed selection with one CAS. The retry must name the same
  operation and selected SHA with zero additional CAS.
- Before RestoreForward, the recovery pre-observer reports
  `durable_commits_since_activation` for the current branch and reads
  `precommit_restore` from the earlier approved recovery exercise on this
  installation. The current branch must have a positive durable commit count.
  The retained exercise includes the registered mode and restored selection,
  Source and History digests, zero durable commits at the recovery decision,
  `activation_run_id`, its own distinct `run_id` and integer `exit_code: 0`.
  The runner matches the registered baseline and activation run to the archived
  activation pre-observation named by the rollback prerequisite. The post-commit
  result must reproduce the backup data and sequence under a fresh root incarnation.

The target-specific observer supplies these facts from the installed peers and
the durable cut evidence using the approved encoding and scope. The recovery
pre-observer must independently read the earlier recovery execution and its
commit-boundary and restored-state records. The common runner archives that
observer's signed output. The target adapter owns validation of those native
records and fences both recovery actions at their durable commit boundary.
The action's completion record cannot supply an observation. The request, observation and
event envelopes retain schema version 1. The nested observation shape is
selected by the registered version 2 operational contract. Version 1 contracts
are refused before actors run or an operational result is admitted.

The runner validates current prerequisites before mutation. On the live host it
resolves the binary, config and state-root paths before starting any actor and
rechecks them at each phase boundary, including after the pre-action hook.
Identical or nested resolved paths are refused. Archive replay validates the
registered paths without resolving them on the replay host. The CLI holds the
proof store's write lock from prerequisite resolution through manifest
publication. Immediately before launching each phase, the issuer checks the
live source pair and its path suppliers, committed contract and actor bytes,
host, prerequisite receipts and owned output bytes. The pre-observer, action and
post-observer guards each inherit the same lock descriptor. If the issuer exits
abruptly, the running guard keeps the lock through direct-child reaping, session
settlement and output writer closure. Shutdown signals escalate on a deadline.
If settlement cannot be observed by then, the live guard retains the lock
and sends a diagnostic to the issuer if it is still listening. A competing
issuer cannot start an actor while custody is retained.
When the guard loses its notification channel, it polls the child, session
and output pipes until settlement is observable. A failed group signal falls
back to signalling the direct child and the observed session members.
The producer repeats these checks after signing before publishing the signature.
Immediately before starting the action, the producer publishes a durable
`blocked` manifest under the same lock. It compares the current index and alias
with the state observed before running the pre observer. An alias replacement
or a newly selected receipt stops the attempt before it can change the target.
The running issuer retains the published blocked alias identity through actor
checks and terminal publication. A replacement with identical bytes still stops
the run. The issuer reads the alias before and after confirming the latest
indexed receipt. An alias that changes or disappears during confirmation stops
actor launch. Index selection rechecks the visited buckets, their indexes and
the indexed receipts before it returns. The saved-terminal retry rechecks
archive and alias contents after an interruption.
The runner requires an ordered wall-clock window from pre completion through
blocked issuance to actor launch. If the clock reverses during the actor, the
blocked receipt stays current and the issuer stops before post and signing.
The blocked manifest archives the original action request and the pre-observer
request, execution record and raw outputs. An
interrupted action leaves that diagnostic current. The issuer refuses a fresh
run of the same proof before starting any actor. Only a complete
signed terminal with the original inputs and archived attempt files can
supersede it. Each P11
publication must advance its recorded end time or retry the exact current bytes.
The live writer and current readers require that the receipt's end time has
already elapsed. Historical archive replay uses the recorded execution window.
The writer makes the immutable receipt and current alias durable, then
revalidates the release evidence and live suppliers before committing the
archive index. The writer refuses publication if the latest indexed receipt
changed during preparation. Current consumers select the latest indexed end
time across the proof's archive directories. After syncing the index directory,
they recheck the selected bytes, latest receipt and registered alias.
Readers match each opened file to its directory entry and recheck the selected
index and receipt identities after syncing the archive bucket.
Branch names and tracking metadata remain in the archived receipts. A current
alias that differs from the index fails verification, including a standalone
`--manifest` check. `--bind-source` also checks the current checkouts.

The issuer makes `terminal.json` durable before publishing `events.json.sig`.
If both files survive an interruption, pass the saved `terminal.json` to
`write-proof-manifest.py` with the same proof ID and paired checkout. The writer
uses the registered schema by default, revalidates the signature and original
attempt, reuses any identical staged archive leaf and commits the receipt.
The indexed `blocked` receipt must bind the same execution environment, state
format, contract and pre/action request evidence. Its issuance window must
fall between completion of the signed pre observation and start of the signed
action. The current alias must contain that `blocked` receipt. If publication
stopped after replacing the alias and before updating the index, the alias and
the staged archive leaf must both contain the exact signed candidate. A missing
or different alias stops the retry and leaves the files in place for the P11
owner. Before advancing the index, the writer checks the staged archive leaf
again after reading the existing release history. Once the new index is
visible, a failed confirmation leaves the published alias and index in place
for exact retry. The writer removes its unused temporary names before final
synchronization and confirmation of the alias, index and archive leaf. The
runner also checks the blocked receipt against the current clock before
starting the action. The writer refuses a terminal whose signature was
never published. The `pending.json` receipt records the separate pre-action
diagnostic.

If the issuer stops before it saves a complete signed terminal, preserve the
original output directory and indexed `blocked` receipt. Escalate to the
registered P11 release owner with the receipt digest, the original run ID
from the archived action request and the target's independent operation and
selection records. A selected generation, an actor log, or a later observation
alone cannot settle that run. The registered v2 runner requires the original
pre/action/post evidence. The action's `execution.json` records process exit
and output digests. Its typed result carries `action` and `completed`, with no
durable target operation identifier. Activation's post observer compares the
publication and ACK replay operation IDs to each other. It has no original
action operation ID to use for comparison after an interruption.

Post-only reconciliation needs an independently verifiable target record
that binds the original run and action request to the committed operation,
its before/after state and the same target. It also needs evidence the target
has kept that state through the new observation, including any required writer
fence. The registered P11 owner handles proof escalation. The E06/E08 target
owner uses the approved selection inspection and recovery procedure when
applicable. Target recovery leaves this proof blocked until the original
evidence can support it. Legacy pending receipts without the archived attempt
files require the same escalation. The existing Native intent, journal and
selection witnesses are candidates for the target record. The installed owner
must durably bind the P11 run ID and action request digest to the Native
journal operation ID and demonstrate writer-fence continuity through the
independent post observation. [State cutover owners and procedures](state-cutover-runbook.md#rollback-boundary) ·
[Native witness source references](../plans/dec-8-index-closeout/EVIDENCE.md#p11-post-only-native-witness)

The pre-observer must establish an admissible live state before the action can
run. Activation and restore require the attested deployment; deployment and
activation also refuse an already achieved transition. Operational prerequisite
edges must use the same target paths, configuration, release daemon and state
format. Each direct prerequisite must have ended before its successor starts.
The checker binds the full P11 dependency graph to the same source inputs and
binds release-daemon entries to the same binary and state format.
During live execution, source-bound verification and manifest publication,
the checker follows the dependency graph to the signed cutover receipt. When
that receipt uses external path pins, the paired release verifier rechecks the
physical Q/G suppliers against the signed resolver record. This also applies
when activation or rollback reaches cutover through an earlier action. A G
revision change can invalidate eligibility even when the Q/S heads, lock and
current receipt digests still match.

When enabled, provide `SEMANTICA_CHECKOUT` and a fresh repository-relative
`QUANTA_PROOF_RAW_DIR` under `artifacts/proof-authority/` or a Git-ignored output
directory. Equivalent CLI options are `--output` and `--paired-checkout`.
Nextest runs that write daemon witnesses require an explicitly supplied release
executable in `QUANTA_INDEX_SEARCHD_BIN`.
The canonical writer archives the raw contract, actor sources, requests,
command records and outputs. The checker matches the archived instructions to
the claimed Git commit, validates the recorded execution paths and recomputes
one action from the bound evidence. Its signature covers the content digests
of the contract, actors, requests, command records, outputs and the event
record containing the full execution environment, typed input digests, source pair
and prerequisite digests. Its execution window spans the first pre-observation
through the last post-observation. Archival replay reads the contract
registration, producer key and prerequisite graph at each receipt's recorded
Git commit. It can read the archive from another checkout with those Git objects.
An immutable archive checked without `--bind-source` uses the recorded supplier
evidence and does not require the original live supplier checkouts.
The aggregate additionally requires a common host, target and configuration
across deployment, activation and restore-forward. Current verdicts compare
every dependency edge to the exact receipt selected for its prerequisite.
The aggregate writer revalidates the installed receipt after directory sync.
On failure it restores the earlier alias only while the installed file still
belongs to that publication.
Archived manifests retain their original dependency references and use each
manifest's registered schema from its recorded Git commit.

The registry is not promoted by passing these owner tests. Actual Linux actions,
exact-pair acceptance and final aggregate qualification remain separate runs.

## P04 read-view proof

The P04 prerequisite collects two Native product read-view cases. Set
`QUANTA_INDEX_SEARCHD_BIN` to the absolute release daemon path and
`QUANTA_PROOF_RAW_DIR` to a fresh directory, then run
`just proof-p04-read-view-lifetime`. The runner pins a private executable copy
before collecting tests. On Linux each test hashes both live daemon processes
across restart, and the runner checks those hashes against the pinned copy.
The runner and archival replay require exactly the registered test cases.
Every observation must match the archived release daemon.

## Execution source binding

Run the registered Native release recipes or P12A from the checkout under
test with `QUANTA_PROOF_RAW_DIR` pointing to a fresh output directory outside
the source checkout. The runner captures the source before selection and uses
the same frozen checkout for collection and execution. It reuses a
read-only-mounted checkout when Git reports no ignored files. Otherwise, it
copies the Git index and scoped working tree into a private read-only
projection. It checks the executed tree and the original
source after collection and execution. Native release runs keep the existing
Cargo lane and bind `Cargo.lock` and the pinned release daemon SHA-256.

For each run, set `execution_result.runs[].run_binding` to the printed binding
path, alongside `events`, `inventory` and, for Native release runs,
`daemon_observations`. Place the original files under the registered artifact
root and list their repository-relative paths in `artifacts`. Publication and
archival replay compare the binding to the issuing commit and the archived
runner bytes.

### P07 provider proof

HTTPS OpenAI configurations require `semantic.provider.work_budget` with
`inflight_requests_cap`, `inflight_bytes_cap`, `retry_attempts_cap`,
`total_cost_micros_ceiling`, and `openai_max_request_cost_micros`. The
daemon applies one process-lifetime ledger to physical Source and query
HTTP attempts. Each admitted attempt counts against the cost ceiling.

`just proof-p07-provider-boundary` first validates the registered
`provider_approval_sha256` against the provider JSON supplied at
`QUANTA_PROOF_P07_PROVIDER_CONFIG`. Supply the Native `semantic.provider`
object with the approved HTTPS origin, model and revision, the fixture's
tenant `[1; 16]`, and Source consent for the fixed synthetic text. Keep the
credential in the variable named by `api_key_env`. Fund exactly two
attempts through `total_cost_micros_ceiling` and set both retry limits to
zero. The runner pins the approved config for the selected test. Set
`inputs.provider.path` in the terminal input to a repository-relative file
containing the original approved config bytes.

The case verifies cancellation and shared budget settlement against a
controlled loopback provider, then uses the approved provider for one real
Source embedding and one ranked query. The next request must be refused
at the cost ceiling. Both launches use the same release daemon, and the
witness carries the approved provider SHA-256.

## Paired caller and kernel

`just rust-verify-hellgate-cross-repo <Semantica checkout>` uses clean Quanta and
Semantica checkouts, the actual nested Cargo lock/resolver and the two exact
caller/kernel tests. An executable P11 resolves the current passing P10 receipt
on the same Quanta source. It verifies the immutable P10 daemon archive and
executes a private copy with the same SHA-256. The P11 terminal carries the P10
state-root format. An optional `QUANTA_INDEX_SEARCHD_BIN` must match the P10
bytes.

Staged R5 can reuse the daemon recorded by `just rust-capture-release-build
daemon`. Set `QUANTA_RETIREMENT_DAEMON_BUILD` and
`QUANTA_RETIREMENT_DAEMON_RECEIPT_SHA256` to the capture directory and its receipt
digest. The selector verifies the compiler stream, Linux executable and current
clean Q source, then the runner pins the verified executable digest. A supplied
`QUANTA_INDEX_SEARCHD_BIN` must match those bytes. Without the recorded build,
staged R5 builds a Native daemon and checks it against `QUANTA_INDEX_SEARCHD_BIN`.
Provide `QUANTA_P11_R5_QBC_LANE` with an explicitly registered lane for either mode.
If the lane is new, admit it through the producer's
`scripts/quanta-build-cli lane-token issue --lane <lane> --reason <reason>` and
pass the returned token through `QUANTA_BUILD_LANE_TOKEN`. Missing registration
refuses before the recipe selects a daemon or starts a build.

The QBC metadata adapter reads the same auxiliary invocation's output using
its nonce, new run ID, exact command, stable owner status/file identity and
clean source/manifest/lock checks. This establishes dependency resolution only.
The recipe passes the checkout as one argument to the isolated Bash launcher.
The launcher clears Bash and Python startup overrides for proof children and
uses isolated Bash for the staged Native build recipe. The isolated Python
runner anchors `tools` to the Quanta checkout and clears the dedicated signing
agent environment before loading site packages.
Selected Nextest inventory and execution retain QBC's immutable completion
locator and receipt checks. Effective exit125, source drift, missing completion
or output replacement cannot be treated as success.
The Python runner passes its verified custody copy to QBC as the daemon path
for both phases, including when the runner is invoked directly.
In both modes, the caller hashes the running Linux executable before and
after restart. The runner checks both observations against the pinned SHA-256,
and binds the witness to the caller run's nonce. Before publishing the capture
index, the runner replays the witness, Nextest outputs, and QBC receipts and
locators. All four QBC executions must share one lane, source snapshot, and
toolchain. The runner publishes the complete index atomically.

The typed selected-run archive is also used by the default recipe. Set
`QUANTA_P11_R5_EVIDENCE_ROOT` to a fresh absolute external path to choose its
location; otherwise the recipe retains it under a new `/private/tmp` directory.
The external index records `runner-candidate-only`. With an executable
registered pair, the Linux producer verifies each original QBC list/run
locator, receipt, stdout and stderr for both caller and kernel. It checks the
physical receipts again, closes the resolver and daemon checks and binds the QBC
toolchain digest and selected Cargo features before signing. After signing it
rechecks the source pair, P10 prerequisite and staged captures under the proof
store's write lock. At terminal publication it rechecks the live release
inputs and the exact file that holds the issued signature. It prints the path
as `paired-r5-release-terminal` after those checks pass. Publish from the
Quanta checkout using that terminal path and the same Semantica checkout.

```sh
uv run --frozen python -B tools/ci/write-proof-manifest.py \
  --proof-id p11-cross-repo-cutover --terminal-input "$terminal_path" \
  --paired-checkout "$semantica_root"
```

Publication and archival replay verify the signature, exact tests, source pair, active
Cargo lock, release daemon, original QBC bytes and prerequisite receipts.
