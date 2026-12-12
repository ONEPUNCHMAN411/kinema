"""Run one real CTFKit CLI command and store its output, parsed the way the GUI shows it.

usage: python -I run_demo.py <out.json> <tool-id> [cli args...]
       python -I run_demo.py <out.json> <tool-id> --stdin-file <path> [cli args...]

The CLI prints out.text, then "-- what this means --" (remarks), "-- fields in this output --"
(fields: "label = value" then an indented meaning) and "-- same command --" (the CLI line). The GUI
puts out.text in the console and the remarks and fields in the result block under it, so the film
shows exactly these pieces. Nothing is edited: raw stdout is kept alongside the parse.
"""
import json, re, subprocess, sys, time

CLI = r"C:\Users\user\Downloads\ctfkit\dist\CTFKit-portable\ctfkit-cli.exe"


def dec(b: bytes) -> str:
    try:
        return b.decode("utf-8")
    except UnicodeDecodeError:
        return b.decode("cp1252", "replace")


def parse(stdout: str) -> dict:
    sections = {"text": [], "remarks": [], "fields": [], "cli": []}
    cur = "text"
    for line in stdout.splitlines():
        s = line.strip()
        if s == "-- what this means --":
            cur = "remarks"; continue
        if s == "-- fields in this output --":
            cur = "fields"; continue
        if s == "-- same command --":
            cur = "cli"; continue
        sections[cur].append(line)
    text = "\n".join(sections["text"]).rstrip("\n")
    remarks = [l.strip()[2:] for l in sections["remarks"] if l.strip().startswith("* ")]
    fields = []
    for l in sections["fields"]:
        if l.startswith("  ") and not l.startswith("      ") and " = " in l:
            k, v = l.strip().split(" = ", 1)
            fields.append({"label": k, "value": v, "meaning": ""})
        elif l.startswith("      ") and fields:
            fields[-1]["meaning"] = (fields[-1]["meaning"] + " " + l.strip()).strip()
    cli = " ".join(l.strip() for l in sections["cli"] if l.strip())
    return {"text": text, "remarks": remarks, "fields": fields, "cli": cli}


def main() -> None:
    out, tool, args = sys.argv[1], sys.argv[2], sys.argv[3:]
    stdin = None
    if args[:1] == ["--stdin-file"]:
        stdin = open(args[1], "rb").read(); args = args[2:]
    cmd = [CLI, "run", tool, *args]
    t0 = time.perf_counter()
    p = subprocess.run(cmd, input=stdin, capture_output=True, cwd=r"C:\ctf")
    ms = round((time.perf_counter() - t0) * 1000)
    stdout, stderr = dec(p.stdout), dec(p.stderr)
    rec = {"tool_id": tool, "argv": cmd[1:], "exit": p.returncode, "stdout": stdout, "stderr": stderr, **parse(stdout)}
    rec["ms"] = ms  # wall time of the CLI process; the GUI's status line shows its own run time
    rec["ok"] = not rec["text"].startswith(("Could not", "Error", "error")) and p.returncode == 0
    m = re.search(r">> flags found: (.*)", stderr)
    rec["flags"] = re.findall(r"flag\{[^}]*\}", m.group(1)) if m else []
    json.dump(rec, open(out, "w", encoding="utf-8"), ensure_ascii=True, indent=1)
    print(out, tool, "exit", p.returncode, "lines", len(rec["text"].splitlines()))


if __name__ == "__main__":
    main()
