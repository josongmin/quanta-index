import fcntl
import hashlib
import json
import os
import stat
from contextlib import contextmanager
from pathlib import Path
from unittest.mock import Mock

import pytest
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

from tools.deployment import launcher
from tools.deployment import native_release_approval as approval

RELEASE_MANIFEST = b'{"schema_version":"quanta-release-bundle-v4"}\n'


@pytest.fixture(autouse=True)
def installed_rotation_file(tmp_path, monkeypatch):
    trust = tmp_path / "installed-trust"
    trust.mkdir()
    path = trust / "rotation.lock"
    path.touch()
    monkeypatch.setattr(approval, "TRUST", trust)
    installed_open = getattr(approval, "_open_installed_file", None)
    if installed_open is None:
        return path

    @contextmanager
    def open_fixture(requested):
        if requested == approval.TRUST / "rotation.lock":
            with path.open("rb") as stream:
                yield stream, os.fstat(stream.fileno())
        else:
            with installed_open(requested) as opened:
                yield opened

    monkeypatch.setattr(approval, "_open_installed_file", open_fixture)
    return path


def sha(data):
    return hashlib.sha256(data).hexdigest()


def patch_installed_reads(monkeypatch, read):
    @contextmanager
    def hold(path, limit):
        original = read(path, limit)

        def require_current():
            if read(path, limit) != original:
                raise ValueError(f"Native release approval installed file changed: {path}")

        yield original, require_current

    monkeypatch.setattr(approval, "_hold_installed_bytes", hold)


@pytest.mark.parametrize("change", ["none", "same-size", "replacement"])
def test_installed_file_read_binds_the_named_file_version(tmp_path, monkeypatch, change):
    path = tmp_path / "installed-record"
    original = b"installed"
    replacement = b"different"
    path.write_bytes(original)
    opened = path.stat()

    @contextmanager
    def open_fixture(requested):
        assert requested == path
        with requested.open("rb") as stream:

            class ReplaceAfterRead:
                def fileno(self):
                    return stream.fileno()

                def read(self, count):
                    raw = stream.read(count)
                    if change == "same-size":
                        path.write_bytes(replacement)
                        os.utime(path, ns=(opened.st_atime_ns, opened.st_mtime_ns - 1_000_000_000))
                    elif change == "replacement":
                        new = path.with_suffix(".new")
                        new.write_bytes(original)
                        new.replace(path)
                    return raw

            yield ReplaceAfterRead(), os.fstat(stream.fileno())

    monkeypatch.setattr(approval, "_open_installed_file", open_fixture)
    if change == "none":
        with approval._hold_installed_bytes(path, len(original)) as (data, require_current):
            assert data == original
            require_current()
    else:
        with (
            pytest.raises(ValueError, match="installed file changed"),
            approval._hold_installed_bytes(path, len(original)),
        ):
            pytest.fail("changed installed file was admitted")
        assert path.read_bytes() == (replacement if change == "same-size" else original)
        assert os.path.samestat(opened, path.stat()) == (change == "same-size")


def ag5_active_record(root, manifest_sha, *, generation=1, changes=None):
    payload = {
        "generation": generation,
        "install_root": str(root),
        "active_manifest_sha256": manifest_sha,
    }
    if changes is not None:
        payload.update(changes)
    return json.dumps({"payload": payload}).encode()


def signed_product_active(
    key,
    root,
    manifest_sha,
    *,
    generation=1,
    role_digests=None,
    native_recovery=None,
    native_facts_publication=None,
    domain=None,
):
    payload = {
        "schema_version": (
            "semantica-installed-product-active/v3"
            if native_facts_publication is not None
            else "semantica-installed-product-active/v2"
            if native_recovery is not None
            else "semantica-installed-product-active/v1"
        ),
        "install_root": str(root),
        "generation": generation,
        "ag5_active_record_sha256": sha(
            ag5_active_record(root, manifest_sha, generation=generation)
        ),
        "release_manifest_sha256": manifest_sha,
        "cli_sha256": "b" * 64,
        "server_sha256": "c" * 64,
        "sql_rulepack_worker_sha256": "d" * 64,
        "parser_native_worker_sha256": "e" * 64,
    }
    if role_digests is not None:
        payload.update(role_digests)
    if native_recovery is not None:
        payload["native_recovery"] = native_recovery
    if native_facts_publication is not None:
        payload["native_facts_publication"] = native_facts_publication
    canonical = json.dumps(payload, sort_keys=True, separators=(",", ":")).encode("ascii")
    if domain is None:
        domain = (
            b"semantica.installed-product-active.v3\n"
            if native_facts_publication is not None
            else b"semantica.installed-product-active.v2\n"
            if native_recovery is not None
            else b"semantica.installed-product-active.v1\n"
        )
    signature = key.sign(domain + canonical).hex()
    return (
        json.dumps(
            {"payload": payload, "signature_hex": signature},
            sort_keys=True,
            separators=(",", ":"),
        ).encode("ascii")
        + b"\n"
    )


def native_recovery_fixture(selected, root):
    return {
        "analysis_family": "taint_rows_ifds",
        "repository_root": str(root / "repository"),
        "q_image_sha256": selected.binary_sha256,
        "q_config_sha256": selected.native_config_sha256,
    }


def native_facts_publication_fixture(selected, root):
    return {
        "repository_root": str(root / "repository"),
        "q_image_sha256": selected.binary_sha256,
        "q_config_sha256": selected.native_config_sha256,
    }


def test_f_accepts_signed_v3_native_facts_publication(tmp_path):
    selected, _ = selection_fixture(tmp_path.resolve())
    key = Ed25519PrivateKey.generate()
    facts = native_facts_publication_fixture(selected, tmp_path.resolve())
    active = signed_product_active(key, tmp_path, "f" * 64, native_facts_publication=facts)
    verified = approval.verify_installed_product_generation(
        active,
        key.public_key().public_bytes_raw(),
    )
    assert verified["schema_version"] == "semantica-installed-product-active/v3"
    assert verified["native_facts_publication"] == facts
    assert "native_recovery" not in verified


def test_f_rejects_v3_wrong_domain_and_native_facts_publication_fields(tmp_path):
    selected, _ = selection_fixture(tmp_path.resolve())
    key = Ed25519PrivateKey.generate()
    public = key.public_key().public_bytes_raw()
    facts = native_facts_publication_fixture(selected, tmp_path.resolve())
    wrong_domain = signed_product_active(
        key,
        tmp_path,
        "f" * 64,
        native_facts_publication=facts,
        domain=b"semantica.installed-product-active.v2\n",
    )
    with pytest.raises(ValueError, match="signature differs"):
        approval.verify_installed_product_generation(wrong_domain, public)
    for changed in (
        {**facts, "repository_root": "/srv//repo"},
        {**facts, "repository_root": "/srv/repo/../other"},
        {**facts, "repository_root": "/"},
        {**facts, "q_image_sha256": "0" * 64},
        {**facts, "q_config_sha256": "A" * 64},
        {**facts, "analysis_family": "facts_graph_view"},
        {field: value for field, value in facts.items() if field != "q_config_sha256"},
    ):
        active = signed_product_active(key, tmp_path, "f" * 64, native_facts_publication=changed)
        with pytest.raises(ValueError, match="payload differs"):
            approval.verify_installed_product_generation(active, public)
    mixed = signed_product_active(
        key,
        tmp_path,
        "f" * 64,
        native_recovery=native_recovery_fixture(selected, tmp_path.resolve()),
        native_facts_publication=facts,
    )
    with pytest.raises(ValueError, match="payload differs"):
        approval.verify_installed_product_generation(mixed, public)


def test_f_accepts_signed_v2_native_recovery_and_preserves_v1(tmp_path):
    selected, _ = selection_fixture(tmp_path.resolve())
    key = Ed25519PrivateKey.generate()
    manifest_sha = "f" * 64
    v1 = signed_product_active(key, tmp_path, manifest_sha)
    assert "native_recovery" not in approval.verify_installed_product_generation(
        v1,
        key.public_key().public_bytes_raw(),
    )
    recovery = native_recovery_fixture(selected, tmp_path.resolve())
    v2 = signed_product_active(key, tmp_path, manifest_sha, native_recovery=recovery)
    assert (
        approval.verify_installed_product_generation(
            v2,
            key.public_key().public_bytes_raw(),
        )["native_recovery"]
        == recovery
    )


@pytest.mark.parametrize("generation", [0, 2**64 - 1], ids=["genesis", "u64-max"])
def test_f_accepts_rust_generation_boundaries(tmp_path, generation):
    key = Ed25519PrivateKey.generate()
    active = signed_product_active(key, tmp_path, "f" * 64, generation=generation)
    verified = approval.verify_installed_product_generation(
        active, key.public_key().public_bytes_raw()
    )
    assert verified["generation"] == generation


def test_f_rejects_generation_outside_rust_u64(tmp_path):
    key = Ed25519PrivateKey.generate()
    active = signed_product_active(key, tmp_path, "f" * 64, generation=2**64)
    with pytest.raises(ValueError, match="installed Product generation payload differs"):
        approval.verify_installed_product_generation(active, key.public_key().public_bytes_raw())


def test_f_rejects_v2_wrong_domain_schema_and_native_recovery_fields(tmp_path):
    selected, _ = selection_fixture(tmp_path.resolve())
    key = Ed25519PrivateKey.generate()
    public = key.public_key().public_bytes_raw()
    recovery = native_recovery_fixture(selected, tmp_path.resolve())
    wrong_domain = signed_product_active(
        key,
        tmp_path,
        "f" * 64,
        native_recovery=recovery,
        domain=b"semantica.installed-product-active.v1\n",
    )
    with pytest.raises(ValueError, match="signature differs"):
        approval.verify_installed_product_generation(wrong_domain, public)
    wrong_schema = signed_product_active(
        key,
        tmp_path,
        "f" * 64,
        native_recovery=recovery,
        role_digests={"schema_version": "semantica-installed-product-active/v3"},
    )
    with pytest.raises(ValueError, match="payload differs"):
        approval.verify_installed_product_generation(wrong_schema, public)
    for changed in (
        {**recovery, "analysis_family": "facts_graph_view"},
        {**recovery, "repository_root": "/srv//repo"},
        {**recovery, "repository_root": "/srv/repo/../other"},
        {**recovery, "repository_root": "/"},
        {**recovery, "q_image_sha256": "0" * 64},
        {**recovery, "q_config_sha256": "A" * 64},
        {**recovery, "extra": "forbidden"},
    ):
        active = signed_product_active(key, tmp_path, "f" * 64, native_recovery=changed)
        with pytest.raises(ValueError, match="payload differs"):
            approval.verify_installed_product_generation(active, public)


def selection_fixture(root, *, binary_bytes=b"test Q ELF", retired_policy=False):
    binary, state, config = (root / name for name in ("searchd", "native-state", "native.json"))
    binary.write_bytes(binary_bytes)
    binary.chmod(0o700)
    state.mkdir()
    config.write_text(json.dumps({"version": 1, "state_root": str(state)}))
    config.chmod(0o600)
    identifier = list(range(16))
    receipt_wire = {
        "root_nonce_hex": "a" * 64,
        "manifest_operation": {
            "workspace": dict.fromkeys(("tenant", "collection", "worktree", "slot"), identifier),
            "epoch": 1,
            "producer": identifier,
            "stream": identifier,
            "stream_epoch": 1,
            "sequence": 1,
        },
        "manifest_object_hex": "b" * 64,
        "source_cut_digest_hex": "c" * 64,
        "install_catalog_digest_hex": "d" * 64,
    }
    if retired_policy:
        receipt_wire.update(
            retired_policy_object_hex="e" * 64,
            retired_policy_sha256_hex="f" * 64,
            retired_policy_identity_count=2,
        )
    receipt = launcher.NativeBootReceipt.from_wire(receipt_wire)
    selected = launcher.proposed_native_selection(binary, state, config, {}, receipt)
    selection_path, policy = root / "active.json", root / "policy.json"
    selection_path.write_bytes(launcher._selection_payload(selected))
    selection_path.chmod(0o600)
    policy.write_bytes(b'{"decision":"approved"}')
    request = dict(
        deployment_root=str(root),
        selection_path=str(selection_path),
        selection_sha256=sha(selection_path.read_bytes()),
        decision_policy_path=str(policy),
        decision_policy_sha256=sha(policy.read_bytes()),
    )
    return selected, request


def test_retirement_approval_binds_schema3_policy_and_uses_distinct_domain(tmp_path, monkeypatch):
    selected, request = selection_fixture(tmp_path.resolve(), retired_policy=True)
    assert selected.to_wire()["schema_version"] == 3
    manifest = RELEASE_MANIFEST
    key = Ed25519PrivateKey.generate()
    active = signed_product_active(key, tmp_path, sha(manifest))
    payload = approval.binding(
        selected,
        request["selection_sha256"],
        request["decision_policy_sha256"],
        sha(active),
        sha(manifest),
        selection_path=request["selection_path"],
    )
    assert payload["schema_version"] == approval.RETIREMENT_SCHEMA
    assert payload["selection_path"] == request["selection_path"]
    assert payload["retired_projection_policy"] == {
        "object_hex": "e" * 64,
        "sha256_hex": "f" * 64,
        "identity_count": 2,
    }
    receipt = {"payload": payload, "signature_hex": key.sign(approval.signing_bytes(payload)).hex()}
    installed = {
        "active-generation.json": active,
        "active.json": ag5_active_record(tmp_path, sha(manifest)),
        "deployment-public-key.bin": key.public_key().public_bytes_raw(),
        "release-manifest.json": manifest,
    }
    patch_installed_reads(monkeypatch, lambda path, _limit: installed[path.name])
    approval.verify_installed_approval(
        receipt,
        selected,
        request["selection_sha256"],
        request["decision_policy_sha256"],
        selection_path=request["selection_path"],
    )
    approval_file = tmp_path / "approved-native-q.json"
    canonical = approval._canonical_bytes(receipt)
    approval_file.write_bytes(canonical + b"\n")
    approval_file.chmod(0o600)
    launched = Mock(return_value=0)
    monkeypatch.setattr(launcher, "_run_selected_command", launched)
    with pytest.raises(launcher.SelectionError, match="requires signed release approval"):
        launcher.serve_selection(request["selection_path"])
    assert (
        launcher.serve_selection(
            request["selection_path"],
            approval_path=approval_file,
            decision_policy_path=Path(request["decision_policy_path"]),
        )
        == 0
    )
    launched.assert_called_once()
    assert launched.call_args.kwargs["retirement_approval"] == (
        approval_file,
        Path(request["decision_policy_path"]),
    )
    launched.reset_mock()
    approval_file.write_bytes(canonical + b" \n")
    with pytest.raises(launcher.SelectionError, match="approval encoding differs"):
        launcher.serve_selection(
            request["selection_path"],
            approval_path=approval_file,
            decision_policy_path=Path(request["decision_policy_path"]),
        )
    launched.assert_not_called()

    alias = tmp_path / "approval-alias.json"
    alias.symlink_to(approval_file)
    approval_file.write_bytes(canonical)
    assert (
        launcher.serve_selection(
            request["selection_path"],
            approval_path=alias,
            decision_policy_path=Path(request["decision_policy_path"]),
        )
        == 0
    )
    assert launched.call_args.kwargs["retirement_approval"][0] == approval_file
    with pytest.raises(launcher.SelectionError, match="release approval differs"):
        launcher.serve_selection(
            request["selection_path"],
            approval_path=approval_file,
            decision_policy_path=Path(request["selection_path"]),
        )
    wrong_domain = {
        "payload": payload,
        "signature_hex": key.sign(approval.DOMAIN + approval._canonical_bytes(payload)).hex(),
    }
    with pytest.raises(ValueError, match="signature differs"):
        approval.verify_installed_approval(
            wrong_domain,
            selected,
            request["selection_sha256"],
            request["decision_policy_sha256"],
            selection_path=request["selection_path"],
        )
    for changed in (
        {
            **payload,
            "retired_projection_policy": {
                **payload["retired_projection_policy"],
                "identity_count": 1,
            },
        },
        {**payload, "schema_version": approval.SCHEMA},
    ):
        with pytest.raises(ValueError, match="differs from the selected installation"):
            approval.verify_installed_approval(
                {"payload": changed, "signature_hex": receipt["signature_hex"]},
                selected,
                request["selection_sha256"],
                request["decision_policy_sha256"],
                selection_path=request["selection_path"],
            )
    with pytest.raises(ValueError, match="selection path differs"):
        approval.verify_installed_approval(
            receipt,
            selected,
            request["selection_sha256"],
            request["decision_policy_sha256"],
            selection_path=tmp_path / "missing-selection.json",
        )

    unicode_root = tmp_path / "경로"
    unicode_root.mkdir()
    _, unicode_request = selection_fixture(unicode_root.resolve(), retired_policy=True)
    signer = Mock()
    with pytest.raises(ValueError, match="requires ASCII fields"):
        approval.approve_selected_install(
            unicode_request,
            q_sha256=selected.binary_sha256,
            active_sha256=sha(active),
            manifest_sha256=sha(manifest),
            sign=signer,
            launcher=launcher,
        )
    signer.assert_not_called()


def test_retired_serve_child_inherits_exact_deployment_lock_and_locators(tmp_path, monkeypatch):
    import sys

    output = tmp_path / "child-observed.json"
    program = (
        f"#!{sys.executable}\n"
        "import fcntl, json, os, sys\n"
        "from pathlib import Path\n"
        "fd = int(os.environ['QUANTA_NATIVE_DEPLOYMENT_LOCK_FD_V2'])\n"
        "selection = Path(sys.argv[0]).parent / 'active.json'\n"
        "named = selection.parent / '.quanta-index-deployment.lock'\n"
        "assert os.path.samestat(os.fstat(fd), named.stat())\n"
        "assert fcntl.fcntl(fd, fcntl.F_GETFL) & os.O_ACCMODE == os.O_RDONLY\n"
        "if sys.platform == 'linux':\n"
        "    lines = Path(f'/proc/self/fdinfo/{fd}').read_text().splitlines()\n"
        "    assert any(line.startswith('lock:') and line.split()[2:5] == "
        "['FLOCK', 'ADVISORY', 'WRITE'] for line in lines)\n"
        f"Path({str(output)!r}).write_text(json.dumps({{'approval': os.environ['QUANTA_NATIVE_RETIREMENT_APPROVAL_PATH_V2'], 'policy': os.environ['QUANTA_NATIVE_RETIREMENT_DECISION_POLICY_PATH_V2']}}))\n"
    )
    _selected, request = selection_fixture(
        tmp_path.resolve(),
        binary_bytes=program.encode(),
        retired_policy=True,
    )
    approval_file = tmp_path / "approved-native-q.json"
    approval_file.write_text('{"payload":{},"signature_hex":"00"}')
    approval_file.chmod(0o600)
    monkeypatch.setattr(approval, "verify_installed_approval", lambda *_args, **_kwargs: None)
    assert (
        launcher.serve_selection(
            request["selection_path"],
            approval_path=approval_file,
            decision_policy_path=Path(request["decision_policy_path"]),
        )
        == 0
    )
    assert json.loads(output.read_text()) == {
        "approval": str(approval_file),
        "policy": request["decision_policy_path"],
    }


@pytest.mark.parametrize("change_policy", [False, True], ids=["fsync-failure", "policy-drift"])
def test_retirement_approval_publishes_canonical_receipt_and_replays_exactly(
    tmp_path, monkeypatch, change_policy
):
    selected, request = selection_fixture(tmp_path.resolve(), retired_policy=True)
    manifest = RELEASE_MANIFEST
    key = Ed25519PrivateKey.generate()
    active = signed_product_active(key, tmp_path, sha(manifest))
    installed = {
        "active-generation.json": active,
        "active.json": ag5_active_record(tmp_path, sha(manifest)),
        "deployment-public-key.bin": key.public_key().public_bytes_raw(),
        "release-manifest.json": manifest,
    }
    patch_installed_reads(monkeypatch, lambda path, _limit: installed[path.name])
    monkeypatch.setattr(launcher, "_run_selected_command", Mock(return_value=0))
    target = tmp_path / "approved-native-q.json"
    call = dict(
        q_sha256=selected.binary_sha256,
        active_sha256=sha(active),
        manifest_sha256=sha(manifest),
        sign=key.sign,
        launcher=launcher,
        receipt_path=target,
    )
    original = launcher._publish_control_file_locked
    selection_path = Path(request["selection_path"])
    nested_selection = tmp_path / "other-deployment" / selection_path.name
    nested_selection.parent.mkdir()
    nested_selection.write_bytes(selection_path.read_bytes())
    nested_selection.chmod(0o600)
    unexpected_signer = Mock()
    with pytest.raises(ValueError, match="must share the selection lock"):
        approval.approve_selected_install(
            {**request, "selection_path": str(nested_selection)},
            **{**call, "sign": unexpected_signer},
        )
    unexpected_signer.assert_not_called()
    assert not target.exists()

    policy = Path(request["decision_policy_path"])
    policy_bytes = policy.read_bytes()

    def fail_before_rename(*args, **kwargs):
        def fault(point):
            if point == "after_file_fsync":
                if change_policy:
                    policy.write_bytes(policy_bytes + b"\n")
                else:
                    raise RuntimeError("injected pre-rename failure")

        return original(*args, fault_hook=fault, **kwargs)

    monkeypatch.setattr(launcher, "_publish_control_file_locked", fail_before_rename)
    expected_error = "decision policy changed" if change_policy else "injected pre-rename failure"
    with pytest.raises(launcher.SelectionError, match=expected_error):
        approval.approve_selected_install(request, **call)
    assert not target.exists()
    assert not list(tmp_path.glob(".approved-native-q.json.tmp-*"))
    policy.write_bytes(policy_bytes)

    def drift_after_publication(*args, **kwargs):
        def fault(point):
            if point == "after_directory_fsync":
                policy.write_bytes(policy_bytes + b"\n")

        return original(*args, fault_hook=fault, **kwargs)

    monkeypatch.setattr(launcher, "_publish_control_file_locked", drift_after_publication)
    with pytest.raises(launcher.PersistenceUncertain, match="reconcile the retained receipt"):
        approval.approve_selected_install(request, **call)
    exact = target.read_bytes()
    assert not list(tmp_path.glob(".approved-native-q.json.tmp-*"))
    policy.write_bytes(policy_bytes)
    monkeypatch.setattr(launcher, "_publish_control_file_locked", original)

    unavailable_signer = Mock(side_effect=RuntimeError("signer disconnected after publication"))
    retry = {**call, "sign": unavailable_signer}
    issued = approval.approve_selected_install(request, **retry)
    assert exact == approval._canonical_bytes(issued) + b"\n"
    reconcile = launcher._reconcile_retained_publication

    def drift_after_reconciliation(*args, **kwargs):
        result = reconcile(*args, **kwargs)
        policy.write_bytes(policy_bytes + b"\n")
        return result

    monkeypatch.setattr(launcher, "_reconcile_retained_publication", drift_after_reconciliation)
    with pytest.raises(launcher.PersistenceUncertain, match="reconcile the retained receipt"):
        approval.approve_selected_install(request, **retry)
    assert target.read_bytes() == exact
    policy.write_bytes(policy_bytes)
    monkeypatch.setattr(launcher, "_reconcile_retained_publication", reconcile)
    assert approval.approve_selected_install(request, **retry) == issued
    assert target.read_bytes() == exact
    with pytest.raises(ValueError, match="deployment-root file"):
        approval.approve_selected_install(
            request,
            **{**call, "receipt_path": tmp_path.parent / "foreign.json"},
        )
    target.write_bytes(exact + b" ")
    with pytest.raises(launcher.PersistenceUncertain, match="retained control file"):
        approval.approve_selected_install(request, **retry)
    assert target.read_bytes() == exact + b" "
    target.write_bytes(b"foreign")
    with pytest.raises(launcher.PersistenceUncertain, match="retained control file"):
        approval.approve_selected_install(request, **retry)
    with pytest.raises(launcher.SelectionError, match="Native release approval JSON differs"):
        launcher.serve_selection(
            Path(request["selection_path"]), approval_path=target, decision_policy_path=policy
        )
    assert target.read_bytes() == b"foreign"
    nested = b'{"payload":' + b"[" * 3000 + b"null" + b"]" * 3000 + b"}"
    assert len(nested) <= launcher.MAX_NATIVE_RECEIPT_BYTES
    target.write_bytes(nested)
    with pytest.raises(launcher.PersistenceUncertain, match="retained control file"):
        approval.approve_selected_install(request, **retry)
    # The Python recursion limit can reject the bytes during parsing or encoding.
    # If both succeed, the missing signature still invalidates the envelope.
    with pytest.raises(
        launcher.SelectionError,
        match=(
            r"Native release approval (?:JSON differs:|differs: Native release approval "
            r"envelope (?:differs|is nested too deeply))"
        ),
    ):
        launcher.serve_selection(
            Path(request["selection_path"]), approval_path=target, decision_policy_path=policy
        )
    assert target.read_bytes() == nested

    target.write_bytes(exact)
    installed["active-generation.json"] = nested
    generation_error = r"installed Product generation (?:JSON differs|signature envelope differs)"
    with pytest.raises(ValueError, match=generation_error):
        approval.approve_selected_install(request, **retry)
    with pytest.raises(launcher.SelectionError, match=generation_error):
        launcher.serve_selection(
            Path(request["selection_path"]), approval_path=target, decision_policy_path=policy
        )
    assert target.read_bytes() == exact
    unavailable_signer.assert_not_called()


@pytest.mark.parametrize("publish", [False, True], ids=["return-only", "publish"])
@pytest.mark.parametrize(
    "ag5_record,change_during",
    (
        pytest.param(None, None, id="missing"),
        pytest.param(b"different AG5 active record", None, id="changed"),
        pytest.param(None, "boot", id="changed-during-boot"),
        pytest.param(None, "signing", id="changed-during-signing"),
    ),
)
def test_retirement_approval_does_not_publish_without_matching_ag5_record(
    tmp_path, monkeypatch, ag5_record, change_during, publish
):
    root = tmp_path.resolve()
    selected, request = selection_fixture(root, retired_policy=True)
    manifest = RELEASE_MANIFEST
    key = Ed25519PrivateKey.generate()
    active = signed_product_active(key, root, sha(manifest))
    ag5_path = root / "records/active.json"
    if change_during is not None:
        ag5_record = ag5_active_record(root, sha(manifest))
    installed = {
        "active-generation.json": active,
        "deployment-public-key.bin": key.public_key().public_bytes_raw(),
        "release-manifest.json": manifest,
    }

    def read_installed(path, _limit):
        if path.name == "active.json":
            assert path == ag5_path
            if ag5_record is None:
                raise FileNotFoundError(path)
            return ag5_record
        return installed[path.name]

    patch_installed_reads(monkeypatch, read_installed)

    def observe_boot(*_args, **_kwargs):
        nonlocal ag5_record
        if change_during == "boot":
            ag5_record = b"different AG5 active record"
        return 0

    def change_ag5_and_sign(message):
        nonlocal ag5_record
        ag5_record = b"different AG5 active record"
        return key.sign(message)

    boot = Mock(side_effect=observe_boot)
    sign = Mock(side_effect=change_ag5_and_sign)
    monkeypatch.setattr(launcher, "_run_selected_command", boot)
    target = root / "approved-native-q.json"
    error = FileNotFoundError if ag5_record is None else ValueError
    if publish and change_during == "signing":
        error = launcher.SelectionError
    if change_during is not None:
        message = "installed file changed: .*records/active.json"
    else:
        message = "records/active.json" if ag5_record is None else "AG5 active record changed"
    with pytest.raises(error, match=message):
        approval.approve_selected_install(
            request,
            q_sha256=selected.binary_sha256,
            active_sha256=sha(active),
            manifest_sha256=sha(manifest),
            sign=sign,
            launcher=launcher,
            receipt_path=target if publish else None,
        )
    assert boot.call_count == int(change_during is not None)
    assert sign.call_count == int(change_during == "signing")
    assert not target.exists()


@pytest.mark.parametrize(
    ("case", "message"),
    [
        ("generation", "AG5 active record differs"),
        ("boolean-generation", "AG5 active record differs"),
        ("root", "AG5 active record differs"),
        ("ag5-manifest", "AG5 active record differs"),
        ("duplicate", "AG5 active record JSON differs"),
        ("manifest-schema", "manifest schema differs"),
        ("manifest-bound", "installed file size differs"),
        ("active-pin", "differs from the selected installation"),
        ("manifest-pin", "differs from the selected installation"),
        ("foreign-q", "differs from installed recovery approval"),
    ],
)
def test_retirement_approval_requires_the_rust_install_contract(
    tmp_path, monkeypatch, case, message
):
    root = tmp_path.resolve()
    selected, request = selection_fixture(root, retired_policy=True)
    manifest = RELEASE_MANIFEST
    if case == "manifest-schema":
        manifest = b'{"schema_version":"quanta-release-bundle-v3"}\n'
    elif case == "manifest-bound":
        manifest = manifest.ljust(256 * 1024 + 1)
    manifest_sha = sha(manifest)
    changes = {
        "generation": {"generation": 2},
        "boolean-generation": {"generation": True},
        "root": {"install_root": str(root / "foreign")},
        "ag5-manifest": {"active_manifest_sha256": "a" * 64},
    }.get(case)
    record = ag5_active_record(root, manifest_sha, changes=changes)
    if case == "duplicate":
        record = record.replace(b'"generation": 1', b'"generation": 1, "generation": 1')
    key = Ed25519PrivateKey.generate()
    recovery = None
    if case == "foreign-q":
        recovery = {**native_recovery_fixture(selected, root), "q_image_sha256": "a" * 64}
    active = signed_product_active(
        key,
        root,
        manifest_sha,
        role_digests={"ag5_active_record_sha256": sha(record)},
        native_recovery=recovery,
    )
    installed = {
        "active-generation.json": active,
        "active.json": record,
        "deployment-public-key.bin": key.public_key().public_bytes_raw(),
        "release-manifest.json": manifest,
    }

    def read_installed(path, limit):
        data = installed[path.name]
        if len(data) > limit:
            raise ValueError("installed file size differs")
        return data

    patch_installed_reads(monkeypatch, read_installed)
    boot = Mock(return_value=0)
    monkeypatch.setattr(launcher, "_run_selected_command", boot)
    target = root / "approved-native-q.json"
    sign = Mock()
    with pytest.raises(ValueError, match=message):
        approval.approve_selected_install(
            request,
            q_sha256=selected.binary_sha256,
            active_sha256="a" * 64 if case == "active-pin" else sha(active),
            manifest_sha256="a" * 64 if case == "manifest-pin" else manifest_sha,
            sign=sign,
            launcher=launcher,
            receipt_path=target,
        )
    sign.assert_not_called()
    boot.assert_not_called()
    assert not target.exists()


@pytest.mark.parametrize("publish", [False, True], ids=["return-only", "publish"])
@pytest.mark.parametrize("rotating", [False, True], ids=["lock-through-issuance", "busy"])
def test_retirement_approval_serializes_with_installed_rotation(
    tmp_path, monkeypatch, installed_rotation_file, rotating, publish
):
    root = tmp_path.resolve()
    selected, request = selection_fixture(root, retired_policy=True)
    manifest_sha = sha(RELEASE_MANIFEST)
    key = Ed25519PrivateKey.generate()
    active = signed_product_active(key, root, manifest_sha)
    installed = {
        "active-generation.json": active,
        "active.json": ag5_active_record(root, manifest_sha),
        "deployment-public-key.bin": key.public_key().public_bytes_raw(),
        "release-manifest.json": RELEASE_MANIFEST,
    }
    patch_installed_reads(monkeypatch, lambda path, _limit: installed[path.name])
    target = root / "approved-native-q.json"
    with installed_rotation_file.open("rb") as installer:

        def boot_with_observer(*_args, **_kwargs):
            with pytest.raises(BlockingIOError):
                fcntl.flock(installer.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
            return 0

        def sign_with_observer(message):
            with pytest.raises(BlockingIOError):
                fcntl.flock(installer.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
            return key.sign(message)

        boot = Mock(side_effect=boot_with_observer)
        sign = Mock(side_effect=sign_with_observer)
        monkeypatch.setattr(launcher, "_run_selected_command", boot)
        call = dict(
            q_sha256=selected.binary_sha256,
            active_sha256=sha(active),
            manifest_sha256=manifest_sha,
            sign=sign,
            launcher=launcher,
            receipt_path=target if publish else None,
        )
        if rotating:
            fcntl.flock(installer.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
            with pytest.raises(ValueError, match="installed rotation is in progress"):
                approval.approve_selected_install(request, **call)
            boot.assert_not_called()
            sign.assert_not_called()
            assert not target.exists()
        else:
            publish_original = launcher._publish_control_file_locked

            def publish_with_observer(*args, **kwargs):
                with pytest.raises(BlockingIOError):
                    fcntl.flock(installer.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
                return publish_original(*args, **kwargs)

            monkeypatch.setattr(launcher, "_publish_control_file_locked", publish_with_observer)
            issued = approval.approve_selected_install(request, **call)
            boot.assert_called_once()
            sign.assert_called_once()
            assert issued["payload"]["schema_version"] == approval.RETIREMENT_SCHEMA
            if publish:
                assert target.read_bytes() == approval._canonical_bytes(issued) + b"\n"
            else:
                assert not target.exists()
            fcntl.flock(installer.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)


@pytest.mark.parametrize("change", ["replacement", "same-inode"])
@pytest.mark.parametrize("change_during", ["boot", "signing", "publication"])
def test_retirement_approval_detects_changed_installed_rotation_lock(
    tmp_path, monkeypatch, installed_rotation_file, change, change_during
):
    root = tmp_path.resolve()
    selected, request = selection_fixture(root, retired_policy=True)
    manifest_sha = sha(RELEASE_MANIFEST)
    key = Ed25519PrivateKey.generate()
    active = signed_product_active(key, root, manifest_sha)
    installed = {
        "active-generation.json": active,
        "active.json": ag5_active_record(root, manifest_sha),
        "deployment-public-key.bin": key.public_key().public_bytes_raw(),
        "release-manifest.json": RELEASE_MANIFEST,
    }
    target = root / "approved-native-q.json"
    publish = launcher._publish_control_file_locked

    def change_lock():
        if change == "replacement":
            replacement = installed_rotation_file.with_suffix(".replacement")
            replacement.touch()
            replacement.replace(installed_rotation_file)
        else:
            before = installed_rotation_file.stat()
            os.utime(
                installed_rotation_file,
                ns=(before.st_atime_ns, before.st_mtime_ns - 1_000_000_000),
            )

    def verify_boot(*_args, **_kwargs):
        if change_during == "boot":
            change_lock()
        return 0

    def sign_message(message):
        if change_during == "signing":
            change_lock()
        return key.sign(message)

    def replace_after_publish(*args, **kwargs):
        publish(*args, **kwargs)
        change_lock()

    patch_installed_reads(monkeypatch, lambda path, _limit: installed[path.name])
    monkeypatch.setattr(launcher, "_run_selected_command", verify_boot)
    if change_during == "publication":
        monkeypatch.setattr(launcher, "_publish_control_file_locked", replace_after_publish)
    sign = Mock(side_effect=sign_message)
    call = dict(
        q_sha256=selected.binary_sha256,
        active_sha256=sha(active),
        manifest_sha256=manifest_sha,
        sign=sign,
        launcher=launcher,
        receipt_path=target,
    )
    if change_during == "publication":
        with pytest.raises(launcher.PersistenceUncertain, match="reconcile the retained receipt"):
            approval.approve_selected_install(request, **call)
        exact = target.read_bytes()
        receipt = approval.approve_selected_install(request, **call)
        assert (
            target.read_bytes()
            == exact
            == approval.canonical_retirement_receipt_bytes(receipt) + b"\n"
        )
    else:
        error = ValueError if change_during == "boot" else launcher.SelectionError
        with pytest.raises(error, match="installed rotation lock changed"):
            approval.approve_selected_install(request, **call)
        assert not target.exists()
    assert sign.call_count == int(change_during != "boot")


@pytest.mark.parametrize("retirement", [False, True], ids=["native-v1", "retirement-v2"])
@pytest.mark.parametrize("boundary", ["bootstrap", "signer"])
def test_approval_keeps_the_deployment_lock_when_returning_a_signature(
    tmp_path, monkeypatch, retirement, boundary
):
    root = tmp_path.resolve()
    selected, request = selection_fixture(root, retired_policy=retirement)
    manifest_sha = sha(RELEASE_MANIFEST)
    key = Ed25519PrivateKey.generate()
    active = signed_product_active(key, root, manifest_sha)
    installed = {
        "active-generation.json": active,
        "active.json": ag5_active_record(root, manifest_sha),
        "deployment-public-key.bin": key.public_key().public_bytes_raw(),
        "release-manifest.json": RELEASE_MANIFEST,
    }
    lock = Path(request["selection_path"]).with_name(launcher.DEPLOYMENT_LOCK_NAME)
    retained = lock.with_suffix(".held")

    def replace_lock():
        lock.rename(retained)
        lock.touch(mode=0o600)

    def boot(*_args, **_kwargs):
        if boundary == "bootstrap":
            replace_lock()
        return 0

    def sign_message(message):
        if boundary == "signer":
            replace_lock()
        return key.sign(message)

    patch_installed_reads(monkeypatch, lambda path, _limit: installed[path.name])
    monkeypatch.setattr(launcher, "_run_selected_command", boot)
    sign = Mock(side_effect=sign_message)
    with pytest.raises(launcher.SelectionError, match="deployment lock changed"):
        approval.approve_selected_install(
            request,
            q_sha256=selected.binary_sha256,
            active_sha256=sha(active),
            manifest_sha256=manifest_sha,
            sign=sign,
            launcher=launcher,
        )
    assert sign.call_count == int(boundary == "signer")
    assert retained.is_file() and not os.path.samestat(retained.stat(), lock.stat())


@pytest.mark.parametrize("change", ["selection_path", "decision_policy_path"])
@pytest.mark.parametrize("boundary", ["bootstrap", "signer"])
def test_approval_refuses_same_bytes_request_replacement_before_return(
    tmp_path, monkeypatch, change, boundary
):
    root = tmp_path.resolve()
    selected, request = selection_fixture(root)
    path = Path(request[change])
    held = path.with_suffix(".held")
    original = path.read_bytes()
    before = path.stat()

    def replace_request_file():
        path.rename(held)
        path.write_bytes(original)
        path.chmod(0o600)

    def boot(*_args, **_kwargs):
        if boundary == "bootstrap":
            replace_request_file()
        return 0

    key = Ed25519PrivateKey.generate()

    def sign_message(message):
        if boundary == "signer":
            replace_request_file()
        return key.sign(message)

    monkeypatch.setattr(launcher, "_run_selected_command", boot)
    sign = Mock(side_effect=sign_message)
    with pytest.raises(ValueError, match="selection or decision policy changed"):
        approval.approve_selected_install(
            request,
            q_sha256=selected.binary_sha256,
            active_sha256="1" * 64,
            manifest_sha256="2" * 64,
            sign=sign,
            launcher=launcher,
        )
    assert sign.call_count == int(boundary == "signer")
    assert os.path.samestat(before, held.stat())
    assert not os.path.samestat(before, path.stat())
    assert path.read_bytes() == held.read_bytes() == original


@pytest.mark.parametrize(
    "retained,change",
    [
        pytest.param(False, "installed", id="published"),
        pytest.param(True, "installed", id="reconciled"),
        pytest.param(False, "selection_path", id="published-selection"),
        pytest.param(True, "selection_path", id="reconciled-selection"),
        pytest.param(False, "decision_policy_path", id="published-policy"),
        pytest.param(True, "decision_policy_path", id="reconciled-policy"),
        pytest.param(False, "receipt-alias", id="published-receipt-alias"),
        pytest.param(True, "receipt-alias", id="reconciled-receipt-alias"),
        pytest.param(False, "receipt-missing", id="published-receipt-missing"),
        pytest.param(True, "receipt-missing", id="reconciled-receipt-missing"),
        pytest.param(False, "receipt-bytes", id="published-receipt-bytes"),
        pytest.param(True, "receipt-bytes", id="reconciled-receipt-bytes"),
    ],
)
def test_retirement_approval_rechecks_current_installation_before_durable_return(
    tmp_path, monkeypatch, retained, change
):
    root = tmp_path.resolve()
    selected, request = selection_fixture(root, retired_policy=True)
    manifest_sha = sha(RELEASE_MANIFEST)
    key = Ed25519PrivateKey.generate()
    active = signed_product_active(key, root, manifest_sha)
    installed = {
        "active-generation.json": active,
        "active.json": ag5_active_record(root, manifest_sha),
        "deployment-public-key.bin": key.public_key().public_bytes_raw(),
        "release-manifest.json": RELEASE_MANIFEST,
    }
    original = installed.copy()
    target = root / "approved-native-q.json"
    sign = Mock(side_effect=key.sign)
    call = dict(
        q_sha256=selected.binary_sha256,
        active_sha256=sha(active),
        manifest_sha256=manifest_sha,
        sign=sign,
        launcher=launcher,
        receipt_path=target,
    )
    patch_installed_reads(monkeypatch, lambda path, _limit: installed[path.name])
    monkeypatch.setattr(launcher, "_run_selected_command", Mock(return_value=0))
    if retained:
        approval.approve_selected_install(request, **call)
    boundary = "_reconcile_retained_publication" if retained else "_publish_control_file_locked"
    durable = getattr(launcher, boundary)
    request_file = Path(request[change]) if change in request else None
    held = request_file.with_suffix(".held") if request_file is not None else None
    held_receipt = target.with_suffix(".held")
    original_receipt = None

    def drift_when_durable(*args, **kwargs):
        nonlocal original_receipt
        result = durable(*args, **kwargs)
        if change == "installed":
            installed["active-generation.json"] = signed_product_active(
                key, root, manifest_sha, generation=2
            )
            installed["active.json"] = ag5_active_record(root, manifest_sha, generation=2)
        elif request_file is not None:
            raw = request_file.read_bytes()
            request_file.rename(held)
            request_file.write_bytes(raw)
            request_file.chmod(0o600)
        else:
            original_receipt = target.read_bytes()
            if change == "receipt-bytes":
                target.write_bytes(b"[" + original_receipt[1:])
            else:
                target.rename(held_receipt)
                if change == "receipt-alias":
                    target.write_bytes(original_receipt)
                    target.chmod(0o600)
        return result

    with monkeypatch.context() as patch:
        patch.setattr(launcher, boundary, drift_when_durable)
        with pytest.raises(
            launcher.PersistenceUncertain, match="reconcile the retained receipt"
        ) as error:
            approval.approve_selected_install(request, **call)
    if original_receipt is not None:
        assert "receipt changed after publication" in str(error.value.__cause__)
        if change == "receipt-bytes":
            assert target.read_bytes() == b"[" + original_receipt[1:]
            target.write_bytes(original_receipt)
        else:
            assert held_receipt.read_bytes() == original_receipt
            if change == "receipt-alias":
                assert target.read_bytes() == original_receipt
                assert not os.path.samestat(held_receipt.stat(), target.stat())
            else:
                assert not target.exists()
            held_receipt.replace(target)
    exact = target.read_bytes()
    installed.update(original)
    if held is not None:
        assert held.read_bytes() == request_file.read_bytes()
        assert not os.path.samestat(held.stat(), request_file.stat())
        held.replace(request_file)
    receipt = approval.approve_selected_install(request, **call)
    assert (
        target.read_bytes() == exact == approval.canonical_retirement_receipt_bytes(receipt) + b"\n"
    )
    sign.assert_called_once()


@pytest.mark.parametrize(
    "boundary,role",
    [
        pytest.param("boot", "ag5", id="boot-ag5"),
        pytest.param("signer", "manifest", id="signer-manifest"),
        pytest.param("published", "active", id="published-active"),
        pytest.param("reconciled", "key", id="reconciled-key"),
        pytest.param("verify", "ag5", id="verify-ag5"),
    ],
)
def test_installed_approval_keeps_the_original_cohort(tmp_path, monkeypatch, boundary, role):
    root = tmp_path.resolve()
    selected, request = selection_fixture(root, retired_policy=True)
    manifest_sha = sha(RELEASE_MANIFEST)
    key = Ed25519PrivateKey.generate()
    active = signed_product_active(key, root, manifest_sha)
    installed = {
        "active": (approval.TRUST / "active-generation.json", active),
        "key": (approval.TRUST / "deployment-public-key.bin", key.public_key().public_bytes_raw()),
        "ag5": (root / "records/active.json", ag5_active_record(root, manifest_sha)),
        "manifest": (
            root / "releases" / manifest_sha / "share/quanta/release-manifest.json",
            RELEASE_MANIFEST,
        ),
    }
    for path, raw in installed.values():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(raw)

    @contextmanager
    def open_fixture(path):
        with path.open("rb") as stream:
            yield stream, os.fstat(stream.fileno())

    monkeypatch.setattr(approval, "_open_installed_file", open_fixture)
    target = root / "approved-native-q.json"
    sign = Mock(side_effect=key.sign)
    boot = Mock(return_value=0)
    monkeypatch.setattr(launcher, "_run_selected_command", boot)
    call = dict(
        q_sha256=selected.binary_sha256,
        active_sha256=sha(active),
        manifest_sha256=manifest_sha,
        sign=sign,
        launcher=launcher,
        receipt_path=target,
    )
    path, raw = installed[role]
    held = path.with_suffix(".held")

    def replace_installed_file():
        path.rename(held)
        path.write_bytes(raw)

    message = f"installed file changed: .*{path.name}"
    with monkeypatch.context() as fault:
        if boundary == "boot":
            boot.side_effect = lambda *_args, **_kwargs: replace_installed_file() or 0
            with pytest.raises(ValueError, match=message):
                approval.approve_selected_install(request, **call)
            sign.assert_not_called()
        elif boundary == "signer":
            sign.side_effect = lambda statement: replace_installed_file() or key.sign(statement)
            with pytest.raises(launcher.SelectionError, match=message):
                approval.approve_selected_install(request, **call)
        elif boundary == "verify":
            receipt = approval.approve_selected_install(request, **call)
            verify_signature = approval._verify_approval_signature

            def replace_after_signature(*args):
                verify_signature(*args)
                replace_installed_file()

            fault.setattr(approval, "_verify_approval_signature", replace_after_signature)
            with pytest.raises(ValueError, match=message):
                approval.verify_installed_approval(
                    receipt,
                    selected,
                    request["selection_sha256"],
                    request["decision_policy_sha256"],
                    selection_path=request["selection_path"],
                )
        else:
            reconciled = boundary == "reconciled"
            if reconciled:
                approval.approve_selected_install(request, **call)
            function = (
                "_reconcile_retained_publication" if reconciled else "_publish_control_file_locked"
            )
            finish = getattr(launcher, function)

            def replace_after_sync(*args, **kwargs):
                result = finish(*args, **kwargs)
                replace_installed_file()
                return result

            fault.setattr(launcher, function, replace_after_sync)
            with pytest.raises(launcher.PersistenceUncertain, match="reconcile") as error:
                approval.approve_selected_install(request, **call)
            assert str(error.value.__cause__).endswith(str(path))

    assert held.read_bytes() == path.read_bytes() == raw
    assert not os.path.samestat(held.stat(), path.stat())
    if boundary in {"published", "reconciled", "verify"}:
        exact = target.read_bytes()
        settled = approval.approve_selected_install(request, **call)
        assert (
            target.read_bytes()
            == exact
            == approval.canonical_retirement_receipt_bytes(settled) + b"\n"
        )
    else:
        assert not target.exists()
    assert sign.call_count == int(boundary != "boot")


def test_d_approves_the_selected_q_and_f_requires_the_same_install(tmp_path, monkeypatch):
    selected, request = selection_fixture(tmp_path.resolve())
    manifest = RELEASE_MANIFEST
    manifest_sha = sha(manifest)
    private_key = Ed25519PrivateKey.generate()
    active = signed_product_active(private_key, tmp_path, manifest_sha)
    boot = Mock()
    monkeypatch.setattr(launcher, "_run_selected_command", boot)
    boot.return_value = 0
    issued = approval.approve_selected_install(
        request,
        q_sha256=selected.binary_sha256,
        active_sha256=sha(active),
        manifest_sha256=manifest_sha,
        sign=private_key.sign,
        launcher=launcher,
    )
    boot.assert_called_once()
    assert boot.call_args.args[:2] == (selected, "verify-native-state")
    assert issued["payload"]["boot_receipt"] == selected.native_boot_receipt.to_wire()
    installed = {
        "active-generation.json": active,
        "active.json": ag5_active_record(tmp_path, sha(manifest)),
        "deployment-public-key.bin": private_key.public_key().public_bytes_raw(),
        "release-manifest.json": manifest,
    }
    patch_installed_reads(monkeypatch, lambda path, _limit: installed[path.name])
    approval.verify_installed_approval(
        issued,
        selected,
        request["selection_sha256"],
        request["decision_policy_sha256"],
    )
    with pytest.raises(ValueError, match="differs from the selected installation"):
        approval.verify_installed_approval(issued, selected, request["selection_sha256"], "0" * 64)
    foreign = {
        **issued,
        "signature_hex": Ed25519PrivateKey.generate()
        .sign(approval.signing_bytes(issued["payload"]))
        .hex(),
    }
    with pytest.raises(ValueError, match="signature differs"):
        approval.verify_installed_approval(
            foreign,
            selected,
            request["selection_sha256"],
            request["decision_policy_sha256"],
        )
    installed["active-generation.json"] = signed_product_active(
        private_key, tmp_path, manifest_sha, generation=2
    )
    installed["active.json"] = ag5_active_record(tmp_path, manifest_sha, generation=2)
    with pytest.raises(ValueError, match="differs from the selected installation"):
        approval.verify_installed_approval(
            issued,
            selected,
            request["selection_sha256"],
            request["decision_policy_sha256"],
        )


@pytest.mark.parametrize("foreign_digest", [None, "q_image_sha256", "q_config_sha256"])
def test_f_requires_v2_recovery_to_approve_the_same_q(tmp_path, monkeypatch, foreign_digest):
    selected, request = selection_fixture(tmp_path.resolve())
    manifest = RELEASE_MANIFEST
    key = Ed25519PrivateKey.generate()
    recovery = native_recovery_fixture(selected, tmp_path.resolve())
    if foreign_digest is not None:
        recovery[foreign_digest] = "1" * 64
    active = signed_product_active(key, tmp_path, sha(manifest), native_recovery=recovery)
    payload = approval.binding(
        selected,
        request["selection_sha256"],
        request["decision_policy_sha256"],
        sha(active),
        sha(manifest),
    )
    receipt = {"payload": payload, "signature_hex": key.sign(approval.signing_bytes(payload)).hex()}
    installed = {
        "active-generation.json": active,
        "active.json": ag5_active_record(tmp_path, sha(manifest)),
        "deployment-public-key.bin": key.public_key().public_bytes_raw(),
        "release-manifest.json": manifest,
    }
    patch_installed_reads(monkeypatch, lambda path, _limit: installed[path.name])
    if foreign_digest is None:
        approval.verify_installed_approval(
            receipt,
            selected,
            request["selection_sha256"],
            request["decision_policy_sha256"],
        )
    else:
        with pytest.raises(ValueError, match="differs from installed recovery approval"):
            approval.verify_installed_approval(
                receipt,
                selected,
                request["selection_sha256"],
                request["decision_policy_sha256"],
            )


@pytest.mark.parametrize("foreign_digest", [None, "q_image_sha256", "q_config_sha256"])
def test_f_requires_v3_facts_publication_to_approve_the_same_q(
    tmp_path, monkeypatch, foreign_digest
):
    selected, request = selection_fixture(tmp_path.resolve())
    manifest = RELEASE_MANIFEST
    key = Ed25519PrivateKey.generate()
    facts = native_facts_publication_fixture(selected, tmp_path.resolve())
    if foreign_digest is not None:
        facts[foreign_digest] = "1" * 64
    active = signed_product_active(key, tmp_path, sha(manifest), native_facts_publication=facts)
    payload = approval.binding(
        selected,
        request["selection_sha256"],
        request["decision_policy_sha256"],
        sha(active),
        sha(manifest),
    )
    receipt = {"payload": payload, "signature_hex": key.sign(approval.signing_bytes(payload)).hex()}
    installed = {
        "active-generation.json": active,
        "active.json": ag5_active_record(tmp_path, sha(manifest)),
        "deployment-public-key.bin": key.public_key().public_bytes_raw(),
        "release-manifest.json": manifest,
    }
    patch_installed_reads(monkeypatch, lambda path, _limit: installed[path.name])
    if foreign_digest is None:
        approval.verify_installed_approval(
            receipt,
            selected,
            request["selection_sha256"],
            request["decision_policy_sha256"],
        )
    else:
        with pytest.raises(ValueError, match="differs from installed recovery approval"):
            approval.verify_installed_approval(
                receipt,
                selected,
                request["selection_sha256"],
                request["decision_policy_sha256"],
            )


@pytest.mark.parametrize("generation_signer", ["unsigned", "foreign"])
def test_f_requires_active_generation_signature_under_installed_key(
    tmp_path, monkeypatch, generation_signer
):
    selected, request = selection_fixture(tmp_path.resolve())
    manifest = RELEASE_MANIFEST
    key = Ed25519PrivateKey.generate()
    active = signed_product_active(Ed25519PrivateKey.generate(), tmp_path, sha(manifest))
    if generation_signer == "unsigned":
        active = json.dumps({"payload": json.loads(active)["payload"]}).encode()
    payload = approval.binding(
        selected,
        request["selection_sha256"],
        request["decision_policy_sha256"],
        sha(active),
        sha(manifest),
    )
    signed_q_approval = {
        "payload": payload,
        "signature_hex": key.sign(approval.signing_bytes(payload)).hex(),
    }
    installed = {
        "active-generation.json": active,
        "deployment-public-key.bin": key.public_key().public_bytes_raw(),
        "release-manifest.json": manifest,
    }
    patch_installed_reads(monkeypatch, lambda path, _limit: installed[path.name])

    with pytest.raises(ValueError, match="installed Product generation signature"):
        approval.verify_installed_approval(
            signed_q_approval,
            selected,
            request["selection_sha256"],
            request["decision_policy_sha256"],
        )


def test_d_preflights_the_selected_elf_and_config_without_running_boot(tmp_path, monkeypatch):
    selected, request = selection_fixture(tmp_path.resolve())
    boot = Mock(side_effect=AssertionError("preflight must leave BOOT to the Linux signer"))
    monkeypatch.setattr(launcher, "_run_selected_command", boot)
    inputs = dict(q_sha256=selected.binary_sha256, launcher=launcher)
    approval.verify_approval_request(request, **inputs)

    config = selected.native_config
    original = config.read_bytes()
    config.write_bytes(original + b" ")
    with pytest.raises(launcher.SelectionError, match="native config SHA-256 changed"):
        approval.verify_approval_request(request, **inputs)
    config.write_bytes(original)
    selected.binary.write_bytes(b"changed Q ELF")
    with pytest.raises(launcher.SelectionError, match="selected binary SHA-256 changed"):
        approval.verify_approval_request(request, **inputs)
    boot.assert_not_called()


def test_d_refuses_a_foreign_elf_or_changed_policy_before_signing(tmp_path, monkeypatch):
    selected, request = selection_fixture(tmp_path.resolve())
    boot, sign = Mock(), Mock()
    monkeypatch.setattr(launcher, "_run_selected_command", boot)
    kwargs = dict(active_sha256="1" * 64, manifest_sha256="2" * 64, sign=sign, launcher=launcher)
    with pytest.raises(ValueError, match="approved Q ELF"):
        approval.approve_selected_install(request, q_sha256="3" * 64, **kwargs)
    with pytest.raises(ValueError, match="decision policy changed"):
        approval.approve_selected_install(
            dict(request, decision_policy_sha256="4" * 64),
            q_sha256=selected.binary_sha256,
            **kwargs,
        )
    boot.assert_not_called()
    sign.assert_not_called()


def test_d_refuses_a_policy_change_during_boot_verification(tmp_path, monkeypatch):
    selected, request = selection_fixture(tmp_path.resolve())
    policy = tmp_path / "policy.json"

    def change_policy(*_args, **_kwargs):
        policy.write_bytes(b'{"decision":"changed during boot"}')
        return 0

    monkeypatch.setattr(launcher, "_run_selected_command", change_policy)
    sign = Mock()
    with pytest.raises(ValueError, match="decision policy changed"):
        approval.approve_selected_install(
            request,
            q_sha256=selected.binary_sha256,
            active_sha256="1" * 64,
            manifest_sha256="2" * 64,
            sign=sign,
            launcher=launcher,
        )
    sign.assert_not_called()


@pytest.mark.parametrize(
    ("changed_input", "expected_error"),
    [
        ("policy", "release selection or decision policy changed"),
        ("selection", "release selection or decision policy changed"),
        ("config", "native config SHA-256 changed"),
        ("binary", "selected binary SHA-256 changed"),
    ],
)
def test_d_refuses_changed_inputs_after_signing(
    tmp_path, monkeypatch, changed_input, expected_error
):
    selected, request = selection_fixture(tmp_path.resolve())
    key = Ed25519PrivateKey.generate()
    path = {
        "policy": Path(request["decision_policy_path"]),
        "selection": Path(request["selection_path"]),
        "config": selected.native_config,
        "binary": selected.binary,
    }[changed_input]
    monkeypatch.setattr(launcher, "_run_selected_command", Mock(return_value=0))

    def sign_with_changed_input(message):
        path.write_bytes(path.read_bytes() + b"\n")
        return key.sign(message)

    with pytest.raises((ValueError, launcher.SelectionError), match=expected_error):
        approval.approve_selected_install(
            request,
            q_sha256=selected.binary_sha256,
            active_sha256="1" * 64,
            manifest_sha256="2" * 64,
            sign=sign_with_changed_input,
            launcher=launcher,
        )


def test_f_requires_the_installed_trust_directory_chain_to_be_protected(tmp_path, monkeypatch):
    trust = tmp_path.resolve() / "trust"
    trust.mkdir(mode=0o770)
    key = trust / "deployment-public-key.bin"
    key.write_bytes(b"x" * 32)
    key.chmod(0o644)
    trust.chmod(0o770)
    lstat, fstat = Path.lstat, os.fstat

    def owned_metadata(info, *, trusted):
        values = list(info)
        values[4] = 0
        if trusted and stat.S_ISDIR(info.st_mode):
            values[0] &= ~0o022
        return os.stat_result(values)

    monkeypatch.setattr(
        Path, "lstat", lambda path: owned_metadata(lstat(path), trusted=path != trust)
    )
    monkeypatch.setattr(os, "fstat", lambda fd: owned_metadata(fstat(fd), trusted=True))
    with (
        pytest.raises(ValueError, match="protected installed directory"),
        approval._hold_installed_bytes(key, 32),
    ):
        pytest.fail("unprotected installed directory was admitted")
    trust.chmod(0o750)
    with approval._hold_installed_bytes(key, 32) as (data, _):
        assert data == b"x" * 32
