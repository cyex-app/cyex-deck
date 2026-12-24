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

// V118-P5 The same for motion that runs most of the time while it is up: the words of live captions
// (someone always speaks) and the bars that run down over 10 to 90 s.
const src = (f: string) => readFileSync(new URL(f, import.meta.url), 'utf8');

test('V118-P5 caption words fade in at most 60 steps a second, on the curve of ease-out', () => {
  const css = src('../features/captions/CaptionOverlay.svelte');
  const [, ms, n] = /animation:word (\d+)ms steps\((\d+)\) backwards/.exec(css)!;
  const stops = [...css.match(/@keyframes word \{(.*)\}/)![1].matchAll(/(\d+)% \{opacity:([\d.]+);\}/g)].map((m) => [Number(m[1]) / 100, Number(m[2])]);
  assert.ok((stops.length * Number(n)) / (Number(ms) / 1000) <= 60.001);
  // cubic-bezier(0,0,.58,1), solved for its time.
  const ease = (x: number) => {
    let lo = 0, hi = 1;
    for (let i = 0; i < 40; i++) {
      const t = (lo + hi) / 2;
      if (3 * 0.58 * t * t * (1 - t) + t ** 3 < x) lo = t;
      else hi = t;
    }
    return 3 * lo * lo * (1 - lo) + lo ** 3;
  };
  for (const [at, o] of stops) assert.ok(Math.abs(ease(at) - o) < 0.01, `${at}: ${o} and not ${ease(at).toFixed(3)}`);
});

test('V118-P5 bars that run down step, at most 60 times a second', () => {
  const card = src('../components/NoticeCards.svelte');
  assert.match(card, /animation: drain steps\(var\(--steps\)\) forwards/);
  assert.match(card, /--steps=\{CARD_MS \* 0\.06\}/);
  const raid = src('../features/chat/RaidBanner.svelte');
  assert.match(raid, /animation: drain var\(--dur\) var\(--delay\) steps\(var\(--steps\)\) forwards/);
  assert.match(raid, /--steps=\{Math\.max\(1, Math\.round\(bar\.ms \* 0\.03\)\)\}/);
});

// V118-P6 A bar that runs down evenly for minutes (a pinned message, a Hype Train) moves far less than a
// pixel per frame and still has the whole page drawn at the fastest screen's rate. `linear` motion goes
// through lib/barSteps.ts (or `steps()` in CSS), or in here with its reason.
const LINEAR: Record<string, string> = {
  'features/channel/Offline.svelte': 'an old picture fading out, once and short',
  'features/chat/MessageList.svelte': 'new lines sliding up: a spring of about 250 ms, written out as keyframes',
};

test('V118-P6 nothing moves evenly at the screen\'s rate', () => {
  const found = new Set<string>();
  for (const f of files(root)) {
    const name = relative(root, f).split(sep).join('/');
    const text = bare(readFileSync(f, 'utf8'));
    const css = [...text.matchAll(/(?:animation|transition)(?:-timing-function)?:[^;{}]*\blinear\b(?!\()[^;{}]*;/g)].map((m) => m[0]).filter((l) => !/\b0s linear\b/.test(l));
    // Web Animations are even unless they say otherwise.
    const js = [...text.matchAll(/easing:\s*'linear'/g)].map((m) => m[0]);
    const plain = [...text.matchAll(/\.animate\(/g)].filter((m) => !/easing/.test(text.slice(m.index, m.index + 600))).map(() => '.animate( without easing');
    if (!css.length && !js.length && !plain.length) continue;
    found.add(name);
    assert.ok(name in LINEAR, `${name}: ${[...css, ...js, ...plain].join(' | ')}`);
  }
  assert.deepEqual([...found].sort(), Object.keys(LINEAR).sort(), 'a file that lost it leaves the list');
});
