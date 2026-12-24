import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { scanGate } from './mediaScan.ts';

test('V118-17 every first source waits for one scan, later ones for nothing', async () => {
  let asks = 0;
  let finish = () => {};
  const gate = scanGate(() => (asks++, new Promise<void>((r) => (finish = r))));
  const [a, b] = [gate.wait(), gate.wait()];
  assert.ok(a && b);
  let through = false;
  void a.then(() => (through = true));
  await new Promise((r) => setTimeout(r, 5));
  assert.equal(through, false);
  finish();
  await Promise.all([a, b]);
  assert.equal(asks, 1);
  assert.equal(gate.wait(), undefined);
});

test('V118-17 a failed question lets the video through', async () => {
  const gate = scanGate(() => Promise.reject(new Error('no such command')));
  await gate.wait();
  assert.equal(gate.wait(), undefined);
});

test('V118-86 every player waits for the scan before its first source', () => {
  const here = (p: string) => readFileSync(new URL(p, import.meta.url), 'utf8');
  for (const p of ['./ClipPlayer.svelte', './StoryViewer.svelte', './engine.svelte.ts', '../channel/OfflineScreen.svelte'])
    assert.match(here(p), /pluginScan\.wait\(\)/, p);
  // Before the clip or story is there, so its <video> never exists too early.
  const before = (p: string, sets: string) => {
    const s = here(p);
    assert.ok(s.indexOf('pluginScan.wait()') < s.indexOf(sets), p);
  };
  before('./ClipPlayer.svelte', 'clip = c.clip;');
  before('./StoryViewer.svelte', 'stories = list;');
});
