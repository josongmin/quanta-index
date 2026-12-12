"""Exercise the real Cargo front door with bounded, observable fake leaf commands."""

from __future__ import annotations

import fcntl
import hashlib
import json
import os
import platform
import select
import signal
import stat
import subprocess
import sys
import time
from contextlib import ExitStack, contextmanager, suppress
from pathlib import Path

import pytest

from tools.ci import retirement_nextest

ROOT = Path(__file__).resolve().parents[3]
CARGOW = ROOT / "scripts" / "cargow"
ARTIFACT_TOOL = ROOT / "tools/ci/cargow_searchd_artifact.py"
FAKE_CARGO = r"""
import errno
import fcntl
import json
import os
import subprocess
import sys
import time
from pathlib import Path

try:
    import tomllib
except ModuleNotFoundError:
    import tomli as tomllib

argv = sys.argv[1:]
caller_config_fds = os.environ.get("FAKE_CALLER_CONFIG_FDS") == "1"
if os.environ.get("FAKE_VERIFY_SEARCHD_FDS"):
    assert "QIDX_CARGOW_SEARCHD_FDS" not in os.environ
    assert "QIDX_CARGOW_BUILD_EVENTS_FD" not in os.environ
    for fd in range(74, 82):
        if caller_config_fds and fd in (74, 75):
            continue
        try:
            os.fstat(fd)
        except OSError as error:
            assert error.errno == errno.EBADF
        else:
            raise AssertionError(f"searchd custody descriptor {fd} leaked to Cargo")
if argv[:2] == ["llvm-cov", "clean"]:
    raise SystemExit(int(os.environ.get("FAKE_COVERAGE_CLEAN_EXIT", "0")))
if argv[:2] == ["llvm-cov", "show-env"]:
    env_record = os.environ.get("FAKE_COVERAGE_ENV_RECORD")
    if env_record:
        Path(env_record).write_text(json.dumps(argv))
    if not os.environ.get("FAKE_COVERAGE_ENV_EMPTY"):
        print("export CARGO_LLVM_COV=1", flush=True)
    raise SystemExit(int(os.environ.get("FAKE_COVERAGE_ENV_EXIT", "0")))

lock = Path(os.environ["QUANTA_INDEX_CACHE_ROOT"]) / "resource-admission/build-test.lock"
held = False
if lock.exists():
    with lock.open("r+") as handle:
        try:
            fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            held = True
        else:
            fcntl.flock(handle, fcntl.LOCK_UN)
record = {"argv": sys.argv[1:], "held": held,
          "target": os.environ["CARGO_TARGET_DIR"],
          "pin": os.environ.get("QUANTA_INDEX_SEARCHD_BIN"),
          "pin_binding": os.environ.get("QIDX_CARGOW_SEARCHD_BINDING"),
          "coverage_env": os.environ.get("CARGO_LLVM_COV")}
builds_searchd = "build" in sys.argv[1:] and any(
    sys.argv[index:index + 2] == ["--bin", "quanta-index-searchd"]
    for index in range(1, len(sys.argv))
)
if builds_searchd and os.environ.get("FAKE_PREPARATION_PROFILE"):
    profile = Path(os.environ["LLVM_PROFILE_FILE"].replace("%p", "123").replace("%m", "456"))
    profile.write_bytes(b"untracked LLVM preparation profile")
    record["preparation_profile"] = str(profile)
for index, argument in enumerate(argv):
    if argument == "--":
        break
    if caller_config_fds and argument == "--tool-config-file":
        user_config = argv[index + 1]
        if user_config in {"/dev/fd/74", "/dev/fd/75"}:
            record.setdefault("caller_stores", []).append(
                tomllib.loads(Path(user_config).read_text())["store"]["dir"]
            )
    if argument.startswith("quanta-index-cargow-store:"):
        config_path = Path(argument.split(":", 1)[1])
        record["store_config"] = str(config_path)
        record["store"] = tomllib.loads(config_path.read_text())["store"]["dir"]
store_reader = os.environ.get("FAKE_STORE_READER") if "store_config" in record else None
if store_reader:
    record["cargo_pid"] = os.getpid()
if not builds_searchd:
    if os.environ.get("FAKE_RUN_SEARCHD_PIN"):
        record["pin_output"] = subprocess.check_output([record["pin"]], text=True).strip()
    print(json.dumps(record), flush=True)
with Path(os.environ["FAKE_CARGO_RECORDS"]).open("a") as log:
    log.write(json.dumps(record) + "\n")
if store_reader:
    descendant = subprocess.Popen(
        [sys.executable, store_reader, record["store_config"], os.environ["FAKE_STORE_GATE"]],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        start_new_session=True,
        close_fds=False,
    )
marker = os.environ.get("FAKE_CARGO_STARTED")
if marker:
    Path(marker).write_text("started")
release = os.environ.get("FAKE_CARGO_RELEASE")
if not builds_searchd and (test_started := os.environ.get("FAKE_TEST_STARTED")):
    Path(test_started).touch()
    release = os.environ["FAKE_TEST_RELEASE"]
if release:
    deadline = time.monotonic() + int(os.environ.get("FAKE_CARGO_WAIT_SECONDS", "8"))
    while not Path(release).exists():
        if time.monotonic() >= deadline:
            raise SystemExit(91)
        time.sleep(0.01)
if config_record := os.environ.get("FAKE_LATE_STORE_CONFIG_RECORD"):
    if "store_config" in record:
        # Separate child opens model config negotiation and a repeated Nextest
        # invocation through the coverage wrapper.
        reads = [
            subprocess.check_output(
                [sys.executable, "-c", "import sys; print(open(sys.argv[1]).read(), end='')",
                 record["store_config"]],
                close_fds=False,
                text=True,
            )
            for _ in range(2)
        ]
        Path(config_record).write_text(json.dumps(reads))
if builds_searchd:
    target_dir = Path(record["target"])
    configured_target = os.environ.get("FAKE_CONFIGURED_TARGET")
    if configured_target:
        assert sys.argv[1:3] == ["--config", f'build.target="{configured_target}"']
        if os.environ.get("FAKE_STALE_SEARCHD"):
            stale = target_dir / "debug/quanta-index-searchd"
            stale.parent.mkdir(parents=True, exist_ok=True)
            stale.write_text("#!/bin/sh\necho previously-built-default\n")
            stale.chmod(0o755)
        target_dir /= configured_target
    binary = target_dir / "debug/quanta-index-searchd"
    binary.parent.mkdir(parents=True, exist_ok=True)
    output = os.environ.get("FAKE_SEARCHD_OUTPUT", "current-build")
    binary.write_text(f"#!/bin/sh\necho {output}\n")
    artifact_mode = os.environ.get("FAKE_SEARCHD_ARTIFACT", "valid")
    binary.chmod(0o644 if artifact_mode == "nonexecutable" else 0o755)
    if artifact_mode == "symlink":
        reported_target = binary.with_name("separate-searchd")
        binary.rename(reported_target)
        binary.symlink_to(reported_target)
    elif artifact_mode == "fifo":
        binary.unlink()
        os.mkfifo(binary, 0o700)
    manifest = Path.cwd() / "crates/quanta-index-searchd-runtime/Cargo.toml"
    artifact = {
        "reason": "compiler-artifact",
        "manifest_path": str(manifest),
        "target": {"name": "quanta-index-searchd", "kind": ["bin"]},
        "profile": {"test": artifact_mode == "test-profile"},
        "executable": str(binary),
        "fresh": True,
    }
    unrelated = artifact | {"manifest_path": str(manifest.parent.parent / "other/Cargo.toml")}
    print(json.dumps(unrelated), flush=True)
    if artifact_mode != "missing":
        print(json.dumps(artifact), flush=True)
    if artifact_mode == "duplicate":
        print(json.dumps(artifact), flush=True)
    if artifact_mode != "missing-terminal":
        print(json.dumps({"reason": "build-finished", "success": artifact_mode != "failed-terminal"}), flush=True)
raise SystemExit(int(os.environ.get("FAKE_CARGO_EXIT", "0")))
"""


@pytest.fixture
def cargo_env(tmp_path):
    binary = tmp_path / "bin"
    binary.mkdir()
    cargo = binary / "cargo"
    cargo.write_text(f"#!{sys.executable}\n{FAKE_CARGO}")
    cargo.chmod(0o755)
    env = os.environ.copy()
    for key in (
        "CI",
        "QUANTA_INDEX_BUILD_LANE",
        "QUANTA_INDEX_SEARCHD_BIN",
        "QUANTA_PROOF_DAEMON_WITNESS_DIR",
        "QIDX_CARGOW_AUTO_SEARCHD_PIN",
        "QIDX_CARGOW_SEARCHD_BINDING",
        retirement_nextest.CARGO_LAUNCH_ENV,
        "QUANTA_INDEX_PRESERVE_CARGO_TARGET_DIR",
        "CARGO_TARGET_DIR",
        "QUANTA_INDEX_RESOURCE_ADMISSION",
        "QUANTA_INDEX_STATE_ROOT",
        "CARGO_LLVM_COV",
        "RUSTC_WRAPPER",
        "FAKE_STORE_READER",
        "FAKE_STORE_GATE",
    ):
        env.pop(key, None)
    env.update(
        {
            "PATH": f"{binary}:{Path(sys.executable).parent}:{env['PATH']}",
            "QUANTA_INDEX_CACHE_ROOT": str(tmp_path / "cache"),
            "QUANTA_INDEX_BUILD_LOGGING": "0",
            "QUANTA_INDEX_SCCACHE": "0",
            "QUANTA_INDEX_TARGET_GC": "0",
            "QUANTA_INDEX_RESOURCE_WAIT_SECONDS": "1",
            "QUANTA_INDEX_RESOURCE_TIMEOUT_SECONDS": "10",
            "FAKE_CARGO_RECORDS": str(tmp_path / "records.jsonl"),
        }
    )
    return env


def run(env, *args, command_prefix=()):
    return subprocess.run(
        [*command_prefix, str(CARGOW), *args],
        cwd=ROOT,
        env=env,
        capture_output=True,
        text=True,
        timeout=15,
    )


def records(env):
    return [json.loads(line) for line in Path(env["FAKE_CARGO_RECORDS"]).read_text().splitlines()]


@contextmanager
def running_cargow(env, *args, cwd=ROOT):
    with subprocess.Popen(
        [str(CARGOW), *args],
        cwd=cwd,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        start_new_session=True,
    ) as process:
        try:
            yield process
        finally:
            if process.poll() is None:
                with suppress(ProcessLookupError):
                    os.killpg(process.pid, signal.SIGKILL)
                process.communicate(timeout=5)


def wait_for_marker(process, marker):
    deadline = time.monotonic() + 10
    while not marker.is_file() and process.poll() is None and time.monotonic() < deadline:
        time.sleep(0.01)
    assert marker.is_file(), f"{marker.name} was not created, status={process.poll()}"


@pytest.mark.parametrize(
    ("mode", "changed"),
    [
        ("run", "metadata"),
        ("run", "source"),
        ("run", None),
        ("list", "metadata"),
        ("list", None),
        ("metadata", "source"),
    ],
)
def test_retirement_launch_checks_inputs_at_cargo_exec(cargo_env, tmp_path, mode, changed):
    tmp_path = tmp_path.resolve()
    checkout = tmp_path / "checkout"
    checkout.mkdir()
    source = checkout / "source.rs"
    source.write_bytes(b"fn frozen() {}\n")
    git = [
        "git",
        "-c",
        "commit.gpgsign=false",
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=q@test",
    ]
    for args in (("init", "-q"), ("add", source.name), ("commit", "-qm", "frozen inputs")):
        subprocess.run([*git, *args], cwd=checkout, check=True, timeout=10)
    revision = subprocess.check_output([*git, "rev-parse", "HEAD"], cwd=checkout, text=True).strip()
    source_states = retirement_nextest._capture_frozen_checkout(checkout, revision)
    evidence = tmp_path / "evidence"
    evidence.mkdir()
    target = evidence / "target"
    target.mkdir()
    binaries, metadata = (evidence / name for name in ("binaries.json", "cargo.json"))
    binaries.write_bytes(b"{}")
    metadata.write_bytes(b"{}")
    env = cargo_env | {
        "CARGO_HOME": str(tmp_path / "cargo-home"),
        "CARGO_TARGET_DIR": str(target),
        "QUANTA_INDEX_PRESERVE_CARGO_TARGET_DIR": "1",
        "QUANTA_INDEX_RESOURCE_ADMISSION": "1",
        "QUANTA_INDEX_RESOURCE_WAIT_SECONDS": "10",
    }
    configuration = retirement_nextest._retirement_cargo_configuration(checkout, env, source_states)
    input_states = {
        path: retirement_nextest._retained_file_state(path) for path in (binaries, metadata)
    }
    lock = Path(env["QUANTA_INDEX_CACHE_ROOT"]) / "resource-admission/build-test.lock"
    lock.parent.mkdir(parents=True)
    replaced = metadata if changed == "metadata" else source
    foreign_identity = None

    def replace_input():
        nonlocal foreign_identity
        if changed:
            data = replaced.read_bytes()
            parked = evidence / "parked" if changed == "metadata" else tmp_path / "parked"
            replaced.rename(parked)
            replaced.write_bytes(data)
            foreign_identity = replaced.stat()

    with ExitStack() as custody:
        target_fd = os.open(target, os.O_RDONLY | os.O_DIRECTORY)
        custody.callback(os.close, target_fd)
        evidence_fd = custody.enter_context(retirement_nextest._lock_evidence_directory(evidence))
        launch = custody.enter_context(
            retirement_nextest._retirement_cargo_launch(
                root=checkout,
                revision=revision,
                evidence_dir=evidence,
                evidence_fd=evidence_fd,
                target_dir=target,
                target_fd=target_fd,
                source_states=source_states,
                cargo_configuration=configuration,
                input_states=input_states,
            )
        )
        env[retirement_nextest.CARGO_LAUNCH_ENV] = launch
        args = (
            "nextest",
            mode,
            "--binaries-metadata",
            str(binaries),
            "--cargo-metadata",
            str(metadata),
        )
        if mode == "metadata":
            args = ("metadata", "--no-deps")
        with lock.open("wb") as owner:
            fcntl.flock(owner, fcntl.LOCK_EX)
            if mode != "run":
                replace_input()
            with running_cargow(env, *args, cwd=checkout) as process:
                if mode == "run":
                    queue = lock.with_name(f"{lock.name}.queue")
                    deadline = time.monotonic() + 8
                    while not list(queue.glob("*.waiter")) and process.poll() is None:
                        assert time.monotonic() < deadline, (
                            "Cargo did not reach the admission queue"
                        )
                        time.sleep(0.01)
                    assert list(queue.glob("*.waiter"))
                    assert not Path(env["FAKE_CARGO_RECORDS"]).exists()
                    replace_input()
                    fcntl.flock(owner, fcntl.LOCK_UN)
                _, stderr = process.communicate(timeout=12)
                if changed:
                    assert process.returncode == 1, stderr.decode()
                    assert not Path(env["FAKE_CARGO_RECORDS"]).exists()
                    assert os.path.samestat(replaced.stat(), foreign_identity)
                    assert replaced.read_bytes() == (
                        b"{}" if changed == "metadata" else b"fn frozen() {}\n"
                    )
                    expected = (
                        b"retirement evidence input changed before Cargo exec"
                        if changed == "metadata"
                        else b"release source changed during execution"
                    )
                    assert expected in stderr
                else:
                    assert process.returncode == 0, stderr.decode()
                    (record,) = records(env)
                    assert record["argv"][:2] == ["nextest", mode]
                    assert record["held"]
                    assert record["store"] == str(target / "nextest")
    assert not list(evidence.glob(".retirement-launch.*.tmp"))


@pytest.mark.parametrize("signum", [signal.SIGINT, signal.SIGTERM], ids=["sigint", "sigterm"])
@pytest.mark.parametrize("group_signal", [False, True], ids=["wrapper-pid", "process-group"])
def test_waiting_nextest_cancellation_never_starts_cargo(cargo_env, tmp_path, signum, group_signal):
    lock = Path(cargo_env["QUANTA_INDEX_CACHE_ROOT"]) / "resource-admission/build-test.lock"
    queue = lock.with_name(f"{lock.name}.queue")
    lock.parent.mkdir(parents=True)
    started = tmp_path / "cargo-started"
    env = cargo_env | {
        "FAKE_CARGO_STARTED": str(started),
        "QUANTA_INDEX_RESOURCE_WAIT_SECONDS": "30",
    }
    with lock.open("w") as lease:
        fcntl.flock(lease, fcntl.LOCK_EX)
        with running_cargow(env, "nextest", "run") as process:
            assert select.select([process.stderr], [], [], 10)[0], "Nextest did not report waiting"
            waiting = process.stderr.readline()
            assert b"resource admission: waiting " in waiting, waiting.decode()
            assert len(list(queue.glob("*.waiter"))) == 1
            if group_signal:
                os.killpg(process.pid, signum)
            else:
                process.send_signal(signum)
            _, stderr = process.communicate(timeout=5)
            assert process.returncode == 128 + signum, stderr.decode()
            assert b"resource admission: interrupted while waiting" in stderr
            assert b"resource admission: not-admitted" in stderr
            assert b"held_ns=" not in stderr
            assert not started.exists()
            assert not Path(cargo_env["FAKE_CARGO_RECORDS"]).exists()
            assert not list(queue.glob("*.waiter"))
            assert os.path.samestat(lock.stat(), os.fstat(lease.fileno()))

    follow_up = run(cargo_env, "nextest", "run")
    assert follow_up.returncode == 0, follow_up.stderr
    [observed] = records(cargo_env)
    assert observed["held"] is True
    assert not list(queue.glob("*.waiter"))


@pytest.mark.parametrize(
    "mode",
    [{"QUANTA_INDEX_RESOURCE_ADMISSION": "0"}, {"CI": "true"}],
    ids=["explicit-off", "ci-auto"],
)
def test_nextest_without_admission_preserves_cargo_interrupt(cargo_env, tmp_path, mode):
    started = tmp_path / "cargo-started"
    lock = Path(cargo_env["QUANTA_INDEX_CACHE_ROOT"]) / "resource-admission/build-test.lock"
    env = (
        cargo_env
        | mode
        | {
            "FAKE_CARGO_STARTED": str(started),
            "FAKE_CARGO_RELEASE": str(tmp_path / "unreleased"),
            "FAKE_CARGO_WAIT_SECONDS": "30",
        }
    )
    with running_cargow(env, "nextest", "run") as process:
        wait_for_marker(process, started)
        assert not lock.exists()
        process.send_signal(signal.SIGINT)
        _, stderr = process.communicate(timeout=5)
        assert process.returncode == 130, stderr.decode()
        assert b"KeyboardInterrupt" in stderr, stderr.decode()
        [observed] = records(cargo_env)
        assert observed["held"] is False
        assert not lock.exists()


def test_nextest_interrupt_before_child_signal_setup_cancels_startup(cargo_env, tmp_path):
    initializing = tmp_path / "initializing"
    executable_dir = Path(cargo_env["PATH"].split(os.pathsep)[0])
    bootstrap_python = executable_dir / "python3"
    bootstrap_python.write_text(
        "#!/bin/sh\n"
        'if [ "$#" -ge 4 ] && [ "$1" = "-c" ]; then\n'
        '    touch "$QIDX_TEST_INITIALIZING"\n'
        '    exec "$QIDX_TEST_PYTHON" -c "import time; time.sleep(30)"\n'
        "fi\n"
        'exec "$QIDX_TEST_PYTHON" "$@"\n'
    )
    bootstrap_python.chmod(0o755)
    env = cargo_env | {
        "QIDX_TEST_INITIALIZING": str(initializing),
        "QIDX_TEST_PYTHON": sys.executable,
    }
    with running_cargow(env, "nextest", "run") as process:
        wait_for_marker(process, initializing)
        process.send_signal(signal.SIGINT)
        _, stderr = process.communicate(timeout=5)
        assert process.returncode == 130, stderr.decode()
        assert not Path(cargo_env["FAKE_CARGO_RECORDS"]).exists()
        cache = Path(cargo_env["QUANTA_INDEX_CACHE_ROOT"])
        assert not list(cache.rglob(".nextest-config.*"))
        assert not list(cache.rglob(".cargow-signal.*"))
        assert not (cache / "resource-admission/build-test.lock").exists()


@pytest.mark.parametrize(
    ("command", "signal_target"),
    [
        pytest.param(("nextest", "list"), "wrapper-pid", id="list-wrapper-pid"),
        pytest.param(("nextest", "list"), "process-group", id="list-process-group"),
        pytest.param(("nextest", "run"), "wrapper-pid", id="run-wrapper-pid"),
        pytest.param(("nextest", "run"), "process-group", id="run-process-group"),
        pytest.param(("llvm-cov", "nextest"), "wrapper-pid", id="coverage-wrapper-pid"),
        pytest.param(("llvm-cov", "nextest"), "process-group", id="coverage-process-group"),
        pytest.param(("nextest", "list"), "proof-runner", id="list-proof-runner"),
        pytest.param(("nextest", "run"), "proof-runner", id="run-proof-runner"),
        pytest.param(
            (
                "nextest",
                "list",
                "--binaries-metadata",
                "bins.json",
                "--cargo-metadata",
                "cargo.json",
            ),
            "wrapper-pid",
            id="list-reused-metadata-wrapper-pid",
        ),
    ],
)
@pytest.mark.parametrize("signum", [signal.SIGTERM, signal.SIGINT], ids=["sigterm", "sigint"])
def test_nextest_cancellation_reaps_detached_test_before_releasing_slot(
    cargo_env, tmp_path, command, signal_target, signum
):
    started, reaped = tmp_path / "started", tmp_path / "reaped"
    reuses_metadata = "--binaries-metadata" in command
    cargo = Path(cargo_env["PATH"].split(os.pathsep)[0]) / "cargo"
    cargo.write_text(
        f"#!{sys.executable}\n"
        "import fcntl, os, signal, subprocess, sys, time\n"
        "from pathlib import Path\n"
        "argv = sys.argv[1:]\n"
        "if argv[:1] == ['--offline']:\n"
        "    argv = argv[1:]\n"
        "if argv[:2] == ['llvm-cov', 'nextest']:\n"
        "    # The admission guard signals the group, including the nested Nextest child.\n"
        "    # Keep the coverage supervisor alive until Nextest has reaped its test.\n"
        "    signal.signal(signal.SIGINT, lambda *_: None)\n"
        "    signal.signal(signal.SIGTERM, lambda *_: None)\n"
        "    raise SystemExit(subprocess.call([sys.executable, __file__, 'nextest', 'run', 'coverage-child']))\n"
        "runner = 'coverage-nextest' if argv[2:] == ['coverage-child'] else ' '.join(argv[:2])\n"
        "body = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(30)'],"
        " start_new_session=True)\n"
        "def cancel(signum, _frame):\n"
        "    time.sleep(0.2)\n"
        "    body.send_signal(signum)\n"
        "    body.wait(timeout=5)\n"
        "    lock = Path(os.environ['QUANTA_INDEX_CACHE_ROOT']) / 'resource-admission/build-test.lock'\n"
        "    try:\n"
        "        with lock.open('r+') as handle:\n"
        "            fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)\n"
        "    except BlockingIOError:\n"
        "        slot = 'held'\n"
        "    except FileNotFoundError:\n"
        "        slot = 'absent'\n"
        "    else:\n"
        "        slot = 'free'\n"
        "    Path(os.environ['QIDX_TEST_REAPED']).write_text(f'{signum} {slot}')\n"
        "    raise SystemExit(128 + signum)\n"
        "signal.signal(signal.SIGTERM, cancel)\n"
        "signal.signal(signal.SIGINT, cancel)\n"
        "started = Path(os.environ['QIDX_TEST_STARTED'])\n"
        "pending = started.with_suffix('.tmp')\n"
        "pending.write_text(f'{body.pid} {runner}')\n"
        "pending.replace(started)\n"
        "signal.pause()\n"
    )
    # Match retirement inventory collection's argv so it bypasses admission.
    cargo_prefix = [] if reuses_metadata else ["--offline"]
    invocation = [str(CARGOW), *cargo_prefix, *command]
    if signal_target == "proof-runner":
        invocation = [
            sys.executable,
            "-Bc",
            "import runpy, sys; "
            "runner = runpy.run_path('tools/ci/run-local-test-scope.py'); "
            "raise SystemExit(runner['_run_local_nextest'](sys.argv[1:], stdout=sys.stdout.buffer))",
            *invocation,
        ]
    with subprocess.Popen(
        invocation,
        cwd=ROOT,
        env=cargo_env
        | {
            "QIDX_TEST_STARTED": str(started),
            "QIDX_TEST_REAPED": str(reaped),
            "QUANTA_INDEX_RESOURCE_TIMEOUT_SECONDS": "45",
        },
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        start_new_session=True,
    ) as process:
        try:
            deadline = time.monotonic() + 30
            while not started.exists() and process.poll() is None and time.monotonic() < deadline:
                time.sleep(0.015)
            assert started.is_file(), f"Nextest did not report readiness, status={process.poll()}"
            _, runner = started.read_text().split(" ", 1)
            expected_runner = (
                "coverage-nextest" if command == ("llvm-cov", "nextest") else " ".join(command[:2])
            )
            assert runner == expected_runner
            if signal_target == "process-group":
                os.killpg(process.pid, signum)
            else:
                process.send_signal(signum)
            time.sleep(0.05)
            process.terminate()
            _, stderr = process.communicate(timeout=8)
            assert process.returncode == 128 + signum, stderr.decode()
            slot = "absent" if reuses_metadata else "held"
            assert reaped.is_file() and reaped.read_text() == f"{int(signum)} {slot}", (
                stderr.decode()
            )
            lock = Path(cargo_env["QUANTA_INDEX_CACHE_ROOT"]) / "resource-admission/build-test.lock"
            if reuses_metadata:
                assert not lock.exists()
            else:
                # Cleanup must precede return, but the lease must not outlive it.
                with lock.open("r+") as handle:
                    fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
                assert not list(lock.with_name(f"{lock.name}.queue").glob("*.waiter"))
        finally:
            if started.is_file() and not reaped.is_file():
                with suppress(ProcessLookupError):
                    body_pid, _ = started.read_text().split(" ", 1)
                    os.kill(int(body_pid), signal.SIGKILL)
                if reuses_metadata:
                    with suppress(ProcessLookupError):
                        os.killpg(process.pid, signal.SIGKILL)
            if process.poll() is None:
                process.kill()


@pytest.mark.parametrize(
    ("reuses_metadata", "force"),
    [
        pytest.param(True, False, id="frozen-list"),
        pytest.param(False, False, id="admitted-run"),
        pytest.param(True, True, id="frozen-list-forced"),
    ],
)
def test_retirement_owner_loss_keeps_leases_until_nextest_settles(
    cargo_env, tmp_path, reuses_metadata, force
):
    evidence = tmp_path / "evidence"
    evidence.mkdir()
    host_lock = Path(cargo_env["QUANTA_INDEX_CACHE_ROOT"]) / "resource-admission/build-test.lock"
    ready, stopping, release, settled = (
        tmp_path / name for name in ("ready", "stopping", "release", "settled")
    )
    unit = f"""
import fcntl, os, signal, sys, time
from contextlib import ExitStack
from pathlib import Path

os.setpgrp()
def stop(signum, _):
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
    Path({str(stopping)!r}).touch()
    if {force!r}:
        while True:
            signal.pause()
    deadline = time.monotonic() + 10
    while not Path({str(release)!r}).exists() and time.monotonic() < deadline:
        time.sleep(0.01)
    assert Path({str(release)!r}).exists()
    os.write(1, b'x' * 131072)
    os.write(2, b'y' * 131072)
    with ExitStack() as probes:
        paths = [Path({str(evidence)!r})]
        if not {reuses_metadata!r}:
            paths.append(Path({str(host_lock)!r}))
        for path in paths:
            fd = os.open(path, os.O_RDONLY)
            probes.callback(os.close, fd)
            try:
                fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                pass
            else:
                raise AssertionError(f'lease returned before settlement: {{path}}')
    Path({str(settled)!r}).touch()
    sys.exit(0)

signal.signal(signal.SIGTERM, stop)
marker = Path({str(ready)!r})
pending = marker.with_suffix('.tmp')
pending.write_text(str(os.getpid()))
pending.replace(marker)
signal.pause()
"""
    cargo = Path(cargo_env["PATH"].split(os.pathsep)[0]) / "cargo"
    runner = tmp_path / "runner"
    cargo.write_text(
        f"#!{sys.executable}\n"
        f"""
import os, signal, subprocess, sys
from pathlib import Path

def parent_of(pid):
    return int(subprocess.check_output(['ps', '-o', 'ppid=', '-p', str(pid)]))

admission = 0 if {reuses_metadata!r} else parent_of(os.getppid())
wrapper = os.getppid() if {reuses_metadata!r} else parent_of(admission)
output = subprocess.DEVNULL if {reuses_metadata!r} else None
child = subprocess.Popen([sys.executable, '-c', {unit!r}], stdout=output, stderr=output)

def stop(signum, _):
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
    if {reuses_metadata!r}:
        # Listing exits without forwarding to its separate list process group.
        os.write(1, b'x' * 131072)
        os.write(2, b'y' * 131072)
    else:
        os.killpg(child.pid, signum)
        child.wait()
    raise SystemExit(128 + signum)

signal.signal(signal.SIGTERM, stop)
marker = Path({str(runner)!r})
pending = marker.with_suffix('.tmp')
pending.write_text(f'{{wrapper}} {{admission}}')
pending.replace(marker)
signal.pause()
"""
    )
    command = [str(CARGOW), "nextest", "run"]
    if reuses_metadata:
        command = [
            str(CARGOW),
            "nextest",
            "list",
            "--binaries-metadata",
            "bins.json",
            "--cargo-metadata",
            "cargo.json",
        ]
    driver = """
import os, sys
from pathlib import Path
from tools.ci import retirement_nextest as retirement

evidence = Path(sys.argv[1])
root = Path.cwd()
if os.environ['QIDX_TEST_FORCE_SHUTDOWN'] == '1':
    retirement.NEXTEST_SHUTDOWN_SECONDS = 10
    retirement.CLEANUP_TIMEOUT_SECONDS = 2
retirement._require_frozen_checkout = lambda *_: None
retirement._capture_frozen_checkout = lambda *_: {}
retirement._reusable_captures = lambda *_: {}
retirement.release_capture_batches = lambda *_: [{
    'package': 'quanta-index-core', 'include_lib': True, 'test_targets': [],
    'features': [], 'filterset': 'test(=local)',
    'expected_events': ['quanta-index-core::quanta_index_core$local'],
}]
def capture(*args, _evidence_directory_fd, **kwargs):
    with (evidence / 'partial.json').open('xb') as output:
        retirement._run_capture_command(
            sys.argv[2:], cwd=root, env=dict(os.environ), stdout=output,
            evidence_fd=_evidence_directory_fd,
        )
    path = evidence / 'unexpected-source-manifest.json'
    path.touch()
    return path
retirement.capture_release_execution = capture
list(retirement.capture_release_roster(root, 'b' * 40, evidence, lane='proof-lane'))
"""

    def wait_for_exit(pid, timeout=8):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            state = subprocess.run(
                ["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True, timeout=2
            ).stdout.strip()
            if not state or state.startswith("Z"):
                return
            time.sleep(0.01)
        pytest.fail(f"process {pid} did not exit")

    with subprocess.Popen(
        [sys.executable, "-B", "-c", driver, str(evidence), *command],
        cwd=ROOT,
        env=cargo_env
        | {
            "QUANTA_INDEX_RESOURCE_TIMEOUT_SECONDS": "45",
            "QIDX_TEST_FORCE_SHUTDOWN": "1" if force else "0",
        },
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        start_new_session=True,
    ) as owner:
        unit_pid = None
        try:
            wait_for_marker(owner, ready)
            unit_pid = int(ready.read_text())
            wait_for_marker(owner, runner)
            wrapper_pid, admission_pid = map(int, runner.read_text().split())
            owner.kill()
            assert owner.wait(timeout=8) == -signal.SIGKILL
            deadline = time.monotonic() + 8
            while not stopping.exists() and time.monotonic() < deadline:
                time.sleep(0.01)
            assert stopping.exists(), "detached unit did not receive orderly shutdown"
            if admission_pid:
                os.kill(admission_pid, signal.SIGKILL)
            wait_for_exit(wrapper_pid)
            assert host_lock.exists() is (not reuses_metadata)
            assert not settled.exists()
            with ExitStack() as probes:
                paths = (evidence,) if reuses_metadata else (evidence, host_lock)
                descriptors = []
                for path in paths:
                    fd = os.open(path, os.O_RDONLY)
                    probes.callback(os.close, fd)
                    descriptors.append(fd)
                    with pytest.raises(BlockingIOError):
                        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
                release.touch()
                wait_for_exit(unit_pid, timeout=20 if force else 8)
                assert settled.exists() is (not force), "unexpected detached-unit settlement"
                deadline = time.monotonic() + 8
                for fd in descriptors:
                    while True:
                        try:
                            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
                            break
                        except BlockingIOError:
                            assert time.monotonic() < deadline, (
                                "settled unit left a custody lease held"
                            )
                            time.sleep(0.01)
            assert (evidence / "partial.json").is_file()
            assert not list(evidence.glob("*-source-manifest.json"))
        finally:
            release.touch()
            if owner.poll() is None:
                owner.kill()
            if unit_pid is not None and not settled.exists():
                with suppress(ProcessLookupError):
                    os.kill(unit_pid, signal.SIGKILL)


@pytest.mark.parametrize(
    "mode,ci,expected",
    [
        (None, None, True),
        ("auto", "true", False),
        ("1", "true", True),
        ("0", None, False),
        ("auto", "false", True),
    ],
)
def test_auto_local_ci_and_explicit_modes_have_observable_lock_ownership(
    cargo_env, mode, ci, expected
):
    if mode is not None:
        cargo_env["QUANTA_INDEX_RESOURCE_ADMISSION"] = mode
    if ci is not None:
        cargo_env["CI"] = ci
    result = run(cargo_env, "check", "--lib")
    assert result.returncode == 0, result.stderr
    assert records(cargo_env)[0]["held"] is expected
    assert ("cooperative resource admission disabled" in result.stderr) is (not expected)


@pytest.mark.parametrize("mode", ["maybe", ""])
def test_invalid_mode_refuses_before_cargo(cargo_env, mode):
    cargo_env["QUANTA_INDEX_RESOURCE_ADMISSION"] = mode
    result = run(cargo_env, "build")
    assert result.returncode == 2
    assert "invalid QUANTA_INDEX_RESOURCE_ADMISSION" in result.stderr
    assert not Path(cargo_env["FAKE_CARGO_RECORDS"]).exists()


def test_leaf_failure_exit_code_survives_admission(cargo_env):
    cargo_env["FAKE_CARGO_EXIT"] = "7"
    result = run(cargo_env, "build")
    assert result.returncode == 7, result.stderr
    assert records(cargo_env)[0]["held"] is True


def test_running_wrapper_keeps_leaf_status_during_an_in_place_edit(cargo_env, tmp_path):
    wrapper = tmp_path / "cargow"
    env_script = CARGOW.with_name("quanta-index-env.sh")
    (tmp_path / env_script.name).write_bytes(env_script.read_bytes())
    lines = CARGOW.read_text().splitlines(keepends=True)
    tail = next(index for index, line in enumerate(lines) if line.lstrip().startswith("end_ms="))
    # Keep the tail beyond any shell read-ahead while the leaf is running.
    lines.insert(tail, "# padding\n" * 8000)
    wrapper.write_text("".join(lines))
    wrapper.chmod(0o755)

    started = tmp_path / "started"
    release = tmp_path / "release"
    cargo_env.update(
        {
            "QUANTA_INDEX_RESOURCE_ADMISSION": "0",
            "QUANTA_INDEX_TARGET_GC": "0",
            "FAKE_CARGO_STARTED": str(started),
            "FAKE_CARGO_RELEASE": str(release),
            "FAKE_CARGO_EXIT": "7",
        }
    )
    with subprocess.Popen(
        [str(wrapper), "build"], cwd=ROOT, env=cargo_env, stderr=subprocess.PIPE, text=True
    ) as process:
        try:
            deadline = time.monotonic() + 10
            while not started.exists():
                assert process.poll() is None, process.communicate()[1]
                assert time.monotonic() < deadline, "fake Cargo did not start"
                time.sleep(0.01)
            wrapper.write_text("exit 97\n" * 12000)
        finally:
            release.touch()
        _, stderr = process.communicate(timeout=10)

    assert process.returncode == 7, stderr


def test_cargo_history_duration_uses_monotonic_clock(cargo_env, tmp_path):
    clock_calls = tmp_path / "clock-calls"
    fake_python = tmp_path / "bin" / "python3"
    fake_python.write_text(
        f"#!{sys.executable}\n"
        "import os, sys\n"
        "from pathlib import Path\n"
        f"calls = Path({str(clock_calls)!r})\n"
        "if sys.argv[1:2] == ['-c'] and 'import time; print(' in sys.argv[2]:\n"
        "    index = int(calls.read_text()) if calls.exists() else 0\n"
        "    calls.write_text(str(index + 1))\n"
        "    monotonic = 'clock_gettime_ns(time.CLOCK_MONOTONIC)' in sys.argv[2]\n"
        "    print(([1000, 1500] if monotonic else [5000, 3000])[index])\n"
        "else:\n"
        "    os.execv(sys.executable, [sys.executable, *sys.argv[1:]])\n"
    )
    fake_python.chmod(0o755)
    cargo_env["QUANTA_INDEX_BUILD_LOGGING"] = "1"

    result = run(cargo_env, "metadata", "--no-deps")
    assert result.returncode == 0, result.stderr
    assert clock_calls.read_text() == "2"
    history = tmp_path / "cache" / "state" / "build-profile" / "history.jsonl"
    event = json.loads(history.read_text().splitlines()[0])
    assert event["k"] == "cargo"
    assert event["cmd"] == "metadata"
    assert event["ms"] == 500


@pytest.mark.parametrize(
    "arguments,admitted",
    [
        ([], True),
        (["--binaries-metadata", "bins.json"], True),
        (["--cargo-metadata", "cargo.json"], True),
        (["--", "--skip", "--binaries-metadata", "--skip", "--cargo-metadata", "foo"], True),
        (["--binaries-metadata", "bins.json", "--cargo-metadata", "cargo.json"], False),
        (["--binaries-metadata=bins.json", "--cargo-metadata=cargo.json"], False),
    ],
)
def test_nextest_list_bypasses_only_with_both_reused_metadata_inputs(
    cargo_env, arguments, admitted
):
    result = run(cargo_env, "nextest", "list", *arguments)
    assert result.returncode == 0, result.stderr
    assert records(cargo_env)[0]["held"] is admitted


def test_distinct_lanes_share_one_resource_slot_with_a_live_marker_oracle(cargo_env, tmp_path):
    started, release = tmp_path / "first-started", tmp_path / "release"
    first_env = {
        **cargo_env,
        "FAKE_CARGO_STARTED": str(started),
        "FAKE_CARGO_RELEASE": str(release),
        # The wrapper may do lane setup before the second leaf reaches the
        # one-second lock wait. Keep the first leaf alive through that wait.
        "FAKE_CARGO_WAIT_SECONDS": "30",
    }
    first = subprocess.Popen(
        [str(CARGOW), "--lane", "dev-lane", "build"],
        cwd=ROOT,
        env=first_env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        deadline = time.monotonic() + 5
        while not started.exists():
            assert first.poll() is None, first.communicate()
            assert time.monotonic() < deadline, "first leaf never acquired the slot"
            time.sleep(0.01)
        second_marker = tmp_path / "second-started"
        second_env = {**cargo_env, "FAKE_CARGO_STARTED": str(second_marker)}
        blocked = run(second_env, "--lane", "clippy-lane", "clippy")
        assert blocked.returncode == 124, blocked.stderr
        assert "resource admission wait timed out" in blocked.stderr
        assert not second_marker.exists()
        release.touch()
        _, error = first.communicate(timeout=10)
        assert first.returncode == 0, error
        resumed = run(second_env, "--lane", "clippy-lane", "clippy")
        assert resumed.returncode == 0, resumed.stderr
        assert second_marker.read_text() == "started"
        observed = records(cargo_env)
        assert len(observed) == 2 and all(row["held"] for row in observed)
        assert observed[0]["target"] != observed[1]["target"]
    finally:
        release.touch()
        if first.poll() is None:
            first.communicate(timeout=12)


@pytest.mark.parametrize("prefix", [[], ["+nightly", "--offline"]])
def test_workspace_daemon_preparation_and_main_each_acquire_without_recursion(cargo_env, prefix):
    result = run(
        cargo_env, "--lane", "test-workspace-lane", *prefix, "nextest", "run", "--workspace"
    )
    assert result.returncode == 0, result.stderr
    observed = records(cargo_env)
    assert len(observed) == 2 and all(row["held"] for row in observed)
    assert observed[0]["argv"] == [
        *prefix,
        "build",
        "--workspace",
        "--bin",
        "quanta-index-searchd",
        "--locked",
        "--profile",
        "test",
        "--message-format=json-render-diagnostics",
    ]
    assert observed[1]["argv"][: len(prefix) + 3] == [*prefix, "nextest", "run", "--workspace"]
    pin = Path(observed[1]["pin"])
    assert pin.name == "quanta-index-searchd"
    assert pin.parent.parent == Path(cargo_env["QUANTA_INDEX_CACHE_ROOT"]).resolve()
    assert not pin.parent.exists()
    assert result.stderr.count("resource admission: admitted") == 2
    assert result.stderr.count("resource admission: released") == 2


@pytest.mark.parametrize(
    ("prefix", "runner", "options", "build_options"),
    [
        ([], ["nextest", "run"], ["--offline"], ["--locked", "--offline"]),
        ([], ["nextest", "run"], ["--frozen"], ["--frozen"]),
        ([], ["test"], ["--offline"], ["--locked", "--offline"]),
        ([], ["llvm-cov", "nextest"], ["--offline", "--frozen"], ["--frozen"]),
        ([], ["nextest", "run"], ["--", "--offline", "--frozen"], ["--locked"]),
        (["--offline"], ["nextest", "run"], ["--offline"], ["--offline", "--locked"]),
        (["--frozen"], ["nextest", "run"], ["--offline"], ["--frozen"]),
        (["--locked"], ["test"], ["--offline"], ["--locked", "--offline"]),
    ],
)
def test_workspace_searchd_build_preserves_offline_constraints(
    cargo_env, prefix, runner, options, build_options
):
    result = run(cargo_env, *prefix, *runner, "--workspace", *options)
    assert result.returncode == 0, result.stdout + result.stderr
    build, main = records(cargo_env)
    constraints = {"--locked", "--offline", "--frozen"}
    assert [flag for flag in build["argv"] if flag in constraints] == build_options
    assert [flag for flag in main["argv"] if flag in constraints] == [
        flag for flag in [*prefix, *options] if flag in constraints
    ]


@pytest.mark.parametrize(
    ("runner", "options", "build_options"),
    [
        (["test"], [], ["--profile", "test"]),
        (["nextest", "run"], ["--profile", "ci"], ["--profile", "test"]),
        (["nextest", "run"], ["-r"], ["-r"]),
        (["nextest", "run"], ["--cargo-profile", "release"], ["--profile", "release"]),
        (["nextest", "run"], ["--cargo-profile=bench"], ["--profile", "bench"]),
        (["test"], ["--profile=release"], ["--profile", "release"]),
        (["llvm-cov", "nextest"], ["--profile", "ci"], ["--profile", "test"]),
        (["llvm-cov", "nextest"], ["--cargo-profile", "bench"], ["--profile", "bench"]),
        (
            ["nextest", "run"],
            ["--target", "aarch64-apple-darwin", "--target-dir=custom"],
            ["--target", "aarch64-apple-darwin", "--target-dir=custom", "--profile", "test"],
        ),
        (
            ["test"],
            ["--manifest-path=Cargo.toml", "--config", "profile.test.opt-level=1"],
            [
                "--manifest-path=Cargo.toml",
                "--config",
                "profile.test.opt-level=1",
                "--profile",
                "test",
            ],
        ),
        (
            ["test"],
            ["--", "--release", "--target=fixture", "--profile=bench"],
            ["--profile", "test"],
        ),
    ],
)
def test_workspace_searchd_build_follows_runner_compilation_options(
    cargo_env, runner, options, build_options
):
    result = run(cargo_env, *runner, "--workspace", *options)
    assert result.returncode == 0, result.stdout + result.stderr
    build, main = records(cargo_env)
    build_args = build["argv"]
    if runner[0] == "llvm-cov":
        build_args = build_args[:-2]
        assert build["argv"][-2] == "--target-dir"
    assert build_args == [
        "build",
        "--workspace",
        "--bin",
        "quanta-index-searchd",
        "--locked",
        *build_options,
        "--message-format=json-render-diagnostics",
    ]
    assert main["argv"][: len(runner) + 1] == [*runner, "--workspace"]


@pytest.mark.parametrize(
    "mode,exit_code", [("prepared", 0), ("env-failure", 42), ("env-missing", 1)]
)
def test_workspace_coverage_uses_tool_environment_only_for_the_searchd_build(
    cargo_env, tmp_path, mode, exit_code
):
    selected = tmp_path / "coverage-argv.json"
    env = cargo_env | {
        "FAKE_COVERAGE_ENV_RECORD": str(selected),
        "FAKE_COVERAGE_ENV_EXIT": "42" if mode == "env-failure" else "0",
        "FAKE_COVERAGE_ENV_EMPTY": "1" if mode == "env-missing" else "",
    }
    result = run(
        env,
        "llvm-cov",
        "nextest",
        "--workspace",
        "--manifest-path=Cargo.toml",
        "--offline",
        "--target=host",
        "--coverage-target-only",
        "--dep-coverage",
        "fixture-dependency",
        "--no-cfg-coverage",
        "--remap-path-prefix",
        "--",
        "--no-rustc-wrapper",
    )
    assert result.returncode == exit_code, result.stdout + result.stderr
    assert json.loads(selected.read_text()) == [
        "llvm-cov",
        "show-env",
        "--sh",
        "--manifest-path=Cargo.toml",
        "--locked",
        "--offline",
        "--target=host",
        "--coverage-target-only",
        "--dep-coverage",
        "fixture-dependency",
        "--no-cfg-coverage",
        "--remap-path-prefix",
    ]
    if exit_code:
        assert not Path(cargo_env["FAKE_CARGO_RECORDS"]).exists()
    else:
        build, nextest = records(cargo_env)
        assert build["coverage_env"] == "1"
        assert nextest["coverage_env"] is None
        assert nextest["pin"] is not None
    assert not list(Path(cargo_env["QUANTA_INDEX_CACHE_ROOT"]).glob(".cargow-searchd-pin.*"))


@pytest.mark.parametrize("external_target", (False, True), ids=("lane", "external-target"))
def test_workspace_coverage_preserves_untracked_preparation_profiles(
    cargo_env, tmp_path, external_target
):
    env = cargo_env | {"FAKE_PREPARATION_PROFILE": "1"}
    if external_target:
        env.update(
            QUANTA_INDEX_PRESERVE_CARGO_TARGET_DIR="1",
            CARGO_TARGET_DIR=str(tmp_path / "external-target"),
        )
    result = run(env, "llvm-cov", "nextest", "--workspace")
    assert result.returncode == 0, result.stderr
    build, nextest = records(cargo_env)
    profile = Path(build["preparation_profile"])
    assert profile.parent.parent == Path(build["target"]).resolve()
    if external_target:
        assert profile.parent.parent == (tmp_path / "external-target").resolve()
    else:
        assert profile.is_relative_to(
            Path(cargo_env["QUANTA_INDEX_CACHE_ROOT"]).resolve() / "target"
        )
    assert profile.read_bytes() == b"untracked LLVM preparation profile"
    assert str(profile.parent) in result.stderr
    assert profile.parent != Path(nextest["pin"]).parent
    assert not Path(nextest["pin"]).parent.exists()


@pytest.mark.parametrize("preserve", [[], ["--no-clean"], ["--no-report"]])
def test_workspace_coverage_cleans_before_the_build_or_preserves_existing_data(cargo_env, preserve):
    result = run(
        cargo_env | {"FAKE_COVERAGE_CLEAN_EXIT": "43"},
        "llvm-cov",
        "nextest",
        "--workspace",
        *preserve,
    )
    if preserve:
        assert result.returncode == 0, result.stdout + result.stderr
        build, nextest = records(cargo_env)
        assert build["held"] is nextest["held"] is True
    else:
        assert result.returncode == 43, result.stdout + result.stderr
        assert not Path(cargo_env["FAKE_CARGO_RECORDS"]).exists()
    assert result.stderr.count("resource admission: admitted") == 1
    assert result.stderr.count("resource admission: released") == 1


@pytest.mark.parametrize(
    "admission",
    [
        {"QUANTA_INDEX_RESOURCE_ADMISSION": "1"},
        {"QUANTA_INDEX_RESOURCE_ADMISSION": "0"},
        {"CI": "true"},
    ],
    ids=["with-admission", "explicit-off", "ci-auto"],
)
@pytest.mark.parametrize("stale", [False, True], ids=["no-default-bin", "stale-default-bin"])
def test_workspace_nextest_pins_the_configured_host_artifact(cargo_env, admission, stale):
    arch = {"arm64": "aarch64", "AMD64": "x86_64"}.get(platform.machine(), platform.machine())
    system = "apple-darwin" if sys.platform == "darwin" else "unknown-linux-gnu"
    target = f"{arch}-{system}"
    env = (
        cargo_env
        | admission
        | {
            "FAKE_CONFIGURED_TARGET": target,
            "FAKE_RUN_SEARCHD_PIN": "1",
            "FAKE_VERIFY_SEARCHD_FDS": "1",
            "FAKE_STALE_SEARCHD": "1" if stale else "",
        }
    )
    result = run(env, "--config", f'build.target="{target}"', "nextest", "run", "--workspace")

    assert result.returncode == 0, result.stderr
    build, nextest = records(cargo_env)
    held = admission.get("QUANTA_INDEX_RESOURCE_ADMISSION") == "1"
    assert build["held"] is nextest["held"] is held
    assert nextest["pin_output"] == "current-build"
    target_dir = Path(build["target"])
    built = target_dir / target / "debug/quanta-index-searchd"
    dev, ino, digest = nextest["pin_binding"].split(":")
    assert int(dev) >= 0 and int(ino) > 0
    assert digest == hashlib.sha256(built.read_bytes()).hexdigest()
    default = target_dir / "debug/quanta-index-searchd"
    assert default.is_file() is stale
    if stale:
        assert subprocess.check_output([default], text=True).strip() == "previously-built-default"
    assert not Path(nextest["pin"]).parent.exists()


@pytest.mark.parametrize("witness", [False, True])
def test_workspace_nextest_preserves_externally_supplied_searchd(cargo_env, tmp_path, witness):
    supplied = tmp_path / "release searchd"
    supplied.write_text("#!/bin/sh\nprintf 'supplied-release\\n'\n")
    supplied.chmod(0o500)
    env = cargo_env | {"QUANTA_INDEX_SEARCHD_BIN": str(supplied), "FAKE_RUN_SEARCHD_PIN": "1"}
    if witness:
        env["QUANTA_PROOF_DAEMON_WITNESS_DIR"] = str(tmp_path / "witnesses")

    result = run(env, "nextest", "run", "--workspace")

    assert result.returncode == 0, result.stderr
    [observed] = records(env)
    assert observed["pin"] == str(supplied)
    assert observed["pin_binding"] is None
    assert observed["pin_output"] == "supplied-release"


@pytest.mark.parametrize("binding", ["missing", "workspace-auto-pin"])
def test_release_witness_refuses_to_use_the_workspace_auto_pin(cargo_env, tmp_path, binding):
    env = cargo_env | {"QUANTA_PROOF_DAEMON_WITNESS_DIR": str(tmp_path / "witnesses")}
    if binding == "workspace-auto-pin":
        env["QUANTA_INDEX_SEARCHD_BIN"] = str(tmp_path / "pinned-searchd")
        env["QIDX_CARGOW_AUTO_SEARCHD_PIN"] = "1"

    result = run(env, "nextest", "run", "--workspace")

    assert result.returncode == 2, result.stderr
    assert "release daemon witness requires an explicitly supplied QUANTA_INDEX_SEARCHD_BIN" in (
        result.stderr
    )
    assert not Path(env["FAKE_CARGO_RECORDS"]).exists()

    listed = run(env, "nextest", "list", "--workspace")
    assert listed.returncode == 0, listed.stderr
    assert len(records(env)) == 1


@pytest.mark.parametrize(
    "artifact_mode",
    [
        "missing",
        "duplicate",
        "missing-terminal",
        "failed-terminal",
        "nonexecutable",
        "symlink",
        "fifo",
        "test-profile",
    ],
)
def test_workspace_nextest_refuses_unproven_searchd_artifact(cargo_env, artifact_mode):
    result = run(
        cargo_env | {"FAKE_SEARCHD_ARTIFACT": artifact_mode}, "nextest", "run", "--workspace"
    )

    assert result.returncode == 1, result.stdout + result.stderr
    assert "workspace searchd artifact" in result.stderr
    [build] = records(cargo_env)
    assert build["argv"][0] == "build"
    assert build["held"] is True
    cache = Path(cargo_env["QUANTA_INDEX_CACHE_ROOT"])
    assert not list(cache.glob(".cargow-searchd-pin.*"))


def test_workspace_nextest_preserves_failed_searchd_build_status(cargo_env):
    result = run(cargo_env | {"FAKE_CARGO_EXIT": "7"}, "nextest", "run", "--workspace")

    assert result.returncode == 7, result.stdout + result.stderr
    [build] = records(cargo_env)
    assert build["argv"][0] == "build"
    cache = Path(cargo_env["QUANTA_INDEX_CACHE_ROOT"])
    assert not list(cache.glob(".cargow-searchd-pin.*"))


def test_workspace_exclude_tree_failure_stops_before_searchd_build(cargo_env):
    result = run(
        cargo_env | {"FAKE_CARGO_EXIT": "7"},
        "nextest",
        "run",
        "--workspace",
        "--exclude",
        "quanta-index-catalog",
    )

    assert result.returncode == 7, result.stderr
    [query] = records(cargo_env)
    assert query["argv"][0] == "tree"
    assert not list(Path(cargo_env["QUANTA_INDEX_CACHE_ROOT"]).glob(".cargow-searchd-pin.*"))


@pytest.mark.parametrize(
    "command,admission",
    [
        (("nextest", "run"), True),
        (("llvm-cov", "nextest"), True),
        (("test",), True),
        (("nextest", "run"), False),
    ],
    ids=["nextest-run", "llvm-cov-nextest", "cargo-test", "nextest-admission-off"],
)
@pytest.mark.parametrize("signum", [signal.SIGINT, signal.SIGTERM], ids=["sigint", "sigterm"])
def test_workspace_pin_build_cancellation_stops_before_tests(
    cargo_env, tmp_path, command, admission, signum
):
    started, release = tmp_path / "pin-build-started", tmp_path / "pin-build-release"
    env = cargo_env | {
        "FAKE_CARGO_STARTED": str(started),
        "FAKE_CARGO_RELEASE": str(release),
        "FAKE_CARGO_WAIT_SECONDS": "30",
        "QUANTA_INDEX_RESOURCE_ADMISSION": str(int(admission)),
        "QUANTA_INDEX_RESOURCE_TIMEOUT_SECONDS": "45",
    }
    with running_cargow(env, *command, "--workspace") as process:
        wait_for_marker(process, started)
        [build] = records(cargo_env)
        assert build["argv"][0] == "build"
        assert build["held"] is admission
        stale_bin = Path(build["target"]) / "debug/quanta-index-searchd"
        stale_bin.parent.mkdir(parents=True, exist_ok=True)
        stale_bin.write_text("#!/bin/sh\nexit 91\n")
        stale_bin.chmod(0o755)

        process.send_signal(signum)
        try:
            _, stderr = process.communicate(timeout=5)
        except subprocess.TimeoutExpired:
            release.touch()
            process.communicate(timeout=10)
            phases = [row["argv"][0] for row in records(cargo_env)]
            pytest.fail(
                f"cancelled pin build waited for release; status={process.returncode}, phases={phases}"
            )

    assert process.returncode == 128 + signum, stderr.decode()
    assert records(cargo_env) == [build]
    assert stale_bin.read_text() == "#!/bin/sh\nexit 91\n"
    assert stderr.count(b"resource admission: admitted") == int(admission)
    assert stderr.count(b"resource admission: released") == int(admission)
    cache = Path(cargo_env["QUANTA_INDEX_CACHE_ROOT"])
    assert not list((cache / "resource-admission/build-test.lock.queue").glob("*.waiter"))
    assert (cache / "resource-admission/build-test.lock").exists() is admission
    assert not list(cache.rglob(".cargow-signal.*"))
    assert not list(cache.glob(".cargow-searchd-pin.*"))
    follow_up = run(cargo_env, "build")
    assert follow_up.returncode == 0, follow_up.stderr
    observed = records(cargo_env)
    assert len(observed) == 2 and observed[1]["held"] is True


def gate_workspace_pin_phases(cargo_env, gates):
    python = Path(cargo_env["PATH"].split(os.pathsep)[0]) / "python3"
    python.write_text(
        f"#!{sys.executable}\n"
        "import os, sys, time\n"
        "from pathlib import Path\n"
        "phase = ''\n"
        "if len(sys.argv) >= 5 and Path(sys.argv[2]).name == 'cargow_searchd_artifact.py' and sys.argv[3] == 'capture':\n"
        "    phase = 'capture'\n"
        "if len(sys.argv) == 5 and Path(sys.argv[2]).name == 'cargow_searchd_artifact.py' and sys.argv[3] == 'read-binding':\n"
        "    phase = 'binding'\n"
        "if len(sys.argv) == 7 and Path(sys.argv[2]).name == 'cargow_searchd_artifact.py' and sys.argv[3] == 'create' and sys.argv[5] == 'store':\n"
        "    phase = 'handoff'\n"
        "if phase and (gate := os.environ.get(f'FAKE_CARGOW_GATE_{phase}')):\n"
        "    if phase in ('capture', 'binding'):\n"
        "        state = os.fstat(0)\n"
        "        Path(f'{gate}.fd').write_text(f'{state.st_mode}:{state.st_nlink}')\n"
        "    Path(f'{gate}.ready').touch()\n"
        "    release = Path(f'{gate}.release')\n"
        "    deadline = time.monotonic() + 15\n"
        "    while not release.exists():\n"
        "        if time.monotonic() >= deadline:\n"
        "            raise SystemExit(91)\n"
        "        time.sleep(0.01)\n"
        "os.execv(sys.executable, [sys.executable, *sys.argv[1:]])\n"
    )
    python.chmod(0o755)
    return cargo_env | {f"FAKE_CARGOW_GATE_{phase}": str(gate) for phase, gate in gates.items()}


def test_workspace_pin_survives_another_admitted_build(cargo_env, tmp_path):
    capture, handoff = tmp_path / "capture", tmp_path / "handoff"
    env = gate_workspace_pin_phases(cargo_env, {"capture": capture, "handoff": handoff}) | {
        "QUANTA_INDEX_RESOURCE_ADMISSION": "1",
        "QUANTA_INDEX_RESOURCE_WAIT_SECONDS": "10",
    }
    cache = Path(env["QUANTA_INDEX_CACHE_ROOT"])
    lock = cache / "resource-admission/build-test.lock"
    lane = ("--lane", "test-workspace-lane")
    with running_cargow(
        env | {"FAKE_RUN_SEARCHD_PIN": "1"}, *lane, "nextest", "run", "--workspace"
    ) as first:
        wait_for_marker(first, capture.with_suffix(".ready"))
        [original] = records(env)
        with lock.open("r+") as lease:
            try:
                fcntl.flock(lease, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                capture_under_lease = True
            else:
                capture_under_lease = False
        with running_cargow(
            env | {"FAKE_SEARCHD_OUTPUT": "concurrent-build-output"},
            *lane,
            "build",
            "-p",
            "quanta-index-searchd-runtime",
            "--bin",
            "quanta-index-searchd",
            "--no-default-features",
            "--locked",
        ) as second:
            assert select.select([second.stderr], [], [], 5)[0]
            waiting = second.stderr.readline()
            assert b"resource admission: waiting " in waiting, waiting.decode()
            capture.with_suffix(".release").touch()
            _, stderr = second.communicate(timeout=10)
            assert second.returncode == 0, stderr.decode()

        wait_for_marker(first, handoff.with_suffix(".ready"))
        shared = Path(original["target"]) / "debug/quanta-index-searchd"
        assert subprocess.check_output([shared], text=True).strip() == "concurrent-build-output"
        handoff.with_suffix(".release").touch()
        _, stderr = first.communicate(timeout=10)

    assert first.returncode == 0, stderr.decode()
    original, replacement, nextest = records(env)
    assert original["target"] == replacement["target"] == nextest["target"]
    assert all(call["held"] for call in (original, replacement, nextest))
    assert nextest["pin_output"] == "current-build"
    assert capture_under_lease
    assert not list(cache.glob(".cargow-searchd-pin.*"))
    assert not list(lock.with_name(f"{lock.name}.queue").glob("*.waiter"))


@pytest.mark.parametrize("signum", [signal.SIGINT, signal.SIGTERM], ids=["sigint", "sigterm"])
def test_workspace_root_selection_cancellation_stops_before_build(cargo_env, tmp_path, signum):
    started, release = tmp_path / "selector-started", tmp_path / "selector-release"
    env = cargo_env | {
        "FAKE_CARGO_STARTED": str(started),
        "FAKE_CARGO_RELEASE": str(release),
        "FAKE_CARGO_WAIT_SECONDS": "30",
    }
    with running_cargow(env, "nextest", "run", "--workspace", "--exclude", "unrelated") as process:
        wait_for_marker(process, started)
        [selection] = records(cargo_env)
        assert selection["argv"][0] == "tree"
        process.send_signal(signum)
        try:
            _, stderr = process.communicate(timeout=5)
        except subprocess.TimeoutExpired:
            release.touch()
            process.communicate(timeout=10)
            pytest.fail("workspace root selection waited for release after cancellation")

    assert process.returncode == 128 + signum, stderr.decode()
    assert records(cargo_env) == [selection]
    cache = Path(cargo_env["QUANTA_INDEX_CACHE_ROOT"])
    assert not list(cache.glob(".cargow-searchd-pin.*"))
    assert not list(Path(selection["target"]).glob(".cargow-signal.*"))


@pytest.mark.parametrize("signum", [signal.SIGINT, signal.SIGTERM], ids=["sigint", "sigterm"])
@pytest.mark.parametrize("phase", ["capture", "handoff"])
def test_workspace_pin_capture_or_handoff_cancellation_stops_before_nextest(
    cargo_env, tmp_path, phase, signum
):
    gate = tmp_path / phase
    env = gate_workspace_pin_phases(cargo_env, {phase: gate})
    with running_cargow(env, "nextest", "run", "--workspace") as process:
        wait_for_marker(process, gate.with_suffix(".ready"))
        [build] = records(cargo_env)
        assert build["argv"][0] == "build"
        assert build["held"] is True
        assert (Path(build["target"]) / "debug/quanta-index-searchd").is_file()
        process.send_signal(signum)
        if phase == "handoff":
            gate.with_suffix(".release").touch()
        _, stderr = process.communicate(timeout=5)

    assert process.returncode == 128 + signum, stderr.decode()
    assert records(cargo_env) == [build]
    assert stderr.count(b"resource admission: admitted") == 1
    assert stderr.count(b"resource admission: released") == 1
    target = Path(build["target"])
    assert not list(target.glob(".nextest-config.*"))
    assert not list(target.glob(".cargow-signal.*"))
    cache = Path(cargo_env["QUANTA_INDEX_CACHE_ROOT"])
    assert not list(cache.glob(".cargow-searchd-pin.*"))
    if phase == "capture":
        follow_up = run(cargo_env, "build")
        assert follow_up.returncode == 0, follow_up.stderr
        assert records(cargo_env)[-1]["held"] is True


@pytest.mark.parametrize("replaced", ("pin", "marker", "config", "pin-profile"))
@pytest.mark.parametrize(
    "signum", (None, signal.SIGINT, signal.SIGTERM), ids=("exit", "sigint", "sigterm")
)
def test_workspace_nextest_cleanup_preserves_replaced_output(
    cargo_env, tmp_path, request, replaced, signum
):
    started, release = tmp_path / "test-started", tmp_path / "test-release"
    env = cargo_env | {
        "FAKE_TEST_STARTED": str(started),
        "FAKE_TEST_RELEASE": str(release),
        "FAKE_CARGO_WAIT_SECONDS": "20",
        "FAKE_RUN_SEARCHD_PIN": "1",
        "QUANTA_INDEX_RESOURCE_ADMISSION": "1",
    }
    lock = Path(env["QUANTA_INDEX_CACHE_ROOT"]) / "resource-admission/build-test.lock"
    with running_cargow(env, "nextest", "run", "--workspace") as process:
        wait_for_marker(process, started)
        build, nextest = records(env)
        assert build["held"] and nextest["held"] and nextest["pin_output"] == "current-build"
        assert Path(nextest["store"]) == Path(nextest["target"]).resolve() / "nextest"
        if replaced in {"pin", "pin-profile"}:
            original = Path(nextest["pin"]).parent
        elif replaced == "config":
            if sys.platform == "darwin":
                original = Path(nextest["store_config"])
                # Explicitly remove the flag to reach the cleanup identity
                # check. A simple rename is rejected while it is set.
                os.chflags(original, 0)
                request.addfinalizer(lambda: original.unlink(missing_ok=True))
                request.addfinalizer(
                    lambda: original.with_name(original.name + "-held").unlink(missing_ok=True)
                )
                receipt = darwin_nextest_registry(env) / (
                    original.name.removeprefix(".nextest-config.") + ".toml"
                )
                request.addfinalizer(lambda: receipt.unlink(missing_ok=True))
            else:
                (original,) = Path(nextest["target"]).glob(".nextest-config.*")
        else:
            (original,) = Path(nextest["target"]).glob(".cargow-signal.*")
        if replaced == "pin-profile":
            held = original
            foreign = original / "preparation-123-456.profraw"
        else:
            held = original.rename(original.with_name(original.name + "-held"))
            foreign = original
        if replaced == "pin":
            original.mkdir()
            foreign = original / "foreign-output"
        foreign.write_bytes(b"independent owner")
        foreign_stat = foreign.stat()
        with lock.open("rb") as probe:
            with pytest.raises(BlockingIOError):
                fcntl.flock(probe.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        if signum is None:
            release.touch()
        else:
            process.send_signal(signum)
        _, stderr = process.communicate(timeout=12)
    assert process.returncode == (1 if signum is None else 128 + signum), stderr.decode()
    assert foreign.read_bytes() == b"independent owner"
    assert os.path.samestat(foreign.stat(), foreign_stat) and held.exists()
    with lock.open("rb") as probe:
        fcntl.flock(probe.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)


@pytest.mark.parametrize("replaced", ["pin", "marker"])
def test_workspace_nextest_rejects_replaced_pin_or_marker_before_cargo(
    cargo_env, tmp_path, replaced
):
    gate = tmp_path / "handoff"
    env = gate_workspace_pin_phases(cargo_env, {"handoff": gate}) | {"FAKE_RUN_SEARCHD_PIN": "1"}
    with running_cargow(env, "nextest", "run", "--workspace") as process:
        wait_for_marker(process, gate.with_suffix(".ready"))
        [build] = records(env)
        if replaced == "pin":
            cache = Path(env["QUANTA_INDEX_CACHE_ROOT"])
            (pin,) = cache.glob(".cargow-searchd-pin.*")
            original = pin / "quanta-index-searchd"
        else:
            (original,) = Path(build["target"]).glob(".cargow-signal.*")
        held = original.rename(tmp_path / "held-original")
        owned = held.read_bytes()
        foreign = b"#!/bin/sh\nprintf 'foreign-executable\\n'\n"
        original.write_bytes(foreign)
        original.chmod(0o700)
        foreign_stat = original.stat()
        gate.with_suffix(".release").touch()
        _, stderr = process.communicate(timeout=10)

    assert process.returncode == 1, stderr.decode()
    assert records(env) == [build]
    assert original.read_bytes() == foreign and os.path.samestat(original.stat(), foreign_stat)
    assert held.read_bytes() == owned


@pytest.mark.parametrize(
    "fault",
    ["recreated-build-events", "recreated-binding", "coordinated-binding-image", "in-place-image"],
)
@pytest.mark.parametrize("admission", ["0", "1"], ids=["without-admission", "with-admission"])
def test_workspace_nextest_uses_anonymous_searchd_handoff(cargo_env, tmp_path, fault, admission):
    phase = "capture" if fault == "recreated-build-events" else "binding"
    gate = tmp_path / phase
    env = gate_workspace_pin_phases(cargo_env, {phase: gate}) | {
        "FAKE_RUN_SEARCHD_PIN": "1",
        "FAKE_VERIFY_SEARCHD_FDS": "1",
        "QUANTA_INDEX_RESOURCE_ADMISSION": admission,
    }
    foreign = tmp_path / "foreign" / "quanta-index-searchd"
    foreign.parent.mkdir()
    body = b"#!/bin/sh\nprintf 'foreign-executable\\n'\n"
    foreign.write_bytes(body)
    foreign.chmod(0o700)
    foreign_info = foreign.stat()

    with running_cargow(env, "nextest", "run", "--workspace") as process:
        wait_for_marker(process, gate.with_suffix(".ready"))
        [build] = records(env)
        assert build["held"] is (admission == "1")
        mode, links = (int(part) for part in gate.with_suffix(".fd").read_text().split(":"))
        assert stat.S_ISREG(mode) and links == 0
        (pin,) = Path(env["QUANTA_INDEX_CACHE_ROOT"]).glob(".cargow-searchd-pin.*")
        executable = pin / "quanta-index-searchd"
        if fault in {"coordinated-binding-image", "in-place-image"}:
            original = executable.stat()
            executable.chmod(0o700)
            executable.write_bytes(body)
            executable.chmod(0o500)
            assert os.path.samestat(executable.stat(), original)
        report = None
        if fault == "recreated-build-events":
            report = pin / "build.jsonl"
            output = [
                {
                    "reason": "compiler-artifact",
                    "manifest_path": str(ROOT / "crates/quanta-index-searchd-runtime/Cargo.toml"),
                    "target": {"name": executable.name, "kind": ["bin"]},
                    "profile": {"test": False},
                    "executable": str(foreign),
                },
                {"reason": "build-finished", "success": True},
            ]
            report_bytes = "".join(json.dumps(row) + "\n" for row in output).encode()
        if fault in {"recreated-binding", "coordinated-binding-image"}:
            report = pin / "path"
            path = executable.resolve() if fault == "coordinated-binding-image" else foreign
            info = path.stat()
            binding = f"{info.st_dev}:{info.st_ino}:{hashlib.sha256(body).hexdigest()}"
            report_bytes = b"\0".join((os.fsencode(path), binding.encode(), b""))
        if report is not None:
            with report.open("xb") as stream:
                stream.write(report_bytes)
            report_info = report.stat()
        gate.with_suffix(".release").touch()
        _, stderr = process.communicate(timeout=10)

    assert process.returncode == 1, stderr.decode()
    if fault in {"coordinated-binding-image", "in-place-image"}:
        assert b"workspace searchd executable changed before handoff" in stderr
        assert records(env) == [build]
    else:
        assert b"untracked temporary output preserved" in stderr
        first_call, nextest = records(env)
        assert first_call == build
        assert nextest["held"] is (admission == "1")
        assert nextest["pin_output"] == "current-build"
    if report is not None:
        assert os.path.samestat(report.stat(), report_info) and report.read_bytes() == report_bytes
    else:
        assert not pin.exists()
    assert os.path.samestat(foreign.stat(), foreign_info) and foreign.read_bytes() == body


@pytest.mark.parametrize(
    "arguments",
    [
        ["nextest", "run", "--help"],
        ["nextest", "run", "--workspace", "--help"],
        ["nextest", "list", "-h"],
        ["test", "--workspace", "--help"],
        ["+nightly", "--offline", "test", "--workspace", "--help"],
    ],
)
def test_cargo_help_never_acquires_admission_or_prepares_searchd(cargo_env, arguments):
    result = run(cargo_env, *arguments)

    assert result.returncode == 0, result.stderr
    [observed] = records(cargo_env)
    assert observed["argv"] == arguments
    assert observed["held"] is False
    assert observed["pin"] is None


@pytest.mark.parametrize("command", [["test"], ["nextest", "run"]])
def test_harness_arguments_do_not_request_workspace_preparation_or_cargo_help(cargo_env, command):
    arguments = [*command, "--", "--workspace", "--help"]
    result = run(cargo_env, *arguments)

    assert result.returncode == 0, result.stderr
    [observed] = records(cargo_env)
    assert observed["held"] is True
    assert observed["pin"] is None
    assert observed["argv"][-3:] == arguments[-3:]


@pytest.mark.parametrize("prefix", [[], ["--config", "net.offline = true"]])
def test_nextest_store_uses_the_external_lane_and_preserves_user_arguments(
    cargo_env, tmp_path, prefix
):
    cargo_env["QUANTA_INDEX_CACHE_ROOT"] = str(tmp_path / 'cache "with spaces"')
    user_args = ["--config-file", "project.toml", "--tool-config-file", "caller:/custom.toml"]
    test_args = ["--", "--skip", "example"]

    result = run(cargo_env, *prefix, "nextest", "run", *user_args, *test_args)

    assert result.returncode == 0, result.stderr
    observed = records(cargo_env)[0]
    config_path = Path(observed["store_config"])
    assert observed["argv"] == [
        *prefix,
        "nextest",
        "run",
        *user_args,
        "--tool-config-file",
        f"quanta-index-cargow-store:{config_path}",
        *test_args,
    ]
    assert Path(observed["store"]) == Path(observed["target"]).resolve() / "nextest"
    if sys.platform == "darwin":
        assert not config_path.exists()
    else:
        assert config_path.parent == Path("/proc/self/fd")
    assert not list(Path(observed["target"]).glob(".nextest-config.*"))
    assert not list(Path(observed["target"]).glob(".cargow-signal.*"))


@pytest.mark.parametrize("stale_bootstrap", [False, True], ids=["caller-config", "stale-bootstrap"])
def test_workspace_pin_preserves_inherited_nextest_tool_config_fds(
    cargo_env, tmp_path, stale_bootstrap
):
    first, second = (tmp_path / name for name in ("first.toml", "second.toml"))
    first_config, second_config = (
        '[store]\ndir = "/caller-first"\n',
        '[store]\ndir = "/caller-second"\n',
    )
    first.write_text(first_config)
    second.write_text(second_config)
    env = cargo_env | {
        "FAKE_CALLER_CONFIG_FDS": "1",
        "FAKE_RUN_SEARCHD_PIN": "1",
        "FAKE_VERIFY_SEARCHD_FDS": "1",
        "QUANTA_INDEX_RESOURCE_ADMISSION": "0",
    }
    if stale_bootstrap:
        env["QIDX_CARGOW_SEARCHD_FDS"] = "74:75"
    user_args = ["--tool-config-file", "/dev/fd/74", "--tool-config-file", "/dev/fd/75"]
    test_args = ["--", "--skip", "example"]

    result = run(
        env,
        "nextest",
        "run",
        "--workspace",
        *user_args,
        *test_args,
        command_prefix=(
            "bash",
            "-c",
            'exec 74<"$1" 75<"$2"; shift 2; exec "$@"',
            "caller-config-fixture",
            str(first),
            str(second),
        ),
    )

    assert first.read_text() == first_config and second.read_text() == second_config
    if stale_bootstrap:
        assert result.returncode != 0
        assert "workspace searchd binding requires an anonymous file" in result.stderr
        assert not Path(env["FAKE_CARGO_RECORDS"]).exists()
        return
    assert result.returncode == 0, result.stderr
    build, nextest = records(env)
    assert build["held"] is nextest["held"] is False
    assert nextest["pin_output"] == "current-build"
    assert nextest["caller_stores"] == ["/caller-first", "/caller-second"]
    assert nextest["argv"] == [
        "nextest",
        "run",
        "--workspace",
        *user_args,
        "--tool-config-file",
        f"quanta-index-cargow-store:{nextest['store_config']}",
        *test_args,
    ]


@pytest.mark.parametrize("admission", ["0", "1"])
@pytest.mark.parametrize(
    "command", [("nextest", "run"), ("llvm-cov", "nextest", "--ignore-run-fail")]
)
def test_nextest_reads_bound_store_config_after_cargo_entry(
    cargo_env, tmp_path, admission, command
):
    started, release, consumed = (tmp_path / name for name in ("started", "release", "consumed"))
    env = cargo_env | {
        "FAKE_TEST_STARTED": str(started),
        "FAKE_TEST_RELEASE": str(release),
        "FAKE_LATE_STORE_CONFIG_RECORD": str(consumed),
        "QUANTA_INDEX_RESOURCE_ADMISSION": admission,
    }
    caller = "caller:/custom.toml"
    foreign = '[store]\ndir = "/foreign"\n'
    with running_cargow(
        env, *command, "--tool-config-file", caller, "--", "--skip", "example"
    ) as process:
        wait_for_marker(process, started)
        [observed] = records(env)
        target = Path(observed["target"])
        path = Path(observed["store_config"])
        assert observed["argv"][-7:] == [
            "--tool-config-file",
            caller,
            "--tool-config-file",
            f"quanta-index-cargow-store:{path}",
            "--",
            "--skip",
            "example",
        ]
        if sys.platform == "darwin":
            with pytest.raises(PermissionError):
                path.rename(path.with_suffix(".moved"))
        else:
            (source,) = target.glob(".nextest-config.*")
            source.rename(source.with_suffix(".moved"))
            source.write_text(foreign)
        release.touch()
        _, stderr = process.communicate(timeout=12)

    expected = f"[store]\ndir = {json.dumps(str(target.resolve() / 'nextest'))}\n"
    reads = json.loads(consumed.read_text())
    assert len(reads) == 2 and reads[0] == reads[1], stderr.decode()
    if sys.platform == "darwin":
        expected = f"# cargow-store {path.name.removeprefix('.nextest-config.')}\n" + expected
        ownership, _, body = reads[0].partition("\n")
        assert ownership.startswith("# cargow-receipt ") and body == expected
        assert json.loads(ownership.removeprefix("# cargow-receipt "))["sha256"] == (
            hashlib.sha256(body.encode()).hexdigest()
        )
    else:
        assert reads[0] == expected, stderr.decode()
    if sys.platform == "darwin":
        assert process.returncode == 0, stderr.decode()
        assert not path.exists()
        assert not list(darwin_nextest_registry(env).iterdir())
    else:
        assert process.returncode == 1, stderr.decode()
        assert source.read_text() == foreign


@pytest.mark.parametrize("kind", ["signal", "store", "pin", "profile"])
def test_cargow_rejects_fifo_at_claim_handoff_without_waiting(cargo_env, tmp_path, kind):
    if kind == "store" and sys.platform == "darwin":
        pytest.skip("Darwin materializes its store under the immutable registry")
    interpreter = Path(cargo_env["PATH"].split(os.pathsep)[0]) / "python3"
    changed = tmp_path / "replaced-claim.json"
    interpreter.write_text(
        f"#!{sys.executable}\n"
        "import json, os, subprocess, sys\n"
        "from pathlib import Path\n"
        "if len(sys.argv) == 5 and Path(sys.argv[2]).name == 'cargow_searchd_artifact.py':\n"
        "    command = sys.argv[3]\n"
        "    if command in ('check', 'hold'):\n"
        "        claim = json.loads(sys.argv[4])\n"
        "        path = Path(claim['path'])\n"
        "        prefixes = {'signal': '.cargow-signal.', 'store': '.nextest-config.',\n"
        "                    'pin': '.cargow-searchd-pin.', 'profile': '.cargow-coverage-preparation.'}\n"
        "        record = Path(os.environ['QIDX_TEST_REPLACED'])\n"
        "        if path.name.startswith(prefixes[os.environ['QIDX_TEST_CLAIM']]) and not record.exists():\n"
        "            if command == 'check':\n"
        "                subprocess.run([sys.executable, *sys.argv[1:]], check=True)\n"
        "            held = path.rename(path.with_name(path.name + '.held'))\n"
        "            os.mkfifo(path, 0o600)\n"
        "            cargo_records = Path(os.environ['FAKE_CARGO_RECORDS'])\n"
        "            size = cargo_records.stat().st_size if cargo_records.exists() else 0\n"
        "            record.write_text(json.dumps({'path': str(path), 'held': str(held), 'claim': claim, 'size': size}))\n"
        "            if command == 'check':\n"
        "                raise SystemExit(0)\n"
        "os.execv(sys.executable, [sys.executable, *sys.argv[1:]])\n"
    )
    interpreter.chmod(0o755)
    env = cargo_env | {"QIDX_TEST_CLAIM": kind, "QIDX_TEST_REPLACED": str(changed)}
    command = {
        "pin": ("nextest", "run", "--workspace"),
        "profile": ("llvm-cov", "nextest", "--workspace"),
    }.get(kind, ("nextest", "run"))
    with running_cargow(env, *command) as process:
        _, stderr = process.communicate(timeout=10)
        assert process.returncode == 1, stderr.decode()
    result = json.loads(changed.read_text())
    original, replaced = Path(result["held"]), Path(result["path"])
    assert replaced.is_fifo()
    assert [original.stat().st_dev, original.stat().st_ino] == result["claim"]["identity"]
    if kind in {"pin", "profile"}:
        assert original.is_dir()
        assert b"Not a directory" in stderr
    else:
        assert original.read_text() == result["claim"].get("contents", "")
        assert b"temporary output ownership changed" in stderr
    cargo_records = Path(cargo_env["FAKE_CARGO_RECORDS"])
    assert (cargo_records.stat().st_size if cargo_records.exists() else 0) == result["size"]


def test_cargow_claim_holder_lives_until_controller_pipe_closes(tmp_path):
    creation = subprocess.run(
        [sys.executable, "-B", str(ARTIFACT_TOOL), "create", str(tmp_path), "signal"],
        check=True,
        capture_output=True,
        text=True,
    )
    path, token = creation.stdout.splitlines()
    with subprocess.Popen(
        [sys.executable, "-B", str(ARTIFACT_TOOL), "hold", token],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    ) as holder:
        assert holder.stdout is not None
        try:
            readable, _, _ = select.select([holder.stdout], [], [], 5)
            assert readable and holder.stdout.readline() == b"held\n"
            holder.send_signal(signal.SIGTERM)
            assert holder.poll() is None
            assert Path(path).exists()
        finally:
            holder.stdout.close()
            try:
                assert holder.wait(timeout=5) == 0
            except subprocess.TimeoutExpired:
                holder.kill()
                holder.wait(timeout=5)
                raise


@pytest.mark.skipif(sys.platform != "linux", reason="Linux sealed Nextest config")
@pytest.mark.parametrize("change", ["omit-seal", "change-bytes"])
def test_nextest_refuses_unverified_sealed_store_config(tmp_path, change):
    inline = (
        "import fcntl, os, sys\n"
        "from pathlib import Path\n"
        "sys.path.insert(0, sys.argv[1])\n"
        "import cargow_searchd_artifact as artifact\n"
        "target = Path(sys.argv[2])\n"
        "claim = artifact.create_claim(target, 'store', target / 'nextest')\n"
        "fcntl_call = fcntl.fcntl\n"
        "def change_before_seal(fd, command, *args):\n"
        "    if command == fcntl.F_ADD_SEALS:\n"
        "        if sys.argv[3] == 'omit-seal':\n"
        "            args = (args[0] & ~fcntl.F_SEAL_WRITE,)\n"
        "        else:\n"
        "            assert os.pwrite(fd, b'X', 0) == 1\n"
        "    return fcntl_call(fd, command, *args)\n"
        "fcntl.fcntl = change_before_seal\n"
        "try:\n"
        "    with artifact.nextest_config(claim, ['cargo', artifact.STORE_TOOL + claim['path']]):\n"
        "        raise AssertionError('unverified store config admitted')\n"
        "finally:\n"
        "    artifact.clean_claim(claim)\n"
    )
    result = subprocess.run(
        [sys.executable, "-B", "-c", inline, str(ARTIFACT_TOOL.parent), str(tmp_path), change],
        capture_output=True,
        text=True,
        timeout=5,
    )
    error = "missing required seals" if change == "omit-seal" else "changed before sealing"
    assert result.returncode != 0 and error in result.stderr
    assert not list(tmp_path.iterdir())


def darwin_nextest_registry(env):
    cache = os.fsencode(os.path.abspath(env["QUANTA_INDEX_CACHE_ROOT"]))
    scope = hashlib.sha256(cache).hexdigest()[:24]
    return Path("/private/tmp") / f".quanta-nextest-store-v1.{os.geteuid()}.{scope}"


@pytest.mark.skipif(sys.platform != "darwin", reason="Darwin immutable flag and flock")
@pytest.mark.parametrize(
    "phase",
    [
        "before-intent",
        "receipt-written",
        "before-link",
        "before-flag",
        "after-flag",
        "foreign",
        "receipt-name-drift-after-flag",
        "receipt-bytes-drift-after-flag",
        "receipt-bytes-drift-in-read-after-flag",
        "receipt-bytes-drift-after-public-sync",
        "legacy-bound",
        "legacy-intent-drift",
        "legacy-intent-drift-after-flag",
        "legacy-config-bytes-drift-after-flag",
        "legacy-config-name-drift-after-flag",
        "legacy-public-reappears-after-sync",
        "legacy-staged-reappears-after-sync",
    ],
)
def test_darwin_store_hard_loss_reaps_only_durable_owned_output(cargo_env, tmp_path, phase):
    program = r"""
import json, os, sys, time
from pathlib import Path

sys.path.insert(0, sys.argv[1])
import cargow_searchd_artifact as artifact

phase, gate = sys.argv[2:4]
plan = artifact.darwin_store_plan("/interrupted/nextest")

def stop_at_checkpoint(*_args):
    Path(gate).with_suffix(".plan").write_text(json.dumps(plan))
    Path(gate).touch()
    time.sleep(60)
    raise AssertionError("owner should have been killed")

if phase.startswith("legacy-"):
    with artifact.darwin_store_registry(create=True) as (parent, registry):
        token = plan["darwin_store"]
        staged = (artifact.DARWIN_STORE_PARENT / artifact.darwin_store_registry_name()
                  / (token + ".config"))
        public = phase not in {"legacy-bound", "legacy-staged-reappears-after-sync"}
        if public:
            staged = Path(plan["path"])
        staged.write_text(plan["contents"])
        staged.chmod(0o400)
        if public:
            import stat
            os.chflags(staged, stat.UF_IMMUTABLE)
        receipt = {
            "version": 1,
            "token": token,
            "parent": artifact.identity(os.fstat(parent)),
            "registry": artifact.identity(os.fstat(registry)),
            "identity": artifact.identity(staged.stat()),
            "contents": plan["contents"],
        }
        fd = os.open(token + ".json", os.O_WRONLY | os.O_CREAT | os.O_EXCL,
                     0o600, dir_fd=registry)
        with os.fdopen(fd, "w") as stream:
            json.dump(receipt, stream)
            stream.flush()
            os.fsync(fd)
        os.fsync(registry)
        if phase == "legacy-staged-reappears-after-sync":
            staged.unlink()
            os.fsync(registry)
    stop_at_checkpoint()
if phase == "before-intent":
    artifact.write_darwin_store_receipt = stop_at_checkpoint
elif phase == "receipt-written":
    artifact.os.fchmod = stop_at_checkpoint
elif phase == "before-link":
    artifact.os.link = lambda *_args, **_kwargs: stop_at_checkpoint()
elif phase == "before-flag":
    artifact.set_darwin_immutable = stop_at_checkpoint
with artifact.darwin_nextest_config(plan):
    stop_at_checkpoint()
"""
    gate = tmp_path / "checkpoint"
    registry = darwin_nextest_registry(cargo_env)
    with subprocess.Popen(
        [sys.executable, "-B", "-c", program, str(ARTIFACT_TOOL.parent), phase, str(gate)],
        env=cargo_env,
        stderr=subprocess.PIPE,
    ) as owner:
        try:
            wait_for_marker(owner, gate)
            plan = json.loads(gate.with_suffix(".plan").read_text())
        finally:
            if owner.poll() is None:
                owner.kill()
            _, diagnostic = owner.communicate(timeout=5)
    assert owner.returncode == -signal.SIGKILL, diagnostic.decode()
    config = Path(plan["path"])
    token = plan["darwin_store"]
    record = registry / (token + (".json" if phase.startswith("legacy-") else ".toml"))
    staged_v1 = registry / (token + ".config")
    legacy = registry / ("e" * 32 + ".config")
    legacy.write_bytes(b"unbound legacy preparation")
    legacy_stat = legacy.stat()
    moved = config.with_suffix(".moved-" + token)
    saved_config = config.with_suffix(".foreign-" + token)
    saved_receipt = record.with_suffix(".saved")
    try:
        if phase == "before-intent":
            assert not config.exists() and record.read_bytes() == b""
            assert not record.stat().st_flags & stat.UF_IMMUTABLE
        elif phase in {"receipt-written", "before-link"}:
            assert not config.exists() and record.stat().st_nlink == 1
            assert stat.S_IMODE(record.stat().st_mode) == (
                0o600 if phase == "receipt-written" else 0o400
            )
        elif phase == "legacy-bound":
            assert not config.exists() and record.is_file() and staged_v1.is_file()
        elif phase.endswith("-reappears-after-sync"):
            target = config if phase == "legacy-public-reappears-after-sync" else staged_v1
            original_receipt = record.read_bytes()
            record_stat = record.stat()
            fault = r"""
import fcntl, os, sys
from pathlib import Path

sys.path.insert(0, sys.argv[1])
import cargow_searchd_artifact as artifact

target, token = Path(sys.argv[2]), sys.argv[3]
public = sys.argv[4] == 'legacy-public-reappears-after-sync'
probe = os.open(target, os.O_RDONLY) if public else None
try:
    with artifact.darwin_store_registry() as (parent, registry):
        sync = os.fsync

        def publish_after_sync(fd):
            sync(fd)
            if fd == (parent if public else registry):
                assert not target.exists()
                if probe is not None:
                    try:
                        fcntl.flock(probe, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    except BlockingIOError:
                        pass
                    else:
                        raise AssertionError('config lease returned before intent settled')
                target.write_bytes(b'foreign output after sync')

        artifact.os.fsync = publish_after_sync
        try:
            artifact.reap_darwin_store(parent, registry, token)
        except ValueError as error:
            if 'temporary config ownership changed' not in str(error):
                raise
        else:
            raise AssertionError('reappearing name erased the v1 intent')
finally:
    if probe is not None:
        os.close(probe)
"""
            result = subprocess.run(
                [
                    sys.executable,
                    "-B",
                    "-c",
                    fault,
                    str(ARTIFACT_TOOL.parent),
                    str(target),
                    token,
                    phase,
                ],
                env=cargo_env,
                capture_output=True,
                text=True,
                timeout=10,
                check=False,
            )
            assert result.returncode == 0, result.stderr
            foreign = target.stat()
        elif phase.startswith("legacy-"):
            owned_contents = config.read_bytes()
            config_stat = config.stat()
            record_stat = record.stat()
            assert config_stat.st_flags & stat.UF_IMMUTABLE
            original_receipt = record.read_bytes()
            original = json.loads(original_receipt)
            changed_record = json.dumps(
                {**original, "contents": original["contents"] + "# drift\n"}
            )
            fault = r"""
import os, sys
from pathlib import Path

sys.path.insert(0, sys.argv[1])
import cargow_searchd_artifact as artifact

record, config = map(Path, sys.argv[2:4])
token, replacement = sys.argv[4:6]
fault_phase = sys.argv[6]
moved = Path(sys.argv[7])
config_stat = config.stat()
pread = os.pread

def change_intent_after_config_read(fd, size, offset):
    raw = pread(fd, size, offset)
    if os.path.samestat(os.fstat(fd), config_stat):
        record.write_text(replacement)
    return raw

if fault_phase == "legacy-intent-drift":
    artifact.os.pread = change_intent_after_config_read
else:
    set_immutable = artifact.set_darwin_immutable

    def change_after_flag_clear(fd, enabled):
        set_immutable(fd, enabled)
        if not enabled:
            if fault_phase == "legacy-config-name-drift-after-flag":
                config.rename(moved)
                config.write_bytes(b"foreign config bytes")
            elif fault_phase == "legacy-config-bytes-drift-after-flag":
                config.chmod(0o600)
                config.write_bytes(b"foreign config bytes")
                config.chmod(0o400)
            else:
                record.write_text(replacement)

    artifact.set_darwin_immutable = change_after_flag_clear
with artifact.darwin_store_registry() as (parent, registry):
    try:
        artifact.reap_darwin_store(parent, registry, token)
    except ValueError as error:
        expected_error = ("temporary config" if fault_phase.startswith("legacy-config-")
                          else "Nextest store intent changed during recovery")
        if expected_error not in str(error):
            raise
    else:
        raise AssertionError("changed configuration or intent must refuse recovery")
"""
            result = subprocess.run(
                [
                    sys.executable,
                    "-B",
                    "-c",
                    fault,
                    str(ARTIFACT_TOOL.parent),
                    str(record),
                    str(config),
                    token,
                    changed_record,
                    phase,
                    str(moved),
                ],
                env=cargo_env,
                capture_output=True,
                text=True,
                timeout=10,
                check=False,
            )
            assert result.returncode == 0, result.stderr
        else:
            assert os.path.samestat(record.stat(), config.stat())
            assert bool(config.stat().st_flags & stat.UF_IMMUTABLE) == (phase != "before-flag")
        if phase == "foreign":
            owned_contents = config.read_bytes()
            os.chflags(config, 0)
            config.rename(moved)
            config.write_bytes(owned_contents)
            config.chmod(0o400)
            os.chflags(config, stat.UF_IMMUTABLE)
            foreign = config.stat()
        elif phase.startswith("receipt-") and "-drift-" in phase:
            original = record.read_bytes()
            owned = record.stat()
            fault = r"""
import os, sys
from pathlib import Path

sys.path.insert(0, sys.argv[1])
import cargow_searchd_artifact as artifact

record = Path(sys.argv[2])
token, phase = sys.argv[3:5]
with artifact.darwin_store_registry() as (parent, registry):
    set_immutable, sync, pread = artifact.set_darwin_immutable, os.fsync, os.pread
    armed = False

    def change_record():
        if phase == "receipt-name-drift-after-flag":
            record.rename(record.with_suffix(".saved"))
        else:
            record.chmod(0o600)
        record.write_bytes(b"foreign receipt bytes")
        record.chmod(0o400)

    def flag(fd, enabled):
        global armed
        set_immutable(fd, enabled)
        if not enabled:
            if phase == "receipt-bytes-drift-in-read-after-flag":
                armed = True
            else:
                change_record()

    def read_after_flag(fd, size, offset):
        global armed
        raw = pread(fd, size, offset)
        if armed:
            armed = False
            change_record()
        return raw

    def after_sync(fd):
        sync(fd)
        if fd == parent:
            change_record()

    if phase.endswith("-after-flag"):
        artifact.set_darwin_immutable = flag
        if phase == "receipt-bytes-drift-in-read-after-flag":
            artifact.os.pread = read_after_flag
    else:
        artifact.os.fsync = after_sync
    try:
        artifact.reap_darwin_store_receipt(parent, registry, token)
    except ValueError as error:
        if "temporary config" not in str(error):
            raise
    else:
        raise AssertionError("changed receipt must refuse recovery")
"""
            result = subprocess.run(
                [
                    sys.executable,
                    "-B",
                    "-c",
                    fault,
                    str(ARTIFACT_TOOL.parent),
                    str(record),
                    token,
                    phase,
                ],
                env=cargo_env,
                capture_output=True,
                text=True,
                timeout=10,
                check=False,
            )
            assert result.returncode == 0, result.stderr
            assert record.read_bytes() == b"foreign receipt bytes"
            if phase.endswith("-after-flag"):
                assert os.path.samestat(config.stat(), owned)
                assert config.stat().st_flags & stat.UF_IMMUTABLE
            else:
                assert not config.exists()
                assert os.path.samestat(record.stat(), owned)
            # Repair only the fixture's injection so the existing front door
            # proves that the preserved recovery link is still usable.
            if saved_receipt.exists():
                foreign_stat = record.stat()
                assert not os.path.samestat(foreign_stat, owned)
                assert os.path.samestat(saved_receipt.stat(), owned)
                os.chflags(config, 0)
                saved_receipt.replace(record)
                os.chflags(config, stat.UF_IMMUTABLE)
            else:
                if config.exists():
                    os.chflags(config, 0)
                record.chmod(0o600)
                record.write_bytes(original)
                record.chmod(0o400)
                if config.exists():
                    os.chflags(config, stat.UF_IMMUTABLE)

        for _ in range(2):
            resumed = run(cargo_env, "nextest", "run")
            assert resumed.returncode == 0, resumed.stderr
            assert os.path.samestat(legacy.stat(), legacy_stat)
            assert legacy.read_bytes() == b"unbound legacy preparation"
            assert f"preserved Nextest preparation {legacy.name}" in resumed.stderr
            if phase == "foreign":
                assert "preserved Nextest store intent" in resumed.stderr
                assert record.is_file() and os.path.samestat(config.stat(), foreign)
                assert config.read_bytes() == owned_contents
                assert config.stat().st_flags & stat.UF_IMMUTABLE
            elif phase == "before-intent":
                assert not config.exists() and record.read_bytes() == b""
                assert "Nextest store receipt does not match its owner" in resumed.stderr
            elif phase.startswith("legacy-intent-drift"):
                assert os.path.samestat(config.stat(), config_stat)
                assert os.path.samestat(record.stat(), record_stat)
                assert config.read_bytes() == owned_contents
                assert config.stat().st_flags & stat.UF_IMMUTABLE
                assert record.read_text() == changed_record
                assert "preserved Nextest store intent" in resumed.stderr
            elif phase.startswith("legacy-config-"):
                held = moved if phase == "legacy-config-name-drift-after-flag" else config
                assert os.path.samestat(held.stat(), config_stat)
                assert held.stat().st_flags & stat.UF_IMMUTABLE
                assert config.read_bytes() == b"foreign config bytes"
                assert os.path.samestat(record.stat(), record_stat)
                assert record.read_bytes() == original_receipt
                assert "preserved Nextest store intent" in resumed.stderr
            elif phase.endswith("-reappears-after-sync"):
                assert target.read_bytes() == b"foreign output after sync"
                assert os.path.samestat(target.stat(), foreign)
                assert os.path.samestat(record.stat(), record_stat)
                assert record.read_bytes() == original_receipt
                assert "preserved Nextest store intent" in resumed.stderr
            else:
                assert not config.exists() and not record.exists()
                assert not staged_v1.exists()
        if phase.startswith("legacy-config-"):
            if moved.exists():
                config.rename(saved_config)
                os.chflags(moved, 0)
                moved.rename(config)
            else:
                os.chflags(config, 0)
                config.chmod(0o600)
                config.write_bytes(owned_contents)
                config.chmod(0o400)
            os.chflags(config, stat.UF_IMMUTABLE)
            resumed = run(cargo_env, "nextest", "run")
            assert resumed.returncode == 0, resumed.stderr
            assert not config.exists() and not record.exists()
            if saved_config.exists():
                assert saved_config.read_bytes() == b"foreign config bytes"
        if phase.endswith("-reappears-after-sync"):
            target.rename(saved_config)
            resumed = run(cargo_env, "nextest", "run")
            assert resumed.returncode == 0, resumed.stderr
            assert not target.exists() and not record.exists()
            assert os.path.samestat(saved_config.stat(), foreign)
            assert saved_config.read_bytes() == b"foreign output after sync"
    finally:
        if config.exists():
            os.chflags(config, 0)
            config.unlink()
        if moved.exists():
            os.chflags(moved, 0)
            moved.unlink()
        saved_config.unlink(missing_ok=True)
        legacy.unlink(missing_ok=True)
        staged_v1.unlink(missing_ok=True)
        if saved_receipt.exists():
            os.chflags(saved_receipt, 0)
            saved_receipt.unlink()
        if record.exists():
            os.chflags(record, 0)
        record.unlink(missing_ok=True)
        registry.rmdir()


@pytest.mark.skipif(sys.platform != "darwin", reason="Darwin immutable flag and flock")
@pytest.mark.parametrize("phase", ["before-link", "before-flag", "after-flag", "before-exec"])
def test_darwin_store_refuses_replaced_registry_before_cargo(cargo_env, tmp_path, phase):
    registry = darwin_nextest_registry(cargo_env)
    previous = registry.with_name(registry.name + "-held")
    foreign = registry.with_name(registry.name + "-foreign")
    plan_path = tmp_path / "plan.json"
    program = r"""
import json, os, sys
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, sys.argv[1])
import cargow_searchd_artifact as artifact

phase, plan_path, registry, previous = sys.argv[2:6]
registry, previous = Path(registry), Path(previous)
plan = artifact.darwin_store_plan('/refused/nextest')
Path(plan_path).write_text(json.dumps(plan))
record = plan['darwin_store'] + '.toml'

def replace_registry():
    registry.rename(previous)
    registry.mkdir(mode=0o700)
    (registry / record).write_bytes(b'foreign registry contents')

sync, flag = os.fsync, artifact.set_darwin_immutable
if phase in {'before-link', 'before-flag'}:
    descriptor_name = registry if phase == 'before-link' else registry.parent
    def replace_after_receipt_sync(fd):
        sync(fd)
        if (not previous.exists()
                and (phase == 'before-link' or Path(plan['path']).exists())
                and os.path.samestat(os.fstat(fd), descriptor_name.stat())):
            replace_registry()
    artifact.os.fsync = replace_after_receipt_sync
elif phase == 'after-flag':
    def replace_after_flag(fd, enabled):
        flag(fd, enabled)
        if enabled:
            replace_registry()
    artifact.set_darwin_immutable = replace_after_flag
else:
    os.environ['QIDX_CARGOW_RETIREMENT_LAUNCH'] = 'fixture'
    sys.modules['tools.ci.retirement_nextest'] = SimpleNamespace(
        require_retirement_cargo_launch=lambda _: replace_registry()
    )

def refuse_exec(*_args):
    raise AssertionError('Cargo must not start with a detached registry')

artifact.os.execvp = refuse_exec
try:
    artifact.main(['exec', 'null', json.dumps(plan), 'cargo', 'nextest', 'run',
                   '--tool-config-file', artifact.STORE_TOOL + plan['path']])
except ValueError as error:
    print(error, file=sys.stderr)
    sys.exit(1)
"""
    result = subprocess.run(
        [
            sys.executable,
            "-B",
            "-c",
            program,
            str(ARTIFACT_TOOL.parent),
            phase,
            str(plan_path),
            str(registry),
            str(previous),
        ],
        env=cargo_env,
        capture_output=True,
        text=True,
        timeout=10,
        check=False,
    )
    plan = json.loads(plan_path.read_text())
    config = Path(plan["path"])
    record = plan["darwin_store"] + ".toml"
    try:
        assert result.returncode == 1 and "temporary output ownership changed" in result.stderr
        foreign_stat = (registry / record).stat()
        assert (registry / record).read_bytes() == b"foreign registry contents"
        if phase == "before-link":
            assert not config.exists()
        else:
            assert os.path.samestat(config.stat(), (previous / record).stat())
            assert not config.stat().st_flags & stat.UF_IMMUTABLE

        registry.rename(foreign)
        previous.rename(registry)
        resumed = run(cargo_env, "nextest", "run")
        assert resumed.returncode == 0, resumed.stderr
        assert not config.exists() and not (registry / record).exists()
        assert os.path.samestat((foreign / record).stat(), foreign_stat)
        assert (foreign / record).read_bytes() == b"foreign registry contents"
    finally:
        if config.exists():
            os.chflags(config, 0)
            config.unlink()
        for directory in (registry, previous, foreign):
            if directory.exists():
                entry = directory / record
                if entry.exists():
                    os.chflags(entry, 0)
                    entry.unlink()
                directory.rmdir()


@pytest.mark.skipif(sys.platform != "darwin", reason="Darwin immutable flag and flock")
@pytest.mark.parametrize("admission", ["0", "1"])
def test_darwin_store_survives_hard_loss_while_detached_nextest_reader_is_live(
    cargo_env, tmp_path, admission
):
    reader = tmp_path / "reader.py"
    reader.write_text(
        "import sys, time\n"
        "from pathlib import Path\n"
        "config, gate = map(Path, sys.argv[1:])\n"
        "deadline = time.monotonic() + 30\n"
        "gate.with_suffix('.ready').touch()\n"
        "while not gate.with_suffix('.release').exists():\n"
        "    if time.monotonic() >= deadline:\n"
        "        raise SystemExit(91)\n"
        "    time.sleep(0.01)\n"
        "gate.with_suffix('.result').write_text(config.read_text())\n"
    )
    gate = tmp_path / "reader"
    env = cargo_env | {
        "QUANTA_INDEX_RESOURCE_ADMISSION": admission,
        "FAKE_STORE_READER": str(reader),
        "FAKE_STORE_GATE": str(gate),
        "FAKE_CARGO_RELEASE": str(tmp_path / "cargo-must-be-killed"),
        "FAKE_CARGO_WAIT_SECONDS": "30",
    }
    registry = darwin_nextest_registry(cargo_env)
    try:
        with running_cargow(env, "nextest", "run") as owner:
            wait_for_marker(owner, gate.with_suffix(".ready"))
            [observed] = records(env)
            config = Path(observed["store_config"])
            record = registry / (config.name.removeprefix(".nextest-config.") + ".toml")
            original = config.stat()
            assert os.path.samestat(record.stat(), original)
            expected = config.read_text()
            owner.kill()
            os.kill(observed["cargo_pid"], signal.SIGKILL)
            owner.communicate(timeout=10)
        assert owner.returncode == -signal.SIGKILL

        resumed = run(cargo_env | {"QUANTA_INDEX_RESOURCE_ADMISSION": admission}, "nextest", "run")
        assert resumed.returncode == 0, resumed.stderr
        assert record.is_file() and os.path.samestat(config.stat(), original)
        assert config.stat().st_flags & stat.UF_IMMUTABLE
        gate.with_suffix(".release").touch()
        with config.open("rb") as probe:
            deadline = time.monotonic() + 10
            while True:
                try:
                    fcntl.flock(probe.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
                except BlockingIOError:
                    assert time.monotonic() < deadline, "reader retained its store lease"
                    time.sleep(0.01)
                else:
                    break
        assert gate.with_suffix(".result").read_text() == expected
        for _ in range(2):
            resumed = run(cargo_env, "nextest", "run")
            assert resumed.returncode == 0, resumed.stderr
            assert not config.exists() and not record.exists()
        assert not list(registry.iterdir())
    finally:
        gate.with_suffix(".release").touch()
        if registry.is_dir() and not list(registry.iterdir()):
            registry.rmdir()


@pytest.mark.parametrize(
    "arguments",
    [["+stable", "build"], ["--locked", "build"], ["project-probe", "--help"]],
)
def test_commands_with_unknown_syntax_use_normal_admission(cargo_env, arguments):
    result = run(cargo_env, *arguments)
    assert result.returncode == 0, result.stderr
    assert records(cargo_env)[0]["held"] is True


@pytest.mark.parametrize("control", ["WAIT", "TIMEOUT"])
def test_explicit_empty_resource_deadline_is_rejected(cargo_env, control):
    cargo_env[f"QUANTA_INDEX_RESOURCE_{control}_SECONDS"] = ""
    result = run(cargo_env, "build")
    assert result.returncode == 2, result.stderr
    assert not Path(cargo_env["FAKE_CARGO_RECORDS"]).exists()
