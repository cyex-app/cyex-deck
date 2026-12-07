// V113-35 Where a tile's chat goes: shown, kept loaded out of sight, or not loaded at all.

/** What a tile does with its chat panel. */
export type ChatPlace = 'shown' | 'kept' | 'none';

/** Shown where it fits; otherwise kept loaded (not shown) while the user only folded it away: Hide
 *  chat with the stream showing, theatre's fold, or the mod view taking its room. Not in a pop-out
 *  of its own, a tab kept playing out of sight, or a tile made stream-only (V102-26). */
export function chatPlace(t: {
  shown: boolean;
  feed: boolean;
  player: boolean;
  chat: boolean;
  folded: boolean;
  popped: boolean;
  background: boolean;
}): ChatPlace {
  if (t.shown) return 'shown';
  if (t.feed || !t.player || t.popped || t.background) return 'none';
  return t.chat || t.folded ? 'kept' : 'none';
}

/** V113-35 The tile's fold after Hide chat / Show chat (the same rule as Rust's `TabOp::Show`): hiding
 *  the chat with the stream showing folds it, kept running; showing it, or hiding the stream, ends that. */
export function foldAfter(was: { chat: boolean; folded: boolean }, show: { player: boolean; chat: boolean }): boolean {
  return show.player && !show.chat && (was.chat || was.folded);
}
