"""Contract tests for the fail-closed changed-line coverage gate."""

from __future__ import annotations

import hashlib
import importlib.util
import os
import shlex
import shutil
import subprocess
import sys
import time
from pathlib import Path

import pytest
import yaml

REPO_ROOT = Path(__file__).resolve().parents[3]
SCRIPT_PATH = REPO_ROOT / "tools" / "ci" / "lint" / "check-changed-line-coverage.py"


def _load_module():
    spec = importlib.util.spec_from_file_location("check_changed_line_coverage", SCRIPT_PATH)
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    sys.modules["check_changed_line_coverage"] = module
    spec.loader.exec_module(module)
    return module


def _write_lcov(path: Path, source: Path, hits: dict[int, int]) -> Path:
    lines = [f"SF:{source}"]
    lines.extend(f"DA:{line},{count}" for line, count in sorted(hits.items()))
    lines.append("end_of_record")
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return path


def test_relative_lcov_source_is_resolved_from_repo_root(tmp_path: Path, monkeypatch):
    module = _load_module()
    root = tmp_path / "repo"
    source = root / "crates/demo/src/lib.rs"
    source.parent.mkdir(parents=True)
    source.write_text("pub fn demo() {}\n", encoding="utf-8")
    lcov = root / "coverage.lcov"
    lcov.write_text("SF:crates/demo/src/lib.rs\nDA:1,1\nend_of_record\n", encoding="utf-8")
    outside = tmp_path / "outside"
    outside.mkdir()
    monkeypatch.chdir(outside)

    result = module.audit_changed_coverage(root, lcov, {("crates/demo/src/lib.rs", 1)}, 90.0)

    assert result.percent == 100.0
    assert result.violations == []


def test_external_lcov_sources_remain_excluded(tmp_path: Path):
    module = _load_module()
    root = tmp_path / "repo"
    root.mkdir()
    external = tmp_path / "outside.rs"
    external.write_text("pub fn outside() {}\n", encoding="utf-8")
    lcov = root / "coverage.lcov"
    for source in (str(external), "../outside.rs"):
        lcov.write_text(f"SF:{source}\nDA:1,1\nend_of_record\n", encoding="utf-8")
        assert module.parse_lcov(root, lcov) == {}


def test_changed_executable_lines_meeting_threshold_are_green(tmp_path: Path):
    module = _load_module()
    source = tmp_path / "crates" / "demo" / "src" / "lib.rs"
    source.parent.mkdir(parents=True)
    source.write_text("pub fn demo() {}\n", encoding="utf-8")
    lcov = _write_lcov(tmp_path / "coverage.lcov", source, {1: 3, 2: 1})

    result = module.audit_changed_coverage(
        tmp_path,
        lcov,
        {
            (source.relative_to(tmp_path).as_posix(), 1),
            (source.relative_to(tmp_path).as_posix(), 2),
        },
        90.0,
    )

    assert result.violations == []
    assert result.covered_lines == 2
    assert result.total_lines == 2


def test_uncovered_changed_line_fails_closed(tmp_path: Path):
    module = _load_module()
    source = tmp_path / "crates" / "demo" / "src" / "lib.rs"
    source.parent.mkdir(parents=True)
    source.write_text("pub fn demo() {}\n", encoding="utf-8")
    lcov = _write_lcov(tmp_path / "coverage.lcov", source, {1: 1, 2: 0})

    result = module.audit_changed_coverage(
        tmp_path,
        lcov,
        {
            (source.relative_to(tmp_path).as_posix(), 1),
            (source.relative_to(tmp_path).as_posix(), 2),
        },
        90.0,
    )

    assert result.covered_lines == 1
    assert result.total_lines == 2
    assert any("uncovered changed line" in item for item in result.violations)
    assert any("below required 90.00%" in item for item in result.violations)


def test_platform_coverage_combines_distinct_runner_paths(tmp_path: Path):
    module = _load_module()
    linux = tmp_path / "linux-worktree"
    darwin = tmp_path / "darwin-worktree"
    common = "crates/demo/src/lib.rs"
    portable = "crates/demo/src/portable.rs"
    manifest = darwin / "crates/demo/Cargo.toml"
    manifest.parent.mkdir(parents=True)
    manifest.touch()
    expected = {(common, 1), (portable, 2)}
    linux_lcov = _write_lcov(tmp_path / "linux.lcov", linux / common, {1: 1})
    darwin_lcov = _write_lcov(tmp_path / "darwin.lcov", darwin / portable, {2: 1})
    evidence = tmp_path / "linux.json"
    head, base = "a" * 40, "b" * 40
    module._write_linux_evidence(
        evidence, head, base, expected, module.parse_lcov(linux, linux_lcov)
    )

    assert str(linux) not in evidence.read_text()
    observed = module._read_linux_evidence(evidence, head, base, expected)
    assert module._supplement_manifests(darwin, observed, expected, 90) == [
        "crates/demo/Cargo.toml"
    ]
    # The Linux-only result must fail. A real DA hit from the Darwin report
    # covers the otherwise absent line without changing the denominator.
    assert module._audit_coverage(observed, expected, 90).violations
    module._merge_coverage(observed, module.parse_lcov(darwin, darwin_lcov))
    assert module._audit_coverage(observed, expected, 90).covered_lines == 2
    assert module._supplement_manifests(darwin, observed, expected, 90) == []


def test_linux_evidence_export_requires_executed_coverage(tmp_path, monkeypatch, capsys):
    module = _load_module()
    source = "crates/demo/src/lib.rs"
    head, base = "a" * 40, "b" * 40
    linux_lcov = _write_lcov(tmp_path / "linux.lcov", tmp_path / source, {1: 0})
    evidence = tmp_path / "linux.json"
    monkeypatch.setattr(module, "ROOT", tmp_path)
    monkeypatch.setattr(module, "_commit_id", lambda _root, rev: head if rev == "HEAD" else base)
    monkeypatch.setattr(module, "changed_production_lines", lambda _root, _base: {(source, 1)})
    monkeypatch.setattr(
        sys,
        "argv",
        [
            str(SCRIPT_PATH),
            "--base",
            base,
            "--lcov",
            str(linux_lcov),
            "--export-linux-evidence",
            str(evidence),
        ],
    )

    assert module.main() == 2
    assert "no repository execution evidence" in capsys.readouterr().err
    assert not evidence.exists()

    _write_lcov(linux_lcov, tmp_path / source, {1: 1})
    assert module.main() == 0
    assert module._read_linux_evidence(evidence, head, base, {(source, 1)}) == {source: {1: 1}}


def test_platform_evidence_rejects_another_revision_and_invalid_lines(tmp_path: Path):
    module = _load_module()
    evidence = tmp_path / "linux.json"
    source = "crates/demo/src/lib.rs"
    head, base = "a" * 40, "b" * 40
    changed = {(source, 1)}
    module._write_linux_evidence(evidence, head, base, changed, {source: {1: 1}})

    with pytest.raises(ValueError, match="does not match"):
        module._read_linux_evidence(evidence, "c" * 40, base, changed)
    with pytest.raises(ValueError, match="does not match"):
        module._read_linux_evidence(evidence, head, "c" * 40, changed)
    with pytest.raises(ValueError, match="invalid or duplicate"):
        module._read_linux_evidence(evidence, head, base, {(source, 2)})


@pytest.mark.parametrize("key, shadow", [("head", '"stale-head"'), ("observations", "[]")])
def test_linux_evidence_cannot_shadow_head_or_observations(tmp_path, key, shadow):
    module = _load_module()
    bundle = tmp_path / "linux.json"
    head, base = "a" * 40, "b" * 40
    source = "crates/demo/src/lib.rs"
    changed = {(source, 1)}
    module._write_linux_evidence(bundle, head, base, changed, {source: {1: 1}})
    original = bundle.read_text(encoding="utf-8")
    bundle.write_text(f'{{"{key}":{shadow},{original.removeprefix("{")}', encoding="utf-8")

    with pytest.raises(ValueError, match=f"duplicate proof JSON key: {key}"):
        module._read_linux_evidence(bundle, head, base, changed)


def test_threshold_allows_known_zero_hits_but_requires_evidence(tmp_path: Path):
    module = _load_module()
    source = tmp_path / "crates" / "demo" / "src" / "lib.rs"
    hits = {line: int(line != 10) for line in range(1, 11)}
    lcov = _write_lcov(tmp_path / "coverage.lcov", source, hits)
    changed = {(source.relative_to(tmp_path).as_posix(), line) for line in hits}

    result = module.audit_changed_coverage(tmp_path, lcov, changed, 90.0)
    assert result.percent == 90.0
    assert result.violations == []

    del hits[10]
    _write_lcov(lcov, source, hits)
    missing = module.audit_changed_coverage(tmp_path, lcov, changed, 90.0)
    assert missing.percent == 90.0
    assert any("changed line missing from LCOV" in violation for violation in missing.violations)


def test_changed_production_line_missing_from_lcov_fails_closed(tmp_path: Path):
    module = _load_module()
    source = tmp_path / "crates" / "demo" / "src" / "lib.rs"
    source.parent.mkdir(parents=True)
    source.write_text("pub fn demo() {}\n", encoding="utf-8")
    lcov = _write_lcov(tmp_path / "coverage.lcov", source, {1: 1})

    result = module.audit_changed_coverage(
        tmp_path, lcov, {(source.relative_to(tmp_path).as_posix(), 2)}, 90.0
    )

    assert any("missing from LCOV" in item for item in result.violations)


def test_lcov_combines_line_hits_from_distinct_workspaces(tmp_path: Path):
    module = _load_module()
    app = tmp_path / "crates/app/src/lib.rs"
    dependency = tmp_path / "shared/dependency/src/lib.rs"
    workspace = _write_lcov(tmp_path / "workspace.lcov", app, {1: 1})
    with workspace.open("a") as stream:
        stream.write(f"SF:{dependency}\nDA:2,0\nend_of_record\n")
    standalone = _write_lcov(tmp_path / "standalone.lcov", dependency, {2: 1, 3: 1})
    required = {
        ("crates/app/src/lib.rs", 1),
        ("shared/dependency/src/lib.rs", 2),
        ("shared/dependency/src/lib.rs", 3),
    }
    assert module.audit_changed_coverage(tmp_path, workspace, required, 100.0).violations
    result = module.audit_changed_coverage(
        tmp_path, workspace, required, 100.0, additional_lcov_paths=[standalone]
    )
    assert result.covered_lines == result.total_lines == 3
    assert result.violations == []


def test_no_changed_production_lines_is_explicitly_not_a_coverage_claim(tmp_path: Path):
    module = _load_module()
    lcov = tmp_path / "coverage.lcov"
    lcov.write_text("", encoding="utf-8")

    result = module.audit_changed_coverage(tmp_path, lcov, set(), 90.0)

    assert result.violations == []
    assert result.total_lines == 0


def test_duplicate_lcov_line_and_partial_record_are_refused(tmp_path: Path):
    import pytest

    module = _load_module()
    source = tmp_path / "crates" / "demo" / "src" / "lib.rs"
    source.parent.mkdir(parents=True)
    source.write_text("pub fn demo() {}\n", encoding="utf-8")
    lcov = tmp_path / "coverage.lcov"
    lcov.write_text(f"SF:{source}\nDA:1,0\nDA:1,1\nend_of_record\n", encoding="utf-8")
    with pytest.raises(ValueError, match="duplicate LCOV DA"):
        module.parse_lcov(tmp_path, lcov)
    lcov.write_text(f"SF:{source}\nDA:1,1\n", encoding="utf-8")
    with pytest.raises(ValueError, match="lacks end_of_record"):
        module.parse_lcov(tmp_path, lcov)


@pytest.mark.parametrize(
    "source_root, filename, mark_binary",
    [
        ("crates/demo/src", "lib.rs", False),
        ("crates/demo/src", "한글.rs", False),
        ("crates/demo/src", "tab\tfile.rs", False),
        ("crates/demo/src", 'quote"file.rs', False),
        ("crates/demo/src", "space file.rs", False),
        ("crates/demo/src", "lib.rs", True),
        ("shared/quanta-installed-artifact-trust/src", "lib.rs", False),
        ("shared/quanta-explicit-fd-process/src", "lib.rs", False),
        ("benchmarks/retrieval/src", "lib.rs", False),
    ],
)
def test_actual_git_diff_preserves_every_changed_production_path(
    tmp_path: Path, source_root: str, filename: str, mark_binary: bool
):
    module = _load_module()

    def git(*args):
        return subprocess.run(
            ["git", *args], cwd=tmp_path, check=True, capture_output=True, text=True
        ).stdout.strip()

    git("init", "-q")
    git("config", "user.name", "Coverage oracle")
    git("config", "user.email", "coverage@example.invalid")
    git("config", "diff.noprefix", "true")
    path = tmp_path / source_root / filename
    path.parent.mkdir(parents=True)
    path.write_text("pub fn demo() {}\n")
    test_source = path.parent.parent / "tests" / "integration.rs"
    test_source.parent.mkdir()
    test_source.write_text("fn integration() {}\n")
    if mark_binary:
        (tmp_path / ".gitattributes").write_text("*.rs -diff\n", encoding="utf-8")
    git("add", ".")
    git("commit", "-qm", "base")
    base = git("rev-parse", "HEAD")
    path.write_text('pub fn demo() { panic!("new uncovered behavior"); }\n')
    test_source.write_text("fn integration() { unreachable!(); }\n")
    git("add", ".")
    git("commit", "-qm", "candidate")
    changed = module.changed_production_lines(tmp_path, base)
    assert changed == {(path.relative_to(tmp_path).as_posix(), 1)}
    lcov = _write_lcov(tmp_path / "coverage.lcov", path, {1: 0})
    verdict = module.audit_changed_coverage(tmp_path, lcov, changed, 90.0)
    assert verdict.total_lines == 1
    assert verdict.violations
    lcov.write_text("", encoding="utf-8")
    verdict = module.audit_changed_coverage(tmp_path, lcov, changed, 90.0)
    assert verdict.violations == [
        f"changed source missing from LCOV: {path.relative_to(tmp_path).as_posix()}",
        "changed-line coverage 0.00% is below required 90.00%",
    ]


def test_comment_only_commit_has_no_executable_changed_lines(tmp_path: Path):
    module = _load_module()

    def git(*args):
        return subprocess.run(
            ["git", *args], cwd=tmp_path, check=True, capture_output=True, text=True
        ).stdout.strip()

    git("init", "-q")
    git("config", "user.name", "Coverage oracle")
    git("config", "user.email", "coverage@example.invalid")
    source = tmp_path / "crates/demo/src/lib.rs"
    source.parent.mkdir(parents=True)
    source.write_text("pub fn demo() -> u32 { 1 }\n")
    git("add", ".")
    git("commit", "-qm", "base")
    base = git("rev-parse", "HEAD")
    source.write_text("/// New docs.\n\n// New comment.\npub fn demo() -> u32 { 1 }\n")
    git("add", ".")
    git("commit", "-qm", "comment only")
    source.write_text("pub fn dirty_uncommitted() -> u32 { 2 }\n")

    assert module.changed_production_lines(tmp_path, base) == set()


def test_changed_lines_read_the_original_base_object(tmp_path: Path):
    module = _load_module()

    def git(*args):
        return subprocess.run(
            ["git", *args], cwd=tmp_path, check=True, capture_output=True, text=True
        ).stdout.strip()

    git("init", "-q")
    git("config", "user.name", "Coverage oracle")
    git("config", "user.email", "coverage@example.invalid")
    relative = "crates/demo/src/lib.rs"
    source = tmp_path / relative
    source.parent.mkdir(parents=True)
    source.write_text("pub fn demo() -> u32 { 1 }\n")
    git("add", ".")
    git("commit", "-qm", "base")
    base = git("rev-parse", "HEAD")
    source.write_text("pub fn demo() -> u32 { 2 }\n")
    git("commit", "-qam", "candidate")
    replacement = git("commit-tree", git("write-tree"), "-m", "replacement base")
    git("replace", base, replacement)
    assert git("diff", f"{base}...HEAD") == ""

    assert module.changed_production_lines(tmp_path, base) == {(relative, 1)}


@pytest.mark.parametrize("configured_renames", ["true", "false"])
def test_rename_detection_preserves_the_production_scope(tmp_path: Path, configured_renames: str):
    module = _load_module()

    def git(*args):
        return subprocess.run(
            ["git", *args], cwd=tmp_path, check=True, capture_output=True, text=True
        ).stdout.strip()

    git("init", "-q")
    git("config", "user.name", "Coverage oracle")
    git("config", "user.email", "coverage@example.invalid")
    git("config", "diff.renames", configured_renames)
    package = tmp_path / "shared/demo"
    test_source = package / "tests/helper.rs"
    test_source.parent.mkdir(parents=True)
    test_source.write_text("pub fn promoted() -> u32 { 77 }\n")
    existing = package / "src/nested/existing.rs"
    existing.parent.mkdir(parents=True)
    existing.write_text("pub fn existing() -> u32 { 155 }\n")
    git("add", ".")
    git("commit", "-qm", "base")
    base = git("rev-parse", "HEAD")

    promoted = existing.with_name("promoted.rs")
    git("mv", str(test_source), str(promoted))
    git("mv", str(existing), str(existing.with_name("renamed.rs")))
    git("commit", "-qm", "promote test helper and rename production file")

    changed = module.changed_production_lines(tmp_path, base)
    assert changed == {(promoted.relative_to(tmp_path).as_posix(), 1)}


def test_patch_body_cannot_replace_the_destination_path(tmp_path: Path):
    module = _load_module()

    def git(*args):
        return subprocess.run(
            ["git", *args], cwd=tmp_path, check=True, capture_output=True, text=True
        ).stdout.strip()

    git("init", "-q")
    git("config", "user.name", "Coverage oracle")
    git("config", "user.email", "coverage@example.invalid")
    relative = "crates/demo/src/lib.rs"
    path = tmp_path / relative
    path.parent.mkdir(parents=True)
    path.write_text('pub const DATA: &str = r#"\n"#;\n\npub fn changed() -> u32 { 1 }\n')
    git("add", ".")
    git("commit", "-qm", "base")
    base = git("rev-parse", "HEAD")
    path.write_text(
        'pub const DATA: &str = r#"\n++ b/elsewhere.rs\n"#;\n\npub fn changed() -> u32 { 2 }\n'
    )
    git("commit", "-qam", "candidate")

    assert module.changed_production_lines(tmp_path, base) == {(relative, 2), (relative, 5)}


def test_rust_syntax_excludes_only_proven_test_scope_and_trivia():
    module = _load_module()
    source = """/// New docs.
use std::fmt;
pub struct Data { field: u32 }
#[cfg(test)]
mod tests { fn hidden() { panic!() } }
#[cfg(all(test, feature = "x"))]
fn test_only() { panic!() }
#[cfg(any(test, all(test, feature = "x")))]
fn also_test_only() { panic!() }
#[cfg(any(test, feature = "x"))]
fn mixed() { panic!() }
#[cfg(not(test))]
fn non_test() { panic!() }
pub fn live() -> u32 { 1 } // Inline comment.
"""
    lines = source.splitlines()
    selected = module._eligible_changed_rust_lines(
        source.encode(),
        set(range(1, len(lines) + 1)),
        "crates/demo/src/lib.rs",
        set(range(1, len(lines) + 1)),
    )
    assert {lines[number - 1] for number in selected} == {
        '#[cfg(any(test, feature = "x"))]',
        "fn mixed() { panic!() }",
        "#[cfg(not(test))]",
        "fn non_test() { panic!() }",
        "pub fn live() -> u32 { 1 } // Inline comment.",
    }


def test_malformed_rust_is_not_classified_as_trivia():
    module = _load_module()
    with pytest.raises(ValueError, match="cannot classify changed Rust source"):
        module._eligible_changed_rust_lines(b"pub fn broken( {", {1}, "crates/demo/src/lib.rs", {1})


def test_punctuation_inside_multiline_literal_is_still_eligible():
    module = _load_module()
    source = b'pub const DATA: &str = r#"\n{}\n"#;\n'
    assert module._eligible_changed_rust_lines(source, {2}, "crates/demo/src/lib.rs", {2}) == {2}


def test_new_test_scope_is_excluded_but_new_guard_on_existing_code_is_not():
    module = _load_module()
    source = b"#[cfg(test)]\npub fn former_production() { panic!() }\n"
    path = "crates/demo/src/lib.rs"
    assert module._eligible_changed_rust_lines(source, {1}, path, {1}) == {1}
    assert module._eligible_changed_rust_lines(source, {1, 2}, path, {1, 2}) == set()
    assert module._eligible_changed_rust_lines(source, {2}, path, {2}) == set()


@pytest.mark.parametrize(
    "mutation",
    [
        None,
        "before-build",
        "hidden-edit",
        "during-build",
        "head-moved",
        "replacement-commit",
        "base-moved",
        "missing-base",
    ],
)
def test_coverage_recipe_binds_lcov_to_committed_source(tmp_path, mutation):
    just = shutil.which("just")
    if just is None:
        pytest.skip("Just is needed to exercise the changed coverage recipe")

    checkout = tmp_path / "checkout"
    checkout.mkdir()

    def git(*args):
        return subprocess.run(
            ["git", *args], cwd=checkout, check=True, capture_output=True, text=True
        ).stdout.strip()

    git("init", "-q")
    git("config", "user.name", "Coverage fixture")
    git("config", "user.email", "coverage@example.invalid")
    source = checkout / "crates/demo/src/lib.rs"
    source.parent.mkdir(parents=True)
    source.write_text("pub fn demo() -> u32 { 1 }\n")
    standalone = checkout / "shared/quanta-explicit-fd-process/src/lib.rs"
    standalone.parent.mkdir(parents=True)
    standalone.write_text("pub fn dependency() -> u32 { 4 }\n")
    for package in (
        "shared/quanta-state-root-quota",
        "crates/quanta-index-sqlite-unix-syscall",
        "crates/quanta-index-sqlite-fd-ledger",
    ):
        library = checkout / package / "src/lib.rs"
        library.parent.mkdir(parents=True)
        library.write_text("pub fn unchanged() {}\n")
    checker = checkout / "tools/ci/lint" / SCRIPT_PATH.name
    checker.parent.mkdir(parents=True)
    shutil.copyfile(SCRIPT_PATH, checker)
    shutil.copyfile(REPO_ROOT / "tools/ci/proof_json.py", checker.parent.parent / "proof_json.py")
    shutil.copyfile(REPO_ROOT / ".gitignore", checkout / ".gitignore")
    workspace_inventory = checkout / "scripts/rust-workspaces.sh"
    workspace_inventory.parent.mkdir()
    shutil.copyfile(REPO_ROOT / "scripts/rust-workspaces.sh", workspace_inventory)
    shutil.copyfile(
        REPO_ROOT / "scripts/quanta-index-env.sh", checkout / "scripts/quanta-index-env.sh"
    )
    git("add", ".")
    git("commit", "-qm", "base")
    base = git("rev-parse", "HEAD")
    if mutation == "base-moved":
        git("branch", "coverage-base", base)
        base = "coverage-base"
    elif mutation == "missing-base":
        base = "absent-coverage-base"
    source.write_text("pub fn demo() -> u32 { 2 }\n")
    standalone.write_text("pub fn dependency() -> u32 { 5 }\n")
    git("commit", "-qam", "candidate")

    if mutation in ("before-build", "hidden-edit"):
        source.write_text("pub fn demo() -> u32 { 3 }\n")
    if mutation == "hidden-edit":
        git("update-index", "--assume-unchanged", str(source.relative_to(checkout)))
        assert git("status", "--porcelain") == ""
    if mutation == "replacement-commit":
        candidate = git("rev-parse", "HEAD")
        source.write_text("pub fn demo() -> u32 { 3 }\n")
        git("add", str(source.relative_to(checkout)))
        replacement = git("commit-tree", git("write-tree"), "-p", base, "-m", "replacement")
        git("replace", candidate, replacement)
        assert git("rev-parse", "HEAD") == candidate
        assert git("status", "--porcelain") == ""
    build_marker = tmp_path / "built"
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    # Replay an LLVM-shaped artifact with one hit on the same filename and
    # line for both candidate bodies. Only the recipe knows which bytes ran.
    cargo = bin_dir / "coverage-producer"
    cargo.write_text(
        "#!/bin/sh\n"
        "set -eu\n"
        "manifest=Cargo.toml\n"
        'while [ "$#" -gt 0 ]; do\n'
        '    case "$1" in\n'
        "        --manifest-path) manifest=$2; shift ;;\n"
        "        --target) target=$2; shift ;;\n"
        "        --cargo-profile) profile=$2; shift ;;\n"
        "        --all-features) all_features=1 ;;\n"
        "        --no-default-ignore-filename-regex) include_all=1 ;;\n"
        "        --output-path) report=$2; shift ;;\n"
        "    esac\n"
        "    shift\n"
        "done\n"
        'test "${include_all:-0}" = 1\n'
        'if [ "$manifest" = Cargo.toml ]; then\n'
        '    test "$target" = aarch64-apple-darwin && test "$profile" = test\n'
        '    test "$all_features" = 1 && test "$QIDX_CARGOW_AUTO_SEARCHD_PIN" = 1\n'
        '    test "$CARGO_LLVM_COV_TARGET_DIR" = "$CARGO_TARGET_DIR/llvm-cov-target"\n'
        '    test "$QUANTA_INDEX_SEARCHD_BIN" = "$CARGO_LLVM_COV_TARGET_DIR/$target/debug/quanta-index-searchd"\n'
        "else\n"
        '    test "$QUANTA_INDEX_SEARCHD_BIN" = stale-searchd\n'
        "fi\n"
        'printf "%s\\n" "$manifest" >> "$BUILD_MARKER"\n'
        'case "$manifest" in\n'
        "    Cargo.toml) source=crates/demo/src/lib.rs ;;\n"
        "    *) source=${manifest%/Cargo.toml}/src/lib.rs ;;\n"
        "esac\n"
        'test -f "$source"\n'
        "hits=1\n"
        'if [ "$MUTATION" = base-moved ] && [ "$manifest" = Cargo.toml ]; then\n'
        "    git update-ref refs/heads/coverage-base HEAD\n"
        "    hits=0\n"
        "fi\n"
        'printf "SF:%s/%s\\nDA:1,%s\\nend_of_record\\n" "$PWD" "$source" "$hits" > "$report"\n'
        'if [ "$MUTATION" = during-build ] || [ "$MUTATION" = head-moved ]; then\n'
        '    printf "%s\\n" "pub fn demo() -> u32 { 3 }" > crates/demo/src/lib.rs\n'
        "fi\n"
        'if [ "$MUTATION" = head-moved ]; then git commit -qam "another candidate"; fi\n'
    )
    uv = bin_dir / "uv"
    uv.write_text(f'#!/bin/sh\nset -eu\nshift 5\nexec {shlex.quote(sys.executable)} "$@"\n')
    legacy = bin_dir / "old-searchd"
    legacy.write_text("#!/bin/sh\nexit 99\n")
    rustc = bin_dir / "rustc"
    rustc.write_text("#!/bin/sh\ntest \"$1\" = -vV || exit 2\necho 'host: aarch64-apple-darwin'\n")
    for tool in (cargo, uv, legacy, rustc):
        tool.chmod(0o755)
    result = subprocess.run(
        [
            just,
            "--justfile",
            str(REPO_ROOT / "Justfile"),
            "--working-directory",
            str(checkout),
            "--set",
            "cargo",
            str(cargo),
            "rust-coverage-changed",
            base,
        ],
        env={
            **os.environ,
            "PATH": f"{bin_dir}{os.pathsep}{os.environ['PATH']}",
            "BUILD_MARKER": str(build_marker),
            "MUTATION": mutation or "",
            "QUANTA_INDEX_CACHE_ROOT": str(tmp_path / "cache"),
            "QUANTA_INDEX_PRESERVE_CARGO_TARGET_DIR": "0",
            "QUANTA_INDEX_SEARCHD_BIN": "stale-searchd",
            "QUANTA_INDEX_LEGACY_SEARCHD_BIN": str(legacy),
            "QUANTA_INDEX_LEGACY_SEARCHD_SHA256": hashlib.sha256(legacy.read_bytes()).hexdigest(),
        },
        check=False,
        capture_output=True,
        text=True,
    )
    if mutation is None:
        assert result.returncode == 0, result.stderr
        assert "2/2 (100.00%)" in result.stdout
        assert build_marker.read_text().splitlines() == [
            "Cargo.toml",
            "shared/quanta-explicit-fd-process/Cargo.toml",
            "shared/quanta-state-root-quota/Cargo.toml",
            "crates/quanta-index-sqlite-unix-syscall/Cargo.toml",
            "crates/quanta-index-sqlite-fd-ledger/Cargo.toml",
        ]
    elif mutation == "base-moved":
        assert git("rev-parse", "coverage-base") == git("rev-parse", "HEAD")
        assert result.returncode == 1, result.stdout + result.stderr
        assert "1/2 (50.00%)" in result.stdout
        assert "uncovered changed line: crates/demo/src/lib.rs:1" in result.stderr
    elif mutation == "missing-base":
        assert result.returncode == 2, result.stdout + result.stderr
        assert "cannot resolve coverage revision" in result.stderr
        assert not build_marker.exists()
    else:
        assert result.returncode == 2, result.stdout + result.stderr
        assert "coverage requires unchanged committed source" in result.stderr
        if mutation in ("before-build", "hidden-edit", "replacement-commit"):
            assert not build_marker.exists()
        else:
            assert build_marker.read_text().splitlines() == ["Cargo.toml"]


def test_github_coverage_steps_collect_canonical_workspaces_and_fail_closed(tmp_path: Path):
    """Execute the checked-in GitHub producer and gate with fixture-only Cargo."""
    workflow = yaml.safe_load(
        (REPO_ROOT / ".github/workflows/correctness.yml").read_text(encoding="utf-8")
    )
    steps = workflow["jobs"]["rust-changed-line-coverage"]["steps"]
    producer = next(
        step["run"]
        for step in steps
        if step.get("name") == "Produce production Rust LCOV with nextest"
    )
    gate = next(
        step["run"]
        for step in steps
        if step.get("name") == "Verify changed production Rust line coverage"
    )

    checkout = tmp_path / "checkout"
    checkout.mkdir()
    expected_manifests = [
        "shared/quanta-explicit-fd-process/Cargo.toml",
        "shared/quanta-state-root-quota/Cargo.toml",
        "crates/quanta-index-sqlite-unix-syscall/Cargo.toml",
        "crates/quanta-index-sqlite-fd-ledger/Cargo.toml",
    ]
    for name in ("rust-workspaces.sh", "quanta-index-env.sh"):
        target = checkout / "scripts" / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(REPO_ROOT / "scripts" / name, target)
    for source, destination in (
        (SCRIPT_PATH, checkout / "tools/ci/lint/check-changed-line-coverage.py"),
        (REPO_ROOT / "tools/ci/proof_json.py", checkout / "tools/ci/proof_json.py"),
    ):
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, destination)
    paths = [
        "crates/demo/src/lib.rs",
        *[name.removesuffix("Cargo.toml") + "src/lib.rs" for name in expected_manifests],
    ]
    for source in paths:
        target = checkout / source
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text("pub fn changed() -> u32 { 1 }\n", encoding="utf-8")
    for manifest in expected_manifests:
        target = checkout / manifest
        target.write_text('[package]\nname = "fixture"\nversion = "0.1.0"\n', encoding="utf-8")
    (checkout / "Cargo.toml").write_text("[workspace]\nmembers = []\n", encoding="utf-8")

    cargo = checkout / "scripts/cargow"
    cargo.write_text(
        "#!/bin/bash\nset -euo pipefail\n"
        'printf "%s\\n" "$*" >> "$FIXTURE_CARGO_CALLS"\n'
        "manifest=Cargo.toml\nreport=\n"
        "while (($#)); do\n"
        '  case "$1" in\n'
        "    --manifest-path) manifest=$2; shift ;;\n"
        "    --output-path) report=$2; shift ;;\n"
        "  esac\n"
        "  shift\n"
        "done\n"
        '[[ -n "$report" ]]\n'
        'if [[ "$manifest" == "${FIXTURE_OMIT_MANIFEST:-}" ]]; then exit 0; fi\n'
        'if [[ "$manifest" == "${FIXTURE_EMPTY_MANIFEST:-}" ]]; then : > "$report"; exit 0; fi\n'
        'if [[ "$manifest" == Cargo.toml ]]; then\n'
        "  source=crates/demo/src/lib.rs\n"
        "else\n"
        "  source=${manifest%/Cargo.toml}/src/lib.rs\n"
        "fi\n"
        'printf "SF:%s/%s\\nDA:1,%s\\nend_of_record\\n" \\\n'
        '  "$PWD" "$source" "${FIXTURE_REPORT_HITS:-1}" > "$report"\n'
        'if [[ "$manifest" == "${FIXTURE_FAIL_MANIFEST:-}" ]]; then exit 7; fi\n',
        encoding="utf-8",
    )
    cargo.chmod(0o755)
    tool_bin = tmp_path / "bin"
    tool_bin.mkdir()
    uv = tool_bin / "uv"
    uv.write_text(
        f'#!/bin/sh\nset -eu\nshift 5\nexec {shlex.quote(sys.executable)} "$@"\n',
        encoding="utf-8",
    )
    rustc = tool_bin / "rustc"
    rustc.write_text(
        '#!/bin/sh\ntest "$1" = -vV || exit 2\necho "host: x86_64-unknown-linux-gnu"\n',
        encoding="utf-8",
    )
    uv.chmod(0o755)
    rustc.chmod(0o755)
    move = tool_bin / "mv"
    move.write_text(
        "#!/bin/sh\n"
        'case "${3##*/}:${4##*/}" in\n'
        "    shared-quanta-explicit-fd-process.lcov:*|*:.quanta-lcov-current)\n"
        '        if [ "${FIXTURE_FAIL_PUBLICATION:-0}" = 1 ]; then exit 23; fi\n'
        '        if [ -n "${FIXTURE_PUBLICATION_GATE:-}" ]; then\n'
        '            : > "$FIXTURE_PUBLICATION_GATE.ready"\n'
        '            while [ ! -f "$FIXTURE_PUBLICATION_GATE.release" ]; do sleep 0.02; done\n'
        "        fi ;;\n"
        "esac\n"
        'exec /bin/mv "$@"\n',
        encoding="utf-8",
    )
    move.chmod(0o755)

    def git(*args: str) -> str:
        return subprocess.run(
            ["git", *args], cwd=checkout, check=True, capture_output=True, text=True
        ).stdout.strip()

    git("init", "-q")
    git("config", "user.name", "Coverage fixture")
    git("config", "user.email", "coverage@example.invalid")
    git("add", ".")
    git("commit", "-qm", "base")
    base = git("rev-parse", "HEAD")
    for source in paths:
        (checkout / source).write_text("pub fn changed() -> u32 { 2 }\n", encoding="utf-8")
    git("commit", "-qam", "candidate")

    runner_temp = tmp_path / "runner"
    runner_temp.mkdir()
    github_env = tmp_path / "github-env"
    calls = tmp_path / "cargo-calls"
    env = {
        **os.environ,
        "PATH": f"{tool_bin}{os.pathsep}{os.environ['PATH']}",
        "RUNNER_TEMP": str(runner_temp),
        "GITHUB_ENV": str(github_env),
        "FIXTURE_CARGO_CALLS": str(calls),
        "QUANTA_INDEX_CACHE_ROOT": str(tmp_path / "cache"),
        "QUANTA_INDEX_SCCACHE": "0",
        "PYTHONDONTWRITEBYTECODE": "1",
        "CI": "true",
    }

    def step(script: str, environment: dict[str, str]) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            ["bash", "-c", script],
            cwd=checkout,
            env=environment,
            capture_output=True,
            text=True,
            check=False,
        )

    produced = step(producer, env)
    assert produced.returncode == 0, produced.stderr
    report_dir = Path(github_env.read_text(encoding="utf-8").splitlines()[-1].split("=", 1)[1])
    report_names = [
        "workspace.lcov",
        *[
            name.removesuffix("/Cargo.toml").replace("/", "-") + ".lcov"
            for name in expected_manifests
        ],
    ]
    assert sorted(path.name for path in report_dir.glob("*.lcov")) == sorted(report_names)
    observed = calls.read_text(encoding="utf-8").splitlines()
    assert len(observed) == 5
    assert " --workspace " in f" {observed[0]} "
    assert "--no-tests fail" in observed[0]
    for command, manifest in zip(observed[1:], expected_manifests, strict=True):
        assert f"--manifest-path {manifest}" in command
        assert "--no-tests fail" in command

    gate_script = gate.replace("${{ github.event.pull_request.base.sha }}", base)
    gate_env = env | {"QIDX_COVERAGE_REPORT_DIR": str(report_dir)}
    checked = step(gate_script, gate_env)
    assert checked.returncode == 0, checked.stdout + checked.stderr
    assert "5/5 (100.00%)" in checked.stdout

    local_collect = (
        "set -euo pipefail\n"
        "source scripts/rust-workspaces.sh\n"
        'if rust_collect_coverage "$FIXTURE_REPORT_DIR" ./scripts/cargow; then exit 0; '
        'else exit "$?"; fi\n'
    )

    def selected_reports(root: Path) -> list[Path]:
        selected = step(
            'source scripts/rust-workspaces.sh\nrust_production_coverage_reports "$FIXTURE_REPORT_DIR"',
            env | {"FIXTURE_REPORT_DIR": str(root)},
        )
        assert selected.returncode == 0, selected.stdout + selected.stderr
        reports = [Path(name) for name in selected.stdout.splitlines()]
        assert [path.name for path in reports] == report_names
        assert len({path.parent for path in reports}) == 1
        return reports

    def contents(reports: list[Path]) -> dict[str, bytes]:
        return {path.name: path.read_bytes() for path in reports}

    report_root = report_dir.parent
    original = selected_reports(report_root)
    assert original == [report_dir / name for name in report_names]
    before = contents(original)
    recollect_env = env | {"FIXTURE_REPORT_DIR": str(report_root), "FIXTURE_REPORT_HITS": "7"}
    for failure in ("FIXTURE_OMIT_MANIFEST", "FIXTURE_EMPTY_MANIFEST"):
        incomplete = step(local_collect, recollect_env | {failure: expected_manifests[-1]})
        assert incomplete.returncode == 2, incomplete.stdout + incomplete.stderr
        assert "missing or empty production Rust LCOV" in incomplete.stderr
        assert selected_reports(report_root) == original
        assert contents(original) == before

    failed = step(local_collect, recollect_env | {"FIXTURE_FAIL_MANIFEST": expected_manifests[-1]})
    assert failed.returncode == 7, failed.stdout + failed.stderr
    assert selected_reports(report_root) == original
    assert contents(original) == before

    # Existing flat sets remain selectable until a complete new set is published.
    legacy_root = tmp_path / "legacy-coverage"
    legacy_root.mkdir()
    for name, data in before.items():
        (legacy_root / name).write_bytes(data)
    legacy_reports = selected_reports(legacy_root)
    assert legacy_reports == [legacy_root / name for name in report_names]
    legacy_gate = step(gate_script, env | {"QIDX_COVERAGE_REPORT_DIR": str(legacy_root)})
    assert legacy_gate.returncode == 0, legacy_gate.stdout + legacy_gate.stderr

    for root, expected in ((report_root, original), (legacy_root, legacy_reports)):
        failed_publication = step(
            local_collect,
            recollect_env | {"FIXTURE_REPORT_DIR": str(root), "FIXTURE_FAIL_PUBLICATION": "1"},
        )
        assert failed_publication.returncode == 23, (
            failed_publication.stdout + failed_publication.stderr
        )
        assert selected_reports(root) == expected
        assert contents(expected) == before
    assert list(report_root.glob(".quanta-lcov.*")) == [report_dir]
    assert not list(legacy_root.glob(".quanta-lcov.*"))

    def with_hits(hits: int) -> dict[str, bytes]:
        return {
            name: data.replace(b"DA:1,1", f"DA:1,{hits}".encode()) for name, data in before.items()
        }

    refreshed = step(local_collect, recollect_env | {"FIXTURE_REPORT_DIR": str(legacy_root)})
    assert refreshed.returncode == 0, refreshed.stdout + refreshed.stderr
    assert contents(selected_reports(legacy_root)) == with_hits(7)
    assert contents(legacy_reports) == before

    # A reader gets concrete paths, so a concurrent publication cannot switch
    # report generations between reads. Pause one publisher before its rename.
    barrier = tmp_path / "publish"
    with subprocess.Popen(
        ["bash", "-c", local_collect],
        cwd=checkout,
        env=recollect_env | {"FIXTURE_PUBLICATION_GATE": str(barrier)},
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    ) as paused:
        try:
            deadline = time.monotonic() + 10
            ready = barrier.with_suffix(".ready")
            while not ready.exists() and paused.poll() is None and time.monotonic() < deadline:
                time.sleep(0.02)
            assert ready.exists(), "publisher did not reach the rename"
            assert selected_reports(report_root) == original
            newer = step(local_collect, recollect_env | {"FIXTURE_REPORT_HITS": "9"})
            assert newer.returncode == 0, newer.stdout + newer.stderr
            intervening = selected_reports(report_root)
            assert contents(intervening) == with_hits(9)
        finally:
            barrier.with_suffix(".release").touch()
            stdout, stderr = paused.communicate(timeout=10)
        assert paused.returncode == 0, stdout + stderr
    assert contents(selected_reports(report_root)) == with_hits(7)
    assert contents(intervening) == with_hits(9)
    assert contents(original) == before
    assert step(gate_script, gate_env).returncode == 0  # GitHub retained its original set.

    # A broken selected generation must not fall back to intact legacy reports.
    selected_reports(legacy_root)[-1].unlink()
    missing_gate = step(gate_script, env | {"QIDX_COVERAGE_REPORT_DIR": str(legacy_root)})
    assert missing_gate.returncode == 2
    assert "missing or empty production Rust LCOV" in missing_gate.stderr
    assert contents(legacy_reports) == before

    omitted = step(producer, env | {"FIXTURE_OMIT_MANIFEST": expected_manifests[-1]})
    assert omitted.returncode == 2
    assert "missing or empty production Rust LCOV" in omitted.stderr
    assert github_env.read_text(encoding="utf-8").splitlines() == [
        f"QIDX_COVERAGE_REPORT_DIR={report_dir}"
    ]
