"""Serialize proof-store access on the physical worktree and its legacy lock."""

from __future__ import annotations

import fcntl
import os
import stat
import subprocess
from collections.abc import Iterator
from contextlib import ExitStack, contextmanager, suppress
from dataclasses import dataclass
from pathlib import Path

LOCK_NAME = "quanta-proof-authority.lock"
GIT_REPOSITORY_OVERRIDES = (
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
)


class ProofStoreLockRefused(ValueError):
    """The registered lock no longer identifies the held proof store."""


def proof_lock_path(root: Path) -> Path:
    if any(os.environ.get(name) for name in GIT_REPOSITORY_OVERRIDES):
        raise ProofStoreLockRefused(
            "proof lock requires Git to resolve the selected checkout directly"
        )
    root = root.resolve()
    result = subprocess.run(
        ["git", "-C", str(root), "rev-parse", "--show-toplevel", "--git-path", LOCK_NAME],
        capture_output=True,
    )
    if result.returncode:
        error = os.fsdecode(result.stderr).strip()
        raise ProofStoreLockRefused(error or "cannot resolve proof lock path")
    root_line = os.fsencode(root) + b"\n"
    if not result.stdout.startswith(root_line):
        raise ProofStoreLockRefused("proof lock requires the Git working-tree root")
    path = root / os.fsdecode(result.stdout[len(root_line) :].removesuffix(b"\n"))
    if path.name != LOCK_NAME:
        raise ProofStoreLockRefused("Git did not identify the canonical proof lock entry")
    return path


def _entry(directory: int, name: str) -> os.stat_result | None:
    with suppress(FileNotFoundError):
        return os.stat(name, dir_fd=directory, follow_symlinks=False)
    return None


def _require_directory(alias: Path, directory: Path, fd: int) -> None:
    try:
        if alias.resolve(strict=True) == directory and os.path.samestat(
            directory.lstat(), os.fstat(fd)
        ):
            return
    except (OSError, RuntimeError) as error:
        raise ProofStoreLockRefused("proof lock directory changed") from error
    raise ProofStoreLockRefused("proof lock directory changed")


@dataclass(frozen=True)
class ProofStoreLease:
    root: Path
    worktree_fd: int
    lock_path: Path
    git_directory: Path
    git_fd: int
    lock_fd: int

    @property
    def custody_fds(self) -> tuple[int, int]:
        return self.worktree_fd, self.lock_fd

    @property
    def anchor_name(self) -> str:
        return self.lock_path.name + ".anchor"

    def check(self, *, require_anchor: bool = True) -> None:
        _require_directory(self.root, self.root, self.worktree_fd)
        try:
            current_lock_path = proof_lock_path(self.root)
        except ProofStoreLockRefused as error:
            raise ProofStoreLockRefused(f"worktree Git lock path changed: {error}") from error
        if current_lock_path != self.lock_path:
            raise ProofStoreLockRefused("worktree Git lock path changed")
        _require_directory(self.lock_path.parent, self.git_directory, self.git_fd)

        held = os.fstat(self.lock_fd)
        named = _entry(self.git_fd, self.lock_path.name)
        anchor = _entry(self.git_fd, self.anchor_name)
        if (
            not stat.S_ISREG(held.st_mode)
            or held.st_uid != os.geteuid()
            or held.st_mode & (stat.S_IWGRP | stat.S_IWOTH)
            or held.st_size != 0
            or held.st_nlink != (2 if anchor is not None else 1)
            or named is None
            or not os.path.samestat(held, named)
            or (anchor is None and require_anchor)
            or (anchor is not None and not os.path.samestat(held, anchor))
        ):
            raise ProofStoreLockRefused("proof lock entry or anchor changed or is unsafe")


@contextmanager
def proof_store_lock(root: Path, *, exclusive: bool = True) -> Iterator[ProofStoreLease]:
    root = root.resolve(strict=True)
    directory_flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
    mode = fcntl.LOCK_EX if exclusive else fcntl.LOCK_SH
    with ExitStack() as descriptors:
        worktree_fd = os.open(root, directory_flags)
        descriptors.callback(os.close, worktree_fd)
        # This inode remains locked even when the legacy entry or Git directory rotates.
        fcntl.flock(worktree_fd, mode)
        _require_directory(root, root, worktree_fd)
        path = proof_lock_path(root)
        try:
            git_directory = path.parent.resolve(strict=True)
        except (OSError, RuntimeError) as error:
            raise ProofStoreLockRefused("proof lock Git directory is unavailable") from error
        git_fd = os.open(git_directory, directory_flags)
        descriptors.callback(os.close, git_fd)
        _require_directory(root, root, worktree_fd)
        _require_directory(path.parent, git_directory, git_fd)
        bootstrap = _entry(git_fd, path.name + ".anchor") is None
        flags = os.O_RDWR | os.O_NOFOLLOW | os.O_NONBLOCK
        try:
            lock_fd = os.open(
                path.name, flags | (os.O_CREAT if bootstrap else 0), 0o600, dir_fd=git_fd
            )
        except OSError as error:
            raise ProofStoreLockRefused(
                f"proof lock entry is unavailable or unsafe: {path}"
            ) from error
        descriptors.callback(os.close, lock_fd)
        lease = ProofStoreLease(root, worktree_fd, path, git_directory, git_fd, lock_fd)
        if not stat.S_ISREG(os.fstat(lock_fd).st_mode):
            raise ProofStoreLockRefused(f"proof lock entry is unavailable or unsafe: {path}")
        # The legacy lock still serializes older tooling and first-time anchor creation.
        fcntl.flock(lock_fd, fcntl.LOCK_EX if bootstrap else mode)
        lease.check(require_anchor=not bootstrap)
        if bootstrap:
            if _entry(git_fd, lease.anchor_name) is None:
                os.fsync(lock_fd)
                os.link(
                    path.name,
                    lease.anchor_name,
                    src_dir_fd=git_fd,
                    dst_dir_fd=git_fd,
                    follow_symlinks=False,
                )
                os.fsync(git_fd)
            if not exclusive:
                fcntl.flock(lock_fd, mode)
        lease.check()
        # Close each reference without unlocking any guard's inherited descriptions.
        yield lease
