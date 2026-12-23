// V118-36 Captions that can be read while they grow: a word shows once the engine is done with it,
// and words on screen only change when the engine really changed its mind.

/** Seconds without news after which a held word shows anyway. */
export const REST = .7;

const words = (s: string) => s.match(/\S+/gu) ?? [];
function common(a: string[], b: string[]) {
  let n = 0;
  while (n < a.length && n < b.length && a[n] === b[n]) n++;
  return n;
}

export function steady() {
  let raw: string[] = [], shown: string[] = [];
  return {
    /** The next revision of an unfinished line. `translated`: every revision is a new sentence, so
     *  only words that two of them agree on count; else all but the last word, which may be half. */
    next(text: string, translated: boolean) {
      const now = words(text);
      const sure = translated ? common(raw, now) : Math.max(0, now.length - 1);
      raw = now;
      if (common(shown, now) === shown.length) shown = now.slice(0, Math.max(sure, shown.length));
      else if (sure >= shown.length || !now.length) shown = now.slice(0, sure);
      return shown.join(' ');
    },
    /** Nothing new for a while: all of it. */
    rest() { shown = raw; return shown.join(' '); },
  };
}

/** A line on screen: it keeps its id while it grows and moves up, so only new words are new. */
export interface Row { id: number; words: { text: string; wait: number }[] }

/** Seconds between two words that came together, and the most the last of them waits. */
const STAGGER = .09, SPREAD = .4;

/** The rows for `lines` after `rows`. New words follow one another instead of all at once. */
export function rows(old: Row[], lines: string[]): Row[] {
  const text = (r: Row) => r.words.map((w) => w.text).join(' ');
  const up = rolled(old.map(text), lines);
  let id = old.reduce((n, r) => Math.max(n, r.id), 0), fresh = 0;
  const next = lines.map((line, i): Row => {
    const was = old[i + up], same = was && line.startsWith(text(was));
    return { id: same ? was.id : ++id, words: line.split(' ').map((w, k) => (same && was.words[k]) || { text: w, wait: fresh++ }) };
  });
  const gap = Math.min(STAGGER, SPREAD / Math.max(1, fresh - 1));
  const kept = new Set(old.flatMap((r) => r.words));
  for (const r of next) for (const w of r.words) if (!kept.has(w)) w.wait *= gap;
  return next;
}

/** How many lines the text moved up since `before`; 0 when it only grew or was replaced. */
export function rolled(before: string[], after: string[]) {
  if (!after.length || !before.length || after[0].startsWith(before[0])) return 0;
  return Math.max(0, before.findIndex((l, i) => i > 0 && after[0].startsWith(l)));
}
