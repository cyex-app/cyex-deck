import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

test('V118-20 the picked option has no ring outside more contrast, and its text is readable on light', () => {
  const css = readFileSync('ui/src/components/Segmented.svelte', 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
  const light = css.match(/:global\(:root\[data-theme='light'\]\) button\.on,[^{]*\{([^}]*)\}/)?.[1] ?? '';
  assert.match(light, /background: var\(--pick\);/);
  assert.match(light, /box-shadow: none;/);
  const tokens = readFileSync('ui/src/design/tokens.css', 'utf8');
  const value = (name: string) => tokens.match(new RegExp(`${name}: (#[0-9a-f]{6});`))?.[1] ?? '';
  const lum = (hex: string) => {
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const contrast = (a: string, b: string) => (Math.max(lum(a), lum(b)) + 0.05) / (Math.min(lum(a), lum(b)) + 0.05);
  assert.ok(contrast(value('--pick'), value('--pick-text')) >= 7);
});
