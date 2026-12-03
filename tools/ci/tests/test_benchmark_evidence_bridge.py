"""Native-artifact to typed-evidence bridge: no fabricated rows, no silent drops."""

from __future__ import annotations

import importlib.util
import json
import sys
from importlib import import_module
from pathlib import Path

import pytest

REPO_ROOT = Path(__file__).resolve().parents[3]
BENCHMARK_DIR = REPO_ROOT / "tools" / "benchmark"
if str(BENCHMARK_DIR) not in sys.path:
    sys.path.insert(0, str(BENCHMARK_DIR))


def _bridge():
    # Reloading canonical names leaves sibling owners bound to stale classes.
    return import_module("evidence_bridge")


def _raw_files(root, entries):
    from evidence import write_raw_file

    return {path.name: write_raw_file(root / path.name, [content]) for path, content in entries}


def _artifact(rows: list[dict], schema_version: int = 2) -> dict:
    return {
        "schema_version": schema_version,
        "dimension": "dsl-warm",
        "mode": "warm",
        "concurrency": 1,
        "provenance": {"git_head": "a" * 40},
        "host": {
            "os": "macos",
            "arch": "aarch64",
            "cpu_count": 10,
            "mem_bytes": 1,
            "hostname_hash": "sha256:" + "0" * 64,
        },
        "resources": {"peak_rss_bytes": 1},
        "phases": {"build_ms": None, "update_ms": None, "gc_ms": None},
        "disk_amplification": None,
        "rows": rows,
        "detail": {},
    }


def _row(scenario: str, **overrides) -> dict:
    row = {
        "scenario_id": scenario,
        "route_family": "lexical",
        "syntax": "native",
        "result_shape": "candidates",
        "latency": {"p50_ms": 0.42, "p95_ms": 0.55, "p99_ms": 0.61, "samples": 200},
        "qps": None,
        "error_count": 0,
        "timeout_count": 0,
        "result_count": 3,
        "typed_error_code": None,
        "engine_touched": ["lexical"],
        "early_stop_reason": None,
    }
    row.update(overrides)
    return row


def test_latency_payload_preserves_rows_and_sums_failures() -> None:
    bridge = _bridge()
    payload = bridge.latency_payload_from_artifact(
        _artifact(
            [
                _row("a", error_count=2, timeout_count=1),
                _row("b", latency={"p50_ms": 1.0, "p95_ms": 1.0, "p99_ms": 1.0, "samples": 20}),
            ]
        )
    )
    assert payload["kind"] == "latency"
    assert [row["case_id"] for row in payload["rows"]] == ["a", "b"]
    assert payload["errors"] == 2
    assert payload["timeouts"] == 1
    assert payload["drops"] == 0
    assert payload["rows"][0]["unit"] == "ms"


@pytest.mark.parametrize(
    "percentiles",
    [
        (-0.1, 0.4, 0.5),
        (0.5, 0.4, 0.6),
        (0.4, 0.6, 0.5),
        (0.6, None, 0.5),
    ],
)
def test_bridge_refuses_impossible_latency_percentiles(percentiles) -> None:
    bridge = _bridge()
    p50, p95, p99 = percentiles
    row = _row("a", latency={"p50_ms": p50, "p95_ms": p95, "p99_ms": p99, "samples": 20})
    with pytest.raises(bridge.EvidenceError, match="non-negative|nondecreasing"):
        bridge.latency_payload_from_artifact(_artifact([row]))


def test_bridge_preserves_optional_latency_percentiles() -> None:
    bridge = _bridge()
    row = _row("a", latency={"p50_ms": 0, "p95_ms": None, "p99_ms": 0.5, "samples": 20})
    [converted] = bridge.latency_payload_from_artifact(_artifact([row]))["rows"]
    assert (converted["p50"], converted["p95"], converted["p99"]) == (0, None, 0.5)


def test_unmeasured_rows_keep_their_reason_and_no_percentile() -> None:
    bridge = _bridge()
    payload = bridge.latency_payload_from_artifact(
        _artifact([_row("a", latency=None, early_stop_reason="fixture-gap")])
    )
    row = payload["rows"][0]
    assert row["early_stop_reason"] == "fixture-gap"
    assert row["samples"] == 0
    assert row["p50"] is None and row["p95"] is None and row["p99"] is None


def test_artifact_without_rows_is_refused_not_fabricated() -> None:
    bridge = _bridge()
    with pytest.raises(bridge.EvidenceError, match="no measured rows"):
        bridge.latency_payload_from_artifact(_artifact([]))


def test_wrong_artifact_schema_is_refused() -> None:
    bridge = _bridge()
    with pytest.raises(bridge.EvidenceError, match="schema_version"):
        bridge.latency_payload_from_artifact(_artifact([_row("a")], schema_version=1))


@pytest.mark.parametrize(
    "field,value",
    [("error_count", None), ("error_count", False), ("timeout_count", "0"), ("scenario_id", None)],
)
def test_bridge_refuses_invalid_native_facts(field: str, value: object) -> None:
    bridge = _bridge()
    with pytest.raises(bridge.EvidenceError):
        bridge.latency_payload_from_artifact(_artifact([_row("a", **{field: value})]))


def test_bridge_refuses_missing_native_counter() -> None:
    bridge = _bridge()
    row = _row("a")
    del row["error_count"]
    with pytest.raises(bridge.EvidenceError):
        bridge.latency_payload_from_artifact(_artifact([row]))


def test_micro_payload_never_converts_instructions_to_latency() -> None:
    bridge = _bridge()
    wall = bridge.micro_payload_from_criterion(
        bench_id="pipeline", statistic="mean", value_ns=100.0, iterations=10, samples=10
    )
    assert (wall["unit"], wall["instrumentation"]) == ("ns", "wall")
    counted = bridge.micro_payload_from_criterion(
        bench_id="pipeline",
        statistic="mean",
        value_ns=100.0,
        iterations=10,
        samples=10,
        instrumentation="instructions",
    )
    assert (counted["unit"], counted["instrumentation"]) == ("instructions", "instructions")


def test_recorded_experiment_stays_diagnostic_only() -> None:
    bridge = _bridge()
    payload = bridge.recorded_experiment_payload(
        experiment_id="scan-vs-index",
        points=[{"label": "2000", "metric": "scan_ms", "unit": "ms", "value": 1.0}],
        source_digest="sha256:" + "ab" * 32,
    )
    assert payload["diagnostic_only"] is True


def test_host_identity_digest_tracks_the_host() -> None:
    bridge = _bridge()
    first = bridge.host_identity(
        policy="local-diagnostic",
        os_name="macos",
        arch="aarch64",
        cpu_count=10,
        hostname="host-a",
        lease_mode="shared",
        lease_samples=1,
    )
    second = bridge.host_identity(
        policy="local-diagnostic",
        os_name="macos",
        arch="aarch64",
        cpu_count=10,
        hostname="host-b",
        lease_mode="shared",
        lease_samples=1,
    )
    assert first["identity_digest"] != second["identity_digest"]
    assert first["hostname_hash"] != second["hostname_hash"]
    assert "host-a" not in json.dumps(first)


def system_artifacts(family: str) -> list[dict]:
    from tools.ci.tests.test_check_bench_artifacts import artifact

    if family == "freshness":
        native = artifact(family)
        transition = {
            key: 1.0
            for key in (
                "mutation_to_visible_ms",
                "receipt_to_visible_ms",
                "ingest_ms",
                "ingest_through_seal_ms",
                "seal_ms",
                "activation_ms",
                "first_query_ms",
            )
        }
        native["detail"].update(
            {
                "stale_hits": 0,
                "sample_count": 1,
                "samples": [
                    {
                        "base_build_ms": 2.0,
                        **{
                            name: {**transition, "generation": generation}
                            for name, generation in (("update", 2), ("delete", 3), ("rename", 4))
                        },
                    }
                ],
            }
        )
        return [native]
    if family == "open-loop":
        native = artifact(family)
        native["detail"]["points"] = [
            {
                "target_qps": 200,
                "offered": 200,
                "served": 180,
                "typed_errors": 2,
                "transport_errors": 3,
                "invalid_results": 1,
                "timeouts": 4,
                "dropped_queue_full": 5,
                "dropped_scheduler_late": 2,
                "dropped_deadline": 3,
                "offered_qps": 200.0,
                "achieved_qps": 180.0,
            }
        ]
        return [native]
    artifacts = [artifact(family, clients=clients) for clients in (1, 8, 32)]
    for clients, native in zip((1, 8, 32), artifacts, strict=True):
        native["provenance"]["config_digest"] = "sha256:" + f"{clients:064x}"
    return artifacts


@pytest.mark.parametrize(
    "family,kind", [("freshness", "freshness"), ("open-loop", "load"), ("concurrency", "load")]
)
def test_system_native_payload_preserves_measured_accounting(family: str, kind: str) -> None:
    bridge = _bridge()
    payload = bridge.native_payload_from_artifacts(system_artifacts(family), kind)
    if family == "freshness":
        assert len(payload["phases"]) == 22
        assert payload["stale_hits"] == 0 and payload["generation"] == "4"
    elif family == "open-loop":
        assert payload["errors"] == 6 and payload["generator_saturated"] is True
        assert payload["points"] == [
            {
                "label": "qps-200",
                "offered_rate": 200.0,
                "completed_rate": 180.0,
                "dropped": 10,
                "timeouts": 4,
            }
        ]
    else:
        assert payload["arrival"] == "closed_loop"
        assert len(payload["points"]) == 5  # One fast + two fast/slow, never duplicated across raw.
        assert all(point["offered_rate"] is None for point in payload["points"])


@pytest.mark.parametrize("value", [False, "1.0", None, float("nan")])
def test_micro_bridge_does_not_coerce_missing_or_invalid_measurements(value) -> None:
    bridge = _bridge()
    with pytest.raises(bridge.EvidenceError):
        bridge.micro_payload_from_criterion(
            bench_id="case", statistic="mean", value_ns=value, iterations=10, samples=10
        )


@pytest.mark.parametrize("mutation", ["missing", "bool", "lost", "duplicate"])
def test_open_loop_missing_or_forged_facts_are_refused(mutation: str) -> None:
    bridge = _bridge()
    artifacts = system_artifacts("open-loop")
    point = artifacts[0]["detail"]["points"][0]
    if mutation == "missing":
        del point["dropped_deadline"]
    elif mutation == "bool":
        point["timeouts"] = False
    elif mutation == "lost":
        point["offered"] += 1
    else:
        artifacts[0]["detail"]["points"].append(dict(point))
    with pytest.raises(bridge.EvidenceError):
        bridge.native_payload_from_artifacts(artifacts, "load")


@pytest.mark.parametrize(
    "family,kind", [("freshness", "freshness"), ("open-loop", "load"), ("concurrency", "load")]
)
def test_system_runs_replay_native_payload_in_fresh_process(
    tmp_path: Path, family: str, kind: str
) -> None:
    import subprocess

    bridge = _bridge()
    from evidence import sample_evidence

    artifacts = system_artifacts(family)
    if family == "open-loop":
        detail = artifacts[0]["detail"]
        detail.update({"arrival_model": "seeded_poisson", "duration_ms": 10_000})
        point = detail["points"][0]
        detail["points"] = [{**point, "target_qps": target} for target in (50, 100, 200, 400)]
    template = sample_evidence()
    template["source"]["revision"] = artifacts[0]["provenance"]["git_head"]
    captures = [
        (
            Path(f"summary-c{bridge.concurrency_clients_from_artifact(a)}.json")
            if family == "concurrency"
            else Path("summary.json"),
            json.dumps(a).encode(),
        )
        for a in artifacts
    ]
    promotion = bridge.promote_native_run(
        evidence_root=tmp_path / "evidence",
        run_id=f"{family}-native-replay",
        family=family,
        profile="quality-full" if family == "concurrency" else "systems",
        created_utc=template["created_utc"],
        raw_files=_raw_files(tmp_path / "prepared", captures),
        payload=bridge.native_payload_from_artifacts(artifacts, kind),
        **{
            key: template[key]
            for key in ("source", "build", "inputs", "host", "command", "boundary", "verdict")
        },
    )
    command = [
        sys.executable,
        str(BENCHMARK_DIR / "benchctl.py"),
        "replay",
        str(promotion["run_dir"]),
    ]
    completed = subprocess.run(command, capture_output=True, text=True, check=False)
    assert completed.returncode == 0, completed.stderr
    assert json.loads(completed.stdout)["raw_references"] == len(artifacts)
    # A well-sealed typed forgery is still rejected by independent raw replay.
    from evidence import digest_bytes, seal, to_canonical_json

    forged = promotion["evidence"]
    if kind == "freshness":
        forged["payload"]["stale_hits"] += 1
    else:
        forged["payload"]["errors"] += 1
    forged["output_digest"] = digest_bytes(json.dumps(forged["payload"], sort_keys=True).encode())
    forged["digest"] = None
    (promotion["run_dir"] / "evidence.json").write_text(to_canonical_json(seal(forged)))
    completed = subprocess.run(command, capture_output=True, text=True, check=False)
    assert completed.returncode == 2 and "typed payload differs" in completed.stderr


def test_promote_native_run_writes_an_immutable_verifiable_run(tmp_path: Path) -> None:
    bridge = _bridge()
    evidence_module = sys.modules["evidence"]
    artifact = _artifact([_row("lexical.keyword.native")])
    native_bytes = (json.dumps(artifact) + "\n").encode("utf-8")
    native_path = tmp_path / "warm-matrix.json"
    native_path.write_bytes(native_bytes)
    payload = bridge.latency_payload_from_artifact(artifact)
    promotion = bridge.promote_native_run(
        evidence_root=tmp_path / "root",
        run_id="dsl-warm-20260926T120000Z-deadbeef",
        family="dsl-warm",
        profile="dsl-authority",
        created_utc="2026-09-26T12:00:00Z",
        raw_files={native_path.name: evidence_module.RawFile.capture(native_path)},
        payload=payload,
        source={
            "revision": "a" * 40,
            "dirty": False,
            "dirty_paths_digest": None,
            "closure_profile": "benchmark-control-plane",
            "closure_digest": "sha256:" + "11" * 32,
        },
        build={
            "toolchain": "rustc 1.92.0",
            "target_triple": "aarch64-apple-darwin",
            "lockfile_digest": "sha256:" + "22" * 32,
            "profile": "bench",
            "flags": ["--locked"],
            "binaries": [],
        },
        inputs=[
            {
                "id": "workspace-fixture",
                "availability": "unavailable",
                "digest": None,
                "reason": "in-process deterministic fixture",
            }
        ],
        host=bridge.host_identity(
            policy="local-diagnostic",
            os_name="macos",
            arch="aarch64",
            cpu_count=10,
            hostname="host-a",
            lease_mode="shared",
            lease_samples=1,
        ),
        command={
            "argv": ["benchctl", "run", "dsl-authority"],
            "cwd": ".",
            "status": "completed",
            "exit_code": 0,
            "timeout_seconds": 1800,
            "wall_ms": 10,
        },
        boundary={
            "clock": "monotonic",
            "instrumentation": "none",
            "start_event": "producer_exec",
            "end_event": "artifact_written",
        },
        verdict={
            "scope": "diagnostic",
            "status": "not_run",
            "reason": "capture only; the comparator issues the regression verdict",
            "metrics": [],
        },
    )
    store = evidence_module.RunStore(tmp_path / "root")
    loaded = store.load(promotion["run_id"])
    assert loaded["digest"] == promotion["evidence"]["digest"]
    assert loaded["raw"][0]["sha256"] == evidence_module.digest_bytes(native_bytes)
    # A second identical capture is refused: run ids are immutable.
    with pytest.raises(evidence_module.EvidenceError, match="already exists"):
        bridge.promote_native_run(
            evidence_root=tmp_path / "root",
            run_id=promotion["run_id"],
            family="dsl-warm",
            profile="dsl-authority",
            created_utc="2026-09-26T12:00:00Z",
            raw_files={native_path.name: evidence_module.RawFile.capture(native_path)},
            payload=payload,
            source=loaded["source"],
            build=loaded["build"],
            inputs=loaded["inputs"],
            host=loaded["host"],
            command=loaded["command"],
            boundary=loaded["boundary"],
            verdict=loaded["verdict"],
        )


def test_failed_promotion_retains_its_raw_epoch(tmp_path):
    bridge = _bridge()
    from evidence import sample_evidence

    template = sample_evidence()
    root = tmp_path / "evidence"
    with pytest.raises(bridge.EvidenceError):
        bridge.promote_native_run(
            evidence_root=root,
            run_id="failed-epoch",
            family="dsl-warm",
            profile="dsl-authority",
            created_utc=template["created_utc"],
            raw_files=_raw_files(
                tmp_path / "prepared", [(Path("input.bin"), b"retained diagnostic bytes")]
            ),
            payload={"kind": "unknown"},
            **{
                key: template[key]
                for key in ("source", "build", "inputs", "host", "command", "boundary", "verdict")
            },
        )
    assert (
        root / ".staging/failed-epoch/raw/input.bin"
    ).read_bytes() == b"retained diagnostic bytes"
    assert not (root / "runs/failed-epoch").exists()
    assert not (root / "latest").exists()
    assert json.loads((root / ".staging/failed-epoch/failure.json").read_text()) == {
        "run_id": "failed-epoch",
        "status": "failed",
        "error_type": "EvidenceError",
    }


@pytest.mark.parametrize("bad", ["empty", "not-map", "bytes", "absolute", "nested", "dot", "nul"])
def test_native_file_inventory_refuses_invalid_inputs_before_staging(tmp_path, bad):
    bridge = _bridge()
    from evidence import sample_evidence, write_raw_file

    template = sample_evidence()
    source = write_raw_file(tmp_path / "source", [b"oracle"])
    names = {"absolute": "/outside", "nested": "a/b", "dot": "..", "nul": "a\x00b"}
    raw = (
        {}
        if bad == "empty"
        else []
        if bad == "not-map"
        else {"input": b"not a reference"}
        if bad == "bytes"
        else {names[bad]: source}
    )
    root = tmp_path / "evidence"
    with pytest.raises(bridge.EvidenceError):
        bridge.promote_native_run(
            evidence_root=root,
            run_id="invalid",
            family="dsl-warm",
            profile="dsl-authority",
            created_utc=template["created_utc"],
            raw_files=raw,
            payload=template["payload"],
            **{
                key: template[key]
                for key in ("source", "build", "inputs", "host", "command", "boundary", "verdict")
            },
        )
    assert not root.exists()


def test_native_file_inventory_preserves_declared_producer_order(tmp_path):
    bridge = _bridge()
    from evidence import sample_evidence, write_raw_file

    template = sample_evidence()
    source = write_raw_file(tmp_path / "source", [b"oracle"])
    result = bridge.promote_native_run(
        evidence_root=tmp_path / "store",
        run_id="sorted",
        family="dsl-warm",
        profile="dsl-authority",
        created_utc=template["created_utc"],
        raw_files={"z": source, "a": source},
        payload=template["payload"],
        **{
            key: template[key]
            for key in ("source", "build", "inputs", "host", "command", "boundary", "verdict")
        },
    )
    assert [row["path"] for row in result["evidence"]["raw"]] == ["raw/z", "raw/a"]


@pytest.mark.parametrize("recording_failure", [False, True])
def test_promotion_cancellation_keeps_primary_error_and_retains_raw(
    tmp_path, monkeypatch, recording_failure
):
    bridge = _bridge()
    from evidence import RunStore, StagingRun, sample_evidence, write_raw_file

    template = sample_evidence()
    source = write_raw_file(tmp_path / "source", [b"retained"])

    def cancel(_store, _staged):
        raise KeyboardInterrupt("owned cancellation")

    def disk_full(_stage, _error):
        raise OSError(28, "No space left for failure marker")

    monkeypatch.setattr(RunStore, "promote", cancel)
    if recording_failure:
        monkeypatch.setattr(StagingRun, "mark_failed", disk_full)
    expected = bridge.EvidenceError if recording_failure else KeyboardInterrupt
    root = tmp_path / "store"
    with pytest.raises(expected) as caught:
        bridge.promote_native_run(
            evidence_root=root,
            run_id="cancelled",
            family="dsl-warm",
            profile="dsl-authority",
            created_utc=template["created_utc"],
            raw_files={"input": source},
            payload=template["payload"],
            **{
                key: template[key]
                for key in ("source", "build", "inputs", "host", "command", "boundary", "verdict")
            },
        )
    if recording_failure:
        assert isinstance(caught.value.__cause__, KeyboardInterrupt)
        assert "failure recording also failed" in str(caught.value)
    else:
        assert (
            json.loads((root / ".staging/cancelled/failure.json").read_text())["error_type"]
            == "KeyboardInterrupt"
        )
    assert (root / ".staging/cancelled/raw/input").read_bytes() == b"retained"
    assert not (root / "runs/cancelled").exists()
    assert not (root / "latest").exists()


def _artifact_checker():
    spec = importlib.util.spec_from_file_location(
        "bench_artifacts_fixture",
        REPO_ROOT / "tools" / "ci" / "tests" / "test_check_bench_artifacts.py",
    )
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


def test_promoted_real_artifact_fixture_replays_through_the_artifact_oracle(
    tmp_path: Path,
) -> None:
    """Contract-level producer integration: promote a valid rail artifact and
    re-derive its verdict in a fresh `benchctl replay` process."""
    import subprocess

    bridge = _bridge()
    fixture = _artifact_checker()
    artifact = fixture.artifact("dsl-warm")
    native_bytes = (json.dumps(artifact) + "\n").encode("utf-8")
    native_path = tmp_path / "warm-matrix.json"
    native_path.write_bytes(native_bytes)
    payload = bridge.latency_payload_from_artifact(artifact)
    run_id = "dsl-warm-20260926T120000Z-abcdef01"
    promotion = bridge.promote_native_run(
        evidence_root=tmp_path / "root",
        run_id=run_id,
        family="dsl-warm",
        profile="dsl-authority",
        created_utc="2026-09-26T12:00:00Z",
        raw_files={native_path.name: import_module("evidence").RawFile.capture(native_path)},
        payload=payload,
        source={
            "revision": fixture.HEAD,
            "dirty": False,
            "dirty_paths_digest": None,
            "closure_profile": "benchmark-control-plane",
            "closure_digest": "sha256:" + "11" * 32,
        },
        build={
            "toolchain": "rustc 1.92.0",
            "target_triple": "aarch64-apple-darwin",
            "lockfile_digest": "sha256:" + "22" * 32,
            "profile": "bench",
            "flags": ["--locked"],
            "binaries": [],
        },
        inputs=[
            {
                "id": "workspace-fixture",
                "availability": "unavailable",
                "digest": None,
                "reason": "in-process deterministic fixture",
            }
        ],
        host=bridge.host_identity(
            policy="canonical-linux",
            os_name="linux",
            arch="x86_64",
            cpu_count=10,
            hostname="host-a",
            lease_mode="shared",
            lease_samples=1,
        ),
        command={
            "argv": ["benchctl", "run", "dsl-authority"],
            "cwd": ".",
            "status": "completed",
            "exit_code": 0,
            "timeout_seconds": 1800,
            "wall_ms": 10,
        },
        boundary={
            "clock": "monotonic",
            "instrumentation": "none",
            "start_event": "producer_exec",
            "end_event": "artifact_written",
        },
        verdict={
            "scope": "diagnostic",
            "status": "pass",
            "reason": None,
            "metrics": [],
        },
    )
    result = subprocess.run(
        [
            sys.executable,
            str(BENCHMARK_DIR / "benchctl.py"),
            "replay",
            str(promotion["run_dir"]),
        ],
        cwd=REPO_ROOT,
        check=False,
        capture_output=True,
        text=True,
    )
    assert result.returncode == 0, result.stderr
    receipt = json.loads(result.stdout)
    assert receipt["artifact_oracle"] == "pass"
    assert receipt["replay"] == "re_derived"
    assert receipt["run_id"] == run_id

    # Tampering with the captured raw evidence is refused by the same path.
    raw = promotion["run_dir"] / "raw" / "warm-matrix.json"
    raw.write_bytes(raw.read_bytes().replace(b'"samples": 500', b'"samples": 501'))
    tampered = subprocess.run(
        [
            sys.executable,
            str(BENCHMARK_DIR / "benchctl.py"),
            "replay",
            str(promotion["run_dir"]),
        ],
        cwd=REPO_ROOT,
        check=False,
        capture_output=True,
        text=True,
    )
    assert tampered.returncode == 2
    assert "digest mismatch" in tampered.stderr


def test_concurrency_bridge_refuses_partial_rows_even_with_good_detail() -> None:
    bridge = _bridge()
    artifacts = system_artifacts("concurrency")
    artifacts[1]["rows"] = [artifacts[1]["rows"][5]]
    with pytest.raises(bridge.EvidenceError, match="row inventory mismatch"):
        bridge.native_payload_from_artifacts(artifacts, "load")


def test_concurrency_bridge_refuses_detail_row_disagreement() -> None:
    bridge = _bridge()
    artifacts = system_artifacts("concurrency")
    artifacts[1]["rows"][0]["qps"] += 1
    with pytest.raises(bridge.EvidenceError, match="qps disagrees"):
        bridge.native_payload_from_artifacts(artifacts, "load")


def test_concurrency_bridge_refuses_explicit_failed_verdict() -> None:
    bridge = _bridge()
    artifacts = system_artifacts("concurrency")
    artifacts[1]["detail"]["passed"] = False
    with pytest.raises(bridge.EvidenceError, match="passed verdict is not true"):
        bridge.native_payload_from_artifacts(artifacts, "load")


def test_real_closure_digest_crosses_typed_evidence_boundary(tmp_path, monkeypatch):
    import subprocess

    bridge = _bridge()
    engine = bridge.source_closure_module()
    engine.PROFILES["bridge-synthetic"] = {"cargo_packages": (), "paths": ("normative.txt",)}
    repo = tmp_path / "repo"
    repo.mkdir()
    (repo / "normative.txt").write_text("fixed source\n")
    for argv in (
        ("init", "-q"),
        ("config", "user.name", "Bridge Test"),
        ("config", "user.email", "bridge@example.invalid"),
        ("add", "normative.txt"),
        ("commit", "-qm", "fixture"),
    ):
        subprocess.run(["git", "-C", str(repo), *argv], check=True, capture_output=True)
    monkeypatch.setattr(bridge, "source_closure_module", lambda: engine)
    manifest = engine.build_manifest(repo, "bridge-synthetic")
    source = bridge.source_identity(repo, "bridge-synthetic")
    assert source["closure_digest"] == "sha256:" + manifest["digest"]
    assert source["dirty"] is False
    evidence = bridge.source_closure_module()  # Same real engine remains the authority.
    evidence.validate_manifest_shape(manifest)
    from evidence import sample_evidence, seal, validate

    record = sample_evidence()
    record["source"] = source
    validate(seal(record))
