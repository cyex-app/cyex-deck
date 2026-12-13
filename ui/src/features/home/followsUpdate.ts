// V115-L2 Home's minute answer applied to the list it holds: the whole list, the cards that
// changed (and the order when it changed), or nothing new. Unchanged cards keep their objects
// (V115-H3). `null` when a change can't be applied (a card it names isn't here): ask for the
// whole list then. Pure.

import type { ChannelCard } from '../../ipc/bindings/ChannelCard';
import type { FollowsUpdate } from '../../ipc/bindings/FollowsUpdate';
import { reuseList } from '../../lib/reuse.ts';

const byId = (c: ChannelCard) => c.id;

export function applyUpdate(prev: readonly ChannelCard[] | null, u: FollowsUpdate): ChannelCard[] | null {
  if (u.kind === 'full') return reuseList(prev, u.cards, byId);
  if (!prev) return null;
  if (u.kind === 'unchanged') return prev as ChannelCard[];
  const fresh = new Map(u.cards.map((c) => [c.id, c]));
  const old = new Map(prev.map((c) => [c.id, c]));
  const order = u.order ?? prev.map(byId);
  const out: ChannelCard[] = [];
  for (const id of order) {
    const c = fresh.get(id) ?? old.get(id);
    if (!c) return null;
    out.push(c);
  }
  return reuseList(prev, out, byId);
}
