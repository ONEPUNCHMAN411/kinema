//! Writes one binary glTF file: skeleton, skinned parts, face shapes, pictures and strands.
use crate::body::{four, Bone, Hold};
use crate::data::Shape;
use crate::v::*;
use serde_json::{json, Value};

/// One thing with one material. Points may be split at seams; `of` says which point each corner came from.
#[derive(Default)]
pub struct Part { pub name: String, pub points: Vec<V3>, pub normals: Vec<V3>, pub uv: Vec<[f32; 2]>, pub of: Vec<u32>, pub tris: Vec<u32>, pub hold: Hold, /** One bone for all of it. */ pub bone: Option<u16>, pub shapes: Vec<(String, Shape)>, pub material: usize, pub extras: Value }
/// Loose points, for strands and the numbers that go with them.
pub struct Dots { pub name: String, pub points: Vec<V3>, pub hold: Option<Vec<u16>>, pub shapes: Vec<(String, Shape)>, pub more: Vec<(String, usize, Vec<f32>)>, pub pack: bool, pub extras: Value }

#[derive(Default)]
struct File { bin: Vec<u8>, views: Vec<Value>, accessors: Vec<Value> }
impl File {
    fn view(&mut self, b: &[u8], target: Option<u32>) -> usize { while !self.bin.len().is_multiple_of(4) { self.bin.push(0); } let mut v = json!({"buffer": 0, "byteOffset": self.bin.len(), "byteLength": b.len()}); if let Some(t) = target { v["target"] = json!(t); } self.bin.extend_from_slice(b); self.views.push(v); self.views.len() - 1 }
    fn put(&mut self, a: Value) -> usize { self.accessors.push(a); self.accessors.len() - 1 }
    fn floats(&mut self, v: &[f32], n: usize, kind: &str, bounds: bool) -> usize { let b: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect(); let i = self.view(&b, Some(34962)); let mut a = json!({"bufferView": i, "componentType": 5126, "count": v.len() / n, "type": kind}); if bounds { let (mut lo, mut hi) = (vec![f32::MAX; n], vec![f32::MIN; n]); for c in v.chunks_exact(n) { for k in 0..n { lo[k] = lo[k].min(c[k]); hi[k] = hi[k].max(c[k]); } } a["min"] = json!(lo); a["max"] = json!(hi); } self.put(a) }
    fn shape(&mut self, s: &Shape, count: usize) -> usize {
        // glTF wants at least one entry, in rising order.
        let mut s: Vec<(u32, V3)> = s.iter().filter(|x| len(x.1) > 2e-6).copied().collect(); s.sort_by_key(|x| x.0); if s.is_empty() { s.push((0, [0.0; 3])); }
        let i: Vec<u8> = s.iter().flat_map(|x| x.0.to_le_bytes()).collect(); let v: Vec<u8> = s.iter().flat_map(|x| x.1.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<_>>()).collect(); let (i, v) = (self.view(&i, None), self.view(&v, None)); let (mut lo, mut hi) = ([0.0f32; 3], [0.0f32; 3]); for x in &s { for k in 0..3 { lo[k] = lo[k].min(x.1[k]); hi[k] = hi[k].max(x.1[k]); } }
        self.put(json!({"componentType": 5126, "count": count, "type": "VEC3", "min": lo, "max": hi, "sparse": {"count": s.len(), "indices": {"bufferView": i, "componentType": 5125}, "values": {"bufferView": v}}}))
    }
}

/// `materials` are ready glTF materials whose pictures are numbers into `pictures` (bytes and kind).
pub fn write(bones: &[Bone], parts: &[Part], dots: &[Dots], materials: &[Value], pictures: &[(String, Vec<u8>, &str)], extras: Value) -> Vec<u8> {
    let mut f = File::default(); let mut nodes: Vec<Value> = vec![]; let mut meshes: Vec<Value> = vec![];
    for (i, b) in bones.iter().enumerate() { let from = b.parent.map_or([0.0; 3], |p| bones[p].at); let kids: Vec<usize> = bones.iter().enumerate().filter(|(_, x)| x.parent == Some(i)).map(|(j, _)| j).collect(); let mut n = json!({"name": b.name, "translation": sub(b.at, from), "extras": {"end": sub(b.end, b.at)}}); if !kids.is_empty() { n["children"] = json!(kids); } nodes.push(n); }
    let binds: Vec<f32> = bones.iter().flat_map(|b| [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -b.at[0], -b.at[1], -b.at[2], 1.0]).collect(); let bb: Vec<u8> = binds.iter().flat_map(|x| x.to_le_bytes()).collect(); let bv = f.view(&bb, None); let inverse = f.put(json!({"bufferView": bv, "componentType": 5126, "count": bones.len(), "type": "MAT4"}));
    let mut top = vec![0usize];
    let held = |f: &mut File, l: &mut dyn Iterator<Item = ([u16; 4], [f32; 4])>| -> (usize, usize) { let (mut j, mut w) = (vec![], vec![]); let mut n = 0; for (a, b) in l { j.extend(a.map(|x| x as u8)); let mut q = b.map(|x| (x * 65535.0).round() as i64); let s: i64 = q.iter().sum(); q[0] += 65535 - s; for x in q { w.extend((x.clamp(0, 65535) as u16).to_le_bytes()); } n += 1; } let (a, b) = (f.view(&j, Some(34962)), f.view(&w, Some(34962))); (f.put(json!({"bufferView": a, "componentType": 5121, "count": n, "type": "VEC4"})), f.put(json!({"bufferView": b, "componentType": 5123, "normalized": true, "count": n, "type": "VEC4"}))) };
    for p in parts {
        let n = p.points.len(); let pos = f.floats(&p.points.concat(), 3, "VEC3", true); let nor = f.floats(&p.normals.concat(), 3, "VEC3", false); let uv = f.floats(&p.uv.concat(), 2, "VEC2", false); let idx: Vec<u8> = p.tris.iter().flat_map(|x| x.to_le_bytes()).collect(); let iv = f.view(&idx, Some(34963)); let ia = f.put(json!({"bufferView": iv, "componentType": 5125, "count": p.tris.len(), "type": "SCALAR"}));
        let (j, w) = match p.bone { Some(b) => held(&mut f, &mut (0..n).map(|_| ([b, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]))), None => held(&mut f, &mut p.hold.iter().map(|h| four(h))) };
        let mut prim = json!({"attributes": {"POSITION": pos, "NORMAL": nor, "TEXCOORD_0": uv, "JOINTS_0": j, "WEIGHTS_0": w}, "indices": ia, "material": p.material}); let mut mesh = json!({"name": p.name}); if !p.shapes.is_empty() { prim["targets"] = p.shapes.iter().map(|(_, s)| json!({"POSITION": f.shape(s, n)})).collect(); mesh["extras"] = json!({"targetNames": p.shapes.iter().map(|x| &x.0).collect::<Vec<_>>()}); } mesh["primitives"] = json!([prim]); meshes.push(mesh);
        top.push(nodes.len()); nodes.push(json!({"name": p.name, "mesh": meshes.len() - 1, "skin": 0, "extras": p.extras}));
    }
    let mut packed = false;
    for d in dots {
        let n = d.points.len(); let mut node = json!({"name": d.name, "mesh": meshes.len(), "extras": d.extras});
        let pos = if d.pack && n > 0 { packed = true; let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]); for p in &d.points { for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]); } } let mid = mul(add(lo, hi), 0.5); let s = (0..3).map(|k| (hi[k] - lo[k]) * 0.5).fold(1e-6, f32::max); let q: Vec<i16> = d.points.iter().flat_map(|p| { let c = mul(sub(*p, mid), 32767.0 / s); [c[0].round() as i16, c[1].round() as i16, c[2].round() as i16, 0] }).collect(); let b: Vec<u8> = q.iter().flat_map(|x| x.to_le_bytes()).collect(); let v = f.view(&b, Some(34962)); f.views[v]["byteStride"] = json!(8); node["translation"] = json!(mid); node["scale"] = json!([s, s, s]);
            let ext = |g: fn(f32, f32) -> f32, a: f32| -> [f32; 3] { std::array::from_fn(|k| q.as_chunks::<4>().0.iter().map(|c| f32::from(c[k])).fold(a, g)) }; let (lo, hi) = (ext(f32::min, f32::MAX), ext(f32::max, f32::MIN)); f.put(json!({"bufferView": v, "componentType": 5122, "normalized": true, "count": n, "type": "VEC3", "min": lo.map(|x| x as i32), "max": hi.map(|x| x as i32)})) } else { f.floats(&d.points.concat(), 3, "VEC3", true) };
        let mut at = json!({"POSITION": pos}); for (name, w, v) in &d.more { at[format!("_{}", name.to_uppercase())] = json!(f.floats(v, *w, ["SCALAR", "VEC2", "VEC3", "VEC4"][*w - 1], false)); }
        if let Some(h) = &d.hold { let (j, w) = held(&mut f, &mut h.iter().map(|b| ([*b, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]))); at["JOINTS_0"] = json!(j); at["WEIGHTS_0"] = json!(w); }
        let mut prim = json!({"attributes": at, "mode": 0}); let mut mesh = json!({"name": d.name}); if !d.shapes.is_empty() { prim["targets"] = d.shapes.iter().map(|(_, s)| json!({"POSITION": f.shape(s, n)})).collect(); mesh["extras"] = json!({"targetNames": d.shapes.iter().map(|x| &x.0).collect::<Vec<_>>()}); } mesh["primitives"] = json!([prim]); meshes.push(mesh); top.push(nodes.len()); nodes.push(node);
    }
    let images: Vec<Value> = pictures.iter().map(|(n, b, k)| json!({"name": n, "bufferView": f.view(b, None), "mimeType": k})).collect(); let textures: Vec<Value> = (0..images.len()).map(|i| json!({"source": i, "sampler": 0})).collect();
    while f.bin.len() % 4 != 0 { f.bin.push(0); }
    nodes.push(json!({"name": "human", "children": top, "extras": extras})); let last = nodes.len() - 1;
    let mut used = vec!["KHR_materials_ior", "KHR_materials_transmission", "KHR_materials_clearcoat", "KHR_materials_specular"]; if packed { used.push("KHR_mesh_quantization"); }
    let mut doc = json!({"asset": {"version": "2.0", "generator": "Kinema human maker", "copyright": "Made from CC0 data of the MakeHuman and MPFB projects"}, "extensionsUsed": used, "scene": 0, "scenes": [{"nodes": [last]}], "nodes": nodes, "skins": [{"inverseBindMatrices": inverse, "skeleton": 0, "joints": (0..bones.len()).collect::<Vec<_>>()}], "meshes": meshes, "accessors": f.accessors, "bufferViews": f.views, "buffers": [{"byteLength": f.bin.len()}], "materials": materials});
    if packed { doc["extensionsRequired"] = json!(["KHR_mesh_quantization"]); } if !images.is_empty() { doc["images"] = json!(images); doc["textures"] = json!(textures); doc["samplers"] = json!([{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}]); }
    let mut head = serde_json::to_vec(&doc).expect("plain values"); while !head.len().is_multiple_of(4) { head.push(b' '); }
    let mut out = Vec::with_capacity(28 + head.len() + f.bin.len()); let all = (28 + head.len() + f.bin.len()) as u32; out.extend(b"glTF"); for x in [2u32, all, head.len() as u32] { out.extend(x.to_le_bytes()); } out.extend(b"JSON"); out.extend(&head); out.extend((f.bin.len() as u32).to_le_bytes()); out.extend(b"BIN\0"); out.extend(&f.bin); out
}
