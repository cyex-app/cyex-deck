// V105-10 Volume past 100 %: what the element does and what the gain adds on top.

/** 500 %, Rust's MAX_BOOST. */
export const MAX_BOOST = 5;

/** The highest volume the slider allows. */
export function maxVolume(boost: boolean): number {
  return boost ? MAX_BOOST : 1;
}

export function clampVolume(v: number, boost: boolean): number {
  return Math.min(maxVolume(boost), Math.max(0, v));
}

/** The element plays up to 100 %; the gain takes over above it. */
export function split(volume: number): { element: number; gain: number } {
  return volume <= 1 ? { element: volume, gain: 1 } : { element: 1, gain: volume };
}

/** V118-23 What the graph's gain does. In WebKitGTK an element's own volume and mute don't reach
 *  its Web Audio sound, so there the gain does them too (`heard`: 0 while muted, else the
 *  element's volume). Chromium applies them before the graph. */
export function graphGain(linux: boolean, gain: number, heard: number): number {
  return linux ? gain * heard : gain;
}

/** V118-23 Whether a boosted video may enter the graph now. Linux: it is heard only through the
 *  context from then on, and starting that waits on the sound server (L146), so only while the
 *  video plays and the context runs. Until then the player keeps its own sound, up to 100 %. */
export function mayBuild(linux: boolean, paused: boolean, context: { state: string; currentTime: number } | null): boolean {
  return !linux || (!paused && context?.state === 'running' && context.currentTime >= CONTEXT_PLAYS_S);
}

/** WebKitGTK says "running" up to 2 s before the output takes sound; its clock tells, s. */
export const CONTEXT_PLAYS_S = 0.2;

/** V105-10 The limiter after the boost's gain: keeps 500 % from clipping. */
export const LIMITER = { threshold: -3, knee: 0, ratio: 20, attack: 0.003, release: 0.25 } as const;

/** Chromium's compressor adds make-up gain (+1,71 dB at these settings, measured); this takes it back out. */
export const LIMITER_MAKEUP = 10 ** (-1.71 / 20);

/** V1051-01 Whether the boost context needs a nudge: a video routed through it is clocked by it. */
export function needsResume(state: string): boolean {
  return state !== 'running' && state !== 'closed';
}
