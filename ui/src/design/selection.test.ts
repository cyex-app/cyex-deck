import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

// The owner's rule (cyex-design, "Selection"): what is picked gets a tint and the accent text, never
// a bar, an edge or an underline on one side. A full 1px ring is fine.
const PICKED = /\.(?:on|active|selected|current|picked|open)\b|aria-(?:pressed|checked|selected|current)/;
const OFF = '(?:0|0px|none|transparent)';
const SIDE = new RegExp(`(?:^|[;{\\s])border-(?:left|right|top|bottom)(?:-color|-width)?\\s*:(?!\\s*${OFF}\\s*(?:;|$|!))`);
const UNDERLINE = /text-decoration(?:-line)?\s*:[^;]*underline/;

function insetEdge(body: string) {
  for (const [, value] of body.matchAll(/box-shadow\s*:([^;]+)/g)) {
    for (const [, x, y] of value.matchAll(/inset\s+(-?[\d.]+)(?:px)?\s+(-?[\d.]+)(?:px)?/g)) if (+x || +y) return true;
  }
  return false;
}
function edges(css: string) {
  const out: string[] = [];
  for (const [, selector, body] of css.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/([^{};]+)\{([^{}]*)\}/g)) {
    // Generated marks (::before) may be ticks and knobs; they are looked at by hand.
    if (!PICKED.test(selector) || /::(?:before|after)/.test(selector)) continue;
    if (insetEdge(body) || SIDE.test(body) || UNDERLINE.test(body)) out.push(selector.trim());
  }
  return out;
}

test('the check finds bars, edges and underlines, and leaves tints and rings alone', () => {
  for (const body of ['box-shadow:inset 0 -2px var(--accent-text);', 'box-shadow: inset 3px 0 0 red', 'border-bottom: 2px solid red', 'border-left-color:red', 'text-decoration:underline 2px'])
    assert.equal(edges(`button[aria-pressed=true] {color:red;${body}}`).length, 1, body);
  for (const body of ['background:var(--accent-dim);color:var(--accent-text)', 'box-shadow:inset 0 0 0 1px red', 'border-bottom: 0', 'border-color:red'])
    assert.deepEqual(edges(`.tabs .on {${body}}`), [], body);
});

test('nothing picked is marked with a bar, an edge or an underline', () => {
  const found: string[] = [];
  for (const file of readdirSync('ui/src', { recursive: true, encoding: 'utf8' })) {
    if (!/\.(svelte|css)$/.test(file)) continue;
    const text = readFileSync(join('ui/src', file), 'utf8');
    const css = file.endsWith('.css') ? text : [...text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => m[1]).join('\n');
    for (const s of edges(css)) found.push(`${file}: ${s}`);
  }
  assert.deepEqual(found, []);
});

test('V118-83 a channel picked for multi-view is filled, never outlined', () => {
  for (const f of ['StreamCard', 'ChannelTile', 'ChannelRow']) {
    const text = readFileSync(join('ui/src/features/browse', `${f}.svelte`), 'utf8');
    const picked = [...text.matchAll(/([^{};]*\.picked[^{};]*)\{([^{}]*)\}/g)].map((m) => m[2]).join('\n');
    assert.ok(picked, f);
    assert.doesNotMatch(picked, /outline|border|box-shadow/, f);
  }
});
