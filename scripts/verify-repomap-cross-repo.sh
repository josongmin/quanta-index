#!/bin/bash -p
set -euo pipefail

# The registered producer alone receives its dedicated signing agent.
paired_signer_socket="${QUANTA_P11_SIGNER_SOCKET:-}"
paired_issuer_python="${QUANTA_P11_ISSUER_PYTHON:-}"
paired_issuer_sha256="${QUANTA_P11_ISSUER_PYTHON_SHA256:-}"
export -n paired_signer_socket paired_issuer_python paired_issuer_sha256
unset QUANTA_P11_SIGNER_SOCKET QUANTA_P11_ISSUER_PYTHON QUANTA_P11_ISSUER_PYTHON_SHA256
if [[ -n "$paired_signer_socket" && $- != *p* ]]; then
  printf '%s\n' 'P11 signing requires the isolated cross-repo launcher' >&2
  exit 1
fi
if [[ -n "$paired_signer_socket" && -n "${SSH_AUTH_SOCK:-}" ]] &&
   [[ ! -S "$paired_signer_socket" || ! -S "$SSH_AUTH_SOCK" ||
      "$SSH_AUTH_SOCK" -ef "$paired_signer_socket" ]]; then
  unset SSH_AUTH_SOCK
fi

# Keep proof children on the selected interpreter and its installed packages.
unset BASH_ENV ENV PYTHONHOME PYTHONPATH PYTHONUSERBASE PYTHONSTARTUP PYTHONINSPECT
export PYTHONNOUSERSITE=1

quanta_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)"
semantica_root="${1:?Semantica checkout path is required}"
semantica_root="$(cd -- "$semantica_root" && pwd -P)"
provided_binary="${QUANTA_INDEX_SEARCHD_BIN:-}"
r5_lane="${QUANTA_P11_R5_QBC_LANE:?registered QBC lane is required}"
if [[ -n "$provided_binary" && "$provided_binary" != /* ]]; then
  provided_binary="$(pwd -P)/$provided_binary"
fi

# Inspect the two requested worktrees even when invoked from a Git hook
# or another checkout with a repository-specific environment.
git_local_env="$(git rev-parse --local-env-vars)"
while IFS= read -r name; do
  unset "$name"
done <<< "$git_local_env"
unset GIT_NAMESPACE
export GIT_NO_REPLACE_OBJECTS=1

require_frozen_source() {
  local root="$1"
  local head="$2"
  local identity status hidden
  identity="$(git -C "$root" rev-parse --show-toplevel --verify HEAD)" || exit 1
  if [[ "${identity%$'\n'*}" != "$root" ]]; then
    printf 'cross-repo proof requires the checkout root: %s\n' "$root" >&2
    exit 1
  fi
  if [[ "${identity##*$'\n'}" != "$head" ]]; then
    printf 'source HEAD changed during cross-repo proof: %s\n' "$root" >&2
    exit 1
  fi
  status="$(git --no-optional-locks -c core.fsmonitor=false -C "$root" status \
    --porcelain=v1 --untracked-files=all --ignore-submodules=none)" || exit 1
  if [[ -n "$status" ]]; then
    printf 'cross-repo proof requires a clean checkout: %s\n' "$root" >&2
    exit 1
  fi
  hidden="$(git -C "$root" ls-files -v | LC_ALL=C sed -n '/^[Sa-z] /p')" || exit 1
  if [[ -n "$hidden" ]]; then
    printf 'cross-repo proof refuses hidden Git index entries: %s\n' "$root" >&2
    exit 1
  fi
}

quanta_head="$(git -C "$quanta_root" rev-parse --verify HEAD)"
semantica_head="$(git -C "$semantica_root" rev-parse --verify HEAD)"
require_frozen_source "$quanta_root" "$quanta_head"
require_frozen_source "$semantica_root" "$semantica_head"

# Keep old checkout bytecode out of the proof, including the interpreter probe.
# No cache can exist below this character device. The probe also skips writes.
export PYTHONPYCACHEPREFIX=/dev/null/quanta-paired-r5
export PYTHONDONTWRITEBYTECODE=1
trap 'exit 130' INT
trap 'exit 143' TERM HUP

# Resolve Python with the same policy as QBC. Validate the worktree helper and
# source the checked Git bytes so a later worktree replacement cannot run.
paired_python="$(
  helper_relative="scripts/lib/python-env.sh"
  helper="$semantica_root/$helper_relative"
  if [[ -L "$semantica_root/scripts" || -L "$semantica_root/scripts/lib" ||
        -L "$helper" || ! -f "$helper" ]]; then
    printf 'paired Python helper is not a physical regular file: %s\n' "$helper" >&2
    exit 1
  fi
  entry="$(git -C "$semantica_root" ls-tree --full-tree \
    "$semantica_head" -- "$helper_relative")" || exit 1
  IFS=$' \t' read -r mode type blob path <<< "$entry"
  if [[ "$type" != blob || "$path" != "$helper_relative" ||
        ( "$mode" != 100644 && "$mode" != 100755 ) ]]; then
    printf 'paired Python helper is not a regular file in frozen HEAD: %s\n' "$helper" >&2
    exit 1
  fi
  # Preserve trailing newlines and check that the shell retained every byte.
  helper_source="$(git -C "$semantica_root" cat-file blob "$blob" && printf '.')" || exit 1
  helper_source="${helper_source%.}"
  source_blob="$(printf '%s' "$helper_source" | git -C "$semantica_root" hash-object --stdin)" || exit 1
  if [[ "$source_blob" != "$blob" ]] || ! printf '%s' "$helper_source" | cmp -s -- "$helper" -; then
    printf 'paired Python helper differs from the frozen Git blob: %s\n' "$helper" >&2
    exit 1
  fi

  # A fresh Bash receives the checked bytes. The dedicated signer socket
  # stays in a shell variable in the launcher.
  # shellcheck disable=SC2016
  printf '%s' "$helper_source" | "$BASH" -p -euo pipefail -c '
    source /dev/stdin
    cg_resolve_python_bin "$1"
  ' paired-python "$semantica_root"
)"

run_paired_result() {
  if [[ -n "$release_binary" && -n "$paired_signer_socket" ]]; then
    # Limit the descriptor to the issuer. The earlier QBC discovery is unsigned.
    (
      p11_helper="$quanta_root/scripts/p11-issuer-python.sh"
      # Keep the frozen Git bytes across the worktree check and source call.
      p11_helper_source="$(git -C "$quanta_root" cat-file blob \
        "$quanta_head:scripts/p11-issuer-python.sh" && printf '.')" || exit 2
      p11_helper_source="${p11_helper_source%.}"
      if [[ -L "$quanta_root/scripts" || -L "$p11_helper" || ! -f "$p11_helper" ]] ||
         ! printf '%s' "$p11_helper_source" | cmp -s -- "$p11_helper" -; then
        printf '%s\n' 'P11 launcher helper differs from the frozen Git blob' >&2
        exit 2
      fi
      # shellcheck source=scripts/p11-issuer-python.sh
      source <(printf '%s' "$p11_helper_source")
      p11_open_approved_python "$paired_issuer_python" "$paired_issuer_sha256"
      p11_require_approved_python "$paired_issuer_python" "$paired_issuer_sha256" "$paired_python"
      export QUANTA_P11_SIGNER_SOCKET="$paired_signer_socket"
      exec -a "$paired_issuer_python" /proc/self/fd/9 -I -S -B -X "pycache_prefix=$PYTHONPYCACHEPREFIX" \
        "$quanta_root/tools/ci/paired_r5_result.py" "$@"
    )
  else
    "$paired_python" -I -S -B -X "pycache_prefix=$PYTHONPYCACHEPREFIX" \
      "$quanta_root/tools/ci/paired_r5_result.py" "$@"
  fi
}

resolved_pair() {
  local consumer="$1"
  local feature="$2"
  "$paired_python" -I -B -X "pycache_prefix=$PYTHONPYCACHEPREFIX" \
    "$quanta_root/tools/ci/paired_cargo_resolution.py" \
    --quanta-root "$quanta_root" --paired-root "$semantica_root" \
    --consumer "$consumer" --feature "$feature" --qbc-lane "$r5_lane"
}

# Check the actual Cargo resolver before the expensive build, not the spelling
# of declared relative paths. Both selected feature profiles must use this
# exact Quanta checkout and the nested workspace's actual lockfile.
paired_consumers="$("$paired_python" -I -B -X "pycache_prefix=$PYTHONPYCACHEPREFIX" -c '
import sys
from pathlib import Path

sys.path.insert(0, sys.argv[1])
from tools.ci.daemon_execution_evidence import R5_PROOF, live_proof, r5_cases

for _, package, features, _, _, _ in r5_cases(live_proof(Path(sys.argv[1]), R5_PROOF)):
    print(package, features, sep="\t")
' "$quanta_root")"
IFS=$'\t' read -r runtime_package runtime_features <<< "${paired_consumers%%$'\n'*}"
IFS=$'\t' read -r kernel_package kernel_features <<< "${paired_consumers#*$'\n'}"
runtime_resolution="$(resolved_pair "$runtime_package" "$runtime_features")"
kernel_resolution="$(resolved_pair "$kernel_package" "$kernel_features")"
require_frozen_source "$quanta_root" "$quanta_head"
require_frozen_source "$semantica_root" "$semantica_head"

release_binary=""
release_binary="$(run_paired_result \
  --verify-resolution-only --quanta-root "$quanta_root" --semantica-root "$semantica_root" \
  --quanta-head "$quanta_head" --semantica-head "$semantica_head" \
  --runtime-resolution "$runtime_resolution" --kernel-resolution "$kernel_resolution")"
require_frozen_source "$quanta_root" "$quanta_head"
require_frozen_source "$semantica_root" "$semantica_head"

cd -- "$quanta_root"
pin_archive_option=""
verify_archive_option=""
if [[ -n "$release_binary" ]]; then
  # The formal path uses the exact P10 content archive. Execute only its private copy.
  built_binary="$release_binary"
  provided_binary="${provided_binary:-$release_binary}"
  pin_archive_option="--archive-sha256=${release_binary##*/}"
  verify_archive_option="--archive=$release_binary"
elif [[ -n "${QUANTA_RETIREMENT_DAEMON_BUILD:-}${QUANTA_RETIREMENT_DAEMON_RECEIPT_SHA256:-}" ]]; then
  selection="$("$paired_python" -I -B -X "pycache_prefix=$PYTHONPYCACHEPREFIX" \
    "$quanta_root/tools/ci/check-tantivy-retirement.py" \
    --select-captured-daemon \
    --release-build "${QUANTA_RETIREMENT_DAEMON_BUILD:?recorded daemon build directory is required}" \
    --expected-build-receipt-sha256 "${QUANTA_RETIREMENT_DAEMON_RECEIPT_SHA256:?recorded build receipt digest is required}")"
  selected_digest="${selection%%$'\n'*}"
  built_binary="${selection#*$'\n'}"
  if [[ ! "$selected_digest" =~ ^[0-9a-f]{64}$ || "$built_binary" != /* || "$built_binary" == *$'\n'* ]]; then
    printf 'Recorded Native release selector did not return a daemon digest and path\n' >&2
    exit 1
  fi
  provided_binary="${provided_binary:-$built_binary}"
  pin_archive_option="--archive-sha256=$selected_digest"
else
  : "${provided_binary:?QUANTA_INDEX_SEARCHD_BIN is required for staged R5}"
  native_build="$(just --shell /bin/bash --shell-arg=-p --shell-arg=-c \
    rust-build-release-native-daemon)"
  printf '%s\n' "$native_build"
  built_binary="$(sed -n 's/^Verified Native daemon //p' <<< "$native_build")"
  if [[ "$built_binary" != /* || "$built_binary" == *$'\n'* ]]; then
    printf 'Native release producer did not select one absolute daemon path\n' >&2
    exit 1
  fi
fi
temporary_root="$(cd -- "${TMPDIR:-/tmp}" && pwd -P)"
binary_digest="$("$paired_python" -I -B -X "pycache_prefix=$PYTHONPYCACHEPREFIX" \
  "$quanta_root/tools/ci/binary_custody.py" pin-temporary \
  "$built_binary" "$provided_binary" "$temporary_root" ${pin_archive_option:+"$pin_archive_option"})"
custody_binary="${binary_digest#*$'\n'}"
read -r binary_digest custody_directory_identity custody_binary_identity <<< "${binary_digest%%$'\n'*}"
cleanup_custody() {
  local status=$?
  if ! "$paired_python" -I -B -X "pycache_prefix=$PYTHONPYCACHEPREFIX" \
    "$quanta_root/tools/ci/binary_custody.py" remove-claim \
    "$custody_binary" "$custody_directory_identity" "$custody_binary_identity"; then
    printf 'paired daemon custody retained: %s\n' "$custody_binary" >&2
  fi
  return "$status"
}
trap cleanup_custody EXIT
require_binary_custody() {
  "$paired_python" -I -B -X "pycache_prefix=$PYTHONPYCACHEPREFIX" \
    "$quanta_root/tools/ci/binary_custody.py" verify "$binary_digest" \
    "$built_binary" "$provided_binary" "$custody_binary" ${verify_archive_option:+"$verify_archive_option"} \
    --claim "$custody_directory_identity" "$custody_binary_identity"
}
require_frozen_source "$quanta_root" "$quanta_head"
require_frozen_source "$semantica_root" "$semantica_head"

cd -- "$semantica_root"
if [[ -n "${QUANTA_P11_R5_EVIDENCE_ROOT:-}" ]]; then
  evidence_root="$QUANTA_P11_R5_EVIDENCE_ROOT"
else
  evidence_parent="$(mktemp -d "$temporary_root/quanta-paired-r5-XXXXXX")"
  evidence_root="$evidence_parent/result"
fi
# The typed runner owns the final resolver, source and daemon checks before signing.
require_binary_custody
run_paired_result \
  --quanta-root "$quanta_root" --semantica-root "$semantica_root" \
  --evidence-root "$evidence_root" --qbc-lane "$r5_lane" \
  --quanta-head "$quanta_head" --semantica-head "$semantica_head" \
  --daemon-digest "$binary_digest" --built-binary "$built_binary" \
  --provided-binary "$provided_binary" --custody-binary "$custody_binary" \
  --custody-claim "$custody_directory_identity" "$custody_binary_identity" \
  --runtime-resolution "$runtime_resolution" --kernel-resolution "$kernel_resolution"
printf 'paired-daemon-sha256: %s\n' "$binary_digest"
printf 'paired-cargo-resolution-runtime: %s\n' "$runtime_resolution"
printf 'paired-cargo-resolution-kernel: %s\n' "$kernel_resolution"
