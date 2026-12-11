#!/bin/bash -p
set -euo pipefail

# Keep the signer out of the package preparation environment.
p11_signer_socket="${QUANTA_P11_SIGNER_SOCKET:-}"
p11_issuer_python="${QUANTA_P11_ISSUER_PYTHON:-}"
p11_issuer_sha256="${QUANTA_P11_ISSUER_PYTHON_SHA256:-}"
export -n p11_signer_socket p11_issuer_python p11_issuer_sha256
unset QUANTA_P11_SIGNER_SOCKET QUANTA_P11_ISSUER_PYTHON QUANTA_P11_ISSUER_PYTHON_SHA256
if [[ -n "$p11_signer_socket" && $- != *p* ]]; then
  printf '%s\n' 'P11 signing requires the isolated launcher' >&2
  exit 2
fi
if [[ -n "$p11_signer_socket" && -n "${SSH_AUTH_SOCK:-}" ]] &&
   [[ ! -S "$p11_signer_socket" || ! -S "$SSH_AUTH_SOCK" ||
      "$SSH_AUTH_SOCK" -ef "$p11_signer_socket" ]]; then
  unset SSH_AUTH_SOCK
fi

quanta_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)"
cd -- "$quanta_root"
p11_uv_args=(run --frozen --extra dev)
if [[ -n "$p11_signer_socket" ]]; then
  if [[ "$p11_issuer_python" != /* || ! -f "$p11_issuer_python" || ! -x "$p11_issuer_python" ||
        ! "$p11_issuer_sha256" =~ ^[0-9a-f]{64}$ ]]; then
    printf '%s\n' 'P11 signing requires an approved Python path and SHA-256' >&2
    exit 2
  fi
  if [[ ! -d /proc/self/fd || ! -x /usr/bin/sha256sum ]]; then
    printf '%s\n' 'P11 signing requires Linux interpreter descriptor custody' >&2
    exit 2
  fi
  exec 9<"$p11_issuer_python"
  # The signed route consumes the approved environment without modifying it.
  p11_uv_args+=(--no-sync)
fi

p11_python="$(uv "${p11_uv_args[@]}" python -I -S -B -c 'import sys; print(sys.executable)' 9<&-)"
if [[ "$p11_python" != /* || ! -x "$p11_python" ]]; then
  printf '%s\n' 'P11 package preparation did not identify an executable Python' >&2
  exit 2
fi

if [[ -n "$p11_signer_socket" ]]; then
  # Hash and execute the same file, even if its name changes after validation.
  p11_held_python=/proc/self/fd/9
  if [[ "$p11_python" != "$p11_issuer_python" || ! "$p11_python" -ef "$p11_held_python" ]]; then
    printf '%s\n' 'P11 preparation selected a different Python interpreter' >&2
    exit 2
  fi
  p11_observed_sha256="$(/usr/bin/sha256sum "$p11_held_python")"
  if [[ "${p11_observed_sha256%% *}" != "$p11_issuer_sha256" ]]; then
    printf '%s\n' 'P11 approved Python SHA-256 differs' >&2
    exit 2
  fi
  export QUANTA_P11_SIGNER_SOCKET="$p11_signer_socket"
  exec -a "$p11_issuer_python" "$p11_held_python" -I -S -B \
    "$quanta_root/tools/ci/operational_proof.py" "$@"
fi
exec "$p11_python" -I -S -B "$quanta_root/tools/ci/operational_proof.py" "$@"
