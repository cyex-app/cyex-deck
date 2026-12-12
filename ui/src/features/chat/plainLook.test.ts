import assert from 'node:assert/strict';
import { test } from 'node:test';

import { plainText } from '../emotes/emoji/split.ts';
import { cardJson, isPlain, maskOf, plainLook, type EmoteFragment, type PlainView, type Seen } from './plainLook.ts';

const kappa: EmoteFragment = { t: 'emote', provider: 'twitch', id: '25', name: 'Kappa', size: [25, 28] };
const clap: EmoteFragment = { t: 'emote', provider: 'seventv', id: 'C1', name: 'Clap', animated: true, size: [29, 32] };
const v: PlainView = { theme: 'dark', still: false, dpr: 1, scale: 1, same: false };
const none: Seen = { smiley: () => undefined, small: () => undefined, loaded: () => false };

test('V114-M50 only an emote with nothing on, before or after it is plain', () => {
  assert.ok(isPlain(kappa));
  assert.ok(isPlain({ ...kappa, stack: [], codes: [], mods: 0 }));
  assert.ok(!isPlain({ ...kappa, stack: [{ provider: 'seventv', id: 'z', name: 'reckH' }] }));
  assert.ok(!isPlain({ ...kappa, mods: 2 }));
  assert.ok(!isPlain({ ...kappa, codes: ['w'] }));
  assert.ok(!isPlain({ ...kappa, pre: 'w! ' }));
  assert.ok(!isPlain({ ...kappa, post: '+w' }));
  assert.ok(!isPlain({ ...kappa, unlisted: true }));
});

test('V114-M50 a plain emote draws as ChatEmote drew it', () => {
  const l = plainLook(kappa, v, none);
  assert.equal(l.src, 'https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/1.0');
  assert.equal(l.moving, l.src);
  assert.equal(l.className, 'emote p-28');
  assert.equal(l.style, 'aspect-ratio: auto 25 / 28;');
  assert.deepEqual([l.alt, l.tip, l.hint], ['Kappa', 'Kappa', 'Twitch']);
  assert.equal(l.tipImg, 'https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/3.0');
  // Still frames, light theme, 1.5x screen (a 2x file).
  const s = plainLook(kappa, { ...v, still: true, theme: 'light', dpr: 1.5 }, none);
  assert.equal(s.src, 'https://static-cdn.jtvnw.net/emoticons/v2/25/static/light/2.0');
  assert.equal(s.tipImg, 'https://static-cdn.jtvnw.net/emoticons/v2/25/static/light/3.0');
});

test('V114-M50 a moving emote shows its still until its file is in', () => {
  const l = plainLook(clap, v, none);
  assert.equal(l.src, 'https://cdn.7tv.app/emote/C1/1x_static.webp');
  assert.equal(l.moving, 'https://cdn.7tv.app/emote/C1/1x.webp');
  assert.equal(l.className, 'emote');
  const ready = plainLook(clap, v, { ...none, loaded: (u) => u.endsWith('/1x.webp') });
  assert.equal(ready.src, ready.moving);
  // Still: the still is all it shows.
  const still = plainLook(clap, { ...v, still: true }, none);
  assert.equal(still.src, still.moving);
});

test('V114-M50 smileys and small pictures keep what their first load told', () => {
  const s = plainLook({ ...kappa, id: '1', size: undefined }, v, { ...none, smiley: () => 18 });
  assert.equal(s.className, 'emote p-28 smiley');
  assert.equal(s.style, 'aspect-ratio: auto 1 / 1; --sh: 18px;');
  const ppl: EmoteFragment = { t: 'emote', provider: 'ffz', id: '9', name: 'ppL', size: [28, 20] };
  const small = plainLook(ppl, v, none);
  assert.equal(small.className, 'emote short');
  assert.equal(small.style, 'aspect-ratio: auto 28 / 20; --eh: 0.625;');
  const seen = plainLook(ppl, v, { ...none, small: (k) => (k === 'ffz:9' ? 0.5 : undefined) });
  assert.equal(seen.style, 'aspect-ratio: auto 28 / 20; --eh: 0.5;');
  // Emote size and same height pick a bigger file.
  assert.match(plainLook(kappa, { ...v, scale: 2 }, none).src, /\/2\.0$/);
  assert.equal(plainLook({ ...kappa, provider: 'bttv' }, { ...v, same: true }, none).className, 'emote p-28');
});

test('V114-M50 the card data is the JSON the attribute held', () => {
  assert.equal(cardJson(kappa), '{"emote":{"provider":"twitch","id":"25","name":"Kappa","size":[25,28]},"stack":[]}');
  assert.equal(
    cardJson({ ...clap, stack: [{ provider: 'seventv', id: 'z', name: 'reckH' }] }, true),
    '{"emote":{"provider":"seventv","id":"C1","name":"Clap","animated":true,"size":[29,32]},"stack":[{"provider":"seventv","id":"z","name":"reckH"}],"giant":true}',
  );
});

test('V114-M50 only ASCII text skips the emoji split', () => {
  assert.ok(plainText(' look at this '));
  assert.ok(plainText(''));
  assert.ok(!plainText('nice 😀'));
  assert.ok(!plainText('über'));
});

test('V114-M50 a body of plain text and plain emotes draws in one run', () => {
  const t = (text: string) => ({ t: 'text' as const, text });
  const all = () => true;
  const no = () => false;
  assert.equal(maskOf([t('hi '), kappa, t(' '), clap], no, -1, all), '0101');
  assert.equal(maskOf([], no, -1, all), '');
  // Hidden or switched off: written as its name.
  assert.equal(maskOf([kappa, clap], no, -1, (p) => p !== 'seventv'), '10');
  // Anything else draws part by part.
  assert.equal(maskOf([t('nice 😀'), kappa], no, -1, all), null);
  assert.equal(maskOf([t('hi'), kappa], (i) => i === 0, -1, all), null);
  assert.equal(maskOf([t('look '), kappa], no, 1, all), null);
  assert.equal(maskOf([{ ...kappa, mods: 2 }], no, -1, all), null);
  assert.equal(maskOf([{ t: 'mention', text: '@a', login: 'a' }, kappa], no, -1, all), null);
});
