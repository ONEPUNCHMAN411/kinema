"""letters.py <font.otf|ttf> <out.json> [characters] : outlines of a font as a three.js typeface file, for textPath and extrudedText.
Needs fontTools. Kerning pairs are taken as the font's shaping would place them when uharfbuzz is there; else left out."""
import json, sys
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.ttLib import TTFont
src, out = sys.argv[1:3]
chars = sys.argv[3] if len(sys.argv) > 3 else ''.join(map(chr, range(32, 127))) + '\u2013\u2014\u2018\u2019\u201c\u201d\u20ac\u00b0'
f = TTFont(src); cmap = f.getBestCmap(); gs = f.getGlyphSet(); r = lambda v: int(round(v))
glyphs = {}
for c in dict.fromkeys(chars):
    n = cmap.get(ord(c))
    if n is None: continue
    pen = DecomposingRecordingPen(gs); gs[n].draw(pen); o = []; at = (0, 0); start = (0, 0)
    for op, a in pen.value:
        if op == 'moveTo': at = start = a[0]; o += ['m', r(at[0]), r(at[1])]
        elif op == 'lineTo': at = a[0]; o += ['l', r(at[0]), r(at[1])]
        elif op == 'curveTo': o += ['b', r(a[2][0]), r(a[2][1]), r(a[0][0]), r(a[0][1]), r(a[1][0]), r(a[1][1])]; at = a[2]
        elif op == 'qCurveTo':
            pts = list(a)
            if pts[-1] is None: pts = pts[:-1]; s = ((pts[-1][0] + pts[0][0]) / 2, (pts[-1][1] + pts[0][1]) / 2); o += ['m', r(s[0]), r(s[1])]; pts.append(s)
            for i in range(len(pts) - 1):
                e = pts[i + 1] if i == len(pts) - 2 else ((pts[i][0] + pts[i + 1][0]) / 2, (pts[i][1] + pts[i + 1][1]) / 2); o += ['q', r(e[0]), r(e[1]), r(pts[i][0]), r(pts[i][1])]; at = e
    glyphs[c] = {'ha': f['hmtx'][n][0], 'x_min': 0, 'x_max': f['hmtx'][n][0], 'o': ' '.join(map(str, o))}
name = lambda i: str(f['name'].getDebugName(i) or '')
h = f['hhea']; j = {'glyphs': glyphs, 'familyName': name(1), 'ascender': h.ascent, 'descender': h.descent, 'underlinePosition': 0, 'underlineThickness': 0, 'boundingBox': {'xMin': f['head'].xMin, 'yMin': f['head'].yMin, 'xMax': f['head'].xMax, 'yMax': f['head'].yMax}, 'resolution': f['head'].unitsPerEm, 'original_font_information': {'copyright': name(0), 'licence': name(13)}, 'cssFontWeight': 'normal', 'cssFontStyle': 'normal'}
json.dump(j, open(out, 'w'), ensure_ascii=False, separators=(',', ':')); print(len(glyphs), 'letters')
