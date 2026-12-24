// V118-84 A tab's tiles glide to their places in a new layout (FLIP): the page lays out once, at
// the new sizes, and a transform on the compositor takes each tile there from where it was drawn.
// Players and chats are never touched. Pure, plus which tabs are getting a new layout now.

export interface Spot {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Tabs whose next change of places glides; other changes (a drag, the window's size) just show. */
export const gliding = new Map<string, object>();

/** Under this many px a side is where it was. */
const MIN = 0.5;

/** The transform (origin top left) that draws a tile now at `to` where it was, at `from`; `null`
 *  when it hasn't moved or has no size on either side (another tile is in theatre). */
export function glideFrom(from: Spot | undefined, to: Spot): string | null {
  if (!from || from.width < 1 || from.height < 1 || to.width < 1 || to.height < 1) return null;
  const x = from.left - to.left;
  const y = from.top - to.top;
  if ([x, y, from.width - to.width, from.height - to.height].every((d) => Math.abs(d) < MIN)) return null;
  return `translate(${x}px, ${y}px) scale(${from.width / to.width}, ${from.height / to.height})`;
}
