// V115-ST23 Where Back goes inside Stats: the sub pages over the page first (channel → the list
// it came from), then the pages picked before. Immutable: every step makes a new trail.

export interface Place<P, S> {
  page: P;
  stack: readonly S[];
}

/** Places kept behind the current one. */
export const TRAIL_MAX = 20;

export class Trail<P, S> {
  readonly here: Place<P, S>;
  /** Places before, oldest first. */
  readonly before: readonly Place<P, S>[];

  constructor(page: P, here?: Place<P, S>, before: readonly Place<P, S>[] = []) {
    this.here = here ?? { page, stack: [] };
    this.before = before;
  }

  static at<P, S>(here: Place<P, S>): Trail<P, S> {
    return new Trail(here.page, here, []);
  }

  get canBack(): boolean {
    return this.here.stack.length > 0 || this.before.length > 0;
  }

  /** A page from the switcher or a link: the place left goes on the trail. */
  go(page: P): Trail<P, S> {
    if (page === this.here.page && !this.here.stack.length) return this;
    return new Trail(page, { page, stack: [] }, [...this.before, this.here].slice(-TRAIL_MAX));
  }

  /** A channel, category or day page over this one. */
  push(sub: S): Trail<P, S> {
    return new Trail(this.here.page, { page: this.here.page, stack: [...this.here.stack, sub] }, this.before);
  }

  /** Off the top sub page, else back to the place before; null when Back leaves Stats. */
  back(): Trail<P, S> | null {
    return this.up() ?? this.previous();
  }

  /** Off the top sub page only. */
  up(): Trail<P, S> | null {
    if (!this.here.stack.length) return null;
    return new Trail(this.here.page, { page: this.here.page, stack: this.here.stack.slice(0, -1) }, this.before);
  }

  previous(): Trail<P, S> | null {
    const last = this.before[this.before.length - 1];
    return last ? new Trail(last.page, last, this.before.slice(0, -1)) : null;
  }
}
