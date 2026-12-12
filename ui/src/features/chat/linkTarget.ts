// V114-42 Where a link in chat really leads, for the setting "Show where short links lead".
// Pure parts: which answer counts, and the text it is shown as.

import { hostOf } from '../../lib/host.ts';

/** Longest text a revealed link takes; the rest is cut. */
export const TARGET_MAX = 90;

/** The final address when it lands on another host than the link, else null. */
export function movedTo(url: string, finalUrl: string | null | undefined): string | null {
  if (!finalUrl) return null;
  const from = hostOf(url);
  const to = hostOf(finalUrl);
  return from && to && from !== to ? finalUrl : null;
}

/** The address as link text: no scheme, no `www.`, no lone trailing slash, cut when long. */
export function targetText(finalUrl: string): string {
  const text = finalUrl.replace(/^https?:\/\/(www\.)?/i, '').replace(/^([^/?#]*)\/$/, '$1');
  return text.length > TARGET_MAX ? `${text.slice(0, TARGET_MAX - 1)}…` : text;
}
