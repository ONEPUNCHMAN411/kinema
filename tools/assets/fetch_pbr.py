#!/usr/bin/env python3
"""
Kinema Universal CC0 PBR Texture & HDRI Fetcher (Poly Haven API + AmbientCG API).
Downloads full 5-map PBR stacks (Diffuse/Albedo, Normal, Roughness, Metallic, Displacement)
and 4K/8K HDRIs with automatic CC0 .source.json provenance.

CLI usage:
  python tools/assets/fetch_pbr.py --source polyhaven --id dark_stone_wall --res 2k --out ./pbr/
  python tools/assets/fetch_pbr.py --search "granite" --type textures
"""
import argparse
import json
import os
import urllib.request
import urllib.parse

UA = "KinemaAssetFetcher/1.0 (CC0 PBR pipeline)"


def _get_json(url: str):
    req = urllib.request.Request(url, headers={"User-Agent": UA})
    with urllib.request.urlopen(req, timeout=25) as r:
        return json.loads(r.read().decode())


def _download(url: str, dst: str):
    os.makedirs(os.path.dirname(os.path.abspath(dst)), exist_ok=True)
    req = urllib.request.Request(url, headers={"User-Agent": UA})
    with urllib.request.urlopen(req, timeout=60) as r:
        with open(dst, "wb") as f:
            f.write(r.read())
    return dst


def search_polyhaven(query: str, asset_type: str = "textures", limit: int = 12):
    """Search Poly Haven CC0 catalog (asset_type: textures | hdris | models)."""
    data = _get_json(f"https://api.polyhaven.com/assets?t={urllib.parse.quote(asset_type)}")
    q = query.lower()
    hits = []
    for aid, info in data.items():
        hay = (aid + " " + info.get("name", "") + " " + " ".join(info.get("tags", []))).lower()
        if q in hay:
            hits.append({"id": aid, "name": info.get("name", aid), "tags": info.get("tags", [])[:6]})
    return hits[:limit]


def fetch_polyhaven_pbr(asset_id: str, out_dir: str, res: str = "2k"):
    """Download full CC0 PBR map stack (Diffuse, Normal GL, Roughness, Displacement/AO) from Poly Haven."""
    files = _get_json(f"https://api.polyhaven.com/files/{urllib.parse.quote(asset_id)}")
    dest = os.path.join(out_dir, asset_id)
    os.makedirs(dest, exist_ok=True)
    saved = {}
    map_keys = {
        "diffuse": ("Diffuse", "diff"),
        "normal": ("nor_gl", "nor_dx"),
        "roughness": ("Rough", "arm"),
        "displacement": ("Displacement", "disp"),
        "ao": ("AO", "ao"),
        "metal": ("Metal", "metal"),
    }
    for slot, candidates in map_keys.items():
        for key in candidates:
            node = files.get(key, {})
            res_node = node.get(res) or node.get("2k") or node.get("1k")
            if isinstance(res_node, dict):
                fmt = res_node.get("png") or res_node.get("jpg") or res_node.get("exr")
                if fmt and "url" in fmt:
                    ext = os.path.splitext(urllib.parse.urlparse(fmt["url"]).path)[1] or ".png"
                    p = os.path.join(dest, f"{asset_id}_{slot}{ext}")
                    _download(fmt["url"], p)
                    saved[slot] = p
                    break
    meta = {"source": "polyhaven", "id": asset_id, "license": "CC0", "res": res, "maps": saved}
    with open(os.path.join(dest, f"{asset_id}.source.json"), "w") as f:
        json.dump(meta, f, indent=2)
    return meta


def fetch_polyhaven_hdri(asset_id: str, out_dir: str, res: str = "4k"):
    """Download a CC0 EXR/HDR sky/studio HDRI from Poly Haven."""
    files = _get_json(f"https://api.polyhaven.com/files/{urllib.parse.quote(asset_id)}")
    hdri = files.get("hdri", {})
    res_node = hdri.get(res) or hdri.get("4k") or hdri.get("2k")
    fmt = res_node.get("exr") or res_node.get("hdr")
    ext = ".exr" if "exr" in res_node else ".hdr"
    dest = os.path.join(out_dir, f"{asset_id}_{res}{ext}")
    _download(fmt["url"], dest)
    meta = {"source": "polyhaven", "id": asset_id, "license": "CC0", "res": res, "file": dest}
    with open(os.path.splitext(dest)[0] + ".source.json", "w") as f:
        json.dump(meta, f, indent=2)
    return meta


def wire_pbr_material_blender(mat_name: str, maps: dict, tile_scale: float = 1.0, disp_scale: float = 0.02):
    """Inside Blender, build a full Principled BSDF 5-map PBR shader from `fetch_polyhaven_pbr` output."""
    import bpy
    mat = bpy.data.materials.new(mat_name)
    nt = mat.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    tc = nt.nodes.new("ShaderNodeTexCoord")
    mp = nt.nodes.new("ShaderNodeMapping")
    mp.inputs["Scale"].default_value = (tile_scale, tile_scale, tile_scale)
    nt.links.new(tc.outputs["UV"], mp.inputs["Vector"])

    def add_img(path, colorspace="Non-Color"):
        node = nt.nodes.new("ShaderNodeTexImage")
        node.image = bpy.data.images.load(path)
        node.image.colorspace_settings.name = colorspace
        nt.links.new(mp.outputs["Vector"], node.inputs["Vector"])
        return node

    if "diffuse" in maps:
        diff = add_img(maps["diffuse"], "sRGB")
        nt.links.new(diff.outputs["Color"], bsdf.inputs["Base Color"])
    if "roughness" in maps:
        rough = add_img(maps["roughness"], "Non-Color")
        nt.links.new(rough.outputs["Color"], bsdf.inputs["Roughness"])
    if "metal" in maps:
        met = add_img(maps["metal"], "Non-Color")
        nt.links.new(met.outputs["Color"], bsdf.inputs["Metallic"])
    if "normal" in maps:
        nor = add_img(maps["normal"], "Non-Color")
        nmap = nt.nodes.new("ShaderNodeNormalMap")
        nt.links.new(nor.outputs["Color"], nmap.inputs["Color"])
        nt.links.new(nmap.outputs["Normal"], bsdf.inputs["Normal"])
    if "displacement" in maps:
        disp_img = add_img(maps["displacement"], "Non-Color")
        disp = nt.nodes.new("ShaderNodeDisplacement")
        disp.inputs["Scale"].default_value = disp_scale
        nt.links.new(disp_img.outputs["Color"], disp.inputs["Height"])
        nt.links.new(disp.outputs["Displacement"], out.inputs["Displacement"])

    nt.links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])
    return mat


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description="Kinema CC0 PBR & HDRI fetcher")
    ap.add_argument("--search", help="Search Poly Haven catalog")
    ap.add_argument("--type", default="textures", choices=("textures", "hdris", "models"))
    ap.add_argument("--id", help="Asset ID to download")
    ap.add_argument("--res", default="2k")
    ap.add_argument("--out", default="/home/user/models/kinema-workspace/pbr")
    args = ap.parse_args()
    if args.search:
        print(json.dumps(search_polyhaven(args.search, args.type), indent=2))
    elif args.id:
        if args.type == "hdris":
            print(json.dumps(fetch_polyhaven_hdri(args.id, args.out, args.res), indent=2))
        else:
            print(json.dumps(fetch_polyhaven_pbr(args.id, args.out, args.res), indent=2))
    else:
        ap.print_help()
