// P8 When the chat replay asks for more lines. V117-05 Never while folded away.

/** What the replay fetches at video second `t`, given lines loaded from `from` up to `to`
 *  (-1: none yet): afresh after a seek or at the start, more just before running out, or nothing. */
export function replayFetch(o: { t: number; from: number; to: number; loading: boolean; paused: boolean }): 'fresh' | 'more' | null {
  if (o.loading || o.paused) return null;
  if (o.to < 0 || o.t < o.from - 2 || o.t > o.to + 60) return 'fresh';
  return o.t > o.to - 20 ? 'more' : null;
}
