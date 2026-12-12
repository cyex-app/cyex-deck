import assert from 'node:assert/strict';
import { test } from 'node:test';

import { OlderLines } from './olderLines.ts';

test('V114-M42 nothing due: a jump looks once and gives up at once', async () => {
  const o = new OlderLines();
  assert.equal(o.pending, false);
  o.expect(0);
  assert.equal(await o.wait(10), true);
});

test('V114-M42 a jump waits for the open\u2019s older lines, then looks again', async () => {
  const o = new OlderLines();
  o.expect(700);
  assert.equal(o.pending, true);
  let got: boolean | undefined;
  const w = o.wait(5000).then((v) => (got = v));
  await Promise.resolve();
  assert.equal(got, undefined, 'still waiting');
  o.arrived();
  await w;
  assert.equal(got, true);
  assert.equal(o.pending, false);
  assert.equal(await o.wait(10), true, 'later jumps don\u2019t wait');
});

test('V114-M42 history that never comes: the wait ends after its time', async () => {
  const o = new OlderLines();
  o.expect(5);
  const t0 = Date.now();
  assert.equal(await o.wait(20), false);
  assert.ok(Date.now() - t0 >= 15);
  o.arrived();
  assert.equal(o.pending, false);
});
