import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

import { IN_OUT, MOTION, slideMotion } from '../features/emotes/phase.ts';

// V118-P4 A loop without `steps()` draws the page at the fastest connected screen's rate (360 a
// second here): one spinner cost more than six streams. A new endless loop goes through
// design/loops.css, or in here with its reason and a `steps()` of at most 60 changes a second.
const ALLOWED: Record<string, string> = {
  'design/loops.css': 'the shared spinner and the GIF search bar, up while something loads',
  'features/chat/Line.svelte': 'the rainbow eclipse power-up; rests off screen and out of focus (fxSleep.ts)',
  'features/emotes/phase.ts': 'emote modifiers in chat; rest without focus and while hidden (.fx-move)',
  'features/emotes/plus.ts': 'cyex.tv emote modifiers, the same',
};

const root = fileURLToPath(new URL('..', import.meta.url));
const files = (dir: string): string[] =>
  readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? files(join(dir, e.name)) : /\.(svelte|css|ts)$/.test(e.name) && !e.name.endsWith('.test.ts') ? [join(dir, e.name)] : []));
const bare = (s: string) => s.replace(/\/\*[\s\S]*?\*\/|<!--[\s\S]*?-->|^\s*\/\/.*$/gm, '');

test('V118-P4 every endless loop is known and steps', () => {
  const found = new Set<string>();
  for (const f of files(root)) {
    const name = relative(root, f).split(sep).join('/');
    for (const line of bare(readFileSync(f, 'utf8')).split('\n')) {
      const css = /\binfinite\b/.test(line) && /animation|loop-|emote-|steps\(|linear|ease/.test(line);
      const other = /iterations:\s*Infinity|repeatCount|animation-iteration-count:\s*infinite|<animate/.test(line);
      if (!css && !other) continue;
      assert.ok(name in ALLOWED, `${name}: endless loop, see design/loops.css: ${line.trim()}`);
      assert.match(line, /steps\(|step-start|per\(/, `${name}: draws at the screen's rate: ${line.trim()}`);
      found.add(name);
    }
  }
  assert.deepEqual([...found].sort(), Object.keys(ALLOWED).sort(), 'a file that lost its loop leaves the list');
});

test('V118-P4 no loop changes more than about 60 times a second', () => {
  const css = readFileSync(new URL('./loops.css', import.meta.url), 'utf8');
  const [, secs, n] = /--loop-spin: loop-spin ([\d.]+)s steps\((\d+)\)/.exec(css)!;
  assert.equal(Number(n) / Number(secs), 60);
  // From start to end without stops between.
  for (const a of [MOTION.rotate, MOTION.rainbow, MOTION.party, slideMotion(1.2)]) {
    const [, s, k] = / ([\d.]+)s steps\((\d+)\)/.exec(a)!;
    assert.ok(Number(k) / Number(s) <= 60.001, a);
  }
  assert.match(IN_OUT, /steps\(9\)/);
});
