import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { ICONS } from '../components/icons.ts';
import { roundIcon } from './roundIcon.ts';

test('every CSS corner uses a role, an edge, a circle or its parent', () => {
  const tokens = readFileSync('ui/src/design/tokens.css', 'utf8');
  for (const file of readdirSync('ui/src', {recursive:true, encoding:'utf8'})) {
    if (!/\.(svelte|css)$/.test(file)) continue;
    const text = readFileSync(join('ui/src', file), 'utf8');
    for (const [, value] of text.matchAll(/border(?:-[a-z]+-[a-z]+)?-radius\s*:\s*([^;}]+)/g)) {
      for (const part of value.trim().split(/\s+/)) {
        assert.match(part, /^(?:var\(--r-[a-z0-9-]+\)|0|50%|inherit)$/, file);
        if (part.startsWith('var')) assert.ok(tokens.includes(part.slice(4,-1)+':'), file);
      }
    }
  }
});

test('Sharp preserves the base scale and Rounded stays restrained', () => {
  const [base, rounded] = readFileSync('ui/src/design/tokens.css','utf8').split(":root[data-corners='rounded']");
  const keys = ['hair','inner','control','surface','dialog','pill'];
  const values = (css: string) => keys.map(k => Number(css.match(new RegExp('--r-'+k+': (\\d+)px'))?.[1]));
  assert.deepEqual(values(base), [1,2,3,3,3,999]);
  const [h,i,c,s,d] = values(rounded);
  assert.deepEqual([h,i,c,s,d], [2,5,7,10,12]);
  assert.equal(c - i, 2, 'segmented control inset');
  assert.equal(s - i, 5, 'menu padding and border');
  assert.match(rounded, /--r-compact: 6px/);
  assert.ok(h > 0 && h <= 3 && i <= 5 && c <= 7 && s <= 10 && d <= 12 && h < i && i < c && c < s && s <= d);
});

test('SVG corners preserve Sharp, honor overrides and cap small rectangles', () => {
  for (const [name, icon] of Object.entries(ICONS)) assert.equal(roundIcon(name,icon,false),icon);
  const shape = '<path d="a2 2"/><rect width="16" height="18" rx="1" ry="1.5"/><rect height="14" width="10" rx="2"/><rect width="4" height="12" rx="2"/>';
  assert.equal(roundIcon('x',shape,true),shape.replace('rx="1" ry="1.5"','rx="2" ry="2.5"').replace('rx="2"/>','rx="3"/>').replace('rx="2"/>','rx="1.2"/>'));
  assert.equal(roundIcon('x',shape,true,{x:'custom'}),'custom');
});

test('Rounded Stats days and Whisper threads use inset list highlights', () => {
  const stats = readFileSync('ui/src/features/stats/layout.css', 'utf8');
  const threads = readFileSync('ui/src/features/whispers/WhispersView.svelte', 'utf8');
  const row = stats.match(/:root\[data-corners='rounded'\] \.stats button:is\(\.row, \.day\)[^{]*\{([^}]+)/)?.[1] ?? '';
  assert.match(row, /margin-inline: 4px/);
  assert.ok(row.includes('padding-inline: calc(var(--st-row-pad) - 4px)'));
  assert.ok(row.includes('border-radius: var(--r-inner)'));
  const thread = threads.match(/\.thread \{([^}]+)/)?.[1] ?? '';
  assert.ok(thread.includes('border-radius: var(--r-inner-3)'));
});
