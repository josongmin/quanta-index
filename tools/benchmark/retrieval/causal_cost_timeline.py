"""Validate one canonical causal JSONL capture and export a bounded waterfall.

Writer order is checked separately from monotonic timestamps. A missing footer,
open span, or explicit recorder loss is partial evidence; malformed complete
rows and contradictory footer accounting are invalid evidence.
"""

from __future__ import annotations

import argparse
import copy
import hashlib
import heapq
import io
import json
import os
from collections import Counter
from pathlib import Path
from typing import Any, BinaryIO

from jsonschema import Draft202012Validator, ValidationError

from tools.benchmark.evidence import _consume_regular_file

SCHEMA = Path(__file__).with_name("causal_timeline.schema.json")
MAX_LINE_BYTES = 1_048_576
MAX_CAPTURE_BYTES = 128 * 1024 * 1024
MAX_CONFIGURED_CAPTURE_BYTES = 1_073_741_824
JS_SAFE_INTEGER = (1 << 53) - 1
U64_MAX = (1 << 64) - 1
MANAGED_INSTALL_CENSUS_KINDS = frozenset(
    {"catalog_registration", "catalog_edge", "storage_cas_reuse"}
)
MANAGED_INSTALL_CUSTODY_STAGES = frozenset({"managed_object_confirm", "managed_object_advance"})
NATIVE_IO_SUMMARY_COUNTERS = frozenset({"sync_calls", "sync_failures", "sync_elapsed_ns"})
TEXT_COLD_SHAPE_COUNTERS = frozenset(
    {
        "text_case_occurrences",
        "text_unique_canonical_terms",
        "text_occurrence_key_bytes",
        "text_unique_key_bytes",
        "text_cold_alias_owners",
        "text_cold_direct_owners",
        "text_cold_sql_owners",
        "text_cold_empty_owners",
        "text_shape_complete_owners",
    }
)
TEXT_OCCURRENCE_DIFF_COUNTERS = frozenset(
    {
        "text_occurrence_prior_validation_attempts",
        "text_occurrence_next_validation_attempts",
        "text_occurrence_ram_reuses",
        "text_occurrence_spill_reuses",
        "text_occurrence_equal_reuses",
        "text_occurrence_validation_failures",
    }
)
RETAINED_PAGE_WORK_STAGE = "query_retained_page_work"
RETAINED_PAGE_COUNTERS = frozenset(
    {
        "retained_page_posting_steps",
        "retained_page_posting_hits",
        "retained_page_source_body_reads",
        "retained_page_rank_capacity_bytes",
        "retained_page_rank_used_bytes",
        "retained_page_rank_invalid",
    }
)
MAP_ROOT_REUSE_COUNTERS = frozenset(
    {"map_root_reuse_candidates", "map_root_reuses", "map_root_builds"}
)
MANAGED_EXTERNAL_CHILD_COUNTERS = frozenset(
    {
        "managed_object_external_child_references",
        "managed_object_unique_external_children",
        "managed_object_guarded_repeated_external_children",
    }
)
MANAGED_REUSED_EXTERNAL_CHILD_COUNTER = "managed_object_reused_external_child_validations"
MANAGED_CROSS_GROUP_CHILD_COUNTERS = frozenset(
    {
        "managed_object_cross_group_external_child_overlap",
        "managed_object_cross_group_repeated_child_path_checks",
        "managed_object_child_path_checks",
    }
)
MAP_INPUT_NEXT_COUNTERS = frozenset(
    {
        "map_input_next_absent_values",
        "map_input_next_object_values",
        "map_input_next_inline_values",
        "map_input_next_inline_data_bytes",
        "map_input_next_inline_child_refs",
        "map_input_next_wire_bytes",
    }
)
OBJECT_PORT_READ_ROUTES = ("object_port_get", "object_port_retained")
OBJECT_PORT_READ_COUNTERS = frozenset(
    f"{route}_{measure}"
    for route in OBJECT_PORT_READ_ROUTES
    for measure in ("calls", "succeeded", "wire_bytes")
)
BM25_AGGREGATE_STAGES = {
    "bm25_census_aggregate": "bm25_census_build",
    "bm25_boundary_aggregate": "bm25_boundary",
    "bm25_live_build_aggregate": "bm25_live_build",
}
SQLITE_SYNC_MUTATION_COUNTERS = frozenset(
    {
        "sqlite_sync_overwrite",
        "sqlite_sync_growth",
        "sqlite_sync_truncate",
        "sqlite_sync_create",
        "sqlite_sync_no_mutation",
        "sqlite_sync_unclassified",
    }
)
SQLITE_WRITE_COUNTERS = frozenset(
    {
        "sqlite_write_calls",
        "sqlite_write_requested_bytes",
        "sqlite_write_failures",
        "sqlite_wal_write_calls",
        "sqlite_main_write_calls",
        "sqlite_other_write_calls",
    }
)
THREAD_CPU_COUNTERS = frozenset({"thread_cpu_ns"})
ANN_QUERY_STAGES = frozenset(
    {"query_ann_file_set", "query_ann_hydrate", "query_ann_open", "query_ann_candidate"}
)
THREAD_CPU_STAGES = frozenset(
    {
        "native_source_apply",
        "native_source_owner_prepare",
        "native_source_path_validate",
        "native_source_map_apply",
        "lexical_build",
        "native_text_inventory_prepare",
        "native_text_inventory_map_apply",
        "native_text_inventory_diff",
        "native_text_inventory_read",
        "native_text_occurrence_read",
        "native_text_posting_edit",
        "native_text_postings",
        "native_text_root",
        "native_coverage_scan",
        "native_coverage_map_apply",
        "native_coverage_save",
        "native_member_assemble",
        "native_work_seal",
        "native_publish",
        "compaction",
    }
)
THREAD_CPU_V5_STAGES = THREAD_CPU_STAGES | frozenset(
    {
        "managed_object_reserve",
        "managed_object_confirm",
        "managed_object_install",
        "managed_object_advance",
    }
)
THREAD_CPU_V5_SQLITE_LANES = frozenset({*range(3, 9), 11, 12, 15, 16, 21, 25, 26})
THREAD_CPU_V5_MAP_APPLY_LANES = frozenset(range(6))
SQLITE_WRITE_BOUNDARY_COUNTERS = frozenset(
    {
        "sqlite_write_admission_calls",
        "sqlite_write_admission_refusals",
        "sqlite_write_admission_elapsed_ns",
        "sqlite_write_lower_envelope_elapsed_ns",
        "sqlite_write_post_callback_elapsed_ns",
        "sqlite_write_post_callback_refusals",
    }
)
SQLITE_CACHE_COUNTERS = frozenset(
    {
        "sqlite_cache_hits",
        "sqlite_cache_misses",
        "sqlite_cache_writes",
        "sqlite_cache_spills",
    }
)
SQLITE_CACHE_OWNER_SPANS = frozenset({("catalog_lock_hold", 0), ("native_text_posting_edit", 35)})
SQLITE_WRITER_SETTINGS_COUNTERS = frozenset(
    {
        "sqlite_page_size_bytes",
        "sqlite_cache_size_magnitude",
        "sqlite_cache_size_is_kib",
        "sqlite_cache_spill_pages",
        "sqlite_wal_autocheckpoint_pages",
    }
)
SQLITE_CACHE_HEALTH_CODES = frozenset({"counter_unavailable", "counter_regressed"})
OBJECT_INSTALL_PHASES = frozenset(
    {
        "child_validation",
        "namespace_and_create",
        "write",
        "file_sync",
        "publish_and_retire",
        "directory_sync",
        "barrier",
        "settlement",
        "existing",
        "namespace_validation",
        "writer_create",
        "writer_ticket_prepare",
        "writer_open",
        "writer_created_witness",
    }
)
EXECUTION_BINDING_WIDTHS = {
    "source_revision": 40,
    "binary_sha256": 64,
    "summary_sha256": 64,
    "tier_manifest_sha256": 64,
    "timeline_sha256": 64,
    "stderr_sha256": 64,
    "timeline_capture_id": 32,
}


class CausalSyntaxError(ValueError):
    """A final unterminated row may be an interrupted JSON write."""


class _BoundedLines:
    """Read and hash each exact binary row once, within both declared bounds."""

    def __init__(self, stream: BinaryIO, max_capture_bytes: int) -> None:
        self.stream = stream
        self.max_capture_bytes = max_capture_bytes
        self.bytes_read = 0
        self.digest = hashlib.sha256()

    def next(self, line_cap: int, label: str) -> tuple[bytes, bool] | None:
        remaining = self.max_capture_bytes - self.bytes_read
        raw = self.stream.readline(min(line_cap + 2, remaining + 1))
        if not raw:
            return None
        if len(raw) > remaining:
            raise ValueError("causal timeline exceeds offline replay byte bound")
        self.bytes_read += len(raw)
        self.digest.update(raw)
        terminated = raw.endswith(b"\n")
        line = raw[:-1] if terminated else raw
        if len(line) > line_cap:
            if label == "header":
                raise ValueError("causal timeline header exceeds maximum line size")
            raise ValueError(f"causal timeline {label} exceeds declared record cap")
        return line, terminated


def _unique_pairs(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    result: dict[str, Any] = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate JSON key: {key}")
        result[key] = value
    return result


def _reject_constant(value: str) -> None:
    raise ValueError(f"non-finite JSON constant: {value}")


def _dispatch_validators(
    schema: dict[str, Any],
) -> tuple[dict[str, Draft202012Validator], dict[str, Draft202012Validator]]:
    """Select only schema branches proved disjoint by required string constants.

    An altered schema shape falls back to the original complete validator. The
    selected schemas retain the canonical definitions and every branch rule.
    """
    if set(schema) != {"$schema", "$id", "title", "description", "oneOf", "$defs"}:
        return {}, {}
    definitions = schema["$defs"]
    record_refs = schema["oneOf"]
    if not isinstance(record_refs, list) or len(record_refs) != 3:
        return {}, {}
    records: dict[str, Draft202012Validator] = {}
    for reference in record_refs:
        if not isinstance(reference, dict) or len(reference) != 1:
            return {}, {}
        ref = reference.get("$ref")
        if not isinstance(ref, str) or not ref.startswith("#/$defs/"):
            return {}, {}
        branch = definitions.get(ref.removeprefix("#/$defs/"))
        if not isinstance(branch, dict) or branch.get("type") != "object":
            return {}, {}
        if branch.get("additionalProperties") is not False or "record_type" not in branch.get(
            "required", []
        ):
            return {}, {}
        key = branch.get("properties", {}).get("record_type", {}).get("const")
        if not isinstance(key, str) or key in records:
            return {}, {}
        selected = dict(schema)
        selected.pop("oneOf")
        selected["$ref"] = ref
        records[key] = Draft202012Validator(selected)
    if set(records) != {"header", "event", "footer"}:
        return {}, {}

    event = definitions["event"]
    kind_schema = event["properties"].get("kind")
    if "kind" not in event["required"] or not isinstance(kind_schema, dict):
        return {}, {}
    kind_refs = kind_schema.get("oneOf")
    if set(kind_schema) != {"oneOf"} or not isinstance(kind_refs, list):
        return {}, {}
    kinds: dict[str, Draft202012Validator] = {}
    for reference in kind_refs:
        if not isinstance(reference, dict) or len(reference) != 1:
            return {}, {}
        ref = reference.get("$ref")
        if not isinstance(ref, str) or not ref.startswith("#/$defs/"):
            return {}, {}
        branch = definitions.get(ref.removeprefix("#/$defs/"))
        if not isinstance(branch, dict) or branch.get("type") != "object":
            return {}, {}
        if branch.get("additionalProperties") is not False or "type" not in branch.get(
            "required", []
        ):
            return {}, {}
        key = branch.get("properties", {}).get("type", {}).get("const")
        if not isinstance(key, str) or key in kinds:
            return {}, {}
        selected = dict(schema)
        selected.pop("oneOf")
        selected["$ref"] = "#/$defs/event"
        selected_defs = dict(definitions)
        selected_event = dict(event)
        selected_properties = dict(event["properties"])
        selected_properties["kind"] = reference
        selected_event["properties"] = selected_properties
        selected_defs["event"] = selected_event
        selected["$defs"] = selected_defs
        kinds[key] = Draft202012Validator(selected)
    if len(kinds) != len(kind_refs):
        return {}, {}
    return records, kinds


def _selected_validator(
    record: Any,
    fallback: Draft202012Validator,
    dispatch: tuple[dict[str, Draft202012Validator], dict[str, Draft202012Validator]],
) -> Draft202012Validator:
    if isinstance(record, list) and len(record) == 5 and record[0] == "e":
        kind = record[4]
        if isinstance(kind, list) and kind and isinstance(kind[0], str):
            return dispatch[1].get(kind[0], fallback)
        if isinstance(kind, dict) and isinstance(kind.get("type"), str):
            return dispatch[1].get(kind["type"], fallback)
        return fallback
    if not isinstance(record, dict):
        return fallback
    record_type = record.get("record_type")
    if record_type == "event":
        kind = record.get("kind")
        if isinstance(kind, dict) and isinstance(kind.get("type"), str):
            return dispatch[1].get(kind["type"], fallback)
        return fallback
    if isinstance(record_type, str):
        return dispatch[0].get(record_type, fallback)
    return fallback


def _decode_record(
    raw: bytes,
    validator: Draft202012Validator,
    dispatch: tuple[dict[str, Draft202012Validator], dict[str, Draft202012Validator]],
    line_no: int,
    version: int,
) -> dict[str, Any]:
    try:
        record = json.loads(
            raw.decode("utf-8"),
            object_pairs_hook=_unique_pairs,
            parse_constant=_reject_constant,
        )
        _selected_validator(record, validator, dispatch).validate(record)
        if version == 5:
            _reject_v5_noninteger_numbers(record)
    except (UnicodeError, json.JSONDecodeError) as error:
        raise CausalSyntaxError(f"invalid causal timeline row {line_no}: {error}") from error
    except (ValidationError, ValueError) as error:
        raise ValueError(f"invalid causal timeline row {line_no}: {error}") from error
    if isinstance(record, list):
        return _normalize_v5_event(record)
    if not isinstance(record, dict):
        raise ValueError(f"invalid causal timeline row {line_no}: object required")
    return record


def _reject_v5_noninteger_numbers(record: Any) -> None:
    # This schema has no floating-point fields. JSON Schema's `integer` also
    # accepts 1.0, whereas the Rust u64/u32 decoder accepts only JSON integers.
    pending = [record]
    while pending:
        value = pending.pop()
        if type(value) is float:
            raise ValueError("V5 numeric field is not an exact JSON integer")
        if isinstance(value, dict):
            pending.extend(value.values())
        elif isinstance(value, list):
            pending.extend(value)


def _v5_integer(value: Any, label: str) -> int:
    if type(value) is not int:
        raise ValueError(f"V5 {label} is not an exact JSON integer")
    return value


def _normalize_v5_event(record: list[Any]) -> dict[str, Any]:
    """Convert one already-validated V5 wire event to the existing semantic shape."""
    _, output_seq, capture_id, ts_ns, wire_kind = record
    _v5_integer(output_seq, "output sequence")
    _v5_integer(ts_ns, "timestamp")
    if isinstance(wire_kind, dict):
        kind = wire_kind
        if "span_id" in kind:
            _v5_integer(kind["span_id"], "rare kind span ID")
    elif wire_kind[0] == "b":
        _, span_id, parent_span_id, stage, lane_id, root_kind = wire_kind
        _v5_integer(span_id, "begin span ID")
        if parent_span_id is not None:
            _v5_integer(parent_span_id, "parent span ID")
        _v5_integer(lane_id, "lane ID")
        kind = {"type": "span_begin", "span_id": span_id, "stage": stage, "lane_id": lane_id}
        if parent_span_id is not None:
            kind["parent_span_id"] = parent_span_id
        if root_kind is not None:
            kind["root_kind"] = root_kind
    elif wire_kind[0] == "e":
        _, span_id, outcome, error_code = wire_kind
        _v5_integer(span_id, "end span ID")
        if error_code is not None:
            _v5_integer(error_code, "error code")
        if (outcome in ("error", "cancelled")) != (error_code is not None):
            raise ValueError("V5 span end outcome and error code disagree")
        kind = {"type": "span_end", "span_id": span_id, "outcome": outcome}
        if error_code is not None:
            kind["error_code"] = error_code
    else:
        _, span_id, key, value = wire_kind
        _v5_integer(span_id, "counter span ID")
        _v5_integer(value, "counter value")
        kind = {"type": "counter", "span_id": span_id, "key": key, "value": value}
    return {
        "record_type": "event",
        "output_seq": output_seq,
        "capture_id": capture_id,
        "ts_ns": ts_ns,
        "kind": kind,
    }


def _dispatch_v5_validators(
    schema: dict[str, Any],
) -> tuple[dict[str, Draft202012Validator], dict[str, Draft202012Validator]]:
    """Keep the exact V5 schema, selecting one disjoint kind branch per event."""
    definitions = schema["$defs"]
    references = definitions["event"]["prefixItems"][4]["oneOf"]
    kinds: dict[str, Draft202012Validator] = {}
    for reference in references:
        name = reference["$ref"].removeprefix("#/$defs/")
        branch = definitions[name]
        key = (
            branch["prefixItems"][0]["const"]
            if name in ("spanBeginV5", "spanEndV5", "counterV5")
            else branch["properties"]["type"]["const"]
        )
        selected = dict(schema)
        selected_defs = dict(definitions)
        selected_event = dict(definitions["event"])
        selected_items = list(selected_event["prefixItems"])
        selected_items[4] = reference
        selected_event["prefixItems"] = selected_items
        selected_defs["event"] = selected_event
        selected["$defs"] = selected_defs
        kinds[key] = Draft202012Validator(selected)
    return {}, kinds


def _schema_for_version(schema: dict[str, Any], version: int) -> dict[str, Any]:
    selected = copy.deepcopy(schema)
    for record_type in ("header", "footer"):
        selected["$defs"][record_type]["properties"]["schema_version"]["const"] = version
    if version < 5:
        selected["$defs"]["event"] = selected["$defs"]["legacyEvent"]
        for stage in ANN_QUERY_STAGES | {RETAINED_PAGE_WORK_STAGE}:
            selected["$defs"]["spanBegin"]["properties"]["stage"]["enum"].remove(stage)
        selected["$defs"]["spanBegin"]["properties"]["stage"]["enum"].remove(
            "managed_object_install"
        )
        selected["$defs"]["spanBegin"]["properties"]["stage"]["enum"].remove(
            "managed_object_advance"
        )
        selected["$defs"]["spanBegin"]["properties"]["stage"]["enum"].remove("map_apply")
        selected["$defs"]["counterKey"]["enum"] = [
            key
            for key in selected["$defs"]["counterKey"]["enum"]
            if key
            not in (
                MAP_ROOT_REUSE_COUNTERS
                | MAP_INPUT_NEXT_COUNTERS
                | OBJECT_PORT_READ_COUNTERS
                | TEXT_COLD_SHAPE_COUNTERS
                | RETAINED_PAGE_COUNTERS
                | MANAGED_EXTERNAL_CHILD_COUNTERS
                | MANAGED_CROSS_GROUP_CHILD_COUNTERS
                | {MANAGED_REUSED_EXTERNAL_CHILD_COUNTER}
            )
        ]
    if version < 4:
        selected["$defs"]["event"]["properties"]["kind"]["oneOf"] = [
            reference
            for reference in selected["$defs"]["event"]["properties"]["kind"]["oneOf"]
            if reference["$ref"] != "#/$defs/ownedRenewalRefusal"
        ]
        selected["$defs"]["counterKey"]["enum"] = [
            key
            for key in selected["$defs"]["counterKey"]["enum"]
            if key
            not in (
                SQLITE_SYNC_MUTATION_COUNTERS
                | SQLITE_WRITE_COUNTERS
                | THREAD_CPU_COUNTERS
                | SQLITE_WRITE_BOUNDARY_COUNTERS
                | SQLITE_CACHE_COUNTERS
                | SQLITE_WRITER_SETTINGS_COUNTERS
            )
        ]
        selected["$defs"]["health"]["properties"]["code"]["enum"] = [
            code
            for code in selected["$defs"]["health"]["properties"]["code"]["enum"]
            if code not in SQLITE_CACHE_HEALTH_CODES
        ]
    if version == 1:
        selected["$defs"]["counterKey"]["enum"].remove("compacted_segments")
        selected["$defs"]["event"]["properties"]["kind"]["oneOf"] = [
            reference
            for reference in selected["$defs"]["event"]["properties"]["kind"]["oneOf"]
            if reference["$ref"]
            not in (
                "#/$defs/syncAggregate",
                "#/$defs/objectKindAggregate",
                "#/$defs/adoptionGroupAggregate",
                "#/$defs/bm25CensusAggregate",
                "#/$defs/bm25BoundaryAggregate",
                "#/$defs/bm25LiveBuildAggregate",
                "#/$defs/annRegionObservation",
                "#/$defs/sqliteSyncObservation",
            )
        ]
    elif version == 2:
        selected["$defs"]["event"]["properties"]["kind"]["oneOf"] = [
            reference
            for reference in selected["$defs"]["event"]["properties"]["kind"]["oneOf"]
            if reference["$ref"]
            not in (
                "#/$defs/annRegionObservation",
                "#/$defs/sqliteSyncObservation",
            )
        ]
    return selected


def _validate_sqlite_sync_observation(observation: dict[str, Any]) -> None:
    results = ("full_result", "posix_result")
    errnos = ("full_errno", "posix_errno")
    if not observation["observed"] and (
        observation["same_native_fd"]
        or observation["full_requested"]
        or observation["full_default_syscall"]
        or any(observation[key] is not None for key in (*results, *errnos))
    ):
        raise ValueError("unobserved SQLite sync has observed syscall evidence")
    if not observation["full_requested"] and (
        observation["full_result"] is not None or observation["full_errno"] is not None
    ):
        raise ValueError("SQLite full sync result without request")
    if observation["full_default_syscall"] and observation["full_result"] is None:
        raise ValueError("SQLite default full syscall without an attempt")
    for result_key, errno_key in zip(results, errnos, strict=True):
        result = observation[result_key]
        errno = observation[errno_key]
        if result not in (None, -1, 0):
            raise ValueError("SQLite sync syscall result outside zero or minus one")
        if (result is None) != (errno is None):
            raise ValueError("SQLite sync result and errno presence disagree")
        if result == 0 and errno != 0:
            raise ValueError("SQLite sync successful syscall has nonzero errno")
        if result == -1 and errno == 0:
            raise ValueError("SQLite sync failed syscall has zero errno")
    if observation["full_result"] == 0 and observation["posix_result"] is not None:
        raise ValueError("SQLite full sync succeeded but POSIX fallback was attempted")
    if observation["full_result"] == -1 and observation["posix_result"] is None:
        raise ValueError("SQLite full sync failed without POSIX fallback")


def parse(raw: bytes, *, max_capture_bytes: int = MAX_CAPTURE_BYTES) -> dict[str, Any]:
    """Parse resident bytes through the canonical bounded stream parser."""
    return parse_stream(io.BytesIO(raw), max_capture_bytes=max_capture_bytes)


def parse_stream(stream: BinaryIO, *, max_capture_bytes: int = MAX_CAPTURE_BYTES) -> dict[str, Any]:
    """Return validated spans, links, counters, coverage and a precise status."""
    if (
        type(max_capture_bytes) is not int
        or max_capture_bytes <= 0
        or max_capture_bytes > MAX_CONFIGURED_CAPTURE_BYTES
    ):
        raise ValueError("causal capture byte bound must be a positive integer at most 1 GiB")
    lines = _BoundedLines(stream, max_capture_bytes)
    first = lines.next(MAX_LINE_BYTES, "header")
    if first is None:
        raise ValueError("empty causal timeline")
    header_line, _header_terminated = first
    if not header_line:
        raise ValueError("causal timeline header missing")
    schema = json.loads(SCHEMA.read_text())
    try:
        header_probe = json.loads(
            header_line.decode("utf-8"),
            object_pairs_hook=_unique_pairs,
            parse_constant=_reject_constant,
        )
    except (UnicodeError, json.JSONDecodeError, ValueError) as error:
        raise ValueError(f"invalid causal timeline header: {error}") from error
    version = header_probe.get("schema_version") if isinstance(header_probe, dict) else None
    if type(version) is not int or version not in (1, 2, 3, 4, 5):
        raise ValueError("unsupported causal timeline schema version")
    validator = Draft202012Validator(_schema_for_version(schema, version))
    dispatch = (
        _dispatch_v5_validators(validator.schema)
        if version == 5
        else _dispatch_validators(validator.schema)
    )
    header = _decode_record(header_line, validator, dispatch, 1, version)
    if header["record_type"] != "header":
        raise ValueError("causal timeline must start with header")
    cap = header["max_record_bytes"]
    footer: dict[str, Any] | None = None
    truncated_tail = not _header_terminated
    event_count = 0
    line_no = 1
    capture_id = header["capture_id"]
    spans: dict[int, dict[str, Any]] = {}
    pending_ends: dict[int, dict[str, Any]] = {}
    links: list[dict[str, Any]] = []
    counters: list[dict[str, Any]] = []
    ann_region_observations: list[dict[str, Any]] = []
    sqlite_sync_observations: list[dict[str, Any]] = []
    object_install_aggregates: list[dict[str, Any]] = []
    managed_install_census_events: list[dict[str, Any]] = []
    sync_aggregates: list[dict[str, Any]] = []
    object_kind_aggregates: list[dict[str, Any]] = []
    adoption_group_aggregates: list[dict[str, Any]] = []
    bm25_census_aggregates: list[dict[str, Any]] = []
    bm25_boundary_aggregates: list[dict[str, Any]] = []
    bm25_live_build_aggregates: list[dict[str, Any]] = []
    owned_renewal_refusals: list[dict[str, Any]] = []
    identities: dict[int, dict[str, Any]] = {}
    identity_times: dict[int, int] = {}
    health: list[dict[str, Any]] = []
    phase_names: dict[int, str] = {}
    phase_times: dict[int, int] = {}
    orphan_events = 0
    last_ts = header["started_ns"]
    while row := lines.next(cap, f"row {line_no + 1}"):
        line_no += 1
        line, terminated = row
        if not line:
            raise ValueError(f"blank causal timeline row {line_no}")
        try:
            record = _decode_record(line, validator, dispatch, line_no, version)
        except CausalSyntaxError:
            if not terminated:
                if footer is not None:
                    raise ValueError("causal data follows footer") from None
                truncated_tail = True
                break
            raise
        if not terminated:
            truncated_tail = True
        if footer is not None:
            raise ValueError("causal data follows footer")
        if record["record_type"] == "footer":
            footer = record
            continue
        if record["record_type"] != "event":
            raise ValueError("header/footer occurs inside causal event stream")
        event_count += 1
        seq, event = event_count, record
        if event["output_seq"] != seq:
            raise ValueError(f"causal output sequence gap at row {seq}")
        if event["capture_id"] != capture_id:
            raise ValueError("causal event capture ID changed")
        kind = event["kind"]
        event_type = kind["type"]
        if event["ts_ns"] < header["started_ns"]:
            raise ValueError("causal event precedes capture clock origin")
        last_ts = max(last_ts, event["ts_ns"])
        if event_type == "span_begin":
            span_id = kind["span_id"]
            if span_id in spans:
                raise ValueError(f"duplicate span begin: {span_id}")
            spans[span_id] = {
                "span_id": span_id,
                "parent_span_id": kind.get("parent_span_id"),
                "root_kind": kind.get("root_kind"),
                "stage": kind["stage"],
                "lane_id": kind["lane_id"],
                "start_ns": event["ts_ns"],
                "end_ns": None,
                "outcome": None,
                "counters": {},
                "bm25_aggregates": [],
            }
            if span_id in pending_ends:
                spans[span_id].update(pending_ends.pop(span_id))
        elif event_type == "span_end":
            span_id = kind["span_id"]
            if span_id in pending_ends or (
                span_id in spans and spans[span_id]["end_ns"] is not None
            ):
                raise ValueError(f"duplicate span end: {span_id}")
            end = {"end_ns": event["ts_ns"], "outcome": kind["outcome"]}
            if span_id in spans:
                spans[span_id].update(end)
            else:
                pending_ends[span_id] = end
        elif event_type == "counter":
            counters.append(
                {
                    "span_id": kind["span_id"],
                    "key": kind["key"],
                    "value": kind["value"],
                    "ts_ns": event["ts_ns"],
                }
            )
            span = spans.get(kind["span_id"])
            if span is None:
                if kind["key"] in RETAINED_PAGE_COUNTERS:
                    raise ValueError("retained page counter has no existing owner span")
                if kind["key"] in TEXT_OCCURRENCE_DIFF_COUNTERS:
                    raise ValueError("text occurrence Diff counter has no existing owner span")
                if kind["key"] in MAP_ROOT_REUSE_COUNTERS:
                    raise ValueError("map root reuse counter has no existing owner span")
                if kind["key"] in MAP_INPUT_NEXT_COUNTERS:
                    raise ValueError("map input next counter has no existing owner span")
                if kind["key"] in OBJECT_PORT_READ_COUNTERS:
                    raise ValueError("object port read counter has no existing owner span")
                if (
                    kind["key"]
                    in (MANAGED_EXTERNAL_CHILD_COUNTERS | MANAGED_CROSS_GROUP_CHILD_COUNTERS)
                    or kind["key"] == MANAGED_REUSED_EXTERNAL_CHILD_COUNTER
                ):
                    raise ValueError("managed external child counter has no existing owner span")
                if kind["key"] in THREAD_CPU_COUNTERS:
                    raise ValueError("thread CPU counter has no existing owner span")
                if kind["key"] in (
                    SQLITE_SYNC_MUTATION_COUNTERS
                    | SQLITE_CACHE_COUNTERS
                    | SQLITE_WRITER_SETTINGS_COUNTERS
                ):
                    raise ValueError("SQLite diagnostic counter has no existing owner span")
                orphan_events += 1
                continue
            key = kind["key"]
            if key in RETAINED_PAGE_COUNTERS and (
                span["stage"] != RETAINED_PAGE_WORK_STAGE
                or span["lane_id"] != 0
                or span["end_ns"] is not None
                or key in span["counters"]
            ):
                raise ValueError("invalid retained page counter owner or duplicate")
            if key in TEXT_COLD_SHAPE_COUNTERS and key in span["counters"]:
                raise ValueError("text shape counter is duplicated")
            if key in TEXT_OCCURRENCE_DIFF_COUNTERS:
                if (
                    version != 5
                    or span["stage"] != "native_text_inventory_diff"
                    or span["lane_id"] != 2
                ):
                    raise ValueError(
                        "text occurrence Diff counter targets wrong version, stage or lane"
                    )
                if span["end_ns"] is not None:
                    raise ValueError("text occurrence Diff counter follows span end")
                if key in span["counters"]:
                    raise ValueError("text occurrence Diff counter is duplicated")
            if key in MAP_ROOT_REUSE_COUNTERS:
                if version != 5 or span["stage"] != "map_apply" or span["lane_id"] != 0:
                    raise ValueError("map root reuse counter targets wrong version, stage or lane")
                if span["end_ns"] is not None:
                    raise ValueError("map root reuse counter follows span end")
                if key in span["counters"]:
                    raise ValueError("map root reuse counter is duplicated")
            if key in MAP_INPUT_NEXT_COUNTERS:
                if version != 5 or span["stage"] != "map_apply" or span["lane_id"] != 0:
                    raise ValueError("map input next counter targets wrong version, stage or lane")
                if span["end_ns"] is not None:
                    raise ValueError("map input next counter follows span end")
                if key in span["counters"]:
                    raise ValueError("map input next counter is duplicated")
            if (
                key in (MANAGED_EXTERNAL_CHILD_COUNTERS | MANAGED_CROSS_GROUP_CHILD_COUNTERS)
                or key == MANAGED_REUSED_EXTERNAL_CHILD_COUNTER
            ):
                if (
                    version != 5
                    or span["stage"] != "managed_object_install"
                    or span["lane_id"] != 3
                ):
                    raise ValueError("managed external child counter targets wrong owner span")
                if span["end_ns"] is not None:
                    raise ValueError("managed external child counter follows span end")
                if key in span["counters"]:
                    raise ValueError("managed external child counter is duplicated")
            if key in OBJECT_PORT_READ_COUNTERS and (
                version != 5
                or span["stage"] not in ("native_source_apply", "build_prepare")
                or span["lane_id"] != 3
                or span["end_ns"] is not None
                or key in span["counters"]
            ):
                raise ValueError("invalid object port read counter owner or duplicate")
            if (
                version >= 2
                and key in NATIVE_IO_SUMMARY_COUNTERS
                and span["stage"] == "operation"
                and span["parent_span_id"] is None
                and span["end_ns"] is not None
            ):
                raise ValueError("native IO summary counter follows operation end")
            if key in THREAD_CPU_COUNTERS:
                stage = span["stage"]
                map_apply_lane = (
                    version == 5
                    and stage == "map_apply"
                    and span["lane_id"] in THREAD_CPU_V5_MAP_APPLY_LANES
                )
                if map_apply_lane and span["lane_id"] != 0:
                    parent = spans.get(span["parent_span_id"])
                    map_apply_lane = bool(
                        parent
                        and parent["stage"] == "map_apply"
                        and parent["lane_id"] == (1 if span["lane_id"] == 2 else 0)
                    )
                allowed = (
                    stage in (THREAD_CPU_V5_STAGES if version == 5 else THREAD_CPU_STAGES)
                    or (
                        version == 5
                        and stage == "sqlite_work"
                        and span["lane_id"] in THREAD_CPU_V5_SQLITE_LANES
                    )
                    or map_apply_lane
                )
                if not allowed:
                    raise ValueError("thread CPU counter targets wrong stage")
                if key in span["counters"]:
                    raise ValueError("thread CPU counter is duplicated")
            previous = span["counters"].get(key, 0)
            total = previous + kind["value"]
            if total > (1 << 64) - 1:
                raise ValueError("causal counter aggregate exceeds u64")
            span["counters"][key] = total
        elif event_type == "ann_region_observation":
            ann_region_observations.append(
                {
                    "span_id": kind["span_id"],
                    "ts_ns": event["ts_ns"],
                    **{
                        key: kind[key]
                        for key in (
                            "phase",
                            "fileset_ref",
                            "descriptor_ref",
                            "ordinal",
                            "rows",
                            "index_kind",
                            "files",
                            "chunks",
                        )
                    },
                }
            )
        elif event_type == "sqlite_sync_observation":
            observation = kind["observation"]
            _validate_sqlite_sync_observation(observation)
            sqlite_sync_observations.append(
                {
                    "span_id": kind["span_id"],
                    "ts_ns": event["ts_ns"],
                    "observation": observation.copy(),
                }
            )
        elif event_type == "object_install_aggregate":
            if version != 5 or kind["phase"] not in OBJECT_INSTALL_PHASES:
                raise ValueError("object install aggregate requires V5 closed phase")
            if kind["failures"] > kind["calls"]:
                raise ValueError("object install aggregate failures exceed calls")
            object_install_aggregates.append(
                {
                    "span_id": kind["span_id"],
                    "ts_ns": event["ts_ns"],
                    **{
                        key: kind[key]
                        for key in ("phase", "calls", "elapsed_sum_ns", "thread_cpu_ns", "failures")
                    },
                }
            )
        elif event_type in {"managed_install_census_batch", "managed_install_census_entry"}:
            managed_install_census_events.append({**kind, "ts_ns": event["ts_ns"]})
        elif event_type == "sync_aggregate":
            if any(
                kind[key] > (1 << 64) - 1
                for key in ("calls", "elapsed_sum_ns", "elapsed_max_ns", "failures")
            ):
                raise ValueError("causal sync aggregate exceeds u64")
            if kind["failures"] > kind["calls"] or kind["elapsed_max_ns"] > kind["elapsed_sum_ns"]:
                raise ValueError("causal sync aggregate counts contradict one another")
            if kind["calls"] == 0 and (kind["elapsed_sum_ns"] or kind["elapsed_max_ns"]):
                raise ValueError("causal sync aggregate has elapsed time without calls")
            sync_aggregates.append(
                {
                    "span_id": kind["span_id"],
                    "ts_ns": event["ts_ns"],
                    **{
                        key: kind[key]
                        for key in (
                            "label",
                            "calls",
                            "elapsed_sum_ns",
                            "elapsed_max_ns",
                            "failures",
                        )
                    },
                }
            )
        elif event_type == "object_kind_aggregate":
            if kind["new_objects"] > (1 << 64) - 1 or kind["reused_objects"] > (1 << 64) - 1:
                raise ValueError("causal object kind aggregate exceeds u64")
            object_kind_aggregates.append(
                {
                    "span_id": kind["span_id"],
                    "ts_ns": event["ts_ns"],
                    "kind": kind["kind"],
                    "new_objects": kind["new_objects"],
                    "reused_objects": kind["reused_objects"],
                }
            )
        elif event_type == "adoption_group_aggregate":
            if any(kind[key] > (1 << 64) - 1 for key in ("groups", "failed_groups")):
                raise ValueError("causal adoption group aggregate exceeds u64")
            if kind["failed_groups"] > kind["groups"]:
                raise ValueError("causal adoption group failures exceed attempted groups")
            adoption_group_aggregates.append(
                {
                    "span_id": kind["span_id"],
                    "ts_ns": event["ts_ns"],
                    **{
                        key: kind[key]
                        for key in (
                            "reason",
                            "refs_bucket",
                            "bytes_bucket",
                            "groups",
                            "failed_groups",
                        )
                    },
                }
            )
        elif event_type == "bm25_census_aggregate":
            if kind["calls"] == 0 and any(
                kind[key] for key in ("elapsed_ns", "docs", "encoded_bytes")
            ):
                raise ValueError("BM25 census metrics without calls")
            if kind["docs"] == 0 and kind["encoded_bytes"] != 0:
                raise ValueError("BM25 census bytes without documents")
            bm25_census_aggregates.append(
                {
                    "span_id": kind["span_id"],
                    "ts_ns": event["ts_ns"],
                    **{key: kind[key] for key in ("calls", "elapsed_ns", "docs", "encoded_bytes")},
                }
            )
        elif event_type == "bm25_boundary_aggregate":
            if kind["calls"] == 0 and any(
                kind[key] for key in ("elapsed_sum_ns", "logical_bytes", "index_files")
            ):
                raise ValueError("BM25 boundary metrics without calls")
            bm25_boundary_aggregates.append(
                {
                    "span_id": kind["span_id"],
                    "ts_ns": event["ts_ns"],
                    **{
                        key: kind[key]
                        for key in (
                            "label",
                            "calls",
                            "elapsed_sum_ns",
                            "logical_bytes",
                            "index_files",
                        )
                    },
                }
            )
        elif event_type == "bm25_live_build_aggregate":
            metrics = (
                "elapsed_ns",
                "reused_segments",
                "changed_segments",
                "new_segments",
                "mask_docs",
                "new_census_docs",
                "newly_dead_docs",
                "logical_census_bytes",
                "changed_ns",
                "new_ns",
                "death_ns",
                "correction_keys",
                "segment_fanout",
                "retained_estimate_bytes",
            )
            if kind["calls"] == 0 and any(kind[key] for key in metrics):
                raise ValueError("BM25 live build metrics without calls")
            fanout = kind["reused_segments"] + kind["changed_segments"] + kind["new_segments"]
            if fanout > U64_MAX or fanout != kind["segment_fanout"]:
                raise ValueError("BM25 live build segment fanout mismatch")
            if kind["newly_dead_docs"] > kind["mask_docs"]:
                raise ValueError("BM25 live build newly dead docs exceed mask docs")
            if kind["death_ns"] > kind["changed_ns"]:
                raise ValueError("BM25 live build death timer exceeds changed timer")
            child_ns = kind["changed_ns"] + kind["new_ns"]
            if child_ns > U64_MAX or child_ns > kind["elapsed_ns"]:
                raise ValueError("BM25 live build child timers exceed elapsed time")
            bm25_live_build_aggregates.append(
                {
                    "span_id": kind["span_id"],
                    "ts_ns": event["ts_ns"],
                    "calls": kind["calls"],
                    **{key: kind[key] for key in metrics},
                }
            )
        elif event_type == "owned_renewal_refusal":
            if kind["reason"] == "lease_expired" and (
                kind["lease_until_ms"] is None or kind["now_ms"] < kind["lease_until_ms"]
            ):
                raise ValueError("owned renewal lease expiry lacks expired lease")
            if kind["reason"] == "execution_expired" and (
                kind["deadline_ms"] is None or kind["now_ms"] < kind["deadline_ms"]
            ):
                raise ValueError("owned renewal execution expiry lacks expired deadline")
            owned_renewal_refusals.append(
                {
                    "span_id": kind["span_id"],
                    "ts_ns": event["ts_ns"],
                    "reason": kind["reason"],
                    "now_ms": kind["now_ms"],
                    "lease_until_ms": kind["lease_until_ms"],
                    "deadline_ms": kind["deadline_ms"],
                }
            )
        elif event_type == "link":
            links.append(
                {
                    "source_span_id": kind["span_id"],
                    "target_capture_id": kind["target_capture_id"],
                    "target_span_id": kind["target_span_id"],
                    "ts_ns": event["ts_ns"],
                }
            )
        elif event_type == "phase_identity":
            span_id = kind["span_id"]
            if span_id in phase_names:
                raise ValueError(f"duplicate phase identity: {span_id}")
            phase_names[span_id] = kind["phase"]
            phase_times[span_id] = event["ts_ns"]
        elif event_type == "request_identity":
            span_id = kind["span_id"]
            if span_id in identities:
                raise ValueError(f"duplicate request identity: {span_id}")
            identities[span_id] = {
                key: kind[key] for key in ("request_id", "plane", "connection_id")
            }
            identity_times[span_id] = event["ts_ns"]
        elif event_type == "health":
            health.append({"ts_ns": event["ts_ns"], **kind})
    for span_id in pending_ends:
        if footer and footer["status"] == "complete":
            raise ValueError(f"complete capture has end without begin: {span_id}")
    for span_id, span in spans.items():
        if span["end_ns"] is not None and span["end_ns"] < span["start_ns"]:
            raise ValueError(f"span clock regressed: {span_id}")
    for span_id, span in spans.items():
        parent = span["parent_span_id"]
        if span["stage"] in ANN_QUERY_STAGES and (
            parent is None or (parent in spans and spans[parent]["stage"] != "query_candidate")
        ):
            raise ValueError(f"ANN query stage lacks candidate parent: {span_id}")
        if span["stage"] == RETAINED_PAGE_WORK_STAGE and (
            span["lane_id"] != 0
            or parent is None
            or (parent in spans and spans[parent]["stage"] != "request")
        ):
            raise ValueError(f"retained page work lacks request parent or lane: {span_id}")
        if parent is None:
            if span["root_kind"] is None:
                raise ValueError(f"root span lacks root kind: {span_id}")
        elif span["root_kind"] is not None:
            raise ValueError(f"child span claims root kind: {span_id}")
        elif parent == span_id:
            raise ValueError(f"self-parent span: {span_id}")
        elif parent in spans and span["end_ns"] is not None and spans[parent]["end_ns"] is not None:
            if (
                span["start_ns"] < spans[parent]["start_ns"]
                or span["end_ns"] > spans[parent]["end_ns"]
            ):
                raise ValueError(f"child span outside parent: {span_id}")
        if span_id in phase_names:
            if span["stage"] != "harness_phase":
                raise ValueError("phase identity targets non-phase span")
            span["phase"] = phase_names[span_id]
    classified_sync_spans: set[int] = set()
    for counter in counters:
        if counter["key"] not in SQLITE_SYNC_MUTATION_COUNTERS:
            continue
        owner = spans.get(counter["span_id"])
        if owner is None or owner["stage"] != "sqlite_work" or owner["lane_id"] not in (11, 12, 13):
            raise ValueError("SQLite sync mutation counter targets wrong owner stage or lane")
        if counter["value"] != 1:
            raise ValueError("SQLite sync mutation counter value must be one")
        if counter["span_id"] in classified_sync_spans:
            raise ValueError("duplicate SQLite sync mutation classification")
        classified_sync_spans.add(counter["span_id"])
    # Missing parents can be a partial capture, but a cycle made entirely of
    # observed spans is contradictory even when the footer is absent.
    parent_state: dict[int, int] = {}
    for span_id in spans:
        trail: list[int] = []
        current: int | None = span_id
        while current is not None and current in spans:
            state = parent_state.get(current)
            if state == 1:
                raise ValueError("causal parent cycle")
            if state == 2:
                break
            parent_state[current] = 1
            trail.append(current)
            current = spans[current]["parent_span_id"]
        for visited in trail:
            parent_state[visited] = 2
    for row in [
        *counters,
        *ann_region_observations,
        *sqlite_sync_observations,
        *object_install_aggregates,
        *managed_install_census_events,
        *sync_aggregates,
        *object_kind_aggregates,
        *adoption_group_aggregates,
        *bm25_census_aggregates,
        *bm25_boundary_aggregates,
        *bm25_live_build_aggregates,
        *owned_renewal_refusals,
        *links,
        *(
            {"span_id": span_id, "ts_ns": ts}
            for span_id, ts in (*phase_times.items(), *identity_times.items())
        ),
    ]:
        span_id = row.get("span_id", row.get("source_span_id"))
        span = spans.get(span_id)
        if span is not None and (
            row["ts_ns"] < span["start_ns"]
            or (span["end_ns"] is not None and row["ts_ns"] > span["end_ns"])
        ):
            raise ValueError(f"causal span metadata outside owner interval: {span_id}")
    orphan_events += sum(
        row["span_id"] not in spans
        for row in (
            *sync_aggregates,
            *object_kind_aggregates,
            *adoption_group_aggregates,
            *bm25_census_aggregates,
            *bm25_boundary_aggregates,
            *bm25_live_build_aggregates,
            *ann_region_observations,
            *sqlite_sync_observations,
            *object_install_aggregates,
            *managed_install_census_events,
        )
    )
    observed_regions: dict[str, tuple[int, int, str, int, int]] = {}
    observed_descriptors: dict[str, str] = {}
    seen_region_events: set[tuple[int, str, str, int]] = set()
    seen_region_spans: set[int] = set()
    for row in ann_region_observations:
        descriptor_ref = row["descriptor_ref"]
        if descriptor_ref is not None:
            prior_fileset = observed_descriptors.setdefault(descriptor_ref, row["fileset_ref"])
            if prior_fileset != row["fileset_ref"]:
                raise ValueError("ANN descriptor fileset differs")
        identity = (row["span_id"], row["phase"], row["fileset_ref"], row["ordinal"])
        if identity in seen_region_events:
            raise ValueError("duplicate ANN region observation")
        seen_region_events.add(identity)
        if row["span_id"] in seen_region_spans:
            raise ValueError("multiple ANN region observations in one owner span")
        seen_region_spans.add(row["span_id"])
        shape = (row["ordinal"], row["rows"], row["index_kind"], row["files"], row["chunks"])
        prior = observed_regions.setdefault(row["fileset_ref"], shape)
        if prior != shape:
            raise ValueError("ANN fileset observations disagree")
        owner = spans.get(row["span_id"])
        if owner is None:
            continue
        required_stage = {
            "installed": "semantic_seal",
            "selected_query": "query_candidate",
        }[row["phase"]]
        if owner["stage"] != required_stage:
            raise ValueError("ANN region observation targets wrong owner stage")
        if owner["outcome"] not in (None, "ok"):
            raise ValueError("ANN region observation targets failed owner")
    seen_object_install_phases: set[tuple[int, str]] = set()
    object_install_wall_by_span: dict[int, int] = {}
    for row in object_install_aggregates:
        span_id = row["span_id"]
        owner = spans.get(span_id)
        if owner is None or owner["stage"] != "managed_object_install":
            raise ValueError("object install aggregate targets wrong owner")
        identity = (span_id, row["phase"])
        if identity in seen_object_install_phases:
            raise ValueError("duplicate object install phase in one packet")
        seen_object_install_phases.add(identity)
        elapsed = object_install_wall_by_span.get(span_id, 0) + row["elapsed_sum_ns"]
        if elapsed > U64_MAX:
            raise ValueError("object install phase elapsed total exceeds u64")
        object_install_wall_by_span[span_id] = elapsed
    for span_id, observed_ns in object_install_wall_by_span.items():
        owner = spans[span_id]
        if owner["end_ns"] is not None and observed_ns > owner["end_ns"] - owner["start_ns"]:
            raise ValueError("object install phases exceed packet wall interval")
    seen_sqlite_sync_spans: set[int] = set()
    seen_renewal_refusal_spans: set[int] = set()
    for row in owned_renewal_refusals:
        span_id = row["span_id"]
        owner = spans.get(span_id)
        if owner is None:
            raise ValueError(f"owned renewal refusal targets foreign span: {span_id}")
        if owner["stage"] != "sqlite_work" or owner["lane_id"] != 29:
            raise ValueError("owned renewal refusal targets wrong owner stage or lane")
        if span_id in seen_renewal_refusal_spans:
            raise ValueError("duplicate owned renewal refusal in one span")
        seen_renewal_refusal_spans.add(span_id)
        if owner["end_ns"] is not None and owner["outcome"] != "error":
            raise ValueError("owned renewal refusal owner did not end in error")
    for row in sqlite_sync_observations:
        span_id = row["span_id"]
        owner = spans.get(span_id)
        if owner is None:
            raise ValueError(f"SQLite sync observation targets foreign span: {span_id}")
        if owner["stage"] != "sqlite_work" or owner["lane_id"] not in (11, 12, 13):
            raise ValueError("SQLite sync observation targets wrong owner stage or lane")
        if span_id in seen_sqlite_sync_spans:
            raise ValueError("duplicate SQLite sync observation in one span")
        seen_sqlite_sync_spans.add(span_id)
        owner["sqlite_sync_observation"] = row["observation"].copy()
    for event_type, aggregates in (
        ("bm25_census_aggregate", bm25_census_aggregates),
        ("bm25_boundary_aggregate", bm25_boundary_aggregates),
        ("bm25_live_build_aggregate", bm25_live_build_aggregates),
    ):
        for row in aggregates:
            owner = spans.get(row["span_id"])
            if owner is None:
                continue
            if owner["stage"] != BM25_AGGREGATE_STAGES[event_type]:
                raise ValueError(
                    f"{event_type} targets non-{BM25_AGGREGATE_STAGES[event_type]} span"
                )
            owner["bm25_aggregates"].append({"type": event_type, **row})
    for span_id, identity in identities.items():
        span = spans.get(span_id)
        if span is None:
            if footer and footer["status"] == "complete":
                raise ValueError(f"complete capture has orphan request identity: {span_id}")
            continue
        if span["stage"] != "request" or span["root_kind"] != "request":
            raise ValueError(f"request identity targets non-request root: {span_id}")
        span["request_identity"] = identity
    if footer:
        if footer["status"] == "invalid":
            raise ValueError("producer declared causal capture invalid")
        if footer["capture_id"] != capture_id or footer["last_output_seq"] != event_count:
            raise ValueError("causal footer capture or sequence mismatch")
        if footer["events_written"] != event_count:
            raise ValueError("causal footer written count mismatch")
        if footer["events_attempted"] != footer["events_accepted"] + footer["events_dropped"]:
            raise ValueError("causal footer attempted accounting mismatch")
        if footer["events_accepted"] != footer["events_written"] + footer["events_unwritten"]:
            raise ValueError("causal footer accepted accounting mismatch")
        if footer["closed_ns"] < last_ts:
            raise ValueError("causal footer clock precedes event")
        if footer["open_spans"] != sum(span["end_ns"] is None for span in spans.values()):
            raise ValueError("causal footer open-span accounting mismatch")
        last_ts = footer["closed_ns"]
    complete = bool(footer and footer["status"] == "complete" and not truncated_tail)
    if complete:
        if (
            footer["producer_leases"]
            or footer["events_dropped"]
            or footer["events_unwritten"]
            or footer["open_spans"]
        ):
            raise ValueError("complete causal footer claims loss or live producers")
        if pending_ends or any(span["end_ns"] is None for span in spans.values()):
            raise ValueError("complete capture has unmatched span boundary")
        if orphan_events:
            raise ValueError("complete capture has orphan work events")
        if any(
            span["parent_span_id"] is not None and span["parent_span_id"] not in spans
            for span in spans.values()
        ):
            raise ValueError("complete capture has missing parent")
        if any(span["stage"] == "harness_phase" and "phase" not in span for span in spans.values()):
            raise ValueError("complete capture has unnamed harness phase")
        if any(span_id not in spans for span_id in phase_names):
            raise ValueError("complete capture has orphan phase identity")
        if any(
            span["stage"] == "request" and span_id not in identities
            for span_id, span in spans.items()
        ):
            raise ValueError("complete capture has request root without identity")
        if any(link["source_span_id"] not in spans for link in links):
            raise ValueError("complete capture has orphan link source")
        if any(
            link["target_capture_id"] == capture_id and link["target_span_id"] not in spans
            for link in links
        ):
            raise ValueError("complete capture has orphan local link target")
        if health:
            raise ValueError("complete capture contradicts loss or invalidity health")
    for span_id, span in spans.items():
        counts = span["counters"]
        if span["stage"] == RETAINED_PAGE_WORK_STAGE:
            if complete and set(counts) != RETAINED_PAGE_COUNTERS:
                raise ValueError(f"retained page counter family differs: {span_id}")
            if RETAINED_PAGE_COUNTERS <= counts.keys() and (
                counts["retained_page_posting_hits"] > counts["retained_page_posting_steps"]
                or counts["retained_page_rank_used_bytes"]
                > counts["retained_page_rank_capacity_bytes"]
                or counts["retained_page_rank_invalid"] not in (0, 1)
            ):
                raise ValueError(f"retained page counters contradict: {span_id}")
        observed = set(counts) & OBJECT_PORT_READ_COUNTERS
        if not observed:
            continue
        if complete and observed != OBJECT_PORT_READ_COUNTERS:
            raise ValueError(f"object port read counter family is partial: {span_id}")
        for route in OBJECT_PORT_READ_ROUTES:
            calls = counts.get(f"{route}_calls")
            succeeded = counts.get(f"{route}_succeeded")
            wire_bytes = counts.get(f"{route}_wire_bytes")
            if (calls is not None and succeeded is not None and succeeded > calls) or (
                succeeded == 0 and wire_bytes not in (None, 0)
            ):
                raise ValueError(f"object port read counters contradict: {span_id}")
    for span_id, span in spans.items():
        observed = set(span["counters"]) & TEXT_OCCURRENCE_DIFF_COUNTERS
        if not observed:
            continue
        if complete and observed != TEXT_OCCURRENCE_DIFF_COUNTERS:
            raise ValueError(f"text occurrence Diff counter family is partial: {span_id}")
        if observed == TEXT_OCCURRENCE_DIFF_COUNTERS:
            attempts = (
                span["counters"]["text_occurrence_prior_validation_attempts"]
                + span["counters"]["text_occurrence_next_validation_attempts"]
            )
            if attempts > U64_MAX:
                raise ValueError(f"text occurrence Diff validation attempts exceed u64: {span_id}")
            if span["counters"]["text_occurrence_validation_failures"] > attempts:
                raise ValueError(
                    f"text occurrence Diff validation failures exceed attempts: {span_id}"
                )
    for span_id, span in spans.items():
        observed = set(span["counters"]) & MAP_ROOT_REUSE_COUNTERS
        if complete and span["stage"] == "map_apply" and span["lane_id"] == 0:
            if observed != MAP_ROOT_REUSE_COUNTERS:
                raise ValueError(f"map root reuse counter family is partial: {span_id}")
        if not observed:
            continue
        if span["stage"] != "map_apply" or span["lane_id"] != 0:
            raise ValueError(f"map root reuse counters target wrong owner span: {span_id}")
        if {"map_root_reuse_candidates", "map_root_reuses"} <= observed and (
            span["counters"]["map_root_reuses"] > span["counters"]["map_root_reuse_candidates"]
        ):
            raise ValueError(f"map root reuses exceed candidates: {span_id}")
    for span_id, span in spans.items():
        observed = set(span["counters"]) & MAP_INPUT_NEXT_COUNTERS
        if not observed:
            continue
        if complete and observed != MAP_INPUT_NEXT_COUNTERS:
            raise ValueError(f"map input next counter family is partial: {span_id}")
        if observed != MAP_INPUT_NEXT_COUNTERS:
            continue
        counts = span["counters"]
        objects = counts["map_input_next_object_values"]
        inlines = counts["map_input_next_inline_values"]
        data_bytes = counts["map_input_next_inline_data_bytes"]
        child_refs = counts["map_input_next_inline_child_refs"]
        if data_bytes > 32 * inlines:
            raise ValueError(f"map input next inline data exceeds bound: {span_id}")
        if child_refs > 5 * inlines:
            raise ValueError(f"map input next child refs exceed bound: {span_id}")
        wire_bytes = 33 * objects + 3 * inlines + data_bytes + 32 * child_refs
        if wire_bytes > U64_MAX:
            raise ValueError(f"map input next wire sum exceeds u64: {span_id}")
        if wire_bytes != counts["map_input_next_wire_bytes"]:
            raise ValueError(f"map input next wire bytes disagree: {span_id}")
    for span_id, span in spans.items():
        observed = set(span["counters"]) & MANAGED_EXTERNAL_CHILD_COUNTERS
        if not observed:
            continue
        if complete and observed != MANAGED_EXTERNAL_CHILD_COUNTERS:
            raise ValueError(f"managed external child counter family is partial: {span_id}")
        if observed == MANAGED_EXTERNAL_CHILD_COUNTERS:
            counts = span["counters"]
            external = counts["managed_object_external_child_references"]
            unique = counts["managed_object_unique_external_children"]
            repeated = counts["managed_object_guarded_repeated_external_children"]
            if unique > external or repeated > external - unique:
                raise ValueError(f"managed external child counters contradict: {span_id}")
            reused = counts.get(MANAGED_REUSED_EXTERNAL_CHILD_COUNTER)
            if reused is not None and reused > repeated:
                raise ValueError(
                    f"managed reused external child validations exceed guarded repeats: {span_id}"
                )
    for span_id, span in spans.items():
        counts = span["counters"]
        observed = set(counts) & MANAGED_CROSS_GROUP_CHILD_COUNTERS
        if not observed:
            continue
        if complete and observed != MANAGED_CROSS_GROUP_CHILD_COUNTERS:
            raise ValueError(f"managed cross-group child counter family is partial: {span_id}")
        if observed != MANAGED_CROSS_GROUP_CHILD_COUNTERS:
            continue
        overlap = counts["managed_object_cross_group_external_child_overlap"]
        repeated_checks = counts["managed_object_cross_group_repeated_child_path_checks"]
        path_checks = counts["managed_object_child_path_checks"]
        if repeated_checks > path_checks or (overlap == 0 and repeated_checks != 0):
            raise ValueError(f"managed cross-group child counters contradict: {span_id}")
        if (
            MANAGED_EXTERNAL_CHILD_COUNTERS <= counts.keys()
            and overlap > counts["managed_object_unique_external_children"]
        ):
            raise ValueError(
                f"managed cross-group child overlap exceeds unique external children: {span_id}"
            )
    pager_counts = Counter(
        (counter["span_id"], counter["key"])
        for counter in counters
        if counter["key"] in SQLITE_CACHE_COUNTERS
    )
    settings_counts = Counter(
        (counter["span_id"], counter["key"])
        for counter in counters
        if counter["key"] in SQLITE_WRITER_SETTINGS_COUNTERS
    )
    settings_by_root: dict[int, set[int]] = {}
    for span_id, span in spans.items():
        observed_cache = set(span["counters"]) & SQLITE_CACHE_COUNTERS
        if observed_cache:
            if (span["stage"], span["lane_id"]) not in SQLITE_CACHE_OWNER_SPANS:
                raise ValueError(f"SQLite cache counters target wrong owner span: {span_id}")
            if any(pager_counts[(span_id, key)] != 1 for key in observed_cache):
                raise ValueError(f"SQLite cache counter is duplicated: {span_id}")
            if complete and observed_cache != SQLITE_CACHE_COUNTERS:
                raise ValueError(f"SQLite cache counter set is partial: {span_id}")
        observed_settings = set(span["counters"]) & SQLITE_WRITER_SETTINGS_COUNTERS
        stage, lane = span["stage"], span["lane_id"]
        settings_lane = stage == "sqlite_work" and lane in (27, 28)
        if not observed_settings and not settings_lane:
            continue
        if observed_settings and not settings_lane:
            raise ValueError(f"SQLite writer settings counter targets wrong lane: {span_id}")
        if any(settings_counts[(span_id, key)] != 1 for key in observed_settings):
            raise ValueError(f"SQLite writer settings counter is duplicated: {span_id}")
        if "sqlite_cache_size_is_kib" in observed_settings and span["counters"][
            "sqlite_cache_size_is_kib"
        ] not in (0, 1):
            raise ValueError(f"SQLite writer settings cache size unit is invalid: {span_id}")
        parent_id = span["parent_span_id"]
        parent = spans.get(parent_id)
        if parent is not None and (
            parent["parent_span_id"] is not None
            or parent["root_kind"] != "operation"
            or parent["stage"] != "operation"
            or parent["lane_id"] != 0
        ):
            raise ValueError(f"SQLite writer settings lack their operation root: {span_id}")
        if complete:
            if observed_settings != SQLITE_WRITER_SETTINGS_COUNTERS or parent is None:
                raise ValueError(f"SQLite writer settings counter set is partial: {span_id}")
            lanes = settings_by_root.setdefault(parent_id, set())
            if lane in lanes:
                raise ValueError(f"SQLite writer settings lane is duplicated: {parent_id}")
            lanes.add(lane)
    if complete and any(lanes != {27, 28} for lanes in settings_by_root.values()):
        raise ValueError("SQLite writer settings before/after pair is partial")
    candidate_links = [
        link
        for link in links
        if link["target_capture_id"] == capture_id
        and link["source_span_id"] in spans
        and link["target_span_id"] in spans
        and spans[link["source_span_id"]]["stage"] == "request"
        and spans[link["target_span_id"]]["stage"] == "client_attempt"
        and link["source_span_id"] in identities
    ]
    source_counts = Counter(link["source_span_id"] for link in candidate_links)
    target_counts = Counter(link["target_span_id"] for link in candidate_links)
    verified_flows = [
        link
        for link in candidate_links
        if source_counts[link["source_span_id"]] == 1
        and target_counts[link["target_span_id"]] == 1
        and spans[link["target_span_id"]]["start_ns"]
        <= spans[link["source_span_id"]]["start_ns"]
        <= link["ts_ns"]
        and (
            spans[link["target_span_id"]]["end_ns"] is None
            or spans[link["source_span_id"]]["start_ns"] <= spans[link["target_span_id"]]["end_ns"]
        )
    ]
    managed_install_census = _validate_managed_install_census(
        spans, managed_install_census_events, complete
    )
    return {
        "status": "complete" if complete else "partial",
        "schema_version": version,
        "capture_id": capture_id,
        "clock_domain": header["clock_domain"],
        "stream_id": header["stream_id"],
        "sha256": lines.digest.hexdigest(),
        "header": header,
        "footer": footer,
        "spans": spans,
        "links": links,
        "verified_flows": verified_flows,
        "ambiguous_links": len(candidate_links) - len(verified_flows),
        "counters": counters,
        "ann_region_observations": ann_region_observations,
        "sqlite_sync_observations": sqlite_sync_observations,
        "object_install_aggregates": object_install_aggregates,
        "managed_install_census": managed_install_census,
        "sync_aggregates": sync_aggregates,
        "object_kind_aggregates": object_kind_aggregates,
        "adoption_group_aggregates": adoption_group_aggregates,
        "bm25_census_aggregates": bm25_census_aggregates,
        "bm25_boundary_aggregates": bm25_boundary_aggregates,
        "bm25_live_build_aggregates": bm25_live_build_aggregates,
        "owned_renewal_refusals": owned_renewal_refusals,
        "health": health,
        "request_identities": identities,
        "event_count": event_count,
        "last_observed_ns": last_ts,
        "truncated_tail": truncated_tail,
        "orphan_events": orphan_events,
    }


def _validate_managed_install_census(
    spans: dict[int, dict[str, Any]],
    events: list[dict[str, Any]],
    complete: bool,
) -> dict[int, dict[str, list[tuple[str, str | None]]]]:
    if not complete:
        return {}
    sizes: dict[tuple[int, str], int] = {}
    batches: dict[int, dict[str, list[tuple[str, str | None]]]] = {}
    for row in events:
        span_id, kind = row["span_id"], row["census_kind"]
        owner = spans[span_id]
        if owner["stage"] not in MANAGED_INSTALL_CUSTODY_STAGES or owner["outcome"] != "ok":
            raise ValueError("managed install census targets unsuccessful custody")
        key = (span_id, kind)
        if row["type"] == "managed_install_census_batch":
            if key in sizes:
                raise ValueError("duplicate managed install census batch")
            sizes[key] = row["entries"]
            batches.setdefault(span_id, {})[kind] = []
        else:
            if key not in sizes:
                raise ValueError("managed install census entry has no batch")
            batches[span_id][kind].append((row["object_ref"], row["child_ref"]))
    for (span_id, kind), size in sizes.items():
        if len(batches[span_id][kind]) != size:
            raise ValueError("managed install census batch size differs")
    for batch in batches.values():
        registered = {reference for reference, _ in batch.get("catalog_registration", [])}
        if any(parent not in registered for parent, _ in batch.get("catalog_edge", [])):
            raise ValueError("managed install census edge has no new registration")
    return batches


def managed_install_census(capture: dict[str, Any], confirmed: list[int]) -> dict[str, Any]:
    """Count unique identities across the request's successful custody spans."""
    observed = capture.get("managed_install_census", {})
    if (
        capture["status"] != "complete"
        or not confirmed
        or any(
            observed.get(span_id, {}).keys() != MANAGED_INSTALL_CENSUS_KINDS
            for span_id in confirmed
        )
    ):
        return {"status": "unavailable"}
    distinct = {
        kind: {entry for span_id in confirmed for entry in observed[span_id][kind]}
        for kind in MANAGED_INSTALL_CENSUS_KINDS
    }
    return {
        "status": "complete",
        "custody_spans": len(confirmed),
        "registered_objects": len(distinct["catalog_registration"]),
        "registered_edges": len(distinct["catalog_edge"]),
        "cas_reused_objects": len(distinct["storage_cas_reuse"]),
    }


def _union_ns(intervals: list[tuple[int, int]]) -> int:
    total = 0
    cursor = None
    for start, end in sorted(intervals):
        if cursor is None or start >= cursor:
            total += end - start
            cursor = end
        elif end > cursor:
            total += end - cursor
            cursor = end
    return total


def summarize(
    capture: dict[str, Any],
    legacy_profile: dict[str, Any] | None = None,
    *,
    execution_binding: dict[str, Any] | None = None,
) -> dict[str, Any]:
    spans = capture["spans"]
    complete = capture["status"] == "complete"
    rows = []
    install_by_span: dict[int, list[dict[str, Any]]] = {}
    for aggregate in capture["object_install_aggregates"]:
        install_by_span.setdefault(aggregate["span_id"], []).append(aggregate)
    children_by_parent: dict[int, list[tuple[int, int]]] = {}
    # Missing child records make exact subtraction impossible in a partial capture.
    if complete:
        for child in spans.values():
            if child["parent_span_id"] is not None and child["end_ns"] is not None:
                children_by_parent.setdefault(child["parent_span_id"], []).append(
                    (child["start_ns"], child["end_ns"])
                )
    for span_id, span in sorted(spans.items()):
        end = span["end_ns"]
        duration = None if end is None else end - span["start_ns"]
        exclusive = (
            duration - _union_ns(children_by_parent.get(span_id, []))
            if complete and duration is not None
            else None
        )
        if exclusive is not None and exclusive < 0:
            raise ValueError(f"children exceed parent span: {span_id}")
        row = {
            "span_id": span_id,
            "parent_span_id": span["parent_span_id"],
            "stage": span["stage"],
            "phase": span.get("phase"),
            "lane_id": span["lane_id"],
            "start_ns": span["start_ns"],
            "end_ns": end,
            "last_observed_ns": capture["last_observed_ns"] if end is None else None,
            "duration_ns": duration,
            "exclusive_ns": exclusive,
            "outcome": span["outcome"],
            "counters": span["counters"],
            "bm25_aggregates": [aggregate.copy() for aggregate in span["bm25_aggregates"]],
            "request_identity": span.get("request_identity", {}).copy() or None,
            **(
                {"sqlite_sync_observation": span.get("sqlite_sync_observation")}
                if capture["schema_version"] >= 3
                else {}
            ),
        }
        if span["stage"] == "managed_object_install":
            observed = [aggregate.copy() for aggregate in install_by_span.get(span_id, [])]
            elapsed_sum_ns = sum(item["elapsed_sum_ns"] for item in observed)
            row["object_install"] = {
                "observed_phases": observed,
                "observed_elapsed_sum_ns": elapsed_sum_ns,
                "unattributed_ns": (
                    duration - elapsed_sum_ns if complete and duration is not None else None
                ),
            }
        rows.append(row)
    summary = {
        "schema_version": capture["schema_version"],
        "status": capture["status"],
        "capture_id": capture["capture_id"],
        "stream_sha256": capture["sha256"],
        "event_count": capture["event_count"],
        "last_observed_ns": capture["last_observed_ns"],
        "truncated_tail": capture["truncated_tail"],
        "orphan_events": capture["orphan_events"],
        "spans": rows,
        "ann_region_observations": [row.copy() for row in capture["ann_region_observations"]],
        "sqlite_sync_observations": [
            {**row, "observation": row["observation"].copy()}
            for row in capture["sqlite_sync_observations"]
        ],
        "object_install_aggregates": [row.copy() for row in capture["object_install_aggregates"]],
        "sync_aggregates": [row.copy() for row in capture["sync_aggregates"]],
        "object_kind_aggregates": [row.copy() for row in capture["object_kind_aggregates"]],
        "adoption_group_aggregates": [row.copy() for row in capture["adoption_group_aggregates"]],
        "bm25_census_aggregates": [row.copy() for row in capture["bm25_census_aggregates"]],
        "bm25_boundary_aggregates": [row.copy() for row in capture["bm25_boundary_aggregates"]],
        "bm25_live_build_aggregates": [row.copy() for row in capture["bm25_live_build_aggregates"]],
        "owned_renewal_refusals": [row.copy() for row in capture["owned_renewal_refusals"]],
        "links": [link.copy() for link in capture["links"]],
        "verified_flow_count": len(capture["verified_flows"]),
        "ambiguous_link_count": capture["ambiguous_links"],
        "health": capture["health"],
        "loss": None
        if capture["footer"] is None
        else {
            key: capture["footer"][key]
            for key in ("events_dropped", "events_unwritten", "open_spans")
        },
    }
    if legacy_profile is not None:
        summary["legacy_reconciliation"] = reconcile_legacy(
            capture, legacy_profile, execution_binding=execution_binding
        )
    return summary


def _verify_legacy_binding(
    capture: dict[str, Any],
    legacy_profile: dict[str, Any],
    execution_binding: dict[str, Any] | None,
) -> None:
    if not isinstance(execution_binding, dict):
        raise ValueError("legacy reconciliation requires an explicit execution binding")
    for field, width in EXECUTION_BINDING_WIDTHS.items():
        expected = execution_binding.get(field)
        observed = legacy_profile.get(field)
        if (
            not isinstance(expected, str)
            or len(expected) != width
            or any(character not in "0123456789abcdef" for character in expected)
            or observed != expected
        ):
            raise ValueError(f"legacy reconciliation {field} binding is missing or mismatched")
    if (
        execution_binding["timeline_sha256"] != capture["sha256"]
        or execution_binding["timeline_capture_id"] != capture["capture_id"]
        or legacy_profile.get("trace_sha256") != execution_binding["stderr_sha256"]
    ):
        raise ValueError("legacy reconciliation capture or stderr binding mismatch")


def owner_phase(capture: dict[str, Any], span_id: int) -> str | None:
    """Resolve actual ancestry plus an unambiguous request/client flow.

    The request root may finish after the client reads its response because the
    server closes it after write bookkeeping. Computation owners must complete
    within the linked attempt; root completion is correlation, not nesting.
    No phase is inferred from timestamp overlap or nearest-phase heuristics.
    """
    flows = {row["source_span_id"]: row["target_span_id"] for row in capture["verified_flows"]}
    return _owner_phase(capture, span_id, flows)


def phase_owners(capture: dict[str, Any]) -> dict[int, str | None]:
    """Resolve a batch without rebuilding the complete flow index per span."""
    flows = {row["source_span_id"]: row["target_span_id"] for row in capture["verified_flows"]}
    return {span_id: _owner_phase(capture, span_id, flows) for span_id in capture["spans"]}


def _owner_phase(capture: dict[str, Any], span_id: int, flows: dict[int, int]) -> str | None:
    spans = capture["spans"]
    origin = spans.get(span_id)
    seen = set()
    current = span_id
    while current in spans and current not in seen:
        seen.add(current)
        span = spans[current]
        if span["stage"] == "harness_phase":
            return span.get("phase")
        parent = span["parent_span_id"]
        if parent is None and current in flows:
            target = spans[flows[current]]
            if (
                span["end_ns"] is None
                or target["end_ns"] is None
                or span["start_ns"] < target["start_ns"]
                or span["start_ns"] > target["end_ns"]
                or (
                    span_id != current
                    and (
                        origin["end_ns"] is None
                        or origin["start_ns"] < target["start_ns"]
                        or origin["end_ns"] > target["end_ns"]
                    )
                )
            ):
                return None
            parent = flows[current]
        if parent is None:
            return None
        current = parent
    return None


def reconcile_legacy(
    capture: dict[str, Any],
    legacy_profile: dict[str, Any],
    *,
    execution_binding: dict[str, Any] | None = None,
) -> dict[str, Any]:
    """Compare bound phase, sync and BM25 fields with equivalent owner scopes.

    Legacy markers carry no monotonic timestamps or parent IDs. Residual values
    therefore stay as source-labelled metadata, never Chrome timeline events.
    """
    _verify_legacy_binding(capture, legacy_profile, execution_binding)
    phases = legacy_profile.get("phases")
    if legacy_profile.get("status") != "diagnostic_unqualified" or not isinstance(phases, dict):
        raise ValueError("legacy profile is not a validated diagnostic replay")
    spans = capture["spans"]
    complete = capture["status"] == "complete"
    observed_phases: dict[str, dict[str, Any]] = {}
    duplicate_phase = False
    unnamed_phase = False
    for span in spans.values():
        if span["stage"] != "harness_phase":
            continue
        name = span.get("phase")
        if name is None:
            unnamed_phase = True
        elif name in observed_phases:
            duplicate_phase = True
        else:
            observed_phases[name] = span
    legacy_outcomes = {name: phase["status"] for name, phase in phases.items()}
    observed_outcomes = {name: span["outcome"] for name, span in observed_phases.items()}
    if (
        duplicate_phase
        or set(observed_phases) - set(phases)
        or any(
            observed_outcomes[name] is not None and observed_outcomes[name] != legacy_outcomes[name]
            for name in set(observed_phases) & set(phases)
        )
    ):
        phase_parity = "mismatch"
    elif (
        not complete
        or unnamed_phase
        or set(observed_phases) != set(phases)
        or any(outcome is None for outcome in observed_outcomes.values())
    ):
        phase_parity = "unsupported"
    else:
        phase_parity = "verified"

    canonical_sync: dict[tuple[str, str], dict[str, int]] = {}
    for aggregate in capture["sync_aggregates"]:
        phase = owner_phase(capture, aggregate["span_id"])
        if phase is None:
            continue
        key = (phase, aggregate["label"])
        value = canonical_sync.setdefault(key, {"calls": 0, "elapsed_sum_ns": 0, "failures": 0})
        for field in value:
            total = value[field] + aggregate[field]
            if total > (1 << 64) - 1:
                raise ValueError("canonical sync phase aggregate exceeds u64")
            value[field] = total

    legacy_sync = {
        (name, label): {
            "calls": counters["calls"],
            "elapsed_sum_ns": counters["elapsed_ns"],
            "failures": counters["failed_calls"],
        }
        for name, phase in phases.items()
        for label, counters in phase["sync"].items()
    }
    common = sorted(legacy_sync.keys() & canonical_sync.keys())

    # timed_sync_marker() wraps observed_sync(): call/failure counts cover the
    # same operation, while legacy elapsed also includes canonical aggregation
    # bookkeeping. Neither timer includes stderr formatting/output time.
    def sync_count_status(key: tuple[str, str]) -> str:
        if not complete:
            return "unsupported_incomplete_capture"
        if all(
            legacy_sync[key][field] == canonical_sync[key][field] for field in ("calls", "failures")
        ):
            return "verified"
        return "mismatch"

    comparisons = [
        {
            "phase": phase,
            "label": label,
            "legacy": legacy_sync[(phase, label)],
            "canonical": canonical_sync[(phase, label)],
            "counts_status": sync_count_status((phase, label)),
            "elapsed_status": "unsupported_different_timer_envelopes",
        }
        for phase, label in common
    ]
    if any(row["counts_status"] == "mismatch" for row in comparisons):
        sync_common_parity = "mismatch"
    elif common and phase_parity == "verified":
        sync_common_parity = "verified"
    else:
        sync_common_parity = "unsupported"

    bm25_fields = {
        "bm25_census_build": ("calls", "docs", "encoded_bytes"),
        "bm25_boundary": ("calls", "logical_bytes", "index_files"),
        "bm25_live_build": (
            "calls",
            "reused_segments",
            "changed_segments",
            "new_segments",
            "mask_docs",
            "new_census_docs",
            "newly_dead_docs",
            "logical_census_bytes",
            "correction_keys",
            "segment_fanout",
            "retained_estimate_bytes",
        ),
    }
    bm25_timer_fields = {
        "bm25_census_build": ("elapsed_ns",),
        "bm25_boundary": ("elapsed_ns",),
        "bm25_live_build": ("elapsed_ns", "changed_ns", "new_ns", "death_ns"),
    }
    bm25_sources = (
        ("bm25_census_build", capture["bm25_census_aggregates"]),
        ("bm25_boundary", capture["bm25_boundary_aggregates"]),
        ("bm25_live_build", capture["bm25_live_build_aggregates"]),
    )
    canonical_bm25: dict[tuple[str, str, str | None], list[dict[str, Any]]] = {}
    for kind, aggregates in bm25_sources:
        for aggregate in aggregates:
            phase = owner_phase(capture, aggregate["span_id"])
            if phase is None:
                continue
            key = (phase, kind, aggregate["label"] if kind == "bm25_boundary" else None)
            canonical_bm25.setdefault(key, []).append(aggregate)

    legacy_bm25: dict[tuple[str, str, str | None], list[dict[str, Any]]] = {}
    for name, phase in phases.items():
        census = phase["bm25_census_build"]
        if census["calls"]:
            legacy_bm25[(name, "bm25_census_build", None)] = [census]
        for label, value in phase["bm25_boundary"].items():
            legacy_bm25[(name, "bm25_boundary", label)] = [value]
        if phase["bm25_live_build"]:
            legacy_bm25[(name, "bm25_live_build", None)] = [
                {"calls": 1, **value} for value in phase["bm25_live_build"]
            ]

    def bm25_totals(kind: str, records: list[dict[str, Any]]) -> dict[str, int]:
        totals = dict.fromkeys(bm25_fields[kind], 0)
        for record in records:
            for field in totals:
                next_value = totals[field] + record[field]
                if next_value > U64_MAX:
                    raise ValueError(f"BM25 {kind} phase {field} aggregate exceeds u64")
                totals[field] = next_value
        return totals

    bm25_comparisons = []
    for key in sorted(legacy_bm25.keys() & canonical_bm25.keys()):
        phase, kind, label = key
        canonical_records = canonical_bm25[key]
        legacy_records = legacy_bm25[key]
        canonical = bm25_totals(kind, canonical_records)
        legacy = bm25_totals(kind, legacy_records)
        calls_match = canonical["calls"] == legacy["calls"]
        if not complete:
            mismatch_fields = []
        elif not calls_match:
            mismatch_fields = ["calls"]
        else:
            mismatch_fields = [
                field for field in bm25_fields[kind] if canonical[field] != legacy[field]
            ]
        owner_outcomes = {spans[row["span_id"]]["outcome"] for row in canonical_records}
        # Legacy live-build markers are one record per successful build. Do not
        # infer per-call values from a canonical event that represents many calls.
        live_calls_are_atomic = kind != "bm25_live_build" or all(
            row["calls"] == 1 for row in canonical_records
        )
        qualified_call_envelope = owner_outcomes == {"ok"} and live_calls_are_atomic
        live_multiset_mismatch = (
            complete
            and kind == "bm25_live_build"
            and live_calls_are_atomic
            and calls_match
            and (
                Counter(
                    tuple(row[field] for field in bm25_fields[kind]) for row in canonical_records
                )
                != Counter(
                    tuple(row[field] for field in bm25_fields[kind]) for row in legacy_records
                )
            )
        )
        if not complete:
            fields_status = calls_status = sizes_status = "unsupported_incomplete_capture"
        elif not qualified_call_envelope:
            fields_status = "unsupported_owner_or_call_envelope"
            calls_status = fields_status
            sizes_status = fields_status
        elif not calls_match:
            fields_status = "mismatch"
            calls_status = "mismatch"
            sizes_status = "unsupported_call_count_mismatch"
        elif mismatch_fields or live_multiset_mismatch:
            fields_status = "mismatch"
            calls_status = "verified"
            sizes_status = "mismatch"
        else:
            fields_status = "verified"
            calls_status = "verified"
            sizes_status = "verified"
        if kind != "bm25_live_build":
            live_call_multiset_status = None
        elif not complete:
            live_call_multiset_status = "unsupported_incomplete_capture"
        elif not qualified_call_envelope:
            live_call_multiset_status = "unsupported_owner_or_call_envelope"
        elif not calls_match:
            live_call_multiset_status = "unsupported_call_count_mismatch"
        else:
            live_call_multiset_status = "mismatch" if live_multiset_mismatch else "verified"
        bm25_comparisons.append(
            {
                "phase": phase,
                "kind": kind,
                "label": label,
                "legacy": legacy,
                "canonical": canonical,
                "fields_status": fields_status,
                "calls_status": calls_status,
                "sizes_status": sizes_status,
                "mismatch_fields": mismatch_fields,
                "live_call_multiset_status": live_call_multiset_status,
                "elapsed_status": "unsupported_timing_comparison",
            }
        )
    if any(row["fields_status"] == "mismatch" for row in bm25_comparisons):
        bm25_common_parity = "mismatch"
    elif (
        bm25_comparisons
        and phase_parity == "verified"
        and all(row["fields_status"] == "verified" for row in bm25_comparisons)
    ):
        bm25_common_parity = "verified"
    else:
        bm25_common_parity = "unsupported"

    residual: list[dict[str, Any]] = []
    for (phase, label), value in sorted(legacy_sync.items()):
        key = (phase, label)
        comparison_status = sync_count_status(key) if key in canonical_sync else None
        if comparison_status != "verified":
            residual.append(
                {
                    "source": "stderr QI_CAUSAL_V1 markers",
                    "phase": phase,
                    "kind": "sync",
                    "label": label,
                    "metrics": value.copy(),
                    "reason": "incomplete_canonical_capture"
                    if not complete
                    else "canonical_count_mismatch"
                    if comparison_status == "mismatch"
                    else "no_equivalent_canonical_phase_label",
                }
            )
        else:
            residual.append(
                {
                    "source": "stderr QI_CAUSAL_V1 markers",
                    "phase": phase,
                    "kind": "sync_elapsed_ns",
                    "label": label,
                    "metrics": {"elapsed_ns": value["elapsed_sum_ns"]},
                    "reason": "different_timer_envelopes",
                }
            )
    for name, phase in sorted(phases.items()):
        scan = phase["exact_live_token_scan"]
        if scan["calls"]:
            residual.append(
                {
                    "source": "stderr QI_CAUSAL_V1 markers",
                    "phase": name,
                    "kind": "exact_live_token_scan",
                    "metrics": scan.copy(),
                    "reason": "no_semantically_equivalent_canonical_metric",
                }
            )
        residual.append(
            {
                "source": "summary.json phase_resources",
                "phase": name,
                "kind": "process_write_io",
                "metrics": phase["process_write_io"],
                "unavailable_reason": phase["process_write_io_unavailable_reason"],
                "reason": "no_semantically_equivalent_canonical_metric",
            }
        )
    comparisons_by_key = {
        (row["phase"], row["kind"], row["label"]): row for row in bm25_comparisons
    }
    for key, records in sorted(legacy_bm25.items()):
        phase, kind, label = key
        comparison = comparisons_by_key.get(key)
        if comparison is None or comparison["fields_status"] != "verified":
            residual.append(
                {
                    "source": "stderr QI_CAUSAL_V1 markers",
                    "phase": phase,
                    "kind": kind,
                    "label": label,
                    "metrics": [row.copy() for row in records],
                    "reason": "incomplete_canonical_capture"
                    if not complete
                    else "canonical_field_mismatch"
                    if comparison is not None and comparison["fields_status"] == "mismatch"
                    else "canonical_call_envelope_unproven"
                    if comparison is not None
                    else "no_equivalent_canonical_phase_label",
                }
            )
        else:
            residual.append(
                {
                    "source": "stderr QI_CAUSAL_V1 markers",
                    "phase": phase,
                    "kind": kind,
                    "label": label,
                    "metrics": [
                        {field: row[field] for field in bm25_timer_fields[kind]} for row in records
                    ],
                    "reason": "timing_comparison_unproven",
                }
            )
    return {
        "status": "partial_unqualified",
        "phase_parity": phase_parity,
        "sync_common_parity": sync_common_parity,
        "sync_comparisons": comparisons,
        "bm25_common_parity": bm25_common_parity,
        "bm25_comparisons": bm25_comparisons,
        "canonical_sync_without_legacy_phase_label": [
            {"phase": phase, "label": label, "metrics": canonical_sync[(phase, label)]}
            for phase, label in sorted(canonical_sync.keys() - legacy_sync.keys())
        ],
        "canonical_bm25_without_legacy_phase_label": [
            {
                "phase": phase,
                "kind": kind,
                "label": label,
                "metrics": bm25_totals(kind, canonical_bm25[key]),
            }
            for key in sorted(canonical_bm25.keys() - legacy_bm25.keys())
            for phase, kind, label in [key]
        ],
        "legacy_residual": residual,
    }


def chrome_export(
    capture: dict[str, Any],
    legacy_profile: dict[str, Any] | None = None,
    *,
    execution_binding: dict[str, Any] | None = None,
) -> dict[str, Any]:
    """Render only proven same-clock links as flows; preserve exact IDs as strings."""
    events: list[dict[str, Any]] = []
    flow_starts: list[dict[str, Any]] = []
    event_for_span: dict[int, dict[str, Any]] = {}
    process_id = int(capture["header"]["process_instance"][:8], 16)
    if capture["last_observed_ns"] > JS_SAFE_INTEGER or any(
        span["start_ns"] > JS_SAFE_INTEGER
        or (span["end_ns"] is not None and span["end_ns"] > JS_SAFE_INTEGER)
        for span in capture["spans"].values()
    ):
        raise ValueError("causal timestamp exceeds exact Chrome JSON range")
    # Chrome nesting implies parentage. Overlapping unrelated spans need separate tracks.
    tracks: dict[int, list[list[tuple[int, int]]]] = {}
    track_for_span: dict[int, str] = {}
    final_ns = capture["last_observed_ns"]
    for span in sorted(
        capture["spans"].values(), key=lambda row: (row["start_ns"], row["span_id"])
    ):
        interval = (span["start_ns"], final_ns if span["end_ns"] is None else span["end_ns"])
        lane_tracks = tracks.setdefault(span["lane_id"], [])
        index = 0
        for active_ends in lane_tracks:
            while active_ends and active_ends[0][0] <= interval[0]:
                heapq.heappop(active_ends)
            if not active_ends or (
                span["parent_span_id"] == active_ends[0][1] and active_ends[0][0] >= interval[1]
            ):
                heapq.heappush(active_ends, (interval[1], span["span_id"]))
                break
            index += 1
        else:
            index = len(lane_tracks)
            lane_tracks.append([(interval[1], span["span_id"])])
        track_for_span[span["span_id"]] = f"{span['lane_id']}:{index}"
    for span in capture["spans"].values():
        ts = span["start_ns"] / 1000
        name = span.get("phase") or span["stage"]
        args = {
            "span_id": str(span["span_id"]),
            "parent_span_id": None
            if span["parent_span_id"] is None
            else str(span["parent_span_id"]),
            "outcome": span["outcome"],
            "last_observed_ns": str(final_ns) if span["end_ns"] is None else None,
            "display_only_observed_extent": span["end_ns"] is None,
            "counters": {key: str(value) for key, value in span["counters"].items()},
            "request_identity": None
            if "request_identity" not in span
            else {
                **span["request_identity"],
                "request_id": str(span["request_identity"]["request_id"]),
                "connection_id": str(span["request_identity"]["connection_id"]),
            },
        }
        if span["end_ns"] is None:
            events.append(
                {
                    "name": name,
                    "cat": "unclosed_observed_extent",
                    "ph": "X",
                    "pid": process_id,
                    "tid": track_for_span[span["span_id"]],
                    "ts": ts,
                    "dur": (final_ns - span["start_ns"]) / 1000,
                    "args": args,
                }
            )
            event_for_span[span["span_id"]] = events[-1]
        else:
            events.append(
                {
                    "name": name,
                    "cat": span["stage"],
                    "ph": "X",
                    "pid": process_id,
                    "tid": track_for_span[span["span_id"]],
                    "ts": ts,
                    "dur": (span["end_ns"] - span["start_ns"]) / 1000,
                    "args": args,
                }
            )
            event_for_span[span["span_id"]] = events[-1]
            if span["outcome"] != "ok":
                events.append(
                    {
                        "name": f"{name}:{span['outcome']}",
                        "cat": "terminal",
                        "ph": "i",
                        "s": "t",
                        "pid": process_id,
                        "tid": track_for_span[span["span_id"]],
                        "ts": span["end_ns"] / 1000,
                        "args": args,
                    }
                )
    for counter in capture["counters"]:
        if counter["span_id"] not in track_for_span:
            continue
        # Chrome counters are JS numbers. Large exact values remain string metadata.
        if counter["value"] <= JS_SAFE_INTEGER:
            events.append(
                {
                    "name": counter["key"],
                    "cat": "work",
                    "ph": "C",
                    "pid": process_id,
                    "tid": track_for_span[counter["span_id"]],
                    "ts": counter["ts_ns"] / 1000,
                    "args": {counter["key"]: counter["value"]},
                }
            )
        else:
            events.append(
                {
                    "name": counter["key"],
                    "cat": "work_exact",
                    "ph": "i",
                    "s": "t",
                    "pid": process_id,
                    "tid": track_for_span[counter["span_id"]],
                    "ts": counter["ts_ns"] / 1000,
                    "args": {
                        "value_u64": str(counter["value"]),
                        "numeric_counter_unavailable": "exceeds_js_safe_integer",
                    },
                }
            )
    for aggregate in capture["object_install_aggregates"]:
        span_id = aggregate["span_id"]
        if aggregate["ts_ns"] > JS_SAFE_INTEGER:
            raise ValueError("causal timestamp exceeds exact Chrome JSON range")
        phase = aggregate["phase"]
        events.append(
            {
                "name": f"object_install:{phase}",
                "cat": "object_install_aggregate",
                "ph": "i",
                "s": "t",
                "pid": process_id,
                "tid": track_for_span[span_id],
                "ts": aggregate["ts_ns"] / 1000,
                "args": {
                    "span_id": str(span_id),
                    "phase": phase,
                    "calls": str(aggregate["calls"]),
                    "elapsed_sum_ns": str(aggregate["elapsed_sum_ns"]),
                    "thread_cpu_ns": None
                    if aggregate["thread_cpu_ns"] is None
                    else str(aggregate["thread_cpu_ns"]),
                    "failures": str(aggregate["failures"]),
                    "scope": "observed_in_one_managed_object_install_packet",
                },
            }
        )
        for metric in ("elapsed_sum_ns", "thread_cpu_ns"):
            value = aggregate[metric]
            if value is not None and value <= JS_SAFE_INTEGER:
                name = f"object_install:{phase}:{metric}"
                events.append(
                    {
                        "name": name,
                        "cat": "object_install_phase_counter",
                        "ph": "C",
                        "pid": process_id,
                        "tid": track_for_span[span_id],
                        "ts": aggregate["ts_ns"] / 1000,
                        "args": {name: value},
                    }
                )
    for aggregate in capture["sync_aggregates"]:
        span_id = aggregate["span_id"]
        if span_id not in track_for_span:
            continue
        if aggregate["ts_ns"] > JS_SAFE_INTEGER:
            raise ValueError("causal timestamp exceeds exact Chrome JSON range")
        events.append(
            {
                "name": f"sync:{aggregate['label']}",
                "cat": "work_aggregate",
                "ph": "i",
                "s": "t",
                "pid": process_id,
                "tid": track_for_span[span_id],
                "ts": aggregate["ts_ns"] / 1000,
                "args": {
                    "span_id": str(span_id),
                    "calls": str(aggregate["calls"]),
                    "elapsed_sum_ns": str(aggregate["elapsed_sum_ns"]),
                    "elapsed_max_ns": str(aggregate["elapsed_max_ns"]),
                    "failures": str(aggregate["failures"]),
                },
            }
        )
    for aggregate in capture["object_kind_aggregates"]:
        span_id = aggregate["span_id"]
        if span_id not in track_for_span:
            continue
        if aggregate["ts_ns"] > JS_SAFE_INTEGER:
            raise ValueError("causal timestamp exceeds exact Chrome JSON range")
        events.append(
            {
                "name": f"object_kind:{aggregate['kind']}",
                "cat": "work_aggregate",
                "ph": "i",
                "s": "t",
                "pid": process_id,
                "tid": track_for_span[span_id],
                "ts": aggregate["ts_ns"] / 1000,
                "args": {
                    "span_id": str(span_id),
                    "new_objects": str(aggregate["new_objects"]),
                    "reused_objects": str(aggregate["reused_objects"]),
                },
            }
        )
    for aggregate in capture["adoption_group_aggregates"]:
        span_id = aggregate["span_id"]
        if span_id not in track_for_span:
            continue
        if aggregate["ts_ns"] > JS_SAFE_INTEGER:
            raise ValueError("causal timestamp exceeds exact Chrome JSON range")
        events.append(
            {
                "name": f"adoption_group:{aggregate['reason']}",
                "cat": "work_aggregate",
                "ph": "i",
                "s": "t",
                "pid": process_id,
                "tid": track_for_span[span_id],
                "ts": aggregate["ts_ns"] / 1000,
                "args": {
                    "span_id": str(span_id),
                    "refs_bucket": aggregate["refs_bucket"],
                    "bytes_bucket": aggregate["bytes_bucket"],
                    "groups": str(aggregate["groups"]),
                    "failed_groups": str(aggregate["failed_groups"]),
                },
            }
        )
    for refusal in capture["owned_renewal_refusals"]:
        span_id = refusal["span_id"]
        if refusal["ts_ns"] > JS_SAFE_INTEGER:
            raise ValueError("causal timestamp exceeds exact Chrome JSON range")
        events.append(
            {
                "name": f"owned_renewal_refusal:{refusal['reason']}",
                "cat": "owned_renewal_refusal",
                "ph": "i",
                "s": "t",
                "pid": process_id,
                "tid": track_for_span[span_id],
                "ts": refusal["ts_ns"] / 1000,
                "args": {
                    "span_id": str(span_id),
                    "reason": refusal["reason"],
                    "now_ms": str(refusal["now_ms"]),
                    "lease_until_ms": None
                    if refusal["lease_until_ms"] is None
                    else str(refusal["lease_until_ms"]),
                    "deadline_ms": None
                    if refusal["deadline_ms"] is None
                    else str(refusal["deadline_ms"]),
                },
            }
        )
    for event_type, aggregates in (
        ("bm25_census_aggregate", capture["bm25_census_aggregates"]),
        ("bm25_boundary_aggregate", capture["bm25_boundary_aggregates"]),
        ("bm25_live_build_aggregate", capture["bm25_live_build_aggregates"]),
    ):
        for aggregate in aggregates:
            span_id = aggregate["span_id"]
            if span_id not in track_for_span:
                continue
            if aggregate["ts_ns"] > JS_SAFE_INTEGER:
                raise ValueError("causal timestamp exceeds exact Chrome JSON range")
            events.append(
                {
                    "name": event_type,
                    "cat": "work_aggregate",
                    "ph": "i",
                    "s": "t",
                    "pid": process_id,
                    "tid": track_for_span[span_id],
                    "ts": aggregate["ts_ns"] / 1000,
                    "args": {
                        key: str(value) if type(value) is int else value
                        for key, value in aggregate.items()
                        if key != "ts_ns"
                    },
                }
            )
    for observation in capture["ann_region_observations"]:
        span_id = observation["span_id"]
        if span_id not in track_for_span:
            continue
        if observation["ts_ns"] > JS_SAFE_INTEGER:
            raise ValueError("causal timestamp exceeds exact Chrome JSON range")
        events.append(
            {
                "name": f"ann_region:{observation['phase']}",
                "cat": "ann_region_identity",
                "ph": "i",
                "s": "t",
                "pid": process_id,
                "tid": track_for_span[span_id],
                "ts": observation["ts_ns"] / 1000,
                "args": {
                    key: str(value) if type(value) is int else value
                    for key, value in observation.items()
                    if key != "ts_ns"
                },
            }
        )
    for row in capture["sqlite_sync_observations"]:
        span_id = row["span_id"]
        if row["ts_ns"] > JS_SAFE_INTEGER:
            raise ValueError("causal timestamp exceeds exact Chrome JSON range")
        events.append(
            {
                "name": "sqlite_sync_observation",
                "cat": "sqlite_sync",
                "ph": "i",
                "s": "t",
                "pid": process_id,
                "tid": track_for_span[span_id],
                "ts": row["ts_ns"] / 1000,
                "args": {"span_id": str(span_id), **row["observation"]},
            }
        )
    proven = {id(link) for link in capture["verified_flows"]}
    for flow_ordinal, link in enumerate(capture["links"], 1):
        source = capture["spans"].get(link["source_span_id"])
        if source is None:
            continue
        target = capture["spans"].get(link["target_span_id"])
        if id(link) in proven and target is not None:
            # Perfetto parses string flow IDs as hex-u64, and draws outgoing
            # flows from a slice's end. A zero-duration point at the observed
            # client start avoids a backwards arrow from the reply boundary.
            if flow_ordinal > U64_MAX:
                raise ValueError("Chrome flow identifier exceeds u64")
            flow_id = f"{flow_ordinal:016x}"
            flow_args = {
                "source_span_id": str(link["source_span_id"]),
                "target_span_id": str(link["target_span_id"]),
                "link_ts_ns": str(link["ts_ns"]),
            }
            flow_starts.append(
                {
                    "name": "client_attempt_start",
                    "cat": "causal_flow_endpoint",
                    "ph": "X",
                    "dur": 0,
                    "bind_id": flow_id,
                    "flow_out": True,
                    "pid": process_id,
                    "tid": track_for_span[target["span_id"]],
                    "ts": target["start_ns"] / 1000,
                    "args": {**flow_args, "display_only_flow_endpoint": True},
                }
            )
            request_event = event_for_span[source["span_id"]]
            request_event.update(bind_id=flow_id, flow_in=True)
            request_event["args"]["explicit_link"] = flow_args.copy()
            continue
        events.append(
            {
                "name": "explicit_link",
                "cat": "causal",
                "ph": "i",
                "s": "t",
                "pid": process_id,
                "tid": track_for_span[source["span_id"]],
                "ts": link["ts_ns"] / 1000,
                "args": {
                    **link,
                    "source_span_id": str(link["source_span_id"]),
                    "target_span_id": str(link["target_span_id"]),
                    "verified_flow": False,
                },
            }
        )
    for row in capture["health"]:
        events.append(
            {
                "name": row["code"],
                "cat": "trace_health",
                "ph": "i",
                "s": "g",
                "pid": process_id,
                "tid": "trace_health",
                "ts": row["ts_ns"] / 1000,
                "args": {key: value for key, value in row.items() if key != "ts_ns"},
            }
        )
    summary = summarize(capture, legacy_profile, execution_binding=execution_binding)
    for row in summary["spans"]:
        row["span_id"] = str(row["span_id"])
        if row["parent_span_id"] is not None:
            row["parent_span_id"] = str(row["parent_span_id"])
        row["counters"] = {key: str(value) for key, value in row["counters"].items()}
        row["bm25_aggregates"] = [
            {key: str(value) if type(value) is int else value for key, value in aggregate.items()}
            for aggregate in row["bm25_aggregates"]
        ]
        if row["request_identity"] is not None:
            row["request_identity"]["request_id"] = str(row["request_identity"]["request_id"])
            row["request_identity"]["connection_id"] = str(row["request_identity"]["connection_id"])
        if "object_install" in row:
            packet = row["object_install"]
            packet["observed_phases"] = [
                {
                    key: str(value) if type(value) is int else value
                    for key, value in aggregate.items()
                }
                for aggregate in packet["observed_phases"]
            ]
            packet["observed_elapsed_sum_ns"] = str(packet["observed_elapsed_sum_ns"])
            if packet["unattributed_ns"] is not None:
                packet["unattributed_ns"] = str(packet["unattributed_ns"])
    for link in summary["links"]:
        link["source_span_id"] = str(link["source_span_id"])
        link["target_span_id"] = str(link["target_span_id"])
    for row in summary["object_install_aggregates"]:
        row.update({key: str(value) for key, value in row.items() if type(value) is int})
    for row in (
        *summary["sync_aggregates"],
        *summary["object_kind_aggregates"],
        *summary["adoption_group_aggregates"],
    ):
        row["span_id"] = str(row["span_id"])
        for key in (
            "calls",
            "elapsed_sum_ns",
            "elapsed_max_ns",
            "failures",
            "groups",
            "failed_groups",
            "new_objects",
            "reused_objects",
        ):
            if key in row:
                row[key] = str(row[key])
    for row in summary["ann_region_observations"]:
        for key in ("span_id", "ordinal", "rows", "files", "chunks"):
            row[key] = str(row[key])
    for row in summary["sqlite_sync_observations"]:
        row["span_id"] = str(row["span_id"])
    for row in summary["owned_renewal_refusals"]:
        for key in ("span_id", "ts_ns", "now_ms", "lease_until_ms", "deadline_ms"):
            if row[key] is not None:
                row[key] = str(row[key])
    for aggregates in (
        summary["bm25_census_aggregates"],
        summary["bm25_boundary_aggregates"],
        summary["bm25_live_build_aggregates"],
    ):
        for row in aggregates:
            row.update({key: str(value) for key, value in row.items() if type(value) is int})
    return {
        # An equal-time request must observe its outgoing endpoint first.
        "traceEvents": [*flow_starts, *events],
        "displayTimeUnit": "ns",
        "quantaIndexSummary": summary,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--max-capture-bytes", type=int, default=MAX_CAPTURE_BYTES)
    args = parser.parse_args()

    def bounded_parse(stream: BinaryIO) -> dict[str, Any]:
        if os.fstat(stream.fileno()).st_size > args.max_capture_bytes:
            raise ValueError("causal timeline exceeds offline replay byte limit")
        return parse_stream(stream, max_capture_bytes=args.max_capture_bytes)

    result = chrome_export(_consume_regular_file(args.input, bounded_parse))
    with args.out.open("xb") as stream:
        stream.write(
            json.dumps(result, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()
            + b"\n"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
