//! JUMPCUT: the same subject cut to with almost no change of framing.
//!
//! The spec's rule is "same subject across <30° camera or <30% scale change". The document
//! has no camera, so the two measures map onto what it does have, and this is a stated
//! approximation rather than the spec's wording:
//! - the subject is the same source: two image, video or comp layers that name one asset
//!   or comp, on either side of a cut (see `cut::cuts` for what a cut is);
//! - the "camera angle" is the layer's rotation, in degrees, at the two frames either side
//!   of the cut;
//! - the scale change is the relative change of the x scale between those two frames.
//!
//! A jump cut is one where both changes are small: rotation under 30 degrees and scale within
//! 30%. A cut with no change at all is the worst jump, and it is reported.
//!
//! Advisory. The spec gives no remedy, and the one that would work, a different framing or a
//! cutaway, is a directing call the engine cannot make; the hint names the subject and both
//! measured changes.

use crate::cut;
use crate::Defect;
use kinema_doc::{Doc, Layer, LayerKind};
use serde_json::json;

const ANGLE_LIMIT_DEG: f64 = 30.0;
const SCALE_LIMIT: f64 = 0.30;

/// Whether two layers show the same subject: image, video or comp layers naming one source.
fn same_subject(a: &Layer, b: &Layer) -> bool {
    let media = |l: &Layer| {
        matches!(
            l.kind,
            LayerKind::Image | LayerKind::Video | LayerKind::Comp
        )
    };
    media(a) && media(b) && a.source.is_some() && a.source == b.source
}

pub(crate) fn jump_cut(doc: &Doc, comp: &str, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    let fps = doc.fps.as_f64().max(1.0);
    let tol = 0.5 / fps;
    for found in cut::cuts(doc, comp, tol) {
        let find = |id: &str| c.layers.iter().find(|l| l.id == id);
        let (Some(a), Some(b)) = (find(&found.from), find(&found.to)) else {
            continue;
        };
        if !same_subject(a, b) {
            continue;
        }
        let (Ok(ea), Ok(eb)) = (
            doc.eval_layer(comp, a, found.at - tol),
            doc.eval_layer(comp, b, found.at + tol),
        ) else {
            continue;
        };
        if ea.scale[0].abs() < 1e-9 {
            continue;
        }
        let angle = (eb.rotation - ea.rotation).abs();
        let scale_change = ((eb.scale[0] - ea.scale[0]) / ea.scale[0]).abs();
        if angle >= ANGLE_LIMIT_DEG || scale_change >= SCALE_LIMIT {
            continue;
        }
        let subject = a.source.clone().unwrap_or_default();
        out.push(Defect {
            code: "JUMPCUT",
            severity: "warn",
            comp: comp.into(),
            layer: Some(b.id.clone()),
            frame: Some(doc.fps.ticks_to_frame(kinema_time::seconds_to_ticks(found.at))),
            evidence: json!({
                "subject": subject,
                "from": a.id,
                "to": b.id,
                "angle_change_deg": (angle * 100.0).round() / 100.0,
                "angle_limit_deg": ANGLE_LIMIT_DEG,
                "scale_change": (scale_change * 1000.0).round() / 1000.0,
                "scale_limit": SCALE_LIMIT,
            }),
            hint: format!(
                "`{subject}` carries across the cut from `{}` to `{}` with under {ANGLE_LIMIT_DEG:.0} degrees and under {:.0}% scale change, which reads as a jump; change the framing by at least {:.0}% or cut away to another shot",
                a.id,
                b.id,
                SCALE_LIMIT * 100.0,
                SCALE_LIMIT * 100.0
            ),
            fix_op: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_doc::Prop;

    /// Two image layers on one source, meeting at `cut_at`, with per-layer transforms.
    fn doc(source_b: &str, scale_b: f64, rot_b: f64) -> Doc {
        let mut doc = Doc::starter();
        let base = doc.comps["main"].layers[0].clone();
        let mk = |id: &str, source: &str, start: f64, duration: f64, scale: f64, rot: f64| {
            let mut l = base.clone();
            l.id = id.into();
            l.kind = LayerKind::Image;
            l.source = Some(source.into());
            l.start = start;
            l.duration = duration;
            l.transform.scale = Some(Prop::constant(json!([scale, scale])));
            l.transform.rotation = Some(Prop::constant(json!(rot)));
            l
        };
        let a = mk("a", "photo", 0.0, 1.5, 1.0, 0.0);
        let b = mk("b", source_b, 1.5, 1.5, scale_b, rot_b);
        doc.comps.get_mut("main").unwrap().layers = vec![a, b];
        doc
    }

    fn run(doc: &Doc) -> Vec<Defect> {
        let mut out = Vec::new();
        jump_cut(doc, "main", &mut out);
        out
    }

    #[test]
    fn the_same_photo_at_the_same_framing_is_a_jump_cut() {
        let found = run(&doc("photo", 1.0, 0.0));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].code, "JUMPCUT");
        assert!(found[0].fix_op.is_none());
    }

    #[test]
    fn a_large_change_of_framing_is_not_a_jump() {
        // Scale 1.0 to 1.5 is a 50% change: a real change of shot.
        assert!(run(&doc("photo", 1.5, 0.0)).is_empty());
    }

    #[test]
    fn a_different_subject_is_not_a_jump_even_at_the_same_framing() {
        assert!(run(&doc("other", 1.0, 0.0)).is_empty());
    }

    #[test]
    fn a_large_rotation_is_not_a_jump() {
        assert!(run(&doc("photo", 1.0, 45.0)).is_empty());
    }
}
