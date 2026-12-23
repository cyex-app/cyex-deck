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
test('V118-47 a press that hardly moves is no drag, a drag stays one',()=>{
  const g=gesture();
  g.begin(1,'move',10,10);
  assert.equal(g.delta(1,11,10),null); assert.equal(g.delta(1,12,12),null);
  assert.deepEqual(g.delta(1,13,10),{mode:'move',dx:3,dy:0});
  assert.deepEqual(g.delta(1,10,10),{mode:'move',dx:0,dy:0},'back to where it began');
  g.end(1);g.begin(1,'e',0,0);assert.equal(g.delta(1,1,1),null,'the next press starts anew');
});
