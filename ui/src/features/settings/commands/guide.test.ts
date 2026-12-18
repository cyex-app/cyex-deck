// V106-13 guide.ts is generated from docs/commands/registry.json.
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { test } from 'node:test';
import { GUIDE } from './guide.ts';

const registry = new URL('../../../../../docs/commands/registry.json', import.meta.url);

// docs/ isn't published: a public checkout has no registry to compare against.
test('guide.ts matches registry.json', { skip: !existsSync(registry) }, () => {
  const file = JSON.parse(readFileSync(registry, 'utf8'));
  const want = Object.fromEntries(file.guide.map((g: { id: string }) => [g.id, g]));
  assert.deepEqual(GUIDE, want, 'guide.ts is stale: run tools/commands/registry.ps1');
});
