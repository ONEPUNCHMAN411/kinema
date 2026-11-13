//! Behaviour of the reusables library, through its public API only.
//!
//! Every document here is built from `Doc::starter()` or from JSON, so the tests exercise
//! the same model and the same `Doc::apply` the CLI uses.

use kinema_doc::{Doc, Layer, Op, Prop, Rgba};
use kinema_templates::{
    affected_instances, code, instantiate, land_on_beat, land_on_beat_report, save_from,
    save_from_reported, validate, verify_handles, Fallback, InstanceLink, Template, TemplateError,
};
use serde_json::{json, Value};

const LICENCE: &str = r#"{"spdx":"CC0-1.0","source_url":"https://example.test/src","author":"Test Author","retrieved_at":"2026-11-12"}"#;

/// A valid component: one text layer, three typed params bound to it.
fn base() -> Value {
    json!({
        "id": "title-card",
        "version": "0.1.0",
        "kind": "component",
        "licence": serde_json::from_str::<Value>(LICENCE).unwrap(),
        "params": {
            "title.text.string": {"type": "string", "default": "HELLO"},
            "title.text.size": {"type": "number", "default": 96, "min": 1, "max": 400},
            "title.text.color": {"type": "colour", "default": "#f4f6fa"}
        },
        "expose": ["layer:title/text.string"],
        "requires": ["font:Lato", "layer:text"],
        "bindings": [
            {"param": "title.text.string", "path": "layer:title/text.string"},
            {"param": "title.text.size", "path": "layer:title/text.size"},
            {"param": "title.text.color", "path": "layer:title/text.color"}
        ],
        "body": [{
            "id": "title", "kind": "text", "start": 0.2, "duration": 2.8,
            "text": {"string": "HELLO", "size": 96, "font": "Lato", "color": "#f4f6fa"}
        }]
    })
}

/// A valid transition with two layer inputs and handles of half a second each side.
fn transition_json() -> Value {
    json!({
        "id": "crossfade",
        "version": "0.1.0",
        "kind": "transition",
        "licence": serde_json::from_str::<Value>(LICENCE).unwrap(),
        "slots": {
            "a": {"accepts": "layer", "required": true},
            "b": {"accepts": "layer", "required": true}
        },
        "handles": {"head_s": 0.5, "tail_s": 0.5},
        "body": [{
            "id": "label", "kind": "text", "start": 0.0, "duration": 1.0,
            "text": {"string": "A:{{slot:a}}", "size": 40, "font": "Lato", "color": "#ffffff"}
        }]
    })
}

fn parse(v: Value) -> Template {
    serde_json::from_value(v).expect("the template parses")
}

fn mutate(f: impl FnOnce(&mut Value)) -> Template {
    let mut v = base();
    f(&mut v);
    parse(v)
}

fn expect_code(t: &Template, want: &str) {
    match validate(t) {
        Err(e) => assert_eq!(e.code, want, "wrong code; message: {}", e.message),
        Ok(()) => panic!("expected {want}, but the template validated"),
    }
}

fn apply_all(doc: &mut Doc, ops: &[Op]) {
    doc.apply_all(ops).expect("every op applies");
}

fn layer<'a>(doc: &'a Doc, comp: &str, id: &str) -> &'a Layer {
    doc.layer(comp, id).expect("the layer exists")
}

// ---------------------------------------------------------------- manifest

#[test]
fn a_valid_base_template_validates() {
    validate(&parse(base())).expect("the base template is valid");
}

#[test]
fn manifest_round_trips_through_json() {
    let t = parse(base());
    let first = serde_json::to_value(&t).unwrap();
    let back = parse(first.clone());
    let second = serde_json::to_value(&back).unwrap();
    assert_eq!(first, second);
    assert_eq!(back.id, "title-card");
    assert_eq!(back.body.len(), 1);
    assert_eq!(back.params.len(), 3);
}

#[test]
fn unknown_top_level_field_is_rejected() {
    let mut v = base();
    v["bogus"] = json!(1);
    assert!(serde_json::from_value::<Template>(v).is_err());
}

#[test]
fn unknown_field_inside_a_param_is_rejected() {
    let mut v = base();
    v["params"]["title.text.size"]["maximum"] = json!(9);
    assert!(serde_json::from_value::<Template>(v).is_err());
}

#[test]
fn error_json_has_the_project_shape() {
    let e = TemplateError {
        code: code::BAD_VERSION,
        message: "m".into(),
        hint: "h".into(),
        fix_op: None,
    };
    let j = e.to_json();
    for key in ["code", "message", "hint", "fix_op", "doc"] {
        assert!(j.get(key).is_some(), "missing {key} in {j}");
    }
    assert!(j["fix_op"].is_null());
    assert_eq!(j["code"], "template-bad-version");
}

// ---------------------------------------------------------------- validate

#[test]
fn validate_rejects_a_bad_version() {
    let t = mutate(|v| v["version"] = json!("1.2"));
    expect_code(&t, code::BAD_VERSION);
}

#[test]
fn validate_rejects_a_leading_zero_version() {
    let t = mutate(|v| v["version"] = json!("01.0.0"));
    expect_code(&t, code::BAD_VERSION);
}

#[test]
fn validate_rejects_a_bad_template_id() {
    let t = mutate(|v| v["id"] = json!("Title Card"));
    expect_code(&t, code::BAD_ID);
}

#[test]
fn validate_rejects_a_binding_to_an_undeclared_param() {
    let t = mutate(|v| v["bindings"][0]["param"] = json!("nope"));
    expect_code(&t, code::UNKNOWN_PARAM);
}

#[test]
fn validate_rejects_a_binding_whose_type_does_not_fit() {
    // A number param bound to the text string.
    let t = mutate(|v| v["bindings"][1]["path"] = json!("layer:title/text.string"));
    expect_code(&t, code::BAD_BINDING);
}

#[test]
fn validate_rejects_a_binding_to_a_missing_field() {
    let t = mutate(|v| v["bindings"][1]["path"] = json!("layer:title/transform.position"));
    expect_code(&t, code::BAD_BINDING);
}

#[test]
fn validate_rejects_a_default_outside_its_bounds() {
    let t = mutate(|v| v["params"]["title.text.size"]["default"] = json!(500));
    expect_code(&t, code::BOUNDS);
}

#[test]
fn validate_rejects_a_default_of_the_wrong_type() {
    let t = mutate(|v| v["params"]["title.text.color"]["default"] = json!(5));
    expect_code(&t, code::BAD_DEFAULT);
}

#[test]
fn validate_rejects_bounds_on_a_string_param() {
    let t = mutate(|v| v["params"]["title.text.string"]["max"] = json!(10));
    expect_code(&t, code::BAD_DEFAULT);
}

#[test]
fn validate_rejects_an_expose_path_that_is_not_in_the_body() {
    let t = mutate(|v| v["expose"] = json!(["layer:title/text.nope"]));
    expect_code(&t, code::BAD_EXPOSE);
}

#[test]
fn validate_rejects_a_malformed_requires_entry() {
    let t = mutate(|v| v["requires"] = json!(["widget:x"]));
    expect_code(&t, code::BAD_REQUIRES);
}

#[test]
fn validate_rejects_duplicate_layer_ids_in_the_body() {
    let t = mutate(|v| {
        let copy = v["body"][0].clone();
        v["body"].as_array_mut().unwrap().push(copy);
    });
    expect_code(&t, code::DUPLICATE_ID);
}

#[test]
fn validate_rejects_a_body_the_document_would_refuse() {
    // A text layer with no text block.
    let t = mutate(|v| {
        v["body"][0].as_object_mut().unwrap().remove("text");
    });
    expect_code(&t, code::BAD_BODY);
}

#[test]
fn validate_rejects_a_preset_with_a_mistyped_value() {
    let t = mutate(|v| v["presets"] = json!({"loud": {"title.text.size": "big"}}));
    expect_code(&t, code::BAD_OVERRIDE);
}

#[test]
fn validate_rejects_an_unknown_override_key_in_an_example() {
    let t = mutate(|v| {
        v["examples"] = json!([{"name": "one", "overrides": {"nope": 1}}]);
    });
    expect_code(&t, code::BAD_OVERRIDE);
}

#[test]
fn validate_rejects_duplicate_example_names() {
    let t = mutate(|v| {
        v["examples"] = json!([
            {"name": "one", "overrides": {}},
            {"name": "one", "overrides": {}}
        ]);
    });
    expect_code(&t, code::DUPLICATE_ID);
}

#[test]
fn validate_rejects_a_bad_assert_code() {
    let t = mutate(|v| v["asserts"] = json!(["Text Overflow"]));
    expect_code(&t, code::BAD_ASSERTS);
}

#[test]
fn validate_rejects_an_empty_licence() {
    let t = mutate(|v| v["licence"]["spdx"] = json!("  "));
    expect_code(&t, code::LICENCE);
}

#[test]
fn validate_rejects_inverted_bounds() {
    let t = mutate(|v| v["bounds"] = json!({"min_duration_s": 5.0, "max_duration_s": 1.0}));
    expect_code(&t, code::BOUNDS);
}

#[test]
fn validate_rejects_a_body_longer_than_its_maximum_duration() {
    // The body ends at 0.2 + 2.8 = 3.0 seconds.
    let t = mutate(|v| v["bounds"] = json!({"max_duration_s": 1.0}));
    expect_code(&t, code::BOUNDS);
}

#[test]
fn validate_rejects_a_placeholder_naming_nothing() {
    let t = mutate(|v| v["body"][0]["text"]["string"] = json!("{{nope}}"));
    expect_code(&t, code::UNKNOWN_PARAM);
}

#[test]
fn validate_rejects_a_transition_without_handles() {
    let mut v = transition_json();
    v.as_object_mut().unwrap().remove("handles");
    expect_code(&parse(v), code::BAD_HANDLES);
}

#[test]
fn validate_rejects_handles_on_a_component() {
    let t = mutate(|v| v["handles"] = json!({"head_s": 0.5, "tail_s": 0.5}));
    expect_code(&t, code::BAD_HANDLES);
}

#[test]
fn validate_rejects_a_transition_without_both_inputs() {
    let mut v = transition_json();
    v["slots"].as_object_mut().unwrap().remove("b");
    expect_code(&parse(v), code::BAD_TRANSITION);
}

#[test]
fn validate_accepts_a_good_transition() {
    validate(&parse(transition_json())).expect("a well-formed transition validates");
}

// ---------------------------------------------------------------- save_from

#[test]
fn save_from_promotes_the_text_and_colours_of_a_layer() {
    let doc = Doc::starter();
    let (t, promoted) = save_from_reported(&doc, "main", "title", "intro-title").unwrap();

    assert_eq!(t.kind, kinema_templates::TemplateKind::Component);
    assert_eq!(t.id, "intro-title");
    for name in ["title.text.string", "title.text.size", "title.text.color"] {
        assert!(t.params.contains_key(name), "missing param {name}");
    }
    assert_eq!(t.params["title.text.string"].default, json!("HELLO KINEMA"));
    assert_eq!(t.params["title.text.color"].default, json!("#f4f6fa"));
    assert_eq!(t.params["title.text.size"].default, json!(96.0));

    let paths: Vec<&str> = promoted.iter().map(|p| p.path.as_str()).collect();
    assert!(paths.contains(&"comp:main/title/text.string"), "{paths:?}");
    assert_eq!(promoted.len(), 3, "{promoted:?}");
    assert!(
        t.requires.iter().any(|r| r.starts_with("font:")),
        "{:?}",
        t.requires
    );
    validate(&t).expect("the saved template validates");
}

#[test]
fn a_saved_template_with_no_overrides_reproduces_the_layer() {
    let doc = Doc::starter();
    let t = save_from(&doc, "main", "title", "intro-title").unwrap();
    let inst = instantiate(&t, "main", 0.0, &json!({}), "copy").unwrap();

    let mut d = doc.clone();
    apply_all(&mut d, &inst.ops);
    let original = layer(&doc, "main", "title").text.as_ref().unwrap();
    let copied = layer(&d, "main", "copy.title").text.as_ref().unwrap();
    assert_eq!(copied.string, original.string);
    assert_eq!(copied.size, original.size);
    assert_eq!(copied.color, original.color);
}

#[test]
fn an_instance_with_a_text_override_shows_the_new_text() {
    let doc = Doc::starter();
    let t = save_from(&doc, "main", "title", "intro-title").unwrap();
    let inst = instantiate(
        &t,
        "main",
        1.0,
        &json!({"title.text.string": "NEW TITLE"}),
        "a",
    )
    .unwrap();

    let mut d = doc.clone();
    apply_all(&mut d, &inst.ops);
    let copied = layer(&d, "main", "a.title");
    assert_eq!(copied.text.as_ref().unwrap().string, "NEW TITLE");
    // The start moved by `at`: the starter's title starts at 0.2 seconds.
    assert!(
        (copied.start - 1.2).abs() < 1e-9,
        "start was {}",
        copied.start
    );
    assert!(d.validate().is_empty(), "{:?}", d.validate());
}

#[test]
fn a_shape_colour_is_promoted_and_can_be_overridden() {
    let doc = Doc::starter();
    let t = save_from(&doc, "main", "accent", "rule").unwrap();
    assert!(
        t.params.contains_key("accent.shape.color"),
        "{:?}",
        t.params.keys()
    );

    let inst = instantiate(
        &t,
        "main",
        0.0,
        &json!({"accent.shape.color": "#ff0000"}),
        "r",
    )
    .unwrap();
    let mut d = doc.clone();
    apply_all(&mut d, &inst.ops);
    let shape = layer(&d, "main", "r.accent").shape.as_ref().unwrap();
    assert_eq!(
        shape.fill_at(0.0, &d).unwrap(),
        Some(Rgba::opaque(255, 0, 0))
    );
}

#[test]
fn a_constant_position_is_promoted_and_an_override_moves_the_instance() {
    let mut doc = Doc::starter();
    {
        let accent = doc
            .comps
            .get_mut("main")
            .unwrap()
            .layers
            .iter_mut()
            .find(|l| l.id == "accent")
            .unwrap();
        // The starter keyframes this one; a literal is what can be promoted.
        accent.transform.position = Some(Prop::constant(json!([300.0, 200.0])));
    }
    let (t, promoted) = save_from_reported(&doc, "main", "accent", "rule").unwrap();
    assert!(
        promoted
            .iter()
            .any(|p| p.path == "comp:main/accent/transform.position"),
        "the position is promoted: {promoted:?}"
    );
    assert!(
        t.params.contains_key("accent.transform.position"),
        "{:?}",
        t.params.keys()
    );
    validate(&t).expect("a point param validates against an array field");

    let inst = instantiate(
        &t,
        "main",
        0.0,
        &json!({"accent.transform.position": [640.0, 360.0]}),
        "r",
    )
    .unwrap();
    let mut d = doc.clone();
    apply_all(&mut d, &inst.ops);
    let pos = layer(&d, "main", "r.accent")
        .transform
        .position
        .as_ref()
        .expect("the moved layer keeps a position");
    assert_eq!(pos.eval_vec2(0.0, &d).unwrap(), [640.0, 360.0]);

    // A point is two numbers, and a one-number array is refused by name.
    let err = instantiate(
        &t,
        "main",
        0.0,
        &json!({"accent.transform.position": [640.0]}),
        "bad",
    )
    .unwrap_err();
    assert_eq!(err.code, code::BAD_OVERRIDE);
    assert!(
        err.message.contains("accent.transform.position"),
        "{}",
        err.message
    );
}

#[test]
fn a_colour_override_that_is_not_a_colour_is_rejected_by_name() {
    let doc = Doc::starter();
    let t = save_from(&doc, "main", "accent", "rule").unwrap();
    let err = instantiate(&t, "main", 0.0, &json!({"accent.shape.color": "red"}), "r").unwrap_err();
    assert_eq!(err.code, code::BAD_OVERRIDE);
    assert!(
        err.message.contains("accent.shape.color"),
        "{}",
        err.message
    );
}

#[test]
fn save_from_reports_missing_layers_and_bad_ids() {
    let doc = Doc::starter();
    assert_eq!(
        save_from(&doc, "main", "nope", "x").unwrap_err().code,
        code::NOT_FOUND
    );
    assert_eq!(
        save_from(&doc, "nocomp", "title", "x").unwrap_err().code,
        code::NOT_FOUND
    );
    assert_eq!(
        save_from(&doc, "main", "title", "Bad Id").unwrap_err().code,
        code::BAD_ID
    );
}

#[test]
fn a_linked_property_is_not_promoted_and_its_layer_comes_along() {
    let mut doc = Doc::starter();
    {
        let c = doc.comps.get_mut("main").unwrap();
        let title = c.layers.iter_mut().find(|l| l.id == "title").unwrap();
        title.opacity = Prop {
            link: Some("comp:main/layer:accent/opacity".into()),
            ..Prop::empty()
        };
    }
    let (t, promoted) = save_from_reported(&doc, "main", "title", "linked").unwrap();

    // Body order follows the document: accent comes before title.
    let ids: Vec<&str> = t.body.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids, ["accent", "title"], "the linked layer is pulled in");
    assert!(
        !promoted.iter().any(|p| p.path.ends_with("/opacity")),
        "{promoted:?}"
    );

    let inst = instantiate(&t, "main", 0.0, &json!({}), "k").unwrap();
    let title_op = inst
        .ops
        .iter()
        .find(|op| matches!(op, Op::InsertLayer { layer, .. } if layer.id == "k.title"))
        .expect("an insert for k.title");
    let Op::InsertLayer { layer: l, .. } = title_op else {
        panic!("an insert");
    };
    assert_eq!(
        l.opacity.link.as_deref(),
        Some("comp:main/layer:k.accent/opacity"),
        "the link is re-pointed at the instance"
    );
    let mut d = doc.clone();
    apply_all(&mut d, &inst.ops);
    d.eval_comp("main", 0.5)
        .expect("the linked opacity evaluates");
}

#[test]
fn a_link_out_of_the_comp_is_refused() {
    let mut doc = Doc::starter();
    {
        let c = doc.comps.get_mut("main").unwrap();
        let title = c.layers.iter_mut().find(|l| l.id == "title").unwrap();
        title.opacity = Prop {
            link: Some("comp:elsewhere/layer:x/opacity".into()),
            ..Prop::empty()
        };
    }
    let err = save_from(&doc, "main", "title", "x").unwrap_err();
    assert_eq!(err.code, code::EXTERNAL_LINK);
}

// ---------------------------------------------------------------- instantiate

#[test]
fn an_out_of_bounds_override_is_rejected_and_names_the_param() {
    let t = parse(base());
    let err = instantiate(&t, "main", 0.0, &json!({"title.text.size": 500}), "a").unwrap_err();
    assert_eq!(err.code, code::BAD_OVERRIDE);
    assert!(err.message.contains("title.text.size"), "{}", err.message);
}

#[test]
fn an_override_of_the_wrong_type_is_rejected_and_names_the_param() {
    let t = parse(base());
    let err = instantiate(&t, "main", 0.0, &json!({"title.text.string": 5}), "a").unwrap_err();
    assert_eq!(err.code, code::BAD_OVERRIDE);
    assert!(err.message.contains("title.text.string"), "{}", err.message);
}

#[test]
fn an_override_for_an_undeclared_param_is_rejected() {
    let t = parse(base());
    let err = instantiate(&t, "main", 0.0, &json!({"nope": 1}), "a").unwrap_err();
    assert_eq!(err.code, code::BAD_OVERRIDE);
}

#[test]
fn instances_with_different_ids_apply_cleanly_and_do_not_collide() {
    let t = parse(base());
    let a = instantiate(&t, "main", 0.0, &json!({}), "a").unwrap();
    let b = instantiate(&t, "main", 3.0, &json!({"title.text.string": "B"}), "b").unwrap();

    let mut doc = Doc::starter();
    apply_all(&mut doc, &a.ops);
    apply_all(&mut doc, &b.ops);

    assert!(doc
        .comp("main")
        .unwrap()
        .layers
        .iter()
        .any(|l| l.id == "a.title"));
    assert!(doc
        .comp("main")
        .unwrap()
        .layers
        .iter()
        .any(|l| l.id == "b.title"));
    assert!(doc.validate().is_empty(), "{:?}", doc.validate());
    assert_eq!(a.layer_ids, ["a.title"]);
    assert_eq!(b.layer_ids, ["b.title"]);
}

#[test]
fn reusing_an_instance_id_is_refused_by_the_document() {
    let t = parse(base());
    let a = instantiate(&t, "main", 0.0, &json!({}), "dup").unwrap();
    let mut doc = Doc::starter();
    apply_all(&mut doc, &a.ops);
    assert!(
        doc.apply_all(&a.ops).is_err(),
        "a second apply of the same ids must fail"
    );
}

#[test]
fn start_times_are_shifted_by_at() {
    let t = parse(base());
    let inst = instantiate(&t, "main", 2.0, &json!({}), "s").unwrap();
    let Op::InsertLayer { layer, .. } = &inst.ops[0] else {
        panic!("an insert");
    };
    assert!(
        (layer.start - 2.2).abs() < 1e-9,
        "start was {}",
        layer.start
    );
    assert!((layer.duration - 2.8).abs() < 1e-9);
}

#[test]
fn a_negative_or_non_finite_start_is_refused() {
    let t = parse(base());
    assert_eq!(
        instantiate(&t, "main", -1.0, &json!({}), "a")
            .unwrap_err()
            .code,
        code::BAD_INSTANCE
    );
    assert_eq!(
        instantiate(&t, "main", f64::NAN, &json!({}), "a")
            .unwrap_err()
            .code,
        code::BAD_INSTANCE
    );
}

#[test]
fn an_instance_id_with_a_dot_is_refused() {
    let t = parse(base());
    assert_eq!(
        instantiate(&t, "main", 0.0, &json!({}), "a.b")
            .unwrap_err()
            .code,
        code::BAD_INSTANCE
    );
}

#[test]
fn each_op_is_an_insert_with_a_template_reason() {
    let t = parse(base());
    let inst = instantiate(&t, "main", 0.0, &json!({}), "r").unwrap();
    assert_eq!(inst.ops.len(), 1);
    let reason = inst.ops[0].reason();
    assert!(reason.contains("title-card@0.1.0"), "{reason}");
    assert_eq!(inst.instance.template_id, "title-card");
    assert_eq!(inst.instance.template_version, "0.1.0");
    assert_eq!(inst.instance.instance_id, "r");
}

#[test]
fn instantiation_is_deterministic() {
    let t = parse(base());
    let ov = json!({"title.text.string": "SAME", "title.text.color": "#ABCDEF"});
    let one = instantiate(&t, "main", 1.5, &ov, "d").unwrap();
    let two = instantiate(&t, "main", 1.5, &ov, "d").unwrap();
    let j1 = serde_json::to_string(&one.ops).unwrap();
    let j2 = serde_json::to_string(&two.ops).unwrap();
    assert_eq!(j1, j2);
    assert_eq!(one.layer_ids, two.layer_ids);

    let doc = Doc::starter();
    let s1 = serde_json::to_string(&save_from(&doc, "main", "title", "t").unwrap()).unwrap();
    let s2 = serde_json::to_string(&save_from(&doc, "main", "title", "t").unwrap()).unwrap();
    assert_eq!(s1, s2);
}

#[test]
fn colours_are_stored_in_canonical_hex() {
    let t = parse(base());
    let inst = instantiate(
        &t,
        "main",
        0.0,
        &json!({"title.text.color": "#ABCDEF"}),
        "c",
    )
    .unwrap();
    let Op::InsertLayer { layer, .. } = &inst.ops[0] else {
        panic!("an insert");
    };
    assert_eq!(
        layer.text.as_ref().unwrap().color,
        Rgba::opaque(0xab, 0xcd, 0xef)
    );
}

#[test]
fn a_transition_fills_its_slot_placeholders() {
    let t = parse(transition_json());
    let inst = instantiate(
        &t,
        "main",
        0.0,
        &json!({"slots": {"a": "comp:main/layer:bg", "b": "comp:main/layer:accent"}}),
        "x",
    )
    .unwrap();
    let Op::InsertLayer { layer, .. } = &inst.ops[0] else {
        panic!("an insert");
    };
    assert_eq!(layer.text.as_ref().unwrap().string, "A:comp:main/layer:bg");
}

#[test]
fn a_missing_required_slot_is_refused() {
    let t = parse(transition_json());
    let err = instantiate(
        &t,
        "main",
        0.0,
        &json!({"slots": {"a": "comp:main/layer:bg"}}),
        "x",
    )
    .unwrap_err();
    assert_eq!(err.code, code::MISSING_SLOT);
    assert!(err.message.contains('b'), "{}", err.message);
}

#[test]
fn a_slot_that_the_template_does_not_declare_is_refused() {
    let t = parse(transition_json());
    let err = instantiate(
        &t,
        "main",
        0.0,
        &json!({"slots": {"a": "x", "b": "y", "c": "z"}}),
        "x",
    )
    .unwrap_err();
    assert_eq!(err.code, code::BAD_SLOT);
}

// ---------------------------------------------------------------- transitions

fn cut_template() -> Template {
    parse(transition_json())
}

#[test]
fn both_handles_covered_need_no_fallback() {
    let r = verify_handles(&cut_template(), 1.0, 1.0);
    assert!(r.ok, "{}", r.words);
    assert!(r.outgoing_tail.satisfied && r.incoming_head.satisfied);
    assert_eq!(r.outgoing_tail.fallback, None);
    assert_eq!(r.incoming_head.fallback, None);
}

#[test]
fn exactly_enough_media_counts_as_covered() {
    let r = verify_handles(&cut_template(), 0.5, 0.5);
    assert!(r.ok, "{}", r.words);
}

#[test]
fn a_short_outgoing_tail_freezes_its_last_frame() {
    let r = verify_handles(&cut_template(), 0.2, 1.0);
    assert!(!r.ok);
    assert_eq!(r.outgoing_tail.fallback, Some(Fallback::Freeze));
    let freeze = r.outgoing_tail.freeze_s.unwrap();
    assert!((freeze - 0.3).abs() < 1e-9, "freeze was {freeze}");
    assert_eq!(r.incoming_head.fallback, None);
}

#[test]
fn a_short_incoming_head_stretches_by_the_factor_needed() {
    let r = verify_handles(&cut_template(), 1.0, 0.25);
    assert!(!r.ok);
    assert_eq!(r.incoming_head.fallback, Some(Fallback::Stretch));
    let factor = r.incoming_head.stretch_factor.unwrap();
    assert!((factor - 2.0).abs() < 1e-9, "factor was {factor}");
    assert_eq!(r.outgoing_tail.fallback, None);
}

#[test]
fn no_media_on_a_side_leaves_no_fallback_and_says_why() {
    let r = verify_handles(&cut_template(), 0.0, 0.0);
    assert!(!r.ok);
    assert_eq!(r.outgoing_tail.fallback, None);
    assert_eq!(r.incoming_head.fallback, None);
    assert!(
        r.words.contains("no media") || r.words.contains("no frame"),
        "{}",
        r.words
    );
}

#[test]
fn land_on_beat_snaps_within_tolerance() {
    let beats = [0.0, 0.5, 1.0, 1.5];
    assert_eq!(land_on_beat(0.52, &beats, 0.05), Some(0.5));
    let snap = land_on_beat_report(0.52, &beats, 0.05).unwrap();
    assert_eq!(snap.at, 0.5);
    assert!(
        (snap.shift_s + 0.02).abs() < 1e-9,
        "shift was {}",
        snap.shift_s
    );
}

#[test]
fn land_on_beat_leaves_a_cut_alone_beyond_tolerance() {
    let beats = [0.0, 0.5, 1.0, 1.5];
    assert_eq!(land_on_beat(0.7, &beats, 0.05), None);
    assert_eq!(land_on_beat_report(0.7, &beats, 0.05), None);
}

#[test]
fn land_on_beat_ties_go_to_the_earlier_beat() {
    assert_eq!(land_on_beat(0.25, &[0.0, 0.5], 0.25), Some(0.0));
}

#[test]
fn land_on_beat_ignores_non_finite_beats_and_bad_inputs() {
    assert_eq!(land_on_beat(0.5, &[f64::NAN, 0.5], 0.01), Some(0.5));
    assert_eq!(land_on_beat(f64::NAN, &[0.5], 0.1), None);
    assert_eq!(land_on_beat(0.5, &[0.5], -1.0), None);
}

// ---------------------------------------------------------------- affected instances

#[test]
fn affected_instances_returns_only_the_matching_template_in_order() {
    let link = |instance: &str, template: &str| InstanceLink {
        instance_id: instance.into(),
        template_id: template.into(),
        template_version: "0.1.0".into(),
        overrides: json!({}),
    };
    let links = vec![
        link("i1", "title-card"),
        link("i2", "lower-third"),
        link("i3", "title-card"),
    ];
    assert_eq!(affected_instances(&links, "title-card"), ["i1", "i3"]);
    assert_eq!(affected_instances(&links, "lower-third"), ["i2"]);
    assert!(affected_instances(&links, "nothing").is_empty());
}
