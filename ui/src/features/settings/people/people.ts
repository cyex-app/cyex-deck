// V118-32 The lists of people in Settings → Ignores: what a row needs, the search, and how a block
// made elsewhere lands in the open list. Pure.

import type { BlockChange } from '../../../ipc/bindings/BlockChange';
import type { BlockedUser } from '../../../ipc/bindings/BlockedUser';

export interface Person {
  key: string;
  /** `null` when only the name is known. */
  id: string | null;
  login: string;
  /** Display name; may be empty. */
  name: string;
  hint?: string;
}

/** The search shows from this many people on. */
export const SEARCH_FROM = 10;

const fold = (s: string) => s.normalize('NFKC').toLowerCase();

/** By login or display name, any script. */
export function findPeople(list: readonly Person[], query: string): readonly Person[] {
  const q = fold(query.trim().replace(/^@/, ''));
  return q ? list.filter((p) => fold(p.login).includes(q) || fold(p.name).includes(q)) : list;
}

/** The list after someone was blocked (on top, once) or unblocked; another account's changes nothing. */
export function afterChange(list: BlockedUser[], account: string, c: BlockChange): BlockedUser[] {
  if (c.account !== account) return list;
  const rest = list.filter((u) => u.id !== c.user.id);
  return c.blocked ? [c.user, ...rest] : rest;
}
