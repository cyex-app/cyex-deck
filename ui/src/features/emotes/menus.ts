// 1.40 Emote menu data per chat and account, shared by the menu and `:` completion.
// Reused for a minute; Rust caches the slow parts longer.

import type { EmoteMenu } from '../../ipc/bindings/EmoteMenu';
import { emotesIpc } from '../../ipc/emotes';
import { dropStale, setCapped, useCapped } from '../../lib/capped';
import { Burst, dropByLogin } from './menuCache';

const FRESH_MS = 60_000;
/** L1 Menus kept at most; each holds every emote of a channel and account. */
const MAX_MENUS = 12;

const cache = new Map<string, { at: number; menu: Promise<EmoteMenu> }>();

/** V106-31/32 After a 7TV edit: the next open asks again. */
export function forgetEmoteMenu(_login?: string): void {
  cache.clear();
}

let listening = false;
let watching = false;
const stale = new Set<(login: string) => void>();

/** V113-33 Asked for a channel's emote list when it changes live (`''`: every chat). Bursts count
 * as one. Returns the way out. */
export function onMenuStale(cb: (login: string) => void): () => void {
  watchLive();
  stale.add(cb);
  return () => void stale.delete(cb);
}

function watchLive(): void {
  if (watching) return;
  watching = true;
  const burst = new Burst(400, (logins) => {
    for (const login of logins) {
      dropByLogin(cache, login);
      for (const cb of [...stale]) cb(login);
    }
  });
  const fail = () => (watching = false);
  void emotesIpc.onChanged((login) => burst.push(login)).catch(fail);
  // A channel finishing a (re)load brings its sets too.
  void emotesIpc.onLoaded((login) => burst.push(login)).catch(fail);
}

/** V108-C35 The account's Twitch emotes changed: its menus are asked again. */
function follow(): void {
  if (listening) return;
  listening = true;
  void emotesIpc
    .onMineChanged((account) => {
      for (const key of [...cache.keys()]) if (key.endsWith(`|${account}`)) cache.delete(key);
    })
    .catch(() => (listening = false));
}

export function emoteMenu(login: string, account: string | null): Promise<EmoteMenu> {
  follow();
  const key = `${login}|${account ?? ''}`;
  const now = Date.now();
  // L1 Expired ones go, so a channel opened once doesn't keep its menu all run.
  dropStale(cache, (e) => now - e.at >= FRESH_MS);
  const hit = useCapped(cache, key);
  if (hit) return hit.menu;
  const menu = emotesIpc.menu(login, account);
  setCapped(cache, key, { at: now, menu }, MAX_MENUS);
  menu.catch(() => cache.get(key)?.menu === menu && cache.delete(key));
  return menu;
}
