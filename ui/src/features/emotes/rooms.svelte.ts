// 1.39 FFZ's mod and VIP pictures per channel. Asked for when a chat draws badges, again
// once the channel's emotes are in.

import { SvelteMap } from 'svelte/reactivity';

import type { RoomBadges } from '../../ipc/bindings/RoomBadges';
import { emotesIpc } from '../../ipc/emotes';
import { step } from '../../lib/steps';
import { LastRead } from '../../lib/capped';

/** V114 Channels whose FFZ badge pictures are kept. V114-M40 Past this, the ones no badge has read
 *  for KEEP_MS go when a new channel is asked; one dropped is asked again. Each is two small records. */
const MAX_ROOMS = 1000;
const KEEP_MS = 10 * 60_000;

class Rooms {
  private badges = new SvelteMap<string, RoomBadges>();
  private asked = new Set<string>();
  private started = false;
  /** V114-M40 Reads only note the time: a feed or search drawing lines of 100+ channels used to drop
   *  a channel still drawn, which asked again, redrew and dropped the next one, without end. */
  private seen = new LastRead<string>(MAX_ROOMS, KEEP_MS);

  get(login: string): RoomBadges | undefined {
    const now = Date.now();
    if (this.asked.has(login)) this.seen.read(login, now);
    else {
      this.asked.add(login);
      for (const old of this.seen.add(login, now)) {
        this.asked.delete(old);
        // Read during a render: the value goes after it, unless asked again meanwhile.
        queueMicrotask(() => !this.asked.has(old) && this.badges.delete(old));
      }
      this.start();
      void this.load(login);
    }
    return this.badges.get(login);
  }

  private async load(login: string) {
    try {
      const b = await emotesIpc.roomBadges(login);
      // V114-M40 Not when it was dropped while the answer was on its way.
      if (this.asked.has(login)) this.badges.set(login, b);
    } catch {
      // Twitch's own badges show instead.
    }
  }

  private start() {
    if (this.started) return;
    this.started = true;
    void emotesIpc.onLoaded((login) => {
      if (this.asked.has(login)) {
        step('emotes');
        void this.load(login);
      }
    });
  }
}

export const rooms = new Rooms();
