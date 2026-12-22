//! OpenEXR scanline files, from the published layout. Reads single-part files with none, RLE, ZIPS or
//! ZIP compression (what Kinema, Blender, Nuke and Resolve write by default or on request); writes ZIP.

use std::collections::BTreeMap;

/// Channels by name, each `width * height` samples, top row first.
#[derive(Debug, Clone, Default)]
pub struct Exr {
    pub width: usize,
    pub height: usize,
    pub channels: BTreeMap<String, Vec<f32>>,
    pub strings: BTreeMap<String, String>,
    /// x, y of red, green, blue and white, when the file says.
    pub chromaticities: Option<[f32; 8]>,
}

pub fn half_to_f32(h: u16) -> f32 {
    let (sign, exp, man) = (u32::from(h >> 15) << 31, u32::from(h >> 10) & 31, u32::from(h) & 1023);
    match exp {
        0 => {
            let v = man as f32 * (1.0 / 16_777_216.0);
            if sign != 0 { -v } else { v }
        }
        31 => f32::from_bits(sign | 0x7f80_0000 | (man << 13)),
        _ => f32::from_bits(sign | ((exp + 112) << 23) | (man << 13)),
    }
}

/// Nearest half, ties to even; too large becomes infinity.
pub fn f32_to_half(v: f32) -> u16 {
    let b = v.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let a = b & 0x7fff_ffff;
    if a > 0x7f80_0000 {
        return sign | 0x7e00;
    }
    if a >= 0x477f_f000 {
        return sign | 0x7c00;
    }
    if a < 0x3880_0000 {
        // Subnormal half: scale to units of 2^-24 and round.
        return sign | (f32::from_bits(a) * 16_777_216.0).round_ties_even() as u16;
    }
    let r = a - 0x3800_0000;
    let half = (r >> 13) as u16;
    let rest = r & 0x1fff;
    sign | (half + u16::from(rest > 0x1000 || (rest == 0x1000 && half & 1 == 1)))
}

pub(crate) struct In<'a>(pub(crate) &'a [u8], pub(crate) usize);

impl<'a> In<'a> {
    pub(crate) fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.1.checked_add(n).filter(|&e| e <= self.0.len()).ok_or("EXR file ends early")?;
        let s = &self.0[self.1..end];
        self.1 = end;
        Ok(s)
    }
    pub(crate) fn i32(&mut self) -> Result<i32, String> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().expect("4 bytes")))
    }
    pub(crate) fn text(&mut self) -> Result<String, String> {
        let len = self.0[self.1..].iter().take(256).position(|&b| b == 0).ok_or("EXR name is not terminated")?;
        let s = String::from_utf8_lossy(self.take(len)?).into_owned();
        self.1 += 1;
        Ok(s)
    }
}

pub(crate) fn unfilter(z: &mut [u8]) -> Vec<u8> {
    for i in 1..z.len() {
        z[i] = z[i].wrapping_add(z[i - 1]).wrapping_sub(128);
    }
    let mid = z.len().div_ceil(2);
    (0..z.len()).map(|i| if i & 1 == 0 { z[i / 2] } else { z[mid + i / 2] }).collect()
}

pub(crate) fn unrle(data: &[u8], size: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(size);
    let mut r = In(data, 0);
    while r.1 < data.len() && out.len() < size {
        let n = r.take(1)?[0] as i8;
        if n < 0 {
            out.extend_from_slice(r.take(-i32::from(n) as usize)?);
        } else {
            let v = r.take(1)?[0];
            out.resize(out.len() + n as usize + 1, v);
        }
    }
    if out.len() == size { Ok(out) } else { Err("EXR run-length block has the wrong size".into()) }
}

pub fn read(bytes: &[u8]) -> Result<Exr, String> {
    let mut r = In(bytes, 0);
    if r.i32()? != 20_000_630 {
        return Err("not an OpenEXR file".into());
    }
    let flags = r.i32()?;
    if flags & 0x800 != 0 {
        return Err("this EXR holds depth; read it with the `deep` node".into());
    }
    if flags & 0x1200 != 0 {
        return Err("tiled and multi-part EXR files are not supported; write a single-part scanline file".into());
    }
    let mut out = Exr::default();
    let mut list: Vec<(String, i32)> = Vec::new();
    let (mut compression, mut window) = (0u8, [0i32; 4]);
    loop {
        let name = r.text()?;
        if name.is_empty() {
            break;
        }
        let kind = r.text()?;
        let size = usize::try_from(r.i32()?).map_err(|_| "EXR attribute has a negative size")?;
        let body = r.take(size)?;
        let mut b = In(body, 0);
        match (name.as_str(), kind.as_str()) {
            ("channels", _) => loop {
                let c = b.text()?;
                if c.is_empty() {
                    break;
                }
                let ty = b.i32()?;
                b.take(4)?;
                if (b.i32()?, b.i32()?) != (1, 1) {
                    return Err(format!("EXR channel {c} is subsampled, which is not supported"));
                }
                list.push((c, ty));
            },
            ("compression", _) => compression = b.take(1)?[0],
            ("dataWindow", _) => {
                for w in &mut window {
                    *w = b.i32()?;
                }
            }
            ("chromaticities", _) if size == 32 => {
                out.chromaticities = Some(std::array::from_fn(|i| f32::from_le_bytes(body[4 * i..4 * i + 4].try_into().expect("4 bytes"))));
            }
            (_, "string") => {
                out.strings.insert(name, String::from_utf8_lossy(body).into_owned());
            }
            _ => {}
        }
    }
    let lines = match compression {
        0..=2 => 1,
        3 => 16,
        c => return Err(format!("EXR compression {} is not supported; save with ZIP", ["none", "RLE", "ZIPS", "ZIP", "PIZ", "PXR24", "B44", "B44A", "DWAA", "DWAB"].get(usize::from(c)).unwrap_or(&"unknown"))),
    };
    let side = |lo: i32, hi: i32| usize::try_from(i64::from(hi) - i64::from(lo) + 1).ok().filter(|v| (1..=65_536).contains(v)).ok_or("EXR data window is empty or too large");
    let (w, h) = (side(window[0], window[2])?, side(window[1], window[3])?);
    let size_of = |ty: i32| if ty == 1 { 2 } else { 4 };
    let row: usize = list.iter().map(|c| w * size_of(c.1)).sum();
    if row.saturating_mul(h) > 16 << 30 {
        return Err("EXR image is larger than 16 GB".into());
    }
    let mut planes: Vec<Vec<f32>> = list.iter().map(|_| vec![0.0; w * h]).collect();
    let blocks = h.div_ceil(lines);
    let table: Vec<u64> = (0..blocks).map(|_| r.take(8).map(|b| u64::from_le_bytes(b.try_into().expect("8 bytes")))).collect::<Result<_, _>>()?;
    for at in table {
        let mut b = In(bytes, usize::try_from(at).map_err(|_| "bad EXR offset")?.min(bytes.len()));
        let y0 = usize::try_from(i64::from(b.i32()?) - i64::from(window[1])).ok().filter(|&y| y < h).ok_or("bad EXR block position")?;
        let size = usize::try_from(b.i32()?).map_err(|_| "bad EXR block size")?;
        let body = b.take(size)?;
        let rows = lines.min(h - y0);
        let want = row * rows;
        let raw = if size == want {
            body.to_vec()
        } else {
            let mut z = match compression {
                1 => unrle(body, want)?,
                2 | 3 => miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(body, want).map_err(|e| format!("EXR block at row {y0}: {e}"))?,
                _ => return Err("EXR block has the wrong size".into()),
            };
            if z.len() != want {
                return Err(format!("EXR block at row {y0} has the wrong size"));
            }
            unfilter(&mut z)
        };
        let mut p = 0;
        for y in y0..y0 + rows {
            for (plane, (_, ty)) in planes.iter_mut().zip(&list) {
                let step = size_of(*ty);
                for (v, s) in plane[y * w..(y + 1) * w].iter_mut().zip(raw[p..p + w * step].chunks_exact(step)) {
                    *v = match ty {
                        1 => half_to_f32(u16::from_le_bytes([s[0], s[1]])),
                        2 => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
                        _ => u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32,
                    };
                }
                p += w * step;
            }
        }
    }
    (out.width, out.height) = (w, h);
    out.channels = list.into_iter().map(|c| c.0).zip(planes).collect();
    Ok(out)
}

/// Half-float ZIP file with every channel of `img`.
pub fn write(img: &Exr) -> Vec<u8> {
    fn attr(h: &mut Vec<u8>, name: &str, kind: &str, body: &[u8]) {
        for s in [name, kind] {
            h.extend_from_slice(s.as_bytes());
            h.push(0);
        }
        h.extend_from_slice(&(body.len() as i32).to_le_bytes());
        h.extend_from_slice(body);
    }
    let (w, h) = (img.width, img.height);
    let long = img.channels.keys().chain(img.strings.keys()).any(|k| k.len() > 31);
    let mut out = Vec::new();
    out.extend_from_slice(&20_000_630i32.to_le_bytes());
    out.extend_from_slice(&(2i32 | if long { 0x400 } else { 0 }).to_le_bytes());
    let mut list = Vec::new();
    for name in img.channels.keys() {
        list.extend_from_slice(name.as_bytes());
        list.push(0);
        for v in [1i32, 0, 1, 1] {
            list.extend_from_slice(&v.to_le_bytes());
        }
    }
    list.push(0);
    let window: Vec<u8> = [0, 0, w as i32 - 1, h as i32 - 1].iter().flat_map(|v| v.to_le_bytes()).collect();
    attr(&mut out, "channels", "chlist", &list);
    if let Some(c) = img.chromaticities {
        attr(&mut out, "chromaticities", "chromaticities", &c.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>());
    }
    attr(&mut out, "compression", "compression", &[3]);
    attr(&mut out, "dataWindow", "box2i", &window);
    attr(&mut out, "displayWindow", "box2i", &window);
    attr(&mut out, "lineOrder", "lineOrder", &[0]);
    attr(&mut out, "pixelAspectRatio", "float", &1f32.to_le_bytes());
    attr(&mut out, "screenWindowCenter", "v2f", &[0; 8]);
    attr(&mut out, "screenWindowWidth", "float", &1f32.to_le_bytes());
    for (k, v) in &img.strings {
        attr(&mut out, k, "string", v.as_bytes());
    }
    out.push(0);
    let starts: Vec<usize> = (0..h).step_by(16).collect();
    let blocks = crate::par_map(&starts, |&y0| {
        let mut raw = Vec::with_capacity(16 * w * 2 * img.channels.len());
        for y in y0..(y0 + 16).min(h) {
            for plane in img.channels.values() {
                raw.extend(plane[y * w..(y + 1) * w].iter().flat_map(|&v| f32_to_half(v).to_le_bytes()));
            }
        }
        let mut z: Vec<u8> = raw.iter().step_by(2).chain(raw.iter().skip(1).step_by(2)).copied().collect();
        for i in (1..z.len()).rev() {
            z[i] = z[i].wrapping_sub(z[i - 1]).wrapping_add(128);
        }
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(&z, 4);
        if packed.len() < raw.len() { packed } else { raw }
    });
    let mut at = (out.len() + 8 * blocks.len()) as u64;
    for b in &blocks {
        out.extend_from_slice(&at.to_le_bytes());
        at += 8 + b.len() as u64;
    }
    for (b, y0) in blocks.iter().zip(starts) {
        out.extend_from_slice(&(y0 as i32).to_le_bytes());
        out.extend_from_slice(&(b.len() as i32).to_le_bytes());
        out.extend_from_slice(b);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_half_survives_and_rounding_is_to_even() {
        for h in 0..=u16::MAX {
            let v = half_to_f32(h);
            if !v.is_nan() {
                assert_eq!(f32_to_half(v), h);
            }
        }
        assert_eq!(f32_to_half(1.0 + 1.0 / 2048.0), 0x3c00);
        assert_eq!(f32_to_half(1.0 + 3.0 / 2048.0), 0x3c02);
        assert_eq!((f32_to_half(65_504.0), f32_to_half(65_520.0)), (0x7bff, 0x7c00));
    }

    #[test]
    fn files_round_trip() {
        let mut a = Exr { width: 33, height: 40, ..Exr::default() };
        a.channels.insert("R".into(), (0..33 * 40).map(|i| half_to_f32((i * 7) as u16)).collect());
        a.channels.insert("diffuse.G".into(), vec![0.5; 33 * 40]);
        a.strings.insert("a_note_with_a_name_longer_than_31".into(), "ok".into());
        let b = read(&write(&a)).unwrap();
        assert_eq!((b.width, b.height, &b.channels, &b.strings), (33, 40, &a.channels, &a.strings));
    }

    #[test]
    fn damaged_files_are_errors_not_panics() {
        let mut a = Exr { width: 20, height: 20, ..Exr::default() };
        a.channels.insert("R".into(), (0..400).map(|i| i as f32).collect());
        let good = write(&a);
        for cut in (0..good.len()).step_by(7) {
            assert!(read(&good[..cut]).is_err());
        }
        for i in (0..good.len()).step_by(3) {
            let mut bad = good.clone();
            bad[i] ^= 0xff;
            let _ = read(&bad);
        }
    }
}
