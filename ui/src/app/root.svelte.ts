// Effects every window runs: theme, accent, chat font (with added font files, V101-10)
// and the pinned message's size (V105-03) follow the settings; emote size (E3), still
// pictures while unfocused (E2), streamer mode (U4), who wears what (1.37-1.39), plugins (S5), media keys (V101-29), our own menu in place
// of the browser's (V101-30), smooth scrolling (V103-11) and picture scale (V105-08).

import { untrack } from 'svelte';

import { applyAppearance } from '../design/theme';
import { looks } from '../features/emotes/looks.svelte';
import { align } from '../features/emotes/phase';
import { useMediaSession } from '../features/player/media.svelte';
import { emotesIpc } from '../ipc/emotes';
import { systemIpc } from '../ipc/system';
import { plugins } from '../features/plugins/plugins.svelte';
import { watchFirstTab } from '../features/tabs/focusChat';
import { density } from '../lib/density.svelte';
import { redrawLines } from '../lib/redrawLines';
import { focus } from '../lib/focus.svelte';
import { onShown } from '../lib/awake';
import { startFrameWatch } from '../lib/frameWatch';
import { step, stepsOfMain } from '../lib/steps';
import { guardLinks } from '../lib/linkGuard';
import { startMemTrim } from '../lib/memTrim';
import { guardNativeMenu } from '../lib/nativeMenu';
import { settings } from '../lib/settings.svelte';
import { setSevenTvCdn, watchImages } from '../lib/sevenTvCdn';
import { startSmoothScroll } from '../lib/smoothScroll';
import { streamer } from '../lib/streamer.svelte';
import { currentWindow } from '../lib/window.svelte';

export function useRootEffects(): void {
  $effect(() => {
    // V108-P1 Rust paints from its saved copy, so this waits for each save to land.
    void settings.saved('appearance');
    void applyAppearance(settings.v.appearance);
  });

  $effect(() => {
    const { chatFontFamily, chatFontSize, pinnedSizeStep } = settings.v.general;
    const style = document.documentElement.style;
    style.setProperty('--chat-font', chatFontFamily ? `"${chatFontFamily}", var(--font-ui)` : 'var(--font-ui)');
    style.setProperty('--chat-size', `${chatFontSize}px`);
    style.setProperty('--pinned-step', `${pinnedSizeStep}px`);
  });


  // V118-94 The first Tab after a click goes to the chat box.
  $effect(() => watchFirstTab());

  $effect(() => {
    document.documentElement.style.setProperty('--emote-scale', String(settings.v.chat.emoteSize / 100));
  });

  // V113-25 Lines off screen draw once at the new sizes.
  $effect(() => {
    void [settings.v.chat.emoteSize, settings.v.chat.emoteText, settings.v.chat.emoteSameHeight, settings.v.general.chatFontSize];
    untrack(() => redrawLines());
  });

  // V119-24 The text boxes' emoji font (fonts.css).
  $effect(() => {
    document.documentElement.dataset.emojiStyle = settings.v.chat.emojiStyle;
  });

  // V113-26 Text next to a taller emote: on its bottom edge or centred (Line.svelte, emotes.css).
  $effect(() => {
    document.documentElement.dataset.emoteText = settings.v.chat.emoteText;
    // V113-27 Twitch and BTTV as tall as the others (emotes.css).
    document.documentElement.toggleAttribute('data-emote-same', settings.v.chat.emoteSameHeight);
  });

  // V107-R6 The outline under paints in light themes (emotes.css).
  $effect(() => {
    document.documentElement.toggleAttribute('data-paint-outline', settings.v.chat.paints.outlineLight);
  });

  $effect(() => {
    document.documentElement.classList.toggle('still', focus.still);
    // V105-08 Modifiers paused while unfocused resume in step.
    if (!focus.still) align(document);
  });

  // V107-H1 A hidden window: moving modifiers and line effects rest, in step again when it shows.
  $effect(() => {
    // V108-N22 "Pause animations when hidden" can keep them moving.
    const asleep = !focus.visible && settings.v.player.pauseHidden;
    document.documentElement.classList.toggle('asleep', asleep);
    if (!asleep && !untrack(() => focus.still)) align(document);
  });

  $effect(() => guardNativeMenu());
  // V110-F83 A link nobody routed never takes the window away.
  $effect(() => guardLinks());
  // V116-33 Settings always glide; Smooth scrolling adds every other area.
  $effect(() => startSmoothScroll(settings.v.general.smoothScroll));
  $effect(() => focus.start());
  $effect(() => density.start());
  $effect(() => streamer.start());
  // V116-16 7TV pictures from the host picked in settings; a mirror miss tries 7TV's copy.
  $effect(() => watchImages());
  let cdnMock = $state<string | null>(null);
  emotesIpc.cdnMock().then((m) => (cdnMock = m), () => {});
  $effect.pre(() => setSevenTvCdn(settings.v.chat.seventvCdn, cdnMock));
  $effect(() => looks.start());
  $effect(() => plugins.start());
  // L2 A full garbage collection now and then while idle (Rust keeps it to one per 5 min).
  $effect(() => startMemTrim(systemIpc.trimMemory));
  // V110-F02 The main window tells Rust it still draws (the frame watchdog).
  $effect(() => (currentWindow.isMain ? startFrameWatch(systemIpc.frame) : undefined));
  if (currentWindow.isMain) stepsOfMain();
  $effect(() => onShown((hidden) => step('shown', hidden ? 0 : 1)));
  useMediaSession();
}
