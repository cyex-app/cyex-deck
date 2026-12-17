// V116-16 Where 7TV pictures (emotes, badges, paint layers, profile pictures) load from: 7TV's own
// CDN or a mirror picked in settings (`chat.seventvCdn`). The only place in the UI that names these
// hosts; Rust's twin is crates/emotes/src/seventv/cdn.rs, and both are checked against
// crates/emotes/tests/fixtures/7tv/cdn_vectors.json. Data keeps 7TV's URLs; `cdnUrl` picks the host
// when a picture is drawn. The 7TV API and EventAPI are not affected.
//
// A mirror picture that fails is tried once on 7TV's CDN. When 7TV serves it, the mirror was at
// fault: TRIP_AFTER such misses within TRIP_WINDOW_MS send every picture to 7TV for BACKOFF_MS
// (doubling up to BACKOFF_MAX_MS while it keeps failing); then the mirror is tried again. A picture
// 7TV can't serve either (a deleted emote) doesn't count, and nothing is tried a third time.

import type { SevenTvCdn } from '../ipc/bindings/SevenTvCdn';

/** 7TV's CDN: what the API gives and what ids are built into. */
export const ORIGIN = 'https://cdn.7tv.app/';

/** `https://<host>/` per choice. */
export const BASES: Record<SevenTvCdn, string> = {
  sevenTv: ORIGIN,
  lilb: 'https://cdn.lilb.dev/',
};

/** The host name per choice, for the settings. */
export const hostOf = (c: SevenTvCdn): string => new URL(BASES[c]).host;

export const TRIP_AFTER = 3;
export const TRIP_WINDOW_MS = 60_000;
export const BACKOFF_MS = 5 * 60_000;
export const BACKOFF_MAX_MS = 30 * 60_000;

/** The URL to load for a 7TV picture `url` from `base`. Anything not exactly on 7TV's CDN over https
 *  (another provider, a lookalike host, a user part) comes back unchanged. */
export function mapUrl(base: string, url: string): string {
  return base !== ORIGIN && url.startsWith(ORIGIN) ? base + url.slice(ORIGIN.length) : url;
}

/** 7TV's own URL for a picture from any offered host (or the test stand-in `extra`). */
export function canonicalOf(url: string, extra?: string | null): string {
  for (const base of [BASES.lilb, extra]) if (base && base !== ORIGIN && url.startsWith(base)) return ORIGIN + url.slice(base.length);
  return url;
}

/** An emote's file (`2x.webp`) on 7TV's CDN. */
export const sevenTvEmote = (id: string, file: string): string => `${ORIGIN}emote/${encodeURIComponent(id)}/${file}`;

/** The fallback state: mirror on, or skipped until a time. Clock injected for tests. */
export class Breaker {
  private misses: number[] = [];
  private until = 0;
  private wait = BACKOFF_MS;
  /** Just back from a pause: the next miss pauses again at once. */
  private trial = false;

  private now: () => number;
  private changed: (down: boolean) => void;

  constructor(now: () => number, changed: (down: boolean) => void = () => {}) {
    this.now = now;
    this.changed = changed;
  }

  /** True while pictures skip the mirror. */
  get down(): boolean {
    if (this.until && this.now() >= this.until) {
      this.until = 0;
      this.trial = true;
      this.changed(false);
    }
    return this.until > 0;
  }

  /** The mirror failed a picture 7TV then served. */
  miss(): void {
    if (this.down) return;
    const t = this.now();
    this.misses = [...this.misses.filter((m) => t - m < TRIP_WINDOW_MS), t];
    if (!this.trial && this.misses.length < TRIP_AFTER) return;
    this.until = t + this.wait;
    this.wait = Math.min(this.wait * 2, BACKOFF_MAX_MS);
    this.misses = [];
    this.trial = false;
    this.changed(true);
  }

  /** The mirror served a picture. */
  hit(): void {
    if (this.down) return;
    if (this.trial) {
      this.trial = false;
      this.wait = BACKOFF_MS;
    }
  }

  reset(): void {
    const was = this.until > 0;
    this.misses = [];
    this.until = 0;
    this.wait = BACKOFF_MS;
    this.trial = false;
    if (was) this.changed(false);
  }
}

// The live state: the choice from settings, a test stand-in (mocks builds), the breaker.

let choice: SevenTvCdn = 'sevenTv';
let standIn: string | null = null;
const listeners = new Set<(down: boolean) => void>();
const breaker = new Breaker(
  () => Date.now(),
  (down) => listeners.forEach((f) => f(down)),
);

/** The mirror base now in use, or null for 7TV's own. */
function mirror(): string | null {
  if (choice === 'sevenTv') return null;
  return standIn ?? BASES[choice];
}

/** Settings changed: new pictures use the new host; ones on screen stay. */
export function setSevenTvCdn(c: SevenTvCdn, mock: string | null = standIn): void {
  if (c === choice && mock === standIn) return;
  choice = BASES[c] ? c : 'sevenTv';
  standIn = mock;
  breaker.reset();
}

/** The URL to draw a 7TV picture from now. Other URLs come back unchanged. */
export function cdnUrl(url: string): string {
  const m = mirror();
  return m && !breaker.down ? mapUrl(m, url) : url;
}

/** Every URL of a srcset or a paint's CSS, mapped. */
export const cdnText = (text: string): string => (mirror() ? text.replaceAll(ORIGIN, cdnUrl(ORIGIN)) : text);

const onMirror = (url: string): boolean => {
  const m = mirror();
  return !!m && m !== ORIGIN && url.startsWith(m);
};

/** True while the picked mirror is skipped, for the settings line. */
export const cdnDown = (): boolean => !!mirror() && breaker.down;

export function onCdnDown(f: (down: boolean) => void): () => void {
  listeners.add(f);
  return () => listeners.delete(f);
}

/** A picture failed: 7TV's URL to try once instead, or null (not the mirror's, or already 7TV's). */
export function fallbackFor(url: string): string | null {
  return onMirror(url) ? canonicalOf(url, standIn) : null;
}

/** A picture loaded: `retried` when it was the fallback for a mirror miss. */
export function noteLoaded(url: string, retried: boolean): void {
  if (retried) breaker.miss();
  else if (onMirror(url)) breaker.hit();
}

const RETRY = 'cdnRetry';

/** An <img> failed. True if it now tries 7TV's copy (the error stops here). */
export function retryImage(img: HTMLImageElement): boolean {
  if (img.dataset[RETRY]) {
    delete img.dataset[RETRY];
    return false;
  }
  const back = fallbackFor(img.currentSrc || img.src);
  if (!back) return false;
  img.dataset[RETRY] = '1';
  if (img.srcset) img.srcset = img.srcset.replaceAll(mirror() ?? ORIGIN, ORIGIN);
  img.src = back;
  return true;
}

/** An <img> loaded. */
export function imageLoaded(img: HTMLImageElement): void {
  const retried = !!img.dataset[RETRY];
  if (retried) delete img.dataset[RETRY];
  noteLoaded(img.currentSrc || img.src, retried);
}

/** Watches every <img> in the page: a mirror miss tries 7TV's copy before the picture's own
 *  error handler hears of it. Returns the undo. */
export function watchImages(target: Document = document): () => void {
  // On the document, not the window: an element's load event never reaches the window.
  const error = (e: Event) => {
    if (e.target instanceof HTMLImageElement && retryImage(e.target)) e.stopImmediatePropagation();
  };
  const load = (e: Event) => {
    if (e.target instanceof HTMLImageElement) imageLoaded(e.target);
  };
  target.addEventListener('error', error, true);
  target.addEventListener('load', load, true);
  // Pictures that failed on the mirror before anyone heard (e.g. in a tab not shown) get 7TV's copy
  // once the mirror is skipped.
  const off = onCdnDown((down) => down && rescueImages(target));
  return () => {
    target.removeEventListener('error', error, true);
    target.removeEventListener('load', load, true);
    off();
  };
}

/** Every broken mirror picture in `doc` tries 7TV's copy. */
export function rescueImages(doc: Document): void {
  for (const img of doc.images) if (img.complete && !img.naturalWidth && !img.dataset[RETRY]) retryImage(img);
}

/** One picture loaded off-page (paints, profile picture probes): the picked host, then 7TV's once.
 *  The URL that worked, or null. */
export async function loadVia(url: string, load: (url: string) => Promise<boolean>): Promise<string | null> {
  const first = cdnUrl(url);
  if (await load(first)) {
    noteLoaded(first, false);
    return first;
  }
  const back = fallbackFor(first);
  if (!back || !(await load(back))) return null;
  noteLoaded(back, true);
  return back;
}
