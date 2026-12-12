"""Join the narration text to its word timings and write data/sentences.json.

Each Part gets: words [{t (token as written), s, e}] and clauses [{i, s, e, w0, w1, text, end}] where a
clause ends at . ? ! ; : or a paragraph break ("end" says which). Gaps for demo beats are inserted only
at clause ends, in the silence between two words, so the narration stays verbatim and unbroken.
"""
import json, re, sys

nar = json.load(open("narration.json", encoding="utf-8"))
out = {}
for sc in nar["scenes"]:
    pid = sc["id"]
    timing = json.load(open(f"data/timing/{pid}.json", encoding="utf-8"))
    paras = sc["narration"].split("\n\n")
    toks = []
    for pi, para in enumerate(paras):
        ts = [t for t in para.split() if re.search(r"[0-9A-Za-zÀ-ɏ]", t)]
        for k, t in enumerate(ts):
            toks.append((t, pi, k == len(ts) - 1))
    if len(toks) != len(timing):
        sys.exit(f"{pid}: {len(toks)} tokens vs {len(timing)} timed words")
    words = [{"t": t, "s": w["start"], "e": w["end"]} for (t, _, _), w in zip(toks, timing)]
    clauses, w0 = [], 0
    for i, (t, pi, last) in enumerate(toks):
        end = None
        if last:
            end = "para"
        elif re.search(r"[.?!][’”'\")]*$", t):
            end = "sentence"
        elif re.search(r"[;:]$", t):
            end = "clause"
        if end or i == len(toks) - 1:
            clauses.append({"i": len(clauses), "s": words[w0]["s"], "e": words[i]["e"], "w0": w0, "w1": i,
                            "end": end or "para", "text": " ".join(x[0] for x in toks[w0:i + 1])})
            w0 = i + 1
    out[pid] = {"words": words, "clauses": clauses, "duration": timing[-1]["end"]}

json.dump(out, open("data/sentences.json", "w", encoding="utf-8"), ensure_ascii=True, indent=0)
for pid, d in out.items():
    print(f"== {pid}  {d['duration']:.1f}s  {len(d['clauses'])} clauses")
    for c in d["clauses"]:
        print(f"  [{c['i']:2d}] {c['s']:6.1f}-{c['e']:6.1f} {c['end'][:4]} | {c['text'][:150]}")
