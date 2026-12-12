import assert from 'node:assert/strict';
import { test } from 'node:test';

import { betAmount, betExample } from './betExample.ts';

const o = { percent: 5, maxPoints: 50_000, keep: 0 };

test('V114-52 percent of the balance', () => {
  assert.equal(betAmount(o, 10_000), 500);
  assert.equal(betExample(o), 'With 10.000 points on a channel, it bets 500.');
});

test('V114-52 the most points caps it', () => {
  assert.equal(betAmount({ ...o, maxPoints: 200 }, 10_000), 200);
});

test('V114-52 under 10 points it skips', () => {
  const small = { ...o, percent: 1, maxPoints: 5 };
  assert.equal(betAmount(small, 10_000), 0);
  assert.equal(betExample(small), 'Under Twitch’s 10 point minimum, so it skips the bet.');
  assert.equal(betAmount({ ...o, percent: 1 }, 500), 0);
});

test('V114-52 at or under keep it bets nothing', () => {
  assert.equal(betAmount({ ...o, keep: 10_000 }, 10_000), 0);
  assert.equal(betExample({ ...o, keep: 12_000 }), 'With 10.000 points it keeps them all.');
  assert.equal(betAmount({ ...o, keep: 9_999 }, 10_000), 500);
});
