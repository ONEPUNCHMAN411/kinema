//! Image decoding for PNG, JPEG and BMP. The format is detected from the magic bytes only.
//!
//! - PNG: every colour type and bit depth, including indexed with `tRNS`. Samples are taken
//!   as sRGB and no gamma is applied. 16-bit samples are reduced to 8 bits by rounding to the
//!   nearest value (`v / 257`, rounded), not by keeping the high byte. The `eXIf` chunk is
//!   ignored, so PNG orientation is never changed.
//! - JPEG: baseline and progressive Huffman JPEG via `zune-jpeg`. The EXIF orientation tag
//!   (values 1 to 8, read by a small reader in this file) is applied, so the returned pixels
//!   are upright and width and height swap for orientations 5 to 8. CMYK and YCCK JPEGs are
//!   refused with `media-unsupported`, as are arithmetic-coded and lossless JPEGs.
//! - BMP: uncompressed 8-bit indexed, 24-bit and 32-bit (BI_RGB, and BI_BITFIELDS for 32-bit),
//!   bottom-up and top-down. For BI_RGB 32-bit the alpha byte is ignored and alpha is 255.
//! - WebP, GIF, TIFF and AVIF/HEIC are recognised and refused with `media-unsupported`. Bytes
//!   with none of the known signatures are `media-corrupt`.
//!
//! Every decoder checks the declared size before it allocates: no image may exceed 16384
//! pixels on a side or 100 megapixels, otherwise `media-too-large` is returned.

use crate::{Image, MediaError};
use zune_jpeg::errors::DecodeErrors;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

/// Largest accepted width or height, in pixels.
const MAX_SIDE: u32 = 16_384;
/// Largest accepted pixel count (width times height).
const MAX_PIXELS: u64 = 100_000_000;
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const SUPPORTED_HINT: &str =
    "supported formats are PNG, JPEG and BMP; re-save WebP, GIF, TIFF or AVIF as PNG";
const CORRUPT_HINT: &str = "the file is truncated or damaged; re-export it and try again";
const LARGE_HINT: &str =
    "images are limited to 16384 px per side and 100 megapixels; downscale the image first";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Png,
    Jpeg,
    Bmp,
}

impl Format {
    fn name(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Jpeg => "jpeg",
            Format::Bmp => "bmp",
        }
    }
}

fn corrupt(message: impl Into<String>) -> MediaError {
    MediaError::new("media-corrupt", message, CORRUPT_HINT)
}

fn unsupported(message: impl Into<String>) -> MediaError {
    MediaError::new("media-unsupported", message, SUPPORTED_HINT)
}

/// Identify the format from the leading bytes. Recognised but unsupported formats are errors.
fn sniff(bytes: &[u8]) -> Result<Format, MediaError> {
    if bytes.starts_with(&PNG_SIGNATURE) {
        return Ok(Format::Png);
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Ok(Format::Jpeg);
    }
    if bytes.starts_with(b"BM") {
        return Ok(Format::Bmp);
    }
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(&b"WEBP"[..]) {
        return Err(unsupported("WebP images are not decoded in this build"));
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Err(unsupported("GIF images are not decoded in this build"));
    }
    if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        return Err(unsupported("TIFF images are not decoded in this build"));
    }
    if bytes.get(4..8) == Some(&b"ftyp"[..]) {
        if let Some(brand) = bytes.get(8..12) {
            if matches!(
                brand,
                b"avif" | b"avis" | b"heic" | b"heix" | b"mif1" | b"msf1"
            ) {
                return Err(unsupported(
                    "AVIF and HEIC images are not decoded in this build",
                ));
            }
        }
    }
    Err(corrupt(
        "the bytes do not start with a PNG, JPEG or BMP signature",
    ))
}

fn check_dims(width: u32, height: u32) -> Result<(), MediaError> {
    if width == 0 || height == 0 {
        return Err(corrupt("image has a zero width or height"));
    }
    if width > MAX_SIDE || height > MAX_SIDE || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(MediaError::new(
            "media-too-large",
            format!("{width}x{height} image exceeds the decode limit"),
            LARGE_HINT,
        ));
    }
    Ok(())
}

/// Decode PNG, JPEG or BMP bytes to straight RGBA8, top row first.
///
/// The format comes from the magic bytes. JPEG pixels are returned upright (EXIF orientation
/// applied). Errors: `media-unsupported`, `media-corrupt`, `media-too-large`.
pub fn decode_image(bytes: &[u8]) -> Result<Image, MediaError> {
    match sniff(bytes)? {
        Format::Png => decode_png(bytes),
        Format::Jpeg => decode_jpeg(bytes),
        Format::Bmp => decode_bmp(bytes),
    }
}

/// Width, height and format name (`"png"`, `"jpeg"` or `"bmp"`) without decoding pixels.
///
/// The width and height agree with [`decode_image`], including the EXIF orientation of JPEG.
/// Errors are the same codes as [`decode_image`] for the header checks.
/// Width, height and format from the header alone, with no decode-size limit: for indexing a
/// library of very large maps (a 21600 px Earth) that `image_info` refuses to admit for decoding.
pub fn image_size(bytes: &[u8]) -> Result<(u32, u32, &'static str), MediaError> {
    let format = sniff(bytes)?;
    let (width, height) = match format {
        Format::Png => {
            if bytes.len() < 24 || bytes[12..16] != *b"IHDR" {
                return Err(corrupt("PNG is missing its IHDR chunk"));
            }
            (
                u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]),
                u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]),
            )
        }
        Format::Jpeg => {
            let (w, h) = jpeg_frame_size(bytes).ok_or_else(|| corrupt("JPEG has no frame header"))?;
            if exif_orientation(bytes) >= 5 { (h, w) } else { (w, h) }
        }
        Format::Bmp => {
            let bmp = bmp_header(bytes)?;
            (bmp.width, bmp.height)
        }
    };
    Ok((width, height, format.name()))
}

/// The size in a JPEG's start-of-frame segment, found by walking the marker segments.
fn jpeg_frame_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2usize;
    while i + 4 <= bytes.len() {
        if bytes[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = bytes[i + 1];
        if marker == 0xFF {
            i += 1;
            continue;
        }
        if marker == 0xD8 || (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            i += 2;
            continue;
        }
        let len = usize::from(u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]));
        let is_sof = (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if is_sof && i + 9 <= bytes.len() {
            let h = u32::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
            let w = u32::from(u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]));
            return (w > 0 && h > 0).then_some((w, h));
        }
        if marker == 0xDA {
            return None;
        }
        i += 2 + len;
    }
    None
}

pub fn image_info(bytes: &[u8]) -> Result<(u32, u32, &'static str), MediaError> {
    let format = sniff(bytes)?;
    let (width, height) = match format {
        Format::Png => png_header(bytes)?,
        Format::Jpeg => {
            let (width, height, _) = jpeg_headers(bytes)?;
            if exif_orientation(bytes) >= 5 {
                (height, width)
            } else {
                (width, height)
            }
        }
        Format::Bmp => {
            let bmp = bmp_header(bytes)?;
            (bmp.width, bmp.height)
        }
    };
    check_dims(width, height)?;
    Ok((width, height, format.name()))
}

// ---------------------------------------------------------------- PNG

fn png_header(bytes: &[u8]) -> Result<(u32, u32), MediaError> {
    // Signature (8), IHDR length (4), IHDR type (4), width (4), height (4).
    if bytes.len() < 24 || bytes[12..16] != *b"IHDR" {
        return Err(corrupt("PNG is missing its IHDR chunk"));
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    check_dims(width, height)?;
    Ok((width, height))
}

/// Reduce a 16-bit sample to 8 bits, rounding to the nearest value (65535 maps to 255).
fn to8(value: u16) -> u8 {
    ((u32::from(value) + 128) / 257) as u8
}

fn png_error(error: png::DecodingError) -> MediaError {
    corrupt(format!("PNG decode failed: {error}"))
}

fn decode_png(bytes: &[u8]) -> Result<Image, MediaError> {
    let (width, height) = png_header(bytes)?;
    let pixel_count = width as usize * height as usize;

    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    // Expand palettes, low bit depths and tRNS. Keep 16-bit data so it can be rounded below.
    decoder.set_transformations(png::Transformations::EXPAND);
    // Room for the largest allowed output (16-bit RGBA) plus chunk slack.
    decoder.set_limits(png::Limits {
        bytes: pixel_count * 8 + (1 << 20),
    });
    let mut reader = decoder.read_info().map_err(png_error)?;
    let (color, depth) = reader.output_color_type();
    let mut raw = vec![0u8; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut raw).map_err(png_error)?;
    if frame.width != width || frame.height != height {
        return Err(corrupt("PNG frame size differs from its header"));
    }

    let channels = match color {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err(corrupt("indexed PNG was not expanded")),
    };
    let sixteen = depth == png::BitDepth::Sixteen;
    let sample_bytes = if sixteen { 2 } else { 1 };
    if raw.len() < pixel_count * channels * sample_bytes {
        return Err(corrupt("PNG pixel data is shorter than its header implies"));
    }

    let sample = |index: usize| -> u8 {
        if sixteen {
            to8(u16::from_be_bytes([raw[2 * index], raw[2 * index + 1]]))
        } else {
            raw[index]
        }
    };
    let mut rgba = Vec::with_capacity(pixel_count * 4);
    for pixel in 0..pixel_count {
        let base = pixel * channels;
        let color = match channels {
            1 => {
                let v = sample(base);
                [v, v, v, 255]
            }
            2 => {
                let v = sample(base);
                [v, v, v, sample(base + 1)]
            }
            3 => [sample(base), sample(base + 1), sample(base + 2), 255],
            _ => [
                sample(base),
                sample(base + 1),
                sample(base + 2),
                sample(base + 3),
            ],
        };
        rgba.extend_from_slice(&color);
    }
    Ok(Image {
        width,
        height,
        rgba,
    })
}

// ---------------------------------------------------------------- JPEG

fn jpeg_options() -> DecoderOptions {
    DecoderOptions::default()
        .set_max_width(MAX_SIDE as usize)
        .set_max_height(MAX_SIDE as usize)
        .jpeg_set_out_colorspace(ColorSpace::RGB)
}

fn jpeg_error(error: DecodeErrors) -> MediaError {
    match error {
        DecodeErrors::Unsupported(scheme) => {
            unsupported(format!("JPEG coding is not supported: {scheme:?}"))
        }
        DecodeErrors::LargeDimensions(_) => MediaError::new(
            "media-too-large",
            "JPEG dimensions exceed the decode limit",
            LARGE_HINT,
        ),
        other => corrupt(format!("JPEG decode failed: {other:?}")),
    }
}

/// The stored size and an initialised decoder.
type JpegHeaders<'a> = (u32, u32, JpegDecoder<ZCursor<&'a [u8]>>);

/// Decode the JPEG headers only. Returns the stored (not oriented) size and the decoder.
fn jpeg_headers(bytes: &[u8]) -> Result<JpegHeaders<'_>, MediaError> {
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), jpeg_options());
    decoder.decode_headers().map_err(jpeg_error)?;
    if matches!(
        decoder.input_colorspace(),
        Some(ColorSpace::CMYK) | Some(ColorSpace::YCCK)
    ) {
        return Err(unsupported(
            "CMYK and YCCK JPEGs are not decoded in this build; re-save as RGB JPEG or PNG",
        ));
    }
    let info = decoder
        .info()
        .ok_or_else(|| corrupt("JPEG headers did not describe an image"))?;
    let (width, height) = (u32::from(info.width), u32::from(info.height));
    check_dims(width, height)?;
    Ok((width, height, decoder))
}

fn decode_jpeg(bytes: &[u8]) -> Result<Image, MediaError> {
    let (width, height, mut decoder) = jpeg_headers(bytes)?;
    let size = decoder
        .output_buffer_size()
        .ok_or_else(|| corrupt("JPEG output size is unknown"))?;
    let mut raw = vec![0u8; size];
    decoder.decode_into(&mut raw).map_err(jpeg_error)?;

    let pixels = width as usize * height as usize;
    if pixels == 0 || raw.len() % pixels != 0 {
        return Err(corrupt("JPEG decoder returned a mismatched buffer size"));
    }
    let channels = raw.len() / pixels;
    let mut rgba = Vec::with_capacity(pixels * 4);
    match channels {
        1 => {
            for &v in &raw {
                rgba.extend_from_slice(&[v, v, v, 255]);
            }
        }
        3 => {
            for px in raw.chunks(3) {
                rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
        }
        4 => rgba.extend_from_slice(&raw),
        _ => return Err(corrupt("JPEG decoder returned an unexpected channel count")),
    }

    let (rgba, width, height) = apply_orientation(&rgba, width, height, exif_orientation(bytes));
    Ok(Image {
        width,
        height,
        rgba,
    })
}

/// The EXIF orientation tag (1 to 8) from the APP1 segment, or 1 when there is none or it is
/// unreadable. Only the marker segments before the entropy-coded data are searched.
fn exif_orientation(jpeg: &[u8]) -> u16 {
    let mut pos = 2;
    while pos + 2 <= jpeg.len() {
        if jpeg[pos] != 0xFF {
            return 1;
        }
        let marker = jpeg[pos + 1];
        pos += 2;
        match marker {
            0xFF => {
                // Fill byte before a marker: step back so the next pass reads the marker.
                pos -= 1;
                continue;
            }
            0x01 | 0xD0..=0xD8 => continue,
            0xD9 | 0xDA => return 1,
            _ => {}
        }
        if pos + 2 > jpeg.len() {
            return 1;
        }
        let length = usize::from(u16::from_be_bytes([jpeg[pos], jpeg[pos + 1]]));
        if length < 2 || pos + length > jpeg.len() {
            return 1;
        }
        let segment = &jpeg[pos + 2..pos + length];
        if marker == 0xE1 && segment.starts_with(b"Exif\0\0") {
            if let Some(orientation) = tiff_orientation(&segment[6..]) {
                return orientation;
            }
        }
        pos += length;
    }
    1
}

/// Read tag 0x0112 from IFD0 of a TIFF block (the payload after `Exif\0\0`).
fn tiff_orientation(tiff: &[u8]) -> Option<u16> {
    let little = match tiff.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |at: usize| -> Option<u16> {
        let b = tiff.get(at..at + 2)?;
        Some(if little {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        })
    };
    let u32_at = |at: usize| -> Option<u32> {
        let b = tiff.get(at..at + 4)?;
        let array = [b[0], b[1], b[2], b[3]];
        Some(if little {
            u32::from_le_bytes(array)
        } else {
            u32::from_be_bytes(array)
        })
    };
    if u16_at(2)? != 42 {
        return None;
    }
    let ifd = u32_at(4)? as usize;
    let count = usize::from(u16_at(ifd)?);
    for index in 0..count {
        let entry = ifd + 2 + index * 12;
        if u16_at(entry)? == 0x0112 {
            // SHORT, one value, stored in the first two bytes of the value field.
            if u16_at(entry + 2)? != 3 || u32_at(entry + 4)? < 1 {
                return None;
            }
            let value = u16_at(entry + 8)?;
            return (1..=8).contains(&value).then_some(value);
        }
    }
    None
}

/// Rotate and/or mirror RGBA pixels so that orientation 1 (upright) is produced. Returns the
/// new pixels and their width and height. Orientations 5 to 8 swap width and height.
fn apply_orientation(
    rgba: &[u8],
    width: u32,
    height: u32,
    orientation: u16,
) -> (Vec<u8>, u32, u32) {
    if orientation <= 1 || orientation > 8 {
        return (rgba.to_vec(), width, height);
    }
    let (w, h) = (width as usize, height as usize);
    let (ow, oh) = if orientation >= 5 { (h, w) } else { (w, h) };
    let mut out = vec![0u8; ow * oh * 4];
    for oy in 0..oh {
        for ox in 0..ow {
            // Output pixel (ox, oy) takes its colour from source pixel (sx, sy).
            let (sx, sy) = match orientation {
                2 => (w - 1 - ox, oy),
                3 => (w - 1 - ox, h - 1 - oy),
                4 => (ox, h - 1 - oy),
                5 => (oy, ox),
                6 => (oy, h - 1 - ox),
                7 => (w - 1 - oy, h - 1 - ox),
                _ => (w - 1 - oy, ox),
            };
            let src = (sy * w + sx) * 4;
            let dst = (oy * ow + ox) * 4;
            out[dst..dst + 4].copy_from_slice(&rgba[src..src + 4]);
        }
    }
    (out, ow as u32, oh as u32)
}

// ---------------------------------------------------------------- BMP

struct Bmp {
    width: u32,
    height: u32,
    top_down: bool,
    bpp: u16,
    bitfields: bool,
    /// Red, green, blue and alpha masks. A zero alpha mask means opaque.
    masks: [u32; 4],
    palette_offset: usize,
    palette_len: usize,
    pixel_offset: usize,
    stride: usize,
}

/// Mask a channel out of a 32-bit pixel and scale it to 8 bits.
fn channel(value: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let bits = mask.count_ones();
    let v = (value & mask) >> shift;
    if bits >= 8 {
        (v >> (bits - 8)) as u8
    } else {
        ((v * 255) / ((1 << bits) - 1)) as u8
    }
}

fn bmp_header(bytes: &[u8]) -> Result<Bmp, MediaError> {
    if bytes.len() < 54 {
        return Err(corrupt("BMP header is truncated"));
    }
    let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let u32_at =
        |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let pixel_offset = u32_at(10) as usize;
    let dib_size = u32_at(14) as usize;
    if dib_size < 40 {
        return Err(unsupported(
            "BMP files with an OS/2 or pre-V3 header are not decoded in this build",
        ));
    }
    if bytes.len() < 14 + dib_size {
        return Err(corrupt("BMP info header is truncated"));
    }
    let width = u32_at(18) as i32;
    let height = u32_at(22) as i32;
    let planes = u16_at(26);
    let bpp = u16_at(28);
    let compression = u32_at(30);
    let colors_used = u32_at(46) as usize;
    if planes != 1 {
        return Err(corrupt("BMP plane count is not 1"));
    }
    if width <= 0 || height == 0 {
        return Err(corrupt("BMP has a non-positive width or zero height"));
    }
    let width = width as u32;
    let top_down = height < 0;
    let height = height.unsigned_abs();
    check_dims(width, height)?;

    let bitfields = match (compression, bpp) {
        (0, 8) | (0, 24) | (0, 32) => false,
        (3, 32) => true,
        _ => {
            return Err(unsupported(format!(
                "BMP with compression {compression} at {bpp} bits is not decoded in this build; \
                 use 8-bit indexed, 24-bit or 32-bit uncompressed BMP"
            )))
        }
    };

    let mut masks = [0u32; 4];
    if bitfields {
        // Three masks follow the 40-byte header; V4+ headers carry an alpha mask at offset 66.
        if bytes.len() < 66 {
            return Err(corrupt("BMP bitfield masks are truncated"));
        }
        masks[0] = u32_at(54);
        masks[1] = u32_at(58);
        masks[2] = u32_at(62);
        if dib_size >= 56 && bytes.len() >= 70 {
            masks[3] = u32_at(66);
        }
    } else if bpp == 32 {
        masks = [0xFF_0000, 0xFF_00, 0xFF, 0];
    }

    let (palette_offset, palette_len) = if bpp == 8 {
        let entries = if colors_used == 0 {
            256
        } else {
            colors_used.min(256)
        };
        let offset = 14 + dib_size;
        if bytes.len() < offset + entries * 4 {
            return Err(corrupt("BMP palette is truncated"));
        }
        (offset, entries)
    } else {
        (0, 0)
    };

    let stride = (width as usize * usize::from(bpp)).div_ceil(32) * 4;
    Ok(Bmp {
        width,
        height,
        top_down,
        bpp,
        bitfields,
        masks,
        palette_offset,
        palette_len,
        pixel_offset,
        stride,
    })
}

fn bmp_pixel(bmp: &Bmp, bytes: &[u8], row: &[u8], x: usize) -> [u8; 4] {
    if bmp.bpp == 8 {
        let index = usize::from(row[x]);
        if index >= bmp.palette_len {
            // An index past the palette is drawn as black rather than failing the whole file.
            return [0, 0, 0, 255];
        }
        let p = bmp.palette_offset + index * 4;
        return [bytes[p + 2], bytes[p + 1], bytes[p], 255];
    }
    if bmp.bpp == 24 {
        let p = x * 3;
        return [row[p + 2], row[p + 1], row[p], 255];
    }
    let p = x * 4;
    if bmp.bitfields {
        let v = u32::from_le_bytes([row[p], row[p + 1], row[p + 2], row[p + 3]]);
        let alpha = if bmp.masks[3] == 0 {
            255
        } else {
            channel(v, bmp.masks[3])
        };
        return [
            channel(v, bmp.masks[0]),
            channel(v, bmp.masks[1]),
            channel(v, bmp.masks[2]),
            alpha,
        ];
    }
    [row[p + 2], row[p + 1], row[p], 255]
}

fn decode_bmp(bytes: &[u8]) -> Result<Image, MediaError> {
    let bmp = bmp_header(bytes)?;
    let (w, h) = (bmp.width as usize, bmp.height as usize);
    let needed = bmp
        .stride
        .checked_mul(h)
        .and_then(|n| n.checked_add(bmp.pixel_offset));
    if !matches!(needed, Some(n) if n <= bytes.len()) {
        return Err(corrupt("BMP pixel data is truncated"));
    }
    let mut rgba = vec![0u8; w * h * 4];
    for oy in 0..h {
        // Bottom-up files store the last image row first.
        let src_row = if bmp.top_down { oy } else { h - 1 - oy };
        let start = bmp.pixel_offset + src_row * bmp.stride;
        let row = &bytes[start..start + bmp.stride];
        let out = &mut rgba[oy * w * 4..(oy + 1) * w * 4];
        for (x, px) in out.chunks_mut(4).enumerate() {
            px.copy_from_slice(&bmp_pixel(&bmp, bytes, row, x));
        }
    }
    Ok(Image {
        width: bmp.width,
        height: bmp.height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use jpeg_encoder::ColorType as JpegColor;

    fn png_bytes(
        width: u32,
        height: u32,
        color: png::ColorType,
        depth: png::BitDepth,
        data: &[u8],
        palette: Option<&[u8]>,
        trns: Option<&[u8]>,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, width, height);
            encoder.set_color(color);
            encoder.set_depth(depth);
            if let Some(p) = palette {
                encoder.set_palette(p);
            }
            if let Some(t) = trns {
                encoder.set_trns(t);
            }
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(data).unwrap();
        }
        out
    }

    fn png_header_only(width: u32, height: u32) -> Vec<u8> {
        let mut out = PNG_SIGNATURE.to_vec();
        out.extend_from_slice(&13u32.to_be_bytes());
        out.extend_from_slice(b"IHDR");
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&height.to_be_bytes());
        out.extend_from_slice(&[8, 6, 0, 0, 0]);
        out
    }

    fn encode_jpeg(
        width: u16,
        height: u16,
        color: JpegColor,
        data: &[u8],
        progressive: bool,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = jpeg_encoder::Encoder::new(&mut out, 100);
        encoder.set_progressive(progressive);
        encoder.encode(data, width, height, color).unwrap();
        out
    }

    /// Insert an APP1 segment with an EXIF orientation right after the SOI marker.
    fn with_exif_orientation(jpeg: &[u8], orientation: u16, big_endian: bool) -> Vec<u8> {
        let short = |v: u16| {
            if big_endian {
                v.to_be_bytes()
            } else {
                v.to_le_bytes()
            }
        };
        let long = |v: u32| {
            if big_endian {
                v.to_be_bytes()
            } else {
                v.to_le_bytes()
            }
        };
        let mut tiff = Vec::new();
        tiff.extend_from_slice(if big_endian { b"MM\0*" } else { b"II*\0" });
        tiff.extend_from_slice(&long(8)); // IFD0 offset
        tiff.extend_from_slice(&short(1)); // one entry
        tiff.extend_from_slice(&short(0x0112)); // Orientation
        tiff.extend_from_slice(&short(3)); // SHORT
        tiff.extend_from_slice(&long(1)); // count
        tiff.extend_from_slice(&short(orientation));
        tiff.extend_from_slice(&[0, 0]);
        tiff.extend_from_slice(&long(0)); // no next IFD
        let mut payload = b"Exif\0\0".to_vec();
        payload.extend_from_slice(&tiff);
        let length = (payload.len() + 2) as u16;
        let mut out = jpeg[..2].to_vec();
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&length.to_be_bytes());
        out.extend_from_slice(&payload);
        out.extend_from_slice(&jpeg[2..]);
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn bmp_bytes(
        width: i32,
        height: i32,
        bpp: u16,
        compression: u32,
        colors_used: u32,
        after_header: &[u8],
        palette: &[u8],
        pixels: &[u8],
    ) -> Vec<u8> {
        let pixel_offset = 14 + 40 + after_header.len() + palette.len();
        let mut out = Vec::new();
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&((pixel_offset + pixels.len()) as u32).to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&(pixel_offset as u32).to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&width.to_le_bytes());
        out.extend_from_slice(&height.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&bpp.to_le_bytes());
        out.extend_from_slice(&compression.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // image size
        out.extend_from_slice(&2835u32.to_le_bytes()); // x resolution
        out.extend_from_slice(&2835u32.to_le_bytes()); // y resolution
        out.extend_from_slice(&colors_used.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // important colours
        out.extend_from_slice(after_header);
        out.extend_from_slice(palette);
        out.extend_from_slice(pixels);
        out
    }

    /// A tiny deterministic byte source for the no-panic test.
    fn lcg_bytes(seed: u64, len: usize) -> Vec<u8> {
        let mut state = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (0..len)
            .map(|_| {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                (state >> 33) as u8
            })
            .collect()
    }

    fn code_of(result: Result<Image, MediaError>) -> &'static str {
        match result {
            Ok(_) => panic!("expected an error"),
            Err(e) => e.code,
        }
    }

    // ---- PNG

    #[test]
    fn png_gray8_exact() {
        let data = [0u8, 85, 170, 255];
        let bytes = png_bytes(
            2,
            2,
            png::ColorType::Grayscale,
            png::BitDepth::Eight,
            &data,
            None,
            None,
        );
        let img = decode_image(&bytes).unwrap();
        assert_eq!((img.width, img.height), (2, 2));
        assert_eq!(
            img.rgba,
            vec![0, 0, 0, 255, 85, 85, 85, 255, 170, 170, 170, 255, 255, 255, 255, 255]
        );
    }

    #[test]
    fn png_gray_alpha8_exact() {
        let data = [10u8, 200, 30, 0];
        let bytes = png_bytes(
            2,
            1,
            png::ColorType::GrayscaleAlpha,
            png::BitDepth::Eight,
            &data,
            None,
            None,
        );
        let img = decode_image(&bytes).unwrap();
        assert_eq!(img.rgba, vec![10, 10, 10, 200, 30, 30, 30, 0]);
    }

    #[test]
    fn png_rgb8_exact() {
        let data = [1u8, 2, 3, 250, 251, 252];
        let bytes = png_bytes(
            2,
            1,
            png::ColorType::Rgb,
            png::BitDepth::Eight,
            &data,
            None,
            None,
        );
        let img = decode_image(&bytes).unwrap();
        assert_eq!(img.rgba, vec![1, 2, 3, 255, 250, 251, 252, 255]);
    }

    #[test]
    fn png_rgba8_exact() {
        let data = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let bytes = png_bytes(
            2,
            1,
            png::ColorType::Rgba,
            png::BitDepth::Eight,
            &data,
            None,
            None,
        );
        let img = decode_image(&bytes).unwrap();
        assert_eq!(img.rgba, data.to_vec());
    }

    #[test]
    fn png_16bit_rounds_to_nearest_not_truncation() {
        // 0x0080 -> 0 (0.498), 0x0081 -> 1 (0.502), 0x00FF -> 1 (0.996, truncation gives 0),
        // 0xFFFF -> 255.
        let gray: Vec<u8> = [0x0080u16, 0x0081, 0x00FF, 0xFFFF]
            .iter()
            .flat_map(|v| v.to_be_bytes())
            .collect();
        let bytes = png_bytes(
            4,
            1,
            png::ColorType::Grayscale,
            png::BitDepth::Sixteen,
            &gray,
            None,
            None,
        );
        let img = decode_image(&bytes).unwrap();
        assert_eq!(
            img.rgba,
            vec![0, 0, 0, 255, 1, 1, 1, 255, 1, 1, 1, 255, 255, 255, 255, 255]
        );

        // RGBA16: 0x00FF -> 1, 0x0080 -> 0, 0x8000 -> 128 (exact), 0xFFFF -> 255.
        let rgba: Vec<u8> = [0x00FFu16, 0x0080, 0x8000, 0xFFFF]
            .iter()
            .flat_map(|v| v.to_be_bytes())
            .collect();
        let bytes = png_bytes(
            1,
            1,
            png::ColorType::Rgba,
            png::BitDepth::Sixteen,
            &rgba,
            None,
            None,
        );
        let img = decode_image(&bytes).unwrap();
        assert_eq!(img.rgba, vec![1, 0, 128, 255]);
    }

    #[test]
    fn png_indexed_with_trns_exact() {
        let palette = [255u8, 0, 0, 0, 255, 0, 0, 0, 255];
        let trns = [0u8, 128];
        let data = [0u8, 1, 2];
        let bytes = png_bytes(
            3,
            1,
            png::ColorType::Indexed,
            png::BitDepth::Eight,
            &data,
            Some(&palette),
            Some(&trns),
        );
        let img = decode_image(&bytes).unwrap();
        assert_eq!(img.rgba, vec![255, 0, 0, 0, 0, 255, 0, 128, 0, 0, 255, 255]);
    }

    #[test]
    fn png_truncated_is_corrupt_not_panic() {
        let data = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let bytes = png_bytes(
            2,
            1,
            png::ColorType::Rgba,
            png::BitDepth::Eight,
            &data,
            None,
            None,
        );
        assert_eq!(code_of(decode_image(&bytes[..40])), "media-corrupt");
        assert_eq!(code_of(decode_image(&bytes[..10])), "media-corrupt");
    }

    #[test]
    fn png_oversized_header_is_too_large_without_allocating() {
        // Only the 24-byte header exists; the decoder must refuse before reading any pixels.
        let bytes = png_header_only(20_000, 20_000);
        let error = decode_image(&bytes).unwrap_err();
        assert_eq!(error.code, "media-too-large");
        assert_eq!(image_info(&bytes).unwrap_err().code, "media-too-large");

        let wide = png_header_only(16_385, 1);
        assert_eq!(decode_image(&wide).unwrap_err().code, "media-too-large");
        // 10000 x 10001 is under the side limit but over 100 megapixels.
        let dense = png_header_only(10_000, 10_001);
        assert_eq!(decode_image(&dense).unwrap_err().code, "media-too-large");
    }

    // ---- JPEG

    fn gradient_rgb(width: usize, height: usize) -> Vec<u8> {
        let mut data = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            for x in 0..width {
                data.push((x * 4) as u8);
                data.push((y * 5) as u8);
                data.push(128);
            }
        }
        data
    }

    fn channel_means(rgba: &[u8]) -> [f64; 3] {
        let n = (rgba.len() / 4) as f64;
        let mut sums = [0f64; 3];
        for px in rgba.chunks(4) {
            for c in 0..3 {
                sums[c] += f64::from(px[c]);
            }
        }
        [sums[0] / n, sums[1] / n, sums[2] / n]
    }

    fn assert_means_close(actual: [f64; 3], expected: [f64; 3]) {
        for c in 0..3 {
            assert!(
                (actual[c] - expected[c]).abs() <= 4.0,
                "channel {c}: {} vs {}",
                actual[c],
                expected[c]
            );
        }
    }

    #[test]
    fn jpeg_baseline_gradient_average_and_dims() {
        let (w, h) = (64usize, 48usize);
        let data = gradient_rgb(w, h);
        let expected = channel_means(
            &data
                .chunks(3)
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect::<Vec<u8>>(),
        );
        let bytes = encode_jpeg(w as u16, h as u16, JpegColor::Rgb, &data, false);
        let img = decode_image(&bytes).unwrap();
        assert_eq!((img.width, img.height), (w as u32, h as u32));
        assert_means_close(channel_means(&img.rgba), expected);
    }

    #[test]
    fn jpeg_progressive_gradient_average_and_dims() {
        let (w, h) = (64usize, 48usize);
        let data = gradient_rgb(w, h);
        let expected = channel_means(
            &data
                .chunks(3)
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect::<Vec<u8>>(),
        );
        let bytes = encode_jpeg(w as u16, h as u16, JpegColor::Rgb, &data, true);
        let img = decode_image(&bytes).unwrap();
        assert_eq!((img.width, img.height), (w as u32, h as u32));
        assert_means_close(channel_means(&img.rgba), expected);
    }

    #[test]
    fn jpeg_grayscale_expands_to_rgb() {
        let data = vec![200u8; 32 * 16];
        let bytes = encode_jpeg(32, 16, JpegColor::Luma, &data, false);
        let img = decode_image(&bytes).unwrap();
        assert_eq!((img.width, img.height), (32, 16));
        assert_means_close(channel_means(&img.rgba), [200.0, 200.0, 200.0]);
        assert!(img.rgba.chunks(4).all(|p| p[3] == 255));
    }

    #[test]
    fn jpeg_cmyk_is_unsupported() {
        let data = vec![90u8; 16 * 16 * 4];
        let bytes = encode_jpeg(16, 16, JpegColor::Cmyk, &data, false);
        let error = decode_image(&bytes).unwrap_err();
        assert_eq!(error.code, "media-unsupported");
        assert!(error.hint.contains("PNG"));
    }

    #[test]
    fn jpeg_exif_orientation_6_rotates_clockwise() {
        // 16x8 source with a red 4x4 block in the top-left. Rotating 90 degrees clockwise
        // gives 8x16 with the block in the top-right.
        let (w, h) = (16usize, 8usize);
        let mut data = vec![0u8; w * h * 3];
        for y in 0..4 {
            for x in 0..4 {
                let i = (y * w + x) * 3;
                data[i] = 255;
            }
        }
        let plain = encode_jpeg(w as u16, h as u16, JpegColor::Rgb, &data, false);
        for big_endian in [true, false] {
            let bytes = with_exif_orientation(&plain, 6, big_endian);
            assert_eq!(image_info(&bytes).unwrap(), (8, 16, "jpeg"));
            let img = decode_image(&bytes).unwrap();
            assert_eq!((img.width, img.height), (8, 16));
            let at = |x: usize, y: usize| {
                let i = (y * 8 + x) * 4;
                (img.rgba[i], img.rgba[i + 1])
            };
            let (red_r, red_g) = at(6, 1);
            assert!(
                red_r > 200 && red_g < 60,
                "marker at top-right: {red_r},{red_g}"
            );
            let (black_r, _) = at(1, 14);
            assert!(black_r < 60, "bottom-left should be dark");
        }
        // Without the tag the image stays 16x8 with the block in the top-left.
        assert_eq!(image_info(&plain).unwrap(), (16, 8, "jpeg"));
    }

    #[test]
    fn jpeg_truncated_headers_is_corrupt_not_panic() {
        let data = gradient_rgb(64, 48);
        let bytes = encode_jpeg(64, 48, JpegColor::Rgb, &data, false);
        let result = decode_image(&bytes[..bytes.len() / 3]);
        match result {
            Ok(img) => assert_eq!(
                img.rgba.len(),
                64 * 48 * 4,
                "tolerated truncation keeps size"
            ),
            Err(e) => assert_eq!(e.code, "media-corrupt"),
        }
        assert_eq!(code_of(decode_image(&bytes[..6])), "media-corrupt");
    }

    // ---- BMP

    #[test]
    fn bmp_24bit_bottom_up_exact() {
        // Image rows: top = red, green; bottom = blue, white. Stored bottom row first, padded.
        let pixels = [
            255u8, 0, 0, 255, 255, 255, 0, 0, // bottom row: blue, white (BGR) + pad
            0, 0, 255, 0, 255, 0, 0, 0, // top row: red, green (BGR) + pad
        ];
        let bytes = bmp_bytes(2, 2, 24, 0, 0, &[], &[], &pixels);
        let img = decode_image(&bytes).unwrap();
        assert_eq!((img.width, img.height), (2, 2));
        assert_eq!(
            img.rgba,
            vec![
                255, 0, 0, 255, 0, 255, 0, 255, // red, green
                0, 0, 255, 255, 255, 255, 255, 255, // blue, white
            ]
        );
    }

    #[test]
    fn bmp_32bit_top_down_ignores_alpha_byte() {
        // Height -2: stored top row first. BGRA order. BI_RGB alpha is not meaningful.
        let pixels = [
            0u8, 0, 255, 0, 0, 255, 0, 128, // red (alpha 0), green (alpha 128)
            255, 0, 0, 0, 255, 255, 255, 0, // blue, white
        ];
        let bytes = bmp_bytes(2, -2, 32, 0, 0, &[], &[], &pixels);
        let img = decode_image(&bytes).unwrap();
        assert_eq!(
            img.rgba,
            vec![
                255, 0, 0, 255, 0, 255, 0, 255, //
                0, 0, 255, 255, 255, 255, 255, 255,
            ]
        );
    }

    #[test]
    fn bmp_32bit_bitfields_reads_alpha_mask() {
        // BITMAPINFOHEADER with BI_BITFIELDS: R, G, B masks follow the header. The fourth
        // mask (alpha) is read only from V4+ headers, so this file gets opaque alpha.
        let mut after = Vec::new();
        after.extend_from_slice(&0x00FF_0000u32.to_le_bytes()); // R
        after.extend_from_slice(&0x0000_FF00u32.to_le_bytes()); // G
        after.extend_from_slice(&0x0000_00FFu32.to_le_bytes()); // B
        let mut pixels = Vec::new();
        // A=0x80, R=0x10, G=0x20, B=0x30 (alpha bits ignored here)
        pixels.extend_from_slice(&0x8010_2030u32.to_le_bytes());
        // R=0, G=0xFF, B=0
        pixels.extend_from_slice(&0x0000_FF00u32.to_le_bytes());
        let bytes = bmp_bytes(2, -1, 32, 3, 0, &after, &[], &pixels);
        let img = decode_image(&bytes).unwrap();
        assert_eq!(img.rgba, vec![0x10, 0x20, 0x30, 255, 0, 255, 0, 255]);

        // A V4-sized header (DIB size 56) carries the alpha mask as the fourth mask at offset
        // 66. With it present the alpha channel is taken from the pixel.
        let mut after_v4 = after.clone();
        after_v4.extend_from_slice(&0xFF00_0000u32.to_le_bytes());
        let mut v4 = bmp_bytes(2, -1, 32, 3, 0, &after_v4, &[], &pixels);
        v4[14..18].copy_from_slice(&56u32.to_le_bytes());
        let v4_img = decode_image(&v4).unwrap();
        assert_eq!(v4_img.rgba, vec![0x10, 0x20, 0x30, 0x80, 0, 255, 0, 0]);
    }

    #[test]
    fn bmp_8bit_indexed_with_palette_and_out_of_range_index() {
        // Palette entries are BGRA: red, green, blue.
        let palette = [0u8, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0, 0];
        // Bottom-up 3x2: stored first row is the bottom image row [2, 7, 1], padded.
        // Top image row is [0, 1, 2], padded.
        let pixels = [2u8, 7, 1, 0, 0, 1, 2, 0];
        let bytes = bmp_bytes(3, 2, 8, 0, 3, &[], &palette, &pixels);
        let img = decode_image(&bytes).unwrap();
        assert_eq!(
            img.rgba,
            vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, // top: red green blue
                0, 0, 255, 255, 0, 0, 0, 255, 0, 255, 0, 255, // bottom: blue, black, green
            ]
        );
    }

    #[test]
    fn bmp_truncated_and_unsupported_variants() {
        let pixels = [0u8; 12];
        let full = bmp_bytes(2, 2, 24, 0, 0, &[], &[], &pixels);
        assert_eq!(
            code_of(decode_image(&full[..full.len() - 4])),
            "media-corrupt"
        );
        assert_eq!(code_of(decode_image(&full[..30])), "media-corrupt");

        let four_bit = bmp_bytes(2, 2, 4, 0, 0, &[], &[], &[0u8; 8]);
        assert_eq!(code_of(decode_image(&four_bit)), "media-unsupported");

        let rle = bmp_bytes(2, 2, 8, 1, 0, &[], &[0u8; 1024], &[0u8; 8]);
        assert_eq!(code_of(decode_image(&rle)), "media-unsupported");

        let mut os2 = vec![0u8; 54];
        os2[0..2].copy_from_slice(b"BM");
        os2[14..18].copy_from_slice(&12u32.to_le_bytes());
        assert_eq!(code_of(decode_image(&os2)), "media-unsupported");
    }

    // ---- sniffing, info and robustness

    #[test]
    fn unknown_and_recognised_but_unsupported_formats() {
        assert_eq!(code_of(decode_image(b"")), "media-corrupt");
        assert_eq!(
            code_of(decode_image(b"hello world, not an image")),
            "media-corrupt"
        );
        let mut webp = b"RIFF\0\0\0\0WEBPVP8 ".to_vec();
        webp.extend_from_slice(&[0; 16]);
        assert_eq!(code_of(decode_image(&webp)), "media-unsupported");
        assert_eq!(
            code_of(decode_image(b"GIF89a\x01\x00\x01\x00")),
            "media-unsupported"
        );
        assert_eq!(
            code_of(decode_image(b"II*\0\x08\0\0\0")),
            "media-unsupported"
        );
        let mut avif = vec![0u8, 0, 0, 0x1C];
        avif.extend_from_slice(b"ftypavif");
        avif.extend_from_slice(&[0; 16]);
        assert_eq!(code_of(decode_image(&avif)), "media-unsupported");
    }

    #[test]
    fn image_info_agrees_with_decode_for_every_format() {
        let png = png_bytes(
            5,
            3,
            png::ColorType::Rgb,
            png::BitDepth::Eight,
            &[7u8; 45],
            None,
            None,
        );
        let jpeg = encode_jpeg(40, 24, JpegColor::Rgb, &gradient_rgb(40, 24), false);
        let bmp = bmp_bytes(4, 2, 24, 0, 0, &[], &[], &[9u8; 24]);
        for (bytes, format) in [(png, "png"), (jpeg, "jpeg"), (bmp, "bmp")] {
            let (w, h, name) = image_info(&bytes).unwrap();
            let img = decode_image(&bytes).unwrap();
            assert_eq!((w, h, name), (img.width, img.height, format));
        }
    }

    #[test]
    fn random_bytes_never_panic() {
        let prefixes: [&[u8]; 4] = [b"", &PNG_SIGNATURE, &[0xFF, 0xD8, 0xFF], b"BM"];
        for seed in 0..300u64 {
            let body = lcg_bytes(seed, (seed as usize * 7) % 200);
            for prefix in prefixes {
                let mut bytes = prefix.to_vec();
                bytes.extend_from_slice(&body);
                let _ = decode_image(&bytes);
                let _ = image_info(&bytes);
            }
        }
    }

    #[test]
    fn channel_scales_small_masks() {
        assert_eq!(channel(0b111, 0b111), 255);
        assert_eq!(channel(0b1, 0b1), 255);
        assert_eq!(channel(0xFF00_0000, 0xFF00_0000), 255);
        assert_eq!(channel(0x0000_FF00, 0x0000_FF00), 255);
        assert_eq!(channel(0x12, 0), 0);
    }

    #[test]
    fn orientation_mapping_for_all_eight_values() {
        // Source 3x2 with labels a b c / d e f, one byte per pixel as the red channel.
        let labels: Vec<u8> = (0u8..6).flat_map(|v| [v, 0, 0, 255]).collect();
        let (a, b, c, d, e, f) = (0u8, 1, 2, 3, 4, 5);
        let expect: [(u16, Vec<u8>, u32, u32); 8] = [
            (1, vec![a, b, c, d, e, f], 3, 2),
            (2, vec![c, b, a, f, e, d], 3, 2),
            (3, vec![f, e, d, c, b, a], 3, 2),
            (4, vec![d, e, f, a, b, c], 3, 2),
            (5, vec![a, d, b, e, c, f], 2, 3),
            (6, vec![d, a, e, b, f, c], 2, 3),
            (7, vec![f, c, e, b, d, a], 2, 3),
            (8, vec![c, f, b, e, a, d], 2, 3),
        ];
        for (orientation, order, ow, oh) in expect {
            let (out, w, h) = apply_orientation(&labels, 3, 2, orientation);
            assert_eq!((w, h), (ow, oh), "orientation {orientation}");
            let got: Vec<u8> = out.chunks(4).map(|p| p[0]).collect();
            assert_eq!(got, order, "orientation {orientation}");
        }
    }
    /// Real-file check. Set `KINEMA_MEDIA_IMAGE` to a PNG, JPEG or BMP to run it; without the
    /// variable the test returns immediately.
    #[test]
    fn real_image_file_from_env_if_set() {
        let Some(path) = std::env::var_os("KINEMA_MEDIA_IMAGE") else {
            return;
        };
        let path = std::path::PathBuf::from(path);
        let bytes = std::fs::read(&path).unwrap();
        let img = decode_image(&bytes).unwrap_or_else(|e| panic!("{}: {e:?}", path.display()));
        assert_eq!(img.rgba.len(), img.width as usize * img.height as usize * 4);
        assert_eq!(
            image_info(&bytes).unwrap(),
            (img.width, img.height, image_info(&bytes).unwrap().2)
        );
        println!(
            "{}: {}x{} {}",
            path.display(),
            img.width,
            img.height,
            image_info(&bytes).unwrap().2
        );
    }
}
