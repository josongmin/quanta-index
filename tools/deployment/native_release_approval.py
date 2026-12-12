"""Bind an admitted Native selection to the existing installed Product key."""

import fcntl
import hashlib
import json
import os
import re
import stat
from collections.abc import Callable, Iterator
from contextlib import ExitStack, contextmanager, nullcontext
from pathlib import Path

SCHEMA = "semantica-installed-native-q-approval/v1"
DOMAIN = b"semantica.installed-native-q-approval.v1\n"
RETIREMENT_SCHEMA = "semantica-installed-native-q-approval/v2"
RETIREMENT_DOMAIN = b"semantica.installed-native-q-approval.v2\n"
PRODUCT_ACTIVE_SCHEMA = "semantica-installed-product-active/v1"
PRODUCT_ACTIVE_DOMAIN = b"semantica.installed-product-active.v1\n"
PRODUCT_ACTIVE_SCHEMA_V2 = "semantica-installed-product-active/v2"
PRODUCT_ACTIVE_DOMAIN_V2 = b"semantica.installed-product-active.v2\n"
PRODUCT_ACTIVE_SCHEMA_V3 = "semantica-installed-product-active/v3"
PRODUCT_ACTIVE_DOMAIN_V3 = b"semantica.installed-product-active.v3\n"
PRODUCT_ACTIVE_MAX_BYTES = 8 * 1024
INSTALLED_DOCUMENT_MAX_BYTES = 256 * 1024
RELEASE_MANIFEST_SCHEMA = "quanta-release-bundle-v4"
TRUST = Path("/etc/semantica-codegraph-v2/trust")
SHA256 = re.compile(r"[0-9a-f]{64}\Z")
SIGNATURE_HEX = re.compile(r"[0-9a-f]{128}\Z")
PRODUCT_ACTIVE_DIGESTS = frozenset(
    {
        "ag5_active_record_sha256",
        "release_manifest_sha256",
        "cli_sha256",
        "server_sha256",
        "sql_rulepack_worker_sha256",
        "parser_native_worker_sha256",
    }
)
PRODUCT_ACTIVE_FIELDS = PRODUCT_ACTIVE_DIGESTS | {"schema_version", "install_root", "generation"}
REQUEST_FIELDS = {
    "deployment_root",
    "selection_path",
    "selection_sha256",
    "decision_policy_path",
    "decision_policy_sha256",
}


def _canonical_bytes(value: object, *, retirement_wire: bool = False) -> bytes:
    canonical = json.dumps(
        value,
        sort_keys=True,
        separators=(",", ":"),
        ensure_ascii=not retirement_wire,
        allow_nan=False,
    )
    if retirement_wire and not canonical.isascii():
        raise ValueError("Native retirement approval requires ASCII fields")
    return canonical.encode("ascii")


def signing_bytes(payload: dict) -> bytes:
    schema = payload.get("schema_version")
    if schema == SCHEMA:
        domain = DOMAIN
    elif schema == RETIREMENT_SCHEMA:
        domain = RETIREMENT_DOMAIN
    else:
        raise ValueError("Native release approval schema differs")
    try:
        return domain + _canonical_bytes(payload, retirement_wire=schema == RETIREMENT_SCHEMA)
    except RecursionError as error:
        raise ValueError("Native release approval payload is nested too deeply") from error


def canonical_retirement_receipt_bytes(receipt: dict[str, object]) -> bytes:
    try:
        return _canonical_bytes(receipt, retirement_wire=True)
    except RecursionError as error:
        raise ValueError("Native release approval envelope is nested too deeply") from error


def _valid_repository_root(root: object) -> bool:
    return (
        isinstance(root, str)
        and root.isascii()
        and root.startswith("/")
        and all(32 <= ord(character) < 127 for character in root)
        and all(part not in {"", ".", ".."} for part in root.split("/")[1:])
    )


def _valid_native_q_digests(value: dict) -> bool:
    return all(
        isinstance(value[name], str)
        and SHA256.fullmatch(value[name]) is not None
        and value[name] != "0" * 64
        for name in ("q_image_sha256", "q_config_sha256")
    )


def _valid_native_recovery(value: object) -> bool:
    return (
        isinstance(value, dict)
        and set(value)
        == {
            "analysis_family",
            "repository_root",
            "q_image_sha256",
            "q_config_sha256",
        }
        and value["analysis_family"] == "taint_rows_ifds"
        and _valid_repository_root(value["repository_root"])
        and _valid_native_q_digests(value)
    )


def _valid_native_facts_publication(value: object) -> bool:
    return (
        isinstance(value, dict)
        and set(value) == {"repository_root", "q_image_sha256", "q_config_sha256"}
        and _valid_repository_root(value["repository_root"])
        and _valid_native_q_digests(value)
    )


def verify_installed_product_generation(raw: bytes, key: bytes) -> dict:
    """Authenticate the installed S Product record before consuming its Q approval."""
    from cryptography.exceptions import InvalidSignature
    from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey

    if len(raw) > PRODUCT_ACTIVE_MAX_BYTES:
        raise ValueError("installed Product generation exceeds its byte bound")
    envelope = _installed_json(raw, "installed Product generation")
    if set(envelope) != {"payload", "signature_hex"}:
        raise ValueError("installed Product generation signature envelope differs")
    payload, signature = envelope["payload"], envelope["signature_hex"]
    if not isinstance(signature, str) or SIGNATURE_HEX.fullmatch(signature) is None:
        raise ValueError("installed Product generation signature is malformed")
    if not isinstance(payload, dict):
        raise ValueError("installed Product generation payload differs")
    schema = payload.get("schema_version")
    if schema == PRODUCT_ACTIVE_SCHEMA and set(payload) == PRODUCT_ACTIVE_FIELDS:
        domain = PRODUCT_ACTIVE_DOMAIN
    elif (
        schema == PRODUCT_ACTIVE_SCHEMA_V2
        and set(payload) == PRODUCT_ACTIVE_FIELDS | {"native_recovery"}
        and _valid_native_recovery(payload["native_recovery"])
    ):
        domain = PRODUCT_ACTIVE_DOMAIN_V2
    elif (
        schema == PRODUCT_ACTIVE_SCHEMA_V3
        and set(payload) == PRODUCT_ACTIVE_FIELDS | {"native_facts_publication"}
        and _valid_native_facts_publication(payload["native_facts_publication"])
    ):
        domain = PRODUCT_ACTIVE_DOMAIN_V3
    else:
        raise ValueError("installed Product generation payload differs")
    if (
        type(payload["generation"]) is not int
        or not 0 <= payload["generation"] < 2**64
        or not isinstance(payload["install_root"], str)
        or not payload["install_root"].isascii()
        or any(
            not isinstance(payload[field], str) or SHA256.fullmatch(payload[field]) is None
            for field in PRODUCT_ACTIVE_DIGESTS
        )
        or raw != _canonical_bytes(envelope) + b"\n"
    ):
        raise ValueError("installed Product generation payload differs")
    try:
        Ed25519PublicKey.from_public_bytes(key).verify(
            bytes.fromhex(signature),
            domain + _canonical_bytes(payload),
        )
    except (InvalidSignature, ValueError) as error:
        raise ValueError("installed Product generation signature differs") from error
    return payload


def require_matching_installed_recovery(active, q_image_sha256, q_config_sha256):
    for field in ("native_recovery", "native_facts_publication"):
        approval = active.get(field)
        if approval is not None and (
            approval["q_image_sha256"] != q_image_sha256
            or approval["q_config_sha256"] != q_config_sha256
        ):
            raise ValueError("Native release selection differs from installed recovery approval")


def binding(
    selection,
    selection_sha256,
    policy_sha256,
    active_sha256,
    manifest_sha256,
    *,
    selection_path=None,
):
    if selection.native_config is None or selection.native_boot_receipt is None:
        raise ValueError("Native release approval requires a selected BOOT")
    digests = (
        selection_sha256,
        policy_sha256,
        active_sha256,
        manifest_sha256,
        selection.binary_sha256,
        selection.native_config_sha256,
    )
    if any(not isinstance(value, str) or SHA256.fullmatch(value) is None for value in digests):
        raise ValueError("Native release approval digest differs")
    retirement = selection.native_boot_receipt.retired_policy_object_hex is not None
    if retirement and selection.to_wire().get("schema_version") != 3:
        raise ValueError("Native retirement approval requires schema-3 selection")
    payload = {
        "schema_version": RETIREMENT_SCHEMA if retirement else SCHEMA,
        "active_generation_sha256": active_sha256,
        "release_manifest_sha256": manifest_sha256,
        "q_elf_sha256": selection.binary_sha256,
        "selection_sha256": selection_sha256,
        "state_root": str(selection.state_root),
        "boot_receipt": selection.native_boot_receipt.to_wire(),
        "config_sha256": selection.native_config_sha256,
        "decision_policy_sha256": policy_sha256,
    }
    if retirement:
        if selection_path is None:
            raise ValueError("Native retirement approval requires its selected file path")
        selection_path = Path(selection_path)
        try:
            canonical_selection = selection_path.resolve(strict=True)
        except (OSError, RuntimeError) as error:
            raise ValueError("Native retirement approval selection path differs") from error
        if not selection_path.is_absolute() or canonical_selection != selection_path:
            raise ValueError("Native retirement approval selection path differs")
        receipt = selection.native_boot_receipt
        payload["selection_path"] = str(selection_path)
        payload["retired_projection_policy"] = {
            "object_hex": receipt.retired_policy_object_hex,
            "sha256_hex": receipt.retired_policy_sha256_hex,
            "identity_count": receipt.retired_policy_identity_count,
        }
    return payload


def _under_root(path, root):
    path = Path(path)
    if not path.is_absolute() or path.resolve(strict=True) != path or root not in path.parents:
        raise ValueError("Native release input is outside its canonical deployment root")
    return path


def _request_paths(request):
    if (
        not isinstance(request, dict)
        or set(request) != REQUEST_FIELDS
        or any(not isinstance(value, str) or not value for value in request.values())
    ):
        raise ValueError("Native release approval request differs")
    root = Path(request["deployment_root"])
    if not root.is_absolute() or root.resolve(strict=True) != root or not root.is_dir():
        raise ValueError("Native release approval deployment root differs")
    selection_path = _under_root(request["selection_path"], root)
    policy = _under_root(request["decision_policy_path"], root)
    return root, selection_path, policy


@contextmanager
def _open_request_input(path: Path, sha256: str) -> Iterator[tuple[bytes, Callable[[], None]]]:
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC)
    with os.fdopen(fd, "rb") as stream:
        opened = os.fstat(stream.fileno())
        if not stat.S_ISREG(opened.st_mode):
            raise ValueError("Native release input is not a regular file")
        data = stream.read(1024 * 1024 + 1)
        diagnostic = "Native release selection or decision policy changed"
        if (
            len(data) != opened.st_size
            or len(data) > 1024 * 1024
            or hashlib.sha256(data).hexdigest() != sha256
        ):
            raise ValueError(diagnostic)

        def require_current() -> None:
            _require_open_file_current(path, stream.fileno(), opened, diagnostic=diagnostic)

        require_current()
        yield data, require_current


@contextmanager
def _hold_request_inputs(request, selection_path, policy):
    with (
        _open_request_input(selection_path, request["selection_sha256"]) as (
            selection,
            check_selection,
        ),
        _open_request_input(policy, request["decision_policy_sha256"]) as (_, check_policy),
    ):

        def require_current() -> None:
            check_selection()
            check_policy()

        yield selection, require_current


def _verify_request_digests(request, selection_path, policy):
    with _hold_request_inputs(request, selection_path, policy) as (selection, require_current):
        require_current()
        return selection


def _require_native_selection(root, selection_path, expected, q_sha256, launcher):
    selection = launcher._require_current_selection(selection_path, expected)
    if selection.binary_sha256 != q_sha256:
        raise ValueError("Native release selection differs from the approved Q ELF")
    if selection.native_config is None or selection.native_boot_receipt is None:
        raise ValueError("Native release approval requires a selected BOOT")
    for path in (selection.binary, selection.state_root, selection.native_config):
        _under_root(path, root)
    return selection


def verify_approval_request(request, *, q_sha256=None, launcher=None):
    """Check the pinned inputs and selected files at an approval boundary."""
    root, selection_path, policy = _request_paths(request)
    with _hold_request_inputs(request, selection_path, policy) as (data, require_current):
        if launcher is not None:
            selection_path = launcher._selection_path(selection_path)
            selection = _require_native_selection(
                root,
                selection_path,
                request["selection_sha256"],
                q_sha256,
                launcher,
            )
            launcher._check_binary(selection)
        elif q_sha256 is not None:
            selected = json.loads(data)
            if not isinstance(selected, dict) or selected.get("binary_sha256") != q_sha256:
                raise ValueError("Native release selection differs from the approved Q ELF")
        require_current()


def approve_selected_install(
    request, *, q_sha256, active_sha256, manifest_sha256, sign, launcher, receipt_path=None
):
    root, selection_path, policy = _request_paths(request)
    request = request.copy()
    expected = request["selection_sha256"]
    policy_sha = request["decision_policy_sha256"]

    with ExitStack() as custody:
        lock_fd = custody.enter_context(launcher.deployment_lock(selection_path))
        directory = os.open(selection_path.parent, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        custody.callback(os.close, directory)

        def require_deployment_lock() -> None:
            try:
                launcher._require_publication_directory(selection_path, directory, lock_fd)
            except OSError as error:
                raise launcher.SelectionError(
                    "deployment lock unavailable during approval"
                ) from error

        require_deployment_lock()
        _, require_request_inputs = custody.enter_context(
            _hold_request_inputs(request, selection_path, policy)
        )
        selection = _require_native_selection(root, selection_path, expected, q_sha256, launcher)
        payload = binding(
            selection,
            expected,
            policy_sha,
            active_sha256,
            manifest_sha256,
            selection_path=selection_path,
        )
        message = signing_bytes(payload)
        retirement = payload["schema_version"] == RETIREMENT_SCHEMA
        target = None
        if receipt_path is not None:
            if not retirement:
                raise ValueError("Native retirement receipt output requires schema-3 selection")
            target = Path(receipt_path)
            if (
                not target.is_absolute()
                or target.parent != root
                or target in {selection_path, policy}
                or target.name.startswith(".")
            ):
                raise ValueError("Native release approval output must be a deployment-root file")
            if target.parent != selection_path.parent:
                raise ValueError("Native release approval output must share the selection lock")
            target = launcher._selection_path(target)
        # The installed cohort authorizes the retirement verifier and signature.
        rotation_scope = _installed_rotation_lock() if retirement else nullcontext(lambda: None)
        with rotation_scope as require_rotation_lock, ExitStack() as installed_files:
            if retirement:
                installed_message, key, require_installed_inputs = installed_files.enter_context(
                    _hold_installed_signing_binding(
                        selection, expected, policy_sha, selection_path=selection_path
                    )
                )
                if message != installed_message:
                    raise ValueError(
                        "Native release approval differs from the selected installation"
                    )
            require_request_inputs()
            if retirement:
                require_installed_inputs()
                require_rotation_lock()
            require_deployment_lock()
            launcher._verify_bootstrap_locked(selection, lock_fd)
            verify_approval_request(request, q_sha256=q_sha256, launcher=launcher)
            if retirement:
                require_installed_inputs()
                require_rotation_lock()

            def verify_receipt(receipt) -> None:
                _verify_approval_signature(receipt, installed_message, key)
                verify_approval_request(request, q_sha256=q_sha256, launcher=launcher)
                require_request_inputs()
                require_installed_inputs()
                require_rotation_lock()
                require_deployment_lock()

            def reopen_retained(encoded: bytes) -> dict[str, object]:
                try:
                    retained = launcher._decode_signed_approval(encoded)
                    verify_receipt(retained)
                    if canonical_retirement_receipt_bytes(retained) + b"\n" != encoded:
                        raise ValueError("Native release approval encoding differs")
                except (ValueError, launcher.SelectionError) as error:
                    raise launcher.SelectionError(
                        f"retained control file approval refused: {error}"
                    ) from error
                return retained

            durable_file: tuple[int, os.stat_result] | None = None

            def retain_durable_fd(fd: int) -> None:
                nonlocal durable_file
                retained_fd = os.dup(fd)
                custody.callback(os.close, retained_fd)
                durable_file = (retained_fd, os.fstat(retained_fd))

            def finish_durable_receipt(receipt: dict[str, object]) -> dict[str, object]:
                try:
                    verify_receipt(receipt)
                    if target is None or durable_file is None:
                        raise ValueError(
                            "Native release approval lacks the durable receipt descriptor"
                        )
                    fd, opened = durable_file
                    diagnostic = "Native release approval receipt changed after publication"
                    expected_bytes = canonical_retirement_receipt_bytes(receipt) + b"\n"
                    if os.pread(fd, len(expected_bytes) + 1, 0) != expected_bytes:
                        raise ValueError(diagnostic)
                    _require_open_file_current(target, fd, opened, diagnostic=diagnostic)
                except (OSError, RuntimeError, ValueError, launcher.SelectionError) as error:
                    raise launcher.PersistenceUncertain(
                        "Native release approval receipt may be published; "
                        "reconcile the retained receipt before retrying"
                    ) from error
                return receipt

            if target is not None:
                try:
                    target.lstat()
                except FileNotFoundError:
                    pass
                else:
                    receipt = launcher._reconcile_retained_publication(
                        target,
                        lock_fd,
                        launcher.MAX_NATIVE_RECEIPT_BYTES,
                        reopen_retained,
                        retain_durable_fd=retain_durable_fd,
                    )
                    return finish_durable_receipt(receipt)

            require_request_inputs()
            if retirement:
                require_installed_inputs()
            require_rotation_lock()
            require_deployment_lock()
            signature_hex = sign(message).hex()
            receipt = {"payload": payload, "signature_hex": signature_hex}
            if not retirement:
                verify_approval_request(request, q_sha256=q_sha256, launcher=launcher)
                require_request_inputs()
                require_deployment_lock()
                return receipt
            encoded = canonical_retirement_receipt_bytes(receipt) + b"\n"
            if len(encoded) > launcher.MAX_NATIVE_RECEIPT_BYTES:
                raise ValueError("Native release approval exceeds its installed byte bound")

            if target is None:
                verify_receipt(receipt)
                return receipt
            launcher._publish_control_file_locked(
                target,
                encoded,
                lock_fd,
                create_only=True,
                verify_before_rename=lambda: verify_receipt(receipt),
                retain_durable_fd=retain_durable_fd,
            )
            return finish_durable_receipt(receipt)


@contextmanager
def _open_installed_file(path: Path):
    if not path.is_absolute() or path.resolve(strict=True) != path:
        raise ValueError("Native release approval requires a canonical installed file")
    for parent in reversed(path.parents):
        directory = parent.lstat()
        if (
            not stat.S_ISDIR(directory.st_mode)
            or directory.st_uid != 0
            or directory.st_mode & 0o022
        ):
            raise ValueError("Native release approval requires a protected installed directory")
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC)
    with os.fdopen(fd, "rb") as stream:
        info = os.fstat(stream.fileno())
        named = path.lstat()
        if (
            not stat.S_ISREG(info.st_mode)
            or info.st_uid != 0
            or info.st_mode & 0o022
            or (info.st_dev, info.st_ino) != (named.st_dev, named.st_ino)
        ):
            raise ValueError("Native release approval requires a protected installed file")
        yield stream, info


@contextmanager
def _hold_installed_bytes(path: Path, limit: int) -> Iterator[tuple[bytes, Callable[[], None]]]:
    with _open_installed_file(path) as (stream, info):
        if not 0 < info.st_size <= limit:
            raise ValueError("Native release approval installed file size differs")
        data = stream.read(limit + 1)
        if len(data) != info.st_size:
            raise ValueError("Native release approval installed file changed")

        def require_current() -> None:
            _require_open_file_current(
                path,
                stream.fileno(),
                info,
                diagnostic=f"Native release approval installed file changed: {path}",
            )

        require_current()
        yield data, require_current


def _open_file_version(info: os.stat_result) -> tuple[int, ...]:
    return (
        info.st_dev,
        info.st_ino,
        info.st_mode,
        info.st_uid,
        info.st_size,
        info.st_mtime_ns,
        info.st_ctime_ns,
    )


def _require_open_file_current(
    path: Path,
    descriptor: int,
    opened: os.stat_result,
    *,
    diagnostic: str = "Native release approval installed file changed",
) -> None:
    try:
        named = path.lstat()
        held = os.fstat(descriptor)
    except OSError as error:
        raise ValueError(diagnostic) from error
    expected = _open_file_version(opened)
    if _open_file_version(held) != expected or _open_file_version(named) != expected:
        raise ValueError(diagnostic)


@contextmanager
def _installed_rotation_lock() -> Iterator[Callable[[], None]]:
    path = TRUST / "rotation.lock"
    with _open_installed_file(path) as (stream, opened):

        def require_current() -> None:
            _require_open_file_current(
                path,
                stream.fileno(),
                opened,
                diagnostic="Native release approval installed rotation lock changed",
            )

        try:
            fcntl.flock(stream.fileno(), fcntl.LOCK_SH | fcntl.LOCK_NB)
        except BlockingIOError as error:
            raise ValueError("Native release approval installed rotation is in progress") from error
        require_current()
        yield require_current


def _unique_installed_fields(pairs: list[tuple[str, object]]) -> dict[str, object]:
    fields = dict(pairs)
    if len(fields) != len(pairs):
        raise ValueError("Native release approval installed JSON has duplicate fields")
    return fields


def _reject_installed_constant(value: str):
    raise ValueError(f"Native release approval invalid JSON constant: {value}")


def _installed_json(raw: bytes, label: str) -> dict[str, object]:
    try:
        document = json.loads(
            raw.decode("utf-8"),
            object_pairs_hook=_unique_installed_fields,
            parse_constant=_reject_installed_constant,
        )
    except (ValueError, RecursionError) as error:
        raise ValueError(f"Native release approval {label} JSON differs") from error
    if not isinstance(document, dict):
        raise ValueError(f"Native release approval {label} JSON differs")
    return document


def verify_installed_approval(
    receipt, selection, selection_sha256, policy_sha256, *, selection_path=None
):
    """Compare approval with this installation's protected trust and actual inputs."""
    with (
        _installed_rotation_lock() as require_rotation_lock,
        _hold_installed_signing_binding(
            selection, selection_sha256, policy_sha256, selection_path=selection_path
        ) as (expected_bytes, key, require_current),
    ):
        _verify_approval_signature(receipt, expected_bytes, key)
        require_current()
        require_rotation_lock()


def _verify_approval_signature(receipt, expected_bytes: bytes, key: bytes) -> None:
    from cryptography.exceptions import InvalidSignature
    from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey

    if (
        not isinstance(receipt, dict)
        or set(receipt) != {"payload", "signature_hex"}
        or not isinstance(receipt["signature_hex"], str)
        or SIGNATURE_HEX.fullmatch(receipt["signature_hex"]) is None
    ):
        raise ValueError("Native release approval envelope differs")
    if (
        not isinstance(receipt["payload"], dict)
        or signing_bytes(receipt["payload"]) != expected_bytes
    ):
        raise ValueError("Native release approval differs from the selected installation")
    try:
        Ed25519PublicKey.from_public_bytes(key).verify(
            bytes.fromhex(receipt["signature_hex"]),
            expected_bytes,
        )
    except InvalidSignature as exc:
        raise ValueError("Native release approval signature differs") from exc


@contextmanager
def _hold_installed_signing_binding(
    selection, selection_sha256, policy_sha256, *, selection_path=None
) -> Iterator[tuple[bytes, bytes, Callable[[], None]]]:
    """Keep the installed cohort used to authorize the approval open under the rotation lock."""
    with ExitStack() as files:
        checks = []

        def read(path: Path, limit: int) -> bytes:
            data, check = files.enter_context(_hold_installed_bytes(path, limit))
            checks.append(check)
            return data

        def require_current() -> None:
            for check in checks:
                check()

        message, key = _installed_signing_binding(
            read, selection, selection_sha256, policy_sha256, selection_path=selection_path
        )
        require_current()
        yield message, key, require_current


def _installed_signing_binding(
    read: Callable[[Path, int], bytes],
    selection,
    selection_sha256,
    policy_sha256,
    *,
    selection_path=None,
) -> tuple[bytes, bytes]:
    active = read(TRUST / "active-generation.json", PRODUCT_ACTIVE_MAX_BYTES)
    key = read(TRUST / "deployment-public-key.bin", 32)
    payload = verify_installed_product_generation(active, key)
    require_matching_installed_recovery(
        payload,
        selection.binary_sha256,
        selection.native_config_sha256,
    )
    manifest_sha = payload["release_manifest_sha256"]
    install_root = Path(payload["install_root"])
    manifest = install_root / "releases" / manifest_sha / "share/quanta/release-manifest.json"
    manifest_raw = read(manifest, INSTALLED_DOCUMENT_MAX_BYTES)
    if hashlib.sha256(manifest_raw).hexdigest() != manifest_sha:
        raise ValueError("Native release approval manifest changed")
    if _installed_json(manifest_raw, "manifest").get("schema_version") != RELEASE_MANIFEST_SCHEMA:
        raise ValueError("Native release approval manifest schema differs")
    ag5_record = read(install_root / "records/active.json", INSTALLED_DOCUMENT_MAX_BYTES)
    if hashlib.sha256(ag5_record).hexdigest() != payload["ag5_active_record_sha256"]:
        raise ValueError("Native release approval AG5 active record changed")
    ag5 = _installed_json(ag5_record, "AG5 active record").get("payload")
    if (
        not isinstance(ag5, dict)
        or type(ag5.get("generation")) is not int
        or ag5["generation"] != payload["generation"]
        or ag5.get("active_manifest_sha256") != manifest_sha
        or ag5.get("install_root") != str(install_root)
    ):
        raise ValueError(
            "Native release approval AG5 active record differs from installed selection"
        )
    payload = binding(
        selection,
        selection_sha256,
        policy_sha256,
        hashlib.sha256(active).hexdigest(),
        manifest_sha,
        selection_path=selection_path,
    )
    return signing_bytes(payload), key
