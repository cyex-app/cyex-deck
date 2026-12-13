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

/** Rust knows no name for it, and it is an id the lookup can answer. */
export const needsLookup = (c: ChannelLike): boolean => !c.login && !c.name && isUserId(c.key);

/** The name to show. `found`: the lookup's answer, `undefined` while it is asked (''), `null`
 *  when it found nothing. */
export function channelLabel(c: ChannelLike, found?: Found | null): string {
  if (c.login || c.name) return shown(c.login, c.name);
  if (c.key.startsWith('@')) return c.key.slice(1);
  if (found) return shown(found.login, found.name) || UNKNOWN;
  if (found === undefined && isUserId(c.key)) return '';
  return UNKNOWN;
}

export function channelAvatar(c: ChannelLike, found?: Found | null): string | null {
  return c.avatar || found?.avatar || null;
}

/** The login a channel opens with, as far as anything knows it. */
export function channelLogin(c: ChannelLike, found?: Found | null): string {
  return c.login || (c.key.startsWith('@') ? c.key.slice(1) : '') || found?.login || '';
}
