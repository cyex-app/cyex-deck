// How a Twitch name shows: the login, with the display name in brackets unless it only differs in letter case.

/** True when the display name is empty or the login in other letter case. */
export function sameName(login: string, displayName: string): boolean {
  return !displayName || displayName.toLowerCase() === login.toLowerCase();
}

/** `xqc` + `xQc` -> `xQc`; `xiaoyou` + `小有` -> `xiaoyou (小有)`. */
export function showName(login: string, displayName: string): string {
  if (sameName(login, displayName)) return displayName || login;
  return `${login} (${displayName})`;
}
