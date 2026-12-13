// V115-ST4 The `stats` settings partition as this window sees it.

import type { StatsSettings } from '../../ipc/bindings/StatsSettings';
import type { TabChannel } from '../../ipc/bindings/TabChannel';
import { settings } from '../../lib/settings.svelte';
import { streamer } from '../../lib/streamer.svelte';
import { isExcluded, STATS_DEFAULTS } from './rules';

/** The stats settings, defaults until the partition has loaded. */
export function statsPrefs(): StatsSettings {
  return settings.v.stats ?? STATS_DEFAULTS;
}

export function patchStats(patch: Partial<StatsSettings>): Promise<void> {
  return settings.patch('stats', patch);
}

/** V115-ST15 Streamer mode is on and hides the Stats page ("Hide stats", default on). */
export function statsHidden(): boolean {
  return streamer.hides('hideStats');
}

/** Adds a channel to "Channels not counted" (V115-ST8 "Don't count this channel"). */
export function exclude(channel: TabChannel): Promise<void> {
  const list = statsPrefs().excluded;
  if (isExcluded(list, channel)) return Promise.resolve();
  return patchStats({ excluded: [...list, channel] });
}
