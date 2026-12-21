//! ASC CDL: the ten numbers a grade can travel in. Reads and writes `.cc`, `.ccc` and `.cdl`.

use crate::Rgb;

#[derive(Debug, Clone, PartialEq)]
pub struct Cdl {
    pub id: String,
    pub slope: Rgb,
    pub offset: Rgb,
    pub power: Rgb,
    pub saturation: f64,
}

impl Default for Cdl {
    fn default() -> Self {
        Cdl { id: "kinema".into(), slope: [1.0; 3], offset: [0.0; 3], power: [1.0; 3], saturation: 1.0 }
    }
}

impl Cdl {
    /// ASC CDL v1.2 without the upper clamp, so it also works on scene values above 1.
    pub fn apply(&self, v: Rgb) -> Rgb {
        let g: Rgb = std::array::from_fn(|i| (v[i] * self.slope[i] + self.offset[i]).max(0.0).powf(self.power[i]));
        let y = 0.2126 * g[0] + 0.7152 * g[1] + 0.0722 * g[2];
        g.map(|c| y + self.saturation * (c - y))
    }

    fn body(&self, pad: &str) -> String {
        let t = |v: Rgb| format!("{:.6} {:.6} {:.6}", v[0], v[1], v[2]);
        let id = self.id.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;");
        format!(
            "{pad}<ColorCorrection id=\"{id}\">\n{pad}  <SOPNode>\n{pad}    <Slope>{}</Slope>\n{pad}    <Offset>{}</Offset>\n{pad}    <Power>{}</Power>\n{pad}  </SOPNode>\n{pad}  <SatNode>\n{pad}    <Saturation>{:.6}</Saturation>\n{pad}  </SatNode>\n{pad}</ColorCorrection>\n",
            t(self.slope), t(self.offset), t(self.power), self.saturation
        )
    }

    pub fn to_cc(&self) -> String {
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{}", self.body("").replacen("<ColorCorrection ", "<ColorCorrection xmlns=\"urn:ASC:CDL:v1.2\" ", 1))
    }
}

/// Several corrections as one `.ccc` collection.
pub fn to_ccc(all: &[Cdl]) -> String {
    let body: String = all.iter().map(|c| c.body("  ")).collect();
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ColorCorrectionCollection xmlns=\"urn:ASC:CDL:v1.2\">\n{body}</ColorCorrectionCollection>\n")
}

fn inner<'a>(s: &'a str, tag: &str) -> Option<&'a str> {
    let open = s.find(&format!("<{tag}>"))? + tag.len() + 2;
    let close = s[open..].find(&format!("</{tag}>"))? + open;
    Some(&s[open..close])
}

/// Every correction in a `.cc`, `.ccc` or `.cdl` file. Missing nodes keep their neutral values.
pub fn parse(xml: &str) -> Result<Vec<Cdl>, String> {
    let mut out = Vec::new();
    for part in xml.split("<ColorCorrection").skip(1) {
        if !part.starts_with([' ', '>', '\n', '\r', '\t']) {
            continue; // ColorCorrectionCollection, ColorCorrectionRef
        }
        let part = part.split("</ColorCorrection>").next().unwrap_or(part);
        let mut c = Cdl::default();
        let head = part.split('>').next().unwrap_or("");
        if let Some(id) = head.split("id=\"").nth(1).and_then(|r| r.split('"').next()) {
            c.id = id.to_string();
        }
        let triple = |tag: &str, into: &mut Rgb| -> Result<(), String> {
            let Some(text) = inner(part, tag) else { return Ok(()) };
            let v: Vec<f64> = text.split_whitespace().map(|t| t.parse().map_err(|_| format!("{tag}: `{t}` is not a number"))).collect::<Result<_, _>>()?;
            *into = v.try_into().map_err(|_| format!("{tag} needs three numbers"))?;
            Ok(())
        };
        triple("Slope", &mut c.slope)?;
        triple("Offset", &mut c.offset)?;
        triple("Power", &mut c.power)?;
        if let Some(t) = inner(part, "Saturation") {
            c.saturation = t.trim().parse().map_err(|_| format!("Saturation: `{t}` is not a number"))?;
        }
        if c.slope.iter().any(|&v| v < 0.0) || c.power.iter().any(|&v| v <= 0.0) || c.saturation < 0.0 {
            return Err(format!("correction `{}` has a negative slope or saturation, or a power of 0 or less", c.id));
        }
        out.push(c);
    }
    if out.is_empty() { Err("no ColorCorrection found".into()) } else { Ok(out) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_round_trip() {
        let a = Cdl { id: "sh010".into(), slope: [1.1, 0.9, 1.0], offset: [0.01, -0.02, 0.0], power: [0.95, 1.0, 1.2], saturation: 0.8 };
        assert_eq!(parse(&a.to_cc()).unwrap(), [a.clone()]);
        assert_eq!(parse(&to_ccc(&[a.clone(), Cdl::default()])).unwrap(), [a, Cdl::default()]);
        assert!(parse("<x/>").is_err());
        assert!(parse("<ColorCorrection><SOPNode><Power>0 1 1</Power></SOPNode></ColorCorrection>").is_err());
    }

    #[test]
    fn maths_follows_slope_offset_power_then_saturation() {
        let c = Cdl { slope: [2.0; 3], offset: [-0.1; 3], power: [2.0; 3], ..Cdl::default() };
        assert!((c.apply([0.5; 3])[0] - 0.81).abs() < 1e-12);
        let grey = Cdl { saturation: 0.0, ..Cdl::default() }.apply([1.0, 0.0, 0.0]);
        assert!(grey.iter().all(|&v| (v - 0.2126).abs() < 1e-12));
    }
}
