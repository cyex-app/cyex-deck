// V119-12 Liquid glass for a menu, dropdown or popover: `use:glass`. The pane bends what's behind its
// edge (an SVG displacement filter in backdrop-filter), which takes a picture made for its size. The
// element shows at once in plain glass; the bend is there a frame or two later, still during the
// fade-in. Chromium only: WebKitGTK takes no SVG filter there, so Linux keeps the plain glass.

import './glass.css';

import { corners } from './corners.svelte';
import { ownNameColor } from '../features/chat/ownColor';
import { platform } from '../lib/platform';
import { curve, DARK, draw, frost, type Frost, frostEdge, hardNames, LIGHT, MASK_SIDE, PIECE, ringAt, ringCut, ringMask, ringPieces, ROUNDED, SHARP, STRENGTH } from './glassMap';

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
  /** A sheet (Settings): as deep as the page. */
  page: { of: '--bg', veiled: true },
  /** A sheet of chat lines (mentions, whispers): calmer, so every name colour reads. */
  lines: { of: '--bg', veiled: true },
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
  if (root.dataset.panes === 'frost') for (const kind of ['veil', 'page', 'lines'] as const) void rings(corners.rounded, STRENGTH[kind].band);
  for (const draw of live) draw();
}

type Tint = { lift: ReturnType<typeof curve>; inside: string; edge: string; glow: number };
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
    page: read('--bg').slice(0, 3),
    light: root.dataset.theme === 'light',
    veil: veiled ? { rgb: veil.slice(0, 3), alpha: veil[3] } : undefined,
    texts: [['--text', 2], ['--g-muted', 2], ['--g-dim', 1], ['--g-accent-text', 0], ['--g-red', 0]].map(([name, fills]) => ({ rgb: read(name as string).slice(0, 3), fill: (fills as number) * FILL })),
  };
  if (kind === 'lines' || kind === 'panel') {
    const variant = (c: string) => rgbOf(ownNameColor(c)![look.light ? 'light' : 'dark']);
    look.texts = [...look.texts, ...hardNames(variant, read('--text').slice(0, 3))];
  }
  const inside = frost(look);
  const { band, text } = STRENGTH[kind];
  const t = { lift: curve(look), inside: values(inside), edge: values(frostEdge(look, inside, ringAt(text, band))), glow: look.light ? STRENGTH.glowLight : STRENGTH.glow };
  tints.set(kind, t);
  return t;
}

interface Ring {
  pieces: { col: number; row: number; href: string }[];
  /** The pane's own mask. */
  mask: string;
}
const ringSets = new Map<string, Promise<Ring>>();
function rings(rounded: boolean, band: number) {
  const key = [rounded, band].join();
  let set = ringSets.get(key);
  if (!set) {
    const cut = ringCut(rounded, band);
    const pieces = Promise.all(ringPieces(cut).map(async ({ col, row, w, h, px }) => ({ col, row, href: await pictureOf(px, w, h) })));
    set = Promise.all([pieces, pictureOf(ringMask(cut), MASK_SIDE, MASK_SIDE)]).then(([p, mask]) => ({ pieces: p, mask }));
    set.catch(() => ringSets.delete(key));
    ringSets.set(key, set);
  }
  return set;
}

type Side = 'top' | 'bottom' | 'left' | 'right';
const SIDES: Record<Side, string[]> = { top: ['00', '10', '20'], bottom: ['02', '12', '22'], left: ['01'], right: ['21'] };
/** How deep a strip reaches into the pane: what it bends lies that far in. */
const DEEP = 56;
type Fit = (w: number, h: number) => void;

/** V119-30 `use:frosted` on a larger pane that has `data-frost` (glass.css). Inside it, blur and tint: one
 *  filter for any size. The bent edge costs by its area (a whole Settings window of it took 3 points of the
 *  CPU), so it's only worked out in four strips along the border, under the pane, which fades out over them.
 *  A list that scrolls (`self`) or a `small` pane has it all in one filter instead. */
export function frosted(el: HTMLElement, kind: FrostKind = 'small'): { destroy(): void } {
  if (platform.os === 'linux') return { destroy() {} };
  const id = `frost-${++made}`;
  const { blur, band } = STRENGTH[kind];
  let parts: Element[] = [];
  let turn = 0;
  let sized: Fit[] = [];
  const fit = () => {
    for (const f of sized) f(el.offsetWidth, el.offsetHeight);
  };
  const filter = (name: string) => {
    const f = node('filter', { id: name, x: 0, y: 0, width: 1, height: 1, 'color-interpolation-filters': 'sRGB' });
    filters().append(f);
    parts.push(f);
    return f;
  };
  const drawn = () => {
    const mine = ++turn;
    for (const p of parts) p.remove();
    parts = [];
    sized = [];
    el.style.removeProperty('--frost');
    delete el.dataset.ring;
    if (document.documentElement.dataset.panes !== 'frost') return;
    const t = tintOf(kind);
    const lift = (attrs: Record<string, string>) => {
      const c = node('feComponentTransfer', attrs);
      for (const q of ['R', 'G', 'B']) c.append(node(`feFunc${q}`, { type: 'gamma', ...t.lift }));
      return c;
    };
    const f = filter(id);
    // The matrix makes it opaque, so the blur doesn't fade towards the pane's edge.
    f.append(node('feGaussianBlur', { stdDeviation: blur }), lift({}), node('feColorMatrix', { values: t.inside, result: 'pane' }));
    el.style.setProperty('--frost', `url(#${id})`);
    const rounded = corners.rounded;
    void rings(rounded, band).then(({ pieces, mask }) => {
      if (mine !== turn) return;
      /** The page bent by the pieces `names` of the map, each put in its place by `at`. */
      const bent = (into: Element, names: string[], at: (col: number, row: number, w: number, h: number) => number[]) => {
        const images = pieces.filter((p) => names.includes(`${p.col}${p.row}`)).map((p) => ({ ...p, name: `p${p.col}${p.row}`, img: node('feImage', { href: p.href, preserveAspectRatio: 'none' }) }));
        for (const p of images) p.img.setAttribute('result', p.name);
        const map = node('feMerge', { result: 'm' });
        map.append(...['flat', ...images.map((p) => p.name)].map((q) => node('feMergeNode', { in: q })));
        const light = node('feComponentTransfer', { result: 'glow' });
        const lit = node('feMerge', { result: 'edge' });
        into.append(
          node('feFlood', { 'flood-color': 'rgb(128 128 0)', result: 'flat' }),
          ...images.map((p) => p.img),
          map,
          node('feGaussianBlur', { in: 'SourceGraphic', stdDeviation: 2.2, result: 'near' }),
          node('feDisplacementMap', { in: 'near', in2: 'm', scale: band * 3.2, xChannelSelector: 'R', yChannelSelector: 'G' }),
          lift({}),
          node('feColorMatrix', { values: t.edge, result: 'dull' }),
          // How much of the ring there is (the map's blue), as white: its light, and where it is.
          node('feColorMatrix', { in: 'm', values: '0 0 0 0 1 0 0 0 0 1 0 0 0 0 1 0 0 1 0 0', result: 'where' }),
          light,
          lit,
        );
        light.append(node('feFuncA', { type: 'gamma', amplitude: t.glow, exponent: 4, offset: 0 }));
        lit.append(node('feMergeNode', { in: 'dull' }), node('feMergeNode', { in: 'glow' }));
        sized.push((w, h) => {
          for (const { col, row, img } of images) {
            const [x, y, width, height] = at(col, row, w, h);
            for (const [k, v] of Object.entries({ x, y, width: Math.max(1, width), height: Math.max(1, height) })) img.setAttribute(k, String(v));
          }
        });
      };
      const place = (k: number, len: number) => (k === 0 ? [0, PIECE] : k === 1 ? [PIECE, len - 2 * PIECE] : [len - PIECE, PIECE]);
      if (kind === 'small') {
        bent(f, Object.values(SIDES).flat(), (col, row, w, h) => {
          if (w < 2 * PIECE || h < 2 * PIECE) return [-9, -9, 1, 1];
          const [[x, width], [y, height]] = [place(col, w), place(row, h)];
          return [x, y, width, height];
        });
        const all = node('feMerge', {});
        all.append(node('feMergeNode', { in: 'pane' }), node('feMergeNode', { in: 'ring' }));
        f.append(node('feComposite', { in: 'edge', in2: 'where', operator: 'in', result: 'ring' }), all);
      } else {
        for (const [side, names] of Object.entries(SIDES) as [Side, string[]][]) {
          const flat = side === 'top' || side === 'bottom';
          const g = filter(`${id}-${side}`);
          const strip = document.createElement('i');
          strip.className = 'frost-edge';
          strip.dataset.side = side;
          strip.setAttribute('aria-hidden', 'true');
          strip.style.backdropFilter = `url(#${id}-${side})`;
          let deep = DEEP;
          bent(g, names, (col, _row, w, h) => (flat ? [place(col, w)[0], side === 'top' ? 0 : deep - PIECE, place(col, w)[1], PIECE] : [side === 'left' ? 0 : deep - PIECE, 0, PIECE, h - 2 * PIECE]));
          sized.push((w, h) => {
            strip.style.display = w < 2 * PIECE || h < 2 * PIECE ? 'none' : '';
            strip.style.setProperty('--deep', `${deep}px`);
          });
          // How deep first, then the map in it.
          sized.splice(-2, 0, (w, h) => (deep = Math.max(PIECE, Math.min(DEEP, Math.floor((flat ? h : w) / 2)))));
          el.append(strip);
          parts.push(strip);
        }
        el.style.setProperty('--ring-mask', `url(${mask})`);
        el.dataset.ring = '';
      }
      fit();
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
      for (const p of parts) if (p instanceof SVGElement) p.remove();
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
