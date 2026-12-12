"""Build tools.json: every CTFKit tool (from `list` via catalog.json) plus, for the tools the film opens,
the text the GUI's tool pane shows (title, what, when, reads, inputs), parsed from `ctfkit-cli show <id>`.

usage: python -I show_tools.py <catalog.json> <out tools.json> <id> [<id> ...]
"""
import json, subprocess, sys

CLI = r"C:\Users\user\Downloads\ctfkit\dist\CTFKit-portable\ctfkit-cli.exe"


def show(tid: str) -> dict:
    out = subprocess.run([CLI, "show", tid], capture_output=True).stdout.decode("utf-8", "replace")
    lines = out.splitlines()
    rec = {"title": lines[0].strip(), "what": "", "when": "", "hint": "", "reads": "", "inputs": []}
    sec = None
    buf = {"what": [], "when": [], "hint": [], "reads": [], "inputs": []}
    for l in lines[2:]:
        s = l.strip()
        if s == "What it does:": sec = "what"; continue
        if s == "Use when:": sec = "when"; continue
        if s == "Input:": sec = "hint"; continue
        if s == "Example:": sec = "example"; continue
        if s == "Inputs:": sec = "inputs"; continue
        if s == "How to read this": sec = "reads"; continue
        if s.startswith("Playbook"): sec = "steps"; continue
        if sec in buf:
            buf[sec].append(l)
    for k in ("what", "when", "hint"):
        rec[k] = " ".join(x.strip() for x in buf[k] if x.strip())
    rec["reads"] = "\n".join(x for x in buf["reads"]).strip()
    # inputs: "  key   Label  (kind)" then indented help lines
    for l in buf["inputs"]:
        if not l.strip():
            continue
        if l.startswith("  ") and not l.startswith("        ") and "(" in l and l.rstrip().endswith(")"):
            body = l.strip()
            kind = body[body.rindex("(") + 1:-1]
            head = body[:body.rindex("(")].rstrip()
            parts = head.split(None, 1)
            rec["inputs"].append({"key": parts[0], "label": parts[1].strip() if len(parts) > 1 else parts[0], "kind": kind, "help": ""})
        elif rec["inputs"]:
            rec["inputs"][-1]["help"] = (rec["inputs"][-1]["help"] + " " + l.strip()).strip()
    return rec


def main() -> None:
    cat = json.load(open(sys.argv[1], encoding="utf-8"))
    out = sys.argv[2]
    want = set(sys.argv[3:])
    tools = []
    for c in cat["categories"]:
        for t in c["tools"]:
            rec = {"id": t["id"], "title": t["title"], "category": t["category"], "tier": t["tier"],
                   "inputs": t.get("inputs", []), "example": t.get("example")}
            if t["id"] in want:
                s = show(t["id"])
                rec.update({k: s[k] for k in ("what", "when", "hint", "reads")})
                if not rec["inputs"]:
                    rec["inputs"] = s["inputs"]
            tools.append(rec)
    json.dump({"rail_order": cat["rail_order"], "tools": tools}, open(out, "w", encoding="utf-8"), ensure_ascii=True, indent=1)
    print("tools", len(tools), "detailed", len(want))


if __name__ == "__main__":
    main()
