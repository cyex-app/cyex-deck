// JilTV outfits depend on the channel. Batch mounted names and remember negative answers too.
export type BadgeImage = [string, string];
type Show = (badge: BadgeImage | null) => void;
type Lookup = (channel: string, users: string[]) => Promise<Record<string, BadgeImage> | null>;
type Entry = { watchers: Set<Show>; value: BadgeImage | null; until: number };
const valid = /^[a-z0-9_]{1,25}$/;
const TTL = 60_000;
/** JilTV allows 600 requests a minute per address, and every window asks for itself. */
const GAP = 1000;
const MAX = 4000;

export class JilBadges {
  private readonly entries = new Map<string, Entry>();
  private readonly pending = new Set<string>();
  private readonly idle = new Set<string>();
  private running = false;
  private timer?: ReturnType<typeof setTimeout>;
  private retry = 0;
  private readonly lookup: Lookup;

  constructor(lookup: Lookup) {
    this.lookup = lookup;
  }

  watch(channel: string, login: string, show: Show) {
    if (!valid.test(channel) || !valid.test(login)) return;
    const key = channel + ':' + login;
    let entry = this.entries.get(key);
    if (!entry) {
      if (this.entries.size >= MAX) {
        const idle = this.idle.values().next().value;
        if (!idle) return;
        this.idle.delete(idle);
        this.entries.delete(idle);
      }
      entry = { watchers: new Set(), value: null, until: 0 };
      this.entries.set(key, entry);
    }
    this.idle.delete(key);
    entry.watchers.add(show);
    show(entry.value);
    if (entry.until <= Date.now()) {
      this.pending.add(key);
      this.schedule();
    }
    return () => {
      entry.watchers.delete(show);
      if (!entry.watchers.size) {
        this.pending.delete(key);
        this.idle.add(key);
      }
    };
  }

  private schedule() {
    if (this.timer || this.running || !this.pending.size) return;
    this.timer = setTimeout(() => void this.flush(), Math.max(GAP, this.retry - Date.now()));
  }

  async flush() {
    if (this.running) return;
    clearTimeout(this.timer);
    this.timer = undefined;
    const first = this.pending.values().next().value;
    if (!first) return;
    const channel = first.split(':')[0];
    const users: string[] = [];
    for (const key of this.pending) {
      if (!key.startsWith(channel + ':')) continue;
      this.pending.delete(key);
      users.push(key.slice(channel.length + 1));
      if (users.length === 100) break;
    }
    this.running = true;
    try {
      const result = await this.lookup(channel, users).catch(() => null);
      const until = Date.now() + TTL;
      if (!result) this.retry = until;
      for (const user of users) {
        const key = channel + ':' + user;
        this.pending.delete(key);
        const entry = this.entries.get(key);
        if (!entry) continue;
        entry.until = until;
        if (!result) continue;
        entry.value = Object.hasOwn(result, user) ? result[user] : null;
        for (const show of entry.watchers) show(entry.value);
      }
    } finally {
      this.running = false;
      this.schedule();
    }
  }
}
