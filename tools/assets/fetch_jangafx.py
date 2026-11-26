#!/usr/bin/env python3
"""Download the JangaFX free VDB sets (CC0) into ~/blender_work/assets/vdb, one at a time.

Resolves each MediaFire page to its direct link, downloads, extracts (zip: unzip, rar: 7z), writes a
<Name>.source.json record, deletes the archive, and stops when free disk would drop under the floor.
Re-running skips sets that are already extracted. Log: fetch_jangafx.log next to this script.

Status 2026-11-26: CloudPack, SmallCampfire, GroundExplosion, GasolineExplosion, SimpleFire and
DustDevil are on the server (plus AerialExplosion from 2026-11-25). The other eight (the large sets)
get HTTP 403 from MediaFire's bot check on their pages; Kinema does not work around bot checks, so
those need a person to download them in a browser.
"""
import json, os, re, shutil, subprocess, sys, time, urllib.request

ROOT = os.path.expanduser("~/blender_work/assets/vdb")
FLOOR_GB = 40
PAGE = "https://jangafx.com/software/embergen/download/free-vdb-animations"
SETS = [
    ("TornadoLooping", "Tornado Looping", 200, 1.7, "https://www.mediafire.com/file/fynwmhozanxv821/TornadoLoopingVDB.zip/file"),
    ("FirePlume", "Fire Plume", 250, 5.5, "https://www.mediafire.com/file/z420rexprof3i6w/FirePlumeVDB.zip/file"),
    ("CloudPack", "Cloud Pack (10 variations)", 10, 0.104, "https://www.mediafire.com/file/879onggscuon7ew/CloudPackVDB.zip/file"),
    ("GrenadeDustImpact", "Grenade Dust Impact", 200, 3.45, "https://www.mediafire.com/file/6vgbsjl9bnfy7xx/GrenadeDustImpactVDB.zip/file"),
    ("DustShockwave", "Dust Shockwave", 155, 5.0, "https://www.mediafire.com/file/lfxz78h1mbwucnr/DustShockwaveVDB.zip/file"),
    ("SmallCampfire", "Small Camp Fire", 200, 0.059, "https://www.mediafire.com/file/9xx9icyomy2txv7/SmallCampfireVDB.zip/file"),
    ("IndustrialChimneySmoke", "Industrial Chimney Smoke", 250, 1.2, "https://www.mediafire.com/file/1luvuum7gf4urxt/IndustrialChimneySmokeVDB.zip/file"),
    ("GroundExplosion", "Ground Explosion", 200, 0.661, "https://www.mediafire.com/file/vm64xg0vta64qgl/GroundExplosionVDB.zip/file"),
    ("BuildingImplosion", "Building Implosion", 116, 0.994, "https://www.mediafire.com/file/93aacsn7wo69kza/Building_Implosion_01.rar/file"),
    ("GasolineExplosion", "Gasoline Explosion", 131, 0.751, "https://www.mediafire.com/file/r8dmk4hr8ea0gmm/Gasoline_Explosion_01.rar/file"),
    ("SmokePlumeHiRes", "High-Res Smoke Plume", 167, 2.8, "https://www.mediafire.com/file/v6wkvnn4jxjnv0c/Smoke_Plume_01.rar/file"),
    ("SimpleFire", "Simple Fire", 101, 0.0647, "https://www.mediafire.com/file/j9yvua10nfvhkvu/Fire_01.rar/file"),
    ("DustDevil", "Dust Devil (Tornado)", 101, 0.422, "https://www.mediafire.com/file/wr3wt0szq656f0s/Dust_Devil.rar/file"),
    ("MidairExplosion", "Mid-Air Explosion", 126, 1.14, "https://www.mediafire.com/file/uwmxisgj9xagrdh/Midair_Explosion_01.rar/file"),
]
UA = "Mozilla/5.0 (X11; Linux x86_64) kinema-asset-fetch"
LOG = os.path.join(ROOT, "fetch_jangafx.log")


def log(msg):
    line = time.strftime("%H:%M:%S ") + msg
    print(line, flush=True)
    with open(LOG, "a") as f:
        f.write(line + "\n")


def free_gb():
    return shutil.disk_usage(ROOT).free / 1e9


def direct_link(page_url):
    req = urllib.request.Request(page_url, headers={"User-Agent": UA})
    html = urllib.request.urlopen(req, timeout=60).read().decode("utf-8", "replace")
    m = re.search(r'href="(https://download[0-9]*\.mediafire\.com/[^"]+)"', html)
    if not m:
        m = re.search(r'"(https://download[0-9]*\.mediafire\.com/[^"]+)"', html)
    return m.group(1) if m else None


def main():
    os.makedirs(ROOT, exist_ok=True)
    for key, title, frames, gb, page in SETS:
        dest = os.path.join(ROOT, key)
        if os.path.isdir(dest) and any(os.scandir(dest)):
            log(f"skip {key}: already extracted")
            continue
        need = gb * 2.6 + FLOOR_GB  # archive + extracted copy, then the archive is deleted
        if free_gb() < need:
            log(f"STOP before {key}: {free_gb():.0f} GB free, need {need:.0f} GB to stay above {FLOOR_GB} GB")
            break
        try:
            url = direct_link(page)
        except Exception as e:
            log(f"FAIL {key}: page error {e}")
            continue
        if not url:
            log(f"FAIL {key}: no direct link on the MediaFire page")
            continue
        archive = os.path.join(ROOT, os.path.basename(url.split("?")[0]))
        log(f"get {key} ({gb} GB) -> {archive}")
        r = subprocess.run(["curl", "-L", "--fail", "--retry", "3", "-A", UA, "-s", "-S", "-o", archive, url])
        if r.returncode != 0:
            log(f"FAIL {key}: curl exit {r.returncode}")
            continue
        os.makedirs(dest, exist_ok=True)
        if archive.lower().endswith(".zip"):
            r = subprocess.run(["unzip", "-q", "-o", archive, "-d", dest])
        else:
            # RAR5 needs RARLAB's unrar (freeware, ~/apps/rar/unrar); 7z without the RAR codec fails.
            unrar = os.path.expanduser("~/apps/rar/unrar")
            if os.path.exists(unrar):
                r = subprocess.run([unrar, "x", "-o+", "-inul", archive, dest + "/"])
            else:
                r = subprocess.run(["7z", "x", "-y", f"-o{dest}", archive], stdout=subprocess.DEVNULL)
        if r.returncode != 0:
            log(f"FAIL {key}: extract exit {r.returncode}; archive kept at {archive}")
            continue
        os.remove(archive)
        vdbs = sum(1 for _, _, fs in os.walk(dest) for f in fs if f.lower().endswith(".vdb"))
        with open(os.path.join(ROOT, f"{key}.source.json"), "w") as f:
            json.dump({"title": f"{title} (free VDB set)", "author": "JangaFX (EmberGen)", "spdx": "CC0-1.0",
                       "source_url": page, "page": PAGE, "frames": frames, "vdb_files": vdbs,
                       "tags": ["vdb", "volume", "embergen"], "retrieved": time.strftime("%Y-%m-%d")}, f, indent=1)
        log(f"done {key}: {vdbs} vdb files, {free_gb():.0f} GB free")
    log("finished")


if __name__ == "__main__":
    main()
