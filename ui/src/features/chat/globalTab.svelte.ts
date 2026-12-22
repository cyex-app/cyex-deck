// V108-GM The Global mentions tab in the title bar: its feed's name and what came while it
// wasn't shown. V116-02 Counted by line, by the same rule as feed tabs (feedNews.ts `unseen`):
// a line that leaves the list leaves the count (V117-16: Mentions having it no longer takes it out).

import { tabsIpc } from '../../ipc/tabs';
import { unseen } from '../tabs/feedNews';
import { feedKey, GLOBAL_FEED } from './mentionsTab';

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
    void tabsIpc.onFeedNews((n) => {
      if (n.feed === feedKey(GLOBAL_FEED)) this.keys = unseen(this.keys, n, this.shown);
    });
  }

  show(on: boolean): void {
    this.shown = on;
    if (on) this.keys = [];
  }
}

export const globalTab = new GlobalTab();
