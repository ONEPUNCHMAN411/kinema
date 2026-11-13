//! Structural checks on a template, and the path helpers the rest of the crate shares.

use crate::error::{code, TemplateError};
use crate::manifest::{Param, ParamType, Template, TemplateKind};
use kinema_doc::{Comp, Doc, Layer, Prop, Rgba};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

type R<T> = Result<T, TemplateError>;

fn fail<T>(code: &'static str, message: impl Into<String>, hint: impl Into<String>) -> R<T> {
    Err(TemplateError::new(code, message, hint))
}

/// A name a param, slot, preset or example may use: letters, digits, `_`, `-` and `.`.
pub(crate) fn is_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// A template id: a name that starts with a lowercase letter or digit.
fn is_template_id(s: &str) -> bool {
    is_name(s)
        && s.chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && s.chars().all(|c| !c.is_ascii_uppercase())
}

/// A layer id as it appears in a document path: no whitespace and none of `/ : { }`.
pub(crate) fn is_layer_id(s: &str) -> bool {
    !s.is_empty()
        && !s
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '/' | ':' | '{' | '}'))
}

/// `MAJOR.MINOR.PATCH`, optionally followed by `-pre`. No leading zeros.
fn is_semver(s: &str) -> bool {
    let (core, pre) = match s.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (s, None),
    };
    if let Some(p) = pre {
        if p.is_empty()
            || !p
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        {
            return false;
        }
    }
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.chars().all(|c| c.is_ascii_digit())
                && (p.len() == 1 || !p.starts_with('0'))
        })
}

/// Whether `v` has the JSON shape `kind` requires.
pub(crate) fn check_type(kind: ParamType, v: &Value) -> Result<(), String> {
    match kind {
        ParamType::Number | ParamType::Time => match v.as_f64() {
            Some(x) if x.is_finite() => Ok(()),
            _ => Err(format!("expected a finite number, got {v}")),
        },
        ParamType::String => match v.as_str() {
            Some(_) => Ok(()),
            None => Err(format!("expected a string, got {v}")),
        },
        ParamType::Colour => match v.as_str().map(Rgba::parse) {
            Some(Ok(_)) => Ok(()),
            _ => Err(format!("expected a colour like #rrggbb, got {v}")),
        },
        ParamType::Bool => match v.as_bool() {
            Some(_) => Ok(()),
            None => Err(format!("expected true or false, got {v}")),
        },
        ParamType::Point => match as_point(v) {
            Some(_) => Ok(()),
            None => Err(format!("expected a pair of finite numbers, got {v}")),
        },
    }
}

/// `[x, y]`, both finite numbers.
pub(crate) fn as_point(v: &Value) -> Option<[f64; 2]> {
    let a = v.as_array()?;
    if a.len() != 2 {
        return None;
    }
    let x = a[0].as_f64()?;
    let y = a[1].as_f64()?;
    (x.is_finite() && y.is_finite()).then_some([x, y])
}

/// Whether a numeric value sits inside the param's `min` and `max`.
pub(crate) fn check_bounds(p: &Param, v: &Value) -> Result<(), String> {
    if !matches!(p.kind, ParamType::Number | ParamType::Time) {
        return Ok(());
    }
    let Some(x) = v.as_f64() else {
        return Ok(());
    };
    if let Some(min) = p.min {
        if x < min {
            return Err(format!("{x} is below the minimum {min}"));
        }
    }
    if let Some(max) = p.max {
        if x > max {
            return Err(format!("{x} is above the maximum {max}"));
        }
    }
    Ok(())
}

/// Check a set of overrides (a preset, an example, or the params part of an instantiate)
/// against the declared params. Unknown keys and out-of-range values are errors.
pub(crate) fn check_overrides(
    params: &BTreeMap<String, Param>,
    given: &Map<String, Value>,
    as_code: &'static str,
) -> R<()> {
    for (name, v) in given {
        if name == "slots" {
            return fail(
                code::BAD_OVERRIDE,
                "`slots` is not a param; slots are connected when the template is applied",
                "pass slot references under `slots` at apply time, not in a preset or example",
            );
        }
        let Some(p) = params.get(name) else {
            return fail(
                as_code,
                format!("no param named `{name}`"),
                format!("declared params: {}", names(params.keys())),
            );
        };
        check_type(p.kind, v)
            .and_then(|()| check_bounds(p, v))
            .map_err(|why| {
                TemplateError::new(
                    as_code,
                    format!("param `{name}`: {why}"),
                    "use a value of the param's declared type within its bounds",
                )
            })?;
    }
    Ok(())
}

fn names<'a>(keys: impl Iterator<Item = &'a String>) -> String {
    let v: Vec<&str> = keys.map(String::as_str).collect();
    if v.is_empty() {
        "none".to_string()
    } else {
        v.join(", ")
    }
}

/// The JSON pointer, relative to the body array, of the field a `layer:<id>/<field>` path
/// names. `None` when the layer is absent or the path is malformed.
pub(crate) fn body_pointer(body: &Value, path: &str) -> Option<String> {
    let rest = path.strip_prefix("layer:")?;
    let (id, field) = rest.split_once('/')?;
    let idx = body
        .as_array()?
        .iter()
        .position(|v| v.get("id").and_then(Value::as_str) == Some(id))?;
    let mut ptr = format!("/{idx}");
    for seg in field.split('.') {
        if seg.is_empty() {
            return None;
        }
        ptr.push('/');
        ptr.push_str(&seg.replace('~', "~0").replace('/', "~1"));
    }
    Some(ptr)
}

/// The names inside `{{...}}` placeholders in one string. `Err` for an unclosed `{{`.
pub(crate) fn placeholders(s: &str) -> Result<Vec<&str>, ()> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let end = after.find("}}").ok_or(())?;
        out.push(after[..end].trim());
        rest = &after[end + 2..];
    }
    Ok(out)
}

/// Every string value in a JSON tree, skipping layer ids (ids are never substituted).
pub(crate) fn strings<'a>(v: &'a Value, out: &mut Vec<&'a str>) {
    match v {
        Value::String(s) => out.push(s),
        Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
        Value::Object(m) => m
            .iter()
            .filter(|(k, _)| k.as_str() != "id")
            .for_each(|(_, x)| strings(x, out)),
        _ => {}
    }
}

/// Every property a layer carries that can be a link or a literal.
pub(crate) fn props_of(l: &Layer) -> Vec<&Prop> {
    let mut out = vec![&l.opacity];
    out.extend(l.transform.position.iter());
    out.extend(l.transform.scale.iter());
    out.extend(l.transform.rotation.iter());
    out
}

fn is_numeric_kind(k: ParamType) -> bool {
    matches!(k, ParamType::Number | ParamType::Time)
}

/// Check a template's structure. Every error names the field and carries a hint.
pub fn validate(t: &Template) -> Result<(), TemplateError> {
    if !is_template_id(&t.id) {
        return fail(
            code::BAD_ID,
            format!(
                "template id `{}` must be lowercase letters, digits, `.`, `_` or `-`",
                t.id
            ),
            "use something like `title-card` or `lower-third.basic`",
        );
    }
    if !is_semver(&t.version) {
        return fail(
            code::BAD_VERSION,
            format!("version `{}` is not MAJOR.MINOR.PATCH", t.version),
            "for example 0.1.0 or 1.0.0-rc1",
        );
    }
    if t.licence.spdx.trim().is_empty() {
        return fail(
            code::LICENCE,
            "licence spdx is empty",
            "use `unknown` until the source is known; a release render refuses it",
        );
    }

    for (name, p) in &t.params {
        if !is_name(name) || name == "slots" {
            return fail(
                code::BAD_ID,
                format!("param name `{name}` is not usable"),
                "use letters, digits, `_`, `-` or `.`; `slots` is reserved",
            );
        }
        if !is_numeric_kind(p.kind) && (p.min.is_some() || p.max.is_some()) {
            return fail(
                code::BAD_DEFAULT,
                format!("param `{name}` has bounds but is not a number or time"),
                "remove min and max, or change the type",
            );
        }
        if let (Some(lo), Some(hi)) = (p.min, p.max) {
            if lo > hi {
                return fail(
                    code::BOUNDS,
                    format!("param `{name}` has min {lo} above max {hi}"),
                    "swap min and max",
                );
            }
        }
        check_type(p.kind, &p.default).map_err(|why| {
            TemplateError::new(
                code::BAD_DEFAULT,
                format!("param `{name}` default: {why}"),
                "the default must match the declared type",
            )
        })?;
        check_bounds(p, &p.default).map_err(|why| {
            TemplateError::new(
                code::BOUNDS,
                format!("param `{name}` default: {why}"),
                "the default must sit inside min and max",
            )
        })?;
    }

    for name in t.slots.keys() {
        if !is_name(name) {
            return fail(
                code::BAD_SLOT,
                format!("slot name `{name}` is not usable"),
                "use letters, digits, `_`, `-` or `.`",
            );
        }
    }
    if t.kind == TemplateKind::Transition
        && (!t.slots.contains_key("a") || !t.slots.contains_key("b"))
    {
        return fail(
            code::BAD_TRANSITION,
            "a transition takes two inputs, so it must declare slots `a` and `b`",
            "add `\"slots\": {\"a\": {...}, \"b\": {...}}`",
        );
    }

    match (t.kind, &t.handles) {
        (TemplateKind::Transition, None) => {
            return fail(
                code::BAD_HANDLES,
                "a transition must declare handles",
                "add `\"handles\": {\"head_s\": 0.5, \"tail_s\": 0.5}`",
            );
        }
        (kind, Some(_)) if kind != TemplateKind::Transition => {
            return fail(
                code::BAD_HANDLES,
                "only a transition can declare handles",
                "remove `handles`, or change the kind to transition",
            );
        }
        (_, Some(h)) => {
            let ok = |x: f64| x.is_finite() && x >= 0.0;
            if !ok(h.head_s) || !ok(h.tail_s) {
                return fail(
                    code::BAD_HANDLES,
                    "handles must be finite and not negative",
                    "give head_s and tail_s in seconds, zero or more",
                );
            }
        }
        _ => {}
    }

    if let Some(b) = &t.bounds {
        for v in [b.min_duration_s, b.max_duration_s].into_iter().flatten() {
            if !(v.is_finite() && v > 0.0) {
                return fail(
                    code::BOUNDS,
                    format!("duration bound {v} must be a positive number of seconds"),
                    "bounds are in seconds",
                );
            }
        }
        if let (Some(lo), Some(hi)) = (b.min_duration_s, b.max_duration_s) {
            if lo > hi {
                return fail(
                    code::BOUNDS,
                    format!("min_duration_s {lo} is above max_duration_s {hi}"),
                    "swap the two bounds",
                );
            }
        }
        if matches!(b.size, Some([0, _]) | Some([_, 0])) {
            return fail(
                code::BOUNDS,
                "bounds.size has a zero dimension",
                "give the comp size the template was designed for",
            );
        }
        let span = t.span_s();
        if let Some(lo) = b.min_duration_s {
            if span < lo {
                return fail(
                    code::BOUNDS,
                    format!("body lasts {span}s, below min_duration_s {lo}"),
                    "lengthen a layer or lower min_duration_s",
                );
            }
        }
        if let Some(hi) = b.max_duration_s {
            if span > hi {
                return fail(
                    code::BOUNDS,
                    format!("body lasts {span}s, above max_duration_s {hi}"),
                    "shorten a layer or raise max_duration_s",
                );
            }
        }
    }

    if t.body.is_empty() {
        return fail(
            code::BAD_BODY,
            "the body has no layers",
            "a template instantiates layers; add at least one",
        );
    }
    let mut ids = BTreeSet::new();
    for l in &t.body {
        if !is_layer_id(&l.id) {
            return fail(
                code::BAD_ID,
                format!(
                    "layer id `{}` contains a path separator or whitespace",
                    l.id
                ),
                "use letters, digits, `_`, `-` or `.`",
            );
        }
        if !ids.insert(l.id.as_str()) {
            return fail(
                code::DUPLICATE_ID,
                format!("the body has two layers named `{}`", l.id),
                "layer ids must be unique within a template",
            );
        }
    }

    let body_vals: Vec<Value> = t
        .body
        .iter()
        .map(serde_json::to_value)
        .collect::<Result<_, _>>()
        .map_err(|e| {
            TemplateError::new(code::BAD_BODY, e.to_string(), "the body must serialise")
        })?;
    let arr = Value::Array(body_vals);

    // The body is a real document fragment: let the document's own checks judge it, in a
    // scratch comp sized to the template's span.
    let scratch = Doc {
        comps: BTreeMap::from([(
            "template".to_string(),
            Comp {
                size: [1920, 1080],
                duration: t.span_s().max(1e-3),
                shutter: 0.0,
                samples: 8,
                layers: t.body.clone(),
                camera: None,
                look: None,
            },
        )]),
        look: None,
        ..Doc::empty()
    };
    let problems = scratch.validate();
    if !problems.is_empty() {
        return fail(
            code::BAD_BODY,
            problems.join("; "),
            "fix the layer as a document layer would be fixed",
        );
    }

    for l in &t.body {
        for p in props_of(l) {
            if let Some(path) = &p.link {
                if body_pointer(&arr, path)
                    .and_then(|ptr| arr.pointer(&ptr))
                    .is_none()
                {
                    return fail(
                        code::BAD_BODY,
                        format!("link `{path}` does not resolve inside the template body"),
                        "links in a template are `layer:<id>/<field>` within the body",
                    );
                }
            }
        }
    }

    let mut strs = Vec::new();
    strings(&arr, &mut strs);
    for s in strs {
        let found = placeholders(s).map_err(|()| {
            TemplateError::new(
                code::BAD_BODY,
                format!("unclosed `{{{{` in `{s}`"),
                "close every placeholder with `}}`",
            )
        })?;
        for name in found {
            let known = t.params.contains_key(name)
                || name
                    .strip_prefix("slot:")
                    .is_some_and(|slot| t.slots.contains_key(slot));
            if !known {
                return fail(
                    code::UNKNOWN_PARAM,
                    format!("placeholder `{name}` names no param or slot"),
                    format!("declared params: {}", names_of(&t.params)),
                );
            }
        }
    }

    for path in &t.expose {
        if body_pointer(&arr, path)
            .and_then(|ptr| arr.pointer(&ptr))
            .is_none()
        {
            return fail(
                code::BAD_EXPOSE,
                format!("expose path `{path}` does not exist in the body"),
                "expose `layer:<id>/<field>` for a field a layer actually has",
            );
        }
    }

    let mut seen_paths = BTreeSet::new();
    for b in &t.bindings {
        let Some(p) = t.params.get(&b.param) else {
            return fail(
                code::UNKNOWN_PARAM,
                format!("binding names param `{}`, which is not declared", b.param),
                format!("declared params: {}", names_of(&t.params)),
            );
        };
        if !seen_paths.insert(b.path.as_str()) {
            return fail(
                code::BAD_BINDING,
                format!("two bindings write `{}`", b.path),
                "bind each field to one param",
            );
        }
        let target = body_pointer(&arr, &b.path).and_then(|ptr| arr.pointer(&ptr));
        let Some(v) = target else {
            return fail(
                code::BAD_BINDING,
                format!(
                    "binding path `{}` does not name a field in the body",
                    b.path
                ),
                "use `layer:<id>/<field>` for a field the layer has",
            );
        };
        let fits = match p.kind {
            ParamType::Number | ParamType::Time => v.is_number(),
            ParamType::String => v.is_string(),
            ParamType::Bool => v.is_boolean(),
            ParamType::Colour => v.as_str().is_some_and(|s| Rgba::parse(s).is_ok()),
            ParamType::Point => as_point(v).is_some(),
        };
        if !fits {
            return fail(
                code::BAD_BINDING,
                format!(
                    "`{}` holds {v}, which is not a scalar the `{}` param can write",
                    b.path, b.param
                ),
                "bind only to a literal field (a number, string, bool, colour or point pair), not a keyframed or linked property",
            );
        }
    }

    for (name, ov) in &t.presets {
        if !is_name(name) {
            return fail(
                code::BAD_ID,
                format!("preset name `{name}` is not usable"),
                "use letters, digits, `_`, `-` or `.`",
            );
        }
        check_overrides(&t.params, ov, code::BAD_OVERRIDE)?;
    }
    let mut example_names = BTreeSet::new();
    for ex in &t.examples {
        if !is_name(&ex.name) {
            return fail(
                code::BAD_ID,
                format!("example name `{}` is not usable", ex.name),
                "use letters, digits, `_`, `-` or `.`",
            );
        }
        if !example_names.insert(ex.name.as_str()) {
            return fail(
                code::DUPLICATE_ID,
                format!("two examples are named `{}`", ex.name),
                "example names must be unique",
            );
        }
        check_overrides(&t.params, &ex.overrides, code::BAD_OVERRIDE)?;
    }

    for r in &t.requires {
        let ok = match r.split_once(':') {
            Some(("font", name)) | Some(("capability", name)) => !name.trim().is_empty(),
            Some(("layer", kind)) => {
                matches!(
                    kind,
                    "solid" | "text" | "shape" | "image" | "comp" | "adjustment"
                )
            }
            _ => false,
        };
        if !ok {
            return fail(
                code::BAD_REQUIRES,
                format!(
                    "requires entry `{r}` is not font:<name>, layer:<kind> or capability:<name>"
                ),
                "for example font:Lato or layer:text",
            );
        }
    }

    for a in &t.asserts {
        if a.is_empty()
            || !a
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return fail(
                code::BAD_ASSERTS,
                format!("assert code `{a}` must be lowercase kebab-case"),
                "for example text-overflow or safe-area",
            );
        }
    }

    Ok(())
}

fn names_of(params: &BTreeMap<String, Param>) -> String {
    names(params.keys())
}
