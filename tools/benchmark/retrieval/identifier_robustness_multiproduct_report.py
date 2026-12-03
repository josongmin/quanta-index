#!/usr/bin/env python3
"""Replay frozen C5 file results with source-defined typo strata.

The report reads existing product rows. It does not issue searches or change the
original suite, gold, census, capture, or five-product summary.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import statistics
import sys
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any, NamedTuple

try:
    from tools.benchmark.retrieval import evaluator, identifier_robustness_suite, run, source_oracle
except ModuleNotFoundError:  # direct script invocation
    sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
    from tools.benchmark.retrieval import evaluator, identifier_robustness_suite, run, source_oracle

PRODUCTS = ("quanta", "semble", "sourcegraph", "cs", "opengrok")
INTENT = "declaration_name_osa1_casefold"
PAIR_REPORT = "report-semble-lexical-file-vs-lexical-fixed_window_strict.json"
SCORES = ("hit_at_10", "mrr_at_10", "ndcg_at_10")
FILE_METRICS = ("intended_name_file", "intended_original_file")
LABEL_CONTRACT = {
    "intended_name_file": "exact_original_name_declaration_files",
    "intended_original_file": "representative_original_source_file",
}


class OfflineReportError(ValueError):
    """Frozen inputs are incomplete or inconsistent."""


def _require(condition: bool, message: str) -> None:
    if not condition:
        raise OfflineReportError(message)


class _JsonInput(NamedTuple):
    value: dict[str, Any]
    sha256: str


def _read(path: Path, *, commitment: tuple[str, str] | None = None) -> _JsonInput:
    raw = path.read_bytes()
    sha256 = hashlib.sha256(raw).hexdigest()
    if commitment is not None:
        expected, message = commitment
        _require(sha256 == expected, message)
    value = json.loads(raw)
    _require(isinstance(value, dict), "expected JSON object: " + str(path))
    return _JsonInput(value, sha256)


def _sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _canonical_sha(value: Any) -> str:
    return hashlib.sha256(evaluator.canonical(value)).hexdigest()


def _jsonl(path: Path, expected_sha256: str) -> list[dict[str, Any]]:
    raw = path.read_bytes()
    _require(hashlib.sha256(raw).hexdigest() == expected_sha256, "raw rows differ")
    rows = [json.loads(line) for line in raw.splitlines() if line.strip()]
    _require(all(isinstance(row, dict) for row in rows), "malformed JSONL: " + str(path))
    return rows


def _unique(rows: list[dict[str, Any]], key: str, where: str) -> dict[str, dict[str, Any]]:
    values = [row[key] for row in rows]
    _require(
        all(isinstance(value, str) and value for value in values)
        and len(values) == len(set(values)),
        "duplicate or invalid " + key + ": " + where,
    )
    return dict(zip(values, rows, strict=True))


def _score(paths: list[str], judgments: list[dict[str, Any]]) -> dict[str, float]:
    candidates = [{"path": path} for path in paths]
    return {
        "hit_at_10": evaluator.file_hit_at_k_judged(candidates, judgments, 10),
        "mrr_at_10": evaluator.file_mrr_at_k_judged(candidates, judgments, 10),
        "ndcg_at_10": evaluator.file_ndcg_at_k(candidates, judgments, 10),
    }


def _top10(paths: Any, universe: set[str], where: str) -> list[str]:
    _require(
        isinstance(paths, list)
        and len(paths) <= 10
        and all(isinstance(path, str) and path in universe for path in paths)
        and len(paths) == len(set(paths)),
        "invalid top-10 file paths: " + where,
    )
    return paths


def _task_source_strata(task: dict[str, Any]) -> dict[str, str]:
    submitted, intended = task["query"], task["intended_name"]
    _require(
        task["query_sha256"] == hashlib.sha256(submitted.encode("utf-8")).hexdigest()
        and task["evaluation_contract"]
        == {
            "request_mode": "default_file_search",
            "gold_unit": "distinct_file",
            "result_unit": "distinct_file",
        }
        and source_oracle.osa_distance_at_most_one(submitted.casefold(), intended.casefold()),
        "invalid source-bound typo task: " + task["task_id"],
    )
    return identifier_robustness_suite.typo_source_strata(intended, submitted)


def _result(
    task: dict[str, Any],
    paths: list[str],
    *,
    eligible: bool,
    status: str,
    latency_ms: float | None,
) -> dict[str, Any]:
    authority = task.get("source_oracle", {})
    _require(
        isinstance(authority, dict)
        and isinstance(authority.get("contract"), str)
        and authority.get("unit") == "distinct_file"
        and source_oracle.NAME_CONTRACTS.get(authority.get("contract"), (None, None))[1] == "exact",
        "intended-name file metric requires exact declaration source authority",
    )
    _require(eligible or not paths, "failed result has partial top-10 candidates")
    _require(status != "abstained" or not paths, "abstained result has top-10 candidates")
    _require(
        latency_ms is None
        or type(latency_ms) in (int, float)
        and math.isfinite(latency_ms)
        and latency_ms >= 0,
        "invalid query latency",
    )
    return {
        "status": status,
        "eligible": eligible,
        "top10_paths": paths,
        "latency_ms": latency_ms,
        "label_contract": dict(LABEL_CONTRACT),
        "intended_name_file": _score(paths, task["file_judgments"]),
        "intended_original_file": _score(paths, task["gold"]),
    }


def _native_result(
    task: dict[str, Any],
    native: dict[str, Any],
    universe: set[str],
    *,
    route: str,
    where: str,
    timing_available: bool,
) -> dict[str, Any]:
    _require(
        native["route"] == route and native["rank_unit"] == "distinct_file",
        "native route/unit differs",
    )
    status = native["status"]
    _require(status in evaluator.RESULT_STATUSES, "unknown native status")
    candidates = native["candidates"]
    _require(isinstance(candidates, list), "native candidates must be a list")
    scored = status in evaluator.SCORED_STATUSES
    _require(not scored or bool(candidates), "native scored result has no candidates")
    paths = _top10([item["path"] for item in candidates[:10]], universe, where)
    return _result(
        task,
        paths,
        eligible=scored or status == "abstained",
        status=status,
        latency_ms=native["timings"].get("query_latency_ms") if timing_available else None,
    )


def _mean(values: list[float]) -> float | None:
    return statistics.mean(values) if values else None


def _percentile(values: list[float], fraction: float) -> float | None:
    if not values:
        return None
    ordered = sorted(values)
    point = (len(ordered) - 1) * fraction
    lower, upper = math.floor(point), math.ceil(point)
    return ordered[lower] + (ordered[upper] - ordered[lower]) * (point - lower)


def summarize(rows: list[dict[str, Any]]) -> dict[str, Any]:
    """Report operational and successful-call cohorts using evaluator scores."""
    _require(
        all(row.get("label_contract") == LABEL_CONTRACT for row in rows),
        "mixed or missing file label authority",
    )
    eligible = [row for row in rows if row["eligible"]]
    times = [row["latency_ms"] for row in rows if row["latency_ms"] is not None]
    output = {
        "primary_metric": "intended_name_file",
        "label_contract": dict(LABEL_CONTRACT),
        "selected": len(rows),
        "eligible": len(eligible),
        "status_counts": dict(sorted(Counter(row["status"] for row in rows).items())),
        "timing_ms": {
            "count": len(times),
            "sum": sum(times),
            "p50": _percentile(times, 0.5),
            "p95": _percentile(times, 0.95),
        },
    }
    for label in FILE_METRICS:
        output[label] = {
            "operational": {
                metric: _mean([row[label][metric] for row in rows]) for metric in SCORES
            },
            "conditional": {
                metric: _mean([row[label][metric] for row in eligible]) for metric in SCORES
            },
            "hit_count": sum(int(row[label]["hit_at_10"]) for row in rows),
        }
    return output


def _cell_index(cells: list[dict[str, Any]], intent: str) -> dict[str, dict[str, Any]]:
    return _unique([cell for cell in cells if cell["intent"] == intent], "repository", intent)


def _paired_receipts(
    pair_manifest: _JsonInput,
    pair_ledger: _JsonInput,
    continuation_manifest: _JsonInput,
    continuation_ledger: _JsonInput,
    split_root: Path,
) -> tuple[dict[str, tuple[dict[str, Any], dict[str, Any], bool]], _JsonInput]:
    pair, continuation = pair_manifest.value, continuation_manifest.value
    _require(pair_ledger.value["manifest_sha256"] == pair_manifest.sha256, "pair manifest drift")
    _require(
        continuation_ledger.value["manifest_sha256"] == continuation_manifest.sha256
        and continuation["continuation_of_sha256"] == pair_manifest.sha256
        and continuation["source_head"] == pair["source_head"]
        and continuation["runner_sha256"] == pair["runner_sha256"]
        and continuation["searchd_sha256"] == pair["searchd_sha256"],
        "continuation identity differs",
    )
    pair_cells = _cell_index(pair["cells"], INTENT)
    completed: dict[str, tuple[dict[str, Any], bool]] = {}
    for manifest, ledger in ((pair, pair_ledger.value), (continuation, continuation_ledger.value)):
        prefix = manifest["cells"][: len(ledger["rows"])]
        for cell, receipt in zip(prefix, ledger["rows"], strict=True):
            if cell["intent"] != INTENT:
                continue
            repo = cell["repository"]
            _require(repo in pair_cells and repo not in completed, "duplicate pair cell")
            _require(
                (repo, cell["intent"], cell["tasks"], cell["spec_sha256"])
                == (
                    receipt["repository"],
                    receipt["intent"],
                    receipt["tasks"],
                    receipt["spec_sha256"],
                ),
                "pair ledger cell mismatch",
            )
            completed[repo] = receipt, False
    missing = set(pair_cells) - set(completed)
    _require(len(missing) == 1, "expected exactly one split pair cell")
    split_repo = next(iter(missing))
    split_precommit = _read(split_root / "precommit.json")
    precommit = split_precommit.value
    _require(
        precommit["pair_manifest_sha256"] == pair_manifest.sha256
        and precommit["suite_sha256"] == pair_cells[split_repo]["suite_sha256"]
        and precommit["blind_pack_sha256"] == pair_cells[split_repo]["blind_pack_sha256"]
        and precommit["original_spec_sha256"] == pair_cells[split_repo]["spec_sha256"],
        "split cell binding differs",
    )
    completed[split_repo] = {}, True
    paired = {
        repo: (pair_cells[repo], receipt, split) for repo, (receipt, split) in completed.items()
    }
    return paired, split_precommit


def _require_normal_pair_binding(
    suite: dict[str, Any],
    pack: dict[str, Any],
    records: list[tuple[str, dict[str, Any]]],
    published: dict[str, Any],
    verdict: dict[str, Any],
    report_sha256: str,
) -> None:
    """Bind the exact in-memory records used for scoring to the paired report."""
    try:
        merged = run.compose_canonical_record_payloads(suite, pack, records)
    except (run.RunError, KeyError, TypeError, ValueError) as error:
        raise OfflineReportError("native pair record binding differs") from error
    comparisons = verdict.get("comparisons")
    comparison = comparisons[0] if isinstance(comparisons, list) and len(comparisons) == 1 else None
    _require(
        published.get("report_scope") == "paired_independent_file_judgment_diagnostic_v1"
        and published.get("status") == "diagnostic_unqualified"
        and published.get("suite_commitment_sha256") == _canonical_sha(suite)
        and published.get("query_pack_sha256") == _canonical_sha(pack)
        and published.get("runner_record_sha256") == _canonical_sha(merged)
        and published.get("route_provenance") == merged["route_provenance"]
        and verdict.get("states", {}).get("PAIR_VALID") == "pass"
        and isinstance(comparison, dict)
        and comparison.get("baseline_route") == "semble-lexical-file"
        and comparison.get("candidate_route") == "lexical"
        and comparison.get("record_digest") == published["runner_record_sha256"]
        and comparison.get("report_digest") == report_sha256,
        "native pair record binding differs",
    )


def _require_split_native_queries(
    tasks: dict[str, dict[str, Any]],
    pack: dict[str, Any],
    results: dict[str, dict[str, Any]],
    *,
    version: Any,
    route: str,
    where: str,
) -> None:
    packed_tasks = _unique(pack["tasks"], "task_id", where)
    _require(
        set(packed_tasks) == set(tasks)
        and all(
            (packed_tasks[task_id].get("query"), packed_tasks[task_id].get("query_sha256"))
            == (task["query"], task["query_sha256"])
            for task_id, task in tasks.items()
        ),
        "split native pack queries differ: " + where,
    )
    _require(
        type(version) is int
        and version in (*evaluator.RUNNER_LEGACY_SCHEMA_VERSIONS, evaluator.RUNNER_SCHEMA_VERSION),
        "unsupported split native record schema: " + where,
    )
    if version == 3:  # The v3 runner commits the pack but omits per-result query identity.
        return
    for task_id, native in results.items():
        identity = native.get("query_identity")
        query_sha256 = tasks[task_id]["query_sha256"]
        _require(
            isinstance(identity, dict)
            and identity.get("original_query_sha256") == query_sha256
            and (
                version != 5
                or route != "semble-lexical-file"
                or identity.get("submitted_query_sha256") == query_sha256
            ),
            "split native result query differs: " + where + "/" + task_id,
        )


def build(
    pair_root: Path,
    continuation_root: Path,
    split_root: Path,
    split_quanta_root: Path,
    external_root: Path,
) -> dict[str, Any]:
    inputs = {
        "pair_manifest": _read(pair_root / "manifest.json"),
        "pair_ledger": _read(pair_root / "ledger.json"),
        "continuation_manifest": _read(continuation_root / "manifest.json"),
        "continuation_ledger": _read(continuation_root / "ledger.json"),
        "external_manifest": _read(external_root / "manifest.json"),
        "external_ledger": _read(external_root / "ledger.json"),
    }
    paired, split_precommit = _paired_receipts(
        inputs["pair_manifest"],
        inputs["pair_ledger"],
        inputs["continuation_manifest"],
        inputs["continuation_ledger"],
        split_root,
    )
    inputs["split_precommit"] = split_precommit
    external_ledger = inputs["external_ledger"].value
    _require(
        external_ledger["precommit_sha256"] == inputs["external_manifest"].sha256
        and external_ledger["status"] == "diagnostic_unqualified"
        and external_ledger["release_revalidated_after_capture"] is True,
        "external capture custody differs",
    )
    external = inputs["external_manifest"].value
    external_cells = _cell_index(external["cells"], INTENT)
    external_receipts = _cell_index(external_ledger["rows"], INTENT)
    _require(set(paired) == set(external_cells) == set(external_receipts), "cell coverage differs")
    per_query: list[dict[str, Any]] = []
    bindings: list[dict[str, Any]] = []
    for repo in sorted(paired):
        cell, receipt, split = paired[repo]
        ext_cell = external_cells[repo]
        _require(
            (cell["suite_sha256"], cell["blind_pack_sha256"], cell["tasks"])
            == (
                ext_cell["suite_sha256"],
                ext_cell["blind_pack_sha256"],
                ext_cell["tasks"],
            ),
            "pair/external input differs: " + repo,
        )
        spec = _read(
            Path(cell["spec_path"]), commitment=(cell["spec_sha256"], "pair spec differs: " + repo)
        ).value
        suite = _read(
            Path(spec["suite"]), commitment=(cell["suite_sha256"], "suite differs: " + repo)
        ).value
        tasks = _unique(suite["tasks"], "task_id", "suite " + repo)
        _require(len(tasks) == cell["tasks"], "suite task count differs: " + repo)
        universe = {item["path"] for item in suite["file_universe"]}
        _require(len(universe) == len(suite["file_universe"]), "duplicate universe file")
        for task in tasks.values():
            _require(
                task["category"] == INTENT
                and task["answerable"] is True
                and bool(task["gold"])
                and bool(task["file_judgments"])
                and all(row["path"] in universe for row in task["gold"] + task["file_judgments"]),
                "invalid typo gold: " + task["task_id"],
            )
        ext_root = Path(ext_cell["output_root"])
        capture_mismatch = "external capture receipt differs: " + repo
        _require(
            ext_cell["spec_sha256"] == _sha(Path(ext_cell["spec_path"])),
            capture_mismatch,
        )
        capture = _read(
            ext_root / "capture.json",
            commitment=(external_receipts[repo]["capture_summary_sha256"], capture_mismatch),
        ).value
        _require(
            capture["status"] == "diagnostic_unqualified" and capture["tasks"] == len(tasks),
            "external capture incomplete: " + repo,
        )
        by_product: dict[str, dict[str, dict[str, Any]]] = {}
        pair_output = Path(cell["output_root"])
        pair_report = None
        pair_verdict = None
        if not split:
            pair_report = _read(pair_output / PAIR_REPORT)
            pair_verdict = _read(pair_output / "verdict.json")
            _require(
                receipt["verdict_sha256"] == pair_verdict.sha256
                and receipt["report_sha256"] == pair_report.sha256,
                "pair receipt differs: " + repo,
            )
        else:
            split_receipt_input = _read(split_root / "semble-receipt.json")
            inputs["split_semble_receipt"] = split_receipt_input
            split_receipt = split_receipt_input.value
            _require(
                split_precommit.value["failed_pair_ledger_sha256"] == inputs["pair_ledger"].sha256
                and split_receipt["precommit_sha256"] == split_precommit.sha256
                and split_receipt["status"] == "captured"
                and split_receipt["exit_code"] == 0,
                "split receipt differs: " + repo,
            )
            split_quanta_manifest = _read(split_quanta_root / "quanta-manifest.json")
            inputs["split_quanta_manifest"] = split_quanta_manifest
            split_quanta_records = _unique(
                split_quanta_manifest.value["runs"], "record", "split Quanta manifest"
            )
        native_record_sha256: dict[str, str] = {}
        native_record_payloads: list[tuple[str, dict[str, Any]]] = []
        for product, route in (("quanta", "lexical"), ("semble", "semble-lexical-file")):
            record_root = (
                (split_quanta_root if product == "quanta" else split_root) if split else pair_output
            )
            record_path = record_root / (
                "strategy-00-fixed_window_strict/record.json"
                if split and product == "quanta"
                else "semble/record.json"
                if split
                else "rep-00/quanta/strategy-00-fixed_window_strict/record.json"
                if product == "quanta"
                else "rep-00/semble/record.json"
            )
            pack_path = record_root / (
                "quanta-pack.json"
                if split and product == "quanta"
                else "semble-pack.json"
                if split
                else "rep-00/quanta/quanta-pack.json"
                if product == "quanta"
                else "semble-pack.json"
            )
            record = _read(record_path)
            native_record_sha256[product] = record.sha256
            native_record_payloads.append((str(record_path), record.value))
            if split and product == "quanta":
                manifest_entry = split_quanta_records.get(
                    record_path.relative_to(record_root).as_posix()
                )
                _require(
                    manifest_entry is not None
                    and manifest_entry.get("record_digest") == record.sha256
                    and manifest_entry.get("runner_binary_sha256")
                    == inputs["pair_manifest"].value["runner_sha256"],
                    "split Quanta manifest differs: " + repo,
                )
            elif split:
                _require(
                    split_receipt["record_sha256"] == native_record_sha256[product],
                    "split Semble record differs",
                )
            pack = _read(pack_path).value
            _require(
                record.value["query_pack_sha256"] == _canonical_sha(pack),
                "native pack differs: " + repo + "/" + product,
            )
            results = _unique(record.value["results"], "task_id", repo + "/" + product)
            _require(set(results) == set(tasks), "native task coverage differs")
            if split:
                _require_split_native_queries(
                    tasks,
                    pack,
                    results,
                    version=record.value.get("schema_version"),
                    route=route,
                    where=repo + "/" + product,
                )
            product_rows = {}
            for task_id, native in results.items():
                product_rows[task_id] = _native_result(
                    tasks[task_id],
                    native,
                    universe,
                    route=route,
                    where=repo + "/" + product + "/" + task_id,
                    timing_available=not split,
                )
            by_product[product] = product_rows
        if not split:
            combined_pack = _read(Path(spec["query_pack"])).value
            _require_normal_pair_binding(
                suite,
                combined_pack,
                native_record_payloads,
                pair_report.value,
                pair_verdict.value,
                pair_report.sha256,
            )
        for product in ("sourcegraph", "cs", "opengrok"):
            rows_path = ext_root / (product + "_rows.jsonl")
            rows = _unique(
                _jsonl(rows_path, capture["rows_sha256"][product]), "task_id", repo + "/" + product
            )
            _require(set(rows) == set(tasks), "external task coverage differs")
            product_rows = {}
            for task_id, raw in rows.items():
                task = tasks[task_id]
                _require(
                    raw["submitted_query"] == task["query"]
                    and set(raw["gold_paths"])
                    == {item["path"] for item in task["gold"] if item["grade"] > 0},
                    "external query/gold differs: " + repo + "/" + product + "/" + task_id,
                )
                paths = _top10(
                    raw["paths"][:10] if product == "cs" else raw["file_paths_top_10"],
                    universe,
                    repo + "/" + product + "/" + task_id,
                )
                eligible = (
                    raw["exit_code"] == 0
                    if product == "cs"
                    else raw["http_status"] == 200 and raw["error"] is None
                )
                observed_hit = _score(paths, task["gold"])["hit_at_10"]
                _require(
                    bool(observed_hit) == raw["file_hit_at_10"],
                    "external recorded hit differs",
                )
                product_rows[task_id] = _result(
                    task,
                    paths,
                    eligible=eligible,
                    status="success" if eligible else "failed_or_unsupported",
                    latency_ms=raw["elapsed_ms"],
                )
            by_product[product] = product_rows
        bindings.append(
            {
                "repository": repo,
                "suite_sha256": cell["suite_sha256"],
                "task_count": len(tasks),
                "split_protocol": split,
                "native_record_sha256": native_record_sha256,
                "external_rows_sha256": capture["rows_sha256"],
            }
        )
        for task_id, task in tasks.items():
            per_query.append(
                {
                    "repository": repo,
                    "task_id": task_id,
                    "query_family_id": task["query_family_id"],
                    "submitted_query": task["query"],
                    "intended_name": task["intended_name"],
                    "source_strata": _task_source_strata(task),
                    "products": {product: by_product[product][task_id] for product in PRODUCTS},
                }
            )
    groups: dict[str, dict[str, list[dict[str, Any]]]] = defaultdict(
        lambda: {product: [] for product in PRODUCTS}
    )
    for row in per_query:
        for group in (
            "overall",
            "literal_relation/" + row["source_strata"]["literal_relation"],
            "surviving_components/" + row["source_strata"]["surviving_components"],
            "joint/"
            + row["source_strata"]["literal_relation"]
            + "/"
            + row["source_strata"]["surviving_components"],
        ):
            for product in PRODUCTS:
                groups[group][product].append(row["products"][product])
    summaries = {
        group: {product: summarize(rows) for product, rows in products.items()}
        for group, products in sorted(groups.items())
    }
    return {
        "schema": "identifier_robustness_five_product_offline_strata_v2",
        "primary_metric": "intended_name_file",
        "label_contract": dict(LABEL_CONTRACT),
        "status": "diagnostic_unqualified",
        "execution": "offline_replay_of_existing_captures",
        "native_split_timing_scope": "split_cell_query_timings_excluded",
        "intent": INTENT,
        "source_strata_policy": identifier_robustness_suite.TYPO_SOURCE_STRATA_POLICY,
        "report_tool_sha256": _sha(Path(__file__)),
        "strata_generator_sha256": _sha(Path(identifier_robustness_suite.__file__)),
        "evaluator_sha256": _sha(Path(evaluator.__file__)),
        "producer_source_head": inputs["pair_manifest"].value["source_head"],
        "external_adapter_source_head": external["source_head"],
        "input_sha256": {name: data.sha256 for name, data in inputs.items()},
        "cell_bindings": bindings,
        "task_count": len(per_query),
        "summaries": summaries,
        "per_query": per_query,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    for name in (
        "pair_root",
        "continuation_root",
        "split_root",
        "split_quanta_root",
        "external_root",
        "output",
    ):
        parser.add_argument("--" + name.replace("_", "-"), required=True, type=Path)
    args = parser.parse_args()
    output = args.output.resolve()
    checkout = Path(__file__).resolve().parents[3]
    _require(output.is_absolute() and not output.exists(), "output must be a new absolute file")
    _require(not output.is_relative_to(checkout), "output must be outside source checkout")
    result = build(
        args.pair_root,
        args.continuation_root,
        args.split_root,
        args.split_quanta_root,
        args.external_root,
    )
    digest = hashlib.sha256()
    encoder = json.JSONEncoder(ensure_ascii=False, sort_keys=True, indent=2, allow_nan=False)
    with output.open("xb") as stream:
        for chunk in encoder.iterencode(result):
            raw = chunk.encode("utf-8")
            stream.write(raw)
            digest.update(raw)
        stream.write(b"\n")
        digest.update(b"\n")
    print(
        json.dumps(
            {
                "status": result["status"],
                "tasks": result["task_count"],
                "sha256": digest.hexdigest(),
            },
            sort_keys=True,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
