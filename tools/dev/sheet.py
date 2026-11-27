"""One labelled contact sheet from several images, so a review is one image read, not many.

  python tools/dev/sheet.py out.jpg [--cols 3] [--width 640] a.png b.png ...

Each tile keeps its aspect ratio inside a fixed-width cell and carries its file name.
"""
import os
import sys

from PIL import Image, ImageDraw

args = sys.argv[1:]
cols, width = 3, 640
out = args.pop(0)
files = []
while args:
    a = args.pop(0)
    if a == "--cols":
        cols = int(args.pop(0))
    elif a == "--width":
        width = int(args.pop(0))
    else:
        files.append(a)
if not files:
    raise SystemExit("usage: sheet.py out.jpg [--cols 3] [--width 640] images...")
tiles = []
for f in files:
    im = Image.open(f).convert("RGB")
    im = im.resize((width, max(1, round(im.height * width / im.width))))
    tiles.append((os.path.basename(f), im))
cols = min(cols, len(tiles))
rows = (len(tiles) + cols - 1) // cols
cell_h = max(t[1].height for t in tiles) + 22
sheet = Image.new("RGB", (cols * width, rows * cell_h), (40, 40, 44))
d = ImageDraw.Draw(sheet)
for i, (name, im) in enumerate(tiles):
    x, y = (i % cols) * width, (i // cols) * cell_h
    sheet.paste(im, (x, y + 22))
    d.text((x + 6, y + 5), name, fill=(235, 235, 235))
sheet.save(out, quality=85)
print(f"{out}: {len(tiles)} images, {sheet.width}x{sheet.height}")
