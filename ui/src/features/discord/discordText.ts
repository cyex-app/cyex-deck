// V116-10 Settings words for Discord activity, and the never-share list.

import type { DiscordActivityState } from '../../ipc/bindings/DiscordActivityState';
import type { DiscordDetail } from '../../ipc/bindings/DiscordDetail';
import type { NeverShare } from '../../ipc/bindings/NeverShare';

/** Rust's cap (`cyex_settings::schema::discord_activity::MAX_NEVER`). */
export const MAX_NEVER = 200;

/** The two levels and what others see for each (the member list line; the profile card adds
 *  "cyex deck", the time and the Get cyex deck button). */
export const DETAILS: { value: DiscordDetail; label: string; preview: string }[] = [
  { value: 'generic', label: 'Just Twitch', preview: 'Others see “Watching Twitch”.' },
  { value: 'channel', label: 'The channel', preview: 'Others see “Watching xQc” and the channel’s picture.' },
];

/** The line beside the switch. */
export function linkLine(s: DiscordActivityState): string {
  if (!s.available) return '';
  if (s.paused) return 'Paused';
  if (s.link === 'connected') return 'Connected';
  if (s.link === 'notRunning') return 'Discord isn’t running';
  return '';
}

export function withNever(list: readonly NeverShare[], c: NeverShare): NeverShare[] {
  if (!c.id || list.some((x) => x.id === c.id)) return [...list];
  return [...list, { id: c.id, login: c.login.toLowerCase() }].slice(0, MAX_NEVER);
}

export const withoutNever = (list: readonly NeverShare[], id: string): NeverShare[] => list.filter((x) => x.id !== id);
