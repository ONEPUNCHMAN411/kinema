//! FFV1, the lossless video of film archives (RFC 9043, version 3), RGB with or without transparency, 8 to 16 bits a channel.
//! Every frame stands alone and is cut into slices, each with a checksum of its own, so slices are coded side by side and damage
//! stays where it is.

/// Checksum of the format: polynomial 04C11DB7, from the top bit down, nothing turned over.
pub fn crc(data: &[u8]) -> u32 { static T: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new(); let t = T.get_or_init(|| std::array::from_fn(|i| { let mut c = (i as u32) << 24; for _ in 0..8 { c = if c >> 31 == 1 { (c << 1) ^ 0x04C1_1DB7 } else { c << 1 }; } c })); data.iter().fold(0, |c, b| (c << 8) ^ t[((c >> 24) as u8 ^ b) as usize]) }

struct Tables { one: [u8; 256], zero: [u8; 256] }
fn tables() -> &'static Tables { static T: std::sync::OnceLock<Tables> = std::sync::OnceLock::new(); T.get_or_init(|| { let one = 1i64 << 32; let factor = (0.05 * one as f64) as i64; let max = 256 - 8; let mut o = [0u8; 256]; let mut last = 0i64; let mut p = one / 2; for _ in 0..128 { let mut p8 = (256 * p + one / 2) >> 32; if p8 <= last { p8 = last + 1; } if last > 0 && last < 256 && p8 <= max { o[last as usize] = p8 as u8; } p += ((one - p) * factor + one / 2) >> 32; last = p8; } for i in 256 - max..=max { if o[i as usize] != 0 { continue; } let mut p = (i * one + 128) >> 8; p += ((one - p) * factor + one / 2) >> 32; let mut p8 = (256 * p + one / 2) >> 32; if p8 <= i { p8 = i + 1; } if p8 > max { p8 = max; } o[i as usize] = p8 as u8; } let mut z = [0u8; 256]; for i in 1..255 { z[i] = (256u16.wrapping_sub(u16::from(o[256 - i]))) as u8; } Tables { one: o, zero: z } }) }

/// The range coder.
struct Coder { low: u32, range: u32, held: i32, run: u32, out: Vec<u8>, t: &'static Tables }
impl Coder {
    fn new() -> Coder { Coder { low: 0, range: 0xFF00, held: -1, run: 0, out: Vec::new(), t: tables() } }
    #[inline] fn shift(&mut self) { while self.range < 0x100 { if self.held < 0 { self.held = (self.low >> 8) as i32; } else if self.low <= 0xFF00 { self.out.push(self.held as u8); for _ in 0..self.run { self.out.push(0xFF); } self.run = 0; self.held = (self.low >> 8) as i32; } else if self.low >= 0x10000 { self.out.push((self.held + 1) as u8); for _ in 0..self.run { self.out.push(0); } self.run = 0; self.held = ((self.low >> 8) & 0xFF) as i32; } else { self.run += 1; } self.low = (self.low & 0xFF) << 8; self.range <<= 8; } }
    #[inline] fn bit(&mut self, s: &mut u8, b: bool) { let r = (self.range * u32::from(*s)) >> 8; if b { self.low += self.range - r; self.range = r; *s = self.t.one[*s as usize]; } else { self.range -= r; *s = self.t.zero[*s as usize]; } self.shift(); }
    #[inline] fn number(&mut self, s: &mut [u8; 32], v: i32, signed: bool) { if v == 0 { self.bit(&mut s[0], true); return; } let a = v.unsigned_abs(); let e = 31 - a.leading_zeros() as usize; self.bit(&mut s[0], false); for i in 0..e { self.bit(&mut s[1 + i.min(9)], true); } self.bit(&mut s[1 + e.min(9)], false); for i in (0..e).rev() { self.bit(&mut s[22 + i.min(9)], a >> i & 1 == 1); } if signed { self.bit(&mut s[11 + e.min(10)], v < 0); } }
    /// `mark`: slices end with one more bit that says so.
    fn end(mut self, mark: bool) -> Vec<u8> { if mark { let mut s = 129; self.bit(&mut s, false); } self.range = 0xFF; self.low += 0xFF; self.shift(); self.range = 0xFF; self.shift(); self.out }
}

/// Differences are sorted into 11 kinds; their first places are part of the file.
const STEPS: [usize; 5] = [1, 2, 5, 13, 34]; // from here on the kind is one higher
fn kinds() -> [i32; 256] { let mut q = [0i32; 256]; for i in 1..128 { q[i] = STEPS.iter().filter(|s| i >= **s).count() as i32; } for i in 1..128 { q[256 - i] = -q[i]; } q[128] = -q[127]; q }

#[derive(Clone, Copy)]
pub struct Spec { pub w: usize, pub h: usize, pub bits: u32, pub alpha: bool, /** Slices along each side. */ pub cut: usize }
impl Spec {
    /// The record a file needs once, before any frame.
    pub fn record(&self) -> Vec<u8> {
        let mut c = Coder::new(); let mut s = [128u8; 32]; for v in [3, 4, 1, 1, self.bits as i32] { c.number(&mut s, v, false); } let mut b = s[0]; c.bit(&mut b, true); s[0] = b; c.number(&mut s, 0, false); c.number(&mut s, 0, false); let mut b = s[0]; c.bit(&mut b, self.alpha); s[0] = b; c.number(&mut s, self.cut as i32 - 1, false); c.number(&mut s, self.cut as i32 - 1, false); c.number(&mut s, 1, false);
        for k in 0..5 { let mut t = [128u8; 32]; if k < 3 { let mut last = 0; for i in STEPS { c.number(&mut t, (i - last) as i32 - 1, false); last = i; } c.number(&mut t, (128 - last) as i32 - 1, false); } else { c.number(&mut t, 127, false); } } let mut b = s[0]; c.bit(&mut b, false); s[0] = b; c.number(&mut s, 1, false); c.number(&mut s, 1, false); let mut o = c.end(false); let k = crc(&o); o.extend(k.to_be_bytes()); o
    }
    /// One picture: RGBA, 16 bits each, taken down to `bits`.
    pub fn frame(&self, px: &[u16]) -> Vec<u8> {
        let n = self.cut * self.cut; let next = std::sync::atomic::AtomicUsize::new(0); let done: Vec<std::sync::Mutex<Vec<u8>>> = (0..n).map(|_| std::sync::Mutex::new(vec![])).collect(); let hands = std::thread::available_parallelism().map_or(4, std::num::NonZero::get).min(n);
        std::thread::scope(|s| for _ in 0..hands { s.spawn(|| loop { let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed); if i >= n { break; } *done[i].lock().expect("slice") = self.slice(px, i); }); }); let mut o = Vec::new(); for d in done { o.extend(d.into_inner().expect("slice")); } o
    }
    fn slice(&self, px: &[u16], i: usize) -> Vec<u8> {
        let (sx, sy) = (i % self.cut, i / self.cut); let (x0, x1) = (self.w * sx / self.cut, self.w * (sx + 1) / self.cut); let (y0, y1) = (self.h * sy / self.cut, self.h * (sy + 1) / self.cut); let w = x1 - x0; let mut c = Coder::new(); if i == 0 { let mut s = 128; c.bit(&mut s, true); }
        let mut s = [128u8; 32]; for v in [sx, sy, 0, 0] { c.number(&mut s, v as i32, false); } let groups = 2 + usize::from(self.alpha); for _ in 0..groups { c.number(&mut s, 0, false); } c.number(&mut s, 3, false); c.number(&mut s, 0, false); c.number(&mut s, 0, false);
        let planes = 3 + usize::from(self.alpha); let q = kinds(); let mut states = vec![vec![[128u8; 32]; 666]; groups]; let mut rows = vec![vec![[0i32; 2]; w + 3]; planes]; // [now, before], one place in
        let down = 16 - self.bits; let round = if down > 0 { 1u32 << (down - 1) } else { 0 }; let most = (1u32 << self.bits) - 1; let take = |v: u16| -> i32 { if down == 0 { i32::from(v) } else { (((u32::from(v) * most) + 32767) / 65535) as i32 } }; let _ = round; let off = 1i32 << self.bits; let bits = self.bits + 1; let swap = (9..=15).contains(&self.bits) && !self.alpha;
        for y in y0..y1 {
            for r in rows.iter_mut() { for v in r.iter_mut() { v[1] = v[0]; } }
            for x in 0..w { let p = &px[(y * self.w + x0 + x) * 4..][..4]; let (r, g, b) = (take(p[0]), take(p[1]), take(p[2])); // The odd order of 9 to 15 bits is how it was first done and so it stays.
                let (y_, u, v) = if swap { let (u, v) = (g - b, r - b); (b + ((u + v) >> 2), u, v) } else { let (u, v) = (b - g, r - g); (g + ((u + v) >> 2), u, v) }; rows[0][x + 1][0] = y_; rows[1][x + 1][0] = u + off; rows[2][x + 1][0] = v + off; if self.alpha { rows[3][x + 1][0] = take(p[3]); } }
            for (k, r) in rows.iter_mut().enumerate() {
                // Left of the picture stands the first pixel of the line above, right of it the last one again.
                r[0][0] = r[1][1]; let e = r[w][1]; r[w + 1][1] = e; let st = &mut states[k.div_ceil(2)];
                for x in 1..=w { let (l, t, lt, rt) = (r[x - 1][0], r[x][1], r[x - 1][1], r[x + 1][1]); let at = |v: i32| q[(v & 255) as usize]; let mut ctx = at(l - lt) + 11 * at(lt - t) + 121 * at(t - rt); let guess = l.min(t).max(l.max(t).min(l + t - lt)); let mut d = r[x][0] - guess; if ctx < 0 { ctx = -ctx; d = -d; } let sh = 32 - bits; d = (d << sh) >> sh; c.number(&mut st[ctx as usize], d, true); }
            }
        }
        let mut o = c.end(true); let n = o.len() as u32; o.extend(&n.to_be_bytes()[1..]); o.push(0); let k = crc(&o); o.extend(k.to_be_bytes()); o
    }
}
