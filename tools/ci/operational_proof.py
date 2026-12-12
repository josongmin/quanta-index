#!/usr/bin/env python3
"""Run a registered P11 operational contract and issue its canonical manifest."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
from collections.abc import Callable
from datetime import datetime, timezone
from pathlib import Path
from types import ModuleType

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from tools.ci import p11_attestation  # noqa: E402


def _prepare_standalone_signer() -> str | None:
    signer_socket = os.environ.pop(p11_attestation.SOCKET_ENV, None)
    p11_attestation.remove_signing_agent(os.environ, signer_socket)
    deferred_site = sys.flags.isolated and sys.flags.no_site
    if signer_socket and not deferred_site:
        print(
            "operational proof refused: P11 signing requires the isolated launcher", file=sys.stderr
        )
        raise SystemExit(2)
    if deferred_site:
        p11_attestation.add_installed_package_paths()
    return signer_socket


# The operational modules can import installed dependencies on Python 3.10.
_STANDALONE_SIGNER = _prepare_standalone_signer() if __name__ == "__main__" else None

from tools.benchmark.evidence import RawFile  # noqa: E402
from tools.ci import proof_operational_result as operation  # noqa: E402
from tools.ci.paired_cargo_resolution import hold_supplier_python  # noqa: E402
from tools.ci.proof_store_lock import ProofStoreLease  # noqa: E402


def _current_operational_receipt(root: Path, proof: dict, checker: ModuleType):
    alias = proof["artifact"]

    def observe_alias():
        try:
            return checker._observe_registered_receipt(root, alias)
        except FileNotFoundError:
            return None

    latest = checker.latest_indexed_release(root, proof["id"])
    receipt = observe_alias()
    if receipt is None:
        operation._require(latest is None, "current operational alias is missing from its index")
    else:
        operation._require(
            latest is not None and hashlib.sha256(receipt.raw).hexdigest() == latest.digest,
            "current operational alias differs from its index",
        )
    confirmed = checker.latest_indexed_release(root, proof["id"])
    operation._require(
        (confirmed.digest if confirmed is not None else None)
        == (latest.digest if latest is not None else None),
        "latest indexed operational receipt changed while validating its alias",
    )
    operation._require(
        observe_alias() == receipt,
        "current operational alias changed while confirming its index",
    )
    return latest, receipt


def _require_resolved_attempt(root: Path, proof: dict, checker: ModuleType):
    latest, receipt = _current_operational_receipt(root, proof, checker)
    if latest is not None:
        operation._require(
            latest.payload["status"] != "blocked",
            f"unresolved operational attempt (receipt sha256:{latest.digest}); preserve the "
            "original output and escalate to the registered P11 owner",
        )
    return latest, receipt


def _run_registered(
    args: argparse.Namespace,
    checker: ModuleType,
    writer: ModuleType,
    *,
    proof_lock: ProofStoreLease,
    signer_socket: str | None = None,
    python_fd: int | None = None,
) -> None:
    registry_path = ROOT / "tools/ci/proof-authority.toml"
    registry = checker._read_toml(registry_path)
    proof_by_id = {proof["id"]: proof for proof in registry["proofs"]}
    proof = proof_by_id[args.proof_id]
    operation._require(
        proof["authority_state"] == "executable",
        "staged operational action: concrete contract and authorized target inputs are missing",
    )
    findings = checker.check_registry(registry, root=ROOT, path=registry_path)
    operation._require(not findings, "; ".join(item.render() for item in findings))
    proof_lock.check()
    previous, previous_alias = _require_resolved_attempt(ROOT, proof, checker)
    predecessor = writer._OperationalReceiptIdentity(
        digest=previous.digest if previous is not None else None,
        parent=previous_alias.parent if previous_alias is not None else None,
        entry=previous_alias.entry if previous_alias is not None else None,
    )
    output = args.output or (
        Path(os.environ["QUANTA_PROOF_RAW_DIR"]) if os.environ.get("QUANTA_PROOF_RAW_DIR") else None
    )
    pair = args.paired_checkout or (
        Path(os.environ["SEMANTICA_CHECKOUT"]) if os.environ.get("SEMANTICA_CHECKOUT") else None
    )
    operation._require(
        output is not None and pair is not None,
        "operational action requires a fresh raw output and exact paired checkout",
    )
    output = (ROOT / output).absolute()
    pair = pair.resolve()
    environment = operation.observed_host_environment()
    canonical_environment = writer._host_environment(environment)
    source = checker.proof_source_snapshot(
        ROOT, manifest_path=ROOT / proof["artifact"], proof=proof, excluded_paths=(output, pair)
    )
    source_pair = checker.paired_source_snapshot(
        pair,
        repository=proof["paired_repository"],
        dependency_lock=Path(proof["paired_dependency_lock"]),
    )
    schema_path = ROOT / proof["artifact_schema"]
    raw_contract = checker.HANDOFF_VALIDATION._read_repo_regular_bytes(
        ROOT, proof["operational_contract"], label="operational contract"
    )
    contract = operation.validate_contract(ROOT, proof, raw_contract)
    daemon = None
    dependency_receipts = writer._resolve_dependencies(ROOT, proof, proof_by_id, checker)
    # Refuse a missing/stale prerequisite before any target mutation.
    for receipt in dependency_receipts:
        dependency_id = receipt["proof_id"]
        dependency = proof_by_id[dependency_id]
        payload = checker._payload_json(ROOT, receipt["path"], label="operational prerequisite")
        findings = checker.check_manifest(
            payload,
            proof=dependency,
            root=ROOT,
            manifest_path=ROOT / receipt["path"],
            bind_source=True,
            require_current_dependencies=True,
            proof_by_id=proof_by_id,
            paired_checkouts={proof["paired_repository"]: pair},
        )
        operation._require(not findings, "; ".join(item.render() for item in findings))
        operation.validate_prerequisite_target(operation.target_identity(contract), payload)
        binary = payload["daemon_binary"]
        operation._require(
            isinstance(binary, dict)
            and (
                daemon is None
                or (daemon["path"], daemon["sha256"]) == (binary["path"], binary["sha256"])
            ),
            "operational prerequisites attest different daemon binaries",
        )
        daemon = binary
        if dependency_id in operation.ACTIONS:
            operation._require(
                payload["environment"]["host"]["identity_digest"]
                == canonical_environment["host"]["identity_digest"],
                "operational prerequisite belongs to a different host",
            )
        environment["toolchain"] = payload["environment"]["toolchain"]
        environment["features"] = payload["environment"]["features"]
    operation._require(daemon is not None, "operational action lacks an attested release daemon")
    inputs = dict.fromkeys(writer.INPUT_NAMES)
    inputs["config"] = {"path": proof["operational_contract"]}
    binding = operation.manifest_binding(
        {
            "source": source,
            "source_pair": source_pair,
            "daemon_binary": daemon,
            "environment": writer._host_environment(environment),
            "inputs": operation.release_inputs(raw_contract),
            "state_root_format": contract["expected"]["state_root_format"],
            "dependency_receipts": dependency_receipts,
        }
    )
    common = {
        "environment": environment,
        "daemon_binary": daemon["path"],
        "state_root_format": binding["state_root_format"],
        "inputs": inputs,
    }
    pending_alias = None

    def capture_terminal(
        name: str,
        terminal: dict,
        output_fd: int,
        check_output: Callable[[], None],
    ) -> RawFile:
        path = output / name
        raw = (json.dumps({**common, **terminal}, sort_keys=True, indent=2) + "\n").encode()
        check_output()
        return operation._publish_captured_output(ROOT, path.relative_to(ROOT), output_fd, raw)

    def publish(
        terminal_ref: RawFile,
        check_output: Callable[[], None],
        *,
        reserve: bool,
    ):
        def check_terminal() -> None:
            check_output()
            terminal_ref.verify()

        return writer._publish_manifest_locked(
            root=ROOT,
            proof_id=args.proof_id,
            terminal_input_path=terminal_ref.path,
            terminal_ref=terminal_ref,
            registry_path=registry_path,
            schema_path=schema_path,
            paired_checkout=pair,
            check_output=check_terminal,
            expected_predecessor=predecessor if reserve else None,
            expected_pending=None if reserve else pending_alias,
        )

    def before_action(
        output_fd: int, check_output: Callable[[], None], pre_ended_at: datetime
    ) -> Callable[[], datetime]:
        nonlocal pending_alias
        # Invalidate the old success durably before the first call that can change the target.
        now = datetime.now(timezone.utc)
        operation._require(
            pre_ended_at <= now, "operational clock moved backwards before pending publication"
        )
        attempt_artifacts = (
            "pre.request.json",
            "pre/execution.json",
            "pre/stdout",
            "pre/stderr",
            "action.request.json",
        )
        pending = capture_terminal(
            "pending.json",
            {
                "status": "blocked",
                "counts": dict.fromkeys(operation.PASSED_ACTION_COUNTS, 0),
                "started_at": now.isoformat(),
                "ended_at": now.isoformat(),
                "artifacts": [
                    proof["operational_contract"],
                    *((output / name).relative_to(ROOT).as_posix() for name in attempt_artifacts),
                ],
            },
            output_fd,
            check_output,
        )
        published = publish(pending, check_output, reserve=True)
        operation._require(
            published.status == "blocked", "operational attempt did not publish a blocked receipt"
        )
        pending_alias = published.alias

        def require_pending() -> datetime:
            proof_lock.check()
            try:
                current, alias = _current_operational_receipt(ROOT, proof, checker)
                writer._require_pending_receipt(current, published.digest)
                operation._require(
                    alias.parent == published.alias.parent and alias.entry == published.alias.entry,
                    "pending operational alias identity changed",
                )
                checker.require_release_receipt_elapsed(current.payload)
                operation._require(
                    pre_ended_at <= operation._time(current.payload["started_at"]),
                    "pending operational receipt predates the completed pre observation",
                )
                return operation._time(current.payload["ended_at"])
            except (OSError, ValueError) as error:
                raise operation.ExecutionResultError(
                    f"pending operational receipt changed: {error}"
                ) from error

        return require_pending

    def prepare_result(
        result: dict,
        artifacts: list[str],
        record: dict,
        output_fd: int,
        check_output: Callable[[], None],
    ) -> tuple[RawFile, Callable[[], None]]:
        operation._require(pending_alias is not None, "operational attempt lacks a blocked receipt")
        terminal_ref = capture_terminal(
            "terminal.json",
            {
                "status": "passed",
                "counts": operation.PASSED_ACTION_COUNTS,
                "started_at": record["steps"][0]["started_at"],
                "ended_at": record["steps"][-1]["ended_at"],
                "artifacts": artifacts,
                "execution_result": result,
                "source_binding": {key: binding[key] for key in ("source", "source_pair")},
            },
            output_fd,
            check_output,
        )

        def commit() -> None:
            publish(terminal_ref, check_output, reserve=False)

        return terminal_ref, commit

    operation.run_action(
        ROOT,
        proof,
        binding,
        output,
        paired_checkout=pair,
        before_action=before_action,
        proof_lock=proof_lock,
        prepare_result=prepare_result,
        signer_socket=signer_socket,
        python_fd=python_fd,
    )


def main(
    argv: list[str] | None = None, *, signer_socket: str | None = None, python_fd: int | None = None
) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("proof_id", choices=tuple(operation.ACTIONS))
    parser.add_argument("--output", type=Path)
    parser.add_argument("--paired-checkout", type=Path)
    args = parser.parse_args(argv)
    try:
        checker, writer = operation._checker(), operation._writer()
        with hold_supplier_python(python_fd), writer.proof_write_lock(ROOT) as proof_lock:
            _run_registered(
                args,
                checker,
                writer,
                proof_lock=proof_lock,
                signer_socket=signer_socket,
                python_fd=python_fd,
            )
    except (OSError, ValueError, KeyError, TypeError, RuntimeError) as error:
        print(f"operational proof refused: {error}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    # The signed shell launcher carries its approved interpreter on FD 9.
    raise SystemExit(
        main(signer_socket=_STANDALONE_SIGNER, python_fd=9 if _STANDALONE_SIGNER else None)
    )
