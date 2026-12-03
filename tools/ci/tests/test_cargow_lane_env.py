"""Regression tests for scripts/cargow lane-specific target-dir ownership."""

from __future__ import annotations

import hashlib
import json
import os
import runpy
import shutil
import subprocess
from pathlib import Path

import pytest

REPO_ROOT = Path(__file__).resolve().parents[3]
SCRIPT = REPO_ROOT / "scripts" / "cargow"
ENV_SCRIPT = REPO_ROOT / "scripts" / "quanta-index-env.sh"


def test_version_option_is_logged_as_cargo_data(tmp_path: Path) -> None:
    fake_bin = tmp_path / "bin"
    fake_bin.mkdir()
    cargo = fake_bin / "cargo"
    cargo.write_text('#!/bin/bash\nprintf "cargo fixture\\n"\n')
    cargo.chmod(0o755)
    state = tmp_path / "state"
    env = os.environ.copy()
    env.update(
        {
            "PATH": f"{fake_bin}:{env['PATH']}",
            "QUANTA_INDEX_CACHE_ROOT": str(tmp_path / "cache"),
            "QUANTA_INDEX_STATE_ROOT": str(state),
            "QUANTA_INDEX_SCCACHE": "0",
            "QUANTA_INDEX_TARGET_GC": "0",
            "QUANTA_INDEX_BUILD_LOGGING": "1",
        }
    )
    result = subprocess.run(
        [str(SCRIPT), "--version"],
        cwd=REPO_ROOT,
        env=env,
        capture_output=True,
        text=True,
    )
    assert result.returncode == 0, result.stderr
    assert result.stdout == "cargo fixture\n"
    assert "log append failed" not in result.stderr
    rows = [
        json.loads(line)
        for line in (state / "build-profile/history.jsonl").read_text().splitlines()
    ]
    assert len(rows) == 1
    assert rows[0]["cmd"] == "--version"
    assert rows[0]["rc"] == 0


@pytest.mark.parametrize(
    ("args", "use_host_default"),
    [
        (("test",), False),
        (("nextest", "run"), False),
        (("llvm-cov", "nextest"), False),
        (("+nightly", "test"), False),
        (("--offline", "test"), False),
        (("test",), True),
    ],
)
def test_rust_test_commands_receive_physical_tmpdir(
    tmp_path: Path, args: tuple[str, ...], use_host_default: bool
) -> None:
    physical = tmp_path / "physical temp"
    physical.mkdir()
    alias = tmp_path / "temp alias"
    alias.symlink_to(physical, target_is_directory=True)
    fake_bin = tmp_path / "bin"
    fake_bin.mkdir()
    cargo = fake_bin / "cargo"
    cargo.write_text('#!/bin/bash\nprintf "%s\\n" "$TMPDIR"\n', encoding="utf-8")
    cargo.chmod(0o755)
    env = os.environ | {
        "PATH": f"{fake_bin}:{os.environ['PATH']}",
        "TMPDIR": str(alias),
        "QUANTA_INDEX_CACHE_ROOT": str(tmp_path / "cache"),
        "QUANTA_INDEX_BUILD_LOGGING": "0",
        "QUANTA_INDEX_RESOURCE_ADMISSION": "0",
        "QUANTA_INDEX_SCCACHE": "0",
        "QUANTA_INDEX_TARGET_GC": "0",
    }
    expected = physical.resolve()
    if use_host_default:
        env.pop("TMPDIR")
        host_default = "/tmp"
        if os.uname().sysname == "Darwin":
            host_default = subprocess.check_output(
                ["getconf", "DARWIN_USER_TEMP_DIR"], text=True
            ).strip()
        expected = Path(host_default).resolve()

    result = subprocess.run(
        [str(SCRIPT), *args], cwd=REPO_ROOT, env=env, capture_output=True, text=True
    )
    assert result.returncode == 0, result.stderr
    assert result.stdout.strip() == str(expected)


def _run_metadata(*args: str, env: dict[str, str]) -> dict[str, object]:
    result = subprocess.run(
        [str(SCRIPT), *args, "metadata", "--format-version", "1", "--no-deps"],
        cwd=REPO_ROOT,
        env=env,
        check=True,
        capture_output=True,
        text=True,
    )
    return json.loads(result.stdout)


def test_explicit_lane_overrides_inherited_target_dir(tmp_path: Path) -> None:
    env = os.environ.copy()
    env["QUANTA_INDEX_BUILD_LOGGING"] = "0"
    env["CARGO_TARGET_DIR"] = str(tmp_path / "stale-target")
    payload = _run_metadata("--lane", "release-bin-lane", env=env)
    checkout_id = hashlib.sha256(str(REPO_ROOT.resolve()).encode()).hexdigest()[:16]
    assert str(payload["target_directory"]).endswith(f"/target/{checkout_id}/release-bin-lane")


def test_lane_does_not_reuse_an_inherited_cargo_build_directory(tmp_path: Path) -> None:
    env = os.environ | {
        "QUANTA_INDEX_BUILD_LOGGING": "0",
        "QUANTA_INDEX_CACHE_ROOT": str(tmp_path / "cache"),
        "CARGO_TARGET_DIR": str(tmp_path / "foreign-output"),
        "CARGO_BUILD_BUILD_DIR": str(tmp_path / "foreign-intermediates"),
    }
    payload = _run_metadata("--lane", "test-workspace-lane", env=env)
    assert payload["build_directory"] == payload["target_directory"]
    assert Path(str(payload["build_directory"])).name == "test-workspace-lane"


def test_explicit_build_directory_config_is_respected(tmp_path: Path) -> None:
    directory = tmp_path / "exact build directory"
    env = os.environ | {
        "QUANTA_INDEX_BUILD_LOGGING": "0",
        "QUANTA_INDEX_CACHE_ROOT": str(tmp_path / "cache"),
        "CARGO_BUILD_BUILD_DIR": str(tmp_path / "foreign-intermediates"),
    }
    result = subprocess.run(
        [
            str(SCRIPT),
            "--lane",
            "release-native-daemon-bin-lane",
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--config",
            f"build.build-dir={json.dumps(str(directory))}",
        ],
        cwd=REPO_ROOT,
        env=env,
        check=True,
        capture_output=True,
        text=True,
    )
    payload = json.loads(result.stdout)
    assert payload["build_directory"] == str(directory)
    assert Path(payload["target_directory"]).name == "release-native-daemon-bin-lane"


def test_distinct_checkouts_cannot_share_a_cargo_target_lane(tmp_path: Path) -> None:
    cache_root = tmp_path / "cache"
    env = os.environ.copy()
    env["QUANTA_INDEX_CACHE_ROOT"] = str(cache_root)
    env["QUANTA_INDEX_BUILD_LANE"] = "clippy-lane"
    env["QUANTA_INDEX_SCCACHE"] = "0"
    env.pop("CARGO_TARGET_DIR", None)
    targets: list[str] = []

    for name in ("checkout-a", "checkout-b"):
        scripts = tmp_path / name / "scripts"
        scripts.mkdir(parents=True)
        copied_env = scripts / "quanta-index-env.sh"
        shutil.copyfile(ENV_SCRIPT, copied_env)
        result = subprocess.run(
            [
                "/bin/bash",
                "-c",
                'source "$1"; printf "%s" "$CARGO_TARGET_DIR"',
                "bash",
                str(copied_env),
            ],
            cwd=tmp_path,
            env=env,
            check=True,
            capture_output=True,
            text=True,
        )
        targets.append(result.stdout)

    assert targets[0] != targets[1]
    assert all(target.startswith(str(cache_root / "target")) for target in targets)
    assert all(target.endswith("/clippy-lane") for target in targets)


def test_cargow_rejects_foreign_checkout_cache_without_source_id(tmp_path: Path) -> None:
    cache_root = tmp_path / "cache"
    fake_bin = tmp_path / "bin"
    fake_bin.mkdir()
    marker = tmp_path / "cargo-started"
    cargo = fake_bin / "cargo"
    cargo.write_text(
        '#!/bin/bash\nprintf "%s\\n" "$CARGO_TARGET_DIR"\nprintf "started" > "$FAKE_CARGO_MARKER"\n',
        encoding="utf-8",
    )
    cargo.chmod(0o755)
    checkouts = [tmp_path / name for name in ("checkout-a", "checkout-b")]
    for checkout in checkouts:
        scripts = checkout / "scripts"
        scripts.mkdir(parents=True)
        shutil.copyfile(SCRIPT, scripts / "cargow")
        (scripts / "cargow").chmod(0o755)
        shutil.copyfile(ENV_SCRIPT, scripts / "quanta-index-env.sh")

    env = os.environ | {
        "PATH": f"{fake_bin}:{os.environ['PATH']}",
        "QUANTA_INDEX_CACHE_ROOT": str(cache_root),
        "QUANTA_INDEX_CACHE_CHECKOUT_ROOT": str(checkouts[0]),
        "FAKE_CARGO_MARKER": str(marker),
        "QUANTA_INDEX_SCCACHE": "0",
        "QUANTA_INDEX_RESOURCE_ADMISSION": "0",
        "QUANTA_INDEX_BUILD_LOGGING": "0",
        "QUANTA_INDEX_TARGET_GC": "0",
    }
    env.pop("CARGO_TARGET_DIR", None)
    env.pop("QUANTA_INDEX_CACHE_SOURCE_ID", None)

    def invoke(
        checkout: Path, overrides: dict[str, str] | None = None
    ) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [str(checkout / "scripts" / "cargow"), "--version"],
            cwd=checkout,
            env=env | (overrides or {}),
            capture_output=True,
            text=True,
        )

    foreign = invoke(checkouts[1])
    assert foreign.returncode == 2
    assert "QUANTA_INDEX_CACHE_SOURCE_ID" in foreign.stderr
    assert not marker.exists()

    unavailable = invoke(checkouts[1], {"QUANTA_INDEX_CACHE_CHECKOUT_ROOT": str(tmp_path / "gone")})
    assert unavailable.returncode == 2
    assert "QUANTA_INDEX_CACHE_CHECKOUT_ROOT" in unavailable.stderr
    assert not marker.exists()

    source_id = "a" * 64
    projected = invoke(checkouts[1], {"QUANTA_INDEX_CACHE_SOURCE_ID": source_id})
    assert projected.returncode == 0, projected.stderr
    expected_id = hashlib.sha256(f"{checkouts[0]}\0{source_id}".encode()).hexdigest()[:16]
    assert projected.stdout.strip() == str(cache_root / "target" / expected_id / "shared")
    assert marker.read_text() == "started"
    marker.unlink()

    other_source = invoke(checkouts[1], {"QUANTA_INDEX_CACHE_SOURCE_ID": "b" * 64})
    assert other_source.returncode == 0, other_source.stderr
    assert other_source.stdout != projected.stdout
    marker.unlink()

    alias = tmp_path / "checkout-alias"
    alias.symlink_to(checkouts[0], target_is_directory=True)
    same_checkout = invoke(checkouts[0], {"QUANTA_INDEX_CACHE_CHECKOUT_ROOT": str(alias)})
    assert same_checkout.returncode == 0, same_checkout.stderr
    assert marker.read_text() == "started"
    marker.unlink()

    explicit_target = tmp_path / "explicit-target"
    preserved = invoke(
        checkouts[1],
        {
            "QUANTA_INDEX_PRESERVE_CARGO_TARGET_DIR": "1",
            "CARGO_TARGET_DIR": str(explicit_target),
        },
    )
    assert preserved.returncode == 0, preserved.stderr
    assert preserved.stdout.strip() == str(explicit_target)
    assert marker.read_text() == "started"


@pytest.mark.parametrize(
    "script_name",
    ["check-public-api.py", "check-cargo-modules-snapshot.py"],
)
def test_auxiliary_cargo_tools_share_the_checkout_namespace(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, script_name: str
) -> None:
    cache_root = tmp_path / "cache"
    monkeypatch.setenv("QUANTA_INDEX_CACHE_ROOT", str(cache_root))
    monkeypatch.setenv("CARGO_BUILD_BUILD_DIR", str(tmp_path / "foreign-intermediates"))
    monkeypatch.delenv("CARGO_TARGET_DIR", raising=False)
    monkeypatch.delenv("QUANTA_INDEX_BUILD_LANE", raising=False)
    lint_dir = REPO_ROOT / "tools" / "ci" / "lint"
    monkeypatch.syspath_prepend(str(lint_dir))
    cargo_env = runpy.run_path(str(lint_dir / script_name))["cargo_env"]
    checkout_id = hashlib.sha256(str(REPO_ROOT.resolve()).encode()).hexdigest()[:16]
    lane = "auxiliary-lane"
    env = cargo_env(lane)
    assert env["CARGO_TARGET_DIR"] == str(cache_root / "target" / checkout_id / lane)
    assert "CARGO_BUILD_BUILD_DIR" not in env


def test_preserve_opt_out_keeps_inherited_target_dir(tmp_path: Path) -> None:
    inherited = tmp_path / "custom-target"
    env = os.environ.copy()
    env["QUANTA_INDEX_BUILD_LOGGING"] = "0"
    env["QUANTA_INDEX_PRESERVE_CARGO_TARGET_DIR"] = "1"
    env["CARGO_TARGET_DIR"] = str(inherited)
    payload = _run_metadata("--lane", "release-bin-lane", env=env)
    assert str(payload["target_directory"]) == str(inherited)


@pytest.mark.parametrize(
    ("args", "inherited_lane"),
    [
        (("--lane", "../escaped"), None),
        ((), "../escaped"),
        (("--lane", ""), None),
        (("--lane", "UPPER-lane"), None),
    ],
)
def test_invalid_lane_is_rejected_before_cargo(
    tmp_path: Path, args: tuple[str, ...], inherited_lane: str | None
) -> None:
    env = os.environ.copy()
    env["QUANTA_INDEX_BUILD_LOGGING"] = "0"
    env["QUANTA_INDEX_CACHE_ROOT"] = str(tmp_path / "cache")
    if inherited_lane is None:
        env.pop("QUANTA_INDEX_BUILD_LANE", None)
    else:
        env["QUANTA_INDEX_BUILD_LANE"] = inherited_lane

    result = subprocess.run(
        [str(SCRIPT), *args, "metadata", "--format-version", "1", "--no-deps"],
        cwd=REPO_ROOT,
        env=env,
        capture_output=True,
        text=True,
    )

    assert result.returncode == 2
    assert "invalid cargo lane" in result.stderr
    assert not (tmp_path / "cache" / "escaped").exists()


@pytest.mark.parametrize("explicit_pin", [False, True])
@pytest.mark.parametrize(
    ("feature_args", "selected_packages", "expected_build_features"),
    [
        ((), "--workspace", ""),
        (("--all-features",), "--workspace", " --all-features"),
        (("--no-default-features",), "--workspace", " --no-default-features"),
        (
            ("-F", "quanta-index-searchd-harness/semantic-bench"),
            "--workspace",
            " -F quanta-index-searchd-harness/semantic-bench",
        ),
        (
            ("--features", "quanta-index-searchd-harness/semantic-bench"),
            "--workspace",
            " --features quanta-index-searchd-harness/semantic-bench",
        ),
        (
            ("--features=quanta-index-searchd-harness/semantic-bench",),
            "--workspace",
            " --features=quanta-index-searchd-harness/semantic-bench",
        ),
        (
            (
                "--features=quanta-index-searchd-runtime/native-test-fixtures,"
                "quanta-index-searchd-harness/semantic-bench",
            ),
            "--workspace",
            " --features=quanta-index-searchd-runtime/native-test-fixtures,"
            "quanta-index-searchd-harness/semantic-bench",
        ),
        (
            ("-Fquanta-index-searchd-harness/semantic-bench",),
            "--workspace",
            " -Fquanta-index-searchd-harness/semantic-bench",
        ),
        (
            (
                "-F",
                "quanta-index-searchd-harness/semantic-bench",
                "--features=quanta-index-searchd-runtime/native-test-fixtures",
            ),
            "--workspace",
            " -F quanta-index-searchd-harness/semantic-bench"
            " --features=quanta-index-searchd-runtime/native-test-fixtures",
        ),
        (
            (
                "--exclude",
                "quanta-index-searchd-runtime",
                "-F",
                "quanta-index-searchd-harness/semantic-bench",
            ),
            "-p quanta-index-searchd-runtime",
            "",
        ),
        (
            (
                "--exclude=quanta-index-searchd-runtime",
                "--features=quanta-index-searchd-harness/semantic-bench",
            ),
            "-p quanta-index-searchd-runtime",
            "",
        ),
        (
            ("--exclude", "quanta-index-searchd-runtime", "--all-features"),
            "-p quanta-index-searchd-runtime",
            "",
        ),
        (
            ("--exclude=quanta-index-searchd-runtime", "--no-default-features"),
            "-p quanta-index-searchd-runtime",
            "",
        ),
        (
            (
                "--exclude",
                "quanta-index-catalog",
                "-F",
                "quanta-index-searchd-harness/semantic-bench",
            ),
            "--workspace --exclude quanta-index-catalog",
            " -F quanta-index-searchd-harness/semantic-bench",
        ),
        (
            ("--exclude=quanta-index-catalog", "--no-default-features"),
            "--workspace --exclude=quanta-index-catalog",
            " --no-default-features",
        ),
        (
            ("--exclude", "quanta-index-catalog", "--offline"),
            "--workspace --exclude quanta-index-catalog",
            "",
        ),
        (
            ("--exclude=quanta-index-catalog", "--manifest-path", str(REPO_ROOT / "Cargo.toml")),
            "--workspace --exclude=quanta-index-catalog",
            "",
        ),
        (
            ("--", "--features", "quanta-index-searchd-harness/semantic-bench"),
            "--workspace",
            "",
        ),
        (("--", "--all-features"), "--workspace", ""),
    ],
)
def test_workspace_nextest_marks_only_its_own_searchd_pin(
    tmp_path: Path,
    explicit_pin: bool,
    feature_args: tuple[str, ...],
    selected_packages: str,
    expected_build_features: str,
) -> None:
    fake_bin = tmp_path / "bin"
    fake_bin.mkdir()
    log = tmp_path / "cargo.log"
    fake_cargo = fake_bin / "cargo"
    fake_cargo.write_text(
        "#!/bin/bash\n"
        "set -euo pipefail\n"
        "printf '%s|%s|%s\\n' \"${QUANTA_INDEX_SEARCHD_BIN:-}\" "
        '"${QIDX_CARGOW_AUTO_SEARCHD_PIN:-}" "$*" >> "$CARGO_CALL_LOG"\n'
        'if [[ "${1:-}" == tree ]]; then\n'
        '  if [[ "$*" == *"-p quanta-index-searchd-runtime"* || '
        '"${FAKE_RUNTIME_SELECTED:-1}" == 1 ]]; then\n'
        '    printf "quanta-index-searchd-runtime v0.1.0 (%s)\\n" "$PWD/crates/quanta-index-searchd-runtime"\n'
        "  else\n"
        '    printf "quanta-index-catalog v0.1.0 (%s)\\n" "$PWD/crates/quanta-index-catalog"\n'
        "  fi\n"
        "  exit 0\n"
        "fi\n"
        'if [[ "${1:-}" == build ]]; then\n'
        '  mkdir -p "$CARGO_TARGET_DIR/debug"\n'
        "  printf '#!/bin/sh\\nexit 0\\n' > \"$CARGO_TARGET_DIR/debug/quanta-index-searchd\"\n"
        '  chmod +x "$CARGO_TARGET_DIR/debug/quanta-index-searchd"\n'
        "  python3 - \"$CARGO_TARGET_DIR/debug/quanta-index-searchd\" <<'PY'\n"
        "import json\n"
        "import sys\n"
        "from pathlib import Path\n"
        "print(json.dumps({\n"
        "    'reason': 'compiler-artifact',\n"
        "    'manifest_path': str(Path.cwd() / 'crates/quanta-index-searchd-runtime/Cargo.toml'),\n"
        "    'target': {'name': 'quanta-index-searchd', 'kind': ['bin']},\n"
        "    'profile': {'test': False},\n"
        "    'executable': sys.argv[1],\n"
        "}))\n"
        "print(json.dumps({'reason': 'build-finished', 'success': True}))\n"
        "PY\n"
        "fi\n",
        encoding="utf-8",
    )
    fake_cargo.chmod(0o755)
    env = os.environ.copy()
    env["PATH"] = f"{fake_bin}:{env['PATH']}"
    env["CARGO_CALL_LOG"] = str(log)
    env["QUANTA_INDEX_BUILD_LOGGING"] = "0"
    env["QUANTA_INDEX_CACHE_ROOT"] = str(tmp_path / "cache")
    env["QUANTA_INDEX_SCCACHE"] = "0"
    env["FAKE_RUNTIME_SELECTED"] = "1" if selected_packages.startswith("--workspace") else "0"
    env.pop("QUANTA_INDEX_SEARCHD_BIN", None)
    env.pop("QIDX_CARGOW_AUTO_SEARCHD_PIN", None)
    if explicit_pin:
        env["QUANTA_INDEX_SEARCHD_BIN"] = str(tmp_path / "external-searchd")

    result = subprocess.run(
        [
            str(SCRIPT),
            "--lane",
            "test-workspace-lane",
            "nextest",
            "run",
            "--workspace",
            *feature_args,
        ],
        cwd=REPO_ROOT,
        env=env,
        capture_output=True,
        text=True,
    )

    assert result.returncode == 0, result.stderr
    calls = log.read_text(encoding="utf-8").splitlines()
    pin, marker, command = calls[-1].split("|", 2)
    if explicit_pin:
        assert len(calls) == 1
        assert pin == env["QUANTA_INDEX_SEARCHD_BIN"]
        assert marker == ""
    else:
        runner_args = (
            feature_args[: feature_args.index("--")] if "--" in feature_args else feature_args
        )
        has_exclude = any(arg.startswith("--exclude") for arg in runner_args)
        tree_calls = [call for call in calls if call.startswith("||tree ")]
        assert len(tree_calls) == (2 if has_exclude else 0)
        if has_exclude:
            assert " -p quanta-index-searchd-runtime" in tree_calls[0]
            assert " --workspace " in tree_calls[1]
            for arg in runner_args:
                if arg.startswith("--exclude"):
                    assert arg in tree_calls[1]
            if "--offline" in runner_args:
                assert all(" --offline " in call for call in tree_calls)
            if "--manifest-path" in runner_args:
                assert f" --manifest-path {REPO_ROOT / 'Cargo.toml'} " in tree_calls[1]
        build_call = calls[2] if has_exclude else calls[0]
        build_context = " --offline" if "--offline" in runner_args else ""
        if "--manifest-path" in runner_args:
            build_context += f" --manifest-path {REPO_ROOT / 'Cargo.toml'}"
        assert (
            build_call
            == f"||build {selected_packages} --bin quanta-index-searchd --locked"
            + build_context
            + " --profile test"
            + expected_build_features
            + " "
            "--message-format=json-render-diagnostics"
        )
        assert len(calls) == (4 if has_exclude else 2)
        pin_path = Path(pin)
        assert pin_path.name == "quanta-index-searchd"
        assert pin_path.parent.parent == (tmp_path / "cache").resolve()
        assert pin_path.parent.name.startswith(".cargow-searchd-pin.")
        assert not pin_path.parent.exists()
        assert marker == "1"
    assert command.startswith("nextest run --workspace ")
    assert " --tool-config-file " in command
    if feature_args:
        assert " ".join(feature_args) in command


def _source_env(env: dict[str, str], shell: str = "/bin/bash") -> list[str]:
    result = subprocess.run(
        [
            shell,
            "-c",
            'source "$1"; printf "%s\\n" "${RUSTC_WRAPPER:-}" "${SCCACHE_DIR:-}" '
            '"${SCCACHE_BASEDIRS:-}" "${SCCACHE_SERVER_PORT:-}"',
            "bash",
            str(ENV_SCRIPT),
        ],
        cwd=REPO_ROOT,
        env=env,
        check=True,
        capture_output=True,
        text=True,
    )
    return result.stdout.splitlines()


@pytest.mark.parametrize("shell", ["/bin/bash", "/bin/zsh"])
def test_local_env_uses_repo_isolated_sccache_when_available(tmp_path: Path, shell: str) -> None:
    if not Path(shell).exists():
        pytest.skip(f"shell unavailable: {shell}")
    fake_bin = tmp_path / "bin"
    fake_bin.mkdir()
    fake_sccache = fake_bin / "sccache"
    fake_sccache.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
    fake_sccache.chmod(0o755)
    env = os.environ.copy()
    env["PATH"] = f"{fake_bin}:/usr/bin:/bin"
    env["QUANTA_INDEX_CACHE_ROOT"] = str(tmp_path / "cache")
    env["RUSTC_WRAPPER"] = "/another/repo/bin/sccache"
    env["QUANTA_INDEX_REPO_ROOT"] = "/another/repo"
    env["SCCACHE_DIR"] = "/another/repo/cache"
    env["SCCACHE_BASEDIRS"] = "/another/repo"
    env["SCCACHE_SERVER_PORT"] = "40001"
    env.pop("CI", None)

    wrapper, cache_dir, base_dirs, port = _source_env(env, shell)

    assert wrapper == str(fake_sccache)
    assert cache_dir == str(tmp_path / "cache" / "sccache")
    assert base_dirs == str(REPO_ROOT)
    assert 40000 <= int(port) < 60000


def test_local_env_can_disable_sccache(tmp_path: Path) -> None:
    env = os.environ.copy()
    env["QUANTA_INDEX_CACHE_ROOT"] = str(tmp_path / "cache")
    env["QUANTA_INDEX_SCCACHE"] = "0"
    env["RUSTC_WRAPPER"] = "/another/repo/bin/sccache"
    env["SCCACHE_DIR"] = "/another/repo/cache"
    env["SCCACHE_BASEDIRS"] = "/another/repo"
    env["SCCACHE_SERVER_PORT"] = "40001"

    assert _source_env(env) == ["", "", "", ""]


def test_local_env_preserves_a_non_sccache_rustc_wrapper(tmp_path: Path) -> None:
    env = os.environ.copy()
    env["QUANTA_INDEX_CACHE_ROOT"] = str(tmp_path / "cache")
    env["RUSTC_WRAPPER"] = "/tools/custom-rustc-wrapper"
    env.pop("SCCACHE_DIR", None)
    env.pop("SCCACHE_BASEDIRS", None)
    env.pop("SCCACHE_SERVER_PORT", None)

    assert _source_env(env) == ["/tools/custom-rustc-wrapper", "", "", ""]


@pytest.mark.parametrize("shell", ["/bin/bash", "/bin/zsh"])
@pytest.mark.parametrize(
    "ci,jobs,expected",
    [
        (None, None, "4"),
        ("false", None, "4"),
        ("true", None, "UNSET"),
        (None, "2", "2"),
        (None, "-1", "-1"),
        (None, "", ""),
        ("true", "8", "8"),
    ],
)
def test_local_build_budget_preserves_explicit_and_ci_authority(
    tmp_path: Path, shell: str, ci: str | None, jobs: str | None, expected: str
) -> None:
    if not Path(shell).exists():
        pytest.skip(f"shell unavailable: {shell}")
    env = os.environ.copy()
    env["QUANTA_INDEX_CACHE_ROOT"] = str(tmp_path / "cache")
    env["QUANTA_INDEX_SCCACHE"] = "0"
    for key, value in (("CI", ci), ("CARGO_BUILD_JOBS", jobs)):
        if value is None:
            env.pop(key, None)
        else:
            env[key] = value
    result = subprocess.run(
        [
            shell,
            "-c",
            'set -eu; source "$1"; source "$1"; printf "%s" "${CARGO_BUILD_JOBS-UNSET}"',
            "budget-test",
            str(ENV_SCRIPT),
        ],
        cwd=REPO_ROOT,
        env=env,
        capture_output=True,
        text=True,
        check=True,
    )
    assert result.stdout == expected


def test_cargow_passes_budget_and_preserves_cli_and_failure(tmp_path: Path) -> None:
    fake_bin = tmp_path / "bin"
    fake_bin.mkdir()
    cargo = fake_bin / "cargo"
    cargo.write_text('#!/bin/bash\nprintf "%s|%s\\n" "${CARGO_BUILD_JOBS-UNSET}" "$*"\nexit 17\n')
    cargo.chmod(0o755)
    env = os.environ.copy()
    env.update(
        {
            "PATH": f"{fake_bin}:{env['PATH']}",
            "QUANTA_INDEX_CACHE_ROOT": str(tmp_path / "cache"),
            "QUANTA_INDEX_SCCACHE": "0",
            "QUANTA_INDEX_BUILD_LOGGING": "0",
        }
    )
    env.pop("CARGO_BUILD_JOBS", None)
    env.pop("CI", None)
    result = subprocess.run(
        [str(SCRIPT), "build", "--jobs", "2"],
        cwd=REPO_ROOT,
        env=env,
        capture_output=True,
        text=True,
    )
    assert result.stdout.strip() == "4|build --jobs 2"
    assert result.returncode == 17
