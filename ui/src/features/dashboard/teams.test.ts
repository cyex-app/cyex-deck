import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import type { DashMyTeam } from '../../ipc/bindings/DashMyTeam';
import type { DashTeamAction } from '../../ipc/bindings/DashTeamAction';
import type { DashTeams } from '../../ipc/bindings/DashTeams';
import { canLeave, canMakePrimary, cleanName, formProblem, initials, inviteWhen, membersText, shown } from './teams.ts';

const ALL: DashTeamAction[] = ['accept', 'decline', 'leave', 'primary', 'stats', 'remove', 'invite', 'cancel', 'edit', 'create'];
const team = (id: string, owned = false, primary = false): DashMyTeam => ({
  team: { id, name: id, displayName: id, about: '', logo: null, banner: null, createdAt: null, members: 3 },
  primary,
  sharesStats: null,
  owner: null,
  owned,
});
const invite = { id: 'i', team: team('x').team, from: null, sentAt: null, expiresAt: null };

test('V116-T1 the real source (can nothing) shows no action at all', () => {
  const v: DashTeams = { can: [], invites: [invite], teams: [team('a', true, true), team('b')] };
  const s = shown(v);
  for (const k of ['accept', 'decline', 'primary', 'stats', 'leave', 'remove', 'invite', 'cancel', 'edit', 'create'] as const) {
    assert.equal(s[k], false, k);
  }
  assert.equal(canLeave(s, v.teams[1]), false);
  assert.equal(canMakePrimary(s, v.teams[1]), false);
});

test('V116-T8 the mock source (can everything) shows every action where it applies', () => {
  const v: DashTeams = { can: ALL, invites: [invite], teams: [team('a', true, true), team('b')] };
  const s = shown(v);
  assert.ok(Object.values(s).every(Boolean));
  assert.equal(canLeave(s, v.teams[0]), false, 'owners don’t leave their own team');
  assert.equal(canLeave(s, v.teams[1]), true);
  assert.equal(canMakePrimary(s, v.teams[0]), false, 'already primary');
  assert.equal(canMakePrimary(s, v.teams[1]), true);
});

test('V116-T1 blocks follow the data: no invites, no owned team', () => {
  const s = shown({ can: ALL, invites: [], teams: [team('b')] });
  assert.equal(s.invites, false);
  assert.equal(s.owned, false);
});

test('V116-T8 every action button in the card waits on the capability set', () => {
  const src = readFileSync(new URL('./TeamsCard.svelte', import.meta.url), 'utf8') + readFileSync(new URL('./OwnedTeam.svelte', import.meta.url), 'utf8');
  // Each write goes through `act`/`write` with a kind; each kind's control sits under its `show.` check.
  for (const [kind, gate] of [
    ['accept', 'show.accept'],
    ['decline', 'show.decline'],
    ['leave', 'canLeave('],
    ['primary', 'canMakePrimary('],
    ['stats', 'show.stats'],
    ['remove', 'show.remove'],
    ['invite', 'show.invite'],
    ['cancel', 'show.cancel'],
    ['edit', 'show.edit'],
    ['create', 'show.create'],
  ]) {
    assert.ok(src.includes(`kind: '${kind}'`), `${kind} is sent`);
    assert.ok(src.includes(gate), `${kind} is gated by ${gate}`);
  }
  assert.ok(!/coming soon|soon/i.test(src), 'no “coming soon” text');
});

test('V116-T3 invite times and the expired flag', () => {
  const now = Date.parse('2026-12-17T12:00:00Z');
  const live = inviteWhen({ ...invite, sentAt: '2026-12-14T10:00:00Z', expiresAt: '2026-12-20T10:00:00Z' }, now);
  assert.equal(live.expired, false);
  assert.match(live.text, /^Sent 2026\/12\/1\d · Ends 2026\/12\/(19|20)$/);
  const old = inviteWhen({ ...invite, expiresAt: '2026-12-01T10:00:00Z' }, now);
  assert.equal(old.expired, true);
  assert.match(old.text, /^Ended /);
  assert.match(old.ends, /^Ended 2026\/12\/0[12]$/);
  assert.deepEqual(inviteWhen(invite, now), { text: '', ends: '', expired: false });
});

test('V116-T2 counts, initials and link names', () => {
  assert.equal(membersText(200), '200 members');
  assert.equal(membersText(1), '1 member');
  assert.equal(membersText(1000), '1.000 members');
  assert.equal(membersText(null), '');
  assert.equal(initials('cyex crew'), 'CC');
  assert.equal(initials('非常に長い'), '非');
  assert.equal(initials('  '), '?');
  assert.equal(cleanName('My Team-2!'), 'my_team2');
  assert.equal(cleanName('x'.repeat(40)).length, 25);
});

test('V116-T6 form rules match the app’s', () => {
  assert.equal(formProblem('Team', ''), null);
  assert.ok(formProblem(' ', ''));
  assert.ok(formProblem('x'.repeat(41), ''));
  assert.equal(formProblem('非常に長いチーム名', ''), null);
  assert.ok(formProblem('T', 'a'.repeat(2001))?.includes('2.000'));
  assert.equal(formProblem('T', '', 'my_team'), null);
  assert.ok(formProblem('T', '', 'ab'));
  assert.ok(formProblem('T', '', 'Bad-Name'));
});

test('V116-T a doubled id keeps its first row only', async () => {
  const { byId } = await import('./teams.ts');
  const rows = [{ id: 'a', n: 1 }, { id: 'b', n: 2 }, { id: 'a', n: 3 }];
  assert.deepEqual(byId(rows, (x) => x.id), [{ id: 'a', n: 1 }, { id: 'b', n: 2 }]);
});
