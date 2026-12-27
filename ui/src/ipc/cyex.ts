import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import type { CyexCheckStage } from './bindings/CyexCheckStage';
import type { CyexEquipped } from './bindings/CyexEquipped';
import type { CyexHistory } from './bindings/CyexHistory';
import type { CyexMe } from './bindings/CyexMe';
import type { CyexPics } from './bindings/CyexPics';
import type { CyexView } from './bindings/CyexView';

export type { CyexCheckStage, CyexEquipped, CyexHistory, CyexMe, CyexPics, CyexView };

/** V109-B02 cyex cosmetics of one account (api.cyex.app; V117-25 the session comes from Twitch's ID token). */
export const cyexIpc = {
  /** `browser`: V119-26 a Twitch check it needs runs in the browser. */
  view: (account: string, browser = false) => invoke<CyexView>('cyex_view', { account, browser }),
  /** V119-26 Where Twitch's check waits for the user; null: nowhere (none, or it runs hidden). */
  checkStage: (account: string) => invoke<CyexCheckStage | null>('cyex_check_stage', { account }),
  onCheckStage: (handler: (account: string, stage: CyexCheckStage | null) => void) =>
    listen<{ account: string; stage: CyexCheckStage | null }>('cyex:check', (e) => handler(e.payload.account, e.payload.stage)),
  /** V119-26 Twitch's window, or its page in the browser, again. */
  checkShow: (account: string) => invoke<void>('cyex_check_show', { account }),
  /** V119-26 The check in the window goes on in the browser. */
  checkBrowser: (account: string) => invoke<void>('cyex_check_browser', { account }),
  /** V119-26 Ends a check that waits in the browser. */
  checkCancel: (account: string) => invoke<void>('cyex_check_cancel', { account }),
  /** Rejects with the message to show. */
  equip: (account: string, main: string | null, custom: boolean) =>
    invoke<CyexEquipped>('cyex_equip', { account, main, custom }),
  /** What the code gave, as a line. Rejects with the message to show. */
  redeem: (account: string, code: string) => invoke<string>('cyex_redeem', { account, code }),
  /** V109-B06 The cyex Plus uploads. Rejects with the message to show. */
  history: (account: string) => invoke<CyexHistory>('cyex_badge_history', { account }),
  /** V109-B06 An earlier approved upload goes live. Rejects with the message to show. */
  restore: (account: string, id: number) => invoke<null>('cyex_badge_restore', { account, id }),
  /** V109-B07 An own upload's preview (PNG bytes): `<img>` can't send the session. */
  preview: (account: string, url: string) => invoke<ArrayBuffer>('cyex_badge_preview', { account, url }),
};
