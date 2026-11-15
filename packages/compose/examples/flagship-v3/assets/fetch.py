#!/usr/bin/env python3
"""Fetches the CC0 assets the flagship v3 3D beats use into this folder (run: python fetch.py).

Source: Poly Haven (https://polyhaven.com), licence CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).
Each asset's own page is checked for the CC0 licence before anything is downloaded.

- Camera_01 and studio_small_09: beat 6 hero shot (beat6-hero.tsx).
- city/: beat 6 skyline (beat6.tsx): two building facades and a street lamp, plus the shanghai_riverside HDRI.

Binaries are never committed (see .gitignore); CREDITS.json and this script are. A file that already exists
and matches its recorded sha256 is skipped. A downloaded file must match Poly Haven's md5 and, when one is
recorded, the sha256 already in CREDITS.json. Writes CREDITS.json: author, licence, source, bytes, sha256.
"""
import hashlib, json, os, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
API = "https://api.polyhaven.com"
PAGE = "https://polyhaven.com/a/"
UA = {"User-Agent": "kinema-asset-fetch/1.0"}

# (asset id, folder under assets/ for its glTF and textures). The main file is saved as <id>.gltf.
MODELS = [
    ("Camera_01", "Camera_01"),
    ("modular_urban_apartments_facade", "city/modular_urban_apartments_facade"),
    ("modular_factory_facade", "city/modular_factory_facade"),
    ("street_lamp_01", "city/street_lamp_01"),
]
# (asset id, path under assets/ for the 2k Radiance HDR)
HDRIS = [
    ("studio_small_09", "studio_small_09_2k.hdr"),
    ("shanghai_riverside", "city/shanghai_riverside_2k.hdr"),
]


def get(url):
    req = urllib.request.Request(url, headers=UA)
    with urllib.request.urlopen(req, timeout=300) as response:
        return response.read()


def load_pins():
    """sha256 of every file recorded in the committed CREDITS.json, keyed by its path."""
    path = os.path.join(HERE, "CREDITS.json")
    if not os.path.exists(path):
        return {}
    with open(path, encoding="utf-8") as handle:
        return {f["file"]: f for entry in json.load(handle) for f in entry["files"]}


def meta(asset):
    """Authors from the API, and the CC0 licence checked on the asset's own page."""
    info = json.loads(get(f"{API}/info/{asset}"))
    page = get(PAGE + asset).decode("utf-8", "replace")
    if "CC0" not in page:
        raise SystemExit(f"{asset}: the page at {PAGE + asset} does not show CC0; refusing")
    return {"author": ", ".join(info.get("authors", {}).keys()) or "unknown", "licence": "CC0-1.0",
            "source": PAGE + asset}


def fetch_file(url, rel, md5, pins):
    path = os.path.join(HERE, rel)
    pin = pins.get(rel.replace("\\", "/"))
    data = None
    if os.path.exists(path):
        with open(path, "rb") as handle:
            data = handle.read()
        if pin is not None and hashlib.sha256(data).hexdigest() != pin["sha256"]:
            data = None  # stale or damaged: download again below
    if data is None:
        data = get(url)
        if md5 and hashlib.md5(data).hexdigest() != md5:
            raise SystemExit(f"{rel}: md5 does not match Poly Haven's; refusing")
        if pin is not None and hashlib.sha256(data).hexdigest() != pin["sha256"]:
            raise SystemExit(f"{rel}: sha256 differs from the recorded one; refusing")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as handle:
            handle.write(data)
    return {"file": rel.replace("\\", "/"), "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest(), "url": url}


def main():
    pins = load_pins()
    credits = []
    for asset, folder in MODELS:
        entry = {"asset": asset, **meta(asset), "files": []}
        main_file = json.loads(get(f"{API}/files/{asset}"))["gltf"]["2k"]["gltf"]
        entry["files"].append(fetch_file(main_file["url"], f"{folder}/{asset}.gltf", main_file.get("md5"), pins))
        for rel, info in main_file.get("include", {}).items():
            entry["files"].append(fetch_file(info["url"], f"{folder}/{rel}", info.get("md5"), pins))
        credits.append(entry)
    for asset, rel in HDRIS:
        hdr = json.loads(get(f"{API}/files/{asset}"))["hdri"]["2k"]["hdr"]
        entry = {"asset": asset, **meta(asset), "files": [fetch_file(hdr["url"], rel, hdr.get("md5"), pins)]}
        credits.append(entry)
    # Keep entries this script does not fetch (the Sketchfab city, see fetch_sketchfab.py).
    own = {asset for asset, _ in MODELS} | {asset for asset, _ in HDRIS}
    if os.path.exists(os.path.join(HERE, "CREDITS.json")):
        with open(os.path.join(HERE, "CREDITS.json"), encoding="utf-8") as handle:
            credits += [e for e in json.load(handle) if e.get("asset") not in own]
    with open(os.path.join(HERE, "CREDITS.json"), "w", encoding="utf-8") as handle:
        json.dump(credits, handle, indent=1)
        handle.write("\n")
    total = sum(f["bytes"] for c in credits for f in c["files"])
    print(total, "bytes in", sum(len(c["files"]) for c in credits), "files")


if __name__ == "__main__":
    main()
