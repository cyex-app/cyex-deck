// V114-11 The banned users panel's list: search over what's loaded, ban or timeout in words,
// and what live mod actions mean for it (an unban takes them off; a new ban or timeout means
// a fresh read).

import type { BannedUser } from '../../ipc/bindings/BannedUser';
import type { ModLine } from '../../ipc/bindings/ModLine';

/** Rust's words (`moderation::actions`). */
const LIFT = ['unbanned', 'lifted the timeout on'];
const ADD = ['banned', 'timed out'];

export function shownBans(list: BannedUser[], query: string): BannedUser[] {
  const q = query.trim().toLowerCase().replace(/^@/, '');
  if (!q) return list;
  return list.filter((b) => b.userLogin.includes(q) || b.userName.toLowerCase().includes(q) || b.reason.toLowerCase().includes(q));
}

/** A login-shaped search with no hit among what's loaded: worth asking Twitch for that one. */
export function lookupOf(list: BannedUser[], query: string): string | null {
  const q = query.trim().toLowerCase().replace(/^@/, '');
  if (!/^[a-z0-9_]{2,25}$/.test(q)) return null;
  return list.some((b) => b.userLogin === q) ? null : q;
}

/** What the live actions newer than `since` do: logins to take off, and whether to read again. */
export function banChanges(actions: ModLine[], since: number): { lifted: string[]; reload: boolean } {
  const lifted: string[] = [];
  let reload = false;
  for (const a of actions) {
    if (a.past || a.ts <= since || !a.target) continue;
    if (LIFT.includes(a.action)) lifted.push(a.target.login.toLowerCase());
    else if (ADD.includes(a.action)) reload = true;
  }
  return { lifted, reload };
}

/** Joins a further page in, a person once. */
export function mergeBans(list: BannedUser[], more: BannedUser[]): BannedUser[] {
  const seen = new Set(list.map((b) => b.userId));
  return [...list, ...more.filter((b) => !seen.has(b.userId))];
}
