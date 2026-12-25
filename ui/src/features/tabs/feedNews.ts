// V107-H15 News in feed tabs (the Mentions tab) nobody is looking at: lines counted per feed
// until its tab is shown. V116-02 Counted by line, so a line that leaves the list (Mentions took
// it from Global mentions, a Clear, the cap) leaves the count too: a count never shows a line the
// list doesn't have.

import type { FeedNews } from '../../ipc/bindings/FeedNews';
import type { Tab } from '../../ipc/bindings/Tab';
import { isMentionsFeed, MENTIONS_FEED } from '../chat/mentionsTab.ts';
import { without } from '../chat/readMentions.ts';

/** Unseen line keys (`channel/id`) per feed. */
export type FeedCounts = Record<string, readonly string[]>;

/** The key Rust files a feed under. */
export const feedKey = (name: string) => name.trim().toLowerCase();

/** The feed names a tab shows. */
export function feedsOf(tab: Tab): string[] {
  return tab.columns.flatMap((c) => c.tiles.flatMap((t) => (t.feed ? [feedKey(t.feed)] : [])));
}

/** V116-02 The one rule behind every feed count (feed tabs and the Global mentions badge): the
 *  lines that left go, the new ones count unless their feed is on screen. `prev` when unchanged. */
export function unseen(prev: readonly string[], news: Pick<FeedNews, 'added' | 'removed'>, shown: boolean): readonly string[] {
  const gone = news.removed.length ? new Set(news.removed) : null;
  const kept = gone ? prev.filter((k) => !gone.has(k)) : prev;
  const added = shown ? [] : news.added.filter((k) => !kept.includes(k));
  if (!added.length && kept.length === prev.length) return prev;
  return added.length ? [...kept, ...added] : kept;
}

/** `counts` after a feed's news; new lines count unless a tab shows the feed. */
export function bumped(counts: FeedCounts, news: FeedNews, shown: Iterable<Tab>): FeedCounts {
  let on = false;
  for (const tab of shown) if (feedsOf(tab).includes(news.feed)) on = true;
  const prev = counts[news.feed] ?? [];
  const next = unseen(prev, news, on);
  if (next === prev) return counts;
  const out = { ...counts };
  if (next.length) out[news.feed] = next;
  else delete out[news.feed];
  return out;
}

/** `counts` without the feeds this tab shows. */
export function cleared(counts: FeedCounts, tab: Tab): FeedCounts {
  const feeds = feedsOf(tab).filter((f) => counts[f]);
  if (!feeds.length) return counts;
  const next = { ...counts };
  for (const f of feeds) delete next[f];
  return next;
}

/** V118-95 `counts` without the Mentions lines seen in Global mentions. */
export function readElsewhere(counts: FeedCounts, read: ReadonlySet<string>): FeedCounts {
  const key = feedKey(MENTIONS_FEED);
  const prev = counts[key] ?? [];
  const left = without(prev, read);
  if (left === prev) return counts;
  const next = { ...counts };
  if (left.length) next[key] = left;
  else delete next[key];
  return next;
}

/** V118-95 The Mentions lines waiting in `tab`: seen once it's shown. */
export function waiting(counts: FeedCounts, tab: Tab): readonly string[] {
  return feedsOf(tab).some((f) => isMentionsFeed(f)) ? (counts[feedKey(MENTIONS_FEED)] ?? []) : [];
}

/** Unseen lines in the Mentions feed shown by `tab`. Other feeds stay quiet. */
export function mentionNews(counts: FeedCounts, tab: Tab): number {
  let n = 0;
  for (const f of new Set(feedsOf(tab))) if (isMentionsFeed(f)) n += counts[f]?.length ?? 0;
  return n;
}
