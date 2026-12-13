// V115-ST5 Shapes shared by the Stats view's parts.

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
  name: string;
  /** Channel picture; categories show an initials tile. */
  avatar?: string | null;
  tile?: boolean;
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
