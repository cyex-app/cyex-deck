import type { Rect } from '../player/videoRect.ts';

export type Place = { x: number; y: number };
export type Geometry = { place: Place; width: number; size: number; maxLines: number };
export type Grip = 'ne' | 'nw' | 'se' | 'sw' | 'w' | 'e';
export const clamp = (value: number, min = 0, max = 1) => Math.min(max, Math.max(min, value));
export const vertical = (place: Place, y: number) => ({ ...place, y: clamp(y) });

export function safeRect(p: Rect, top: number, bottom: number): Rect {
  const pad = Math.min(8, p.width / 20);
  return { left: p.left + pad, top: p.top + top, width: p.width - pad * 2, height: Math.max(0, p.height - top - bottom) };
}

// Reserve the chosen lines so that partial revisions do not move the box or grips.
export function layout(a: Rect, pictureHeight: number, d: Geometry) {
  const visible = a.width >= 44 && a.height >= 22;
  const minWidth = Math.min(a.width, Math.max(a.width * .2, 44));
  const width = clamp(a.width * d.width, minWidth, a.width);
  const font = Math.min(Math.max(11, pictureHeight / 30 * d.size), (width - 16) / 2, Math.max(11, (a.height - 8) / 1.25));
  const lineHeight = Math.min(Math.ceil(font * 1.25), Math.max(14, a.height - 8));
  const lines = clamp(Math.floor((a.height - 8) / lineHeight), 1, d.maxLines);
  const height = Math.min(a.height, lineHeight * lines + 8);
  return {
    visible, minWidth, width, height, lines, lineHeight, font,
    left: a.left + clamp(d.place.x) * (a.width - width),
    top: a.top + clamp(d.place.y) * (a.height - height),
  };
}

export function reposition(a: Rect, b: Rect, dx: number, dy: number, prior: Place): Place {
  return {
    x: a.width > b.width ? clamp((b.left + dx - a.left) / (a.width - b.width)) : prior.x,
    y: a.height > b.height ? clamp((b.top + dy - a.top) / (a.height - b.height)) : prior.y,
  };
}

/** V118-39 Room under the captions while the player's controls are hidden. */
export const rest = (height: number) => clamp(height * .045, 6, 40);
/** What the controls and the seek line above them take, with a little air. */
const CONTROLS = 58;
/** How far a box moves up while the controls show, so that it isn't under them. */
export const lift = (b: { top: number; height: number }, height: number) =>
  Math.min(Math.max(0, b.top), Math.max(0, b.top + b.height - (height - Math.min(CONTROLS, height * .54))));

/** V118-47 Whether a drag takes the box's lower edge along. Only then does a box that stands over the
 *  controls start from there; else a side drawn wider would leave it higher for good. */
export const pullsUp = (mode: Grip | 'move') => mode === 'move' || mode.startsWith('s');

/** V118-37 Pixels from an edge or the middle at which a dragged box lands exactly there. */
export const SNAP = 12;
const stops = [.5, 0, 1];

/** `place` pulled to the edges and the middle of the area, and which of them it landed on. */
export function snap(a: Rect, b: Rect, place: Place): { place: Place; x?: number; y?: number } {
  const pull = (at: number, room: number) => {
    // With little room the stops keep free space between them.
    const reach = Math.min(SNAP, room / 6);
    return room > 0 ? stops.find((s) => Math.abs(at - s) * room <= reach) : undefined;
  };
  const x = pull(place.x, a.width - b.width), y = pull(place.y, a.height - b.height);
  return { place: { x: x ?? place.x, y: y ?? place.y }, x, y };
}

export function resize(a: Rect, ph: number, d: Geometry, grip: Grip, dx: number, dy: number): Geometry {
  const before = layout(a, ph, d);
  if (!before.visible) return d;
  const west = grip.endsWith('w'), north = grip.startsWith('n');
  const opposite = before.left + (west ? before.width : 0);
  const room = west ? opposite - a.left : a.left + a.width - opposite;
  const width = clamp(before.width + (west ? -dx : dx), before.minWidth, room) / a.width;
  const scale = grip.length === 1 ? d.size : clamp(d.size + (north ? -dy : dy) * 24 / (ph * before.lines), .5, 3);
  const available = north ? before.top + before.height - a.top : a.top + a.height - before.top;
  let size = scale;
  let next = layout(a, ph, { ...d, width, size });
  if (next.height > available + 1e-6) {
    size = d.size;
    next = layout(a, ph, { ...d, width, size });
    if (next.height > available + 1e-6) return d;
  }
  const left = opposite - (west ? next.width : 0);
  const top = before.top + (north ? before.height - next.height : 0);
  const place = reposition(a, next, left - next.left, top - next.top, d.place);
  return { ...d, place, width, size };
}
