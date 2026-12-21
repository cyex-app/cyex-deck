import type { Layer } from '../../ipc/bindings/Layer';

/** The cache key of one emote's card details: per channel, emote and sender. */
export const cardKey = (login: string, l: Pick<Layer, 'provider' | 'id'>, sender: string | null): string =>
  `${login}/${l.provider}/${l.id}/${sender ?? ''}`;

/** V117-29 The stack's other layers whose details aren't cached yet. They load with the card,
 *  so picking one in "In this stack" shows its details at once. */
export function toPrefetch(stack: Layer[], has: (key: string) => boolean, login: string, sender: string | null): Layer[] {
  return stack.filter((l) => !has(cardKey(login, l, sender)));
}

/** V117-29 What the card shows while a layer's details load: the cached ones, else the ones
 *  already shown, so the card keeps its size instead of dropping to the skeleton and back. */
export function heldInfo<T>(cached: T | undefined, shown: T | null): T | null {
  return cached ?? shown;
}
