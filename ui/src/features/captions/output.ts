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

/** Media seconds that prove a running output, and how long it may take (Bluetooth wakes slowly), ms. */
const MOVED = 0.05;
export const WAIT = 3_000;
const STEP = 50;

/** Whether the default sound output plays. Nothing is heard. One that can't be judged (the page may
 *  not start sound yet) counts as running. Without any device Chromium has a clock of its own. */
export async function outputRuns(make: () => Clock = () => new AudioContext(), pause = (ms: number) => new Promise<void>((r) => setTimeout(r, ms))): Promise<boolean> {
  let c: Clock;
  try {
    c = make();
  } catch {
    return true;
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
  return runs || !judged;
}

/** Between two looks at an output that hangs, ms. */
export const AGAIN = 15_000;

export interface Ears {
  runs(): Promise<boolean>;
  /** Captures the player; gives the way to let go. */
  capture(): () => void;
  /** No sound to listen to, or there is again. */
  deaf(v: boolean): void;
  /** Let go of a player that hangs now. */
  hung(): void;
  /** `fn` after `AGAIN`; gives the way to call it off. */
  later(fn: () => void): () => void;
}

/** Seconds of digital silence in a row before it looks, and between two looks after that. */
const SILENT = 10;
const LOOK_AGAIN = 60;

/** Captures only while the output runs. `heard`: a piece of sound came. Counted in sound, not in time:
 *  a player on a hanging output stops and starts all the time. */
export function listen(e: Ears): { heard(silent: boolean, seconds: number): void; stop(): void } {
  let silence = 0;
  let next = SILENT;
  let stopped = false;
  let looking = false;
  let letGo: (() => void) | undefined;
  let callOff: (() => void) | undefined;
  const look = (then: (runs: boolean) => void) => {
    if (looking || stopped) return;
    looking = true;
    void e.runs().then((runs) => {
      looking = false;
      if (!stopped) then(runs);
    });
  };
  const wait = () => {
    e.deaf(true);
    callOff = e.later(begin);
  };
  function begin(): void {
    look((runs) => {
      if (!runs) return wait();
      e.deaf(false);
      letGo = e.capture();
    });
  }
  begin();
  return {
    heard(silent, seconds) {
      silence = silent ? silence + seconds : 0;
      if (!silent) next = SILENT;
      if (!letGo || silence < next) return;
      next = silence + LOOK_AGAIN;
      look((runs) => {
        if (runs || !letGo) return;
        letGo();
        letGo = undefined;
        wait();
        e.hung();
      });
    },
    stop() {
      stopped = true;
      callOff?.();
      letGo?.();
    },
  };
}
