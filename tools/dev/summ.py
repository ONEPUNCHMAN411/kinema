"""Summarise kin's JSON output for a reader: status, error, the tool log's tail, results and finding
counts, without the bulk. Anything that is not JSON passes through (its last 40 lines)."""
import json
import sys
from collections import Counter

text = sys.stdin.read()
start = text.find("{")
try:
    d = json.loads(text[start:]) if start >= 0 else None
except json.JSONDecodeError:
    d = None
if not isinstance(d, dict):
    print("\n".join(text.strip().splitlines()[-40:]))
    sys.exit(0)

print(f"ok: {d.get('ok')}")
err = d.get("error")
if err:
    print(f"error: {err.get('code')}: {err.get('message')}")
    if err.get("hint"):
        print(f"hint: {err['hint']}")
for k, v in d.items():
    if k in ("ok", "error", "log", "findings", "results") or isinstance(v, (dict, list)):
        continue
    print(f"{k}: {v}")
log = [l for l in d.get("log", []) if "HIPEW" not in l and "cycles  " not in l]
if log:
    print("log:")
    for l in log[-12:]:
        print("  " + l)
if d.get("results"):
    print("results: " + ", ".join(map(str, d["results"])))
f = d.get("findings")
if isinstance(f, list) and f:
    c = Counter((x.get("severity", "?"), x.get("code", "?")) for x in f)
    print("findings: " + ", ".join(f"{code} x{n} ({sev})" for (sev, code), n in sorted(c.items())))
    for x in f:
        if x.get("severity") in ("error", "warning"):
            print(f"  {x.get('severity')}: {x.get('code')}: {x.get('message')}")
