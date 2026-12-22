import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';

import type { WindowInfo } from './bindings/WindowInfo';

export const windowsIpc = {
  info: () => invoke<WindowInfo>('window_info'),
  setPinned: (pinned: boolean) => invoke<boolean>('window_set_pinned', { pinned }),
  setTitle: (title: string) => invoke<void>('window_set_title', { title }),
  /** L73 Wayland: minimize through Rust, which puts the main window in the tray when that's set. */
  minimize: () => invoke<void>('window_minimize'),
  /** V110-B10 Theatre: the fullscreen window leaves room for the taskbar. */
  taskbarRoom: (on: boolean) => invoke<void>('window_taskbar_room', { on }),
  openPanel: (route: string, title: string, width?: number, height?: number) =>
    invoke<void>('window_open_panel', { route, title, width, height }),
  /** 3.14 Closing a pop-out docks its panel back. */
  closePanel: (route: string) => invoke<void>('window_close_panel', { route }),
  /** Routes of the open pop-outs. */
  panels: () => invoke<string[]>('window_panels'),
  onPanels: (handler: (routes: string[]) => void) => listen<string[]>('panels:changed', (e) => handler(e.payload)),
  /** V108-C09 This usercard was clicked again while open. */
  onUsercardReopened: (handler: () => void) => getCurrentWebviewWindow().listen('usercard:reopened', () => handler()),
  saveLayout: (name: string) => invoke<void>('layout_save', { name }),
  applyLayout: (name: string) => invoke<void>('layout_apply', { name }),
  deleteLayout: (name: string) => invoke<void>('layout_delete', { name }),
};
