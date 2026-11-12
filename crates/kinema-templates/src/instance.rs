//! `instantiate`: turn a template and a set of overrides into document ops, and record the
//! link a document needs to know which template an instance came from.

use crate::error::{code, TemplateError};
use crate::manifest::{ParamType, Template};
use crate::validate::{body_pointer, check_overrides, validate};
use kinema_doc::{Layer, Op, Rgba};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

type R<T> = Result<T, TemplateError>;

/// What a document stores so an instance can be traced back to its template.
///
/// `affected_instances` reads a list of these; a library fix re-renders only the frames
/// the matching instances cover.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstanceLink {
    pub instance_id: String,
    pub template_id: String,
    pub template_version: String,
    /// The overrides exactly as the caller passed them, slot references included.
    pub overrides: Value,
}

/// The result of instantiating a template.
#[derive(Debug, Clone)]
pub struct Instantiation {
    /// One `InsertLayer` per body layer, in body order, each with a reason naming
    /// `template@version`.
    pub ops: Vec<Op>,
    /// The prefixed layer ids the ops insert, in the same order.
    pub layer_ids: Vec<String>,
    pub instance: InstanceLink,
}

/// Instantiate `t` into `comp`, starting `at_seconds` into the comp.
///
/// `overrides` is a JSON object (or null). Keys are param names, checked against type and
/// bounds (`template-bad-override` names the param). The key `slots` maps slot names to
/// reference strings such as `comp:main/layer:bg`; every required slot must be present.
/// A slot value fills `{{slot:<name>}}` placeholders; wiring beyond that is the host's job.
///
/// Every body layer gets its id prefixed with `instance_id` and `.`, its start shifted by
/// `at_seconds`, its links and mattes re-pointed at the prefixed layers, and its
/// placeholders and bindings filled. Ids are unique per instance, so two instances with
/// different ids apply cleanly to one document.
pub fn instantiate(
    t: &Template,
    comp: &str,
    at_seconds: f64,
    overrides: &Value,
    instance_id: &str,
) -> R<Instantiation> {
    validate(t)?;
    if !is_instance_id(instance_id) {
        return Err(TemplateError::new(
            code::BAD_INSTANCE,
            format!("instance id `{instance_id}` must be letters, digits, `_` or `-`"),
            "no dots: the dot separates the instance id from the layer id",
        ));
    }
    if comp.is_empty() {
        return Err(TemplateError::new(
            code::BAD_INSTANCE,
            "comp id is empty",
            "pass the comp to apply into, for example main",
        ));
    }
    if !at_seconds.is_finite() || at_seconds < 0.0 {
        return Err(TemplateError::new(
            code::BAD_INSTANCE,
            format!("at {at_seconds} is not a finite, non-negative time in seconds"),
            "give the start as seconds into the comp",
        ));
    }

    let mut given: Map<String, Value> = match overrides {
        Value::Null => Map::new(),
        Value::Object(m) => m.clone(),
        _ => {
            return Err(TemplateError::new(
                code::BAD_OVERRIDE,
                "overrides must be a JSON object",
                "for example {\"title.text.string\": \"Hello\"}",
            ))
        }
    };
    let slot_refs = take_slots(t, given.remove("slots"))?;
    for (name, slot) in &t.slots {
        if slot.required && !slot_refs.contains_key(name) {
            return Err(TemplateError::new(
                code::MISSING_SLOT,
                format!("required slot `{name}` is not connected"),
                format!("pass it under slots, e.g. {{\"slots\": {{\"{name}\": \"comp:main/layer:bg\"}}}}"),
            ));
        }
    }
    check_overrides(&t.params, &given, code::BAD_OVERRIDE)?;

    let mut values: BTreeMap<String, Value> = BTreeMap::new();
    for (name, p) in &t.params {
        let raw = given.get(name).unwrap_or(&p.default);
        values.insert(name.clone(), normalise(p.kind, raw));
    }

    let mut env: BTreeMap<String, String> = BTreeMap::new();
    for (name, v) in &values {
        env.insert(name.clone(), plain(v));
    }
    for (name, reference) in &slot_refs {
        env.insert(format!("slot:{name}"), reference.clone());
    }

    let body_vals: Vec<Value> = t
        .body
        .iter()
        .map(serde_json::to_value)
        .collect::<Result<_, _>>()
        .map_err(|e| {
            TemplateError::new(code::BAD_BODY, e.to_string(), "the body must serialise")
        })?;
    let mut arr = Value::Array(body_vals);

    for b in &t.bindings {
        let value = values.get(&b.param).ok_or_else(|| {
            TemplateError::new(
                code::UNKNOWN_PARAM,
                format!("binding names param `{}`, which is not declared", b.param),
                "declared params are listed by the manifest",
            )
        })?;
        let ptr = body_pointer(&arr, &b.path).ok_or_else(|| {
            TemplateError::new(
                code::BAD_BINDING,
                format!("binding path `{}` does not resolve", b.path),
                "validate should have caught this",
            )
        })?;
        if let Some(slot) = arr.pointer_mut(&ptr) {
            *slot = value.clone();
        }
    }

    substitute(&mut arr, &env)?;

    let Value::Array(items) = arr else {
        unreachable!("the body is built as an array");
    };
    let mut layers: Vec<Layer> = Vec::with_capacity(items.len());
    for item in items {
        let layer: Layer = serde_json::from_value(item).map_err(|e| {
            TemplateError::new(
                code::BAD_BODY,
                format!("after substitution a layer is not valid: {e}"),
                "a placeholder may have put text where a number belongs",
            )
        })?;
        layers.push(layer);
    }

    for l in &mut layers {
        relocate(l, comp, instance_id, at_seconds);
    }

    let reason = format!("instantiate {}@{} as {instance_id}", t.id, t.version);
    let layer_ids: Vec<String> = layers.iter().map(|l| l.id.clone()).collect();
    let ops: Vec<Op> = layers
        .into_iter()
        .map(|layer| Op::InsertLayer {
            comp: comp.to_string(),
            index: None,
            layer: Box::new(layer),
            reason: reason.clone(),
        })
        .collect();

    Ok(Instantiation {
        ops,
        layer_ids,
        instance: InstanceLink {
            instance_id: instance_id.to_string(),
            template_id: t.id.clone(),
            template_version: t.version.clone(),
            overrides: overrides.clone(),
        },
    })
}

/// Every instance of `template_id`, in the order `links` lists them.
pub fn affected_instances(links: &[InstanceLink], template_id: &str) -> Vec<String> {
    links
        .iter()
        .filter(|l| l.template_id == template_id)
        .map(|l| l.instance_id.clone())
        .collect()
}

fn is_instance_id(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn take_slots(t: &Template, raw: Option<Value>) -> R<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    match raw {
        None | Some(Value::Null) => {}
        Some(Value::Object(m)) => {
            for (name, v) in m {
                if !t.slots.contains_key(&name) {
                    return Err(TemplateError::new(
                        code::BAD_SLOT,
                        format!("no slot named `{name}`"),
                        format!(
                            "declared slots: {}",
                            t.slots.keys().cloned().collect::<Vec<_>>().join(", ")
                        ),
                    ));
                }
                match v.as_str() {
                    Some(s) if !s.trim().is_empty() => {
                        out.insert(name, s.to_string());
                    }
                    _ => {
                        return Err(TemplateError::new(
                            code::BAD_SLOT,
                            format!("slot `{name}` must be a reference string"),
                            "for example comp:main/layer:bg",
                        ))
                    }
                }
            }
        }
        Some(_) => {
            return Err(TemplateError::new(
                code::BAD_SLOT,
                "slots must be a JSON object",
                "map each slot name to a reference string",
            ))
        }
    }
    Ok(out)
}

/// Colours are stored in canonical hex so the same colour always serialises the same.
fn normalise(kind: ParamType, v: &Value) -> Value {
    match (kind, v.as_str()) {
        (ParamType::Colour, Some(s)) => match Rgba::parse(s) {
            Ok(c) => Value::String(c.to_hex()),
            Err(_) => v.clone(),
        },
        _ => v.clone(),
    }
}

/// A value as placeholder text: strings unquoted, everything else as JSON.
fn plain(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Expand `{{name}}` in every string of the body. Names are params or `slot:<name>`.
fn substitute(v: &mut Value, env: &BTreeMap<String, String>) -> R<()> {
    match v {
        Value::String(s) => {
            if s.contains("{{") {
                *s = expand(s, env)?;
            }
            Ok(())
        }
        Value::Array(a) => {
            for x in a.iter_mut() {
                substitute(x, env)?;
            }
            Ok(())
        }
        Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                if k != "id" {
                    substitute(x, env)?;
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn expand(s: &str, env: &BTreeMap<String, String>) -> R<String> {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let end = after.find("}}").ok_or_else(|| {
            TemplateError::new(
                code::BAD_BODY,
                format!("unclosed `{{{{` in `{s}`"),
                "close it with `}}`",
            )
        })?;
        let name = after[..end].trim();
        let value = env.get(name).ok_or_else(|| {
            let shown = ["{{", name, "}}"].concat();
            TemplateError::new(
                code::UNKNOWN_PARAM,
                format!("placeholder `{shown}` names no param or slot"),
                "declared params and slot:<name> are the only placeholders",
            )
        })?;
        out.push_str(value);
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Prefix ids, shift the start, and re-point links and mattes at the prefixed layers.
fn relocate(l: &mut Layer, comp: &str, instance_id: &str, at_seconds: f64) {
    l.start += at_seconds;
    l.id = format!("{instance_id}.{}", l.id);

    let mut props = vec![&mut l.opacity];
    props.extend(l.transform.position.iter_mut());
    props.extend(l.transform.scale.iter_mut());
    props.extend(l.transform.rotation.iter_mut());
    for p in props {
        if let Some(path) = p.link.as_mut() {
            if let Some(rest) = path.strip_prefix("layer:") {
                let rewritten = format!("comp:{comp}/layer:{instance_id}.{rest}");
                *path = rewritten;
            }
        }
    }

    if let Some(m) = l.mattes.as_mut() {
        for s in [m.alpha.as_mut(), m.luma.as_mut()].into_iter().flatten() {
            let prefixed = format!("{instance_id}.{s}");
            *s = prefixed;
        }
    }
}
