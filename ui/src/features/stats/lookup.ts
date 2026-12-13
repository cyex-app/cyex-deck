// V115-ST17/ST20 Display-only lookups for the Stats page: a channel's name and picture by id
// (counts kept before names were, or a channel chatted in but never watched) and a category's
// box art by name. The stats code never reaches the network itself: the app passes the
// resolvers in (StatsView's `nav`), and this keeps what they found for the session.

export interface Found {
  login: string;
  name: string;
  avatar: string | null;
}

export interface Resolvers {
  /** Channels by user id; ids it doesn't know are left out. */
  channels: (ids: string[]) => Promise<(Found & { id: string })[]>;
  /** A category's box art by its name, null when unknown. */
  boxArt: (name: string) => Promise<string | null>;
}

/** What the lookups write their answers to (a SvelteMap on the page, a Map in tests). */
export interface Answers<V> {
  has(key: string): boolean;
  set(key: string, value: V): unknown;
}

/** Ids in one ask. */
export const MAX_IDS = 100;
/** Box art asks running at once. */
export const ART_AT_ONCE = 2;

/** A channel key the lookup can answer: a user id. `@login` keys and empty ones can't. */
export const isUserId = (key: string): boolean => /^\d+$/.test(key);

export function makeLookups(found: Answers<Found | null>, arts: Answers<string | null>, later: (f: () => void) => void = queueMicrotask) {
  let resolvers: Resolvers | null = null;
  const asked = new Set<string>();
  let ids: string[] = [];
  let planned = false;
  const artAsked = new Set<string>();
  const artQueue: string[] = [];
  let running = 0;

  async function askIds(batch: string[]) {
    const r = resolvers;
    if (!r) return;
    let list: (Found & { id: string })[] = [];
    try {
      list = await r.channels(batch);
    } catch {
      // Unknown for this session: the row says "Unknown channel".
    }
    const byId = new Map(list.map((c) => [c.id, c]));
    for (const id of batch) {
      const c = byId.get(id);
      found.set(id, c ? { login: c.login, name: c.name, avatar: c.avatar ?? null } : null);
    }
  }

  function flushIds() {
    planned = false;
    const all = ids;
    ids = [];
    for (let i = 0; i < all.length; i += MAX_IDS) void askIds(all.slice(i, i + MAX_IDS));
  }

  async function nextArt() {
    const r = resolvers;
    if (!r) return;
    while (running < ART_AT_ONCE && artQueue.length) {
      const name = artQueue.shift() as string;
      running++;
      void r
        .boxArt(name)
        .catch(() => null)
        .then((url) => {
          arts.set(name, url || null);
          running--;
          void nextArt();
        });
    }
  }

  return {
    /** The app's resolvers; until then nothing is asked. */
    use(r: Resolvers | null): void {
      resolvers = r;
    },
    /** Asks for the ids not known yet, in one batch per tick. */
    channels(keys: Iterable<string>): void {
      if (!resolvers) return;
      for (const k of keys) {
        if (!isUserId(k) || asked.has(k) || found.has(k)) continue;
        asked.add(k);
        ids.push(k);
      }
      if (ids.length && !planned) {
        planned = true;
        later(flushIds);
      }
    },
    /** Asks for a category's box art once per session, a couple at a time. */
    art(name: string | null | undefined): void {
      if (!resolvers || !name || artAsked.has(name) || arts.has(name)) return;
      artAsked.add(name);
      artQueue.push(name);
      void nextArt();
    },
  };
}
