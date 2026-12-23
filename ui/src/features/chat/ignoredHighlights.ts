// V118-30 The "Ignored highlights" list (`highlights.never` with `neverIds`): who is on it, and the
// settings patch that puts someone on or takes them off. Pure; `ignoreActions.ts` saves and says so.
// A name whose user id is known is that person only, as in Rust (`Rules::never`).

import type { Highlights } from '../../ipc/bindings/Highlights';

export type List = Pick<Highlights, 'never' | 'neverIds'>;

export interface Who {
  /** `null` when only the name is known (the viewer list). */
  id: string | null;
  login: string;
}

const same = (h: List, row: string, w: Who): boolean => {
  const id = h.neverIds[row];
  return id && w.id ? id === w.id : row === w.login.toLowerCase();
};

export const isIgnored = (h: List, w: Who): boolean => h.never.some((row) => same(h, row, w));

/** On the list; `null` when they are already, or it holds `max`. */
export function withIgnored(h: List, w: Who, max: number): List | null {
  const login = w.login.trim().replace(/^@/, '').toLowerCase();
  if (!login || h.never.length >= max || isIgnored(h, { ...w, login })) return null;
  // The name of someone else who had it before: that row is theirs, this one takes its place.
  const never = [...h.never.filter((row) => row !== login), login];
  const neverIds = { ...h.neverIds };
  delete neverIds[login];
  if (w.id) neverIds[login] = w.id;
  return { never, neverIds };
}

/** Off the list, whatever name they were added under. */
export function withoutIgnored(h: List, w: Who): List {
  const never = h.never.filter((row) => !same(h, row, w));
  return { never, neverIds: Object.fromEntries(Object.entries(h.neverIds).filter(([l]) => never.includes(l))) };
}
