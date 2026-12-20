// The miner as the main window sees it (08): its status and log (W4), kept current by
// Rust's events from the first call of `start` on.

import type { BadgeView } from '../../ipc/bindings/BadgeView';
import type { EarnedBadge } from '../../ipc/bindings/EarnedBadge';
import type { LogLine } from '../../ipc/bindings/LogLine';
import type { MinedChannel } from '../../ipc/bindings/MinedChannel';
import type { MinerStatus } from '../../ipc/bindings/MinerStatus';
import type { RecentBet } from '../../ipc/bindings/RecentBet';
import { minerIpc } from '../../ipc/miner';

const LOG_MAX = 1000;

/** V110-U68 The status fields for badges, optional so an older Rust side still fits. */
type WithBadges = { badges?: BadgeView[]; focus?: string | null; earned?: EarnedBadge[] };

class MinerStore {
  status = $state.raw<MinerStatus | null>(null);
  log = $state.raw<LogLine[]>([]);
  /** V107-R8 Looked up when the view opens while the miner is off. */
  peeked = $state.raw<Map<string, MinedChannel>>(new Map());
  /** V114-52 This session's bets, newest first; filled while the Bets page is open. */
  bets = $state.raw<RecentBet[]>([]);
  private started = false;
  /** V115-P2 Miner pages showing the channel rows. */
  private rowsWanted = 0;

  /** 1.33 Channels getting watch time from the miner now. */
  get mining(): string[] {
    return this.status?.mining ?? [];
  }

  /** V115-P2 A status without rows (sent before the page asked for them) keeps the rows shown. */
  private land(s: MinerStatus): void {
    this.status = this.rowsWanted > 0 && !s.rows && this.status?.rows ? { ...s, rows: true, channels: this.status.channels } : s;
  }

  /** V115-P2 Asks Rust for the channel rows while the Miner page is open; call the returned function to stop. */
  async watchRows(): Promise<() => void> {
    this.rowsWanted++;
    try {
      this.land(await minerIpc.rows(true));
    } catch {
      // The status stays as it was.
    }
    let done = false;
    return () => {
      if (done) return;
      done = true;
      this.rowsWanted--;
      void minerIpc.rows(false).catch(() => {});
    };
  }

  /** V110-U68 Open badge campaigns, with progress. */
  get badges(): BadgeView[] {
    return (this.status as WithBadges | null)?.badges ?? [];
  }

  /** V110-U68 The campaign being earned right now. */
  get focus(): string | null {
    return (this.status as WithBadges | null)?.focus ?? null;
  }

  /** V110-U68 Badges earned since the app started. */
  get earned(): EarnedBadge[] {
    return (this.status as WithBadges | null)?.earned ?? [];
  }

  /** V107-R8 The view opened: avatars and who's live, if the miner is off. V117-11 Running, Rust
   *  looks up just the skipped ones (the status has the rest). */
  async peek(): Promise<void> {
    try {
      const list = await minerIpc.peek();
      // Rust returns the cached list plus new channels, so it replaces the map.
      if (list.length) this.peeked = new Map(list.map((c) => [c.id, c]));
    } catch {
      // Rows stay as they are.
    }
  }

  /** V114-52 Loads the bets and follows them; call the returned function to stop. */
  async watchBets(): Promise<() => void> {
    const off = await minerIpc.onBets((b) => (this.bets = b));
    try {
      this.bets = await minerIpc.bets();
    } catch {
      // The list stays as it was.
    }
    return off;
  }

  async start(): Promise<void> {
    if (this.started) return;
    this.started = true;
    await minerIpc.onStatus((s) => this.land(s));
    await minerIpc.onLog((l) => {
      if (this.log.length && this.log[this.log.length - 1].id >= l.id) return;
      this.log = [...this.log, l].slice(-LOG_MAX);
    });
    await minerIpc.onLogCleared(() => (this.log = []));
    const [status, log] = await Promise.all([minerIpc.status(), minerIpc.log()]);
    this.land(status);
    this.log = log;
  }
}

export const miner = new MinerStore();
