"""Independent refusal controls for the optional lifecycle cost profile."""

from __future__ import annotations

import hashlib
import json
import os
from copy import deepcopy
from pathlib import Path

import pytest

from tools.benchmark.evidence import RawFile
from tools.benchmark.retrieval.causal_cost_profile import (
    _native_child_trace,
    _native_stderr_summary,
    parse_trace,
    replay,
    validate_native_product_artifacts,
    validate_product_artifacts,
)
from tools.benchmark.retrieval.causal_cost_timeline import parse as parse_timeline
from tools.benchmark.retrieval.conditional_proof import canonical

SOURCE = "a" * 40
# Fixed Rust Native wire gold. Keep independent from the Python validator's
# accepted phase/field sets so a producer or validator omission fails here.
NATIVE_PHASE_GOLD = (
    "corpus_generation",
    "config_setup",
    "startup",
    "workspace_create",
    "profile_configure",
    "full_begin_input",
    "full_stage_sources",
    "full_event_ack",
    "first_search",
    "delta_stage_source",
    "delta_event_ack",
    "delta_search",
    "noop_event_ack",
    "noop_stable_search",
    "delete_event_ack",
    "deleted_search",
    "old_pin_search",
    "drain",
    "reopen",
    "reopen_read_head",
    "reopen_deleted_search",
    "reopen_search",
    "final_drain",
)
NATIVE_IO_GOLD = {
    "write_calls": 5,
    "written_bytes": 4096,
    "failed_writes": 0,
    "enospc_writes": 0,
    "file_sync_calls": 3,
    "failed_file_syncs": 0,
    "directory_sync_calls": 0,
    "failed_directory_syncs": 0,
    "barrier_calls": 0,
    "failed_barriers": 0,
    "reserve_calls": 1,
    "reserve_objects": 1,
    "single_object_reserves": 1,
    "failed_reserves": 0,
    "confirm_calls": 1,
    "confirm_objects": 1,
    "single_object_confirms": 1,
    "failed_confirms": 0,
    "write_elapsed_ns": 0,
    "file_sync_elapsed_ns": 27,
    "directory_sync_elapsed_ns": 0,
    "barrier_elapsed_ns": 0,
    "reserve_elapsed_ns": 0,
    "confirm_elapsed_ns": 0,
}
PHASES = (
    "full_ingest",
    "full_seal",
    "full_activate",
    "delta_ingest_seal",
    "delta_activate",
    "noop_seal",
    "noop_activate",
    "delete_seal",
    "delete_activate",
    "same_process_reopen",
)
BM25_FULL = (
    b"QI_CAUSAL_V1 kind=bm25_live_build ok=1 elapsed_ns=1000 "
    b"reused_segments=0 changed_segments=0 new_segments=1 mask_docs=0 "
    b"new_census_docs=2 newly_dead_docs=0 logical_census_bytes=30 "
    b"changed_ns=0 new_ns=700 death_ns=0 correction_keys=0 "
    b"segment_fanout=1 retained_valid=1 retained_estimate_bytes=4096\n"
)
BM25_DELTA = (
    b"QI_CAUSAL_V1 kind=bm25_live_build ok=1 elapsed_ns=1200 "
    b"reused_segments=0 changed_segments=1 new_segments=1 mask_docs=2 "
    b"new_census_docs=1 newly_dead_docs=1 logical_census_bytes=40 "
    b"changed_ns=500 new_ns=500 death_ns=200 correction_keys=2 "
    b"segment_fanout=2 retained_valid=1 retained_estimate_bytes=5000\n"
)
BM25_REUSE = (
    b"QI_CAUSAL_V1 kind=bm25_live_build ok=1 elapsed_ns=300 "
    b"reused_segments=1 changed_segments=0 new_segments=0 mask_docs=0 "
    b"new_census_docs=0 newly_dead_docs=0 logical_census_bytes=0 "
    b"changed_ns=0 new_ns=0 death_ns=0 correction_keys=0 "
    b"segment_fanout=1 retained_valid=1 retained_estimate_bytes=4096\n"
)
BM25_ENCODE = b"QI_CAUSAL_V1 kind=bm25_boundary label=encode ok=1 elapsed_ns=70 logical_bytes=128 index_files=1\n"
BM25_BASE = b"QI_CAUSAL_V1 kind=bm25_boundary label=base_read ok=1 elapsed_ns=90 logical_bytes=256 index_files=1\n"
BM25_CENSUS = b"QI_CAUSAL_V1 kind=bm25_census_build ok=1 elapsed_ns=80 docs=2 encoded_bytes=32\n"
SEAL_PHASES = {"full_seal", "delta_ingest_seal", "noop_seal", "delete_seal"}


def _trace_phase(name: str) -> bytes:
    rows = [f"QI_CAUSAL_V1 kind=phase_start name={name}\n".encode()]
    if name == "full_ingest":
        rows.append(BM25_CENSUS)
    if name == "full_seal":
        rows.extend((b"QI_CAUSAL_V1 kind=sync label=atomic_file ok=1 elapsed_ns=400\n", BM25_FULL))
        rows.append(
            b"QI_CAUSAL_V1 kind=exact_live_token_scan ok=1 elapsed_ns=800 terms=2 postings=4 live_postings=3 live_tokens=7\n"
        )
    elif name in SEAL_PHASES:
        rows.extend((BM25_BASE, BM25_REUSE if name == "noop_seal" else BM25_DELTA))
    if name in SEAL_PHASES:
        rows.append(BM25_ENCODE)
    rows.append(f"QI_CAUSAL_V1 kind=phase_end name={name} ok=1\n".encode())
    return b"".join(rows)


SINGLE_TRACE = _trace_phase("full_seal")
TRACE = b"".join(_trace_phase(name) for name in PHASES)


def _observed_disk_snapshot(allocated: int) -> dict:
    return {
        "status": "observed",
        "allocated_root_bytes": allocated,
        "filesystem_free_bytes": 1000,
        "filesystem_available_bytes": 900,
        "unavailable_reason": None,
    }


def _summary() -> dict:
    phase = {
        "cpu_process_user_ms": 1.0,
        "cpu_process_system_ms": 2.0,
        "observation_span_ms": 10.0,
        "process_write_io": {
            "write_bytes": 4096,
            "cancelled_write_bytes": 0,
            "syscw": 2,
            "wchar": 100,
        },
        "process_write_io_unavailable_reason": None,
        "disk_sample_interval_ms": None,
        "disk": {
            "observation_mode": "boundary-only",
            "start": _observed_disk_snapshot(100),
            "end": _observed_disk_snapshot(120),
            "sampled_max_allocated_root_bytes": None,
            "sampled_high_water_status": "unavailable_periodic_sampling_disabled",
            "sampled": [],
            "periodic_probe_wall_ms": 0.0,
            "observed_max_gap_ms": 10.0,
            "sampled_max_is_true_peak": False,
        },
    }
    return {
        "schema_version": 2,
        "provenance": {
            "git_head": SOURCE,
            "corpus_digest": "sha256:" + "c" * 64,
            "config_digest": "sha256:" + "d" * 64,
        },
        "detail": {
            "passed": True,
            "measured_tiers": [
                {
                    "status": "measured",
                    "tier": "large",
                    "seed": 5,
                    "file_count": 4096,
                    "source_repo_count": 16,
                    "disk_observation_mode": "boundary-only",
                    "client_request_timeout_ms": 600_000,
                    "query_dispatch_budget_ms": 600_000,
                    "requested_client_request_timeout_ms": None,
                    "history_max_generations": 2,
                    "history_max_bytes": 1024 * 1024 * 1024,
                    "requested_history_max_bytes": None,
                    "requested_history_max_total_bytes": None,
                    "history_policy_id": "scale-supported-v1",
                    "history_max_revision_pairs": 128,
                    "ingest_max_records": 100_000,
                    "ingest_max_text_bytes": 134_217_728,
                    "ingest_max_vector_bytes": 268_435_456,
                    "coverage_max_encoded_bytes": 67_108_864,
                    "coverage_max_decode_heap_bytes": 268_435_456,
                    "source_publication_part_bytes": 1_048_576,
                    "source_publication_max_bytes": 536_870_912,
                    "process_memory_ceiling_bytes": 4_294_967_296,
                    "history_max_total_bytes": 2 * 1024 * 1024 * 1024,
                    "retained_index_bytes": {
                        "method": "product_retention_receipt_gauge_v1",
                        "scope": "one serving repo/revision pair; exact unique-inode regular-file bytes admitted by each seal; total equals pair; unavailable after daemon restart",
                        "by_seal": {
                            "full": 1_000_000,
                            "delta": 1_100_000,
                            "noop": 1_200_000,
                            "delete": 1_300_000,
                        },
                    },
                    "phase_resources": {name: deepcopy(phase) for name in PHASES},
                }
            ],
        },
    }


def _manifest() -> dict:
    return {
        "kind": "quanta-index-scale-tier-manifest",
        "manifest_schema_version": 2,
        "dimension": "scale",
        "query_token": "scale_needle_token",
        "tiers": [
            {
                "tier": name,
                "repo_count": repos,
                "files_per_repo": per_repo,
                "total_files": repos * per_repo,
                "source_repo_count": repos,
                "default_run": name == "small",
                "selectable": True,
                "avg_file_lines": lines,
                "hit_density_per_mille": hits,
                "symbol_density_per_mille": symbols,
                "serving_owner_count": 1,
                "qualification_owner": "canonical-quiet-host-run",
            }
            for name, repos, per_repo, lines, hits, symbols in (
                ("small", 1, 16, 40, 60, 120),
                ("medium", 4, 64, 80, 40, 100),
                ("large", 16, 256, 120, 25, 80),
                ("xlarge", 64, 512, 200, 15, 60),
            )
        ],
    }


def _native_child(
    path: Path,
    capture_id: str,
    *,
    publication: bool,
    schema_version: int = 2,
    source_publication: bool = False,
    lexical_witness: str | None = None,
    lexical_before_publication: bool = False,
    prepare_before_apply: bool = False,
    boot_after_query: bool = False,
) -> tuple[RawFile, dict]:
    header = {
        "record_type": "header",
        "schema_version": schema_version,
        "capture_id": capture_id,
        "stream_id": capture_id,
        "clock_domain": capture_id,
        "process_instance": capture_id,
        "started_ns": 0,
        "max_record_bytes": 4096,
        "max_counters_per_event": 1,
        "coverage": [],
    }
    events = []

    def event(kind: dict) -> None:
        sequence = len(events) + 1
        if schema_version == 5:
            if kind["type"] == "span_begin":
                wire_kind = [
                    "b",
                    kind["span_id"],
                    kind.get("parent_span_id"),
                    kind["stage"],
                    kind["lane_id"],
                    kind.get("root_kind"),
                ]
            elif kind["type"] == "span_end":
                wire_kind = ["e", kind["span_id"], kind["outcome"], kind.get("error_code")]
            elif kind["type"] == "counter":
                wire_kind = ["c", kind["span_id"], kind["key"], kind["value"]]
            else:
                wire_kind = kind
            events.append(["e", sequence, capture_id, sequence, wire_kind])
        else:
            events.append(
                {
                    "record_type": "event",
                    "output_seq": sequence,
                    "capture_id": capture_id,
                    "ts_ns": sequence,
                    "kind": kind,
                }
            )

    def lexical() -> None:
        event(
            {
                "type": "span_begin",
                "span_id": 7,
                "stage": "request",
                "lane_id": 0,
                "root_kind": "request",
            }
        )
        event(
            {
                "type": "request_identity",
                "span_id": 7,
                "request_id": 2,
                "plane": "control",
                "connection_id": 2,
            }
        )
        event(
            {
                "type": "span_begin",
                "span_id": 8,
                "parent_span_id": 7,
                "stage": "query_lexical",
                "lane_id": 2,
            }
        )
        event({"type": "span_end", "span_id": 8, "outcome": "ok"})
        terminal = {"type": "span_end", "span_id": 7, "outcome": lexical_witness}
        if lexical_witness != "ok":
            terminal["error_code"] = 1
        event(terminal)

    event(
        {
            "type": "span_begin",
            "span_id": 1,
            "root_kind": "operation",
            "stage": "operation",
            "lane_id": 1,
        }
    )

    def boot() -> None:
        event(
            {
                "type": "span_begin",
                "span_id": 2,
                "parent_span_id": 1,
                "stage": "runtime_boot",
                "lane_id": 1,
            }
        )
        event({"type": "span_end", "span_id": 2, "outcome": "ok"})

    if not boot_after_query:
        boot()
    if lexical_witness is not None and lexical_before_publication:
        lexical()
    event(
        {
            "type": "span_begin",
            "span_id": 3,
            "root_kind": "request",
            "stage": "request",
            "lane_id": 1,
        }
    )
    event(
        {
            "type": "request_identity",
            "span_id": 3,
            "request_id": 1,
            "plane": "control",
            "connection_id": 1,
        }
    )
    if publication:
        stages = [(4, "build_prepare"), (5, "native_publish")]
        if source_publication:
            stages.insert(0, (6, "native_source_apply"))
        if prepare_before_apply:
            stages[0], stages[1] = stages[1], stages[0]
        for span_id, stage in stages:
            event(
                {
                    "type": "span_begin",
                    "span_id": span_id,
                    "parent_span_id": 3,
                    "stage": stage,
                    "lane_id": 3 if source_publication else 1,
                }
            )
            event({"type": "span_end", "span_id": span_id, "outcome": "ok"})
    event({"type": "span_end", "span_id": 3, "outcome": "ok"})
    if lexical_witness is not None and not lexical_before_publication:
        lexical()
    if boot_after_query:
        boot()
    for key, value in (("sync_calls", 3), ("sync_failures", 0), ("sync_elapsed_ns", 27)):
        event({"type": "counter", "span_id": 1, "key": key, "value": value})
    event({"type": "span_end", "span_id": 1, "outcome": "ok"})
    footer = {
        "record_type": "footer",
        "schema_version": schema_version,
        "capture_id": capture_id,
        "closed_ns": len(events) + 1,
        "status": "complete",
        "close_reason": "normal",
        "last_output_seq": len(events),
        "producer_leases": 0,
        "events_attempted": len(events),
        "events_accepted": len(events),
        "events_dropped": 0,
        "events_written": len(events),
        "events_unwritten": 0,
        "open_spans": 0,
    }
    path.write_bytes(
        b"".join(json.dumps(row).encode() + b"\n" for row in (header, *events, footer))
    )
    path.chmod(0o600)
    return RawFile.capture(path), parse_timeline(path.read_bytes())


TEXT_OCCURRENCE_DIFF_GOLD = {
    "text_occurrence_prior_validation_attempts": 2,
    "text_occurrence_next_validation_attempts": 3,
    "text_occurrence_ram_reuses": 1,
    "text_occurrence_spill_reuses": 1,
    "text_occurrence_equal_reuses": 1,
    "text_occurrence_validation_failures": 1,
}


def _native_child_with_map_root_staged(
    path: Path,
    *,
    missing_owner: bool = False,
    duplicate_count: bool = False,
    shadow: bool = False,
) -> tuple[RawFile, dict]:
    raw, _parsed = _native_child(path, "1" * 32, publication=True, schema_version=5)
    rows = [json.loads(line) for line in raw.path.read_bytes().splitlines()]
    events = rows[1:-1]

    def map_events(base: int, lane: int, terms: int, owners: int) -> list[list]:
        result = [
            ["b", base, 3, "native_text_postings", lane, None],
            ["b", base + 1, base, "map_apply", 0, None],
            ["b", base + 2, base + 1, "map_apply", 5, None],
            ["b", base + 3, base + 2, "map_apply", 6, None],
            ["c", base + 3, "new_objects", terms],
        ]
        if duplicate_count and lane == 39:
            result.append(["c", base + 3, "new_objects", 1])
        result.append(["e", base + 3, "ok", None])
        if not missing_owner or lane != 39:
            result.extend(
                [
                    ["b", base + 4, base + 2, "map_apply", 7, None],
                    ["c", base + 4, "new_objects", owners],
                    ["e", base + 4, "ok", None],
                ]
            )
        result.append(["e", base + 2, "ok", None])
        for key, value in (
            ("map_root_reuse_candidates", 0),
            ("map_root_reuses", 0),
            ("map_root_builds", 2),
        ):
            result.append(["c", base + 1, key, value])
        result.extend([["e", base + 1, "ok", None], ["e", base, "ok", None]])
        return result

    inserted = map_events(6, 39, 8, 3)
    if shadow:
        inserted += map_events(20, 38, 999, 888)
    request_end = next(
        index
        for index, event in enumerate(events)
        if isinstance(event[4], list) and event[4][:2] == ["e", 3]
    )
    events[request_end:request_end] = [["e", 0, "1" * 32, 0, kind] for kind in inserted]
    for sequence, event in enumerate(events, 1):
        event[1] = event[3] = sequence
    rows[-1].update(
        closed_ns=len(events) + 1,
        last_output_seq=len(events),
        events_attempted=len(events),
        events_accepted=len(events),
        events_written=len(events),
    )
    path.write_bytes(
        b"".join(json.dumps(row).encode() + b"\n" for row in (rows[0], *events, rows[-1]))
    )
    path.chmod(0o600)
    return RawFile.capture(path), parse_timeline(path.read_bytes())


def _native_child_with_text_occurrence_diff(
    path: Path,
    *,
    outcomes: tuple[str, ...] = ("ok",),
    parent_span_id: int = 3,
    counters: dict[str, int] | None = None,
    second_request: bool = False,
) -> tuple[RawFile, dict]:
    _native_child(path, "1" * 32, publication=True, schema_version=5)
    rows = [json.loads(line) for line in path.read_bytes().splitlines()]
    events = rows[1:-1]
    request_end = next(
        index for index, event in enumerate(events) if event[4] == ["e", 3, "ok", None]
    )
    inserted = []
    for offset, outcome in enumerate(outcomes):
        span_id = 10 + offset
        diff_parent = 20 if second_request and offset == 1 else parent_span_id
        if diff_parent == 20:
            inserted.extend(
                [
                    ["e", 0, "1" * 32, 0, ["b", 20, None, "request", 1, "request"]],
                    [
                        "e",
                        0,
                        "1" * 32,
                        0,
                        {
                            "type": "request_identity",
                            "span_id": 20,
                            "request_id": 2,
                            "plane": "control",
                            "connection_id": 2,
                        },
                    ],
                ]
            )
        inserted.append(
            [
                "e",
                0,
                "1" * 32,
                0,
                [
                    "b",
                    span_id,
                    diff_parent,
                    "native_text_inventory_diff",
                    2,
                    None,
                ],
            ]
        )
        for key, value in (counters or TEXT_OCCURRENCE_DIFF_GOLD).items():
            inserted.append(["e", 0, "1" * 32, 0, ["c", span_id, key, value]])
        inserted.append(
            [
                "e",
                0,
                "1" * 32,
                0,
                [
                    "e",
                    span_id,
                    outcome,
                    1 if outcome == "error" else None,
                ],
            ]
        )
        if diff_parent == 20:
            inserted.append(["e", 0, "1" * 32, 0, ["e", 20, "ok", None]])
    events[request_end:request_end] = inserted
    for sequence, event in enumerate(events, 1):
        event[1] = event[3] = sequence
    rows[-1].update(
        closed_ns=len(events) + 1,
        last_output_seq=len(events),
        events_attempted=len(events),
        events_accepted=len(events),
        events_written=len(events),
    )
    path.write_bytes(
        b"".join(json.dumps(row).encode() + b"\n" for row in (rows[0], *events, rows[-1]))
    )
    path.chmod(0o600)
    return RawFile.capture(path), parse_timeline(path.read_bytes())


def test_native_child_reports_only_scoped_map_root_staged_counts(tmp_path: Path) -> None:
    raw, parsed = _native_child_with_map_root_staged(tmp_path / "child.jsonl", shadow=True)
    child = _native_child_trace(parsed, raw, publication=True)
    assert child["map_root_staged"] == {
        "scope": "native_text_postings/39->map_apply/0->map_apply/5; staged_counts_not_physical_writes",
        "observed_batches": 1,
        "observed_requests": 1,
        "omitted_requests": 0,
        "requests": [
            {
                "request_span_id": 3,
                "request_identity": {"request_id": 1, "plane": "control", "connection_id": 1},
                "map_batches": 1,
                "terms_staged_objects": 8,
                "owners_staged_objects": 3,
            }
        ],
    }


@pytest.mark.parametrize(
    ("missing_owner", "duplicate_count", "reason"),
    (
        (True, False, "root count pair is incomplete"),
        (False, True, "root count is duplicated or absent"),
    ),
)
def test_native_child_rejects_malformed_scoped_map_root_counts(
    tmp_path: Path,
    missing_owner: bool,
    duplicate_count: bool,
    reason: str,
) -> None:
    raw, parsed = _native_child_with_map_root_staged(
        tmp_path / "child.jsonl",
        missing_owner=missing_owner,
        duplicate_count=duplicate_count,
    )
    with pytest.raises(ValueError, match=reason):
        _native_child_trace(parsed, raw, publication=True)


def test_native_product_carries_map_root_staged_counts_without_requiring_them(
    tmp_path: Path,
) -> None:
    summary, children, workload = _native_product_fixture(tmp_path, timeline_schema_version=5)
    path = children["first"]["trace_file"].path
    raw, parsed = _native_child_with_map_root_staged(path)
    children["first"].update(trace_file=raw, trace=parsed)
    summary["detail"]["child_trace_files"]["captures"][0].update(
        bytes=raw.size, sha256=raw.sha256.removeprefix("sha256:")
    )
    product = _native_validate(summary, children, workload)
    assert (
        product["children"]["first"]["map_root_staged"]["requests"][0]["terms_staged_objects"] == 8
    )
    assert "map_root_staged" not in product["children"]["reopen"]


def test_native_child_summarizes_text_occurrence_diff_by_request(tmp_path: Path) -> None:
    raw, parsed = _native_child_with_text_occurrence_diff(
        tmp_path / "child.jsonl",
        outcomes=("ok", "error"),
    )
    child = _native_child_trace(parsed, raw, publication=True)
    assert child["text_occurrence_diff"] == {
        "requests": [
            {
                "request_span_id": 3,
                "request_identity": {"request_id": 1, "plane": "control", "connection_id": 1},
                "successful_diffs": 1,
                "failed_diffs": 1,
                "counters": {key: value * 2 for key, value in TEXT_OCCURRENCE_DIFF_GOLD.items()},
            }
        ]
    }
    old_raw, old_parsed = _native_child(
        tmp_path / "old.jsonl",
        "2" * 32,
        publication=True,
        schema_version=5,
    )
    assert "text_occurrence_diff" not in _native_child_trace(
        old_parsed,
        old_raw,
        publication=True,
    )


def test_native_child_rejects_unattributed_or_overflowed_diff(tmp_path: Path) -> None:
    raw, parsed = _native_child_with_text_occurrence_diff(
        tmp_path / "unattributed.jsonl",
        parent_span_id=1,
    )
    with pytest.raises(ValueError, match="lacks identified request ancestry"):
        _native_child_trace(parsed, raw, publication=True)
    counters = dict(TEXT_OCCURRENCE_DIFF_GOLD)
    counters["text_occurrence_ram_reuses"] = (1 << 64) - 1
    raw, parsed = _native_child_with_text_occurrence_diff(
        tmp_path / "overflow.jsonl",
        outcomes=("ok", "ok"),
        counters=counters,
    )
    with pytest.raises(ValueError, match="text_occurrence_ram_reuses is not a u64"):
        _native_child_trace(parsed, raw, publication=True)


def test_native_child_keeps_diff_requests_separate(tmp_path: Path) -> None:
    raw, parsed = _native_child_with_text_occurrence_diff(
        tmp_path / "separate.jsonl",
        outcomes=("ok", "error"),
        second_request=True,
    )
    requests = _native_child_trace(parsed, raw, publication=True)["text_occurrence_diff"][
        "requests"
    ]
    assert [item["request_span_id"] for item in requests] == [3, 20]
    assert [item["request_identity"]["request_id"] for item in requests] == [1, 2]
    assert [(item["successful_diffs"], item["failed_diffs"]) for item in requests] == [
        (1, 0),
        (0, 1),
    ]
    assert all(item["counters"] == TEXT_OCCURRENCE_DIFF_GOLD for item in requests)


def test_native_product_carries_observed_text_occurrence_diff_without_promoting_io(
    tmp_path: Path,
) -> None:
    summary, children, workload = _native_product_fixture(
        tmp_path,
        timeline_schema_version=5,
    )
    path = children["first"]["trace_file"].path
    raw, parsed = _native_child_with_text_occurrence_diff(path)
    children["first"].update(trace_file=raw, trace=parsed)
    descriptor = summary["detail"]["child_trace_files"]["captures"][0]
    descriptor.update(bytes=raw.size, sha256=raw.sha256.removeprefix("sha256:"))
    product = _native_validate(summary, children, workload)
    assert (
        product["children"]["first"]["text_occurrence_diff"]["requests"][0]["counters"]
        == TEXT_OCCURRENCE_DIFF_GOLD
    )
    assert "text_occurrence_diff" not in product["children"]["reopen"]
    assert "text_occurrence_diff" not in product["children"]["first"]["object_io"]


def _native_operation_key(sequence: int) -> dict:
    # Serde newtype [u8; 16] writes JSON arrays without a wrapper object.
    return {
        "workspace": {
            "tenant": [1] * 16,
            "collection": [2] * 16,
            "worktree": [3] * 16,
            "slot": [4] * 16,
        },
        "epoch": 1,
        "producer": [5] * 16,
        "stream": [6] * 16,
        "stream_epoch": 1,
        "sequence": sequence,
    }


def _native_product_fixture(
    tmp_path: Path,
    *,
    sampling: bool = False,
    host_os: str = "linux",
    enospc_writes: int = 0,
    timeline_schema_version: int = 2,
) -> tuple[dict, dict, dict]:
    child_dir = tmp_path / "children"
    child_dir.mkdir()
    children = {}
    entries = []
    epochs = {}
    for role, capture_id, publication, epoch in (
        ("first", "1" * 32, True, "drain"),
        ("reopen", "2" * 32, False, "final_drain"),
    ):
        trace_path = child_dir / f"{role}.jsonl"
        trace_file, trace = _native_child(
            trace_path,
            capture_id,
            publication=publication,
            schema_version=timeline_schema_version,
        )
        counts = dict(NATIVE_IO_GOLD)
        counts["failed_writes"] = enospc_writes
        counts["enospc_writes"] = enospc_writes
        line = (
            "native-object-io "
            + " ".join(
                [f"capture_id={capture_id}", "status=quiescent"]
                + [f"{key}={value}" for key, value in sorted(counts.items())]
            )
            + "\n"
        )
        stderr_path = child_dir / f"{role}.stderr"
        stderr_path.write_bytes(line.encode())
        stderr_path.chmod(0o600)
        stderr_file = RawFile.capture(stderr_path)
        metadata = os.stat(stderr_path)
        entries.append(
            {
                "role": role,
                "capture_id": capture_id,
                "file": f"{role}.jsonl",
                "path": str(trace_path),
                "bytes": trace_file.size,
                "sha256": trace_file.sha256.removeprefix("sha256:"),
                "publication_witness_required": publication,
                "stderr_tail": {
                    "path": str(stderr_path),
                    "whole_file_bytes_at_drain": stderr_file.size,
                    "tail_offset": 0,
                    "tail_bytes": stderr_file.size,
                    "tail_sha256": hashlib.sha256(line.encode()).hexdigest(),
                    "file_device": metadata.st_dev,
                    "file_inode": metadata.st_ino,
                },
            }
        )
        epochs[epoch] = {"capture_id": capture_id, "status": "quiescent", **counts}
        children[role] = {"trace_file": trace_file, "trace": trace, "stderr_file": stderr_file}
    workload = {
        "mode": "fixed",
        "work_limits": {
            "reads": 1_000_000,
            "writes": 1_000_000,
            "bytes": 536_870_912,
            "mutations": 1_000_000,
        },
    }
    phases = {
        name: {
            "wall_ms": 1.0,
            "observer_ms": 0.0,
            "completed": True,
            "root_bytes_before": None,
            "root_bytes_after": None,
            "root_net_bytes": None,
        }
        for name in NATIVE_PHASE_GOLD
    }
    publication_phases = (
        "profile_configure",
        "full_event_ack",
        "delta_event_ack",
        "noop_event_ack",
        "delete_event_ack",
    )
    summary = {
        "schema_version": 2,
        "dimension": "scale-index-native",
        "mode": "cold",
        "concurrency": 1,
        "provenance": {
            "git_head": SOURCE,
            "corpus_digest": "sha256:" + "c" * 64,
            "config_digest": "sha256:" + "d" * 64,
        },
        "detail": {
            "backend": "index-native-configured-daemon-uds",
            "scope": "index-only-source-event-to-ACK-to-searchability",
            "tier": "small",
            "seed": 7,
            "file_count": 16,
            "source_bytes": 4096,
            "source_mutation_count": {"full": 16, "delta": 1, "noop": 0, "delete": 1},
            "derived_fanout": "unobserved; no projection producer in Index-only fixture",
            "daemon_sha256": "e" * 64,
            "native_config_sha256": "f" * 64,
            "foreground_workload": workload,
            "child_trace_verified": True,
            "phases": phases,
            "total_ms": 30.0,
            "publication_outcomes": [
                {
                    "phase": phase,
                    "cycle": None,
                    "submit_count": 1,
                    "completion": "immediate_ack",
                    "submit_outcome": "terminal_published",
                    "status_checks": 0,
                    "last_status": None,
                    "operation_key": _native_operation_key(ordinal + 1),
                }
                for ordinal, phase in enumerate(publication_phases)
            ],
            "child_trace_files": {"directory": str(child_dir), "captures": entries},
            "child_object_io": {"epochs": epochs},
            "finite_churn": None,
            "mixed_load": None,
        },
    }
    if sampling:
        summary["host"] = {"os": host_os}
        detail = summary["detail"]
        detail["native_resource_observation"] = _native_resource_fixture(host_os)
    return summary, children, workload


def _native_resource_fixture(host_os: str) -> dict:
    def probe(method: str, interval: int, *, bytes_observed: int | None) -> dict:
        available = bytes_observed is not None
        return {
            "method": method,
            "sample_interval_ms": interval,
            "first_bytes": bytes_observed,
            "last_bytes": bytes_observed,
            "sampled_max_bytes": bytes_observed,
            "sample_count": 2 if available else 0,
            "missing_count": 0 if available else 2,
            "last_missing_reason": None if available else "unsupported on this platform",
            "max_observed_gap_ms": 1.0,
            "observer_wall_ms": 1.0,
        }

    linux = host_os == "linux"
    process_io = {
        "method": "proc_pid_io" if linux else "unsupported",
        "scope": "unreaped_child_after_socket_ready_until_shutdown_signal; kernel_process_accounting_not_device_media_bytes",
        "sample_interval_ms": 100,
        "read_bytes": {"first": 10, "last": 20, "delta": 10}
        if linux
        else {
            "first": None,
            "last": None,
            "delta": None,
        },
        "write_bytes": {"first": 30, "last": 50, "delta": 20}
        if linux
        else {
            "first": None,
            "last": None,
            "delta": None,
        },
        "cancelled_write_bytes": {"first": 0, "last": 0, "delta": 0}
        if linux
        else {
            "first": None,
            "last": None,
            "delta": None,
        },
        "first_sample_offset_ms": 0.0 if linux else None,
        "last_sample_offset_ms": 1.0 if linux else None,
        "observed_window_ms": 1.0 if linux else None,
        "sample_count": 2 if linux else 0,
        "missing_count": 0 if linux else 2,
        "last_missing_reason": None if linux else "child process IO unsupported",
        "max_observed_gap_ms": 1.0,
        "observer_wall_ms": 1.0,
        "regression_error": None,
    }
    epochs = []
    for name in ("first_daemon", "reopened_daemon"):
        epochs.append(
            {
                "epoch": name,
                "observed_elapsed_ms": 2.0,
                "child_rss": probe(
                    "proc_pid_status_vmrss" if linux else "ps_o_rss_kib",
                    100,
                    bytes_observed=4096,
                ),
                "aggregate_process_rss": probe(
                    "proc_stat_identity_and_status_vmrss_sum" if linux else "unsupported",
                    100,
                    bytes_observed=8192 if linux else None,
                ),
                "allocated_fixture_root": probe(
                    "unique_inode_st_blocks_x_512",
                    500,
                    bytes_observed=12288,
                ),
                "allocated_state_root": probe(
                    "unique_inode_st_blocks_x_512",
                    500,
                    bytes_observed=8192,
                ),
                "allocated_native_scratch": probe(
                    "unique_inode_st_blocks_x_512",
                    500,
                    bytes_observed=0,
                ),
                "child_process_io": deepcopy(process_io),
                "worker_failure": None,
            }
        )
    return {
        "mode": "opt_in_diagnostic_v2",
        "scope": "child_daemon_after_socket_ready_until_shutdown_signal; startup and drain completion excluded",
        "sampling": "periodic and boundary observations; sampled maximum is not a continuous peak",
        "observer_cost_scope": "probe and traversal wall time; scheduling and aggregation excluded",
        "stop_limit": "cooperative between filesystem entries; an individual metadata syscall may block",
        "continuous_peak": False,
        "sampled_only": True,
        "aggregate_rss_scope": "harness and daemon plus observed descendants, including previously seen reparented children; per-process RSS sum may double-count shared pages",
        "aggregate_rss_census": "non-atomic, bounded; processes entirely between observations may be missed; numeric PID reuse is excluded by start-time identity",
        "aggregate_rss_max_processes": 4096,
        "disk_observer_cost_scope": "single fixture traversal charged to allocated_fixture_root; state and scratch are subsets with zero additional traversal cost",
        "fixture_scope": "owned native temporary fixture including state, scratch, config and in-fixture diagnostics; external retained JSONL/stderr and other temporary roots excluded",
        "scratch_scope": "state_root/native-scratch-v1 allocated blocks; linked objects and other temporary roots excluded",
        "epochs": epochs,
        "unavailable": [],
    }


def _native_validate(
    summary: dict,
    children: dict,
    workload: dict,
    *,
    expected_churn_cycles: int = 0,
    expected_resource_sampling: bool = False,
    expected_trace_max_output_bytes: int | None = None,
) -> dict:
    return validate_native_product_artifacts(
        canonical(summary),
        canonical(_manifest()),
        source_revision=SOURCE,
        expected_tier="small",
        expected_seed=7,
        expected_daemon_sha256="e" * 64,
        expected_foreground_workload=workload,
        expected_churn_cycles=expected_churn_cycles,
        expected_trace_max_output_bytes=expected_trace_max_output_bytes,
        expected_resource_sampling=expected_resource_sampling,
        child_records=children,
    )


def test_native_product_accepts_raw_only_children_and_rechecks_supplied_parse(
    tmp_path: Path,
) -> None:
    summary, children, workload = _native_product_fixture(tmp_path)
    raw_only = {
        role: {key: record[key] for key in ("trace_file", "stderr_file")}
        for role, record in children.items()
    }
    result = _native_validate(summary, raw_only, workload)
    assert set(result["children"]) == {"first", "reopen"}
    assert result["children"]["first"]["capture_id"] == "1" * 32
    forged = deepcopy(children)
    forged["first"]["trace"] = dict(children["first"]["trace"], clock_domain="f" * 32)
    with pytest.raises(ValueError, match="parsed capture differs"):
        _native_validate(summary, forged, workload)
    malformed = deepcopy(children)
    malformed["first"]["trace"] = None
    with pytest.raises(ValueError, match="raw record malformed"):
        _native_validate(summary, malformed, workload)


def _native_off_fixture(tmp_path: Path) -> tuple[dict, dict]:
    summary, children, workload = _native_product_fixture(tmp_path, sampling=True)
    for role in ("first", "reopen"):
        children[role]["trace_file"].path.unlink()
        children[role]["stderr_file"].path.unlink()
    (tmp_path / "children").rmdir()
    detail = summary["detail"]
    detail["child_trace_verified"] = False
    detail["child_trace_files"] = None
    detail["child_object_io"] = None
    return summary, workload


def _native_validate_off(
    summary: dict,
    workload: dict,
    *,
    text_layout: str = "tree-v1",
    delta: dict | None = None,
) -> dict:
    return validate_native_product_artifacts(
        canonical(summary),
        canonical(_manifest()),
        source_revision=SOURCE,
        expected_tier="small",
        expected_seed=7,
        expected_daemon_sha256="e" * 64,
        expected_foreground_workload=workload,
        expected_churn_cycles=0,
        expected_text_layout=text_layout,
        expected_delta_profile=delta,
        expected_trace_mode="off",
        expected_resource_sampling=True,
        child_records={},
    )


def test_native_ordinary_off_keeps_fixed_product_and_cold_reopen_gold(tmp_path: Path) -> None:
    summary, workload = _native_off_fixture(tmp_path)
    result = _native_validate_off(summary, workload)
    assert result["native_trace_mode"] == "off"
    assert result["native_text_layout"] == "tree-v1"
    assert result["child_capture_status"] == "off_no_canonical_capture"
    assert result["children"] == {}
    assert set(result["phases"]) == set(NATIVE_PHASE_GOLD)
    assert [
        row["operation_key"]["sequence"]
        for row in result["summary"]["detail"]["publication_outcomes"]
    ] == [1, 2, 3, 4, 5]


def test_native_layered_off_binds_layout_and_format(tmp_path: Path) -> None:
    summary, workload = _native_off_fixture(tmp_path)
    layered = "segmented-layered-v2"
    with pytest.raises(ValueError, match="text layout or format"):
        _native_validate_off(summary, workload, text_layout=layered)
    detail = summary["detail"]
    detail.update(text_layout=layered, text_format=[77] * 16)
    result = _native_validate_off(summary, workload, text_layout=layered)
    assert result["native_text_layout"] == layered
    with pytest.raises(ValueError, match="text layout or format"):
        _native_validate_off(summary, workload)
    for wrong_format in ([75] * 16, [77.0] * 16, [77] * 15):
        detail["text_format"] = wrong_format
        with pytest.raises(ValueError, match="text layout or format"):
            _native_validate_off(summary, workload, text_layout=layered)


def _small_full_parity_fixture(kind: str, files: int, publications: list[dict]) -> dict:
    paths = [f"repo0/src/file_{index}.rs" for index in range(16)]
    if kind == "rename":
        paths[0] += ".renamed.rs"
    result = {
        "schema_version": 6,
        "status": "VERIFIED",
        "oracle_reads_ms": 1.0,
        "oracle_reads_scope": "post_measurement_reopen",
    }
    for ordinal, row in enumerate(publications, 1):
        row["published_view"] = {
            "workspace": deepcopy(row["operation_key"]["workspace"]),
            "epoch": 1,
            "sequence": ordinal + 7,
            "digest": [ordinal] * 32,
        }
    for scope, start, ack_index in (("published_delta", 0, 2), ("reopened_after_delete", 1, 4)):
        queries = [
            ("scale_needle_token", paths[start:]),
            ("scalereponeedle000", paths[start:]),
            ("scalechangedneedle", paths[start:files] if kind == "replace" else []),
        ] + [
            (f"scalefileneedle000file{index:05}", [path] if index >= start else [])
            for index, path in enumerate(paths)
        ]
        rows = []
        for query, matches in queries:
            hits = [
                {
                    "path": path,
                    "score_bits": "3ff0000000000000",
                    "owner_source_sha256": f"{paths.index(path) + 1:064x}",
                }
                for path in matches
            ]
            rows.append(
                {
                    "query": query,
                    "matched": len(matches),
                    "delta_ranked": hits,
                    "full_ranked": deepcopy(hits),
                }
            )
        result[scope] = {
            "scope": scope,
            "status": "VERIFIED",
            "observed_view": deepcopy(publications[ack_index]["published_view"]),
            "file_count": 16 - start,
            "wall_ms": 1.0,
            "build_ms": 0.6,
            "query_ms": 0.2,
            "queries": rows,
        }
    return result


def _attach_delta_fixture(summary: dict, delta: dict, *, full_parity: bool) -> None:
    detail = summary["detail"]
    phases = detail["phases"]
    stage = phases["delta_stage_source"]["wall_ms"]
    query = phases["delta_search"]["wall_ms"]
    detail["source_mutation_count"]["delta"] = delta["files"]
    detail["delta_profile"] = delta
    detail["delta_timing"] = {
        "stage_sources_ms": stage,
        "prepare_ms": 0.0,
        "submit_to_published_ms": 0.0,
        "first_query_ms": query,
        "stage_to_first_query_ms": stage + query + 1.0,
    }
    if full_parity:
        detail["independent_full"] = _small_full_parity_fixture(
            delta["kind"], delta["files"], detail["publication_outcomes"]
        )


@pytest.mark.parametrize(("kind", "files"), [("replace", 1), ("replace", 16), ("rename", 1)])
def test_native_delta_requires_matching_phase_and_both_independent_full_oracles(
    tmp_path: Path,
    kind: str,
    files: int,
) -> None:
    summary, workload = _native_off_fixture(tmp_path)
    delta = {"kind": kind, "files": files}
    summary["detail"]["source_mutation_count"]["delta"] = files
    with pytest.raises(ValueError, match="DELTA profile"):
        _native_validate_off(summary, workload, delta=delta)
    detail = summary["detail"]
    phases = detail["phases"]
    stage = phases["delta_stage_source"]["wall_ms"]
    query = phases["delta_search"]["wall_ms"]
    detail["delta_profile"] = delta
    detail["delta_timing"] = {
        "stage_sources_ms": stage,
        "prepare_ms": 0.0,
        "submit_to_published_ms": 0.0,
        "first_query_ms": query,
        "stage_to_first_query_ms": stage + query + 1.0,
    }
    with pytest.raises(ValueError, match="independent FULL evidence"):
        _native_validate_off(summary, workload, delta=delta)
    detail["independent_full"] = _small_full_parity_fixture(
        kind, files, detail["publication_outcomes"]
    )
    result = _native_validate_off(summary, workload, delta=delta)
    assert result["delta_profile"] == delta
    assert result["independent_full"]["oracle_reads_scope"] == "post_measurement_reopen"
    assert result["independent_full"]["reopened_after_delete"]["file_count"] == 15
    assert result["independent_full"]["published_delta"]["build_ms"] == 0.6
    assert result["independent_full"]["reopened_after_delete"]["query_ms"] == 0.2
    mismatched = deepcopy(summary)
    mismatched["detail"]["delta_timing"]["submit_to_published_ms"] = (
        phases["delta_event_ack"]["wall_ms"] + 1
    )
    with pytest.raises(ValueError, match="contradicts measured boundaries"):
        _native_validate_off(mismatched, workload, delta=delta)
    mismatched = deepcopy(summary)
    row = mismatched["detail"]["independent_full"]["published_delta"]["queries"][0]
    row["delta_ranked"][0]["score_bits"] = "4000000000000000"
    with pytest.raises(ValueError, match="rank evidence differ"):
        _native_validate_off(mismatched, workload, delta=delta)
    row["delta_ranked"][0]["score_bits"] = "7ff0000000000000"
    row["full_ranked"][0]["score_bits"] = "7ff0000000000000"
    with pytest.raises(ValueError, match="FULL score is invalid"):
        _native_validate_off(mismatched, workload, delta=delta)


def test_native_independent_full_requires_separate_build_and_query_times(tmp_path: Path) -> None:
    summary, workload = _native_off_fixture(tmp_path)
    delta = {"kind": "replace", "files": 1}
    _attach_delta_fixture(summary, delta, full_parity=True)
    evidence = summary["detail"]["independent_full"]

    for scope in ("published_delta", "reopened_after_delete"):
        epoch = evidence[scope]
        build = epoch.pop("build_ms")
        with pytest.raises(ValueError, match=f"FULL scope {scope} differs"):
            _native_validate_off(summary, workload, delta=delta)
        epoch["build_ms"] = build
        query = epoch["query_ms"]
        for invalid in (True, 0, epoch["wall_ms"]):
            epoch["query_ms"] = invalid
            with pytest.raises(ValueError, match=f"FULL scope {scope} has invalid phase timing"):
                _native_validate_off(summary, workload, delta=delta)
        epoch["query_ms"] = query

    evidence["oracle_reads_scope"] = "interleaved"
    with pytest.raises(ValueError, match="post-measurement oracle reads"):
        _native_validate_off(summary, workload, delta=delta)
    evidence["oracle_reads_scope"] = "post_measurement_reopen"
    for scope in ("published_delta", "reopened_after_delete"):
        del evidence[scope]["observed_view"]
    evidence["schema_version"] = 5
    assert _native_validate_off(summary, workload)["independent_full"]["schema_version"] == 5
    with pytest.raises(ValueError, match="requires exact publication views"):
        _native_validate_off(summary, workload, delta=delta)

    del evidence["oracle_reads_scope"]
    evidence["schema_version"] = 4
    assert _native_validate_off(summary, workload)["independent_full"]["schema_version"] == 4
    with pytest.raises(ValueError, match="post-measurement oracle reads"):
        _native_validate_off(summary, workload, delta=delta)

    evidence["schema_version"] = 3
    for scope in ("published_delta", "reopened_after_delete"):
        del evidence[scope]["build_ms"], evidence[scope]["query_ms"]
    assert _native_validate_off(summary, workload)["independent_full"]["schema_version"] == 3
    with pytest.raises(ValueError, match="FULL build and query timing is required"):
        _native_validate_off(summary, workload, delta=delta)


def test_native_full_observed_views_must_match_the_exact_publication_acks(tmp_path: Path) -> None:
    summary, workload = _native_off_fixture(tmp_path)
    delta = {"kind": "replace", "files": 1}
    _attach_delta_fixture(summary, delta, full_parity=True)
    detail = summary["detail"]
    evidence = detail["independent_full"]
    acks = detail["publication_outcomes"]
    _native_validate_off(summary, workload, delta=delta)
    for scope, index in (("published_delta", 2), ("reopened_after_delete", 4)):
        # Same workspace and epoch, but the intermediate no-op ACK is a
        # different published view even if the search results are identical.
        evidence[scope]["observed_view"] = deepcopy(acks[3]["published_view"])
        with pytest.raises(ValueError, match=f"FULL scope {scope} differs from its ACK view"):
            _native_validate_off(summary, workload, delta=delta)
        evidence[scope]["observed_view"] = deepcopy(acks[index]["published_view"])

    removed = acks[4].pop("published_view")
    with pytest.raises(ValueError, match="delete_event_ack has an invalid ACK view"):
        _native_validate_off(summary, workload, delta=delta)
    acks[4]["published_view"] = removed
    acks[3]["published_view"]["sequence"] = acks[2]["published_view"]["sequence"]
    with pytest.raises(ValueError, match="ACK views do not advance"):
        _native_validate_off(summary, workload, delta=delta)


@pytest.mark.parametrize(
    ("fault", "message"),
    [
        ("query_drift", "owner/source changes"),
        ("reopen_drift", "owner/source changes"),
        ("shared_identity", "owner/source identity is shared"),
    ],
)
@pytest.mark.parametrize("kind", ["replace", "rename"])
def test_native_full_parity_requires_consistent_source_identity(
    tmp_path: Path, fault: str, message: str, kind: str
) -> None:
    summary, workload = _native_off_fixture(tmp_path)
    delta = {"kind": kind, "files": 1}
    _attach_delta_fixture(summary, delta, full_parity=True)
    _native_validate_off(summary, workload, delta=delta)
    evidence = summary["detail"]["independent_full"]
    published = evidence["published_delta"]["queries"]
    reopened = evidence["reopened_after_delete"]["queries"]
    path = "repo0/src/file_1.rs"
    if fault == "query_drift":
        rows = [published[1]]
        identity = "c" * 64
    elif fault == "reopen_drift":
        rows = reopened
        identity = "c" * 64
    else:
        rows = [*published, *reopened]
        identity = published[0]["delta_ranked"][0]["owner_source_sha256"]
    for row in rows:
        for hits in (row["delta_ranked"], row["full_ranked"]):
            for hit in hits:
                if hit["path"] == path:
                    hit["owner_source_sha256"] = identity
    with pytest.raises(ValueError, match=message):
        _native_validate_off(summary, workload, delta=delta)


@pytest.mark.parametrize("fault", ["short_delta", "long_delta", "long_phases"])
def test_native_delta_timing_reconciles_phases_and_total(tmp_path: Path, fault: str) -> None:
    summary, workload = _native_off_fixture(tmp_path)
    delta = {"kind": "replace", "files": 1}
    _attach_delta_fixture(summary, delta, full_parity=True)
    detail = summary["detail"]
    # The oracle is separately timed and does not belong to the measured run.
    detail["independent_full"]["oracle_reads_ms"] = detail["total_ms"] + 1
    _native_validate_off(summary, workload, delta=delta)

    if fault == "short_delta":
        detail["phases"]["delta_event_ack"]["observer_ms"] = 1.0
    elif fault == "long_delta":
        detail["delta_timing"]["stage_to_first_query_ms"] = detail["total_ms"] + 1
    else:
        # Every phase still fits individually. The serial intervals do not.
        phases = detail["phases"]
        phase_sum = sum(phase["wall_ms"] + phase["observer_ms"] for phase in phases.values())
        phases["full_event_ack"]["observer_ms"] += detail["total_ms"] - phase_sum + 1
    with pytest.raises(ValueError, match="contradicts measured boundaries"):
        _native_validate_off(summary, workload, delta=delta)


@pytest.mark.parametrize(
    "fault",
    (
        "missing_counts",
        "wrong_full",
        "wrong_delta",
        "bool_noop",
        "extra_churn",
        "missing_fanout_scope",
        "forged_fanout",
    ),
)
def test_native_product_refuses_mutation_count_or_fanout_scope(tmp_path: Path, fault: str) -> None:
    summary, workload = _native_off_fixture(tmp_path)
    detail = summary["detail"]
    counts = detail["source_mutation_count"]
    if fault == "missing_counts":
        del detail["source_mutation_count"]
    elif fault == "wrong_full":
        counts["full"] = 15  # Fixed small tier has one repo with 16 files.
    elif fault == "wrong_delta":
        counts["delta"] = 2
    elif fault == "bool_noop":
        counts["noop"] = False
    elif fault == "extra_churn":
        counts["churn"] = 1
    elif fault == "missing_fanout_scope":
        del detail["derived_fanout"]
    else:
        detail["derived_fanout"] = "measured projection fanout=1"
    with pytest.raises(ValueError, match="native source mutation count|native derived fanout"):
        _native_validate_off(summary, workload)


@pytest.mark.parametrize(
    "fault",
    (
        "verified_flag",
        "child_custody",
        "child_object_io",
        "child_records",
        "partial_publication",
        "cold_reopen",
        "wrong_daemon",
        "wrong_source",
        "mixed_claim",
    ),
)
def test_native_ordinary_off_refuses_trace_forgeries_and_partial_product(
    tmp_path: Path, fault: str
) -> None:
    summary, workload = _native_off_fixture(tmp_path)
    if fault == "verified_flag":
        summary["detail"]["child_trace_verified"] = True
    elif fault == "child_custody":
        summary["detail"]["child_trace_files"] = {"captures": []}
    elif fault == "child_object_io":
        summary["detail"]["child_object_io"] = {"epochs": {}}
    elif fault == "child_records":
        children = {"first": object()}
    elif fault == "partial_publication":
        summary["detail"]["publication_outcomes"].pop()
    elif fault == "cold_reopen":
        summary["detail"]["phases"]["reopen"]["completed"] = False
    elif fault == "wrong_daemon":
        summary["detail"]["daemon_sha256"] = "0" * 64
    elif fault == "wrong_source":
        summary["provenance"]["git_head"] = "0" * 40
    else:
        summary["detail"]["mixed_load"] = {"forged": True}
    if fault != "child_records":
        with pytest.raises(ValueError):
            _native_validate_off(summary, workload)
    else:
        with pytest.raises(ValueError, match="Off must have no child capture"):
            validate_native_product_artifacts(
                canonical(summary),
                canonical(_manifest()),
                source_revision=SOURCE,
                expected_tier="small",
                expected_seed=7,
                expected_daemon_sha256="e" * 64,
                expected_foreground_workload=workload,
                expected_churn_cycles=0,
                expected_trace_mode="off",
                expected_resource_sampling=True,
                child_records=children,
            )


def _native_mixed_fixture(tmp_path: Path, *, churn_cycles: int = 0) -> tuple[dict, dict]:
    if churn_cycles == 2:
        summary, children, _fixed = _native_two_cycle_fixture(tmp_path)
        summary["host"] = {"os": "linux"}
        summary["detail"]["native_resource_observation"] = _native_resource_fixture("linux")
    elif churn_cycles == 0:
        summary, children, _fixed = _native_product_fixture(tmp_path, sampling=True)
    else:
        raise ValueError("mixed fixture supports only zero or two churn cycles")
    for role in ("first", "reopen"):
        children[role]["trace_file"].path.unlink()
        children[role]["stderr_file"].path.unlink()
    (tmp_path / "children").rmdir()
    detail = summary["detail"]
    detail["tier"] = "large"
    detail["seed"] = 42
    detail["file_count"] = 4096
    detail["source_mutation_count"]["full"] = 4096
    detail["source_bytes"] = 1_048_576
    detail["child_trace_verified"] = False
    detail["child_trace_files"] = None
    detail["child_object_io"] = None
    detail["total_ms"] = 970_000.0
    detail["phases"]["reopen_churn_search"] = {
        "wall_ms": 1.0,
        "observer_ms": 0.0,
        "completed": True,
        "root_bytes_before": None,
        "root_bytes_after": None,
        "root_net_bytes": None,
    }
    detail["native_resource_observation"]["epochs"][0]["observed_elapsed_ms"] = 965_000.0
    workload = {
        "mode": "explicit",
        "work_limits": {
            "reads": 67_108_864,
            "writes": 67_108_864,
            "bytes": 549_755_813_888,
            "mutations": 67_108_864,
        },
    }
    detail["foreground_workload"] = deepcopy(workload)

    def window(name: str, seconds: int, first_sequence: int) -> dict:
        classes = {}
        for label, per_second in (("unique", 35), ("broad_top20", 10), ("miss", 5)):
            count = seconds * per_second
            classes[label] = {
                "success": count,
                "failed": 0,
                "latency_sample_count": count,
                "p50_ms": 1.0,
                "p95_ms": 2.0,
                "p99_ms": 3.0,
            }
        records = []
        for offset in range(seconds):
            sequence = first_sequence + offset
            records.append(
                {
                    "operation_sequence": sequence,
                    "status": "published",
                    "audit": [
                        {
                            "phase": "mixed_load",
                            "cycle": None,
                            "operation_key": _native_operation_key(sequence),
                            "submit_count": 1,
                            "submit_outcome": "terminal_published",
                            "status_checks": 0,
                            "last_status": None,
                            "completion": "immediate_ack",
                        }
                    ],
                    "timing": {
                        "input_ready_from_scheduled_ms": 10.0,
                        "ack_from_scheduled_ms": 20.0,
                        "current_gold_from_scheduled_ms": 30.0 + offset,
                        "old_view_witness_ms": 5.0 + offset,
                    },
                }
            )
        return {
            "name": name,
            "queries": {
                "window_seconds": seconds,
                "offered": seconds * 50,
                "dropped_queue_full": 0,
                "dropped_scheduler_late": 0,
                "drain_secs": float(seconds) + 0.5,
                "max_queue_ms": 1.0,
                "classes": classes,
                "first_query_error": None,
                "latency_scope": (
                    "scheduled arrival to decoded and validated reply, includes failed completions; "
                    "drops have no latency and are separate failures"
                ),
                "qualification": "observation_only",
            },
            "publisher": {
                "scheduled": seconds,
                "attempted": seconds,
                "acked": seconds,
                "published": seconds,
                "missed_late": 0,
                "last_operation_sequence": first_sequence + seconds - 1,
                "last_error": None,
                "publication_records": records,
                "current_gold_from_scheduled_p95_ms": 86.0 if name == "warmup" else 884.0,
                "current_gold_from_scheduled_p99_ms": 89.0 if name == "warmup" else 920.0,
                "old_view_witness_p95_ms": 61.0 if name == "warmup" else 859.0,
                "old_view_witness_p99_ms": 64.0 if name == "warmup" else 895.0,
            },
        }

    detail["mixed_load"] = {
        "scope": (
            "Native UDS mixed offered load on one continuous 960-second epoch "
            "with product retained-read witness; "
            "sampled resource observations are not continuous peaks"
        ),
        "warmup": window("warmup", 60, 6 + churn_cycles),
        "measure": window("measure", 900, 66 + churn_cycles),
        "retained_read": {
            "scope": (
                "product ReadSession Exact; monotonic 600-second held ticket and bounded "
                "settlement, not continuous resource peak"
            ),
            "lease_millis": 300_000,
            "renew_period_ms": 120_000,
            "max_renew_gap_ms": 180_000,
            "initial_view_sequence": 5 + churn_cycles,
            "initial_revision": 1,
            "final_revision": 5,
            "initial_expiry_ms": 1_000_300_000,
            "load_start_ms": 0.0,
            "renewals_ms": [float(step * 120_000) for step in range(1, 5)],
            "renewal_expiries_ms": [1_000_300_000 + step * 120_000 for step in range(1, 5)],
            "held_queries": 6,
            "last_held_query_ms": 600_000.0,
            "first_release_attempt_ms": 600_000.0,
            "confirmed_release_ms": 600_010.0,
            "confirmed_last_pin": True,
            "settled_ms": 602_000.0,
            "settlement_polls": 3,
            "last_settlement_state": "SettledAtSnapshot",
            "settlement_head_sequence": 606 + churn_cycles,
            "settlement_exact_floor": 6 + churn_cycles,
            "last_status": "Released",
        },
    }
    return summary, workload


def _native_validate_mixed(
    summary: dict,
    workload: dict,
    *,
    churn_cycles: int = 0,
    linux_resource_observation: dict | None = None,
) -> dict:
    return validate_native_product_artifacts(
        canonical(summary),
        canonical(_manifest()),
        source_revision=SOURCE,
        expected_tier="large",
        expected_seed=42,
        expected_daemon_sha256="e" * 64,
        expected_foreground_workload=workload,
        expected_churn_cycles=churn_cycles,
        expected_mixed_load=True,
        expected_resource_sampling=True,
        child_records={},
        linux_resource_observation=linux_resource_observation,
    )


def _linux_outer_resource_gold() -> dict:
    # Fixed owner record, independent of the capture-side projection function.
    return {
        "owner": "linux-process-owner-v1",
        "scope": "scale_harness_and_owned_descendants_until_cgroup_empty",
        "cgroup_parent": "/sys/fs/cgroup/benchmark-owner",
        "cgroup_parent_dev": 29,
        "cgroup_parent_ino": 1001,
        "cgroup_path": "/sys/fs/cgroup/benchmark-owner/run-1",
        "root_pid": 321,
        "root_start_ticks": 98765,
        "sample_interval_ms": 50,
        "sample_count": 3,
        "aggregate_rss_sampled_max_bytes": 4096,
        "aggregate_rss_method": "sampled_smaps_rollup_rss_sum_shared_pages_may_repeat",
        "cgroup_memory_peak_bytes": 8192,
        "cgroup_memory_method": "cgroup_v2_memory.peak_kernel_accounted_memory_not_rss",
        "cgroup_cpu_usage_ns": 300,
        "ownership_complete": True,
        "migration_caveat": "unobserved_cgroup_migration_requires_external_prevention",
        "continuous_rss_peak": False,
        "allocated_disk_peak": None,
    }


@pytest.mark.parametrize("outer_rss", (0, 2 * 1024**3))
def test_native_mixed_outer_linux_rss_at_or_under_cap_retains_custody(
    tmp_path: Path, outer_rss: int
) -> None:
    summary, workload = _native_mixed_fixture(tmp_path)
    outer = _linux_outer_resource_gold()
    outer["aggregate_rss_sampled_max_bytes"] = outer_rss
    outer["cgroup_memory_peak_bytes"] = 3 * 1024**3
    result = _native_validate_mixed(summary, workload, linux_resource_observation=outer)
    assert result["linux_resource_observation"] == outer
    assert result["linux_resource_observation"] is not outer
    outer["sample_count"] = 999
    assert result["linux_resource_observation"]["sample_count"] == 3
    inner_rss = result["native_resource_observation"]["epochs"][0]["aggregate_process_rss"]
    assert inner_rss["sampled_max_bytes"] < 2 * 1024**3


def test_native_mixed_outer_linux_rss_over_cap_refuses_even_if_inner_under(
    tmp_path: Path,
) -> None:
    summary, workload = _native_mixed_fixture(tmp_path)
    outer = _linux_outer_resource_gold()
    outer["aggregate_rss_sampled_max_bytes"] = 2 * 1024**3 + 1
    inner_rss = summary["detail"]["native_resource_observation"]["epochs"][0][
        "aggregate_process_rss"
    ]
    assert inner_rss["sampled_max_bytes"] < 2 * 1024**3
    with pytest.raises(ValueError, match="outer Linux sampled aggregate RSS exceeds"):
        _native_validate_mixed(summary, workload, linux_resource_observation=outer)


@pytest.mark.parametrize(
    ("field", "bad"),
    (
        ("owner", "other-owner"),
        ("scope", "daemon-only"),
        ("aggregate_rss_method", "continuous_rss_peak"),
        ("aggregate_rss_method", "sampled_process_rss_sum_shared_pages_may_repeat"),
        ("cgroup_memory_method", "rss"),
        ("migration_caveat", "none"),
        ("ownership_complete", False),
        ("continuous_rss_peak", True),
        ("allocated_disk_peak", 0),
        ("cgroup_parent", "relative/parent"),
        ("cgroup_path", "/sys/fs/cgroup/other-owner/run-1"),
        ("cgroup_path", "/sys/fs/cgroup/benchmark-owner/nested/run-1"),
        ("cgroup_path", "/sys/fs/cgroup/benchmark-owner/../other/run-1"),
        ("root_pid", 0),
        ("root_start_ticks", 0),
        ("sample_interval_ms", 0),
        ("sample_count", 0),
        ("sample_count", True),
        ("aggregate_rss_sampled_max_bytes", -1),
        ("aggregate_rss_sampled_max_bytes", True),
        ("cgroup_memory_peak_bytes", -1),
        ("cgroup_cpu_usage_ns", False),
    ),
)
def test_native_outer_linux_resource_refuses_malformed_owner_record(
    tmp_path: Path, field: str, bad: object
) -> None:
    summary, workload = _native_mixed_fixture(tmp_path)
    outer = _linux_outer_resource_gold()
    outer[field] = bad
    with pytest.raises(ValueError, match="outer Linux"):
        _native_validate_mixed(summary, workload, linux_resource_observation=outer)


@pytest.mark.parametrize("extra", ("absent", "forged"))
def test_native_outer_linux_resource_requires_exact_record_shape(
    tmp_path: Path, extra: str
) -> None:
    summary, workload = _native_mixed_fixture(tmp_path)
    outer = _linux_outer_resource_gold()
    if extra == "absent":
        del outer["aggregate_rss_sampled_max_bytes"]
    else:
        outer["rss_peak_qualified"] = True
    with pytest.raises(ValueError, match="outer Linux"):
        _native_validate_mixed(summary, workload, linux_resource_observation=outer)


def test_native_ordinary_outer_linux_rss_does_not_take_mixed_ceiling(tmp_path: Path) -> None:
    summary, workload = _native_off_fixture(tmp_path)
    outer = _linux_outer_resource_gold()
    outer["aggregate_rss_sampled_max_bytes"] = 3 * 1024**3
    result = validate_native_product_artifacts(
        canonical(summary),
        canonical(_manifest()),
        source_revision=SOURCE,
        expected_tier="small",
        expected_seed=7,
        expected_daemon_sha256="e" * 64,
        expected_foreground_workload=workload,
        expected_churn_cycles=0,
        expected_trace_mode="off",
        expected_resource_sampling=True,
        child_records={},
        linux_resource_observation=outer,
    )
    assert result["linux_resource_observation"]["aggregate_rss_sampled_max_bytes"] == 3 * 1024**3


@pytest.mark.parametrize("scope", ("base", "mixed"))
@pytest.mark.parametrize("submit_outcome", ("accepted", "unknown_response", "unknown_error"))
def test_native_reconciled_status_binds_original_key_for_actual_submit_outcomes(
    tmp_path: Path, scope: str, submit_outcome: str
) -> None:
    if scope == "base":
        summary, children, workload = _native_product_fixture(tmp_path)
        audit = summary["detail"]["publication_outcomes"][0]
    else:
        summary, workload = _native_mixed_fixture(tmp_path)
        audit = summary["detail"]["mixed_load"]["warmup"]["publisher"]["publication_records"][0][
            "audit"
        ][0]
    audit.update(
        completion="reconciled_status",
        submit_outcome=submit_outcome,
        status_checks=1,
        last_status="published",
    )
    result = (
        _native_validate(summary, children, workload)
        if scope == "base"
        else _native_validate_mixed(summary, workload)
    )
    assert result["summary"]["detail"]["publication_outcomes"][0]["operation_key"]["sequence"] == 1
    assert audit["operation_key"]["sequence"] == (1 if scope == "base" else 6)


@pytest.mark.parametrize("scope", ("base", "mixed"))
@pytest.mark.parametrize("obsolete", ("unknown", "pending"))
def test_native_reconciled_status_refuses_nonproducer_submit_label(
    tmp_path: Path, scope: str, obsolete: str
) -> None:
    if scope == "base":
        summary, children, workload = _native_product_fixture(tmp_path)
        audit = summary["detail"]["publication_outcomes"][0]
    else:
        summary, workload = _native_mixed_fixture(tmp_path)
        audit = summary["detail"]["mixed_load"]["warmup"]["publisher"]["publication_records"][0][
            "audit"
        ][0]
    audit.update(
        completion="reconciled_status",
        submit_outcome=obsolete,
        status_checks=1,
        last_status="published",
    )
    with pytest.raises(ValueError, match="reconciled ACK"):
        if scope == "base":
            _native_validate(summary, children, workload)
        else:
            _native_validate_mixed(summary, workload)


def test_native_mixed_off_product_binds_fixed_offered_load_without_child_capture(
    tmp_path: Path,
) -> None:
    summary, workload = _native_mixed_fixture(tmp_path)
    result = _native_validate_mixed(summary, workload)
    assert not (tmp_path / "children").exists()
    assert result["child_capture_status"] == "off_no_canonical_capture"
    assert result["children"] == {}
    assert result["native_mixed_load"]["warmup"]["queries"]["offered"] == 3_000
    assert result["native_mixed_load"]["measure"]["queries"]["offered"] == 45_000
    assert result["native_mixed_load"]["measure"]["publisher"]["last_operation_sequence"] == 965
    assert result["native_mixed_load"]["retained_read"]["held_queries"] == 6
    assert result["native_resource_observation"]["epochs"][0]["observed_elapsed_ms"] == 965_000.0
    assert (
        result["native_mixed_load"]["warmup"]["publisher"]["current_gold_from_scheduled_p95_ms"]
        == 86.0
    )
    assert (
        result["native_mixed_load"]["warmup"]["publisher"]["current_gold_from_scheduled_p99_ms"]
        == 89.0
    )
    assert (
        result["native_mixed_load"]["measure"]["publisher"]["current_gold_from_scheduled_p95_ms"]
        == 884.0
    )
    assert (
        result["native_mixed_load"]["measure"]["publisher"]["current_gold_from_scheduled_p99_ms"]
        == 920.0
    )


def test_native_mixed_off_after_two_churn_cycles_binds_window_sequence(tmp_path: Path) -> None:
    summary, workload = _native_mixed_fixture(tmp_path, churn_cycles=2)
    result = _native_validate_mixed(summary, workload, churn_cycles=2)
    mixed = result["native_mixed_load"]
    assert [
        row["operation_key"]["sequence"]
        for row in result["summary"]["detail"]["publication_outcomes"]
    ] == [1, 2, 3, 4, 5, 6, 7]
    assert mixed["warmup"]["publisher"]["publication_records"][0]["operation_sequence"] == 8
    assert mixed["measure"]["publisher"]["publication_records"][0]["operation_sequence"] == 68
    assert mixed["measure"]["publisher"]["last_operation_sequence"] == 967

    mixed_input = summary["detail"]["mixed_load"]
    mixed_input["measure"]["publisher"]["publication_records"][0]["operation_sequence"] = 67
    with pytest.raises(ValueError):
        _native_validate_mixed(summary, workload, churn_cycles=2)


def test_native_mixed_overlapping_warmup_completions_count_once(tmp_path: Path) -> None:
    summary, workload = _native_mixed_fixture(tmp_path)
    detail = summary["detail"]
    detail["total_ms"] = 960_500.0
    first_epoch = detail["native_resource_observation"]["epochs"][0]
    first_epoch["observed_elapsed_ms"] = 960_500.0
    _native_validate_mixed(summary, workload)

    first_epoch["observed_elapsed_ms"] = 960_499.0
    with pytest.raises(ValueError, match="duration is outside its process observation"):
        _native_validate_mixed(summary, workload)


@pytest.mark.parametrize(
    "fault",
    (
        "missing",
        "old_scope",
        "wrong_view",
        "renew_gap",
        "short_hold",
        "short_overlap",
        "wrong_query_count",
        "wrong_revision",
        "stale_expiry",
        "unknown_release",
        "not_last_pin",
        "incomplete_settlement",
        "late_settlement",
        "unsettled_floor",
        "forged_head",
        "bool_count",
    ),
)
def test_native_mixed_retained_read_requires_actual_bound_lifecycle(
    tmp_path: Path, fault: str
) -> None:
    summary, workload = _native_mixed_fixture(tmp_path)
    mixed = summary["detail"]["mixed_load"]
    held = mixed["retained_read"]
    if fault == "missing":
        del mixed["retained_read"]
    elif fault == "old_scope":
        mixed["scope"] = "Native UDS mixed offered load; no long pin/RSS/debt/release qualification"
    elif fault == "wrong_view":
        held["initial_view_sequence"] = 6
    elif fault == "renew_gap":
        held["renewals_ms"][1] = 301_000.0
    elif fault == "short_hold":
        held["first_release_attempt_ms"] = 599_999.0
    elif fault == "short_overlap":
        held["load_start_ms"] = 1.0
    elif fault == "wrong_query_count":
        held["held_queries"] = 5
    elif fault == "wrong_revision":
        held["final_revision"] = 4
    elif fault == "stale_expiry":
        held["renewal_expiries_ms"][1] = held["renewal_expiries_ms"][0]
    elif fault == "unknown_release":
        held["last_status"] = "Unknown"
    elif fault == "not_last_pin":
        held["confirmed_last_pin"] = False
    elif fault == "incomplete_settlement":
        held["last_settlement_state"] = "Incomplete"
    elif fault == "late_settlement":
        held["settled_ms"] = 660_001.0
    elif fault == "unsettled_floor":
        held["settlement_exact_floor"] = 5
    elif fault == "forged_head":
        held["settlement_head_sequence"] = 966
    else:
        held["held_queries"] = True
    with pytest.raises(ValueError):
        _native_validate_mixed(summary, workload)


@pytest.mark.parametrize(
    "fault",
    (
        "empty_mixed",
        "missing_window",
        "prior_discontinuous_scope",
        "bool_offered",
        "query_drop",
        "query_error",
        "wrong_class_ratio",
        "missing_latency_sample",
        "p95_target",
        "p99_target",
        "p99_order",
        "freshness_p95_target",
        "freshness_p99_target",
        "missing_publication",
        "publication_sequence",
        "publication_ack",
        "timing_order",
        "summary_p95",
        "wrong_profile",
        "child_proof",
        "resource_window",
        "duration",
    ),
)
def test_native_mixed_off_product_refuses_partial_or_forged_load(
    tmp_path: Path, fault: str
) -> None:
    summary, workload = _native_mixed_fixture(tmp_path)
    detail = summary["detail"]
    mixed = detail["mixed_load"]
    warmup = mixed["warmup"]
    measure = mixed["measure"]
    if fault == "empty_mixed":
        detail["mixed_load"] = {}
    elif fault == "missing_window":
        del mixed["measure"]
    elif fault == "prior_discontinuous_scope":
        mixed["scope"] = (
            "Native UDS mixed offered load with product retained-read witness; "
            "sampled resource observations are not continuous peaks"
        )
    elif fault == "bool_offered":
        warmup["queries"]["offered"] = True
    elif fault == "query_drop":
        measure["queries"]["dropped_queue_full"] = 1
    elif fault == "query_error":
        measure["queries"]["classes"]["unique"]["failed"] = 1
    elif fault == "wrong_class_ratio":
        measure["queries"]["classes"]["broad_top20"]["success"] = 8_999
    elif fault == "missing_latency_sample":
        measure["queries"]["classes"]["miss"]["latency_sample_count"] = 4_499
    elif fault == "p95_target":
        measure["queries"]["classes"]["unique"].update(p95_ms=101.0, p99_ms=200.0)
    elif fault == "p99_target":
        measure["queries"]["classes"]["unique"]["p99_ms"] = 501.0
    elif fault == "freshness_p95_target":
        for record in measure["publisher"]["publication_records"]:
            record["timing"]["current_gold_from_scheduled_ms"] = 1001.0
        measure["publisher"].update(
            current_gold_from_scheduled_p95_ms=1001.0,
            current_gold_from_scheduled_p99_ms=1001.0,
        )
    elif fault == "freshness_p99_target":
        for record in measure["publisher"]["publication_records"][-10:]:
            record["timing"]["current_gold_from_scheduled_ms"] = 5001.0
        measure["publisher"]["current_gold_from_scheduled_p99_ms"] = 5001.0
    elif fault == "p99_order":
        measure["queries"]["classes"]["unique"]["p99_ms"] = 1.0
    elif fault == "missing_publication":
        measure["publisher"]["publication_records"].pop()
    elif fault == "publication_sequence":
        measure["publisher"]["publication_records"][0]["operation_sequence"] = 65
    elif fault == "publication_ack":
        measure["publisher"]["publication_records"][0]["audit"][0]["submit_count"] = 0
    elif fault == "timing_order":
        measure["publisher"]["publication_records"][0]["timing"]["ack_from_scheduled_ms"] = 40.0
    elif fault == "summary_p95":
        measure["publisher"]["current_gold_from_scheduled_p95_ms"] = 885.0
    elif fault == "wrong_profile":
        workload["work_limits"]["reads"] = 67_108_865
        detail["foreground_workload"] = deepcopy(workload)
    elif fault == "child_proof":
        detail["child_trace_files"] = {"captures": []}
    elif fault == "resource_window":
        detail["native_resource_observation"]["epochs"][0]["observed_elapsed_ms"] = 900_000.0
    else:
        detail["total_ms"] = 900_000.0
    with pytest.raises(ValueError):
        _native_validate_mixed(summary, workload)


@pytest.mark.parametrize("epoch_index", (0, 1))
@pytest.mark.parametrize(
    ("axis", "ceiling"),
    (
        ("aggregate_process_rss", 2_147_483_648),
        ("allocated_native_scratch", 4_294_967_296),
        ("allocated_state_root", 68_719_476_736),
    ),
)
@pytest.mark.parametrize("excess", (0, 4096))
def test_native_mixed_observed_resource_ceiling(
    tmp_path: Path, epoch_index: int, axis: str, ceiling: int, excess: int
) -> None:
    summary, workload = _native_mixed_fixture(tmp_path)
    epoch = summary["detail"]["native_resource_observation"]["epochs"][epoch_index]
    observed = ceiling + excess
    fields = [axis]
    if axis == "allocated_native_scratch":
        fields.extend(("allocated_state_root", "allocated_fixture_root"))
    elif axis == "allocated_state_root":
        fields.append("allocated_fixture_root")
    for field in fields:
        for endpoint in ("first_bytes", "last_bytes", "sampled_max_bytes"):
            epoch[field][endpoint] = observed
    if excess:
        with pytest.raises(
            ValueError,
            match=rf"{epoch['epoch']}\.{axis} sampled bytes exceed declared ceiling",
        ):
            _native_validate_mixed(summary, workload)
    else:
        result = _native_validate_mixed(summary, workload)
        assert result["native_resource_observation"]["sampled_only"] is True
        assert result["native_resource_observation"]["continuous_peak"] is False


def test_native_mixed_unsupported_rss_remains_unobserved(tmp_path: Path) -> None:
    summary, workload = _native_mixed_fixture(tmp_path)
    summary["host"]["os"] = "macos"
    observation = _native_resource_fixture("macos")
    observation["epochs"][0]["observed_elapsed_ms"] = 965_000.0
    summary["detail"]["native_resource_observation"] = observation
    result = _native_validate_mixed(summary, workload)
    for epoch in result["native_resource_observation"]["epochs"]:
        assert epoch["aggregate_process_rss"]["sampled_max_bytes"] is None
    assert result["native_resource_observation"]["continuous_peak"] is False


@pytest.mark.parametrize("host_os", ("linux", "macos"))
def test_native_resource_sampling_preserves_real_and_unsupported_axes(
    tmp_path: Path, host_os: str
) -> None:
    summary, children, workload = _native_product_fixture(tmp_path, sampling=True, host_os=host_os)
    result = _native_validate(summary, children, workload, expected_resource_sampling=True)
    observation = result["native_resource_observation"]
    assert observation["continuous_peak"] is False
    assert [epoch["epoch"] for epoch in observation["epochs"]] == [
        "first_daemon",
        "reopened_daemon",
    ]
    process_io = observation["epochs"][0]["child_process_io"]
    assert process_io["method"] == ("proc_pid_io" if host_os == "linux" else "unsupported")
    if host_os == "macos":
        assert process_io["write_bytes"]["delta"] is None


@pytest.mark.parametrize(
    "fault",
    (
        "missing",
        "epoch",
        "child_no_sample",
        "interval",
        "continuous_peak",
        "worker_failure",
        "io_delta",
        "bool_count",
        "unavailable",
        "unsupported_forged",
        "external_capture_in_census",
        "one_sample_endpoints",
        "two_sample_maximum",
        "rss_zero_first",
        "io_window",
        "io_outside_epoch",
    ),
)
def test_native_resource_sampling_refuses_missing_or_forged_observation(
    tmp_path: Path, fault: str
) -> None:
    host_os = "macos" if fault == "unsupported_forged" else "linux"
    summary, children, workload = _native_product_fixture(tmp_path, sampling=True, host_os=host_os)
    detail = summary["detail"]
    observation = detail["native_resource_observation"]
    epoch = observation["epochs"][0]
    if fault == "missing":
        del detail["native_resource_observation"]
    elif fault == "epoch":
        epoch["epoch"] = "reopened_daemon"
    elif fault == "child_no_sample":
        epoch["child_rss"]["sample_count"] = 0
    elif fault == "interval":
        epoch["allocated_state_root"]["sample_interval_ms"] = 100
    elif fault == "continuous_peak":
        observation["continuous_peak"] = True
    elif fault == "worker_failure":
        epoch["worker_failure"] = "observer failed"
    elif fault == "io_delta":
        epoch["child_process_io"]["write_bytes"]["delta"] = 19
    elif fault == "bool_count":
        epoch["child_rss"]["sample_count"] = True
    elif fault == "unavailable":
        observation["unavailable"].append({"epoch": "reopened_daemon", "reason": "failed"})
    elif fault == "one_sample_endpoints":
        epoch["allocated_native_scratch"]["sample_count"] = 1
        epoch["allocated_native_scratch"]["last_bytes"] = 1
        epoch["allocated_native_scratch"]["sampled_max_bytes"] = 1
    elif fault == "two_sample_maximum":
        epoch["allocated_state_root"]["sampled_max_bytes"] = 8193
    elif fault == "rss_zero_first":
        epoch["child_rss"]["first_bytes"] = 0
    elif fault == "io_window":
        epoch["child_process_io"]["observed_window_ms"] = 1.01
    elif fault == "io_outside_epoch":
        epoch["observed_elapsed_ms"] = 0.5
    elif fault == "external_capture_in_census":
        observation["fixture_scope"] = (
            "owned native temporary fixture including state, scratch, config, stderr and capture files; other temporary roots excluded"
        )
    else:
        epoch["child_process_io"]["write_bytes"]["delta"] = 0
    with pytest.raises(ValueError):
        _native_validate(summary, children, workload, expected_resource_sampling=True)


def _native_two_cycle_fixture(tmp_path: Path) -> tuple[dict, dict, dict]:
    summary, children, workload = _native_product_fixture(tmp_path)
    detail = summary["detail"]
    detail["source_mutation_count"]["churn"] = 2
    phase_gold = {
        "wall_ms": 1.0,
        "observer_ms": 0.0,
        "completed": True,
        "root_bytes_before": None,
        "root_bytes_after": None,
        "root_net_bytes": None,
    }
    for phase in ("churn_cycles", "churn_old_view_search", "reopen_churn_search"):
        detail["phases"][phase] = dict(phase_gold)
    for cycle, sequence in ((1, 6), (2, 7)):
        detail["publication_outcomes"].append(
            {
                "phase": "churn_cycles",
                "cycle": cycle,
                "submit_count": 1,
                "completion": "immediate_ack",
                "submit_outcome": "terminal_published",
                "status_checks": 0,
                "last_status": None,
                "operation_key": _native_operation_key(sequence),
            }
        )
    detail["finite_churn"] = {
        "requested_cycles": 2,
        "completed_cycles": 2,
        "last_attempt": 2,
        "ack_wall_ms": 10.0,
        "query_wall_ms": 5.0,
        "max_cycle_wall_ms": 8.0,
        "scope": "finite single-owner CAS churn; not sustained steady-state or P95 qualification",
    }
    return summary, children, workload


def test_native_two_cycle_product_binds_fixed_churn_order(tmp_path: Path) -> None:
    summary, children, workload = _native_two_cycle_fixture(tmp_path)
    result = _native_validate(summary, children, workload, expected_churn_cycles=2)
    assert len(result["phases"]) == 26
    assert [
        row["operation_key"]["sequence"]
        for row in (result["summary"]["detail"]["publication_outcomes"])
    ] == [1, 2, 3, 4, 5, 6, 7]


@pytest.mark.parametrize("fault", ("missing_churn", "wrong_churn", "bool_churn", "extra_axis"))
def test_native_two_cycle_product_refuses_mutation_count_drift(tmp_path: Path, fault: str) -> None:
    summary, children, workload = _native_two_cycle_fixture(tmp_path)
    counts = summary["detail"]["source_mutation_count"]
    if fault == "missing_churn":
        del counts["churn"]
    elif fault == "wrong_churn":
        counts["churn"] = 1
    elif fault == "bool_churn":
        counts["churn"] = True
    else:
        counts["unobserved_branch"] = 0
    with pytest.raises(ValueError, match="native source mutation count"):
        _native_validate(summary, children, workload, expected_churn_cycles=2)


def test_native_one_cycle_bool_count_does_not_alias_integer_one(tmp_path: Path) -> None:
    summary, children, workload = _native_two_cycle_fixture(tmp_path)
    detail = summary["detail"]
    detail["publication_outcomes"].pop()
    for field in ("requested_cycles", "completed_cycles", "last_attempt"):
        detail["finite_churn"][field] = 1
    detail["source_mutation_count"]["churn"] = 1
    assert (
        _native_validate(summary, children, workload, expected_churn_cycles=1)["summary"]["detail"][
            "finite_churn"
        ]["last_attempt"]
        == 1
    )
    detail["finite_churn"]["completed_cycles"] = True
    with pytest.raises(ValueError, match="churn completed_cycles"):
        _native_validate(summary, children, workload, expected_churn_cycles=1)


@pytest.mark.parametrize(
    "fault",
    (
        "cycle_bool",
        "cycle_gap",
        "completed_count",
        "requested_count",
        "publication_order",
        "missing_churn_phase",
        "duplicate_sequence",
        "last_attempt",
        "negative_timing",
        "scope",
    ),
)
def test_native_two_cycle_product_refuses_churn_drift(tmp_path: Path, fault: str) -> None:
    summary, children, workload = _native_two_cycle_fixture(tmp_path)
    detail = summary["detail"]
    rows = detail["publication_outcomes"]
    if fault == "cycle_bool":
        rows[5]["cycle"] = True
    elif fault == "cycle_gap":
        rows[6]["cycle"] = 3
    elif fault == "completed_count":
        detail["finite_churn"]["completed_cycles"] = 1
    elif fault == "requested_count":
        detail["finite_churn"]["requested_cycles"] = 1
    elif fault == "publication_order":
        rows[5], rows[6] = rows[6], rows[5]
    elif fault == "missing_churn_phase":
        del detail["phases"]["churn_old_view_search"]
    elif fault == "last_attempt":
        detail["finite_churn"]["last_attempt"] = 1
    elif fault == "negative_timing":
        detail["finite_churn"]["ack_wall_ms"] = -1.0
    elif fault == "scope":
        detail["finite_churn"]["scope"] = "sustained qualification"
    else:
        rows[6]["operation_key"]["sequence"] = 6
    with pytest.raises(ValueError):
        _native_validate(summary, children, workload, expected_churn_cycles=2)


@pytest.mark.parametrize("enospc_writes", (0, 1))
@pytest.mark.parametrize("timeline_schema_version", (2, 3, 4, 5))
def test_native_product_binds_two_raw_child_captures_and_quiescent_io(
    tmp_path: Path, enospc_writes: int, timeline_schema_version: int
) -> None:
    summary, children, workload = _native_product_fixture(
        tmp_path,
        enospc_writes=enospc_writes,
        timeline_schema_version=timeline_schema_version,
    )
    result = _native_validate(summary, children, workload)
    assert result["backend"] == "index-native"
    assert result["children"]["first"]["object_io"]["written_bytes"] == 4096
    assert result["children"]["first"]["object_io"]["enospc_writes"] == enospc_writes
    assert result["children"]["first"]["sync"] == {
        "sync_calls": 3,
        "sync_failures": 0,
        "sync_elapsed_ns": 27,
    }


@pytest.mark.parametrize("schema_version", (2, 3, 4, 5))
def test_native_child_accepts_legacy_and_current_timeline_versions(
    tmp_path: Path, schema_version: int
) -> None:
    raw, parsed = _native_child(
        tmp_path / "child.jsonl", "1" * 32, publication=True, schema_version=schema_version
    )
    assert _native_child_trace(parsed, raw, publication=True)["capture_id"] == "1" * 32


def _native_child_with_auxiliary_operation(
    path: Path,
    schema_version: int,
    *,
    before: bool = False,
    extra_sync: tuple[str, ...] = (),
    split_elapsed: bool = False,
    boot_on_auxiliary_only: bool = False,
    failed_io_root: bool = False,
    counter_after_close: bool = False,
) -> tuple[RawFile, dict]:
    _native_child(path, "1" * 32, publication=True, schema_version=schema_version)
    header, *events, footer = (json.loads(line) for line in path.read_bytes().splitlines())
    kinds = [event[4] if schema_version == 5 else event["kind"] for event in events]

    def begin(span_id: int, parent: int | None, stage: str, root: str | None = None):
        if schema_version == 5:
            return ["b", span_id, parent, stage, 1, root]
        kind = {"type": "span_begin", "span_id": span_id, "stage": stage, "lane_id": 1}
        if parent is not None:
            kind["parent_span_id"] = parent
        if root is not None:
            kind["root_kind"] = root
        return kind

    def end(span_id: int, outcome: str = "ok"):
        if schema_version == 5:
            return ["e", span_id, outcome, None]
        return {"type": "span_end", "span_id": span_id, "outcome": outcome}

    def counter(span_id: int, key: str, value: int):
        if schema_version == 5:
            return ["c", span_id, key, value]
        return {"type": "counter", "span_id": span_id, "key": key, "value": value}

    def is_end(kind, span_id: int) -> bool:
        return (
            isinstance(kind, list) and kind[:2] == ["e", span_id]
            if schema_version == 5
            else kind.get("type") == "span_end" and kind.get("span_id") == span_id
        )

    def is_counter(kind, key: str) -> bool:
        return (
            isinstance(kind, list) and kind[:3] == ["c", 1, key]
            if schema_version == 5
            else kind.get("type") == "counter"
            and kind.get("span_id") == 1
            and kind.get("key") == key
        )

    elapsed = next(kind for kind in kinds if is_counter(kind, "sync_elapsed_ns"))
    if split_elapsed or counter_after_close:
        kinds.remove(elapsed)
    if boot_on_auxiliary_only:
        kinds = [
            kind
            for kind in kinds
            if not is_end(kind, 2)
            and not (
                isinstance(kind, list) and kind[:2] == ["b", 2]
                if schema_version == 5
                else kind.get("type") == "span_begin" and kind.get("span_id") == 2
            )
        ]
    if failed_io_root:
        for kind in kinds:
            if is_end(kind, 1):
                if schema_version == 5:
                    kind[2] = "error"
                    kind[3] = 1
                else:
                    kind["outcome"] = "error"
                    kind["error_code"] = 1
                break
    if counter_after_close:
        kinds.append(elapsed)

    auxiliary = [
        begin(6, None, "operation", "operation"),
        begin(7, 6, "runtime_boot"),
        end(7),
    ]
    values = {"sync_calls": 1, "sync_failures": 0, "sync_elapsed_ns": 1}
    auxiliary.extend(counter(6, key, values[key]) for key in extra_sync)
    if split_elapsed:
        auxiliary.append(counter(6, "sync_elapsed_ns", 27))
    auxiliary.append(end(6))
    kinds = auxiliary + kinds if before else kinds + auxiliary

    records = []
    for sequence, kind in enumerate(kinds, 1):
        if schema_version == 5:
            records.append(["e", sequence, "1" * 32, sequence, kind])
        else:
            records.append(
                {
                    "record_type": "event",
                    "output_seq": sequence,
                    "capture_id": "1" * 32,
                    "ts_ns": sequence,
                    "kind": kind,
                }
            )
    footer.update(
        closed_ns=len(records) + 1,
        last_output_seq=len(records),
        events_attempted=len(records),
        events_accepted=len(records),
        events_written=len(records),
    )
    path.write_bytes(
        b"".join(json.dumps(row).encode() + b"\n" for row in (header, *records, footer))
    )
    return RawFile.capture(path), parse_timeline(path.read_bytes())


@pytest.mark.parametrize("schema_version", (2, 5))
@pytest.mark.parametrize("before", (False, True))
def test_native_child_accepts_independent_operation_around_io_root(
    tmp_path: Path, schema_version: int, before: bool
) -> None:
    raw, parsed = _native_child_with_auxiliary_operation(
        tmp_path / "child.jsonl", schema_version, before=before
    )
    assert _native_child_trace(parsed, raw, publication=True)["sync"] == {
        "sync_calls": 3,
        "sync_failures": 0,
        "sync_elapsed_ns": 27,
    }


@pytest.mark.parametrize("schema_version", (2, 5))
@pytest.mark.parametrize(
    ("fault", "kwargs", "reason"),
    (
        ("split", {"split_elapsed": True}, "split across operation roots"),
        ("incomplete", {"extra_sync": ("sync_calls",)}, "split across operation roots"),
        (
            "duplicate",
            {"extra_sync": ("sync_calls", "sync_failures", "sync_elapsed_ns")},
            "split across operation roots",
        ),
        ("foreign_boot", {"boot_on_auxiliary_only": True}, "lacks successful runtime boot"),
        ("failed_io_root", {"failed_io_root": True}, "lacks successful runtime boot"),
        (
            "post_close",
            {"counter_after_close": True},
            "native IO summary counter follows operation end",
        ),
    ),
)
def test_native_child_rejects_invalid_independent_operation_io(
    tmp_path: Path, schema_version: int, fault: str, kwargs: dict, reason: str
) -> None:
    with pytest.raises(ValueError, match=reason):
        raw, parsed = _native_child_with_auxiliary_operation(
            tmp_path / "child.jsonl", schema_version, **kwargs
        )
        _native_child_trace(parsed, raw, publication=True)


def _native_child_with_summary_counter_order(
    path: Path,
    schema_version: int,
    publication: bool,
    counter_key: str,
    *,
    after_close: bool,
) -> RawFile:
    _native_child(path, "1" * 32, publication=publication, schema_version=schema_version)
    header, *events, footer = (json.loads(line) for line in path.read_bytes().splitlines())
    if schema_version == 5:
        counter = next(
            event
            for event in events
            if isinstance(event[4], list) and event[4][:3] == ["c", 1, counter_key]
        )
        end = next(
            event for event in events if isinstance(event[4], list) and event[4][:2] == ["e", 1]
        )
        counter[3] = end[3]
    else:
        counter = next(
            event
            for event in events
            if event["kind"].get("type") == "counter"
            and event["kind"].get("span_id") == 1
            and event["kind"].get("key") == counter_key
        )
        end = next(
            event
            for event in events
            if event["kind"].get("type") == "span_end" and event["kind"].get("span_id") == 1
        )
        counter["ts_ns"] = end["ts_ns"]
    events.remove(counter)
    position = events.index(end)
    if after_close:
        position += 1
    events.insert(position, counter)
    for sequence, event in enumerate(events, 1):
        if schema_version == 5:
            event[1] = sequence
        else:
            event["output_seq"] = sequence
    path.write_bytes(
        b"".join(json.dumps(row).encode() + b"\n" for row in (header, *events, footer))
    )
    return RawFile.capture(path)


@pytest.mark.parametrize("schema_version", (2, 3, 4, 5))
@pytest.mark.parametrize("publication", (False, True))
@pytest.mark.parametrize("counter_key", ("sync_calls", "sync_failures", "sync_elapsed_ns"))
@pytest.mark.parametrize("after_close", (False, True))
def test_native_child_summary_counter_order_at_equal_timestamp(
    tmp_path: Path,
    schema_version: int,
    publication: bool,
    counter_key: str,
    after_close: bool,
) -> None:
    raw = _native_child_with_summary_counter_order(
        tmp_path / "child.jsonl",
        schema_version,
        publication,
        counter_key,
        after_close=after_close,
    )
    if after_close:
        with pytest.raises(ValueError, match="native IO summary counter follows operation end"):
            _native_child_trace(parse_timeline(raw.path.read_bytes()), raw, publication=publication)
    else:
        result = _native_child_trace(
            parse_timeline(raw.path.read_bytes()), raw, publication=publication
        )
        assert result["sync"] == {
            "sync_calls": 3,
            "sync_failures": 0,
            "sync_elapsed_ns": 27,
        }


def test_legacy_schema_keeps_its_counter_order_contract(tmp_path: Path) -> None:
    raw = _native_child_with_summary_counter_order(
        tmp_path / "legacy.jsonl", 1, True, "sync_calls", after_close=True
    )
    assert parse_timeline(raw.path.read_bytes())["status"] == "complete"


@pytest.mark.parametrize(
    "change",
    [
        "none",
        "parent_alias",
        "same_epoch",
        "truncated",
        "swapped",
        "replacement",
        "oversized",
        "reconfigure_only",
        "no_first_lexical",
        "no_reopen_lexical",
        "cancelled_reopen_query",
        "lexical_before_publication",
        "prepare_before_apply",
        "first_boot_after_query",
        "reopen_boot_after_query",
    ],
)
def test_native_corpus_record_checks_both_daemon_epochs(tmp_path: Path, change: str) -> None:
    from tools.benchmark.retrieval.causal_cost_profile import validate_native_corpus_record

    first = tmp_path / "first.trace.jsonl"
    reopen = tmp_path / "reopen.trace.jsonl"
    _native_child(
        first,
        "1" * 32,
        publication=True,
        schema_version=5,
        source_publication=change != "reconfigure_only",
        lexical_witness=None if change == "no_first_lexical" else "ok",
        lexical_before_publication=change == "lexical_before_publication",
        prepare_before_apply=change == "prepare_before_apply",
        boot_after_query=change == "first_boot_after_query",
    )
    _native_child(
        reopen,
        "2" * 32,
        publication=False,
        schema_version=5,
        lexical_witness={"no_reopen_lexical": None, "cancelled_reopen_query": "cancelled"}.get(
            change, "ok"
        ),
        boot_after_query=change == "reopen_boot_after_query",
    )
    if change == "same_epoch":
        _native_child(
            tmp_path / "duplicate",
            "1" * 32,
            publication=False,
            schema_version=5,
            lexical_witness="ok",
        )
        (tmp_path / "duplicate").replace(reopen)
    elif change == "truncated":
        reopen.write_bytes(b"".join(reopen.read_bytes().splitlines(keepends=True)[:-1]))
    elif change == "swapped":
        first_bytes = first.read_bytes()
        first.write_bytes(reopen.read_bytes())
        reopen.write_bytes(first_bytes)
    first_sha256 = hashlib.sha256(first.read_bytes()).hexdigest()
    reopen_sha256 = hashlib.sha256(reopen.read_bytes()).hexdigest()
    if change == "replacement":
        _native_child(tmp_path / "replacement", "3" * 32, publication=False, schema_version=5)
        (tmp_path / "replacement").replace(reopen)
    if change == "oversized":
        with reopen.open("r+b") as stream:
            stream.truncate(67_108_865)
    reported_dir = tmp_path
    if change == "parent_alias":
        reported_dir = tmp_path / "alias"
        reported_dir.symlink_to(tmp_path, target_is_directory=True)
    result = {
        "status": "VERIFIED",
        "record_trace": {
            "max_output_bytes": 67_108_864,
            "first": str(reported_dir / first.name),
            "reopen": str(reported_dir / reopen.name),
            "first_sha256": first_sha256,
            "reopen_sha256": reopen_sha256,
            "verification": "NOT_RUN",
        },
    }
    if change in (
        "no_first_lexical",
        "no_reopen_lexical",
        "cancelled_reopen_query",
        "lexical_before_publication",
    ):
        with pytest.raises(ValueError, match="successful Native lexical request"):
            validate_native_corpus_record(tmp_path, result)
        return
    if change == "prepare_before_apply":
        with pytest.raises(ValueError, match="ordered source apply, prepare and publish"):
            validate_native_corpus_record(tmp_path, result)
        return
    if change in ("first_boot_after_query", "reopen_boot_after_query"):
        with pytest.raises(ValueError, match="request precedes successful runtime boot"):
            validate_native_corpus_record(tmp_path, result)
        return
    if change not in ("none", "parent_alias"):
        with pytest.raises(ValueError):
            validate_native_corpus_record(tmp_path, result)
        return
    report = validate_native_corpus_record(tmp_path, result)
    assert report == {
        "status": "VERIFIED",
        "captures": {
            "first": {"capture_id": "1" * 32, "sha256": first_sha256},
            "reopen": {"capture_id": "2" * 32, "sha256": reopen_sha256},
        },
    }


def test_native_product_rechecks_children_under_explicit_trace_cap(tmp_path: Path) -> None:
    summary, children, workload = _native_product_fixture(tmp_path)
    product = _native_validate(
        summary,
        children,
        workload,
        expected_trace_max_output_bytes=1_073_741_824,
    )
    assert product["trace_max_output_bytes"] == 1_073_741_824
    with pytest.raises(ValueError, match="output cap"):
        _native_validate(
            summary,
            children,
            workload,
            expected_trace_max_output_bytes=1_073_741_825,
        )


def test_native_child_rejects_unsupported_timeline_version(tmp_path: Path) -> None:
    raw, parsed = _native_child(
        tmp_path / "child.jsonl", "1" * 32, publication=True, schema_version=1
    )
    with pytest.raises(ValueError, match="partial, unhealthy or has invalid identity"):
        _native_child_trace(parsed, raw, publication=True)


@pytest.mark.parametrize(
    "fault",
    (
        "daemon",
        "trace_hash",
        "capture_id",
        "stderr_path",
        "counter",
        "child_missing",
        "stderr_tail",
        "phase_missing",
        "funding",
        "nonfinite",
        "epoch_bool",
        "enospc_without_failed_write",
        "failed_writes_exceed_calls",
        "enospc_missing",
        "ack_contradiction",
        "wrong_workspace",
        "wrong_sequence",
    ),
)
def test_native_product_refuses_cross_artifact_contradictions(tmp_path: Path, fault: str) -> None:
    summary, children, workload = _native_product_fixture(tmp_path)
    detail = summary["detail"]
    first = detail["child_trace_files"]["captures"][0]
    if fault == "daemon":
        detail["daemon_sha256"] = "0" * 64
    elif fault == "trace_hash":
        first["sha256"] = "0" * 64
    elif fault == "capture_id":
        first["capture_id"] = "0" * 32
    elif fault == "stderr_path":
        first["stderr_tail"]["path"] = "/wrong/path"
    elif fault == "counter":
        detail["child_object_io"]["epochs"]["drain"]["file_sync_calls"] = 2
    elif fault == "child_missing":
        del children["reopen"]
    elif fault == "stderr_tail":
        first["stderr_tail"]["tail_sha256"] = "0" * 64
    elif fault == "phase_missing":
        del detail["phases"]["full_event_ack"]
    elif fault == "funding":
        detail["foreground_workload"] = deepcopy(workload)
        detail["foreground_workload"]["work_limits"]["reads"] = 2
    elif fault == "epoch_bool":
        detail["child_object_io"]["epochs"]["drain"]["failed_writes"] = False
    elif fault == "enospc_without_failed_write":
        detail["child_object_io"]["epochs"]["drain"]["enospc_writes"] = 1
    elif fault == "failed_writes_exceed_calls":
        detail["child_object_io"]["epochs"]["drain"]["failed_writes"] = 6
    elif fault == "enospc_missing":
        del detail["child_object_io"]["epochs"]["drain"]["enospc_writes"]
    elif fault == "ack_contradiction":
        detail["publication_outcomes"][0]["status_checks"] = 1
    elif fault == "wrong_workspace":
        detail["publication_outcomes"][0]["operation_key"]["workspace"]["tenant"][0] = 9
    elif fault == "wrong_sequence":
        detail["publication_outcomes"][4]["operation_key"]["sequence"] = 4
    else:
        detail["phases"]["full_event_ack"]["wall_ms"] = float("inf")
    with pytest.raises(ValueError):
        _native_validate(summary, children, workload)


@pytest.mark.parametrize(
    ("old", "new"),
    (
        (b"enospc_writes=0", b"enospc_writes=1"),
        (b"failed_writes=0", b"failed_writes=6"),
    ),
)
def test_native_raw_stderr_refuses_impossible_write_failures(
    tmp_path: Path, old: bytes, new: bytes
) -> None:
    summary, children, workload = _native_product_fixture(tmp_path)
    first = children["first"]
    path = first["stderr_file"].path
    original = path.read_bytes()
    assert original.count(old) == 1
    changed = original.replace(old, new)
    path.write_bytes(changed)
    first["stderr_file"] = RawFile.capture(path)
    descriptor = summary["detail"]["child_trace_files"]["captures"][0]["stderr_tail"]
    descriptor["whole_file_bytes_at_drain"] = len(changed)
    descriptor["tail_bytes"] = len(changed)
    descriptor["tail_sha256"] = hashlib.sha256(changed).hexdigest()
    with pytest.raises(ValueError, match="stderr write failure counters"):
        _native_validate(summary, children, workload)


def test_native_stderr_lf_only_refuses_vertical_tab_fake_prefix(tmp_path: Path) -> None:
    summary, children, workload = _native_product_fixture(tmp_path)
    first = children["first"]
    path = first["stderr_file"].path
    original = path.read_bytes()
    spoofed = b"unrelated\x0b" + original
    path.write_bytes(spoofed)
    first["stderr_file"] = RawFile.capture(path)
    descriptor = summary["detail"]["child_trace_files"]["captures"][0]["stderr_tail"]
    descriptor["whole_file_bytes_at_drain"] = len(spoofed)
    descriptor["tail_bytes"] = len(spoofed)
    descriptor["tail_sha256"] = hashlib.sha256(spoofed).hexdigest()
    with pytest.raises(ValueError, match="summary missing"):
        _native_validate(summary, children, workload)


def _replay(
    summary: dict | None = None,
    manifest: dict | None = None,
    *,
    trace: bytes = TRACE,
    expected_tier: str = "large",
    expected_seed: int = 5,
    requested_client_timeout_ms: int | None = None,
    requested_history_max_bytes: int | None = None,
    requested_history_max_total_bytes: int | None = None,
    requested_disk_observation_mode: str | None = None,
    source_revision: str = SOURCE,
) -> dict:
    return replay(
        canonical(_summary() if summary is None else summary),
        trace,
        b"binary",
        canonical(_manifest() if manifest is None else manifest),
        source_revision=source_revision,
        expected_tier=expected_tier,
        expected_seed=expected_seed,
        requested_client_timeout_ms=requested_client_timeout_ms,
        requested_history_max_bytes=requested_history_max_bytes,
        requested_history_max_total_bytes=requested_history_max_total_bytes,
        requested_disk_observation_mode=requested_disk_observation_mode,
    )


def test_profile_binds_full_lifecycle_and_cost_domains() -> None:
    result = _replay()
    assert result["status"] == "diagnostic_unqualified"
    assert set(result["phases"]) == set(PHASES)
    assert result["file_count"] == 4096
    assert result["runtime_config"]["client_request_timeout_ms"] == 600_000
    assert result["runtime_config"]["disk_observation_mode"] == "boundary-only"
    phase = result["phases"]["full_seal"]
    assert phase["sync"]["atomic_file"]["elapsed_ns"] == 400
    assert phase["exact_live_token_scan"]["live_tokens"] == 7
    assert phase["bm25_live_build"][0]["new_census_docs"] == 2
    assert phase["bm25_boundary"]["encode"]["logical_bytes"] == 128
    assert result["phases"]["full_ingest"]["bm25_census_build"]["docs"] == 2
    assert result["phases"]["delta_ingest_seal"]["bm25_live_build"][0]["newly_dead_docs"] == 1
    assert phase["process_write_io"]["write_bytes"] == 4096
    assert phase["sync_call_wall_ratio"] == 0.00004
    assert phase["disk_observation"]["sampled_max_allocated_root_bytes"] is None
    assert (
        phase["disk_observation"]["sampled_high_water_status"]
        == "unavailable_periodic_sampling_disabled"
    )


def test_product_artifacts_validate_without_diagnostic_markers() -> None:
    product = validate_product_artifacts(
        canonical(_summary()),
        canonical(_manifest()),
        source_revision=SOURCE,
        expected_tier="large",
        expected_seed=5,
        requested_client_timeout_ms=None,
        requested_history_max_bytes=None,
    )
    assert product["tier"]["file_count"] == 4096
    assert set(product["phase_resources"]) == set(PHASES)
    assert product["phase_resources"]["full_seal"]["process_write_io"]["write_bytes"] == 4096
    with pytest.raises(ValueError, match="scale artifact is failed, partial"):
        validate_product_artifacts(
            canonical({**_summary(), "detail": {"passed": False}}),
            canonical(_manifest()),
            source_revision=SOURCE,
            expected_tier="large",
            expected_seed=5,
            requested_client_timeout_ms=None,
            requested_history_max_bytes=None,
        )


def test_profile_binds_periodic_disk_mode_and_observed_sample() -> None:
    summary = _summary()
    tier = summary["detail"]["measured_tiers"][0]
    tier["disk_observation_mode"] = "periodic"
    for phase in tier["phase_resources"].values():
        phase["disk_sample_interval_ms"] = 500
        phase["disk"] = {
            "observation_mode": "periodic",
            "sampled_max_allocated_root_bytes": 150,
            "sampled_high_water_status": "observed",
            "sampled": [{"offset_ms": 2.0, "snapshot": _observed_disk_snapshot(150)}],
            "periodic_probe_wall_ms": 1.0,
            "observed_max_gap_ms": 8.0,
            "sampled_max_is_true_peak": False,
            "start": _observed_disk_snapshot(100),
            "end": _observed_disk_snapshot(120),
        }
    profile = _replay(summary, requested_disk_observation_mode="periodic")
    assert profile["runtime_config"]["requested_disk_observation_mode"] == "periodic"
    assert profile["phases"]["full_seal"]["disk_observation"]["sample_count"] == 1
    with pytest.raises(ValueError, match="disk observation mode"):
        _replay(summary)


@pytest.mark.parametrize("forged_gap", [0.0, 9.0, 11.0])
def test_profile_refuses_forged_boundary_disk_gap(forged_gap: float) -> None:
    summary = _summary()
    summary["detail"]["measured_tiers"][0]["phase_resources"]["full_seal"]["disk"][
        "observed_max_gap_ms"
    ] = forged_gap
    with pytest.raises(ValueError, match="disk sample gap"):
        _replay(summary)


@pytest.mark.parametrize("stage", ["start", "end"])
def test_profile_requires_both_disk_boundary_snapshots(stage: str) -> None:
    summary = _summary()
    summary["detail"]["measured_tiers"][0]["phase_resources"]["full_seal"]["disk"].pop(stage)
    with pytest.raises(ValueError, match="disk boundary"):
        _replay(summary)


@pytest.mark.parametrize("stage", ["start", "end"])
@pytest.mark.parametrize(
    "mutation",
    [
        lambda snapshot: snapshot.pop("status"),
        lambda snapshot: snapshot.update(allocated_root_bytes=None),
        lambda snapshot: snapshot.update(allocated_root_bytes=False),
        lambda snapshot: snapshot.update(filesystem_free_bytes=-1),
        lambda snapshot: snapshot.update(filesystem_available_bytes=1 << 64),
        lambda snapshot: snapshot.update(unavailable_reason="probe_unavailable: raced rename"),
        lambda snapshot: snapshot.update(status="unavailable", unavailable_reason=""),
        lambda snapshot: snapshot.update(
            status="unavailable", unavailable_reason="probe_unavailable: raced rename"
        ),
    ],
)
def test_profile_refuses_forged_disk_boundary_census(stage: str, mutation) -> None:
    summary = _summary()
    mutation(summary["detail"]["measured_tiers"][0]["phase_resources"]["full_seal"]["disk"][stage])
    with pytest.raises(ValueError, match="disk boundary"):
        _replay(summary)


def test_profile_preserves_explicitly_unavailable_disk_boundary() -> None:
    summary = _summary()
    unavailable = {
        "status": "unavailable",
        "allocated_root_bytes": None,
        "filesystem_free_bytes": None,
        "filesystem_available_bytes": None,
        "unavailable_reason": "probe_unavailable: raced rename",
    }
    summary["detail"]["measured_tiers"][0]["phase_resources"]["full_seal"]["disk"]["start"] = (
        unavailable
    )
    disk = _replay(summary)["phases"]["full_seal"]["disk_observation"]
    assert disk["start"] == unavailable
    assert disk["end"] == _observed_disk_snapshot(120)
    assert disk["sampled_max_allocated_root_bytes"] is None


@pytest.mark.parametrize(
    "mutation",
    [
        lambda row: row.pop("disk_observation_mode"),
        lambda row: row["phase_resources"]["full_seal"]["disk"].update(observation_mode="periodic"),
        lambda row: row["phase_resources"]["full_seal"].update(disk_sample_interval_ms=500),
        lambda row: row["phase_resources"]["full_seal"]["disk"].update(
            sampled_max_allocated_root_bytes=150
        ),
        lambda row: row["phase_resources"]["full_seal"]["disk"].update(
            sampled_high_water_status="observed"
        ),
        lambda row: row["phase_resources"]["full_seal"]["disk"].update(
            periodic_probe_wall_ms=False
        ),
    ],
)
def test_profile_refuses_unbound_or_forged_boundary_disk_evidence(mutation) -> None:
    summary = _summary()
    mutation(summary["detail"]["measured_tiers"][0])
    with pytest.raises(ValueError):
        _replay(summary)


def test_profile_counts_file_authority_sync_barriers_exactly() -> None:
    trace = TRACE.replace(
        b"QI_CAUSAL_V1 kind=phase_end name=full_seal ok=1\n",
        b"QI_CAUSAL_V1 kind=sync label=file_authority_object ok=1 elapsed_ns=11\n"
        b"QI_CAUSAL_V1 kind=sync label=file_authority_directory ok=1 elapsed_ns=13\n"
        b"QI_CAUSAL_V1 kind=sync label=file_authority_directory ok=1 elapsed_ns=17\n"
        b"QI_CAUSAL_V1 kind=phase_end name=full_seal ok=1\n",
    )
    phase = _replay(trace=trace)["phases"]["full_seal"]
    assert phase["sync"]["file_authority_object"] == {
        "calls": 1,
        "failed_calls": 0,
        "elapsed_ns": 11,
    }
    assert phase["sync"]["file_authority_directory"] == {
        "calls": 2,
        "failed_calls": 0,
        "elapsed_ns": 30,
    }
    assert phase["sync_call_elapsed_ns_sum"] == 441


def test_profile_distinguishes_pool_posix_full_and_control_sync() -> None:
    trace = TRACE.replace(
        b"QI_CAUSAL_V1 kind=phase_end name=full_seal ok=1\n",
        b"QI_CAUSAL_V1 kind=sync label=pool_data_file_posix ok=1 elapsed_ns=11\n"
        b"QI_CAUSAL_V1 kind=sync label=pool_data_shard_posix ok=1 elapsed_ns=13\n"
        b"QI_CAUSAL_V1 kind=sync label=pool_new_directory_posix ok=1 elapsed_ns=23\n"
        b"QI_CAUSAL_V1 kind=sync label=pool_new_parent_posix ok=1 elapsed_ns=29\n"
        b"QI_CAUSAL_V1 kind=sync label=pool_adoption_full_barrier ok=1 elapsed_ns=17\n"
        b"QI_CAUSAL_V1 kind=sync label=pool_control_file_full ok=1 elapsed_ns=19\n"
        b"QI_CAUSAL_V1 kind=phase_end name=full_seal ok=1\n",
    )
    phase = _replay(trace=trace)["phases"]["full_seal"]
    for label, elapsed in (
        ("pool_data_file_posix", 11),
        ("pool_data_shard_posix", 13),
        ("pool_new_directory_posix", 23),
        ("pool_new_parent_posix", 29),
        ("pool_adoption_full_barrier", 17),
        ("pool_control_file_full", 19),
    ):
        assert phase["sync"][label] == {
            "calls": 1,
            "failed_calls": 0,
            "elapsed_ns": elapsed,
        }
    assert phase["sync_call_elapsed_ns_sum"] == 512


@pytest.mark.parametrize("label", ["file_authority_object", "file_authority_directory"])
def test_profile_refuses_failed_file_authority_sync(label: str) -> None:
    trace = TRACE.replace(
        b"QI_CAUSAL_V1 kind=phase_end name=full_seal ok=1\n",
        f"QI_CAUSAL_V1 kind=sync label={label} ok=0 elapsed_ns=11\n".encode()
        + b"QI_CAUSAL_V1 kind=phase_end name=full_seal ok=1\n",
    )
    with pytest.raises(ValueError, match="failed lexical sync"):
        _replay(trace=trace)


def test_profile_refuses_unknown_file_authority_sync_label() -> None:
    trace = TRACE.replace(b"label=atomic_file", b"label=file_authority_unknown")
    with pytest.raises(ValueError, match="invalid lexical sync marker"):
        _replay(trace=trace)


@pytest.mark.parametrize(
    "mutant",
    [
        SINGLE_TRACE.replace(b"name=full_seal ok=1", b"name=noop_seal ok=1"),
        SINGLE_TRACE + b"QI_CAUSAL_V1 kind=phase_start name=full_seal\n",
        SINGLE_TRACE.replace(b"label=atomic_file", b"label=unknown"),
        SINGLE_TRACE.replace(
            b"QI_CAUSAL_V1 kind=sync label=atomic_file ok=1 elapsed_ns=400\n", b""
        ),
        SINGLE_TRACE.replace(b"postings=4", b"postings=2"),
        SINGLE_TRACE.replace(b"ok=1 elapsed_ns=400", b"ok=0 elapsed_ns=400"),
    ],
)
def test_profile_rejects_unpaired_unknown_or_inconsistent_trace(mutant: bytes) -> None:
    with pytest.raises(ValueError):
        parse_trace(mutant, {"full_seal"})


@pytest.mark.parametrize(
    "key,value",
    [
        ("tier", "medium"),
        ("seed", 6),
        ("seed", True),
        ("seed", 5.0),
        ("file_count", 4095),
        ("file_count", 4096.0),
        ("source_repo_count", False),
        ("source_repo_count", 15),
        ("client_request_timeout_ms", 300_000),
        ("client_request_timeout_ms", 600_000.0),
        ("query_dispatch_budget_ms", 20_000),
        ("query_dispatch_budget_ms", 600_000.0),
        ("query_dispatch_budget_ms", None),
        ("query_dispatch_budget_ms", True),
        ("requested_client_request_timeout_ms", 600_000),
        ("requested_history_max_bytes", 16 * 1024 * 1024),
        ("requested_history_max_total_bytes", 256 * 1024 * 1024),
        ("history_policy_id", "explicit-pair-total-diagnostic-v1"),
        ("history_max_bytes", True),
        ("history_max_generations", 3),
        ("ingest_max_records", 100_001),
        ("ingest_max_text_bytes", 134_217_729),
        ("ingest_max_vector_bytes", 268_435_455),
        ("coverage_max_encoded_bytes", 67_108_865),
        ("coverage_max_decode_heap_bytes", 268_435_457),
        ("source_publication_part_bytes", 1_048_577),
        ("source_publication_max_bytes", 536_870_913),
        ("process_memory_ceiling_bytes", 2_147_483_648),
    ],
)
def test_profile_refuses_wrong_measured_input_or_policy(key: str, value: object) -> None:
    summary = _summary()
    summary["detail"]["measured_tiers"][0][key] = value
    with pytest.raises(ValueError):
        _replay(summary)


def test_profile_refuses_unrecorded_query_dispatch_budget() -> None:
    summary = _summary()
    del summary["detail"]["measured_tiers"][0]["query_dispatch_budget_ms"]
    with pytest.raises(ValueError, match="query_dispatch_budget_ms"):
        _replay(summary)


@pytest.mark.parametrize(
    "mutation",
    [
        lambda row: row.pop("retained_index_bytes"),
        lambda row: row["retained_index_bytes"]["by_seal"].pop("delta"),
        lambda row: row["retained_index_bytes"]["by_seal"].update(extra=1),
        lambda row: row["retained_index_bytes"]["by_seal"].update(full=True),
        lambda row: row["retained_index_bytes"]["by_seal"].update(full=1.5),
        lambda row: row["retained_index_bytes"]["by_seal"].update(full=0),
        lambda row: row["retained_index_bytes"]["by_seal"].update(full=(1 << 53) + 1),
        lambda row: row["retained_index_bytes"]["by_seal"].update(full=1_073_741_825),
        lambda row: row["retained_index_bytes"].update(method="sampled_st_blocks"),
    ],
)
def test_profile_refuses_unbound_retention_bytes(mutation) -> None:
    summary = _summary()
    mutation(summary["detail"]["measured_tiers"][0])
    with pytest.raises(ValueError):
        _replay(summary)


def test_profile_refuses_command_mismatch_and_accepts_exact_override() -> None:
    for kwargs in (
        {"expected_tier": "medium"},
        {"expected_seed": 6},
        {"requested_client_timeout_ms": 300_000},
        {"requested_history_max_bytes": 256 * 1024 * 1024},
        {"requested_history_max_total_bytes": 512 * 1024 * 1024},
    ):
        with pytest.raises(ValueError):
            _replay(**kwargs)
    summary = _summary()
    tier = summary["detail"]["measured_tiers"][0]
    tier["client_request_timeout_ms"] = 300_000
    tier["requested_client_request_timeout_ms"] = 300_000
    tier["history_max_bytes"] = 256 * 1024 * 1024
    tier["requested_history_max_bytes"] = 256 * 1024 * 1024
    tier["history_policy_id"] = "explicit-pair-default-total-v1"
    profile = _replay(
        summary,
        requested_client_timeout_ms=300_000,
        requested_history_max_bytes=256 * 1024 * 1024,
    )
    assert profile["runtime_config"]["history_max_bytes"] == 256 * 1024 * 1024


def test_profile_binds_explicit_pair_and_total_with_independent_mutants() -> None:
    summary = _summary()
    tier = summary["detail"]["measured_tiers"][0]
    tier.update(
        {
            "history_max_bytes": 300_000_000,
            "requested_history_max_bytes": 300_000_000,
            "history_max_total_bytes": 600_000_000,
            "requested_history_max_total_bytes": 600_000_000,
            "history_policy_id": "explicit-pair-total-diagnostic-v1",
        }
    )
    profile = _replay(
        summary,
        requested_history_max_bytes=300_000_000,
        requested_history_max_total_bytes=600_000_000,
    )
    assert profile["runtime_config"]["history_max_total_bytes"] == 600_000_000
    assert profile["runtime_config"]["history_policy_id"] == "explicit-pair-total-diagnostic-v1"
    for key, value in (
        ("history_max_total_bytes", 600_000_001),
        ("requested_history_max_total_bytes", 600_000_000.0),
        ("history_policy_id", "explicit-pair-default-total-v1"),
    ):
        mutant = deepcopy(summary)
        mutant["detail"]["measured_tiers"][0][key] = value
        with pytest.raises(ValueError, match=f"{key} does not match declared scale input"):
            _replay(
                mutant,
                requested_history_max_bytes=300_000_000,
                requested_history_max_total_bytes=600_000_000,
            )
    for pair, total in (
        (None, 600_000_000),
        (600_000_001, 600_000_000),
        (300_000_000, 0),
        (True, 600_000_000),
    ):
        with pytest.raises(ValueError):
            _replay(
                summary, requested_history_max_bytes=pair, requested_history_max_total_bytes=total
            )


def test_profile_refuses_missing_phase_trace_and_manifest_mutants() -> None:
    summary = _summary()
    del summary["detail"]["measured_tiers"][0]["phase_resources"]["delete_seal"]
    with pytest.raises(ValueError):
        _replay(summary)
    absent = TRACE.replace(_trace_phase("delete_seal"), b"")
    assert absent != TRACE
    with pytest.raises(ValueError):
        _replay(trace=absent)
    for key, value in (("total_files", 4095), ("repo_count", 16.0), ("tier", "medium")):
        manifest = _manifest()
        manifest["tiers"][2][key] = value
        with pytest.raises(ValueError):
            _replay(manifest=manifest)


@pytest.mark.parametrize(
    "mutant",
    [
        SINGLE_TRACE.replace(BM25_FULL, b""),
        SINGLE_TRACE.replace(BM25_ENCODE, b""),
        SINGLE_TRACE.replace(b"segment_fanout=1", b"segment_fanout=2"),
        SINGLE_TRACE.replace(b"retained_valid=1", b"retained_valid=0"),
        SINGLE_TRACE.replace(b"new_census_docs=2", b"new_census_docs=True"),
        SINGLE_TRACE.replace(b"logical_census_bytes=30", b"logical_census_bytes=30.0"),
        SINGLE_TRACE.replace(b"correction_keys=0", b"correction_keys=-1"),
        SINGLE_TRACE.replace(b"label=encode", b"label=unknown"),
        SINGLE_TRACE.replace(b"logical_bytes=128", b"logical_bytes=128 extra=1"),
        SINGLE_TRACE.replace(
            BM25_FULL, b"QI_CAUSAL_V1 kind=bm25_live_build ok=0 reason=counter_overflow\n"
        ),
        SINGLE_TRACE.replace(
            BM25_FULL, b"QI_CAUSAL_V1 kind=bm25_live_build ok=0 reason=retained_estimate_failed\n"
        ),
        SINGLE_TRACE.replace(
            BM25_ENCODE,
            b"QI_CAUSAL_V1 kind=bm25_boundary label=encode ok=0 reason=counter_overflow\n",
        ),
        SINGLE_TRACE.replace(b"index_files=1", b"index_files=1.0"),
        SINGLE_TRACE.replace(
            BM25_FULL,
            BM25_FULL + b"QI_CAUSAL_V1 kind=bm25_census_build ok=0 reason=counter_overflow\n",
        ),
        SINGLE_TRACE.replace(
            BM25_FULL, BM25_FULL + b"QI_CAUSAL_V1 kind=bm25_census_build ok=0 reason=unknown\n"
        ),
    ],
)
def test_profile_refuses_missing_or_malformed_bm25_observation(mutant: bytes) -> None:
    with pytest.raises(ValueError):
        parse_trace(mutant, {"full_seal"})


@pytest.mark.parametrize(
    ("changed_ns", "new_ns"),
    [
        (0, 1001),  # One child alone exceeds the 1000 ns parent.
        (400, 700),  # Both children fit separately, but their sum does not.
    ],
)
def test_profile_refuses_bm25_disjoint_child_clock_overrun(
    changed_ns: int,
    new_ns: int,
) -> None:
    parent_ns = 1000
    assert changed_ns + new_ns > parent_ns
    if changed_ns and new_ns:
        assert changed_ns <= parent_ns and new_ns <= parent_ns
    mutated = BM25_FULL.replace(b"changed_ns=0", f"changed_ns={changed_ns}".encode()).replace(
        b"new_ns=700", f"new_ns={new_ns}".encode()
    )
    assert mutated != BM25_FULL
    trace = SINGLE_TRACE.replace(BM25_FULL, mutated)
    assert trace != SINGLE_TRACE
    with pytest.raises(ValueError, match="BM25 child call clocks exceed parent"):
        parse_trace(trace, {"full_seal"})


def test_profile_refuses_aggregate_bm25_counter_overflow() -> None:
    maximum = str((1 << 64) - 1).encode()
    huge = BM25_CENSUS.replace(b"docs=2", b"docs=" + maximum)
    trace = SINGLE_TRACE.replace(BM25_FULL, huge + BM25_CENSUS + BM25_FULL)
    with pytest.raises(ValueError):
        parse_trace(trace, {"full_seal"})


def test_profile_refuses_missing_delta_bm25_build() -> None:
    with pytest.raises(ValueError):
        _replay(trace=TRACE.replace(BM25_DELTA, b"", 1))


def test_profile_refuses_source_and_io_type_alias() -> None:
    with pytest.raises(ValueError):
        _replay(source_revision="b" * 40)
    for invalid in (2.0, True):
        summary = _summary()
        summary["schema_version"] = invalid
        with pytest.raises(ValueError):
            _replay(summary)
    summary = _summary()
    summary["detail"]["measured_tiers"][0]["phase_resources"]["full_seal"]["process_write_io"][
        "write_bytes"
    ] = 4096.0
    with pytest.raises(ValueError):
        _replay(summary)


@pytest.mark.parametrize(
    "field",
    (
        "avg_file_lines",
        "hit_density_per_mille",
        "symbol_density_per_mille",
        "serving_owner_count",
        "qualification_owner",
    ),
)
@pytest.mark.parametrize("fault", ("missing", "changed", "wrong_type"))
def test_native_manifest_refuses_producer_contract_drift(
    tmp_path: Path, field: str, fault: str
) -> None:
    summary, children, workload = _native_product_fixture(tmp_path)
    manifest = _manifest()
    row = manifest["tiers"][0]
    if fault == "missing":
        del row[field]
    elif fault == "changed":
        row[field] = "foreign-owner" if field == "qualification_owner" else row[field] + 1
    else:
        row[field] = 1 if field == "qualification_owner" else True
    with pytest.raises(ValueError):
        validate_native_product_artifacts(
            canonical(summary),
            canonical(manifest),
            source_revision=SOURCE,
            expected_tier="small",
            expected_seed=7,
            expected_daemon_sha256="e" * 64,
            expected_foreground_workload=workload,
            expected_churn_cycles=0,
            child_records=children,
        )


def _paired_stderr_fixture(tmp_path: Path, size: int) -> tuple[RawFile, dict, str]:
    """Independent 8KiB + 8KiB wire oracle; do not import producer bounds."""
    summary, children, _ = _native_product_fixture(tmp_path)
    descriptor = summary["detail"]["child_trace_files"]["captures"][0]["stderr_tail"]
    path = children["first"]["stderr_file"].path
    final = path.read_bytes()
    assert size >= len(final) + 1
    initial = b"success sample 1\nsuccess sample 2\nsuccess sample 3\n"
    content = (initial + b"x" * size)[: size - len(final) - 1] + b"\n" + final
    assert len(content) == size
    path.write_bytes(content)
    raw = RawFile.capture(path)
    offset = max(0, size - 8192)
    prefix = content[: min(offset, 8192)]
    descriptor.update(
        {
            "whole_file_bytes_at_drain": size,
            "tail_offset": offset,
            "tail_bytes": size - offset,
            "tail_sha256": hashlib.sha256(content[offset:]).hexdigest(),
            "retained_budget_bytes": 16384,
            "scope": "bounded disjoint prefix and tail within 16KiB total; full file content not hashed",
            "prefix": {
                "offset": 0,
                "bytes": len(prefix),
                "sha256": hashlib.sha256(prefix).hexdigest(),
            },
        }
    )
    return raw, descriptor, summary["detail"]["child_trace_files"]["captures"][0]["capture_id"]


@pytest.mark.parametrize("size", (2048, 8191, 8192, 8193, 16383, 16384, 16385, 32768))
def test_native_paired_stderr_boundary_and_existing_object_io_contract(
    tmp_path: Path, size: int
) -> None:
    raw, descriptor, capture_id = _paired_stderr_fixture(tmp_path, size)
    parsed = _native_stderr_summary(raw, descriptor, capture_id)
    assert parsed == {"capture_id": capture_id, "status": "quiescent", **NATIVE_IO_GOLD}
    assert descriptor["prefix"]["bytes"] + descriptor["tail_bytes"] == min(size, 16384)
    assert descriptor["prefix"]["bytes"] <= descriptor["tail_offset"]


@pytest.mark.parametrize(
    "fault",
    (
        "missing_prefix",
        "missing_budget",
        "missing_pair",
        "missing_hash",
        "prefix_hash",
        "prefix_bytes",
        "prefix_offset",
        "prefix_unknown",
        "budget",
        "tail_offset",
        "tail_hash",
        "bool_bytes",
        "overflow_bytes",
        "truncated_summary",
    ),
)
def test_native_paired_stderr_refuses_missing_tampered_or_overbudget_descriptor(
    tmp_path: Path,
    fault: str,
) -> None:
    raw, descriptor, capture_id = _paired_stderr_fixture(tmp_path, 32768)
    if fault == "missing_prefix":
        del descriptor["prefix"]
    elif fault == "missing_budget":
        del descriptor["retained_budget_bytes"]
    elif fault == "missing_pair":
        del descriptor["prefix"]
        del descriptor["retained_budget_bytes"]
    elif fault == "missing_hash":
        del descriptor["prefix"]["sha256"]
    elif fault == "prefix_hash":
        descriptor["prefix"]["sha256"] = "0" * 64
    elif fault == "prefix_bytes":
        descriptor["prefix"]["bytes"] += 1
    elif fault == "prefix_offset":
        descriptor["prefix"]["offset"] = 1
    elif fault == "prefix_unknown":
        descriptor["prefix"]["extra"] = 0
    elif fault == "budget":
        descriptor["retained_budget_bytes"] = 32768
    elif fault == "tail_offset":
        descriptor["tail_offset"] -= 1
    elif fault == "tail_hash":
        descriptor["tail_sha256"] = "0" * 64
    elif fault == "bool_bytes":
        descriptor["prefix"]["bytes"] = True
    elif fault == "overflow_bytes":
        descriptor["prefix"]["bytes"] = 2**64
    else:
        changed = raw.path.read_bytes()[:-1]
        raw.path.write_bytes(changed)
        raw = RawFile.capture(raw.path)
        descriptor["whole_file_bytes_at_drain"] -= 1
        descriptor["tail_offset"] -= 1
        descriptor["tail_sha256"] = hashlib.sha256(changed[-8192:]).hexdigest()
    with pytest.raises(ValueError):
        _native_stderr_summary(raw, descriptor, capture_id)


@pytest.mark.parametrize("fault", ("prefix", "truncate", "replace", "mode", "hardlink"))
def test_native_paired_stderr_revalidates_raw_file_custody(tmp_path: Path, fault: str) -> None:
    raw, descriptor, capture_id = _paired_stderr_fixture(tmp_path, 32768)
    content = raw.path.read_bytes()
    if fault == "prefix":
        raw.path.write_bytes(b"X" + content[1:])
    elif fault == "truncate":
        raw.path.write_bytes(content[:20000])
    elif fault == "replace":
        replacement = raw.path.with_name("replacement.stderr")
        replacement.write_bytes(content)
        replacement.chmod(0o600)
        replacement.replace(raw.path)
    elif fault == "mode":
        raw.path.chmod(0o640)
    else:
        os.link(raw.path, raw.path.with_name("alias.stderr"))
    with pytest.raises(ValueError):
        _native_stderr_summary(raw, descriptor, capture_id)


@pytest.mark.parametrize(
    "method", ("ps_o_rss_kib", "proc_pid_rusage_resident_bytes_start_identity")
)
def test_native_macos_child_rss_methods_preserve_unsupported_aggregate_scope(
    tmp_path: Path, method: str
) -> None:
    summary, children, workload = _native_product_fixture(tmp_path, sampling=True, host_os="macos")
    epochs = summary["detail"]["native_resource_observation"]["epochs"]
    for epoch in epochs:
        epoch["child_rss"]["method"] = method
    _native_validate(summary, children, workload, expected_resource_sampling=True)
    assert all(epoch["aggregate_process_rss"]["method"] == "unsupported" for epoch in epochs)
    assert all(epoch["child_process_io"]["method"] == "unsupported" for epoch in epochs)


@pytest.mark.parametrize(
    "method", ("proc_pid_rusage_phys_footprint", "proc_pid_rusage_peak_rss", "resident_size", None)
)
def test_native_macos_child_rss_rejects_footprint_peak_and_missing_method(
    tmp_path: Path, method: str | None
) -> None:
    summary, children, workload = _native_product_fixture(tmp_path, sampling=True, host_os="macos")
    summary["detail"]["native_resource_observation"]["epochs"][0]["child_rss"]["method"] = method
    with pytest.raises(ValueError, match="native macOS child RSS method is unsupported"):
        _native_validate(summary, children, workload, expected_resource_sampling=True)
