// One grade step in linear light, mirroring kinema_raster's grade_region.
//
// The CPU applies each modifier as its own pass: it decodes the quantised 8-bit value, works
// in linear light, encodes and quantises again. `kind` picks the step (0 exposure gain,
// 1 contrast, 2 saturation) and every step does exactly that round trip. Pixels with zero
// alpha are left alone, and so is everything outside the rectangle [x0, x1) x [y0, y1).

struct Params {
    kind: u32,
    value: f32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    pad0: u32,
    pad1: u32,
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var src: texture_2d<f32>;

// sRGB EOTF, as Rgba::linear_channel.
fn lin(c: f32) -> f32 {
    if (c <= 0.04045) {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

// sRGB transfer, as Rgba::srgb_from_linear (which clamps first).
fn enc(v: f32) -> f32 {
    let x = clamp(v, 0.0, 1.0);
    if (x <= 0.0031308) {
        return 12.92 * x;
    }
    return 1.055 * pow(x, 1.0 / 2.4) - 0.055;
}

fn to_lin(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(lin(c.x), lin(c.y), lin(c.z));
}

fn to_enc(l: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(quant(enc(l.x)), quant(enc(l.y)), quant(enc(l.z)));
}

@fragment
fn fs_grade_step(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = pixel(pos);
    let d = textureLoad(src, xy, 0);
    if (xy.x < p.x0 || xy.x >= p.x1 || xy.y < p.y0 || xy.y >= p.y1) {
        return d;
    }
    if (d.a == 0.0) {
        return d;
    }
    let l = to_lin(vec3<f32>(d.r, d.g, d.b));
    var o = l;
    if (p.kind == 0u) {
        // Exposure: a stop is a doubling of linear light.
        o = l * p.value;
    } else if (p.kind == 1u) {
        // Contrast: pivot on mid grey in linear light.
        o = (l - vec3<f32>(0.5)) * p.value + vec3<f32>(0.5);
    } else {
        // Saturation: mix each channel towards Rec. 709 luma in linear light.
        let y = 0.2126 * l.x + 0.7152 * l.y + 0.0722 * l.z;
        o = vec3<f32>(y) + (l - vec3<f32>(y)) * p.value;
    }
    let c = to_enc(o);
    return vec4<f32>(c.x, c.y, c.z, d.a);
}
