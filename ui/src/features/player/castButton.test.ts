import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

test('V118-102 no player shows the browser’s own cast button', () => {
  for (const f of ['ClipPlayer', 'LivePlayer', 'StoryViewer', 'VodPlayer']) {
    const s = readFileSync(new URL(`./${f}.svelte`, import.meta.url), 'utf8');
    const videos = s.match(/<video[\s\S]*?\bdisableremoteplayback\b/g) ?? [];
    assert.equal(videos.length, s.match(/<video\s/g)?.length, f);
  }
});
