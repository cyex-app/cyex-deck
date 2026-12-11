import assert from 'node:assert/strict';
import { test } from 'node:test';

import { shieldHint, shieldItem } from './shieldMenu.ts';

test('V114-07 turning Shield Mode on only asks; turning it off runs', () => {
  let asked = 0;
  let offs = 0;
  const s = { busy: false, ask: () => asked++, off: () => offs++ };
  const on = shieldItem({ ...s, on: false });
  assert.equal(on.label, 'Turn on Shield Mode…');
  on.run?.();
  assert.deepEqual([asked, offs], [1, 0]);
  const off = shieldItem({ ...s, on: true });
  assert.equal(off.label, 'Turn off Shield Mode');
  off.run?.();
  assert.deepEqual([asked, offs], [1, 1]);
});

test('V114-07 the item is greyed while a change runs', () => {
  assert.equal(shieldItem({ on: false, busy: true, ask: () => {}, off: () => {} }).disabled, true);
});

test('V114-07 the chip names who turned it on', () => {
  assert.equal(shieldHint('Kuni'), 'Shield Mode on, turned on by Kuni.');
  assert.equal(shieldHint(null), 'Shield Mode is on.');
});
