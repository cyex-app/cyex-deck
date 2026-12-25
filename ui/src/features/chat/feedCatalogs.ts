// V118-93 A feed draws lines of many channels, most of them without a chat here. It holds the badge
// and cheer pictures of the ones it draws and asks Rust for what is there already; pictures read
// for a global mention arrive later as a push. Pure, so it's testable without runes.

export class FeedCatalogs {
  private readonly held = new Map<string, () => void>();
  private readonly hold: (login: string) => () => void;
  private readonly read: (logins: string[]) => void;

  constructor(hold: (login: string) => () => void, read: (logins: string[]) => void) {
    this.hold = hold;
    this.read = read;
  }

  /** The channels drawn now: new ones are held and asked for once together, the others let go. */
  draw(channels: Iterable<string>): void {
    const now = new Set(channels);
    for (const [login, release] of this.held) {
      if (now.has(login)) continue;
      release();
      this.held.delete(login);
    }
    const fresh = [...now].filter((l) => !this.held.has(l));
    for (const l of fresh) this.held.set(l, this.hold(l));
    if (fresh.length) this.read(fresh);
  }
}
