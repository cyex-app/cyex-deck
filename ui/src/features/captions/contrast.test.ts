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

test('U3 • meaningful dark release with a 7:1 floor for compatible and unsafe colours',()=>{
  function lum(hex:string){
    return [1,3,5].reduce((v,k,i)=>{
      const c=parseInt(hex.slice(k,k+2),16)/255;
      return v+[.2126,.7152,.0722][i]*(c<.04045?c/12.92:((c+.055)/1.055)**2.4);
    },0);
  }
  for(const [color,back] of [['#fffedc','#080410'],['#444444','#eeeeee'],['#ff0000','#444444'],['#ffffff','#000000']]){
    const look={...defaults,contrast:'adaptive' as const,color,back,backOpacity:.4};
    let a=1;
    for(let i=0;i<20;i++)a=adapt(a,0);
    assert.ok(a<.5);
    const dim=colors(look,a);
    if(color==='#fffedc')assert.deepEqual([dim.color,dim.back,dim.backOpacity],[color,back,.4]);
    for(let i=0;i<=1000;i++){
      const light=i/1000;
      a=adapt(a,light);
      const c=colors(look,a);
      const bg=lum(c.back)*c.backOpacity+light*(1-c.backOpacity);
      assert.ok((lum(c.color)+.05)/(.05+bg)>=7-1e-8);
    }
  }
});
