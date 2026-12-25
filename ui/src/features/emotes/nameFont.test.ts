import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Look } from '../../ipc/bindings/Look.ts';
import { FontLoader, RETRY_MS, wornFont } from './nameFont.ts';

const look: Look = { paint: null, cyextvFont: 'pixel', badges: [] };
const on = { cyextvFonts: true };
const tick = () => new Promise<void>((r) => setTimeout(r, 0));

test('V118-97 only whole names of A-Z a-z 0-9 _ wear a font', () => {
  assert.equal(wornFont(look, 'Kuni_42', on, true), 'pixel');
  for (const n of ['くに', 'Kuni くに', 'Zoë', 'a-b', 'a b', '']) assert.equal(wornFont(look, n, on, true), null, n);
});

test('V118-97 the switch, no font, nobody', () => {
  assert.equal(wornFont(look, 'kuni', { cyextvFonts: false }, true), null);
  assert.equal(wornFont(look, 'kuni', on, false), null);
  assert.equal(wornFont({ paint: 'S1', badges: [] }, 'kuni', on, true), null);
  assert.equal(wornFont(null, 'kuni', on, true), null);
  assert.equal(wornFont(undefined, 'kuni', on, true), null);
});

test('V118-97 a font loads once, when a name first wears it', async () => {
  const loads: string[] = [];
  let redraws = 0;
  const f = new FontLoader((fam, url) => (loads.push(`${fam} ${url}`), Promise.resolve()), () => redraws++);
  f.note([{ id: 'pixel', url: 'u1' }, { id: 'slab', url: 'u2' }]);
  assert.equal(loads.length, 0, 'known, not worn: nothing loads');
  assert.equal(f.family('pixel'), null);
  assert.equal(f.family('pixel'), null);
  await tick();
  assert.equal(f.family('pixel'), 'cyex-name-pixel');
  assert.deepEqual(loads, ['cyex-name-pixel u1']);
  assert.equal(redraws, 1);
});

test('V118-97 no fonts from the server, or an unknown id: the normal font', () => {
  const f = new FontLoader(() => assert.fail('nothing to load'), () => {});
  f.note(undefined);
  assert.equal(f.family('pixel'), null);
  assert.equal(f.family(null), null);
});

test('V118-97 a failed font keeps the normal one and is asked for again a minute later', async () => {
  let t = 0, n = 0;
  const f = new FontLoader(() => (++n === 1 ? Promise.reject(new Error('offline')) : Promise.resolve()), () => {}, () => t);
  f.note([{ id: 'pixel', url: 'u1' }]);
  f.family('pixel');
  await tick();
  assert.equal(f.family('pixel'), null);
  t = RETRY_MS - 1;
  f.family('pixel');
  assert.equal(n, 1, 'not on every name');
  t = RETRY_MS;
  f.family('pixel');
  await tick();
  assert.equal(n, 2);
  assert.equal(f.family('pixel'), 'cyex-name-pixel');
});
