// V113-17 Why a stream playlist failed, from what hls.js kept of the reply: an XMLHttpRequest
// (whole segments), or with low latency (progressive, fetch loader) a Response whose body is never
// read. Rust puts usher's reason in a header too (app/src/player/protocol.rs), so both work.

export const REASON_HEADER = 'X-Cyex-Reason';

/** usher's reason, or '' when the reply has none. */
export function failReason(details: unknown): string {
  if (!details || typeof details !== 'object') return '';
  const headers = (details as { headers?: { get?: (k: string) => string | null } }).headers;
  if (typeof headers?.get === 'function') return headers.get(REASON_HEADER) ?? '';
  try {
    const text = (details as { responseText?: unknown }).responseText;
    return typeof text === 'string' ? text : '';
  } catch {
    // responseText throws for replies that aren't text.
    return '';
  }
}

export type NetworkFailure = 'offline' | 'geo' | 'subs' | 'network';

/** A fatal network error of the stream: usher's offline 404 says `content_geoblocked_or_offline`;
 *  a geo block is `content_geoblocked` alone. A VOD's 404 is gone, its 403 is for subs. */
export function networkFailure(code: number, reason: string, live: boolean): NetworkFailure {
  if (code === 404 && (reason.includes('Can not find channel') || reason.includes('_or_offline') || !live)) return 'offline';
  if (/geoblocked(?!_or_offline)/.test(reason)) return 'geo';
  if (code === 403 && !live) return 'subs';
  return 'network';
}
