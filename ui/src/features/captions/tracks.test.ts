import assert from 'node:assert/strict';
import { test } from 'node:test';

import { pickTrack } from './tracks.ts';

const t = (id: string, readyState = 'live') => ({ id, readyState });

test('V4 after a new source the newest track counts, the old silent ones go', () => {
  const [a, b, c] = [t('live stream'), t('rewound'), t('ended', 'ended')];
  assert.deepEqual(pickTrack([a]), { use: a, old: [] });
  assert.deepEqual(pickTrack([a, b]), { use: b, old: [a] });
  assert.deepEqual(pickTrack([a, b, c]), { use: b, old: [a, c] });
  assert.deepEqual(pickTrack([c]), { use: undefined, old: [c] });
  assert.deepEqual(pickTrack([]), { use: undefined, old: [] });
});
