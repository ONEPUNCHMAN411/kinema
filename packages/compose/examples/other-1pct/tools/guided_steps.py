"""Add each guided (T3) tool's playbook ("steps", shown under Playbook in the GUI's Help drawer) to
data/tools.json, read from CTFKit's own src/tools/guided.rs. `ctfkit-cli show` does not print them."""
import json, re

src = open(r"C:\Users\user\Downloads\ctfkit\src\tools\guided.rs", encoding="utf-8").read()
STR = r'"((?:[^"\\]|\\.)*)"'
pat = re.compile(r'g\(\s*' + r',\s*'.join([STR] * 5) + r'\s*\)', re.S)
steps = {}
for m in pat.finditer(src):
    raw = m.group(5)
    steps[m.group(1)] = raw.replace('\\n', '\n').replace('\\"', '"').replace('\\\\', '\\')
d = json.load(open("data/tools.json", encoding="utf-8"))
n = 0
for t in d["tools"]:
    if t["id"] in steps:
        t["steps"] = steps[t["id"]]
        n += 1
json.dump(d, open("data/tools.json", "w", encoding="utf-8"), ensure_ascii=True, indent=1)
print("steps for", n, "of", sum(1 for t in d["tools"] if t["tier"] == 3), "guided tools")
