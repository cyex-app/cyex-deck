// V105-20 The update badge's state: the release Rust found, and the progress of installing it.

import { Channel } from '@tauri-apps/api/core';

import type { Update } from '../../ipc/bindings/Update';
import type { UpdateProgress } from '../../ipc/bindings/UpdateProgress';
import { updateIpc } from '../../ipc/update';
import { startState } from './updateState';
import { progressText } from './updateText';

class UpdateStore {
  available = $state<Update | null>(null);
  progress = $state('');
  percent = $state<number | null>(null);
  error = $state('');
  busy = $state(false);
  /** Still downloading, so Stop can end it (not once the file is being checked). */
  downloading = $state(false);
  private started = false;

  /** "Later": the badge stays, but no timed checks and no pop-over until the next start.
   *  B4 Rust holds it; this mirrors it, read at start so a reload or another window keeps it. */
  later = $state(false);
  /** V112-22 Unix seconds of the last check that got an answer, timed or manual (null: none yet this run). */
  checked = $state<number | null>(null);
  /** L156 Nix owns the install: a found version is told, never downloaded or offered. */
  managed = $state(false);

  async start(): Promise<void> {
    if (this.started) return;
    this.started = true;
    let ready = false;
    let pending: Update | null | undefined;
    await updateIpc.onAvailable((u) => {
      this.error = '';
      if (ready) this.available = u;
      else pending = u;
    });
    const s = startState(await updateIpc.state().catch(() => null), pending);
    this.later = s.later;
    this.checked = s.checked;
    this.managed = s.managed;
    this.available = s.update;
    ready = true;
  }

  /** V112-22 Reads the check time again (after "Check now", or when Settings opens). */
  async refresh(): Promise<void> {
    const s = await updateIpc.state().catch(() => null);
    if (s) this.checked = s.checked;
  }

  async install(): Promise<void> {
    if (this.busy || this.managed) return;
    this.busy = true;
    this.error = '';
    this.percent = 0;
    const on = new Channel<UpdateProgress>();
    on.onmessage = (p) => {
      this.progress = progressText(p);
      this.percent = p.kind === 'downloading' ? p.percent : 100;
      this.downloading = p.kind === 'downloading';
    };
    try {
      await updateIpc.install(on);
      // Back without restarting (stopped): let the button work again.
    } catch (e) {
      // Rust's reasons are written for people (a bad hash or signature won't pass on a retry).
      this.error = typeof e === 'string' && e ? e : 'Couldn’t update. Try again.';
    }
    this.progress = '';
    this.percent = null;
    this.downloading = false;
    this.busy = false;
  }

  stop(): void {
    if (this.downloading) void updateIpc.stop().catch(() => {});
  }

  deferLater(): void {
    this.later = true;
    void updateIpc.later().catch(() => {});
  }

  async skip(): Promise<void> {
    const v = this.available?.version;
    if (!v) return;
    await updateIpc.skip(v).catch(() => (this.error = 'Couldn’t skip that one.'));
  }

  openNotes(): void {
    updateIpc.openNotes().catch(() => (this.error = 'Couldn’t open the notes.'));
  }
}

export const update = new UpdateStore();
