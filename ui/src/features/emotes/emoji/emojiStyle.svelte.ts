// V119-24 The picked emoji style, as one value every emoji on screen reads: it wakes them only when
// the style itself changes.
import type { EmojiStyle } from '../../../ipc/bindings/EmojiStyle';
import { settings } from '../../../lib/settings.svelte';

const style = $derived<EmojiStyle>(settings.v.chat?.emojiStyle ?? 'twitter');

export function emojiStyle(): EmojiStyle {
  return style;
}
