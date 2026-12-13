// V115-09 The Names setting (`chat.names`) applied across the app: call these in a template or a $derived and they follow the setting.

import { settings } from './settings.svelte';
import { styledName, styledText, type ShownName } from './nameStyle.ts';

/** The name and its dimmed bracket part, by the current setting. */
export function whoParts(login: string, display: string): ShownName {
  return styledName({ login, display }, settings.v.chat.names);
}

/** The name alone, no brackets: for tight places (tab labels, titles, messages). */
export function whoName(login: string, display: string): string {
  return whoParts(login, display).name;
}

/** The name with its brackets as one string: for tooltips, titles and text lines. */
export function whoText(login: string, display: string): string {
  return styledText({ login, display }, settings.v.chat.names);
}
