#!/usr/bin/env bash

rust_locked_workspace_manifests() {
  printf '%s\n' \
    Cargo.toml \
    shared/quanta-explicit-fd-process/Cargo.toml \
    shared/quanta-state-root-quota/Cargo.toml \
    crates/quanta-index-contract/fuzz/Cargo.toml \
    crates/quanta-index-lq-norm/fuzz/Cargo.toml \
    tools/ci/ciborium-no-default-consumer/Cargo.toml \
    tools/ci/tree-sitter-registry-consumer/Cargo.toml \
    tools/lance-upstream-oracle/Cargo.toml \
    tools/sqlite-upstream-oracle/Cargo.toml \
    crates/quanta-index-sqlite-unix-syscall/Cargo.toml \
    tools/testing/catalog-checked-close/Cargo.toml \
    crates/quanta-index-sqlite-fd-ledger/Cargo.toml
}

rust_production_standalone_manifests() {
  local manifest
  while IFS= read -r manifest; do
    if [[ "$manifest" =~ ^(crates|shared|benchmarks)/[^/]+/Cargo\.toml$ ]]; then
      printf '%s\n' "$manifest"
    fi
  done < <(rust_locked_workspace_manifests)
}

rust_standalone_coverage_report_path() {
  local report_dir="$1" package=${2%/Cargo.toml}
  printf '%s\n' "$report_dir/${package//\//-}.lcov"
}

rust_production_coverage_reports() {
  local report_dir="$1" manifest manifests
  manifests=$(rust_production_standalone_manifests) || return
  printf '%s\n' "$report_dir/workspace.lcov"
  while IFS= read -r manifest; do
    [[ -z "$manifest" ]] || rust_standalone_coverage_report_path "$report_dir" "$manifest"
  done <<< "$manifests"
}

rust_require_coverage_checkout() {
  local candidate="$1" head status hidden
  head=$(git --no-replace-objects rev-parse --verify 'HEAD^{commit}') || return
  status=$(git --no-replace-objects --no-optional-locks -c core.fsmonitor=false status \
    --porcelain=v1 --untracked-files=all --ignore-submodules=none) || return
  hidden=$(git ls-files -v | LC_ALL=C sed -n '/^[Sa-z] /p') || return
  if [[ "$head" != "$candidate" || -n "$status" || -n "$hidden" ]]; then
    printf 'coverage requires unchanged committed source at %s\n' "$candidate" >&2
    return 2
  fi
}

rust_collect_workspace_coverage() (
  local report="$1" cargo_wrapper="$2" host
  export QUANTA_INDEX_BUILD_LANE=coverage-lane
  if [[ "${QUANTA_INDEX_PRESERVE_CARGO_TARGET_DIR:-0}" != 1 ]]; then
    unset CARGO_TARGET_DIR
  fi
  # shellcheck source=scripts/quanta-index-env.sh
  source "$(dirname -- "${BASH_SOURCE[0]}")/quanta-index-env.sh" || return
  host=$(rustc -vV | sed -n 's/^host: //p') || return
  test -n "$host" || return
  export QUANTA_INDEX_PRESERVE_CARGO_TARGET_DIR=1
  export CARGO_LLVM_COV_TARGET_DIR="$CARGO_TARGET_DIR/llvm-cov-target"
  # Runtime integration targets build this executable before Nextest launches any suites.
  export QUANTA_INDEX_SEARCHD_BIN="$CARGO_LLVM_COV_TARGET_DIR/$host/debug/quanta-index-searchd"
  export QIDX_CARGOW_AUTO_SEARCHD_PIN=1
  "$cargo_wrapper" --lane "$QUANTA_INDEX_BUILD_LANE" llvm-cov nextest --workspace \
    --target "$host" --cargo-profile test --all-features --locked \
    --no-default-ignore-filename-regex --lcov --output-path "$report" --no-tests fail
)

rust_collect_coverage() (
  local report_dir="$1" cargo_wrapper="$2" candidate manifest report staging_dir manifests reports
  candidate=$(git --no-replace-objects rev-parse --verify 'HEAD^{commit}') || return
  rust_require_coverage_checkout "$candidate" || return
  test -d "$report_dir" || return
  staging_dir=$(mktemp -d "${report_dir%/}/.quanta-lcov.XXXXXXXX") || return
  trap 'rm -rf -- "$staging_dir"' EXIT

  rust_collect_workspace_coverage "$staging_dir/workspace.lcov" "$cargo_wrapper" || return
  rust_require_coverage_checkout "$candidate" || return
  manifests=$(rust_production_standalone_manifests) || return
  while IFS= read -r manifest; do
    [[ -n "$manifest" ]] || continue
    report=$(rust_standalone_coverage_report_path "$staging_dir" "$manifest") || return
    "$cargo_wrapper" --lane coverage-lane llvm-cov nextest --manifest-path "$manifest" \
      --all-features --locked --no-default-ignore-filename-regex --lcov \
      --output-path "$report" --no-tests fail || return
    rust_require_coverage_checkout "$candidate" || return
  done <<< "$manifests"

  # A successful runner exit alone does not prove that this run wrote a report.
  reports=$(rust_production_coverage_reports "$staging_dir") || return
  while IFS= read -r report; do
    if [[ ! -f "$report" || ! -s "$report" ]]; then
      printf 'missing or empty production Rust LCOV: %s\n' "$report" >&2
      return 2
    fi
  done <<< "$reports"
  while IFS= read -r report; do
    mv -f -- "$report" "$report_dir/" || return
  done <<< "$reports"
)
