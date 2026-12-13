// V115-ST5 Shapes shared by the Stats view's parts.

import type { ChannelLike } from './who';

/** A number card: label, value, an optional tooltip and dim line under the value. */
export interface StatCard {
  label: string;
  value: string;
  tip?: string;
  sub?: string;
}

/** A row of a bar list: a channel or a category with its time. */
export interface BarRow {
  key: string;
  /** A channel row: picture and name (ChannelName). */
  channel?: ChannelLike;
  /** A category row: its name for the box art (null: "No category"), `name` the text shown. */
  category?: string | null;
  name: string;
  secs: number;
  /** "34 %", shown after the time. */
  share?: string;
}

/** One bar of a column chart. */
export interface Column {
  key: string;
  label: string;
  value: number;
  tip: string;
}
