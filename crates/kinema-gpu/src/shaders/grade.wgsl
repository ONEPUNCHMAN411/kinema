// Exposure, contrast and saturation in linear light, mirroring kinema_raster's grade_region.
//
// Each step decodes the quantised 8-bit value, works in linear light, encodes and quantises
// again, exactly as the CPU does once per modifier. Pixels with zero alpha are left alone.

struct Params {
    pad0: i32,
    pad1: i32,
    pad2: i32,
    pad3: i32,
    gain: f32,
    contrast: f32,
    amount: f32,
    pad4: u32,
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
fn fs_grade(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let d = textureLoad(src, pixel(pos), 0);
    if (d.a == 0.0) {
        return d;
    }
    // Exposure: a stop is a doubling of linear light.
    var c = to_enc(to_lin(vec3<f32>(d.r, d.g, d.b)) * p.gain);
    // Contrast: pivot on mid grey in linear light.
    c = to_enc((to_lin(c) - vec3<f32>(0.5)) * p.contrast + vec3<f32>(0.5));
    // Saturation: mix each channel towards Rec. 709 luma in linear light.
    let l = to_lin(c);
    let y = 0.2126 * l.x + 0.7152 * l.y + 0.0722 * l.z;
    c = to_enc(vec3<f32>(y) + (l - vec3<f32>(y)) * p.amount);
    return vec4<f32>(c.x, c.y, c.z, d.a);
}
