// V114-22 Custom Power-ups: the form's fields, what Twitch accepts, and the facts line.
// Pure, so it runs under the UI tests.

import type { DashPowerUp } from '../../ipc/bindings/DashPowerUp';
import type { DashPowerUpEdit } from '../../ipc/bindings/DashPowerUpEdit';
import { formatNumber, formatSecs } from '../../lib/format.ts';

export const TITLE_MAX = 45;
export const PROMPT_MAX = 200;
export const BITS_MIN = 10;
export const BITS_MAX = 10_000;
/** Twitch lets a channel keep this many, on or off. */
export const MAX_POWER_UPS = 50;

/** The scopes: reading works with the Bits one every sign-in has; changes need this one. */
export const MANAGE_SCOPE = 'channel:manage:power_ups';

export const COLORS = ['#145AFF', '#9147FF', '#00C8AF', '#2DB547', '#F5A623', '#E91916', '#FF6905', '#5C16C5'];

export const blank = (): DashPowerUpEdit => ({
  title: '',
  prompt: '',
  bits: 100,
  color: COLORS[0],
  enabled: true,
  inputRequired: false,
  maxPerStream: null,
  maxPerUser: null,
  cooldownSeconds: null,
});

export const toEdit = (p: DashPowerUp): DashPowerUpEdit => ({
  title: p.title,
  prompt: p.prompt,
  bits: p.bits,
  color: p.color,
  enabled: p.enabled,
  inputRequired: p.inputRequired,
  maxPerStream: p.maxPerStream,
  maxPerUser: p.maxPerUser,
  cooldownSeconds: p.cooldownSeconds,
});

export function sameEdit(a: DashPowerUpEdit, b: DashPowerUpEdit): boolean {
  return (
    a.title.trim() === b.title.trim() &&
    a.prompt.trim() === b.prompt.trim() &&
    a.bits === b.bits &&
    a.color.toLowerCase() === b.color.toLowerCase() &&
    a.enabled === b.enabled &&
    a.inputRequired === b.inputRequired &&
    a.maxPerStream === b.maxPerStream &&
    a.maxPerUser === b.maxPerUser &&
    a.cooldownSeconds === b.cooldownSeconds
  );
}

/** The first thing Twitch would refuse, as a short line; null when the fields look fine.
 *  Rust checks the same before it sends (`helix/power_ups.rs`). */
export function problem(e: DashPowerUpEdit): string | null {
  const name = [...e.title.trim()].length;
  if (!name) return 'Give it a name.';
  if (name > TITLE_MAX) return `The name can have up to ${TITLE_MAX} characters.`;
  if (!Number.isInteger(e.bits) || e.bits < BITS_MIN || e.bits > BITS_MAX) return `Bits: ${BITS_MIN} to ${formatNumber(BITS_MAX)}.`;
  if ([...e.prompt.trim()].length > PROMPT_MAX) return `The description can have up to ${PROMPT_MAX} characters.`;
  if (e.maxPerStream === 0 || e.maxPerUser === 0) return 'A limit is 1 or more.';
  if (e.cooldownSeconds !== null && (e.cooldownSeconds < 1 || e.cooldownSeconds > 604_800)) return 'The cooldown is 1 second to 7 days.';
  return null;
}

/** The small print under a row: what's switched on besides the price. */
export function facts(p: DashPowerUp): string[] {
  const out: string[] = [];
  if (p.paused) out.push('Paused');
  if (!p.inStock) out.push('Sold out');
  if (p.inputRequired) out.push('Viewer types a message');
  if (p.maxPerStream !== null) out.push(`${formatNumber(p.maxPerStream)} per stream`);
  if (p.maxPerUser !== null) out.push(`${formatNumber(p.maxPerUser)} per viewer`);
  if (p.cooldownSeconds !== null) out.push(`${formatSecs(p.cooldownSeconds)} cooldown`);
  if (p.redeemed) out.push(`${formatNumber(p.redeemed)} used this stream`);
  return out;
}
