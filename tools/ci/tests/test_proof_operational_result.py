"""Independent P11 transition fixtures; no Linux operational qualification."""

from __future__ import annotations

import copy
import fcntl
import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import time
from contextlib import ExitStack, contextmanager, suppress
from datetime import datetime, timedelta, timezone
from functools import cache
from pathlib import Path

import pytest

from tools.ci import operational_proof as cli
from tools.ci import proof_operational_result as module
from tools.ci.proof_store_lock import ProofStoreLockRefused, proof_lock_path
from tools.ci.tests.p11_test_issuer import keypair, sign_statement
from tools.deployment import launcher


def digest(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def install_contract(root: Path, proof_id: str, host: str = "sha256:" + "3" * 64) -> str:
    """Prepare source-owned fixture actors before a fixture repository commit."""
    actors = {phase: "tools/ci/fixtures/operation_" + phase + ".py" for phase in module.PHASES}
    for phase, name in actors.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(f"# Independent {phase} fixture actor.\n", encoding="utf-8")
    binary = root / "bin/searchd"
    binary_digest = digest(binary.read_bytes() if binary.exists() else b"release-daemon")
    expected = {
        "daemon_sha256": binary_digest,
        "config_sha256": "2" * 64,
        "release_manifest_sha256": "6" * 64,
        "state_root_format": "v2",
    }
    if proof_id == "p11-activation":
        expected.update(generation="generation-after", query_result_sha256="4" * 64)
    elif proof_id == "p11-rollback":
        expected.update(
            backup_root_incarnation="backup-incarnation",
            backup_data_sha256="5" * 64,
            sequence_high_water=41,
            precommit_restore={
                "mode": "native-reversal",
                "selection_sha256": "8" * 64,
                "source_cut_sha256": "a" * 64,
                "history_high_water_sha256": "b" * 64,
            },
        )
    contract = {
        "schema_version": 2,
        "proof_id": proof_id,
        "timeout_seconds": 10,
        "actors": actors,
        "expected": expected,
        "target": {
            "host_identity_digest": host,
            "binary_path": "/opt/quanta/bin/searchd",
            "config_path": "/etc/quanta/config",
            "state_root": "/var/lib/quanta/state",
        },
    }
    relative = f"tools/ci/fixtures/{proof_id}.json"
    (root / relative).write_text(json.dumps(contract), encoding="utf-8")
    return relative


def commit_fixture_sources(root: Path, paths: list[str]) -> str:
    def git(*args: str) -> str:
        return subprocess.check_output(["git", "-C", str(root), *args], text=True).strip()

    if not (root / ".git").exists():
        git("init", "-q")
        git("config", "user.name", "Proof Fixture")
        git("config", "user.email", "proof@example.invalid")
    git("add", "--", *paths)
    git("commit", "-qm", "Operational fixture sources")
    return git("rev-parse", "HEAD")


def fixture_binding(
    root: Path, contract_path: str, *, additional_sources: tuple[str, ...] = ()
) -> dict:
    contract = json.loads((root / contract_path).read_text())
    head = commit_fixture_sources(
        root, [contract_path, *contract["actors"].values(), *additional_sources]
    )
    return {
        "source": {"head": head, "dirty_digest": module._checker().CLEAN_DIRTY_DIGEST},
        "source_pair": {"source": {"head": "b" * 40}},
        "inputs": {
            "fixture": None,
            "corpus": None,
            "config": "sha256:" + digest((root / contract_path).read_bytes()),
            "model": None,
            "provider": None,
        },
        "daemon_sha256": contract["expected"]["daemon_sha256"],
        "host_identity_digest": contract["target"]["host_identity_digest"],
        "state_root_format": contract["expected"]["state_root_format"],
        "dependency_receipts": [],
    }


def run_fixture_action(root, *args, before_action, **kwargs):
    with module._writer().proof_write_lock(root) as proof_lock:
        return module.run_action(
            root,
            *args,
            **kwargs,
            before_action=lambda *_: before_action(),
            proof_lock=proof_lock,
        )


def fixture_states(contract: dict) -> tuple[dict, dict]:
    expected = contract["expected"]
    base = {key: expected[key] for key in module.BASE_STATE}
    action = module.ACTIONS[contract["proof_id"]]
    if action == "deployment":
        return {
            "daemon_sha256": "0" * 64,
            "config_sha256": "0" * 64,
            "release_manifest_sha256": "0" * 64,
            "state_root_format": "v1",
        }, base
    if action == "activation":
        source_cut = "a" * 64
        history_high_water = "b" * 64
        operation_id = "fixture-source-operation"
        before_selection = "8" * 64
        after_selection = "9" * 64
        return (
            dict(
                base,
                generation="generation-before",
                query_result_sha256="0" * 64,
                cutover={
                    "selection_sha256": before_selection,
                    "source_cut_sha256": source_cut,
                    "history_high_water_sha256": history_high_water,
                    "q_pid": 101,
                    "writer_fenced": True,
                    "pending_required": 0,
                    "undelivered_outbox": 0,
                },
            ),
            dict(
                base,
                generation=expected["generation"],
                query_result_sha256=expected["query_result_sha256"],
                cutover={
                    "selection_sha256": after_selection,
                    "source_cut_sha256": source_cut,
                    "history_high_water_sha256": history_high_water,
                    "q_pid": 202,
                    "publication": {
                        "operation_id": operation_id,
                        "terminal": "Applied",
                        "before_selection_sha256": before_selection,
                        "after_selection_sha256": after_selection,
                        "selection_cas_count": 1,
                    },
                    "ack_replay": {
                        "operation_id": operation_id,
                        "terminal": "Reconciled",
                        "ack_lost": True,
                        "selection_sha256": after_selection,
                        "additional_selection_cas_count": 0,
                    },
                },
            ),
        )
    return dict(
        base,
        root_incarnation="live-before",
        data_sha256="0" * 64,
        sequence_high_water=99,
        durable_commits_since_activation=1,
        precommit_restore=dict(
            expected["precommit_restore"],
            activation_run_id=digest(b"p11-activation")[:32],
            run_id="f" * 32,
            exit_code=0,
            durable_commits_since_activation=0,
        ),
    ), dict(
        base,
        root_incarnation="restored-new",
        data_sha256=expected["backup_data_sha256"],
        sequence_high_water=expected["sequence_high_water"],
    )


def test_restore_forward_refuses_another_signed_release_manifest(tmp_path):
    relative = install_contract(tmp_path, "p11-rollback")
    contract = json.loads((tmp_path / relative).read_text())
    pre, post = fixture_states(contract)
    post["release_manifest_sha256"] = "7" * 64

    with pytest.raises(module.ExecutionResultError, match="release manifest"):
        module.validate_transition(contract, pre, post)


def archive(root: Path, relative: str) -> dict[str, str]:
    raw = (root / relative).read_bytes()
    sha = digest(raw)
    path = f"artifacts/proof-authority/evidence/{sha}"
    destination = root / path
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_bytes(raw)
    return {"source_path": relative, "path": path, "sha256": sha}


def fixture_release_with_supplier(tmp_path, monkeypatch, *, prepare=None):
    from tools.ci import paired_r5_release as release
    from tools.ci.tests import test_write_proof_aggregate as aggregate

    tmp_path = tmp_path.resolve()
    root, registry = aggregate._build_fixture_root(tmp_path, executable=True)
    authorities = {proof["id"]: proof for proof in registry["proofs"]}
    if prepare is not None:
        prepare(root, authorities)
    pair = aggregate._build_paired_checkout(tmp_path)
    gqlang = tmp_path / "quanta-gqlang-v2"
    gqlang.mkdir()
    revision = gqlang / "revision"
    revision.write_text("a" * 40)
    index_root = gqlang / "index-root"
    index_root.write_text(str(root))
    manifest = gqlang / "Cargo.toml"
    manifest.write_text('[package]\nname = "gqlang-fixture"\nversion = "0.1.0"\n')
    manifest_digest = digest(manifest.read_bytes())
    contract = pair / "tools/ci/contracts/external-rust-workspaces-v1.toml"
    contract.parent.mkdir(parents=True)
    contract.write_text(
        'schema = "external-rust-workspaces.v1"\n'
        '[workspaces.gqlang_v2]\ncheckout_directory = "quanta-gqlang-v2"\n'
    )
    pins = {
        "contract_digest": digest(contract.read_bytes()),
        "source_manifest_digest": "2" * 64,
        "workspaces": {
            "index": {"manifests": {}},
            "gqlang_v2": {
                "revision": revision.read_text(),
                "manifests": {"Cargo.toml": manifest_digest},
            },
        },
    }
    # A tracked bootstrap stands in for Semantica's receipt producer. The
    # Quanta verifier still opens and hashes the physical G manifest.
    bootstrap = pair / "tools/ci/external_rust_workspace_bootstrap_v1.py"
    receipt = {
        **pins,
        "schema": "external-rust-workspace-receipt.v1",
        "checkout_roots": {"index": str(root), "gqlang_v2": str(gqlang)},
    }
    bootstrap.write_text(
        "import json\nfrom pathlib import Path\n"
        f"receipt = {receipt!r}\n"
        f"receipt['workspaces']['gqlang_v2']['revision'] = Path({str(revision)!r}).read_text()\n"
        f"receipt['checkout_roots']['index'] = Path({str(index_root)!r}).read_text()\n"
        "print(json.dumps(receipt))\n"
    )
    commit_fixture_sources(
        pair, [path.relative_to(pair).as_posix() for path in (bootstrap, contract)]
    )
    paired_evidence = aggregate.paired_evidence

    def signed_supplier_evidence(root, proof, payload, wrong_caller):
        result, artifacts = paired_evidence(root, proof, payload, wrong_caller)
        by_name = {Path(item["source_path"]).name: item for item in artifacts}
        index_path = by_name[release.INDEX]["source_path"]
        signature_path = by_name[release.SIGNATURE]["source_path"]
        candidate = json.loads((root / index_path).read_bytes())
        for resolution in candidate["resolutions"].values():
            resolution.update(
                external_path_pins=pins,
                gqlang_packages=[
                    {
                        "name": "gqlang-fixture",
                        "version": "0.1.0",
                        "manifest": "Cargo.toml",
                        "manifest_sha256": "sha256:" + manifest_digest,
                        "features": [],
                    }
                ],
            )
        index = release._canonical(candidate) + b"\n"
        (root / index_path).write_bytes(index)
        statement = release._statement(
            index, module.manifest_binding(payload), payload["started_at"], payload["ended_at"]
        )
        (root / signature_path).write_bytes(
            sign_statement(proof["attestation_public_key"], proof["id"], statement)
        )
        by_name[release.INDEX] = archive(root, index_path)
        by_name[release.SIGNATURE] = archive(root, signature_path)
        return result, list(by_name.values())

    with monkeypatch.context() as fixture:
        fixture.setattr(aggregate, "paired_evidence", signed_supplier_evidence)
        aggregate._write_dependency_manifests(root, registry, pair)
    return root, pair, authorities, revision


def cache_fixture_committed_sources(checker, monkeypatch):
    # The phase tests reread the same fixture commit in every checker invocation.
    read_committed = cache(checker.committed_source_files)
    monkeypatch.setattr(
        checker,
        "committed_source_files",
        lambda root, head, names: read_committed(root, head, tuple(names)),
    )


def fixture_evidence(
    root: Path,
    proof: dict,
    binding: dict,
    *,
    started_at: datetime = datetime(2026, 9, 21, tzinfo=timezone.utc),
    observed_states: tuple[dict, dict] | None = None,
) -> tuple[dict, list[dict]]:
    """Fixed typed raw observations for manifest/aggregate owner tests only."""
    relative = proof["operational_contract"]
    contract = json.loads((root / relative).read_text())
    pre, post = observed_states if observed_states is not None else fixture_states(contract)
    run_id = digest(proof["id"].encode())[:32]
    record = {
        "schema_version": 1,
        "proof_id": proof["id"],
        "run_id": run_id,
        "binding": binding,
        "contract_sha256": digest((root / relative).read_bytes()),
        "steps": [],
    }
    sources = {relative, *contract["actors"].values()}
    for index, phase in enumerate(module.PHASES):
        prefix = f"artifacts/proof-authority/raw/{proof['id']}/{phase}"
        request = {
            "schema_version": 1,
            "proof_id": proof["id"],
            "run_id": run_id,
            "phase": phase,
            "target": contract["target"],
        }
        if phase == "action":
            request["expected"] = contract["expected"]
        observed = pre if phase == "pre" else post
        if phase == "action":
            observed = {"action": module.ACTIONS[proof["id"]], "completed": True}
        event = {key: value for key, value in request.items() if key != "expected"}
        event["observed"] = observed
        owner = contract["actors"][phase]
        paths = {key: prefix + "." + key for key in ("stdout", "stderr", "request", "execution")}
        argv = module.actor_argv(
            "/usr/bin/python3",
            root / owner,
            digest((root / owner).read_bytes()),
            root / paths["request"],
            digest(json.dumps(request).encode()),
        )
        for key, raw in (
            ("stdout", json.dumps(event).encode()),
            ("stderr", b""),
            ("request", json.dumps(request).encode()),
        ):
            file = root / paths[key]
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_bytes(raw)
        execution = {
            "command": {
                "argv": argv,
                "cwd": str(root),
                "status": "completed",
                "exit_code": 0,
                "timeout_seconds": contract["timeout_seconds"],
                "wall_ms": 1,
            },
            "request": {
                "argv": argv,
                "cwd": str(root),
                "timeout_seconds": contract["timeout_seconds"],
            },
            "status": "completed",
            "error_type": None,
            "output_errors": [],
            "raw": [
                {
                    "path": str(root / paths[key]),
                    "sha256": "sha256:" + digest((root / paths[key]).read_bytes()),
                    "bytes": len((root / paths[key]).read_bytes()),
                }
                for key in ("stdout", "stderr")
            ],
        }
        (root / paths["execution"]).write_text(json.dumps(execution))
        record["steps"].append(
            {
                "phase": phase,
                "owner": owner,
                "argv": argv,
                "owner_sha256": digest((root / owner).read_bytes()),
                "started_at": (started_at + timedelta(seconds=index * 2)).isoformat(),
                "ended_at": (started_at + timedelta(seconds=index * 2 + 1)).isoformat(),
                **paths,
            }
        )
        sources.update(paths.values())
    event_path = f"artifacts/proof-authority/raw/{proof['id']}/events.json"
    (root / event_path).write_text(json.dumps(record))
    sources.add(event_path)
    statement = module.p11_attestation.artifact_statement(
        {name: digest((root / name).read_bytes()) for name in sources}
    )
    (root / (event_path + ".sig")).write_bytes(
        sign_statement(proof["attestation_public_key"], proof["id"], statement)
    )
    sources.add(event_path + ".sig")
    return {
        "schema_version": 1,
        "kind": "operational",
        "contract": relative,
        "events": event_path,
        "target": module.target_identity(contract),
    }, [archive(root, name) for name in sorted(sources)]


def fixture_activation_prerequisite(
    root: Path,
    binding: dict,
    activation_path: str,
    *,
    observed_states: tuple[dict, dict] | None = None,
) -> None:
    """Bind a signed activation observation to a standalone rollback fixture."""
    activation_proof = {
        "id": "p11-activation",
        "operational_contract": activation_path,
        "attestation_public_key": keypair()[0],
    }
    activation_binding = copy.deepcopy(binding)
    activation_binding["inputs"]["config"] = "sha256:" + digest(
        (root / activation_path).read_bytes()
    )
    activation_binding["dependency_receipts"] = []
    result, artifacts = fixture_evidence(
        root, activation_proof, activation_binding, observed_states=observed_states
    )
    path = "artifacts/proof-authority/activation-prerequisite.json"
    (root / path).write_text(
        json.dumps(
            {
                "proof_id": activation_proof["id"],
                "status": "passed",
                "execution_result": result,
                "artifacts": artifacts,
            }
        )
    )
    archived = archive(root, path)
    binding["dependency_receipts"] = [
        {"proof_id": activation_proof["id"], "path": archived["path"], "sha256": archived["sha256"]}
    ]


def fixture_rollback_evidence(
    root: Path,
    *,
    activation_states: tuple[dict, dict] | None = None,
    rollback_states: tuple[dict, dict] | None = None,
) -> tuple[dict, dict, dict, list[dict]]:
    rollback_path = install_contract(root, "p11-rollback")
    activation_path = install_contract(root, "p11-activation")
    proof = {
        "id": "p11-rollback",
        "execution_mode": "operational-action",
        "operational_contract": rollback_path,
        "attestation_public_key": keypair()[0],
    }
    binding = fixture_binding(root, rollback_path, additional_sources=(activation_path,))
    fixture_activation_prerequisite(
        root, binding, activation_path, observed_states=activation_states
    )
    result, artifacts = fixture_evidence(
        root,
        proof,
        binding,
        started_at=datetime(2026, 9, 21, 0, 1, tzinfo=timezone.utc),
        observed_states=rollback_states,
    )
    return proof, binding, result, artifacts


@pytest.fixture
def evidence(tmp_path: Path):
    path = install_contract(tmp_path, "p11-deployment")
    proof = {
        "id": "p11-deployment",
        "execution_mode": "operational-action",
        "authority_state": "executable",
        "attestation_public_key": keypair()[0],
        "operational_contract": path,
        "artifact": "proof.json",
        "dependencies": [],
    }
    binding = fixture_binding(tmp_path, path)
    result, artifacts = fixture_evidence(tmp_path, proof, binding)
    return tmp_path, proof, binding, result, artifacts


@pytest.mark.parametrize(
    "proof_id,terminals,valid",
    (
        *(pytest.param(proof_id, None, True, id=proof_id) for proof_id in module.ACTIONS),
        pytest.param(
            "p11-activation",
            ("AppliedHistory", "ReconciledHistory"),
            True,
            id="p11-activation-history",
        ),
        pytest.param(
            "p11-activation", ("AppliedHistory", "Reconciled"), False, id="replay-dropped-history"
        ),
        pytest.param(
            "p11-activation", ("Applied", "ReconciledHistory"), False, id="replay-added-history"
        ),
    ),
)
def test_complete_observed_action_is_derived_as_one_action(
    tmp_path: Path, proof_id: str, terminals: tuple[str, str] | None, valid: bool
):
    if proof_id == "p11-rollback":
        proof, binding, result, artifacts = fixture_rollback_evidence(tmp_path)
    else:
        path = install_contract(tmp_path, proof_id)
        proof = {
            "id": proof_id,
            "execution_mode": "operational-action",
            "operational_contract": path,
            "attestation_public_key": keypair()[0],
        }
        binding = fixture_binding(tmp_path, path)
        observed_states = None
        if terminals is not None:
            contract = json.loads((tmp_path / path).read_text())
            pre, post = fixture_states(contract)
            post["cutover"]["publication"]["terminal"] = terminals[0]
            post["cutover"]["ack_replay"]["terminal"] = terminals[1]
            observed_states = (pre, post)
        result, artifacts = fixture_evidence(
            tmp_path, proof, binding, observed_states=observed_states
        )
    if not valid:
        with pytest.raises(ValueError, match="ACK replay terminal family differs"):
            module.derive_operational_result(tmp_path, proof, result, artifacts, binding)
        return
    assert (
        module.derive_operational_result(tmp_path, proof, result, artifacts, binding)
        == module.PASSED_ACTION_COUNTS
    )


@pytest.mark.parametrize(
    "field", ("selection_sha256", "source_cut_sha256", "history_high_water_sha256")
)
def test_rollback_refuses_activation_receipt_with_another_original_baseline(tmp_path, field):
    path = install_contract(tmp_path, "p11-activation")
    contract = json.loads((tmp_path / path).read_text())
    pre, post = fixture_states(contract)
    pre["cutover"][field] = "0" * 64
    if field == "selection_sha256":
        post["cutover"]["publication"]["before_selection_sha256"] = "0" * 64
    else:
        post["cutover"][field] = "0" * 64
    proof, binding, result, artifacts = fixture_rollback_evidence(
        tmp_path, activation_states=(pre, post)
    )
    with pytest.raises(ValueError, match="approved precommit baseline"):
        module.derive_operational_result(tmp_path, proof, result, artifacts, binding)


@pytest.mark.parametrize(
    "run_id",
    ("0" * 32, digest(b"p11-rollback")[:32]),
    ids=("foreign-activation", "reused-rollback"),
)
def test_rollback_refuses_unbound_or_reused_precommit_run(tmp_path, run_id):
    path = install_contract(tmp_path, "p11-rollback")
    contract = json.loads((tmp_path / path).read_text())
    pre, post = fixture_states(contract)
    field = "run_id" if run_id == digest(b"p11-rollback")[:32] else "activation_run_id"
    pre["precommit_restore"][field] = run_id
    proof, binding, result, artifacts = fixture_rollback_evidence(
        tmp_path, rollback_states=(pre, post)
    )
    with pytest.raises(ValueError, match="precommit recovery run"):
        module.derive_operational_result(tmp_path, proof, result, artifacts, binding)


@pytest.mark.parametrize(
    "field,value",
    (
        ("kind", "pytest"),
        ("schema_version", True),
        ("contract", "caller-written.json"),
        ("events", "missing.json"),
    ),
)
def test_result_cannot_substitute_its_mode_or_registry_contract(evidence, field, value):
    root, proof, binding, result, artifacts = evidence
    result[field] = value
    with pytest.raises(ValueError):
        module.derive_operational_result(root, proof, result, artifacts, binding)


@pytest.mark.parametrize(
    "change",
    (
        "missing-post",
        "phase-order",
        "exit-bool",
        "overlap",
        "wrong-target",
        "wrong-nonce",
        "raw-digest",
        "observer-gold",
        "different-source",
        "no-transition",
        "wrong-binary",
    ),
)
def test_partial_replayed_or_fabricated_success_is_refused(evidence, change):
    root, proof, binding, result, artifacts = evidence
    record_path = root / result["events"]
    record = json.loads(record_path.read_text())
    step = record["steps"][2]
    if change == "missing-post":
        record["steps"].pop()
    elif change == "phase-order":
        record["steps"].reverse()
    elif change == "overlap":
        step["started_at"] = record["steps"][0]["started_at"]
    elif change == "different-source":
        record["binding"] = copy.deepcopy(binding)
        record["binding"]["source"]["head"] = "c" * 40
    else:
        if change in {"exit-bool", "raw-digest"}:
            path = step["execution"]
            value = json.loads((root / path).read_text())
            if change == "exit-bool":
                value["command"]["exit_code"] = False
            else:
                value["raw"][0]["sha256"] = "0" * 64
        elif change == "observer-gold":
            path = step["request"]
            value = json.loads((root / path).read_text())
            value["expected"] = {"success": True}
        else:
            path = step["stdout"]
            value = json.loads((root / path).read_text())
            if change == "wrong-target":
                value["target"]["state_root"] = "/another/root"
            elif change == "wrong-nonce":
                value["run_id"] = "0" * 32
            elif change == "wrong-binary":
                value["observed"]["daemon_sha256"] = "0" * 64
            else:
                pre = json.loads((root / record["steps"][0]["stdout"]).read_text())
                value["observed"] = pre["observed"]
        (root / path).write_text(json.dumps(value))
        if path == step["stdout"]:
            execution_path = root / step["execution"]
            execution = json.loads(execution_path.read_text())
            execution["raw"][0].update(
                sha256="sha256:" + digest((root / path).read_bytes()),
                bytes=len((root / path).read_bytes()),
            )
            execution_path.write_text(json.dumps(execution))
        artifacts[:] = [archive(root, item["source_path"]) for item in artifacts]
    record_path.write_text(json.dumps(record))
    artifacts[:] = [archive(root, item["source_path"]) for item in artifacts]
    with pytest.raises(ValueError):
        module.derive_operational_result(root, proof, result, artifacts, binding)


@pytest.mark.parametrize(
    "key,value",
    (
        ("root_incarnation", "backup-incarnation"),
        ("root_incarnation", "live-before"),
        ("data_sha256", "0" * 64),
        ("sequence_high_water", 42),
        ("daemon_sha256", "0" * 64),
    ),
)
def test_restore_forward_preserves_backup_and_rotates_incarnation(tmp_path, key, value):
    path = install_contract(tmp_path, "p11-rollback")
    contract = json.loads((tmp_path / path).read_text())
    pre, post = fixture_states(contract)
    post[key] = value
    with pytest.raises(ValueError):
        module.validate_transition(contract, pre, post)


@pytest.mark.parametrize("proof_id", tuple(module.ACTIONS))
def test_legacy_v1_operational_contract_cannot_be_promoted(tmp_path, proof_id):
    path = install_contract(tmp_path, proof_id)
    contract = json.loads((tmp_path / path).read_text())
    contract["schema_version"] = 1
    proof = {
        "id": proof_id,
        "attestation_public_key": keypair()[0],
    }
    with pytest.raises(ValueError, match="schema"):
        module.validate_contract(tmp_path, proof, json.dumps(contract).encode())


@pytest.mark.parametrize(
    "phase,field,value",
    (
        ("pre", "writer_fenced", False),
        ("pre", "pending_required", 1),
        ("pre", "undelivered_outbox", 1),
        ("post", "selection_sha256", "0" * 64),
        ("post", "source_cut_sha256", "0" * 64),
        ("post", "history_high_water_sha256", "0" * 64),
        ("post", "q_pid", 101),
    ),
)
def test_activation_requires_fenced_and_continuous_cutover_observation(
    tmp_path, phase, field, value
):
    path = install_contract(tmp_path, "p11-activation")
    contract = json.loads((tmp_path / path).read_text())
    pre, post = fixture_states(contract)
    (pre if phase == "pre" else post)["cutover"][field] = value
    with pytest.raises(ValueError, match="cutover|Source|History|selection|fenc|pending|outbox"):
        module.validate_transition(contract, pre, post)


@pytest.mark.parametrize(
    "field,value",
    (
        ("operation_id", "other-operation"),
        ("terminal", "Reconciled"),
        pytest.param("terminal", "ReconciledHistory", id="reconciled-history-in-publication"),
        ("before_selection_sha256", "0" * 64),
        ("after_selection_sha256", "0" * 64),
        ("selection_cas_count", 2),
    ),
)
def test_activation_requires_one_applied_selection_cas(tmp_path, field, value):
    path = install_contract(tmp_path, "p11-activation")
    contract = json.loads((tmp_path / path).read_text())
    pre, post = fixture_states(contract)
    post["cutover"]["publication"][field] = value
    with pytest.raises(ValueError, match="cutover|selection|CAS|operation"):
        module.validate_transition(contract, pre, post)


@pytest.mark.parametrize(
    "field,value",
    (
        ("operation_id", "other-operation"),
        ("terminal", "Applied"),
        pytest.param("terminal", "AppliedHistory", id="applied-history-in-ack-replay"),
        ("ack_lost", False),
        ("selection_sha256", "0" * 64),
        ("additional_selection_cas_count", 1),
    ),
)
def test_activation_ack_replay_requires_same_selection_and_zero_extra_cas(tmp_path, field, value):
    path = install_contract(tmp_path, "p11-activation")
    contract = json.loads((tmp_path / path).read_text())
    pre, post = fixture_states(contract)
    post["cutover"]["ack_replay"][field] = value
    with pytest.raises(ValueError, match="cutover|ACK|selection|CAS|operation"):
        module.validate_transition(contract, pre, post)


@pytest.mark.parametrize(
    "phase,field,value",
    (
        ("pre", "durable_commits_since_activation", 0),
        ("restore", "durable_commits_since_activation", 1),
        ("restore", "mode", "RollbackLegacy"),
        ("restore", "selection_sha256", "0" * 64),
        ("restore", "source_cut_sha256", "0" * 64),
        ("restore", "history_high_water_sha256", "0" * 64),
        ("restore", "run_id", digest(b"p11-activation")[:32]),
        ("restore", "exit_code", 1),
        ("restore", "exit_code", True),
    ),
)
def test_restore_forward_requires_precommit_restore_and_postcommit_branch(
    tmp_path, phase, field, value
):
    path = install_contract(tmp_path, "p11-rollback")
    contract = json.loads((tmp_path / path).read_text())
    pre, post = fixture_states(contract)
    if phase == "pre":
        pre[field] = value
    else:
        pre["precommit_restore"][field] = value
    with pytest.raises(ValueError, match="durable|restore|Source|History|selection|run|exit"):
        module.validate_transition(contract, pre, post)


def test_restore_forward_refuses_legacy_postcommit_projection(tmp_path):
    path = install_contract(tmp_path, "p11-rollback")
    contract = json.loads((tmp_path / path).read_text())
    pre, _ = fixture_states(contract)
    del pre["precommit_restore"]
    event = {
        "schema_version": 1,
        "proof_id": contract["proof_id"],
        "run_id": "0" * 32,
        "phase": "pre",
        "target": contract["target"],
        "observed": pre,
    }
    with pytest.raises(ValueError, match="observed state fields differ"):
        module._observed(json.dumps(event).encode(), contract, event["run_id"], "pre")


def test_restore_forward_accepts_approved_equivalent_precommit_restore(tmp_path):
    path = install_contract(tmp_path, "p11-rollback")
    contract = json.loads((tmp_path / path).read_text())
    contract["expected"]["precommit_restore"]["mode"] = "approved-equivalent"
    pre, post = fixture_states(contract)
    module.validate_transition(contract, pre, post)


def test_observer_cannot_be_the_action_producer(evidence):
    root, proof, _, result, _ = evidence
    contract = json.loads((root / result["contract"]).read_text())
    contract["actors"]["pre"] = contract["actors"]["action"]
    with pytest.raises(ValueError, match="independent"):
        module.validate_contract(root, proof, json.dumps(contract).encode())


@pytest.mark.parametrize("phase_index", (0, 2), ids=("pre", "post"))
def test_archived_observer_cannot_reuse_action_bytes(evidence, phase_index):
    root, proof, binding, result, artifacts = evidence
    record_path = root / result["events"]
    record = json.loads(record_path.read_text())
    step = record["steps"][phase_index]
    action = next(item for item in artifacts if item["source_path"] == record["steps"][1]["owner"])
    step["owner_sha256"] = action["sha256"]
    record_path.write_text(json.dumps(record))
    replacements = {
        step["owner"]: dict(action, source_path=step["owner"]),
        result["events"]: archive(root, result["events"]),
    }
    artifacts = [replacements.get(item["source_path"], item) for item in artifacts]
    with pytest.raises(ValueError, match="independent"):
        module.derive_operational_result(root, proof, result, artifacts, binding)


@pytest.mark.parametrize("source", ("contract", "actor"))
def test_archive_code_must_match_the_claimed_commit(evidence, source):
    root, proof, binding, result, artifacts = evidence
    contract_path = result["contract"]
    record_path = root / result["events"]
    record = json.loads(record_path.read_text())
    if source == "contract":
        path = contract_path
        (root / path).write_bytes((root / path).read_bytes() + b"\n")
        record["contract_sha256"] = digest((root / path).read_bytes())
    else:
        step = record["steps"][2]
        path = step["owner"]
        (root / path).write_bytes(b"# different independent observer\n")
        step["owner_sha256"] = digest((root / path).read_bytes())
    record_path.write_text(json.dumps(record))
    artifacts = [
        archive(root, item["source_path"])
        if item["source_path"] in {path, result["events"]}
        else item
        for item in artifacts
    ]
    with pytest.raises(ValueError, match="committed operational source"):
        module.derive_operational_result(root, proof, result, artifacts, binding)


def test_archive_replays_from_a_different_checkout(evidence, tmp_path):
    root, proof, binding, result, artifacts = evidence
    replay = tmp_path.parent / (tmp_path.name + "-replay")
    shutil.copytree(root, replay)
    assert (
        module.derive_operational_result(replay, proof, result, artifacts, binding)
        == module.PASSED_ACTION_COUNTS
    )


@pytest.mark.parametrize("change", ("extra-file", "absolute-request"))
def test_archive_covers_only_canonical_execution_sources(evidence, change):
    root, proof, binding, result, artifacts = evidence
    if change == "extra-file":
        path = "unrelated.py"
        (root / path).write_bytes(b"# unrelated source\n")
        artifacts.append(archive(root, path))
    else:
        record_path = root / result["events"]
        record = json.loads(record_path.read_text())
        step = record["steps"][0]
        relative = step["request"]
        step["request"] = str(root / relative)
        record_path.write_text(json.dumps(record))
        for index, item in enumerate(artifacts):
            if item["source_path"] == relative:
                artifacts[index] = {**item, "source_path": step["request"]}
            elif item["source_path"] == result["events"]:
                artifacts[index] = archive(root, result["events"])
    with pytest.raises(ValueError, match="unreferenced|canonical repo-relative"):
        module.derive_operational_result(root, proof, result, artifacts, binding)


@pytest.mark.parametrize(
    "field,path",
    (
        ("binary_path", "/"),
        ("binary_path", "//opt/quanta/bin/searchd"),
        ("binary_path", "/opt/quanta/./bin/searchd"),
        ("binary_path", "/opt/quanta/bin/searchd/"),
        ("binary_path", "/var/lib/quanta/state/bin/searchd"),
        ("config_path", "/opt/quanta/bin"),
        ("state_root", "/etc/quanta"),
        ("state_root", "/opt/quanta/bin/searchd"),
    ),
)
def test_operational_target_refuses_broad_aliasing_or_overlapping_paths(evidence, field, path):
    root, proof, _, result, _ = evidence
    contract = json.loads((root / result["contract"]).read_text())
    contract["target"][field] = path
    with pytest.raises(ValueError, match="target paths|paths must not overlap"):
        module.validate_contract(root, proof, json.dumps(contract).encode())


@pytest.mark.parametrize("aliased", [False, True], ids=["direct", "symlink"])
def test_overlapping_target_refuses_before_host_probe_or_actor(evidence, monkeypatch, aliased):
    root, proof, binding, result, _ = evidence
    contract_path = root / result["contract"]
    contract = json.loads(contract_path.read_text())
    if aliased:
        state = root / "state"
        state.mkdir()
        binary_directory = root / "bin"
        binary_directory.symlink_to(state, target_is_directory=True)
        contract["target"]["state_root"] = str(state)
        contract["target"]["binary_path"] = str(binary_directory / "searchd")
    else:
        contract["target"]["binary_path"] = contract["target"]["state_root"] + "/searchd"
    contract_path.write_text(json.dumps(contract))
    monkeypatch.setattr(
        module, "observed_host_identity", lambda: pytest.fail("host probed before validation")
    )
    monkeypatch.setattr(module, "execute", lambda *a, **k: pytest.fail("actor executed"))
    output = root / "raw-overlapping-target"
    with pytest.raises(ValueError, match="paths must not overlap"):
        run_fixture_action(
            root, proof, binding, output, paired_checkout=root / "pair", before_action=lambda: None
        )
    assert not output.exists()


def test_staged_action_refuses_before_output_or_process(evidence, monkeypatch):
    root, proof, binding, _, _ = evidence
    proof["authority_state"] = "staged"
    monkeypatch.setattr(module, "execute", lambda *a, **k: pytest.fail("staged action executed"))
    output = root / "new-output"
    with pytest.raises(ValueError, match="staged"):
        run_fixture_action(
            root, proof, binding, output, paired_checkout=root / "pair", before_action=lambda: None
        )
    assert not output.exists()


def test_run_refuses_symlinked_raw_parent(evidence, monkeypatch):
    root, proof, binding, _, _ = evidence
    destination = root / "destination"
    destination.mkdir()
    link = root / "linked-parent"
    link.symlink_to(destination, target_is_directory=True)
    monkeypatch.setattr(module, "observed_host_identity", lambda: binding["host_identity_digest"])
    monkeypatch.setattr(module, "_check_source_binding", lambda *a: None)
    monkeypatch.setattr(module, "execute", lambda *a, **k: pytest.fail("actor invoked"))
    with pytest.raises(ValueError, match="canonical repository-relative"):
        run_fixture_action(
            root,
            proof,
            binding,
            link / "raw",
            paired_checkout=root / "pair",
            before_action=lambda: None,
        )
    assert not (destination / "raw").exists()


def test_run_refuses_raw_output_that_would_dirty_the_release_source(evidence, monkeypatch):
    root, proof, binding, _, _ = evidence
    proof["artifact"] = "artifacts/proof-authority/p11-deployment.json"
    output = root / "unmanaged" / "raw"
    monkeypatch.setattr(module, "observed_host_identity", lambda: binding["host_identity_digest"])
    monkeypatch.setattr(module, "_check_source_binding", lambda *a: None)
    monkeypatch.setattr(module, "execute", lambda *a, **k: pytest.fail("actor invoked"))
    with pytest.raises(ValueError, match="would dirty the release source"):
        run_fixture_action(
            root, proof, binding, output, paired_checkout=root / "pair", before_action=lambda: None
        )
    assert not output.exists()


@pytest.mark.parametrize("proof_id", tuple(module.ACTIONS))
def test_actual_frontdoor_retains_staged_refusal(proof_id, monkeypatch, tmp_path, capsys):
    monkeypatch.delenv("QUANTA_PROOF_RAW_DIR", raising=False)
    monkeypatch.delenv("SEMANTICA_CHECKOUT", raising=False)
    assert cli.main([proof_id, "--output", str(tmp_path / "never")]) == 2
    assert "staged operational action" in capsys.readouterr().err
    assert not (tmp_path / "never").exists()


@pytest.mark.parametrize("prefix_initialized", (False, True))
def test_operational_issuer_uses_active_virtualenv_prefix(
    tmp_path, monkeypatch, prefix_initialized
):
    executable_dir = tmp_path / "bin"
    executable_dir.mkdir()
    (executable_dir / "pyvenv.cfg").write_text("include-system-site-packages = false\n")
    monkeypatch.setattr(sys, "executable", str(executable_dir / "python"))
    monkeypatch.setattr(
        sys, "prefix", str(executable_dir) if prefix_initialized else sys.base_prefix
    )
    requests = []

    def installed_packages(prefixes):
        requests.append(prefixes)
        return []

    monkeypatch.setattr(cli.p11_attestation.site, "getsitepackages", installed_packages)
    cli.p11_attestation.add_installed_package_paths()
    assert requests == [[str(executable_dir if prefix_initialized else tmp_path)]]


@pytest.mark.parametrize(
    "case",
    (
        "unsigned",
        "approved",
        "real-python",
        "foreign",
        "replaced",
        "edited",
        "bad-digest",
        "missing-pin",
        "unbound-helper",
    ),
)
def test_operational_launcher_withholds_signer_during_environment_preparation(tmp_path, case):
    if case not in {"unsigned", "missing-pin", "unbound-helper"} and not sys.platform.startswith(
        "linux"
    ):
        pytest.skip("signed issuer launch uses Linux descriptor execution")
    root = Path(cli.__file__).resolve().parents[2]
    launcher_path = root / "scripts/run-p11-operational-proof.sh"
    if case in {"real-python", "unbound-helper"}:
        root = tmp_path / "issuer-checkout"
        script = root / "scripts/run-p11-operational-proof.sh"
        helper = script.with_name("p11-issuer-python.sh")
        script.parent.mkdir(parents=True)
        shutil.copy2(launcher_path, script)
        shutil.copy2(launcher_path.with_name(helper.name), helper)
        commit_fixture_sources(root, [helper.relative_to(root).as_posix()])
        if case == "unbound-helper":
            with helper.open("a", encoding="utf-8") as stream:
                stream.write("# Changed after the issuer checkout was pinned.\n")
        launcher_path = script
    if case == "real-python":
        entry = root / "tools/ci/operational_proof.py"
        entry.parent.mkdir(parents=True)
        entry.write_text(
            "import os, sys\n"
            "assert sys.executable == os.environ['QIDX_FIXTURE_ISSUER']\n"
            "assert sys.prefix == os.environ['QIDX_FIXTURE_PREFIX']\n"
            "assert sys.flags.isolated and sys.flags.no_site\n"
            "assert os.environ['QUANTA_P11_SIGNER_SOCKET'] == os.environ['QIDX_FIXTURE_SIGNER']\n"
            "assert os.path.samestat(os.fstat(9), os.stat(sys.executable))\n"
            "print('pinned interpreter entered')\n"
        )
    signer = "" if case == "unsigned" else str(tmp_path / "fixture-signer")
    prepare = tmp_path / "uv"
    python = tmp_path / "issuer-python"
    foreign = tmp_path / "foreign-python"
    prepare.write_text(
        "#!/bin/sh\n"
        'test -z "${QUANTA_P11_SIGNER_SOCKET:-}${SSH_AUTH_SOCK:-}" || exit 81\n'
        'test "$1 $2 $3 $4" = "run --frozen --extra dev" || exit 82\n'
        "shift 4\n"
        'if [ "$QIDX_FIXTURE_CASE" != unsigned ]; then\n'
        '  test "$1" = --no-sync || exit 89\n'
        "  shift\n"
        "fi\n"
        'test "$1 $2 $3 $4" = "python -I -S -B" || exit 82\n'
        "test ! -e /proc/self/fd/9 || exit 87\n"
        'if [ "$QIDX_FIXTURE_CASE" = replaced ]; then\n'
        '  mv -f "$QIDX_FIXTURE_OTHER" "$QIDX_FIXTURE_ISSUER" || exit 86\n'
        'elif [ "$QIDX_FIXTURE_CASE" = edited ]; then\n'
        '  cat "$QIDX_FIXTURE_OTHER" > "$QIDX_FIXTURE_ISSUER" || exit 88\n'
        "fi\n"
        'printf "%s\\n" "$QIDX_FIXTURE_ISSUER"\n'
    )
    python.write_text(
        "#!/bin/sh\n"
        'test "${QUANTA_P11_SIGNER_SOCKET:-}" = "$QIDX_FIXTURE_SIGNER" || exit 83\n'
        'test -z "${SSH_AUTH_SOCK:-}" || exit 84\n'
        'test "$1 $2 $3 $4 $5" = "-I -S -B $QIDX_FIXTURE_PROOF p11-deployment" || exit 85\n'
        "printf '%s\\n' 'issuer entered'\n"
    )
    foreign.write_text("#!/bin/sh\nprintf '%s\\n' 'foreign interpreter entered'\n")
    for command in (prepare, python, foreign):
        command.chmod(0o700)
    approved = Path(sys.executable) if case == "real-python" else python
    environment = {
        **os.environ,
        "PATH": os.pathsep.join((str(tmp_path), os.defpath)),
        "QUANTA_P11_SIGNER_SOCKET": signer,
        "SSH_AUTH_SOCK": signer,
        "QUANTA_P11_ISSUER_PYTHON": "" if case == "missing-pin" else str(approved),
        "QUANTA_P11_ISSUER_PYTHON_SHA256": "0" * 64
        if case == "bad-digest"
        else digest(approved.read_bytes()),
        "QIDX_FIXTURE_SIGNER": signer,
        "QIDX_FIXTURE_ISSUER": str(foreign if case == "foreign" else approved),
        "QIDX_FIXTURE_OTHER": str(foreign),
        "QIDX_FIXTURE_CASE": case,
        "QIDX_FIXTURE_PREFIX": sys.prefix if sys.version_info >= (3, 14) else sys.base_prefix,
        "QIDX_FIXTURE_PROOF": str(root / "tools/ci/operational_proof.py"),
    }
    result = subprocess.run(
        [str(launcher_path), "p11-deployment"], env=environment, capture_output=True, text=True
    )
    expected = {
        "foreign": "selected a different Python interpreter",
        "replaced": "selected a different Python interpreter",
        "edited": "approved Python SHA-256 differs",
        "bad-digest": "approved Python SHA-256 differs",
        "missing-pin": "requires an approved Python path and SHA-256",
        "unbound-helper": "P11 launcher helper differs from the frozen Git blob",
    }
    if case in expected:
        assert result.returncode == 2 and result.stdout == ""
        assert expected[case] in result.stderr
    elif case == "real-python":
        assert result.returncode == 0, result.stderr
        assert result.stdout == "pinned interpreter entered\n"
    else:
        assert result.returncode == 0, result.stderr
        assert result.stdout == "issuer entered\n"


@pytest.mark.parametrize("isolated", [True, False])
def test_signed_operational_cli_isolates_signer_across_site_lifecycle(tmp_path, isolated):
    signer = str(tmp_path / "fixture-signer")
    package_dir = tmp_path / "site-packages"
    package_dir.mkdir()
    (package_dir / "p11_fixture_dependency.py").write_text("marker = 11\n")
    environment = {
        **os.environ,
        module.p11_attestation.SOCKET_ENV: signer,
        "SSH_AUTH_SOCK": signer,
    }
    probe = (
        "import atexit, os, runpy, site, sys\n"
        "get_paths = site.getsitepackages\n"
        f"site.getsitepackages = lambda prefixes=None: get_paths(prefixes) + [{str(package_dir)!r}]\n"
        "def reject_automatic_startup():\n"
        "    raise AssertionError('automatic site startup ran')\n"
        "site.main = reject_automatic_startup\n"
        "site.addsitedir = lambda *args: reject_automatic_startup()\n"
        "if sys.flags.isolated:\n"
        "    @atexit.register\n"
        "    def observe():\n"
        "        assert 'QUANTA_P11_SIGNER_SOCKET' not in os.environ\n"
        "        assert 'SSH_AUTH_SOCK' not in os.environ\n"
        "        import jsonschema, p11_fixture_dependency\n"
        "        assert p11_fixture_dependency.marker == 11\n"
        "        print('dependencies loaded with signer environment cleared')\n"
        f"runpy.run_path({cli.__file__!r}, run_name='__main__')\n"
    )
    flags = ["-I", "-S"] if isolated else ["-S"]
    completed = subprocess.run(
        [sys.executable, *flags, "-B", "-c", probe, "--help"],
        cwd=tmp_path,
        env=environment,
        capture_output=True,
        text=True,
        check=False,
    )
    if isolated:
        assert completed.returncode == 0, completed.stderr
        assert "dependencies loaded with signer environment cleared" in completed.stdout
    else:
        assert completed.returncode == 2
        assert "P11 signing requires the isolated launcher" in completed.stderr
        assert completed.stdout == ""


@pytest.mark.parametrize(
    "change",
    (
        "no-transition",
        "actor-drift",
        "target-overlap",
        "output-drift",
        "output-directory-replaced",
        "claim-root-empty",
        "claim-pre-foreign",
        "claim-action-foreign",
        "claim-post-foreign",
        "claim-action-after-rename",
        "request-parent-replaced",
        "phase-pre-replaced",
        "phase-action-replaced",
        "phase-post-replaced",
        "phase-action-record-replaced",
        "sealed-execution-record-replaced",
        "sealed-stdout-replaced",
        "signing-output-drift",
        "signing-events-drift",
        "signing-directory-replaced",
        "signature-publication-directory-replaced",
        "held-python-alias-replaced",
        "foreign-python-fd",
        "canonical",
        "ignored-output",
    ),
)
def test_real_process_orchestration_checks_independent_state(evidence, monkeypatch, change):
    import socket

    if change in {"held-python-alias-replaced", "foreign-python-fd"} and sys.platform != "linux":
        pytest.skip("held Python execution uses Linux procfs")
    monkeypatch.setattr(module.p11_attestation, "sign", sign_statement)
    root, proof, binding, _, _ = evidence
    socket_dir = root / "artifacts" / "test-agent-sockets"
    socket_dir.mkdir(parents=True)
    monkeypatch.chdir(socket_dir)
    signer_socket = str(socket_dir / "signing-agent")
    ssh_socket = str(socket_dir / "actor-agent")
    with socket.socket(socket.AF_UNIX) as signer:
        signer.bind("signing-agent")
    if change == "canonical":
        Path(ssh_socket).symlink_to(signer_socket)
    else:
        with socket.socket(socket.AF_UNIX) as ambient_agent:
            ambient_agent.bind("actor-agent")
    monkeypatch.setenv(module.p11_attestation.SOCKET_ENV, signer_socket)
    monkeypatch.setenv("SSH_AUTH_SOCK", ssh_socket)
    if change == "canonical":
        monkeypatch.delenv(module.p11_attestation.SOCKET_ENV)

        def sign_with_captured_socket(key, proof_id, statement, *, socket):
            assert socket == signer_socket
            return sign_statement(key, proof_id, statement)

        monkeypatch.setattr(module.p11_attestation, "sign", sign_with_captured_socket)
    contract_path = root / proof["operational_contract"]
    contract = json.loads(contract_path.read_text())
    if change == "target-overlap":
        state_root = root / "target-state"
        state_root.mkdir()
        binary_directory = root / "target-bin"
        contract["target"]["binary_path"] = str(binary_directory / "searchd")
        contract["target"]["state_root"] = str(state_root)
        contract_path.write_text(json.dumps(contract))
        binding = fixture_binding(root, proof["operational_contract"])

    def before_action():
        if change == "target-overlap":
            binary_directory.symlink_to(state_root, target_is_directory=True)
        if change == "output-directory-replaced":
            replace_output_directory()

    pre, post = fixture_states(contract)
    state = root / "observed-state.json"
    state.write_text(json.dumps(post if change == "no-transition" else pre))
    proof["artifact"] = "artifacts/proof-authority/p11-deployment.json"
    if change == "ignored-output":
        (root / ".git/info/exclude").write_text("/ignored-proof-output/\n")
        output = root / "ignored-proof-output" / "raw"
    else:
        output = root / "artifacts/proof-authority/raw-actual-fixture"

    claim_destination = None
    staged_stat = None
    foreign_stat = None
    if change.startswith("claim-"):
        _, phase, _ = change.split("-", 2)
        claim_destination = output if phase == "root" else output / phase
        rename_create_only = launcher._rename_create_only

        def contend_for_final_name(parent_fd, source, destination):
            nonlocal foreign_stat, staged_stat
            if destination != claim_destination.name:
                return rename_create_only(parent_fd, source, destination)
            assert os.path.samestat(os.fstat(parent_fd), claim_destination.parent.stat())
            assert source != destination
            staged_stat = os.stat(source, dir_fd=parent_fd, follow_symlinks=False)
            if change == "claim-action-after-rename":
                rename_create_only(parent_fd, source, destination)
                claim_destination.rename(claim_destination.with_name("action-held"))
            claim_destination.mkdir()
            foreign_stat = claim_destination.stat()
            if change != "claim-root-empty":
                (claim_destination / "sentinel").write_bytes(b"foreign original")
            if change != "claim-action-after-rename":
                rename_create_only(parent_fd, source, destination)

        monkeypatch.setattr(launcher, "_rename_create_only", contend_for_final_name)

    def replace_output_directory():
        original = output.rename(output.with_name("raw-before-replacement"))
        shutil.copytree(original, output)

    if change == "request-parent-replaced":
        publish = module._publish_output_once

        def replace_before_request(root, relative, parent, raw):
            if relative.name == "pre.request.json":
                replace_output_directory()
                (output / "sentinel").write_bytes(b"foreign")
            publish(root, relative, parent, raw)

        monkeypatch.setattr(module, "_publish_output_once", replace_before_request)

    replaced_phase = change.split("-")[1] if change.startswith("phase-") else None
    replaced_artifact = {
        "sealed-execution-record-replaced": "execution.json",
        "sealed-stdout-replaced": "stdout",
    }.get(change)
    if replaced_artifact is not None:
        real_execute = module.execute

        def replace_sealed_output(*args, log_dir, **kwargs):
            result = real_execute(*args, log_dir=log_dir, **kwargs)
            artifact = log_dir / replaced_artifact
            original = artifact.rename(log_dir / f"{replaced_artifact}.held")
            artifact.write_bytes(original.read_bytes())
            return result

        monkeypatch.setattr(module, "execute", replace_sealed_output)
    if replaced_phase is not None:
        from tools.benchmark import producer_execution

        real_execute = module.execute
        execute_owned = producer_execution._execute_owned

        def swap_phase(log_dir):
            log_dir.rename(log_dir.with_name(log_dir.name + "-held"))
            log_dir.mkdir()
            (log_dir / "sentinel").write_bytes(b"foreign")

        def execute_with_swap(*args, log_dir, **kwargs):
            if log_dir.name != replaced_phase:
                return real_execute(*args, log_dir=log_dir, **kwargs)
            if change != "phase-action-record-replaced":
                swap_phase(log_dir)
                return real_execute(*args, log_dir=log_dir, **kwargs)

            def swap_after_process(*args, **kwargs):
                result = execute_owned(*args, **kwargs)
                swap_phase(log_dir)
                return result

            with monkeypatch.context() as fault:
                fault.setattr(producer_execution, "_execute_owned", swap_after_process)
                return real_execute(*args, log_dir=log_dir, **kwargs)

        monkeypatch.setattr(module, "execute", execute_with_swap)

    signing_drift = {
        "signing-output-drift": output / "pre/stdout",
        "signing-events-drift": output / "events.json",
    }.get(change)
    signing_directory_replaced = change == "signing-directory-replaced"
    publication_directory_replaced = change == "signature-publication-directory-replaced"
    signature_ready = False
    if publication_directory_replaced:
        require_parent = module._require_output_parent_identity

        def check_then_replace(*args):
            nonlocal signature_ready
            require_parent(*args)
            if signature_ready:
                signature_ready = False
                replace_output_directory()

        monkeypatch.setattr(module, "_require_output_parent_identity", check_then_replace)
    if signing_drift is not None or signing_directory_replaced or publication_directory_replaced:

        def sign_then_change(key, proof_id, statement):
            nonlocal signature_ready
            signature = sign_statement(key, proof_id, statement)
            if statement != b"P11 signing preflight":
                if signing_directory_replaced:
                    replace_output_directory()
                elif signing_drift is not None:
                    signing_drift.write_bytes(b"changed during signing")
                else:
                    signature_ready = True
            return signature

        monkeypatch.setattr(module.p11_attestation, "sign", sign_then_change)
    observer = (
        "import json,os,sys,pathlib\n"
        "assert 'QUANTA_P11_SIGNER_SOCKET' not in os.environ\n"
        f"assert os.environ.get('SSH_AUTH_SOCK') == {(None if change == 'canonical' else ssh_socket)!r}\n"
        "request=json.loads(pathlib.Path(sys.argv[2]).read_text())\n"
        f"request['observed']=json.loads(pathlib.Path({str(state)!r}).read_text())\n"
        "print(json.dumps(request))\n"
    )
    action = (
        "import json,sys,pathlib\n"
        "request=json.loads(pathlib.Path(sys.argv[2]).read_text())\n"
        "request.pop('expected')\n"
        "request['observed']={'action':'deployment','completed':True}\n"
    )
    if change != "no-transition":
        action += f"pathlib.Path({str(state)!r}).write_text({json.dumps(post)!r})\n"
    if change == "actor-drift":
        action += f"pathlib.Path({str(root / contract['actors']['post'])!r}).write_text('# changed observer')\n"
    if change == "output-drift":
        action += f"pathlib.Path({str(output / 'pre/stdout')!r}).write_text('changed pre-state')\n"
    action += "print(json.dumps(request))\n"
    for phase in ("pre", "post"):
        (root / contract["actors"][phase]).write_text(observer)
    (root / contract["actors"]["action"]).write_text(action)
    binding["source"]["head"] = commit_fixture_sources(root, list(contract["actors"].values()))
    monkeypatch.setattr(module, "observed_host_identity", lambda: binding["host_identity_digest"])
    monkeypatch.setattr(module, "_check_source_binding", lambda *a: None)
    if change in {"held-python-alias-replaced", "foreign-python-fd"}:
        interpreter = Path(sys.executable).resolve(strict=True)
        selected = root.parent / "selected-python"
        selected.symlink_to(interpreter)
        foreign = root.parent / "foreign-python"
        foreign.write_bytes(b"#!/bin/sh\nexit 73\n")
        foreign.chmod(0o700)
        monkeypatch.setattr(sys, "executable", str(selected))
        execute = module.execute

        def replace_python_after_final_check(*args, log_dir, before_launch, **kwargs):
            def check_then_replace():
                before_launch()
                if log_dir.name == "pre":
                    selected.unlink()
                    selected.symlink_to(foreign)

            return execute(*args, log_dir=log_dir, before_launch=check_then_replace, **kwargs)

        monkeypatch.setattr(module, "execute", replace_python_after_final_check)
        fd_source = foreign if change == "foreign-python-fd" else interpreter
        with fd_source.open("rb") as held:
            options = {
                "paired_checkout": root / "pair",
                "before_action": before_action,
                "python_fd": held.fileno(),
            }
            if change == "foreign-python-fd":
                with pytest.raises(
                    ValueError, match="descriptor differs from the running interpreter"
                ):
                    run_fixture_action(root, proof, binding, output, **options)
                assert selected.resolve() == interpreter
                assert json.loads(state.read_text()) == pre
                assert not (output / "action").exists()
                assert not (output / "events.json.sig").exists()
                return
            result, sources = run_fixture_action(root, proof, binding, output, **options)
        assert selected.resolve() == foreign
        assert foreign.read_bytes() == b"#!/bin/sh\nexit 73\n"
        events = json.loads((output / "events.json").read_text())
        assert [step["phase"] for step in events["steps"]] == ["pre", "action", "post"]
        assert all(step["argv"][0] == str(selected) for step in events["steps"])
        assert (
            module.derive_operational_result(
                root, proof, result, [archive(root, source) for source in sources], binding
            )
            == module.PASSED_ACTION_COUNTS
        )
        return
    if claim_destination is not None:
        error = (
            "output parent changed"
            if change == "claim-action-after-rename"
            else "cannot claim fresh output directory"
        )
        with pytest.raises(ValueError, match=error):
            run_fixture_action(
                root,
                proof,
                binding,
                output,
                paired_checkout=root / "pair",
                before_action=before_action,
            )
        assert foreign_stat is not None and staged_stat is not None
        assert os.path.samestat(claim_destination.stat(), foreign_stat)
        assert not os.path.samestat(claim_destination.stat(), staged_stat)
        foreign = {item.name: item.read_bytes() for item in claim_destination.iterdir()}
        assert foreign == (
            {} if change == "claim-root-empty" else {"sentinel": b"foreign original"}
        )
        assert list(claim_destination.parent.glob(".proof-output-*")) == []
        if change == "claim-action-after-rename":
            held = claim_destination.with_name("action-held")
            assert os.path.samestat(held.stat(), staged_stat)
            assert list(held.iterdir()) == []
        assert json.loads(state.read_text()) == (post if change == "claim-post-foreign" else pre)
        assert not (output / "events.json.sig").exists()
        return
    if replaced_artifact is not None:
        with pytest.raises(
            ValueError, match=f"operational output custody changed: .*{replaced_artifact}"
        ):
            run_fixture_action(
                root,
                proof,
                binding,
                output,
                paired_checkout=root / "pair",
                before_action=before_action,
            )
        replacement = output / "pre" / replaced_artifact
        original = replacement.with_name(f"{replaced_artifact}.held")
        assert original.read_bytes() == replacement.read_bytes()
        assert not os.path.samestat(original.stat(), replacement.stat())
        assert json.loads(state.read_text()) == pre
        assert not (output / "action").exists()
        assert not (output / "events.json.sig").exists()
        return
    if replaced_phase is not None or change == "request-parent-replaced":
        with pytest.raises(ValueError, match="output parent changed"):
            run_fixture_action(
                root,
                proof,
                binding,
                output,
                paired_checkout=root / "pair",
                before_action=before_action,
            )
        foreign = output / replaced_phase if replaced_phase is not None else output
        assert {path.name: path.read_bytes() for path in foreign.iterdir()} == {
            "sentinel": b"foreign"
        }
        assert not (output / "events.json.sig").exists()
        if change == "request-parent-replaced":
            assert not (output.with_name("raw-before-replacement") / "pre.request.json").exists()
        elif change == "phase-action-record-replaced":
            assert (output / "action-held/stdout").read_bytes()
            assert not (output / "action-held/execution.json").exists()
        else:
            assert list((output / f"{replaced_phase}-held").iterdir()) == []
        assert json.loads(state.read_text()) == (
            post if replaced_phase == "post" or change == "phase-action-record-replaced" else pre
        )
        return
    if (
        change
        in {
            "no-transition",
            "actor-drift",
            "output-drift",
            "target-overlap",
            "output-directory-replaced",
            "signing-directory-replaced",
            "signature-publication-directory-replaced",
        }
        or signing_drift is not None
    ):
        expected_error = (
            "output parent changed during publication"
            if change
            in {
                "output-directory-replaced",
                "signing-directory-replaced",
                "signature-publication-directory-replaced",
            }
            else "transition|changed during|output custody changed|paths must not overlap"
        )
        with pytest.raises(ValueError, match=expected_error):
            run_fixture_action(
                root,
                proof,
                binding,
                output,
                paired_checkout=root / "pair",
                before_action=before_action,
            )
        assert (output / "events.json").exists() == (
            signing_drift is not None
            or signing_directory_replaced
            or publication_directory_replaced
        )
        assert not (output / "events.json.sig").exists()
        if (
            change == "output-directory-replaced"
            or signing_directory_replaced
            or publication_directory_replaced
        ):
            assert not (output.with_name("raw-before-replacement") / "events.json.sig").exists()
        if change in {"target-overlap", "output-directory-replaced"}:
            assert json.loads(state.read_text()) == pre
            assert not (output / "action/execution.json").exists()
    else:
        result, sources = run_fixture_action(
            root,
            proof,
            binding,
            output,
            paired_checkout=root / "pair",
            before_action=lambda: None,
            signer_socket=signer_socket if change == "canonical" else None,
        )
        artifacts = [archive(root, source) for source in sources]
        assert (
            module.derive_operational_result(root, proof, result, artifacts, binding)
            == module.PASSED_ACTION_COUNTS
        )


@pytest.mark.parametrize(
    "proof_id,change",
    [
        ("p11-deployment", "already-achieved"),
        ("p11-activation", "already-achieved"),
        ("p11-rollback", "zero-durable-commits"),
        ("p11-rollback", "foreign-activation-run"),
        *[
            (proof_id, key)
            for proof_id in ("p11-activation", "p11-rollback")
            for key in sorted(module.BASE_STATE)
        ],
    ],
)
def test_inadmissible_pre_state_never_invokes_action(tmp_path, monkeypatch, proof_id, change):
    monkeypatch.setattr(module.p11_attestation, "sign", sign_statement)
    path = install_contract(tmp_path, proof_id)
    contract = json.loads((tmp_path / path).read_text())
    binding = fixture_binding(tmp_path, path)
    proof = {
        "id": proof_id,
        "execution_mode": "operational-action",
        "authority_state": "executable",
        "attestation_public_key": keypair()[0],
        "operational_contract": path,
        "artifact": "proof.json",
        "dependencies": [],
    }
    pre, post = fixture_states(contract)
    if change == "already-achieved":
        if proof_id == "p11-activation":
            pre["generation"] = post["generation"]
            pre["query_result_sha256"] = post["query_result_sha256"]
        else:
            pre = post
    elif change == "zero-durable-commits":
        pre["durable_commits_since_activation"] = 0
    elif change == "foreign-activation-run":
        pre["precommit_restore"]["activation_run_id"] = "0" * 32
    else:
        pre[change] = "0" * 64 if change.endswith("sha256") else "wrong-format"
    state = tmp_path / "live-state.json"
    state.write_text(json.dumps(pre))
    marker = tmp_path / "action-executed"
    observer = (
        "import json,sys,pathlib\n"
        "request=json.loads(pathlib.Path(sys.argv[2]).read_text())\n"
        f"request['observed']=json.loads(pathlib.Path({str(state)!r}).read_text())\n"
        "print(json.dumps(request))\n"
    )
    for phase in ("pre", "post"):
        (tmp_path / contract["actors"][phase]).write_text(observer)
    (tmp_path / contract["actors"]["action"]).write_text(
        f"import pathlib\npathlib.Path({str(marker)!r}).touch()\n"
    )
    binding["source"]["head"] = commit_fixture_sources(tmp_path, list(contract["actors"].values()))
    monkeypatch.setattr(module, "observed_host_identity", lambda: binding["host_identity_digest"])
    monkeypatch.setattr(module, "_check_source_binding", lambda *a: None)
    if proof_id == "p11-rollback":
        # This case owns the live precondition, not the archived prerequisite.
        monkeypatch.setattr(
            module, "_restore_activation_run", lambda *a: digest(b"p11-activation")[:32]
        )
    output = tmp_path / "raw-inadmissible-pre"
    with pytest.raises(
        ValueError, match="transition|pre-state|durable commit|precommit recovery run"
    ):
        run_fixture_action(
            tmp_path,
            proof,
            binding,
            output,
            paired_checkout=tmp_path / "pair",
            before_action=lambda: pytest.fail("inadmissible pre-state reached action hook"),
        )
    assert not marker.exists()
    assert not (output / "action").exists()
    assert not (output / "events.json").exists()


@pytest.mark.parametrize(
    "field",
    ("state_root", "binary_path", "config_path", "config_sha256", "release_manifest_sha256", None),
)
def test_frontdoor_checks_target_and_holds_proof_lock_through_publication(
    tmp_path, monkeypatch, capsys, field
):
    path = install_contract(tmp_path, "p11-activation")
    contract = json.loads((tmp_path / path).read_text())
    fixture_binding(tmp_path, path)
    proof = {
        "id": "p11-activation",
        "authority_state": "executable",
        "artifact": "artifacts/activation.json",
        "artifact_schema": "schema.json",
        "paired_repository": "pair",
        "paired_dependency_lock": "Cargo.lock",
        "attestation_public_key": keypair()[0],
        "operational_contract": path,
    }
    predecessor = {"id": "p11-deployment"}
    target = module.target_identity(contract)
    if field is not None:
        target[field] = "different-target"
    payload = {
        "proof_id": predecessor["id"],
        "daemon_binary": {"path": "binary", "sha256": "1" * 64},
        "environment": {
            "toolchain": "fixture",
            "features": [],
            "os": "linux",
            "host": {"identity_digest": contract["target"]["host_identity_digest"]},
        },
        "execution_result": {"kind": "operational", "target": target},
    }
    (tmp_path / "schema.json").write_text("{}")
    checker, writer = module._checker(), module._writer()
    monkeypatch.setattr(cli, "ROOT", tmp_path)
    monkeypatch.setattr(checker, "_read_toml", lambda *a: {"proofs": [proof, predecessor]})
    monkeypatch.setattr(checker, "check_registry", lambda *a, **k: [])
    monkeypatch.setattr(checker, "proof_source_snapshot", lambda *a, **k: {})
    monkeypatch.setattr(checker, "paired_source_snapshot", lambda *a, **k: {})
    monkeypatch.setattr(checker, "_payload_json", lambda *a, **k: payload)
    monkeypatch.setattr(checker, "check_manifest", lambda *a, **k: [])
    monkeypatch.setattr(module, "observed_host_environment", lambda: {})
    monkeypatch.setattr(writer, "_host_environment", lambda _: payload["environment"])
    monkeypatch.setattr(
        writer,
        "_resolve_dependencies",
        lambda *a: [{"proof_id": predecessor["id"], "path": "prior.json"}],
    )
    output = tmp_path / "never"
    lock_path = proof_lock_path(tmp_path)
    lock_path.touch()
    observations = []
    supplier_fd = None

    @contextmanager
    def hold_supplier_python(fd):
        nonlocal supplier_fd
        supplier_fd = fd
        try:
            yield
        finally:
            supplier_fd = None

    def observe_lock(phase):
        directory_fd = os.open(tmp_path, os.O_RDONLY | os.O_DIRECTORY)
        try:
            with pytest.raises(BlockingIOError):
                fcntl.flock(directory_fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        finally:
            os.close(directory_fd)
        with lock_path.open("rb") as attempt:
            with pytest.raises(BlockingIOError):
                fcntl.flock(attempt.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        observations.append(phase)

    def observe_fixture_action(*args, **kwargs):
        assert field is None, "action invoked after prerequisite target drift"
        assert supplier_fd == kwargs["python_fd"] == 9
        lease = kwargs["proof_lock"]
        assert os.path.samestat(os.fstat(lease.lock_fd), lock_path.stat())
        output.mkdir()
        output_fd = os.open(output, os.O_RDONLY | os.O_DIRECTORY)
        try:
            kwargs["before_action"](output_fd, lambda: None, datetime.now(timezone.utc))
            observe_lock("action")
            _, commit = kwargs["prepare_result"](
                {},
                [],
                {"steps": [{"started_at": "start", "ended_at": "end"}]},
                output_fd,
                lambda: None,
            )
            commit()
        finally:
            os.close(output_fd)

    def publish_fixture_result(**kwargs):
        path = kwargs["terminal_input_path"]
        status = json.loads(path.read_bytes())["status"]
        alias = writer._OperationalReceiptIdentity("a" * 64, (1, 2), (1, 3, 4, 5, 6))
        if status == "blocked":
            assert kwargs["expected_predecessor"] == writer._OperationalReceiptIdentity(
                None, None, None
            )
            assert kwargs["expected_pending"] is None
        else:
            assert kwargs["expected_predecessor"] is None
            assert kwargs["expected_pending"] == alias
        observe_lock(status)
        return writer._PublishedManifest(path, "a" * 64, status, alias)

    monkeypatch.setattr(module, "run_action", observe_fixture_action)
    monkeypatch.setattr(writer, "_publish_manifest_locked", publish_fixture_result)
    monkeypatch.setattr(cli, "hold_supplier_python", hold_supplier_python)
    assert cli.main(
        [proof["id"], "--output", str(output), "--paired-checkout", str(tmp_path / "pair")],
        python_fd=9,
    ) == (0 if field is None else 2)
    assert supplier_fd is None
    if field is None:
        assert observations == ["blocked", "action", "passed"]
        with lock_path.open("rb") as attempt:
            fcntl.flock(attempt.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
    else:
        assert "different target or configuration" in capsys.readouterr().err
        assert not observations
        assert not output.exists()


@pytest.mark.parametrize("drift", ("target", "daemon", "format", "source", "pair", "future"))
def test_runner_rechecks_prerequisite_before_output(tmp_path, monkeypatch, drift):
    root = tmp_path
    path = install_contract(root, "p11-activation")
    contract = json.loads((root / path).read_text())
    proof = {
        "id": "p11-activation",
        "authority_state": "executable",
        "execution_mode": "operational-action",
        "attestation_public_key": keypair()[0],
        "operational_contract": path,
        "artifact": "proof.json",
        "artifact_schema": "schema.json",
        "paired_repository": "pair",
        "dependencies": ["p11-deployment"],
    }
    binding = fixture_binding(root, path)
    binding["source_pair"].update(
        repository="pair",
        remote_identity_digest="sha256:" + "2" * 64,
        dependency_lock={"path": "Cargo.lock", "sha256": "8" * 64},
    )
    binding["source_pair"]["source"]["dirty_digest"] = binding["source"]["dirty_digest"]
    target = module.target_identity(contract)
    payload = {
        "proof_id": "p11-deployment",
        "status": "passed",
        "source": copy.deepcopy(binding["source"]),
        "source_pair": copy.deepcopy(binding["source_pair"]),
        "ended_at": "2026-09-21T00:00:01Z",
        "daemon_binary": {"sha256": binding["daemon_sha256"]},
        "state_root_format": binding["state_root_format"],
        "execution_result": {"kind": "operational", "target": target},
    }
    if drift == "target":
        target["state_root"] = "/different/live/state"
    elif drift == "daemon":
        payload["daemon_binary"]["sha256"] = "0" * 64
    elif drift == "format":
        payload["state_root_format"] = "v1"
    elif drift == "source":
        payload["source"]["head"] = "1" * 40
    elif drift == "pair":
        payload["source_pair"]["dependency_lock"]["sha256"] = "0" * 64
    else:
        payload["ended_at"] = "9999-01-01T00:00:00Z"
    (root / "prerequisite.json").write_text(json.dumps(payload))
    receipt = archive(root, "prerequisite.json")
    receipt["proof_id"] = payload["proof_id"]
    binding["dependency_receipts"] = [receipt]
    checker = module._checker()
    monkeypatch.setattr(checker, "_read_toml", lambda *a: {"proofs": [{"id": payload["proof_id"]}]})
    monkeypatch.setattr(checker, "_payload_json", lambda *a, **k: {})
    monkeypatch.setattr(checker, "check_manifest", lambda *a, **k: [])
    monkeypatch.setattr(module, "observed_host_identity", lambda: binding["host_identity_digest"])
    monkeypatch.setattr(module, "_check_source_binding", lambda *a: None)
    monkeypatch.setattr(module, "execute", lambda *a, **k: pytest.fail("actor invoked"))
    output = root / "never"
    with pytest.raises(
        ValueError,
        match="different target|different daemon or state-root format|different source|prerequisite.*end",
    ):
        run_fixture_action(
            root, proof, binding, output, paired_checkout=root / "pair", before_action=lambda: None
        )
    assert not output.exists()


def fixture_operational_host(root, selected, monkeypatch):
    from tools.ci.tests.test_write_proof_aggregate import RELEASE_HOST_INPUT

    env = json.loads(selected)["environment"]
    checker = module._checker()
    cache_fixture_committed_sources(checker, monkeypatch)
    writer = module._writer()
    monkeypatch.setattr(writer, "_load_checker", lambda: checker)
    monkeypatch.setattr(writer.platform, "system", lambda: "Linux")
    monkeypatch.setattr(writer.platform, "machine", lambda: env["arch"])
    monkeypatch.setattr(cli, "ROOT", root)
    monkeypatch.setattr(
        module, "observed_host_environment", lambda: {**env, "host": RELEASE_HOST_INPUT}
    )


@pytest.mark.parametrize(
    "proof_id,fault,reason",
    (
        ("p11-activation", "revision", "paired resolver external supplier custody changed"),
        ("p11-rollback", "revision", "paired resolver external supplier custody changed"),
        ("p11-activation", "missing", "paired path supplier admission refused"),
        (
            "p11-rollback",
            "foreign",
            "paired path supplier admission names another physical checkout",
        ),
        ("p11-activation", "manifest", "admitted GQLang manifest changed during resolution"),
    ),
)
def test_supplier_drift_refuses_before_first_actor(
    tmp_path, monkeypatch, capsys, proof_id, fault, reason
):
    root, pair, authorities, revision = fixture_release_with_supplier(tmp_path, monkeypatch)
    proof = authorities[proof_id]
    current = root / proof["artifact"]
    selected = current.read_bytes()
    fixture_operational_host(root, selected, monkeypatch)
    path, replacement = {
        "revision": (revision, "b" * 40),
        "missing": (revision, None),
        "foreign": (revision.with_name("index-root"), str(pair)),
        "manifest": (revision.with_name("Cargo.toml"), '[package]\nname = "foreign"\n'),
    }[fault]
    original = path.read_bytes()

    def change_supplier():
        if replacement is None:
            path.unlink()
        else:
            path.write_text(replacement)

    def unexpected_actor(*_args, **_kwargs):
        pytest.fail("inadmissible cutover reached its first actor")

    monkeypatch.setattr(module, "execute", unexpected_actor)
    run_action = module.run_action
    output = current.parent / "supplier-drift-run"
    args = [proof_id, "--output", str(output), "--paired-checkout", str(pair)]

    change_supplier()
    with monkeypatch.context() as guard:
        guard.setattr(module, "run_action", unexpected_actor)
        assert cli.main(args) == 2
    assert reason in capsys.readouterr().err
    assert current.read_bytes() == selected and not output.exists()
    if fault != "revision":
        return

    # Let the front door admit the pair before changing the supplier at the runner boundary.
    path.write_bytes(original)

    def run_after_drift(*args, **kwargs):
        change_supplier()
        return run_action(*args, **kwargs)

    monkeypatch.setattr(module, "run_action", run_after_drift)
    assert cli.main(args) == 2
    error = capsys.readouterr().err
    assert "operational prerequisite custody changed" in error
    assert reason in error
    assert current.read_bytes() == selected and not output.exists()


def test_current_activation_rechecks_supplier_after_archived_evidence(tmp_path, monkeypatch):
    root, pair, authorities, revision = fixture_release_with_supplier(tmp_path, monkeypatch)
    proof = authorities["p11-activation"]
    current = root / proof["artifact"]
    raw = current.read_bytes()
    payload = json.loads(raw)
    checker = module._checker()
    cache_fixture_committed_sources(checker, monkeypatch)
    args = dict(root=root, proof=proof, proof_by_id=authorities)
    assert not checker.check_manifest(
        payload,
        manifest_path=current,
        bind_source=True,
        paired_checkouts={proof["paired_repository"]: pair},
        **args,
    )
    rehash = checker._rehash_manifest_bindings
    with monkeypatch.context() as fault:

        def change_supplier_after_rehash(manifest, checkout, path):
            findings = rehash(manifest, checkout, path)
            if path == current:
                revision.write_text("b" * 40)
            return findings

        fault.setattr(checker, "_rehash_manifest_bindings", change_supplier_after_rehash)
        findings = checker.check_manifest(
            payload,
            manifest_path=current,
            bind_source=True,
            paired_checkouts={proof["paired_repository"]: pair},
            **args,
        )
    assert len(findings) == 1
    assert "paired release supplier recheck" in findings[0].message
    assert "paired resolver external supplier custody changed" in findings[0].message
    assert current.read_bytes() == raw
    archive = root / checker.proof_archive_relative_path(payload, digest(raw))
    assert not checker.check_manifest(payload, manifest_path=archive, bind_source=False, **args)


@pytest.mark.parametrize(
    "drift_after",
    (
        "action",
        "signer",
        "publication",
        "before-signature-publication",
        "after-signature-publication",
        "manifest-phase",
        "terminal-inode",
        "launch-pre-supplier",
        "launch-action-supplier",
        "launch-action-prerequisite-alias",
        "predecessor-foreign",
        "predecessor-identical",
        "predecessor-index",
        "predecessor-index-while-staging",
        "predecessor-empty",
        "pending-alias",
        "pending-alias-same-bytes-before-action",
        "pending-alias-same-bytes-after-action",
        "pending-index",
        "pending-index-during-alias-observation",
        "pending-alias-identical-during-index-confirmation",
        "pending-alias-stale-during-index-confirmation",
        "pending-alias-missing-during-index-confirmation",
        "pending-clock",
        "pending-before-pre",
        "clock-during-pre",
        "clock-before-pending",
        "clock-at-action-launch",
        "clock-during-action",
        "terminal-pending-alias",
        "terminal-pending-alias-same-bytes",
        "terminal-pending-index",
        "saved-alias-foreign",
        "saved-alias-stale",
        "saved-alias-missing",
        "saved-alias-prepared",
        None,
    ),
)
def test_activation_rechecks_supplier_through_signature_publication(
    tmp_path, monkeypatch, capsys, drift_after
):
    proof_id = "p11-activation"

    def prepare(root, authorities):
        contract = json.loads((root / authorities[proof_id]["operational_contract"]).read_bytes())
        pre, post = fixture_states(contract)
        state = root / "artifacts/fixture-state.json"
        state.parent.mkdir()
        state.write_text(json.dumps(pre))
        actor_header = (
            "import json,sys\nfrom pathlib import Path\n"
            "event = json.loads(Path(sys.argv[2]).read_bytes())\n"
            f"state = Path({str(state)!r})\n"
        )
        observer = "event['observed'] = json.loads(state.read_bytes())\n"
        action = (
            "event.pop('expected')\n"
            f"state.write_text({json.dumps(post)!r})\n"
            "event['observed'] = {'action': 'activation', 'completed': True}\n"
        )
        for phase, owner in contract["actors"].items():
            (root / owner).write_text(
                actor_header
                + (action if phase == "action" else observer)
                + "print(json.dumps(event))\n"
            )
        commit_fixture_sources(root, list(contract["actors"].values()))

    root, pair, authorities, revision = fixture_release_with_supplier(
        tmp_path, monkeypatch, prepare=prepare
    )
    current = root / authorities[proof_id]["artifact"]
    selected = current.read_bytes()
    fixture_operational_host(root, selected, monkeypatch)
    checker = module._checker()
    selected_payload = json.loads(selected)
    selected_archive = root / checker.proof_archive_relative_path(
        selected_payload, digest(selected)
    )
    selected_index = selected_archive.with_name("index.json")
    selected_index_bytes = selected_index.read_bytes()
    observed_alias_stat = current.stat()
    competing_index_bytes = None
    if drift_after == "predecessor-empty":
        current.unlink()
        selected_index.unlink()
    output = current.parent / "supplier-phase-run"
    state = root / "artifacts/fixture-state.json"
    original_state = state.read_bytes()
    phases = []
    pending_index = None
    pending_digest = None
    pending_bytes = None
    pending_index_bytes = None
    foreign_pending_stat = None
    competing_pending_index = None
    competing_pending_bytes = None
    change_pending_during_confirmation = drift_after in {
        "pending-alias-identical-during-index-confirmation",
        "pending-alias-stale-during-index-confirmation",
        "pending-alias-missing-during-index-confirmation",
    }
    held_pending_alias = current.with_suffix(".held-pending")
    clock_base = datetime.now(timezone.utc) - timedelta(minutes=1)
    clock_now = clock_base
    in_action_launch = False
    execute = module.execute

    def replace_pending_alias():
        nonlocal foreign_pending_stat
        assert current.read_bytes() == pending_bytes
        held = current.rename(held_pending_alias)
        current.write_bytes(held.read_bytes())
        foreign_pending_stat = current.stat()
        assert not os.path.samestat(held.stat(), foreign_pending_stat)

    def advance_predecessor_index():
        nonlocal competing_index_bytes
        competing = dict(selected_payload)
        old_end = checker._parse_time(competing["ended_at"])
        competing["ended_at"] = (old_end + timedelta(microseconds=1)).isoformat()
        competing_raw = json.dumps(competing).encode()
        competing_id = digest(competing_raw)
        selected_index.with_name(f"{competing_id}.json").write_bytes(competing_raw)
        index = json.loads(selected_index_bytes)
        index["manifest_digests"].append(competing_id)
        competing_index_bytes = json.dumps(index).encode()
        selected_index.write_bytes(competing_index_bytes)

    def remove_pending_index():
        assert pending_index is not None
        index = json.loads(pending_index.read_bytes())
        assert index["manifest_digests"].pop() == pending_digest
        if index["manifest_digests"]:
            pending_index.write_text(json.dumps(index))
        else:
            pending_index.unlink()

    def execute_then_change(*args, log_dir, **kwargs):
        nonlocal observed_alias_stat, clock_now, in_action_launch
        worktree_fd, file_fd = kwargs["custody_fds"]
        assert os.path.samestat(os.fstat(worktree_fd), root.stat())
        assert os.path.samestat(os.fstat(file_fd), proof_lock_path(root).stat())
        change_supplier = drift_after == f"launch-{log_dir.name}-supplier"
        if log_dir.name == "action" and drift_after == "launch-action-prerequisite-alias":
            before_launch = kwargs["before_launch"]
            checker = module._checker()
            alias = root / authorities["p11-deployment"]["artifact"]
            raw = alias.read_bytes()
            archive = root / checker.proof_archive_relative_path(json.loads(raw), digest(raw))
            bucket = archive.parent.stat()
            fsync = os.fsync

            def change_alias_during_sync(fd):
                fsync(fd)
                if os.path.samestat(os.fstat(fd), bucket):
                    alias.write_bytes(raw + b"\n")

            def check_with_alias_change():
                with monkeypatch.context() as fault:
                    fault.setattr(os, "fsync", change_alias_during_sync)
                    before_launch()

            kwargs["before_launch"] = check_with_alias_change
        if change_supplier or (drift_after == "pending-index" and log_dir.name == "action"):
            before_launch = kwargs["before_launch"]

            def change_input_before_launch():
                if change_supplier:
                    revision.write_text("b" * 40)
                else:
                    remove_pending_index()
                before_launch()

            kwargs["before_launch"] = change_input_before_launch
        in_action_launch = log_dir.name == "action"
        try:
            result = execute(*args, log_dir=log_dir, **kwargs)
        finally:
            in_action_launch = False
        phases.append(log_dir.name)
        if log_dir.name == "action" and drift_after == "pending-alias-same-bytes-after-action":
            replace_pending_alias()
        if drift_after == f"clock-during-{log_dir.name}":
            clock_now = clock_base - timedelta(microseconds=1)
        if log_dir.name == "pre":
            if drift_after in {"predecessor-foreign", "predecessor-identical"}:
                replacement = current.with_suffix(".replacement")
                replacement.write_bytes(
                    selected + (b"\n" if drift_after == "predecessor-foreign" else b"")
                )
                replacement.replace(current)
                observed_alias_stat = current.stat()
            elif drift_after == "predecessor-index":
                advance_predecessor_index()
        if drift_after == log_dir.name:
            revision.write_text("b" * 40)
        return result

    def sign_then_change(key, proof_id, statement):
        signature = sign_statement(key, proof_id, statement)
        if statement != b"P11 signing preflight":
            phases.append("signer")
            if drift_after == "signer":
                revision.write_text("b" * 40)
        return signature

    monkeypatch.setattr(module, "execute", execute_then_change)
    monkeypatch.setattr(module.p11_attestation, "sign", sign_then_change)
    args = [proof_id, "--output", str(output), "--paired-checkout", str(pair)]
    writer = module._writer()
    saved_publication = dict(
        root=root,
        registry_path=root / "tools/ci/proof-authority.toml",
        proof_id=proof_id,
        terminal_input_path=output / "terminal.json",
        paired_checkout=pair,
    )
    replaced_saved_alias = drift_after in {
        "saved-alias-foreign",
        "saved-alias-stale",
        "saved-alias-missing",
    }
    with monkeypatch.context() as fault:
        if change_pending_during_confirmation:
            latest_release = checker.latest_indexed_release
            action_lookup_count = 0

            def replace_alias_while_confirming_index(repo, observed_proof):
                nonlocal action_lookup_count, foreign_pending_stat
                if in_action_launch and observed_proof == proof_id:
                    action_lookup_count += 1
                    if action_lookup_count == 2:
                        assert current.read_bytes() == pending_bytes
                        if drift_after == "pending-alias-identical-during-index-confirmation":
                            replace_pending_alias()
                        else:
                            current.rename(held_pending_alias)
                            if drift_after == "pending-alias-stale-during-index-confirmation":
                                current.write_bytes(selected)
                                foreign_pending_stat = current.stat()
                return latest_release(repo, observed_proof)

            fault.setattr(checker, "latest_indexed_release", replace_alias_while_confirming_index)
        if drift_after == "pending-index-during-alias-observation":
            from tools.ci.tests.test_write_proof_aggregate import _write_competing_release_index

            observe_receipt = checker._observe_registered_receipt

            def advance_index_after_alias_read(repo, relative):
                nonlocal competing_pending_index, competing_pending_bytes
                receipt = observe_receipt(repo, relative)
                if in_action_launch and relative == authorities[proof_id]["artifact"]:
                    assert competing_pending_index is None
                    payload = json.loads(receipt.raw)
                    assert receipt.raw == pending_bytes and payload["status"] == "blocked"
                    next_end = checker._parse_time(payload["ended_at"]) + timedelta(microseconds=1)
                    competing = _write_competing_release_index(repo, payload, next_end.isoformat())
                    competing_pending_index = competing.with_name("index.json")
                    competing_pending_bytes = competing_pending_index.read_bytes()
                return receipt

            fault.setattr(checker, "_observe_registered_receipt", advance_index_after_alias_read)
        if drift_after in {
            "clock-during-pre",
            "clock-before-pending",
            "clock-at-action-launch",
            "clock-during-action",
        }:

            class PhaseClock(datetime):
                @classmethod
                def now(cls, tz=None):
                    return clock_now

            claim = module._claim_output_directory
            elapsed = checker.require_release_receipt_elapsed

            def change_clock_before_pending(repo, relative, parent):
                nonlocal clock_now
                fd = claim(repo, relative, parent)
                if relative.name == "action":
                    if drift_after == "clock-before-pending":
                        clock_now = clock_base - timedelta(microseconds=1)
                    elif drift_after == "clock-at-action-launch":
                        clock_now = clock_base + timedelta(seconds=1)
                return fd

            def change_clock_after_pending_check(receipt):
                nonlocal clock_now
                elapsed(receipt)
                if (
                    in_action_launch
                    and drift_after == "clock-at-action-launch"
                    and receipt["proof_id"] == proof_id
                    and receipt["status"] == "blocked"
                ):
                    clock_now = clock_base + timedelta(milliseconds=500)

            fault.setattr(module, "datetime", PhaseClock)
            fault.setattr(cli, "datetime", PhaseClock)
            fault.setattr(checker, "datetime", PhaseClock)
            fault.setattr(module, "_claim_output_directory", change_clock_before_pending)
            fault.setattr(
                checker, "require_release_receipt_elapsed", change_clock_after_pending_check
            )
        if drift_after == "predecessor-index-while-staging":
            handoff = checker.HANDOFF_VALIDATION
            prepare_output = handoff._prepare_output_temporary

            @contextmanager
            def advance_after_preparing_index(parent, name, content):
                with prepare_output(parent, name, content) as prepared:
                    if name == "index.json":
                        assert competing_index_bytes is None
                        advance_predecessor_index()
                    yield prepared

            fault.setattr(handoff, "_prepare_output_temporary", advance_after_preparing_index)
        if drift_after == "pending-before-pre":
            capture = module._publish_captured_output
            old_end = module._checker()._parse_time(json.loads(selected)["ended_at"])

            def publish_backdated_pending(repo, relative, parent, raw):
                if relative.name == "pending.json":
                    terminal = json.loads(raw)
                    timestamp = (old_end + timedelta(microseconds=1)).isoformat()
                    terminal.update(started_at=timestamp, ended_at=timestamp)
                    raw = json.dumps(terminal).encode()
                return capture(repo, relative, parent, raw)

            fault.setattr(module, "_publish_captured_output", publish_backdated_pending)
        if replaced_saved_alias or drift_after in {
            "before-signature-publication",
            "after-signature-publication",
        }:
            capture = module._publish_captured_output

            def interrupt_signature_publication(repo, relative, parent, raw):
                if relative.name == "events.json.sig":
                    assert (output / "terminal.json").is_file()
                    if replaced_saved_alias or drift_after == "after-signature-publication":
                        capture(repo, relative, parent, raw)
                    raise OSError("injected interruption at signature publication")
                return capture(repo, relative, parent, raw)

            fault.setattr(module, "_publish_captured_output", interrupt_signature_publication)
        if change_pending_during_confirmation or drift_after in {
            "publication",
            "manifest-phase",
            "terminal-inode",
            "pending-alias",
            "pending-alias-same-bytes-before-action",
            "pending-alias-same-bytes-after-action",
            "pending-index",
            "pending-index-during-alias-observation",
            "pending-clock",
            "pending-before-pre",
            "clock-at-action-launch",
            "clock-during-action",
            "terminal-pending-alias",
            "terminal-pending-alias-same-bytes",
            "terminal-pending-index",
        }:
            publish = writer._publish_manifest_locked

            def interrupt_terminal_publication(**kwargs):
                nonlocal pending_index, pending_digest, pending_bytes, pending_index_bytes
                path = kwargs["terminal_input_path"]
                if path.name == "pending.json":
                    result = publish(**kwargs)
                    pending_digest = result.digest
                    pending_index = result.archive.with_name("index.json")
                    pending_index_bytes = pending_index.read_bytes()
                    pending_bytes = current.read_bytes()
                    if drift_after == "pending-alias":
                        current.write_bytes(selected)
                    if drift_after == "pending-alias-same-bytes-before-action":
                        replace_pending_alias()
                    if drift_after == "pending-clock":
                        pending_end = module._checker()._parse_time(
                            json.loads(pending_bytes)["ended_at"]
                        )

                        class ShiftedClock(datetime):
                            @classmethod
                            def now(cls, tz=None):
                                return pending_end - timedelta(microseconds=1)

                        fault.setattr(module._checker(), "datetime", ShiftedClock)
                    return result
                if drift_after == "publication":
                    raise OSError("injected manifest publication interruption")
                if drift_after == "terminal-inode":
                    original = path.rename(path.with_name("terminal-held.json"))
                    path.write_bytes(original.read_bytes())
                    return publish(**kwargs)
                if drift_after == "terminal-pending-alias":
                    current.write_bytes(selected)
                    return publish(**kwargs)
                if drift_after == "terminal-pending-alias-same-bytes":
                    replace_pending_alias()
                    return publish(**kwargs)
                check_output = kwargs["check_output"]
                replaced = False

                def replace_at_commit():
                    nonlocal replaced
                    if not replaced and json.loads(current.read_bytes())["status"] == "passed":
                        if drift_after == "manifest-phase":
                            action = output / "action"
                            held = action.rename(output / "action-held")
                            shutil.copytree(held, action)
                            (action / "sentinel").write_bytes(b"foreign")
                            replaced = True
                        elif drift_after == "terminal-pending-index":
                            remove_pending_index()
                            replaced = True
                    check_output()

                kwargs["check_output"] = replace_at_commit
                return publish(**kwargs)

            fault.setattr(writer, "_publish_manifest_locked", interrupt_terminal_publication)
        if drift_after == "saved-alias-prepared":
            replace = os.replace

            def stop_after_alias_replace(source, destination, **kwargs):
                replace(source, destination, **kwargs)
                if (
                    destination == current.name
                    and json.loads(current.read_bytes())["status"] == "passed"
                ):
                    raise SystemExit("interrupted after alias rename")

            fault.setattr(os, "replace", stop_after_alias_replace)
            with pytest.raises(SystemExit, match="interrupted after alias rename"):
                cli.main(args)
        else:
            status = cli.main(args)
    sequence = ["pre", "action", "post", "signer"]
    if change_pending_during_confirmation:
        assert status == 2 and phases == ["pre"] and state.read_bytes() == original_state
        assert "current operational alias changed while confirming its index" in (
            capsys.readouterr().err
        )
        execution = json.loads((output / "action" / "execution.json").read_bytes())
        assert execution["status"] == "failed" and execution["command"] is None
        assert not (output / "events.json.sig").exists()
        assert not (output / "terminal.json").exists()
        assert held_pending_alias.read_bytes() == pending_bytes
        assert pending_index.read_bytes() == pending_index_bytes
        assert pending_index.with_name(f"{pending_digest}.json").read_bytes() == pending_bytes
        if drift_after == "pending-alias-missing-during-index-confirmation":
            assert not current.exists()
        else:
            assert os.path.samestat(current.stat(), foreign_pending_stat)
            expected = (
                selected
                if drift_after == "pending-alias-stale-during-index-confirmation"
                else pending_bytes
            )
            assert current.read_bytes() == expected
        return
    payload = json.loads(current.read_bytes())
    if drift_after in {None, "predecessor-empty"}:
        assert status == 0 and phases == sequence
        assert payload["status"] == "passed" and current.read_bytes() != selected
        assert (output / "events.json.sig").is_file() and (output / "terminal.json").is_file()
        if drift_after == "predecessor-empty":
            path = root / checker.proof_archive_relative_path(payload, digest(current.read_bytes()))
            assert (
                len(json.loads(path.with_name("index.json").read_bytes())["manifest_digests"]) == 2
            )
            assert selected_archive.read_bytes() == selected
    elif drift_after in {
        "predecessor-foreign",
        "predecessor-identical",
        "predecessor-index",
        "predecessor-index-while-staging",
    }:
        assert status == 2 and phases == ["pre"] and state.read_bytes() == original_state
        assert (output / "pending.json").is_file()
        assert not (output / "action" / "execution.json").exists()
        assert not (output / "terminal.json").exists()
        assert os.path.samestat(current.stat(), observed_alias_stat)
        assert selected_archive.read_bytes() == selected
        if competing_index_bytes is not None:
            assert "indexed operational predecessor changed" in capsys.readouterr().err
            assert selected_index.read_bytes() == competing_index_bytes
            assert current.read_bytes() == selected
        else:
            assert "operational predecessor alias changed" in capsys.readouterr().err
            assert selected_index.read_bytes() == selected_index_bytes
            assert current.read_bytes() == selected + (
                b"\n" if drift_after == "predecessor-foreign" else b""
            )
        return
    elif drift_after in {
        "launch-pre-supplier",
        "launch-action-supplier",
        "launch-action-prerequisite-alias",
    }:
        action_boundary = drift_after != "launch-pre-supplier"
        assert status == 2 and phases == (["pre"] if action_boundary else [])
        message = (
            "current proof alias changed"
            if drift_after == "launch-action-prerequisite-alias"
            else "paired resolver external supplier custody changed"
        )
        assert message in capsys.readouterr().err
        phase = "action" if action_boundary else "pre"
        execution = json.loads((output / phase / "execution.json").read_bytes())
        assert execution["status"] == "failed" and execution["command"] is None
        assert state.read_bytes() == original_state
        assert (output / "pending.json").is_file() == action_boundary
        assert not (output / "terminal.json").exists()
        if action_boundary:
            assert payload["status"] == "blocked"
        else:
            assert current.read_bytes() == selected
    elif drift_after == "pending-index-during-alias-observation":
        assert status == 2 and phases == ["pre"] and state.read_bytes() == original_state
        assert "latest indexed operational receipt changed" in capsys.readouterr().err
        execution = json.loads((output / "action" / "execution.json").read_bytes())
        assert execution["status"] == "failed" and execution["command"] is None
        assert not (output / "terminal.json").exists()
        assert current.read_bytes() == pending_bytes and payload["status"] == "blocked"
        assert pending_index.read_bytes() == pending_index_bytes
        assert competing_pending_index.read_bytes() == competing_pending_bytes
        return
    elif drift_after in {
        "pending-alias-same-bytes-before-action",
        "pending-alias-same-bytes-after-action",
        "terminal-pending-alias-same-bytes",
    }:
        assert status == 2 and payload["status"] == "blocked"
        error = capsys.readouterr().err
        if drift_after == "terminal-pending-alias-same-bytes":
            assert "pending operational alias changed before terminal publication" in error
            assert phases == sequence and (output / "events.json.sig").is_file()
        else:
            assert "pending operational alias identity changed" in error
            assert not (output / "events.json.sig").exists()
            assert not (output / "terminal.json").exists()
            if drift_after == "pending-alias-same-bytes-before-action":
                assert phases == ["pre"] and state.read_bytes() == original_state
                execution = json.loads((output / "action" / "execution.json").read_bytes())
                assert execution["status"] == "failed" and execution["command"] is None
            else:
                assert phases == ["pre", "action"] and state.read_bytes() != original_state
        assert foreign_pending_stat is not None and os.path.samestat(
            current.stat(), foreign_pending_stat
        )
        assert current.read_bytes() == pending_bytes
        assert pending_index.read_bytes() == pending_index_bytes
    elif drift_after in {"pending-alias", "pending-index", "pending-clock"}:
        assert status == 2 and phases == ["pre"]
        error = capsys.readouterr().err
        assert "pending operational receipt changed" in error
        assert state.read_bytes() == original_state
        assert (output / "pending.json").is_file()
        assert not (output / "terminal.json").exists()
        assert not (output / "events.json.sig").exists()
        if drift_after == "pending-alias":
            assert current.read_bytes() == selected
        else:
            assert payload["status"] == "blocked"
        if drift_after == "pending-clock":
            assert "release receipt ends in the future" in error
            assert current.read_bytes() == pending_bytes
            assert pending_index.read_bytes() == pending_index_bytes
    elif drift_after in {"clock-during-pre", "clock-before-pending"}:
        assert status == 2 and phases == ["pre"] and state.read_bytes() == original_state
        expected = (
            "invalid operational clock during pre"
            if drift_after == "clock-during-pre"
            else "operational clock moved backwards before pending publication"
        )
        assert expected in capsys.readouterr().err
        assert not (output / "pending.json").exists()
        assert (
            current.read_bytes() == selected and selected_index.read_bytes() == selected_index_bytes
        )
    elif drift_after in {"pending-before-pre", "clock-at-action-launch", "clock-during-action"}:
        assert status == 2 and payload["status"] == "blocked"
        expected = {
            "pending-before-pre": "pending operational receipt predates the completed pre observation",
            "clock-at-action-launch": "operational clock moved backwards before action launch",
            "clock-during-action": "invalid operational clock during action",
        }[drift_after]
        assert expected in capsys.readouterr().err
        if drift_after == "clock-during-action":
            assert phases == ["pre", "action"] and state.read_bytes() != original_state
        else:
            assert phases == ["pre"] and state.read_bytes() == original_state
            execution = json.loads((output / "action" / "execution.json").read_bytes())
            assert execution["status"] == "failed" and execution["command"] is None
        assert not (output / "events.json.sig").exists()
        assert not (output / "terminal.json").exists()
        assert current.read_bytes() == pending_bytes
        assert pending_index.read_bytes() == pending_index_bytes
    elif drift_after in {"terminal-pending-alias", "terminal-pending-index"}:
        assert status == 2 and phases == sequence
        assert (output / "pending.json").is_file()
        assert (output / "terminal.json").is_file()
        error = capsys.readouterr().err
        if drift_after == "terminal-pending-alias":
            assert "pending operational alias changed before terminal publication" in error
            assert current.read_bytes() == selected
        else:
            assert "proof archive index changed before publication" in error
            assert payload["status"] == "blocked"
    elif drift_after == "terminal-inode":
        assert status == 2 and phases == sequence and payload["status"] == "blocked"
        assert "evidence identity differs from the captured file" in capsys.readouterr().err
        terminal, original = output / "terminal.json", output / "terminal-held.json"
        assert terminal.read_bytes() == original.read_bytes()
        assert not os.path.samestat(terminal.stat(), original.stat())
    elif drift_after == "manifest-phase":
        assert status == 2 and phases == sequence and payload["status"] == "blocked"
        assert "output parent changed" in capsys.readouterr().err
        held = output / "action-held"
        foreign = output / "action"
        assert {path.name: path.read_bytes() for path in foreign.iterdir()} == {
            **{path.name: path.read_bytes() for path in held.iterdir()},
            "sentinel": b"foreign",
        }
    elif replaced_saved_alias:
        assert status == 2 and phases == sequence and payload["status"] == "blocked"
        assert (output / "events.json.sig").is_file()
        assert "injected interruption at signature publication" in capsys.readouterr().err
        checker = module._checker()
        blocked = current.read_bytes()
        archive = root / checker.proof_archive_relative_path(payload, digest(blocked))
        index = archive.with_name("index.json")
        before_index = index.read_bytes()
        before_entries = sorted(path.name for path in archive.parent.iterdir())
        held = current.rename(current.with_suffix(".held"))
        if drift_after == "saved-alias-missing":
            foreign_bytes = None
        else:
            foreign_bytes = (
                selected if drift_after == "saved-alias-stale" else b"foreign durable alias"
            )
            current.write_bytes(foreign_bytes)
            foreign_stat = current.stat()
        with pytest.raises(writer.ManifestRefused, match="pending operational alias differs"):
            writer.publish_manifest(**saved_publication)
        assert index.read_bytes() == before_index and archive.read_bytes() == blocked
        assert sorted(path.name for path in archive.parent.iterdir()) == before_entries
        if foreign_bytes is None:
            assert not current.exists()
        else:
            assert os.path.samestat(current.stat(), foreign_stat)
            assert current.read_bytes() == foreign_bytes
        held.replace(current)
        assert writer.publish_manifest(**saved_publication)[2] == "passed"
        assert phases == sequence
        payload = json.loads(current.read_bytes())
    elif drift_after == "saved-alias-prepared":
        assert phases == sequence and payload["status"] == "passed"
        checker = module._checker()
        latest = checker.latest_indexed_release(root, proof_id)
        assert latest.payload["status"] == "blocked"
        candidate_raw = current.read_bytes()
        candidate_digest = digest(candidate_raw)
        candidate = root / checker.proof_archive_relative_path(payload, candidate_digest)
        index = candidate.with_name("index.json")
        before_index = index.read_bytes()
        alias_stat = current.stat()
        assert candidate.read_bytes() == candidate_raw
        held = candidate.rename(candidate.with_suffix(".held"))
        with pytest.raises(writer.ManifestRefused, match="pending operational alias differs"):
            writer.publish_manifest(**saved_publication)
        assert not candidate.exists() and index.read_bytes() == before_index
        assert (
            os.path.samestat(current.stat(), alias_stat) and current.read_bytes() == candidate_raw
        )
        held.replace(candidate)
        receipt = writer.publish_manifest(**saved_publication)
        assert receipt == (candidate, candidate_digest, "passed")
        assert writer.publish_manifest(**saved_publication) == receipt
        assert os.path.samestat(current.stat(), alias_stat) and phases == sequence
    elif drift_after in {
        "publication",
        "before-signature-publication",
        "after-signature-publication",
    }:
        assert status == 2 and phases == sequence and payload["status"] == "blocked"
        error = (
            "injected manifest publication interruption"
            if drift_after == "publication"
            else "injected interruption at signature publication"
        )
        assert error in capsys.readouterr().err
        signed = drift_after != "before-signature-publication"
        assert (output / "events.json.sig").is_file() == signed
        blocked = current.read_bytes()
        run_id = json.loads((output / "action.request.json").read_bytes())["run_id"]
        assert json.loads((output / "events.json").read_bytes())["run_id"] == run_id
        assert cli.main(args) == 2
        assert "unresolved operational attempt" in capsys.readouterr().err
        if drift_after == "after-signature-publication":
            blocked_id = digest(blocked)
            archive = root / checker.proof_archive_relative_path(payload, blocked_id)
            index = archive.with_name("index.json")
            original_index = index.read_bytes()
            backdated = json.loads(blocked)
            old_end = checker._parse_time(selected_payload["ended_at"])
            pre_end = checker._parse_time(
                json.loads((output / "events.json").read_bytes())["steps"][0]["ended_at"]
            )
            timestamp = old_end + timedelta(microseconds=1)
            assert timestamp < pre_end
            backdated.update(started_at=timestamp.isoformat(), ended_at=timestamp.isoformat())
            backdated_raw = json.dumps(backdated).encode()
            backdated_id = digest(backdated_raw)
            archive.with_name(f"{backdated_id}.json").write_bytes(backdated_raw)
            changed_index = json.loads(original_index)
            assert changed_index["manifest_digests"][-1] == blocked_id
            changed_index["manifest_digests"][-1] = backdated_id
            backdated_index = json.dumps(changed_index).encode()
            current.write_bytes(backdated_raw)
            index.write_bytes(backdated_index)
            with pytest.raises(writer.ManifestRefused, match="unresolved operational attempt"):
                writer.publish_manifest(**saved_publication)
            assert current.read_bytes() == backdated_raw and index.read_bytes() == backdated_index
            index.write_bytes(original_index)
            current.write_bytes(blocked)
        if signed:
            receipt = writer.publish_manifest(**saved_publication)
            assert (
                receipt[2] == "passed" and writer.publish_manifest(**saved_publication) == receipt
            )
        else:
            with pytest.raises(writer.ManifestRefused, match=r"events\.json\.sig"):
                writer.publish_manifest(**saved_publication)
            assert current.read_bytes() == blocked
        assert phases == sequence
        payload = json.loads(current.read_bytes())
    else:
        assert status == 2 and phases == sequence[: sequence.index(drift_after) + 1]
        assert "paired resolver external supplier custody changed" in capsys.readouterr().err
        assert (output / "events.json").exists() == (drift_after == "signer")
        assert not (output / "events.json.sig").exists()
        assert not (output / "terminal.json").exists()
        assert (output / "pending.json").is_file() and payload["status"] == "blocked"
    module._checker().require_current_release(root, payload, digest(current.read_bytes()))


@pytest.mark.parametrize("replacement", ("none", "entry", "git-directory"))
def test_killed_issuer_retains_proof_store_lock_until_actor_session_settles(
    tmp_path, monkeypatch, replacement
):
    proof_id = "p11-deployment"
    mutation = tmp_path / "durable-mutation"
    ready, stopping, release, settled, attempting, entered = (
        tmp_path / name
        for name in ("ready", "stopping", "release", "settled", "attempting", "entered")
    )

    def prepare(root, authorities):
        contract = json.loads((root / authorities[proof_id]["operational_contract"]).read_bytes())
        pre, _ = fixture_states(contract)
        (root / contract["actors"]["pre"]).write_text(
            "import json, sys\n"
            "from pathlib import Path\n"
            "event = json.loads(Path(sys.argv[2]).read_bytes())\n"
            f"event['observed'] = {pre!r}\n"
            "print(json.dumps(event))\n"
        )
        unit = f"""
import os, signal, time
from pathlib import Path
os.setpgrp()
def stop(*_):
    Path({str(stopping)!r}).touch()
    deadline = time.monotonic() + 10
    while not Path({str(release)!r}).exists() and time.monotonic() < deadline:
        time.sleep(0.01)
    assert Path({str(release)!r}).exists()
    Path({str(settled)!r}).touch()
    raise SystemExit(0)
signal.signal(signal.SIGTERM, stop)
ready = Path({str(ready)!r})
pending = ready.with_suffix('.tmp')
pending.write_text(str(os.getpid()))
pending.replace(ready)
signal.pause()
"""
        (root / contract["actors"]["action"]).write_text(
            "import os, subprocess, sys\n"
            f"with open({str(mutation)!r}, 'xb') as target:\n"
            "    target.write(b'committed')\n"
            "    target.flush()\n"
            "    os.fsync(target.fileno())\n"
            f"child = subprocess.Popen([sys.executable, '-c', {unit!r}], "
            "stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)\n"
            "child.wait()\n"
        )
        commit_fixture_sources(root, list(contract["actors"].values()))

    root, pair, authorities, _ = fixture_release_with_supplier(
        tmp_path, monkeypatch, prepare=prepare
    )
    current = root / authorities[proof_id]["artifact"]
    previous = current.read_bytes()
    assert json.loads(previous)["status"] == "passed"
    lock = proof_lock_path(root)
    anchor = lock.with_name(lock.name + ".anchor")
    displaced = None
    foreign = None
    driver = """
import json, sys
from contextlib import contextmanager
from pathlib import Path
import pytest
from tools.ci.tests import test_proof_operational_result as fixture

root, pair, current, output, attempting, entered = map(Path, sys.argv[1:])
cli, operation = fixture.cli, fixture.module
with pytest.MonkeyPatch.context() as patch:
    fixture.fixture_operational_host(root, current.read_bytes(), patch)
    patch.setattr(operation.p11_attestation, 'sign', fixture.sign_statement)
    if attempting.name != 'unused':
        writer = operation._writer()
        acquire = writer.proof_write_lock
        run = cli._run_registered
        @contextmanager
        def record_attempt(path):
            attempting.touch()
            with acquire(path) as fd:
                yield fd
        def record_entry(*args, **kwargs):
            assert json.loads(current.read_bytes())['status'] == 'blocked'
            entered.touch()
            return run(*args, **kwargs)
        patch.setattr(writer, 'proof_write_lock', record_attempt)
        patch.setattr(cli, '_run_registered', record_entry)
    raise SystemExit(cli.main([
        'p11-deployment', '--paired-checkout', str(pair), '--output', str(output),
    ]))
"""

    def spawn(output, attempt_path):
        return subprocess.Popen(
            [
                sys.executable,
                "-B",
                "-c",
                driver,
                *map(str, (root, pair, current, output, attempt_path, entered)),
            ],
            cwd=Path(__file__).resolve().parents[3],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
        )

    def wait_for(marker, process=None, *, timeout=10):
        deadline = time.monotonic() + timeout
        while not marker.exists() and time.monotonic() < deadline:
            if process is not None:
                assert process.poll() is None, f"issuer exited before writing {marker.name}"
            time.sleep(0.01)
        assert marker.is_file(), f"missing {marker.name}"

    output = current.parent / "interrupted-issuance"
    with ExitStack() as processes:
        owner = processes.enter_context(spawn(output, tmp_path / "unused"))
        contender, unit_pid = None, None
        try:
            wait_for(ready, owner, timeout=120)
            unit_pid = int(ready.read_text())
            blocked = current.read_bytes()
            pending = json.loads(blocked)
            assert pending["status"] == "blocked" and mutation.read_bytes() == b"committed"
            request = next(
                item
                for item in pending["artifacts"]
                if item["source_path"].endswith("/action.request.json")
            )
            assert (root / request["path"]).read_bytes() == (
                output / "action.request.json"
            ).read_bytes()
            owner.kill()
            assert owner.wait(timeout=10) == -signal.SIGKILL
            wait_for(stopping)
            assert os.path.samestat(lock.stat(), anchor.stat())
            if replacement == "entry":
                foreign = lock
                displaced = lock.rename(lock.with_name(lock.name + ".held"))
                lock.touch(mode=0o600)
            elif replacement == "git-directory":
                foreign = lock.parent
                displaced = foreign.rename(foreign.with_name(foreign.name + "-held"))
                shutil.copytree(displaced, foreign)
            contender = processes.enter_context(spawn(current.parent / "fresh-output", attempting))
            wait_for(attempting, contender)
            worktree_fd = os.open(root, os.O_RDONLY | os.O_DIRECTORY)
            try:
                with pytest.raises(BlockingIOError):
                    fcntl.flock(worktree_fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            finally:
                os.close(worktree_fd)
            with lock.open("rb") as probe:
                if displaced is None:
                    with pytest.raises(BlockingIOError):
                        fcntl.flock(probe.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
                else:
                    fcntl.flock(probe.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
            assert contender.poll() is None and not entered.exists()
            release.touch()
            wait_for(settled)
            assert contender.wait(timeout=15) == 2
            assert entered.is_file() == (displaced is None)
            if displaced is not None:
                with pytest.raises(ProofStoreLockRefused, match="entry or anchor changed"):
                    with module._writer().proof_write_lock(root):
                        pytest.fail("foreign proof lock admitted after settlement")
                foreign.rename(foreign.with_name(foreign.name + "-foreign"))
                displaced.rename(foreign)
                displaced = None
            with module._writer().proof_write_lock(root) as lease:
                assert os.path.samestat(os.fstat(lease.lock_fd), anchor.stat())
            assert not (current.parent / "fresh-output").exists()
            assert current.read_bytes() == blocked
            for alias in (None, previous):
                if alias is None:
                    current.unlink()
                else:
                    current.write_bytes(alias)
                try:
                    with pytest.raises(ValueError, match="current operational alias"):
                        cli._require_resolved_attempt(
                            root, authorities[proof_id], module._checker()
                        )
                finally:
                    current.write_bytes(blocked)
            assert not (output / "terminal.json").exists()
            assert not (output / "events.json.sig").exists()
            archived = module._checker().proof_archive_relative_path(
                json.loads(previous), digest(previous)
            )
            assert (root / archived).read_bytes() == previous
        finally:
            release.touch()
            for process in (owner, contender):
                if process is not None and process.poll() is None:
                    process.kill()
            if unit_pid is not None and not settled.exists():
                with suppress(ProcessLookupError):
                    os.kill(unit_pid, signal.SIGKILL)
            if displaced is not None:
                foreign.rename(foreign.with_name(foreign.name + "-foreign"))
                displaced.rename(foreign)


@pytest.mark.parametrize(
    "mismatch",
    (
        "foreign",
        "rewritten",
        "pre",
        "stale",
        "diagnostic",
        "legacy",
        "environment",
        "state-format",
        "before-pre",
        "after-action-start",
        "events-bytes",
    ),
)
def test_unresolved_attempt_requires_its_original_terminal(tmp_path, mismatch):
    pre = {
        "request": "run/pre.request.json",
        "execution": "run/pre/execution.json",
        "stdout": "run/pre/stdout",
        "stderr": "run/pre/stderr",
        "ended_at": "2026-09-21T00:00:01Z",
    }
    action = {"request": "run/action.request.json", "started_at": "2026-09-21T00:00:03Z"}
    contract = "tools/ci/operational.json"
    pending = {
        "status": "blocked",
        "artifacts": [
            {"source_path": path, "sha256": "a" * 64}
            for path in (
                pre["execution"],
                action["request"],
                pre["request"],
                pre["stdout"],
                pre["stderr"],
                contract,
            )
        ],
        "source": {"head": "1" * 40},
        "source_pair": {"source": {"head": "2" * 40}},
        "inputs": {},
        "dependency_receipts": [{"sha256": "c" * 64}],
        "daemon_binary": {"sha256": "d" * 64},
        "environment": {"toolchain": "release"},
        "state_root_format": "v2",
        "started_at": "2026-09-21T00:00:02Z",
        "ended_at": "2026-09-21T00:00:02Z",
    }
    completed = {**copy.deepcopy(pending), "status": "passed"}
    events = "events.json"
    raw = json.dumps({"steps": [pre, action]}).encode()
    (tmp_path / events).write_bytes(raw)
    completed["execution_result"] = {"events": events, "contract": contract}
    completed["artifacts"].append({"path": events, "source_path": events, "sha256": digest(raw)})
    writer = module._writer()
    checker = module._checker()
    writer._require_operational_attempt_continuity(tmp_path, pending, completed, checker=checker)
    if mismatch == "foreign":
        completed["artifacts"][1]["source_path"] = "foreign/action.request.json"
    elif mismatch == "rewritten":
        completed["artifacts"][1]["sha256"] = "f" * 64
    elif mismatch == "pre":
        completed["artifacts"].pop(0)
    elif mismatch == "stale":
        completed["dependency_receipts"][0]["sha256"] = "e" * 64
    elif mismatch == "diagnostic":
        completed["status"] = "failed"
    elif mismatch == "legacy":
        pending["artifacts"].pop(1)
    elif mismatch == "environment":
        completed["environment"]["toolchain"] = "foreign"
    elif mismatch == "state-format":
        completed["state_root_format"] = "v3"
    elif mismatch == "before-pre":
        pending.update(started_at="2026-09-21T00:00:00Z", ended_at="2026-09-21T00:00:00Z")
    elif mismatch == "after-action-start":
        pending.update(started_at="2026-09-21T00:00:04Z", ended_at="2026-09-21T00:00:04Z")
    elif mismatch == "events-bytes":
        (tmp_path / events).write_bytes(raw + b"\n")
    with pytest.raises(writer.ManifestRefused, match="unresolved operational attempt"):
        writer._require_operational_attempt_continuity(
            tmp_path, pending, completed, checker=checker
        )


@pytest.mark.parametrize("end", ["00:00:01", "00:20:00"])
def test_manifest_window_must_match_every_observation(evidence, end):
    root, proof, binding, result, artifacts = evidence
    with pytest.raises(ValueError, match="execution window"):
        module.derive_operational_result(
            root,
            proof,
            result,
            artifacts,
            binding,
            window=("2026-09-21T00:00:00+00:00", f"2026-09-21T{end}+00:00"),
        )


def test_target_summary_cannot_relabel_the_archived_contract(evidence):
    root, proof, binding, result, artifacts = evidence
    result["target"]["state_root"] = "/unrelated/state"
    with pytest.raises(ValueError, match="target summary"):
        module.derive_operational_result(root, proof, result, artifacts, binding)


@pytest.mark.parametrize(
    "field", ("state_root", "binary_path", "config_sha256", "release_manifest_sha256")
)
def test_aggregate_requires_one_target_and_configuration(field):
    checker = module._checker()
    root = Path(module.__file__).resolve().parents[2]
    registry = checker._read_toml(root / "tools/ci/proof-authority.toml")
    proofs = {item["id"]: item for item in registry["proofs"]}
    source = {"head": "a" * 40, "dirty_digest": "sha256:" + "0" * 64}
    pair = {
        "repository": "github:josongmin/semantica-codegraph-v2",
        "remote_identity_digest": "sha256:" + "1" * 64,
        "source": source,
        "dependency_lock": {"path": "packages/analysis/quanta-v2/Cargo.lock", "sha256": "2" * 64},
    }
    payload = {
        "source": source,
        "source_pair": pair,
        "dependency_receipts": [],
        "daemon_binary": {"path": "artifacts/binary", "sha256": "3" * 64},
        "environment": {
            "host": {"profile": "linux-production-like", "identity_digest": "sha256:" + "4" * 64}
        },
        "state_root_format": "v2",
        "execution_result": {
            "kind": "operational",
            "target": {
                "host_identity_digest": "sha256:" + "4" * 64,
                "binary_path": "/opt/quanta/searchd",
                "config_path": "/etc/quanta/config",
                "state_root": "/var/lib/quanta/state",
                "config_sha256": "5" * 64,
                "release_manifest_sha256": "6" * 64,
            },
        },
    }
    payloads = {proof_id: copy.deepcopy(payload) for proof_id in module.ACTIONS}
    assert (
        checker.check_aggregate(payloads, selected_digests={}, proof_by_id=proofs, path=root) == []
    )
    payloads["p11-activation"]["execution_result"]["target"][field] = "different"
    findings = checker.check_aggregate(payloads, selected_digests={}, proof_by_id=proofs, path=root)
    assert any("one target and configuration" in item.message for item in findings)


def test_p11_action_cannot_be_promoted_as_a_test_proof():
    checker = module._checker()
    root = Path(module.__file__).resolve().parents[2]
    registry = checker._read_toml(root / "tools/ci/proof-authority.toml")
    proof = next(item for item in registry["proofs"] if item["id"] == "p11-deployment")
    proof["execution_mode"] = "test-authority"
    findings = checker.check_registry(
        registry, root=root, path=root / "tools/ci/proof-authority.toml"
    )
    assert any(
        "P11 actions require operational-action mode" in finding.message for finding in findings
    )


def test_archiving_actor_source_never_hides_dirty_code(tmp_path, monkeypatch):
    from tools.ci.tests.test_write_proof_manifest import _build_fixture_root, _run

    root, registry = _build_fixture_root(tmp_path)
    binary = root / "bin/searchd"
    binary.parent.mkdir()
    binary.write_bytes(b"release-daemon")
    contract_path = install_contract(root, "p11-deployment")
    _run(root, "git", "add", ".")
    _run(root, "git", "commit", "-qm", "independent operational fixture sources")
    proof = next(item for item in registry["proofs"] if item["id"] == "p11-deployment")
    proof.update(
        authority_state="executable",
        operational_contract=contract_path,
        attestation_public_key=keypair()[0],
    )
    proof.pop("staged_reason")
    contract = json.loads((root / contract_path).read_text())
    actor = root / contract["actors"]["action"]
    actor.write_text(actor.read_text() + "# uncommitted operational change\n")
    writer, checker = module._writer(), module._checker()
    environment = {
        "toolchain": "fixture",
        "features": [],
        "os": "linux",
        "arch": "fixture",
        "host": {
            "profile": "linux-production-like",
            "cpu_count": 1,
            "memory_bytes": 1,
            "identity_digest": "sha256:" + "3" * 64,
        },
    }
    monkeypatch.setattr(writer, "_host_environment", lambda value: environment)
    monkeypatch.setattr(
        writer, "_resolve_source_pair", lambda *a, **k: {"source": {"head": "b" * 40}}
    )
    monkeypatch.setattr(writer, "_resolve_dependencies", lambda *a, **k: [])
    terminal = {
        "status": "passed",
        "counts": module.PASSED_ACTION_COUNTS,
        "environment": environment,
        "daemon_binary": "bin/searchd",
        "state_root_format": "v2",
        "inputs": dict.fromkeys(("fixture", "corpus", "config", "model", "provider")),
        "started_at": "2026-09-21T00:00:00+00:00",
        "ended_at": "2026-09-21T00:00:06+00:00",
        "artifacts": [contract_path, *contract["actors"].values()],
    }
    payload, _ = writer.build_manifest(
        root=root,
        proof=proof,
        proof_by_id={proof["id"]: proof},
        terminal=terminal,
        checker=checker,
        paired_checkout=None,
    )
    assert payload["source"]["dirty_digest"] != checker.CLEAN_DIRTY_DIGEST


def test_p00_collection_and_execution_select_the_same_owner_files():
    root = Path(module.__file__).resolve().parents[2]
    recipe = (root / "Justfile").read_text().split("proof-p00-authority-freeze:", 1)[1]
    recipe = recipe.split("\nproof-p12a-proof-infrastructure:", 1)[0]
    lines = recipe.splitlines()
    collection = next(line for line in lines if "collect-pytest" in line)
    pattern = r"tools/ci/tests/test_[a-z0-9_]+\.py"
    collected = set(re.findall(pattern, collection))
    executed = set(re.findall(pattern, "\n".join(line for line in lines if line != collection)))
    assert collected == executed
    assert "tools/ci/tests/test_proof_operational_result.py" in collected


def test_registered_issuer_uses_only_its_signing_agent(tmp_path, monkeypatch):
    import os
    import tempfile
    import time

    key, secret = keypair()
    message = b'{"selected":"pre/action/post"}'
    signer = module.p11_attestation
    monkeypatch.delenv(signer.SOCKET_ENV, raising=False)
    with pytest.raises(ValueError, match="agent required"):
        signer.sign(key, "p11-deployment", message)
    with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
        socket = Path(tmp) / "agent"
        with subprocess.Popen(
            ["/usr/bin/ssh-agent", "-D", "-a", str(socket)],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        ) as agent:
            try:
                deadline = time.monotonic() + 5
                while not socket.exists() and agent.poll() is None and time.monotonic() < deadline:
                    time.sleep(0.01)
                assert socket.exists()
                subprocess.run(
                    ["/usr/bin/ssh-add", "-"],
                    input=secret,
                    capture_output=True,
                    check=True,
                    env={"PATH": os.defpath, "SSH_AUTH_SOCK": str(socket)},
                )
                monkeypatch.setenv(signer.SOCKET_ENV, str(socket))
                signature = signer.sign(key, "p11-deployment", message)
            finally:
                agent.terminate()
    signer.verify(key, "p11-deployment", message, signature)
    for identity, raw in (("p11-rollback", message), ("p11-deployment", b"changed")):
        with pytest.raises(ValueError, match="attestation"):
            signer.verify(key, identity, raw, signature)


def test_signer_rejects_a_signature_for_a_different_statement(tmp_path, monkeypatch):
    signer = module.p11_attestation
    key, _ = keypair()
    proof_id = "p11-deployment"
    stale_signature = sign_statement(key, proof_id, b"old statement")
    run_keygen = signer._keygen

    def keygen(args, message, *, socket=None):
        if args[:2] == ["-Y", "sign"]:
            assert socket == str(tmp_path / "signer.sock")
            return stale_signature
        return run_keygen(args, message, socket=socket)

    monkeypatch.setattr(signer, "_keygen", keygen)
    with pytest.raises(ValueError, match="attestation could not be signed or verified"):
        signer.sign(key, proof_id, b"current statement", socket=str(tmp_path / "signer.sock"))


@pytest.mark.parametrize("changed", ["actor", "request", None])
def test_child_consumes_only_the_verified_actor_and_request(tmp_path, changed):
    import sys

    actor = tmp_path / "observe.py"
    request = tmp_path / "request.json"
    actor.write_text(
        "from pathlib import Path\n"
        "import sys\n"
        "assert Path(__file__).parent.resolve() not in [Path(p).resolve() for p in sys.path]\n"
        "print(Path(sys.argv[2]).read_text())\n"
    )
    request.write_text("original request")
    argv = module.actor_argv(
        sys.executable, actor, digest(actor.read_bytes()), request, digest(request.read_bytes())
    )
    if changed == "actor":
        actor.write_text(actor.read_text() + "\n")
    elif changed == "request":
        request.write_text("changed request")
    observed = subprocess.run(argv, capture_output=True, text=True)
    if changed:
        assert observed.returncode != 0 and observed.stdout == ""
        assert "registered operational input changed" in observed.stderr
    else:
        assert observed.returncode == 0 and observed.stdout == "original request\n"


def test_missing_producer_identity_refuses_before_operational_process(evidence, monkeypatch):
    root, proof, binding, _, _ = evidence
    monkeypatch.delenv(module.p11_attestation.SOCKET_ENV, raising=False)
    monkeypatch.setattr(module, "observed_host_identity", lambda: binding["host_identity_digest"])
    monkeypatch.setattr(module, "_check_source_binding", lambda *a: None)
    monkeypatch.setattr(
        module, "execute", lambda *a, **k: pytest.fail("unexpected actor execution")
    )
    with pytest.raises(ValueError, match="agent required"):
        run_fixture_action(
            root,
            proof,
            binding,
            root / "raw-missing-issuer",
            paired_checkout=root / "pair",
            before_action=lambda: None,
        )
    assert not (root / "raw-missing-issuer").exists()
