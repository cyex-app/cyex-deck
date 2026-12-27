import assert from 'node:assert/strict';
import { test } from 'node:test';
import { bend, DARK, draw, edgeAt, LIGHT, type Look, ROUNDED, SHARP, tint } from './glassMap.ts';

test('V119-12 the edge bends, the middle lets the picture through as it is', () => {
  for (const c of [ROUNDED, SHARP]) {
    assert.ok(bend(0.5, c) > 0.6);
    assert.equal(bend(c.band, c), 0);
    assert.ok(Math.abs(tint(0, c) - c.edge) < 1e-9 && tint(c.fade, c) === 1);
    const { lens, soft } = draw(240, 200, c, [10, 20, 30], DARK);
    const at = (x: number, y: number, k: number, from = lens) => from[(y * 240 + x) * 4 + k];
    assert.deepEqual([at(120, 100, 0), at(120, 100, 1)], [128, 128]);
    assert.ok(at(1, 100, 0) > 190 && at(238, 100, 0) < 66, 'left and right bend inwards');
    assert.ok(at(120, 1, 1) > 190 && at(120, 198, 1) < 66, 'top and bottom too');
    assert.deepEqual([0, 1, 2, 3].map((k) => at(120, 100, k, soft)), [10, 20, 30, 204]);
    assert.ok(at(1, 100, 3, soft) < 130, 'clearer at the edge');
  }
});

// The owner, 2026/12/27: no harsh line across the corner where two bevels meet.
test('V119-12 the bend turns a corner without a crease', () => {
  for (const c of [ROUNDED, SHARP]) {
    const { lens } = draw(240, 200, c, [0, 0, 0], DARK);
    let worst = 0;
    // Across the diagonal, a few px inside the outline: neighbours never jump.
    for (let y = 5; y < 40; y++) for (let x = 5; x < 40; x++) {
      const p = (y * 240 + x) * 4;
      if (edgeAt(x + 0.5 - 120, y + 0.5 - 100, 240, 200, c).inside < 2) continue;
      for (const q of [p + 4, p + 960]) worst = Math.max(worst, Math.abs(lens[p] - lens[q]), Math.abs(lens[p + 1] - lens[q + 1]));
    }
    assert.ok(worst < 26, `largest step ${worst}`);
  }
});

test('V119-12 a pane smaller than its bevel still draws', () => {
  const { lens } = draw(20, 12, ROUNDED, [0, 0, 0], DARK);
  assert.ok(lens.every((v) => Number.isFinite(v)));
});

// Muted text over a white picture (dark) and a black one (light), where the tint is full: the rows
// stand in there, and the light from the top is counted at its strongest.
test('V119-12 text stays readable over any picture', () => {
  const lin = (v: number) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  const lum = (h: string) => [0.2126, 0.7152, 0.0722].reduce((s, w, i) => s + w * lin(parseInt(h.slice(i * 2, i * 2 + 2), 16) / 255), 0);
  const ratio = (a: number, b: number) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
  const seen = (l: Look, picture: number, base: number, shine: number) => {
    const under = Math.min(255, Math.max(0, ((picture - 127.5) * l.contrast + 127.5) * l.brightness));
    return lin((255 * shine + (1 - shine) * (base * l.tint + under * (1 - l.tint))) / 255);
  };
  assert.ok(ratio(lum('b4b5bb'), seen(DARK, 255, 27, DARK.shine * 0.8)) >= 4.5, `dark ${ratio(lum('b4b5bb'), seen(DARK, 255, 27, DARK.shine * 0.8))}`);
  assert.ok(ratio(lum('4f515a'), seen(LIGHT, 0, 255, 0)) >= 4.5, `light ${ratio(lum('4f515a'), seen(LIGHT, 0, 255, 0))}`);
});
