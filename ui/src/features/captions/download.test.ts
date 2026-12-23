import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import type { CaptionJob } from '../../ipc/captions.ts';
import { status } from './captionText.ts';
import { amount, part, problem, progress, what } from './download.ts';

const MB = 1024 * 1024;
const es = { spoken: 'es', speech: true, english: false, accurate: false };

test('M2 the offer says what and how much', () => {
  assert.equal(what(es), 'Spanish captions');
  assert.equal(what({ ...es, english: true }), 'Spanish captions in English');
  assert.equal(what({ ...es, spoken: 'en', accurate: true }), 'English captions, high accuracy');
  assert.equal(what({ ...es, speech: false, english: true }), 'English translation');
  assert.equal(amount({ bytes: 140_921_609, left: 140_921_609 }), '134 MB');
  assert.equal(amount({ bytes: 134 * MB, left: 62 * MB }), '62 MB left');
});

test('a running download says how far it is', () => {
  const job = { key: 'a', ...es, total: 134 * MB, done: 67 * MB, state: 'running' } as CaptionJob;
  assert.equal(progress(job), '67 MB of 134 MB');
  assert.equal(part(job), 0.5);
  assert.equal(part({ done: 0, total: 0 }), 0);
  assert.equal(progress({ ...job, state: 'waiting' } as CaptionJob), 'Waiting for another download');
  assert.equal(progress({ ...job, state: 'retrying' } as CaptionJob), 'Connection lost, trying again…');
});

test('every problem is a sentence with a way on', () => {
  for (const kind of ['offline', 'gone', 'wrong', 'disk'] as const) assert.match(problem({ kind }), /^[A-Z].+\.$/);
  assert.equal(problem({ kind: 'space', need: 234 * MB, free: 20 * MB }), 'Not enough space: it needs 234 MB and 20 MB is free.');
  assert.equal(status({ state: 'unavailable', reason: 'needsDownload' }), 'Not downloaded yet');
  assert.equal(status({ state: 'listening', source: 'onDevice', spoken: 'es', shown: 'es', translation: 'missing' }), 'Spanish · English isn’t downloaded yet');
});

test('M11 release builds are checked for the download test hooks', () => {
  for (const file of ['tools/release.ps1', 'tools/release.mjs']) {
    const text = readFileSync(file, 'utf8');
    for (const hook of ['HOST', 'FREE', 'CLEARED']) assert.ok(text.includes(`'CYEX_CAPTIONS_${hook}_MOCK'`), `${file}: ${hook}`);
  }
});
