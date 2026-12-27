import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readdirSync } from 'node:fs';

import type { EmojiStyle } from '../../../ipc/bindings/EmojiStyle.ts';
import { emojiUrl } from './emojiStyle.ts';
import { MISSING } from './missing.ts';

const STYLES = ['google', 'microsoft'] as const;
const names = readdirSync('ui/public/twemoji/64').map((f) => f.replace(/\.png$/, ''));
const char = (name: string) => String.fromCodePoint(...name.split('-').map((c) => parseInt(c, 16)));

test('V119-24 every Twemoji emoji has a picture in every style', () => {
  assert.equal(names.length, 3660);
  for (const style of ['twitter', ...STYLES] as EmojiStyle[]) {
    const lost = names.filter((n) => !existsSync(`ui/public${emojiUrl(char(n), style)}`));
    assert.deepEqual(lost, [], style);
  }
});

test('V119-24 a style holds just the Twemoji names it does not list as missing', () => {
  for (const style of STYLES) {
    const have = new Set(readdirSync(`ui/public/emoji/${style}`).map((f) => f.replace(/\.webp$/, '')));
    const missing = MISSING[style].split(' ').filter(Boolean);
    assert.deepEqual([...have, ...missing].sort(), [...names].sort(), style);
    assert.ok(missing.every((n) => !have.has(n)), style);
  }
});

test('V119-24 the style decides the picture; a missing one is Twitter’s', () => {
  assert.equal(emojiUrl('😂', 'twitter'), '/twemoji/64/1f602.png');
  assert.equal(emojiUrl('😂', 'google'), '/emoji/google/1f602.webp');
  assert.equal(emojiUrl('❤', 'microsoft'), '/emoji/microsoft/2764-fe0f.webp');
  assert.equal(emojiUrl('👍🏽', 'microsoft'), '/emoji/microsoft/1f44d-1f3fd.webp');
  assert.equal(emojiUrl('🇩🇪', 'google'), '/emoji/google/1f1e9-1f1ea.webp');
  assert.equal(emojiUrl('🇩🇪', 'microsoft'), '/twemoji/64/1f1e9-1f1ea.png');
  assert.equal(emojiUrl('😂', 'apple' as EmojiStyle), '/twemoji/64/1f602.png');
  assert.equal(emojiUrl('', 'google'), null);
});
