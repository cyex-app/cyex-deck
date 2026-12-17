import type { CaptionFeed } from './contract.ts';
import { scripts } from './fakeScripts.ts';

// Script timing is independent of the player. Stamp each emitted revision in media time.
export function fakeFeed(now: () => number): CaptionFeed {
  return {
    capabilities: () => ({ native:true, onDevice:true, translateToEnglish:true, languages:['en','es','fr','ko','de','pt','ja','it','ar','zh'] }),
    open(tile, request, sink) {
      let i = 0, offset = 0, stopped = false;
      let timer: ReturnType<typeof setTimeout>;
      const source = request.source === 'stream' ? 'native' : 'onDevice';
      function advance() {
        if (stopped) return;
        const s = scripts[i++];
        if (s.status) sink.status(s.status.state === 'listening' ? { ...s.status,source } : s.status);
        const start = now();
        for (const e of s.events ?? []) sink.event({
          ...e, tile, source, start, end:start + e.end - e.start, generation:offset + e.generation,
        });
        if (i === scripts.length) { i=0; offset+=2; }
        if (!stopped) timer = setTimeout(advance,s.delay*1000);
      }
      advance();
      return () => { stopped=true; clearTimeout(timer); };
    },
  };
}
