// V118-84 Ready-made layouts for a tab with several channels, as the columns of tiles a tab
// already is (`Tab.columns`): what each looks like for n tiles, and which one a tab has now.
// Pure; `arrange.ts` applies them.

export type MultiLayout = 'grid' | 'main' | 'columns';

export const MULTI_LABELS: Record<MultiLayout, string> = {
  grid: 'Grid',
  main: 'One large',
  columns: 'One column each',
};

/** A column: its width share and its tiles, top to bottom. */
export interface Arranged {
  size: number;
  tiles: string[];
}

/** What of a tab's columns counts here. */
export type ColumnsLike = readonly { size: number; tiles: readonly { id: string }[] }[];

/** The large column's width next to one column of small ones. */
const MAIN_SIZE = 3;
/** The small ones under each other before they get a second column. */
const MAX_SMALL = 4;

/** The layouts to choose from; two channels side by side are a grid and a column each at once. */
export function offered(n: number): MultiLayout[] {
  if (n < 2) return [];
  return n === 2 ? ['main', 'columns'] : ['grid', 'main', 'columns'];
}

/** What several channels open as (`grid_columns` in crates/settings/src/schema/tabs/ops.rs). */
export function defaultLayout(n: number): MultiLayout {
  return n <= 3 ? 'columns' : 'grid';
}

/** Fills `count` columns row by row. */
function fill(ids: readonly string[], count: number): string[][] {
  const out: string[][] = Array.from({ length: count }, () => []);
  ids.forEach((id, i) => out[i % count].push(id));
  return out;
}

/** `ids` in this layout, read row by row; with `main` the first is the large one. */
export function plan(layout: MultiLayout, ids: readonly string[]): Arranged[] {
  const even = (count: number) => fill(ids, count).map((tiles) => ({ size: 1, tiles }));
  if (ids.length < 2 || layout === 'columns') return even(ids.length);
  if (layout === 'grid') return even(Math.ceil(Math.sqrt(ids.length)));
  const [first, ...rest] = ids;
  return [{ size: MAIN_SIZE, tiles: [first] }, ...fill(rest, Math.ceil(rest.length / MAX_SMALL)).map((tiles) => ({ size: 1, tiles }))];
}

/** The tab's tiles row by row, the order `plan` fills in: picking a layout twice, or going from
 *  one to another and back, leaves them where they were. */
export function readingOrder(columns: ColumnsLike): string[] {
  const rows = Math.max(0, ...columns.map((c) => c.tiles.length));
  return Array.from({ length: rows }, (_, r) => columns.flatMap((c) => (c.tiles[r] ? [c.tiles[r].id] : []))).flat();
}

/** `order` with `main` first. */
export function mainFirst(order: readonly string[], main: string | null): string[] {
  return main && order.includes(main) ? [main, ...order.filter((id) => id !== main)] : [...order];
}

/** The layout the tab has, dragged dividers and all; `null` for one made by hand (V119-14 always so
 *  for tiles in a `tree`). */
export function currentLayout(columns: ColumnsLike, tree?: unknown): MultiLayout | null {
  if (tree) return null;
  const order = readingOrder(columns);
  const large = columns.length > 1 && columns.slice(1).every((c) => columns[0].size > c.size * 1.25);
  const fits = (l: MultiLayout) => {
    const p = plan(l, order);
    return p.length === columns.length && p.every((c, i) => c.tiles.length === columns[i].tiles.length);
  };
  return offered(order.length).find((l) => (l !== 'main' || large) && fits(l)) ?? null;
}

/** The layout to keep when channels join the tab: one that was picked, not what tabs start with. */
export function keptLayout(columns: ColumnsLike, tree?: unknown): MultiLayout | null {
  const now = currentLayout(columns, tree);
  return now === defaultLayout(readingOrder(columns).length) ? null : now;
}

/** The tile to make large: the one with the sound, else the first unmuted stream, else the first. */
export function mainTile(heard: string | null, tiles: readonly { id: string; feed: string | null; show: { player: boolean }; muted: boolean }[]): string | null {
  const streams = tiles.filter((t) => !t.feed && t.show.player);
  return heard ?? (streams.find((t) => !t.muted) ?? streams[0] ?? tiles[0])?.id ?? null;
}

/** Channels to add to a tab: not there yet, each once. */
export function newcomers<T extends { id: string }>(channels: readonly T[], tiles: readonly { feed: string | null; channel: { id: string } }[]): T[] {
  const seen = new Set(tiles.filter((t) => !t.feed).map((t) => t.channel.id));
  return channels.filter((c) => !seen.has(c.id) && seen.add(c.id));
}
