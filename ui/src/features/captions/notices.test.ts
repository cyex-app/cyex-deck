import assert from 'node:assert/strict';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { test } from 'node:test';

import { about, notices, noticesFor } from './notices.ts';

const manifest = JSON.parse(readFileSync('crates/captions/host-manifest.json', 'utf8'));
const TEXTS = 'ui/public/licences/';
const models: { id: string; shippable: boolean; texts: string[] }[] = [...manifest.packs, ...manifest.translations];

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
  assert.ok(!names.some((n) => /480 ms/.test(n)));
  // The translation is one switch (SHIPPED in crates/translate): both or none.
  const translated = names.filter((n) => /OPUS/.test(n)).length;
  assert.equal(translated, manifest.translations[0].shippable ? 2 : 0);
});

test('N1 what we hand out comes with its full licence text and a note of the changes', () => {
  for (const m of [...models.filter((m) => m.shippable), { id: 'shared', texts: manifest.sharedTexts as string[] }]) {
    const named = notices.filter((n) => n.id === m.id).flatMap((n) => [n.text, ...(n.more ? [n.more.text] : [])]);
    assert.deepEqual([...new Set(m.texts)].sort(), [...new Set([...named, `about-${m.id}.txt`])].sort(), m.id);
    for (const f of m.texts) assert.ok(existsSync(TEXTS + f), `${m.id}: ${f} is missing`);
  }
  const text = (f: string) => readFileSync(TEXTS + f, 'utf8');
  assert.match(text('Apache-2.0.txt'), /^\s+Apache License\n +Version 2\.0, January 2004[\s\S]*END OF TERMS AND CONDITIONS/);
  assert.match(text('CC-BY-4.0.txt'), /^Attribution 4\.0 International\n[\s\S]*Section 8 -- Interpretation/);
  assert.match(text('silero-vad.txt'), /^MIT License\n\nCopyright \(c\) 2020-present Silero Team\n/);
  assert.match(text('onnxruntime.txt'), /^MIT License\n\nCopyright \(c\) Microsoft Corporation\n/);
});

test('N2 the notes beside the files say what the app says', () => {
  for (const id of new Set(notices.map((n) => n.id))) {
    const file = `${TEXTS}about-${id}.txt`;
    if (process.env.CYEX_CAPTIONS_NOTICES_WRITE) writeFileSync(file, about(id));
    assert.equal(readFileSync(file, 'utf8'), about(id), `${file}: run once with CYEX_CAPTIONS_NOTICES_WRITE=1`);
  }
});
