import assert from 'node:assert/strict';
import { test } from 'node:test';

import { isWatched, watchedIn, withoutWatched, withWatched } from './watched.ts';

const er = { id: '1', name: 'Elden Ring' };

test('a category is watched by name, in any case', () => {
  assert.equal(isWatched([er], 'elden ring '), true);
  assert.equal(isWatched([er], 'Chess'), false);
  assert.equal(isWatched([er], null), false);
  assert.equal(isWatched([], 'Elden Ring'), false);
});

test('a tab shows the first watched category of its live tiles', () => {
  assert.equal(watchedIn([er], [undefined, 'Chess', 'Elden Ring']), 'Elden Ring');
  assert.equal(watchedIn([er], ['Chess', null]), null);
});

test('adding skips repeats and keeps the newest when full', () => {
  assert.deepEqual(withWatched([er], { id: '1', name: 'x' }), [er]);
  assert.deepEqual(withWatched([er], { id: '2', name: 'ELDEN RING' }), [er]);
  assert.deepEqual(withWatched([er], { id: '', name: 'x' }), [er]);
  assert.deepEqual(withWatched([er], { id: '2', name: 'Chess' }, 2).map((c) => c.id), ['1', '2']);
  assert.deepEqual(withWatched([er], { id: '2', name: 'Chess' }, 1).map((c) => c.id), ['2']);
  assert.deepEqual(withoutWatched([er], '1'), []);
});
