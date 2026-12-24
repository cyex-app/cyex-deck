// V118-75 The note over a player whose sound output hangs (hungOutput.ts), and going on muted.
// Windows only: on Linux the sound gate watches the sound server (soundGate.svelte.ts).

import { untrack } from 'svelte';

import { everyShown } from '../../lib/awake';
import { platform } from '../../lib/platform';
import { lookAtOutput } from '../captions/output';
import { HungOutput, PLAYED_S } from './hungOutput';
import type { Sound } from './sound.svelte';
import { StallWatch } from './stallWatch';

export interface Hung {
  readonly on: boolean;
  /** For the player's {#key}: only a new video element comes loose from the output. */
  readonly fresh: number;
  /** The note's button. */
  readonly mute: () => void;
}

export function useHungOutput(video: () => HTMLVideoElement | undefined, sound: Sound): Hung {
  let on = $state(false);
  let fresh = $state(0);

  $effect(() => {
    const v = video();
    if (!v || platform.os === 'linux') return;
    const watch = new StallWatch();
    const time = () => watch.time(v.currentTime, performance.now(), v.seeking, v.playbackRate);
    const seeking = () => watch.seeking();
    const seeked = () => watch.seeked(v.currentTime, performance.now());
    // By the events: hls.js starting the media over leaves `paused` true, and that is no pause.
    let paused = v.paused;
    const flip = () => (paused = v.paused);
    v.addEventListener('pause', flip);
    v.addEventListener('play', flip);
    v.addEventListener('timeupdate', time);
    v.addEventListener('seeking', seeking);
    v.addEventListener('seeked', seeked);
    const hung = new HungOutput({
      // Only the default output can be looked at.
      look: () => (v.sinkId ? Promise.resolve('runs') : lookAtOutput()),
      show: (o) => (on = o),
      back: () => fresh++,
    });
    const stop = everyShown(() => {
      time();
      hung.check({ now: performance.now(), played: watch.take(false).clock > PLAYED_S, idle: paused || v.ended, ready: v.readyState >= 3 });
    }, 1000);
    return () => {
      stop();
      hung.stop();
      v.removeEventListener('pause', flip);
      v.removeEventListener('play', flip);
      v.removeEventListener('timeupdate', time);
      v.removeEventListener('seeking', seeking);
      v.removeEventListener('seeked', seeked);
      on = false;
    };
  });

  // Muted by the note's button, the M key or the tab: it goes on. Not boosted, since that plays
  // through the output even muted.
  $effect(() => {
    if (!on || !sound.muted) return;
    untrack(() => {
      if (sound.boost) sound.setBoost(false);
      on = false;
      fresh++;
    });
  });

  return {
    get on() {
      return on;
    },
    get fresh() {
      return fresh;
    },
    mute: () => sound.set(sound.volume, true, true),
  };
}
