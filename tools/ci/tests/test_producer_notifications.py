"""Child terminal status uses notifications without relaxing process custody."""

import fcntl
import hashlib
import json
import os
import selectors
import signal
import struct
import subprocess
import sys
import time
from contextlib import ExitStack, suppress
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools/benchmark"))
import producer_execution as execution


@pytest.mark.parametrize(
    "command,expected",
    [
        ("import os; os._exit(0)", 0),
        ("import os; os._exit(7)", 7),
        ("import time; time.sleep(0.02)", 0),
        ("import os,signal; os.kill(os.getpid(),signal.SIGTERM)", -signal.SIGTERM),
        pytest.param(None, -signal.SIGTERM, id="prelaunch-term"),
    ],
)
@pytest.mark.parametrize("blocked_sigchld", [False, True])
def test_guard_uses_unbounded_event_wait_and_preserves_terminal_status(
    tmp_path, command, expected, blocked_sigchld
):
    """Reject periodic polling deterministically, independently of host speed."""
    lifeline_read, lifeline_write = os.pipe()
    terminal_read, terminal_write = os.pipe()
    trace_read, trace_write = os.pipe()
    cancel_before_launch = command is None
    marker = tmp_path / "started"
    if cancel_before_launch:
        command = f"from pathlib import Path; Path({str(marker)!r}).touch()"
    script = f"""
import contextlib, json, os, selectors, signal, subprocess, sys
sys.path.insert(0, {str(Path(execution.__file__).parent)!r})
import producer_execution as execution
OriginalSelector = selectors.DefaultSelector
class EventOnlySelector(OriginalSelector):
    def select(self, timeout=None):
        os.write({trace_write}, (json.dumps(timeout) + '\\n').encode())
        if timeout not in (None, 0):
            raise RuntimeError('periodic polling is forbidden')
        return super().select(timeout)
execution.selectors.DefaultSelector = EventOnlySelector
original_popen = subprocess.Popen
def checked_popen(*args, **kwargs):
    if signal.getsignal(signal.SIGCHLD) == signal.SIG_DFL:
        raise RuntimeError('SIGCHLD handler must precede spawn')
    wakeup = signal.set_wakeup_fd(-1)
    signal.set_wakeup_fd(wakeup)
    if wakeup < 0:
        raise RuntimeError('wakeup pipe must precede spawn')
    return original_popen(*args, **kwargs)
execution.subprocess.Popen = checked_popen
if {blocked_sigchld!r}:
    signal.pthread_sigmask(signal.SIG_BLOCK, {{signal.SIGCHLD}})
if {cancel_before_launch!r}:
    original_notifications = execution._child_exit_notifications
    @contextlib.contextmanager
    def signal_before_spawn():
        with original_notifications() as notifications:
            os.kill(os.getpid(), signal.SIGTERM)
            yield notifications
    execution._child_exit_notifications = signal_before_spawn
execution._owned_child({lifeline_read}, {terminal_write}, [sys.executable, '-c', {command!r}],
                       shutdown_grace={5 if cancel_before_launch else 0})
"""
    process = None
    try:
        process = subprocess.Popen(
            [sys.executable, "-c", script],
            start_new_session=True,
            pass_fds=(lifeline_read, terminal_write, trace_write),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        for fd in (lifeline_read, terminal_write, trace_write):
            os.close(fd)
        lifeline_read = terminal_write = trace_write = None
        with selectors.DefaultSelector() as watch:
            watch.register(terminal_read, selectors.EVENT_READ)
            assert watch.select(10), "guard failed to publish terminal status"
            terminal = os.read(terminal_read, 5)
        assert terminal == struct.pack("!i", expected)
        if cancel_before_launch:
            assert not marker.exists(), "guard launched the command after cancellation"
        # The guard must reach a blocking event wait, not merely publish a
        # terminal record and die. Its live PID still owns the group identity.
        with selectors.DefaultSelector() as watch:
            watch.register(trace_read, selectors.EVENT_READ)
            trace = b""
            while b"null\n" not in trace:
                assert watch.select(10), "guard never entered an event wait"
                block = os.read(trace_read, 4096)
                assert block, "guard died before event wait"
                trace += block
        timeouts = [json.loads(line) for line in trace.splitlines()]
        assert all(timeout is None or timeout == 0 for timeout in timeouts)
    finally:
        if process is not None:
            # Kill before reaping even on a failed assertion: preserve the same
            # group identity custody that the production controller requires.
            os.killpg(process.pid, signal.SIGKILL)
            _, stderr = process.communicate(timeout=10)
        for fd in (
            lifeline_read,
            lifeline_write,
            terminal_read,
            terminal_write,
            trace_read,
            trace_write,
        ):
            if fd is not None:
                os.close(fd)
    assert process.returncode == -signal.SIGKILL, stderr.decode()


@pytest.mark.parametrize("raise_inside", [False, True])
def test_notification_context_restores_handler_wakeup_and_descriptors(raise_inside):
    previous_handler = signal.getsignal(signal.SIGCHLD)
    outside_read, outside_write = os.pipe()
    os.set_blocking(outside_write, False)
    original_wakeup = signal.set_wakeup_fd(outside_write)
    try:
        try:
            with execution._child_exit_notifications() as notifications:
                assert not os.get_blocking(notifications)
                os.kill(os.getpid(), signal.SIGCHLD)
                assert os.read(notifications, 1) == bytes([signal.SIGCHLD])
                if raise_inside:
                    raise RuntimeError("injected setup/body failure")
        except RuntimeError:
            assert raise_inside
        assert signal.getsignal(signal.SIGCHLD) == previous_handler
        assert signal.set_wakeup_fd(outside_write) == outside_write
        with pytest.raises(OSError):
            os.fstat(notifications)
    finally:
        signal.set_wakeup_fd(original_wakeup)
        signal.signal(signal.SIGCHLD, previous_handler)
        os.close(outside_read)
        os.close(outside_write)


def test_notification_install_failure_restores_handler_and_closes_pipes(monkeypatch):
    previous_handler = signal.getsignal(signal.SIGCHLD)
    pipe = os.pipe
    descriptors = []

    def tracked_pipe():
        pair = pipe()
        descriptors.extend(pair)
        return pair

    def fail_install(*args, **kwargs):
        raise OSError("injected wakeup installation failure")

    monkeypatch.setattr(execution.os, "pipe", tracked_pipe)
    monkeypatch.setattr(execution.signal, "set_wakeup_fd", fail_install)
    with pytest.raises(OSError, match="injected"):
        with execution._child_exit_notifications():
            pytest.fail("failed installation cannot run producer")
    assert signal.getsignal(signal.SIGCHLD) == previous_handler
    for fd in descriptors:
        with pytest.raises(OSError):
            os.fstat(fd)


@pytest.mark.parametrize("exit_code", [0, 7])
@pytest.mark.parametrize("shutdown_grace", [0, 2], ids=["group-kill", "guard-settlement"])
def test_execution_retains_complete_file_logs_and_actual_terminal(
    tmp_path, monkeypatch, exit_code, shutdown_grace
):
    root = tmp_path / "execution"
    command = [
        sys.executable,
        "-c",
        "import os; assert os.get_blocking(1) and os.get_blocking(2); "
        "os.write(1,b'output-oracle'); os.write(2,b'error-oracle'); "
        f"raise SystemExit({exit_code})",
    ]
    if shutdown_grace:
        monkeypatch.setattr(
            execution.os, "killpg", lambda *_: pytest.fail("controller killed a graceful guard")
        )
        wait_for_terminal = execution._wait_for_terminal

        def verify_read_ends(process, *args):
            assert not os.get_blocking(process.stdout.fileno())
            assert not os.get_blocking(process.stderr.fileno())
            return wait_for_terminal(process, *args)

        monkeypatch.setattr(execution, "_wait_for_terminal", verify_read_ends)
    options = dict(
        cwd=tmp_path, env=dict(os.environ), timeout=10, log_dir=root, shutdown_grace=shutdown_grace
    )
    if exit_code:
        with pytest.raises(execution.ProducerExecutionError, match="exit 7"):
            execution.execute(command, **options)
    else:
        result = execution.execute(command, **options)
        assert result.stdout.read_control() == b"output-oracle"
        assert result.stderr.read_control() == b"error-oracle"
        assert result.stdout.size == 13
        assert result.stdout.sha256 == "sha256:" + hashlib.sha256(b"output-oracle").hexdigest()
    record = json.loads((root / "execution.json").read_text())
    assert record["status"] == ("failed" if exit_code else "completed")
    assert record["command"]["exit_code"] == exit_code
    assert record["request"]["argv"] == command
    assert (root / "stdout").read_bytes() == b"output-oracle"
    assert (root / "stderr").read_bytes() == b"error-oracle"
    assert record["raw"][0]["sha256"] == "sha256:" + hashlib.sha256(b"output-oracle").hexdigest()


@pytest.mark.parametrize("setup_failure", [False, True], ids=["settlement", "output-setup-error"])
def test_graceful_guard_reports_terminal_only_when_safe(tmp_path, setup_failure):
    launched = tmp_path / "launched"
    rechecking = tmp_path / "rechecking"
    allow_terminal = tmp_path / "allow-terminal"
    command = f"from pathlib import Path; Path({str(launched)!r}).touch(); raise SystemExit(7)"
    script = f"""
import errno, sys, time
from pathlib import Path
sys.path.insert(0, {str(Path(execution.__file__).parent)!r})
import producer_execution as execution
if {setup_failure!r}:
    def unavailable_poll():
        raise OSError(errno.EMFILE, 'injected output observer failure')
    execution.select.poll = unavailable_poll
samples = 0
def observe(timeout):
    global samples
    samples += 1
    if samples == 2:
        Path({str(rechecking)!r}).touch()
        deadline = time.monotonic() + 8
        while not Path({str(allow_terminal)!r}).exists():
            assert time.monotonic() < deadline
            time.sleep(0.01)
    return {{}}
execution._session_members = observe
raise SystemExit(execution._owned_child(
    int(sys.argv[1]), int(sys.argv[2]), [sys.executable, '-c', {command!r}],
    shutdown_grace=2,
))
"""
    with ExitStack() as custody:
        lifeline_read, lifeline_write = os.pipe()
        custody.callback(os.close, lifeline_write)
        terminal_read, terminal_write = os.pipe()
        custody.callback(os.close, terminal_read)
        try:
            guard = subprocess.Popen(
                [sys.executable, "-c", script, str(lifeline_read), str(terminal_write)],
                pass_fds=(lifeline_read, terminal_write),
                start_new_session=True,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
        finally:
            os.close(lifeline_read)
            os.close(terminal_write)
        try:
            if setup_failure:
                assert guard.wait(timeout=10) == 125
                with pytest.raises(
                    execution.ProducerExecutionError, match="injected output observer failure"
                ):
                    execution._child_result(os.read(terminal_read, 512))
                assert not launched.exists()
                return
            deadline = time.monotonic() + 10
            while not rechecking.exists() and guard.poll() is None and time.monotonic() < deadline:
                time.sleep(0.01)
            assert rechecking.is_file(), "guard did not verify a fresh session view"
            with selectors.DefaultSelector() as watch:
                watch.register(terminal_read, selectors.EVENT_READ)
                assert not watch.select(0), "terminal was published before the second census"
                allow_terminal.touch()
                assert watch.select(10), "guard did not report settled terminal"
                assert os.read(terminal_read, 5) == struct.pack("!i", 7)
            assert guard.wait(timeout=10) == 0
            assert launched.is_file()
        finally:
            allow_terminal.touch()
            if guard.poll() is None:
                guard.kill()
                guard.wait(timeout=10)


@pytest.mark.parametrize("events", [execution.select.POLLNVAL, execution.select.POLLIN])
def test_output_observation_error_keeps_writer_pending_until_hangup(events):
    with ExitStack() as custody:
        terminal_read, terminal_write = os.pipe()
        custody.callback(os.close, terminal_read)
        custody.callback(os.close, terminal_write)
        read, write = os.pipe()
        custody.callback(os.close, read)
        writer = custody.enter_context(os.fdopen(write, "wb"))
        os.set_blocking(read, False)
        census = execution._SessionCensus(terminal_write)
        pending = {read}

        class OutputPoll:
            def poll(self, _timeout):
                return [(read, events)]

            def unregister(self, fd):
                pytest.fail(f"live output descriptor {fd} was unregistered")

        watch = OutputPoll()
        observed = execution._observe_output_writers(watch, pending, orphaned=True, census=census)
        assert pending == {read}
        if events == execution.select.POLLNVAL:
            assert observed is None
            with pytest.raises(
                execution.ProducerExecutionError, match="output settlement could not be observed"
            ):
                execution._child_result(os.read(terminal_read, 512))
        else:
            assert observed is False
            os.set_blocking(terminal_read, False)
            with pytest.raises(BlockingIOError):
                os.read(terminal_read, 512)
        writer.close()
        watch = execution.select.poll()
        watch.register(read, execution.select.POLLIN)
        assert (
            execution._observe_output_writers(watch, pending, orphaned=True, census=census) is True
        )
        assert not pending


def test_timeout_retains_prefix_without_inventing_terminal(tmp_path):
    root = tmp_path / "execution"
    with pytest.raises(execution.ProducerExecutionError, match="timed out"):
        execution.execute(
            [sys.executable, "-c", "import os,time; os.write(1,b'before-timeout'); time.sleep(60)"],
            cwd=tmp_path,
            env=dict(os.environ),
            timeout=1,
            log_dir=root,
        )
    record = json.loads((root / "execution.json").read_text())
    assert record["status"] == "failed" and record["command"] is None
    assert (root / "stdout").read_bytes() == b"before-timeout"
    assert record["raw"][0]["bytes"] == 14


def test_execution_does_not_use_whole_output_communicate(tmp_path, monkeypatch):
    def forbidden(*args, **kwargs):
        pytest.fail("execution must not allocate complete output in communicate")

    monkeypatch.setattr(subprocess.Popen, "communicate", forbidden)
    result = execution.execute(
        [sys.executable, "-c", "import os; os.write(1,b'fixed')"],
        cwd=tmp_path,
        env=dict(os.environ),
        timeout=10,
        log_dir=tmp_path / "execution",
    )
    assert result.stdout.read_control() == b"fixed"


def test_public_execution_passes_reservation_to_guard_without_child_inheritance(
    tmp_path, monkeypatch
):
    original = execution._execute_owned
    observed = []

    def checked(argv, **kwargs):
        observed.append(kwargs["custody_fds"])
        return original(argv, **kwargs)

    monkeypatch.setattr(execution, "_execute_owned", checked)
    lock = tmp_path / "reservation"
    fd = os.open(lock, os.O_RDWR | os.O_CREAT | os.O_EXCL, 0o600)
    try:
        script = (
            "import os,sys; "
            "identity=os.stat(sys.argv[1]); "
            "assert not any((lambda s: (s.st_dev,s.st_ino)==(identity.st_dev,identity.st_ino))"
            "(os.fstat(fd)) for fd in range(3,256) if os.path.exists('/dev/fd/'+str(fd)))"
        )
        result = execution.execute(
            [sys.executable, "-c", script, str(lock)],
            cwd=tmp_path,
            env=dict(os.environ),
            timeout=10,
            log_dir=tmp_path / "execution",
            custody_fds=(fd,),
        )
        assert result.command["exit_code"] == 0
        assert observed == [(fd,)]
    finally:
        os.close(fd)


def test_parent_death_releases_reservation_only_after_nested_group_cleanup(tmp_path):
    lock, ready, late = (tmp_path / name for name in ("reservation", "ready", "late"))
    nested = (
        "import time; from pathlib import Path; "
        f"time.sleep(2); Path({str(late)!r}).write_text('survived')"
    )
    producer = (
        "import os,subprocess,sys,time; from pathlib import Path; "
        f"subprocess.Popen([sys.executable,'-c',{nested!r}]); "
        f"Path({str(ready)!r}).write_text(str(os.getpgrp())); time.sleep(60)"
    )
    controller = f"""
import fcntl,os,sys
from pathlib import Path
sys.path.insert(0,{str(Path(execution.__file__).parent)!r})
from producer_execution import execute
lock=Path({str(lock)!r})
fd=os.open(lock,os.O_RDWR|os.O_CREAT|os.O_CLOEXEC,0o600)
fcntl.flock(fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
execute([sys.executable,'-c',{producer!r}],cwd=Path({str(tmp_path)!r}),env=dict(os.environ),timeout=30,log_dir=Path({str(tmp_path / "execution")!r}),custody_fds=(fd,))
"""
    process = subprocess.Popen(
        [sys.executable, "-c", controller],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    try:
        deadline = time.monotonic() + 10
        while not ready.exists() and process.poll() is None and time.monotonic() < deadline:
            time.sleep(0.02)
        assert ready.exists(), "nested producer did not reach its ready marker"
        probe = os.open(lock, os.O_RDWR)
        try:
            with pytest.raises(BlockingIOError):
                fcntl.flock(probe, fcntl.LOCK_EX | fcntl.LOCK_NB)
            process.kill()
            process.communicate(timeout=10)
            deadline = time.monotonic() + 10
            while True:
                try:
                    fcntl.flock(probe, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    break
                except BlockingIOError:
                    assert time.monotonic() < deadline, "orphan guard retained the reservation"
                    time.sleep(0.02)
        finally:
            os.close(probe)
        time.sleep(2.2)
        assert not late.exists(), "nested producer survived controller death"
    finally:
        if process.poll() is None:
            process.kill()
            process.communicate(timeout=10)


@pytest.mark.parametrize(
    "initial_fault", ("census", "notifications", "child-notification-eof", "group-signal")
)
def test_orphan_guard_keeps_custody_during_failed_session_observation(tmp_path, initial_fault):
    ready, recovered, overdue = (tmp_path / name for name in ("ready", "recovered", "overdue"))
    signal_failed = tmp_path / "signal-failed"
    output_observed = tmp_path / "output-observed"
    output_drained = tmp_path / "output-drained"
    unit = f"""
import os, signal
from pathlib import Path
os.setpgrp()
signal.signal(signal.SIGTERM, signal.SIG_IGN)
marker = Path({str(ready)!r})
pending = marker.with_suffix('.tmp')
pending.write_text(str(os.getpid()))
pending.replace(marker)
signal.pause()
"""
    wrapper = f"""
import signal, subprocess, sys
subprocess.Popen([sys.executable, '-c', {unit!r}], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
signal.pause()
"""
    guard = f"""
import errno, os, signal, subprocess, sys, time
from contextlib import contextmanager
from pathlib import Path
sys.path.insert(0, {str(Path(execution.__file__).parent)!r})
import producer_execution as execution
execution.CLEANUP_TIMEOUT_SECONDS = 1
lifeline = int(sys.argv[1])
if {initial_fault!r} == 'notifications':
    real_read = os.read
    def read(fd, size):
        data = real_read(fd, size)
        if fd == lifeline and not data:
            raise OSError(errno.EIO, 'fixture liveness observation failed')
        return data
    os.read = read
elif {initial_fault!r} == 'child-notification-eof':
    real_notifications = execution._child_exit_notifications
    @contextmanager
    def notifications():
        with real_notifications() as read_fd:
            real_read = os.read
            def read(fd, size):
                data = real_read(fd, size)
                return b'' if fd == read_fd else data
            os.read = read
            try:
                yield read_fd
            finally:
                os.read = real_read
    execution._child_exit_notifications = notifications
    real_outputs = execution._observe_output_writers
    def observe_outputs(watch, pending, *, orphaned, census):
        result = real_outputs(watch, pending, orphaned=orphaned, census=census)
        marker = {str(output_drained)!r} if orphaned else {str(output_observed)!r}
        Path(marker).touch()
        return result
    execution._observe_output_writers = observe_outputs
elif {initial_fault!r} == 'group-signal':
    real_killpg = os.killpg
    def killpg(group, signum):
        if group == os.getpid() and signum == signal.SIGTERM:
            raise OSError(errno.EPERM, 'fixture group signal failed')
        real_killpg(group, signum)
    os.killpg = killpg
real_census = execution._session_members
first_sample = None
def observe(timeout):
    global first_sample
    if first_sample is None:
        members = real_census(timeout)
        assert int(Path({str(ready)!r}).read_text()) in members
        first_sample = time.monotonic()
        return members
    if Path({str(recovered)!r}).exists():
        return real_census(timeout)
    if time.monotonic() - first_sample > 2.2:
        Path({str(overdue)!r}).touch()
    raise subprocess.TimeoutExpired('fixture-ps', timeout)
execution._session_members = observe
real_signal = execution._signal_session_member
def signal_member(pid, signum):
    marker = Path({str(signal_failed)!r})
    if signum == signal.SIGKILL and pid == int(Path({str(ready)!r}).read_text()) and not marker.exists():
        marker.touch()
        raise OSError(errno.EMFILE, 'fixture pidfd exhaustion')
    real_signal(pid, signum)
execution._signal_session_member = signal_member
raise SystemExit(execution._owned_child(
    lifeline, int(sys.argv[2]), [sys.executable, '-c', {wrapper!r}], shutdown_grace=1,
    outputs=tuple(map(int, sys.argv[3:])),
))
"""

    def wait_for(condition, failure):
        deadline = time.monotonic() + 10
        while not condition():
            assert time.monotonic() < deadline, failure
            time.sleep(0.01)

    paths = [tmp_path / name for name in ("evidence", "host")]
    paths[0].mkdir()
    paths[1].touch()
    with ExitStack() as resources, ExitStack() as owner:
        lifeline_read, lifeline_write = os.pipe()
        terminal_read, terminal_write = os.pipe()
        owner.callback(os.close, lifeline_write)
        resources.callback(os.close, terminal_read)
        leases, probes = [], []
        for path in paths:
            lease = os.open(path, os.O_RDONLY)
            owner.callback(os.close, lease)
            fcntl.flock(lease, fcntl.LOCK_EX)
            leases.append(lease)
            probe = os.open(path, os.O_RDONLY)
            resources.callback(os.close, probe)
            probes.append(probe)
        output_fds = ()
        stdout = subprocess.DEVNULL
        if initial_fault == "child-notification-eof":
            output_read, output_write = os.pipe()
            resources.callback(os.close, output_read)
            os.set_blocking(output_read, False)
            stdout = resources.enter_context(os.fdopen(output_write, "wb", buffering=0))
            output_fds = (output_read,)
        try:
            process = subprocess.Popen(
                [
                    sys.executable,
                    "-c",
                    guard,
                    str(lifeline_read),
                    str(terminal_write),
                    *map(str, output_fds),
                ],
                start_new_session=True,
                pass_fds=(lifeline_read, terminal_write, *leases, *output_fds),
                stdout=stdout,
                stderr=subprocess.DEVNULL,
            )
        finally:
            os.close(lifeline_read)
            os.close(terminal_write)
        unit_pid = None
        try:
            wait_for(ready.is_file, "separate process group did not start")
            unit_pid = int(ready.read_text())
            if initial_fault == "child-notification-eof":
                # Wake the real child notification reader while the owner still holds the lifeline.
                stdout.write(b"controller output")
                os.kill(process.pid, signal.SIGCHLD)
            else:
                owner.close()  # Owner loss drops its lifeline and lease copies together.
            with selectors.DefaultSelector() as watch:
                watch.register(terminal_read, selectors.EVENT_READ)
                assert watch.select(10), "initial guard error was not reported"
                message = {
                    "census": "census failed: TimeoutExpired",
                    "notifications": "fixture liveness observation failed",
                    "child-notification-eof": "child notification pipe closed",
                    "group-signal": "fixture group signal failed",
                }[initial_fault]
                with pytest.raises(execution.ProducerExecutionError, match=message) as failure:
                    execution._child_result(os.read(terminal_read, 512))
                assert failure.value.kind is None
            if initial_fault == "child-notification-eof":
                wait_for(output_observed.is_file, "guard did not observe output while owner lived")
                assert os.read(output_read, 512) == b"controller output"
                stdout.write(b"orphan output")
                owner.close()
                wait_for(output_drained.is_file, "guard did not assume output custody after EOF")
                with pytest.raises(BlockingIOError):
                    os.read(output_read, 512)
                stdout.close()
            wait_for(overdue.is_file, "guard exited instead of retaining custody past its deadline")
            assert signal_failed.is_file(), "known-member signal failure was not exercised"
            state = subprocess.run(
                ["ps", "-o", "stat=", "-p", str(unit_pid)],
                capture_output=True,
                text=True,
                timeout=2,
            ).stdout.strip()
            assert not state or state.startswith("Z"), "last known member was not killed"
            unit_pid = None
            for probe in probes:
                with pytest.raises(BlockingIOError):
                    fcntl.flock(probe, fcntl.LOCK_EX | fcntl.LOCK_NB)
            recovered.touch()
            assert process.wait(timeout=10) == 0
            for probe in probes:
                fcntl.flock(probe, fcntl.LOCK_EX | fcntl.LOCK_NB)
        finally:
            if process.poll() is None:
                process.kill()
                process.wait(timeout=10)
            if unit_pid is not None and not recovered.exists():
                with suppress(ProcessLookupError):
                    os.kill(unit_pid, signal.SIGKILL)


def test_execution_peak_rss_is_payload_independent(tmp_path, record_property):
    results = []
    for size in (8 * 1024 * 1024, 128 * 1024 * 1024):
        script = f"""
import hashlib,json,os,resource,sys
from pathlib import Path
sys.path.insert(0,{str(Path(execution.__file__).parent)!r})
from producer_execution import execute
command = "import os; block=b'x'*65536\\nfor _ in range({size // 65536}): os.write(1,block)"
result=execute([sys.executable,'-c',command],cwd=Path({str(tmp_path)!r}),env=dict(os.environ),timeout=30,log_dir=Path({str(tmp_path / str(size))!r}))
expected=hashlib.sha256()
for _ in range({size // 65536}): expected.update(b'x'*65536)
assert result.stdout.sha256=='sha256:'+expected.hexdigest()
assert result.stdout.size=={size}
print(json.dumps({{'rss':resource.getrusage(resource.RUSAGE_SELF).ru_maxrss*(1 if sys.platform=='darwin' else 1024)}}))
"""
        result = subprocess.run([sys.executable, "-c", script], capture_output=True, timeout=40)
        assert result.returncode == 0, result.stderr.decode()
        peak = json.loads(result.stdout)["rss"]
        record_property(f"execution_{size}_peak_bytes", peak)
        results.append(peak)
    assert results[1] - results[0] < 32 * 1024 * 1024


def test_failed_execution_retains_large_both_streams_with_bounded_rss(tmp_path, record_property):
    peaks = []
    for size in (8 * 1024 * 1024, 64 * 1024 * 1024):
        script = f"""
import hashlib,json,os,resource,sys
from pathlib import Path
sys.path.insert(0,{str(Path(execution.__file__).parent)!r})
from producer_execution import ProducerExecutionError, execute
command = "import os; out=b'x'*65536; err=b'y'*65536\\nfor _ in range({size // 65536}): os.write(1,out); os.write(2,err)\\nraise SystemExit(7)"
root=Path({str(tmp_path / str(size))!r})
try:
    execute([sys.executable,'-c',command],cwd=Path({str(tmp_path)!r}),env=dict(os.environ),timeout=30,log_dir=root)
except ProducerExecutionError as error:
    assert 'exit 7' in str(error)
else:
    raise AssertionError('failed child was admitted')
record=json.loads((root/'execution.json').read_text())
assert record['status']=='failed' and record['command']['exit_code']==7
for index, byte in enumerate((b'x', b'y')):
    expected=hashlib.sha256()
    for _ in range({size // 65536}): expected.update(byte*65536)
    assert record['raw'][index]['bytes']=={size}
    assert record['raw'][index]['sha256']=='sha256:'+expected.hexdigest()
print(json.dumps({{'rss':resource.getrusage(resource.RUSAGE_SELF).ru_maxrss*(1 if sys.platform=='darwin' else 1024)}}))
"""
        result = subprocess.run([sys.executable, "-c", script], capture_output=True, timeout=40)
        assert result.returncode == 0, result.stderr.decode()
        peak = json.loads(result.stdout)["rss"]
        record_property(f"failed_execution_{size}_peak_bytes", peak)
        peaks.append(peak)
    assert peaks[1] - peaks[0] < 32 * 1024 * 1024


def test_execution_recording_failure_preserves_primary_and_logs(tmp_path, monkeypatch):
    import evidence

    original = evidence.write_raw_file

    def fail_record(path, blocks):
        if path.name == "execution.json":
            raise OSError("record disk full")
        return original(path, blocks)

    monkeypatch.setattr(evidence, "write_raw_file", fail_record)
    root = tmp_path / "execution"
    with pytest.raises(
        execution.ProducerExecutionError, match="exit 7.*record disk full"
    ) as caught:
        execution.execute(
            [sys.executable, "-c", "import os; os.write(2,b'primary'); raise SystemExit(7)"],
            cwd=tmp_path,
            env=dict(os.environ),
            timeout=10,
            log_dir=root,
        )
    assert isinstance(caught.value.__cause__, execution.ProducerExecutionError)
    assert (root / "stderr").read_bytes() == b"primary"
    assert not (root / "execution.json").exists()


@pytest.mark.parametrize(
    "primary,expected_kind",
    [
        (
            execution.ProducerExecutionError(
                "producer timed out", kind=execution.ProducerFailureKind.TIMEOUT
            ),
            execution.ProducerFailureKind.TIMEOUT,
        ),
        (
            execution.ProducerExecutionError(
                "producer interrupted by SIGTERM", kind=execution.ProducerFailureKind.SIGTERM
            ),
            execution.ProducerFailureKind.SIGTERM,
        ),
        (
            execution.ProducerExecutionError(
                "producer interrupted by SIGINT", kind=execution.ProducerFailureKind.SIGINT
            ),
            execution.ProducerFailureKind.SIGINT,
        ),
        (KeyboardInterrupt(), execution.ProducerFailureKind.SIGINT),
    ],
    ids=["timeout", "sigterm", "typed-sigint", "raw-sigint"],
)
@pytest.mark.parametrize("failure_stage", ["seal", "record"])
def test_execution_output_failure_preserves_primary_cause_kind_and_logs(
    tmp_path, monkeypatch, primary, expected_kind, failure_stage
):
    import evidence

    root = tmp_path / "execution"

    def fail_owned(_argv, *, sinks, **_kwargs):
        sinks[0].write(b"retained prefix")
        raise primary

    monkeypatch.setattr(execution, "_execute_owned", fail_owned)
    if failure_stage == "seal":
        original_finish = evidence.RawWriter.finish

        def fail_stdout_finish(self):
            if self.path.name == "stdout":
                raise OSError("sink disk full")
            return original_finish(self)

        monkeypatch.setattr(evidence.RawWriter, "finish", fail_stdout_finish)
    else:
        original_write = evidence.write_raw_file

        def fail_record(path, blocks):
            if path.name == "execution.json":
                raise OSError("record disk full")
            return original_write(path, blocks)

        monkeypatch.setattr(evidence, "write_raw_file", fail_record)

    with pytest.raises(execution.ProducerExecutionError) as caught:
        execution.execute(["ordinary-producer"], cwd=tmp_path, env={}, timeout=10, log_dir=root)

    assert caught.value.kind is expected_kind
    assert caught.value.__cause__ is primary
    assert str(primary) in str(caught.value)
    assert f"retained logs at {root}" in str(caught.value)
    failure_detail = "sink disk full" if failure_stage == "seal" else "record disk full"
    assert failure_detail in str(caught.value)
    assert (root / "stdout").read_bytes() == b"retained prefix"
    if failure_stage == "seal":
        record = json.loads((root / "execution.json").read_text())
        assert record["error_type"] == type(primary).__name__
        assert "stdout: sink disk full" in record["output_errors"]
    else:
        assert not (root / "execution.json").exists()


def test_controller_death_retains_already_drained_prefix(tmp_path):
    """A pipe-drain acknowledgement must not leave bytes only in Python buffers."""
    read_fd, write_fd = os.pipe()
    root = tmp_path / "execution"
    script = f"""
import os,sys
from pathlib import Path
sys.path.insert(0,{str(Path(execution.__file__).parent)!r})
import evidence
from producer_execution import execute
original=evidence.RawWriter.write
def acknowledged(self, block):
    original(self,block)
    if self.path.name=='stdout' and block==b'retained': os.write({write_fd},b'!')
evidence.RawWriter.write=acknowledged
execute([sys.executable,'-c',"import os,time; os.write(1,b'retained'); time.sleep(60)"],cwd=Path({str(tmp_path)!r}),env=dict(os.environ),timeout=30,log_dir=Path({str(root)!r}))
"""
    process = subprocess.Popen(
        [sys.executable, "-c", script],
        pass_fds=(write_fd,),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    os.close(write_fd)
    try:
        with selectors.DefaultSelector() as watch:
            watch.register(read_fd, selectors.EVENT_READ)
            assert watch.select(10), "controller did not acknowledge a drained prefix"
            assert os.read(read_fd, 1) == b"!"
        process.kill()
        process.communicate(timeout=10)
        assert (root / "stdout").read_bytes() == b"retained"
        assert not (root / "execution.json").exists(), "controller death has no complete terminal"
    finally:
        os.close(read_fd)
        if process.poll() is None:
            process.kill()
            process.communicate(timeout=10)


@pytest.mark.parametrize("unsafe", ["existing", "linked"])
def test_log_custody_refuses_unsafe_output_before_launch(tmp_path, unsafe):
    root, marker = tmp_path / "execution", tmp_path / "must-not-run"
    root.mkdir()
    if unsafe == "existing":
        (root / "stdout").write_bytes(b"retained")
    else:
        (root / "stdout").symlink_to(marker)
    with pytest.raises(ValueError, match="unsafe"):
        execution.execute(
            [sys.executable, "-c", f"from pathlib import Path; Path({str(marker)!r}).touch()"],
            cwd=tmp_path,
            env=dict(os.environ),
            timeout=10,
            log_dir=root,
        )
    assert not marker.exists()
    if unsafe == "existing":
        assert (root / "stdout").read_bytes() == b"retained"


def test_transient_log_dir_is_removed_on_success_and_retained_on_failure(tmp_path, monkeypatch):
    import tempfile

    monkeypatch.setattr(tempfile, "tempdir", str(tmp_path))
    with execution.transient_log_dir("quanta-fixture-") as log_dir:
        assert log_dir.parent == tmp_path.resolve()
        (log_dir / "stdout").write_bytes(b"consumed")
    assert not list(tmp_path.iterdir())
    with pytest.raises(RuntimeError, match="consumer failed"):
        with execution.transient_log_dir("quanta-fixture-") as log_dir:
            (log_dir / "stdout").write_bytes(b"evidence")
            raise RuntimeError("consumer failed")
    assert [path.name for path in tmp_path.iterdir()] == [log_dir.name]
    assert (log_dir / "stdout").read_bytes() == b"evidence"
