//! Writes the ACES 2.0 SDR view as a shader for the finishing stage, from the same code `kin` uses:
//! `cargo run --release -p kinema-color --example bake_aces2 -- packages/compose/src/three/aces2View.ts`
use kinema_color::{aces2::Aces2, space};
fn main() {
    let t = Aces2::new(space("linear-srgb").expect("space"), 100.0);
    let table: Vec<String> = t.hue_table(1440).iter().flat_map(|v| v.map(|c| format!("{c:.4}"))).collect();
    let rows: Vec<String> = table.chunks(24).map(|c| format!("  {},", c.join(", "))).collect();
    let ts = format!(
        "/**\n * The ACES 2.0 SDR view (Rec.709 display, 100 cd/m2) for shaders. Generated from\n * crates/kinema-color/src/aces2.rs by its `bake_aces2` example: do not edit. Ported from OpenColorIO\n * (BSD-3-Clause, see LICENSE-OCIO in that crate).\n */\n/** `vec3 aces2View(vec3 acescg)`: display-linear, 0..1. Needs `uniform sampler2D aces2Hues`. */\nexport const ACES2_GLSL = /* glsl */ `{}`;\nexport const ACES2_HUES = 1440;\n/** Cusp J, cusp M, inverse top gamma and reach M, one row of four per quarter degree of hue. */\nexport const ACES2_TABLE = new Float32Array([\n{}\n]);\n",
        t.glsl("aces2Hues", 1440), rows.join("\n"));
    std::fs::write(std::env::args().nth(1).expect("output path"), ts).expect("write");
}
