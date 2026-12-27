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
    assert.ok(['shared', 'app'].includes(n.id) || models.some((m) => m.id === n.id), `${n.id} is no model`);
  }
  assert.deepEqual(notices.filter((n) => n.id === 'shared').map((n) => n.name), ['sherpa-onnx', 'ONNX Runtime', 'Silero VAD']);
});

test('only what a build offers is listed', () => {
  const cleared = models.filter((m) => m.shippable).map((m) => m.id);
  const names = noticesFor(cleared).map((n) => n.name);
  assert.equal(names.length, cleared.length);
  assert.ok(!names.includes('sherpa-onnx') && noticesFor(['nemotron-3.5-560']).length === 4, 'V119-23 the runtime only with what runs in it');
  // V118-58 Only where Microsoft's runtime came with the app.
  assert.ok(!names.includes('Visual C++ Runtime') && noticesFor(['app']).some((n) => n.name === 'Visual C++ Runtime'));
  assert.ok(!names.some((n) => /480 ms/.test(n)));
  const translated = names.filter((n) => /OPUS/.test(n)).length;
  assert.equal(translated, models.filter((m) => m.shippable && /-eng$/.test(m.id)).length);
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
  for (const id of new Set(notices.map((n) => n.id).filter((id) => id !== 'app'))) {
    const file = `${TEXTS}about-${id}.txt`;
    if (process.env.CYEX_CAPTIONS_NOTICES_WRITE) writeFileSync(file, about(id));
    assert.equal(readFileSync(file, 'utf8'), about(id), `${file}: run once with CYEX_CAPTIONS_NOTICES_WRITE=1`);
  }
});

// V118-58 Microsoft's files: exactly those the installer brings, named in the text the app shows.
test('N3 the Visual C++ runtime files are the ones the installer packs', () => {
  const [n] = notices.filter((x) => x.id === 'app');
  const files = (f: string) => [...new Set(readFileSync(f, 'utf8').match(/\b(?:vcruntime|msvcp)140\w*\.dll/g))].sort();
  const named = files(TEXTS + n.text);
  assert.equal(named.length, 4);
  for (const f of ['app/installer/vc-runtime.ps1', 'app/installer/hooks.nsh', 'crates/captions/src/sherpa/ffi.rs']) assert.deepEqual(files(f), named, f);
  assert.match(readFileSync(TEXTS + n.text, 'utf8'), /learn\.microsoft\.com\/visualstudio\/releases\/2026\/redistribution/);
});
