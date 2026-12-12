"""SEP-21 handoff Git/archive validation and fixed product-chain policy.

The leaf owns one handoff interpretation for the standalone CLI. It takes
the proof checker as an injected dependency and never imports it back.
"""

from __future__ import annotations

import hashlib
import os
import secrets
import stat
import subprocess
import sys
from collections.abc import Callable, Iterator, Sequence
from contextlib import ExitStack, contextmanager, suppress
from dataclasses import dataclass, field
from pathlib import Path
from types import ModuleType
from typing import Any, BinaryIO, TypeVar

try:
    import tomllib
except ModuleNotFoundError:  # pragma: no cover - Python 3.10 compatibility
    import tomli as tomllib


ROOT = Path(__file__).resolve().parents[3]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
from tools.ci.proof_json import parse_proof_json  # noqa: E402

SCHEMA_PATH = ROOT / "tools/ci/lane-handoff.schema.json"
PROOF_REGISTRY_PATH = ROOT / "tools/ci/proof-authority.toml"


# Historical SEP-21 handoff authority. P02A/P02I remain here so recorded
# handoffs are checked against the proof registry committed at result_sha;
# they are not current release dependencies after RepoMap retirement. The
# single-handoff CLI and historical chain checker share this one table.
HANDOFF_POLICIES: dict[str, dict[str, Any]] = {
    "P00": {"ticket": "S21-00+S21-13A", "required": ["p00-authority-freeze"]},
    "P01": {"ticket": "S21-01", "required": ["p01-canonical-identity"]},
    "P02A": {"ticket": "S21-03", "required": ["p02a-repomap-compiler"]},
    "P02B": {"ticket": "S21-04", "required": ["p02b-operation-journal"]},
    "P02I": {
        "ticket": "S21-03+S21-04",
        "required": ["p02a-repomap-compiler", "p02b-operation-journal"],
    },
    "P03": {
        "ticket": "S21-01+S21-02",
        "required": ["p03-candidate-activation-owner"],
        "release": ["p03-candidate-activation"],
    },
    "P04": {
        "ticket": "S21-05",
        "required": ["p04-read-view-lifetime-owner"],
        "release": ["p04-read-view-lifetime"],
    },
    "P05": {
        "ticket": "S21-06",
        "required": ["p05-query-truth-owner"],
        "release": ["p05-query-truth"],
    },
    "P06": {
        "ticket": "S21-07",
        "required": ["p06-sdk-binding-owner"],
        "release": ["p06-sdk-binding"],
    },
    "P07": {
        "ticket": "S21-08",
        "required": ["p07-provider-boundary-owner"],
        "release": ["p07-provider-boundary"],
    },
    "P08": {
        "ticket": "S21-09",
        "required": ["p08-runtime-supervisor-owner"],
        "release": ["p08-runtime-supervisor"],
    },
    "P09": {
        "ticket": "S21-10",
        "required": ["p09-control-readiness-owner"],
        "release": ["p09-control-readiness"],
    },
    "P10": {
        "ticket": "S21-11",
        "required": ["p10-state-migration-owner"],
        "release": ["p10-state-migration"],
    },
    "P11": {
        "ticket": "S21-12",
        "required": ["p11-cross-repo-cutover"],
        "release": ["p11-deployment", "p11-activation", "p11-rollback"],
    },
    "P12A": {
        "ticket": "S21-13",
        "required": ["p12a-proof-infrastructure"],
    },
}

PRODUCT_LANES: tuple[str, ...] = tuple(HANDOFF_POLICIES)[:-1]
RECORDED_OWNER_STATES = frozenset(("OWNER_PROOF_GREEN", "RELEASE_PROOF_PENDING"))


def validate_product_handoff_chain(handoffs: Sequence[dict[str, Any]]) -> list[str]:
    """Reject missing/reordered lanes and broken immediate source-history edges.

    P02A and P02B both fork from P01. P02I may start at the common base or
    either branch tip, but its integration receipt must name both branch tips;
    the single-handoff validator separately proves the applied commits.
    """
    lanes = [item.get("lane") for item in handoffs]
    if lanes != list(PRODUCT_LANES):
        return [f"product handoff lanes differ from fixed order: expected {list(PRODUCT_LANES)}"]

    by_lane = dict(zip(PRODUCT_LANES, handoffs))
    errors: list[str] = []
    for lane, item in by_lane.items():
        if item.get("status") not in RECORDED_OWNER_STATES:
            errors.append(f"{lane} has no recorded owner-proof handoff")

    def edge(predecessor: str, successor: str) -> None:
        if by_lane[successor].get("base_sha") != by_lane[predecessor].get("result_sha"):
            errors.append(f"{successor} base_sha differs from {predecessor} result_sha")

    edge("P00", "P01")
    edge("P01", "P02A")
    edge("P01", "P02B")

    join = by_lane["P02I"]
    accepted_bases = {by_lane[lane].get("result_sha") for lane in ("P01", "P02A", "P02B")}
    if join.get("base_sha") not in accepted_bases:
        errors.append("P02I base_sha is not the common base or either branch tip")
    integration = join.get("integration_commits")
    if (
        not isinstance(integration, list)
        or len(integration) != 2
        or not all(isinstance(item, dict) for item in integration)
        or [item.get("lane") for item in integration] != ["P02A", "P02B"]
    ):
        errors.append("P02I integration_commits must name P02A then P02B")
    else:
        for lane, item in zip(("P02A", "P02B"), integration):
            if item.get("original_sha") != by_lane[lane].get("result_sha"):
                errors.append(f"P02I {lane} original_sha differs from {lane} result_sha")

    edge("P02I", "P03")
    for predecessor, successor in zip(PRODUCT_LANES[5:-1], PRODUCT_LANES[6:]):
        edge(predecessor, successor)
    return errors


_ReadResult = TypeVar("_ReadResult")


def _consume_repo_regular_file(
    root: Path,
    value: str,
    *,
    label: str,
    consume: Callable[[BinaryIO], _ReadResult],
    root_fd: int | None = None,
) -> _ReadResult:
    """Consume one complete repo-relative file from a no-follow descriptor walk."""

    path = _repo_path(root, value, label=label)
    parts = Path(value).parts
    directory_fd = (
        os.open(root, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        if root_fd is None
        else os.dup(root_fd)
    )
    try:
        if root_fd is not None and not os.path.samestat(root.lstat(), os.fstat(directory_fd)):
            raise ValueError(f"{label} root changed before descriptor consumption: {root}")
        for part in parts[:-1]:
            next_fd = os.open(
                part,
                os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW,
                dir_fd=directory_fd,
            )
            os.close(directory_fd)
            directory_fd = next_fd
        file_fd = os.open(
            parts[-1],
            os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK,
            dir_fd=directory_fd,
        )
        with os.fdopen(file_fd, "rb") as handle:
            before = os.fstat(handle.fileno())
            if not stat.S_ISREG(before.st_mode):
                raise ValueError(f"{label} is not a regular non-symlink file: {path}")
            result = consume(handle)
            after = os.fstat(handle.fileno())
            if (
                handle.tell() != before.st_size
                or after.st_size != before.st_size
                or after.st_mtime_ns != before.st_mtime_ns
                or after.st_ctime_ns != before.st_ctime_ns
            ):
                raise ValueError(f"{label} changed while being read: {path}")
            return result
    finally:
        os.close(directory_fd)


def _read_repo_regular_bytes(
    root: Path, value: str, *, label: str, root_fd: int | None = None
) -> bytes:
    return _consume_repo_regular_file(
        root, value, label=label, consume=lambda handle: handle.read(), root_fd=root_fd
    )


def _repo_entry_present_no_follow(root: Path, value: str, *, label: str) -> bool:
    """Distinguish an absent repo entry from an unsafe symlink or ancestor."""

    _repo_path(root, value, label=label)
    parts = Path(value).parts
    directory_fd = os.open(root, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        for part in parts[:-1]:
            try:
                next_fd = os.open(
                    part, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=directory_fd
                )
            except FileNotFoundError:
                return False
            os.close(directory_fd)
            directory_fd = next_fd
        try:
            os.stat(parts[-1], dir_fd=directory_fd, follow_symlinks=False)
        except FileNotFoundError:
            return False
        return True
    finally:
        os.close(directory_fd)


def _sha256_repo_regular_file(root: Path, value: str, *, label: str) -> str:
    def digest_file(handle: BinaryIO) -> str:
        digest = hashlib.sha256()
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
        return digest.hexdigest()

    return _consume_repo_regular_file(root, value, label=label, consume=digest_file)


def _open_repo_output_parent(
    root: Path, relative: str, *, create: bool = True, sync_ancestors: bool = False
) -> int:
    """Create/open a repo output parent with each ancestor pinned and no-follow."""

    _repo_path(root, relative, label="output")
    directory_fd = os.open(root, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        for part in Path(relative).parts[:-1]:
            if create:
                try:
                    os.mkdir(part, mode=0o700, dir_fd=directory_fd)
                except FileExistsError:
                    pass
            if sync_ancestors:
                os.fsync(directory_fd)
            next_fd = os.open(
                part, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=directory_fd
            )
            os.close(directory_fd)
            directory_fd = next_fd
        return directory_fd
    except BaseException:
        os.close(directory_fd)
        raise


def _read_output_regular_bytes(
    parent_fd: int,
    name: str,
    *,
    max_bytes: int | None = None,
    expected_entry: tuple[int, ...] | None = None,
) -> bytes | None:
    try:
        descriptor = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=parent_fd)
    except FileNotFoundError:
        return None
    with os.fdopen(descriptor, "rb") as handle:
        before = os.fstat(handle.fileno())
        if expected_entry is not None and _output_entry_identity(before) != expected_entry:
            raise ValueError(f"opened output differs from the observed entry: {name}")
        if not stat.S_ISREG(before.st_mode):
            raise ValueError(f"output is not a regular non-symlink file: {name}")
        if max_bytes is not None and before.st_size > max_bytes:
            raise ValueError(f"output exceeds its byte limit: {name}")
        content = handle.read() if max_bytes is None else handle.read(max_bytes + 1)
        after = os.fstat(handle.fileno())
        if (
            len(content) != before.st_size
            or after.st_size != before.st_size
            or after.st_mtime_ns != before.st_mtime_ns
            or after.st_ctime_ns != before.st_ctime_ns
        ):
            raise ValueError(f"output changed while being read: {name}")
        return content


def _output_entry_identity(info: os.stat_result) -> tuple[int, ...]:
    return info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns, info.st_ctime_ns


def _observe_output_regular(
    parent_fd: int, name: str
) -> tuple[tuple[int, ...] | None, bytes | None]:
    """Read an output and bind its bytes to the observed directory entry."""

    def identity() -> tuple[int, ...] | None:
        try:
            info = os.stat(name, dir_fd=parent_fd, follow_symlinks=False)
        except FileNotFoundError:
            return None
        return _output_entry_identity(info)

    before = identity()
    raw = (
        _read_output_regular_bytes(parent_fd, name, expected_entry=before)
        if before is not None
        else None
    )
    if before != identity() or (before is None) != (raw is None):
        raise ValueError(f"output entry changed while being read: {name}")
    return before, raw


def _require_output_parent_identity(root: Path, relative: str, parent_fd: int) -> None:
    """Refuse a parent that was renamed or replaced after its descriptor was opened."""

    observed_fd = _open_repo_output_parent(root, relative, create=False)
    try:
        original = os.fstat(parent_fd)
        observed = os.fstat(observed_fd)
        if (original.st_dev, original.st_ino) != (observed.st_dev, observed.st_ino):
            raise ValueError(f"output parent changed during publication: {relative}")
    finally:
        os.close(observed_fd)


def _claim_output_directory(root: Path, relative: Path, parent_fd: int) -> int:
    """Publish a private, held directory under a new output name."""
    from tools.deployment import launcher

    locator = relative.as_posix()
    _require_output_parent_identity(root, locator, parent_fd)
    stage = f".proof-output-{secrets.token_hex(16)}"
    os.mkdir(stage, mode=0o700, dir_fd=parent_fd)
    staged = os.stat(stage, dir_fd=parent_fd, follow_symlinks=False)
    with ExitStack() as pending:
        fd = None

        def remove_stage() -> None:
            try:
                with suppress(OSError):
                    named = os.stat(stage, dir_fd=parent_fd, follow_symlinks=False)
                    if os.path.samestat(staged, named):
                        os.rmdir(stage, dir_fd=parent_fd)
            finally:
                if fd is not None:
                    os.close(fd)

        pending.callback(remove_stage)
        fd = os.open(stage, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=parent_fd)
        if not (
            os.path.samestat(staged, os.fstat(fd))
            and staged.st_uid == os.geteuid()
            and stat.S_IMODE(staged.st_mode) == 0o700
            and not os.listdir(fd)
        ):
            raise ValueError(
                f"staged output directory changed or is not private and empty: {locator}"
            )
        os.fsync(fd)
        _require_output_parent_identity(root, locator, parent_fd)
        named = os.stat(stage, dir_fd=parent_fd, follow_symlinks=False)
        if not os.path.samestat(staged, named):
            raise ValueError(f"staged output directory changed: {locator}")
        try:
            launcher._rename_create_only(parent_fd, stage, relative.name)
        except (launcher.SelectionError, OSError) as error:
            raise ValueError(f"cannot claim fresh output directory: {locator}: {error}") from error
        os.fsync(parent_fd)
        _require_output_parent_identity(root, (relative / "execution.json").as_posix(), fd)
        pending.pop_all()
        return fd


def _unlink_output_if_same(parent: int, name: str, expected: os.stat_result) -> bool:
    with suppress(FileNotFoundError):
        observed = os.stat(name, dir_fd=parent, follow_symlinks=False)
        if os.path.samestat(expected, observed):
            os.unlink(name, dir_fd=parent)
            return True
    return False


@dataclass
class _PreparedOutput:
    parent: int
    name: str
    descriptor: int
    identity: os.stat_result
    raw: bytes
    _cleanup_pending: bool = field(default=True, init=False, repr=False, compare=False)

    def owns(self, name: str) -> bool:
        with suppress(FileNotFoundError):
            named = os.stat(name, dir_fd=self.parent, follow_symlinks=False)
            return os.path.samestat(self.identity, named)
        return False

    def discard_temporary_name(self) -> bool:
        """Settle the scratch name without closing the prepared descriptor."""
        if not self._cleanup_pending:
            return False
        removed = _unlink_output_if_same(self.parent, self.name, self.identity)
        self._cleanup_pending = False
        return removed

    def require(self, name: str) -> None:
        if not self.owns(name):
            raise ValueError(f"prepared output identity changed: {name}")
        raw = memoryview(self.raw)
        before = os.fstat(self.descriptor)
        chunk = 1024 * 1024
        if before.st_size != len(raw) or any(
            os.pread(self.descriptor, min(chunk, len(raw) - offset), offset)
            != raw[offset : offset + chunk]
            for offset in range(0, len(raw), chunk)
        ):
            raise ValueError(f"prepared output bytes changed: {name}")
        after = os.fstat(self.descriptor)
        if (before.st_size, before.st_mtime_ns, before.st_ctime_ns) != (
            after.st_size,
            after.st_mtime_ns,
            after.st_ctime_ns,
        ) or not self.owns(name):
            raise ValueError(f"prepared output changed during verification: {name}")


@contextmanager
def _prepare_output_temporary(parent: int, name: str, raw: bytes) -> Iterator[_PreparedOutput]:
    temporary = f".{name}.{secrets.token_hex(16)}.tmp"
    descriptor = os.open(
        temporary, os.O_RDWR | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600, dir_fd=parent
    )
    with os.fdopen(descriptor, "wb") as stream:
        prepared = _PreparedOutput(parent, temporary, descriptor, os.fstat(descriptor), raw)
        try:
            stream.write(raw)
            stream.flush()
            os.fsync(descriptor)
            yield prepared
        finally:
            prepared.discard_temporary_name()


def _restore_prior_output(
    published: _PreparedOutput, name: str, prior: _PreparedOutput | None
) -> None:
    """Restore a prepared prior output while the installed entry is still owned."""
    parent = published.parent
    if prior is None:
        if _unlink_output_if_same(parent, name, published.identity):
            os.fsync(parent)
    elif published.owns(name):
        prior.require(prior.name)
        if published.owns(name):
            os.replace(prior.name, name, src_dir_fd=parent, dst_dir_fd=parent)
            prior.require(name)
            os.fsync(parent)


def _publish_output_once(
    root: Path,
    relative: Path,
    parent: int,
    raw: bytes,
    *,
    check_output: Callable[[], None] | None = None,
) -> os.stat_result:
    """Publish an exclusive file using the directory already held by the producer."""
    locator = relative.as_posix()
    _require_output_parent_identity(root, locator, parent)
    name = relative.name
    with _prepare_output_temporary(parent, name, raw) as prepared:
        _require_output_parent_identity(root, locator, parent)
        if check_output is not None:
            check_output()
        prepared.require(prepared.name)
        os.link(prepared.name, name, src_dir_fd=parent, dst_dir_fd=parent, follow_symlinks=False)
        published = os.stat(name, dir_fd=parent, follow_symlinks=False)
        owns_link = os.path.samestat(prepared.identity, published)
        try:
            if not owns_link:
                # A replacement linked by this call retains its independent temporary name.
                with suppress(FileNotFoundError):
                    staged = os.stat(prepared.name, dir_fd=parent, follow_symlinks=False)
                    owns_link = os.path.samestat(staged, published)
                raise ValueError(f"published output differs from the prepared file: {locator}")
            if not _unlink_output_if_same(parent, prepared.name, prepared.identity):
                raise ValueError(f"output temporary changed during publication: {locator}")
            os.fsync(parent)
            _require_output_parent_identity(root, locator, parent)
            if check_output is not None:
                check_output()
            prepared.require(name)
        except BaseException:
            if owns_link and _unlink_output_if_same(parent, name, published):
                os.fsync(parent)
            raise
        return os.fstat(prepared.descriptor)


def _repo_path(root: Path, value: str, *, label: str) -> Path:
    candidate = Path(value)
    if (
        not value
        or "\\" in value
        or candidate.is_absolute()
        or ".." in candidate.parts
        or candidate.as_posix() != value
        or candidate == Path(".")
    ):
        raise ValueError(f"{label} must be canonical repo-relative: {value!r}")
    return root / candidate


def _git(root: Path, *args: str, check: bool = True) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", "-C", str(root), *args],
        check=check,
        capture_output=True,
        text=True,
    )


def _is_ancestor(root: Path, ancestor: str, descendant: str) -> bool:
    return (
        _git(root, "merge-base", "--is-ancestor", ancestor, descendant, check=False).returncode == 0
    )


def _patch_id(root: Path, commit: str) -> str:
    shown = _git(root, "show", "--pretty=format:", "--binary", commit).stdout
    completed = subprocess.run(
        ["git", "-C", str(root), "patch-id", "--stable"],
        input=shown,
        check=True,
        capture_output=True,
        text=True,
    )
    fields = completed.stdout.split()
    if not fields:
        raise ValueError(f"commit has no stable patch identity: {commit}")
    return fields[0]


def _git_delta_paths(root: Path, base_sha: str, result_sha: str) -> list[str]:
    completed = subprocess.run(
        [
            "git",
            "-C",
            str(root),
            "diff",
            "--name-only",
            "--no-renames",
            "-z",
            base_sha,
            result_sha,
            "--",
        ],
        check=True,
        capture_output=True,
    )
    return sorted(
        part.decode("utf-8", errors="surrogateescape")
        for part in completed.stdout.split(b"\0")
        if part
    )


def _git_blob_sha256(root: Path, result_sha: str, path: str) -> str:
    candidate = Path(path)
    if candidate.is_absolute() or ".." in candidate.parts or candidate.as_posix() != path:
        raise ValueError(f"exported contract path is not canonical: {path!r}")
    entry = subprocess.run(
        [
            "git",
            "-C",
            str(root),
            "ls-tree",
            "-z",
            "--full-tree",
            result_sha,
            "--",
            f":(literal){path}",
        ],
        check=False,
        capture_output=True,
    )
    expected_path = path.encode("utf-8", errors="surrogateescape")
    records = [record.partition(b"\t") for record in entry.stdout.split(b"\0") if record]
    if (
        entry.returncode != 0
        or len(records) != 1
        or records[0][1] != b"\t"
        or records[0][2] != expected_path
    ):
        raise ValueError(f"exported contract is absent from result commit: {path}")
    if records[0][0].split(b" ", 2)[:2] not in ([b"100644", b"blob"], [b"100755", b"blob"]):
        raise ValueError(f"exported contract is not a regular file in result commit: {path}")
    completed = subprocess.run(
        ["git", "-C", str(root), "show", f"{result_sha}:{path}"],
        check=False,
        capture_output=True,
    )
    if completed.returncode != 0:
        raise ValueError(f"exported contract is absent from result commit: {path}")
    return hashlib.sha256(completed.stdout).hexdigest()


def _validate_lane_policy(payload: dict[str, Any]) -> list[str]:
    errors: list[str] = []
    lane = payload["lane"]
    policy = HANDOFF_POLICIES.get(lane)
    if policy is None:
        return [f"lane has no canonical handoff policy: {lane}"]
    if payload["ticket"] != policy["ticket"]:
        errors.append(f"ticket differs from {lane} authority: expected {policy['ticket']}")
    required = policy.get("required", [])
    release = policy.get("release", [])
    deferred = policy.get("deferred", [])
    expected_ids = [*required, *release, *deferred]
    proof_by_id = {item["id"]: item for item in payload["proofs"]}
    if [item["id"] for item in payload["proofs"]] != expected_ids:
        errors.append(f"proof IDs differ from {lane} authority: expected {expected_ids}")
        return errors
    if payload["status"] == "BLOCKED":
        return errors
    required_recorded = all(proof_by_id[item]["status"] == "RECORDED" for item in required)
    release_not_run = [item for item in release if proof_by_id[item]["status"] == "NOT_RUN"]
    deferred_not_run = all(proof_by_id[item]["status"] == "NOT_RUN" for item in deferred)
    if payload["status"] == "IMPLEMENTATION_DONE":
        if required_recorded:
            errors.append("IMPLEMENTATION_DONE cannot contain every required owner proof")
        return errors
    if not required_recorded:
        errors.append(f"{payload['status']} requires every {lane} owner proof to be RECORDED")
    if not deferred_not_run:
        errors.append(f"{lane} deferred proof must remain NOT_RUN")
    expected_status = "RELEASE_PROOF_PENDING" if release_not_run else "OWNER_PROOF_GREEN"
    if payload["status"] != expected_status:
        errors.append(f"status is not derived from {lane} proof states: expected {expected_status}")
    return errors


def validate_handoff(
    payload: Any,
    *,
    handoff_path: Path,
    root: Path,
    proof_checker: ModuleType,
    require_result_head: bool = False,
) -> list[str]:
    # Descriptor custody is also used by lightweight execution/binary readers.
    # Load schema machinery only at its actual validation boundary.
    import jsonschema

    errors: list[str] = []
    proof_registry_path = root / PROOF_REGISTRY_PATH.relative_to(ROOT)
    schema = parse_proof_json(
        _read_repo_regular_bytes(
            root, SCHEMA_PATH.relative_to(ROOT).as_posix(), label="handoff schema"
        )
    )
    validator = jsonschema.Draft202012Validator(schema)
    for error in sorted(validator.iter_errors(payload), key=lambda item: list(item.path)):
        location = ".".join(str(part) for part in error.path) or "root"
        errors.append(f"schema {location}: {error.message}")
    if not isinstance(payload, dict) or errors:
        return errors

    registry = tomllib.loads(
        _read_repo_regular_bytes(
            root, PROOF_REGISTRY_PATH.relative_to(ROOT).as_posix(), label="proof registry"
        ).decode("utf-8")
    )
    registry_findings = proof_checker.check_registry(registry, root=root, path=proof_registry_path)
    if registry_findings:
        return [f"proof registry is invalid: {finding.message}" for finding in registry_findings]
    base_sha = payload["base_sha"]
    result_sha = payload["result_sha"]
    for label, sha in (("base_sha", base_sha), ("result_sha", result_sha)):
        if _git(root, "cat-file", "-e", f"{sha}^{{commit}}", check=False).returncode != 0:
            errors.append(f"{label} is not a local commit: {sha}")
    if not errors and not _is_ancestor(root, base_sha, result_sha):
        errors.append("base_sha is not an ancestor of result_sha")
    if require_result_head and _git(root, "rev-parse", "HEAD").stdout.strip() != result_sha:
        errors.append("result_sha is not current HEAD")

    expected_name = f"{payload['lane']}.json"
    if handoff_path.name != expected_name:
        errors.append(f"handoff filename differs from lane authority: expected {expected_name}")
    errors.extend(_validate_lane_policy(payload))
    if not errors:
        actual_write_set = _git_delta_paths(root, base_sha, result_sha)
        if sorted(payload["write_set"]) != actual_write_set:
            errors.append(
                f"write_set differs from exact base..result Git delta: expected {actual_write_set}"
            )
    for contract in payload["exported_contracts"]:
        path, separator, claimed = contract.rpartition("@sha256:")
        if not separator:
            errors.append(f"exported contract has no digest binding: {contract!r}")
            continue
        try:
            actual = _git_blob_sha256(root, result_sha, path)
        except ValueError as error:
            errors.append(str(error))
            continue
        if claimed != actual:
            errors.append(f"exported contract digest differs from result commit: {path}")

    proof_ids = [item["id"] for item in payload["proofs"]]
    if len(proof_ids) != len(set(proof_ids)):
        errors.append("proof IDs are not unique")
    not_run_ids = [item["id"] for item in payload["proofs"] if item["status"] == "NOT_RUN"]
    if len(payload["not_run"]) != len(set(payload["not_run"])):
        errors.append("not_run entries are not unique")
    if payload["not_run"] != not_run_ids:
        errors.append("not_run must exactly equal NOT_RUN proof IDs in proof order")

    repositories = payload.get("paired_repositories")
    paired_checkouts = (
        {item["identity"]: Path(item["root"]).resolve() for item in repositories}
        if isinstance(repositories, list)
        else {}
    )

    exact_pair_manifests: list[dict[str, Any]] = []
    recorded = [item for item in payload["proofs"] if item["status"] == "RECORDED"]
    proof_by_id: dict[str, dict[str, Any]] = {}
    if recorded:
        try:
            proof_by_id = proof_checker.committed_proof_authorities(root, result_sha)
        except (OSError, ValueError) as error:
            return [*errors, f"cannot read proof registry of the handoff result: {error}"]
    for item in recorded:
        if not (item["selected"] == item["executed"] == item["passed"]):
            errors.append(f"proof {item['id']} must satisfy selected == executed == passed")
        authority = proof_by_id.get(item["id"])
        if authority is None:
            errors.append(f"proof {item['id']} is not registered")
            continue
        if item["command"] != authority["command"]:
            errors.append(f"proof {item['id']} command differs from registry")
        if item["required_host"] != authority["required_host"]:
            errors.append(f"proof {item['id']} required_host differs from registry")
        try:
            manifest_path = _repo_path(root, item["manifest"], label="proof manifest")
        except ValueError as error:
            errors.append(str(error))
            continue
        try:
            manifest_bytes = _read_repo_regular_bytes(
                root, item["manifest"], label="proof manifest archive"
            )
        except (OSError, ValueError) as error:
            errors.append(f"proof manifest is not a regular non-symlink archive: {error}")
            continue
        manifest_digest = hashlib.sha256(manifest_bytes).hexdigest()
        if manifest_digest != item["manifest_sha256"]:
            errors.append(f"proof {item['id']} manifest digest mismatch")
            continue
        try:
            manifest = parse_proof_json(manifest_bytes)
        except ValueError as error:
            errors.append(f"proof {item['id']} manifest is unreadable: {error}")
            continue
        if not isinstance(manifest, dict):
            errors.append(f"proof {item['id']} manifest root is not an object")
            continue
        try:
            expected_path = proof_checker.proof_archive_relative_path(
                manifest,
                manifest_digest,
            )
        except (KeyError, TypeError, ValueError) as error:
            errors.append(f"proof {item['id']} archive identity is invalid: {error}")
            continue
        if item["manifest"] != expected_path:
            errors.append(f"proof {item['id']} manifest is not its immutable archive path")
        if manifest.get("proof_id") != item["id"]:
            errors.append(f"proof {item['id']} manifest proof_id mismatch")
            continue
        if isinstance(manifest.get("source_pair"), dict):
            exact_pair_manifests.append(manifest)
        if manifest.get("status") != "passed":
            errors.append(f"proof {item['id']} manifest status is not passed")
        source = manifest.get("source", {})
        if source.get("head") != result_sha:
            errors.append(f"proof {item['id']} source HEAD differs from handoff result_sha")
        if source.get("dirty_digest") != f"sha256:{payload['dirty_digest']}":
            errors.append(f"proof {item['id']} dirty digest differs from handoff")
        if manifest.get("counts") != {
            "selected": item["selected"],
            "executed": item["executed"],
            "passed": item["passed"],
            "failed": item["failed"],
            "ignored": item["ignored"],
        }:
            errors.append(f"proof {item['id']} counts differ from manifest")
        errors.extend(
            finding.message
            for finding in proof_checker.check_manifest(
                manifest,
                manifest_path=manifest_path,
                proof=authority,
                root=root,
                bind_source=require_result_head,
                paired_checkouts=paired_checkouts or None,
                proof_by_id=proof_by_id,
                replay_authority=True,
            )
        )

    if isinstance(repositories, list):
        quanta = repositories[0]
        if quanta["base_sha"] != base_sha:
            errors.append("top-level base_sha differs from paired quanta entry")
        if quanta["result_sha"] != result_sha:
            errors.append("top-level result_sha differs from paired quanta entry")
        if quanta["dirty_digest"] != payload["dirty_digest"]:
            errors.append("top-level dirty_digest differs from paired quanta entry")
        pair = repositories[1]
        for manifest in exact_pair_manifests:
            source_pair = manifest["source_pair"]
            if pair["identity"] != source_pair["repository"]:
                errors.append("paired repository identity differs from proof source_pair")
            if pair["result_sha"] != source_pair["source"]["head"]:
                errors.append("paired repository result_sha differs from proof source_pair")
            if f"sha256:{pair['dirty_digest']}" != source_pair["source"]["dirty_digest"]:
                errors.append("paired repository dirty_digest differs from proof source_pair")
            if pair["dependency_root_digest"] != source_pair["dependency_lock"]["sha256"]:
                errors.append(
                    "paired repository dependency_root_digest differs from proof source_pair"
                )
        for repository in repositories:
            push = repository["push"]
            if push["result"] == "PUSHED" and push["remote_sha"] != repository["result_sha"]:
                errors.append(
                    f"paired repository {repository['identity']} remote_sha differs from result_sha"
                )
            if require_result_head:
                checkout = Path(repository["root"]).resolve()
                if not checkout.is_dir():
                    errors.append(f"paired repository root is missing: {checkout}")
                    continue
                for label in ("base_sha", "result_sha"):
                    sha = repository[label]
                    if (
                        _git(
                            checkout, "cat-file", "-e", f"{sha}^{{commit}}", check=False
                        ).returncode
                        != 0
                    ):
                        errors.append(
                            f"paired repository {repository['identity']} {label} is not a local commit"
                        )
                if not _is_ancestor(checkout, repository["base_sha"], repository["result_sha"]):
                    errors.append(
                        f"paired repository {repository['identity']} base is not an ancestor of result"
                    )
                if _git(checkout, "rev-parse", "HEAD").stdout.strip() != repository["result_sha"]:
                    errors.append(
                        f"paired repository {repository['identity']} result_sha is not current HEAD"
                    )
                live_source = proof_checker.source_snapshot(checkout)
                if live_source["dirty_digest"] != f"sha256:{repository['dirty_digest']}":
                    errors.append(
                        f"paired repository {repository['identity']} dirty digest is not current"
                    )
                try:
                    lock_digest = _sha256_repo_regular_file(
                        checkout, "Cargo.lock", label="paired dependency lock"
                    )
                except (OSError, ValueError):
                    lock_digest = None
                if lock_digest != repository["dependency_root_digest"]:
                    errors.append(
                        f"paired repository {repository['identity']} dependency root is not current"
                    )

    integration_commits = payload.get("integration_commits")
    if isinstance(integration_commits, list):
        for item in integration_commits:
            if item["integration_mode"] == "MERGE":
                if item["original_sha"] != item["applied_sha"]:
                    errors.append(f"{item['lane']} MERGE must preserve original_sha as applied_sha")
                if not _is_ancestor(root, item["original_sha"], result_sha):
                    errors.append(
                        f"{item['lane']} original commit is not an ancestor of result_sha"
                    )
            else:
                if not _is_ancestor(root, item["applied_sha"], result_sha):
                    errors.append(f"{item['lane']} applied commit is not an ancestor of result_sha")
                try:
                    if _patch_id(root, item["original_sha"]) != _patch_id(
                        root, item["applied_sha"]
                    ):
                        errors.append(f"{item['lane']} cherry-pick patch identity differs")
                except (subprocess.CalledProcessError, ValueError) as error:
                    errors.append(f"{item['lane']} patch identity is unavailable: {error}")
    return errors


HANDOFF_DIRECTORY = "artifacts/sep-21/handoffs"


def inspect_handoff_ledger(
    *, root: Path, proof_checker: ModuleType
) -> tuple[dict[str, Any], list[str]]:
    """Derive diagnostic refs from canonical on-disk handoffs, never from a claim.

    Every readable handoff is validated against its historical Git/archive
    authority. The P12A infrastructure handoff is separate from the product
    history; neither can be replaced by a current-source proof manifest.
    """
    findings: list[str] = []
    payloads: list[dict[str, Any]] = []

    def inspect(lane: str) -> dict[str, Any]:
        relative = f"{HANDOFF_DIRECTORY}/{lane}.json"
        path = root / relative
        reference: dict[str, Any] = {
            "lane": lane,
            "path": relative,
            "sha256": None,
            "status": "NOT_RUN",
        }
        if not path.exists() and not path.is_symlink():
            findings.append(f"{relative}: handoff is missing")
            return reference
        reference["status"] = "FAILED"
        if path.is_symlink():
            findings.append(f"{relative}: handoff is not a regular non-symlink file")
            return reference
        try:
            content = _read_repo_regular_bytes(root, relative, label="handoff")
            reference["sha256"] = hashlib.sha256(content).hexdigest()
            payload = parse_proof_json(content)
            errors = validate_handoff(
                payload,
                handoff_path=path,
                root=root,
                proof_checker=proof_checker,
                require_result_head=False,
            )
        except (
            OSError,
            ValueError,
            KeyError,
            TypeError,
            AttributeError,
            tomllib.TOMLDecodeError,
            subprocess.CalledProcessError,
        ) as error:
            findings.append(f"{relative}: unreadable or invalid handoff: {error}")
            return reference
        findings.extend(f"{relative}: {error}" for error in errors)
        if errors:
            return reference
        if payload.get("status") not in RECORDED_OWNER_STATES:
            findings.append(f"{relative}: no recorded owner-proof handoff")
            return reference
        reference["status"] = "VERIFIED"
        if lane in PRODUCT_LANES:
            payloads.append(payload)
        return reference

    product = [inspect(lane) for lane in PRODUCT_LANES]
    if any(item["status"] == "FAILED" for item in product):
        chain_status = "FAILED"
    elif any(item["status"] == "NOT_RUN" for item in product):
        chain_status = "NOT_RUN"
    else:
        chain_errors = validate_product_handoff_chain(payloads)
        findings.extend(chain_errors)
        chain_status = "FAILED" if chain_errors else "VERIFIED"
    infrastructure = inspect("P12A")
    return {
        "product_handoffs": product,
        "product_chain_status": chain_status,
        "infrastructure_handoff": infrastructure,
    }, findings
