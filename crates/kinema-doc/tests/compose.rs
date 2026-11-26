//! Compose assets: the serde shape, byte-identical output for every other asset, and the
//! validation a compose asset and a video layer must pass.

use kinema_doc::{Asset, ComposeAsset, Doc, Layer, LayerKind, Op};

fn compose_asset(manifest_digest: &str) -> Asset {
    Asset {
        tier: None,
        id: "shot".into(),
        kind: "compose".into(),
        path: ".kinema/compose/shot".into(),
        digest: String::new(),
        licence: None,
        compose: Some(ComposeAsset {
            handles: 0,
            entry: "apple.tsx".into(),
            comp: "apple".into(),
            props: serde_json::Map::new(),
            fps: 30.0,
            frames: 6,
            width: 320,
            height: 180,
            bake_dir: ".kinema/compose/shot".into(),
            source_digest: "src".into(),
            props_digest: "prp".into(),
            manifest_digest: manifest_digest.into(),
            text_manifest_digest: String::new(),
        }),
        media: None,
    }
}

fn image_asset() -> Asset {
    Asset {
        tier: None,
        id: "pic".into(),
        kind: "image".into(),
        path: "assets/pic.png".into(),
        digest: "ab".into(),
        licence: None,
        compose: None,
        media: None,
    }
}

#[test]
fn a_compose_asset_round_trips_through_json() {
    let asset = compose_asset("m1");
    let json = serde_json::to_value(&asset).unwrap();
    assert_eq!(json["compose"]["bake_dir"], ".kinema/compose/shot");
    assert_eq!(json["compose"]["frames"], 6);
    let back: Asset = serde_json::from_value(json).unwrap();
    assert_eq!(back, asset);
}

#[test]
fn other_assets_serialise_without_any_compose_key() {
    let json = serde_json::to_string(&image_asset()).unwrap();
    assert!(!json.contains("compose"), "{json}");
    assert_eq!(
        json,
        r#"{"id":"pic","kind":"image","path":"assets/pic.png","digest":"ab"}"#
    );
}

#[test]
fn a_compose_asset_without_its_block_is_reported() {
    let mut doc = Doc::starter();
    let mut asset = compose_asset("m1");
    asset.compose = None;
    doc.assets.insert("shot".into(), asset);
    let problems = doc.validate();
    assert!(
        problems.iter().any(|p| p.contains("has no compose block")),
        "{problems:?}"
    );
}

#[test]
fn a_video_layer_may_sample_a_compose_asset_but_an_image_layer_may_not() {
    let mut doc = Doc::starter();
    doc.assets.insert("shot".into(), compose_asset("m1"));
    let mut layer: Layer = doc.comps["main"].layers[0].clone();
    layer.id = "shot".into();
    layer.kind = LayerKind::Video;
    layer.solid = None;
    layer.source = Some("shot".into());
    doc.apply(&Op::InsertLayer {
        comp: "main".into(),
        index: None,
        layer: Box::new(layer.clone()),
        reason: "t".into(),
    })
    .unwrap();
    assert!(
        !doc.validate().iter().any(|p| p.contains("points at")),
        "{:?}",
        doc.validate()
    );

    layer.kind = LayerKind::Image;
    layer.id = "still".into();
    doc.comps.get_mut("main").unwrap().layers.push(layer);
    assert!(
        doc.validate()
            .iter()
            .any(|p| p.contains("which is a compose asset")),
        "{:?}",
        doc.validate()
    );
}
