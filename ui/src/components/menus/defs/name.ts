// V110-U66 Right-click a name, in the chat and in the viewer list. The built-in layout, in a
// fixed order: reach them, copy and look up, hide or block, your own entries and plugins, then Time
// out and the Moderator group (V110-B8: only for an account that moderates the chat).
// V111-10 No submenus of 1-2 rows: Look up and Hide or block are plain rows now (a saved layout that
// still has those groups keeps them; the rows' ids did not change).

import {
  banEntry,
  modRoleEntry,
  monitorEntry,
  restrictEntry,
  timeoutEntry,
  unbanEntry,
  vipRoleEntry,
  warnEntry,
  type ModUser,
} from '../../../features/modview/modEntries.ts';
import type { MenuEntry } from '../../menuItems.ts';
import { group, item, type MenuDef, SEP } from '../types.ts';
import { noop, row, slot, type Who } from './make.ts';

export interface NameCtx {
  login: string;
  /** An account is in this chat. */
  signedIn: boolean;
  /** The account can whisper. */
  whispers: boolean;
  /** The chat takes a mention (not every viewer list does). */
  mention: boolean;
  /** The chat can search its lines. */
  search: boolean;
  /** Their user id is known. */
  userId: boolean;
  /** V118-30 Their highlights are ignored. */
  ignored: boolean;
  /** Mod actions on them; `null` when the account may not. */
  mod: ModUser | null;
  act: {
    usercard(): void;
    mention(): void;
    whisper(): void;
    search(): void;
    logs(): void;
    copyName(): void;
    hide(): void;
    /** Ignores their highlights, or allows them again. */
    ignoreHighlights(): void;
    block(): void;
    unblock(): void;
    openChat(): void;
    watch(): void;
    hideHere(): void;
    copyId(): void;
  };
  /** S1 Your entries. */
  entries: MenuEntry[];
  /** S5 Plugins' entries. */
  plugins: MenuEntry[];
}

const mod = (f: (m: ModUser) => MenuEntry | null) => (c: NameCtx) => (c.mod ? f(c.mod) : null);

export const NAME_DEF: MenuDef<NameCtx> = {
  id: 'chat.name',
  label: 'Names',
  where: 'Right-click a name in chat or in the viewer list',
  items: [
    row('usercard', 'Open usercard', 'user', (c) => ({ label: 'Open usercard', icon: 'user', run: c.act.usercard })),
    row('mention', 'Mention', 'reply', (c) => (c.mention ? { label: 'Mention', icon: 'reply', run: c.act.mention } : null)),
    row('whisper', 'Whisper', 'whisper', (c) => (c.whispers ? { label: 'Whisper', icon: 'whisper', run: c.act.whisper } : null), {
      when: 'signed in',
    }),
    row('search', 'Search their messages', 'search', (c) => (c.search ? { label: 'Search their messages', icon: 'search', run: c.act.search } : null)),
    row('logs', 'Open their logs', 'scroll', (c) => ({ label: 'Open their logs', icon: 'scroll', run: c.act.logs })),
    row('copy', 'Copy name', 'copy', (c) => ({ label: 'Copy name', icon: 'copy', run: c.act.copyName })),
    row('timeout', 'Time out user', 'clock', mod(timeoutEntry), { when: 'mods', mod: true }),
    row('ban', 'Ban user', 'gavel', mod(banEntry), { when: 'mods', mod: true }),
    row('warn', 'Warn user', 'alert', mod(warnEntry), { when: 'mods', mod: true }),
    row('unban', 'Unban user', 'undo', mod(unbanEntry), { when: 'mods', mod: true }),
    row('monitor', 'Monitor user', 'eye', mod(monitorEntry), { when: 'mods', mod: true }),
    row('restrict', 'Restrict user', 'eyeOff', mod(restrictEntry), { when: 'mods', mod: true }),
    row('mod', 'Mod or Unmod', 'shield', mod(modRoleEntry), { when: 'mods', mod: true, renamable: false }),
    row('vip', 'VIP or Unvip', 'gem', mod(vipRoleEntry), { when: 'mods', mod: true, renamable: false }),
    row('hide', 'Hide user for me', 'eyeOff', (c) => ({ label: 'Hide user for me', icon: 'eyeOff', note: 'Only for you, not on Twitch', run: c.act.hide })),
    // V118-30 Only here too: their messages stay, but never light up, ping or reach your mentions.
    row(
      'ignoreHighlights',
      'Ignore or allow highlights',
      'bellOff',
      (c) =>
        c.ignored
          ? { label: 'Allow highlights', icon: 'bell', run: c.act.ignoreHighlights }
          : { label: 'Ignore highlights', icon: 'bellOff', note: 'You still see their messages', run: c.act.ignoreHighlights },
      { renamable: false },
    ),
    row(
      'block',
      'Block on Twitch',
      'ban',
      (c) => (c.signedIn ? { label: 'Block on Twitch', icon: 'ban', note: 'Blocks them on Twitch', danger: true, run: c.act.block } : null),
      { when: 'signed in' },
    ),
    // Palette only (3e).
    row('openChat', 'Open chat', 'popout', (c) => ({ label: 'Open chat', icon: 'popout', run: c.act.openChat })),
    row('watch', 'Watch their stream', 'tv', (c) => (c.userId ? { label: 'Watch their stream', icon: 'tv', run: c.act.watch } : null)),
    row('hideHere', 'Hide user in this chat', 'eyeOff', (c) => ({
      label: 'Hide user in this chat',
      icon: 'eyeOff',
      note: 'Only for you, only here',
      run: c.act.hideHere,
    })),
    row('copyId', 'Copy user ID', 'copy', (c) => (c.userId ? { label: 'Copy user ID', icon: 'copy', run: c.act.copyId } : null)),
    row('shoutout', 'Shout out user', 'zap', mod((m) => ({ label: 'Shout out user', icon: 'zap', run: () => m.run(`/shoutout ${m.login}`) })), {
      when: 'mods',
      mod: true,
    }),
    row('unblock', 'Unblock on Twitch', 'undo', (c) => (c.signedIn ? { label: 'Unblock on Twitch', icon: 'undo', run: c.act.unblock } : null), {
      when: 'signed in',
    }),
    slot('entries', 'Your entries', (c) => c.entries),
    slot('plugins', 'Plugin entries', (c) => c.plugins),
  ],
  defaults: [
    item('usercard'),
    item('mention'),
    item('whisper'),
    SEP,
    item('copy'),
    item('search'),
    item('logs'),
    SEP,
    item('hide'),
    item('ignoreHighlights'),
    item('block'),
    SEP,
    item('entries'),
    item('plugins'),
    SEP,
    item('timeout'),
    group('moderate', 'Moderator', [item('warn'), item('unban'), item('monitor'), item('restrict'), SEP, item('mod'), item('vip'), SEP, item('ban')], 'shield'),
  ],
};

/** A fake mod target for previews and tests. */
export function sampleMod(login = 'viewer'): ModUser {
  return {
    login,
    roles: true,
    onMod: { offered: true },
    presets: [
      { label: '10s', secs: 10 },
      { label: '10m', secs: 600 },
      { label: '1h', secs: 3600 },
    ],
    run: noop,
    warn: noop,
  };
}

export function nameSample(who: Who): NameCtx {
  const a = who !== 'out';
  return {
    login: 'viewer',
    signedIn: a,
    whispers: a,
    mention: true,
    search: true,
    userId: true,
    ignored: false,
    mod: who === 'mod' ? sampleMod() : null,
    act: {
      usercard: noop,
      mention: noop,
      whisper: noop,
      search: noop,
      logs: noop,
      copyName: noop,
      hide: noop,
      ignoreHighlights: noop,
      block: noop,
      unblock: noop,
      openChat: noop,
      watch: noop,
      hideHere: noop,
      copyId: noop,
    },
    entries: [],
    plugins: [],
  };
}
