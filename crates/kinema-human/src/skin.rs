//! Skin and eyes as pictures: colour from the CC0 skins, mixed and evened out; pores, creases and oil made here.
use crate::body::Spec;
use crate::data::*;
use crate::v::*;
use kinema_sim::par;
use std::path::Path;

#[derive(Clone)]
pub struct Pic { pub w: usize, pub h: usize, pub v: Vec<[f32; 4]> }
pub fn lin(x: f32) -> f32 { if x <= 0.040_45 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) } }
pub fn enc(x: f32) -> f32 { let x = x.clamp(0.0, 1.0); if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 } }
impl Pic {
    /// A PNG, in linear light with its transparency.
    pub fn read(p: &Path, linear: bool) -> Res<Pic> {
        let mut d = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?)); d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let bad = |e: png::DecodingError| format!("{}: {e}", p.display()); let mut r = d.read_info().map_err(bad)?; let mut b = vec![0; r.output_buffer_size()]; let i = r.next_frame(&mut b).map_err(bad)?; let n = i.color_type.samples(); let table: Vec<f32> = (0..256).map(|x| if linear { x as f32 / 255.0 } else { lin(x as f32 / 255.0) }).collect();
        Ok(Pic { w: i.width as usize, h: i.height as usize, v: b[..i.buffer_size()].chunks_exact(n).map(|c| { let t = |k: usize| table[usize::from(c[k])]; match n { 1 => [t(0), t(0), t(0), 1.0], 2 => [t(0), t(0), t(0), f32::from(c[1]) / 255.0], 3 => [t(0), t(1), t(2), 1.0], _ => [t(0), t(1), t(2), f32::from(c[3]) / 255.0] } }).collect() })
    }
    pub fn at(&self, u: f32, v: f32) -> [f32; 4] {
        let (x, y) = (u.rem_euclid(1.0) * self.w as f32 - 0.5, v.rem_euclid(1.0) * self.h as f32 - 0.5); let (i, j) = (x.floor(), y.floor()); let (a, b) = (x - i, y - j); let g = |i: f32, j: f32| self.v[(j as i64).clamp(0, self.h as i64 - 1) as usize * self.w + (i as i64).clamp(0, self.w as i64 - 1) as usize];
        let (p, q, r, s) = (g(i, j), g(i + 1.0, j), g(i, j + 1.0), g(i + 1.0, j + 1.0)); std::array::from_fn(|k| (p[k] * (1.0 - a) + q[k] * a) * (1.0 - b) + (r[k] * (1.0 - a) + s[k] * a) * b)
    }
    pub fn jpg(&self, linear: bool, q: u8) -> Vec<u8> { let mut b = vec![0u8; self.v.len() * 3]; let w = self.w; par::chunks(&mut b, w * 3, |y, row| { for x in 0..w { let p = self.v[y * w + x]; for k in 0..3 { row[x * 3 + k] = ((if linear { p[k].clamp(0.0, 1.0) } else { enc(p[k]) }) * 255.0 + 0.5) as u8; } } }); let mut out = vec![]; let e = jpeg_encoder::Encoder::new(&mut out, q); e.encode(&b, w as u16, self.h as u16, jpeg_encoder::ColorType::Rgb).expect("a picture fits"); out }
    pub fn png(&self) -> Vec<u8> { let mut b = vec![0u8; self.v.len() * 4]; let w = self.w; par::chunks(&mut b, w * 4, |y, row| { for x in 0..w { let p = self.v[y * w + x]; for k in 0..3 { row[x * 4 + k] = (enc(p[k]) * 255.0 + 0.5) as u8; } row[x * 4 + 3] = (p[3].clamp(0.0, 1.0) * 255.0 + 0.5) as u8; } }); let mut out = vec![]; { let mut e = png::Encoder::new(&mut out, w as u32, self.h as u32); e.set_color(png::ColorType::Rgba); e.set_depth(png::BitDepth::Eight); let mut wr = e.write_header().expect("header"); wr.write_image_data(&b).expect("data"); } out }
    /// Box blur, three times, of the points that count (`v[3]` is their weight).
    pub fn soft(&self, r: usize) -> Pic {
        let mut a = self.clone(); for p in &mut a.v { for k in 0..3 { p[k] *= p[3]; } } let (w, h) = (a.w, a.h);
        for _ in 0..3 { for turn in 0..2 { let (n, m) = if turn == 0 { (h, w) } else { (w, h) }; let src = &a; let lines: Vec<Vec<[f32; 4]>> = par::map(n, |j| { let get = |i: usize| if turn == 0 { src.v[j * w + i] } else { src.v[i * w + j] }; let mut s = [0.0f64; 4]; let mut out = vec![[0.0; 4]; m]; for i in 0..r.min(m) { let p = get(i); for k in 0..4 { s[k] += f64::from(p[k]); } } for i in 0..m { if i + r < m { let p = get(i + r); for k in 0..4 { s[k] += f64::from(p[k]); } } if i > r { let p = get(i - r - 1); for k in 0..4 { s[k] -= f64::from(p[k]); } } out[i] = std::array::from_fn(|k| (s[k] / (2 * r + 1) as f64) as f32); } out }); let mut v = vec![[0.0; 4]; w * h]; if turn == 0 { par::chunks(&mut v, w, |y, row| row.copy_from_slice(&lines[y])); } else { par::chunks(&mut v, w, |y, row| for x in 0..w { row[x] = lines[x][y]; }); } a.v = v; } }
        for p in &mut a.v { let s = 1.0 / p[3].max(1e-6); for k in 0..3 { p[k] *= s; } } a
    }
}
fn grey(p: [f32; 4]) -> f32 { 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2] }

/// Where hair grows on the head, 0 to 1, in the body's picture: read from the skins that paint it darkest.
pub fn scalp(d: &Data) -> Res<Pic> {
    let mut sum: Option<Pic> = None; let files = ["young_african_female/young_darkskinned_female_diffuse.png", "middleage_african_male/middleage_darkskinned_male_diffuse.png", "old_african_female/old_darkskinned_female_diffuse.png"];
    for f in files { let mut p = Pic::read(&d.at.join("assets/skins").join(f), false)?; for q in &mut p.v { let g = grey(*q); q[0] = 1.0 - step(0.009, 0.026, g); q[3] = 1.0; } let p = p.soft(9); match &mut sum { None => sum = Some(p), Some(s) => for (a, b) in s.v.iter_mut().zip(&p.v) { a[0] += b[0]; } } }
    let mut s = sum.ok_or("no skins")?; let (w, h) = (s.w, s.h); for (i, p) in s.v.iter_mut().enumerate() { let (u, v) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32); let head = u > 0.63 && (0.16..0.86).contains(&v); p[0] = if head { step(0.3, 0.75, p[0] / files.len() as f32) } else { 0.0 }; p[1] = p[0]; p[2] = p[0]; } Ok(s)
}

/// The body laid flat in its picture: which triangle covers each point.
struct Laid<'a> { points: &'a [V3], normals: &'a [V3], tris: Vec<([u32; 3], [[f32; 2]; 3])> }
/// The pictures of the skin: colour, bumps, and gloss (green is roughness).
pub struct Maps { pub colour: Pic, pub bumps: Pic, pub gloss: Pic }

pub struct Marks { pub mouth: V3, pub nose: V3, pub eyes: [V3; 2], pub chin: V3, pub top: V3 }
/// `points` and `faces` are the whole skin before anything is hidden by clothes.
pub fn paint(d: &Data, s: &Spec, m: &Poly, normals: &[V3], marks: &Marks, hair: Option<V3>, brow: V3) -> Res<Maps> {
    // The nearest CC0 skins, by share.
    let n = s.skin.size; let from = s.mix(); let years = s.age; let old = step(30.0, 75.0, years); let ages = if old < 0.5 { [("young", 1.0 - old * 2.0), ("middleage", old * 2.0)] } else { [("middleage", 2.0 - old * 2.0), ("old", old * 2.0 - 1.0)] };
    let sex = if s.gender < 0.5 { "female" } else { "male" }; let mut sum = Pic { w: 2048, h: 2048, v: vec![[0.0; 4]; 2048 * 2048] };
    for (k, race) in ["african", "asian", "caucasian"].iter().enumerate() { for (a, wa) in ages { let w = from[k] * wa; if w < 0.02 { continue; } let dir = d.at.join("assets/skins").join(format!("{a}_{race}_{sex}")); let f = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten().map(|e| e.path()).find(|p| p.to_string_lossy().ends_with(".png") && p.to_string_lossy().contains("diffuse")).ok_or("a skin without a picture")?; let p = Pic::read(&f, false)?; let t = Pic { w: 2048, h: 2048, v: par::map(2048 * 2048, |i| if p.w == 2048 { p.v[i] } else { p.at((i % 2048) as f32 / 2048.0, (i / 2048) as f32 / 2048.0) }) }; for (q, r) in sum.v.iter_mut().zip(&t.v) { for c in 0..3 { q[c] += w * r[c].max(1e-4).ln(); } q[3] += w; } } }
    for p in &mut sum.v { for c in 0..3 { p[c] = (p[c] / p[3].max(1e-6)).exp(); } p[3] = 1.0; }
    let hairy = scalp(d)?; let near = sum.soft(5); let wide = { let mut t = sum.clone(); for (p, h) in t.v.iter_mut().zip(&hairy.v) { p[3] = (1.0 - h[0]).max(1e-3); } t.soft(70) };
    // One even tone of the whole skin.
    let mut mean = [0.0f32; 3]; let mut count = 0.0; for y in (300..1500).step_by(7) { for x in (500..1000).step_by(7) { let p = sum.v[y * 2048 + x]; for c in 0..3 { mean[c] += p[c]; } count += 1.0; } } let mean = mul(mean, 1.0 / count);
    let mut tris = vec![]; for f in &m.faces { for k in 1..f.len() - 1 { let c = [f[0], f[k], f[k + 1]]; tris.push((c.map(|x| x.0), c.map(|x| m.uv[x.1 as usize]))); } }
    let laid = Laid { points: &m.points, normals, tris };
    let bands = 64; let tall = n.div_ceil(bands); let mut per: Vec<Vec<u32>> = vec![vec![]; bands]; for (i, (_, t)) in laid.tris.iter().enumerate() { let (a, b) = (t.iter().map(|p| p[1]).fold(9.0, f32::min) * n as f32, t.iter().map(|p| p[1]).fold(-9.0, f32::max) * n as f32); for band in ((a - 1.0).max(0.0) as usize / tall)..=((b + 1.0).max(0.0) as usize / tall).min(bands - 1) { per[band].push(i as u32); } }
    let lines = s.skin.lines.unwrap_or(step(25.0, 80.0, years)); let brown = step(0.2, 0.05, grey([mean[0], mean[1], mean[2], 1.0]));
    // Height in millimetres, colour factor, gloss, and the size of a point in millimetres.
    #[derive(Clone, Copy, Default)] struct Spot { high: f32, gloss: f32, tint: [f32; 3], mm: [f32; 2], on: bool }
    let mut spots = vec![Spot::default(); n * n];
    par::chunks(&mut spots, tall * n, |band, rows| for &t in &per[band] {
        let (idx, uv) = &laid.tris[t as usize]; let q = uv.map(|p| [p[0] * n as f32 - 0.5, p[1] * n as f32 - 0.5]); let area = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]); if area.abs() < 1e-9 { continue; }
        let p = idx.map(|i| laid.points[i as usize]); let nn = idx.map(|i| laid.normals[i as usize]); let (e1, e2) = (sub(p[1], p[0]), sub(p[2], p[0])); let du = mul(add(mul(e1, q[2][1] - q[0][1]), mul(e2, q[0][1] - q[1][1])), 1000.0 / area); let dv = mul(add(mul(e1, q[0][0] - q[2][0]), mul(e2, q[1][0] - q[0][0])), 1000.0 / area); let mm = [len(du).clamp(0.02, 5.0), len(dv).clamp(0.02, 5.0)];
        let y0 = (q.iter().map(|p| p[1]).fold(f32::MAX, f32::min) - 1.0).floor().max((band * tall) as f32) as usize; let y1 = (q.iter().map(|p| p[1]).fold(f32::MIN, f32::max) + 1.0).ceil().min(((band + 1) * tall).min(n) as f32 - 1.0); let x0 = (q.iter().map(|p| p[0]).fold(f32::MAX, f32::min) - 1.0).floor().max(0.0) as usize; let x1 = (q.iter().map(|p| p[0]).fold(f32::MIN, f32::max) + 1.0).ceil().min(n as f32 - 1.0); if y1 < y0 as f32 || x1 < x0 as f32 { continue; }
        let slack = 1.0 / (area.abs().sqrt() + 1.0);
        for y in y0..=y1 as usize { for x in x0..=x1 as usize { let (fx, fy) = (x as f32, y as f32); let b = ((fx - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (fy - q[0][1])) / area; let c = ((q[1][0] - q[0][0]) * (fy - q[0][1]) - (fx - q[0][0]) * (q[1][1] - q[0][1])) / area; let a = 1.0 - b - c; let inside = a >= 0.0 && b >= 0.0 && c >= 0.0; if !inside && (a < -slack || b < -slack || c < -slack) { continue; } let o = &mut rows[(y - band * tall) * n + x]; if o.on && !inside { continue; }
            let at = add(add(mul(p[0], a), mul(p[1], b)), mul(p[2], c)); let nm = unit(add(add(mul(nn[0], a), mul(nn[1], b)), mul(nn[2], c))); *o = Spot { on: inside, mm, ..feel(at, nm, marks, lines, s.skin.oily) }; } }
        fn feel(p: V3, n: V3, m: &Marks, lines: f32, oily: f32) -> Spot {
            let mm = mul(p, 1000.0); let to_nose = len(sub(p, m.nose)); let front = step(-0.1, 0.4, n[2]); let face = step(0.13, 0.08, len(sub(p, mix(m.nose, m.eyes[0], 0.3)))) * front;
            let cheek = step(0.075, 0.03, to_nose) * front; let brow_high = 0.5 * (m.eyes[0][1] + m.eyes[1][1]) + 0.02; let forehead = face * step(brow_high, brow_high + 0.02, p[1]);
            let lip = { let q = sub(p, m.mouth); step(1.15, 0.8, ((q[0] / 0.027).powi(2) + (q[1] / 0.011).powi(2)).sqrt()) * front };
            // Pores: small pits, closer and deeper beside the nose.
            let w = [noise(mul(mm, 0.7)), noise(add(mul(mm, 0.7), [31.0, 7.0, 3.0])), noise(add(mul(mm, 0.7), [5.0, 77.0, 9.0]))]; let q = mad(mm, w, 0.22); let (a, _, id) = cells(mul(q, 1.0 / 1.05)); let big = 0.4 + 0.6 * ((id >> 7) & 255) as f32 / 255.0; let pore = -step(0.42, 0.05, a) * big * (0.035 + 0.11 * cheek + 0.03 * forehead) * (1.0 - lip);
            // The net of fine lines all skin has.
            let (a, b, _) = cells(mul(q, 1.0 / 1.5)); let net = -step(0.22, 0.0, b - a) * (0.042 + 0.012 * (1.0 - face)) * (1.0 - lip); let (a, b, _) = cells(mul(q, 1.0 / 0.62)); let net2 = -step(0.2, 0.0, b - a) * 0.016;
            let soft = noise(mul(mm, 0.16)) * 0.07 + noise(mul(mm, 0.45)) * 0.03;
            // Lines on the lips run up and down; on an older forehead across.
            let groove = { let x = mm[0] + noise(mul(mm, 0.35)) * 0.9; let k = x / 1.25; let f = (k - k.floor() - 0.5).abs() * 2.0; -step(0.55, 1.0, f) * (0.06 + 0.05 * noise([k.floor() * 3.7, mm[1] * 0.2, 0.0])) * lip };
            let across = { let y = mm[1] + noise(mul(mm, 0.03)) * 5.0 + noise(mul(mm, 0.2)) * 0.8; let k = y / 9.0; let f = (k - k.floor() - 0.5).abs() * 2.0; -step(0.8, 1.0, f) * 0.28 * lines * forehead * (0.6 + 0.4 * noise(mul(mm, 0.05))) };
            let crows = { let mut s = 0.0; for e in m.eyes { let d = sub(p, [e[0] + 0.014 * e[0].signum(), e[1] - 0.002, e[2] - 0.004]); let out = d[0] * e[0].signum(); let r = len(d); if out > 0.002 && r < 0.032 { let an = (d[1] / out.max(1e-4)).atan() * 4.2 + noise(mul(mm, 0.12)) * 0.5; let f = (an - an.floor() - 0.5).abs() * 2.0; s -= step(0.72, 1.0, f) * step(0.032, 0.012, r) * step(0.002, 0.008, out) * 0.3 * lines; } } s };
            let shine = 0.52 - 0.13 * oily * cheek - 0.1 * oily * forehead - 0.14 * lip + 0.05 * noise(mul(mm, 0.25)) + 0.04 * noise(mul(mm, 1.1)) - pore * 1.0 - net * 0.8;
            Spot { high: pore + net + net2 + soft + groove + across + crows, gloss: shine.clamp(0.2, 0.9), tint: [1.0; 3], mm: [1.0; 2], on: true }
        }
    });
    // Colour at full size: evened light, the tone asked for, and a little life of its own.
    let uneven = |i: usize| -> (f32, f32) { let (x, y) = ((i % n) as f32 / n as f32, (i / n) as f32 / n as f32); (x, y) }; let tone = s.skin.tone; let freckles = s.skin.freckles;
    let creases: Vec<f32> = { let g = |p: &Pic, x: f32, y: f32| grey(p.at(x, y)).max(1e-4); par::map(n * n, |i| { let (x, y) = uneven(i); let h = hairy.at(x, y)[0]; let r = (g(&sum, x, y) / g(&near, x, y)).ln(); r.clamp(-0.5, 0.35) * 0.32 * (1.0 - h) * (0.5 + 0.7 * lines) }) };
    let colour = Pic { w: n, h: n, v: par::map(n * n, |i| {
        let (x, y) = uneven(i); let c = sum.at(x, y); let w = wide.at(x, y); let h = hairy.at(x, y)[0]; let sp = spots[i];
        // The painted light and shade of the wide area go halfway back to the even tone; the scalp to skin with roots.
        let lw = grey(w); let le = grey([mean[0], mean[1], mean[2], 1.0]); let even = (le / lw).powf(0.45); let mut o: V3 = std::array::from_fn(|k| c[k] * even);
        let sk: V3 = std::array::from_fn(|k| w[k] * even * (0.93 + 0.07 * (c[k] / near.at(x, y)[k]).clamp(0.4, 1.6))); let roots = hair.map_or(sk, |t| mix(sk, t, 0.45)); o = mix(o, roots, h);
        // Darker and lighter as pigment does it: blue goes first, red last.
        for (k, e) in [0.62f32, 1.0, 1.32].iter().enumerate() { o[k] = o[k].max(1e-4).powf(1.0) * (-tone * 0.95 * e).exp(); }
        let red = s.skin.blush * 0.35; o = [o[0] * (1.0 + red * 0.12), o[1] * (1.0 - red * 0.35), o[2] * (1.0 - red * 0.3)];
        let _ = brow; let _ = brown;
        // Pits and creases hold shade and pigment; the tone itself is never quite even.
        let shade = 1.0 + (sp.high * 1.7).clamp(-0.3, 0.12); let q = [x * 240.0, y * 240.0, 0.0]; let patch = 1.0 + 0.035 * noise(q) + 0.03 * noise(mul(q, 3.1)); let ruddy = 0.04 * noise(add(mul(q, 1.7), [40.0, 9.0, 2.0])); o = [o[0] * shade.sqrt() * patch, o[1] * shade * patch * (1.0 - ruddy), o[2] * shade * patch * (1.0 - ruddy)]; for k in 0..3 { o[k] *= sp.tint[k]; } [o[0].min(0.9), o[1].min(0.85), o[2].min(0.82), 1.0] }) };
    let colour = if freckles > 0.0 { let mut c = colour; freckle(&mut c, &laid, marks, freckles, n); c } else { colour };
    let high = |x: i64, y: i64, or: usize| { let i = (y.clamp(0, n as i64 - 1) as usize) * n + x.clamp(0, n as i64 - 1) as usize; if spots[i].mm[0] > 0.0 { (spots[i].high + creases[i], i) } else { (spots[or].high + creases[or], or) } };
    let bumps = Pic { w: n, h: n, v: par::map(n * n, |i| { let s = spots[i]; if s.mm[0] == 0.0 { return [0.5, 0.5, 1.0, 1.0]; } let (x, y) = ((i % n) as i64, (i / n) as i64); let gx = (high(x + 1, y, i).0 - high(x - 1, y, i).0) / (2.0 * s.mm[0]); let gy = (high(x, y + 1, i).0 - high(x, y - 1, i).0) / (2.0 * s.mm[1]); let m = unit([-(gx * 1.5).clamp(-1.5, 1.5), (gy * 1.5).clamp(-1.5, 1.5), 1.0]); [m[0] * 0.5 + 0.5, m[1] * 0.5 + 0.5, m[2] * 0.5 + 0.5, 1.0] }) };
    let half = n / 2; let gloss = Pic { w: half, h: half, v: par::map(half * half, |i| { let j = (i / half) * 2 * n + (i % half) * 2; let g = spots[j].gloss; let h = hairy.at((i % half) as f32 / half as f32, (i / half) as f32 / half as f32)[0]; let g = if g == 0.0 { 0.55 } else { g * (1.0 - h) + 0.62 * h }; [1.0, g, 0.0, 1.0] }) };
    // Past its outline the skin goes on: a picture read a little beside a seam, or at a smaller size, must not find black there.
    let mut colour = colour;
    let inside: Vec<bool> = par::map(n * n, |i| { let (x, y) = ((i % n) as i64, (i / n) as i64); [(0, 0), (4, 0), (-4, 0), (0, 4), (0, -4), (3, 3), (-3, 3), (3, -3), (-3, -3)].iter().all(|(a, b)| { let (c, e) = (x + a, y + b); c >= 0 && e >= 0 && c < n as i64 && e < n as i64 && spots[e as usize * n + c as usize].mm[0] > 0.0 }) });
    grow(&mut colour, &inside);
    Ok(Maps { colour, bumps, gloss })
}
/// Fills what is not `inside` from what is: averages at half, a quarter ... of the size, read back from the finest that knows anything.
fn grow(p: &mut Pic, inside: &[bool]) {
    let mut levels: Vec<(usize, usize, Vec<[f32; 4]>)> = vec![(p.w, p.h, p.v.iter().zip(inside).map(|(c, i)| if *i { [c[0], c[1], c[2], 1.0] } else { [0.0; 4] }).collect())];
    while let Some((w, h, v)) = levels.last().filter(|l| l.0 > 1 && l.1 > 1) {
        let (a, b) = (w / 2, h / 2);
        let next = par::map(a * b, |i| { let (x, y) = (i % a * 2, i / a * 2); let mut s = [0.0f32; 4]; for k in [y * w + x, y * w + x + 1, (y + 1) * w + x, (y + 1) * w + x + 1] { let q = v[k]; if q[3] > 0.0 { for c in 0..3 { s[c] += q[c]; } s[3] += 1.0; } } if s[3] > 0.0 { [s[0] / s[3], s[1] / s[3], s[2] / s[3], 1.0] } else { s } });
        levels.push((a, b, next));
    }
    let n = p.w;
    p.v = par::map(p.v.len(), |i| { if inside[i] { return p.v[i]; } let (x, y) = (i % n, i / n); for (k, (w, h, v)) in levels.iter().enumerate().skip(1) { let q = v[(y >> k).min(h - 1) * w + (x >> k).min(w - 1)]; if q[3] > 0.0 { return [q[0], q[1], q[2], 1.0]; } } p.v[i] });
}
#[cfg(test)]
mod grown {
    use super::*;
    #[test]
    fn colour_goes_on_past_an_outline() {
        let n = 64; let inside: Vec<bool> = (0..n * n).map(|i| (20..40).contains(&(i % n)) && (20..40).contains(&(i / n))).collect();
        let mut p = Pic { w: n, h: n, v: inside.iter().map(|i| if *i { [0.8, 0.5, 0.4, 1.0] } else { [0.0, 0.0, 0.0, 1.0] }).collect() };
        grow(&mut p, &inside);
        assert!(p.v.iter().all(|c| (c[0] - 0.8).abs() < 1e-4 && (c[2] - 0.4).abs() < 1e-4));
    }
}
fn freckle(c: &mut Pic, laid: &Laid, m: &Marks, much: f32, n: usize) {
    let mut r = Dice::new(77); let total = laid.tris.len(); for _ in 0..(much * 5000.0) as usize { let (i, uv) = &laid.tris[(r.one() * total as f32) as usize % total]; let p = laid.points[i[0] as usize]; let near = step(0.09, 0.03, len(sub(p, m.nose))) + 0.12 * step(m.chin[1] - 0.5, m.chin[1], p[1]); if r.one() > near { continue; } let (a, b) = (r.one(), r.one()); let (a, b) = if a + b > 1.0 { (1.0 - a, 1.0 - b) } else { (a, b) }; let q: [f32; 2] = std::array::from_fn(|k| (uv[0][k] + (uv[1][k] - uv[0][k]) * a + (uv[2][k] - uv[0][k]) * b) * n as f32); let size = (0.6 + 1.6 * r.one() * r.one()) * n as f32 / 1024.0; let deep = 0.15 + 0.4 * r.one(); let k = size.ceil() as i64 + 1;
        for y in -k..=k { for x in -k..=k { let (px, py) = (q[0] as i64 + x, q[1] as i64 + y); if px < 0 || py < 0 || px >= n as i64 || py >= n as i64 { continue; } let d = ((x * x + y * y) as f32).sqrt() / size * (1.0 + 0.3 * noise([px as f32 * 0.4, py as f32 * 0.4, 0.0])); let w = step(1.0, 0.4, d) * deep; let o = &mut c.v[py as usize * n + px as usize]; o[0] *= 1.0 - 0.4 * w; o[1] *= 1.0 - 0.72 * w; o[2] *= 1.0 - 0.85 * w; } } }
}

pub const EYE_COLOURS: [(&str, V3, V3); 9] = [("brown", [0.105, 0.045, 0.016], [0.19, 0.085, 0.03]), ("darkbrown", [0.03, 0.014, 0.007], [0.075, 0.034, 0.015]), ("amber", [0.22, 0.1, 0.025], [0.34, 0.17, 0.05]), ("hazel", [0.12, 0.105, 0.045], [0.23, 0.11, 0.035]), ("green", [0.095, 0.14, 0.075], [0.19, 0.16, 0.06]), ("blue", [0.09, 0.17, 0.27], [0.24, 0.31, 0.36]), ("lightblue", [0.2, 0.3, 0.4], [0.36, 0.42, 0.46]), ("grey", [0.17, 0.2, 0.22], [0.29, 0.3, 0.3]), ("bluegreen", [0.09, 0.19, 0.2], [0.24, 0.26, 0.17])];
/// An eyeball's picture. The middle is the pupil; the edge of the iris lies at a quarter of the width from it.
pub fn eye(colour: &str, pupil: f32, age: f32, n: usize) -> Res<Pic> {
    let (_, outer, inner) = EYE_COLOURS.iter().find(|c| c.0 == colour).ok_or_else(|| format!("no eye colour {colour}; there are {}", EYE_COLOURS.map(|c| c.0).join(", ")))?;
    let tired = step(20.0, 80.0, age);
    Ok(Pic { w: n, h: n, v: par::map(n * n, |i| {
        let (x, y) = ((i % n) as f32 / n as f32 - 0.5, (i / n) as f32 / n as f32 - 0.5); let r = (x * x + y * y).sqrt() * 4.0; let a = y.atan2(x); let (ca, sa) = (a.cos(), a.sin());
        // White of the eye: warm, darker and redder away from the front, with veins.
        let v = |k: f32, s: f32| { let p = [ca * k + noise([x * 14.0, y * 14.0, s]) * 0.8, sa * k + noise([x * 14.0, y * 14.0, s + 5.0]) * 0.8, r * 0.7 + s]; let t = noise(p).abs(); step(0.055, 0.0, t) * step(1.15, 1.9, r) }; let vein = 0.5 * v(7.0, 1.0) + 0.35 * v(13.0, 4.0) * step(0.0, 0.4, noise([x * 6.0, y * 6.0, 9.0])); let back = step(1.1, 2.0, r);
        let mut white = [0.6 - 0.06 * back - 0.05 * tired, 0.535 - 0.14 * back - 0.08 * tired, 0.49 - 0.16 * back - 0.12 * tired]; for (k, t) in [0.12f32, 0.62, 0.6].iter().enumerate() { white[k] *= 1.0 - t * vein * 0.75; } let clump = 1.0 + 0.05 * noise([x * 18.0, y * 18.0, 3.0]); let white = mul(white, clump);
        // Iris: fibres from the pupil outwards, a ring near the pupil, pits, and a dark rim.
        let t = ((r - pupil) / (1.0 - pupil)).clamp(0.0, 1.0); let bend = noise([ca * 3.0, sa * 3.0, r * 2.0]) * 0.12; let (cb, sb) = ((a + bend).cos(), (a + bend).sin()); let fine = noise([cb * 38.0, sb * 38.0, r * 1.6]) * 0.6 + noise([cb * 78.0, sb * 78.0, r * 2.4]) * 0.5; let thick = noise([cb * 13.0, sb * 13.0, r * 2.2]); let ring = 0.32 + 0.05 * noise([ca * 5.0, sa * 5.0, 2.0]);
        let c = mix(*inner, *outer, step(ring - 0.12, ring + 0.22, t + 0.1 * thick)); let bright = (1.0 + 0.62 * fine + 0.35 * thick) * (0.75 + 0.55 * step(0.0, 0.35, t)) * (1.0 + 0.4 * step(0.09, 0.0, (t - ring).abs())); let pit = step(0.33, 0.62, noise([cb * 9.0, sb * 9.0, t * 4.0 + 7.0])) * step(0.95, 0.6, t) * step(0.15, 0.4, t); let mut iris = mul(c, (bright * (1.0 - 0.6 * pit)).max(0.12) * 0.62); iris = mul(iris, 1.0 - 0.78 * step(0.8, 1.0, t)); let hole = step(pupil - 0.015, pupil + 0.012, r + 0.008 * fine); iris = mix([0.0015; 3], iris, hole);
        let o = mix(iris, white, step(0.95, 1.07, r + 0.015 * noise([ca * 6.0, sa * 6.0, 0.0]))); [o[0], o[1], o[2], 1.0] }) })
}
