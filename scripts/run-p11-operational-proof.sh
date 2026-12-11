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
  p11_helper="$quanta_root/scripts/p11-issuer-python.sh"
  # Preserve the Git blob's trailing newlines and execute the captured bytes.
  p11_helper_source="$(
    git_local_env="$(git rev-parse --local-env-vars)" || exit 2
    while IFS= read -r name; do
      unset "$name"
    done <<< "$git_local_env"
    unset GIT_NAMESPACE
    export GIT_NO_REPLACE_OBJECTS=1
    if [[ "$(git rev-parse --show-toplevel)" != "$quanta_root" ]]; then
      printf '%s\n' 'P11 signing requires the issuer checkout root' >&2
      exit 2
    fi
    git cat-file blob HEAD:scripts/p11-issuer-python.sh && printf '.'
  )" || exit 2
  p11_helper_source="${p11_helper_source%.}"
  if [[ -L "$quanta_root/scripts" || -L "$p11_helper" || ! -f "$p11_helper" ]] ||
     ! printf '%s' "$p11_helper_source" | cmp -s -- "$p11_helper" -; then
    printf '%s\n' 'P11 launcher helper differs from the frozen Git blob' >&2
    exit 2
  fi
  # shellcheck source=scripts/p11-issuer-python.sh
  source <(printf '%s' "$p11_helper_source")
  p11_open_approved_python "$p11_issuer_python" "$p11_issuer_sha256"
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
  p11_require_approved_python "$p11_issuer_python" "$p11_issuer_sha256" "$p11_python"
  export QUANTA_P11_SIGNER_SOCKET="$p11_signer_socket"
  exec -a "$p11_issuer_python" /proc/self/fd/9 -I -S -B \
    "$quanta_root/tools/ci/operational_proof.py" "$@"
fi
exec "$p11_python" -I -S -B "$quanta_root/tools/ci/operational_proof.py" "$@"
