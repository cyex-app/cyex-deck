// V119-24 Emoji in the look of Twitter (Twemoji), Google (Noto) or Microsoft (Fluent). All ship with
// the app (ui/public/twemoji, ui/public/emoji, licences there), made by tools/emoji/build.mjs and named
// like Twemoji's. What a style has no picture for is known beforehand (missing.ts) and drawn as Twitter's.
import type { EmojiStyle } from '../../../ipc/bindings/EmojiStyle';
import { MISSING } from './missing.ts';
import { twemojiName, twemojiUrl } from './twemoji.ts';

const sets: Partial<Record<EmojiStyle, ReadonlySet<string>>> = {};

function lacks(style: Exclude<EmojiStyle, 'twitter'>, name: string): boolean {
  return (sets[style] ??= new Set(MISSING[style].split(' '))).has(name);
}

/** The picture's address in `style`, or null when there is nothing to draw. */
export function emojiUrl(char: string, style: EmojiStyle): string | null {
  if (style !== 'google' && style !== 'microsoft') return twemojiUrl(char);
  const name = twemojiName(char);
  if (!name || lacks(style, name)) return twemojiUrl(char);
  return `/emoji/${style}/${name}.webp`;
}
