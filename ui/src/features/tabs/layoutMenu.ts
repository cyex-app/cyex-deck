// V118-84 The Layout choices as menu rows, for the tab menu, the title bar's button (V119-37) and
// the bar for picked channels. Pure; `arrange.ts` applies a pick.

import type { ArtColumn, MenuItem } from '../../components/menuItems.ts';
import { type ColumnsLike, currentLayout, MULTI_LABELS, type MultiLayout, offered, plan } from './multiLayout.ts';

/** The drawing of a layout for `n` channels. */
export function drawing(l: MultiLayout, n: number): ArtColumn[] {
  return plan(l, Array.from({ length: n }, (_, i) => String(i))).map((c) => ({ size: c.size, rows: c.tiles.length }));
}

/** The layouts for `n` channels as menu rows with a drawing each, `on` filled. */
export function layoutRows(n: number, on: MultiLayout | null, pick: (l: MultiLayout) => void): MenuItem[] {
  return offered(n).map((l) => ({
    label: MULTI_LABELS[l],
    art: drawing(l, n),
    checked: l === on,
    run: () => pick(l),
  }));
}

/** The Layout submenu of a tab with `n` tiles; `null` with one. */
export function layoutMenu(tab: { columns: ColumnsLike; tree?: unknown }, n: number, pick: (l: MultiLayout) => void): MenuItem | null {
  if (n < 2) return null;
  return { label: 'Layout', icon: 'grid', items: layoutRows(n, currentLayout(tab.columns, tab.tree), pick) };
}
