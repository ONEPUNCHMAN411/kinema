#!/usr/bin/env python
"""Put the mastered mix on the timeline as one layer.

The document's own audio layers are not limited, so a literal layer mix of library sound sits at
-28 LUFS with its hits pinned to the peak. The mix is therefore mastered first
(`kin audio master --sheet cue_v4.py`, -14 LUFS, -1.5 dBTP) and the film plays that one file,
which is also what a release would deliver. `sheet-v4.json` stays beside it as the record of where
each sound inside the mix sits.

Two consequences worth knowing: CUE-SILENT has nothing to read, because the mix starts once at
0 s rather than at each cut — that is a warning, and the reason it is a false positive here — and
audio edits mean re-mastering, not moving a layer.

    python attach_master.py <project_dir> <asset-id> > <ops.json>
"""
import json
import sys


def main(project, asset, film_s=27.2):
    doc = json.load(open(f"{project}/doc.json", encoding="utf-8"))
    ops = [{"op": "delete-layer", "comp": "main", "layer": l["id"],
            "reason": "the film plays one mastered mix"} for l in doc["comps"]["main"]["layers"] if l["kind"] == "audio"]
    ops.append({"op": "insert-layer", "comp": "main", "layer": {
        "id": "mix", "kind": "audio", "start": 0.0, "duration": film_s,
        "transform": {}, "opacity": 1.0, "blend": "normal", "source": asset,
        "audio": {"role": "bed", "cue": "bed", "offset": 0.0, "gain_db": 0.0}},
        "reason": "the mastered mix: -14 LUFS, -1.5 dBTP, its cues recorded in sheet-v4.json"})
    print(json.dumps(ops, indent=1))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else "mix-master")
