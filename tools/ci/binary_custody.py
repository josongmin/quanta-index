"""Pin the exact release daemon bytes used by a paired-process proof.

The private copy protects against shared build-output replacement. It is not
isolation from an adversary controlling the same UID or the host kernel.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import re
import secrets
import stat
import sys
from collections.abc import Callable, Iterator
from contextlib import ExitStack, contextmanager, suppress
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tools.ci.lint.handoff_validation import (  # noqa: E402
    _claim_output_directory,
    _open_repo_output_parent,
    _read_repo_regular_bytes,
    _require_output_parent_identity,
    _sha256_repo_regular_file,
    _unlink_output_if_same,
)

PIN_NAME = "quanta-index-searchd"


def _absolute_parts(path: Path) -> tuple[Path, str]:
    # Do not resolve symlinks: the descriptor walker must reject them.
    absolute = path.absolute()
    root = Path(absolute.anchor)
    return root, absolute.relative_to(root).as_posix()


def verify(digest: str, paths: list[Path], *, archive: Path | None = None) -> None:
    if re.fullmatch(r"[0-9a-f]{64}", digest) is None or not paths:
        raise ValueError("binary custody requires a SHA-256 and named files")
    if archive is not None and archive not in paths:
        raise ValueError("P10 archive is missing from binary custody")
    for path in dict.fromkeys(paths):
        root, relative = _absolute_parts(path)
        if _sha256_repo_regular_file(root, relative, label="proof daemon") != digest:
            raise ValueError(f"release daemon bytes changed during proof: {path}")
        if path != archive and not os.access(path, os.X_OK):
            raise ValueError(f"proof daemon is no longer executable: {path}")


def pin(
    built: Path, provided: Path, destination: Path, *, archive_sha256: str | None = None
) -> str:
    output_root, output_relative = _absolute_parts(destination)
    parent_fd = _open_repo_output_parent(output_root, output_relative, create=False)
    try:
        digest, _ = _pin(built, provided, destination, parent_fd, archive_sha256)
        return digest
    finally:
        os.close(parent_fd)


def _pin(
    built: Path, provided: Path, destination: Path, parent_fd: int, archive_sha256: str | None
) -> tuple[str, os.stat_result]:
    root, relative = _absolute_parts(built)
    raw = _read_repo_regular_bytes(root, relative, label="release daemon source")
    digest = hashlib.sha256(raw).hexdigest()
    archive = built if archive_sha256 is not None else None
    if archive_sha256 is not None and digest != archive_sha256:
        raise ValueError("P10 archived daemon differs from its approved SHA-256")
    verify(digest, [built, provided], archive=archive)
    output_root, output_relative = _absolute_parts(destination)
    _require_output_parent_identity(output_root, output_relative, parent_fd)
    parent = os.fstat(parent_fd)
    if parent.st_uid != os.geteuid() or parent.st_mode & 0o077:
        raise ValueError("daemon custody directory must be private and owned by this UID")
    descriptor = os.open(
        destination.name,
        os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW,
        0o500,
        dir_fd=parent_fd,
    )
    with os.fdopen(descriptor, "wb") as handle:
        owned = os.fstat(handle.fileno())
        try:
            handle.write(raw)
            handle.flush()
            os.fsync(handle.fileno())
            os.fsync(parent_fd)
            verify(digest, [built, provided, destination], archive=archive)
            _require_output_parent_identity(output_root, output_relative, parent_fd)
            current = os.stat(destination.name, dir_fd=parent_fd, follow_symlinks=False)
            if not os.path.samestat(owned, current):
                raise ValueError("private daemon changed during publication")
        except BaseException:
            if _unlink_output_if_same(parent_fd, destination.name, owned):
                os.fsync(parent_fd)
            raise
    return digest, owned


def _identity(info: os.stat_result) -> str:
    return f"{info.st_dev}:{info.st_ino}"


def _remove_directory(parent_fd: int, name: str, expected: os.stat_result) -> None:
    named = os.stat(name, dir_fd=parent_fd, follow_symlinks=False)
    if not os.path.samestat(expected, named):
        raise ValueError("daemon custody directory changed before cleanup")
    os.rmdir(name, dir_fd=parent_fd)
    os.fsync(parent_fd)


def pin_temporary(
    built: Path, provided: Path, temporary_root: Path, *, archive_sha256: str | None = None
) -> tuple[Path, str, str, str]:
    directory = temporary_root / f"quanta-r5-daemon-{secrets.token_hex(16)}"
    root, relative = _absolute_parts(directory)
    parent_fd = _open_repo_output_parent(root, relative, create=False)
    try:
        directory_fd = _claim_output_directory(root, Path(relative), parent_fd)
        try:
            owned = os.fstat(directory_fd)
            destination = directory / PIN_NAME
            try:
                digest, binary = _pin(built, provided, destination, directory_fd, archive_sha256)
            except BaseException:
                with suppress(OSError, ValueError):
                    _remove_directory(parent_fd, directory.name, owned)
                raise
            return destination, digest, _identity(owned), _identity(binary)
        finally:
            os.close(directory_fd)
    finally:
        os.close(parent_fd)


def _require_claim(directory_fd: int, name: str, directory: str, binary: str) -> os.stat_result:
    if _identity(os.fstat(directory_fd)) != directory:
        raise ValueError("daemon custody directory differs from its claim")
    observed = os.stat(name, dir_fd=directory_fd, follow_symlinks=False)
    if not stat.S_ISREG(observed.st_mode) or _identity(observed) != binary:
        raise ValueError("private daemon differs from its claim")
    return observed


def verify_claim(path: Path, directory: str, binary: str) -> None:
    with hold_claim(path, directory, binary):
        pass


@contextmanager
def hold_claim(path: Path, directory: str, binary: str) -> Iterator[Callable[[], None]]:
    root, relative = _absolute_parts(path)
    with ExitStack() as owned:
        directory_fd = _open_repo_output_parent(root, relative, create=False)
        owned.callback(os.close, directory_fd)
        _require_claim(directory_fd, path.name, directory, binary)
        fd = os.open(path.name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=directory_fd)
        owned.callback(os.close, fd)
        opened = os.fstat(fd)

        def check() -> None:
            named = _require_claim(directory_fd, path.name, directory, binary)
            if not os.path.samestat(opened, named):
                raise ValueError("private daemon changed while opening its claim")
            _require_output_parent_identity(root, relative, directory_fd)

        check()
        yield check


def remove_claim(path: Path, directory: str, binary: str) -> None:
    root, relative = _absolute_parts(path.parent)
    parent_fd = _open_repo_output_parent(root, relative, create=False)
    try:
        directory_fd = os.open(
            path.parent.name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=parent_fd
        )
        try:
            owned = _require_claim(directory_fd, path.name, directory, binary)
            _require_output_parent_identity(
                root, (Path(relative) / path.name).as_posix(), directory_fd
            )
            if not _unlink_output_if_same(directory_fd, path.name, owned):
                raise ValueError("private daemon changed before cleanup")
            os.fsync(directory_fd)
            _remove_directory(parent_fd, path.parent.name, os.fstat(directory_fd))
        finally:
            os.close(directory_fd)
    finally:
        os.close(parent_fd)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="operation", required=True)
    pin_command = commands.add_parser("pin")
    for name in ("built", "provided", "destination"):
        pin_command.add_argument(name, type=Path)
    pin_command.add_argument("--archive-sha256")
    temporary = commands.add_parser("pin-temporary")
    for name in ("built", "provided", "temporary_root"):
        temporary.add_argument(name, type=Path)
    temporary.add_argument("--archive-sha256")
    verify_command = commands.add_parser("verify")
    verify_command.add_argument("digest")
    verify_command.add_argument("paths", nargs="+", type=Path)
    verify_command.add_argument("--archive", type=Path)
    verify_command.add_argument("--claim", nargs=2)
    remove = commands.add_parser("remove-claim")
    remove.add_argument("path", type=Path)
    remove.add_argument("directory")
    remove.add_argument("binary")
    args = parser.parse_args()
    try:
        if args.operation == "pin":
            print(
                pin(args.built, args.provided, args.destination, archive_sha256=args.archive_sha256)
            )
        elif args.operation == "pin-temporary":
            path, digest, directory, binary = pin_temporary(
                args.built, args.provided, args.temporary_root, archive_sha256=args.archive_sha256
            )
            print(digest, directory, binary)
            print(path)
        elif args.operation == "remove-claim":
            remove_claim(args.path, args.directory, args.binary)
        else:
            verify(args.digest, args.paths, archive=args.archive)
            if args.claim:
                verify_claim(args.paths[-1], *args.claim)
    except (OSError, ValueError) as error:
        parser.exit(1, f"binary custody: {error}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
