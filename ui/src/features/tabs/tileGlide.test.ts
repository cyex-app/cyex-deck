import assert from 'node:assert/strict';
import { test } from 'node:test';

import { glideFrom } from './tileGlide.ts';

const spot = (left: number, top: number, width: number, height: number) => ({ left, top, width, height });

test('a tile starts drawn exactly where it was', () => {
  assert.equal(glideFrom(spot(0, 0, 100, 50), spot(200, 10, 400, 100)), 'translate(-200px, -10px) scale(0.25, 0.5)');
});

test('a tile that stays, is new or has no size does not move', () => {
  assert.equal(glideFrom(spot(5, 5, 100, 50), spot(5.2, 5, 100, 50)), null);
  assert.equal(glideFrom(undefined, spot(0, 0, 100, 50)), null);
  assert.equal(glideFrom(spot(0, 0, 0, 0), spot(0, 0, 100, 50)), null);
  assert.equal(glideFrom(spot(0, 0, 100, 50), spot(0, 0, 0, 0)), null);
});
