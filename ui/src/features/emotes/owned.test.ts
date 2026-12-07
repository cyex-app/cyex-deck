import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { EmoteMenu } from '../../ipc/bindings/EmoteMenu';
import type { MenuEmote } from '../../ipc/bindings/MenuEmote';
import { rankNames } from './ranking.ts';
import { completionEmotes, goneKeys } from './owned.ts';

function e(provider: MenuEmote['provider'], id: string, name: string, locked: string | null = null): MenuEmote {
  return { provider, id, name, locked, tier: null, original: null, zeroWidth: false, modifier: null, unlisted: false, animated: false, size: null, owner: null, addedAt: null };
}
const seen = (provider: MenuEmote['provider'], id: string, name: string) => ({ provider, id, name, animated: false });

const menu: EmoteMenu = {
  twitch: [
    {
      id: 'c',
      title: 'Chan',
      avatar: null,
      emotes: [e('twitch', '1', 'chanHi'), e('twitch', '2', 'chanTier2', 'Tier 2 sub'), e('twitch', '3', 'otherFollow', 'Sub to use')],
    },
  ],
  twitchNote: null,
  seventv: [{ id: 's', title: 'Channel', avatar: null, emotes: [e('seventv', 'a', 'chanWow')] }],
  bttv: [],
  ffz: [],
  cyextv: [],
};

test('locked emotes never reach completion', () => {
  const names = completionEmotes(menu, []).map((x) => x.name);
  assert.deepEqual(names.sort(), ['chanHi', 'chanWow']);
  assert.deepEqual(rankNames('chan', names), ['chanHi', 'chanWow']);
  assert.deepEqual(rankNames('other', names), []);
});

test('a Twitch emote seen in chat counts only when owned', () => {
  const got = completionEmotes(menu, [seen('twitch', '9', 'strangerSub'), seen('twitch', '1', 'chanHi'), seen('seventv', 'z', 'chanSeen'), seen('twitch', '2', 'chanTier2')]);
  assert.deepEqual(got.map((x) => x.name).sort(), ['chanHi', 'chanHi', 'chanSeen', 'chanWow']);
});

test('signed out: no Twitch emotes, third party stays', () => {
  const out = { ...menu, twitch: [] };
  const got = completionEmotes(out, [seen('twitch', '9', 'strangerSub'), seen('bttv', 'b', 'okayChamp')]);
  assert.deepEqual(got.map((x) => x.name).sort(), ['chanWow', 'okayChamp']);
  assert.deepEqual(completionEmotes(null, [seen('twitch', '9', 'x')]), []);
});

test('V109-F85 names are case-sensitive: Twitch LUL and BTTV LuL both complete, an exact LUL stays', async () => {
  const both: EmoteMenu = {
    ...menu,
    seventv: [],
    twitch: [{ id: 'g', title: 'Global', avatar: null, emotes: [e('twitch', '425618', 'LUL')] }],
    bttv: [{ id: 'b', title: 'Global', avatar: null, emotes: [e('bttv', 'x1', 'LuL')] }],
  };
  const names = completionEmotes(both, []).map((x) => x.name);
  assert.deepEqual(names.sort(), ['LUL', 'LuL']);
  const { keepExact } = await import('../chat/completion.ts');
  assert.deepEqual(keepExact(rankNames('LUL', names), 'LUL', (n) => names.includes(n)), ['LUL', 'LuL']);
});

test('V113-33 an emote removed live is not offered from chat lines either', () => {
  const now: EmoteMenu = { ...menu, seventv: [{ id: 's', title: 'Channel', avatar: null, emotes: [e('seventv', 'b', 'chanNew')] }] };
  const gone = goneKeys(menu, now);
  assert.deepEqual([...gone], ['seventv:a']);
  const lines = [seen('seventv', 'a', 'chanWow'), seen('seventv', 'q', 'someoneElsesPersonal')];
  const names = completionEmotes(now, lines, gone).map((x) => x.name).sort();
  assert.deepEqual(names, ['chanHi', 'chanNew', 'someoneElsesPersonal']);
  // Put back, it's offered again.
  assert.ok(completionEmotes(menu, lines, new Set()).some((x) => x.name === 'chanWow'));
  assert.equal(goneKeys(null, now).size, 0);
});
