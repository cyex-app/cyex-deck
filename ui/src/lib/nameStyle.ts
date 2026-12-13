// V115-09 How a Twitch name shows under the Names setting (`chat.names`); the pure part, shared by chat and the rest of the app.

import type { NameStyle } from '../ipc/bindings/NameStyle';
import { sameName } from './names.ts';

export interface Who {
  login: string;
  display: string;
}

export interface ShownName {
  name: string;
  /** Shown dimmed in brackets after the name; only when it differs beyond letter case. */
  extra?: string;
}

/** The display name is something other than the login in another letter case (no login: nothing to compare). */
export function isLocalized(w: Who): boolean {
  return !!w.login && !sameName(w.login, w.display);
}

/** One of: display, display (login), login, login (display). A case-only difference shows the display name as cased, once. */
export function styledName(w: Who, style: NameStyle): ShownName {
  const localized = isLocalized(w);
  switch (style) {
    case 'display':
      return { name: w.display || w.login };
    case 'displayLogin':
      return localized ? { name: w.display, extra: w.login } : { name: w.display || w.login };
    case 'username':
      return { name: localized ? w.login : w.display || w.login };
    case 'usernameDisplay':
      return localized ? { name: w.login, extra: w.display } : { name: w.display || w.login };
  }
}

/** The whole text on one line, brackets included: for tooltips and plain-text places. */
export function styledText(w: Who, style: NameStyle): string {
  const s = styledName(w, style);
  return s.extra ? `${s.name} (${s.extra})` : s.name;
}
