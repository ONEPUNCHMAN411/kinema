# Narration claims vs. what CTFKit actually does

Every item below was checked by running the real CLI
(`C:\Users\user\Downloads\ctfkit\dist\CTFKit-portable\ctfkit-cli.exe`) on sample
inputs I created, and by reading the source in `C:\Users\user\Downloads\ctfkit\src`
and `ui\`. Line references are `file:line`. Demo files named below live in this
`demos\` folder.

---

## A. Claims that are NOT supported, or behave differently than narrated

### 1. RSA Wiener attack — crashes (panics), does not run at all
- **Claim:** "RSA ... Wiener" is a native T1 solver (README:23; `crypto.rsa.wiener`,
  "RSA Wiener attack", `src/tools/crypto.rs:24`). The Guide lists it under
  "Private exponent d looks small" (`ui/app.js:63`).
- **Actual:** The tool panics and produces no result, on a correctly Wiener-vulnerable
  key *and* on the tool's own documented example (`n=90581 e=17993 c=17611`):
  `thread 'main' ... panicked at num-bigint ... subtraction.rs:71:5: Cannot subtract b
  from a because b is larger than a.`
- **Root cause:** `src/tools/crypto.rs:859-861` does unsigned `BigUint` subtraction on
  convergents — `let s = &n - &phi + 1` and `&s*&s - 4*&n`. For most continued-fraction
  convergents `phi > n+1` (or `s*s < 4n`), so the unsigned subtraction underflows and
  panics instead of being skipped. It fails before ever testing the valid convergent.
- **Evidence:** demos `crypto.rsa.wiener.json` (my key, d=418346900333) and
  `crypto.rsa.wiener.example.json` (the built-in example) — both `ok:false`, both the
  same panic. (`selftest` presumably does not exercise it with these values.)

### 2. Vigenère crack — does not recover the key on a normal case
- **Claim:** "Vigenère (+ cracker)" native (README:23); Guide: "Looks like a classical
  cipher" → `crypto.vigenere.crack` (`ui/app.js:54`). Help: "Finds key length by index of
  coincidence, then solves each Caesar column ... Works on 100+ letters"
  (`src/spec_ui.rs:179`).
- **Actual:** On ~260 letters of natural English enciphered with key `LEMON` (5 letters),
  the cracker reports **"Likely key length: 20"** and emits a 20-letter garbage key and
  unreadable "plaintext". It does not find LEMON.
- **Not an input problem:** `crypto.vigenere.decrypt` with key `LEMON` on the *same*
  ciphertext returns the exact plaintext, so the ciphertext is valid — the cracker itself
  fails (mis-estimates key length; no way to override it).
- **Evidence:** demo `crypto.vigenere.crack.json` (`ok:true` but wrong answer).

### 3. Cookie decoder — does NOT "split the header"
- **Claim:** field label "Cookie header", placeholder `session=eyJ…; role=user`, help:
  **"Splits the header, then decodes base64/JWT-shaped values"** (`src/spec_ui.rs:234`).
  Guide: "Have a cookie or JWT?" → `web.cookie.decode` (`ui/app.js:79`).
- **Actual:** Passing a real cookie header (`session=<base64>`) is rejected:
  "not a recognised signed format; paste the raw value only (no cookie name)". It decodes
  only when you strip the name and the `;` and pass the bare value. It never splits a
  `name=value; name2=value2` header.
- **Evidence:** demo `web.cookie.decode.json` (succeeds only on the bare value; note records
  the rejection of the header form).

### 4. `osint.dns` (DNS records) — all lookups fail with HTTP 400
- **Claim:** "DNS records" native; "A, AAAA, MX, TXT, NS records over DNS-over-HTTPS"
  (`src/spec_ui.rs:279`); Guide "Domain → subdomains" → `osint.dns` (`ui/app.js:109`).
- **Actual:** Every record type returns
  `lookup failed (Request failed: https://cloudflare-dns.com/dns-query?name=...&type=A:
  status code 400)`. Network is fine — `osint.crtsh`, `osint.wayback`, `osint.username`
  all succeeded in the same session — so the DoH request itself is malformed (Cloudflare's
  JSON DoH needs `Accept: application/dns-json`, which the tool appears not to send).
- **Evidence:** demo `osint.dns.json` (`ok:true` but 0 records), vs working
  `osint.crtsh.json`, `osint.wayback.json`, `osint.username.json`.

### 5. `rev.pe.imports` — not a real import table; string scan, false hit
- **Claim:** "PE imports" native (README:27); help: **"PE import table per DLL. A binary
  importing both recv and VirtualAlloc ..."** (`src/spec_ui.rs:222`).
- **Actual:** It does not parse the PE import directory / IAT per DLL. It does a substring
  scan of the import region (`src/tools/reversing.rs:321`, literally
  "Suspicious API names present (string scan of the import area)") and on a genuine PE
  (`ctfkit-cli.exe`, which imports hundreds of Win32 functions) it printed a single bogus
  hit, **"re-send"**, and listed no DLLs. It does not deliver "the PE import table per DLL".
- **Evidence:** demo `rev.pe.imports.json`.

### 6. `web.login.bruteforce` — false-positive success detection
- **Claim:** "Login form brute force" (T2); success/failure markers decide a hit
  (`src/spec_ui.rs:251-259`).
- **Actual:** Against a plain static server (no login form) that answers POST with
  `501 Unsupported method`, it reported **"FOUND: admin / password  status: 501"** on the
  first guess — a false positive, because the 501 body didn't contain the failure marker.
  It does run, but its hit logic treats "marker absent" as success without checking the
  status is a plausible login response.
- **Evidence:** demo `web.login.bruteforce.live.json`. (With no server reachable it instead
  errors with a connection-refused message — it genuinely needs a live target, matching the
  T2 caveat.)

---

## B. Claims that ARE supported (checked, no discrepancy) — for the narration

- **Content-discovery "extensions" option (gobuster -x):** real. `web.dir.brute` has an
  `ext` field (`src/spec_ui.rs:240`); run with `ext=php,txt,bak` it reported
  "Probing 232 candidates ... (extensions: php,txt,bak)". Demo `web.dir.brute.json`.
- **LSB auto-scan ranking:** real. `st.lsb.auto` scans 40 channel/bit/order combinations and
  ranks by printable score, best first; recovered `flag{lsb_hidden_msg}` as the top
  candidate. Demo `st.lsb.auto.json`.
- **Flag-grep recursion:** real. `for.flag.grep` with a folder recurses subdirectories and
  reports file + the matched flag; found the nested flags under `a/`, `b/`, `c/`. Demo
  `for.flag.grep.json`. (As documented, the folder-mode checkbox is hidden for it and
  `for.git.scan` because they already recurse — `QUICKSTART.md:63-64`, `ui/app.js:251-258`.)
- **Mask-attack syntax:** real. `pw.crack.mask` uses `?l ?u ?d ?s ?a` plus literals
  (`src/spec_ui.rs:204`); `?l?l?l?l?d?d` cracked md5("abcd42"). Demo `pw.crack.mask.json`.
  (Caveat: a 6× lowercase mask `?l?l?l?l?l?l` is refused as "too large (308915776)"; see
  `pw.zip.crack` note below.)
- **"Send to…" control:** real. `<select id="chain-select">` above the console
  (`ui/index.html:87`), populated with every non-T3 tool grouped by category
  (`populateChainSelect`, `ui/app.js:545`); `chainSend` pastes the current output into the
  target's text area (`ui/app.js:562`). Behaviour reproduced in `chain.base64_to_crack.json`.
- **"Run on a whole folder" + Recursive:** real. Checkbox + path + Recursive
  (`ui/index.html:71-80`), shown only for file-input, non-T3 tools
  (`setupFolderMode`, `ui/app.js:251-258`); CLI `--dir ... --recursive` drives the same
  engine. Demos `folder.for.magic.json`, `folder.rev.strings.json`.
- **Case log with editable notes:** real. `renderCaseLog` adds a manual-entry input and an
  editable `what did this find?` note per auto-logged run (`ui/app.js:581-627`,
  `updateCaseEntry`). (UI-only; not exercisable from the CLI.)
- **Drop-file → File type identification:** real. The drag-drop handler sets the file and,
  if no tool is selected, calls `selectTool("for.magic")` (`ui/app.js:746-753`).
- **Guided-tier tools print exact commands:** real. `run guided.<id>` prints the playbook;
  captured commands for ghidra, wireshark, tshark, sqlmap, hashcat (GPU), john, binwalk,
  steghide, stegseek, volatility, radare2, upx, ffuf, hydra — see `guided.*.json`. These
  exit non-zero and run nothing natively, exactly as the "T3 never pretends it ran
  something" claim states (README:41).

---

## C. Minor notes (not false, but worth knowing)

- **`pw.zip.crack` mask size cap:** a pure `?l{6}` mask is refused ("Mask is too large
  (308915776). Narrow it."). The dictionary path works — it found `dragon` from a wordlist.
  Demo `pw.zip.crack.json`.
- **`for.carve` output location:** carved files are written next to the exe under
  `...\CTFKit-portable\ctfkit-exports\`, not into this `demos\` folder (matches README:14).
  Demo `for.carve.json`; `for.magic.carved.json` re-identifies the carved zip.
- **No ELF / no UPX binary on this host:** reversing demos use a real Windows PE
  (`ctfkit-cli.exe`). `where upx` is empty, so no packed sample was available to exercise
  `rev.packer.detect` against a true positive; `guided.upx` playbook is captured instead.
- **`rev.packer.detect` / `rev.protections`:** run cleanly on the PE and print the section
  table + entropy; no false alarm observed (unlike `rev.pe.imports`).

---

### Tools the narration might name that DO exist (sanity check)
All tools referenced in the demo brief resolve to real registry ids (see `catalog.json`,
263 tools). No referenced tool was found missing. The defects above are behavioural, not
missing-tool, except that `crypto.rsa.wiener` is effectively non-functional (crashes).
