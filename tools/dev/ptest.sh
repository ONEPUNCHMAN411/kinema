#!/usr/bin/env bash
# Parallel Rust tests: build once, then run every test binary at the same time, each capped so the
# machine keeps cores free. Same tests as `cargo test`, only not one binary after another.
#   tools/dev/ptest.sh            the whole workspace
#   tools/dev/ptest.sh -p <crate> [-p <crate>...]
# Prints one summary line and every failure in full; exits non-zero if anything failed.
set -uo pipefail
cd "$(dirname "$0")/../.."
root=$PWD; sel=("$@"); [ $# -eq 0 ] && sel=(--workspace)
dir=$(mktemp -d)
cargo test "${sel[@]}" --no-run --message-format=json-render-diagnostics 2>"$dir/build.err" >"$dir/build.json" || { grep -E -A12 '^(error|warning)' "$dir/build.err"; echo "BUILD FAILED"; exit 1; }
python3 - "$dir" <<'PY' >"$dir/list"
import json, os, sys
for line in open(sys.argv[1] + "/build.json"):
    m = json.loads(line)
    if m.get("reason") == "compiler-artifact" and m.get("executable") and m["profile"]["test"]:
        print(m["executable"], os.path.dirname(m["manifest_path"]), sep="\t")
PY
run() { n=$(basename "$1"); cd "$2" && CARGO_MANIFEST_DIR="$2" RUST_TEST_THREADS=4 "$1" >"$3/$n.log" 2>&1 && echo ok >"$3/$n.ok"; }
export -f run
jobs=$(( $(nproc) / 4 )); [ "$jobs" -lt 1 ] && jobs=1
awk -F'\t' -v d="$dir" '{print $1; print $2; print d}' "$dir/list" | xargs -d '\n' -P "$jobs" -n 3 bash -c 'run "$0" "$1" "$2"'
bad=0
for f in "$dir"/*.log; do [ -f "${f%.log}.ok" ] || { bad=1; echo "FAILED $(basename "$f" .log)"; sed -n '/^failures:/,$p' "$f" | head -60; }; done
awk '/^test result/ {p+=$4; f+=$6; i+=$8} END {printf "%d passed, %d failed, %d ignored\n", p, f, i}' "$dir"/*.log
rm -rf "$dir"; exit $bad
