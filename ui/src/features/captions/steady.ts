// V118-36 Captions that can be read while they grow: a word shows once the engine is done with it,
// and words on screen only change when the engine really changed its mind.

/** Seconds without news after which a held word shows anyway. */
export const REST = .7;
/** V118-50 The same for lines that are rewritten as a whole every 2,25 s: they only get calm if a rest
 *  is longer than that. And the most such a line stands still while news comes. */
export const LONG_REST = 2.5, STANDS = 4;
/** Translations. V119-23 Spanish isn't any more: its new model adds words like the others. */
export const rewritten = (e: { spoken?: string; shown?: string }) => !!e.shown && !!e.spoken && e.shown !== e.spoken;

const words = (s: string) => s.match(/\S+/gu) ?? [];
function common(a: string[], b: string[]) {
  let n = 0;
  while (n < a.length && n < b.length && a[n] === b[n]) n++;
  return n;
}

export function steady() {
  let raw: string[] = [], shown: string[] = [];
  return {
    /** The next revision of an unfinished line. `anew` (`rewritten`): every revision is a new sentence, so
     *  only words that two of them agree on count; else all but the last word, which may be half. */
    next(text: string, anew: boolean) {
      const now = words(text);
      const sure = anew ? common(raw, now) : Math.max(0, now.length - 1);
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
/** V119-34 A wait that is over: the word is there at once. */
const THERE = -1;

/** V119-34 A line whose start is still the same: a word further on was corrected, or its end went to
 *  the next line. */
function kin(was: string[], now: string[]) {
  return common(was, now) * 2 >= Math.min(was.length, now.length);
}

/** The rows for `lines` after `rows`. New words follow one another instead of all at once. V119-34
 *  Words that were on screen don't fade in again, wherever they are now. */
export function rows(old: Row[], lines: string[]): Row[] {
  const text = (r: Row) => r.words.map((w) => w.text).join(' ');
  const up = rolled(old.map(text), lines);
  let id = old.reduce((n, r) => Math.max(n, r.id), 0);
  const fresh: Row['words'] = [];
  const before = old.slice(up).flatMap((r) => r.words.map((w) => w.text));
  let at = 0;
  const next = lines.map((line, i): Row => {
    const was = old[i + up], now = line.split(' '), same = was && (line.startsWith(text(was)) || kin(was.words.map((w) => w.text), now));
    return { id: same ? was.id : ++id, words: now.map((w, k) => {
      const had = same ? was.words[k] : undefined, stood = before[at++] === w;
      // V118-44 The last one may have grown: half a word, or a full stop.
      if (had) return had.text === w ? had : { text: w, wait: had.wait };
      if (stood) return { text: w, wait: THERE };
      const word = { text: w, wait: fresh.length };
      fresh.push(word);
      return word;
    }) };
  });
  const gap = Math.min(STAGGER, SPREAD / Math.max(1, fresh.length - 1));
  for (const w of fresh) w.wait *= gap;
  return next;
}

/** How many lines the text moved up since `before`; 0 when it only grew or was replaced. */
export function rolled(before: string[], after: string[]) {
  if (!after.length || !before.length || after[0].startsWith(before[0])) return 0;
  return Math.max(0, before.findIndex((l, i) => i > 0 && after[0].startsWith(l)));
}
