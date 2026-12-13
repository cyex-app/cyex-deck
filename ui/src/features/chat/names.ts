// Which name a chatter shows under: local nickname (C3), display name or login, either first (C20).

import type { NameStyle } from '../../ipc/bindings/NameStyle';
import type { UserNote } from '../../ipc/bindings/UserNote';
import { type ShownName, styledName, type Who } from '../../lib/nameStyle.ts';

export { isLocalized, type ShownName, type Who } from '../../lib/nameStyle.ts';

// V115-09 The rule itself lives in lib/nameStyle.ts, shared with the rest of the app.
export function shownName(w: Who, style: NameStyle, note?: UserNote): ShownName {
  if (note?.nickname) return { name: note.nickname };
  return styledName(w, style);
}

/** V110-F05 The name a reply header gives its parent: by the Names setting, like a chat line. */
export function replyParentName(r: { parentLogin: string; parentDisplay: string }, style: NameStyle): string {
  return shownName({ login: r.parentLogin || r.parentDisplay, display: r.parentDisplay || r.parentLogin }, style).name;
}
