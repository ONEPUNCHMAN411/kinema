#!/usr/bin/env python3
"""Fetches the CC0 Poly Haven assets the flagship v3 3D beat uses into this folder (run: python fetch.py).
Everything is CC0 1.0 (https://polyhaven.com/license). Not committed: see .gitignore. Writes CREDITS.json."""
import hashlib, json, os, sys, urllib.request
HERE = os.path.dirname(os.path.abspath(__file__))
API = "https://api.polyhaven.com"
def get(url):
    req = urllib.request.Request(url, headers={"User-Agent": "kinema-asset-fetch/1.0"})
    return urllib.request.urlopen(req, timeout=120).read()
credits = []
def save(url, rel):
    path = os.path.join(HERE, rel); os.makedirs(os.path.dirname(path), exist_ok=True)
    data = get(url)
    open(path, "wb").write(data)
    return {"file": rel.replace("\\", "/"), "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest(), "url": url}
# Model: Camera 01, glTF 2k (gltf + bin + textures)
files = json.loads(get(f"{API}/files/Camera_01"))["gltf"]["2k"]["gltf"]
entry = {"asset": "Camera_01", "author": "Rajil Jose Macatangay", "licence": "CC0-1.0", "source": "https://polyhaven.com/a/Camera_01", "files": []}
entry["files"].append(save(files["url"], "Camera_01/Camera_01.gltf"))
for rel, info in files["include"].items():
    entry["files"].append(save(info["url"], "Camera_01/" + rel))
credits.append(entry)
# HDRI: Studio Small 09, 2k hdr
h = json.loads(get(f"{API}/files/studio_small_09"))["hdri"]["2k"]["hdr"]
credits.append({"asset": "studio_small_09", "licence": "CC0-1.0", "source": "https://polyhaven.com/a/studio_small_09",
                "files": [save(h["url"], "studio_small_09_2k.hdr")]})
json.dump(credits, open(os.path.join(HERE, "CREDITS.json"), "w"), indent=1)
print(sum(f["bytes"] for c in credits for f in c["files"]), "bytes in", sum(len(c["files"]) for c in credits), "files")
