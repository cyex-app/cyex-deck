import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { FeedNews } from '../../ipc/bindings/FeedNews';
import type { Tab } from '../../ipc/bindings/Tab';
import { bumped, cleared, mentionNews, readElsewhere, unseen, waiting } from './feedNews.ts';

const feedTab = (feed: string) => ({ columns: [{ tiles: [{ feed }] }] }) as unknown as Tab;
const chatTab = { columns: [{ tiles: [{ feed: null }] }] } as unknown as Tab;
const news = (feed: string, added: string[], removed: string[] = []): FeedNews => ({ feed, added, removed });

test('lines in a feed nobody shows are counted (V107-H15)', () => {
  const mentions = feedTab('Mentions');
  let c = bumped({}, news('mentions', ['a/1']), [chatTab]);
  c = bumped(c, news('mentions', ['a/2']), [chatTab]);
  assert.equal(mentionNews(c, mentions), 2);
  assert.equal(mentionNews(c, chatTab), 0);
});

test('a shown feed is not counted, showing it clears the count', () => {
  const mentions = feedTab('Mentions');
  assert.deepEqual(bumped({}, news('mentions', ['a/1']), [mentions]), {});
  const c = { mentions: ['a/1', 'a/2', 'a/3'], pings: ['b/1'] };
  assert.deepEqual(cleared(c, mentions), { pings: ['b/1'] });
  assert.equal(cleared(c, chatTab), c);
});

test('only the Mentions feed lights its tab', () => {
  assert.equal(mentionNews({ pings: ['a/1', 'a/2'] }, feedTab('Pings')), 0);
});

// V116-02 The badge said 1 with nothing in the list: a line counted, then let go of (Mentions took it).
test('a line that leaves the list leaves the count', () => {
  const rows: [string, readonly string[], Pick<FeedNews, 'added' | 'removed'>, boolean, readonly string[]][] = [
    ['new line, not shown', [], { added: ['c/1'], removed: [] }, false, ['c/1']],
    ['new line, shown', [], { added: ['c/1'], removed: [] }, true, []],
    ['counted, then taken out', ['c/1'], { added: [], removed: ['c/1'] }, false, []],
    ['taken out while shown', ['c/1'], { added: [], removed: ['c/1'] }, true, []],
    ['in and out in one batch never reach here', [], { added: [], removed: [] }, false, []],
    ['a line never counted leaves', ['c/2'], { added: [], removed: ['c/1'] }, false, ['c/2']],
    ['the same line twice counts once', ['c/1'], { added: ['c/1'], removed: [] }, false, ['c/1']],
    ['one out, one in', ['c/1', 'c/2'], { added: ['c/3'], removed: ['c/1'] }, false, ['c/2', 'c/3']],
  ];
  for (const [name, prev, n, shown, want] of rows) assert.deepEqual(unseen(prev, n, shown), want, name);
  const prev = ['c/1'];
  assert.equal(unseen(prev, { added: [], removed: ['x'] }, false), prev, 'unchanged: the same array');
  const c = bumped({ mentions: ['c/1'] }, news('mentions', [], ['c/1']), [chatTab]);
  assert.deepEqual(c, {}, 'an empty count goes');
  assert.equal(mentionNews(c, feedTab('Mentions')), 0);
});

test('V118-95 lines seen in Global mentions leave the Mentions count, other feeds stay', () => {
  const c = { mentions: ['a/1', 'a/2'], pings: ['a/1'] };
  assert.deepEqual(readElsewhere(c, new Set(['a/1'])), { mentions: ['a/2'], pings: ['a/1'] });
  assert.deepEqual(readElsewhere(c, new Set(['a/1', 'a/2'])), { pings: ['a/1'] });
  assert.equal(readElsewhere(c, new Set(['z/1'])), c, 'unchanged: the same object');
  assert.deepEqual(waiting(c, feedTab('Mentions')), ['a/1', 'a/2']);
  assert.deepEqual(waiting(c, feedTab('Pings')), []);
});
