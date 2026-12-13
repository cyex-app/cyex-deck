// V115-ST15 Everything stays on this PC: the Stats code sends nothing anywhere. It makes no
// network request of its own, talks to Rust only through `ipc/stats`, and never logs.

import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { test } from 'node:test';

const SRC = new URL('../../', import.meta.url);
const read = (f: string) => readFileSync(new URL(f, SRC), 'utf8');

const OWN = [
  ...readdirSync(new URL('features/stats/', SRC))
    .filter((f) => /\.(svelte|ts)$/.test(f) && !f.endsWith('.test.ts'))
    .map((f) => `features/stats/${f}`),
  'features/settings/sections/StatsSection.svelte',
  'ipc/stats.ts',
];

/** Other app code a file may use besides the stats modules, lib/ and components/. */
const ALLOWED_FEATURES: Record<string, RegExp> = {
  // Opening a tab, a VOD at a spot, a clip: the app's own tab code.
  'features/stats/resume.ts': /^\.\.\/(browse\/open\.svelte|player\/players\.svelte|tabs\/tabs\.svelte)$/,
  // The app's own emote picture URLs and sizes (the pictures it already shows in chat).
  'features/stats/EmoteGrid.svelte': /^\.\.\/(chat\/urls|emotes\/emoteFile)$/,
  // The channel field of "Channels not counted", like the miner's list.
  'features/settings/sections/StatsSection.svelte': /^\.\.\/\.\.\/(stats\/[\w.]+|tabs\/ChannelPicker\.svelte)$|^\.\.\/SectionHead\.svelte$/,
};

const imports = (src: string) => [...src.matchAll(/^\s*import\s[^'"]*['"]([^'"]+)['"]/gm)].map((m) => m[1]);

test('the stats files exist where the guard looks', () => {
  assert.ok(OWN.length > 20, OWN.join(', '));
  assert.ok(OWN.includes('features/stats/watch.svelte.ts'));
});

test('no network request, no beacon, no socket, no logging', () => {
  for (const f of OWN) {
    const src = read(f);
    for (const bad of [/\bfetch\s*\(/, /XMLHttpRequest/, /WebSocket/, /sendBeacon/, /EventSource/, /\bconsole\.(log|info|debug|warn|error)\b/, /\bimport\s*\(/]) {
      assert.doesNotMatch(src, bad, `${f}: ${bad}`);
    }
  }
});

test('Rust only through ipc/stats; other IPC modules only as types from bindings', () => {
  for (const f of OWN) {
    for (const spec of imports(read(f))) {
      if (spec.startsWith('@tauri-apps/')) {
        assert.equal(f, 'ipc/stats.ts', `${f} imports ${spec}`);
        continue;
      }
      const ipc = /(?:^|\/)ipc\/([\w./]+)$/.exec(spec)?.[1] ?? (f === 'ipc/stats.ts' && spec.startsWith('./') ? spec.slice(2) : null);
      if (ipc === null) continue;
      assert.ok(/^(stats(\.ts)?|bindings\/\w+)$/.test(ipc), `${f} imports ${spec}`);
    }
  }
});

test('type-only imports from bindings', () => {
  for (const f of OWN) {
    for (const m of read(f).matchAll(/^\s*import\s+(type\s+)?[^'"]*['"]([^'"]*bindings\/[^'"]+)['"]/gm)) {
      assert.ok(m[1], `${f}: ${m[2]} must be \`import type\``);
    }
  }
});

test('no other feature code except the listed ones', () => {
  for (const f of OWN) {
    for (const spec of imports(read(f))) {
      if (!spec.startsWith('../')) continue;
      const own = f.startsWith('features/stats/') ? /^\.\.\/\.\.\/(lib|components|ipc)\// : /^\.\.\/\.\.\/\.\.\/(lib|components|ipc)\//;
      if (own.test(spec)) continue;
      const allowed = ALLOWED_FEATURES[f];
      assert.ok(allowed?.test(spec), `${f} imports ${spec}`);
    }
  }
});

test('the privacy line is the same everywhere it shows', () => {
  const line = 'Everything stays on this PC. Nothing is sent anywhere.';
  assert.ok(read('features/stats/strings.ts').includes(`PRIVATE = '${line}'`));
  assert.match(read('features/stats/FirstRun.svelte'), /\{PRIVATE\}/);
  assert.match(read('features/settings/sections/StatsSection.svelte'), /hint=\{PRIVATE\}/);
});
