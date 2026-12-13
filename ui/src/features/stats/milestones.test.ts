import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { WatchAbout } from '../../ipc/stats.ts';
import { byGroup, groupHead, groupLists, milestoneTitle, overallLabel, progress, progressText, readFolded, saveFolded, stepText, toggleFolded } from './milestones.ts';

const ch = (key: string, login = key, name = key) => ({ key, login, name, avatar: null, secs: 0, days: 0, lastMs: 0 });
const about = (kind: string, step: number, extra: Partial<WatchAbout> = {}): WatchAbout => ({ kind, step, channel: null, category: null, ...extra });

test('progress texts per unit', () => {
  assert.equal(progressText({ have: 87 * 3600 + 20 * 60, need: 100 * 3600, unit: 'secs' }), '87h 20m of 100h');
  assert.equal(progressText({ have: 5, need: 7, unit: 'days' }), '5 of 7 days');
  assert.equal(progressText({ have: 870, need: 1000, unit: 'messages' }), '870 of 1.000 messages');
});

test('progress is clamped', () => {
  assert.equal(progress({ have: 50, need: 100, unit: 'secs' }), 50);
  assert.equal(progress({ have: 150, need: 100, unit: 'secs' }), 100);
  assert.equal(progress({ have: 5, need: 0, unit: 'secs' }), 0);
});

test('groups keep their order', () => {
  const items = [
    { id: 'a', about: about('chatChannel', 100, { channel: ch('1') }) },
    { id: 'b', about: about('all', 50) },
    { id: 'c', about: about('category', 10, { category: 'Just Chatting' }) },
    { id: 'd', about: about('channel', 25, { channel: ch('2') }) },
    { id: 'e', about: about('channel', 10, { channel: ch('1') }) },
    { id: 'f', about: about('streak', 7) },
    { id: 'g', about: about('chatAll', 1000) },
  ];
  const g = byGroup(items);
  assert.deepEqual(g.overall.map((m) => m.id), ['b', 'f', 'g']);
  assert.deepEqual(g.channels.map((m) => m.id), ['a', 'd', 'e']);
  assert.deepEqual(g.categories.map((m) => m.id), ['c']);
});

test('V115-ST27 Channels splits by kind, watch time first, each list nearest first', () => {
  const next = (id: string, kind: string, have: number, need: number, key: string) => ({
    id,
    have,
    need,
    unit: kind === 'channel' ? 'secs' : 'messages',
    about: about(kind, need, { channel: ch(key) }),
  });
  // The screenshot's mix: watch time and messages in one list.
  const items = [
    next('omlet', 'channel', 6060, 36000, 'omlet'),
    next('satxris', 'chatChannel', 2, 100, 'satxris'),
    next('cyexbot', 'chatChannel', 2, 100, 'cyexbot'),
    next('iris', 'channel', 120, 36000, 'iris'),
    next('near', 'chatChannel', 90, 100, 'near'),
  ];
  const lists = groupLists(items, 'channels', true);
  assert.deepEqual(
    lists.map((l) => [l.key, l.label, l.items.map((m) => m.id)]),
    [
      ['watch', 'Watch time', ['omlet', 'iris']],
      ['messages', 'Messages', ['near', 'satxris', 'cyexbot']],
    ],
  );
  // Only one kind: one list, still labelled; none: nothing.
  assert.deepEqual(groupLists(items.slice(1, 3), 'channels', true).map((l) => l.key), ['messages']);
  assert.deepEqual(groupLists([], 'channels', true), []);
  // Overall and Categories stay one unlabelled list; Reached keeps its order (newest first).
  const overall = [{ about: about('all', 10) }, { about: about('streak', 7) }, { about: about('chatAll', 1000) }];
  const one = groupLists(overall, 'overall', false);
  assert.equal(one.length, 1);
  assert.equal(one[0].label, null);
  assert.deepEqual(one[0].items, overall);
  const reached = [{ id: 'new', about: about('chatChannel', 100, { channel: ch('1') }) }, { id: 'old', about: about('chatChannel', 100, { channel: ch('2') }) }];
  assert.deepEqual(groupLists(reached, 'channels', false)[0].items.map((m) => m.id), ['new', 'old']);
});

test('V115-ST27 folded groups are remembered per list; anything unreadable is none', () => {
  const mem = new Map<string, string>();
  const store = { getItem: (k: string) => mem.get(k) ?? null, setItem: (k: string, v: string) => void mem.set(k, v) };
  assert.deepEqual(readFolded(store), []);
  const one = toggleFolded(readFolded(store), 'next:channels');
  saveFolded(one, store);
  assert.deepEqual(readFolded(store), ['next:channels']);
  assert.deepEqual(toggleFolded(['next:channels', 'reached:overall'], 'next:channels'), ['reached:overall']);
  mem.set('cyex.statsMilestoneGroups', '{bad');
  assert.deepEqual(readFolded(store), []);
  mem.set('cyex.statsMilestoneGroups', '[1,"reached:categories"]');
  assert.deepEqual(readFolded(store), ['reached:categories']);
  assert.deepEqual(readFolded(null), []);
  assert.equal(groupHead('Channels', 4, true), 'Channels · 4');
  assert.equal(groupHead('Channels', 1204, true), 'Channels · 1.204');
  assert.equal(groupHead('Channels', 4, false), 'Channels');
});

test('short and whole texts', () => {
  assert.equal(stepText(about('channel', 1000)), '1.000 hours');
  assert.equal(stepText(about('chatChannel', 10000)), '10.000 messages');
  assert.equal(stepText(about('streak', 30)), '30 days');
  assert.equal(overallLabel(about('chatAll', 1)), 'Messages sent');
  assert.equal(overallLabel(about('all', 1)), 'Hours watched');
  assert.equal(milestoneTitle(about('channel', 100), 'xiaoyou (小有)'), '100 hours with xiaoyou (小有)');
  assert.equal(milestoneTitle(about('chatChannel', 100), 'xQc'), "100 messages in xQc's chat");
  assert.equal(milestoneTitle(about('category', 50, { category: 'Just Chatting' }), ''), '50 hours of Just Chatting');
  assert.equal(milestoneTitle(about('all', 1000), ''), '1.000 hours watched');
});
