// V117-27 An emoji with zero-width emotes on it (Body.svelte, EmojiStack.svelte).
import type { Layer } from '../../ipc/bindings/Layer';
import type { Provider } from '../../ipc/bindings/Provider';

/** What a layer is drawn on: sizes follow the emoji's own height (emotes.css `.on-emoji`), not an emote's. */
export const EMOJI_BASE: Layer = { provider: 'seventv', id: 'emoji', name: '' };

/** The layers still shown (a hidden service or emote drops its layer); none left means the bare emoji. */
export function emojiLayers(stack: readonly Layer[], shows: (provider: Provider, id: string) => boolean): Layer[] {
  return stack.filter((l) => shows(l.provider, l.id));
}

/** The tip: the emoji, then each layer's name. */
export function emojiTip(text: string, layers: readonly Layer[]): string {
  return [text, ...layers.map((l) => l.name)].join(' ');
}

/** V117-32 What a click on an emoji with zero-width emotes opens: the card of its first layer,
 *  with the others in its stack (the emoji itself has no card). */
export function emojiCardJson(layers: readonly Layer[]): string | undefined {
  const [first, ...rest] = layers;
  if (!first) return undefined;
  return JSON.stringify({
    emote: { provider: first.provider, id: first.id, name: first.name, animated: first.animated, size: first.size },
    stack: rest,
  });
}
