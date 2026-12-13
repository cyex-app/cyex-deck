// V115-ST20/ST21 How a channel shows in Stats: `showName(login, displayName)`, keyed by its user
// id underneath. Never the bare id: a channel Rust has no name for is looked up for display
// (lookup.ts), and says "Unknown channel" when that finds nothing.

import { showName } from '../../lib/names.ts';
import { type Found, isUserId } from './lookup.ts';

export const UNKNOWN = 'Unknown channel';

/** `showName`, with a missing login showing the display name alone. */
const shown = (login: string, name: string): string => (login ? showName(login, name) : name);

export interface ChannelLike {
  key: string;
  /** Empty when Rust doesn't know it. */
  login: string;
  name: string;
  avatar?: string | null;
}

/** It is an id the lookup can answer, and Rust knows no name for it, or (V115-ST27) a picture is
 *  shown and Rust has none for it or the one it has didn't load (`broken`): a channel known only
 *  from chat, or a picture URL that changed since it was kept. */
export function needsLookup(c: ChannelLike, picture = false, broken: (url: string) => boolean = () => false): boolean {
  if (!isUserId(c.key)) return false;
  if (!c.login && !c.name) return true;
  return picture && (!c.avatar || broken(c.avatar));
}

/** The name to show. `found`: the lookup's answer, `undefined` while it is asked (''), `null`
 *  when it found nothing. */
export function channelLabel(c: ChannelLike, found?: Found | null): string {
  if (c.login || c.name) return shown(c.login, c.name);
  if (c.key.startsWith('@')) return c.key.slice(1);
  if (found) return shown(found.login, found.name) || UNKNOWN;
  if (found === undefined && isUserId(c.key)) return '';
  return UNKNOWN;
}

/** The kept picture, else the lookup's; one that failed to load is skipped (V115-ST27). */
export function channelAvatar(c: ChannelLike, found?: Found | null, broken: (url: string) => boolean = () => false): string | null {
  if (c.avatar && !broken(c.avatar)) return c.avatar;
  const f = found?.avatar;
  return f && !broken(f) ? f : null;
}

/** The login a channel opens with, as far as anything knows it. */
export function channelLogin(c: ChannelLike, found?: Found | null): string {
  return c.login || (c.key.startsWith('@') ? c.key.slice(1) : '') || found?.login || '';
}
