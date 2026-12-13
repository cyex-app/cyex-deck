import assert from 'node:assert/strict';
import { test } from 'node:test';

import { type Found, makeLookups, MAX_IDS } from './lookup.ts';
import { channelAvatar, channelLabel, channelLogin, needsLookup, UNKNOWN } from './who.ts';

const tick = () => new Promise((r) => setTimeout(r, 0));

test('channel ids: one batch per tick, asked once, unknown ones stored as null', async () => {
  const found = new Map<string, Found | null>();
  const calls: string[][] = [];
  const l = makeLookups(found, new Map());
  l.channels(['1']); // no resolvers yet: nothing asked
  l.use({
    channels: async (ids) => {
      calls.push(ids);
      return ids.filter((i) => i === '1').map((id) => ({ id, login: 'xiaoyou', name: '小有', avatar: 'a.png' }));
    },
    boxArt: async () => null,
  });
  l.channels(['1', '2', '@login', '1']);
  l.channels(['2', '']);
  await tick();
  assert.deepEqual(calls, [['1', '2']]);
  assert.deepEqual(found.get('1'), { login: 'xiaoyou', name: '小有', avatar: 'a.png' });
  assert.equal(found.get('2'), null);
  l.channels(['1', '2']);
  await tick();
  assert.equal(calls.length, 1);
});

test('channel ids: large asks are split', async () => {
  const calls: number[] = [];
  const l = makeLookups(new Map(), new Map());
  l.use({ channels: async (ids) => (calls.push(ids.length), []), boxArt: async () => null });
  l.channels(Array.from({ length: MAX_IDS + 5 }, (_, i) => String(i + 1)));
  await tick();
  assert.deepEqual(calls, [MAX_IDS, 5]);
});

test('a failed lookup leaves the row unknown, not asking again', async () => {
  const found = new Map<string, Found | null>();
  let n = 0;
  const l = makeLookups(found, new Map());
  l.use({ channels: async () => (n++, Promise.reject(new Error('offline'))), boxArt: async () => null });
  l.channels(['9']);
  await tick();
  await tick();
  assert.equal(found.get('9'), null);
  l.channels(['9']);
  await tick();
  assert.equal(n, 1);
});

test('box art: once per name, two at a time, failures are null', async () => {
  const arts = new Map<string, string | null>();
  const waiting: (() => void)[] = [];
  let running = 0;
  let most = 0;
  const l = makeLookups(new Map(), arts);
  l.use({
    channels: async () => [],
    boxArt: (name) =>
      new Promise((resolve, reject) => {
        running++;
        most = Math.max(most, running);
        waiting.push(() => {
          running--;
          if (name === 'Bad') reject(new Error('x'));
          else resolve(`https://art/${name}`);
        });
      }),
  });
  for (const n of ['Just Chatting', 'Omlet', 'Bad', 'Just Chatting', null, '']) l.art(n);
  assert.equal(waiting.length, 2);
  while (waiting.length) {
    waiting.shift()?.();
    await tick();
  }
  assert.equal(most, 2);
  assert.equal(arts.get('Just Chatting'), 'https://art/Just Chatting');
  assert.equal(arts.get('Omlet'), 'https://art/Omlet');
  assert.equal(arts.get('Bad'), null);
});

test('labels never show the id', () => {
  const id = { key: '1294600497', login: '', name: '' };
  assert.ok(needsLookup(id));
  assert.equal(channelLabel(id), '');
  assert.equal(channelLabel(id, null), UNKNOWN);
  assert.equal(channelLabel(id, { login: 'xiaoyou', name: '小有', avatar: null }), 'xiaoyou (小有)');
  assert.equal(channelLabel({ key: '1', login: 'forsen', name: 'Forsen' }), 'Forsen');
  assert.equal(channelLabel({ key: '@xqc', login: '', name: '' }), 'xqc');
  assert.equal(channelLabel({ key: 'weird', login: '', name: '' }), UNKNOWN);
  assert.ok(!needsLookup({ key: '1', login: 'a', name: '' }));
  assert.equal(channelAvatar({ key: '1', login: '', name: '' }, { login: 'a', name: 'A', avatar: 'p.png' }), 'p.png');
  assert.equal(channelLogin({ key: '@xqc', login: '', name: '' }), 'xqc');
});

test('V115-ST27 a shown picture that is missing or broken is looked up, even with a name', () => {
  const chatOnly = { key: '9001', login: 'satxris', name: 'satxris' };
  assert.ok(!needsLookup(chatOnly), 'names only: the name is known');
  assert.ok(needsLookup(chatOnly, true), 'a picture is shown and none is kept');
  const kept = { ...chatOnly, avatar: 'https://old.png' };
  assert.ok(!needsLookup(kept, true));
  const broken = (u: string) => u === 'https://old.png';
  assert.ok(needsLookup(kept, true, broken), 'the kept one failed to load');
  assert.ok(!needsLookup({ key: '@satxris', login: '', name: '' }, true), 'no id to ask with');
  // The lookup's picture replaces a missing or broken one; a broken answer shows the letter.
  const found = { login: 'satxris', name: 'satxris', avatar: 'https://new.png' };
  assert.equal(channelAvatar(chatOnly, found), 'https://new.png');
  assert.equal(channelAvatar(kept, found), 'https://old.png');
  assert.equal(channelAvatar(kept, found, broken), 'https://new.png');
  assert.equal(channelAvatar(kept, { ...found, avatar: 'https://old.png' }, broken), null);
  assert.equal(channelAvatar(kept, undefined, broken), null);
});
