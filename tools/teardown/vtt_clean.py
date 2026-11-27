"""Collapse YouTube rolling auto-captions into timestamped lines (one per ~cue, no repeats)."""
import re, sys

src, dst = sys.argv[1], sys.argv[2]
text = open(src, encoding="utf-8").read()
cues = re.findall(r"(\d+:\d+:\d+\.\d+) --> [^\n]+\n(.*?)(?:\n\n|\Z)", text, re.S)
out, seen = [], ""
for ts, body in cues:
    lines = [re.sub(r"<[^>]+>", "", l).strip() for l in body.splitlines()]
    lines = [l for l in lines if l]
    if not lines:
        continue
    last = lines[-1]
    if last == seen or seen.endswith(last):
        continue
    new = last[len(seen):].strip() if last.startswith(seen) and seen else last
    seen = last
    h, m, s = ts.split(":")
    t = int(h) * 3600 + int(m) * 60 + float(s)
    out.append(f"[{int(t // 60):02d}:{t % 60:05.2f}] {new}")
open(dst, "w", encoding="utf-8").write("\n".join(out) + "\n")
print(len(out), "lines")
