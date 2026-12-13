// The hotkey actions and their default combos (S2). Pure data, so tests can import it.

export const ACTIONS = {
  'nav.home': { label: 'Go to home', default: 'Ctrl+1' },
  'nav.discover': { label: 'Go to discover', default: 'Ctrl+2' },
  'nav.miner': { label: 'Go to the miner', default: 'Ctrl+3' },
  'nav.streamManager': { label: 'Go to the stream manager', default: 'Ctrl+4' },
  'nav.whispers': { label: 'Go to whispers', default: 'Ctrl+5' },
  'nav.stats': { label: 'Go to stats', default: 'Ctrl+6' }, // V115-ST5
  'settings.open': { label: 'Open settings', default: 'Ctrl+,' },
  'window.pin': { label: 'Pin window on top', default: 'Ctrl+Shift+P' },
  'tabs.switcher': { label: 'Go to a tab or channel', default: 'Ctrl+K' },
  'tabs.new': { label: 'Add a tab', default: 'Ctrl+T' },
  'tabs.close': { label: 'Close the tab', default: 'Ctrl+W' },
  'tabs.reopen': { label: 'Reopen closed tab', default: 'Ctrl+Shift+T' },
  'tabs.next': { label: 'Next tab', default: 'Ctrl+Tab' },
  'tabs.prev': { label: 'Previous tab', default: 'Ctrl+Shift+Tab' },
  'tabs.moveLeft': { label: 'Move the tab left', default: 'Ctrl+Shift+PageUp' },
  'tabs.moveRight': { label: 'Move the tab right', default: 'Ctrl+Shift+PageDown' },
  // V110-N7 F5 and Ctrl+R used to reload the whole page (WebView2); now they reload chats and players.
  'tab.reload': { label: 'Reload this tab', default: 'F5' },
  'tabs.reloadAll': { label: 'Reload all tabs', default: 'Ctrl+R' },
  'tabs.onlyLive': { label: 'Only live tabs on or off', default: 'Ctrl+Shift+L' },
  'tabs.lock': { label: 'Lock tabs on or off', default: '' },
  'player.playPause': { label: 'Play or pause', default: 'Space' },
  'player.mute': { label: 'Mute', default: 'M' },
  'player.fullscreen': { label: 'Fullscreen', default: 'F' },
  'player.back': { label: 'Go back', default: 'ArrowLeft' },
  'player.forward': { label: 'Go forward', default: 'ArrowRight' },
  'player.live': { label: 'Go to live', default: 'Shift+ArrowRight' },
  'player.volumeUp': { label: 'Volume up', default: 'ArrowUp' },
  'player.volumeDown': { label: 'Volume down', default: 'ArrowDown' },
  'player.back2': { label: 'Go back, second key', default: 'J' },
  'player.playPause2': { label: 'Play or pause, second key', default: 'K' },
  'player.forward2': { label: 'Go forward, second key', default: 'L' },
  'view.theatre': { label: 'Theatre mode', default: 'Alt+T' },
  'chat.search': { label: 'Search this chat', default: 'Ctrl+F' },
  'chat.searchAll': { label: 'Search every chat', default: 'Ctrl+Shift+F' },
  // V108-F54 Pick a chat line without the mouse: Reply and Pin, Enter / R / P / M on it.
  'chat.lineUp': { label: 'Select the line above', default: 'Alt+ArrowUp' },
  'chat.lineDown': { label: 'Select the line below', default: 'Alt+ArrowDown' },
  'chat.similar': { label: 'Hide or show near-duplicates', default: 'Ctrl+H' },
  'zoom.in': { label: 'Zoom in', default: 'Ctrl+=' },
  'zoom.out': { label: 'Zoom out', default: 'Ctrl+-' },
  'zoom.reset': { label: 'Reset zoom', default: 'Ctrl+0' },
  // V110-N4 WebView2's own Ctrl+F5 never reached the app while Settings was open; this binds it.
  'app.reload': { label: 'Reload the app', default: 'Ctrl+F5' },
  'global.show': { label: 'Show or hide cyex deck', default: '', global: true },
  'global.streamer': { label: 'Streamer mode on or off', default: '', global: true },
  'global.clickThrough': { label: 'Overlay click-through on or off', default: '', global: true },
} as const satisfies Record<string, { label: string; default: string; global?: boolean }>;

/** V108-S1 The settings sheet is open: only these keys reach the tabs and players behind it. */
export const OVER_SHEET: ReadonlySet<string> = new Set(['settings.open', 'nav.whispers', 'tabs.switcher', 'zoom.in', 'zoom.out', 'zoom.reset', 'app.reload', 'tab.reload', 'tabs.reloadAll']);
// V110-N7 tab.reload and tabs.reloadAll are listed so the sheet never lets WebView2 reload the page
// on F5 / Ctrl+R; they do nothing while the sheet is open (the tabs are behind it).

/** V110-N4 The headings of the Hotkeys page, in order. */
export const HOTKEY_GROUPS = ['Navigation', 'Tabs', 'Player', 'Chat', 'View'] as const;
export type HotkeyGroup = (typeof HOTKEY_GROUPS)[number];

export function hotkeyGroup(id: string): HotkeyGroup {
  const head = id.split('.')[0];
  if (head === 'nav' || id === 'settings.open') return 'Navigation';
  if (head === 'tabs' || head === 'tab') return 'Tabs';
  if (head === 'player') return 'Player';
  if (head === 'chat') return 'Chat';
  return 'View';
}

/** S2 An action's combo: its override, else its default. Empty = unbound. A default that
 * another action was rebound to stays with that action, so a new default (V106-06) never
 * takes a combo the user already uses. */
export function resolveBinding(id: keyof typeof ACTIONS, overrides: Readonly<Record<string, string | null>> = {}): string {
  const own = overrides[id];
  if (own != null) return own;
  const fallback: string = ACTIONS[id].default;
  if (!fallback) return '';
  const taken = Object.entries(overrides).some(([other, combo]) => other !== id && combo === fallback);
  return taken ? '' : fallback;
}

/** V107-N6a The same key on other layouts: Ctrl++ (numpad, German "+") and Ctrl+Shift++
 * (US "+") count as Ctrl+= when nothing is bound to them, like a browser's zoom in. */
const ALIASES: Readonly<Record<string, string>> = { 'Ctrl++': 'Ctrl+=', 'Ctrl+Shift++': 'Ctrl+=' };

export function comboAlias(combo: string): string | undefined {
  return ALIASES[combo];
}

/** V110-F81 Actions where holding the key should keep firing: seeking, volume, line picking,
 *  tab stepping and zoom. Everything else is a toggle (play, mute, fullscreen, panels) and runs
 *  once per press, so a held key doesn't flip it at the OS repeat rate. */
const REPEATABLE: ReadonlySet<string> = new Set([
  'player.back',
  'player.forward',
  'player.back2',
  'player.forward2',
  'player.volumeUp',
  'player.volumeDown',
  'chat.lineUp',
  'chat.lineDown',
  'tabs.next',
  'tabs.prev',
  'tabs.moveLeft',
  'tabs.moveRight',
  'zoom.in',
  'zoom.out',
]);

/** Whether an auto-repeat keydown may run the action. A first press always may. */
export function repeatAllowed(id: string, repeat: boolean): boolean {
  return !repeat || REPEATABLE.has(id);
}

/** V110-F81 AltGr (Ctrl+Alt on Windows) means a character is being typed (@, €, { on German or
 *  Polish layouts), not a Ctrl+Alt shortcut. */
export function typesChar(e: { getModifierState?: (key: string) => boolean }): boolean {
  return !!e.getModifierState?.('AltGraph');
}

const KEY_LABELS: Record<string, string> = {
  ArrowLeft: '←',
  ArrowRight: '→',
  ArrowUp: '↑',
  ArrowDown: '↓',
  PageUp: 'Page up',
  PageDown: 'Page down',
  Escape: 'Esc',
};

/** V110-F81 One key of a combo as people read it. */
export function keyLabel(key: string): string {
  return KEY_LABELS[key] ?? key;
}
