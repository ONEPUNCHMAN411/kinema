#!/bin/bash
# tools/dev/simcore.sh: build the page version of crates/kinema-sim and store it as packages/compose/src/three/simcore.ts.
# Run it after any change to the crate; `sim.test.ts` compares the page version with the native one.
set -e
cd "$(dirname "$0")/../.."
CARGO_TARGET_DIR=target/wasm-build RUSTFLAGS="-C target-feature=+simd128" cargo build -q --release -p kinema-sim --target wasm32-unknown-unknown
python3 - <<'P'
import base64, re, zlib
raw = open('target/wasm-build/wasm32-unknown-unknown/release/kinema_sim.wasm', 'rb').read()
def names(b):
    # Drop the custom sections (function names): the page does not need them.
    out, i = bytearray(b[:8]), 8
    while i < len(b):
        k, j, n, s = b[i], i + 1, 0, 0
        while True:
            c = b[j]; n |= (c & 127) << s; s += 7; j += 1
            if c < 128: break
        if k != 0: out += b[i:j + n]
        i = j + n
    return bytes(out)
small = names(raw)
text = base64.b64encode(zlib.compress(small, 9)).decode()
open('packages/compose/src/three/simcore.ts', 'w').write("/** crates/kinema-sim as WebAssembly, deflated, base64. Written by tools/dev/simcore.sh; do not edit. */\nexport const SIMCORE =\n  '" + text + "';\n")
print(f'{len(raw)} bytes, {len(small)} without names, {len(text)} as text')
P
