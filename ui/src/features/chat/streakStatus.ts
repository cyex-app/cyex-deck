// V114-06 The words of the Bits menu's watch streak section.

type Fmt = (n: number) => string;

interface Status {
  value: number;
  threshold: number;
  left: number;
  shareable: boolean;
  shared: boolean;
  state: string;
  expiresAt: string | null;
  earned: boolean | null;
}

/** "5 streams", "1 stream", "No streak yet". */
export function streakCount(value: number, fmt: Fmt = String): string {
  if (!(value > 0)) return 'No streak yet';
  return `${fmt(value)} ${value === 1 ? 'stream' : 'streams'}`;
}

/** "2 more streams to your 10-stream streak", "Ready to share", "Shared". */
export function streakProgress(s: Pick<Status, 'value' | 'threshold' | 'left' | 'shareable' | 'shared'>, fmt: Fmt = String): string {
  if (s.shareable) return 'Ready to share';
  if (s.shared) return 'Shared';
  if (!(s.left > 0) || !(s.threshold > 0)) return '';
  const more = `${fmt(s.left)} more ${s.left === 1 ? 'stream' : 'streams'}`;
  return `${more} to your ${fmt(s.threshold)}-stream streak`;
}

/** This stream's step, only when the app knows. */
export function streakEarned(s: Pick<Status, 'earned' | 'value'>): string {
  if (s.earned === true) return 'Earned this stream';
  if (s.earned === false) return s.value > 0 ? 'Not earned yet this stream' : '';
  return '';
}

/** A suspended streak: "Paused. Save it by 2026/12/12 10:00" (date and time from the caller). */
export function streakSuspended(s: Pick<Status, 'state' | 'expiresAt'>, when: (d: Date) => string): string {
  if (s.state !== 'SUSPENDED') return '';
  const d = s.expiresAt ? new Date(s.expiresAt) : null;
  return d && !Number.isNaN(d.getTime()) ? `Paused. Save it by ${when(d)}` : 'Paused';
}

interface Banner {
  /** The milestone the chat's banner would offer, waved off or not. */
  id: string | null;
  visible: boolean;
  held: boolean;
}

/** What the section offers for the banner: a button, a waiting note, or nothing. */
export function announceState(
  status: Pick<Status, 'shareable'> & { milestoneId: string | null },
  banner: Banner | undefined,
  waved: (id: string) => boolean,
): 'show' | 'waiting' | null {
  if (banner?.visible) return null;
  const ids = [banner?.id, status.shareable ? status.milestoneId : null].filter((id): id is string => !!id);
  if (ids.some(waved)) return 'show';
  // Not waved off, offered, and only the resub banner is in the way.
  return banner?.id && banner.held ? 'waiting' : null;
}
