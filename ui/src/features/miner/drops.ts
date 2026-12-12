// V114-23 Text and filters for the Drops page, pure so they can be tested.

import type { DropsCampaign } from '../../ipc/bindings/DropsCampaign';
import { formatDate, formatNumber, formatTime } from '../../lib/format.ts';

export type Scope = 'mine' | 'all';

/** Unix seconds as "yyyy/mm/dd hh:mm" in the Time format; '' when unknown (0). */
export function endStamp(secs: number): string {
  if (!(secs > 0)) return '';
  const d = new Date(secs * 1000);
  return `${formatDate(d)} ${formatTime(d)}`;
}

/** "60 min", "1 h 30 min", "2 h"; subs-only drops (0 min) read "Subs". */
export function needText(minutes: number, subs = 0): string {
  if (minutes <= 0) return subs > 0 ? `${formatNumber(subs)} ${subs === 1 ? 'sub' : 'subs'}` : '';
  if (minutes < 60) return `${formatNumber(minutes)} min`;
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return m ? `${formatNumber(h)} h ${m} min` : `${formatNumber(h)} h`;
}

/** "34/60 min", numbers grouped with dots. */
export function progressText(minutes: number, required: number): string {
  return `${formatNumber(Math.min(minutes, required))}/${formatNumber(required)} min`;
}

/** Share of the bar, 0 to 100. */
export function dropPercent(minutes: number, required: number): number {
  if (required <= 0) return 0;
  return Math.min(100, Math.max(0, (minutes / required) * 100));
}

/** Where the campaign counts: "Any channel", or the allowed ones with how many more. */
export function channelsText(c: Pick<DropsCampaign, 'channels' | 'moreChannels'>): string {
  if (!c.channels.length) return 'Any channel';
  return c.moreChannels > 0 ? `${c.channels.join(', ')} +${formatNumber(c.moreChannels)}` : c.channels.join(', ');
}

/** The campaigns the filter keeps; the server already put your games first. */
export function inScope<T extends Pick<DropsCampaign, 'mine'>>(list: readonly T[], scope: Scope): T[] {
  return scope === 'all' ? [...list] : list.filter((c) => c.mine);
}

/** Only http(s) links open; anything else from Twitch's answer is dropped. */
export function safeLink(url: string | null | undefined): string | null {
  return url && /^https:\/\//i.test(url) ? url : null;
}
