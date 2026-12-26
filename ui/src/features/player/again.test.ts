import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { again } from './again.ts';

test('V118-105 a player starting over keeps its pause and quality, another channel or account starts afresh', () => {
  const was = { key: 'a null', choice: '720', paused: true };
  assert.equal(again(was, 'a null'), was);
  assert.equal(again(was, 'b null'), null);
  assert.equal(again(was, 'a 1'), null);
  assert.equal(again(null, 'a null'), null);
});

test('V118-105 both players hand it over before the engine goes, once it had started', () => {
  for (const f of ['LivePlayer', 'VodPlayer']) {
    const src = readFileSync(new URL(`./${f}.svelte`, import.meta.url), 'utf8');
    assert.match(src, /if \(e\.started\) was = \{ key, choice: e\.choice, paused: e\.leftPaused \};\s+e\.destroy\(\);/, f);
    assert.match(src, /old\?\.choice \?\? settings\.v\.player\.quality/, f);
    // A recording lands playing: only a live player's Play knows how to start one that landed paused.
    assert.equal(/e\.landPaused = [^\n]*old\?\.paused/.test(src), f === 'LivePlayer', f);
  }
});
