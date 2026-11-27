#!/usr/bin/env bash
# One-call Kinema check: rebuild kin (so target/debug/kin is never stale), run the Rust tests,
# clippy, and vet every bundled skill pack; optionally the compose (bun) tests.
# Prints a short summary, and every failure in full. Exit status is non-zero if anything failed.
#
#   tools/dev/check.sh                 kinema-cli, kinema-checks, kinema-taste + skills vet
#   tools/dev/check.sh -p kinema-doc   add crates (repeatable)
#   tools/dev/check.sh --ts            also run the compose bun tests
#   tools/dev/check.sh --quick         build + tests only (no clippy, no vet)
set -uo pipefail
cd "$(dirname "$0")/../.."

crates=(kinema-cli kinema-checks kinema-taste)
ts=0
quick=0
while [ $# -gt 0 ]; do
  case "$1" in
    -p) crates+=("$2"); shift 2 ;;
    --ts) ts=1; shift ;;
    --quick) quick=1; shift ;;
    *) echo "unknown argument $1"; exit 2 ;;
  esac
done
pargs=()
for c in "${crates[@]}"; do pargs+=(-p "$c"); done
failed=()
log=$(mktemp)

step() { printf '%-8s %s\n' "$1" "$2"; }

# 1. Build the kin binary first: cargo test does not refresh target/debug/kin.
if cargo build -q -p kinema-cli >"$log" 2>&1; then
  step build ok
else
  step build FAILED; grep -E "^(error|warning)" -A8 "$log" | head -60; failed+=(build)
fi

# 2. Tests: one line per test binary, plus every failure with its context.
cargo test -q "${pargs[@]}" >"$log" 2>&1
if grep -qE "FAILED|panicked|^error" "$log"; then
  step tests FAILED
  grep -E "^---- |panicked|FAILED|^error" -A12 "$log" | head -120
  failed+=(tests)
else
  passed=$(grep -oE "ok\. [0-9]+ passed" "$log" | awk '{s+=$2} END {print s+0}')
  step tests "ok ($passed passed)"
fi

if [ "$quick" = 0 ]; then
  # 3. Clippy on the crates under test (pre-existing warnings elsewhere are not ours).
  cargo clippy -q "${pargs[@]}" >"$log" 2>&1
  n=$(grep -cE "^(warning|error)" "$log")
  if [ "$n" -gt 0 ]; then
    step clippy "$n issue(s)"; grep -E "^(warning|error)" -A6 "$log" | head -60
    grep -qE "^error" "$log" && failed+=(clippy)
  else
    step clippy ok
  fi
  # 4. Every bundled skill pack must vet.
  bad=0
  for f in crates/kinema-taste/assets/skills/*.json; do
    ./target/debug/kin skills vet "$f" | grep -q '"ok":true' || { echo "  vet FAILED: $f"; ./target/debug/kin skills vet "$f" | head -c 600; echo; bad=1; }
  done
  if [ "$bad" = 0 ]; then step vet "ok ($(ls crates/kinema-taste/assets/skills/*.json | wc -l) packs)"; else failed+=(vet); fi
fi

if [ "$ts" = 1 ]; then
  (cd packages/compose && bun test >"$log" 2>&1)
  if grep -qE "^\s*[1-9][0-9]* fail" "$log"; then
    step bun FAILED; grep -E "\(fail\)|error:" -A6 "$log" | head -60; failed+=(bun)
  else
    step bun "ok ($(grep -oE '[0-9]+ pass' "$log" | head -1))"
  fi
fi

rm -f "$log"
if [ ${#failed[@]} -eq 0 ]; then echo "CHECK OK"; else echo "CHECK FAILED: ${failed[*]}"; exit 1; fi
