import assert from 'node:assert/strict';
import { test } from 'node:test';

import { FeedCatalogs } from './feedCatalogs.ts';

function setup() {
  const held = new Map<string, number>();
  const asked: string[][] = [];
  const f = new FeedCatalogs(
    (l) => {
      held.set(l, (held.get(l) ?? 0) + 1);
      return () => held.set(l, held.get(l)! - 1);
    },
    (ls) => asked.push(ls),
  );
  const now = () => [...held].filter(([, n]) => n > 0).map(([l]) => l);
  return { f, asked, now, held };
}

test('V118-93 a channel is asked for once, however many of its lines are drawn', () => {
  const { f, asked, held } = setup();
  f.draw(['a', 'b', 'a']);
  f.draw(['a', 'b', 'a', 'a']);
  f.draw(['a', 'b', 'c']);
  assert.deepEqual(asked, [['a', 'b'], ['c']]);
  assert.equal(held.get('a'), 1);
});

test('V118-93 channels no longer drawn are let go, all of them when the feed closes', () => {
  const { f, asked, now } = setup();
  f.draw(['a', 'b']);
  f.draw(['b']);
  assert.deepEqual(now(), ['b']);
  f.draw(['a', 'b']);
  assert.deepEqual(asked, [['a', 'b'], ['a']]);
  f.draw([]);
  assert.deepEqual(now(), []);
});
