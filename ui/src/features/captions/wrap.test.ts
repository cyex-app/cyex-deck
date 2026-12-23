import {test} from 'node:test';
import assert from 'node:assert/strict';
import {wrap} from './wrap.ts';

test('W1 • whole graphemes, hard breaks and rolling lines',()=>{
  const family='👩‍👧‍👦';
  for(const text of ['This is a sample', '中文なら日本語도 가능합니다','العربية 42 abc','a'.repeat(60), family.repeat(9)]){
    const count=(s:string)=>Array.from(new Intl.Segmenter().segment(s)).length;
    const lines=wrap(text,5,2,count);
    assert.ok(lines.length>0 && lines.length<=2 && lines.every(l=>count(l)<=5));
    if(text.startsWith(family))assert.equal(lines.join(''),text);
  }
  assert.deepEqual(wrap('one\n\ntwo\nthree',6,2,s=>s.length),['two','three']);
  assert.deepEqual(wrap('',4,2,s=>s.length),[]);
});
