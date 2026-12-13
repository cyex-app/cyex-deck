// V115-ST26 One layout: every Stats page and sub page sits in the shared column (layout.css) and
// sets no width of its own, so all sections share one left and right edge.

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

const read = (f: string) => readFileSync(new URL(f, import.meta.url), 'utf8');

const PAGES = ['Overview', 'History', 'DayPage', 'Channels', 'ChannelPage', 'Categories', 'CategoryPage', 'Streams', 'Chat', 'Milestones'];

test('every page is the shared column', () => {
  for (const p of PAGES) {
    const src = read(`${p}.svelte`);
    assert.match(src, /<div class="st-page st-col">/, p);
    const style = src.slice(src.indexOf('<style>'));
    assert.doesNotMatch(style, /\.page\s*\{/, `${p} has its own page rule`);
    // A chip may cap itself; a column-wide width (300 px and up) is layout.css's.
    assert.doesNotMatch(style, /max-width:\s*(\d{4}|[3-9]\d\d)px/, `${p} sets a width of its own`);
  }
});

test('the header sits in the same column; the widths live in layout.css', () => {
  const view = read('StatsView.svelte');
  assert.match(view, /import '\.\/layout\.css';/);
  assert.match(view, /<div class="bar st-col">/);
  const css = read('layout.css');
  for (const v of ['--st-max', '--st-gap', '--st-row', '--st-num']) assert.match(css, new RegExp(`${v}:`), v);
});
