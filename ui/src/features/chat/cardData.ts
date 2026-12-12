// V114-M50 What an emote's card opens for, kept with its element: the element carries an empty
// `data-emote` (the delegated handlers find it by that) and the JSON is made only when someone
// clicks, instead of a JSON string per emote on screen.

import type { CardTarget } from '../emotes/emotes';
import { cardJson, type EmoteFragment } from './plainLook.ts';
import { readData } from './readData.ts';

type Held = { f: EmoteFragment; giant: boolean };

const held = new WeakMap<Element, Held>();

export function holdCard(el: Element, f: EmoteFragment, giant = false): void {
  held.set(el, { f, giant });
}

/** The card data of an emote element; a `data-emote` with JSON in it still reads. */
export function cardOf(el: HTMLElement): Omit<CardTarget, 'rect'> | undefined {
  const h = held.get(el);
  return readData<Omit<CardTarget, 'rect'>>(h ? cardJson(h.f, h.giant) : el.dataset.emote);
}

/** Svelte action for ChatEmote's wrapper: `use:emoteCard={[f, giant]}`. */
export function emoteCard(el: Element, [f, giant]: [EmoteFragment, boolean]) {
  holdCard(el, f, giant);
  return { update: ([f, giant]: [EmoteFragment, boolean]) => holdCard(el, f, giant) };
}
