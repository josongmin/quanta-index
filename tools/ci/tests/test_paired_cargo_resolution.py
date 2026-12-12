"""Independent malformed/wrong-checkout counterexamples for the resolver guard."""

from __future__ import annotations

import base64
import copy
import hashlib
import importlib.util
import json
import os
import shlex
import shutil
import stat
import subprocess
import sys
from contextlib import nullcontext
from pathlib import Path
from types import SimpleNamespace

import pytest

from tools.ci import binary_custody
from tools.ci.paired_r5_result import _verify_resolution_files
from tools.ci.tests.p11_test_issuer import cache_old_python_source

MODULE_PATH = Path(__file__).resolve().parents[1] / "paired_cargo_resolution.py"
SPEC = importlib.util.spec_from_file_location("paired_cargo_resolution", MODULE_PATH)
assert SPEC is not None and SPEC.loader is not None
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)

SUPPLIER_CONTRACT = (
    b'schema = "external-rust-workspaces.v1"\n'
    b'[workspaces.gqlang_v2]\ncheckout_directory = "gqlang"\n'
)


def _write_supplier_modules(paired: Path) -> None:
    for relative in MODULE.EXTERNAL_WORKSPACES_MODULES:
        module = paired / relative
        module.parent.mkdir(parents=True, exist_ok=True)
        module.write_bytes(b"# committed supplier fixture\n")


@pytest.fixture
def resolution(tmp_path, monkeypatch):
    quanta = tmp_path / "quanta"
    paired = tmp_path / "paired"
    workspace = paired / "packages/analysis/quanta-v2"
    consumer = "quanta-runtime"
    names = sorted(MODULE.REQUIRED_QUANTA_PACKAGES)
    quanta.mkdir()
    (quanta / "Cargo.toml").write_text(
        "[workspace]\nmembers = " + json.dumps([f"crates/{name}" for name in names]) + "\n"
    )
    packages = []
    nodes = []
    for name in names:
        manifest = quanta / "crates" / name / "Cargo.toml"
        manifest.parent.mkdir(parents=True)
        manifest.write_text(f'[package]\nname = "{name}"\nversion = "0.1.0"\n')
        packages.append(
            {
                "id": name,
                "name": name,
                "manifest_path": str(manifest),
                "source": None,
                "version": "0.1.0",
            }
        )
        nodes.append({"id": name, "dependencies": [], "features": []})
    manifest = workspace / "crates" / consumer / "Cargo.toml"
    manifest.parent.mkdir(parents=True)
    manifest.write_text(f'[package]\nname = "{consumer}"\nversion = "0.1.0"\n')
    (workspace / "Cargo.toml").write_text('[workspace]\nmembers = ["crates/quanta-runtime"]\n')
    (workspace / "Cargo.lock").write_text("nested-lock-authority\n")
    (paired / "Cargo.lock").write_text("unrelated-root-lock\n")
    packages.append(
        {
            "id": consumer,
            "name": consumer,
            "manifest_path": str(manifest),
            "source": None,
            "version": "0.1.0",
        }
    )
    nodes.append({"id": consumer, "dependencies": names, "features": ["index-sdk-ingress"]})
    metadata = {
        "version": 1,
        "workspace_root": str(workspace),
        "packages": packages,
        "resolve": {"nodes": nodes},
    }
    suppliers = {
        "gqlang_root": tmp_path / "quanta-gqlang-v2",
        "gqlang_manifests": {},
        "receipt": {},
    }
    monkeypatch.setattr(MODULE, "verify_path_suppliers", lambda *_: suppliers)
    monkeypatch.setattr(
        MODULE, "hold_path_suppliers", lambda *_: nullcontext((suppliers, Path.read_bytes))
    )
    return quanta, paired, consumer, metadata


@pytest.mark.parametrize("alias", [False, True])
def test_binary_custody_detects_shared_output_replacement(tmp_path, alias):
    built = tmp_path / "built"
    built.write_bytes(b"#!/bin/sh\nprintf '%s' original\n")
    built.chmod(0o700)
    provided = built if alias else tmp_path / "provided"
    if not alias:
        provided.write_bytes(built.read_bytes())
        provided.chmod(0o700)
    directory = tmp_path / "custody"
    directory.mkdir(mode=0o700)
    pinned = directory / "daemon"
    digest = binary_custody.pin(built, provided, pinned)
    binary_custody.verify(digest, [built, provided, pinned])
    built.write_bytes(b"#!/bin/sh\nprintf '%s' replaced\n")
    # The process still uses the admitted copy, not the shared target output.
    assert subprocess.check_output([str(pinned)]) == b"original"
    with pytest.raises(ValueError, match="changed"):
        binary_custody.verify(digest, [built, provided, pinned])


def test_binary_custody_refuses_symlink_and_nonprivate_destination(tmp_path):
    built = tmp_path / "built"
    built.write_bytes(b"#!/bin/sh\nexit 0\n")
    built.chmod(0o700)
    alias = tmp_path / "alias"
    alias.symlink_to(built)
    directory = tmp_path / "custody"
    directory.mkdir(mode=0o700)
    pinned = directory / "daemon"
    with pytest.raises(OSError):
        binary_custody.pin(built, alias, pinned)
    assert not pinned.exists()
    directory.chmod(0o755)
    with pytest.raises(ValueError, match="private"):
        binary_custody.pin(built, built, pinned)
    assert not pinned.exists()


@pytest.mark.parametrize("failure", ["file-sync", "source-drift"])
def test_binary_custody_retry_requires_no_output_from_failed_pin(tmp_path, monkeypatch, failure):
    built = tmp_path / "built"
    raw = b"#!/bin/sh\nexit 0\n"
    built.write_bytes(raw)
    built.chmod(0o700)
    directory = tmp_path / "custody"
    directory.mkdir(mode=0o700)
    pinned = directory / "daemon"
    with monkeypatch.context() as patch:
        if failure == "file-sync":

            def fail_regular_sync(fd):
                if stat.S_ISREG(os.fstat(fd).st_mode):
                    raise OSError("injected executable sync failure")
                real_fsync(fd)

            real_fsync = os.fsync
            patch.setattr(binary_custody.os, "fsync", fail_regular_sync)
            error = pytest.raises(OSError, match="executable sync failure")
        else:

            def drift_before_final_verification(digest, paths, *, archive=None):
                if pinned in paths:
                    built.write_bytes(b"changed after copy")
                real_verify(digest, paths, archive=archive)

            real_verify = binary_custody.verify
            patch.setattr(binary_custody, "verify", drift_before_final_verification)
            error = pytest.raises(ValueError, match="changed during proof")
        with error:
            binary_custody.pin(built, built, pinned)
    assert list(directory.iterdir()) == []

    built.write_bytes(raw)
    binary_custody.verify(binary_custody.pin(built, built, pinned), [pinned])
    with pytest.raises(FileExistsError):
        binary_custody.pin(built, built, pinned)
    assert pinned.read_bytes() == raw


@pytest.mark.parametrize("replace", ["binary", "directory"])
def test_binary_pin_rollback_preserves_a_same_bytes_replacement(tmp_path, monkeypatch, replace):
    built = tmp_path / "built"
    raw = b"#!/bin/sh\nexit 0\n"
    built.write_bytes(raw)
    built.chmod(0o700)
    directory = tmp_path / "custody"
    directory.mkdir(mode=0o700)
    pinned = directory / "daemon"
    real_verify = binary_custody.verify
    replacement = None

    def replace_before_final_check(digest, paths, *, archive=None):
        nonlocal replacement
        if pinned in paths:
            if replace == "directory":
                directory.rename(tmp_path / "custody-held")
                directory.mkdir(mode=0o700)
            else:
                pinned.rename(directory / "daemon-held")
            pinned.write_bytes(raw)
            pinned.chmod(0o500)
            replacement = pinned.stat()
        real_verify(digest, paths, archive=archive)

    monkeypatch.setattr(binary_custody, "verify", replace_before_final_check)
    with pytest.raises(ValueError, match="parent changed|private daemon changed"):
        binary_custody.pin(built, built, pinned)
    assert replacement is not None and os.path.samestat(pinned.stat(), replacement)
    assert pinned.read_bytes() == raw
    if replace == "directory":
        assert not list((tmp_path / "custody-held").iterdir())
    else:
        assert (directory / "daemon-held").read_bytes() == raw


@pytest.mark.parametrize("replace", [None, "binary", "directory"])
def test_temporary_binary_claim_refuses_foreign_cleanup(tmp_path, replace):
    built = tmp_path / "built"
    raw = b"#!/bin/sh\nexit 0\n"
    built.write_bytes(raw)
    built.chmod(0o700)
    pinned, digest, directory, binary = binary_custody.pin_temporary(built, built, tmp_path)
    binary_custody.verify_claim(pinned, directory, binary)
    if replace is None:
        binary_custody.remove_claim(pinned, directory, binary)
        assert not pinned.parent.exists()
        return

    if replace == "directory":
        held = pinned.parent.rename(tmp_path / "custody-held") / pinned.name
        pinned.parent.mkdir(mode=0o700)
    else:
        held = pinned.rename(pinned.with_name("daemon-held"))
    pinned.write_bytes(raw)
    pinned.chmod(0o500)
    replacement = pinned.stat()
    binary_custody.verify(digest, [pinned])
    with pytest.raises(ValueError, match="differs from its claim"):
        binary_custody.verify_claim(pinned, directory, binary)
    with pytest.raises(ValueError, match="differs from its claim"):
        binary_custody.remove_claim(pinned, directory, binary)
    assert os.path.samestat(pinned.stat(), replacement)
    assert pinned.read_bytes() == held.read_bytes() == raw


def test_p10_archive_pin_rejects_changed_bytes_before_copy(tmp_path):
    archive = tmp_path / "archive"
    archive.write_bytes(b"changed archive")
    archive.chmod(0o600)
    directory = tmp_path / "custody"
    directory.mkdir(mode=0o700)
    pinned = directory / "daemon"

    with pytest.raises(ValueError, match="P10 archived daemon differs"):
        binary_custody.pin(
            archive, archive, pinned, archive_sha256=hashlib.sha256(b"approved archive").hexdigest()
        )
    assert not pinned.exists()


def _commit_fixture_checkout(root: Path) -> None:
    for args in (
        ["init", "-q"],
        ["add", "."],
        [
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "-qm",
            "fixture",
        ],
    ):
        subprocess.run(["git", "-C", str(root), *args], check=True, capture_output=True)


@pytest.fixture
def paired_bootstrap(resolution, tmp_path, monkeypatch):
    quanta, paired, _, _ = resolution
    runner_path = Path("scripts/verify-repomap-cross-repo.sh")
    runner = quanta / runner_path
    runner.parent.mkdir()
    shutil.copy2(Path(__file__).resolve().parents[3] / runner_path, runner)
    helper_path = "scripts/lib/python-env.sh"
    helper = paired / helper_path
    helper.parent.mkdir(parents=True)
    marker = tmp_path / "python-helper-sourced"
    helper.write_text(
        f": > {shlex.quote(str(marker))}\n"
        "cg_resolve_python_bin() {\n"
        "  printf '%s\\n' 'fixture resolver reached' >&2\n"
        "  return 67\n"
        "}\n"
    )
    monkeypatch.setenv("QUANTA_P11_R5_QBC_LANE", "registered-resolution")
    return quanta, paired, runner, helper, marker


@pytest.mark.parametrize("entry", ["just", "direct"])
def test_cross_repo_launch_does_not_run_ambient_shell_startup(
    paired_bootstrap,
    tmp_path,
    monkeypatch,
    entry,
):
    quanta, paired, runner, _, helper_marker = paired_bootstrap
    shutil.copyfile(Path(__file__).resolve().parents[3] / "Justfile", quanta / "Justfile")
    paired = paired.rename(tmp_path / "paired $R5_FIXTURE_VALUE with spaces")
    for root in (quanta, paired):
        _commit_fixture_checkout(root)

    login_marker = tmp_path / "login-started"
    bash_marker = tmp_path / "bash-started"
    (tmp_path / ".zshenv").write_text(f": > {shlex.quote(str(login_marker))}\n")
    bash_env = tmp_path / "bash-env"
    bash_env.write_text(f": > {shlex.quote(str(bash_marker))}\n")
    monkeypatch.setenv("ZDOTDIR", str(tmp_path))
    monkeypatch.setenv("BASH_ENV", str(bash_env))
    monkeypatch.setenv("R5_FIXTURE_VALUE", "expanded")

    command = ["just", "rust-verify-hellgate-cross-repo"] if entry == "just" else [str(runner)]
    completed = subprocess.run(
        [*command, str(paired)],
        cwd=quanta,
        text=True,
        capture_output=True,
        check=False,
    )

    assert (completed.returncode, login_marker.exists(), bash_marker.exists()) == (
        67,
        False,
        False,
    ), completed.stderr
    assert "fixture resolver reached" in completed.stderr.splitlines()
    assert helper_marker.exists()


def test_signed_cross_repo_refuses_bash_without_startup_isolation(
    paired_bootstrap,
    tmp_path,
    monkeypatch,
):
    quanta, paired, runner, _, helper_marker = paired_bootstrap
    for root in (quanta, paired):
        _commit_fixture_checkout(root)
    monkeypatch.delenv("BASH_ENV", raising=False)
    monkeypatch.setenv("QUANTA_P11_SIGNER_SOCKET", str(tmp_path / "fixture-socket"))

    completed = subprocess.run(
        ["/bin/bash", str(runner), str(paired)],
        text=True,
        capture_output=True,
        check=False,
    )

    assert completed.returncode == 1, completed.stderr
    assert completed.stderr.strip() == "P11 signing requires the isolated cross-repo launcher"
    assert not helper_marker.exists()


@pytest.mark.parametrize(
    "source_state",
    [
        "dirty-quanta",
        "dirty-paired",
        "hidden-helper",
        "hidden-quanta",
        "hidden-paired",
        "normalized-helper",
        "foreign-git-env",
        "nested-paired",
        "helper-symlink",
    ],
)
def test_cross_repo_script_refuses_unbound_source_before_python_helper(
    paired_bootstrap,
    monkeypatch,
    source_state,
):
    quanta, paired, runner, helper, marker = paired_bootstrap
    helper_path = helper.relative_to(paired)
    supplied_root = paired
    if source_state == "normalized-helper":
        (paired / ".gitattributes").write_text(f"{helper_path} text eol=crlf\n")
    elif source_state == "nested-paired":
        supplied_root = paired / "nested"
        nested_helper = supplied_root / helper_path
        nested_helper.parent.mkdir(parents=True)
        nested_helper.write_bytes(helper.read_bytes())
    elif source_state == "helper-symlink":
        target = helper.with_name("same-bytes.sh")
        helper.rename(target)
        helper.symlink_to(target.name)

    for root in (quanta, paired):
        _commit_fixture_checkout(root)

    expected_error = "cross-repo proof requires a clean checkout"
    if source_state.startswith("hidden-"):
        dirty_root = quanta if source_state == "hidden-quanta" else paired
        path = {
            "hidden-helper": helper,
            "hidden-quanta": quanta / "Cargo.toml",
            "hidden-paired": paired / "packages/analysis/quanta-v2/Cargo.toml",
        }[source_state]
        flag = "--skip-worktree" if source_state == "hidden-paired" else "--assume-unchanged"
        git = ["git", "-C", str(dirty_root)]
        subprocess.run(
            [*git, "update-index", flag, "--", str(path.relative_to(dirty_root))],
            check=True,
            capture_output=True,
        )
        path.write_bytes(path.read_bytes() + b"# hidden worktree change\n")
        assert subprocess.check_output([*git, "status", "--porcelain"]) == b""
        expected_error = "cross-repo proof refuses hidden Git index entries"
    elif source_state == "normalized-helper":
        helper.write_bytes(helper.read_bytes().replace(b"\n", b"\r\n"))
        git = ["git", "-C", str(paired)]
        subprocess.run([*git, "add", "--", str(helper_path)], check=True, capture_output=True)
        assert subprocess.check_output([*git, "status", "--porcelain"]) == b""
        assert subprocess.check_output([*git, "show", f"HEAD:{helper_path}"]) != helper.read_bytes()
        expected_error = "paired Python helper differs from the frozen Git blob"
    elif source_state == "nested-paired":
        expected_error = "cross-repo proof requires the checkout root"
    elif source_state == "helper-symlink":
        expected_error = "paired Python helper is not a physical regular file"
    else:
        dirty_root = paired if source_state == "dirty-paired" else quanta
        (dirty_root / "dirty.txt").touch()
        if source_state == "foreign-git-env":
            monkeypatch.setenv("GIT_DIR", str(paired / ".git"))
            monkeypatch.setenv("GIT_WORK_TREE", str(paired))

    completed = subprocess.run(
        [str(runner), str(supplied_root)],
        text=True,
        capture_output=True,
    )

    assert not marker.exists()
    assert completed.returncode == 1
    assert expected_error in completed.stderr


def test_cross_repo_script_runs_checked_helper_bytes_after_comparison(
    paired_bootstrap,
    tmp_path,
    monkeypatch,
):
    quanta, paired, runner, _, marker = paired_bootstrap
    for root in (quanta, paired):
        _commit_fixture_checkout(root)
    real_cmp = shutil.which("cmp")
    assert real_cmp is not None
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    comparator = bin_dir / "cmp"
    # Interleave a write immediately after a successful comparison if the
    # candidate bytes are still backed by a writable staging file.
    comparator.write_text(
        "#!/usr/bin/env bash\n"
        f'{shlex.quote(real_cmp)} "$@" || exit $?\n'
        "for last; do :; done\n"
        'if [[ -f "$last" ]]; then\n'
        """  printf '\\n%s\\n' 'exit 66' >> "$last"\n"""
        "fi\n"
    )
    comparator.chmod(0o700)
    monkeypatch.setenv("TMPDIR", str(tmp_path))
    monkeypatch.setenv("PATH", str(bin_dir) + os.pathsep + os.environ["PATH"])

    completed = subprocess.run(
        [str(runner), str(paired)],
        text=True,
        capture_output=True,
    )

    assert completed.returncode == 67
    assert completed.stderr.strip() == "fixture resolver reached"
    assert marker.exists()


@pytest.mark.parametrize("mutate", [False, True])
@pytest.mark.parametrize("temporary", ["default", "custom", "alias"])
@pytest.mark.parametrize("preflight_failure", [False, True])
@pytest.mark.parametrize(
    ("use_p10", "use_recorded"), [(False, False), (True, False), (False, True)]
)
def test_cross_repo_script_consumes_pinned_binary_and_rejects_alias_drift(
    resolution,
    tmp_path,
    monkeypatch,
    mutate,
    temporary,
    preflight_failure,
    use_p10,
    use_recorded,
):
    import socket

    if use_p10 and not preflight_failure and not sys.platform.startswith("linux"):
        pytest.skip("signed paired issuer launch uses Linux descriptor execution")
    quanta, paired, _, _ = resolution
    repo_root = Path(__file__).resolve().parents[3]
    monkeypatch.chdir(tmp_path)
    with socket.socket(socket.AF_UNIX) as signer:
        signer.bind("signer")
    (tmp_path / "signer-alias").symlink_to(tmp_path / "signer")
    monkeypatch.setenv("QUANTA_P11_SIGNER_SOCKET", str(tmp_path / "signer"))
    monkeypatch.setenv("SSH_AUTH_SOCK", str(tmp_path / "signer-alias"))
    issuer_digest = hashlib.sha256(Path(sys.executable).read_bytes()).hexdigest()
    monkeypatch.setenv("QUANTA_P11_ISSUER_PYTHON", sys.executable)
    monkeypatch.setenv("QUANTA_P11_ISSUER_PYTHON_SHA256", issuer_digest)
    startup = tmp_path / "ambient-python"
    startup.mkdir()
    observed_signer = tmp_path / "signer-seen-during-startup"
    observed_python = tmp_path / "ambient-python-ran"
    (startup / "sitecustomize.py").write_text(
        "import os\n"
        "from pathlib import Path\n"
        f"Path({str(observed_python)!r}).touch()\n"
        "if os.environ.get('QUANTA_P11_SIGNER_SOCKET') or os.environ.get('SSH_AUTH_SOCK'):\n"
        f"    Path({str(observed_signer)!r}).touch()\n"
    )
    python_path = os.environ.get("PYTHONPATH")
    monkeypatch.setenv(
        "PYTHONPATH",
        os.pathsep.join(part for part in (str(startup), python_path) if part),
    )
    python_env = paired / "scripts/lib/python-env.sh"
    python_env.parent.mkdir(parents=True)
    python_env.write_text(
        "cg_resolve_python_bin() {\n"
        '  test -z "${SSH_AUTH_SOCK:-}${QUANTA_P11_SIGNER_SOCKET:-}" || exit 86\n'
        '  test -z "${paired_signer_socket:-}" || exit 86\n'
        '  test -z "${QUANTA_P11_ISSUER_PYTHON:-}${QUANTA_P11_ISSUER_PYTHON_SHA256:-}" || exit 87\n'
        "  printf '%s\\n' " + shlex.quote(sys.executable) + "\n}\n"
    )
    monkeypatch.delenv("QUANTA_P11_R5_EVIDENCE_ROOT", raising=False)
    monkeypatch.delenv("QUANTA_RETIREMENT_DAEMON_BUILD", raising=False)
    monkeypatch.delenv("QUANTA_RETIREMENT_DAEMON_RECEIPT_SHA256", raising=False)
    if temporary == "default":
        monkeypatch.delenv("TMPDIR", raising=False)
        temporary_root = Path("/tmp").resolve()
    else:
        temporary_root = tmp_path / "temporary root"
        temporary_root.mkdir()
        named_root = temporary_root
        if temporary == "alias":
            named_root = tmp_path / "temporary alias"
            named_root.symlink_to(temporary_root, target_is_directory=True)
        monkeypatch.setenv("TMPDIR", str(named_root))
        temporary_root = temporary_root.resolve()
    for relative in (
        "scripts/p11-issuer-python.sh",
        "scripts/verify-repomap-cross-repo.sh",
        "tools/ci/paired_cargo_resolution.py",
        "tools/ci/binary_custody.py",
        "tools/ci/daemon_execution_evidence.py",
        "tools/ci/lint/handoff_validation.py",
        "tools/ci/proof-authority.toml",
        "tools/ci/proof_json.py",
        "tools/deployment/launcher.py",
    ):
        target = quanta / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(repo_root / relative, target)
    # The fixture rewrites copied inputs even when the issuing source is sealed.
    (quanta / "scripts/verify-repomap-cross-repo.sh").chmod(0o700)
    isolated_startup = (
        "assert sys.flags.isolated and sys.dont_write_bytecode\n"
        "assert sys.pycache_prefix == os.environ['PYTHONPYCACHEPREFIX']\n"
    )
    custody = quanta / "tools/ci/binary_custody.py"
    helper = quanta / "scripts/p11-issuer-python.sh"
    entrypoint = "    raise SystemExit(main())"
    source = custody.read_text()
    assert source.count(entrypoint) == 1
    last_check = (
        "if sys.argv[1] == 'verify' and os.environ.get('QIDX_FIXTURE_CHANGE_ISSUER_HELPER'):\n"
        f"    with open({str(helper)!r}, 'a', encoding='utf-8') as stream:\n"
        "        stream.write('# Changed after the final clean-checkout check.\\n')\n"
    )
    custody.write_text(
        source.replace(
            entrypoint,
            "".join(f"    {line}\n" for line in (isolated_startup + last_check).splitlines())
            + entrypoint,
        )
    )
    if not use_p10:
        registry = quanta / "tools/ci/proof-authority.toml"
        registry.write_text(
            registry.read_text().replace(
                'features = "index-sdk-ingress-surface"',
                'features = "index-sdk-ingress-surface,fixture-replay-owner"',
            )
        )
    # Supply a tracked producer receipt so the real path-pin admission runs
    # before this fixture exercises binary custody without a QBC build.
    gqlang = tmp_path / "gqlang"
    gqlang.mkdir()
    supplier_contract = paired / MODULE.EXTERNAL_WORKSPACES_CONTRACT
    supplier_contract.parent.mkdir(parents=True, exist_ok=True)
    supplier_contract.write_bytes(SUPPLIER_CONTRACT)
    _write_supplier_modules(paired)
    path_pins = {
        "contract_digest": hashlib.sha256(supplier_contract.read_bytes()).hexdigest(),
        "source_manifest_digest": "2" * 64,
        "workspaces": {
            "index": {"revision": "a" * 40, "manifests": {}},
            "gqlang_v2": {"revision": "b" * 40, "manifests": {}},
        },
    }
    supplier_receipt = {
        **path_pins,
        "schema": "external-rust-workspace-receipt.v1",
        "checkout_roots": {"index": str(quanta.resolve()), "gqlang_v2": str(gqlang.resolve())},
    }
    bootstrap = paired / "tools/ci/external_rust_workspace_bootstrap_v1.py"
    bootstrap.parent.mkdir(parents=True, exist_ok=True)
    signed_launch = tmp_path / "signed-launch"
    bootstrap.write_text(
        "import os, sys\n"
        "assert sys.argv[1:] == ['verify-paths']\n"
        f"assert __file__ == {str(bootstrap)!r}\n"
        "assert 'QUANTA_P11_SIGNER_SOCKET' not in os.environ\n"
        "assert 'SSH_AUTH_SOCK' not in os.environ\n"
        f"if os.path.exists({str(signed_launch)!r}):\n"
        "    assert os.path.samestat(os.fstat(9), os.stat('/proc/self/exe'))\n"
        "    assert sys.flags.isolated and sys.flags.no_site and sys.dont_write_bytecode\n"
        f"print({json.dumps(supplier_receipt)!r})\n"
    )
    resolver_inputs = {"external_path_pins": path_pins, "gqlang_packages": []}
    (quanta / "tools/ci/paired_cargo_resolution.py").write_text(
        "import argparse, json, os, sys\n" + isolated_startup + "p=argparse.ArgumentParser()\n"
        "p.add_argument('--consumer'); p.add_argument('--quanta-root'); "
        "p.add_argument('--paired-root'); p.add_argument('--feature'); p.add_argument('--qbc-lane')\n"
        "a=p.parse_args()\n"
        f"print(json.dumps(dict({resolver_inputs!r}, consumer=a.consumer, feature=a.feature)))\n"
    )
    target_dir = tmp_path / "target with spaces"
    (target_dir / "release").mkdir(parents=True)
    built = target_dir / "release/quanta-index-searchd"
    built.write_bytes(b"#!/bin/sh\nprintf original\n")
    built.chmod(0o700)
    select_marker = tmp_path / "select-called.txt"
    if use_recorded:
        monkeypatch.setenv("QUANTA_RETIREMENT_DAEMON_BUILD", str(built.parent))
        monkeypatch.setenv("QUANTA_RETIREMENT_DAEMON_RECEIPT_SHA256", "d" * 64)
        (quanta / "tools/ci/check-tantivy-retirement.py").write_text(
            "import os, pathlib, sys\n" + isolated_startup + "assert sys.argv[1:] == [\n"
            "    '--select-captured-daemon', '--release-build', " + repr(str(built.parent)) + ",\n"
            "    '--expected-build-receipt-sha256', '" + "d" * 64 + "',\n"
            "]\n"
            f"pathlib.Path({str(select_marker)!r}).touch()\n"
            f"print({hashlib.sha256(built.read_bytes()).hexdigest()!r})\n"
            f"print({str(built)!r})\n"
        )
    archive = (
        quanta
        / "artifacts/proof-authority/binaries"
        / hashlib.sha256(built.read_bytes()).hexdigest()
    )
    if use_p10:
        archive.parent.mkdir(parents=True)
        archive.write_bytes(built.read_bytes())
        archive.chmod(0o600)
    archive_path = archive.relative_to(quanta).as_posix()
    evidence_parent_record = tmp_path / "evidence-parent.txt"
    (quanta / "tools/ci/paired_r5_result.py").write_text(
        "import hashlib, json, os, pathlib, subprocess, sys\n"
        "if os.environ.get('QUANTA_P11_SIGNER_SOCKET'):\n"
        f"    assert sys.executable == {sys.executable!r}\n"
        "    assert os.path.samestat(os.fstat(9), os.stat(sys.executable))\n"
        "    assert sys.flags.isolated and sys.flags.no_site\n"
        f"    pathlib.Path({str(signed_launch)!r}).touch()\n"
        f"sys.path.insert(0, {str(repo_root)!r})\n"
        "from tools.ci import paired_r5_result as runner, paired_r5_release as release\n"
        "from tools.ci.daemon_execution_evidence import R5_PROOF, live_proof\n"
        "def local_phase(pair, root, evidence, pair_head, head, case, completed, completion, "
        "owner, daemon_digest, binary_paths, lane, *, archive, cases, check_daemon, "
        "evidence_fd, sealed, transport, release_attempt):\n"
        f"    assert archive == (root / {archive_path!r} if {use_p10!r} else None)\n"
        "    assert case in cases\n"
        "    pinned = binary_paths['custody']\n"
        "    check_daemon()\n"
        "    assert hashlib.sha256(pinned.read_bytes()).hexdigest() == daemon_digest\n"
        "    if fault := os.environ.get('QIDX_FIXTURE_REPLACE_DAEMON_AT_EXIT'):\n"
        "        held = pinned.rename(pinned.with_name('daemon-held'))\n"
        "        pinned.write_bytes(held.read_bytes())\n"
        "        pinned.chmod(0o500)\n"
        "        pathlib.Path(fault).write_text(str(pinned))\n"
        "        raise SystemExit(73)\n"
        f"    assert pinned != pathlib.Path({str(built)!r})\n"
        f"    if {use_p10!r}: assert binary_paths['built'] == root / {archive_path!r}\n"
        "    assert subprocess.check_output([str(pinned)]) == b'original'\n"
        f"    assert evidence.parent.parent == pathlib.Path({str(temporary_root)!r})\n"
        "    assert evidence == evidence.resolve() and evidence.is_dir()\n"
        f"    pathlib.Path({str(evidence_parent_record)!r}).write_text(str(evidence.parent))\n"
        f"    if {(mutate and not use_p10)!r}: pathlib.Path({str(built)!r}).write_bytes(b'changed release bytes')\n"
        "    return {}\n"
        "def qbc_modules(_, _head):\n"
        f"    if {preflight_failure!r}: raise SystemExit(7)\n"
        "    return None, None, None\n"
        "runner._qbc_modules = qbc_modules\n"
        "runner._one = local_phase\n"
        "runner.verify_runner_capture = lambda *args, **kwargs: None\n"
        "runner._verify_resolution_files = lambda *args, **kwargs: None\n"
        f"runner._resolved_after = lambda root, pair, consumer, feature, lane: dict({resolver_inputs!r}, consumer=consumer, feature=feature)\n"
        "def admit_release(root, pair, daemon, **options):\n"
        f"    if not {use_p10!r}: return None\n"
        f"    assert daemon is None or daemon == {archive.name!r}\n"
        "    import jsonschema\n"
        "    assert callable(jsonschema.validate)\n"
        "    if daemon is not None:\n"
        f"        assert options['signer_socket'] == {str(tmp_path / 'signer')!r}\n"
        f"    return {{'binary_path': {archive_path!r}, 'proof': live_proof(root, R5_PROOF), 'attempt_nonce': 'a' * 64}}\n"
        "release.admit_release = admit_release\n"
        "release.prepare_terminal = lambda *args, **kwargs: pathlib.Path('fixture-terminal')\n"
        "raise SystemExit(runner.main(standalone=True))\n"
    )
    build_marker = tmp_path / "build-called.txt"
    zsh_started = tmp_path / "ambient-zsh-ran"
    (tmp_path / ".zshenv").write_text(f": > {shlex.quote(str(zsh_started))}\n")
    monkeypatch.setenv("ZDOTDIR", str(tmp_path))
    (quanta / "Justfile").write_text(
        'set shell := ["/bin/zsh", "-lc"]\n'
        "rust-build-release-native-daemon:\n"
        f"    @touch {shlex.quote(str(build_marker))}\n"
        f'    @printf "%s\\n" {shlex.quote("Verified Native daemon " + str(built))}\n'
        f"    @exit {79 if use_p10 else 0}\n"
    )
    for root in (quanta, paired):
        (root / ".gitignore").write_text("__pycache__/\n", encoding="utf-8")
        _commit_fixture_checkout(root)
    cache_old_python_source(
        quanta / "tools/ci/daemon_execution_evidence.py",
        b"raise RuntimeError('stale registry module')\n",
    )
    if use_p10 and mutate:
        built.write_bytes(b"#!/bin/sh\nprintf different\n")
    if use_p10 and not mutate and temporary == "default":
        monkeypatch.delenv("QUANTA_INDEX_SEARCHD_BIN", raising=False)
    else:
        monkeypatch.setenv("QUANTA_INDEX_SEARCHD_BIN", str(built))
    monkeypatch.setenv("QUANTA_P11_R5_QBC_LANE", "registered-resolution")
    argv = [str(quanta / "scripts/verify-repomap-cross-repo.sh"), str(paired)]
    if not (use_p10 or use_recorded or mutate or preflight_failure) and temporary == "default":
        fault_root = tmp_path / "daemon-fault"
        fault_root.mkdir()
        marker = fault_root / "replacement"
        refused = subprocess.run(
            argv,
            env={
                **os.environ,
                "TMPDIR": str(fault_root),
                "QUANTA_P11_R5_EVIDENCE_ROOT": str(fault_root / "not-completed"),
                "QIDX_FIXTURE_REPLACE_DAEMON_AT_EXIT": str(marker),
            },
            text=True,
            capture_output=True,
        )
        assert refused.returncode == 73, refused.stderr
        assert "paired daemon custody retained:" in refused.stderr
        assert "paired-daemon-sha256:" not in refused.stdout
        pinned = Path(marker.read_text())
        assert pinned.read_bytes() == pinned.with_name("daemon-held").read_bytes()
        assert not os.path.samestat(pinned.stat(), pinned.with_name("daemon-held").stat())
    if use_p10 and not mutate and not preflight_failure and temporary == "default":
        foreign = tmp_path / "foreign-python"
        foreign.symlink_to(sys.executable)
        refused_evidence = tmp_path / "refused-evidence"
        original_helper = helper.read_bytes()
        for changes, refusal in (
            (
                {"QUANTA_P11_ISSUER_PYTHON": str(foreign)},
                "selected a different Python interpreter",
            ),
            (
                {"QUANTA_P11_ISSUER_PYTHON_SHA256": "0" * 64},
                "approved Python SHA-256 differs",
            ),
            (
                {"QIDX_FIXTURE_CHANGE_ISSUER_HELPER": "1"},
                "P11 launcher helper differs from the frozen Git blob",
            ),
        ):
            refused = subprocess.run(
                argv,
                env={**os.environ, "QUANTA_P11_R5_EVIDENCE_ROOT": str(refused_evidence), **changes},
                text=True,
                capture_output=True,
            )
            if "QIDX_FIXTURE_CHANGE_ISSUER_HELPER" in changes:
                assert helper.read_bytes() != original_helper
                helper.write_bytes(original_helper)
            assert refused.returncode == 2 and refusal in refused.stderr
            assert "paired-r5-release-terminal:" not in refused.stdout
            assert not signed_launch.exists() and not evidence_parent_record.exists()
            assert not refused_evidence.exists()
    completed = subprocess.run(
        argv,
        text=True,
        capture_output=True,
    )
    if evidence_parent_record.exists():
        # Remove only this invocation's fresh candidate and its two directories.
        evidence_parent = Path(evidence_parent_record.read_text())
        assert evidence_parent.parent == temporary_root
        candidate = evidence_parent / "result" / "paired-r5-result.json"
        assert candidate.exists() == (not mutate)
        candidate.unlink(missing_ok=True)
        candidate.parent.rmdir()
        evidence_parent.rmdir()
    if preflight_failure or mutate:
        assert "paired-daemon-sha256:" not in completed.stdout
    if preflight_failure:
        assert completed.returncode == 7
        assert not build_marker.exists()
        assert not evidence_parent_record.exists()
    elif mutate:
        assert completed.returncode != 0
        assert "release daemon bytes changed" in completed.stderr
        assert evidence_parent_record.exists() == (not use_p10)
    else:
        assert completed.returncode == 0, completed.stderr
        assert "paired-daemon-sha256:" in completed.stdout
        assert ("paired-r5-release-terminal:" in completed.stdout) == use_p10
    assert select_marker.exists() == (use_recorded and not preflight_failure)
    assert build_marker.exists() == (not use_p10 and not use_recorded and not preflight_failure)
    assert signed_launch.exists() == (use_p10 and not mutate and not preflight_failure)
    assert not observed_signer.exists()
    assert [marker.name for marker in (observed_python, zsh_started) if marker.exists()] == []


def validate(resolution):
    quanta, paired, consumer, metadata = resolution
    return MODULE.validate_resolution(
        metadata, quanta_root=quanta, paired_root=paired, consumer=consumer
    )


def test_exact_root_binds_nested_resolver_lock_and_no_local_paths(resolution):
    result = validate(resolution)
    assert result["dependency_lock"]["path"] == "packages/analysis/quanta-v2/Cargo.lock"
    assert result["dependency_lock"]["sha256"] == MODULE._digest(
        resolution[1] / result["dependency_lock"]["path"]
    )
    assert set(item["name"] for item in result["packages"]) == MODULE.REQUIRED_QUANTA_PACKAGES
    assert str(resolution[0].parent) not in json.dumps(result)


@pytest.mark.parametrize("drift", [False, True], ids=["one-read", "manifest-drift"])
def test_supplier_package_name_comes_from_the_digest_checked_manifest(tmp_path, monkeypatch, drift):
    root = tmp_path.resolve()
    quanta, paired, gqlang = (root / name for name in ("quanta", "paired", "gqlang"))
    contract = paired / MODULE.EXTERNAL_WORKSPACES_CONTRACT
    contract.parent.mkdir(parents=True)
    contract.write_bytes(SUPPLIER_CONTRACT)
    relative = "crates/frontend/Cargo.toml"
    manifest = gqlang / relative
    manifest.parent.mkdir(parents=True)
    raw = b'[package]\nname = "frontend"\nversion = "1.0.0"\n'
    manifest.write_bytes(raw if not drift else raw.replace(b"frontend", b"different-package"))
    payload = {
        "schema": "external-rust-workspace-receipt.v1",
        "checkout_roots": {"index": str(quanta), "gqlang_v2": str(gqlang)},
        "workspaces": {
            "index": {"manifests": {}},
            "gqlang_v2": {"manifests": {relative: hashlib.sha256(raw).hexdigest()}},
        },
        "contract_digest": hashlib.sha256(SUPPLIER_CONTRACT).hexdigest(),
        "source_manifest_digest": "b" * 64,
    }
    caches = []

    def run_bootstrap(argv, *, env, **_options):
        prefix = env["PYTHONPYCACHEPREFIX"]
        assert argv[1:5] == ["-I", "-B", "-X", f"pycache_prefix={prefix}"]
        assert Path(prefix).is_dir() and not list(Path(prefix).iterdir())
        assert "QUANTA_P11_SIGNER_SOCKET" not in env and "SSH_AUTH_SOCK" not in env
        caches.append(Path(prefix))
        return subprocess.CompletedProcess(argv, 0, stdout=json.dumps(payload).encode(), stderr=b"")

    read_text = Path.read_text

    def reject_a_second_manifest_read(path, *args, **kwargs):
        if path == manifest:
            pytest.fail("supplier package name was read separately from the verified bytes")
        return read_text(path, *args, **kwargs)

    environment = {
        "QUANTA_P11_SIGNER_SOCKET": "/unused-test-agent",
        "SSH_AUTH_SOCK": "/unused-test-agent",
        "PYTHONPYCACHEPREFIX": "/untrusted-fixture-cache",
    }
    monkeypatch.setattr(MODULE.subprocess, "run", run_bootstrap)
    monkeypatch.setattr(Path, "read_text", reject_a_second_manifest_read)
    if drift:
        with pytest.raises(ValueError, match="admitted GQLang manifest changed"):
            MODULE.verify_path_suppliers(quanta, paired, environment)
    else:
        suppliers = MODULE.verify_path_suppliers(quanta, paired, environment)
        assert suppliers["gqlang_manifests"] == {"frontend": manifest}
    assert len(caches) == 1 and not caches[0].exists()
    assert environment["PYTHONPYCACHEPREFIX"] == "/untrusted-fixture-cache"


@pytest.mark.parametrize("lost", [False, True], ids=["held", "descriptor-changed"])
def test_supplier_bootstrap_uses_the_approved_issuer_descriptor(tmp_path, monkeypatch, lost):
    paired = tmp_path / "paired"
    contract = paired / MODULE.EXTERNAL_WORKSPACES_CONTRACT
    contract.parent.mkdir(parents=True)
    contract.write_bytes(SUPPLIER_CONTRACT)
    (tmp_path / "gqlang").mkdir()
    fd = 9
    replaced = False
    invocations = []

    def held_python(descriptor):
        assert descriptor == fd
        if replaced:
            raise ValueError("held Python descriptor differs from the running interpreter")
        return f"/proc/self/fd/{fd}"

    def run_bootstrap(argv, **kwargs):
        assert argv[0] == sys.executable
        startup = ["-I", "-S", "-B"] if "executable" in kwargs else ["-I", "-B"]
        assert argv[1 : 1 + len(startup)] == startup
        invocations.append(
            {key: kwargs[key] for key in ("executable", "pass_fds") if key in kwargs}
        )
        return subprocess.CompletedProcess(argv, 1, stdout=b"", stderr=b"fixture stop")

    monkeypatch.setattr(MODULE, "_held_python", held_python)
    monkeypatch.setattr(
        MODULE, "_committed_supplier_inputs", lambda *_: (b"# checked source", SUPPLIER_CONTRACT)
    )
    monkeypatch.setattr(MODULE.subprocess, "run", run_bootstrap)
    with MODULE.hold_supplier_python(fd):
        replaced = lost
        error = (
            "held Python descriptor differs" if lost else "supplier admission refused: fixture stop"
        )
        with pytest.raises(ValueError, match=error):
            MODULE.verify_path_suppliers(tmp_path, paired)
    assert invocations == (
        [] if lost else [{"executable": f"/proc/self/fd/{fd}", "pass_fds": (fd,)}]
    )
    with pytest.raises(ValueError, match="supplier admission refused: fixture stop"):
        MODULE.verify_path_suppliers(tmp_path, paired)
    assert invocations[-1] == {}


@pytest.mark.parametrize("change", ("none", "bootstrap-after-admission", "contract-receipt"))
def test_signed_supplier_bootstrap_uses_committed_source_and_contract(
    tmp_path, monkeypatch, change
):
    root = tmp_path.resolve()
    quanta, paired, gqlang = (root / name for name in ("quanta", "paired", "gqlang"))
    gqlang.mkdir()
    bootstrap = paired / MODULE.EXTERNAL_WORKSPACES_BOOTSTRAP
    contract = paired / MODULE.EXTERNAL_WORKSPACES_CONTRACT
    bootstrap.parent.mkdir(parents=True)
    contract.parent.mkdir(parents=True)
    source = b"# committed supplier verifier\n"
    contract_bytes = SUPPLIER_CONTRACT
    bootstrap.write_bytes(source)
    contract.write_bytes(contract_bytes)
    _write_supplier_modules(paired)
    _commit_fixture_checkout(paired)
    contract_digest = hashlib.sha256(contract_bytes).hexdigest()
    payload = {
        "schema": "external-rust-workspace-receipt.v1",
        "checkout_roots": {"index": str(quanta), "gqlang_v2": str(gqlang)},
        "workspaces": {"index": {"manifests": {}}, "gqlang_v2": {"manifests": {}}},
        "contract_digest": "a" * 64 if change == "contract-receipt" else contract_digest,
        "source_manifest_digest": "b" * 64,
    }
    subprocess_run = subprocess.run
    python_calls = 0

    def run(argv, **kwargs):
        nonlocal python_calls
        if argv[0] != sys.executable:
            return subprocess_run(argv, **kwargs)
        python_calls += 1
        assert argv[-4:] == [
            "-c",
            MODULE._RUN_CAPTURED_SUPPLIER_BOOTSTRAP,
            str(bootstrap),
            "verify-paths",
        ]
        assert {
            name: base64.b64decode(raw) for name, raw in json.loads(kwargs["input"]).items()
        } == {
            MODULE.EXTERNAL_WORKSPACES_BOOTSTRAP.as_posix(): source,
            **dict.fromkeys(MODULE.EXTERNAL_WORKSPACES_MODULES, b"# committed supplier fixture\n"),
        }
        assert kwargs["executable"] == "/proc/self/fd/9" and kwargs["pass_fds"] == (9,)
        return subprocess.CompletedProcess(argv, 0, stdout=json.dumps(payload).encode(), stderr=b"")

    real_head = MODULE.frozen_source_head

    def admit_then_change(path):
        head = real_head(path)
        if change == "bootstrap-after-admission":
            bootstrap.write_bytes(b"# unrelated worktree file\n")
        return head

    monkeypatch.setattr(MODULE, "_held_python", lambda fd: f"/proc/self/fd/{fd}")
    monkeypatch.setattr(MODULE, "frozen_source_head", admit_then_change)
    monkeypatch.setattr(MODULE.subprocess, "run", run)
    with MODULE.hold_supplier_python(9):
        if change == "bootstrap-after-admission":
            with pytest.raises(
                ValueError, match="supplier source differs from its committed bytes"
            ):
                MODULE.verify_path_suppliers(quanta, paired)
            assert python_calls == 0
            assert bootstrap.read_bytes() == b"# unrelated worktree file\n"
        elif change == "contract-receipt":
            with pytest.raises(
                ValueError, match="receipt differs from the expected workspace contract"
            ):
                MODULE.verify_path_suppliers(quanta, paired)
            assert python_calls == 1
        else:
            suppliers = MODULE.verify_path_suppliers(quanta, paired)
            assert suppliers["receipt"]["contract_digest"] == contract_digest
            assert python_calls == 1


@pytest.mark.parametrize(
    "fault", ["none", "pre-capture", "at-import", "uncaptured-import", "uncaptured-file"]
)
def test_signed_supplier_loads_committed_imports(tmp_path, monkeypatch, fault):
    root = tmp_path.resolve()
    quanta, paired, gqlang = (root / name for name in ("quanta", "paired", "gqlang"))
    gqlang.mkdir()
    _write_supplier_modules(paired)
    bootstrap = paired / MODULE.EXTERNAL_WORKSPACES_BOOTSTRAP
    contract = paired / MODULE.EXTERNAL_WORKSPACES_CONTRACT
    contract.parent.mkdir()
    contract.write_bytes(SUPPLIER_CONTRACT)
    identity = paired / "tools/ci/source_snapshot_identity_v1.py"
    inventory = paired / "tools/quanta-build-cli/workspace_manifest_inventory_v1.py"
    identity.write_text("VALUE = 'committed identity'\n")
    inventory.write_text("VALUE = 'committed inventory'\n")
    payload = {
        "schema": "external-rust-workspace-receipt.v1",
        "checkout_roots": {"index": str(quanta), "gqlang_v2": str(gqlang)},
        "workspaces": {"index": {"manifests": {}}, "gqlang_v2": {"manifests": {}}},
        "contract_digest": hashlib.sha256(SUPPLIER_CONTRACT).hexdigest(),
        "source_manifest_digest": "b" * 64,
    }
    extra_import = {
        "uncaptured-import": "import unexpected_supplier\n",
        "uncaptured-file": (
            "spec = importlib.util.spec_from_file_location(\n"
            "    'unexpected_supplier', repo / 'tools/ci/unexpected_supplier.py')\n"
            "spec.loader.exec_module(importlib.util.module_from_spec(spec))\n"
        ),
    }
    bootstrap.write_text(
        "import importlib.util, sys\n"
        "from pathlib import Path\n"
        "repo = Path(__file__).parents[2]\n"
        "sys.path[:0] = [str(repo / 'tools/ci'), str(repo / 'tools/quanta-build-cli')]\n"
        "from workspace_manifest_inventory_v1 import VALUE\n"
        "assert VALUE == 'committed inventory'\n"
        "from source_snapshot_identity_v1 import VALUE\n"
        "assert VALUE == 'committed identity'\n"
        "spec = importlib.util.spec_from_file_location(\n"
        "    'supplier_identity_alias', repo / 'tools/ci/source_snapshot_identity_v1.py')\n"
        "module = importlib.util.module_from_spec(spec)\n"
        "spec.loader.exec_module(module)\n"
        "assert module.VALUE == VALUE\n"
        + extra_import.get(fault, "")
        + f"print({json.dumps(payload)!r})\n"
    )
    _commit_fixture_checkout(paired)
    real_head = MODULE.frozen_source_head
    unsafe = b"raise RuntimeError('foreign supplier code executed')\n"

    def admit_then_change(path):
        head = real_head(path)
        if fault == "pre-capture":
            inventory.write_bytes(unsafe)
        return head

    subprocess_run = subprocess.run
    python_calls = 0

    def run(argv, **kwargs):
        nonlocal python_calls
        if argv[0] == sys.executable:
            python_calls += 1
            if fault == "at-import":
                identity.write_bytes(unsafe)
                inventory.write_bytes(unsafe)
            if fault in extra_import:
                bootstrap.with_name("unexpected_supplier.py").write_bytes(unsafe)
            # Run the actual isolated child with the test Python. The separate
            # formal selector exercises launching from the Linux issuer FD.
            kwargs.pop("pass_fds")
        return subprocess_run(argv, **kwargs)

    monkeypatch.setattr(MODULE, "_held_python", lambda _fd: sys.executable)
    monkeypatch.setattr(MODULE, "frozen_source_head", admit_then_change)
    monkeypatch.setattr(MODULE.subprocess, "run", run)
    with MODULE.hold_supplier_python(9):
        if fault == "pre-capture":
            with pytest.raises(
                ValueError, match="supplier source differs from its committed bytes"
            ):
                MODULE.verify_path_suppliers(quanta, paired)
        elif fault == "uncaptured-import":
            with pytest.raises(ValueError, match="No module named 'unexpected_supplier'"):
                MODULE.verify_path_suppliers(quanta, paired)
        elif fault == "uncaptured-file":
            with pytest.raises(ValueError, match="uncaptured supplier source:"):
                MODULE.verify_path_suppliers(quanta, paired)
        else:
            result = MODULE.verify_path_suppliers(quanta, paired)
            assert result["receipt"]["contract_digest"] == payload["contract_digest"]
    assert python_calls == (0 if fault == "pre-capture" else 1)
    if fault == "at-import":
        assert identity.read_bytes() == inventory.read_bytes() == unsafe


@pytest.mark.parametrize("signed", [False, True], ids=["live", "signed"])
@pytest.mark.parametrize("boundary", ["supplier-receipt", "manifest-read"])
def test_supplier_receipt_requires_held_gqlang_directory(tmp_path, monkeypatch, signed, boundary):
    quanta, paired, gqlang = (tmp_path.resolve() / name for name in ("quanta", "paired", "gqlang"))
    contract = paired / MODULE.EXTERNAL_WORKSPACES_CONTRACT
    contract.parent.mkdir(parents=True)
    contract.write_bytes(SUPPLIER_CONTRACT)
    gqlang.mkdir()
    manifest = gqlang / "Cargo.toml"
    raw = b'[package]\nname = "frontend"\nversion = "1.0.0"\n'
    manifest.write_bytes(raw)
    before = gqlang.stat()
    moved = gqlang.with_name("moved")
    replacement = gqlang.with_name("replacement")
    replacement.mkdir()
    (replacement / manifest.name).write_bytes(raw)
    foreign = replacement.stat()

    def replace_root():
        gqlang.rename(moved)
        replacement.rename(gqlang)

    def run(argv, **_options):
        if boundary == "supplier-receipt":
            replace_root()
        receipt = {
            "schema": "external-rust-workspace-receipt.v1",
            "checkout_roots": {"index": str(quanta), "gqlang_v2": str(gqlang)},
            "workspaces": {
                "index": {"manifests": {}},
                "gqlang_v2": {"manifests": {manifest.name: hashlib.sha256(raw).hexdigest()}},
            },
            "contract_digest": hashlib.sha256(SUPPLIER_CONTRACT).hexdigest(),
            "source_manifest_digest": "a" * 64,
        }
        return subprocess.CompletedProcess(argv, 0, stdout=json.dumps(receipt).encode(), stderr=b"")

    read_manifest = MODULE._consume_repo_regular_file

    def read_then_replace(*args, **kwargs):
        data = read_manifest(*args, **kwargs)
        replace_root()
        return data

    monkeypatch.setattr(MODULE, "_held_python", lambda fd: f"/proc/self/fd/{fd}")
    monkeypatch.setattr(
        MODULE, "_committed_supplier_inputs", lambda *_: (b"# checked source", SUPPLIER_CONTRACT)
    )
    monkeypatch.setattr(MODULE.subprocess, "run", run)
    if boundary == "manifest-read":
        monkeypatch.setattr(MODULE, "_consume_repo_regular_file", read_then_replace)
    with (
        MODULE.hold_supplier_python(9 if signed else None),
        pytest.raises(ValueError, match="GQLang supplier root changed"),
    ):
        MODULE.verify_path_suppliers(quanta, paired)
    assert os.path.samestat(gqlang.stat(), foreign)
    assert os.path.samestat(moved.stat(), before)
    assert manifest.read_bytes() == (moved / manifest.name).read_bytes() == raw


def test_reachable_gqlang_package_must_resolve_inside_admitted_checkout(resolution, tmp_path):
    quanta, paired, consumer, metadata = resolution
    gqlang = tmp_path / "quanta-gqlang-v2"
    manifest = gqlang / "crates/frontend/Cargo.toml"
    manifest.parent.mkdir(parents=True)
    manifest.write_text('[package]\nname = "quanta-gqlang-v2-frontend-contract"\n')
    name = "quanta-gqlang-v2-frontend-contract"
    dependency = {
        "id": name,
        "name": name,
        "source": None,
        "manifest_path": str(manifest),
        "version": "0.1.0",
    }
    metadata["packages"].append(dependency)
    metadata["resolve"]["nodes"][-1]["dependencies"].append(name)
    metadata["resolve"]["nodes"].append({"id": name, "dependencies": [], "features": []})
    reads = []

    def read_admitted_manifest(path):
        reads.append(path)
        return path.read_bytes()

    def validate_gqlang():
        return MODULE.validate_resolution(
            metadata,
            quanta_root=quanta,
            paired_root=paired,
            consumer=consumer,
            gqlang_root=gqlang,
            gqlang_manifests={name: manifest},
            read_gqlang=read_admitted_manifest,
        )

    assert validate_gqlang()["gqlang_packages"][0]["manifest"] == "crates/frontend/Cargo.toml"
    foreign = paired / "foreign/Cargo.toml"
    foreign.parent.mkdir()
    foreign.write_bytes(manifest.read_bytes())
    dependency["manifest_path"] = str(foreign)
    with pytest.raises(ValueError, match="differs from the admitted manifest"):
        validate_gqlang()
    assert reads == [manifest]


def test_actual_resolver_output_roundtrips_into_paired_runner(resolution):
    quanta, paired, consumer, metadata = resolution
    metadata["resolve"]["nodes"][-1]["features"].append("retrieval-authority-contract-surface")
    runtime = validate(resolution)
    kernel = "quanta-runtime-retrieval-kernel"
    kernel_manifest = paired / "packages/analysis/quanta-v2/crates" / kernel / "Cargo.toml"
    kernel_manifest.parent.mkdir()
    kernel_manifest.write_text(f'[package]\nname = "{kernel}"\nversion = "0.1.0"\n')
    kernel_metadata = copy.deepcopy(metadata)
    kernel_metadata["packages"][-1].update(
        id=kernel, name=kernel, manifest_path=str(kernel_manifest)
    )
    kernel_metadata["resolve"]["nodes"][-1].update(
        id=kernel, features=["index-sdk-ingress-surface"]
    )
    kernel_result = MODULE.validate_resolution(
        kernel_metadata, quanta_root=quanta, paired_root=paired, consumer=kernel
    )
    assert (
        _verify_resolution_files(quanta, paired, {"runtime": runtime, "kernel": kernel_result})
        is None
    )


def test_wrong_checkout_same_name_same_bytes_is_refused(resolution, tmp_path):
    quanta, _, _, metadata = resolution
    package = metadata["packages"][0]
    original = Path(package["manifest_path"])
    sidecar = tmp_path / "quanta-sidecar" / original.relative_to(quanta)
    sidecar.parent.mkdir(parents=True)
    sidecar.write_bytes(original.read_bytes())
    package["manifest_path"] = str(sidecar)
    with pytest.raises(ValueError, match="another source"):
        validate(resolution)


def test_manifest_symlink_to_other_checkout_is_refused(resolution, tmp_path):
    package = resolution[3]["packages"][0]
    manifest = Path(package["manifest_path"])
    sidecar = tmp_path / "sidecar-Cargo.toml"
    sidecar.write_bytes(manifest.read_bytes())
    manifest.unlink()
    manifest.symlink_to(sidecar)
    with pytest.raises(ValueError, match="escapes"):
        validate(resolution)


def test_canonical_symlink_alias_to_expected_checkout_is_accepted(resolution):
    quanta, paired, consumer, metadata = resolution
    alias = quanta.parent / "quanta-alias"
    alias.symlink_to(quanta, target_is_directory=True)
    metadata["packages"][0]["manifest_path"] = str(
        alias / Path(metadata["packages"][0]["manifest_path"]).relative_to(quanta)
    )
    assert MODULE.validate_resolution(
        metadata, quanta_root=quanta, paired_root=paired, consumer=consumer
    )["packages"]


@pytest.mark.parametrize(
    "failure",
    [
        None,
        "stale",
        "output-change",
        "nonzero",
        "wrong-command",
        "bad-json",
        "unregistered",
        "effective-failure",
        "raw-unobserved",
        "raw-failure",
        "missing-output",
        "owner-change",
        "wrong-path",
        "wrong-nonce",
        "wrong-cwd",
    ],
)
def test_qbc_resolver_uses_own_stable_auxiliary_stdout_and_refuses_bad_owners(
    resolution, tmp_path, monkeypatch, failure
):
    quanta, paired, consumer, metadata = resolution
    state = tmp_path / "state"
    state.mkdir()
    lane = "registered-resolution"
    nonce = ""
    status_calls = 0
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
        "index-sdk-ingress",
    ]

    def fake_status(source, requested_lane, environment):
        nonlocal status_calls
        status_calls += 1
        assert source == paired and requested_lane == lane
        if failure == "unregistered":
            raise ValueError(f"QBC lane registration missing: {lane}")
        current = status_calls > 1
        run_id = "old" if not current or failure == "stale" else "own"
        if failure == "owner-change" and status_calls == 3:
            run_id = "other"
        output_path = (
            state
            / "execution-roots/owner-key/lanes/registered-resolution/last-completed-run/stdout.log"
        )
        item = {
            "lane": lane,
            "lane_key": lane,
            "execution_root": str(paired),
            "registered": True,
            "receipt": {
                "last_run_id_v1": run_id,
                "run_state": "finished",
                "command": command if failure != "wrong-command" else command[:-1],
                "command_cwd_v1": str(quanta if failure == "wrong-cwd" else paired),
                "last_exit_code": 125 if failure == "effective-failure" else 0,
                "command_exit_code_v1": (
                    None if failure == "raw-unobserved" else 1 if failure == "raw-failure" else 0
                ),
                "last_stdout_path_v1": str(quanta if failure == "wrong-path" else output_path),
            },
            "meta": {
                "user_meta": {
                    "paired_r5_resolution_nonce": "other" if failure == "wrong-nonce" else nonce
                },
                "command_context": {"last_run_id_v1": run_id},
            },
        }
        return ({"state_root": str(state), "execution_root_key": "owner-key"}, item)

    def fake_run(argv, **_kwargs):
        nonlocal nonce
        assert argv[:4] == [str(paired / "scripts/quanta-build-cli"), "cargo", "--lane", lane]
        nonce = argv[5].split("=", 1)[1]
        assert argv[6:] == ["--", *command[1:]]
        return SimpleNamespace(returncode=1 if failure == "nonzero" else 0, stdout=b"", stderr=b"")

    raw = b"{" if failure == "bad-json" else json.dumps(metadata).encode()
    reads = 0

    def fake_read(_path):
        nonlocal reads
        reads += 1
        if failure == "missing-output":
            raise FileNotFoundError("metadata output absent")
        if failure == "output-change" and reads == 2:
            return b"changed", (1, 2, 3, 4, 5)
        return raw, (1, 2, len(raw), 4, 5)

    monkeypatch.setattr(MODULE, "frozen_source_head", lambda _root: "f" * 40)
    monkeypatch.setattr(MODULE, "_status", fake_status)
    monkeypatch.setattr(MODULE, "_read_bounded_regular", fake_read)
    monkeypatch.setattr(MODULE.subprocess, "run", fake_run)

    def invoke():
        return MODULE.resolve_from_qbc(
            quanta_root=quanta,
            paired_root=paired,
            consumer=consumer,
            feature="index-sdk-ingress",
            lane=lane,
        )

    if failure in (None, "raw-unobserved"):
        assert invoke()["consumer"] == consumer
        assert reads == 2 and status_calls == 3
    else:
        with pytest.raises(ValueError):
            invoke()
        if failure == "unregistered":
            assert status_calls == 1
        if failure == "bad-json":
            assert reads == 1


@pytest.mark.parametrize("source_state", ["hidden", "foreign-git-environment"])
def test_qbc_resolver_checks_source_before_invoking_external_cli(
    resolution,
    tmp_path,
    monkeypatch,
    source_state,
):
    quanta, paired, consumer, _ = resolution
    marker = tmp_path / "qbc-cli-invoked"
    cli = paired / "scripts/quanta-build-cli"
    cli.parent.mkdir()
    cli.write_text(f"#!/bin/sh\n: > {shlex.quote(str(marker))}\nexit 91\n")
    cli.chmod(0o700)
    for root in (quanta, paired):
        _commit_fixture_checkout(root)
    if source_state == "hidden":
        subprocess.run(
            [
                "git",
                "-C",
                str(paired),
                "update-index",
                "--skip-worktree",
                "scripts/quanta-build-cli",
            ],
            check=True,
            capture_output=True,
        )
        cli.write_bytes(cli.read_bytes() + b"# changed worktree\n")
        assert subprocess.check_output(["git", "-C", str(paired), "status", "--porcelain"]) == b""
        expected_error = "hidden Git index entries"
    else:
        (quanta / "dirty.txt").touch()
        monkeypatch.setenv("GIT_DIR", str(paired / ".git"))
        monkeypatch.setenv("GIT_WORK_TREE", str(paired))
        expected_error = "Git repository environment"

    with pytest.raises(ValueError) as error:
        MODULE.resolve_from_qbc(
            quanta_root=quanta,
            paired_root=paired,
            consumer=consumer,
            feature="index-sdk-ingress",
            lane="registered-resolution",
        )
    assert not marker.exists()
    assert expected_error in str(error.value)


def test_qbc_resolver_keeps_the_dedicated_signer_out_of_external_cli(
    resolution,
    tmp_path,
    monkeypatch,
):
    import socket

    quanta, paired, consumer, _ = resolution
    monkeypatch.chdir(tmp_path)
    with socket.socket(socket.AF_UNIX) as signer:
        signer.bind("signer")
    signer_alias = tmp_path / "signer-alias"
    signer_alias.symlink_to("signer")
    monkeypatch.setenv("QUANTA_P11_SIGNER_SOCKET", str(tmp_path / "signer"))
    monkeypatch.setenv("SSH_AUTH_SOCK", str(signer_alias))
    cli = paired / "scripts/quanta-build-cli"
    cli.parent.mkdir()
    cli.write_text(
        '#!/bin/sh\ntest -z "${QUANTA_P11_SIGNER_SOCKET:-}${SSH_AUTH_SOCK:-}" || exit 86\nexit 91\n'
    )
    cli.chmod(0o700)
    for root in (quanta, paired):
        _commit_fixture_checkout(root)

    with pytest.raises(ValueError, match="QBC observational status failed: exit 91"):
        MODULE.resolve_from_qbc(
            quanta_root=quanta,
            paired_root=paired,
            consumer=consumer,
            feature="index-sdk-ingress",
            lane="registered-resolution",
        )
    assert os.environ["SSH_AUTH_SOCK"] == str(signer_alias)
    assert os.environ["QUANTA_P11_SIGNER_SOCKET"] == str(tmp_path / "signer")


def test_qbc_resolver_executes_source_with_an_older_python_cache(resolution, tmp_path, monkeypatch):
    quanta, paired, consumer, _ = resolution
    cli = paired / "scripts/quanta-build-cli"
    cli.parent.mkdir()
    driver = paired / "qbc_driver.py"
    driver.write_text("from status_profile import STATUS\nraise SystemExit(STATUS)\n")
    cli.write_text(
        f"#!/usr/bin/env bash\nexec {shlex.quote(sys.executable)} {shlex.quote(str(driver))}\n"
    )
    cli.chmod(0o700)
    profile = paired / "status_profile.py"
    profile.write_text("STATUS = 91\n")
    (paired / ".gitignore").write_text("__pycache__/\n")
    for root in (quanta, paired):
        _commit_fixture_checkout(root)
    cache_old_python_source(profile, b"STATUS = 86\n")
    monkeypatch.delenv("PYTHONPYCACHEPREFIX", raising=False)
    bash_started = tmp_path / "external-bash-ran"
    bash_env = tmp_path / "bash-env"
    bash_env.write_text(f": > {shlex.quote(str(bash_started))}\n")
    python_started = tmp_path / "external-python-ran"
    (tmp_path / "sitecustomize.py").write_text(
        f"from pathlib import Path\nPath({str(python_started)!r}).touch()\n"
    )
    monkeypatch.setenv("BASH_ENV", str(bash_env))
    monkeypatch.setenv("PYTHONPATH", str(tmp_path))

    with pytest.raises(ValueError, match="QBC observational status failed: exit 91"):
        MODULE.resolve_from_qbc(
            quanta_root=quanta,
            paired_root=paired,
            consumer=consumer,
            feature="index-sdk-ingress",
            lane="registered-resolution",
        )
    assert [marker.name for marker in (bash_started, python_started) if marker.exists()] == []
    assert os.environ["BASH_ENV"] == str(bash_env)
    assert os.environ["PYTHONPATH"] == str(tmp_path)


def test_qbc_auxiliary_output_reader_refuses_fifo_without_waiting_for_writer(tmp_path):
    output = tmp_path / "stdout.log"
    os.mkfifo(output)
    result = subprocess.run(
        [
            sys.executable,
            "-B",
            "-c",
            "import runpy, sys\n"
            "from pathlib import Path\n"
            "reader = runpy.run_path(sys.argv[1])['_read_bounded_regular']\n"
            "try:\n"
            "    reader(Path(sys.argv[2]))\n"
            "except ValueError as error:\n"
            "    sys.exit(str(error))\n",
            str(MODULE_PATH),
            str(output),
        ],
        text=True,
        capture_output=True,
        timeout=4,
        check=False,
    )
    assert result.returncode == 1
    assert result.stderr.strip() == "QBC metadata output is not a bounded regular file"


def test_qbc_auxiliary_output_reader_requires_bounded_regular_single_link(tmp_path, monkeypatch):
    output = tmp_path / "stdout.log"
    output.write_bytes(b'{"version":1}')
    assert MODULE._read_bounded_regular(output)[0] == output.read_bytes()
    alias = tmp_path / "alias.log"
    alias.symlink_to(output)
    with pytest.raises(ValueError, match="alias"):
        MODULE._read_bounded_regular(alias)
    hardlink = tmp_path / "hardlink.log"
    os.link(output, hardlink)
    with pytest.raises(ValueError, match="regular"):
        MODULE._read_bounded_regular(output)
    hardlink.unlink()
    monkeypatch.setattr(MODULE, "QBC_METADATA_MAX_BYTES", 4)
    with pytest.raises(ValueError, match="bounded"):
        MODULE._read_bounded_regular(output)


@pytest.mark.parametrize(
    "source", ["registry+https://example.invalid/index", "git+https://example.invalid/quanta"]
)
def test_non_path_dependency_is_refused_even_with_expected_manifest(resolution, source):
    resolution[3]["packages"][0]["source"] = source
    with pytest.raises(ValueError, match="another source"):
        validate(resolution)


def test_missing_source_is_not_assumed_to_be_local(resolution):
    del resolution[3]["packages"][0]["source"]
    with pytest.raises(ValueError, match="another source"):
        validate(resolution)


@pytest.mark.parametrize(
    ("consumer", "feature"),
    [
        ("quanta-runtime-retrieval-kernel", "index-sdk-ingress-surface"),
        ("quanta-sdk-runtime-executor", "ifx150-restart-recovery-test-support"),
    ],
)
def test_selected_consumer_requires_its_own_feature(resolution, consumer, feature):
    quanta, paired, _, metadata = resolution
    manifest = paired / "packages/analysis/quanta-v2/crates" / consumer / "Cargo.toml"
    manifest.parent.mkdir()
    manifest.write_text(f'[package]\nname = "{consumer}"\nversion = "0.1.0"\n')
    metadata["packages"][-1].update(id=consumer, name=consumer, manifest_path=str(manifest))
    node = metadata["resolve"]["nodes"][-1]
    node.update(id=consumer, features=["index-sdk-ingress"])
    with pytest.raises(ValueError, match="feature profile is not enabled"):
        MODULE.validate_resolution(
            metadata, quanta_root=quanta, paired_root=paired, consumer=consumer
        )
    node["features"] = [feature]
    result = MODULE.validate_resolution(
        metadata, quanta_root=quanta, paired_root=paired, consumer=consumer
    )
    assert result["consumer"] == consumer
    assert result["consumer_features"] == [feature]


def test_required_package_not_reachable_is_refused(resolution):
    resolution[3]["resolve"]["nodes"][-1]["dependencies"].pop()
    with pytest.raises(ValueError, match="all required"):
        validate(resolution)


@pytest.mark.parametrize(
    "mutation,error",
    [
        ("no_graph", "resolve graph"),
        ("duplicate_package", "duplicate Cargo package"),
        ("duplicate_node", "duplicate Cargo resolve node"),
        ("unknown_edge", "dependency edge"),
        ("missing_node", "lacks a resolve node"),
        ("disabled_feature", "not enabled"),
    ],
)
def test_malformed_or_incomplete_graph_is_refused(resolution, mutation, error):
    metadata = resolution[3]
    if mutation == "no_graph":
        metadata["resolve"] = None
    elif mutation == "duplicate_package":
        metadata["packages"].append(copy.deepcopy(metadata["packages"][0]))
    elif mutation == "duplicate_node":
        metadata["resolve"]["nodes"].append(copy.deepcopy(metadata["resolve"]["nodes"][0]))
    elif mutation == "unknown_edge":
        metadata["resolve"]["nodes"][-1]["dependencies"].append("unknown")
    elif mutation == "missing_node":
        metadata["resolve"]["nodes"].pop(0)
    elif mutation == "disabled_feature":
        metadata["resolve"]["nodes"][-1]["features"] = []
    with pytest.raises(ValueError, match=error):
        validate(resolution)


def test_lock_symlink_outside_workspace_is_refused(resolution):
    lock = resolution[1] / "packages/analysis/quanta-v2/Cargo.lock"
    lock.unlink()
    lock.symlink_to(resolution[1] / "Cargo.lock")
    with pytest.raises(ValueError, match="lock escapes"):
        validate(resolution)


def test_workspace_symlink_escape_is_refused(resolution, tmp_path):
    quanta, paired, _, metadata = resolution
    workspace = paired / "packages/analysis/quanta-v2"
    external = tmp_path / "external-workspace"
    workspace.rename(external)
    workspace.symlink_to(external, target_is_directory=True)
    with pytest.raises(ValueError, match="workspace escapes"):
        validate(resolution)


def test_consumer_manifest_symlink_escape_is_refused(resolution, tmp_path):
    manifest = Path(resolution[3]["packages"][-1]["manifest_path"])
    external = tmp_path / "external-consumer.toml"
    external.write_bytes(manifest.read_bytes())
    manifest.unlink()
    manifest.symlink_to(external)
    with pytest.raises(ValueError, match="consumer escapes"):
        validate(resolution)


def test_duplicate_json_keys_cli_fails_closed(resolution):
    quanta, paired, consumer, _ = resolution
    result = subprocess.run(
        [
            sys.executable,
            str(MODULE_PATH),
            "--quanta-root",
            str(quanta),
            "--paired-root",
            str(paired),
            "--consumer",
            consumer,
        ],
        input='{"version":1,"version":1}',
        text=True,
        capture_output=True,
    )
    assert result.returncode == 1
    assert result.stdout == ""
    assert "duplicate JSON key" in result.stderr


def test_cli_emits_same_validated_mapping(resolution):
    quanta, paired, consumer, metadata = resolution
    result = subprocess.run(
        [
            sys.executable,
            str(MODULE_PATH),
            "--quanta-root",
            str(quanta),
            "--paired-root",
            str(paired),
            "--consumer",
            consumer,
        ],
        input=json.dumps(metadata),
        text=True,
        capture_output=True,
        check=True,
    )
    assert json.loads(result.stdout) == validate(resolution)
