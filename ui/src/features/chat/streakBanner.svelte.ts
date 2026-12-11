// V114-06 The streak banner's state the Bits menu reads: what each chat's banner offers and
// the milestones waved off this run (moved here from StreakShare's module script).

import { SvelteMap, SvelteSet } from 'svelte/reactivity';

/** Milestones the user waved off or shared, for this run (any chat). */
export const waved = new SvelteSet<string>();

export interface BannerState {
  /** The milestone the banner would offer, waved off or not. */
  id: string | null;
  visible: boolean;
  /** Waiting behind the resub banner. */
  held: boolean;
}

/** Per chat (`bannerKey`), what its streak banner is doing. */
export const banners = new SvelteMap<string, BannerState>();

export const bannerKey = (account: string | null, login: string) => `${account ?? ''}|${login.toLowerCase()}`;

/** "Show announcement": brings back the banner's milestone (and the status's, if another id). */
export function unwave(...ids: (string | null | undefined)[]): void {
  for (const id of ids) if (id) waved.delete(id);
}
