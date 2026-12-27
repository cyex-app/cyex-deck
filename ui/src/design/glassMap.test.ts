import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { ownNameColor } from '../features/chat/ownColor.ts';
import { bend, contrast, DARK, draw, edgeAt, frost, frostEdge, hardNames, LIGHT, type Look, PICTURES, PIECE, ringAt, ringCut, ringPieces, ringPoint, ROUNDED, seen, SHARP, STRENGTH, tint } from './glassMap.ts';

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

const hex = (h: string) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
const mix = (a: number[], b: number[], k: number) => a.map((v, i) => v * k + b[i] * (1 - k));
/** Every built-in theme's colours, from the Rust source, and the two bases'. */
const THEMES = [
  ...[...readFileSync(new URL('../../../crates/settings/src/schema/builtin_themes.rs', import.meta.url), 'utf8').matchAll(/Theme::(Dark|Light),([\s\S]*?)\],\s*\)/g)].map((m) => ({
    light: m[1] === 'Light',
    c: Object.fromEntries([...m[2].matchAll(/\("(\w+)", "(#\w{6})"\)/g)].map((x) => [x[1], hex(x[2])])) as Record<string, number[]>,
  })),
  { light: false, c: { bg: hex('#1e1f23'), elevated: hex('#2f3037'), text: hex('#e8e8ea'), muted: hex('#b4b5bb') } },
  { light: true, c: { bg: hex('#f3f3f4'), elevated: hex('#ffffff'), text: hex('#1b1c20'), muted: hex('#4f515a') } },
];
/** As in glass.css and tokens.css: --veil, --g-muted, --g-dim, --g-red; a fill inside is a 15th of white or black. */
const look = ({ light, c }: (typeof THEMES)[number], kind: 'small' | 'panel' | 'veil' | 'page' | 'lines') => ({
  light,
  page: c.bg,
  pane: kind === 'page' || kind === 'lines' ? c.bg : c.elevated,
  veil: kind === 'page' || kind === 'lines' || kind === 'veil' ? (light ? { rgb: [20, 22, 30], alpha: 0.16 } : { rgb: [14, 15, 18], alpha: 0.34 }) : undefined,
  texts: [
    { rgb: c.text, fill: 2 / 15 },
    { rgb: mix(c.muted, c.text, 0.6), fill: 2 / 15 },
    { rgb: c.muted, fill: 1 / 15 },
    { rgb: mix(hex(light ? '#c1352f' : '#ff6b6b'), c.text, 0.75), fill: 0 },
  ],
});
const KINDS = ['small', 'panel', 'veil', 'page'] as const;

test('V119-30 every text on a frosted pane reads over any picture, in every theme', () => {
  assert.ok(THEMES.length >= 9, String(THEMES.length));
  let least = 99;
  for (const theme of THEMES) for (const kind of KINDS) {
    const o = look(theme, kind);
    const ring = ringAt(STRENGTH[kind].text, STRENGTH[kind].band);
    const m = frost(o);
    const e = frostEdge(o, m, ring);
    // With `ring` of the bent edge left there.
    const at = (p: number[], ring = 0) => mix(seen(o, e, p), seen(o, m, p), ring);
    for (const p of PICTURES) for (const t of o.texts) {
      const inside = contrast(t.rgb, at(p).map((x) => x * (1 - t.fill) + (o.light ? 0 : 255) * t.fill));
      assert.ok(inside >= 4.49, `${kind} ${o.pane} over ${p}: ${inside}`);
      const edge = contrast(t.rgb, at(p, ring));
      assert.ok(edge >= 4.49, `${kind} ${o.pane} at the edge over ${p}: ${edge}`);
      least = Math.min(least, inside, edge);
    }
    // And it is glass: black and white behind it are far apart, colour stays colour.
    assert.ok(seen(o, e, o.light ? [0, 0, 0] : [255, 255, 255])[1] * (o.light ? -1 : 1) >= (o.light ? -205 : 100), `${kind} ${o.pane}: a clear edge`);
    const [black, white, red] = [[0, 0, 0], [255, 255, 255], [255, 0, 0]].map((p) => at(p));
    assert.ok(white[1] - black[1] >= 19, `${kind} ${o.pane}: ${black} to ${white}`);
    assert.ok(red[0] - red[1] >= 25, `${kind} ${o.pane}: ${red}`);
  }
  console.log(`least contrast ${least.toFixed(2)}`);
});

test('V119-30 the edge of a large pane: pieces that join, a flat middle', () => {
  for (const kind of KINDS) for (const rounded of [true, false]) {
    const pieces = ringPieces(ringCut(rounded, STRENGTH[kind].band));
    assert.equal(pieces.length, 8);
    const of = (col: number, row: number) => pieces.find((p) => p.col === col && p.row === row)!;
    const px = (p: { w: number; px: Uint8ClampedArray }, x: number, y: number) => [...p.px.slice((y * p.w + x) * 4, (y * p.w + x) * 4 + 3)];
    for (let y = 0; y < PIECE; y++) {
      const [a, b] = [px(of(0, 0), PIECE - 1, y), px(of(1, 0), 0, y)];
      assert.ok(a.every((v, i) => Math.abs(v - b[i]) <= 6), `${kind} top, ${y}: ${a} and ${b}`);
    }
    assert.ok(px(of(0, 1), 0, 0)[0] !== 128 && px(of(1, 0), 0, 0)[1] !== 128);
    assert.ok(px(of(1, 0), 0, 0)[2] > 220 && px(of(1, 0), 0, PIECE - 1)[2] === 0);
  }
});

// The owner on Sharp, 2026/12/27: the corners look weird. The bend jumped by 60 of 255 inside them.
test('V119-35 a Sharp corner: light and bend run on as along the sides, nothing jumps', () => {
  for (const kind of KINDS) for (const rounded of [true, false]) {
    const c = ringCut(rounded, STRENGTH[kind].band);
    const corner = ringPieces(c).find((p) => !p.col && !p.row)!;
    // Rounded: past its outline there is no pane to see.
    const on = (x: number, y: number) => !rounded || edgeAt(x + 0.5 - 100, y + 0.5 - 100, 200, 200, c).inside > 1;
    // Along a side the bend itself takes steps, the steeper the narrower it is.
    const side = Math.max(...Array.from({ length: PIECE - 1 }, (_, i) => Math.abs(bend(i + 0.5, c) - bend(i + 1.5, c)) * 127));
    for (let y = 0; y < PIECE - 1; y++) for (let x = 0; x < PIECE - 1; x++) for (const to of [4, PIECE * 4]) for (const q of [0, 1]) {
      const p = (y * PIECE + x) * 4;
      if (!on(x, y)) continue;
      const step = Math.abs(corner.px[p + q] - corner.px[p + to + q]);
      assert.ok(step <= (rounded ? 40 : side + 1.5), `${kind} ${rounded} ${x},${y}: ${step}, along a side ${side}`);
    }
    if (rounded) continue;
    for (let d = 1.5; d < c.band; d++) {
      const far = ringPoint(100, d, 200, 200, c);
      // Parallel to the top side at `d`, up to where the left side is as near.
      for (let x = d; x < 40; x += 0.5) {
        const at = ringPoint(x, d, 200, 200, c);
        assert.ok(Math.abs(at.dy - far.dy) < 0.001, `bend ${kind} ${x},${d}`);
        assert.ok(Math.abs(at.ring - far.ring) <= 0.06, `light ${kind} ${x},${d}: ${at.ring} and ${far.ring}`);
      }
    }
  }
});

test('V119-35 a Sharp menu: the light turns square, no filled corner', () => {
  const { lens, soft } = draw(240, 200, SHARP, [20, 20, 20], DARK);
  const at = (from: Uint8ClampedArray, x: number, y: number, q: number) => from[(y * 240 + x) * 4 + q];
  // Low on the pane, clear of the light from the top. Along the bottom side, in to the corner.
  for (let d = 1; d < SHARP.fade; d++) for (let x = d; x < 60; x++) {
    const y = 199 - d;
    assert.ok(Math.abs(at(soft, x, y, 3) - at(soft, 100, y, 3)) <= 10, `tint ${x},${d}`);
    assert.ok(Math.abs(at(lens, x, y, 1) - at(lens, 100, y, 1)) <= 1, `bend ${x},${d}`);
  }
});

test('V119-30 name colours on glass: 4,5 on a message box, on its highlight no less than on the solid page', () => {
  const steps = [0, 64, 128, 192, 255];
  const names = steps.flatMap((r) => steps.flatMap((g) => steps.map((b) => ownNameColor(`#${[r, g, b].map((v) => v.toString(16).padStart(2, '0')).join('')}`)!)));
  let least = 99;
  for (const theme of THEMES) {
    const { light, c } = theme;
    const o = look(theme, 'lines');
    // As theme-side code does (glass.ts).
    const m = frost({ ...o, texts: [...o.texts, ...hardNames((x) => hex(ownNameColor(x)![light ? 'light' : 'dark']), c.text)] });
    const boxes = PICTURES.map((p) => mix(light ? [255, 255, 255] : [23, 23, 23], seen(o, m, p), 11 / 15));
    const solid = names.map((n) => hex(light ? n.light : n.dark));
    const own = solid.map((n) => mix(n, c.text, STRENGTH.nameOwn));
    const worst = (ns: number[][], grounds: number[][]) => Math.min(...ns.flatMap((n) => grounds.map((g) => contrast(n, g))));
    least = Math.min(least, worst(own, boxes));
    assert.ok(worst(own, boxes) >= 4.5, `${c.bg}: ${worst(own, boxes)}`);
    for (const h of ['#ff6b6b', '#c1352f', '#9146ff', '#ffff00', '#00ff00', '#00ffff', '#ffffff']) {
      const tint = (g: number[]) => mix(hex(h), g, 0.18);
      const [before, now] = [worst(solid, [tint(c.bg)]), worst(own, boxes.map((g) => tint(light ? g : g.map((v) => v * (11 / 15)))))];
      assert.ok(now >= before * 0.995, `${c.bg} ${h}: ${before} to ${now}`);
    }
  }
  console.log(`least contrast of a name ${least.toFixed(2)}`);
});
