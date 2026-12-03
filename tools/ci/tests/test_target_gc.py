"""Focused tests for tools/ci/target_gc.py against a fake Cargo target tree."""

from __future__ import annotations

import errno
import fcntl
import hashlib
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import target_gc  # noqa: E402

pytestmark = pytest.mark.unit

ROOT = Path(__file__).resolve().parents[3]
HOUR = 3600.0
NOW = time.time()


def _age(path: Path, hours: float) -> None:
    stamp = NOW - hours * HOUR
    os.utime(path, (stamp, stamp), follow_symlinks=False)


def _make_lane(hash_dir: Path, name: str, *, hours: float) -> Path:
    lane = hash_dir / name
    debug = lane / "debug"
    for child in ("deps", ".fingerprint", "build", "incremental"):
        (debug / child).mkdir(parents=True, exist_ok=True)
    (debug / ".cargo-lock").touch()
    (debug / "deps" / "libfoo-0123456789abcdef.rlib").write_bytes(b"x" * 4096)
    for path in sorted(lane.rglob("*"), key=lambda p: len(p.parts), reverse=True):
        _age(path, hours)
    _age(lane, hours)
    return lane


def _exe(deps: Path, name: str, *, hours: float) -> Path:
    path = deps / name
    path.write_bytes(b"\x7fELF" + b"0" * 4096)
    path.chmod(0o755)
    _age(path, hours)
    dep_info = deps / f"{name}.d"
    dep_info.write_text("deps\n")
    _age(dep_info, hours)
    _age(deps, hours)
    return path


def _hash(path: Path) -> str:
    return hashlib.sha256(str(path).encode()).hexdigest()[:16]


@pytest.fixture
def tree(tmp_path: Path) -> dict[str, Path]:
    checkout = tmp_path / "checkout"
    checkout.mkdir()
    cache = tmp_path / "cache"
    live = cache / "target" / _hash(checkout)
    orphan = cache / "target" / "deadbeefdeadbeef"
    live.mkdir(parents=True)
    orphan.mkdir(parents=True)
    return {"checkout": checkout, "cache": cache, "live": live, "orphan": orphan}


def _policy(**overrides: object) -> target_gc.Policy:
    values: dict[str, object] = {
        "idle_seconds": 24 * HOUR,
        "artifact_seconds": 24 * HOUR,
        "protected_lanes": frozenset(target_gc.DEFAULT_PROTECTED_LANES),
    }
    values.update(overrides)
    return target_gc.Policy(**values)  # type: ignore[arg-type]


def _census(*commands: str):
    return lambda: target_gc.ProcessCensus(list(commands))


def _gc(tree: dict[str, Path], *, dry_run: bool = False, census=None, **policy: object):
    return target_gc.run_gc(
        tree["cache"],
        [str(tree["checkout"])],
        _policy(**policy),
        dry_run=dry_run,
        census=census or _census(),
        now=NOW,
    )


def _kinds(report: target_gc.Report) -> dict[str, list[str]]:
    kinds: dict[str, list[str]] = {}
    for action in report.actions:
        kinds.setdefault(str(action["kind"]), []).append(str(action["path"]))
    return kinds


def test_checkout_id_matches_env_script(tmp_path: Path) -> None:
    scripts = tmp_path / "repo" / "scripts"
    scripts.mkdir(parents=True)
    (scripts / "quanta-index-env.sh").write_text((ROOT / "scripts/quanta-index-env.sh").read_text())
    env = {k: v for k, v in os.environ.items() if k != "CARGO_TARGET_DIR"}
    env.update({"QUANTA_INDEX_CACHE_ROOT": str(tmp_path / "c"), "QUANTA_INDEX_SCCACHE": "0"})
    target = subprocess.run(
        [
            "/bin/bash",
            "-c",
            'source "$1"; printf %s "$CARGO_TARGET_DIR"',
            "bash",
            str(scripts / "quanta-index-env.sh"),
        ],
        env=env,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    repo = str(tmp_path / "repo")
    assert Path(target).parent.name in {
        target_gc.checkout_id(v) for v in target_gc.checkout_path_variants(repo)
    }


def test_idle_orphan_is_removed_but_live_checkout_dir_is_not(tree: dict[str, Path]) -> None:
    _make_lane(tree["orphan"], "dev-lane", hours=48)
    _age(tree["orphan"], 48)
    _make_lane(tree["live"], "shared", hours=48)
    report = _gc(tree)
    assert _kinds(report)["orphan"] == [str(tree["orphan"])]
    assert not tree["orphan"].exists()
    assert (tree["live"] / "shared").is_dir()


@pytest.mark.parametrize(
    ("busy", "reason"),
    [(None, None), ("process", "referenced by a running process"), ("lock", "cargo lock held")],
)
def test_orphan_with_trash_has_identical_preview_and_apply(
    tree: dict[str, Path], busy: str | None, reason: str | None
) -> None:
    orphan = tree["orphan"]
    lane = _make_lane(orphan, "dev-lane", hours=48)
    trash = orphan / f"{target_gc.TRASH_PREFIX}retired-lane-1-2"
    trash.mkdir()
    (trash / "artifact").write_bytes(b"x" * 4096)
    _age(orphan, 48)
    census = _census(f"{lane}/debug/deps/running-test") if busy == "process" else _census()

    with (lane / "debug" / ".cargo-lock").open() as lock:
        if busy == "lock":
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        preview = _gc(tree, dry_run=True, census=census)
        assert orphan.is_dir() and trash.is_dir()
        applied = _gc(tree, census=census)

    assert preview.actions == applied.actions
    assert _kinds(applied) == ({"trash": [str(trash)]} if busy else {"orphan": [str(orphan)]})
    if reason is not None:
        assert any(reason in str(item["reason"]) for item in applied.kept)
    assert not trash.exists()
    assert orphan.is_dir() is (busy is not None)


def test_recently_active_orphan_is_kept(tree: dict[str, Path]) -> None:
    _make_lane(tree["orphan"], "dev-lane", hours=48)
    (tree["orphan"] / "dev-lane" / target_gc.LANE_STAMP).touch()
    report = _gc(tree)
    assert "orphan" not in _kinds(report)
    assert tree["orphan"].is_dir()


def test_orphan_referenced_by_a_process_is_kept(tree: dict[str, Path]) -> None:
    _make_lane(tree["orphan"], "dev-lane", hours=48)
    _age(tree["orphan"], 48)
    busy = _census(f"{tree['orphan']}/dev-lane/debug/deps/t-0123456789abcdef --nocapture")
    report = _gc(tree, census=busy)
    assert "orphan" not in _kinds(report)
    assert tree["orphan"].is_dir()


def test_idle_lane_removed_protected_and_recent_lanes_kept(tree: dict[str, Path]) -> None:
    idle = _make_lane(tree["live"], "adhoc-lane", hours=30)
    recent = _make_lane(tree["live"], "fresh-lane", hours=2)
    protected = _make_lane(tree["live"], "test-workspace-lane", hours=500)
    extra = _make_lane(tree["live"], "mine-lane", hours=500)
    report = _gc(tree, protected_lanes=frozenset({*target_gc.DEFAULT_PROTECTED_LANES, "mine-lane"}))
    assert _kinds(report)["idle-lane"] == [str(idle)]
    assert not idle.exists()
    assert recent.is_dir() and protected.is_dir() and extra.is_dir()


@pytest.mark.parametrize(
    ("options", "current_lane", "removed"),
    [
        ([], None, False),
        (["--unprotect-idle-lane", "shared"], None, True),
        (["--unprotect-idle-lane", "shared", "--protect-lane", "shared"], None, False),
        (["--unprotect-idle-lane", "shared"], "shared", False),
    ],
)
def test_explicit_idle_lane_eviction_keeps_current_and_requested_protection(
    tree: dict[str, Path],
    monkeypatch: pytest.MonkeyPatch,
    options: list[str],
    current_lane: str | None,
    removed: bool,
) -> None:
    lane = _make_lane(tree["live"], "shared", hours=48)
    monkeypatch.setattr(target_gc, "git_worktrees", lambda _: ([str(tree["checkout"])], None))
    monkeypatch.delenv("QUANTA_INDEX_REPO_ROOT", raising=False)
    if current_lane is None:
        monkeypatch.delenv("QUANTA_INDEX_BUILD_LANE", raising=False)
    else:
        monkeypatch.setenv("QUANTA_INDEX_BUILD_LANE", current_lane)
    assert (
        target_gc.main(
            [
                "--cache-root",
                str(tree["cache"]),
                "--repo-root",
                str(tree["checkout"]),
                "--no-orphans",
                "--no-artifacts",
                "--no-incremental",
                *options,
            ]
        )
        == 0
    )
    assert lane.exists() is not removed


def test_explicit_idle_lane_eviction_cannot_remove_a_cargo_locked_lane(
    tree: dict[str, Path],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    lane = _make_lane(tree["live"], "shared", hours=48)
    monkeypatch.setattr(target_gc, "git_worktrees", lambda _: ([str(tree["checkout"])], None))
    monkeypatch.delenv("QUANTA_INDEX_BUILD_LANE", raising=False)
    with (lane / "debug" / ".cargo-lock").open("r+") as held:
        fcntl.flock(held.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        assert (
            target_gc.main(
                [
                    "--cache-root",
                    str(tree["cache"]),
                    "--repo-root",
                    str(tree["checkout"]),
                    "--no-orphans",
                    "--no-artifacts",
                    "--no-incremental",
                    "--unprotect-idle-lane",
                    "shared",
                ]
            )
            == 0
        )
        assert lane.is_dir()


def test_age_threshold_is_configurable(tree: dict[str, Path]) -> None:
    lane = _make_lane(tree["live"], "adhoc-lane", hours=30)
    report = _gc(tree, idle_seconds=48 * HOUR)
    assert "idle-lane" not in _kinds(report)
    assert lane.is_dir()


def test_last_used_stamp_counts_as_activity(tree: dict[str, Path]) -> None:
    lane = _make_lane(tree["live"], "adhoc-lane", hours=30)
    (lane / target_gc.LANE_STAMP).touch()
    _age(lane, 30)
    report = _gc(tree)
    assert "idle-lane" not in _kinds(report)


def test_locked_lane_is_kept(tree: dict[str, Path]) -> None:
    lane = _make_lane(tree["live"], "adhoc-lane", hours=30)
    with open(lane / "debug" / ".cargo-lock") as handle:
        fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
        report = _gc(tree)
    assert "idle-lane" not in _kinds(report)
    assert lane.is_dir()
    assert any("cargo lock held" in str(k["reason"]) for k in report.kept)


def test_unavailable_process_census_keeps_lanes(tree: dict[str, Path]) -> None:
    lane = _make_lane(tree["live"], "adhoc-lane", hours=30)
    report = _gc(tree, census=lambda: target_gc.ProcessCensus(None))
    assert "idle-lane" not in _kinds(report)
    assert lane.is_dir()


def test_dry_run_deletes_nothing(tree: dict[str, Path]) -> None:
    _make_lane(tree["orphan"], "dev-lane", hours=48)
    _age(tree["orphan"], 48)
    idle = _make_lane(tree["live"], "adhoc-lane", hours=30)
    shared = _make_lane(tree["live"], "shared", hours=1)
    deps = shared / "debug" / "deps"
    old = _exe(deps, "it-1111111111111111", hours=72)
    _exe(deps, "it-2222222222222222", hours=1)
    before = sorted(str(p) for p in tree["cache"].rglob("*"))
    report = _gc(tree, dry_run=True)
    assert sorted(str(p) for p in tree["cache"].rglob("*")) == before
    kinds = _kinds(report)
    assert str(tree["orphan"]) in kinds["orphan"]
    assert str(idle) in kinds["idle-lane"]
    assert str(old) in kinds["stale-deps"]
    assert report.to_json()["summary"]["reclaim_bytes"] > 0  # type: ignore[index]


def test_stale_deps_pruning_keeps_newest_per_stem(tree: dict[str, Path]) -> None:
    lane = _make_lane(tree["live"], "test-workspace-lane", hours=1)
    deps = lane / "debug" / "deps"
    old_a = _exe(deps, "core_tests-aaaaaaaaaaaaaaaa", hours=72)
    old_b = _exe(deps, "core_tests-bbbbbbbbbbbbbbbb", hours=48)
    newest = _exe(deps, "core_tests-cccccccccccccccc", hours=30)
    young = _exe(deps, "other-dddddddddddddddd", hours=2)
    young_old = _exe(deps, "other-eeeeeeeeeeeeeeee", hours=3)
    sole = _exe(deps, "single-ffffffffffffffff", hours=500)
    report = _gc(tree)
    removed = set(_kinds(report)["stale-deps"])
    assert removed == {str(old_a), f"{old_a}.d", str(old_b), f"{old_b}.d"}
    for path in (newest, young, young_old, sole, deps / "libfoo-0123456789abcdef.rlib"):
        assert path.exists()
    assert not old_a.exists() and not Path(f"{old_b}.d").exists()


def test_recently_executed_binary_is_not_stale(tree: dict[str, Path]) -> None:
    lane = _make_lane(tree["live"], "shared", hours=1)
    deps = lane / "debug" / "deps"
    ran = _exe(deps, "t-aaaaaaaaaaaaaaaa", hours=72)
    os.utime(ran, (NOW - HOUR, NOW - 72 * HOUR))  # atime recent: executed lately
    _exe(deps, "t-bbbbbbbbbbbbbbbb", hours=30)
    report = _gc(tree)
    assert str(ran) not in _kinds(report).get("stale-deps", [])
    assert ran.exists()


def test_stale_deps_skipped_while_lane_locked(tree: dict[str, Path]) -> None:
    lane = _make_lane(tree["live"], "shared", hours=1)
    deps = lane / "debug" / "deps"
    old = _exe(deps, "t-aaaaaaaaaaaaaaaa", hours=72)
    _exe(deps, "t-bbbbbbbbbbbbbbbb", hours=1)
    with open(lane / "debug" / ".cargo-lock") as handle:
        fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
        report = _gc(tree)
    assert "stale-deps" not in _kinds(report)
    assert old.exists()


def _incremental(lane: Path, name: str, *, hours: float) -> Path:
    directory = lane / "debug" / "incremental" / name
    session = directory / "s-session"
    session.mkdir(parents=True)
    (session / "obj.o").write_bytes(b"o" * 4096)
    for path in (session / "obj.o", session, directory):
        _age(path, hours)
    return directory


@pytest.mark.parametrize("dry_run", [False, True])
def test_stale_incremental_dirs_pruned(tree: dict[str, Path], dry_run: bool) -> None:
    lane = _make_lane(tree["live"], "shared", hours=1)
    # Rust 1.92 crate_path uses a fixed-width base36 u64 discriminator, not
    # Cargo's 16-hex executable suffix. These names also occur in the real cache.
    old = _incremental(lane, "quanta_index_kernel-0qtpo1ziige7r", hours=72)
    newest = _incremental(lane, "quanta_index_kernel-1liawxxxlurlf", hours=2)
    sole = _incremental(lane, "quanta_index_storage-2c83u90iwz9gi", hours=500)
    unknown = [
        _incremental(lane, "hex-aaaaaaaaaaaaaaaa", hours=500),
        _incremental(lane, "hex-bbbbbbbbbbbbbbbb", hours=400),
        _incremental(lane, "oversized-9zzzzzzzzzzzz", hours=500),
        _incremental(lane, "oversized-8zzzzzzzzzzzz", hours=400),
    ]
    report = _gc(tree, prune_incremental=False)
    assert "stale-incremental" not in _kinds(report)
    assert old.is_dir()
    report = _gc(tree, dry_run=dry_run)
    assert _kinds(report)["stale-incremental"] == [str(old)]
    assert old.exists() == dry_run
    for path in (newest, sole, *unknown):
        assert path.is_dir()


@pytest.mark.parametrize("dry_run", [False, True])
def test_incremental_only_scopes_actions_and_preserves_other_artifacts(
    tree: dict[str, Path], dry_run: bool
) -> None:
    lane = _make_lane(tree["live"], "test-workspace-lane", hours=1)
    other = _make_lane(tree["live"], "shared", hours=1)
    orphan = _make_lane(tree["orphan"], "orphan-lane", hours=72)
    old = _incremental(lane, "quanta_index_kernel-0qtpo1ziige7r", hours=72)
    newest = _incremental(lane, "quanta_index_kernel-1liawxxxlurlf", hours=1)
    other_old = _incremental(other, "quanta_index_kernel-0qtpo1ziige7r", hours=72)
    _incremental(other, "quanta_index_kernel-1liawxxxlurlf", hours=1)
    old_exe = _exe(lane / "debug" / "deps", "core_tests-aaaaaaaaaaaaaaaa", hours=72)
    _exe(lane / "debug" / "deps", "core_tests-bbbbbbbbbbbbbbbb", hours=1)
    report = _gc(
        tree,
        dry_run=dry_run,
        incremental_only_lane="test-workspace-lane",
        artifact_seconds=6 * HOUR,
    )
    assert _kinds(report) == {"stale-incremental": [str(old)]}
    assert old.exists() == dry_run
    assert newest.exists() and other_old.exists() and orphan.exists()
    assert old_exe.exists() and (lane / "debug" / "deps" / "libfoo-0123456789abcdef.rlib").exists()


def _deny_trash_removal(monkeypatch: pytest.MonkeyPatch, name_prefix: str) -> None:
    remove = shutil.rmtree

    def deny_selected(path: Path, *, ignore_errors: bool = False) -> None:
        if Path(path).name.startswith(name_prefix):
            if not ignore_errors:
                raise PermissionError(errno.EACCES, os.strerror(errno.EACCES), "obj.o")
            return
        remove(path, ignore_errors=ignore_errors)

    monkeypatch.setattr(shutil, "rmtree", deny_selected)


def test_incremental_only_reports_and_retries_failed_trash_deletion(
    tree: dict[str, Path],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    lane = _make_lane(tree["live"], "test-workspace-lane", hours=1)
    other = _make_lane(tree["live"], "shared", hours=1)
    old = _incremental(lane, "quanta_index_kernel-0qtpo1ziige7r", hours=72)
    newest = _incremental(lane, "quanta_index_kernel-1liawxxxlurlf", hours=1)
    prefix = f"{target_gc.TRASH_PREFIX}{old.name}-"
    outside = other / "debug" / "incremental" / f"{prefix}1-2"
    outside.mkdir()
    with monkeypatch.context() as blocked:
        _deny_trash_removal(blocked, prefix)
        failed = _gc(tree, incremental_only_lane="test-workspace-lane")
    [trash] = old.parent.glob(f"{prefix}*")
    assert not old.exists()
    assert (trash / "s-session" / "obj.o").is_file()
    assert not failed.actions
    assert len(failed.errors) == 1 and str(trash) in failed.errors[0]

    recovered = _gc(tree, incremental_only_lane="test-workspace-lane")
    assert not recovered.errors
    assert _kinds(recovered) == {"trash": [str(trash)]}
    assert not trash.exists()
    assert newest.exists() and outside.exists()


def test_sweep_reports_failed_trash_deletion_without_claiming_bytes(
    tree: dict[str, Path],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    trash = tree["live"] / f"{target_gc.TRASH_PREFIX}retired-lane-1-2"
    trash.mkdir()
    (trash / "obj.o").write_bytes(b"x" * 4096)
    _deny_trash_removal(monkeypatch, trash.name)

    report = _gc(tree)

    assert trash.is_dir()
    assert not report.actions
    assert len(report.errors) == 1 and str(trash) in report.errors[0]


@pytest.mark.parametrize("redirect", ["incremental", "checkout"])
def test_incremental_only_does_not_follow_symlinked_cache_directories(
    tree: dict[str, Path],
    tmp_path: Path,
    redirect: str,
) -> None:
    name = "test-workspace-lane"
    outside = _make_lane(tmp_path / "outside", name, hours=1)
    old = _incremental(outside, "core-0qtpo1ziige7r", hours=72)
    _incremental(outside, "core-1liawxxxlurlf", hours=1)
    trash = old.with_name(f"{target_gc.TRASH_PREFIX}{old.name}-1-2")
    trash.mkdir()
    if redirect == "checkout":
        tree["live"].rmdir()
        tree["live"].symlink_to(outside.parent, target_is_directory=True)
    else:
        lane = _make_lane(tree["live"], name, hours=1)
        incremental = lane / "debug" / "incremental"
        incremental.rmdir()
        incremental.symlink_to(old.parent, target_is_directory=True)

    report = _gc(tree, incremental_only_lane=name)

    assert not report.actions
    assert old.is_dir() and trash.is_dir()


def test_artifact_pruning_does_not_follow_symlinked_deps(
    tree: dict[str, Path],
    tmp_path: Path,
) -> None:
    lane = _make_lane(tree["live"], "shared", hours=1)
    outside = tmp_path / "outside-deps"
    outside.mkdir()
    old = _exe(outside, "test-aaaaaaaaaaaaaaaa", hours=72)
    _exe(outside, "test-bbbbbbbbbbbbbbbb", hours=1)
    deps = lane / "debug" / "deps"
    shutil.rmtree(deps)
    deps.symlink_to(outside, target_is_directory=True)

    report = _gc(tree)

    assert not report.actions
    assert old.is_file()


@pytest.mark.parametrize("guard", ["cargo-lock", "process"])
def test_incremental_only_skips_active_cargo_lane(tree: dict[str, Path], guard: str) -> None:
    lane = _make_lane(tree["live"], "test-workspace-lane", hours=1)
    old = _incremental(lane, "quanta_index_kernel-0qtpo1ziige7r", hours=72)
    _incremental(lane, "quanta_index_kernel-1liawxxxlurlf", hours=1)
    census = _census(f"rustc -C incremental={old}") if guard == "process" else _census()
    with open(lane / "debug" / ".cargo-lock") as handle:
        if guard == "cargo-lock":
            fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
        report = _gc(tree, incremental_only_lane="test-workspace-lane", census=census)
    assert not report.actions
    assert old.exists()
    assert report.kept


@pytest.mark.parametrize("guard", ["cargo-lock", "process", "unavailable", "new-process"])
def test_incremental_pruning_preserves_busy_or_unknown_lane(
    tree: dict[str, Path], guard: str
) -> None:
    lane = _make_lane(tree["live"], "shared", hours=1)
    old = _incremental(lane, "quanta_index_kernel-0qtpo1ziige7r", hours=72)
    _incremental(lane, "quanta_index_kernel-1liawxxxlurlf", hours=2)
    running = target_gc.ProcessCensus([f"rustc -C incremental={old}"])
    observations = iter((target_gc.ProcessCensus([]), running))

    def census() -> target_gc.ProcessCensus:
        if guard == "unavailable":
            return target_gc.ProcessCensus(None)
        if guard == "new-process":
            return next(observations)
        if guard == "process":
            return running
        return target_gc.ProcessCensus([])

    before = sorted(str(path) for path in lane.rglob("*"))
    with open(lane / "debug" / ".cargo-lock") as handle:
        if guard == "cargo-lock":
            fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
        report = _gc(tree, census=census, prune_orphans=False, prune_idle_lanes=False)
    assert "stale-incremental" not in _kinds(report)
    assert sorted(str(path) for path in lane.rglob("*")) == before
    assert report.kept


def test_incremental_discriminator_does_not_relax_executable_names(tree: dict[str, Path]) -> None:
    lane = _make_lane(tree["live"], "shared", hours=1)
    deps = lane / "debug" / "deps"
    old = _exe(deps, "core-0qtpo1ziige7r", hours=72)
    newest = _exe(deps, "core-1liawxxxlurlf", hours=30)
    report = _gc(tree)
    assert "stale-deps" not in _kinds(report)
    assert old.exists() and newest.exists()


def test_size_budget_evicts_oldest_unprotected_lanes(tree: dict[str, Path]) -> None:
    oldest = _make_lane(tree["live"], "a-lane", hours=10)
    middle = _make_lane(tree["live"], "b-lane", hours=5)
    newest = _make_lane(tree["live"], "c-lane", hours=3)
    shared = _make_lane(tree["live"], "shared", hours=20)
    for lane, hours in ((oldest, 10), (middle, 5), (newest, 3), (shared, 20)):
        (lane / "blob").write_bytes(b"b" * 1_000_000)
        _age(lane / "blob", hours)
        _age(lane, hours)
    per_lane = target_gc.tree_usage(oldest)[0]
    budget = int(per_lane * 2.5)
    report = _gc(tree, max_total_bytes=budget, prune_artifacts=False)
    assert _kinds(report)["budget-lane"] == [str(oldest), str(middle)]
    assert newest.is_dir() and shared.is_dir()


@pytest.mark.parametrize("artifact", ["deps", "incremental"])
def test_dry_run_budget_counts_pruned_files_in_evicted_lane_once(
    tree: dict[str, Path], artifact: str
) -> None:
    oldest = _make_lane(tree["live"], "a-lane", hours=48)
    middle = _make_lane(tree["live"], "b-lane", hours=12)
    shared = _make_lane(tree["live"], "shared", hours=8)
    if artifact == "deps":
        old = _exe(oldest / "debug" / "deps", "core_tests-aaaaaaaaaaaaaaaa", hours=96)
        _exe(oldest / "debug" / "deps", "core_tests-bbbbbbbbbbbbbbbb", hours=48)
    else:
        old = _incremental(oldest, "quanta_index_kernel-0qtpo1ziige7r", hours=96)
        _incremental(oldest, "quanta_index_kernel-1liawxxxlurlf", hours=48)
        _age(oldest / "debug" / "incremental", 48)
    budget = target_gc.tree_usage(shared)[0]
    target_root = tree["cache"] / "target"
    initial_bytes = target_gc.tree_usage(target_root)[0]

    preview = _gc(tree, dry_run=True, max_total_bytes=budget, prune_idle_lanes=False)
    assert old.exists() and oldest.is_dir() and middle.is_dir()
    applied = _gc(tree, max_total_bytes=budget, prune_idle_lanes=False)

    assert str(old) in _kinds(applied)[f"stale-{artifact}"]
    assert _kinds(applied)["budget-lane"] == [str(oldest), str(middle)]
    assert _kinds(preview)["budget-lane"] == [str(oldest), str(middle)]
    assert preview.actions == applied.actions
    assert preview.to_json()["summary"]["reclaim_bytes"] == initial_bytes - budget
    assert target_gc.tree_usage(target_root)[0] == budget


def test_trash_leftovers_are_swept(tree: dict[str, Path]) -> None:
    trash = tree["live"] / f"{target_gc.TRASH_PREFIX}old-lane-1-2"
    (trash / "debug").mkdir(parents=True)
    report = _gc(tree)
    assert _kinds(report)["trash"] == [str(trash)]
    assert not trash.exists()


def test_nested_retired_checkout_counts_once_in_budget_preview(tree: dict[str, Path]) -> None:
    target_root = tree["cache"] / "target"
    checkout_trash = target_root / f"{target_gc.TRASH_PREFIX}retired-checkout-1-2"
    lane_trash = checkout_trash / f"{target_gc.TRASH_PREFIX}retired-lane-1-2"
    lane_trash.mkdir(parents=True)
    (lane_trash / "obj.o").write_bytes(b"x" * 65536)
    evictable = _make_lane(tree["live"], "old-lane", hours=12)
    protected = _make_lane(tree["live"], "shared", hours=8)
    budget = target_gc.tree_usage(protected)[0]
    remaining = budget + target_gc.tree_usage(evictable)[0]

    preview = _gc(tree, dry_run=True, max_total_bytes=budget)

    assert lane_trash.is_dir() and evictable.is_dir()
    assert preview.total_before_bytes == remaining
    assert _kinds(preview)["trash"] == [str(checkout_trash)]
    assert _kinds(preview)["budget-lane"] == [str(evictable)]

    applied = _gc(tree, max_total_bytes=budget)

    assert preview.actions == applied.actions
    assert not preview.errors and not applied.errors
    assert not checkout_trash.exists() and not evictable.exists()
    assert target_gc.tree_usage(target_root)[0] == budget


def test_auto_mode_is_rate_limited_and_never_fails(tmp_path: Path) -> None:
    cache = tmp_path / "cache"
    state = cache / "target-gc"
    state.mkdir(parents=True)
    (state / "last-run").touch()
    lane = _make_lane(cache / "target" / "deadbeefdeadbeef", "x-lane", hours=48)
    _age(lane.parent, 48)
    assert target_gc.main(["--auto", "--cache-root", str(cache), "--repo-root", str(ROOT)]) == 0
    assert lane.is_dir()  # stamp is fresh: no run


def test_just_target_gc_preserves_a_cache_root_with_spaces(tmp_path: Path) -> None:
    cache = tmp_path / "external build cache"
    result = subprocess.run(
        ["just", "target-gc", "--cache-root", str(cache), "--dry-run", "--json"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
        timeout=30,
    )
    report = json.loads(result.stdout)
    assert report["cache_root"] == str(cache)
    assert report["dry_run"] is True


def _cargow_env(tmp_path: Path, **extra: str) -> dict[str, str]:
    binary = tmp_path / "bin"
    binary.mkdir(exist_ok=True)
    cargo = binary / "cargo"
    cargo.write_text(f"#!{sys.executable}\nraise SystemExit(7)\n")
    cargo.chmod(0o755)
    env = {
        k: v
        for k, v in os.environ.items()
        if k not in {"CI", "CARGO_TARGET_DIR", "QUANTA_INDEX_BUILD_LANE", "QUANTA_INDEX_TARGET_GC"}
    }
    env.update(
        {
            "PATH": f"{binary}:{Path(sys.executable).parent}:{env['PATH']}",
            "QUANTA_INDEX_CACHE_ROOT": str(tmp_path / "cache"),
            "QUANTA_INDEX_BUILD_LOGGING": "0",
            "QUANTA_INDEX_SCCACHE": "0",
            "QUANTA_INDEX_RESOURCE_ADMISSION": "0",
        }
    )
    env.update(extra)
    return env


def _wait_for(path: Path, timeout: float = 15.0) -> bool:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if path.exists() and path.stat().st_size > 0:
            return True
        time.sleep(0.05)
    return False


def test_cargow_marks_lane_and_starts_detached_gc_without_changing_status(tmp_path: Path) -> None:
    env = _cargow_env(tmp_path)
    result = subprocess.run(
        [str(ROOT / "scripts/cargow"), "--lane", "probe-lane", "check"],
        cwd=ROOT,
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
    )
    assert result.returncode == 7  # the leaf status survives the GC hook
    lane = tmp_path / "cache" / "target" / _hash(ROOT) / "probe-lane"
    assert (lane / target_gc.LANE_STAMP).is_file()
    assert _wait_for(tmp_path / "cache" / "target-gc" / "auto.log")
    assert (tmp_path / "cache" / "target-gc" / "last-run").is_file()


def test_cargow_gc_hook_can_be_disabled(tmp_path: Path) -> None:
    env = _cargow_env(tmp_path, QUANTA_INDEX_TARGET_GC="0")
    subprocess.run(
        [str(ROOT / "scripts/cargow"), "--lane", "probe-lane", "check"],
        cwd=ROOT,
        env=env,
        capture_output=True,
        timeout=30,
    )
    time.sleep(0.5)
    assert not (tmp_path / "cache" / "target-gc").exists()
