"""Check that an actual coverage run accounts for the pinned daemon process."""

import os
import re
import shutil
import subprocess
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
FRONT_DOOR = (
    "rust-toolchain.toml",
    "scripts/cargow",
    "scripts/quanta-index-env.sh",
    "scripts/rust-workspaces.sh",
    "tools/benchmark/producer_execution.py",
    "tools/ci/cargow_searchd_artifact.py",
    "tools/ci/proof_json.py",
    "tools/ci/resource_admission.py",
)


@pytest.mark.parametrize(
    "mode",
    [
        "cfg-coverage",
        "no-cfg-coverage",
        "only-private-daemon-object",
        "canonical-collection",
        "empty-selection",
    ],
)
def test_workspace_nextest_records_coverage_from_private_searchd_pin(tmp_path, mode):
    if any(shutil.which(tool) is None for tool in ("cargo", "cargo-llvm-cov", "cargo-nextest")):
        pytest.skip("requires Cargo, cargo-llvm-cov and cargo-nextest")

    coverage_cfg = mode != "no-cfg-coverage"
    exclude_runtime = mode == "only-private-daemon-object"
    canonical = mode == "canonical-collection"
    for relative in FRONT_DOOR:
        destination = tmp_path / relative
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(ROOT / relative, destination)
    (tmp_path / "Cargo.toml").write_text(
        '[workspace]\nresolver = "2"\nmembers = ["crates/quanta-index-searchd-runtime", "other"]\n'
    )
    (tmp_path / "Cargo.lock").write_text(
        "version = 4\n"
        '[[package]]\nname = "other"\nversion = "0.1.0"\n'
        '[[package]]\nname = "quanta-index-searchd-runtime"\nversion = "0.1.0"\n'
    )
    other = tmp_path / "other"
    (other / "src").mkdir(parents=True)
    (other / "Cargo.toml").write_text(
        '[package]\nname = "other"\nversion = "0.1.0"\nedition = "2021"\n'
    )
    (other / "src/lib.rs").touch()
    daemon = tmp_path / "crates/quanta-index-searchd-runtime"
    (daemon / "src").mkdir(parents=True)
    (daemon / "tests").mkdir()
    (daemon / "Cargo.toml").write_text(
        '[package]\nname = "quanta-index-searchd-runtime"\nversion = "0.1.0"\nedition = "2021"\n'
        '[[bin]]\nname = "quanta-index-searchd"\npath = "src/main.rs"\n'
        '[features]\ndefault = ["default-marker"]\ndefault-marker = []\n'
        '[lints.rust]\nunexpected_cfgs = { level = "warn", check-cfg = ["cfg(coverage)"] }\n'
    )
    (daemon / "src/main.rs").write_text(
        "fn main() {\n"
        f'    assert_eq!(cfg!(feature = "default-marker"), {str(exclude_runtime or canonical).lower()});\n'
        "    if cfg!(coverage) {\n"
        '        println!("coverage cfg enabled");\n'
        "    } else {\n"
        '        println!("coverage cfg disabled");\n'
        "    }\n"
        "}\n"
    )
    expected = "enabled" if coverage_cfg else "disabled"
    tests = (other if exclude_runtime else daemon) / "tests"
    tests.mkdir(exist_ok=True)
    (tests / "pin.rs").write_text(
        "#[test]\n"
        "fn run_private_pinned_daemon() {\n"
        '    let path = std::env::var_os("QUANTA_INDEX_SEARCHD_BIN").unwrap();\n'
        '    if let Some(cargo_bin) = option_env!("CARGO_BIN_EXE_quanta-index-searchd") {\n'
        "        assert_ne!(path, cargo_bin);\n"
        "    }\n"
        '    assert_eq!(std::env::var("QIDX_CARGOW_AUTO_SEARCHD_PIN").unwrap(), "1");\n'
        "    let output = std::process::Command::new(path).output().unwrap();\n"
        "    assert!(output.status.success());\n"
        f'    assert_eq!(output.stdout, b"coverage cfg {expected}\\n");\n'
        "}\n"
    )

    env = os.environ.copy()
    for key in (
        "CARGO_BUILD_TARGET",
        "CARGO_ENCODED_RUSTFLAGS",
        "CARGO_LLVM_COV_BUILD_DIR",
        "CARGO_LLVM_COV_TARGET_DIR",
        "CARGO_TARGET_DIR",
        "NEXTEST_PROFILE",
        "QIDX_CARGOW_AUTO_SEARCHD_PIN",
        "QUANTA_INDEX_PRESERVE_CARGO_TARGET_DIR",
        "QUANTA_INDEX_SEARCHD_BIN",
        "RUSTC_WRAPPER",
        "RUSTFLAGS",
    ):
        env.pop(key, None)
    env.update(
        CARGO_BUILD_JOBS="2",
        QUANTA_INDEX_CACHE_ROOT=str(tmp_path / "cache"),
        QUANTA_INDEX_RESOURCE_ADMISSION="1",
        QUANTA_INDEX_SCCACHE="0",
        QUANTA_INDEX_TARGET_GC="0",
    )
    if exclude_runtime:
        options = ["--exclude-from-test=quanta-index-searchd-runtime"]
    elif coverage_cfg:
        options = ["--exclude", "other"]
    else:
        options = ["--exclude-from-test=other", "--no-cfg-coverage"]
    if mode == "empty-selection":
        options += ["-E", "test(=does_not_exist)"]
    report = tmp_path / "coverage.lcov"
    if canonical:
        stale_pin = tmp_path / "stale-searchd"
        stale_pin.write_text("#!/bin/sh\nexit 90\n")
        stale_pin.chmod(0o755)
        env["QUANTA_INDEX_SEARCHD_BIN"] = str(stale_pin)
        command = [
            "bash",
            "-c",
            'source scripts/rust-workspaces.sh && rust_collect_workspace_coverage "$1" ./scripts/cargow',
            "collect-coverage",
            str(report),
        ]
    else:
        command = [
            "./scripts/cargow",
            "--lane",
            "test-coverage-lane",
            "llvm-cov",
            "nextest",
            "--workspace",
            "--no-default-features",
            "--locked",
            "--offline",
            "--no-tests",
            "fail",
            "--lcov",
            "--output-path",
            str(report),
            *options,
        ]
    result = subprocess.run(
        command,
        cwd=tmp_path,
        env=env,
        capture_output=True,
        text=True,
        timeout=120,
    )
    assert not list((tmp_path / "cache").glob(".cargow-searchd-pin.*"))
    if mode == "empty-selection":
        assert result.returncode == 4, result.stdout + result.stderr
        assert "no tests to run" in result.stderr.lower()
        assert not report.exists()
        return
    assert result.returncode == 0, result.stdout + result.stderr
    assert re.search(r"\b1 test run: 1 passed, 0 skipped\b", result.stderr), result.stderr
    daemon_record = next(
        record
        for record in report.read_text().split("end_of_record")
        if any(
            line.endswith("/src/main.rs") for line in record.splitlines() if line.startswith("SF:")
        )
    )
    count = {
        int(line[3:].split(",")[0]): int(line.split(",")[1])
        for line in daemon_record.splitlines()
        if line.startswith("DA:")
    }
    assert count[4 if coverage_cfg else 6] == 1
