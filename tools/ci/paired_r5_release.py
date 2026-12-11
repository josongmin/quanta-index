"""Issue and replay the formal P11 envelope around the paired runner's QBC captures."""

from __future__ import annotations

import hashlib
import json
import os
import secrets
import uuid
from collections.abc import Callable, Mapping
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from tools.benchmark.evidence import RawFile
from tools.ci import binary_custody, p11_attestation
from tools.ci.daemon_execution_evidence import (
    R5_PROOF,
    R5_WITNESS_FILE,
    REGISTRY_PATH,
    R5Case,
    r5_cases,
    read_proof_registry,
)
from tools.ci.lint.handoff_validation import (
    _claim_output_directory,
    _open_repo_output_parent,
    _unlink_output_if_same,
)
from tools.ci.paired_r5_result import (
    INDEX,
    SCHEMA,
    _frozen,
    _qbc_modules,
    has_resolution_suppliers,
    phase_command,
    publish_paired_output,
    read_runner_capture,
    release_phase_nonce,
    require_evidence_root,
    require_qbc_recipe_authority,
    validate_locator,
    validate_resolution_records,
    verify_pair_boundary,
    verify_resolution_suppliers,
    verify_runner_capture,
)
from tools.ci.proof_execution_result import _bound_artifact_bytes
from tools.ci.proof_json import parse_proof_json
from tools.ci.proof_operational_result import (
    _checker,
    _time,
    _writer,
    manifest_binding,
    observed_host_environment,
    release_inputs,
    validate_release_prerequisite,
)

PROOF_ID = R5_PROOF
SIGNATURE = INDEX + ".sig"


def _sha(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def _canonical(value: Any) -> bytes:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()


def _statement(index: bytes, binding: dict, start: str, end: str) -> bytes:
    return _canonical(
        {"index_sha256": _sha(index), "binding": binding, "started_at": start, "ended_at": end}
    )


def _capture_names(cases: tuple[R5Case, ...]) -> list[str]:
    return [R5_WITNESS_FILE] + [
        f"{case[0]}-{phase}-{name}"
        for case in cases
        for phase in ("list", "run")
        for name in ("completion.json", "receipt.json", "stdout.log", "stderr.log")
    ]


def _runs(directory: Path, cases: tuple[R5Case, ...]) -> list[dict[str, str]]:
    return [
        {
            "format": "nextest-jsonl",
            "inventory": str(directory / f"{case[0]}-list-stdout.log"),
            "events": str(directory / f"{case[0]}-run-stdout.log"),
        }
        for case in cases
    ]


def admit_release(
    root: Path,
    pair: Path,
    daemon: str | None,
    *,
    preflight_signer: bool = True,
    signer_socket: str | None = None,
) -> dict | None:
    """Admit the current P10 receipt and optionally check a previously pinned daemon digest."""
    registry = read_proof_registry(root)
    proofs = {p["id"]: p for p in registry["proofs"]}
    proof = proofs[PROOF_ID]
    if proof["authority_state"] == "staged":
        return None
    checker, writer = _checker(), _writer()
    findings = checker.check_registry(registry, root=root, path=root / REGISTRY_PATH)
    if findings or proof["authority_state"] != "executable":
        raise ValueError(
            "invalid paired release authority: " + "; ".join(f.message for f in findings)
        )
    environment = observed_host_environment()
    receipts = writer._resolve_dependencies(root, proof, proofs, checker)
    (receipt,) = receipts
    dep = proofs[receipt["proof_id"]]
    prev = parse_proof_json(_bound_artifact_bytes(root, receipt))
    findings = checker.check_manifest(
        prev,
        proof=dep,
        root=root,
        manifest_path=root / receipt["path"],
        bind_source=True,
        proof_by_id=proofs,
        require_current_dependencies=True,
    )
    if findings:
        raise ValueError(
            "invalid paired release prerequisite: " + "; ".join(f.message for f in findings)
        )
    binding = manifest_binding(
        {
            "source": checker.proof_source_snapshot(
                root, manifest_path=root / proof["artifact"], proof=proof, excluded_paths=(pair,)
            ),
            "source_pair": checker.paired_source_snapshot(
                pair,
                repository=proof["paired_repository"],
                dependency_lock=Path(proof["paired_dependency_lock"]),
            ),
            "daemon_binary": {
                "sha256": prev["daemon_binary"]["sha256"] if daemon is None else daemon
            },
            "state_root_format": prev["state_root_format"],
            "environment": writer._host_environment(environment),
            "inputs": release_inputs(),
            "dependency_receipts": receipts,
        }
    )
    start = datetime.now(timezone.utc).isoformat()
    validate_release_prerequisite(binding, None, prev, started_at=start)
    if preflight_signer:
        p11_attestation.sign(
            proof["attestation_public_key"],
            PROOF_ID,
            b"P11 signing preflight",
            socket=signer_socket,
        )
    return {
        "proof": proof,
        "binding": binding,
        "environment": environment,
        "binary_path": prev["daemon_binary"]["path"],
        "started_at": start,
        "attempt_nonce": secrets.token_hex(32),
    }


def _require_phase_window(capture: Any, previous: datetime, observed: datetime) -> datetime:
    receipt = capture.receipt_payload_v1()
    try:
        start = _time(receipt.get("last_started_at_utc"))
        finish = _time(receipt.get("last_finished_at_utc"))
    except ValueError as error:
        raise ValueError("QBC completion lacks a valid UTC phase interval") from error
    if not previous <= start <= finish <= observed:
        raise ValueError("QBC completion falls outside the ordered Paired R5 release attempt")
    return finish


def prepare_terminal(
    root: Path,
    pair: Path,
    output: Path,
    candidate: dict,
    release: dict,
    *,
    evidence_fd: int,
    candidate_files: Mapping[str, RawFile],
    lane: str,
    signer_socket: str | None = None,
    check_candidate: Callable[[], None] | None = None,
) -> Path:
    """Make an admitted runner's original captures consumable by the normal atomic writer."""
    proof, admitted_binding = release["proof"], release["binding"]
    cases = r5_cases(proof)
    index = read_runner_capture(output, INDEX, evidence_fd, candidate_files)
    if index != _canonical(candidate) + b"\n":
        raise ValueError("original paired runner index differs from the completed execution")
    start = release["started_at"]
    admitted_at = _time(start)
    # The S owner records wall time at whole-second precision. The nonce binds the attempt.
    previous = admitted_at.replace(microsecond=0)
    observed = datetime.now(timezone.utc)
    completed, _, qbc_owner = _qbc_modules(pair, admitted_binding["source_pair"]["source"]["head"])
    source_digest = (
        qbc_owner._campaign_cargo_admission_owner_v1().campaign_source_snapshot_digest_v1(pair)
    )
    directory = Path(proof["artifact"]).parent / "raw" / ("paired-" + uuid.uuid4().hex)
    terminal_path = directory / "terminal.json"
    raw_parent = _open_repo_output_parent(root, directory.as_posix(), sync_ancestors=True)
    try:
        parent = _claim_output_directory(root, directory, raw_parent)
    finally:
        os.close(raw_parent)
    sealed: dict[str, RawFile] = {}
    try:

        def check_output() -> None:
            require_evidence_root(output, evidence_fd)

        def write(name: str, raw: bytes) -> None:
            relative = directory / name
            info = publish_paired_output(root, relative, parent, raw, check_output=check_output)
            sealed[name] = RawFile.from_owned_write(
                (root / relative).absolute(),
                f"sha256:{_sha(raw)}",
                len(raw),
                parent_fd=parent,
                info=info,
            )

        def require_staged_captures() -> None:
            for name, capture in sealed.items():
                try:
                    capture.verify()
                except (OSError, ValueError) as error:
                    raise ValueError(
                        f"staged QBC evidence changed during signing or publication: {name}"
                    ) from error

        for name in _capture_names(cases):
            write(name, read_runner_capture(output, name, evidence_fd, candidate_files))

        def read(name: str) -> bytes:
            return read_runner_capture(root / directory, name, parent, sealed)

        profile = _verify_index(index, admitted_binding, read, cases=cases)
        for case, row in zip(cases, candidate["cases"], strict=True):
            for phase in ("list", "run"):
                capture = row["executions"][phase]
                nonce = release_phase_nonce(release["attempt_nonce"], case[0], phase)
                if capture["nonce"] != nonce:
                    raise ValueError(
                        "QBC completion belongs to a different Paired R5 release attempt"
                    )
                custody = capture["qbc_custody"]
                original = completed.read_completed_run_receipt_at_path_v1(
                    Path(custody["receipt_path"])
                )
                prefix = f"{case[0]}-{phase}-"
                validate_locator(
                    parse_proof_json(read(prefix + "completion.json")),
                    original,
                    nonce=nonce,
                    request_sha=capture["request_env_sha256"],
                    command=phase_command(case, phase),
                    source_head=admitted_binding["source_pair"]["source"]["head"],
                    source_digest=source_digest,
                    lane=lane,
                )
                require_qbc_recipe_authority(qbc_owner, original, case[0], phase)
                previous = _require_phase_window(original, previous, observed)
                if (
                    original.run.execution_root != pair
                    or original.run.command_cwd != pair
                    or original.custody_payload_v1() != custody
                    or original.stdout != read(prefix + "stdout.log")
                    or original.stderr != read(prefix + "stderr.log")
                    or original.receipt_bytes != read(prefix + "receipt.json")
                ):
                    raise ValueError("archived QBC capture differs from the physical completed run")
        write(INDEX, index)
        verify_pair_boundary(
            root, pair, candidate, lane, archive=root / release["binary_path"], cases=cases
        )
        checker = _checker()

        def require_current_release() -> None:
            current = admit_release(root, pair, candidate["daemon_sha256"], preflight_signer=False)
            if current is None or _canonical(current["proof"]) != _canonical(proof):
                raise ValueError("paired release inputs changed before publication")
            current_binding = current["binding"]
            if (
                checker.release_source_identity(current_binding)
                != checker.release_source_identity(admitted_binding)
                or {
                    **current_binding,
                    "source": admitted_binding["source"],
                    "source_pair": admitted_binding["source_pair"],
                }
                != admitted_binding
            ):
                raise ValueError("paired release inputs changed before publication")
            verify_resolution_suppliers(root, pair, candidate["resolutions"])

        require_current_release()
        binding = {
            **admitted_binding,
            "environment": {**admitted_binding["environment"], **profile},
        }
        ended_at = datetime.now(timezone.utc)
        if ended_at < max(admitted_at, previous):
            raise ValueError("paired R5 terminal ends before its admitted QBC completion")
        end = ended_at.isoformat()
        terminal = {
            "status": "passed",
            "counts": {"selected": 2, "executed": 2, "passed": 2, "failed": 0, "ignored": 0},
            "environment": {**release["environment"], **profile},
            "daemon_binary": release["binary_path"],
            "state_root_format": binding["state_root_format"],
            "inputs": release_inputs(),
            "started_at": start,
            "ended_at": end,
            "execution_result": {"schema_version": 1, "runs": _runs(directory, cases)},
            "artifacts": [
                str(directory / name) for name in [INDEX, SIGNATURE, *_capture_names(cases)]
            ],
            "source_binding": {key: binding[key] for key in ("source", "source_pair")},
        }
        os.fsync(parent)
        check_output()
        if check_candidate is not None:
            check_candidate()
        require_staged_captures()
        signature = p11_attestation.sign(
            proof["attestation_public_key"],
            PROOF_ID,
            _statement(index, binding, start, end),
            socket=signer_socket,
        )
        writer = _writer()
        # The signer can delay publication. Recheck the release and staged bytes
        # while receipt selection is serialized.
        with writer.proof_write_lock(root) as proof_lock:

            def check_publication() -> None:
                proof_lock.check()
                check_output()
                if check_candidate is not None:
                    check_candidate()

            archive = root / release["binary_path"]
            binary_custody.verify(binding["daemon_sha256"], [archive], archive=archive)
            require_current_release()
            require_staged_captures()
            published_signature = publish_paired_output(
                root, directory / SIGNATURE, parent, signature, check_output=check_publication
            )
            try:
                signature_ref = RawFile.from_owned_write(
                    (root / directory / SIGNATURE).absolute(),
                    f"sha256:{_sha(signature)}",
                    len(signature),
                    parent_fd=parent,
                    info=published_signature,
                )

                def check_terminal() -> None:
                    require_current_release()
                    check_publication()
                    require_staged_captures()
                    signature_ref.verify()

                # A reader may treat this file as the completion marker.
                publish_paired_output(
                    root,
                    terminal_path,
                    parent,
                    _canonical(terminal) + b"\n",
                    check_output=check_terminal,
                )
            except BaseException:
                if _unlink_output_if_same(parent, SIGNATURE, published_signature):
                    os.fsync(parent)
                raise
    finally:
        os.close(parent)
    return root / terminal_path


def _release_index_artifact(manifest: dict) -> dict:
    indexes = [item for item in manifest["artifacts"] if Path(item["source_path"]).name == INDEX]
    if len(indexes) != 1:
        raise ValueError("formal P11 requires the paired runner's QBC capture index")
    return indexes[0]


def _verify_live_suppliers(root: Path, checkout: Path, pair: dict, resolutions: dict) -> None:
    if has_resolution_suppliers(checkout, resolutions):
        _frozen(checkout, pair["source"]["head"])
        verify_resolution_suppliers(root, checkout, resolutions)


def recheck_live_release_suppliers(root: Path, checkout: Path, manifest: dict) -> None:
    """Recheck suppliers from the digest-bound index of an already validated release."""
    raw = _bound_artifact_bytes(root, _release_index_artifact(manifest))
    record = parse_proof_json(raw)
    _verify_live_suppliers(
        root.resolve(strict=True),
        checkout.resolve(strict=True),
        manifest["source_pair"],
        record["resolutions"],
    )


def verify_release(
    root: Path,
    proof: dict,
    manifest: dict,
    *,
    cases: tuple[R5Case, ...],
    paired_checkout: Path | None = None,
) -> None:
    artifacts = {item["source_path"]: item for item in manifest["artifacts"]}
    directory = Path(_release_index_artifact(manifest)["source_path"]).parent
    expected = {str(directory / name) for name in [INDEX, SIGNATURE, *_capture_names(cases)]}
    if set(artifacts) != expected or len(artifacts) != len(manifest["artifacts"]):
        raise ValueError("formal P11 requires the original QBC captures and producer attestation")

    def read(name: str) -> bytes:
        return _bound_artifact_bytes(root, artifacts[str(directory / name)])

    index = read(INDEX)
    binding = manifest_binding(manifest)
    p11_attestation.verify(
        proof["attestation_public_key"],
        PROOF_ID,
        _statement(index, binding, manifest["started_at"], manifest["ended_at"]),
        read(SIGNATURE),
    )
    if manifest["execution_result"]["runs"] != _runs(directory, cases):
        raise ValueError("paired manifest does not select the original QBC list/run outputs")
    live_pair = (
        None
        if paired_checkout is None
        else (
            root.resolve(strict=True),
            paired_checkout.resolve(strict=True),
        )
    )
    profile = _verify_index(index, binding, read, cases=cases, live_pair=live_pair)
    if any(binding["environment"].get(k) != value for k, value in profile.items()):
        raise ValueError(
            "paired release environment differs from the QBC toolchain or selected features"
        )


def _verify_index(
    index: bytes,
    binding: dict,
    read: Callable[[str], bytes],
    *,
    cases: tuple[R5Case, ...],
    live_pair: tuple[Path, Path] | None = None,
) -> dict:
    record = parse_proof_json(index)
    pair = binding["source_pair"]
    if (
        not isinstance(record, dict)
        or record.get("schema_version") != SCHEMA
        or record.get("qualification") != "runner-candidate-only"
        or record.get("source_heads")
        != {"quanta": binding["source"]["head"], "semantica": pair["source"]["head"]}
        or record.get("daemon_sha256") != binding["daemon_sha256"]
    ):
        raise ValueError("paired QBC capture differs from release sources, daemon or selected runs")
    lock = pair["dependency_lock"]
    if binding["inputs"] != release_inputs():
        raise ValueError("paired release inputs differ from the signed recipe")
    resolutions = record["resolutions"]
    validate_resolution_records(resolutions, cases=cases)
    for key in ("runtime", "kernel"):
        if resolutions[key]["dependency_lock"] != {
            "path": lock["path"],
            "sha256": "sha256:" + lock["sha256"],
        }:
            raise ValueError("paired QBC resolver lock differs from the release pair")
    profile = verify_runner_capture(record, read, cases=cases)
    if live_pair is not None:
        root, checkout = live_pair
        _verify_live_suppliers(root, checkout, pair, resolutions)
    return profile
