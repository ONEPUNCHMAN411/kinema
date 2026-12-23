#!/bin/bash
# tools/dev/bodies.sh: build the page version of crates/kinema-bodies and store it as packages/compose/src/three/bodiescore.ts.
# Run it after any change to the crate. Kept small and not deflated, so a page can load it in the middle of a function.
set -e
cd "$(dirname "$0")/../.."
CARGO_TARGET_DIR=target/wasm-build RUSTFLAGS="-C target-feature=+simd128" cargo build -q --release -p kinema-bodies --target wasm32-unknown-unknown
python3 - <<'P'
import base64
raw = open('target/wasm-build/wasm32-unknown-unknown/release/kinema_bodies.wasm', 'rb').read()
out, i = bytearray(raw[:8]), 8
while i < len(raw):  # Drop the custom sections (function names): the page does not need them.
    k, j, n, s = raw[i], i + 1, 0, 0
    while True:
        c = raw[j]; n |= (c & 127) << s; s += 7; j += 1
        if c < 128: break
    if k != 0: out += raw[i:j + n]
    i = j + n
text = base64.b64encode(bytes(out)).decode()
open('packages/compose/src/three/bodiescore.ts', 'w').write("/** crates/kinema-bodies as WebAssembly, base64. Written by tools/dev/bodies.sh; do not edit. */\nexport const BODIESCORE =\n  '" + text + "';\n")
print(f'{len(raw)} bytes, {len(out)} without names')
P
