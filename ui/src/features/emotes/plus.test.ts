import assert from 'node:assert/strict';
import { test } from 'node:test';

import { PLUS_CODES, plusCompletions, plusLook, plusNames } from './plus.ts';

const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-9, `${a} is not ${b}`);

test('V114-43 no codes draw nothing', () => {
  assert.deepEqual(plusLook(undefined, 1), { classes: '', ratio: null, height: 1, animation: '' });
  assert.equal(plusLook([], 2).ratio, null);
});

test('V114-43 sizes as cyex.tv: wide doubles, tall 1.6, small 0.6, multiplied', () => {
  const w = plusLook(['w'], 1);
  assert.equal(w.ratio, 2);
  assert.equal(w.height, 1);
  assert.equal(w.classes, 'tvm-fill');
  assert.equal(plusLook(['w'], 1.5).ratio, 3);
  const t = plusLook(['t'], 1);
  assert.equal(t.height, 1.6);
  near(t.ratio ?? 0, 1 / 1.6);
  const sm = plusLook(['sm'], 1);
  assert.equal(sm.ratio, null);
  assert.equal(sm.height, 0.6);
  assert.equal(sm.classes, '');
  // Wide and small: 1.2 times as wide, 0.6 times as tall.
  const ws = plusLook(['w', 'sm'], 1);
  near(ws.height * (ws.ratio ?? 1), 1.2);
  assert.equal(ws.height, 0.6);
});

test('V114-43 flips, ghost and the moving ones with cyex.tv timings', () => {
  assert.equal(plusLook(['f', 'fv', 'g'], 1).classes, 'tvm-f tvm-fv tvm-g');
  const fr = plusLook(['f', 'rb'], 1);
  assert.equal(fr.classes, 'tvm-f');
  assert.equal(fr.animation, 'emote-tv-rainbow 3s steps(90) infinite');
  assert.equal(plusLook(['s', 'sh'], 1).animation, 'emote-tv-spin 2s steps(120) infinite, emote-tv-shake 0.5s steps(1, end) infinite');
});

test('V114-43 the moving ones divide the C7 clock and their keyframes exist', async () => {
  const { MOD_CYCLE_MS } = await import('./phase.ts');
  for (const s of [2, 0.5, 3]) assert.equal(MOD_CYCLE_MS % (s * 1000), 0);
  const { readFileSync } = await import('node:fs');
  const css = readFileSync(new URL('../../design/emotes.css', import.meta.url), 'utf8');
  for (const k of ['emote-tv-spin', 'emote-tv-shake', 'emote-tv-rainbow']) assert.ok(css.includes(`@keyframes ${k} `), k);
  for (const c of ['tvm-fill', 'tvm-f', 'tvm-fv', 'tvm-g', 'tvm-over']) assert.ok(css.includes(`.${c}`), c);
});

test('V114-43 names for the tip, Over included', () => {
  assert.equal(plusNames(['f', 'w']), 'Wide, Flip');
  assert.equal(plusNames(['sm'], true), 'Small, Over');
  assert.equal(plusNames(undefined), '');
});

test('V114-43 the ten codes, three moving', () => {
  assert.deepEqual(
    PLUS_CODES.map((m) => m.code),
    ['w', 't', 'f', 'fv', 'sm', 'g', 'o', 's', 'sh', 'rb'],
  );
  assert.deepEqual(
    PLUS_CODES.filter((m) => m.moving).map((m) => m.code),
    ['s', 'sh', 'rb'],
  );
});

const isEmote = (n: string) => n === 'KEKW';
const words = (w: string) => plusCompletions(w, isEmote).map((c) => c.word);

test('V114-43 completion offers the codes after an emote and a plus', () => {
  assert.equal(words('KEKW+').length, 10);
  assert.deepEqual(plusCompletions('KEKW+r', isEmote), [{ word: 'KEKW+rb', name: 'Rainbow' }]);
  assert.deepEqual(words('KEKW+f'), ['KEKW+f', 'KEKW+fv']);
});

test('V114-43 completion leaves out typed codes and stops at three', () => {
  assert.ok(!words('KEKW+w+').includes('KEKW+w+w'));
  assert.deepEqual(words('KEKW+w+f+g+'), []);
});

test('V114-43 no completion without an emote, with a bad code or no base', () => {
  for (const w of ['nope+', 'KEKW+zz+', '+w', 'KEKW']) assert.deepEqual(words(w), [], w);
});
