//! A director's hand on a simulation: pushes that are not physics but look as if they were. The same guides
//! work on liquids, gas and grains, and each can be turned up and down over time.

use crate::shapes::{add, cross, dot, len, mul, sub, unit, Shape, V3};
use serde::Deserialize;

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// Gathers stuff into a shape and keeps it there: water that forms a word, smoke that forms a face.
    Gather,
    /// Pushes away from a shape.
    Repel,
    /// Turns stuff around an axis through `at`: a whirlpool, a tornado.
    Swirl,
    /// Pushes one way, inside the shape if there is one.
    Push,
    /// Slows stuff down, inside the shape if there is one: 1 stops it within a tenth of a second.
    Calm,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Guide {
    pub way: Way,
    #[serde(default)] pub shape: Option<Shape>,
    /// Swirl: a point of the axis.
    #[serde(default)] pub at: V3,
    /// Swirl: the axis, right-handed. Push: which way.
    #[serde(default = "up")] pub axis: V3,
    /// Metres a second squared (gravity is 9.81), or [[time, strength], ...] to change it.
    pub strength: Strength,
    /// How far it reaches from the shape or the axis, metres. Fades to nothing there.
    #[serde(default = "far")] pub reach: f32,
}
#[derive(Deserialize, Clone, Debug)]
#[serde(untagged)]
pub enum Strength { Same(f32), Keys(Vec<[f32; 2]>) }
fn up() -> V3 { [0.0, 1.0, 0.0] }
fn far() -> f32 { 1e9 }

/// The value of [time, value] keys at a time, straight between them.
pub fn keyed(k: &[[f32; 2]], t: f32) -> f32 {
    let i = k.partition_point(|q| q[0] <= t);
    if i == 0 { return k.first().map_or(0.0, |q| q[1]); }
    if i == k.len() { return k[i - 1][1]; }
    let (a, b) = (k[i - 1], k[i]);
    a[1] + (b[1] - a[1]) * (t - a[0]) / (b[0] - a[0]).max(1e-9)
}

impl Guide {
    pub fn prepare(&mut self, cell: f32) -> Result<(), String> {
        if let Strength::Keys(k) = &self.strength { if k.is_empty() || k.windows(2).any(|w| w[1][0] <= w[0][0]) { return Err("the strength keys of a guide are [time, strength] and go forward in time".into()); } }
        if matches!(self.way, Way::Gather | Way::Repel) && self.shape.is_none() { return Err("a guide that gathers or repels needs a `shape`".into()); }
        if let Some(s) = &mut self.shape { s.prepare(cell)?; }
        Ok(())
    }
    pub fn strength(&self, t: f32) -> f32 { match &self.strength { Strength::Same(v) => *v, Strength::Keys(k) => keyed(k, t) } }

    /// Speed after the guide has had its say for `dt`.
    pub fn apply(&self, p: V3, v: V3, t: f32, dt: f32, cell: f32) -> V3 {
        let s = self.strength(t);
        if s == 0.0 { return v; }
        let inside = self.shape.as_ref().map(|q| q.distance(p, t));
        match self.way {
            Way::Gather => {
                let e = inside.unwrap_or(0.0);
                if e > self.reach { return v; }
                let q = self.shape.as_ref().expect("shape");
                let move_ = q.velocity(p, t);
                // Outside: fall towards it, never faster than can be stopped there. Inside: settle.
                if e > 0.0 { let n = q.normal(p, t, cell); let fast = (2.0 * s * (e + cell)).sqrt(); let want = add(move_, mul(n, -fast)); let d = sub(want, v); let l = len(d); add(v, mul(d, (s * 2.5 * dt / l.max(1e-6)).min(1.0))) } else { let k = (-(s * dt * 0.6)).exp(); add(move_, mul(sub(v, move_), k)) }
            }
            Way::Repel => { let e = inside.unwrap_or(0.0); if e > self.reach { return v; } let k = 1.0 - (e / self.reach.min(1e8)).max(0.0); add(v, mul(self.shape.as_ref().expect("shape").normal(p, t, cell), s * k * dt)) }
            Way::Swirl => {
                let a = unit(self.axis);
                let r = sub(p, self.at);
                let out = sub(r, mul(a, dot(r, a)));
                let l = len(out);
                if l > self.reach || l < 1e-6 { return v; }
                let k = if self.reach > 1e8 { 1.0 } else { 1.0 - (l / self.reach).powi(2) };
                // Round and slightly in, as a whirl draws.
                add(v, mul(sub(mul(cross(a, out), 1.0 / l), mul(out, 0.35 / l)), s * k * dt))
            }
            Way::Push => { if inside.is_some_and(|e| e > 0.0) { return v; } add(v, mul(unit(self.axis), s * dt)) }
            Way::Calm => { if inside.is_some_and(|e| e > 0.0) { return v; } mul(v, (-s * 23.0 * dt).exp()) }
        }
    }
}

/// All guides, one after the other.
pub fn steer(g: &[Guide], p: V3, v: V3, t: f32, dt: f32, cell: f32) -> V3 { g.iter().fold(v, |v, q| q.apply(p, v, t, dt, cell)) }

#[cfg(test)]
mod tests {
    use super::*;
    fn run(kind: &str, more: &str) -> Vec<V3> {
        let spec: serde_json::Value = serde_json::from_str(&format!(r#"{{"kind":"{kind}",{more}}}"#)).unwrap();
        let mut s = crate::open(&spec).unwrap();
        s.advance(1.6);
        let f = s.frame();
        let b = f.blocks.iter().find(|b| b.name == "skin.points" || b.name == "grain.points").unwrap();
        vec![b.low.clone().try_into().unwrap(), b.high.clone().try_into().unwrap()]
    }

    #[test]
    fn water_and_sand_gather_in_a_shape_in_mid_air() {
        let guide = r#""guides":[{"way":"gather","shape":{"form":{"sphere":{"r":0.17}},"at":[0.5,0.7,0.5]},"strength":60}]"#;
        let water = run("liquid", &format!(r#""low":[0,0,0],"size":[1,1.2,1],"cell":0.04,"foam":0,"fill":[{{"shape":{{"form":{{"box":{{"half":[0.13,0.13,0.13]}}}},"at":[0.5,0.2,0.5]}}}}],{guide}"#));
        let sand = run("grains", &format!(r#""low":[0,0,0],"size":[1,1.2,1],"cell":0.04,"heaps":[{{"kind":"sand","stiff":20000,"shape":{{"form":{{"box":{{"half":[0.13,0.13,0.13]}}}},"at":[0.5,0.2,0.5]}}}}],{guide}"#));
        println!("water from {:.2?} to {:.2?}, sand from {:.2?} to {:.2?}", water[0], water[1], sand[0], sand[1]);
        for b in [water, sand] { assert!(b[0][1] > 0.42 && b[1][1] < 0.98 && b[0][0] > 0.22 && b[1][0] < 0.78); }
    }
}
