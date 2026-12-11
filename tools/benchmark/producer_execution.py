"""Owned POSIX producer execution shared by benchmark adapters."""

from __future__ import annotations

import errno
import os
import select
import selectors
import shutil
import signal
import stat
import struct
import subprocess
import sys
import tempfile
import threading
import time
from contextlib import ExitStack, contextmanager, suppress
from enum import Enum
from pathlib import Path
from typing import TYPE_CHECKING, Callable, NamedTuple

if TYPE_CHECKING:
    from tools.benchmark.evidence import RawFile

CLEANUP_TIMEOUT_SECONDS = 10
_GUARD_ERROR_PREFIX = b"guard-error: "
_TERMINAL_RECORD_LIMIT = 512  # Keep a diagnostic write within POSIX PIPE_BUF.


class ProducerFailureKind(Enum):
    TIMEOUT = "timeout"
    SIGINT = "sigint"
    SIGTERM = "sigterm"

    @property
    def shell_exit_status(self) -> int:
        return {
            ProducerFailureKind.TIMEOUT: 124,
            ProducerFailureKind.SIGINT: 128 + signal.SIGINT,
            ProducerFailureKind.SIGTERM: 128 + signal.SIGTERM,
        }[self]


def shell_exit_status(returncode: int) -> int:
    """Translate subprocess signal return codes for a shell-facing caller."""
    return 128 - returncode if returncode < 0 else returncode


class ProducerExecutionError(ValueError):
    """A producer did not complete under its execution/cleanup contract."""

    def __init__(self, message: str, *, kind: ProducerFailureKind | None = None):
        super().__init__(message)
        self.kind = kind


class ExecutionResult(NamedTuple):
    stdout: RawFile
    stderr: RawFile
    command: dict


@contextmanager
def transient_log_dir(prefix: str):
    """Yield a fresh external log directory retained only for failures.

    Successful executions are fully consumed inside the block, so their raw
    files are removed on exit. Any exception (execution or consumption)
    retains the directory because failure notes cite its path as evidence.
    """
    log_dir = Path(tempfile.mkdtemp(prefix=prefix)).resolve()
    yield log_dir
    shutil.rmtree(log_dir)


@contextmanager
def _child_exit_notifications():
    """Wake the private guard on SIGCHLD, including exits during Popen.

    The pipe is installed before spawning and is nonblocking at both ends.
    A full pipe already represents a pending wakeup; terminal status is always
    obtained from waitpid through Popen.poll, never from the notification byte.
    """
    read_fd, write_fd = os.pipe()
    try:
        os.set_blocking(read_fd, False)
        os.set_blocking(write_fd, False)
        previous_handler = signal.signal(signal.SIGCHLD, lambda *_: None)
        previous_wakeup = None
        previous_mask = None
        try:
            previous_wakeup = signal.set_wakeup_fd(write_fd, warn_on_full_buffer=False)
            # Popen inherits the controlling thread's signal mask. A blocked
            # SIGCHLD must not turn an exited child into a timeout.
            previous_mask = signal.pthread_sigmask(signal.SIG_UNBLOCK, {signal.SIGCHLD})
            yield read_fd
        finally:
            try:
                if previous_mask is not None:
                    signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask)
                if previous_wakeup is not None:
                    signal.set_wakeup_fd(previous_wakeup)
            finally:
                signal.signal(signal.SIGCHLD, previous_handler)
    finally:
        os.close(read_fd)
        os.close(write_fd)


def _session_members(timeout: float) -> dict[int, int]:
    """Find live members of the guard's private session, including other groups."""
    owner = os.getpid()
    members = {}
    if sys.platform == "linux":
        with os.scandir("/proc") as entries:
            for entry in entries:
                if not entry.name.isascii() or not entry.name.isdecimal():
                    continue
                pid = int(entry.name)
                if pid == owner:
                    continue
                try:
                    row = Path(entry.path, "stat").read_bytes().rpartition(b") ")[2].split()
                except (FileNotFoundError, ProcessLookupError):
                    continue
                except PermissionError:
                    try:
                        if os.getsid(pid) != owner:
                            continue
                    except ProcessLookupError:
                        continue
                    raise
                if len(row) < 4:
                    try:
                        if os.getsid(pid) != owner:
                            continue
                    except ProcessLookupError:
                        continue
                    raise ValueError(f"incomplete process stat for session member {pid}")
                if row[0] not in (b"Z", b"X") and int(row[3]) == owner:
                    members[pid] = int(row[2])
        return members

    rows = subprocess.check_output(
        ["ps", "-A", "-o", "pid=", "-o", "stat="],
        env={"PATH": os.defpath, "LC_ALL": "C"},
        start_new_session=True,
        timeout=timeout,
    )
    for row in rows.splitlines():
        pid, state = row.split()
        pid = int(pid)
        if pid == owner or state.startswith(b"Z"):
            continue
        try:
            if os.getsid(pid) == owner:
                members[pid] = os.getpgid(pid)
        except ProcessLookupError:
            continue
    return members


class _SessionCensus:
    def __init__(self, terminal: int):
        self.terminal = terminal
        self.members: dict[int, int] = {}
        self._reported = False

    def observe(self, timeout: float) -> dict[int, int] | None:
        try:
            self.members = _session_members(timeout)
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            self.report(f"owned producer session census failed: {type(error).__name__}: {error}")
            return None
        return self.members

    def report(self, message: str) -> None:
        if self._reported:
            return
        self._reported = True
        record = _GUARD_ERROR_PREFIX + message.encode(errors="replace")
        with suppress(OSError):
            os.write(self.terminal, record[: _TERMINAL_RECORD_LIMIT - 4])


def _signal_session_member(pid: int, signum: int) -> None:
    pidfd = None
    try:
        if hasattr(os, "pidfd_open") and hasattr(signal, "pidfd_send_signal"):
            try:
                pidfd = os.pidfd_open(pid)
            except OSError as error:
                if error.errno != errno.ENOSYS:
                    raise
        if os.getsid(pid) == os.getpid():
            if pidfd is None:
                os.kill(pid, signum)
            else:
                signal.pidfd_send_signal(pidfd, signum)
    except ProcessLookupError:
        pass
    finally:
        if pidfd is not None:
            os.close(pidfd)


def _observe_output_writers(
    watch, pending: set[int], *, orphaned: bool, census: _SessionCensus
) -> bool | None:
    try:
        for fd, events in watch.poll(0):
            if events & select.POLLHUP:
                # The live controller can still read buffered bytes after HUP.
                watch.unregister(fd)
                pending.remove(fd)
            elif events & (select.POLLERR | select.POLLNVAL):
                raise OSError(errno.EIO, f"cannot observe producer output descriptor {fd}")
            elif events & select.POLLIN and orphaned:
                with suppress(BlockingIOError):
                    os.read(fd, 65536)
    except OSError as error:
        census.report(f"owned producer output settlement could not be observed: {error}")
        return None
    return not pending


def _settle_graceful_child(
    child: subprocess.Popen,
    signum: int,
    grace: int,
    parent_gone: Callable[[float | None], bool],
    census: _SessionCensus,
    watch,
    pending_outputs: set[int],
) -> None:
    """Escalate within a deadline and keep leases until settlement is observable."""
    grace_deadline = time.monotonic() + grace
    cleanup_deadline = grace_deadline + CLEANUP_TIMEOUT_SECONDS
    empty_session = False
    notified = set()
    try:
        os.killpg(os.getpid(), signum)
    except OSError as error:
        census.report(f"cannot signal owned process group: {error}")
        try:
            child.send_signal(signum)
        except OSError as child_error:
            census.report(f"cannot stop owned direct child {child.pid}: {child_error}")
    while True:
        orphaned = parent_gone(0)
        direct_exit = child.poll() is not None
        now = time.monotonic()
        forced = now >= grace_deadline
        overdue = now >= cleanup_deadline
        if overdue:
            census.report("owned producer session settlement unproven after the shutdown deadline")
        deadline = cleanup_deadline if forced else grace_deadline
        # Bound any one ps call even when retaining custody past the deadline.
        observed = census.observe(1.0 if overdue else min(1.0, deadline - now))
        members = census.members
        outputs_closed = _observe_output_writers(
            watch, pending_outputs, orphaned=orphaned, census=census
        )
        empty = observed is not None and direct_exit and not observed and outputs_closed is True
        if empty and empty_session:
            return
        # A single process-table walk can race the last descendant's fork.
        empty_session = empty
        if forced and not direct_exit:
            try:
                child.kill()
            except OSError as error:
                census.report(f"cannot stop owned direct child {child.pid}: {error}")
        for pid, group in members.items():
            try:
                if forced and (direct_exit or pid != child.pid):
                    _signal_session_member(pid, signal.SIGKILL)
                elif not forced and direct_exit and group != os.getpid() and pid not in notified:
                    # A listing command can exit without forwarding to its test-list group.
                    _signal_session_member(pid, signum)
                    notified.add(pid)
            except OSError as error:
                census.report(f"cannot signal owned session member {pid}: {error}")
        parent_gone(1.0 if overdue else min(0.05, max(0.0, deadline - time.monotonic())))


def _owned_child(
    lifeline: int,
    terminal: int,
    argv: list[str],
    *,
    shutdown_grace: int = 0,
    outputs: tuple[int, ...] = (),
    python_fd: int | None = None,
) -> int:
    """Keep nested groups tied to their actual parent's descriptor lifetime."""
    if os.getpid() != os.getpgrp() or os.getpid() != os.getsid(0):
        raise ProducerExecutionError("owned child requires its private session")
    if (
        lifeline < 3
        or terminal < 3
        or lifeline == terminal
        or not stat.S_ISFIFO(os.fstat(lifeline).st_mode)
        or not stat.S_ISFIFO(os.fstat(terminal).st_mode)
        or not argv
    ):
        raise ProducerExecutionError("owned child requires distinct pipes and a command")

    pending_shutdown = None
    if shutdown_grace:
        # The controller signals the guard. Keep the first request until the
        # guard can cancel the launch or signal the whole command group.
        def remember_shutdown(signum, _frame):
            nonlocal pending_shutdown
            if pending_shutdown is None:
                pending_shutdown = signum

        for signum in (signal.SIGTERM, signal.SIGINT):
            signal.signal(signum, remember_shutdown)

    with (
        _child_exit_notifications() as notifications,
        selectors.DefaultSelector() as watch,
        ExitStack() as setup,
    ):
        watch.register(lifeline, selectors.EVENT_READ)
        watch.register(notifications, selectors.EVENT_READ)
        orphaned = False
        notification_failed = False
        census = _SessionCensus(terminal)
        lifeline_watch = None

        def parent_gone(timeout: float | None = 0) -> bool:
            nonlocal orphaned, notification_failed
            if notification_failed:
                if timeout:
                    time.sleep(timeout)
                if not orphaned:
                    # The notification failure starts shutdown, but only actual
                    # lifeline EOF transfers ownership of the output reads.
                    try:
                        orphaned = any(
                            events & select.POLLHUP for _, events in lifeline_watch.poll(0)
                        )
                    except OSError as error:
                        census.report(f"cannot observe producer lifeline EOF: {error}")
                return orphaned
            try:
                for key, _ in watch.select(timeout):
                    if key.fd == lifeline:
                        if os.read(lifeline, 1):
                            raise ProducerExecutionError("unexpected parent-liveness pipe data")
                        watch.unregister(lifeline)
                        orphaned = True
                    if key.fd == notifications:
                        # Coalesced or unrelated SIGCHLD events only request another poll.
                        while True:
                            try:
                                if not os.read(notifications, 4096):
                                    raise ProducerExecutionError("child notification pipe closed")
                            except BlockingIOError:
                                break
            except (OSError, ValueError) as error:
                if not shutdown_grace:
                    raise
                census.report(f"owned producer notification failed: {error}")
                # The controller can no longer certify the run. Settle by polling
                # the child, session members and output pipes while keeping custody.
                notification_failed = True
            return orphaned

        output_writers = None
        pending_outputs = set()
        discarded = None
        if shutdown_grace:
            # Prepare both observation paths before permitting the command to start.
            try:
                lifeline_watch = select.poll()
                lifeline_watch.register(lifeline, select.POLLHUP)
                output_writers = select.poll()
                pending_outputs = set(outputs)
                for fd in pending_outputs:
                    output_writers.register(fd, select.POLLIN)
                discarded = setup.enter_context(open(os.devnull, "wb"))
            except OSError as error:
                census.report(f"cannot prepare owned producer output observation: {error}")
                return 125

        # Never launch work after the controlling descriptor has already closed.
        if parent_gone() or notification_failed:
            return 125
        child = None
        result = None
        if pending_shutdown is None:
            if python_fd is None:
                child = subprocess.Popen(argv, close_fds=True)
            else:
                child = subprocess.Popen(
                    argv, executable=_held_python(python_fd), pass_fds=(python_fd,)
                )
        else:
            result = -pending_shutdown
        if discarded is not None:
            # Only the command tree should keep these pipes open. A launcher
            # can exit before its Nextest descendant has finished shutdown.
            for fd in (sys.stdout.fileno(), sys.stderr.fileno()):
                try:
                    os.dup2(discarded.fileno(), fd)
                except OSError as error:
                    with suppress(OSError):
                        os.close(fd)
                    census.report(f"cannot release guard copy of producer output {fd}: {error}")
                    pending_shutdown = pending_shutdown or signal.SIGTERM
        reported = False
        settled = False
        empty_session = False
        try:
            while True:
                lost_parent = parent_gone()
                if output_writers is not None and (
                    lost_parent
                    or notification_failed
                    or (child is not None and pending_shutdown is not None)
                ):
                    if child is not None:
                        _settle_graceful_child(
                            child,
                            pending_shutdown or signal.SIGTERM,
                            shutdown_grace,
                            parent_gone,
                            census,
                            output_writers,
                            pending_outputs,
                        )
                    settled = True
                    return 0
                if lost_parent:
                    # This live session leader pins the group identity. Descendant
                    # owners observe EOF too, so nested owned sessions cascade.
                    os.killpg(os.getpid(), signal.SIGKILL)
                if child is not None and not reported:
                    result = child.poll()
                if result is not None and not reported:
                    if output_writers is not None and child is not None:
                        members = census.observe(CLEANUP_TIMEOUT_SECONDS)
                        outputs_closed = _observe_output_writers(
                            output_writers, pending_outputs, orphaned=False, census=census
                        )
                        if members is None or outputs_closed is None:
                            pending_shutdown = pending_shutdown or signal.SIGTERM
                            continue
                        empty = not members and outputs_closed
                        if not (empty and empty_session):
                            empty_session = empty
                            parent_gone(0.05)
                            continue
                        if parent_gone() or notification_failed or pending_shutdown is not None:
                            continue
                    # Publish the actual exit status or the cancelled launch.
                    record = struct.pack("!i", result)
                    try:
                        written = os.write(terminal, record)
                    except BrokenPipeError:
                        if shutdown_grace and parent_gone():
                            continue
                        raise
                    if written != len(record):
                        raise ProducerExecutionError("incomplete child terminal record")
                    if output_writers is not None and child is not None:
                        # Only the guard certifies graceful session settlement.
                        settled = True
                        return 0
                    reported = True
                # Both exit and controller loss wake this wait immediately.
                # The guard remains alive after publishing, pinning the group
                # identity until the controller performs custody cleanup.
                parent_gone(None)
        finally:
            # Unexpected guard failure also terminates its owned group. It has no
            # valid terminal record and therefore cannot establish completion.
            if not settled:
                os.killpg(os.getpid(), signal.SIGKILL)


def _output_streams(process: subprocess.Popen, sinks: tuple) -> tuple:
    # Keep the Rust front door usable with the system Python 3.9 as well as
    # the project interpreter. There are exactly two streams, never truncation.
    if len(sinks) != 2:
        raise ProducerExecutionError("owned execution requires exactly two output sinks")
    return ((process.stdout, sinks[0]), (process.stderr, sinks[1]))


def _wait_for_terminal(
    process: subprocess.Popen,
    terminal: int,
    interrupted_fd: int | None,
    sinks: tuple,
    timeout: float,
) -> bytes:
    """Drain pipes without reaping the group leader before custody cleanup.

    Even an externally killed leader retains its child PID until the
    controller calls wait. No poll/wait/communicate may precede group kill:
    otherwise a replacement group could reuse its identity.
    """
    deadline = time.monotonic() + timeout
    output = {
        stream.fileno(): (stream, sink)
        for stream, sink in _output_streams(process, sinks)
        if not stream.closed
    }
    with selectors.DefaultSelector() as watch:
        for fd in (terminal, *output):
            watch.register(fd, selectors.EVENT_READ)
        if interrupted_fd is not None:
            watch.register(interrupted_fd, selectors.EVENT_READ)
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise subprocess.TimeoutExpired("owned producer terminal", timeout)
            for key, _ in watch.select(remaining):
                fd = key.fd
                if fd == interrupted_fd:
                    _raise_interruption(fd)
                try:
                    block = os.read(fd, _TERMINAL_RECORD_LIMIT if fd == terminal else 65536)
                except BlockingIOError:
                    continue
                if fd == terminal:
                    return block
                if block:
                    output[fd][1].write(block)
                else:
                    watch.unregister(fd)
                    output[fd][0].close()
                    del output[fd]


def _raise_interruption(fd: int) -> None:
    kind = os.read(fd, 1)
    if kind == b"I":
        raise KeyboardInterrupt()
    if kind == b"T":
        raise ProducerExecutionError(
            "benchmark producer interrupted by SIGTERM", kind=ProducerFailureKind.SIGTERM
        )
    raise ProducerExecutionError("invalid benchmark interruption notification")


def _drain_output(
    process: subprocess.Popen, sinks: tuple, timeout: float, interrupted_fd: int | None = None
) -> None:
    """Drain the remaining pipe bytes without whole-output buffers."""
    deadline = time.monotonic() + timeout
    with selectors.DefaultSelector() as watch:
        for stream, sink in _output_streams(process, sinks):
            if not stream.closed:
                watch.register(stream, selectors.EVENT_READ, sink)
        if interrupted_fd is not None:
            watch.register(interrupted_fd, selectors.EVENT_READ)
        while len(watch.get_map()) > (interrupted_fd is not None):
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise subprocess.TimeoutExpired("owned producer pipe drain", timeout)
            for key, _ in watch.select(remaining):
                if key.fd == interrupted_fd:
                    _raise_interruption(key.fd)
                try:
                    block = os.read(key.fd, 65536)
                except BlockingIOError:
                    continue
                if block:
                    key.data.write(block)
                else:
                    watch.unregister(key.fileobj)
                    key.fileobj.close()


def _guard_error(raw: bytes) -> str | None:
    # A diagnostic can follow a terminal status if cleanup began after that status.
    for offset in (0, 4):
        record = raw[offset:]
        if record.startswith(_GUARD_ERROR_PREFIX):
            return record[len(_GUARD_ERROR_PREFIX) :].decode(errors="replace")
    return None


def _child_result(raw: bytes) -> int:
    error = _guard_error(raw)
    if error is not None:
        raise ProducerExecutionError(error)
    if len(raw) != 4:
        raise ProducerExecutionError("owned producer terminated without a valid terminal record")
    result = struct.unpack("!i", raw)[0]
    if result < -(signal.NSIG - 1) or result > 255:
        raise ProducerExecutionError("owned producer supplied an invalid exit code")
    return result


def _terminal_result(returncode: int, raw: bytes, *, graceful: bool = False) -> int:
    """Require the termination status owned by the selected custody mode."""
    if returncode != (0 if graceful else -signal.SIGKILL):
        raise ProducerExecutionError("owned producer terminated without a valid terminal record")
    return _child_result(raw)


def _cleanup(process: subprocess.Popen, sinks: tuple) -> str | None:
    """Bound pipe drain and direct-child reaping after killing the owned group.

    A process that escapes this group is not contained. A retained pipe must
    still produce an explicit incomplete-cleanup failure, never an endless
    wait or completed execution. Repeated cancellation cannot abort cleanup.
    """
    deadline = time.monotonic() + CLEANUP_TIMEOUT_SECONDS
    previous = {sig: signal.signal(sig, signal.SIG_IGN) for sig in (signal.SIGTERM, signal.SIGINT)}
    errors = []
    try:
        if getattr(process, "returncode", None) is None:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            except OSError as error:
                errors.append(f"process-group kill failed: {error}")
        drained = False
        try:
            _drain_output(process, sinks, max(0.0, deadline - time.monotonic()))
            drained = True
        except subprocess.TimeoutExpired:
            errors.append("pipe drain deadline exceeded")
        except (OSError, ValueError) as error:
            errors.append(f"pipe drain failed: {error}")
        if not drained:
            for stream in (process.stdout, process.stderr):
                if stream is not None:
                    try:
                        stream.close()
                    except OSError as error:
                        errors.append(f"pipe close failed: {error}")
        try:
            process.wait(timeout=max(0.0, deadline - time.monotonic()))
        except subprocess.TimeoutExpired:
            errors.append("direct-child reap deadline exceeded")
        except OSError as error:
            errors.append(f"direct-child reap failed: {error}")
        return "; ".join(errors) if errors else None
    finally:
        for sig, handler in previous.items():
            signal.signal(sig, handler)


def _held_python(fd: int) -> str:
    if sys.platform != "linux" or type(fd) is not int or fd < 3:
        raise ProducerExecutionError("held Python execution requires a Linux interpreter FD")
    try:
        held, running = os.fstat(fd), os.stat("/proc/self/exe")
    except OSError as error:
        raise ProducerExecutionError("cannot read held Python interpreter identity") from error
    if not os.path.samestat(held, running):
        raise ProducerExecutionError("held Python descriptor differs from the running interpreter")
    return f"/proc/self/fd/{fd}"


def _execute_owned(
    argv: list[str],
    *,
    cwd: Path,
    env: dict[str, str],
    timeout: int,
    sinks: tuple,
    custody_fds: tuple[int, ...] = (),
    shutdown_grace: int = 0,
    before_launch: Callable[[], None] | None = None,
    python_fd: int | None = None,
) -> dict:
    if os.name != "posix" or not hasattr(os, "killpg"):
        raise ProducerExecutionError("benchmark execution requires POSIX process-group custody")
    if threading.current_thread() is not threading.main_thread():
        raise ProducerExecutionError("benchmark execution requires the signal-owning main thread")
    if signal.getsignal(signal.SIGCHLD) != signal.SIG_DFL:
        raise ProducerExecutionError("benchmark execution requires default SIGCHLD reaping custody")
    if type(timeout) is not int or timeout < 1:
        raise ProducerExecutionError("producer timeout must be a positive integer")
    if len(sinks) != 2:
        raise ProducerExecutionError("owned execution requires exactly two output sinks")
    if type(shutdown_grace) is not int or shutdown_grace < 0:
        raise ProducerExecutionError("producer shutdown grace must be a nonnegative integer")
    if (
        type(custody_fds) is not tuple
        or any(type(fd) is not int or fd < 3 for fd in custody_fds)
        or len(set(custody_fds)) != len(custody_fds)
    ):
        raise ProducerExecutionError("custody descriptors must be distinct open nonstandard FDs")
    for fd in custody_fds:
        os.fstat(fd)
    python_options = {}
    python_fds = ()
    if python_fd is not None:
        if not shutdown_grace or not argv or argv[0] != sys.executable or python_fd in custody_fds:
            raise ProducerExecutionError("held Python requires a graceful Python command")
        python_options["executable"] = _held_python(python_fd)
        python_fds = (python_fd,)
    started = time.monotonic_ns()
    deadline = time.monotonic() + timeout
    process, interrupted, terminal_raw = None, None, None
    cleaning, communicated = False, False
    lifeline_read, lifeline_write = os.pipe()
    try:
        terminal_read, terminal_write = os.pipe()
    except BaseException:
        os.close(lifeline_read)
        os.close(lifeline_write)
        raise
    try:
        interrupted_read, interrupted_write = os.pipe()
    except BaseException:
        for fd in (lifeline_read, lifeline_write, terminal_read, terminal_write):
            os.close(fd)
        raise

    def on_interrupt(_signum, _frame):
        nonlocal interrupted
        if interrupted is not None:
            return
        interrupted = "SIGINT" if _signum == signal.SIGINT else "SIGTERM"
        if process is not None and not cleaning and not communicated:
            # A raising handler can consume a stdout block between read and
            # sink.write. Wake the owner loop after the current block is saved.
            try:
                os.write(interrupted_write, b"I" if interrupted == "SIGINT" else b"T")
            except BlockingIOError:
                pass

    previous = {sig: signal.signal(sig, on_interrupt) for sig in (signal.SIGTERM, signal.SIGINT)}
    outputs = ExitStack()
    try:
        os.set_blocking(terminal_read, False)
        os.set_blocking(interrupted_write, False)
        if interrupted == "SIGINT":
            raise KeyboardInterrupt()
        if interrupted == "SIGTERM":
            raise ProducerExecutionError(
                "benchmark producer interrupted during spawn", kind=ProducerFailureKind.SIGTERM
            )
        with ExitStack() as spawn_fds:
            reads = []
            writes = [subprocess.PIPE, subprocess.PIPE]
            mode = "--owned-child"
            shutdown_args = []
            if shutdown_grace:
                # The guard can drain the command's output after this reader dies.
                mode = "--owned-child-graceful"
                writes = []
                for _ in range(2):
                    read, write = os.pipe()
                    spawn_fds.callback(os.close, write)
                    reads.append(outputs.enter_context(os.fdopen(read, "rb")))
                    os.set_blocking(read, False)
                    writes.append(write)
                shutdown_args = [str(shutdown_grace), *(str(stream.fileno()) for stream in reads)]
                if python_fd is not None:
                    mode = "--owned-python-child-graceful"
                    shutdown_args.append(str(python_fd))
            if before_launch is not None:
                before_launch()
                if interrupted == "SIGINT":
                    raise KeyboardInterrupt()
                if interrupted == "SIGTERM":
                    raise ProducerExecutionError(
                        "benchmark producer interrupted during spawn",
                        kind=ProducerFailureKind.SIGTERM,
                    )
                if time.monotonic() >= deadline:
                    raise subprocess.TimeoutExpired(argv, timeout)
            process = subprocess.Popen(
                [
                    sys.executable,
                    "-I",
                    str(Path(__file__).resolve()),
                    mode,
                    str(lifeline_read),
                    str(terminal_write),
                    *shutdown_args,
                    *argv,
                ],
                cwd=cwd,
                env=env,
                stdout=writes[0],
                stderr=writes[1],
                start_new_session=True,
                # The guard retains the leases and gives the command only stdio and its executable.
                pass_fds=(
                    lifeline_read,
                    terminal_write,
                    *custody_fds,
                    *python_fds,
                    *(stream.fileno() for stream in reads),
                ),
                **python_options,
            )
            if shutdown_grace:
                process.stdout, process.stderr = reads
        os.close(lifeline_read)
        lifeline_read = None
        os.close(terminal_write)
        terminal_write = None
        if interrupted == "SIGINT":
            raise KeyboardInterrupt()
        if interrupted == "SIGTERM":
            raise ProducerExecutionError(
                "benchmark producer interrupted during spawn", kind=ProducerFailureKind.SIGTERM
            )
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise subprocess.TimeoutExpired(argv, timeout)
        terminal_raw = _wait_for_terminal(
            process, terminal_read, interrupted_read, sinks, remaining
        )
        _child_result(terminal_raw)
        if shutdown_grace and interrupted == "SIGINT":
            raise KeyboardInterrupt()
        if shutdown_grace and interrupted == "SIGTERM":
            raise ProducerExecutionError(
                "benchmark producer interrupted by SIGTERM", kind=ProducerFailureKind.SIGTERM
            )
        if shutdown_grace:
            _drain_output(process, sinks, max(0.0, deadline - time.monotonic()), interrupted_read)
            os.close(lifeline_write)
            lifeline_write = None
        else:
            # Its unreaped PID pins the non-graceful group until the kill.
            os.killpg(process.pid, signal.SIGKILL)
            _drain_output(process, sinks, max(0.0, deadline - time.monotonic()))
        process.wait(timeout=max(0.0, deadline - time.monotonic()))
        communicated = True
    except BaseException as exc:
        cleaning = True
        shutdown_error = None
        guard_error = None
        if process is not None and not communicated and shutdown_grace:
            signum = signal.SIGINT if interrupted == "SIGINT" else signal.SIGTERM
            try:
                shutdown_deadline = time.monotonic() + shutdown_grace + 2 * CLEANUP_TIMEOUT_SECONDS
                with suppress(ProcessLookupError):
                    os.kill(process.pid, signum)
                _drain_output(process, sinks, max(0.0, shutdown_deadline - time.monotonic()))
                # Only the guard may read after losing the controlling pipe.
                if lifeline_write is not None:
                    os.close(lifeline_write)
                    lifeline_write = None
                if process.wait(timeout=max(0.0, shutdown_deadline - time.monotonic())) != 0:
                    raise ProducerExecutionError("owned session guard did not report settlement")
                communicated = True
            except (OSError, ValueError, subprocess.TimeoutExpired) as error:
                shutdown_error = f"graceful shutdown did not settle: {error}"
                if process.returncode is None:
                    shutdown_error += f"; guard PID {process.pid} retains custody while alive"
            with suppress(BlockingIOError):
                guard_error = _guard_error(os.read(terminal_read, _TERMINAL_RECORD_LIMIT))
            # A failed drain or reap is not permission to kill the graceful guard.
            # Finally closes the lifeline so it can continue settling on its own.
        cleanup_error = (
            _cleanup(process, sinks)
            if process is not None and not communicated and not shutdown_grace
            else None
        )
        timed_out = isinstance(exc, subprocess.TimeoutExpired)
        if timed_out:
            primary = f"benchmark producer timed out: {argv!r}"
            kind = ProducerFailureKind.TIMEOUT
        elif isinstance(exc, KeyboardInterrupt):
            primary = "benchmark producer interrupted by SIGINT"
            kind = ProducerFailureKind.SIGINT
        else:
            primary = str(exc)
            kind = exc.kind if isinstance(exc, ProducerExecutionError) else None
        new_guard_error = guard_error is not None and guard_error != primary
        if new_guard_error:
            primary = f"{primary}; {guard_error}"
        if cleanup_error is not None or shutdown_error is not None:
            detail = "; ".join(error for error in (shutdown_error, cleanup_error) if error)
            raise ProducerExecutionError(
                f"{primary}; incomplete cleanup: {detail}", kind=kind
            ) from exc
        if timed_out or new_guard_error:
            raise ProducerExecutionError(primary, kind=kind) from exc
        raise
    finally:
        outputs.close()
        for sig, handler in previous.items():
            signal.signal(sig, handler)
        if lifeline_read is not None:
            os.close(lifeline_read)
        if lifeline_write is not None:
            os.close(lifeline_write)
        if terminal_write is not None:
            os.close(terminal_write)
        os.close(terminal_read)
        os.close(interrupted_read)
        os.close(interrupted_write)
    result = _terminal_result(process.returncode, terminal_raw, graceful=bool(shutdown_grace))
    if interrupted == "SIGINT":
        raise KeyboardInterrupt()
    if interrupted == "SIGTERM":
        raise ProducerExecutionError(
            "benchmark producer interrupted by SIGTERM", kind=ProducerFailureKind.SIGTERM
        )
    return {
        "argv": argv,
        "cwd": str(cwd),
        "status": "completed",
        "exit_code": result,
        "timeout_seconds": timeout,
        "wall_ms": (time.monotonic_ns() - started) // 1_000_000,
    }


def execute(
    argv: list[str],
    *,
    cwd: Path,
    env: dict[str, str],
    timeout: int,
    log_dir: Path,
    log_dir_fd: int | None = None,
    custody_fds: tuple[int, ...] = (),
    shutdown_grace: int = 0,
    record_output: Callable[[RawFile], None] | None = None,
    before_launch: Callable[[], None] | None = None,
    python_fd: int | None = None,
) -> ExecutionResult:
    """Retain bounded file-backed output for every launched execution epoch.

    The caller owns a fresh external log directory. Failed executions never
    return a success value; their raw files and execution record remain there.
    On success, record_output receives the writer's verified execution record.
    """
    # Keep the isolated owned-child entrypoint independent of import search paths.
    if __package__:
        from .evidence import RawWriter, canonical_json, write_raw_file
    else:
        from evidence import RawWriter, canonical_json, write_raw_file

    output_options = {"parent_fd": log_dir_fd} if log_dir_fd is not None else {}
    launch_options = {"before_launch": before_launch} if before_launch is not None else {}
    if python_fd is not None:
        launch_options["python_fd"] = python_fd
    with ExitStack() as stack:
        sinks = tuple(
            stack.enter_context(RawWriter(log_dir / name, **output_options))
            for name in ("stdout", "stderr")
        )
        command, primary = None, None
        try:
            command = _execute_owned(
                argv,
                cwd=cwd,
                env=env,
                timeout=timeout,
                sinks=sinks,
                custody_fds=custody_fds,
                shutdown_grace=shutdown_grace,
                **launch_options,
            )
        except BaseException as error:
            primary = error
        refs, failures = [], []
        for sink in sinks:
            try:
                refs.append(sink.finish())
            except (OSError, ValueError) as error:
                refs.append(None)
                failures.append(f"{sink.path.name}: {error}")
        if primary is None and command is not None and command["exit_code"] != 0:
            detail = ""
            if refs[1] is not None:
                try:
                    detail = refs[1].tail(4000).decode(errors="replace")
                except (OSError, ValueError) as error:
                    failures.append(f"stderr tail: {error}")
            primary = ProducerExecutionError(
                f"benchmark producer failed with exit {command['exit_code']}: {detail}"
            )
        failed = primary is not None or bool(failures)
        record = {
            "status": "failed" if failed else "completed",
            "command": command,
            "request": {"argv": argv, "cwd": str(cwd), "timeout_seconds": timeout},
            "error_type": type(primary).__name__ if primary is not None else None,
            "output_errors": failures,
            "raw": [
                {
                    "path": str(sink.path),
                    "sha256": ref.sha256 if ref else None,
                    "bytes": ref.size if ref else None,
                }
                for sink, ref in zip(sinks, refs, strict=True)
            ],
        }
        try:
            record_ref = write_raw_file(
                log_dir / "execution.json", [canonical_json(record).encode()], **output_options
            )
        except (OSError, ValueError) as error:
            failures.append(f"execution record: {error}")
        if failures:
            if isinstance(primary, ProducerExecutionError):
                kind = primary.kind
            elif isinstance(primary, KeyboardInterrupt):
                kind = ProducerFailureKind.SIGINT
            else:
                kind = None
            raise ProducerExecutionError(
                f"{primary or 'producer output could not be sealed'}; retained logs at {log_dir}; "
                + "; ".join(failures),
                kind=kind,
            ) from primary
        if primary is not None:
            primary.add_note(f"retained execution logs: {log_dir}")
            raise primary
        if record_output is not None:
            record_output(record_ref)
        return ExecutionResult(refs[0], refs[1], command)


if __name__ == "__main__":
    if len(sys.argv) < 5 or sys.argv[1] not in {
        "--owned-child",
        "--owned-child-graceful",
        "--owned-python-child-graceful",
    }:
        raise SystemExit("internal owned-child entrypoint only")
    if sys.argv[1] != "--owned-child":
        python_child = sys.argv[1] == "--owned-python-child-graceful"
        command_start = 8 if python_child else 7
        raise SystemExit(
            _owned_child(
                int(sys.argv[2]),
                int(sys.argv[3]),
                sys.argv[command_start:],
                shutdown_grace=int(sys.argv[4]),
                outputs=(int(sys.argv[5]), int(sys.argv[6])),
                python_fd=int(sys.argv[7]) if python_child else None,
            )
        )
    raise SystemExit(_owned_child(int(sys.argv[2]), int(sys.argv[3]), sys.argv[4:]))
