# Demo Index

Generated from the real CTFKit CLI (`dist/CTFKit-portable/ctfkit-cli.exe`). Each `<id>.json` has the exact command, UI-equivalent inputs, and exact stdout.
`not-ok` = the CLI returned a non-zero exit; for T3 guided tools this is normal (they only print a playbook). See notes in each file and claims.md for the genuine bugs.

| demo file | status | first output line |
|---|---|---|
| chain.base64_to_crack.json | CHAIN | 3-step chain base64->hash.identify->pw.crack.wordlist; decoded=5f4dcc3b5aa765d61d8327deb882cf99, final=FOUND password |
| crypto.aes.ecb.detect.json | OK | 3 blocks of 16 bytes |
| crypto.affine.brute.json | OK | Top affine candidates: |
| crypto.hash.identify.bcrypt.json | OK | Input length: 60 |
| crypto.hash.identify.md5.json | OK | Input length: 32 |
| crypto.hash.identify.p7.json | OK | Input length: 32 |
| crypto.jwt.crack.json | OK | FOUND secret: secret123 |
| crypto.jwt.decode.json | OK | HEADER |
| crypto.jwt.forge.hs256.json | OK | eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJyb2xlIjoiYWRtaW4iLCJ1c2VyIjoiZ3Vlc3QifQ.D0bgcLJI7L |
| crypto.jwt.forge.none.json | OK | eyJhbGciOiJub25lIiwidHlwIjoiSldUIn0.eyJyb2xlIjoiYWRtaW4iLCJ1c2VyIjoiZ3Vlc3QifQ. |
| crypto.railfence.brute.json | OK | Rail fence candidates: |
| crypto.rsa.common_modulus.json | OK | m = 136143999223202339666755145905642366077 |
| crypto.rsa.factor.json | OK | p = 1009 |
| crypto.rsa.known_phi.json | OK | p = 15750464385269855119 |
| crypto.rsa.small_e.json | OK | integer 3-th root of c: 7380380986433155965 |
| crypto.rsa.wiener.example.json | not-ok | thread 'main' (67888) panicked at C:\Users\user\.cargo\registry\src\index.crates.io-1949c |
| crypto.rsa.wiener.json | not-ok | thread 'main' (32008) panicked at C:\Users\user\.cargo\registry\src\index.crates.io-1949c |
| crypto.substitution.solve.json | OK | Best substitution guess (score 1681): |
| crypto.vigenere.crack.json | OK | Likely key length: 20 (index of coincidence 0.085) |
| crypto.xor.crib.json | OK | Crib drag with "flag{": |
| crypto.xor.repeating.json | OK | Repeating-key XOR candidates: |
| crypto.xor.single.json | OK | Top single-byte XOR keys: |
| folder.for.magic.json | OK | Running for.magic on 4 file(s) in C:\Users\user\Downloads\projects\kinema\packages\com |
| folder.rev.strings.json | OK | Running rev.strings.interesting on 4 file(s) in C:\Users\user\Downloads\projects\kinem |
| for.archive.list.json | OK | ZIP with 1 entries: |
| for.carve.json | OK | Carved files: |
| for.entropy.json | OK | Whole file: 4.98 bits/byte over 327 bytes |
| for.exif.json | OK | EXIF tags: |
| for.flag.grep.json | OK | Searching 4 files under C:\Users\user\Downloads\projects\kinema\packages\compose\examp |
| for.jpeg.segments.json | OK | JPEG segments: |
| for.magic.carved.json | OK | Signature match: ZIP archive |
| for.magic.json | OK | Signature match: PNG image |
| for.pcap.creds.json | OK | Credential-shaped strings in payloads: |
| for.pcap.dns.json | OK | DNS queries and answers: |
| for.pcap.http.json | OK | HTTP traffic: |
| for.pcap.summary.json | OK | Packets: 4 |
| for.png.chunks.json | OK | PNG chunks: |
| for.strings.json | OK | ASCII strings (min 4): |
| for.zip.extract.json | OK | Extracting to C:\Users\user\Downloads\ctfkit\dist\CTFKit-portable\ctfkit-exports |
| guided.binwalk.json | not-ok | binwalk extraction is a guided tool in this build. |
| guided.ffuf.json | not-ok | ffuf (advanced) is a guided tool in this build. |
| guided.ghidra.json | not-ok | Ghidra decompiler is a guided tool in this build. |
| guided.hashcat.gpu.json | not-ok | hashcat on GPU is a guided tool in this build. |
| guided.hydra.json | not-ok | hydra (SSH/FTP online guessing) is a guided tool in this build. |
| guided.john.json | not-ok | John the Ripper is a guided tool in this build. |
| guided.radare2.json | not-ok | radare2 / rizin is a guided tool in this build. |
| guided.sqlmap.json | not-ok | sqlmap is a guided tool in this build. |
| guided.steghide.json | not-ok | steghide extract / crack is a guided tool in this build. |
| guided.stegseek.json | not-ok | stegseek is a guided tool in this build. |
| guided.tshark.json | not-ok | tshark deep packet work is a guided tool in this build. |
| guided.upx.json | not-ok | UPX unpack is a guided tool in this build. |
| guided.volatility.json | not-ok | Memory dump analysis (Volatility 3) is a guided tool in this build. |
| guided.wireshark.json | not-ok | Wireshark GUI workflow is a guided tool in this build. |
| osint.crtsh.json | OK | 10 unique names for example.com: |
| osint.dns.json | OK | DNS for example.com |
| osint.domain.rdap.json | OK | RDAP for example.com |
| osint.email.headers.json | OK | Email header analysis |
| osint.username.json | OK | Username sweep: octocat |
| osint.wayback.json | OK | Archived copy found: |
| pw.crack.mask.json | OK | FOUND: abcd42 |
| pw.crack.wordlist.json | OK | FOUND: Summer2024 |
| pw.hashcat.command.json | OK | hash type: MD5 (use 1000 for NTLM)  -> hashcat -m 0 |
| pw.john.command.json | OK | john --format=raw-md5 --wordlist=/usr/share/wordlists/rockyou.txt h.txt |
| pw.zip.crack.json | OK | FOUND password: dragon |
| rev.file.info.json | OK | PE 64-bit, x86-64 |
| rev.packer.detect.json | OK | PE 64-bit, x86-64 |
| rev.pe.imports.json | OK | Suspicious API names present (string scan of the import area): |
| rev.protections.json | OK | PE 64-bit, x86-64 |
| rev.strings.interesting.json | OK | [emails] @.data |
| st.append.check.jpg.json | OK | Format: JPEG, size 716 bytes |
| st.append.check.png.json | OK | Format: PNG, size 246 bytes |
| st.audio.lsb.json | OK | Read 22050 samples -> 2756 bytes -> C:\Users\user\Downloads\ctfkit\dist\CTFKit-portable\c |
| st.audio.spectrum.json | OK | Spectrogram written to C:\Users\user\Downloads\ctfkit\dist\CTFKit-portable\ctfkit-exports |
| st.bitplane.export.json | OK | Writing bitplanes to C:\Users\user\Downloads\ctfkit\dist\CTFKit-portable\ctfkit-exports\b |
| st.lsb.auto.json | OK | Image 64x64, scanned 40 combinations. |
| st.png.text.json | OK | PNG text metadata: |
| web.cookie.decode.json | OK | Cookie analysis |
| web.dir.brute.json | OK | Probing 232 candidates under http://127.0.0.1:8000 (extensions: php,txt,bak) |
| web.dotfiles.json | OK | Dotfile and backup probe on http://127.0.0.1:8000 |
| web.login.bruteforce.live.json | OK | FOUND: admin / password |
| web.param.brute.live.json | OK | Baseline (http://127.0.0.1:8000/page): status 404, 335 bytes |
| web.payloads.json | OK | Payload library |
| web.robots.json | OK | == http://127.0.0.1:8000/robots.txt -> 200 |
| web.sqli.probe.json | OK | SQL injection probe plan for http://localhost:8000/item?id=1 |
| web.vhost.brute.live.json | OK | Baseline (http://127.0.0.1:8000): status 200, 32 bytes |

Total demo files: 85 (plus catalog.json).