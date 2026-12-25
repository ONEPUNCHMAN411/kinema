/** "Marble": the launch trailer. One marble, ever larger worlds. Each scene is a composition of its own; the same with `r-` in front is small and quick, to judge movement by. */
import type { ComponentType } from 'react';
import { Composition } from '../../src/index.ts';
import { Ascend } from './ascend.tsx';
import { Attack } from './attack.tsx';
import { Bench } from './bench.tsx';
import { Burst } from './burst.tsx';
import { City } from './city.tsx';
import { Fleet } from './fleet.tsx';
import { Glass } from './glass.tsx';
import { Home } from './home.tsx';
import { Storm } from './storm.tsx';
import { Street } from './town.tsx';
import { Under } from './sea.tsx';
import { Table } from './table.tsx';
import { Title } from './title.tsx';
const Flight = (p: { samples?: number }) => <City {...p} shot="flight" />;
const Smash = (p: { samples?: number }) => <Fleet {...p} shot="smash" />;
/** Scene, and how many frames of it there are. */
export const SCENES: Array<[string, ComponentType<{ samples?: number }>, number]> = [['bench', Bench, 266], ['table', Table, 192], ['glass', Glass, 180], ['under', Under, 132], ['storm', Storm, 81], ['burst', Burst, 192], ['flight', Flight, 65], ['city', City, 280], ['street', Street, 240], ['ascend', Ascend, 136], ['fleet', Fleet, 192], ['attack', Attack, 144], ['smash', Smash, 354], ['home', Home, 180], ['title', Title, 144]];
export default function Root() { return <>{SCENES.flatMap(([id, C, n]) => [<Composition key={id} id={id} component={C as never} width={1920} height={1080} fps={24} durationInFrames={n} defaultProps={{}} />, <Composition key={`r-${id}`} id={`r-${id}`} component={C as never} width={640} height={360} fps={24} durationInFrames={n} defaultProps={{ samples: 3 }} />])}</>; }
