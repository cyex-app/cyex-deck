// V114 A feed tab's lines (FeedView): a batch is applied to one copy, and only the newest lines are
// drawn until the reader scrolls toward the older end. Each drawn line costs 25-40 KB in the page;
// a full feed drew 500 of them, and opening one copied the list once per line (500 x 500).

type Line = { channel: string; message: { id: string; ts: number } };
type Event<L> = { type: 'line'; line: L } | { type: 'update'; line: L } | { type: 'remove'; keys: string[] };

/** Lines a feed draws at first, and how many more each scroll to the older end draws. */
export const FEED_DRAW = 150;
export const FEED_STEP = 150;

export const feedKey = (l: Line) => `${l.channel}/${l.message.id}`;

/** V119-25 `line` in at its time, after lines of the same moment (as Rust sorts them): history comes in
 *  any order, live lines go to the end. */
function put<L extends Line>(lines: L[], line: L) {
  let at = lines.length;
  while (at > 0 && lines[at - 1].message.ts > line.message.ts) at--;
  if (at === lines.length) lines.push(line);
  else lines.splice(at, 0, line);
}

/** `events` applied to `lines`, the newest `keep` kept. `lines` itself is never changed. */
export function applyFeed<L extends Line>(lines: readonly L[], events: readonly Event<L>[], keep: number): L[] {
  let next = lines.slice();
  for (const e of events) {
    if (e.type === 'line') put(next, e.line);
    else if (e.type === 'remove') {
      const gone = new Set(e.keys);
      next = next.filter((l) => !gone.has(feedKey(l)));
    } else {
      const id = e.line.message.id;
      for (let i = 0; i < next.length; i++) if (next[i].message.id === id) next[i] = e.line;
    }
  }
  return next.length > keep ? next.slice(-keep) : next;
}

/** The newest `size` lines (oldest first, like `lines`). */
export function feedTail<L>(lines: readonly L[], size: number): readonly L[] {
  return lines.length > size ? lines.slice(-size) : lines;
}
