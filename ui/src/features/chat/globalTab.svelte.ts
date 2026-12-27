// V108-GM The Global mentions tab in the title bar: its feed's name and what came while it
// wasn't shown. V116-02 Counted by line, by the same rule as feed tabs (feedNews.ts `unseen`):
// a line that leaves the list leaves the count (V117-16: Mentions having it no longer takes it out).

import { untrack } from 'svelte';

import { tabsIpc } from '../../ipc/tabs';
import { unseen } from '../tabs/feedNews';
import { feedKey, GLOBAL_FEED } from './mentionsTab';
import { readMentions, without } from './readMentions';

class GlobalTab {
  /** Unseen lines by `channel/id` key. */
  private keys = $state.raw<readonly string[]>([]);
  /** The view is on screen: nothing counts as new. */
  shown = $state(false);
  private started = false;

  get unread(): number {
    return this.keys.length;
  }

  start(): void {
    if (this.started) return;
    this.started = true;
    void tabsIpc
      .onFeedNews((n) => {
        if (n.feed !== feedKey(GLOBAL_FEED)) return;
        this.keys = unseen(this.keys, { ...n, added: readMentions.fresh(n.added) }, this.shown);
        if (this.shown) readMentions.read(n.added);
      })
      // V119-25 The tab bar listens since `tabs.load`, so both counts hear all of it.
      .then(() => tabsIpc.feedNewsStart());
    // V118-95 Seen in the Mentions tab.
    readMentions.onRead((keys) => (this.keys = without(this.keys, keys)));
  }

  show(on: boolean): void {
    this.shown = on;
    // Called from an effect, which must not depend on the count.
    if (on)
      untrack(() => {
        readMentions.read(this.keys);
        this.keys = [];
      });
  }
}

export const globalTab = new GlobalTab();
