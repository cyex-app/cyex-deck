// ui/src/features/captions/contract.ts

/** Where the text came from. */
export type CaptionSource = 'native' | 'onDevice';

/** One revision of one cue. A cue is one utterance; later revisions replace earlier ones. */
export interface CaptionEvent {
  /** The tile this belongs to (tabs: Tile.id). */
  tile: string;
  /** Playback generation. Bumped on seek, quality change, reconnect, channel change.
   *  Events with a generation lower than the tile's current one are stale: drop them. */
  generation: number;
  /** Increments per utterance within a tile and generation. */
  cue: number;
  /** Increments per change of this cue. A lower or equal revision of a known cue is dropped. */
  revision: number;
  kind: 'partial' | 'final';
  /** Media time in seconds (not wall clock). */
  start: number;
  end: number;
  /** Plain text. Never HTML. May contain any Unicode, incl. RTL and CJK. */
  text: string;
  /** BCP-47 primary tag of the spoken language, when known ('en', 'es', 'fr', 'ko', …). */
  spoken?: string;
  /** Language of `text`. Differs from `spoken` only when translated. */
  shown?: string;
  source: CaptionSource;
}

/** What the engine can do right now for a tile. The UI shows only what is offered. */
export interface CaptionCapabilities {
  /** Generated captions exist in this build. False: the CC button is still shown for native
   *  captions; if neither is available it is disabled with the tooltip "No captions in this build". */
  onDevice: boolean;
  /** Languages the engine advertises, BCP-47 primary tags. Empty = no language rows. */
  languages: string[];
  /** Translation to English can be offered for the tile's spoken language. */
  translateToEnglish: boolean;
  /** Native captions were seen on this stream. */
  native: boolean;
}

export type CaptionStatus =
  | { state: 'off' }
  | { state: 'starting' }
  | {
      state: 'listening';
      source: CaptionSource;
      spoken?: string;
      shown?: string;
      /** Only when English is asked for. Until 'on', and after 'failed', the original is shown.
       *  'missing': the translation isn't downloaded. */
      translation?: 'loading' | 'on' | 'failed' | 'missing';
    }
  | { state: 'unavailable'; reason: 'noModel' | 'needsDownload' | 'noAudio' | 'unsupportedLanguage' | 'failed' | 'cantStart' | 'needsRuntime' };

export interface CaptionFeed {
  /** Called when a tile's captions are switched on or its request changes. Must be cheap and
   *  must never throw. Returns an unsubscribe that stops everything for that tile. */
  open(
    tile: string,
    request: CaptionRequest,
    sink: { event(e: CaptionEvent): void; status(s: CaptionStatus): void },
  ): () => void;
  capabilities(tile: string): CaptionCapabilities;
}

export interface CaptionRequest {
  source: 'auto' | 'stream' | 'onDevice';
  /** 'auto' or a BCP-47 primary tag. */
  spoken: string;
  /** 'original' or 'en'. */
  show: 'original' | 'en';
}
