// V118-95 A mention can be in Mentions and in Global mentions. Seen in one, it isn't news in the
// other: its line leaves that count, and a copy that comes later never counts there.

/** Seen lines remembered, the oldest out first. More than both lists hold. */
const KEEP = 2_000;

export class ReadMentions {
  private readonly keys = new Set<string>();
  private readonly told: ((keys: ReadonlySet<string>) => void)[] = [];

  /** Lines (`channel/id`) that were on screen in one of the two lists. */
  read(keys: readonly string[]): void {
    if (!keys.length) return;
    for (const k of keys) {
      this.keys.delete(k);
      this.keys.add(k);
    }
    for (const k of this.keys) {
      if (this.keys.size <= KEEP) break;
      this.keys.delete(k);
    }
    const now = new Set(keys);
    for (const f of this.told) f(now);
  }

  /** Only the lines not seen in the other list. */
  fresh(keys: readonly string[]): string[] {
    return keys.filter((k) => !this.keys.has(k));
  }

  onRead(f: (keys: ReadonlySet<string>) => void): void {
    this.told.push(f);
  }
}

/** `counted` without the lines just read; the same array when none was in it. */
export function without(counted: readonly string[], read: ReadonlySet<string>): readonly string[] {
  const left = counted.filter((k) => !read.has(k));
  return left.length === counted.length ? counted : left;
}

export const readMentions = new ReadMentions();
