// V116-10 Discord activity from the main window: what plays (onAir.ts) goes to Rust, which
// decides what Discord gets. Sent only while sharing is on; off sends one null.

import { untrack } from 'svelte';

import type { DiscordActivityState } from '../../ipc/bindings/DiscordActivityState';
import type { OnAir } from '../../ipc/bindings/OnAir';
import type { Tab } from '../../ipc/bindings/Tab';
import { discordActivityIpc } from '../../ipc/discordActivity';
import { everyShown } from '../../lib/awake';
import { settings } from '../../lib/settings.svelte';
import { tileState } from '../player/players.svelte';
import { heardTile } from '../tabs/audioFocus';
import { audioFocus } from '../tabs/audioFocus.svelte';
import { streamIds, tabs, tiles } from '../tabs/tabs.svelte';
import { onAirOf, pickOnAir, tileKind } from './onAir';
import { RECHECK_MS, startRecheck } from './recheck';

function tabAir(id: string | null): OnAir | null {
  const tab: Tab | undefined = id ? tabs.tab(id) : undefined;
  if (!tab || tabs.popped.has(tab.id)) return null;
  const airs = tiles(tab).map((t) => {
    const s = tileState(t.id);
    const info = tabs.live[t.channel.id];
    return {
      id: t.id,
      channel: { id: t.channel.id, login: info?.login ?? t.channel.login, name: info?.name ?? t.channel.name },
      picture: info?.avatar ?? null,
      kind: tileKind({
        feed: !!t.feed,
        player: t.show.player,
        page: s.page.kind,
        overlay: s.overlay !== null,
        side: s.side?.kind ?? null,
        stream: info?.stream ? { rerun: !!info.stream.rerun } : null,
      }),
    };
  });
  const heard = heardTile(audioFocus.input(tab.id, streamIds(tab), tabs.liveStreamIds(tab)));
  return onAirOf(airs, heard);
}

/** `shown` is the tab drawn in the main window (null for a page or a popped-out tab). */
export function useDiscordActivity(shown: () => string | null): void {
  const air = (): OnAir | null => {
    const s = shown();
    return pickOnAir(tabAir(s), tabs.held !== s ? tabAir(tabs.held) : null);
  };
  const send = (o: OnAir | null) => void discordActivityIpc.onAir(o).catch(() => {});
  const key = $derived.by(() => {
    if (!settings.v.general.discord.share) return '';
    const a = air();
    return a ? JSON.stringify(a) : '';
  });
  $effect(() => {
    const k = key;
    untrack(() => send(k ? (JSON.parse(k) as OnAir) : null));
  });
  // V116-22 Once a minute, while sharing is on: read what plays again and report it.
  $effect(() => {
    if (!settings.v.general.discord.share) return;
    return startRecheck(() => untrack(air), send, RECHECK_MS, everyShown);
  });
}

/** The state Settings shows, read every 3 s while it's on screen (the link changes by itself). */
export function pollDiscordActivity(set: (s: DiscordActivityState) => void): () => void {
  const tick = () => void discordActivityIpc.state().then(set, () => {});
  tick();
  return everyShown(tick, 3000);
}
