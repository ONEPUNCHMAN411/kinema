//! The transforms of a sea: heights and their slopes from a spectrum of waves, 256 by 256, three sizes of patch laid over each other.
pub const N: usize = 256;
pub struct Patch { pub at: Vec<u32>, pub kx: Vec<f32>, pub kz: Vec<f32>, pub k: Vec<f32>, pub w: Vec<f32>, pub ar: Vec<f32>, pub ai: Vec<f32>, pub br: Vec<f32>, pub bi: Vec<f32> }
struct Tables { bit: [u8; N], tw: Vec<[f32; 2]> }
impl Tables { fn new() -> Tables { let mut bit = [0u8; N]; for (i, b) in bit.iter_mut().enumerate() { *b = (i as u8).reverse_bits(); } let mut tw = vec![]; let mut len = 2; while len <= N { for k in 0..len / 2 { let a = 2.0 * std::f64::consts::PI * k as f64 / len as f64; tw.push([a.cos() as f32, a.sin() as f32]); } len *= 2; } Tables { bit, tw } } }
/// Eight columns at a time run through the same steps, so the machine does eight in one.
const W: usize = 8;
fn columns(re: &mut [f32], im: &mut [f32], t: &Tables) {
    let mut a = vec![[0f32; W]; N]; let mut b = vec![[0f32; W]; N]; for x in (0..N).step_by(W) { for y in 0..N { let o = usize::from(t.bit[y]) * N + x; a[y].copy_from_slice(&re[o..o + W]); b[y].copy_from_slice(&im[o..o + W]); }
        let mut len = 2; let mut at = 0; while len <= N { let half = len / 2; let tw = &t.tw[at..at + half]; for s in (0..N).step_by(len) { let (al, ah) = a[s..s + len].split_at_mut(half); let (bl, bh) = b[s..s + len].split_at_mut(half); for k in 0..half { let [c, d] = tw[k]; for i in 0..W { let xr = ah[k][i] * c - bh[k][i] * d; let xi = ah[k][i] * d + bh[k][i] * c; ah[k][i] = al[k][i] - xr; bh[k][i] = bl[k][i] - xi; al[k][i] += xr; bl[k][i] += xi; } } } at += half; len *= 2; }
        for y in 0..N { let o = y * N + x; re[o..o + W].copy_from_slice(&a[y]); im[o..o + W].copy_from_slice(&b[y]); } }
}
fn flip(a: &mut [f32]) { const B: usize = 16; for by in (0..N).step_by(B) { for bx in (by..N).step_by(B) { for y in by..by + B { for x in if bx == by { y + 1 } else { bx }..bx + B { a.swap(y * N + x, x * N + y); } } } } }
pub struct Sea { pub patches: Vec<Patch>, tables: Tables, re: Vec<f32>, im: Vec<f32>, now: Vec<[f32; 2]> }
impl Sea {
    pub fn new(patches: Vec<Patch>) -> Sea { Sea { patches, tables: Tables::new(), re: vec![0.0; N * N], im: vec![0.0; N * N], now: vec![] } }
    /// Backward transform of a square field, without scaling.
    pub fn inverse(&mut self) { columns(&mut self.re, &mut self.im, &self.tables); flip(&mut self.re); flip(&mut self.im); columns(&mut self.re, &mut self.im, &self.tables); flip(&mut self.re); flip(&mut self.im); }
    pub fn field(&mut self) -> (&mut Vec<f32>, &mut Vec<f32>) { (&mut self.re, &mut self.im) }
    /// Every wave of a patch at one time.
    fn turn(&mut self, p: usize, t: f64) { let q = &self.patches[p]; self.now.clear(); self.now.extend((0..q.at.len()).map(|j| { let (s, c) = (f64::from(q.w[j]) * t).sin_cos(); let (s, c) = (s as f32, c as f32); [q.ar[j] * c + q.ai[j] * s + q.br[j] * c - q.bi[j] * s, q.ai[j] * c - q.ar[j] * s + q.bi[j] * c + q.br[j] * s] })); }
    fn wave(&mut self, p: usize, pick: impl Fn(&Patch, usize, f32, f32) -> [f32; 4]) { self.re.fill(0.0); self.im.fill(0.0); let q = &self.patches[p]; for (j, [hr, hi]) in self.now.iter().enumerate() { let o = pick(q, j, *hr, *hi); let at = q.at[j] as usize; self.re[at] = o[0] - o[3]; self.im[at] = o[1] + o[2]; } self.inverse(); }
    /// One patch at a time: height, shift x, shift z; and when asked slope x, slope z, squeeze x, squeeze z, four numbers a place.
    pub fn at(&mut self, p: usize, t: f64, chop: f32, slopes: bool, out: &mut Vec<f32>) {
        let n = N * N; out.clear(); self.turn(p, t); self.wave(p, |q, j, hr, hi| { let u = chop * q.kx[j] / q.k[j]; [hr, hi, -u * hi, u * hr] }); out.extend(&self.re); out.extend(&self.im); self.wave(p, |q, j, hr, hi| { let u = chop * q.kz[j] / q.k[j]; let v = -chop * q.kx[j] * q.kx[j] / q.k[j]; [-u * hi, u * hr, v * hr, v * hi] }); out.extend(&self.re); if !slopes { return; } let from = out.len(); out.resize(from + n * 4, 0.0); for i in 0..n { out[from + i * 4 + 2] = self.im[i]; }
        self.wave(p, |q, j, hr, hi| { let (x, z) = (q.kx[j], q.kz[j]); [-x * hi, x * hr, -z * hi, z * hr] }); for i in 0..n { out[from + i * 4] = self.re[i]; out[from + i * 4 + 1] = self.im[i]; } self.wave(p, |q, j, hr, hi| { let v = -chop * q.kz[j] * q.kz[j] / q.k[j]; [v * hr, v * hi, 0.0, 0.0] }); for i in 0..n { out[from + i * 4 + 3] = self.re[i]; }
    }
}
