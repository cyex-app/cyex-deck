// V113-33 The emote menu a message box completes from: asked once, and again when the channel's
// emotes changed live. The old list stays until the new one is in.

export class MenuSlot<T> {
  value: T | null = null;
  private started = false;
  private gen = 0;

  private readonly ask: () => Promise<T>;

  private readonly changed: ((was: T | null, now: T) => void) | undefined;

  constructor(ask: () => Promise<T>, changed?: (was: T | null, now: T) => void) {
    this.ask = ask;
    this.changed = changed;
  }

  /** First use asks; later calls do nothing. */
  load(): void {
    if (this.started) return;
    this.started = true;
    this.fetch();
  }

  /** The list is out of date: ask again now if it was ever asked for, else the first load will. */
  invalidate(): void {
    if (this.started) this.fetch();
  }

  private fetch(): void {
    const mine = ++this.gen;
    this.ask()
      .then((v) => {
        if (mine !== this.gen) return;
        this.changed?.(this.value, v);
        this.value = v;
      })
      .catch(() => {
        // A failed first ask is tried again by the next load.
        if (mine === this.gen && this.value === null) this.started = false;
      });
  }
}
