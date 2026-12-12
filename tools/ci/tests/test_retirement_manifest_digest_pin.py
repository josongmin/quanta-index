"""The roster reports only evidence that still matches its reuse validation."""

from __future__ import annotations

import hashlib
import json
from types import SimpleNamespace

import pytest

from tools.ci import retirement_nextest


@pytest.fixture
def reusable_manifest(tmp_path, monkeypatch):
    checkout = tmp_path / "source"
    checkout.mkdir()
    evidence = tmp_path / "evidence"
    evidence.mkdir()
    run_id = "11111111-1111-1111-1111-111111111111"
    event = "quanta-index-lexical::replacement$case"
    selection = {
        "package": "quanta-index-lexical",
        "test_targets": ["replacement"],
        "expected_events": [event],
        "lane": "proof-lane",
    }
    inventory = evidence / f"{run_id}-inventory.json"
    inventory.write_bytes(b"{}")
    inventory_digest = hashlib.sha256(inventory.read_bytes()).hexdigest()
    terminal = evidence / f"{run_id}-nextest.jsonl"
    terminal.write_bytes(b"{}\n")
    terminal_digest = hashlib.sha256(terminal.read_bytes()).hexdigest()
    manifest = evidence / f"{run_id}-source-manifest.json"
    manifest.write_text(
        json.dumps(
            {
                "source_tree_sha256": "frozen-tree",
                "execution": {"selection": selection},
                "inventory_sha256": inventory_digest,
                "events_sha256": terminal_digest,
            }
        ),
        encoding="utf-8",
    )
    monkeypatch.setattr(retirement_nextest, "_require_frozen_checkout", lambda *_: None)
    monkeypatch.setattr(retirement_nextest, "release_tree_sha256", lambda *_: "frozen-tree")
    monkeypatch.setattr(
        retirement_nextest,
        "release_capture_batches",
        lambda *_: [{key: value for key, value in selection.items() if key != "lane"}],
    )
    monkeypatch.setattr(retirement_nextest, "parse_nextest_inventory", lambda *_: None)
    monkeypatch.setattr(
        retirement_nextest,
        "parse_nextest",
        lambda *_: SimpleNamespace(sha256=terminal_digest, passed_names={event}),
    )
    return checkout, evidence, manifest


@pytest.mark.parametrize("explicit_digest_sink", [False, True])
@pytest.mark.parametrize("same_bytes", [False, True])
def test_roster_rejects_reused_manifest_replaced_after_validation(
    reusable_manifest, monkeypatch, explicit_digest_sink, same_bytes
):
    checkout, evidence, manifest = reusable_manifest

    def replace_after_validation(*_args, **_kwargs):
        if same_bytes:
            original = manifest.rename(manifest.with_suffix(".validated"))
            manifest.write_bytes(original.read_bytes())
        else:
            manifest.write_bytes(b"replaced after validation")

    monkeypatch.setattr(retirement_nextest, "check_frozen_inputs", replace_after_validation)
    options = {"_manifest_digests": {}} if explicit_digest_sink else {}
    with pytest.raises(ValueError, match="manifest changed after validated capture"):
        list(
            retirement_nextest.capture_release_roster(
                checkout, "a" * 40, evidence, lane="proof-lane", **options
            )
        )


def test_roster_refuses_replaced_evidence_directory_during_reuse(reusable_manifest, monkeypatch):
    checkout, evidence, manifest = reusable_manifest
    original_bytes = manifest.read_bytes()
    entered = []

    def replace_directory(*_args, capture_evidence, **_kwargs):
        entered.append(True)
        original = evidence.rename(evidence.with_name("held-evidence"))
        evidence.mkdir()
        (evidence / manifest.name).write_bytes((original / manifest.name).read_bytes())
        capture_evidence(evidence / manifest.name)

    monkeypatch.setattr(retirement_nextest, "check_frozen_inputs", replace_directory)
    with pytest.raises(ValueError, match="root changed before descriptor consumption"):
        list(
            retirement_nextest.capture_release_roster(
                checkout, "a" * 40, evidence, lane="proof-lane"
            )
        )
    assert entered == [True]
    assert manifest.read_bytes() == original_bytes
    assert (evidence.with_name("held-evidence") / manifest.name).read_bytes() == original_bytes


@pytest.mark.parametrize("input_kind", ["inventory", "events", "cargo", "executable"])
def test_roster_refuses_reused_inputs_replaced_before_yield(
    reusable_manifest, monkeypatch, input_kind
):
    checkout, evidence, manifest = reusable_manifest
    run_id = manifest.name.removesuffix("-source-manifest.json")
    cargo = evidence / f"{run_id}-cargo.json"
    cargo.write_bytes(b"{}")
    executable = evidence / f"{run_id}-target" / "fixture-executable"
    executable.parent.mkdir()
    executable.write_bytes(b"executable input")
    path = {
        "inventory": evidence / f"{run_id}-inventory.json",
        "events": evidence / f"{run_id}-nextest.jsonl",
        "cargo": cargo,
        "executable": executable,
    }[input_kind]

    def check_inputs(*_args, capture_evidence, executable_digest):
        assert capture_evidence(cargo).read_control() == b"{}"
        assert executable_digest(executable) == hashlib.sha256(executable.read_bytes()).hexdigest()

    monkeypatch.setattr(retirement_nextest, "check_frozen_inputs", check_inputs)
    validate_reuse = retirement_nextest._reusable_captures
    held = path.with_suffix(".validated")

    def replace_after_reuse(*args):
        batches = validate_reuse(*args)
        path.rename(held)
        path.write_bytes(held.read_bytes())
        return batches

    monkeypatch.setattr(retirement_nextest, "_reusable_captures", replace_after_reuse)
    digests = {}
    with pytest.raises(ValueError, match="retirement reuse input changed before yield"):
        list(
            retirement_nextest.capture_release_roster(
                checkout, "a" * 40, evidence, lane="proof-lane", _manifest_digests=digests
            )
        )
    assert digests == {}
    assert path.read_bytes() == held.read_bytes()
    assert path.stat().st_ino != held.stat().st_ino


def test_roster_rechecks_frozen_checkout_before_reusing_batch(reusable_manifest, monkeypatch):
    checkout, evidence, _ = reusable_manifest
    monkeypatch.setattr(retirement_nextest, "check_frozen_inputs", lambda *_args, **_kwargs: None)
    checked = []

    def check_frozen_checkout(root, revision):
        checked.append((root, revision))
        if len(checked) > 1:
            raise ValueError("fixture checkout changed after reuse validation")

    monkeypatch.setattr(retirement_nextest, "_require_frozen_checkout", check_frozen_checkout)
    digests = {}
    with pytest.raises(ValueError, match="checkout changed after reuse validation"):
        list(
            retirement_nextest.capture_release_roster(
                checkout, "a" * 40, evidence, lane="proof-lane", _manifest_digests=digests
            )
        )
    assert checked == [(checkout, "a" * 40)] * 2
    assert digests == {}


@pytest.mark.parametrize("changed", [None, "manifest", "events"])
def test_roster_rechecks_reused_evidence_after_yield(reusable_manifest, monkeypatch, changed):
    checkout, evidence, manifest = reusable_manifest
    monkeypatch.setattr(retirement_nextest, "check_frozen_inputs", lambda *_args, **_kwargs: None)
    original = retirement_nextest.RawFile.capture(manifest).sha256
    digests = {}
    capture = retirement_nextest.capture_release_roster(
        checkout, "a" * 40, evidence, lane="proof-lane", _manifest_digests=digests
    )
    assert next(capture) == manifest
    if changed is None:
        assert list(capture) == []
    else:
        path = (
            manifest
            if changed == "manifest"
            else manifest.with_name(manifest.name.replace("source-manifest.json", "nextest.jsonl"))
        )
        held = path.rename(path.with_suffix(".validated"))
        path.write_bytes(held.read_bytes())
        foreign = path.stat()
        with pytest.raises(
            ValueError, match="retirement roster evidence changed before completion"
        ):
            list(capture)
        assert path.stat().st_ino == foreign.st_ino
        assert path.read_bytes() == held.read_bytes()
    assert digests[manifest] == original
