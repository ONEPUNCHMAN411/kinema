// Source-over-style compositing and the alpha / luma matte, mirroring
// kinema_raster::Canvas::composite and Canvas::mask_by.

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
@group(0) @binding(1) var dst: texture_2d<f32>;
@group(0) @binding(2) var src: texture_2d<f32>;

// Encoded-value blend equations, as the CPU writes them (no linearisation).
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

@fragment
fn fs_composite(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = pixel(pos);
    let d = textureLoad(dst, xy, 0);
    let sxy = xy - vec2<i32>(p.off_x, p.off_y);
    if (sxy.x < 0 || sxy.y < 0 || sxy.x >= p.src_w || sxy.y >= p.src_h) {
        return d;
    }
    let s = textureLoad(src, sxy, 0);
    let cov = clamp(p.alpha, 0.0, 1.0);
    let sa = s.a * cov;
    if (s.a == 0.0 || p.alpha <= 0.0 || sa <= 0.0) {
        return d;
    }
    let out_a = clamp(d.a + sa * (1.0 - d.a), 0.0, 1.0);
    let r = quant(d.r * (1.0 - sa) + blend_ch(p.mode, d.r, s.r) * sa);
    let g = quant(d.g * (1.0 - sa) + blend_ch(p.mode, d.g, s.g) * sa);
    let b = quant(d.b * (1.0 - sa) + blend_ch(p.mode, d.b, s.b) * sa);
    return vec4<f32>(r, g, b, quant(out_a));
}

// `mode` is the luma flag here: 1 reads the matte's Rec. 709 brightness, 0 its alpha.
@fragment
fn fs_mask(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = pixel(pos);
    let d = textureLoad(dst, xy, 0);
    let m = textureLoad(src, xy, 0);
    var cover = m.a;
    if (p.mode == 1u) {
        cover = (0.2126 * m.r + 0.7152 * m.g + 0.0722 * m.b) * m.a;
    }
    return vec4<f32>(d.r, d.g, d.b, quant(d.a * cover));
}
