//! A tree of boxes for tracing light: split where the expected cost of a ray is lowest (binned surface-area
//! heuristic, Wald 2007). Works on any things with a box: triangles, drops, whole objects.

use crate::par;
use crate::shapes::V3;

/// 32 bytes, as the shader reads it. A branch: `a` is its first child, the second follows it, `n` is 0.
/// A leaf: `a` is the first thing in `order`, `n` how many.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Node { pub lo: V3, pub a: u32, pub hi: V3, pub n: u32 }

#[derive(Clone, Copy)]
pub struct Bounds { pub lo: V3, pub hi: V3 }
impl Bounds {
    pub const NONE: Bounds = Bounds { lo: [f32::MAX; 3], hi: [f32::MIN; 3] };
    #[inline(always)]
    pub fn with(self, o: Bounds) -> Bounds { Bounds { lo: std::array::from_fn(|k| self.lo[k].min(o.lo[k])), hi: std::array::from_fn(|k| self.hi[k].max(o.hi[k])) } }
    #[inline(always)]
    pub fn point(self, p: V3) -> Bounds { self.with(Bounds { lo: p, hi: p }) }
    #[inline(always)]
    fn area(self) -> f32 { let d: V3 = std::array::from_fn(|k| (self.hi[k] - self.lo[k]).max(0.0)); d[0] * d[1] + d[1] * d[2] + d[2] * d[0] }
}

pub struct Tree { pub nodes: Vec<Node>, pub order: Vec<u32> }

const BINS: usize = 16;

struct Work { order: Vec<u32>, first: usize, all: Bounds }
enum Cut { Leaf, At(usize) }

/// Puts the things of one node in two halves and says where the second starts.
fn cut(b: &[Bounds], order: &mut [u32], all: Bounds, leaf: usize) -> Cut {
    let n = order.len();
    if n <= 1 { return Cut::Leaf; }
    let mid = |i: u32| -> V3 { let q = b[i as usize]; std::array::from_fn(|k| q.lo[k] + q.hi[k]) };
    let c = order.iter().fold(Bounds::NONE, |a, i| a.point(mid(*i)));
    let mut best = (f32::MAX, 0usize, 0usize);
    let mut bins = [[(Bounds::NONE, 0u32); BINS]; 3];
    let scale: V3 = std::array::from_fn(|k| BINS as f32 * 0.9999 / (c.hi[k] - c.lo[k]).max(1e-20));
    for i in order.iter() { let m = mid(*i); let q = b[*i as usize]; for k in 0..3 { let e = &mut bins[k][((m[k] - c.lo[k]) * scale[k]) as usize]; e.0 = e.0.with(q); e.1 += 1; } }
    for (k, bins) in bins.iter().enumerate() {
        if c.hi[k] - c.lo[k] < 1e-12 { continue; }
        let mut right = [0.0f32; BINS];
        let (mut a, mut m) = (Bounds::NONE, 0);
        for j in (1..BINS).rev() { a = a.with(bins[j].0); m += bins[j].1; right[j] = a.area() * m as f32; }
        let (mut a, mut m) = (Bounds::NONE, 0);
        for j in 1..BINS { a = a.with(bins[j - 1].0); m += bins[j - 1].1; if m == 0 || m as usize == n { continue; } let cost = a.area() * m as f32 + right[j]; if cost < best.0 { best = (cost, k, j); } }
    }
    if best.0 == f32::MAX { return if n <= leaf { Cut::Leaf } else { Cut::At(n / 2) }; }
    if n <= leaf && best.0 + 0.8 * all.area() >= all.area() * n as f32 { return Cut::Leaf; }
    let (_, k, j) = best;
    let mut at = 0;
    for i in 0..n { if (((mid(order[i])[k] - c.lo[k]) * scale[k]) as usize) < j { order.swap(i, at); at += 1; } }
    Cut::At(at)
}

fn grow(b: &[Bounds], order: &mut [u32], base: usize, all: Bounds, leaf: usize) -> Vec<Node> {
    let mut out = vec![Node { lo: all.lo, a: 0, hi: all.hi, n: 0 }];
    let mut todo = vec![(0usize, 0usize, order.len())];
    while let Some((at, s, e)) = todo.pop() {
        let me = Bounds { lo: out[at].lo, hi: out[at].hi };
        match cut(b, &mut order[s..e], me, leaf) {
            Cut::Leaf => { out[at].a = (base + s) as u32; out[at].n = (e - s) as u32; }
            Cut::At(m) => {
                let kids = out.len();
                for (p, q) in [(s, s + m), (s + m, e)] { let w = order[p..q].iter().fold(Bounds::NONE, |a, i| a.with(b[*i as usize])); todo.push((out.len(), p, q)); out.push(Node { lo: w.lo, a: 0, hi: w.hi, n: 0 }); }
                out[at].a = kids as u32;
            }
        }
    }
    out
}

/// Build the tree. `leaf` is the most things in a leaf.
pub fn build(b: &[Bounds], leaf: usize) -> Tree {
    let all = b.iter().fold(Bounds::NONE, |a, q| a.with(*q));
    if b.is_empty() { return Tree { nodes: vec![Node { lo: [0.0; 3], a: 0, hi: [0.0; 3], n: 0 }], order: vec![] }; }
    // The top is cut on one core until the parts are small, then the parts grow side by side.
    let mut top = vec![Node { lo: all.lo, a: 0, hi: all.hi, n: 0 }];
    let mut parts: Vec<(usize, Work)> = Vec::new();
    let mut todo = vec![(0usize, Work { order: (0..b.len() as u32).collect(), first: 0, all })];
    let small = (b.len() / 64).max(4096);
    while let Some((at, mut w)) = todo.pop() {
        if w.order.len() <= small { parts.push((at, w)); continue; }
        match cut(b, &mut w.order, w.all, leaf) {
            Cut::Leaf => parts.push((at, w)),
            Cut::At(m) => {
                let right = w.order.split_off(m);
                let kids = top.len();
                top[at].a = kids as u32;
                for (o, f) in [(w.order, w.first), (right, w.first + m)] { let q = o.iter().fold(Bounds::NONE, |a, i| a.with(b[*i as usize])); todo.push((top.len(), Work { order: o, first: f, all: q })); top.push(Node { lo: q.lo, a: 0, hi: q.hi, n: 0 }); }
            }
        }
    }
    let done: Vec<(Vec<Node>, Vec<u32>)> = par::map(parts.len(), |i| { let w = &parts[i].1; let mut o = w.order.clone(); let n = grow(b, &mut o, w.first, w.all, leaf); (n, o) });
    let mut order = vec![0u32; b.len()];
    for ((at, w), (n, o)) in parts.iter().zip(done) {
        order[w.first..w.first + o.len()].copy_from_slice(&o);
        // The part's root takes the place kept for it; the rest goes to the end.
        let shift = top.len() as u32 - 1;
        let fix = |mut q: Node| { if q.n == 0 { q.a += shift; } q };
        top[*at] = fix(n[0]);
        top.extend(n[1..].iter().map(|q| fix(*q)));
    }
    Tree { nodes: top, order }
}

/// Boxes of triangles; with `velocity` and a time each way, of the whole way they move.
pub fn triangles(points: &[f32], faces: &[u32], velocity: &[f32], time: f32) -> Vec<Bounds> {
    let mut out = vec![Bounds::NONE; faces.len() / 3];
    par::chunks(&mut out, 16384, |c, o| for (j, q) in o.iter_mut().enumerate() { for k in 0..3 {
        let i = faces[(c * 16384 + j) * 3 + k] as usize * 3;
        let p: V3 = [points[i], points[i + 1], points[i + 2]];
        if velocity.is_empty() { *q = q.point(p); } else { let v = [velocity[i], velocity[i + 1], velocity[i + 2]]; for s in [-time, time] { *q = q.point(std::array::from_fn(|a| p[a] + v[a] * s)); } }
    } });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::liquid::hash;

    #[test]
    fn every_ray_finds_what_a_full_search_finds() {
        let n = 20_000u32;
        let p: Vec<(V3, f32)> = (0..n).map(|i| ([hash(i * 5), hash(i * 5 + 1), hash(i * 5 + 2)].map(|v| v * 10.0), 0.01 + 0.04 * hash(i * 5 + 3))).collect();
        let b: Vec<Bounds> = p.iter().map(|(c, r)| Bounds { lo: c.map(|v| v - r), hi: c.map(|v| v + r) }).collect();
        let t = build(&b, 4);
        let mut seen = t.order.clone(); seen.sort_unstable();
        assert!(seen.iter().enumerate().all(|(i, v)| i as u32 == *v));
        let (mut steps, mut found) = (0usize, 0);
        for r in 0..400u32 {
            let o = [hash(r * 11 + 7) * 10.0, hash(r * 11 + 8) * 10.0, -1.0];
            let d = [hash(r * 11 + 9) * 0.4 - 0.2, hash(r * 11 + 10) * 0.4 - 0.2, 1.0];
            let hit = |q: Bounds| { let (mut a, mut e) = (0.0f32, 1e9f32); for k in 0..3 { let (x, y) = ((q.lo[k] - o[k]) / d[k], (q.hi[k] - o[k]) / d[k]); a = a.max(x.min(y)); e = e.min(x.max(y)); } a <= e };
            let want: usize = b.iter().filter(|q| hit(**q)).count();
            let (mut stack, mut got) = (vec![0u32], 0);
            while let Some(i) = stack.pop() { let q = t.nodes[i as usize]; steps += 1; if !hit(Bounds { lo: q.lo, hi: q.hi }) { continue; } if q.n > 0 { got += t.order[q.a as usize..(q.a + q.n) as usize].iter().filter(|i| hit(b[**i as usize])).count(); } else { stack.extend([q.a, q.a + 1]); } }
            assert_eq!(got, want);
            found += got;
        }
        println!("{} nodes, {:.0} steps a ray, {found} hits", t.nodes.len(), steps as f64 / 400.0);
        assert!(steps < 400 * 400);
        let big: Vec<Bounds> = (0..1_000_000u32).map(|i| { let c = [hash(i * 3), hash(i * 3 + 1), hash(i * 3 + 2)]; Bounds { lo: c, hi: c.map(|v| v + 0.002) } }).collect();
        let s = std::time::Instant::now();
        let t = build(&big, 4);
        println!("a million things in {:.0} ms, {} nodes", s.elapsed().as_secs_f64() * 1000.0, t.nodes.len());
    }
}
