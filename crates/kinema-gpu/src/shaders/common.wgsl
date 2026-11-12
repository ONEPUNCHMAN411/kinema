// Shared by every op: a full-viewport triangle and the 8-bit quantiser.
//
// Values travel between passes as f32 in 0..1, but each op quantises its result to k/255
// exactly where the CPU tier writes a u8, so the two tiers round at the same places.

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i >> 1u) * 4 - 1);
    return vec4<f32>(x, y, 0.0, 1.0);
}

// Round half up on non-negative values, which is what Rust's f64::round does there.
fn quant(v: f32) -> f32 {
    return floor(clamp(v, 0.0, 1.0) * 255.0 + 0.5) / 255.0;
}

fn pixel(p: vec4<f32>) -> vec2<i32> {
    return vec2<i32>(i32(floor(p.x)), i32(floor(p.y)));
}

// Encoded-value blend equations, as the CPU writes them (no linearisation). `mode` is the
// blend index the Rust side packs: 0 normal, 1 screen, 2 multiply, 3 overlay, 4 add.
fn blend_ch(mode: u32, d: f32, s: f32) -> f32 {
    if (mode == 1u) {
        return 1.0 - (1.0 - d) * (1.0 - s);
    }
    if (mode == 2u) {
        return d * s;
    }
    if (mode == 3u) {
        if (d <= 0.5) {
            return 2.0 * d * s;
        }
        return 1.0 - 2.0 * (1.0 - d) * (1.0 - s);
    }
    if (mode == 4u) {
        return min(d + s, 1.0);
    }
    return s;
}
