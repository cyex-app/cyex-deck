// U9 Which chats have news, by `account/login`. Pure, so it's testable.
import type { RoomUnread } from '../../ipc/bindings/RoomUnread';

export type UnreadRooms = Record<string, Pick<RoomUnread, 'level' | 'mentions' | 'color'>>;

/** `now` after what Rust said, oldest first: the last word about a chat counts. */
export function unreadAfter(now: UnreadRooms, said: readonly RoomUnread[]): UnreadRooms {
  const next = { ...now };
  for (const r of said) {
    const key = `${r.account ?? ''}/${r.login}`;
    if (r.level === 'seen') delete next[key];
    else next[key] = { level: r.level, mentions: r.mentions, color: r.color };
  }
  return next;
}
