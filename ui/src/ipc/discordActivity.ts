import { invoke } from '@tauri-apps/api/core';

import type { DiscordActivityState } from './bindings/DiscordActivityState';
import type { OnAir } from './bindings/OnAir';

export const discordActivityIpc = {
  /** V116-10 What plays in the main window, or null. Rust decides what Discord gets. */
  onAir: (onAir: OnAir | null) => invoke<void>('discord_activity_on_air', { onAir }),
  /** Whether this build can share, the link, and the pause. */
  state: () => invoke<DiscordActivityState>('discord_activity_state'),
  /** The tray's Pause / Resume, from Settings. */
  pause: (paused: boolean) => invoke<DiscordActivityState>('discord_activity_pause', { paused }),
};
