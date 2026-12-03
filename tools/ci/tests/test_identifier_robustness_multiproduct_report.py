"""Fixed contracts for the offline five-product typo-strata report."""

import hashlib
import json
from collections import Counter
from pathlib import Path

import pytest

from tools.benchmark.retrieval import identifier_robustness_multiproduct_report as report


def _task(query="Typ", intended="Type"):
    return {
        "task_id": "fixture.osa.001",
        "query": query,
        "query_sha256": hashlib.sha256(query.encode()).hexdigest(),
        "intended_name": intended,
        "evaluation_contract": {
            "request_mode": "default_file_search",
            "gold_unit": "distinct_file",
            "result_unit": "distinct_file",
        },
        "source_oracle": {"contract": "declaration_name_exact", "unit": "distinct_file"},
        "file_judgments": [
            {"path": "a.go", "grade": 3},
            {"path": "b.go", "grade": 1},
        ],
        "gold": [{"path": "a.go", "grade": 3}],
    }


def test_source_strata_and_evaluator_score_have_independent_fixed_expected_values():
    task = _task()
    assert report._task_source_strata(task) == {
        "literal_relation": "query_proper_substring",
        "surviving_components": "none",
    }
    row = report._result(task, ["b.go", "a.go"], eligible=True, status="capped", latency_ms=4)
    assert row["intended_name_file"]["hit_at_10"] == 1.0
    assert row["intended_name_file"]["mrr_at_10"] == 1.0
    assert row["label_contract"]["intended_name_file"] == "exact_original_name_declaration_files"
    assert "near_name_file" not in row
    assert row["intended_original_file"]["hit_at_10"] == 1.0
    assert row["intended_original_file"]["mrr_at_10"] == 0.5
    assert row["top10_paths"] == ["b.go", "a.go"]
    same_name = report._result(task, ["b.go"], eligible=True, status="success", latency_ms=1)
    assert same_name["intended_name_file"]["hit_at_10"] == 1.0
    assert same_name["intended_original_file"]["hit_at_10"] == 0.0
    for authority in (
        {},
        {"contract": "declaration_name_osa1_casefold", "unit": "distinct_file"},
        {"contract": "declaration_name_exact", "unit": "symbol"},
    ):
        with pytest.raises(report.OfflineReportError, match="exact declaration source authority"):
            report._result(
                {**task, "source_oracle": authority},
                [],
                eligible=True,
                status="success",
                latency_ms=1,
            )


@pytest.mark.parametrize(
    ("field", "value"),
    [
        ("query_sha256", "0" * 64),
        ("evaluation_contract", {"gold_unit": "symbol"}),
        ("intended_name", "Other"),
    ],
)
def test_source_task_refuses_wrong_query_gold_or_unit(field, value):
    task = _task()
    task[field] = value
    with pytest.raises(report.OfflineReportError, match="invalid source-bound typo task"):
        report._task_source_strata(task)


def test_top10_rejects_duplicates_out_of_universe_and_unrecorded_extra_rank():
    assert report._top10(["a.go", "b.go"], {"a.go", "b.go"}, "fixture") == ["a.go", "b.go"]
    for paths in (["a.go", "a.go"], ["a.go", "missing.go"], ["a.go"] * 11):
        with pytest.raises(report.OfflineReportError, match="invalid top-10"):
            report._top10(paths, {"a.go", "b.go"}, "fixture")


def test_failed_execution_does_not_score_partial_paths_and_capped_is_eligible():
    task = _task()
    capped = report._result(task, ["a.go"], eligible=True, status="capped", latency_ms=2)
    failed = report._result(task, [], eligible=False, status="error", latency_ms=3)
    summary = report.summarize([capped, failed])
    assert summary["selected"] == 2
    assert summary["eligible"] == 1
    assert summary["intended_original_file"]["hit_count"] == 1
    assert summary["intended_original_file"]["operational"]["hit_at_10"] == 0.5
    assert summary["intended_original_file"]["conditional"]["hit_at_10"] == 1.0
    assert summary["status_counts"] == {"capped": 1, "error": 1}
    assert summary["timing_ms"] == {"count": 2, "sum": 5, "p50": 2.5, "p95": 2.95}
    with pytest.raises(report.OfflineReportError, match="partial top-10"):
        report._result(task, ["a.go"], eligible=False, status="error", latency_ms=3)


def _native_result(paths, status, latency_ms):
    return report._native_result(
        _task(),
        {
            "route": "lexical",
            "rank_unit": "distinct_file",
            "candidates": [{"path": path} for path in paths],
            "status": status,
            "timings": {} if latency_ms is None else {"query_latency_ms": latency_ms},
        },
        {"a.go", "b.go"},
        route="lexical",
        where="fixture",
        timing_available=True,
    )


@pytest.mark.parametrize(("status", "latency_ms"), [("timeout", 9), ("unavailable", None)])
def test_native_timeout_and_unavailability_stay_in_operational_cohort_only(status, latency_ms):
    success = _native_result(["a.go"], "success", 1)
    missed = _native_result([], status, latency_ms)

    summary = report.summarize([success, missed])

    assert summary["selected"] == 2
    assert summary["eligible"] == 1
    assert summary["status_counts"] == {"success": 1, status: 1}
    assert summary["intended_original_file"]["operational"]["hit_at_10"] == 0.5
    assert summary["intended_original_file"]["conditional"]["hit_at_10"] == 1.0
    assert summary["timing_ms"]["count"] == (1 if latency_ms is None else 2)
    with pytest.raises(report.OfflineReportError, match="partial top-10"):
        _native_result(["a.go"], status, latency_ms)


def test_deliberate_abstention_stays_in_successful_call_cohort():
    result = _native_result([], "abstained", 2)
    summary = report.summarize([result])

    assert summary["eligible"] == 1
    assert summary["status_counts"] == {"abstained": 1}
    assert summary["intended_original_file"]["conditional"]["hit_at_10"] == 0.0


def test_native_abstention_cannot_claim_a_hit():
    with pytest.raises(report.OfflineReportError, match="abstained result has top-10 candidates"):
        _native_result(["a.go"], "abstained", 2)


@pytest.mark.parametrize("status", ["success", "capped"])
def test_native_scored_status_requires_a_candidate(status):
    with pytest.raises(report.OfflineReportError, match="native scored result has no candidates"):
        _native_result([], status, 2)


def test_external_success_can_return_no_matches():
    empty = report._result(_task(), [], eligible=True, status="success", latency_ms=2)

    assert empty["eligible"] is True
    assert empty["intended_name_file"]["hit_at_10"] == 0.0


def test_report_reads_each_frozen_input_once(tmp_path, monkeypatch):
    pair, continuation, split, quanta, external = (
        tmp_path / name for name in ("pair", "continuation", "split", "quanta", "external")
    )
    digests = {}

    def write(path, value):
        raw = json.dumps(value, sort_keys=True).encode() + b"\n"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(raw)
        digests[path] = hashlib.sha256(raw).hexdigest()
        return digests[path]

    task = {**_task(), "category": report.INTENT, "answerable": True, "query_family_id": "fixture"}
    suite_path = tmp_path / "suite.json"
    suite_sha = write(
        suite_path, {"tasks": [task], "file_universe": [{"path": "a.go"}, {"path": "b.go"}]}
    )
    spec_path = pair / "spec.json"
    spec_sha = write(spec_path, {"suite": str(suite_path)})
    cell = {
        "repository": "fixture",
        "intent": report.INTENT,
        "tasks": 1,
        "spec_path": str(spec_path),
        "spec_sha256": spec_sha,
        "suite_sha256": suite_sha,
        "blind_pack_sha256": "b" * 64,
        "output_root": str(pair / "output"),
    }
    source = {"source_head": "a" * 40, "runner_sha256": "c" * 64, "searchd_sha256": "d" * 64}
    pair_sha = write(pair / "manifest.json", {**source, "cells": [cell]})
    pair_ledger_sha = write(pair / "ledger.json", {"manifest_sha256": pair_sha, "rows": []})
    continuation_sha = write(
        continuation / "manifest.json", {**source, "continuation_of_sha256": pair_sha, "cells": []}
    )
    write(continuation / "ledger.json", {"manifest_sha256": continuation_sha, "rows": []})
    split_sha = write(
        split / "precommit.json",
        {
            "pair_manifest_sha256": pair_sha,
            "suite_sha256": suite_sha,
            "blind_pack_sha256": cell["blind_pack_sha256"],
            "original_spec_sha256": spec_sha,
            "failed_pair_ledger_sha256": pair_ledger_sha,
        },
    )
    pack = {"tasks": [task["task_id"]]}
    pack_sha = hashlib.sha256(report.evaluator.canonical(pack)).hexdigest()
    native_digests = {}
    for product, route, pack_path, record_path in (
        (
            "quanta",
            "lexical",
            quanta / "quanta-pack.json",
            quanta / "strategy-00-fixed_window_strict/record.json",
        ),
        ("semble", "semble-lexical-file", split / "semble-pack.json", split / "semble/record.json"),
    ):
        write(pack_path, pack)
        native_digests[product] = write(
            record_path,
            {
                "query_pack_sha256": pack_sha,
                "results": [
                    {
                        "task_id": task["task_id"],
                        "route": route,
                        "rank_unit": "distinct_file",
                        "status": "success",
                        "candidates": [{"path": "a.go"}],
                    }
                ],
            },
        )
    split_receipt_sha = write(
        split / "semble-receipt.json",
        {
            "precommit_sha256": split_sha,
            "status": "captured",
            "exit_code": 0,
            "record_sha256": native_digests["semble"],
        },
    )
    ext_spec = external / "spec.json"
    ext_cell = {
        **cell,
        "output_root": str(external / "output"),
        "spec_path": str(ext_spec),
        "spec_sha256": write(ext_spec, {"suite": str(suite_path)}),
    }
    external_sha = write(
        external / "manifest.json", {"source_head": source["source_head"], "cells": [ext_cell]}
    )
    row_digests = {}
    for product in ("sourcegraph", "cs", "opengrok"):
        outcome = (
            {"exit_code": 0, "paths": ["a.go"]}
            if product == "cs"
            else {"http_status": 200, "error": None, "file_paths_top_10": ["a.go"]}
        )
        row_digests[product] = write(
            external / "output" / f"{product}_rows.jsonl",
            {
                **outcome,
                "task_id": task["task_id"],
                "submitted_query": task["query"],
                "gold_paths": ["a.go"],
                "file_hit_at_10": True,
                "elapsed_ms": 1,
            },
        )
    capture_sha = write(
        external / "output/capture.json",
        {"status": "diagnostic_unqualified", "tasks": 1, "rows_sha256": row_digests},
    )
    write(
        external / "ledger.json",
        {
            "precommit_sha256": external_sha,
            "status": "diagnostic_unqualified",
            "release_revalidated_after_capture": True,
            "rows": [
                {
                    "repository": "fixture",
                    "intent": report.INTENT,
                    "capture_summary_sha256": capture_sha,
                }
            ],
        },
    )
    reads = Counter()
    read_bytes = Path.read_bytes

    def track_read(path):
        if path in digests:
            reads[path] += 1
        return read_bytes(path)

    monkeypatch.setattr(Path, "read_bytes", track_read)
    result = report.build(pair, continuation, split, quanta, external)

    assert result["task_count"] == 1
    bindings = result["cell_bindings"][0]
    assert bindings["suite_sha256"] == suite_sha
    assert bindings["native_record_sha256"] == native_digests
    assert bindings["external_rows_sha256"] == row_digests
    assert result["input_sha256"]["pair_manifest"] == pair_sha
    assert result["input_sha256"]["split_precommit"] == split_sha
    assert result["input_sha256"]["split_semble_receipt"] == split_receipt_sha
    assert all(
        row["intended_original_file"]["hit_at_10"] == 1.0
        for row in result["per_query"][0]["products"].values()
    )
    assert reads == Counter(dict.fromkeys(digests, 1))


def test_report_cli_reports_digest_for_exact_utf8_output(tmp_path, monkeypatch, capsys):
    result = {"status": "diagnostic_unqualified", "task_count": 1, "query": "검색"}
    output = tmp_path / "report.json"
    monkeypatch.setattr(report, "build", lambda *_args: result)
    monkeypatch.setattr(
        report.sys,
        "argv",
        [
            "report",
            "--pair-root",
            str(tmp_path),
            "--continuation-root",
            str(tmp_path),
            "--split-root",
            str(tmp_path),
            "--split-quanta-root",
            str(tmp_path),
            "--external-root",
            str(tmp_path),
            "--output",
            str(output),
        ],
    )
    read_bytes = Path.read_bytes

    def read_input(path):
        assert path != output
        return read_bytes(path)

    monkeypatch.setattr(Path, "read_bytes", read_input)

    assert report.main() == 0
    raw = read_bytes(output)
    assert raw == (json.dumps(result, ensure_ascii=False, sort_keys=True, indent=2) + "\n").encode()
    assert json.loads(capsys.readouterr().out) == {
        "status": "diagnostic_unqualified",
        "tasks": 1,
        "sha256": hashlib.sha256(raw).hexdigest(),
    }
