// V119-07 A recording that stands still although it should play and has its video: about 1 of 100
// starts on Linux (WebKitGTK's first seek never ended), and nothing woke it up, as the stall watch
// is for live streams. It's loaded again at the same spot.

/** Looks in a row (one a second) without a move. */
export const VOD_STILL_LOOKS = 6;
/** Seconds of video that must be loaded past the play head: less is the network's to solve. */
export const VOD_AHEAD_S = 3;
/** Tries before it's left alone, and the looks of play that give them back. */
export const VOD_TRIES = 3;
const PLAYS_LOOKS = 10;

export class VodStall {
  private pos = -1;
  private still = 0;
  private plays = 0;
  private tries = 0;

  /** A new start (the user's reload, another recording): fresh tries. */
  reset(): void {
    this.pos = -1;
    this.still = this.plays = this.tries = 0;
  }

  /** One look. `on`: it should be playing and has video ahead. True: load it again. */
  look(pos: number, on: boolean): boolean {
    const moved = Math.abs(pos - this.pos) > 0.01;
    this.pos = pos;
    if (!on || moved) {
      this.still = 0;
      this.plays = on ? this.plays + 1 : 0;
      if (this.plays >= PLAYS_LOOKS) this.tries = 0;
      return false;
    }
    this.plays = 0;
    if (++this.still < VOD_STILL_LOOKS || this.tries >= VOD_TRIES) return false;
    this.still = 0;
    this.tries++;
    return true;
  }
}
