// U8 Names and checks for the theme editor.
import type { Appearance } from '../../ipc/bindings/Appearance';
import type { CustomTheme } from '../../ipc/bindings/CustomTheme';
import type { Theme } from '../../ipc/bindings/Theme';

/** Theme colors (`cyex_core::palette::KEYS`) with the names the editor shows. */
export const COLOR_NAMES: readonly (readonly [string, string])[] = [
  ['bg', 'Background'],
  ['surface', 'Panels'],
  ['elevated', 'Menus and cards'],
  ['border', 'Lines'],
  ['text', 'Text'],
  ['muted', 'Secondary text'],
  ['dim', 'Faint text'],
  ['red', 'Red'],
  ['yellow', 'Yellow'],
  ['green', 'Green'],
  ['cyan', 'Cyan'],
];

const NAMES = new Map(COLOR_NAMES);

/** "Text and Faint text were nudged …" for the colors Rust had to change. */
export function adjustedNote(keys: readonly string[]): string {
  const names = keys.map((k) => NAMES.get(k) ?? k);
  if (!names.length) return '';
  const list = names.length === 1 ? names[0] : `${names.slice(0, -1).join(', ')} and ${names.at(-1)}`;
  return `${list} ${names.length === 1 ? 'was' : 'were'} nudged so everything stays readable.`;
}

/** An https link Rust will take as a wallpaper (no quotes, brackets or spaces). */
export function isLink(source: string): boolean {
  return /^https:\/\/[^\s"'()\\]+$/.test(source) && source.length <= 2048;
}

/** T2 `#rrggbb` from what was typed (`#abc`, `abc` and `#AABBCC` all work); null when it isn't a color. */
export function parseHex(text: string): string | null {
  const m = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(text.trim());
  if (!m) return null;
  const h = m[1].toLowerCase();
  return `#${h.length === 3 ? [...h].map((c) => c + c).join('') : h}`;
}

/** T1 The palette's own color for `key` when it is a plain hex, else null. */
export function appliedHex(value: string | undefined): string | null {
  return value && /^#[0-9a-f]{6}$/i.test(value) ? value.toLowerCase() : null;
}

/** T1 "Kept dark so text stays readable": why a picked color isn't the one painted. */
export function keptNote(key: string, base: 'dark' | 'light'): string {
  return ['bg', 'surface', 'elevated', 'border'].includes(key)
    ? `Kept ${base} so text stays readable`
    : 'Nudged so it stays readable';
}

export type ThemeChoice =
  | { kind: 'plain'; base: Theme }
  | { kind: 'builtin'; theme: CustomTheme }
  | { kind: 'custom'; theme: CustomTheme };

/** Colors for the little previews of cyex dark and cyex light; keep in sync with tokens.css. */
export const PLAIN_PREVIEW: Record<Theme, { label: string; bg: string; surface: string; text: string }> = {
  dark: { label: 'cyex dark', bg: '#1e1f23', surface: '#26272c', text: '#e8e8ea' },
  light: { label: 'cyex light', bg: '#f3f3f4', surface: '#ffffff', text: '#1b1c20' },
};

/** V116-05 The Mono pair leads the theme row: Mono dark, Mono light, then cyex dark and light. */
export const MONO_IDS = ['monodark', 'monolight'] as const;

export type Tile = { kind: 'plain'; base: Theme } | { kind: 'builtin'; theme: CustomTheme };

/** The tiles of the theme row, in order: the Mono pair, cyex dark, cyex light, the other built-ins. */
export function tileOrder(builtins: readonly CustomTheme[]): Tile[] {
  const mono = MONO_IDS.flatMap((id) => builtins.filter((t) => t.id === id));
  const rest = builtins.filter((t) => !(MONO_IDS as readonly string[]).includes(t.id));
  return [
    ...mono.map((theme): Tile => ({ kind: 'builtin', theme })),
    { kind: 'plain', base: 'dark' },
    { kind: 'plain', base: 'light' },
    ...rest.map((theme): Tile => ({ kind: 'builtin', theme })),
  ];
}

export const DEFAULT_ACCENT = '#145aff';

/** V106-02 What `appearance` shows now; mirrors `Appearance::active_theme` in Rust (custom ids win). */
export function choiceOf(a: Appearance, builtins: readonly CustomTheme[]): ThemeChoice {
  if (a.themeId) {
    const custom = a.themes.find((t) => t.id === a.themeId);
    if (custom) return { kind: 'custom', theme: custom };
    const builtin = builtins.find((t) => t.id === a.themeId);
    if (builtin) return { kind: 'builtin', theme: builtin };
  }
  return { kind: 'plain', base: a.theme };
}

/** The brand accent on a light base (`cyex_core::color` paints it for `DEFAULT_ACCENT`). */
export const LIGHT_DEFAULT_ACCENT = '#14e6ff';

/** V107-H18 `#145aff` stored on a plain or custom theme means "the theme's default", so the
 * field shows the base's own default and follows theme changes; any other hex is a pick. */
function baseDefault(base: Theme): string {
  return base === 'light' ? LIGHT_DEFAULT_ACCENT : DEFAULT_ACCENT;
}

/** The accent as stored, before the sentinel is resolved. */
export function storedAccentOf(a: Appearance, c: ThemeChoice): string {
  if (c.kind === 'custom') return c.theme.accent;
  if (c.kind === 'builtin') return a.accents[c.theme.id] ?? c.theme.accent;
  return a.accent;
}

/** The accent in use. */
export function accentOf(a: Appearance, c: ThemeChoice): string {
  const stored = storedAccentOf(a, c);
  if (c.kind === 'builtin' || stored.toLowerCase() !== DEFAULT_ACCENT) return stored;
  return defaultAccentOf(c);
}

/** The accent "Default" goes back to. */
export function defaultAccentOf(c: ThemeChoice): string {
  if (c.kind === 'builtin') return c.theme.accent;
  return baseDefault(c.kind === 'custom' ? c.theme.base : c.base);
}

/** What to store for a picked accent (`null` = Default): the theme's default is kept as the
 * sentinel, never as a resolved hex. Built-ins use `null` (their `accents` entry is removed). */
export function accentToStore(c: ThemeChoice, picked: string | null): string | null {
  if (picked === null || picked.toLowerCase() === defaultAccentOf(c)) return c.kind === 'builtin' ? null : DEFAULT_ACCENT;
  return picked;
}

/** V106 a-2 "My theme", then "My theme 2", 3 … : the first name not taken. */
export function freeThemeName(themes: readonly CustomTheme[]): string {
  const taken = new Set(themes.map((t) => t.name.trim().toLowerCase()));
  for (let n = 1; ; n++) {
    const name = n === 1 ? 'My theme' : `My theme ${n}`;
    if (!taken.has(name.toLowerCase())) return name;
  }
}

/** V106-03 "New": a copy of what shows now (Rust gives it an id and switches to it). */
export function newThemeFrom(a: Appearance, c: ThemeChoice): CustomTheme {
  const accent = storedAccentOf(a, c);
  const name = freeThemeName(a.themes);
  if (c.kind === 'plain') {
    return { id: '', name, base: c.base, colors: {}, accent, wallpaper: blankWallpaper() };
  }
  const t = c.theme;
  return {
    id: '',
    name,
    base: t.base,
    colors: { ...t.colors },
    accent,
    wallpaper: c.kind === 'custom' ? { ...t.wallpaper } : blankWallpaper(),
  };
}

function blankWallpaper(): CustomTheme['wallpaper'] {
  return { source: '', area: 'window', dim: 70, blur: 0, fit: 'cover' };
}

/** V110-F35 Columns for `count` theme tiles when `fit` fit across: the most that leave no
 *  lone tile on the last row (7 tiles in 6 columns would). One row, or nothing fits: `fit`. */
export function evenColumns(count: number, fit: number): number {
  if (fit < 3 || count <= fit) return Math.max(fit, 1);
  for (let c = fit; c >= 2; c--) if (count % c !== 1) return c;
  return fit;
}
