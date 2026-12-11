import assert from 'node:assert/strict';
import { test } from 'node:test';

import { hasScope } from './scope.ts';

test('V114-20 a scope counts only with a Helix sign-in that has it', () => {
  const token = {} as never;
  assert.equal(hasScope(undefined, 'a'), false);
  assert.equal(hasScope({ helix: null, missingScopes: [] }, 'a'), false);
  assert.equal(hasScope({ helix: token, missingScopes: ['a'] }, 'a'), false);
  assert.equal(hasScope({ helix: token, missingScopes: ['b'] }, 'a'), true);
});
