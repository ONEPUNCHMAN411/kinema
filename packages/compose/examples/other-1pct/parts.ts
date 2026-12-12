/**
 * The ten Parts: each a narration timeline (verbatim, with silent gaps where a demo needs time) and a
 * Builder script of real interactions with real outputs. Anchors are words of the narration (n.w),
 * clause ends (n.ce) and gap starts (n.gap).
 *
 * Tools whose real output contradicts the narration are opened and filled but not run (they are listed
 * in the handoff): crypto.vigenere.crack (wrong key), crypto.rsa.wiener (panics), osint.dns (HTTP 400),
 * web.login.bruteforce (its live run reported a false positive on a 501).
 */

import { Builder, selectTool, type UIState } from './engine.ts';
import { DEMOS, TOOLS, lineOf } from './data.ts';
import { glide, prog } from './look.ts';
import { Narr } from './timeline.ts';

export interface Part { id: string; title: string; narr: Narr; b: Builder; length: number }

const OUT = '#t-output';
const PUSH = 1.6;

function mk(n: Narr) { return new Builder(TOOLS, DEMOS, n.length); }

/** Fill a tool's fields with a demo's inputs: short values typed, long ones pasted. Click into each first. */
function fill(b: Builder, key: string, opts: { skip?: string[]; typeMax?: number } = {}) {
  const d = DEMOS[key];
  const tool = TOOLS.get(d.tool_id)!;
  for (const spec of tool.inputs) {
    const v = d.inputs?.[spec.key];
    if (v === undefined || v === null || opts.skip?.includes(spec.key)) continue;
    const sel = `[data-field="${spec.key}"] ${spec.kind === 'area' ? 'textarea' : spec.kind === 'select' ? 'select' : 'input'}`;
    b.click(sel, undefined, 0.42);
    if (spec.kind === 'select') { b.set((s) => { s.fields[spec.key] = v; s.focus = spec.key; }).wait(0.25); continue; }
    if (v.length <= (opts.typeMax ?? 30)) b.type({ field: spec.key }, v);
    else b.paste(spec.key, v);
  }
}

/** Pick a tool (scrolling the list to it), fill it, optionally run it and push in on the console. */
function demo(b: Builder, key: string, o: { push?: number | false; skip?: string[]; reveal?: number; run?: boolean; typeMax?: number } = {}) {
  const d = DEMOS[key];
  b.listTo(d.tool_id, 0.4);
  b.tool(d.tool_id);
  fill(b, key, { skip: o.skip, typeMax: o.typeMax });
  if (o.run === false) return b;
  b.run(key, { reveal: o.reveal });
  if (o.push !== false) { b.cam(OUT, o.push ?? PUSH, 0.85); b.wait(0.85); }
  return b;
}
/** Same tool, new input: re-fill and run again. */
function rerun(b: Builder, key: string, push = PUSH) {
  fill(b, key);
  b.run(key);
  b.cam(OUT, push, 0.8).wait(0.8);
  return b;
}
const back = (b: Builder, d = 0.8) => b.cam(null, 1, d);

/** Search box (Ctrl+K): type a query, then click the tool in the filtered list. */
function search(b: Builder, q: string, id: string) {
  b.click('#search', undefined, 0.45).type({ search: true }, q);
  b.resetScroll('#content').resetScroll(OUT);
  return b.click(`[data-tool="${id}"]`, (s) => selectTool(s, id));
}
/** Help drawer to the Playbook (guided tools carry their commands there). */
function playbook(b: Builder, hold = 3) {
  b.drawer('help');
  b.scrollEl('#drawer-body', { sel: 'pre:last-of-type', offset: -260 }, 0.8);
  b.cam('#drawer', 1.55, 0.9).wait(0.9);
  b.hlSel('#drawer-body pre:last-of-type', hold);
  return b;
}
/** Send to…: open the select, hover the target, choose it. The output lands in the target's text field. */
function sendTo(b: Builder, target: string, fromTitle: string) {
  const t0 = b.t;
  b.click('#chain-select', undefined, 0.45);
  const t1 = b.t;
  b.set((s, now) => { s.chain = { open: glide(prog(now, t1 - 0.35, 0.25)), hover: null, scrollTo: target }; });
  b.wait(0.35);
  const sel = `[data-opt="${target}"]`;
  b.move(sel, 0.55);
  b.set((s) => { s.chain.hover = target; });
  b.wait(0.25);
  b.click(sel, (s) => {
    const prev = s.output?.text ?? '';
    s.chain = { open: 0, hover: null, scrollTo: null };
    selectTool(s, target);
    const area = TOOLS.get(target)!.inputs.find((i) => i.kind === 'area');
    if (area) { s.fields[area.key] = prev; s.focus = area.key; s.appstatus = `sent output from ${fromTitle} → ${TOOLS.get(target)!.title}. Review it, then Run.`; }
  }, 0.2);
  void t0;
  return b;
}
function overlay(b: Builder, kind: string, hold: number, extra: { src?: string; title?: string; sub?: string } = {}) {
  const t = b.t;
  b.set((s, now) => {
    const a = glide(prog(now, t, 0.5)) * (1 - glide(prog(now, t + hold, 0.45)));
    if (a > 0.001) s.overlay = { kind, alpha: a, t: now - t, ...extra };
  });
  return b;
}

// ---------------------------------------------------------------- Part 1
function p01(): Part {
  const n = new Narr('p01', { 1: 1.5, 3: 2.0, 5: 2.5, 8: 3.0, 9: 5.5, 11: 1.5, 13: 3.0 }, 3.0, 1.6);
  const b = mk(n);
  b.at(0.3).chapter('How the toolkit works', 'Part 1 · CTFKit, the shape that never changes');
  b.at(n.w('learn')).cursorShow('#search').move('#rail', 0.9);
  b.at(n.w('Every tool carries')).cam('#tools', 1.7, 1.1);
  b.at(n.w('colored dot')).hlSel('[data-tool="enc.base64.decode"] .dot', 2.5);
  b.at(n.gap(1) + 0.1).rail('Encoding');
  b.at(n.w('native') - 0.4).tool('enc.base64.decode');
  b.cam('#t-tier', 2.2, 0.9).wait(0.9).hlSel('#t-tier', 3.0);
  b.at(n.w('known answers')).hlSel('#selftest', 2.2);
  b.at(n.gap(3) + 0.1); back(b);
  b.rail('Web');
  b.at(n.w('working but unverified') - 0.6).listTo('web.login.bruteforce', 0.4).tool('web.login.bruteforce');
  b.cam('#t-tier', 2.2, 0.9).wait(0.9).hlSel('#t-tier', 3.0);
  b.at(n.w('live target')).hlSel('[data-field="url"]', 2.6);
  b.at(n.gap(5) + 0.1); back(b);
  b.at(n.w('hollow dot') - 0.8).listTo('guided.sqlmap', 0.5).cam('#tools', 1.7, 0.9).wait(0.6);
  b.hlSel('[data-tool="guided.sqlmap"] .dot', 2.6);
  b.at(n.w('it hands you')).tool('guided.sqlmap');
  b.at(n.w('Ghidra')).hlSel('#t-tier', 2.4);
  b.at(n.w('never pretends')).hlSel(OUT, 3.0);
  b.at(n.w('real command') - 1.0); playbook(b, 4.0);
  // a fresh window: the app as it opens, before any tool is chosen (drop-to-open needs no open tool)
  b.at(n.gap(8) + 0.3); back(b, 0.6);
  b.wait(0.7).set((s) => { s.toolId = null; s.drawer = null; s.cat = 'all'; s.file = null; s.caselog = []; s.output = null; s.status = ''; s.scroll = {}; s.hover = null; });
  b.at(n.w('Drop any') - 0.2).drop('evidence.png', 'C:\\ctf\\evidence.png', '#content', 1.3);
  b.at(n.w('file type identification') ).hlSel('#t-title', 2.4);
  b.at(n.gap(9) + 0.1).run('p01-magic');
  b.cam(OUT, PUSH, 0.9).wait(2.4); back(b);
  b.at(n.w('Click the Guide') - 0.3).drawer('guide');
  b.cam('#drawer', 1.55, 0.9);
  b.at(n.w('pick the thing')).scrollEl('#drawer-body', { sel: '[data-chip="st.lsb.auto"]', offset: -260 }, 0.8);
  b.hlSel('.guiderow:has([data-chip="st.lsb.auto"])', 3.0);
  b.at(n.w('clickable button') - 0.5).guideChip('st.lsb.auto');
  back(b);
  b.at(n.w('Case log') - 0.4).drawer('caselog');
  b.cam('#drawer', 1.6, 0.9);
  b.at(n.w('editable note')).click('[data-case="0"] .clnote', undefined, 0.45).type({ caseNote: 0 }, 'PNG with a zip appended at 0xdef');
  b.at(n.w('type your own') - 0.3).click('#case-input', undefined, 0.45).type({ caseInput: true }, 'hunch: zip password is on the lab sheet');
  b.click('#case-add', (s) => { s.caselog.unshift({ time: '2:09:41 PM', title: 'note', ok: true, note: s.caseInput, manual: true }); s.caseInput = ''; });
  b.at(n.gap(13) + 1.0).drawer(null); back(b);
  b.at(n.w('And once you have') ).rail('Encoding').tool('enc.base64.decode');
  fill(b, 'p01-b64');
  b.run('p01-b64');
  b.at(n.w('Send to') - 0.2).cam('.outhead', 1.7, 0.8);
  b.at(n.w('in one click') - 0.8);
  sendTo(b, 'crypto.xor.single', 'Base64 decode');
  b.wait(0.4); back(b);
  b.hlSel('#appstatus', 3.0);
  b.at(n.length - 1.5).hideCursor();
  return { id: 'p01', title: 'How the toolkit works', narr: n, b, length: n.length };
}

// ---------------------------------------------------------------- Part 2
function p02(): Part {
  const n = new Narr('p02', { 2: 4.6, 7: 3.0, 9: 7.0, 10: 4.6, 11: 1.4, 12: 4.6, 14: 7.4 }, 3.0, 2.6);
  const b = mk(n);
  b.at(0.3).chapter('Universal triage', 'Part 2 · one unknown file, four tools');
  b.at(0.7).drop('evidence.png', 'C:\\ctf\\evidence.png', '#content', 1.4);
  b.at(n.w('file type identification')).hlSel('#t-title', 1.8);
  b.at(n.gap(2) + 0.1).run('p02-magic');
  b.cam(OUT, PUSH, 1.0);
  b.at(n.w('magic number')).hlLines(0, 1, 3.0);
  b.at(n.w('size')).hlLines(lineOf('p02-magic', 'Size'), 1, 1.4);
  b.at(n.w('hex preview')).hlLines(lineOf('p02-magic', 'First 32'), 1, 1.6);
  b.at(n.w('printable-character ratio')).hlLines(lineOf('p02-magic', 'Printable'), 1, 1.6);
  b.at(n.w('entropy number')).hlLines(lineOf('p02-magic', 'Entropy'), 1, 9.5);
  b.at(n.ce(7) - 0.6); back(b, 0.9);
  b.at(n.gap(7) + 0.2).rail('Forensics');
  b.at(n.w('strings') - 0.5).listTo('for.strings', 0.4).tool('for.strings');
  b.at(n.gap(9) + 0.05).run('p02-strings', { reveal: 1.6 });
  b.cam(OUT, 1.5, 0.9).wait(0.9);
  b.scrollEl(OUT, { sel: `.ln[data-i="${lineOf('p02-strings', 'flag.txtflag')}"]`, offset: -200 }, 1.6);
  b.hlLines(lineOf('p02-strings', 'flag.txtflag'), 1, 3.6);
  b.wait(1.2).hlSel('.flagchip', 2.6);
  b.at(n.ce(9) - 0.3); back(b, 0.9);
  b.at(n.gap(10) + 0.05).listTo('for.entropy', 0.4).tool('for.entropy').run('p02-entropy');
  b.cam(OUT, PUSH, 0.9);
  b.at(n.w('boring')).hlLines(lineOf('p02-entropy', '0 KB'), 3, 2.6);
  b.at(n.w('dense')).hlLines(lineOf('p02-entropy', '3 KB'), 5, 3.4);
  b.at(n.gap(11) + 0.1); back(b, 0.9);
  b.at(n.gap(12) + 0.05).listTo('for.carve', 0.4).tool('for.carve').run('p02-carve');
  b.cam(OUT, 1.45, 0.9);
  b.at(n.w('hands it back')).hlLines(lineOf('p02-carve', '.zip'), 1, 3.2);
  b.at(n.gap(14) + 0.05); back(b);
  b.at(n.gap(14) + 0.3).listTo('for.magic', 0.4).tool('for.magic');
  b.click('[data-field="file"] input', undefined, 0.45);
  b.paste('file', DEMOS['p02-magic2'].inputs.file);
  b.run('p02-magic2');
  b.cam(OUT, PUSH, 0.9);
  b.at(n.w('Never')).hlLines(0, 1, 2.6);
  b.at(n.length - 1.4); back(b, 1.0); b.hideCursor();
  return { id: 'p02', title: 'Universal triage', narr: n, b, length: n.length };
}

// ---------------------------------------------------------------- Part 3
function p03(): Part {
  const n = new Narr('p03', { 0: 4.5, 1: 4.0, 2: 5.0, 3: 8.5, 5: 2.5, 6: 6.0, 8: 9.0, 9: 4.0 }, 3.0, 1.6);
  const b = mk(n);
  b.at(0.3).chapter('Web exploitation', 'Part 3 · source first, then the inputs nobody told you about');
  b.at(0.8).cursorShow('#rail').rail('Web');
  b.at(n.w('dotfile and backup check') - 0.6).listTo('web.dotfiles', 0.3).tool('web.dotfiles');
  fill(b, 'p03-dotfiles');
  b.at(n.gap(0) + 0.05).run('p03-dotfiles');
  b.cam(OUT, 1.55, 0.9).wait(0.9);
  b.hlLines(lineOf('p03-dotfiles', '/.git/HEAD'), 2, 2.2).wait(1.2);
  b.hlLines(lineOf('p03-dotfiles', '/.env'), 2, 3.0);
  b.at(n.w('robots and sitemap') - 0.8); back(b, 0.7);
  b.at(n.w('robots and sitemap')).listTo('web.robots', 0.3).tool('web.robots');
  fill(b, 'p03-robots');
  b.at(n.gap(1) + 0.05).run('p03-robots');
  b.cam(OUT, 1.55, 0.9).wait(0.9).hlLines(lineOf('p03-robots', 'Disallow: /admin'), 2, 3.0);
  b.at(n.w('Content discovery') - 0.6); back(b, 0.7);
  b.at(n.w('Content discovery')).listTo('web.dir.brute', 0.3).tool('web.dir.brute');
  fill(b, 'p03-dirbrute');
  b.at(n.w('php,txt,bak')).hlSel('[data-field="ext"]', 3.0);
  b.at(n.gap(2) + 0.05).run('p03-dirbrute');
  b.cam(OUT, 1.55, 0.9).wait(0.9).hlLines(0, 1, 2.2).wait(1.4).hlLines(1, 4, 2.4);
  b.at(n.w('virtual host brute force') - 0.6); back(b, 0.7);
  b.at(n.w('virtual host brute force')).listTo('web.vhost.brute', 0.3).tool('web.vhost.brute');
  fill(b, 'p03-vhost');
  b.at(n.gap(3) + 0.05).run('p03-vhost');
  b.cam(OUT, 1.55, 0.8).wait(1.6); back(b, 0.6);
  b.listTo('web.param.brute', 0.3).tool('web.param.brute');
  fill(b, 'p03-param');
  b.run('p03-param');
  b.cam(OUT, 1.55, 0.8);
  b.at(n.w('clean baseline')).hlLines(0, 1, 3.0);
  b.at(n.w('anything that differs')).hlLines(2, 1, 3.0);
  b.at(n.w('login form brute force') - 0.8); back(b, 0.7);
  b.at(n.w('login form brute force')).listTo('web.login.bruteforce', 0.3).tool('web.login.bruteforce');
  fill(b, 'p03-login');
  b.at(n.w('Decode and tamper') - 0.3).listTo('web.cookie.decode', 0.3).tool('web.cookie.decode');
  fill(b, 'p03-cookie', { typeMax: 10 });
  b.run('p03-cookie');
  b.cam(OUT, 1.6, 0.8).wait(0.8).hlLines(1, 1, 2.6);
  b.at(n.gap(6) + 0.05); back(b, 0.6);
  b.rail('Crypto');
  b.listTo('crypto.jwt.decode', 0.35).tool('crypto.jwt.decode');
  fill(b, 'p03-jwt-decode');
  b.run('p03-jwt-decode');
  b.cam(OUT, 1.5, 0.8).wait(0.8);
  b.scrollEl(OUT, { sel: `.ln[data-i="${lineOf('p03-jwt-decode', 'Things to try')}"]`, offset: -120 }, 0.9);
  b.at(n.w('strip the signature')).hlLines(lineOf('p03-jwt-decode', 'Things to try') + 1, 3, 5.0);
  b.at(n.w('JWT secret crack') - 0.8); back(b, 0.6);
  b.at(n.w('JWT secret crack')).listTo('crypto.jwt.crack', 0.3).tool('crypto.jwt.crack');
  fill(b, 'p03-jwt-crack');
  b.run('p03-jwt-crack');
  b.cam(OUT, 1.6, 0.8).wait(0.8).hlLines(0, 1, 3.5);
  b.at(n.w('JWT forge') - 0.6); back(b, 0.6);
  b.at(n.w('JWT forge')).listTo('crypto.jwt.forge', 0.3).tool('crypto.jwt.forge');
  fill(b, 'p03-jwt-forge-hs', { typeMax: 20 });
  b.at(Math.max(b.t, n.gap(8) + 0.05)).run('p03-jwt-forge-hs');
  b.cam(OUT, 1.6, 0.8).wait(0.8).hlLines(lineOf('p03-jwt-forge-hs', 'payload'), 1, 3.0);
  b.at(n.w('SQL injection probe') - 0.6); back(b, 0.6);
  b.rail('Web');
  b.listTo('web.sqli.probe', 0.3).tool('web.sqli.probe');
  fill(b, 'p03-sqli', { typeMax: 40 });
  b.at(Math.max(b.t, n.gap(9) + 0.05)).run('p03-sqli');
  b.cam(OUT, 1.55, 0.8);
  b.at(n.w('a quote')).hlLines(lineOf('p03-sqli', 'single quote'), 1, 2.6);
  b.at(n.w('true/false')).hlLines(lineOf('p03-sqli', 'AND 1=1'), 1, 3.0);
  b.at(n.w('time-delay')).hlLines(lineOf('p03-sqli', 'SLEEP'), 1, 3.0);
  b.at(n.length - 1.4); back(b, 1.0); b.hideCursor();
  return { id: 'p03', title: 'Web exploitation', narr: n, b, length: n.length };
}

// ---------------------------------------------------------------- Part 4
function p04(): Part {
  const n = new Narr('p04', { 0: 2.0, 1: 2.0, 2: 3.5, 4: 2.0, 5: 3.0, 6: 4.0, 8: 2.5, 9: 2.5, 10: 2.0, 11: 1.5, 12: 2.5, 14: 5.0 }, 3.0, 1.6);
  const b = mk(n);
  b.at(0.3).chapter('Cryptography', 'Part 4 · XOR, classical ciphers, the RSA attack family');
  b.at(0.8).cursorShow('#rail').rail('Crypto');
  b.at(n.w('XOR single-byte brute force') - 0.8);
  demo(b, 'p04-xor1');
  b.at(n.w('surfacing')).hlLines(2, 2, 3.4);
  b.at(n.ce(0)); back(b, 0.6);
  b.at(n.w('XOR repeating-key') - 0.3);
  demo(b, 'p04-xorrep', { push: 1.45 });
  b.hlLines(lineOf('p04-xorrep', 'key "KEY"'), 2, 3.4);
  b.at(n.ce(1)); back(b, 0.6);
  b.at(n.w('XOR crib drag') - 0.4);
  demo(b, 'p04-crib', { push: 1.5 });
  b.at(n.gap(2) + 0.6).hlLines(1, 6, 2.6);
  b.at(n.w('Vigenère crack') - 0.8); back(b, 0.6);
  b.at(n.w('Vigenère crack') - 0.2);
  demo(b, 'p04-vig', { run: false });
  b.hlSel('[data-field="text"] .fhelp', 3.4);
  b.at(n.w('substitution solver') - 0.3);
  demo(b, 'p04-sub', { push: 1.5 });
  b.hlLines(2, 1, 3.0);
  b.at(n.w('affine brute force') - 0.8); back(b, 0.6);
  b.at(n.w('affine brute force') - 0.2);
  demo(b, 'p04-affine');
  b.hlLines(2, 2, 2.6);
  b.at(Math.max(b.t + 0.3, n.w('rail fence brute force') + 0.3)); back(b, 0.6);
  demo(b, 'p04-rail');
  b.at(n.w('doesn’t always land')).hlLines(lineOf('p04-rail', 'WEAREDISCOVERED') - 1, 2, 4.0);
  b.at(n.w('check all five')).hlLines(2, 11, 3.0);
  b.at(n.gap(6) + 1.0); back(b, 0.7);
  b.at(n.w('For RSA') ).listTo('crypto.rsa.factor', 0.5).cam('#tools', 1.6, 0.9);
  b.wait(0.9).hlSel('[data-tool="crypto.rsa.factor"]', 2.5);
  b.at(n.w('RSA factor and decrypt') - 0.6); back(b, 0.5);
  b.at(n.w('RSA factor and decrypt') - 0.1);
  demo(b, 'p04-rsa-factor');
  b.hlLines(0, 2, 2.5);
  b.at(n.w('RSA small exponent') - 0.5); back(b, 0.5);
  demo(b, 'p04-rsa-small');
  b.hlLines(0, 2, 2.4).wait(1.0).hlLines(lineOf('p04-rsa-small', 'flag{'), 1, 2.4);
  b.at(n.w('RSA known phi') - 0.5); back(b, 0.5);
  demo(b, 'p04-rsa-phi');
  b.hlLines(lineOf('p04-rsa-phi', 'd ='), 1, 2.0).wait(0.9).hlLines(lineOf('p04-rsa-phi', 'flag{'), 1, 2.2);
  b.at(n.w('RSA Wiener attack') - 0.5); back(b, 0.5);
  b.listTo('crypto.rsa.wiener', 0.3).tool('crypto.rsa.wiener');
  b.hlSel('#t-what', 2.6);
  b.at(n.w('RSA common modulus') - 0.3);
  demo(b, 'p04-rsa-cm');
  b.hlLines(lineOf('p04-rsa-cm', 'flag{'), 1, 2.6);
  b.at(n.w('Each one asks') - 0.3); back(b, 0.7);
  b.cam('[data-field="text"]', 1.8, 0.9).wait(0.9).hlSel('[data-field="text"] textarea', 4.0);
  b.at(n.w('hash identifier') - 0.8); back(b, 0.6);
  b.at(n.w('hash identifier') - 0.2);
  demo(b, 'p04-hash-md5');
  b.hlLines(lineOf('p04-hash-md5', 'MD5'), 3, 2.6);
  b.at(n.w('bcrypt') - 1.6); back(b, 0.5);
  rerun(b, 'p04-hash-bcrypt');
  b.hlLines(lineOf('p04-hash-bcrypt', 'bcrypt'), 2, 2.6);
  b.at(Math.max(b.t + 0.2, n.w('AES ECB detection'))); back(b, 0.6);
  demo(b, 'p04-ecb');
  b.at(n.w('if it finds repeats')).hlLines(1, 2, 4.0);
  b.at(n.length - 1.4); back(b, 1.0); b.hideCursor();
  return { id: 'p04', title: 'Cryptography', narr: n, b, length: n.length };
}

// ---------------------------------------------------------------- Part 5
function p05(): Part {
  const n = new Narr('p05', { 1: 6.5, 2: 3.0, 3: 4.0, 5: 5.5, 6: 6.0, 7: 2.5, 8: 1.5, 9: 9.0, 10: 2.0, 11: 6.0 }, 3.0, 1.6);
  const b = mk(n);
  b.at(0.3).chapter('Forensics and steganography', 'Part 5 · images, audio, captures, archives');
  b.at(0.8).cursorShow('#rail').rail('Forensics');
  b.at(n.w('PNG chunk inspector') - 0.3);
  demo(b, 'p05-png');
  b.at(n.w('text chunks')).hlLines(lineOf('p05-png', 'tEXt'), 1, 2.4);
  b.at(n.w('flag anything after')).hlLines(lineOf('p05-png', 'after IEND'), 2, 3.4);
  b.at(n.gap(1) + 0.05); back(b, 0.6);
  demo(b, 'p05-jpeg', { push: 1.5 });
  b.hlLines(lineOf('p05-jpeg', 'does not end'), 1, 2.6);
  b.at(n.w('EXIF and GPS reader') - 0.6); back(b, 0.5);
  b.at(n.w('EXIF and GPS reader'));
  demo(b, 'p05-exif');
  b.hlLines(lineOf('p05-exif', 'GPS:'), 2, 3.0);
  b.at(n.w('LSB auto-scan') - 0.8); back(b, 0.5);
  b.rail('Stego');
  demo(b, 'p05-lsb', { push: 1.5 });
  b.at(n.w('a real hidden message')).hlLines(lineOf('p05-lsb', '[1340]'), 2, 4.0);
  b.at(n.w('bitplane images') - 0.8); back(b, 0.6);
  demo(b, 'p05-bitplane');
  b.at(n.gap(5) + 0.3).hlLines(0, 2, 2.0);
  b.wait(0.8); overlay(b, 'image', 3.6, { src: 'assets/exports/r_bit0.png', title: 'ctfkit-exports\\bitplanes\\r_bit0.png', sub: 'the file the tool wrote: red channel, bit 0' });
  b.at(n.w('spectrogram image') - 0.6); back(b, 0.5);
  demo(b, 'p05-spectrum');
  b.at(n.gap(6) + 0.2); overlay(b, 'image', 5.2, { src: 'assets/exports/spectrogram.png', title: 'ctfkit-exports\\spectrogram.png', sub: 'the file the tool wrote: time across, frequency up' });
  b.at(n.w('Audio LSB extract') - 0.5); back(b, 0.5);
  demo(b, 'p05-audiolsb', { push: 1.5 });
  b.hlLines(lineOf('p05-audiolsb', 'flag{'), 1, 2.6);
  b.at(n.w('PCAP summary') - 0.8); back(b, 0.6);
  b.rail('Forensics');
  demo(b, 'p05-pcap');
  b.hlLines(lineOf('p05-pcap', 'Protocol counts'), 4, 2.6).wait(1.4).hlLines(lineOf('p05-pcap', 'Top conversations'), 4, 2.4);
  b.at(n.gap(8) + 0.05); back(b, 0.5);
  b.at(n.w('PCAP HTTP extract') - 0.1);
  demo(b, 'p05-http', { push: 1.5 });
  b.at(n.gap(9) + 0.05); back(b, 0.5);
  demo(b, 'p05-dns', { push: 1.5, skip: ['file'] });
  b.wait(0.8); back(b, 0.5);
  demo(b, 'p05-creds', { push: 1.5, skip: ['file'] });
  b.hlLines(lineOf('p05-creds', 'Authorization'), 1, 2.2).wait(1.0).hlLines(lineOf('p05-creds', 'USER'), 3, 2.6);
  b.at(n.w('Wireshark') - 0.6); back(b, 0.5);
  b.at(n.w('Wireshark')).listTo('guided.tshark', 0.4).tool('guided.tshark');
  playbook(b, 4.0);
  b.at(n.w('archive listing') - 0.6); b.drawer(null); back(b, 0.5);
  demo(b, 'p05-archive', { push: 1.5 });
  b.hlLines(lineOf('p05-archive', 'flag.txt'), 1, 2.4);
  b.at(n.gap(11) + 0.05); back(b, 0.5);
  demo(b, 'p05-unzip', { push: 1.45, skip: ['file'] });
  b.at(n.w('flag grep') - 0.6); back(b, 0.5);
  demo(b, 'p05-flaggrep', { push: 1.5 });
  b.at(n.w('reporting the exact file')).hlLines(1, 3, 3.6);
  b.at(n.w('fastest way')).hlSel('#wallet', 3.2);
  b.at(n.length - 1.4); back(b, 1.0); b.hideCursor();
  return { id: 'p05', title: 'Forensics and steganography', narr: n, b, length: n.length };
}

// ---------------------------------------------------------------- Part 6
function p06(): Part {
  const n = new Narr('p06', { 0: 1.5, 1: 2.0, 3: 2.0, 4: 2.0, 5: 2.5, 7: 5.0, 11: 1.5 }, 3.5, 1.6);
  const b = mk(n);
  b.at(0.3).chapter('Reverse engineering', 'Part 6 · four tools before any decompiler');
  b.at(0.8).cursorShow('#rail').rail('Reversing');
  b.at(n.w('binary info') - 0.6);
  demo(b, 'p06-info', { push: 1.5 });
  b.hlLines(0, 2, 2.6);
  b.at(n.w('per-section entropy')).hlLines(lineOf('p06-info', 'Sections:') + 1, 6, 3.6);
  b.at(n.w('protections') - 0.6); back(b, 0.5);
  demo(b, 'p06-prot', { push: 1.5, skip: ['file'] });
  b.scrollEl(OUT, { sel: `.ln[data-i="${lineOf('p06-prot', 'Protections:')}"]`, offset: -80 }, 0.8);
  b.at(n.w('DEP and ASLR')).hlLines(lineOf('p06-prot', 'ASLR'), 2, 3.4);
  b.at(n.w('interesting strings') - 0.6); back(b, 0.5);
  demo(b, 'p06-strings', { push: 1.5, skip: ['file'] });
  b.at(n.w('flag-shaped text')).hlLines(lineOf('p06-strings', '[flag-like]'), 1, 2.6);
  b.at(n.w('URLs')).hlLines(lineOf('p06-strings', '[URLs]'), 1, 2.2);
  b.at(n.w('emails')).hlLines(lineOf('p06-strings', 'support@'), 1, 2.2);
  b.at(n.w('packer and compiler detection') - 0.6); back(b, 0.5);
  demo(b, 'p06-packer', { push: 1.5, skip: ['file'] });
  b.scrollEl(OUT, { sel: `.ln[data-i="${lineOf('p06-packer', 'Detections:')}"]`, offset: -80 }, 0.8);
  b.at(n.w('Rust')).hlLines(lineOf('p06-packer', 'Rust binary'), 1, 4.0);
  b.at(n.w('hand off to a real decompiler') - 0.8); back(b, 0.5);
  b.at(n.w('hand off to a real decompiler')).listTo('guided.ghidra', 0.4).tool('guided.ghidra');
  playbook(b, 3.6);
  b.at(n.gap(7) + 0.4); b.drawer(null); back(b, 0.5);
  const d0 = n.gap(7) + 1.6;
  const beats = { strings: 1.0, win: n.w('Find the success message') - d0, xref: n.w('look at what code') - d0,
    trace: n.w('trace backward') - d0, rename: n.w('iVar1') - d0 - 1.2 };
  b.at(d0); overlay(b, 'decomp', n.length - d0 - 1.6, { title: JSON.stringify(beats) });
  b.hideCursor();
  return { id: 'p06', title: 'Reverse engineering', narr: n, b, length: n.length };
}

// ---------------------------------------------------------------- Part 7
function p07(): Part {
  const n = new Narr('p07', { 0: 2.5, 1: 2.5, 2: 3.0, 3: 3.0, 4: 1.0 }, 3.5, 1.6);
  const b = mk(n);
  b.at(0.3).chapter('Password cracking', 'Part 7 · identify, then attack the shape');
  b.at(0.6).cursorShow('#search');
  b.at(n.w('Hash identifier') - 0.4); search(b, 'hash ident', 'crypto.hash.identify');
  fill(b, 'p07-hash');
  b.run('p07-hash'); b.cam(OUT, PUSH, 0.8).wait(0.8).hlLines(lineOf('p07-hash', 'MD5'), 3, 3.0);
  b.at(n.w('Dictionary attack') - 0.6); back(b, 0.5);
  b.rail('Passwords');
  demo(b, 'p07-dict');
  b.hlLines(0, 1, 2.4).wait(0.9).hlLines(lineOf('p07-dict', 'attempts'), 1, 2.4);
  b.at(n.w('Mask attack') - 0.6); back(b, 0.5);
  demo(b, 'p07-mask');
  b.at(n.w('a few thousand') - 1.0).hlLines(lineOf('p07-mask', 'attempts'), 1, 3.6);
  b.at(n.w('Zip password recovery') - 0.6); back(b, 0.5);
  demo(b, 'p07-zip');
  b.at(n.w('confirming')).hlLines(0, 1, 3.0);
  b.at(n.w('hashcat command') - 1.2); back(b, 0.5);
  demo(b, 'p07-hashcat', { push: 1.45 });
  b.hlLines(lineOf('p07-hashcat', 'hashcat -m 0 -a 0'), 1, 2.6);
  b.at(n.w('ready to run') - 0.5); back(b, 0.5);
  demo(b, 'p07-john', { push: 1.5 });
  b.hlLines(0, 2, 3.0);
  b.at(n.length - 1.4); back(b, 1.0); b.hideCursor();
  return { id: 'p07', title: 'Password cracking', narr: n, b, length: n.length };
}

// ---------------------------------------------------------------- Part 8
function p08(): Part {
  const n = new Narr('p08', { 0: 3.0, 1: 1.0, 2: 2.5, 3: 3.0, 4: 2.0 }, 3.5, 1.6);
  const b = mk(n);
  b.at(0.3).chapter('OSINT', 'Part 8 · what the public record already says');
  b.at(0.6).cursorShow('#rail').rail('OSINT');
  b.at(n.w('Certificate transparency') - 0.2);
  demo(b, 'p08-crtsh', { push: 1.5 });
  b.hlLines(1, 10, 3.0);
  b.at(n.w('DNS records') - 0.5); back(b, 0.5);
  demo(b, 'p08-dns', { run: false });
  b.hlSel('[data-field="text"] .fhelp', 3.4);
  b.at(n.w('Wayback Machine check') - 0.4);
  demo(b, 'p08-wayback', { push: 1.6 });
  b.hlLines(0, 2, 3.0);
  b.at(n.w('Username sweep') - 0.6); back(b, 0.5);
  demo(b, 'p08-user', { push: 1.45 });
  b.at(n.w('always open the hit')).hlLines(lineOf('p08-user', 'GitHub'), 1, 3.0);
  b.at(n.w('Sherlock') - 1.0); back(b, 0.5);
  b.listTo('guided.sherlock', 0.3).tool('guided.sherlock');
  playbook(b, 2.4);
  b.at(n.w('Email header analysis') - 0.6); b.drawer(null); back(b, 0.5);
  demo(b, 'p08-email', { push: 1.45 });
  b.at(n.w('Received chain')).hlLines(lineOf('p08-email', 'Received chain'), 4, 3.4);
  b.at(n.w('originating server')).hlLines(lineOf('p08-email', 'Originating IP'), 1, 3.0);
  b.at(n.length - 1.4); back(b, 1.0); b.hideCursor();
  return { id: 'p08', title: 'OSINT', narr: n, b, length: n.length };
}

// ---------------------------------------------------------------- Part 9
function p09(): Part {
  const n = new Narr('p09', { 0: 2.5, 1: 10.0, 3: 1.5, 4: 6.0 }, 4.0, 1.6);
  const b = mk(n);
  b.at(0.3).chapter('Chaining and automation', 'Part 9 · Send to…, and a whole folder at once');
  b.at(0.6).cursorShow('#rail').rail('Encoding');
  b.at(n.gap(0) - 0.6).listTo('enc.base64.decode', 0.3).tool('enc.base64.decode');
  fill(b, 'p09-b64');
  b.run('p09-b64');
  b.at(n.w('Send to') - 0.1).cam('.outhead', 1.6, 0.8);
  b.at(n.w('drops it straight') - 0.6); sendTo(b, 'crypto.hash.identify', 'Base64 decode');
  b.wait(0.2); back(b, 0.6);
  b.run('p09-hash');
  b.cam(OUT, PUSH, 0.8).wait(0.8).hlLines(lineOf('p09-hash', 'MD5'), 1, 1.8);
  b.cam('.outhead', 1.6, 0.6).wait(0.6);
  sendTo(b, 'pw.crack.wordlist', 'Hash identifier');
  b.wait(0.2); back(b, 0.6);
  b.set((s) => { s.fields['text'] = DEMOS['p09-crack'].inputs.text; });
  b.wait(0.4).run('p09-crack');
  b.cam(OUT, PUSH, 0.8).wait(0.8).hlLines(0, 1, 3.0);
  b.at(n.w('on any tool that takes a file') - 0.8); back(b, 0.6);
  b.rail('Forensics');
  b.listTo('for.magic', 0.3).tool('for.magic');
  b.at(n.w('a checkbox appears')).cam('#folder-toggle-row', 1.9, 0.9).hlSel('#folder-toggle-row', 3.0);
  b.at(n.w('Tick it')).click('#folder-mode', (s) => { s.folder.on = true; }, 0.45);
  b.at(n.w('paste a')).click('#folder-path', undefined, 0.4);
  b.set((s) => { s.folder.path = 'C:\\ctf\\flagtree'; }).cue('click');
  b.at(n.w('tick recursive')).click('#folder-recursive', (s) => { s.folder.rec = true; }, 0.4);
  b.at(n.gap(4) + 0.05); back(b, 0.6);
  b.run('p09-folder', { folder: 'C:\\ctf\\flagtree' });
  b.cam(OUT, 1.5, 0.8).wait(0.8).hlLines(lineOf('p09-folder', 'deep.txt'), 4, 3.0);
  b.at(n.w('Everything either feature') - 0.3); back(b, 0.6);
  b.drawer('caselog');
  b.cam('#drawer', 1.6, 0.9).wait(0.9).hlSel('.caselogrow', 3.0);
  b.at(n.length - 1.4); back(b, 1.0); b.hideCursor();
  return { id: 'p09', title: 'Chaining and automation', narr: n, b, length: n.length };
}

// ---------------------------------------------------------------- Part 10 (the close: narration over the gem, then the line)
function p10(): Part {
  const n = new Narr('p10', {}, 9.0, 0.6);
  const b = mk(n);
  // the close is on from frame 0: it starts on the vault's last frame, pixel for pixel
  b.at(0).set((s, now) => { s.overlay = { kind: 'close', alpha: 1, t: now }; });
  return { id: 'p10', title: 'Close', narr: n, b, length: n.length };
}

export const PARTS: Part[] = [p01(), p02(), p03(), p04(), p05(), p06(), p07(), p08(), p09(), p10()];
export const PART = Object.fromEntries(PARTS.map((p) => [p.id, p]));
export type { UIState };
