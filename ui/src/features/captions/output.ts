// V118-66 Captions never stop the picture. Capturing a player's sound (tap.ts) also ties a muted
// player to the PC's sound output, and one that hangs (a device that went away, a driver that
// stopped) then holds the picture, for good: only a new video element comes loose again. So the
// output has to run before a player is captured, and captions let go when it stops later.

/** What `outputRuns` needs of an AudioContext. */
export interface Clock {
  readonly state: string;
  readonly currentTime: number;
  resume(): Promise<void>;
  close(): Promise<void>;
}

/** `unknown`: the page may not start sound yet, so it can't be judged. */
export type Output = 'runs' | 'hangs' | 'unknown';

/** Media seconds that prove a running output, and how long it may take (Bluetooth wakes slowly), ms. */
const MOVED = 0.05;
export const WAIT = 3_000;
const STEP = 50;

/** Whether the default sound output plays. Nothing is heard. Without any device Chromium
 *  has a clock of its own. */
export async function outputRuns(make: () => Clock = () => new AudioContext(), pause = (ms: number) => new Promise<void>((r) => setTimeout(r, ms))): Promise<Output> {
  let c: Clock;
  try {
    c = make();
  } catch {
    return 'runs';
  }
  void c.resume().catch(() => {});
  const from = c.currentTime;
  let runs = false;
  for (let ms = 0; !runs && ms < WAIT; ms += STEP) {
    await pause(STEP);
    runs = c.currentTime - from > MOVED;
  }
  const judged = c.state === 'running';
  void c.close().catch(() => {});
  return runs ? 'runs' : judged ? 'hangs' : 'unknown';
}

/** One look for all players that ask at the same time. */
let looking: Promise<Output> | undefined;
export const lookAtOutput = () => (looking ??= outputRuns().finally(() => (looking = undefined)));

/** Between two looks at an output that hangs, ms. */
export const AGAIN = 15_000;
/** V118-77 The next look after one that couldn't judge, ms. */
export const SOON = 10_000;

export interface Ears {
  runs(): Promise<Output>;
  /** Captures the player; gives the way to let go. */
  capture(): () => void;
  /** No sound to listen to, or there is again. */
  deaf(v: boolean): void;
  /** Let go of a player that hangs now. */
  hung(): void;
  /** `fn` after `ms`; gives the way to call it off. */
  later(fn: () => void, ms: number): () => void;
}

/** Seconds of digital silence in a row before it looks, and between two looks after that. */
const SILENT = 10;
const LOOK_AGAIN = 60;

/** Captures only while the output runs, or nobody can tell yet. `heard`: a piece of sound came. Counted in sound, not in time:
 *  a player on a hanging output stops and starts all the time. */
export function listen(e: Ears): { heard(silent: boolean, seconds: number): void; stop(): void } {
  let silence = 0;
  let next = SILENT;
  let stopped = false;
  let looking = false;
  let letGo: (() => void) | undefined;
  let callOff: (() => void) | undefined;
  const look = (then: (out: Output) => void) => {
    if (looking || stopped) return;
    looking = true;
    void e.runs().then((out) => {
      looking = false;
      if (!stopped) then(out);
    });
  };
  const wait = () => {
    e.deaf(true);
    again(begin, AGAIN);
  };
  const again = (fn: () => void, ms: number) => {
    callOff?.();
    callOff = e.later(() => {
      callOff = undefined;
      fn();
    }, ms);
  };
  /** V118-77 Is the output still there? One that can't be judged is looked at again soon. */
  const check = () => look((out) => {
    if (!letGo || out === 'runs') return;
    if (out === 'unknown') return again(check, SOON);
    letGo();
    letGo = undefined;
    wait();
    e.hung();
  });
  function begin(): void {
    look((out) => {
      if (out === 'hangs') return wait();
      e.deaf(false);
      letGo = e.capture();
      if (out === 'unknown') again(check, SOON);
    });
  }
  begin();
  return {
    heard(silent, seconds) {
      silence = silent ? silence + seconds : 0;
      if (!silent) next = SILENT;
      if (!letGo || silence < next) return;
      next = silence + LOOK_AGAIN;
      check();
    },
    stop() {
      stopped = true;
      callOff?.();
      letGo?.();
    },
  };
}
