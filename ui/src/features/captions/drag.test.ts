import {test} from 'node:test';
import assert from 'node:assert/strict';
import {gesture} from './drag.ts';
import {step} from './keys.ts';

test('C10 C11 • keyboard and cancelled pointer gestures',()=>{
  assert.equal(step('ArrowLeft',true)?.dx,-10);
  assert.equal(step('+',false)?.size,.1);
  assert.equal(step('Escape',false),null);
  const g=gesture();
  g.begin(12,'move',10,10);
  assert.equal(g.delta(1,20,20),null);
  assert.equal(g.delta(12,30,15)?.dx,20);
  assert.equal(g.end(12),true);
  assert.equal(g.delta(12,8,8),null);
  assert.equal(g.end(12),false);
});
