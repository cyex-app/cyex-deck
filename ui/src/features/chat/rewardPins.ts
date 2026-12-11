// V114-29 Favourite rewards, pinned per channel to the top of the rewards menu. Kept in this
// browser storage like the chat drafts; the rewards' ids are Twitch's and stay the same.

export const PINS_KEY = 'cyex.rewardPins';
const CHANNELS = 200;
const PER_CHANNEL = 30;

type Store = Pick<Storage, 'getItem' | 'setItem'>;
type Pins = Record<string, string[]>;

function disk(): Store | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage;
  } catch {
    return null;
  }
}

function readAll(store: Store | null): Pins {
  try {
    const v: unknown = JSON.parse(store?.getItem(PINS_KEY) ?? '{}');
    if (!v || typeof v !== 'object' || Array.isArray(v)) return {};
    const out: Pins = {};
    for (const [k, ids] of Object.entries(v)) {
      if (Array.isArray(ids)) out[k] = ids.filter((i): i is string => typeof i === 'string').slice(0, PER_CHANNEL);
    }
    return out;
  } catch {
    return {};
  }
}

/** The ids pinned in a channel's menu. */
export function pinsOf(login: string, store: Store | null = disk()): string[] {
  return readAll(store)[login.toLowerCase()] ?? [];
}

/** Pins or unpins `id` and saves; returns the channel's pins now. The oldest channel goes first past the cap. */
export function togglePin(login: string, id: string, store: Store | null = disk()): string[] {
  const all = readAll(store);
  const key = login.toLowerCase();
  const had = all[key] ?? [];
  const next = had.includes(id) ? had.filter((i) => i !== id) : [...had, id].slice(-PER_CHANNEL);
  delete all[key];
  if (next.length) all[key] = next;
  const keys = Object.keys(all);
  for (const k of keys.slice(0, Math.max(0, keys.length - CHANNELS))) delete all[k];
  const saved = next.length ? { ...all, [key]: next } : all;
  try {
    store?.setItem(PINS_KEY, JSON.stringify(saved));
  } catch {
    // Storage full or off: the pin lasts until the menu closes.
  }
  return next;
}

/** Menu order: what can be redeemed now before what can't, pinned before the rest, cheaper first. */
export function ordered<T extends { id: string; cost: number; reason: string | null }>(items: readonly T[], pins: readonly string[]): T[] {
  const rank = (t: T) => (t.reason ? 2 : 0) + (pins.includes(t.id) ? 0 : 1);
  return [...items].sort((a, b) => rank(a) - rank(b) || a.cost - b.cost);
}

/** Why a reward can't be redeemed, in a few words, or null. `reason` is Twitch's own (off, paused,
 *  out of stock); a cooldown is read from its end time. */
export function whyNot(reason: string | null, cooldownUntil: string | null, now: number): string | null {
  if (reason) return reason;
  const end = cooldownUntil ? Date.parse(cooldownUntil) : NaN;
  if (!Number.isFinite(end) || end <= now) return null;
  const mins = Math.ceil((end - now) / 60_000);
  return mins <= 1 ? 'On cooldown' : `On cooldown, ${mins} min`;
}
