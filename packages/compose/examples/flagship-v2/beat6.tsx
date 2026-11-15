/**
 * Beat 6, 19.0 to 22.0 s in the film (a 3.0 s comp), "Hits" (paper, ink, cobalt, paper, ink).
 * Comp id `v2-beat6`.
 *
 * Five hits at local 0.0, 0.55, 1.1, 1.65 and 2.2 s, each a different bold graphic: a colour-block
 * wipe with "frames", a giant "19", a ring that draws on, a tile grid flipping in a diagonal wave,
 * and a mint pill sliding in with "checked". Each hit cuts hard on the beat, punches 1.0 to 1.06 to
 * 1.0, enters with a 2-frame motion-blur whip (echo copies at fixed frame offsets) and keeps a
 * secondary motion running for its whole 0.55 s. Every hit's background is flat, paper, ink or cobalt.
 */

import type { ReactNode } from 'react';
import { Composition, useFrame } from '../../src/index.ts';
import { BrandFonts } from './fonts.ts';
import { DrawPath, FrameSvg, Stage, ramp } from './components/index.ts';
import { COLOR, EASE, FONT, FPS, HEIGHT, WEIGHT, WIDTH, sec } from './tokens.ts';
import { Ticker } from './extras.tsx';

const DURATION = sec(3.0); // 180 frames
const HIT_AT = [0, sec(0.55), sec(1.1), sec(1.65), sec(2.2)];
const HIT_BG = [COLOR.paper, COLOR.ink, COLOR.cobalt, COLOR.paper, COLOR.ink];
const WHIP_PX = 220;

/** Scale punch: 1.0 to 1.06 in 6 frames, back to 1.0 in 8 more, then rest. */
function punch(f: number): number {
  if (f <= 6) return 1 + 0.06 * ramp(f, 0, 6, EASE.out);
  if (f <= 14) return 1.06 - 0.06 * ramp(f, 6, 8, EASE.inOut);
  return 1;
}

/** Whip in: the hit starts WHIP_PX to the right and slides to 0 in 2 frames. */
function whipX(f: number): number {
  return WHIP_PX * (1 - ramp(f, 0, 2, EASE.out));
}

/** Hit 1: a cobalt colour block wipes across, and the word "frames" is revealed inside it. */
function HitFrames(f: number): ReactNode {
  const p = ramp(f, 0, 4, EASE.out);
  const ticks = [];
  for (let i = 0; i < 14; i++) {
    const x = (i * 150 - ((f * 14) % 150) + 1800) % 1800 + 60;
    ticks.push(<rect key={i} x={x} y={820} width={44} height={14} fill={COLOR.ink} />);
  }
  return (
    <>
      <FrameSvg width={WIDTH} height={HEIGHT}>
        <defs>
          <clipPath id="b6-h1-clip">
            <rect x={0} y={300} width={WIDTH * p} height={420} />
          </clipPath>
        </defs>
        <rect x={0} y={300} width={WIDTH * p} height={420} fill={COLOR.cobalt} />
        <g clipPath="url(#b6-h1-clip)">
          <text x={120} y={654} fontFamily={FONT.sans} fontWeight={WEIGHT.bold} fontSize={400} fill={COLOR.paper}>
            frames
          </text>
        </g>
        {ticks}
      </FrameSvg>
    </>
  );
}

/** Hit 2: a giant "19" with a cobalt rule that grows under it. */
function HitNumeral(f: number): ReactNode {
  const rule = ramp(f, 4, 28, EASE.out);
  return (
    <FrameSvg width={WIDTH} height={HEIGHT}>
      <text
        x={WIDTH / 2}
        y={HEIGHT / 2 + 250}
        textAnchor="middle"
        fontFamily={FONT.mono}
        fontWeight={WEIGHT.bold}
        fontSize={720}
        fill={COLOR.paper}
      >
        19
      </text>
      <rect x={528} y={820} width={864 * rule} height={24} fill={COLOR.cobalt} />
    </FrameSvg>
  );
}

/** Hit 3: a ring draws on, an inner ring follows, and a dot orbits the whole time. */
function HitRing(f: number): ReactNode {
  const cx = WIDTH / 2;
  const cy = HEIGHT / 2;
  const R = 300;
  const angle = -Math.PI / 2 + (f / sec(0.55)) * Math.PI * 2 * 0.9;
  const ox = cx + R * Math.cos(angle);
  const oy = cy + R * Math.sin(angle);
  const ring = `M ${cx - R} ${cy} A ${R} ${R} 0 1 0 ${cx + R} ${cy} A ${R} ${R} 0 1 0 ${cx - R} ${cy}`;
  const inner = `M ${cx - 180} ${cy} A 180 180 0 1 0 ${cx + 180} ${cy} A 180 180 0 1 0 ${cx - 180} ${cy}`;
  return (
    <FrameSvg width={WIDTH} height={HEIGHT}>
      <DrawPath d={ring} progress={ramp(f, 0, 24, EASE.inOut)} stroke={COLOR.paper} width={56} />
      <DrawPath d={inner} progress={ramp(f, 8, 20, EASE.inOut)} stroke={COLOR.ink} width={16} />
      <circle cx={ox} cy={oy} r={28} fill={COLOR.ink} />
    </FrameSvg>
  );
}

/** Hit 4: an 8 by 4 tile grid flips in a diagonal wave; a few tiles turn cobalt as they land. */
function HitTiles(f: number): ReactNode {
  const SIZE = 172;
  const GAP = 20;
  const X0 = (WIDTH - (8 * SIZE + 7 * GAP)) / 2;
  const Y0 = (HEIGHT - (4 * SIZE + 3 * GAP)) / 2;
  const tiles = [];
  for (let c = 0; c < 8; c++) {
    for (let r = 0; r < 4; r++) {
      const x = X0 + c * (SIZE + GAP);
      const y = Y0 + r * (SIZE + GAP);
      const cx = x + SIZE / 2;
      const cy = y + SIZE / 2;
      const s = ramp(f, (c + r) * 2, 12, EASE.out);
      const cobalt = (c * 3 + r) % 5 === 0 && s > 0.99;
      tiles.push(
        <rect
          key={`${c}-${r}`}
          x={x}
          y={y}
          width={SIZE}
          height={SIZE}
          rx={20}
          fill={cobalt ? COLOR.cobalt : COLOR.ink}
          transform={`translate(${cx} ${cy}) scale(1 ${s.toFixed(4)}) translate(${-cx} ${-cy})`}
        />,
      );
    }
  }
  return <FrameSvg width={WIDTH} height={HEIGHT}>{tiles}</FrameSvg>;
}

/** Hit 5: a mint pill slides in with "checked"; a check draws inside it, an outline pill follows. */
function HitPill(f: number): ReactNode {
  const LEFT = 410;
  const pillX = -1100 + (LEFT + 1100) * ramp(f, 0, 12, EASE.out);
  const ghostX = -1100 + (LEFT + 1100) * ramp(f, 4, 12, EASE.out) - 40 * (1 - ramp(f, 4, 12));
  const checkCx = pillX + 150;
  const checkCy = 540;
  const check = `M ${checkCx - 50} ${checkCy + 4} L ${checkCx - 14} ${checkCy + 40} L ${checkCx + 52} ${checkCy - 36}`;
  return (
    <>
      <FrameSvg width={WIDTH} height={HEIGHT}>
        <rect x={ghostX} y={390} width={1100} height={300} rx={150} fill="none" stroke={COLOR.paper} strokeWidth={6} opacity={0.5} />
        <rect x={pillX} y={390} width={1100} height={300} rx={150} fill={COLOR.mint} />
        <circle cx={checkCx} cy={checkCy} r={110} fill={COLOR.ink} />
        <DrawPath d={check} progress={ramp(f, 12, 12, EASE.out)} stroke={COLOR.mint} width={26} />
        <rect x={pillX} y={760} width={1100 * ramp(f, 18, 30, EASE.out)} height={10} fill={COLOR.paper} />
      </FrameSvg>
      <div
        style={{
          position: 'absolute',
          left: pillX + 300,
          top: 440,
          fontFamily: FONT.sans,
          fontWeight: WEIGHT.bold,
          fontSize: 200,
          lineHeight: 1,
          color: COLOR.ink,
          whiteSpace: 'pre',
        }}
      >
        checked
      </div>
    </>
  );
}

const HITS: Array<(f: number) => ReactNode> = [HitFrames, HitNumeral, HitRing, HitTiles, HitPill];

/** One hit: its content at local frame f, with the punch and the 2-frame whip with echo copies. */
function HitLayer({ index, f }: { index: number; f: number }) {
  const draw = HITS[index]!;
  const x = whipX(f);
  const s = punch(f);
  const wrap = (dx: number, opacity: number, key: string) => (
    <div
      key={key}
      style={{
        position: 'absolute',
        inset: 0,
        opacity,
        transform: `translateX(${dx.toFixed(1)}px) scale(${s.toFixed(4)})`,
        transformOrigin: '50% 50%',
      }}
    >
      {draw(f)}
    </div>
  );
  return (
    <>
      {f < 2 ? wrap(x + 120, 0.2, 'g2') : null}
      {f < 2 ? wrap(x + 60, 0.4, 'g1') : null}
      {wrap(x, 1, 'main')}
    </>
  );
}

function Beat6() {
  const frame = useFrame();
  let index = 0;
  for (let i = 0; i < HIT_AT.length; i++) {
    if (frame >= HIT_AT[i]!) index = i;
  }
  return (
    <>
      <BrandFonts />
      <Stage key={index} background={HIT_BG[index]!}>
        <Ticker frame={frame} y={100} color={HIT_BG[index] === COLOR.paper ? COLOR.dim : COLOR.paper} v={index % 2 ? 7 : -7} opacity={0.5} />
        <Ticker frame={frame} y={1010} color={HIT_BG[index] === COLOR.paper ? COLOR.dim : COLOR.paper} v={index % 2 ? -9 : 9} opacity={0.5} />
        <HitLayer index={index} f={frame - HIT_AT[index]!} />
      </Stage>
    </>
  );
}

export default function Root() {
  return <Composition id="v2-beat6" width={WIDTH} height={HEIGHT} fps={FPS} durationInFrames={DURATION} component={Beat6} />;
}
