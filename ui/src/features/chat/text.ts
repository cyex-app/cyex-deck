import type { Fragment } from '../../ipc/bindings/Fragment';
import type { Layer } from '../../ipc/bindings/Layer';

const layerNames = (stack: Layer[]) => stack.map((l) => ` ${l.name}${l.post ?? ''}`).join('');

/** A message body as plain text, e.g. for reply previews. */
export function plainText(body: Fragment[]): string {
  return body
    .map((f) => {
      switch (f.t) {
        case 'text':
        case 'mention':
        case 'channel':
        case 'link':
          return f.text;
        case 'emote':
          // V117-27 The zero-width emotes on it too: copying "KEKW RainTime" gave "KEKW".
          return f.name + layerNames(f.stack ?? []);
        case 'emoji':
          // V117-27 The emoji, then the emotes on it.
          return f.text + layerNames(f.stack);
        case 'cheer':
          return `${f.prefix}${f.amount}`;
        case 'gif':
          return 'GIF';
        case 'span':
          return f.text;
        case 'image':
          return f.alt;
        case 'break':
          return '\n';
      }
    })
    .join('');
}
