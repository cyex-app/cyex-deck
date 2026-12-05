// V113-06 What hovering a channel name says: the stream's title and what's on while live,
// the last title, category and when it ended up offline. Pure, so it's tested.

import type { LastStream } from '../../ipc/bindings/LastStream';
import type { StreamInfo } from '../../ipc/bindings/StreamInfo';
import { ago, formatDate, formatNumber } from '../../lib/format.ts';
import { uptime } from '../player/time.ts';

export interface ChannelTipText {
  label: string;
  hint: string;
}

const WEEK_MS = 7 * 86_400_000;

/** "3 days ago" within a week, the date after that. */
export function lastLive(startedAt: string, now: number): string {
  const ms = Date.parse(startedAt);
  if (Number.isNaN(ms)) return '';
  return now - ms < WEEK_MS ? ago(ms, now, true) : formatDate(new Date(ms));
}

/** Offline: the last title, then when it was live and in what category. `last` undefined means
 *  not fetched yet, null that the channel never streamed. */
export function offlineTip(name: string, last: LastStream | null | undefined, now: number): ChannelTipText {
  if (!last) return { label: name, hint: last === undefined ? 'Offline' : 'Offline. No streams yet.' };
  const when = lastLive(last.startedAt, now);
  const parts = [when ? `Last live ${when}` : 'Offline', last.game];
  return { label: last.title.trim() || name, hint: parts.filter(Boolean).join(' · ') };
}

/** Live: the title, then "Live 1:02:03 · 1.200 watching · Game". */
export function liveTip(stream: StreamInfo, now: number): ChannelTipText {
  const up = uptime(stream.startedAt, now);
  const line = [`${stream.rerun ? 'Rerun' : 'Live'}${up ? ` ${up}` : ''}`, `${formatNumber(stream.viewers)} watching`, stream.game];
  return { label: stream.title || 'Live', hint: line.filter(Boolean).join(' · ') };
}
