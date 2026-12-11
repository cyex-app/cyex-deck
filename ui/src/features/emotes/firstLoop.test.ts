import assert from 'node:assert/strict';
import { test } from 'node:test';

// A stand-in for the page's Image: loads when told to.
const made: { src: string; onload: (() => void) | null; onerror: (() => void) | null }[] = [];
(globalThis as { Image?: unknown }).Image = class {
  src = '';
  onload: (() => void) | null = null;
  onerror: (() => void) | null = null;
  constructor() {
    made.push(this);
  }
};

const { fetchMoving, firstLoop } = await import('./firstLoop.svelte.ts');

test('V114-02 a moving emote shows its still until its file is in', () => {
  assert.equal(firstLoop('a.webp', 'a_static.webp'), 'a_static.webp');
  fetchMoving('a.webp');
  fetchMoving('a.webp');
  assert.equal(made.length, 1, 'loaded once');
  assert.equal(made[0].src, 'a.webp');
  assert.equal(firstLoop('a.webp', 'a_static.webp'), 'a_static.webp', 'still while loading');
  made[0].onload?.();
  assert.equal(firstLoop('a.webp', 'a_static.webp'), 'a.webp');
  fetchMoving('a.webp');
  assert.equal(made.length, 1, 'not loaded again');
});

test('V114-02 a failed load hands over; a still emote is never held', () => {
  fetchMoving('b.webp');
  made.at(-1)?.onerror?.();
  assert.equal(firstLoop('b.webp', 'b_static.webp'), 'b.webp');
  assert.equal(firstLoop('c.webp', 'c.webp'), 'c.webp');
});

test('V114 past the cap only the older half goes; newer moving emotes keep playing', async () => {
  const { MAX } = await import('./firstLoop.svelte.ts');
  for (let i = 0; i < MAX + 1; i++) {
    fetchMoving(`cap${i}.webp`);
    made.at(-1)?.onload?.();
  }
  assert.equal(firstLoop(`cap${MAX}.webp`, 's'), `cap${MAX}.webp`, 'the newest is in');
  assert.equal(firstLoop(`cap${MAX - 1}.webp`, 's'), `cap${MAX - 1}.webp`, 'one loaded just before the cap stays');
  assert.equal(firstLoop('cap0.webp', 's'), 's', 'the oldest went');
});
