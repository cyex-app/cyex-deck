import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Fragment } from '../../ipc/bindings/Fragment.ts';
import type { Layer } from '../../ipc/bindings/Layer.ts';
import { emojiCardJson, emojiLayers, emojiTip } from './emojiStack.ts';
import { maskOf } from './plainLook.ts';
import { plainText } from './text.ts';

const zw = { provider: 'seventv', id: 'Z1', name: 'RainTime' } as const;
const cz = { provider: 'cyextv', id: 'C1', name: 'Glow' } as const;
const smile: Fragment = { t: 'emoji', text: '🙂', stack: [zw, cz] };
const all = () => true;

test('V117-27 copying an emoji stack gives the emoji and the names on it', () => {
  assert.equal(plainText([smile]), '🙂 RainTime Glow');
  assert.equal(plainText([{ t: 'text', text: 'hi ' }, { t: 'emoji', text: '👍🏽', stack: [{ ...zw, post: '+o' }] }, { t: 'text', text: ' yo' }]), 'hi 👍🏽 RainTime+o yo');
});

test('V117-27 an emoji stack is never a plain run', () => {
  assert.equal(maskOf([smile], () => false, -1, all), null);
  assert.equal(maskOf([{ t: 'text', text: 'hi ' }, smile], () => false, -1, all), null);
});

test('V117-27 a layer turned off drops out; none left is the bare emoji', () => {
  assert.deepEqual(emojiLayers([zw, cz], (p) => p !== 'cyextv'), [zw]);
  assert.deepEqual(emojiLayers([zw, cz], (_, id) => id !== 'Z1'), [cz]);
  assert.deepEqual(emojiLayers([zw, cz], () => false), []);
});

test('V117-27 the tip is the emoji then the layer names', () => {
  assert.equal(emojiTip('🙂', [zw, cz]), '🙂 RainTime Glow');
  assert.equal(emojiTip('🙂', []), '🙂');
});

test('V117-27 copying an emote keeps the zero-width emotes on it', () => {
  const kekw = { t: 'emote', provider: 'seventv', id: 'k', name: 'KEKW', stack: [zw] } as Fragment;
  assert.equal(plainText([kekw, { t: 'text', text: ' lol' }]), 'KEKW RainTime lol');
});

test('V117-32 a click on an emoji stack opens the first zero-width layer, the others in its stack', () => {
  const a = { provider: 'seventv', id: 'a', name: 'PETPET', animated: true } as Layer;
  const b = { provider: 'cyextv', id: 'b', name: 'Rain', animated: false } as Layer;
  assert.equal(emojiCardJson([]), undefined);
  const card = JSON.parse(emojiCardJson([a, b]) ?? '{}');
  assert.equal(card.emote.id, 'a');
  assert.equal(card.emote.name, 'PETPET');
  assert.deepEqual(card.stack.map((l: Layer) => l.id), ['b']);
});
