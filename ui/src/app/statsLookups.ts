// V115-ST17/ST20 What the Stats page may look up for display, through the app's own browse
// lookups (outside the stats code, which never reaches the network): channels by id, and a
// category's box art by its name (search, the exact name only).

import { discoverIpc, homeIpc } from '../ipc/browse';
import type { Resolvers } from '../features/stats/lookup';

export const statsLookups: Resolvers = {
  channels: async (ids) => (await homeIpc.channels(ids)).map((c) => ({ id: c.id, login: c.login, name: c.name, avatar: c.avatar })),
  boxArt: async (name) => {
    const want = name.trim().toLowerCase();
    const hit = (await discoverIpc.search(name)).categories.find((c) => c.name.trim().toLowerCase() === want);
    return hit?.boxArt ?? null;
  },
};
