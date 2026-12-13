import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { WatchAbout } from '../../ipc/stats.ts';
import { byGroup, milestoneTitle, overallLabel, perChannel, progress, progressText, stepText } from './milestones.ts';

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

test('groups keep their order; a channel bundles watch time before chat', () => {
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
  const bundles = perChannel(g.channels);
  assert.deepEqual(bundles.map((b) => [b.key, b.items.map((m) => m.id)]), [['1', ['e', 'a']], ['2', ['d']]]);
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
