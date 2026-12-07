// V113-15 Stream Together in a tab: while a watched channel is in a Shared Chat session, its
// partners' streams can be added to the tab, video only (the shared chat already carries their
// lines with badges). Who is offered, what starts ticked, what is remembered per session and
// what a session change leaves on the added tiles. Pure, tested; the state is in
// together.svelte.ts.

export interface Partner {
  id: string;
  login: string;
  name: string;
}

export interface SessionNow {
  /** Twitch's session id; `null` when the channel is in none. */
  session: string | null;
  /** Everyone in it, the channel itself included. */
  participants: readonly Partner[];
}

/** What of a tab's tiles counts here. */
export interface TileLike {
  id: string;
  channel: { id: string; login: string };
  feed: string | null;
  show: { player: boolean; chat: boolean };
}

/** How many tiles a tab takes (`MAX_MULTI` in crates/settings/src/schema/tabs/ops.rs). */
export const MAX_TILES = 9;

/** Sessions whose unticked channels are kept; older ones are dropped. */
const KEEP_SESSIONS = 20;

/** The partners not in the tab yet (any tile of theirs counts), the host left out, in Twitch's order. */
export function offerable(participants: readonly Partner[], hostId: string, tabTiles: readonly TileLike[]): Partner[] {
  const there = new Set(tabTiles.filter((t) => !t.feed).map((t) => t.channel.id));
  const seen = new Set<string>();
  return participants.filter((p) => {
    if (p.id === hostId || there.has(p.id) || seen.has(p.id)) return false;
    seen.add(p.id);
    return true;
  });
}

/** Room left in the tab for new tiles. */
export function room(tabTiles: readonly TileLike[]): number {
  return Math.max(0, MAX_TILES - tabTiles.length);
}

/** Identifies one offer: a dismissed bar stays away until the session or who's in it changes. */
export function offerKey(session: string | null, participants: readonly Partner[]): string {
  return `${session ?? ''}:${participants
    .map((p) => p.id)
    .sort()
    .join(',')}`;
}

/** The bar shows: someone to offer who wasn't left out earlier in the session, and not dismissed for this key. */
export function barShows(offer: readonly Partner[], unticked: readonly string[], dismissedKey: string | undefined, key: string): boolean {
  if (dismissedKey === key) return false;
  return offer.some((p) => !unticked.includes(p.id));
}

/** Ticked at first: live (or not known) and not left out earlier in this session. Offline
 *  partners start unticked. */
export function initialTicks(offer: readonly Partner[], live: (id: string) => boolean | null, unticked: readonly string[]): Set<string> {
  return new Set(offer.filter((p) => live(p.id) !== false && !unticked.includes(p.id)).map((p) => p.id));
}

/** The session's left-out channels after an add: what was offered and not ticked joins the
 *  list, a ticked one leaves it. The newest sessions are kept. */
export function remember(
  prev: Readonly<Record<string, readonly string[]>>,
  session: string,
  offered: readonly string[],
  ticked: ReadonlySet<string>,
): Record<string, string[]> {
  const before = (prev[session] ?? []).filter((id) => !ticked.has(id));
  const out = [...new Set([...before, ...offered.filter((id) => !ticked.has(id))])];
  const rest = Object.entries(prev).filter(([k]) => k !== session);
  const kept = rest.slice(Math.max(0, rest.length - (KEEP_SESSIONS - 1)));
  const next: Record<string, string[]> = {};
  for (const [k, v] of kept) next[k] = [...v];
  next[session] = out;
  return next;
}

export const LEFT_NOTE = 'Left Stream Together';
export const ENDED_NOTE = 'Stream Together ended';

/** Notes for the tiles added in a session, by channel id, after the host's session changed.
 *  Someone gone from the session: "left"; the session over: "ended" for everyone added. A
 *  channel back in it has no note (`null` clears it). Tiles are never closed here. */
export function sessionNotes(added: readonly string[], prevSession: string | null, next: SessionNow): Record<string, string | null> {
  const out: Record<string, string | null> = {};
  if (!added.length) return out;
  const ended = !next.session || (prevSession !== null && next.session !== prevSession);
  const inIt = new Set(next.participants.map((p) => p.id));
  for (const id of added) out[id] = ended ? ENDED_NOTE : inIt.has(id) ? null : LEFT_NOTE;
  return out;
}

/** The tiles a "Close their streams" closes: the added channels' tiles still in the tab. */
export function closeable(added: readonly string[], tabTiles: readonly TileLike[]): string[] {
  const ids = new Set(added);
  return tabTiles.filter((t) => !t.feed && ids.has(t.channel.id)).map((t) => t.id);
}

/** The tile in a tab whose chat carries the offer: the first live stream tile with its chat
 *  shown that is in a session. Only it shows the bar, so a tab never shows two. */
export function hostTile(tabTiles: readonly TileLike[], live: (channelId: string) => boolean, inSession: (login: string) => boolean): TileLike | null {
  return tabTiles.find((t) => !t.feed && t.show.player && t.show.chat && live(t.channel.id) && inSession(t.channel.login)) ?? null;
}

/** "Add 3 streams", "Add 1 stream", "Add streams" with none ticked. */
export function addLabel(n: number): string {
  if (n <= 0) return 'Add streams';
  return `Add ${n} ${n === 1 ? 'stream' : 'streams'}`;
}
