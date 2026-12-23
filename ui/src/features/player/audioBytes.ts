// Captions on Linux: WebKitGTK doesn't give a playing video's sound to the page without taking
// it over, so the caption tap reads what hls.js puts in the player instead: the stream's own AAC
// frames, ahead of the play head. The player itself is never touched.

import { aacFrames, aacTrack, type AacFrame, type AacTrack } from './aacFrames.ts';

/** Seconds kept behind the play head: while captions run (a seek back), and otherwise. */
const BEHIND = 20;
const BEHIND_IDLE = 1;

interface Appending {
  type: string;
  data: Uint8Array;
  offset?: number;
  frag?: { sn?: number | string };
}
interface Bus {
  on(event: string, fn: (event: string, data: Appending) => void): void;
}

/** What one video has buffered of its sound, in order. */
export class AudioBytes {
  private frames: AacFrame[] = [];
  private track: AacTrack | null = null;
  private readonly now: () => number;
  private readonly listeners = new Set<() => void>();

  constructor(now: () => number) {
    this.now = now;
  }

  /** hls.js is about to append this. */
  append(d: Appending): void {
    if (d.type !== 'audio' && d.type !== 'audiovideo') return;
    const track = aacTrack(d.data);
    if (track) this.track = track;
    if (!this.track) return;
    this.add(aacFrames(this.track, d.data, d.offset ?? 0));
  }

  /** New frames take the place of what was there at their time (another quality, a reload). */
  add(more: AacFrame[]): void {
    if (!more.length) return;
    const from = more[0].start - more[0].duration / 2;
    const last = more[more.length - 1];
    const to = last.start + last.duration / 2;
    const f = this.frames;
    if (!f.length || f[f.length - 1].start < from) f.push(...more);
    else this.frames = [...f.filter((x) => x.start < from), ...more, ...f.filter((x) => x.start >= to)];
    const keep = this.now() - (this.listeners.size ? BEHIND : BEHIND_IDLE);
    const old = this.frames.findIndex((x) => x.start >= keep);
    if (old !== 0) this.frames.splice(0, old < 0 ? this.frames.length : old);
    for (const l of this.listeners) l();
  }

  /** Frames that start in [from, to). */
  between(from: number, to: number): AacFrame[] {
    return this.frames.filter((x) => x.start >= from && x.start < to);
  }

  /** Called after each append until the returned function is. */
  listen(fn: () => void): () => void {
    this.listeners.add(fn);
    return () => void this.listeners.delete(fn);
  }

  clear(): void {
    this.frames = [];
    this.track = null;
  }
}

const all = new WeakMap<HTMLVideoElement, AudioBytes>();

export function audioBytes(video: HTMLVideoElement): AudioBytes {
  let a = all.get(video);
  if (!a) all.set(video, (a = new AudioBytes(() => video.currentTime)));
  return a;
}

/** A new hls.js instance plays in `video`. */
export function keepAudio(video: HTMLVideoElement, hls: unknown, appending: string): void {
  const a = audioBytes(video);
  a.clear();
  (hls as Bus).on(appending, (_, d) => a.append(d));
}
