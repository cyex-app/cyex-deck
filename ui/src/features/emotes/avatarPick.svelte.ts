// V111-22 One place that decides which profile picture a spot shows: the user's 7TV one,
// or Twitch's when the 7TV one errors or isn't loaded in AVATAR_TIMEOUT_MS. Call during
// component init. A failure is remembered per login for the session, so other spots use
// Twitch at once; a late load never flips back. V113-21 A cyex.tv picture comes first, then
// 7TV's, then Twitch's; each falls through the same way.

import { cyextvOn } from '../../lib/cyextv';
import { settings } from '../../lib/settings.svelte';
import { fallbackFor, noteLoaded } from '../../lib/sevenTvCdn';
import { AVATAR_TIMEOUT_MS, FailedSet, next, type Phase } from './avatarFallback';
import { avatars } from './avatars.svelte';

const memory = new FailedSet();
/** Bumped on a new failure so every spot re-reads the memory. */
let version = $state(0);

export type PictureSource = 'cyextv' | '7tv';

/** One candidate picture, tried once per key and session. */
function probe(key: () => string, src: () => string | null) {
  const url = $derived(src());
  const k = $derived(key());

  $effect(() => {
    const u = url;
    const kk = k;
    if (!u || !kk || memory.has(kk)) return;
    let phase: Phase = 'trying';
    const step = (e: 'load' | 'error' | 'timeout') => {
      phase = next(phase, e);
      if (phase === 'failed' && !memory.has(kk)) {
        memory.add(kk);
        version++;
      }
    };
    const img = new Image();
    img.referrerPolicy = 'no-referrer';
    // V116-16 A mirror miss tries 7TV's copy once before it counts as failed.
    let retried = false;
    img.onload = () => {
      noteLoaded(img.src, retried);
      step('load');
    };
    img.onerror = () => {
      const back = retried ? null : fallbackFor(img.src);
      if (!back) return step('error');
      retried = true;
      img.src = back;
    };
    img.src = u;
    const t = setTimeout(() => step('timeout'), AVATAR_TIMEOUT_MS);
    return () => {
      clearTimeout(t);
      img.onload = img.onerror = null;
    };
  });

  return {
    get url(): string | null {
      void version;
      return k && !memory.has(k) ? url : null;
    },
    get failed(): boolean {
      void version;
      return !!k && !!url && memory.has(k);
    },
  };
}

/** The picture to show over Twitch's: cyex.tv's (by user id), else 7TV's (by login). */
export function profilePick(login: () => string | null | undefined, userId: () => string | null | undefined = () => null) {
  const tv = probe(
    () => (userId() ? `cyextv:${userId()}` : ''),
    () => (cyextvOn(settings.v.chat.cyextvCosmetics || settings.v.chat.cyextvBadges) ? avatars.ofCyextv(userId()) : null),
  );
  const stv = probe(
    () => login()?.toLowerCase() ?? '',
    () => avatars.of(login()),
  );
  return {
    /** The custom picture's URL while it is the one to show, else `null` (Twitch's). */
    get url(): string | null {
      return tv.url ?? stv.url;
    },
    /** Whose picture `url` is. */
    get source(): PictureSource | null {
      return tv.url ? 'cyextv' : stv.url ? '7tv' : null;
    },
    /** It had one but couldn't use any. */
    get failed(): boolean {
      return !this.url && (tv.failed || stv.failed);
    },
  };
}

/** C23 7TV's picture alone (by login), as before cyex.tv's. */
export const sevenTvPick = (login: () => string | null | undefined) => profilePick(login);
