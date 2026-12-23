// V114-43 cyex.tv emote modifiers (`KEKW+w+f`): how the codes the tokenizer put on an emote are
// drawn. Sizes and timings are cyex.tv's (its lib/emotes/modifiers.css); the looks are the
// `tvm-*` classes and `emote-tv-*` keyframes in design/emotes.css. Moving ones run on the C7
// wall clock (phase.ts) and stand still with the window or under reduced motion (`.fx-move`).

/** Every code the deck draws, with its name, in cyex.tv's order. */
export const PLUS_CODES: readonly { code: string; name: string; moving: boolean }[] = [
  { code: 'w', name: 'Wide', moving: false },
  { code: 't', name: 'Tall', moving: false },
  { code: 'f', name: 'Flip', moving: false },
  { code: 'fv', name: 'Flip vertically', moving: false },
  { code: 'sm', name: 'Small', moving: false },
  { code: 'g', name: 'Ghost', moving: false },
  { code: 'o', name: 'Over', moving: false },
  { code: 's', name: 'Spin', moving: true },
  { code: 'sh', name: 'Shake', moving: true },
  { code: 'rb', name: 'Rainbow', moving: true },
];

/** Codes one emote takes at most (crates/chat tokenize/plus.rs). */
export const PLUS_MAX = 3;

/** cyex.tv's timings: spin 2 s, shake 0.5 s in steps, rainbow 3 s. They divide MOD_CYCLE_MS. */
// V118-P4 60 steps a second, the hue 30 (phase.ts).
const MOTION: Record<string, string> = {
  s: 'emote-tv-spin 2s steps(120) infinite',
  sh: 'emote-tv-shake 0.5s steps(1, end) infinite',
  rb: 'emote-tv-rainbow 3s steps(90) infinite',
};

export interface PlusLook {
  /** `tvm-*` classes (emotes.css). */
  classes: string;
  /** Width over height of the drawn box, when a code changes it. */
  ratio: number | null;
  /** Height as a share of the emote's own (`--tvh`). */
  height: number;
  /** The CSS `animation` list of the moving ones, '' when none moves. */
  animation: string;
}

const NONE: PlusLook = { classes: '', ratio: null, height: 1, animation: '' };

/** How an emote with these codes is drawn. `own`: its width over height (1 when unknown). Wide
 *  doubles the box's width, Tall makes it 1.6 times as high and Small 0.6 times both, so the line
 *  makes room; they multiply. */
export function plusLook(codes: readonly string[] | null | undefined, own: number): PlusLook {
  if (!codes?.length) return NONE;
  const on = new Set(codes);
  const w = on.has('w') ? 2 : 1;
  const t = on.has('t') ? 1.6 : 1;
  const sm = on.has('sm') ? 0.6 : 1;
  const classes = ['f', 'fv', 'g']
    .filter((c) => on.has(c))
    .map((c) => `tvm-${c}`)
    .concat(w !== 1 || t !== 1 ? ['tvm-fill'] : []);
  return {
    classes: classes.join(' '),
    ratio: w !== 1 || t !== 1 ? (own * w) / t : null,
    height: t * sm,
    animation: Object.keys(MOTION)
      .filter((c) => on.has(c))
      .map((c) => MOTION[c])
      .join(', '),
  };
}

/** The names for the emote's tip: "Wide, Flip". `over`: it sits on the emote before it. */
export function plusNames(codes: readonly string[] | null | undefined, over = false): string {
  const on = new Set(codes ?? []);
  if (over) on.add('o');
  return PLUS_CODES.filter((m) => on.has(m.code))
    .map((m) => m.name)
    .join(', ');
}

/** V114-43 Completion after `Name+` (Name an emote here): the words with one more code, and that
 *  code's name. Codes typed already aren't offered again; none past {@link PLUS_MAX}. */
export function plusCompletions(word: string, isEmote: (name: string) => boolean): { word: string; name: string }[] {
  const at = word.lastIndexOf('+');
  if (at < 1) return [];
  const head = word.slice(0, at);
  const partial = word.slice(at + 1);
  const [base, ...used] = head.split('+');
  const known = (c: string) => PLUS_CODES.some((m) => m.code === c);
  if (!base || used.length >= PLUS_MAX || used.some((c) => !known(c)) || !isEmote(base)) return [];
  return PLUS_CODES.filter((m) => m.code.startsWith(partial) && !used.includes(m.code)).map((m) => ({
    word: `${head}+${m.code}`,
    name: m.name,
  }));
}
