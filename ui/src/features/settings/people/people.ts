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

/** V118-33 This many show before "Show all". */
export const FIRST = 5;

/** More rows than this scroll in a box of their own. */
export const BOX_FROM = 8;

const LATIN = /^[\p{Script=Latin}\p{N}\p{P}\p{Zs}]+$/u;
const BY_NAME = new Intl.Collator('en', { sensitivity: 'base', numeric: true });

/** V118-33 A to Z by the name shown (`shownAs`), any letter case; a name in another script goes by its
 *  login. Equal names by login, then key, so the order never flickers. */
export function sortPeople(list: readonly Person[], shownAs: (p: Person) => string): Person[] {
  return list
    .map((p) => {
      const name = shownAs(p);
      return { p, by: p.login && !LATIN.test(name) ? p.login : name };
    })
    .sort((a, b) => BY_NAME.compare(a.by, b.by) || BY_NAME.compare(a.p.login, b.p.login) || (a.p.key < b.p.key ? -1 : 1))
    .map((x) => x.p);
}

/** V118-33 The rows to show: what the search finds among everyone, else all of them once expanded,
 *  else the first few. */
export function rowsOf(sorted: readonly Person[], query: string, open: boolean): readonly Person[] {
  if (query.trim()) return findPeople(sorted, query);
  return open ? sorted : sorted.slice(0, FIRST);
}

/** The search shows from this many people on. */
export const SEARCH_FROM = 10;

const fold = (s: string) => s.normalize('NFKC').toLowerCase();

/** By login or display name, any script. */
export function findPeople(list: readonly Person[], query: string): readonly Person[] {
  const q = fold(query.trim().replace(/^@/, ''));
  return q ? list.filter((p) => fold(p.login).includes(q) || fold(p.name).includes(q)) : list;
}

/** The list after someone was blocked (once) or unblocked; another account's changes nothing. */
export function afterChange(list: BlockedUser[], account: string, c: BlockChange): BlockedUser[] {
  if (c.account !== account) return list;
  const rest = list.filter((u) => u.id !== c.user.id);
  return c.blocked ? [c.user, ...rest] : rest;
}
