// L146 After a hang restart (L133, L145) the reloaded pages start their players held: playing
// straight away seeks, writes the volume and maybe builds the boost graph, which hung the page
// again at once while the sound server didn't answer. A press on play starts them as usual.

import { systemIpc } from '../../ipc/system';
import { platform } from '../../lib/platform';

export const FREEZE_TEXT = 'Paused after a freeze. Click to play.';

class FreezeHold {
  /** Players that mount now start held. */
  on = $state(false);

  /** Asks Rust once at start whether a hang restart just ran. */
  async load(): Promise<void> {
    if (platform.os !== 'linux') return;
    this.on = await systemIpc.heldAfterHang().catch(() => false);
  }

  /** The user played one: players from now on start as usual. */
  done(): void {
    this.on = false;
  }
}

export const freezeHold = new FreezeHold();
