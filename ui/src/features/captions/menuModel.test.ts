import assert from 'node:assert/strict';
import {test} from 'node:test';
import {options} from './menuModel.ts';
import {playerMenu} from '../player/menu.ts';
import type {PlayerMenu} from '../player/menu.ts';

test('C8 • capabilities and sources',()=>{
  const no={languages:[],translateToEnglish:false,native:false,onDevice:false};
  assert.deepEqual(options(no),{disabled:true,language:false,translate:false,sources:['auto']});
  assert.deepEqual(options({...no,native:true}).sources,['auto','stream']);
  assert.deepEqual(options({...no,onDevice:true}).sources,['auto'],'one source is no choice');
  assert.deepEqual(options({...no,native:true,onDevice:true}).sources,['auto','stream','onDevice']);
  assert.ok(options({...no,onDevice:true,languages:['fr'],translateToEnglish:true}).translate);
});
test('C2 • shared player menu action',()=>{
  let hits=0;
  const m={kind:'live',keys:{},quality:[],captions:()=>hits++} as unknown as PlayerMenu;
  const item=playerMenu(m).find(v=>v!=='separator' && v.label==='Captions');
  assert.ok(item && item!=='separator'); item.run?.();assert.equal(hits,1);
});
