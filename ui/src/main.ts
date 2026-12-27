import { getCurrentWindow } from '@tauri-apps/api/window';
import { mount } from 'svelte';

import './design/tokens.css';
import './design/emotes.css';
import './design/loops.css';
import './design/picked.css';
import './design/fonts.css';
import { applyCachedTheme } from './design/theme';
import { freezeHold } from './features/player/freezeHold.svelte';
import { askResume } from './features/tabs/resume.svelte';
import { tabs } from './features/tabs/tabs.svelte';
import { chatxIpc } from './ipc/chatx';
import { accounts } from './lib/accounts.svelte';
import { showCrashNote } from './lib/crashNote';
import { showKeyringNote } from './lib/keyringNote';
import { startDiagnostics } from './lib/debugRecord.svelte';
import { installFindBlock } from './lib/findKey';
import { loadPlatform, platform } from './lib/platform';
import { settings } from './lib/settings.svelte';
import { currentWindow } from './lib/window.svelte';

const panelRoute = /^#\/panel\/(.+)$/.exec(location.hash)?.[1];
// U7 Overlays are see-through and always dark: light text with an outline reads on anything.
if (panelRoute?.startsWith('overlay')) document.documentElement.classList.add('overlay');

applyCachedTheme();
installFindBlock();
// Each window loads only its own view (a pop-out or overlay doesn't parse the main window's),
// fetched while the settings load.
const panelView = panelRoute ? import('./app/PanelApp.svelte') : null;
const mainView = panelRoute ? null : import('./app/App.svelte');
async function start(): Promise<void> {
  // L4 The flags first: rows and URLs read them as soon as a view mounts.
  await Promise.all([loadPlatform(), settings.load(), currentWindow.init(), accounts.load(), tabs.load()]);
  // L90 CSS asks the system by attribute (WebKitGTK floors line heights; see --lh in tokens.css).
  document.documentElement.dataset.os = platform.os;
  // L146 Before any player mounts.
  await freezeHold.load();

  const target = document.getElementById('app')!;
  // V116-42 The debug report's watchers, only while Record diagnostics is on.
  startDiagnostics();

  // C17 Translations go to the Windows language unless Settings says otherwise.
  if (!panelRoute) chatxIpc.setLanguage(navigator.language).catch(() => {});
  // V107-R12 Once after a crash, in the main window.
  if (!panelRoute && currentWindow.isMain) {
    void showCrashNote();
    void showKeyringNote();
    // V108-N21 And which tabs to bring back, before any tab mounts.
    await askResume();
  }

  if (panelView) mount((await panelView).default, { target, props: { route: decodeURIComponent(panelRoute!) } });
  else mount((await mainView!).default, { target });
}

// A failed start (an IPC call refused, a view that won't load) says so instead of leaving
// the window empty.
start().catch((e: unknown) => {
  console.error('start', e);
  // The window has no title bar of its own yet, so the note brings its own Close.
  const box = document.createElement('div');
  box.className = 'start-failed';
  const note = document.createElement('p');
  note.textContent = 'cyex deck couldn’t start this window. Close it and try again.';
  const close = document.createElement('button');
  close.textContent = 'Close';
  close.onclick = () => void getCurrentWindow().close();
  box.append(note, close);
  (document.getElementById('app') ?? document.body).replaceChildren(box);
});
