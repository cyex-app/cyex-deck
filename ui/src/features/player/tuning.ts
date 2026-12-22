// L21 Player constants that differ by system. Windows keeps today's numbers (measured on
// WebView2). The Linux ones are GUESSES until measured on WebKitGTK (Phase 1): its GStreamer
// pipeline wants more queued data before it plays, a seek flushes it, and a rate change may too.

import { platform } from '../../lib/platform.ts';

export interface Tuning {
  /** s of spare buffer added to every steering threshold (steer.ts), so the floor is SPARE_LOW + this. */
  spareExtra: number;
  /** Playback speed while there is spare to burn, and while it runs thin (steer.ts). */
  rateFast: number;
  rateSlow: number;
  /** s from the live end hls.js syncs to with low latency (liveEdge.ts). */
  syncLow: number;
  /** ms a jump waits for `canplay` before it starts over (engine). */
  canplayMs: number;
  /** Bytes per streamed piece with low latency (fmp4Stream.ts). */
  chunk: number;
  /** s a buffered range may start after the play head and still hold it (rangeEnd). */
  rangeTolerance: number;
}

export const WINDOWS_TUNING: Tuning = {
  spareExtra: 0,
  rateFast: 1.05,
  rateSlow: 0.95,
  syncLow: 5,
  canplayMs: 1500,
  chunk: 32 * 1024,
  rangeTolerance: 0,
};

export const LINUX_TUNING: Tuning = {
  spareExtra: 0.5,
  rateFast: 1.03,
  rateSlow: 0.97,
  syncLow: 7,
  canplayMs: 3000,
  chunk: 96 * 1024,
  rangeTolerance: 0.15,
};

/** The numbers for this system (`os` only for tests). */
export function tune(os: string = platform.os): Tuning {
  return os === 'linux' ? LINUX_TUNING : WINDOWS_TUNING;
}
