# shellcheck shell=bash
# Shared interpreter custody for the signed P11 launchers. Source with Bash.

p11_open_approved_python() {
  local approved="$1" digest="$2"
  if [[ "$approved" != /* || ! -f "$approved" || ! -x "$approved" ||
        ! "$digest" =~ ^[0-9a-f]{64}$ ]]; then
    printf '%s\n' 'P11 signing requires an approved Python path and SHA-256' >&2
    return 2
  fi
  if [[ ! -d /proc/self/fd || ! -x /usr/bin/sha256sum ]]; then
    printf '%s\n' 'P11 signing requires Linux interpreter descriptor custody' >&2
    return 2
  fi
  exec 9<"$approved"
}

p11_require_approved_python() {
  local approved="$1" digest="$2" selected="$3" observed
  if [[ "$selected" != "$approved" || ! "$selected" -ef /proc/self/fd/9 ]]; then
    printf '%s\n' 'P11 preparation selected a different Python interpreter' >&2
    return 2
  fi
  observed="$(/usr/bin/sha256sum /proc/self/fd/9)" || return
  if [[ "${observed%% *}" != "$digest" ]]; then
    printf '%s\n' 'P11 approved Python SHA-256 differs' >&2
    return 2
  fi
}
