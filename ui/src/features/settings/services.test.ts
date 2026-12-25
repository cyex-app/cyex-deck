import assert from 'node:assert/strict';
import { test } from 'node:test';

import { ENTRIES } from './registry/index.ts';
import { buildIndex, search } from './search.ts';
import { PAGES } from './registry/pages.ts';
import { SERVICE_GROUPS, serviceState, servicePatches } from './services.ts';

const values = () => ({
  chat: {
    seventvEmotes: true,
    bttvEmotes: true,
    ffzEmotes: true,
    badges: { twitch: true, seventv: true, bttv: true, ffz: true, cyex: true },
    paints: { seventv: true, outlineLight: true },
    sharePresence: true,
    cyextvEmotes: true,
    cyextvCosmetics: true,
    cyextvBadges: true,
    cyextvFonts: true,
    history: true,
    historyFromLogs: true,
    linkPreviews: true,
    usercard: { sub: true, lastLive: true, verifiedBot: true, roles: true, names: true, gifter: true },
  },
  general: { updates: { check: true } },
  miner: { watchingEarns: true },
  player: { offlineScreens: 'animated' },
});

const group = (id: string) => SERVICE_GROUPS.find((g) => g.id === id)!;

test('V116-24 eight groups, the installer order', () => {
  assert.deepEqual(
    SERVICE_GROUPS.map((g) => g.id),
    ['emotes', 'presence', 'cyex', 'history', 'links', 'usercard', 'updates', 'points'],
  );
  for (const g of SERVICE_GROUPS) {
    assert.ok(g.off.startsWith('Off: '), g.id);
    assert.ok(g.off.length <= 110, `${g.id}: note short`);
    assert.ok(PAGES.some((p) => p.id === g.page), g.id);
  }
});

test('V116-24 on, off and partly on', () => {
  const v = values();
  for (const g of SERVICE_GROUPS) assert.equal(serviceState(v, g), 'on', g.id);
  v.chat.bttvEmotes = false;
  assert.equal(serviceState(v, group('emotes')), 'mixed');
  v.chat.seventvEmotes = v.chat.ffzEmotes = v.chat.badges.seventv = v.chat.badges.bttv = v.chat.badges.ffz = v.chat.paints.seventv = false;
  assert.equal(serviceState(v, group('emotes')), 'off');
  // Twitch's own badges are no part of it.
  assert.equal(v.chat.badges.twitch, true);
  // A value that isn't there (an older file) counts as not on.
  assert.equal(serviceState({}, group('updates')), 'off');
});

test('V116-24 a group switch patches only its own settings, per partition', () => {
  assert.deepEqual(servicePatches(group('emotes'), false), {
    chat: {
      seventvEmotes: false,
      bttvEmotes: false,
      ffzEmotes: false,
      badges: { seventv: false, bttv: false, ffz: false },
      paints: { seventv: false },
    },
  });
  assert.deepEqual(servicePatches(group('updates'), true), { general: { updates: { check: true } } });
  assert.deepEqual(servicePatches(group('points'), false), { miner: { watchingEarns: false } });
  assert.deepEqual(servicePatches(group('usercard'), false), {
    chat: { usercard: { sub: false, lastLive: false, verifiedBot: false, roles: false, names: false } },
  });
});

test('V118-34 offline screens go with the cyex.tv switch', () => {
  assert.deepEqual(servicePatches(group('cyex'), false).player, { offlineScreens: 'off' });
  assert.deepEqual(servicePatches(group('cyex'), true).player, { offlineScreens: 'animated' });
  const v = values();
  v.player.offlineScreens = 'still';
  assert.equal(serviceState(v, group('cyex')), 'on', 'a still picture is on too');
  v.player.offlineScreens = 'off';
  assert.equal(serviceState(v, group('cyex')), 'mixed');
});

test('V116-24/25 settings search finds Online services on About', () => {
  assert.ok(!PAGES.some((p) => (p.id as string) === 'services'), 'no page of its own');
  const docs = buildIndex([...ENTRIES], PAGES);
  for (const q of ['privacy', 'online services', 'telemetry', 'chat history', '7tv presence', 'update check']) {
    const hits = search(docs, q);
    assert.ok(
      hits.some((h) => h.page.id === 'about' && h.entry.id.startsWith('services:')),
      `"${q}" finds Online services`,
    );
  }
});
