//! Pictures that know how far away their light comes from: any number of places in depth for each pixel, each a slab with a
//! nearest and farthest distance, a cover and a colour. They can be put into one another: a plane inside a cloud, a title in the smoke.
use crate::{exr::{half_to_f32, unfilter, unrle, In}, image::{Image, Px}};
use std::collections::BTreeMap;

/// One slab of a pixel: distance along the view, cover, premultiplied colour.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Slab { pub near: f32, pub far: f32, pub cover: f32, pub rgb: [f32; 3] }
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Deep { pub w: usize, pub h: usize, /** Where each pixel's slabs start; one more at the end. */ pub starts: Vec<u32>, pub slabs: Vec<Slab> }
impl Deep { pub fn at(&self, x: usize, y: usize) -> &[Slab] { let i = y * self.w + x; &self.slabs[self.starts[i] as usize..self.starts[i + 1] as usize] } }

/// Read a deep scanline EXR (no compression, RLE or ZIPS, the kinds the format allows and programs write).
pub fn read(bytes: &[u8]) -> Result<Deep, String> {
    let mut r = In(bytes, 0); if r.i32()? != 20_000_630 { return Err("not an OpenEXR file".into()); } let flags = r.i32()?; if flags & 0x800 == 0 { return Err("this EXR has no depth in it; write one with kc render --exr deep".into()); } if flags & 0x1000 != 0 { return Err("several pictures in one deep file are not supported".into()); }
    let (mut list, mut pack, mut win, mut kind): (Vec<(String, i32)>, u8, [i32; 4], String) = (vec![], 0, [0; 4], String::new());
    loop { let name = r.text()?; if name.is_empty() { break; } r.text()?; let size = usize::try_from(r.i32()?).map_err(|_| "EXR attribute has a negative size")?; let body = r.take(size)?; let mut b = In(body, 0); match name.as_str() { "channels" => loop { let c = b.text()?; if c.is_empty() { break; } let t = b.i32()?; b.take(12)?; list.push((c, t)); }, "compression" => pack = b.take(1)?[0], "dataWindow" => for w in &mut win { *w = b.i32()?; }, "type" => kind = String::from_utf8_lossy(body).into_owned(), _ => {} } }
    if kind != "deepscanline" { return Err(format!("a deep file of type `{kind}` is not supported; write scanlines")); } if pack > 2 { return Err("deep files are read uncompressed, RLE or ZIPS".into()); }
    let side = |a: i32, b: i32| usize::try_from(i64::from(b) - i64::from(a) + 1).ok().filter(|v| (1..=65_536).contains(v)).ok_or("EXR data window is empty or too large"); let (w, h) = (side(win[0], win[2])?, side(win[1], win[3])?);
    let place = |n: &str| list.iter().position(|c| c.0 == n || c.0.ends_with(&format!(".{n}"))); let z = place("Z").ok_or("the deep file has no Z")?; let back = place("ZBack").unwrap_or(z); let a = place("A").ok_or("the deep file has no A")?; let rgb = [place("R"), place("G"), place("B")]; let size_of = |t: i32| if t == 1 { 2usize } else { 4 }; let each: usize = list.iter().map(|c| size_of(c.1)).sum();
    let table: Vec<u64> = (0..h).map(|_| r.take(8).map(|b| u64::from_le_bytes(b.try_into().expect("8 bytes")))).collect::<Result<_, _>>()?; let undo = |body: &[u8], want: usize| -> Result<Vec<u8>, String> { if body.len() == want { return Ok(body.to_vec()); } let mut v = match pack { 1 => unrle(body, want)?, 2 => miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(body, want).map_err(|e| format!("EXR block: {e}"))?, _ => return Err("EXR block has the wrong size".into()) }; if v.len() != want { return Err("EXR block has the wrong size".into()); } Ok(unfilter(&mut v)) };
    let mut rows: Vec<Option<(Vec<u32>, Vec<Slab>)>> = vec![None; h];
    for at in table {
        let mut b = In(bytes, usize::try_from(at).map_err(|_| "bad EXR offset")?.min(bytes.len())); let y = usize::try_from(i64::from(b.i32()?) - i64::from(win[1])).ok().filter(|y| *y < h).ok_or("bad EXR block position")?; let mut n = [0usize; 3]; for v in &mut n { *v = usize::try_from(u64::from_le_bytes(b.take(8)?.try_into().expect("8 bytes"))).map_err(|_| "bad EXR block size")?; }
        if n[2] > 1 << 32 { return Err("a deep line is larger than 4 GB".into()); } let counts = undo(b.take(n[0])?, w * 4)?; let data = undo(b.take(n[1])?, n[2])?; let ends: Vec<u32> = counts.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect(); let total = *ends.last().expect("a pixel") as usize; if total * each != n[2] || ends.windows(2).any(|e| e[1] < e[0]) { return Err("the deep line does not add up".into()); }
        let mut off = 0; let cols: Vec<Vec<f32>> = list.iter().map(|(_, t)| { let s = size_of(*t); let v = data[off..off + s * total].chunks_exact(s).map(|q| if *t == 1 { half_to_f32(u16::from_le_bytes([q[0], q[1]])) } else if *t == 2 { f32::from_le_bytes([q[0], q[1], q[2], q[3]]) } else { u32::from_le_bytes([q[0], q[1], q[2], q[3]]) as f32 }).collect(); off += s * total; v }).collect();
        let mut line: Vec<Slab> = (0..total).map(|i| Slab { near: cols[z][i], far: cols[back][i].max(cols[z][i]), cover: cols[a][i], rgb: rgb.map(|c| c.map_or(0.0, |c| cols[c][i])) }).collect(); let mut from = 0; for e in &ends { line[from..*e as usize].sort_by(|a, b| a.near.total_cmp(&b.near)); from = *e as usize; } rows[y] = Some((ends, line));
    }
    let mut out = Deep { w, h, starts: Vec::with_capacity(w * h + 1), slabs: vec![] }; out.starts.push(0); for r in rows { let (ends, line) = r.ok_or("the deep file misses lines")?; let base = out.slabs.len() as u32; out.starts.extend(ends.iter().map(|e| e + base)); out.slabs.extend(line); } Ok(out)
}
/// Write one, 32-bit, ZIPS.
pub fn write(d: &Deep, strings: &BTreeMap<String, String>) -> Vec<u8> {
    fn attr(h: &mut Vec<u8>, name: &str, kind: &str, body: &[u8]) { for s in [name, kind] { h.extend(s.as_bytes()); h.push(0); } h.extend((body.len() as i32).to_le_bytes()); h.extend(body); }
    let ints = |v: &[i32]| -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).collect() }; let pack = |raw: Vec<u8>| -> Vec<u8> { if raw.is_empty() { return raw; } let mut z: Vec<u8> = raw.iter().step_by(2).chain(raw.iter().skip(1).step_by(2)).copied().collect(); for i in (1..z.len()).rev() { z[i] = z[i].wrapping_sub(z[i - 1]).wrapping_add(128); } let p = miniz_oxide::deflate::compress_to_vec_zlib(&z, 4); if p.len() < raw.len() { p } else { raw } };
    let most = d.starts.windows(2).map(|s| s[1] - s[0]).max().unwrap_or(0); let mut o = ints(&[20_000_630, 2 | 0x800 | if strings.keys().any(|k| k.len() > 31) { 0x400 } else { 0 }]); let mut list = vec![]; for n in ["A", "B", "G", "R", "Z", "ZBack"] { list.extend(n.as_bytes()); list.push(0); list.extend(ints(&[2, 0, 1, 1])); } list.push(0); let win = ints(&[0, 0, d.w as i32 - 1, d.h as i32 - 1]);
    attr(&mut o, "channels", "chlist", &list); attr(&mut o, "chunkCount", "int", &ints(&[d.h as i32])); attr(&mut o, "compression", "compression", &[2]); attr(&mut o, "dataWindow", "box2i", &win); attr(&mut o, "displayWindow", "box2i", &win); attr(&mut o, "lineOrder", "lineOrder", &[0]); attr(&mut o, "maxSamplesPerPixel", "int", &ints(&[most as i32])); attr(&mut o, "pixelAspectRatio", "float", &1f32.to_le_bytes()); attr(&mut o, "screenWindowCenter", "v2f", &[0; 8]); attr(&mut o, "screenWindowWidth", "float", &1f32.to_le_bytes()); for (k, v) in strings { attr(&mut o, k, "string", v.as_bytes()); } attr(&mut o, "type", "string", b"deepscanline"); attr(&mut o, "version", "int", &ints(&[1])); o.push(0);
    let lines: Vec<usize> = (0..d.h).collect(); let blocks = crate::par_map(&lines, |&y| { let (a, b) = (d.starts[y * d.w] as usize, d.starts[(y + 1) * d.w] as usize); let s = &d.slabs[a..b]; let t = pack((0..d.w).flat_map(|x| (d.starts[y * d.w + x + 1] - a as u32).to_le_bytes()).collect()); let get: [fn(&Slab) -> f32; 6] = [|s| s.cover, |s| s.rgb[2], |s| s.rgb[1], |s| s.rgb[0], |s| s.near, |s| s.far]; let v = pack(get.iter().flat_map(|g| s.iter().flat_map(move |s| g(s).to_le_bytes())).collect()); let mut o = (y as i32).to_le_bytes().to_vec(); for n in [t.len(), v.len(), s.len() * 24] { o.extend((n as u64).to_le_bytes()); } o.extend(t); o.extend(v); o });
    let mut at = (o.len() + 8 * d.h) as u64; for b in &blocks { o.extend(at.to_le_bytes()); at += b.len() as u64; } for b in blocks { o.extend(b); } o
}

/// One picture among several that share a space.
pub struct Part<'a> { pub deep: &'a Deep, /** Metres it is pushed away. */ pub push: f32, pub gain: [f32; 3], /** Only hides what is behind it. */ pub hold: bool }
/// Everything between two distances, seen from the front. `card`: a flat picture standing at one distance.
pub fn flatten(parts: &[Part<'_>], card: Option<(&Image, f32)>, near: f32, far: f32) -> Result<Image, String> {
    let (w, h) = parts.first().map(|p| (p.deep.w, p.deep.h)).or(card.map(|c| (c.0.w, c.0.h))).ok_or("nothing to join")?; if parts.iter().any(|p| (p.deep.w, p.deep.h) != (w, h)) || card.is_some_and(|c| (c.0.w, c.0.h) != (w, h)) { return Err("all pictures must be the same size".into()); }
    Ok(Image::build(w, h, |x, y| pixel(parts.iter().flat_map(|p| p.deep.at(x, y).iter().map(|s| (Slab { near: s.near + p.push, far: s.far + p.push, cover: s.cover, rgb: std::array::from_fn(|c| s.rgb[c] * p.gain[c]) }, p.hold))).chain(card.map(|(c, z)| { let p = c.at(x, y); (Slab { near: z, far: z, cover: p[3], rgb: [p[0], p[1], p[2]] }, false) })).collect(), near, far)))
}
/// The part of a slab's cover that a share of its depth has: smoke dims by the same share for every step.
fn share(cover: f32, t: f32) -> f32 { if cover >= 1.0 { 1.0 } else { 1.0 - (1.0 - cover).powf(t) } }
fn pixel(mut s: Vec<(Slab, bool)>, near: f32, far: f32) -> Px {
    s.retain(|(s, _)| s.far >= near && s.near <= far && (s.cover > 0.0 || s.rgb != [0.0; 3])); if s.is_empty() { return [0.0; 4]; }
    // Where any slab begins or ends the others are cut, so that what overlaps is mixed and not stacked.
    let mut cuts: Vec<f32> = s.iter().flat_map(|(s, _)| [s.near, s.far]).chain([near, far]).filter(|z| *z >= near && *z <= far && z.is_finite()).collect(); cuts.sort_by(f32::total_cmp); cuts.dedup();
    let mut out = [0.0f32; 4]; let mut left = 1.0f32; let mut hidden = 1.0f32;
    let mut lay = |list: &[(f32, [f32; 3], bool)]| { if list.is_empty() || left <= 0.0 { return; } let all = 1.0 - list.iter().map(|l| 1.0 - l.0.min(1.0)).product::<f32>(); let weight = |a: f32| if a >= 1.0 { 1e6 } else { -(1.0 - a).ln() }; let sum: f32 = list.iter().map(|l| weight(l.0)).sum(); let mut c = [0.0f32; 3]; let mut own = 0.0; for (a, rgb, hold) in list { let k = if *a > 0.0 && sum > 0.0 { weight(*a) / sum * all / a } else { 1.0 }; if !hold { for q in 0..3 { c[q] += rgb[q] * k; } own += a * k; } } for q in 0..3 { out[q] += left * c[q]; } out[3] += left * own; left *= 1.0 - all; hidden *= 1.0 - all; };
    for i in 0..cuts.len() {
        // What is thin and stands exactly here, then the slabs up to the next cut.
        let z = cuts[i]; let here: Vec<_> = s.iter().filter(|(s, _)| s.near == s.far && s.near == z).map(|(s, h)| (s.cover, s.rgb, *h)).collect(); lay(&here);
        if let Some(&next) = cuts.get(i + 1) { let list: Vec<_> = s.iter().filter(|(s, _)| s.far > s.near && s.near <= z && s.far >= next).map(|(s, h)| { let t = (next - z) / (s.far - s.near); let a = share(s.cover, t); let k = if s.cover > 0.0 && s.cover < 1.0 { a / s.cover } else { t }; (if s.cover >= 1.0 { 1.0 } else { a }, s.rgb.map(|v| v * k), *h) }).collect(); lay(&list); }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn one(list: &[&[Slab]]) -> Deep { let mut d = Deep { w: list.len(), h: 1, starts: vec![0], slabs: vec![] }; for l in list { d.slabs.extend(*l); d.starts.push(d.slabs.len() as u32); } d }
    fn slab(near: f32, far: f32, cover: f32, v: f32) -> Slab { Slab { near, far, cover, rgb: [v * cover; 3] } }
    #[test]
    fn files_come_back_the_same() { let d = one(&[&[slab(1.0, 2.0, 0.5, 0.7), slab(3.0, 3.0, 1.0, 0.1)], &[], &[slab(9.0, 9.5, 0.25, 4.0)]]); assert_eq!(read(&write(&d, &BTreeMap::new())).unwrap(), d); let f = write(&d, &BTreeMap::new()); for cut in 0..f.len() { assert!(read(&f[..cut]).is_err()); } }
    #[test]
    fn a_title_stands_in_the_smoke() {
        // Smoke from 2 to 4 m that lets a quarter through; a white card in the middle loses half on the way.
        let smoke = one(&[&[slab(2.0, 4.0, 0.75, 0.2)]]); let card = Image::new(1, 1, [1.0; 4]); let p = |z: f32| flatten(&[Part { deep: &smoke, push: 0.0, gain: [1.0; 3], hold: false }], Some((&card, z)), 0.0, 1e9).unwrap().at(0, 0);
        assert!((p(1.0)[0] - 1.0).abs() < 1e-5); assert!((p(3.0)[0] - (0.5 * 0.2 + 0.5)).abs() < 1e-4, "{:?}", p(3.0)); assert!((p(5.0)[0] - (0.75 * 0.2 + 0.25)).abs() < 1e-4);
        // Alone it is what it was, and cutting it in two and laying the halves over each other changes nothing.
        let alone = |a, b| flatten(&[Part { deep: &smoke, push: 0.0, gain: [1.0; 3], hold: false }], None, a, b).unwrap().at(0, 0); let (all, f, b) = (alone(0.0, 1e9), alone(0.0, 2.7), alone(2.7, 1e9)); assert!((all[3] - 0.75).abs() < 1e-6); for c in 0..4 { assert!((f[c] + (1.0 - f[3]) * b[c] - all[c]).abs() < 1e-5); }
    }
    #[test]
    fn smoke_mixes_whichever_comes_first_in_the_list() { let (a, b) = (one(&[&[slab(1.0, 3.0, 0.5, 1.0)]]), one(&[&[slab(2.0, 4.0, 0.6, 0.0)]])); let part = |d| Part { deep: d, push: 0.0, gain: [1.0; 3], hold: false }; let (p, q) = (flatten(&[part(&a), part(&b)], None, 0.0, 1e9).unwrap(), flatten(&[part(&b), part(&a)], None, 0.0, 1e9).unwrap()); for c in 0..4 { assert!((p.at(0, 0)[c] - q.at(0, 0)[c]).abs() < 1e-6); } assert!((p.at(0, 0)[3] - 0.8).abs() < 1e-5); let held = flatten(&[part(&a), Part { hold: true, ..part(&b) }], None, 0.0, 1e9).unwrap().at(0, 0); assert!((held[0] - p.at(0, 0)[0]).abs() < 1e-6 && held[3] < 0.5); }
}
