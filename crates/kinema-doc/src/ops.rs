//! Typed ops, their inverses, and path addressing.
//!
//! Every mutation is an `Op` that can be inverted, so the journal gives undo, diff and
//! provenance for free. A path looks like `comp:main/layer:title/transform.position`.

use crate::model::{Asset, Gradient, Layer, Look, Matte, Modifier};
use crate::story::{Beat, Story};
use crate::{Doc, DocError, Prop};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Op {
    SetProp {
        path: String,
        value: Prop,
        #[serde(default)]
        reason: String,
    },
    /// Remove a leaf from the document, so an optional property goes back to being omitted.
    ///
    /// This is what makes `set-prop` invertible on a leaf that was not there: writing
    /// `transform.scale` onto a layer that had none is undone by taking it away again. Removing a
    /// leaf that is already absent asks for the state the document is already in, so it is a
    /// no-op rather than an error.
    UnsetProp {
        path: String,
        #[serde(default)]
        reason: String,
    },
    InsertLayer {
        comp: String,
        #[serde(default)]
        index: Option<usize>,
        /// Boxed: a layer is much larger than any other operand, and ops travel in batches.
        layer: Box<Layer>,
        #[serde(default)]
        reason: String,
    },
    DeleteLayer {
        comp: String,
        layer: String,
        #[serde(default)]
        reason: String,
    },
    /// Create a comp, with no layers unless `layers` says otherwise. Its inverse deletes it.
    CreateComp {
        comp: String,
        #[serde(default)]
        size: Option<[u32; 2]>,
        #[serde(default)]
        duration: Option<f64>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        layers: Vec<Layer>,
        #[serde(default)]
        reason: String,
    },
    /// Delete a comp. Its inverse puts it back, layers and all.
    DeleteComp {
        comp: String,
        #[serde(default)]
        reason: String,
    },
    SetComp {
        comp: String,
        #[serde(default)]
        size: Option<[u32; 2]>,
        #[serde(default)]
        duration: Option<f64>,
        #[serde(default)]
        reason: String,
    },
    SetAsset {
        asset: Asset,
        #[serde(default)]
        reason: String,
    },
    RemoveAsset {
        asset: String,
        #[serde(default)]
        reason: String,
    },
    /// Give a layer's solid or shape a ramp, replacing any it had.
    SetGradient {
        comp: String,
        layer: String,
        /// `solid` or `shape`.
        on: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gradient: Option<Gradient>,
        #[serde(default)]
        reason: String,
    },
    /// Replace a layer's modifiers, or clear them with `"modifiers": []`.
    SetModifier {
        comp: String,
        layer: String,
        #[serde(default)]
        modifiers: Vec<Modifier>,
        #[serde(default)]
        reason: String,
    },
    /// Point a layer at another as its alpha or luma matte, or clear it with `"mattes": null`.
    /// Replace a layer's masks. Its inverse restores the old ones.
    SetMasks {
        comp: String,
        layer: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        masks: Vec<crate::media::Mask>,
        #[serde(default)]
        reason: String,
    },
    /// Change how an image, video or audio layer plays: its options, its audio clip, or its
    /// asset. A field left out is cleared, so the op states the whole media setup.
    SetMedia {
        comp: String,
        layer: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        media: Option<crate::media::MediaOpts>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        audio: Option<crate::media::AudioClip>,
        #[serde(default)]
        reason: String,
    },
    /// Record that a group of layers came from a template. Its inverse restores or removes it.
    SetInstance {
        id: String,
        instance: crate::media::Instance,
        #[serde(default)]
        reason: String,
    },
    RemoveInstance {
        id: String,
        #[serde(default)]
        reason: String,
    },
    SetMattes {
        comp: String,
        layer: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mattes: Option<Matte>,
        #[serde(default)]
        reason: String,
    },
    /// Replace the document's look, or clear it with `"look": null`.
    SetLook {
        #[serde(default)]
        look: Option<Look>,
        #[serde(default)]
        reason: String,
    },
    /// Create, replace or remove a comp's 2.5D camera. `"camera": null` removes it, so the comp
    /// renders as it did before. Its inverse restores the camera it replaced.
    SetCamera {
        comp: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        camera: Option<Box<crate::model::Camera>>,
        #[serde(default)]
        reason: String,
    },
    /// Insert a beat, or replace the beat with the same id. A new beat goes at `index`, or at
    /// the end when `index` is absent. Its inverse restores the old beat, or removes the new one.
    SetBeat {
        beat: Beat,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        index: Option<usize>,
        #[serde(default)]
        reason: String,
    },
    /// Remove a beat by id. Its inverse puts it back at the same index.
    RemoveBeat {
        id: String,
        #[serde(default)]
        reason: String,
    },
    /// Move a beat to position `to` in the order. Its inverse moves it back.
    MoveBeat {
        id: String,
        to: usize,
        #[serde(default)]
        reason: String,
    },
}

impl Op {
    pub fn reason(&self) -> &str {
        match self {
            Op::SetProp { reason, .. }
            | Op::UnsetProp { reason, .. }
            | Op::InsertLayer { reason, .. }
            | Op::DeleteLayer { reason, .. }
            | Op::SetComp { reason, .. }
            | Op::CreateComp { reason, .. }
            | Op::DeleteComp { reason, .. }
            | Op::SetAsset { reason, .. }
            | Op::RemoveAsset { reason, .. }
            | Op::SetLook { reason, .. }
            | Op::SetMattes { reason, .. }
            | Op::SetMasks { reason, .. }
            | Op::SetMedia { reason, .. }
            | Op::SetInstance { reason, .. }
            | Op::RemoveInstance { reason, .. }
            | Op::SetModifier { reason, .. }
            | Op::SetCamera { reason, .. }
            | Op::SetGradient { reason, .. }
            | Op::SetBeat { reason, .. }
            | Op::RemoveBeat { reason, .. }
            | Op::MoveBeat { reason, .. } => reason,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Op::SetProp { .. } => "set-prop",
            Op::UnsetProp { .. } => "unset-prop",
            Op::InsertLayer { .. } => "insert-layer",
            Op::DeleteLayer { .. } => "delete-layer",
            Op::SetComp { .. } => "set-comp",
            Op::CreateComp { .. } => "create-comp",
            Op::DeleteComp { .. } => "delete-comp",
            Op::SetAsset { .. } => "set-asset",
            Op::RemoveAsset { .. } => "remove-asset",
            Op::SetLook { .. } => "set-look",
            Op::SetGradient { .. } => "set-gradient",
            Op::SetMattes { .. } => "set-mattes",
            Op::SetMasks { .. } => "set-masks",
            Op::SetMedia { .. } => "set-media",
            Op::SetInstance { .. } => "set-instance",
            Op::RemoveInstance { .. } => "remove-instance",
            Op::SetModifier { .. } => "set-modifier",
            Op::SetCamera { .. } => "set-camera",
            Op::SetBeat { .. } => "set-beat",
            Op::RemoveBeat { .. } => "remove-beat",
            Op::MoveBeat { .. } => "move-beat",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AppliedResult {
    pub op: String,
    pub version: u64,
    pub inverse: Option<Op>,
}

/// Translate a kinema path into a JSON pointer against the serialised document.
/// Refuses a layer transform value of the wrong shape (a scalar `transform.scale`, say), naming
/// the comp, layer and property and the shape it needs. Other paths are checked by their parsers.
pub fn check_prop_shape(path: &str, value: &Prop) -> Result<(), DocError> {
    let leaf = path.rsplit('/').next().unwrap_or("");
    let Some(shape) = crate::prop::transform_shape(leaf) else {
        return Ok(());
    };
    let Some(bad) = value.shape_mismatch(shape) else {
        return Ok(());
    };
    let seg = |prefix: &str| {
        path.split('/')
            .find_map(|s| s.strip_prefix(prefix))
            .unwrap_or("?")
            .to_string()
    };
    Err(DocError::Invalid {
        code: "invalid-prop",
        message: format!(
            "comp `{}` layer `{}`: `{leaf}` must be {}, got {bad}",
            seg("comp:"),
            seg("layer:"),
            shape.describe()
        ),
        hint: format!(
            "write `{leaf}` as {}, or as a keyframed track of those",
            shape.describe()
        ),
    })
}

pub fn pointer_for(doc: &Doc, path: &str) -> Result<String, DocError> {
    let mut ptr = String::new();
    let mut comp: Option<String> = None;
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        if let Some(id) = seg.strip_prefix("comp:") {
            comp = Some(id.to_string());
            push(&mut ptr, "comps");
            push(&mut ptr, id);
        } else if let Some(id) = seg.strip_prefix("layer:") {
            let comp_id = comp.clone().ok_or_else(|| DocError::NotFound {
                path: path.to_string(),
                hint: "a `layer:` segment must follow `comp:<id>`".to_string(),
            })?;
            let c = doc.comp(&comp_id)?;
            let idx =
                c.layers
                    .iter()
                    .position(|l| l.id == id)
                    .ok_or_else(|| DocError::NotFound {
                        path: path.to_string(),
                        hint: format!(
                            "layers in `{comp_id}`: {}",
                            c.layers
                                .iter()
                                .map(|l| l.id.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                    })?;
            push(&mut ptr, "layers");
            push(&mut ptr, &idx.to_string());
        } else if let Some(id) = seg.strip_prefix("asset:") {
            push(&mut ptr, "assets");
            push(&mut ptr, id);
        } else {
            for part in seg.split('.') {
                if !part.is_empty() {
                    push(&mut ptr, part);
                }
            }
        }
    }
    if ptr.is_empty() {
        return Err(DocError::NotFound {
            path: path.to_string(),
            hint: "expected comp:main/layer:title/transform.position".to_string(),
        });
    }
    Ok(ptr)
}

fn push(ptr: &mut String, seg: &str) {
    ptr.push('/');
    for ch in seg.chars() {
        match ch {
            '~' => ptr.push_str("~0"),
            '/' => ptr.push_str("~1"),
            other => ptr.push(other),
        }
    }
}

/// `~1` is `/` and `~0` is `~`, in that order, because `~01` is a literal `~1`.
fn unescape(seg: &str) -> String {
    let mut out = String::with_capacity(seg.len());
    let mut chars = seg.chars();
    while let Some(ch) = chars.next() {
        if ch != '~' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('0') => out.push('~'),
            Some('1') => out.push('/'),
            // A `~` that escapes nothing is itself: JSON pointers are read as written.
            Some(other) => {
                out.push('~');
                out.push(other);
            }
            None => out.push('~'),
        }
    }
    out
}

/// Split a JSON pointer into the container and the last key. The parent has to be an object:
/// a leaf is only ever a key that serde omitted, never a slot in an array.
fn split_parent<'a>(
    v: &'a mut Value,
    ptr: &str,
) -> Option<(&'a mut serde_json::Map<String, Value>, String)> {
    let (parent, last) = ptr.rsplit_once('/')?;
    match v.pointer_mut(parent)? {
        Value::Object(map) => Some((map, unescape(last))),
        _ => None,
    }
}

/// Give the serialised document a leaf that its schema omits while the value is at its default,
/// so `set-prop` can write an optional property such as `transform.scale`. Returns whether the
/// leaf was created; a missing container leaves the document alone and the op reports NotFound.
fn create_leaf(v: &mut Value, ptr: &str) -> bool {
    match split_parent(v, ptr) {
        Some((map, key)) if !map.contains_key(&key) => {
            map.insert(key, Value::Null);
            true
        }
        _ => false,
    }
}

/// Take a leaf back out, so an optional property is omitted again. Returns whether it was there.
fn remove_leaf(v: &mut Value, ptr: &str) -> bool {
    match split_parent(v, ptr) {
        Some((map, key)) => map.remove(&key).is_some(),
        None => false,
    }
}

/// Inverse of an op, computed against the document as it was.
fn inverse_of(before: &Doc, op: &Op) -> Result<Option<Op>, DocError> {
    match op {
        Op::SetProp { path, reason, .. } => {
            let ptr = pointer_for(before, path)?;
            let mut value = serde_json::to_value(before)?;
            let old = value.pointer(&ptr).cloned();
            match old {
                Some(old) => {
                    let old_prop: Prop = serde_json::from_value(old)?;
                    Ok(Some(Op::SetProp {
                        path: path.clone(),
                        value: old_prop,
                        reason: format!("undo of: {reason}"),
                    }))
                }
                // The leaf is absent, so the op creates it: taking it away again is the inverse.
                // That is only true when the create would in fact work; when the container is
                // missing too the apply is going to fail anyway, so there is nothing to undo and
                // no inverse is reported.
                None if create_leaf(&mut value, &ptr) => Ok(Some(Op::UnsetProp {
                    path: path.clone(),
                    reason: format!("undo of: {reason}"),
                })),
                None => Ok(None),
            }
        }
        Op::UnsetProp { path, reason } => {
            let ptr = pointer_for(before, path)?;
            let value = serde_json::to_value(before)?;
            match value.pointer(&ptr) {
                // Nothing to put back: `unset-prop` is a no-op when the leaf is already gone,
                // and the same holds on the way out.
                Some(old) => {
                    let old_prop: Prop = serde_json::from_value(old.clone())?;
                    Ok(Some(Op::SetProp {
                        path: path.clone(),
                        value: old_prop,
                        reason: format!("undo of: {reason}"),
                    }))
                }
                None => Ok(None),
            }
        }
        Op::InsertLayer {
            comp,
            layer,
            reason,
            ..
        } => Ok(Some(Op::DeleteLayer {
            comp: comp.clone(),
            layer: layer.id.clone(),
            reason: format!("undo of: {reason}"),
        })),
        Op::DeleteLayer {
            comp,
            layer,
            reason,
        } => {
            let c = before.comp(comp)?;
            let index = c.layers.iter().position(|l| &l.id == layer);
            match index {
                Some(index) => {
                    let removed = c.layers[index].clone();
                    Ok(Some(Op::InsertLayer {
                        comp: comp.clone(),
                        index: Some(index),
                        layer: Box::new(removed),
                        reason: format!("undo of: {reason}"),
                    }))
                }
                None => Ok(None),
            }
        }
        Op::CreateComp { comp, reason, .. } => Ok(Some(Op::DeleteComp {
            comp: comp.clone(),
            reason: format!("undo of: {reason}"),
        })),
        Op::DeleteComp { comp, reason } => {
            let c = before.comp(comp)?;
            Ok(Some(Op::CreateComp {
                comp: comp.clone(),
                size: Some(c.size),
                duration: Some(c.duration),
                layers: c.layers.clone(),
                reason: format!("undo of: {reason}"),
            }))
        }
        Op::SetComp { comp, reason, .. } => {
            let c = before.comp(comp)?;
            Ok(Some(Op::SetComp {
                comp: comp.clone(),
                size: Some(c.size),
                duration: Some(c.duration),
                reason: format!("undo of: {reason}"),
            }))
        }
        Op::SetAsset { asset, reason } => match before.assets.get(&asset.id) {
            Some(old) => Ok(Some(Op::SetAsset {
                asset: old.clone(),
                reason: format!("undo of: {reason}"),
            })),
            // A brand new asset is undone by removing it, not by restoring nothing.
            None => Ok(Some(Op::RemoveAsset {
                asset: asset.id.clone(),
                reason: format!("undo of: {reason}"),
            })),
        },
        Op::RemoveAsset { asset, reason } => match before.assets.get(asset) {
            Some(old) => Ok(Some(Op::SetAsset {
                asset: old.clone(),
                reason: format!("undo of: {reason}"),
            })),
            None => Ok(None),
        },
        Op::SetBeat { beat, reason, .. } => match before
            .story
            .as_ref()
            .and_then(|s| s.index_of(&beat.id).map(|i| (i, s.beats[i].clone())))
        {
            Some((index, old)) => Ok(Some(Op::SetBeat {
                beat: old,
                index: Some(index),
                reason: format!("undo of: {reason}"),
            })),
            None => Ok(Some(Op::RemoveBeat {
                id: beat.id.clone(),
                reason: format!("undo of: {reason}"),
            })),
        },
        Op::RemoveBeat { id, reason } => match before
            .story
            .as_ref()
            .and_then(|s| s.index_of(id).map(|i| (i, s.beats[i].clone())))
        {
            Some((index, old)) => Ok(Some(Op::SetBeat {
                beat: old,
                index: Some(index),
                reason: format!("undo of: {reason}"),
            })),
            None => Ok(None),
        },
        Op::MoveBeat { id, reason, .. } => match before.story.as_ref().and_then(|s| s.index_of(id))
        {
            Some(from) => Ok(Some(Op::MoveBeat {
                id: id.clone(),
                to: from,
                reason: format!("undo of: {reason}"),
            })),
            None => Ok(None),
        },
        Op::SetModifier {
            comp,
            layer,
            reason,
            ..
        } => {
            let c = before.comp(comp)?;
            let l = c
                .layers
                .iter()
                .find(|l| &l.id == layer)
                .ok_or_else(|| DocError::NotFound {
                    path: format!("comp:{comp}/layer:{layer}"),
                    hint: "check the layer id".to_string(),
                })?;
            Ok(Some(Op::SetModifier {
                comp: comp.clone(),
                layer: layer.clone(),
                modifiers: l.modifiers.clone(),
                reason: format!("undo of: {reason}"),
            }))
        }
        Op::SetMattes {
            comp,
            layer,
            reason,
            ..
        } => {
            let c = before.comp(comp)?;
            let l = c
                .layers
                .iter()
                .find(|l| &l.id == layer)
                .ok_or_else(|| DocError::NotFound {
                    path: format!("comp:{comp}/layer:{layer}"),
                    hint: "check the layer id".to_string(),
                })?;
            Ok(Some(Op::SetMattes {
                comp: comp.clone(),
                layer: layer.clone(),
                mattes: l.mattes.clone(),
                reason: format!("undo of: {reason}"),
            }))
        }
        Op::SetMasks {
            comp,
            layer,
            reason,
            ..
        } => {
            let l = layer_of(before, comp, layer)?;
            Ok(Some(Op::SetMasks {
                comp: comp.clone(),
                layer: layer.clone(),
                masks: l.masks.clone(),
                reason: format!("undo of: {reason}"),
            }))
        }
        Op::SetMedia {
            comp,
            layer,
            reason,
            ..
        } => {
            let l = layer_of(before, comp, layer)?;
            Ok(Some(Op::SetMedia {
                comp: comp.clone(),
                layer: layer.clone(),
                source: l.source.clone(),
                media: l.media.clone(),
                audio: l.audio.clone(),
                reason: format!("undo of: {reason}"),
            }))
        }
        Op::SetInstance { id, reason, .. } => match before.instances.get(id) {
            Some(old) => Ok(Some(Op::SetInstance {
                id: id.clone(),
                instance: old.clone(),
                reason: format!("undo of: {reason}"),
            })),
            None => Ok(Some(Op::RemoveInstance {
                id: id.clone(),
                reason: format!("undo of: {reason}"),
            })),
        },
        Op::RemoveInstance { id, reason } => match before.instances.get(id) {
            Some(old) => Ok(Some(Op::SetInstance {
                id: id.clone(),
                instance: old.clone(),
                reason: format!("undo of: {reason}"),
            })),
            None => Ok(None),
        },
        Op::SetLook { reason, .. } => Ok(Some(Op::SetLook {
            look: before.look.clone(),
            reason: format!("undo of: {reason}"),
        })),
        Op::SetCamera { comp, reason, .. } => {
            let c = before.comp(comp)?;
            Ok(Some(Op::SetCamera {
                comp: comp.clone(),
                camera: c.camera.clone().map(Box::new),
                reason: format!("undo of: {reason}"),
            }))
        }
        Op::SetGradient {
            comp,
            layer,
            on,
            reason,
            ..
        } => {
            let c = before.comp(comp)?;
            let l = c
                .layers
                .iter()
                .find(|l| &l.id == layer)
                .ok_or_else(|| DocError::NotFound {
                    path: format!("comp:{comp}/layer:{layer}"),
                    hint: "check the layer id".to_string(),
                })?;
            let previous = match on.as_str() {
                "solid" => l.solid.as_ref().and_then(|s| s.gradient.clone()),
                "shape" => l.shape.as_ref().and_then(|s| s.gradient.clone()),
                _ => None,
            };
            Ok(Some(Op::SetGradient {
                comp: comp.clone(),
                layer: layer.clone(),
                on: on.clone(),
                gradient: previous,
                reason: format!("undo of: {reason}"),
            }))
        }
    }
}

impl Doc {
    /// Apply one op, returning its inverse. The version is bumped exactly once.
    pub fn apply(&mut self, op: &Op) -> Result<AppliedResult, DocError> {
        let inverse = inverse_of(self, op)?;
        if let Op::InsertLayer { layer, .. } = op {
            if let Some(shape) = &layer.shape {
                shape.check_path()?;
            }
        }
        match op {
            Op::SetProp { path, value, .. } => {
                let ptr = pointer_for(self, path)?;
                check_prop_shape(path, value)?;
                let mut v = serde_json::to_value(&*self)?;
                // Most properties are optional and omitted when they are at their default:
                // a layer with no scale track is `"transform": {}`. A recipe that animates one
                // has to be able to write it, so a leaf whose *container* exists is created
                // rather than refused. The document is re-read afterwards, so a path that is
                // not part of the schema still fails instead of silently vanishing.
                let created = if v.pointer(&ptr).is_none() {
                    if !create_leaf(&mut v, &ptr) {
                        return Err(DocError::NotFound {
                            path: path.to_string(),
                            hint: "the leaf exists but the container may not; set the parent first"
                                .to_string(),
                        });
                    }
                    true
                } else {
                    false
                };
                let slot = v.pointer_mut(&ptr).ok_or_else(|| DocError::NotFound {
                    path: path.to_string(),
                    hint: "the leaf exists but the container may not; set the parent first"
                        .to_string(),
                })?;
                *slot = serde_json::to_value(value)?;
                let next: Doc = serde_json::from_value(v)?;
                for c in next.comps.values() {
                    for l in &c.layers {
                        if let Some(shape) = &l.shape {
                            shape.check_path()?;
                        }
                    }
                }
                if created && serde_json::to_value(&next)?.pointer(&ptr).is_none() {
                    return Err(DocError::NotFound {
                        path: path.to_string(),
                        hint: "that path is not a property of this document".to_string(),
                    });
                }
                *self = next;
            }
            Op::UnsetProp { path, .. } => {
                let ptr = pointer_for(self, path)?;
                let mut v = serde_json::to_value(&*self)?;
                // A leaf that is not there is already the state the op asks for, so this is a
                // harmless no-op: a recipe that clears an optional property twice still replays.
                // The pointer still has to address a real layer, which `pointer_for` checked.
                if v.pointer(&ptr).is_some() {
                    remove_leaf(&mut v, &ptr);
                    let next: Doc = serde_json::from_value(v)?;
                    *self = next;
                }
            }
            Op::InsertLayer {
                comp, index, layer, ..
            } => {
                let c = self.comps.get_mut(comp).ok_or_else(|| DocError::NotFound {
                    path: format!("comp:{comp}"),
                    hint: "create the comp first".to_string(),
                })?;
                if c.layers.iter().any(|l| l.id == layer.id) {
                    return Err(DocError::Invalid {
                        code: "duplicate-layer",
                        message: format!("comp `{comp}` already has a layer `{}`", layer.id),
                        hint: "pick another id, or use set-prop to edit the existing layer"
                            .to_string(),
                    });
                }
                let layer = (**layer).clone();
                match index {
                    Some(i) if *i < c.layers.len() => c.layers.insert(*i, layer),
                    _ => c.layers.push(layer),
                }
            }
            Op::DeleteLayer { comp, layer, .. } => {
                let c = self.comps.get_mut(comp).ok_or_else(|| DocError::NotFound {
                    path: format!("comp:{comp}"),
                    hint: "check the comp id".to_string(),
                })?;
                let before_len = c.layers.len();
                c.layers.retain(|l| &l.id != layer);
                if c.layers.len() == before_len {
                    return Err(DocError::NotFound {
                        path: format!("comp:{comp}/layer:{layer}"),
                        hint: "run `kin probe` to list layer ids".to_string(),
                    });
                }
            }
            Op::SetComp {
                comp,
                size,
                duration,
                ..
            } => {
                let c = self.comps.get_mut(comp).ok_or_else(|| DocError::NotFound {
                    path: format!("comp:{comp}"),
                    hint: "check the comp id".to_string(),
                })?;
                if let Some(s) = size {
                    c.size = *s;
                }
                if let Some(d) = duration {
                    c.duration = *d;
                }
            }
            Op::SetAsset { asset, .. } => {
                self.assets.insert(asset.id.clone(), asset.clone());
            }
            Op::RemoveAsset { asset, .. } => {
                if self.assets.remove(asset).is_none() {
                    return Err(DocError::NotFound {
                        path: format!("asset:{asset}"),
                        hint: "run `kin credits` to list asset ids".to_string(),
                    });
                }
            }
            Op::SetLook { look, .. } => {
                self.look = look.clone();
            }
            Op::SetBeat { beat, index, .. } => {
                if beat.id.is_empty() {
                    return Err(DocError::Invalid {
                        code: "invalid-beat",
                        message: "a beat needs an id".to_string(),
                        hint: "give the beat a short id such as hook-1".to_string(),
                    });
                }
                let len = self.story.as_ref().map_or(0, |s| s.beats.len());
                let existing = self.story.as_ref().and_then(|s| s.index_of(&beat.id));
                if existing.is_none() && index.is_some_and(|i| i > len) {
                    return Err(DocError::Invalid {
                        code: "out-of-range",
                        message: format!(
                            "index {} is past the end of {len} beats",
                            index.unwrap_or(0)
                        ),
                        hint: "use an index from 0 to the number of beats".to_string(),
                    });
                }
                let story = self.story.get_or_insert_with(Story::default);
                match existing {
                    Some(i) => story.beats[i] = beat.clone(),
                    None => story.beats.insert(index.unwrap_or(len), beat.clone()),
                }
            }
            Op::RemoveBeat { id, .. } => {
                let story = self.story.as_mut().ok_or_else(|| DocError::NotFound {
                    path: format!("beat:{id}"),
                    hint: "the document has no story yet; add beats with `kin story set`"
                        .to_string(),
                })?;
                let i = story.index_of(id).ok_or_else(|| DocError::NotFound {
                    path: format!("beat:{id}"),
                    hint: "list beats with `kin story show`".to_string(),
                })?;
                story.beats.remove(i);
                // An empty story is no story, so undoing the first beat restores the old document.
                if story.beats.is_empty() {
                    self.story = None;
                }
            }
            Op::MoveBeat { id, to, .. } => {
                let story = self.story.as_mut().ok_or_else(|| DocError::NotFound {
                    path: format!("beat:{id}"),
                    hint: "the document has no story yet".to_string(),
                })?;
                let from = story.index_of(id).ok_or_else(|| DocError::NotFound {
                    path: format!("beat:{id}"),
                    hint: "list beats with `kin story show`".to_string(),
                })?;
                if *to >= story.beats.len() {
                    return Err(DocError::Invalid {
                        code: "out-of-range",
                        message: format!(
                            "cannot move to {to}: the story has {} beats",
                            story.beats.len()
                        ),
                        hint: "the target is a position from 0 to beats minus one".to_string(),
                    });
                }
                let beat = story.beats.remove(from);
                story.beats.insert(*to, beat);
            }
            Op::SetCamera { comp, camera, .. } => {
                let c = self.comps.get_mut(comp).ok_or_else(|| DocError::NotFound {
                    path: format!("comp:{comp}"),
                    hint: "create the comp first".to_string(),
                })?;
                c.camera = camera.as_deref().cloned();
            }
            Op::CreateComp {
                comp,
                size,
                duration,
                layers,
                ..
            } => {
                if self.comps.contains_key(comp) {
                    return Err(DocError::Invalid {
                        code: "exists",
                        message: format!("comp `{comp}` is already there"),
                        hint: "use set-comp to change a comp that exists".to_string(),
                    });
                }
                if comp.trim().is_empty() {
                    return Err(DocError::Invalid {
                        code: "bad-id",
                        message: "a comp needs an id".to_string(),
                        hint: "a comp layer finds its source by this id".to_string(),
                    });
                }
                self.comps.insert(
                    comp.clone(),
                    crate::model::Comp {
                        size: size.unwrap_or([1920, 1080]),
                        duration: duration.unwrap_or(5.0),
                        shutter: 0.0,
                        samples: 8,
                        layers: layers.clone(),
                        camera: None,
                        look: None,
                    },
                );
            }
            Op::DeleteComp { comp, .. } => {
                if self.comps.remove(comp).is_none() {
                    return Err(DocError::NotFound {
                        path: format!("comp:{comp}"),
                        hint: "check the comp id".to_string(),
                    });
                }
            }
            Op::SetModifier {
                comp,
                layer,
                modifiers,
                ..
            } => {
                let c = self.comps.get_mut(comp).ok_or_else(|| DocError::NotFound {
                    path: format!("comp:{comp}"),
                    hint: "check the comp id".to_string(),
                })?;
                let l = c
                    .layers
                    .iter_mut()
                    .find(|l| &l.id == layer)
                    .ok_or_else(|| DocError::NotFound {
                        path: format!("comp:{comp}/layer:{layer}"),
                        hint: "check the layer id".to_string(),
                    })?;
                l.modifiers = modifiers.clone();
            }
            Op::SetMattes {
                comp,
                layer,
                mattes,
                ..
            } => {
                let c = self.comps.get_mut(comp).ok_or_else(|| DocError::NotFound {
                    path: format!("comp:{comp}"),
                    hint: "check the comp id".to_string(),
                })?;
                let l = c
                    .layers
                    .iter_mut()
                    .find(|l| &l.id == layer)
                    .ok_or_else(|| DocError::NotFound {
                        path: format!("comp:{comp}/layer:{layer}"),
                        hint: "check the layer id".to_string(),
                    })?;
                l.mattes = mattes.clone();
            }
            Op::SetMasks {
                comp, layer, masks, ..
            } => {
                for m in masks {
                    if let Some(why) = m.validate() {
                        return Err(DocError::Invalid {
                            code: "bad-mask",
                            message: format!("mask `{}`: {why}", m.id),
                            hint: "fix the mask and send the op again".to_string(),
                        });
                    }
                }
                let ids: std::collections::BTreeSet<_> = masks.iter().map(|m| &m.id).collect();
                if ids.len() != masks.len() {
                    return Err(DocError::Invalid {
                        code: "bad-mask",
                        message: "two masks share an id".to_string(),
                        hint: "give each mask its own id".to_string(),
                    });
                }
                layer_mut(self, comp, layer)?.masks = masks.clone();
            }
            Op::SetMedia {
                comp,
                layer,
                source,
                media,
                audio,
                ..
            } => {
                if let Some(src) = source {
                    if !self.assets.contains_key(src) {
                        return Err(DocError::NotFound {
                            path: format!("asset:{src}"),
                            hint: "record it first with `kin asset add`".to_string(),
                        });
                    }
                }
                if let Some(m) = media {
                    if !m.speed.is_finite() || m.speed <= 0.0 || !m.offset.is_finite() {
                        return Err(DocError::Invalid {
                            code: "bad-media",
                            message: "speed must be positive and offset finite".to_string(),
                            hint: "use speed 1 for real time".to_string(),
                        });
                    }
                }
                if let Some(a) = audio {
                    if a.fade_in < 0.0 || a.fade_out < 0.0 || !a.gain_db.is_finite() {
                        return Err(DocError::Invalid {
                            code: "bad-media",
                            message: "fades cannot be negative and gain must be finite".to_string(),
                            hint: "fades are seconds, gain is dB".to_string(),
                        });
                    }
                }
                let l = layer_mut(self, comp, layer)?;
                l.source = source.clone();
                l.media = media.clone();
                l.audio = audio.clone();
            }
            Op::SetInstance { id, instance, .. } => {
                if id.trim().is_empty() {
                    return Err(DocError::Invalid {
                        code: "bad-instance",
                        message: "an instance needs an id".to_string(),
                        hint: "name this use of the template".to_string(),
                    });
                }
                self.instances.insert(id.clone(), instance.clone());
            }
            Op::RemoveInstance { id, .. } => {
                if self.instances.remove(id).is_none() {
                    return Err(DocError::NotFound {
                        path: format!("instance:{id}"),
                        hint: "instance ids are the keys of `instances` in doc.json".to_string(),
                    });
                }
            }
            Op::SetGradient {
                comp,
                layer,
                on,
                gradient,
                ..
            } => {
                let c = self.comps.get_mut(comp).ok_or_else(|| DocError::NotFound {
                    path: format!("comp:{comp}"),
                    hint: "check the comp id".to_string(),
                })?;
                let l = c
                    .layers
                    .iter_mut()
                    .find(|l| &l.id == layer)
                    .ok_or_else(|| DocError::NotFound {
                        path: format!("comp:{comp}/layer:{layer}"),
                        hint: "check the layer id".to_string(),
                    })?;
                let slot = match on.as_str() {
                    "solid" => l.solid.as_mut().map(|s| &mut s.gradient),
                    "shape" => l.shape.as_mut().map(|s| &mut s.gradient),
                    other => {
                        return Err(DocError::Invalid {
                            code: "bad-target",
                            message: format!("`{other}` is not `solid` or `shape`"),
                            hint: "target `solid` or `shape`".to_string(),
                        })
                    }
                };
                let slot = slot.ok_or_else(|| DocError::Invalid {
                    code: "no-block",
                    message: format!("layer `{layer}` has no {on} block"),
                    hint: format!("give the layer a {on} block first"),
                })?;
                *slot = gradient.clone();
            }
        }
        self.version += 1;
        Ok(AppliedResult {
            op: op.name().to_string(),
            version: self.version,
            inverse,
        })
    }

    /// Apply a batch, stopping at the first failure.
    pub fn apply_all(&mut self, ops: &[Op]) -> Result<Vec<AppliedResult>, DocError> {
        let mut out = Vec::with_capacity(ops.len());
        for op in ops {
            out.push(self.apply(op)?);
        }
        Ok(out)
    }
}

fn layer_of<'a>(
    doc: &'a Doc,
    comp: &str,
    layer: &str,
) -> Result<&'a crate::model::Layer, DocError> {
    doc.comp(comp)?
        .layers
        .iter()
        .find(|l| l.id == layer)
        .ok_or_else(|| DocError::NotFound {
            path: format!("comp:{comp}/layer:{layer}"),
            hint: "check the layer id".to_string(),
        })
}

fn layer_mut<'a>(
    doc: &'a mut Doc,
    comp: &str,
    layer: &str,
) -> Result<&'a mut crate::model::Layer, DocError> {
    let c = doc.comps.get_mut(comp).ok_or_else(|| DocError::NotFound {
        path: format!("comp:{comp}"),
        hint: "check the comp id".to_string(),
    })?;
    c.layers
        .iter_mut()
        .find(|l| l.id == layer)
        .ok_or_else(|| DocError::NotFound {
            path: format!("comp:{comp}/layer:{layer}"),
            hint: "check the layer id".to_string(),
        })
}

/// The ops that `kin apply` accepts, for `capabilities`.
pub fn op_schema() -> Value {
    serde_json::json!({
        "oneOf": [
            {"type": "object", "required": ["op", "path", "value"],
             "properties": {"op": {"const": "set-prop"}, "path": {"type": "string"}, "value": {}, "reason": {"type": "string"}},
             "examples": [{"op": "set-prop", "path": "comp:main/layer:title/text.color", "value": "#ffffff", "reason": "raise contrast on the ground"}]},
            {"type": "object", "required": ["op", "path"],
             "properties": {"op": {"const": "unset-prop"}, "path": {"type": "string"}, "reason": {"type": "string"}},
             "examples": [{"op": "unset-prop", "path": "comp:main/layer:title/transform.scale", "reason": "the title never scaled after all"}]},
            {"type": "object", "required": ["op", "comp", "layer"],
             "properties": {"op": {"const": "insert-layer"}, "comp": {"type": "string"}, "index": {"type": "integer"}, "layer": {"type": "object"}, "reason": {"type": "string"}}},
            {"type": "object", "required": ["op", "comp", "layer"],
             "properties": {"op": {"const": "delete-layer"}, "comp": {"type": "string"}, "layer": {"type": "string"}, "reason": {"type": "string"}}},
            {"type": "object", "required": ["op", "comp"],
             "properties": {"op": {"const": "set-comp"}, "comp": {"type": "string"}, "size": {"type": "array", "items": {"type": "integer"}}, "duration": {"type": "number"}, "reason": {"type": "string"}}},
            {"type": "object", "required": ["op", "asset"],
             "properties": {"op": {"const": "set-asset"}, "asset": {"type": "object"}, "reason": {"type": "string"}}},
            {"type": "object", "required": ["op", "asset"],
             "properties": {"op": {"const": "remove-asset"}, "asset": {"type": "string"}, "reason": {"type": "string"}}},
            {"type": "object", "required": ["op", "comp"],
             "properties": {"op": {"const": "set-camera"}, "comp": {"type": "string"}, "camera": {"type": ["object", "null"]}, "reason": {"type": "string"}},
             "examples": [{"op": "set-camera", "comp": "main", "camera": {"position": [960, 540, -2304], "focal": 2304}, "reason": "a lens for the flat planes"}]},
            {"type": "object", "required": ["op"],
             "properties": {"op": {"const": "set-look"}, "look": {"type": ["object", "null"]}, "reason": {"type": "string"}},
             "examples": [{"op": "set-look", "look": {"accent": "#4c8fff", "scheme": "dark", "scale": {"base": 16, "ratio": 1.25}}, "reason": "one accent for the whole project"}]},
            {"type": "object", "required": ["op", "comp", "layer", "on"],
             "properties": {"op": {"const": "set-gradient"}, "comp": {"type": "string"}, "layer": {"type": "string"}, "on": {"enum": ["solid", "shape"]}, "gradient": {"type": ["object", "null"]}, "reason": {"type": "string"}},
             "examples": [{"op": "set-gradient", "comp": "main", "layer": "bg", "on": "solid", "gradient": {"kind": "linear", "angle": 90, "dither": true, "stops": [{"at": 0, "color": "#0a0e18"}, {"at": 1, "color": "#1b2a4a"}]}, "reason": "a ground with depth"}]},
            {"type": "object", "required": ["op", "comp", "layer"],
             "properties": {"op": {"const": "set-mattes"}, "comp": {"type": "string"}, "layer": {"type": "string"}, "mattes": {"type": ["object", "null"]}, "reason": {"type": "string"}},
             "examples": [{"op": "set-mattes", "comp": "main", "layer": "title", "mattes": {"alpha": "accent"}, "reason": "cut the title to the rule"}]},
            {"type": "object", "required": ["op", "comp", "layer"],
             "properties": {"op": {"const": "set-modifier"}, "comp": {"type": "string"}, "layer": {"type": "string"}, "modifiers": {"type": "array"}, "reason": {"type": "string"}},
             "examples": [{"op": "set-modifier", "comp": "main", "layer": "accent", "modifiers": [{"type": "glow", "radius": 40, "strength": 0.9, "color": "#4c8fff"}], "reason": "let the rule cast light"}]},
            {"type": "object", "required": ["op", "comp"],
             "properties": {"op": {"const": "create-comp"}, "comp": {"type": "string"}, "size": {"type": "array"}, "duration": {"type": "number"}, "layers": {"type": "array"}, "reason": {"type": "string"}},
             "examples": [{"op": "create-comp", "comp": "lower-third", "size": [1920, 400], "duration": 4, "reason": "a reusable strap"}]},
            {"type": "object", "required": ["op", "comp"],
             "properties": {"op": {"const": "delete-comp"}, "comp": {"type": "string"}, "reason": {"type": "string"}},
             "examples": [{"op": "delete-comp", "comp": "lower-third", "reason": "the strap is gone from the cut"}]}
            ,{"type": "object", "required": ["op", "comp", "layer"],
             "properties": {"op": {"const": "set-masks"}, "comp": {"type": "string"}, "layer": {"type": "string"}, "masks": {"type": "array"}, "reason": {"type": "string"}},
             "examples": [{"op": "set-masks", "comp": "main", "layer": "photo", "masks": [{"id": "round", "shape": {"type": "ellipse", "size": [600, 600]}, "feather": 4}], "reason": "crop the portrait to a circle"}]},
            {"type": "object", "required": ["op", "comp", "layer"],
             "properties": {"op": {"const": "set-media"}, "comp": {"type": "string"}, "layer": {"type": "string"}, "source": {"type": "string"}, "media": {"type": ["object", "null"]}, "audio": {"type": ["object", "null"]}, "reason": {"type": "string"}},
             "examples": [{"op": "set-media", "comp": "main", "layer": "vo", "source": "voiceover", "audio": {"role": "dialogue", "gain_db": -2, "fade_out": 0.3}, "reason": "trim the narration and let it tail off"}]},
            {"type": "object", "required": ["op", "id", "instance"],
             "properties": {"op": {"const": "set-instance"}, "id": {"type": "string"}, "instance": {"type": "object"}, "reason": {"type": "string"}}},
            {"type": "object", "required": ["op", "id"],
             "properties": {"op": {"const": "remove-instance"}, "id": {"type": "string"}, "reason": {"type": "string"}}},
            {"type": "object", "required": ["op", "beat"],
             "properties": {"op": {"const": "set-beat"}, "beat": {"type": "object"}, "index": {"type": "integer"}, "reason": {"type": "string"}},
             "examples": [{"op": "set-beat", "beat": {"id": "hook-1", "role": "hook", "claim": "Code commits; the objects appear.", "proof": {"kind": "cause-effect", "what": "the committed line makes the object appear"}, "start": 0, "duration": 4}, "reason": "open on the real cause"}]},
            {"type": "object", "required": ["op", "id"],
             "properties": {"op": {"const": "remove-beat"}, "id": {"type": "string"}, "reason": {"type": "string"}}},
            {"type": "object", "required": ["op", "id", "to"],
             "properties": {"op": {"const": "move-beat"}, "id": {"type": "string"}, "to": {"type": "integer"}, "reason": {"type": "string"}}}
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn set(key: &str, value: serde_json::Value) -> Op {
        serde_json::from_value(json!({
            "op": "set-prop",
            "path": format!("comp:main/layer:title/{key}"),
            "value": value,
            "reason": "test"
        }))
        .unwrap()
    }

    #[test]
    fn paths_translate_to_pointers() {
        let doc = Doc::starter();
        assert_eq!(
            pointer_for(&doc, "comp:main/layer:title/transform.position").unwrap(),
            "/comps/main/layers/2/transform/position"
        );
        assert!(pointer_for(&doc, "comp:main/layer:nope/opacity").is_err());
        assert!(pointer_for(&doc, "layer:title/opacity").is_err());
    }

    #[test]
    fn set_prop_round_trips_and_inverts() {
        let mut doc = Doc::starter();
        let before = doc.version;
        let res = doc.apply(&set("text.color", json!("#ff0055"))).unwrap();
        assert_eq!(res.version, before + 1);
        assert_eq!(
            doc.comps["main"].layers[2]
                .text
                .as_ref()
                .unwrap()
                .color
                .to_hex(),
            "#ff0055"
        );

        let inverse = res.inverse.expect("inverse");
        doc.apply(&inverse).unwrap();
        assert_eq!(
            doc.comps["main"].layers[2]
                .text
                .as_ref()
                .unwrap()
                .color
                .to_hex(),
            "#f4f6fa"
        );
    }

    #[test]
    fn a_shape_property_is_reachable_by_path() {
        let mut doc = Doc::starter();
        // The literal the starter ships with is a valid constant property, so set-prop
        // reaches it without any conversion step.
        assert_eq!(
            pointer_for(&doc, "comp:main/layer:accent/shape.size").unwrap(),
            "/comps/main/layers/1/shape/size"
        );
        doc.apply(&Op::SetProp {
            path: "comp:main/layer:accent/shape.size".into(),
            value: serde_json::from_value(json!([240.0, 240.0])).unwrap(),
            reason: "test".into(),
        })
        .unwrap();
        doc.apply(&Op::SetProp {
            path: "comp:main/layer:accent/shape.radius".into(),
            value: serde_json::from_value(json!(120.0)).unwrap(),
            reason: "test".into(),
        })
        .unwrap();
        doc.apply(&Op::SetProp {
            path: "comp:main/layer:accent/shape.color".into(),
            value: serde_json::from_value(json!("#ff0055")).unwrap(),
            reason: "test".into(),
        })
        .unwrap();
        let shape = doc.comps["main"].layers[1].shape.as_ref().unwrap();
        assert_eq!(shape.size_at(0.0, &doc).unwrap(), [240.0, 240.0]);
        assert_eq!(shape.radius_at(0.0, &doc).unwrap(), 120.0);
        assert_eq!(
            shape.fill_at(0.0, &doc).unwrap().unwrap().to_hex(),
            "#ff0055"
        );
        // An animated shape property writes keyframes through the same path.
        doc.apply(&Op::SetProp {
            path: "comp:main/layer:accent/shape.radius".into(),
            value: serde_json::from_value(json!({
                "kf": [[0.0, 0.0], [1.0, 100.0]],
                "ease": "linear"
            }))
            .unwrap(),
            reason: "test".into(),
        })
        .unwrap();
        let shape = doc.comps["main"].layers[1].shape.as_ref().unwrap();
        assert_eq!(shape.radius_at(0.25, &doc).unwrap(), 25.0);
        assert_eq!(shape.radius_at(0.75, &doc).unwrap(), 75.0);
        // Clearing the fill is one op: a stroke-only shape has no `color`.
        doc.apply(&Op::SetProp {
            path: "comp:main/layer:accent/shape.color".into(),
            value: serde_json::from_value(serde_json::Value::Null).unwrap(),
            reason: "test".into(),
        })
        .unwrap();
        let shape = doc.comps["main"].layers[1].shape.as_ref().unwrap();
        assert!(shape.color.is_none());
        assert!(shape.fill_at(0.0, &doc).unwrap().is_none());
    }

    #[test]
    fn insert_then_delete_inverts() {
        let mut doc = Doc::starter();
        let mut layer = doc.comps["main"].layers[1].clone();
        layer.id = "extra".into();
        let op: Op = serde_json::from_value(json!({
            "op": "insert-layer", "comp": "main", "layer": layer, "reason": "test"
        }))
        .unwrap();
        let res = doc.apply(&op).unwrap();
        assert_eq!(doc.comps["main"].layers.len(), 4);
        doc.apply(&res.inverse.unwrap()).unwrap();
        assert_eq!(doc.comps["main"].layers.len(), 3);
    }

    #[test]
    fn delete_restores_position() {
        let mut doc = Doc::starter();
        let op: Op = serde_json::from_value(json!({
            "op": "delete-layer", "comp": "main", "layer": "accent", "reason": "test"
        }))
        .unwrap();
        let res = doc.apply(&op).unwrap();
        assert_eq!(doc.comps["main"].layers.len(), 2);
        doc.apply(&res.inverse.unwrap()).unwrap();
        assert_eq!(doc.comps["main"].layers[1].id, "accent");
    }

    #[test]
    fn duplicate_ids_are_refused() {
        let mut doc = Doc::starter();
        let layer = doc.comps["main"].layers[2].clone();
        let op: Op = serde_json::from_value(json!({
            "op": "insert-layer", "comp": "main", "layer": layer, "reason": "test"
        }))
        .unwrap();
        let err = doc.apply(&op).unwrap_err();
        assert_eq!(err.to_json()["code"], "duplicate-layer");
    }

    #[test]
    fn missing_leaf_reports_not_found() {
        let mut doc = Doc::starter();
        let op = set("nope.nope", json!(1));
        let err = doc.apply(&op).unwrap_err();
        assert_eq!(err.to_json()["code"], "not-found");
    }

    /// The document as state rather than as history: `version` counts applied ops, so two
    /// documents that hold the same state still differ on it.
    fn state(doc: &Doc) -> serde_json::Value {
        let mut v = serde_json::to_value(doc).unwrap();
        v.as_object_mut().unwrap().remove("version");
        v
    }

    fn op_on(path: &str, value: serde_json::Value) -> Op {
        serde_json::from_value(json!({
            "op": "set-prop",
            "path": path,
            "value": value,
            "reason": "test"
        }))
        .unwrap()
    }

    #[test]
    fn set_prop_creates_an_omitted_leaf_and_unset_puts_it_back() {
        let mut doc = Doc::starter();
        let path = "comp:main/layer:bg/transform.scale";
        // `bg` has a default transform, so `scale` is not in the serialised document at all.
        assert!(serde_json::to_value(&doc)
            .unwrap()
            .pointer("/comps/main/layers/0/transform/scale")
            .is_none());

        let original = state(&doc);
        let res = doc
            .apply(&op_on(path, json!([1.25, 1.25])))
            .expect("an omitted leaf inside a container that exists is created");
        let inverse = res
            .inverse
            .expect("a created leaf is undone by removing it");
        assert_eq!(inverse.name(), "unset-prop");
        assert_eq!(inverse.reason(), "undo of: test");
        let bg = &doc.comps["main"].layers[0];
        assert_eq!(
            bg.transform.scale.as_ref().unwrap().value,
            Some(json!([1.25, 1.25]))
        );

        doc.apply(&inverse).unwrap();
        assert_eq!(
            state(&doc),
            original,
            "removing the leaf leaves the document exactly as it was"
        );
    }

    #[test]
    fn set_prop_on_a_path_that_is_not_in_the_schema_is_refused() {
        let mut doc = Doc::starter();
        let before = state(&doc);
        let err = doc
            .apply(&op_on("comp:main/layer:bg/transform.nonsense", json!(1)))
            .unwrap_err();
        assert_eq!(err.to_json()["code"], "not-found");
        assert_eq!(
            err.to_json()["hint"],
            "that path is not a property of this document"
        );
        assert_eq!(
            state(&doc),
            before,
            "a refused op leaves the document alone"
        );
    }

    #[test]
    fn a_scalar_scale_is_refused_at_apply_with_the_layer_and_shape() {
        let mut doc = Doc::starter();
        let before = state(&doc);
        let op = Op::SetProp {
            path: "comp:main/layer:bg/transform.scale".into(),
            value: Prop::constant(json!(1.7)),
            reason: String::new(),
        };
        let err = doc.apply(&op).unwrap_err().to_json();
        assert_eq!(err["code"], "invalid-prop");
        let message = err["message"].as_str().unwrap();
        assert!(message.contains("layer `bg`"), "{message}");
        assert!(message.contains("transform.scale"), "{message}");
        assert!(message.contains("a pair [x, y] of numbers"), "{message}");
        assert_eq!(
            state(&doc),
            before,
            "a refused op leaves the document alone"
        );

        // A keyframed scalar is refused too, and a pair is accepted.
        let kf_scalar = Op::SetProp {
            path: "comp:main/layer:bg/transform.scale".into(),
            value: Prop {
                kf: Some(vec![crate::prop::Keyframe {
                    t: 0.0,
                    v: json!(1.0),
                }]),
                ..Prop::empty()
            },
            reason: String::new(),
        };
        assert_eq!(
            doc.apply(&kf_scalar).unwrap_err().to_json()["code"],
            "invalid-prop"
        );
        doc.apply(&op_on(
            "comp:main/layer:bg/transform.scale",
            json!([1.7, 1.7]),
        ))
        .expect("a pair is the right shape");
        // A scalar z is the right shape for depth.
        doc.apply(&op_on("comp:main/layer:bg/transform.z", json!(300.0)))
            .expect("depth is a number");
    }

    #[test]
    fn a_comp_look_is_set_with_set_prop_and_is_absent_by_default() {
        let mut doc = Doc::starter();
        assert!(doc.comps["main"].look.is_none(), "absent by default");
        let look = serde_json::to_value(doc.look.clone().expect("the starter has a look")).unwrap();
        let op = Op::SetProp {
            path: "comp:main/look".into(),
            value: Prop::constant(look),
            reason: String::new(),
        };
        doc.apply(&op).expect("a comp look is settable");
        assert!(doc.comps["main"].look.is_some());
        assert!(doc.validate().is_empty(), "{:?}", doc.validate());
    }

    #[test]
    fn validate_names_a_wrong_shape_already_in_the_document() {
        let mut doc = Doc::starter();
        let layer = doc
            .comps
            .get_mut("main")
            .unwrap()
            .layers
            .iter_mut()
            .find(|l| l.id == "bg")
            .unwrap();
        layer.transform.scale = Some(Prop::constant(json!(1.7)));
        let problems = doc.validate();
        assert!(
            problems
                .iter()
                .any(|p| p.contains("layer `bg`") && p.contains("transform.scale")),
            "{problems:?}"
        );
    }

    #[test]
    fn unset_prop_restores_the_leaf_it_removed() {
        let mut doc = Doc::starter();
        // `accent` is the one layer that carries a position track.
        let path = "comp:main/layer:accent/transform.position";
        let original = state(&doc);
        let op: Op = serde_json::from_value(json!({
            "op": "unset-prop", "path": path, "reason": "test"
        }))
        .unwrap();
        let res = doc.apply(&op).unwrap();
        let inverse = res.inverse.expect("an existing leaf is put back");
        assert_eq!(inverse.name(), "set-prop");
        assert!(doc.comps["main"].layers[1].transform.position.is_none());
        assert!(serde_json::to_value(&doc)
            .unwrap()
            .pointer("/comps/main/layers/1/transform/position")
            .is_none());

        doc.apply(&inverse).unwrap();
        assert!(doc.comps["main"].layers[1]
            .transform
            .position
            .as_ref()
            .unwrap()
            .kf
            .is_some());
        assert_eq!(
            state(&doc),
            original,
            "the inverse writes the old value back"
        );
    }

    #[test]
    fn unset_prop_on_an_absent_leaf_is_a_no_op() {
        let mut doc = Doc::starter();
        let before = state(&doc);
        let version = doc.version;
        let op: Op = serde_json::from_value(json!({
            "op": "unset-prop", "path": "comp:main/layer:bg/transform.scale", "reason": "test"
        }))
        .unwrap();
        let res = doc
            .apply(&op)
            .expect("clearing a property that is already clear is not an error");
        assert!(res.inverse.is_none(), "there was nothing to undo");
        assert_eq!(res.version, version + 1);
        assert_eq!(state(&doc), before, "nothing changed");
    }

    #[test]
    fn assets_round_trip_through_the_journal() {
        let mut doc = Doc::starter();
        let op: Op = serde_json::from_value(json!({
            "op": "set-asset",
            "asset": {"id": "logo", "kind": "image", "path": "assets/logo.png", "digest": "ab"},
            "reason": "test"
        }))
        .unwrap();
        let res = doc.apply(&op).unwrap();
        assert!(doc.assets.contains_key("logo"));
        let inverse = res.inverse.expect("a new asset is undone by removing it");
        assert_eq!(inverse.name(), "remove-asset");
        doc.apply(&inverse).unwrap();
        assert!(doc.assets.is_empty());
    }

    #[test]
    fn removing_a_missing_asset_is_not_found() {
        let mut doc = Doc::starter();
        let op: Op = serde_json::from_value(json!({
            "op": "remove-asset", "asset": "nope", "reason": "test"
        }))
        .unwrap();
        assert_eq!(doc.apply(&op).unwrap_err().to_json()["code"], "not-found");
    }

    fn beat_json(id: &str, start: f64) -> Value {
        json!({
            "id": id, "role": "action", "claim": "the cut shows the cause",
            "proof": {"kind": "cause-effect", "what": "the line commits"},
            "start": start, "duration": 2.0
        })
    }

    #[test]
    fn a_beat_is_added_undone_and_the_empty_story_goes_away() {
        let mut doc = Doc::starter();
        let before = serde_json::to_value(&doc).unwrap();
        let op: Op = serde_json::from_value(
            json!({"op": "set-beat", "beat": beat_json("b1", 0.0), "reason": "test"}),
        )
        .unwrap();
        let res = doc.apply(&op).unwrap();
        assert_eq!(doc.story.as_ref().unwrap().beats.len(), 1);
        let inverse = res.inverse.expect("a new beat is undone by removing it");
        assert_eq!(inverse.name(), "remove-beat");
        doc.apply(&inverse).unwrap();
        assert!(doc.story.is_none(), "an empty story is no story");
        // Each applied op bumps the version, so compare everything but that counter.
        let mut after = serde_json::to_value(&doc).unwrap();
        after["version"] = before["version"].clone();
        assert_eq!(
            after, before,
            "the document is what it was apart from its version"
        );
    }

    #[test]
    fn a_beat_replaced_by_id_is_restored_by_its_inverse() {
        let mut doc = Doc::starter();
        doc.apply(
            &serde_json::from_value(
                json!({"op": "set-beat", "beat": beat_json("b1", 0.0), "reason": "a"}),
            )
            .unwrap(),
        )
        .unwrap();
        let mut changed = beat_json("b1", 1.0);
        changed["claim"] = json!("a different claim");
        let res = doc
            .apply(
                &serde_json::from_value(json!({"op": "set-beat", "beat": changed, "reason": "b"}))
                    .unwrap(),
            )
            .unwrap();
        assert_eq!(
            doc.story.as_ref().unwrap().beats[0].claim,
            "a different claim"
        );
        let inverse = res
            .inverse
            .expect("a replaced beat is undone by restoring it");
        assert_eq!(inverse.name(), "set-beat");
        doc.apply(&inverse).unwrap();
        assert_eq!(
            doc.story.as_ref().unwrap().beats[0].claim,
            "the cut shows the cause"
        );
        assert_eq!(doc.story.as_ref().unwrap().beats.len(), 1);
    }

    #[test]
    fn removing_a_beat_puts_it_back_at_its_index() {
        let mut doc = Doc::starter();
        for (id, t) in [("a", 0.0), ("b", 2.0), ("c", 4.0)] {
            doc.apply(
                &serde_json::from_value(
                    json!({"op": "set-beat", "beat": beat_json(id, t), "reason": "t"}),
                )
                .unwrap(),
            )
            .unwrap();
        }
        let res = doc
            .apply(
                &serde_json::from_value(json!({"op": "remove-beat", "id": "b", "reason": "cut"}))
                    .unwrap(),
            )
            .unwrap();
        assert_eq!(doc.story.as_ref().unwrap().beats.len(), 2);
        doc.apply(&res.inverse.unwrap()).unwrap();
        let ids: Vec<_> = doc
            .story
            .as_ref()
            .unwrap()
            .beats
            .iter()
            .map(|b| b.id.clone())
            .collect();
        assert_eq!(ids, ["a", "b", "c"]);
    }

    #[test]
    fn moving_a_beat_reorders_and_its_inverse_moves_it_back() {
        let mut doc = Doc::starter();
        for (id, t) in [("a", 0.0), ("b", 2.0), ("c", 4.0)] {
            doc.apply(
                &serde_json::from_value(
                    json!({"op": "set-beat", "beat": beat_json(id, t), "reason": "t"}),
                )
                .unwrap(),
            )
            .unwrap();
        }
        let res = doc
            .apply(
                &serde_json::from_value(
                    json!({"op": "move-beat", "id": "c", "to": 0, "reason": "lead with it"}),
                )
                .unwrap(),
            )
            .unwrap();
        let ids = |d: &Doc| {
            d.story
                .as_ref()
                .unwrap()
                .beats
                .iter()
                .map(|b| b.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&doc), ["c", "a", "b"]);
        doc.apply(&res.inverse.unwrap()).unwrap();
        assert_eq!(ids(&doc), ["a", "b", "c"]);
    }

    #[test]
    fn a_bad_beat_op_is_refused_and_changes_nothing() {
        let mut doc = Doc::starter();
        let before = serde_json::to_value(&doc).unwrap();
        let past_end: Op = serde_json::from_value(
            json!({"op": "set-beat", "beat": beat_json("x", 0.0), "index": 3}),
        )
        .unwrap();
        assert_eq!(
            doc.apply(&past_end).unwrap_err().to_json()["code"],
            "out-of-range"
        );
        let no_id: Op =
            serde_json::from_value(json!({"op": "set-beat", "beat": beat_json("", 0.0)})).unwrap();
        assert_eq!(
            doc.apply(&no_id).unwrap_err().to_json()["code"],
            "invalid-beat"
        );
        let missing: Op =
            serde_json::from_value(json!({"op": "remove-beat", "id": "nope"})).unwrap();
        assert_eq!(
            doc.apply(&missing).unwrap_err().to_json()["code"],
            "not-found"
        );
        assert_eq!(serde_json::to_value(&doc).unwrap(), before);
    }

    #[test]
    fn a_look_can_be_set_and_undone() {
        let mut doc = Doc::starter();
        let before = doc.look.clone();
        let op: Op = serde_json::from_value(json!({
            "op": "set-look",
            "look": {"accent": "#f67a1f", "scheme": "light", "scale": {"base": 14, "ratio": 1.333}},
            "reason": "test"
        }))
        .unwrap();
        let res = doc.apply(&op).unwrap();
        let look = doc.look.clone().expect("look set");
        assert_eq!(look.accent, crate::Rgba::opaque(0xf6, 0x7a, 0x1f));
        assert_eq!(look.scale.base, 14.0);
        doc.apply(&res.inverse.unwrap()).unwrap();
        assert_eq!(doc.look, before, "undo restores the previous look");
    }

    #[test]
    fn modifiers_can_be_set_and_undone() {
        let mut doc = Doc::starter();
        let op: Op = serde_json::from_value(json!({
            "op": "set-modifier", "comp": "main", "layer": "accent",
            "modifiers": [{"type": "glow", "radius": 40.0, "strength": 0.9}],
            "reason": "test"
        }))
        .unwrap();
        let res = doc.apply(&op).unwrap();
        let accent = doc.comps["main"]
            .layers
            .iter()
            .find(|l| l.id == "accent")
            .unwrap();
        assert_eq!(accent.modifiers.len(), 1);
        assert_eq!(accent.modifiers[0].kind, "glow");
        doc.apply(&res.inverse.unwrap()).unwrap();
        let accent = doc.comps["main"]
            .layers
            .iter()
            .find(|l| l.id == "accent")
            .unwrap();
        assert!(accent.modifiers.is_empty(), "undo clears the list");
    }

    #[test]
    fn a_comp_can_be_created_and_deleted_with_the_layers_intact() {
        let mut doc = Doc::starter();
        let create: Op = serde_json::from_value(json!({
            "op": "create-comp", "comp": "strap", "size": [1920, 400], "duration": 4.0,
            "layers": doc.comps["main"].layers.clone(), "reason": "test"
        }))
        .unwrap();
        let made = doc.apply(&create).unwrap();
        assert_eq!(doc.comps["strap"].layers.len(), 3);
        let removed = doc.apply(&made.inverse.clone().unwrap()).unwrap();
        assert!(!doc.comps.contains_key("strap"), "delete-comp removes it");
        doc.apply(&removed.inverse.unwrap()).unwrap();
        assert_eq!(
            doc.comps["strap"].layers.len(),
            3,
            "the inverse of delete-comp restores the layers, not an empty comp"
        );
    }

    #[test]
    fn creating_a_comp_that_exists_is_refused() {
        let mut doc = Doc::starter();
        let op: Op = serde_json::from_value(json!({
            "op": "create-comp", "comp": "main", "reason": "test"
        }))
        .unwrap();
        assert_eq!(doc.apply(&op).unwrap_err().to_json()["code"], "exists");
    }

    #[test]
    fn a_matte_can_be_set_and_undone() {
        let mut doc = Doc::starter();
        let op: Op = serde_json::from_value(json!({
            "op": "set-mattes", "comp": "main", "layer": "title",
            "mattes": {"alpha": "accent"}, "reason": "test"
        }))
        .unwrap();
        let res = doc.apply(&op).unwrap();
        let title = doc.comps["main"]
            .layers
            .iter()
            .find(|l| l.id == "title")
            .unwrap();
        assert_eq!(
            title.mattes.as_ref().unwrap().alpha.as_deref(),
            Some("accent")
        );
        assert!(doc.validate().is_empty(), "{:?}", doc.validate());
        doc.apply(&res.inverse.unwrap()).unwrap();
        let title = doc.comps["main"]
            .layers
            .iter()
            .find(|l| l.id == "title")
            .unwrap();
        assert!(title.mattes.is_none(), "undo removes the matte");
    }

    #[test]
    fn a_matte_on_a_missing_layer_is_reported() {
        let mut doc = Doc::starter();
        let op: Op = serde_json::from_value(json!({
            "op": "set-mattes", "comp": "main", "layer": "title",
            "mattes": {"luma": "nope"}, "reason": "test"
        }))
        .unwrap();
        doc.apply(&op).unwrap();
        let problems = doc.validate();
        assert!(
            problems.iter().any(|p| p.contains("nope")),
            "a matte on a layer that is not there must be reported: {problems:?}"
        );
    }

    #[test]
    fn a_gradient_can_be_set_and_undone() {
        let mut doc = Doc::starter();
        let op: Op = serde_json::from_value(json!({
            "op": "set-gradient", "comp": "main", "layer": "bg", "on": "solid",
            "gradient": {"kind": "linear", "angle": 90, "dither": true,
                         "stops": [{"at": 0.0, "color": "#000000"}, {"at": 1.0, "color": "#ffffff"}]},
            "reason": "test"
        }))
        .unwrap();
        let res = doc.apply(&op).unwrap();
        let g = doc.comps["main"].layers[0]
            .solid
            .as_ref()
            .unwrap()
            .gradient
            .clone()
            .expect("gradient set");
        assert!(g.dither);
        assert_eq!(g.stops.len(), 2);
        doc.apply(&res.inverse.unwrap()).unwrap();
        assert!(
            doc.comps["main"].layers[0]
                .solid
                .as_ref()
                .unwrap()
                .gradient
                .is_none(),
            "undo removes a gradient that was not there before"
        );
    }

    #[test]
    fn a_gradient_on_the_wrong_block_is_refused() {
        let mut doc = Doc::starter();
        let op: Op = serde_json::from_value(json!({
            "op": "set-gradient", "comp": "main", "layer": "title", "on": "solid",
            "gradient": {"stops": [{"at": 0.0, "color": "#000000"}, {"at": 1.0, "color": "#ffffff"}]},
            "reason": "test"
        }))
        .unwrap();
        assert_eq!(doc.apply(&op).unwrap_err().to_json()["code"], "no-block");
    }

    #[test]
    fn a_look_can_be_cleared() {
        let mut doc = Doc::starter();
        let op: Op = serde_json::from_value(json!({
            "op": "set-look", "look": null, "reason": "test"
        }))
        .unwrap();
        doc.apply(&op).unwrap();
        assert!(doc.look.is_none());
    }

    #[test]
    fn batch_apply_is_ordered() {
        let mut doc = Doc::starter();
        let ops = vec![set("opacity", json!(0.5)), set("opacity", json!(0.25))];
        doc.apply_all(&ops).unwrap();
        assert_eq!(doc.comps["main"].layers[2].opacity.value, Some(json!(0.25)));
    }
}
