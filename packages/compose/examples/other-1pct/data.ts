/** Real CTFKit data: the tool catalogue (ctfkit-cli list + show, guided playbooks from src) and the captured demo outputs. */
import TOOLS_JSON from './data/tools.json' with { type: 'json' };
import DEMOS_JSON from './data/demos.json' with { type: 'json' };
import { setTools, type Demo, type Tool } from './engine.ts';

export const LIST: Tool[] = (TOOLS_JSON as { tools: Tool[] }).tools;
export const TOOLS = new Map(LIST.map((t) => [t.id, t]));
export const DEMOS = DEMOS_JSON as unknown as Record<string, Demo & { inputs: Record<string, string> }>;
setTools(TOOLS);

/** Index of the first console line containing `needle` in a demo's output. */
export function lineOf(key: string, needle: string, from = 0): number {
  const lines = DEMOS[key].text.split('\n');
  for (let i = from; i < lines.length; i++) if (lines[i].includes(needle)) return i;
  throw new Error(`${key}: no line with "${needle}"`);
}
export function lineCount(key: string): number {
  return DEMOS[key].text.split('\n').length;
}
