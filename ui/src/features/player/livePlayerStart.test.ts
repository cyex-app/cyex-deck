// V116-20 The live player's start effect restarts the stream only for its video, low latency,
// channel and account. Everything the engine and `start` read on the way stays untracked: the
// rewind settling right after the start ran it again, and the stream opened twice in a second.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

const src = readFileSync(new URL('./LivePlayer.svelte', import.meta.url), 'utf8');

test('V116-20 the engine and its start run untracked', () => {
  const at = src.indexOf('new Engine(');
  assert.ok(at > 0);
  const effect = src.lastIndexOf('$effect(() => {', at);
  const body = src.slice(effect, at);
  const untracked = body.indexOf('return untrack(() => {');
  assert.ok(untracked > 0, 'the engine is made inside untrack');
  // Before untrack: only the reads that restart the stream.
  const tracked = body.slice(0, untracked);
  const reads = [...tracked.matchAll(/=\s*([A-Za-z_.]+);/g)].map((m) => m[1]).sort();
  assert.deepEqual(reads, ['account', 'login', 'lowLatency', 'video']);
});
