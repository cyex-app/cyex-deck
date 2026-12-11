// V107-R31 The blocked terms panel's list: search, sort, the add check (as Twitch takes
// them: 2 to 500 characters), and which mod actions mean the list changed.

import type { BlockedTerm } from '../../ipc/bindings/BlockedTerm';
import type { ModLine } from '../../ipc/bindings/ModLine';
import { byText, NAME, sortRows, TIME, type Sort } from '../../lib/sort.ts';

/** V107-Mr Time or A–Z, either way round; newest first to start. */
export const TERM_SORTS = [TIME, NAME];
export type TermSort = Sort<'time' | 'name'>;
export const TERM_SORT: TermSort = { key: 'time', desc: true };

export function shownTerms(list: BlockedTerm[], query: string, sort: TermSort): BlockedTerm[] {
  const q = query.trim().toLowerCase();
  const hit = q ? list.filter((t) => t.text.toLowerCase().includes(q)) : list;
  const name = (a: BlockedTerm, b: BlockedTerm) => byText(a.text, b.text);
  return sortRows(hit, sort, { time: (a, b) => a.createdAt.localeCompare(b.createdAt), name }, name);
}

/** Why `text` can't be added, or `null`. */
export function termProblem(text: string, list: BlockedTerm[]): string | null {
  const t = text.trim();
  const n = [...t].length;
  if (n < 2) return 'A term needs at least 2 characters.';
  if (n > 500) return 'A term can have up to 500 characters.';
  if (list.some((b) => b.text.toLowerCase() === t.toLowerCase())) return 'That term is blocked already.';
  return null;
}

/** A typed or pasted phrase on one line: runs of spaces and newlines become one space. */
export const oneLine = (text: string): string => text.replace(/\s+/g, ' ');

/** Rust's words for a blocked term added or removed (`moderation::actions`, V107-R44). */
const TERM_WORDS = ['added the blocked term', 'removed the blocked term'];

/** A live mod action that changed the blocked terms (`channel.moderate`). V107-N3a It
 *  matched the old words ("blocked"), so the list never followed other mods' changes. */
export const changesTerms = (l: ModLine): boolean => !l.past && TERM_WORDS.includes(l.action);
