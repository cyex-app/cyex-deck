// V103-04 What's hidden into the "N Events" button, per channel (rules in eventStrip.ts).

import { SvelteMap } from 'svelte/reactivity';
import { untrack } from 'svelte';

import { Recent } from '../../lib/capped';
import { close, EMPTY_STRIP, hide, reopen, settle, type ChatEvent, type StripState } from './eventStrip';

class EventStrip {
  private readonly byChannel = new SvelteMap<string, StripState>();
  /** V114 Channels kept, by last change: a channel's state is a few small sets, but every channel ever shown kept one. */
  private readonly recent = new Recent<string>(1000);

  of(channel: string): StripState {
    return this.byChannel.get(channel) ?? EMPTY_STRIP;
  }

  /** Called whenever the pin, poll or prediction changes. */
  settle(channel: string, events: readonly ChatEvent[]): void {
    untrack(() => this.put(channel, settle(this.of(channel), events)));
  }

  hide(channel: string, e: ChatEvent): void {
    this.put(channel, hide(this.of(channel), e));
  }

  /** V114-M45 Untracked: VotesBanner closes from an effect, which must not depend on what it writes. */
  close(channel: string, key: string): void {
    untrack(() => this.put(channel, close(this.of(channel), key)));
  }

  reopen(channel: string): void {
    this.put(channel, reopen(this.of(channel)));
  }

  private put(channel: string, next: StripState): void {
    if (next === this.of(channel)) return;
    this.byChannel.set(channel, next);
    for (const old of this.recent.use(channel)) this.byChannel.delete(old);
  }
}

export const eventStrip = new EventStrip();
