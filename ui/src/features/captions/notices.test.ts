import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { notices, noticesFor } from './notices.ts';

const manifest = JSON.parse(readFileSync('crates/captions/host-manifest.json', 'utf8'));
const models: { id: string; shippable: boolean }[] = [...manifest.packs, ...manifest.translations];

test('M9 every model has a notice that says who made it and what we changed', () => {
  for (const { id } of models) {
    const n = notices.filter((x) => x.id === id);
    assert.equal(n.length, 1, id);
    assert.ok(n[0].changed, `${id}: all our models are changed copies`);
  }
  for (const n of notices) {
    assert.ok(n.name && n.author && n.licence, n.id);
    for (const url of [n.licenceUrl, n.source]) assert.equal(new URL(url).protocol, 'https:', n.name);
    assert.ok(n.id === 'shared' || models.some((m) => m.id === n.id), `${n.id} is no model`);
  }
  assert.deepEqual(notices.filter((n) => n.id === 'shared').map((n) => n.name), ['sherpa-onnx', 'ONNX Runtime', 'Silero VAD']);
});

test('only what a build offers is listed', () => {
  const cleared = models.filter((m) => m.shippable).map((m) => m.id);
  const names = noticesFor(cleared).map((n) => n.name);
  assert.equal(names.length, cleared.length + 3);
  assert.ok(!names.some((n) => /480 ms|OPUS/.test(n)));
});
