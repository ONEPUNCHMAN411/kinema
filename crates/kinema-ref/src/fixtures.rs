//! Synthetic frames for the tests. Nothing here reads a file.

use kinema_media::Image;

pub fn solid(w: u32, h: u32, rgb: [u8; 3]) -> Image {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..w * h {
        rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    Image {
        width: w,
        height: h,
        rgba,
    }
}

/// A flat grey frame at level `v`, for fades and flicker.
pub fn fade_frame(w: u32, h: u32, v: u8) -> Image {
    solid(w, h, [v, v, v])
}

/// Paint a solid rectangle, clipped to the frame.
pub fn paint(img: &mut Image, x0: i32, y0: i32, w: i32, h: i32, rgb: [u8; 3]) {
    let (iw, ih) = (img.width as i32, img.height as i32);
    for y in y0.max(0)..(y0 + h).min(ih) {
        for x in x0.max(0)..(x0 + w).min(iw) {
            let i = ((y * iw + x) * 4) as usize;
            img.rgba[i..i + 3].copy_from_slice(&rgb);
        }
    }
}

/// A pseudo-random 2D texture on a 4-pixel grid, moved right by `shift` pixels.
pub fn texture(w: u32, h: u32, shift: i32) -> Image {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let cx = (x - shift).div_euclid(4);
            let cy = y.div_euclid(4);
            rgba.extend_from_slice(&[
                hash(cx, cy),
                hash(cy, cx + 7),
                hash(cx + 3, cy + 11),
                255,
            ]);
        }
    }
    Image {
        width: w,
        height: h,
        rgba,
    }
}

fn hash(a: i32, b: i32) -> u8 {
    let mut h = (a as u32).wrapping_mul(0x9E37_79B1) ^ (b as u32).wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h >> 8) as u8
}
