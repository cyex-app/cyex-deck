// V118-84 Applies a ready-made layout to a tab and adds several channels to one at once.
// Every tile keeps its id, so players keep playing (F13).

import { tick } from 'svelte';

import type { MenuItem } from '../../components/menuItems';
import type { Tab } from '../../ipc/bindings/Tab';
import type { TabChannel } from '../../ipc/bindings/TabChannel';
import type { TileShow } from '../../ipc/bindings/TileShow';
import { heardTile } from './audioFocus';
import { audioFocus } from './audioFocus.svelte';
import { layoutMenu } from './layoutMenu';
import { keptLayout, mainFirst, mainTile, type MultiLayout, newcomers, plan, readingOrder } from './multiLayout';
import { streamIds, tabs, tiles } from './tabs.svelte';
import { gliding } from './tileGlide';

/** The tile of the tab that has the sound, if one has. */
const heardIn = (tab: Tab, players = streamIds(tab)) => heardTile(audioFocus.input(tab.id, players, tabs.liveStreamIds(tab)));

/** Puts the tab's tiles in `layout`. `main` is the large one, else the tile with the sound. `glide`:
 *  they move there (`tileGlide.ts`); not when channels just joined, they'd come in and move at once. */
export async function arrange(tab: Tab, layout: MultiLayout, main?: string, glide = false): Promise<void> {
  const heard = heardIn(tab);
  let order = readingOrder(tab.columns);
  if (layout === 'main') order = mainFirst(order, main ?? mainTile(heard, tiles(tab)));
  const columns = plan(layout, order);
  // Nobody picked who has the sound: it goes by place, and moving tiles must not move it.
  const streams = new Set(streamIds(tab));
  const after = columns.flatMap((c) => c.tiles).filter((id) => streams.has(id));
  if (heard && heardIn(tab, after) !== heard) audioFocus.claim(tab.id, heard);
  const mine = {};
  if (glide) gliding.set(tab.id, mine);
  await tabs.apply({ op: 'arrange', tab: tab.id, columns });
  await tick();
  if (gliding.get(tab.id) === mine) gliding.delete(tab.id);
}

/** Puts the layout picked for the tab back once channels joined it, with the same large one. */
export function keeper(tab: Tab): () => Promise<void> {
  const kept = keptLayout(tab.columns, tab.tree);
  const large = readingOrder(tab.columns)[0];
  return async () => {
    const now = tabs.tab(tab.id);
    if (now && kept) await arrange(now, kept, large);
  };
}

/** Adds channels to an open tab, in `layout` or the one picked for it before. False when none went in. */
export async function addChannels(tab: Tab, channels: TabChannel[], show: TileShow, account: string | null, layout: MultiLayout | null = null): Promise<boolean> {
  const before = tiles(tab).length;
  const keep = keeper(tab);
  let rest = newcomers(channels, tiles(tab));
  // `addInto` brings them in muted: in a tab without a stream the first one has the sound.
  if (show.player && !streamIds(tab).length && rest.length) {
    if (!(await tabs.apply({ op: 'add', channel: rest[0], show, account, alias: null, into: tab.id }))) return false;
    rest = rest.slice(1);
  }
  if (rest.length) await tabs.apply({ op: 'addInto', tab: tab.id, channels: rest, show, account });
  const now = tabs.tab(tab.id);
  if (!now || tiles(now).length === before) return false;
  if (layout) await arrange(now, layout);
  else await keep();
  return true;
}

/** The tab menu's Layout rows, and the title bar's Layout button (V119-37); `null` with one channel. */
export function layoutEntry(tab: Tab): MenuItem | null {
  return layoutMenu(tab, tiles(tab).length, (l) => void arrange(tab, l, undefined, true));
}
