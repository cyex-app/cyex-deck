// V110-A35 The event lines (sub, gift, announcement…) take their colour from the highlight settings (--hl).
// V113-09 As a tint only: no coloured left bar on any line (user).
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

const css = readFileSync(new URL('./Line.svelte', import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test('V110-A35 the event line tint follows --hl, with the Twitch purple as the fallback', () => {
  const rule = css.match(/\.kind-announcement,\s*\n\s*\.kind-bits,[^{]*\{([^}]*)\}/);
  assert.ok(rule, 'the shared event-line rule');
  assert.match(rule[1], /var\(--hl, var\(--twitch\)\) 7%/);
  assert.doesNotMatch(rule[1], /border-left/);
});

test('V113-09 no coloured side bar on chat lines', () => {
  const style = css.slice(css.indexOf('<style>'));
  // Windows contrast themes keep a border: the tint is gone there.
  const outsideContrast = style.replace(/@media \(forced-colors: active\) \{[\s\S]*?\n {2}\}\n/, '');
  assert.doesNotMatch(outsideContrast, /border-left:\s*\d+px solid var\(--(?!border)/);
  assert.doesNotMatch(outsideContrast, /box-shadow:\s*inset \d+px 0 var\(--hl/);
});
