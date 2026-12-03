#!/usr/bin/env python3
"""Run and validate named benchmark evidence profiles through one CLI.

This is the single current benchmark orchestrator. Producers remain the
registered owners (Justfile recipes, cargo bench targets and allowlisted Python
modules); the CLI owns source freeze, host preflight, profile execution,
artifact validation, immutable `BenchmarkEvidenceV1` promotion, verdict
comparison and fresh-process replay. It never accepts arbitrary shell commands,
because that would make a benchmark label independent from its actual
authority path.

The typed evidence contract is defined by the Rust crate
`benchmarks/bench-protocol`; `tools/benchmark/evidence.py` writes the same
canonical bytes. Registration lives in `tools/benchmark/registry.toml`.
"""

from __future__ import annotations

import argparse
import contextlib
import io
import json
import os
import platform
import socket
import stat
import subprocess
import sys
import tempfile
import time
from datetime import datetime, timezone
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

from compare_dsl_bench import (  # noqa: E402
    FULL_HEAD_RE,
    MIN_SAMPLES_FOR_AUTHORITY,
    ArtifactRefused,
    atomically_write_baseline,
    fsync_directory,
    load_artifact,
    require_clean_host_load,
    require_clean_preflight,
    require_complete_baseline_candidate,
    require_no_pending_admission,
)
from evidence import (  # noqa: E402
    EvidenceError,
    RawFile,
    RunStore,
    _read_control_file,
    digest_bytes,
    digest_of,
    file_digest,
    parse_json,
)
from manifest import DEFAULT_MANIFEST_PATH, ManifestError, load_manifest  # noqa: E402
from producer_execution import ProducerExecutionError, execute, shell_exit_status  # noqa: E402
from profile_capture import (  # noqa: E402
    capture_entrypoint,
    capture_error,
    capture_phase,
    current_capture,
)
from registry import load_registry, registry_digest  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]


def require_clean_worktree(repo_root: Path) -> None:
    """Refuse a capture before it can attribute dirty-source timings to HEAD."""
    completed = subprocess.run(
        ["git", "-C", str(repo_root), "status", "--porcelain", "--untracked-files=normal"],
        check=False,
        capture_output=True,
        text=True,
    )
    if completed.returncode != 0:
        raise RuntimeError(f"git status failed: {completed.stderr.strip()}")
    if completed.stdout:
        raise RuntimeError(
            "worktree is dirty: benchmark producers require a clean checkout before capture"
        )


def resolve_checkout_head(repo_root: Path) -> str:
    completed = subprocess.run(
        ["git", "-C", str(repo_root), "rev-parse", "HEAD"],
        check=False,
        capture_output=True,
        text=True,
    )
    if completed.returncode != 0:
        raise RuntimeError(f"git rev-parse HEAD failed: {completed.stderr.strip()}")
    head = completed.stdout.strip()
    if not FULL_HEAD_RE.fullmatch(head):
        raise RuntimeError(f"invalid checkout HEAD {head!r}")
    return head


def require_frozen_source(repo_root: Path, initial_head: str) -> None:
    require_clean_worktree(repo_root)
    current_head = resolve_checkout_head(repo_root)
    if current_head != initial_head:
        raise RuntimeError(
            f"checkout HEAD changed during benchmark run: {initial_head} -> {current_head}"
        )


def load_profiles(path: Path = DEFAULT_MANIFEST_PATH) -> dict[str, dict[str, object]]:
    """Full registry profile view: every registered profile is selectable.

    `recipes` names only the Justfile producers of the profile (cargo/Python/
    recorded producers are exposed by `plan`, not silently treated as native
    captures), so a profile with no Just recipe is still listed and resolvable.
    """
    registry = load_registry(path, repo_root=ROOT)
    families = registry["families"]
    producers = registry["producers"]
    profiles: dict[str, dict[str, object]] = {}
    for name, profile in registry["profiles"].items():
        recipes = [
            producers[families[family]["producer"]]["recipe"]
            for family in profile["families"]
            if families[family]["producer"] != "none"
            and producers[families[family]["producer"]]["kind"] == "just-recipe"
        ]
        profiles[name] = {
            "families": list(profile["families"]),
            "recipes": recipes,
            "description": profile["description"],
        }
    return profiles


def parse_args(
    argv: list[str] | None,
    profiles: dict[str, dict[str, object]],
    *,
    repo_root: Path,
) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--repo-root", type=Path, default=repo_root, help="checkout to operate on")
    subparsers = parser.add_subparsers(dest="command", required=True)
    code_search = subparsers.add_parser(
        "code-search", help="live five-product workflow over one frozen corpus view"
    )
    workflow_modes = code_search.add_subparsers(dest="code_search_action", required=True)
    for action in (
        "run",
        "verify",
        "external",
        "external-verify",
        "matrix-verify",
        "repository-replay",
    ):
        mode = workflow_modes.add_parser(action)
        mode.add_argument(
            "--bundle"
            if action == "repository-replay"
            else "--spec"
            if action in {"run", "external", "matrix-verify"}
            else "--capture",
            type=Path,
            required=True,
        )
    c4_spec = workflow_modes.add_parser(
        "matrix-build-c4", help="write a source-derived C4 diagnostic matrix spec"
    )
    for name in ("release", "capsules", "checkouts", "admission-root", "capture-roots", "output"):
        c4_spec.add_argument(f"--{name}", type=Path, required=True)
    corpus = subparsers.add_parser(
        "corpus", help="create or validate an immutable external corpus release"
    )
    corpus_commands = corpus.add_subparsers(dest="corpus_action", required=True)
    for action in ("create", "validate"):
        command = corpus_commands.add_parser(action)
        command.add_argument("--release", type=Path, required=True)
        if action == "create":
            command.add_argument("--spec", type=Path, required=True)
            command.add_argument("--checkouts", type=Path, required=True)
    subparsers.add_parser("list", help="show registered benchmark profiles and the registry digest")
    subparsers.add_parser(
        "plan", help="emit the resolved, digest-bound plan for a profile"
    ).add_argument("profile", choices=sorted(profiles))
    replay = subparsers.add_parser(
        "replay", help="fresh-process re-validation of one immutable evidence run"
    )
    replay.add_argument(
        "reference",
        nargs="?",
        help="run id under <evidence-root>/runs/, or a path to a run directory",
    )
    replay.add_argument("--family", help="select the newest valid run of this registered family")
    replay.add_argument(
        "--require-signed-install",
        action="store_true",
        help="require a published Native run with a verified installed approval",
    )
    replay.add_argument(
        "--evidence-root",
        type=Path,
        help="external benchmark root; defaults to $QUANTA_BENCH_EVIDENCE_ROOT",
    )
    capture_ab = subparsers.add_parser(
        "capture-frozen-openai-ab",
        help="run a reviewed external-daemon OpenAI A/B executable as a diagnostic",
    )
    for name in ("runner", "source-checkout", "out"):
        capture_ab.add_argument(f"--{name}", type=Path, required=True)
    capture_ab.add_argument("--runner-sha256", required=True)
    capture_ab.add_argument("--source-head", required=True)
    capture_ab.add_argument("--timeout", type=int, default=3600)
    validate_ab = subparsers.add_parser(
        "validate-frozen-openai-ab",
        help="validate preserved OpenAI A/B sidecars without launching a runner",
    )
    validate_ab.add_argument("--capture", type=Path, required=True)
    validate_ab.add_argument("--source-checkout", type=Path, required=True)
    validate_ab.add_argument("--source-head", required=True)
    for command, help_text in (
        ("run", "run producer recipes serially, then require their evidence"),
        ("validate", "require existing current-source evidence without running producers"),
        ("compare", "compare profile families that have a committed baseline"),
        ("summarize", "print a diagnostic inventory of declared profile evidence"),
    ):
        child = subparsers.add_parser(command, help=help_text)
        child.add_argument("profile", choices=sorted(profiles))
        if command in {"run", "validate", "summarize"}:
            child.add_argument(
                "--require-signed-install",
                action="store_true",
                help="require an installed approval for native-file-capture",
            )
            child.add_argument(
                "--evidence-root",
                type=Path,
                help=(
                    "external benchmark root; when set, promote (run) or require (validate) "
                    "immutable BenchmarkEvidenceV1 runs for every artifact family"
                ),
            )
        if command == "run":
            child.add_argument("--lexical-spec", type=Path)
            child.add_argument("--pair-spec", type=Path)
            child.add_argument("--native-plan", type=Path)
            child.add_argument(
                "--dsl-native-plan",
                type=Path,
                help="frozen Native DSL runner, daemon and Published History fixture pins",
            )
            child.add_argument("--agent-recording", type=Path)
            child.add_argument("--scan-recording", type=Path)
            child.add_argument(
                "--recorded-authenticity",
                default=None,
                choices=["recorded_unauthenticated", "authenticated"],
            )
        if command == "run":
            child.add_argument("--criterion-samples", type=int)
            child.add_argument("--criterion-warmup", type=float)
            child.add_argument("--criterion-measurement", type=float)
            child.add_argument("--criterion-resamples", type=int)
            child.add_argument("--producer-timeout", type=int)
            child.add_argument(
                "--cold-samples",
                type=int,
                help="DSL authority cold samples; accepted only for dsl-authority (minimum 20)",
            )
            child.add_argument(
                "--admit-baseline",
                action="store_true",
                help="capture and admit both DSL baselines in this same guarded run",
            )
    preflight = subparsers.add_parser(
        "preflight", help="capture a host-contention receipt before a local timing run"
    )
    preflight.add_argument("profile", choices=sorted(profiles))
    preflight.add_argument(
        "--receipt",
        type=Path,
        required=True,
        help="where to atomically write the preflight receipt",
    )
    return parser.parse_args(argv)


def validate(repo_root: Path, artifact_profile: str) -> int:
    validator_path = repo_root / "tools" / "ci" / "lint" / "check-bench-artifacts.py"
    return subprocess.run(
        [
            sys.executable,
            str(validator_path),
            "--repo-root",
            str(repo_root),
            "--profile",
            artifact_profile,
            "--require",
            "--require-clean-worktree",
            "--skip-baselines",
        ],
        cwd=repo_root,
        check=False,
    ).returncode


def require_declared_baselines(
    repo_root: Path, profile: dict[str, object], manifest: dict[str, object]
) -> None:
    """Refuse an expensive comparison run that cannot finish without its baselines."""
    families = manifest["families"]
    names = profile["families"]
    assert isinstance(families, dict) and isinstance(names, list)
    for name in names:
        family = families.get(name)
        if family is None:
            # A registered family with no BenchArtifactV1 artifact cannot have
            # a declared artifact baseline; it is not silently treated as one.
            continue
        assert isinstance(family, dict)
        baseline = family["baseline"]
        if baseline is None:
            continue
        assert isinstance(baseline, dict)
        path = repo_root / baseline["path"]
        try:
            require_no_pending_admission(path)
        except ArtifactRefused as exc:
            raise RuntimeError(str(exc)) from exc
        if not path.is_file():
            raise RuntimeError(
                f"missing declared baseline for {name}: {path}; capture and admit a baseline before running this comparison profile"
            )
        try:
            artifact = load_artifact(path, role="baseline")
        except ArtifactRefused as exc:
            raise RuntimeError(f"declared baseline for {name} is invalid: {exc}") from exc
        expected_mode = name.removeprefix("dsl-")
        if artifact.mode != expected_mode:
            raise RuntimeError(
                f"declared baseline for {name} has mode {artifact.mode!r}, expected {expected_mode!r}"
            )
        floor = MIN_SAMPLES_FOR_AUTHORITY[artifact.mode]
        if any(
            row.early_stop_reason is not None or row.samples < floor
            for row in artifact.rows.values()
        ):
            raise RuntimeError(
                f"declared baseline for {name} has unmeasured rows or fewer than {floor} samples"
            )


def _file_identity(value: os.stat_result) -> tuple[int, int, int, int, int, int]:
    return (
        value.st_dev,
        value.st_ino,
        value.st_mode,
        value.st_size,
        value.st_mtime_ns,
        value.st_ctime_ns,
    )


def admit_dsl_baselines(
    repo_root: Path,
    profile: dict[str, object],
    manifest: dict[str, object],
    receipt: Path,
    initial_head: str,
    capture_started_ns: int,
    preflight_digest: str,
    capture_artifacts: dict[str, str],
) -> None:
    """Admit only artifacts freshly produced by this guarded DSL run."""
    families = manifest["families"]
    names = profile["families"]
    assert isinstance(families, dict) and isinstance(names, list)
    if names != ["dsl-warm", "dsl-cold"]:
        raise RuntimeError("DSL baseline admission requires the exact warm/cold family pair")
    try:
        current_receipt_digest = file_digest(receipt)[0].removeprefix("sha256:")
    except (OSError, ValueError) as exc:
        raise RuntimeError(f"DSL preflight receipt disappeared: {exc}") from exc
    if current_receipt_digest != preflight_digest:
        raise RuntimeError("DSL preflight receipt changed during capture")
    prepared: list[tuple[Path, str]] = []
    artifact_snapshots: list[tuple[Path, tuple[int, int, int, int, int, int]]] = []
    for name in names:
        family = families[name]
        assert isinstance(family, dict)
        relative_artifact = family["artifact_glob"]
        baseline = family["baseline"]
        if (
            not isinstance(relative_artifact, str)
            or any(char in relative_artifact for char in "*?[]")
            or not isinstance(baseline, dict)
            or baseline.get("comparator") != "dsl-latency"
        ):
            raise RuntimeError(f"DSL baseline family {name!r} has no exact artifact/baseline pair")
        artifact_path = repo_root / relative_artifact
        try:
            artifact_stat = artifact_path.lstat()
            if not stat.S_ISREG(artifact_stat.st_mode):
                raise RuntimeError(f"DSL artifact is not a regular file: {artifact_path}")
            if min(artifact_stat.st_mtime_ns, artifact_stat.st_ctime_ns) < capture_started_ns:
                raise RuntimeError(f"DSL artifact was not written by this run: {artifact_path}")
            raw = _read_control_file(artifact_path)
            if digest_bytes(raw) != capture_artifacts.get(relative_artifact):
                raise RuntimeError(
                    f"DSL artifact differs from this run's staged output: {artifact_path}"
                )
            content = raw.decode("utf-8")
            current_stat = artifact_path.lstat()
            if _file_identity(current_stat) != _file_identity(artifact_stat):
                raise RuntimeError(f"DSL artifact changed after reading: {artifact_path}")
        except (OSError, ValueError) as exc:
            raise RuntimeError(f"fresh DSL artifact unreadable: {artifact_path}: {exc}") from exc
        try:
            artifact = load_artifact(artifact_path, role="baseline candidate", content=content)
            require_complete_baseline_candidate(artifact)
            require_clean_preflight(receipt, artifact)
        except ArtifactRefused as exc:
            raise RuntimeError(f"DSL baseline candidate {name!r} refused: {exc}") from exc
        if artifact.git_head != initial_head or artifact.mode != name.removeprefix("dsl-"):
            raise RuntimeError(f"DSL baseline candidate {name!r} is not from frozen source/mode")
        floor = MIN_SAMPLES_FOR_AUTHORITY[artifact.mode]
        if any(row.samples < floor for row in artifact.rows.values()):
            raise RuntimeError(f"DSL baseline candidate {name!r} has fewer than {floor} samples")
        destination = repo_root / baseline["path"]
        prepared.append((destination, content))
        artifact_snapshots.append((artifact_path, _file_identity(artifact_stat)))
    for artifact_path, identity in artifact_snapshots:
        try:
            current_identity = _file_identity(artifact_path.lstat())
        except OSError as exc:
            raise RuntimeError(
                f"DSL artifact disappeared during admission: {artifact_path}: {exc}"
            ) from exc
        if current_identity != identity:
            raise RuntimeError(f"DSL artifact changed during admission: {artifact_path}")
    try:
        final_receipt_digest = file_digest(receipt)[0].removeprefix("sha256:")
    except (OSError, ValueError) as exc:
        raise RuntimeError(f"DSL preflight receipt disappeared: {exc}") from exc
    if final_receipt_digest != preflight_digest:
        raise RuntimeError("DSL preflight receipt changed during admission")
    require_frozen_source(repo_root, initial_head)
    publish_dsl_baseline_pair(prepared)


def publish_dsl_baseline_pair(prepared: list[tuple[Path, str]]) -> None:
    """Reject a crash-interrupted pair and restore ordinary write failures."""
    if len(prepared) != 2 or prepared[0][0] == prepared[1][0]:
        raise RuntimeError("DSL baseline publication requires two distinct destinations")
    parent = prepared[0][0].parent
    if prepared[1][0].parent != parent:
        raise RuntimeError("DSL baseline pair must share one directory")
    marker = parent / ".dsl-admission-pending"
    try:
        require_no_pending_admission(prepared[0][0])
    except ArtifactRefused as exc:
        raise RuntimeError(str(exc)) from exc

    try:
        parent.mkdir(parents=True, exist_ok=True)
        fsync_directory(parent.parent)
        descriptor = os.open(marker, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
        with os.fdopen(descriptor, "wb") as handle:
            handle.write(b"dsl-baseline-admission-v1\n")
            handle.flush()
            os.fsync(handle.fileno())
        fsync_directory(parent)
    except OSError as exc:
        raise RuntimeError(f"cannot start DSL baseline pair publication: {exc}") from exc

    prior: dict[Path, str | None] = {}
    written: list[Path] = []
    try:
        # The marker serializes both snapshotting and replacing the pair.
        for destination, _ in prepared:
            try:
                destination_stat = destination.lstat()
            except FileNotFoundError:
                prior[destination] = None
                continue
            if not stat.S_ISREG(destination_stat.st_mode):
                raise ValueError(f"DSL baseline is not a regular file: {destination}")
            prior[destination] = _read_control_file(destination).decode("utf-8")
        for destination, content in prepared:
            atomically_write_baseline(destination, content)
            written.append(destination)
        fsync_directory(parent)
    except (OSError, ValueError) as exc:
        rollback_errors: list[str] = []
        for destination in reversed(written):
            try:
                old_content = prior[destination]
                if old_content is None:
                    destination.unlink()
                else:
                    atomically_write_baseline(destination, old_content)
            except OSError as rollback_error:
                rollback_errors.append(f"{destination}: {rollback_error}")
        if rollback_errors:
            raise RuntimeError(
                f"DSL baseline write failed: {exc}; rollback failed: {'; '.join(rollback_errors)}; "
                f"admission marker retained at {marker}"
            ) from exc
        try:
            fsync_directory(parent)
            marker.unlink()
            fsync_directory(parent)
        except OSError as cleanup_error:
            raise RuntimeError(
                f"DSL baseline write failed: {exc}; pair restored but marker cleanup failed: "
                f"{cleanup_error}"
            ) from exc
        raise RuntimeError(f"DSL baseline write failed and pair restored: {exc}") from exc
    try:
        marker.unlink()
        fsync_directory(parent)
    except OSError as exc:
        raise RuntimeError(f"DSL baseline pair written but marker cleanup failed: {exc}") from exc
    for destination in written:
        print(f"baseline candidate written: {destination}")


def require_clean_preflight_receipt(receipt: Path, profile: str) -> None:
    """A diagnostic contention override cannot qualify a benchmark run."""
    try:
        payload = _strict_json_bytes(_read_control_file(receipt))
    except (OSError, ValueError) as exc:
        raise RuntimeError(f"cannot read timing preflight receipt {receipt}: {exc}") from exc
    if not isinstance(payload, dict) or (
        payload.get("schema_version") != 1
        or payload.get("kind") != "quanta-index-timing-preflight"
        or payload.get("run_id") != f"benchctl:{profile}"
    ):
        raise RuntimeError(f"timing preflight receipt is not bound to profile {profile!r}")
    if payload.get("status") != "clean" or payload.get("foreign_rust_processes") != []:
        raise RuntimeError(
            f"timing preflight status {payload.get('status')!r} is not clean; diagnostic overrides cannot qualify"
        )
    try:
        require_clean_host_load(payload)
    except ArtifactRefused as exc:
        raise RuntimeError(str(exc)) from exc


def preflight(
    repo_root: Path,
    profile: str,
    receipt: Path,
    manifest: dict[str, object],
) -> int:
    """Capture a fail-closed local contention receipt for one profile run."""
    checker = repo_root / "tools" / "ci" / "timing" / "check_host_contention.py"
    profiles = manifest["profiles"]
    families = manifest["families"]
    assert isinstance(profiles, dict) and isinstance(families, dict)
    selected = profiles[profile]
    assert isinstance(selected, dict)
    family_names = selected["families"]
    assert isinstance(family_names, list)
    canonical_linux = any(
        isinstance(families[name], dict) and families[name]["host_policy"] == "canonical-linux"
        for name in family_names
    )
    command = [
        sys.executable,
        str(checker),
        "--receipt",
        str(receipt),
        "--run-id",
        f"benchctl:{profile}",
    ]
    if canonical_linux:
        command.extend(("--expected-os", "linux"))
    return subprocess.run(
        command,
        cwd=repo_root,
        check=False,
    ).returncode


def dsl_comparison_identity(path: Path) -> tuple[int, int, int, int, int, int]:
    try:
        require_no_pending_admission(path)
        return _file_identity(path.stat())
    except (ArtifactRefused, OSError) as exc:
        raise RuntimeError(f"cannot verify DSL comparison input {path}: {exc}") from exc


def compare(repo_root: Path, profile: dict[str, object], manifest: dict[str, object]) -> int:
    """Run each explicitly declared comparator; profiles with no baseline are diagnostic-only."""
    raw_families = manifest["families"]
    assert isinstance(raw_families, dict)
    family_names = profile["families"]
    assert isinstance(family_names, list)
    comparator = repo_root / "tools" / "benchmark" / "compare_dsl_bench.py"
    comparisons: list[tuple[Path, Path]] = []
    for name in family_names:
        assert isinstance(name, str)
        family = raw_families.get(name)
        if family is None:
            continue
        assert isinstance(family, dict)
        baseline = family["baseline"]
        if baseline is None:
            continue
        assert isinstance(baseline, dict)
        if baseline["comparator"] != "dsl-latency":
            raise RuntimeError(f"unregistered comparator for {name!r}")
        comparisons.append((repo_root / baseline["path"], repo_root / family["artifact_glob"]))

    # A publisher can replace both files and remove its marker between comparators.
    inputs = {path: dsl_comparison_identity(path) for pair in comparisons for path in pair}
    for baseline_path, current_path in comparisons:
        completed = subprocess.run(
            [
                sys.executable,
                str(comparator),
                str(baseline_path),
                str(current_path),
            ],
            cwd=repo_root,
            check=False,
        )
        if completed.returncode:
            return completed.returncode
        for path, expected in inputs.items():
            if dsl_comparison_identity(path) != expected:
                raise RuntimeError(f"DSL comparison inputs changed during comparison: {path}")
    return 0


def summarize(repo_root: Path, profile: dict[str, object], manifest: dict[str, object]) -> int:
    """Emit a read-only inventory without upgrading absent/stale evidence to a pass."""
    raw_families = manifest["families"]
    family_names = profile["families"]
    assert isinstance(raw_families, dict) and isinstance(family_names, list)
    families: list[dict[str, object]] = []
    for name in family_names:
        assert isinstance(name, str)
        family = raw_families.get(name)
        if family is None:
            families.append(
                {
                    "family": name,
                    "host_policy": None,
                    "artifacts": [],
                    "status": "registered_without_bench_artifact",
                }
            )
            continue
        assert isinstance(family, dict)
        pattern = family["artifact_glob"]
        assert isinstance(pattern, str)
        paths = sorted(repo_root.glob(pattern))
        artifacts: list[dict[str, object]] = []
        for path in paths:
            try:
                payload = json.loads(_read_control_file(path))
            except (OSError, ValueError) as exc:
                artifacts.append({"path": str(path.relative_to(repo_root)), "error": str(exc)})
                continue
            if not isinstance(payload, dict):
                artifacts.append(
                    {"path": str(path.relative_to(repo_root)), "error": "not an object"}
                )
                continue
            provenance = payload.get("provenance")
            detail = payload.get("detail")
            artifacts.append(
                {
                    "path": str(path.relative_to(repo_root)),
                    "schema_version": payload.get("schema_version"),
                    "git_head": provenance.get("git_head")
                    if isinstance(provenance, dict)
                    else None,
                    "host_os": payload.get("host", {}).get("os")
                    if isinstance(payload.get("host"), dict)
                    else None,
                    "passed": detail.get("passed") if isinstance(detail, dict) else None,
                }
            )
        families.append(
            {
                "family": name,
                "host_policy": family["host_policy"],
                "artifacts": artifacts,
                "status": "absent" if not artifacts else "present_unvalidated",
            }
        )
    print(json.dumps({"profile": profile, "families": families}, sort_keys=True, indent=2))
    return 0


def resolve_evidence_root(explicit: Path | None) -> Path | None:
    """External benchmark root; never inside the checkout."""
    if explicit is None:
        value = os.environ.get("QUANTA_BENCH_EVIDENCE_ROOT")
        if not value:
            return None
        explicit = Path(value)
    try:
        try:
            return explicit.resolve(strict=True)
        except FileNotFoundError:
            return explicit.resolve()
    except (OSError, RuntimeError) as exc:
        raise EvidenceError(f"cannot resolve benchmark evidence root {explicit}: {exc}") from exc


def producer_command(repo_root: Path, registry_entry: dict[str, object], family: str) -> list[str]:
    """Resolve one allowlisted producer invocation; no shell fragments."""
    if family == "native-file-sdk-capture":
        raise RuntimeError("Native file capture requires the benchctl owned capture path")
    kind = registry_entry.get("kind")
    if kind == "just-recipe":
        return ["just", str(registry_entry["recipe"])]
    if kind == "cargo-bench":
        from criterion_capture import cargo_bench_command

        return cargo_bench_command(repo_root, registry_entry)
    if kind == "python-module":
        argv = registry_entry.get("argv") or []
        assert isinstance(argv, list)
        return [sys.executable, str(repo_root / str(registry_entry["module"])), *map(str, argv)]
    raise RuntimeError(f"family {family!r} has no runnable producer kind {kind!r}")


def _read_dsl_native_plan(path: Path, head: str) -> tuple[RawFile, dict[str, RawFile]]:
    plan = RawFile.capture(path)
    payload = parse_json(_read_control_file(plan.path).decode("utf-8"))
    inputs = ("warm_runner", "cold_runner", "daemon", "history_fixture")
    if (
        not isinstance(payload, dict)
        or set(payload) != {"schema", "git_head", *inputs}
        or payload["schema"] != "native-dsl-authority-plan/v1"
        or payload["git_head"] != head
    ):
        raise EvidenceError("Native DSL plan differs from the frozen checkout or schema")
    pins: dict[str, RawFile] = {}
    for name in inputs:
        entry = payload[name]
        if (
            not isinstance(entry, dict)
            or set(entry) != {"path", "sha256"}
            or not isinstance(entry["path"], str)
            or not Path(entry["path"]).is_absolute()
        ):
            raise EvidenceError(f"Native DSL plan requires an absolute pinned {name} file")
        pinned = RawFile.capture(Path(entry["path"]))
        if pinned.sha256 != entry["sha256"]:
            raise EvidenceError(f"Native DSL plan {name} digest differs")
        pins[name] = pinned
    if pins["warm_runner"].sha256 == pins["cold_runner"].sha256:
        raise EvidenceError("Native DSL warm and cold runners must be distinct")
    if RawFile.capture(plan.path) != plan:
        raise EvidenceError("Native DSL plan changed during admission")
    return plan, pins


def _dsl_native_command(
    producer: list[str],
    repo_root: Path,
    head: str,
    mode: str,
    pins: dict[str, RawFile],
    out: Path,
    samples: int | None,
) -> list[str]:
    runner = pins[f"{mode}_runner"]
    daemon = pins["daemon"]
    history = pins["history_fixture"]
    command = [
        *producer,
        "--bin-cwd",
        str(repo_root),
        "--bin-head",
        head,
        "--native-runner",
        str(runner.path),
        "--bin-sha256",
        runner.sha256,
        "--native-daemon",
        str(daemon.path),
        "--native-daemon-sha256",
        daemon.sha256,
        "--native-history-fixture",
        str(history.path),
        "--native-history-sha256",
        history.sha256,
        "--out",
        str(out),
    ]
    if mode == "cold" and samples is not None:
        command += ["--samples", str(samples)]
    return command


def _publish_dsl_native_outputs(
    repo_root: Path,
    head: str,
    manifest: dict[str, object],
    staged: Path,
    plan: RawFile,
    pins: dict[str, RawFile],
    preflight: Path,
    preflight_digest: str,
) -> dict[str, str]:
    checker = _load_lint_module(repo_root)
    prepared = []
    artifact_digests = {}
    for mode in ("warm", "cold"):
        source = staged / f"{mode}-matrix.json"
        dimension = f"dsl-{mode}"
        raw = _read_control_file(source)
        payload = checker.parse_artifact_bytes(raw)
        refusals = checker.check_artifact(
            payload,
            dimension=dimension,
            head=head,
            require=True,
            manifest=manifest,
            artifact_path=source,
        )
        if refusals:
            raise EvidenceError(f"Native DSL {mode} artifact refused: {'; '.join(refusals)}")
        content = raw.decode("utf-8")
        artifact = load_artifact(source, role="Native DSL producer", content=content)
        require_complete_baseline_candidate(artifact)
        require_clean_preflight(preflight, artifact)
        detail = payload["detail"]
        if (
            not artifact.native_matrix
            or artifact.qualification != "authority"
            or artifact.git_head != head
            or artifact.mode != mode
            or any(row.samples < MIN_SAMPLES_FOR_AUTHORITY[mode] for row in artifact.rows.values())
            or detail.get("runner_sha256") != pins[f"{mode}_runner"].sha256
            or detail.get("daemon_sha256") != pins["daemon"].sha256
            or detail.get("history_fixture_sha256") != pins["history_fixture"].sha256
        ):
            raise EvidenceError(
                f"Native DSL {mode} output differs from its approved capture inputs"
            )
        relative_path = manifest["families"][dimension]["artifact_glob"]
        prepared.append((repo_root / relative_path, content))
        artifact_digests[relative_path] = digest_bytes(raw)
    for supplied in (plan, *pins.values()):
        if RawFile.capture(supplied.path) != supplied:
            raise EvidenceError("Native DSL capture input changed before publication")
    if file_digest(preflight)[0] != f"sha256:{preflight_digest}":
        raise EvidenceError("Native DSL timing preflight changed during capture")
    require_frozen_source(repo_root, head)
    publish_dsl_baseline_pair(prepared)
    return artifact_digests


def plan_command(repo_root: Path, profile_name: str) -> int:
    """Emit the resolved, digest-bound plan for a profile; never mutates."""
    registry = load_registry(repo_root / "tools" / "benchmark" / "registry.toml")
    profiles = registry["profiles"]
    families = registry["families"]
    producers = registry["producers"]
    selected = profiles[profile_name]["families"]
    steps: list[dict[str, object]] = []
    for family in selected:
        entry = families[family]
        producer_id = entry["producer"]
        if producer_id == "none":
            steps.append(
                {
                    "family": family,
                    "kind": "recorded-input",
                    "runnable": False,
                    "reason": "recorded-only family: the CLI cannot manufacture a capture",
                }
            )
            continue
        producer = producers[producer_id]
        if profile_name == "dsl-authority":
            steps.append(
                {
                    "family": family,
                    "kind": producer["kind"],
                    "runnable": False,
                    "required_options": ["--dsl-native-plan"],
                    "outputs": list(producer.get("outputs") or []),
                    "host_policy": entry["host_policy"],
                    "baseline": entry["baseline"],
                    "closure": entry["closure"],
                }
            )
            continue
        if family == "native-file-sdk-capture":
            steps.append(
                {
                    "family": family,
                    "kind": producer["kind"],
                    "runnable": False,
                    "reason": "owned capture requires benchctl run and frozen external inputs",
                    "required_options": ["--native-plan", "--evidence-root"],
                }
            )
            continue
        steps.append(
            {
                "family": family,
                "kind": producer["kind"],
                "runnable": True,
                "command": producer_command(repo_root, producer, family),
                "outputs": list(producer.get("outputs") or []),
                "validator": entry["validator"],
                "scorer": entry["scorer"],
                "payload": entry["payload"],
                "host_policy": entry["host_policy"],
                "gate_tier": entry["gate_tier"],
                "sample_floor": entry["sample_floor"],
                "baseline": entry["baseline"],
                "closure": registry["closures"][entry["closure"]]["profile"],
            }
        )
    plan = {
        "registry_schema_version": registry["schema_version"],
        "registry_digest": registry_digest(registry),
        "profile": profile_name,
        "description": profiles[profile_name]["description"],
        "families": list(selected),
        "steps": steps,
        "mutates": False,
    }
    print(json.dumps(plan, sort_keys=True, indent=2))
    return 0


def latest_run_for_family(store: object, family: str) -> str | None:
    """Newest promoted run for one family, by evidence creation time."""
    runs = store.runs_dir
    if not runs.is_dir():
        return None
    candidates: list[tuple[str, str]] = []
    for entry in sorted(runs.iterdir()):
        if not entry.is_dir() or entry.is_symlink():
            raise EvidenceError(f"invalid run entry: {entry}")
        try:
            evidence = store.load(entry.name)
        except EvidenceError as exc:
            raise EvidenceError(f"invalid run {entry.name!r}: {exc}") from exc
        if evidence["family"] == family:
            candidates.append((str(evidence["created_utc"]), entry.name))
    if not candidates:
        return None
    candidates.sort()
    return candidates[-1][1]


def replay_command(
    repo_root: Path,
    reference: str,
    evidence_root: Path | None,
    *,
    require_signed_install: bool = False,
) -> int:
    """Fresh-process re-validation of one immutable run.

    Integrity is recomputed from raw bytes, and for a native `BenchArtifactV1`
    payload the independent artifact checker re-runs against the captured raw
    file. A changed input is refused; nothing is promoted.
    """
    registry_path = repo_root / "tools" / "benchmark" / "registry.toml"
    registry = load_registry(registry_path, repo_root=repo_root)
    try:
        candidate = Path(reference)
        if candidate.is_dir() and (candidate / "evidence.json").is_file():
            run_dir = candidate.resolve(strict=True)
            store = RunStore(run_dir.parent.parent)
            run_id = candidate.name
        else:
            root = resolve_evidence_root(evidence_root)
            if root is None:
                print(
                    "ERROR: replay needs a run directory or an --evidence-root/QUANTA_BENCH_EVIDENCE_ROOT",
                    file=sys.stderr,
                )
                return 2
            store = RunStore(root)
            run_id = reference
            run_dir = store.run_dir(run_id)
        if require_signed_install:
            from native_file_capture import load_published_run

            evidence = load_published_run(
                store, run_id, registered_digest=registry_digest(registry)
            )
        else:
            evidence = store.load(run_id)
        from evidence_bridge import verify_host_binding

        verify_host_binding(store, evidence)
    except (ValueError, OSError) as exc:
        print(f"ERROR: replay refused: {exc}", file=sys.stderr)
        return 2
    profile = registry["profiles"].get(evidence["profile"])
    if not isinstance(profile, dict) or evidence["family"] not in profile["families"]:
        print("ERROR: replay run family is not registered in its profile", file=sys.stderr)
        return 2
    # Recorded imports describe the importing host, not the original
    # experiment host. They cannot inherit a live family's measurement policy.
    expected_host_policy = (
        "any"
        if evidence["profile"] == "recorded"
        else registry["families"][evidence["family"]]["host_policy"]
    )
    if evidence["host"]["policy"] != expected_host_policy:
        print("ERROR: replay host policy differs from registered family", file=sys.stderr)
        return 2
    native_families = load_manifest(registry_path, repo_root=repo_root)["families"]
    artifact_oracle = "not_applicable"
    if evidence["profile"] == "retrieval-diagnostic":
        from pair_capture import replay_run as replay_pair
        from pair_capture import require_registration

        try:
            require_registration(registry)
            replay_pair(store, evidence)
        except (ValueError, RuntimeError, OSError, UnicodeError) as exc:
            print(f"ERROR: pair replay refused: {exc}", file=sys.stderr)
            return 2
        artifact_oracle = "pass"
    elif evidence["profile"] == "lexical-diagnostic":
        from lexical_capture import replay_run as replay_lexical

        try:
            replay_lexical(store, evidence)
        except (ValueError, RuntimeError, OSError, UnicodeError, SystemExit) as exc:
            print(f"ERROR: lexical replay refused: {exc}", file=sys.stderr)
            return 2
        artifact_oracle = "pass"
    if evidence["profile"] == "retrieval-contract":
        from retrieval_capture import replay_run as replay_proof

        try:
            replay_proof(store, evidence)
        except (ValueError, RuntimeError, OSError, UnicodeError, SystemExit) as exc:
            print(f"ERROR: retrieval proof replay refused: {exc}", file=sys.stderr)
            return 2
        artifact_oracle = "pass"
    if evidence["profile"] == "native-file-capture":
        from native_file_capture import replay_run as replay_native_file

        try:
            replay_native_file(store, evidence, require_signed_install=require_signed_install)
        except (ValueError, RuntimeError, OSError, UnicodeError, SystemExit) as exc:
            print(f"ERROR: Native file capture replay refused: {exc}", file=sys.stderr)
            return 2
        artifact_oracle = "pass"
    if evidence["profile"] == "recorded":
        from recorded_capture import replay_run as replay_recorded

        try:
            replay_recorded(store, evidence)
        except (ValueError, OSError, UnicodeError) as exc:
            print(f"ERROR: recorded replay refused: {exc}", file=sys.stderr)
            return 2
        artifact_oracle = "pass"
    if registry["families"][evidence["family"]]["native_schema"] == "criterion:raw":
        from criterion_capture import replay_run

        try:
            replay_run(
                store,
                evidence,
                registry["producers"][registry["families"][evidence["family"]]["producer"]],
            )
        except (ValueError, OSError, UnicodeError) as exc:
            print(f"ERROR: Criterion replay refused: {exc}", file=sys.stderr)
            return 2
        artifact_oracle = "pass"
    if evidence["family"] in native_families and evidence["profile"] != "recorded":
        checker = _load_lint_module(repo_root)
        family = native_families[evidence["family"]]
        artifacts = []
        native_refs = [
            ref for ref in evidence["raw"] if ref["path"] != "raw/host-observations.jsonl"
        ]
        if len(native_refs) > checker.native_artifact_limit(evidence["family"]):
            print("ERROR: replay native inventory exceeds registered count", file=sys.stderr)
            return 2
        for reference in native_refs:
            native = run_dir / reference["path"]
            if native.suffix != ".json":
                print("ERROR: replay native artifact is not JSON", file=sys.stderr)
                return 2
            try:
                artifact = checker.parse_artifact_bytes(_read_control_file(native))
            except (OSError, ValueError, json.JSONDecodeError) as exc:
                print(f"ERROR: replay cannot parse native raw {native}: {exc}", file=sys.stderr)
                return 2
            refusals = checker.check_artifact(
                artifact,
                dimension=evidence["family"],
                head=evidence["source"]["revision"],
                require=True,
                manifest={"families": native_families},
                artifact_path=native,
            )
            if refusals:
                print(
                    "ERROR: replay refused: native artifact oracle failed: " + "; ".join(refusals),
                    file=sys.stderr,
                )
                return 2
            artifacts.append(artifact)
        refusals = _check_native_inventory(artifacts, family, checker.CONCURRENCY_COUNTS)
        if refusals:
            print(f"ERROR: replay native inventory refused: {refusals}", file=sys.stderr)
            return 2
        if family["payload"] != evidence["payload"]["kind"]:
            print("ERROR: replay native payload kind differs from registry", file=sys.stderr)
            return 2
        from evidence_bridge import native_payload_from_artifacts

        try:
            derived = native_payload_from_artifacts(artifacts, family["payload"])
        except EvidenceError as exc:
            print(f"ERROR: replay cannot derive native payload: {exc}", file=sys.stderr)
            return 2
        if derived != evidence["payload"]:
            print("ERROR: replay typed payload differs from native artifact", file=sys.stderr)
            return 2
        artifact_oracle = "pass"
    receipt = {
        "run_id": run_id,
        "family": evidence["family"],
        "profile": evidence["profile"],
        "evidence_digest": evidence["digest"],
        "raw_references": len(evidence["raw"]),
        "raw_verified": True,
        "artifact_oracle": artifact_oracle,
        "payload_kind": evidence["payload"]["kind"],
        "verdict": evidence["verdict"],
        "replay": "contract_only" if artifact_oracle == "not_applicable" else "re_derived",
    }
    if evidence["profile"] == "recorded":
        receipt["authenticity"] = "recorded_unauthenticated"
    if require_signed_install:
        receipt["signed_install_verified"] = True
    print(json.dumps(receipt, sort_keys=True, indent=2))
    return 0


def _strict_json_bytes(raw: bytes) -> object:
    return _load_lint_module(ROOT).parse_artifact_bytes(raw)


def _load_lint_module(repo_root: Path):
    import importlib.util

    path = repo_root / "tools" / "ci" / "lint" / "check-bench-artifacts.py"
    spec = importlib.util.spec_from_file_location("check_bench_artifacts", path)
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


def _check_native_inventory(
    artifacts: list[dict], family: dict, concurrency_counts: tuple[int, ...]
) -> str | None:
    """Enforce fan-out completeness during capture AND detached replay."""
    required = concurrency_counts if family.get("dimension") == "concurrency" else None
    if required is not None:
        from evidence_bridge import concurrency_clients_from_artifact

        try:
            actual = [concurrency_clients_from_artifact(artifact) for artifact in artifacts]
        except EvidenceError as exc:
            return str(exc)
        if any(type(value) is not int for value in actual) or sorted(actual) != sorted(required):
            return f"concurrency set {actual!r} differs from required {required!r}"
    elif len(artifacts) != 1:
        return "family requires exactly one native artifact"
    return None


def _capture_native_family(
    repo_root, family, entry, initial_head, manifest, capture_started_ns, validated_artifacts
):
    from evidence_bridge import native_payload_from_artifacts

    checker = _load_lint_module(repo_root)
    paths = checker.expand(
        repo_root, entry["artifact_glob"], limit=checker.native_artifact_limit(family)
    )
    if not paths:
        raise EvidenceError(f"family {family!r} has no artifact")
    captures, artifacts = [], []
    for path in paths:
        if (
            path.is_symlink()
            or not path.is_file()
            or not path.resolve().is_relative_to(repo_root.resolve())
            or path.stat().st_mtime_ns < capture_started_ns
        ):
            raise EvidenceError(f"artifact is not fresh regular output: {path}")
        raw = RawFile.capture(path)
        if validated_artifacts.get(path.relative_to(repo_root).as_posix()) != raw.sha256:
            raise EvidenceError(f"artifact changed after validation: {path}")
        artifact = checker.parse_artifact_bytes(raw.read_control())
        refusals = checker.check_artifact(
            artifact,
            dimension=family,
            head=initial_head,
            require=True,
            manifest=manifest,
            artifact_path=path,
        )
        if refusals:
            raise EvidenceError(f"native artifact refused: {'; '.join(refusals)}")
        captures.append((path, raw))
        artifacts.append(artifact)
    refusal = _check_native_inventory(artifacts, entry, checker.CONCURRENCY_COUNTS)
    if refusal:
        raise EvidenceError(refusal)
    return captures, artifacts, native_payload_from_artifacts(artifacts, entry["payload"])


def refuse_capture(message: str, exit_code: int = 2) -> int:
    """Keep a CLI refusal's actual reason in the owning diagnostic epoch."""
    capture_error(EvidenceError(message))
    print(f"ERROR: {message}", file=sys.stderr)
    return exit_code


@capture_entrypoint(
    profile_argument="profile_name", repo_argument="repo_root", root_argument="evidence_root"
)
def promote_profile_runs(
    repo_root: Path,
    profile_name: str,
    manifest: dict[str, object],
    evidence_root: Path,
    initial_head: str,
    receipt: Path,
    preflight_digest: str,
    capture_started_ns: int,
    validated_artifacts: dict[str, str],
    execution: dict[str, object] | None = None,
) -> int:
    """Publish exactly one complete native profile; latest is advisory only."""
    from evidence_bridge import (
        host_identity,
        source_identity,
    )
    from profile_capture import publish_capture

    promotion_started = time.monotonic_ns()

    families = manifest["families"]
    profiles = manifest["profiles"]
    assert isinstance(families, dict) and isinstance(profiles, dict)
    selected = profiles[profile_name]["families"]
    created = datetime.now(timezone.utc).isoformat(timespec="microseconds").replace("+00:00", "Z")
    stamp = current_capture().capture_id
    capture_phase("native_preparation")
    hostname = socket.gethostname() or "unknown"
    try:
        require_clean_preflight_receipt(receipt, profile_name)
        receipt_digest, _ = file_digest(receipt)
    except (RuntimeError, OSError, ValueError) as exc:
        capture_error(exc)
        print(f"ERROR: cannot read clean benchmark preflight receipt: {exc}", file=sys.stderr)
        return 2
    if receipt_digest != preflight_digest:
        return refuse_capture("benchmark preflight receipt changed during capture")
    # Standalone artifact import has no observed producer. The monitored
    # capture epoch replaces this diagnostic envelope before publication.
    lease_mode = "none"
    lease_samples = 0
    runs: list[dict] = []
    prepared = {}
    try:
        for family in selected:
            prepared[family] = _capture_native_family(
                repo_root,
                family,
                families[family],
                initial_head,
                manifest,
                capture_started_ns,
                validated_artifacts,
            )
            raw_paths = [path.name for path, _ in prepared[family][0]]
            if len(raw_paths) != len(set(raw_paths)):
                raise EvidenceError("native raw inventory repeats a destination filename")
            _native_inputs(prepared[family][1], preflight_digest)
    except (EvidenceError, OSError, ValueError) as exc:
        capture_error(exc)
        print(f"ERROR: profile native capture refused: {exc}", file=sys.stderr)
        return 2
    for family in selected:
        entry = families[family]
        captures, artifacts, payload = prepared[family]
        artifact = artifacts[0]
        if artifact.get("provenance", {}).get("git_head") != initial_head:
            return refuse_capture(f"family {family!r} artifact is not from the frozen source")
        try:
            source = source_identity(repo_root, "benchmark-control-plane")
        except EvidenceError as exc:
            capture_error(exc)
            print(f"ERROR: cannot bind source closure: {exc}", file=sys.stderr)
            return 2
        if source.get("dirty") is not False or source.get("revision") != initial_head:
            return refuse_capture("benchmark source changed during promotion")
        # Promotion occurs only after the native validator and declared
        # comparator have both succeeded in this run.
        verdict_status = "pass"
        verdict_reason = None
        if any(a.get("detail", {}).get("passed") is False for a in artifacts):
            verdict_status = "fail"
            verdict_reason = "rail verdict false"
        inventory_digest = digest_of([[path.name, raw.sha256, raw.size] for path, raw in captures])
        run_id = f"{family}-{stamp}-{inventory_digest[7:15]}"
        try:
            prepared_run = dict(
                run_id=run_id,
                family=family,
                profile=profile_name,
                created_utc=created,
                raw_files={native.name: raw for native, raw in captures},
                payload=payload,
                source=source,
                build={
                    "toolchain": _toolchain_identity(repo_root),
                    "target_triple": f"{sys.platform}-{platform.machine()}",
                    "lockfile_digest": file_digest(repo_root / "Cargo.lock")[0],
                    "profile": "producer-recipe",
                    "flags": [],
                    "binaries": [],
                },
                inputs=_native_inputs(artifacts, preflight_digest),
                host=host_identity(
                    policy=str(entry["host_policy"]),
                    os_name=_host_os(),
                    arch=platform.machine() or "unknown",
                    cpu_count=os.cpu_count() or 1,
                    hostname=hostname,
                    lease_mode=lease_mode,
                    lease_samples=lease_samples,
                ),
                command=execution
                or {
                    "argv": ["benchctl", "promote-native", profile_name],
                    "cwd": ".",
                    "status": "completed",
                    "exit_code": 0,
                    "timeout_seconds": 3600,
                    "wall_ms": (time.monotonic_ns() - promotion_started) // 1_000_000,
                },
                boundary={
                    "clock": "monotonic",
                    "instrumentation": "none",
                    "start_event": "profile_producer_exec"
                    if execution
                    else "native_promotion_start",
                    "end_event": "profile_producers_completed"
                    if execution
                    else "native_promotion_envelope",
                },
                verdict={
                    "scope": "diagnostic",
                    "status": verdict_status,
                    "reason": verdict_reason,
                    "metrics": [],
                },
                case_id=None,
            )
        except EvidenceError as exc:
            capture_error(exc)
            print(f"ERROR: family {family!r} promotion refused: {exc}", file=sys.stderr)
            return 2
        runs.append(prepared_run)

    def verify_source():
        if source_identity(repo_root, "benchmark-control-plane") != source:
            raise EvidenceError("benchmark source changed during publication")

    def replay(store, record):
        if replay_command(repo_root, str(store.run_dir(record["run_id"])), evidence_root):
            raise EvidenceError("native run failed replay before profile publication")

    try:
        registry = load_registry(repo_root / "tools/benchmark/registry.toml")
        if selected != registry["profiles"][profile_name]["families"]:
            raise EvidenceError("native profile differs from registry family inventory")
        document = publish_capture(
            evidence_root,
            capture_id=current_capture().capture_id,
            profile=profile_name,
            registry_digest=registry_digest(registry),
            expected_cases={family: [None] for family in selected},
            runs=runs,
            replay=replay,
            verify_source=verify_source,
        )
    except (EvidenceError, OSError, ValueError) as exc:
        capture_error(exc)
        print(f"ERROR: native profile publication refused: {exc}", file=sys.stderr)
        return 2
    print(
        json.dumps(
            {
                "profile": profile_name,
                "capture": document["capture_id"],
                "promoted": [run["run_id"] for run in document["runs"]],
            },
            sort_keys=True,
        )
    )
    return 0


def _host_os() -> str:
    if sys.platform.startswith("linux"):
        return "linux"
    if sys.platform == "darwin":
        return "macos"
    return "windows"


def _toolchain_identity(repo_root: Path) -> str:
    pinned = repo_root / "rust-toolchain.toml"
    channel = "unknown"
    try:
        for line in pinned.read_text(encoding="utf-8").splitlines():
            stripped = line.strip()
            if stripped.startswith("channel"):
                channel = stripped.split("=", 1)[1].strip().strip('"')
    except (OSError, IndexError):
        channel = "unknown"
    completed = subprocess.run(["rustc", "--version"], check=False, capture_output=True, text=True)
    if completed.returncode == 0 and completed.stdout.strip():
        return f"{completed.stdout.strip()} (pinned {channel})"
    return f"unresolved rustc (pinned {channel})"


def _declared_inputs(payload: dict[str, object], preflight_digest: str) -> list[dict[str, object]]:
    """Inputs the payload actually binds; `corpus` is unavailable when unbound."""
    preflight = {
        "id": "benchmark-preflight",
        "availability": "present",
        "digest": preflight_digest,
        "reason": None,
    }
    if payload.get("kind") == "retrieval":
        return [
            preflight,
            {
                "id": "corpus",
                "availability": "present",
                "digest": payload["corpus_digest"],
                "reason": None,
            },
            {
                "id": "query-pack",
                "availability": "present",
                "digest": payload["query_pack_digest"],
                "reason": None,
            },
        ]
    return [
        preflight,
        {
            "id": "workspace-fixture",
            "availability": "unavailable",
            "digest": None,
            "reason": "the rail builds its deterministic fixture in-process; no external corpus",
        },
    ]


def _native_inputs(artifacts: list[dict], preflight_digest: str) -> list[dict]:
    inputs = [
        {
            "id": "benchmark-preflight",
            "availability": "present",
            "digest": preflight_digest,
            "reason": None,
        }
    ]
    for key in ("corpus_digest",):
        identities = {artifact["provenance"][key] for artifact in artifacts}
        if len(identities) != 1:
            raise EvidenceError(f"native artifact set mixes {key}")
        inputs.append(
            {
                "id": key.removesuffix("_digest"),
                "availability": "present",
                "digest": identities.pop(),
                "reason": None,
            }
        )
    for index, artifact in enumerate(artifacts):
        inputs.append(
            {
                "id": "config" if len(artifacts) == 1 else f"config-{index}",
                "availability": "present",
                "digest": artifact["provenance"]["config_digest"],
                "reason": None,
            }
        )
    return inputs


def snapshot_profile_artifacts(
    repo_root: Path, profile_name: str, manifest: dict[str, object]
) -> dict[str, str]:
    """Freeze the exact native bytes accepted before a comparator runs."""
    families = manifest["families"]
    selected = manifest["profiles"][profile_name]["families"]
    assert isinstance(families, dict)
    frozen: dict[str, str] = {}
    checker = _load_lint_module(repo_root)
    for family in selected:
        try:
            paths = checker.expand(
                repo_root,
                families[family]["artifact_glob"],
                limit=checker.native_artifact_limit(family),
            )
        except ValueError as exc:
            raise RuntimeError(f"cannot freeze native inventory: {exc}") from exc
        if not paths:
            raise RuntimeError(f"family {family!r} has no validated artifact")
        for path in paths:
            if (
                path.is_symlink()
                or not path.is_file()
                or not path.resolve().is_relative_to(repo_root.resolve())
            ):
                raise RuntimeError(f"family {family!r} has non-regular artifact: {path}")
            relative_path = path.relative_to(repo_root).as_posix()
            if relative_path in frozen:
                raise RuntimeError(
                    f"artifact belongs to multiple profile families: {relative_path}"
                )
            try:
                frozen[relative_path] = file_digest(path)[0]
            except (OSError, ValueError) as exc:
                raise RuntimeError(f"cannot freeze artifact {path}: {exc}") from exc
    return frozen


def validate_promoted_runs(
    evidence_root: Path,
    profile_name: str,
    manifest: dict[str, object],
    expected_source: dict[str, object],
    expected_lock_digest: str,
    repo_root: Path = ROOT,
) -> int:
    """Validate one committed capture, never synthesize a profile from latest runs."""
    from profile_capture import load_capture

    store = RunStore(evidence_root)
    families = manifest["families"]
    profiles = manifest["profiles"]
    assert isinstance(families, dict) and isinstance(profiles, dict)
    selected = profiles[profile_name]["families"]
    receipts: list[dict[str, object]] = []
    capture_identity: tuple[str, str] | None = None
    try:
        registry = load_registry(repo_root / "tools/benchmark/registry.toml")
        if selected != registry["profiles"][profile_name]["families"]:
            raise EvidenceError("native profile differs from registry family inventory")
        document = load_capture(
            evidence_root, profile=profile_name, registry_digest=registry_digest(registry)
        )
        if document["expected_cases"] != {family: [None] for family in selected}:
            raise EvidenceError("native capture differs from registry case inventory")
        by_family = {record["family"]: record["run_id"] for record in document["runs"]}
    except (EvidenceError, OSError, ValueError) as exc:
        print(f"ERROR: cannot load complete profile {profile_name!r}: {exc}", file=sys.stderr)
        return 2
    for family in selected:
        run_id = by_family[family]
        try:
            evidence = store.load(run_id)
        except EvidenceError as exc:
            print(f"ERROR: promoted run for {family!r} is invalid: {exc}", file=sys.stderr)
            return 2
        if evidence["profile"] != profile_name or evidence["source"] != expected_source:
            print(f"ERROR: run {run_id!r} has wrong profile or source identity", file=sys.stderr)
            return 2
        if evidence["build"]["lockfile_digest"] != expected_lock_digest:
            print(f"ERROR: run {run_id!r} has wrong lockfile identity", file=sys.stderr)
            return 2
        if evidence["verdict"]["status"] != "pass":
            print(f"ERROR: run {run_id!r} has non-passing verdict", file=sys.stderr)
            return 2
        if evidence["payload"]["kind"] != families[family]["payload"]:
            print(f"ERROR: run {run_id!r} has wrong payload kind", file=sys.stderr)
            return 2
        if evidence["host"]["policy"] != families[family]["host_policy"]:
            print(f"ERROR: run {run_id!r} has wrong host policy", file=sys.stderr)
            return 2
        preflights = [item for item in evidence["inputs"] if item["id"] == "benchmark-preflight"]
        if (
            len(preflights) != 1
            or preflights[0]["availability"] != "present"
            or not isinstance(preflights[0]["digest"], str)
        ):
            print(f"ERROR: run {run_id!r} lacks a unique preflight binding", file=sys.stderr)
            return 2
        identity = (preflights[0]["digest"], evidence["created_utc"])
        if capture_identity is None:
            capture_identity = identity
        elif identity != capture_identity:
            print("ERROR: promoted profile mixes different benchmark captures", file=sys.stderr)
            return 2
        receipts.append(
            {
                "family": family,
                "run_id": run_id,
                "digest": evidence["digest"],
                "verdict": evidence["verdict"]["status"],
                "payload": evidence["payload"]["kind"],
            }
        )
    for receipt in receipts:
        with contextlib.redirect_stdout(io.StringIO()):
            if replay_command(repo_root, str(store.run_dir(receipt["run_id"])), evidence_root):
                print(
                    f"ERROR: promoted run {receipt['run_id']!r} failed native replay",
                    file=sys.stderr,
                )
                return 2
    print(
        json.dumps(
            {
                "profile": profile_name,
                "capture_id": document["capture_id"],
                "capture_digest": document["digest"],
                "runs": receipts,
            },
            sort_keys=True,
            indent=2,
        )
    )
    return 0


def main(argv: list[str] | None = None) -> int:
    bootstrap = argparse.ArgumentParser(add_help=False)
    bootstrap.add_argument("--repo-root", type=Path, default=ROOT)
    bootstrap_args, _ = bootstrap.parse_known_args(argv)
    repo_root = bootstrap_args.repo_root.resolve()
    try:
        profiles = load_profiles(repo_root / "tools" / "benchmark" / "registry.toml")
    except ManifestError as exc:
        print(f"ERROR: invalid benchmark profile manifest: {exc}", file=sys.stderr)
        return 2
    args = parse_args(argv, profiles, repo_root=repo_root)
    repo_root = args.repo_root.resolve()
    require_signed_install = getattr(args, "require_signed_install", False)
    if (
        require_signed_install
        and args.command != "replay"
        and args.profile != "native-file-capture"
    ):
        print(
            "ERROR: --require-signed-install applies only to Native file capture", file=sys.stderr
        )
        return 2
    if (
        getattr(args, "native_plan", None) is not None
        and getattr(args, "profile", None) != "native-file-capture"
    ):
        print("ERROR: --native-plan applies only to native-file-capture", file=sys.stderr)
        return 2
    if (
        getattr(args, "dsl_native_plan", None) is not None
        and getattr(args, "profile", None) != "dsl-authority"
    ):
        print("ERROR: --dsl-native-plan applies only to dsl-authority", file=sys.stderr)
        return 2
    if args.command == "code-search":
        try:
            if repo_root != ROOT:
                raise EvidenceError("workflow driver must come from the requested checkout")
            from code_search_matrix import verify as verify_code_search_matrix
            from code_search_matrix import write_c4_spec
            from code_search_workflow import capture as capture_code_search
            from code_search_workflow import verify as verify_code_search

            from tools.benchmark.retrieval import live_lexical_external
            from tools.benchmark.retrieval.decision import replay_repository_disjoint_bundle

            if args.code_search_action == "run":
                result = capture_code_search(repo_root, args.spec)
            elif args.code_search_action == "verify":
                result = verify_code_search(repo_root, args.capture)
            elif args.code_search_action == "external":
                require_clean_worktree(repo_root)
                result = live_lexical_external.capture(args.spec)
            elif args.code_search_action == "matrix-verify":
                result = verify_code_search_matrix(repo_root, args.spec)
            elif args.code_search_action == "matrix-build-c4":
                spec = write_c4_spec(
                    args.release,
                    args.capsules,
                    args.checkouts,
                    args.admission_root,
                    args.capture_roots,
                    args.output,
                )
                result = {
                    "status": "diagnostic_spec_created",
                    "path": str(args.output),
                    "sha256": file_digest(args.output)[0],
                    "cells": len(spec["cells"]),
                }
            elif args.code_search_action == "repository-replay":
                result = replay_repository_disjoint_bundle(args.bundle)
            else:
                result = live_lexical_external.verify(args.capture)
        except (
            EvidenceError,
            ValueError,
            RuntimeError,
            OSError,
            UnicodeError,
            StopIteration,
        ) as error:
            print(f"ERROR: code-search workflow refused: {error}", file=sys.stderr)
            return 2
        print(json.dumps(result, sort_keys=True, indent=2))
        return 0
    if args.command == "corpus":
        import corpus_release

        try:
            if repo_root != ROOT:
                raise EvidenceError("corpus driver must come from the requested checkout")
            if args.corpus_action == "create":
                require_clean_worktree(repo_root)
                head = resolve_checkout_head(repo_root)
                document = corpus_release.create(
                    args.spec.resolve(),
                    args.checkouts.resolve(),
                    args.release.resolve(),
                    source_guard=lambda: require_frozen_source(repo_root, head),
                )
            else:
                document = corpus_release.validate(args.release.resolve())
            print(
                json.dumps(
                    {
                        "release_digest": document["digest"],
                        "status": document["status"],
                        "repository_count": len(document["repositories"]),
                    },
                    sort_keys=True,
                )
            )
            return 0
        except (EvidenceError, OSError, ValueError, RuntimeError) as exc:
            print(f"ERROR: corpus release refused: {exc}", file=sys.stderr)
            return 2
    if args.command == "list":
        registry = load_registry(repo_root / "tools" / "benchmark" / "registry.toml")
        for name in sorted(profiles):
            profile = profiles[name]
            print(f"{name}\t{name}\t{profile.get('description', '')}")
        print(f"registry-digest\t-\t{registry_digest(registry)}")
        return 0
    if args.command == "plan":
        return plan_command(repo_root, args.profile)
    if args.command == "capture-frozen-openai-ab":
        from relevance_openai_ab_capture import capture_detached_ab

        try:
            files = capture_detached_ab(
                runner_binary=args.runner,
                runner_sha256=args.runner_sha256,
                source_checkout=args.source_checkout,
                source_head=args.source_head,
                out_dir=args.out,
                env=dict(os.environ, QUANTA_INDEX_EMBEDDER="openai"),
                timeout=args.timeout,
            )
        except (OSError, ValueError, RuntimeError) as exc:
            print(f"ERROR: frozen OpenAI A/B capture refused: {exc}", file=sys.stderr)
            return 2
        print(
            json.dumps(
                {
                    "scope": "archived_openai_ab_diagnostic",
                    "source_head": args.source_head,
                    "runner_sha256": args.runner_sha256,
                    "outputs": {name: file.sha256 for name, file in files.items()},
                },
                sort_keys=True,
            )
        )
        return 0
    if args.command == "validate-frozen-openai-ab":
        from relevance_openai_ab_capture import validate_frozen_ab

        try:
            files = validate_frozen_ab(
                directory=args.capture,
                source_checkout=args.source_checkout,
                source_head=args.source_head,
                env=os.environ,
            )
        except (OSError, ValueError, RuntimeError) as exc:
            print(f"ERROR: frozen OpenAI A/B validation refused: {exc}", file=sys.stderr)
            return 2
        print(
            json.dumps(
                {
                    "scope": "frozen_openai_ab_validation",
                    "source_head": args.source_head,
                    "outputs": {name: file.sha256 for name, file in files.items()},
                },
                sort_keys=True,
            )
        )
        return 0
    if args.command == "replay":
        if bool(args.reference) == bool(args.family):
            print("ERROR: replay requires exactly one run reference or --family", file=sys.stderr)
            return 2
        reference = args.reference
        if require_signed_install and args.family:
            print("ERROR: signed Native replay requires an explicit run reference", file=sys.stderr)
            return 2
        if args.family:
            evidence_root = resolve_evidence_root(args.evidence_root)
            if evidence_root is None:
                print("ERROR: --family requires an evidence root", file=sys.stderr)
                return 2
            try:
                reference = latest_run_for_family(RunStore(evidence_root), args.family)
            except EvidenceError as exc:
                print(f"ERROR: cannot select replay run: {exc}", file=sys.stderr)
                return 2
            if reference is None:
                print(f"ERROR: no promoted run for family {args.family!r}", file=sys.stderr)
                return 2
        return replay_command(
            repo_root,
            reference,
            args.evidence_root,
            require_signed_install=require_signed_install,
        )

    profile = profiles[args.profile]
    if (
        args.command == "run"
        and args.profile != "retrieval-diagnostic"
        and args.pair_spec is not None
    ):
        print(
            "ERROR: --pair-spec applies only to retrieval-diagnostic; no producer was executed",
            file=sys.stderr,
        )
        return 2
    if args.profile == "retrieval-diagnostic" and args.command == "compare":
        print("ERROR: diagnostic pairs have no qualified common baseline", file=sys.stderr)
        return 2
    if args.profile == "retrieval-diagnostic" and args.command in {"run", "validate", "summarize"}:
        from pair_capture import FAMILY, require_registration
        from pair_capture import capture as capture_pair
        from pair_capture import validate as validate_pair

        root = resolve_evidence_root(args.evidence_root)
        if root is None and args.command != "summarize":
            print(
                "ERROR: pair capture requires --evidence-root; no producer was executed",
                file=sys.stderr,
            )
            return 2
        if root is not None:
            registry = load_registry(
                repo_root / "tools/benchmark/registry.toml", repo_root=repo_root
            )
            try:
                require_registration(registry)
                if args.command == "run":
                    if args.pair_spec is None:
                        raise EvidenceError("pair capture requires --pair-spec")
                    if (
                        any(
                            getattr(args, key) is not None
                            for key in (
                                "lexical_spec",
                                "criterion_samples",
                                "criterion_warmup",
                                "criterion_measurement",
                                "criterion_resamples",
                                "cold_samples",
                                "agent_recording",
                                "scan_recording",
                                "recorded_authenticity",
                            )
                        )
                        or args.admit_baseline
                    ):
                        raise EvidenceError("pair capture refuses unrelated producer controls")
                    timeout = args.producer_timeout if args.producer_timeout is not None else 7200
                    document = capture_pair(repo_root, root, registry, args.pair_spec, timeout)
                elif args.command == "validate":
                    document = validate_pair(repo_root, root, registry)
                else:
                    from profile_capture import load_capture

                    capture_document = load_capture(
                        root, profile=args.profile, registry_digest=registry_digest(registry)
                    )
                    if set(capture_document["expected_cases"]) != {FAMILY}:
                        raise EvidenceError("pair summary family inventory differs")
                    document = {
                        "profile": args.profile,
                        "capture_id": capture_document["capture_id"],
                        "status": "capture_present_unvalidated",
                        "source": capture_document["source"],
                        "measurement_count": len(capture_document["runs"]),
                        "scope": "paired_diagnostic",
                        "qualification": "not_run",
                    }
            except (ValueError, RuntimeError, OSError, UnicodeError, SystemExit) as exc:
                print(f"ERROR: pair capture refused: {exc}", file=sys.stderr)
                return 2
            print(json.dumps(document, sort_keys=True, indent=2))
            return 0
    if (
        args.command == "run"
        and args.profile != "lexical-diagnostic"
        and args.lexical_spec is not None
    ):
        print(
            "ERROR: --lexical-spec applies only to lexical-diagnostic; no producer was executed",
            file=sys.stderr,
        )
        return 2
    if args.profile == "lexical-diagnostic" and args.command == "compare":
        print("ERROR: recorded lexical observations have no qualified baseline", file=sys.stderr)
        return 2
    if args.profile == "lexical-diagnostic" and args.command in {"run", "validate", "summarize"}:
        from lexical_capture import capture as capture_lexical
        from lexical_capture import validate as validate_lexical

        root = resolve_evidence_root(args.evidence_root)
        if root is None and args.command != "summarize":
            print(
                "ERROR: lexical capture requires --evidence-root; no producer was executed",
                file=sys.stderr,
            )
            return 2
        if root is not None:
            registry = load_registry(
                repo_root / "tools/benchmark/registry.toml", repo_root=repo_root
            )
            try:
                if args.command == "run":
                    if args.lexical_spec is None:
                        raise EvidenceError("lexical capture requires --lexical-spec")
                    if (
                        any(
                            getattr(args, key) is not None
                            for key in (
                                "criterion_samples",
                                "criterion_warmup",
                                "criterion_measurement",
                                "criterion_resamples",
                                "cold_samples",
                                "agent_recording",
                                "scan_recording",
                                "recorded_authenticity",
                            )
                        )
                        or args.admit_baseline
                    ):
                        raise EvidenceError("lexical capture refuses unrelated producer controls")
                    timeout = args.producer_timeout if args.producer_timeout is not None else 1800
                    document = capture_lexical(
                        repo_root, root, registry, args.lexical_spec, timeout
                    )
                elif args.command == "validate":
                    document = validate_lexical(repo_root, root, registry)
                else:
                    from lexical_capture import FAMILY, PRODUCTS, require_registration
                    from profile_capture import load_capture

                    require_registration(registry)
                    capture_document = load_capture(
                        root, profile=args.profile, registry_digest=registry_digest(registry)
                    )
                    if capture_document["expected_cases"] != {FAMILY: list(PRODUCTS)}:
                        raise EvidenceError("lexical summary product inventory differs")
                    document = {
                        "profile": args.profile,
                        "capture_id": capture_document["capture_id"],
                        "status": "capture_present_unvalidated",
                        "source": capture_document["source"],
                        "measurement_count": len(capture_document["runs"]),
                        "scope": "recorded_lexical_diagnostic",
                        "qualification": "not_run",
                    }
            except (ValueError, RuntimeError, OSError, UnicodeError, SystemExit) as exc:
                print(f"ERROR: lexical capture refused: {exc}", file=sys.stderr)
                return 2
            print(json.dumps(document, sort_keys=True, indent=2))
            return 0
    if args.profile == "native-file-capture" and args.command in {
        "run",
        "validate",
        "compare",
        "summarize",
    }:
        from native_file_capture import capture as capture_native_file
        from native_file_capture import validate as validate_native_file

        if args.command == "compare":
            print(
                "ERROR: Native execution custody has no relevance/performance baseline",
                file=sys.stderr,
            )
            return 2
        try:
            root = resolve_evidence_root(args.evidence_root)
            if root is None:
                print("ERROR: Native file capture requires --evidence-root", file=sys.stderr)
                return 2
            registry = load_registry(
                repo_root / "tools/benchmark/registry.toml", repo_root=repo_root
            )
            signed_options = {"require_signed_install": True} if require_signed_install else {}
            if args.command == "run":
                if args.native_plan is None:
                    raise EvidenceError("Native file capture requires --native-plan")
                unrelated = (
                    "lexical_spec",
                    "pair_spec",
                    "agent_recording",
                    "scan_recording",
                    "recorded_authenticity",
                    "criterion_samples",
                    "criterion_warmup",
                    "criterion_measurement",
                    "criterion_resamples",
                    "cold_samples",
                )
                if any(getattr(args, key) is not None for key in unrelated) or args.admit_baseline:
                    raise EvidenceError("Native file capture refuses unrelated producer controls")
                timeout = args.producer_timeout if args.producer_timeout is not None else 7200
                if timeout < 1:
                    raise EvidenceError("Native producer timeout must be positive")
                document = capture_native_file(
                    repo_root,
                    root,
                    registry,
                    timeout,
                    args.native_plan,
                    **signed_options,
                )
            else:
                document = validate_native_file(repo_root, root, registry, **signed_options)
                if args.command == "summarize":
                    document = {
                        "profile": args.profile,
                        "capture_id": document["capture_id"],
                        "status": "controlled_capture_validated",
                        "measurement_count": len(document["runs"]),
                        "scope": "controlled_execution_only",
                        "qualification": "not_run",
                        **({"signed_install_verified": True} if require_signed_install else {}),
                    }
        except (ValueError, RuntimeError, OSError, UnicodeError, SystemExit) as exc:
            print(f"ERROR: Native file capture refused: {exc}", file=sys.stderr)
            return 2
        print(json.dumps(document, sort_keys=True, indent=2))
        return 0
    if args.profile == "retrieval-contract" and args.command == "compare":
        print("ERROR: test proofs have no relevance/performance baseline", file=sys.stderr)
        return 2
    if args.profile == "retrieval-contract" and args.command in {"run", "validate"}:
        from retrieval_capture import capture as capture_proof
        from retrieval_capture import validate as validate_proof

        root = resolve_evidence_root(args.evidence_root)
        if root is None:
            print(
                "ERROR: retrieval proof requires --evidence-root; no producer was executed",
                file=sys.stderr,
            )
            return 2
        registry = load_registry(repo_root / "tools/benchmark/registry.toml", repo_root=repo_root)
        try:
            if args.command == "run":
                if (
                    any(
                        getattr(args, key) is not None
                        for key in (
                            "criterion_samples",
                            "criterion_warmup",
                            "criterion_measurement",
                            "criterion_resamples",
                            "cold_samples",
                            "agent_recording",
                            "scan_recording",
                            "recorded_authenticity",
                        )
                    )
                    or args.admit_baseline
                ):
                    raise EvidenceError("retrieval proofs refuse unrelated producer controls")
                timeout = args.producer_timeout if args.producer_timeout is not None else 7200
                if timeout < 1:
                    raise EvidenceError("retrieval producer timeout must be positive")
                document = capture_proof(repo_root, root, registry, timeout)
            else:
                document = validate_proof(repo_root, root, registry)
        except (ValueError, RuntimeError, OSError, UnicodeError, SystemExit) as exc:
            print(f"ERROR: retrieval proof refused: {exc}", file=sys.stderr)
            return 2
        print(json.dumps(document, sort_keys=True, indent=2))
        return 0
    if (
        args.command == "run"
        and args.profile != "recorded"
        and any(
            getattr(args, key) is not None
            for key in ("agent_recording", "scan_recording", "recorded_authenticity")
        )
    ):
        print(
            "ERROR: recorded input controls apply only to recorded; no producer was executed",
            file=sys.stderr,
        )
        return 2
    if args.profile == "recorded" and args.command == "compare":
        print("ERROR: recorded imports have no qualified baseline/comparator", file=sys.stderr)
        return 2
    if args.profile == "recorded" and args.command in {"run", "validate"}:
        from recorded_capture import capture as import_recorded
        from recorded_capture import validate as validate_recorded

        root = resolve_evidence_root(args.evidence_root)
        if root is None:
            print(
                "ERROR: recorded import/validation requires --evidence-root; no producer was executed",
                file=sys.stderr,
            )
            return 2
        registry = load_registry(repo_root / "tools/benchmark/registry.toml", repo_root=repo_root)
        try:
            if args.command == "run":
                if (
                    any(
                        getattr(args, key) is not None
                        for key in (
                            "criterion_samples",
                            "criterion_warmup",
                            "criterion_measurement",
                            "criterion_resamples",
                            "producer_timeout",
                            "cold_samples",
                        )
                    )
                    or args.admit_baseline
                ):
                    raise EvidenceError("recorded imports do not execute timing producers")
                if args.agent_recording is None or args.scan_recording is None:
                    raise EvidenceError(
                        "recorded import requires --agent-recording and --scan-recording"
                    )
                document = import_recorded(
                    repo_root,
                    root,
                    registry,
                    args.agent_recording,
                    args.scan_recording,
                    args.recorded_authenticity or "recorded_unauthenticated",
                )
            else:
                document = validate_recorded(repo_root, root, registry)
        except (ValueError, OSError, UnicodeError) as exc:
            print(f"ERROR: recorded profile refused: {exc}", file=sys.stderr)
            return 2
        print(json.dumps(document, sort_keys=True, indent=2))
        return 0
    if args.profile in {"micro", "dsl-diagnostic"} and args.command == "compare":
        print(
            "ERROR: Criterion profiles are diagnostic-only and have no registered baseline/comparator",
            file=sys.stderr,
        )
        return 2
    if args.command == "run" and args.profile not in {"micro", "dsl-diagnostic"}:
        if any(
            getattr(args, key) is not None
            for key in (
                "criterion_samples",
                "criterion_warmup",
                "criterion_measurement",
                "criterion_resamples",
                "producer_timeout",
            )
        ):
            print(
                "ERROR: Criterion sampling/timeout controls apply only to micro/dsl-diagnostic; no producer was executed",
                file=sys.stderr,
            )
            return 2
    if args.profile in {"recorded", "retrieval-contract"} and args.command == "summarize":
        root = resolve_evidence_root(args.evidence_root)
        if root is not None:
            from profile_capture import load_capture

            registry = load_registry(
                repo_root / "tools/benchmark/registry.toml", repo_root=repo_root
            )
            try:
                document = load_capture(
                    root, profile=args.profile, registry_digest=registry_digest(registry)
                )
                if document["expected_cases"] != {family: [None] for family in profile["families"]}:
                    raise EvidenceError("capture inventory differs from registry")
            except (ValueError, OSError) as exc:
                print(f"ERROR: cannot summarize {args.profile} capture: {exc}", file=sys.stderr)
                return 2
            print(
                json.dumps(
                    {
                        "profile": args.profile,
                        "capture_id": document["capture_id"],
                        "status": "capture_present_unvalidated",
                        "source": document["source"],
                        "measurement_count": len(document["runs"]),
                        "scope": "contract_only"
                        if args.profile == "retrieval-contract"
                        else "unauthenticated_recording",
                        "qualification": "not_run",
                    },
                    sort_keys=True,
                    indent=2,
                )
            )
            return 0
    if args.profile in {"micro", "dsl-diagnostic"} and args.command == "summarize":
        root = resolve_evidence_root(args.evidence_root)
        if root is not None:
            from criterion_capture import require_case_inventory
            from profile_capture import load_capture

            registry = load_registry(
                repo_root / "tools/benchmark/registry.toml", repo_root=repo_root
            )
            try:
                document = load_capture(
                    root, profile=args.profile, registry_digest=registry_digest(registry)
                )
                if set(document["expected_cases"]) != set(profile["families"]):
                    raise EvidenceError("capture has an incomplete profile inventory")
                for family, cases in document["expected_cases"].items():
                    require_case_inventory(family, cases)
            except (ValueError, OSError) as exc:
                print(f"ERROR: cannot summarize Criterion capture: {exc}", file=sys.stderr)
                return 2
            print(
                json.dumps(
                    {
                        "profile": args.profile,
                        "capture_id": document["capture_id"],
                        "status": "capture_present_unvalidated",
                        "measurement_count": len(document["runs"]),
                        "source": document["source"],
                        "cases": document["expected_cases"],
                        "qualification": "not_run",
                    },
                    sort_keys=True,
                    indent=2,
                )
            )
            return 0
    if args.profile in {"micro", "dsl-diagnostic"} and args.command in {"run", "validate"}:
        from criterion_capture import capture
        from criterion_capture import validate as validate_criterion

        root = resolve_evidence_root(args.evidence_root)
        if root is None:
            print(
                "ERROR: Criterion capture/validation requires --evidence-root; no producer was executed",
                file=sys.stderr,
            )
            return 2
        registry = load_registry(repo_root / "tools/benchmark/registry.toml", repo_root=repo_root)
        try:
            if args.command == "run":
                if args.admit_baseline or args.cold_samples is not None:
                    raise EvidenceError(
                        "Criterion capture does not admit DSL baselines or cold samples"
                    )
                document = capture(
                    repo_root,
                    root,
                    args.profile,
                    registry,
                    samples=100 if args.criterion_samples is None else args.criterion_samples,
                    warmup=3.0 if args.criterion_warmup is None else args.criterion_warmup,
                    measurement=5.0
                    if args.criterion_measurement is None
                    else args.criterion_measurement,
                    resamples=100000
                    if args.criterion_resamples is None
                    else args.criterion_resamples,
                    timeout=3600 if args.producer_timeout is None else args.producer_timeout,
                )
            else:
                require_clean_worktree(repo_root)
                document = validate_criterion(repo_root, root, args.profile, registry)
        except (ValueError, RuntimeError, OSError) as exc:
            print(f"ERROR: Criterion profile refused: {exc}", file=sys.stderr)
            return 2
        print(json.dumps(document, sort_keys=True, indent=2))
        return 0
    artifact_profile = args.profile
    manifest = load_manifest(repo_root / "tools" / "benchmark" / "registry.toml")
    native_profile = manifest["profiles"].get(args.profile)
    native_families = native_profile["families"] if native_profile else []
    fully_native = set(native_families) == set(profile["families"])
    if args.command == "preflight" and not fully_native:
        print(
            f"ERROR: profile {args.profile!r} has no native timing preflight; use `plan`",
            file=sys.stderr,
        )
        return 2
    if args.command == "summarize" and not fully_native:
        print(
            json.dumps(
                {
                    "profile": args.profile,
                    "families": profile["families"],
                    "status": "registered_not_captured",
                    "measurement_count": None,
                },
                sort_keys=True,
            )
        )
        return 0
    if args.command in {"run", "validate", "compare"}:
        if not fully_native:
            print(
                f"ERROR: profile {args.profile!r} needs a non-native capture adapter; "
                "`plan` shows the registered owner commands. No producer was executed.",
                file=sys.stderr,
            )
            return 2
        if args.command == "run" and getattr(args, "evidence_root", None) is not None:
            unsupported = [
                family
                for family in native_families
                if manifest["families"][family]["payload"] not in {"latency", "load", "freshness"}
            ]
            if unsupported:
                print(
                    f"ERROR: profile has no native payload adapter for {unsupported!r}; no producer was executed",
                    file=sys.stderr,
                )
                return 2
    if args.command == "preflight":
        return preflight(repo_root, args.profile, args.receipt, manifest)
    if args.command == "summarize":
        return summarize(repo_root, profile, manifest)
    if args.command == "run" and args.evidence_root is not None:
        try:
            return _capture_native_run(
                repo_root,
                resolve_evidence_root(args.evidence_root),
                args.profile,
                args=args,
                argv=argv,
                profile=profile,
                manifest=manifest,
                artifact_profile=artifact_profile,
            )
        except (ValueError, RuntimeError, OSError) as exc:
            print(f"ERROR: native capture refused: {exc}", file=sys.stderr)
            return 2
    return _native_tail(args, argv, repo_root, profile, manifest, artifact_profile)


@capture_entrypoint(
    profile_argument="profile_name",
    repo_argument="repo_root",
    root_argument="evidence_root",
    monitor_host=True,
)
def _capture_native_run(
    repo_root, evidence_root, profile_name, *, args, argv, profile, manifest, artifact_profile
):
    return _native_tail(args, argv, repo_root, profile, manifest, artifact_profile)


def _native_tail(args, argv, repo_root, profile, manifest, artifact_profile):
    native_capture_artifacts = None
    if args.command == "run":
        requested_root = resolve_evidence_root(args.evidence_root)
        if requested_root is not None and (
            requested_root == repo_root or repo_root in requested_root.parents
        ):
            return refuse_capture(
                "--evidence-root must stay outside the checkout; no producer was executed"
            )
        if args.admit_baseline and requested_root is not None:
            return refuse_capture(
                "baseline admission and immutable capture are separate actions; omit --evidence-root for admission"
            )
        cold_samples = args.cold_samples
        if cold_samples is not None:
            if args.profile != "dsl-authority":
                return refuse_capture("--cold-samples is only valid for dsl-authority")
            if cold_samples < 20:
                return refuse_capture("--cold-samples must be at least 20 for authority comparison")
        if args.admit_baseline and args.profile != "dsl-authority":
            return refuse_capture("--admit-baseline is only valid for dsl-authority")
        capture_phase("source")
        native_plan = None
        native_commands = {}
        try:
            if not args.admit_baseline:
                require_declared_baselines(repo_root, profile, manifest)
            require_clean_worktree(repo_root)
            initial_head = resolve_checkout_head(repo_root)
            if args.profile == "dsl-authority":
                if args.dsl_native_plan is None:
                    return refuse_capture("dsl-authority requires --dsl-native-plan")
                native_plan = _read_dsl_native_plan(args.dsl_native_plan, initial_head)
                families = profile["families"]
                if families != ["dsl-warm", "dsl-cold"]:
                    return refuse_capture(
                        "Native DSL authority requires the registered warm/cold pair"
                    )
                registry = load_registry(
                    repo_root / "tools/benchmark/registry.toml", repo_root=repo_root
                )
                for family in families:
                    entry = registry["families"][family]
                    native_commands[family] = producer_command(
                        repo_root, registry["producers"][entry["producer"]], family
                    )
        except (OSError, RuntimeError, ValueError) as exc:
            capture_error(exc)
            print(f"ERROR: {exc}", file=sys.stderr)
            return 2
        capture_phase("preflight", source_revision=initial_head)
        receipt = repo_root / "artifacts" / "benchmark-receipts" / args.profile / "preflight.json"
        preflight_result = preflight(repo_root, args.profile, receipt, manifest)
        if preflight_result:
            return refuse_capture(
                f"local timing preflight returned exit {preflight_result}; receipt path: {receipt}",
                preflight_result,
            )
        try:
            require_clean_preflight_receipt(receipt, args.profile)
            require_frozen_source(repo_root, initial_head)
            preflight_digest = file_digest(receipt)[0].removeprefix("sha256:")
        except RuntimeError as exc:
            capture_error(exc)
            print(f"ERROR: {exc}", file=sys.stderr)
            return 2
        except (OSError, ValueError) as exc:
            capture_error(exc)
            print(f"ERROR: timing preflight receipt disappeared: {exc}", file=sys.stderr)
            return 2
        capture_phase("preparation", preflight_digest="sha256:" + preflight_digest)
        recipes = list(native_commands) if native_plan is not None else profile["recipes"]
        assert isinstance(recipes, list)
        if not recipes:
            return refuse_capture(f"profile {args.profile!r} has no registered producer")
        capture_started_ns = time.time_ns()
        execution_started_ns = time.monotonic_ns()
        command_logs = None
        if requested_root is None:
            diagnostic_parent = Path(tempfile.gettempdir()).resolve()
            if diagnostic_parent == repo_root.resolve() or diagnostic_parent.is_relative_to(
                repo_root.resolve()
            ):
                return refuse_capture("command diagnostic root must stay outside the checkout")
            try:
                command_logs = Path(
                    tempfile.mkdtemp(prefix="quanta-native-command-", dir=diagnostic_parent)
                )
            except OSError as exc:
                print(f"ERROR: cannot create command diagnostic root: {exc}", file=sys.stderr)
                return 2
        native_stage = None
        if native_plan is not None:
            stage_root = current_capture().work if requested_root is not None else command_logs
            native_stage = stage_root / "native-dsl"
        for index, recipe in enumerate(recipes):
            assert isinstance(recipe, str)
            command = ["just", recipe]
            if native_plan is not None:
                mode = recipe.removeprefix("dsl-")
                command = _dsl_native_command(
                    native_commands[recipe],
                    repo_root,
                    initial_head,
                    mode,
                    native_plan[1],
                    native_stage / f"{mode}-matrix.json",
                    cold_samples,
                )
            log_dir = (
                current_capture().work / "execution" / recipe
                if requested_root is not None
                else command_logs / f"recipe-{index:02d}"
            )
            try:
                capture_phase("execution", recipe=recipe)
                if requested_root is not None:
                    current_capture().execute(
                        execute,
                        command,
                        cwd=repo_root,
                        env=dict(os.environ),
                        timeout=3600,
                        log_dir=log_dir,
                    )
                else:
                    execute(
                        command, cwd=repo_root, env=dict(os.environ), timeout=3600, log_dir=log_dir
                    )
                    print(f"benchmark producer logs: {log_dir}", file=sys.stderr)
            except ProducerExecutionError as exc:
                capture_error(exc)
                print(
                    f"ERROR: producer recipe {recipe!r} refused: {exc}; retained logs: {log_dir}",
                    file=sys.stderr,
                )
                if exc.kind is not None:
                    return exc.kind.shell_exit_status
                if requested_root is None:
                    try:
                        record = parse_json(_read_control_file(log_dir / "execution.json").decode())
                        terminal = record["command"] if record["status"] == "failed" else None
                        code = terminal["exit_code"] if isinstance(terminal, dict) else None
                        if type(code) is int and code != 0:
                            return shell_exit_status(code)
                    except (OSError, ValueError, KeyError, TypeError):
                        pass
                return 2
            except (subprocess.TimeoutExpired, OSError, ValueError) as exc:
                capture_error(exc)
                print(f"ERROR: producer recipe {recipe!r} refused: {exc}", file=sys.stderr)
                return 2
            try:
                require_frozen_source(repo_root, initial_head)
            except RuntimeError as exc:
                capture_error(exc)
                print(f"ERROR: {exc}", file=sys.stderr)
                return 2
        if native_plan is not None:
            try:
                native_capture_artifacts = _publish_dsl_native_outputs(
                    repo_root,
                    initial_head,
                    manifest,
                    native_stage,
                    *native_plan,
                    receipt,
                    preflight_digest,
                )
            except (ArtifactRefused, OSError, RuntimeError, ValueError) as exc:
                capture_error(exc)
                print(f"ERROR: Native DSL authority publication refused: {exc}", file=sys.stderr)
                return 2
        execution = {
            "argv": [
                sys.executable,
                str(Path(__file__).resolve()),
                *(argv if argv is not None else sys.argv[1:]),
            ],
            "cwd": ".",
            "status": "completed",
            "exit_code": 0,
            "timeout_seconds": 3600 * len(recipes),
            "wall_ms": (time.monotonic_ns() - execution_started_ns) // 1_000_000,
        }
    evidence_root = resolve_evidence_root(getattr(args, "evidence_root", None))
    if args.command == "validate" and evidence_root is not None:
        from evidence_bridge import source_identity

        try:
            require_clean_worktree(repo_root)
            expected_source = source_identity(repo_root, "benchmark-control-plane")
            expected_lock = file_digest(repo_root / "Cargo.lock")[0]
        except (RuntimeError, EvidenceError, OSError) as exc:
            capture_error(exc)
            print(f"ERROR: cannot establish current validation identity: {exc}", file=sys.stderr)
            return 2
        return validate_promoted_runs(
            evidence_root, args.profile, manifest, expected_source, expected_lock, repo_root
        )
    capture_phase("native_validation")
    if artifact_profile in manifest["profiles"]:
        validation = validate(repo_root, artifact_profile)
        if validation:
            return refuse_capture(f"native validation returned exit {validation}", validation)
    else:
        # Crate-local Criterion, retrieval and recorded-only profiles have no
        # BenchArtifactV1 family; they are exercised through plan/replay or an
        # explicit --evidence-root, never through the artifact checker.
        return refuse_capture(
            f"profile {args.profile!r} registers no BenchArtifactV1 family; "
            "use `plan` or an explicit --evidence-root"
        )
    validated_artifacts = None
    if args.command == "run" and (
        evidence_root is not None or native_capture_artifacts is not None
    ):
        if evidence_root is not None and (
            evidence_root == repo_root or repo_root in evidence_root.parents
        ):
            return refuse_capture(
                "--evidence-root must stay outside the checkout; run artifacts are external"
            )
        try:
            validated_artifacts = snapshot_profile_artifacts(repo_root, args.profile, manifest)
            if (
                native_capture_artifacts is not None
                and validated_artifacts != native_capture_artifacts
            ):
                raise RuntimeError("Native DSL artifacts differ from this run's staged outputs")
        except RuntimeError as exc:
            capture_error(exc)
            print(f"ERROR: {exc}", file=sys.stderr)
            return 2
    if args.command == "run":
        try:
            require_frozen_source(repo_root, initial_head)
            if args.admit_baseline:
                assert native_capture_artifacts is not None
                admit_dsl_baselines(
                    repo_root,
                    profile,
                    manifest,
                    receipt,
                    initial_head,
                    capture_started_ns,
                    preflight_digest,
                    native_capture_artifacts,
                )
                return 0
        except RuntimeError as exc:
            capture_error(exc)
            print(f"ERROR: {exc}", file=sys.stderr)
            return 2
    capture_phase("comparison")
    if args.command in {"run", "compare"}:
        try:
            result = compare(repo_root, profile, manifest)
            if result:
                return refuse_capture(f"native comparison returned exit {result}", result)
            if args.command == "run":
                require_frozen_source(repo_root, initial_head)
                if (
                    validated_artifacts is not None
                    and validated_artifacts
                    != snapshot_profile_artifacts(repo_root, args.profile, manifest)
                ):
                    raise RuntimeError("benchmark artifacts changed during comparison")
        except RuntimeError as exc:
            capture_error(exc)
            print(f"ERROR: {exc}", file=sys.stderr)
            return 2
    if args.command == "run" and evidence_root is not None:
        assert validated_artifacts is not None
        result = promote_profile_runs(
            repo_root,
            args.profile,
            manifest,
            evidence_root,
            initial_head,
            receipt,
            "sha256:" + preflight_digest,
            capture_started_ns,
            validated_artifacts,
            execution,
        )
        if result:
            return result
        try:
            capture_phase("post_commit_source")
            require_frozen_source(repo_root, initial_head)
        except RuntimeError as exc:
            capture_error(exc)
            print(f"ERROR: {exc}", file=sys.stderr)
            return 2
    if args.command in {"run", "compare"}:
        return 0
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
