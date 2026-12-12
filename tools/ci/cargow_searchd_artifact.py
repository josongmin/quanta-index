"""Pin a private copy of the workspace searchd executable from a Cargo build."""

from __future__ import annotations

import ctypes
import fcntl
import hashlib
import json
import os
import re
import secrets
import select
import shutil
import signal
import stat
import sys
import tempfile
from collections.abc import Iterable
from contextlib import ExitStack, contextmanager
from pathlib import Path

from proof_json import parse_proof_json

MANIFEST = Path(__file__).resolve().parents[2] / "crates/quanta-index-searchd-runtime/Cargo.toml"
BIN = "quanta-index-searchd"
PIN_FILES = (
    "tree-reference",
    "tree-selected",
    "coverage-env",
    BIN,
    BIN + ".exe",
)
DIRECTORY_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_NONBLOCK
STORE_TOOL = "quanta-index-cargow-store:"
DARWIN_STORE_PARENT = Path("/private/tmp")
DARWIN_STORE_PREFIX = ".nextest-config."
DARWIN_STORE_TOKEN = re.compile(r"[0-9a-f]{32}")
DARWIN_STORE_RECEIPT = b"# cargow-receipt "
STORE_RECORD_LIMIT = 32 * 1024


def select_executable(events: Iterable[bytes]) -> Path:
    executable = None
    finished = False
    for line in events:
        event = parse_proof_json(line)
        if not isinstance(event, dict) or not isinstance(event.get("reason"), str):
            raise ValueError("invalid Cargo build event")
        if finished:
            raise ValueError("Cargo event follows build-finished")
        if event["reason"] == "build-finished":
            if event.get("success") is not True:
                raise ValueError("Cargo build-finished did not report success")
            finished = True
        if event["reason"] != "compiler-artifact":
            continue
        target = event.get("target")
        if not isinstance(target, dict):
            raise ValueError("invalid Cargo compiler-artifact target")
        if target.get("name") != BIN or target.get("kind") != ["bin"]:
            continue
        manifest = event.get("manifest_path")
        if not isinstance(manifest, str) or not Path(manifest).is_absolute():
            raise ValueError("searchd compiler-artifact has no absolute manifest path")
        # The manifest path qualifies the package inside Cargo's workspace graph.
        if Path(manifest).resolve() != MANIFEST:
            continue
        if executable is not None:
            raise ValueError("Cargo reported duplicate searchd compiler-artifacts")
        profile = event.get("profile")
        if not isinstance(profile, dict) or profile.get("test") is not False:
            raise ValueError("Cargo reported a searchd test artifact")
        raw_path = event.get("executable")
        if not isinstance(raw_path, str):
            raise ValueError("searchd compiler-artifact has no executable")
        executable = Path(raw_path)

    if not finished:
        raise ValueError("Cargo build-finished event is missing")
    if executable is None:
        raise ValueError("searchd compiler-artifact is missing")
    if not executable.is_absolute() or executable.name not in {BIN, f"{BIN}.exe"}:
        raise ValueError(f"invalid reported searchd path: {executable}")
    return executable


def source_file_state(info):
    return (
        info.st_dev,
        info.st_ino,
        info.st_mode,
        info.st_size,
        info.st_mtime_ns,
        info.st_ctime_ns,
    )


def identity(info):
    return [info.st_dev, info.st_ino]


def require_identity(info, expected, name, *, directory=False, links=1):
    kind = stat.S_ISDIR if directory else stat.S_ISREG
    if (
        identity(info) != expected
        or not kind(info.st_mode)
        or (not directory and info.st_nlink != links)
    ):
        raise ValueError(f"temporary output ownership changed: {name}")


@contextmanager
def open_directory(path, expected):
    fd = os.open(path, DIRECTORY_FLAGS)
    try:
        require_identity(os.fstat(fd), expected, path, directory=True)
        yield fd
    finally:
        os.close(fd)


@contextmanager
def open_file(directory, name, expected, mode="rb"):
    flags = os.O_RDONLY if mode == "rb" else os.O_WRONLY
    fd = os.open(name, flags | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=directory)
    try:
        require_identity(os.fstat(fd), expected, name)
        if mode == "wb":
            os.ftruncate(fd, 0)
        with os.fdopen(fd, mode, closefd=False) as stream:
            yield stream
    finally:
        os.close(fd)


def set_darwin_immutable(fd, enabled):
    fchflags = ctypes.CDLL(None, use_errno=True).fchflags
    fchflags.argtypes = (ctypes.c_int, ctypes.c_uint)
    fchflags.restype = ctypes.c_int
    flags = os.fstat(fd).st_flags
    flags = flags | stat.UF_IMMUTABLE if enabled else flags & ~stat.UF_IMMUTABLE
    if fchflags(fd, flags) != 0:
        error = ctypes.get_errno()
        raise OSError(error, os.strerror(error))


def store_contents(store):
    value = json.dumps(store, ensure_ascii=False).replace("\x7f", "\\u007f")
    return f"[store]\ndir = {value}\n"


def darwin_store_registry_name():
    cache = os.path.abspath(os.environ["QUANTA_INDEX_CACHE_ROOT"])
    scope = hashlib.sha256(os.fsencode(cache)).hexdigest()[:24]
    return f".quanta-nextest-store-v1.{os.geteuid()}.{scope}"


def require_darwin_store_registry(parent, registry):
    parent_info, info = os.fstat(parent), os.fstat(registry)
    if (
        parent_info.st_uid != 0
        or not parent_info.st_mode & stat.S_ISVTX
        or info.st_uid != os.geteuid()
        or stat.S_IMODE(info.st_mode) != 0o700
    ):
        raise ValueError("Nextest store registry is not protected")
    name = darwin_store_registry_name()
    require_identity(
        DARWIN_STORE_PARENT.lstat(), identity(parent_info), DARWIN_STORE_PARENT, directory=True
    )
    require_identity(
        os.stat(name, dir_fd=parent, follow_symlinks=False), identity(info), name, directory=True
    )


@contextmanager
def darwin_store_registry(*, create=False):
    with ExitStack() as custody:
        parent = os.open(DARWIN_STORE_PARENT, DIRECTORY_FLAGS)
        custody.callback(os.close, parent)
        parent_info = os.fstat(parent)
        if parent_info.st_uid != 0 or not parent_info.st_mode & stat.S_ISVTX:
            raise ValueError("Nextest store requires root-owned sticky /private/tmp")
        name = darwin_store_registry_name()
        if create:
            try:
                os.mkdir(name, 0o700, dir_fd=parent)
            except FileExistsError:
                pass
            else:
                os.fsync(parent)
        try:
            registry = os.open(name, DIRECTORY_FLAGS, dir_fd=parent)
        except FileNotFoundError:
            if create:
                raise
            yield None
            return
        custody.callback(os.close, registry)
        require_darwin_store_registry(parent, registry)
        fcntl.flock(registry, fcntl.LOCK_EX)
        require_darwin_store_registry(parent, registry)
        yield parent, registry


def darwin_store_plan(store):
    token = secrets.token_hex(16)
    return {
        "darwin_store": token,
        "path": str(DARWIN_STORE_PARENT / (DARWIN_STORE_PREFIX + token)),
        "contents": f"# cargow-store {token}\n" + store_contents(store),
    }


def darwin_store_entries(parent, registry, token, expected, registered_name, *, mode=0o400):
    entries = []
    for directory, name, expected_mode in (
        (parent, DARWIN_STORE_PREFIX + token, 0o400),
        (registry, registered_name, mode),
    ):
        try:
            info = os.stat(name, dir_fd=directory, follow_symlinks=False)
        except FileNotFoundError:
            continue
        if (
            identity(info) != expected
            or not stat.S_ISREG(info.st_mode)
            or info.st_uid != os.geteuid()
            or stat.S_IMODE(info.st_mode) != expected_mode
        ):
            raise ValueError(f"temporary config ownership changed: {name}")
        entries.append((directory, name))
    return entries


def darwin_store_binding(parent, registry, token, info, body):
    return {
        "version": 2,
        "token": token,
        "parent": identity(os.fstat(parent)),
        "registry": identity(os.fstat(registry)),
        "identity": identity(info),
        "sha256": hashlib.sha256(body).hexdigest(),
    }


def write_darwin_store_receipt(output, record, body):
    raw = DARWIN_STORE_RECEIPT + json.dumps(record).encode() + b"\n" + body
    if len(raw) > STORE_RECORD_LIMIT:
        raise ValueError("Nextest store receipt is too large")
    output.write(raw)
    output.flush()
    os.fchmod(output.fileno(), 0o400)
    os.fsync(output.fileno())
    return raw


def reap_darwin_store_receipt(parent, registry, token, plan=None):
    """Recover the inode that is both the durable receipt and the config."""
    if not isinstance(token, str) or not DARWIN_STORE_TOKEN.fullmatch(token):
        raise ValueError("invalid Nextest store token")
    record_name = token + ".toml"
    try:
        config = os.open(record_name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=registry)
    except FileNotFoundError:
        return
    try:
        info = os.fstat(config)
        mode = stat.S_IMODE(info.st_mode)
        if (
            not stat.S_ISREG(info.st_mode)
            or info.st_uid != os.geteuid()
            or mode not in {0o400, 0o600}
        ):
            raise ValueError(f"unbound Nextest store receipt: {record_name}")
        try:
            fcntl.flock(config, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return
        raw = os.pread(config, STORE_RECORD_LIMIT + 1, 0)
        header, newline, body = raw.partition(b"\n")
        if (
            not newline
            or len(raw) > STORE_RECORD_LIMIT
            or not header.startswith(DARWIN_STORE_RECEIPT)
            or not body.startswith(f"# cargow-store {token}\n[store]\ndir = ".encode())
            or (plan is not None and body != plan["contents"].encode())
            or parse_proof_json(header[len(DARWIN_STORE_RECEIPT) :])
            != darwin_store_binding(parent, registry, token, info, body)
        ):
            raise ValueError(f"Nextest store receipt does not match its owner: {record_name}")
        expected = identity(info)
        entries = darwin_store_entries(parent, registry, token, expected, record_name, mode=mode)

        def require_receipt(names):
            current = os.fstat(config)
            if (
                not names
                or names[-1] != (registry, record_name)
                or len(names) != current.st_nlink
                or (mode == 0o600 and (len(names) != 1 or current.st_flags & stat.UF_IMMUTABLE))
                or raw != os.pread(config, len(raw) + 1, 0)
                or source_file_state(os.fstat(config)) != source_file_state(current)
                or darwin_store_entries(parent, registry, token, expected, record_name, mode=mode)
                != names
            ):
                raise ValueError(f"temporary config content or links changed: {record_name}")
            return current

        immutable = bool(require_receipt(entries).st_flags & stat.UF_IMMUTABLE)
        if immutable:
            set_darwin_immutable(config, False)
        try:
            require_receipt(entries)
            if len(entries) == 2:
                unlink_claimed(parent, DARWIN_STORE_PREFIX + token, expected, links=2)
        except (OSError, ValueError):
            if immutable:
                set_darwin_immutable(config, True)
                os.fsync(config)
            raise
        if len(entries) == 2:
            os.fsync(parent)
        # Remove the recovery name last so interruption can retry safely.
        require_receipt([(registry, record_name)])
        unlink_claimed(registry, record_name, expected)
        os.fsync(registry)
    finally:
        os.close(config)


def reap_darwin_store(parent, registry, token, plan=None):
    """Recover version 1 stores whose separate intent already binds an inode."""
    if not isinstance(token, str) or not DARWIN_STORE_TOKEN.fullmatch(token):
        raise ValueError("invalid Nextest store token")
    record_name = token + ".json"
    try:
        fd = os.open(record_name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=registry)
    except FileNotFoundError:
        return
    try:
        _reap_darwin_store_intent(parent, registry, token, record_name, fd, plan)
    finally:
        os.close(fd)


def _reap_darwin_store_intent(parent, registry, token, record_name, fd, plan):
    info = os.fstat(fd)
    if (
        not stat.S_ISREG(info.st_mode)
        or info.st_nlink != 1
        or info.st_uid != os.geteuid()
        or stat.S_IMODE(info.st_mode) != 0o600
    ):
        raise ValueError(f"Nextest store intent is not an owned regular file: {record_name}")
    raw = os.pread(fd, STORE_RECORD_LIMIT + 1, 0)

    def require_intent():
        observed = os.stat(record_name, dir_fd=registry, follow_symlinks=False)
        require_identity(observed, identity(info), record_name, links=1)
        if (
            observed.st_uid != info.st_uid
            or source_file_state(observed) != source_file_state(info)
            or os.pread(fd, len(raw) + 1, 0) != raw
            or source_file_state(os.fstat(fd)) != source_file_state(info)
            or source_file_state(os.stat(record_name, dir_fd=registry, follow_symlinks=False))
            != source_file_state(info)
        ):
            raise ValueError(f"Nextest store intent changed during recovery: {record_name}")

    if len(raw) > STORE_RECORD_LIMIT:
        raise ValueError(f"oversized Nextest store intent: {record_name}")
    receipt = parse_proof_json(raw)
    if not isinstance(receipt, dict):
        raise ValueError(f"invalid Nextest store intent: {record_name}")
    expected, contents = receipt.get("identity"), receipt.get("contents")
    if (
        receipt.get("version") != 1
        or receipt.get("token") != token
        or receipt.get("parent") != identity(os.fstat(parent))
        or receipt.get("registry") != identity(os.fstat(registry))
        or not isinstance(expected, list)
        or len(expected) != 2
        or any(type(part) is not int or part < 0 for part in expected)
        or not isinstance(contents, str)
        or not contents.startswith(f"# cargow-store {token}\n[store]\ndir = ")
        or (plan is not None and plan["contents"] != contents)
    ):
        raise ValueError(f"Nextest store intent does not match its owner: {record_name}")
    staged = token + ".config"
    entries = darwin_store_entries(parent, registry, token, expected, staged)
    with ExitStack() as custody:
        if entries:
            if len(entries) != 1:
                raise ValueError(f"multiple Nextest store names match {record_name}")
            directory, name = entries[0]
            config = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=directory)
            custody.callback(os.close, config)
            # The exact config inode is the lease. A replacement lock name
            # cannot establish that all Cargo/Nextest readers have exited.
            opened = os.fstat(config)
            if identity(opened) != expected or not stat.S_ISREG(opened.st_mode):
                raise ValueError(f"temporary config ownership changed: {name}")
            try:
                fcntl.flock(config, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                return
            expected_raw = contents.encode()

            def require_config():
                current = os.fstat(config)
                if (
                    identity(current) != expected
                    or current.st_nlink != 1
                    or os.pread(config, len(expected_raw) + 1, 0) != expected_raw
                    or source_file_state(os.fstat(config)) != source_file_state(current)
                    or darwin_store_entries(parent, registry, token, expected, staged) != entries
                ):
                    raise ValueError(f"temporary config content or links changed: {name}")
                return current

            immutable = bool(require_config().st_flags & stat.UF_IMMUTABLE)
            require_intent()
            if immutable:
                set_darwin_immutable(config, False)
            try:
                require_intent()
                require_config()
                unlink_claimed(directory, name, expected)
            except (OSError, ValueError):
                if immutable:
                    set_darwin_immutable(config, True)
                    os.fsync(config)
                raise
        # Keep the original config lease and the intent until both names
        # are absent after syncing their directories.
        os.fsync(parent)
        os.fsync(registry)
        require_intent()
        if darwin_store_entries(parent, registry, token, expected, staged):
            raise ValueError(f"Nextest store config reappeared during recovery: {record_name}")
        unlink_claimed(registry, record_name, identity(info))
        os.fsync(registry)


@contextmanager
def darwin_nextest_config(plan):
    token = plan["darwin_store"]
    name = DARWIN_STORE_PREFIX + token
    if not DARWIN_STORE_TOKEN.fullmatch(token) or plan["path"] != str(DARWIN_STORE_PARENT / name):
        raise ValueError("invalid Darwin Nextest store plan")
    with ExitStack() as lease:
        with darwin_store_registry(create=True) as (parent, registry):
            registered = set(os.listdir(registry))
            # Older preparations can survive without any receipt. Only names
            # in the private registry are inspected, and an unbound name
            # never authorizes reading the file or clearing a flag.
            for entry in sorted(registered):
                attempt, suffix = os.path.splitext(entry)
                if not DARWIN_STORE_TOKEN.fullmatch(attempt):
                    continue
                if suffix == ".config" and attempt + ".json" not in registered:
                    print(
                        f"cargow: preserved Nextest preparation {entry}: no version 1 inode receipt",
                        file=sys.stderr,
                    )
                elif suffix in {".json", ".toml"}:
                    reap = reap_darwin_store_receipt if suffix == ".toml" else reap_darwin_store
                    try:
                        reap(parent, registry, attempt)
                    except (OSError, ValueError) as error:
                        print(
                            f"cargow: preserved Nextest store intent {entry}: {error}",
                            file=sys.stderr,
                        )
            record_name = token + ".toml"
            # The receipt itself is the only pre-publication inode. An
            # interrupted receipt write has no published or immutable output.
            writer = os.open(
                record_name,
                os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW,
                0o600,
                dir_fd=registry,
            )
            with os.fdopen(writer, "wb") as output:
                info = os.fstat(writer)
                expected = identity(info)
                body = plan["contents"].encode()
                raw = write_darwin_store_receipt(
                    output, darwin_store_binding(parent, registry, token, info, body), body
                )
                config = os.open(
                    record_name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=registry
                )
                lease.callback(os.close, config)
                require_identity(os.fstat(config), expected, record_name)
            fcntl.flock(config, fcntl.LOCK_EX | fcntl.LOCK_NB)
            os.fsync(registry)
            require_darwin_store_registry(parent, registry)
            require_identity(
                os.stat(record_name, dir_fd=registry, follow_symlinks=False), expected, record_name
            )
            os.link(
                record_name, name, src_dir_fd=registry, dst_dir_fd=parent, follow_symlinks=False
            )
            os.fsync(parent)
            entries = [(parent, name), (registry, record_name)]
            if (
                darwin_store_entries(parent, registry, token, expected, record_name) != entries
                or os.fstat(config).st_nlink != 2
                or os.pread(config, len(raw) + 1, 0) != raw
            ):
                raise ValueError(f"temporary config ownership or content changed: {name}")
            require_darwin_store_registry(parent, registry)
            set_darwin_immutable(config, True)

            def require_config(handoff_parent, handoff_registry):
                require_darwin_store_registry(handoff_parent, handoff_registry)
                if (
                    darwin_store_entries(
                        handoff_parent, handoff_registry, token, expected, record_name
                    )
                    != [(handoff_parent, name), (handoff_registry, record_name)]
                    or not os.fstat(config).st_flags & stat.UF_IMMUTABLE
                    or os.fstat(config).st_nlink != 2
                    or os.pread(config, len(raw) + 1, 0) != raw
                ):
                    raise ValueError(f"immutable config ownership or content changed: {name}")

            try:
                os.fsync(config)
                require_config(parent, registry)
                handoff_parent = os.dup(parent)
                lease.callback(os.close, handoff_parent)
                # A separate open description keeps the directory observable
                # without inheriting the registry's exclusive scan lock.
                handoff_registry = os.open(".", DIRECTORY_FLAGS, dir_fd=registry)
                lease.callback(os.close, handoff_registry)
            except (OSError, ValueError):
                # Cargo never received this inode. Roll back only through
                # the still-open owner, even when the public name drifted.
                set_darwin_immutable(config, False)
                os.fsync(config)
                raise
        # Both Cargo and its Nextest/llvm-cov descendants inherit this same
        # locked read-only description, including when admission is disabled.
        os.set_inheritable(config, True)

        def require_handoff():
            try:
                require_config(handoff_parent, handoff_registry)
            except (OSError, ValueError):
                # The owner has not handed the config to a consumer yet.
                set_darwin_immutable(config, False)
                os.fsync(config)
                raise

        yield require_handoff


def create_claim(parent, kind, store=None):
    if kind == "store" and sys.platform == "darwin":
        return darwin_store_plan(store)
    parent = parent.resolve(strict=True)
    parent_fd = os.open(parent, DIRECTORY_FLAGS)
    try:
        parent_info = os.fstat(parent_fd)
        parent_id = identity(parent_info)
        prefix = {
            "pin": ".cargow-searchd-pin.",
            "profile": ".cargow-coverage-preparation.",
            "signal": ".cargow-signal.",
            "store": ".nextest-config.",
        }[kind]
        name = prefix + secrets.token_hex(16)
        path = parent / name
        flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW
        require_identity(parent.lstat(), parent_id, parent, directory=True)
        if kind in {"pin", "profile"}:
            os.mkdir(name, mode=0o700, dir_fd=parent_fd)
            created = os.stat(name, dir_fd=parent_fd, follow_symlinks=False)
            directory = os.open(name, DIRECTORY_FLAGS, dir_fd=parent_fd)
            try:
                directory_id = identity(created)
                require_identity(os.fstat(directory), directory_id, path, directory=True)
                files = {}
                for leaf in PIN_FILES if kind == "pin" else ():
                    fd = os.open(leaf, flags, 0o600, dir_fd=directory)
                    try:
                        files[leaf] = identity(os.fstat(fd))
                    finally:
                        os.close(fd)
                require_identity(parent.lstat(), parent_id, parent, directory=True)
                return {
                    "path": str(path),
                    "identity": directory_id,
                    "parent": parent_id,
                    "files": files,
                    "kind": kind,
                }
            finally:
                os.close(directory)
        fd = os.open(name, flags, 0o600, dir_fd=parent_fd)
        claim = {"path": str(path), "identity": identity(os.fstat(fd)), "parent": parent_id}
        with os.fdopen(fd, "wb") as stream:
            try:
                if kind == "store":
                    raw = store_contents(store)
                    stream.write(raw.encode())
                    stream.flush()
                    claim["contents"] = raw
                require_identity(parent.lstat(), parent_id, parent, directory=True)
            except (OSError, ValueError):
                unlink_claimed(parent_fd, name, claim["identity"])
                raise
        return claim
    finally:
        os.close(parent_fd)


def check_alias(claim):
    opener = open_claim_directory if "files" in claim else open_claim_file
    with opener(claim):
        pass


@contextmanager
def open_claim_directory(claim):
    path = Path(claim["path"])
    require_identity(path.parent.lstat(), claim["parent"], path.parent, directory=True)
    with open_directory(path, claim["identity"]) as directory:
        for name, expected in claim["files"].items():
            require_identity(os.stat(name, dir_fd=directory, follow_symlinks=False), expected, name)
        yield


@contextmanager
def open_claim_file(claim):
    path = Path(claim["path"])
    with (
        open_directory(path.parent, claim["parent"]) as directory,
        open_file(directory, path.name, claim["identity"]) as stream,
    ):
        if claim.get("immutable") and not os.fstat(stream.fileno()).st_flags & stat.UF_IMMUTABLE:
            raise ValueError(f"temporary config lost its immutable flag: {path}")
        if "contents" in claim:
            expected = claim["contents"].encode()
            if stream.read(len(expected) + 1) != expected:
                raise ValueError(f"temporary config changed: {path}")
        require_identity(
            os.stat(path.name, dir_fd=directory, follow_symlinks=False), claim["identity"], path
        )
        yield stream


def hold_claim(claim):
    # The controller retains the read end through cleanup. Process-group
    # cancellation must not drop the claimed inode before the controller exits.
    signal.signal(signal.SIGINT, signal.SIG_IGN)
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
    opener = open_claim_directory if "files" in claim else open_claim_file
    with opener(claim):
        notifications = select.poll()
        notifications.register(sys.stdout.fileno(), select.POLLHUP | select.POLLERR)
        print("held", flush=True)
        notifications.poll()


@contextmanager
def nextest_config(claim, argv):
    if "darwin_store" in claim:
        with darwin_nextest_config(claim) as require_handoff:
            yield require_handoff
        return
    check_alias(claim)

    # Cargo and llvm-cov may start Nextest more than once. A procfs open
    # provides an independent read cursor over the same sealed bytes each time.
    fd = os.memfd_create("quanta-nextest-store", os.MFD_CLOEXEC | os.MFD_ALLOW_SEALING)
    try:
        expected = claim["contents"].encode()
        with os.fdopen(fd, "wb", closefd=False) as contents:
            contents.write(expected)
        os.fchmod(fd, 0o400)
        seals = fcntl.F_SEAL_WRITE | fcntl.F_SEAL_GROW | fcntl.F_SEAL_SHRINK | fcntl.F_SEAL_SEAL
        fcntl.fcntl(fd, fcntl.F_ADD_SEALS, seals)
        if fcntl.fcntl(fd, fcntl.F_GET_SEALS) & seals != seals:
            raise ValueError("temporary Nextest config is missing required seals")
        end = argv.index("--") if "--" in argv else len(argv)
        index = argv.index(STORE_TOOL + claim["path"], 0, end)
        with open(f"/proc/self/fd/{fd}", "rb") as reader:
            if reader.read(len(expected) + 1) != expected:
                raise ValueError("temporary Nextest config changed before sealing")
            reader.seek(0)
            reader_fd = reader.fileno()
            argv[index] = f"{STORE_TOOL}/proc/self/fd/{reader_fd}"
            os.set_inheritable(reader_fd, True)
            yield
    finally:
        os.close(fd)


def unlink_claimed(directory, name, expected, *, links=1):
    try:
        info = os.stat(name, dir_fd=directory, follow_symlinks=False)
    except FileNotFoundError:
        return
    require_identity(info, expected, name, links=links)
    os.unlink(name, dir_fd=directory)


def mark_signal(token, ready=True):
    claim = json.loads(token)
    path = Path(claim["path"])
    with open_directory(path.parent, claim["parent"]) as directory:
        with open_file(directory, path.name, claim["identity"], "wb") as marker:
            if ready:
                marker.write(b"1")


def clean_claim(claim):
    if "darwin_store" in claim:
        with darwin_store_registry() as directories:
            if directories is not None:
                reap_darwin_store_receipt(*directories, claim["darwin_store"], plan=claim)
                reap_darwin_store(*directories, claim["darwin_store"], plan=claim)
        return
    path = Path(claim["path"])
    if "files" not in claim:
        if "contents" in claim:
            check_alias(claim)
        with open_directory(path.parent, claim["parent"]) as directory:
            unlink_claimed(directory, path.name, claim["identity"])
        return
    with open_directory(path.parent, claim["parent"]) as parent:
        fd = os.open(path.name, DIRECTORY_FLAGS, dir_fd=parent)
        try:
            require_identity(os.fstat(fd), claim["identity"], path, directory=True)
            entries = os.listdir(fd)
            if set(entries) - claim["files"].keys():
                if claim["kind"] == "profile":
                    print(
                        f"cargow: preserved untracked coverage preparation output at {path}",
                        file=sys.stderr,
                    )
                    return
                raise ValueError(f"untracked temporary output preserved at {path}")
            for name in entries:
                unlink_claimed(fd, name, claim["files"][name])
            require_identity(
                os.stat(path.name, dir_fd=parent, follow_symlinks=False),
                claim["identity"],
                path,
                directory=True,
            )
            os.rmdir(path.name, dir_fd=parent)
        finally:
            os.close(fd)


def inherited_anonymous_file():
    with tempfile.TemporaryFile() as stream:
        fd = fcntl.fcntl(stream.fileno(), fcntl.F_DUPFD, 74)
    os.set_inheritable(fd, True)
    return fd


def require_anonymous_file(fd, label):
    info = os.fstat(fd)
    if not stat.S_ISREG(info.st_mode) or info.st_nlink != 0:
        raise ValueError(f"workspace searchd {label} requires an anonymous file")
    return info


def read_searchd_binding(directory, path, files, receipt_fd):
    candidates = {os.fsencode(path / name): name for name in (BIN, BIN + ".exe")}
    require_anonymous_file(receipt_fd, "binding")
    record = os.pread(receipt_fd, max(map(len, candidates)) + 128, 0)
    locator, separator, binding = record.partition(b"\0")
    name = candidates.get(locator)
    if not separator or name is None:
        raise ValueError("workspace searchd binding does not name the claimed executable")

    dev, ino = files[name]
    prefix = f"{dev}:{ino}:".encode()
    if not binding.startswith(prefix) or not re.fullmatch(
        rb"[0-9a-f]{64}\0", binding[len(prefix) :]
    ):
        raise ValueError("invalid workspace searchd binding")

    with open_file(directory, name, files[name]) as executable:
        info = os.fstat(executable.fileno())
        state = source_file_state(info)
        digest = hashlib.sha256()
        remaining = info.st_size
        while remaining:
            chunk = executable.read(min(remaining, 1024 * 1024))
            if not chunk:
                break
            digest.update(chunk)
            remaining -= len(chunk)
        if (
            remaining
            or info.st_size == 0
            or not info.st_mode & stat.S_IXUSR
            or digest.hexdigest().encode() != binding[len(prefix) : -1]
            or source_file_state(os.fstat(executable.fileno())) != state
            or source_file_state(os.stat(name, dir_fd=directory, follow_symlinks=False)) != state
        ):
            raise ValueError("workspace searchd executable changed before handoff")
    return record


def main(args):
    command, value, *rest = args
    if command in {"with-searchd-fds", "with-build-events-fd"}:
        events = inherited_anonymous_file()
        if command == "with-searchd-fds":
            receipt = inherited_anonymous_file()
            os.environ["QIDX_CARGOW_SEARCHD_FDS"] = f"{receipt}:{events}"
        else:
            os.environ["QIDX_CARGOW_BUILD_EVENTS_FD"] = str(events)
        return os.execv(value, [value, *rest])
    if command == "check-searchd-fds":
        receipt, events = (int(fd) for fd in (value, *rest))
        files = [
            require_anonymous_file(fd, label)
            for fd, label in ((receipt, "binding"), (events, "build events"))
        ]
        if identity(files[0]) == identity(files[1]) or any(
            info.st_size or (fcntl.fcntl(fd, fcntl.F_GETFL) & os.O_ACCMODE) != os.O_RDWR
            for fd, info in zip((receipt, events), files, strict=True)
        ):
            raise ValueError("workspace searchd handoff requires two empty read/write files")
        return
    if command == "create":
        claim = create_claim(Path(value), *rest)
        print(claim["path"])
        print(json.dumps(claim))
        return
    claim = json.loads(value)
    if command == "exec":
        if claim is not None:
            check_alias(claim)
        config, *argv = rest
        with ExitStack() as custody:
            require_config = None
            if config:
                require_config = custody.enter_context(nextest_config(json.loads(config), argv))
            launch = os.environ.pop("QIDX_CARGOW_RETIREMENT_LAUNCH", None)
            if launch is not None:
                sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
                from tools.ci.retirement_nextest import require_retirement_cargo_launch

                require_retirement_cargo_launch(launch)
            if require_config is not None:
                require_config()
            return os.execvp(argv[0], argv)
    path = Path(claim["path"])
    if command == "clean":
        clean_claim(claim)
        return
    if command == "check":
        check_alias(claim)
        return
    if command == "hold":
        hold_claim(claim)
        return
    if command == "signal-reset":
        mark_signal(value, ready=False)
        return
    if command == "signal-ready":
        with open_claim_file(claim) as marker:
            return 0 if marker.read(1) == b"1" else 1
    files = claim["files"]
    with open_directory(path, claim["identity"]) as fd:
        if command == "capture":
            events = sys.stdin.buffer
            events_fd = events.fileno()
            initial_events = source_file_state(require_anonymous_file(events_fd, "build events"))
            events.seek(0)
            executable = select_executable(events)
            if source_file_state(os.fstat(events_fd)) != initial_events:
                raise ValueError("workspace searchd build events changed during capture")
            source_fd = os.open(executable, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
            with (
                os.fdopen(source_fd, "rb") as source,
                open_file(fd, executable.name, files[executable.name], "wb") as pinned,
            ):
                info = os.fstat(source_fd)
                state = source_file_state(info)
                if not (
                    stat.S_ISREG(info.st_mode)
                    and info.st_size > 0
                    and os.access(executable, os.X_OK)
                    and source_file_state(executable.lstat()) == state
                ):
                    raise ValueError(
                        f"reported searchd path is not an executable file: {executable}"
                    )
                digest = hashlib.sha256()
                remaining = info.st_size
                while remaining:
                    chunk = source.read(min(remaining, 1024 * 1024))
                    if not chunk:
                        raise ValueError(f"reported searchd changed during capture: {executable}")
                    pinned.write(chunk)
                    digest.update(chunk)
                    remaining -= len(chunk)
                if (
                    source_file_state(os.fstat(source_fd)) != state
                    or source_file_state(executable.lstat()) != state
                ):
                    raise ValueError(f"reported searchd changed during capture: {executable}")
                os.fchmod(pinned.fileno(), 0o500)
            dev, ino = files[executable.name]
            binding = f"{dev}:{ino}:{digest.hexdigest()}".encode()
            sys.stdout.buffer.write(os.fsencode(path / executable.name) + b"\0" + binding + b"\0")
            return
        if command == "read-binding":
            sys.stdout.buffer.write(read_searchd_binding(fd, path, files, sys.stdin.fileno()))
            return
        name, *argv = rest
        if command == "write-command":
            with open_file(fd, name, files[name], "wb") as output:
                os.dup2(output.fileno(), 1)
                os.execvp(argv[0], argv)
        if command == "read":
            with open_file(fd, name, files[name]) as source:
                shutil.copyfileobj(source, sys.stdout.buffer)
            return
    raise ValueError(f"unknown artifact custody command: {command}")


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except (OSError, ValueError, RuntimeError) as error:
        sys.exit(f"cargow: workspace searchd artifact: {error}")
