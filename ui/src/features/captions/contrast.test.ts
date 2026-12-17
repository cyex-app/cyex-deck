import assert from 'node:assert/strict';
import {test} from 'node:test';
import {adapt,colors} from './contrast.ts';
import {defaults} from './look.ts';

test('K1 • conservative white on black composite',()=>{
  for(const mode of ['solid','adaptive'] as const) for(const light of [0,.18,.2126,.7152,.0722,1]){
    const c=colors({...defaults,contrast:mode},adapt(.9,light));
    assert.equal(c.color,'#ffffff'); assert.equal(c.back,'#000000');
    assert.ok(1.05/(.05+light*(1-c.backOpacity))>=7);
  }
});
test('K2 K3 • stable around threshold, fast attack, slow release',()=>{
  let a=.95;
  for(let i=0;i<30;i++)a=adapt(a,i%2?.51:.49);
  assert.equal(a,.95);
  assert.equal(adapt(a,1),1);
  assert.ok(adapt(1,0)>.9 && adapt(1,0)<1);
});
