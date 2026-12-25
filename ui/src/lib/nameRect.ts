// V118-97 Where a name sits, for what is placed beside it (its tip, its usercard). In a cyex.tv name
// font the element is much taller than the letters: the files carry room above and below, and
// `.fonted` (design/emotes.css) adds some for the paint. The text beside it has the plain height.

export interface R {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/** What a painted name has around its text (`--pb` in design/emotes.css). */
const PAD = 4;

/** The plain name's box: the font's own room taken off the sides, the height of the text beside it
 *  (`beside`), or without one the middle of the box, as high as a line of text. */
export function plainRect(own: R, beside: R | null, px: number): R {
  const side = 0.34 * px;
  const x = { left: own.left + side, right: own.right - side };
  if (beside && beside.bottom > own.top && beside.top < own.bottom) return { ...x, top: beside.top - PAD, bottom: beside.bottom + PAD };
  const mid = (own.top + own.bottom) / 2;
  const half = Math.min((own.bottom - own.top) / 2, 0.65 * px + PAD);
  return { ...x, top: mid - half, bottom: mid + half };
}

export function anchorRect(el: Element): DOMRect {
  const own = el.getBoundingClientRect();
  if (!el.classList.contains('fonted')) return own;
  const r = plainRect(own, el.nextElementSibling?.getClientRects()[0] ?? null, Number.parseFloat(getComputedStyle(el).fontSize) || 14);
  return new DOMRect(r.left, r.top, r.right - r.left, r.bottom - r.top);
}
