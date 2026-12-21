import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Layer } from '../../ipc/bindings/Layer';
import { cardKey, heldInfo, toPrefetch } from './stackCards.ts';

const layer = (id: string): Layer => ({ provider: 'seventv', id, name: id }) as Layer;

test('V117-29 the other layers of a stack load with the card, cached ones are skipped', () => {
  const cached = new Set([cardKey('chan', layer('b'), null)]);
  const got = toPrefetch([layer('a'), layer('b'), layer('c')], (k) => cached.has(k), 'chan', null);
  assert.deepEqual(got.map((l) => l.id), ['a', 'c']);
  assert.equal(cardKey('chan', layer('a'), 'bob'), 'chan/seventv/a/bob');
});

test('V117-29 switching layers keeps the shown details until the next ones are there', () => {
  assert.equal(heldInfo(undefined, 'old'), 'old');
  assert.equal(heldInfo('new', 'old'), 'new');
  assert.equal(heldInfo(undefined, null), null);
});
