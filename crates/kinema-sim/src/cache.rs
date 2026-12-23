//! Results on disk: one small file a frame and a `cache.json` that says what is in them. A frame is a set of
//! named number blocks (points, faces, speeds, densities), so liquids, smoke, sand and debris share a reader.
//!
//! Layout of a frame before compression: "KSF1", length of the header (u32), header (JSON), then the blocks,
//! each starting on a multiple of 8. Numbers are little-endian. Blocks of more than one byte per number are
//! stored as differences to the item before, all low bytes first: that halves the compressed size.

use serde_json::{json, Value};

pub struct Block { pub name: String, pub kind: &'static str, pub width: usize, pub low: Vec<f32>, pub high: Vec<f32>, pub shape: Vec<usize>, pub raw: Vec<u8> }

#[derive(Default)]
pub struct Frame { pub blocks: Vec<Block>, pub facts: serde_json::Map<String, Value> }

/// Differences between items `width` numbers wide, then byte planes.
fn pack(v: &[u32], width: usize, bytes: usize) -> Vec<u8> {
    let n = v.len();
    let mut out = vec![0u8; n * bytes];
    for i in 0..n {
        let d = if i >= width { v[i].wrapping_sub(v[i - width]) } else { v[i] };
        // Small steps down should be small numbers too.
        let s = if bytes == 2 { let s = d as u16 as i16; u32::from(((s << 1) ^ (s >> 15)) as u16) } else { let s = d as i32; ((s << 1) ^ (s >> 31)) as u32 };
        for b in 0..bytes { out[b * n + i] = (s >> (8 * b)) as u8; }
    }
    out
}

impl Frame {
    fn push(&mut self, name: &str, kind: &'static str, width: usize, low: Vec<f32>, high: Vec<f32>, raw: Vec<u8>) { self.blocks.push(Block { name: name.into(), kind, width, low, high, shape: vec![], raw }); }
    /// Numbers with 16 bits between the lowest and the highest of each column.
    pub fn fine(&mut self, name: &str, width: usize, v: &[f32]) {
        let (mut lo, mut hi) = (vec![f32::MAX; width], vec![f32::MIN; width]);
        for c in v.chunks_exact(width) { for k in 0..width { lo[k] = lo[k].min(c[k]); hi[k] = hi[k].max(c[k]); } }
        if v.is_empty() { lo.fill(0.0); hi.fill(1.0); }
        let q: Vec<u32> = v.iter().enumerate().map(|(i, x)| { let k = i % width; ((x - lo[k]) / (hi[k] - lo[k]).max(1e-20) * 65535.0).round().clamp(0.0, 65535.0) as u32 }).collect();
        self.push(name, "u16", width, lo, hi, pack(&q, width, 2));
    }
    pub fn points(&mut self, name: &str, v: &[[f32; 3]]) { self.fine(name, 3, v.as_flattened()); }
    /// Numbers from -1 to 1 in 8 bits.
    pub fn unit(&mut self, name: &str, width: usize, v: &[f32]) { let raw = v.iter().map(|x| (x * 127.0).round().clamp(-127.0, 127.0) as i8 as u8).collect(); self.push(name, "i8", width, vec![], vec![], raw); }
    /// Numbers from 0 to `top` in 8 bits.
    pub fn coarse(&mut self, name: &str, width: usize, v: &[f32], top: f32) { let raw = v.iter().map(|x| (x / top * 255.0).round().clamp(0.0, 255.0) as u8).collect(); self.push(name, "u8", width, vec![0.0; width], vec![top; width], raw); }
    pub fn numbers(&mut self, name: &str, width: usize, v: &[u32]) { self.push(name, "u32", width, vec![], vec![], pack(v, width, 4)); }
    /// A box of numbers from 0 to `top`. Stored as the difference to what the neighbours before it promise
    /// (Lorenzo's guess in three directions): smooth smoke packs several times smaller.
    pub fn volume(&mut self, name: &str, shape: [usize; 3], low: [f32; 3], high: [f32; 3], v: &[f32], top: f32) {
        self.coarse(name, 1, v, top);
        let b = self.blocks.last_mut().expect("block");
        let [x, y, z] = shape;
        let old = std::mem::take(&mut b.raw);
        let mut new = vec![0u8; old.len()];
        crate::par::chunks(&mut new, x * y, |k, o| for (i, n) in o.iter_mut().enumerate() {
            let at = |a: usize, c: usize, e: usize| if (i % x) >= a && (i / x) >= c && k >= e { old[(k - e) * x * y + i - c * x - a] } else { 0 };
            let guess = at(1, 0, 0).wrapping_add(at(0, 1, 0)).wrapping_add(at(0, 0, 1)).wrapping_sub(at(1, 1, 0)).wrapping_sub(at(1, 0, 1)).wrapping_sub(at(0, 1, 1)).wrapping_add(at(1, 1, 1));
            let r = at(0, 0, 0).wrapping_sub(guess) as i8;
            *n = ((r << 1) ^ (r >> 7)) as u8;
        });
        debug_assert_eq!(x * y * z, new.len());
        b.raw = new;
        b.kind = "v8";
        b.shape = shape.to_vec();
        self.facts.insert(format!("{name}.box"), json!([low, high]));
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut at = 0;
        let head: Vec<Value> = self.blocks.iter().map(|b| { let v = json!({"name": b.name, "type": b.kind, "width": b.width, "low": b.low, "high": b.high, "shape": b.shape, "at": at, "bytes": b.raw.len()}); at += b.raw.len().next_multiple_of(8); v }).collect();
        let mut h = json!({"blocks": head, "facts": self.facts}).to_string().into_bytes();
        while !(h.len() + 8).is_multiple_of(8) { h.push(b' '); }
        let mut out = Vec::with_capacity(at + h.len() + 8);
        out.extend(b"KSF1");
        out.extend((h.len() as u32).to_le_bytes());
        out.extend(h);
        for b in &self.blocks { out.extend(&b.raw); while out.len() % 8 != 0 { out.push(0); } }
        out
    }
    pub fn packed(&self) -> Vec<u8> { miniz_oxide::deflate::compress_to_vec_zlib(&self.bytes(), 5) }
}
