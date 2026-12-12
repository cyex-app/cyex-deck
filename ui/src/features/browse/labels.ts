// V114-28 The one calm chip a stream card shows for Twitch's content classification labels
// ("Mature-rated game", "Gambling"…): the word "Mature", and the labels' own names on hover.

import type { ContentLabel } from '../../ipc/bindings/ContentLabel';

export interface LabelChip {
  text: string;
  /** The names Twitch gives the labels, one line. */
  hint: string;
}

export function labelChip(labels: readonly ContentLabel[] | undefined): LabelChip | null {
  if (!labels?.length) return null;
  const names = [...new Set(labels.map((l) => l.name.trim()).filter(Boolean))];
  return { text: 'Mature', hint: names.join(', ') };
}
