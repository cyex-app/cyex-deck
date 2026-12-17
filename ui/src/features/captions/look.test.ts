import assert from 'node:assert/strict';
import {test} from 'node:test';
import {defaults,resolveLook,draft} from './look.ts';

test('S9 • missing keys follow global changes',()=>{
  const local={size:2,backOpacity:0};
  const global={...defaults,width:.35};
  assert.equal(resolveLook(global,local).width,.35);
  assert.equal(resolveLook(global,local).backOpacity,0);
  assert.equal(resolveLook(global,local).size,2);
  assert.deepEqual(resolveLook(global,null),global);
});
test('S10 • one commit after a run, none on cancel',()=>{
  const writes:number[]=[];
  const d=draft<number>(n=>writes.push(n));
  d.set(1);d.set(2);d.set(3);assert.deepEqual(writes,[]);
  d.finish();d.finish();d.set(10);d.cancel();d.finish();
  assert.deepEqual(writes,[3]);
});
