// Motion-blur accumulation, mirroring kinema_raster's accumulate / average.
//
// The accumulator holds premultiplied colour and alpha on the 0..1 scale (the CPU keeps
// 0..255, which is the same numbers times 255), so the ratio in `average` is unchanged.

struct Params {
    off_x: i32,
    off_y: i32,
    src_w: i32,
    src_h: i32,
    alpha: f32,
    mode: u32,
    pad0: u32,
    pad1: u32,
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var frame: texture_2d<f32>;
@group(0) @binding(2) var acc: texture_2d<f32>;

// `mode` is 1 when `acc` holds the running sum, 0 for the first subframe.
@fragment
fn fs_accumulate(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = pixel(pos);
    let f = textureLoad(frame, xy, 0);
    var sum = vec4<f32>(0.0);
    if (p.mode == 1u) {
        sum = textureLoad(acc, xy, 0);
    }
    return sum + vec4<f32>(f.r * f.a, f.g * f.a, f.b * f.a, f.a);
}

// `alpha` carries the sample count here.
@fragment
fn fs_average(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = pixel(pos);
    let s = textureLoad(acc, xy, 0);
    let k = p.alpha;
    let a = (s.a / k);
    var rgb = vec3<f32>(0.0);
    if (a > 0.0) {
        rgb = vec3<f32>(s.r / k, s.g / k, s.b / k) / a;
    }
    return vec4<f32>(quant(rgb.x), quant(rgb.y), quant(rgb.z), quant(a));
}
