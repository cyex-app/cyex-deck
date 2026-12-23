import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

import type { Platform } from './bindings/Platform';

export const systemIpc = {
  /** L4 What this system can do. */
  platform: () => invoke<Platform>('platform_info'),
  /** L72 Linux: the flags changed after start (the tray came up late). */
  onPlatform: (handler: (p: Platform) => void): Promise<UnlistenFn> =>
    listen<Platform>('platform:changed', (e) => handler(e.payload)),
  /** L47 The clipboard's text through the system (Linux, where the page's own read can be refused). */
  clipboardText: () => invoke<string | null>('clipboard_read_text'),
  /** Opens a twitch.tv, 7TV, … or cyex.app link in the default browser. Other hosts are refused. */
  openLink: (url: string) => invoke<void>('system_open_link', { url }),
  /** Opens a link someone posted in chat. Only http and https. */
  openChatLink: (url: string) => invoke<void>('system_open_chat_link', { url }),
  /** V105-11 Opens a link or delete link from an "Uploaded" line. Only ones we recorded. */
  /** V1051-03 Empties the emote, badge and paint picture cache. */
  clearPictureCache: () => invoke<void>('system_clear_picture_cache'),
  /** Bytes the picture cache takes on disk. */
  pictureCacheSize: () => invoke<number>('system_picture_cache_size'),
  /** L2 One full garbage collection in the page process. At most every 5 min, whoever asks. */
  trimMemory: () => invoke<void>('system_trim_memory'),
  /** V110-F02 The main page drew a frame (`true`, about once a second) or went hidden (`false`). */
  frame: (visible: boolean) => invoke<void>('system_frame', { visible }),
  /** L146 This page loads right after a hang restart: its players start held. */
  heldAfterHang: () => invoke<boolean>('system_held_after_hang'),
  /** V118-17 Linux: resolves when the plugin scan at start is done (at once elsewhere). */
  mediaReady: () => invoke<void>('system_media_ready'),
  openUpload: (url: string) => invoke<void>('upload_open_link', { url }),
};
