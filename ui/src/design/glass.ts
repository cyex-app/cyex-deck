// V119-12 Liquid glass for a menu, dropdown or popover: `use:glass`. The pane bends what's behind its
// edge (an SVG displacement filter in backdrop-filter), which takes a picture made for its size. The
// element shows at once in plain glass; the bend is there a frame or two later, still during the
// fade-in. Chromium only: WebKitGTK takes no SVG filter there, so Linux keeps the plain glass.

import './glass.css';

import { corners } from './corners.svelte';
import { platform } from '../lib/platform';
import { curve, DARK, draw, frost, type Frost, frostEdge, LIGHT, PIECE, ringAt, ringCut, ringPieces, ROUNDED, SHARP, STRENGTH } from './glassMap';

/** Sizes kept drawn: a menu opens with the same rows again and again. */
const KEPT = 12;
/** Bigger than any menu; past it plain glass will do. */
const MAX_PX = 900;
const NS = 'http://www.w3.org/2000/svg';

interface Pane {
  id: string;
  /** Elements that show it: it stays drawn for them. */
  used: number;
  /** Still among `panes`. */
  kept: boolean;
  filter: SVGFilterElement;
}
const panes = new Map<string, Promise<Pane>>();
let defs: SVGSVGElement | null = null;
let made = 0;
/** White from the top, to nothing. */
const SHINE_PICTURE = `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="${NS}" width="8" height="64"><linearGradient id="g" x2="0" y2="1"><stop stop-color="#fff" stop-opacity="${STRENGTH.shine}"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient><rect width="8" height="64" fill="url(#g)"/></svg>`)}`;

const node = (name: string, attrs: Record<string, string | number>) => {
  const e = document.createElementNS(NS, name);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
  return e;
};

/** Any CSS colour as [r, g, b], and its alpha (0 to 1). */
function rgbOf(color: string): number[] {
  return rgbaOf(color).slice(0, 3);
}
function rgbaOf(color: string): number[] {
  const c = new OffscreenCanvas(1, 1).getContext('2d')!;
  c.fillStyle = color;
  c.fillRect(0, 0, 1, 1);
  const [r, g, b, a] = c.getImageData(0, 0, 1, 1).data;
  return [r, g, b, a / 255];
}

async function pictureOf(px: Uint8ClampedArray, w: number, h: number): Promise<string> {
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  c.getContext('2d')!.putImageData(new ImageData(px as Uint8ClampedArray<ArrayBuffer>, w, h), 0, 0);
  const url = c.toDataURL();
  const img = new Image();
  img.src = url;
  await img.decode();
  return url;
}

function filters(): SVGSVGElement {
  if (!defs) {
    defs = node('svg', { width: 0, height: 0, 'aria-hidden': 'true', style: 'position:absolute' }) as SVGSVGElement;
    document.body.append(defs);
  }
  return defs;
}

/** What a fill inside a pane is made of: low-memory mode has 15 steps of see-through, so one or two whole ones. */
const FILL = 1 / 15;
/** A pane's kind: how deep it is when solid, whether the page behind is dimmed. Strengths: glassMap.ts. */
const KINDS = {
  /** Over the page as it is: lists, notices, small boxes. */
  small: { of: '--pane', veiled: false },
  /** A floating panel (chat search, votes). */
  panel: { of: '--pane', veiled: false },
  /** A dialog over its dimming. */
  veil: { of: '--pane', veiled: true },
  /** Settings: as deep as the page. */
  page: { of: '--bg', veiled: true },
} as const;
export type FrostKind = keyof typeof KINDS;

const solid = matchMedia('(prefers-reduced-transparency: reduce), (prefers-contrast: more), (forced-colors: active)');
let wanted = false;
solid.addEventListener('change', () => frostPanes(wanted));
/** The frosted panes on screen: drawn again when the theme changes. */
const live = new Set<() => void>();

/** `data-panes` on the root turns the frosted panes on: the full look, or plain see-through on Linux.
 *  theme.ts calls it with every look it writes. */
export function frostPanes(on: boolean): void {
  wanted = on;
  const root = document.documentElement;
  if (!on || solid.matches) delete root.dataset.panes;
  else root.dataset.panes = platform.os === 'linux' ? 'plain' : 'frost';
  tints.clear();
  if (root.dataset.panes === 'frost') for (const kind of ['veil', 'page'] as const) void rings(corners.rounded, STRENGTH[kind].band);
  for (const draw of live) draw();
}

type Tint = { lift: ReturnType<typeof curve>; inside: string; edge: string };
const tints = new Map<FrostKind, Tint>();
const values = (m: number[]) => m.map((v) => +v.toFixed(5)).join(' ');
function tintOf(kind: FrostKind): Tint {
  const have = tints.get(kind);
  if (have) return have;
  const root = document.documentElement;
  const style = getComputedStyle(root);
  const read = (name: string) => rgbaOf(style.getPropertyValue(name));
  const { of, veiled } = KINDS[kind];
  const veil = read('--veil');
  const look: Frost = {
    pane: read(of).slice(0, 3),
    light: root.dataset.theme === 'light',
    veil: veiled ? { rgb: veil.slice(0, 3), alpha: veil[3] } : undefined,
    texts: [['--text', 2], ['--g-muted', 2], ['--g-dim', 1], ['--g-accent-text', 0], ['--g-red', 0]].map(([name, fills]) => ({ rgb: read(name as string).slice(0, 3), fill: (fills as number) * FILL })),
  };
  const inside = frost(look);
  const { band, text } = STRENGTH[kind];
  const t = { lift: curve(look), inside: values(inside), edge: values(frostEdge(look, inside, ringAt(text, band))) };
  tints.set(kind, t);
  return t;
}

const ringSets = new Map<string, Promise<{ col: number; row: number; href: string }[]>>();
function rings(rounded: boolean, band: number) {
  const key = [rounded, band].join();
  let set = ringSets.get(key);
  if (!set) {
    set = Promise.all(ringPieces(ringCut(rounded, band)).map(async ({ col, row, w, h, px }) => ({ col, row, href: await pictureOf(px, w, h) })));
    set.catch(() => ringSets.delete(key));
    ringSets.set(key, set);
  }
  return set;
}

/** V119-30 `use:frosted` on a larger pane that has `data-frost` (glass.css): its filter, kept at its size.
 *  Blur and tint are there at once, the bent edge as soon as its pictures are (they're kept). */
export function frosted(el: HTMLElement, kind: FrostKind = 'small'): { destroy(): void } {
  if (platform.os === 'linux') return { destroy() {} };
  const id = `frost-${++made}`;
  let f: Element | null = null;
  let turn = 0;
  let sized: ((w: number, h: number) => void) | null = null;
  const fit = () => sized?.(el.offsetWidth, el.offsetHeight);
  const drawn = () => {
    const mine = ++turn;
    f?.remove();
    f = null;
    sized = null;
    if (document.documentElement.dataset.panes !== 'frost') return void el.style.removeProperty('--frost');
    const t = tintOf(kind);
    const lift = (from: string, result: string) => {
      const c = node('feComponentTransfer', { in: from, result });
      for (const q of ['R', 'G', 'B']) c.append(node(`feFunc${q}`, { type: 'gamma', ...t.lift }));
      return c;
    };
    f = node('filter', { id, x: 0, y: 0, width: 1, height: 1, 'color-interpolation-filters': 'sRGB' });
    // The matrix makes it opaque, so the blur doesn't fade towards the pane's edge.
    f.append(node('feGaussianBlur', { in: 'SourceGraphic', stdDeviation: STRENGTH[kind].blur }), lift('', 'soft'), node('feColorMatrix', { in: 'soft', values: t.inside, result: 'pane' }));
    f.querySelector('feComponentTransfer')!.removeAttribute('in');
    filters().append(f);
    el.style.setProperty('--frost', `url(#${id})`);
    const rounded = corners.rounded;
    void rings(rounded, STRENGTH[kind].band).then((pieces) => {
      if (mine !== turn || !f) return;
      const images = pieces.map((p) => ({ ...p, img: node('feImage', { href: p.href, preserveAspectRatio: 'none', result: `p${p.col}${p.row}` }) }));
      const map = node('feMerge', { result: 'm' });
      map.append(node('feMergeNode', { in: 'flat' }), ...images.map((p) => node('feMergeNode', { in: `p${p.col}${p.row}` })));
      const shine = node('feImage', { href: SHINE_PICTURE, x: 0, y: 0, preserveAspectRatio: 'none', result: 'shine' });
      const all = node('feMerge', {});
      all.append(...['pane', 'shine', 'ring'].map((q) => node('feMergeNode', { in: q })));
      sized = (w, h) => {
        // Too small for two corners: no bent edge.
        const on = w >= 2 * PIECE && h >= 2 * PIECE;
        const at = (k: number, len: number) => (k === 0 ? [0, PIECE] : k === 1 ? [PIECE, Math.max(1, len - 2 * PIECE)] : [len - PIECE, PIECE]);
        for (const { col, row, img } of images) {
          const [x, width] = on ? at(col, w) : [-9, 1];
          const [y, height] = on ? at(row, h) : [-9, 1];
          for (const [k, v] of Object.entries({ x, y, width, height })) img.setAttribute(k, String(v));
        }
        shine.setAttribute('width', String(w));
        shine.setAttribute('height', String(Math.max(1, Math.round(h * 0.34))));
      };
      fit();
      f.append(
        node('feFlood', { 'flood-color': 'rgb(128 128 0)', result: 'flat' }),
        ...images.map((p) => p.img),
        map,
        node('feGaussianBlur', { in: 'SourceGraphic', stdDeviation: 2.2, result: 'near' }),
        node('feDisplacementMap', { in: 'near', in2: 'm', scale: STRENGTH[kind].band * 3.2, xChannelSelector: 'R', yChannelSelector: 'G', result: 'bent' }),
        lift('bent', 'lit'),
        node('feColorMatrix', { in: 'lit', values: t.edge, result: 'edge' }),
        node('feColorMatrix', { in: 'm', values: '0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 1 0 0', result: 'where' }),
        node('feComposite', { in: 'edge', in2: 'where', operator: 'in', result: 'ring' }),
        shine,
        all,
      );
    }, () => {});
  };
  drawn();
  live.add(drawn);
  const size = new ResizeObserver(fit);
  size.observe(el);
  return {
    destroy() {
      turn++;
      live.delete(drawn);
      size.disconnect();
      f?.remove();
    },
  };
}

async function make(w: number, h: number, rounded: boolean, light: boolean, base: number[], blur: number): Promise<Pane> {
  const cut = rounded ? ROUNDED : SHARP;
  const look = light ? LIGHT : DARK;
  const { lens, soft } = draw(w, h, cut, base, look);
  const [map, tint] = await Promise.all([pictureOf(lens, w, h), pictureOf(soft, w, h)]);
  const id = `glass-${++made}`;
  const scale = rounded ? 104 : 84;
  const f = node('filter', { id, x: 0, y: 0, width: 1, height: 1, 'color-interpolation-filters': 'sRGB' }) as SVGFilterElement;
  f.append(
    node('feImage', { href: map, x: 0, y: 0, width: w, height: h, preserveAspectRatio: 'none', result: 'm' }),
    node('feGaussianBlur', { in: 'SourceGraphic', stdDeviation: blur, result: 'b' }),
  );
  // Red bends a little more than blue, as in real glass.
  const parts = [
    ['r', 1.07, '1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 1 0'],
    ['g', 1, '0 0 0 0 0 0 1 0 0 0 0 0 0 0 0 0 0 0 1 0'],
    ['l', 0.93, '0 0 0 0 0 0 0 0 0 0 0 0 1 0 0 0 0 0 1 0'],
  ] as const;
  for (const [name, by, only] of parts) {
    f.append(
      node('feDisplacementMap', { in: 'b', in2: 'm', scale: scale * by, xChannelSelector: 'R', yChannelSelector: 'G', result: `${name}0` }),
      node('feColorMatrix', { in: `${name}0`, values: only, result: name }),
    );
  }
  f.append(node('feBlend', { in: 'r', in2: 'g', mode: 'screen', result: 'rg' }), node('feBlend', { in: 'rg', in2: 'l', mode: 'screen' }));
  // Contrast and brightness, one line each; then colour, and the tint over it all.
  const levels = node('feComponentTransfer', {});
  const slope = look.contrast * look.brightness;
  for (const q of ['R', 'G', 'B']) levels.append(node(`feFunc${q}`, { type: 'linear', slope, intercept: 0.5 * (1 - look.contrast) * look.brightness }));
  f.append(
    levels,
    node('feColorMatrix', { type: 'saturate', values: look.saturate, result: 'under' }),
    node('feImage', { href: tint, x: 0, y: 0, width: w, height: h, preserveAspectRatio: 'none', result: 't' }),
    node('feComposite', { in: 't', in2: 'under', operator: 'over' }),
  );
  filters().append(f);
  return { id, used: 0, kept: true, filter: f };
}

function paneFor(w: number, h: number, rounded: boolean, light: boolean, base: number[], blur: number): Promise<Pane> {
  const key = [w, h, rounded, light, base, blur].join();
  let p = panes.get(key);
  if (p) panes.delete(key);
  else {
    p = make(w, h, rounded, light, base, blur);
    p.catch(() => panes.delete(key));
  }
  // The one used last is at the end; the oldest goes.
  panes.set(key, p);
  if (panes.size > KEPT) void trim();
  return p;
}

/** The oldest that nothing shows go. */
async function trim(): Promise<void> {
  for (const [key, p] of [...panes]) {
    if (panes.size <= KEPT) return;
    const pane = await p.catch(() => null);
    if (!pane || pane.used || panes.get(key) !== p || [...panes.keys()].at(-1) === key) continue;
    panes.delete(key);
    pane.kept = false;
    pane.filter.remove();
  }
}

/** `self`: a pane that scrolls takes the frosted look on itself (V119-30). Not a popover: a filter on the
 *  box makes it the frame of the dropdowns inside. `blur`: more of it where small pictures sit on the pane
 *  and chat's own are behind it. */
export function glass(el: HTMLElement, { self = true, blur = 3.2 }: { self?: boolean; blur?: number } = {}): { destroy(): void } {
  const own = el.dataset.frost;
  let asked = 0;
  let shown: Pane | null = null;
  const show = (pane: Pane | null) => {
    if (pane) {
      pane.used++;
      // Let go of between being drawn and being shown.
      if (!pane.filter.isConnected) defs?.append(pane.filter);
    }
    const free = shown && !--shown.used;
    if (free && !shown!.kept) shown!.filter.remove();
    shown = pane;
    // V119-22 More were in use than are kept: now one of them can go.
    if (free && panes.size > KEPT) void trim();
  };
  let frame = 0;
  const off = () => {
    asked++;
    delete el.dataset.lens;
    show(null);
  };
  // The frosted look until the lens is drawn, and once the pane scrolls.
  let under = own === undefined ? null : frosted(el);
  const scrolls = (on: boolean) => {
    if (!self) return;
    if (on) el.dataset.frost = 'self';
    else if (own === undefined) delete el.dataset.frost;
    else el.dataset.frost = own;
    if (on) under ??= frosted(el);
    else if (own === undefined) under = under?.destroy() ?? null;
  };
  const fit = async () => {
    frame = 0;
    const style = getComputedStyle(el);
    // Off, less transparency, more contrast or forced colours: --menu-blur says so for all of them.
    // A pane that scrolls would take its layers along.
    if (style.getPropertyValue('--menu-blur').trim() === 'none' || el.classList.contains('long')) return off();
    const over = el.scrollHeight > el.clientHeight + 1;
    scrolls(over);
    if (over) return off();
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    if (w < 40 || h < 40 || w > MAX_PX || h > MAX_PX) return off();
    const mine = ++asked;
    const ground = rgbOf(style.getPropertyValue('--pane'));
    const light = ground[0] * 0.3 + ground[1] * 0.6 + ground[2] * 0.1 > 128;
    const base = light ? ground : ground.map((v) => Math.round(v * 0.55));
    try {
      const pane = await paneFor(w, h, corners.rounded, light, base, blur);
      if (mine !== asked || !el.isConnected) return;
      show(pane);
      el.style.setProperty('--lens', `url(#${pane.id})`);
      el.dataset.lens = light ? 'light' : 'dark';
    } catch {
      // The plain glass stays.
    }
  };
  const soon = () => {
    if (!frame) frame = requestAnimationFrame(() => void fit());
  };
  const size = new ResizeObserver(soon);
  size.observe(el);
  const look = new MutationObserver(soon);
  // V119-22 More rows in a pane that is as high as it gets: it scrolls now, its own size stays.
  look.observe(el, { childList: true, subtree: true });
  look.observe(document.documentElement, { attributes: true, attributeFilter: ['data-glass', 'data-corners', 'data-theme', 'style'] });
  return {
    destroy() {
      asked++;
      show(null);
      under?.destroy();
      cancelAnimationFrame(frame);
      size.disconnect();
      look.disconnect();
    },
  };
}
