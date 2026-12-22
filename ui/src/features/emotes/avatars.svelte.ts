// C23 Animated 7TV profile pictures, by login. V113-21 cyex.tv's, by Twitch user id. Each asked
// for once per run; the still frame shows while the window isn't focused (E2).

import { SvelteMap } from 'svelte/reactivity';

import type { Avatar } from '../../ipc/bindings/Avatar';
import { emotesIpc } from '../../ipc/emotes';
import { focus } from '../../lib/focus.svelte';
import { CappedSet } from '../../lib/capped';
import { cdnUrl } from '../../lib/sevenTvCdn';

/** V114 Pictures kept, and people asked about (most have none); one dropped is asked again. */
const MAX_PICTURES = 500;
const MAX_ASKED = 5000;

/** Puts `a` in `map` as the newest; past MAX_PICTURES the oldest go, from `asked` too, so they're asked again. */
function keep(map: Map<string, Avatar>, asked: Set<string>, key: string, a: Avatar): void {
  map.delete(key);
  map.set(key, a);
  if (map.size <= MAX_PICTURES) return;
  for (const k of [...map.keys()].slice(0, Math.max(0, map.size - MAX_PICTURES))) {
    map.delete(k);
    asked.delete(k);
  }
}

class Avatars {
  private map = new SvelteMap<string, Avatar>();
  private tv = new SvelteMap<string, Avatar>();
  /** Plain, so asking during a render doesn't write state. */
  private asked = new CappedSet<string>(MAX_ASKED);
  private askedTv = new CappedSet<string>(MAX_ASKED);

  /** V113-21 The cyex.tv picture's URL, or `null`. */
  ofCyextv(userId: string | null | undefined): string | null {
    if (!userId) return null;
    if (!this.askedTv.has(userId)) {
      this.askedTv.add(userId);
      emotesIpc
        .cyextvAvatar(userId)
        .then((a) => a && keep(this.tv, this.askedTv, userId, a))
        .catch(() => {});
    }
    const a = this.tv.get(userId);
    return a ? (focus.still ? a.still : a.url) : null;
  }

  /** The 7TV picture's URL, or `null` to use Twitch's. */
  of(login: string | null | undefined): string | null {
    if (!login) return null;
    const key = login.toLowerCase();
    if (!this.asked.has(key)) {
      this.asked.add(key);
      emotesIpc
        .avatar(key)
        .then((a) => a && keep(this.map, this.asked, key, a))
        .catch(() => {});
    }
    const a = this.map.get(key);
    // V116-16 From the host picked for 7TV pictures.
    return a ? cdnUrl(focus.still ? a.still : a.url) : null;
  }
}

export const avatars = new Avatars();
