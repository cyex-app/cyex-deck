// L148 The sound server as the pages see it (Linux). WebKitGTK waits on it, on the page's main
// thread and without a time limit, for every pause, play, seek, volume change and player
// teardown: a stalled server froze every window. Rust probes it while this window has players
// (`sound_server_watch`) and says "ok", "stalled" or "gone"; until it's "ok" again, players hold
// those calls (engine.svelte.ts, sound.svelte.ts, park.ts) and do them once it's back.

import { soundIpc } from '../../ipc/sound';
import { platform } from '../../lib/platform';
import { gateStep, type GateState, type ServerState } from './soundGate';

class SoundGate {
  private s = $state<GateState>({ state: 'ok', lost: false });
  private players = 0;
  private listening = false;
  private readonly backs = new Set<(lost: boolean) => void>();

  /** Players must not call into the sound system now. L160 Only while it's stalled (connected,
   *  no answer): that's what WebKit waits on. With none at all ("gone": no socket, refused)
   *  GStreamer's sink fails at once and the video plays without sound (WSL, 0.1.14: played 3 min
   *  with the server unreachable); holding then kept every player waiting for good on a system
   *  without a PulseAudio-compatible server. L149's reload once it's back stays. */
  get blocked(): boolean {
    return this.s.state === 'stalled';
  }

  /** A player came; the returned call says it's gone. Linux only: elsewhere nothing waits. */
  add(): () => void {
    if (platform.os !== 'linux') return () => {};
    if (this.players++ === 0) this.watch(true);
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

  private watch(on: boolean): void {
    if (!this.listening) {
      this.listening = true;
      soundIpc.onServer((st) => this.set(st)).catch(() => {});
    }
    soundIpc
      .serverWatch(on)
      .then((st) => this.set(st))
      .catch(() => {});
  }

  private set(next: ServerState): void {
    const r = gateStep(this.s, next);
    this.s = r.s;
    if (r.back) for (const f of [...this.backs]) f(r.lost);
  }
}

export const soundGate = new SoundGate();
