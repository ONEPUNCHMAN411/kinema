//! `.cube` LUTs (Adobe/IRIDAS layout: red changes fastest): read, write, bake and look up.

use crate::Rgb;
use std::fmt::Write;

#[derive(Debug, Clone, PartialEq)]
pub struct Cube {
    pub title: String,
    /// Entries per side (3D) or in total (1D).
    pub size: usize,
    pub three_d: bool,
    pub min: Rgb,
    pub max: Rgb,
    pub table: Vec<Rgb>,
}

impl Cube {
    /// Sample `f` on a 3D grid over [0, 1].
    pub fn bake(title: &str, size: usize, f: impl Fn(Rgb) -> Rgb) -> Self {
        let at = |i: usize| i as f64 / (size - 1) as f64;
        let table = (0..size * size * size).map(|i| f([at(i % size), at(i / size % size), at(i / size / size)])).collect();
        Cube { title: title.into(), size, three_d: true, min: [0.0; 3], max: [1.0; 3], table }
    }

    pub fn to_text(&self) -> String {
        let mut s = format!("TITLE \"{}\"\n{} {}\n", self.title.replace('"', "'"), if self.three_d { "LUT_3D_SIZE" } else { "LUT_1D_SIZE" }, self.size);
        for (k, v) in [("DOMAIN_MIN", self.min), ("DOMAIN_MAX", self.max)] {
            let _ = writeln!(s, "{k} {} {} {}", v[0], v[1], v[2]);
        }
        for v in &self.table {
            let _ = writeln!(s, "{:.6} {:.6} {:.6}", v[0], v[1], v[2]);
        }
        s
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut c = Cube { title: String::new(), size: 0, three_d: true, min: [0.0; 3], max: [1.0; 3], table: Vec::new() };
        for (n, line) in text.lines().enumerate() {
            let line = line.trim().trim_start_matches('\u{feff}');
            let mut w = line.split_whitespace();
            let Some(key) = w.next() else { continue };
            let triple = |v: Vec<&str>| -> Result<Rgb, String> {
                let v: Vec<f64> = v.iter().map(|t| t.parse::<f64>().map_err(|_| format!("line {}: `{t}` is not a number", n + 1))).collect::<Result<_, _>>()?;
                v.try_into().map_err(|_| format!("line {}: expected three numbers", n + 1))
            };
            match key {
                "TITLE" => c.title = line[5..].trim().trim_matches('"').to_string(),
                "LUT_3D_SIZE" | "LUT_1D_SIZE" => {
                    c.three_d = key == "LUT_3D_SIZE";
                    c.size = w.next().and_then(|t| t.parse().ok()).ok_or(format!("line {}: bad size", n + 1))?;
                    if !(2..=if c.three_d { 256 } else { 65536 }).contains(&c.size) {
                        return Err(format!("line {}: size {} is out of range", n + 1, c.size));
                    }
                }
                "DOMAIN_MIN" => c.min = triple(w.collect())?,
                "DOMAIN_MAX" => c.max = triple(w.collect())?,
                k if k.starts_with('#') => {}
                k if k.starts_with(|ch: char| ch.is_ascii_alphabetic()) => {}
                _ => c.table.push(triple(line.split_whitespace().collect())?),
            }
        }
        let want = if c.three_d { c.size.pow(3) } else { c.size };
        if c.size == 0 || c.table.len() != want {
            return Err(format!("expected {want} rows for size {}, found {}", c.size, c.table.len()));
        }
        if (0..3).any(|i| c.max[i] <= c.min[i]) {
            return Err("DOMAIN_MAX must be above DOMAIN_MIN".into());
        }
        Ok(c)
    }

    /// Look a colour up: tetrahedral interpolation in 3D (keeps greys neutral), linear in 1D.
    pub fn sample(&self, v: Rgb) -> Rgb {
        let top = (self.size - 1) as f64;
        let p: Rgb = std::array::from_fn(|i| ((v[i] - self.min[i]) / (self.max[i] - self.min[i])).clamp(0.0, 1.0) * top);
        let base = p.map(|x| (x.floor() as usize).min(self.size - 2));
        let f: Rgb = std::array::from_fn(|i| p[i] - base[i] as f64);
        if !self.three_d {
            return std::array::from_fn(|i| {
                let (a, b) = (self.table[base[i]][i], self.table[base[i] + 1][i]);
                a + (b - a) * f[i]
            });
        }
        let mut order = [0usize, 1, 2];
        order.sort_by(|&a, &b| f[b].total_cmp(&f[a]));
        let mut at = base;
        let get = |c: [usize; 3]| self.table[c[0] + self.size * (c[1] + self.size * c[2])];
        let mut prev = get(at);
        let mut out = prev;
        for axis in order {
            at[axis] += 1;
            let next = get(at);
            (0..3).for_each(|i| out[i] += (next[i] - prev[i]) * f[axis]);
            prev = next;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_baked_lut_round_trips_and_reproduces_a_linear_map() {
        let f = |v: Rgb| [0.5 * v[0] + 0.1 * v[1], v[1], 0.9 * v[2] + 0.05];
        let c = Cube::bake("t", 5, f);
        let r = Cube::parse(&c.to_text()).unwrap();
        for v in [[0.13, 0.77, 0.4], [1.0, 1.0, 1.0], [0.0, 0.5, 0.99]] {
            let (a, b) = (r.sample(v), f(v));
            (0..3).for_each(|i| assert!((a[i] - b[i]).abs() < 2e-6));
        }
    }

    #[test]
    fn red_changes_fastest() {
        let c = Cube::bake("t", 2, |v| v);
        assert_eq!(c.table[1], [1.0, 0.0, 0.0]);
        assert_eq!(c.table[4], [0.0, 0.0, 1.0]);
    }

    #[test]
    fn bad_files_are_refused() {
        assert!(Cube::parse("LUT_3D_SIZE 2\n0 0 0\n").is_err());
        assert!(Cube::parse("LUT_3D_SIZE 1\n0 0 0\n").is_err());
        assert!(Cube::parse("LUT_1D_SIZE 2\n0 0 0\n1 1 x\n").is_err());
    }
}
