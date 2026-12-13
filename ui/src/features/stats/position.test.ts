import assert from 'node:assert/strict';
import { test } from 'node:test';

import { livePosition } from './position.ts';

const START = '2026-12-13T10:00:00Z';
const t0 = Date.parse(START);

test('rewound: the rewind position wins', () => {
  assert.equal(livePosition({ playingDate: t0 + 99_000, behind: 0 }, { inVod: true, pos: 3720 }, START, t0 + 9_000_000), 3720);
});

test('frame date when there is one', () => {
  assert.equal(livePosition({ playingDate: t0 + 600_000, behind: 5 }, { inVod: false, pos: 0 }, START, t0 + 610_000), 600);
});

test('else now minus start minus behind', () => {
  assert.equal(livePosition({ playingDate: null, behind: 8 }, null, START, t0 + 100_000), 92);
  assert.equal(livePosition(null, null, START, t0 + 100_000), 100);
  assert.equal(livePosition(null, null, START, t0 - 5_000), 0);
});

test('no start, no position', () => {
  assert.equal(livePosition(null, null, null, t0), null);
  assert.equal(livePosition(null, null, 'garbage', t0), null);
});
