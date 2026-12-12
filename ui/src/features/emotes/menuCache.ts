// V113-33 Emote menus go stale when a channel's set changes live. Plain logic, so tests can run it.

/** Drops the entries of `login` from a `login|account` keyed cache; `''` drops them all. */
export function dropByLogin<V>(cache: Map<string, V>, login: string): void {
  if (!login) return void cache.clear();
  const head = `${login}|`;
  for (const key of [...cache.keys()]) if (key.startsWith(head)) cache.delete(key);
}

/** Gathers logins for `delay` ms from the first one, then hands them over once: a set switch adds
 * hundreds of emotes in a burst and should cost one ask. */
export class Burst {
  private logins = new Set<string>();
  private timer: ReturnType<typeof setTimeout> | null = null;

  private readonly delay: number;
  private readonly flush: (logins: string[]) => void;

  constructor(delay: number, flush: (logins: string[]) => void) {
    this.delay = delay;
    this.flush = flush;
  }

  push(login: string): void {
    this.logins.add(login);
    if (this.timer !== null) return;
    this.timer = setTimeout(() => {
      this.timer = null;
      const out = this.logins;
      this.logins = new Set();
      // One for everyone covers the rest.
      this.flush(out.has('') ? [''] : [...out]);
    }, this.delay);
  }
}

/** V114 Runs `sweep` `ms` after it is armed, and again while `sweep` says entries are left: a cache
 *  read once (a channel opened once) empties on its own instead of waiting for the next read. */
export class Sweep {
  private timer: ReturnType<typeof setTimeout> | null = null;

  private readonly ms: number;
  private readonly sweep: () => boolean;

  constructor(ms: number, sweep: () => boolean) {
    this.ms = ms;
    this.sweep = sweep;
  }

  arm(): void {
    if (this.timer !== null) return;
    this.timer = setTimeout(() => {
      this.timer = null;
      if (this.sweep()) this.arm();
    }, this.ms);
  }
}
