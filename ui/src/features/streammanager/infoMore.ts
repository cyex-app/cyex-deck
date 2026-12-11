// V114-16 The info card's "More" fold: tags, language, content classification labels and
// branded content. Pure parts only; the card sends what changed.

import type { LabelChange } from '../../ipc/bindings/LabelChange';

/** Twitch's content classification labels, in the order Twitch lists them. */
export const LABELS: { id: string; label: string }[] = [
  { id: 'DebatedSocialIssuesAndPolitics', label: 'Politics and social issues' },
  { id: 'DrugsIntoxication', label: 'Drugs and intoxication' },
  { id: 'Gambling', label: 'Gambling' },
  { id: 'ProfanityVulgarity', label: 'Profanity and vulgarity' },
  { id: 'SexualThemes', label: 'Sexual themes' },
  { id: 'ViolentGraphic', label: 'Violent and graphic' },
];

/** Twitch sets this one from the category; it can be shown but not written (Helix ignores it). */
export const READ_ONLY_LABEL = { id: 'MatureGame', label: 'Mature-rated game' };

/** The stream languages Twitch takes, by their two-letter code. */
export const LANGUAGES: { value: string; label: string }[] = [
  ['en', 'English'], ['ar', 'Arabic'], ['bg', 'Bulgarian'], ['cs', 'Czech'], ['da', 'Danish'],
  ['de', 'German'], ['el', 'Greek'], ['es', 'Spanish'], ['fi', 'Finnish'], ['fr', 'French'],
  ['hi', 'Hindi'], ['hu', 'Hungarian'], ['id', 'Indonesian'], ['it', 'Italian'], ['ja', 'Japanese'],
  ['ko', 'Korean'], ['nl', 'Dutch'], ['no', 'Norwegian'], ['pl', 'Polish'], ['pt', 'Portuguese'],
  ['ro', 'Romanian'], ['ru', 'Russian'], ['sk', 'Slovak'], ['sv', 'Swedish'], ['th', 'Thai'],
  ['tr', 'Turkish'], ['vi', 'Vietnamese'], ['zh', 'Chinese'], ['other', 'Other'],
].map(([value, label]) => ({ value, label }));

export const MAX_TAGS = 10;
export const TAG_MAX = 25;

/** A typed tag: no `#`, no spaces or symbols (Twitch takes letters and digits). */
export function tidyTag(raw: string): string {
  return raw.replace(/^#+/, '').replace(/[^\p{L}\p{N}]/gu, '').slice(0, TAG_MAX);
}

/** The list with `raw` added; the same list when it's empty, a copy or the 10th+ tag. */
export function addTag(tags: readonly string[], raw: string): string[] {
  const t = tidyTag(raw);
  if (!t || tags.length >= MAX_TAGS || tags.some((x) => x.toLowerCase() === t.toLowerCase())) return [...tags];
  return [...tags, t];
}

export const sameList = (a: readonly string[], b: readonly string[]) => a.length === b.length && a.every((x, i) => x === b[i]);

/** Labels that differ between what's saved and what's picked, as Twitch takes them. Null: none. */
export function labelChanges(saved: readonly string[], picked: readonly string[]): LabelChange[] | null {
  const out: LabelChange[] = [];
  for (const { id } of LABELS) {
    const was = saved.includes(id);
    const now = picked.includes(id);
    if (was !== now) out.push({ id, isEnabled: now });
  }
  return out.length ? out : null;
}

/** The language select's value: Twitch's code when we list it, else "other". */
export function languageValue(code: string): string {
  const c = code.toLowerCase();
  return LANGUAGES.some((l) => l.value === c) ? c : 'other';
}
