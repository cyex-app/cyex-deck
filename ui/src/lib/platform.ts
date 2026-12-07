// L4 What this system can do (`platform_info`): loaded once at start, before any view
// mounts. Settings rows and menus for a feature that's `false` are not shown. Until it has
// loaded (and in tests) it reads as Windows with everything on.

import { systemIpc } from '../ipc/system.ts';
import type { Platform } from '../ipc/bindings/Platform';

export type { Platform };

/** Feature flags a view may ask for (`Row needs="tray"`). */
export type PlatformFlag = Exclude<keyof Platform, 'os' | 'wayland'>;

export const WINDOWS: Platform = {
  os: 'windows',
  wayland: false,
  tray: true,
  globalHotkeys: true,
  taskbarRoom: true,
  outputDevices: true,
  audioSessionNames: true,
  toastButtons: true,
  thumbnails: true,
  lowMemory: true,
  viewTransitions: true,
};

export const platform: Platform = { ...WINDOWS };

/** Reads the flags from Rust into `platform`. A failed call keeps the Windows defaults. */
export async function loadPlatform(): Promise<void> {
  try {
    Object.assign(platform, await systemIpc.platform());
  } catch {
    // Keep the defaults: every row shows, as on Windows.
    return;
  }
  // L72 Linux: the tray can come up after start (GNOME's tray host starts late or comes
  // back after an unlock); rows read the flags when they mount.
  if (platform.os === 'linux') systemIpc.onPlatform((p) => Object.assign(platform, p)).catch(() => {});
}

/** L56 Text that names the system: the Windows words, or the Linux ones. */
export function sysWord(windows: string, linux: string): string {
  return platform.os === 'linux' ? linux : windows;
}

/** Whether the feature `flag` is there; no flag means always. */
export function has(flag: PlatformFlag | undefined): boolean {
  return flag === undefined || platform[flag];
}
