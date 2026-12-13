// V115-08 Where a long view was left, so it comes back with the same card at the same height:
// the scroll offset, the width it had then, and the first card that showed with its distance
// from the view's top. Same width: the offset is exact. Another width (the window was resized
// in between): the same first card at the same height. Pure, but for a small registry of the
// windowed lists that can say where a card that isn't built yet will be.

export interface Anchor {
  /** The card's `data-key`. */
  key: string;
  /** Its top below the view's top, in px (negative: partly scrolled off). */
  offset: number;
}

export interface Spot {
  top: number;
  width: number;
  anchor: Anchor | null;
}

/** A built card, relative to the view's top. */
export interface Cell {
  key: string;
  top: number;
  bottom: number;
}

/** The first card that shows: the highest one whose bottom is below the view's top, leftmost
 *  of its row (cells come in page order). Hidden cells (no height) don't count. */
export function firstShown(cells: Iterable<Cell>): Anchor | null {
  let best: Cell | null = null;
  for (const c of cells) {
    if (c.bottom <= 0 || c.bottom <= c.top) continue;
    if (!best || c.top < best.top - 0.5) best = c;
  }
  return best ? { key: best.key, offset: best.top } : null;
}

export interface Finder {
  /** A built card's top in the content, or null. */
  shown: (key: string) => number | null;
  /** Where a card not built yet will be, from the windowed list's maths, or null. */
  estimate: (key: string) => number | null;
}

/** Where to put the view. The anchor card once it's built (the same card at the same height);
 *  before that the offset itself at the same width, or the card's estimated place at another. */
export function spotTarget(spot: Spot, width: number, find: Finder): number {
  const a = spot.anchor;
  if (a) {
    const at = find.shown(a.key);
    if (at !== null) return Math.max(0, at - a.offset);
    if (Math.abs(width - spot.width) >= 1) {
      const guess = find.estimate(a.key);
      if (guess !== null) return Math.max(0, guess - a.offset);
    }
  }
  return Math.max(0, spot.top);
}

/** A windowed list's answer: the card's top inside the list, or null when it isn't there. */
export type Locate = (key: string) => number | null;

const lists = new Map<Element, Locate>();

/** WindowedGrid registers itself while mounted; the returned function unregisters. */
export function addSpotFinder(host: Element, locate: Locate): () => void {
  lists.set(host, locate);
  return () => {
    if (lists.get(host) === locate) lists.delete(host);
  };
}

/** The card's estimated top in `root`'s content, from the first list inside `root` that has it.
 *  `contentTop(el)`: an element's top in the content of `root`. */
export function estimateIn(root: Element, key: string, contentTop: (el: Element) => number): number | null {
  for (const [host, locate] of lists) {
    if (!root.contains(host)) continue;
    const at = locate(key);
    if (at !== null) return contentTop(host) + at;
  }
  return null;
}
