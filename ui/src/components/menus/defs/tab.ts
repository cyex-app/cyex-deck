// V110-U66 Right-click a tab. With several tabs selected it acts on all of them, and the
// labels that count say how many.

import type { MenuEntry } from '../../menuItems.ts';
import { group, item, type ItemDef, type MenuDef, SEP } from '../types.ts';
import { noop, row, type Who } from './make.ts';
import { type Act, type LayoutPart, sampleLayout, type ShowRow, type Switch } from './parts.ts';

export interface TabCtx {
  /** Edit (a channel tab) or Rename (a feed tab); `null` for several tabs or a tab with several tiles (feed). */
  edit: (Act & { label: string; hint?: string }) | null;
  add: Act | null;
  /** V118-84 The Layout submenu, with two channels or more. */
  arrange: MenuEntry | null;
  /** V113-15 The tab's stream is in a Stream Together session with channels not in the tab. */
  together: Act | null;
  /** Pop out tab / Bring back. */
  popOut: (Act & { popped: boolean }) | null;
  /** The tab plays out of sight: stop it. */
  held: Act | null;
  /** Mute stream / Unmute stream. */
  muteStream: (Act & { muted: boolean }) | null;
  /** Mute alerts / Unmute alerts for the tabs' channels (a ready entry). */
  alerts: MenuEntry | null;
  hideChat: ShowRow | null;
  hideStream: ShowRow | null;
  layout: LayoutPart | null;
  /** V119-13 Hide bars / Show bars: every stream and chat bar of the tab. */
  bars: (Act & { folded: boolean }) | null;
  look: MenuEntry | null;
  mineFirst: MenuEntry | null;
  /** V115-ST16 The channel's page in Stats, while stats are on. */
  stats: Act | null;
  /** V116-10 The channel is on the never-share list, while Discord activity is on. */
  discord: (Act & { never: boolean }) | null;
  /** The Group submenu, labelled for one tab or several. */
  group: MenuEntry;
  /** V114-31 Pin tab / Unpin tab (all the selected tabs are pinned). */
  pin: (Act & { pinned: boolean; label: string }) | null;
  /** V114-32 The Colour submenu. */
  colour: MenuEntry | null;
  onlyLive: Switch;
  lock: Switch;
  /** "Close" or "Close 3 tabs". */
  closeLabel: string;
  close: Act;
  /** How many other tabs there are, and how many come after this one: nothing to close greys the row out. */
  others: number;
  after: number;
  closeOthers: Act;
  closeAfter: Act;
  reopen: { can: boolean; hint?: string; run(): void };
  /** Palette only. */
  copyLink: Act | null;
  theatre: (Act & { hint?: string }) | null;
}

export const switchRow = (id: string, name: string, icon: 'filter' | 'lock', pick: (c: TabCtx) => Switch): ItemDef<TabCtx> =>
  row(id, name, icon, (c) => {
    const s = pick(c);
    return { label: name, icon, hint: s.hint, checked: s.on, run: s.run };
  });

export const TAB_DEF: MenuDef<TabCtx> = {
  id: 'tabs.tab',
  label: 'Tabs',
  where: 'Right-click a tab',
  items: [
    row('edit', 'Edit', 'pencil', (c) => (c.edit ? { label: c.edit.label, icon: 'pencil', hint: c.edit.hint, run: c.edit.run } : null), { renamable: false }),
    row('add', 'Add a channel here', 'columns', (c) => (c.add ? { label: 'Add a channel here', icon: 'columns', run: c.add.run } : null)),
    row('arrange', 'Layout', 'grid', (c) => c.arrange, { when: 'several channels' }),
    row('together', 'Watch all streams', 'users', (c) => (c.together ? { label: 'Watch all streams', icon: 'users', run: c.together.run } : null), {
      when: 'streaming together',
    }),
    row('popOut', 'Pop out tab', 'popout', (c) => (c.popOut ? { label: c.popOut.popped ? 'Bring back' : 'Pop out tab', icon: c.popOut.popped ? 'undo' : 'popout', run: c.popOut.run } : null), {
      renamable: false,
    }),
    row('held', 'Stop playing', 'pause', (c) => (c.held ? { label: 'Stop playing', icon: 'pause', run: c.held.run } : null), { when: 'a stream playing out of sight' }),
    row(
      'muteStream',
      'Mute stream',
      'volumeOff',
      (c) =>
        c.muteStream
          ? { label: c.muteStream.muted ? 'Unmute stream' : 'Mute stream', icon: c.muteStream.muted ? 'volume' : 'volumeOff', run: c.muteStream.run }
          : null,
      { renamable: false },
    ),
    row('alerts', 'Mute alerts', 'bellOff', (c) => c.alerts, { renamable: false }),
    row('hideChat', 'Hide chat', 'chat', (c) => (c.hideChat ? { label: c.hideChat.label, icon: 'chat', run: c.hideChat.run } : null), { renamable: false }),
    row('hideStream', 'Hide stream', 'tv', (c) => (c.hideStream ? { label: c.hideStream.label, icon: 'tv', run: c.hideStream.run } : null), { renamable: false }),
    row('panels', 'Move panels', 'layout', (c) => (c.layout ? { label: 'Move panels', icon: 'layout', checked: c.layout.panels.on, run: c.layout.panels.run } : null)),
    row('reset', 'Reset layout', 'undo', (c) => (c.layout?.reset ? { label: 'Reset layout', icon: 'undo', run: c.layout.reset } : null), { when: 'after moving panels' }),
    row('bars', 'Hide bars', 'arrowUpToBar', (c) => (c.bars ? { label: c.bars.folded ? 'Show bars' : 'Hide bars', icon: c.bars.folded ? 'arrowDownToBar' : 'arrowUpToBar', run: c.bars.run } : null), { renamable: false }),
    row('look', 'Chat look', 'chat', (c) => c.look),
    row('mineFirst', 'Star in the miner', 'pickaxe', (c) => c.mineFirst, { when: 'miner accounts' }),
    row('stats', 'See stats', 'chartBar', (c) => (c.stats ? { label: 'See stats', icon: 'chartBar', run: c.stats.run } : null), { when: 'stats are on' }),
    row('discord', 'Never share on Discord', 'eyeOff', (c) => (c.discord ? { label: 'Never share on Discord', icon: 'eyeOff', checked: c.discord.never, run: c.discord.run } : null), {
      when: 'sharing on Discord',
    }),
    row('group', 'Group', 'tag', (c) => c.group, { renamable: false }),
    row('pin', 'Pin tab', 'pin', (c) => (c.pin ? { label: c.pin.label, icon: c.pin.pinned ? 'pinOff' : 'pin', run: c.pin.run } : null), { renamable: false }),
    row('colour', 'Color', 'palette', (c) => c.colour, { renamable: false }),
    switchRow('onlyLive', 'Only live tabs', 'filter', (c) => c.onlyLive),
    switchRow('lock', 'Lock tabs', 'lock', (c) => c.lock),
    row('close', 'Close', 'x', (c) => ({ label: c.closeLabel, icon: 'x', run: c.close.run }), { renamable: false }),
    row('closeOthers', 'Close other tabs', 'x', (c) => ({ label: 'Close other tabs', icon: 'x', disabled: !c.others, run: c.closeOthers.run })),
    row('closeAfter', 'Close tabs after this', 'x', (c) => ({ label: 'Close tabs after this', icon: 'x', disabled: !c.after, run: c.closeAfter.run })),
    row('reopen', 'Reopen closed tab', 'undo', (c) => ({
      label: 'Reopen closed tab',
      icon: 'undo',
      hint: c.reopen.hint,
      disabled: !c.reopen.can,
      run: c.reopen.run,
    })),
    // Palette only (3e).
    row('copyLink', 'Copy link', 'link', (c) => (c.copyLink ? { label: 'Copy link', icon: 'link', run: c.copyLink.run } : null)),
    row('theatre', 'Theatre', 'expand', (c) => (c.theatre ? { label: 'Theatre', icon: 'expand', hint: c.theatre.hint, run: c.theatre.run } : null)),
  ],
  defaults: [
    item('edit'),
    item('add'),
    item('arrange'),
    item('together'),
    item('popOut'),
    item('muteStream'),
    item('held'),
    item('alerts'),
    item('mineFirst'),
    item('stats'),
    item('discord'),
    SEP,
    // V119-15 No Chat look here (still an entry of Settings › Menus). In multi-view only Move panels is
    // left, which then stands in View's place by itself.
    group('view', 'View', [item('hideChat'), item('hideStream'), item('panels'), item('reset')], 'layout'),
    item('bars'),
    item('group'),
    item('pin'),
    item('colour'),
    item('lock'),
    SEP,
    item('close'),
  ],
};

export function tabSample(who: Who): TabCtx {
  const a = who !== 'out';
  const act = { run: noop };
  return {
    edit: { label: 'Edit', hint: 'Double-click', run: noop },
    add: act,
    arrange: { label: 'Layout', icon: 'grid', items: [{ label: 'Grid', icon: 'grid', run: noop }, { label: 'One large', icon: 'columns', run: noop }] },
    together: act,
    popOut: { popped: false, run: noop },
    held: a ? act : null,
    muteStream: { muted: false, run: noop },
    alerts: { label: 'Mute alerts', icon: 'bellOff', run: noop },
    hideChat: { label: 'Hide chat', run: noop },
    hideStream: { label: 'Hide stream', run: noop },
    layout: sampleLayout(),
    bars: { folded: false, run: noop },
    look: { label: 'Chat look', icon: 'chat', items: [{ label: 'Text size', run: noop }] },
    mineFirst: a ? { label: 'Star in the miner', icon: 'pickaxe', checked: false, run: noop } : null,
    stats: act,
    discord: a ? { never: false, run: noop } : null,
    group: { label: 'Group', icon: 'tag', items: [{ label: 'New group', icon: 'plus', run: noop }, { label: 'Blue', swatch: '#145aff', run: noop }] },
    pin: { label: 'Pin tab', pinned: false, run: noop },
    colour: { label: 'Color', icon: 'palette', items: [{ label: 'None', icon: 'x', checked: true, run: noop }, { label: 'Blue', swatch: '#145aff', run: noop }] },
    onlyLive: { on: false, run: noop },
    lock: { on: false, run: noop },
    closeLabel: 'Close',
    close: act,
    others: 2,
    after: 1,
    closeOthers: act,
    closeAfter: act,
    reopen: { can: a, run: noop },
    copyLink: act,
    theatre: act,
  };
}
