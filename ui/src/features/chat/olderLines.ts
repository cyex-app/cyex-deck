// V114-M42 A chat that opens with only its newest lines gets the older ones as one `history` event a
// moment later (Rust's `olderPending`). A jump to a line not in yet waits for that event, at most
// OLDER_WAIT_MS, before it says the line left the chat.

export const OLDER_WAIT_MS = 4000;

export class OlderLines {
  private due = false;
  private waiters: (() => void)[] = [];

  /** Older lines are still on their way. */
  get pending(): boolean {
    return this.due;
  }

  /** From the open: how many older lines follow (0: none). */
  expect(count: number): void {
    if (count > 0) this.due = true;
    else this.arrived();
  }

  /** Their history event came in, or the chat closed: whoever waits looks again. */
  arrived(): void {
    this.due = false;
    const waiting = this.waiters;
    this.waiters = [];
    for (const f of waiting) f();
  }

  /** True once they're in (at once when none are due), false after `ms` with them still out. */
  wait(ms = OLDER_WAIT_MS): Promise<boolean> {
    if (!this.due) return Promise.resolve(true);
    return new Promise((resolve) => {
      const done = () => {
        clearTimeout(timer);
        resolve(true);
      };
      const timer = setTimeout(() => {
        this.waiters = this.waiters.filter((f) => f !== done);
        resolve(false);
      }, ms);
      this.waiters.push(done);
    });
  }
}
