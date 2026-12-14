// The prediction pick's names, shared by Settings › Miner and the Predictions panel on the
// Miner page (V116-07).

import type { Strategy } from '../../ipc/bindings/Strategy';

export const STRATEGIES: { value: Strategy; label: string }[] = [
  { value: 'smart', label: 'Most voters, unless it’s close' },
  { value: 'mostVoted', label: 'Most voters' },
  { value: 'highOdds', label: 'Best payout' },
  { value: 'mostPoints', label: 'Most points' },
  { value: 'smartMoney', label: 'Where the biggest bet is' },
  { value: 'outcome', label: 'Always the same side' },
  { value: 'underdog', label: 'Underdog' },
];
