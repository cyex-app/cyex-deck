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
        const e = edgeAt(i + 0.5 - w / 2, j + 0.5 - h / 2, w, h, c);
        const m = bend(e.inside, c);
        dx = e.nx * m;
        dy = e.ny * m;
        k = tint(e.inside, c);
        white = 1 - (1 - white) * (1 - look.glow * Math.max(0, 1 - Math.max(0, e.inside) / GLOW_PX) ** 2);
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
