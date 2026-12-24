import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { hitInside, inBar } from './shell.ts';

interface Fake {
  parentElement: Fake | null;
  matches(sel: string): boolean;
}

function el(classes: string, parent: Fake | null = null): Fake {
  const list = classes.split(' ');
  return { parentElement: parent, matches: (sel: string) => sel.split(', ').some((s) => list.includes(s.slice(1))) };
}

test('only the player counts, not the app around it', () => {
  // The app's own `.body.top` holds the player (V101-27).
  const app = el('body top');
  const shell = el('shell', app);
  const video = el('video', shell);
  const bar = el('bar', shell);
  const button = el('ctl', bar);
  assert.equal(hitInside(video, shell, '.bar, .top'), false);
  assert.equal(hitInside(button, shell, '.bar, .top'), true);
  assert.equal(hitInside(shell, shell, '.shell'), false, 'the player itself is not a control');
  assert.equal(hitInside(null, shell, '.bar'), false);
});

test('V118-45 a press level with the bar is none on the picture, hidden controls or not', () => {
  const bar = { getBoundingClientRect: () => ({ top: 300 }) };
  assert.equal(inBar(299, bar), false);
  assert.equal(inBar(300, bar), true);
  assert.equal(inBar(380, bar), true);
  assert.equal(inBar(380, undefined), false, 'a player without a bar');
  // The frame of live, VODs and clips asks nothing else, such as whether the controls show.
  const src = readFileSync(new URL('./Shell.svelte', import.meta.url), 'utf8');
  assert.match(src, /const offPicture = \(e: MouseEvent\) => on\(e, PICTURE_SKIP\) \|\| inBar\(e\.clientY, barEl\);/);
});
