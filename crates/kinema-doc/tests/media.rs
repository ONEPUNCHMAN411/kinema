//! Media layers, masks and instances in the document model.

use kinema_doc::{
    Asset, AudioClip, AudioRole, Doc, Instance, Keyframe, LayerKind, Mask, MaskMode, MaskShape,
    MediaOpts, Op, PathPoint, Prop,
};
use serde_json::json;

fn asset(id: &str, kind: &str) -> Asset {
    Asset {
        tier: None,
        id: id.into(),
        kind: kind.into(),
        path: format!("assets/{id}"),
        digest: String::new(),
        licence: None,
        compose: None,
        media: None,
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
        position: Prop::constant(json!([0.0, 0.0])),
        opacity: Prop::number(1.0),
        feather: Prop::number(6.0),
        expansion: Prop::number(0.0),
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
    faint.opacity = Prop::number(1.5);
    assert!(doc.apply(&masks(vec![faint])).is_err());
    let mut nan = ellipse("nan");
    nan.feather = Prop::number(f64::NAN);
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
fn an_asset_records_what_the_file_is_and_an_old_asset_still_reads() {
    let mut doc = Doc::starter();
    let mut pic = asset("pic", "image");
    pic.media = Some(kinema_doc::MediaInfo {
        width: Some(1920),
        height: Some(1080),
        ..Default::default()
    });
    doc.apply(&Op::SetAsset {
        asset: pic.clone(),
        reason: "t".into(),
    })
    .unwrap();
    assert!(doc.validate().is_empty());

    let wire = serde_json::to_value(&doc).unwrap();
    assert_eq!(wire["assets"]["pic"]["media"]["width"], json!(1920));
    assert!(
        wire["assets"]["pic"]["media"].get("duration_s").is_none(),
        "a still has no duration, and an absent field is not written"
    );
    let back = Doc::parse(&serde_json::to_string(&doc).unwrap()).unwrap();
    assert_eq!(back.assets["pic"], pic);

    // An asset recorded before this existed reads as having no media info, not as zeroes.
    let old: Asset =
        serde_json::from_value(json!({"id": "x", "kind": "image", "path": "p.png", "digest": "d"}))
            .unwrap();
    assert!(old.media.is_none());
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

#[test]
fn a_mask_can_move_and_fade_over_time() {
    let mut doc = Doc::starter();
    let layer = doc.comps["main"].layers[0].id.clone();
    let mut moving = ellipse("moving");
    moving.position = Prop::keyframed(
        vec![
            Keyframe {
                t: 0.0,
                v: json!([-200.0, 0.0]),
            },
            Keyframe {
                t: 2.0,
                v: json!([200.0, 40.0]),
            },
        ],
        None,
    );
    moving.opacity = Prop::number(0.5);
    doc.apply(&Op::SetMasks {
        comp: "main".into(),
        layer,
        masks: vec![moving.clone()],
        reason: "a cut that travels".into(),
    })
    .expect("a keyframed mask position is a valid mask");

    let at0 = moving.resolve(0.0, &doc).unwrap();
    let at1 = moving.resolve(1.0, &doc).unwrap();
    assert_eq!(at0.position, [-200.0, 0.0], "first keyframe");
    assert_eq!(at1.position, [0.0, 20.0], "halfway between the keyframes");
    assert_eq!(at1.opacity, 0.5);
    assert_eq!(at1.feather, 6.0, "an untouched property keeps its constant");

    // The keyframes survive the wire, and a mask that states nothing animates defaults to
    // the origin at full opacity rather than failing to resolve.
    let wire = serde_json::to_value(&moving).unwrap();
    assert!(wire["position"]["kf"].is_array(), "{wire}");
    let back: Mask = serde_json::from_value(wire).unwrap();
    assert_eq!(back, moving);
    let bare: Mask = serde_json::from_value(
        json!({"id": "p", "shape": {"type": "ellipse", "size": [10.0, 10.0]}}),
    )
    .unwrap();
    let resolved = bare.resolve(9.0, &doc).unwrap();
    assert_eq!(resolved.position, [0.0, 0.0]);
    assert_eq!(resolved.opacity, 1.0);
    assert_eq!(resolved.feather, 0.0);
}

#[test]
fn a_constant_mask_value_is_checked_and_an_animated_one_is_clamped() {
    let mut doc = Doc::starter();
    let layer = doc.comps["main"].layers[0].id.clone();
    let mut m = ellipse("fade");
    m.opacity = Prop::number(1.7);
    let op = |masks: Vec<Mask>| Op::SetMasks {
        comp: "main".into(),
        layer: layer.clone(),
        masks,
        reason: "t".into(),
    };
    assert!(
        doc.apply(&op(vec![m.clone()])).is_err(),
        "a constant above 1 is a document mistake, not something to clamp"
    );

    // A keyframe can overshoot the range while it travels; resolve clamps each instant so
    // the mask never cuts with more than full coverage or less than none.
    m.opacity = Prop::keyframed(
        vec![
            Keyframe {
                t: 0.0,
                v: json!(1.7),
            },
            Keyframe {
                t: 1.0,
                v: json!(-0.2),
            },
        ],
        None,
    );
    doc.apply(&op(vec![m.clone()])).unwrap();
    assert_eq!(m.resolve(0.0, &doc).unwrap().opacity, 1.0);
    assert_eq!(m.resolve(1.0, &doc).unwrap().opacity, 0.0);
}

#[test]
fn an_absent_media_time_is_not_written_and_speed_mapping_is_unchanged() {
    let opts = MediaOpts {
        offset: 1.5,
        speed: 0.5,
        ..MediaOpts::default()
    };
    let v = serde_json::to_value(&opts).unwrap();
    assert!(
        v.get("time").is_none(),
        "absent time must not serialise: {v}"
    );
    let doc = Doc::starter();
    assert_eq!(opts.source_seconds(2.0, &doc).unwrap(), 1.5 + 2.0 * 0.5);
}

#[test]
fn a_media_time_replaces_speed_and_offset() {
    let doc = Doc::starter();
    let opts = MediaOpts {
        offset: 9.0,
        speed: 4.0,
        time: Some(Prop::number(3.0)),
        ..MediaOpts::default()
    };
    assert_eq!(opts.source_seconds(0.0, &doc).unwrap(), 3.0);
    assert_eq!(opts.source_seconds(5.0, &doc).unwrap(), 3.0);
    let back: MediaOpts = serde_json::from_value(serde_json::to_value(&opts).unwrap()).unwrap();
    assert_eq!(back, opts);
}

#[test]
fn keyframed_media_time_ramps_reverses_and_freezes() {
    let doc = Doc::starter();
    let kf = |t: f64, v: f64| Keyframe { t, v: json!(v) };
    let ramp = MediaOpts {
        time: Some(Prop::keyframed(vec![kf(0.0, 0.0), kf(4.0, 2.0)], None)),
        ..MediaOpts::default()
    };
    assert!((ramp.source_seconds(1.0, &doc).unwrap() - 0.5).abs() < 1e-9);
    assert!((ramp.source_seconds(4.0, &doc).unwrap() - 2.0).abs() < 1e-9);

    let reverse = MediaOpts {
        time: Some(Prop::keyframed(vec![kf(0.0, 4.0), kf(2.0, 0.0)], None)),
        ..MediaOpts::default()
    };
    let seq: Vec<f64> = [0.0, 0.5, 1.0, 1.5, 2.0]
        .iter()
        .map(|&t| reverse.source_seconds(t, &doc).unwrap())
        .collect();
    assert!(
        seq.windows(2).all(|w| w[1] < w[0]),
        "reverse must descend: {seq:?}"
    );

    let freeze = MediaOpts {
        time: Some(Prop::keyframed(
            vec![kf(0.0, 1.0), kf(2.0, 3.0)],
            Some("hold".into()),
        )),
        ..MediaOpts::default()
    };
    assert_eq!(freeze.source_seconds(0.5, &doc).unwrap(), 1.0);
    assert_eq!(freeze.source_seconds(1.5, &doc).unwrap(), 1.0);
}

/// The source seconds a renderer samples for each frame of a layer starting at `start`,
/// using the same instants the frame loop uses (`doc.frame_time`).
fn sampled_source(
    doc: &Doc,
    opts: &MediaOpts,
    start: f64,
    frames: std::ops::Range<u32>,
) -> Vec<f64> {
    frames
        .map(|f| opts.source_seconds(doc.frame_time(f) - start, doc).unwrap())
        .collect()
}

#[test]
fn a_reverse_plays_source_frames_backwards_frame_by_frame() {
    let doc = Doc::starter();
    let opts = MediaOpts {
        time: Some(Prop::keyframed(
            vec![
                Keyframe {
                    t: 0.0,
                    v: json!(4.0),
                },
                Keyframe {
                    t: 2.0,
                    v: json!(0.0),
                },
            ],
            None,
        )),
        ..MediaOpts::default()
    };
    let fps = doc.fps.as_f64();
    let frames = 0..(2.0 * fps) as u32;
    let s = sampled_source(&doc, &opts, 0.0, frames.clone());
    assert!((s[0] - 4.0).abs() < 1e-9);
    assert!(
        s.windows(2).all(|w| w[1] < w[0]),
        "reverse must step backwards: {s:?}"
    );
    let last = *s.last().unwrap();
    assert!(
        (0.0..0.1).contains(&last),
        "ends near the clip start: {last}"
    );
}

#[test]
fn a_freeze_samples_one_source_instant_for_every_held_frame() {
    let doc = Doc::starter();
    let opts = MediaOpts {
        time: Some(Prop::keyframed(
            vec![
                Keyframe {
                    t: 0.0,
                    v: json!(1.5),
                },
                Keyframe {
                    t: 1.0,
                    v: json!(1.5),
                },
                Keyframe {
                    t: 2.0,
                    v: json!(3.0),
                },
            ],
            Some("hold".into()),
        )),
        ..MediaOpts::default()
    };
    let fps = doc.fps.as_f64();
    let held = sampled_source(&doc, &opts, 0.0, 0..(0.9 * fps) as u32);
    assert!(
        held.iter().all(|&s| s == 1.5),
        "hold keeps one source time: {held:?}"
    );
}
