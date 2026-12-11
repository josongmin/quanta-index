#!/bin/bash -p
set -euo pipefail

# Keep the signer out of the package preparation environment.
p11_signer_socket="${QUANTA_P11_SIGNER_SOCKET:-}"
export -n p11_signer_socket
unset QUANTA_P11_SIGNER_SOCKET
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
p11_python="$(uv run --frozen --extra dev python -I -S -B -c 'import sys; print(sys.executable)')"
if [[ "$p11_python" != /* || ! -x "$p11_python" ]]; then
  printf '%s\n' 'P11 package preparation did not identify an executable Python' >&2
  exit 2
fi

if [[ -n "$p11_signer_socket" ]]; then
  export QUANTA_P11_SIGNER_SOCKET="$p11_signer_socket"
fi
exec "$p11_python" -I -S -B "$quanta_root/tools/ci/operational_proof.py" "$@"
