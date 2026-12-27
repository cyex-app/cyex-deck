import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

// The owner's rule (cyex-design, "Selection"): what is picked gets a tint and the accent text, never
// a bar, an edge, a ring, an outline or an underline (V119-18: rings too). Focus, more contrast and
// forced colours keep theirs.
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
/** A ring round the whole thing: an outline, a spread shadow, or a border in a strong colour. */
const RING = /(?:^|[;{\s])outline\s*:(?!\s*(?:0|none)\b)|box-shadow\s*:[^;]*\b0\s+0\s+0\s+[1-9]|border(?:-color)?\s*:[^;]*var\(--(?:accent-border|accent-line|border-strong|text)\)/;
/** `css` without its forced-colors and more-contrast blocks. */
function plain(css: string) {
  let out = '';
  let at = 0;
  for (const m of css.matchAll(/@media[^{]*(?:forced-colors|prefers-contrast)[^{]*\{/g)) {
    if (m.index < at) continue;
    out += css.slice(at, m.index);
    let depth = 1;
    at = m.index + m[0].length;
    for (; depth && at < css.length; at++) depth += css[at] === '{' ? 1 : css[at] === '}' ? -1 : 0;
  }
  return out + css.slice(at);
}
/** Marks that are a control of their own (tick box, radio dot), not an edge on what is picked. */
const MARK = /\.(?:dot|cx-box|knob|box)\b[^,]*$/;

function edges(css: string) {
  const out: string[] = [];
  for (const [, selector, body] of plain(css.replace(/\/\*[\s\S]*?\*\//g, '')).matchAll(/([^{};]+)\{([^{}]*)\}/g)) {
    // Generated marks (::before) may be ticks and knobs; they are looked at by hand.
    if (!PICKED.test(selector) || /::(?:before|after)/.test(selector)) continue;
    // The ring of keyboard focus stays (`--focus-ring`).
    const ring = RING.test(body.replace(/[^;]*var\(--focus-ring\)[^;]*/g, '')) && !/:focus|:not\([^)]*\.on/.test(selector) && !MARK.test(selector.trim());
    if (ring || insetEdge(body) || SIDE.test(body) || UNDERLINE.test(body)) out.push(selector.trim());
  }
  return out;
}

test('the check finds bars, edges and underlines, and leaves tints alone', () => {
  for (const body of ['box-shadow:inset 0 -2px var(--accent-text);', 'box-shadow: inset 3px 0 0 red', 'border-bottom: 2px solid red', 'border-left-color:red', 'text-decoration:underline 2px', 'box-shadow:inset 0 0 0 1px red', 'outline:2px solid red', 'border-color:var(--accent-border)'])
    assert.equal(edges(`button[aria-pressed=true] {color:red;${body}}`).length, 1, body);
  for (const body of ['background:var(--accent-dim);color:var(--accent-text)', 'border-bottom: 0', 'border-color:var(--pick-edge)', 'outline: none'])
    assert.deepEqual(edges(`.tabs .on {${body}}`), [], body);
});

test('nothing picked is marked with a bar, an edge, a ring or an underline', () => {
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
