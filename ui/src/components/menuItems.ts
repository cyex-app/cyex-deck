// V101-30 One structure for every menu in the app (right-click and ⋯ buttons):
// - Order: the main action, other actions, going somewhere, copy, then switches; your own
//   entries and plugins after a line. Separators split the groups.
// - Red only for what can't be undone (delete, ban, block), and last in its group.
// - `hint` is a shortcut or the value a submenu has now, never an explanation; those go in
//   `note`, shown as a tooltip.
// - Action menus give every item an icon. Pick lists (sort, account, quality) and the text
//   menu (cut, copy, paste) have none; checks show what's picked.
// - Labels: a verb first where there is one, sentence case, no full stop.
// - A menu from a button opens under it; a right-click menu opens at the pointer.

import type { Lock } from '../lib/gate';
import type { IconName } from './icons';

/** V118-84 A column of a drawn tab layout: its width share and how many tiles it holds. */
export interface ArtColumn {
  size: number;
  rows: number;
}

export interface MenuItem {
  /** V110-U69 A stable name for the layout registry (menus/); the menu itself never reads it. */
  id?: string;
  label: string;
  icon?: IconName;
  /** A color dot instead of an icon, e.g. a tab group's color. */
  swatch?: string;
  /** A picture instead of an icon, e.g. an account. */
  avatar?: string;
  /** V118-84 A small drawing instead of an icon: a tab layout's columns. The picked row is filled. */
  art?: ArtColumn[];
  /** A shortcut, or the value a submenu has now. */
  hint?: string;
  /** V107-R1 A small dim word right after the label, e.g. "default" on an account. */
  tag?: string;
  /** A short explanation, shown on hover. */
  note?: string;
  /** V115-03 An explanation behind a small info icon at the end of the row, shown as a tip on hover
   * or keyboard focus of the row (always, whatever the tooltips setting says). For a sentence that
   * is part of what the row means; a hint on a row squeezes its label. */
  info?: string;
  checked?: boolean;
  /** V112-31 A checkbox row that keeps the menu open: picking runs it and flips its tick, so
   * several can be set in a row. Drawn as a box on the left. */
  stay?: boolean;
  danger?: boolean;
  /** A warning sign at the end, e.g. an account that needs signing in again. */
  warn?: boolean;
  disabled?: boolean;
  /** V102-20 Greyed out with the sign-in flag; picking it goes to that sign-in. */
  lock?: Lock | null;
  /** V111-47 With lock: the account that lacks the sign-in (the default one if left out). */
  lockAccount?: string | null;
  /** With `lock`: what picking it does instead of going to Settings, e.g. the sign-in choice. */
  unlock?: () => void;
  run?: () => void;
  /** V107-P5 Asks once more before `run`: the first pick keeps the menu open and shows this
   * (e.g. "Click to delete") over the item; a second pick within 3 s runs it. */
  confirm?: string;
  /** Opens a second list in place of this one. */
  items?: MenuEntry[];
  /** V107 A small text field instead of a button (`label` names it for screen readers). */
  field?: MenuField;
}

/** V107 A typed value in a menu, e.g. a custom pin length. */
export interface MenuField {
  placeholder: string;
  /** Enter hands it the text: `null` closes the menu, a message keeps it open and shows it. */
  submit: (text: string) => string | null;
}

export type MenuEntry = MenuItem | 'separator';

/** Drops separators at either end and doubled ones, left by parts that didn't show. */
export function tidy(list: MenuEntry[]): MenuEntry[] {
  const out: MenuEntry[] = [];
  for (const e of list) {
    if (e === 'separator' && (out.length === 0 || out.at(-1) === 'separator')) continue;
    out.push(e);
  }
  if (out.at(-1) === 'separator') out.pop();
  return out;
}

const MAX_HINT = 14;

/** Where a list breaks the rules above; empty when it doesn't. For tests. */
export function menuProblems(list: MenuEntry[]): string[] {
  const problems: string[] = [];
  const items = list.filter((e): e is MenuItem => e !== 'separator');
  const pictured = items.filter((e) => e.icon || e.swatch || e.avatar || e.art).length;
  if (pictured && pictured !== items.length) problems.push('icons on some items only');
  list.forEach((e, i) => {
    if (e === 'separator') {
      if (i === 0 || i === list.length - 1 || list[i - 1] === 'separator') problems.push(`stray separator at ${i}`);
      return;
    }
    if (!/^[A-Z0-9#@]/.test(e.label) || e.label.endsWith('.')) problems.push(`label "${e.label}"`);
    if (e.hint && e.hint.length > MAX_HINT) problems.push(`hint "${e.hint}" explains; use note`);
    const next = list[i + 1];
    if (e.danger && next && next !== 'separator' && !next.danger) problems.push(`"${e.label}" isn't last in its group`);
    if (e.items) problems.push(...menuProblems(e.items).map((p) => `${e.label} › ${p}`));
  });
  return problems;
}
