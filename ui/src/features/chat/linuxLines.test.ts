import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

// V118-09 The flicker itself needs a real WebKitGTK (chat-flicker.mjs); this keeps the rule from getting lost.
test('chat lines are always drawn on Linux, and hovering still lifts the paint clip', () => {
  const css = readFileSync('ui/src/features/chat/Line.svelte', 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
  const rule = css.match(/:global\(:root\[data-os='linux'\]\) \.line \{([^}]*)\}/)?.[1] ?? '';
  assert.match(rule, /content-visibility: visible;/);
  assert.match(rule, /contain: layout style;/);
  assert.doesNotMatch(rule, /paint/);
});
