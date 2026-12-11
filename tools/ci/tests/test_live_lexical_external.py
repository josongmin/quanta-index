"""Local fake services prove that live rows come from HTTP/process responses."""

import base64
import copy
import hashlib
import json
import os
import selectors
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

import pytest

from tools.benchmark.evidence import CONTROL_DOCUMENT_BYTES
from tools.benchmark.retrieval import live_lexical_external as live
from tools.ci.tests.test_lexical_capture import inputs

pytest_plugins = ["tools.ci.tests.test_lexical_capture"]


@pytest.mark.parametrize(
    ("query", "expected"),
    [
        ("alpha or beta", '"alpha" "or" "beta"'),
        ("AND\tNOT\nlow 123", '"AND" "NOT" "low" "123"'),
        (
            "path:pkg /name/ (x) token~1",
            '"path:pkg" "/name/" "(x)" "token~1"',
        ),
        ('quote"value', '/quote"value/'),
        ('a"b\\c/[x].*', r'/a"b\\c\/\[x\]\.\*/'),
        ("value\\tail", '"value\\tail"'),
    ],
)
def test_cs_nl_literal_query_has_independent_syntax_goldens(query, expected):
    assert live._cs_literal_query(query) == expected


@pytest.mark.parametrize("query", ["", " \t\n", "alpha\x00beta", None])
def test_cs_nl_literal_query_refuses_unrepresentable_data(query):
    with pytest.raises(ValueError, match="cs natural-language query"):
        live._cs_literal_query(query)


def test_cs_nl_capture_preserves_literal_request_and_argv(tmp_path, monkeypatch):
    task = {"task_id": "N1", "query": "alpha or beta path:missing"}
    effective = '"alpha" "or" "beta" "path:missing"'
    binary = tmp_path / "cs"
    target = tmp_path / "raw.json"
    calls = []

    def process(argv, timeout):
        calls.append(argv)
        assert argv[-1] == effective
        assert timeout == 60
        return 0, b"null", b"", 2.0

    monkeypatch.setattr(live, "_process", process)
    row = live._cs(binary, task, [], tmp_path, {}, target, literal_query=True)
    assert row["submitted_query"] == task["query"]
    assert row["request_query"] == effective
    assert row["request_mode"] == "natural_language_file_search"
    assert row["paths"] == []
    assert json.loads(target.with_suffix(".process.json").read_bytes())["argv"] == calls[0]


@pytest.mark.parametrize(
    ("query", "expected"),
    [
        ("math/rand and math/rand/v2?", r"math\/rand and math\/rand\/v2\?"),
        (
            'field:x +y (z) [a] {b} ^2 ~1 * ? ! && || \\"q"',
            r"field\:x \+y \(z\) \[a\] \{b\} \^2 \~1 \* \? \! \&\& \|\| \\\"q\"",
        ),
        ("AND\tOR\nNOT and or not", '"AND"\t"OR"\n"NOT" and or not'),
    ],
)
def test_opengrok_nl_literal_query_has_fixed_lucene_escape_goldens(query, expected):
    assert live._opengrok_query(query, literal_query=True) == expected
    assert live._opengrok_query(query) == query


def test_opengrok_nl_capture_preserves_submitted_and_effective_query(tmp_path, monkeypatch):
    query = "How does math/rand/v2 work?"
    effective = r"How does math\/rand\/v2 work\?"
    config = {"project": "fixture", "server_image_digest": "a" * 64}
    task = {"task_id": "N1", "query": query}
    raw = json.dumps(
        {"time": 1, "resultCount": 0, "results": {}, "startDocument": 0, "endDocument": 0}
    ).encode()
    calls = []

    def http(_config, endpoint, params, accept):
        calls.append((endpoint, params, accept))
        assert params["full"] == effective
        return 200, "application/json", raw, 2.0

    monkeypatch.setattr(live, "_http", http)
    row = live._opengrok(config, task, [], tmp_path, {}, tmp_path / "raw.json", literal_query=True)
    assert row["submitted_query"] == query
    assert row["request_query"] == effective
    assert row["request_mode"] == "natural_language_file_search"
    assert len(calls) == 1
    assert (tmp_path / "raw.json").read_bytes() == raw
    assert live._opengrok_response(
        config, task, [], tmp_path, {}, 200, "application/json", raw, 2.0, literal_query=True
    ) == {key: value for key, value in row.items() if key != "completed_response"}
    live._validate_completed_row(row, row["file_paths_top_10"])


def test_completed_clock_covers_request_and_normalization_but_excludes_persistence(
    tmp_path, monkeypatch
):
    ticks = [0]
    raw = json.dumps(
        {"time": 1, "resultCount": 0, "results": {}, "startDocument": 0, "endDocument": 0}
    ).encode()
    native_query = live._opengrok_query
    native_paths = live._opengrok_native_paths
    native_row = live._row
    native_sha = live._sha
    native_write = live._write

    def query(value, **kwargs):
        ticks[0] += 2_000_000
        return native_query(value, **kwargs)

    def http(*args, **kwargs):
        ticks[0] += 3_000_000
        return 200, "application/json", raw, 3.0

    def paths(*args, **kwargs):
        ticks[0] += 5_000_000
        return native_paths(*args, **kwargs)

    def score(*args, **kwargs):
        ticks[0] += 7_000_000
        return native_row(*args, **kwargs)

    def sha(*args, **kwargs):
        ticks[0] += 9_000_000
        return native_sha(*args, **kwargs)

    def write(*args, **kwargs):
        ticks[0] += 11_000_000
        return native_write(*args, **kwargs)

    monkeypatch.setattr(live.time, "monotonic_ns", lambda: ticks[0])
    monkeypatch.setattr(live, "_opengrok_query", query)
    monkeypatch.setattr(live, "_http", http)
    monkeypatch.setattr(live, "_opengrok_native_paths", paths)
    monkeypatch.setattr(live, "_row", score)
    monkeypatch.setattr(live, "_sha", sha)
    monkeypatch.setattr(live, "_write", write)
    row = live._opengrok(
        {"project": "fixture", "server_image_digest": "a" * 64},
        {"task_id": "T1", "query": "symbol"},
        [],
        tmp_path,
        {},
        tmp_path / "raw.json",
    )
    assert row["elapsed_ms"] == 3.0
    assert row["completed_response"]["duration_ns"] == 10_000_000
    assert ticks[0] == 62_000_000
    live._validate_completed_row(row, [])
    for mutation in (
        lambda value: value["completed_response"].__setitem__("duration_ns", -1),
        lambda value: value["completed_response"].__setitem__("output_sha256", "0" * 64),
    ):
        changed = copy.deepcopy(row)
        mutation(changed)
        with pytest.raises(ValueError, match="completed response"):
            live._validate_completed_row(changed, [])
    with pytest.raises(ValueError, match="completed response"):
        live._validate_completed_row(row, ["forged.go"])


def test_sourcegraph_completed_clock_excludes_evidence_replay_and_raw_writes(tmp_path, monkeypatch):
    ticks = [0]
    task = {"task_id": "T1", "query": "symbol"}
    config = {"repository": "benchmark/fixture", "server_image_digest": "a" * 64}
    manifest = {
        "repository_commit": "b" * 40,
        "files": [{"path": "src/a.go", "file_sha256": "c" * 64}],
    }
    original_write = live._write

    def query(*args, **kwargs):
        ticks[0] += 2_000_000
        return "pinned query"

    def http(*args, **kwargs):
        ticks[0] += 3_000_000
        return 200, "text/event-stream", b"native", 3.0

    def normalized(*args, **kwargs):
        ticks[0] += 5_000_000
        return [], [], [], 0, 0

    def replay(*args, **kwargs):
        ticks[0] += 7_000_000
        return live._row(task, [], [], 3.0, file_paths_top_10=[])

    def write(*args, **kwargs):
        ticks[0] += 11_000_000
        return original_write(*args, **kwargs)

    monkeypatch.setattr(live.time, "monotonic_ns", lambda: ticks[0])
    monkeypatch.setattr(live.sourcegraph, "query_expression", query)
    monkeypatch.setattr(live.sourcegraph, "normalize_stream", normalized)
    monkeypatch.setattr(live, "_http", http)
    monkeypatch.setattr(live, "_sourcegraph_response", replay)
    monkeypatch.setattr(live, "_write", write)
    row = live._sourcegraph(config, task, [], manifest, tmp_path, {}, tmp_path / "raw.stream")
    assert row["completed_response"]["duration_ns"] == 10_000_000
    assert ticks[0] == 39_000_000
    live._validate_completed_row(row, [])


def index_scope_fixture(
    tmp_path,
    *,
    manifest_raw=None,
    config=None,
    projection=None,
    snapshot=None,
    view=None,
    release_digest=None,
):
    """Fixed two-file oracle, or source-bound inputs from the HTTP fixture."""
    scope = live.sourcegraph_index_scope
    root = tmp_path / "native-audit"
    root.mkdir()
    paths_root = tmp_path / "path-audit"
    paths_root.mkdir()
    release_digest = release_digest or "sha256:" + "e" * 64
    contents = {"a.go": b"func A() {}\n", "b.go": b"func B() {}\n"}
    if manifest_raw is None:
        manifest_raw = json.dumps(
            {
                "repository_commit": "f" * 40,
                "files": [
                    {"path": name, "file_sha256": live._sha(body)}
                    for name, body in contents.items()
                ],
            }
        ).encode()
    manifest = json.loads(manifest_raw)
    files = manifest["files"]
    if config is None:
        config = {
            "repository": "benchmark/fixture",
            "server_image_digest": "a" * 64,
            "backend_snapshot": {
                "root": str(tmp_path / "index"),
                "container_id": "c" * 64,
                "mount_destination": "/index",
                "container_port": "7080/tcp",
            },
        }
    if projection is None:
        projection = {
            "source_revision": manifest["repository_commit"],
            "projection_revision": "d" * 40,
        }
    if snapshot is None:
        rows = [{"path": "fixture.zoekt", "sha256": live._sha(b"fixed-index"), "bytes": 11}]
        snapshot = {
            "runtime": {
                "container_id": "c" * 64,
                "image_sha256": "a" * 64,
                "pid": 123,
                "started_at": "2026-10-04T00:00:00Z",
                "restart_count": 0,
                "mount_source": config["backend_snapshot"]["root"],
                "mount_destination": "/index",
                "container_port": "7080/tcp",
                "service_port": 18080,
            },
            "files": rows,
            "tree_sha256": live._sha(live.canonical_json(rows).encode()),
        }
    repo = config["repository"].removeprefix("benchmark/")
    runtime = snapshot["runtime"]
    native_runtime = {
        "container_id": runtime["container_id"],
        "image_id": "sha256:" + runtime["image_sha256"],
        "pid": runtime["pid"],
        "started_at": runtime["started_at"],
        "restart_count": runtime["restart_count"],
        "mounts": [
            {
                "Type": "bind",
                "Source": runtime["mount_source"],
                "Destination": runtime["mount_destination"],
                "RW": False,
            }
        ],
    }

    def write(path, value):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(value, sort_keys=True))

    native_index = {"runtime": native_runtime, "files": snapshot["files"]}
    for phase in ("before", "after"):
        write(root / f"native-index-{phase}.json", native_index)
        write(paths_root / f"native-index-{phase}.json", snapshot)
    native_rows = []
    for file in files:
        body = (view / file["path"]).read_bytes() if view else contents[file["path"]]
        path = root / "native-file-bodies" / repo / file["path"]
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(body)
        native_rows.append(
            {
                "repository": repo,
                "path": file["path"],
                "file_sha256": file["file_sha256"],
                "actual_sha256": live._sha(body),
                "bytes": len(body),
                "http_status": 200,
                "matches": True,
                "seconds": 0.01,
            }
        )
    (root / "native-rows.jsonl").write_text("".join(json.dumps(row) + "\n" for row in native_rows))
    for name in ("zoekt-webserver", "native-worker.py", "probe_native_contents.py"):
        (root / name).write_bytes(name.encode())
    manifest_path = tmp_path / "manifests" / repo / "code_only.json"
    manifest_path.parent.mkdir(parents=True)
    manifest_path.write_bytes(manifest_raw)
    write(
        root / "precommit.json",
        {
            "native_runtime": native_runtime,
            "native_binary_sha256": live._sha_file(root / "zoekt-webserver"),
            "worker_sha256": live._sha_file(root / "native-worker.py"),
            "script_sha256": live._sha_file(root / "probe_native_contents.py"),
            "tasks": len(files),
            "manifest_sha256": {str(manifest_path): live._sha(manifest_raw)},
        },
    )
    write(
        root / "owned-probe-cleanup.json",
        {
            "deployed_binary_sha256": live._sha_file(root / "zoekt-webserver"),
            "only_owned_reader_stopped": True,
        },
    )
    write(
        root / "result.json",
        {
            "status": "VERIFIED",
            "qualified": False,
            "bindings_unchanged": True,
            "failures": [],
            "worker_exit": 0,
            "release_digest": release_digest,
            "rows_sha256": live._sha_file(root / "native-rows.jsonl"),
            "expected_files": len(files),
            "observed_files": len(files),
            "matched_files": len(files),
        },
    )
    revision = projection["projection_revision"]
    hits = [
        {
            "type": "path",
            "repository": config["repository"],
            "commit": revision,
            "path": row["path"],
        }
        for row in files
    ]
    stream = b"".join(
        b"event: " + kind.encode() + b"\ndata: " + json.dumps(data).encode() + b"\n\n"
        for kind, data in [
            ("matches", hits),
            ("progress", {"done": True, "matchCount": len(hits), "skipped": []}),
            ("done", {}),
        ]
    )
    (paths_root / f"{repo}.stream").write_bytes(stream)
    write(
        paths_root / "summary.json",
        {
            "qualified": False,
            "status": "path_index_observed",
            "release_digest": release_digest,
            "server_image_digest": config["server_image_digest"],
            "native_index_sha256": snapshot["tree_sha256"],
            "repositories": [
                {
                    "repository": repo,
                    "source_commit": manifest["repository_commit"],
                    "projection_commit": revision,
                    "files": len(files),
                    "native_match_count": len(files),
                    "raw_stream_sha256": live._sha(stream),
                    "query": f".* repo:^benchmark/{repo}$ rev:{revision} type:path patternType:regexp count:all",
                }
            ],
        },
    )
    receipt = {
        "schema": "external_index_scope_v1",
        "backend": "sourcegraph_zoekt",
        "scope": scope.SCOPE,
        "qualified_comparison": False,
        "release_digest": release_digest,
        "repository": repo,
        "repository_commit": manifest["repository_commit"],
        "corpus_manifest_sha256": live._sha(manifest_raw),
        "files": files,
        "native_index_inventory_sha256": live._sha_file(root / "native-index-before.json"),
        "native_runtime": native_runtime,
        "native_binary_sha256": live._sha_file(root / "zoekt-webserver"),
        "native_capture_root": str(root),
        "native_rows_sha256": live._sha_file(root / "native-rows.jsonl"),
        "path_inventory_proof": str(paths_root / "summary.json"),
        "limitations": [
            "No assertion of every posting's correctness",
            "No human qrels claim",
            "No speed qualification",
        ],
    }
    receipt_path = root / "receipt.json"
    write(receipt_path, receipt)
    return receipt_path, dict(
        manifest_raw=manifest_raw,
        release_digest=release_digest,
        config=config,
        projection=projection,
        snapshot=snapshot,
    )


def test_native_index_scope_replays_exact_paths_and_stored_bytes(tmp_path):
    receipt, args = index_scope_fixture(tmp_path)
    result = live.sourcegraph_index_scope.verify(receipt, **args)
    assert result["files"] == 2
    assert result["scope"] == "indexed_path_inventory_and_native_stored_document_bytes"
    assert result["projection_revision"] == "d" * 40
    assert result["receipt_sha256"] == "sha256:" + live._sha_file(receipt)
    assert "qualified" not in result
    assert result["proof_level"] == "legacy_native_scope_v1"
    with pytest.raises(ValueError, match="owned guest proof is required"):
        live.sourcegraph_index_scope.verify(receipt, require_owned_service=True, **args)


def _bind_owned_service_fixture(receipt_path, fault="none"):
    root = receipt_path.parent
    receipt = json.loads(receipt_path.read_text())
    precommit = json.loads((root / "precommit.json").read_text())
    result = json.loads((root / "result.json").read_text())
    guest_sha = receipt["native_binary_sha256"]
    translator = b"rosetta translator fixture"
    translator_sha = live._sha(translator)
    (root / "native-translator").write_bytes(translator)
    listener = {"port": 6071, "pid": 91, "start_ticks": 1001, "exe_sha256": translator_sha}
    guest_path = "/usr/local/bin/zoekt-webserver"
    argv = [guest_path, "-index", "/index", "-listen", "127.0.0.1:6071", "-html=true"]
    guest = {
        "pid": 91,
        "start_ticks": 1001,
        "argv": argv,
        "guest_path": guest_path,
        "guest_sha256": guest_sha,
        "guest_dev_major": 0,
        "guest_dev_minor": 64,
        "guest_inode": 333,
        "guest_size": (root / "zoekt-webserver").stat().st_size,
        "guest_mappings": [
            {
                "permissions": "r-xp",
                "device": "00:40",
                "inode": 333,
                "path": guest_path,
            }
        ],
        "translator_sha256": translator_sha,
    }
    owned = {
        "kind": "owned_zoekt_webserver",
        "invocation_id": "a" * 32,
        "supervisor_pid": 90,
        "supervisor_start_ticks": 1000,
        "child_pid": 91,
        "child_start_ticks": 1001,
        "guest_path": guest_path,
        "guest_sha256": guest_sha,
        "guest_dev_major": 0,
        "guest_dev_minor": 64,
        "guest_inode": 333,
        "guest_size": guest["guest_size"],
        "argv": argv,
        "listener": listener,
        "guest": guest,
        "image_id": receipt["native_runtime"]["image_id"],
    }
    receipt["native_owned_service"] = owned
    precommit.update(native_owned_service=owned, native_server_process=listener)
    result.update(native_owned_service=owned, native_server_process=listener)
    service_cleanup = {
        "invocation_id": owned["invocation_id"],
        "tombstone_created": True,
        "owned_child_stopped": True,
        "owned_supervisor_stopped": True,
    }
    if fault == "mapped_inode":
        guest["guest_mappings"][0]["inode"] = 334
    elif fault == "translator_bytes":
        (root / "native-translator").write_bytes(b"foreign translator")
    elif fault == "cleanup":
        service_cleanup["owned_child_stopped"] = False
    receipt_path.write_text(json.dumps(receipt))
    (root / "precommit.json").write_text(json.dumps(precommit))
    (root / "result.json").write_text(json.dumps(result))
    (root / "owned-service-cleanup.json").write_text(json.dumps(service_cleanup))
    return receipt_path


@pytest.mark.parametrize("fault", ["none", "mapped_inode", "translator_bytes", "cleanup"])
def test_owned_native_service_replay_binds_guest_translator_and_stop(tmp_path, fault):
    receipt_path, args = index_scope_fixture(tmp_path)
    _bind_owned_service_fixture(receipt_path, fault)
    if fault == "none":
        assert live.sourcegraph_index_scope.verify(receipt_path, **args)["proof_level"] == (
            "owned_guest_translator_v1"
        )
    else:
        with pytest.raises(ValueError, match="native Zoekt"):
            live.sourcegraph_index_scope.verify(receipt_path, **args)


@pytest.mark.parametrize("valid_marker", [True, False])
def test_owned_web_cleanup_retries_only_same_invocation_tombstone(tmp_path, valid_marker):
    scope = live.sourcegraph_index_scope
    token = "f" * 32
    proc = tmp_path / "proc"
    proc.mkdir()
    marker_prefix = tmp_path / "qi-sg-owned-web-"
    marker = tmp_path / f"qi-sg-owned-web-{token}.cancel"
    marker.write_text(token if valid_marker else "different-invocation")
    script = (
        scope._OWNED_WEB_STOP.replace('"/proc"', repr(str(proc)))
        .replace('"/proc/"', repr(str(proc) + "/"))
        .replace('"/tmp/qi-sg-owned-web-"', repr(str(marker_prefix)))
    )
    completed = subprocess.run(
        [
            sys.executable,
            "-c",
            script,
            token,
            "/usr/local/bin/zoekt-webserver",
            "/index-attestation",
            "6071",
            "a" * 64,
            "0",
            "0",
            "0",
            "0",
        ],
        capture_output=True,
        timeout=2,
        check=False,
    )
    if valid_marker:
        assert completed.returncode == 0, completed.stderr
        assert json.loads(completed.stdout)["owned_child_stopped"] is True
    else:
        assert completed.returncode == 2


def test_owned_web_supervisor_refuses_late_start_before_exec(tmp_path):
    scope = live.sourcegraph_index_scope
    token = "e" * 32
    marker_prefix = tmp_path / "qi-sg-owned-web-"
    (tmp_path / f"qi-sg-owned-web-{token}.cancel").write_text(token)
    script = scope._OWNED_WEB_SUPERVISOR.replace(
        '"/tmp/qi-sg-owned-web-"', repr(str(marker_prefix))
    )
    completed = subprocess.run(
        [sys.executable, "-c", script, token, "/no/webserver", "/index", "6071"],
        capture_output=True,
        timeout=2,
        check=False,
    )
    assert completed.returncode == 7
    assert completed.stdout == b""


def test_owned_web_refuses_image_mount_shadow_before_start(monkeypatch):
    scope = live.sourcegraph_index_scope
    container_id = "c" * 64
    image_id = "sha256:" + "a" * 64
    inspected = [
        {
            "Id": container_id,
            "Image": image_id,
            "Mounts": [{"Destination": "/usr/local/bin"}],
        }
    ]
    monkeypatch.setattr(
        live, "_process", lambda *_args: (0, json.dumps(inspected).encode(), b"", 0.01)
    )
    with pytest.raises(ValueError, match="shadowed by a mount"):
        scope._image_guest_binary(container_id, image_id, "/usr/local/bin/zoekt-webserver")


@pytest.mark.parametrize("cleanup_fails", [False, True])
def test_owned_web_refuses_malformed_supervisor_identity_before_listener(
    monkeypatch, cleanup_fails, caplog
):
    scope = live.sourcegraph_index_scope
    original_popen = subprocess.Popen
    local = "import json,time;print(json.dumps({'kind':'wrong'}),flush=True);time.sleep(5)"
    monkeypatch.setattr(scope, "_image_guest_binary", lambda *_args: None)
    monkeypatch.setattr(
        scope,
        "_native_server_process",
        lambda *_args: (_ for _ in ()).throw(
            ValueError("native Zoekt listener absent on requested port")
        ),
    )
    monkeypatch.setattr(
        scope.subprocess,
        "Popen",
        lambda *_args, **_kwargs: original_popen(
            [sys.executable, "-c", local],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
        ),
    )

    def stop(_container, process, *_args):
        process.kill()
        process.wait(timeout=2)
        process.stdin.close()
        process.stdout.close()
        if cleanup_fails:
            raise ValueError("Docker daemon unavailable")

    monkeypatch.setattr(scope, "_stop_owned_web", stop)
    with pytest.raises(ValueError, match="start identity differs"):
        scope._start_owned_web(
            "c" * 64, "sha256:" + "a" * 64, "/usr/local/bin/zoekt-webserver", "/index", 6071
        )
    if cleanup_fails:
        assert caplog.records[-1].message == "Owned Zoekt service cleanup failed"
        assert str(caplog.records[-1].exc_info[1]) == "Docker daemon unavailable"


@pytest.mark.parametrize("cleanup_fails", [False, True])
def test_native_body_failure_survives_owned_service_cleanup(
    monkeypatch, tmp_path, cleanup_fails, caplog
):
    scope = live.sourcegraph_index_scope
    primary = ValueError("native body differs from independent corpus")
    cause = OSError("native source lost")
    primary.__cause__ = cause
    process = object()
    owned = {"invocation_id": "e" * 32}
    stopped = []
    monkeypatch.setattr(scope, "_start_owned_web", lambda *_args: (process, owned))

    def fail(*_args, **_kwargs):
        raise primary

    def stop(*args):
        stopped.append(args)
        if cleanup_fails:
            raise ValueError("Docker daemon unavailable")

    monkeypatch.setattr(scope, "_native_stored_content_running", fail)
    monkeypatch.setattr(scope, "_stop_owned_web", stop)
    with pytest.raises(ValueError, match="native body differs") as caught:
        scope._native_stored_content(
            tmp_path,
            config={},
            manifest_path=tmp_path / "manifest.json",
            manifest_raw=b"{}",
            files=[],
            repository="example",
            release_digest="a" * 64,
            snapshot={
                "runtime": {
                    "container_id": "c" * 64,
                    "image_sha256": "a" * 64,
                    "mount_destination": "/index-attestation",
                }
            },
            native_port=6071,
            native_binary_path="/usr/local/bin/zoekt-webserver",
            control_sha256={},
        )
    assert caught.value is primary
    assert primary.__cause__ is cause
    assert len(stopped) == 1
    assert stopped[0][1] is process
    if cleanup_fails:
        assert caplog.records[-1].message == "Owned Zoekt service cleanup failed"
        assert str(caplog.records[-1].exc_info[1]) == "Docker daemon unavailable"


@pytest.mark.parametrize(
    ("exit_code", "reason"),
    [
        (10, "listener absent on requested port"),
        (11, "ambiguous listening sockets"),
        (12, "no inspectable process owner"),
        (13, "multiple process owners"),
        (14, "executable differs from prior identity"),
        (1, "could not be inspected"),
    ],
)
def test_native_listener_probe_refuses_with_specific_bound_failure(monkeypatch, exit_code, reason):
    monkeypatch.setattr(live, "_process", lambda *_args: (exit_code, b"", b"", 0.01))
    with pytest.raises(ValueError, match=reason):
        live.sourcegraph_index_scope._native_server_process("c" * 64, 6071)


def test_native_listener_probe_rejects_empty_proc_socket_inventory(tmp_path, monkeypatch):
    proc_root = tmp_path / "proc"
    (proc_root / "net").mkdir(parents=True)
    for table in ("tcp", "tcp6"):
        (proc_root / "net" / table).write_text("sl local_address rem_address st inode\n")

    def process(argv, _timeout):
        script = argv[5].replace("/proc", str(proc_root))
        completed = subprocess.run(
            [sys.executable, "-c", script, "6071", "-"],
            capture_output=True,
            timeout=2,
            check=False,
        )
        return completed.returncode, completed.stdout, completed.stderr, 0.01

    monkeypatch.setattr(live, "_process", process)
    with pytest.raises(ValueError, match="listener absent on requested port"):
        live.sourcegraph_index_scope._native_server_process("c" * 64, 6071)


@pytest.mark.parametrize(
    "fault",
    [
        "duplicate",
        "foreign",
        "skipped",
        "skipped_missing",
        "skipped_object",
        "count",
        "missing",
        "oversize",
    ],
)
def test_native_path_inventory_producer_uses_terminal_complete_raw_stream(tmp_path, fault):
    receipt, args = index_scope_fixture(tmp_path)
    repo = args["config"]["repository"]
    revision = args["projection"]["projection_revision"]
    stream = (
        Path(json.loads(receipt.read_bytes())["path_inventory_proof"]).parent / "fixture.stream"
    ).read_bytes()
    events = live.sourcegraph._events(stream)
    if fault == "duplicate":
        events[0][1].append(copy.deepcopy(events[0][1][0]))
        events[1][1]["matchCount"] += 1
    elif fault == "foreign":
        events[0][1][0]["repository"] = "benchmark/foreign"
    elif fault == "skipped":
        events[1][1]["skipped"] = [{"reason": "limit"}]
    elif fault == "skipped_missing":
        del events[1][1]["skipped"]
    elif fault == "skipped_object":
        events[1][1]["skipped"] = {}
    elif fault == "count":
        events[1][1]["matchCount"] += 1
    elif fault == "missing":
        events[0][1].pop()
        events[1][1]["matchCount"] -= 1
    if fault != "oversize":
        stream = b"".join(
            b"event: " + kind.encode() + b"\ndata: " + json.dumps(data).encode() + b"\n\n"
            for kind, data in events
        )
    else:
        stream = stream + b"x" * live.sourcegraph_index_scope.MAX_STREAM_BYTES
    with pytest.raises(ValueError):
        live.sourcegraph_index_scope._path_stream_inventory(
            stream, repository=repo, revision=revision, expected={"a.go", "b.go"}
        )


@pytest.mark.parametrize("fault", ["foreign", "wrong_hash", "boolean_status", "extra", "oversize"])
def test_native_stored_body_producer_refuses_raw_worker_drift(fault, monkeypatch):
    scope = live.sourcegraph_index_scope
    body = b"func A() {}\n"
    job = {"repository": "fixture", "path": "a.go", "file_sha256": live._sha(body)}
    row = {
        **job,
        "http_status": 200,
        "actual_sha256": live._sha(body),
        "bytes": len(body),
        "matches": True,
        "seconds": 0.01,
        "body_base64": base64.b64encode(body).decode("ascii"),
    }
    assert scope._native_worker_row(json.dumps(row).encode(), job)[1] == body
    if fault == "foreign":
        row["repository"] = "foreign"
    elif fault == "wrong_hash":
        row["actual_sha256"] = "0" * 64
    elif fault == "boolean_status":
        row["http_status"] = True
    elif fault == "extra":
        row["unknown"] = True
    else:
        monkeypatch.setattr(scope, "MAX_NATIVE_BODY_BYTES", len(body) - 1)
    with pytest.raises(ValueError):
        scope._native_worker_row(json.dumps(row).encode(), job)


def test_native_index_scope_replays_listener_process_binding(tmp_path):
    receipt, args = index_scope_fixture(tmp_path)
    root = receipt.parent
    binary_sha = live._sha_file(root / "zoekt-webserver")
    process = {"port": 6071, "pid": 217, "start_ticks": 123456, "exe_sha256": binary_sha}
    for name in ("precommit.json", "result.json"):
        path = root / name
        document = json.loads(path.read_bytes())
        document["native_server_process"] = process
        path.write_text(json.dumps(document))
    live.sourcegraph_index_scope.verify(receipt, **args)
    path = root / "result.json"
    document = json.loads(path.read_bytes())
    document["native_server_process"]["pid"] += 1
    path.write_text(json.dumps(document))
    with pytest.raises(ValueError, match="listener process proof differs"):
        live.sourcegraph_index_scope.verify(receipt, **args)
    document["native_server_process"]["pid"] -= 1
    document["native_server_process"]["start_ticks"] += 1
    path.write_text(json.dumps(document))
    with pytest.raises(ValueError, match="listener process proof differs"):
        live.sourcegraph_index_scope.verify(receipt, **args)


def test_native_index_scope_replays_control_file_bytes(tmp_path):
    receipt, args = index_scope_fixture(tmp_path)
    control = tmp_path / "control.json"
    control.write_text('{"source":"fixed"}')
    controls = {str(control): live._sha_file(control)}
    for name in ("precommit.json", "result.json"):
        path = receipt.parent / name
        document = json.loads(path.read_bytes())
        document["control_sha256"] = controls
        path.write_text(json.dumps(document))
    live.sourcegraph_index_scope.verify(receipt, **args)
    control.write_text('{"source":"changed"}')
    with pytest.raises(ValueError, match="control bytes differ"):
        live.sourcegraph_index_scope.verify(receipt, **args)


def test_native_index_scope_requires_exact_owned_reader_cleanup(tmp_path):
    receipt, args = index_scope_fixture(tmp_path)
    invocation = "a" * 32
    reader = {
        "kind": "native_worker_start",
        "invocation_id": invocation,
        "pid": 321,
        "start_ticks": 98765,
    }
    precommit = receipt.parent / "precommit.json"
    result = receipt.parent / "result.json"
    cleanup = receipt.parent / "owned-probe-cleanup.json"
    for path, update in (
        (precommit, {"reader_invocation_id": invocation}),
        (result, {"reader_invocation_id": invocation, "reader_identity": reader}),
        (
            cleanup,
            {
                "reader_invocation_id": invocation,
                "reader_identity": reader,
                "remote_cleanup": {
                    "invocation_id": invocation,
                    "matched": [],
                    "stopped": True,
                    "tombstone_created": True,
                },
            },
        ),
    ):
        document = json.loads(path.read_bytes())
        document.update(update)
        path.write_text(json.dumps(document))
    live.sourcegraph_index_scope.verify(receipt, **args)
    document = json.loads(cleanup.read_bytes())
    document["remote_cleanup"]["invocation_id"] = "b" * 32
    cleanup.write_text(json.dumps(document))
    with pytest.raises(ValueError, match="owned reader cleanup differs"):
        live.sourcegraph_index_scope.verify(receipt, **args)
    document["remote_cleanup"]["invocation_id"] = invocation
    document["remote_cleanup"]["tombstone_created"] = False
    cleanup.write_text(json.dumps(document))
    with pytest.raises(ValueError, match="owned reader cleanup differs"):
        live.sourcegraph_index_scope.verify(receipt, **args)


def test_native_worker_refuses_late_start_after_cleanup(tmp_path):
    scope = live.sourcegraph_index_scope
    invocation = "f" * 32
    cancel_path = tmp_path / ("qi-sg-owned-reader-" + invocation + ".cancel")
    # The worker uses the container's /tmp. Run under an isolated TMPDIR only
    # after replacing that literal path with the fixture's explicit directory.
    worker = scope._NATIVE_WORKER.replace(
        '"/tmp/qi-sg-owned-reader-"',
        repr(str(tmp_path / "qi-sg-owned-reader-")),
    )
    cancel_path.write_text(invocation)
    completed = subprocess.run(
        [sys.executable, "-c", worker, "6071", invocation],
        input="[]\n",
        text=True,
        capture_output=True,
        timeout=2,
        check=False,
    )
    assert completed.returncode == 7
    assert completed.stdout == ""
    assert completed.stderr == ""


@pytest.mark.parametrize(
    "fault",
    ["ok", "stall", "stdin_stall", "no_newline", "trickle", "stderr_overflow", "extra_row"],
)
def test_native_reader_pump_enforces_deadline_and_stream_bounds(tmp_path, fault):
    scope = live.sourcegraph_index_scope
    body = b"stored native bytes\n"
    job = {"repository": "fixture", "path": "a.go", "file_sha256": live._sha(body)}
    row = {
        **job,
        "http_status": 200,
        "actual_sha256": live._sha(body),
        "bytes": len(body),
        "matches": True,
        "seconds": 0.01,
        "body_base64": base64.b64encode(body).decode("ascii"),
    }
    source = """import sys, time
mode = sys.argv[2]
if mode == "stdin_stall":
    time.sleep(2)
sys.stdin.readline()
raw = sys.argv[1].encode()
if mode == "stall":
    time.sleep(2)
elif mode == "no_newline":
    sys.stdout.buffer.write(raw[:-1]); sys.stdout.flush(); time.sleep(2)
elif mode == "trickle":
    for byte in raw:
        sys.stdout.buffer.write(bytes([byte])); sys.stdout.flush(); time.sleep(0.03)
elif mode == "stderr_overflow":
    sys.stderr.buffer.write(b"x" * 65537); sys.stderr.flush()
elif mode == "extra_row":
    sys.stdout.buffer.write(raw * 2); sys.stdout.flush()
else:
    sys.stdout.buffer.write(raw); sys.stdout.flush()
"""
    argv = [sys.executable, "-c", source, json.dumps(row) + "\n", fault]
    if fault == "ok":
        assert scope._drain_native_worker(
            argv, [job], tmp_path, capture_seconds=2, row_seconds=1
        ) == (1, None)
        assert (tmp_path / "native-file-bodies/fixture/a.go").read_bytes() == body
    else:
        if fault == "stdin_stall":
            job["path"] = "a" * (1024 * 1024)
        with pytest.raises(ValueError):
            scope._drain_native_worker(argv, [job], tmp_path, capture_seconds=0.5, row_seconds=0.15)


@pytest.mark.parametrize("group_remains", [False, True])
def test_native_reader_cleanup_handles_darwin_group_kill_race(tmp_path, monkeypatch, group_remains):
    scope = live.sourcegraph_index_scope
    body = b"stored native bytes\n"
    job = {"repository": "fixture", "path": "a.go", "file_sha256": live._sha(body)}
    row = {
        **job,
        "http_status": 200,
        "actual_sha256": live._sha(body),
        "bytes": len(body),
        "matches": True,
        "seconds": 0.01,
        "body_base64": base64.b64encode(body).decode(),
    }
    child = "import sys,time;sys.stdin.readline();sys.stdout.write(sys.argv[1]*2);sys.stdout.flush();time.sleep(5)"

    def killpg(_pid, sig):
        if sig == signal.SIGKILL:
            raise PermissionError("exited group leader")
        if not group_remains:
            raise ProcessLookupError("group absent after direct child reap")

    monkeypatch.setattr(scope.os, "killpg", killpg)
    expected = (
        "native Zoekt worker process group cleanup unverified"
        if group_remains
        else "native Zoekt worker (returned extra or oversized row|response is missing or exceeds bound)"
    )
    with pytest.raises(ValueError, match=expected):
        scope._drain_native_worker(
            [sys.executable, "-c", child, json.dumps(row) + "\n"],
            [job],
            tmp_path,
            capture_seconds=2,
            row_seconds=1,
        )


@pytest.mark.parametrize(
    "fault",
    [
        "body",
        "missing_body",
        "binary",
        "worker",
        "source",
        "qualified",
        "other_repository",
        "index",
        "process",
        "restart",
        "writable_mount",
        "http_boolean",
        "row_duplicate",
        "row_missing",
        "path_commit",
        "path_extra",
        "path_partial",
        "path_skipped",
        "path_skipped_missing",
        "path_count",
        "path_count_float",
        "manifest_input",
    ],
)
def test_native_index_scope_refuses_independent_binding_faults(tmp_path, fault):
    receipt_path, args = index_scope_fixture(tmp_path)
    root = receipt_path.parent
    receipt = json.loads(receipt_path.read_bytes())
    paths = Path(receipt["path_inventory_proof"])
    if fault in {"body", "missing_body"}:
        p = root / "native-file-bodies/fixture/a.go"
        p.write_bytes(b"different") if fault == "body" else p.unlink()
    elif fault in {"binary", "worker"}:
        (root / ("zoekt-webserver" if fault == "binary" else "native-worker.py")).write_bytes(
            b"different"
        )
    elif fault == "source":
        receipt["repository_commit"] = "0" * 40
    elif fault == "qualified":
        receipt["qualified_comparison"] = True
    elif fault == "other_repository":
        args["config"]["repository"] = "benchmark/other"
    elif fault == "index":
        args["snapshot"]["files"][0]["sha256"] = "0" * 64
    elif fault in {"process", "restart"}:
        args["snapshot"]["runtime"]["pid" if fault == "process" else "restart_count"] += 1
    elif fault == "writable_mount":
        for phase in ("before", "after"):
            p = root / f"native-index-{phase}.json"
            value = json.loads(p.read_bytes())
            value["runtime"]["mounts"][0]["RW"] = True
            p.write_text(json.dumps(value))
        receipt["native_runtime"]["mounts"][0]["RW"] = True
        receipt["native_index_inventory_sha256"] = live._sha_file(root / "native-index-before.json")
    elif fault in {"http_boolean", "row_duplicate", "row_missing"}:
        p = root / "native-rows.jsonl"
        rows = [json.loads(line) for line in p.read_text().splitlines()]
        if fault == "http_boolean":
            rows[0]["http_status"] = True
        elif fault == "row_duplicate":
            rows[1] = copy.deepcopy(rows[0])
        else:
            rows.pop()
        p.write_text("".join(json.dumps(row) + "\n" for row in rows))
        receipt["native_rows_sha256"] = live._sha_file(p)
        result = json.loads((root / "result.json").read_bytes())
        result["rows_sha256"] = receipt["native_rows_sha256"]
        (root / "result.json").write_text(json.dumps(result))
    elif fault.startswith("path_"):
        p = paths.parent / "fixture.stream"
        events = live.sourcegraph._events(p.read_bytes())
        if fault == "path_commit":
            events[0][1][0]["commit"] = "0" * 40
        elif fault == "path_extra":
            events[0][1][0]["path"] = "other.go"
        elif fault == "path_skipped":
            events[1][1]["skipped"] = [{"reason": "limit"}]
        elif fault == "path_skipped_missing":
            del events[1][1]["skipped"]
        elif fault == "path_count":
            events[1][1]["matchCount"] += 1
        elif fault == "path_partial":
            events.pop()
        p.write_bytes(
            b"".join(
                b"event: " + kind.encode() + b"\ndata: " + json.dumps(data).encode() + b"\n\n"
                for kind, data in events
            )
        )
        value = json.loads(paths.read_bytes())
        value["repositories"][0]["raw_stream_sha256"] = live._sha_file(p)
        if fault == "path_count":
            value["repositories"][0]["native_match_count"] += 1
        elif fault == "path_count_float":
            value["repositories"][0]["native_match_count"] = float(
                value["repositories"][0]["native_match_count"]
            )
        paths.write_text(json.dumps(value))
    else:
        (tmp_path / "manifests/fixture/code_only.json").write_bytes(b"{}")
    receipt_path.write_text(json.dumps(receipt))
    with pytest.raises((ValueError, OSError)):
        live.sourcegraph_index_scope.verify(receipt_path, **args)


def test_native_index_scope_refuses_evidence_change_during_replay(tmp_path, monkeypatch):
    receipt, args = index_scope_fixture(tmp_path)
    original = live.sourcegraph._events

    def changed_during_replay(raw):
        (receipt.parent / "native-file-bodies/fixture/a.go").write_bytes(b"changed after hash")
        return original(raw)

    monkeypatch.setattr(live.sourcegraph, "_events", changed_during_replay)
    with pytest.raises(ValueError, match="evidence changed during replay"):
        live.sourcegraph_index_scope.verify(receipt, **args)


@pytest.mark.parametrize("entrypoint", ["module", "script"])
def test_native_scope_cli_reaches_input_validation_in_a_fresh_process(tmp_path, entrypoint):
    spec = tmp_path / "invalid-scope.json"
    spec.write_text("{}", encoding="utf-8")
    env = dict(os.environ)
    env.pop("PYTHONPATH", None)
    source_root = Path(live.__file__).resolve().parents[3]
    command = (
        ["-m", "tools.benchmark.retrieval.sourcegraph_index_scope"]
        if entrypoint == "module"
        else [str(source_root / "tools/benchmark/retrieval/sourcegraph_index_scope.py")]
    )
    completed = subprocess.run(
        [
            sys.executable,
            *command,
            "--scope-spec",
            str(spec),
            "--output-root",
            str(tmp_path / "capture"),
            "--native-port",
            "6071",
        ],
        cwd=source_root if entrypoint == "module" else tmp_path,
        env=env,
        capture_output=True,
        text=True,
        timeout=15,
    )
    assert completed.returncode == 2, completed.stderr
    assert "Sourcegraph index scope input spec differs" in completed.stderr
    assert "ModuleNotFoundError" not in completed.stderr
    assert not (tmp_path / "capture").exists()


def test_index_scope_spec_requires_backend_and_projection_binding(tmp_path):
    receipt, args = index_scope_fixture(tmp_path)
    config = {
        **args["config"],
        "base_url": "http://127.0.0.1:18080",
        "projection_git_root": str(tmp_path / "projection"),
        "indexed_scope_receipt": str(receipt),
    }
    keys = {"base_url", "repository", "server_image_digest"}
    optional = {"backend_snapshot", "projection_git_root", "indexed_scope_receipt"}
    assert live._service(config, keys, optional) == config
    for removed in ("backend_snapshot", "projection_git_root"):
        with pytest.raises(ValueError, match="requires backend and projection"):
            live._service(
                {key: value for key, value in config.items() if key != removed}, keys, optional
            )
    with pytest.raises(ValueError, match="canonical absolute"):
        live._service({**config, "indexed_scope_receipt": "relative.json"}, keys, optional)


def test_standalone_cli_bootstraps_its_source_package_from_external_cwd(tmp_path):
    env = dict(os.environ)
    env.pop("PYTHONPATH", None)
    completed = subprocess.run(
        [sys.executable, str(Path(live.__file__).resolve()), "--help"],
        cwd=tmp_path,
        env=env,
        capture_output=True,
        text=True,
        timeout=15,
    )
    assert completed.returncode == 0, completed.stderr
    assert "--spec" in completed.stdout
    assert "--verify" in completed.stdout


def test_bound_release_reuses_one_full_validation_and_refuses_changed_bytes(
    tmp_path, lexical_release_seed, monkeypatch
):
    release = tmp_path / "release"
    shutil.copytree(lexical_release_seed, release)
    original_validate = live.corpus_release.validate
    calls = []

    def validate_once(root):
        calls.append(root)
        return original_validate(root)

    monkeypatch.setattr(live.corpus_release, "validate", validate_once)
    bound = live.BoundRelease.begin(release)
    assert calls == [release]
    assert bound.recheck(release) == bound.document
    assert calls == [release]

    (release / "untracked.txt").write_text("extra")
    with pytest.raises(ValueError, match="complete file bytes changed"):
        bound.recheck(release)
    (release / "untracked.txt").unlink()
    (release / "release.json").write_bytes((release / "release.json").read_bytes() + b" ")
    with pytest.raises(ValueError, match="complete file bytes changed"):
        bound.recheck(release)


def test_bound_release_refuses_swapped_root_and_validator_identity(
    tmp_path, lexical_release_seed, monkeypatch
):
    release = tmp_path / "release"
    shutil.copytree(lexical_release_seed, release)
    bound = live.BoundRelease.begin(release)
    other = tmp_path / "other"
    shutil.copytree(release, other)
    with pytest.raises(ValueError, match="root, owner or complete file bytes changed"):
        bound.recheck(other)

    original_hash = live._sha_file
    owner = Path(live.corpus_release.__file__)
    monkeypatch.setattr(
        live,
        "_sha_file",
        lambda path: "0" * 64 if path == owner else original_hash(path),
    )
    with pytest.raises(ValueError, match="root, owner or complete file bytes changed"):
        bound.recheck(release)


def test_bound_release_refuses_mutation_during_full_validation(
    tmp_path, lexical_release_seed, monkeypatch
):
    release = tmp_path / "release"
    shutil.copytree(lexical_release_seed, release)
    original_validate = live.corpus_release.validate

    def mutate_after_validation(root):
        document = original_validate(root)
        (root / "release.json").write_bytes((root / "release.json").read_bytes() + b" ")
        return document

    monkeypatch.setattr(live.corpus_release, "validate", mutate_after_validation)
    with pytest.raises(ValueError, match="changed during full validation"):
        live.BoundRelease.begin(release)


def _index_scope_batch_fixture(tmp_path, lexical_release_seed, monkeypatch):
    scope = live.sourcegraph_index_scope
    release = tmp_path / "release"
    shutil.copytree(lexical_release_seed, release)
    backend = tmp_path / "backend"
    projection = tmp_path / "projection"
    backend.mkdir()
    projection.mkdir()
    token = tmp_path / "token"
    token.write_text("fixture-token")
    cells = []
    selected = {}
    for repo in ("first", "second"):
        spec_path = tmp_path / f"{repo}.json"
        spec_path.write_text(json.dumps({"repository": repo}))
        selected[spec_path] = {
            "corpus": {"release_path": str(release), "repository": repo},
            "sourcegraph": {
                "token_file": str(token),
                "backend_snapshot": {"root": str(backend)},
                "projection_git_root": str(projection),
            },
        }
        cells.append({"scope_spec": str(spec_path), "output_root": str(tmp_path / f"{repo}-out")})
    batch_path = tmp_path / "batch.json"
    batch_path.write_text(json.dumps({"schema_version": 1, "cells": cells}))
    monkeypatch.setattr(scope, "_capture_spec", lambda path, **_kwargs: selected[path])
    return scope, batch_path, cells, selected, release, token


def test_index_scope_batch_reuses_one_release_and_rechecks_each_cell(
    tmp_path, lexical_release_seed, monkeypatch
):
    scope, batch_path, cells, _, release, _ = _index_scope_batch_fixture(
        tmp_path, lexical_release_seed, monkeypatch
    )
    original = live.corpus_release.validate
    validations = []

    def counted(root):
        validations.append(root)
        return original(root)

    monkeypatch.setattr(live.corpus_release, "validate", counted)
    observed = []

    def capture(path, output, **kwargs):
        bound = kwargs["bound_release"]
        assert bound.recheck(release) == bound.document
        assert kwargs["preflight_controls"]
        observed.append(path)
        return output / "native-audit/receipt.json"

    monkeypatch.setattr(scope, "capture_from_live_spec", capture)
    receipts = scope.capture_scope_batch(
        batch_path, native_port=6071, native_binary_path="/usr/local/bin/zoekt-webserver"
    )
    assert validations == [release.resolve()]
    assert observed == [Path(cell["scope_spec"]) for cell in cells]
    assert receipts == [Path(cell["output_root"]) / "native-audit/receipt.json" for cell in cells]


@pytest.mark.parametrize("fault", ["next_spec", "batch_spec"])
def test_index_scope_batch_refuses_mutation_before_next_cell(
    tmp_path, lexical_release_seed, monkeypatch, fault
):
    scope, batch_path, cells, _, release, _ = _index_scope_batch_fixture(
        tmp_path, lexical_release_seed, monkeypatch
    )

    def capture(_path, output, **_kwargs):
        target = {
            "next_spec": Path(cells[1]["scope_spec"]),
            "batch_spec": batch_path,
        }[fault]
        target.write_bytes(target.read_bytes() + b" ")
        return output / "native-audit/receipt.json"

    monkeypatch.setattr(scope, "capture_from_live_spec", capture)
    with pytest.raises(ValueError, match="changed"):
        scope.capture_scope_batch(
            batch_path, native_port=6071, native_binary_path="/usr/local/bin/zoekt-webserver"
        )


def _actual_index_scope_capture_fixture(tmp_path, lexical_release_seed, monkeypatch):
    """Exercise the real scope producer with only external services replaced."""
    scope = live.sourcegraph_index_scope
    release = tmp_path / "release"
    shutil.copytree(lexical_release_seed, release)
    document = json.loads((release / "release.json").read_bytes())
    repository = document["repositories"][0]
    manifest_path = release / repository["views"]["code_only"]["manifest"]
    manifest = json.loads(manifest_path.read_bytes())
    spec_path = tmp_path / "scope.json"
    spec_path.write_text("{}")
    token = tmp_path / "token"
    token.write_text("fixture-token")
    backend = tmp_path / "backend"
    projection_root = tmp_path / "projection"
    backend.mkdir()
    projection_root.mkdir()
    config = {
        "repository": "benchmark/fixture",
        "token_file": str(token),
        "backend_snapshot": {"root": str(backend)},
        "projection_git_root": str(projection_root),
        "server_image_digest": "sha256:" + "a" * 64,
    }
    spec = {
        "corpus": {
            "release_path": str(release),
            "release_digest": document["digest"],
            "repository": "fixture",
            "view": "code_only",
        },
        "sourcegraph": config,
    }
    snapshot = {"runtime": {}, "files": [], "tree_sha256": "b" * 64}
    projection = {
        "source_revision": manifest["repository_commit"],
        "projection_revision": manifest["repository_commit"],
    }
    monkeypatch.setattr(scope, "_capture_spec", lambda _path, **_kwargs: spec)
    monkeypatch.setattr(live, "_projection_binding", lambda *_args: projection)
    monkeypatch.setattr(live, "_backend_snapshot", lambda _config: snapshot)
    monkeypatch.setattr(live, "_validate_backend_snapshot", lambda *_args: None)
    monkeypatch.setattr(
        scope, "_bounded_path_request", lambda *_args: (200, "text/event-stream", b"fixture")
    )
    monkeypatch.setattr(
        scope, "_path_stream_inventory", lambda _stream, **_kwargs: len(manifest["files"])
    )

    def native(native_root, **_kwargs):
        scope._write_json(native_root / "native-index-before.json", snapshot)
        return "c" * 64, "d" * 64, {}

    monkeypatch.setattr(scope, "_native_stored_content", native)
    return scope, spec_path, tmp_path / "scope-out", release, manifest_path, token


@pytest.mark.parametrize(
    ("stage", "target"),
    [
        ("verify", "selected"),
        ("verify", "unselected"),
        ("native", "selected"),
        ("none", "none"),
    ],
)
def test_index_scope_real_capture_release_guards(
    tmp_path, lexical_release_seed, monkeypatch, stage, target
):
    scope, spec_path, output, release, manifest_path, _ = _actual_index_scope_capture_fixture(
        tmp_path, lexical_release_seed, monkeypatch
    )
    # recipe.json belongs to the release tree but is not the selected view manifest.
    mutation_path = manifest_path if target == "selected" else release / "recipe.json"
    verified = []

    def mutate():
        mutation_path.write_bytes(mutation_path.read_bytes() + b" ")

    def native(native_root, **_kwargs):
        scope._write_json(
            native_root / "native-index-before.json",
            {"runtime": {}, "files": [], "tree_sha256": "b" * 64},
        )
        if stage == "native":
            mutate()
        return "c" * 64, "d" * 64, {}

    def verify(*_args, **_kwargs):
        verified.append(True)
        if stage == "verify":
            mutate()

    monkeypatch.setattr(scope, "_native_stored_content", native)
    monkeypatch.setattr(scope, "verify", verify)

    def capture():
        return scope.capture_from_live_spec(
            spec_path,
            output,
            native_port=6071,
            native_binary_path="/usr/local/bin/zoekt-webserver",
            scope_spec=True,
        )

    if stage == "none":
        assert capture() == output / "native-audit/receipt.json"
        assert verified == [True]
    else:
        with pytest.raises(ValueError, match="changed"):
            capture()
        assert verified == ([True] if stage == "verify" else [])


@pytest.mark.parametrize("control", ["none", "batch_spec", "token"])
def test_index_scope_real_batch_keeps_controls_and_three_release_checks(
    tmp_path, lexical_release_seed, monkeypatch, control
):
    scope, spec_path, output, release, _, token = _actual_index_scope_capture_fixture(
        tmp_path, lexical_release_seed, monkeypatch
    )
    batch_spec = tmp_path / "batch.json"
    batch_spec.write_text(
        json.dumps(
            {
                "schema_version": 1,
                "cells": [{"scope_spec": str(spec_path), "output_root": str(output)}],
            }
        )
    )
    scans = []
    original_recheck = live.BoundRelease.recheck

    def counted(bound, root):
        scans.append(root)
        return original_recheck(bound, root)

    def verify(*_args, **_kwargs):
        if control == "batch_spec":
            batch_spec.write_bytes(batch_spec.read_bytes() + b" ")
        elif control == "token":
            token.write_bytes(token.read_bytes() + b" ")

    monkeypatch.setattr(live.BoundRelease, "recheck", counted)
    monkeypatch.setattr(scope, "verify", verify)

    def capture():
        return scope.capture_scope_batch(
            batch_spec, native_port=6071, native_binary_path="/usr/local/bin/zoekt-webserver"
        )

    if control == "none":
        assert capture() == [output / "native-audit/receipt.json"]
    else:
        with pytest.raises(ValueError, match="changed"):
            capture()
    assert scans == [release] * 3


def test_index_scope_batch_refuses_different_release_root_and_preflight_drift(
    tmp_path, lexical_release_seed, monkeypatch
):
    scope, batch_path, cells, selected, release, token = _index_scope_batch_fixture(
        tmp_path, lexical_release_seed, monkeypatch
    )
    second = Path(cells[1]["scope_spec"])
    other = tmp_path / "other-release"
    shutil.copytree(release, other)
    selected[second]["corpus"]["release_path"] = str(other)
    with pytest.raises(ValueError, match="different release root"):
        scope.capture_scope_batch(
            batch_path, native_port=6071, native_binary_path="/usr/local/bin/zoekt-webserver"
        )
    selected[second]["corpus"]["release_path"] = str(release)
    original_begin = live.BoundRelease.begin

    def changed_during_begin(root):
        token.write_text("changed-token")
        return original_begin(root)

    monkeypatch.setattr(live.BoundRelease, "begin", changed_during_begin)
    with pytest.raises(ValueError, match="control files changed"):
        scope.capture_scope_batch(
            batch_path, native_port=6071, native_binary_path="/usr/local/bin/zoekt-webserver"
        )


def test_index_scope_single_freezes_controls_before_full_release_replay(
    tmp_path, lexical_release_seed, monkeypatch
):
    scope, _, cells, _, _, token = _index_scope_batch_fixture(
        tmp_path, lexical_release_seed, monkeypatch
    )
    original_begin = live.BoundRelease.begin

    def changed_during_begin(root):
        token.write_text("changed-token")
        return original_begin(root)

    monkeypatch.setattr(live.BoundRelease, "begin", changed_during_begin)
    with pytest.raises(ValueError, match="preflight control files changed"):
        scope.capture_from_live_spec(
            Path(cells[0]["scope_spec"]),
            Path(cells[0]["output_root"]),
            native_port=6071,
            native_binary_path="/usr/local/bin/zoekt-webserver",
            scope_spec=True,
        )


def test_index_scope_batch_refuses_output_overlapping_another_cell_input(
    tmp_path, lexical_release_seed, monkeypatch
):
    scope, batch_path, cells, _, _, _ = _index_scope_batch_fixture(
        tmp_path, lexical_release_seed, monkeypatch
    )
    cells[0]["output_root"] = str(Path(cells[1]["scope_spec"]).parent)
    batch_path.write_text(json.dumps({"schema_version": 1, "cells": cells}))
    with pytest.raises(ValueError, match="outputs must be fresh and disjoint"):
        scope.capture_scope_batch(
            batch_path, native_port=6071, native_binary_path="/usr/local/bin/zoekt-webserver"
        )


def test_external_row_replay_streams_large_jsonl_and_refuses_invalid_order(tmp_path):
    path = tmp_path / "sourcegraph_rows.jsonl"
    tasks = [{"task_id": f"S{index:02d}"} for index in range(20)]
    padding = "x" * 900_000
    with path.open("wb") as stream:
        for task in tasks:
            stream.write(json.dumps({**task, "padding": padding}).encode() + b"\n")
    assert path.stat().st_size > CONTROL_DOCUMENT_BYTES
    seen = []
    live._replay_rows(path, tasks, lambda task, row: seen.append(row["task_id"]))
    assert seen == [task["task_id"] for task in tasks]

    path.write_bytes(b'{"task_id":"S00"}\n{"task_id":"S00"}\n')
    with pytest.raises(ValueError, match="row order differs"):
        live._replay_rows(path, tasks[:2], lambda *_: None)
    path.write_bytes(b'{"task_id":"S00"}\n')
    with pytest.raises(ValueError, match=r"zip\(\) argument 2 is shorter"):
        live._replay_rows(path, tasks[:2], lambda *_: None)
    path.write_bytes(b'{"task_id":"S00"}\n{"task_id":"S01"}\n')
    with pytest.raises(ValueError, match=r"zip\(\) argument 2 is longer"):
        live._replay_rows(path, tasks[:1], lambda *_: None)
    path.write_bytes(b'{"task_id":"S00"}\n{"task_id":')
    with pytest.raises(ValueError, match="unsafe benchmark evidence"):
        live._replay_rows(path, tasks[:2], lambda *_: None)


def test_result_file_larger_than_control_document_is_hashed_as_payload(tmp_path):
    view = tmp_path / "view"
    (view / "src").mkdir(parents=True)
    payload = view / "src" / "large.go"
    digest = hashlib.sha256()
    with payload.open("wb") as stream:
        for _ in range(17):
            chunk = b"x" * (1024 * 1024)
            stream.write(chunk)
            digest.update(chunk)
    admitted = {"src/large.go": digest.hexdigest()}
    assert live._paths(["src/large.go"], admitted, view) == ["src/large.go"]


def test_cs_process_refuses_excessive_output_and_timeout():
    with pytest.raises(ValueError, match="output exceeds"):
        live._process([sys.executable, "-c", "import sys; sys.stdout.write('x' * 17000000)"], 10)
    with pytest.raises(ValueError, match="output exceeds"):
        live._process(
            [
                sys.executable,
                "-c",
                "import sys; sys.stdout.write('x' * 9000000); sys.stdout.flush(); "
                "sys.stderr.write('y' * 9000000)",
            ],
            10,
        )
    with pytest.raises(ValueError, match="timed out"):
        live._process([sys.executable, "-c", "import time; time.sleep(5)"], 1)


@pytest.mark.parametrize("query", ["ab", "two words", "word!", "A" * 65, "éclair"])
def test_cs_fuzzy_query_refuses_unsupported_shapes(query):
    with pytest.raises(ValueError, match="bare ASCII identifier"):
        live._cs_fuzzy_query(query)


@pytest.mark.parametrize("use_bound_release", [False, True])
def test_cs_fuzzy_native_request_and_separate_replay(
    tmp_path, lexical_release_seed, monkeypatch, use_bound_release
):
    lexical_spec, paths = inputs(tmp_path, lexical_release_seed)
    suite = json.loads(paths["suite"].read_bytes())
    pack = json.loads(paths["query_pack"].read_bytes())
    suite["routes"] = ["lexical"]
    pack["routes"] = ["lexical"]
    for task in suite["tasks"]:
        task["evaluation_contract"] = {
            "request_mode": "explicit_osa1_typo",
            "gold_unit": "distinct_file",
            "result_unit": "distinct_file",
        }
    pack["suite_commitment_sha256"] = live._sha(live.lexical.canonical(suite))
    paths["suite"].write_bytes(live.lexical.canonical(suite))
    paths["query_pack"].write_bytes(live.lexical.canonical(pack))
    binary = tmp_path / "cs-fuzzy"
    binary.write_text(
        f"#!{sys.executable}\nimport json, sys\nfrom pathlib import Path\n"
        "if '--version' in sys.argv:\n"
        "    print('cs version 3.2.0')\n"
        "else:\n"
        "    assert sys.argv[-1].endswith('~1')\n"
        "    root = Path(sys.argv[sys.argv.index('--dir') + 1])\n"
        "    hits = [{'location': str(root / 'src/0.go')}] if sys.argv[-1] == 'symbol_0~1' else []\n"
        "    print(json.dumps(hits) if hits else 'null')\n"
    )
    binary.chmod(0o755)
    original = json.loads(lexical_spec.read_text())
    root = tmp_path / "cs-fuzzy-capture"
    spec = {
        "schema_version": 1,
        "capability": live.CS_FUZZY_CAPABILITY,
        "corpus": original["corpus"],
        "suite": str(paths["suite"]),
        "query_pack": str(paths["query_pack"]),
        "cs": {"binary": str(binary)},
        "output_root": str(root),
    }
    spec_path = tmp_path / "cs-fuzzy-spec.json"
    spec_path.write_text(json.dumps(spec))
    bound_release = (
        live.BoundRelease.begin(Path(spec["corpus"]["release_path"])) if use_bound_release else None
    )
    if use_bound_release:
        monkeypatch.setattr(
            live.corpus_release,
            "validate",
            lambda _root: pytest.fail("bound cs fuzzy capture must reuse full validation"),
        )
    summary = live.capture_cs_fuzzy(spec_path, bound_release=bound_release)
    assert summary["tasks"] == 20
    assert summary["scoring_status"] == "not_scored"
    assert "completed_response_boundary" not in summary
    assert live.verify_cs_fuzzy(root, bound_release=bound_release) == summary
    capture_path = root / "capture.json"
    capture_path.write_text(json.dumps({**summary, "completed_response_boundary": "wrong"}))
    with pytest.raises(ValueError, match="cs fuzzy capture binding"):
        live.verify_cs_fuzzy(root, bound_release=bound_release)
    capture_path.write_text(json.dumps(summary))
    rows = [json.loads(line) for line in (root / "cs_fuzzy_rows.jsonl").read_bytes().splitlines()]
    assert rows[0]["native_query"] == "symbol_0~1"
    assert rows[0]["paths"] == ["src/0.go"]
    assert "file_hit_at_10" not in rows[0]
    process = root / "cs/S00.process.json"
    terminal = json.loads(process.read_text())
    terminal["argv"][-1] = "symbol_0"
    process.write_text(json.dumps(terminal))
    summary["raw_capture_sha256"]["cs/S00.process.json"] = live._sha_file(process)
    (root / "capture.json").write_text(json.dumps(summary))
    with pytest.raises(ValueError, match="native argv"):
        live.verify_cs_fuzzy(root, bound_release=bound_release)


@pytest.mark.parametrize("failure", [KeyboardInterrupt, OSError])
def test_cs_process_interrupt_reaps_child(monkeypatch, failure):
    original_selector = selectors.DefaultSelector
    original_popen = live.subprocess.Popen
    children = []

    class InterruptedSelector:
        def __enter__(self):
            self.inner = original_selector()
            return self

        def __exit__(self, *args):
            self.inner.close()

        def register(self, *args):
            return self.inner.register(*args)

        def get_map(self):
            return self.inner.get_map()

        def select(self, _timeout):
            raise failure("interrupted")

    def record_child(*args, **kwargs):
        child = original_popen(*args, **kwargs)
        children.append(child)
        return child

    monkeypatch.setattr(live.selectors, "DefaultSelector", InterruptedSelector)
    monkeypatch.setattr(live.subprocess, "Popen", record_child)
    with pytest.raises(failure, match="interrupted"):
        live._process([sys.executable, "-c", "import time; time.sleep(30)"], 10)
    assert len(children) == 1
    assert children[0].poll() == -live.signal.SIGKILL


def test_live_native_decoders_refuse_failure_and_partial_results(tmp_path):
    view = tmp_path / "view"
    (view / "src").mkdir(parents=True)
    source = view / "src" / "file.go"
    source.write_bytes(b"func symbol() {}\n")
    admitted = {"src/file.go": live._sha(source.read_bytes())}
    task = {"task_id": "S00", "query": "symbol"}
    gold = ["src/file.go"]
    valid_opengrok = {
        "time": 1,
        "resultCount": 1,
        "results": {
            "/fixture/src/file.go": [
                {"line": "func symbol() {}", "lineNumber": "1", "tag": "function"}
            ]
        },
        "startDocument": 0,
        "endDocument": 0,
    }
    config = {"project": "fixture", "server_image_digest": "a" * 64}
    assert live._opengrok_response(
        config,
        task,
        gold,
        view,
        admitted,
        200,
        "application/json",
        json.dumps(valid_opengrok).encode(),
        1.0,
    )["file_paths_top_10"] == ["src/file.go"]
    for hit in (
        {"line": "func symbol() {}", "lineNumber": "1", "tag": None},
        {"line": "func symbol() {}", "lineNumber": "1"},
    ):
        body = {**valid_opengrok, "results": {"/fixture/src/file.go": [hit]}}
        assert (
            live._opengrok_response(
                config,
                task,
                gold,
                view,
                admitted,
                200,
                "application/json",
                json.dumps(body).encode(),
                1.0,
            )["file_hit_at_10"]
            is True
        )
    assert (
        live._opengrok_response(
            config,
            task,
            gold,
            view,
            admitted,
            200,
            "application/json",
            b'{"time":1,"resultCount":0,"results":{},"startDocument":0,"endDocument":0}',
            1.0,
        )["file_paths_top_10"]
        == []
    )
    for status, body in (
        (500, valid_opengrok),
        (200, {**valid_opengrok, "endDocument": 1}),
        (
            200,
            {
                **valid_opengrok,
                "results": {
                    "/other/src/file.go": valid_opengrok["results"]["/fixture/src/file.go"]
                },
            },
        ),
        (200, {"error": "backend failed"}),
    ):
        with pytest.raises(ValueError):
            live._opengrok_response(
                config,
                task,
                gold,
                view,
                admitted,
                status,
                "application/json",
                json.dumps(body).encode(),
                1.0,
            )

    assert live._cs_response(task, gold, view, admitted, 0, b"null", b"", 1.0)["paths"] == []
    valid_cs = json.dumps([{"location": str(source)}]).encode()
    assert live._cs_response(task, gold, view, admitted, 0, valid_cs, b"", 1.0)["paths"] == [
        "src/file.go"
    ]
    outside = tmp_path / "outside"
    outside.write_bytes(source.read_bytes())
    for code, stdout, stderr in (
        (1, valid_cs, b""),
        (0, valid_cs, b"failed"),
        (0, json.dumps([{"location": str(outside)}]).encode(), b""),
        (0, json.dumps([{"location": str(source)}] * 2).encode(), b""),
    ):
        with pytest.raises(ValueError):
            live._cs_response(task, gold, view, admitted, code, stdout, stderr, 1.0)


@pytest.mark.parametrize(
    "hits",
    [
        [None],
        [1],
        [{}],
        [{"line": "func symbol() {}"}],
        [{"line": "func symbol() {}", "lineNumber": 1}],
        [{"line": "func symbol() {}", "lineNumber": "0"}],
        [{"line": "func symbol() {}", "lineNumber": "1", "tag": 1}],
    ],
)
def test_opengrok_response_refuses_malformed_search_hits(tmp_path, hits):
    view = tmp_path / "view"
    (view / "src").mkdir(parents=True)
    source = view / "src/file.go"
    source.write_bytes(b"func symbol() {}\n")
    body = {
        "time": 1,
        "resultCount": 1,
        "results": {"/fixture/src/file.go": hits},
        "startDocument": 0,
        "endDocument": 0,
    }
    with pytest.raises(ValueError, match="malformed SearchHit"):
        live._opengrok_response(
            {"project": "fixture", "server_image_digest": "a" * 64},
            {"task_id": "S00", "query": "symbol"},
            ["src/file.go"],
            view,
            {"src/file.go": live._sha(source.read_bytes())},
            200,
            "application/json",
            json.dumps(body).encode(),
            1.0,
        )


@pytest.mark.parametrize("status,body", [(404, b"missing"), (200, b"stale source")])
def test_opengrok_full_view_probe_refuses_missing_or_stale_indexed_source(
    tmp_path, monkeypatch, status, body
):
    view = tmp_path / "view"
    view.mkdir()
    (view / "file.go").write_bytes(b"current source")
    manifest = {"files": [{"path": "file.go", "file_sha256": live._sha(b"current source")}]}
    target = tmp_path / "probe"

    def fake_http(_config, endpoint, _params, _accept):
        if endpoint.endswith("/files"):
            return 200, "application/json", b'["/fixture/file.go"]', 1.0
        return status, "application/octet-stream", body, 1.0

    monkeypatch.setattr(live, "_http", fake_http)
    with pytest.raises(ValueError, match="indexed source"):
        live._opengrok_indexed_view({"project": "fixture"}, manifest, view, target)
    assert (target / "000000.content").read_bytes() == body
    assert json.loads((target / "000000.transport.json").read_bytes())["path"] == "/fixture/file.go"


def test_opengrok_full_view_probe_binds_index_uid_and_octet_source(tmp_path, monkeypatch):
    view = tmp_path / "view"
    view.mkdir()
    (view / "file.go").write_bytes(b"current source")
    manifest = {"files": [{"path": "file.go", "file_sha256": live._sha(b"current source")}]}
    calls = []

    def fake_http(_config, endpoint, _params, accept):
        calls.append((endpoint, accept))
        if endpoint.endswith("/files"):
            return 200, "application/json", b'["/fixture/file.go"]', 1.0
        assert accept == "application/octet-stream"
        return 200, "application/octet-stream", b"current source", 1.0

    monkeypatch.setattr(live, "_http", fake_http)
    target = tmp_path / "probe"
    live._opengrok_indexed_view({"project": "fixture"}, manifest, view, target)
    assert calls == [
        ("/api/v1/projects/fixture/files", "application/json"),
        ("/api/v1/file/content", "application/octet-stream"),
        ("/api/v1/projects/fixture/files", "application/json"),
    ]


@pytest.mark.parametrize(
    "native,error",
    [
        (["/fixture/a.go"], "differs from release"),
        (["/fixture/a.go", "/fixture/b.go", "/fixture/extra.go"], "differs from release"),
        (["/fixture/a.go", "/fixture/a.go", "/fixture/b.go"], "duplicate paths"),
        (["/fixture/a.go", "/fixture/../b.go"], "noncanonical path"),
        (["/other/a.go", "/fixture/b.go"], "invalid project path"),
        (["/fixture/a.go", 3], "invalid project path"),
    ],
)
def test_opengrok_indexed_inventory_rejects_nonmatching_native_paths(native, error):
    manifest = {"files": [{"path": "a.go"}, {"path": "b.go"}]}
    with pytest.raises(ValueError, match=error):
        live._opengrok_indexed_inventory_response(
            {"project": "fixture"}, manifest, 200, "application/json", json.dumps(native).encode()
        )


def test_opengrok_indexed_inventory_accepts_exact_unsorted_native_paths():
    manifest = {"files": [{"path": "a.go"}, {"path": "b.go"}]}
    live._opengrok_indexed_inventory_response(
        {"project": "fixture"},
        manifest,
        200,
        "application/json",
        b'["/fixture/b.go","/fixture/a.go"]',
    )


def test_opengrok_native_inventory_uses_manifest_cardinality_not_backend_file_cap():
    paths = [f"src/file-{index:05d}.go" for index in range(4097)]
    manifest = {"files": [{"path": path} for path in paths]}
    native = json.dumps(["/fixture/" + path for path in reversed(paths)]).encode()
    live._opengrok_indexed_inventory_response(
        {"project": "fixture"}, manifest, 200, "application/json", native
    )


def test_opengrok_native_inventory_refuses_over_byte_response(monkeypatch):
    monkeypatch.setattr(live, "MAX_HTTP_BYTES", 20)
    with pytest.raises(ValueError, match="response byte limit"):
        live._opengrok_indexed_inventory_response(
            {"project": "fixture"},
            {"files": [{"path": "file.go"}]},
            200,
            "application/json",
            b'["/fixture/file.go", "extra"]',
        )


def test_opengrok_indexed_inventory_requires_successful_json_response():
    manifest = {"files": [{"path": "a.go"}]}
    for status, content_type in ((401, "application/json"), (200, "text/plain")):
        with pytest.raises(ValueError, match="indexed file inventory is unavailable"):
            live._opengrok_indexed_inventory_response(
                {"project": "fixture"},
                manifest,
                status,
                content_type,
                b'["/fixture/a.go"]',
            )


def test_local_backend_snapshot_binds_container_image_mount_port_and_index(tmp_path, monkeypatch):
    root = tmp_path / "index"
    root.mkdir()
    (root / "shard.zoekt").write_bytes(b"original index")
    backend = {
        "root": str(root),
        "container_id": "a" * 64,
        "mount_destination": "/index",
        "container_port": "7080/tcp",
    }
    config = {
        "base_url": "http://127.0.0.1:8765",
        "server_image_digest": "b" * 64,
        "backend_snapshot": backend,
    }
    inspect = {
        "Id": backend["container_id"],
        "Image": "sha256:" + config["server_image_digest"],
        "State": {"Running": True, "Pid": 123, "StartedAt": "2026-10-02T00:00:00Z"},
        "RestartCount": 0,
        "Mounts": [{"Type": "bind", "Source": str(root), "Destination": "/index", "RW": False}],
        "NetworkSettings": {"Ports": {"7080/tcp": [{"HostIp": "127.0.0.1", "HostPort": "8765"}]}},
    }

    def fake_process(argv, timeout):
        assert argv[-1] == backend["container_id"] and timeout == 10
        return 0, json.dumps(inspect).encode(), b"", 1.0

    monkeypatch.setattr(live, "_process", fake_process)
    original = live._backend_snapshot(config)
    live._validate_backend_snapshot(config, original)
    assert original["files"] == [
        {"path": "shard.zoekt", "sha256": live._sha(b"original index"), "bytes": 14}
    ]
    baseline = json.loads(json.dumps(inspect))
    for mutate in (
        lambda value: value.update(Image="sha256:" + "c" * 64),
        lambda value: value["State"].update(Pid=0),
        lambda value: value["Mounts"][0].update(Source=str(tmp_path / "other")),
        lambda value: value["Mounts"][0].update(RW=True),
        lambda value: value["NetworkSettings"]["Ports"]["7080/tcp"][0].update(HostPort="8766"),
    ):
        changed = json.loads(json.dumps(baseline))
        mutate(changed)
        inspect.clear()
        inspect.update(changed)
        with pytest.raises(ValueError, match="backend container|backend index mount"):
            live._backend_snapshot(config)
        inspect.clear()
        inspect.update(json.loads(json.dumps(baseline)))
    (root / "shard.zoekt").write_bytes(b"changed index")
    assert live._backend_snapshot(config)["tree_sha256"] != original["tree_sha256"]
    (root / "linked").symlink_to(root / "shard.zoekt")
    with pytest.raises(ValueError, match="link or special file"):
        live._backend_snapshot(config)
    (root / "linked").unlink()
    (root / "shard.zoekt").unlink()
    root.rmdir()
    with pytest.raises(ValueError, match="existing canonical directory"):
        live._backend_snapshot(config)


def test_backend_tree_accepts_only_idle_zoekt_runtime_entries():
    temp_root = Path(tempfile.gettempdir()).resolve()
    with tempfile.TemporaryDirectory(prefix="qi-zoekt-", dir=temp_root) as directory:
        root = Path(directory)
        (root / "shard.zoekt").write_bytes(b"index")
        (root / ".indexserver.tmp").mkdir()
        (root / ".trash").mkdir()
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as server:
            server.bind(str(root / "indexserver.sock"))
            rows, _ = live._backend_tree(root)
            assert [row["path"] for row in rows] == ["shard.zoekt"]

            (root / ".indexserver.tmp" / "active.zoekt").write_bytes(b"partial")
            with pytest.raises(ValueError, match="transient index directory is nonempty"):
                live._backend_tree(root)
            (root / ".indexserver.tmp" / "active.zoekt").unlink()

            (root / "other.sock").symlink_to(root / "shard.zoekt")
            with pytest.raises(ValueError, match="link or special file"):
                live._backend_tree(root)


def test_backend_snapshot_refuses_process_restart_and_unbounded_index(tmp_path, monkeypatch):
    root = tmp_path / "index"
    root.mkdir()
    (root / "segment-a").write_bytes(b"abc")
    (root / "segment-b").write_bytes(b"def")
    backend = {"root": str(root)}
    config = {"backend_snapshot": backend}
    calls = 0

    def runtime(_config):
        nonlocal calls
        calls += 1
        return {"pid": calls}

    monkeypatch.setattr(live, "_backend_runtime", runtime)
    with pytest.raises(ValueError, match="changed during index hashing"):
        live._backend_snapshot(config)
    monkeypatch.setattr(live, "MAX_BACKEND_INDEX_FILES", 1)
    with pytest.raises(ValueError, match="exceeds 4096 files"):
        live._backend_tree(root)
    monkeypatch.setattr(live, "MAX_BACKEND_INDEX_FILES", 4096)
    monkeypatch.setattr(live, "MAX_INDEX_BYTES", 5)
    with pytest.raises(ValueError, match="exceeds 512 MiB"):
        live._backend_tree(root)


def test_backend_snapshot_spec_refuses_nonlocal_or_malformed_binding(tmp_path):
    valid = {
        "base_url": "http://127.0.0.1:8765",
        "repository": "benchmark/fixture",
        "server_image_digest": "a" * 64,
        "backend_snapshot": {
            "root": str(tmp_path),
            "container_id": "b" * 64,
            "mount_destination": "/index",
            "container_port": "7080/tcp",
        },
    }
    keys = {"base_url", "repository", "server_image_digest"}
    assert live._service(valid, keys, {"backend_snapshot"}) == valid
    for mutation in (
        {"base_url": "https://example.com"},
        {"backend_snapshot": {**valid["backend_snapshot"], "root": "relative"}},
        {"backend_snapshot": {**valid["backend_snapshot"], "container_id": "short"}},
        {"backend_snapshot": {**valid["backend_snapshot"], "container_port": "99999/tcp"}},
    ):
        with pytest.raises(ValueError, match="backend snapshot"):
            live._service({**valid, **mutation}, keys, {"backend_snapshot"})


def test_opengrok_full_view_probe_rejects_inventory_change_during_capture(tmp_path, monkeypatch):
    view = tmp_path / "view"
    view.mkdir()
    (view / "file.go").write_bytes(b"current source")
    manifest = {"files": [{"path": "file.go", "file_sha256": live._sha(b"current source")}]}
    inventory_calls = 0

    def fake_http(_config, endpoint, _params, _accept):
        nonlocal inventory_calls
        if endpoint.endswith("/files"):
            inventory_calls += 1
            paths = ["/fixture/file.go"]
            if inventory_calls == 2:
                paths.append("/fixture/extra.go")
            return 200, "application/json", json.dumps(paths).encode(), 1.0
        return 200, "application/octet-stream", b"current source", 1.0

    monkeypatch.setattr(live, "_http", fake_http)
    target = tmp_path / "probe"
    with pytest.raises(ValueError, match="indexed file inventory differs from release manifest"):
        live._opengrok_indexed_view({"project": "fixture"}, manifest, view, target)
    assert inventory_calls == 2
    assert (target / "000000.content").read_bytes() == b"current source"
    assert json.loads((target / "indexed-files-after-b0000.json").read_bytes()) == [
        "/fixture/file.go",
        "/fixture/extra.go",
    ]


def test_opengrok_full_view_batches_each_have_closed_native_inventory(tmp_path, monkeypatch):
    view = tmp_path / "view"
    view.mkdir()
    files = []
    for index in range(3):
        path = f"{index}.go"
        body = f"source {index}".encode()
        (view / path).write_bytes(body)
        files.append({"path": path, "file_sha256": live._sha(body)})
    manifest = {"files": files}
    monkeypatch.setattr(live, "MAX_INDEXED_VIEW_BATCH_FILES", 2)
    inventory = json.dumps([f"/fixture/{row['path']}" for row in files]).encode()
    calls = []

    def fake_http(_config, endpoint, params, _accept):
        calls.append(endpoint)
        if endpoint.endswith("/files"):
            return 200, "application/json", inventory, 1.0
        path = params["path"].removeprefix("/fixture/")
        return 200, "application/octet-stream", (view / path).read_bytes(), 1.0

    monkeypatch.setattr(live, "_http", fake_http)
    target = tmp_path / "probe"
    assert live._opengrok_index_batches(manifest, view) == [(0, 2), (2, 3)]
    live._opengrok_indexed_view({"project": "fixture"}, manifest, view, target)
    assert calls == [
        "/api/v1/projects/fixture/files",
        "/api/v1/file/content",
        "/api/v1/file/content",
        "/api/v1/projects/fixture/files",
        "/api/v1/projects/fixture/files",
        "/api/v1/file/content",
        "/api/v1/projects/fixture/files",
    ]
    assert (target / "indexed-files-before-b0001.json").read_bytes() == inventory
    assert (target / "indexed-files-after-b0001.json").read_bytes() == inventory
    assert (target / "000002.content").read_bytes() == b"source 2"

    inventory_calls = 0

    def mutated_http(_config, endpoint, params, accept):
        nonlocal inventory_calls
        if endpoint.endswith("/files"):
            inventory_calls += 1
            if inventory_calls == 4:
                changed = json.dumps(["/fixture/0.go", "/fixture/1.go", "/fixture/extra.go"])
                return 200, "application/json", changed.encode(), 1.0
        return fake_http(_config, endpoint, params, accept)

    monkeypatch.setattr(live, "_http", mutated_http)
    with pytest.raises(ValueError, match="indexed file inventory differs from release manifest"):
        live._opengrok_indexed_view({"project": "fixture"}, manifest, view, tmp_path / "mutated")
    assert inventory_calls == 4


def test_opengrok_full_view_refuses_single_source_above_http_byte_bound(tmp_path, monkeypatch):
    view = tmp_path / "view"
    view.mkdir()
    (view / "file.go").write_bytes(b"oversized")
    monkeypatch.setattr(live, "MAX_HTTP_BYTES", 8)
    with pytest.raises(ValueError, match="source exceeds HTTP response byte limit"):
        live._opengrok_index_batches({"files": [{"path": "file.go"}]}, view)


def test_sourcegraph_request_target_preflight_is_independent_of_corpus_size():
    manifest = {
        "repository_commit": "a" * 40,
        "files": [{"path": f"src/file-{index:05}.rs"} for index in range(10_000)],
    }
    config = {"repository": "benchmark/fixture"}
    tasks = [{"query": "symbolName"}]

    extensions, max_target_bytes = live._preflight_sourcegraph_request_targets(
        config, tasks, manifest
    )

    assert extensions == [".rs"]
    assert max_target_bytes < live.MAX_SOURCEGRAPH_REQUEST_TARGET_BYTES
    with pytest.raises(ValueError, match="8 KiB preflight limit"):
        live._preflight_sourcegraph_request_targets(
            config, [{"query": "x" * live.MAX_SOURCEGRAPH_REQUEST_TARGET_BYTES}], manifest
        )


@pytest.mark.parametrize(
    "query", ["", " ", "foo\nbar", "foo\tbar", "foo\x00bar", "foo\x7fbar", "foo\ud800"]
)
def test_sourcegraph_invalid_keyword_data_refuses_before_http(tmp_path, monkeypatch, query):
    def unexpected_http(*args, **kwargs):
        raise AssertionError("invalid keyword data reached HTTP submission")

    monkeypatch.setattr(live, "_http", unexpected_http)
    target = tmp_path / "invalid.stream"
    row = live._sourcegraph(
        {}, {"task_id": "invalid", "query": query}, [], {}, tmp_path, {}, target
    )
    assert row["status"] == "unsupported"
    assert row["capability_reason"] == "sourcegraph_invalid_keyword_data"
    assert row["submitted_query"] == query
    assert not target.exists()
    assert "elapsed_ms" not in row
    assert "http_status" not in row
    assert json.loads(target.with_suffix(".capability.json").read_bytes()) == row


class SearchHandler(BaseHTTPRequestHandler):
    calls = []
    commit = ""
    view = None
    query_seen = False
    inventory_extra_after_query = False
    backend_mutation_path = None
    reader_commit = None

    def do_GET(self):
        parsed = urlsplit(self.path)
        self.calls.append(parsed.path)
        query = parse_qs(parsed.query)
        hit = "symbol_0" in str(query)
        if parsed.path == "/.api/search/stream":
            match = {
                "type": "content",
                "path": "src/0.go",
                "repository": "benchmark/fixture",
                "commit": self.commit,
                "lineMatches": [
                    {"line": "func symbol_0() {}", "lineNumber": 0, "offsetAndLengths": [[5, 8]]}
                ],
            }
            body = (
                (b"event: matches\ndata: " + json.dumps([match]).encode() + b"\n\n") if hit else b""
            )
            body += (
                b"event: progress\ndata: "
                + json.dumps(
                    {
                        "done": True,
                        "skipped": [],
                        "matchCount": int(hit),
                        "durationMs": 1,
                    }
                ).encode()
                + b"\n\nevent: done\ndata: {}\n\n"
            )
            content_type = "text/event-stream"
        elif parsed.path == "/api/v1/search":
            type(self).query_seen = True
            if self.backend_mutation_path is not None:
                self.backend_mutation_path.write_bytes(b"changed during search")
                type(self).backend_mutation_path = None
            body = json.dumps(
                {
                    "time": 1,
                    "resultCount": int(hit),
                    "results": {
                        "/fixture/src/0.go": [
                            {"line": "func symbol_0() {}", "lineNumber": "1", "tag": None}
                        ]
                    }
                    if hit
                    else {},
                    "startDocument": 0,
                    "endDocument": 0,
                }
            ).encode()
            content_type = "application/json"
        elif parsed.path == "/api/v1/file/content":
            requested = query["path"][0]
            assert requested.startswith("/fixture/")
            body = (self.view / requested.removeprefix("/fixture/")).read_bytes()
            content_type = "application/octet-stream"
        elif parsed.path == "/api/v1/projects/fixture/files":
            paths = [
                "/fixture/" + path.relative_to(self.view).as_posix()
                for path in self.view.rglob("*")
                if path.is_file()
            ]
            if self.inventory_extra_after_query and self.query_seen:
                paths.append("/fixture/extra.go")
            body = json.dumps(paths).encode()
            content_type = "application/json"
        elif parsed.path == "/api/v1/configuration/dataRoot":
            body = b"/opengrok/data"
            content_type = "application/json"
        elif parsed.path == "/api/v1/projects/indexed":
            body = b'["fixture"]'
            content_type = "application/json"
        else:
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", content_type)
        if parsed.path == "/api/v1/search" and self.reader_commit is not None:
            nonce = self.headers.get("X-QI-Request-Nonce")
            if nonce is not None:
                commit = self.reader_commit
                self.send_header(
                    "X-QI-Reader-Witness",
                    f"v1:{nonce}:fixture,{commit['segmentsFile']},{commit['generation']},"
                    f"{commit['readerVersion']},{commit['numDocs']},{commit['maxDoc']},"
                    f"{commit['fileNamesSha256']}",
                )
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_PUT(self):
        self.rfile.read(int(self.headers.get("Content-Length", "0")))
        self.send_error(403)

    def log_message(self, *args):
        pass


@pytest.mark.parametrize(
    (
        "index_changes_during_queries",
        "reserved_query",
        "backend_changes_during_queries",
        "use_bound_release",
        "use_index_scope",
        "scope_changes_during_queries",
        "nl_file_query",
        "scope_type_alias",
    ),
    [
        (False, False, False, False, False, False, False, None),
        (False, False, False, True, False, False, False, None),
        (True, False, False, False, False, False, False, None),
        (False, True, False, False, False, False, False, None),
        (False, False, True, False, False, False, False, None),
        (False, False, False, True, True, False, False, None),
        (False, False, False, False, True, True, False, None),
        pytest.param(False, False, False, True, False, False, True, None, id="nl-file-literal"),
        *[
            pytest.param(
                False, False, False, True, True, False, False, case, id=f"scope-type-alias-{case}"
            )
            for case in (
                "projection-count",
                "retained-scope-count",
                "summary-scope-count",
                "request-target-count",
            )
        ],
    ],
)
def test_live_capture_makes_three_product_requests_and_retains_raw(
    tmp_path,
    lexical_release_seed,
    index_changes_during_queries,
    reserved_query,
    backend_changes_during_queries,
    use_bound_release,
    use_index_scope,
    scope_changes_during_queries,
    nl_file_query,
    scope_type_alias,
    monkeypatch,
):
    lexical_spec, paths = inputs(tmp_path, lexical_release_seed)
    if reserved_query or nl_file_query:
        suite = json.loads(paths["suite"].read_bytes())
        pack = json.loads(paths["query_pack"].read_bytes())
        for value in (suite, pack):
            query = "How does math/rand/v2 work?" if nl_file_query else "not"
            value["tasks"][-1]["query"] = query
            value["tasks"][-1]["query_sha256"] = hashlib.sha256(query.encode()).hexdigest()
        if nl_file_query:
            suite["routes"] = pack["routes"] = ["lexical", "semble-lexical-file"]
            for task in suite["tasks"]:
                task["query_intent"] = "semantic_intent"
                task["evaluation_contract"] = {
                    "request_mode": "natural_language_file_search",
                    "gold_unit": "distinct_file",
                    "result_unit": "distinct_file",
                }
        pack["suite_commitment_sha256"] = live._sha(live.lexical.canonical(suite))
        paths["suite"].write_bytes(live.lexical.canonical(suite))
        paths["query_pack"].write_bytes(live.lexical.canonical(pack))
    corpus = json.loads(lexical_spec.read_text())["corpus"]
    SearchHandler.commit = json.loads(paths["suite"].read_text())["repository_commit"]
    SearchHandler.view = (
        Path(corpus["release_path"]) / "views" / corpus["repository"] / corpus["view"]
    )
    binary = tmp_path / "cs"
    cs_version = "cs version 3.2.0" if nl_file_query else "cs-test"
    binary.write_text(
        f"#!{sys.executable}\nimport json, sys\nfrom pathlib import Path\n"
        "if '--version' in sys.argv:\n"
        f"    print({cs_version!r})\n"
        "else:\n"
        "    root = Path(sys.argv[sys.argv.index('--dir') + 1])\n"
        "    hits = [{'location': str(root / 'src/0.go')}] if sys.argv[-1] in ['symbol_0', '\"symbol_0\"'] else []\n"
        "    print(json.dumps(hits) if hits else 'null')\n"
    )
    binary.chmod(0o755)
    SearchHandler.calls = []
    SearchHandler.query_seen = False
    SearchHandler.inventory_extra_after_query = index_changes_during_queries
    SearchHandler.backend_mutation_path = None
    server = ThreadingHTTPServer(("127.0.0.1", 0), SearchHandler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        base = f"http://127.0.0.1:{server.server_address[1]}"
        spec = {
            "schema_version": 1,
            "corpus": corpus,
            "suite": str(paths["suite"]),
            "query_pack": str(paths["query_pack"]),
            "sourcegraph": {
                "base_url": base,
                "repository": "benchmark/fixture",
                "server_image_digest": "a" * 64,
            },
            "opengrok": {
                "base_url": base,
                "project": "fixture",
                "server_image_digest": "b" * 64,
                "indexed_view_probe": "full",
            },
            "cs": {"binary": str(binary)},
            "output_root": str(tmp_path / "live"),
        }
        if not index_changes_during_queries and not reserved_query:
            for name, container_port in (("sourcegraph", "7080/tcp"), ("opengrok", "8080/tcp")):
                backend_root = tmp_path / f"{name}-index"
                backend_root.mkdir()
                (backend_root / "segment.bin").write_bytes(name.encode())
                spec[name]["backend_snapshot"] = {
                    "root": str(backend_root),
                    "container_id": ("c" if name == "sourcegraph" else "d") * 64,
                    "mount_destination": "/index",
                    "container_port": container_port,
                }
            if backend_changes_during_queries:
                SearchHandler.backend_mutation_path = tmp_path / "sourcegraph-index/segment.bin"
            original_process = live._process

            def local_backend_process(argv, timeout):
                if argv[0] != "docker":
                    return original_process(argv, timeout)
                config = next(
                    value
                    for name in ("sourcegraph", "opengrok")
                    if (value := spec[name])["backend_snapshot"]["container_id"] == argv[-1]
                )
                backend = config["backend_snapshot"]
                inspect = {
                    "Id": backend["container_id"],
                    "Image": "sha256:" + config["server_image_digest"],
                    "State": {"Running": True, "Pid": 123, "StartedAt": "2026-10-02T00:00:00Z"},
                    "RestartCount": 0,
                    "Mounts": [
                        {
                            "Type": "bind",
                            "Source": backend["root"],
                            "Destination": "/index",
                            "RW": False,
                        }
                    ],
                    "NetworkSettings": {
                        "Ports": {
                            backend["container_port"]: [
                                {"HostIp": "127.0.0.1", "HostPort": str(server.server_address[1])}
                            ]
                        }
                    },
                }
                return 0, json.dumps(inspect).encode(), b"", 1.0

            monkeypatch.setattr(live, "_process", local_backend_process)
        if use_index_scope:
            projection_root = tmp_path / "projection"
            shutil.copytree(SearchHandler.view, projection_root)
            for argv in (
                ["git", "init", "-q"],
                ["git", "add", "-A"],
                [
                    "git",
                    "-c",
                    "user.name=Scope Fixture",
                    "-c",
                    "user.email=fixture@example.invalid",
                    "commit",
                    "-qm",
                    "Fixed projection",
                ],
            ):
                subprocess.run(argv, cwd=projection_root, check=True, capture_output=True)
            spec["sourcegraph"]["projection_git_root"] = str(projection_root)
            release = Path(corpus["release_path"])
            manifest_raw = (
                release / "manifests" / corpus["repository"] / "code_only.json"
            ).read_bytes()
            projection = live._projection_binding(spec["sourcegraph"], json.loads(manifest_raw))
            SearchHandler.commit = projection["projection_revision"]
            receipt, _ = index_scope_fixture(
                tmp_path,
                manifest_raw=manifest_raw,
                config=spec["sourcegraph"],
                projection=projection,
                snapshot=live._backend_snapshot(spec["sourcegraph"]),
                view=SearchHandler.view,
                release_digest=json.loads((release / "release.json").read_bytes())["digest"],
            )
            _bind_owned_service_fixture(receipt)
            spec["sourcegraph"]["indexed_scope_receipt"] = str(receipt)
            if scope_changes_during_queries:
                SearchHandler.backend_mutation_path = (
                    tmp_path / "native-audit/native-file-bodies/fixture/src/0.go"
                )
        spec_path = tmp_path / "live-spec.json"
        spec_path.write_text(json.dumps(spec))
        if index_changes_during_queries:
            with pytest.raises(
                ValueError, match="indexed file inventory differs from release manifest"
            ):
                live.capture(spec_path)
        elif backend_changes_during_queries:
            with pytest.raises(ValueError, match="backend process, mount or index changed"):
                live.capture(spec_path)
        elif scope_changes_during_queries:
            with pytest.raises(ValueError, match="stored bytes differ"):
                live.capture(spec_path)
        else:
            if use_bound_release:
                full_validate = live.corpus_release.validate
                validations = []

                def counted_validate(root):
                    validations.append(root)
                    return full_validate(root)

                monkeypatch.setattr(live.corpus_release, "validate", counted_validate)
                bound = live.BoundRelease.begin(Path(corpus["release_path"]))
                result = live.capture(spec_path, bound_release=bound)
                assert live.verify(Path(spec["output_root"]), bound_release=bound) == result
                assert len(validations) == 1
            else:
                result = live.capture(spec_path)
    finally:
        server.shutdown()
        server.server_close()
        thread.join()
    if index_changes_during_queries:
        assert not Path(spec["output_root"]).exists()
        assert SearchHandler.calls.count("/api/v1/search") == 20
        stage = Path(spec["output_root"] + ".staging")
        assert (
            json.loads((stage / "opengrok-view-post/indexed-files-before-b0000.json").read_bytes())[
                -1
            ]
            == "/fixture/extra.go"
        )
        return
    if backend_changes_during_queries:
        assert not Path(spec["output_root"]).exists()
        stage = Path(spec["output_root"] + ".staging")
        before = json.loads((stage / "backend/sourcegraph-before.json").read_bytes())
        after = json.loads((stage / "backend/sourcegraph-after.json").read_bytes())
        assert before["tree_sha256"] != after["tree_sha256"]
        return
    if scope_changes_during_queries:
        assert not Path(spec["output_root"]).exists()
        assert Path(spec["output_root"] + ".staging/sourcegraph-index-scope.json").exists()
        return
    assert result["indexed_universe_attested"] is False
    assert result["completed_response_boundary"] == live.COMPLETED_BOUNDARY
    assert result["opengrok_indexed_universe_attested"] is False
    if not reserved_query:
        assert set(result["backend_snapshot_sha256"]) == {"sourcegraph", "opengrok"}
    else:
        assert result["backend_snapshot_sha256"] == {}
    file_count = len(json.loads(paths["suite"].read_text())["file_universe"])
    assert (
        result["sourcegraph_index_scope"] is not None
        if use_index_scope
        else result["sourcegraph_index_scope"] is None
    )
    if use_index_scope:
        assert result["sourcegraph_index_scope"]["files"] == file_count
        assert result["sourcegraph_index_scope"]["proof_level"] == "owned_guest_translator_v1"
    assert (
        result["opengrok_indexed_view_probe"]
        == "exact_indexed_inventory_and_served_bytes_bracketing_queries"
    )
    assert result["opengrok_indexed_view_files"] == file_count
    assert len(SearchHandler.calls) == 44 + 2 * file_count
    assert SearchHandler.calls.count("/.api/search/stream") == 20
    assert SearchHandler.calls.count("/api/v1/search") == 20
    assert SearchHandler.calls.count("/api/v1/file/content") == 2 * file_count
    assert SearchHandler.calls.count("/api/v1/projects/fixture/files") == 4
    root = Path(spec["output_root"])
    suite = json.loads(paths["suite"].read_bytes())
    pack = json.loads(paths["query_pack"].read_bytes())
    for name in ("sourcegraph", "opengrok", "cs"):
        rows = (root / f"{name}_rows.jsonl").read_text().splitlines()
        assert len(rows) == 20
        assert sum(json.loads(row).get("file_hit_at_10", False) for row in rows) == 1
        compared = live.lexical.product_result(
            name,
            root / f"{name}_rows.jsonl",
            live.lexical._tasks(suite, pack),
            {entry["path"] for entry in suite["file_universe"]},
        )
        assert compared["completed_response_latency_ms"]["count"] == 20
        assert all(
            row["completed_response_boundary"] == "request_construction_to_normalized_response"
            and row["completed_query_latency_ms"] >= 0
            for row in compared["per_query"]
        )
    if reserved_query:
        rows = [
            json.loads(row) for row in (root / "sourcegraph_rows.jsonl").read_text().splitlines()
        ]
        assert rows[-1]["http_status"] == 200
        assert rows[-1]["request_query"].startswith('content:"not" repo:')
        assert (root / "sourcegraph" / "S19.stream").exists()
        assert rows[-1]["submitted_query"] == "not"
        scored = live.lexical.product_result(
            "sourcegraph",
            root / "sourcegraph_rows.jsonl",
            live.lexical._tasks(suite, pack),
            {row["path"] for row in suite["file_universe"]},
        )
        assert "capability_coverage" not in scored
        assert len(scored["per_query"]) == 20
        assert scored["latency_ms"]["count"] == 20
    if nl_file_query:
        rows = [
            json.loads(line) for line in (root / "opengrok_rows.jsonl").read_text().splitlines()
        ]
        assert all(row["request_mode"] == "natural_language_file_search" for row in rows)
        assert rows[-1]["submitted_query"] == "How does math/rand/v2 work?"
        assert rows[-1]["request_query"] == r"How does math\/rand\/v2 work\?"
    original_read = live._read_control_file

    def control_only(path):
        if path.name.endswith("_rows.jsonl"):
            raise AssertionError("external rows were read as a whole control document")
        return original_read(path)

    with monkeypatch.context() as patch:
        patch.setattr(live, "_read_control_file", control_only)
        assert live.verify(root) == result
    if nl_file_query:
        rows = [json.loads(line) for line in (root / "cs_rows.jsonl").read_text().splitlines()]
        assert rows[-1]["submitted_query"] == "How does math/rand/v2 work?"
        assert rows[-1]["request_query"] == '"How" "does" "math/rand/v2" "work?"'
        assert all(row["request_mode"] == "natural_language_file_search" for row in rows)
        process_path = root / "cs/S19.process.json"
        capture_path = root / "capture.json"
        original_process_bytes, original_capture = (
            process_path.read_bytes(),
            capture_path.read_bytes(),
        )
        terminal = json.loads(original_process_bytes)
        terminal["argv"][-1] = "How does math/rand/v2 work?"
        process_path.write_text(json.dumps(terminal))
        rebound = json.loads(original_capture)
        rebound["raw_capture_sha256"]["cs/S19.process.json"] = live._sha_file(process_path)
        capture_path.write_text(json.dumps(rebound))
        with pytest.raises(ValueError, match="cs terminal metadata differs"):
            live.verify(root)
        process_path.write_bytes(original_process_bytes)
        capture_path.write_bytes(original_capture)
    if not any(
        (
            index_changes_during_queries,
            reserved_query,
            backend_changes_during_queries,
            use_bound_release,
            use_index_scope,
            scope_changes_during_queries,
            nl_file_query,
        )
    ):
        native_paths = {name: path for name, path in paths.items() if not name.endswith("_rows")}
        joined = live.lexical.evaluate_external_captures(
            native_paths, {name: root for name in live.PRODUCTS}
        )
        assert set(joined["external_capture_binding"]["captures"]) == {str(root)}
        assert joined["external_capture_binding"]["captures"][str(root)]["products"] == list(
            live.PRODUCTS
        )
    assert (root / "sourcegraph" / "S00.stream").exists()
    assert (root / "opengrok" / "S00.json").exists()
    assert (root / "cs" / "S00.json").exists()
    summary_path = root / "capture.json"
    if scope_type_alias is not None:
        # A mathematically equal float must not replace a derived integer
        # claim, even when the retained raw rows and their hashes are intact.
        aliases = {
            "projection-count": (
                "sourcegraph-projection.json",
                "file_count",
                None,
                "Sourcegraph projection differs",
            ),
            "retained-scope-count": (
                "sourcegraph-index-scope.json",
                "files",
                None,
                "retained Sourcegraph index scope differs",
            ),
            "summary-scope-count": (
                "capture.json",
                "files",
                "sourcegraph_index_scope",
                "Sourcegraph index scope claim differs",
            ),
            "request-target-count": (
                "capture.json",
                "sourcegraph_max_request_target_bytes",
                None,
                "external capture binding differs",
            ),
        }
        filename, key, parent, error = aliases[scope_type_alias]
        target = root / filename
        original = target.read_bytes()
        changed = json.loads(original)
        claim = changed[parent] if parent is not None else changed
        assert type(claim[key]) is int and claim[key] > 0
        claim[key] = float(claim[key])
        target.write_text(json.dumps(changed))
        try:
            with pytest.raises(ValueError, match=error):
                live.verify(root)
        finally:
            target.write_bytes(original)
        assert live.verify(root) == result
        return
    if use_index_scope:
        scope_path = root / "sourcegraph-index-scope.json"
        original_scope = scope_path.read_bytes()
        forged_scope = {**result["sourcegraph_index_scope"], "files": file_count + 1}
        scope_path.write_text(json.dumps(forged_scope))
        summary_path.write_text(json.dumps({**result, "sourcegraph_index_scope": forged_scope}))
        with pytest.raises(ValueError, match="retained Sourcegraph index scope differs"):
            live.verify(root)
        scope_path.write_bytes(original_scope)
        summary_path.write_text(json.dumps(result))
        body = tmp_path / "native-audit/native-file-bodies/fixture/src/0.go"
        original_body = body.read_bytes()
        body.write_bytes(b"changed native stored bytes")
        with pytest.raises(ValueError, match="stored bytes differ"):
            live.verify(root)
        body.write_bytes(original_body)
    if not reserved_query:
        backend_path = root / "backend" / "sourcegraph-after.json"
        original_backend = backend_path.read_bytes()
        tampered = json.loads(original_backend)
        tampered["runtime"]["pid"] += 1
        backend_path.write_text(json.dumps(tampered))
        summary_path.write_text(
            json.dumps(
                {
                    **result,
                    "raw_capture_sha256": {
                        **result["raw_capture_sha256"],
                        "backend/sourcegraph-after.json": live._sha(backend_path.read_bytes()),
                    },
                }
            )
        )
        with pytest.raises(ValueError, match="backend snapshot changed during capture"):
            live.verify(root)
        backend_path.write_bytes(original_backend)
        summary_path.write_text(json.dumps(result))
    # A recomputed normalized digest cannot authorize paths absent from the
    # fixed native response. Exercise all live decoder owners, not only status.
    expected = live.lexical._tasks(
        json.loads(paths["suite"].read_bytes()), json.loads(paths["query_pack"].read_bytes())
    )
    universe = live.lexical._file_universe(
        json.loads(paths["suite"].read_bytes()), json.loads(paths["query_pack"].read_bytes())
    )
    for product in ("cs", "sourcegraph", "opengrok"):
        row_path = root / f"{product}_rows.jsonl"
        original = row_path.read_bytes()
        native_before = {name: (root / name).read_bytes() for name in result["raw_capture_sha256"]}
        rows = [json.loads(line) for line in original.splitlines()]
        assert rows[1]["file_hit_at_10"] is False
        rows[1]["paths" if product == "cs" else "file_paths_top_10"] = rows[1]["gold_paths"]
        rows[1]["file_hit_at_10"] = True
        forged_normalized = live.canonical_json(
            {"status": "success", "file_paths_top_10": rows[1]["gold_paths"]}
        ).encode("utf-8")
        rows[1]["completed_response"]["output_bytes"] = len(forged_normalized)
        rows[1]["completed_response"]["output_sha256"] = live._sha(forged_normalized)
        row_path.write_bytes(b"".join(json.dumps(row).encode() + b"\n" for row in rows))
        summary_path.write_text(
            json.dumps(
                {
                    **result,
                    "rows_sha256": {
                        **result["rows_sha256"],
                        product: live._sha(row_path.read_bytes()),
                    },
                }
            )
        )
        with pytest.raises(
            ValueError, match="external row disagrees with retained native response"
        ):
            live.verify(root)
        with pytest.raises(
            ValueError, match="external row disagrees with retained native response"
        ):
            live.lexical.product_result(product, row_path, expected, universe)
        assert all((root / name).read_bytes() == raw for name, raw in native_before.items())
        row_path.write_bytes(original)
        summary_path.write_text(json.dumps(result))
        assert live.verify(root) == result
    mutations = [
        {"schema_version": True},
        {"tasks": True},
        {"quality_qualified": True},
        {"exclusions": []},
        {"completed_response_boundary": "wrong"},
        {"python_executable_sha256": "0" * 64},
        {"python_version": "wrong-runtime"},
        {"cs_binary_sha256": "0" * 64},
        {"cs_version": "wrong-version"},
        {"server_image_digests_operator_supplied": {}},
        {"opengrok_indexed_universe_attested": True},
        {"indexed_universe_attested": True},
        {"rows_sha256": {**result["rows_sha256"], "forged-product": "0" * 64}},
    ]
    if not reserved_query:
        mutations.append({"backend_snapshot_sha256": {}})
    for mutation in mutations:
        summary_path.write_text(json.dumps({**result, **mutation}))
        with pytest.raises(ValueError, match="unsupported capture metadata"):
            live.verify(root)
    summary_path.write_text(json.dumps(result))
    assert live.verify(root) == result

    for mutation in ({"schema_version": True}, {"index_universe_attested": 0}):
        summary_path.write_text(
            json.dumps({**result, "binding": {**result["binding"], **mutation}})
        )
        with pytest.raises(ValueError, match="capture binding differs"):
            live.verify(root)
    summary_path.write_text(json.dumps(result))
    row_path = root / "sourcegraph_rows.jsonl"
    original_rows = row_path.read_bytes()
    forged_rows = [json.loads(line) for line in original_rows.splitlines()]
    forged_rows[0]["http_status"] = 200.0
    row_path.write_text("".join(json.dumps(row) + "\n" for row in forged_rows))
    summary_path.write_text(
        json.dumps(
            {
                **result,
                "rows_sha256": {
                    **result["rows_sha256"],
                    "sourcegraph": live._sha(row_path.read_bytes()),
                },
            }
        )
    )
    with pytest.raises(ValueError, match="failed request|external row disagrees"):
        live.verify(root)
    row_path.write_bytes(original_rows)
    summary_path.write_text(json.dumps(result))
    probe_path = root / "opengrok-view-post/000000.content"
    original_probe = probe_path.read_bytes()
    probe_path.write_bytes(original_probe + b"changed")
    summary_path.write_text(
        json.dumps(
            {
                **result,
                "raw_capture_sha256": {
                    **result["raw_capture_sha256"],
                    "opengrok-view-post/000000.content": live._sha(probe_path.read_bytes()),
                },
            }
        )
    )
    with pytest.raises(ValueError, match="bytes differ from release"):
        live.verify(root)
    probe_path.write_bytes(original_probe)
    summary_path.write_text(json.dumps(result))
    inventory_path = root / "opengrok-view-post/indexed-files-before-b0000.json"
    original_inventory = inventory_path.read_bytes()
    inventory_path.write_text(json.dumps(["/fixture/extra.go"]))
    summary_path.write_text(
        json.dumps(
            {
                **result,
                "raw_capture_sha256": {
                    **result["raw_capture_sha256"],
                    "opengrok-view-post/indexed-files-before-b0000.json": live._sha(
                        inventory_path.read_bytes()
                    ),
                },
            }
        )
    )
    with pytest.raises(ValueError, match="indexed file inventory differs from release manifest"):
        live.verify(root)
    inventory_path.write_bytes(original_inventory)
    summary_path.write_text(json.dumps(result))
    raw_path = root / "sourcegraph/S00.stream"
    raw_path.write_bytes(raw_path.read_bytes().replace(b"src/0.go", b"src/1.go"))
    with pytest.raises(ValueError, match="native bytes differ"):
        live.verify(root)


@pytest.mark.parametrize(
    ("product", "native", "readonly", "witnessed"),
    [(product, False, False, False) for product in live.PRODUCTS]
    + [
        ("opengrok", True, False, False),
        ("opengrok", True, True, False),
        ("opengrok", True, True, True),
    ],
)
def test_v2_single_product_capture_replays_only_selected_native_evidence(
    tmp_path, lexical_release_seed, product, native, readonly, witnessed, monkeypatch
):
    lexical_spec, paths = inputs(tmp_path, lexical_release_seed)
    suite = json.loads(paths["suite"].read_bytes())
    pack = json.loads(paths["query_pack"].read_bytes())
    suite["tasks"] = suite["tasks"][:1]
    pack["tasks"] = pack["tasks"][:1]
    pack["suite_commitment_sha256"] = live._sha(live.lexical.canonical(suite))
    paths["suite"].write_bytes(live.lexical.canonical(suite))
    paths["query_pack"].write_bytes(live.lexical.canonical(pack))
    corpus = json.loads(lexical_spec.read_text())["corpus"]
    SearchHandler.commit = suite["repository_commit"]
    SearchHandler.view = (
        Path(corpus["release_path"]) / "views" / corpus["repository"] / corpus["view"]
    )
    SearchHandler.calls = []
    SearchHandler.query_seen = False
    SearchHandler.inventory_extra_after_query = False
    SearchHandler.backend_mutation_path = None
    SearchHandler.reader_commit = None
    binary = tmp_path / "cs"
    binary.write_text(
        f"#!{sys.executable}\nimport json, sys\nfrom pathlib import Path\n"
        "if '--version' in sys.argv:\n"
        "    print('cs-test')\n"
        "else:\n"
        "    root = Path(sys.argv[sys.argv.index('--dir') + 1])\n"
        "    print(json.dumps([{'location': str(root / 'src/0.go')}]))\n"
    )
    binary.chmod(0o755)
    server = ThreadingHTTPServer(("127.0.0.1", 0), SearchHandler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        base = f"http://127.0.0.1:{server.server_address[1]}"
        configs = {
            "sourcegraph": {
                "base_url": base,
                "repository": "benchmark/fixture",
                "server_image_digest": "a" * 64,
            },
            "opengrok": {
                "base_url": base,
                "project": "fixture",
                "server_image_digest": "b" * 64,
                "indexed_view_probe": "full",
            },
            "cs": {"binary": str(binary)},
        }
        spec = {
            "schema_version": 2,
            "products": [product],
            "corpus": corpus,
            "suite": str(paths["suite"]),
            "query_pack": str(paths["query_pack"]),
            product: configs[product],
            "output_root": str(tmp_path / "live"),
        }
        spec_path = tmp_path / "live-spec.json"
        if native:
            from tools.ci.tests.test_opengrok_index_scope import (
                fake_execution,
                observation,
                reader_config,
            )

            index = tmp_path / "index"
            index.mkdir()
            (index / "fixture").mkdir()
            (index / "fixture" / "segment.bin").write_bytes(b"frozen index")
            configs["opengrok"]["native_index_reader"] = reader_config(tmp_path)
            configs["opengrok"]["backend_snapshot"] = {
                "root": str(index),
                "container_id": "d" * 64,
                "mount_destination": "/index",
                "container_port": "8080/tcp",
            }
            if readonly:
                import zipfile

                config = configs["opengrok"]
                config["backend_snapshot"]["mount_destination"] = "/opengrok/data/index"
                webapps, etc = tmp_path / "webapps", tmp_path / "etc"
                descriptor = webapps / "ROOT" / "WEB-INF" / "web.xml"
                descriptor.parent.mkdir(parents=True)
                etc.mkdir()
                (etc / "configuration.xml").write_text("<configuration />")
                original_xml = '<web-app xmlns="https://jakarta.ee/xml/ns/jakartaee"><context-param><param-name>CONFIGURATION</param-name><param-value>/var/opengrok/etc/configuration.xml</param-value></context-param></web-app>'
                denial = "<security-constraint><web-resource-collection><web-resource-name>deny writes</web-resource-name><url-pattern>/api/*</url-pattern><http-method-omission>GET</http-method-omission></web-resource-collection><auth-constraint/></security-constraint>"
                descriptor.write_text(
                    original_xml.replace("/var/opengrok", "/opengrok").replace(
                        "</web-app>", denial + "</web-app>"
                    )
                )
                war = tmp_path / "source.war"
                with zipfile.ZipFile(war, "w") as archive:
                    archive.writestr("WEB-INF/web.xml", original_xml)
                    if witnessed:
                        for name in live.opengrok_query_witness.CLASS_FILES:
                            archive.writestr(name, b"original-class")
                            class_path = webapps / "ROOT" / name
                            class_path.parent.mkdir(parents=True, exist_ok=True)
                            class_path.write_bytes(b"instrumented-class")
                if witnessed:
                    witness = live.opengrok_query_witness
                    monkeypatch.setattr(witness, "COMPILER_IMAGE_SHA256", "b" * 64)
                    monkeypatch.setattr(
                        witness,
                        "PINNED_CLASS_SHA256",
                        {name: live._sha(b"instrumented-class") for name in witness.CLASS_FILES},
                    )
                    fixture_sources = {}
                    for name in ("original_source", "patched_source", "source_patch"):
                        path = tmp_path / name
                        path.write_text(name)
                        fixture_sources[name] = str(path)
                    for name, constant in (
                        ("original_source", "ORIGINAL_SOURCE_SHA256"),
                        ("patched_source", "PATCHED_SOURCE_SHA256"),
                        ("source_patch", "SOURCE_PATCH_SHA256"),
                    ):
                        monkeypatch.setattr(
                            witness, constant, live._sha_file(Path(fixture_sources[name]))
                        )
                    instrumented_war = tmp_path / "instrumented.war"
                    with zipfile.ZipFile(instrumented_war, "w") as archive:
                        archive.writestr("WEB-INF/web.xml", descriptor.read_bytes())
                        for name in witness.CLASS_FILES:
                            archive.writestr(name, b"instrumented-class")
                    config["query_reader_witness"] = {
                        "contract": witness.CONTRACT,
                        **fixture_sources,
                        "instrumented_war": str(instrumented_war),
                    }
                token = tmp_path / "token"
                token.write_text("fixture-token")
                config["token_file"] = str(token)
                receipt = tmp_path / "snapshot.json"
                config["readonly_service"] = {
                    "webapps_root": str(webapps),
                    "etc_root": str(etc),
                    "source_root": str(SearchHandler.view),
                    "source_war": str(war),
                    "network": "fixture_ro",
                    "snapshot_receipt": str(receipt),
                }
                files = live._opengrok_readonly_files(config)
                receipt.write_text(
                    json.dumps(
                        {
                            "schema_version": 1,
                            "sealed_at_utc": "2026-10-04T23:58:00Z",
                            "index_root": str(index),
                            "index_tree_sha256": live._backend_tree(index)[1],
                            "webapps_root": str(webapps),
                            "webapps_sha256": files["webapps_sha256"],
                            "etc_root": str(etc),
                            "configuration_sha256": files["configuration_sha256"],
                            "source_root": str(SearchHandler.view),
                            "source_war_sha256": live._sha_file(war),
                            **(
                                {
                                    "query_witness_contract": live.opengrok_query_witness.CONTRACT,
                                    **{
                                        name: files[name]
                                        for name in (
                                            "instrumented_war_sha256",
                                            "patched_source_sha256",
                                            "source_patch_sha256",
                                            "original_source_sha256",
                                        )
                                    },
                                }
                                if witnessed
                                else {}
                            ),
                        }
                    )
                )
            expected = live.opengrok_index_scope.expected_projects(
                Path(corpus["release_path"]),
                live.corpus_release.validate(Path(corpus["release_path"])),
                corpus["view"],
            )
            if witnessed:
                SearchHandler.reader_commit = observation(expected)[0]
            monkeypatch.setattr(live.opengrok_index_scope, "execute", fake_execution(expected))

            def process(argv, timeout):
                assert argv[0] == "docker"
                if argv[1] == "exec":
                    return (
                        0,
                        (live._sha_file(war) + "  /opengrok/lib/source.war\n").encode(),
                        b"",
                        1.0,
                    )
                inspect = {
                    "Id": "d" * 64,
                    "Image": "sha256:" + "b" * 64,
                    "State": {"Running": True, "Pid": 123, "StartedAt": "2026-10-05T00:00:00Z"},
                    "RestartCount": 0,
                    "Mounts": [
                        {
                            "Type": "bind",
                            "Source": str(index),
                            "Destination": configs["opengrok"]["backend_snapshot"][
                                "mount_destination"
                            ],
                            "RW": False,
                        }
                    ],
                    "NetworkSettings": {
                        "Ports": {
                            "8080/tcp": [
                                {"HostIp": "127.0.0.1", "HostPort": str(server.server_address[1])}
                            ]
                        }
                    },
                }
                if readonly:
                    inspect.update(
                        {
                            "Created": "2026-10-04T23:59:00Z",
                            "HostConfig": {
                                "NetworkMode": "fixture_ro",
                                "Privileged": False,
                                "CapAdd": None,
                            },
                            "Config": {
                                "Entrypoint": ["/usr/local/tomcat/bin/catalina.sh"],
                                "Cmd": ["run"],
                                "User": "1111:1111",
                            },
                            "Path": "/usr/local/tomcat/bin/catalina.sh",
                            "Args": ["run"],
                        }
                    )
                    inspect["NetworkSettings"]["Networks"] = {"fixture_ro": {}}
                    inspect["Mounts"].extend(
                        {
                            "Type": "bind",
                            "Source": str(path),
                            "Destination": destination,
                            "RW": False,
                        }
                        for destination, path in (
                            ("/usr/local/tomcat/webapps", webapps),
                            ("/opengrok/etc", etc),
                            ("/opengrok/src", SearchHandler.view),
                        )
                    )
                return 0, json.dumps(inspect).encode(), b"", 1.0

            monkeypatch.setattr(live, "_process", process)
        spec_path.write_text(json.dumps(spec))
        summary = live.capture(spec_path)
    finally:
        server.shutdown()
        server.server_close()
        thread.join()
        SearchHandler.reader_commit = None
    root = Path(spec["output_root"])
    assert summary["schema_version"] == 2
    assert summary["completed_response_boundary"] == live.COMPLETED_BOUNDARY
    assert summary["products"] == [product]
    assert set(summary["rows_sha256"]) == {product}
    assert live.verify(root) == summary
    if native:
        native_scope = summary["opengrok_index_scope"]
        assert native_scope["projects"]["fixture"]["source_files"] == 20
        assert native_scope["service_loaded_reader_attested"] is False
        assert summary["opengrok_indexed_universe_attested"] is False
        summary_path = root / "capture.json"
        for changed in (
            {**native_scope, "live_documents": float(native_scope["live_documents"])},
            {**native_scope, "qualified": True},
        ):
            summary_path.write_text(json.dumps({**summary, "opengrok_index_scope": changed}))
            with pytest.raises(ValueError, match="native scope"):
                live.verify(root)
        summary_path.write_text(json.dumps(summary))
    if readonly:
        assert summary["indexed_universe_attested"] is False
        assert summary["opengrok_service_loaded_reader_attested"] is False
        assert "backend_indexed_universe_attestation" in summary["exclusions"]
        summary_path = root / "capture.json"
        for key in (
            "indexed_universe_attested",
            "opengrok_indexed_universe_attested",
            "opengrok_service_loaded_reader_attested",
        ):
            summary_path.write_text(json.dumps({**summary, key: True}))
            with pytest.raises(ValueError, match="unsupported capture metadata"):
                live.verify(root)
        summary_path.write_text(json.dumps(summary))
    if witnessed:
        query_scope = summary["opengrok_query_reader_scope"]
        assert query_scope["scope"] == "instrumented_search_requests_selected_project_only"
        assert query_scope["selected_project"] == "fixture"
        assert query_scope["attested"] is True
        assert query_scope["all_project_readers_attested"] is False
        summary_path = root / "capture.json"
        for changed in (
            {**query_scope, "attested": 1},
            {**query_scope, "queries": 1.0},
            {**query_scope, "all_project_readers_attested": 0},
            {**query_scope, "reader_commit": {**query_scope["reader_commit"], "generation": 1.0}},
        ):
            summary_path.write_text(json.dumps({**summary, "opengrok_query_reader_scope": changed}))
            with pytest.raises(ValueError, match="query reader scope"):
                live.verify(root)
        summary_path.write_text(json.dumps(summary))
        task_id = pack["tasks"][0]["task_id"]
        transport_name = f"opengrok/{task_id}.transport.json"
        transport_path = root / transport_name
        original_transport = transport_path.read_bytes()
        transport = json.loads(original_transport)
        exact_header = transport["reader_witness_headers"][0]
        fields = exact_header.split(",")
        fields[3] = str(int(fields[3]) + 1)
        stale_commit = ",".join(fields)
        for changed in (
            {**transport, "request_nonce": "0" * 32},
            {**transport, "reader_witness_headers": []},
            {**transport, "reader_witness_headers": [exact_header, exact_header]},
            {**transport, "reader_witness_headers": [exact_header.replace(":fixture,", ":other,")]},
            {**transport, "reader_witness_headers": [stale_commit]},
        ):
            changed_raw = json.dumps(changed).encode()
            transport_path.write_bytes(changed_raw)
            summary_path.write_text(
                json.dumps(
                    {
                        **summary,
                        "raw_capture_sha256": {
                            **summary["raw_capture_sha256"],
                            transport_name: live._sha(changed_raw),
                        },
                    }
                )
            )
            with pytest.raises(ValueError, match="query reader|nonce"):
                live.verify(root)
        transport_path.write_bytes(original_transport)
        summary_path.write_text(json.dumps(summary))
    retained_spec = root / "spec.json"
    retained_spec_raw = retained_spec.read_bytes()
    other = next(name for name in live.PRODUCTS if name != product)
    for changed in (
        {**spec, other: configs[other]},
        {key: value for key, value in spec.items() if key != product},
    ):
        retained_spec.write_text(json.dumps(changed))
        with pytest.raises(ValueError, match="spec keys differ"):
            live.verify(root)
    retained_spec.write_bytes(retained_spec_raw)
    for other in set(live.PRODUCTS) - {product}:
        assert not (root / other).exists()
        assert not (root / f"{other}_rows.jsonl").exists()
    expected_calls = {
        "sourcegraph": ["/.api/search/stream"],
        "opengrok": ["/api/v1/search"],
        "cs": [],
    }
    assert all(path in SearchHandler.calls for path in expected_calls[product])
    assert (not SearchHandler.calls) == (product == "cs")

    summary_path = root / "capture.json"
    summary_raw = summary_path.read_bytes()
    for selected in ([], [product, product], ["unknown"], list(live.PRODUCTS)):
        if selected == [product]:
            continue
        summary_path.write_text(json.dumps({**summary, "products": selected}))
        with pytest.raises(ValueError, match="unsupported capture metadata"):
            live.verify(root)
    summary_path.write_bytes(summary_raw)
    summary_path.write_text(json.dumps({**summary, "binding": {}}))
    with pytest.raises(ValueError, match="capture binding differs"):
        live.verify(root)
    summary_path.write_bytes(summary_raw)
    raw_name = next(iter(summary["raw_capture_sha256"]))
    native = root / raw_name
    native_raw = native.read_bytes()
    native.write_bytes(native_raw + b" ")
    with pytest.raises(ValueError, match="native bytes differ"):
        live.verify(root)
    native.write_bytes(native_raw)
    native.unlink()
    with pytest.raises(ValueError, match="raw inventory differs"):
        live.verify(root)
    native.write_bytes(native_raw)
    unexpected = root / f"{other}_rows.jsonl"
    unexpected.write_bytes(b"[]\n")
    with pytest.raises(ValueError, match="raw inventory differs"):
        live.verify(root)
    unexpected.unlink()
    row = root / f"{product}_rows.jsonl"
    row_raw = row.read_bytes()
    row.write_bytes(row_raw + b"\n")
    with pytest.raises(ValueError, match="external rows differ"):
        live.verify(root)
    row.write_bytes(row_raw)
    assert live.verify(root) == summary


@pytest.mark.parametrize("operation", ["read", "write"])
def test_native_reader_retries_advisory_pipe_readiness(tmp_path, monkeypatch, operation):
    original = getattr(os, operation)
    retries = []

    def advisory(fd, *args):
        if not os.get_blocking(fd) and not retries:
            retries.append(fd)
            raise BlockingIOError(35, "advisory readiness")
        return original(fd, *args)

    monkeypatch.setattr(live.sourcegraph_index_scope.os, operation, advisory)
    test_native_reader_pump_enforces_deadline_and_stream_bounds(tmp_path, "ok")
    assert len(retries) == 1


@pytest.mark.parametrize(
    "products",
    [[], ["sourcegraph", "sourcegraph"], ["cs", "sourcegraph"], ["unknown"]],
)
def test_v2_spec_rejects_noncanonical_products(tmp_path, products):
    spec = {"schema_version": 2, "products": products}
    path = tmp_path / "spec.json"
    path.write_text(json.dumps(spec))
    with pytest.raises(ValueError, match="canonical subset"):
        live._spec(path)
