"""Lexical common custody proofs use fixture observations, never fake searches."""

import json
import shutil
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools/benchmark"))
import lexical_capture as capture
from evidence import RunStore, sample_evidence
from registry import load_registry

from tools.benchmark.retrieval.evaluator import canonical, digest
from tools.benchmark.retrieval.query_plan import execution_profile
from tools.ci.tests.test_lexical_file_comparison import fixture_inputs


@pytest.fixture(scope="session")
def lexical_release_seed(tmp_path_factory):
    """Share immutable corpus construction; each consumer gets independent bytes."""
    tmp_path = tmp_path_factory.mktemp("lexical-release-seed")
    import corpus_release as corpus

    checkouts = tmp_path / "checkouts"
    repository = checkouts / "fixture"
    repository.mkdir(parents=True)
    corpus.git(repository, "init", "-q")
    corpus.git(repository, "config", "user.name", "Fixture")
    corpus.git(repository, "config", "user.email", "fixture@localhost")
    (repository / "LICENSE").write_text("Fixture license, not approval\n")
    (repository / "src").mkdir()
    for number in range(20):
        (repository / "src" / f"{number}.go").write_text(f"func symbol_{number}() {{}}\n")
    corpus.git(repository, "add", ".")
    corpus.git(repository, "commit", "-qm", "fixed fixture corpus")
    commit = corpus.git(repository, "rev-parse", "HEAD").decode().strip()
    recipe = {
        "source_revision": "fixture recipe, not product qualification",
        "repositories": [
            {
                "name": "fixture",
                "language": "go",
                "url": "https://example.invalid/fixture.git",
                "revision": commit,
                "benchmark_root": "src",
                "upstream_semble_benchmark_overlap": False,
            }
        ],
    }
    recipe_path = tmp_path / "recipe.json"
    recipe_path.write_text(json.dumps(recipe))
    release_root = tmp_path / "corpus-release"
    corpus.create(recipe_path, checkouts, release_root)
    return release_root


def inputs(tmp_path, lexical_release_seed):
    _, _, suite, pack = fixture_inputs(tmp_path)
    release_root = tmp_path / "corpus-release"
    shutil.copytree(lexical_release_seed, release_root, symlinks=True)
    release = json.loads((release_root / "release.json").read_bytes())
    commit = release["repositories"][0]["recipe"]["revision"]
    view = release["repositories"][0]["views"]["code_only"]
    manifest = json.loads((release_root / view["manifest"]).read_bytes())
    for payload in (suite, pack):
        payload["repository_commit"] = commit
        payload["file_universe"] = manifest["files"]
        payload["file_universe_digest"] = view["file_universe_digest"][7:]
    pack["suite_commitment_sha256"] = digest(canonical(suite))
    native = {
        "semble_profile": "lexical-only",
        "rerank_applied": False,
        "lane_call_counts": {"bm25": 20, "semantic": 0, "encode": 0},
        "execution_events": [
            {
                "phase": "measured",
                "task_id": task["task_id"],
                "lane_entry_counts": {"bm25": 1, "semantic": 0},
            }
            for task in pack["tasks"]
        ],
    }
    rows = [
        {
            "route": route,
            "task_id": task["task_id"],
            "query_latency_ms": 1.0,
            "answerable": True,
            "candidates": 1,
            "file_recall_at_10": 1.0,
            "file_hit_at_10": True,
            "status": "success",
        }
        for task in pack["tasks"]
        for route in ("lexical", "semble-lexical-only")
    ]
    report = {
        "query_pack_sha256": digest(canonical(pack)),
        "runner_record_sha256": "f" * 64,
        "repository_commit": suite["repository_commit"],
        "file_universe_digest": suite["file_universe_digest"],
        "comparison_contract": suite["comparison_contract"],
        "sample_count": 20,
        "rank_metrics": {
            "routes": {
                route: {
                    "sample_count": 20,
                    "chunk": {"file_recall_at_10": 1.0},
                    "mean_query_latency_ms": 1.0,
                }
                for route in ("lexical", "semble-lexical-only")
            }
        },
        "per_query": rows,
    }
    content = {
        "suite": suite,
        "query_pack": pack,
        "pair_report": report,
        "pair_lock": {
            "execution_profiles": {
                "quanta": execution_profile("native"),
                "semble": {
                    "profile_id": "semble-lexical-only-v1",
                    "mode": "lexical-only",
                    "alpha": None,
                    "rerank": "not_applicable",
                },
            },
            "quanta_routes": ["lexical"],
            "semble_route": "semble-lexical-only",
            "top_k": 10,
            "strategies": ["fixed_window_strict"],
        },
        "semble_native": native,
        "pair_verdict": {
            "states": {"PAIR_VALID": "pass"},
            "counts": {"selected": 40, "executed": 40, "passed": 40, "failed": 0},
            "comparisons": [
                {
                    "strategy": "fixed_window_strict",
                    "candidate_route": "lexical",
                    "baseline_route": "semble-lexical-only",
                    "report_digest": digest(json.dumps(report).encode()),
                    "record_digest": report["runner_record_sha256"],
                }
            ],
        },
    }
    paths = {}
    for role, value in content.items():
        paths[role] = tmp_path / (role + ".json")
        paths[role].write_text(json.dumps(value))
    for product in capture.owner.PRODUCTS:
        product_rows = [
            {
                "lane": "symbol_only",
                "task_id": task["task_id"],
                "submitted_query": task["query"],
                "gold_paths": [suite["tasks"][i]["gold"][0]["path"]],
                "http_status": 200,
                "exit_code": 0,
                "field": "full",
                "error": None,
                "file_paths_top_10": [suite["tasks"][i]["gold"][0]["path"]],
                "paths": [suite["tasks"][i]["gold"][0]["path"]],
                "file_hit_at_10": True,
                "elapsed_ms": 1.0,
            }
            for i, task in enumerate(pack["tasks"])
        ]
        role = product + "_rows"
        paths[role] = tmp_path / (role + ".jsonl")
        paths[role].write_text("\n".join(json.dumps(row) for row in product_rows) + "\n")
    spec = tmp_path / "spec.json"
    spec.write_text(
        json.dumps(
            {
                "schema_version": 2,
                "corpus": {
                    "release_path": str(release_root),
                    "release_digest": release["digest"],
                    "repository": "fixture",
                    "view": "code_only",
                },
                "inputs": {role: str(path) for role, path in paths.items()},
            }
        )
    )
    return spec, paths


@pytest.fixture
def synthetic_admission(monkeypatch):
    import benchctl

    source = sample_evidence()["source"]
    monkeypatch.setattr(benchctl, "require_clean_worktree", lambda *_: None)
    monkeypatch.setattr(benchctl, "require_frozen_source", lambda *_: None)
    monkeypatch.setattr(capture, "source_identity", lambda *_: source)
    return source


@pytest.mark.parametrize(
    "relationship", ["equal", "evidence-under-corpus", "corpus-under-evidence"]
)
def test_capture_overlap_refuses_before_epoch_writes(tmp_path, monkeypatch, relationship):
    release = tmp_path / "corpus"
    root = (
        release
        if relationship == "equal"
        else release / "evidence"
        if relationship == "evidence-under-corpus"
        else tmp_path
    )
    spec = tmp_path / "spec.json"
    spec.write_text("{}")
    monkeypatch.setattr(
        capture.corpus_binding, "read_spec", lambda *_: ({"release_path": str(release)}, {})
    )
    with pytest.raises(ValueError, match="roots overlap"):
        capture.capture(
            capture.ROOT,
            root,
            load_registry(capture.ROOT / "tools/benchmark/registry.toml"),
            spec,
            1,
        )
    assert not (root / "work").exists()
    assert not (root / "failures").exists()
    assert not release.exists()


def test_complete_profile_executes_owner_and_replays_frozen_observations(
    tmp_path, lexical_release_seed, synthetic_admission, capsys
):
    import benchctl

    spec, paths = inputs(tmp_path, lexical_release_seed)
    registry = load_registry()
    root = tmp_path / "evidence"
    document = capture.capture(capture.ROOT, root, registry, spec, 60)
    assert document["expected_cases"] == {capture.FAMILY: list(capture.PRODUCTS)}
    assert len(document["runs"]) == 5
    assert capture.validate(capture.ROOT, root, registry) == document
    store = RunStore(root)
    for row in document["runs"]:
        evidence = store.load(row["run_id"])
        assert evidence["payload"]["metric_space"] == "file"
        assert evidence["payload"]["judgments"] == "mechanically_labeled"
        assert evidence["payload"]["universe_attested"] is False
        assert len(evidence["payload"]["rows"]) == 20
        assert evidence["verdict"]["scope"] == "diagnostic"
        assert "qualified" not in evidence["verdict"]
    # Mutable source recordings are no longer authority after immutable freeze.
    paths["cs_rows"].write_bytes(b"changed original")
    spec.write_bytes(b"changed original spec")
    assert capture.validate(capture.ROOT, root, registry) == document
    assert benchctl.replay_command(capture.ROOT, document["runs"][0]["run_id"], root) == 0
    assert json.loads(capsys.readouterr().out)["artifact_oracle"] == "pass"
    bad = store.load(document["runs"][0]["run_id"])
    bad["payload"]["rows"][0]["value"] = 0.5
    with pytest.raises(ValueError, match="typed rows"):
        capture.replay_run(store, bad)


def test_incomplete_input_cannot_replace_previous_profile(
    tmp_path, synthetic_admission, lexical_release_seed
):
    spec, paths = inputs(tmp_path, lexical_release_seed)
    registry = load_registry()
    root = tmp_path / "evidence"
    capture.capture(capture.ROOT, root, registry, spec, 60)
    pointer = root / "profiles" / (capture.PROFILE + ".json")
    before = pointer.read_bytes()
    paths["cs_rows"].write_bytes(b"{}\n")
    with pytest.raises(ValueError, match="producer failed"):
        capture.capture(capture.ROOT, root, registry, spec, 60)
    assert pointer.read_bytes() == before
    assert len(list((root / "captures").iterdir())) == 1


@pytest.mark.parametrize(
    "changes",
    [
        {"validator": "retrieval-pair"},
        {"scorer": "none"},
        {"native_schema": "retrieval-run-manifest:v5"},
    ],
)
def test_registration_drift_refuses(changes):
    registry = load_registry()
    registry["families"][capture.FAMILY].update(changes)
    with pytest.raises(ValueError, match="registration differs"):
        capture.require_registration(registry)


def test_cli_missing_spec_and_mixed_controls_refuse_before_producer(tmp_path, capsys):
    import benchctl

    root = tmp_path / "evidence"
    assert benchctl.main(["run", capture.PROFILE, "--evidence-root", str(root)]) == 2
    assert "requires --lexical-spec" in capsys.readouterr().err
    assert benchctl.main(["run", "micro", "--lexical-spec", str(tmp_path / "spec")]) == 2
    assert "applies only to lexical-diagnostic" in capsys.readouterr().err
    assert not root.exists()


def test_corrupt_frozen_input_is_not_a_zero_score(
    tmp_path, synthetic_admission, lexical_release_seed
):
    spec, _ = inputs(tmp_path, lexical_release_seed)
    root = tmp_path / "evidence"
    document = capture.capture(capture.ROOT, root, load_registry(), spec, 60)
    store = RunStore(root)
    run = document["runs"][0]["run_id"]
    (store.run_dir(run) / "raw" / "input-sourcegraph_rows").write_bytes(b"truncated")
    with pytest.raises(ValueError):
        capture.validate(capture.ROOT, root, load_registry())


@pytest.mark.parametrize("artifact", ["corpus-release.zip", "corpus-binding.json"])
def test_missing_corpus_custody_artifact_cannot_replay(
    tmp_path, synthetic_admission, artifact, lexical_release_seed
):
    spec, _ = inputs(tmp_path, lexical_release_seed)
    root = tmp_path / "evidence"
    document = capture.capture(capture.ROOT, root, load_registry(), spec, 60)
    store = RunStore(root)
    evidence = store.load(document["runs"][0]["run_id"])
    (store.run_dir(evidence["run_id"]) / "raw" / artifact).unlink()
    with pytest.raises((ValueError, OSError)):
        capture.replay_run(store, evidence)


def test_lexical_adapter_streams_observation_freeze(
    tmp_path, lexical_release_seed, synthetic_admission, monkeypatch
):
    spec, paths = inputs(tmp_path, lexical_release_seed)
    original = Path.read_bytes

    def no_observation_bytes(path):
        assert path not in {paths[role] for role in paths if role.endswith("_rows")}
        assert not (path.name.startswith("input-") and path.name.endswith("_rows"))
        return original(path)

    monkeypatch.setattr(Path, "read_bytes", no_observation_bytes)
    root = tmp_path / "evidence"
    document = capture.capture(capture.ROOT, root, load_registry(), spec, 60)
    assert len(document["runs"]) == 5
    assert capture.validate(capture.ROOT, root, load_registry()) == document


def test_lexical_frozen_input_mutation_cannot_publish(
    tmp_path, lexical_release_seed, synthetic_admission, monkeypatch
):
    spec, _ = inputs(tmp_path, lexical_release_seed)
    execute = capture.execute

    def mutate(argv, **kwargs):
        result = execute(argv, **kwargs)
        frozen = Path(argv[argv.index("--spec") + 1]).parent / "input-cs_rows"
        frozen.write_bytes(frozen.read_bytes() + b" ")
        return result

    monkeypatch.setattr(capture, "execute", mutate)
    root = tmp_path / "evidence"
    with pytest.raises(ValueError):
        capture.capture(capture.ROOT, root, load_registry(), spec, 60)
    assert not (root / "profiles" / f"{capture.PROFILE}.json").exists()


def test_legacy_unbound_spec_refuses_before_publication(tmp_path):
    spec = tmp_path / "legacy.json"
    spec.write_text(json.dumps({"schema_version": 1}))
    root = tmp_path / "evidence"
    with pytest.raises(ValueError, match="schema_version 2"):
        capture.capture(capture.ROOT, root, load_registry(), spec, 60)
    assert not root.exists()


def test_evidence_release_overlap_refuses_before_mutation(tmp_path, lexical_release_seed):
    spec, _ = inputs(tmp_path, lexical_release_seed)
    root = Path(json.loads(spec.read_bytes())["corpus"]["release_path"])
    before = (root / "release.json").read_bytes()
    with pytest.raises(ValueError, match="roots overlap"):
        capture.capture(capture.ROOT, root, load_registry(), spec, 60)
    assert (root / "release.json").read_bytes() == before
    assert not (root / "profiles").exists()


@pytest.mark.parametrize("status,state", [("timeout", "timeout"), ("unavailable", "unsupported")])
def test_typed_retrieval_retains_non_scored_states_without_zero(
    tmp_path, status, state, lexical_release_seed
):
    _, paths = inputs(tmp_path, lexical_release_seed)
    summary = capture.owner.evaluate_capture(paths)
    summary["pair"]["routes"]["quanta_lexical"]["per_query"][0]["status"] = status
    summary["pair"]["routes"]["quanta_lexical"]["per_query"][0]["file_recall_at_10"] = 0.0
    result = capture.payloads(
        summary, capture.owner._read(paths["suite"]), capture.owner._read(paths["query_pack"])
    )
    row = result["quanta_lexical"]["rows"][0]
    assert row["state"] == state and row["value"] is None


def test_no_gold_symbol_uses_independent_empty_result_metric(tmp_path, lexical_release_seed):
    _, paths = inputs(tmp_path, lexical_release_seed)
    suite = capture.owner._read(paths["suite"])
    suite["tasks"][0]["gold"] = []
    suite["tasks"][0]["answerable"] = False
    paths["suite"].write_text(json.dumps(suite))
    pack = capture.owner._read(paths["query_pack"])
    pack["suite_commitment_sha256"] = digest(canonical(suite))
    paths["query_pack"].write_text(json.dumps(pack))
    report = capture.owner._read(paths["pair_report"])
    report["query_pack_sha256"] = digest(canonical(pack))
    for row in report["per_query"]:
        if row["task_id"] == "S00":
            row.update(
                answerable=False,
                status="abstained",
                candidates=0,
                file_recall_at_10="not_applicable",
                file_hit_at_10="not_applicable",
            )
    paths["pair_report"].write_text(json.dumps(report))
    verdict = capture.owner._read(paths["pair_verdict"])
    verdict["comparisons"][0]["report_digest"] = digest(paths["pair_report"].read_bytes())
    paths["pair_verdict"].write_text(json.dumps(verdict))
    for product in capture.owner.PRODUCTS:
        path = paths[product + "_rows"]
        rows = [json.loads(line) for line in path.read_text().splitlines()]
        rows[0].update(gold_paths=[], file_paths_top_10=[], paths=[], file_hit_at_10=False)
        path.write_text("\n".join(json.dumps(row) for row in rows) + "\n")
    summary = capture.owner.evaluate_capture(paths)
    payloads = capture.payloads(summary, suite, pack)
    for product, payload in payloads.items():
        assert payload["rows"][0] == {
            "query_id": "S00",
            "metric": "no_gold_empty_at_10",
            "unit": "ratio",
            "value": 1.0,
            "state": "no_answer",
        }
        assert payload["rows"][1]["metric"] == capture.METRICS[capture.RANK_UNITS[product]]


def test_native_rank_units_are_distinct_metrics_and_tampering_refuses(
    tmp_path, lexical_release_seed
):
    _, paths = inputs(tmp_path, lexical_release_seed)
    summary = capture.owner.evaluate_capture(paths)
    assert summary["rank_unit_equivalence"] == "non_equivalent"
    pack = capture.owner._read(paths["query_pack"])
    payloads = capture.payloads(summary, capture.owner._read(paths["suite"]), pack)
    assert {product: payload["rows"][0]["metric"] for product, payload in payloads.items()} == {
        product: capture.METRICS[capture.RANK_UNITS[product]] for product in capture.PRODUCTS
    }
    summary["rank_unit_equivalence"] = "equivalent"
    with pytest.raises(ValueError, match="unsupported rank comparison"):
        capture.payloads(summary, capture.owner._read(paths["suite"]), pack)
    summary["rank_unit_equivalence"] = "non_equivalent"
    summary["pair"]["routes"]["quanta_lexical"]["rank_unit"] = "distinct_file"
    with pytest.raises(ValueError, match="rank unit differs"):
        capture.payloads(summary, capture.owner._read(paths["suite"]), pack)


@pytest.mark.parametrize(
    "change",
    [
        {"status": "error"},
        {"status": None},
        {"file_recall_at_10": True},
        {"file_recall_at_10": 1.1},
    ],
)
def test_malformed_or_unrepresentable_rows_refuse(tmp_path, change, lexical_release_seed):
    _, paths = inputs(tmp_path, lexical_release_seed)
    summary = capture.owner.evaluate_capture(paths)
    summary["pair"]["routes"]["quanta_lexical"]["per_query"][0].update(change)
    with pytest.raises(ValueError):
        capture.payloads(
            summary, capture.owner._read(paths["suite"]), capture.owner._read(paths["query_pack"])
        )


def _file_payload_fixture(tmp_path, answerable=True):
    _, _, suite, pack = fixture_inputs(tmp_path)
    suite["routes"] = pack["routes"] = capture.owner.FILE_ROUTES
    task_id = suite["tasks"][0]["task_id"]
    if not answerable:
        suite["tasks"][0].update(answerable=False, gold=[])
    pack["suite_commitment_sha256"] = digest(canonical(suite))
    products = {}
    for product in capture.FILE_PRODUCTS:
        products[product] = {
            "rank_unit": "distinct_file",
            "per_query": [
                {
                    "task_id": task["task_id"],
                    "status": "success",
                    "answerable": task["answerable"],
                    "eligible": task["task_id"] != task_id,
                    **({"reason": "unjudged_ranked_file"} if task["task_id"] == task_id else {}),
                    "file_recall_at_10": "not_applicable" if task["task_id"] == task_id else 1.0,
                    "file_hit_at_10": "not_applicable" if task["task_id"] == task_id else True,
                    "file_ndcg_at_10": "not_applicable" if task["task_id"] == task_id else 1.0,
                    "no_gold_empty_at_10": "not_applicable",
                }
                for task in suite["tasks"]
            ],
        }
    summary = {
        "status": "diagnostic_unqualified",
        "rank_unit_equivalence": "equivalent_distinct_file_units",
        "metric": "gold_file_recall_in_native_top_10",
        "file_universe_digest": suite["file_universe_digest"],
        "query_pack_sha256": digest(canonical(pack)),
        "products": {name: products[name] for name in capture.owner.PRODUCTS},
        "pair": {
            "routes": {
                name: products[name] for name in products if name not in capture.owner.PRODUCTS
            }
        },
    }
    return suite, pack, summary, task_id


@pytest.mark.parametrize("product", capture.FILE_PRODUCTS)
@pytest.mark.parametrize(
    "change",
    [
        {"status": "invented"},
        {"status": None},
        {"eligible": None},
        {"eligible": 1},
        {"answerable": False},
        {"file_hit_at_10": False},
        {"file_ndcg_at_10": float("inf")},
    ],
)
def test_file_payload_rejects_unproved_or_inconsistent_scored_observations(
    tmp_path, product, change
):
    suite, pack, summary, _task_id = _file_payload_fixture(tmp_path)
    products = {**summary["products"], **summary["pair"]["routes"]}
    products[product]["per_query"][1].update(change)
    with pytest.raises(ValueError):
        capture.payloads(summary, suite, pack)


@pytest.mark.parametrize("field", ["status", "eligible", "answerable"])
def test_file_payload_requires_explicit_observation_evidence(tmp_path, field):
    suite, pack, summary, _task_id = _file_payload_fixture(tmp_path)
    summary["products"]["cs"]["per_query"][1].pop(field)
    with pytest.raises(ValueError):
        capture.payloads(summary, suite, pack)


@pytest.mark.parametrize("product", ["cs", "quanta_lexical"])
def test_lexical_payload_rejects_shadowed_product_ownership(tmp_path, product):
    suite, pack, summary, _task_id = _file_payload_fixture(tmp_path)
    if product == "cs":
        summary["pair"]["routes"][product] = summary["products"][product]
    else:
        summary["products"][product] = summary["pair"]["routes"][product]
    with pytest.raises(ValueError, match="product inventory"):
        capture.payloads(summary, suite, pack)


@pytest.mark.parametrize("answerable", [True, False])
def test_unjudged_file_results_remain_unavailable_for_every_product(tmp_path, answerable):
    suite, pack, summary, task_id = _file_payload_fixture(tmp_path, answerable)
    for payload in capture.payloads(summary, suite, pack).values():
        assert payload["rows"][0] == {
            "query_id": task_id,
            "metric": "gold_file_recall_in_top_10_distinct_files"
            if answerable
            else "no_gold_empty_at_10",
            "unit": "ratio",
            "value": None,
            "state": "unjudged",
        }
        assert payload["unjudged"] == 1
        assert payload["judgments"] == "pooled"


@pytest.mark.parametrize(
    "change",
    [
        {"no_gold_empty_at_10": True},
        {"candidates": 0},
        {"paths": []},
        {"paths": [], "candidates": 0, "no_gold_empty_at_10": True},
    ],
)
def test_current_no_answer_score_matches_the_same_window_in_both_outputs(tmp_path, change):
    suite, pack, summary, task_id = _file_payload_fixture(tmp_path, answerable=False)
    routes = summary["pair"]["routes"]
    for route in routes.values():
        row = route["per_query"][0]
        row.pop("reason")
        row.update(
            status="capped",
            paths=["returned.rs"],
            candidates=1,
            eligible=True,
            no_gold_empty_at_10=False,
        )
    for product in summary["products"].values():
        row = product["per_query"][0]
        row.pop("reason")
        row.update(eligible=True, no_gold_empty_at_10=True)
    products = {**summary["products"], **routes}
    requested = {task["task_id"] for task in pack["tasks"]}
    validity = capture.owner.comparison_validity(requested, products, "code_search_file")
    assert validity["status"] == "VERIFIED_DIAGNOSTIC"
    assert capture.owner.common_product_metrics(routes["quanta_lexical"], requested)[
        "no_gold_empty_rate_at_10"
    ] == 0.0
    measured = capture.payloads(summary, suite, pack)["quanta_lexical"]["rows"][0]
    assert measured["query_id"] == task_id
    assert measured["state"] == "no_answer" and measured["value"] == 0.0
    routes["quanta_lexical"]["per_query"][0].update(change)
    validity = capture.owner.comparison_validity(requested, products, "code_search_file")
    assert validity["status"] == "BLOCKED"
    assert task_id not in validity["common_eligible_task_ids"]
    with pytest.raises(ValueError, match="no-answer score differs from returned file evidence"):
        capture.payloads(summary, suite, pack)


def test_ineligible_file_result_requires_its_actual_exclusion_reason(tmp_path):
    suite, pack, summary, _task_id = _file_payload_fixture(tmp_path)
    summary["products"]["cs"]["per_query"][0].pop("reason")
    with pytest.raises(ValueError, match="exclusion reason"):
        capture.payloads(summary, suite, pack)


@pytest.mark.parametrize("status", ["timeout", "error", "unavailable", "unsupported"])
@pytest.mark.parametrize("answerable", [True, False])
def test_failed_file_result_preserves_missing_value_and_intended_metric(
    tmp_path, status, answerable
):
    suite, pack, summary, task_id = _file_payload_fixture(tmp_path, answerable)
    products = {**summary["products"], **summary["pair"]["routes"]}
    for product in products.values():
        product["per_query"][0]["status"] = status
    for payload in capture.payloads(summary, suite, pack).values():
        assert payload["rows"][0] == {
            "query_id": task_id,
            "metric": "gold_file_recall_in_top_10_distinct_files"
            if answerable
            else "no_gold_empty_at_10",
            "unit": "ratio",
            "value": None,
            "state": "timeout" if status == "timeout" else "unsupported",
        }
        assert payload["unjudged"] == 0


@pytest.mark.parametrize(
    "policy,expected",
    [("source_oracle_complete_v1", "mechanically_labeled"), ("complete_ranked_pool_v1", "pooled")],
)
def test_file_payload_labels_follow_source_authority_and_native_adapter(tmp_path, policy, expected):
    suite, pack, summary, _task_id = _file_payload_fixture(tmp_path)
    for task in suite["tasks"]:
        task["judgment_policy"] = policy
    pack["suite_commitment_sha256"] = digest(canonical(suite))
    for name, payload in capture.payloads(summary, suite, pack).items():
        assert payload["judgments"] == expected
        assert payload["lane"] == (
            "native_default" if name in capture.owner.PRODUCTS else "controlled_mechanism"
        )
