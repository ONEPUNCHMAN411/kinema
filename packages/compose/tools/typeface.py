"""Convert a TrueType/OpenType font (static or variable) into a three.js typeface JSON.

three.js extrudes type from a "typeface" file: per-glyph outlines as a command string, an advance,
and the font's metrics. This writes one from a real font, with three things the stock converters
leave out:

  * Variable fonts are instanced first (fontTools.varLib.instancer), so a display weight such as
    Inter 680 at opsz 32 is a real drawn instance, not the default master.
  * Overlapping contours (normal in variable fonts) are removed with skia-pathops; without that the
    triangulator treats an overlap as a hole and letters show bites.
  * Pair kerning from GPOS 'kern' (format 1 and class-based format 2) is written as `kern`, a map of
    "<left><right>" -> advance adjustment in font units. three's own FontLoader ignores it;
    @kinema/compose/three `layoutText` / `extrudedText` apply it.

Output follows three's Font format: `m x y`, `l x y`, `q x y cx cy` (endpoint first), `b x y c1x c1y
c2x c2y`, coordinates in font units with y up, `resolution` = units per em.

    python -I tools/typeface.py <font.ttf> <out.json> [--wght 680] [--opsz 32] [--chars "..."]

The default character set is printable ASCII plus a few typographic marks ("’“”–—·…").
"""

import argparse
import json
import sys

from fontTools.pens.basePen import BasePen
from fontTools.ttLib import TTFont

DEFAULT_CHARS = "".join(chr(c) for c in range(0x20, 0x7F)) + "’“”–—·…"


def fmt(v):
    """Font-unit coordinate, rounded to 0.01 and written without a trailing '.0'."""
    r = round(float(v), 2)
    return str(int(r)) if r == int(r) else repr(r)


class TypefacePen(BasePen):
    """Records a glyph as three.js typeface commands. Quadratic splines are split by BasePen."""

    def __init__(self, glyphset):
        super().__init__(glyphset)
        self.cmds = []

    def _moveTo(self, p):
        self.cmds += ["m", fmt(p[0]), fmt(p[1])]

    def _lineTo(self, p):
        self.cmds += ["l", fmt(p[0]), fmt(p[1])]

    def _qCurveToOne(self, p1, p2):
        self.cmds += ["q", fmt(p2[0]), fmt(p2[1]), fmt(p1[0]), fmt(p1[1])]

    def _curveToOne(self, p1, p2, p3):
        self.cmds += ["b", fmt(p3[0]), fmt(p3[1]), fmt(p1[0]), fmt(p1[1]), fmt(p2[0]), fmt(p2[1])]

    def _closePath(self):
        # three's ShapePath closes subpaths itself on the next moveTo; an explicit 'z' is not parsed.
        pass


def instance(font, wght, opsz):
    if "fvar" not in font:
        return font
    from fontTools.varLib import instancer

    axes = {a.axisTag: a for a in font["fvar"].axes}
    loc = {}
    if "wght" in axes:
        loc["wght"] = max(axes["wght"].minValue, min(axes["wght"].maxValue, wght))
    if "opsz" in axes:
        loc["opsz"] = max(axes["opsz"].minValue, min(axes["opsz"].maxValue, opsz))
    for tag, a in axes.items():
        loc.setdefault(tag, a.defaultValue)
    return instancer.instantiateVariableFont(font, loc, overlap=instancer.OverlapMode.REMOVE)


def remove_overlaps(font):
    try:
        from fontTools.ttLib.removeOverlaps import removeOverlaps
    except ImportError:  # pragma: no cover
        return False
    try:
        removeOverlaps(font)
        return True
    except Exception as e:  # skia-pathops missing or a glyph it cannot handle
        print(f"typeface: overlaps kept ({e})", file=sys.stderr)
        return False


def _value_x(v):
    if v is None:
        return 0
    return getattr(v, "XAdvance", 0) or 0


def pair_kerning(font, names):
    """Return {(left, right): xadvance} for glyph names in `names` from GPOS 'kern'."""
    if "GPOS" not in font:
        return {}
    gpos = font["GPOS"].table
    if gpos.FeatureList is None or gpos.LookupList is None:
        return {}
    lookups = set()
    for rec in gpos.FeatureList.FeatureRecord:
        if rec.FeatureTag == "kern":
            lookups.update(rec.Feature.LookupListIndex)
    subtables = []
    for li in sorted(lookups):
        lk = gpos.LookupList.Lookup[li]
        for st in lk.SubTable:
            if lk.LookupType == 9:
                st = st.ExtSubTable
            if getattr(st, "LookupType", 2) == 2 or st.__class__.__name__ == "PairPos":
                subtables.append(st)
    wanted = set(names)
    out = {}
    # Per lookup, the first subtable that covers the left glyph decides (format 1 falls through when
    # it has no record for the right glyph, as the OpenType spec says).
    for st in subtables:
        cov = st.Coverage.glyphs
        if st.Format == 1:
            for i, left in enumerate(cov):
                if left not in wanted:
                    continue
                for rec in st.PairSet[i].PairValueRecord:
                    if rec.SecondGlyph in wanted and (left, rec.SecondGlyph) not in out:
                        x = _value_x(rec.Value1)
                        if x:
                            out[(left, rec.SecondGlyph)] = x
        elif st.Format == 2:
            c1 = st.ClassDef1.classDefs if st.ClassDef1 else {}
            c2 = st.ClassDef2.classDefs if st.ClassDef2 else {}
            covset = set(cov)
            for left in wanted & covset:
                row = st.Class1Record[c1.get(left, 0)].Class2Record
                for right in wanted:
                    if (left, right) in out:
                        continue
                    x = _value_x(row[c2.get(right, 0)].Value1)
                    if x:
                        out[(left, right)] = x
    return out


def convert(path, wght=400, opsz=32, chars=DEFAULT_CHARS):
    font = TTFont(path)
    variable = "fvar" in font
    font = instance(font, wght, opsz)
    if not variable:
        remove_overlaps(font)
    cmap = font.getBestCmap()
    glyphset = font.getGlyphSet()
    hmtx = font["hmtx"]
    upem = font["head"].unitsPerEm
    glyphs = {}
    names = {}
    for ch in chars:
        name = cmap.get(ord(ch))
        if name is None:
            continue
        pen = TypefacePen(glyphset)
        glyphset[name].draw(pen)
        adv = hmtx[name][0]
        g = {"ha": adv, "o": " ".join(pen.cmds)}
        # Bounds from the recorded points (every command's coordinate pairs).
        pts = []
        toks = pen.cmds
        i = 0
        while i < len(toks):
            c = toks[i]
            n = {"m": 2, "l": 2, "q": 4, "b": 6}[c]
            vals = [float(v) for v in toks[i + 1 : i + 1 + n]]
            pts += list(zip(vals[0::2], vals[1::2]))
            i += 1 + n
        if pts:
            g["x_min"] = round(min(p[0] for p in pts), 2)
            g["x_max"] = round(max(p[0] for p in pts), 2)
            g["y_min"] = round(min(p[1] for p in pts), 2)
            g["y_max"] = round(max(p[1] for p in pts), 2)
        else:
            g["x_min"] = 0
            g["x_max"] = adv
        glyphs[ch] = g
        names[name] = ch
    kern = {}
    for (a, b), x in pair_kerning(font, list(names)).items():
        kern[names[a] + names[b]] = x
    head = font["head"]
    hhea = font["hhea"]
    post = font["post"]
    family = font["name"].getDebugName(1) or "font"
    return {
        "glyphs": glyphs,
        "kern": kern,
        "familyName": family,
        "ascender": hhea.ascent,
        "descender": hhea.descent,
        "capHeight": getattr(font.get("OS/2"), "sCapHeight", None) or round(upem * 0.7),
        "xHeight": getattr(font.get("OS/2"), "sxHeight", None) or round(upem * 0.5),
        "underlinePosition": post.underlinePosition,
        "underlineThickness": post.underlineThickness,
        "boundingBox": {"xMin": head.xMin, "yMin": head.yMin, "xMax": head.xMax, "yMax": head.yMax},
        "resolution": upem,
        "cssFontWeight": "bold" if wght >= 600 else "normal",
        "cssFontStyle": "normal",
        "original_font_information": {"source": str(path), "wght": wght, "opsz": opsz, "variable": variable},
    }


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("font")
    ap.add_argument("out")
    ap.add_argument("--wght", type=float, default=400)
    ap.add_argument("--opsz", type=float, default=32)
    ap.add_argument("--chars", default=DEFAULT_CHARS)
    a = ap.parse_args(argv)
    data = convert(a.font, a.wght, a.opsz, a.chars)
    with open(a.out, "w", encoding="utf-8") as f:
        json.dump(data, f, separators=(",", ":"), ensure_ascii=False)
    print(json.dumps({"ok": True, "out": a.out, "glyphs": len(data["glyphs"]), "kern_pairs": len(data["kern"]),
                      "family": data["familyName"], "resolution": data["resolution"], "wght": a.wght, "opsz": a.opsz}))


if __name__ == "__main__":
    main()
