// V114-50 What each kind of earning is called: the Stats page and the channel table's
// "earned this session" tooltip.

import type { StatKind } from '../../ipc/bindings/StatKind';

export const KIND_LABELS: Record<StatKind, string> = {
  watch: 'Watching',
  chest: 'Bonus chests',
  streak: 'Watch streaks',
  raid: 'Raids',
  moment: 'Moments',
  bet: 'Bets placed',
  won: 'Bets won',
  lost: 'Bets lost',
  refund: 'Bets refunded',
  drop: 'Drops',
  goal: 'Community goals',
  watched: 'Watched',
  other: 'Other',
};
