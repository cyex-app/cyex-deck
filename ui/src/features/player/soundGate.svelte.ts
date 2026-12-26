// L148 The sound server as the pages see it (Linux). WebKitGTK waits on it, on the page's main
// thread and without a time limit, for every pause, play, seek, volume change and player
// teardown: a stalled server froze every window. Rust probes it while this window has players
// (`sound_server_watch`) and says "ok", "stalled", "full" or "gone"; until it's "ok" again, players
// hold those calls (engine.svelte.ts, sound.svelte.ts, park.ts) and do them once it's back.
// L165 Only elements whose sink is connected to the server hold. One whose pipeline was built
// while no server could be reached plays without sound and goes on: the video never waits.

import { soundIpc } from '../../ipc/sound';
import { platform } from '../../lib/platform';
import { blocks, buildsQuiet, gateStep, holds, holdsLoad, type GateState, type ServerState } from './soundGate';

/** What changed: `back` once it answers again, `lost` when it had been gone (L149). */
export interface GateChange {
  readonly back: boolean;
  readonly lost: boolean;
}

/** V118-108 A server that was gone counts as back this long after it answers: it answers before it
 *  has its speakers, and a player built then could wait on it for good (about every fourth restart
 *  froze the page). Until then videos play on without sound, as while it's gone. */
const SETTLE_MS = 2000;

class SoundGate {
  private s = $state<GateState>({ state: 'ok', lost: false });
  /** L165 Elements with no sink on the server (none yet, or built without one). */
  private readonly quiet = new WeakSet<HTMLMediaElement>();
  /** Bumped when `quiet` changes, so readers rerun. */
  private marks = $state(0);
  private players = 0;
  private listening = false;
  private readonly backs = new Set<(lost: boolean) => void>();
  private readonly changes = new Set<(c: GateChange) => void>();
  /** L165 Linux: the server's state before the first answer is a guess. (Read when asked, not here:
   *  the platform loads after this module.) */
  private answered = false;
  private firstAnswer: Promise<void> | null = null;
  private answer: () => void = () => {};
  /** L167 Which wait for a word the 3 s timer belongs to. */
  private asks = 0;

  /** The sound server doesn't answer: the note shows. L160 Not when it's gone (no socket,
   *  refused): GStreamer's sink fails at once then and the video plays without sound. */
  get blocked(): boolean {
    return blocks(this.s.state);
  }

  /** V118-23 No server at all (L160): nothing waits, and nothing gets sound. */
  get gone(): boolean {
    return this.s.state === 'gone';
  }

  /** L165 Calls into `el`'s sound (play, pause, seek, volume, teardown) must wait now. */
  holds(el: HTMLMediaElement): boolean {
    void this.marks;
    return holds(this.s.state, this.quiet.has(el));
  }

  /** L165 A new source for `el` must wait now. */
  holdsLoad(el: HTMLMediaElement): boolean {
    void this.marks;
    return holdsLoad(this.s.state, this.quiet.has(el));
  }

  /** L165 `el` has no pipeline yet (it never had a source, or it was emptied). */
  empty(el: HTMLMediaElement): void {
    if (platform.os !== 'linux' || this.quiet.has(el)) return;
    this.quiet.add(el);
    this.marks++;
  }

  /** L165 A pipeline is being built for `el` now: it gets a sink on the server only while that
   *  answers. */
  built(el: HTMLMediaElement): void {
    if (platform.os !== 'linux') return;
    const q = buildsQuiet(this.s.state);
    if (q === this.quiet.has(el)) return;
    if (q) this.quiet.add(el);
    else this.quiet.delete(el);
    this.marks++;
  }

  /** L165 `el` plays without sound (its pipeline has no sink on the server). */
  isQuiet(el: HTMLMediaElement): boolean {
    void this.marks;
    return this.quiet.has(el);
  }

  /** L165 Resolves once Rust has said what the server looks like (at most 3 s): a pipeline built
   *  on the guess 'ok' while the server takes connections and doesn't answer waits on it. */
  known(): Promise<void> | null {
    if (this.answered || platform.os !== 'linux') return null;
    if (!this.firstAnswer) {
      const asked = ++this.asks;
      this.firstAnswer = new Promise<void>((done) => {
        this.answer = done;
        setTimeout(() => asked === this.asks && this.heard(), 3000);
      });
    }
    return this.firstAnswer;
  }

  private heard(): void {
    this.answered = true;
    this.answer();
  }

  /** A player came; the returned call says it's gone. Linux only: elsewhere nothing waits.
   *  L167 The first after none waits for a fresh word again: Rust stops probing while no
   *  player is left, so what it knew is a guess by now. */
  add(): () => void {
    if (platform.os !== 'linux') return () => {};
    if (this.players++ === 0) {
      if (this.answered) {
        this.answered = false;
        this.firstAnswer = null;
      }
      this.watch(true);
    }
    let done = false;
    return () => {
      if (done) return;
      done = true;
      if (--this.players === 0) this.watch(false);
    };
  }

  /** `f(lost)` each time the server answers again; `lost`: it had been gone (L149). */
  onBack(f: (lost: boolean) => void): () => void {
    this.backs.add(f);
    return () => this.backs.delete(f);
  }

  /** L165 `f` on every change of state, after the `onBack` calls. */
  onChange(f: (c: GateChange) => void): () => void {
    this.changes.add(f);
    return () => this.changes.delete(f);
  }

  private watch(on: boolean): void {
    if (!this.listening) {
      this.listening = true;
      soundIpc.onServer((st) => this.set(st)).catch(() => {});
    }
    soundIpc
      .serverWatch(on)
      .then((st) => this.set(st))
      .catch(() => {})
      .finally(() => on && this.heard());
  }

  private settling: ReturnType<typeof setTimeout> | undefined;

  private set(next: ServerState): void {
    clearTimeout(this.settling);
    if (next === 'ok' && this.s.state === 'gone') {
      this.settling = setTimeout(() => this.take(next), SETTLE_MS);
      return;
    }
    this.take(next);
  }

  private take(next: ServerState): void {
    if (next === this.s.state) return;
    const r = gateStep(this.s, next);
    this.s = r.s;
    if (r.back) for (const f of [...this.backs]) f(r.lost);
    for (const f of [...this.changes]) f({ back: r.back, lost: r.lost });
  }
}

export const soundGate = new SoundGate();
