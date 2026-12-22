// L151 Players that go on a tab switch (Linux). WebKitGTK tears a player down on the page's main
// thread and waits on the sound server meanwhile (~0.5-1 s), so the new tab's stream couldn't start
// until the old one was gone. The old one only stops loading and waits here; it's released once a
// new player plays (after that frame), or after MAX_WAIT_MS when none does, or at once when the
// page goes. No DOM here: park.ts wires it to the page.

/** A parked player goes after this long even when nothing new plays (an offline tab). */
export const MAX_WAIT_MS = 2000;
/** More parked than this: the oldest is released at once (fast switching keeps few decoders). */
export const MAX_PARKED = 2;

export interface LotDeps {
  setTimer(f: () => void, ms: number): unknown;
  clearTimer(t: unknown): void;
  /** Runs `f` once the page has drawn and is idle. */
  idle(f: () => void): void;
}

interface Car {
  release: () => void;
  timer: unknown;
  /** parked: waiting; leaving: queued for idle; gone: released. */
  state: 'parked' | 'leaving' | 'gone';
}

export class Lot {
  private cars: Car[] = [];
  private readonly d: LotDeps;

  constructor(d: LotDeps) {
    this.d = d;
  }

  /** Parked or queued, not yet released. */
  get size(): number {
    return this.cars.length;
  }

  /** `release` runs once, later. The caller has already stopped the player loading. */
  add(release: () => void): void {
    const car: Car = { release, timer: null, state: 'parked' };
    car.timer = this.d.setTimer(() => this.leave(car), MAX_WAIT_MS);
    this.cars.push(car);
    const parked = this.cars.filter((c) => c.state === 'parked');
    for (const c of parked.slice(0, Math.max(0, parked.length - MAX_PARKED))) this.run(c);
  }

  /** A new player plays: everything parked goes, after this frame. */
  played(): void {
    for (const c of [...this.cars]) this.leave(c);
  }

  /** The page goes: everything, now. */
  flush(): void {
    for (const c of [...this.cars]) this.run(c);
  }

  private leave(car: Car): void {
    if (car.state !== 'parked') return;
    car.state = 'leaving';
    this.d.clearTimer(car.timer);
    this.d.idle(() => this.run(car));
  }

  private run(car: Car): void {
    if (car.state === 'gone') return;
    car.state = 'gone';
    this.d.clearTimer(car.timer);
    this.cars = this.cars.filter((c) => c !== car);
    try {
      car.release();
    } catch {
      // Already torn down.
    }
  }
}
