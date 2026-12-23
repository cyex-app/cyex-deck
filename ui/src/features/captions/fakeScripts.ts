import type { CaptionEvent, CaptionStatus } from './contract.ts';

type Script = { delay: number; status?: CaptionStatus; events?: Omit<CaptionEvent,'tile'>[] };
function build() {
  const scripts: Script[] = [];
  let time = 0, generation = 1, cue = 0;
  function line(text: string, spoken = 'en', revision = 1, kind: CaptionEvent['kind'] = 'final') {
    return { generation, cue, revision, text, spoken, shown: spoken, kind, start: time, end: time + 2, source: 'onDevice' as const };
  }
  function sentence(text: string, spoken = 'en', gap = 1) {
    cue++;
    const words = text.split(' ');
    for (let i = 1; i < words.length; i++) {
      scripts.push({ delay: .15, events: [line(words.slice(0,i).join(' '), spoken, i, 'partial')] });
      time += .15;
    }
    scripts.push({ delay: gap, events: [line(text, spoken, words.length)] });
    time += gap;
  }
  scripts.push({delay:.25,status:{state:'starting'}},{delay:0,status:{state:'listening',source:'onDevice',spoken:'en'}});
  sentence('The bridge is clear. Meet me on the other side.', 'en', 3);
  sentence('Left!', 'en', .3);
  sentence('Run!', 'en', .3);
  sentence('Now!', 'en', .5);
  sentence('A'.repeat(60));
  sentence('이제 다음 장소로 이동할게요', 'ko');
  sentence('次の試合が始まります', 'ja');
  sentence('我们一起去看看吧', 'zh');
  sentence('سوف نبدأ الجولة التالية الآن', 'ar');
  sentence('الفريق الأزرق 42 vs Red 39 🎮 👩‍👧‍👦', 'ar');
  sentence('This is a deliberately long sentence for three lines of captions when the whole team is looking for a new place to land together.', 'en', 6);
  cue++;
  scripts.push({delay:.6,events:[line('Before the jump','en',1,'partial')]});
  const old = line('Stale','en',2);
  generation++;cue=1;
  scripts.push({delay:1,events:[line('After the jump','en',3),old,line('Duplicate','en',3),line('Older','en',2)]});
  scripts.push({delay:3,events:Array.from({length:5},(_,i)=>{cue++;return line('Finish '+(i+1));})});
  scripts.push({delay:2,status:{state:'unavailable',reason:'noAudio'}});
  return scripts;
}
export const scripts = /* @__PURE__ */ build();
