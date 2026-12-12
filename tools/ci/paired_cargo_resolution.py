"""Reject cross-repository proofs resolving Quanta crates from another checkout.

Input is Cargo metadata with a resolve graph, not declared dependency paths.
This guard is execution preflight; its JSON is not a qualification receipt.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
import os
import secrets
import stat
import subprocess
import sys
import tempfile
from collections.abc import Callable, Iterator, Mapping, MutableMapping
from contextlib import ExitStack, contextmanager
from contextvars import ContextVar
from pathlib import Path
from typing import Any

if not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tools.benchmark.producer_execution import _held_python  # noqa: E402
from tools.ci.lint.handoff_validation import (  # noqa: E402
    _consume_repo_regular_file,
    _read_repo_regular_bytes,
)
from tools.ci.p11_attestation import SOCKET_ENV, remove_signing_agent  # noqa: E402

try:
    import tomllib
except ModuleNotFoundError:  # Python 3.10 compatibility, matching proof tooling.
    import tomli as tomllib


REQUIRED_QUANTA_PACKAGES = frozenset(
    {"quanta-index-contract", "quanta-index-ipc", "quanta-index-sdk"}
)
PAIRED_CONSUMER_FEATURES = {
    "quanta-runtime": "index-sdk-ingress",
    "quanta-runtime-retrieval-kernel": "index-sdk-ingress-surface",
    "quanta-sdk-runtime-executor": "ifx150-restart-recovery-test-support",
}
QBC_STATUS_MAX_BYTES = 4 * 1024 * 1024
QBC_METADATA_MAX_BYTES = 64 * 1024 * 1024
EXTERNAL_WORKSPACES_CONTRACT = Path("tools/ci/contracts/external-rust-workspaces-v1.toml")
EXTERNAL_WORKSPACES_BOOTSTRAP = Path("tools/ci/external_rust_workspace_bootstrap_v1.py")
# Runtime source imports of Semantica's verify-paths entry, including the
# source-identity module loaded a second time by explicit filename.
EXTERNAL_WORKSPACES_MODULES = (
    "tools/ci/source_snapshot_identity_v1.py",
    "tools/quanta-build-cli/native_clean_source_binding_v1.py",
    "tools/quanta-build-cli/profile_decommission_inventory_v1.py",
    "tools/quanta-build-cli/workspace_manifest_inventory_v1.py",
)
_SUPPLIER_PYTHON_FD: ContextVar[int | None] = ContextVar("supplier_python_fd", default=None)
_RUN_CAPTURED_SUPPLIER_BOOTSTRAP = """\
import base64
import importlib.machinery
import importlib.util
import json
import os
import sys

sys.argv = sys.argv[1:]
__file__ = sys.argv[0]
repo = os.path.dirname(os.path.dirname(os.path.dirname(__file__)))
captured = {
    os.path.join(repo, name): base64.b64decode(raw, validate=True)
    for name, raw in json.load(sys.stdin.buffer).items()
}
modules = {
    os.path.basename(path).removesuffix('.py'): path
    for path in captured if path != __file__
}
# -I -S supplies the interpreter's own paths. The bootstrap can retain its
# logical __file__ and sys.path setup without importing from that live tree.
stdlib_path = tuple(sys.path)
path_finder = importlib.machinery.PathFinder
file_spec = importlib.util.spec_from_file_location

class CapturedLoader:
    def __init__(self, path):
        self.path = path

    def create_module(self, spec):
        return None

    def exec_module(self, module):
        exec(compile(captured[self.path], self.path, 'exec'), module.__dict__)

def captured_file_spec(name, location=None, *, loader=None, submodule_search_locations=None):
    path = os.path.abspath(location) if location is not None else None
    if path in captured:
        return file_spec(name, path, loader=CapturedLoader(path))
    if path is not None and not any(
        path.startswith(root + os.sep) for root in stdlib_path
    ):
        raise ImportError(f'uncaptured supplier source: {path}')
    return file_spec(
        name, location, loader=loader, submodule_search_locations=submodule_search_locations
    )

class CapturedFinder:
    @staticmethod
    def find_spec(name, path=None, target=None):
        if name in modules:
            return captured_file_spec(name, modules[name])
        if path is None:
            path = stdlib_path
        else:
            path = [entry for entry in path if any(
                entry == root or entry.startswith(root + os.sep) for root in stdlib_path
            )]
        return path_finder.find_spec(name, path, target)

sys.meta_path[sys.meta_path.index(path_finder)] = CapturedFinder()
importlib.util.spec_from_file_location = captured_file_spec
exec(compile(captured[__file__], __file__, 'exec'))
"""


@contextmanager
def hold_supplier_python(fd: int | None) -> Iterator[None]:
    """Use an approved issuer's inherited interpreter for supplier checks."""
    if fd is None:
        yield
        return
    _held_python(fd)
    token = _SUPPLIER_PYTHON_FD.set(fd)
    try:
        yield
    finally:
        _SUPPLIER_PYTHON_FD.reset(token)


def _raw_exit_acceptable(value: Any) -> bool:
    # Auxiliary metadata omits raw exit when it equals the effective status.
    # Absence cannot qualify a test; this path only consumes Cargo resolver JSON.
    return value is None or (type(value) is int and value == 0)


def _unsigned_environment() -> dict[str, str]:
    environment = os.environ.copy()
    remove_signing_agent(environment, environment.pop(SOCKET_ENV, None))
    return environment


@contextmanager
def source_python_environment(environment: MutableMapping[str, str]) -> Iterator[str]:
    """Isolate source-backed imports and shell startup for proof children."""
    removed = (
        "BASH_ENV",
        "ENV",
        "PYTHONHOME",
        "PYTHONPATH",
        "PYTHONUSERBASE",
        "PYTHONSTARTUP",
        "PYTHONINSPECT",
    )
    controlled = {"PYTHONDONTWRITEBYTECODE": "1", "PYTHONNOUSERSITE": "1"}
    keys = (*removed, *controlled, "PYTHONPYCACHEPREFIX")
    previous = {key: environment.get(key) for key in keys}
    with tempfile.TemporaryDirectory(prefix="paired-r5-python-") as directory:
        for key in removed:
            environment.pop(key, None)
        environment.update(controlled, PYTHONPYCACHEPREFIX=directory)
        try:
            yield directory
        finally:
            for key, value in previous.items():
                if value is None:
                    environment.pop(key, None)
                else:
                    environment[key] = value


def frozen_source_head(root: Path) -> str:
    """Admit a physical checkout before running any of its QBC code."""
    environment = _unsigned_environment()
    local_env = subprocess.check_output(
        ["git", "rev-parse", "--local-env-vars"],
        env=environment,
        text=True,
    )
    if any(
        name in environment
        for name in (*local_env.splitlines(), "GIT_NAMESPACE")
        if name
        not in {
            "GIT_CONFIG",
            "GIT_CONFIG_COUNT",
            "GIT_CONFIG_PARAMETERS",
            "GIT_NO_REPLACE_OBJECTS",
        }
    ):
        raise ValueError(f"paired proof refuses an overridden Git repository environment: {root}")
    git = [
        "git",
        "--no-replace-objects",
        "--no-optional-locks",
        "-c",
        "core.fsmonitor=false",
        "-C",
        str(root),
    ]
    identity = subprocess.check_output(
        [*git, "rev-parse", "--show-toplevel", "--verify", "HEAD^{commit}"],
        env=environment,
        text=True,
    )
    actual_root, _, head = identity.rstrip("\n").rpartition("\n")
    if actual_root != str(root) or len(head) != 40:
        raise ValueError(f"paired proof requires the checkout root: {root}")
    dirty = subprocess.check_output(
        [*git, "status", "--porcelain=v1", "--untracked-files=all", "--ignore-submodules=none"],
        env=environment,
    )
    if dirty:
        raise ValueError(f"QBC resolver preflight requires a clean source: {root}")
    index = subprocess.check_output([*git, "ls-files", "-v", "-z"], env=environment)
    if any(entry[:1] == b"S" or entry[:1].islower() for entry in index.split(b"\0")):
        raise ValueError(f"paired proof refuses hidden Git index entries: {root}")
    return head


def _bound_inputs(quanta_root: Path, paired_root: Path, consumer: str) -> dict[str, str]:
    paths = {
        "quanta_workspace": quanta_root / "Cargo.toml",
        "paired_workspace": paired_root / "packages/analysis/quanta-v2/Cargo.toml",
        "paired_lock": paired_root / "packages/analysis/quanta-v2/Cargo.lock",
        "consumer": paired_root / f"packages/analysis/quanta-v2/crates/{consumer}/Cargo.toml",
    }
    for name in REQUIRED_QUANTA_PACKAGES:
        paths[name] = quanta_root / "crates" / name / "Cargo.toml"
    return {name: _digest(path.resolve(strict=True)) for name, path in paths.items()}


def _read_bounded_regular(path: Path) -> tuple[bytes, tuple[int, ...]]:
    if path.resolve(strict=True) != path:
        raise ValueError("QBC metadata output path contains an alias")
    descriptor = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC | os.O_NONBLOCK)
    with os.fdopen(descriptor, "rb") as handle:
        before = os.fstat(handle.fileno())
        if (
            not stat.S_ISREG(before.st_mode)
            or before.st_nlink != 1
            or before.st_size <= 0
            or before.st_size > QBC_METADATA_MAX_BYTES
        ):
            raise ValueError("QBC metadata output is not a bounded regular file")
        content = handle.read(QBC_METADATA_MAX_BYTES + 1)
        after = os.fstat(handle.fileno())

    def identity(value: os.stat_result) -> tuple[int, ...]:
        return (value.st_dev, value.st_ino, value.st_size, value.st_mtime_ns, value.st_ctime_ns)

    if identity(before) != identity(after) or len(content) != before.st_size:
        raise ValueError("QBC metadata output changed during read")
    return content, identity(after)


def _status(
    source: Path, lane: str, environment: dict[str, str]
) -> tuple[dict[str, Any], dict[str, Any]]:
    result = subprocess.run(
        [
            str(source / "scripts/quanta-build-cli"),
            "status",
            "--lane",
            lane,
            "--observational",
            "--json",
        ],
        cwd=source,
        env=environment,
        capture_output=True,
        check=False,
    )
    if result.returncode != 0:
        raise ValueError(f"QBC observational status failed: exit {result.returncode}")
    if not result.stdout or len(result.stdout) > QBC_STATUS_MAX_BYTES:
        raise ValueError("QBC observational status has no bounded JSON output")
    try:
        payload = json.loads(result.stdout, object_pairs_hook=_unique_json)
    except (ValueError, UnicodeDecodeError) as error:
        raise ValueError(f"QBC observational status parse failed: {error}") from error
    if (
        not isinstance(payload, dict)
        or payload.get("observational_v1") is not True
        or payload.get("execution_root") != str(source)
        or not isinstance(payload.get("lanes"), list)
        or len(payload["lanes"]) != 1
    ):
        raise ValueError("QBC observational status belongs to another source or lane")
    item = payload["lanes"][0]
    if (
        not isinstance(item, dict)
        or item.get("lane") != lane
        or item.get("execution_root") != str(source)
    ):
        raise ValueError("QBC observational status lane identity changed")
    if item.get("registered") is not True:
        raise ValueError(f"QBC lane registration missing: {lane}")
    return payload, item


def resolve_from_qbc(
    *, quanta_root: Path, paired_root: Path, consumer: str, feature: str, lane: str
) -> dict[str, Any]:
    """Consume this auxiliary QBC run's stdout as resolver preflight only.

    This does not turn metadata into Rust qualification or override QBC's
    effective exit code. Metadata has no immutable verification-result receipt;
    the own lane's mutable output must remain stable across both status reads.
    """
    quanta_root = quanta_root.resolve(strict=True)
    paired_root = paired_root.resolve(strict=True)
    if not lane or "/" in lane or lane in {".", ".."}:
        raise ValueError("QBC resolver lane is invalid")
    environment = _unsigned_environment()
    environment["CODEGRAPH_PERSONA"] = "agent"
    environment["GIT_NO_REPLACE_OBJECTS"] = "1"
    with source_python_environment(environment):
        roots = {root: frozen_source_head(root) for root in (quanta_root, paired_root)}
        with hold_path_suppliers(quanta_root, paired_root, environment) as (suppliers, read_gqlang):
            return _resolve_with_qbc(
                quanta_root,
                paired_root,
                consumer,
                feature,
                lane,
                environment,
                roots=roots,
                suppliers=suppliers,
                read_gqlang=read_gqlang,
            )


def _resolve_with_qbc(
    quanta_root: Path,
    paired_root: Path,
    consumer: str,
    feature: str,
    lane: str,
    environment: dict[str, str],
    *,
    roots: dict[Path, str],
    suppliers: dict,
    read_gqlang: Callable[[Path], bytes],
) -> dict[str, Any]:
    inputs = _bound_inputs(quanta_root, paired_root, consumer)
    before, prior = _status(paired_root, lane, environment)
    prior_id = (prior.get("receipt") or {}).get("last_run_id_v1")
    command = [
        "cargo",
        "metadata",
        "--locked",
        "--format-version",
        "1",
        "--no-default-features",
        "--manifest-path",
        f"packages/analysis/quanta-v2/crates/{consumer}/Cargo.toml",
        "--features",
        feature,
    ]
    nonce = secrets.token_hex(16)
    result = subprocess.run(
        [
            str(paired_root / "scripts/quanta-build-cli"),
            "cargo",
            "--lane",
            lane,
            "--meta",
            f"paired_r5_resolution_nonce={nonce}",
            "--",
            *command[1:],
        ],
        cwd=paired_root,
        env=environment,
        capture_output=True,
        check=False,
    )
    if result.returncode != 0:
        raise ValueError(f"QBC cargo metadata refused: effective exit {result.returncode}")
    after, current = _status(paired_root, lane, environment)
    receipt = current.get("receipt")
    meta = current.get("meta")
    if not isinstance(receipt, dict) or not isinstance(meta, dict):
        raise ValueError("QBC metadata run has no observed receipt/meta")
    run_id = receipt.get("last_run_id_v1")
    if (
        not isinstance(run_id, str)
        or not run_id
        or run_id == prior_id
        or receipt.get("run_state") != "finished"
        or receipt.get("command") != command
        or receipt.get("command_cwd_v1") != str(paired_root)
        or type(receipt.get("last_exit_code")) is not int
        or receipt["last_exit_code"] != 0
        or not _raw_exit_acceptable(receipt.get("command_exit_code_v1"))
        or (meta.get("user_meta") or {}).get("paired_r5_resolution_nonce") != nonce
        or (meta.get("command_context") or {}).get("last_run_id_v1") != run_id
    ):
        raise ValueError("QBC metadata run is stale, failed, or belongs to another invocation")
    if before.get("state_root") != after.get("state_root") or before.get(
        "execution_root_key"
    ) != after.get("execution_root_key"):
        raise ValueError("QBC metadata state namespace changed")
    state_root = Path(str(after["state_root"])).resolve(strict=True)
    key = after["execution_root_key"]
    lane_key = current.get("lane_key")
    if any(
        not isinstance(token, str) or not token or token in {".", ".."} or "/" in token
        for token in (key, lane_key, run_id)
    ):
        raise ValueError("QBC metadata run locator is invalid")
    stdout_path = (
        state_root
        / "execution-roots"
        / key
        / "lanes"
        / lane_key
        / "last-completed-run"
        / "stdout.log"
    )
    if receipt.get("last_stdout_path_v1") != str(stdout_path):
        raise ValueError("QBC metadata stdout path differs from own lane")
    try:
        output, identity = _read_bounded_regular(stdout_path)
    except OSError as error:
        raise ValueError(f"QBC metadata output is unavailable: {error}") from error
    try:
        metadata = json.loads(output, object_pairs_hook=_unique_json)
    except (ValueError, UnicodeDecodeError) as error:
        raise ValueError(f"Cargo metadata output parse failed: {error}") from error
    validated = validate_resolution(
        metadata,
        quanta_root=quanta_root,
        paired_root=paired_root,
        consumer=consumer,
        gqlang_root=suppliers["gqlang_root"],
        gqlang_manifests=suppliers["gqlang_manifests"],
        read_gqlang=read_gqlang,
    )
    try:
        repeated_output, repeated_identity = _read_bounded_regular(stdout_path)
    except OSError as error:
        raise ValueError(f"QBC metadata output disappeared: {error}") from error
    final, latest = _status(paired_root, lane, environment)
    latest_receipt = latest.get("receipt") or {}
    latest_meta = latest.get("meta") or {}
    if (
        output != repeated_output
        or identity != repeated_identity
        or final.get("state_root") != after.get("state_root")
        or final.get("execution_root_key") != after.get("execution_root_key")
        or latest.get("lane_key") != lane_key
        or any(
            latest_receipt.get(field) != receipt.get(field)
            for field in (
                "last_run_id_v1",
                "run_state",
                "command",
                "command_cwd_v1",
                "last_exit_code",
                "command_exit_code_v1",
                "last_stdout_path_v1",
            )
        )
        or (latest_meta.get("user_meta") or {}).get("paired_r5_resolution_nonce") != nonce
        or (latest_meta.get("command_context") or {}).get("last_run_id_v1") != run_id
    ):
        raise ValueError("QBC metadata owner or output changed during resolver preflight")
    if any(frozen_source_head(root) != head for root, head in roots.items()):
        raise ValueError("source HEAD changed during QBC resolver preflight")
    if _bound_inputs(quanta_root, paired_root, consumer) != inputs:
        raise ValueError("resolver manifests or nested lock changed during QBC preflight")
    if verify_path_suppliers(quanta_root, paired_root, environment) != suppliers:
        raise ValueError("external path suppliers changed during QBC resolver preflight")
    return {**validated, "external_path_pins": suppliers["receipt"]}


def _committed_supplier_inputs(paired_root: Path, paired_fd: int) -> tuple[bytes, bytes]:
    from tools.ci.proof_run_source import _source_checker

    head = frozen_source_head(paired_root)
    bootstrap = EXTERNAL_WORKSPACES_BOOTSTRAP.as_posix()
    contract = EXTERNAL_WORKSPACES_CONTRACT.as_posix()
    committed = _source_checker().committed_source_files(
        paired_root, head, (bootstrap, contract, *EXTERNAL_WORKSPACES_MODULES)
    )
    for name, raw in committed.items():
        if (
            _read_repo_regular_bytes(
                paired_root, name, label="paired supplier source", root_fd=paired_fd
            )
            != raw
        ):
            raise ValueError(f"paired supplier source differs from its committed bytes: {name}")
    raw_contract = committed.pop(contract)
    captured_sources = {
        name: base64.b64encode(raw).decode("ascii") for name, raw in committed.items()
    }
    return json.dumps(captured_sources).encode("ascii"), raw_contract


def _require_supplier_directory(locator: Path, root: Path, root_fd: int) -> None:
    if locator.resolve(strict=True) != root or not os.path.samestat(
        root.lstat(), os.fstat(root_fd)
    ):
        raise ValueError("admitted GQLang supplier root changed during resolution")


def _read_gqlang_manifest(root: Path, path: Path, root_fd: int) -> bytes:
    def read(handle):
        raw = handle.read()
        if not os.path.samestat(path.lstat(), os.fstat(handle.fileno())):
            raise ValueError("admitted GQLang manifest changed during resolution")
        return raw

    return _consume_repo_regular_file(
        root,
        path.relative_to(root).as_posix(),
        label="admitted GQLang manifest",
        consume=read,
        root_fd=root_fd,
    )


def verify_path_suppliers(
    quanta_root: Path, paired_root: Path, environment: dict[str, str] | None = None
) -> dict:
    with hold_path_suppliers(quanta_root, paired_root, environment) as (suppliers, _):
        return suppliers


@contextmanager
def hold_path_suppliers(
    quanta_root: Path, paired_root: Path, environment: dict[str, str] | None = None
) -> Iterator[tuple[dict, Callable[[Path], bytes]]]:
    """Consume Semantica's path-workspace pin authority with the signer absent."""
    bootstrap = paired_root / EXTERNAL_WORKSPACES_BOOTSTRAP
    child_environment = os.environ.copy() if environment is None else environment.copy()
    remove_signing_agent(child_environment, child_environment.pop(SOCKET_ENV, None))
    with ExitStack() as custody, source_python_environment(child_environment) as cache_prefix:
        paired_fd = os.open(paired_root, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        custody.callback(os.close, paired_fd)

        def require_paired_checkout() -> None:
            if not os.path.samestat(paired_root.lstat(), os.fstat(paired_fd)):
                raise ValueError("paired Semantica supplier root changed during resolution")

        fd = _SUPPLIER_PYTHON_FD.get()
        startup = ["-I", "-B"]
        executable = {}
        command = [str(bootstrap), "verify-paths"]
        source = None
        if fd is not None:
            startup.insert(1, "-S")
            executable = {"executable": _held_python(fd), "pass_fds": (fd,)}
            source, contract = _committed_supplier_inputs(paired_root, paired_fd)
            command = ["-c", _RUN_CAPTURED_SUPPLIER_BOOTSTRAP, *command]
        else:
            contract = _read_repo_regular_bytes(
                paired_root,
                EXTERNAL_WORKSPACES_CONTRACT.as_posix(),
                label="paired supplier contract",
                root_fd=paired_fd,
            )
        directory = tomllib.loads(contract.decode("utf-8"))["workspaces"]["gqlang_v2"][
            "checkout_directory"
        ]
        if (
            not isinstance(directory, str)
            or directory in {"", ".", ".."}
            or Path(directory).name != directory
        ):
            raise ValueError("paired supplier contract names an invalid GQLang checkout directory")
        locator = paired_root.parent / directory
        gqlang_root = locator.resolve(strict=True)
        gqlang_fd = os.open(gqlang_root, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        custody.callback(os.close, gqlang_fd)
        require_paired_checkout()
        _require_supplier_directory(locator, gqlang_root, gqlang_fd)
        # Isolated Python ignores PYTHONPYCACHEPREFIX in the child environment.
        result = subprocess.run(
            [
                sys.executable,
                *startup,
                "-X",
                f"pycache_prefix={cache_prefix}",
                *command,
            ],
            cwd=paired_root,
            env=child_environment,
            input=source,
            capture_output=True,
            check=False,
            timeout=120,
            **executable,
        )
        require_paired_checkout()
        suppliers, admitted_digests = _consume_supplier_receipt(
            result, quanta_root, paired_root, locator, gqlang_root, gqlang_fd, contract
        )
        transitive_digests: dict[str, str] = {}

        def read_gqlang(path: Path) -> bytes:
            raw = _read_gqlang_manifest(gqlang_root, path, gqlang_fd)
            digest = hashlib.sha256(raw).hexdigest()
            if path in admitted_digests:
                expected = admitted_digests[path]
            else:
                relative = path.relative_to(gqlang_root).as_posix()
                expected = transitive_digests.setdefault(relative, digest)
            if digest != expected:
                raise ValueError("admitted GQLang manifest changed during resolution")
            return raw

        yield suppliers, read_gqlang
        _require_supplier_directory(locator, gqlang_root, gqlang_fd)
        if transitive_digests:
            from tools.ci.proof_run_source import _source_checker

            # S lists its direct bindings in the receipt; transitive G path
            # dependencies still belong to the same committed source.
            revision = suppliers["receipt"]["workspaces"]["gqlang_v2"]["revision"]
            committed = _source_checker().committed_source_files(
                gqlang_root, revision, transitive_digests
            )
            for path, expected in transitive_digests.items():
                if hashlib.sha256(committed[path]).hexdigest() != expected:
                    raise ValueError(
                        f"GQLang package manifest differs from the supplier commit: {path}"
                    )
            _require_supplier_directory(locator, gqlang_root, gqlang_fd)
        require_paired_checkout()


def _consume_supplier_receipt(
    result: subprocess.CompletedProcess[bytes],
    quanta_root: Path,
    paired_root: Path,
    locator: Path,
    gqlang_root: Path,
    gqlang_fd: int,
    contract: bytes,
) -> tuple[dict, dict[Path, str]]:
    if result.returncode:
        raise ValueError(
            f"paired path supplier admission refused: {result.stderr.decode(errors='replace').strip()}"
        )
    payload = json.loads(result.stdout, object_pairs_hook=_unique_json)
    if (
        not isinstance(payload, dict)
        or payload.get("schema") != "external-rust-workspace-receipt.v1"
    ):
        raise ValueError("paired path supplier admission returned an unknown receipt")
    if payload.get("contract_digest") != hashlib.sha256(contract).hexdigest():
        raise ValueError("paired supplier receipt differs from the expected workspace contract")
    roots = payload["checkout_roots"]
    if set(roots) != {"index", "gqlang_v2"} or set(payload["workspaces"]) != set(roots):
        raise ValueError("paired path supplier admission has incomplete Q/G custody")
    if (
        Path(roots["index"]) != quanta_root
        or Path(roots["gqlang_v2"]) != gqlang_root
        or gqlang_root == paired_root
        or gqlang_root == quanta_root
    ):
        raise ValueError("paired path supplier admission names another physical checkout")
    _require_supplier_directory(locator, gqlang_root, gqlang_fd)
    gqlang_manifests = {}
    admitted_digests = {}
    for relative, digest in payload["workspaces"]["gqlang_v2"]["manifests"].items():
        path = (gqlang_root / relative).resolve(strict=True)
        if not path.is_relative_to(gqlang_root):
            raise ValueError("admitted GQLang manifest changed during resolution")
        raw = _read_gqlang_manifest(gqlang_root, path, gqlang_fd)
        if hashlib.sha256(raw).hexdigest() != digest:
            raise ValueError("admitted GQLang manifest changed during resolution")
        name = tomllib.loads(raw.decode("utf-8"))["package"]["name"]
        if name in gqlang_manifests:
            raise ValueError("paired path supplier admission names ambiguous GQLang manifests")
        gqlang_manifests[name] = path
        admitted_digests[path] = digest
    _require_supplier_directory(locator, gqlang_root, gqlang_fd)
    return {
        "gqlang_root": gqlang_root,
        "gqlang_manifests": gqlang_manifests,
        "receipt": {
            "contract_digest": payload["contract_digest"],
            "source_manifest_digest": payload["source_manifest_digest"],
            "workspaces": payload["workspaces"],
        },
    }, admitted_digests


def _unique_json(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    result: dict[str, Any] = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate JSON key: {key}")
        result[key] = value
    return result


def _digest(path: Path) -> str:
    return "sha256:" + hashlib.sha256(path.read_bytes()).hexdigest()


def _path(value: Any, label: str) -> Path:
    if not isinstance(value, str) or not value or not Path(value).is_absolute():
        raise ValueError(f"{label} must be an absolute path")
    return Path(value).resolve(strict=True)


def _resolved_path_package(
    package: dict,
    node: dict,
    path: Path,
    root: Path,
    *,
    read_manifest: Callable[[Path], bytes] | None = None,
) -> dict:
    version, features = package.get("version"), node.get("features")
    if not isinstance(version, str) or not version:
        raise ValueError("Cargo package version is missing")
    if (
        not isinstance(features, list)
        or any(not isinstance(feature, str) for feature in features)
        or len(set(features)) != len(features)
    ):
        raise ValueError("malformed resolved path package features")
    digest = (
        "sha256:" + hashlib.sha256(read_manifest(path)).hexdigest()
        if read_manifest is not None
        else _digest(path)
    )
    return {
        "name": package["name"],
        "version": version,
        "manifest": path.relative_to(root).as_posix(),
        "manifest_sha256": digest,
        "features": sorted(features),
    }


def validate_resolution(
    metadata: Any,
    *,
    quanta_root: Path,
    paired_root: Path,
    consumer: str,
    gqlang_root: Path | None = None,
    gqlang_manifests: Mapping[str, Path] | None = None,
    read_gqlang: Callable[[Path], bytes] | None = None,
) -> dict[str, Any]:
    """Return stable relative identities only after validating actual resolution."""

    quanta_root = quanta_root.resolve(strict=True)
    paired_root = paired_root.resolve(strict=True)
    if (
        not isinstance(metadata, dict)
        or type(metadata.get("version")) is not int
        or metadata["version"] != 1
    ):
        raise ValueError("Cargo metadata format version 1 is required")
    workspace = _path(metadata.get("workspace_root"), "workspace root")
    expected_workspace = paired_root / "packages/analysis/quanta-v2"
    if not workspace.is_relative_to(paired_root):
        raise ValueError("Cargo workspace escapes the paired checkout")
    if workspace != expected_workspace.resolve(strict=True):
        raise ValueError("Cargo resolver belongs to another paired workspace")
    lock = workspace / "Cargo.lock"
    lock = lock.resolve(strict=True)
    if lock.parent != workspace:
        raise ValueError("Cargo resolver lock escapes its workspace")

    packages_raw = metadata.get("packages")
    resolve = metadata.get("resolve")
    if not isinstance(packages_raw, list) or not packages_raw:
        raise ValueError("Cargo package inventory is missing")
    if not isinstance(resolve, dict) or not isinstance(resolve.get("nodes"), list):
        raise ValueError("Cargo resolve graph is required (do not use --no-deps)")
    packages: dict[str, dict[str, Any]] = {}
    for package in packages_raw:
        if not isinstance(package, dict) or not isinstance(package.get("id"), str):
            raise ValueError("malformed Cargo package")
        identity = package["id"]
        if identity in packages:
            raise ValueError("duplicate Cargo package identity")
        packages[identity] = package
    nodes: dict[str, dict[str, Any]] = {}
    for node in resolve["nodes"]:
        if not isinstance(node, dict) or node.get("id") not in packages:
            raise ValueError("unknown Cargo resolve node")
        if node["id"] in nodes:
            raise ValueError("duplicate Cargo resolve node")
        dependencies = node.get("dependencies")
        if (
            not isinstance(dependencies, list)
            or any(
                not isinstance(identity, str) or identity not in packages
                for identity in dependencies
            )
            or len(set(dependencies)) != len(dependencies)
        ):
            raise ValueError("malformed Cargo dependency edge")
        nodes[node["id"]] = node
    roots = [identity for identity, package in packages.items() if package.get("name") == consumer]
    if len(roots) != 1:
        raise ValueError("selected consumer must resolve exactly once")
    consumer_manifest = _path(packages[roots[0]].get("manifest_path"), "consumer manifest")
    if not consumer_manifest.is_relative_to(workspace):
        raise ValueError("selected consumer escapes the paired workspace")
    expected_consumer = workspace / "crates" / consumer / "Cargo.toml"
    if consumer_manifest != expected_consumer.resolve(strict=True):
        raise ValueError("selected consumer comes from another checkout")
    reachable: set[str] = set()
    pending = roots.copy()
    while pending:
        identity = pending.pop()
        if identity in reachable:
            continue
        if identity not in nodes:
            raise ValueError("reachable Cargo dependency lacks a resolve node")
        reachable.add(identity)
        pending.extend(nodes[identity]["dependencies"])
    required_feature = PAIRED_CONSUMER_FEATURES.get(consumer)
    consumer_features = nodes[roots[0]].get("features")
    if (
        required_feature is None
        or not isinstance(consumer_features, list)
        or any(not isinstance(feature, str) for feature in consumer_features)
        or len(set(consumer_features)) != len(consumer_features)
        or required_feature not in consumer_features
    ):
        raise ValueError("selected consumer feature profile is not enabled")

    # Derive the expected manifest owners from this workspace, not from a
    # second hard-coded package-to-path registry or a sibling-directory guess.
    workspace_manifest = quanta_root / "Cargo.toml"
    workspace_config = tomllib.loads(workspace_manifest.read_text())
    expected: dict[str, Path] = {}
    for member in workspace_config["workspace"]["members"]:
        manifest = (quanta_root / member / "Cargo.toml").resolve(strict=True)
        if not manifest.is_relative_to(quanta_root):
            raise ValueError("Quanta workspace member escapes the expected checkout")
        config = tomllib.loads(manifest.read_text())
        name = config["package"]["name"]
        if name in expected:
            raise ValueError("duplicate expected Quanta workspace package")
        expected[name] = manifest
    resolved_packages: list[dict[str, Any]] = []
    gqlang_packages: list[dict[str, Any]] = []
    seen_names: set[str] = set()
    gqlang_manifests = gqlang_manifests or {}
    for identity in sorted(reachable):
        package = packages[identity]
        name = package.get("name")
        if not isinstance(name, str):
            raise ValueError("Cargo package name is missing")
        if name in gqlang_manifests:
            if (
                "source" not in package
                or package["source"] is not None
                or _path(package.get("manifest_path"), "GQLang dependency manifest")
                != gqlang_manifests[name]
            ):
                raise ValueError(
                    f"resolved GQLang dependency differs from the admitted manifest: {name}"
                )
        if name not in expected and not name.startswith("quanta-index-"):
            if package.get("source") is None:
                manifest = _path(
                    package.get("manifest_path"), "reachable Cargo dependency manifest"
                )
                if gqlang_root is not None and manifest.is_relative_to(gqlang_root):
                    gqlang_packages.append(
                        _resolved_path_package(
                            package,
                            nodes[identity],
                            manifest,
                            gqlang_root,
                            read_manifest=read_gqlang,
                        )
                    )
                elif not manifest.is_relative_to(paired_root):
                    raise ValueError(
                        f"resolved dependency belongs to an unadmitted path workspace: {name}"
                    )
            continue
        if name in seen_names or name not in expected:
            raise ValueError(f"ambiguous or unknown resolved Quanta package: {name}")
        seen_names.add(name)
        manifest = _path(package.get("manifest_path"), "Quanta dependency manifest")
        if "source" not in package or package["source"] is not None or manifest != expected[name]:
            raise ValueError(f"resolved Quanta dependency belongs to another source: {name}")
        resolved_packages.append(
            _resolved_path_package(package, nodes[identity], manifest, quanta_root)
        )
    if not REQUIRED_QUANTA_PACKAGES.issubset(seen_names):
        raise ValueError(
            "selected feature profile does not resolve all required Quanta dependencies"
        )
    return {
        "version": 1,
        "consumer": consumer,
        "consumer_features": sorted(consumer_features),
        "workspace": workspace.relative_to(paired_root).as_posix(),
        "dependency_lock": {
            "path": lock.relative_to(paired_root).as_posix(),
            "sha256": _digest(lock),
        },
        "quanta_workspace_manifest_sha256": _digest(workspace_manifest),
        "packages": sorted(resolved_packages, key=lambda item: item["name"]),
        **({"gqlang_packages": gqlang_packages} if gqlang_root is not None else {}),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--quanta-root", type=Path, required=True)
    parser.add_argument("--paired-root", type=Path, required=True)
    parser.add_argument("--consumer", choices=PAIRED_CONSUMER_FEATURES, required=True)
    parser.add_argument(
        "--qbc-lane", help="registered QBC lane for source-bound metadata preflight"
    )
    parser.add_argument("--feature", help="exact selected Cargo feature profile")
    args = parser.parse_args()
    try:
        if args.qbc_lane:
            if not args.feature:
                raise ValueError("QBC resolver requires an explicit selected feature profile")
            result = resolve_from_qbc(
                quanta_root=args.quanta_root,
                paired_root=args.paired_root,
                consumer=args.consumer,
                feature=args.feature,
                lane=args.qbc_lane,
            )
        else:
            metadata = json.load(sys.stdin, object_pairs_hook=_unique_json)
            quanta_root = args.quanta_root.resolve(strict=True)
            paired_root = args.paired_root.resolve(strict=True)
            has_path_pin_contract = (paired_root / EXTERNAL_WORKSPACES_CONTRACT).is_file()
            with ExitStack() as custody:
                suppliers, read_gqlang = (
                    custody.enter_context(hold_path_suppliers(quanta_root, paired_root))
                    if has_path_pin_contract
                    else (None, None)
                )
                result = validate_resolution(
                    metadata,
                    quanta_root=quanta_root,
                    paired_root=paired_root,
                    consumer=args.consumer,
                    gqlang_root=suppliers["gqlang_root"] if suppliers else None,
                    gqlang_manifests=suppliers["gqlang_manifests"] if suppliers else None,
                    read_gqlang=read_gqlang,
                )
                if suppliers:
                    result["external_path_pins"] = suppliers["receipt"]
    except (ValueError, OSError, KeyError, TypeError, subprocess.SubprocessError) as error:
        print(f"paired Cargo dependency resolution refused: {error}", file=sys.stderr)
        return 1
    print(json.dumps(result, sort_keys=True, separators=(",", ":")))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
