"""D02 Linux producer-admission counterexamples at the launcher spawn boundary."""

from __future__ import annotations

import fcntl
import hashlib
import json
import os
import sys
from dataclasses import dataclass, replace
from pathlib import Path
from types import SimpleNamespace

import pytest

from tools.ci.tests.test_deployment_launcher import (
    independent_selection_fingerprint,
    native_switch_fixture,
)
from tools.deployment import launcher

_SEAL_NAMES = ("F_SEAL_WRITE", "F_SEAL_GROW", "F_SEAL_SHRINK", "F_SEAL_SEAL")
_APPROVED = b"#!/bin/sh\nexit 37\n"
_CHANGED = b"#!/bin/sh\nexit 91\n"
pytestmark = pytest.mark.skipif(sys.platform != "linux", reason="requires kernel memfd seals")


def _selection_identity(path: Path) -> tuple[int, int, bytes]:
    metadata = path.stat()
    return metadata.st_dev, metadata.st_ino, path.read_bytes()


@dataclass(frozen=True)
class Candidate:
    active: Path
    proposed: launcher.Selection
    candidate: Path
    receipt: Path
    producer: Path
    original_selection: tuple[int, int, bytes]

    def build(self) -> None:
        launcher.build_native_candidate(
            self.active,
            self.candidate,
            self.proposed,
            independent_selection_fingerprint(self.active),
            receipt_path=self.receipt,
            producer=self.producer,
            producer_sha256=hashlib.sha256(_APPROVED).hexdigest(),
            producer_arguments=[],
            producer_environment={},
        )

    def require_no_publication(self) -> None:
        assert _selection_identity(self.active) == self.original_selection
        assert not self.candidate.exists()
        assert not self.receipt.exists()
        assert not self.candidate.with_name(f".{self.candidate.name}.full-handoff.json").exists()
        assert not self.candidate.with_name(f".{self.candidate.name}.clean-drain.json").exists()


@pytest.fixture
def candidate(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Candidate:
    monkeypatch.setattr(launcher, "_preflight_native_writer_locked", lambda _selection, _lock: None)
    active, _, selection, _ = native_switch_fixture(tmp_path)
    config = selection.native_config
    assert config is not None
    config_bytes = json.dumps(
        {
            "state_root": str(selection.state_root),
            "socket_path": str(selection.state_root / "native.sock"),
        },
    ).encode()
    config.write_bytes(config_bytes)
    selection = replace(
        selection,
        native_config_sha256=hashlib.sha256(config_bytes).hexdigest(),
        native_boot_receipt=None,
    )
    producer = tmp_path / "producer"
    producer.write_bytes(_APPROVED)
    producer.chmod(0o700)

    def ready_candidate(selected, mode, lock_fd, *, with_candidate):
        assert selected == selection
        assert mode == "serve-native-candidate"
        os.fstat(lock_fd)
        with_candidate(SimpleNamespace(pid=os.getpid(), poll=lambda: None), lambda: False)
        return 0

    def refuse_spawn(*_args, **_kwargs):
        pytest.fail("refused producer reached spawn")

    monkeypatch.setattr(launcher, "_run_selected_command", ready_candidate)
    monkeypatch.setattr(launcher, "_wait_candidate_endpoint", lambda *_args: None)
    monkeypatch.setattr(launcher.subprocess, "Popen", refuse_spawn)
    return Candidate(
        active,
        selection,
        tmp_path / "candidate.json",
        tmp_path / "boot.json",
        producer,
        _selection_identity(active),
    )


@pytest.mark.parametrize("missing_seal", _SEAL_NAMES)
def test_incomplete_producer_seal_refuses_before_spawn_or_candidate_effects(
    candidate: Candidate, monkeypatch: pytest.MonkeyPatch, missing_seal: str
) -> None:
    omitted = getattr(fcntl, missing_seal)
    required = sum(getattr(fcntl, name) for name in _SEAL_NAMES)
    real_fcntl = fcntl.fcntl
    actual_seals: list[int] = []

    def drop_one_seal(fd: int, cmd: int, *args: int) -> int:
        if cmd != fcntl.F_ADD_SEALS:
            return real_fcntl(fd, cmd, *args)
        assert args == (required,)
        result = real_fcntl(fd, cmd, required & ~omitted)
        actual_seals.append(real_fcntl(fd, fcntl.F_GET_SEALS) & required)
        return result

    monkeypatch.setattr(launcher.fcntl, "fcntl", drop_one_seal)
    with pytest.raises(
        launcher.SelectionError, match="S candidate producer is missing required executable seals"
    ):
        candidate.build()
    assert actual_seals == [required & ~omitted]
    candidate.require_no_publication()


def test_changed_copy_refuses_before_spawn_or_candidate_effects(
    candidate: Candidate, monkeypatch: pytest.MonkeyPatch
) -> None:
    real_fcntl = fcntl.fcntl

    def change_before_seal(fd: int, cmd: int, *args: int) -> int:
        if cmd == fcntl.F_ADD_SEALS:
            assert os.pwrite(fd, bytes([_APPROVED[0] ^ 1]), 0) == 1
        return real_fcntl(fd, cmd, *args)

    monkeypatch.setattr(launcher.fcntl, "fcntl", change_before_seal)
    with pytest.raises(launcher.SelectionError, match="S producer SHA-256 changed"):
        candidate.build()
    assert candidate.producer.read_bytes() == _APPROVED
    candidate.require_no_publication()


@pytest.mark.parametrize("window", ("before_seal", "after_seal"))
@pytest.mark.parametrize("change", ("same_inode", "replacement_inode"))
def test_changed_producer_refuses_before_spawn_or_candidate_effects(
    candidate: Candidate, monkeypatch: pytest.MonkeyPatch, window: str, change: str
) -> None:
    producer = candidate.producer
    before = producer.stat()

    def change_producer() -> None:
        if change == "same_inode":
            producer.write_bytes(_CHANGED)
            # Ensure the metadata change is observable even on a coarse clock.
            os.utime(producer, ns=(before.st_atime_ns, before.st_mtime_ns + 1_000_000_000))
            assert producer.stat().st_ino == before.st_ino
        else:
            replacement = producer.with_suffix(".replacement")
            replacement.write_bytes(_CHANGED)
            replacement.chmod(0o700)
            replacement.replace(producer)
            assert producer.stat().st_ino != before.st_ino
        assert producer.stat().st_size == before.st_size
        assert producer.read_bytes() == _CHANGED

    if window == "before_seal":
        monkeypatch.setattr(launcher, "_wait_candidate_endpoint", lambda *_args: change_producer())
    else:
        real_temporary_file = launcher.tempfile.TemporaryFile

        def change_after_sealing(*args, **kwargs):
            change_producer()
            return real_temporary_file(*args, **kwargs)

        monkeypatch.setattr(launcher.tempfile, "TemporaryFile", change_after_sealing)

    with pytest.raises(launcher.SelectionError, match="S producer file identity changed"):
        candidate.build()
    assert producer.read_bytes() == _CHANGED
    candidate.require_no_publication()


def test_unchanged_producer_supplies_the_verified_image_fd_to_spawn(
    candidate: Candidate, monkeypatch: pytest.MonkeyPatch
) -> None:
    spawn_descriptors: list[int] = []

    def inspect_spawn(argv, *, executable, pass_fds, **_kwargs):
        assert argv[:2] == [str(candidate.producer), "--prepare-native-candidate-full"]
        _, image = pass_fds
        assert executable == f"/proc/self/fd/{image}"
        assert os.pread(image, len(_APPROVED) + 1, 0) == _APPROVED
        required = sum(getattr(fcntl, name) for name in _SEAL_NAMES)
        assert fcntl.fcntl(image, fcntl.F_GET_SEALS) & required == required
        spawn_descriptors.append(image)
        raise OSError("stop at verified spawn boundary")

    monkeypatch.setattr(launcher.subprocess, "Popen", inspect_spawn)
    with pytest.raises(launcher.SelectionError, match="stop at verified spawn boundary"):
        candidate.build()
    (image,) = spawn_descriptors
    with pytest.raises(OSError):
        os.fstat(image)
    candidate.require_no_publication()
