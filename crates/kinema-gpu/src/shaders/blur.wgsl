// Premultiplied separable box blur, twice, mirroring kinema_raster's blur_region.
//
// The CPU runs H then V, twice, on premultiplied planes with zero padding and divides the
// colour back out at the end. Each box is 2r+1 wide with weight 1/(2r+1).
//
// The blur is limited to a rectangle [x0, x1) x [y0, y1). The CPU works on a plane the size
// of that rectangle, so a pixel outside it is zero padding; every pass here writes zero
// outside the rectangle for the same reason, and the final pass leaves those pixels as they
// were, since the CPU never writes them.

struct Params {
    r: i32,
    w: i32,
    h: i32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    pad0: u32,
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var orig: texture_2d<f32>;

fn inside(xy: vec2<i32>) -> bool {
    return xy.x >= p.x0 && xy.x < p.x1 && xy.y >= p.y0 && xy.y < p.y1;
}

@fragment
fn fs_premul(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = pixel(pos);
    if (!inside(xy)) {
        return vec4<f32>(0.0);
    }
    let c = textureLoad(src, xy, 0);
    return vec4<f32>(c.r * c.a, c.g * c.a, c.b * c.a, c.a);
}

@fragment
fn fs_hblur(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = pixel(pos);
    if (!inside(xy)) {
        return vec4<f32>(0.0);
    }
    var sum = vec4<f32>(0.0);
    for (var k: i32 = -p.r; k <= p.r; k = k + 1) {
        let x = xy.x + k;
        if (x >= p.x0 && x < p.x1) {
            sum = sum + textureLoad(src, vec2<i32>(x, xy.y), 0);
        }
    }
    return sum / f32(2 * p.r + 1);
}

@fragment
fn fs_vblur(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = pixel(pos);
    if (!inside(xy)) {
        return vec4<f32>(0.0);
    }
    var sum = vec4<f32>(0.0);
    for (var k: i32 = -p.r; k <= p.r; k = k + 1) {
        let y = xy.y + k;
        if (y >= p.y0 && y < p.y1) {
            sum = sum + textureLoad(src, vec2<i32>(xy.x, y), 0);
        }
    }
    return sum / f32(2 * p.r + 1);
}

// `orig` is the frame before the blur: pixels outside the rectangle come from it.
@fragment
fn fs_unpremul(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = pixel(pos);
    if (!inside(xy)) {
        return textureLoad(orig, xy, 0);
    }
    let c = textureLoad(src, xy, 0);
    let a = clamp(c.a, 0.0, 1.0);
    var rgb = vec3<f32>(0.0);
    if (a > 0.0) {
        rgb = vec3<f32>(c.r, c.g, c.b) / a;
    }
    return vec4<f32>(quant(rgb.x), quant(rgb.y), quant(rgb.z), quant(a));
}
