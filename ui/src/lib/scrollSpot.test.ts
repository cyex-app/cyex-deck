// Run with `npm run test:ui` (Node's built-in test runner, no extra packages).

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { type Spot, addSpotFinder, estimateIn, firstShown, spotTarget } from './scrollSpot.ts';

test('firstShown picks the first card that shows, leftmost of its row (V115-08)', () => {
  const cells = [
    // Scrolled off above.
    { key: 'a', top: -300, bottom: -20 },
    { key: 'b', top: -300, bottom: -20 },
    // Partly shown: this row is first.
    { key: 'c', top: -40, bottom: 210 },
    { key: 'd', top: -40, bottom: 210 },
    { key: 'e', top: 230, bottom: 480 },
  ];
  assert.deepEqual(firstShown(cells), { key: 'c', offset: -40 });
});

test('firstShown skips hidden cells and finds none in an empty view (V115-08)', () => {
  assert.equal(firstShown([]), null);
  assert.equal(firstShown([{ key: 'a', top: 0, bottom: 0 }]), null);
  assert.deepEqual(firstShown([{ key: 'h', top: 5, bottom: 5 }, { key: 'b', top: 12, bottom: 200 }]), { key: 'b', offset: 12 });
});

const none = { shown: () => null, estimate: () => null };

test('spotTarget: same width and the card not built yet, the offset itself (V115-08)', () => {
  const spot: Spot = { top: 12345, width: 1200, anchor: { key: 'x', offset: 30 } };
  assert.equal(spotTarget(spot, 1200, { shown: () => null, estimate: () => 999 }), 12345);
  assert.equal(spotTarget({ ...spot, anchor: null }, 800, none), 12345);
});

test('spotTarget: the built card wins, at the height it had (V115-08)', () => {
  const spot: Spot = { top: 12345, width: 1200, anchor: { key: 'x', offset: 30 } };
  // Same width, but rows measured a little differently: the card decides.
  assert.equal(spotTarget(spot, 1200, { shown: (k) => (k === 'x' ? 12400 : null), estimate: () => null }), 12370);
  // Partly scrolled off (negative offset).
  assert.equal(spotTarget({ ...spot, anchor: { key: 'x', offset: -50 } }, 1200, { shown: () => 12400, estimate: () => null }), 12450);
});

test('spotTarget after a resize: the same first card, from the list maths until it is built (V115-08)', () => {
  // 4 columns of 250 px rows became 3 columns: card 40 was in row 10, now in row 13.
  const spot: Spot = { top: 10 * 270 + 16 - 30, width: 1200, anchor: { key: 'c40', offset: 30 } };
  const estimate = (k: string) => (k === 'c40' ? 16 + 13 * 270 : null);
  assert.equal(spotTarget(spot, 900, { shown: () => null, estimate }), 16 + 13 * 270 - 30);
  // Unknown to the lists: the offset, as before.
  assert.equal(spotTarget(spot, 900, none), spot.top);
  // Never above the top.
  assert.equal(spotTarget({ top: 5, width: 1, anchor: { key: 'c', offset: 100 } }, 1, { shown: () => 10, estimate: () => null }), 0);
});

test('estimateIn asks the lists inside the view, adds their place, and stops asking once gone (V115-08)', () => {
  const inside = { id: 'in' };
  const outside = { id: 'out' };
  const root = { contains: (n: unknown) => n === inside } as unknown as Element;
  const offOut = addSpotFinder(outside as unknown as Element, () => 1);
  const offIn = addSpotFinder(inside as unknown as Element, (k) => (k === 'a' ? 500 : null));
  const top = () => 120;
  assert.equal(estimateIn(root, 'a', top), 620);
  assert.equal(estimateIn(root, 'b', top), null);
  offIn();
  assert.equal(estimateIn(root, 'a', top), null);
  offOut();
});
