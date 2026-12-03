"""Pin a private copy of the workspace searchd executable from a Cargo build."""

from __future__ import annotations

import os
import shutil
import sys
from collections.abc import Iterable
from pathlib import Path

from proof_json import parse_proof_json

MANIFEST = Path(__file__).resolve().parents[2] / "crates/quanta-index-searchd-runtime/Cargo.toml"
BIN = "quanta-index-searchd"


def select_executable(events: Iterable[bytes]) -> Path:
    executable = None
    finished = False
    for line in events:
        event = parse_proof_json(line)
        if not isinstance(event, dict) or not isinstance(event.get("reason"), str):
            raise ValueError("invalid Cargo build event")
        if finished:
            raise ValueError("Cargo event follows build-finished")
        if event["reason"] == "build-finished":
            if event.get("success") is not True:
                raise ValueError("Cargo build-finished did not report success")
            finished = True
        if event["reason"] != "compiler-artifact":
            continue
        target = event.get("target")
        if not isinstance(target, dict):
            raise ValueError("invalid Cargo compiler-artifact target")
        if target.get("name") != BIN or target.get("kind") != ["bin"]:
            continue
        manifest = event.get("manifest_path")
        if not isinstance(manifest, str) or not Path(manifest).is_absolute():
            raise ValueError("searchd compiler-artifact has no absolute manifest path")
        # The manifest path qualifies the package inside Cargo's workspace graph.
        if Path(manifest).resolve() != MANIFEST:
            continue
        if executable is not None:
            raise ValueError("Cargo reported duplicate searchd compiler-artifacts")
        profile = event.get("profile")
        if not isinstance(profile, dict) or profile.get("test") is not False:
            raise ValueError("Cargo reported a searchd test artifact")
        raw_path = event.get("executable")
        if not isinstance(raw_path, str):
            raise ValueError("searchd compiler-artifact has no executable")
        executable = Path(raw_path)

    if not finished:
        raise ValueError("Cargo build-finished event is missing")
    if executable is None:
        raise ValueError("searchd compiler-artifact is missing")
    if (
        not executable.is_absolute()
        or executable.name not in {BIN, f"{BIN}.exe"}
        or not executable.is_file()
        or not os.access(executable, os.X_OK)
    ):
        raise ValueError(f"reported searchd path is not an executable file: {executable}")
    return executable


if __name__ == "__main__":
    try:
        directory = Path(sys.argv[1])
        with (directory / "build.jsonl").open("rb") as events:
            executable = select_executable(events)
        pinned = directory / executable.name
        shutil.copyfile(executable, pinned)
        pinned.chmod(0o500)
        if not os.access(pinned, os.X_OK):
            raise ValueError(f"private searchd copy is not executable: {pinned}")
        sys.stdout.buffer.write(os.fsencode(pinned) + b"\0")
    except (OSError, ValueError, RuntimeError) as error:
        sys.exit(f"cargow: workspace searchd artifact: {error}")
