//! `kin shape-text --font <file.ttf|.otf> --text "<text>" --out <typeface.json>` (A5, gap audit S20).
//!
//! Kinema's typeface tool maps one character to one glyph, which breaks every script that needs
//! shaping: Devanagari conjuncts and vowel signs (Hindi, Sanskrit), Tamil, Arabic joining, ligatures.
//! This verb shapes the text with rustybuzz (MIT; a Rust port that tracks HarfBuzz) and writes a
//! three.js typeface whose glyphs are the shaped **clusters**: each cluster (a consonant with its
//! vowel signs and marks) is one glyph built from the shaped glyphs at the shaper's offsets. The
//! clusters are keyed by private-use characters, and `shaped.text` spells the line in them, so
//! `extrudedText(font, font.shaped.text)` lays it out unchanged, one cluster at a time.

use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder};
use rustybuzz::{Face, UnicodeBuffer};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::Path;

use super::{get, io_err, usage, R};

struct Pen {
    cmds: Vec<String>,
    dx: f32,
    dy: f32,
    pts: Vec<(f32, f32)>,
}

impl Pen {
    fn p(&mut self, x: f32, y: f32) -> (f32, f32) {
        let q = (x + self.dx, y + self.dy);
        self.pts.push(q);
        q
    }
}

fn r(v: f32) -> String {
    let s = format!("{:.1}", v);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        let (a, b) = self.p(x, y);
        self.cmds.push(format!("m {} {}", r(a), r(b)));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (a, b) = self.p(x, y);
        self.cmds.push(format!("l {} {}", r(a), r(b)));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        // three.js typeface order: endpoint first, then the control point.
        let (cx, cy) = self.p(x1, y1);
        let (a, b) = self.p(x, y);
        self.cmds.push(format!("q {} {} {} {}", r(a), r(b), r(cx), r(cy)));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (c1x, c1y) = self.p(x1, y1);
        let (c2x, c2y) = self.p(x2, y2);
        let (a, b) = self.p(x, y);
        self.cmds.push(format!("b {} {} {} {} {} {}", r(a), r(b), r(c1x), r(c1y), r(c2x), r(c2y)));
    }
    fn close(&mut self) {}
}

/// Shape `text` with the font and build the typeface JSON (clusters as glyphs).
pub fn shape_to_typeface(font: &[u8], text: &str) -> Result<Value, String> {
    let face = Face::from_slice(font, 0).ok_or("not a font rustybuzz can read")?;
    let mut buf = UnicodeBuffer::new();
    buf.push_str(text);
    buf.guess_segment_properties();
    let out = rustybuzz::shape(&face, &[], buf);
    let infos = out.glyph_infos();
    let poss = out.glyph_positions();
    // Group shaped glyphs into clusters (consecutive glyphs sharing a cluster index).
    let mut clusters: Vec<Vec<usize>> = Vec::new();
    for (i, info) in infos.iter().enumerate() {
        match clusters.last_mut() {
            Some(c) if infos[c[0]].cluster == info.cluster => c.push(i),
            _ => clusters.push(vec![i]),
        }
    }
    let mut glyphs = Map::new();
    let mut spelled = String::new();
    let mut source = Vec::new();
    for (k, members) in clusters.iter().enumerate() {
        let mut pen = Pen { cmds: Vec::new(), dx: 0.0, dy: 0.0, pts: Vec::new() };
        let mut pen_x = 0.0_f32;
        for &i in members {
            let p = poss[i];
            pen.dx = pen_x + p.x_offset as f32;
            pen.dy = p.y_offset as f32;
            face.outline_glyph(GlyphId(infos[i].glyph_id as u16), &mut pen);
            pen_x += p.x_advance as f32;
        }
        let key = char::from_u32(0xE000 + k as u32).ok_or("too many clusters")?;
        spelled.push(key);
        let start = infos[members[0]].cluster as usize;
        let end = clusters.get(k + 1).map(|c| infos[c[0]].cluster as usize).unwrap_or(text.len());
        source.push(json!({ "glyph": key.to_string(), "text": text.get(start.min(end)..end.max(start)).unwrap_or("") }));
        let mut g = json!({ "ha": pen_x.round(), "o": pen.cmds.join(" ") });
        if !pen.pts.is_empty() {
            let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
            for (x, y) in &pen.pts {
                x0 = x0.min(*x);
                x1 = x1.max(*x);
                y0 = y0.min(*y);
                y1 = y1.max(*y);
            }
            g["x_min"] = json!(x0);
            g["x_max"] = json!(x1);
            g["y_min"] = json!(y0);
            g["y_max"] = json!(y1);
        } else {
            g["x_min"] = json!(0);
            g["x_max"] = json!(pen_x);
        }
        glyphs.insert(key.to_string(), g);
    }
    let upem = face.units_per_em();
    Ok(json!({
        "glyphs": glyphs,
        "kern": {},
        "resolution": upem,
        "ascender": face.ascender(),
        "descender": face.descender(),
        "capHeight": face.capital_height().unwrap_or((upem as f32 * 0.7) as i16),
        "xHeight": face.x_height(),
        "familyName": "shaped",
        "underlineThickness": 50,
        "shaped": { "text": spelled, "source": text, "clusters": source, "shaper": "rustybuzz" },
    }))
}

pub fn cmd(argv: &[String]) -> R {
    let font = get(argv, "--font").ok_or_else(|| usage("kin shape-text --font <file.ttf> --text <text> --out <typeface.json>"))?;
    let text = get(argv, "--text").ok_or_else(|| usage("--text is required"))?;
    let out = get(argv, "--out").ok_or_else(|| usage("--out is required"))?;
    let bytes = fs::read(font).map_err(|e| io_err(Path::new(font), &e))?;
    let tf = shape_to_typeface(&bytes, text).map_err(|e| json!({ "ok": false, "error": { "code": "shape-failed", "message": e, "hint": "pass a TrueType or OpenType font that covers the script", "fix_op": null, "doc": "docs/UPGRADE-PLAN.md" } }))?;
    let missing = tf["glyphs"].as_object().map(|g| g.values().filter(|v| v["o"].as_str().is_none_or(str::is_empty)).count()).unwrap_or(0);
    fs::write(out, serde_json::to_vec(&tf).unwrap_or_default()).map_err(|e| io_err(Path::new(out), &e))?;
    Ok(json!({ "ok": true, "out": out, "clusters": tf["shaped"]["clusters"], "empty_clusters": missing, "use": "extrudedText(font, font.shaped.text, ...)" }))
}
