#!/usr/bin/env python3
"""Fetches the Sketchfab city model used by flagship v3 beat 6 into assets/city/nyc_avenue/.

Model: "Full Gameready City Buildings [retextured]", Sketchfab uid 5fad2351e34f4c069a2eec45cce0824c,
licence CC-BY-4.0 (https://creativecommons.org/licenses/by/4.0/). The licence and author are read from
the model's own metadata and must be credited; see CREDITS.json for the attribution string.

Needs a Sketchfab API token, from the environment variable SKETCHFAB_TOKEN or from a file at
~/.kinema/sketchfab_token.txt (one line). The token is sent only as the Authorization header to
api.sketchfab.com. It is never printed, logged or written to any file.

Usage:
  python fetch_sketchfab.py            download (if needed), verify against CREDITS.json, record it
  python fetch_sketchfab.py --record   no network: hash the files already in place and rewrite the
                                       CREDITS.json entry (used after a manual copy)

The downloaded archive is never kept; only its extracted files are, and each is checked against the
sha256 pinned in CREDITS.json. Files are never extracted outside the destination folder.
"""
import hashlib, io, json, os, sys, urllib.error, urllib.request, zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
UID = "5fad2351e34f4c069a2eec45cce0824c"
ASSET = "city/nyc_avenue"
DEST = os.path.join(HERE, *ASSET.split("/"))
CREDITS = os.path.join(HERE, "CREDITS.json")
TOKEN_FILE = os.path.join(os.path.expanduser("~"), ".kinema", "sketchfab_token.txt")
API = "https://api.sketchfab.com/v3"
UA = {"User-Agent": "kinema-asset-fetch/1.0"}
TITLE = "Full Gameready City Buildings [retextured]"
VIEWER = "https://sketchfab.com/3d-models/" + UID


def token():
    value = os.environ.get("SKETCHFAB_TOKEN", "").strip()
    if not value and os.path.exists(TOKEN_FILE):
        with open(TOKEN_FILE, encoding="utf-8") as handle:
            value = handle.read().strip()
    if not value:
        raise SystemExit("no Sketchfab token: set SKETCHFAB_TOKEN or write one line to ~/.kinema/sketchfab_token.txt")
    return value


def call(url, headers=None):
    request = urllib.request.Request(url, headers={**UA, **(headers or {})})
    try:
        with urllib.request.urlopen(request, timeout=600) as response:
            return response.read()
    except urllib.error.HTTPError as error:
        # Report the status and the path only: never the headers that carry the token.
        raise SystemExit(f"{url.split('?')[0]}: HTTP {error.code}") from None


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def load_credits():
    if not os.path.exists(CREDITS):
        return []
    with open(CREDITS, encoding="utf-8") as handle:
        return json.load(handle)


def local_files():
    """Every file under DEST, as posix paths relative to DEST."""
    out = []
    for root, _dirs, names in os.walk(DEST):
        for name in names:
            out.append(os.path.relpath(os.path.join(root, name), DEST).replace("\\", "/"))
    return sorted(out)


def entry_for(files_info):
    with open(os.path.join(DEST, "license.txt"), encoding="utf-8", errors="replace") as handle:
        licence_text = handle.read()
    author_line = next((l for l in licence_text.splitlines() if l.lower().startswith("* author:")), "")
    author = author_line.split(":", 1)[1].strip() if author_line else "unknown"
    # The credit line exactly as the author wrote it in license.txt.
    attribution = next((l.strip() for l in licence_text.splitlines() if l.startswith("This work is based on")), "")
    return {
        "asset": ASSET,
        "title": TITLE,
        "author": author,
        "licence": "CC-BY-4.0",
        "licence_url": "http://creativecommons.org/licenses/by/4.0/",
        "uid": UID,
        "viewerUrl": VIEWER,
        "source": VIEWER,
        "attribution": attribution,
        "files": files_info,
    }


def record_local():
    if not os.path.isdir(DEST) or not os.path.exists(os.path.join(DEST, "scene.gltf")):
        raise SystemExit(f"nothing to record: {DEST} has no scene.gltf")
    files_info = []
    for rel in local_files():
        with open(os.path.join(DEST, rel), "rb") as handle:
            data = handle.read()
        files_info.append({"file": f"{ASSET}/{rel}", "bytes": len(data), "sha256": sha256(data)})
    write_entry(entry_for(files_info))
    print(f"recorded {len(files_info)} files in CREDITS.json")


def write_entry(entry):
    entries = [e for e in load_credits() if e.get("asset") != ASSET]
    entries.append(entry)
    with open(CREDITS, "w", encoding="utf-8", newline="\n") as handle:
        json.dump(entries, handle, indent=2, ensure_ascii=False)
        handle.write("\n")


def pinned():
    for entry in load_credits():
        if entry.get("asset") == ASSET:
            return {f["file"]: f["sha256"] for f in entry["files"]}
    return {}


def already_present(pins):
    if not pins:
        return False
    for file_path, digest in pins.items():
        path = os.path.join(HERE, *file_path.split("/"))
        if not os.path.exists(path):
            return False
        with open(path, "rb") as handle:
            if sha256(handle.read()) != digest:
                return False
    return True


def download():
    tok = {"Authorization": f"Token {token()}"}
    meta = json.loads(call(f"{API}/models/{UID}", tok))
    licence = (meta.get("license") or {}).get("label", "")
    if "CC Attribution" not in licence and "CC-BY" not in licence:
        raise SystemExit(f"model licence is '{licence}', not CC Attribution; refusing")
    link = json.loads(call(f"{API}/models/{UID}/download", tok))["gltf"]["url"]
    archive = call(link)
    os.makedirs(DEST, exist_ok=True)
    root = os.path.realpath(DEST)
    with zipfile.ZipFile(io.BytesIO(archive)) as zf:
        for member in zf.infolist():
            if member.is_dir():
                continue
            target = os.path.realpath(os.path.join(DEST, member.filename))
            if not target.startswith(root + os.sep):
                raise SystemExit("archive member escapes the destination; refusing")
            os.makedirs(os.path.dirname(target), exist_ok=True)
            with open(target, "wb") as handle:
                handle.write(zf.read(member))


def main():
    if "--record" in sys.argv:
        record_local()
        return
    pins = pinned()
    if already_present(pins):
        print("present and matching CREDITS.json; nothing downloaded")
        return
    download()
    record_local()


if __name__ == "__main__":
    main()
