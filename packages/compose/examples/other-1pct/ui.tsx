/**
 * CTFKit's window, rebuilt from ui/index.html and ui/app.js (the same element ids, classes and text)
 * and styled by the real ui/style.css (ctfkit_css.ts). The window is laid out at 1600x900 and the film
 * scales it 1.2x to 1920x1080; the "camera" is a further scale and translate on that wrapper.
 *
 * Positions the cursor, camera, scrolls and highlights need are measured from the laid-out DOM in a
 * layout effect on every frame, so they follow the real layout rather than guessed coordinates. The
 * DOM is a pure function of the state, so the measurement is too.
 */

import { useLayoutEffect, useRef } from 'react';
import { CTFKIT_CSS } from './ctfkit_css.ts';
import { tierLabel, type CamTarget, type ScrollTarget, type Tool, type Tween, type UIState } from './engine.ts';
import { GOLD, INK, MONO, MUTED, SANS, bell, glide, mix, prog } from './look.ts';
import { Overlay } from './overlays.tsx';

const CATS = ['Encoding', 'Crypto', 'Forensics', 'Passwords', 'Stego', 'Reversing', 'Web', 'Network', 'OSINT', 'Misc', 'Guided'];
const QUICK: [string, string, string][] = [
  ['for.magic', 'What is this file?', 'first move on anything unknown'],
  ['enc.autodecode', 'Decode a blob', 'base64 / hex / layers'],
  ['st.lsb.auto', 'Hidden in an image?', 'all LSB combinations'],
  ['pw.crack.wordlist', 'Crack a hash', 'dictionary + rules'],
  ['for.pcap.summary', 'Capture file', 'pcap triage'],
  ['crypto.xor.single', 'XOR-looking bytes', 'rank 256 keys'],
];
export const BASE = 1.2;
const WW = 1600, WH = 900;

const EXTRA_CSS = `
.film-root { position: absolute; inset: 0; overflow: hidden; background: #0A0B0D; }
.cam { position: absolute; left: 0; top: 0; width: 1600px; height: 900px; transform-origin: 0 0; }
.ck .cursor { position: absolute; left: 0; top: 0; width: 18px; height: 24px; z-index: 50; pointer-events: none; }
.ck .ring { position: absolute; width: 26px; height: 26px; margin: -13px 0 0 -13px; border-radius: 50%; border: 1.5px solid ${GOLD}; z-index: 49; }
.ck .hlbox { position: absolute; border: 1.5px solid ${GOLD}; border-radius: 4px; z-index: 40; pointer-events: none; }
.ck .out .ln { display: inline; }
.ck .focus { border-color: var(--accent) !important; outline: none; }
.ck .btn.pressed { background: #1D2229; }
.ck .toolitem.hover, .ck .rail button.hover, .ck .guidechip.hover, .ck .quick.hover { background: var(--raised); }
.ck .chainpop { position: absolute; z-index: 45; width: 250px; max-height: 360px; overflow: hidden; background: #1B1F25; border: 1px solid #3A4351; border-radius: 4px; box-shadow: 0 6px 18px rgba(0,0,0,.45); padding: 4px 0; font-size: 12px; }
.ck .chainpop .og { color: var(--muted); font-weight: 600; padding: 3px 10px; font-size: 11.5px; }
.ck .chainpop .op { padding: 3px 10px 3px 22px; color: var(--text); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.ck .chainpop .op.on { background: #2B5C4C; }
.ck .dragchip { position: absolute; z-index: 48; display: flex; align-items: center; gap: 6px; background: #16191E; border: 1px solid #33404F; border-radius: 4px; padding: 4px 8px; font-family: var(--mono); font-size: 11.5px; color: var(--text); }
.chapter { position: absolute; left: 96px; bottom: 140px; z-index: 60; }
.chapter .rule { width: 44px; height: 3px; background: ${GOLD}; margin-bottom: 14px; }
.chapter .t { font-family: ${SANS}; font-weight: 600; font-size: 50px; letter-spacing: -0.01em; color: ${INK}; line-height: 1.15; }
.chapter .s { font-family: ${MONO}; font-size: 20px; color: ${MUTED}; margin-top: 8px; letter-spacing: 0.01em; }
.chapter-scrim { position: absolute; left: 0; right: 0; bottom: 0; height: 420px; z-index: 59; background: linear-gradient(to top, rgba(10,11,13,0.92), rgba(10,11,13,0)); }
`;

function tierClass(t: number) { return `t${t}`; }

export function CtfkitWindow({ state, tools, list, now }: { state: UIState; tools: Map<string, Tool>; list: Tool[]; now: number }) {
  const camRef = useRef<HTMLDivElement>(null);
  const ckRef = useRef<HTMLDivElement>(null);
  const s = state;
  const tool = s.toolId ? tools.get(s.toolId)! : null;

  useLayoutEffect(() => {
    const cam = camRef.current!, ck = ckRef.current!;
    cam.style.transform = 'none';
    const origin = ck.getBoundingClientRect();
    const rectOf = (sel: string | null) => {
      if (!sel) return null;
      const el = ck.querySelector(sel) as HTMLElement | null;
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return { x: r.left - origin.left, y: r.top - origin.top, w: r.width, h: r.height };
    };
    // scrolls first: they move what the camera, cursor and highlights measure. Every scroller is set on
    // every frame (a scroller with no tween is at 0), so no position carries over from another frame.
    for (const elSel of ['#tools', '#content', '#t-output', '#drawer-body', '#rail']) {
      const el = ck.querySelector(elSel) as HTMLElement | null;
      if (el && !(elSel in s.scroll)) el.scrollTop = 0;
    }
    for (const [elSel, tw] of Object.entries(s.scroll)) {
      const el = ck.querySelector(elSel) as HTMLElement | null;
      if (!el) continue;
      const pos = (t: ScrollTarget) => {
        if (typeof t === 'number') return t;
        const target = el.querySelector(t.sel) as HTMLElement | null;
        if (!target) return 0;
        const er = el.getBoundingClientRect(), tr = target.getBoundingClientRect();
        return tr.top - er.top + el.scrollTop + (t.offset ?? 0);
      };
      el.scrollTop = 0;
      const a = pos(tw.from), b = pos(tw.to);
      el.scrollTop = Math.max(0, mix(a, b, bell(prog(now, tw.t0, tw.d))));
    }
    // the Send-to popup hangs under its select
    const pop = ck.querySelector('#chainpop') as HTMLElement | null;
    const selR = rectOf('#chain-select');
    if (pop && selR) { pop.style.left = `${selR.x}px`; pop.style.top = `${selR.y + selR.h + 2}px`; }
    // highlight boxes
    ck.querySelectorAll('.hlbox').forEach((n) => n.remove());
    for (const h of s.hl) {
      let r: { x: number; y: number; w: number; h: number } | null = null;
      if (h.sel) r = rectOf(h.sel);
      if (h.lines) {
        const [a, n] = h.lines;
        const first = rectOf(`#t-output .ln[data-i="${a}"]`), last = rectOf(`#t-output .ln[data-i="${a + n - 1}"]`);
        const out = rectOf('#t-output');
        if (first && last && out) r = { x: out.x + 4, y: first.y - 2, w: out.w - 8, h: last.y + last.h - first.y + 4 };
      }
      if (!r) continue;
      const b = document.createElement('div');
      b.className = 'hlbox';
      Object.assign(b.style, { left: `${r.x - 3}px`, top: `${r.y - 2}px`, width: `${r.w + 6}px`, height: `${r.h + 4}px`, opacity: String(h.alpha) });
      ck.appendChild(b);
    }
    // cursor
    const cur = ck.querySelector('.cursor') as HTMLElement, ring = ck.querySelector('.ring') as HTMLElement;
    const anchor = (sel: string | null) => {
      const r = rectOf(sel);
      if (!r) return null;
      return { x: r.x + Math.min(r.w * 0.5, 60), y: r.y + r.h * 0.55 };
    };
    const a = anchor(s.cursor.from), b = anchor(s.cursor.to) ?? a;
    if (b && s.cursor.visible > 0.001) {
      const p = a ? { x: mix(a.x, b.x, s.cursor.p), y: mix(a.y, b.y, s.cursor.p) } : b;
      cur.style.display = 'block';
      cur.style.opacity = String(s.cursor.visible);
      cur.style.transform = `translate(${p.x}px, ${p.y}px) scale(${1 - 0.12 * s.cursor.click})`;
      ring.style.display = s.cursor.click > 0.001 ? 'block' : 'none';
      ring.style.left = `${p.x}px`;
      ring.style.top = `${p.y}px`;
      ring.style.opacity = String(s.cursor.click * 0.9);
      ring.style.transform = `scale(${0.6 + 0.8 * s.cursor.click})`;
    } else {
      cur.style.display = 'none';
      ring.style.display = 'none';
    }
    // drag chip follows the cursor
    const chip = ck.querySelector('.dragchip') as HTMLElement | null;
    if (chip && b) chip.style.transform = `translate(${mix(a?.x ?? b.x, b.x, s.cursor.p) + 16}px, ${mix(a?.y ?? b.y, b.y, s.cursor.p) + 14}px)`;
    // camera
    const camOf = (c: CamTarget) => {
      const sc = c.scale;
      if (!c.sel || sc <= 1.0001) return { sc: 1, tx: 0, ty: 0 };
      const r = rectOf(c.sel);
      if (!r) return { sc: 1, tx: 0, ty: 0 };
      const cx = r.x + r.w / 2 + (c.dx ?? 0), cy = r.y + r.h / 2 + (c.dy ?? 0);
      let tx = WW / 2 - cx * sc, ty = WH / 2 - cy * sc;
      tx = Math.min(0, Math.max(WW - WW * sc, tx));
      ty = Math.min(0, Math.max(WH - WH * sc, ty));
      return { sc, tx, ty };
    };
    const c0 = camOf(s.cam.from), c1 = camOf(s.cam.to);
    const k = bell(prog(now, s.cam.t0, s.cam.d));
    // interpolate in log-scale so the push has an even feel
    const sc = Math.exp(mix(Math.log(c0.sc), Math.log(c1.sc), k));
    const tx = mix(c0.tx, c1.tx, k), ty = mix(c0.ty, c1.ty, k);
    cam.style.transform = `translate(${tx * BASE}px, ${ty * BASE}px) scale(${sc * BASE})`;
  });

  const visible = list.filter((t) => {
    if (s.cat !== 'all' && t.category !== s.cat) return false;
    const q = s.search.trim().toLowerCase();
    if (!q) return true;
    return t.id.toLowerCase().includes(q) || t.title.toLowerCase().includes(q) || t.category.toLowerCase().includes(q) || (t.what ?? '').toLowerCase().includes(q);
  });
  const hov = (sel: string) => (s.hover === sel ? ' hover' : '') + (s.pressed === sel ? ' pressed' : '');
  const outLines = s.output ? s.output.text.split('\n').slice(0, s.output.lines) : null;
  const hasFile = tool ? tool.inputs.some((i) => i.kind === 'file') && tool.tier !== 3 : false;
  const defaultOut = tool ? (tool.tier === 3 ? 'Guided entry — nothing runs in this window. The playbook above is what you run in Kali.' : 'Ready. Fill the fields on the left, then Run.') : '';

  return (
    <div className="film-root">
      <style>{CTFKIT_CSS + EXTRA_CSS}</style>
      <div className="cam" ref={camRef}>
        <div className={`ck${s.dragging ? ' dragging' : ''}`} ref={ckRef}>
          <header className="topbar">
            <div className="brand">
              <span className="logo">[ ]</span>
              <span className="brandname">CTFKit</span>
              <span className="tagline">portable CTF workbench</span>
            </div>
            <div className="searchwrap">
              <input id="search" type="text" readOnly placeholder="Search every tool…  (Ctrl+K)" value={s.search} className={s.searchFocus ? 'focus' : ''} />
              <kbd>Ctrl K</kbd>
            </div>
            <div className="topactions">
              <span id="count" className="muted">{list.length} tools</span>
              <button id="guide" className={'btn ghost' + hov('#guide')}>Guide</button>
              <button id="caselog" className={'btn ghost' + hov('#caselog')}>Case log</button>
              <button id="selftest" className="btn ghost">Self-test</button>
            </div>
          </header>

          <div className="shell">
            <nav className="rail" id="rail">
              <button data-cat="all" className={(s.cat === 'all' ? 'active' : '') + hov('[data-cat="all"]')}>
                <span>All tools</span><span className="n">{list.length}</span>
              </button>
              {CATS.map((c) => {
                const n = list.filter((t) => t.category === c).length;
                if (!n) return null;
                const sel = `[data-cat="${c}"]`;
                return (
                  <button key={c} data-cat={c} className={(s.cat === c ? 'active' : '') + hov(sel)}>
                    <span>{c}</span><span className="n">{n}</span>
                  </button>
                );
              })}
            </nav>

            <section className="list">
              <div className="listhead">
                <span id="catname">{s.cat === 'all' ? 'All tools' : s.cat}</span>
                <span id="catcount" className="muted">{visible.length} shown</span>
              </div>
              <div className="listbody" id="tools">
                {visible.slice(0, 400).map((t) => {
                  const sel = `[data-tool="${t.id}"]`;
                  return (
                    <button key={t.id} data-tool={t.id} className={'toolitem' + (s.toolId === t.id ? ' active' : '') + hov(sel)}>
                      <span className={`dot ${tierClass(t.tier)}`} />
                      <span className="label"><span>{t.title}</span><span className="id">{t.id}</span></span>
                    </button>
                  );
                })}
              </div>
            </section>

            <main className="content" id="content">
              {!tool ? (
                <div className="empty" id="empty">
                  <h1>Pick a tool, or drop a challenge file anywhere.</h1>
                  <p className="muted">Each tool has its own inputs, its own console, and a breakdown of what its output
                    fields mean. Start with <strong>Triage → File type identification</strong> if you have no idea what you are looking at.</p>
                  <div className="quickgrid" id="quick">
                    {QUICK.map(([id, title, sub]) => (
                      <button key={id} className={'quick' + hov(`[data-quick="${id}"]`)} data-quick={id}><span>{title}</span><span className="k">{sub}</span></button>
                    ))}
                  </div>
                </div>
              ) : (
                <div className="toolpane" id="toolpane">
                  <div className="toolhead">
                    <div className="titles">
                      <h1 id="t-title">{tool.title}</h1>
                      <div className="meta">
                        <span id="t-tier" className={`tier t${tool.tier}`}>{tierLabel(tool.tier) + (tool.tier === 3 ? ' — playbook + external tool' : '')}</span>
                        <span id="t-cat" className="chip">{tool.category}</span>
                        <span id="t-id" className="mono muted">{tool.id}</span>
                      </div>
                    </div>
                    <div className="headactions">
                      {tool.example ? <button id="btn-example" className="btn ghost">Try example</button> : null}
                      <button id="btn-help" className={'btn ghost' + hov('#btn-help')}>Help</button>
                    </div>
                  </div>
                  <p className="what" id="t-what">{tool.what}</p>
                  <p className="when" id="t-when">{tool.when}</p>
                  {tool.reads ? <div className="reads" id="t-reads">{tool.reads}</div> : null}
                  <div className="inputs">
                    <div className="inputcol">
                      <div className="fields" id="t-fields">
                        {tool.inputs.length === 0 ? (
                          <p className="muted">This entry takes no input — it is a reference playbook. Read it, then run the commands in your Kali VM.</p>
                        ) : tool.inputs.map((spec) => {
                          const v = s.fields[spec.key] ?? (spec.kind === 'file' ? s.file ?? '' : '');
                          const f = s.focus === spec.key ? ' focus' : '';
                          return (
                            <div className="fieldcard" key={spec.key} data-field={spec.key}>
                              <div className="flabel">{spec.label || spec.key}</div>
                              {spec.kind === 'area' ? (
                                <textarea readOnly spellCheck={false} className={f.trim()} placeholder={spec.placeholder ?? ''} value={v} />
                              ) : spec.kind === 'file' ? (
                                <div className="filerow"><input type="text" readOnly className={f.trim()} placeholder={spec.placeholder ?? ''} value={v} /><button className="btn ghost small">clear</button></div>
                              ) : spec.kind === 'select' ? (
                                <select className={f.trim()} value="x" onChange={() => {}}><option value="x">{v || spec.placeholder || 'auto'}</option></select>
                              ) : (
                                <input type="text" readOnly className={f.trim()} placeholder={spec.placeholder ?? ''} value={v} />
                              )}
                              {spec.help ? <p className="fhelp">{spec.help}</p> : null}
                            </div>
                          );
                        })}
                      </div>
                      {hasFile ? (
                        <div className="folderrow" id="folder-toggle-row">
                          <label className="folderlbl"><input type="checkbox" id="folder-mode" readOnly checked={s.folder.on} />Run on a whole folder instead of one file (automation)</label>
                        </div>
                      ) : null}
                      {hasFile && s.folder.on ? (
                        <div className="folderfields" id="folder-fields">
                          <input type="text" id="folder-path" readOnly placeholder="Paste the folder's full path, e.g. C:\path\to\folder" value={s.folder.path} />
                          <label className="folderlbl small"><input type="checkbox" id="folder-recursive" readOnly checked={s.folder.rec} /> Recursive</label>
                        </div>
                      ) : null}
                      {tool.inputs.length ? <button id="btn-run" className={'btn primary runbtn' + hov('#btn-run')}>Run <kbd>Ctrl ↵</kbd></button> : null}
                    </div>
                    <div className="outputcol">
                      <div className="outhead">
                        <span className="lbl">Console — raw output</span>
                        <span id="t-status" className="muted">{s.status}</span>
                        <select id="chain-select" className={'chainselect' + (s.chain.open > 0 ? ' focus' : '')} value="" onChange={() => {}}><option value="">Send to…</option></select>
                        <button id="btn-copy" className="btn ghost small">Copy</button>
                        <button id="btn-save" className="btn ghost small">Save…</button>
                      </div>
                      <pre id="t-output" className={'out' + (s.output?.err ? ' err' : '')}>
                        {outLines ? outLines.map((l, i) => <span className="ln" data-i={i} key={i}>{renderFlags(l)}{i < outLines.length - 1 ? '\n' : ''}</span>) : defaultOut}
                      </pre>
                      <div className="result" id="t-result" style={{ opacity: s.result?.alpha ?? 0 }}>
                        {s.result && (s.result.remarks.length || s.result.fields.length) ? (
                          <>
                            {s.result.remarks.length ? <h4>What this result means</h4> : null}
                            {s.result.remarks.map((r, i) => <p className="remark" key={i}>{r}</p>)}
                            {s.result.fields.length ? <h4>Fields in this output, explained</h4> : null}
                            {s.result.fields.map((f, i) => (
                              <div className="fieldrow" key={i}>
                                <div><span className="fk">{f.label}</span><span className="muted"> = </span><span className="fv">{f.value}</span></div>
                                <div className="fm">{f.meaning}</div>
                              </div>
                            ))}
                          </>
                        ) : s.result ? <p className="muted">No field breakdown for this output.</p> : null}
                      </div>
                    </div>
                  </div>
                  <div className="clistrip">
                    <span className="lbl">Same result from the CLI</span>
                    <code id="t-cli">{s.cli}</code>
                    <button id="btn-copycli" className="btn ghost small">copy</button>
                  </div>
                  <div className="notesrow">
                    <label className="lbl">Your notes for this tool
                      <textarea id="t-notes" className="notes" readOnly placeholder="One line: what you tried and what worked. This is what you will re-read at hour 6." />
                    </label>
                  </div>
                </div>
              )}
            </main>

            <aside className={'drawer' + (s.drawer ? '' : ' hidden')} id="drawer">
              <div className="drawerhead">
                <strong>Help</strong>
                <button id="drawer-close" className={'btn ghost small' + hov('#drawer-close')}>close</button>
              </div>
              <div className="drawerbody" id="drawer-body">
                {s.drawer === 'guide' ? <GuideBody s={s} tools={tools} /> : null}
                {s.drawer === 'caselog' ? <CaseBody s={s} /> : null}
                {s.drawer === 'help' && tool ? <HelpBody tool={tool} /> : null}
              </div>
            </aside>
          </div>

          <footer className="statusbar">
            <div className="wallet">
              <span className="label">Flag wallet</span>
              {s.wallet.length ? (
                <span id="wallet">{s.wallet.slice(0, 4).map((f) => <span className="flagchip" key={f}>{f}</span>)}{s.wallet.length > 4 ? <span className="muted">{`+${s.wallet.length - 4} more`}</span> : null}</span>
              ) : (
                <span id="wallet" className="muted">no flags yet — any output containing flag{'{'}…{'}'} lands here automatically</span>
              )}
            </div>
            <div className="statusright">
              <span id="appstatus" className="muted">{s.appstatus}</span>
              <button id="btn-clear-wallet" className="btn ghost small">clear</button>
            </div>
          </footer>

          {s.chain.open > 0.001 ? <ChainPop s={s} tools={tools} /> : null}
          {s.dragFile ? <div className="dragchip"><span style={{ color: '#D9A441' }}>▤</span>{s.dragFile}</div> : null}
          <div className="ring" />
          <svg className="cursor" viewBox="0 0 18 24"><path d="M1 1 L1 19 L5.6 14.9 L8.8 22.2 L12 20.8 L8.9 13.7 L15 13.4 Z" fill="#F4F4F2" stroke="#111" strokeWidth="1.2" strokeLinejoin="round" /></svg>
        </div>
      </div>
      {s.chapter ? (
        <>
          <div className="chapter-scrim" style={{ opacity: s.chapter.alpha }} />
          <div className="chapter" style={{ opacity: s.chapter.alpha, transform: `translateY(${s.chapter.rise * 24}px)` }}>
            <div className="rule" />
            <div className="t">{s.chapter.text}</div>
            <div className="s">{s.chapter.sub}</div>
          </div>
        </>
      ) : null}
      <Overlay s={s} />
    </div>
  );
}

function renderFlags(line: string) {
  const parts = line.split(/(flag\{[^}\n]*\})/g);
  if (parts.length === 1) return line;
  return parts.map((p, i) => (p.startsWith('flag{') ? <span className="flag" key={i}>{p}</span> : p));
}

function GuideBody({ s, tools }: { s: UIState; tools: Map<string, Tool> }) {
  return (
    <>
      <h3>Which tool do I use?</h3>
      <p className="muted">Find your symptom, click a tool to jump straight to it. This is the map, not the per-tool explainer — open Help on a tool for that.</p>
      {GUIDE.map((sec) => (
        <div key={sec.h}>
          <h4 className="guideh">{sec.h}</h4>
          {sec.rows.map(([label, ids], i) => (
            <div className="guiderow" key={i}>
              <p className="guidep">{label}</p>
              {ids.length ? (
                <div className="guidechips">
                  {ids.map((id) => <button key={id} data-chip={id} className={'guidechip' + (s.hover === `[data-chip="${id}"]` ? ' hover' : '')}>{tools.get(id)?.title ?? id}</button>)}
                </div>
              ) : null}
            </div>
          ))}
        </div>
      ))}
    </>
  );
}

function CaseBody({ s }: { s: UIState }) {
  return (
    <>
      <h3>Case log</h3>
      <p className="muted">Every tool run lands here automatically. Add your own line for anything a tool did not produce directly — a credential, a hunch, a dead end.</p>
      <div className="caselogadd">
        <input type="text" readOnly id="case-input" placeholder="e.g. creds admin/s3cr3t from robots.txt — try on /admin next" value={s.caseInput} className={s.caseInput ? 'focus' : ''} />
        <button id="case-add" className={'btn ghost small' + (s.hover === '#case-add' ? ' hover' : '') + (s.pressed === '#case-add' ? ' pressed' : '')}>Add</button>
      </div>
      {s.caselog.length === 0 ? <p className="muted">Nothing logged yet — run a tool, or add a line above.</p> : null}
      {s.caselog.map((e, i) => (
        <div className="caselogrow" key={i} data-case={i}>
          <span className={`dot ${e.ok ? 't1' : 't3'}`} />
          <span className="cltime">{e.time}</span>
          <span className="cltitle">{e.manual ? 'note' : e.title}</span>
          <input type="text" readOnly className={'clnote' + (s.caseFocus === i ? ' clfocus' : '')} placeholder={e.manual ? '' : 'what did this find?'} value={e.note}
            style={s.caseFocus === i ? { borderColor: '#232833', background: '#16191E' } : undefined} />
        </div>
      ))}
    </>
  );
}

function HelpBody({ tool }: { tool: Tool }) {
  return (
    <>
      <h3>What it does</h3><p>{tool.what}</p>
      <h3>When to use it</h3><p>{tool.when}</p>
      <h3>What to put in</h3><p>{tool.hint}</p>
      {tool.inputs.length ? <><h3>This tool's fields</h3>{tool.inputs.map((i) => <p key={i.key}><code>{i.key}</code>{` ${i.label} — ${i.help ?? ''}`}</p>)}</> : null}
      {tool.reads ? <><h3>How to read the output</h3><pre>{tool.reads}</pre></> : null}
      {tool.example ? <><h3>Example</h3><pre>{tool.example}</pre></> : null}
      {(tool as Tool & { steps?: string }).steps ? <><h3>Playbook</h3><pre>{(tool as Tool & { steps?: string }).steps}</pre></> : null}
      <h3>Reliability</h3>
      <p>{tool.tier === 1 ? 'T1 native: implemented here in Rust and covered by the self-test. Trust it.' : tool.tier === 2 ? 'T2: works end-to-end but with fewer options. Check the output before trusting a negative.' : 'T3 guided: this build does not run it natively. It gives you the exact steps and command; run it in the Kali bridge or by hand.'}</p>
    </>
  );
}

function ChainPop({ s, tools }: { s: UIState; tools: Map<string, Tool> }) {
  const groups: { cat: string; items: Tool[] }[] = [];
  for (const c of CATS) {
    const items = [...tools.values()].filter((t) => t.category === c && t.tier !== 3);
    if (items.length) groups.push({ cat: c, items });
  }
  // a window of the real option list, starting at the group that holds the target
  const flat: { kind: 'og' | 'op'; text: string; id?: string }[] = [];
  for (const g of groups) { flat.push({ kind: 'og', text: g.cat }); for (const t of g.items) flat.push({ kind: 'op', text: t.title, id: t.id }); }
  let start = 0;
  if (s.chain.scrollTo) {
    const i = flat.findIndex((x) => x.id === s.chain.scrollTo);
    let g = i; while (g > 0 && flat[g].kind !== 'og') g--;
    start = Math.max(0, Math.min(g, i - 6));
  }
  const rows = flat.slice(start, start + 17);
  return (
    <div className="chainpop" id="chainpop" style={{ opacity: glide(s.chain.open), transform: `translateY(${(1 - glide(s.chain.open)) * -6}px)` }}>
      {rows.map((r, i) => r.kind === 'og'
        ? <div className="og" key={i}>{r.text}</div>
        : <div className={'op' + (s.chain.hover === r.id ? ' on' : '')} key={i} data-opt={r.id}>{r.text}</div>)}
    </div>
  );
}

/** The Guide's symptom-to-tool map, verbatim from ui/app.js (GUIDE). */
export const GUIDE: { h: string; rows: [string, string[]][] }[] = [
  { h: 'Any unknown file, first move', rows: [['Always run this first, in order', ['for.magic', 'for.strings', 'for.entropy', 'for.carve']]] },
  { h: 'Multi-step challenges — think in keys and locks', rows: [
    ['Every find is a key: a credential, token, path, or decoded string. Ask what lock it opens — the next tool. Write each one down in the Case log, or the chain breaks.', []],
    ['Guessing / brute-forcing with no clue? You probably missed a key upstream — re-read the description and recheck earlier finds before reaching for a wordlist.', []]] },
  { h: 'Images (PNG/JPEG/GIF/BMP)', rows: [
    ['PNG: chunks, then text chunks, then appended data, then LSB', ['for.png.chunks', 'st.png.text', 'st.append.check', 'st.lsb.auto']],
    ['JPEG: segments, then EXIF, then appended data after FFD9', ['for.jpeg.segments', 'for.exif', 'st.append.check']],
    ['QR code visible, even partial/rotated', ['st.qr.decode']]] },
  { h: 'Audio', rows: [['Spectrogram first — flags are often drawn above 8kHz', ['st.audio.spectrum']], ['Then the lowest bit of each sample', ['st.audio.lsb']]] },
  { h: 'Text blob / cipher', rows: [
    ["Don't know what it is: auto-decode chain, then letter frequency", ['enc.autodecode', 'crypto.frequency']],
    ['Looks XORed (hex, no pattern)', ['crypto.xor.single', 'crypto.xor.repeating', 'crypto.xor.crib']],
    ['Looks like a classical cipher (letters only)', ['crypto.vigenere.crack', 'crypto.substitution.solve', 'crypto.affine.brute', 'crypto.railfence.brute']]] },
  { h: 'RSA / crypto math', rows: [
    ['Small or weak n', ['crypto.rsa.factor']], ['Tiny e and short message', ['crypto.rsa.small_e']], ['phi leaked', ['crypto.rsa.known_phi']],
    ['Private exponent d looks small', ['crypto.rsa.wiener']], ['Two ciphertexts, same n, different e', ['crypto.rsa.common_modulus']]] },
  { h: 'JWT', rows: [['Always start here', ['crypto.jwt.decode']], ['Crack the HS256/384/512 secret, then forge an admin token', ['crypto.jwt.crack', 'crypto.jwt.forge']]] },
  { h: 'Web', rows: [
    ['Source disclosure first — the single most common web solve', ['web.dotfiles', 'web.robots', 'web.dir.brute']],
    ['Have a parameter in the URL?', ['web.sqli.probe', 'web.payloads']], ['Have a cookie or JWT?', ['web.cookie.decode']],
    ['Have a login form?', ['web.login.bruteforce']], ['General request tinkering / the PWN machine', ['web.request', 'web.headers.audit']]] },
  { h: 'Forensics', rows: [
    ['Packet capture', ['for.pcap.summary', 'for.pcap.http', 'for.pcap.dns', 'for.pcap.creds']],
    ['Archive / zip', ['for.archive.list', 'for.zip.extract', 'pw.zip.crack']],
    ['Lost in a huge output? Just grep for the flag shape', ['for.flag.grep', 'misc.flag.regex']]] },
  { h: 'Reversing', rows: [['Always start here, in order', ['rev.file.info', 'rev.protections', 'rev.strings.interesting', 'rev.packer.detect']]] },
  { h: 'Passwords', rows: [['Have a hash?', ['crypto.hash.identify', 'pw.crack.wordlist', 'pw.crack.mask']], ['Have an encrypted zip?', ['pw.zip.crack']], ['Need a hashcat/john command for Kali?', ['pw.hashcat.command']]] },
  { h: 'OSINT', rows: [['Domain → subdomains', ['osint.crtsh', 'osint.dns']], ['Username → where else it appears', ['osint.username']], ['Deleted/changed page', ['osint.wayback']], ['Suspicious email', ['osint.email.headers']]] },
];
