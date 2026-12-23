// Captions on Linux: the tap over the stream's own AAC frames (player/audioBytes.ts). They are
// there before they are heard, so each goes out as the play head comes near.

import { audioBytes } from '../player/audioBytes.ts';
import type { AacFrame } from '../player/aacFrames.ts';
import type { Tap } from './tap.ts';
import { isCatchUp, type Place } from './seek.ts';

/** Sound goes out this long before it is heard: `timeupdate` comes four times a second. */
export const LEAD = 0.4;
/** Most frames in one message (0,34 s at 48 kHz; the largest AAC frames still fit the limit). */
export const BATCH = 16;
/** A hole in the stream longer than this starts a new message, s. */
const HOLE = 0.05;

/** `frames` as messages: joined, cut at holes and at `BATCH`. */
export function batches(frames: AacFrame[]): { start: number; adts: Uint8Array; count: number }[] {
  const out: { start: number; adts: Uint8Array; count: number }[] = [];
  for (let i = 0; i < frames.length; ) {
    let end = i + 1;
    while (end < frames.length && end - i < BATCH && Math.abs(frames[end].start - frames[end - 1].start - frames[end - 1].duration) < HOLE) end++;
    const part = frames.slice(i, end);
    const adts = new Uint8Array(part.reduce((n, f) => n + f.adts.length, 0));
    let at = 0;
    for (const f of part) {
      adts.set(f.adts, at);
      at += f.adts.length;
    }
    out.push({ start: part[0].start, adts, count: part.length });
    i = end;
  }
  return out;
}

/** Calls `frame` with the video's sound as ADTS frames while it plays. `generation` goes up on a
 *  seek or a new source, as in `tap`. */
export function tapAac(video: HTMLVideoElement, frame: (adts: Uint8Array, start: number, generation: number) => void): Tap {
  const bytes = audioBytes(video);
  let generation = 1;
  let place: Place | null = null;
  /** Media time of the next frame to send. */
  let next = video.currentTime;
  const send = () => {
    if (video.paused || video.seeking) return;
    const now = video.currentTime;
    place = { time: now, at: performance.now() / 1000, rate: video.playbackRate || 1 };
    // A catch-up jump passed these.
    next = Math.max(next, now - 0.5);
    const due = bytes.between(next, now + LEAD);
    if (!due.length) return;
    next = due[due.length - 1].start + due[due.length - 1].duration / 2;
    for (const b of batches(due)) frame(b.adts, b.start, generation);
  };
  const seeking = () => {
    if (isCatchUp(place, video.currentTime, performance.now() / 1000)) return;
    generation++;
    place = null;
    next = video.currentTime;
  };
  const emptied = () => {
    generation++;
    place = null;
    next = 0;
  };
  video.addEventListener('timeupdate', send);
  video.addEventListener('playing', send);
  video.addEventListener('seeking', seeking);
  video.addEventListener('emptied', emptied);
  const off = bytes.listen(send);
  send();
  return {
    stop() {
      off();
      video.removeEventListener('timeupdate', send);
      video.removeEventListener('playing', send);
      video.removeEventListener('seeking', seeking);
      video.removeEventListener('emptied', emptied);
    },
  };
}
