import type { CaptionFeed } from './contract';
import { fakeFeed } from './fakeFeed';

const unavailable: CaptionFeed = {
  capabilities: () => ({ native:false, onDevice:false, languages:[], translateToEnglish:false }),
  open(_tile, _request, sink) {
    sink.status({ state:'unavailable', reason:'noModel' });
    return () => {};
  },
};

// The engine supplies a CaptionFeed here. No synthetic cues in production.
export const feed = (now: () => number): CaptionFeed => import.meta.env.DEV ? fakeFeed(now) : unavailable;
