//! `kin color`: colour spaces, LUTs and CDL.
//!
//! - `kin color spaces`: every space, with what it is for.
//! - `kin color convert <r,g,b> --from <space> --to <space>`: one colour, checked by numbers.
//! - `kin color lut --out look.cube [--from acescct] [--to srgb] [--cdl grade.cc] [--view agx|plain]
//!   [--size 33]`: bake a grade and a view into a LUT other programs can load.
//! - `kin color cdl --out grade.cc [--slope r,g,b] [--offset r,g,b] [--power r,g,b] [--saturation s]`.

use super::{get, io_err, positionals, usage, R};
use kinema_color::{cdl, lut::Cube, space, Convert, Space, SPACES};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

const USAGE: &str = "kin color spaces | convert <r,g,b> --from <space> --to <space> | lut --out <file.cube> | cdl --out <file.cc>";

fn named(argv: &[String], flag: &str, default: &str) -> Result<&'static Space, Value> {
    let id = get(argv, flag).unwrap_or(default);
    space(id).ok_or_else(|| usage(&format!("no colour space `{id}`; use one of: {}", SPACES.iter().map(|s| s.id).collect::<Vec<_>>().join(", "))))
}

fn three(raw: &str) -> Result<[f64; 3], Value> {
    let v: Vec<f64> = raw.split(',').map(|t| t.trim().parse::<f64>()).collect::<Result<_, _>>().map_err(|_| usage(&format!("`{raw}` is not numbers")))?;
    match v[..] {
        [x] => Ok([x; 3]),
        [r, g, b] => Ok([r, g, b]),
        _ => Err(usage("a colour is r,g,b or one number for all three")),
    }
}

pub fn cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    let save = |text: String| -> Result<String, Value> {
        let out = get(argv, "--out").ok_or_else(|| usage("needs --out <file>"))?;
        fs::write(out, text).map_err(|e| io_err(Path::new(out), &e))?;
        Ok(out.to_string())
    };
    match pos.get(1).map(String::as_str) {
        Some("spaces") => Ok(json!({"ok": true, "working": "acescg", "spaces": SPACES.iter().map(|s| json!({"id": s.id, "about": s.about})).collect::<Vec<_>>()})),
        Some("convert") => {
            let v = three(pos.get(2).ok_or_else(|| usage("kin color convert needs r,g,b"))?)?;
            let (from, to) = (named(argv, "--from", "srgb")?, named(argv, "--to", "acescg")?);
            let o = Convert::new(from, to).rgb(v);
            Ok(json!({"ok": true, "from": from.id, "to": to.id, "input": v, "output": o, "in_range": o.iter().all(|c| (0.0..=1.0).contains(c))}))
        }
        Some("lut") => {
            let (from, to) = (named(argv, "--from", "acescct")?, named(argv, "--to", "srgb")?);
            let grade = match get(argv, "--cdl") {
                None => cdl::Cdl::default(),
                Some(p) => cdl::parse(&fs::read_to_string(p).map_err(|e| io_err(Path::new(p), &e))?).map_err(|e| usage(&format!("{p}: {e}")))?.remove(0),
            };
            let agx = get(argv, "--view").unwrap_or("agx") == "agx";
            let size: usize = get(argv, "--size").unwrap_or("33").parse().ok().filter(|n| (2..=129).contains(n)).ok_or_else(|| usage("--size is 2 to 129 (33 is usual)"))?;
            let work = space("acescg").expect("exists");
            let lin = space("linear-srgb").expect("exists");
            let (a, b, c, d) = (Convert::new(from, work), Convert::new(work, lin), Convert::new(lin, to), Convert::new(work, to));
            let cube = Cube::bake(&format!("Kinema {} to {}", from.id, to.id), size, |v| {
                let g = grade.apply(a.rgb(v));
                (if agx { c.rgb(kinema_comp::graph::agx(b.rgb(g))) } else { d.rgb(g) }).map(|v| v.clamp(0.0, 1.0))
            });
            Ok(json!({"ok": true, "file": save(cube.to_text())?, "size": size, "input_space": from.id, "output_space": to.id, "note": format!("feed it {} pictures; the result is ready for {}", from.id, to.id)}))
        }
        Some("cdl") => {
            let t = |f: &str, d: f64| get(argv, f).map_or(Ok([d; 3]), three);
            let g = cdl::Cdl { id: get(argv, "--name").unwrap_or("kinema").into(), slope: t("--slope", 1.0)?, offset: t("--offset", 0.0)?, power: t("--power", 1.0)?, saturation: t("--saturation", 1.0)?[0] };
            cdl::parse(&g.to_cc()).map_err(|e| usage(&e))?;
            Ok(json!({"ok": true, "file": save(g.to_cc())?}))
        }
        _ => Err(usage(USAGE)),
    }
}
