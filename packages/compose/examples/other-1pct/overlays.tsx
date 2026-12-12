/**
 * Panels that sit over the window in film coordinates:
 *   image   a file CTFKit itself wrote (ctfkit-exports), shown as an image viewer would show it
 *   decomp  the decompiler hand-off: an illustration written for the film (labelled as such on screen)
 *   close   the closing frame: the vault's last frame, the closing line, the credits
 */

import { Img } from '../../src/index.ts';
import { GOLD, INK, MONO, MUTED, SANS, bell, glide, prog } from './look.ts';
import type { UIState } from './engine.ts';

const PANEL = '#0E1014';
const LINE = '#262B34';

export function Overlay({ s }: { s: UIState }) {
  const o = s.overlay;
  if (!o) return null;
  if (o.kind === 'image') return <ImagePanel o={o} />;
  if (o.kind === 'decomp') return <Decomp o={o} />;
  if (o.kind === 'close') return <Close o={o} />;
  return null;
}

type O = NonNullable<UIState['overlay']>;

function ImagePanel({ o }: { o: O }) {
  const rise = (1 - o.alpha) * 26;
  return (
    <div style={{ position: 'absolute', inset: 0, zIndex: 70, background: `rgba(8,9,11,${0.72 * o.alpha})` }}>
      <div style={{ position: 'absolute', left: '50%', top: '50%', transform: `translate(-50%, calc(-50% + ${rise}px))`, opacity: o.alpha,
        background: PANEL, border: `1px solid ${LINE}`, borderRadius: 8, padding: '18px 22px 20px' }}>
        <div style={{ fontFamily: MONO, fontSize: 20, color: INK, marginBottom: 4 }}>{o.title}</div>
        <div style={{ fontFamily: SANS, fontSize: 18, color: MUTED, marginBottom: 16 }}>{o.sub}</div>
        <Img src={o.src!} style={{ display: 'block', height: 560, imageRendering: 'pixelated', background: '#000', border: `1px solid ${LINE}` }} />
      </div>
    </div>
  );
}

const CODE: [string, string][] = [
  ['', 'undefined8 FUN_140001470(void)'],
  ['', '{'],
  ['', '  int iVar1;'],
  ['', '  char local_38 [32];'],
  ['', ''],
  ['', '  print_prompt("Enter the vault code: ");'],
  ['', '  read_line(local_38, 0x20);'],
  ['call', '  iVar1 = FUN_1400013a0(local_38);'],
  ['if', '  if (iVar1 != 0) {'],
  ['win', '    puts("Access Granted");'],
  ['', '    puts("flag{x0r_checks_are_reversible}");'],
  ['', '  }'],
  ['', '  else {'],
  ['', '    puts("Wrong code. Contact support@...");'],
  ['', '  }'],
  ['', '  return 0;'],
  ['', '}'],
];
const STRINGS = ['"Enter the vault code: "', '"Access Granted"', '"flag{x0r_checks_are_reversible}"', '"Wrong code. Contact {} or see {}"', '"support@vault-labs.example"'];
const RENAMES: [string, string][] = [['local_38', 'code'], ['iVar1', 'is_valid'], ['FUN_1400013a0', 'check_code']];

function Decomp({ o }: { o: O }) {
  const t = o.t;
  const k = (a: number, d = 0.5) => glide(prog(t, a, d));
  // beats inside the overlay (seconds from its start), tuned to the Part 6 narration
  const T = { strings: 1.0, win: 7.5, xref: 11.0, trace: 15.5, rename: 20.0, ...(o.title ? JSON.parse(o.title) : {}) } as Record<string, number>;
  const renamed = RENAMES.map((_, i) => k(T.rename + 1.2 + i * 1.6, 0.35));
  const sub = (line: string) => {
    let out = line;
    RENAMES.forEach(([a, b], i) => { if (renamed[i] > 0.5) out = out.split(a).join(b); });
    return out;
  };
  const hl = (tag: string) => {
    if (tag === 'win') return k(T.win) * (1 - k(T.trace + 3.5));
    if (tag === 'if' || tag === 'call') return k(T.trace + (tag === 'if' ? 0 : 1.2)) * (1 - k(T.rename + 0.5));
    return 0;
  };
  return (
    <div style={{ position: 'absolute', inset: 0, zIndex: 70, background: `rgba(8,9,11,${0.86 * o.alpha})`, opacity: o.alpha }}>
      <div style={{ position: 'absolute', left: 150, top: 120, fontFamily: SANS, fontSize: 22, color: MUTED }}>
        Decompiler view · an illustration of the hand-off, written for this film (not CTFKit output)
      </div>
      <div style={{ position: 'absolute', left: 150, top: 176, width: 470, height: 760, background: PANEL, border: `1px solid ${LINE}`, borderRadius: 6, padding: '16px 18px', transform: `translateY(${(1 - k(0, 0.6)) * 24}px)` }}>
        <div style={{ fontFamily: SANS, fontSize: 18, color: MUTED, marginBottom: 14 }}>Defined Strings</div>
        {STRINGS.map((x, i) => {
          const on = i === 1 ? k(T.win) * (1 - k(T.xref + 2.5)) : 0;
          return <div key={i} style={{ fontFamily: MONO, fontSize: 19, color: INK, padding: '7px 10px', borderRadius: 4, marginBottom: 4, outline: on > 0.01 ? `1.5px solid rgba(217,164,65,${on})` : 'none' }}>{x}</div>;
        })}
        <div style={{ marginTop: 26, fontFamily: SANS, fontSize: 18, color: MUTED, opacity: k(T.xref) }}>References to "Access Granted"</div>
        <div style={{ fontFamily: MONO, fontSize: 19, color: GOLD, padding: '7px 10px', opacity: k(T.xref + 0.4) }}>FUN_140001470 : 0x1400014f2</div>
      </div>
      <div style={{ position: 'absolute', left: 660, top: 176, width: 1110, height: 760, background: PANEL, border: `1px solid ${LINE}`, borderRadius: 6, padding: '16px 22px', transform: `translateY(${(1 - k(0.25, 0.6)) * 24}px)` }}>
        <div style={{ fontFamily: SANS, fontSize: 18, color: MUTED, marginBottom: 14 }}>Decompile: {renamed[2] > 0.5 ? 'main' : 'FUN_140001470'}</div>
        {CODE.map(([tag, line], i) => {
          const h = hl(tag);
          return (
            <div key={i} style={{ fontFamily: MONO, fontSize: 22, lineHeight: '38px', color: INK, whiteSpace: 'pre', padding: '0 8px', borderRadius: 4, outline: h > 0.01 ? `1.5px solid rgba(217,164,65,${h})` : 'none' }}>
              {sub(line) || ' '}
            </div>
          );
        })}
      </div>
    </div>
  );
}

function Close({ o }: { o: O }) {
  const t = o.t;
  const push = 1 + 0.035 * bell(prog(t, 0, 26));
  const line = glide(prog(t, 17.8, 0.9));
  const credits = glide(prog(t, 20.6, 0.8));
  return (
    <div style={{ position: 'absolute', inset: 0, zIndex: 80, background: '#070708' }}>
      <Img src="assets/vault/p10_last.png" style={{ position: 'absolute', inset: 0, width: 1920, height: 1080, transform: `scale(${push})`, transformOrigin: '50% 46%' }} />
      <div style={{ position: 'absolute', left: 0, right: 0, top: 815, textAlign: 'center', opacity: line, transform: `translateY(${(1 - line) * 22}px)` }}>
        <div style={{ fontFamily: SANS, fontWeight: 600, fontSize: 64, letterSpacing: '-0.02em', color: INK }}>Recognize faster. Never guess blind.</div>
      </div>
      <div style={{ position: 'absolute', left: 0, right: 0, top: 928, textAlign: 'center', opacity: credits, fontFamily: MONO, fontSize: 19, color: MUTED, lineHeight: 1.6 }}>
        <div>CTFKit · narration Kokoro-82M (bm_george) · type Inter and JetBrains Mono (SIL OFL 1.1)</div>
        <div>Music: "Vestigium" by Vrymaa (CC0) · Sound: qubodup, Jummit, mccreery, jordivburgel (CC0)</div>
        <div>Made with Kinema</div>
      </div>
    </div>
  );
}
