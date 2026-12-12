"""Render compositions as frame chunks with N parallel kc processes.

usage (from packages/compose): python -I examples/other-1pct/tools/render_queue.py <workers> <chunk> <comp> [<comp> ...]
Frames land in target/other-1pct/frames/<comp>/frame-NNNNNN.png (absolute frame numbers).
A chunk whose frames all exist already is skipped, so a rerun resumes.
"""
import json, os, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.abspath(os.path.join("..", "..", "target", "other-1pct"))
ENTRY = "examples/other-1pct/film.tsx"


def durations():
    out = subprocess.run(["bun", "bin/kc.ts", "list", ENTRY], capture_output=True, text=True).stdout
    return {c["id"]: c["durationInFrames"] for c in json.loads(out)["compositions"]}


def job(comp, a, b):
    d = os.path.join(ROOT, "frames", comp)
    os.makedirs(d, exist_ok=True)
    if all(os.path.exists(os.path.join(d, f"frame-{i:06d}.png")) for i in range(a, b + 1)):
        return comp, a, b, 0.0, "skip"
    t0 = time.time()
    env = dict(os.environ, KINEMA_GL="gpu")
    tmp = os.path.join(ROOT, "frames", f"_{comp}_{a}")
    p = subprocess.run(["bun", "bin/kc.ts", "render", ENTRY, "--comp", comp, "--frames", f"{a}-{b}", "--out", tmp, "--timeout", "120000"],
                       capture_output=True, text=True, env=env)
    if p.returncode != 0:
        return comp, a, b, time.time() - t0, "FAIL " + p.stderr[-400:]
    for f in os.listdir(tmp):
        if f.startswith("frame-"):
            os.replace(os.path.join(tmp, f), os.path.join(d, f))
    for f in os.listdir(tmp):
        os.remove(os.path.join(tmp, f))
    os.rmdir(tmp)
    return comp, a, b, time.time() - t0, "ok"


def main():
    workers, chunk, comps = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3:]
    dur = durations()
    jobs = []
    for c in comps:
        n = dur[c]
        for a in range(0, n, chunk):
            jobs.append((c, a, min(n, a + chunk) - 1))
    t0 = time.time()
    with ThreadPoolExecutor(workers) as ex:
        for comp, a, b, dt, st in ex.map(lambda j: job(*j), jobs):
            print(f"{time.time() - t0:7.0f}s {comp} {a}-{b} {dt:5.0f}s {st}", flush=True)
    print("done", round(time.time() - t0), "s", flush=True)


if __name__ == "__main__":
    main()
