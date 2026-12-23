// V118-34 Offline screens, the part without a page: what shows, and which file.

import type { OfflineFile } from '../../ipc/bindings/OfflineFile';
import type { OfflineScreen } from '../../ipc/bindings/OfflineScreen';
import type { OfflineScreens } from '../../ipc/bindings/OfflineScreens';

/** `clip` plays by itself, `ask` is the poster with a play button, `still` the poster alone. */
export type Showing = 'none' | 'still' | 'ask' | 'clip';

export function showing(screen: OfflineScreen | null, setting: OfflineScreens, reduced: boolean, failed: boolean): Showing {
  if (!screen || setting === 'off') return 'none';
  const still = screen.poster ? 'still' : 'none';
  if (setting === 'still' || !screen.files.length || failed) return still;
  if (!screen.flashing && !reduced) return 'clip';
  // Without a poster there is nothing to press play on.
  return screen.poster ? 'ask' : 'none';
}

/** 4K only on a player wider than this, in real pixels. */
export const WIDE_PLAYER = 2200;

/** A file's picture: fitted inside its 16:9 box, never enlarged. */
export function fileSize(screen: OfflineScreen, tier: number): { width: number; height: number } {
  const scale = Math.min(1, (tier * 16) / 9 / screen.width, tier / screen.height);
  return { width: Math.round(screen.width * scale), height: Math.round(screen.height * scale) };
}

/** The smallest file that covers the picture as drawn in `box` (real pixels), 1080 at most;
 *  a larger one only on a wide player that `smooth` says plays it well. Files: smallest first. */
export async function pickFile(
  screen: OfflineScreen,
  box: { width: number; height: number },
  smooth: (f: OfflineFile) => Promise<boolean>,
): Promise<OfflineFile | null> {
  const drawn = Math.min(box.width, (box.height * screen.width) / screen.height);
  const usual = screen.files.filter((f) => f.height <= 1080);
  const covers = usual.find((f) => fileSize(screen, f.height).width >= drawn - 2);
  if (covers) return covers;
  const large = box.width > WIDE_PLAYER ? screen.files.find((f) => f.height > 1080) : undefined;
  if (large && (await smooth(large))) return large;
  return usual[usual.length - 1] ?? null;
}

/** Whether this PC says it plays the file smoothly; no when it can't tell. */
export async function playsSmoothly(screen: OfflineScreen, file: OfflineFile, media: MediaCapabilities | undefined = navigator.mediaCapabilities): Promise<boolean> {
  try {
    const video = { contentType: 'video/mp4; codecs="avc1.640033"', ...fileSize(screen, file.height), bitrate: 16_000_000, framerate: 30 };
    const info = await media?.decodingInfo({ type: 'file', video });
    return !!info && info.supported && info.smooth;
  } catch {
    return false;
  }
}
