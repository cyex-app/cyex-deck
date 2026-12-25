// V108-N09 What a key does while the suggestion list is open. Pure, so it can be tested.

export type SuggestKey =
  | { do: 'move'; index: number }
  /** V118-92 This one goes in the box, and the list stays for the next Tab. */
  | { do: 'fill'; index: number }
  | { do: 'pick' }
  | { do: 'close' };

export interface KeyInfo {
  key: string;
  shift: boolean;
  ctrl: boolean;
}

/** `null`: the key is not for the suggestions (the box handles it). Up and Down move, Enter picks,
 * Esc closes. V118-92 Tab fills in the marked one (Shift+Tab the one before); from then on it goes
 * through the list, round and round (`tabComplete`). `arg`: a command or its argument: Enter sends
 * what is typed, only a click or Tab fills (V1051-05). */
export function suggestKey(k: KeyInfo, index: number, count: number, arg = false): SuggestKey | null {
  if (count <= 0) return null;
  const at = (d: number) => (((index + d) % count) + count) % count;
  if (k.key === 'Escape') return { do: 'close' };
  if (k.key === 'ArrowDown') return { do: 'move', index: at(1) };
  if (k.key === 'ArrowUp') return { do: 'move', index: at(-1) };
  if (k.key === 'Tab') return arg ? { do: 'pick' } : { do: 'fill', index: at(k.shift ? -1 : 0) };
  if (k.key === 'Enter' && !k.ctrl && !arg) return { do: 'pick' };
  return null;
}
