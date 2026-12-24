// V118-78 The small player: where the caption lies over the play button in the middle, a press
// takes the caption. Its corner buttons stay above both.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

const css = (file: string) => readFileSync(new URL(file, import.meta.url), 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
const level = (src: string, rule: string) => Number(new RegExp(`\\n\\s*${rule.replace('.', '\\.')} \\{[^}]*z-index:\\s*(\\d+)`).exec(src)?.[1]);

test('V118-78 play button < caption <= corner buttons', () => {
  const live = css('./LivePlayer.svelte');
  const overlay = css('../captions/CaptionOverlay.svelte');
  const caption = level(overlay, '.bounds.mini');
  assert.ok(caption > level(live, '.mini-play'));
  // Same level: the later one in the page is on top.
  assert.ok(caption <= level(live, '.mini-bar'));
  assert.ok(live.indexOf('<CaptionOverlay') < live.indexOf('class="mini-bar"'));
  // Only the caption itself takes presses, not the layer around it; big players keep their order.
  assert.match(overlay, /class="bounds" class:mini/);
  assert.match(overlay, /\.bounds \{[^}]*pointer-events:none/);
});
