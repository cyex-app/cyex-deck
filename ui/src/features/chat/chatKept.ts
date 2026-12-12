// V113-35 A chat folded away inside its tile (the player's Hide chat, the tab menu, theatre's
// fold) stays loaded out of sight: its room joined, its lines coming in, nothing drawn. Showing
// it again is instant, with no rejoin and no backlog. Its list doesn't scroll or measure meanwhile.

import { getContext, setContext } from 'svelte';

export { chatPlace, type ChatPlace } from './chatPlace';

const KEY = Symbol('chat-kept');

/** The tile's chat says whether it is folded away right now. */
export function setChatKept(get: () => boolean): void {
  setContext(KEY, get);
}

/** True while this chat is loaded but out of sight. Outside a tile it never is. */
export function chatKept(): () => boolean {
  return getContext<(() => boolean) | undefined>(KEY) ?? (() => false);
}

const ASLEEP = Symbol('chat-asleep');

/** V114-M52 The tile's tab is out of sight (asleep or playing out of sight): its chat stays as it was. */
export function setChatAsleep(get: () => boolean): void {
  setContext(ASLEEP, get);
}

/** True while this chat's tab is out of sight. Outside a tile it never is. */
export function chatAsleep(): () => boolean {
  return getContext<(() => boolean) | undefined>(ASLEEP) ?? (() => false);
}
