// Glow and drop-shadow, mirroring kinema_raster's silhouette_shadow.
//
// The shadow source is the layer's coverage, shifted by the offset and kept to the rectangle
// (the blur passes are the shared ones in blur.wgsl). The final pass lays the shadow colour
// over the frame with the blend mode, at the blurred coverage times the strength.

// Shadow source: alpha of the layer's own frame, shifted by (dx, dy), inside the rectangle.
struct ShadeParams {
    dx: i32,
    dy: i32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    w: i32,
    h: i32,
}

@group(0) @binding(0) var<uniform> sp: ShadeParams;
@group(0) @binding(1) var own: texture_2d<f32>;

@fragment
fn fs_shadow_src(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = pixel(pos);
    if (xy.x < sp.x0 || xy.x >= sp.x1 || xy.y < sp.y0 || xy.y >= sp.y1) {
        return vec4<f32>(0.0);
    }
    let s = xy - vec2<i32>(sp.dx, sp.dy);
    if (s.x < 0 || s.y < 0 || s.x >= sp.w || s.y >= sp.h) {
        return vec4<f32>(0.0);
    }
    let a = textureLoad(own, s, 0).a;
    return vec4<f32>(a, a, a, a);
}

// Composite: `color` (packed 0xRRGGBB) at min(blurred alpha * strength, 1) over the frame.
struct CompParams {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    color: u32,
    strength: f32,
    mode: u32,
    pad0: u32,
}

@group(0) @binding(0) var<uniform> cp: CompParams;
@group(0) @binding(1) var dst: texture_2d<f32>;
@group(0) @binding(2) var shade: texture_2d<f32>;

@fragment
fn fs_shadow_comp(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = pixel(pos);
    let d = textureLoad(dst, xy, 0);
    if (xy.x < cp.x0 || xy.x >= cp.x1 || xy.y < cp.y0 || xy.y >= cp.y1) {
        return d;
    }
    let cover = min(textureLoad(shade, xy, 0).a * cp.strength, 1.0);
    if (cover <= 0.002) {
        return d;
    }
    let s = vec3<f32>(
        f32((cp.color >> 16u) & 255u),
        f32((cp.color >> 8u) & 255u),
        f32(cp.color & 255u)
    ) / 255.0;
    let r = quant(d.r * (1.0 - cover) + blend_ch(cp.mode, d.r, s.x) * cover);
    let g = quant(d.g * (1.0 - cover) + blend_ch(cp.mode, d.g, s.y) * cover);
    let b = quant(d.b * (1.0 - cover) + blend_ch(cp.mode, d.b, s.z) * cover);
    let out_a = clamp(d.a + cover * (1.0 - d.a), 0.0, 1.0);
    return vec4<f32>(r, g, b, quant(out_a));
}
