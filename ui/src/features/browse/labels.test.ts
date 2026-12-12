import assert from 'node:assert/strict';
import { test } from 'node:test';

import { labelChip } from './labels.ts';

test('V114-28 no labels, no chip', () => {
  assert.equal(labelChip(undefined), null);
  assert.equal(labelChip([]), null);
});

test('V114-28 one chip, the names on hover once each', () => {
  const chip = labelChip([
    { id: 'MatureGame', name: 'Mature-rated game' },
    { id: 'Gambling', name: 'Gambling' },
    { id: 'Dup', name: 'Gambling ' },
    { id: 'Empty', name: ' ' },
  ]);
  assert.deepEqual(chip, { text: 'Mature', hint: 'Mature-rated game, Gambling' });
});
