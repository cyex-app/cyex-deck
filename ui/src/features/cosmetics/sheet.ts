// V1051-03 The menu's paint classes live in one stylesheet, adopted on open and dropped on close.

import type { PaintStyle } from '../../ipc/bindings/PaintStyle';
import { paintRules, SAFE_ID } from '../emotes/looks.svelte';
import { cdnText } from '../../lib/sevenTvCdn';

export function menuSheet(paints: readonly PaintStyle[]): { adopt(): void; drop(): void } {
  const sheet = new CSSStyleSheet();
  // V116-16 Paint pictures from the picked host.
  const onHost = (p: PaintStyle): PaintStyle => ({ ...p, css: cdnText(p.css), still: p.still == null ? p.still : cdnText(p.still) });
  sheet.replaceSync(paints.filter((p) => SAFE_ID.test(p.id)).map((p) => paintRules(onHost(p))).join(''));
  return {
    adopt() {
      if (!document.adoptedStyleSheets.includes(sheet)) document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    },
    drop() {
      document.adoptedStyleSheets = document.adoptedStyleSheets.filter((s) => s !== sheet);
      sheet.replaceSync('');
    },
  };
}
