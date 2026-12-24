// V118-75 A player with its sound on waits for the PC's sound output: one that hangs (a device that
// went away, a driver that stopped) holds the picture for good. Said only when both are sure: the
// picture stands although data is there, and a silent look at the output itself (captions/output.ts)
// found it hanging twice in a row.

import type { Output } from '../captions/output.ts';

export const HUNG_TEXT = 'Your sound output doesn’t answer.';

/** Checks (one a second) without play before it looks, and how many of them had data. */
const STANDS = 3;
const WITH_DATA = 2;
/** s of play in one check that count as playing. On a hanging output each jump back to live still
 *  shows about 4 frames (0.07 s, measured 2026/12/24), every 5 to 8 s. */
export const PLAYED_S = 0.25;
/** ms between two looks. */
export const LOOK_AGAIN_MS = 10_000;
/** ms between two checks that mean the page or the PC slept. */
const SLEPT_MS = 2500;

export interface Check {
  readonly now: number;
  /** Really played since the last check (seeks left out). */
  readonly played: boolean;
  /** Paused (by a pause, not by losing its source) or at its end. */
  readonly idle: boolean;
  /** Has data to play. */
  readonly ready: boolean;
}

export interface Hooks {
  look(): Promise<Output>;
  show(on: boolean): void;
  /** The output runs again, the picture still stands. */
  back(): void;
}

export class HungOutput {
  private last: number | null = null;
  private stands = 0;
  private withData = 0;
  private idle = 0;
  private next = 0;
  private on = false;
  private looking = false;
  /** Counts the starts over: a look from before one says nothing. */
  private turn = 0;
  private readonly h: Hooks;

  constructor(h: Hooks) {
    this.h = h;
  }

  /** Once a second while the page shows. */
  check(c: Check): void {
    const slept = this.last === null || c.now - this.last > SLEPT_MS;
    this.last = c.now;
    // One idle check alone may be a reopen, which pauses for a moment.
    this.idle = c.idle ? this.idle + 1 : 0;
    if (slept || c.played || this.idle > 1) return this.clear();
    this.stands++;
    if (c.ready) this.withData++;
    if (this.looking || c.now < this.next) return;
    if (this.on || (this.stands >= STANDS && this.withData >= WITH_DATA)) void this.look(c.now);
  }

  stop(): void {
    this.turn++;
  }

  private clear(): void {
    this.turn++;
    this.stands = this.withData = 0;
    this.looking = false;
    if (!this.on) return;
    this.on = false;
    this.h.show(false);
  }

  private async look(now: number): Promise<void> {
    const turn = this.turn;
    this.looking = true;
    this.next = now + LOOK_AGAIN_MS;
    let out = await this.h.look();
    if (!this.on && out === 'hangs' && turn === this.turn) out = await this.h.look();
    if (turn !== this.turn) return;
    this.looking = false;
    if (this.on) {
      if (out !== 'runs') return;
      this.clear();
      this.h.back();
    } else if (out === 'hangs') {
      this.on = true;
      this.h.show(true);
    }
  }
}
