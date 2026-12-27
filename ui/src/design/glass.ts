// V119-12 Liquid glass for a menu, dropdown or popover: `use:glass`. The pane bends what's behind its
// edge (an SVG displacement filter in backdrop-filter), which takes a picture made for its size. The
// element shows at once in plain glass; the bend is there a frame or two later, still during the
// fade-in. Chromium only: WebKitGTK takes no SVG filter there, so Linux keeps the plain glass.

import './glass.css';

import { corners } from './corners.svelte';
import { platform } from '../lib/platform';
import { DARK, draw, LIGHT, ROUNDED, SHARP } from './glassMap';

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

/** Any CSS colour as [r, g, b]. */
function rgbOf(color: string): number[] {
  const c = new OffscreenCanvas(1, 1).getContext('2d')!;
  c.fillStyle = color;
  c.fillRect(0, 0, 1, 1);
  return [...c.getImageData(0, 0, 1, 1).data].slice(0, 3);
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

async function make(w: number, h: number, rounded: boolean, light: boolean, base: number[]): Promise<Pane> {
  const cut = rounded ? ROUNDED : SHARP;
  const look = light ? LIGHT : DARK;
  const { lens, soft } = draw(w, h, cut, base, look);
  const [map, tint] = await Promise.all([pictureOf(lens, w, h), pictureOf(soft, w, h)]);
  const id = `glass-${++made}`;
  const scale = rounded ? 104 : 84;
  const f = node('filter', { id, x: 0, y: 0, width: 1, height: 1, 'color-interpolation-filters': 'sRGB' }) as SVGFilterElement;
  f.append(
    node('feImage', { href: map, x: 0, y: 0, width: w, height: h, preserveAspectRatio: 'none', result: 'm' }),
    node('feGaussianBlur', { in: 'SourceGraphic', stdDeviation: 3.2, result: 'b' }),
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
  if (!defs) {
    defs = node('svg', { width: 0, height: 0, 'aria-hidden': 'true', style: 'position:absolute' }) as SVGSVGElement;
    document.body.append(defs);
  }
  defs.append(f);
  return { id, used: 0, kept: true, filter: f };
}

function paneFor(w: number, h: number, rounded: boolean, light: boolean, base: number[]): Promise<Pane> {
  const key = [w, h, rounded, light, base].join();
  let p = panes.get(key);
  if (p) panes.delete(key);
  else {
    p = make(w, h, rounded, light, base);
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

export function glass(el: HTMLElement): { destroy(): void } {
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
  const fit = async () => {
    frame = 0;
    const style = getComputedStyle(el);
    // Off, less transparency, more contrast or forced colours: --menu-blur says so for all of them.
    // A pane that scrolls would take its layers along.
    if (style.getPropertyValue('--menu-blur').trim() === 'none' || el.classList.contains('long') || el.scrollHeight > el.clientHeight + 1) return off();
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    if (w < 40 || h < 40 || w > MAX_PX || h > MAX_PX) return off();
    const mine = ++asked;
    const own = rgbOf(style.getPropertyValue('--elevated'));
    const light = own[0] * 0.3 + own[1] * 0.6 + own[2] * 0.1 > 128;
    const base = light ? own : own.map((v) => Math.round(v * 0.55));
    try {
      const pane = await paneFor(w, h, corners.rounded, light, base);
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
  if (platform.os === 'linux') return { destroy() {} };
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
      cancelAnimationFrame(frame);
      size.disconnect();
      look.disconnect();
    },
  };
}
