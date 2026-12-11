"""Pin a private copy of the workspace searchd executable from a Cargo build."""

from __future__ import annotations

import json
import os
import secrets
import shutil
import stat
import sys
from collections.abc import Iterable
from contextlib import contextmanager
from pathlib import Path

from proof_json import parse_proof_json

MANIFEST = Path(__file__).resolve().parents[2] / "crates/quanta-index-searchd-runtime/Cargo.toml"
BIN = "quanta-index-searchd"
PIN_FILES = (
    "tree-reference",
    "tree-selected",
    "coverage-env",
    "build.jsonl",
    "path",
    BIN,
    BIN + ".exe",
)
DIRECTORY_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW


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
    if (
        not executable.is_absolute()
        or executable.name not in {BIN, f"{BIN}.exe"}
        or not executable.is_file()
        or not os.access(executable, os.X_OK)
    ):
        raise ValueError(f"reported searchd path is not an executable file: {executable}")
    return executable


def identity(info):
    return [info.st_dev, info.st_ino]


def require_identity(info, expected, name, *, directory=False):
    kind = stat.S_ISDIR if directory else stat.S_ISREG
    if (
        identity(info) != expected
        or not kind(info.st_mode)
        or (not directory and info.st_nlink != 1)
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


def create_claim(parent, kind, store=None):
    parent = parent.resolve(strict=True)
    parent_fd = os.open(parent, DIRECTORY_FLAGS)
    try:
        parent_id = identity(os.fstat(parent_fd))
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
            if kind == "store":
                value = json.dumps(store, ensure_ascii=False).replace("\x7f", "\\u007f")
                raw = f"[store]\ndir = {value}\n"
                stream.write(raw.encode())
                claim["contents"] = raw
            require_identity(parent.lstat(), parent_id, parent, directory=True)
        return claim
    finally:
        os.close(parent_fd)


def check_alias(claim):
    path = Path(claim["path"])
    if "files" in claim:
        require_identity(path.parent.lstat(), claim["parent"], path.parent, directory=True)
        with open_directory(path, claim["identity"]) as directory:
            for name, expected in claim["files"].items():
                require_identity(
                    os.stat(name, dir_fd=directory, follow_symlinks=False), expected, name
                )
        return
    with open_directory(path.parent, claim["parent"]) as directory:
        with open_file(directory, path.name, claim["identity"]) as stream:
            if "contents" in claim:
                expected = claim["contents"].encode()
                if stream.read(len(expected) + 1) != expected:
                    raise ValueError(f"temporary config changed: {path}")


def unlink_claimed(directory, name, expected):
    try:
        info = os.stat(name, dir_fd=directory, follow_symlinks=False)
    except FileNotFoundError:
        return
    require_identity(info, expected, name)
    os.unlink(name, dir_fd=directory)


def mark_signal(token, ready=True):
    claim = json.loads(token)
    path = Path(claim["path"])
    with open_directory(path.parent, claim["parent"]) as directory:
        with open_file(directory, path.name, claim["identity"], "wb") as marker:
            if ready:
                marker.write(b"1")


def clean_claim(claim):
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


def main(args):
    command, value, *rest = args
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
        if config:
            check_alias(json.loads(config))
        os.execvp(argv[0], argv)
    path = Path(claim["path"])
    if command == "clean":
        clean_claim(claim)
        return
    if command == "check":
        check_alias(claim)
        return
    if command in ("hold", "signal-reset", "signal-ready"):
        fd = int(rest[0])
        require_identity(os.fstat(fd), claim["identity"], path, directory="files" in claim)
        if command == "signal-reset":
            mark_signal(value, ready=False)
        elif command == "signal-ready":
            return 0 if os.pread(fd, 1, 0) == b"1" else 1
        return
    files = claim["files"]
    with open_directory(path, claim["identity"]) as fd:
        if command == "capture":
            with open_file(fd, "build.jsonl", files["build.jsonl"]) as events:
                executable = select_executable(events)
            with (
                executable.open("rb") as source,
                open_file(fd, executable.name, files[executable.name], "wb") as pinned,
            ):
                shutil.copyfileobj(source, pinned)
                os.fchmod(pinned.fileno(), 0o500)
            with open_file(fd, "path", files["path"], "wb") as output:
                output.write(os.fsencode(path / executable.name) + b"\0")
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
