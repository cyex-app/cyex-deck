// V116-T1..T8 Dashboard › Community › Teams: which blocks and actions show, from what the source
// can do (`view.can`). An action the source can't do is not shown at all: no dead buttons. Pure, so it's tested.

import type { DashMyTeam } from '../../ipc/bindings/DashMyTeam';
import type { DashTeamAction } from '../../ipc/bindings/DashTeamAction';
import type { DashTeamInvite } from '../../ipc/bindings/DashTeamInvite';
import type { DashTeams } from '../../ipc/bindings/DashTeams';
import { formatCount, formatDate } from '../../lib/format.ts';

export const DISPLAY_MAX = 40;
export const ABOUT_MAX = 2000;
export const NAME_MAX = 25;

/** What shows, block by block. */
export interface Shown {
  invites: boolean;
  /** Accept and Decline on an invite. */
  accept: boolean;
  decline: boolean;
  /** Per team you are on. */
  primary: boolean;
  stats: boolean;
  leave: boolean;
  /** The "Teams you own" block, and its tools. */
  owned: boolean;
  remove: boolean;
  invite: boolean;
  cancel: boolean;
  edit: boolean;
  /** The form; without it the note. */
  create: boolean;
}

export function shown(v: Pick<DashTeams, 'can' | 'invites' | 'teams'>): Shown {
  const can = (a: DashTeamAction) => v.can.includes(a);
  return {
    invites: v.invites.length > 0,
    accept: can('accept'),
    decline: can('decline'),
    primary: can('primary'),
    stats: can('stats'),
    leave: can('leave'),
    owned: v.teams.some((t) => t.owned),
    remove: can('remove'),
    invite: can('invite'),
    cancel: can('cancel'),
    edit: can('edit'),
    create: can('create'),
  };
}

/** Owners can't leave their own team; the rest can when the source can. */
export const canLeave = (s: Shown, t: DashMyTeam) => s.leave && !t.owned;

/** "Make primary" only on the ones that aren't. */
export const canMakePrimary = (s: Shown, t: DashMyTeam) => s.primary && !t.primary;

/** An invite's time line: "Sent 2026/12/14 · Ends 2026/12/20", or that it ended; `ends` alone for the part that turns red. */
export function inviteWhen(i: DashTeamInvite, now = Date.now()): { text: string; ends: string; expired: boolean } {
  const at = i.expiresAt ? Date.parse(i.expiresAt) : NaN;
  const expired = Number.isFinite(at) && at < now;
  const ends = Number.isFinite(at) ? `${expired ? 'Ended' : 'Ends'} ${formatDate(new Date(at))}` : '';
  const parts: string[] = [];
  if (i.sentAt) parts.push(`Sent ${formatDate(new Date(i.sentAt))}`);
  if (ends) parts.push(ends);
  return { text: parts.join(' · '), ends, expired };
}

/** "200 members", "1 member", or nothing when the source doesn't say. */
export const membersText = (n: number | null) => (n === null ? '' : formatCount(n, 'member'));

/** The first letter or two for a team without a logo. */
export function initials(name: string): string {
  const words = name.trim().split(/[\s_]+/u).filter(Boolean);
  const first = (w: string) => Array.from(w)[0] ?? '';
  return (words.length > 1 ? first(words[0]) + first(words[1]) : first(words[0] ?? '')).toUpperCase() || '?';
}

/** A new team's link name, as typed: lower case, spaces to `_`, the rest dropped. */
export function cleanName(text: string): string {
  return text
    .toLowerCase()
    .replace(/\s+/g, '_')
    .replace(/[^a-z0-9_]/g, '')
    .slice(0, NAME_MAX);
}

/** Why the fields can't be saved, or null. Same rules as the app's (`teams::Edit::problem`). */
export function formProblem(displayName: string, about: string, name?: string): string | null {
  if (name !== undefined) {
    const n = name.trim();
    if (n.length < 3 || n.length > NAME_MAX) return `The link name is 3 to ${NAME_MAX} characters.`;
    if (!/^[a-z0-9_]+$/.test(n)) return 'The link name takes a to z, 0 to 9 and _.';
  }
  const d = Array.from(displayName.trim()).length;
  if (!d) return 'Give it a name.';
  if (d > DISPLAY_MAX) return `The name can have up to ${DISPLAY_MAX} characters.`;
  if (Array.from(about).length > ABOUT_MAX) return 'About can have up to 2.000 characters.';
  return null;
}

/** V116-T One row per id: a keyed list throws on a repeated key, so a doubled id from the source is dropped here. */
export function byId<T>(list: readonly T[], id: (x: T) => string): T[] {
  const seen = new Set<string>();
  return list.filter((x) => !seen.has(id(x)) && !!seen.add(id(x)));
}
