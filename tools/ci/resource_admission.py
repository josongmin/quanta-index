"""Cooperative, single-slot admission for leaf build and test commands."""

from __future__ import annotations

import argparse
import fcntl
import os
import signal
import stat
import sys
import time
from contextlib import ExitStack, contextmanager
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tools.benchmark.producer_execution import (
    ProducerExecutionError,
    _execute_owned,
    shell_exit_status,
)

DEFAULT_WAIT_SECONDS = 300
DEFAULT_TIMEOUT_SECONDS = 7200
NEXTEST_SHUTDOWN_SECONDS = 15


class AdmissionCancelled(Exception):
    def __init__(self, signum: int):
        self.signum = signum


class AdmissionTimeout(Exception):
    pass


class LiveSink:
    def __init__(self, stream):
        self.stream = stream

    def write(self, data: bytes) -> None:
        self.stream.write(data)
        self.stream.flush()


def positive_integer(value: str) -> int:
    parsed = int(value)
    if parsed < 1:
        raise argparse.ArgumentTypeError("must be a positive integer")
    return parsed


def check_lock(fd: int, path: Path) -> tuple:
    return _check_lock_entry(fd, path.lstat())


def _check_lock_entry(fd: int, named: os.stat_result) -> tuple:
    opened = os.fstat(fd)
    if (
        not stat.S_ISREG(opened.st_mode)
        or not stat.S_ISREG(named.st_mode)
        or opened.st_uid != os.getuid()
        or opened.st_nlink != 1
        or (opened.st_dev, opened.st_ino) != (named.st_dev, named.st_ino)
    ):
        raise ValueError("resource lock must be an owned, singly linked regular file")
    return opened.st_dev, opened.st_ino, opened.st_uid, opened.st_mode, opened.st_nlink


def _try_lock(fd: int) -> bool:
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        return False
    return True


def _wait_remaining(deadline: float) -> float:
    remaining = deadline - time.monotonic()
    if remaining <= 0:
        raise AdmissionTimeout("resource admission wait timed out")
    return remaining


@contextmanager
def _queue_guard(fd: int, queue_fd: int, queue: Path, identity: tuple, deadline: float):
    while True:
        _wait_remaining(deadline)
        if _try_lock(fd):
            break
        time.sleep(min(0.05, _wait_remaining(deadline)))
    try:
        _require_directory(queue_fd, queue, "resource queue")
        if _check_lock_entry(fd, _named(queue_fd, "order.lock")) != identity:
            raise ValueError("resource queue lock identity changed")
        yield
    finally:
        fcntl.flock(fd, fcntl.LOCK_UN)


def _require_directory(fd: int, path: Path, label: str, *, follow_symlinks: bool = False) -> None:
    named = path.stat() if follow_symlinks else path.lstat()
    if not stat.S_ISDIR(named.st_mode) or not os.path.samestat(os.fstat(fd), named):
        raise ValueError(f"{label} identity changed")


def _named(directory: int, name: str) -> os.stat_result:
    return os.stat(name, dir_fd=directory, follow_symlinks=False)


def _unlink_waiter(directory: int, name: str, fd: int) -> None:
    try:
        if os.path.samestat(os.fstat(fd), _named(directory, name)):
            os.unlink(name, dir_fd=directory)
    except FileNotFoundError:
        pass


def _waiters(queue_fd: int) -> list[str]:
    return sorted(
        (entry for entry in os.listdir(queue_fd) if entry.endswith(".waiter")),
        key=lambda entry: int(entry.removesuffix(".waiter")),
    )


def _is_first_waiter(queue_fd: int, ticket: str, ticket_fd: int) -> bool:
    for entry in _waiters(queue_fd):
        if entry == ticket:
            _check_lock_entry(ticket_fd, _named(queue_fd, ticket))
            return True
        try:
            fd = os.open(entry, os.O_RDWR | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=queue_fd)
        except FileNotFoundError:
            continue
        try:
            if not _try_lock(fd):
                return False
            # The owner is gone. Its ticket lock was closed by the kernel.
            try:
                _check_lock_entry(fd, _named(queue_fd, entry))
                _unlink_waiter(queue_fd, entry, fd)
            except FileNotFoundError:
                pass
        finally:
            os.close(fd)
    raise ValueError("resource admission lost its wait ticket")


def _try_slot(fd: int, namespace_fd: int | None) -> bool:
    if namespace_fd is None:
        return _try_lock(fd)
    if not _try_lock(namespace_fd):
        return False
    acquired = False
    try:
        acquired = _try_lock(fd)
        return acquired
    finally:
        if not acquired:
            fcntl.flock(namespace_fd, fcntl.LOCK_UN)


def _acquire_lease(
    lock: Path, fd: int, identity: tuple, deadline: float, namespace_fd: int | None
) -> int:
    queue = lock.with_name(f"{lock.name}.queue")
    queue.mkdir(mode=0o700, exist_ok=True)
    with ExitStack() as cleanup:
        queue_fd = os.open(queue, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        cleanup.callback(os.close, queue_fd)
        if os.fstat(queue_fd).st_uid != os.getuid():
            raise ValueError("resource queue must be an owned directory")
        _require_directory(queue_fd, queue, "resource queue")
        order_fd = os.open(
            "order.lock",
            os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW | os.O_NONBLOCK,
            0o600,
            dir_fd=queue_fd,
        )
        cleanup.callback(os.close, order_fd)
        order_identity = _check_lock_entry(order_fd, _named(queue_fd, "order.lock"))
        with _queue_guard(order_fd, queue_fd, queue, order_identity, deadline):
            pending = _waiters(queue_fd)
            number = int(pending[-1].removesuffix(".waiter")) + 1 if pending else 0
            ticket = f"{number}.waiter"
            ticket_fd = os.open(
                ticket, os.O_RDWR | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600, dir_fd=queue_fd
            )
            cleanup.callback(os.close, ticket_fd)
            cleanup.callback(_unlink_waiter, queue_fd, ticket, ticket_fd)
            fcntl.flock(ticket_fd, fcntl.LOCK_EX)
        print(f"resource admission: waiting lock={lock}", file=sys.stderr, flush=True)
        while True:
            with _queue_guard(order_fd, queue_fd, queue, order_identity, deadline):
                if check_lock(fd, lock) != identity:
                    raise ValueError("resource lock identity changed while waiting")
                if _is_first_waiter(queue_fd, ticket, ticket_fd) and _try_slot(fd, namespace_fd):
                    return time.monotonic_ns()
            time.sleep(min(0.05, _wait_remaining(deadline)))


def run(
    lock: Path,
    wait_seconds: int,
    timeout_seconds: int,
    command: list[str],
    *,
    nextest_shutdown: bool = False,
) -> int:
    """Retain the lease through owned group cleanup, including controller loss."""
    lock = Path(os.path.abspath(lock))
    lock.parent.mkdir(parents=True, exist_ok=True)
    fd = os.open(lock, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW | os.O_NONBLOCK, 0o600)
    waiting_since = time.monotonic_ns()
    acquired_at = None
    namespace_fd = None
    try:
        if lock.name == "build-test.lock" and lock.parent.name == "resource-admission":
            # Preserve one build/test slot on the physical cache root even
            # if its admission directory or legacy lock name is replaced.
            cache_root = lock.parent.parent
            namespace_fd = os.open(
                cache_root.resolve(strict=True), os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
            )
            _require_directory(
                namespace_fd, cache_root, "resource cache root", follow_symlinks=True
            )
        identity = check_lock(fd, lock)
        acquired_at = _acquire_lease(
            lock, fd, identity, time.monotonic() + wait_seconds, namespace_fd
        )
        if namespace_fd is not None:
            _require_directory(
                namespace_fd, cache_root, "resource cache root", follow_symlinks=True
            )
        if check_lock(fd, lock) != identity:
            raise ValueError("resource lock identity changed during admission")
        print(
            f"resource admission: admitted lock={lock} wait_ns={acquired_at - waiting_since}",
            file=sys.stderr,
            flush=True,
        )
        with ExitStack() as output_custody:
            upstream = [namespace_fd] if namespace_fd is not None else []
            if nextest_shutdown:
                # A nested guard keeps the outer producer's pipe writers alive
                # if this admission controller exits before Nextest settles.
                for stream in (sys.stdout, sys.stderr):
                    stream_fd = stream.fileno()
                    if stat.S_ISFIFO(os.fstat(stream_fd).st_mode):
                        duplicate = os.dup(stream_fd)
                        output_custody.callback(os.close, duplicate)
                        upstream.append(duplicate)
            result = _execute_owned(
                command,
                cwd=Path.cwd(),
                env=dict(os.environ),
                timeout=timeout_seconds,
                sinks=(LiveSink(sys.stdout.buffer), LiveSink(sys.stderr.buffer)),
                custody_fds=(fd, *upstream),
                # Nextest owns independent test process groups and normally grants
                # them ten seconds to terminate before escalating to SIGKILL.
                shutdown_grace=NEXTEST_SHUTDOWN_SECONDS if nextest_shutdown else 0,
            )
        if check_lock(fd, lock) != identity:
            raise ValueError("resource lock identity changed during execution")
        if namespace_fd is not None:
            _require_directory(
                namespace_fd, cache_root, "resource cache root", follow_symlinks=True
            )
        return shell_exit_status(result["exit_code"])
    finally:
        # Never unlink: existing waiters must all refer to the same inode.
        # Closing our copy follows guard cleanup; the guard independently keeps
        # its copy until group termination if this controller is killed.
        os.close(fd)
        if namespace_fd is not None:
            os.close(namespace_fd)
        released_at = time.monotonic_ns()
        if acquired_at is not None:
            # Includes child setup and group cleanup, not only child CPU/runtime.
            print(
                f"resource admission: released lock={lock} held_ns={released_at - acquired_at}",
                file=sys.stderr,
                flush=True,
            )
        else:
            print(
                f"resource admission: not-admitted lock={lock} wait_ns={released_at - waiting_since}",
                file=sys.stderr,
                flush=True,
            )


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lock", required=True, type=Path)
    parser.add_argument("--wait-seconds", type=positive_integer, default=DEFAULT_WAIT_SECONDS)
    parser.add_argument("--timeout-seconds", type=positive_integer, default=DEFAULT_TIMEOUT_SECONDS)
    parser.add_argument("--nextest-shutdown", action="store_true")
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args(argv)
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    if not command:
        parser.error("a leaf command is required after --")

    interrupted = False

    def cancel(signum, _frame):
        nonlocal interrupted
        if not interrupted:
            interrupted = True
            raise AdmissionCancelled(signum)

    previous = {sig: signal.signal(sig, cancel) for sig in (signal.SIGTERM, signal.SIGINT)}
    try:
        return run(
            args.lock,
            args.wait_seconds,
            args.timeout_seconds,
            command,
            nextest_shutdown=args.nextest_shutdown,
        )
    except AdmissionCancelled as error:
        print("resource admission: interrupted while waiting", file=sys.stderr)
        return 128 + error.signum
    except KeyboardInterrupt:
        print("resource admission: interrupted", file=sys.stderr)
        return 130
    except AdmissionTimeout as error:
        print(f"resource admission: {error}", file=sys.stderr)
        return 124
    except ProducerExecutionError as error:
        print(f"resource admission: execution failed: {error}", file=sys.stderr)
        if error.kind is not None:
            return error.kind.shell_exit_status
        return 126
    except (OSError, ValueError) as error:
        print(f"resource admission: setup or custody failed: {error}", file=sys.stderr)
        return 126
    finally:
        for sig, handler in previous.items():
            signal.signal(sig, handler)


if __name__ == "__main__":
    raise SystemExit(main())
