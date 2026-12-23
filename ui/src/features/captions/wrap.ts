let segments: Intl.Segmenter | undefined;

// Keep the newest complete lines. Only split a word when it cannot fit on its own.
export function wrap(text: string, width: number, limit: number, measure: (s: string) => number): string[] {
  const out: string[] = [];
  if (width <= 0) return out;
  for (const paragraph of text.split(/\r?\n/)) {
    let line = '';
    for (const word of paragraph.match(/\S+/gu) ?? []) {
      const join = line ? line + ' ' + word : word;
      if (measure(join) <= width) { line = join; continue; }
      if (line) out.push(line);
      line = '';
      segments ??= new Intl.Segmenter(undefined, { granularity: 'grapheme' });
      for (const { segment } of segments.segment(word)) {
        if (line && measure(line + segment) > width) {
          out.push(line);
          line = '';
        }
        line += segment;
      }
    }
    if (line) out.push(line);
  }
  return out.slice(-limit);
}
