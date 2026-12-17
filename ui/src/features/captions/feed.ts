import type { CaptionFeed } from './contract';
import { fakeFeed } from './fakeFeed';
import { onDeviceFeed } from './onDevice.svelte';

// Dev server: the scripted feed. Builds: on-device captions (onDevice.svelte.ts), offered only
// when the worker and a model are there. `media`: the player's video (the tap's source).
export const feed = (now: () => number, media: () => HTMLVideoElement | undefined = () => undefined): CaptionFeed =>
  import.meta.env.DEV ? fakeFeed(now) : onDeviceFeed(media);
