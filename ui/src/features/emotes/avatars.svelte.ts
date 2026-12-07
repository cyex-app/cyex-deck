// C23 Animated 7TV profile pictures, by login. V113-21 cyex.tv's, by Twitch user id. Each asked
// for once per run; the still frame shows while the window isn't focused (E2).

import { SvelteMap } from 'svelte/reactivity';

import type { Avatar } from '../../ipc/bindings/Avatar';
import { emotesIpc } from '../../ipc/emotes';
import { focus } from '../../lib/focus.svelte';

class Avatars {
  private map = new SvelteMap<string, Avatar>();
  private tv = new SvelteMap<string, Avatar>();
  /** Plain, so asking during a render doesn't write state. */
  private asked = new Set<string>();
  private askedTv = new Set<string>();

  /** V113-21 The cyex.tv picture's URL, or `null`. */
  ofCyextv(userId: string | null | undefined): string | null {
    if (!userId) return null;
    if (!this.askedTv.has(userId)) {
      this.askedTv.add(userId);
      emotesIpc
        .cyextvAvatar(userId)
        .then((a) => a && this.tv.set(userId, a))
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
        .then((a) => a && this.map.set(key, a))
        .catch(() => {});
    }
    const a = this.map.get(key);
    return a ? (focus.still ? a.still : a.url) : null;
  }
}

export const avatars = new Avatars();
