// Final pass: the float working frame into an Rgba8Unorm target. The values are already
// exact multiples of 1/255, so the unorm conversion lands on the same 8-bit numbers.

@group(0) @binding(0) var<uniform> unused: vec4<f32>;
@group(0) @binding(1) var src: texture_2d<f32>;

@fragment
fn fs_out(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(src, pixel(pos), 0);
}
