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

test('Profile pictures and story rings use the avatar token', () => {
  const css = readFileSync('ui/src/design/tokens.css', 'utf8');
  const [sharp, rounded] = css.split(":root[data-corners='rounded']");
  assert.match(sharp, /--r-avatar: 3px/);
  assert.match(rounded, /--r-avatar: 50%/);
  for (const path of ['components/Avatar', 'features/player/StoryRing', 'features/emotes/EmoteMenu', 'features/usercard/Header']) {
    assert.ok(readFileSync('ui/src/' + path + '.svelte', 'utf8').includes('border-radius: var(--r-avatar)'), path);
  }
});

test('Stream, VOD and clip previews clip hover zoom and match their loading shape', () => {
  for (const path of ['features/browse/StreamCard', 'features/channel/Card', 'components/Loading']) {
    const source = readFileSync('ui/src/' + path + '.svelte', 'utf8');
    const box = source.match(/\.(?:pic|thumb) \{([^}]+)\}/)?.[1] ?? '';
    if (path === 'components/Loading') {
      // A later generic .blob rule must not override the loading picture or avatar.
      assert.ok(source.includes('.blob.thumb {') && source.includes('.blob.av {'));
      assert.ok(box.includes('border-radius: var(--r-surface-2)'));
      assert.ok(source.includes('border-radius: var(--r-avatar-2)'));
    } else {
      assert.ok(box.includes('border-radius: var(--r-surface)'), path);
    }
    if (path !== 'components/Loading') assert.match(box, /overflow: hidden/, path);
  }
});

test('Channel controls and tags become pills only in Rounded', () => {
  const css = readFileSync('ui/src/design/tokens.css', 'utf8');
  const [sharp, rounded] = css.split(":root[data-corners='rounded']");
  assert.ok(sharp.includes('--r-chip: 3px'));
  assert.ok(rounded.includes('--r-chip: var(--r-pill)'));
  const read = (name: string) => readFileSync('ui/src/' + name + '.svelte', 'utf8');
  assert.equal(read('features/channel/StreamHeader').match(/border-radius: var\(--r-chip\)/g)?.length, 2);
  for (const name of ['features/browse/StreamCard', 'components/FilterChips', 'features/streammanager/InfoCard']) {
    assert.ok(read(name).includes('border-radius: var(--r-chip)'), name);
  }
  assert.ok(!read('components/Button').includes('--r-chip'));
});

test('V117-23 a start without a cached look paints Rounded, a cached look keeps its own', () => {
  const theme = readFileSync('ui/src/design/theme.ts', 'utf8');
  const cached = theme.match(/export function applyCachedTheme\(\)[\s\S]*?\n}\n/)?.[0] ?? '';
  assert.match(cached, /if \(cached\) \{[\s\S]*write\(look\);[\s\S]*\} else \{[\s\S]*dataset\.corners = 'rounded';[\s\S]*corners\.rounded = true;/);
  assert.ok(theme.includes("root.dataset.corners = look.corners ?? 'sharp';"), 'an old cache without corners stays Sharp');
});

test('V117-23 a tab row of its own starts 4 px in only in Rounded', () => {
  const bar = readFileSync('ui/src/features/tabs/TabBar.svelte', 'utf8');
  const rule = bar.match(/:global\(\[data-corners='rounded'\]\) \.bar:not\(\.vertical\):not\(\.chrome\) \{([^}]+)\}/)?.[1] ?? '';
  assert.match(rule, /padding-inline: 4px/);
  assert.doesNotMatch(bar.match(/\n  \.bar \{([^}]+)\}/)?.[1] ?? '', /padding/, 'Sharp keeps the flush row');
});
