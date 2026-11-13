//! `save_from`: lift a layer out of a document as a component template, promoting its
//! literal values to params.

use crate::error::{code, TemplateError};
use crate::manifest::{Binding, Param, ParamType, Template, TemplateKind};
use crate::validate::{props_of, validate};
use kinema_doc::{Comp, Doc, Layer, Licence, Prop};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

type R<T> = Result<T, TemplateError>;

/// One literal that became a param. `path` is where it came from in the document.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Promotion {
    pub path: String,
    pub param: String,
    pub value: Value,
}

/// Extract `layer` (and the layers it links to or mattes with, inside `comp`) into a
/// component template with id `id`. See [`save_from_reported`] for the promotions.
pub fn save_from(doc: &Doc, comp: &str, layer: &str, id: &str) -> Result<Template, TemplateError> {
    save_from_reported(doc, comp, layer, id).map(|(t, _)| t)
}

/// Like [`save_from`], and also returns what was promoted, so a caller can show
/// `promoted: [{path, param, value}]`.
///
/// Promoted, when literal (a bare constant, not keyframed, linked or expression-driven):
/// a text layer's string, size and colour; a solid's or shape's colour; a constant
/// position; a constant opacity other than 1. Each becomes a param named `<layer>.<field>`
/// with a binding and an `expose` entry. The template's default for every param is the literal it came from,
/// so applying it with no overrides reproduces the original layer.
///
/// Links to other layers in the same comp pull those layers in and are rewritten to
/// relative `layer:` paths. A link or matte that leaves the comp is an error. Expression
/// properties are copied as they are and never promoted.
pub fn save_from_reported(
    doc: &Doc,
    comp: &str,
    layer: &str,
    id: &str,
) -> R<(Template, Vec<Promotion>)> {
    let c = doc.comp(comp).map_err(|e| {
        TemplateError::new(
            code::NOT_FOUND,
            e.to_string(),
            "run `kin probe` to list comps",
        )
    })?;

    let mut wanted = BTreeSet::new();
    wanted.insert(layer.to_string());
    let mut queue = vec![layer.to_string()];
    while let Some(cur) = queue.pop() {
        let l = find_layer(c, comp, &cur)?;
        for next in references(l, comp)? {
            if wanted.insert(next.clone()) {
                queue.push(next);
            }
        }
    }

    let mut body: Vec<Layer> = c
        .layers
        .iter()
        .filter(|l| wanted.contains(&l.id))
        .cloned()
        .collect();
    for l in &mut body {
        relativise(l, comp)?;
    }

    let mut pr = Promoter::default();
    for l in &body {
        promote_layer(&mut pr, comp, l);
    }

    let mut requires = BTreeSet::new();
    for l in &body {
        requires.insert(format!("layer:{}", l.kind.as_str()));
        if let Some(t) = &l.text {
            requires.insert(format!("font:{}", t.font));
        }
    }

    let template = Template {
        id: id.to_string(),
        version: "0.1.0".to_string(),
        kind: TemplateKind::Component,
        licence: Licence {
            spdx: "unknown".to_string(),
            source_url: String::new(),
            author: String::new(),
            retrieved_at: String::new(),
            attribution_required: false,
            commercial_ok: false,
            derivatives_ok: false,
            share_alike: false,
            model_release: false,
            credit: None,
        },
        params: pr.params,
        slots: BTreeMap::new(),
        expose: pr.expose,
        requires: requires.into_iter().collect(),
        presets: BTreeMap::new(),
        bounds: None,
        asserts: Vec::new(),
        examples: Vec::new(),
        handles: None,
        bindings: pr.bindings,
        body,
    };
    validate(&template)?;
    Ok((template, pr.promoted))
}

fn find_layer<'a>(c: &'a Comp, comp: &str, id: &str) -> R<&'a Layer> {
    c.layers.iter().find(|l| l.id == id).ok_or_else(|| {
        TemplateError::new(
            code::NOT_FOUND,
            format!("no layer `{id}` in comp `{comp}`"),
            "run `kin probe` to list layer ids",
        )
    })
}

fn is_literal(p: &Prop) -> bool {
    p.value.is_some() && p.kf.is_none() && p.link.is_none() && p.expr.is_none() && p.graph.is_none()
}

/// A link `comp:<comp>/layer:<id>/...` in local form, `layer:<id>/...`.
fn local_link(path: &str, comp: &str) -> R<String> {
    match path.strip_prefix(&format!("comp:{comp}/")) {
        Some(rest) if rest.starts_with("layer:") => Ok(rest.to_string()),
        _ => Err(TemplateError::new(
            code::EXTERNAL_LINK,
            format!("link `{path}` points outside comp `{comp}`"),
            "a template can only carry links to layers in the same comp; unlink it first",
        )),
    }
}

/// Layer ids a layer depends on: its mattes and the layers its links point at.
fn references(l: &Layer, comp: &str) -> R<Vec<String>> {
    let mut out = Vec::new();
    if let Some(m) = &l.mattes {
        for s in [m.alpha.as_ref(), m.luma.as_ref()].into_iter().flatten() {
            out.push(s.clone());
        }
    }
    for p in props_of(l) {
        if let Some(path) = &p.link {
            let rel = local_link(path, comp)?;
            if let Some(id) = rel.strip_prefix("layer:").and_then(|r| r.split('/').next()) {
                out.push(id.to_string());
            }
        }
    }
    Ok(out)
}

fn relativise(l: &mut Layer, comp: &str) -> R<()> {
    let mut props: Vec<&mut Prop> = vec![&mut l.opacity];
    props.extend(l.transform.position.iter_mut());
    props.extend(l.transform.scale.iter_mut());
    props.extend(l.transform.rotation.iter_mut());
    for p in props {
        if let Some(path) = p.link.as_mut() {
            let rel = local_link(path, comp)?;
            *path = rel;
        }
    }
    Ok(())
}

#[derive(Default)]
struct Promoter {
    params: BTreeMap<String, Param>,
    bindings: Vec<Binding>,
    expose: Vec<String>,
    promoted: Vec<Promotion>,
}

impl Promoter {
    /// Promote one field of one layer to a param named `<layer>.<field>`.
    fn take(
        &mut self,
        comp: &str,
        layer_id: &str,
        field: &str,
        kind: ParamType,
        value: Value,
        bounds: (Option<f64>, Option<f64>),
    ) {
        let param = format!("{layer_id}.{field}");
        let rel = format!("layer:{layer_id}/{field}");
        let origin = format!("comp:{comp}/{layer_id}/{field}");
        self.params.insert(
            param.clone(),
            Param {
                kind,
                default: value.clone(),
                min: bounds.0,
                max: bounds.1,
                reason: Some(format!("promoted from {origin}")),
            },
        );
        self.bindings.push(Binding {
            param: param.clone(),
            path: rel.clone(),
        });
        self.expose.push(rel);
        self.promoted.push(Promotion {
            path: origin,
            param,
            value,
        });
    }
}

fn promote_layer(pr: &mut Promoter, comp: &str, l: &Layer) {
    let lid = l.id.as_str();
    if let Some(t) = &l.text {
        pr.take(
            comp,
            lid,
            "text.string",
            ParamType::String,
            json!(t.string),
            (None, None),
        );
        pr.take(
            comp,
            lid,
            "text.size",
            ParamType::Number,
            json!(t.size),
            (Some(1.0), None),
        );
        pr.take(
            comp,
            lid,
            "text.color",
            ParamType::Colour,
            json!(t.color.to_hex()),
            (None, None),
        );
    }
    if let Some(s) = &l.solid {
        pr.take(
            comp,
            lid,
            "solid.color",
            ParamType::Colour,
            json!(s.color.to_hex()),
            (None, None),
        );
    }
    if let Some(s) = &l.shape {
        // Only a literal fill is a colour a template can promote; an animated one is a
        // decision the instance should not be handed as a single value.
        if let Some(colour) = s.color.as_ref().and_then(|c| c.value.clone()) {
            if colour.is_string() {
                pr.take(
                    comp,
                    lid,
                    "shape.color",
                    ParamType::Colour,
                    colour,
                    (None, None),
                );
            }
        }
    }
    if let Some(p) = &l.transform.position {
        // A literal position is the one field an instance usually has to move: promoting
        // it is what stops every copy landing where the original sat.
        if is_literal(p) {
            if let Some(pair) = p.value.as_ref().and_then(|v| {
                v.as_array()
                    .filter(|a| a.len() == 2 && a.iter().all(|x| x.as_f64().is_some()))
            }) {
                pr.take(
                    comp,
                    lid,
                    "transform.position",
                    ParamType::Point,
                    Value::Array(pair.clone()),
                    (None, None),
                );
            }
        }
    }
    if is_literal(&l.opacity) {
        if let Some(v) = &l.opacity.value {
            // An opacity of 1 is the default every layer carries; promoting it would
            // only add noise to every template.
            if v.as_f64().is_some_and(|x| x != 1.0) {
                pr.take(
                    comp,
                    lid,
                    "opacity",
                    ParamType::Number,
                    v.clone(),
                    (Some(0.0), Some(1.0)),
                );
            }
        }
    }
}
