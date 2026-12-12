"""Capture every on-screen demo from the real ctfkit-cli, with short sample paths under C:\\ctf.

usage: python -I tools/make_demos.py            (from examples/other-1pct)

Writes data/demos.json: {key: {tool_id, inputs (the GUI fields as typed), text, remarks, fields, cli, ms,
ok, flags, argv}}. Offline tools are run here. Tools that needed a live target (the local test web server
the demo agent ran on 127.0.0.1:8000, and the public OSINT services) are taken from the agent's captured
stdout in demos/<id>.json, parsed the same way, unedited.
"""
import json, os, re, subprocess, sys, time

sys.path.insert(0, os.path.dirname(__file__))
from run_demo import CLI, dec, parse  # noqa: E402

JWT = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJ1c2VyIjoiZ3Vlc3QiLCJyb2xlIjoidXNlciJ9.bVaFZOeMJOMU17kew-Lva1OzV8GmDp_QZpjbM0gjvdc"
BCRYPT = "$2b$08$7y63hxXe9mwZM4YK17pD0eFNa51Y2HhAX.ORIcLrZTwwUFyABie8W"
EXPORTS = r"C:\Users\user\Downloads\ctfkit\dist\CTFKit-portable\ctfkit-exports"


def agent(name):
    return json.load(open(os.path.join("demos", name + ".json"), encoding="utf-8"))


def argv_of(agent_cmd):
    """Only for the agent's own XOR / RSA hex and number strings: pull the --text value back out."""
    m = re.search(r'--text ("([^"]*)"|(\S+))', agent_cmd)
    return m.group(2) if m.group(2) is not None else m.group(3)


# key: (tool, {gui field: value})  -> run with --text/--file/--opt
SPECS = {
    # Part 1
    "p01-b64": ("enc.base64.decode", {"text": "ZmxhZ3t0cmlhZ2VfZmlyc3R9"}),
    # Part 2: one evidence file, four tools, then the carved zip back through file type identification
    "p02-magic": ("for.magic", {"file": r"C:\ctf\evidence.png"}),
    "p02-strings": ("for.strings", {"file": r"C:\ctf\evidence.png"}),
    "p02-entropy": ("for.entropy", {"file": r"C:\ctf\evidence.png"}),
    "p02-carve": ("for.carve", {"file": r"C:\ctf\evidence.png"}),
    "p02-magic2": ("for.magic", {"file": EXPORTS + r"\carved_01_00000def.zip"}),
    # Part 3 (offline ones)
    "p03-cookie": ("web.cookie.decode", {"text": "eyJ1c2VyIjoiZ3Vlc3QiLCJyb2xlIjoidXNlciIsImlkIjo0Mn0="}),
    "p03-jwt-decode": ("crypto.jwt.decode", {"text": JWT}),
    "p03-jwt-crack": ("crypto.jwt.crack", {"text": JWT, "wordlist": r"C:\ctf\jwt_wordlist.txt"}),
    "p03-jwt-forge-none": ("crypto.jwt.forge", {"text": JWT, "mode": "none", "payload": '{"role":"admin"}'}),
    "p03-jwt-forge-hs": ("crypto.jwt.forge", {"text": JWT, "mode": "hs256", "secret": "secret123", "payload": '{"role":"admin"}'}),
    "p03-sqli": ("web.sqli.probe", {"url": "http://localhost:8000/item?id=1"}),
    # Part 4
    "p04-xor1": ("crypto.xor.single", {"text": None}),
    "p04-xorrep": ("crypto.xor.repeating", {"text": None}),
    "p04-crib": ("crypto.xor.crib", {"text": None, "crib": "flag{"}),
    "p04-vig": ("crypto.vigenere.crack", {"text": None}),
    "p04-sub": ("crypto.substitution.solve", {"text": None}),
    "p04-affine": ("crypto.affine.brute", {"text": "IHHWVCSWFRCPXCQA"}),
    "p04-rail": ("crypto.railfence.brute", {"text": "WECRLTEERDSOEEFEAOCAIVDEN"}),
    "p04-rsa-factor": ("crypto.rsa.factor", {"text": "n=1022117 e=17 c=1006171"}),
    "p04-rsa-small": ("crypto.rsa.small_e", {"text": None}),
    "p04-rsa-phi": ("crypto.rsa.known_phi", {"text": None}),
    "p04-rsa-cm": ("crypto.rsa.common_modulus", {"text": None}),
    "p04-hash-md5": ("crypto.hash.identify", {"text": "5f4dcc3b5aa765d61d8327deb882cf99"}),
    "p04-hash-bcrypt": ("crypto.hash.identify", {"text": BCRYPT}),
    "p04-ecb": ("crypto.aes.ecb.detect", {"text": None}),
    # Part 5
    "p05-png": ("for.png.chunks", {"file": r"C:\ctf\png_text.png"}),
    "p05-jpeg": ("for.jpeg.segments", {"file": r"C:\ctf\after_ffd9.jpg"}),
    "p05-exif": ("for.exif", {"file": r"C:\ctf\gps.jpg"}),
    "p05-lsb": ("st.lsb.auto", {"file": r"C:\ctf\lsb.png"}),
    "p05-bitplane": ("st.bitplane.export", {"file": r"C:\ctf\lsb.png", "channel": "r"}),
    "p05-spectrum": ("st.audio.spectrum", {"file": r"C:\ctf\signal.wav"}),
    "p05-audiolsb": ("st.audio.lsb", {"file": r"C:\ctf\audiolsb.wav"}),
    "p05-pcap": ("for.pcap.summary", {"file": r"C:\ctf\capture.pcap"}),
    "p05-http": ("for.pcap.http", {"file": r"C:\ctf\capture.pcap"}),
    "p05-dns": ("for.pcap.dns", {"file": r"C:\ctf\capture.pcap"}),
    "p05-creds": ("for.pcap.creds", {"file": r"C:\ctf\capture.pcap"}),
    "p05-archive": ("for.archive.list", {"file": r"C:\ctf\secret.zip"}),
    "p05-unzip": ("for.zip.extract", {"file": r"C:\ctf\secret.zip", "password": "dragon"}),
    "p05-flaggrep": ("for.flag.grep", {"file": r"C:\ctf\flagtree\root.txt"}),
    # Part 6
    "p06-info": ("rev.file.info", {"file": r"C:\ctf\vault.exe"}),
    "p06-prot": ("rev.protections", {"file": r"C:\ctf\vault.exe"}),
    "p06-strings": ("rev.strings.interesting", {"file": r"C:\ctf\vault.exe"}),
    "p06-packer": ("rev.packer.detect", {"file": r"C:\ctf\vault.exe"}),
    # Part 7
    "p07-hash": ("crypto.hash.identify", {"text": "e90664c0af74160644d29e4d6147969b"}),
    "p07-dict": ("pw.crack.wordlist", {"text": "e90664c0af74160644d29e4d6147969b"}),
    "p07-mask": ("pw.crack.mask", {"text": "6e07a982f1735f707835bd5d7de7cac4", "mask": "?l?l?l?l?d?d"}),
    "p07-zip": ("pw.zip.crack", {"file": r"C:\ctf\secret.zip", "wordlist": r"C:\ctf\zip_wordlist.txt"}),
    "p07-hashcat": ("pw.hashcat.command", {"text": "e90664c0af74160644d29e4d6147969b"}),
    "p07-hashcat-bcrypt": ("pw.hashcat.command", {"text": BCRYPT}),
    "p07-john": ("pw.john.command", {"text": "e90664c0af74160644d29e4d6147969b"}),
    # Part 8 (offline one)
    "p08-email": ("osint.email.headers", {"file": r"C:\ctf\email.eml"}),
    # Part 9: the chain base64 -> hash identifier -> dictionary attack, and folder mode
    "p09-b64": ("enc.base64.decode", {"text": "NWY0ZGNjM2I1YWE3NjVkNjFkODMyN2RlYjg4MmNmOTk="}),
    "p09-hash": ("crypto.hash.identify", {"text": "5f4dcc3b5aa765d61d8327deb882cf99"}),
    "p09-crack": ("pw.crack.wordlist", {"text": "5f4dcc3b5aa765d61d8327deb882cf99"}),
    "p09-folder": ("for.magic", {"__dir": r"C:\ctf\flagtree", "__recursive": "1"}),
    "p01-magic": ("for.magic", {"file": r"C:\ctf\evidence.png"}),
}
# the long hex / number inputs the agent generated (kept exactly)
FROM_AGENT_TEXT = {
    "p04-xor1": "crypto.xor.single", "p04-xorrep": "crypto.xor.repeating", "p04-crib": "crypto.xor.crib",
    "p04-sub": "crypto.substitution.solve", "p04-rsa-small": "crypto.rsa.small_e", "p04-rsa-phi": "crypto.rsa.known_phi",
    "p04-rsa-cm": "crypto.rsa.common_modulus", "p04-ecb": "crypto.aes.ecb.detect",
}
# live-target runs: the agent's captured stdout, parsed, never re-run
FROM_AGENT_RUN = {
    "p03-dotfiles": ("web.dotfiles", "web.dotfiles", {"url": "http://127.0.0.1:8000"}),
    "p03-robots": ("web.robots", "web.robots", {"url": "http://127.0.0.1:8000"}),
    "p03-dirbrute": ("web.dir.brute", "web.dir.brute", {"url": "http://127.0.0.1:8000", "ext": "php,txt,bak"}),
    "p03-vhost": ("web.vhost.brute", "web.vhost.brute.live", {"url": "http://127.0.0.1:8000", "domain": "target.htb"}),
    "p03-param": ("web.param.brute", "web.param.brute.live", {"url": "http://127.0.0.1:8000/page"}),
    "p03-login": ("web.login.bruteforce", "web.login.bruteforce.live", {"url": "http://127.0.0.1:8000/login", "user": "admin", "fail_text": "Not Found"}),
    "p08-crtsh": ("osint.crtsh", "osint.crtsh", {"text": "example.com"}),
    "p08-wayback": ("osint.wayback", "osint.wayback", {"text": "example.com"}),
    "p08-user": ("osint.username", "osint.username", {"text": "octocat"}),
    "p08-dns": ("osint.dns", "osint.dns", {"text": "example.com"}),
}
VIG_PT = ("It was the best of times, it was the worst of times, it was the age of wisdom, it was the age of foolishness, "
          "it was the epoch of belief, it was the epoch of incredulity, it was the season of light, it was the season of darkness, "
          "it was the spring of hope, it was the winter of despair.")


def vigenere(pt, key):
    out, k = [], 0
    for ch in pt:
        if ch.isalpha():
            out.append(chr((ord(ch.upper()) - 65 + ord(key[k % len(key)]) - 65) % 26 + 65)); k += 1
        else:
            out.append(ch)
    return "".join(out)


def run(tool, fields):
    argv = [CLI, "run", tool]
    for k, v in fields.items():
        if k == "text":
            argv += ["--text", v]
        elif k == "file":
            argv += ["--file", v]
        elif k == "__dir":
            argv += ["--dir", v]
        elif k == "__recursive":
            argv += ["--recursive"]
        else:
            argv += ["--opt", f"{k}={v}"]
    t0 = time.perf_counter()
    p = subprocess.run(argv, capture_output=True, cwd="C:\\ctf")
    ms = round((time.perf_counter() - t0) * 1000)
    out, err = dec(p.stdout), dec(p.stderr)
    m = re.search(r">> flags found: (.*)", err)
    rec = {"tool_id": tool, "inputs": fields, "argv": argv[1:], "exit": p.returncode, "ms": ms, **parse(out),
           "flags": re.findall(r"flag\{[^}]*\}", m.group(1)) if m else []}
    rec["ok"] = p.returncode == 0 and not rec["text"].startswith(("Could not", "Error"))
    return rec


def main():
    out = {}
    for key, (tool, fields) in SPECS.items():
        fields = dict(fields)
        if key in FROM_AGENT_TEXT:
            fields["text"] = argv_of(agent(FROM_AGENT_TEXT[key])["cli_command"])
        if key == "p04-vig":
            fields["text"] = vigenere(VIG_PT, "LEMON")
        out[key] = run(tool, fields)
        print(f"{key:18s} {tool:28s} ok={out[key]['ok']} lines={len(out[key]['text'].splitlines())} flags={out[key]['flags']}")
    for key, (tool, name, fields) in FROM_AGENT_RUN.items():
        a = agent(name)
        rec = {"tool_id": tool, "inputs": fields, "argv": a["cli_command"], "ms": None, **parse(a["stdout"]),
               "flags": re.findall(r"flag\{[^}]*\}", a.get("stdout", "")), "source": f"demos/{name}.json (live run by the demo agent)"}
        rec["ok"] = bool(a.get("ok", True))
        out[key] = rec
        print(f"{key:18s} {tool:28s} (agent capture) lines={len(rec['text'].splitlines())}")
    json.dump(out, open("data/demos.json", "w", encoding="utf-8"), ensure_ascii=True, indent=1)


if __name__ == "__main__":
    main()
