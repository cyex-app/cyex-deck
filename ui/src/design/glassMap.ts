// V119-12 The shape of a glass pane, as pictures an SVG filter and a background read. Pure, so it's
// testable: `glass.ts` draws them. Lengths in px.

/** How a pane's edge is cut. `turn`: the curve its bevel takes round a corner. */
export interface Cut {
  /** Width of the edge that bends what's behind it. */
  band: number;
  turn: number;
  /** Corner exponent: 2 is a circle, more is squarer. */
  square: number;
  /** A round shoulder (glass drop), else a flat bevel (cut slab). */
  round: boolean;
  /** Width the tint takes to reach its full strength, from the edge. */
  fade: number;
  /** Share of the tint left at the very edge. */
  edge: number;
}

/** Rounded and Sharp (Settings → Appearance → Corners). */
export const ROUNDED: Cut = { band: 30, turn: 20, square: 2.6, round: true, fade: 30, edge: 0.42 };
export const SHARP: Cut = { band: 16, turn: 16, square: 2.2, round: false, fade: 17, edge: 0.42 };

/** What the glass does with the picture behind it, and the light on it. Muted text keeps 4,5 : 1 over
 *  any picture (glassMap.test.ts). */
export interface Look {
  contrast: number;
  brightness: number;
  saturate: number;
  /** The tint where it's full. */
  tint: number;
  /** White from the top, gone after a third; white along the edge. */
  shine: number;
  glow: number;
}
export const DARK: Look = { contrast: 1, brightness: 0.78, saturate: 1.7, tint: 0.8, shine: 0.05, glow: 0.12 };
export const LIGHT: Look = { contrast: 0.75, brightness: 1.3, saturate: 1.6, tint: 0.75, shine: 0.4, glow: 0.35 };
const SHINE = 0.34;
const GLOW_PX = 7;

/** Sides blend into each other over this many px, so no crease runs through a corner. */
const BLEND = 7.5;
/** Glass. */
const INDEX = 1.5;

/** How far inside the pane's outline (px, 0 at it) and which way is out, for a point measured from the
 *  middle of a `w` x `h` pane. */
export function edgeAt(px: number, py: number, w: number, h: number, c: Cut): { inside: number; nx: number; ny: number } {
  const turn = Math.min(c.turn, w / 2, h / 2);
  const ax = Math.abs(px) - w / 2 + turn;
  const ay = Math.abs(py) - h / 2 + turn;
  const a = Math.max(ax, 0);
  const b = Math.max(ay, 0);
  const n = c.square;
  const l = (a ** n + b ** n) ** (1 / n);
  let nx: number;
  let ny: number;
  if (a > 0 && b > 0) {
    nx = (a / l) ** (n - 1);
    ny = (b / l) ** (n - 1);
  } else if (a > 0 || b > 0) {
    nx = a > 0 ? 1 : 0;
    ny = b > 0 ? 1 : 0;
  } else {
    const sx = Math.exp((Math.abs(px) - w / 2) / BLEND);
    const sy = Math.exp((Math.abs(py) - h / 2) / BLEND);
    nx = sx / (sx + sy);
    ny = sy / (sx + sy);
  }
  const q = Math.hypot(nx, ny) || 1;
  return { inside: -(l + Math.min(Math.max(ax, ay), 0) - turn), nx: (Math.sign(px) * nx) / q, ny: (Math.sign(py) * ny) / q };
}

/** 0 to 1: how much the pane bends the light `inside` px from its outline. */
export function bend(inside: number, c: Cut): number {
  const u = 1 - Math.min(1, Math.max(0, inside / c.band));
  if (!c.round) return u * u * (3 - 2 * u) * 0.8;
  const angle = Math.atan(u / Math.sqrt(Math.max(0.02, 1 - u * u)));
  return Math.min(1, Math.tan(angle - Math.asin(Math.sin(angle) / INDEX)) / 0.95);
}

/** V119-35 How square the light turns a Sharp corner: high, so it runs parallel to the outline right into
 *  it, but not a mitre, whose crease would show. */
const SQUARE = 16;
/** The same for a Sharp pane: each side bends as if it were alone, so nothing jumps where two meet (blended
 *  directions left a crease and tore the picture). `reach`: how far in the light goes. */
export function slabAt(px: number, py: number, w: number, h: number, c: Cut, reach: number): { inside: number; dx: number; dy: number } {
  const x = w / 2 - Math.abs(px);
  const y = h / 2 - Math.abs(py);
  const l = (Math.max(0, reach - x) ** SQUARE + Math.max(0, reach - y) ** SQUARE) ** (1 / SQUARE);
  return { inside: l ? reach - l : Math.min(x, y), dx: Math.sign(px) * bend(x, c), dy: Math.sign(py) * bend(y, c) };
}

/** 0 to 1: the tint's strength there. */
export function tint(inside: number, c: Cut): number {
  const t = Math.min(1, Math.max(0, inside / c.fade));
  return c.edge + (1 - c.edge) * (1 - (1 - t) ** 2.5);
}

/** The pane's two pictures as RGBA: `lens` for feDisplacementMap (red: sideways, green: up and down,
 *  128 is none) and `soft`, the tint in `rgb` with the light on it. Only the edge is worked out point by
 *  point. Both go into the filter: deck's low-memory mode paints see-through layers with 16 steps a
 *  colour, which shows as grain. */
export function draw(w: number, h: number, c: Cut, rgb: readonly number[], look: Look): { lens: Uint8ClampedArray; soft: Uint8ClampedArray } {
  const lens = new Uint8ClampedArray(w * h * 4);
  const soft = new Uint8ClampedArray(w * h * 4);
  const deep = Math.ceil(Math.max(c.band, c.fade, c.turn));
  for (let j = 0; j < h; j++) {
    const shine = look.shine * Math.max(0, 1 - j / (h * SHINE));
    const row = j < deep || j >= h - deep;
    for (let i = 0; i < w; i++) {
      const p = (j * w + i) * 4;
      let dx = 0;
      let dy = 0;
      let k = 1;
      let white = shine;
      if (row || i < deep || i >= w - deep) {
        const [px, py] = [i + 0.5 - w / 2, j + 0.5 - h / 2];
        let inside: number;
        if (c.round) {
          const e = edgeAt(px, py, w, h, c);
          const m = bend(e.inside, c);
          [inside, dx, dy] = [e.inside, e.nx * m, e.ny * m];
        } else ({ inside, dx, dy } = slabAt(px, py, w, h, c, c.fade));
        k = tint(inside, c);
        white = 1 - (1 - white) * (1 - look.glow * Math.max(0, 1 - Math.max(0, inside) / GLOW_PX) ** 2);
      }
      lens[p] = 128 - dx * 127;
      lens[p + 1] = 128 - dy * 127;
      lens[p + 2] = 128;
      lens[p + 3] = 255;
      // White over the tint.
      const under = look.tint * k * (1 - white);
      const a = white + under;
      for (let q = 0; q < 3; q++) soft[p + q] = a ? (255 * white + rgb[q] * under) / a : 0;
      soft[p + 3] = 255 * a;
    }
  }
  return { lens, soft };
}

/** V119-30 Frosted glass for the larger panes (Settings, dialogs). Inside, the picture behind is blurred
 *  and pressed into the shades every text on the pane can be read on: a curve that lifts what's dim, then
 *  one colour matrix. Along the edge a ring bends it, clearer and brighter, as in a menu. All of it is
 *  opaque and in the filter: nothing see-through is painted (grain, see `draw`). */
export interface Frost {
  /** The pane when solid. */
  pane: readonly number[];
  /** Texts on it, and the see-through fill they may stand on: `fill` parts white (dark) or black (light). */
  texts: readonly { rgb: readonly number[]; fill: number }[];
  /** The dimming between the pane and the page. */
  veil?: { rgb: readonly number[]; alpha: number };
  light: boolean;
  /** The app's own ground. On a dark one the curve starts just under it, so what little chat shows stands out. */
  page: readonly number[];
}
const AA = 4.5;
/** How strong the large panes are, all in one place; the dimming behind them is --veil in glass.css. The
 *  brightest shade inside isn't here: it's worked out from the texts (`frost`). */
export const STRENGTH = {
  /** Shades between the darkest and the brightest picture, at least where the texts allow it. */
  shades: 20,
  /** How much more colour than light comes through, inside and in the bent edge. */
  colour: 2.4,
  colourLight: 1.6,
  edgeColour: 1.5,
  /** Dark: the curve. A stream is mostly dim, and dimmed again behind a dialog. 1 is none. */
  lift: 0.4,
  /** The bent edge: a white picture there (dark), a black one (light), as far as the texts allow; and how
   *  much of its width it's seen on (the rest only bends). */
  edgeDark: 165,
  edgeLight: 150,
  edgeReach: 0.7,
  /** White on the outermost px, so the edge is lit over a dark page too. */
  glow: 0.22,
  glowLight: 0.4,
  /** Per kind: blur, width of the bent edge, how far in the first text or what scrolls may stand (px). */
  small: { blur: 5, band: 13, text: 10 },
  panel: { blur: 6, band: 13, text: 10 },
  veil: { blur: 6, band: 24, text: 14 },
  page: { blur: 6, band: 28, text: 16 },
  lines: { blur: 6, band: 28, text: 16 },
  /** Name colours on glass: their own share, the rest is the text colour (--name-own in glass.css). */
  nameOwn: 0.75,
};
/** Share of the bent edge left `inside` px from the outline. */
export function ringAt(inside: number, band: number): number {
  const t = Math.min(1, Math.max(0, inside / (band * STRENGTH.edgeReach)));
  return 1 - t * t * (3 - 2 * t);
}
const grey = (c: readonly number[]) => 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
const lum = (c: readonly number[]) => {
  const [r, g, b] = c.map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
export function contrast(a: readonly number[], b: readonly number[]): number {
  const x = lum(a);
  const y = lum(b);
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}
const over = (c: readonly number[], v: number, a: number) => c.map((x) => x * (1 - a) + v * a);
const clip = (v: number) => Math.min(255, Math.max(0, v));

/** feFunc of type gamma: `amplitude * v ^ exponent + offset`, black at 0 or under it, the veiled white at 1. */
export interface Curve {
  amplitude: number;
  exponent: number;
  offset: number;
}
export function curve(o: Pick<Frost, 'veil' | 'light' | 'page'>): Curve {
  const exponent = o.light ? 1 : STRENGTH.lift;
  const [dim, clear] = o.veil ? [(grey(o.veil.rgb) * o.veil.alpha) / 255, 1 - o.veil.alpha] : [0, 1];
  const top = dim + clear;
  const under = o.light ? dim : 0.8 * (dim + (grey(o.page) / 255) * clear);
  const amplitude = 1 / (top ** exponent - under ** exponent);
  return { amplitude, exponent, offset: -amplitude * under ** exponent };
}

/** A colour matrix (feColorMatrix) from black at `lo` to white at `hi`, leaning to `pane`'s own hue. */
function press(lo: number, hi: number, pane: readonly number[], colour: number): number[] {
  const k = (hi - lo) / 255;
  const c = k * colour;
  const w = [0.2126, 0.7152, 0.0722].map((v) => v * (k - c));
  const row = (i: number) => [0, 1, 2].map((j) => w[j] + (i === j ? c : 0)).concat(0, (lo + pane[i] - grey(pane)) / 255);
  return [...row(0), ...row(1), ...row(2), 0, 0, 0, 0, 1];
}
const through = (m: readonly number[], p: readonly number[]) => [0, 1, 2].map((r) => clip(m[r * 5] * p[0] + m[r * 5 + 1] * p[1] + m[r * 5 + 2] * p[2] + m[r * 5 + 4] * 255));

/** The colour a picture's `rgb` has once it's through the veil and the pane. */
export function seen(o: Pick<Frost, 'veil' | 'light' | 'page'>, m: readonly number[], rgb: readonly number[]): number[] {
  const { veil } = o;
  const c = curve(o);
  return through(m, rgb.map((v, i) => clip(255 * (c.amplitude * ((veil ? v * (1 - veil.alpha) + veil.rgb[i] * veil.alpha : v) / 255) ** c.exponent + c.offset))));
}

/** Pictures a pane has to stand: black, white, every full colour and what's between. */
export const PICTURES: number[][] = [0, 64, 128, 191, 255].flatMap((r) => [0, 64, 128, 191, 255].flatMap((g) => [0, 64, 128, 191, 255].map((b) => [r, g, b])));

/** The name colours hardest to read, among all that readable_name lets through: a pane with chat lines on it
 *  is worked out for these too. `variant`: a name's colour as that theme shows it. */
export function hardNames(variant: (color: string) => readonly number[], text: readonly number[]): { rgb: number[]; fill: number }[] {
  const colors = ['#ff0000', '#0000ff', '#8000ff', '#ff00ff', '#008000', '#804000', '#000000', '#808080', '#ff8000', '#00ffff', '#ffff00', '#00ff00'];
  return colors.map((c) => ({ rgb: variant(c).map((v, i) => v * STRENGTH.nameOwn + text[i] * (1 - STRENGTH.nameOwn)), fill: 0 }));
}

/** The matrix for the inside of a pane. */
export function frost(o: Frost): number[] {
  const { pane, texts, light } = o;
  // A text that can't be read on the solid pane either isn't held to more than it has there.
  const need = texts.map((t) => Math.min(AA, contrast(t.rgb, pane)));
  const reads = (m: number[]) => PICTURES.every((p) => {
    const c = through(m, p);
    return texts.every((t, i) => contrast(t.rgb, over(c, light ? 0 : 255, t.fill)) >= need[i]);
  });
  const own = grey(pane);
  for (let step = 0; step < 120; step++) {
    // Dark: from bright to dark until every text reads; light the other way round.
    const hi = light ? 255 : Math.max(2, 110 - step);
    const lo = light ? Math.min(253, 140 + step) : Math.max(0, Math.min(own - 9, hi - STRENGTH.shades));
    const m = press(lo, hi, pane, light ? STRENGTH.colourLight : STRENGTH.colour);
    if (reads(m)) return m;
  }
  return [0, 0, 0, 0, pane[0] / 255, 0, 0, 0, 0, pane[1] / 255, 0, 0, 0, 0, pane[2] / 255, 0, 0, 0, 0, 1];
}

/** The matrix for its bent edge: far more comes through than inside (`inner`), as much as the texts allow
 *  that start where `ring` of it is left. */
export function frostEdge(o: Frost, inner: readonly number[], ring: number): number[] {
  const { pane, texts, light } = o;
  const need = texts.map((t) => Math.min(AA, contrast(t.rgb, pane)));
  for (let step = 0; ; step += 3) {
    const m = light ? press(STRENGTH.edgeLight + step, 255, pane, STRENGTH.edgeColour) : press(Math.max(0, grey(pane) - 12), STRENGTH.edgeDark - step, pane, STRENGTH.edgeColour);
    const reads = PICTURES.every((p) => {
      const [e, i] = [through(m, p), through(inner, p)];
      const c = e.map((v, q) => v * ring + i[q] * (1 - ring));
      return texts.every((t, q) => contrast(t.rgb, c) >= need[q]);
    });
    if (reads || step > 75) return m;
  }
}

/** The edge of a large pane. Its corners turn as a dialog's do. */
export const ringCut = (rounded: boolean, band: number): Cut => (rounded ? { ...ROUNDED, band, turn: 12, square: 2 } : { ...SHARP, band });
/** Side of a corner piece. */
export const PIECE = 32;
/** One point of a large pane's edge, `x` and `y` px from its left and top: how it bends there and how much
 *  of the ring there is. */
export function ringPoint(x: number, y: number, w: number, h: number, c: Cut): { dx: number; dy: number; ring: number } {
  if (!c.round) {
    const { inside, dx, dy } = slabAt(x - w / 2, y - h / 2, w, h, c, c.band * STRENGTH.edgeReach);
    return { dx, dy, ring: ringAt(inside, c.band) };
  }
  const e = edgeAt(x - w / 2, y - h / 2, w, h, c);
  const m = bend(e.inside, c);
  return { dx: e.nx * m, dy: e.ny * m, ring: ringAt(e.inside, c.band) };
}

/** The pane's map in pieces, so its size doesn't matter: nine-slice, four corners and four strips one px
 *  wide to stretch between them (the middle is flat). Red and green bend as in `draw`; blue is how much
 *  of the ring there is. `col` and `row`: 0 start, 1 middle, 2 end. */
export function ringPieces(c: Cut): { col: number; row: number; w: number; h: number; px: Uint8ClampedArray }[] {
  const side = PIECE * 4;
  const out = [];
  for (const row of [0, 1, 2]) for (const col of [0, 1, 2]) {
    if (row === 1 && col === 1) continue;
    const w = col === 1 ? 1 : PIECE;
    const h = row === 1 ? 1 : PIECE;
    const from = (k: number) => (k === 0 ? 0 : k === 1 ? side / 2 : side - PIECE);
    const px = new Uint8ClampedArray(w * h * 4);
    for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) {
      const { dx, dy, ring } = ringPoint(from(col) + i + 0.5, from(row) + j + 0.5, side, side, c);
      const p = (j * w + i) * 4;
      px[p] = 128 - (col === 1 ? 0 : dx) * 127;
      px[p + 1] = 128 - (row === 1 ? 0 : dy) * 127;
      px[p + 2] = 255 * ring;
      px[p + 3] = 255;
    }
    out.push({ col, row, w, h, px });
  }
  return out;
}

/** V119-35 What the pane leaves free for the ring, as a picture to stretch the same way (`PIECE` px at each
 *  side, one between): see-through where the ring is. */
export const MASK_SIDE = 2 * PIECE + 1;
export function ringMask(c: Cut): Uint8ClampedArray {
  const px = new Uint8ClampedArray(MASK_SIDE ** 2 * 4);
  const near = (v: number) => Math.min(v, MASK_SIDE - v);
  for (let j = 0; j < MASK_SIDE; j++) for (let i = 0; i < MASK_SIDE; i++) {
    const [x, y] = [i + 0.5, j + 0.5];
    // Rounded: the light turns wide, as the corner does.
    const pane = c.round ? (1 - ringAt(near(x), c.band)) * (1 - ringAt(near(y), c.band)) : 1 - ringPoint(x, y, MASK_SIDE, MASK_SIDE, c).ring;
    px[(j * MASK_SIDE + i) * 4 + 3] = 255 * pane;
  }
  return px;
}
