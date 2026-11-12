// Premultiplied separable box blur, twice, mirroring kinema_raster's blur_region.
//
// The CPU runs H then V, twice, on premultiplied planes with zero padding and divides the
// colour back out at the end. Each box is 2r+1 wide with weight 1/(2r+1).

struct Params {
    r: i32,
    w: i32,
    h: i32,
    pad0: i32,
    pad1: f32,
    pad2: f32,
    pad3: f32,
    pad4: u32,
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var src: texture_2d<f32>;

@fragment
fn fs_premul(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let c = textureLoad(src, pixel(pos), 0);
    return vec4<f32>(c.r * c.a, c.g * c.a, c.b * c.a, c.a);
}

@fragment
fn fs_hblur(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = pixel(pos);
    var sum = vec4<f32>(0.0);
    for (var k: i32 = -p.r; k <= p.r; k = k + 1) {
        let x = xy.x + k;
        if (x >= 0 && x < p.w) {
            sum = sum + textureLoad(src, vec2<i32>(x, xy.y), 0);
        }
    }
    return sum / f32(2 * p.r + 1);
}

@fragment
fn fs_vblur(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let xy = pixel(pos);
    var sum = vec4<f32>(0.0);
    for (var k: i32 = -p.r; k <= p.r; k = k + 1) {
        let y = xy.y + k;
        if (y >= 0 && y < p.h) {
            sum = sum + textureLoad(src, vec2<i32>(xy.x, y), 0);
        }
    }
    return sum / f32(2 * p.r + 1);
}

@fragment
fn fs_unpremul(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let c = textureLoad(src, pixel(pos), 0);
    let a = clamp(c.a, 0.0, 1.0);
    var rgb = vec3<f32>(0.0);
    if (a > 0.0) {
        rgb = vec3<f32>(c.r, c.g, c.b) / a;
    }
    return vec4<f32>(quant(rgb.x), quant(rgb.y), quant(rgb.z), quant(a));
}
