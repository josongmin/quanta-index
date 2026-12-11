#!/usr/bin/env python3
"""Validate SEP-21 proof authority and source-bound proof manifests."""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import os
import re
import shlex
import stat
import subprocess
import sys
import tempfile
from collections.abc import Callable, Iterable
from dataclasses import dataclass
from datetime import datetime, timezone
from functools import cache
from pathlib import Path, PurePosixPath
from typing import Any

try:
    import tomllib
except ModuleNotFoundError:  # pragma: no cover - Python 3.10 compatibility
    import tomli as tomllib


ROOT = Path(__file__).resolve().parents[3]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
from tools.ci.daemon_execution_evidence import (  # noqa: E402
    NATIVE_RELEASE_SCOPES,
    NATIVE_STATE_FORMAT_SOURCE,
    P04_PROOF,
    P07_PROOF,
    P10_PROOF,
    R5_PROOF,
    daemon_witness_specs,
    native_state_root_format,
    p07_provider_approval_digest,
    r5_cases,
)
from tools.ci.proof_json import parse_proof_json  # noqa: E402
from tools.ci.proof_run_source import (  # noqa: E402
    BOUND_OWNER_SCOPES,
    BOUND_RUN_PROOFS,
    ProofRunSource,
)
from tools.ci.proof_store_lock import (  # noqa: E402
    ProofStoreLease,
    ProofStoreLockRefused,
    proof_store_lock,
)

REGISTRY_PATH = ROOT / "tools/ci/proof-authority.toml"
SCHEMA_PATH = ROOT / "tools/ci/proof-manifest.schema.json"
HANDOFF_VALIDATION_PATH = ROOT / "tools/ci/lint/handoff_validation.py"


def _load_handoff_validation():
    spec = importlib.util.spec_from_file_location(
        "quanta_handoff_validation_for_proof", HANDOFF_VALIDATION_PATH
    )
    if spec is None or spec.loader is None:
        raise ValueError(f"cannot load handoff validator: {HANDOFF_VALIDATION_PATH}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


HANDOFF_VALIDATION = _load_handoff_validation()
FAMILIES = frozenset("SUADPFQX")
CHECKPOINTS = ("M0", "M1", "M2", "M3", "M4", "M5")
GATES = frozenset(("pr", "merge", "correctness", "release"))
AUTHORITY_STATES = frozenset(("executable", "staged"))
EXECUTION_MODES = frozenset(("test-authority", "non-test-assertion", "operational-action"))
VERDICTS = frozenset(("CODE_QUALIFIED", "DEPLOYED", "ACTIVATED", "ROLLBACK_PROVEN"))
PROOF_ID_RE = re.compile(r"^[a-z0-9][a-z0-9-]+$")
TICKET_RE = re.compile(r"^S21-(?:0[0-9]|1[0-3])$")
DIGEST_RE = re.compile(r"^[0-9a-f]{64}$")
PAIRED_REPOSITORY = "github:josongmin/semantica-codegraph-v2"
PAIRED_DEPENDENCY_LOCK = "packages/analysis/quanta-v2/Cargo.lock"
ERROR_INVENTORY_PATH = "artifacts/sep-21/p00/error-authority-inventory.json"
SOURCE_BINDING_DOMAIN = "quanta-proof-source-binding-v1"
PROOF_ARCHIVE_ROOT = PurePosixPath("artifacts/proof-authority/archive")
EVIDENCE_ARCHIVE_ROOT = PurePosixPath("artifacts/proof-authority/evidence")
BINARY_ARCHIVE_ROOT = PurePosixPath("artifacts/proof-authority/binaries")
CLEAN_DIRTY_DIGEST = "sha256:" + hashlib.sha256(b"quanta-index-dirty-v2\0").hexdigest()
EXPECTED_PROOF_DEPENDENCIES: dict[str, list[str]] = {
    "p00-authority-freeze": [],
    "p01-canonical-identity": ["p00-authority-freeze"],
    "p02b-operation-journal": ["p01-canonical-identity"],
    "p03-candidate-activation-owner": ["p02b-operation-journal"],
    "p03-candidate-activation": ["p03-candidate-activation-owner"],
    "p04-read-view-lifetime-owner": ["p03-candidate-activation-owner"],
    "p04-read-view-lifetime": ["p04-read-view-lifetime-owner", "p03-candidate-activation"],
    "p05-query-truth-owner": ["p04-read-view-lifetime-owner"],
    "p05-query-truth": ["p05-query-truth-owner", "p04-read-view-lifetime"],
    "p06-sdk-binding-owner": ["p05-query-truth-owner"],
    "p06-sdk-binding": ["p06-sdk-binding-owner", "p05-query-truth"],
    "p07-provider-boundary-owner": ["p06-sdk-binding-owner"],
    "p07-provider-boundary": ["p07-provider-boundary-owner", "p06-sdk-binding"],
    "p08-runtime-supervisor-owner": ["p07-provider-boundary-owner"],
    "p08-runtime-supervisor": ["p08-runtime-supervisor-owner", "p07-provider-boundary"],
    "p09-control-readiness-owner": ["p08-runtime-supervisor-owner"],
    "p09-control-readiness": ["p09-control-readiness-owner", "p08-runtime-supervisor"],
    "p10-state-migration-owner": ["p09-control-readiness-owner"],
    "p10-state-migration": ["p10-state-migration-owner", "p09-control-readiness"],
    "p11-cross-repo-cutover": ["p10-state-migration"],
    "p11-deployment": ["p11-cross-repo-cutover"],
    "p11-activation": ["p11-deployment"],
    "p11-rollback": ["p10-state-migration", "p11-activation"],
    "p12a-proof-infrastructure": [],
}
EXPECTED_VERDICT_PROOFS: dict[str, list[str]] = {
    "CODE_QUALIFIED": [
        "p00-authority-freeze",
        "p01-canonical-identity",
        "p02b-operation-journal",
        "p03-candidate-activation-owner",
        "p03-candidate-activation",
        "p04-read-view-lifetime-owner",
        "p04-read-view-lifetime",
        "p05-query-truth-owner",
        "p05-query-truth",
        "p06-sdk-binding-owner",
        "p06-sdk-binding",
        "p07-provider-boundary-owner",
        "p07-provider-boundary",
        "p08-runtime-supervisor-owner",
        "p08-runtime-supervisor",
        "p09-control-readiness-owner",
        "p09-control-readiness",
        "p10-state-migration-owner",
        "p10-state-migration",
        "p11-cross-repo-cutover",
    ],
    "DEPLOYED": ["p11-deployment"],
    "ACTIVATED": ["p11-activation"],
    "ROLLBACK_PROVEN": ["p10-state-migration", "p11-rollback"],
}
EXPECTED_P12A_TEST_TARGETS = [
    "proof-aggregate-python-owner",
    "proof-handoff-cli-python-owner",
    "proof-handoff-chain-python-owner",
    "proof-authority-python-owner",
    "proof-manifest-python-owner",
    "proof-execution-result-python-owner",
    "proof-operational-result-python-owner",
    "proof-paired-cargo-resolution-python-owner",
    "proof-paired-r5-result-python-owner",
    "proof-local-scope-runner-python-owner",
]
NATIVE_CATALOG_OWNER_CASES = {
    "p03-candidate-activation-owner": [
        "bootstrap_confirmation_and_genesis_publication_transfer_root_custody_atomically",
        "forged_bootstrap_reference_and_wrong_root_cannot_publish",
        "missing_root_conflict_and_stale_fence_leave_pending_unpublished",
        "recovery_claim_honors_deadline_and_preserves_commit_boundary",
        "restart_replays_original_receipt_and_preserves_exact_old_view",
        "shared_object_in_two_view_slots_keeps_distinct_logical_identity_and_old_pin",
    ],
    "p04-read-view-lifetime-owner": [
        "exact_tail_policy_is_atomic_monotone_and_preserves_existing_pin",
        "read_pin_digest_binds_exact_view_sequence",
        "read_ticket_acquire_cancel_before_commit_rolls_back_pin",
        "read_ticket_acquire_returns_committed_pin_after_commit_hook_cancels",
        "shared_object_in_two_view_slots_keeps_distinct_logical_identity_and_old_pin",
        "view_retirement_pages_skip_live_pin_and_pending_work_then_retry_after_restart",
    ],
}
P02B_NATIVE_CASES = [
    "missing_root_conflict_and_stale_fence_leave_pending_unpublished",
    "restart_replays_original_receipt_and_preserves_exact_old_view",
    "terminal_custody_budget_failure_rolls_back_and_refusal_replays",
    "terminal_operation_replays_digest_and_receipt_without_request_object",
]
OPERATIONAL_HOST_PROOFS = frozenset(("p11-deployment", "p11-activation", "p11-rollback"))
P11_RELEASE_PROOFS = OPERATIONAL_HOST_PROOFS | {"p11-cross-repo-cutover"}
STREAM_CHUNK_SIZE = 1024 * 1024


@dataclass(frozen=True)
class Finding:
    path: Path
    message: str

    def render(self) -> str:
        return f"{self.path}: {self.message}"


def _read_toml(path: Path) -> dict[str, Any]:
    with path.open("rb") as handle:
        value = tomllib.load(handle)
    if not isinstance(value, dict):
        raise ValueError("registry root is not a table")
    return value


def _read_json(path: Path) -> Any:
    return parse_proof_json(path.read_text(encoding="utf-8"))


def _python_target_has_passed_case(path: str, passed_cases: set[tuple[str, str]]) -> bool:
    """Bind a Python target to the complete JUnit module path, not its basename."""
    if not path.startswith("tools/ci/tests/test_") or not path.endswith(".py"):
        raise ValueError(f"invalid Python test target path: {path!r}")
    module = path[:-3].replace("/", ".")
    return any(
        runner == "pytest-junit" and name.startswith(f"{module}.") for runner, name in passed_cases
    )


def _nextest_case_groups(proof: dict[str, Any], field: str) -> dict[str, list[str]]:
    groups = proof.get(field, {})
    if not isinstance(groups, dict):
        raise ValueError(f"{field} must be a table")
    for target, cases in groups.items():
        if not isinstance(target, str) or not target:
            raise ValueError(f"{field} requires non-empty target names")
        if (
            not isinstance(cases, list)
            or not cases
            or any(
                not isinstance(case, str)
                or not all(part.isidentifier() for part in case.split("::"))
                for case in cases
            )
            or len(set(cases)) != len(cases)
        ):
            raise ValueError(f"{field}.{target} must list unique Rust case names")
    return groups


def _require_passing_nextest_target(
    target_id: str,
    prefix: str,
    required_cases: Iterable[str],
    passed_cases: set[tuple[str, str]],
) -> None:
    passed_names = {
        name.removeprefix(prefix)
        for runner, name in passed_cases
        if runner == "nextest-jsonl" and name.startswith(prefix)
    }
    if not passed_names:
        raise ValueError(f"registered test target has no passing runner case: {target_id}")
    missing = sorted(set(required_cases) - passed_names)
    if missing:
        raise ValueError(f"registered nextest cases did not pass for {target_id}: {missing}")


def _require_exact_native_owner_cases(
    proof_id: str,
    required_lib_cases: dict[str, list[str]],
    passed_cases: set[tuple[str, str]],
) -> None:
    if proof_id == "p02b-operation-journal":
        required = set(required_lib_cases["quanta-index-catalog"])
        selected = {
            name.partition("$")[2]
            for runner, name in passed_cases
            if runner == "nextest-jsonl"
            and name.startswith("quanta-index-catalog::quanta_index_catalog$")
        }
        if selected != required:
            raise ValueError("P02B Native supplement selected tests differ from exact cases")
        return
    if proof_id not in NATIVE_CATALOG_OWNER_CASES:
        return
    required = set(required_lib_cases["quanta-index-catalog"])
    if (
        len(passed_cases) != len(required)
        or {
            name.partition("$")[2]
            for runner, name in passed_cases
            if runner == "nextest-jsonl" and name.startswith("quanta-index-catalog::")
        }
        != required
    ):
        raise ValueError("Native Catalog owner proof selected tests differ from exact cases")


def _just_recipe_body(
    root: Path,
    recipe: str,
    *,
    required_attribute: str | None = None,
) -> str | None:
    lines = (root / "Justfile").read_text(encoding="utf-8").splitlines()
    header = re.compile(rf"^{re.escape(recipe)}(?:\s+[^:]*)?:\s*(?:#.*)?$")
    for index, line in enumerate(lines):
        if header.fullmatch(line):
            if required_attribute and (
                index == 0 or lines[index - 1].strip() != required_attribute
            ):
                return None
            body: list[str] = []
            for candidate in lines[index + 1 :]:
                if candidate and not candidate[0].isspace():
                    break
                body.append(candidate.strip())
            return "\n".join(body)
    return None


def _recipe_selects_python_target(body: str, path: str) -> bool:
    for raw_line in re.sub(r"\\\r?\n[ \t]*", " ", body).splitlines():
        line = raw_line.lstrip("@").strip()
        if not line or line.startswith("#"):
            continue
        if any(operator in line for operator in ("||", "&&", ";", "|", "$(", "`")):
            continue
        try:
            tokens = shlex.split(line)
        except ValueError:
            continue
        if tokens[:6] == ["uv", "run", "--frozen", "--extra", "dev", "python"]:
            tokens = ["python3", *tokens[6:]]
        direct_pytest = tokens[:3] == ["python3", "-m", "pytest"]
        proof_runner = tokens[:3] == ["python3", "tools/ci/proof_execution_result.py", "run-p12a"]
        if not (direct_pytest or proof_runner):
            continue
        # A proof recipe must select whole test files. Pytest options such as
        # --lf and --stepwise can silently narrow that selection, so admit
        # only the quiet flag used by the canonical owner recipe.
        quiet_flags = {"-q", "--quiet"} if direct_pytest else set()
        selectors = [item for item in tokens[3:] if item not in quiet_flags]
        if any(
            re.fullmatch(r"tools/ci/tests/test_[a-z0-9_]+\.py", item) is None for item in selectors
        ):
            continue
        if path in selectors:
            return True
    return False


def check_registry(data: dict[str, Any], *, root: Path, path: Path) -> list[Finding]:
    findings: list[Finding] = []
    if data.get("schema") != 2:
        findings.append(Finding(path, "`schema` must be 2"))

    families = data.get("families")
    if not isinstance(families, dict):
        findings.append(Finding(path, "`families` must be a table"))
        families = {}
    family_ids = set(families)
    if family_ids != FAMILIES:
        findings.append(
            Finding(path, f"families must be exactly {sorted(FAMILIES)}, got {sorted(family_ids)}")
        )
    for family_id, family in families.items():
        if not isinstance(family, dict):
            findings.append(Finding(path, f"family {family_id!r} is not a table"))
            continue
        for field in ("name", "description"):
            if not isinstance(family.get(field), str) or not family[field].strip():
                findings.append(Finding(path, f"family {family_id!r} has no non-empty {field}"))

    proofs = data.get("proofs")
    if not isinstance(proofs, list) or not proofs:
        findings.append(Finding(path, "`proofs` must be a non-empty array of tables"))
        return findings
    test_authority_path = root / "tools/ci/test-authority.toml"
    try:
        test_authority = _read_toml(test_authority_path)
        known_rust_targets = {
            target.get("id")
            for section in ("integration_targets", "fuzz_targets")
            for target in test_authority.get(section, [])
            if isinstance(target, dict) and isinstance(target.get("id"), str)
        }
        python_target_paths = {
            target["id"]: target.get("path")
            for target in test_authority.get("python_targets", [])
            if isinstance(target, dict) and isinstance(target.get("id"), str)
        }
        known_test_targets = known_rust_targets | set(python_target_paths)
        target_binaries = {
            target["id"]: (target.get("owner"), target.get("target", Path(target["path"]).stem))
            for target in test_authority.get("integration_targets", [])
            if isinstance(target, dict)
            and isinstance(target.get("id"), str)
            and isinstance(target.get("path"), str)
        }
        local_scopes = test_authority.get("local_scopes", {})
        if not isinstance(local_scopes, dict):
            local_scopes = {}
        python_scopes = test_authority.get("python_scopes", {})
        if not isinstance(python_scopes, dict):
            python_scopes = {}
    except (OSError, ValueError, tomllib.TOMLDecodeError) as error:
        findings.append(Finding(test_authority_path, f"cannot load test authority: {error}"))
        known_test_targets = set()
        python_target_paths = {}
        target_binaries = {}
        local_scopes = {}
        python_scopes = {}

    def expand_scope(scope_id: str, active: set[str] | None = None) -> set[str]:
        active = set() if active is None else set(active)
        if scope_id in active:
            return set()
        active.add(scope_id)
        scope = local_scopes.get(scope_id)
        if not isinstance(scope, dict):
            return set()
        expanded = {target for target in scope.get("targets", []) if isinstance(target, str)}
        owners = {owner for owner in scope.get("owners", []) if isinstance(owner, str)}
        full_binaries = {target_binaries[t] for t in expanded if t in target_binaries}
        expanded.update(
            t
            for t, binary in target_binaries.items()
            if binary[0] in owners or binary in full_binaries
        )
        expanded.update(t for t in scope.get("module_targets", []) if isinstance(t, str))
        for included in scope.get("includes", []):
            if isinstance(included, str):
                expanded.update(expand_scope(included, active))
        return expanded

    seen_ids: set[str] = set()
    seen_artifacts: set[str] = set()
    tickets: set[str] = set()
    covered_families: set[str] = set()
    for index, proof in enumerate(proofs):
        where = f"proofs[{index}]"
        if not isinstance(proof, dict):
            findings.append(Finding(path, f"{where} is not a table"))
            continue
        for field in (
            "id",
            "authority_state",
            "execution_mode",
            "ticket",
            "family",
            "checkpoint",
            "owner",
            "command",
            "gate",
            "profile",
            "target",
            "filter",
            "source_binding",
            "binary_binding",
            "artifact_schema",
            "artifact",
            "required_host",
        ):
            if not isinstance(proof.get(field), str) or not proof[field].strip():
                findings.append(Finding(path, f"{where}.{field} must be a non-empty string"))
        proof_id = proof.get("id")
        if isinstance(proof_id, str):
            if not PROOF_ID_RE.fullmatch(proof_id):
                findings.append(
                    Finding(path, f"{where}.id {proof_id!r} is not canonical kebab-case")
                )
            if proof_id in seen_ids:
                findings.append(Finding(path, f"duplicate proof id {proof_id!r}"))
            seen_ids.add(proof_id)
        authority_state = proof.get("authority_state")
        execution_mode = proof.get("execution_mode")
        if proof_id in BOUND_RUN_PROOFS and proof.get("execution_source_binding") is not True:
            findings.append(Finding(path, f"{where} requires captured execution source binding"))
        if "execution_source_binding" in proof and (
            proof.get("execution_source_binding") is not True
            or execution_mode != "test-authority"
            or proof.get("source_binding") != "exact"
        ):
            findings.append(Finding(path, f"{where} has invalid execution_source_binding"))
        if proof_id == P07_PROOF and (
            authority_state == "executable" or "provider_approval_sha256" in proof
        ):
            try:
                p07_provider_approval_digest(proof)
            except ValueError as error:
                findings.append(Finding(path, str(error)))
        elif proof_id != P07_PROOF and "provider_approval_sha256" in proof:
            findings.append(Finding(path, "provider_approval_sha256 is reserved for P07"))
        if authority_state not in AUTHORITY_STATES:
            findings.append(Finding(path, f"{where}.authority_state is not registered"))
        if execution_mode not in EXECUTION_MODES:
            findings.append(Finding(path, f"{where}.execution_mode is not registered"))
        if proof_id in OPERATIONAL_HOST_PROOFS and execution_mode != "operational-action":
            findings.append(Finding(path, f"{where} P11 actions require operational-action mode"))
        if proof_id == "p11-cross-repo-cutover" and execution_mode != "test-authority":
            findings.append(
                Finding(path, f"{where} P11 paired runner requires test-authority mode")
            )
        if execution_mode == "operational-action":
            from tools.ci.proof_operational_result import ACTIONS, validate_contract

            if proof_id not in ACTIONS:
                findings.append(
                    Finding(path, f"{where} operational-action is reserved for P11 actions")
                )
            if authority_state == "executable":
                try:
                    contract_path = proof.get("operational_contract")
                    if not isinstance(contract_path, str):
                        raise ValueError(
                            "executable operational action lacks its registry-owned contract"
                        )
                    raw = HANDOFF_VALIDATION._read_repo_regular_bytes(
                        root, contract_path, label="operational contract"
                    )
                    validate_contract(root, proof, raw)
                except (OSError, ValueError, TypeError, KeyError) as error:
                    findings.append(Finding(path, f"{where} operational contract: {error}"))
            if proof.get("test_authority_targets"):
                findings.append(
                    Finding(path, f"{where} operational action cannot name test targets")
                )
        elif "operational_contract" in proof:
            findings.append(
                Finding(path, f"{where} operational contract requires operational-action mode")
            )
        staged_reason = proof.get("staged_reason")
        if authority_state == "staged":
            if not isinstance(staged_reason, str) or not staged_reason.strip():
                findings.append(
                    Finding(path, f"{where}.staged_reason must explain the missing authority")
                )
        elif "staged_reason" in proof:
            findings.append(Finding(path, f"{where}.staged_reason is forbidden when executable"))
        ticket = proof.get("ticket")
        if isinstance(ticket, str):
            if not TICKET_RE.fullmatch(ticket):
                findings.append(Finding(path, f"{where}.ticket {ticket!r} is not S21-00..S21-13"))
            tickets.add(ticket)
        family = proof.get("family")
        if isinstance(family, str):
            if family not in FAMILIES:
                findings.append(Finding(path, f"{where}.family {family!r} is not registered"))
            covered_families.add(family)
        checkpoint = proof.get("checkpoint")
        if isinstance(checkpoint, str) and checkpoint not in CHECKPOINTS:
            findings.append(Finding(path, f"{where}.checkpoint {checkpoint!r} is not M0..M5"))
        gate = proof.get("gate")
        if isinstance(gate, str) and gate not in GATES:
            findings.append(Finding(path, f"{where}.gate {gate!r} is not registered"))
        source_binding = proof.get("source_binding")
        if isinstance(source_binding, str) and source_binding not in {"exact", "exact-pair"}:
            findings.append(Finding(path, f"{where}.source_binding {source_binding!r} is invalid"))
        if source_binding == "exact":
            for field in ("paired_repository", "paired_dependency_lock"):
                if field in proof:
                    findings.append(
                        Finding(path, f"{where}.{field} is forbidden for exact source binding")
                    )
        elif source_binding == "exact-pair":
            if proof.get("paired_repository") != PAIRED_REPOSITORY:
                findings.append(
                    Finding(
                        path,
                        f"{where}.paired_repository must be {PAIRED_REPOSITORY!r}",
                    )
                )
            if proof.get("paired_dependency_lock") != PAIRED_DEPENDENCY_LOCK:
                findings.append(
                    Finding(
                        path,
                        f"{where}.paired_dependency_lock must be {PAIRED_DEPENDENCY_LOCK!r}",
                    )
                )
        if proof_id == "p12a-proof-infrastructure" and source_binding != "exact":
            findings.append(Finding(path, "P12A requires exact source binding"))
        binary_binding = proof.get("binary_binding")
        if isinstance(binary_binding, str) and binary_binding not in {"none", "release-daemon"}:
            findings.append(Finding(path, f"{where}.binary_binding {binary_binding!r} is invalid"))
        if proof_id in P11_RELEASE_PROOFS and (
            source_binding != "exact-pair"
            or binary_binding != "release-daemon"
            or proof.get("required_host") != "linux-production-like"
            or gate != "release"
        ):
            findings.append(
                Finding(path, f"{where} P11 requires exact-pair Linux release-daemon authority")
            )
        if family in {"P", "Q", "X"} and proof.get("required_host") != "linux-production-like":
            findings.append(
                Finding(path, f"{where} family {family} requires linux-production-like host")
            )
        if family in {"P", "X"} and binary_binding != "release-daemon":
            findings.append(
                Finding(path, f"{where} family {family} requires release-daemon binding")
            )
        artifact_schema = proof.get("artifact_schema")
        if isinstance(artifact_schema, str):
            try:
                _payload_sha256(root, artifact_schema, label="proof artifact schema")
            except (OSError, ValueError):
                findings.append(
                    Finding(
                        path,
                        f"{where}.artifact_schema does not exist or is unsafe: {artifact_schema}",
                    )
                )
        owner = proof.get("owner")
        if isinstance(owner, str) and owner and not (root / owner).is_file():
            findings.append(Finding(path, f"{where}.owner does not exist: {owner}"))
        artifact = proof.get("artifact")
        if isinstance(artifact, str):
            artifact_path = Path(artifact)
            if artifact_path.is_absolute() or ".." in artifact_path.parts:
                findings.append(
                    Finding(path, f"{where}.artifact must be repo-relative: {artifact}")
                )
            if artifact in seen_artifacts:
                findings.append(Finding(path, f"duplicate artifact path {artifact!r}"))
            seen_artifacts.add(artifact)
        test_targets = proof.get("test_authority_targets")
        if proof_id == "p12a-proof-infrastructure":
            infrastructure_scope = python_scopes.get(proof_id)
            if (
                test_targets != EXPECTED_P12A_TEST_TARGETS
                or proof.get("test_authority_scopes") != [proof_id]
                or not isinstance(infrastructure_scope, dict)
                or infrastructure_scope.get("targets") != test_targets
            ):
                findings.append(
                    Finding(
                        path, "P12A test authority targets differ from the fixed infrastructure set"
                    )
                )
        if not isinstance(test_targets, list) or any(
            not isinstance(item, str) for item in test_targets
        ):
            findings.append(
                Finding(path, f"{where}.test_authority_targets must be an array of strings")
            )
        else:
            for target_id in test_targets:
                if target_id not in known_test_targets:
                    findings.append(
                        Finding(
                            path,
                            f"{where} names unknown test-authority target {target_id!r}",
                        )
                    )
            required_lib_cases: dict[str, list[str]] = {}
            try:
                case_groups = _nextest_case_groups(proof, "required_nextest_cases")
                required_lib_cases = _nextest_case_groups(proof, "required_nextest_lib_cases")
                if proof_id == "p02b-operation-journal":
                    expected_cases = [
                        f"native::authority::tests::{case}" for case in P02B_NATIVE_CASES
                    ]
                    if (
                        proof.get("test_authority_scopes")
                        != ["p02b-operation-journal", "p02b-native-journal-lib"]
                        or test_targets != ["operation-journal-owner-v1"]
                        or required_lib_cases != {"quanta-index-catalog": expected_cases}
                        or proof.get("execution_source_binding") is not True
                        or expand_scope("p02b-operation-journal") != {"operation-journal-owner-v1"}
                        or expand_scope("p02b-native-journal-lib")
                    ):
                        raise ValueError(
                            "P02B requires generic journal and exact Native supplement"
                        )
                    native_source = (
                        root / "crates/quanta-index-catalog/src/native/authority.rs"
                    ).read_text(encoding="utf-8")
                    for case in P02B_NATIVE_CASES:
                        if re.search(rf"(?m)^    fn {re.escape(case)}\(", native_source) is None:
                            raise ValueError(f"P02B Native supplement case is absent: {case}")
                if proof_id in NATIVE_CATALOG_OWNER_CASES:
                    scope = next(
                        scope for scope, owner in BOUND_OWNER_SCOPES.items() if owner == proof_id
                    )
                    expected_cases = [
                        f"native::authority::tests::{case}"
                        for case in NATIVE_CATALOG_OWNER_CASES[proof_id]
                    ]
                    if (
                        execution_mode != "test-authority"
                        or proof.get("command") != f"just proof-{proof_id}"
                        or proof.get("owner")
                        != "crates/quanta-index-catalog/src/native/authority.rs"
                        or proof.get("test_authority_scopes") != [scope]
                        or test_targets
                        or required_lib_cases != {"quanta-index-catalog": expected_cases}
                        or proof.get("execution_source_binding") is not True
                        or source_binding != "exact"
                        or binary_binding != "none"
                        or proof.get("required_host") != "any"
                        or gate != "correctness"
                        or expand_scope(scope)
                    ):
                        raise ValueError(f"{proof_id} requires exact Native Catalog owner cases")
                    owner_source = (root / proof["owner"]).read_text(encoding="utf-8")
                    for case in NATIVE_CATALOG_OWNER_CASES[proof_id]:
                        if re.search(rf"(?m)^    fn {re.escape(case)}\(", owner_source) is None:
                            raise ValueError(f"{proof_id} Native owner case is absent: {case}")
                if proof_id == "p10-state-migration-owner" and set(case_groups) != set(
                    test_targets
                ):
                    findings.append(
                        Finding(path, f"{where} requires nextest cases for every registered target")
                    )
                for target_id in case_groups:
                    if (
                        execution_mode != "test-authority"
                        or target_id not in test_targets
                        or target_id not in target_binaries
                    ):
                        findings.append(
                            Finding(
                                path,
                                f"{where} names cases for unregistered Rust target {target_id!r}",
                            )
                        )
            except (OSError, ValueError) as error:
                findings.append(Finding(path, f"{where}.{error}"))
            paired_runner = proof_id == R5_PROOF
            try:
                for event in daemon_witness_specs(proof):
                    if not any(
                        event.startswith(f"{owner}::{binary}$")
                        for target_id in test_targets
                        for owner, binary in [target_binaries.get(target_id, (None, None))]
                    ):
                        raise ValueError(
                            f"{proof_id} observation is outside a registered test target: {event}"
                        )
                for scope, scope_proof in NATIVE_RELEASE_SCOPES.items():
                    if proof_id != scope_proof:
                        continue
                    if (
                        execution_mode != "test-authority"
                        or proof.get("command") != f"just proof-{proof_id}"
                        or proof.get("test_authority_scopes") != [scope]
                        or test_targets != ["searchd-runtime-native-product-process"]
                        or source_binding != "exact"
                        or binary_binding != "release-daemon"
                        or proof.get("required_host") != "linux-production-like"
                        or gate != "release"
                        or expand_scope(scope) != set(test_targets)
                    ):
                        label = str(proof_id).partition("-")[0].upper()
                        subject = {
                            P04_PROOF: "read-view",
                            P10_PROOF: "rebuild",
                        }.get(proof_id, scope.removesuffix("-release"))
                        raise ValueError(
                            f"{label} release proof must use its exact Native {subject} scope"
                        )
                if paired_runner:
                    r5_cases(proof)
            except ValueError as error:
                findings.append(Finding(path, str(error)))
            if paired_runner:
                try:
                    if authority_state == "executable":
                        from tools.ci.p11_attestation import public_key

                        public_key(proof.get("attestation_public_key"))
                    recipe = (
                        _just_recipe_body(
                            root,
                            "rust-verify-hellgate-cross-repo",
                            required_attribute="[positional-arguments]",
                        )
                        or ""
                    )
                    if (
                        proof.get("command") != "just rust-verify-hellgate-cross-repo"
                        or recipe.strip()
                        != '#!/bin/bash -p\nexec ./scripts/verify-repomap-cross-repo.sh "$1"'
                        or test_targets
                        or proof.get("test_authority_scopes")
                    ):
                        raise ValueError(
                            "P11 paired runner must use its registered cross-repo recipe and external witnesses"
                        )
                except (OSError, ValueError) as error:
                    findings.append(Finding(path, str(error)))
            if (
                authority_state == "executable"
                and execution_mode == "test-authority"
                and not paired_runner
                and not test_targets
                and proof_id not in NATIVE_CATALOG_OWNER_CASES
            ):
                findings.append(
                    Finding(
                        path,
                        f"{where} executable test-authority proof requires at least one target",
                    )
                )
            if (
                authority_state == "executable"
                and execution_mode == "test-authority"
                and not paired_runner
            ):
                scopes = proof.get("test_authority_scopes")
                python_only = bool(test_targets) and all(
                    target_id in python_target_paths for target_id in test_targets
                )
                if (
                    any(target_id in python_target_paths for target_id in test_targets)
                    and not python_only
                ):
                    findings.append(
                        Finding(path, f"{where} cannot mix Python and Cargo test targets")
                    )
                selected_scopes = python_scopes if python_only else local_scopes
                if (
                    not isinstance(scopes, list)
                    or not scopes
                    or any(not isinstance(scope, str) or not scope for scope in scopes)
                ):
                    findings.append(
                        Finding(
                            path,
                            f"{where} executable test-authority proof requires non-empty test_authority_scopes",
                        )
                    )
                else:
                    unknown_scopes = set(scopes) - set(selected_scopes)
                    if unknown_scopes:
                        findings.append(
                            Finding(
                                path,
                                f"{where} names unknown {'python' if python_only else 'local'} scopes {sorted(unknown_scopes)}",
                            )
                        )
                    expanded_targets: set[str] = set()
                    lib_packages: set[str] = set()
                    for scope in scopes:
                        if python_only:
                            selected = python_scopes.get(scope)
                            if isinstance(selected, dict):
                                expanded_targets.update(
                                    target
                                    for target in selected.get("targets", [])
                                    if isinstance(target, str)
                                )
                        else:
                            expanded_targets.update(expand_scope(scope))
                            selected = local_scopes.get(scope)
                            if isinstance(selected, dict) and selected.get("lib") is True:
                                packages = selected.get("packages")
                                if isinstance(packages, list):
                                    lib_packages.update(
                                        package for package in packages if isinstance(package, str)
                                    )
                    uncovered = set(test_targets) - expanded_targets
                    if uncovered:
                        findings.append(
                            Finding(
                                path,
                                f"{where} targets are not selected by declared scopes: {sorted(uncovered)}",
                            )
                        )
                    if required_lib_cases or proof_id == "p10-state-migration-owner":
                        if not lib_packages or set(required_lib_cases) != lib_packages:
                            findings.append(
                                Finding(
                                    path,
                                    f"{where} requires nextest lib cases for every declared library package",
                                )
                            )
                command = proof.get("command")
                profile = proof.get("profile")
                profile_match = (
                    re.fullmatch(r"just rust-profile ([a-z0-9-]+)", command)
                    if isinstance(command, str)
                    else None
                )
                if profile_match is not None:
                    if python_only:
                        findings.append(
                            Finding(
                                path, f"{where} Python targets require a dedicated proof recipe"
                            )
                        )
                    command_profile = profile_match.group(1)
                    expected_scope = command_profile.removeprefix("test-")
                    if profile != command_profile:
                        findings.append(Finding(path, f"{where} command/profile binding differs"))
                    if not isinstance(scopes, list) or expected_scope not in scopes:
                        findings.append(
                            Finding(
                                path,
                                f"{where} rust profile does not name its local scope {expected_scope!r}",
                            )
                        )
                elif not isinstance(command, str) or not command.startswith("just proof-"):
                    findings.append(
                        Finding(
                            path,
                            f"{where} executable test authority requires a canonical rust profile or dedicated proof recipe",
                        )
                    )
                else:
                    recipe = command.removeprefix("just ")
                    try:
                        recipe_body = _just_recipe_body(root, recipe)
                    except OSError as error:
                        findings.append(Finding(path, f"cannot read Justfile: {error}"))
                        recipe_body = None
                    if recipe_body is None:
                        findings.append(
                            Finding(
                                path, f"{where} dedicated proof recipe does not exist: {recipe}"
                            )
                        )
                    elif isinstance(scopes, list):
                        if python_only:
                            missing_targets = [
                                target_id
                                for target_id in test_targets
                                if not isinstance(python_target_paths.get(target_id), str)
                                or not _recipe_selects_python_target(
                                    recipe_body, python_target_paths[target_id]
                                )
                            ]
                            if missing_targets:
                                findings.append(
                                    Finding(
                                        path,
                                        f"{where} dedicated proof recipe does not execute Python targets {missing_targets}",
                                    )
                                )
                        else:
                            missing_scope_calls = [
                                scope
                                for scope in scopes
                                if not any(
                                    re.fullmatch(
                                        rf"@?just rust-profile test-{re.escape(scope)}",
                                        line,
                                    )
                                    for line in recipe_body.splitlines()
                                )
                            ]
                            if missing_scope_calls:
                                findings.append(
                                    Finding(
                                        path,
                                        f"{where} dedicated proof recipe does not execute scopes {missing_scope_calls}",
                                    )
                                )
            if execution_mode in {"non-test-assertion", "aggregate"} and test_targets:
                findings.append(
                    Finding(path, f"{where} {execution_mode} proof cannot name test targets")
                )
        if execution_mode == "non-test-assertion" and proof_id != "p00-authority-freeze":
            findings.append(Finding(path, f"{where} non-test-assertion is reserved for P00"))
        if (
            proof_id == "p00-authority-freeze"
            and proof.get("command") != "just proof-p00-authority-freeze"
        ):
            findings.append(Finding(path, f"{where} must use the composite P00 authority recipe"))
        dependencies = proof.get("dependencies")
        if not isinstance(dependencies, list) or any(
            not isinstance(item, str) for item in dependencies
        ):
            findings.append(Finding(path, f"{where}.dependencies must be an array of proof IDs"))

    # S21-03/P02A is a retired RepoMap proof. Historical handoffs remain
    # validated against the registry committed at their result SHA.
    expected_tickets = {f"S21-{index:02d}" for index in range(14)} - {"S21-03"}
    if seen_ids != set(EXPECTED_PROOF_DEPENDENCIES):
        findings.append(
            Finding(
                path,
                "proof IDs differ from canonical SEP-21 graph: "
                f"missing={sorted(set(EXPECTED_PROOF_DEPENDENCIES) - seen_ids)} "
                f"extra={sorted(seen_ids - set(EXPECTED_PROOF_DEPENDENCIES))}",
            )
        )
    for index, proof in enumerate(proofs):
        if not isinstance(proof, dict) or not isinstance(proof.get("id"), str):
            continue
        expected_dependencies = EXPECTED_PROOF_DEPENDENCIES.get(proof["id"])
        if expected_dependencies is not None and proof.get("dependencies") != expected_dependencies:
            findings.append(
                Finding(
                    path,
                    f"proofs[{index}].dependencies differ from canonical SEP-21 graph",
                )
            )
    if tickets != expected_tickets:
        findings.append(
            Finding(
                path,
                f"current proof tickets differ from SEP-21 after S21-03 retirement; missing={sorted(expected_tickets - tickets)} extra={sorted(tickets - expected_tickets)}",
            )
        )
    if covered_families != FAMILIES:
        findings.append(
            Finding(
                path,
                f"proofs must cover every family; missing={sorted(FAMILIES - covered_families)}",
            )
        )
    proof_by_id = {
        proof["id"]: proof
        for proof in proofs
        if isinstance(proof, dict) and isinstance(proof.get("id"), str)
    }
    for proof_id, proof in proof_by_id.items():
        for dependency in proof.get("dependencies", []):
            if dependency not in proof_by_id:
                findings.append(
                    Finding(path, f"proof {proof_id!r} depends on unknown proof {dependency!r}")
                )

    visiting: set[str] = set()
    visited: set[str] = set()

    def visit(proof_id: str) -> None:
        if proof_id in visited:
            return
        if proof_id in visiting:
            findings.append(Finding(path, f"proof dependency cycle reaches {proof_id!r}"))
            return
        visiting.add(proof_id)
        for dependency in proof_by_id[proof_id].get("dependencies", []):
            if dependency in proof_by_id:
                visit(dependency)
        visiting.remove(proof_id)
        visited.add(proof_id)

    for proof_id in proof_by_id:
        visit(proof_id)

    aggregate = data.get("aggregate")
    if not isinstance(aggregate, dict):
        findings.append(Finding(path, "`aggregate` must be a table"))
    else:
        expected = {
            "id",
            "source_binding",
            "paired_repository",
            "paired_dependency_lock",
            "prerequisites",
            "schema",
            "artifact",
            "verdicts",
        }
        if set(aggregate) != expected:
            findings.append(
                Finding(path, "aggregate keys differ from canonical release aggregate authority")
            )
        if aggregate.get("id") != "p12-release-aggregate":
            findings.append(Finding(path, "aggregate.id must be p12-release-aggregate"))
        if aggregate.get("source_binding") != "exact-pair":
            findings.append(Finding(path, "aggregate.source_binding must be exact-pair"))
        if aggregate.get("paired_repository") != PAIRED_REPOSITORY:
            findings.append(Finding(path, "aggregate.paired_repository differs from authority"))
        if aggregate.get("paired_dependency_lock") != PAIRED_DEPENDENCY_LOCK:
            findings.append(
                Finding(path, "aggregate.paired_dependency_lock differs from authority")
            )
        if aggregate.get("prerequisites") != ["p12a-proof-infrastructure"]:
            findings.append(Finding(path, "aggregate.prerequisites must require P12A"))
        aggregate_schema = aggregate.get("schema")
        if isinstance(aggregate_schema, str):
            try:
                _payload_sha256(root, aggregate_schema, label="aggregate schema")
            except (OSError, ValueError):
                findings.append(
                    Finding(
                        path, f"aggregate.schema does not exist or is unsafe: {aggregate_schema}"
                    )
                )
        aggregate_artifact = aggregate.get("artifact")
        if isinstance(aggregate_artifact, str):
            artifact_relative = PurePosixPath(aggregate_artifact)
            if (
                not aggregate_artifact
                or "\\" in aggregate_artifact
                or artifact_relative.is_absolute()
                or ".." in artifact_relative.parts
                or artifact_relative.as_posix() != aggregate_artifact
                or aggregate_artifact in seen_artifacts
            ):
                findings.append(
                    Finding(path, "aggregate.artifact must be unique canonical repo-relative")
                )
        verdicts = aggregate.get("verdicts")
        if not isinstance(verdicts, dict) or set(verdicts) != VERDICTS:
            findings.append(Finding(path, f"aggregate verdicts must be exactly {sorted(VERDICTS)}"))
        else:
            if verdicts != EXPECTED_VERDICT_PROOFS:
                findings.append(
                    Finding(
                        path, "aggregate verdict proof sets differ from canonical SEP-21 meanings"
                    )
                )
            for verdict, requirements in verdicts.items():
                if (
                    not isinstance(requirements, list)
                    or not requirements
                    or any(not isinstance(item, str) for item in requirements)
                ):
                    findings.append(
                        Finding(path, f"aggregate verdict {verdict} requires proof IDs")
                    )
                    continue
                unknown = set(requirements) - set(proof_by_id)
                if unknown:
                    findings.append(
                        Finding(
                            path,
                            f"aggregate verdict {verdict} names unknown proofs {sorted(unknown)}",
                        )
                    )
    return findings


def _parse_time(value: str) -> datetime:
    return datetime.fromisoformat(value.replace("Z", "+00:00"))


def require_release_receipt_elapsed(payload: dict[str, Any]) -> None:
    """Require the release execution window to have closed on the current clock."""
    value = payload.get("ended_at")
    if not isinstance(value, str):
        raise ValueError("release receipt has no end time")
    ended_at = _parse_time(value)
    if ended_at.utcoffset() is None:
        raise ValueError("release receipt has no end time zone")
    if ended_at > datetime.now(timezone.utc):
        raise ValueError("release receipt ends in the future")


def _sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(STREAM_CHUNK_SIZE), b""):
            digest.update(chunk)
    return digest.hexdigest()


def source_binding_digest(payload: dict[str, Any]) -> str:
    """Return the versioned canonical digest for a manifest's complete source binding."""

    canonical = json.dumps(
        {
            "domain": SOURCE_BINDING_DOMAIN,
            "source": payload["source"],
            "source_pair": payload["source_pair"],
        },
        sort_keys=True,
        separators=(",", ":"),
        ensure_ascii=False,
    ).encode("utf-8")
    return hashlib.sha256(canonical).hexdigest()


def proof_archive_relative_path(payload: dict[str, Any], manifest_sha256: str) -> str:
    proof_id = payload["proof_id"]
    if not isinstance(proof_id, str) or PROOF_ID_RE.fullmatch(proof_id) is None:
        raise ValueError(f"manifest proof_id is not canonical: {proof_id!r}")
    if DIGEST_RE.fullmatch(manifest_sha256) is None:
        raise ValueError(f"manifest digest is not canonical: {manifest_sha256!r}")
    return (
        PROOF_ARCHIVE_ROOT / proof_id / source_binding_digest(payload) / f"{manifest_sha256}.json"
    ).as_posix()


def archive_index_digests(index: dict, proof_id: str, source_binding: str) -> list[str]:
    if not isinstance(index, dict) or set(index) != {
        "schema_version",
        "proof_id",
        "source_binding_digest",
        "manifest_digests",
    }:
        raise ValueError("immutable proof archive index authority is invalid")
    digests = index["manifest_digests"]
    if (
        type(index["schema_version"]) is not int
        or index["schema_version"] != 1
        or index["proof_id"] != proof_id
        or index["source_binding_digest"] != source_binding
        or not isinstance(digests, list)
        or any(not isinstance(d, str) or DIGEST_RE.fullmatch(d) is None for d in digests)
        or len(set(digests)) != len(digests)
    ):
        raise ValueError("immutable proof archive index authority is invalid")
    return digests


@dataclass(frozen=True)
class IndexedRelease:
    digest: str
    payload: dict[str, Any]
    ended_at: datetime


def _read_release_bucket(
    proof_dir: Path, binding: str, bucket_fd: int
) -> tuple[IndexedRelease | None, dict[str, tuple[int, ...] | None]]:
    proof_id = proof_dir.name
    observed_index = HANDOFF_VALIDATION._observe_output_regular(bucket_fd, "index.json")
    index_entry, index = observed_index
    entries = {"index.json": index_entry}
    if index is None:
        return None, entries  # A leaf can exist before the index commits it.
    digests = archive_index_digests(parse_proof_json(index), proof_id, binding)
    if not digests:
        raise ValueError(f"indexed release history for {proof_id} is empty")
    previous = None
    for digest in digests:
        name = f"{digest}.json"
        entry, raw = HANDOFF_VALIDATION._observe_output_regular(bucket_fd, name)
        if raw is None or hashlib.sha256(raw).hexdigest() != digest:
            raise ValueError(f"indexed release receipt is missing or changed: {name}")
        payload = parse_proof_json(raw)
        if (
            not isinstance(payload, dict)
            or payload.get("proof_id") != proof_id
            or proof_archive_relative_path(payload, digest)
            != (proof_dir / binding / name).as_posix()
        ):
            raise ValueError(f"indexed release receipt has the wrong archive identity: {name}")
        end = payload.get("ended_at")
        if not isinstance(end, str):
            raise ValueError(f"indexed release receipt has no end time: {name}")
        ended_at = _parse_time(end)
        if ended_at.utcoffset() is None:
            raise ValueError(f"indexed release receipt has no end time zone: {name}")
        if previous is not None and ended_at <= previous.ended_at:
            raise ValueError(
                f"indexed release history does not advance the execution window: {name}"
            )
        previous = IndexedRelease(digest, payload, ended_at)
        entries[name] = entry
    if HANDOFF_VALIDATION._observe_output_regular(bucket_fd, "index.json") != observed_index:
        raise ValueError(f"release index changed while reading its history: {proof_dir / binding}")
    return previous, entries


def _require_release_bucket_entries(
    bucket_fd: int, path: PurePosixPath, entries: dict[str, tuple[int, ...] | None]
) -> None:
    for name, entry in entries.items():
        try:
            current = HANDOFF_VALIDATION._output_entry_identity(
                os.stat(name, dir_fd=bucket_fd, follow_symlinks=False)
            )
        except FileNotFoundError:
            current = None
        if current != entry:
            label = "index" if name == "index.json" else "receipt"
            raise ValueError(f"release {label} changed during selection: {path / name}")


def latest_indexed_release(root: Path, proof_id: str) -> IndexedRelease | None:
    """Select one committed receipt across all provenance directories for this proof.

    The store has one current slot per proof. Branch and upstream metadata keep
    historical archive paths stable but cannot divide the publication order.
    """
    if proof_id not in P11_RELEASE_PROOFS:
        raise ValueError(f"unknown release receipt slot: {proof_id}")
    proof_dir = PROOF_ARCHIVE_ROOT / proof_id
    locator = (proof_dir / "index.json").as_posix()
    try:
        proof_fd = HANDOFF_VALIDATION._open_repo_output_parent(root, locator, create=False)
    except FileNotFoundError:
        return None
    latest = None
    ambiguous = False
    observed = {}
    try:
        for binding in sorted(os.listdir(proof_fd)):
            if not DIGEST_RE.fullmatch(binding):
                continue
            bucket_fd = os.open(
                binding, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=proof_fd
            )
            try:
                bucket = os.fstat(bucket_fd)
                candidate, entries = _read_release_bucket(proof_dir, binding, bucket_fd)
                observed[binding] = (bucket, entries)
            finally:
                os.close(bucket_fd)
            if candidate is None:
                continue
            if latest is None or candidate.ended_at > latest.ended_at:
                latest = candidate
                ambiguous = False
            elif candidate.ended_at == latest.ended_at:
                ambiguous = True
        # Recheck each index and the receipts it named after all histories were read.
        for binding, (bucket, entries) in observed.items():
            bucket_fd = os.open(
                binding, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=proof_fd
            )
            try:
                if not os.path.samestat(bucket, os.fstat(bucket_fd)):
                    raise ValueError(
                        f"release archive bucket changed during selection: {proof_dir / binding}"
                    )
                _require_release_bucket_entries(bucket_fd, proof_dir / binding, entries)
            finally:
                os.close(bucket_fd)
        if {name for name in os.listdir(proof_fd) if DIGEST_RE.fullmatch(name)} != observed.keys():
            raise ValueError(f"release archive buckets changed during selection: {proof_dir}")
        HANDOFF_VALIDATION._require_output_parent_identity(root, locator, proof_fd)
    finally:
        os.close(proof_fd)
    if ambiguous:
        raise ValueError(
            f"{proof_id} has multiple indexed release receipts for the latest end time"
        )
    return latest


def require_current_release(root: Path, payload: dict, digest: str) -> None:
    proof_id = payload["proof_id"]
    if proof_id not in P11_RELEASE_PROOFS:
        return
    latest = latest_indexed_release(root, proof_id)
    if latest is None or latest.digest != digest:
        raise ValueError(f"{proof_id} is not the latest indexed release receipt")
    if json.dumps(latest.payload, sort_keys=True) != json.dumps(payload, sort_keys=True):
        raise ValueError(f"{proof_id} indexed release receipt differs from current alias")
    # Rename makes the index visible before its directory entry is durable.
    # A reader can finish an interrupted publication only by syncing that bucket.
    relative = proof_archive_relative_path(payload, digest)
    parent = HANDOFF_VALIDATION._open_repo_output_parent(root, relative, create=False)
    try:
        name = Path(relative).name
        observed_index = HANDOFF_VALIDATION._observe_output_regular(parent, "index.json")
        observed_receipt = HANDOFF_VALIDATION._observe_output_regular(parent, name)
        _, index = observed_index
        _, raw = observed_receipt
        binding = source_binding_digest(payload)
        if (
            index is None
            or archive_index_digests(parse_proof_json(index), proof_id, binding)[-1:] != [digest]
            or raw is None
            or hashlib.sha256(raw).hexdigest() != digest
        ):
            raise ValueError(f"{proof_id} selected release bucket changed before durability check")
        os.fsync(parent)
        if HANDOFF_VALIDATION._observe_output_regular(parent, "index.json") != observed_index:
            raise ValueError(f"{proof_id} selected release index changed during durability check")
        if HANDOFF_VALIDATION._observe_output_regular(parent, name) != observed_receipt:
            raise ValueError(f"{proof_id} selected release receipt changed during durability check")
        latest = latest_indexed_release(root, proof_id)
        if latest is None or latest.digest != digest:
            raise ValueError(f"{proof_id} latest indexed release changed during durability check")
        HANDOFF_VALIDATION._require_output_parent_identity(root, relative, parent)
        require_release_receipt_elapsed(payload)
    finally:
        os.close(parent)


def require_current_release_alias(root: Path, payload: dict, digest: str, alias: str) -> None:
    """Require that the registered alias still names the validated release bytes."""
    require_current_release(root, payload, digest)
    receipt = _observe_registered_receipt(root, alias)
    if hashlib.sha256(receipt.raw).hexdigest() != digest:
        raise ValueError(f"current proof alias changed during validation: {alias}")


def content_archive_relative_path(kind: str, digest: str) -> str:
    """Return the canonical immutable path for evidence or a release binary."""

    if DIGEST_RE.fullmatch(digest) is None:
        raise ValueError(f"content digest is not canonical: {digest!r}")
    roots = {"evidence": EVIDENCE_ARCHIVE_ROOT, "binary": BINARY_ARCHIVE_ROOT}
    try:
        root = roots[kind]
    except KeyError as error:
        raise ValueError(f"unknown content archive kind: {kind!r}") from error
    return (root / digest).as_posix()


def _payload_repo_file(
    root: Path,
    value: str,
    *,
    label: str,
) -> tuple[Path | None, str | None]:
    """Keep an untrusted path lexical; opening it is the leaf reader's job."""

    if not isinstance(value, str):
        return None, f"{label} path must be canonical repo-relative: {value!r}"
    relative = PurePosixPath(value)
    if (
        not value
        or "\\" in value
        or relative.is_absolute()
        or ".." in relative.parts
        or relative.as_posix() != value
        or relative == PurePosixPath(".")
    ):
        return None, f"{label} path must be canonical repo-relative: {value!r}"
    return root.resolve() / Path(*relative.parts), None


def _payload_bytes(root: Path, value: str, *, label: str) -> bytes:
    return HANDOFF_VALIDATION._read_repo_regular_bytes(root.resolve(), value, label=label)


def _payload_entry_absent(root: Path, value: str, *, label: str) -> bool:
    """Only a genuinely absent entry is NOT_RUN; unsafe paths remain FAILED."""

    try:
        return not HANDOFF_VALIDATION._repo_entry_present_no_follow(
            root.resolve(), value, label=label
        )
    except (OSError, ValueError):
        return False


def _payload_sha256(root: Path, value: str, *, label: str) -> str:
    return HANDOFF_VALIDATION._sha256_repo_regular_file(root.resolve(), value, label=label)


def _payload_json(root: Path, value: str, *, label: str) -> Any:
    return parse_proof_json(_payload_bytes(root, value, label=label))


@dataclass(frozen=True)
class _RegisteredReceipt:
    parent: tuple[int, int]
    entry: tuple[int, ...]
    raw: bytes


def _observe_registered_receipt(root: Path, relative: str) -> _RegisteredReceipt:
    parent_fd = HANDOFF_VALIDATION._open_repo_output_parent(root, relative, create=False)
    try:
        parent = os.fstat(parent_fd)
        entry, raw = HANDOFF_VALIDATION._observe_output_regular(parent_fd, Path(relative).name)
        if entry is None or raw is None:
            raise FileNotFoundError(f"registered receipt is missing: {relative}")
        HANDOFF_VALIDATION._require_output_parent_identity(root, relative, parent_fd)
        return _RegisteredReceipt((parent.st_dev, parent.st_ino), entry, raw)
    finally:
        os.close(parent_fd)


def _check_registered_receipts(
    root: Path, observed: dict[str, _RegisteredReceipt]
) -> list[Finding]:
    findings = []
    for relative, receipt in observed.items():
        try:
            if _observe_registered_receipt(root, relative) != receipt:
                raise ValueError("file identity or bytes differ from the validated receipt")
        except (OSError, ValueError) as error:
            findings.append(
                Finding(root / relative, f"registered receipt changed before verdict: {error}")
            )
    return findings


def _check_p00_current_inventory(root: Path, artifacts: list[dict[str, Any]]) -> None:
    """Recompute the P00 discovery inventory when its source is bound."""

    import jsonschema

    matches = [item for item in artifacts if item["source_path"] == ERROR_INVENTORY_PATH]
    if len(matches) != 1:
        raise ValueError("P00 requires exactly one error-authority inventory artifact")
    inventory = _payload_json(root, matches[0]["path"], label="P00 inventory archive")
    schema = _payload_json(
        root, "tools/ci/error-authority-inventory.schema.json", label="P00 inventory schema"
    )
    try:
        jsonschema.Draft202012Validator(schema).validate(inventory)
    except jsonschema.ValidationError as error:
        raise ValueError(f"P00 inventory schema: {error.message}") from error
    if inventory.get("closed") is not False:
        raise ValueError("P00 discovery inventory cannot claim semantic closure")

    writer_path = root / "tools/ci/write-error-authority-inventory.py"
    spec = importlib.util.spec_from_file_location("quanta_p00_inventory_for_check", writer_path)
    if spec is None or spec.loader is None:
        raise ValueError(f"cannot load P00 inventory writer: {writer_path}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    if inventory != module.build_inventory(root):
        raise ValueError("P00 inventory differs from current source-bound discovery")


def _explicit_file_bytes(path: Path, *, label: str) -> bytes:
    """Read a caller-named diagnostic input without following path symlinks."""

    absolute = path if path.is_absolute() else Path.cwd() / path
    anchor = Path(absolute.anchor)
    return HANDOFF_VALIDATION._read_repo_regular_bytes(
        anchor, absolute.relative_to(anchor).as_posix(), label=label
    )


def _git(root: Path, *args: str) -> str:
    completed = subprocess.run(
        ["git", "-C", str(root), *args],
        check=False,
        capture_output=True,
        text=True,
    )
    if completed.returncode != 0:
        raise RuntimeError(completed.stderr.strip() or f"git {' '.join(args)} failed")
    return completed.stdout.strip()


def _git_bytes(root: Path, *args: str) -> bytes:
    completed = subprocess.run(
        ["git", "-C", str(root), *args],
        check=False,
        capture_output=True,
    )
    if completed.returncode != 0:
        message = os.fsdecode(completed.stderr).strip()
        raise RuntimeError(message or f"git {' '.join(args)} failed")
    return completed.stdout


def committed_source_files(root: Path, head: str, names: Iterable[str]) -> dict[str, bytes]:
    """Read only regular blobs at the stated commit, including during portable archive replay."""
    names = tuple(names)
    if not re.fullmatch(r"[0-9a-f]{40}", head):
        raise ValueError("invalid committed source HEAD")
    try:
        tree = _git_bytes(
            root,
            "--no-replace-objects",
            "ls-tree",
            "--full-tree",
            "-z",
            f"{head}^{{commit}}",
            "--",
            *(f":(literal){name}" for name in names),
        )
        files = {}
        for entry in tree.split(b"\0"):
            if entry:
                meta, name = entry.split(b"\t", 1)
                mode, kind, oid = meta.split()
                if mode in {b"100644", b"100755"} and kind == b"blob":
                    files[os.fsdecode(name)] = _git_bytes(
                        root, "--no-replace-objects", "cat-file", "blob", oid.decode("ascii")
                    )
    except RuntimeError as error:
        raise ValueError(f"cannot read committed source {head}") from error
    if files.keys() != set(names):
        raise ValueError(
            "missing regular committed source: " + ", ".join(sorted(set(names) - files.keys()))
        )
    return files


def committed_proof_authorities(root: Path, head: str) -> dict[str, dict[str, Any]]:
    path = REGISTRY_PATH.relative_to(ROOT).as_posix()
    registry = tomllib.loads(committed_source_files(root, head, (path,))[path].decode("utf-8"))
    rows = registry.get("proofs")
    if not isinstance(rows, list):
        raise ValueError(f"recorded proof registry has no proof list at {head}")
    proofs = {}
    for row in rows:
        proof_id = row.get("id") if isinstance(row, dict) else None
        if (
            not isinstance(proof_id, str)
            or not PROOF_ID_RE.fullmatch(proof_id)
            or proof_id in proofs
        ):
            raise ValueError(f"recorded proof registry has an invalid or duplicate ID at {head}")
        proofs[proof_id] = row
    return proofs


def _optional_git(root: Path, *args: str) -> str | None:
    completed = subprocess.run(
        ["git", "-C", str(root), *args],
        check=False,
        capture_output=True,
        text=True,
    )
    if completed.returncode == 0:
        return completed.stdout.strip()
    return None


def _merge_base(root: Path, head: str, upstream: str) -> str | None:
    completed = subprocess.run(
        ["git", "-C", str(root), "merge-base", head, upstream],
        check=False,
        capture_output=True,
        text=True,
    )
    if completed.returncode == 1:
        return None
    if completed.returncode != 0:
        message = completed.stderr.strip()
        raise RuntimeError(message or "git merge-base failed")
    value = completed.stdout.strip()
    if not re.fullmatch(r"[0-9a-f]{40}", value):
        raise RuntimeError(f"git merge-base returned an invalid object id: {value!r}")
    return value


def _digest_record(digest: Any, *fields: bytes) -> None:
    for field in fields:
        _digest_field(digest, field)


def _digest_field(digest: Any, field: bytes) -> None:
    digest.update(len(field).to_bytes(8, "big"))
    digest.update(field)


def _digest_stream_field(digest: Any, stream: Any, size: int) -> None:
    digest.update(size.to_bytes(8, "big"))
    remaining = size
    while remaining:
        chunk = stream.read(min(STREAM_CHUNK_SIZE, remaining))
        if not chunk:
            raise RuntimeError("truncated source while hashing")
        digest.update(chunk)
        remaining -= len(chunk)


def _repo_relative_bytes(root: Path, path: Path) -> bytes | None:
    candidate = path if path.is_absolute() else root / path
    try:
        relative = candidate.absolute().relative_to(root.absolute())
    except ValueError:
        return None
    raw = os.fsencode(relative)
    return None if raw in {b"", b"."} else raw


def _is_excluded(raw_path: bytes, excluded_paths: tuple[bytes, ...]) -> bool:
    return any(raw_path == item or raw_path.startswith(item + b"/") for item in excluded_paths)


def _digest_working_tree_entry(
    digest: Any,
    domain: bytes,
    root: Path,
    raw_path: bytes,
) -> None:
    native_path = os.fsencode(root) + b"/" + raw_path
    try:
        metadata = os.lstat(native_path)
    except FileNotFoundError:
        _digest_record(digest, domain, raw_path, b"missing", b"")
        return
    mode = f"{stat.S_IMODE(metadata.st_mode):04o}".encode()
    if stat.S_ISLNK(metadata.st_mode):
        _digest_record(
            digest,
            domain,
            raw_path,
            b"symlink:" + mode,
            os.fsencode(os.readlink(native_path)),
        )
        return
    if stat.S_ISREG(metadata.st_mode):
        flags = os.O_RDONLY | getattr(os, "O_CLOEXEC", 0) | getattr(os, "O_NOFOLLOW", 0)
        try:
            descriptor = os.open(native_path, flags)
        except OSError as error:
            raise RuntimeError(f"source changed while hashing {os.fsdecode(raw_path)!r}") from error
        with os.fdopen(descriptor, "rb") as handle:
            opened = os.fstat(handle.fileno())
            if not stat.S_ISREG(opened.st_mode):
                raise RuntimeError(f"source changed while hashing {os.fsdecode(raw_path)!r}")
            opened_mode = f"{stat.S_IMODE(opened.st_mode):04o}".encode()
            _digest_record(digest, domain, raw_path, b"file:" + opened_mode)
            _digest_stream_field(digest, handle, opened.st_size)
            if handle.read(1):
                raise RuntimeError(f"source grew while hashing {os.fsdecode(raw_path)!r}")
            current = os.fstat(handle.fileno())
            if current.st_size != opened.st_size or current.st_mtime_ns != opened.st_mtime_ns:
                raise RuntimeError(f"source changed while hashing {os.fsdecode(raw_path)!r}")
        return
    if stat.S_ISDIR(metadata.st_mode):
        # A changed submodule is a source-state change, but its contents are a
        # separate repository. Bind its exact checked-out commit and dirty bit.
        submodule = root / os.fsdecode(raw_path)
        head = _optional_git(submodule, "rev-parse", "--verify", "HEAD") or "missing"
        dirty = _git_bytes(submodule, "status", "--porcelain=v1", "-z")
        _digest_record(
            digest,
            domain,
            raw_path,
            b"directory:" + mode,
            head.encode() + b"\0" + dirty,
        )
        return
    _digest_record(digest, domain, raw_path, b"special:" + mode, b"")


def _index_entries(
    root: Path, raw_paths: Iterable[bytes]
) -> dict[bytes, list[tuple[bytes, bytes]]]:
    requested = set(raw_paths)
    entries_by_path: dict[bytes, list[tuple[bytes, bytes]]] = {
        raw_path: [] for raw_path in requested
    }
    # One binary-safe index scan checks visibility for the entire worktree and
    # reads the staged entries without a path-sized argv or another Git process.
    output = _git_bytes(root, "--no-replace-objects", "ls-files", "--stage", "-v", "-z")
    for raw_entry in (entry for entry in output.split(b"\0") if entry):
        header, _, entry_path = raw_entry.partition(b"\t")
        flag = header[:1]
        if flag == b"S" or flag.islower():
            raise RuntimeError(f"Git index hides proof source: {os.fsdecode(entry_path)}")
        if entry_path not in requested:
            continue
        parts = header[2:].split()
        if len(parts) != 3:
            raise RuntimeError(f"unexpected git index entry for {os.fsdecode(entry_path)!r}")
        mode, object_id, stage = parts
        entries_by_path[entry_path].append((b"mode=" + mode + b";stage=" + stage, object_id))
    return entries_by_path


def _digest_index_entries(
    digest: Any,
    root: Path,
    raw_paths: Iterable[bytes],
    entries_by_path: dict[bytes, list[tuple[bytes, bytes]]],
) -> None:
    ordered_paths = list(raw_paths)
    if not any(entries_by_path[raw_path] for raw_path in ordered_paths):
        for raw_path in ordered_paths:
            _digest_record(digest, b"index", raw_path, b"missing", b"")
        return

    with tempfile.TemporaryFile() as error_stream:
        process = subprocess.Popen(
            ["git", "-C", str(root), "--no-replace-objects", "cat-file", "--batch"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=error_stream,
        )
        assert process.stdin is not None
        assert process.stdout is not None
        try:
            pending: list[tuple[bytes, bytes, bytes]] = []
            pending_bytes = 0
            try:
                pipe_buf = max(512, os.fpathconf(process.stdin.fileno(), "PC_PIPE_BUF"))
            except (OSError, ValueError):
                pipe_buf = 512

            def digest_pending() -> None:
                nonlocal pending_bytes
                if not pending:
                    return
                # The complete request chunk fits in the stdin pipe's atomic
                # write bound before Git can block while emitting responses.
                request_chunk = b"".join(object_id + b"\n" for _, _, object_id in pending)
                if process.stdin.write(request_chunk) != len(request_chunk):
                    raise RuntimeError("truncated git cat-file --batch request")
                process.stdin.flush()
                for raw_path, metadata, object_id in pending:
                    header = process.stdout.readline().removesuffix(b"\n").split()
                    if len(header) != 3 or header[0] != object_id or header[1] != b"blob":
                        raise RuntimeError(
                            f"unexpected git cat-file --batch header for {os.fsdecode(object_id)!r}"
                        )
                    try:
                        size = int(header[2])
                    except ValueError as error:
                        raise RuntimeError("invalid git cat-file --batch object size") from error
                    _digest_record(digest, b"index", raw_path, metadata)
                    _digest_stream_field(digest, process.stdout, size)
                    if process.stdout.read(1) != b"\n":
                        raise RuntimeError("truncated git cat-file --batch object delimiter")
                pending.clear()
                pending_bytes = 0

            for raw_path in ordered_paths:
                entries = entries_by_path[raw_path]
                if not entries:
                    digest_pending()
                    _digest_record(digest, b"index", raw_path, b"missing", b"")
                    continue
                for metadata, object_id in entries:
                    request_size = len(object_id) + 1
                    if request_size > pipe_buf:
                        raise RuntimeError("Git object identifier exceeds pipe write bound")
                    if pending and pending_bytes + request_size > pipe_buf:
                        digest_pending()
                    pending.append((raw_path, metadata, object_id))
                    pending_bytes += request_size
            digest_pending()

            process.stdin.close()
            returncode = process.wait()
            error_stream.seek(0)
            message = os.fsdecode(error_stream.read()).strip()
            if returncode != 0:
                raise RuntimeError(message or "git cat-file --batch failed")
        except BaseException:
            if process.poll() is None:
                process.kill()
                process.wait()
            raise
        finally:
            if not process.stdin.closed:
                process.stdin.close()
            process.stdout.close()


def _git_status_snapshot(root: Path) -> bytes:
    return _git_bytes(
        root,
        "--no-replace-objects",
        "status",
        "--porcelain=v2",
        "--branch",
        "-z",
        "--untracked-files=all",
        "--ignore-submodules=none",
        "--no-renames",
        "--no-ahead-behind",
    )


def _dirty_paths_from_status(output: bytes) -> tuple[list[bytes], list[bytes], list[bytes]]:
    staged: set[bytes] = set()
    unstaged: set[bytes] = set()
    untracked: set[bytes] = set()
    for record in output.split(b"\0"):
        if not record or record.startswith(b"# "):
            continue
        kind = record[:1]
        if kind == b"1":
            parts = record.split(b" ", 8)
            if len(parts) != 9 or len(parts[1]) != 2:
                raise RuntimeError("unexpected porcelain-v2 ordinary status record")
            xy, path = parts[1], parts[8]
        elif kind == b"u":
            parts = record.split(b" ", 10)
            if len(parts) != 11 or len(parts[1]) != 2:
                raise RuntimeError("unexpected porcelain-v2 unmerged status record")
            xy, path = parts[1], parts[10]
        elif kind == b"?":
            if not record.startswith(b"? "):
                raise RuntimeError("unexpected porcelain-v2 untracked status record")
            untracked.add(record[2:])
            continue
        else:
            raise RuntimeError(
                f"unsupported porcelain-v2 status record: {os.fsdecode(record[:32])!r}"
            )
        if xy[:1] != b".":
            staged.add(path)
        if xy[1:] != b".":
            unstaged.add(path)
    return sorted(staged), sorted(unstaged), sorted(untracked)


def dirty_digest(
    root: Path,
    *,
    excluded_paths: Iterable[Path] = (),
    _status_snapshot: bytes | None = None,
) -> str:
    """Hash staged, unstaged and scoped untracked source bytes.

    The index and worktree are distinct domains so staging a different byte
    sequence cannot collapse into the same receipt. `excluded_paths` removes
    generated proof roots from the untracked scope and prevents a manifest
    from changing its own source identity when it is atomically published.
    """

    digest = hashlib.sha256()
    digest.update(b"quanta-index-dirty-v2\0")
    exclusions = tuple(
        sorted(
            raw for path in excluded_paths if (raw := _repo_relative_bytes(root, path)) is not None
        )
    )

    staged, unstaged, untracked = _dirty_paths_from_status(
        _status_snapshot if _status_snapshot is not None else _git_status_snapshot(root)
    )
    staged_entries = _index_entries(root, staged)
    _digest_index_entries(digest, root, staged, staged_entries)

    for raw_path in unstaged:
        _digest_working_tree_entry(digest, b"worktree", root, raw_path)

    for raw_path in untracked:
        if _is_excluded(raw_path, exclusions):
            continue
        _digest_working_tree_entry(digest, b"untracked", root, raw_path)
    return f"sha256:{digest.hexdigest()}"


def _source_identity(output: bytes) -> tuple[str, str | None, str | None]:
    """Read HEAD, branch and upstream from porcelain-v2 branch headers."""
    headers: dict[bytes, bytes] = {}
    for record in output.split(b"\0"):
        if not record.startswith(b"# "):
            continue
        key, separator, value = record[2:].partition(b" ")
        if separator:
            headers[key] = value
    raw_head = headers.get(b"branch.oid")
    raw_branch = headers.get(b"branch.head")
    if raw_head in {None, b"(initial)"} or raw_branch is None:
        raise RuntimeError("Git repository has no committed HEAD")
    branch = None if raw_branch == b"(detached)" else os.fsdecode(raw_branch)
    raw_upstream = headers.get(b"branch.upstream")
    upstream = None if raw_upstream is None else os.fsdecode(raw_upstream)
    return os.fsdecode(raw_head), branch, upstream


def source_snapshot(root: Path, *, excluded_paths: Iterable[Path] = ()) -> dict[str, Any]:
    """Return the exact Git identity used by source-bound proof manifests."""

    if _git_bytes(
        root,
        "--no-replace-objects",
        "for-each-ref",
        "--count=1",
        "--format=%(refname)",
        "refs/replace/",
    ).strip():
        raise RuntimeError("Git replacement refs alter proof source identity")
    status_snapshot = _git_status_snapshot(root)
    head, branch, upstream = _source_identity(status_snapshot)
    merge_base = _merge_base(root, head, upstream) if upstream is not None else None
    snapshot = {
        "head": head,
        "dirty_digest": dirty_digest(
            root,
            excluded_paths=excluded_paths,
            _status_snapshot=status_snapshot,
        ),
        "branch": branch,
        "upstream": upstream,
        "merge_base": merge_base,
    }
    if _git_status_snapshot(root) != status_snapshot:
        raise RuntimeError("Git source changed while capturing proof snapshot")
    if upstream is not None and _merge_base(root, head, upstream) != merge_base:
        raise RuntimeError("Git upstream changed while capturing proof snapshot")
    return snapshot


def proof_source_snapshot(
    root: Path,
    *,
    manifest_path: Path,
    proof: dict[str, Any],
    excluded_paths: Iterable[Path] = (),
) -> dict[str, Any]:
    artifact = Path(proof["artifact"])
    artifact_root = artifact.parent
    exclusions = [manifest_path, artifact]
    if artifact_root != Path("."):
        exclusions.append(artifact_root)
    exclusions.extend(excluded_paths)
    return source_snapshot(root, excluded_paths=exclusions)


def _cached_proof_source_snapshot(
    cache: dict[tuple[Path, Path | None, tuple[Path, ...]], dict[str, Any]],
    root: Path,
    *,
    manifest_path: Path,
    proof: dict[str, Any],
    excluded_paths: Iterable[Path] = (),
) -> dict[str, Any]:
    """Reuse a source binding only inside one validation pass."""

    artifact_root = Path(proof["artifact"]).parent
    resolved_exclusions = tuple(
        sorted(
            (
                path.resolve()
                for path in excluded_paths
                if _repo_relative_bytes(root, path) is not None
            ),
            key=str,
        )
    )
    key = (
        artifact_root,
        manifest_path.resolve() if artifact_root == Path(".") else None,
        resolved_exclusions,
    )
    if key not in cache:
        cache[key] = proof_source_snapshot(
            root,
            manifest_path=manifest_path,
            proof=proof,
            excluded_paths=resolved_exclusions,
        )
    return cache[key]


def _cached_paired_source_snapshot(
    cache: dict[tuple[Path, str, Path], dict[str, Any]],
    checkout: Path,
    *,
    repository: str,
    dependency_lock: Path,
) -> dict[str, Any]:
    """Reuse one paired-checkout binding only inside one validation pass."""

    key = (checkout.resolve(), repository, dependency_lock)
    if key not in cache:
        cache[key] = paired_source_snapshot(
            checkout,
            repository=repository,
            dependency_lock=dependency_lock,
        )
    return cache[key]


def _github_repository_from_origin(origin: str) -> str | None:
    patterns = (
        r"^https://github\.com/(?P<path>[^/\s]+/[^/\s]+?)(?:\.git)?/?$",
        r"^git@github[^:]*:(?P<path>[^/\s]+/[^/\s]+?)(?:\.git)?$",
        r"^ssh://git@github[^/]*/(?P<path>[^/\s]+/[^/\s]+?)(?:\.git)?/?$",
    )
    for pattern in patterns:
        match = re.fullmatch(pattern, origin)
        if match is not None:
            return f"github:{match.group('path')}"
    return None


def paired_source_snapshot(
    checkout: Path,
    *,
    repository: str,
    dependency_lock: Path,
) -> dict[str, Any]:
    """Bind an exact external checkout without recording its host-local path."""

    checkout = checkout.resolve()
    top_level = Path(_git(checkout, "rev-parse", "--show-toplevel")).resolve()
    if top_level != checkout:
        raise ValueError(f"paired checkout is not its repository root: {checkout}")
    origin = _git(checkout, "remote", "get-url", "origin")
    actual_repository = _github_repository_from_origin(origin)
    if actual_repository != repository:
        raise ValueError(
            f"paired checkout origin identifies {actual_repository!r}, expected {repository!r}"
        )
    lock_value = dependency_lock.as_posix()
    lock_path, path_error = _payload_repo_file(
        checkout,
        lock_value,
        label="paired dependency lock",
    )
    if path_error is not None:
        raise ValueError(path_error)
    assert lock_path is not None
    try:
        lock_digest = _payload_sha256(checkout, lock_value, label="paired dependency lock")
    except (OSError, ValueError) as error:
        raise ValueError(
            f"paired dependency lock is missing or unsafe: {lock_value!r}: {error}"
        ) from error
    # Bind the canonical repository identity, not the transport spelling of
    # the remote. The same trusted GitHub repository may be checked out via an
    # HTTPS URL or an SSH host alias; that must not fork release receipts.
    remote_digest = hashlib.sha256()
    remote_digest.update(b"quanta-index-remote-identity-v1\0")
    remote_digest.update(repository.encode("utf-8"))
    return {
        "repository": repository,
        "remote_identity_digest": f"sha256:{remote_digest.hexdigest()}",
        "source": source_snapshot(checkout),
        "dependency_lock": {
            "path": lock_value,
            "sha256": lock_digest,
        },
    }


def source_content_identity(source: dict[str, Any]) -> tuple[str, str]:
    """Compare source bytes, not checkout-local branch tracking metadata."""

    return source["head"], source["dirty_digest"]


def paired_content_identity(pair: dict[str, Any]) -> tuple[Any, ...]:
    """Bind the external repository, source bytes, and dependency lock."""

    return (
        pair["repository"],
        pair["remote_identity_digest"],
        source_content_identity(pair["source"]),
        pair["dependency_lock"]["path"],
        pair["dependency_lock"]["sha256"],
    )


def release_source_identity(binding: dict[str, Any]) -> tuple[Any, ...]:
    return source_content_identity(binding["source"]), paired_content_identity(
        binding["source_pair"]
    )


def _check_manifest_local(
    payload: Any,
    *,
    manifest_path: Path,
    proof: dict[str, Any],
    root: Path,
    bind_source: bool,
    bind_paired_source: bool,
    _pending: list,
    _decoded: dict[str, Any],
    _validator: Any,
    _test_catalog: Callable[[str], dict],
    _recorded_authorities: Callable[[str], dict],
    _read_source: Callable[[str, str], bytes],
    _resolve_mount_paths: Callable[[str], Callable[[Path], Path | None]],
    allow_non_passed: bool = False,
    paired_checkouts: dict[str, Path] | None = None,
    proof_by_id: dict[str, dict[str, Any]] | None = None,
    bound_source: dict[str, Any] | None = None,
    bound_source_pair: dict[str, Any] | None = None,
    _archive_stack: frozenset[str] | None = None,
) -> list[Finding]:
    findings: list[Finding] = []
    for error in sorted(_validator.iter_errors(payload), key=lambda item: list(item.path)):
        location = ".".join(str(part) for part in error.path) or "root"
        findings.append(Finding(manifest_path, f"schema {location}: {error.message}"))
    if not isinstance(payload, dict) or findings:
        return findings
    if payload["proof_id"] != proof["id"]:
        findings.append(Finding(manifest_path, f"proof_id is not registry id {proof['id']!r}"))
    if proof.get("authority_state") != "executable":
        findings.append(
            Finding(manifest_path, "staged proof cannot be authoritative or issue a manifest")
        )
    if payload["family"] != proof["family"]:
        findings.append(
            Finding(manifest_path, f"family is not registry family {proof['family']!r}")
        )
    if payload["status"] != "passed" and not allow_non_passed:
        findings.append(
            Finding(
                manifest_path,
                f"authoritative proof status must be 'passed', got {payload['status']!r}",
            )
        )
    if payload["status"] == "passed" and payload["source"]["dirty_digest"] != CLEAN_DIRTY_DIGEST:
        findings.append(Finding(manifest_path, "passed proof requires a clean primary source"))
    source_pair = payload["source_pair"]
    paired_checkout: Path | None = None
    if proof["source_binding"] == "exact":
        if source_pair is not None:
            findings.append(
                Finding(manifest_path, "source_binding='exact' requires source_pair=null")
            )
    else:
        if not isinstance(source_pair, dict):
            findings.append(
                Finding(
                    manifest_path,
                    "source_binding='exact-pair' requires a source_pair object",
                )
            )
        else:
            repository = proof["paired_repository"]
            dependency_lock = proof["paired_dependency_lock"]
            if source_pair["repository"] != repository:
                findings.append(
                    Finding(manifest_path, "source_pair.repository differs from proof authority")
                )
            if source_pair["dependency_lock"]["path"] != dependency_lock:
                findings.append(
                    Finding(
                        manifest_path,
                        "source_pair.dependency_lock.path differs from proof authority",
                    )
                )
            if (
                payload["status"] == "passed"
                and source_pair["source"]["dirty_digest"] != CLEAN_DIRTY_DIGEST
            ):
                findings.append(
                    Finding(manifest_path, "passed proof requires a clean paired source")
                )
            if bind_paired_source:
                checkout = (paired_checkouts or {}).get(repository)
                if checkout is None:
                    findings.append(
                        Finding(
                            manifest_path,
                            f"source_pair requires --paired-checkout {repository}=PATH",
                        )
                    )
                else:
                    try:
                        live_pair = (
                            bound_source_pair
                            if bound_source_pair is not None
                            else paired_source_snapshot(
                                checkout,
                                repository=repository,
                                dependency_lock=Path(dependency_lock),
                            )
                        )
                    except (OSError, RuntimeError, ValueError) as error:
                        findings.append(Finding(manifest_path, f"cannot bind source_pair: {error}"))
                    else:
                        if paired_content_identity(source_pair) != paired_content_identity(
                            live_pair
                        ):
                            findings.append(
                                Finding(manifest_path, "source_pair is not current paired source")
                            )
                        else:
                            paired_checkout = checkout
    if payload["invocation"]["command"] != proof["command"]:
        findings.append(Finding(manifest_path, "invocation.command differs from proof authority"))
    for field in ("profile", "target", "filter"):
        if payload["invocation"][field] != proof[field]:
            findings.append(
                Finding(manifest_path, f"invocation.{field} differs from proof authority")
            )
    if proof["id"] in BOUND_OWNER_SCOPES.values() and payload["environment"]["features"] != [
        "all-features"
    ]:
        findings.append(
            Finding(manifest_path, "Native Catalog owner requires all-features execution")
        )
    if (
        proof["required_host"] != "any"
        and payload["environment"]["host"]["profile"] != proof["required_host"]
    ):
        findings.append(
            Finding(manifest_path, f"host profile is not required {proof['required_host']!r}")
        )
    if (
        proof["required_host"] == "linux-production-like"
        and payload["environment"]["os"] != "linux"
    ):
        findings.append(
            Finding(manifest_path, "linux-production-like proof requires environment.os='linux'")
        )

    counts = payload["counts"]
    if proof.get("execution_mode") == "non-test-assertion" and payload["status"] == "passed":
        if counts != {"selected": 1, "executed": 1, "passed": 1, "failed": 0, "ignored": 0}:
            findings.append(
                Finding(manifest_path, "P00 invariant result requires derived counts 1/1/1/0/0")
            )
    if counts["selected"] != counts["executed"] + counts["ignored"]:
        findings.append(Finding(manifest_path, "selected must equal executed + ignored"))
    if counts["executed"] != counts["passed"] + counts["failed"]:
        findings.append(Finding(manifest_path, "executed must equal passed + failed"))
    if payload["status"] == "passed":
        if counts["selected"] == 0 or counts["executed"] == 0 or counts["passed"] == 0:
            findings.append(
                Finding(manifest_path, "passed proof requires selected, executed and passed > 0")
            )
        if counts["failed"] != 0:
            findings.append(Finding(manifest_path, "passed proof cannot contain failed tests"))
        if counts["ignored"] != 0:
            findings.append(
                Finding(manifest_path, "mandatory passed proof cannot contain ignored tests")
            )
    if _parse_time(payload["ended_at"]) < _parse_time(payload["started_at"]):
        findings.append(Finding(manifest_path, "ended_at precedes started_at"))

    daemon_binary = payload["daemon_binary"]
    if proof["binary_binding"] == "none":
        if daemon_binary is not None:
            findings.append(
                Finding(manifest_path, "binary_binding='none' requires daemon_binary=null")
            )
    elif not isinstance(daemon_binary, dict):
        findings.append(
            Finding(
                manifest_path,
                "binary_binding='release-daemon' requires a daemon_binary object",
            )
        )
    else:
        expected_binary_path = content_archive_relative_path("binary", daemon_binary["sha256"])
        if daemon_binary["path"] != expected_binary_path:
            findings.append(
                Finding(manifest_path, "daemon binary is not its immutable content archive")
            )
        daemon_path, path_error = _payload_repo_file(
            root,
            daemon_binary["path"],
            label="daemon binary",
        )
        if path_error is not None:
            findings.append(Finding(manifest_path, path_error))
        elif daemon_path is None or not daemon_path.is_file():
            findings.append(Finding(manifest_path, f"daemon binary is missing: {daemon_path}"))
        else:
            try:
                daemon_digest = _payload_sha256(root, daemon_binary["path"], label="daemon binary")
            except (OSError, ValueError) as error:
                findings.append(
                    Finding(manifest_path, f"daemon binary is not a regular archive: {error}")
                )
            else:
                if daemon_digest != daemon_binary["sha256"]:
                    findings.append(Finding(manifest_path, "daemon binary digest mismatch"))
    for artifact in payload["artifacts"]:
        expected_artifact_path = content_archive_relative_path("evidence", artifact["sha256"])
        if artifact["path"] != expected_artifact_path:
            findings.append(
                Finding(manifest_path, "proof artifact is not its immutable content archive")
            )
        artifact_path, path_error = _payload_repo_file(
            root,
            artifact["path"],
            label="proof artifact",
        )
        if path_error is not None:
            findings.append(Finding(manifest_path, path_error))
        elif artifact_path is None or not artifact_path.is_file():
            findings.append(Finding(manifest_path, f"proof artifact is missing: {artifact_path}"))
        else:
            try:
                artifact_digest = _payload_sha256(root, artifact["path"], label="proof artifact")
            except (OSError, ValueError) as error:
                findings.append(
                    Finding(manifest_path, f"proof artifact is not a regular archive: {error}")
                )
            else:
                if artifact_digest != artifact["sha256"]:
                    findings.append(
                        Finding(manifest_path, f"proof artifact digest mismatch: {artifact_path}")
                    )

    if proof["id"] == "p00-authority-freeze" and payload["status"] == "passed" and bind_source:
        try:
            _check_p00_current_inventory(root, payload["artifacts"])
        except (OSError, RuntimeError, ValueError, TypeError, KeyError, AttributeError) as error:
            findings.append(Finding(manifest_path, f"P00 current inventory: {error}"))

    execution_result = payload.get("execution_result")
    if proof.get("execution_mode") == "test-authority" and payload["status"] == "passed":
        if execution_result is None:
            findings.append(Finding(manifest_path, "passed test proof lacks raw execution result"))
        else:
            try:
                if str(ROOT) not in sys.path:
                    sys.path.insert(0, str(ROOT))
                from tools.ci.proof_execution_result import (
                    ExecutionResultError,
                    derive_test_result,
                )

                head = payload["source"]["head"]
                recorded = _recorded_authorities(head)[proof["id"]]
                target_ids = recorded["test_authority_targets"]
                required_cases = _nextest_case_groups(recorded, "required_nextest_cases")
                required_lib_cases = _nextest_case_groups(recorded, "required_nextest_lib_cases")
                if bind_source and target_ids != proof.get("test_authority_targets", []):
                    raise ExecutionResultError(
                        "test targets differ from the registered source commit"
                    )
                if bind_source and (
                    required_cases != _nextest_case_groups(proof, "required_nextest_cases")
                    or required_lib_cases
                    != _nextest_case_groups(proof, "required_nextest_lib_cases")
                ):
                    raise ExecutionResultError(
                        "required nextest cases differ from the registered source commit"
                    )
                witnesses = daemon_witness_specs(recorded, allow_legacy=True)
                if bind_source and witnesses != daemon_witness_specs(proof):
                    raise ExecutionResultError(
                        "daemon observations differ from the registered source commit"
                    )

                source_binding = recorded.get("execution_source_binding")
                if bind_source and proof.get("execution_source_binding") != source_binding:
                    raise ExecutionResultError(
                        "execution source binding differs from the registered source commit"
                    )
                run_source = None
                provider_approval_sha256 = None
                if source_binding is True:
                    run_source = ProofRunSource(
                        proof["id"],
                        head,
                        payload["source"]["dirty_digest"],
                        hashlib.sha256(_read_source(head, "Cargo.lock")).hexdigest()
                        if recorded["binary_binding"] == "release-daemon"
                        else None,
                        "all-features" if proof["id"] in BOUND_OWNER_SCOPES.values() else None,
                    )
                    if proof["id"] == P07_PROOF:
                        provider_approval_sha256 = p07_provider_approval_digest(recorded)
                        if payload["inputs"][
                            "provider"
                        ] != f"sha256:{provider_approval_sha256}" or (
                            bind_source
                            and p07_provider_approval_digest(proof) != provider_approval_sha256
                        ):
                            raise ExecutionResultError(
                                "P07 provider input differs from the approved config of the issuing source"
                            )
                observations = {} if witnesses else None
                derived_counts, passed_cases = derive_test_result(
                    root,
                    execution_result,
                    payload["artifacts"],
                    daemon_observations=observations,
                    daemon_tests={name: launches for name, (_, launches) in witnesses.items()},
                    required_lib_cases=required_lib_cases,
                    run_source=run_source,
                    daemon_sha256=(payload.get("daemon_binary") or {}).get("sha256"),
                    provider_approval_sha256=provider_approval_sha256,
                )
                if derived_counts != payload["counts"]:
                    raise ExecutionResultError("manifest counts differ from raw execution")
                try:
                    _require_exact_native_owner_cases(proof["id"], required_lib_cases, passed_cases)
                except ValueError as error:
                    raise ExecutionResultError(str(error)) from error
                if proof["id"] == R5_PROOF:
                    from tools.ci.paired_r5_release import verify_release
                    from tools.ci.paired_r5_result import validate_release_witnesses

                    cases = r5_cases(recorded, allow_legacy=True)
                    if bind_source and cases != r5_cases(proof):
                        raise ExecutionResultError(
                            "R5 selections differ from the registered source commit"
                        )
                    validate_release_witnesses(passed_cases, cases=cases)
                    verify_release(
                        root,
                        proof,
                        payload,
                        cases=cases,
                        paired_checkout=paired_checkout,
                    )
                authority = _test_catalog(head) if target_ids else {}
                targets = {
                    item["id"]: (category, item)
                    for category in ("integration_targets", "python_targets")
                    for item in authority.get(category, [])
                }
                for target_id in target_ids:
                    target_entry = targets.get(target_id)
                    if target_entry is None:
                        raise ExecutionResultError(f"unknown test authority target {target_id}")
                    category, target = target_entry
                    binary = target.get("target", Path(target["path"]).stem)
                    owner = target.get("owner")
                    if category == "integration_targets":
                        prefix = f"{owner}::{binary}$"
                        source_path = Path(target["path"])
                        if source_path.suffix == ".rs" and source_path.stem != binary:
                            from tools.ci.rust_test_mount import mounted_test_module

                            module = mounted_test_module(
                                root,
                                root / source_path,
                                owner,
                                binary,
                                authority["integration_targets"],
                                read_source=lambda path: _read_source(head, path),
                                resolve_path=_resolve_mount_paths(head),
                            )
                            prefix += module + "::"
                        _require_passing_nextest_target(
                            target_id, prefix, required_cases.get(target_id, ()), passed_cases
                        )
                    elif not _python_target_has_passed_case(target["path"], passed_cases):
                        raise ExecutionResultError(
                            f"registered test target has no passing runner case: {target_id}"
                        )
                if observations is not None:
                    label = proof["id"].partition("-")[0].upper()
                    if proof["id"] == P10_PROOF and passed_cases != {
                        ("nextest-jsonl", name) for name in witnesses
                    }:
                        raise ExecutionResultError(
                            "P10 requires only the registered Native rebuild test"
                        )
                    if set(observations) != set(witnesses):
                        raise ExecutionResultError(
                            f"{label} lacks a daemon observation for a selected test body"
                        )
                    if set(observations.values()) != {payload["daemon_binary"]["sha256"]}:
                        raise ExecutionResultError(
                            f"{label} executed daemon differs from the release binary"
                        )
                    if "daemon_observation_tests" in recorded and passed_cases != {
                        ("nextest-jsonl", name) for name in witnesses
                    }:
                        raise ExecutionResultError(
                            f"{label} requires only the registered daemon witness tests"
                        )
                    if proof["id"] == P10_PROOF:
                        expected_format = native_state_root_format(
                            _read_source(head, NATIVE_STATE_FORMAT_SOURCE)
                        )
                        if payload["state_root_format"] != expected_format:
                            raise ExecutionResultError(
                                "P10 state-root format differs from its issuing source: "
                                f"expected {expected_format!r}"
                            )
            except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
                findings.append(
                    Finding(manifest_path, f"execution result is not authoritative: {error}")
                )
    elif proof.get("execution_mode") == "operational-action" and payload["status"] == "passed":
        try:
            from tools.ci.proof_operational_result import (
                derive_operational_result,
                manifest_binding,
            )

            derived_counts = derive_operational_result(
                root,
                proof,
                execution_result,
                payload["artifacts"],
                manifest_binding(payload),
                window=(payload["started_at"], payload["ended_at"]),
            )
            if derived_counts != counts:
                raise ValueError("manifest counts differ from the observed operational action")
        except (OSError, ValueError, TypeError, KeyError) as error:
            findings.append(
                Finding(manifest_path, f"operational result is not authoritative: {error}")
            )
    elif execution_result is not None:
        findings.append(
            Finding(
                manifest_path,
                "execution result is only valid for passed test or operational proofs",
            )
        )
    dependencies = payload["dependency_receipts"]
    archive_stack = (_archive_stack or frozenset()) | {payload["proof_id"]}
    if [item["proof_id"] for item in dependencies] != proof["dependencies"]:
        findings.append(
            Finding(
                manifest_path,
                "dependency receipts are not the ordered one-to-one proof authority edges",
            )
        )
    for dependency in dependencies:
        if proof_by_id is not None:
            dependency_authority = proof_by_id.get(dependency["proof_id"])
            if dependency_authority is None:
                findings.append(
                    Finding(
                        manifest_path,
                        f"dependency receipt names unknown proof {dependency['proof_id']!r}",
                    )
                )
                continue
        dependency_path, path_error = _payload_repo_file(
            root,
            dependency["path"],
            label="dependency receipt",
        )
        if path_error is not None:
            findings.append(Finding(manifest_path, path_error))
        elif dependency_path is None or not dependency_path.is_file():
            findings.append(
                Finding(manifest_path, f"dependency receipt is missing: {dependency_path}")
            )
        else:
            try:
                dependency_bytes = _payload_bytes(
                    root, dependency["path"], label="dependency receipt"
                )
            except (OSError, ValueError) as error:
                findings.append(
                    Finding(manifest_path, f"dependency receipt is unreadable: {error}")
                )
                continue
            if hashlib.sha256(dependency_bytes).hexdigest() != dependency["sha256"]:
                findings.append(
                    Finding(manifest_path, f"dependency receipt digest mismatch: {dependency_path}")
                )
                continue
            try:
                if dependency["sha256"] not in _decoded:
                    _decoded[dependency["sha256"]] = parse_proof_json(dependency_bytes)
                dependency_payload = _decoded[dependency["sha256"]]
            except ValueError as error:
                findings.append(
                    Finding(manifest_path, f"dependency receipt is unreadable: {error}")
                )
                continue
            if not isinstance(dependency_payload, dict):
                findings.append(Finding(manifest_path, "dependency receipt root is not an object"))
                continue
            if dependency_payload.get("proof_id") != dependency["proof_id"]:
                findings.append(
                    Finding(manifest_path, "dependency receipt proof_id does not match its edge")
                )
                continue
            if payload["status"] == "passed" and proof["id"] in P11_RELEASE_PROOFS:
                from tools.ci.proof_operational_result import (
                    manifest_binding,
                    validate_release_prerequisite,
                )

                try:
                    target = (
                        execution_result["target"]
                        if proof.get("execution_mode") == "operational-action"
                        else None
                    )
                    validate_release_prerequisite(
                        manifest_binding(payload),
                        target,
                        dependency_payload,
                        started_at=payload["started_at"],
                    )
                except (KeyError, TypeError, ValueError) as error:
                    findings.append(Finding(manifest_path, f"P11 dependency: {error}"))
            try:
                expected_archive = proof_archive_relative_path(
                    dependency_payload,
                    dependency["sha256"],
                )
            except (KeyError, TypeError, ValueError) as error:
                findings.append(
                    Finding(manifest_path, f"dependency archive identity is invalid: {error}")
                )
                continue
            if dependency["path"] != expected_archive:
                findings.append(
                    Finding(
                        manifest_path,
                        f"dependency receipt is not its immutable archive path: expected {expected_archive}",
                    )
                )
                continue
            if dependency["proof_id"] in archive_stack:
                findings.append(
                    Finding(
                        manifest_path,
                        f"dependency archive cycle reaches {dependency['proof_id']!r}",
                    )
                )
                continue
            if proof_by_id is not None:
                _pending.append(
                    (
                        dependency_payload,
                        dependency_path,
                        dependency_authority,
                        archive_stack,
                        False,
                    )
                )

    if bind_source:
        runtime_exclusions: list[Path] = []
        for artifact in payload["artifacts"]:
            source_path = artifact.get("source_path")
            if isinstance(source_path, str):
                runtime_exclusions.append(root / source_path)
        if isinstance(daemon_binary, dict) and isinstance(daemon_binary.get("source_path"), str):
            runtime_exclusions.append(root / daemon_binary["source_path"])
        if paired_checkout is not None:
            runtime_exclusions.append(paired_checkout)
        current_source = (
            bound_source
            if bound_source is not None
            else proof_source_snapshot(
                root,
                manifest_path=manifest_path,
                proof=proof,
                excluded_paths=runtime_exclusions,
            )
        )
        labels = {"head": "current HEAD", "dirty_digest": "current working tree"}
        for field, label in labels.items():
            if payload["source"][field] != current_source[field]:
                findings.append(Finding(manifest_path, f"source.{field} is not {label}"))
    return findings


def _rehash_manifest_bindings(payload: dict[str, Any], root: Path, path: Path) -> list[Finding]:
    """Intrinsic reuse never exempts referenced bytes from live custody."""
    findings = []
    bindings = [(item, "proof artifact") for item in payload["artifacts"]]
    bindings.extend((item, "dependency receipt") for item in payload["dependency_receipts"])
    if payload["daemon_binary"] is not None:
        bindings.append((payload["daemon_binary"], "daemon binary"))
    for item, label in bindings:
        try:
            digest = _payload_sha256(root, item["path"], label=label)
        except (OSError, ValueError) as error:
            findings.append(Finding(path, f"{label} is unreadable: {error}"))
        else:
            if digest != item["sha256"]:
                findings.append(Finding(path, f"{label} digest mismatch"))
    return findings


def _recheck_r5_suppliers(
    root: Path, payload: dict, path: Path, paired_checkouts: dict[str, Path] | None
) -> list[Finding]:
    from tools.ci.paired_r5_release import recheck_live_release_suppliers

    try:
        repository = payload["source_pair"]["repository"]
        checkout = (paired_checkouts or {}).get(repository)
        if checkout is None:
            raise ValueError(f"source_pair requires --paired-checkout {repository}=PATH")
        recheck_live_release_suppliers(root, checkout, payload)
    except (OSError, ValueError, RuntimeError, KeyError, TypeError) as error:
        return [Finding(path, f"paired release supplier recheck: {error}")]
    return []


def check_manifest(
    payload: Any,
    *,
    manifest_path: Path,
    proof: dict[str, Any],
    schema: dict[str, Any] | None = None,
    root: Path,
    bind_source: bool,
    allow_non_passed: bool = False,
    paired_checkouts: dict[str, Path] | None = None,
    proof_by_id: dict[str, dict[str, Any]] | None = None,
    bound_source: dict[str, Any] | None = None,
    bound_source_pair: dict[str, Any] | None = None,
    require_current_dependencies: bool = False,
    replay_authority: bool = False,
) -> list[Finding]:
    """Validate each content/config-bound node once, rather than each DAG path.

    Reuse is invocation-local. Incoming archive edges retain no-follow reads,
    digest, identity, registry and ancestry validation. A final custody pass
    rehashes every referenced artifact, binary and dependency, including nodes
    reached through a cache hit. No proof-ID-only or cross-call cache exists.
    """
    import jsonschema

    findings: list[Finding] = []
    pending = [(payload, manifest_path, proof, frozenset(), True)]
    checked: dict[tuple[str, str, str | None, str], tuple[dict[str, Any], Path]] = {}
    decoded: dict[str, Any] = {}
    release_binding = None
    release = proof["id"] in P11_RELEASE_PROOFS
    current_release = release and Path(os.path.abspath(manifest_path)) == root / proof["artifact"]
    replay_graph = replay_authority or (release and not bind_source and not current_release)
    live_release = release and (bind_source or require_current_dependencies)
    registered_receipts: dict[str, _RegisteredReceipt] = {}
    selected_release_digests: dict[str, str] = {}

    def read_registered(alias: str) -> bytes:
        observed = _observe_registered_receipt(root, alias)
        registered_receipts[alias] = observed
        return observed.raw

    current_raw = None
    if current_release:
        try:
            current_raw = read_registered(proof["artifact"])
        except (OSError, ValueError) as error:
            findings.append(Finding(manifest_path, f"current release alias is unreadable: {error}"))

    @cache
    def read_source(head: str, path: str) -> bytes:
        return committed_source_files(root, head, (path,))[path]

    @cache
    def manifest_validator(head: str | None, path: str) -> jsonschema.Draft202012Validator:
        if head is not None:
            node_schema = parse_proof_json(read_source(head, path))
        elif schema is not None:
            node_schema = schema
        else:
            node_schema = _payload_json(root, path, label="registered manifest schema")
        jsonschema.Draft202012Validator.check_schema(node_schema)
        return jsonschema.Draft202012Validator(
            node_schema, format_checker=jsonschema.FormatChecker()
        )

    @cache
    def resolve_mount_paths(head: str) -> Callable[[Path], Path | None]:
        from tools.ci.rust_test_mount import committed_path_resolver

        return committed_path_resolver(_git_bytes, root, head)

    @cache
    def recorded_authorities(head: str) -> dict[str, dict[str, Any]]:
        return committed_proof_authorities(root, head)

    @cache
    def test_catalog(head: str) -> dict:
        return tomllib.loads(read_source(head, "tools/ci/test-authority.toml").decode("utf-8"))

    while pending:
        current, path, authority, ancestry, top = pending.pop()
        if not top and release_binding is not None:
            from tools.ci.proof_operational_result import validate_release_binding

            try:
                validate_release_binding(
                    release_binding,
                    current,
                    release_daemon=authority["binary_binding"] == "release-daemon",
                )
            except (KeyError, TypeError, ValueError) as error:
                findings.append(Finding(path, f"P11 release ancestry: {error}"))
                continue

        node_authorities = proof_by_id
        schema_head = None
        if (replay_graph or (release and not top)) and not (top and current_release):
            try:
                schema_head = current["source"]["head"]
                node_authorities = recorded_authorities(schema_head)
                authority = node_authorities[authority["id"]]
            except (OSError, KeyError, TypeError, ValueError) as error:
                findings.append(Finding(path, f"cannot read recorded proof authority: {error}"))
                continue
        schema_path = authority["artifact_schema"]
        try:
            validator = manifest_validator(schema_head, schema_path)
        except (OSError, KeyError, TypeError, ValueError, jsonschema.SchemaError) as error:
            findings.append(Finding(path, f"cannot read registered manifest schema: {error}"))
            continue
        key = (
            json.dumps(current, sort_keys=True, separators=(",", ":")),
            json.dumps(authority, sort_keys=True, separators=(",", ":")),
            schema_head,
            schema_path,
        )
        if key in checked:
            findings.extend(_rehash_manifest_bindings(current, root, path))
            continue
        # Archived cutover nodes retain their issuing authority. Current P11
        # qualification also rechecks their external resolver suppliers.
        bind_pair = (top and bind_source) or (
            live_release and authority["id"] == R5_PROOF and (top or release_binding is not None)
        )
        local = _check_manifest_local(
            current,
            manifest_path=path,
            proof=authority,
            root=root,
            bind_source=bind_source if top else False,
            bind_paired_source=bind_pair,
            allow_non_passed=allow_non_passed if top else False,
            paired_checkouts=paired_checkouts if bind_pair else None,
            proof_by_id=node_authorities,
            bound_source=bound_source if top else None,
            bound_source_pair=bound_source_pair if top else None,
            _pending=pending,
            _decoded=decoded,
            _validator=validator,
            _test_catalog=test_catalog,
            _recorded_authorities=recorded_authorities,
            _read_source=read_source,
            _resolve_mount_paths=resolve_mount_paths,
            _archive_stack=ancestry,
        )
        findings.extend(local)
        if not isinstance(current, dict) or any(
            item.message.startswith("schema ") for item in local
        ):
            continue
        if top and not local and release and current["status"] == "passed":
            from tools.ci.proof_operational_result import manifest_binding

            if node_authorities is None:
                findings.append(Finding(path, "P11 release proof requires its registry graph"))
            else:
                try:
                    release_binding = manifest_binding(current)
                except (KeyError, TypeError, ValueError) as error:
                    findings.append(Finding(path, f"P11 release ancestry: {error}"))
        checked[key] = (current, path)
    if current_release and not findings:
        require_current_dependencies |= payload["status"] == "passed"
    current_digests: dict[str, str] = {}
    for current, path in checked.values():
        findings.extend(_rehash_manifest_bindings(current, root, path))
        if require_current_dependencies:
            for receipt in current["dependency_receipts"]:
                dependency = receipt["proof_id"]
                try:
                    if dependency not in current_digests:
                        if proof_by_id is None or dependency not in proof_by_id:
                            raise ValueError(f"unknown current dependency {dependency}")
                        alias = proof_by_id[dependency]["artifact"]
                        raw = (
                            read_registered(alias)
                            if release
                            else _payload_bytes(root, alias, label="current prerequisite")
                        )
                        digest = hashlib.sha256(raw).hexdigest()
                        if dependency in P11_RELEASE_PROOFS:
                            selected = parse_proof_json(raw)
                            if (
                                not isinstance(selected, dict)
                                or selected.get("proof_id") != dependency
                            ):
                                raise ValueError(
                                    f"current receipt has the wrong proof ID for {dependency}"
                                )
                            require_current_release_alias(root, selected, digest, alias)
                            if release:
                                selected_release_digests[dependency] = digest
                        current_digests[dependency] = digest
                    if current_digests[dependency] != receipt["sha256"]:
                        raise ValueError(
                            f"{current['proof_id']} does not reference the selected receipt for {dependency}"
                        )
                except (OSError, ValueError, KeyError, TypeError) as error:
                    findings.append(Finding(path, str(error)))
    if current_raw is not None and not findings:
        try:
            digest = hashlib.sha256(current_raw).hexdigest()
            require_current_release_alias(root, payload, digest, proof["artifact"])
            selected_release_digests[proof["id"]] = digest
        except (OSError, ValueError, KeyError, TypeError) as error:
            findings.append(Finding(manifest_path, str(error)))
    if live_release and not findings and (release_binding is not None or proof["id"] == R5_PROOF):
        for current, path in checked.values():
            if current["proof_id"] == R5_PROOF and current["status"] == "passed":
                findings.extend(_recheck_r5_suppliers(root, current, path, paired_checkouts))
    if live_release:
        for current, path in checked.values():
            if current["proof_id"] in P11_RELEASE_PROOFS:
                try:
                    require_release_receipt_elapsed(current)
                except ValueError as error:
                    findings.append(Finding(path, str(error)))
    if not findings:
        for proof_id, digest in selected_release_digests.items():
            try:
                latest = latest_indexed_release(root, proof_id)
                if latest is None or latest.digest != digest:
                    raise ValueError(f"{proof_id} latest indexed release changed before verdict")
            except (OSError, ValueError, KeyError, TypeError) as error:
                findings.append(Finding(manifest_path, str(error)))
        findings.extend(_check_registered_receipts(root, registered_receipts))
    return findings


def dependency_closure(proof_by_id: dict[str, dict[str, Any]], target_id: str) -> list[str]:
    """Return a target's transitive dependencies in dependency-first order."""

    if target_id not in proof_by_id:
        raise ValueError(f"unknown proof id {target_id!r}")
    ordered: list[str] = []
    visited: set[str] = set()
    active: set[str] = set()

    def visit(proof_id: str) -> None:
        if proof_id in active:
            raise ValueError(f"proof dependency cycle reaches {proof_id!r}")
        active.add(proof_id)
        for dependency in proof_by_id[proof_id]["dependencies"]:
            if dependency not in proof_by_id:
                raise ValueError(f"proof {proof_id!r} depends on unknown proof {dependency!r}")
            if dependency not in visited:
                visit(dependency)
                visited.add(dependency)
                ordered.append(dependency)
        active.remove(proof_id)

    visit(target_id)
    return ordered


def aggregate_proof_ids(registry: dict[str, Any]) -> list[str]:
    """Return every proof consumed by aggregate verdicts in registry order."""

    proof_list = registry.get("proofs", [])
    proof_by_id = {
        proof["id"]: proof
        for proof in proof_list
        if isinstance(proof, dict) and isinstance(proof.get("id"), str)
    }
    aggregate = registry.get("aggregate")
    if not isinstance(aggregate, dict):
        raise ValueError("registry has no aggregate authority")
    prerequisites = aggregate.get("prerequisites")
    if not isinstance(prerequisites, list):
        raise ValueError("registry has no aggregate prerequisites")
    required: set[str] = set()
    for proof_id in prerequisites:
        if proof_id not in proof_by_id:
            raise ValueError(f"aggregate prerequisite names unknown proof {proof_id!r}")
        required.add(proof_id)
        required.update(dependency_closure(proof_by_id, proof_id))
    verdicts = aggregate.get("verdicts")
    if not isinstance(verdicts, dict):
        raise ValueError("registry has no aggregate verdict table")
    for proof_ids in verdicts.values():
        if not isinstance(proof_ids, list):
            raise ValueError("aggregate verdict proof IDs are not a list")
        for proof_id in proof_ids:
            if proof_id not in proof_by_id:
                raise ValueError(f"aggregate verdict names unknown proof {proof_id!r}")
            required.add(proof_id)
            required.update(dependency_closure(proof_by_id, proof_id))
    return [proof["id"] for proof in proof_list if proof.get("id") in required]


def code_qualified_proof_ids(registry: dict[str, Any]) -> list[str]:
    """Select the fixed code verdict and its prerequisites, excluding operations."""

    proofs = registry.get("proofs", [])
    proof_by_id = {
        proof["id"]: proof
        for proof in proofs
        if isinstance(proof, dict) and isinstance(proof.get("id"), str)
    }
    aggregate = registry.get("aggregate")
    verdicts = aggregate.get("verdicts") if isinstance(aggregate, dict) else None
    code_proofs = verdicts.get("CODE_QUALIFIED") if isinstance(verdicts, dict) else None
    if code_proofs != EXPECTED_VERDICT_PROOFS["CODE_QUALIFIED"]:
        raise ValueError("CODE_QUALIFIED proof set differs from canonical authority")
    required = set(code_proofs)
    for proof_id in code_proofs:
        if proof_id not in proof_by_id:
            raise ValueError(f"CODE_QUALIFIED names unknown proof {proof_id!r}")
        required.update(dependency_closure(proof_by_id, proof_id))
    return [proof["id"] for proof in proofs if proof.get("id") in required]


def operational_host_identities(
    payload_by_id: dict[str, dict[str, Any]],
) -> set[tuple[str, str]]:
    """Bind deployment, activation and rollback to one actual target host."""
    return {
        (
            payload["environment"]["host"]["profile"],
            payload["environment"]["host"]["identity_digest"],
        )
        for proof_id, payload in payload_by_id.items()
        if proof_id in OPERATIONAL_HOST_PROOFS
    }


def verdict_proof_ids(
    required_proofs: list[str], proof_by_id: dict[str, dict[str, Any]]
) -> set[str]:
    result = set(required_proofs)
    for proof_id in required_proofs:
        result.update(dependency_closure(proof_by_id, proof_id))
    return result


def verdict_consistency_findings(
    required_proofs: list[str],
    *,
    payload_by_id: dict[str, dict[str, Any]],
    selected_digests: dict[str, str],
    proof_by_id: dict[str, dict[str, Any]],
    path: Path,
) -> list[Finding]:
    """Check only a verdict's proofs and their transitive prerequisites."""
    selected = verdict_proof_ids(required_proofs, proof_by_id)
    return check_aggregate(
        {proof_id: payload for proof_id, payload in payload_by_id.items() if proof_id in selected},
        selected_digests=selected_digests,
        proof_by_id=proof_by_id,
        path=path,
    )


def check_aggregate(
    payload_by_id: dict[str, dict[str, Any]],
    *,
    selected_digests: dict[str, str],
    proof_by_id: dict[str, dict[str, Any]],
    path: Path,
) -> list[Finding]:
    findings: list[Finding] = []
    for proof_id, payload in payload_by_id.items():
        for receipt in payload["dependency_receipts"]:
            dependency = receipt["proof_id"]
            if selected_digests.get(dependency) != receipt["sha256"]:
                findings.append(
                    Finding(
                        path, f"{proof_id} does not reference the selected receipt for {dependency}"
                    )
                )
    primary_sources = {
        source_content_identity(payload["source"]) for payload in payload_by_id.values()
    }
    if len(primary_sources) > 1:
        findings.append(
            Finding(path, "aggregate manifests do not share one primary source identity")
        )
    daemon_identities = {
        (payload["daemon_binary"]["path"], payload["daemon_binary"]["sha256"])
        for proof_id, payload in payload_by_id.items()
        if proof_by_id[proof_id]["binary_binding"] == "release-daemon"
        and isinstance(payload["daemon_binary"], dict)
    }
    if len(daemon_identities) > 1:
        findings.append(
            Finding(
                path,
                "aggregate release-daemon proofs do not share one daemon path and digest",
            )
        )
    paired_sources = {
        paired_content_identity(payload["source_pair"])
        for proof_id, payload in payload_by_id.items()
        if proof_by_id[proof_id]["source_binding"] == "exact-pair"
        and isinstance(payload["source_pair"], dict)
    }
    if len(paired_sources) > 1:
        findings.append(
            Finding(path, "aggregate exact-pair manifests do not share one paired source identity")
        )
    release_hosts = operational_host_identities(payload_by_id)
    if len(release_hosts) > 1:
        findings.append(
            Finding(path, "aggregate operational proofs do not share one host identity")
        )
    operational_targets = {
        json.dumps(payload["execution_result"]["target"], sort_keys=True, separators=(",", ":"))
        for proof_id, payload in payload_by_id.items()
        if proof_id in OPERATIONAL_HOST_PROOFS
        and isinstance(payload.get("execution_result"), dict)
        and payload["execution_result"].get("kind") == "operational"
        and isinstance(payload["execution_result"].get("target"), dict)
    }
    if len(operational_targets) > 1:
        findings.append(
            Finding(path, "aggregate operational actions do not share one target and configuration")
        )
    state_root_formats = {
        payload["state_root_format"]
        for proof_id, payload in payload_by_id.items()
        if proof_by_id[proof_id]["binary_binding"] == "release-daemon"
    }
    if len(state_root_formats) > 1:
        findings.append(
            Finding(path, "aggregate release-daemon proofs do not share one state-root format")
        )
    return findings


def check_aggregate_receipt(
    payload: Any,
    *,
    receipt_path: Path,
    registry: dict[str, Any],
    registry_path: Path,
    schema: dict[str, Any],
    root: Path,
    bind_source: bool,
    paired_checkouts: dict[str, Path] | None = None,
    require_ready: bool = False,
) -> list[Finding]:
    """Validate a truthful diagnostic or release-ready P12 aggregate receipt."""

    import jsonschema

    findings: list[Finding] = []
    validator = jsonschema.Draft202012Validator(schema, format_checker=jsonschema.FormatChecker())
    for error in sorted(validator.iter_errors(payload), key=lambda item: list(item.path)):
        location = ".".join(str(part) for part in error.path) or "root"
        findings.append(Finding(receipt_path, f"schema {location}: {error.message}"))
    if not isinstance(payload, dict) or findings:
        return findings

    aggregate = registry.get("aggregate")
    if not isinstance(aggregate, dict):
        return [Finding(receipt_path, "registry has no aggregate authority")]
    proof_by_id = {
        proof["id"]: proof
        for proof in registry.get("proofs", [])
        if isinstance(proof, dict) and isinstance(proof.get("id"), str)
    }
    try:
        dependency_ids = aggregate_proof_ids(registry)
    except ValueError as error:
        return [Finding(receipt_path, str(error))]

    if payload.get("aggregate_id") != aggregate.get("id"):
        findings.append(Finding(receipt_path, "aggregate_id differs from registry authority"))
    try:
        registry_relative = registry_path.relative_to(root).as_posix()
        registry_digest = _payload_sha256(root, registry_relative, label="proof registry")
    except (OSError, ValueError) as error:
        findings.append(Finding(receipt_path, f"proof registry is unreadable: {error}"))
    else:
        if payload.get("registry_sha256") != registry_digest:
            findings.append(Finding(receipt_path, "registry_sha256 is not the current registry"))

    receipts = payload.get("dependency_receipts")
    if not isinstance(receipts, list):
        return findings
    receipt_ids = [item.get("proof_id") for item in receipts if isinstance(item, dict)]
    if receipt_ids != dependency_ids:
        findings.append(
            Finding(
                receipt_path, "aggregate dependency receipts are not the ordered verdict closure"
            )
        )

    excluded_pair_paths = tuple((paired_checkouts or {}).values())
    source_cache: dict[tuple[Path, Path | None, tuple[Path, ...]], dict[str, Any]] = {}
    pair_cache: dict[tuple[Path, str, Path], dict[str, Any]] = {}
    current_source = _cached_proof_source_snapshot(
        source_cache,
        root,
        manifest_path=receipt_path,
        proof=aggregate,
        excluded_paths=excluded_pair_paths,
    )
    if source_content_identity(payload["source"]) != source_content_identity(current_source):
        findings.append(Finding(receipt_path, "aggregate source is not current source"))

    expected_pair: dict[str, Any] | None = None
    repository = aggregate.get("paired_repository")
    checkout = (paired_checkouts or {}).get(repository) if isinstance(repository, str) else None
    source_requests: list[tuple[Path, dict[str, Any], tuple[Path, ...]]] = []
    pair_requests: list[tuple[Path, str, Path]] = []
    if bind_source:
        source_requests.append((receipt_path, aggregate, excluded_pair_paths))
        if checkout is None:
            findings.append(
                Finding(receipt_path, f"aggregate requires paired checkout for {repository!r}")
            )
        else:
            try:
                expected_pair = _cached_paired_source_snapshot(
                    pair_cache,
                    checkout,
                    repository=repository,
                    dependency_lock=Path(aggregate["paired_dependency_lock"]),
                )
            except (OSError, RuntimeError, ValueError) as error:
                findings.append(
                    Finding(receipt_path, f"cannot bind aggregate source_pair: {error}")
                )
            else:
                pair_requests.append(
                    (checkout, repository, Path(aggregate["paired_dependency_lock"]))
                )
                if paired_content_identity(payload["source_pair"]) != paired_content_identity(
                    expected_pair
                ):
                    findings.append(
                        Finding(receipt_path, "aggregate source_pair is not current paired source")
                    )

    payload_by_id: dict[str, dict[str, Any]] = {}
    selected_digests: dict[str, str] = {}
    registered_receipts: dict[str, _RegisteredReceipt] = {}
    dependency_statuses: dict[str, str] = {}
    for proof_id in dependency_ids:
        proof = proof_by_id[proof_id]
        matching = [
            item for item in receipts if isinstance(item, dict) and item.get("proof_id") == proof_id
        ]
        if len(matching) != 1:
            findings.append(
                Finding(receipt_path, f"aggregate requires exactly one receipt for {proof_id!r}")
            )
            continue
        receipt = matching[0]
        if receipt.get("path") != proof["artifact"]:
            findings.append(
                Finding(receipt_path, f"aggregate receipt path differs for {proof_id!r}")
            )
            continue
        manifest_path, path_error = _payload_repo_file(
            root,
            proof["artifact"],
            label=f"aggregate dependency {proof_id!r}",
        )
        if path_error is not None:
            findings.append(Finding(receipt_path, path_error))
            continue
        assert manifest_path is not None
        expected_status = "NOT_RUN"
        expected_sha256: str | None = None
        manifest_findings: list[Finding] = []
        manifest: Any = None
        if proof.get("authority_state") != "executable":
            expected_status = "BLOCKED"
        elif _payload_entry_absent(root, proof["artifact"], label="aggregate dependency"):
            expected_status = "NOT_RUN"
        else:
            try:
                observed = _observe_registered_receipt(root, proof["artifact"])
                manifest_bytes = observed.raw
                expected_sha256 = hashlib.sha256(manifest_bytes).hexdigest()
                manifest = parse_proof_json(manifest_bytes)
                proof_repository = proof.get("paired_repository")
                manifest_checkout = (
                    (paired_checkouts or {}).get(proof_repository)
                    if isinstance(proof_repository, str)
                    else None
                )
                bound_source = None
                bound_source_pair = None
                if bind_source:
                    manifest_exclusions = () if manifest_checkout is None else (manifest_checkout,)
                    source_requests.append((manifest_path, proof, manifest_exclusions))
                    bound_source = _cached_proof_source_snapshot(
                        source_cache,
                        root,
                        manifest_path=manifest_path,
                        proof=proof,
                        excluded_paths=manifest_exclusions,
                    )
                    if manifest_checkout is not None:
                        dependency_lock = Path(proof["paired_dependency_lock"])
                        try:
                            bound_source_pair = _cached_paired_source_snapshot(
                                pair_cache,
                                manifest_checkout,
                                repository=proof_repository,
                                dependency_lock=dependency_lock,
                            )
                        except (OSError, RuntimeError, ValueError):
                            # Preserve check_manifest's contextual finding on
                            # an invalid paired checkout.
                            bound_source_pair = None
                        else:
                            pair_requests.append(
                                (manifest_checkout, proof_repository, dependency_lock)
                            )
                manifest_findings = check_manifest(
                    manifest,
                    manifest_path=manifest_path,
                    proof=proof,
                    schema=_payload_json(
                        root, proof["artifact_schema"], label="proof artifact schema"
                    ),
                    root=root,
                    bind_source=bind_source,
                    allow_non_passed=True,
                    paired_checkouts=paired_checkouts,
                    proof_by_id=proof_by_id,
                    bound_source=bound_source,
                    bound_source_pair=bound_source_pair,
                )
            except (OSError, ValueError, UnicodeDecodeError, json.JSONDecodeError) as error:
                manifest_findings = [
                    Finding(manifest_path, f"aggregate dependency is unreadable: {error}")
                ]
            if manifest_findings:
                expected_status = "FAILED"
            elif isinstance(manifest, dict):
                expected_status = {
                    "passed": "PASSED",
                    "failed": "FAILED",
                    "blocked": "BLOCKED",
                    "not_run": "NOT_RUN",
                }[manifest["status"]]
                if expected_status == "PASSED":
                    payload_by_id[proof_id] = manifest
                    selected_digests[proof_id] = expected_sha256
                    registered_receipts[proof["artifact"]] = observed

        dependency_statuses[proof_id] = expected_status
        if receipt.get("sha256") != expected_sha256:
            findings.append(
                Finding(receipt_path, f"aggregate dependency digest mismatch: {proof_id!r}")
            )
        if receipt.get("status") != expected_status:
            findings.append(
                Finding(
                    receipt_path,
                    f"aggregate dependency status differs for {proof_id!r}: expected {expected_status}",
                )
            )
        if require_ready and expected_status != "PASSED":
            findings.extend(manifest_findings)
            findings.append(
                Finding(receipt_path, f"release aggregate dependency is not PASSED: {proof_id!r}")
            )

    consistency_findings = check_aggregate(
        payload_by_id, selected_digests=selected_digests, proof_by_id=proof_by_id, path=receipt_path
    )
    if require_ready:
        findings.extend(consistency_findings)
    all_dependencies_passed = len(dependency_statuses) == len(dependency_ids) and all(
        status == "PASSED" for status in dependency_statuses.values()
    )
    release_ready_inputs = all_dependencies_passed and not consistency_findings
    expected_daemon: dict[str, str] | None = None
    expected_host: dict[str, str] | None = None
    expected_state_root: str | None = None
    if release_ready_inputs:
        daemon_values = {
            (manifest["daemon_binary"]["path"], manifest["daemon_binary"]["sha256"])
            for proof_id, manifest in payload_by_id.items()
            if proof_by_id[proof_id]["binary_binding"] == "release-daemon"
        }
        host_values = operational_host_identities(payload_by_id)
        root_values = {
            manifest["state_root_format"]
            for proof_id, manifest in payload_by_id.items()
            if proof_by_id[proof_id]["binary_binding"] == "release-daemon"
        }
        if len(daemon_values) == 1:
            daemon_path, daemon_sha = next(iter(daemon_values))
            expected_daemon = {"path": daemon_path, "sha256": daemon_sha}
        if len(host_values) == 1:
            host_profile, host_digest = next(iter(host_values))
            expected_host = {"profile": host_profile, "identity_digest": host_digest}
        if len(root_values) == 1:
            expected_state_root = next(iter(root_values))
    if payload.get("daemon_binary") != expected_daemon:
        findings.append(Finding(receipt_path, "aggregate daemon_binary is not derived authority"))
    if payload.get("release_host") != expected_host:
        findings.append(Finding(receipt_path, "aggregate release_host is not derived authority"))
    if payload.get("state_root_format") != expected_state_root:
        findings.append(
            Finding(receipt_path, "aggregate state_root_format is not derived authority")
        )

    verdicts = payload.get("verdicts")
    registered_verdicts = aggregate.get("verdicts")
    expected_verdict_statuses: dict[str, str] = {}
    if isinstance(verdicts, dict) and isinstance(registered_verdicts, dict):
        for verdict in sorted(VERDICTS):
            actual = verdicts.get(verdict)
            expected_proofs = registered_verdicts.get(verdict)
            if not isinstance(actual, dict):
                continue
            if actual.get("required_proofs") != expected_proofs:
                findings.append(
                    Finding(receipt_path, f"aggregate verdict proof set differs for {verdict}")
                )
            required_statuses = [
                dependency_statuses.get(proof_id, "FAILED")
                for proof_id in verdict_proof_ids(expected_proofs, proof_by_id)
            ]
            verdict_findings = verdict_consistency_findings(
                expected_proofs,
                payload_by_id=payload_by_id,
                selected_digests=selected_digests,
                proof_by_id=proof_by_id,
                path=receipt_path,
            )
            if verdict_findings and all(status == "PASSED" for status in required_statuses):
                expected_status = "FAILED"
            elif "FAILED" in required_statuses:
                expected_status = "FAILED"
            elif "BLOCKED" in required_statuses:
                expected_status = "BLOCKED"
            elif "NOT_RUN" in required_statuses:
                expected_status = "NOT_RUN"
            else:
                expected_status = "PASSED"
            expected_verdict_statuses[verdict] = expected_status
            if actual.get("status") != expected_status:
                findings.append(
                    Finding(
                        receipt_path,
                        f"aggregate verdict status differs for {verdict}: expected {expected_status}",
                    )
                )
    expected_ready = (
        set(expected_verdict_statuses) == VERDICTS
        and all(status == "PASSED" for status in expected_verdict_statuses.values())
        and release_ready_inputs
    )
    if payload.get("production_ready") is not expected_ready:
        findings.append(Finding(receipt_path, "aggregate production_ready is not derived verdict"))
    if require_ready and not expected_ready:
        findings.append(Finding(receipt_path, "aggregate is not production ready"))
    if bind_source:
        final_source_cache: dict[tuple[Path, Path | None, tuple[Path, ...]], dict[str, Any]] = {}
        final_pair_cache: dict[tuple[Path, str, Path], dict[str, Any]] = {}
        for manifest_path, proof, exclusions in source_requests:
            _cached_proof_source_snapshot(
                final_source_cache,
                root,
                manifest_path=manifest_path,
                proof=proof,
                excluded_paths=exclusions,
            )
        for pair_checkout, pair_repository, dependency_lock in pair_requests:
            _cached_paired_source_snapshot(
                final_pair_cache,
                pair_checkout,
                repository=pair_repository,
                dependency_lock=dependency_lock,
            )
        if final_source_cache != source_cache or final_pair_cache != pair_cache:
            findings.append(Finding(receipt_path, "source changed during aggregate validation"))
        cutover = payload_by_id.get(R5_PROOF)
        if not findings and cutover is not None:
            findings.extend(_recheck_r5_suppliers(root, cutover, receipt_path, paired_checkouts))
    for proof_id, digest in selected_digests.items():
        if proof_id in P11_RELEASE_PROOFS:
            try:
                require_current_release_alias(
                    root, payload_by_id[proof_id], digest, proof_by_id[proof_id]["artifact"]
                )
            except (OSError, ValueError, TypeError, KeyError) as error:
                findings.append(Finding(receipt_path, str(error)))
    findings.extend(_check_registered_receipts(root, registered_receipts))
    return findings


def _parse_paired_checkouts(values: list[str]) -> tuple[dict[str, Path], list[str]]:
    checkouts: dict[str, Path] = {}
    errors: list[str] = []
    for value in values:
        repository, separator, raw_path = value.partition("=")
        if not separator or not repository or not raw_path:
            errors.append(f"invalid --paired-checkout {value!r}; expected REPOSITORY=PATH")
            continue
        if repository in checkouts:
            errors.append(f"duplicate --paired-checkout for {repository!r}")
            continue
        checkouts[repository] = Path(raw_path)
    return checkouts, errors


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--registry", type=Path, default=None)
    parser.add_argument("--schema", type=Path, default=None)
    parser.add_argument("--manifest", action="append", type=Path, default=[])
    selection = parser.add_mutually_exclusive_group()
    selection.add_argument("--require-all", action="store_true")
    selection.add_argument("--require-code-qualified", action="store_true")
    selection.add_argument("--dependencies-of", metavar="PROOF_ID")
    parser.add_argument(
        "--paired-checkout",
        action="append",
        default=[],
        metavar="REPOSITORY=PATH",
    )
    parser.add_argument("--bind-source", action="store_true")
    return parser.parse_args(argv)


def _main_locked(
    argv: list[str] | None = None, *, proof_lock: ProofStoreLease | None = None
) -> int:
    args = parse_args(argv)
    root = args.root.resolve()
    registry_path = args.registry or root / "tools/ci/proof-authority.toml"
    schema_path = args.schema
    registry_path = registry_path if registry_path.is_absolute() else Path.cwd() / registry_path
    if schema_path is not None and not schema_path.is_absolute():
        schema_path = Path.cwd() / schema_path
    try:
        registry = tomllib.loads(
            _explicit_file_bytes(registry_path, label="proof registry").decode("utf-8")
        )
    except (OSError, ValueError, json.JSONDecodeError, tomllib.TOMLDecodeError) as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 2

    require_current = (
        args.require_all or args.require_code_qualified or args.dependencies_of is not None
    )
    findings = check_registry(registry, root=root, path=registry_path)
    if require_current:
        for label, path in (("registry", registry_path), ("schema", schema_path)):
            if path is None:
                continue
            try:
                path.relative_to(root)
            except ValueError:
                findings.append(
                    Finding(path, f"authoritative {label} must be inside repository root")
                )
    proof_by_id = {
        proof["id"]: proof
        for proof in registry.get("proofs", [])
        if isinstance(proof, dict) and isinstance(proof.get("id"), str)
    }
    paired_checkouts, paired_errors = _parse_paired_checkouts(args.paired_checkout)
    findings.extend(Finding(registry_path, message) for message in paired_errors)
    paired_repositories = {
        proof["paired_repository"]
        for proof in proof_by_id.values()
        if proof.get("source_binding") == "exact-pair"
        and isinstance(proof.get("paired_repository"), str)
    }
    for repository in paired_checkouts.keys() - paired_repositories:
        findings.append(
            Finding(registry_path, f"--paired-checkout names unknown repository {repository!r}")
        )
    manifest_paths = [path if path.is_absolute() else root / path for path in args.manifest]
    expected_proof_by_path = {
        root / proof["artifact"]: proof_id
        for proof_id, proof in proof_by_id.items()
        if isinstance(proof.get("artifact"), str)
    }

    def require_registered_manifest(proof_id: str) -> None:
        proof = proof_by_id[proof_id]
        if proof.get("authority_state") != "executable":
            reason = proof.get("staged_reason")
            detail = f": {reason}" if isinstance(reason, str) else ""
            findings.append(
                Finding(
                    registry_path,
                    f"required proof {proof_id!r} is staged and cannot issue an "
                    f"authoritative manifest{detail}",
                )
            )
            return
        manifest_path, path_error = _payload_repo_file(
            root,
            proof["artifact"],
            label=f"proof {proof_id!r} manifest artifact",
        )
        if path_error is not None:
            findings.append(Finding(registry_path, path_error))
            return
        assert manifest_path is not None
        manifest_paths.append(manifest_path)
        expected_proof_by_path[manifest_path] = proof_id

    if args.require_all:
        if not args.bind_source:
            findings.append(Finding(registry_path, "--require-all requires --bind-source"))
        for proof_id in proof_by_id:
            require_registered_manifest(proof_id)
    if args.require_code_qualified:
        if not args.bind_source:
            findings.append(
                Finding(registry_path, "--require-code-qualified requires --bind-source")
            )
        try:
            code_ids = code_qualified_proof_ids(registry)
        except ValueError as error:
            findings.append(Finding(registry_path, str(error)))
        else:
            for proof_id in code_ids:
                require_registered_manifest(proof_id)
    if args.dependencies_of is not None:
        if not args.bind_source:
            findings.append(Finding(registry_path, "--dependencies-of requires --bind-source"))
        try:
            dependency_ids = dependency_closure(proof_by_id, args.dependencies_of)
        except ValueError as error:
            findings.append(Finding(registry_path, str(error)))
        else:
            for proof_id in dependency_ids:
                require_registered_manifest(proof_id)
    seen_paths: set[Path] = set()
    seen_proofs: set[str] = set()
    payload_by_id: dict[str, dict[str, Any]] = {}
    selected_digests: dict[str, str] = {}
    registered_receipts: dict[str, _RegisteredReceipt] = {}
    for manifest_path in manifest_paths:
        if manifest_path in seen_paths:
            continue
        seen_paths.add(manifest_path)
        if not manifest_path.is_file():
            findings.append(Finding(manifest_path, "required proof manifest is missing"))
            continue
        expected_proof_id = expected_proof_by_path.get(Path(os.path.abspath(manifest_path)))
        try:
            if manifest_path not in expected_proof_by_path:
                manifest_bytes = _explicit_file_bytes(manifest_path, label="proof manifest")
            else:
                relative = manifest_path.relative_to(root).as_posix()
                observed = _observe_registered_receipt(root, relative)
                registered_receipts[relative] = observed
                manifest_bytes = observed.raw
            payload = parse_proof_json(manifest_bytes)
        except (OSError, ValueError, UnicodeDecodeError, json.JSONDecodeError) as error:
            findings.append(Finding(manifest_path, f"unreadable proof manifest: {error}"))
            continue
        proof_id = payload.get("proof_id") if isinstance(payload, dict) else None
        if expected_proof_id is not None and proof_id != expected_proof_id:
            findings.append(
                Finding(
                    manifest_path,
                    f"registered artifact requires proof_id {expected_proof_id!r}, got {proof_id!r}",
                )
            )
            continue
        replay = manifest_path.is_relative_to(root / PROOF_ARCHIVE_ROOT)
        manifest_digest = hashlib.sha256(manifest_bytes).hexdigest()
        proof = proof_by_id.get(proof_id) if isinstance(proof_id, str) else None
        if proof is None and replay and not (require_current or args.bind_source):
            try:
                canonical = root / proof_archive_relative_path(payload, manifest_digest)
                if manifest_path != canonical:
                    raise ValueError("retired proof manifest is not its immutable archive path")
                proof = committed_proof_authorities(root, payload["source"]["head"])[proof_id]
            except (OSError, KeyError, TypeError, ValueError) as error:
                findings.append(
                    Finding(manifest_path, f"cannot replay retired proof authority: {error}")
                )
                continue
        if proof is None:
            findings.append(Finding(manifest_path, f"proof_id {proof_id!r} is not registered"))
            continue
        if proof_id in seen_proofs:
            findings.append(Finding(manifest_path, f"duplicate manifest for proof_id {proof_id!r}"))
            continue
        seen_proofs.add(proof_id)
        schema = None
        if schema_path is not None and not replay:
            try:
                schema = parse_proof_json(
                    _explicit_file_bytes(schema_path, label="proof manifest schema")
                )
            except (OSError, ValueError) as error:
                findings.append(Finding(manifest_path, str(error)))
                continue
        manifest_findings = check_manifest(
            payload,
            manifest_path=manifest_path,
            proof=proof,
            schema=schema,
            root=root,
            bind_source=args.bind_source,
            paired_checkouts=paired_checkouts,
            proof_by_id=proof_by_id,
            replay_authority=replay,
        )
        findings.extend(manifest_findings)
        if not manifest_findings:
            payload_by_id[proof_id] = payload
            selected_digests[proof_id] = manifest_digest

    if require_current:
        findings.extend(
            check_aggregate(
                payload_by_id,
                selected_digests=selected_digests,
                proof_by_id=proof_by_id,
                path=registry_path,
            )
        )

    if args.require_all:
        aggregate = registry.get("aggregate")
        if isinstance(aggregate, dict):
            aggregate_path, path_error = _payload_repo_file(
                root,
                aggregate.get("artifact"),
                label="registered aggregate artifact",
            )
            if path_error is not None:
                findings.append(Finding(registry_path, path_error))
            elif aggregate_path is None or not aggregate_path.is_file():
                findings.append(Finding(registry_path, "registered aggregate artifact is missing"))
            else:
                try:
                    observed = _observe_registered_receipt(root, aggregate["artifact"])
                    registered_receipts[aggregate["artifact"]] = observed
                    aggregate_payload = parse_proof_json(observed.raw)
                    aggregate_schema = _payload_json(
                        root, aggregate["schema"], label="aggregate schema"
                    )
                except (OSError, ValueError, UnicodeDecodeError, json.JSONDecodeError) as error:
                    findings.append(
                        Finding(aggregate_path, f"unreadable aggregate artifact: {error}")
                    )
                else:
                    findings.extend(
                        check_aggregate_receipt(
                            aggregate_payload,
                            receipt_path=aggregate_path,
                            registry=registry,
                            registry_path=registry_path,
                            schema=aggregate_schema,
                            root=root,
                            bind_source=True,
                            paired_checkouts=paired_checkouts,
                            require_ready=True,
                        )
                    )

    if proof_lock is not None:
        proof_lock.check()
    if not findings:
        findings.extend(_check_registered_receipts(root, registered_receipts))
    if findings:
        for finding in findings:
            print(f"REFUSED {finding.render()}", file=sys.stderr)
        print(f"FAIL: {len(findings)} proof-authority finding(s)", file=sys.stderr)
        return 1
    if not manifest_paths:
        print(
            f"REGISTRY_ONLY: {len(proof_by_id)} registered proof(s); "
            "0 manifest(s) validated; execution proof not checked"
        )
    else:
        print(
            f"OK: {len(proof_by_id)} registered proof(s); {len(seen_proofs)} manifest(s) validated"
        )
    return 0


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    try:
        with proof_store_lock(args.root, exclusive=False) as lease:
            return _main_locked(argv, proof_lock=lease)
    except (OSError, ProofStoreLockRefused) as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
