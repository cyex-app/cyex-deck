// Captions pass 4: "no audio" means the capture is broken, not that the stream is quiet.
//
// A quiet game stream keeps sending low but non-zero samples: that stays "listening". Only
// digital silence (every sample within 2 LSB, what a dead capture delivers) or no frames at all
// for NO_AUDIO_S of playing time counts. Paused time never counts. Fed from the tap's frames and
// the video's own events (`timeupdate` while playing, `pause`/`playing`): no timer of its own.

export const NO_AUDIO_S = 10;
const SILENT_LSB = 2;

export class SilenceWatch {
  private readonly change: (noAudio: boolean) => void;
  private silentSince: number | null = null;
  /** Last frame, or the moment play (re)started. */
  private alive: number | null = null;
  private off = false;

  constructor(change: (noAudio: boolean) => void) {
    this.change = change;
  }

  private set(noAudio: boolean): void {
    if (noAudio === this.off) return;
    this.off = noAudio;
    this.change(noAudio);
  }

  /** One frame of the tap (the tap sends them only while playing). True: digital silence. */
  frame(pcm: Int16Array, now: number): boolean {
    this.alive = now;
    let peak = 0;
    for (let i = 0; i < pcm.length && peak <= SILENT_LSB; i++) peak = Math.max(peak, Math.abs(pcm[i]));
    if (peak > SILENT_LSB) {
      this.silentSince = null;
      this.set(false);
      return false;
    }
    this.silentSince ??= now;
    if (now - this.silentSince >= NO_AUDIO_S) this.set(true);
    return true;
  }

  /** Sound arrived that isn't looked at (AAC). */
  heard(now: number): void {
    this.alive = now;
    this.set(false);
  }

  /** The player's clock: `playing` false (paused, or just started again) restarts the count. */
  tick(now: number, playing: boolean): void {
    if (!playing || this.alive === null) {
      this.alive = now;
      this.silentSince = null;
      return;
    }
    if (now - this.alive >= NO_AUDIO_S) this.set(true);
  }
}
