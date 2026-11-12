//! Media layers, masks and instances in the document model.

use kinema_doc::{
    Asset, AudioClip, AudioRole, Doc, Instance, LayerKind, Mask, MaskMode, MaskShape, MediaOpts,
    Op, PathPoint,
};
use serde_json::json;

fn asset(id: &str, kind: &str) -> Asset {
    Asset {
        id: id.into(),
        kind: kind.into(),
        path: format!("assets/{id}"),
        digest: String::new(),
        licence: None,
    }
}

fn media_layer(id: &str, kind: LayerKind, source: Option<&str>) -> kinema_doc::Layer {
    let mut l = Doc::starter().comps["main"].layers[0].clone();
    l.id = id.into();
    l.kind = kind;
    l.solid = None;
    l.source = source.map(str::to_string);
    l
}

fn insert(doc: &mut Doc, layer: kinema_doc::Layer) {
    doc.apply(&Op::InsertLayer {
        comp: "main".into(),
        index: None,
        layer: Box::new(layer),
        reason: "test".into(),
    })
    .unwrap();
}

fn set_asset(doc: &mut Doc, id: &str, kind: &str) {
    doc.apply(&Op::SetAsset {
        asset: asset(id, kind),
        reason: "test".into(),
    })
    .unwrap();
}

fn ellipse(id: &str) -> Mask {
    Mask {
        id: id.into(),
        shape: MaskShape::Ellipse {
            size: [400.0, 300.0],
        },
        mode: MaskMode::Add,
        position: [0.0, 0.0],
        opacity: 1.0,
        feather: 6.0,
        expansion: 0.0,
        invert: false,
    }
}

fn corner(x: f64, y: f64) -> PathPoint {
    PathPoint {
        p: [x, y],
        handle_in: [0.0; 2],
        handle_out: [0.0; 2],
    }
}

#[test]
fn media_layers_must_name_an_asset_of_the_right_kind() {
    let mut doc = Doc::starter();
    let mut audio = media_layer("vo", LayerKind::Audio, Some("voice"));
    audio.audio = Some(AudioClip::default());
    let mut photo = media_layer("photo", LayerKind::Image, Some("voice"));
    photo.media = Some(MediaOpts::default());
    insert(&mut doc, audio);
    insert(&mut doc, photo);

    let problems = doc.validate();
    assert!(
        problems
            .iter()
            .any(|p| p.contains("`vo`") && p.contains("not an asset")),
        "{problems:?}"
    );

    set_asset(&mut doc, "voice", "audio");
    let problems = doc.validate();
    assert!(!problems.iter().any(|p| p.contains("`vo`")), "{problems:?}");
    assert!(
        problems
            .iter()
            .any(|p| p.contains("`photo`") && p.contains("audio asset")),
        "an image layer pointing at audio must say so: {problems:?}"
    );
}

#[test]
fn an_audio_layer_needs_its_role() {
    let mut doc = Doc::starter();
    set_asset(&mut doc, "v", "audio");
    insert(&mut doc, media_layer("vo", LayerKind::Audio, Some("v")));
    assert!(doc.validate().iter().any(|p| p.contains("no audio block")));
    doc.apply(&Op::SetMedia {
        comp: "main".into(),
        layer: "vo".into(),
        source: Some("v".into()),
        media: None,
        audio: Some(AudioClip {
            role: AudioRole::Bed,
            gain_db: -3.0,
            ..AudioClip::default()
        }),
        reason: "bed".into(),
    })
    .unwrap();
    assert!(doc.validate().is_empty(), "{:?}", doc.validate());
}

#[test]
fn set_media_refuses_an_unknown_asset_and_a_bad_speed() {
    let mut doc = Doc::starter();
    insert(&mut doc, media_layer("clip", LayerKind::Video, None));
    let op = |source: Option<&str>, speed: f64| Op::SetMedia {
        comp: "main".into(),
        layer: "clip".into(),
        source: source.map(str::to_string),
        media: Some(MediaOpts {
            speed,
            ..MediaOpts::default()
        }),
        audio: None,
        reason: "t".into(),
    };
    assert!(doc.apply(&op(Some("nope"), 1.0)).is_err());
    set_asset(&mut doc, "c", "video");
    assert!(doc.apply(&op(Some("c"), 0.0)).is_err());
    assert!(doc.apply(&op(Some("c"), 2.0)).is_ok());
}

#[test]
fn masks_round_trip_through_their_inverse_and_the_journal_format() {
    let mut doc = Doc::starter();
    let before = doc.comps["main"].layers[0].masks.clone();
    let layer = doc.comps["main"].layers[0].id.clone();
    let op = Op::SetMasks {
        comp: "main".into(),
        layer,
        masks: vec![ellipse("round")],
        reason: "crop".into(),
    };
    let applied = doc.apply(&op).unwrap();
    assert_eq!(doc.comps["main"].layers[0].masks.len(), 1);
    let inverse = applied.inverse.expect("set-masks has an inverse");
    doc.apply(&inverse).unwrap();
    assert_eq!(doc.comps["main"].layers[0].masks, before);

    // The op survives the JSON `kin apply` reads.
    let wire = serde_json::to_value(&op).unwrap();
    assert_eq!(wire["op"], "set-masks");
    let back: Op = serde_json::from_value(wire).unwrap();
    assert_eq!(
        serde_json::to_value(&back).unwrap(),
        serde_json::to_value(&op).unwrap()
    );
}

#[test]
fn a_mask_that_cannot_be_drawn_is_refused_with_the_reason() {
    let mut doc = Doc::starter();
    let layer = doc.comps["main"].layers[0].id.clone();
    let masks = |m: Vec<Mask>| Op::SetMasks {
        comp: "main".into(),
        layer: layer.clone(),
        masks: m,
        reason: "t".into(),
    };

    let open = Mask {
        shape: MaskShape::Path {
            points: vec![corner(0.0, 0.0), corner(10.0, 0.0), corner(10.0, 10.0)],
            closed: false,
        },
        ..ellipse("open")
    };
    let err = doc.apply(&masks(vec![open])).unwrap_err().to_string();
    assert!(err.contains("open path"), "{err}");

    let mut faint = ellipse("faint");
    faint.opacity = 1.5;
    assert!(doc.apply(&masks(vec![faint])).is_err());
    let mut nan = ellipse("nan");
    nan.feather = f64::NAN;
    assert!(doc.apply(&masks(vec![nan])).is_err());
    let tiny = Mask {
        shape: MaskShape::Rect {
            size: [0.0, 5.0],
            radius: 0.0,
        },
        ..ellipse("tiny")
    };
    assert!(doc.apply(&masks(vec![tiny])).is_err());
    assert!(doc.apply(&masks(vec![ellipse("a"), ellipse("a")])).is_err());
    assert!(
        doc.comps["main"].layers[0].masks.is_empty(),
        "a refused op must change nothing"
    );
}

#[test]
fn a_layer_with_masks_media_and_audio_survives_json() {
    let mut l = media_layer("clip", LayerKind::Video, Some("c"));
    l.media = Some(MediaOpts {
        offset: 1.5,
        speed: 0.5,
        looping: true,
        ..MediaOpts::default()
    });
    l.masks = vec![ellipse("m")];
    let wire = serde_json::to_value(&l).unwrap();
    assert_eq!(wire["media"]["loop"], json!(true));
    assert_eq!(wire["kind"], "video");
    let back: kinema_doc::Layer = serde_json::from_value(wire).unwrap();
    assert_eq!(
        serde_json::to_value(&back).unwrap(),
        serde_json::to_value(&l).unwrap()
    );

    // An old document with none of the new fields still reads.
    let old = serde_json::to_value(Doc::starter().comps["main"].layers[0].clone()).unwrap();
    assert!(old.get("masks").is_none() && old.get("media").is_none());
    let _: kinema_doc::Layer = serde_json::from_value(old).unwrap();
}

#[test]
fn instances_record_what_a_template_made_and_notice_when_it_is_damaged() {
    let mut doc = Doc::starter();
    let layer = doc.comps["main"].layers[0].id.clone();
    let inst = Instance {
        template: "headline".into(),
        version: "0.1.0".into(),
        comp: "main".into(),
        layers: vec![layer.clone()],
        overrides: json!({"title.text.string": "HI"}),
    };
    let set = Op::SetInstance {
        id: "intro".into(),
        instance: inst.clone(),
        reason: "t".into(),
    };
    let remove = Op::RemoveInstance {
        id: "intro".into(),
        reason: "t".into(),
    };

    let applied = doc.apply(&set).unwrap();
    assert_eq!(doc.instances["intro"], inst);
    assert!(doc.validate().is_empty());

    // Undo removes it, and removing something absent is an error, not a silent no-op.
    doc.apply(&applied.inverse.unwrap()).unwrap();
    assert!(doc.instances.is_empty());
    assert!(doc.apply(&remove).is_err());

    // Deleting a layer an instance made is reported, not silently forgotten.
    doc.apply(&set).unwrap();
    doc.apply(&Op::DeleteLayer {
        comp: "main".into(),
        layer,
        reason: "t".into(),
    })
    .unwrap();
    assert!(
        doc.validate()
            .iter()
            .any(|p| p.contains("instance `intro`") && p.contains("no longer in comp")),
        "{:?}",
        doc.validate()
    );
}

#[test]
fn an_empty_instance_table_is_not_written_to_disk() {
    let doc = Doc::starter();
    let text = doc.to_pretty().unwrap();
    assert!(
        !text.contains("instances"),
        "no empty table should be written"
    );
    let back = Doc::parse(&text).unwrap();
    assert_eq!(
        serde_json::to_value(&back).unwrap(),
        serde_json::to_value(&doc).unwrap()
    );
}
